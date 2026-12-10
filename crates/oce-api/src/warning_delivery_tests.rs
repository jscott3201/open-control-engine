//! A warning can unwind during reference evaluation or after checked commit. In either
//! case a host must recover before it can trust another frame, observation or capture.

use super::assert_tainted;
use crate::{Engine, ExecutionMode, Value};

const ASSERTION: &[u8] = include_bytes!("../tests/fixtures/assertion_model.jsonld");
const INPUT: &str = "urn:assert#u";
const POINT: &str = "urn:assert#invert.y";

#[derive(Clone, Copy)]
enum Sink {
    Prepared,
    Slots,
}

fn interrupt(mode: ExecutionMode, sink: Sink, reload: bool) {
    let mut engine = Engine::with_execution_mode(mode);
    engine.load_cxf(ASSERTION).unwrap();
    let checkpoint = engine.checkpoint().unwrap();
    let slots = engine.frame_slots().unwrap();
    let input = [(INPUT, Value::Boolean(false))];
    let retained = engine.prepare_frame(1.0, &input).unwrap();
    let plan = engine.prepare_frame(1.0, &input).unwrap();
    engine.get_output(POINT).unwrap();
    crate::observations::INTERRUPT_DELIVERY.set(true);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match sink {
        Sink::Prepared => {
            engine.execute_frame(plan).unwrap();
        }
        Sink::Slots => {
            engine
                .execute_slots(&slots, 1.0, &[Value::Boolean(false)])
                .unwrap();
        }
    }))
    .unwrap_err();
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"interrupted facade warning delivery")
    );
    let committed = u64::from(mode == ExecutionMode::Checked);
    assert_eq!(engine.accepted_frame_sequence, committed);
    assert_tainted(engine.prepare_frame(1.0, &input));
    assert_tainted(engine.execute_frame(retained));
    assert_tainted(engine.execute_slots(&slots, 1.0, &[Value::Boolean(false)]));
    assert_tainted(engine.checkpoint());
    assert_tainted(engine.state_snapshot());
    assert_tainted(engine.get_output(POINT));
    assert_tainted(engine.watch(&[POINT]));

    if reload {
        engine.load_cxf(ASSERTION).unwrap();
    } else {
        engine.restore_checkpoint(&checkpoint).unwrap();
    }
    assert_eq!(engine.execution_mode(), mode);
    let slots = engine.frame_slots().unwrap();
    let frame = engine
        .execute_slots(&slots, 1.0, &[Value::Boolean(true)])
        .unwrap();
    // Neither recovery rewinds the engine's accepted-frame sequence.
    assert_eq!(frame.sequence(), committed + 1);
    assert!(frame.diagnostics().is_empty());
    let plan = engine.prepare_frame(2.0, &input).unwrap();
    let frame = engine.execute_frame(plan).unwrap();
    assert!(matches!(frame.diagnostics(), [warning] if warning.message == "freezestat tripped"));
    assert!(
        engine
            .get_output(POINT)
            .unwrap()
            .bit_eq(&Value::Boolean(true))
    );
    engine.watch(&[POINT]).unwrap();
    engine.checkpoint().unwrap();
    engine.state_snapshot().unwrap();
}

#[test]
fn prepared_warning_unwind_requires_trusted_recovery() {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        for reload in [false, true] {
            interrupt(mode, Sink::Prepared, reload);
        }
    }
}

#[test]
fn slot_warning_unwind_requires_trusted_recovery() {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        for reload in [false, true] {
            interrupt(mode, Sink::Slots, reload);
        }
    }
}
