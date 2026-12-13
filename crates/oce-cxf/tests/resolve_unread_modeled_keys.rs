//! A key one edit from a modeled property is refused, never left unread (issue #691; owner
//! ruling of 2026-11-28).
//!
//! A key is a modeled property only when its expanded IRI is `<namespace><term>` byte for byte.
//! A key one edit from that used to stay in the pass-through map: the document loaded without
//! the unit or the bound it wrote, with no diagnostic and with the content id of the document
//! that writes none. Three classes are refused, and nothing is normalised:
//!
//! - any key of a `@graph` node carrying a Unicode `Cf` or `Cc` character: `malformed-document`;
//! - a key that is a modeled key once compared without case: `malformed-document`;
//! - a modeled term in a scheme-case, host-case, default-port or separator variant of the S231
//!   namespace: `vocabulary-namespace-mismatch`.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand, on
//! every node kind of the shared composite. A message holds the key and the namespace as
//! written, each an escaped excerpt; the node is the subject.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::unit_documents::{
    INTEGER_OUTPUT, ORPHAN, PORT, ROLES, S231, UNIT_HASH, document, loaded, node_mut, refusal,
    rendered, terms, unit_only, upstream, upstream_context, with,
};

/// The fixture the issue's repro table is measured on.
const MODELICA_JSON_STYLE: &str = include_str!("fixtures/modelica_json_style.jsonld");
/// The node of that fixture whose `S231:unit` the table replaces, as the fixture writes its
/// `@id`.
const GAIN_OUTPUT: &str = "ex:Buildings.Controls.OBC.Examples.SupplyGain.gai.y";

const ROOT: &str = "http://example.org#U";
const BLOCK: &str = "http://example.org#U.add";

/// Every modeled term and the two second spellings: every local name a modeled property is
/// keyed by in the S231 namespace.
const S231_NAMES: [&str; 27] = [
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

/// Every near-miss spelling of the S231 namespace a modeled term is refused in, with what
/// differs. Each is a legal `@context` binding and, followed by a term, a legal full-IRI key.
/// (`https://data.ashrae.org/S231#` itself has been refused since issue #383, with its own
/// message.)
const NEAR_NAMESPACES: [(&str, &str); 14] = [
    ("HTTP://data.ashrae.org/S231#", "scheme case"),
    ("hTTp://data.ashrae.org/S231#", "scheme case"),
    ("http://DATA.ASHRAE.ORG/S231#", "host case"),
    ("http://Data.Ashrae.org/S231#", "host case"),
    ("http://data.ashrae.org:80/S231#", "the default port"),
    ("http://data.ashrae.org:/S231#", "an empty port"),
    ("HTTPS://data.ashrae.org/S231#", "https and scheme case"),
    ("https://DATA.ashrae.org/S231#", "https and host case"),
    ("https://data.ashrae.org:443/S231#", "https and its port"),
    ("http://data.ashrae.org/S231/", "the other separator"),
    ("http://data.ashrae.org/S231", "no separator"),
    ("http://data.ashrae.org/S231##", "the separator twice"),
    ("http://data.ashrae.org/S231#/", "a separator too many"),
    ("HTTPS://DATA.ASHRAE.ORG:443/S231//", "every class at once"),
];

fn nodes() -> Vec<&'static str> {
    ROLES
        .into_iter()
        .chain([ROOT, BLOCK, INTEGER_OUTPUT, ORPHAN])
        .collect()
}

/// A string, a unit IRI, a value of no term shape and `null`: a key is refused whatever it
/// carries.
fn values() -> [Json; 4] {
    [json!("K"), json!({ "@id": "unit:K" }), json!(5), Json::Null]
}

pub(crate) fn invisible(node: &str, key: &str, found: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` carries {found}, which no reader can see; write the key \
             without invisible characters"
        ),
    )
    .with_subject(node)
}

pub(crate) fn case(node: &str, key: &str, modeled: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` differs only in letter case from `{modeled}`, the key of a \
             modeled property; a key is read in its exact case, so what it carries would be left \
             unread; write it as `{modeled}`"
        ),
    )
    .with_subject(node)
}

pub(crate) fn namespace(node: &str, key: &str, name: &str, written: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::VocabularyNamespaceMismatch,
        format!(
            "property `{key}` names the modeled term `{name}` in `{written}`; the S231 \
             vocabulary is read only in `http://data.ashrae.org/S231#`; write it as `S231:{name}`"
        ),
    )
    .with_subject(node)
}

pub(crate) fn padded(node: &str, key: &str, without: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{key}` carries surrounding whitespace; without it, {without}, which \
             is not read either; write the modeled key exactly"
        ),
    )
    .with_subject(node)
}

/// `name` with its first letter in the other case, all in upper case, and all in lower case,
/// less any that is `name` itself.
fn case_variants(name: &str) -> Vec<String> {
    let mut chars = name.chars();
    let first = chars.next().expect("a name");
    let flipped = if first.is_ascii_uppercase() {
        first.to_ascii_lowercase()
    } else {
        first.to_ascii_uppercase()
    };
    let mut variants = vec![
        format!("{flipped}{}", chars.as_str()),
        name.to_ascii_uppercase(),
        name.to_ascii_lowercase(),
    ];
    variants.retain(|variant| variant != name);
    variants.dedup();
    variants
}

/// The repro fixture with `gai.y`'s `S231:unit` replaced by `key`.
fn repro(key: &str) -> Json {
    let mut doc: Json = serde_json::from_str(MODELICA_JSON_STYLE).expect("fixture is JSON");
    let node = node_mut(&mut doc, GAIN_OUTPUT);
    node.remove("S231:unit").expect("gai.y carries S231:unit");
    node.insert(key.to_owned(), json!("K"));
    doc
}

#[test]
fn every_key_of_the_repro_table_is_refused() {
    // The issue's table, and the prefix-case rows its review added: each loaded with no
    // warning and with the content id of the document that writes no unit.
    let table = [
        (
            "qudt:HasUnit",
            case(GAIN_OUTPUT, "qudt:HasUnit", "qudt:hasUnit"),
        ),
        (
            "S231:hasunit",
            case(GAIN_OUTPUT, "S231:hasunit", "S231:hasUnit"),
        ),
        ("S231:Unit", case(GAIN_OUTPUT, "S231:Unit", "S231:unit")),
        (
            "S231:unit\u{200B}",
            invisible(
                GAIN_OUTPUT,
                "S231:unit\\u{200B}",
                "U+200B, a format character (Cf)",
            ),
        ),
        (
            "qudt:has\u{AD}Unit",
            invisible(
                GAIN_OUTPUT,
                "qudt:has\\u{00AD}Unit",
                "U+00AD, a format character (Cf)",
            ),
        ),
        (
            "qudt:hasUnit\u{200B}",
            invisible(
                GAIN_OUTPUT,
                "qudt:hasUnit\\u{200B}",
                "U+200B, a format character (Cf)",
            ),
        ),
        (
            "HTTP://data.ashrae.org/S231#unit",
            namespace(
                GAIN_OUTPUT,
                "HTTP://data.ashrae.org/S231#unit",
                "unit",
                "HTTP://data.ashrae.org/S231#",
            ),
        ),
        (
            "HTTP://data.ashrae.org/S231#hasUnit",
            namespace(
                GAIN_OUTPUT,
                "HTTP://data.ashrae.org/S231#hasUnit",
                "hasUnit",
                "HTTP://data.ashrae.org/S231#",
            ),
        ),
        (
            "http://data.ashrae.org:80/S231#hasUnit",
            namespace(
                GAIN_OUTPUT,
                "http://data.ashrae.org:80/S231#hasUnit",
                "hasUnit",
                "http://data.ashrae.org:80/S231#",
            ),
        ),
        (
            "http://data.ashrae.org:80/S231#unit",
            namespace(
                GAIN_OUTPUT,
                "http://data.ashrae.org:80/S231#unit",
                "unit",
                "http://data.ashrae.org:80/S231#",
            ),
        ),
        (
            "QUDT:hasUnit",
            case(GAIN_OUTPUT, "QUDT:hasUnit", "qudt:hasUnit"),
        ),
        (
            "Qudt:hasUnit",
            case(GAIN_OUTPUT, "Qudt:hasUnit", "qudt:hasUnit"),
        ),
        ("s231:unit", case(GAIN_OUTPUT, "s231:unit", "S231:unit")),
    ];
    for (key, expected) in table {
        assert_eq!(refusal(&repro(key)), [expected], "{key:?}");
    }
    // The controls: the fixture loads as written, and with the unit under the compact key.
    loaded(&serde_json::from_str(MODELICA_JSON_STYLE).expect("fixture is JSON"));
    loaded(&repro("S231:unit"));
}

#[test]
fn an_invisible_character_in_any_key_is_refused_on_every_node() {
    // In a modeled key, an unmodeled S231 key, another vocabulary's key, a key that expands
    // nowhere and a `@`-keyword: `(the key, the key as quoted, the character named)`.
    let keys = [
        (
            "S231:min\u{200B}",
            "S231:min\\u{200B}",
            "U+200B, a format character (Cf)",
        ),
        (
            "\u{FEFF}S231:unit",
            "\\u{FEFF}S231:unit",
            "U+FEFF, a format character (Cf)",
        ),
        (
            "S231:de\u{AD}scription",
            "S231:de\\u{00AD}scription",
            "U+00AD, a format character (Cf)",
        ),
        (
            "ex:no\u{2060}te",
            "ex:no\\u{2060}te",
            "U+2060, a format character (Cf)",
        ),
        (
            "http://example.org/v#k\u{202E}",
            "http://example.org/v#k\\u{202E}",
            "U+202E, a format character (Cf)",
        ),
        (
            "plain\u{0}key",
            "plain\\u{0000}key",
            "U+0000, a control character (Cc)",
        ),
        (
            "S231:m\u{85}ax",
            "S231:m\\u{0085}ax",
            "U+0085, a control character (Cc)",
        ),
        (
            "S231:max\u{1B}",
            "S231:max\\u{001B}",
            "U+001B, a control character (Cc)",
        ),
        (
            "@ty\u{200B}pe",
            "@ty\\u{200B}pe",
            "U+200B, a format character (Cf)",
        ),
        (
            "@index\u{7}",
            "@index\\u{0007}",
            "U+0007, a control character (Cc)",
        ),
    ];
    for node in nodes() {
        for (key, quoted, found) in keys {
            for value in values() {
                assert_eq!(
                    refusal(&with(upstream(), node, key, value)),
                    [invisible(node, quoted, found)],
                    "{node} {key:?}"
                );
            }
        }
    }
}

#[test]
fn a_control_character_among_surrounding_whitespace_is_refused_where_no_other_rule_does() {
    // A tab or a line break around a key that names a modeled property once trimmed is the
    // whitespace near miss it has been since issue #383, once.
    let near = with(upstream(), PORT, "S231:min\t", json!(1.0));
    assert_eq!(
        refusal(&near),
        [Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "property key \"S231:min\\t\" on node `{PORT}` carries surrounding whitespace; \
                 without it, it names the modeled term `min`; write it as `S231:min`"
            ),
        )
        .with_subject(PORT)]
    );
    // Surrounding invisible characters on other keys are refused too.
    for (key, quoted, found) in [
        (
            "\u{A0}ex:note",
            "\\u{00A0}ex:note",
            "U+00A0, a non-ASCII separator",
        ),
        (
            "ex:note\u{3000}",
            "ex:note\\u{3000}",
            "U+3000, a non-ASCII separator",
        ),
        (
            "ex:note\t",
            "ex:note\\u{0009}",
            "U+0009, a control character (Cc)",
        ),
        (
            "\nex:note",
            "\\u{000A}ex:note",
            "U+000A, a control character (Cc)",
        ),
        (
            "@note\t",
            "@note\\u{0009}",
            "U+0009, a control character (Cc)",
        ),
        (
            "S231:description\r\n",
            "S231:description\\u{000D}\\u{000A}",
            "U+000D, a control character (Cc)",
        ),
    ] {
        assert_eq!(
            refusal(&with(upstream(), PORT, key, json!("x"))),
            [invisible(PORT, quoted, found)],
            "{key:?}"
        );
    }
    // Spaces alone carry no such character: around a key that names nothing modeled they load.
    let plain = rendered(&upstream());
    for key in [" ex:note ", "ex:note "] {
        assert_eq!(
            rendered(&with(upstream(), PORT, key, json!("x"))),
            plain,
            "{key:?}"
        );
    }
    // An invisible character inside a key that also has surrounding whitespace: once.
    assert_eq!(
        refusal(&with(upstream(), PORT, " S231:un\u{200B}it ", json!("K"))),
        [invisible(
            PORT,
            " S231:un\\u{200B}it ",
            "U+200B, a format character (Cf)"
        )]
    );
}

#[test]
fn every_modeled_name_in_another_letter_case_is_refused_in_every_spelling_of_its_key() {
    let mut context = upstream_context();
    context["s"] = json!(S231);
    context["hu"] = json!(format!("{S231}HasUnit"));
    for name in S231_NAMES {
        for variant in case_variants(name) {
            let modeled = format!("S231:{name}");
            // Compact, through another prefix bound to the namespace, and by full IRI.
            for key in [
                format!("S231:{variant}"),
                format!("s:{variant}"),
                format!("{S231}{variant}"),
            ] {
                assert_eq!(
                    refusal(&with(document(context.clone()), PORT, &key, json!("K"))),
                    [case(PORT, &key, &modeled)],
                    "{key}"
                );
            }
            // The literal `S231:` prefix reads in the namespace in a document that binds none.
            let key = format!("S231:{variant}");
            assert_eq!(
                refusal(&with(document(json!({})), PORT, &key, json!("K"))),
                [case(PORT, &key, &modeled)],
                "{key}, no S231 binding"
            );
        }
    }
    // A `@context` term that expands to such a key is the key it stands for.
    assert_eq!(
        refusal(&with(document(context), PORT, "hu", json!("K"))),
        [case(PORT, "hu", "S231:hasUnit")]
    );
}

#[test]
fn the_qudt_key_in_another_letter_case_is_refused_under_both_schema_namespaces() {
    for binding in [
        "http://qudt.org/schema/qudt#",
        "http://qudt.org/schema/qudt/",
    ] {
        let mut context = upstream_context();
        context["qudt"] = json!(binding);
        for local in ["HasUnit", "hasunit", "HASUNIT", "hasUNIT"] {
            for key in [format!("qudt:{local}"), format!("{binding}{local}")] {
                for node in nodes() {
                    assert_eq!(
                        refusal(&with(document(context.clone()), node, &key, json!("K"))),
                        [case(node, &key, "qudt:hasUnit")],
                        "{node} {key}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_prefix_in_another_letter_case_that_the_context_does_not_bind_is_refused() {
    // RFC 3986 section 3.1 compares a scheme without case, and JSON-LD reads an unbound prefix
    // as one: `s231:unit` and `QUDT:hasUnit` name no property and plainly mean one.
    let unbound = json!({ "unit": UNIT_HASH });
    let bound = upstream_context();
    for context in [unbound, bound] {
        for (key, modeled) in [
            ("s231:unit", "S231:unit"),
            ("s231:Unit", "S231:unit"),
            ("S231:Unit", "S231:unit"),
            ("s231:min", "S231:min"),
            ("s231:hasUnit", "S231:hasUnit"),
            ("s231:isConnectedTo", "S231:isConnectedTo"),
            ("QUDT:hasUnit", "qudt:hasUnit"),
            ("Qudt:hasUnit", "qudt:hasUnit"),
            ("qUDT:HASUNIT", "qudt:hasUnit"),
        ] {
            for node in nodes() {
                assert_eq!(
                    refusal(&with(document(context.clone()), node, key, json!("K"))),
                    [case(node, key, modeled)],
                    "{node} {key}"
                );
            }
        }
    }
    // `qudt:HasUnit` with no `qudt` binding: the prefix is exact and the name is not.
    assert_eq!(
        refusal(&with(
            document(json!({ "S231": S231 })),
            PORT,
            "qudt:HasUnit",
            json!("K")
        )),
        [case(PORT, "qudt:HasUnit", "qudt:hasUnit")]
    );
}

#[test]
fn every_modeled_name_in_a_near_miss_of_the_s231_namespace_is_refused() {
    for (written, how) in NEAR_NAMESPACES {
        let mut context = upstream_context();
        context["x"] = json!(written);
        for name in S231_NAMES {
            // By full IRI, and through a prefix bound to the near miss.
            let full = format!("{written}{name}");
            assert_eq!(
                refusal(&with(upstream(), PORT, &full, json!("K"))),
                [namespace(PORT, &full, name, written)],
                "{full} ({how})"
            );
            let compact = format!("x:{name}");
            assert_eq!(
                refusal(&with(document(context.clone()), PORT, &compact, json!("K"))),
                [namespace(PORT, &compact, name, written)],
                "{compact} under {written} ({how})"
            );
        }
        // On every node, for a unit.
        for node in nodes() {
            let key = format!("{written}unit");
            for value in values() {
                assert_eq!(
                    refusal(&with(upstream(), node, &key, value)),
                    [namespace(node, &key, "unit", written)],
                    "{node} {key}"
                );
            }
        }
        // A binding alone is not judged: a document that keys nothing modeled through it loads.
        assert_eq!(
            rendered(&document(context.clone())),
            rendered(&upstream()),
            "{written}"
        );
        assert_eq!(
            rendered(&with(document(context), PORT, "x:description", json!("d"))),
            rendered(&upstream()),
            "{written}"
        );
    }
    // A `@context` term that expands to such a key is the key it stands for.
    let term = json!({ "S231": S231, "u": "HTTP://data.ashrae.org/S231#unit" });
    assert_eq!(
        refusal(&with(document(term), PORT, "u", json!("K"))),
        [namespace(PORT, "u", "unit", "HTTP://data.ashrae.org/S231#")]
    );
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
fn malformed_authority_is_a_namespace_error_only_for_modeled_properties() {
    for key in [
        "http:/data.ashrae.org/S231#unit",
        "http:///data.ashrae.org/S231#unit",
        "//data.ashrae.org/S231#unit",
        "data.ashrae.org/S231#unit",
        r"http:\\data.ashrae.org\S231#unit",
        r"http:\data.ashrae.org/S231#hasInput",
        "http:/qudt.org/schema/qudt#hasUnit",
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
        "qudt:hasQuantityKind",
    ] {
        assert_eq!(
            rendered(&with(upstream(), PORT, key, json!("K"))),
            plain,
            "{key:?}"
        );
    }
}

#[test]
fn the_unit_under_the_exact_key_is_read_where_each_near_miss_was_refused() {
    // The control for every refusal above: the exact spellings are read, as one unit.
    for key in [
        "S231:unit".to_owned(),
        "S231:hasUnit".to_owned(),
        "qudt:hasUnit".to_owned(),
        format!("{S231}unit"),
    ] {
        let doc = with(upstream(), PORT, &key, json!("K"));
        assert_eq!(terms(&loaded(&doc), PORT), unit_only("K"), "{key}");
    }
}
