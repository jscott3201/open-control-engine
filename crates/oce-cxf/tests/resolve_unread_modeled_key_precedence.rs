//! A key one edit from a modeled property, beside the rules that were there and at its limits
//! (issue #691; owner ruling of 2026-11-28): what only resembles a modeled key and still passes
//! through, one diagnostic for one defect, the order of the refusals, and what a megabyte of key
//! or of node `@id` costs a message. The three refused classes themselves are pinned in
//! `resolve_unread_modeled_keys.rs`, whose refusal builders this file shares.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::json;

use crate::resolve_unread_modeled_keys::{case, invisible, namespace, padded};
use crate::unit_documents::{
    ORPHAN, PORT, ROOT_INPUT, S231, document, loaded, node_mut, refusal, rendered, terms, upstream,
    upstream_context, with,
};

const ROOT: &str = "http://example.org#U";

#[test]
fn what_only_resembles_a_modeled_key_stays_a_pass_through_key() {
    let plain = rendered(&upstream());
    let mut context = upstream_context();
    context["ex"] = json!("http://example.org/v#");
    context["QUDT"] = json!("http://example.org/q#");
    context["s231"] = json!("http://example.org/s#");
    context["rdfs"] = json!("http://www.w3.org/2000/01/rdf-schema#");
    for key in [
        // Another vocabulary's property of a modeled name, in any case.
        "ex:unit",
        "ex:Unit",
        "ex:hasUnit",
        "rdfs:label",
        "http://example.org/v#MIN",
        // A prefix in another case that the document binds to another namespace.
        "QUDT:hasUnit",
        "QUDT:HasUnit",
        "s231:unit",
        "s231:Unit",
        // A name that is no modeled name once case is ignored.
        "S231:units",
        "S231:Unitt",
        "S231:hasUnits",
        "S231:Description",
        "S231:un_it",
        "qudt:hasUnits",
        "qudt:unit",
        // Another path, the retired one and a long s for the `S` among them.
        "http://data.ashrae.org/S231P/unit",
        "http://data.ashrae.org/\u{17F}231#unit",
        "http://example.org/S231#Unit",
        "http://example.org/s231#unit",
        // A dot segment before the path, alone and with the path in another case. (`https` and
        // a path in another case, and an empty segment, are near misses of the namespace since
        // issue #830.)
        "http://data.ashrae.org/./S231#unit",
        "http://data.ashrae.org/./s231#unit",
        // Another host, another port, user information, a percent-encoded octet.
        "http://www.data.ashrae.org/S231#unit",
        "http://data.ashrae.org.example.org/S231#unit",
        "http://data.ashrae.org:8080/S231#unit",
        "https://data.ashrae.org:80/S231#unit",
        "http://data.ashrae.org:443/S231#unit",
        "http://user@data.ashrae.org/S231#unit",
        "http://data.ashrae.org/S231#uni%74",
        "http://data.ashrae.org/%53231#unit",
        "ftp://data.ashrae.org/S231#unit",
        // A path that only begins like the namespace's.
        "http://data.ashrae.org/S231-extra#unit",
        "http://data.ashrae.org/S231X/unit",
        "http://data.ashrae.org/S231/2026/unit",
        // An unmodeled term in a near-miss namespace.
        "HTTP://data.ashrae.org/S231#description",
        "http://data.ashrae.org:80/S231#graphics",
        // A prefix in another case with a name that is no modeled name, and other prefixes.
        "s232:unit",
        "S2310:unit",
        "qudts:hasUnit",
        // A key with no prefix that is no modeled name.
        "Units",
        "unit_",
        "description",
    ] {
        let doc = with(document(context.clone()), PORT, key, json!("K"));
        assert_eq!(rendered(&doc), plain, "{key}");
        assert_eq!(
            terms(&loaded(&doc), PORT),
            (None, None, None),
            "{key} is not read"
        );
    }
}

#[test]
fn one_defect_is_one_diagnostic_beside_the_rules_that_were_there() {
    let errors = refusal(&with(upstream(), PORT, "qudt:HasQuantityKind", json!("K")));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, DiagCode::MalformedDocument);
    assert_eq!(errors[0].subject.as_deref(), Some(PORT));
    // The whitespace near miss of a modeled key keeps its refusal.
    assert_eq!(
        refusal(&with(upstream(), PORT, "S231:min ", json!(1.0))),
        [Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "property key \"S231:min \" on node `{PORT}` carries surrounding whitespace; \
                 without it, it names the modeled term `min`; write it as `S231:min`"
            ),
        )
        .with_subject(PORT)]
    );
    // A key that is a case or namespace near miss only once trimmed is one refusal, naming both.
    assert_eq!(
        refusal(&with(upstream(), PORT, " S231:Unit", json!("K"))),
        [padded(
            PORT,
            " S231:Unit",
            "it differs only in letter case from `S231:unit`"
        )]
    );
    assert_eq!(
        refusal(&with(
            upstream(),
            PORT,
            "HTTP://data.ashrae.org/S231#unit ",
            json!("K")
        )),
        [padded(
            PORT,
            "HTTP://data.ashrae.org/S231#unit ",
            "it names the modeled term `unit` in `HTTP://data.ashrae.org/S231#`"
        )]
    );
    // The `https:` spelling and the retired namespace keep the refusal they have had.
    for foreign in [
        "https://data.ashrae.org/S231#",
        "http://data.ashrae.org/S231P#",
    ] {
        let key = format!("{foreign}unit");
        assert_eq!(
            refusal(&with(upstream(), PORT, &key, json!("K"))),
            [Diagnostic::error(
                DiagCode::VocabularyNamespaceMismatch,
                format!(
                    "property `{key}` on node `{PORT}` names the modeled term `unit` in \
                     `{foreign}`; the S231 vocabulary is read only in \
                     `http://data.ashrae.org/S231#`; write it as `S231:unit`"
                ),
            )
            .with_subject(PORT)]
        );
    }
    // A case near miss beside the property itself is the near miss alone: it is no second
    // spelling, since it is not read.
    let both = with(upstream(), PORT, "S231:unit", json!("K"));
    assert_eq!(
        refusal(&with(both, PORT, "S231:Unit", json!("degC"))),
        [case(PORT, "S231:Unit", "S231:unit")]
    );
    // An invisible character in a key that is also a case near miss: the character, once.
    assert_eq!(
        refusal(&with(upstream(), PORT, "S231:Unit\u{200B}", json!("K"))),
        [invisible(
            PORT,
            "S231:Unit\\u{200B}",
            "U+200B, a format character (Cf)"
        )]
    );
    // The QUDT key's own near misses keep theirs (issue #675).
    assert_eq!(
        refusal(&with(
            upstream(),
            PORT,
            "HTTP://qudt.org/schema/qudt#hasUnit",
            json!("K")
        )),
        [Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            "property `HTTP://qudt.org/schema/qudt#hasUnit` names `hasUnit` in \
             `HTTP://qudt.org/schema/qudt#`; the QUDT schema property `hasUnit` is read only in \
             `http://qudt.org/schema/qudt#` and `http://qudt.org/schema/qudt/`; write it in one \
             of them, or write the unit as `S231:unit`",
        )
        .with_subject(PORT)]
    );
}

#[test]
fn a_key_written_twice_is_refused_for_the_repeat_alone() {
    let text = serde_json::to_string(&with(upstream(), PORT, "S231:Unit", json!("K")))
        .expect("serialize")
        .replace(
            "\"S231:Unit\":\"K\"",
            "\"S231:Unit\":\"K\",\"S231:Unit\":\"K\"",
        );
    let diags = match oce_cxf::import_cxf(text.as_bytes(), &oce_cxf::ResolveOptions::default()) {
        Err(oce_cxf::CxfError::Validation {
            diagnostics: diags, ..
        }) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(
        diags,
        [Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "node `{PORT}` writes the key `S231:Unit` 2 times; a key may appear once per \
                 node, and a repeat would silently keep only one of the values"
            ),
        )
        .with_subject(PORT)]
    );
}

#[test]
fn a_node_with_a_context_of_its_own_is_refused_for_what_does_not_depend_on_it() {
    // What a key means under a scoped context is not the engine's to say, so the case and the
    // namespace refusals are not raised beside the scoped-context one; an invisible character
    // is one under any context.
    let scoped = |key: &str| {
        let doc = with(upstream(), PORT, "@context", json!({ "S231": S231 }));
        refusal(&with(doc, PORT, key, json!("K")))
    };
    for key in ["S231:Unit", "HTTP://data.ashrae.org/S231#unit", "s231:unit"] {
        let diags = scoped(key);
        assert_eq!(diags.len(), 1, "{key}: {diags:?}");
        assert_eq!(diags[0].code, DiagCode::NonSubsetConstruct, "{key}");
        assert_eq!(diags[0].subject.as_deref(), Some(PORT), "{key}");
    }
    let diags = scoped("S231:unit\u{200B}");
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(diags.contains(&invisible(
        PORT,
        "S231:unit\\u{200B}",
        "U+200B, a format character (Cf)"
    )));
    assert!(
        diags
            .iter()
            .any(|diag| diag.code == DiagCode::NonSubsetConstruct)
    );
}

#[test]
fn every_refused_key_is_reported_and_in_one_order_whatever_the_node_order() {
    let build = || {
        let mut doc = upstream();
        for (node, key) in [
            (PORT, "S231:Unit"),
            (PORT, "S231:max\u{200B}"),
            (ROOT_INPUT, "HTTP://data.ashrae.org/S231#min"),
            (ROOT, "s231:label"),
            (ORPHAN, "S231:QUANTITY"),
        ] {
            doc = with(doc, node, key, json!("K"));
        }
        doc
    };
    let forward = refusal(&build());
    let mut reversed = build();
    reversed["@graph"].as_array_mut().expect("@graph").reverse();
    assert_eq!(forward.len(), 5, "{forward:?}");
    assert_eq!(refusal(&reversed), forward);
    for expected in [
        case(PORT, "S231:Unit", "S231:unit"),
        invisible(PORT, "S231:max\\u{200B}", "U+200B, a format character (Cf)"),
        namespace(
            ROOT_INPUT,
            "HTTP://data.ashrae.org/S231#min",
            "min",
            "HTTP://data.ashrae.org/S231#",
        ),
        case(ROOT, "s231:label", "S231:label"),
        case(ORPHAN, "S231:QUANTITY", "S231:quantity"),
    ] {
        assert!(forward.contains(&expected), "{expected:?}");
    }
}

#[test]
fn a_megabyte_of_key_or_of_node_id_does_not_size_a_message() {
    // A megabyte key with an invisible character at its end, and a megabyte of separators
    // between the namespace and the term: the same spelling can be an absolute IRI
    // (undeclared scheme) or compact text (declared prefix).
    let long = format!("ex:{}\u{200B}", "k".repeat(1 << 20));
    let diags = refusal(&with(upstream(), PORT, &long, json!("K")));
    assert_eq!(
        diags,
        [invisible(
            PORT,
            &format!("ex:{}…", "k".repeat(506)),
            "U+200B, a format character (Cf)"
        )]
    );
    let mut context = upstream_context();
    context["ex"] = json!("http://example.org/v#");
    assert_eq!(
        refusal(&with(document(context), PORT, &long, json!("K"))),
        [invisible(
            PORT,
            &format!("ex:{}…", "k".repeat(58)),
            "U+200B, a format character (Cf)"
        )]
    );
    let separators = format!("http://data.ashrae.org/S231{}unit", "/#".repeat(1 << 19));
    let quoted_key = format!("{}…", &separators[..509]);
    let quoted_namespace = format!("{}…", &separators[..509]);
    assert_eq!(
        refusal(&with(upstream(), PORT, &separators, json!("K"))),
        [namespace(PORT, &quoted_key, "unit", &quoted_namespace)]
    );
    // A megabyte `@id` is excerpted in the subject and is not copied into the message.
    let mut doc = upstream();
    let id = format!("http://example.org#{}", "n".repeat(1 << 20));
    let shown = format!("{}…", &id[..509]);
    node_mut(&mut doc, ORPHAN).insert("@id".to_owned(), json!(id));
    for key in [
        "S231:Unit",
        "S231:unit\u{200B}",
        "HTTP://data.ashrae.org/S231#unit",
    ] {
        let mut doc = doc.clone();
        doc["@graph"]
            .as_array_mut()
            .expect("@graph")
            .iter_mut()
            .find(|node| node["@id"] == id.as_str())
            .expect("the node")[key] = json!("K");
        let diags = refusal(&doc);
        assert_eq!(diags.len(), 1, "{key:?}");
        assert_eq!(diags[0].subject.as_deref(), Some(shown.as_str()));
        assert!(diags[0].message.len() < 512, "{}", diags[0].message.len());
    }
}
