//! The modeled-term lists of [`super`], pinned against the DTO and against near spellings.

use super::*;

/// Build a node carrying every modeled term under its compact key.
fn every_compact_term() -> Json {
    let mut object = Map::new();
    object.insert("@id".into(), Json::from("http://example.org#n"));
    for term in MODELED_TERMS {
        let value = match term {
            "isFinal" | "isArray" | "isConditionalComponent" | "isReplaceable" => Json::Bool(true),
            "numberDimensions" => Json::from(1),
            "hasInput" | "hasOutput" | "hasParameter" | "hasConstant" | "containsBlock"
            | "hasInstance" | "isConnectedTo" | "isOfDataType" | "displayUnit" => {
                serde_json::json!({ "@id": "http://example.org#x" })
            }
            _ => Json::from("x"),
        };
        object.insert(format!("S231:{term}"), value);
    }
    Json::Object(object)
}

#[test]
fn modeled_terms_are_exactly_the_typed_node_fields() {
    let json = every_compact_term();
    let node: Node = serde_json::from_value(json.clone()).expect("every term deserializes");
    assert!(
        node.other.is_empty(),
        "a listed term fell into pass-through: {:?}",
        node.other.keys().collect::<Vec<_>>()
    );
    // The reverse direction: every key the DTO can emit besides `@id`/`@type` is listed.
    let emitted = serde_json::to_value(&node).expect("serialize");
    let emitted: Vec<&str> = emitted
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .filter(|key| !key.starts_with('@'))
        .collect();
    assert_eq!(emitted.len(), MODELED_TERMS.len());
    for key in emitted {
        let term = key.strip_prefix("S231:").expect("compact S231 key");
        assert!(MODELED_TERMS.contains(&term), "unlisted modeled key {key}");
    }
}

#[test]
fn modeled_term_matches_only_whole_terms_after_the_namespace() {
    let ns = S231_CONTEXT_IRI;
    let modeled_term = |iri: &str| modeled_term(Iri::whole(iri), ns);
    assert_eq!(modeled_term(&format!("{ns}min")), Some("min"));
    assert_eq!(modeled_term(&format!("{ns}minimum")), None);
    assert_eq!(modeled_term(&format!("{ns}Min")), None);
    assert_eq!(modeled_term(ns), None);
    assert_eq!(modeled_term("http://example.org#min"), None);
    assert_eq!(modeled_term(&format!("{ns}moSource")), None);
}

#[test]
fn the_second_s231_spellings_name_their_modeled_terms_and_nothing_near_them_does() {
    let ns = S231_CONTEXT_IRI;
    let modeled_term = |iri: &str| modeled_term(Iri::whole(iri), ns);
    assert_eq!(modeled_term(&format!("{ns}hasUnit")), Some("unit"));
    assert_eq!(
        modeled_term(&format!("{ns}hasDisplayUnit")),
        Some("displayUnit")
    );
    for near in [
        "hasunit",
        "HasUnit",
        "hasUnits",
        "hasUnit ",
        "hasDisplayunit",
        "hasQuantity",
        "hasQuantityKind",
    ] {
        assert_eq!(modeled_term(&format!("{ns}{near}")), None, "{near}");
    }
    // Every second spelling reads as a term the DTO models.
    for (_, modeled) in S231_SPELLINGS {
        assert!(MODELED_TERMS.contains(&modeled), "{modeled}");
    }
}

#[test]
fn has_unit_is_the_one_qudt_schema_term_read_in_both_schema_namespaces() {
    let qudt_term = |iri: &str| qudt_term(Iri::whole(iri));
    for ns in QUDT_SCHEMA_NAMESPACES {
        assert_eq!(qudt_term(&format!("{ns}hasUnit")), Some("unit"), "{ns}");
        for other in [
            "hasQuantityKind",
            "hasDisplayUnit",
            "unit",
            "hasunit",
            "hasUnit ",
            "hasUnits",
            "",
        ] {
            assert_eq!(qudt_term(&format!("{ns}{other}")), None, "{ns}{other}");
        }
    }
    for iri in [
        "qudt:hasUnit",
        "hasUnit",
        "https://qudt.org/schema/qudt#hasUnit",
        "http://qudt.org/schema/qudthasUnit",
        "http://qudt.org/vocab/unit#hasUnit",
        "http://example.org/qudt#hasUnit",
    ] {
        assert_eq!(qudt_term(iri), None, "{iri}");
    }
}

/// The S231 namespace's spelling of `term` as a full IRI.
fn by_iri(term: &str) -> String {
    format!("http://data.ashrae.org/S231#{term}")
}

/// One key the rewrite renames: the key as written, the modeled term it names, its JSON value.
type Spelled = (&'static str, &'static str, &'static str);

/// What a node writes beside its aliases: modeled fields of every shape (an edge written as
/// `[]`, references and a typed literal with keys of their own, a list value) and keys no field
/// models whose text is not what was written (members out of order, a repeated key, numbers
/// `serde_json` respells, keys that sort before and after every alias).
const BESIDE: &str = concat!(
    r#""@id":"urn:n","@type":["t","u"],"S231:quantity":"q","S231:hasOutput":[],"#,
    r#""S231:hasParameter":[{"@id":"p","k":{"z":1,"a":[2.0]}},{"@id":"q"}],"#,
    r#""S231:max":{"@value":"1","@type":"d","e":[1.0,{"b":1,"a":2}]},"S231:isArray":true,"#,
    r#""S231:nominal":[1,[2.50,"x"],1e3],"S231:isOfDataType":{"@id":"S231:Real"},"#,
    r#""zz":[1.0,1e5,-0.0,{"b":1,"a":{"":[]},"b":2}],"A":"x","#,
    r#""http://example.org#k":{"@id":"x"},"m":18446744073709551616"#,
);

/// A node that writes [`BESIDE`], `more`, and each of `spelled`, with the aliases the rewrite
/// is handed for them, in the order of the node's keys as [`Translator::aliases_of`] gives them.
fn node_with_aliases(more: &str, spelled: &[Spelled]) -> (Node, Vec<Alias>) {
    let mut written = format!("{{{BESIDE}{more}");
    for (key, _, value) in spelled {
        written.push_str(&format!(r#","{key}":{value}"#));
    }
    written.push('}');
    let node: Node = serde_json::from_str(&written).expect("the node reads");
    let aliases = node
        .other
        .keys()
        .filter_map(|held| {
            let (key, term, _) = spelled.iter().find(|(key, ..)| *key == held)?;
            Some(Alias {
                key: (*key).to_owned(),
                term,
            })
        })
        .collect();
    (node, aliases)
}

/// Move `key`'s value to the compact `S231:<term>` key.
fn rename(object: &mut Map<String, Json>, key: &str, term: &str) {
    if let Some(value) = object.remove(key) {
        object.insert(format!("S231:{term}"), value);
    }
}

/// The rewrite as it was before issue #875: the whole node written to a `serde_json::Value`,
/// each alias renamed, and the node read back from it.
fn reread_whole(node: &Node, aliases: &[Alias]) -> Result<Node, serde_json::Error> {
    let Ok(Json::Object(mut object)) = serde_json::to_value(node) else {
        panic!("a node writes as an object");
    };
    for alias in aliases {
        rename(&mut object, &alias.key, alias.term);
    }
    serde_json::from_value(Json::Object(object))
}

fn written(node: &Node) -> String {
    serde_json::to_string(node).expect("the node writes")
}

const LABEL: &str = "http://data.ashrae.org/S231#label";
const UNIT: &str = "http://data.ashrae.org/S231#unit";

#[test]
fn a_rewrite_reads_the_aliases_alone_and_gives_the_node_a_whole_reread_gave() {
    let every_term: Vec<(String, &str)> = MODELED_TERMS
        .iter()
        .filter(|term| !BESIDE.contains(&format!("S231:{term}\"")))
        .map(|term| (by_iri(term), *term))
        .collect();
    let every_term: Vec<Spelled> = every_term
        .iter()
        .map(|(key, term)| {
            let value = match *term {
                "isFinal" | "isConditionalComponent" | "isReplaceable" => "true",
                "numberDimensions" => "2",
                "hasInput" | "hasConstant" | "containsBlock" | "hasInstance" | "isConnectedTo" => {
                    r#"[{"@id":"a"},{"@id":"b","k":[{}]}]"#
                }
                "displayUnit" | "unit" => r#"{"@id":"u","extra":{"z":1,"a":2}}"#,
                "value" | "min" => "1.50",
                _ => r#""x""#,
            };
            (&*key.clone().leak(), *term, value)
        })
        .collect();
    let cases: [(&str, Vec<Spelled>); 9] = [
        ("", vec![(LABEL, "label", r#""l""#)]),
        ("", every_term),
        // The second spellings: they sort before every lowercase key, and after `A`.
        (
            "",
            vec![("S231:hasUnit", "unit", r#"{"@id":"u","z":{"b":1,"a":2}}"#)],
        ),
        ("", vec![("qudt:hasUnit", "unit", r#""degC""#)]),
        (
            "",
            vec![(
                "S231:hasDisplayUnit",
                "displayUnit",
                r#"{"@value":"1","@type":"d","e":0}"#,
            )],
        ),
        // Values of every shape a field reads, an empty list and a list in a list among them.
        (
            "",
            vec![
                (LABEL, "label", r#"["a","b"]"#),
                ("urn:v", "value", "[1,[2.0,\"x\"],[]]"),
            ],
        ),
        (
            "",
            vec![
                ("urn:i", "hasInput", "[]"),
                ("urn:c", "hasConstant", r#"{"@id":"c"}"#),
            ],
        ),
        // A node that holds a `@context` of its own, which is refused later, not here.
        (
            r#","@context":{"p":"urn:p#","q":{"@id":"x"}}"#,
            vec![(UNIT, "unit", r#""K""#)],
        ),
        // Modeled fields far larger than the alias: none is written or read again.
        (
            r#","S231:value":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]"#,
            vec![(LABEL, "label", r#""l""#)],
        ),
    ];
    for (more, spelled) in cases {
        let (mut node, aliases) = node_with_aliases(more, &spelled);
        assert_eq!(aliases.len(), spelled.len(), "{spelled:?}");
        let kept = node.other.len() - aliases.len();
        let whole = reread_whole(&node, &aliases).expect("re-reads");
        let mut diags = DiagnosticList::new();
        rewrite(&mut node, &aliases, "urn:n", &mut |_| false, &mut diags);
        assert_eq!(diags.raised(), 0, "{spelled:?}");
        assert_eq!(written(&node), written(&whole), "{spelled:?}");
        assert_eq!(format!("{node:?}"), format!("{whole:?}"), "{spelled:?}");
        for alias in &aliases {
            assert!(!node.other.contains_key(&alias.key), "{} moved", alias.key);
        }
        assert_eq!(
            node.other.len(),
            kept,
            "the other keys stay: {:?}",
            node.other
        );
    }
}

#[test]
fn a_refused_rewrite_leaves_the_node_as_it_was_read() {
    // Each refused as the whole re-read refused it, once a cause, with the node untouched: a
    // value that does not fit its field (alone, and after one that fits); a term the node
    // already holds a modeled value for; a compact key the authored node held that the DTO
    // dropped; and two aliases of one term, which name the first of them.
    let fits = |keys: &str, error: &str| {
        format!(
            "node `urn:n` carries a modeled property written as `{keys}` whose value does not \
             fit the modeled field: {error}"
        )
    };
    let twice = |term: &str, first: &str, second: &str| {
        format!(
            "node `urn:n` writes `S231:{term}` twice, as `{first}` and as `{second}`; a property \
             must have exactly one spelling"
        )
    };
    let cases: [(Vec<Spelled>, Option<&str>, Vec<String>); 6] = [
        (
            vec![("urn:d", "numberDimensions", r#""x""#)],
            None,
            vec![fits("urn:d", "invalid type: string \"x\", expected i64")],
        ),
        (
            vec![(LABEL, "label", r#""l""#), ("urn:f", "isFinal", "[1]")],
            None,
            vec![fits(
                &format!("{LABEL}`, `urn:f"),
                "invalid type: sequence, expected a boolean",
            )],
        ),
        (
            vec![("urn:q", "quantity", r#""q2""#)],
            None,
            vec![twice("quantity", "S231:quantity", "urn:q")],
        ),
        (
            vec![(LABEL, "label", r#""l""#)],
            Some("S231:label"),
            vec![twice("label", "S231:label", LABEL)],
        ),
        (
            vec![("S231:hasUnit", "unit", r#""a""#), (UNIT, "unit", r#""b""#)],
            None,
            vec![twice("unit", "S231:hasUnit", UNIT)],
        ),
        (
            vec![
                ("S231:hasUnit", "unit", r#""a""#),
                (UNIT, "unit", r#""b""#),
                ("qudt:hasUnit", "unit", r#""c""#),
                ("urn:q", "quantity", r#""q2""#),
            ],
            None,
            vec![
                twice("unit", "S231:hasUnit", UNIT),
                twice("unit", "S231:hasUnit", "qudt:hasUnit"),
                twice("quantity", "S231:quantity", "urn:q"),
            ],
        ),
    ];
    for (spelled, explicit, messages) in cases {
        let (mut node, aliases) = node_with_aliases("", &spelled);
        let before = (written(&node), format!("{node:?}"));
        let whole = reread_whole(&node, &aliases);
        let mut diags = DiagnosticList::new();
        rewrite(
            &mut node,
            &aliases,
            "urn:n",
            &mut |key| explicit == Some(key),
            &mut diags,
        );
        let (listed, _) = diags.into_parts();
        let raised: Vec<&str> = listed.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(raised, messages, "{spelled:?}");
        for diagnostic in &listed {
            assert_eq!(diagnostic.code, DiagCode::MalformedDocument);
            assert_eq!(diagnostic.subject.as_deref(), Some("urn:n"));
        }
        if let Err(error) = whole {
            assert!(raised[0].ends_with(&error.to_string()), "{error}");
        }
        assert_eq!((written(&node), format!("{node:?}")), before, "{spelled:?}");
    }
}
