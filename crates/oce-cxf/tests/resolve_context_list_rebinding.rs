//! A term bound to two different IRIs across the maps of a `@context` list is refused by the
//! import as `non-subset-construct`, one diagnostic per term; a term bound again to the same IRI
//! loads as if bound once (issue #902; owner ruling of 2026-12-04). Before it the later binding
//! won, as JSON-LD 1.1 merges a list: `[{"lo": "…#max"}, {"lo": "…#min"}]` read a port's
//! `"lo": 5.0` as its `min`.
//!
//! The rule's own cases are unit tests beside it (`context_list_rebinding_tests.rs`); these read
//! whole documents: what the refusal stops, the authored spellings of one IRI, and the cost of a
//! hostile list through the import's budgets.

use std::time::{Duration, Instant};

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};
use serde_json::{Map, Value as Json, json};

const CONNECTOR_ATTRS: &str = include_str!("fixtures/connector_attrs.jsonld");
const S231_NS: &str = "http://data.ashrae.org/S231#";
const MAX: &str = "http://data.ashrae.org/S231#max";
const MIN: &str = "http://data.ashrae.org/S231#min";
const PORT: &str = "http://example.org#A.con.y";

/// The fixture with its `@context` replaced by `context`.
fn with_context(context: Json) -> Json {
    let mut doc: Json = serde_json::from_str(CONNECTOR_ATTRS).expect("the fixture is JSON");
    doc["@context"] = context;
    doc
}

/// The fixture's own `@context` map.
fn fixture_context() -> Json {
    let doc: Json = serde_json::from_str(CONNECTOR_ATTRS).expect("the fixture is JSON");
    doc["@context"].clone()
}

/// The import of `bytes`: the graph's debug text, or the refusal.
fn import(bytes: &[u8]) -> Result<String, Vec<Diagnostic>> {
    match import_cxf(bytes, &ResolveOptions::default()) {
        Ok((graph, report)) => Ok(format!("{graph:?}\n{:?}", report.diagnostics)),
        Err(CxfError::Validation { 0: diagnostics, .. }) => Err(diagnostics),
        Err(other) => panic!("a validation outcome, got {other:?}"),
    }
}

fn bytes(doc: &Json) -> Vec<u8> {
    serde_json::to_vec(doc).expect("serialize")
}

/// The refusal of `term`, bound in entry `first` and to a different IRI in entry `later`.
fn rebound(term: &str, first: usize, later: usize) -> Diagnostic {
    Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "@context term `{term}` is bound in entry {first} of the `@context` list and to a \
             different IRI in entry {later}; JSON-LD 1.1 lets the later map replace the binding, \
             which this engine does not read, because the last map of the list would then decide \
             what the term means; bind the term in one map, or to the same IRI in each"
        ),
    )
    .with_subject(term)
}

#[test]
fn a_rebound_term_refuses_the_document_before_any_node_is_read() {
    // The port reads `lo`, and a node writes a relative `@id`, which would be refused after the
    // context: the context refusal is returned alone.
    let mut doc = with_context(json!([fixture_context(), { "lo": MAX }, { "lo": MIN }]));
    let graph = doc["@graph"].as_array_mut().expect("a graph");
    graph.push(json!({ "@id": "relative" }));
    let port = graph
        .iter_mut()
        .find(|node| node["@id"] == PORT)
        .expect("the port");
    port["lo"] = json!(5.0);
    assert_eq!(import(&bytes(&doc)), Err(vec![rebound("lo", 1, 2)]));
}

#[test]
fn a_term_bound_again_to_the_same_iri_loads_as_if_bound_once() {
    let once = import(&bytes(&with_context(fixture_context()))).expect("the fixture loads");
    let again = with_context(json!([
        fixture_context(),
        { "S231": S231_NS },
        { "S231": S231_NS, "lo": MIN },
        { "lo": MIN }
    ]));
    assert_eq!(import(&bytes(&again)), Ok(once));
}

#[test]
fn an_escaped_spelling_of_the_same_iri_is_the_same_binding() {
    // JSON unescaping comes first: `\u0053231` is `S231`, `\/` is `/`.
    let text = CONNECTOR_ATTRS.replacen(
        "\"@context\": {",
        "\"@context\": [{\"S231\": \"http:\\/\\/data.ashrae.org\\/\\u0053231#\"}, {",
        1,
    );
    let text = text.replacen("},\n  \"@graph\"", "}],\n  \"@graph\"", 1);
    assert_ne!(text, CONNECTOR_ATTRS);
    assert_eq!(
        import(text.as_bytes()),
        import(CONNECTOR_ATTRS.as_bytes()),
        "one IRI, two spellings"
    );
    // An escape that spells another IRI is another binding.
    let other = text.replacen("\\u0053231#", "\\u0073231#", 1);
    assert_eq!(import(other.as_bytes()), Err(vec![rebound("S231", 0, 1)]));
}

#[test]
fn an_escaped_spelling_of_a_term_in_another_map_is_the_same_term() {
    // The first map writes the key `lo` as a JSON escape (a backslash, `u006c`, then `o`): once
    // unescaped it is `lo`, one term bound to two IRIs, refused once.
    let escaped = format!("{}u006co", '\\');
    let text = CONNECTOR_ATTRS.replacen(
        "\"@context\": {",
        &format!("\"@context\": [{{\"{escaped}\": \"{MAX}\"}}, {{\"lo\": \"{MIN}\"}}, {{"),
        1,
    );
    let text = text.replacen("},\n  \"@graph\"", "}],\n  \"@graph\"", 1);
    assert!(text.contains(&escaped));
    assert_eq!(import(text.as_bytes()), Err(vec![rebound("lo", 0, 1)]));
}

#[test]
fn terms_that_differ_only_in_case_or_normalization_load_as_two_terms() {
    let once = import(&bytes(&with_context(fixture_context()))).expect("the fixture loads");
    for (first, second) in [("lo", "LO"), ("\u{e9}", "e\u{301}")] {
        let doc = with_context(json!([fixture_context(), { first: MAX }, { second: MIN }]));
        assert_eq!(
            import(&bytes(&doc)),
            Ok(once.clone()),
            "{first:?} {second:?}"
        );
    }
}

#[test]
fn the_same_iri_through_a_bound_prefix_is_refused_as_a_nested_compact_iri() {
    // `S231:min` expands to the IRI `lo` is bound to, but a compact IRI through a bound prefix is
    // never a binding: the nested compact IRI is refused, and nothing is compared.
    let doc = with_context(json!([fixture_context(), { "lo": MIN }, { "lo": "S231:min" }]));
    let diags = import(&bytes(&doc)).expect_err("refused");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct);
    assert_eq!(diags[0].subject.as_deref(), Some("lo"));
    assert!(
        diags[0].message.contains("nested compact IRI"),
        "{}",
        diags[0].message
    );
}

#[test]
fn a_hostile_list_of_rebound_terms_is_refused_within_the_refusal_list_budget() {
    // Two maps of 30,000 terms of 200 bytes and more, each bound to another IRI in the second:
    // 60,000 `@context` values, within the document's budget of 65,536. Each refusal costs one
    // lookup; the list holds what fits in 8 MiB and counts the rest.
    let terms = 30_000;
    let pad = "p".repeat(200);
    let map = |iri: &str| {
        Json::Object(
            (0..terms)
                .map(|term| (format!("{pad}{term:05}"), json!(iri)))
                .collect::<Map<_, _>>(),
        )
    };
    let mut first = map(MAX);
    first["S231"] = json!(S231_NS);
    let doc = bytes(&with_context(json!([first, map(MIN)])));
    let started = Instant::now();
    let diags = import(&doc).expect_err("refused");
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    let (closing, listed) = diags.split_last().expect("a list");
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded, "{closing:?}");
    let text: usize = listed
        .iter()
        .map(|d| d.message.len() + d.subject.as_deref().map_or(0, str::len))
        .sum();
    assert!(text <= MAX_DIAGNOSTIC_TEXT_BYTES, "{text}");
    assert!(listed.len() < terms, "{}", listed.len());
    for (i, diagnostic) in listed.iter().enumerate() {
        assert_eq!(*diagnostic, rebound(&format!("{pad}{i:05}"), 0, 1));
    }
}
