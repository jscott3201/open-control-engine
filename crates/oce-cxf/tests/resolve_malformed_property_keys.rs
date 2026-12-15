//! A property key with an empty prefix, a doubled colon after a known prefix or whitespace inside
//! it, and a key whose namespace has an empty path segment, are refused (issue #830 item 3; owner
//! rulings of 2026-12-01).
//!
//! `":unit"`, `"S231: unit"` and `"S231 :unit"` loaded without the unit they wrote, with no
//! diagnostic: an empty prefix names nothing, and the whitespace rule trimmed only the ends. Each
//! is one `malformed-document` refusal now, saying what the key is. Every key with an empty prefix
//! is refused, whatever follows it, and so is a doubled colon after `S231`, `qudt` or a bound
//! prefix; the spelling to write is offered only where what follows is a modeled name. A key in
//! the S231 or a QUDT namespace written with an empty path segment
//! (`http://data.ashrae.org//S231#unit`) is a near miss of the namespace, one
//! `vocabulary-namespace-mismatch`, as each other near-miss edit is.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand. What
//! must still pass through is pinned beside it.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::resolve_unread_modeled_key_expansions::{
    S231_NAMES, binding, namespace_and_case, nodes, qudt_namespace,
};
use crate::resolve_unread_modeled_keys::{namespace, padded};
use crate::unit_documents::{
    PORT, S231, document, loaded, node_mut, refusal, rendered, terms, unit_only, upstream,
    upstream_context, with,
};

/// What a key with an empty prefix is, `name` the modeled name after its leading colon or colons.
fn empty_prefix_described(key: &str, name: Option<&str>) -> String {
    let what = "it has an empty prefix, which names no vocabulary";
    match name {
        Some(name) => {
            let colons = if key.starts_with("::") {
                "colons"
            } else {
                "colon"
            };
            format!("{what}; without its leading {colons} it is the modeled term `{name}`")
        }
        None => what.to_owned(),
    }
}

/// What a key with a doubled colon after `prefix` is.
fn doubled_described(prefix: &str, name: Option<&str>) -> String {
    let what = format!(
        "it has a doubled colon after the prefix `{prefix}`, so what follows names no term"
    );
    match name {
        Some(name) => format!("{what}; without the extra colon it is the modeled term `{name}`"),
        None => format!("{what}; use a single colon after the prefix"),
    }
}

/// The refusal of `key` on `node`, a colon defect described as `described`; `name` the modeled
/// name what follows the colons is, where it is one.
fn colon(node: &str, key: &str, described: &str, name: Option<&str>) -> Diagnostic {
    let advice = name
        .map(|name| format!("; write it as `S231:{name}`"))
        .unwrap_or_default();
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` names no property, so what it carries would be left unread: \
             {described}{advice}"
        ),
    )
    .with_subject(node)
}

/// The refusal of `key` on `node`, which holds whitespace inside it and is, without it, what
/// `without` says; `write` is the key to write where one is meant.
fn spaced(node: &str, key: &str, without: &str, write: Option<&str>) -> Diagnostic {
    let advice = write.map_or_else(
        || "write the modeled key exactly, with no whitespace".to_owned(),
        |key| format!("write it as `{key}`"),
    );
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` holds whitespace inside it, so it is read as no modeled \
             property and what it carries would be left unread; without that whitespace, \
             {without}; {advice}"
        ),
    )
    .with_subject(node)
}

/// `name` with its first letter in the other case.
fn first_cased(name: &str) -> String {
    let mut chars = name.chars();
    let first = chars.next().expect("a name");
    let other: String = if first.is_lowercase() {
        first.to_uppercase().collect()
    } else {
        first.to_lowercase().collect()
    };
    other + chars.as_str()
}

#[test]
fn an_empty_prefix_before_a_modeled_name_in_any_letter_case_is_refused_on_every_node() {
    for name in S231_NAMES {
        for key in [format!(":{name}"), format!(":{}", first_cased(name))] {
            for node in nodes() {
                for value in [json!("K"), json!(5), Json::Null] {
                    let described = empty_prefix_described(&key, Some(name));
                    assert_eq!(
                        refusal(&with(upstream(), node, &key, value.clone())),
                        [colon(node, &key, &described, Some(name))],
                        "{key} on {node} {value}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_key_with_an_empty_prefix_is_refused_whatever_follows_it() {
    // The owner's ruling of 2026-12-01, "refuse every one": the name behind the prefix need not
    // be modeled. A spelling is offered only where what follows the colons is a modeled name.
    for (key, name) in [
        (":note", None),
        (":x", None),
        (":", None),
        (":unit:", None),
        (": unit", None),
        ("::unit", Some("unit")),
        (":::unit", Some("unit")),
        ("::Min", Some("min")),
    ] {
        for node in nodes() {
            let described = empty_prefix_described(key, name);
            assert_eq!(
                refusal(&with(upstream(), node, key, json!("K"))),
                [colon(node, key, &described, name)],
                "{key:?} on {node}"
            );
        }
    }
    // A `@context` term of exactly that spelling does not read it: the key is not expanded.
    let mut context = upstream_context();
    context[":unit"] = json!("http://data.ashrae.org/S231#unit");
    assert_eq!(
        refusal(&with(document(context), PORT, ":unit", json!("K"))),
        [Diagnostic::error(
            DiagCode::MalformedDocument,
            "@context entry `:unit` is invalid: term names cannot start or end with a colon"
        )
        .with_subject(":unit")]
    );
}

#[test]
fn a_doubled_colon_after_a_known_or_bound_prefix_is_refused() {
    let mut context = upstream_context();
    context["ex"] = json!("http://example.org/v#");
    context["rdfs"] = json!("http://www.w3.org/2000/01/rdf-schema#");
    for (key, prefix, name) in [
        ("S231::unit", "S231", Some("unit")),
        ("S231:::Min", "S231", Some("min")),
        ("S231::", "S231", None),
        ("S231::note", "S231", None),
        ("qudt::hasUnit", "qudt", Some("hasUnit")),
        ("ex::note", "ex", None),
        ("ex::unit", "ex", None),
        ("rdfs::label", "rdfs", None),
    ] {
        let mut described = doubled_described(prefix, name);
        if key == "S231:::Min" {
            described = described.replace("extra colon ", "extra colons ");
        }
        assert_eq!(
            refusal(&with(document(context.clone()), PORT, key, json!("K"))),
            [colon(PORT, key, &described, name)],
            "{key:?}"
        );
    }
    let errors = refusal(&with(document(context), PORT, "ex: :x", Json::Null));
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("single colon"));
    assert!(!errors[0].message.contains("modeled key"));
    // `S231` and `qudt` are known whether or not the `@context` binds them.
    let plain = json!({ "S231": S231 });
    let described = doubled_described("qudt", Some("hasUnit"));
    assert_eq!(
        refusal(&with(document(plain), PORT, "qudt::hasUnit", json!("K"))),
        [colon(PORT, "qudt::hasUnit", &described, Some("hasUnit"))]
    );
}

#[test]
fn whitespace_inside_a_key_is_refused_naming_what_the_key_is_without_it() {
    let unit = "it names the modeled term `unit`";
    let s231_unit = Some("S231:unit");
    // Under the upstream context: `qudt` bound to the `#` schema namespace, `unit` to the `#`
    // unit vocabulary.
    for (key, without, write) in [
        ("S231: unit", unit.to_owned(), s231_unit),
        ("S231 :unit", unit.to_owned(), s231_unit),
        ("S231 : unit", unit.to_owned(), s231_unit),
        ("S231:un it", unit.to_owned(), s231_unit),
        (
            "S231: min",
            "it names the modeled term `min`".to_owned(),
            Some("S231:min"),
        ),
        // A second spelling of a modeled term, through the bound `qudt` prefix.
        ("qudt: hasUnit", unit.to_owned(), s231_unit),
        // Without the whitespace, one of the refused near misses: the case rule, the namespace,
        // a foreign namespace, the whole expansion in another case, an empty prefix.
        (
            "S231:Un it",
            "it differs only in letter case from `S231:unit`".to_owned(),
            s231_unit,
        ),
        (
            "HTTP://data.ashrae.org/S231# unit",
            "it names the modeled term `unit` in `HTTP://data.ashrae.org/S231#`".to_owned(),
            s231_unit,
        ),
        (
            "http://data.ashrae.org/S231P# unit",
            "it names the modeled term `unit` in `http://data.ashrae.org/S231P#`, where the S231 \
             vocabulary is not read"
                .to_owned(),
            s231_unit,
        ),
        (
            "http://data.ashrae.org/s231# unit",
            "its expansion differs only in letter case from that of `S231:unit`".to_owned(),
            s231_unit,
        ),
        (
            "S231 ::unit",
            doubled_described("S231", Some("unit")),
            s231_unit,
        ),
        // A bare name the context binds elsewhere: no one key is meant.
        (
            "un it",
            "it is the `@context` term that binds `http://qudt.org/vocab/unit#`, and the modeled \
             term `unit` in some letter case"
                .to_owned(),
            None,
        ),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("K"))),
            [spaced(PORT, key, &without, write)],
            "{key:?}"
        );
    }
    // Under a context that binds neither `qudt` nor `unit`.
    let plain = json!({ "S231": S231 });
    for (key, without, write) in [
        (
            "qudt:has Unit",
            "it reads as `qudt:hasUnit` under a `qudt` prefix the document's `@context` does not \
             bind",
            None,
        ),
        (
            "un it",
            "it is the modeled term `unit` without its namespace",
            Some("S231:unit"),
        ),
    ] {
        assert_eq!(
            refusal(&with(document(plain.clone()), PORT, key, json!("K"))),
            [spaced(PORT, key, without, write)],
            "{key:?}"
        );
    }
}

#[test]
fn a_malformed_key_in_surrounding_whitespace_too_is_one_whitespace_refusal() {
    for (key, without) in [
        (
            " S231: unit",
            "it holds whitespace inside it too, and without that, it names the modeled term `unit`",
        ),
        (
            "S231 :min ",
            "it holds whitespace inside it too, and without that, it names the modeled term `min`",
        ),
        (
            " :unit",
            "it has an empty prefix, which names no vocabulary; without its leading colon it is \
             the modeled term `unit`",
        ),
        (
            "S231::unit ",
            "it has a doubled colon after the prefix `S231`, so what follows names no term; \
             without the extra colon it is the modeled term `unit`",
        ),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("K"))),
            [padded(PORT, key, without)],
            "{key:?}"
        );
    }
}

#[test]
fn a_key_with_whitespace_inside_that_is_itself_a_term_names_its_binding_not_the_s231_spelling() {
    // The review of GitHub #856: the advice read the binding of the key without its whitespace,
    // so a key the author bound to a vendor property was told to write `S231:displayUnit`.
    let mut context = upstream_context();
    context["display Unit"] = json!("http://example.org/v#du");
    assert_eq!(
        refusal(&with(document(context), PORT, "display Unit", json!("K"))),
        [Diagnostic::error(
            DiagCode::MalformedDocument,
            "property key `display Unit` holds whitespace inside it, so it is read as no modeled \
             property and what it carries would be left unread; without that whitespace, it is \
             the modeled term `displayUnit` without its namespace; the key is the `@context` term \
             that binds `http://example.org/v#du`, which is no modeled property; write the bound \
             property with a prefix or as its full IRI"
        )
        .with_subject(PORT)]
    );
}

#[test]
fn a_node_with_a_context_of_its_own_is_refused_for_that_alone() {
    // Neither class is judged on a node that carries a `@context` of its own: the scoped context
    // is refused, and what the node's keys mean under it is not this engine's to say.
    let scoped = Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "node `{PORT}` declares a scoped `@context`; node-scoped contexts are not supported; \
             declare required bindings in the document-level `@context`"
        ),
    )
    .with_subject(PORT);
    for key in [
        ":unit",
        ":note",
        "S231::unit",
        "S231: unit",
        "S231 :unit",
        " :unit",
        " S231: unit",
    ] {
        let mut doc = with(upstream(), PORT, key, json!("K"));
        node_mut(&mut doc, PORT).insert("@context".to_owned(), json!({}));
        assert_eq!(refusal(&doc), std::slice::from_ref(&scoped), "{key:?}");
    }
}

#[test]
fn what_is_no_modeled_key_without_the_defect_still_passes_through() {
    let mut context = upstream_context();
    context["ex"] = json!("http://example.org/v#");
    let plain = rendered(&document(context.clone()));
    for key in [
        // A key with one colon after a prefix that is no vocabulary the engine reads, and a
        // doubled colon after a prefix the `@context` does not bind (an IRI of that scheme).
        "ex:note",
        "vendor::note",
        // Whitespace inside a key that is no modeled key or near miss without it either.
        "ex:my label",
        "S231:translation Software",
        "S231: units",
        "un its",
        "a b",
    ] {
        let doc = with(document(context.clone()), PORT, key, json!("K"));
        assert_eq!(rendered(&doc), plain, "{key:?}");
    }
}

#[test]
fn a_context_term_of_exactly_that_spelling_is_read_whitespace_and_all() {
    // A key read as written is never refused here: the document's own term names the property.
    let mut context = upstream_context();
    context["my unit"] = json!("http://data.ashrae.org/S231#unit");
    let doc = with(document(context), PORT, "my unit", json!("K"));
    assert_eq!(terms(&loaded(&doc), PORT), unit_only("K"));
}

#[test]
fn an_empty_path_segment_in_the_namespace_of_a_modeled_key_is_a_near_miss() {
    // Each loaded with no unit and no diagnostic: the empty segment was no edit of the near-miss
    // reading. One defect, one diagnostic, whatever comes with it.
    for (key, name, written) in [
        (
            "http://data.ashrae.org//S231#unit",
            "unit",
            "http://data.ashrae.org//S231#",
        ),
        (
            "http://data.ashrae.org///S231/min",
            "min",
            "http://data.ashrae.org///S231/",
        ),
        (
            "http://data.ashrae.org//s231#unit",
            "unit",
            "http://data.ashrae.org//s231#",
        ),
        (
            "https://data.ashrae.org//s231#hasUnit",
            "hasUnit",
            "https://data.ashrae.org//s231#",
        ),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("K"))),
            [namespace(PORT, key, name, written)],
            "{key}"
        );
    }
    let key = "HTTP://data.ashrae.org//S231#Unit";
    assert_eq!(
        refusal(&with(upstream(), PORT, key, json!("K"))),
        [namespace_and_case(
            PORT,
            key,
            "unit",
            "HTTP://data.ashrae.org//S231#"
        )]
    );
    // Through a prefix bound to such a spelling.
    let prefix = binding("s", "http://data.ashrae.org//S231#");
    assert_eq!(
        refusal(&with(document(prefix), PORT, "s:unit", json!("K"))),
        [namespace(
            PORT,
            "s:unit",
            "unit",
            "http://data.ashrae.org//S231#"
        )]
    );
    // `hasUnit`, in any case, in a QUDT namespace with an empty segment.
    for (key, written) in [
        (
            "http://qudt.org//schema/qudt#hasUnit",
            "http://qudt.org//schema/qudt#",
        ),
        (
            "http://qudt.org/schema//qudt/hasUnit",
            "http://qudt.org/schema//qudt/",
        ),
        (
            "https://qudt.org//schema/QUDT#hasUnit",
            "https://qudt.org//schema/QUDT#",
        ),
        (
            "http://qudt.org//schema/qudt#HasUnit",
            "http://qudt.org//schema/qudt#",
        ),
        (
            "http://qudt.org//vocab/unit#hasUnit",
            "http://qudt.org//vocab/unit#",
        ),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("K"))),
            [qudt_namespace(PORT, key, written)],
            "{key}"
        );
    }
    // In surrounding whitespace: the whitespace refusal, naming the near miss.
    let key = " http://data.ashrae.org//S231#unit";
    assert_eq!(
        refusal(&with(upstream(), PORT, key, json!("K"))),
        [padded(
            PORT,
            key,
            "it names the modeled term `unit` in `http://data.ashrae.org//S231#`"
        )]
    );
}
