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

/// A node that writes `aliased` by IRI beside keys no field models, in shapes whose text is not
/// what was written: members out of order, a repeated key, numbers `serde_json` respells.
fn node_with_aliases(aliased: &[(&str, &str)]) -> (Node, Vec<Alias>) {
    let mut written = String::from(
        r#"{"@id":"urn:n","S231:quantity":"q","zz":[1.0,1e5,-0.0,{"b":1,"a":{"":[]},"b":2}],"#,
    );
    written.push_str(r#""a":"é","http://example.org#k":{"@id":"x"},"m":18446744073709551616"#);
    for (term, value) in aliased {
        written.push_str(&format!(r#","{}":{value}"#, by_iri(term)));
    }
    written.push('}');
    let node: Node = serde_json::from_str(&written).expect("the node reads");
    let aliases = MODELED_TERMS
        .iter()
        .filter(|term| aliased.iter().any(|(written, _)| written == *term))
        .map(|term| Alias {
            key: by_iri(term),
            term,
        })
        .collect();
    (node, aliases)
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

#[test]
fn a_rewrite_parses_the_aliases_alone_and_gives_the_node_a_whole_reread_gave() {
    for aliased in [
        vec![("label", r#""l""#)],
        vec![
            ("label", r#""l""#),
            ("min", "1.50"),
            ("value", "[1,[2.0,\"x\"]]"),
        ],
        vec![
            ("unit", r#"{"@id":"u","extra":{"z":1,"a":2}}"#),
            ("isFinal", "true"),
        ],
        vec![("hasInput", r#"[{"@id":"a"},{"@id":"b","k":[{}]}]"#)],
    ] {
        let (mut node, aliases) = node_with_aliases(&aliased);
        let whole = reread_whole(&node, &aliases).expect("re-reads");
        let mut diags = DiagnosticList::new();
        rewrite(&mut node, &aliases, "urn:n", &mut |_| false, &mut diags);
        assert_eq!(diags.raised(), 0, "{aliased:?}");
        assert_eq!(written(&node), written(&whole), "{aliased:?}");
        assert_eq!(format!("{node:?}"), format!("{whole:?}"), "{aliased:?}");
        for alias in &aliases {
            assert!(!node.other.contains_key(&alias.key), "{} moved", alias.key);
        }
        assert_eq!(node.other.len(), 4, "the other keys stay: {:?}", node.other);
    }
}

/// A refused rewrite: the aliased keys and their values, a compact key the authored node held
/// that the DTO dropped, and what the refusal says.
type Refused = (
    &'static [(&'static str, &'static str)],
    Option<&'static str>,
    &'static str,
);

#[test]
fn a_refused_rewrite_leaves_the_node_as_it_was_read() {
    // A value that does not fit its field, and a property spelled twice (the compact key the
    // node already holds, and two aliases of one term): each refused as before, once a cause.
    let cases: [Refused; 3] = [
        (
            &[("numberDimensions", r#""x""#)],
            None,
            "does not fit the modeled field",
        ),
        (
            &[("quantity", r#""q2""#)],
            None,
            "writes `S231:quantity` twice",
        ),
        (
            &[("label", r#""l""#)],
            Some("S231:label"),
            "writes `S231:label` twice",
        ),
    ];
    for (aliased, explicit, message) in cases {
        let (mut node, aliases) = node_with_aliases(aliased);
        let before = written(&node);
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
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!(listed[0].code, DiagCode::MalformedDocument);
        assert!(listed[0].message.contains(message), "{}", listed[0].message);
        if let Err(error) = whole {
            assert!(listed[0].message.ends_with(&error.to_string()), "{error}");
        }
        assert_eq!(written(&node), before, "{aliased:?}");
        assert_eq!(node.other.len(), 4 + aliases.len());
    }
}
