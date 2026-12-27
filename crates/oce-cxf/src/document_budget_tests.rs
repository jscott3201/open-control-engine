//! The node budget's count, at a small limit (issue #808). What the budget costs a read, and its
//! edge at [`MAX_DOCUMENT_NODES`] through the facade, are pinned by `oce-api`'s
//! `tests/cxf_node_cost.rs`. The other two budgets' counts are pinned in
//! `document_budget_values_tests.rs`.

use oce_diag::DiagCode;

use super::{Budget, Limits, MAX_DOCUMENT_NODES, crossed};
use crate::{CxfError, ResolveOptions, import_cxf};

/// The node budget alone at `nodes`, the other two out of reach.
fn nodes(nodes: usize) -> Limits {
    Limits {
        nodes,
        list_elements: usize::MAX,
        json_values: usize::MAX,
    }
}

/// Whether `bytes` lists more than `limit` nodes, by the pass's count.
fn graph_exceeds(bytes: &[u8], limit: usize) -> bool {
    crossed(bytes, nodes(limit)) == Some(Budget::Nodes)
}

/// The pass's refusal of `bytes` at a node budget of `limit`.
fn refuse_past(bytes: &[u8], limit: usize) -> Result<(), CxfError> {
    super::refuse_past(bytes, nodes(limit))
}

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
    let Err(CxfError::Validation { diagnostics }) = refuse_past(&past, 8) else {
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

/// The backslash, built from its code point so that no editor or tool can turn the escapes below
/// into the characters they stand for (the first copy of these tests lost every one that way).
const BACKSLASH: char = '\u{5c}';

/// `key` as a JSON string body with each character `escaped` picks written as a `\u` escape of
/// four hex digits.
fn spelled(key: &str, escaped: impl Fn(char) -> bool) -> String {
    key.chars()
        .map(|c| {
            if escaped(c) {
                format!("{BACKSLASH}u{:04x}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// Assert `document` carries an escape, so a test of escapes cannot silently test none.
fn assert_escaped(document: &[u8]) {
    assert!(
        document.contains(&b'\x5c'),
        "the document holds no backslash: {}",
        String::from_utf8_lossy(document)
    );
}

#[test]
fn only_the_top_level_graph_array_is_counted() {
    // Keys before and after `@graph`, a `@graph` nested in a value (written once plainly and once
    // with its `@` escaped) and a key that is `@graph` and more are skipped; nested arrays inside
    // an element are one element.
    let nested_escaped = spelled("@graph", |c| c == '@');
    let nested = format!(
        r#""x":{{"@graph":[{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}]}},"z":{{"{nested_escaped}":[{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}]}},"@graph2":[1,2,3,4,5,6,7,8,9],"#
    );
    let at = document(
        &format!("{CONTEXT},{nested}"),
        "[{},{},{}]",
        8,
        r#","y":[{},{},{}]"#,
    );
    assert_escaped(&at);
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
fn a_graph_key_spelled_with_escapes_is_counted_as_the_parse_reads_it() {
    // `@graph` with its `@` escaped, and with every character escaped.
    for key in [spelled("@graph", |c| c == '@'), spelled("@graph", |_| true)] {
        let with = |count: usize| {
            format!(r#"{{{CONTEXT},"{key}":[{}]}}"#, vec!["{}"; count].join(",")).into_bytes()
        };
        let (at, past) = (with(8), with(9));
        assert_escaped(&past);
        assert!(!graph_exceeds(&at, 8), "{key}");
        assert!(graph_exceeds(&past, 8), "{key}");
        // The parse reads that key as `@graph` too.
        let doc = crate::parse_document(&past).expect("parses");
        assert_eq!(doc.graph.len(), 9, "{key}");
    }
}

/// A document whose first `@graph` element is `first` and whose `count - 1` others are `{}`.
fn after(first: &[u8], count: usize) -> Vec<u8> {
    let mut bytes = format!("{{{CONTEXT},\"@graph\":[").into_bytes();
    bytes.extend_from_slice(first);
    for _ in 1..count {
        bytes.extend_from_slice(b",{}");
    }
    bytes.extend_from_slice(b"]}");
    bytes
}

#[test]
fn the_count_reads_syntax_alone_where_it_skips_and_counts_past_what_only_the_parse_refuses() {
    // Where the count skips a value (an `@id`, a modeled scalar, a reference's `@id`, a typed
    // literal's `@value`), it reads it by its JSON syntax alone (serde_json's `ignore_value`): it
    // does not check a string's UTF-8 or a `\u` escape's code point, a number's range or how deep
    // the nesting goes. The parse refuses all four; a document past the budget is refused for the
    // budget whatever such a value holds, and at the budget the parse refuses the element.
    let lone_surrogate = format!(r#"{{"@id":"{BACKSLASH}ud800"}}"#);
    let deep = format!(
        r#"{{"S231:isFinal":{}{}}}"#,
        "[".repeat(200),
        "]".repeat(200)
    );
    let invalid_utf8: Vec<u8> = [&br#"{"@id":""#[..], &[0xff], br#""}"#].concat();
    let reference: Vec<u8> = [&br#"{"S231:hasInput":[{"@id":""#[..], &[0xff], br#""}]}"#].concat();
    let cases: [(&str, Vec<u8>); 6] = [
        ("invalid UTF-8", invalid_utf8),
        ("a lone surrogate", lone_surrogate.into_bytes()),
        (
            "a number out of range",
            br#"{"S231:numberDimensions":1e999}"#.to_vec(),
        ),
        ("nesting 200 deep", deep.into_bytes()),
        ("invalid UTF-8 in a reference's @id", reference),
        (
            "a number out of range as a typed literal's @value",
            br#"{"S231:value":{"@value":1e999,"@type":"t"}}"#.to_vec(),
        ),
    ];
    for (what, first) in cases {
        let (at, past) = (after(&first, 8), after(&first, 9));
        assert!(!graph_exceeds(&at, 8), "{what}");
        assert!(graph_exceeds(&past, 8), "{what}");
        assert!(
            matches!(crate::parse_document(&at), Err(CxfError::Json { .. })),
            "{what}: the parse refuses it"
        );
        let Err(CxfError::Validation { diagnostics }) =
            refuse_past(&after(&first, MAX_DOCUMENT_NODES + 1), MAX_DOCUMENT_NODES)
        else {
            panic!("{what}: past the budget");
        };
        assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    }
}

#[test]
fn where_the_count_looks_inside_a_value_the_parse_refuses_ends_it_with_the_parse() {
    // A value held as plain JSON is read as the parse reads it (issue #847), so a number out of
    // range, a string that is no UTF-8 or a lone surrogate, and nesting past the parse's 127
    // levels end the count exactly where they end the parse: nothing after them is built, and the
    // parse refuses the document.
    let deep = format!(r#"{{"x":{}{}}}"#, "[".repeat(200), "]".repeat(200));
    let invalid_utf8: Vec<u8> = [&br#"{"x":""#[..], &[0xff], br#""}"#].concat();
    let cases: [(&str, Vec<u8>); 4] = [
        ("a number out of range", br#"{"x":1e999}"#.to_vec()),
        ("nesting 200 deep", deep.into_bytes()),
        ("invalid UTF-8", invalid_utf8),
        (
            "a lone surrogate",
            format!(r#"{{"x":"{BACKSLASH}ud800"}}"#).into_bytes(),
        ),
    ];
    for (what, first) in cases {
        let past = after(&first, MAX_DOCUMENT_NODES + 1);
        assert_eq!(crossed(&past, nodes(MAX_DOCUMENT_NODES)), None, "{what}");
        assert!(
            matches!(
                import_cxf(&past, &ResolveOptions::default()),
                Err(CxfError::Json { .. })
            ),
            "{what}: the parse refuses it"
        );
    }
    // Nesting the parse reads, 127 containers in all, is counted past.
    let deepest = format!(r#"{{"x":{}{}}}"#, "[".repeat(124), "]".repeat(124));
    assert!(crate::parse_document(&after(deepest.as_bytes(), 1)).is_ok());
    assert!(graph_exceeds(&after(deepest.as_bytes(), 9), 8));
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
                Err(CxfError::Json { .. })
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
    let Err(CxfError::Json { source: error }) =
        import_cxf(bytes.as_bytes(), &ResolveOptions::default())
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
    let Err(CxfError::Validation { diagnostics }) = import_cxf(&past, &ResolveOptions::default())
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
        Err(CxfError::Json { .. })
    ));
}

#[test]
fn the_budget_is_two_to_the_sixteenth() {
    assert_eq!(MAX_DOCUMENT_NODES, 65_536);
    assert!(MAX_DOCUMENT_NODES.is_power_of_two());
}
