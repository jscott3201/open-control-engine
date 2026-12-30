//! What a run state of the whole budget costs an engine and the calls a host makes, in requested
//! bytes (issue #1471), counted in state arenas. Checked execution, the default, keeps a second
//! arena, for the frame it computes, beside the live one; Reference execution keeps one.
//!
//! `docs/host-responsibilities.md` publishes each call of `assert_arenas` as a line of a table, and
//! `scripts/docs/test_node_cost_figures.py` holds the two to each other: write the arenas of both
//! modes as plain numbers, in the call.

#![allow(clippy::print_stdout)] // Each test prints what it measured.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, ExecutionMode, Value};

/// The bytes of a run state budget.
const ARENA: u64 = oce_graph::MAX_STATE_WORDS as u64 * 8;

/// A `TriggeredMovingMean` whose window fills the run state budget but for a few words.
const WINDOW: &str = r#"{"@context":{"S231":"http://data.ashrae.org/S231#"},"@graph":[
{"@id":"urn:M","@type":"S231:Block","S231:containsBlock":{"@id":"urn:w"},"S231:hasInput":[{"@id":"urn:M.u"},{"@id":"urn:M.t"}],"S231:hasOutput":{"@id":"urn:M.y"}},
{"@id":"urn:M.u","@type":"S231:RealInput","S231:isConnectedTo":{"@id":"urn:w.u"}},
{"@id":"urn:M.t","@type":"S231:BooleanInput","S231:isConnectedTo":{"@id":"urn:w.trigger"}},
{"@id":"urn:M.y","@type":"S231:RealOutput"},
{"@id":"urn:w","@type":"http://example.org#Buildings.Controls.OBC.CDL.Discrete.TriggeredMovingMean","S231:hasParameter":{"@id":"urn:w.n"},"S231:hasInput":[{"@id":"urn:w.u"},{"@id":"urn:w.trigger"}],"S231:hasOutput":{"@id":"urn:w.y"}},
{"@id":"urn:w.n","S231:value":4194300},
{"@id":"urn:w.u","@type":"S231:RealInput"},
{"@id":"urn:w.trigger","@type":"S231:BooleanInput"},
{"@id":"urn:w.y","@type":"S231:RealOutput","S231:isConnectedTo":{"@id":"urn:M.y"}}]}"#;

/// `peak` is as many arenas as `arenas` has for `mode`, in Checked and in Reference execution, and
/// at most 256 KiB more for all the rest.
fn assert_arenas(mode: ExecutionMode, call: &str, peak: u64, arenas: [u64; 2]) {
    let wanted = ARENA * arenas[usize::from(mode == ExecutionMode::Reference)];
    println!("measured: {mode:?}, {call}: {peak}");
    let about = wanted.saturating_sub(1_024)..=wanted + 256 * 1_024;
    assert!(
        about.contains(&peak),
        "{mode:?}, {call}: {peak}, not about {wanted}"
    );
}

/// What `call` costs above what is held already, and what it returns.
fn cost<R>(call: impl FnOnce() -> R) -> (AllocationInfo, R) {
    let mut returned = None;
    let info = measure(|| returned = Some(call()));
    (info, returned.expect("ran"))
}

/// Load [`WINDOW`] into `engine`, and drop the `LoadedModel`.
fn load(engine: &mut Engine) {
    let _ = engine.load_cxf(WINDOW.as_bytes()).expect("loads");
}

/// Execute the frame at `time`.
fn frame(engine: &mut Engine, time: f64) {
    let inputs = [
        ("urn:M.u", Value::Real(1.0)),
        ("urn:M.t", Value::Boolean(true)),
    ];
    let prepared = engine.prepare_frame(time, &inputs).expect("prepares");
    let _ = engine.execute_frame(prepared).expect("executes");
}

/// The calls that build a program.
fn assert_program_costs(mode: ExecutionMode) {
    let mut engine = Engine::with_execution_mode(mode);
    let (first, ()) = cost(|| load(&mut engine));
    assert_arenas(
        mode,
        "a load into an engine that holds no program",
        first.bytes_max,
        [2, 1],
    );
    // What stays is what the load peaked at, but for a few kilobytes.
    let held = u64::try_from(first.bytes_current).expect("held");
    assert!(first.bytes_max - held < 64 * 1_024, "held {held}");
    let (second, ()) = cost(|| load(&mut engine));
    assert_arenas(mode, "a load over a program", second.bytes_max, [2, 1]);
    let (blob, _) = cost(|| engine.compile_blob().expect("compiles"));
    assert_arenas(mode, "`compile_blob`", blob.bytes_max, [1, 1]);
    engine.halt().expect("halts");
    let (clean, _) = cost(|| engine.resume().expect("resumes"));
    assert_arenas(mode, "`resume` without an edit", clean.bytes_max, [0, 0]);
    engine.halt().expect("halts");
    engine
        .set_param("urn:w.n", Value::Integer(4_194_299))
        .expect("a window one shorter");
    let (edited, _) = cost(|| engine.resume().expect("resumes"));
    assert_arenas(mode, "`resume` with an edit", edited.bytes_max, [2, 1]);
    // A host short of memory drops the engine first: nothing of the program is left.
    let (dropped, ()) = cost(|| drop(engine));
    let left = held.saturating_add_signed(dropped.bytes_current);
    assert!(left < 64 * 1_024, "{left} left");
}

/// The calls that copy the state of a program, and a frame.
fn assert_state_costs(mode: ExecutionMode) {
    let mut engine = Engine::with_execution_mode(mode);
    load(&mut engine);
    let unstarted = engine.state_snapshot().expect("captures");
    let (restore, ()) = cost(|| engine.restore_state(&unstarted).expect("restores"));
    assert_arenas(
        mode,
        "`restore_state` of a state from before the first frame",
        restore.bytes_max,
        [2, 2],
    );
    drop(unstarted);
    let unstarted = engine.checkpoint().expect("captures");
    let (restore, ()) = cost(|| engine.restore_checkpoint(&unstarted).expect("restores"));
    assert_arenas(
        mode,
        "`restore_checkpoint` of a state from before the first frame",
        restore.bytes_max,
        [2, 2],
    );
    drop(unstarted);
    let (first, ()) = cost(|| frame(&mut engine, 1.0));
    assert_arenas(mode, "a frame", first.bytes_max, [0, 0]);
    let (capture, checkpoint) = cost(|| engine.checkpoint().expect("captures"));
    assert_arenas(mode, "`checkpoint`", capture.bytes_max, [1, 1]);
    let (restore, ()) = cost(|| engine.restore_checkpoint(&checkpoint).expect("restores"));
    assert_arenas(
        mode,
        "`restore_checkpoint` of a later state",
        restore.bytes_max,
        [1, 1],
    );
    drop(checkpoint);
    let (capture, snapshot) = cost(|| engine.state_snapshot().expect("captures"));
    assert_arenas(mode, "`state_snapshot`", capture.bytes_max, [2, 2]);
    // One of the two is the snapshot, which the host keeps.
    assert!(snapshot.as_bytes().len() as u64 <= ARENA + 1_024);
    load(&mut engine);
    let (restore, ()) = cost(|| engine.restore_state(&snapshot).expect("restores"));
    assert_arenas(
        mode,
        "`restore_state` of a later state",
        restore.bytes_max,
        [1, 1],
    );
}

#[test]
fn the_calls_that_build_a_program_cost_their_arenas_in_checked_execution() {
    assert_program_costs(ExecutionMode::Checked);
}

#[test]
fn the_calls_that_build_a_program_cost_their_arenas_in_reference_execution() {
    assert_program_costs(ExecutionMode::Reference);
}

#[test]
fn the_calls_that_copy_the_state_cost_their_arenas_in_checked_execution() {
    assert_state_costs(ExecutionMode::Checked);
}

#[test]
fn the_calls_that_copy_the_state_cost_their_arenas_in_reference_execution() {
    assert_state_costs(ExecutionMode::Reference);
}
