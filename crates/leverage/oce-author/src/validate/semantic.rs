//! Connector attribute syntax. Tuple checks use the shared facade codec.
use crate::model::Boundary;

/// The longest semantic field, in bytes (the text form's token bound).
pub const MAX_SEMANTIC_FIELD_BYTES: usize = 256;

/// An atom: non-empty printable ASCII with no space or `#`, at most
/// [`MAX_SEMANTIC_FIELD_BYTES`] bytes (the text form's `atom`).
fn atom_problem(value: &str) -> Option<String> {
    if value.is_empty() {
        return Some("is empty; an absent field is left out, not empty".to_owned());
    }
    if value.len() > MAX_SEMANTIC_FIELD_BYTES {
        return Some(format!(
            "is {} bytes; at most {MAX_SEMANTIC_FIELD_BYTES} are allowed",
            value.len()
        ));
    }
    value
        .bytes()
        .position(|b| !(b'!'..=b'~').contains(&b) || b == b'#')
        .map(|at| format!("byte {at} is not printable ASCII without space or `#`"))
}

/// All local attribute errors, in declaration order.
pub(crate) fn boundary_problems(boundary: &Boundary) -> Vec<String> {
    let fields = [
        ("quantity", &boundary.quantity),
        ("display_unit", &boundary.display_unit),
        ("unit", &boundary.unit),
    ];
    fields
        .into_iter()
        .filter_map(|(field, value)| {
            value
                .as_deref()
                .and_then(atom_problem)
                .map(|problem| format!("`{field}` {problem}"))
        })
        .collect()
}
