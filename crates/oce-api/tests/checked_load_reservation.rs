//! Force a real allocation refusal during checked construction, in an isolated test process.

use std::alloc::System;

use cap::Cap;
use oce_api::{CheckedLoadError, Engine, ExecutionMode, OcError, RunMode, Value};
use serde_json::json;

#[allow(
    dead_code,
    reason = "only the one-block document builder is needed here"
)]
#[path = "support/parameter_documents.rs"]
mod parameter_documents;

#[global_allocator]
static HEAP: Cap<System> = Cap::new(System, usize::MAX);

const ASSERTION: &str = include_str!("fixtures/assertion_model.jsonld");
const MESSAGE_PATH: &str = "urn:assert#check.message";
const MESSAGE_BYTES: usize = 1_000_000;

// One harness thread owns the process-wide cap across all three scenarios.
#[test]
fn checked_reservation_refusals_preserve_the_installed_executable() {
    candidate_reservation();
    warning_reservation_on_load();
    warning_reservation_on_resume();
}

fn with_slack<T>(bytes: usize, operation: impl FnOnce() -> T) -> T {
    HEAP.set_limit(HEAP.allocated() + bytes).unwrap();
    let result = operation();
    HEAP.set_limit(usize::MAX).unwrap();
    result
}

fn assert_reservation<T>(result: Result<T, OcError>) {
    match result {
        Err(OcError::CheckedLoad {
            reason: CheckedLoadError::Reservation { .. },
            subject: None,
        }) => (),
        Err(err) => panic!("expected checked reservation refusal, got {err}"),
        Ok(_) => panic!("expected checked reservation refusal"),
    }
}

fn candidate_reservation() {
    use parameter_documents::{Shape, document, value};
    let bytes = document(
        &Shape {
            class: "CDL.Discrete.TriggeredMovingMean",
            inputs: &[("u", "Real"), ("trigger", "Boolean")],
            output: ("y", "Real"),
        },
        &[value("n", "131068")],
        &[],
    );
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = Engine::with_execution_mode(mode);
        engine.load_cxf(ASSERTION.as_bytes()).unwrap();
        let before = engine.state_snapshot().unwrap();
        // 131,072 words = 1 MiB. There is ample space for CXF and the live image but
        // never two word arenas. Set the cap relative to the harness's current footprint.
        let result = with_slack(1536 * 1024, || engine.load_cxf(bytes.as_bytes()));
        if mode == ExecutionMode::Checked {
            assert_reservation(result);
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        } else {
            result.unwrap();
            assert_eq!(engine.state_words().len(), 131072);
        }
    }
}

// Four Assert instances share one grounded string but each must be able to warn in the
// same frame. That separates the reader's transient storage from the 4 MB reservation.
fn assertions_with_shared_message() -> Vec<u8> {
    let mut doc: serde_json::Value = serde_json::from_str(ASSERTION).unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    nodes[2]["S231:value"] = json!(format!("\"{}\"", "🌡".repeat(MESSAGE_BYTES / 4)));
    for name in ["second", "third", "fourth"] {
        let block = format!("urn:assert#{name}");
        let mut check = nodes[1].clone();
        check["@id"] = json!(block);
        check["S231:hasInput"] = json!({"@id": format!("{block}.u")});
        let mut port = nodes[3].clone();
        port["@id"] = json!(format!("{block}.u"));
        nodes[0]["S231:containsBlock"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id": block}));
        nodes[7]["S231:isConnectedTo"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id": format!("{block}.u")}));
        nodes.extend([check, port]);
    }
    serde_json::to_vec(&doc).unwrap()
}

fn warning_reservation_on_load() {
    let bytes = assertions_with_shared_message();
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    engine.load_cxf(ASSERTION.as_bytes()).unwrap();
    let before = engine.state_snapshot().unwrap();
    // One shared 1 MB string remains live at candidate construction. The candidate
    // only copies a few Boolean connectors; its warning text needs another 4 MB.
    assert_reservation(with_slack(4_700_000, || engine.load_cxf(&bytes)));
    assert_eq!(engine.mode(), RunMode::Running);
    assert_eq!(
        engine.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
    let slots = engine.frame_slots().unwrap();
    let frame = engine
        .execute_slots(&slots, 0.0, &[Value::Boolean(false)])
        .unwrap();
    assert_eq!(frame.diagnostics()[0].message, "freezestat tripped");
    engine.load_cxf(&bytes).unwrap();
}

fn warning_reservation_on_resume() {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    engine.load_cxf(ASSERTION.as_bytes()).unwrap();
    let export = engine.export_cxf().unwrap().bytes;
    assert!(
        std::str::from_utf8(&export)
            .unwrap()
            .contains("freezestat tripped")
    );
    engine.halt().unwrap();
    let long = Value::String("a".repeat(MESSAGE_BYTES).into());
    engine.set_param(MESSAGE_PATH, long.clone()).unwrap();
    // The parameter and rebuilt block share the existing string. Only the warning
    // text needs a new allocation of this size; all Boolean state fits comfortably.
    assert_reservation(with_slack(256 * 1024, || engine.resume()));
    assert_eq!(engine.mode(), RunMode::Halted);
    assert!(engine.get_param(MESSAGE_PATH).unwrap().bit_eq(&long)); // staged edit
    assert_eq!(engine.export_cxf().unwrap().bytes, export); // installed parameter
    engine.resume().unwrap();
    assert_eq!(engine.mode(), RunMode::Running);
    let plan = engine
        .prepare_frame(0.0, &[("urn:assert#u", Value::Boolean(false))])
        .unwrap();
    let done = engine.execute_frame(plan).unwrap();
    assert_eq!(done.diagnostics().len(), 1);
    assert_eq!(done.diagnostics()[0].message.len(), MESSAGE_BYTES);
}
