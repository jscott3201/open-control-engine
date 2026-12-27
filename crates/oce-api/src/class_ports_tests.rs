//! The text of a refusal that no registered class reaches.

use super::*;

#[test]
fn collision_messages_bound_and_escape_identifiers_without_changing_the_fields() {
    let name = format!("u\t{}", "x".repeat(600));
    let error = ClassPortsError::NameCollision {
        class_path: "CDL.Bad\u{200b}Name",
        name: name.clone(),
    };
    assert_eq!(
        error.to_string(),
        format!(
            "`CDL.Bad\\u{{200B}}Name`: colliding local name `u\\u{{0009}}{}…`",
            "x".repeat(507)
        )
    );
    assert!(matches!(error, ClassPortsError::NameCollision { name: raw, .. } if raw == name));
}
