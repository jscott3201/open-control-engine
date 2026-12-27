//! Declared parameters at the reader's document budgets, through the facade (#776).

use allocation_counter::measure;
use oce_api::{DiagCode, DiagnosticStage, Engine, LoadedModel, OcError};
use oce_model::resolved_model::OcValue;
use serde_json::{Value, json};

use crate::cxf_minted_array_cost::{MODEL, rooted_gain};

/// Hold the projection live through hashing. Fixture construction and the
/// independent counts on the returned tables are outside the measured peak.
fn load(engine: &mut Engine, doc: &[u8], ceiling: u64) -> Result<LoadedModel, OcError> {
    let _ = Engine::new().load_cxf(MODEL.as_bytes()).expect("warm-up");
    let mut result = None;
    let info = measure(|| {
        result = Some(engine.load_cxf(doc).map(|(_, loaded)| {
            engine.content_id().expect("the loaded model has an id");
            loaded
        }));
    });
    assert!(info.bytes_max <= ceiling, "{info:?}");
    result.unwrap()
}

/// A written 196-square K under a 1,738-byte owner leaves 32 bytes for a
/// second gain's single element. Both gains are driven by the same root input.
fn gains(extra: usize) -> Vec<u8> {
    let root = format!("urn:{}", "r".repeat(1732));
    let mut doc: Value = serde_json::from_slice(&rooted_gain(&root, 196, 196)).unwrap();
    let short = format!("urn:{}", "s".repeat(20 + extra));
    let mut tail: Value = serde_json::from_slice(&rooted_gain(&short, 1, 1)).unwrap();
    let graph = doc["@graph"].as_array_mut().unwrap();
    graph[3]["S231:value"] = json!(vec![0.5; 196 * 196]);
    graph[0]["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(tail["@graph"][0]["S231:containsBlock"][0].take());
    graph[1]["S231:isConnectedTo"]
        .as_array_mut()
        .unwrap()
        .push(tail["@graph"][1]["S231:isConnectedTo"][0].take());
    graph.extend(tail["@graph"].as_array_mut().unwrap().drain(2..));
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn written_gain_paths_load_at_the_limit_and_refuse_one_byte_more() {
    // Measured peaks: 24,083,788 bytes at the limit, 6,351,223 one past.
    for extra in [0, 1] {
        let doc = gains(extra);
        let mut engine = Engine::new();
        let result = load(
            &mut engine,
            &doc,
            if extra == 0 { 28_000_000 } else { 8_000_000 },
        );
        if extra == 0 {
            let loaded = result.expect("the gains load");
            assert_eq!(
                loaded
                    .model
                    .blocks
                    .iter()
                    .map(|b| b.params.len())
                    .sum::<usize>(),
                196 * 196 + 1
            );
            let bytes: usize = engine.params().iter().map(|(path, _, _)| path.len()).sum();
            assert_eq!(bytes, 64 * 1024 * 1024);
        } else {
            let error = result.unwrap_err();
            let failure = Engine::new().load_cxf_with_receipt(&doc).unwrap_err();
            assert_eq!(failure.stage(), DiagnosticStage::Import);
            assert!(
                failure
                    .error()
                    .all_diagnostics()
                    .eq(error.all_diagnostics())
            );

            // Without K the second gain also falls back to its default 2x2
            // interface. Allow only that secondary finding on that gain.
            let owner = format!("urn:{}.g", "s".repeat(21));
            let (limits, secondary): (Vec<_>, Vec<_>) = error
                .all_diagnostics()
                .partition(|d| d.code == DiagCode::ResourceLimitExceeded);
            assert!(secondary.len() <= 1, "{secondary:?}");
            for d in secondary {
                assert_eq!(d.code, DiagCode::MalformedDocument);
                assert_eq!(d.subject.as_deref(), Some(owner.as_str()));
                assert_eq!(
                    d.message,
                    "block interface mismatch for `CDL.Reals.MatrixGain`: declared 1 input(s)/1 output(s), class requires 2/2"
                );
            }
            let [limit] = limits.as_slice() else {
                panic!("expected one path refusal: {limits:?}")
            };
            assert_eq!(limit.subject, Some(format!("{owner}.K").into()));
            assert_eq!(
                limit.message,
                "array parameter's 1 element path(s) (instance IRI, `.`, element name) need 33 byte(s) but the element paths of the document's array parameters already use 67108832 of the 67108864-byte per-document budget"
            );
        }
    }
}

/// All but the last Assert share a 32 KiB message. Sharing keeps the input
/// small but both budgets count the value once per owner.
fn assertions(count: usize, extra: usize) -> Vec<u8> {
    let mut graph = Vec::new();
    let mut blocks = Vec::new();
    let mut ports = Vec::new();
    for i in 0..count {
        let id = format!("urn:a{i}");
        let port = format!("{id}.u");
        let message = if i + 1 == count {
            "urn:last.message"
        } else {
            "urn:shared.message"
        };
        blocks.push(json!({"@id":id}));
        ports.push(json!({"@id":port}));
        graph.push(json!({"@id":id, "@type":"http://example.org#Buildings.Controls.OBC.CDL.Utilities.Assert",
            "S231:hasInput":{"@id":port}, "S231:hasParameter":{"@id":message}}));
        graph.push(json!({"@id":port, "@type":"S231:BooleanInput", "S231:isOfDataType":{"@id":"S231:Boolean"}}));
    }
    graph.push(json!({"@id":"urn:root","@type":"S231:Block","S231:containsBlock":blocks,"S231:hasInput":{"@id":"urn:u"}}));
    graph.push(json!({"@id":"urn:u","@type":"S231:BooleanInput","S231:isOfDataType":{"@id":"S231:Boolean"},"S231:isConnectedTo":ports}));
    for (id, size) in [
        ("urn:shared.message", 32768),
        ("urn:last.message", 32768 + extra),
    ] {
        graph.push(json!({"@id":id,"@type":"S231:Parameter","S231:isOfDataType":{"@id":"S231:String"},"S231:value":format!("\"{}\"", "a".repeat(size))}));
    }
    serde_json::to_vec(&json!({"@context":{"S231":"http://data.ashrae.org/S231#"},"@graph":graph}))
        .unwrap()
}

#[test]
fn declared_messages_load_up_to_the_canonical_limit() {
    // 127 blocks and their wiring take 9,222 bytes besides the messages.
    // Measured peaks: 12,951,261 bytes at the limit, 918,022 one past.
    let mut engine = Engine::new();
    let loaded = load(&mut engine, &assertions(127, 23_546), 15_000_000).unwrap();
    let mut bytes = 0;
    assert_eq!(loaded.model.blocks.len(), 127);
    for block in &loaded.model.blocks {
        let [(name, OcValue::String(text))] = block.params.as_slice() else {
            panic!("one projected message per Assert")
        };
        assert_eq!(name, "message");
        bytes += text.len();
    }
    assert_eq!(bytes, 4_194_304 - 9_222);
    assert_eq!(engine.canonical_content_bytes().unwrap().len(), 4_194_304);
    canonical_refusal(&assertions(127, 23_547), 4_194_305);
}

fn canonical_refusal(doc: &[u8], size: usize) {
    let error = load(&mut Engine::new(), doc, 2_000_000).unwrap_err();
    let [diag] = error.diagnostics() else {
        panic!("one canonical refusal")
    };
    assert_eq!(diag.code, DiagCode::ResourceLimitExceeded);
    assert!(diag.message.starts_with(&format!("the model's canonical encoding, which its content id hashes, would take {size} bytes, more than the 4194304 bytes")));
}

#[test]
fn declared_messages_at_the_reader_limit_reach_the_canonical_check_but_one_more_does_not() {
    // 256 × 32 KiB = 8 MiB. The encoding writes each entry in full, so
    // even the message bytes alone cannot fit the facade's 4 MiB cap.
    // Measured peaks: 1,193,950 bytes at the limit, 1,226,727 one past.
    canonical_refusal(&assertions(256, 0), 8_407_376);
    let error = load(&mut Engine::new(), &assertions(256, 1), 2_000_000).unwrap_err();
    let [diag] = error.diagnostics() else {
        panic!("one reader refusal")
    };
    assert_eq!(diag.code, DiagCode::ResourceLimitExceeded);
    assert_eq!(diag.subject.as_deref(), Some("urn:last.message"));
    assert_eq!(
        diag.message,
        "string parameter value of 32769 byte(s) on `urn:a255` does not fit: the parameter tables of the document already hold 8355840 of the 8388608 bytes of string values a document may hold, each table entry counted"
    );
}
