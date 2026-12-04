//! The dwell-expiry rule at the edges of the classes that take it (issue #883,
//! `docs/design/dwell-expiry-tolerance.md`, sections 2.4, 4.1 and 4.4): a NaN timer word in
//! `TrueHoldWithReset`, `TimerAccumulating`'s two sites agreeing, the negative-clock limit
//! pinned as documented, `Proof`'s inner timer, and the comparisons that stay exact.

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, Ctx, NoopDiagnostics, lookup};
use crate::dwell_tests::two_to;

fn params(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn make(class: &str, table: &ParamTable) -> (Box<dyn Block>, Vec<u64>) {
    let block = (lookup(class).expect("registered").make)(table);
    let mut region = vec![0; block.state_len()];
    block.init_state(&mut region, table);
    (block, region)
}

fn tick(block: &dyn Block, region: &mut [u64], t: f64, inputs: &[bool]) -> Vec<Value> {
    let diag = NoopDiagnostics;
    let cx = Ctx::new(t, &diag);
    let inputs: Vec<Value> = inputs.iter().map(|u| Value::Boolean(*u)).collect();
    let mut out = Vec::new();
    block.emit_from_state(&cx, &inputs, region, &mut |_, value| out.push(value));
    block.update_state(&cx, &inputs, region);
    out
}

fn boolean(value: &Value) -> bool {
    matches!(value, Value::Boolean(true))
}

/// Design note, section 4.4: `TrueHoldWithReset` asks the negation, `timer < duration`, and
/// its validator does not require a finite timer word. A restored NaN timer must release the
/// hold, as it did before the rule; the rule alone would answer "not expired" and hold `y`
/// true until `clr`.
#[test]
fn true_hold_with_reset_releases_on_a_nan_timer_word() {
    let table = params(&[("duration", Value::Real(5.0))]);
    let (block, mut region) = make("CDL.Logical.TrueHoldWithReset", &table);
    assert!(boolean(
        &tick(block.as_ref(), &mut region, 0.0, &[true, false])[0]
    ));
    assert!(boolean(
        &tick(block.as_ref(), &mut region, 1.0, &[false, false])[0]
    ));
    // Held, one second in. Words: held, timer, previous time.
    assert_eq!(region[0], 1);
    assert_eq!(f64::from_bits(region[1]), 1.0);
    let held = region.clone();
    // The untouched region holds on.
    let mut carried = held.clone();
    assert!(boolean(
        &tick(block.as_ref(), &mut carried, 2.0, &[false, false])[0]
    ));
    // The validator accepts a NaN timer word, and the block releases on it.
    let mut restored = held.clone();
    restored[1] = f64::NAN.to_bits();
    block
        .validate_state(&restored, 1.0, 1.0)
        .expect("the validator does not read the timer word");
    assert!(!boolean(
        &tick(block.as_ref(), &mut restored, 2.0, &[false, false])[0]
    ));
    assert_eq!(restored[0], 0);
    // An infinite timer has run for ever, and releases too.
    let mut restored = held;
    restored[1] = f64::INFINITY.to_bits();
    assert!(!boolean(
        &tick(block.as_ref(), &mut restored, 2.0, &[false, false])[0]
    ));
}

/// The hold of `TrueHoldWithReset` ends inside the tolerance and not before it.
#[test]
fn true_hold_with_reset_holds_until_the_tolerance_and_releases_inside_it() {
    let unit = 3.0_f64.next_up() - 3.0;
    let tolerance = 1e-9 * 3.0 + 4.0 * unit;
    for (elapsed, held) in [
        (3.0 - 2.0 * tolerance, true),
        (3.0 - 1.01 * tolerance, true),
        (3.0 - 0.99 * tolerance, false),
        (3.0_f64.next_down(), false),
        (3.0, false),
    ] {
        let table = params(&[("duration", Value::Real(3.0))]);
        let (block, mut region) = make("CDL.Logical.TrueHoldWithReset", &table);
        assert!(boolean(
            &tick(block.as_ref(), &mut region, 0.0, &[true, false])[0]
        ));
        let y = tick(block.as_ref(), &mut region, elapsed, &[false, false]);
        assert_eq!(boolean(&y[0]), held, "{elapsed:e}");
    }
}

/// Design note, section 4.1. `TimerAccumulating` compares one accumulated time with one
/// threshold at two sites: while `u` is true, and at a rising `u`. With the rule at the first
/// site only, a `passed` set inside the tolerance was cleared at the next rising edge by the
/// exact `t <= yAcc` and set again a frame later: true, false, true, from a value that never
/// changed. On a clock at or above 0, true stays true.
#[test]
fn timer_accumulating_never_reads_true_false_true_across_a_rising_edge() {
    for start in [0.0, 1_000_000.0, 1.7e9] {
        // The 0.3 s threshold is accumulated in three steps of a summed 0.1 s clock.
        let table = params(&[("t", Value::Real(0.3))]);
        let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
        let mut t = start;
        let mut frame = |u: bool, reset: bool, region: &mut Vec<u64>| {
            let y = tick(block.as_ref(), region, t, &[u, reset]);
            t += 0.1;
            (boolean(&y[1]), f64::from_bits(region[0]))
        };
        frame(false, true, &mut region);
        frame(true, false, &mut region);
        frame(true, false, &mut region);
        assert!(
            !frame(true, false, &mut region).0,
            "two steps in, from {start}"
        );
        let (passed, accumulated) = frame(true, false, &mut region);
        assert!(passed, "three steps in, from {start}");
        // `u` drops for two frames: `passed` holds and the accumulated time does not move.
        assert_eq!(frame(false, false, &mut region), (true, accumulated));
        assert_eq!(frame(false, false, &mut region), (true, accumulated));
        // The rising edge reads the same accumulated time against the same threshold.
        assert_eq!(
            frame(true, false, &mut region),
            (true, accumulated),
            "the rising edge, from {start}"
        );
        assert!(frame(true, false, &mut region).0);
    }
    // The case is the one the rule exists for: from 1e6 s the three steps sum to less than
    // the threshold, so the exact comparison at the edge would have answered false.
    let table = params(&[("t", Value::Real(0.3))]);
    let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
    let mut t = 1_000_000.0;
    for u in [false, true, true, true, true] {
        tick(block.as_ref(), &mut region, t, &[u, false]);
        t += 0.1;
    }
    assert!(f64::from_bits(region[0]) < 0.3);
}

/// The harmless direction of section 4.1: a value the threshold site found short can be found
/// expired at a later rising edge in a higher binade, where the unit is larger. `passed` moves
/// from false to true once.
#[test]
fn timer_accumulating_can_pass_at_a_later_edge_where_the_clock_is_coarser() {
    let threshold = 10.0;
    let two_30 = two_to(30);
    let table = params(&[("t", Value::Real(threshold))]);
    let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
    // Accumulate 10 s less 6e-7 s just below 2^30 s, where four units are 4.8e-7 s.
    let short = 5.0 * two_to(-23);
    let rise = two_30 - 12.0;
    tick(block.as_ref(), &mut region, rise - 1.0, &[false, true]);
    tick(block.as_ref(), &mut region, rise, &[true, false]);
    let y = tick(
        block.as_ref(),
        &mut region,
        rise + threshold - short,
        &[true, false],
    );
    assert!(!boolean(&y[1]));
    assert_eq!(f64::from_bits(region[0]), threshold - short);
    let y = tick(block.as_ref(), &mut region, two_30 - 1.0, &[false, false]);
    assert!(!boolean(&y[1]));
    // Past 2^30 s four units are 9.5e-7 s: the edge finds the same value expired.
    let y = tick(block.as_ref(), &mut region, two_30 + 1.0, &[true, false]);
    assert!(boolean(&y[1]));
}

/// Design note, section 2.4, the documented limit (accepted by the lead session on
/// 2026-12-04, not an owner ruling): when a negative clock passes a power of two toward zero
/// between the frame that set `passed` and a later rising edge, the edge's tolerance is the
/// smaller one and `passed` reads true, false, true. Pinned so a change to it is seen.
#[test]
fn timer_accumulating_on_a_negative_clock_can_clear_passed_across_a_power_of_two() {
    let threshold = 10.0;
    let two_30 = two_to(30);
    let short = 3.0 * two_to(-22);
    let table = params(&[("t", Value::Real(threshold))]);
    let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
    let set_at = -(two_30 + 1.0);
    let rise = set_at - threshold + short;
    tick(block.as_ref(), &mut region, rise - 1.0, &[false, true]);
    tick(block.as_ref(), &mut region, rise, &[true, false]);
    let mut passed = Vec::new();
    for (t, u) in [
        (set_at, true),
        (set_at + 0.25, false),
        (-(two_30 - 1.0), true),
        (-(two_30 - 1.25), true),
    ] {
        passed.push(boolean(
            &tick(block.as_ref(), &mut region, t, &[u, false])[1],
        ));
    }
    assert_eq!(passed, [true, true, false, true]);
    // The accumulated time was 7.15e-7 s short: inside 1e-8 + 4 * 2^-22 at the first frame,
    // outside 1e-8 + 4 * 2^-23 at the edge.
    assert_eq!(threshold - (set_at - rise), short);
}

/// `Proof`'s inner timer is recomputed every frame (design note, section 2.4). With a
/// measurement that never settles, both outputs latch at the frame the feedback window names
/// on a 0.1 s clock at epoch time, and one frame earlier they have not.
#[test]
fn proof_latches_an_unstable_measurement_at_the_frame_its_window_names() {
    for (start, clock_adds) in [(0.0, false), (1.7e9, false), (1.7e9, true), (1e6, true)] {
        let table = params(&[
            ("debounce", Value::Real(0.2)),
            ("feedbackDelay", Value::Real(0.4)),
        ]);
        let (block, mut region) = make("CDL.Logical.Proof", &table);
        let mut summed = start;
        let mut latched_at = None;
        for k in 0..20_u32 {
            let t = if clock_adds {
                summed
            } else {
                (start * 10.0 + f64::from(k)) / 10.0
            };
            summed += 0.1;
            // The setpoint is true; the measurement flips every frame, so it is never valid.
            let y = tick(block.as_ref(), &mut region, t, &[true, k % 2 == 0]);
            if boolean(&y[0]) && boolean(&y[1]) && latched_at.is_none() {
                latched_at = Some(k);
            }
        }
        // The measurement is first invalid at frame 1; the 0.6 s window ends six frames on.
        assert_eq!(latched_at, Some(7), "from {start}, adding: {clock_adds}");
    }
}

/// What stays exact inside the adopting classes (design note, section 4): a parameter compared
/// with zero reads no time, and `Timer.y` is the elapsed time as computed.
#[test]
fn a_timer_reports_its_elapsed_time_unrounded_and_tests_its_threshold_against_zero_exactly() {
    let table = params(&[("t", Value::Real(0.3))]);
    let (block, mut region) = make("CDL.Logical.Timer", &table);
    let times = [1_000_000.0, 1_000_000.1, 1_000_000.2, 1_000_000.3];
    let mut last = Vec::new();
    for (k, t) in times.iter().enumerate() {
        last = tick(block.as_ref(), &mut region, *t, &[k > 0]);
    }
    let Value::Real(y) = last[0] else {
        panic!("Timer emits its elapsed time first")
    };
    // Two frames after the rising edge: 0.2 s, short of the threshold in `f64` and by far.
    assert_eq!(y, times[3] - times[1]);
    assert!(!boolean(&last[1]));
    // A threshold one unit above zero is a positive threshold, not a passed one.
    let table = params(&[("t", Value::Real(f64::from_bits(1)))]);
    let (block, mut region) = make("CDL.Logical.Timer", &table);
    assert!(!boolean(
        &tick(block.as_ref(), &mut region, 0.0, &[false])[1]
    ));
    assert!(!boolean(
        &tick(block.as_ref(), &mut region, 1.0, &[true])[1]
    ));
    assert!(boolean(&tick(block.as_ref(), &mut region, 2.0, &[true])[1]));
}

/// A zero, negative or NaN duration takes no tolerance in any class: each behaves bit for bit
/// as an exact comparison does, on a clock where the tolerance would otherwise decide.
#[test]
fn a_zero_hold_stage_stores_the_exact_condition_at_every_frame() {
    let table = params(&[
        ("n", Value::Integer(4)),
        ("holdDuration", Value::Real(0.0)),
        ("pre_y_start", Value::Integer(0)),
    ]);
    let (block, mut region) = make("CDL.Integers.Stage", &table);
    let diag = NoopDiagnostics;
    let mut t = 1.7e9;
    for k in 0..200_usize {
        let u = [Value::Real([0.0, 0.3, 0.6, 0.9, 0.1][k % 5])];
        let cx = Ctx::new(t, &diag);
        block.update_state(&cx, &u, &mut region);
        // `tNext` is the frame it was last assigned at, and the stored condition is the
        // exact one: `t >= tNext and (checkUpper or not checkLower)`.
        let t_next = f64::from_bits(region[1]);
        assert!(t_next <= t);
        assert_eq!(
            region[6] == 1,
            region[4] == 1 || region[5] == 0,
            "frame {k}"
        );
        t += 0.1;
    }
}
