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
    let _ = engine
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
        .io()
        .iter()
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
                let point = e.io().iter().find(|p| p.path == id("u")).unwrap();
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
    for (duplicate, value) in [
        ("S231:quantity", iri.clone()),
        ("S231:quantity", Json::Null),
        ("http://qudt.org/schema/qudt/hasQuantityKind", iri.clone()),
    ] {
        let doc = with(
            kind_doc(INNER_INPUT, key, iri.clone()),
            INNER_INPUT,
            duplicate,
            value,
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
fn unicode_quantity_kind_case_variants_refuse_by_expanded_namespace() {
    let value = json!({"@id":"q:Pressure"});
    let local = "hasQuantity\u{212a}ind";
    let malformed = DiagCode::MalformedDocument;
    let namespace = DiagCode::VocabularyNamespaceMismatch;
    let check = |doc: &Json, code| {
        assert_eq!(refusal(doc), [(code, Some(INNER_INPUT.into()))], "{doc}");
    };
    let compact = format!("qudt:{local}");
    let mut unbound = kind_doc(INNER_INPUT, &compact, value.clone());
    check(&unbound, malformed);
    unbound["@context"].as_object_mut().unwrap().remove("qudt");
    check(&unbound, malformed);
    for (prefix, expected) in [
        ("http://qudt.org/schema/qudt#", malformed),
        ("http://qudt.org/schema/qudt/", malformed),
        ("http://qudt.org/schema/QUDT#", malformed),
        ("https://qudt.org/schema/QUDT#", namespace),
        ("HTTP://qudt.org/schema/qudt#", namespace),
        ("http://QUDT.org/schema/qudt#", namespace),
        ("http://qudt.org:80/schema/qudt#", namespace),
        ("http://qudt.org/schema/qudt", namespace),
        // As for hasUnit, the first # already starts a schema local name.
        // Its non-ASCII spelling is refused before the separator check.
        ("http://qudt.org/schema/qudt##", malformed),
        ("http://qudt.org/vocab/unit#", namespace),
        ("http://qudt.org/vocab/quantitykind/", namespace),
    ] {
        let expanded = format!("{prefix}{local}");
        check(&kind_doc(INNER_INPUT, &expanded, value.clone()), expected);
        let mut alias = kind_doc(INNER_INPUT, "kind", value.clone());
        alias["@context"]["kind"] = json!(expanded);
        check(&alias, expected);
        let mut bound = kind_doc(INNER_INPUT, &compact, value.clone());
        bound["@context"]["qudt"] = json!(prefix);
        check(&bound, expected);
    }
    let mut unrelated = kind_doc(INNER_INPUT, &compact, json!(42));
    unrelated["@context"]["qudt"] = json!("https://example.org/other#");
    let plain = load(&document());
    let actual = load(&unrelated);
    assert_eq!(actual.content_id().unwrap(), plain.content_id().unwrap());
    assert_eq!(actual.topology(), plain.topology());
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
    let marked = with(
        with(
            d.clone(),
            POST_INPUT,
            "kind",
            json!({"@id":"http://qudt.org/vocab/quantitykind/Pressure"}),
        ),
        POST_INPUT,
        "http://qudt.org/schema/qudt/isDeltaQuantity",
        json!(true),
    );
    let internal = load(&marked);
    assert_eq!(
        internal.content_id().unwrap(),
        load(&document()).content_id().unwrap()
    );
    assert_ne!(
        internal.state_snapshot().unwrap().as_bytes(),
        engine.state_snapshot().unwrap().as_bytes()
    );
    for p in internal.io().iter() {
        let expected =
            matches!(p.path.as_str(), INNER_OUTPUT | POST_INPUT).then_some("PressureDifference");
        assert_eq!(p.quantity.as_deref(), expected, "{}", p.path);
    }
    let points = engine.io().to_vec();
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

fn spare_root(input: bool, ty: &str) -> Json {
    let mut d = document();
    let (role, kind, existing) = if input {
        ("S231:hasInput", "Input", "u")
    } else {
        ("S231:hasOutput", "Output", "y")
    };
    let graph = d["@graph"].as_array_mut().unwrap();
    graph[0][role] = json!([{"@id":id(existing)},{"@id":id("z")}]);
    graph.push(json!({"@id":id("z"),"@type":format!("S231:Real{kind}"),
        "S231:isOfDataType":{"@id":format!("S231:{ty}")}}));
    d
}

#[test]
fn unused_and_undriven_kinds_obey_derived_type_and_shape_without_adding_points() {
    let key = "http://qudt.org/schema/qudt#hasQuantityKind";
    let plain = load(&document());
    for input in [true, false] {
        for ty in ["Integer", "Boolean", "Real"] {
            let d = spare_root(input, ty);
            let fallback = with(d.clone(), &id("z"), "S231:hasQuantityKind", json!("Custom"));
            if ty == "Real" {
                let (model, _) =
                    oce_cxf::import_cxf(fallback.to_string().as_bytes(), &Default::default())
                        .unwrap();
                let z = model
                    .signals
                    .iter()
                    .flatten()
                    .find(|e| e.iri.as_ref() == id("z"))
                    .unwrap();
                assert_eq!(z.declarations.len(), 1);
                assert_eq!(z.declarations[0].token.as_ref(), r#""Custom""#);
                assert_eq!(load(&fallback).io().to_vec(), plain.io().to_vec());
            } else {
                assert_eq!(
                    refusal(&fallback),
                    [(DiagCode::MalformedDocument, Some(id("z")))]
                );
            }
            let valid = with(d.clone(), &id("z"), key, json!({"@id":"urn:kind:Pressure"}));
            if ty == "Real" {
                let e = load(&valid);
                assert_eq!(units(&e), units(&plain));
                assert_eq!(e.input_definitions().unwrap().len(), 1);
            } else {
                assert_eq!(
                    refusal(&valid),
                    [(DiagCode::MalformedDocument, Some(id("z")))]
                );
            }
            for bad in [
                json!({"@id":" "}),
                json!({"@id":"urn:bad\u{200b}"}),
                json!({"@id":3}),
            ] {
                assert_eq!(
                    refusal(&with(d.clone(), &id("z"), key, bad)),
                    [(DiagCode::MalformedDocument, Some(id("z")))]
                );
            }
        }
    }
}

#[test]
fn a_display_only_erased_signal_keeps_its_root_even_when_other_ports_declare_nothing() {
    let mut d = spare_root(true, "Real");
    let graph = d["@graph"].as_array_mut().unwrap();
    let sub = graph.iter_mut().find(|n| n["@id"] == id("sub")).unwrap();
    sub["S231:hasInput"] = json!([{"@id":NESTED_INPUT},{"@id":id("sub.a")}]);
    graph.push(json!({"@id":id("sub.a"),"@type":"S231:RealInput","S231:displayUnit":"degF"}));
    d = with(
        d,
        &id("z"),
        "S231:isConnectedTo",
        json!({"@id":id("sub.a")}),
    );
    d = with(d, &id("z"), "S231:displayUnit", json!("degC"));
    let erased = with(
        d.clone(),
        &id("sub.a"),
        "S231:hasQuantityKind",
        json!("Custom"),
    );
    assert_eq!(
        load(&erased).content_id().unwrap(),
        load(&document()).content_id().unwrap()
    );
    assert_eq!(
        refusal(&with(
            erased,
            &id("z"),
            "S231:hasQuantityKind",
            json!("Other")
        )),
        [(DiagCode::UnitQuantityMismatch, Some(id("z")))]
    );
    for doc in [d.clone(), with_unit(d, NESTED_INPUT, "K")] {
        let mut e = Engine::new();
        let (report, _) = e.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
        let displays: Vec<_> = report
            .warnings
            .iter()
            .filter(|d| d.code == DiagCode::DisplayUnitDivergence)
            .map(|d| d.subject.as_deref().unwrap())
            .collect();
        assert_eq!(displays, [id("z")]);
        assert_eq!(e.input_definitions().unwrap().len(), 1);
        assert_eq!(units(&e).len(), units(&load(&document())).len());
        assert!(id("sub.a") < id("z"));
        let crossed = with(
            with(doc.clone(), &id("z"), "S231:min", json!(5)),
            &id("z"),
            "S231:max",
            json!(4),
        );
        let err = e
            .load_cxf(&serde_json::to_vec(&crossed).unwrap())
            .unwrap_err();
        let finding = err
            .all_diagnostics()
            .find(|d| d.code == DiagCode::CrossedBounds)
            .unwrap();
        assert_eq!(finding.subject.as_deref(), Some(id("z").as_str()));
        assert!(finding.message.contains("boundary input"), "{finding:?}");
        let conflict = with_unit(with_unit(doc, &id("z"), "Pa"), &id("sub.a"), "K");
        assert_eq!(
            refusal(&conflict),
            [(DiagCode::UnitQuantityMismatch, Some(id("z")))]
        );
        let err = e
            .load_cxf(&serde_json::to_vec(&conflict).unwrap())
            .unwrap_err();
        let finding = err.all_diagnostics().find(|d| d.is_error()).unwrap();
        for source in [id("z"), id("sub.a")] {
            assert!(finding.message.contains(&source), "{finding:?}");
        }
    }
}

#[test]
fn authored_keys_and_tokens_survive_normalization_and_unification_once() {
    let mut d = kind_doc(
        NESTED_INPUT,
        "qudt:hasQuantityKind",
        json!({"@id":"q:Pressure"}),
    );
    d["@context"]["u"] = json!("http://qudt.org/schema/qudt/hasUnit");
    d["@context"]["units"] = json!("http://qudt.org/vocab/unit#");
    d = with(d, INNER_INPUT, "u", json!({"@id":"units:K"}));
    d = with(d, &id("u"), "S231:min", json!("1+2"));
    d = with(d, &id("u"), "S231:max", json!(29));
    let bytes = serde_json::to_string(&d)
        .unwrap()
        .replace(r#""S231:max":29"#, r#""S231:max":2.900e1"#)
        .replace(
            r#"{"@id":"q:Pressure"}"#,
            r#"{ "@id" : "q:Press\u0075re" }"#,
        );
    let (mut graph, _) = oce_cxf::import_cxf(bytes.as_bytes(), &Default::default()).unwrap();
    for _ in 0..2 {
        let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
        let mut evidence: Vec<_> = graph
            .signals
            .iter()
            .flatten()
            .flat_map(|e| {
                e.declarations
                    .iter()
                    .map(move |s| (e.iri.as_ref(), s.field, s.key.as_ref(), s.token.as_ref()))
            })
            .collect();
        evidence.sort();
        assert_eq!(
            evidence,
            [
                (INNER_INPUT, "unit", "u", r#"{"@id":"units:K"}"#),
                (
                    NESTED_INPUT,
                    "quantity",
                    "qudt:hasQuantityKind",
                    r#"{ "@id" : "q:Press\u0075re" }"#
                ),
                ("http://example.org#M.u", "max", "S231:max", "2.900e1"),
                ("http://example.org#M.u", "min", "S231:min", r#""1+2""#),
            ]
        );
        let attrs = graph.boundary_inputs[0].attrs.as_real().unwrap();
        assert_eq!(attrs.unit(), "K");
        assert_eq!(
            attrs.quantity.as_deref(),
            Some("http://qudt.org/vocab/quantitykind/Pressure")
        );
        assert_eq!(attrs.min.map(f64::to_bits), Some(3f64.to_bits()));
        assert_eq!(attrs.max.map(f64::to_bits), Some(29f64.to_bits()));
    }
}
