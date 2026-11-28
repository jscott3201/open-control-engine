//! The three near-miss classes of [`super`], decided on the pieces, and what each costs.

use super::super::token_expansion::{Expansion, PrefixTable, expand_token};
use super::*;
use crate::namespace_near_miss::checks_made_by;

/// The case near miss of a key written as an absolute IRI or under no bound prefix.
fn written(key: &str) -> Option<String> {
    case_near_miss(key, Iri::whole(key), true)
}

/// The case near miss of `key`, which a prefix bound to `namespace` expands to `local` in,
/// whichever of the two pieces of the expansion the namespace ends in.
fn through(key: &str, namespace: &str, local: &str) -> Option<String> {
    let joined = format!("{namespace}{local}");
    let table: PrefixTable = [("p".to_owned(), namespace.to_owned())]
        .into_iter()
        .collect();
    let compact = format!("p:{local}");
    let Expansion::Expanded(pieces) = expand_token(&compact, &table) else {
        panic!("`{compact}` expands");
    };
    let whole = case_near_miss(key, Iri::whole(&joined), false);
    assert_eq!(case_near_miss(key, pieces, false), whole, "{key}");
    whole
}

#[test]
fn letter_case_is_compared_over_both_simple_mappings_and_never_equal_as_written() {
    let differs = |found: &str, name: &str| differs_in_case_only(found.chars(), name);
    for (found, name) in [
        ("Unit", "unit"),
        ("UNIT", "unit"),
        ("uniT", "unit"),
        ("hasunit", "hasUnit"),
        ("HASUNIT", "hasUnit"),
        ("ISCONNECTEDTO", "isConnectedTo"),
        // A long s upper-cases to `S`, and a Kelvin sign lower-cases to `k`.
        ("ha\u{17F}Unit", "hasUnit"),
        ("containsBloc\u{212A}", "containsBlock"),
    ] {
        assert!(differs(found, name), "{found:?} against {name}");
    }
    for (found, name) in [
        ("unit", "unit"),
        ("hasUnit", "hasUnit"),
        ("units", "unit"),
        ("uni", "unit"),
        ("", "unit"),
        ("un it", "unit"),
        ("unit ", "unit"),
        ("ünit", "unit"),
        ("hasUnits", "hasUnit"),
        ("minimum", "min"),
    ] {
        assert!(!differs(found, name), "{found:?} against {name}");
    }
}

#[test]
fn a_case_near_miss_is_named_by_the_key_a_document_writes_for_it() {
    let s231 = S231_CONTEXT_IRI;
    for (key, modeled) in [
        ("S231:Unit", "S231:unit"),
        ("S231:hasunit", "S231:hasUnit"),
        ("S231:HASDISPLAYUNIT", "S231:hasDisplayUnit"),
        ("S231:MIN", "S231:min"),
        ("s231:unit", "S231:unit"),
        ("s231:Unit", "S231:unit"),
        ("QUDT:hasUnit", "qudt:hasUnit"),
        ("Qudt:HASUNIT", "qudt:hasUnit"),
        ("qudt:HasUnit", "qudt:hasUnit"),
        ("http://data.ashrae.org/S231#Unit", "S231:unit"),
        ("http://qudt.org/schema/qudt#HasUnit", "qudt:hasUnit"),
        ("http://qudt.org/schema/qudt/hasunit", "qudt:hasUnit"),
    ] {
        assert_eq!(written(key).as_deref(), Some(modeled), "{key}");
    }
    assert_eq!(
        through("s:Unit", s231, "Unit").as_deref(),
        Some("S231:unit")
    );
    assert_eq!(
        through("q:HasUnit", QUDT_SCHEMA_NAMESPACES[0], "HasUnit").as_deref(),
        Some("qudt:hasUnit")
    );
    for key in [
        // Read as written.
        "S231:unit",
        "http://data.ashrae.org/S231#unit",
        "http://qudt.org/schema/qudt#hasUnit",
        // The missing binding, which `unread_qudt_has_unit` refuses.
        "qudt:hasUnit",
        // No modeled name in any case.
        "S231:units",
        "S231:description",
        "s231:description",
        "QUDT:hasUnits",
        "qudt:unit",
        "QUDT:unit",
        // Another prefix, another namespace.
        "s232:unit",
        "ex:Unit",
        "http://example.org#Unit",
        "http://data.ashrae.org/s231#Unit",
        "https://data.ashrae.org/S231#Unit",
        "Unit",
        "",
    ] {
        assert_eq!(written(key), None, "{key:?}");
    }
    // A prefix in another case that the `@context` binds is that binding's, whatever it names.
    assert_eq!(
        case_near_miss(
            "QUDT:hasUnit",
            Iri::whole("http://example.org/q#hasUnit"),
            false
        ),
        None
    );
    assert_eq!(
        case_near_miss("s231:unit", Iri::whole("http://example.org/s#unit"), false),
        None
    );
}

#[test]
fn a_megabyte_local_name_is_ruled_out_by_its_length() {
    let long = format!("S231:{}", "U".repeat(1 << 20));
    assert_eq!(written(&long), None);
    let long = format!("s231:{}", "u".repeat(1 << 20));
    assert_eq!(written(&long), None);
    let long = format!("{S231_CONTEXT_IRI}{}", "U".repeat(1 << 20));
    assert_eq!(written(&long), None);
}

#[test]
fn only_a_modeled_name_under_the_s231_host_may_miss_the_namespace() {
    let may = |iri: &str| may_miss_s231_namespace(Iri::whole(iri));
    for iri in [
        "HTTP://data.ashrae.org/S231#unit",
        "https://DATA.ASHRAE.ORG:443/S231//hasUnit",
        "http://data.ashrae.org:80/S231#min",
        "http://data.ashrae.org/S231isConnectedTo",
        // Judged whole afterwards, and no near miss there.
        "http://data.ashrae.org/S231#unit",
        "http://data.ashrae.org/other#unit",
        "http://data.ashrae.org:8080/S231#unit",
        "http://data.ashrae.org#unit",
    ] {
        assert!(may(iri), "{iri}");
    }
    for iri in [
        "http://example.org/S231#unit",
        "http://www.w3.org/2000/01/rdf-schema#label",
        "http://data.ashrae.org.example.org/S231#unit",
        "http://data.ashrae.orgx/S231#unit",
        "http://user@data.ashrae.org/S231#unit",
        "ftp://data.ashrae.org/S231#unit",
        "data.ashrae.org/S231#unit",
        "http://data.ashrae.org/S231#description",
        "http://data.ashrae.org/S231#Unit",
        "http://data.ashrae.org",
        "http://",
        "",
    ] {
        assert!(!may(iri), "{iri:?}");
    }
    // In two pieces, wherever they meet: a prefix bound to the start of the IRI, and the rest.
    let iri = "HTTPS://Data.Ashrae.Org:443/S231#hasDisplayUnit";
    for at in (1..iri.len()).filter(|at| !iri[*at..].starts_with("//")) {
        let (head, tail) = iri.split_at(at);
        let table: PrefixTable = [("p".to_owned(), head.to_owned())].into_iter().collect();
        let key = format!("p:{tail}");
        let Expansion::Expanded(pieces) = expand_token(&key, &table) else {
            panic!("`{key}` expands");
        };
        assert!(may_miss_s231_namespace(pieces), "split at {at}");
    }
}

#[test]
fn a_modeled_name_in_a_near_miss_of_the_s231_namespace_is_named_with_the_namespace_written() {
    for written in [
        "HTTP://data.ashrae.org/S231#",
        "http://DATA.ashrae.org/S231#",
        "http://data.ashrae.org:80/S231#",
        "http://data.ashrae.org:/S231#",
        "https://data.ashrae.org:443/S231#",
        "http://data.ashrae.org/S231/",
        "http://data.ashrae.org/S231",
        "http://data.ashrae.org/S231#/",
    ] {
        for name in s231_names() {
            assert_eq!(
                s231_namespace_near_miss(&format!("{written}{name}")),
                Some(NamespaceMiss {
                    name,
                    written: written.to_owned()
                }),
                "{written}{name}"
            );
        }
    }
    for iri in [
        "http://data.ashrae.org/S231#unit",
        "http://data.ashrae.org/S231#description",
        "HTTP://data.ashrae.org/S231#description",
        "HTTP://data.ashrae.org/S231#Unit",
        "HTTP://data.ashrae.org/S231#units",
        "http://data.ashrae.org/s231#unit",
        "http://data.ashrae.org/S231P#unit",
        "http://data.ashrae.org:8080/S231#unit",
        "http://example.org/S231#unit",
    ] {
        assert_eq!(s231_namespace_near_miss(iri), None, "{iri}");
    }
}

/// A document of one node carrying `keys`, each with the value `0`, under `context`.
fn one_node(context: &str, keys: impl Iterator<Item = String>) -> Vec<u8> {
    let keys: Vec<String> = keys.map(|key| format!("\"{key}\": 0")).collect();
    format!(
        "{{ \"@context\": {context}, \"@graph\": [ {{ \"@id\": \"http://example.org#n\", {} }} ] }}",
        keys.join(", ")
    )
    .into_bytes()
}

/// The near-miss checks the expansion pass makes on `bytes`, and whether it accepts them.
fn checks_to_expand(bytes: &[u8]) -> (u64, bool) {
    let document = crate::parse_document(bytes).expect("the document parses");
    let (checks, expanded) =
        checks_made_by(|| crate::expand::expand_document(&document, Some(bytes)));
    (checks, expanded.is_ok())
}

#[test]
fn keys_that_end_in_a_modeled_name_outside_the_s231_host_cost_no_near_miss_check() {
    // Every key of every node comes through the checks, and `label`, `value` and `unit` end
    // many a vocabulary's keys. Counted, never timed.
    const KEYS: usize = 20_000;
    let context = "{ \"ex\": \"http://example.org/v#\" }";
    let elsewhere = one_node(context, (0..KEYS).map(|i| format!("ex:k{i:05}label")));
    assert_eq!(checks_to_expand(&elsewhere), (0, true));
    let full = one_node(
        context,
        (0..KEYS).map(|i| format!("http://example.org/v#k{i:05}unit")),
    );
    assert_eq!(checks_to_expand(&full), (0, true));
    // Under the S231 host, a key that ends in no modeled name costs none either.
    let hosted = "{ \"a\": \"http://data.ashrae.org/other#\" }";
    let unmodeled = one_node(hosted, (0..KEYS).map(|i| format!("a:k{i:05}")));
    assert_eq!(checks_to_expand(&unmodeled), (0, true));
    // The control: there, a key that ends in one is checked once, and passes through.
    let modeled = one_node(hosted, (0..KEYS).map(|i| format!("a:k{i:05}unit")));
    assert_eq!(checks_to_expand(&modeled), (KEYS as u64, true));
}

#[test]
fn keys_read_whole_through_a_long_binding_are_held_to_the_expansion_budget() {
    // A key under the S231 host that ends in a modeled name is joined to be judged. Through a
    // binding of 64 KiB, 200 of them would be 13 MB of joins: the budget refuses the document
    // at 8 MiB, and nothing after that key is read.
    let binding = format!("http://data.ashrae.org/{}#", "p".repeat(64 * 1024));
    let context = format!("{{ \"a\": \"{binding}\" }}");
    let keys = one_node(&context, (0..200).map(|i| format!("a:k{i:03}unit")));
    let document = crate::parse_document(&keys).expect("the document parses");
    let (checks, expanded) =
        checks_made_by(|| crate::expand::expand_document(&document, Some(&keys)));
    let diags = expanded.expect_err("the expansion does not fit");
    assert_eq!(diags.len(), 1, "{:?}", diags.len());
    assert_eq!(diags[0].code, DiagCode::ResourceLimitExceeded);
    // 8 MiB of 64 KiB expansions: 127 fit, the 128th does not.
    assert_eq!(checks, 127);
}
