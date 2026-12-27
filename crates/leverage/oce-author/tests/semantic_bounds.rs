//! `MAX_SEMANTIC_FIELD_BYTES` pinned at its boundary for connector atoms: 256 bytes accepted, 257 refused as `invalid-semantic-point`.

use crate::expected_error::expected;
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
fn wire_origin_errors_follow_the_decoded_field_in_the_original_input() {
    use oce_author::{Location, WireError, from_wire_str, to_wire_string};
    let mut s = econ_enable();
    s.rebase("urn:plant:", |_, _, _| true).unwrap();
    let original: serde_json::Value = serde_json::from_str(&to_wire_string(&s).unwrap()).unwrap();
    for (side, index, field, bad) in [
        ("inputs", 1, "direction", "sideways"),
        ("inputs", 1, "direction", "out"),
        ("outputs", 0, "direction", "in"),
        ("inputs", 1, "iri", "urn:plant:wrong"),
        ("outputs", 0, "iri", ""),
    ] {
        let mut doc = original.clone();
        doc[side][index]["originSubject"][field] = serde_json::json!("marker");
        let source = doc
            .to_string()
            .replace("\"marker\"", &format!("\n   \"{bad}\""))
            .replace("\"direction\"", r#""dir\u0065ction""#);
        let WireError::WrongType { path, at, .. } = from_wire_str(&source).unwrap_err() else {
            panic!("expected a field error");
        };
        assert_eq!(path, format!("{side}[{index}].originSubject.{field}"));
        assert_eq!(at, Location::new(2, 4));
    }
}

#[test]
fn canonical_text_payload_limit_names_the_record_and_source_string() {
    use oce_author::{Location, PrintError, STRING_TOO_LONG, parse_text, print_text};
    let prefix = r#"out y : Real @record("V","1","a/b","ok") @record("V","1","a/b","#;
    let text = format!(
        "# header\nsequence s\nderived_from none\n{prefix}\"{}\")\n",
        r"\t".repeat(683)
    );
    let error = parse_text(&text).unwrap_err();
    assert_eq!(error.code, STRING_TOO_LONG);
    assert_eq!(error.location, Location::new(4, prefix.len() + 1));
    let fault = error.record.unwrap();
    assert_eq!(fault.kind, oce_api::semantic::Fault::Limit);
    assert_eq!(fault.subject, "urn:oce:author:s.y");
    assert_eq!((fault.ordinal, fault.field), (1, "payload"));
    let mut s = parse_text(&text.replace(&r"\t".repeat(683), "small")).unwrap();
    s.outputs[0].records[1].payload = "\t".repeat(683);
    assert_eq!(
        print_text(&s).unwrap_err(),
        expected!(PrintError::Record { source: fault })
    );
}

#[test]
fn canonical_text_line_and_document_limits_have_statement_not_record_coordinates() {
    use oce_author::{
        INPUT_TOO_LARGE, LINE_TOO_LONG, Location, MAX_LINE_BYTES, MAX_TEXT_BYTES, parse_text,
    };
    let header = "# note\nsequence s\nderived_from none\norigin_root \"urn:plant:s\"\n";
    let prefix = format!(
        "in u:Real @record(\"V\",\"1\",\"a/b\",\"{}\") @record(\"V\",\"1\",\"a/b\",\"",
        "a".repeat(4096)
    );
    let line = format!(
        "{prefix}{}\")",
        "b".repeat(MAX_LINE_BYTES - prefix.len() - 2)
    );
    assert_eq!(line.len(), MAX_LINE_BYTES);
    let err = parse_text(&format!("{header}{line}\n")).unwrap_err();
    assert_eq!(
        (err.code, err.location),
        (LINE_TOO_LONG, Location::new(5, 4))
    );
    assert!(err.record.is_none());

    let mut doc = format!("{header}in u : Real\n");
    let comment = format!("#{}\n", "x".repeat(4094));
    while doc.len() + comment.len() < MAX_TEXT_BYTES {
        doc.push_str(&comment);
    }
    doc.push('#');
    doc.push_str(&"x".repeat(MAX_TEXT_BYTES - doc.len()));
    let err = parse_text(&doc).unwrap_err();
    assert_eq!(
        (err.code, err.location),
        (INPUT_TOO_LARGE, Location::new(2, 10))
    );
    assert!(err.record.is_none());
}

#[test]
fn canonical_payload_expansion_reports_only_the_original_opening_quote() {
    use oce_author::{Location, WireError, from_wire_str, to_wire_string};
    let mut s = econ_enable();
    s.inputs[1].records = vec![support::record("first"), support::record("replace-me")];
    let original: serde_json::Value = serde_json::from_str(&to_wire_string(&s).unwrap()).unwrap();
    let compact = original.to_string();
    let column = compact.find("\"replace-me\"").unwrap() + 1;
    let payload = "é".repeat(1024);
    let source = compact.replace("replace-me", &payload);
    assert_eq!(source.lines().count(), 1);
    let error = from_wire_str(&source).unwrap_err();
    assert_eq!(
        error,
        expected!(WireError::StringTooLong {
            at: Some(Location::new(1, column)),
            limit: 4096
        })
    );
    assert_eq!(error.location(), Some(Location::new(1, column)));
    s.inputs[1].records[1].payload = payload;
    let error = to_wire_string(&s).unwrap_err();
    assert_eq!(
        error,
        expected!(WireError::StringTooLong {
            at: None,
            limit: 4096
        })
    );
    assert_eq!(error.location(), None);
    assert!(!error.to_string().contains("line "));
}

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
    let WireError::Record {
        fault, path, at, ..
    } = from_wire_str(&wire).unwrap_err()
    else {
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
