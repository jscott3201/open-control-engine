//! Additional durable fresh-target lifecycle transitions.

use crate::{Engine, EngineStateError, OcError};

const MINIMAL_LOOP: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

fn snapshot() -> crate::EngineStateSnapshot {
    let mut source = Engine::new();
    let _ = source.load_cxf(MINIMAL_LOOP).unwrap();
    source.state_snapshot().unwrap()
}

#[test]
fn successful_reload_opens_a_new_restore_window() {
    let snapshot = snapshot();
    let mut target = Engine::new();
    let _ = target.load_cxf(MINIMAL_LOOP).unwrap();
    super::common::advance(
        &mut target,
        0.0,
        &[("http://example.org#MinLoop.uSet", crate::Value::Real(0.0))],
    )
    .unwrap();
    let _ = target.load_cxf(MINIMAL_LOOP).unwrap();
    target.restore_state(&snapshot).unwrap();
}

#[test]
fn successful_durable_restore_consumes_the_restore_window() {
    let snapshot = snapshot();
    let mut target = Engine::new();
    let _ = target.load_cxf(MINIMAL_LOOP).unwrap();
    target.restore_state(&snapshot).unwrap();
    assert!(matches!(
        target.restore_state(&snapshot),
        Err(OcError::State {
            source: EngineStateError::DurableTargetAdvanced
        })
    ));
}
