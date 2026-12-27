//! The CXF importer refuses a term (`S231:unit`, `S231:quantity`, `S231:displayUnit`) carrying a
//! CXF invisible character as `wrong-shape` naming the key, on every
//! role it reads one: a boundary's string, and a sequence or block parameter's string, typed
//! literal `@value` or IRI node `@id` (issue #629; owner ruling of 2026-11-12). The character
//! class is the engine loader's own, reached through the facade (`oce_api::is_cxf_invisible`),
//! and the last test holds the two readers to the same verdict on each character.

use oce_api::{DiagCode, Engine, is_cxf_invisible};
use oce_author::{ImportError, ImportErrorKind, ImportOptions, SourceForm, import_cxf};
use serde_json::{Value as Json, json};

use crate::expected_error::{Expected, expected};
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
fn refusal(doc: &Json) -> ImportError {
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
            error
        }
        Ok(()) => panic!("expected a refusal, but it imported"),
    }
}

fn wrong_shape(subject: &str, key: &str) -> Expected<ImportError> {
    expected!(ImportError {
        subject: subject.to_owned(),
        kind: expected!(ImportErrorKind::WrongShape {
            key: key.to_owned(),
        })
    })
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
                    assert_eq!(outcome, wrong_shape(node, key), "{node} {key} {c:?}");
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
            let doc = with(node, key, &json!("m s"));
            import(&doc).expect("internal space");
            assert!(!engine_refuses(&doc, node));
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
            expected!(ImportError {
                subject: BOUNDARY.to_owned(),
                kind: expected!(ImportErrorKind::UnknownKey {
                    key: format!("S231:u\\u{{{:04X}}}nit", u32::from(c))
                })
            })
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
            refusal(&with(BOUNDARY, key, &json!("K"))).kind,
            ImportErrorKind::UnknownKey { .. }
        ));
    }
}

#[test]
fn context_names_are_checked_even_when_they_look_like_keywords() {
    for prefix in ["@vo", "ba"] {
        let mut doc = golden();
        let term = format!("{prefix}\u{FE0F}cab");
        doc["@context"][&term] = json!("urn:example:visible");
        let shown = format!("{prefix}\\u{{FE0F}}cab");
        assert!(engine_refuses(&doc, &shown));
        assert_eq!(
            refusal(&doc),
            expected!(ImportError {
                subject: "document",
                kind: expected!(ImportErrorKind::UnknownKey { key: shown })
            })
        );
    }
}

#[test]
fn an_invisible_binding_is_not_an_undefined_term() {
    for term in ["base", "S231", "unit", "qudt"] {
        let mut doc = golden();
        doc["@context"][term] = json!("urn:example:a\u{FE0F}b");
        assert!(engine_refuses(&doc, term));
        let error = import(&doc).unwrap_err();
        assert_eq!(
            refusal(&doc),
            wrong_shape("document", &format!("@context.{term}"))
        );
        assert!(
            error.to_string().contains(&format!("binding for `{term}`")),
            "{error}"
        );
    }
}

#[test]
fn unresolved_references_are_bounded_at_each_lookup() {
    let iri = format!("urn:\u{FE0F}{}", "x".repeat(8192));
    let root = "urn:oce:author:econ_enable";
    let mut outside = with(root, "S231:hasInput", &json!({"@id":iri}));
    outside["@graph"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":iri,"@type":"S231:RealInput"}));
    for doc in [
        with(root, "S231:hasInput", &json!({"@id":iri})),
        with(BOUNDARY, "S231:isConnectedTo", &json!({"@id":iri})),
        outside,
    ] {
        assert_eq!(
            refusal(&doc).kind,
            expected!(ImportErrorKind::Unresolved {
                reference: format!("urn:\\u{{FE0F}}{}…", "x".repeat(502)),
            })
        );
    }
}

#[test]
fn duplicate_keys_and_namespace_excerpts_escape_before_display() {
    let key = format!("a\u{034F}{}", "b".repeat(8192));
    let bytes = format!(r#"{{"{key}":1,"{key}":2}}"#);
    let err = import_cxf(bytes.as_bytes(), &ImportOptions::new()).unwrap_err();
    let shown = format!("a\\u{{034F}}{}…", "b".repeat(506));
    assert_eq!(
        err.kind,
        expected!(ImportErrorKind::NotStrictJson {
            source: expected!(oce_author::StrictJson::DuplicateKey { key: shown })
        })
    );
    let mut doc = golden();
    doc["@context"]["S231"] = json!(format!("urn:{}", "x".repeat(8192)));
    let ImportErrorKind::NamespaceMismatch { term, found, .. } = refusal(&doc).kind else {
        panic!("wrong namespace")
    };
    assert_eq!(term, "S231");
    assert_eq!(found, format!("urn:{}…", "x".repeat(505)));
}

#[test]
fn long_unknown_keys_are_bounded_before_escaping() {
    let key = format!("S231:\u{034F}{}tail", "x".repeat(8192));
    let refused = refusal(&with(BOUNDARY, &key, &json!("K")));
    assert_eq!(refused.subject, BOUNDARY);
    let ImportErrorKind::UnknownKey { key, .. } = refused.kind else {
        panic!("expected unknown key");
    };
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
fn block_declarations_restrict_terms_even_when_the_catalog_allows_them() {
    let package = "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.OperationModes";
    for (datatype, value) in [
        ("S231:Integer", json!(1)),
        ("S231:Boolean", json!(true)),
        (package, json!(1)),
    ] {
        let mut doc = with(BLOCK_PARAMETER, "S231:value", &value);
        let index = doc["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .position(|n| n["@id"] == BLOCK_PARAMETER)
            .unwrap();
        doc["@graph"][index]["S231:isOfDataType"] = json!({"@id": datatype});
        import(&doc).expect("well-shaped value without terms");
        for key in TERMS {
            let mut case = doc.clone();
            case["@graph"][index][key] = json!("K");
            assert_eq!(
                refusal(&case),
                wrong_shape(BLOCK_PARAMETER, key),
                "{datatype}"
            );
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
    let _ = engine_loads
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
