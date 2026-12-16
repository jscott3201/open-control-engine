//! `MAX_SEMANTIC_FIELD_BYTES` pinned at its boundary for connector atoms: 256 bytes accepted, 257 refused as `invalid-semantic-point`.

use crate::support;

use oce_author::{MAX_SEMANTIC_FIELD_BYTES, Sequence, validate};

use support::{codes, econ_enable};

fn with(set: impl Fn(&mut Sequence, String)) -> Vec<(&'static str, String)> {
    let mut at = econ_enable();
    set(&mut at, "a".repeat(MAX_SEMANTIC_FIELD_BYTES));
    assert_eq!(codes(&validate(&at)), vec![], "accepted at the limit");
    let mut past = econ_enable();
    set(&mut past, "a".repeat(MAX_SEMANTIC_FIELD_BYTES + 1));
    codes(&validate(&past))
}

/// Sets one field of the first input to the given value.
type Setter = fn(&mut Sequence, String);

#[test]
fn every_semantic_field_is_bounded_at_256_bytes() {
    assert_eq!(MAX_SEMANTIC_FIELD_BYTES, 256);
    let refused = vec![("invalid-semantic-point", "TOut".to_owned())];
    let setters: [(&str, Setter); 3] = [
        ("unit", |s, v| s.inputs[0].unit = Some(v)),
        ("quantity", |s, v| s.inputs[0].quantity = Some(v)),
        ("display_unit", |s, v| s.inputs[0].display_unit = Some(v)),
    ];
    for (field, set) in setters {
        assert_eq!(with(set), refused, "{field}");
    }
}

#[test]
fn projection_failure_points_to_the_original_wire_payload_after_key_decoding() {
    use oce_author::{Location, WireError, from_wire_str, to_wire_string};
    let mut s = econ_enable();
    s.outputs[0].records = vec![support::record("a"), support::record("b")];
    let mut doc: serde_json::Value = serde_json::from_str(&to_wire_string(&s).unwrap()).unwrap();
    doc["outputs"][0]["records"][1] = serde_json::json!({
        "language":"OCE-Point","version":"1","format":"application/json",
        "payload":r#"{"x":true,"x":false}"#
    });
    let wire = doc
        .to_string()
        .replace("\"payload\":", "\"p\\u0061yload\":\n    ");
    let WireError::Record { fault, path, at } = from_wire_str(&wire).unwrap_err() else {
        panic!("expected a record error");
    };
    assert_eq!(fault.kind, oce_api::semantic::Fault::Duplicate);
    assert_eq!(fault.subject, "urn:oce:author:econ_enable.ecoEna");
    assert_eq!((fault.ordinal, fault.field), (1, "payload"));
    assert_eq!(path, "outputs[0].records[1].payload");
    assert_eq!(at, Some(Location::new(3, 5)));
}

#[test]
fn a_record_on_a_root_block_port_or_parameter_is_a_placement_error() {
    use oce_author::{EmitOptions, ImportErrorKind, ImportOptions, emit, import_cxf};
    let bytes = emit(&econ_enable(), &EmitOptions::new()).unwrap();
    for suffix in ["", ".hys", ".hys.u", ".hys.uLow", ".dTHys"] {
        let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let subject = format!("urn:oce:author:econ_enable{suffix}");
        let node = doc["@graph"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|n| n["@id"] == subject)
            .unwrap();
        node[oce_api::semantic::PROPERTY] = serde_json::json!("[]");
        let error = import_cxf(doc.to_string().as_bytes(), &ImportOptions::new()).unwrap_err();
        assert_eq!(error.kind, ImportErrorKind::SemanticPlacement);
        assert_eq!(error.subject, subject);
    }
}
