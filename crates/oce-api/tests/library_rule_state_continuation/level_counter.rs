//! Restarts of an `Integers.OnCounter` between two host levels.
//!
//! AHU-0004 counts the pulses of an `Integers.Change` and ties `reset` to false. A pulse is over
//! when its instant settles, so the previous trigger that the counter stores is false after every
//! frame of that rule, and so is the previous reset. Here both inputs are levels that a host holds
//! over many frames, such as a run status and a clear switch, and a restart falls inside each
//! level.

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

#[test]
fn a_counter_of_held_levels_continues_identically_after_every_tick() {
    let a = starts_of_a_held_status().assert_restarts();
    let counts: Vec<Value> = a.iter().map(|row| row.boundary[0].1.clone()).collect();
    let expected = [0, 1, 1, 1, 1, 2, 2, 2, 3, 3, 0, 0, 0, 0].map(Value::Integer);
    assert!(
        counts.iter().zip(&expected).all(|(l, r)| l.bit_eq(r)) && counts.len() == expected.len(),
        "a held level counts once: {counts:?}"
    );
}
