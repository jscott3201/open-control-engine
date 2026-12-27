//! Force real allocation refusals during engine construction in an isolated test process.

use std::alloc::System;

use cap::Cap;
use oce_api::{CheckedLoadError, Engine, ExecutionMode, OcError, RunMode, Value};
#[path = "support/warning_document.rs"]
mod warning_document;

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

// One harness thread owns the process-wide cap across all scenarios.
#[cfg(not(oce_state_verification))]
#[test]
fn reservation_refusals_preserve_the_installed_executable_or_seed() {
    let bytes = moving_mean_document();
    candidate_reservation(bytes.as_bytes(), |_| {});
    fresh_engine_state_reservation(bytes.as_bytes(), |_| (), |_, _, _| {});
    warning_reservation_on_load();
    warning_reservation_on_resume();
}

#[cfg(oce_state_verification)]
#[test]
fn reservation_retries_preserve_state() {
    use oce_api::state_verification::Reservations;
    let mut checks = Reservations::default();
    let bytes = moving_mean_document();
    candidate_reservation(bytes.as_bytes(), |engine| checks.installed(engine));
    fresh_engine_state_reservation(
        bytes.as_bytes(),
        Reservations::initial,
        |image, engine, mode| checks.retry(image, engine, mode),
    );
    warning_reservation_on_load();
    warning_reservation_on_resume();
    checks.verify();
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
            ..
        }) => (),
        Err(err) => panic!("expected checked reservation refusal, got {err}"),
        Ok(_) => panic!("expected checked reservation refusal"),
    }
}

fn moving_mean_document() -> String {
    use parameter_documents::{Shape, document, value};
    document(
        &Shape {
            class: "CDL.Discrete.TriggeredMovingMean",
            inputs: &[("u", "Real"), ("trigger", "Boolean")],
            output: ("y", "Real"),
        },
        &[value("n", "131068")],
        &[],
    )
}

fn fresh_engine_state_reservation<S>(
    bytes: &[u8],
    capture: impl Fn(&Engine) -> S,
    mut compare: impl FnMut(S, &Engine, ExecutionMode),
) {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = Engine::with_execution_mode(mode);
        let _ = engine.load_cxf(bytes).unwrap();
        let initial = capture(&engine);
        let before = engine.state_snapshot().unwrap();
        let seed = engine.into_run_seed().map_err(|(_, err)| err).unwrap();
        // Allow block construction and error reporting, but not the 1 MiB state arena.
        let result = with_slack(256 * 1024, || seed.fresh_engine());
        assert!(matches!(
            result,
            Err(OcError::Build {
                source: oce_graph::BuildError::StateTooLarge {
                    requested: 131072,
                    ..
                },
                ..
            })
        ));
        let retry = seed.fresh_engine().unwrap();
        assert_eq!(
            retry.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        compare(initial, &retry, mode);
    }
}

fn candidate_reservation(bytes: &[u8], mut installed: impl FnMut(&Engine)) {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = Engine::with_execution_mode(mode);
        let _ = engine.load_cxf(ASSERTION.as_bytes()).unwrap();
        let before = engine.state_snapshot().unwrap();
        // 131,072 words = 1 MiB. There is ample space for CXF and the live image but
        // never two word arenas. Set the cap relative to the harness's current footprint.
        let result = with_slack(1536 * 1024, || engine.load_cxf(bytes));
        if mode == ExecutionMode::Checked {
            assert_reservation(result);
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        } else {
            let _ = result.unwrap();
            installed(&engine);
        }
    }
}

fn warning_reservation_on_load() {
    let bytes = warning_document::assertions_with_shared_message(MESSAGE_BYTES);
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = engine.load_cxf(ASSERTION.as_bytes()).unwrap();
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
    let _ = engine.load_cxf(&bytes).unwrap();
}

fn warning_reservation_on_resume() {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = engine.load_cxf(ASSERTION.as_bytes()).unwrap();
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
    let _ = engine.resume().unwrap();
    assert_eq!(engine.mode(), RunMode::Running);
    let plan = engine
        .prepare_frame(0.0, &[("urn:assert#u", Value::Boolean(false))])
        .unwrap();
    let done = engine.execute_frame(plan).unwrap();
    assert_eq!(done.diagnostics().len(), 1);
    assert_eq!(done.diagnostics()[0].message.len(), MESSAGE_BYTES);
}
