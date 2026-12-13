//! The CXF importer refuses a term (`S231:unit`, `S231:quantity`, `S231:displayUnit`) carrying a
//! CXF invisible character as `wrong-shape` naming the key, on every
//! role it reads one: a boundary's string, and a sequence or block parameter's string, typed
//! literal `@value` or IRI node `@id` (issue #629; owner ruling of 2026-11-12). The character
//! class is the engine loader's own, reached through the facade (`oce_api::is_cxf_invisible`),
//! and the last test holds the two readers to the same verdict on each character.

use oce_api::{DiagCode, Engine, is_cxf_invisible};
use oce_author::{ImportError, ImportErrorKind, ImportOptions, SourceForm, import_cxf};
use serde_json::{Value as Json, json};

use crate::support::fixture;

const BOUNDARY: &str = "urn:oce:author:econ_enable.TOut";
const PARAMETER: &str = "urn:oce:author:econ_enable.dTHys";
const BLOCK_PARAMETER: &str = "urn:oce:author:econ_enable.hys.uLow";
const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";
const TERMS: [&str; 3] = ["S231:unit", "S231:quantity", "S231:displayUnit"];

/// The characters the ruling names: a zero-width space, a byte-order mark, U+2060, U+180E, a soft
/// hyphen, two bidirectional controls, an astral tag, NUL, U+0001, U+001F, DEL and a C1 control,
/// and the controls that are also whitespace (tab, line feed, U+000B, U+000C, carriage return,
/// U+0085).
const INVISIBLE: [char; 26] = [
    '\u{FE0F}',
    '\u{034F}',
    '\u{3164}',
    '\u{E0100}',
    '\u{A0}',
    '\u{2028}',
    '\u{2029}',
    '\u{200B}',
    '\u{FEFF}',
    '\u{2060}',
    '\u{180E}',
    '\u{AD}',
    '\u{202E}',
    '\u{2066}',
    '\u{E0001}',
    '\u{0}',
    '\u{1}',
    '\u{1F}',
    '\u{7F}',
    '\u{9F}',
    '\t',
    '\n',
    '\u{B}',
    '\u{C}',
    '\r',
    '\u{85}',
];

/// Private use and visible symbols are outside the refused class.
const OUTSIDE: [char; 3] = ['\u{E000}', '°', 'µ'];

fn golden() -> Json {
    let text = std::fs::read_to_string(fixture("emit/econ_enable.cxf.json")).expect("golden");
    serde_json::from_str(&text).expect("golden parses")
}

fn with(id: &str, key: &str, value: &Json) -> Json {
    let mut doc = golden();
    let node = doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|node| node["@id"] == id)
        .unwrap_or_else(|| panic!("no node `{id}`"));
    node[key] = value.clone();
    doc
}

fn import(doc: &Json) -> Result<(), ImportError> {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    import_cxf(&bytes, &ImportOptions::new()).map(|_| ())
}

/// The refusal's subject and kind, its rendering checked to carry no invisible character.
fn refusal(doc: &Json) -> (String, ImportErrorKind) {
    match import(doc) {
        Err(error) => {
            assert_eq!(error.source, SourceForm::Cxf);
            let shown = error.to_string();
            assert!(
                !shown
                    .chars()
                    .any(|c| is_cxf_invisible(c) || INVISIBLE.contains(&c)),
                "the refusal carries an invisible character as it is: {shown:?}"
            );
            (error.subject, error.kind)
        }
        Ok(()) => panic!("expected a refusal, but it imported"),
    }
}

fn wrong_shape(subject: &str, key: &str) -> (String, ImportErrorKind) {
    (
        subject.to_owned(),
        ImportErrorKind::WrongShape {
            key: key.to_owned(),
        },
    )
}

/// Each form a role reads a term in, wrapping `text`.
fn forms(node: &str, text: &str) -> Vec<Json> {
    let bare = json!(text);
    if node == BOUNDARY {
        return vec![bare];
    }
    vec![
        bare,
        json!({ "@value": text, "@type": XSD_STRING }),
        json!({ "@id": text }),
    ]
}

#[test]
fn an_invisible_character_is_refused_at_every_position_on_every_role_and_form() {
    import(&golden()).expect("the golden imports");
    for c in INVISIBLE {
        // At the start, in the middle and at the end of a visible term, and alone (a whitespace
        // control alone is blank, refused the same way).
        for text in [
            format!("{c}K"),
            format!("de{c}gC"),
            format!("K{c}"),
            c.to_string(),
        ] {
            for key in TERMS {
                for node in [BOUNDARY, PARAMETER, BLOCK_PARAMETER] {
                    for value in forms(node, &text) {
                        assert_eq!(
                            refusal(&with(node, key, &value)),
                            wrong_shape(node, key),
                            "{node} {key} {value}"
                        );
                    }
                }
            }
        }
    }
    // Padded with spaces, and a 1 MiB term.
    let long = format!("K\u{200B}{}", "x".repeat(1 << 20));
    for text in [" \u{200B} ", " K\u{FEFF} ", "\t\u{200B}", long.as_str()] {
        for key in TERMS {
            for node in [BOUNDARY, PARAMETER, BLOCK_PARAMETER] {
                assert_eq!(
                    refusal(&with(node, key, &json!(text))),
                    wrong_shape(node, key),
                    "{node} {key}"
                );
            }
        }
    }
}

#[test]
fn visible_and_private_use_terms_still_import() {
    for c in OUTSIDE {
        let text = format!("K{c}");
        for key in TERMS {
            for node in [BOUNDARY, PARAMETER, BLOCK_PARAMETER] {
                for value in forms(node, &text) {
                    // A `unit` or `displayUnit` IRI node is read through the engine's closed
                    // unit table (issue #631), which is another rule's: the block below.
                    if value.get("@id").is_some() && key != "S231:quantity" {
                        continue;
                    }
                    import(&with(node, key, &value))
                        .unwrap_or_else(|e| panic!("{node} {key} {value}: {e}"));
                }
            }
        }
        // The same text as a unit IRI node, behind the S231 namespace (the fallback
        // modelica-json writes). This rule still refuses none of it; the table reads it as the
        // unit string unless it holds whitespace, which no IRI does.
        let fallback = json!({ "@id": format!("http://data.ashrae.org/S231#{text}") });
        for key in ["S231:unit", "S231:displayUnit"] {
            for node in [BOUNDARY, PARAMETER, BLOCK_PARAMETER] {
                let outcome = import(&with(node, key, &fallback));
                if c.is_whitespace() {
                    assert_eq!(
                        outcome.map_err(|e| (e.subject, e.kind)),
                        Err(wrong_shape(node, key)),
                        "{node} {key} {c:?}"
                    );
                } else {
                    outcome.unwrap_or_else(|e| panic!("{node} {key} {c:?}: {e}"));
                }
            }
        }
    }
    // A parameter's bound is not a term: a string bound carrying one is not this rule's, as in the
    // engine.
    for node in [PARAMETER, BLOCK_PARAMETER] {
        for key in ["S231:min", "S231:max"] {
            import(&with(node, key, &json!("yMin\u{200B}")))
                .unwrap_or_else(|e| panic!("{node} {key}: {e}"));
        }
    }
}

#[test]
fn padded_terms_are_refused_but_internal_spaces_survive() {
    for node in [BOUNDARY, PARAMETER, BLOCK_PARAMETER] {
        for key in TERMS {
            import(&with(node, key, &json!("m s"))).expect("internal space");
            for text in [" K", "K "] {
                for value in forms(node, text) {
                    assert_eq!(refusal(&with(node, key, &value)), wrong_shape(node, key));
                }
            }
        }
    }
}

#[test]
fn invisible_keys_and_typing_tokens_are_refused_without_echoing_them() {
    let root = "urn:oce:author:econ_enable";
    for c in INVISIBLE {
        let key = format!("S231:u{c}nit");
        assert_eq!(
            refusal(&with(BOUNDARY, &key, &json!("K"))),
            (
                BOUNDARY.to_owned(),
                ImportErrorKind::UnknownKey {
                    key: oce_api::quoted_identifier(&key)
                }
            )
        );
        for (node, key, value) in [
            (root, "@type", json!(format!("urn:example:a{c}b"))),
            (
                root,
                "@type",
                json!(["S231:Block", format!("urn:example:a{c}b")]),
            ),
            (
                "urn:oce:author:econ_enable.sub",
                "@type",
                json!(format!(
                    "urn:a{c}b#Buildings.Controls.OBC.CDL.Reals.Subtract"
                )),
            ),
            (
                PARAMETER,
                "S231:isOfDataType",
                json!({"@id":format!("S231:Re{c}al")}),
            ),
        ] {
            assert_eq!(refusal(&with(node, key, &value)), wrong_shape(node, key));
        }
    }
    for key in ["S231:ｕnit", "S231:u\u{E000}nit"] {
        assert!(matches!(
            refusal(&with(BOUNDARY, key, &json!("K"))).1,
            ImportErrorKind::UnknownKey { .. }
        ));
    }
}

#[test]
fn long_unknown_keys_are_bounded_before_escaping() {
    let key = format!("S231:\u{034F}{}tail", "x".repeat(8192));
    let (subject, ImportErrorKind::UnknownKey { key }) =
        refusal(&with(BOUNDARY, &key, &json!("K")))
    else {
        panic!("expected unknown key");
    };
    assert_eq!(subject, BOUNDARY);
    assert!(key.starts_with("S231:\\u{034F}"));
    assert!(key.ends_with('…'));
    assert!(key.len() < 530);
}

#[test]
fn a_catalog_typed_constant_refuses_terms_even_without_a_datatype() {
    for (family, value) in [
        ("Integers", json!(1)),
        ("Logical", json!(true)),
        ("Reals", json!(1)),
    ] {
        let mut doc = golden();
        let graph = doc["@graph"].as_array_mut().unwrap();
        let block = "urn:oce:author:econ_enable.hys";
        let id = format!("{block}.k");
        let owner = graph.iter_mut().find(|n| n["@id"] == block).unwrap();
        owner["@type"] = json!(format!(
            "http://example.org#Buildings.Controls.OBC.CDL.{family}.Sources.Constant"
        ));
        owner["S231:hasParameter"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id}));
        graph.push(json!({"@id":id,"S231:value":value}));
        import(&doc).expect("control imports");
        for key in TERMS {
            let mut case = doc.clone();
            case["@graph"].as_array_mut().unwrap().last_mut().unwrap()[key] = json!("K");
            if family == "Reals" {
                import(&case).expect("an integer literal can bind a Real");
            } else {
                assert_eq!(refusal(&case), wrong_shape(&id, key));
            }
        }
    }
}

#[test]
fn integer_and_boolean_parameters_cannot_carry_terms() {
    for (kind, value) in [("Integer", json!(1)), ("Boolean", json!(true))] {
        for key in TERMS {
            let mut doc = with(PARAMETER, key, &json!("K"));
            let node = doc["@graph"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|n| n["@id"] == PARAMETER)
                .unwrap();
            node["S231:isOfDataType"]["@id"] = json!(format!("S231:{kind}"));
            node["S231:value"] = value.clone();
            assert_eq!(refusal(&doc), wrong_shape(PARAMETER, key));
        }
    }
}

/// Whether the engine's loader refuses `doc` for the term on `node`, read through the facade.
fn engine_refuses(doc: &Json, node: &str) -> bool {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    match Engine::new().load_cxf(&bytes) {
        Ok(_) => false,
        Err(error) => {
            let diags = error.diagnostics();
            assert!(
                diags
                    .iter()
                    .all(|d| d.code == DiagCode::MalformedDocument
                        && d.subject.as_deref() == Some(node)),
                "only the term's refusal: {diags:?}"
            );
            !diags.is_empty()
        }
    }
}

#[test]
fn the_importer_and_the_engine_refuse_the_same_characters() {
    // Both readers' verdict on each character, at the end of a visible term, on a boundary unit and
    // a parameter quantity: the importer refuses exactly where the engine does.
    let golden = golden();
    let mut engine_loads = Engine::new();
    engine_loads
        .load_cxf(&serde_json::to_vec(&golden).expect("serialize"))
        .expect("the engine loads the golden");
    for (c, invisible) in INVISIBLE
        .iter()
        .map(|&c| (c, true))
        .chain(OUTSIDE.iter().map(|&c| (c, false)))
    {
        let text = format!("K{c}");
        for (node, key) in [(BOUNDARY, "S231:unit"), (PARAMETER, "S231:quantity")] {
            let doc = with(node, key, &json!(text));
            assert_eq!(
                import(&doc).is_err(),
                invisible,
                "the importer on U+{:04X}",
                u32::from(c)
            );
            assert_eq!(
                engine_refuses(&doc, node),
                invisible,
                "the engine on U+{:04X}",
                u32::from(c)
            );
        }
    }
}
