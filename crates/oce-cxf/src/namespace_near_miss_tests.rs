//! Which IRIs [`namespace_near_miss`] reads as a near miss of a namespace, class by class, and
//! which it does not: the exact spelling, another authority, another path. The path in another
//! letter case is one, reported as such ([`NamespaceNearMiss::path_cased`]); most cases below are
//! read with the path as written, and the last two tests read it in another case.

use super::*;

/// The two QUDT schema namespaces and the S231 one: a `#` and a `/` namespace on one stem, and a
/// second host and path.
const QUDT_HASH: &str = "http://qudt.org/schema/qudt#";
const QUDT_SLASH: &str = "http://qudt.org/schema/qudt/";
const S231: &str = "http://data.ashrae.org/S231#";

/// `(namespace as written, local name)` of the near miss `iri` is of `namespace` with its path
/// written as the namespace's, letter for letter; `None` for one whose path is in another case,
/// which [`split_any_case`] reads.
fn split<'a>(iri: &'a str, namespace: &str) -> Option<(&'a str, &'a str)> {
    namespace_near_miss(iri, namespace)
        .filter(|miss| !miss.path_cased)
        .map(|miss| (miss.written, miss.local))
}

/// `(namespace as written, local name, path in another case)` of the near miss `iri` is of
/// `namespace`, its path read in any ASCII letter case.
fn split_any_case<'a>(iri: &'a str, namespace: &str) -> Option<(&'a str, &'a str, bool)> {
    namespace_near_miss(iri, namespace).map(|miss| (miss.written, miss.local, miss.path_cased))
}

/// Assert that `written` followed by each local name is a near miss of `namespace`, split
/// exactly between the two. A local name that holds a separator of its own is one only where
/// `written` ends in a separator: after none, it is the rest of another namespace's path.
fn assert_near(written: &str, namespace: &str) {
    for local in ["hasUnit", "unit", "Real", "µ", ""] {
        let iri = format!("{written}{local}");
        assert_eq!(
            split(&iri, namespace),
            Some((written, local)),
            "{iri} against {namespace}"
        );
    }
    let separated = written.ends_with(['#', '/']);
    for local in ["a/b#c", "a#b", "a?b"] {
        let iri = format!("{written}{local}");
        assert_eq!(
            split(&iri, namespace),
            separated.then_some((written, local)),
            "{iri} against {namespace}"
        );
    }
}

/// Assert that `prefix` followed by each local name is no near miss of `namespace`, its path in
/// any case.
fn assert_far(prefix: &str, namespace: &str) {
    for local in ["hasUnit", "unit", ""] {
        let iri = format!("{prefix}{local}");
        assert_eq!(
            split_any_case(&iri, namespace),
            None,
            "{iri} against {namespace}"
        );
    }
}

#[test]
fn an_iri_in_the_namespace_exactly_is_not_a_near_miss() {
    for namespace in [QUDT_HASH, QUDT_SLASH, S231] {
        for local in ["hasUnit", "unit", "x", "a.b", "s/K", "a#b", "µ", ""] {
            let iri = format!("{namespace}{local}");
            assert_eq!(split(&iri, namespace), None, "{iri}");
        }
    }
}

#[test]
fn the_scheme_in_another_letter_case_is_a_near_miss() {
    for scheme in ["HTTP", "Http", "hTTp", "httP"] {
        assert_near(&format!("{scheme}://qudt.org/schema/qudt#"), QUDT_HASH);
        assert_near(&format!("{scheme}://qudt.org/schema/qudt/"), QUDT_SLASH);
        assert_near(&format!("{scheme}://data.ashrae.org/S231#"), S231);
    }
}

#[test]
fn http_for_https_and_the_reverse_are_near_misses() {
    assert_near("https://qudt.org/schema/qudt#", QUDT_HASH);
    assert_near("https://qudt.org/schema/qudt/", QUDT_SLASH);
    assert_near("HTTPS://qudt.org/schema/qudt#", QUDT_HASH);
    assert_near("https://data.ashrae.org/S231#", S231);
    // The reverse, for a namespace published under `https`.
    assert_near("http://example.org/v#", "https://example.org/v#");
    assert_near("HTTP://example.org/v#", "https://example.org/v#");
    assert_eq!(
        split("https://example.org/v#x", "https://example.org/v#"),
        None
    );
}

#[test]
fn another_scheme_is_matched_in_any_case_and_is_never_a_web_scheme() {
    // Outside `http` and `https` only the letter case is a near miss.
    assert_near("URN://example.org/v#", "urn://example.org/v#");
    for scheme in ["ftp", "httpx", "htt", "ws", "file", "qudt"] {
        assert_far(&format!("{scheme}://qudt.org/schema/qudt#"), QUDT_HASH);
    }
    assert_far("http://example.org/v#", "urn://example.org/v#");
    assert_far("https://example.org/v#", "ftp://example.org/v#");
}

#[test]
fn the_host_in_another_letter_case_is_a_near_miss() {
    for host in ["QUDT.org", "qudt.ORG", "QUDT.ORG", "Qudt.Org"] {
        assert_near(&format!("http://{host}/schema/qudt#"), QUDT_HASH);
        assert_near(&format!("http://{host}/schema/qudt/"), QUDT_SLASH);
    }
    assert_near("http://DATA.ASHRAE.ORG/S231#", S231);
}

#[test]
fn a_default_port_is_a_near_miss_and_any_other_port_is_another_authority() {
    assert_near("http://qudt.org:80/schema/qudt#", QUDT_HASH);
    assert_near("http://qudt.org:/schema/qudt#", QUDT_HASH);
    assert_near("https://qudt.org:443/schema/qudt#", QUDT_HASH);
    assert_near("https://qudt.org:/schema/qudt/", QUDT_SLASH);
    assert_near("HTTP://qudt.org:80/schema/qudt#", QUDT_HASH);
    assert_near("http://data.ashrae.org:80/S231#", S231);
    // The default belongs to the scheme the IRI writes, and is matched as the digits `80` or
    // `443` and nothing else.
    for authority in [
        "http://qudt.org:443",
        "https://qudt.org:80",
        "http://qudt.org:8080",
        "http://qudt.org:8",
        "http://qudt.org:080",
        "http://qudt.org:80 ",
        "http://qudt.org:80:80",
        "http://qudt.org::80",
        "http://qudt.org:+80",
        "http://qudt.org:x",
    ] {
        assert_far(&format!("{authority}/schema/qudt#"), QUDT_HASH);
    }
    // No scheme but `http` and `https` has a default this reads.
    assert_far("urn://example.org:80/v#", "urn://example.org/v#");
    assert_near("urn://example.org:/v#", "urn://example.org/v#");
}

#[test]
fn a_missing_a_wrong_or_a_repeated_separator_is_a_near_miss() {
    // None at all, the other one, and more than one in any mix.
    assert_eq!(
        split("http://qudt.org/schema/qudthasUnit", QUDT_HASH),
        Some(("http://qudt.org/schema/qudt", "hasUnit"))
    );
    assert_eq!(
        split("http://qudt.org/schema/qudt", QUDT_HASH),
        Some(("http://qudt.org/schema/qudt", ""))
    );
    for separators in ["/", "/#", "#/", "##", "//", "#/#", "/////"] {
        let written = format!("http://qudt.org/schema/qudt{separators}");
        assert_eq!(
            split(&format!("{written}hasUnit"), QUDT_HASH),
            Some((written.as_str(), "hasUnit")),
            "{separators}"
        );
    }
    for separators in ["#", "/#", "#/", "##", "//"] {
        let written = format!("http://qudt.org/schema/qudt{separators}");
        assert_eq!(
            split(&format!("{written}hasUnit"), QUDT_SLASH),
            Some((written.as_str(), "hasUnit")),
            "{separators}"
        );
    }
    assert_near("http://data.ashrae.org/S231/", S231);
}

#[test]
fn with_no_separator_what_follows_the_path_is_one_name_or_the_iri_is_in_another_namespace() {
    // One name after the path: a near miss, whatever the name. The caller holds it to its list.
    for (iri, namespace, written, local) in [
        (
            "http://qudt.org/schema/qudthasUnit",
            QUDT_HASH,
            "http://qudt.org/schema/qudt",
            "hasUnit",
        ),
        (
            "http://qudt.org/schema/qudtXhasUnit",
            QUDT_HASH,
            "http://qudt.org/schema/qudt",
            "XhasUnit",
        ),
        (
            "http://qudt.org/schema/qudt-extra",
            QUDT_SLASH,
            "http://qudt.org/schema/qudt",
            "-extra",
        ),
        (
            "http://data.ashrae.org/S231Punit",
            S231,
            "http://data.ashrae.org/S231",
            "Punit",
        ),
        (
            "HTTPS://data.ashrae.org/S231unit",
            S231,
            "HTTPS://data.ashrae.org/S231",
            "unit",
        ),
    ] {
        assert_eq!(split(iri, namespace), Some((written, local)), "{iri}");
    }
    // A separator or a query of its own after a longer path: another namespace, and no near
    // miss, under an exact authority and under a near-miss one. The namespace the engine wrote
    // through release 0.4.0 is one of them, and is no near miss of the S231 namespace here.
    for (iri, namespace) in [
        ("http://qudt.org/schema/qudt-extra#hasUnit", QUDT_HASH),
        ("http://qudt.org/schema/qudt-extra/hasUnit", QUDT_SLASH),
        ("http://qudt.org/schema/qudtX#hasUnit", QUDT_HASH),
        ("http://qudt.org/schema/qudtX/hasUnit", QUDT_HASH),
        ("http://qudt.org/schema/qudtX?hasUnit", QUDT_HASH),
        ("http://qudt.org/schema/qudt?q#hasUnit", QUDT_HASH),
        ("http://qudt.org/schema/qudt?hasUnit", QUDT_SLASH),
        ("https://qudt.org/schema/qudt2#hasUnit", QUDT_HASH),
        ("HTTP://QUDT.org:80/schema/qudts/hasUnit", QUDT_SLASH),
        ("http://data.ashrae.org/S231P#unit", S231),
        ("https://data.ashrae.org/S231P#unit", S231),
        ("http://data.ashrae.org/S231P#", S231),
        ("http://data.ashrae.org/S2310/unit", S231),
    ] {
        assert_eq!(split(iri, namespace), None, "{iri}");
    }
    // A longer path under the namespace's own separator is the namespace with a local name that
    // holds a separator: exact for the namespace it starts with, a wrong-separator near miss of
    // its twin, and never a namespace of its own.
    assert_eq!(
        split("http://qudt.org/schema/qudt/2.1/hasUnit", QUDT_SLASH),
        None
    );
    assert_eq!(
        split("http://qudt.org/schema/qudt/2.1/hasUnit", QUDT_HASH),
        Some(("http://qudt.org/schema/qudt/", "2.1/hasUnit"))
    );
    // A version segment before the namespace's path is another path.
    assert_eq!(
        split("http://qudt.org/2.1/schema/qudt#hasUnit", QUDT_HASH),
        None
    );
    assert_eq!(
        split("http://qudt.org/2.1/schema/qudt/hasUnit", QUDT_SLASH),
        None
    );
}

#[test]
fn several_near_miss_spellings_together_are_still_one_near_miss() {
    assert_near("HTTPS://QUDT.ORG:443/schema/qudt/#", QUDT_HASH);
    assert_near("HttP://Qudt.org:80/schema/qudt", QUDT_SLASH);
    assert_near("https://DATA.ashrae.org:/S231##", S231);
}

#[test]
fn another_host_user_information_or_path_is_not_a_near_miss() {
    for prefix in [
        // Another host, one that only contains or extends the namespace's among them.
        "http://example.org/schema/qudt#",
        "http://qudt.org.example.org/schema/qudt#",
        "http://xqudt.org/schema/qudt#",
        "http://qudt.or/schema/qudt#",
        "http://qudt.org./schema/qudt#",
        "http://www.qudt.org/schema/qudt#",
        "http:///schema/qudt#",
        // User information, whichever side of it the host is on.
        "http://user@qudt.org/schema/qudt#",
        "http://qudt.org@example.org/schema/qudt#",
        "http://qudt.org:80@example.org/schema/qudt#",
        // Another path: a segment more or less, a dot segment, a percent-encoded octet. (Its
        // letter case and an empty segment are near misses, read in the last four tests.)
        "http://qudt.org/schema/qud#",
        "http://qudt.org/schema#",
        "http://qudt.org/schema/#qudt#",
        "http://qudt.org/./schema/qudt#",
        "http://qudt.org/x/../schema/qudt#",
        "http://qudt.org/schema/qud%74#",
        "http://qudt.org/schema/qudt;x#",
        "http://qudt.org/vocab/unit#",
        "http://qudt.org#schema/qudt#",
        "http://qudt.org?/schema/qudt#",
        "http://qudt.org",
    ] {
        assert_far(prefix, QUDT_HASH);
        assert_far(prefix, QUDT_SLASH);
    }
    assert_far("http://data.ashrae.org/S23#", S231);
    assert_far("http://data.ashrae.org/./S231#", S231);
    assert_far("http://data.ashrae.org/S231?#", S231);
}

#[test]
fn what_is_no_iri_with_an_authority_is_not_a_near_miss() {
    for iri in [
        "",
        "hasUnit",
        "qudt:hasUnit",
        "unit:K",
        "http:",
        "http:/qudt.org/schema/qudt#hasUnit",
        "http//qudt.org/schema/qudt#hasUnit",
        "://qudt.org/schema/qudt#hasUnit",
        " http://qudt.org/schema/qudt#hasUnit",
        "1http://qudt.org/schema/qudt#hasUnit",
        "ht tp://qudt.org/schema/qudt#hasUnit",
        "hté://qudt.org/schema/qudt#hasUnit",
        "x:http://qudt.org/schema/qudt/#hasUnit",
        "urn:x:https://qudt.org/schema/qudt#hasUnit",
    ] {
        for namespace in [QUDT_HASH, QUDT_SLASH, S231] {
            assert_eq!(split(iri, namespace), None, "{iri:?}");
        }
    }
}

#[test]
fn a_namespace_of_another_form_has_no_near_miss() {
    let iri = "https://qudt.org/schema/qudt#hasUnit";
    for namespace in [
        "",
        "qudt",
        "qudt:",
        "http://qudt.org/schema/qudt",
        "http://qudt.org/schema/qudt?",
        "http://qudt.org/schema/qudté",
        "http://qudt.org",
        "http://qudt.org:80/schema/qudt#",
        "http://qudt.org:/schema/qudt#",
        "//qudt.org/schema/qudt#",
    ] {
        assert_eq!(split(iri, namespace), None, "{namespace:?}");
    }
    // A namespace with a port has none even for the IRI that differs from it in the scheme alone.
    assert_eq!(
        split(
            "https://qudt.org:80/schema/qudt#hasUnit",
            "http://qudt.org:80/schema/qudt#"
        ),
        None
    );
    // A namespace whose path is the root alone is still one.
    assert_eq!(
        split("HTTP://example.org/x", "http://example.org/"),
        Some(("HTTP://example.org/", "x"))
    );
    assert_eq!(
        split("http://example.org", "http://example.org/"),
        Some(("http://example.org", ""))
    );
    // The authority ends at a `#` as it does at a `/`. A query straight after it is no near
    // miss: what follows the path is no name.
    assert_eq!(
        split("http://example.org#x", "http://example.org/"),
        Some(("http://example.org#", "x"))
    );
    for iri in [
        "http://example.org?x",
        "http://example.org?x#y",
        "http://example.org?",
        "HTTP://example.org?/x",
    ] {
        assert_eq!(split(iri, "http://example.org/"), None, "{iri}");
    }
}

#[test]
fn the_two_parts_are_the_iri_cut_in_two_whatever_it_holds() {
    // Characters of every width in the local name, and a megabyte of it: the cut is on a
    // character boundary and nothing panics.
    let long = "hasUnit".repeat(1 << 17);
    for local in [
        "µ",
        "😀x",
        "\u{200B}hasUnit",
        " hasUnit",
        "é.é",
        long.as_str(),
    ] {
        for written in [
            "https://qudt.org/schema/qudt#",
            "http://QUDT.org/schema/qudt",
            "http://qudt.org:80/schema/qudt/#",
        ] {
            let iri = format!("{written}{local}");
            let miss = namespace_near_miss(&iri, QUDT_HASH).expect("a near miss");
            assert_eq!((miss.written, miss.local), (written, local));
            assert_eq!(format!("{}{}", miss.written, miss.local), iri);
        }
    }
    // A megabyte of path after a missing separator, ending in a separator of its own, is read in
    // one pass and is no near miss.
    let longer = format!("http://qudt.org/schema/qudt{}#hasUnit", "x".repeat(1 << 20));
    assert_eq!(split(&longer, QUDT_HASH), None);
    // A megabyte of separators is a near miss too, read in one pass.
    let separators = "/#".repeat(1 << 19);
    let iri = format!("http://qudt.org/schema/qudt{separators}hasUnit");
    let miss = namespace_near_miss(&iri, QUDT_HASH).expect("a near miss");
    assert_eq!(miss.local, "hasUnit");
    assert_eq!(miss.written.len(), iri.len() - "hasUnit".len());
    // Multi-byte text where the scheme, the host and the path are read is no match and no panic.
    for iri in [
        "é://qudt.org/schema/qudt#hasUnit",
        "http://qüdt.org/schema/qudt#hasUnit",
        "http://qudt.org/schéma/qudt#hasUnit",
        "http://qudt.org/schema/qud\u{1F600}#hasUnit",
        "http://qudt.org:８０/schema/qudt#hasUnit",
    ] {
        assert_eq!(split(iri, QUDT_HASH), None, "{iri}");
    }
}

#[test]
fn a_path_in_another_ascii_case_is_a_near_miss_reported_as_such() {
    for (iri, namespace, written, local) in [
        (
            "http://data.ashrae.org/s231#unit",
            S231,
            "http://data.ashrae.org/s231#",
            "unit",
        ),
        (
            "http://qudt.org/schema/QUDT#hasUnit",
            QUDT_HASH,
            "http://qudt.org/schema/QUDT#",
            "hasUnit",
        ),
        (
            "http://qudt.org/Schema/Qudt/hasUnit",
            QUDT_SLASH,
            "http://qudt.org/Schema/Qudt/",
            "hasUnit",
        ),
        // Alone above, and with every other edit, together, here.
        (
            "https://data.ashrae.org/s231#unit",
            S231,
            "https://data.ashrae.org/s231#",
            "unit",
        ),
        (
            "http://data.ashrae.org:80/s231#unit",
            S231,
            "http://data.ashrae.org:80/s231#",
            "unit",
        ),
        (
            "HTTP://DATA.ASHRAE.ORG/s231/unit",
            S231,
            "HTTP://DATA.ASHRAE.ORG/s231/",
            "unit",
        ),
        (
            "https://qudt.org:443/schema/QUDT##hasUnit",
            QUDT_HASH,
            "https://qudt.org:443/schema/QUDT##",
            "hasUnit",
        ),
        (
            "http://data.ashrae.org/s231unit",
            S231,
            "http://data.ashrae.org/s231",
            "unit",
        ),
        (
            "http://data.ashrae.org/s231#",
            S231,
            "http://data.ashrae.org/s231#",
            "",
        ),
    ] {
        assert_eq!(split(iri, namespace), None, "{iri}");
        assert_eq!(
            split_any_case(iri, namespace),
            Some((written, local, true)),
            "{iri}"
        );
    }
    // The path as written: the near misses the exact reading finds, reported so.
    assert_eq!(
        split_any_case("https://data.ashrae.org/S231#unit", S231),
        Some(("https://data.ashrae.org/S231#", "unit", false))
    );
    // In the namespace exactly: no near miss under either reading.
    for namespace in [S231, QUDT_HASH, QUDT_SLASH] {
        assert_eq!(split_any_case(&format!("{namespace}x"), namespace), None);
    }
}

#[test]
fn a_path_in_another_case_is_still_held_to_the_rest_of_the_rules() {
    for (iri, namespace) in [
        // A path that only begins like the namespace's, in any case.
        ("http://data.ashrae.org/s231x#unit", S231),
        ("https://data.ashrae.org/S231X#unit", S231),
        ("http://data.ashrae.org/s231p#unit", S231),
        ("http://qudt.org/schema/QUDTx#hasUnit", QUDT_HASH),
        ("https://qudt.org/schema/qudt-Extra/hasUnit", QUDT_SLASH),
        // Another host, another port, another scheme, a segment before the path, a dot segment.
        ("http://www.data.ashrae.org/s231#unit", S231),
        ("http://data.ashrae.org:8080/s231#unit", S231),
        ("ftp://data.ashrae.org/s231#unit", S231),
        ("http://data.ashrae.org/x/s231#unit", S231),
        ("http://data.ashrae.org/./s231#unit", S231),
        ("http://data.ashrae.org//x/s231#unit", S231),
        // A letter outside ASCII: compared as written, never as a case.
        ("http://data.ashrae.org/\u{17F}231#unit", S231),
        ("http://data.ashrae.org/\u{FF33}231#unit", S231),
        ("http://qudt.org/schema/qud\u{1E6B}#hasUnit", QUDT_HASH),
        // Too short, and multi-byte text across where the path ends: no panic.
        ("http://data.ashrae.org/s23", S231),
        ("http://data.ashrae.org/s23\u{E9}#unit", S231),
        ("http://data.ashrae.org/\u{1F600}#unit", S231),
        ("http://data.ashrae.org/", S231),
        ("http://data.ashrae.org", S231),
    ] {
        assert_eq!(split_any_case(iri, namespace), None, "{iri}");
    }
}

#[test]
fn an_empty_path_segment_is_a_near_miss_alone_or_with_any_other_edit() {
    // More than one `/` before a segment of the namespace's path (owner ruling of 2026-12-01,
    // issue #830): the path as written otherwise, so `split` reads it.
    for (written, namespace) in [
        ("http://data.ashrae.org//S231#", S231),
        ("http://data.ashrae.org///S231#", S231),
        ("http://qudt.org//schema/qudt#", QUDT_HASH),
        ("http://qudt.org/schema//qudt#", QUDT_HASH),
        ("http://qudt.org//schema//qudt/", QUDT_SLASH),
        // With each other edit: scheme, host, port, `https:`, the separator.
        ("HTTP://data.ashrae.org//S231#", S231),
        ("http://DATA.ashrae.org//S231#", S231),
        ("http://data.ashrae.org:80//S231#", S231),
        ("https://data.ashrae.org//S231#", S231),
        ("http://data.ashrae.org//S231/", S231),
        ("http://data.ashrae.org//S231", S231),
        ("http://qudt.org//schema/qudt/", QUDT_HASH),
    ] {
        assert_near(written, namespace);
    }
    // With the path in another letter case too: one near miss, reported as cased.
    for (iri, namespace, written, local) in [
        (
            "http://data.ashrae.org//s231#unit",
            S231,
            "http://data.ashrae.org//s231#",
            "unit",
        ),
        (
            "https://qudt.org/Schema//QUDT#hasUnit",
            QUDT_HASH,
            "https://qudt.org/Schema//QUDT#",
            "hasUnit",
        ),
    ] {
        assert_eq!(
            split_any_case(iri, namespace),
            Some((written, local, true)),
            "{iri}"
        );
    }
    // An empty segment is no licence for anything else: another segment, a dot segment, an
    // empty authority or a path that only begins like the namespace's is still no near miss.
    for prefix in [
        "http://data.ashrae.org//x/S231#",
        "http://data.ashrae.org//./S231#",
        "http://data.ashrae.org/.//S231#",
        "http:////S231#",
        "http://data.ashrae.org//S231x#",
        "http://data.ashrae.org//S23#",
    ] {
        assert_far(prefix, S231);
    }
    assert_far("http://qudt.org//schema/qud#", QUDT_HASH);
    assert_far("http://qudt.org/schema///#qudt#", QUDT_HASH);
}

#[test]
fn a_megabyte_of_empty_segments_is_one_near_miss_read_once() {
    // Each `/` is read once: a megabyte of them before the path is linear work, and the split
    // still falls exactly after the namespace as written.
    let written = format!("http://data.ashrae.org{}S231#", "/".repeat(1 << 20));
    let iri = format!("{written}unit");
    assert_eq!(split(&iri, S231), Some((written.as_str(), "unit")));
    let far = format!("http://data.ashrae.org{}x", "/".repeat(1 << 20));
    assert_eq!(split_any_case(&far, S231), None);
}
