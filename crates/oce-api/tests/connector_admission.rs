//! Independent, inclusive signal-domain vectors through both execution entries and RT-2.
use oce_api::{Engine, OcError, Value};
use oce_blocks::NoopDiagnostics;
use oce_graph::{blob::Executable, frame::FrameRefusal};
use serde_json::{Value as Json, json};

const OUTPUT: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/declared_output_attrs.jsonld");

#[test]
fn propagated_pass_through_fields_must_be_represented_bit_exactly() {
    let input = include_bytes!("../../oce-cxf/tests/fixtures/declared_input_attrs.jsonld");
    for source in [input.as_slice(), OUTPUT] {
        let mut engine = Engine::new();
        let _ = engine.load_cxf(source).unwrap();
        let exported = engine.export_cxf().unwrap().bytes;
        let mut reloaded = Engine::new();
        let _ = reloaded.load_cxf(&exported).unwrap();
        assert_eq!(engine.content_id().unwrap(), reloaded.content_id().unwrap());
        assert_eq!(exported, reloaded.export_cxf().unwrap().bytes);
        let (mut model, _) = oce_cxf::import_cxf(source, &Default::default()).unwrap();
        let _ = oce_validate::unify_and_validate(&mut model).unwrap();
        let i = model
            .blocks
            .iter()
            .find(|b| b.class_iri.as_ref() == "urn:oce:lowering#PassThrough.Real")
            .unwrap()
            .inputs[0]
            .0 as usize;
        let root = model
            .boundary_inputs
            .iter_mut()
            .find(|b| b.iri.ends_with(".uPass"))
            .unwrap();
        let oce_model::Attrs::Real(boundary) = &mut root.attrs else {
            panic!()
        };
        boundary.min = Some(-0.0);
        let oce_model::Attrs::Real(target) = &mut model.connectors[i].attrs else {
            panic!()
        };
        target.min = Some(0.0);
        assert!(
            oce_cxf::export(&model).is_err(),
            "opposite signed zero must not disappear"
        );
    }
}

fn check(bytes: &[u8], low: Value, high: Value, rejected: &[Value]) {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(bytes).unwrap();
    let id = engine.content_id().unwrap();
    let export = engine.export_cxf().unwrap().bytes;
    for source in [bytes, export.as_slice()] {
        let mut host = Engine::new();
        let _ = host.load_cxf(source).unwrap();
        assert_eq!(host.content_id().unwrap(), id);
        assert_eq!(host.export_cxf().unwrap().bytes, export);
        let defs = host.input_definitions().unwrap();
        assert_eq!(defs.len(), 1);
        let input = &defs[0];
        assert!(input.min.as_ref().unwrap().bit_eq(&low));
        assert!(input.max.as_ref().unwrap().bit_eq(&high));
        let blob = host.compile_blob().unwrap();
        let mut compiled = Executable::from_blob(&blob.bytes).unwrap();
        for value in rejected {
            assert!(matches!(
                host.prepare_frame(0.0, &[(input.path.as_str(), value.clone())]),
                Err(OcError::InputDomain { path, .. }) if path == input.path
            ));
            assert!(matches!(
                compiled.execute_frame(0.0, std::slice::from_ref(value), &NoopDiagnostics),
                Err(FrameRefusal::InputDomain { slot: 0, .. })
            ));
        }
        for (time, value) in [(0.0, &low), (1.0, &high)] {
            let frame = host
                .prepare_frame(time, &[(input.path.as_str(), value.clone())])
                .unwrap();
            host.execute_frame(frame).unwrap();
            compiled
                .execute_frame(time, std::slice::from_ref(value), &NoopDiagnostics)
                .unwrap();
            assert!(compiled.output_values().any(|v| v.bit_eq(value)));
        }
    }
}

#[test]
fn a_direct_pressure_wire_shares_both_limits_including_adjacent_floats() {
    check(
        OUTPUT,
        Value::Real(-50.),
        Value::Real(50.),
        &[
            Value::Real((-50.0_f64).next_down()),
            Value::Real(50.0_f64.next_up()),
            Value::Real(51.),
        ],
    );
}

#[test]
fn only_missing_integer_ends_default_and_the_next_integer_is_outside() {
    for (min, max) in [
        (None, Some(2_147_483_648_i64)),
        (Some(-2_147_483_649_i64), None),
        (Some(-9_007_199_254_740_993), Some(9_007_199_254_740_993)),
    ] {
        let mut doc: Json = serde_json::from_slice(OUTPUT).unwrap();
        for node in doc["@graph"].as_array_mut().unwrap() {
            let iri = node["@id"].as_str().unwrap();
            let input = iri.ends_with(".uPass");
            if !input && !iri.ends_with(".yPass") {
                continue;
            }
            node["@type"] = if input {
                json!("S231:IntegerInput")
            } else {
                json!("S231:IntegerOutput")
            };
            node["S231:isOfDataType"] = json!({"@id":"S231:Integer"});
            for key in ["S231:min", "S231:max", "S231:unit", "S231:quantity"] {
                node.as_object_mut().unwrap().remove(key);
            }
            if input {
                if let Some(v) = min {
                    node["S231:min"] = json!(v);
                }
                if let Some(v) = max {
                    node["S231:max"] = json!(v);
                }
            }
        }
        let lo = min.unwrap_or(i64::from(i32::MIN));
        let hi = max.unwrap_or(i64::from(i32::MAX));
        check(
            &serde_json::to_vec(&doc).unwrap(),
            Value::Integer(lo),
            Value::Integer(hi),
            &[Value::Integer(lo - 1), Value::Integer(hi + 1)],
        );
    }
}

#[test]
fn integer_widening_survives_a_real_child_target_and_compiled_reload() {
    for (field, limit, outside, default) in [
        (
            "S231:max",
            2_147_483_648_i64,
            2_147_483_649_i64,
            i64::from(i32::MAX),
        ),
        (
            "S231:min",
            -2_147_483_649,
            -2_147_483_650,
            i64::from(i32::MIN),
        ),
    ] {
        let mut d = json!({"@context":{"S231":"http://data.ashrae.org/S231#"},"@graph":[
            {"@id":"urn:wide","@type":"S231:Block","S231:hasInput":{"@id":"urn:wide.u"},
             "S231:hasOutput":{"@id":"urn:wide.y"},"S231:containsBlock":{"@id":"urn:wide.add"}},
            {"@id":"urn:wide.u","@type":"S231:IntegerInput","S231:isConnectedTo":{"@id":"urn:wide.add.u"}},
            {"@id":"urn:wide.y","@type":"S231:IntegerOutput"},
            {"@id":"urn:wide.add","@type":"http://example.org#Buildings.Controls.OBC.CDL.Integers.AddParameter",
             "S231:hasInput":{"@id":"urn:wide.add.u"},"S231:hasOutput":{"@id":"urn:wide.add.y"},
             "S231:hasParameter":{"@id":"urn:wide.add.p"}},
            {"@id":"urn:wide.add.p","S231:value":0},
            {"@id":"urn:wide.add.u","@type":"S231:IntegerInput"},
            {"@id":"urn:wide.add.y","@type":"S231:IntegerOutput","S231:isConnectedTo":{"@id":"urn:wide.y"}}
        ]});
        d["@graph"][1][field] = json!(limit);
        check(
            &serde_json::to_vec(&d).unwrap(),
            Value::Integer(limit.min(i64::from(i32::MIN))),
            Value::Integer(limit.max(i64::from(i32::MAX))),
            &[Value::Integer(outside)],
        );
        d["@graph"][5][field] = json!(default);
        let mut engine = Engine::new();
        let err = engine
            .load_cxf(&serde_json::to_vec(&d).unwrap())
            .unwrap_err();
        assert!(
            err.all_diagnostics()
                .any(|d| d.code == oce_api::DiagCode::BoundMismatch
                    && d.subject.as_deref() == Some("urn:wide.u"))
        );
    }
}
