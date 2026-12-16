//! Literal project property: validate authored sites before any key rewrite.
use crate::{CxfDocument, CxfError, JsonText};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::interface::{Projection, SemanticRecord};
use oce_semantics::records::{Fault, MAX_ARRAY, PROPERTY, RecordBudget, RecordError};
use std::collections::BTreeMap;

pub(crate) fn invalid(id: &str, reason: &str) -> CxfError {
    CxfError::Validation(vec![
        Diagnostic::error(DiagCode::SemanticPlacement, format!("{PROPERTY}: {reason}"))
            .with_subject(oce_diag::quoted_identifier(id)),
    ])
}

pub(crate) fn diagnostic(id: &str, e: RecordError) -> Diagnostic {
    Diagnostic::error(
        match e.kind {
            Fault::Limit => DiagCode::ResourceLimitExceeded,
            Fault::Projection => DiagCode::SemanticProjection,
            Fault::Duplicate => DiagCode::SemanticDuplicate,
            Fault::Shape => DiagCode::SemanticShape,
            Fault::Encoding => DiagCode::SemanticEncoding,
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
        return Err(CxfError::Validation(vec![diagnostic(
            id,
            RecordError {
                kind: Fault::Limit,
                ordinal: 0,
                field: "array",
            },
        )]));
    }
    let text = v.as_string().ok_or_else(|| {
        CxfError::Validation(vec![
            Diagnostic::error(
                DiagCode::SemanticShape,
                "semantic-records: expected a JSON string",
            )
            .with_subject(oce_diag::quoted_identifier(id)),
        ])
    })?;
    b.decode(&text)
        .map_err(|e| CxfError::Validation(vec![diagnostic(id, e)]))
}

/// Check the outer spelling before even the generic budget visitor unescapes
/// the string. Leave syntax errors to the ordinary reader.
pub(crate) fn preflight(bytes: &[u8]) -> Result<(), CxfError> {
    if bytes.len() > MAX_ARRAY
        && let Err(d) = scan(bytes, &BTreeMap::new())
        && d.code == DiagCode::ResourceLimitExceeded
    {
        return Err(CxfError::Validation(vec![d]));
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
    if scan(bytes, table)? != expected {
        return Err(bad());
    }
    Ok(())
}

fn scan(bytes: &[u8], table: &BTreeMap<String, String>) -> Result<usize, Diagnostic> {
    let aliases = table.values().any(|v| PROPERTY.starts_with(v));
    let mut found = 0;
    let mut i = 0;
    let mut pending = false;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            if !bytes[i].is_ascii_whitespace() && bytes[i] != b':' {
                pending = false;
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
        if pending && end - start - 2 > MAX_ARRAY {
            return Err(Diagnostic::error(
                DiagCode::ResourceLimitExceeded,
                "semantic-records: written array exceeds 512 KiB",
            ));
        }
        pending = false;
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1
        }
        if bytes.get(i) != Some(&b':') {
            continue;
        }
        let token = &bytes[start..end];
        if !aliases && !(PROPERTY.len() + 2..=PROPERTY.len() * 6 + 2).contains(&token.len()) {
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
            pending = true
        } else if aliases
            && let Some((p, s)) = key.split_once(':')
            && table
                .get(p)
                .is_some_and(|v| PROPERTY.strip_prefix(v) == Some(s))
        {
            return Err(bad());
        }
    }
    Ok(found)
}

/// Layer A remains a generic DTO unless the project property is present.
pub(crate) fn write(doc: &CxfDocument) -> Result<Vec<u8>, CxfError> {
    let bytes = serde_json::to_vec(doc)?;
    let table = crate::expand::prefix_table(
        &doc.context,
        &mut crate::authored_diagnostics::AuthoredDiagnostics::new(),
    );
    placement(doc, &bytes, &table).map_err(|e| CxfError::Validation(vec![e]))?;
    if !doc.graph.iter().any(|n| n.other.contains_key(PROPERTY)) {
        return Ok(bytes);
    }
    crate::import_cxf(&bytes, &crate::ResolveOptions::default())?;
    let mut canonical = doc.clone();
    let mut b = RecordBudget::default();
    for n in &mut canonical.graph {
        if let Some(v) = n.other.remove(PROPERTY) {
            let (records, _) = read(&n.id, &v, &mut b)?;
            if let Some(value) = RecordBudget::default()
                .encode(&records)
                .map_err(|e| CxfError::Validation(vec![diagnostic(&n.id, e)]))?
            {
                n.other.insert(PROPERTY, JsonText::string(&value));
            }
        }
    }
    let mut size = ByteCount(0);
    serde_json::to_writer(&mut size, &canonical)?;
    size.check_annotated()?;
    let mut out = Vec::with_capacity(size.0);
    serde_json::to_writer(&mut out, &canonical)?;
    Ok(out)
}

/// Both writers count actual UTF-8 output before reserving the document.
pub(crate) struct ByteCount(pub(crate) usize);
impl ByteCount {
    pub(crate) fn check_annotated(&self) -> Result<(), CxfError> {
        if self.0 > 8 * 1024 * 1024 {
            return Err(CxfError::Validation(vec![Diagnostic::error(
                DiagCode::ResourceLimitExceeded,
                "semantic-records: canonical CXF exceeds 8 MiB",
            )]));
        }
        Ok(())
    }
}
impl std::io::Write for ByteCount {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
