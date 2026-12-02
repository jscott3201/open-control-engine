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
fn letter_case_is_compared_over_the_full_lower_and_upper_mappings_and_never_equal_as_written() {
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
        // The mappings are Unicode's full ones: the ligature `ﬁ` upper-cases to `FI`.
        ("is\u{FB01}nal", "isFinal"),
        // A dotless i upper-cases to `I`.
        ("m\u{131}n", "min"),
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
        // No mapping takes a dotted capital I to `i` alone: its lowercase is `i` and a
        // combining dot.
        ("un\u{130}t", "unit"),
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
        // Another namespace as written: the whole expansion is judged by `whole_case_near_miss`.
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
                    cased: false,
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

/// The whole-expansion case near miss of `iri`, the same whichever two pieces it is read in.
fn whole(iri: &str) -> Option<String> {
    let found = whole_case_near_miss(Iri::whole(iri));
    for at in (1..iri.len()).filter(|at| iri.is_char_boundary(*at) && !iri[*at..].starts_with("//"))
    {
        let (head, tail) = iri.split_at(at);
        if !is_absolute_iri_head(head) || tail.contains(char::is_whitespace) {
            continue;
        }
        let table: PrefixTable = [("p".to_owned(), head.to_owned())].into_iter().collect();
        let key = format!("p:{tail}");
        let Expansion::Expanded(pieces) = expand_token(&key, &table) else {
            panic!("`{key}` expands");
        };
        assert_eq!(whole_case_near_miss(pieces), found, "{iri} split at {at}");
    }
    found
}

/// Whether `head` can be bound by a prefix: a scheme, a `:` and something after it.
fn is_absolute_iri_head(head: &str) -> bool {
    head.split_once(':')
        .is_some_and(|(_, rest)| !rest.is_empty())
}

#[test]
fn an_expansion_that_is_a_modeled_key_s_in_another_case_anywhere_is_named_by_that_key() {
    for (iri, modeled) in [
        ("http://data.ashrae.org/s231#unit", "S231:unit"),
        ("http://data.ashrae.org/s231#Unit", "S231:unit"),
        ("HTTP://DATA.ASHRAE.ORG/s231#MIN", "S231:min"),
        (
            "http://data.ashrae.org/s231#ha\u{17F}DisplayUnit",
            "S231:hasDisplayUnit",
        ),
        ("http://qudt.org/schema/QUDT#hasUnit", "qudt:hasUnit"),
        ("http://qudt.org/Schema/qudt/HASUNIT", "qudt:hasUnit"),
        // Asked last: a scheme or host in another case alone is refused before, for its
        // namespace, and is a case variant of the whole expansion all the same.
        ("HTTP://data.ashrae.org/S231#unit", "S231:unit"),
    ] {
        assert_eq!(whole(iri).as_deref(), Some(modeled), "{iri}");
    }
    for iri in [
        "http://data.ashrae.org/s231#units",
        "http://data.ashrae.org/s231#description",
        "http://data.ashrae.org/s231",
        "http://data.ashrae.org/s231#",
        "http://data.ashrae.org/s231p#unit",
        "https://data.ashrae.org/s231#unit",
        "http://data.ashrae.org:80/s231#unit",
        "http://data.ashrae.org/\u{17F}231#unit",
        "http://example.org/s231#unit",
        "http://qudt.org/schema/QUDT#unit",
        "http://qudt.org/vocab/UNIT#hasUnit",
        "unit",
        "",
    ] {
        assert_eq!(whole(iri), None, "{iri:?}");
    }
    // An expansion longer than the namespace and the longest case variant is not compared.
    let long = format!("http://data.ashrae.org/s231#{}", "U".repeat(1 << 20));
    assert_eq!(whole_case_near_miss(Iri::whole(&long)), None);
}

#[test]
fn an_expansion_is_read_from_its_end_no_further_than_a_name_reaches() {
    for (iri, name) in [
        ("http://example.org#unit", "unit"),
        ("http://example.org#UNIT", "unit"),
        ("http://example.org#hasunit", "hasUnit"),
        ("http://example.org#ha\u{17F}Unit", "hasUnit"),
        ("http://example.org#is\u{FB01}nal", "isFinal"),
        ("unit", "unit"),
    ] {
        assert!(ends_in_any_case(Iri::whole(iri), name), "{iri}");
    }
    for (iri, name) in [
        ("http://example.org#units", "unit"),
        ("http://example.org#uni", "unit"),
        ("nit", "unit"),
        ("", "unit"),
    ] {
        assert!(!ends_in_any_case(Iri::whole(iri), name), "{iri:?}");
    }
    assert!(ends_in_cased_has_unit(Iri::whole("q:HasUnit")));
    assert!(!ends_in_cased_has_unit(Iri::whole("q:hasUnit")));
    assert!(!ends_in_cased_has_unit(Iri::whole("q:hasUnits")));
}

#[test]
fn a_name_with_no_prefix_is_a_modeled_name_in_any_case_and_nothing_else_is() {
    for (key, name) in [
        ("unit", "unit"),
        ("Unit", "unit"),
        ("UNIT", "unit"),
        ("hasunit", "hasUnit"),
        ("HasDisplayUnit", "hasDisplayUnit"),
        ("MIN", "min"),
        ("ha\u{17F}Unit", "hasUnit"),
    ] {
        assert_eq!(bare_modeled_name(key), Some(name), "{key}");
    }
    let long = "U".repeat(1 << 20);
    for key in [
        "units",
        "uni",
        "",
        "un it",
        "S231:unit",
        "ex:unit",
        ":unit",
        "unit:",
        &long,
    ] {
        assert_eq!(bare_modeled_name(key), None, "{key:?}");
    }
}

#[test]
fn an_unbound_prefix_in_another_case_is_named_with_the_key_it_misses() {
    for (key, modeled) in [
        ("s231:unit", "S231:unit"),
        ("s231:UNIT", "S231:unit"),
        ("\u{17F}231:unit", "S231:unit"),
        ("QUDT:hasUnit", "qudt:hasUnit"),
        ("Qudt:HasUnit", "qudt:hasUnit"),
        ("qudt:HASUNIT", "qudt:hasUnit"),
    ] {
        assert_eq!(unbound_prefix_case(key).as_deref(), Some(modeled), "{key}");
    }
    for key in [
        "S231:unit",
        "S231:Unit",
        "qudt:hasUnit",
        "s231:units",
        "QUDT:unit",
        "s232:unit",
        "unit",
        "",
    ] {
        assert_eq!(unbound_prefix_case(key), None, "{key:?}");
    }
}

#[test]
fn has_unit_in_another_case_near_a_qudt_namespace_names_the_namespace_written() {
    for (written, local) in [
        ("https://qudt.org/schema/qudt#", "HasUnit"),
        ("HTTP://qudt.org/schema/qudt/", "hasunit"),
        ("http://QUDT.org/schema/qudt#", "HASUNIT"),
        ("http://qudt.org/schema/qudt", "HasUnit"),
        // The unit vocabulary, exactly and in a near miss (issue #830).
        ("http://qudt.org/vocab/unit/", "HasUnit"),
        ("http://qudt.org/vocab/unit#", "hasunit"),
        ("https://qudt.org/vocab/unit#", "HasUnit"),
        ("http://qudt.org:80/vocab/unit/", "ha\u{17F}Unit"),
        // A path in another case with another edit (issue #830).
        ("https://qudt.org/schema/QUDT#", "HasUnit"),
        ("http://qudt.org/Schema/qudt##", "hasunit"),
        ("http://qudt.org/vocab/Unit#", "HASUNIT"),
    ] {
        let iri = format!("{written}{local}");
        let (checks, found) = checks_made_by(|| cased_has_unit_near_qudt(&iri));
        assert_eq!(found.as_deref(), Some(written), "{iri}");
        assert!((1..=4).contains(&checks), "{iri}: {checks}");
    }
    for iri in [
        "https://qudt.org/schema/qudt#hasUnit",
        "https://qudt.org/schema/qudt#HasUnits",
        "http://qudt.org/vocab/unit/hasUnit",
        "http://qudt.org/vocab/units/HasUnit",
        "http://example.org/schema/qudt#HasUnit",
        "http://example.org/vocab/unit#HasUnit",
        // Letter case alone, the path's among it: the case rule's.
        "http://qudt.org/schema/QUDT#HasUnit",
        "HTTP://QUDT.ORG/SCHEMA/QUDT/HASUNIT",
    ] {
        assert_eq!(cased_has_unit_near_qudt(iri), None, "{iri}");
    }
}

#[test]
fn a_namespace_path_in_another_case_is_a_near_miss_only_with_another_edit() {
    // With another edit: the namespace refusal, the name as written or in another case.
    for (written, local, cased) in [
        ("https://data.ashrae.org/s231#", "unit", false),
        ("http://data.ashrae.org:80/s231#", "hasUnit", false),
        ("http://data.ashrae.org/s231/", "min", false),
        ("HTTP://data.ashrae.org/s231", "Unit", true),
        ("https://DATA.ashrae.org:443/s231", "MAX", true),
        // An empty path segment is one more edit (owner ruling of 2026-12-01).
        ("http://data.ashrae.org//s231#", "unit", false),
        ("http://data.ashrae.org//S231#", "unit", false),
        ("http://data.ashrae.org///s231/", "Min", true),
    ] {
        let name = s231_names()
            .find(|name| name.eq_ignore_ascii_case(local))
            .expect("a modeled name");
        assert_eq!(
            s231_namespace_near_miss(&format!("{written}{local}")),
            Some(NamespaceMiss {
                name,
                cased,
                written: written.to_owned()
            }),
            "{written}{local}"
        );
    }
    // Letter case alone: the case rule's, so no namespace refusal; and nothing for a name that
    // is no modeled one or a path that is another namespace's.
    for iri in [
        "http://data.ashrae.org/s231#unit",
        "HTTP://DATA.ASHRAE.ORG/s231#Unit",
        "https://data.ashrae.org/s231#units",
        "https://data.ashrae.org/s231x#unit",
        "http://data.ashrae.org/./s231#unit",
        "https://data.ashrae.org/\u{17F}231#unit",
    ] {
        assert_eq!(s231_namespace_near_miss(iri), None, "{iri}");
    }
}

#[test]
fn a_name_in_another_case_in_a_near_miss_of_the_s231_namespace_is_marked_as_cased() {
    assert_eq!(
        s231_namespace_near_miss("HTTP://data.ashrae.org/S231#Unit"),
        Some(NamespaceMiss {
            name: "unit",
            cased: true,
            written: "HTTP://data.ashrae.org/S231#".to_owned()
        })
    );
    let long = format!("HTTP://data.ashrae.org/S231#{}", "U".repeat(1 << 20));
    assert_eq!(s231_namespace_near_miss(&long), None);
}

#[test]
fn keys_that_are_no_case_variant_cost_no_join_and_no_near_miss_check() {
    // The whole-expansion comparison reads a key in place. Twenty thousand keys through a
    // binding of 64 KiB whose path is the S231 one in another case are 1.3 GB if joined: none is,
    // so the 8 MiB budget is never charged and no near-miss check is made.
    const KEYS: usize = 20_000;
    let binding = format!("http://data.ashrae.org/s231#{}", "p".repeat(64 * 1024));
    let context = format!("{{ \"a\": \"{binding}\" }}");
    let keys = one_node(&context, (0..KEYS).map(|i| format!("a:k{i:05}")));
    assert_eq!(checks_to_expand(&keys), (0, true));
    // Bare keys that are no modeled name cost none either.
    let bare = one_node("{}", (0..KEYS).map(|i| format!("k{i:05}unit")));
    assert_eq!(checks_to_expand(&bare), (0, true));
}
