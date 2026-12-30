//! Restarts of an `Integers.OnCounter` between two host levels.
//!
//! AHU-0004 counts the pulses of an `Integers.Change` and ties `reset` to false. A pulse is over
//! when its instant settles, so the previous trigger that the counter stores is false after every
//! frame of that rule, and so is the previous reset. Here both inputs are levels that a host holds
//! over many frames, such as a run status and a clear switch, and a restart falls inside each
//! level.
//!
//! A held reset leaves the count at `y_start`, so nothing shows whether its previous value was
//! lost: a reset that seems to rise again sets the same count. [`starts_at_a_sample`] has a reset
//! that is high at rest and a count that is not `y_start`.

use super::*;
use crate::event_documents::{Blk, Doc, iri};

/// Starts counted from a run status, with a clear switch.
pub(super) fn starts_of_a_held_status() -> Run {
    let counter = Blk {
        name: "starts",
        class: "Integers.OnCounter",
        params: vec![],
        ins: vec![("trigger", "Boolean"), ("reset", "Boolean")],
        outs: vec![("y", "Integer")],
    };
    let document = Doc {
        blocks: vec![counter],
        inputs: vec![
            ("running", "Boolean", vec!["starts.trigger"]),
            ("clear", "Boolean", vec!["starts.reset"]),
        ],
        outputs: vec![("count", "Integer")],
        wires: vec![("starts.y", "count")],
    };
    let rule = Rule {
        id: "level_counter",
        cxf: Vec::leak(document.bytes()),
        vectors: "",
        frame_period: None,
    };
    let level = |name: &str, edges: &[f64]| {
        // False at 0 s, and the other value from each edge on.
        let values = [false, true].into_iter().cycle().map(Value::Boolean);
        let times = std::iter::once(0.0).chain(edges.iter().copied());
        (iri(name), times.zip(values).collect())
    };
    let outputs = output_paths(&load(&rule));
    let scenario = Scenario {
        name: "three starts, then a clear".to_owned(),
        start: 0.0,
        step: 60.0,
        ticks: 13,
        schedule: vec![
            level("running", &[60.0, 240.0, 300.0, 420.0, 480.0]),
            level("clear", &[600.0, 720.0]),
        ],
        expect: Vec::new(),
        outputs,
    };
    Run::restarted_at_every_tick(rule, scenario)
}

/// Starts counted at a sample instant only: `reset` is `Not(SampleTrigger)`, false at the instant and
/// true at every other frame. A start at an instant counts, and the reset, true again once the
/// instant has settled, is no event at the next frame, because the counter knows that it was true.
///
/// In Modelica the sample falls within its instant and the reset rises with it, which sets the count
/// back to 0. Once the engine iterates events (issue #1166) this run should count nothing, and the
/// counter's previous reset needs another.
pub(super) fn starts_at_a_sample() -> Run {
    let document = Doc {
        blocks: vec![
            Blk {
                name: "sample",
                class: "Logical.Sources.SampleTrigger",
                params: vec![("period", "Real", "120.0")],
                ins: vec![],
                outs: vec![("y", "Boolean")],
            },
            Blk {
                name: "between",
                class: "Logical.Not",
                params: vec![],
                ins: vec![("u", "Boolean")],
                outs: vec![("y", "Boolean")],
            },
            Blk {
                name: "starts",
                class: "Integers.OnCounter",
                params: vec![],
                ins: vec![("trigger", "Boolean"), ("reset", "Boolean")],
                outs: vec![("y", "Integer")],
            },
        ],
        inputs: vec![("running", "Boolean", vec!["starts.trigger"])],
        outputs: vec![("count", "Integer")],
        wires: vec![
            ("sample.y", "between.u"),
            ("between.y", "starts.reset"),
            ("starts.y", "count"),
        ],
    };
    let rule = Rule {
        id: "sampled_counter",
        cxf: Vec::leak(document.bytes()),
        vectors: "",
        frame_period: None,
    };
    let running = [(0.0, false), (120.0, true)].map(|(t, value)| (t, Value::Boolean(value)));
    let outputs = output_paths(&load(&rule));
    let scenario = Scenario {
        name: "one start, at a sample instant".to_owned(),
        start: 0.0,
        step: 60.0,
        ticks: 6,
        schedule: vec![(iri("running"), running.to_vec())],
        expect: Vec::new(),
        outputs,
    };
    Run::restarted_at_every_tick(rule, scenario)
}

fn assert_counts(a: &[Row], expected: &[i64]) {
    let counts: Vec<Value> = a.iter().map(|row| row.boundary[0].1.clone()).collect();
    let same = |(count, want): (&Value, &i64)| count.bit_eq(&Value::Integer(*want));
    assert!(
        counts.len() == expected.len() && counts.iter().zip(expected).all(same),
        "{counts:?}, expected {expected:?}"
    );
}

#[test]
fn a_counter_of_held_levels_continues_identically_after_every_tick() {
    let a = starts_of_a_held_status().assert_restarts();
    // A held level counts once.
    assert_counts(&a, &[0, 1, 1, 1, 1, 2, 2, 2, 3, 3, 0, 0, 0, 0]);
}

#[test]
fn a_count_beside_a_reset_that_is_high_at_rest_continues_identically_after_every_tick() {
    let a = starts_at_a_sample().assert_restarts();
    assert_counts(&a, &[0, 0, 1, 1, 1, 1, 1]);
}
