//! Lexical property spelling checks across literal and context-expanded graph keys.

use oce_diag::DiagCode;
use serde_json::{Value as Json, json};

use crate::resolve_unread_modeled_keys::namespace;
use crate::unit_documents::{
    PORT, S231, document, loaded, refusal, rendered, terms, unit_only, upstream, upstream_context,
    with,
};

#[test]
fn a_whole_token_binding_precedes_wrapper_interpretation() {
    let mut context = upstream_context();
    // Colon-bearing terms must agree with their own expansion.
    context["<S231"] = json!("urn:vendor:");
    context["<S231:unit>"] = json!("urn:vendor:unit>");
    context["<S231:ｕnit>"] = json!("urn:vendor:ｕnit>");
    context["<min>"] = json!(format!("{S231}unit"));
    let doc = document(context);
    let plain = rendered(&doc);
    for key in ["<S231:unit>", "<S231:ｕnit>"] {
        assert_eq!(rendered(&with(doc.clone(), PORT, key, json!("K"))), plain);
    }
    let exact = with(doc.clone(), PORT, "<min>", json!("K"));
    assert_eq!(terms(&loaded(&exact), PORT), unit_only("K"));
}

#[test]
fn a_wrapped_term_cannot_hide_a_non_ascii_binding() {
    let mut context = upstream_context();
    context["<alias>"] = json!(format!("{S231}ｕnit"));
    let doc = document(context);
    let errors = refusal(&with(doc, PORT, "<alias>", json!("K")));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].subject.as_deref(), Some(PORT));
    assert_eq!(errors[0].code, DiagCode::MalformedDocument);
    assert!(errors[0].message.contains("\\u{FF55}"));
    assert!(!errors[0].message.contains('ｕ'));
}

#[test]
fn spaced_keyword_look_alikes_must_compact_to_a_modeled_name() {
    let mut context = upstream_context();
    context["vendor"] = json!(format!("{S231}unit"));
    let doc = document(context);
    let plain = rendered(&doc);
    for key in [
        "@value",
        "@language",
        "@index",
        "@ven dor",
        "@un its",
        "@has Inputs",
    ] {
        assert_eq!(
            rendered(&with(doc.clone(), PORT, key, Json::Null)),
            plain,
            "{key}"
        );
    }
    for key in ["@un it", "@has Input", "@ h as  DisplayUnit"] {
        let errors = refusal(&with(doc.clone(), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1, "{key}");
        assert_eq!(errors[0].code, DiagCode::MalformedDocument);
        assert_eq!(errors[0].subject.as_deref(), Some(PORT));
        assert!(errors[0].message.contains(key), "{errors:?}");
    }
}

#[test]
fn wrapper_candidates_use_the_ordinary_spelling_checks_once() {
    let mut context = upstream_context();
    context["s"] = json!(format!("{S231}{}", ".".repeat(8192)));
    context["ex"] = json!("urn:vendor:");
    let doc = document(context);
    for key in [
        "@S231:unit.",
        "@S231: unit",
        "@S231:Unit",
        "@S231::unit",
        "<qudt: hasUnit>",
        "_:S231:_unit",
        "<s:unit>",
        "@s:unit",
    ] {
        let errors = refusal(&with(doc.clone(), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1, "{key}");
        assert_eq!(errors[0].subject.as_deref(), Some(PORT));
        assert_eq!(errors[0].code, DiagCode::MalformedDocument);
        assert!(errors[0].message.contains(key), "{errors:?}");
        assert!(errors[0].message.len() < 512);
    }
    let plain = rendered(&doc);
    for key in [
        "@value",
        "@language",
        "@ex:unit.",
        "<ex: unit>",
        "@S231:units",
        "@S231:description",
    ] {
        assert_eq!(
            rendered(&with(doc.clone(), PORT, key, Json::Null)),
            plain,
            "{key}"
        );
    }
}

#[test]
fn modeled_local_names_require_ascii_even_beyond_the_excerpt() {
    for (key, escape) in [
        ("S231:ｕnit", "\\u{FF55}"),
        ("http://data.ashrae.org/S231#ｕnit", "\\u{FF55}"),
        ("S231:u\u{E000}nit", "\\u{E000}"),
        ("S231:u\u{301}nit", "\\u{0301}"),
        ("S231:u\u{2028}nit", "\\u{2028}"),
        ("S231:u\u{2029}nit", "\\u{2029}"),
        ("S231:u\u{3000}nit", "\\u{3000}"),
        ("S231:u\u{1680}nit", "\\u{1680}"),
        ("S231:u\u{A0}nit", "\\u{00A0}"),
        ("S231:un\u{3B9}t", "\\u{03B9}"),
        ("S231:\u{1D42E}nit", "\\u{1D42E}"),
        ("S231:isСonditionalComponent", "\\u{0421}"),
        ("S231:conditionalExpressiοn", "\\u{03BF}"),
        ("qudt:hasＵnit", "\\u{FF35}"),
        ("qudt:hasQuantityKindπ", "\\u{03C0}"),
        ("http://qudt.org/schema/qudt#otherπ", "\\u{03C0}"),
        ("http://qudt.org/schema/qudt/otherπ", "\\u{03C0}"),
        ("S231:unknownπ", "\\u{03C0}"),
        ("http://qudt.org/schema/qudt/hasＵnit", "\\u{FF35}"),
        (&format!("S231:{}π", "x".repeat(8192)), "\\u{03C0}"),
    ] {
        let errors = refusal(&with(upstream(), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1);
        let d = &errors[0];
        assert_eq!(d.code, DiagCode::MalformedDocument);
        assert_eq!(d.subject.as_deref(), Some(PORT));
        assert!(d.message.replace('…', "").is_ascii(), "{d:?}");
        assert!(d.message.contains(escape) && d.message.len() < 512, "{d:?}");
    }
}

#[test]
fn wrappers_and_ascii_prefix_case_cannot_hide_non_ascii_locals() {
    for context in [json!({}), upstream_context()] {
        for key in [
            "s231:ｕnit",
            "QUDT:hasｕnit",
            "qudt:ｕ",
            "S231:ｕnit",
            "@S231:ｕnit",
            "<S231:ｕnit>",
            "<s231:ｕnit>",
            "@Qudt:hasｕnit",
            "_:S231:ｕnit",
            "<http://qudt.org/schema/qudt/hasｕnit>",
        ] {
            let errors = refusal(&with(document(context.clone()), PORT, key, Json::Null));
            assert_eq!(errors.len(), 1, "{key}");
            assert_eq!(errors[0].subject.as_deref(), Some(PORT));
            assert_eq!(errors[0].code, DiagCode::MalformedDocument);
            assert!(errors[0].message.contains("\\u{FF55}"), "{errors:?}");
            assert!(!errors[0].message.contains('ｕ'));
        }
    }
}

#[test]
fn an_explicit_foreign_binding_wins_over_prefix_case() {
    let context = json!({"S231": S231, "s231":"urn:vendor:", "QUDT":"urn:other:", "qudt":"urn:v:"});
    let plain = rendered(&document(context.clone()));
    for key in [
        "s231:ｕnit",
        "QUDT:hasＵnit",
        "@s231:ｕnit",
        "<QUDT:hasＵnit>",
        "qudt:hasQuantityKindπ",
        "Ｓ231:ｕnit",
        "ＱUDT:hasＵnit",
        "ex:ｕnit",
    ] {
        assert_eq!(
            rendered(&with(document(context.clone()), PORT, key, Json::Null)),
            plain,
            "{key}"
        );
    }
}

#[test]
fn a_binding_can_supply_part_or_all_of_a_misspelled_local_name() {
    let mut context = upstream_context();
    context["s"] = json!(S231);
    context["q"] = json!("http://qudt.org/schema/qudt/");
    context["partial"] = json!(format!("{S231}isСondi"));
    context["whole"] = json!(format!("{S231}{}π", "a".repeat(8192)));
    context["punctuated"] = json!(format!("{S231}unit."));
    context["mistyped"] = json!("http:/data.ashrae.org/S231#");
    for (key, escape) in [
        ("s:ｕnit", "\\u{FF55}"),
        ("@s:ｕ nit", "\\u{FF55}"),
        ("<q:hasＵnit>", "\\u{FF35}"),
        ("q:hasＵnit", "\\u{FF35}"),
        ("partial:tionalComponent", "\\u{0421}"),
        ("whole", "\\u{03C0}"),
        ("s:_hasInput", "hasInput"),
        ("<s:unit>", "unit"),
        ("punctuated", "unit"),
        ("q:hasUnit;", "hasUnit"),
    ] {
        let errors = refusal(&with(document(context.clone()), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::MalformedDocument, "{key}");
        assert!(errors[0].message.contains(escape), "{errors:?}");
    }
    assert_eq!(
        refusal(&with(document(context), PORT, "mistyped:unit", Json::Null)),
        [namespace(
            PORT,
            "mistyped:unit",
            "unit",
            "http:/data.ashrae.org/S231#"
        )]
    );
}

#[test]
fn whitespace_compaction_checks_the_expanded_local_name() {
    let mut context = upstream_context();
    context["s"] = json!(S231);
    context["q"] = json!("http://qudt.org/schema/qudt/");
    context["hidden"] = json!(format!("{S231}ｕnit"));
    for key in ["s:ｕ nit", " s:ｕ nit ", "q:hasｕ nit", "hid den"] {
        let errors = refusal(&with(document(context.clone()), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1, "{key}");
        assert_eq!(errors[0].code, DiagCode::MalformedDocument);
        assert!(errors[0].message.contains("\\u{FF55}"));
        assert!(!errors[0].message.contains('ｕ'));
    }
    let plain = rendered(&document(context.clone()));
    for key in ["ex:ｕ nit", "s:un its"] {
        assert_eq!(
            rendered(&with(document(context.clone()), PORT, key, Json::Null)),
            plain
        );
    }
}

#[test]
fn edge_punctuation_has_no_length_cutoff() {
    for n in [86, 87, 88, 8192] {
        let dots = ".".repeat(n);
        for key in [
            format!("S231:unit{dots}"),
            format!("{S231}{dots}hasInput{dots}"),
            format!("qudt:{dots}hasUnit"),
        ] {
            let errors = refusal(&with(upstream(), PORT, &key, Json::Null));
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].code, DiagCode::MalformedDocument);
            assert!(errors[0].message.len() < 700);
        }
    }
}

#[test]
fn a_long_binding_can_supply_edge_but_not_internal_punctuation() {
    let dots = ".".repeat(8192);
    let mut context = upstream_context();
    context["start"] = json!(format!("{S231}{dots}un"));
    context["end"] = json!(format!("{S231}unit{dots}"));
    context["middle"] = json!(format!("{S231}un{dots}"));
    context["q"] = json!(format!("http://qudt.org/schema/qudt/{dots}"));
    for key in ["start:it", "end", "end:;", "q:hasUnit"] {
        let errors = refusal(&with(document(context.clone()), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::MalformedDocument, "{key}");
    }
    let plain = rendered(&document(context.clone()));
    for key in ["middle:it", "end:other", "start:its", "q:unit"] {
        assert_eq!(
            rendered(&with(document(context.clone()), PORT, key, Json::Null)),
            plain
        );
    }
}

#[test]
fn punctuation_in_repeated_bindings_does_not_spend_the_join_budget() {
    // Nine joins would exceed the 8 MiB document budget. The prefix is examined once;
    // each use contributes only the suffix to the spelling check.
    let mut context = upstream_context();
    context["s"] = json!(format!("{S231}{}", ".".repeat(1 << 20)));
    let mut doc = document(context);
    for name in [
        "unit",
        "min",
        "max",
        "nominal",
        "quantity",
        "hasInput",
        "hasOutput",
        "hasParameter",
        "hasUnit",
        "hasDisplayUnit",
    ] {
        for key in [format!("s:{name}"), format!("@s:{name}")] {
            doc = with(doc, PORT, &key, Json::Null);
        }
    }
    let errors = refusal(&doc);
    assert_eq!(errors.len(), 20);
    assert!(errors.iter().all(|d| d.code == DiagCode::MalformedDocument));
}

#[test]
fn backslashes_can_replace_the_final_qudt_schema_separator() {
    for key in [
        r"http:\\qudt.org\schema\qudt\hasUnit",
        r"http://qudt.org/schema/qudt\hasUnit",
    ] {
        let errors = refusal(&with(upstream(), PORT, key, Json::Null));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::VocabularyNamespaceMismatch);
    }
    let key = r"http:\\qudt.org\schema\qudt\hasQuantityKind";
    let errors = refusal(&with(upstream(), PORT, key, Json::Null));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, DiagCode::VocabularyNamespaceMismatch);
    assert_eq!(errors[0].subject.as_deref(), Some(PORT));
    assert_eq!(
        rendered(&with(
            upstream(),
            crate::unit_documents::PARAMETER,
            key,
            Json::Null
        )),
        rendered(&upstream())
    );
}

#[test]
fn malformed_authority_is_a_namespace_error_only_for_modeled_properties() {
    for key in [
        "http:/data.ashrae.org/S231#unit",
        "http:///data.ashrae.org/S231#unit",
        "//data.ashrae.org/S231#unit",
        "data.ashrae.org/S231#unit",
        r"http:\\data.ashrae.org\S231#unit",
        r"http:\data.ashrae.org/S231#hasInput",
        "http:/qudt.org/schema/qudt#hasUnit",
        "qudt.org/schema/qudt#hasUnit",
        "//qudt.org/schema/qudt/hasUnit",
    ] {
        let errors = refusal(&with(upstream(), PORT, key, json!("K")));
        assert_eq!(errors.len(), 1);
        assert_eq!(
            errors[0].code,
            DiagCode::VocabularyNamespaceMismatch,
            "{key}"
        );
    }
}

#[test]
fn punctuation_and_keyword_look_alikes_do_not_hide_properties() {
    for key in [
        "s231::unit",
        "QUDT::hasUnit",
        "Qudt::hasUnit",
        "S231:unit:",
        "S231:unit.",
        "S231:.unit",
        "S231:_unit",
        "S231:unit;",
        "<S231:unit>",
        "S231:hasDisplayUnit;",
        "@unit",
        "@S231:unit",
        "@hasInput",
        "_:unit",
        "qudt:hasUnit.",
        "http://data.ashrae.org/S231#_hasInput",
    ] {
        let errors = refusal(&with(upstream(), PORT, key, json!("K")));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::MalformedDocument, "{key}");
    }
}

#[test]
fn extensions_and_prefix_look_alikes_stay_unread() {
    let plain = rendered(&upstream());
    for key in [
        "S231：unit",
        "Ｓ231:unit",
        "ex:ｕnit",
        "ex:_unit",
        "S231:unitNote",
        "S231:unit.kind",
        "S231:uni%74",
        "http://example.org/S231#ｕnit",
        "http:/www.data.ashrae.org/S231#unit",
        "http:/data.ashrae.org:8080/S231#unit",
        "http:/data.ashrae.org/S231P#unit",
        "S231:description",
        "S231:icon",
        "S231:graphics",
        "S231:documentation",
        "http:/data.ashrae.org/S231#description",
        "@language",
        "@value",
        "qudt:hasQuantityKinds",
    ] {
        assert_eq!(
            rendered(&with(upstream(), PORT, key, json!("K"))),
            plain,
            "{key:?}"
        );
    }
    let errors = refusal(&with(upstream(), PORT, "qudt:hasQuantityKind", json!("K")));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, DiagCode::MalformedDocument);
    assert_eq!(errors[0].subject.as_deref(), Some(PORT));
}
