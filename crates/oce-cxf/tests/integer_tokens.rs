//! Lexical distinctions that disappear if the reader checks only the binary64 value (#719).

use oce_cxf::{CxfError, CxfValue, parse_document, write_document};
use oce_diag::DiagCode;

#[test]
fn only_literal_numbers_change_and_the_second_write_is_identical() {
    // The same digits occur in plain metadata, strings and typed-literal extras. The escaped
    // graph and field names are modeled; the nested graph in metadata is not.
    let bytes = br#"{
      "other":{"@graph":[{"S231:value":-9223372036854775809}]},
      "@context":{}, "\u0040graph":[
        {"@id":"n","other":{"S231:value":-0,"num":18446744073709551615},
         "S231:\u0076alue":[[-0,-0.0,-0e0,-1e-400], "9223372036854775808",
           {"@type":"t","@value":"-0","extra":[-0,9223372036854775808]}],
         "S231:min":-0,"S231:max":-0.0,"S231:nominal":-0E+3},
        {"@id":"m","S231:value":[-9223372036854775808,9223372036854775807]}
      ]}"#;
    let doc = parse_document(bytes).unwrap();
    let node = &doc.graph[0];
    assert!(matches!(node.min.as_deref(), Some(CxfValue::Int(0))));
    for field in [&node.max, &node.nominal] {
        assert!(matches!(field.as_deref(), Some(CxfValue::Float(v)) if v.to_bits() == 1 << 63));
    }
    let text = String::from_utf8(write_document(&doc).unwrap()).unwrap();
    for expected in [
        r#""S231:value":[[0,-0.0,-0.0,-0.0],"9223372036854775808""#,
        r#""extra":[-0.0,9223372036854775808]"#,
        r#""other":{"S231:value":-0.0,"num":18446744073709551615}"#,
        r#""S231:value":[-9223372036854775808,9223372036854775807]"#,
    ] {
        assert!(text.contains(expected), "{text}");
    }
    let again = parse_document(text.as_bytes()).unwrap();
    assert_eq!(write_document(&again).unwrap(), text.as_bytes());
}

#[test]
fn nested_overflow_is_located_and_does_not_displace_syntax_or_duplicate_errors() {
    for key in ["value", "min", "max", "nominal"] {
        let doc = format!(
            r#"{{"@context":{{}},"@graph":[{{}},{{"@id":"urn:n","S231:{key}":[0,[-0,-9223372036854775809]]}}]}}"#
        );
        let Err(CxfError::Validation(errors)) = parse_document(doc.as_bytes()) else {
            panic!("{doc}");
        };
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::MalformedDocument);
        assert_eq!(errors[0].subject.as_deref(), Some("urn:n"));
        assert!(errors[0].message.contains("i64"));
        for bad in [
            format!("{doc} !"),
            doc.replace("\"@id\"", "\"@id\":\"x\",\"@id\""),
        ] {
            assert!(matches!(
                parse_document(bad.as_bytes()),
                Err(CxfError::Json(_))
            ));
        }
    }
}
