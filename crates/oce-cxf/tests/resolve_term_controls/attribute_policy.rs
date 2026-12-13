//! Cross-role CXF input policy and the parameter type boundary.

use super::*;

#[test]
fn a_shared_parameter_must_fit_every_catalog_owner() {
    for owner in ["http://example.org#U.icon", "http://example.org#U.bcon"] {
        let doc = with(base(), PARAMETER, "value", json!(1));
        let doc = with(doc, owner, "hasParameter", json!({"@id":PARAMETER}));
        assert_eq!(import(&doc).ok(), Some(BLOCKS));
        let diags = refusal(&with(doc, PARAMETER, "unit", json!("K")));
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].subject.as_deref(), Some(PARAMETER));
        assert!(diags[0].message.contains("Integer or Boolean"));
    }
}

#[test]
fn a_constant_package_declaration_restricts_a_real_catalog_slot() {
    let package = "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.OperationModes";
    let doc = with(base(), PARAMETER, "value", json!(1));
    let doc = with(doc, PARAMETER, "isOfDataType", json!({"@id":package}));
    assert_eq!(import(&doc).ok(), Some(BLOCKS));
    let diags = refusal(&with(doc, PARAMETER, "unit", json!("K")));
    assert_eq!(diags.len(), 1);
    assert!(diags[0].message.contains("Integer or Boolean"));
}

#[test]
fn declared_parameter_terms_follow_the_declaration_not_the_literal() {
    let id = "http://example.org#U.limit";
    for (kind, value) in [
        ("Integer", json!(1)),
        ("Boolean", json!(true)),
        ("Real", json!(1)),
    ] {
        let mut doc = with(
            base(),
            "http://example.org#U",
            "hasParameter",
            json!({"@id":id}),
        );
        doc["@graph"].as_array_mut().unwrap().push(json!({
            "@id":id,"@type":"S231:Parameter","S231:value":value,
            "S231:isOfDataType":{"@id":format!("S231:{kind}")}
        }));
        assert_eq!(import(&doc).ok(), Some(BLOCKS));
        for key in TERMS {
            let case = with(doc.clone(), id, key, json!("K"));
            if kind == "Real" {
                assert_eq!(import(&case).ok(), Some(BLOCKS));
            } else {
                assert_eq!(
                    refusal(&case),
                    [Diagnostic::error(
                        DiagCode::MalformedDocument,
                        format!("S231:{key} is not permitted on an Integer or Boolean parameter")
                    )
                    .with_subject(id)]
                );
            }
        }
    }
}

#[test]
fn integer_and_boolean_catalog_parameters_cannot_carry_terms() {
    for node in ["http://example.org#U.icon.k", "http://example.org#U.bcon.k"] {
        for key in TERMS {
            let diags = refusal(&with(base(), node, key, json!("K")));
            assert_eq!(diags.len(), 1);
            assert_eq!(diags[0].subject.as_deref(), Some(node));
            assert_eq!(diags[0].code, DiagCode::MalformedDocument);
            assert!(diags[0].message.contains(key));
        }
    }
}

#[test]
fn invisible_keys_and_typing_tokens_are_refused_and_escaped() {
    for (c, _) in INVISIBLE.into_iter().chain(WHITESPACE_CONTROLS) {
        for (key, value) in [
            (format!("S231:u{c}nit"), json!("K")),
            ("@type".to_owned(), json!(format!("urn:example:a{c}b"))),
            (
                "@type".to_owned(),
                json!(["S231:RealInput", format!("urn:example:a{c}b")]),
            ),
            (
                "S231:isOfDataType".to_owned(),
                json!({"@id":format!("urn:example:a{c}b")}),
            ),
        ] {
            let mut doc = base();
            node_mut(&mut doc, BOUNDARY_INPUT).insert(key, value);
            let diags = refusal(&doc);
            assert_eq!(diags[0].code, DiagCode::MalformedDocument, "{diags:?}");
            assert!(
                diags[0]
                    .message
                    .contains(&format!("\\u{{{:04X}}}", u32::from(c))),
                "{diags:?}"
            );
        }
    }
    for (key, escape) in [("ｕnit", "\\u{FF55}"), ("u\u{E000}nit", "\\u{E000}")] {
        let errors = refusal(&with(base(), BOUNDARY_INPUT, key, json!("K")));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::MalformedDocument);
        assert_eq!(errors[0].subject.as_deref(), Some(BOUNDARY_INPUT));
        assert!(errors[0].message.contains(escape), "{errors:?}");
        assert!(errors[0].message.is_ascii());
    }
}
