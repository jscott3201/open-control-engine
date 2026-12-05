//! The dwell comparisons of the `logical_timing.rs` oracles on a clock that cannot hold its instants
//! (issue #883, `docs/design/dwell-expiry-tolerance.md`, section 6): each recurrence ends a
//! whole-frame dwell at the frame the authored duration names. Each test fails if its oracle
//! compares exactly.

use crate::dwell::{Pair, assert_each_dwell_ends_at_its_named_frame};
use crate::logical_timing::{
    timer_accumulating_reference, timer_passed_latch, true_delay_reference,
    true_false_hold_reference, true_hold_with_reset_reference,
};
use crate::oracle::Sample;

fn booleans(samples: &[Sample]) -> Vec<bool> {
    samples
        .iter()
        .map(|sample| match sample {
            Sample::Boolean(value) => *value,
            other => panic!("expected a Boolean sample, got {other:?}"),
        })
        .collect()
}

fn first_true(values: &[bool]) -> Option<usize> {
    values.iter().position(|value| *value)
}

#[test]
fn the_timer_latch_passes_at_the_frame_its_threshold_names() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
        // `Timer.mo`: `when u then entryTime = time`, `y = if u then time - entryTime else 0`.
        let mut entry_time = 0.0;
        let mut pre_u = false;
        let mut passed = d <= 0.0;
        let mut trace = Vec::new();
        for (k, &t) in clock.iter().enumerate() {
            let u = k >= arm;
            if u && !pre_u {
                entry_time = t;
            }
            let y = if u { t - entry_time } else { 0.0 };
            passed = timer_passed_latch(passed, u, pre_u, y, d, t);
            trace.push(passed);
            pre_u = u;
        }
        first_true(&trace)
    });
}

#[test]
fn the_accumulating_timer_passes_at_the_frame_its_threshold_names() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Expiry, |clock, arm, d| {
        let u: Vec<bool> = (0..clock.len()).map(|k| k >= arm).collect();
        let reset = vec![false; clock.len()];
        let (_, passed) = timer_accumulating_reference(clock, &u, &reset, d);
        first_true(&booleans(&passed))
    });
}

/// The rising-edge comparison reads the accumulated time the threshold comparison already
/// passed: `passed`, set at the named frame, stays true when `u` drops and rises again. With
/// the edge compared exactly it read true, false, true.
#[test]
fn the_accumulating_timer_keeps_passed_across_a_rising_edge_after_its_threshold() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
        let n = (d * 10.0).round() as usize;
        // True through the named frame, false for two frames, then true again.
        let u: Vec<bool> = (0..clock.len())
            .map(|k| (arm..=arm + n).contains(&k) || k >= arm + n + 3)
            .collect();
        let reset = vec![false; clock.len()];
        let (_, passed) = timer_accumulating_reference(clock, &u, &reset, d);
        let passed = booleans(&passed);
        let first = first_true(&passed)?;
        // From the named frame on, never false again: the edge at `arm + n + 3` included.
        passed[first..].iter().all(|value| *value).then_some(first)
    });
}

#[test]
fn the_true_delay_from_its_entry_time_ends_at_the_frame_its_delay_names() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
        let u: Vec<bool> = (0..clock.len()).map(|k| k >= arm).collect();
        first_true(&booleans(&true_delay_reference(clock, &u, d)))
    });
}

#[test]
fn the_true_false_hold_follows_its_input_at_the_frame_its_hold_names() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
        // `y` starts true with `u` at the arming frame; `u` is false from the next frame on.
        let time = &clock[arm..];
        let u: Vec<bool> = (0..time.len()).map(|k| k == 0).collect();
        let y = booleans(&true_false_hold_reference(time, &u, d, d));
        y.iter().position(|value| !*value).map(|k| arm + k)
    });
}

#[test]
fn the_true_hold_with_reset_releases_at_the_frame_its_duration_names() {
    assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
        let u: Vec<bool> = (0..clock.len()).map(|k| k == arm).collect();
        let clr = vec![false; clock.len()];
        let y = booleans(&true_hold_with_reset_reference(clock, &u, &clr, d));
        (arm..y.len()).find(|&k| !y[k])
    });
}

/// The strict comparison beside the rule: an elapsed time that is NaN releases the hold.
#[test]
fn the_true_hold_with_reset_releases_on_a_nan_elapsed_time() {
    let t = [0.0, f64::NAN, 2.0];
    let y = true_hold_with_reset_reference(&t, &[true, false, false], &[false; 3], 5.0);
    assert_eq!(booleans(&y), [true, false, true]);
}
