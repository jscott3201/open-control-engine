//! `CDL.Integers.Stage` at the edges of its parameters under the settled-state rule: holds at
//! and around the frame period, holds off the frame grid, a frame period that is not a power of
//! two, the zero-hold latches, the hysteresis bounds, non-finite input and parameters only a
//! direct construction can hold (`docs/design/stage-settled-state.md`, section 8).
//!
//! Outputs here are pinned from the source equations iterated to a fixed point (a model written
//! from `Stage.mo`, independent of the block); where an OpenModelica run stands behind one the
//! test says which. `integers_stage_settled_tests.rs` compares the block with that iteration.

use super::IntegerStage;
use crate::integers_stage_tests::{
    init_region, input_crossing_a_threshold_every_frame, outputs_at_one_second_frames,
    stage_with_default_hysteresis, tick,
};
use crate::tests::clocked_region::Region;

/// The words after every frame of `steps`.
fn words_after_each(stage: &IntegerStage, steps: &[(f64, f64)]) -> Vec<Region> {
    let mut region = init_region(stage);
    steps
        .iter()
        .map(|&(t, u)| {
            tick(stage, &mut region, t, u);
            crate::integers_stage_state_tests::assert_live_state(stage, &region);
            region.clone()
        })
        .collect()
}

/// `(t, u)` at one-second frames from 0 s.
fn one_second_frames(inputs: &[f64]) -> Vec<(f64, f64)> {
    inputs
        .iter()
        .enumerate()
        .map(|(frame, u)| (frame as f64, *u))
        .collect()
}

#[test]
fn holds_one_ulp_either_side_of_the_frame_period() {
    let inputs = input_crossing_a_threshold_every_frame();
    let mut follows = vec![0, 1, 2, 1, 2, 1, 2, 2, 1, 1, 1, 2, 1];
    follows.resize(20, 2);
    let just_under = stage_with_default_hysteresis(2, 1.0_f64.next_down(), 0);
    assert_eq!(outputs_at_one_second_frames(&just_under, &inputs), follows);
    // One ulp over: the first expiry, `0 + holdDuration`, is one unit after the 1 s frame, which
    // is inside the expiry tolerance (issue #883), so the first event is at that frame as well.
    // Before the tolerance it waited a frame.
    let just_over = stage_with_default_hysteresis(2, 1.0_f64.next_up(), 0);
    assert_eq!(outputs_at_one_second_frames(&just_over, &inputs), follows);
    let words = words_after_each(&just_over, &one_second_frames(&inputs));
    assert_eq!(words[0][1], 1.0_f64.next_up().to_bits());
    // The frame at 1 s fired and re-armed from its own time: `1 + holdDuration` is a tie,
    // rounded to even.
    assert_eq!(f64::from_bits(words[1][1]), 2.0);
}

/// The edge of the tolerance through the block: a hold that ends after the 1 s frame by less
/// than `1e-9 * holdDuration` plus four units of the expiry fires at that frame, and one that
/// ends later waits for the next. The tolerance here is written out, not read from the helper.
#[test]
fn a_hold_ending_just_after_a_frame_fires_there_only_inside_the_tolerance() {
    let inputs = input_crossing_a_threshold_every_frame();
    let mut inside = 0;
    let mut outside = 0;
    let about_the_edge = 1.0_f64 + 1e-9;
    for steps in -6_i32..=12 {
        let mut hold = about_the_edge;
        for _ in 0..steps.unsigned_abs() {
            hold = if steps > 0 {
                hold.next_up()
            } else {
                hold.next_down()
            };
        }
        // `tNext = 0 + hold`; the frame at 1 s is `hold - 1` short of it.
        let tolerance = 1e-9 * hold + 4.0 * f64::EPSILON;
        let fires_at_one_second = hold - 1.0 <= tolerance;
        let stage = stage_with_default_hysteresis(2, hold, 0);
        let y = outputs_at_one_second_frames(&stage, &inputs);
        assert_eq!(y[1] == 1, fires_at_one_second, "hold {hold:e}");
        inside += u32::from(fires_at_one_second);
        outside += u32::from(!fires_at_one_second);
    }
    assert!(inside >= 4 && outside >= 4, "{inside} {outside}");
}

/// Section 2.3 of the design note: a hold that ends between two frames is seen at the first
/// frame at or after it, on that frame's sample, and the next hold counts from that frame. A
/// Modelica tool fires at the hold's end on the sample it holds, so these outputs are the
/// engine's frame-sampled behaviour, not the tool's: the accepted limit of issue #874, with
/// OpenModelica's outputs for the same cases in `oce-conformance`'s
/// `open_modelica_stage_off_grid.rs`.
#[test]
fn holds_off_the_frame_grid_are_seen_at_the_first_frame_at_or_after_their_end() {
    // The design review's counterexample: OpenModelica gives 0 2 2 2 (from 1 s it fires every
    // 0.3 s at the top stage, so the 2 s frame falls inside a hold).
    let short = stage_with_default_hysteresis(2, 0.3, 0);
    assert_eq!(
        outputs_at_one_second_frames(&short, &[0.0, 0.6, 0.2, 0.6]),
        [0, 2, 1, 2]
    );
    // The late expiry: the equations fire at 2.5 s on 0.6; the engine at 3 s on 0.2.
    let long = stage_with_default_hysteresis(2, 2.5, 0);
    assert_eq!(
        outputs_at_one_second_frames(&long, &[0.6, 0.6, 0.6, 0.2, 0.2, 0.2, 0.6, 0.6]),
        [0, 0, 0, 1, 1, 1, 2, 2]
    );
    // At the top stage the block fires again at every frame at or after each expiry, so its
    // effective hold is the authored one rounded up to the frame grid.
    let mut at_the_top = vec![0.0];
    at_the_top.resize(10, 0.8);
    for (hold, first, t_next) in [
        (0.3, 1, [0.3, 1.3, 2.3, 3.3, 4.3, 5.3, 6.3, 7.3, 8.3, 9.3]),
        (1.5, 2, [1.5, 1.5, 3.5, 3.5, 5.5, 5.5, 7.5, 7.5, 9.5, 9.5]),
        (2.5, 3, [2.5, 2.5, 2.5, 5.5, 5.5, 5.5, 8.5, 8.5, 8.5, 11.5]),
    ] {
        let stage = stage_with_default_hysteresis(2, hold, 0);
        let words = words_after_each(&stage, &one_second_frames(&at_the_top));
        let got: Vec<f64> = words.iter().map(|w| f64::from_bits(w[1])).collect();
        assert_eq!(got, t_next, "hold {hold}");
        let mut staged = vec![0; first];
        staged.resize(10, 2);
        assert_eq!(
            words.iter().map(|w| w[0].cast_signed()).collect::<Vec<_>>(),
            staged,
            "hold {hold}"
        );
    }
}

#[test]
fn a_hold_too_small_to_move_the_clock_behaves_as_a_zero_hold() {
    // From 1 s, `t + 1e-300 == t`: every word equals the zero hold's at every frame.
    let steps: Vec<(f64, f64)> = input_crossing_a_threshold_every_frame()
        .iter()
        .enumerate()
        .map(|(frame, u)| (1.0 + frame as f64, *u))
        .collect();
    let tiny = stage_with_default_hysteresis(2, 1e-300, 0);
    let zero = stage_with_default_hysteresis(2, 0.0, 0);
    assert_eq!(
        words_after_each(&tiny, &steps),
        words_after_each(&zero, &steps)
    );
    // From 0 s it is not: `0 + 1e-300` is after the first frame, so a start above `h` does not
    // latch (section 6 of the note: before any event a hold delays it as it should).
    let start_above = [0.8, 0.8, 0.3, 0.8];
    assert_eq!(
        outputs_at_one_second_frames(&tiny, &start_above),
        [0, 2, 2, 2]
    );
    assert_eq!(
        outputs_at_one_second_frames(&zero, &start_above),
        [0, 0, 0, 0]
    );
}

/// Issue #883 (`docs/design/dwell-expiry-tolerance.md`): at 0.1 s frames a nominal three-frame
/// hold fires every third frame, on the product clock and on the summed one, although
/// `t(k) + 0.3` lands after `t(k + 3)` in `f64` at the frames listed. Under the exact comparison
/// the block waited a fourth frame at each of them.
#[test]
fn a_nominal_three_frame_hold_at_tenth_second_frames_fires_every_third_frame() {
    let product: Vec<f64> = (0..200).map(|k| f64::from(k) * 0.1).collect();
    let accumulated: Vec<f64> = (0..200)
        .scan(0.0, |t, _| {
            let now = *t;
            *t += 0.1;
            Some(now)
        })
        .collect();
    // Firings whose frame is before the `tNext` it answers in `f64`: the tolerance decided.
    for (times, short_of_the_expiry) in [(&product, SHORT_ON_PRODUCT), (&accumulated, SHORT_ON_SUM)]
    {
        let stage = stage_with_default_hysteresis(2, 0.3, 0);
        let steps: Vec<(f64, f64)> = times.iter().map(|t| (*t, 0.8)).collect();
        let words = words_after_each(&stage, &steps);
        let fired: Vec<usize> = (1..words.len())
            .filter(|&k| words[k][1] != words[k - 1][1])
            .collect();
        assert_eq!(fired, (1..=66).map(|k| 3 * k).collect::<Vec<_>>());
        let short = fired
            .iter()
            .filter(|&&k| times[k] < f64::from_bits(words[k - 1][1]))
            .count();
        assert_eq!(short, short_of_the_expiry);
        // Never early: no firing is more than the tolerance before its expiry.
        for &k in &fired {
            let t_next = f64::from_bits(words[k - 1][1]);
            assert!(t_next - times[k] <= 1e-9 * 0.3 + 4.0 * (t_next.next_up() - t_next));
        }
    }
}

/// How many of the 66 firings above land one rounding short of `tNext`, per clock.
const SHORT_ON_PRODUCT: usize = 15;
const SHORT_ON_SUM: usize = 41;

#[test]
fn a_zero_hold_latches_from_a_start_below_the_hysteresis_and_a_hold_stages() {
    // The fourth latch (section 6 of the note): `checkLower` starts false, so the condition is
    // true from the first frame and never rises. OpenModelica gives the same
    // (`open_modelica_stage_off_grid.rs`).
    let inputs = [-0.1, 0.3, 0.6, 0.6, 0.3, -0.1, 0.6];
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 1);
    assert_eq!(outputs_at_one_second_frames(&zero_hold, &inputs), [1; 7]);
    let held = stage_with_default_hysteresis(2, 2.0, 1);
    assert_eq!(
        outputs_at_one_second_frames(&held, &inputs),
        [1, 1, 2, 2, 1, 1, 2]
    );
}

#[test]
fn a_start_value_outside_the_stage_range_is_kept_until_the_first_event() {
    for start in [-3, 7] {
        let zero_hold = stage_with_default_hysteresis(2, 0.0, start);
        assert_eq!(
            outputs_at_one_second_frames(&zero_hold, &[0.8, 0.3, 0.0, 0.6]),
            [start; 4],
            "start {start}, latched from a start above h"
        );
        assert_eq!(
            outputs_at_one_second_frames(&zero_hold, &[0.0, 0.3, 0.0, 0.6]),
            [start, 1, 1, 2],
            "start {start}"
        );
        let held = stage_with_default_hysteresis(2, 2.0, start);
        assert_eq!(
            outputs_at_one_second_frames(&held, &[0.8, 0.3, 0.0, 0.6, 0.6]),
            [start, start, 1, 1, 2],
            "start {start}"
        );
    }
}

/// The `band_two` shape at the hysteresis bounds `0.001 / n` and `0.5 / n`: a one-frame hold
/// fires at 1 s on 0.3 (`y = 1`, thresholds 0.5 and 0), and the next frame's sample sits on, one
/// ulp below or one ulp above `θ ± h` of either threshold. The frame reads the sample against
/// the checks the firing settled on, as a Modelica tool does. (The single evaluation before
/// issue #874 stored the condition true at the firing, so none of these frames fired.)
#[test]
fn a_sample_after_a_firing_is_read_from_the_side_the_checks_settled_on_at_the_hysteresis_bounds() {
    let probes = |theta: f64, h: f64| {
        let mut values = Vec::new();
        for edge in [theta - h, theta + h] {
            values.extend([edge.next_down(), edge, edge.next_up()]);
        }
        values
    };
    // Per bound: `y` at the probe frame for the upper threshold's six probes, then the lower's.
    let cases = [
        (
            0.001 / 2.0,
            [1, 1, 1, 1, 1, 2],
            [0, 1, 1, 1, 1, 1],
            [0, 1, 0],
        ),
        (0.5 / 2.0, [1, 1, 1, 2, 2, 2], [0, 1, 1, 1, 1, 1], [1, 1, 0]),
    ];
    for (h, upper, lower, settled_checks) in cases {
        let stage = IntegerStage {
            n: 2,
            hold_duration: 1.0,
            h,
            pre_y_start: 0,
        };
        let fired = words_after_each(&stage, &[(0.0, 0.0), (1.0, 0.3)]);
        assert_eq!(fired[1][..4], [1, 2.0_f64.to_bits(), 0.5_f64.to_bits(), 0]);
        assert_eq!(fired[1][4..7], settled_checks, "h {h}");
        for (theta, expected) in [(0.5, upper), (0.0, lower)] {
            for (u, y) in probes(theta, h).into_iter().zip(expected) {
                let got = outputs_at_one_second_frames(&stage, &[0.0, 0.3, u]);
                assert_eq!(got[2], y, "h {h} theta {theta} u {u:e}");
            }
        }
    }
}

#[test]
fn a_non_finite_sample_after_a_firing_is_pinned() {
    // Section 3 of the note: no tool claim. A NaN fails every comparison, so both checks are
    // false, the condition is `t >= tNext`, and the firing selects 0 with the lower threshold
    // kept; `-inf` reads the same; `+inf` selects the top stage.
    let stage = stage_with_default_hysteresis(2, 1.0, 0);
    let half = 0.5_f64.to_bits();
    let three = 3.0_f64.to_bits();
    for (sample, outputs, after) in [
        (f64::NAN, [0, 2, 0, 1, 2], [0, three, 0, half, 0, 0, 0]),
        (
            f64::NEG_INFINITY,
            [0, 2, 0, 1, 2],
            [0, three, 0, half, 0, 0, 0],
        ),
        (
            f64::INFINITY,
            [0, 2, 2, 1, 2],
            [2, three, half, half, 1, 1, 0],
        ),
    ] {
        let steps = one_second_frames(&[0.0, 0.6, sample, 0.3, 0.6]);
        let words = words_after_each(&stage, &steps);
        // The words after the frame at 2 s, the region's clock.
        assert_eq!(words[2], Region::after(after.to_vec(), 2.0), "u {sample}");
        assert_eq!(
            outputs_at_one_second_frames(&stage, &[0.0, 0.6, sample, 0.3, 0.6]),
            outputs,
            "u {sample}"
        );
    }
}

#[test]
fn a_directly_constructed_negative_or_nan_hysteresis_is_pinned() {
    // The validator refuses both; only a direct construction holds them. With `h < 0` a check
    // alternates for ever under iteration when `u` is strictly between `θ + h` and `θ - h`
    // (0.5 here); the rule evaluates twice and stops. With `h` NaN every check is false.
    let inputs = [0.0, 0.3, 0.5, 0.5, 0.5, 0.6, 0.6];
    let checks = |stage: &IntegerStage| -> Vec<[u64; 3]> {
        words_after_each(stage, &one_second_frames(&inputs))
            .iter()
            .map(|w| [w[4], w[5], w[6]])
            .collect()
    };
    let negative = IntegerStage {
        n: 2,
        hold_duration: 1.0,
        h: -0.1,
        pre_y_start: 0,
    };
    assert_eq!(
        outputs_at_one_second_frames(&negative, &inputs),
        [0, 1, 2, 2, 2, 2, 2]
    );
    assert_eq!(
        checks(&negative),
        [
            [1, 0, 0],
            [0, 1, 0],
            [0, 0, 0],
            [0, 0, 0],
            [0, 0, 0],
            [1, 1, 0],
            [1, 1, 0]
        ]
    );
    let negative_zero_hold = IntegerStage {
        hold_duration: 0.0,
        ..negative
    };
    assert_eq!(
        outputs_at_one_second_frames(&negative_zero_hold, &inputs),
        [0; 7]
    );
    let mut latched = vec![[1, 1, 1]; 7];
    latched[0] = [1, 0, 1];
    assert_eq!(checks(&negative_zero_hold), latched);
    let not_a_number = IntegerStage {
        h: f64::NAN,
        ..negative
    };
    assert_eq!(
        outputs_at_one_second_frames(&not_a_number, &inputs),
        [0, 1, 2, 2, 2, 2, 2]
    );
    assert_eq!(checks(&not_a_number), [[0, 0, 0]; 7]);
    let not_a_number_zero_hold = IntegerStage {
        hold_duration: 0.0,
        ..not_a_number
    };
    assert_eq!(
        outputs_at_one_second_frames(&not_a_number_zero_hold, &inputs),
        [0; 7]
    );
    assert_eq!(checks(&not_a_number_zero_hold), [[0, 0, 1]; 7]);
}
