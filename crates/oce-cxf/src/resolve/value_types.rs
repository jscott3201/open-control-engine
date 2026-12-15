//! Connector datatype recognition for CXF resolution.

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{ValueType, enum_class_id, is_g36_integer_constant_package};

use crate::dto::Node;
use crate::resolve::ResolverDiagnostics;

/// First `@type` term of a node, if any.
pub(super) fn first_type(node: &Node) -> Option<&str> {
    node.r#type
        .as_ref()
        .and_then(|types| types.as_slice().first())
        .map(String::as_str)
}

/// The trailing term of a compact or absolute IRI.
pub(super) fn term_of(iri: &str) -> &str {
    iri.rsplit([':', '#', '/']).next().unwrap_or(iri)
}

/// Map an `isOfDataType` IRI to its executable value type. An enumeration or constant package is
/// recognised by its canonical class path only (`oce_model::enumeration_class_by_iri`, issues
/// #637 and #762).
fn value_type_of_datatype(iri: &str) -> Option<ValueType> {
    match crate::expand::s231_term(iri) {
        Some("Real") => Some(ValueType::Real),
        Some("Integer") => Some(ValueType::Integer),
        Some("Boolean") => Some(ValueType::Boolean),
        _ => enum_class_id(iri)
            .map(ValueType::Enum)
            .or_else(|| is_g36_integer_constant_package(iri).then_some(ValueType::Integer)),
    }
}

/// The value type a parameter node's `S231:isOfDataType` declares, or `None` when it declares
/// none or one this engine does not recognise (that IRI is reported where connectors read it; a
/// parameter keeps the value the document wrote). The `@type` fallback connectors use is not
/// read: a parameter's `@type` is `S231:Parameter`, not a data type.
pub(super) fn declared_parameter_type(node: &Node) -> Option<ValueType> {
    node.is_of_data_type
        .as_ref()
        .and_then(|datatype| value_type_of_datatype(&datatype.id))
}

/// Derive a connector type, using `Real` only as dense-storage recovery after a diagnostic.
pub(super) fn derive_value_type(node: &Node, diags: &mut ResolverDiagnostics) -> ValueType {
    try_derive_value_type(node, diags).unwrap_or(ValueType::Real)
}

/// Derive a connector type without introducing a placeholder-based follow-on mismatch.
pub(super) fn try_derive_value_type(
    node: &Node,
    diags: &mut ResolverDiagnostics,
) -> Option<ValueType> {
    if let Some(datatype) = &node.is_of_data_type {
        return value_type_of_datatype(&datatype.id).or_else(|| {
            // An enumeration named by another path than its canonical one (issue #762) keeps
            // this refusal and names the canonical path in it.
            let message = match oce_model::enumeration_spelling_hint(&datatype.id) {
                Some(row) => format!(
                    "unresolved isOfDataType; an enumeration type is written `{}`",
                    row.qualified_path
                ),
                None => "unresolved isOfDataType".to_owned(),
            };
            diags.push(
                Diagnostic::error(DiagCode::UnresolvedReference, message)
                    .with_subject(datatype.id.clone()),
            );
            None
        });
    }
    match first_type(node).and_then(crate::expand::s231_term) {
        Some("RealInput" | "RealOutput") => Some(ValueType::Real),
        Some("IntegerInput" | "IntegerOutput") => Some(ValueType::Integer),
        Some("BooleanInput" | "BooleanOutput") => Some(ValueType::Boolean),
        Some("AnalogInput" | "AnalogOutput") => {
            diags.push(
                Diagnostic::warning(
                    DiagCode::AnalogCoercedToReal,
                    "Analog connector coerced to Real",
                )
                .with_subject(node.id.clone()),
            );
            Some(ValueType::Real)
        }
        Some("StringInput" | "StringOutput") => {
            diags.push(
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "String connector not permitted (§7.8)",
                )
                .with_subject(node.id.clone()),
            );
            None
        }
        _ => {
            diags.push(
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "connector lacks a recognized data type",
                )
                .with_subject(node.id.clone()),
            );
            None
        }
    }
}
