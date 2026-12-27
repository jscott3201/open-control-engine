//! Literal project property: validate authored sites before any key rewrite.
use crate::{CxfDocument, CxfError, JsonText, json_text::measure_document};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::interface::{Projection, SemanticRecord};
use oce_semantics::engineering::{IoBudget, MAX_SUBJECT, MAX_TOTAL, PROPERTY as IO};
use oce_semantics::records::{Fault, MAX_ARRAY, PROPERTY, RecordBudget, RecordError};
use std::collections::BTreeMap;

pub(crate) fn invalid(id: &str, reason: &str) -> CxfError {
    CxfError::Validation {
        diagnostics: vec![
            Diagnostic::error(DiagCode::SemanticPlacement, format!("{PROPERTY}: {reason}"))
                .with_subject(oce_diag::quoted_identifier(id)),
        ],
    }
}

pub(crate) fn diagnostic(id: &str, e: RecordError) -> Diagnostic {
    Diagnostic::error(
        match e.kind {
            Fault::Limit => DiagCode::ResourceLimitExceeded,
            Fault::Projection => DiagCode::SemanticProjection,
            Fault::Duplicate => DiagCode::SemanticDuplicate,
            Fault::Shape => DiagCode::SemanticShape,
            Fault::Encoding => DiagCode::SemanticEncoding,
            // `oce-cli`'s `public_errors_and_reports` test holds that every fault is named above.
            _ => DiagCode::SemanticShape,
        },
        e.to_string(),
    )
    .with_subject(oce_diag::quoted_identifier(id))
}

pub(crate) fn read(
    id: &str,
    v: &JsonText,
    b: &mut RecordBudget,
) -> Result<(Vec<SemanticRecord>, Projection), CxfError> {
    if v.is_string() && v.as_str().len() > MAX_ARRAY + 2 {
        return Err(CxfError::Validation {
            diagnostics: vec![diagnostic(id, RecordError::new(Fault::Limit, 0, "array"))],
        });
    }
    let text = v.as_string().ok_or_else(|| CxfError::Validation {
        diagnostics: vec![
            Diagnostic::error(
                DiagCode::SemanticShape,
                "semantic-records: expected a JSON string",
            )
            .with_subject(oce_diag::quoted_identifier(id)),
        ],
    })?;
    b.decode(&text).map_err(|e| CxfError::Validation {
        diagnostics: vec![diagnostic(id, e)],
    })
}

/// Check the outer spelling before even the generic budget visitor unescapes
/// the string. Leave syntax errors to the ordinary reader.
pub(crate) fn preflight(bytes: &[u8]) -> Result<(), CxfError> {
    if bytes.len() > MAX_SUBJECT
        && let Err(d) = scan(bytes, None)
        && matches!(d.code, DiagCode::ResourceLimitExceeded | DiagCode::IoLimit)
    {
        return Err(CxfError::Validation {
            diagnostics: vec![d],
        });
    }
    Ok(())
}

fn bad() -> Diagnostic {
    Diagnostic::error(
        DiagCode::SemanticPlacement,
        "semantic-records placement: use only the literal project property on a root port",
    )
}

// Count *all* reserved members, including those embedded in otherwise ignored
// extensions or references. Only direct graph-node members may account for them.
pub(crate) fn placement(
    doc: &CxfDocument,
    bytes: &[u8],
    table: &BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    let expected = doc
        .graph
        .iter()
        .filter(|n| n.other.contains_key(PROPERTY))
        .count();
    if expected != 0 && (table.contains_key("urn") || table.contains_key(PROPERTY)) {
        return Err(bad());
    }
    if table.values().any(|v| v == PROPERTY) {
        return Err(bad());
    }
    let io = doc
        .graph
        .iter()
        .filter(|n| n.other.contains_key(IO))
        .count();
    let (records, settings) = scan(bytes, Some(table))?;
    if settings != io
        || (io != 0 && (table.contains_key("urn") || table.contains_key(IO)))
        || table.values().any(|v| v == IO)
    {
        return Err(io_placement());
    }
    if records != expected {
        return Err(bad());
    }
    Ok(())
}

fn io_placement() -> Diagnostic {
    Diagnostic::error(
        DiagCode::IoPlacement,
        "use literal urn:oce:io on the root or a scalar root port",
    )
}
fn scan(
    bytes: &[u8],
    bindings: Option<&BTreeMap<String, String>>,
) -> Result<(usize, usize), Diagnostic> {
    let empty = BTreeMap::new();
    let table = bindings.unwrap_or(&empty);
    let aliases = table.values().any(|v| {
        PROPERTY.starts_with(v)
            || IO.starts_with(v)
            || competing(v)
            || S231_LIST.iter().any(|name| name.starts_with(v))
    });
    let mut found = 0;
    let mut settings = 0;
    let mut written = 0;
    let mut i = 0;
    let mut pending = None;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            if !bytes[i].is_ascii_whitespace() && bytes[i] != b':' {
                pending = None;
            }
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i] != b'"' {
            i += if bytes[i] == b'\\' { 2 } else { 1 };
        }
        if i >= bytes.len() {
            return Err(bad());
        }
        i += 1;
        let end = i;
        if pending == Some(IO) {
            let n = end - start - 2;
            if n > MAX_SUBJECT || n > MAX_TOTAL - written {
                return Err(Diagnostic::error(
                    DiagCode::IoLimit,
                    "urn:oce:io exceeds 4 KiB per subject or 1 MiB total",
                ));
            }
            written += n;
        }
        if pending == Some(PROPERTY) && end - start - 2 > MAX_ARRAY {
            return Err(Diagnostic::error(
                DiagCode::ResourceLimitExceeded,
                "semantic-records: written array exceeds 512 KiB",
            ));
        }
        pending = None;
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1
        }
        if bytes.get(i) != Some(&b':') {
            continue;
        }
        let token = &bytes[start..end];
        let longest = if bindings.is_some() {
            64
        } else {
            PROPERTY.len()
        };
        if !aliases && !(IO.len() + 2..=longest * 6 + 2).contains(&token.len()) {
            continue;
        }
        let key: std::borrow::Cow<'_, str> = if token.contains(&b'\\') {
            std::borrow::Cow::Owned(serde_json::from_slice(token).map_err(|_| bad())?)
        } else {
            std::borrow::Cow::Borrowed(
                std::str::from_utf8(&token[1..token.len() - 1]).map_err(|_| bad())?,
            )
        };
        if key == PROPERTY {
            found += 1;
            pending = Some(PROPERTY)
        } else if key == IO {
            settings += 1;
            pending = Some(IO)
        } else if bindings.is_none() {
            continue;
        } else if table.get(key.as_ref()).is_some_and(|s| competing(s)) || competing(&key) {
            return Err(io_placement());
        } else if aliases
            && let Some((p, s)) = key.split_once(':')
            && let Some(v) = table.get(p)
        {
            if PROPERTY.strip_prefix(v) == Some(s) {
                return Err(bad());
            }
            if IO.strip_prefix(v) == Some(s)
                || S231_LIST.iter().any(|name| name.strip_prefix(v) == Some(s))
            {
                return Err(io_placement());
            }
        }
    }
    Ok((found, settings))
}

const S231_LIST: [&str; 2] = [
    "http://data.ashrae.org/S231#generatePointlist",
    "http://data.ashrae.org/S231#controlledDevice",
];
fn competing(key: &str) -> bool {
    S231_LIST.contains(&key) || matches!(key, "S231:generatePointlist" | "S231:controlledDevice")
}

/// Layer A remains a generic DTO unless the project property is present.
pub(crate) fn write(doc: &CxfDocument) -> Result<Vec<u8>, CxfError> {
    let annotated = doc
        .graph
        .iter()
        .any(|n| n.other.contains_key(PROPERTY) || n.other.contains_key(IO));
    if annotated && doc.graph.len() > crate::MAX_DOCUMENT_NODES {
        return Err(limit("annotated DTO exceeds the reader node limit"));
    }
    // Bound the whole spelling before unescaping even the first array:
    // whitespace-only empty lists spend no decoded tuple budget.
    let source_size = if annotated {
        Some(measure_document(doc)?)
    } else {
        None
    };
    let mut bytes = Vec::with_capacity(source_size.unwrap_or_default());
    serde_json::to_writer(&mut bytes, doc)?;
    if !annotated {
        let table = crate::expand::prefix_table(
            &doc.context,
            &mut crate::authored_diagnostics::AuthoredDiagnostics::new(),
        );
        placement(doc, &bytes, &table).map_err(|e| CxfError::Validation {
            diagnostics: vec![e],
        })?;
        return Ok(bytes);
    }
    // The resolver owns first refusal: it expands subjects and visits inputs,
    // then outputs, in IRI order. Never diagnose records in DTO storage order. Its warnings are
    // the caller's to ask for, by importing the document.
    let _ = crate::import_cxf(&bytes, &crate::ResolveOptions::default())?;
    drop(bytes);
    let mut canonical = doc.clone();
    let mut budget = IoBudget::default();
    for n in &mut canonical.graph {
        if let Some(value) = n.other.remove(IO) {
            n.other.insert(
                IO,
                crate::engineering::canonical(&n.id, &value, &mut budget)?,
            );
        }
        if let Some(value) = n.other.remove(PROPERTY) {
            let (records, _) = read(&n.id, &value, &mut RecordBudget::default())?;
            if let Some(text) =
                RecordBudget::default()
                    .encode(&records)
                    .map_err(|e| CxfError::Validation {
                        diagnostics: vec![diagnostic(&n.id, e)],
                    })?
            {
                n.other.insert(PROPERTY, JsonText::string(&text));
            }
        }
    }
    let size = measure_document(&canonical)?;
    let mut out = Vec::with_capacity(size);
    serde_json::to_writer(&mut out, &canonical)?;
    Ok(out)
}

/// Both writers count actual UTF-8 output before reserving the document.
pub(crate) struct ByteCount {
    bytes: usize,
    limit: usize,
}
const MAX_OUTPUT: usize = 8 * 1024 * 1024;
const OUTPUT_LIMIT: &str =
    "semantic-records: annotated DTO source spelling and canonical CXF output must each fit 8 MiB";
fn limit(reason: &str) -> CxfError {
    CxfError::Validation {
        diagnostics: vec![Diagnostic::error(DiagCode::ResourceLimitExceeded, reason)],
    }
}
impl ByteCount {
    pub(crate) fn charge(&mut self, bytes: usize) {
        self.bytes = self.bytes.saturating_add(bytes);
    }

    pub(crate) fn measure(
        bounded: bool,
        write: impl FnOnce(&mut Self) -> Result<(), CxfError>,
    ) -> Result<usize, CxfError> {
        let mut count = Self {
            bytes: 0,
            limit: if bounded { MAX_OUTPUT } else { usize::MAX },
        };
        let result = write(&mut count);
        if count.bytes > count.limit {
            return Err(limit(OUTPUT_LIMIT));
        }
        result?;
        Ok(count.bytes)
    }
}
impl std::io::Write for ByteCount {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.charge(buf.len());
        if self.bytes > self.limit {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
