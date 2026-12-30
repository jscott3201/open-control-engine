//! Restarts of a `Logical.TrueDelay` that expired within its tolerance.
//!
//! In the Library's rules the elapsed time reaches `delayTime` exactly, or passes it. While the
//! output is held the elapsed time then says so too, and a lost held output is worked out again.
//! The dwell rule also lets a delay expire up to four steps of the clock early, and the elapsed time
//! stored at that frame is short of `delayTime`. From the next frame on only the held output knows
//! that the delay has expired.

use super::*;
use crate::event_documents::{Blk, Doc, iri};

/// The distance between two `f64` clock times just before [`EXPIRY`], 2^-22 s.
const CLOCK_STEP: f64 = 1.0 / 4_194_304.0;

/// The distance between two clock times halves from here on, and with it the tolerance: a delay
/// that is short by four steps has expired at this frame, and by the elapsed time alone would not
/// have at the next.
const EXPIRY: f64 = -1_073_741_824.0;

/// `u` rises 16 clock steps before [`EXPIRY`], on a delay of 20.
pub(super) fn expired_within_the_tolerance() -> Run {
    let document = Doc {
        blocks: vec![Blk {
            name: "delay",
            class: "Logical.TrueDelay",
            // 20 * CLOCK_STEP, exactly.
            params: vec![("delayTime", "Real", "0.00000476837158203125")],
            ins: vec![("u", "Boolean")],
            outs: vec![("y", "Boolean")],
        }],
        inputs: vec![("on", "Boolean", vec!["delay.u"])],
        outputs: vec![("held", "Boolean")],
        wires: vec![("delay.y", "held")],
    };
    let rule = Rule {
        id: "delay_expiry",
        cxf: Vec::leak(document.bytes()),
        vectors: "",
        frame_period: None,
    };
    let on = [(0.0, false), (CLOCK_STEP, true)].map(|(t, value)| (t, Value::Boolean(value)));
    let outputs = output_paths(&load(&rule));
    let scenario = Scenario {
        name: "a delay short by four clock steps".to_owned(),
        start: EXPIRY - 17.0 * CLOCK_STEP,
        step: CLOCK_STEP,
        ticks: 24,
        schedule: vec![(iri("on"), on.to_vec())],
        expect: Vec::new(),
        outputs,
    };
    Run::restarted_at_every_tick(rule, scenario)
}

#[test]
fn a_delay_that_expired_within_its_tolerance_stays_expired_after_a_restart_at_any_tick() {
    assert_eq!(EXPIRY - EXPIRY.next_down(), CLOCK_STEP);
    assert_eq!(EXPIRY.next_up() - EXPIRY, CLOCK_STEP / 2.0);
    let a = expired_within_the_tolerance().assert_restarts();
    // True from that frame to the end, and at no frame before it.
    for row in &a {
        let held = connector(row, "delay.y");
        let expired = Value::Boolean(row.time >= EXPIRY);
        assert!(held.bit_eq(&expired), "{} s: {held:?}", row.time);
    }
    assert!(a[a.len() - 1].time > EXPIRY);
}
