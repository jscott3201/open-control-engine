//! The dwell-expiry rule at the edges of the classes that take it (issue #883,
//! `docs/design/dwell-expiry-tolerance.md`, sections 2.4, 4.1 and 4.4): a NaN timer word in
//! `TrueHoldWithReset`, `TimerAccumulating`'s two sites agreeing, the negative-clock limit
//! pinned as documented, `Proof`'s inner timer, and the comparisons that stay exact. Then, as
//! `TrueDelay`'s test in `dwell_frame_clock_tests.rs` does, a duration authored to end just
//! after a frame, for `Timer`, `TrueFalseHold` (with unequal holds too), `VariablePulse`'s
//! minimum hold and `Proof`'s two kinds of site: each ends at that frame only inside the
//! tolerance, so each class's own site taking the rule is pinned by a test of its own.

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, NoopDiagnostics, lookup};
use crate::dwell_tests::two_to;
use crate::tests::clocked_region::Region;

fn params(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn make(class: &str, table: &ParamTable) -> (Box<dyn Block>, Region) {
    let block = (lookup(class).expect("registered").make)(table);
    let region = Region::seeded(block.as_ref(), table);
    (block, region)
}

fn tick(block: &dyn Block, region: &mut Region, t: f64, inputs: &[bool]) -> Vec<Value> {
    let inputs: Vec<Value> = inputs.iter().map(|u| Value::Boolean(*u)).collect();
    region.frame(block, t, &inputs, &NoopDiagnostics)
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
    // Held, one second in. Words: held, timer.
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
        let mut frame = |u: bool, reset: bool, region: &mut Region| {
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
        // `u` drops for two frames: `passed` holds. The first of them ends an interval over which
        // `u` was true, and after it the accumulated time does not move.
        let (passed, after_the_fall) = frame(false, false, &mut region);
        assert!(passed && after_the_fall > accumulated, "from {start}");
        assert_eq!(frame(false, false, &mut region), (true, after_the_fall));
        assert_eq!(
            frame(true, false, &mut region),
            (true, after_the_fall),
            "the rising edge, from {start}"
        );
        assert!(frame(true, false, &mut region).0);
    }
    // `u` falls at the time of the frame that set `passed`, so nothing is accumulated and the
    // rising edge reads the very value the threshold comparison read.
    for start in [0.0, 1_000_000.0, 1.7e9] {
        let table = params(&[("t", Value::Real(0.3))]);
        let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
        let mut t = start;
        let mut passed = Vec::new();
        for (u, step) in [
            (false, 0.0),
            (true, 0.1),
            (true, 0.1),
            (true, 0.1),
            (true, 0.1),
            (false, 0.0),
            (false, 0.1),
            (true, 0.1),
            (true, 0.1),
        ] {
            t += step;
            passed.push(boolean(
                &tick(block.as_ref(), &mut region, t, &[u, false])[1],
            ));
        }
        assert_eq!(
            passed,
            [false, false, false, false, true, true, true, true, true],
            "from {start}"
        );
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
    // `u` falls there: the interval that ends at the fall is accumulated, and does not reach the
    // threshold.
    let y = tick(
        block.as_ref(),
        &mut region,
        rise + threshold - short,
        &[false, false],
    );
    assert!(!boolean(&y[1]));
    assert_eq!(f64::from_bits(region[0]), threshold - short);
    // Past 2^30 s four units are 9.5e-7 s: the edge finds the same value expired.
    let y = tick(block.as_ref(), &mut region, two_30 + 1.0, &[true, false]);
    assert!(boolean(&y[1]));
}

/// Design note, section 2.4, the documented limit (accepted by the lead session on
/// 2026-12-04, not an owner ruling): when a negative clock passes a power of two toward zero
/// between the frame that set `passed` and a later rising edge, the edge's tolerance is the
/// smaller one and `passed` reads true, false, true. It takes a `u` that falls at the time of
/// the frame that set `passed`, or within the missing time after it: the interval up to a later
/// fall is accumulated and carries the value past the threshold. Pinned so a change to it is
/// seen.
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
        (set_at, false),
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
        let cx = region.ctx(t, &diag);
        block.update_state(&cx, &u, &mut region);
        region.accept(t);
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

/// The tolerance of a dwell of 3 s ending at the frame at 4 s or 3 s, on whole-second frames
/// from 0 s: `1e-9 * 3` and four units of 4 s, the larger frame time (design note, section 2).
fn three_second_tolerance() -> f64 {
    1e-9 * 3.0 + 4.0 * (4.0_f64.next_up() - 4.0)
}

/// A dwell authored as 3 s plus `extra`, and the frame it ends at when 3 s ends at `named`:
/// that frame inside the tolerance, the next one outside it (design note, section 2.2).
fn authored_edges(named: usize) -> [(f64, usize); 5] {
    let tolerance = three_second_tolerance();
    [
        (0.0, named),
        (0.5 * tolerance, named),
        (0.9 * tolerance, named),
        (1.1 * tolerance, named + 1),
        (1e-6, named + 1),
    ]
}

/// The first whole-second frame, from 0 s, at which output `output` of `block` reads `wanted`,
/// with `inputs(k)` the inputs of frame `k`.
fn first_frame_reading(
    block: &dyn Block,
    region: &mut Region,
    inputs: impl Fn(usize) -> Vec<Value>,
    output: usize,
    wanted: bool,
) -> Option<usize> {
    (0..12_u8).find_map(|frame| {
        let k = usize::from(frame);
        let out = region.frame(block, f64::from(frame), &inputs(k), &NoopDiagnostics);
        (boolean(&out[output]) == wanted).then_some(k)
    })
}

/// `Timer`'s threshold, authored to end just after a frame: `u` rises at 1 s, so 3 s ends at
/// the frame at 4 s, where `passed` is set only inside the tolerance.
#[test]
fn a_timer_threshold_passes_at_the_frame_before_it_only_inside_the_tolerance() {
    for (extra, at_frame) in authored_edges(4) {
        let table = params(&[("t", Value::Real(3.0 + extra))]);
        let (block, mut region) = make("CDL.Logical.Timer", &table);
        let first = first_frame_reading(
            block.as_ref(),
            &mut region,
            |k| vec![Value::Boolean(k > 0)],
            1,
            true,
        );
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}

/// `TrueFalseHold`'s true hold, authored to end just after a frame: `y` turns true at 0 s and
/// `u` falls at 1 s, so 3 s ends at the frame at 3 s, where `y` falls only inside the
/// tolerance.
#[test]
fn a_true_false_hold_releases_at_the_frame_before_its_hold_only_inside_the_tolerance() {
    for (extra, at_frame) in authored_edges(3) {
        let table = params(&[
            ("trueHoldDuration", Value::Real(3.0 + extra)),
            ("falseHoldDuration", Value::Real(3.0 + extra)),
        ]);
        let (block, mut region) = make("CDL.Logical.TrueFalseHold", &table);
        let first = first_frame_reading(
            block.as_ref(),
            &mut region,
            |k| vec![Value::Boolean(k == 0)],
            0,
            false,
        );
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}

/// `TrueFalseHold` takes the tolerance of the hold in force: that hold is both the target and
/// the duration `d`. Each hold is armed at 0 s and asked to end a little short of itself, at
/// 0.9 and 1.1 times its own tolerance. The two tolerances are four orders of magnitude apart,
/// so a block that took `d` from the other hold would answer differently at one edge of each:
/// it would release the short hold 1.1 tolerances short, and keep the long one 0.9 short.
#[test]
fn a_true_false_hold_with_unequal_holds_takes_the_tolerance_of_the_hold_in_force() {
    let (true_hold, false_hold) = (2400.0, 0.1);
    let table = params(&[
        ("trueHoldDuration", Value::Real(true_hold)),
        ("falseHoldDuration", Value::Real(false_hold)),
    ]);
    // The frame time is below the hold, so the unit is the hold's.
    let tolerance = |hold: f64| 1e-9 * hold + 4.0 * (hold.next_up() - hold);
    assert!(tolerance(true_hold) > 1e4 * tolerance(false_hold));
    for (y_before, hold) in [(true, true_hold), (false, false_hold)] {
        let own = tolerance(hold);
        for (short, released) in [(0.9 * own, true), (1.1 * own, false)] {
            let (block, mut region) = make("CDL.Logical.TrueFalseHold", &table);
            let y = tick(block.as_ref(), &mut region, 0.0, &[y_before]);
            assert_eq!(boolean(&y[0]), y_before);
            let y = tick(block.as_ref(), &mut region, hold - short, &[!y_before]);
            assert_eq!(
                boolean(&y[0]) != y_before,
                released,
                "the {hold} s hold, {short:e} s short"
            );
        }
    }
}

/// `VariablePulse`'s minimum hold, authored to end just after a frame: `y` turns true at 0 s on
/// a full width and the width drops to 0 at 1 s, so 3 s ends at the frame at 3 s, where `y`
/// falls only inside the tolerance. The cycle window, which stays exact (issue #910), does not
/// decide: a width of 0 or 1 has none.
#[test]
fn a_variable_pulse_minimum_hold_ends_at_the_frame_before_it_only_inside_the_tolerance() {
    for (extra, at_frame) in authored_edges(3) {
        let table = params(&[
            ("period", Value::Real(20.0)),
            ("minTruFalHol", Value::Real(3.0 + extra)),
        ]);
        let (block, mut region) = make("CDL.Logical.VariablePulse", &table);
        let first = first_frame_reading(
            block.as_ref(),
            &mut region,
            |k| vec![Value::Real(if k == 0 { 1.0 } else { 0.0 })],
            0,
            false,
        );
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}

/// `Proof`'s debounce delays, authored to end just after a frame. The setpoint rises at 1 s
/// with a feedback window far longer than the run, and the measurement falls there: its
/// debounce validates the false measurement at the frame at 4 s only inside the tolerance, and
/// `yLocFal` latches there.
#[test]
fn a_proof_debounce_validates_at_the_frame_before_it_only_inside_the_tolerance() {
    for (extra, at_frame) in authored_edges(4) {
        let table = params(&[
            ("debounce", Value::Real(3.0 + extra)),
            ("feedbackDelay", Value::Real(1000.0)),
        ]);
        let (block, mut region) = make("CDL.Logical.Proof", &table);
        let first = first_frame_reading(
            block.as_ref(),
            &mut region,
            |k| vec![Value::Boolean(k > 0), Value::Boolean(k == 0)],
            0,
            true,
        );
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}

/// `Proof`'s inner timer, authored to end just after a frame. The setpoint is true and the
/// measurement flips every frame, so it is never valid after the first frame; the feedback
/// window (`feedbackDelay + debounce`) of 3 s from 1 s ends at the frame at 4 s, where
/// `yLocTru` latches only inside the tolerance.
#[test]
fn a_proof_feedback_window_latches_at_the_frame_before_it_only_inside_the_tolerance() {
    for (extra, at_frame) in authored_edges(4) {
        let table = params(&[
            ("debounce", Value::Real(1.0)),
            ("feedbackDelay", Value::Real(2.0 + extra)),
        ]);
        let (block, mut region) = make("CDL.Logical.Proof", &table);
        let first = first_frame_reading(
            block.as_ref(),
            &mut region,
            |k| vec![Value::Boolean(true), Value::Boolean(k % 2 == 0)],
            1,
            true,
        );
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}
