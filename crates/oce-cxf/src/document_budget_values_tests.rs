//! The list-element and JSON-value counts, at small limits, against a second count made from the
//! parsed `serde_json::Value`, and against what the parsed DTO holds (issue #847). What the
//! budgets cost a read, and their edges at [`MAX_DOCUMENT_LIST_ELEMENTS`] and
//! [`MAX_DOCUMENT_JSON_VALUES`] through the facade, are pinned by `oce-api`'s
//! `tests/cxf_value_content_cost.rs`.

use oce_diag::DiagCode;
use serde_json::Value;

use super::{
    Budget, Limits, MAX_DOCUMENT_JSON_VALUES, MAX_DOCUMENT_LIST_ELEMENTS, counted, crossed,
};
use crate::dto::{Context, CxfDocument, CxfValue, OneOrMany, TermAttr};
use crate::{CxfError, JsonMembers, JsonText, ResolveOptions, import_cxf};

const CONTEXT: &str = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;

/// The JSON values [`CONTEXT`] holds: its one member.
const CONTEXT_VALUES: usize = 1;

/// A document of `nodes`, with `top` written as further top-level members (each with a leading
/// comma, or empty).
fn document(nodes: &[&str], top: &str) -> Vec<u8> {
    format!(r#"{{{CONTEXT},"@graph":[{}]{top}}}"#, nodes.join(",")).into_bytes()
}

/// The values inside `value`, not itself: each element and each member's value, at any depth.
fn inside(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.iter().map(|item| 1 + inside(item)).sum(),
        Value::Object(members) => members.values().map(|member| 1 + inside(member)).sum(),
        _ => 0,
    }
}

/// The members of `object` other than `modeled`, each with what it holds.
fn extras(object: &serde_json::Map<String, Value>, modeled: &[&str]) -> usize {
    object
        .iter()
        .filter(|(key, _)| !modeled.contains(&key.as_str()))
        .map(|(_, value)| 1 + inside(value))
        .sum()
}

/// The elements of a value's list, and of every list nested in them.
fn literal_elements(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.iter().map(|item| 1 + literal_elements(item)).sum(),
        _ => 0,
    }
}

/// The JSON values of a value (`S231:value` and the like): its typed literals' other members, at
/// any depth of its lists.
fn literal_values(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.iter().map(literal_values).sum(),
        Value::Object(members) => extras(members, &["@value", "@type"]),
        _ => 0,
    }
}

/// The JSON values of a reference.
fn reference_values(value: &Value) -> usize {
    match value {
        Value::Object(members) => extras(members, &["@id"]),
        _ => 0,
    }
}

/// The JSON values of a term.
fn term_values(value: &Value) -> usize {
    let string = |members: &serde_json::Map<String, Value>, key: &str| {
        members.get(key).is_some_and(Value::is_string)
    };
    match value {
        Value::String(_) | Value::Null => 0,
        Value::Object(members) if string(members, "@value") && string(members, "@type") => {
            extras(members, &["@value", "@type"])
        }
        Value::Object(members) if string(members, "@id") => extras(members, &["@id"]),
        other => 1 + inside(other),
    }
}

/// The three counts of a document with no repeated key, made from its `serde_json::Value` by the
/// rules the budgets' rustdoc states: the second count the pass is held to.
fn oracle(bytes: &[u8]) -> [usize; 3] {
    let document: Value = serde_json::from_slice(bytes).expect("the document is JSON");
    let Value::Object(top) = document else {
        panic!("an object");
    };
    let (mut nodes, mut lists, mut values) = (0, 0, 0);
    for (key, value) in &top {
        match key.as_str() {
            "@graph" => {
                let Value::Array(graph) = value else {
                    panic!("a @graph array");
                };
                nodes = graph.len();
                for node in graph.iter().filter_map(Value::as_object) {
                    for (key, value) in node {
                        let (l, v) = node_member(key, value);
                        lists += l;
                        values += v;
                    }
                }
            }
            "@context" => values += inside(value),
            _ => values += 1 + inside(value),
        }
    }
    [nodes, lists, values]
}

/// The list elements and JSON values of a node's member.
fn node_member(key: &str, value: &Value) -> (usize, usize) {
    let length = |value: &Value| value.as_array().map_or(0, Vec::len);
    match key {
        "@type" | "S231:label" => (length(value), 0),
        "S231:hasInput" | "S231:hasOutput" | "S231:hasParameter" | "S231:hasConstant"
        | "S231:containsBlock" | "S231:hasInstance" | "S231:isConnectedTo" => match value {
            Value::Array(items) => (items.len(), items.iter().map(reference_values).sum()),
            other => (0, reference_values(other)),
        },
        "S231:isOfDataType" => (0, reference_values(value)),
        "S231:value" | "S231:min" | "S231:max" | "S231:nominal" => {
            (literal_elements(value), literal_values(value))
        }
        "S231:unit" | "S231:quantity" | "S231:displayUnit" => (0, term_values(value)),
        "@id"
        | "S231:accessSpecifier"
        | "S231:isFinal"
        | "S231:isArray"
        | "S231:numberDimensions"
        | "S231:sizeOfDimensions"
        | "S231:hasFmuPath"
        | "S231:isConditionalComponent"
        | "S231:conditionalExpression"
        | "S231:isReplaceable" => (0, 0),
        _ => (0, 1 + inside(value)),
    }
}

/// Nodes of every shape the counts tell apart.
const NODES: &[&str] = &[
    "{}",
    r#"{"@id":"urn:a","@type":["a","b","c"],"S231:label":["x","y"]}"#,
    r#"{"@id":"urn:a","@type":"a","S231:label":"x"}"#,
    r#"{"S231:hasInput":[{"@id":"a"},{"@id":"b","x":[1,{"y":2}]}],"S231:hasOutput":{"@id":"c","z":{}}}"#,
    r#"{"S231:hasParameter":[],"S231:hasConstant":[{"@id":"a"}],"S231:containsBlock":[{"@id":"a"},{"@id":"b"}],"S231:hasInstance":[{"@id":"i"}],"S231:isConnectedTo":[{"@id":"t","@index":1}]}"#,
    r#"{"S231:isOfDataType":{"@id":"S231:Real","k":[1,2,3]}}"#,
    r#"{"S231:value":[0,[1,[2,3]],[],{"@value":"1","@type":"t","x":[4,5]}],"S231:min":[1],"S231:max":{"@value":"1","@type":"t"},"S231:nominal":2}"#,
    r#"{"S231:value":{"@value":"1","@type":"t","@context":{"a":"b"},"y":null}}"#,
    r#"{"S231:unit":"K","S231:quantity":{"@value":"T","@type":"t","x":1},"S231:displayUnit":{"@id":"unit:K","y":[1]}}"#,
    r#"{"S231:unit":{"@value":"K"},"S231:quantity":[1,[2]],"S231:displayUnit":5}"#,
    r#"{"S231:unit":{"@value":1,"@type":"t","@id":"u"},"S231:quantity":true,"S231:displayUnit":null}"#,
    r#"{"S231:unit":{"@id":5,"x":{}},"S231:quantity":{},"S231:displayUnit":{"@value":"K","@type":"t","@id":"u"}}"#,
    r#"{"@id":"urn:a","S231:isFinal":true,"S231:numberDimensions":1,"S231:sizeOfDimensions":"(2)","S231:accessSpecifier":"public","S231:hasFmuPath":"p","S231:isConditionalComponent":false,"S231:conditionalExpression":"c","S231:isReplaceable":false,"S231:isArray":true}"#,
    r#"{"cdlLineNumStart":1,"x":[[],{},[0,{"a":[{"b":{}}]}]],"@context":{"x":"urn:x"},"@graph":[1]}"#,
    r#"{"http://data.ashrae.org/S231#value":[1,2,3],"S231:hasUnit":{"@id":"unit:K"}}"#,
    "[1,2,3]",
    "7",
];

/// The values held as plain JSON in `map`: each member's value with what it holds.
fn map_values(map: &JsonMembers) -> usize {
    map.iter().map(|(_, value)| 1 + inside_text(value)).sum()
}

/// The values inside the value `text` holds.
fn inside_text(text: &JsonText) -> usize {
    inside(&text.to_value().expect("held text parses"))
}

/// The list elements and plain-JSON values a parsed value holds.
fn literal_held(value: &CxfValue) -> (usize, usize) {
    match value {
        CxfValue::List(items) => items
            .iter()
            .fold((items.len(), 0), |(lists, values), item| {
                let (l, v) = literal_held(item);
                (lists + l, values + v)
            }),
        CxfValue::Typed(typed) => (0, map_values(&typed.extra)),
        _ => (0, 0),
    }
}

/// What the parsed DTO holds, counted from the DTO itself rather than from the bytes or a
/// `serde_json::Value`: its nodes, the elements of its modeled lists and its plain-JSON values.
/// The DTO keeps one of a repeated key where the pass counts each, so the pass counts at least
/// this; with no repeated key, exactly this.
fn held(document: &CxfDocument) -> [usize; 3] {
    let mut values = match &document.context {
        Context::Map(map) => map_values(map),
        Context::List(entries) => entries.iter().map(|entry| 1 + inside_text(entry)).sum(),
        Context::Iri(_) => 0,
    } + map_values(&document.other);
    let mut lists = 0;
    for node in &document.graph {
        values += map_values(&node.other);
        for strings in [&node.r#type, &node.label].into_iter().flatten() {
            lists += match strings {
                OneOrMany::Many(items) => items.len(),
                OneOrMany::One(_) | OneOrMany::None => 0,
            };
        }
        for edge in [
            &node.has_input,
            &node.has_output,
            &node.has_parameter,
            &node.has_constant,
            &node.contains_block,
            &node.has_instance,
            &node.is_connected_to,
        ] {
            if let OneOrMany::Many(references) = edge {
                lists += references.len();
            }
            values += edge.iter().map(|r| map_values(&r.other)).sum::<usize>();
        }
        values += node
            .is_of_data_type
            .as_ref()
            .map_or(0, |r| map_values(&r.other));
        for value in [&node.value, &node.min, &node.max, &node.nominal]
            .into_iter()
            .flatten()
        {
            let (l, v) = literal_held(value);
            lists += l;
            values += v;
        }
        for term in [&node.unit, &node.quantity, &node.display_unit]
            .into_iter()
            .flatten()
        {
            values += match &**term {
                TermAttr::Bare(_) => 0,
                TermAttr::Typed { extra, .. } | TermAttr::Iri { extra, .. } => map_values(extra),
                TermAttr::Other(value) => 1 + inside_text(value),
            };
        }
    }
    [document.graph.len(), lists, values]
}

/// Assert the pass counts `bytes` at least as holding what its parsed DTO holds, when it parses.
fn assert_counts_cover_the_dto(bytes: &[u8], what: &str) {
    if let Ok(document) = crate::parse_document(bytes) {
        let (pass, dto) = (counted(bytes), held(&document));
        assert!(
            pass.iter().zip(dto).all(|(p, d)| *p >= d),
            "{what}: the pass counted {pass:?}, the DTO holds {dto:?}"
        );
    }
}

#[test]
fn every_count_covers_what_the_parsed_dto_holds() {
    // The repeated keys of `a_repeated_key_counts_each_time_it_is_written` included, which the
    // DTO holds once.
    for node in NODES {
        assert_counts_cover_the_dto(&document(&[node, node], ""), node);
    }
    let repeated = document(
        &[r#"{"x":[1,2],"x":[3],"S231:unit":{"@id":"u","@id":"v"}}"#],
        "",
    );
    assert_counts_cover_the_dto(&repeated, "repeated keys");
    for path in corpus() {
        let bytes = std::fs::read(&path).expect("the document reads");
        assert_counts_cover_the_dto(&bytes, &path.display().to_string());
    }
}

#[test]
fn every_count_equals_the_count_made_from_the_parsed_document() {
    let tops = [
        "",
        r#","x":[1,{"y":[2]}],"z":"s""#,
        r#","@type":["a"],"S231:value":[1]"#,
    ];
    for top in tops {
        for node in NODES {
            let bytes = document(&[node, node], top);
            assert_eq!(counted(&bytes), oracle(&bytes), "{node} {top}");
        }
        let bytes = document(NODES, top);
        assert_eq!(counted(&bytes), oracle(&bytes), "all {top}");
    }
    // The `@context` as an object, a list and a string: its members or elements, never itself.
    for context in [
        r#"{"a":"urn:a","b":{"@id":"urn:b","@type":"@id"}}"#,
        r#"["urn:x",{"a":"urn:a"},[1]]"#,
        r#""urn:x""#,
    ] {
        let bytes = format!(r#"{{"@context":{context},"@graph":[{{}}]}}"#).into_bytes();
        assert_eq!(counted(&bytes), oracle(&bytes), "{context}");
    }
}

/// Every CXF document git tracks under `crates/` and `third_party/`.
fn corpus() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut stack = vec![root.join("crates"), root.join("third_party")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a corpus directory reads") {
            let path = entry.expect("an entry reads").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    stack.push(path);
                }
            } else if name.ends_with(".jsonld") || name.ends_with(".cxf.json") {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn every_corpus_document_is_counted_as_the_parsed_document_is_and_far_inside_the_budgets() {
    // The largest counts measured: 1,082 nodes, 1,350 list elements, 2,198 JSON values.
    let mut largest = [0; 3];
    for path in corpus() {
        let bytes = std::fs::read(&path).expect("the document reads");
        let counts = counted(&bytes);
        assert_eq!(counts, oracle(&bytes), "{}", path.display());
        for (most, count) in largest.iter_mut().zip(counts) {
            *most = (*most).max(count);
        }
    }
    assert_eq!(largest, [1_082, 1_350, 2_198]);
}

#[test]
fn a_repeated_key_counts_each_time_it_is_written() {
    // serde keeps the last of a repeated key, but builds each before it does.
    let bytes = document(
        &[r#"{"x":[1,2],"x":[3],"S231:hasInput":{"@id":"a","y":1,"y":2}}"#],
        "",
    );
    assert_eq!(counted(&bytes), [1, 0, CONTEXT_VALUES + 3 + 2 + 2]);
    // A term object whose `@value` is written twice is no typed literal: it is held whole.
    let bytes = document(
        &[r#"{"S231:unit":{"@value":"K","@value":"L","@type":"t"}}"#],
        "",
    );
    assert_eq!(counted(&bytes), [1, 0, CONTEXT_VALUES + 1 + 3]);
    // Written twice as an IRI node's `@id`: held whole.
    let bytes = document(&[r#"{"S231:unit":{"@id":"u","@id":"v"}}"#], "");
    assert_eq!(counted(&bytes), [1, 0, CONTEXT_VALUES + 1 + 2]);
}

#[test]
fn keys_are_read_as_the_parse_reads_them() {
    // A modeled key spelled with escapes is that key; a near spelling is a key no field models.
    // The backslash is built from its code point, so no tool can turn the escapes into the
    // characters they stand for.
    let backslash = '\u{5c}';
    let u = |c: char| format!("{backslash}u{:04x}", u32::from(c));
    let at = format!(
        r#"{{"{}type":["a","b"],"S231:hasInp{}t":[{{"{}id":"a","x":1}}]}}"#,
        u('@'),
        u('u'),
        u('@')
    );
    assert!(at.contains(backslash));
    assert_eq!(counted(&document(&[&at], "")), [1, 3, CONTEXT_VALUES + 1]);
    let near = r#"{"@Type":["a","b"],"S231:hasinput":[{"@id":"a"}]}"#;
    assert_eq!(
        counted(&document(&[near], "")),
        [1, 0, CONTEXT_VALUES + 3 + 3]
    );
}

/// Every budget at `limit`, the other two out of reach.
fn only(budget: Budget, limit: usize) -> Limits {
    let mut limits = Limits {
        nodes: usize::MAX,
        list_elements: usize::MAX,
        json_values: usize::MAX,
    };
    match budget {
        Budget::Nodes => limits.nodes = limit,
        Budget::ListElements => limits.list_elements = limit,
        Budget::JsonValues => limits.json_values = limit,
    }
    limits
}

#[test]
fn each_budget_admits_its_limit_and_refuses_one_more() {
    for node in NODES {
        let bytes = document(&[node, node, node], "");
        let counts = counted(&bytes);
        for (budget, count) in [
            (Budget::ListElements, counts[1]),
            (Budget::JsonValues, counts[2]),
        ] {
            if count == 0 {
                assert_eq!(crossed(&bytes, only(budget, 0)), None, "{node}");
                continue;
            }
            assert_eq!(crossed(&bytes, only(budget, count)), None, "{node}");
            assert_eq!(
                crossed(&bytes, only(budget, count - 1)),
                Some(budget),
                "{node}"
            );
        }
    }
}

#[test]
fn a_refusal_is_one_resource_limit_error_with_no_subject_naming_its_budget() {
    let bytes = document(&[r#"{"S231:value":[1,2,3],"x":[1,2,3]}"#], "");
    let cases = [
        (
            Budget::ListElements,
            2,
            "CXF document's lists hold more than 2 elements",
        ),
        (
            Budget::JsonValues,
            3,
            "CXF document holds more than 3 values as plain JSON",
        ),
    ];
    for (budget, limit, start) in cases {
        let Err(CxfError::Validation { diagnostics }) =
            super::refuse_past(&bytes, only(budget, limit))
        else {
            panic!("past the budget");
        };
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
        assert_eq!(diagnostics[0].subject, None);
        assert!(
            diagnostics[0].message.starts_with(start),
            "{}",
            diagnostics[0].message
        );
    }
}

#[test]
fn the_first_budget_crossed_in_document_order_is_the_one_refused() {
    let limits = Limits {
        nodes: 2,
        list_elements: 2,
        json_values: 2,
    };
    let lists_first = document(&[r#"{"S231:value":[1,2,3],"x":[1,2,3]}"#], "");
    assert_eq!(crossed(&lists_first, limits), Some(Budget::ListElements));
    let values_first = document(&[r#"{"x":[1,2,3],"S231:value":[1,2,3]}"#], "");
    assert_eq!(crossed(&values_first, limits), Some(Budget::JsonValues));
    let nodes_first = document(&["{}", "{}", r#"{"x":[1,2,3]}"#], "");
    assert_eq!(crossed(&nodes_first, limits), Some(Budget::Nodes));
    // Top-level members after the `@graph` are counted too.
    let after_graph = document(&["{}"], r#","x":[1,2,3]"#);
    assert_eq!(crossed(&after_graph, limits), Some(Budget::JsonValues));
}

#[test]
fn a_list_nested_as_deep_as_the_parse_reads_is_counted() {
    // 127 containers in all, the most the parse enters: the top object, `@graph`, the node and
    // 124 lists; the innermost holds eight elements, counted with the 123 lists around them.
    let nested = |key: &str, depth: usize, inner: &str| {
        let open = "[".repeat(depth - 1);
        let close = "]".repeat(depth - 1);
        document(&[&format!(r#"{{"{key}":{open}[{inner}]{close}}}"#)], "")
    };
    let inner = "0,0,0,0,0,0,0,0";
    let value = nested("S231:value", 124, inner);
    assert!(crate::parse_document(&value).is_ok());
    assert_eq!(counted(&value), [1, 123 + 8, CONTEXT_VALUES]);
    let held = nested("x", 124, inner);
    assert!(crate::parse_document(&held).is_ok());
    assert_eq!(counted(&held), [1, 0, CONTEXT_VALUES + 1 + 123 + 8]);
    // One list deeper is refused by the parse, and the count ends where it does: the 128th
    // container is counted as its parent's element and nothing inside it is.
    for (key, at) in [
        ("S231:value", [1, 124, CONTEXT_VALUES]),
        ("x", [1, 0, CONTEXT_VALUES + 1 + 124]),
    ] {
        let deeper = nested(key, 125, inner);
        assert!(matches!(
            crate::parse_document(&deeper),
            Err(CxfError::Json { .. })
        ));
        assert_eq!(counted(&deeper), at, "{key}");
    }
}

#[test]
fn the_document_budgets_through_import_are_refused_one_past_and_admitted_at() {
    // The list budget through a value list beside nothing else: at the budget the document reads
    // (an orphan parameter node), one more is refused before the parse.
    let zeros = |count: usize| {
        let list = vec!["0"; count].join(",");
        document(
            &[&format!(r#"{{"@id":"urn:p","S231:value":[{list}]}}"#)],
            "",
        )
    };
    assert_eq!(counted(&zeros(MAX_DOCUMENT_LIST_ELEMENTS))[1], 1 << 20);
    assert_eq!(
        crossed(&zeros(MAX_DOCUMENT_LIST_ELEMENTS), Limits::DOCUMENT),
        None
    );
    let Err(CxfError::Validation { diagnostics }) = import_cxf(
        &zeros(MAX_DOCUMENT_LIST_ELEMENTS + 1),
        &ResolveOptions::default(),
    ) else {
        panic!("one list element past the budget");
    };
    assert_eq!(diagnostics.len(), 1);
    assert!(
        diagnostics[0]
            .message
            .starts_with("CXF document's lists hold more than 1048576 elements"),
        "{}",
        diagnostics[0].message
    );
    // The value budget through one pass-through list, beside the `@context`'s one member.
    let held = |count: usize| {
        let list = vec!["0"; count - 1 - CONTEXT_VALUES].join(",");
        document(&[&format!(r#"{{"@id":"urn:p","x":[{list}]}}"#)], "")
    };
    assert_eq!(counted(&held(MAX_DOCUMENT_JSON_VALUES))[2], 1 << 16);
    assert_eq!(
        crossed(&held(MAX_DOCUMENT_JSON_VALUES), Limits::DOCUMENT),
        None
    );
    let Err(CxfError::Validation { diagnostics }) = import_cxf(
        &held(MAX_DOCUMENT_JSON_VALUES + 1),
        &ResolveOptions::default(),
    ) else {
        panic!("one value past the budget");
    };
    assert_eq!(diagnostics.len(), 1);
    assert!(
        diagnostics[0]
            .message
            .starts_with("CXF document holds more than 65536 values as plain JSON"),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn the_budgets_are_the_resolvers_element_budget_and_the_node_budget() {
    assert_eq!(MAX_DOCUMENT_LIST_ELEMENTS, 1 << 20);
    assert_eq!(
        MAX_DOCUMENT_LIST_ELEMENTS,
        crate::arrays::MAX_DOCUMENT_ARRAY_ELEMENTS
    );
    assert_eq!(MAX_DOCUMENT_JSON_VALUES, 1 << 16);
    assert_eq!(MAX_DOCUMENT_JSON_VALUES, super::MAX_DOCUMENT_NODES);
}
