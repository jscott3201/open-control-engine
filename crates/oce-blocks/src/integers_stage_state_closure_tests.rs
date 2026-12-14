//! Replay the original seeded draw, including live runs from formerly accepted images.
//! A separate classifier fixes the draw and checks the exact lost partition (#1051).

use super::{Block, IntegerStage};
use crate::dwell_tests::reference_reached;
use crate::integers_stage::threshold;
use crate::integers_stage_settled_tests::{Rng, sample};
use crate::integers_stage_state_tests::{LATCH, assigned, moves};
use crate::integers_stage_tests::tick;

const TWO_53: f64 = 9_007_199_254_740_992.0;
const TWO_60: f64 = 1_152_921_504_606_846_976.0;

/// A region drawn near the contract's boundaries for `stage` at time `t`: each word from the
/// values a run writes, the values one step past them, and a few far away.
fn drawn_region(rng: &mut Rng, stage: &IntegerStage, t: f64) -> Vec<u64> {
    let n = stage.n;
    let hold = stage.hold_duration;
    let y = rng.pick(&[stage.pre_y_start, -1, 0, 1, n / 2, n, n.wrapping_add(1)]);
    let (upper, lower) = match rng.next() % 4 {
        0 => (0.0, 0.0),
        1 if (1..=n).contains(&y) => assigned(y, n),
        2 => (0.0, threshold(rng.pick(&[1, 2, n]).min(n), n)),
        _ => {
            let (upper, lower) = assigned(rng.pick(&[1, n]), n);
            (upper, rng.pick(&[lower, lower.next_up(), -0.0, upper]))
        }
    };
    let bound = t + hold;
    let t_next = rng.pick(&[
        bound,
        bound.next_down(),
        bound.next_up(),
        t,
        t.next_up(),
        t - 1.0,
        t - hold,
        f64::INFINITY,
        -1e300,
    ]);
    let (check_upper, check_lower) = (rng.next() % 2, rng.next() % 2);
    // Word 6 as check 2 derives it, under the dwell-expiry rule (issue #883): a draw one unit
    // after the stored time is inside the tolerance of an ordinary hold.
    let expired = reference_reached(t, t_next, hold, t);
    let condition = expired && (check_upper == 1 || check_lower == 0);
    let condition = u64::from(condition) ^ u64::from(rng.next().is_multiple_of(8));
    vec![
        y.cast_unsigned(),
        t_next.to_bits(),
        upper.to_bits(),
        lower.to_bits(),
        check_upper,
        check_lower,
        condition,
        t.to_bits(),
    ]
}

/// The former check 4, with movement decided from spacing rather than addition.
fn far_past_latch(stage: &IntegerStage, region: &[u64]) -> bool {
    let hold = stage.hold_duration;
    let (t_next, t) = (f64::from_bits(region[1]), f64::from_bits(region[7]));
    region[6] == 1 && hold > 0.0 && t_next < 0.0 && t_next < t && moves(hold, t)
}

/// Independent old admission for this draw. Times and Booleans are canonical by
/// construction. For y=0 the generator only offers thresholds 1, 2 and n and
/// their decoys (negative zero or one unit above zero or the last threshold).
fn formerly_admitted(stage: &IntegerStage, r: &[u64]) -> bool {
    let n = stage.n;
    let y = r[0].cast_signed();
    let thr = |k: i64| ((k - 1) as f64 / n as f64).to_bits();
    let pair = (r[2], r[3]);
    let shape = (y == stage.pre_y_start && pair == (0, 0))
        || (y == 0 && r[2] == 0 && [thr(1), thr(2.min(n)), thr(n)].contains(&r[3]))
        || ((1..=n).contains(&y) && pair == (thr(y.saturating_add(1).min(n)), thr(y)));
    let t = f64::from_bits(r[7]);
    let deadline = f64::from_bits(r[1]);
    let d = stage.hold_duration;
    let condition = (r[4] != 0 || r[5] == 0) && reference_reached(t, deadline, d, t);
    shape
        && deadline <= t + d
        && condition == (r[6] != 0)
        && (!condition || d <= 0.0 || !moves(d, deadline))
        && !far_past_latch(stage, r)
}

/// What one frame one hold after an accepted `region` does, where the hold moves its stored
/// time to a finite time: `Some(true)` if it fires (`y` moves), `Some(false)` if not, `None`
/// where the liveness argument asks nothing (a hold that is not positive, or one that cannot
/// move the stored time, or a sum that is not finite). The input is 2, or -1 at stage `N`,
/// which makes the condition true from any check words (`state_contract_stage.rs`, Liveness).
fn fires_one_hold_later(stage: &IntegerStage, region: &[u64]) -> Option<bool> {
    let hold = stage.hold_duration;
    let t = f64::from_bits(region[7]);
    let later = t + hold;
    if hold.is_nan() || hold <= 0.0 || !moves(hold, t) || !later.is_finite() {
        return None;
    }
    let y = region[0].cast_signed();
    let u = if y == stage.n.max(1) { -1.0 } else { 2.0 };
    let mut probe = region.to_vec();
    Some(tick(stage, &mut probe, later, u) != y)
}

/// Counts over the draw.
#[derive(Debug, Default, PartialEq)]
struct Tally {
    accepted: usize,
    refused: usize,
    ticked: usize,
    far_past_latch: usize,
    fired: usize,
    tie_latch: usize,
}

impl Tally {
    /// Run the liveness probe on an accepted `region`: it fires, or it is the tie latch.
    fn probe(&mut self, stage: &IntegerStage, region: &[u64]) {
        let Some(fired) = fires_one_hold_later(stage, region) else {
            return;
        };
        if region[6] == 0 {
            assert!(fired, "{stage:?} {region:?} does not fire one hold later");
            self.fired += 1;
            return;
        }
        // Word 6 true at a hold that moves the stored time: only the tie latch, a positive
        // `tNext` the hold cannot move, and a stored time it moves once, to one it cannot.
        let hold = stage.hold_duration;
        let (t_next, later) = (f64::from_bits(region[1]), f64::from_bits(region[7]) + hold);
        assert!(!fired);
        assert!(t_next > 0.0 && !moves(hold, t_next) && !moves(hold, later));
        let t = f64::from_bits(region[7]);
        assert_eq!(2.0 * hold, t.next_up() - t);
        assert_eq!(t.to_bits() & 1, 1);
        assert_eq!(later, t.next_up());
        self.tie_latch += 1;
    }
}

#[test]
fn only_true_positive_hold_states_leave_the_old_partition() {
    let mut rng = Rng(0x0892_c0de_5ea1_0001);
    let mut tally = Tally::default();
    let mut kept = Tally::default();
    for _ in 0..20_000 {
        let n = rng.pick(&[1, 2, 3, 4, 5, 8, 16, 1 << 40, i64::MAX]);
        let hold_duration = rng.pick(&[0.0, 1e-300, 0.5, 1.0, 3.0, 1e300, -1.0]);
        let stage = IntegerStage {
            n,
            hold_duration,
            h: 0.02 / n as f64,
            pre_y_start: rng.pick(&[-1, 0, 1, n, n.wrapping_add(1)]),
        };
        let t = rng.pick(&[
            0.0,
            1.0,
            -5.0,
            TWO_53,
            TWO_53 + 2.0,
            4.0e307,
            -TWO_60,
            -1e300,
        ]);
        let mut region = drawn_region(&mut rng, &stage, t);
        let old = formerly_admitted(&stage, &region);
        let verdict = stage.validate_state(&region, t, t);
        let lost = hold_duration > 0.0 && region[6] == 1;
        assert_eq!(verdict.is_ok(), old && !lost, "{stage:?} {region:?}");
        if !old {
            tally.refused += 1;
            continue;
        }
        if lost {
            assert!(verdict.unwrap_err().contains(LATCH));
            kept.refused += 1;
        } else {
            kept.accepted += 1;
            kept.probe(&stage, &region);
        }
        tally.accepted += 1;
        tally.probe(&stage, &region);
        let mut now = t;
        for _ in 0..3 {
            now = match rng.next() % 7 {
                5 => now.max(0.0),
                6 => now.max(1000.0),
                step => now + [0.0, 1e-300, 0.5, 1.0, 3.0][step as usize],
            };
            let u = sample(&mut rng, n, stage.h);
            let before = region.clone();
            tick(&stage, &mut region, now, u);
            let verdict = stage.validate_state(&region, now, now);
            if far_past_latch(&stage, &region) {
                let error = verdict.expect_err("check 4 refuses the far-past latch");
                assert!(error.contains(LATCH), "{error}");
                let was = f64::from_bits(before[7]);
                let t_next = f64::from_bits(region[1]);
                assert_eq!((before[1], before[6]), (region[1], 1), "latched before");
                assert_eq!(
                    was + hold_duration,
                    was,
                    "at a time the hold could not move"
                );
                assert!(t_next + hold_duration == t_next && -t_next > hold_duration * TWO_53);
                tally.far_past_latch += 1;
                break;
            }
            if hold_duration > 0.0 && region[6] == 1 {
                assert!(!moves(hold_duration, f64::from_bits(region[1])));
                assert!(verdict.unwrap_err().contains(LATCH));
            } else {
                verdict.unwrap();
                kept.ticked += 1;
                kept.probe(&stage, &region);
            }
            tally.ticked += 1;
            tally.probe(&stage, &region);
        }
    }
    // The seed is fixed, so the counts are exact: both sides of the contract, the far-past
    // latch, and the liveness probe on every accepted region it applies to.
    assert_eq!(
        tally,
        Tally {
            accepted: 3_215,
            refused: 16_785,
            ticked: 9_022,
            far_past_latch: 286,
            fired: 3_366,
            tie_latch: 48,
        }
    );
    // Among the former 3,215 admissions, 990 are lost. Of the 9,022
    // formerly admissible successors, 2,803 are lost. All firing probes remain.
    assert_eq!(
        kept,
        Tally {
            accepted: 2_225,
            refused: 990,
            ticked: 6_219,
            far_past_latch: 0,
            fired: 3_366,
            tie_latch: 0,
        }
    );
}

/// The tie that set the cap of the expiry tolerance at a quarter of the hold (issue #883,
/// `docs/design/dwell-expiry-tolerance.md`, section 2.3): at the `f64` below 1 s a hold of two
/// units of that clock arms `tNext = 1`, exactly half a hold away. The frame that arms it, the
/// first or a firing one, stores a false condition, and the state passes its own contract. At a
/// cap of half the hold it stored a true one, which check 3 refuses.
#[test]
fn a_frame_arming_an_expiry_half_a_hold_away_stores_a_false_condition_it_can_capture() {
    let t = 1.0_f64.next_down();
    let hold = f64::EPSILON;
    assert_eq!(t + hold, 1.0);
    assert_eq!(1.0 - t, hold / 2.0);
    let stage = IntegerStage {
        n: 2,
        hold_duration: hold,
        h: 0.01,
        pre_y_start: 0,
    };
    // The first frame, on an input that opens the upper check.
    let mut region = vec![0; stage.state_len()];
    stage.init_state(&mut region, &oce_model::ParamTable::default());
    tick(&stage, &mut region, t, 0.8);
    assert_eq!(f64::from_bits(region[1]), 1.0);
    assert_eq!((region[4], region[6]), (1, 0));
    stage.validate_state(&region, t, t).expect("its own state");
    // A firing frame: armed at 0.5 s, fired at the tie.
    let mut region = vec![0; stage.state_len()];
    stage.init_state(&mut region, &oce_model::ParamTable::default());
    tick(&stage, &mut region, 0.5, 0.0);
    assert_eq!(tick(&stage, &mut region, t, 0.8), 2);
    assert_eq!(f64::from_bits(region[1]), 1.0);
    assert_eq!(region[6], 0);
    stage.validate_state(&region, t, t).expect("its own state");
    // The next frame, at 1 s, is at the expiry and fires again on a new input.
    assert_eq!(tick(&stage, &mut region, 1.0, 0.2), 1);
    stage
        .validate_state(&region, 1.0, 1.0)
        .expect("its own state");
}
