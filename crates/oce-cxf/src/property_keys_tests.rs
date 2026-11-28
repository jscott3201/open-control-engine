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
