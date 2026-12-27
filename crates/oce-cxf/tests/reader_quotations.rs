//! Authored fields are bounded display text, both before and after the reader has an `@id`.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::DiagCode;

/// Exercise the byte reader with a crossing code point at byte 511 of a 1 MiB field, then
/// with a visible-length spelling containing the right-to-left override.
fn check(template: &str, prefix: &str, code: DiagCode, wording: &str, subject: Option<&str>) {
    let lead = format!("{prefix}{}", "x".repeat(508 - prefix.len()));
    let long = format!("{lead}界{}", "x".repeat((1 << 20) - 511));
    for (field, shown) in [
        (long, format!("{lead}…")),
        (
            format!("{prefix}x\u{202e}z"),
            format!("{prefix}x\\u{{202E}}z"),
        ),
    ] {
        let doc = template.replace('~', &field);
        let Err(CxfError::Validation {
            diagnostics: refused,
            ..
        }) = import_cxf(doc.as_bytes(), &ResolveOptions::default())
        else {
            panic!("expected typed reader refusal: {wording}");
        };
        let expected = subject.map(|s| s.replace('~', &shown));
        assert!(
            refused.iter().all(|d| {
                d.message.len() < 2048
                    && !d.message.contains('\u{202e}')
                    && d.subject
                        .as_deref()
                        .is_none_or(|s| s.len() <= 512 && !s.contains('\u{202e}'))
            }),
            "{wording}: unbounded or invisible field"
        );
        assert!(
            refused.iter().any(|d| d.code == code
                && d.message.contains(wording)
                && (d.message.contains(&shown) || d.subject.as_deref() == Some(&shown))
                && d.subject.as_deref() == expected.as_deref()),
            "{wording}: {refused:?}"
        );
    }
}

#[test]
fn repeated_node_keys_and_their_holders_display_the_owner_safely_before_validation() {
    for (node, wording) in [
        (r#"{"@id":"~","k":1,"k":2}"#, "writes the key `k`"),
        (
            r#"{"@id":"~","holder":{"k":1,"k":2}}"#,
            "node's key `holder`",
        ),
    ] {
        check(
            &format!(r#"{{"@context":{{}},"@graph":[{node}]}}"#),
            "",
            DiagCode::MalformedDocument,
            wording,
            Some("~"),
        );
    }
}

#[test]
fn remote_contexts_display_the_reference_in_both_supported_positions() {
    for context in [r#""~""#, r#"["~"]"#] {
        check(
            &format!(r#"{{"@context":{context},"@graph":[]}}"#),
            "urn:",
            DiagCode::NonSubsetConstruct,
            "remote",
            Some("~"),
        );
    }
}

#[test]
fn invalid_context_mappings_display_the_binding() {
    check(
        r#"{"@context":{"p":"~"},"@graph":[]}"#,
        "",
        DiagCode::NonSubsetConstruct,
        "not an absolute",
        Some("p"),
    );
    // The space keeps this compact spelling from being an absolute IRI. In a valid absolute
    // binding the control character itself is refused earlier, before the nested-prefix check.
    check(
        r#"{"@context":{"p":"urn:p","q":"~"},"@graph":[]}"#,
        "p: ",
        DiagCode::NonSubsetConstruct,
        "nested compact IRI",
        Some("q"),
    );
    check(
        r#"{"@context":{"_":"~"},"@graph":[]}"#,
        "",
        DiagCode::NonSubsetConstruct,
        "blank node",
        Some("_"),
    );
}

#[test]
fn scoped_contexts_and_relative_references_display_the_node_or_reference() {
    for (node, code, wording, subject) in [
        (
            r#"{"@id":"~","@context":{}}"#,
            DiagCode::NonSubsetConstruct,
            "scoped",
            "~",
        ),
        (
            r#"{"@id":"urn:n","S231:hasInput":{"@id":"~","@context":{}}}"#,
            DiagCode::NonSubsetConstruct,
            "scoped",
            "urn:n",
        ),
        (
            r#"{"@id":"urn:n","S231:isOfDataType":{"@id":"~","@context":{}}}"#,
            DiagCode::NonSubsetConstruct,
            "scoped",
            "urn:n",
        ),
        (
            r#"{"@id":"~","S231:value":{"@type":"urn:t","@value":"0","@context":{}}}"#,
            DiagCode::NonSubsetConstruct,
            "typed literal",
            "~",
        ),
        (
            r#"{"@id":"~","S231:unit":{"@id":"urn:u","@context":{}}}"#,
            DiagCode::NonSubsetConstruct,
            "term",
            "~",
        ),
        (r#"{"@id":"~"}"#, DiagCode::RelativeIri, "relative IRI", "~"),
        (
            r#"{"@id":"urn:n","S231:hasInput":{"@id":"~"}}"#,
            DiagCode::RelativeIri,
            "relative IRI",
            "urn:n",
        ),
    ] {
        check(
            &format!(r#"{{"@context":{{}},"@graph":[{node}]}}"#),
            "",
            code,
            wording,
            Some(subject),
        );
    }
}

#[test]
fn modeled_property_collisions_and_wrong_shapes_name_the_excerpted_owner() {
    for (fields, wording) in [
        (
            r#""alias":false,"S231:isConditionalComponent":false"#,
            "twice",
        ),
        (r#""alias":[] "#, "does not fit"),
    ] {
        check(
            &format!(
                r#"{{"@context":{{"alias":"http://data.ashrae.org/S231#isConditionalComponent"}},"@graph":[{{"@id":"~",{fields}}}]}}"#
            ),
            "urn:",
            DiagCode::MalformedDocument,
            wording,
            Some("~"),
        );
    }
}

#[test]
fn a_property_reread_keeps_the_expected_type_after_quoting_the_invalid_value() {
    // serde supplies a Debug spelling of the offending string inside the error detail.
    let lead = "x".repeat(60);
    for (value, shown) in [
        (
            format!("{lead}界{}", "z".repeat((1 << 20) - 66)),
            format!("{lead}…"),
        ),
        ("x\u{202e}z".to_owned(), "x\\u{202e}z".to_owned()),
    ] {
        let document = format!(
            r#"{{"@context":{{"alias":"http://data.ashrae.org/S231#isArray"}},"@graph":[{{"@id":"urn:n","alias":"{value}"}}]}}"#
        );
        let Err(CxfError::Validation {
            diagnostics: refused,
            ..
        }) = import_cxf(document.as_bytes(), &ResolveOptions::default())
        else {
            panic!("typed refusal")
        };
        assert_eq!(refused.len(), 1);
        let d = &refused[0];
        assert_eq!(d.code, DiagCode::MalformedDocument);
        assert_eq!(d.subject.as_deref(), Some("urn:n"));
        assert!(
            d.message.len() < 512
                && d.message.ends_with(&format!(
                    "invalid type: string \"{shown}\", expected a boolean"
                ))
        );
    }
}

#[test]
fn typing_and_unread_property_errors_name_the_displayed_owner() {
    for (field, code, wording) in [
        (
            r#""qudt:hasUnit":{}"#,
            DiagCode::MalformedDocument,
            "does not bind",
        ),
        (
            r#""@type":"invalid""#,
            DiagCode::RelativeIri,
            "relative IRI",
        ),
        (
            r#""@type":" S231:Real""#,
            DiagCode::MalformedDocument,
            "whitespace",
        ),
        (
            r#""@type":"S231:NoSuchTerm""#,
            DiagCode::MalformedDocument,
            "no term",
        ),
        (
            r#""@type":"s231:Real""#,
            DiagCode::VocabularyNamespaceMismatch,
            "another letter case",
        ),
        (
            r#""@type":"https://data.ashrae.org/S231#Real""#,
            DiagCode::VocabularyNamespaceMismatch,
            "read only",
        ),
        (
            r#""@type":" s231:Real""#,
            DiagCode::MalformedDocument,
            "whitespace",
        ),
        (
            r#""@type":"S231:R\u202eeal""#,
            DiagCode::MalformedDocument,
            "U+202E",
        ),
        (
            r#""@type":"S231:Buildings.Controls.OBC.CDL.Reals.NoSuchClass""#,
            DiagCode::ClassNotFound,
            "registered block class",
        ),
        (
            r#""S231:value":{"@type":"double","@value":"1"}"#,
            DiagCode::RelativeIri,
            "datatype",
        ),
    ] {
        let doc = format!(r#"{{"@context":{{}},"@graph":[{{"@id":"~",{field}}}]}}"#);
        check(&doc, "urn:", code, wording, Some("~"));
    }
}

#[test]
fn malformed_and_foreign_keys_use_the_same_display_subject() {
    for (key, code, words) in [
        (r"ke\u202ey", DiagCode::MalformedDocument, "U+202E"),
        ("S231:MIN", DiagCode::MalformedDocument, "letter case"),
        ("min", DiagCode::MalformedDocument, "no prefix"),
        (":min", DiagCode::MalformedDocument, "no property"),
        ("S231:mi n", DiagCode::MalformedDocument, "inside"),
        (
            " S231:min",
            DiagCode::MalformedDocument,
            "surrounding whitespace",
        ),
        (
            " qudt:hasUnit",
            DiagCode::MalformedDocument,
            "surrounding whitespace",
        ),
        (
            "https://qudt.org/schema/qudt#hasUnit",
            DiagCode::VocabularyNamespaceMismatch,
            "read only",
        ),
        (
            "https://data.ashrae.org/S231#min",
            DiagCode::VocabularyNamespaceMismatch,
            "read only",
        ),
    ] {
        let doc = format!(r#"{{"@context":{{}},"@graph":[{{"@id":"~","{key}":0}}]}}"#);
        check(&doc, "urn:", code, words, Some("~"));
    }
}

#[test]
fn invalid_json_shapes_quote_the_raw_value_on_a_utf8_boundary() {
    // Both refusals quote a JSON array as written, including its opening bracket and quote.
    let lead = "x".repeat(58);
    let long = format!("{lead}界{}", "z".repeat((1 << 20) - 64));
    for (field, shown) in [
        (long, format!("[\"{lead}…")),
        ("x\u{202e}z".to_owned(), "[\"x\\u{202E}z\"]".to_owned()),
    ] {
        for (context, subject) in [
            (format!(r#"{{"term":["{field}"]}}"#), Some("term")),
            (format!(r#"[["{field}"]]"#), None),
        ] {
            let doc = format!(r#"{{"@context":{context},"@graph":[]}}"#);
            let Err(CxfError::Validation {
                diagnostics: refused,
                ..
            }) = import_cxf(doc.as_bytes(), &ResolveOptions::default())
            else {
                panic!("typed refusal")
            };
            assert_eq!(refused.len(), 1);
            let d = &refused[0];
            assert_eq!(d.code, DiagCode::MalformedDocument);
            assert_eq!(d.subject.as_deref(), subject);
            assert!(d.message.len() < 256 && d.message.ends_with(&format!("got `{shown}`")));
        }
    }
}

#[test]
fn an_iri_shaped_term_is_judged_in_full_even_when_its_display_matches_its_binding() {
    let lead = format!("p:{}", "x".repeat(506));
    let term = format!("{lead}界{}", "z".repeat((1 << 20) - 66));
    let binding = format!("{term}other");
    for (context, code, wording) in [
        (
            format!(r#"{{"{term}":"{binding}"}}"#),
            DiagCode::MalformedDocument,
            "invalid IRI mapping",
        ),
        (
            format!(r#"[{{"{term}":"{term}"}},{{"p":"urn:p"}}]"#),
            DiagCode::NonSubsetConstruct,
            "a later context map",
        ),
    ] {
        let doc = format!(r#"{{"@context":{context},"@graph":[]}}"#);
        let Err(CxfError::Validation {
            diagnostics: refused,
            ..
        }) = import_cxf(doc.as_bytes(), &ResolveOptions::default())
        else {
            panic!("typed refusal")
        };
        assert_eq!(refused.len(), 1);
        let d = &refused[0];
        assert_eq!(d.code, code);
        assert!(
            d.message.len() < 2048
                && d.message.contains(wording)
                && d.message.contains(&format!("`{lead}…`"))
        );
        assert_eq!(d.subject.as_deref(), Some(format!("{lead}…").as_str()));
    }
    // A bidi control in either mapping is refused before the consistency checks run.
    for context in [
        r#"{"p:x\u202ez":"urn:b"}"#,
        r#"[{"p:x\u202ez":"p:x\u202ez"},{"p":"urn:p"}]"#,
    ] {
        let doc = format!(r#"{{"@context":{context},"@graph":[]}}"#);
        let Err(CxfError::Validation {
            diagnostics: refused,
            ..
        }) = import_cxf(doc.as_bytes(), &ResolveOptions::default())
        else {
            panic!("typed refusal")
        };
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].code, DiagCode::MalformedDocument);
        assert_eq!(refused[0].subject.as_deref(), Some("p:x\\u{202E}z"));
        assert!(refused[0].message.contains("U+202E") && !refused[0].message.contains('\u{202e}'));
    }
}

#[test]
fn distinct_node_ids_with_identical_excerpts_still_resolve() {
    let model = include_str!("fixtures/minimal_loop.jsonld");
    let prefix = format!("http://example.org#{}", "a".repeat(512));
    let doc = model.replace("http://example.org#MinLoop", &prefix);
    let (graph, report) =
        import_cxf(doc.as_bytes(), &ResolveOptions::default()).expect("distinct IDs");
    assert!(report.diagnostics.is_empty());
    assert_eq!(graph.blocks.len(), 5);
}

#[test]
fn duplicate_ids_display_both_fields_and_sort_by_the_complete_identity() {
    let prefix = format!("urn:{}", "x".repeat(132));
    let first = format!("{prefix}a");
    let last = format!("{prefix}z");
    assert_eq!(first.len(), 137);
    for (a, z, shown_a, shown_z) in [
        (first.clone(), last.clone(), first, last),
        {
            let prefix = format!("urn:{}", "x".repeat((1 << 20) - 5));
            let shown = format!("{}…", &prefix[..509]);
            (
                format!("{prefix}a"),
                format!("{prefix}z"),
                shown.clone(),
                shown,
            )
        },
        (
            "urn:a\u{202e}".into(),
            "urn:z\u{202e}".into(),
            r"urn:a\u{202E}".into(),
            r"urn:z\u{202E}".into(),
        ),
    ] {
        let document = serde_json::json!({"@context": {}, "@graph": [
            {"@id": z}, {"@id": a}, {"@id": z}, {"@id": a}
        ]});
        let Err(CxfError::Validation {
            diagnostics: findings,
            ..
        }) = import_cxf(document.to_string().as_bytes(), &ResolveOptions::default())
        else {
            panic!("expected duplicates");
        };
        assert_eq!(findings.len(), 2);
        for (finding, shown, indices) in [
            (&findings[0], shown_a, "1 and 3"),
            (&findings[1], shown_z, "0 and 2"),
        ] {
            assert_eq!(finding.code, DiagCode::DuplicateId);
            assert_eq!(finding.subject.as_deref(), Some(shown.as_str()));
            assert_eq!(
                finding.message,
                format!("duplicate @id `{shown}` on @graph nodes {indices}")
            );
        }
    }
}

#[test]
fn controls_are_visible_once_in_the_node_subject_and_message() {
    let document = br#"{"@context":{},"@graph":[{"@id":"urn:a\u0000\u001b\rz","k":1,"k":2}]}"#;
    let Err(CxfError::Validation {
        diagnostics: findings,
        ..
    }) = import_cxf(document, &ResolveOptions::default())
    else {
        panic!("expected repeated key");
    };
    let shown = r"urn:a\u{0000}\u{001B}\u{000D}z";
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].subject.as_deref(), Some(shown));
    assert!(
        findings[0]
            .message
            .starts_with(&format!("node `{shown}` writes the key `k`"))
    );
}

#[test]
fn expression_errors_bound_each_authored_field_before_formatting_it() {
    let name = "p".repeat(513);
    let id = format!("{}…", "p".repeat(509));
    let integer = "9".repeat(65);
    let string = format!("\\t{}", "x".repeat(64));
    let debug_string = format!(r#""\t{}…""#, "x".repeat(60));
    for (expr, detail) in [
        (name.clone(), format!("unknown identifier: {id}")),
        (
            format!("{name}()"),
            format!("unsupported function in binding: {id}"),
        ),
        (
            integer,
            format!("integer literal out of range \"{}…\"", "9".repeat(61)),
        ),
        (
            format!("1 {name}"),
            format!("after a complete expression: Name(\"{id}\")"),
        ),
        (
            format!("1 \"{string}\""),
            format!("after a complete expression: Str({debug_string})"),
        ),
        (
            format!("{{1 for \"{string}\" in 1:2}}"),
            format!("expected a comprehension iterator name, found Str({debug_string})"),
        ),
        (
            format!("{{1 for {name}.i in 1:2}}"),
            format!("found qualified name '{id}'"),
        ),
        (
            format!("{name}(1 for i in 1:2)"),
            format!("'{id}' does not take a reduction expression"),
        ),
    ] {
        let mut model: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/minimal_loop.jsonld")).expect("fixture");
        let owner = "http://example.org#MinLoop.con.k";
        let parameter = model["@graph"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|node| node["@id"] == owner)
            .unwrap();
        parameter["S231:value"] = expr.into();
        let Err(CxfError::Validation {
            diagnostics: findings,
            ..
        }) = import_cxf(model.to_string().as_bytes(), &ResolveOptions::default())
        else {
            panic!("expected a grounding refusal");
        };
        assert!(
            findings.iter().any(|d| d.code == DiagCode::GroundingFailed
                && d.subject.as_deref() == Some(owner)
                && d.message.contains(&detail)),
            "{findings:?}"
        );
    }
}
