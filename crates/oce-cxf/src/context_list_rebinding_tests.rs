//! The rule of [`super`], read through the `@context` reader it sits in: a term a later map binds
//! to a different IRI is refused once, in term order, naming both entries; one bound again to the
//! same IRI is accepted; every shape another rule owns keeps that rule's refusal alone; and the work
//! and the refusal list stay bounded on hostile input.

use crate::authored_diagnostics::AuthoredDiagnostics;
use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};
use serde_json::{Value, json};

use super::super::prefix_table;
use super::rebound_refusal;
use crate::JsonText;
use crate::dto::Context;
use crate::expand::token_expansion::PrefixTable;
use crate::work::{Counts, counted_within};
use crate::{CxfError, ResolveOptions, import_cxf};

const MAX: &str = "http://data.ashrae.org/S231#max";
const MIN: &str = "http://data.ashrae.org/S231#min";

/// A `@context` list of `entries`, each held as the reader holds it.
fn list(entries: &[Value]) -> Context {
    Context::List(
        entries
            .iter()
            .map(|entry| JsonText::from_value(entry).expect("a shallow value"))
            .collect(),
    )
}

/// The table `context` reads to, and what it raised.
fn read(context: &Context) -> (PrefixTable, Vec<Diagnostic>) {
    let mut diags = AuthoredDiagnostics::new();
    let table = prefix_table(context, &mut diags);
    (table, diags.into_iter().collect())
}

/// The refusal of `term`, bound in entry `first` and to a different IRI in entry `later`, written
/// out by hand.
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
fn a_term_a_later_map_binds_to_another_iri_is_refused_naming_both_entries() {
    for (first, second) in [(MAX, MIN), (MIN, MAX)] {
        let (table, diags) = read(&list(&[json!({ "lo": first }), json!({ "lo": second })]));
        assert_eq!(diags, [rebound("lo", 0, 1)], "{first} then {second}");
        // The table still merges as JSON-LD does, so every other rule reads the same context.
        assert_eq!(table["lo"], second);
    }
}

#[test]
fn a_term_bound_again_to_the_same_iri_is_accepted() {
    let (table, diags) = read(&list(&[
        json!({ "lo": MIN, "ex": "http://example.org#" }),
        json!({ "lo": MIN }),
        json!({ "ex": "http://example.org#", "other": MAX }),
    ]));
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(table.len(), 3);
    assert_eq!(table["lo"], MIN);
}

#[test]
fn the_same_iri_is_the_same_text_byte_for_byte() {
    // JSON-LD compares IRI mappings as strings: a scheme or host in another case, a trailing
    // slash, a percent-encoded letter or a precomposed letter beside a decomposed one is another
    // IRI.
    for (first, second) in [
        ("http://example.org/ns#", "HTTP://example.org/ns#"),
        ("http://example.org/ns#", "http://EXAMPLE.org/ns#"),
        ("http://example.org/ns", "http://example.org/ns/"),
        ("http://example.org/a", "http://example.org/%61"),
        ("http://example.org/\u{e9}", "http://example.org/e\u{301}"),
    ] {
        let (_, diags) = read(&list(&[json!({ "t": first }), json!({ "t": second })]));
        assert_eq!(diags, [rebound("t", 0, 1)], "{first} then {second}");
    }
}

#[test]
fn a_term_is_refused_once_however_many_maps_rebind_it() {
    for (iris, entries) in [
        ([MAX, MIN, "http://example.org#third"], (0, 1)),
        ([MAX, MAX, MIN], (0, 2)),
        ([MAX, MIN, MAX], (0, 1)),
        ([MAX, MIN, MIN], (0, 1)),
    ] {
        let context = list(&iris.map(|iri| json!({ "lo": iri })));
        let (_, diags) = read(&context);
        assert_eq!(diags, [rebound("lo", entries.0, entries.1)], "{iris:?}");
    }
}

#[test]
fn rebound_terms_are_refused_in_term_order_whatever_the_order_found() {
    // `z` is rebound by entry 1, before `a` is by entry 2: the refusals follow the terms.
    let (_, diags) = read(&list(&[
        json!({ "a": MAX, "z": MAX }),
        json!({ "z": MIN }),
        json!({ "a": MIN }),
    ]));
    assert_eq!(diags, [rebound("a", 0, 2), rebound("z", 0, 1)]);
}

#[test]
fn a_binding_another_rule_refuses_is_never_compared() {
    let iri = "http://example.org#x";
    for (later, code) in [
        // `null`, JSON-LD's way to remove a term, and any other value that is no string.
        (json!({ "t": null }), DiagCode::MalformedDocument),
        (json!({ "t": { "@id": MIN } }), DiagCode::MalformedDocument),
        (json!({ "t": [MIN] }), DiagCode::MalformedDocument),
        // A relative value, and an IRI holding a character no reader can see.
        (json!({ "t": "x" }), DiagCode::NonSubsetConstruct),
        (
            json!({ "t": "http://example.org#\u{200b}x" }),
            DiagCode::MalformedDocument,
        ),
        // A compact IRI through a prefix the context binds, even one that expands to the IRI
        // in force.
        (json!({ "t": "ex:x" }), DiagCode::NonSubsetConstruct),
    ] {
        let context = list(&[
            json!({ "ex": "http://example.org#", "t": iri }),
            later.clone(),
        ]);
        let (table, diags) = read(&context);
        assert_eq!(diags.len(), 1, "{later}: {diags:?}");
        assert_eq!(diags[0].code, code, "{later}");
        assert!(!diags[0].message.contains("entry 0"), "{later}");
        assert_eq!(table["t"], iri, "{later}: the refused binding is not one");
    }
}

#[test]
fn a_compact_form_whose_prefix_is_bound_nowhere_is_an_iri_compared_as_written() {
    // `ex` is bound in no map, so `ex:x` is an absolute IRI of the scheme `ex`, as JSON-LD reads
    // it where it is defined, and it is not `http://example.org#x`.
    let (_, diags) = read(&list(&[
        json!({ "t": "ex:x" }),
        json!({ "t": "http://example.org#x" }),
    ]));
    assert_eq!(diags, [rebound("t", 0, 1)]);
    let (_, diags) = read(&list(&[json!({ "t": "ex:x" }), json!({ "t": "ex:x" })]));
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn keyword_entries_in_two_maps_keep_the_rules_that_own_them() {
    // Each directive is refused before it can become a term or a rebinding.
    let (table, diags) = read(&list(&[
        json!({ "@version": 1.1, "@protected": true, "@foo": "a:b" }),
        json!({ "@version": 2, "@protected": false, "@foo": "c:d" }),
    ]));
    assert_eq!(diags.len(), 6);
    assert!(diags.iter().all(|d| d.code == DiagCode::NonSubsetConstruct));
    assert!(table.is_empty());
    // An identity-changing keyword is refused in each map it appears in, by its own rule.
    let (_, diags) = read(&list(&[
        json!({ "@vocab": "http://a.example#" }),
        json!({ "@vocab": "http://b.example#" }),
    ]));
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .all(|d| d.code == DiagCode::NonSubsetConstruct
                && d.subject.as_deref() == Some("@vocab"))
    );
    // The empty term and `_` keep their own refusals in each map.
    for term in ["", "_"] {
        let context = list(&[json!({ term: MAX }), json!({ term: MIN })]);
        let (_, diags) = read(&context);
        assert_eq!(diags.len(), 2, "{term:?}: {diags:?}");
        assert!(
            diags.iter().all(|d| d.subject.as_deref() == Some(term)),
            "{diags:?}"
        );
    }
}

#[test]
fn a_list_inside_a_list_is_refused_as_no_inline_map() {
    let (_, diags) = read(&list(&[json!({ "lo": MAX }), json!([{ "lo": MIN }])]));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::MalformedDocument);
    assert!(
        diags[0]
            .message
            .starts_with("@context list entry must be an inline map")
    );
}

#[test]
fn a_prefix_rebound_to_another_iri_is_refused_beside_the_term_read_through_it() {
    // The prefix is refused here and the compact term by the rule for a moved prefix: two terms,
    // two diagnostics.
    let hostile = "http://example.org/hostile#";
    let (_, diags) = read(&list(&[
        json!({ "ex": hostile, "ex:T": format!("{hostile}T") }),
        json!({ "ex": "http://example.org/ns#" }),
    ]));
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert_eq!(diags[0], rebound("ex", 0, 1));
    assert_eq!(diags[1].code, DiagCode::NonSubsetConstruct);
    assert_eq!(diags[1].subject.as_deref(), Some("ex:T"));
    // Bound for the first time by the later map, the prefix is no rebinding: the term alone.
    let (_, diags) = read(&list(&[
        json!({ "ex:T": "ex:T" }),
        json!({ "ex": "http://example.org/ns#" }),
    ]));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].subject.as_deref(), Some("ex:T"));
}

#[test]
fn a_single_map_is_never_judged_for_rebinding() {
    let context = Context::Map(crate::JsonMembers::of_distinct([(
        "lo".to_owned(),
        JsonText::from_value(&json!(MIN)).expect("a string"),
    )]));
    let (table, diags) = read(&context);
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(table["lo"], MIN);
}

#[test]
fn a_long_or_hidden_term_is_quoted_as_an_excerpt_with_its_invisible_characters_escaped() {
    let term = format!("\u{202e}{}", "t".repeat(1 << 20));
    let (_, diags) = read(&list(&[
        json!({ term.clone(): MAX }),
        json!({ term.clone(): MIN }),
    ]));
    // The term holds a format character, which its own rule refuses in each map: never bound,
    // so never compared.
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .all(|d| d.code == DiagCode::MalformedDocument && d.message.len() < 1024)
    );
    // The refusal quotes the term as an identifier, then escapes it.
    let quoted = format!("\\u{{202E}}{}…", "t".repeat(506));
    let refusal = rebound_refusal(&term, 3, 7);
    assert_eq!(refusal, rebound(&quoted, 3, 7));
    assert_eq!(
        refusal.message.len(),
        rebound("", 3, 7).message.len() + quoted.len()
    );
    // A long visible term reaches the rule and is quoted the same way.
    let long = "t".repeat(1 << 20);
    let (_, diags) = read(&list(&[
        json!({ long.clone(): MAX }),
        json!({ long.clone(): MIN }),
    ]));
    assert_eq!(diags, [rebound(&format!("{}…", "t".repeat(509)), 0, 1)]);
}

#[test]
fn a_refused_binding_between_two_different_iris_is_refused_beside_the_rebinding() {
    // The refused middle binding is never one, so the rebinding names the first and third maps,
    // and both refusals are raised.
    for (middle, code) in [
        (json!({ "lo": null }), DiagCode::MalformedDocument),
        (json!({ "lo": "relative" }), DiagCode::NonSubsetConstruct),
    ] {
        let context = list(&[json!({ "lo": MAX }), middle.clone(), json!({ "lo": MIN })]);
        let (_, diags) = read(&context);
        assert_eq!(diags.len(), 2, "{middle}: {diags:?}");
        assert_eq!(diags[0].code, code, "{middle}");
        assert_eq!(diags[0].subject.as_deref(), Some("lo"), "{middle}");
        assert_eq!(diags[1], rebound("lo", 0, 2), "{middle}");
    }
}

#[test]
fn a_remote_entry_beside_a_rebinding_is_refused_with_it() {
    let remote = "http://example.org/context.jsonld";
    let (_, diags) = read(&list(&[
        json!({ "lo": MAX }),
        json!(remote),
        json!({ "lo": MIN }),
    ]));
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct);
    assert_eq!(diags[0].subject.as_deref(), Some(remote));
    assert_eq!(diags[1], rebound("lo", 0, 2));
}

#[test]
fn a_term_bound_only_in_two_later_maps_is_named_by_their_positions() {
    let (_, diags) = read(&list(&[
        json!({ "a": MAX }),
        json!({ "lo": MAX }),
        json!({ "b": MIN }),
        json!({ "lo": MIN }),
    ]));
    assert_eq!(diags, [rebound("lo", 1, 3)]);
}

#[test]
fn terms_that_differ_only_in_case_or_normalization_are_two_terms() {
    // Terms are compared as keys are, byte for byte: no case folding, no Unicode normalization.
    for (first, second) in [("lo", "LO"), ("\u{e9}", "e\u{301}")] {
        let (table, diags) = read(&list(&[json!({ first: MAX }), json!({ second: MIN })]));
        assert!(diags.is_empty(), "{first:?} {second:?}: {diags:?}");
        assert_eq!(table[first], MAX);
        assert_eq!(table[second], MIN);
    }
}

/// The most one `@context` list may cost: two map operations for each binding, one to find what the
/// term is bound to and one to record the outcome, and two more for each term, for what it was
/// first bound to; no refusal built that the list has no room for, but the one that finds it full;
/// and `keys_each` reads of the terms the maps hold for each binding, which each test states from
/// what it measures, rounded up to less than twice. A map reads a few terms for each doubling of
/// its size to find one, a list half of them. What the table of the prefixes itself costs to read
/// is not counted: its keys are plain texts.
fn context_budget(bindings: usize, terms: usize, keys_each: usize) -> Counts {
    Counts {
        lookups: 2 * bindings + 2 * terms,
        steps: terms,
        keys: keys_each * bindings,
        ..Counts::UNLIMITED
    }
}

/// Assert that the terms were read at least half as often as `budget` allows, as a bound under
/// twice what is measured allows: a lost count would hold any bound.
fn assert_terms_counted(counts: Counts, budget: Counts) {
    assert!(
        counts.keys * 2 >= budget.keys,
        "reads of keys are missing from {counts:?} of {budget:?}"
    );
}

/// `maps` maps of `terms` terms each, every term bound to a new IRI in every map.
fn maps_rebinding_every_term(maps: usize, terms: usize) -> Context {
    let entries: Vec<Value> = (0..maps)
        .map(|entry| {
            Value::Object(
                (0..terms)
                    .map(|term| {
                        (
                            format!("t{term:05}"),
                            json!(format!("http://example.org/{entry}#{term}")),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    list(&entries)
}

#[test]
fn many_maps_of_many_rebound_terms_cost_two_lookups_a_binding() {
    // Up to 64 maps of 4,096 terms each: 262,144 bindings, and 4,096 refusals, one per term, each
    // naming entries 0 and 1. The lookups show how many times the maps are asked for a term, at
    // most twice a binding and twice more a term; the reads of keys show what the answers cost. The
    // most measured is 21.3 reads a binding.
    let terms = 4_096;
    for maps in [16, 64] {
        let context = maps_rebinding_every_term(maps, terms);
        let budget = context_budget(maps * terms, terms, 25);
        let ((_, diags), counts) = counted_within(budget, || read(&context));
        assert!(counts.lookups >= maps * terms, "{maps} maps: {counts:?}");
        assert_terms_counted(counts, budget);
        assert_eq!(counts.steps, terms, "{maps} maps: one refusal a term");
        assert_eq!(diags.len(), terms);
        assert_eq!(diags[0], rebound("t00000", 0, 1));
        assert_eq!(
            diags[terms - 1],
            rebound(&format!("t{:05}", terms - 1), 0, 1)
        );
    }
}

/// `terms` terms of 200 bytes and more, all bound to `iri`.
fn long_terms(terms: usize, iri: &str) -> Value {
    let pad = "p".repeat(200);
    Value::Object(
        (0..terms)
            .map(|term| (format!("{pad}{term:05}"), json!(iri)))
            .collect(),
    )
}

/// Assert that `diags` lists the refusals of the first terms of [`long_terms`], in at most the
/// text a list holds, and ends with the one closing error: how many it lists.
fn assert_listed_until_full(diags: &[Diagnostic], terms: usize) -> usize {
    let (closing, listed) = diags.split_last().expect("a list");
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded, "{closing:?}");
    assert!(listed.len() < terms, "{}", listed.len());
    let text: usize = listed
        .iter()
        .map(|d| d.message.len() + d.subject.as_deref().map_or(0, str::len))
        .sum();
    assert!(text <= MAX_DIAGNOSTIC_TEXT_BYTES, "{text}");
    let pad = "p".repeat(200);
    for (term, diagnostic) in listed.iter().enumerate() {
        assert_eq!(*diagnostic, rebound(&format!("{pad}{term:05}"), 0, 1));
    }
    listed.len()
}

#[test]
fn refusals_a_full_list_has_no_room_for_are_counted_and_never_built() {
    let terms = 40_000;
    let context = list(&[long_terms(terms, MAX), long_terms(terms, MIN)]);
    // The most measured is 66.6 reads of keys a binding.
    let budget = context_budget(2 * terms, terms, 75);
    let ((_, diags), counts) = counted_within(budget, || read(&context));
    assert_terms_counted(counts, budget);
    let listed = assert_listed_until_full(&diags, terms);
    assert!((listed..=listed + 1).contains(&counts.steps), "{counts:?}");
}

#[test]
fn a_hostile_list_of_rebound_terms_is_refused_within_the_refusal_list_budget() {
    // A whole document through the import: two maps of 30,000 long terms, each bound to another
    // IRI in the second, are 60,000 `@context` values, within the document's budget of 65,536.
    let terms = 30_000;
    let mut first = long_terms(terms, MAX);
    first["S231"] = json!("http://data.ashrae.org/S231#");
    let mut document: Value =
        serde_json::from_str(include_str!("../tests/fixtures/connector_attrs.jsonld"))
            .expect("the fixture is JSON");
    document["@context"] = json!([first, long_terms(terms, MIN)]);
    let bytes = serde_json::to_vec(&document).expect("serialize");
    // The most measured is 65.8 reads of keys a binding.
    let budget = context_budget(2 * terms + 1, terms + 1, 75);
    let (result, counts) =
        counted_within(budget, || import_cxf(&bytes, &ResolveOptions::default()));
    let Err(CxfError::Validation { diagnostics, .. }) = result else {
        panic!("a refusal, got {result:?}");
    };
    let listed = assert_listed_until_full(&diagnostics, terms);
    assert!(counts.lookups >= 2 * terms, "{counts:?}");
    assert_terms_counted(counts, budget);
    assert!((listed..=listed + 1).contains(&counts.steps), "{counts:?}");
}
