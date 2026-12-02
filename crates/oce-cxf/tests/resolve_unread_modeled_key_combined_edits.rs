//! A modeled key whose namespace is a near miss in more than one way, `hasUnit` in another case
//! in the QUDT unit vocabulary, and the bare-key and budget diagnostics (issue #830, the
//! follow-ups to GitHub #822).
//!
//! Each near-miss edit of a namespace was refused alone, and together with the others but one:
//! the namespace's path in another letter case. `https://data.ashrae.org/s231#unit` and
//! `http://data.ashrae.org:80/s231#unit` loaded without the unit they wrote, and so did
//! `https://qudt.org/schema/QUDT#hasUnit`, `http://qudt.org/vocab/unit/HasUnit` and `unit:HasUnit`.
//! Each is now one `vocabulary-namespace-mismatch` refusal. The path in another case and no other
//! edit keeps the case refusal of issue #691 (`malformed-document`): one key, one rule.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand. What
//! must still load is pinned beside it.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::resolve_unread_modeled_key_expansions::{
    S231_NAMES, bare_bound, binding, expansion, namespace_and_case, nodes, qudt_namespace,
};
use crate::resolve_unread_modeled_keys::{namespace, padded};
use crate::unit_documents::{
    NO_TERMS, PORT, document, loaded, node_mut, refusal, rendered, terms, upstream,
    upstream_context, with,
};

/// The refusal of a key that is a refused `hasUnit` key only once its surrounding whitespace is
/// trimmed, in the namespace `written`.
fn qudt_padded(node: &str, key: &str, written: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` carries surrounding whitespace; without it, it names `hasUnit` \
             in `{written}`, where the QUDT schema property is not read; write the unit as \
             `S231:unit`, or as `hasUnit` in `http://qudt.org/schema/qudt#` or \
             `http://qudt.org/schema/qudt/`"
        ),
    )
    .with_subject(node)
}

#[test]
fn the_spellings_the_review_found_loading_are_refused() {
    // Each loaded with no unit and no diagnostic. One defect, one diagnostic.
    let full = [
        (
            "https://data.ashrae.org/s231#unit",
            namespace(
                PORT,
                "https://data.ashrae.org/s231#unit",
                "unit",
                "https://data.ashrae.org/s231#",
            ),
        ),
        (
            "http://data.ashrae.org:80/s231#unit",
            namespace(
                PORT,
                "http://data.ashrae.org:80/s231#unit",
                "unit",
                "http://data.ashrae.org:80/s231#",
            ),
        ),
        (
            "https://qudt.org/schema/QUDT#hasUnit",
            qudt_namespace(
                PORT,
                "https://qudt.org/schema/QUDT#hasUnit",
                "https://qudt.org/schema/QUDT#",
            ),
        ),
        (
            "http://qudt.org/vocab/unit/HasUnit",
            qudt_namespace(
                PORT,
                "http://qudt.org/vocab/unit/HasUnit",
                "http://qudt.org/vocab/unit/",
            ),
        ),
        // The upstream context binds `unit` to the `#` unit namespace.
        (
            "unit:HasUnit",
            qudt_namespace(PORT, "unit:HasUnit", "http://qudt.org/vocab/unit#"),
        ),
    ];
    for (key, expected) in full {
        for value in [json!("K"), json!(5), Json::Null] {
            assert_eq!(
                refusal(&with(upstream(), PORT, key, value.clone())),
                std::slice::from_ref(&expected),
                "{key} {value}"
            );
        }
    }
    // Through a prefix bound to the `https:` namespace with its path in another case.
    let prefix = binding("s", "https://data.ashrae.org/s231#");
    assert_eq!(
        refusal(&with(document(prefix), PORT, "s:unit", json!("K"))),
        [namespace(
            PORT,
            "s:unit",
            "unit",
            "https://data.ashrae.org/s231#"
        )]
    );
}

#[test]
fn every_modeled_name_under_a_path_in_another_case_with_another_edit_is_refused() {
    for written in [
        "https://data.ashrae.org/s231#",
        "http://data.ashrae.org:80/s231#",
        "http://data.ashrae.org:/s231#",
        "http://data.ashrae.org/s231/",
        "http://data.ashrae.org/s231##",
        "http://data.ashrae.org/s231",
        "HTTPS://DATA.ASHRAE.ORG:443/s231/#",
    ] {
        for name in S231_NAMES {
            let key = format!("{written}{name}");
            assert_eq!(
                refusal(&with(upstream(), PORT, &key, json!("K"))),
                [namespace(PORT, &key, name, written)],
                "{key}"
            );
            // The name in another case too: one refusal that says both.
            let key = format!("{written}{}", name.to_uppercase());
            assert_eq!(
                refusal(&with(upstream(), PORT, &key, json!("K"))),
                [namespace_and_case(PORT, &key, name, written)],
                "{key}"
            );
        }
    }
    let key = "https://data.ashrae.org/s231#min";
    for node in nodes() {
        assert_eq!(
            refusal(&with(upstream(), node, key, json!(1.0))),
            [namespace(node, key, "min", "https://data.ashrae.org/s231#")],
            "{node}"
        );
    }
}

#[test]
fn has_unit_in_another_case_in_the_unit_vocabulary_is_refused_on_every_node() {
    for (key, written) in [
        (
            "http://qudt.org/vocab/unit/HasUnit",
            "http://qudt.org/vocab/unit/",
        ),
        (
            "http://qudt.org/vocab/unit#hasunit",
            "http://qudt.org/vocab/unit#",
        ),
        (
            "http://qudt.org/vocab/unit#HASUNIT",
            "http://qudt.org/vocab/unit#",
        ),
        (
            "https://qudt.org/vocab/unit/HasUnit",
            "https://qudt.org/vocab/unit/",
        ),
        (
            "HTTP://qudt.org/vocab/unit/ha\u{17F}Unit",
            "HTTP://qudt.org/vocab/unit/",
        ),
        ("unit:HasUnit", "http://qudt.org/vocab/unit#"),
        ("unit:hasunit", "http://qudt.org/vocab/unit#"),
        // The unit vocabulary's path in another case, the name as written or not.
        (
            "http://qudt.org/vocab/Unit#hasUnit",
            "http://qudt.org/vocab/Unit#",
        ),
        (
            "http://qudt.org/VOCAB/UNIT/HasUnit",
            "http://qudt.org/VOCAB/UNIT/",
        ),
    ] {
        for node in nodes() {
            assert_eq!(
                refusal(&with(upstream(), node, key, json!("K"))),
                [qudt_namespace(node, key, written)],
                "{key} {node}"
            );
        }
    }
    // `qudt` bound to the unit vocabulary, the name in another case.
    let context = binding("qudt", "http://qudt.org/vocab/unit/");
    assert_eq!(
        refusal(&with(document(context), PORT, "qudt:HasUnit", json!("K"))),
        [qudt_namespace(
            PORT,
            "qudt:HasUnit",
            "http://qudt.org/vocab/unit/"
        )]
    );
}

#[test]
fn the_path_in_another_case_alone_keeps_the_case_refusal() {
    // Letter case is the only edit: the whole expansion is a modeled key's in another case
    // (issue #691). One edit more makes it a near miss of the namespace (issue #830).
    for (alone, with_another) in [
        (
            "http://data.ashrae.org/s231#unit",
            "https://data.ashrae.org/s231#unit",
        ),
        (
            "HTTP://DATA.ASHRAE.ORG/s231#unit",
            "HTTP://DATA.ASHRAE.ORG:80/s231#unit",
        ),
        (
            "http://qudt.org/schema/QUDT#hasUnit",
            "http://qudt.org/schema/QUDT/#hasUnit",
        ),
    ] {
        let modeled = if alone.ends_with("hasUnit") {
            "qudt:hasUnit"
        } else {
            "S231:unit"
        };
        assert_eq!(
            refusal(&with(upstream(), PORT, alone, json!("K"))),
            [expansion(PORT, alone, modeled)],
            "{alone}"
        );
        let diags = refusal(&with(upstream(), PORT, with_another, json!("K")));
        assert_eq!(diags.len(), 1, "{with_another}: {diags:?}");
        assert_eq!(
            diags[0].code,
            DiagCode::VocabularyNamespaceMismatch,
            "{with_another}"
        );
    }
}

#[test]
fn the_neighbours_still_pass_through() {
    let plain = rendered(&upstream());
    let mut context = upstream_context();
    context["ex"] = json!("http://example.org/v#");
    for key in [
        // A longer path, in any case: another namespace.
        "http://data.ashrae.org/S231x#unit",
        "https://data.ashrae.org/s231x#unit",
        "http://data.ashrae.org:80/s231-extra#unit",
        "http://qudt.org/schema/qudtx#hasUnit",
        "https://qudt.org/schema/QUDTx#hasUnit",
        "http://qudt.org/vocab/unitx#HasUnit",
        "http://qudt.org/vocab/Units/HasUnit",
        // A name that is no modeled name in any case.
        "https://data.ashrae.org/s231#units",
        "https://qudt.org/schema/QUDT#hasUnits",
        "http://qudt.org/vocab/unit/HasUnits",
        // Vendor keys.
        "ex:unit",
        "ex:HasUnit",
        "http://example.org/v#HasUnit",
        // A dot segment before the path is no edit of the near-miss reading: another path. (An
        // empty segment is one since the owner ruling of 2026-12-01,
        // `resolve_malformed_property_keys.rs`.)
        "http://data.ashrae.org/./S231#unit",
        "http://data.ashrae.org/x/../s231#unit",
        "https://data.ashrae.org/./s231#unit",
    ] {
        let doc = with(document(context.clone()), PORT, key, json!("K"));
        assert_eq!(rendered(&doc), plain, "{key}");
        assert_eq!(terms(&loaded(&doc), PORT), NO_TERMS, "{key}");
    }
}

#[test]
fn only_once_trimmed_and_on_a_node_with_its_own_context() {
    // Only once trimmed: the whitespace refusal, naming what the key is without it.
    assert_eq!(
        refusal(&with(
            upstream(),
            PORT,
            " https://data.ashrae.org/s231#unit",
            json!("K")
        )),
        [padded(
            PORT,
            " https://data.ashrae.org/s231#unit",
            "it names the modeled term `unit` in `https://data.ashrae.org/s231#`"
        )]
    );
    assert_eq!(
        refusal(&with(upstream(), PORT, "unit:HasUnit ", json!("K"))),
        [qudt_padded(
            PORT,
            "unit:HasUnit ",
            "http://qudt.org/vocab/unit#"
        )]
    );
    // A node with a `@context` of its own: the scoped context alone.
    for key in [
        "https://data.ashrae.org/s231#unit",
        "unit:HasUnit",
        "https://qudt.org/schema/QUDT#hasUnit",
    ] {
        let mut doc = with(upstream(), PORT, key, json!("K"));
        node_mut(&mut doc, PORT).insert("@context".to_owned(), json!({}));
        let diags = refusal(&doc);
        assert_eq!(diags.len(), 1, "{key}: {diags:?}");
        assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct, "{key}");
    }
}

#[test]
fn a_bare_name_a_term_binds_elsewhere_is_refused_naming_the_binding() {
    // Trimmed too, and in another case.
    let rdfs_label = "http://www.w3.org/2000/01/rdf-schema#label";
    let label = binding("label", rdfs_label);
    assert_eq!(
        refusal(&with(document(label), PORT, " label", json!("a port"))),
        [padded(
            PORT,
            " label",
            &format!(
                "it is the `@context` term that binds `{rdfs_label}`, and the modeled term \
                 `label` in some letter case"
            )
        )]
    );
    let cased = binding("Min", "http://example.org/v#minimum");
    assert_eq!(
        refusal(&with(document(cased), PORT, "Min", json!(1.0))),
        [bare_bound(
            PORT,
            "Min",
            "min",
            "http://example.org/v#minimum"
        )]
    );
    // A megabyte binding is quoted in 64 bytes, and nothing it binds is joined to say so.
    let long = format!("http://example.org/{}#", "p".repeat(1 << 20));
    let diags = refusal(&with(
        document(binding("unit", &long)),
        PORT,
        "unit",
        json!("K"),
    ));
    let quoted = format!(
        "http://example.org/{}…",
        "p".repeat(64 - "http://example.org/".len())
    );
    assert_eq!(diags, [bare_bound(PORT, "unit", "unit", &quoted)]);
    assert!(diags[0].message.len() < 512, "{}", diags[0].message.len());
}

#[test]
fn a_key_whose_expansion_does_not_fit_the_budget_is_refused_for_that_alone() {
    // A bare modeled name the `@context` binds to an IRI under the S231 host that ends in a
    // modeled name is joined to be judged. Past the 8 MiB budget the join is refused, and the
    // key is not refused a second time as a bare name (issue #830, item 5).
    let huge = format!("http://data.ashrae.org:80/{}#unit", "p".repeat(9 << 20));
    for key in ["unit", " unit"] {
        let doc = with(document(binding("unit", &huge)), PORT, key, json!("K"));
        let diags = refusal(&doc);
        assert_eq!(
            diags.len(),
            1,
            "{key:?}: {:?}",
            diags.iter().map(|d| d.code).collect::<Vec<_>>()
        );
        assert_eq!(diags[0].code, DiagCode::ResourceLimitExceeded, "{key:?}");
    }
}
