//! `CDL.Integers.Stage`'s settled-state rule against a literal event iteration of its source
//! equations (`docs/design/stage-settled-state.md`, sections 2 and 8): a seeded sweep that
//! compares every stored word, the stage count's extremes, and repeated and uneven timestamps.

use super::IntegerStage;
use crate::dwell_tests::reference_reached;
use crate::integers_stage_tests::{init_region, tick};
use crate::tests::clocked_region::Region;

/// The discrete variables of `Stage.mo` between instants, as `==` compares them (bit patterns
/// for the Reals, so a NaN equals itself).
type Discrete = (i64, u64, u64, u64, bool, bool, bool);

/// `Stage.mo`'s equations at one instant, iterated as a Modelica tool's event iteration is:
/// evaluate every equation from the `pre` values; while a discrete variable changed, make the
/// new values the `pre` values and evaluate again. Written from the source's equations as they
/// read, not from the block. It allows three evaluations and fails if a fourth is needed (the
/// note's section 2.1 proves that the second settles, so the third changes nothing), and it
/// fails if the `when` fires twice at one instant.
struct EventIteration {
    n: i64,
    hold_duration: f64,
    h: f64,
    initialised: bool,
    y: i64,
    t_next: f64,
    upper_threshold: f64,
    lower_threshold: f64,
    check_upper: bool,
    check_lower: bool,
    condition: bool,
    /// Instants whose second evaluation changed a stored value (a third was needed).
    settled_on_the_second: usize,
}

impl EventIteration {
    fn new(stage: &IntegerStage) -> Self {
        Self {
            n: stage.n,
            hold_duration: stage.hold_duration,
            h: stage.h,
            initialised: false,
            y: stage.pre_y_start,
            t_next: f64::NAN,
            upper_threshold: f64::NAN,
            lower_threshold: f64::NAN,
            check_upper: false,
            check_lower: false,
            condition: false,
            settled_on_the_second: 0,
        }
    }

    /// `staThr[i]`, one-based: `(i - 1) / n`.
    fn sta_thr(&self, i: i64) -> f64 {
        (i - 1) as f64 / self.n as f64
    }

    /// The source's `y`: `n` when `u >= staThr[n]`, else the sum over `i in 2:n` of `i - 1`
    /// where `staThr[i - 1] <= u < staThr[i]`. The literal sum up to 4096 stages; beyond, the
    /// block's exact search, which `integers_stage_tests.rs` pins against the literal loop (the
    /// subject here is the stored checks, not the search).
    fn stage(&self, u: f64) -> i64 {
        if u >= self.sta_thr(self.n) {
            return self.n;
        }
        if self.n > 4096 {
            let search = IntegerStage {
                n: self.n,
                ..IntegerStage::default()
            };
            return search.stage_for_u(u);
        }
        (2..=self.n)
            .map(|i| {
                if u < self.sta_thr(i) && u >= self.sta_thr(i - 1) {
                    i - 1
                } else {
                    0
                }
            })
            .sum()
    }

    fn discrete(&self) -> Discrete {
        (
            self.y,
            self.t_next.to_bits(),
            self.upper_threshold.to_bits(),
            self.lower_threshold.to_bits(),
            self.check_upper,
            self.check_lower,
            self.condition,
        )
    }

    /// The region the block leaves, from this state at time `t`: its seven words and `t` as the
    /// region's clock.
    fn words(&self, t: f64) -> Region {
        Region::after(
            vec![
                self.y.cast_unsigned(),
                self.t_next.to_bits(),
                self.upper_threshold.to_bits(),
                self.lower_threshold.to_bits(),
                u64::from(self.check_upper),
                u64::from(self.check_lower),
                u64::from(self.condition),
            ],
            t,
        )
    }

    /// One instant at `t` with input `u`; answers `y`. The first instant solves the initial
    /// equations (thresholds 0, `pre(checkUpper) = false`, `pre(checkLower) = true`,
    /// `tNext = time + holdDuration`), where a `when` does not fire.
    fn instant(&mut self, t: f64, u: f64) -> i64 {
        if !self.initialised {
            self.upper_threshold = 0.0;
            self.lower_threshold = 0.0;
            self.check_upper = false;
            self.check_lower = true;
            self.t_next = t + self.hold_duration;
        }
        let mut fired = false;
        let mut evaluations = 0;
        loop {
            evaluations += 1;
            assert!(evaluations <= 3, "a third evaluation changed the state");
            let before = self.discrete();
            let check_upper = (!self.check_upper && u > self.upper_threshold + self.h)
                || (self.check_upper && u >= self.upper_threshold - self.h);
            let check_lower = (!self.check_lower && u > self.lower_threshold + self.h)
                || (self.check_lower && u >= self.lower_threshold - self.h);
            // `time >= pre(tNext)` under the dwell-expiry rule (issue #883), restated from
            // the design note and not through the block's helper.
            let expired = reference_reached(t, self.t_next, self.hold_duration, t);
            let condition = expired && (check_upper || !check_lower);
            if self.initialised && condition && !self.condition {
                assert!(!fired, "the when fired twice at one instant");
                fired = true;
                self.t_next = t + self.hold_duration;
                self.y = self.stage(u);
                self.upper_threshold = if self.y == self.n {
                    self.sta_thr(self.n)
                } else {
                    self.sta_thr(self.y + 1)
                };
                if self.y != 0 {
                    self.lower_threshold = self.sta_thr(self.y);
                }
            }
            self.check_upper = check_upper;
            self.check_lower = check_lower;
            self.condition = condition;
            if self.discrete() == before {
                break;
            }
        }
        if evaluations == 3 {
            self.settled_on_the_second += 1;
        }
        self.initialised = true;
        self.y
    }
}

/// A seeded xorshift64* generator (no dependency).
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A uniform draw from `[0, 1)`.
    pub(crate) fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        let index = usize::try_from(self.next() % items.len() as u64).expect("small");
        items[index]
    }
}

/// An input near the block's own thresholds often, so the hysteresis bands are hit on, one ulp
/// either side of, and just inside their edges; otherwise anywhere in `[-0.2, 1.2)`. One draw
/// in 64 is NaN, `+inf` or `-inf` (the lemma of the note's section 2.1 holds for them too; for
/// NaN the outputs are pinned, not claimed equal to a tool: section 3).
pub(crate) fn sample(rng: &mut Rng, n: i64, h: f64) -> f64 {
    if rng.next().is_multiple_of(64) {
        return rng.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
    }
    let theta = (rng.next() % n.cast_unsigned()) as f64 / n as f64;
    match rng.next() % 6 {
        0 => theta + h,
        1 => theta - h,
        2 => (theta + rng.pick(&[h, -h])).next_up(),
        3 => (theta + rng.pick(&[h, -h])).next_down(),
        4 => theta,
        _ => rng.unit() * 1.4 - 0.2,
    }
}

/// Runs one trace through the block and the reference, comparing every stored word, the emitted
/// `y` with word 0, the validator's verdict and the spacing of the changes of `y`. Answers the
/// reference's count of instants that needed the second evaluation.
fn compare(stage: &IntegerStage, steps: &[(f64, f64)]) -> usize {
    let mut region = init_region(stage);
    let mut reference = EventIteration::new(stage);
    let mut last_change = steps[0].0;
    let mut previous = stage.pre_y_start;
    for (frame, &(t, u)) in steps.iter().enumerate() {
        let before = region.clone();
        let y = tick(stage, &mut region, t, u);
        let expected = reference.instant(t, u);
        let context = || format!("{stage:?} frame {frame} t={t:e} u={u:e} steps={steps:?}");
        assert_eq!(y, expected, "y: {}", context());
        assert_eq!(region, reference.words(t), "words: {}", context());
        assert_eq!(
            y,
            region[0].cast_signed(),
            "emitted y is word 0: {}",
            context()
        );
        crate::integers_stage_state_tests::assert_live_state(stage, &region);
        // Word 6 is true only where the hold cannot move the clock, which the state contract
        // now holds a restored region to (`integers_stage_state_tests.rs`).
        let t_next = f64::from_bits(region[1]);
        assert!(
            region[6] == 0 || t_next + stage.hold_duration == t_next,
            "condition stored true with a hold that moves the clock: {}",
            context()
        );
        if frame > 0 && t == steps[frame - 1].0 && u.to_bits() == steps[frame - 1].1.to_bits() {
            assert_eq!(
                region,
                before,
                "a repeated instant moved a word: {}",
                context()
            );
        }
        if y != previous {
            // Never sooner than the hold, less the expiry tolerance (issue #883).
            let earliest = last_change + stage.hold_duration;
            assert!(
                reference_reached(t, earliest, stage.hold_duration, t),
                "y changed sooner than the hold after its last change: {}",
                context()
            );
            last_change = t;
            previous = y;
        }
    }
    reference.settled_on_the_second
}

#[test]
fn the_block_stores_what_a_literal_event_iteration_settles_to_on_a_seeded_sweep() {
    let mut rng = Rng(0x0874_5e77_1ed0_0001);
    let mut second_evaluation_mattered = 0;
    let mut with_a_non_finite_sample = 0;
    for _ in 0..4_000 {
        let n = rng.pick(&[1, 2, 3, 4, 8, 16]);
        let period = rng.pick(&[1.0, 0.5, 0.25, 0.1, 0.3]);
        let hold_duration = match rng.next() % 4 {
            0 => rng.pick(&[0.0, 1e-300, period, 2.0 * period, 3.0 * period]),
            1 => rng.pick(&[0.3, 0.5, 1.5, 2.5]),
            2 => period * f64::from(u8::try_from(rng.next() % 4).expect("small")),
            _ => rng.unit() * 3.0,
        };
        let bounds = (0.001 / n as f64, 0.5 / n as f64);
        let h = match rng.next() % 4 {
            0 => bounds.0,
            1 => bounds.1,
            2 => 0.02 / n as f64,
            _ => bounds.0 + rng.unit() * (bounds.1 - bounds.0),
        };
        let stage = IntegerStage {
            n,
            hold_duration,
            h,
            pre_y_start: rng.pick(&[-1, 0, 1, n, n + 1]),
        };
        let accumulated = rng.next().is_multiple_of(2);
        let start = rng.pick(&[0.0, 1.0, 100.0]);
        let mut steps: Vec<(f64, f64)> = Vec::new();
        let mut t = start;
        for frame in 0..40 {
            let repeat = frame > 0 && rng.next().is_multiple_of(16);
            if repeat {
                let last = steps[frame - 1];
                steps.push(last);
                continue;
            }
            if frame > 0 {
                t = if accumulated {
                    t + period
                } else {
                    start + period * frame as f64
                };
            }
            let u = if frame > 0 && rng.next().is_multiple_of(3) {
                steps[frame - 1].1
            } else {
                sample(&mut rng, n, h)
            };
            steps.push((t, u));
        }
        with_a_non_finite_sample += usize::from(steps.iter().any(|(_, u)| !u.is_finite()));
        second_evaluation_mattered += compare(&stage, &steps);
    }
    // The sweep reaches the case the rule exists for: firings whose settled evaluation changes
    // a check or the condition the single evaluation would have stored.
    assert!(
        second_evaluation_mattered > 10_000,
        "{second_evaluation_mattered}"
    );
    // Traces that feed NaN or an infinity at least once (the seed is fixed).
    assert_eq!(with_a_non_finite_sample, 1364);
}

#[test]
fn the_rule_matches_the_iteration_on_the_four_runs_that_differed_from_openmodelica() {
    // GitHub #878's four registered runs (`DVG-000015`), inputs from `stage.canonical.csv`;
    // OpenModelica's outputs, which the iteration reproduces, are pinned here as well.
    let sampled_ramp = [
        0.0, 0.3, 0.5, 0.6, 0.8, 0.9, 1.0, 1.0, 0.9, 0.8, 0.6, 0.5, 0.3, 0.0, 0.0, 0.0, 0.3, 0.6,
        0.9, 1.0,
    ];
    let alternate = [
        0.0, 0.2, 0.6, 0.2, 0.6, 0.2, 0.6, 0.6, 0.2, 0.2, 0.0, 0.6, 0.0, 0.6, 0.6, 0.6, 0.6, 0.6,
        0.6, 0.6,
    ];
    let band_two = [
        0.0, 0.2, 0.2, 0.495, 0.495, 0.6, 0.6, 0.495, 0.495, 0.2, 0.505, 0.505, 0.49, 0.3, 0.3,
        0.52, 0.52, 0.2, 0.2, 0.2,
    ];
    let runs: [(i64, f64, &[f64], [i64; 20]); 4] = [
        (
            4,
            0.0,
            &sampled_ramp,
            [0, 2, 2, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
        ),
        (
            2,
            0.0,
            &alternate,
            [0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
        ),
        (
            2,
            1.0,
            &alternate,
            [0, 1, 2, 1, 2, 1, 2, 2, 1, 1, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2],
        ),
        (
            2,
            2.0,
            &band_two,
            [0, 0, 1, 1, 1, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 1, 1, 1],
        ),
    ];
    for (n, hold_duration, inputs, openmodelica) in runs {
        let stage = IntegerStage {
            n,
            hold_duration,
            h: 0.02 / n as f64,
            pre_y_start: 0,
        };
        let steps: Vec<(f64, f64)> = inputs
            .iter()
            .enumerate()
            .map(|(frame, u)| (frame as f64, *u))
            .collect();
        assert!(compare(&stage, &steps) > 0, "n={n} hold {hold_duration}");
        let mut region = init_region(&stage);
        let outputs: Vec<i64> = steps
            .iter()
            .map(|&(t, u)| tick(&stage, &mut region, t, u))
            .collect();
        assert_eq!(outputs, openmodelica, "n={n} hold {hold_duration}");
    }
}

/// A ramp crossing one stage a frame and several at once, up and down.
fn ramp() -> Vec<(f64, f64)> {
    [
        0.0, 0.05, 0.2, 0.3, 0.55, 0.9, 1.0, 0.7, 0.45, 0.1, 0.0, 0.95,
    ]
    .iter()
    .enumerate()
    .map(|(frame, u)| (frame as f64, *u))
    .collect()
}

#[test]
fn stage_counts_from_one_to_sixteen_follow_a_ramp_at_a_one_frame_hold() {
    // Pinned from the equations iterated to a fixed point; the `n = 8` trace is a provenance
    // golden too (`eight_stages_frame_hold`).
    let cases: [(i64, f64, [i64; 12]); 5] = [
        (8, 1.0, [0, 1, 2, 3, 5, 8, 8, 6, 4, 1, 1, 8]),
        (8, 0.0, [0, 1, 2, 3, 5, 8, 8, 8, 8, 8, 8, 8]),
        (16, 1.0, [0, 1, 4, 5, 9, 15, 16, 12, 8, 2, 1, 16]),
        (16, 0.0, [0, 1, 4, 5, 9, 15, 16, 16, 16, 16, 16, 16]),
        (1, 1.0, [0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
    ];
    for (n, hold_duration, expected) in cases {
        let stage = IntegerStage {
            n,
            hold_duration,
            h: 0.02 / n as f64,
            pre_y_start: 0,
        };
        compare(&stage, &ramp());
        let mut region = init_region(&stage);
        let outputs: Vec<i64> = ramp()
            .iter()
            .map(|&(t, u)| tick(&stage, &mut region, t, u))
            .collect();
        assert_eq!(outputs, expected, "n={n} hold {hold_duration}");
    }
    // One stage leaves the top stage only below `-h`.
    let one = IntegerStage {
        n: 1,
        hold_duration: 1.0,
        h: 0.02,
        pre_y_start: 0,
    };
    let steps = [
        (0.0, 0.0),
        (1.0, 0.5),
        (2.0, -0.1),
        (3.0, 0.5),
        (4.0, 0.0),
        (5.0, -0.1),
        (6.0, 1.0),
    ];
    compare(&one, &steps);
    let mut region = init_region(&one);
    let outputs: Vec<i64> = steps
        .iter()
        .map(|&(t, u)| tick(&one, &mut region, t, u))
        .collect();
    assert_eq!(outputs, [0, 1, 0, 1, 1, 0, 1]);
}

#[test]
fn a_huge_stage_count_settles_without_a_panic_and_in_a_bounded_tick() {
    // Near `2^53` the thresholds stop being distinct; at `i64::MAX` most coincide. The settled
    // evaluation adds two comparisons a firing, so the tick stays the search's `O(log n)`.
    for n in [
        i64::MAX,
        i64::MAX - 1,
        1 << 53,
        (1 << 53) + 1,
        (1 << 53) - 1,
    ] {
        for hold_duration in [0.0, 1.0] {
            let stage = IntegerStage {
                n,
                hold_duration,
                h: 0.02 / n as f64,
                pre_y_start: 0,
            };
            compare(&stage, &ramp());
        }
    }
}

#[test]
fn uneven_steps_and_repeated_timestamps_follow_the_iteration() {
    let stage = IntegerStage {
        n: 2,
        hold_duration: 1.5,
        h: 0.01,
        pre_y_start: 0,
    };
    let steps = [
        (0.0, 0.0),
        (0.7, 0.6),
        (0.7, 0.6),
        (0.71, 0.2),
        (2.3, 0.2),
        (2.3, 0.2),
        (2.31, 0.9),
        (3.8, 0.9),
        (3.8, 0.9),
        (5.0, 0.4),
        (7.5, 0.0),
        (7.5, 0.0),
    ];
    // `compare` also asserts that each repeated instant leaves every word bit-identical: after
    // the firing frames at 2.3 s and 3.8 s and after the quiet one at 0.7 s.
    compare(&stage, &steps);
    let mut region = init_region(&stage);
    let outputs: Vec<i64> = steps
        .iter()
        .map(|&(t, u)| tick(&stage, &mut region, t, u))
        .collect();
    assert_eq!(outputs, [0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 1, 1]);
}
