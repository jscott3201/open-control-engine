//! Literal project property: validate authored sites before any key rewrite.
use crate::{CxfDocument, CxfError, JsonText};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::interface::{Projection, SemanticRecord};
use oce_semantics::records::{Fault, MAX_ARRAY, PROPERTY, RecordBudget, RecordError};
use std::collections::BTreeMap;

pub(crate) fn invalid(id: &str, reason: &str) -> CxfError {
    CxfError::Validation(vec![
        Diagnostic::error(DiagCode::MalformedDocument, format!("{PROPERTY}: {reason}"))
            .with_subject(oce_diag::quoted_identifier(id)),
    ])
}

pub(crate) fn diagnostic(id: &str, e: RecordError) -> Diagnostic {
    Diagnostic::error(
        if e.kind == Fault::Limit {
            DiagCode::ResourceLimitExceeded
        } else {
            DiagCode::MalformedDocument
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
    let text = v
        .as_string()
        .ok_or_else(|| invalid(id, "shape: expected a JSON string"))?;
    b.decode(&text)
        .map_err(|e| CxfError::Validation(vec![diagnostic(id, e)]))
}

// Count *all* reserved members, including those embedded in otherwise ignored
// extensions or references. Only direct graph-node members may account for them.
// Input already passed the JSON reader; skip string bodies without interpreting them.
pub(crate) fn placement(
    doc: &CxfDocument,
    bytes: &[u8],
    table: &BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    let bad = || {
        Diagnostic::error(
            DiagCode::MalformedDocument,
            "semantic-records placement: use only the literal project property on a root port",
        )
    };
    let aliases = table.values().any(|v| PROPERTY.starts_with(v));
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
    let mut found = 0;
    let mut i = 0;
    let mut pending = false;
    while i < bytes.len() {
        if bytes[i] != b'"' {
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
        let key = serde_json::from_slice::<std::borrow::Cow<'_, str>>(token).map_err(|_| bad())?;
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
    if found != expected {
        return Err(bad());
    }
    Ok(())
}

/// Layer A remains a generic DTO unless the project property is present.
pub(crate) fn write(doc: &CxfDocument) -> Result<Vec<u8>, CxfError> {
    let bytes = serde_json::to_vec(doc)?;
    if !bytes
        .windows("semantic-records".len())
        .any(|w| w == b"semantic-records")
    {
        return Ok(bytes);
    }
    let (g, _) = crate::import_cxf(&bytes, &crate::ResolveOptions::default())?;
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
    drop(g);
    Ok(serde_json::to_vec(&canonical)?)
}
