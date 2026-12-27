//! Port order, empty-vector refusal and the runtime clamp on imported Extractors.

use super::{B, I, Param, R, Value, check, document};

#[test]
fn extractors_lead_with_the_index_input() {
    for (class, kind) in [
        ("CDL.Routing.RealExtractor", R),
        ("CDL.Routing.IntegerExtractor", I),
        ("CDL.Routing.BooleanExtractor", B),
    ] {
        check(
            class,
            &[Param::Integer("nin", 3)],
            &[("index", I), ("u_1", kind), ("u_2", kind), ("u_3", kind)],
            &[("y", kind)],
        );
    }
}

#[test]
fn loaded_extractors_refuse_empty_vectors_and_identify_both_clamps() {
    for (class, kind, first, last) in [
        (
            "CDL.Routing.RealExtractor",
            R,
            Value::Real(1.0),
            Value::Real(2.0),
        ),
        (
            "CDL.Routing.IntegerExtractor",
            I,
            Value::Integer(1),
            Value::Integer(2),
        ),
        (
            "CDL.Routing.BooleanExtractor",
            B,
            Value::Boolean(true),
            Value::Boolean(false),
        ),
    ] {
        let mut engine = oce_api::Engine::new();
        let empty = document(
            class,
            &[Param::Integer("nin", 0)],
            &[("index", I)],
            &[("y", kind)],
        );
        let error = engine.load_cxf(empty.as_bytes()).unwrap_err();
        let oce_api::OcError::Validate {
            source: refusal, ..
        } = error
        else {
            panic!("{class}: expected a validation refusal, got {error:?}");
        };
        let [diagnostic] = refusal.diagnostics.as_slice() else {
            panic!("{class}: expected only the nin refusal, got {refusal:?}");
        };
        assert_eq!(diagnostic.code, oce_api::DiagCode::ParameterOutOfRange);
        assert!(diagnostic.message.contains("`nin`"));
        for (index, expected, warns) in [(0, &first, true), (1, &first, false), (3, &last, true)] {
            let text = document(
                class,
                &[Param::Integer("nin", 2)],
                &[("index", I), ("u_1", kind), ("u_2", kind)],
                &[("y", kind)],
            );
            let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap();
            for node in doc["@graph"].as_array_mut().unwrap() {
                match node["@id"].as_str().unwrap() {
                    "http://example.org#doc.drv_index.k" => node["S231:value"] = index.into(),
                    "http://example.org#doc.drv_u_2.k" => {
                        node["S231:value"] = match kind {
                            B => false.into(),
                            I => 2.into(),
                            _ => 2.0.into(),
                        }
                    }
                    _ => {}
                }
            }
            let _ = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
            let plan = engine.prepare_frame(0.0, &[]).unwrap();
            let frame = engine.execute_frame(plan).unwrap();
            assert!(
                engine
                    .get_output("http://example.org#doc.blk.y")
                    .unwrap()
                    .bit_eq(expected)
            );
            assert_eq!(frame.diagnostics().len(), usize::from(warns));
            for event in frame.diagnostics() {
                assert_eq!(event.block, class);
                assert_eq!(
                    event.code,
                    oce_api::RuntimeWarningCode::ExtractorIndexClamped
                );
                assert_eq!(
                    frame.instance_path(event.block_index),
                    Some("http://example.org#doc.blk")
                );
            }
        }
    }
}
