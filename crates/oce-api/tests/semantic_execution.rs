//! Hold computation constant across changes to ordered, maximally filled metadata.
use crate::dual_entry::{DualEntry, Outcome};
use allocation_counter::measure;
use oce_api::{
    DiagCode, Engine, Value,
    semantic::{Fault, PROPERTY, RecordBudget},
};
use oce_graph::blob::Executable;
use serde_json::json;

const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
fn engineered(device: &str, port: &str) -> Vec<u8> {
    let mut doc: serde_json::Value = serde_json::from_str(MODEL).unwrap();
    for n in doc["@graph"].as_array_mut().unwrap() {
        let io = oce_api::engineering::PROPERTY;
        if n["@id"] == "http://example.org#MinLoop" {
            n[io] = json!(json!({"generatePointlist":true,"controlledDevice":device}).to_string());
        } else if n["@id"] == "http://example.org#MinLoop.uSet" {
            n[io] = json!(port);
        }
    }
    serde_json::to_vec(&doc).unwrap()
}
fn annotated(records: &str) -> Vec<u8> {
    let mut doc: serde_json::Value = serde_json::from_str(MODEL).unwrap();
    for n in doc["@graph"].as_array_mut().unwrap() {
        if n["@id"] == "http://example.org#MinLoop.uSet"
            || n["@id"] == "http://example.org#MinLoop.yAlarm"
        {
            n[PROPERTY] = json!(records)
        }
    }
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn named_slots_and_decoded_entry_keep_the_same_bits_state_refusals_and_allocations() {
    let full=json!(vec![json!({"language":"V".repeat(128),"version":"1".repeat(128),"format":format!("a/{}","b".repeat(126)),"payload":"\0".repeat(4096)});16]).to_string();
    let changed = r#"[{"language":"OCE-Point","version":"1","format":"application/json","payload":"{\"unit\":\"urn:not-the-calculation-unit\",\"provisional\":false}"}]"#;
    let mut reference = None;
    for bytes in [
        MODEL.as_bytes().to_vec(),
        annotated(changed),
        annotated(&full),
        engineered("AHU", r#"{"hardwired":false}"#),
        engineered(
            &"é".repeat(128),
            r#"{"physical":"sensor","hardwired":true,"trend":{"interval":0.125,"enable":false}}"#,
        ),
    ] {
        let mut dual = DualEntry::load(&bytes);
        let blob = dual.named.compile_blob().unwrap();
        let mut entry = Executable::from_blob(&blob.bytes).unwrap();
        assert!(entry.decoded().model.interface.is_none());
        assert!(entry.inputs().iter().all(|p| p.semantic_point.is_empty()));
        assert!(entry.outputs().iter().all(|p| p.semantic_point.is_empty()));
        let mut trace = Vec::new();
        for (k, x) in [-0., 1., 0., -3., 2.5].into_iter().enumerate() {
            let values = [Value::Real(x)];
            let t = k as f64;
            let mut result = None;
            let alloc = measure(|| result = Some(dual.step(t, &values).unwrap()));
            let Some(Outcome::Accepted {
                outputs,
                sequence,
                warnings,
            }) = result
            else {
                panic!("frame refused")
            };
            assert_eq!(
                entry
                    .execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
                    .unwrap(),
                sequence
            );
            assert_eq!(outputs.len(), 1);
            assert!(entry.output(0).unwrap().bit_eq(&outputs[0]));
            let Value::Boolean(bit) = outputs[0] else {
                panic!("wrong output type")
            };
            let Outcome::Refused(reason) = dual.step(t + 0.5, &[]).unwrap() else {
                panic!("missing input accepted")
            };
            dual.compare_state().unwrap();
            trace.push((
                bit,
                warnings,
                reason,
                alloc.count_total,
                alloc.bytes_total,
                dual.named.state_snapshot().unwrap().into_bytes(),
            ));
        }
        let image = (dual.named.content_id().unwrap(), blob.bytes, trace);
        if let Some(ref baseline) = reference {
            assert_eq!(&image, baseline)
        } else {
            reference = Some(image)
        }
    }
}

#[test]
fn engineering_refusal_preserves_slots_but_equal_id_replacement_invalidates_them() {
    let mut e = Engine::new();
    let _ = e
        .load_cxf(&engineered("original", r#"{"hardwired":false}"#))
        .unwrap();
    let id = e.content_id().unwrap();
    let slots = e.frame_slots().unwrap();
    let values = [Value::Real(-0.)];
    e.execute_slots(&slots, 0., &values).unwrap();
    let before = e.state_snapshot().unwrap();
    let bad = engineered("rejected", r#"{"physical":"software","hardwired":true}"#);
    assert_eq!(
        e.load_cxf(&bad).unwrap_err().diagnostics()[0].code,
        DiagCode::IoConflict
    );
    assert_eq!(e.state_snapshot().unwrap().as_bytes(), before.as_bytes());
    let label = |e: &Engine| {
        e.semantic_interface()
            .unwrap()
            .io
            .as_ref()
            .unwrap()
            .controlled_device
            .clone()
            .unwrap()
    };
    assert_eq!(label(&e), "original");
    e.execute_slots(&slots, 1., &values).unwrap();
    let _ = e
        .load_cxf(&engineered("replacement", r#"{"physical":"sensor"}"#))
        .unwrap();
    assert_eq!(e.content_id().unwrap(), id);
    assert_eq!(label(&e), "replacement");
    assert!(e.execute_slots(&slots, 2., &values).is_err());
    let fresh = e.frame_slots().unwrap();
    e.execute_slots(&fresh, 2., &values).unwrap();
}

#[test]
fn failed_reload_keeps_the_previous_edition_and_live_state() {
    let mut e = Engine::new();
    let good = annotated(
        r#"[{"language":"Opaque","version":"1","format":"text/plain","payload":"kept"}]"#,
    );
    let _ = e.load_cxf(&good).unwrap();
    let slots = e.frame_slots().unwrap();
    e.execute_slots(&slots, 0., &[Value::Real(-0.)]).unwrap();
    let before = e.state_snapshot().unwrap();
    let bad = annotated(
        r#"[{"language":"OCE-Point","version":"1","format":"application/json","payload":"{}"}]"#,
    );
    let err = e.load_cxf(&bad).unwrap_err();
    assert_eq!(err.diagnostics()[0].code, DiagCode::SemanticProjection);
    assert_eq!(
        e.semantic_interface().unwrap().declarations[0].records[0].payload,
        "kept"
    );
    assert_eq!(e.state_snapshot().unwrap().as_bytes(), before.as_bytes());
    assert_eq!(
        e.execute_slots(&slots, 1., &[Value::Real(1.)])
            .unwrap()
            .sequence(),
        2
    );
}

#[test]
fn loaded_writer_refuses_overlong_output_without_allocating_it() {
    let (mut graph, _) = oce_cxf::import_cxf(
        &annotated(r#"[{"language":"V","version":"1","format":"a/b","payload":"ok"}]"#),
        &Default::default(),
    )
    .unwrap();
    for n in [9, 18] {
        std::sync::Arc::make_mut(graph.interface.as_mut().unwrap()).root =
            format!("urn:{}", "a".repeat(n << 20)).into();
        let info = measure(|| {
            let error = oce_cxf::export(&graph).unwrap_err();
            assert!(
                matches!(error,oce_cxf::CxfError::Validation { diagnostics: d, .. } if d[0].code==DiagCode::ResourceLimitExceeded)
            );
        });
        assert!(info.bytes_max < 64 * 1024, "{info:?}");
    }
}

#[test]
fn dto_size_refusal_does_not_materialize_the_extension() {
    let base = oce_cxf::parse_document(&annotated(
        r#"[{"language":"V","version":"1","format":"a/b","payload":"ok"}]"#,
    ))
    .unwrap();
    let refused = |doc: &oce_cxf::CxfDocument| {
        let info = measure(|| {
            let error = oce_cxf::write_document(doc).unwrap_err();
            assert!(
                matches!(error,oce_cxf::CxfError::Validation { diagnostics: d, .. } if d[0].code==DiagCode::ResourceLimitExceeded && d[0].message.contains("8 MiB"))
            );
        });
        assert!(info.bytes_total < 64 * 1024, "{info:?}");
    };
    for n in [9, 18] {
        for prefix in ["", "\n"] {
            let mut doc = base.clone();
            doc.other.insert(
                "unrelated",
                oce_cxf::JsonText::string(&format!("{prefix}{}", "x".repeat(n << 20))),
            );
            refused(&doc);
        }
    }
    // The escape forces scratch storage if a JSON reader visits the key or
    // value. Each extension fits by itself; the surrounding DTO does not.
    let tail = "x".repeat((8 << 20) - 128);
    let mut context = base.clone();
    context.context = oce_cxf::Context::List(vec![
        serde_json::from_str(&format!(r#"{{"\n{tail}":0}}"#)).unwrap(),
    ]);
    refused(&context);
    let mut nested = base;
    nested.graph[0].unit = Some(Box::new(oce_cxf::TermAttr::Other(
        serde_json::from_str(&format!(r#"[{{"key":"\n{tail}"}}]"#)).unwrap(),
    )));
    refused(&nested);
}

#[test]
fn dense_dto_extensions_cross_the_reader_budget_before_tree_allocation() {
    let mut doc = oce_cxf::parse_document(&annotated(
        r#"[{"language":"V","version":"1","format":"a/b","payload":"ok"}]"#,
    ))
    .unwrap();
    // Each array fits alone (one array, 16,384 objects and their scalars).
    // Together they exceed the document's 65,536 held values in under 256 KiB.
    let dense = format!("[{}]", vec![r#"{"":0}"#; 16_384].join(","));
    assert!(2 * dense.len() + MODEL.len() + 1024 < 8 << 20);
    for key in ["a", "b"] {
        doc.other.insert(key, serde_json::from_str(&dense).unwrap());
    }
    let info = measure(|| {
        let err = oce_cxf::write_document(&doc).unwrap_err();
        assert!(
            matches!(err,oce_cxf::CxfError::Validation { diagnostics: ref d, .. }
            if d[0].code==DiagCode::ResourceLimitExceeded && d[0].message.contains("values as plain JSON"))
        );
    });
    // One compact source buffer for reader admission, not a map per object.
    let source_bytes = u64::try_from(2 * dense.len()).unwrap();
    assert!(info.bytes_total < source_bytes + 64 * 1024, "{info:?}");
}

#[test]
fn hostile_string_and_record_counts_stop_before_allocating_the_tail() {
    let mut b = RecordBudget::default();
    let over = format!(r#"[{{"payload":"{}"}}]"#, "x".repeat(500_000));
    let info = measure(|| assert_eq!(b.decode(&over).unwrap_err().kind, Fault::Limit));
    assert!(info.bytes_max < 1024, "{info:?}");
    let row = r#"{"language":"V","version":"1","format":"a/b","payload":"x"}"#;
    let mut totals = Vec::new();
    for n in [17, 8000] {
        let text = format!("[{}]", vec![row; n].join(","));
        let info = measure(|| assert_eq!(b.decode(&text).unwrap_err().ordinal, 16));
        totals.push((info.count_total, info.bytes_total, info.bytes_max));
    }
    assert_eq!(totals[0], totals[1]);
    assert!(totals[0].2 < 16 * 1024);
}
