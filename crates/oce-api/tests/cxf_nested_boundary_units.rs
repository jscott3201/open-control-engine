//! Nested signal declarations reach effective connectors but never cross computations.

use oce_api::{DiagCode, Engine};
use serde_json::{Value as Json, json};

const NESTED_INPUT: &str = "http://example.org#M.sub.u";
const NESTED_OUTPUT: &str = "http://example.org#M.sub.y";
const INNER_INPUT: &str = "http://example.org#M.sub.gain.u";
const INNER_OUTPUT: &str = "http://example.org#M.sub.gain.y";
const POST_INPUT: &str = "http://example.org#M.post.u";

fn id(local: &str) -> String {
    format!("http://example.org#M.{local}")
}

/// The Rule 6 example of the composite-subset contract: a root input reaches a gain through
/// the nested composite `sub`, whose output drives a second gain and, through it, the root
/// output. No node carries a term.
fn document() -> Json {
    let reference = |local: &str| json!({ "@id": id(local) });
    let port = |local: &str, kind: &str, to: Option<&str>| {
        let mut node = json!({ "@id": id(local), "@type": format!("S231:Real{kind}") });
        if let Some(to) = to {
            node["S231:isConnectedTo"] = reference(to);
        }
        node
    };
    let gain = |local: &str| {
        json!({
            "@id": id(local),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
            "S231:hasParameter": reference(&format!("{local}.k")),
            "S231:hasInput": reference(&format!("{local}.u")),
            "S231:hasOutput": reference(&format!("{local}.y"))
        })
    };
    json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            {
                "@id": "http://example.org#M",
                "@type": "S231:Block",
                "S231:containsBlock": [reference("sub"), reference("post")],
                "S231:hasInput": reference("u"),
                "S231:hasOutput": reference("y")
            },
            port("u", "Input", Some("sub.u")),
            port("y", "Output", None),
            {
                "@id": id("sub"),
                "@type": "http://example.org#Vendor.Sub",
                "S231:containsBlock": reference("sub.gain"),
                "S231:hasInput": reference("sub.u"),
                "S231:hasOutput": reference("sub.y")
            },
            port("sub.u", "Input", Some("sub.gain.u")),
            port("sub.y", "Output", Some("post.u")),
            gain("sub.gain"),
            { "@id": id("sub.gain.k"), "S231:value": 2.0 },
            port("sub.gain.u", "Input", None),
            port("sub.gain.y", "Output", Some("sub.y")),
            gain("post"),
            { "@id": id("post.k"), "S231:value": 3.0 },
            port("post.u", "Input", None),
            port("post.y", "Output", Some("y"))
        ]
    })
}

/// `doc` with `S231:unit` set to `unit` on the node `node`.
fn with_unit(doc: Json, node: &str, unit: &str) -> Json {
    with(doc, node, "S231:unit", json!(unit))
}

/// `doc` with the key `key` set to `value` on the node `node`.
fn with(mut doc: Json, node: &str, key: &str, value: Json) -> Json {
    doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|entry| entry["@id"] == node)
        .unwrap_or_else(|| panic!("no node `{node}`"))[key] = value;
    doc
}

fn load(doc: &Json) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
        .unwrap_or_else(|error| panic!("expected a load: {error}"));
    engine
}

/// Every error of the refusal of `doc`, as `(code, subject)`.
fn refusal(doc: &Json) -> Vec<(DiagCode, Option<String>)> {
    let error = Engine::new()
        .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
        .expect_err("the engine refuses it");
    error
        .all_diagnostics()
        .filter(|diag| diag.is_error())
        .map(|diag| (diag.code, diag.subject.as_deref().map(str::to_owned)))
        .collect()
}

/// The unit of every point of `engine`, by path.
fn units(engine: &Engine) -> Vec<(String, Option<String>)> {
    engine
        .point_list(None)
        .expect("the point list")
        .into_iter()
        .map(|point| (point.path, point.unit))
        .collect()
}

#[test]
fn kelvin_on_the_nested_input_against_celsius_behind_it_is_refused_at_load() {
    let doc = with_unit(
        with_unit(document(), NESTED_INPUT, "K"),
        INNER_INPUT,
        "degC",
    );
    assert_eq!(
        refusal(&doc),
        [(DiagCode::UnitQuantityMismatch, Some(id("u")))]
    );
    let doc = with_unit(
        with_unit(document(), NESTED_OUTPUT, "K"),
        POST_INPUT,
        "degC",
    );
    assert_eq!(
        refusal(&doc),
        [(
            DiagCode::UnitQuantityMismatch,
            Some(INNER_OUTPUT.to_owned())
        )]
    );
}

#[test]
fn only_the_nested_input_reaches_a_root_but_both_signals_reach_their_points() {
    let plain = load(&document());
    let input = load(&with_unit(document(), NESTED_INPUT, "K"));
    let output = load(&with_unit(document(), NESTED_OUTPUT, "K"));
    assert_ne!(input.content_id().unwrap(), plain.content_id().unwrap());
    assert_eq!(output.content_id().unwrap(), plain.content_id().unwrap());
    for (engine, expected) in [
        (&input, vec![id("u")]),
        (
            &output,
            vec![INNER_OUTPUT.to_owned(), POST_INPUT.to_owned()],
        ),
    ] {
        let mut actual = units(engine)
            .into_iter()
            .filter_map(|(path, unit)| {
                unit.map(|u| {
                    assert_eq!(u, "K");
                    path
                })
            })
            .collect::<Vec<_>>();
        actual.sort();
        let mut expected = expected;
        expected.sort();
        assert_eq!(actual, expected);
    }
    let leaf = with_unit(document(), INNER_INPUT, "K");
    let agreeing = with_unit(leaf.clone(), NESTED_INPUT, "K");
    assert_eq!(
        load(&agreeing).content_id().unwrap(),
        load(&leaf).content_id().unwrap()
    );
    assert_eq!(units(&load(&agreeing)), units(&load(&leaf)));
}

#[test]
fn a_disagreement_no_nested_port_declares_in_is_refused_by_the_unit_gate() {
    // The reader compares only where a nested port declares the term. Across a nested output
    // that declares nothing, the two connectors meet in the loaded model, and the gate refuses
    // them about the driving output, as it always has.
    let doc = with_unit(with_unit(document(), INNER_OUTPUT, "K"), POST_INPUT, "degC");
    assert_eq!(
        refusal(&doc),
        [(
            DiagCode::UnitQuantityMismatch,
            Some(INNER_OUTPUT.to_owned())
        )]
    );
}

#[test]
fn a_bound_on_the_nested_input_against_another_behind_it_is_refused_at_load() {
    for (key, code) in [
        ("S231:min", DiagCode::BoundMismatch),
        ("S231:max", DiagCode::BoundMismatch),
    ] {
        let doc = with(document(), NESTED_INPUT, key, json!(0));
        let doc = with(doc, INNER_INPUT, key, json!(5));
        assert_eq!(refusal(&doc), [(code, Some(id("u")))], "{key}");
    }
    // A bound no connector could carry is refused on the nested port as on any other.
    for key in ["S231:min", "S231:max", "S231:nominal"] {
        assert_eq!(
            refusal(&with(document(), NESTED_OUTPUT, key, json!("notANumber"))),
            [(DiagCode::GroundingFailed, Some(NESTED_OUTPUT.to_owned()))],
            "{key}"
        );
    }
}

#[test]
fn only_nested_bounds_reaching_executable_inputs_enter_identity() {
    let plain = load(&document());
    for node in [NESTED_INPUT, NESTED_OUTPUT] {
        let mut doc = document();
        for (key, value) in [("S231:min", 0.5), ("S231:max", 9.5), ("S231:nominal", 3.0)] {
            doc = with(doc, node, key, json!(value));
        }
        assert_eq!(
            load(&doc).content_id().unwrap() != plain.content_id().unwrap(),
            node == NESTED_INPUT,
            "{node}"
        );
    }
    let mut leaf = document();
    for (key, value) in [("S231:min", 0.5), ("S231:max", 9.5), ("S231:nominal", 4.0)] {
        leaf = with(leaf, INNER_INPUT, key, json!(value));
    }
    let mut agreeing = leaf.clone();
    for (key, value) in [("S231:min", 0.5), ("S231:max", 9.5), ("S231:nominal", 3.0)] {
        agreeing = with(agreeing, NESTED_INPUT, key, json!(value));
    }
    assert_eq!(
        load(&agreeing).content_id().unwrap(),
        load(&leaf).content_id().unwrap()
    );
}

fn kind_doc(node: &str, key: &str, value: Json) -> Json {
    let mut d = with(document(), node, key, value);
    d["@context"]["qudt"] = json!("http://qudt.org/schema/qudt#");
    d["@context"]["q"] = json!("http://qudt.org/vocab/quantitykind/");
    d
}

#[test]
fn a_pressure_kind_is_the_supplied_iri_even_beside_pa() {
    for key in [
        "qudt:hasQuantityKind",
        "http://qudt.org/schema/qudt/hasQuantityKind",
        "http://qudt.org/schema/qudt#hasQuantityKind",
    ] {
        for node in [id("u"), NESTED_INPUT.to_string(), INNER_INPUT.to_string()] {
            let d = with_unit(
                kind_doc(&node, key, json!({"@id":"q:Pressure"})),
                NESTED_INPUT,
                "Pa",
            );
            let engine = load(&d);
            let exported = engine.export_cxf().unwrap().bytes;
            let reloaded = load(&serde_json::from_slice(&exported).unwrap());
            assert_eq!(reloaded.export_cxf().unwrap().bytes, exported);
            assert_eq!(engine.content_id().unwrap(), reloaded.content_id().unwrap());
            for e in [engine, reloaded] {
                let point = e
                    .point_list(None)
                    .unwrap()
                    .into_iter()
                    .find(|p| p.path == id("u"))
                    .unwrap();
                assert_eq!(
                    point.quantity.as_deref(),
                    Some("http://qudt.org/vocab/quantitykind/Pressure")
                );
                assert_eq!(point.unit.as_deref(), Some("Pa"));
            }
            let peer = if node == INNER_INPUT {
                NESTED_INPUT
            } else {
                INNER_INPUT
            };
            for other in [
                "Pressure",
                "PressureDifference",
                "http://qudt.org/vocab/quantitykind/PressureDifference",
            ] {
                assert_eq!(
                    refusal(&with(d.clone(), peer, "S231:quantity", json!(other))),
                    [(DiagCode::UnitQuantityMismatch, Some(id("u")))]
                );
            }
        }
    }
}

#[test]
fn only_a_single_expanded_kind_reference_is_admitted_on_a_connector() {
    let key = "qudt:hasQuantityKind";
    let iri = json!({"@id":"q:Pressure"});
    for value in [
        Json::Null,
        json!("q:Pressure"),
        json!([iri.clone()]),
        json!({"@value":"q:Pressure","@type":"xsd:string"}),
        json!({"@id":"q:Pressure","other":1}),
        json!({"@id":42}),
    ] {
        assert_eq!(
            refusal(&kind_doc(INNER_INPUT, key, value)),
            [(DiagCode::MalformedDocument, Some(INNER_INPUT.into()))]
        );
    }
    let mut unbound = kind_doc(INNER_INPUT, key, iri.clone());
    unbound["@context"].as_object_mut().unwrap().remove("qudt");
    assert_eq!(
        refusal(&unbound),
        [(DiagCode::MalformedDocument, Some(INNER_INPUT.into()))]
    );
    for bad in [
        "qudt:hasQuantitykind",
        "qudt: hasQuantityKind",
        "qudt:hasQuantityKind ",
        "qudt:hasQuantity\u{200b}Kind",
    ] {
        assert_eq!(
            refusal(&kind_doc(INNER_INPUT, bad, iri.clone())),
            [(DiagCode::MalformedDocument, Some(INNER_INPUT.into()))],
            "{bad}"
        );
    }
    for bad in [
        "https://qudt.org/schema/qudt#hasQuantityKind",
        "http://qudt.org/vocab/quantitykind/hasQuantityKind",
        "http://qudt.org/vocab/unit#hasQuantityKind",
    ] {
        assert_eq!(
            refusal(&kind_doc(INNER_INPUT, bad, iri.clone())),
            [(
                DiagCode::VocabularyNamespaceMismatch,
                Some(INNER_INPUT.into())
            )],
            "{bad}"
        );
    }
    for duplicate in [
        "S231:quantity",
        "http://qudt.org/schema/qudt/hasQuantityKind",
    ] {
        let doc = with(
            kind_doc(INNER_INPUT, key, iri.clone()),
            INNER_INPUT,
            duplicate,
            iri.clone(),
        );
        assert_eq!(
            refusal(&doc),
            [(DiagCode::MalformedDocument, Some(INNER_INPUT.into()))]
        );
    }
    assert_eq!(
        refusal(&kind_doc(INNER_INPUT, key, json!({"@id":"relative"}))),
        [(DiagCode::RelativeIri, Some(INNER_INPUT.into()))]
    );
    let plain = load(&document()).content_id().unwrap();
    for d in [
        kind_doc(&id("post.k"), key, json!(42)),
        kind_doc(
            INNER_INPUT,
            "https://example.org/hasQuantityKind",
            json!(42),
        ),
        kind_doc(&id("post"), key, json!(42)),
    ] {
        assert_eq!(load(&d).content_id().unwrap(), plain);
    }
}

#[test]
fn expanded_role_aliases_and_signature_members_decide_which_keys_count() {
    let mut d = document();
    d["@context"]["kind"] = json!("http://qudt.org/schema/qudt#hasQuantityKind");
    d["@context"]["members"] = json!("http://data.ashrae.org/S231#hasInstance");
    d["@context"]["m"] = json!("http://example.org#M.");
    for node in d["@graph"].as_array_mut().unwrap() {
        if node["@id"] == id("post") {
            for key in ["S231:hasInput", "S231:hasOutput", "S231:hasParameter"] {
                node.as_object_mut().unwrap().remove(key);
            }
            node["members"] = json!([{"@id":"m:post.u"},{"@id":"m:post.y"},{"@id":"m:post.k"}]);
        } else if node["@id"] == POST_INPUT {
            node.as_object_mut().unwrap().remove("@type");
            node["kind"] = json!({"@id":"urn:plant:TemperatureDifference"});
        } else if node["@id"] == id("post.k") {
            node["kind"] = json!(42);
        }
    }
    let engine = load(&d);
    let points = engine.point_list(None).unwrap();
    for path in [INNER_OUTPUT, POST_INPUT] {
        assert_eq!(
            points
                .iter()
                .find(|p| p.path == path)
                .unwrap()
                .quantity
                .as_deref(),
            Some("urn:plant:TemperatureDifference")
        );
    }
    let conflicting = with(
        d,
        POST_INPUT,
        "S231:quantity",
        json!("urn:plant:TemperatureDifference"),
    );
    assert_eq!(
        refusal(&conflicting),
        [(DiagCode::MalformedDocument, Some(POST_INPUT.into()))]
    );
}
