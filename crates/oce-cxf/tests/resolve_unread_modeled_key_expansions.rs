//! A modeled key in another letter case anywhere in its expansion, a modeled name with no prefix,
//! and an invisible character in the `@context` (issue #691; owner rulings of 2026-11-28).
//!
//! `resolve_unread_modeled_keys.rs` pins the three classes on a key's local name and on the
//! authority of its namespace. These are the spellings that still loaded, silently and without
//! the unit or the bound they wrote:
//!
//! - **letter case anywhere in the expansion**: the namespace's path
//!   (`http://data.ashrae.org/s231#unit`), a near-miss namespace together with a name in
//!   another case (`HTTP://data.ashrae.org/S231#Unit`), each written as a full IRI, through a
//!   prefix or as a `@context` term;
//! - **a modeled name with no prefix** (`unit`, `Unit`), which no `@context` term reads as a
//!   modeled property: this engine reads no `@vocab`;
//! - **a `@context` term whose name or IRI carries a CXF invisible character**, refused
//!   where the context is read, so every key, typing token and `@id` through it is covered.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand. What
//! must still load is pinned beside it.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::resolve_unread_modeled_keys::{namespace, padded};
use crate::unit_documents::{
    INTEGER_OUTPUT, ORPHAN, PORT, ROLES, S231, document, loaded, node_mut, refusal, rendered,
    terms, unit_only, upstream, upstream_context, with,
};

const ROOT: &str = "http://example.org#U";
const BLOCK: &str = "http://example.org#U.add";

/// Every local name a modeled property is keyed by in the S231 namespace.
pub(crate) const S231_NAMES: [&str; 27] = [
    "hasInput",
    "hasOutput",
    "hasParameter",
    "hasConstant",
    "containsBlock",
    "hasInstance",
    "isConnectedTo",
    "isOfDataType",
    "label",
    "accessSpecifier",
    "value",
    "min",
    "max",
    "nominal",
    "unit",
    "quantity",
    "displayUnit",
    "isFinal",
    "isArray",
    "numberDimensions",
    "sizeOfDimensions",
    "hasFmuPath",
    "isConditionalComponent",
    "conditionalExpression",
    "isReplaceable",
    "hasUnit",
    "hasDisplayUnit",
];

pub(crate) fn nodes() -> Vec<&'static str> {
    ROLES
        .into_iter()
        .chain([ROOT, BLOCK, INTEGER_OUTPUT, ORPHAN])
        .collect()
}

pub(crate) fn expansion(node: &str, key: &str, modeled: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` is, once expanded, the IRI of `{modeled}`, the key of a modeled \
             property, in another letter case; an IRI is read in its exact case, so what the key \
             carries would be left unread; write it as `{modeled}`"
        ),
    )
    .with_subject(node)
}

pub(crate) fn namespace_and_case(node: &str, key: &str, name: &str, written: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::VocabularyNamespaceMismatch,
        format!(
            "property `{key}` names the modeled term `{name}`, written in another letter case, in \
             `{written}`; the S231 vocabulary is read only in `http://data.ashrae.org/S231#`; \
             write it as `S231:{name}`"
        ),
    )
    .with_subject(node)
}

pub(crate) fn qudt_namespace(node: &str, key: &str, written: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::VocabularyNamespaceMismatch,
        format!(
            "property `{key}` names `hasUnit` in `{written}`; the QUDT schema property `hasUnit` \
             is read only in `http://qudt.org/schema/qudt#` and `http://qudt.org/schema/qudt/`; \
             write it in one of them, or write the unit as `S231:unit`"
        ),
    )
    .with_subject(node)
}

fn bare(node: &str, key: &str, name: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` has no prefix, and no `@context` term of that name binds a \
             modeled property, so what it carries would be left unread; it is the modeled term \
             `{name}` without its namespace; write it as `S231:{name}`"
        ),
    )
    .with_subject(node)
}

/// The refusal of a bare modeled name that a `@context` term of that name binds to `binding`
/// (issue #830): it names the binding, and offers both spellings.
pub(crate) fn bare_bound(node: &str, key: &str, name: &str, binding: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` has no prefix and is the `@context` term that binds \
             `{binding}`, which is no modeled property, while the key is the modeled term \
             `{name}` in some letter case; such a key is not read, so what it carries would be \
             left unread; write `S231:{name}` for the modeled property, or the bound one with a \
             prefix or as its full IRI"
        ),
    )
    .with_subject(node)
}

/// The refusal of a `@context` term quoted as `quoted`: the message and the subject both carry
/// the term as an escaped excerpt (issue #830 for the subject).
fn invisible_in_context(quoted: &str, named: &str, part: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "@context term `{quoted}` carries {named} in {part}, which no reader can see; every \
             token read through the term would carry it; write the term without invisible characters"
        ),
    )
    .with_subject(quoted)
}

/// [`upstream_context`] with `term` bound to `iri`.
pub(crate) fn binding(term: &str, iri: &str) -> Json {
    let mut context = upstream_context();
    context[term] = json!(iri);
    context
}

#[test]
fn the_spellings_the_review_found_loading_are_refused() {
    // Each loaded with no unit or bound and no diagnostic. One defect, one diagnostic.
    let full = [
        (
            "http://data.ashrae.org/s231#unit",
            expansion(PORT, "http://data.ashrae.org/s231#unit", "S231:unit"),
        ),
        (
            "HTTP://data.ashrae.org/S231#Unit",
            namespace_and_case(
                PORT,
                "HTTP://data.ashrae.org/S231#Unit",
                "unit",
                "HTTP://data.ashrae.org/S231#",
            ),
        ),
        (
            "http://DATA.ashrae.org/S231#Min",
            namespace_and_case(
                PORT,
                "http://DATA.ashrae.org/S231#Min",
                "min",
                "http://DATA.ashrae.org/S231#",
            ),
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
    // Through a `@context` term, and through a prefix.
    let term = binding("myUnit", "http://data.ashrae.org/s231#unit");
    assert_eq!(
        refusal(&with(document(term), PORT, "myUnit", json!("K"))),
        [expansion(PORT, "myUnit", "S231:unit")]
    );
    let prefix = binding("s", "HTTP://data.ashrae.org/S231#");
    assert_eq!(
        refusal(&with(document(prefix), PORT, "s:Min", json!(1.0))),
        [namespace_and_case(
            PORT,
            "s:Min",
            "min",
            "HTTP://data.ashrae.org/S231#"
        )]
    );
}

#[test]
fn every_modeled_name_under_a_namespace_path_in_another_case_is_refused_on_every_node() {
    // The path is the one part of the namespace RFC 3986 leaves case-sensitive, so no namespace
    // rule reads it as S231's: the whole expansion is compared without case instead.
    for name in S231_NAMES {
        let modeled = format!("S231:{name}");
        for written in [
            "http://data.ashrae.org/s231#",
            "HTTP://DATA.ASHRAE.ORG/s231#",
            "Http://Data.Ashrae.Org/s231#",
        ] {
            let key = format!("{written}{name}");
            assert_eq!(
                refusal(&with(upstream(), PORT, &key, json!("K"))),
                [expansion(PORT, &key, &modeled)],
                "{key}"
            );
            // The name in another case too.
            let key = format!("{written}{}", name.to_uppercase());
            assert_eq!(
                refusal(&with(upstream(), PORT, &key, json!("K"))),
                [expansion(PORT, &key, &modeled)],
                "{key}"
            );
        }
    }
    let key = "http://data.ashrae.org/s231#unit";
    for node in nodes() {
        assert_eq!(
            refusal(&with(upstream(), node, key, json!("K"))),
            [expansion(node, key, "S231:unit")],
            "{node}"
        );
    }
    // Through a prefix bound to the path-case namespace, a name in either case.
    let lower = binding("lower", "http://data.ashrae.org/s231#");
    for (key, modeled) in [
        ("lower:unit", "S231:unit"),
        ("lower:Unit", "S231:unit"),
        ("lower:hasDisplayUnit", "S231:hasDisplayUnit"),
        ("lower:ha\u{17F}Unit", "S231:hasUnit"),
    ] {
        assert_eq!(
            refusal(&with(document(lower.clone()), PORT, key, json!("K"))),
            [expansion(PORT, key, modeled)],
            "{key}"
        );
    }
    // Only once trimmed: the whitespace refusal, naming what the key is without it.
    assert_eq!(
        refusal(&with(document(lower), PORT, " lower:unit", json!("K"))),
        [padded(
            PORT,
            " lower:unit",
            "its expansion differs only in letter case from that of `S231:unit`"
        )]
    );
}

#[test]
fn a_modeled_name_in_another_case_in_a_near_miss_namespace_is_one_namespace_refusal() {
    for (written, _) in [
        ("HTTP://data.ashrae.org/S231#", "scheme case"),
        ("http://DATA.ASHRAE.ORG/S231#", "host case"),
        ("http://data.ashrae.org:80/S231#", "the default port"),
        ("https://data.ashrae.org:443/S231#", "https and its port"),
        ("http://data.ashrae.org/S231/", "the other separator"),
        ("http://data.ashrae.org/S231", "no separator"),
    ] {
        for (local, name) in [
            ("Unit", "unit"),
            ("HASUNIT", "hasUnit"),
            ("isfinal", "isFinal"),
            ("MIN", "min"),
            ("containsBloc\u{212A}", "containsBlock"),
        ] {
            let key = format!("{written}{local}");
            assert_eq!(
                refusal(&with(upstream(), PORT, &key, json!("K"))),
                [namespace_and_case(PORT, &key, name, written)],
                "{key}"
            );
        }
        // The name as written keeps the refusal it had.
        let key = format!("{written}unit");
        assert_eq!(
            refusal(&with(upstream(), PORT, &key, json!("K"))),
            [namespace(PORT, &key, "unit", written)],
            "{key}"
        );
    }
    // Only once trimmed.
    assert_eq!(
        refusal(&with(
            upstream(),
            PORT,
            "HTTP://data.ashrae.org/S231#Unit ",
            json!("K")
        )),
        [padded(
            PORT,
            "HTTP://data.ashrae.org/S231#Unit ",
            "it names the modeled term `unit`, written in another letter case, in \
             `HTTP://data.ashrae.org/S231#`"
        )]
    );
}

#[test]
fn the_qudt_key_in_another_case_anywhere_in_its_expansion_is_refused() {
    for key in [
        "http://qudt.org/schema/QUDT#hasUnit",
        "http://qudt.org/Schema/qudt/hasUnit",
        "http://qudt.org/schema/QUDT#HasUnit",
        "HTTP://QUDT.ORG/SCHEMA/QUDT/HASUNIT",
    ] {
        for node in nodes() {
            assert_eq!(
                refusal(&with(upstream(), node, key, json!("K"))),
                [expansion(node, key, "qudt:hasUnit")],
                "{key} {node}"
            );
        }
    }
    // `qudt` bound to a schema namespace whose path is in another case.
    let cased = binding("qudt", "http://qudt.org/schema/QUDT#");
    assert_eq!(
        refusal(&with(document(cased), PORT, "qudt:hasUnit", json!("K"))),
        [expansion(PORT, "qudt:hasUnit", "qudt:hasUnit")]
    );
    // A near miss of a schema namespace, and the name in another case: the namespace refusal.
    for (written, local) in [
        ("https://qudt.org/schema/qudt#", "HasUnit"),
        ("HTTP://qudt.org/schema/qudt/", "hasunit"),
        ("http://qudt.org:80/schema/qudt#", "HASUNIT"),
        ("http://qudt.org/schema/qudt##", "HASUnit"),
    ] {
        let key = format!("{written}{local}");
        assert_eq!(
            refusal(&with(upstream(), PORT, &key, json!("K"))),
            [qudt_namespace(PORT, &key, written)],
            "{key}"
        );
    }
    // The first # already starts a schema local name; the ASCII rule precedes case folding.
    let key = "http://qudt.org/schema/qudt##ha\u{17F}Unit";
    let diags = refusal(&with(upstream(), PORT, key, json!("K")));
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, DiagCode::MalformedDocument);
    assert!(diags[0].message.contains("\\u{017F}"));
}

#[test]
fn what_is_two_edits_from_a_modeled_key_in_another_way_still_passes_through() {
    let plain = rendered(&upstream());
    for key in [
        // Another vocabulary's property of a modeled name, in any case.
        "http://example.org/S231#Unit",
        "http://example.org/s231#unit",
        "ex:Unit",
        // Another authority or scheme, or a dot segment, and the path in another case. (`https:`
        // or an empty segment with the path in another case is a near miss of the namespace
        // since issue #830.)
        "http://www.data.ashrae.org/s231#unit",
        "http://data.ashrae.org:8080/s231#unit",
        "ftp://data.ashrae.org/s231#unit",
        "http://data.ashrae.org/./s231#unit",
        // A path that is not the namespace's in any case.
        "http://data.ashrae.org/s231p#unit",
        "http://data.ashrae.org/s2310#unit",
        "http://data.ashrae.org/\u{17F}231#unit",
        // A name that is no modeled name in any case.
        "http://data.ashrae.org/s231#units",
        "http://data.ashrae.org/s231#description",
        "http://qudt.org/schema/QUDT#hasUnits",
        // The QUDT unit vocabulary with a name that is no `hasUnit` in any case. (`hasUnit` in
        // another case there is refused since issue #830.)
        "http://qudt.org/vocab/unit#hasunits",
        "http://qudt.org/vocab/Units#hasUnit",
    ] {
        let mut context = upstream_context();
        context["ex"] = json!("http://example.org/v#");
        let doc = with(document(context), PORT, key, json!("K"));
        assert_eq!(rendered(&doc), plain, "{key}");
        assert_eq!(terms(&loaded(&doc), PORT), (None, None, None), "{key}");
    }
}

#[test]
fn a_modeled_name_with_no_prefix_is_refused_in_any_letter_case_on_every_node() {
    // `S231` is the one prefix the context of this document does not let a bare name through:
    // it binds `unit` as a prefix, to the QUDT unit vocabulary.
    let context = json!({ "S231": S231 });
    for name in S231_NAMES {
        for key in [
            name.to_owned(),
            name.to_uppercase(),
            name.to_lowercase(),
            format!("{}{}", name[..1].to_uppercase(), &name[1..]),
        ] {
            assert_eq!(
                refusal(&with(document(context.clone()), PORT, &key, json!("K"))),
                [bare(PORT, &key, name)],
                "{key}"
            );
        }
    }
    for node in nodes() {
        for (key, name) in [
            ("unit", "unit"),
            ("Min", "min"),
            ("ha\u{17F}Unit", "hasUnit"),
        ] {
            for value in [json!("K"), json!(5), Json::Null] {
                assert_eq!(
                    refusal(&with(document(context.clone()), node, key, value.clone())),
                    [bare(node, key, name)],
                    "{key} {node} {value}"
                );
            }
        }
    }
    // Only once trimmed.
    assert_eq!(
        refusal(&with(document(context), PORT, " Unit", json!("K"))),
        [padded(
            PORT,
            " Unit",
            "it is the modeled term `unit` without its namespace"
        )]
    );
}

#[test]
fn a_bare_name_a_context_term_binds_elsewhere_is_refused_and_one_bound_to_the_property_is_read() {
    // The upstream context binds `unit` as a prefix, to the QUDT unit vocabulary: the bare key
    // `unit` is then that namespace's IRI, which is no property and is not read. The refusal
    // names the binding (issue #830).
    assert_eq!(
        refusal(&with(upstream(), PORT, "unit", json!("K"))),
        [bare_bound(
            PORT,
            "unit",
            "unit",
            "http://qudt.org/vocab/unit#"
        )]
    );
    // A term of a modeled name bound to another vocabulary's property is not read either.
    let rdfs_label = "http://www.w3.org/2000/01/rdf-schema#label";
    let label = binding("label", rdfs_label);
    assert_eq!(
        refusal(&with(document(label), PORT, "label", json!("a port"))),
        [bare_bound(PORT, "label", "label", rdfs_label)]
    );
    // A term bound to the modeled property is that property, whatever the term's name and
    // case: it is read as it was before this rule.
    let read = unit_only("K");
    for (term, iri) in [
        ("unit", format!("{S231}unit")),
        ("Unit", format!("{S231}unit")),
        ("UNIT", format!("{S231}hasUnit")),
        ("hasUnit", "http://qudt.org/schema/qudt#hasUnit".to_owned()),
        ("myUnit", format!("{S231}unit")),
    ] {
        let mut context = json!({ "S231": S231 });
        context[term] = json!(iri);
        let doc = with(document(context), PORT, term, json!("K"));
        assert_eq!(terms(&loaded(&doc), PORT), read, "{term}");
    }
    // A term of a modeled name bound to a near miss of the property keeps that refusal.
    let near = json!({ "S231": S231, "unit": "HTTP://data.ashrae.org/S231#unit" });
    assert_eq!(
        refusal(&with(document(near), PORT, "unit", json!("K"))),
        [namespace(
            PORT,
            "unit",
            "unit",
            "HTTP://data.ashrae.org/S231#"
        )]
    );
}

#[test]
fn a_bare_name_that_is_no_modeled_name_and_a_prefixed_one_still_pass_through() {
    let context = json!({ "S231": S231, "ex": "http://example.org/v#" });
    let plain = rendered(&document(context.clone()));
    for key in [
        "units",
        "Unitt",
        "description",
        // Whitespace inside a key that is no modeled name without it either. (`un it` is
        // refused since issue #830: `resolve_malformed_property_keys.rs`.)
        "un its",
        "comment",
        "ex:unit",
        "ex:Unit",
        "http://example.org/S231#Unit",
    ] {
        let doc = with(document(context.clone()), PORT, key, json!("K"));
        assert_eq!(rendered(&doc), plain, "{key}");
    }
}

#[test]
fn a_node_with_a_context_of_its_own_is_refused_for_the_scoped_context_alone() {
    for key in [
        "unit",
        "http://data.ashrae.org/s231#unit",
        "HTTP://data.ashrae.org/S231#Unit",
        "http://qudt.org/schema/QUDT#hasUnit",
    ] {
        let mut doc = with(document(json!({ "S231": S231 })), PORT, key, json!("K"));
        node_mut(&mut doc, PORT).insert("@context".to_owned(), json!({}));
        let diags = refusal(&doc);
        assert_eq!(diags.len(), 1, "{key}: {diags:?}");
        assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct, "{key}");
        assert!(diags[0].message.contains("scoped `@context`"), "{key}");
    }
}

#[test]
fn a_prefix_that_is_s231_with_a_long_s_and_is_not_bound_is_refused() {
    let case = |key: &str, modeled: &str| {
        Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "property key `{key}` differs only in letter case from `{modeled}`, the key of \
                 a modeled property; a key is read in its exact case, so what it carries would \
                 be left unread; write it as `{modeled}`"
            ),
        )
        .with_subject(PORT)
    };
    for (key, modeled) in [
        ("\u{17F}231:unit", "S231:unit"),
        ("\u{17F}231:Unit", "S231:unit"),
        ("\u{17F}231:hasUnit", "S231:hasUnit"),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("K"))),
            [case(key, modeled)],
            "{key}"
        );
    }
    // With a name that is no modeled name it is some other key.
    let plain = rendered(&upstream());
    let doc = with(upstream(), PORT, "\u{17F}231:units", json!("K"));
    assert_eq!(rendered(&doc), plain);
}

#[test]
fn a_context_term_whose_name_or_iri_carries_an_invisible_character_is_refused_once() {
    let zero_width = "U+200B, a format character (Cf)";
    // In the IRI a prefix binds: refused whether a key, a typing token, an `@id` or nothing at
    // all is written through it.
    let hidden = binding("v", "http://example.org/v\u{200B}#");
    let expected = [invisible_in_context(
        "v",
        zero_width,
        "the IRI it binds, `http://example.org/v\\u{200B}#`",
    )];
    assert_eq!(refusal(&document(hidden.clone())), expected);
    assert_eq!(
        refusal(&with(document(hidden.clone()), PORT, "v:note", json!("K"))),
        expected
    );
    let mut typed = document(hidden.clone());
    node_mut(&mut typed, ORPHAN).insert("@type".to_owned(), json!("v:RealInput"));
    assert_eq!(refusal(&typed), expected);
    let mut named = document(hidden);
    node_mut(&mut named, ORPHAN).insert("@id".to_owned(), json!("v:orphan"));
    let diags = refusal(&named);
    assert_eq!(diags, expected);
    assert!(!diags[0].message.contains('\u{200B}'));
    // In the IRI a whole-token term binds, and in a term's name.
    for (term, iri, quoted, named, part) in [
        (
            "v",
            "urn:example:\u{FE0F}",
            "v",
            "U+FE0F, a default-ignorable character",
            "the IRI it binds, `urn:example:\\u{FE0F}`",
        ),
        (
            "v\u{3000}",
            S231,
            "v\\u{3000}",
            "U+3000, a non-ASCII separator",
            "its name",
        ),
        (
            "note",
            "http://example.org/v#no\u{AD}te",
            "note",
            "U+00AD, a format character (Cf)",
            "the IRI it binds, `http://example.org/v#no\\u{00AD}te`",
        ),
        (
            "bel",
            "http://example.org/v#\u{7}",
            "bel",
            "U+0007, a control character (Cc)",
            "the IRI it binds, `http://example.org/v#\\u{0007}`",
        ),
        (
            "S\u{200B}231",
            S231,
            "S\\u{200B}231",
            zero_width,
            "its name",
        ),
        (
            "q\u{202E}",
            "http://example.org/q#",
            "q\\u{202E}",
            "U+202E, a format character (Cf)",
            "its name",
        ),
    ] {
        assert_eq!(
            refusal(&document(binding(term, iri))),
            [invisible_in_context(quoted, named, part)],
            "{term:?}"
        );
    }
    // Each such term is one refusal, in term order, with a bounded binding IRI.
    let long = format!("http://example.org/{}\u{200B}#", "p".repeat(1 << 20));
    let mut context = binding("b", &long);
    context["a\u{200B}"] = json!("http://example.org/a#");
    let diags = refusal(&document(context));
    assert_eq!(
        diags,
        [
            invisible_in_context("a\\u{200B}", zero_width, "its name"),
            invisible_in_context(
                "b",
                zero_width,
                &format!(
                    "the IRI it binds, `http://example.org/{}…`",
                    "p".repeat(509 - "http://example.org/".len())
                ),
            ),
        ]
    );
    assert!(diags[1].message.len() < 1024, "{}", diags[1].message.len());
    // A megabyte of term name is the subject at the same identifier limit, its character escaped wherever
    // it falls in them, and never raw (issue #830).
    let name = format!("{}\u{7}{}", "t".repeat(10), "t".repeat(1 << 20));
    let mut context = upstream_context();
    context[name.as_str()] = json!("http://example.org/t#");
    let diags = refusal(&document(context));
    let quoted = format!("{}\\u{{0007}}{}…", "t".repeat(10), "t".repeat(509 - 11));
    assert_eq!(
        diags,
        [invisible_in_context(
            &quoted,
            "U+0007, a control character (Cc)",
            "its name"
        )]
    );
    let subject = diags[0].subject.as_deref().expect("a subject");
    assert!(!subject.contains('\u{7}'), "{subject:?}");
    assert!(subject.len() <= 519, "{}", subject.len());
}

#[test]
fn a_context_binding_refused_for_its_form_keeps_that_refusal_and_a_clean_one_loads() {
    // An IRI that is no absolute IRI is refused as one, whatever it carries: a tab is whitespace
    // and a control character both, and the binding's form is the defect reported.
    let diags = refusal(&document(binding("v", "http://example.org/v\t#")));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct);
    assert!(
        diags[0].message.contains("not an absolute IRI"),
        "{diags:?}"
    );
    // Letters outside ASCII, visible ones, are no format or control character.
    let plain = rendered(&upstream());
    for (term, iri) in [
        ("v", "http://example.org/v#"),
        ("é", "http://example.org/é#"),
        ("温度", "http://example.org/温度#"),
    ] {
        assert_eq!(rendered(&document(binding(term, iri))), plain, "{term}");
    }
    // A keyword entry is not a term.
    let mut context = upstream_context();
    context["@version"] = json!(1.1);
    assert_eq!(
        refusal(&document(context))[0].code,
        DiagCode::NonSubsetConstruct
    );
}
