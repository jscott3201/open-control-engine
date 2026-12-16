//! CXF engineering diagnostics and checked conversion at the exchange seam.
use crate::{CxfError, JsonText};
use oce_diag::{DiagCode, Diagnostic};
use oce_semantics::engineering::{Dir, Fault, IoBudget, IoError, MAX_SUBJECT, PROPERTY};

pub(crate) fn diagnostic(id: &str, e: IoError) -> Diagnostic {
    Diagnostic::error(
        match e.kind {
            Fault::Placement => DiagCode::IoPlacement,
            Fault::Duplicate => DiagCode::IoDuplicate,
            Fault::Shape => DiagCode::IoShape,
            Fault::Value => DiagCode::IoValue,
            Fault::Conflict => DiagCode::IoConflict,
            Fault::Limit => DiagCode::IoLimit,
        },
        e.to_string(),
    )
    .with_subject(oce_diag::quoted_identifier(id))
}
pub(crate) fn invalid(id: &str, e: IoError) -> CxfError {
    CxfError::Validation(vec![diagnostic(id, e)])
}
pub(crate) fn text(id: &str, v: &JsonText) -> Result<String, CxfError> {
    if v.is_string() && v.as_str().len() > MAX_SUBJECT + 2 {
        return Err(invalid(
            id,
            IoError {
                kind: Fault::Limit,
                field: "bytes",
            },
        ));
    }
    v.as_string().ok_or_else(|| {
        invalid(
            id,
            IoError {
                kind: Fault::Shape,
                field: PROPERTY,
            },
        )
    })
}

/// The resolver has already validated placement and direction. Retain the
/// original compact DTO identifiers while normalizing only the inner spelling.
pub(crate) fn canonical(
    id: &str,
    v: &JsonText,
    budget: &mut IoBudget,
) -> Result<JsonText, CxfError> {
    let raw = text(id, v)?;
    let mut reader = IoBudget::default();
    let encoded = if let Ok(root) = reader.decode_root(&raw) {
        budget.encode_root(&root)
    } else if let Ok(port) = reader.decode_port(&raw, Dir::In) {
        budget.encode_port(port, Dir::In)
    } else {
        reader
            .decode_port(&raw, Dir::Out)
            .and_then(|p| budget.encode_port(p, Dir::Out))
    };
    encoded
        .map(|s| JsonText::string(&s))
        .map_err(|e| invalid(id, e))
}
