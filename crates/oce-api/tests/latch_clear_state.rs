//! `Latch` and `Toggle` store `clr`'s previous settled-rule value `w` beside `u`'s (issue #810,
//! the resolution of `DVG-000008`): `when clr` fires on `clr`'s rise, so a `clr` that a negated
//! sample holds true between instants does not clear what was set at an instant.
//!
//! The two shapes of the issue run through the facade here, per PR, against the values
//! OpenModelica 1.25.1 gives on the pinned Buildings classes (`oce-conformance`'s
//! `open_modelica_pulse_events.rs` compares the committed runs, nightly; the numbers below are
//! those runs' `latD`, `togD` of `LatchClearPilot` and `latS`, `togS` of `ClearRisePilot`).
//! The stored bit is then followed across capture and restore at every frame and through the
//! blob entry.

use oce_api::{Engine, EngineStateSnapshot, Value};
use oce_graph::blob::Executable;

use crate::settled_rule_documents::{M, document};
use crate::settled_rule_graphs::{Consumer, Graph, Level, Net, Op};

/// `u = SampleTrigger(2 s)`, `clr = Not(SampleTrigger(2 s))` into a `Latch` and a `Toggle`.
fn negated_sample_clear() -> Graph {
    Graph {
        nets: vec![Net::Sample(2.0, 0.0), Net::Logic(Op::Not, vec![0])],
        consumers: vec![Consumer::Latch(0, 1), Consumer::Toggle(0, 1)],
    }
}

/// `u = Not(SampleTrigger(2 s, shift 0.5))`, `clr = Xor(SampleTrigger(2 s, shift 0.5), a)` into
/// a `Latch` and a `Toggle`.
fn sample_beside_a_level() -> Graph {
    Graph {
        nets: vec![
            Net::Sample(2.0, 0.5),
            Net::Logic(Op::Not, vec![0]),
            Net::Level(Level::A),
            Net::Logic(Op::Xor, vec![0, 2]),
        ],
        consumers: vec![Consumer::Latch(1, 3), Consumer::Toggle(1, 3)],
    }
}

const A: [bool; 10] = [
    false, true, true, false, false, true, false, true, true, false,
];

fn loaded(graph: &Graph) -> (Engine, Vec<String>) {
    let (text, outputs) = document(graph);
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    engine.load_cxf(text.as_bytes()).expect("loads");
    (
        engine,
        outputs.iter().map(|name| format!("{M}.{name}")).collect(),
    )
}

/// One frame with host input `a`; the outputs in the document's order.
fn frame(engine: &mut Engine, outputs: &[String], t: f64, a: bool) -> Vec<bool> {
    let (pa, pb, pr) = (format!("{M}.a"), format!("{M}.b"), format!("{M}.r"));
    let prepared = engine
        .prepare_frame(
            t,
            &[
                (pa.as_str(), Value::Boolean(a)),
                (pb.as_str(), Value::Boolean(false)),
                (pr.as_str(), Value::Real(0.0)),
            ],
        )
        .expect("prepares");
    let done = engine.execute_frame(prepared).expect("executes");
    outputs
        .iter()
        .map(|path| {
            let value = done
                .outputs()
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, v)| v.clone())
                .expect("an output");
            matches!(value, Value::Boolean(true))
        })
        .collect()
}

/// Both columns over ten frames from `start`, 1 s apart.
fn columns(graph: &Graph, start: f64) -> (Vec<bool>, Vec<bool>) {
    let (mut engine, outputs) = loaded(graph);
    (0..10)
        .map(|k| {
            let row = frame(&mut engine, &outputs, start + k as f64, A[k]);
            (row[0], row[1])
        })
        .unzip()
}

#[test]
fn a_latch_set_at_an_instant_stays_set_under_a_negated_sample_on_clr_as_in_openmodelica() {
    // `LatchClearPilot`: OpenModelica's `latD` is 1 at every frame and `togD` 1 1 0 0 1 1 0 0
    // 1 1. The engine that stored no `clr` gave 1 0 1 0 ... for both.
    let (latch, toggle) = columns(&negated_sample_clear(), 0.0);
    assert_eq!(latch, [true; 10]);
    assert_eq!(
        toggle,
        [
            true, true, false, false, true, true, false, false, true, true
        ]
    );
}

#[test]
fn a_clr_already_true_before_a_frame_does_not_clear_when_a_level_holds_it_true() {
    // `ClearRisePilot`, frames at 1.5 + k s (the instants 2.5, 4.5, ... s are frames 1, 3,
    // ...): OpenModelica's `latS` and `togS` are 1 at every frame. The engine that stored no
    // `clr` gave 1 1 0 0 0 0 0 0 0 0. The same frames from t = 0 show the instants at the same
    // frames (0.5 s at frame 1) and give the same columns.
    for start in [1.5, 0.0] {
        let (latch, toggle) = columns(&sample_beside_a_level(), start);
        assert_eq!(latch, [true; 10], "start {start}");
        assert_eq!(toggle, [true; 10], "start {start}");
    }
}

#[test]
fn the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame() {
    for (graph, start) in [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ] {
        let (mut whole, outputs) = loaded(&graph);
        let expected: Vec<Vec<bool>> = (0..10)
            .map(|k| frame(&mut whole, &outputs, start + k as f64, A[k]))
            .collect();
        let mut set_under_clr = 0;
        for capture in 0..9 {
            let (mut first, _) = loaded(&graph);
            for (k, a) in A.iter().enumerate().take(capture + 1) {
                frame(&mut first, &outputs, start + k as f64, *a);
            }
            // The state the engine could not hold before: an output word 1 followed by an
            // event word with `clr`'s bit set (the latch set while `clr` was true).
            set_under_clr += usize::from(
                first
                    .state_words()
                    .windows(2)
                    .any(|pair| pair[0] == 1 && pair[1] & 2 == 2),
            );
            let snapshot = first.state_snapshot().expect("captures");
            let decoded =
                EngineStateSnapshot::from_bytes(snapshot.as_bytes()).expect("the bytes decode");
            let (mut second, _) = loaded(&graph);
            second.restore_state(&decoded).expect("restores");
            assert_eq!(second.state_words(), first.state_words(), "frame {capture}");
            for k in capture + 1..10 {
                let t = start + k as f64;
                assert_eq!(
                    frame(&mut second, &outputs, t, A[k]),
                    expected[k],
                    "captured after frame {capture}, frame {k}"
                );
                frame(&mut first, &outputs, t, A[k]);
                assert_eq!(second.state_words(), first.state_words(), "frame {k}");
            }
        }
        assert!(
            set_under_clr >= 4,
            "{set_under_clr} captures held a set latch under clr"
        );
    }
}

#[test]
fn the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame() {
    for (graph, start) in [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ] {
        let (mut engine, outputs) = loaded(&graph);
        let blob = engine.compile_blob().expect("compiles").bytes;
        let mut executable = Executable::from_blob(&blob).expect("decodes");
        let inputs = executable.inputs().to_vec();
        assert_eq!(engine.state_words(), executable.state_words(), "at load");
        for (k, a) in A.iter().enumerate() {
            let t = start + k as f64;
            let row = frame(&mut engine, &outputs, t, *a);
            let values: Vec<Value> = inputs
                .iter()
                .map(|input| {
                    if input.path.ends_with(".a") {
                        Value::Boolean(*a)
                    } else if input.path.ends_with(".r") {
                        Value::Real(0.0)
                    } else {
                        Value::Boolean(false)
                    }
                })
                .collect();
            executable
                .execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
                .expect("executes");
            let outs: Vec<Value> = executable.output_values().cloned().collect();
            let paths: Vec<&str> = executable.outputs().iter().map(|o| o.path).collect();
            for (path, want) in outputs.iter().zip(&row) {
                let at = paths.iter().position(|p| p == path).expect("an output");
                assert!(outs[at].bit_eq(&Value::Boolean(*want)), "frame {k} {path}");
            }
            assert_eq!(engine.state_words(), executable.state_words(), "frame {k}");
        }
    }
}
