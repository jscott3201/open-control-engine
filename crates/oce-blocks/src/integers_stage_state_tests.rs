//! `CDL.Integers.Stage`'s state contract (`state_contract_stage.rs`;
//! `docs/design/stage-settled-state.md`, section 5) over its domain: the condition equality, the
//! condition word against the hold, `tNext` against the hold, and the stage against its
//! thresholds, each refused one step past its boundary and accepted on it; the genuine
//! regions refused by ruling; the development snapshots the contract exists to
//! refuse; and what it still cannot see. Check 4 is `integers_stage_state_latch_tests.rs`; the
//! closure and liveness properties are `integers_stage_state_closure_tests.rs`.

use super::{Block, IntegerStage};
use crate::dwell_tests::reference_reached;
use crate::integers_stage::threshold;
use crate::integers_stage_tests::{init_region, tick};
use crate::tests::clocked_region::Region;

/// A one-frame-hold `Stage` after a firing frame at 1 s: `y = 2`, `tNext = 2 s`, both
/// thresholds 0.5, checks `true`, `true`, condition `false`.
pub(crate) fn after_a_firing() -> (IntegerStage, Region) {
    let stage = IntegerStage {
        n: 2,
        hold_duration: 1.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut region = init_region(&stage);
    tick(&stage, &mut region, 0.0, 0.0);
    tick(&stage, &mut region, 1.0, 0.6);
    let half = 0.5_f64.to_bits();
    assert_eq!(
        region,
        Region::after(vec![2, 2.0_f64.to_bits(), half, half, 1, 1, 0], 1.0)
    );
    (stage, region)
}

/// The refusal of `region` at its own time (the time of its last frame), which must name
/// `rule`.
pub(crate) fn assert_refused(stage: &IntegerStage, region: &Region, rule: &str) {
    let t = region.time();
    match stage.validate_state(region, t, t) {
        Err(error) => assert!(error.contains(rule), "{region:?}: {error}"),
        Ok(()) => panic!("{stage:?} accepted {region:?}, which breaks: {rule}"),
    }
}

pub(crate) fn assert_accepted(stage: &IntegerStage, region: &Region) {
    let t = region.time();
    stage
        .validate_state(region, t, t)
        .unwrap_or_else(|error| panic!("{stage:?} refused {region:?}: {error}"));
}

/// The thresholds a firing assigns with stage `y` in `1..=n`: `(thr(y + 1), thr(y))`, and
/// `(thr(n), thr(n))` at the top stage.
pub(crate) fn assigned(y: i64, n: i64) -> (f64, f64) {
    let above = if y == n { n } else { y + 1 };
    (threshold(above, n), threshold(y, n))
}

pub(crate) const CONDITION_EQUALITY: &str = "differs from the condition of its time";
pub(crate) const CONDITION_HOLD: &str = "true where the hold moves the next-event time";
pub(crate) const NEXT_EVENT_BOUND: &str = "more than one hold after the previous time";
pub(crate) const STAGE_RANGE: &str = "neither pre_y_start nor a stage in 0..=n";
pub(crate) const STAGE_THRESHOLDS: &str = "thresholds are not the ones the block assigns";
pub(crate) const LATCH: &str = "positive hold cannot advance the next-event time";

/// Independent rounding witness: compare twice the duration to the upward spacing.
/// A midpoint stays put exactly when the stored significand's low bit is even.
pub(crate) fn moves(hold: f64, x: f64) -> bool {
    let spacing = if x == f64::MAX {
        x - x.next_down()
    } else {
        x.next_up() - x
    };
    2.0 * hold > spacing || (2.0 * hold == spacing && x.to_bits() & 1 != 0)
}

pub(crate) fn assert_live_state(stage: &IntegerStage, region: &Region) {
    if stage.hold_duration > 0.0 && region[6] == 1 {
        let deadline = f64::from_bits(region[1]);
        assert!(deadline.is_finite() && !moves(stage.hold_duration, deadline));
        assert_refused(stage, region, LATCH);
    } else {
        assert_accepted(stage, region);
    }
}

#[test]
fn the_condition_and_next_event_words_are_accepted_exactly_where_the_contract_allows() {
    // Words 1, 4, 5 and 6 over their domain at 1 s, at a hold of 0 and of one frame. Accepted
    // exactly where the domains, the equality, the condition word against the hold and `tNext`
    // against the hold all allow it.
    let (stage, base) = after_a_firing();
    let t = 1.0_f64;
    let words = [0, 1, 2, u64::MAX];
    let next_event_times = [
        f64::NEG_INFINITY,
        -1.0,
        0.0,
        t.next_down(),
        t,
        t.next_up(),
        2.0,
        f64::MAX,
        f64::INFINITY,
        f64::NAN,
    ];
    // At hold 0: the four times at or before 1 s, each Boolean pair with its one condition word.
    // At hold 1: those four with the one pair whose condition is false (word 6 true needs a hold
    // that cannot move `tNext`); the time one unit after 1 s, which is inside the tolerance of
    // the dwell-expiry rule (issue #883) and so has expired, with that one pair too; and 2 s,
    // within the hold and not expired, with all four.
    for (hold_duration, expected_count) in [(0.0, 4 * 4), (1.0, 4 + 1 + 4)] {
        let stage = IntegerStage {
            hold_duration,
            ..stage
        };
        let mut accepted = 0;
        for t_next in next_event_times {
            for check_upper in words {
                for check_lower in words {
                    for condition in words {
                        let mut region = base.clone();
                        region[1] = t_next.to_bits();
                        region[4] = check_upper;
                        region[5] = check_lower;
                        region[6] = condition;
                        let canonical = [check_upper, check_lower, condition]
                            .iter()
                            .all(|word| *word <= 1);
                        let time_word = !t_next.is_nan() && t_next != f64::NEG_INFINITY;
                        let expired = reference_reached(t, t_next, hold_duration, t);
                        let settled = expired && (check_upper == 1 || check_lower == 0);
                        let equality = (condition == 1) == settled;
                        let latch = condition != 1 || hold_duration <= 0.0;
                        let bound = t_next <= t + hold_duration;
                        let expected = canonical && time_word && equality && latch && bound;
                        let verdict = stage.validate_state(&region, t, t);
                        assert_eq!(
                            verdict.is_ok(),
                            expected,
                            "hold {hold_duration} tNext {t_next:e} words {check_upper} \
                             {check_lower} {condition}: {verdict:?}"
                        );
                        if let Err(error) = verdict {
                            assert!(!error.is_empty());
                        }
                        accepted += usize::from(expected);
                    }
                }
            }
        }
        assert_eq!(accepted, expected_count, "hold {hold_duration}");
    }
}

/// Check 2 under the dwell-expiry rule (issue #883, `docs/design/dwell-expiry-tolerance.md`,
/// section 5): a stored time inside the tolerance before `tNext` has expired, so the condition
/// word must say so. A 0.7.0 development build before the rule compared exactly and stored the
/// word false there; that snapshot is refused. The block itself never stands there with the
/// checks open: it fires, and re-arms.
#[test]
fn a_stored_time_inside_the_expiry_tolerance_must_carry_the_expired_condition() {
    let (stage, base) = after_a_firing();
    let inside = 1.0_f64.next_up();
    let mut exact_build = base.clone();
    exact_build[1] = inside.to_bits();
    assert_refused(&stage, &exact_build, CONDITION_EQUALITY);
    // Nor can the word be true there: the hold moves that `tNext`.
    let mut claimed = exact_build.clone();
    claimed[6] = 1;
    assert_refused(&stage, &claimed, CONDITION_HOLD);
    // With the checks closed (upper false, lower true) the condition is false whatever the
    // time, and the region passes.
    let mut closed = exact_build.clone();
    (closed[4], closed[5]) = (0, 1);
    assert_accepted(&stage, &closed);
    // Outside the tolerance (1e-9 s for this 1 s hold, plus four units) nothing has expired,
    // and the false word is the right one.
    for outside in [1.0 + 2e-9, 1.5, 2.0] {
        let mut waiting = base.clone();
        waiting[1] = f64::to_bits(outside);
        assert_accepted(&stage, &waiting);
    }
    // The edge, to the unit: four units and 1e-9 of the hold.
    let tolerance = 1e-9 + 4.0 * f64::EPSILON;
    let mut refused = 0;
    let mut accepted = 0;
    let mut t_next = 1.0_f64 + 1e-9;
    for _ in 0..12 {
        let mut region = base.clone();
        region[1] = t_next.to_bits();
        if t_next - 1.0 <= tolerance {
            assert_refused(&stage, &region, CONDITION_EQUALITY);
            refused += 1;
        } else {
            assert_accepted(&stage, &region);
            accepted += 1;
        }
        t_next = t_next.next_up();
    }
    assert!(refused >= 2 && accepted >= 2, "{refused} {accepted}");
}

#[test]
fn the_condition_word_of_the_meaning_before_the_settled_rule_is_refused_after_a_firing() {
    // The single evaluation stored the condition it fired on, true, while `tNext` was already
    // the next hold's end: word 6 true with word 7 before word 1. Only that meaning writes it.
    let (stage, mut region) = after_a_firing();
    region[6] = 1;
    assert_refused(&stage, &region, CONDITION_EQUALITY);
}

/// OpenModelica pilot trace `alternate` (`n = 2`), one sample a second.
const ALTERNATE: [f64; 20] = [
    0.0, 0.2, 0.6, 0.2, 0.6, 0.2, 0.6, 0.6, 0.2, 0.2, 0.0, 0.6, 0.0, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6,
    0.6,
];

#[test]
fn a_development_snapshot_left_with_its_condition_true_after_the_hold_is_refused() {
    // The words a 0.7.0 development build made before issue #874's build stored after frame 5
    // of `alternate` at a 1 s hold: it fired to 2 at 4 s and never saw its condition fall, so
    // word 6 is still true once `tNext` (5 s) is reached. The equality holds (5 >= 5 and word 5
    // false), but a hold of 1 s moves `tNext`, and this build never stores word 6 true there.
    let stage = IntegerStage {
        n: 2,
        hold_duration: 1.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let half = 0.5_f64.to_bits();
    let captured = Region::after(vec![2, 5.0_f64.to_bits(), half, half, 0, 0, 1], 5.0);
    assert_refused(&stage, &captured, CONDITION_HOLD);
    // The other shape that build wrote, after frame 2 of the same run: refused the same way.
    let after_frame_two = Region::after(vec![1, 2.0_f64.to_bits(), half, 0, 1, 1, 1], 2.0);
    assert_refused(&stage, &after_frame_two, CONDITION_HOLD);
    // What the refusal prevents. From the start, this build follows the input after frame 5
    // and never stores word 6 true.
    let mut region = init_region(&stage);
    let mut from_start = Vec::new();
    for (frame, u) in ALTERNATE.iter().enumerate() {
        from_start.push(tick(&stage, &mut region, frame as f64, *u));
        assert_eq!(region[6], 0, "frame {frame}");
    }
    assert_eq!(
        from_start,
        [0, 1, 2, 1, 2, 1, 2, 2, 1, 1, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2]
    );
    // Run from the captured words without the contract, the condition never rises again, so
    // `y` stays at 2.
    let mut region = captured.clone();
    for (frame, u) in ALTERNATE.iter().enumerate().skip(6) {
        assert_eq!(
            tick(&stage, &mut region, frame as f64, *u),
            2,
            "frame {frame}"
        );
        assert_eq!(region[6], 1, "frame {frame}");
    }
}

/// A frame of 2^-943, the smallest power of two that a hold of `1e-300` cannot move.
const TINY_HOLD_FLOOR: f64 = f64::from_bits(80 << 52);

#[test]
fn a_true_condition_distinguishes_a_latch_from_an_impossible_deadline() {
    // Word 6 true at the top stage of `n = 2` with both checks true and the previous time at
    // `tNext`: the
    // equality and the bound hold, so only the condition word's own check decides. For each
    // hold, the first `tNext` it cannot move and the one an ulp below, which it moves.
    let region = |t: f64| -> Region {
        let half = 0.5_f64.to_bits();
        Region::after(vec![2, t.to_bits(), half, half, 1, 1, 1], t)
    };
    let two_53 = 9_007_199_254_740_992.0_f64;
    let two_52 = 4_503_599_627_370_496.0_f64;
    for (hold_duration, unmoved) in [
        // 2^53 + 1 is halfway to 2^53 + 2 and rounds to even, 2^53; 2^53 - 1 + 1 is exact.
        (1.0, two_53),
        (0.5, two_52),
        (1e-300, TINY_HOLD_FLOOR),
    ] {
        let moved = unmoved.next_down();
        assert_eq!(unmoved + hold_duration, unmoved, "hold {hold_duration:e}");
        assert_ne!(moved + hold_duration, moved, "hold {hold_duration:e}");
        let stage = IntegerStage {
            n: 2,
            hold_duration,
            h: 0.01,
            pre_y_start: 0,
        };
        assert_refused(&stage, &region(unmoved), LATCH);
        assert_refused(&stage, &region(moved), CONDITION_HOLD);
    }
    // A hold of `1e-300` cannot move a `tNext` of ordinary size, and moves 0.
    let tiny = IntegerStage {
        n: 2,
        hold_duration: 1e-300,
        h: 0.01,
        pre_y_start: 0,
    };
    assert_refused(&tiny, &region(1.0), LATCH);
    assert_refused(&tiny, &region(-1.0), LATCH);
    assert_refused(&tiny, &region(0.0), CONDITION_HOLD);
    // A hold of 0 never moves `tNext`, so the latch is accepted at every time.
    let zero = IntegerStage {
        n: 2,
        hold_duration: 0.0,
        h: 0.01,
        pre_y_start: 0,
    };
    for t in [0.0, -0.0, 1.0, -5.0, 4.0e307, f64::MIN_POSITIVE] {
        assert_accepted(&zero, &region(t));
    }
}

#[test]
fn a_next_event_time_is_accepted_up_to_one_hold_after_the_stored_time() {
    // Stage 1 of `n = 2` with checks inside its band: the condition is false at any `tNext`.
    let region = |t_next: f64, t: f64| -> Region {
        Region::after(vec![1, t_next.to_bits(), 0.5_f64.to_bits(), 0, 0, 1, 0], t)
    };
    for (hold_duration, t) in [
        (3.0, 3.0),
        (0.0, 3.0),
        (1e-300, 0.0),
        (1e-300, 1.0),
        (1.0, -5.0),
        // Near the frame driver's time limit, `f64::MAX / 4`, in both directions.
        (1.0, 4.0e307),
        (1.0, -4.0e307),
        (1e300, 4.0e307),
    ] {
        let stage = IntegerStage {
            n: 2,
            hold_duration,
            h: 0.01,
            pre_y_start: 0,
        };
        let bound = t + hold_duration;
        assert!(bound.is_finite());
        for accepted in [bound, bound.next_down(), t, f64::MIN] {
            assert_accepted(&stage, &region(accepted, t));
        }
        for refused in [bound.next_up(), f64::MAX, f64::INFINITY] {
            assert_refused(&stage, &region(refused, t), NEXT_EVENT_BOUND);
        }
    }
    // Where the bound itself rounds to `+inf`, every `tNext` is within it, and the block
    // stores `+inf` there itself: a hold of `f64::MAX` from 4e307 s, then a quiet frame.
    let unbounded = IntegerStage {
        n: 2,
        hold_duration: f64::MAX,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut written = init_region(&unbounded);
    tick(&unbounded, &mut written, 4.0e307, 0.3);
    assert_eq!(written[1], f64::INFINITY.to_bits());
    assert_accepted(&unbounded, &written);
    tick(&unbounded, &mut written, 4.1e307, 0.9);
    assert_eq!(written[1], f64::INFINITY.to_bits());
    assert_accepted(&unbounded, &written);
    assert_accepted(&unbounded, &region(f64::INFINITY, 4.0e307));
    assert_eq!(written[6], 0);
    written[6] = 1;
    assert_refused(&unbounded, &written, CONDITION_EQUALITY);
    written[1] = f64::NEG_INFINITY.to_bits();
    assert_refused(&unbounded, &written, "finite or positive infinity");
    written[1] = f64::NAN.to_bits();
    assert_refused(&unbounded, &written, "finite or positive infinity");
}

#[test]
fn a_next_event_time_past_one_hold_or_a_stage_out_of_range_is_refused() {
    // A 3 s hold fires to stage 1 at 3 s (`tNext = 6 s`, checks false and true, condition
    // false). Each edit below freezes `y` when run without the contract; each is refused.
    let stage = IntegerStage {
        n: 2,
        hold_duration: 3.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut base = init_region(&stage);
    tick(&stage, &mut base, 0.0, 0.3);
    assert_eq!(tick(&stage, &mut base, 3.0, 0.3), 1);
    assert_eq!(base[1], 6.0_f64.to_bits());
    assert_eq!(base[4..7], [0, 1, 0]);
    assert_accepted(&stage, &base);
    let later = [(4.0, 0.6), (5.0, 0.0), (6.0, 1.0), (9.0, 0.6), (1e6, 0.0)];
    let outputs = |mut region: Region| -> Vec<i64> {
        later
            .iter()
            .map(|(t, u)| tick(&stage, &mut region, *t, *u))
            .collect()
    };
    assert_eq!(outputs(base.clone()), [1, 1, 2, 2, 1]);
    // `tNext` at `+inf` or far in the future: the block never fires again.
    for t_next in [f64::INFINITY, f64::MAX, 1e12, 6.0_f64.next_up()] {
        let mut late = base.clone();
        late[1] = t_next.to_bits();
        assert_refused(&stage, &late, NEXT_EVENT_BOUND);
    }
    let mut frozen = base.clone();
    frozen[1] = f64::INFINITY.to_bits();
    assert_eq!(outputs(frozen), [1; 5]);
    // A stage out of range is emitted until the next firing, for good with `tNext` frozen.
    for y in [-7_i64, 3, i64::MIN, i64::MAX] {
        let mut out_of_range = base.clone();
        out_of_range[0] = y.cast_unsigned();
        assert_refused(&stage, &out_of_range, STAGE_RANGE);
        out_of_range[1] = f64::INFINITY.to_bits();
        assert_eq!(outputs(out_of_range), [y; 5]);
    }
}

#[test]
fn a_next_event_time_in_the_past_is_accepted_because_a_run_that_started_earlier_writes_it() {
    // `tNext` set back to the firing's own time (3 s) lets the next frame fire 1 s after the
    // last change where the hold is 3 s. A run of the same block that started at -3 s fired to
    // stage 1 at 0 s and writes exactly these words at 3 s, so no contract that reads only the
    // words and the parameters can refuse them.
    let stage = IntegerStage {
        n: 2,
        hold_duration: 3.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut hurried = init_region(&stage);
    tick(&stage, &mut hurried, 0.0, 0.3);
    tick(&stage, &mut hurried, 3.0, 0.3);
    hurried[1] = 3.0_f64.to_bits();
    let mut earlier = init_region(&stage);
    for (t, u) in [(-3.0, 0.3), (0.0, 0.3), (3.0, 0.3)] {
        tick(&stage, &mut earlier, t, u);
    }
    assert_eq!(earlier, hurried);
    assert_accepted(&stage, &hurried);
    let later = [(4.0, 0.6), (5.0, 0.0), (6.0, 1.0), (9.0, 0.6), (1e6, 0.0)];
    let outputs: Vec<i64> = later
        .iter()
        .map(|(t, u)| tick(&stage, &mut hurried, *t, *u))
        .collect();
    assert_eq!(outputs, [2, 2, 2, 2, 1]);
}

#[test]
fn a_stage_word_is_accepted_only_as_pre_y_start_or_with_the_thresholds_it_is_assigned() {
    for n in [1_i64, 2, 4] {
        for pre_y_start in [-1, 0, 2, n + 1] {
            let stage = IntegerStage {
                n,
                hold_duration: 1.0,
                h: 0.02 / n as f64,
                pre_y_start,
            };
            // A quiet state at 1 s with `tNext` reached and the checks inside the band.
            let region = |y: i64, upper: f64, lower: f64| -> Region {
                let one = 1.0_f64.to_bits();
                let (upper, lower) = (upper.to_bits(), lower.to_bits());
                Region::after(vec![y.cast_unsigned(), one, upper, lower, 0, 1, 0], 1.0)
            };
            // Before the first firing: `pre_y_start` with both thresholds `+0`, in range or not.
            assert_accepted(&stage, &region(pre_y_start, 0.0, 0.0));
            // Each stage with the thresholds a firing assigns it, and nothing an ulp away.
            for y in 1..=n {
                let (upper, lower) = assigned(y, n);
                assert_accepted(&stage, &region(y, upper, lower));
                for (u, l) in [
                    (upper.next_up(), lower),
                    (upper.next_down(), lower),
                    (upper, lower.next_up()),
                    (upper, lower.next_down()),
                    (-upper, lower),
                    (lower, upper),
                ] {
                    if (u, l) == (upper, lower) || (y == pre_y_start && (u, l) == (0.0, 0.0)) {
                        continue;
                    }
                    assert_refused(&stage, &region(y, u, l), STAGE_THRESHOLDS);
                }
            }
            // Stage 0: the upper threshold `thr(1) = +0` and the lower one any stage's.
            for k in 1..=n {
                let lower = threshold(k, n);
                assert_accepted(&stage, &region(0, 0.0, lower));
                for refused in [lower.next_up(), lower.next_down()] {
                    assert_refused(&stage, &region(0, 0.0, refused), STAGE_THRESHOLDS);
                }
                assert_refused(&stage, &region(0, -0.0, lower), STAGE_THRESHOLDS);
                assert_refused(&stage, &region(0, 1.0 / n as f64, lower), STAGE_THRESHOLDS);
            }
            assert_refused(&stage, &region(0, 0.0, -0.0), STAGE_THRESHOLDS);
            // Outside `0..=n`, only `pre_y_start` with its initial thresholds (at `n = 1` the
            // top stage's thresholds are those too, so a threshold no stage has stands in).
            for y in [-1, n + 1, i64::MIN, i64::MAX] {
                if y == pre_y_start {
                    assert_refused(&stage, &region(y, 1.0, 0.0), STAGE_RANGE);
                } else {
                    assert_refused(&stage, &region(y, 0.0, 0.0), STAGE_RANGE);
                }
            }
        }
    }
}

#[test]
fn thresholds_far_apart_would_freeze_the_stage_and_are_refused() {
    let stage = IntegerStage {
        n: 2,
        hold_duration: 1.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let one = 1.0_f64.to_bits();
    let apart = Region::after(
        vec![1, one, 1e300_f64.to_bits(), (-1e300_f64).to_bits(), 0, 1, 0],
        1.0,
    );
    assert_refused(&stage, &apart, STAGE_THRESHOLDS);
    let inputs = [0.0, 0.9, -0.5, 1.0, 0.6, 0.0];
    let outputs = |mut region: Region| -> Vec<i64> {
        inputs
            .iter()
            .enumerate()
            .map(|(frame, u)| tick(&stage, &mut region, 2.0 + frame as f64, *u))
            .collect()
    };
    // Run without the contract, no finite input makes the condition true: `y` stays 1.
    assert_eq!(outputs(apart.clone()), [1; 6]);
    // With the thresholds stage 1 is assigned, the same input moves the stage.
    let mut assigned_words = apart;
    (assigned_words[2], assigned_words[3]) = (0.5_f64.to_bits(), 0);
    assert_accepted(&stage, &assigned_words);
    assert_eq!(outputs(assigned_words.clone()), [1, 2, 0, 2, 2, 1]);
}

#[test]
fn huge_stage_counts_are_judged_by_a_bounded_search() {
    // Near `2^53` the thresholds stop being distinct; at `i64::MAX` most coincide and the top
    // one is 1.0. The membership test of a lower threshold is a binary search, at most 63 steps.
    for n in [i64::MAX, i64::MAX - 1, (1 << 53) + 1, 1 << 53] {
        let stage = IntegerStage {
            n,
            hold_duration: 1.0,
            h: 0.02 / n as f64,
            pre_y_start: 0,
        };
        let one = 1.0_f64.to_bits();
        let region = |y: i64, upper: f64, lower: f64| -> Region {
            Region::after(
                vec![
                    y.cast_unsigned(),
                    one,
                    upper.to_bits(),
                    lower.to_bits(),
                    0,
                    1,
                    0,
                ],
                1.0,
            )
        };
        for y in [1, 2, n / 2, n - 1, n] {
            let (upper, lower) = assigned(y, n);
            assert_accepted(&stage, &region(y, upper, lower));
        }
        let top = threshold(n, n);
        for lower in [0.0, threshold(2, n), threshold(n / 2, n), top] {
            assert_accepted(&stage, &region(0, 0.0, lower));
        }
        for lower in [top.next_up(), -f64::MIN_POSITIVE, -0.0, 2.0] {
            assert_refused(&stage, &region(0, 0.0, lower), STAGE_THRESHOLDS);
        }
    }
}

#[test]
fn the_validator_cannot_see_an_upper_check_under_a_false_lower_check_or_a_wrong_stage_in_range() {
    // Neither the input nor the time of the last firing is stored. A region that differs from
    // one a run writes only in these ways is accepted: word 4 flipped while word 5 is false (the
    // condition is then `t >= tNext` whatever word 4 holds); another stage in range with the
    // thresholds it is assigned; and stage 0 with another stage's lower threshold (a NaN sample
    // after stage 2 leaves it so).
    let (stage, base) = after_a_firing();
    let mut edits: Vec<Region> = Vec::new();
    for check_upper in [0, 1] {
        let mut region = base.clone();
        region[4] = check_upper;
        region[5] = 0;
        edits.push(region);
    }
    let mut stage_one = base.clone();
    (stage_one[0], stage_one[3]) = (1, 0);
    edits.push(stage_one);
    let mut stage_zero = base.clone();
    (stage_zero[0], stage_zero[2]) = (0, 0);
    edits.push(stage_zero);
    for region in edits {
        assert_accepted(&stage, &region);
    }
}

#[test]
fn a_run_with_a_positive_hysteresis_writes_an_upper_check_under_a_false_lower_check() {
    // Why words 4 and 5 are not held to the thresholds: the one pair a band argument might
    // refuse, `checkUpper` true with `checkLower` false, is written with `h = 0.01`. A firing to
    // stage 0 keeps the lower threshold it found (0.5 here, from stage 2) and assigns an upper
    // threshold of 0, so a sample between them within the hold stores that pair.
    let (stage, mut region) = after_a_firing();
    assert_eq!(tick(&stage, &mut region, 2.0, -0.5), 0);
    let (zero, half) = (0.0_f64.to_bits(), 0.5_f64.to_bits());
    assert_eq!(
        region,
        Region::after(vec![0, 3.0_f64.to_bits(), zero, half, 0, 0, 0], 2.0)
    );
    assert_eq!(tick(&stage, &mut region, 2.5, 0.2), 0);
    assert_eq!(
        region,
        Region::after(vec![0, 3.0_f64.to_bits(), zero, half, 1, 0, 0], 2.5)
    );
    assert_accepted(&stage, &region);
    // At the end of the hold it fires to the input's stage, as a run from the start does.
    assert_eq!(tick(&stage, &mut region, 3.0, 0.2), 1);
    assert_accepted(&stage, &region);
}

#[test]
fn only_positive_hold_latches_fail_capture_across_firing_and_quiet_frames() {
    // Holds at, under and over the frame period, a zero hold and one too small to move the
    // clock, `pre_y_start` in and out of range, and the latches (the seeded sweep in
    // `integers_stage_settled_tests.rs` checks every frame of every trace as well).
    let inputs = [
        0.0,
        0.6,
        0.2,
        0.6,
        -0.1,
        0.8,
        0.8,
        0.3,
        1.0,
        0.0,
        f64::NAN,
        0.6,
    ];
    for hold_duration in [0.0, 1e-300, 0.3, 1.0, 1.5, 2.0] {
        for pre_y_start in [-1, 0, 1, 2, 3] {
            let stage = IntegerStage {
                n: 2,
                hold_duration,
                h: 0.01,
                pre_y_start,
            };
            let mut region = init_region(&stage);
            for (frame, u) in inputs.iter().enumerate() {
                let t = frame as f64;
                tick(&stage, &mut region, t, *u);
                assert_live_state(&stage, &region);
            }
        }
    }
}

#[test]
fn a_negative_hold_writes_a_true_condition_the_contract_accepts() {
    // Only a blob (whose parameters execute as written) or a direct construction holds a
    // negative hold. Its first frame stores word 6 true with `tNext + holdDuration != tNext`;
    // the condition word's check asks nothing at a hold that is not positive, so the block's
    // own regions still pass.
    let stage = IntegerStage {
        n: 2,
        hold_duration: -1.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut region = init_region(&stage);
    let mut latched = 0;
    for (frame, u) in [0.6, 0.6, 0.2, 0.0, 0.9].iter().enumerate() {
        let t = frame as f64;
        tick(&stage, &mut region, t, *u);
        assert_accepted(&stage, &region);
        let t_next = f64::from_bits(region[1]);
        latched += usize::from(region[6] == 1 && t_next + stage.hold_duration != t_next);
    }
    assert!(latched > 0);
}
