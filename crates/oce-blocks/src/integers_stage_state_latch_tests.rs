//! `CDL.Integers.Stage`'s state contract on a true condition word behind a `tNext` in the past
//! that the hold cannot move (`state_contract_stage.rs`, check 4; owner ruling of 2026-12-03 on
//! issue #892): the latch that froze `y` for good, refused where the hold moves the stored time;
//! the one class of region the block writes that the check refuses, with its bound in worked
//! examples; the tie latches at `±2^53` and their neighbours; the stages no input moves once
//! latched; and the regions next to the class that stay accepted.

use super::IntegerStage;
use crate::dwell_tests::reference_reached;
use crate::integers_stage::threshold;
use crate::integers_stage_state_tests::{
    CONDITION_HOLD, FAR_PAST_LATCH, assert_accepted, assert_refused,
};
use crate::integers_stage_tests::{init_region, tick};

const TWO_53: f64 = 9_007_199_254_740_992.0;
const TWO_60: f64 = 1_152_921_504_606_846_976.0;

/// `n = 2`, `h = 0.01`, `pre_y_start = 0` at `hold_duration`.
fn stage(hold_duration: f64) -> IntegerStage {
    IntegerStage {
        n: 2,
        hold_duration,
        h: 0.01,
        pre_y_start: 0,
    }
}

/// Stage `y` with thresholds `upper` and `lower`, both checks true, the condition word true,
/// `tNext` and the stored time `t`.
fn latched(y: i64, upper: f64, lower: f64, t_next: f64, t: f64) -> Vec<u64> {
    vec![
        y.cast_unsigned(),
        t_next.to_bits(),
        upper.to_bits(),
        lower.to_bits(),
        1,
        1,
        1,
        t.to_bits(),
    ]
}

/// The regions the block writes with the input 0.3 at each of `times`, from its first frame.
fn run(stage: &IntegerStage, times: &[f64]) -> Vec<Vec<u64>> {
    let mut region = init_region(stage);
    times
        .iter()
        .map(|t| {
            tick(stage, &mut region, *t, 0.3);
            region.clone()
        })
        .collect()
}

/// Whether the hold moves `x`.
fn moves(hold: f64, x: f64) -> bool {
    x + hold != x
}

/// Inputs across both thresholds, their hysteresis edges, out of range and NaN.
const ANY_INPUT: [f64; 10] = [-0.5, -0.01, 0.0, 0.2, 0.49, 0.5, 0.51, 0.8, 1.5, f64::NAN];

#[test]
fn a_true_condition_behind_a_far_past_next_event_time_froze_the_stage_and_is_refused() {
    // The deep review's regions: the top stage, and stage 0 with stage 2's lower threshold,
    // both checks true, the condition word true, `tNext = -f64::MAX` and the stored time 1000 s.
    // The equality holds, the hold cannot move that `tNext`, and the bound has no lower side,
    // so every other check passes them.
    for hold_duration in [1.0, 60.0, 900.0, 3600.0] {
        let stage = stage(hold_duration);
        for (region, frozen) in [
            (latched(2, 0.5, 0.5, f64::MIN, 1000.0), 2),
            (latched(0, 0.0, 0.5, f64::MIN, 1000.0), 0),
        ] {
            assert_refused(&stage, &region, FAR_PAST_LATCH);
            // Run without the contract: the two checks never stand at upper false and lower
            // true, so the condition never falls, never rises, and `y` never changes.
            let mut run = region.clone();
            let mut t = 1000.0;
            for frame in 0..2_000 {
                t += hold_duration / 4.0 * (1 + frame % 7) as f64;
                let u = ANY_INPUT[frame % ANY_INPUT.len()];
                assert_eq!(tick(&stage, &mut run, t, u), frozen, "frame {frame}");
                assert_eq!(run[6], 1);
            }
        }
    }
}

#[test]
fn the_check_starts_at_the_negative_next_event_time_nearest_zero_that_the_hold_cannot_move() {
    // At a 1 s hold that is `-(2^53 + 4)`: `-(2^53 + 3)` is a tie, rounded to the even
    // significand. One ulp either side, and at `-2^53`, the hold moves `tNext`, so check 3
    // refuses the true condition word before check 4 is asked.
    let stage = stage(1.0);
    let edge = -(TWO_53 + 4.0);
    assert!(!moves(1.0, edge));
    for moved in [edge.next_up(), edge.next_down(), -TWO_53] {
        assert!(moves(1.0, moved), "{moved:e}");
        assert_refused(&stage, &latched(2, 0.5, 0.5, moved, 1000.0), CONDITION_HOLD);
    }
    for t_next in [edge, -TWO_60, f64::MIN] {
        // At a stored time the hold moves, refused; standing at the latch's own time, or at any
        // time the hold cannot move, accepted: the latch a run at such times enters itself.
        for t in [
            -(TWO_53 + 2.0),
            -TWO_53,
            -1e6,
            -1.0,
            -0.0,
            0.0,
            1.0,
            1000.0,
            TWO_53 + 2.0,
        ] {
            assert!(moves(1.0, t), "{t:e}");
            assert_refused(&stage, &latched(2, 0.5, 0.5, t_next, t), FAR_PAST_LATCH);
        }
        for t in [t_next, edge, TWO_53, TWO_53 + 4.0, 1e300] {
            assert!(!moves(1.0, t), "{t:e}");
            // The block's condition for a latched region, under the dwell-expiry rule. At
            // these times every gap is at least a unit of 1 s against a tolerance capped at a
            // quarter of the 1 s hold, so the rule and the exact comparison agree.
            assert_eq!(reference_reached(t, t_next, 1.0, t), t >= t_next);
            if reference_reached(t, t_next, 1.0, t) {
                assert_accepted(&stage, &latched(2, 0.5, 0.5, t_next, t));
            }
        }
    }
}

#[test]
fn the_block_writes_the_refused_class_only_from_a_latch_beyond_the_hold_times_two_to_the_53() {
    // For each hold, a first frame at a negative time the hold cannot move latches (word 6 true,
    // `tNext` that time), and a frame at 0 s, which the hold moves, keeps the latch: the one class
    // check 4 refuses. One step nearer zero the hold moves the first frame's time, nothing
    // latches, and every region is accepted. Every latch time is beyond `hold * 2^53`, and every
    // time beyond `hold * 2^54` latches.
    for (hold, latch, nearer) in [
        // Ties round to the even significand: `-(2^53 + 4)` holds, `-(2^53 + 2)` does not.
        (1.0, -(TWO_53 + 4.0), vec![-(TWO_53 + 2.0), -TWO_53, -1e15]),
        (
            0.5,
            -(TWO_53 / 2.0 + 2.0),
            vec![-(TWO_53 / 2.0 + 1.0), -TWO_53 / 2.0],
        ),
        // 1 ns: no ties; the edge is `2^24` s, about 194 days.
        (
            1e-9,
            (-16_777_216.0_f64).next_down(),
            vec![-16_777_216.0, -1e7],
        ),
        // `2^-30` s: `2^22` s (48.5 days) is moved, since there the hold is one whole ulp; the
        // edge is `2^23 + 2^-28` s, about 97 days.
        (
            1.0 / 1_073_741_824.0,
            -(8_388_608.0 + 1.0 / 268_435_456.0),
            vec![
                -(8_388_608.0 + 1.0 / 536_870_912.0),
                -8_388_608.0,
                -4_194_304.0,
            ],
        ),
        (1e-300, -1.0, vec![-1e-290]),
        (f64::from_bits(1), -1.0, vec![-f64::MIN_POSITIVE]),
    ] {
        let stage = stage(hold);
        let two_53 = hold * TWO_53;
        assert!(!moves(hold, latch) && -latch > two_53, "hold {hold:e}");
        for x in [hold * TWO_53 * 2.0, -(hold * TWO_53 * 2.0), -1e300, 1e300] {
            assert!(!moves(hold, x), "hold {hold:e} at {x:e}");
        }
        let regions = run(&stage, &[latch, latch, 0.0, 1.0]);
        assert_eq!(regions[0][1], latch.to_bits());
        assert_eq!(regions[0][6], 1, "hold {hold:e}");
        assert_accepted(&stage, &regions[0]);
        assert_accepted(&stage, &regions[1]);
        for written in &regions[2..] {
            if moves(hold, f64::from_bits(written[7])) {
                assert_refused(&stage, written, FAR_PAST_LATCH);
            } else {
                assert_accepted(&stage, written);
            }
        }
        for start in nearer {
            assert!(moves(hold, start), "hold {hold:e} at {start:e}");
            let regions = run(&stage, &[start, start, 0.0, 1.0]);
            assert_eq!(regions[0][6], 0, "hold {hold:e} at {start:e}");
            for written in &regions {
                assert_accepted(&stage, written);
            }
        }
    }
}

#[test]
fn the_tie_latch_at_two_to_the_53_stays_accepted_and_its_negative_mirror_is_refused() {
    // Hold 1 s. At `2^53` the sum `2^53 + 1` is a tie, rounded to `2^53`: the first frame there
    // latches. A quiet frame at `2^53 + 2`, which the hold moves, keeps the latch with `tNext`
    // positive: accepted. The hold moves that time once, to `2^53 + 4`, and never again.
    let stage = stage(1.0);
    let regions = run(&stage, &[TWO_53, TWO_53 + 2.0]);
    assert_eq!(regions[0][1], TWO_53.to_bits());
    assert_eq!(regions[1][6], 1);
    assert!(moves(1.0, TWO_53 + 2.0));
    assert_accepted(&stage, &regions[1]);
    let after = TWO_53 + 2.0 + 1.0;
    assert_eq!(after, TWO_53 + 4.0);
    assert!(!moves(1.0, after));
    // The mirror. `-2^53` and `-(2^53 + 2)` are moved, so a run starting there does not latch;
    // `-(2^53 + 4)` latches, a repeated frame there is accepted, and a frame at `-(2^53 + 2)`,
    // which the hold moves, is the refused class.
    for start in [-TWO_53, -(TWO_53 + 2.0)] {
        let regions = run(&stage, &[start, -TWO_53 + 1.0, 0.0]);
        assert_eq!(regions[0][6], 0);
        for written in &regions {
            assert_accepted(&stage, written);
        }
    }
    let regions = run(&stage, &[-(TWO_53 + 4.0), -(TWO_53 + 4.0), -(TWO_53 + 2.0)]);
    assert_eq!(regions[1][6], 1);
    assert_accepted(&stage, &regions[1]);
    assert_refused(&stage, &regions[2], FAR_PAST_LATCH);
}

#[test]
fn a_latch_is_left_only_where_the_upper_threshold_is_above_the_lower() {
    // Latched (word 6 true at a time the hold cannot move), the block fires again only once an
    // input brings the checks to upper false and lower true. From each latched pair of stored
    // checks, a frame at any input keeps the thresholds and the stage and lands on a latched pair
    // again where the upper threshold is not above the lower: stage 0, the top stage, and the
    // state before the first firing. So no input sequence ever moves `y` there.
    let n3 = IntegerStage { n: 3, ..stage(1.0) };
    let third = threshold(2, 3);
    let inputs = (-300..=500).map(|k| f64::from(k) / 200.0).chain([
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
    ]);
    let t = TWO_60;
    for (stage, y, upper, lower) in [
        (stage(1.0), 0, 0.0, 0.5),
        (stage(1.0), 0, 0.0, 0.0),
        (stage(1.0), 2, 0.5, 0.5),
        (n3, 0, 0.0, threshold(3, 3)),
        (n3, 3, threshold(3, 3), threshold(3, 3)),
    ] {
        for (check_upper, check_lower) in [(1, 1), (1, 0), (0, 0)] {
            for u in inputs.clone() {
                let mut region = latched(y, upper, lower, t, t);
                (region[4], region[5]) = (check_upper, check_lower);
                assert_accepted(&stage, &region);
                assert_eq!(tick(&stage, &mut region, t + 256.0, u), y, "{u:e}");
                assert_eq!(region[2..4], latched(y, upper, lower, t, t)[2..4]);
                assert_ne!((region[4], region[5]), (0, 1), "{y} {u:e}");
                assert_eq!(region[6], 1);
            }
        }
    }
    // At stage 1 of 3, upper `1/3` above lower `0`: an input in the band drops the condition,
    // and the next one past the upper threshold fires.
    let mut region = latched(1, third, 0.0, t, t);
    assert_accepted(&n3, &region);
    assert_eq!(tick(&n3, &mut region, t + 256.0, 0.1), 1);
    assert_eq!((region[4], region[5], region[6]), (0, 1, 0));
    assert_eq!(tick(&n3, &mut region, t + 512.0, 2.0), 3);
}

#[test]
fn signed_zeros_a_latch_at_its_own_time_and_holds_that_are_not_positive_are_not_this_check() {
    let one = stage(1.0);
    // `tNext` of either zero: the hold moves it, so check 3 refuses first (`-0.0 < 0` is false
    // in any case).
    for t_next in [-0.0, 0.0] {
        assert_refused(&one, &latched(2, 0.5, 0.5, t_next, 1000.0), CONDITION_HOLD);
    }
    // `tNext` equal to the stored time: the hold moves neither or both, so check 3 decides.
    assert_accepted(&one, &latched(2, 0.5, 0.5, -TWO_60, -TWO_60));
    assert_refused(
        &one,
        &latched(2, 0.5, 0.5, -1000.0, -1000.0),
        CONDITION_HOLD,
    );
    // A run that latched far in the past and stands at a negative time the hold moves.
    let regions = run(&one, &[-TWO_60, -1e6]);
    assert_refused(&one, &regions[1], FAR_PAST_LATCH);
    // A hold of 0 latches at every time, and a negative hold (a blob or a direct construction)
    // is not asked: both accepted.
    for hold in [0.0, -0.0, -1.0, -3600.0] {
        let stage = stage(hold);
        for t_next in [f64::MIN, -TWO_60, -5000.0] {
            assert_accepted(&stage, &latched(2, 0.5, 0.5, t_next, 1000.0));
        }
    }
}

#[test]
fn a_negative_hold_that_overflows_writes_a_next_event_time_the_contract_refuses() {
    // The one other region the block writes and the contract refuses, at a hold no load path
    // admits but a blob executes: `-f64::MAX` from a frame at `-1e300` sums to `-inf`.
    let stage = stage(f64::MIN);
    let regions = run(&stage, &[-1e300]);
    assert_eq!(regions[0][1], f64::NEG_INFINITY.to_bits());
    assert_refused(&stage, &regions[0], "finite or positive infinity");
    // From time 0 the same hold sums to `-f64::MAX`, which passes.
    assert_accepted(&stage, &run(&stage, &[0.0])[0]);
}
