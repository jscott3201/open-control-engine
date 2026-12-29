//! Hand-derived direct-wire oracle. Pa belongs to b, not to the quantity carrier.
use oce_api::{DiagCode, Engine, Value};
use oce_blocks::NoopDiagnostics;
use oce_graph::blob::Executable;
use serde_json::{Value as Json, json};

const A: &str = "http://example.org#ex.pass.a";
const B: &str = "http://example.org#ex.pass.b";
const U: &str = "http://example.org#ex.pass.u";
const KIND: &str = "qudt:hasQuantityKind";
const MARK: &str = "qudt:isDeltaQuantity";
const FALLBACK: &str = "S231:hasQuantityKind";
const NATIVE: &str = "S231:quantity";
const PRESSURE: &str = "http://qudt.org/vocab/quantitykind/Pressure";
const DIFF: &str = "PressureDifference";

fn wire() -> Json {
    let mut d: Json =
        serde_json::from_str(include_str!("fixtures/content_id/pass_through.jsonld")).unwrap();
    d["@context"]["qudt"] = json!("http://qudt.org/schema/qudt/");
    d["@context"]["q"] = json!("http://qudt.org/vocab/quantitykind/");
    d["@graph"][8]["S231:unit"] = json!("Pa");
    d
}

fn marked() -> Json {
    let mut d = wire();
    d["@graph"][6][KIND] = json!({"@id":"q:Pressure"});
    d["@graph"][6][MARK] = json!(true);
    d
}

fn load(bytes: &[u8]) -> Engine {
    let mut engine = Engine::new();
    let (report, loaded) = engine.load_cxf(bytes).unwrap();
    assert!(report.warnings.is_empty());
    assert_eq!(loaded.io.to_vec(), engine.io().to_vec());
    engine
}

#[test]
fn native_equivalents_pin_ids_export_bytes_manifests_and_frame_bits() {
    let mut plain = wire();
    plain["@graph"][6][KIND] = json!({"@id":"q:Pressure"});
    let mut hash = plain.clone();
    hash["@context"]["q"] = json!("http://qudt.org/vocab/quantitykind#");
    let mut custom = wire();
    custom["@graph"][6][FALLBACK] = json!({"@value":"CustomQuantity","@type":"xsd:string"});
    let mut typed = marked();
    typed["@graph"][6][MARK] = json!({"@value":"1","@type":"xsd:boolean"});
    for (doc, label, hex) in [
        (
            wire(),
            None,
            "265b2f5246822d2fb66b3c7c214c5db22a7510ddf522713e9630f44576db407a",
        ),
        (
            plain,
            Some(PRESSURE),
            "a9782b16d3f1b4bbbb410b3b180b186bd8211ac9a3650c0bcccc4263b2cdb77e",
        ),
        (
            hash,
            Some("http://qudt.org/vocab/quantitykind#Pressure"),
            "4504908a541bf982d63ec0ddd21fb5268371531dcdc64e6cc36da304e5c1b7c5",
        ),
        (
            custom,
            Some("CustomQuantity"),
            "13c76108e1343b2b9e288ee005b558c5bfa19ce54632c3c98adcab6c2a517c07",
        ),
        (
            marked(),
            Some(DIFF),
            "7cf09a3c146a11ea44e268f0492b0695657d01faab8bf5364782ee661a52762c",
        ),
        (
            typed,
            Some(DIFF),
            "7cf09a3c146a11ea44e268f0492b0695657d01faab8bf5364782ee661a52762c",
        ),
    ] {
        let mut native = wire();
        if let Some(text) = label {
            native["@graph"][6][NATIVE] = json!(text);
        }
        let reference = load(native.to_string().as_bytes());
        let canonical = reference.export_cxf().unwrap().bytes;
        let mut bytes = serde_json::to_vec(&doc).unwrap();
        for _ in 0..3 {
            let mut engine = load(&bytes);
            let id = engine.content_id().unwrap();
            assert_eq!(id.to_string(), format!("oce:canon1:{hex}"));
            assert_eq!(engine.topology(), reference.topology());
            assert_eq!(engine.io().to_vec(), reference.io().to_vec());
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                reference.state_snapshot().unwrap().as_bytes()
            );
            assert!(engine.io().roles(A).unwrap().required);
            assert!(engine.io().roles(B).unwrap().receipt);
            for path in [A, B] {
                let p = engine.io().iter().find(|p| p.path == path).unwrap();
                assert_eq!(
                    (p.quantity.as_deref(), p.unit.as_deref()),
                    (label, Some("Pa"))
                );
                assert_eq!(
                    engine.io().roles(path).unwrap().domain.as_ref(),
                    Some(&p.domain)
                );
            }
            let exported = engine.export_cxf().unwrap();
            exported.complete().unwrap();
            bytes = exported.bytes;
            assert_eq!(bytes, canonical);
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(!text.contains("hasQuantityKind") && !text.contains("isDeltaQuantity"));
            assert_eq!(
                text.matches("\"S231:quantity\"").count(),
                if label.is_some() { 2 } else { 0 }
            );
            let out: Json = serde_json::from_slice(&bytes).unwrap();
            for path in [A, B] {
                let n = out["@graph"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|n| n["@id"] == path)
                    .unwrap();
                assert_eq!(n[NATIVE], json!(label));
            }
            let blob = engine.compile_blob().unwrap();
            assert_eq!(blob.content_id, id);
            assert_eq!(blob.bytes, reference.compile_blob().unwrap().bytes);
            let mut compiled = Executable::from_blob(&blob.bytes).unwrap();
            let values = [(A, Value::Real(-0.0)), (U, Value::Real(1.25))];
            let frame = engine.prepare_frame(0., &values).unwrap();
            let result = engine.execute_frame(frame).unwrap();
            let slots: Vec<_> = engine
                .input_definitions()
                .unwrap()
                .iter()
                .map(|i| values.iter().find(|v| v.0 == i.path).unwrap().1.clone())
                .collect();
            compiled
                .execute_frame(0., &slots, &NoopDiagnostics)
                .unwrap();
            for expected in [Value::Real(-0.0), Value::Real(2.5)] {
                assert!(compiled.output_values().any(|v| v.bit_eq(&expected)));
                assert!(result.outputs().iter().any(|(_, v)| v.bit_eq(&expected)));
            }
        }
    }
}

#[test]
fn component_conflicts_are_atomic_and_keep_the_previous_prepared_frame_live() {
    let mut engine = load(marked().to_string().as_bytes());
    let frame = engine
        .prepare_frame(0., &[(A, Value::Real(9.)), (U, Value::Real(1.))])
        .unwrap();
    let before = engine.state_snapshot().unwrap();
    let mut conflict = marked();
    for other in ["AbsolutePressure", PRESSURE, "Pressure"] {
        conflict["@graph"][8][FALLBACK] = json!(other);
        let mut expected = None;
        for _ in 0..20 {
            conflict["@graph"].as_array_mut().unwrap().reverse();
            let bytes = serde_json::to_vec(&conflict).unwrap();
            let (mut graph, _) = oce_cxf::import_cxf(&bytes, &Default::default()).unwrap();
            let original = format!("{graph:?}");
            oce_validate::unify_and_validate(&mut graph).unwrap_err();
            assert_eq!(format!("{graph:?}"), original);
            let err = engine.load_cxf(&bytes).unwrap_err();
            let errors: Vec<_> = err
                .all_diagnostics()
                .filter(|d| d.is_error())
                .cloned()
                .collect();
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].code, DiagCode::UnitQuantityMismatch);
            assert_eq!(errors[0].subject.as_deref(), Some(A));
            assert!(errors[0].message.contains(A) && errors[0].message.contains(B));
            assert_eq!(expected.get_or_insert(errors.clone()), &errors);
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        }
    }
    assert!(
        engine
            .execute_frame(frame)
            .unwrap()
            .outputs()
            .iter()
            .any(|(k, v)| k == B && v.bit_eq(&Value::Real(9.)))
    );
}

#[test]
fn reserved_quantity_cannot_be_hidden_by_elision_or_deferral() {
    let (mut graph, _) =
        oce_cxf::import_cxf(marked().to_string().as_bytes(), &Default::default()).unwrap();
    let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
    let i = graph
        .blocks
        .iter()
        .position(|b| b.instance_iri.is_none())
        .unwrap();
    // Only the reserved input is elided; the output is emitted directly.
    let slot = graph.blocks[i].inputs[0].0 as usize;
    let oce_model::Attrs::Real(attrs) = &mut graph.connectors[slot].attrs else {
        panic!()
    };
    attrs.quantity = Some("AbsolutePressure".into());
    assert!(oce_cxf::export(&graph).is_err());
    graph.blocks[i].params.values.push((
        "hidden".into(),
        Value::Enum {
            class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
            ordinal: 1,
        },
    ));
    assert!(oce_cxf::export_with_report(&graph).is_err());
}

#[test]
fn partial_flat_export_preserves_the_surviving_wire() {
    let mut doc = marked();
    add_abs(&mut doc, 0);
    let (mut graph, _) =
        oce_cxf::import_cxf(doc.to_string().as_bytes(), &Default::default()).unwrap();
    let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
    let gain = graph
        .blocks
        .iter_mut()
        .find(|b| b.instance_iri.as_deref() == Some("urn:f0"))
        .unwrap();
    gain.params.values.push((
        "mode".into(),
        Value::Enum {
            class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
            ordinal: 1,
        },
    ));
    graph.interface = None;
    let partial = oce_cxf::export_with_report(&graph).unwrap();
    assert_eq!(partial.warnings.len(), 1);
    assert_eq!(partial.warnings[0].code, DiagCode::ExportDeferred);
    assert_eq!(
        std::str::from_utf8(&partial.bytes)
            .unwrap()
            .matches(DIFF)
            .count(),
        2
    );
}

#[test]
fn pruned_ports_check_syntax_but_supply_no_labels() {
    let mut doc = marked();
    let g = doc["@graph"].as_array_mut().unwrap();
    g[0]["S231:hasParameter"] = json!({"@id":"urn:F.flag"});
    g[0]["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:F.off"}));
    g[6]["S231:isConnectedTo"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:F.off.u"}));
    g.extend([
        json!({"@id":"urn:F.flag","S231:value":false}),
        json!({"@id":"urn:F.off","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Abs",
            "S231:isConditionalComponent":true,"S231:conditionalExpression":"flag",
            "S231:hasInput":{"@id":"urn:F.off.u"}}),
        json!({"@id":"urn:F.off.u","@type":"S231:RealInput",FALLBACK:"AbsolutePressure"}),
    ]);
    let mut engine = Engine::new();
    let _ = engine.load_cxf(doc.to_string().as_bytes()).unwrap();
    assert_eq!(
        engine.content_id().unwrap(),
        load(marked().to_string().as_bytes()).content_id().unwrap()
    );
    // Disconnect the inactive branch before retyping it: otherwise the edge
    // itself is ill-typed, independently of the quantity declaration.
    doc["@graph"][6]["S231:isConnectedTo"]
        .as_array_mut()
        .unwrap()
        .pop();
    doc["@graph"][10]["@type"] = json!("http://example.org#Buildings.Controls.OBC.CDL.Logical.Not");
    doc["@graph"][11]["@type"] = json!("S231:BooleanInput");
    let before = engine.content_id().unwrap();
    let _ = engine.load_cxf(doc.to_string().as_bytes()).unwrap();
    assert_eq!(engine.content_id().unwrap(), before);
    for invalid in [json!(5), json!(" "), json!({"@value":"X","extra":0})] {
        doc["@graph"][11][FALLBACK] = invalid;
        let err = engine.load_cxf(doc.to_string().as_bytes()).unwrap_err();
        assert_eq!(err.diagnostics()[0].code, DiagCode::MalformedDocument);
        assert_eq!(err.diagnostics()[0].subject.as_deref(), Some("urn:F.off.u"));
    }
}

#[test]
fn only_the_facade_limits_input_bytes_and_raw_tokens_are_not_effective_labels() {
    let mut doc = marked();
    doc["@graph"][6][MARK] = json!({"@type":"xsd:boolean","@value":true});
    let compact = doc.to_string();
    for limit in [compact.len() + 31, 8 << 20] {
        let mut engine = Engine::new();
        engine.set_cxf_byte_limit(limit).unwrap();
        for size in [limit, limit + 1] {
            let text = compact.replace(
                "\"@value\":true",
                &format!("\"@value\":{}true", " ".repeat(size - compact.len())),
            );
            assert_eq!(text.len(), size);
            let (mut graph, _) = oce_cxf::import_cxf(text.as_bytes(), &Default::default()).unwrap();
            let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
            let result = engine.load_cxf(text.as_bytes());
            if size == limit {
                let _ = result.unwrap();
            } else {
                assert!(matches!(result, Err(oce_api::OcError::CxfTooLarge { .. })));
            }
        }
    }
}

fn admission(bytes: &[u8], over: bool, reason: &str) {
    let direct = oce_cxf::import_cxf(bytes, &Default::default());
    let facade = Engine::new().load_cxf(bytes);
    if over {
        let Err(oce_cxf::CxfError::Validation {
            diagnostics: errors,
            ..
        }) = direct
        else {
            panic!("expected {reason}")
        };
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagCode::ResourceLimitExceeded);
        assert!(errors[0].message.contains(reason), "{errors:?}");
        assert_eq!(facade.unwrap_err().diagnostics(), errors);
    } else {
        let _ = direct.unwrap();
        let _ = facade.unwrap();
    }
}

#[test]
fn both_readers_count_nodes_lists_and_unmodeled_claim_values_before_lowering() {
    // All arrays on these nine nodes are modeled reference lists.
    let mut d = marked();
    let base = d["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|n| n.as_object().unwrap().values())
        .filter_map(Json::as_array)
        .map(Vec::len)
        .sum::<usize>();
    let nodes = d["@graph"].as_array_mut().unwrap();
    nodes.extend((9..65536).map(|n| json!({"@id":format!("urn:n{n}")})));
    admission(d.to_string().as_bytes(), false, "65536");
    d["@graph"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:past"}));
    admission(d.to_string().as_bytes(), true, "65536");
    for extra in [0, 1] {
        for (field, count, limit) in [
            ("S231:value", (1 << 20) - base, "1048576"),
            // Three context bindings, kind object and @id, boolean, padding array.
            ("padding", (1 << 16) - 7, "65536"),
        ] {
            let mut doc = marked();
            doc["@graph"]
                .as_array_mut()
                .unwrap()
                .push(json!({"@id":"urn:pad",field:"pad"}));
            let bytes = doc.to_string().replace(
                "\"pad\"",
                &format!("[{}]", vec!["0"; count + extra].join(",")),
            );
            admission(bytes.as_bytes(), extra == 1, limit);
        }
    }
}

#[test]
fn only_added_identity_bytes_consume_the_shared_expansion_budget() {
    for extra in [0, 1] {
        let mut doc = wire();
        // Unbound compact S231 conventions, absolute identities: no other additions.
        doc["@context"] = json!({"p":format!("urn:{}","x".repeat(65536-2)),
            "q":format!("urn:{}","y".repeat(65536-2+extra))});
        doc["@graph"][6]["http://qudt.org/schema/qudt/hasQuantityKind"] = json!({"@id":"q:X"});
        doc["@graph"]
            .as_array_mut()
            .unwrap()
            .extend((0..127).map(|n| json!({"@id":format!("urn:x{n}"),"@type":"p:T"})));
        admission(doc.to_string().as_bytes(), extra == 1, "8388608");
    }
}

fn add_abs(doc: &mut Json, n: usize) {
    let g = doc["@graph"].as_array_mut().unwrap();
    g[0]["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":format!("urn:f{n}")}));
    g[4]["S231:isConnectedTo"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":format!("urn:f{n}.u")}));
    g.extend([
        json!({"@id":format!("urn:f{n}"),"@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Abs",
            "S231:hasInput":{"@id":format!("urn:f{n}.u")},"S231:hasOutput":{"@id":format!("urn:f{n}.y")}}),
        json!({"@id":format!("urn:f{n}.u"),"@type":"S231:RealInput"}),
        json!({"@id":format!("urn:f{n}.y"),"@type":"S231:RealOutput"}),
    ]);
}

#[test]
fn a_shared_prefix_and_padded_marker_leave_one_pair_of_source_tokens() {
    let mut doc = wire();
    doc["@graph"][4][KIND] = json!({"@id":"q:Pressure"});
    doc["@graph"][4][MARK] = json!({"@type":"xsd:boolean","@value":true});
    doc["@context"]["long"] = json!(format!("https://vendor.example/{}", "x".repeat(65536)));
    let flag = format!(
        r#"{{"@type":"xsd:boolean","@value":{}true}}"#,
        " ".repeat(65536)
    );
    for count in [0, 128] {
        for n in 0..count {
            add_abs(&mut doc, n);
            doc["@graph"][10 + 3 * n]["long:unrelated"] = json!(true);
            doc["@graph"][10 + 3 * n]["long:isDeltaQuantity."] = json!(true);
        }
        let bytes = doc
            .to_string()
            .replace(r#"{"@type":"xsd:boolean","@value":true}"#, &flag);
        let (mut graph, _) = oce_cxf::import_cxf(bytes.as_bytes(), &Default::default()).unwrap();
        let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
        let mut claims = Vec::new();
        for end in graph.signals.iter().flatten() {
            for d in &end.declarations {
                if matches!(d.field, "quantity" | "isDeltaQuantity") {
                    assert_eq!(end.iri.as_ref(), "http://example.org#ex.pass.gai.y");
                    claims.push((d.key.as_ref(), d.token.as_ref()));
                }
            }
        }
        claims.sort();
        assert_eq!(
            claims,
            [(KIND, r#"{"@id":"q:Pressure"}"#), (MARK, flag.as_str())]
        );
        let engine = load(bytes.as_bytes());
        let snapshot = engine.state_snapshot().unwrap();
        let export = engine.export_cxf().unwrap();
        for _ in 0..3 {
            let fresh = load(bytes.as_bytes());
            assert_eq!(fresh.content_id().unwrap(), engine.content_id().unwrap());
            assert_eq!(
                fresh.state_snapshot().unwrap().as_bytes(),
                snapshot.as_bytes()
            );
            let out = fresh.export_cxf().unwrap();
            assert_eq!(out.bytes, export.bytes);
            assert_eq!(out.warnings, export.warnings);
            let (mut again, _) =
                oce_cxf::import_cxf(bytes.as_bytes(), &Default::default()).unwrap();
            let _ = oce_validate::unify_and_validate(&mut again).unwrap();
            assert_eq!(
                format!("{:?}", again.signals),
                format!("{:?}", graph.signals)
            );
        }
        for n in 0..count {
            let path = format!("urn:f{n}.u");
            assert_eq!(
                engine
                    .io()
                    .iter()
                    .find(|p| p.path == path)
                    .unwrap()
                    .quantity
                    .as_deref(),
                Some(DIFF)
            );
        }
    }
}

#[test]
fn a_long_absolute_kind_is_charged_per_effective_connector_and_declared_output() {
    // Gain output + its boundary alias + 126 peers. Only the alias enters canonical bytes.
    let mut doc = wire();
    for n in 0..126 {
        add_abs(&mut doc, n);
    }
    doc["@graph"][8]
        .as_object_mut()
        .unwrap()
        .remove("S231:unit");
    doc["@graph"][4][KIND] = json!({"@id":format!("urn:{}","x".repeat(65536-4))});
    for extra in [false, true] {
        if extra {
            doc["@graph"][3]["S231:displayUnit"] = json!("K");
        }
        let bytes = doc.to_string();
        let (mut graph, _) = oce_cxf::import_cxf(bytes.as_bytes(), &Default::default()).unwrap();
        let _ = oce_validate::unify_attributes(&mut graph).unwrap();
        let evidence: Vec<_> = graph
            .signals
            .iter()
            .flatten()
            .flat_map(|e| &e.declarations)
            .filter(|d| d.field == "quantity")
            .collect();
        assert_eq!(evidence.len(), 1);
        assert_eq!(evidence[0].token.len(), 65536 + 10);
        let _ = oce_validate::validate(&graph).unwrap();
        let gate = oce_validate::check_label_budget(&graph);
        let facade = Engine::new().load_cxf(bytes.as_bytes());
        if extra {
            let errors = gate.unwrap_err().diagnostics;
            assert_eq!(errors[0].code, DiagCode::ResourceLimitExceeded);
            assert!(errors[0].message.contains("8388609"));
            assert_eq!(facade.unwrap_err().diagnostics(), errors);
        } else {
            gate.unwrap();
            let _ = facade.unwrap();
        }
    }
}
