//! The node budget's count, at a small limit (issue #808). What the budget costs a read, and its
//! edge at [`MAX_DOCUMENT_NODES`] through the facade, are pinned by `oce-api`'s
//! `tests/cxf_node_cost.rs`.

use oce_diag::DiagCode;

use super::{MAX_DOCUMENT_NODES, graph_exceeds, refuse_past};
use crate::{CxfError, ResolveOptions, import_cxf};

const CONTEXT: &str = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;

/// A document whose `@graph` holds `count` copies of `element`, with `before` and `after` written
/// around the `@graph` key.
fn document(before: &str, element: &str, count: usize, after: &str) -> Vec<u8> {
    let elements = vec![element; count].join(",");
    format!(r#"{{{before}"@graph":[{elements}]{after}}}"#).into_bytes()
}

#[test]
fn the_limit_is_admitted_and_one_node_more_is_refused() {
    for element in [
        "{}",
        r#"{"@id":"urn:a"}"#,
        r#"{"@id":"urn:a","x":[[],{"y":"]"}]}"#,
    ] {
        for limit in [0, 1, 7, 8] {
            let at = document(&format!("{CONTEXT},"), element, limit, "");
            let past = document(&format!("{CONTEXT},"), element, limit + 1, "");
            assert!(!graph_exceeds(&at, limit), "{element} x {limit}");
            assert!(graph_exceeds(&past, limit), "{element} x {}", limit + 1);
        }
    }
}

#[test]
fn a_refusal_is_one_resource_limit_error_with_no_subject() {
    let past = document(&format!("{CONTEXT},"), "{}", 9, "");
    let Err(CxfError::Validation(diagnostics)) = refuse_past(&past, 8) else {
        panic!("nine nodes are past a budget of eight");
    };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    assert_eq!(diagnostics[0].subject, None);
    assert!(
        diagnostics[0]
            .message
            .starts_with("CXF @graph lists more than 8 nodes"),
        "{}",
        diagnostics[0].message
    );
    assert!(refuse_past(&document(&format!("{CONTEXT},"), "{}", 8, ""), 8).is_ok());
}

#[test]
fn only_the_top_level_graph_array_is_counted() {
    // Keys before and after `@graph`, a `@graph` nested in a value and an escaped spelling of a
    // nested key are skipped; nested arrays inside an element are one element.
    let nested = r#""x":{"@graph":[{},{},{},{},{},{},{},{},{}]},"@graph2":[1,2,3,4,5,6,7,8,9],"#;
    let at = document(
        &format!("{CONTEXT},{nested}"),
        "[{},{},{}]",
        8,
        r#","y":[{},{},{}]"#,
    );
    assert!(!graph_exceeds(&at, 8));
    let past = document(
        &format!("{CONTEXT},{nested}"),
        "[{},{},{}]",
        9,
        r#","y":[{},{},{}]"#,
    );
    assert!(graph_exceeds(&past, 8));
}

#[test]
fn a_graph_key_spelled_with_an_escape_is_counted_as_the_parse_reads_it() {
    let past = format!(r#"{{{CONTEXT},"@graph":[{}]}}"#, ["{}"; 9].join(","));
    assert!(graph_exceeds(past.as_bytes(), 8));
    // The parse reads that key as `@graph` too.
    let doc = crate::parse_document(past.as_bytes()).expect("parses");
    assert_eq!(doc.graph.len(), 9);
}

#[test]
fn what_the_count_cannot_read_is_left_to_the_parse() {
    // No object, a `@graph` that is no array, and malformed JSON before the limit: no budget
    // refusal, and the parse reports each.
    let cases: [&[u8]; 5] = [
        b"[{},{},{},{},{},{},{},{},{}]",
        br#"{"@context":{},"@graph":"x"}"#,
        br#"{"@context":{},"@graph":{"a":[{},{},{},{},{},{},{},{},{}]}}"#,
        br#"{"@context":{},"@graph":[{},{},{},{} {},{},{},{},{}]}"#,
        b"",
    ];
    for bytes in cases {
        assert!(
            !graph_exceeds(bytes, 8),
            "{}",
            String::from_utf8_lossy(bytes)
        );
        assert!(
            matches!(
                import_cxf(bytes, &ResolveOptions::default()),
                Err(CxfError::Json(_))
            ),
            "{}",
            String::from_utf8_lossy(bytes)
        );
    }
    // Malformed JSON after the element past the limit: the budget refuses first.
    let mut late = document(&format!("{CONTEXT},"), "{}", 9, "");
    late.truncate(late.len() - 2);
    late.extend_from_slice(b",}");
    assert!(graph_exceeds(&late, 8));
}

#[test]
fn a_second_graph_is_refused_by_the_parse_before_its_elements_are_read() {
    // Only the first `@graph` is counted, because the parse refuses the second one as a duplicate
    // key before it reads anything in it: a budget-sized second array costs nothing either way.
    let second = vec!["{}"; MAX_DOCUMENT_NODES + 1].join(",");
    let bytes = format!(r#"{{{CONTEXT},"@graph":[{{}}],"@graph":[{second}]}}"#);
    assert!(!graph_exceeds(bytes.as_bytes(), MAX_DOCUMENT_NODES));
    let Err(CxfError::Json(error)) = import_cxf(bytes.as_bytes(), &ResolveOptions::default())
    else {
        panic!("a second @graph is malformed JSON-LD for the DTO");
    };
    assert!(
        error.to_string().contains("duplicate field `@graph`"),
        "{error}"
    );
}

#[test]
fn import_refuses_a_graph_past_the_budget_before_parsing_it() {
    // Past the budget with elements the parse would refuse: the budget is the refusal.
    let past = document(&format!("{CONTEXT},"), "7", MAX_DOCUMENT_NODES + 1, "");
    let Err(CxfError::Validation(diagnostics)) = import_cxf(&past, &ResolveOptions::default())
    else {
        panic!("past the budget");
    };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    assert!(
        diagnostics[0]
            .message
            .starts_with("CXF @graph lists more than 65536 nodes"),
        "{}",
        diagnostics[0].message
    );
    // At the budget, the same elements reach the parse, which refuses their shape.
    let at = document(&format!("{CONTEXT},"), "7", MAX_DOCUMENT_NODES, "");
    assert!(matches!(
        import_cxf(&at, &ResolveOptions::default()),
        Err(CxfError::Json(_))
    ));
}

#[test]
fn the_budget_is_two_to_the_sixteenth() {
    assert_eq!(MAX_DOCUMENT_NODES, 65_536);
    assert!(MAX_DOCUMENT_NODES.is_power_of_two());
}
