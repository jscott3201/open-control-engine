//! Stage block goldens for `CDL.Integers`.
//!
//! The reference traces are re-derived from Buildings `Integers/Stage.mo`: held `pre(y)`, evented
//! `tNext`, one-based thresholds, and source-preserved `y=0` behavior. Each instant is the
//! source's equations iterated to a fixed point, as a Modelica tool's event iteration is, so the
//! checks and the `when` condition carried to the next instant are the settled ones
//! (`docs/design/stage-settled-state.md`, issue #874). The last five scenarios are runs where
//! that differs from evaluating the equations once an instant; the first five are not.

use crate::dwell::dwell_reached;
use crate::oracle::{Golden, InputSeries, Sample, ValueKind};

fn i(x: i64) -> Sample {
    Sample::Integer(x)
}

fn r(x: f64) -> Sample {
    Sample::Real(x)
}

fn input_r(name: &'static str, values: impl IntoIterator<Item = f64>) -> InputSeries {
    InputSeries::new(name, ValueKind::Real, values.into_iter().map(r).collect())
}

fn ticks(n: usize) -> Vec<f64> {
    (0..n).map(|k| k as f64).collect()
}

/// Build Stage goldens.
pub fn goldens() -> Vec<Golden> {
    vec![
        stage_golden(
            "n1_initial_zero",
            StageOracle {
                n: 1,
                hold_duration: 0.0,
                h: 0.02,
                pre_y_start: 0,
            },
            vec![0.0, 1.0, 2.0],
            &[0.0, 0.03, 0.0],
            "scenario=n1_initial_zero; n=1, holdDuration=0, h=0.02, pre_y_start=0; u=[0,0.03,0]",
            "no event fires on the initial tick; staThr[1]=0 and the later u>h update selects y=1; y=0 is not clamped away",
        ),
        stage_golden(
            "threshold_boundaries",
            StageOracle {
                n: 4,
                hold_duration: 0.0,
                h: 0.001,
                pre_y_start: 0,
            },
            ticks(4),
            &[0.0, 0.249_999_999_999_999_97, 0.0, 0.25],
            "scenario=threshold_boundaries; n=4, holdDuration=0, h=0.001; u=[0,next_down(0.25),0,0.25]",
            "the full when condition must re-arm; first event below staThr[2] selects y=1, while exact staThr[2] later remains inside the upper hysteresis deadband",
        ),
        stage_golden(
            "hysteresis_hold",
            StageOracle {
                n: 4,
                hold_duration: 0.0,
                h: 0.05,
                pre_y_start: 0,
            },
            ticks(6),
            &[0.0, 0.31, 0.46, 0.44, 0.22, 0.19],
            "scenario=hysteresis_hold; n=4, holdDuration=0, h=0.05; u=[0,0.31,0.46,0.44,0.22,0.19]",
            "after selecting y=2, the output holds at u=0.22 inside the lower hysteresis band and only downstages once u drops below lowerThreshold-h",
        ),
        stage_golden(
            "hold_duration",
            StageOracle {
                n: 4,
                hold_duration: 2.0,
                h: 0.05,
                pre_y_start: 0,
            },
            ticks(5),
            &[1.0, 1.0, 1.0, 0.0, 0.0],
            "scenario=hold_duration; n=4, holdDuration=2, h=0.05; u=[1,1,1,0,0]",
            "updates are blocked until time >= pre(tNext); firing sets tNext=time+holdDuration, not pre(tNext)+holdDuration",
        ),
        stage_golden(
            "unclamped_zero",
            StageOracle {
                n: 4,
                hold_duration: 0.0,
                h: 0.05,
                pre_y_start: 3,
            },
            ticks(3),
            &[0.0, -0.10, 0.0],
            "scenario=unclamped_zero; n=4, holdDuration=0, h=0.05, pre_y_start=3; u=[0,-0.10,0]",
            "the authored pre_y_start is emitted on the initial tick and a re-armed out-of-range low input can emit y=0 despite IntegerOutput(min=1)",
        ),
        stage_golden(
            "sampled_ramp_zero_hold",
            StageOracle {
                n: 4,
                hold_duration: 0.0,
                h: 0.005,
                pre_y_start: 0,
            },
            ticks(20),
            &SAMPLED_RAMP,
            "scenario=sampled_ramp_zero_hold; n=4, holdDuration=0, h=0.005; u=[0,0.3,0.5,0.6,0.8,0.9,1,1,0.9,0.8,0.6,0.5,0.3,0,0,0,0.3,0.6,0.9,1] (OpenModelica pilot trace sampled_ramp)",
            "each firing leaves the checks settled against the thresholds it assigns, so the condition falls and rises again as u climbs: the output reaches the top stage, where holdDuration=0 then keeps the condition true for good",
        ),
        stage_golden(
            "alternate_zero_hold",
            StageOracle {
                n: 2,
                hold_duration: 0.0,
                h: 0.01,
                pre_y_start: 0,
            },
            ticks(20),
            &ALTERNATE,
            "scenario=alternate_zero_hold; n=2, holdDuration=0, h=0.01; u=[0,0.2,0.6,0.2,0.6,0.2,0.6,0.6,0.2,0.2,0,0.6,0,0.6,0.6,0.6,0.6,0.6,0.6,0.6] (OpenModelica pilot trace alternate)",
            "the firing at 1 s settles checkUpper false against staThr[2], so u=0.6 at 2 s is a rising edge and selects y=2; at the top stage holdDuration=0 keeps the condition true for good",
        ),
        stage_golden(
            "alternate_frame_hold",
            StageOracle {
                n: 2,
                hold_duration: 1.0,
                h: 0.01,
                pre_y_start: 0,
            },
            ticks(20),
            &ALTERNATE,
            "scenario=alternate_frame_hold; n=2, holdDuration=1, h=0.01; u=[0,0.2,0.6,0.2,0.6,0.2,0.6,0.6,0.2,0.2,0,0.6,0,0.6,0.6,0.6,0.6,0.6,0.6,0.6] (OpenModelica pilot trace alternate)",
            "each firing settles the condition against tNext=time+holdDuration, which is false, so the next instant at or after tNext has a rising edge: a hold of one sample period follows u",
        ),
        stage_golden(
            "band_two_two_frame_hold",
            StageOracle {
                n: 2,
                hold_duration: 2.0,
                h: 0.01,
                pre_y_start: 0,
            },
            ticks(20),
            &BAND_TWO,
            "scenario=band_two_two_frame_hold; n=2, holdDuration=2, h=0.01; u=[0,0.2,0.2,0.495,0.495,0.6,0.6,0.495,0.495,0.2,0.505,0.505,0.49,0.3,0.3,0.52,0.52,0.2,0.2,0.2] (OpenModelica pilot trace band_two)",
            "a sample inside the hysteresis band after a firing is read against the checks settled at the firing: u=0.495 at 3 s is not above staThr[2]+h for the settled checkUpper=false, so no event fires at 4 s and u=0.6 at 5 s selects y=2",
        ),
        stage_golden(
            "eight_stages_frame_hold",
            StageOracle {
                n: 8,
                hold_duration: 1.0,
                h: 0.0025,
                pre_y_start: 0,
            },
            ticks(12),
            &EIGHT_STAGE_RAMP,
            "scenario=eight_stages_frame_hold; n=8, holdDuration=1, h=0.0025; u=[0,0.05,0.2,0.3,0.55,0.9,1,0.7,0.45,0.1,0,0.95]",
            "a hold of one sample period follows a ramp crossing one stage and several stages a sample, up and down, at n=8",
        ),
    ]
}

/// OpenModelica pilot trace `sampled_ramp` (`oce-conformance`'s `stage.canonical.csv`).
const SAMPLED_RAMP: [f64; 20] = [
    0.0, 0.3, 0.5, 0.6, 0.8, 0.9, 1.0, 1.0, 0.9, 0.8, 0.6, 0.5, 0.3, 0.0, 0.0, 0.0, 0.3, 0.6, 0.9,
    1.0,
];

/// OpenModelica pilot trace `alternate`.
const ALTERNATE: [f64; 20] = [
    0.0, 0.2, 0.6, 0.2, 0.6, 0.2, 0.6, 0.6, 0.2, 0.2, 0.0, 0.6, 0.0, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6,
    0.6,
];

/// OpenModelica pilot trace `band_two`.
const BAND_TWO: [f64; 20] = [
    0.0, 0.2, 0.2, 0.495, 0.495, 0.6, 0.6, 0.495, 0.495, 0.2, 0.505, 0.505, 0.49, 0.3, 0.3, 0.52,
    0.52, 0.2, 0.2, 0.2,
];

/// A ramp crossing one stage and several stages a sample at `n = 8`.
const EIGHT_STAGE_RAMP: [f64; 12] = [
    0.0, 0.05, 0.2, 0.3, 0.55, 0.9, 1.0, 0.7, 0.45, 0.1, 0.0, 0.95,
];

#[derive(Clone, Copy)]
struct StageOracle {
    n: i64,
    hold_duration: f64,
    h: f64,
    pre_y_start: i64,
}

fn stage_golden(
    scenario: &'static str,
    params: StageOracle,
    time: Vec<f64>,
    u: &[f64],
    input_desc: &'static str,
    rule_desc: &'static str,
) -> Golden {
    let y = stage_y(params, &time, u);
    Golden::new(
        "CDL.Integers.Stage",
        "y",
        ValueKind::Integer,
        time,
        y,
        input_desc,
        rule_desc,
    )
    .with_inputs(vec![input_r("u", u.iter().copied())])
    .with_scenario(scenario)
}

/// `y` at each instant, from `Stage.mo`'s equations iterated as a Modelica tool's event
/// iteration is: at each instant evaluate every equation from the `pre` values; while a discrete
/// variable changed, make the new values the `pre` values and evaluate again. The initial
/// equations set both thresholds to 0, `pre(checkUpper) = false`, `pre(checkLower) = true`,
/// `tNext = time + holdDuration` and `pre(y) = pre_y_start`, and no `when` fires at
/// initialisation. A `when` fires on a rising edge of its condition, at most once an instant.
///
/// Written from the source and `docs/design/stage-settled-state.md` (section 2.1 proves that
/// the second evaluation settles), not from the block: the iteration is literal and bounded at
/// three evaluations, and panics if a third changes anything.
fn stage_y(params: StageOracle, time: &[f64], u: &[f64]) -> Vec<Sample> {
    assert_eq!(time.len(), u.len());
    let n = params.n;
    assert!(n >= 1, "Stage.mo declares n(final min=1)");
    let mut pre = Discrete {
        y: params.pre_y_start,
        t_next: time.first().copied().unwrap_or(0.0) + params.hold_duration,
        upper_threshold: 0.0,
        lower_threshold: 0.0,
        check_upper: false,
        check_lower: true,
        condition: false,
    };
    let mut initialised = false;
    let mut out = Vec::with_capacity(time.len());

    for (&t, &u) in time.iter().zip(u) {
        let mut fired = false;
        let mut evaluations = 0;
        loop {
            evaluations += 1;
            assert!(
                evaluations <= 3,
                "a third evaluation changed the state at t={t}"
            );
            let mut next = pre;
            // `checkUpper = not pre(checkUpper) and (u > (pre(upperThreshold) + h)) or
            //  pre(checkUpper) and (u >= (pre(upperThreshold) - h))`, and `checkLower` likewise.
            next.check_upper = (!pre.check_upper && u > pre.upper_threshold + params.h)
                || (pre.check_upper && u >= pre.upper_threshold - params.h);
            next.check_lower = (!pre.check_lower && u > pre.lower_threshold + params.h)
                || (pre.check_lower && u >= pre.lower_threshold - params.h);
            // `when (time >= pre(tNext) and (checkUpper or not checkLower))`, the time
            // comparison under the dwell-expiry rule (`dwell.rs`).
            next.condition = dwell_reached(t, pre.t_next, params.hold_duration, t)
                && (next.check_upper || !next.check_lower);
            if initialised && next.condition && !pre.condition {
                assert!(!fired, "the when fired twice at t={t}");
                fired = true;
                next.t_next = t + params.hold_duration;
                next.y = stage_for_u(u, n);
                next.upper_threshold = if next.y == n {
                    stage_threshold(n, n)
                } else {
                    stage_threshold(next.y + 1, n)
                };
                next.lower_threshold = if next.y == 0 {
                    pre.lower_threshold
                } else {
                    stage_threshold(next.y, n)
                };
            }
            let settled = next.bits() == pre.bits();
            pre = next;
            if settled {
                break;
            }
        }
        out.push(i(pre.y));
        initialised = true;
    }

    out
}

/// The discrete variables of `Stage.mo` between evaluations.
#[derive(Clone, Copy)]
struct Discrete {
    y: i64,
    t_next: f64,
    upper_threshold: f64,
    lower_threshold: f64,
    check_upper: bool,
    check_lower: bool,
    condition: bool,
}

impl Discrete {
    /// Every variable, the Reals by bit pattern, so that "nothing changed" is exact.
    fn bits(&self) -> (i64, [u64; 3], [bool; 3]) {
        (
            self.y,
            [
                self.t_next.to_bits(),
                self.upper_threshold.to_bits(),
                self.lower_threshold.to_bits(),
            ],
            [self.check_upper, self.check_lower, self.condition],
        )
    }
}

/// `y = if u >= staThr[n] then n else sum({if u < staThr[i] and u >= staThr[i - 1] then i - 1
/// else 0 for i in 2:n})`, as the source writes it.
fn stage_for_u(u: f64, n: i64) -> i64 {
    if u >= stage_threshold(n, n) {
        return n;
    }
    (2..=n)
        .map(|i_stage| {
            if u < stage_threshold(i_stage, n) && u >= stage_threshold(i_stage - 1, n) {
                i_stage - 1
            } else {
                0
            }
        })
        .sum()
}

fn stage_threshold(stage_idx: i64, n: i64) -> f64 {
    (stage_idx - 1) as f64 / n as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dwell::{Pair, assert_each_dwell_ends_at_its_named_frame};

    /// Issue #883: on a clock that cannot hold its instants the hold ends at the frame its
    /// duration names, in the settled iteration and in the single evaluation kept beside it.
    #[test]
    fn a_hold_ends_at_the_frame_its_duration_names_on_an_epoch_clock() {
        for single in [false, true] {
            assert_each_dwell_ends_at_its_named_frame(Pair::Expiry, |clock, arm, d| {
                // The first instant arms `tNext = time + holdDuration`; the input is past the
                // first threshold throughout.
                let time = &clock[arm..];
                let params = StageOracle {
                    n: 2,
                    hold_duration: d,
                    h: 0.01,
                    pre_y_start: 0,
                };
                let u = vec![0.8; time.len()];
                let y = if single {
                    single_evaluation(params, time, &u)
                } else {
                    integers(&stage_y(params, time, &u))
                };
                y.iter().position(|stage| *stage != 0).map(|k| arm + k)
            });
        }
    }

    /// The equations evaluated once an instant, carrying that evaluation's checks and condition
    /// to the next: the engine's behaviour before issue #874, kept to show which scenarios tell
    /// the two apart.
    fn single_evaluation(params: StageOracle, time: &[f64], u: &[f64]) -> Vec<i64> {
        let n = params.n;
        let mut y = params.pre_y_start;
        let mut t_next = time[0] + params.hold_duration;
        let (mut upper, mut lower): (f64, f64) = (0.0, 0.0);
        let (mut check_upper, mut check_lower, mut condition) = (false, true, false);
        let mut out = Vec::new();
        for (k, (&t, &u)) in time.iter().zip(u).enumerate() {
            let next_upper =
                (!check_upper && u > upper + params.h) || (check_upper && u >= upper - params.h);
            let next_lower =
                (!check_lower && u > lower + params.h) || (check_lower && u >= lower - params.h);
            let next_condition =
                dwell_reached(t, t_next, params.hold_duration, t) && (next_upper || !next_lower);
            if k > 0 && next_condition && !condition {
                y = stage_for_u(u, n);
                t_next = t + params.hold_duration;
                upper = stage_threshold(if y == n { n } else { y + 1 }, n);
                if y != 0 {
                    lower = stage_threshold(y, n);
                }
            }
            (check_upper, check_lower, condition) = (next_upper, next_lower, next_condition);
            out.push(y);
        }
        out
    }

    fn integers(samples: &[Sample]) -> Vec<i64> {
        samples
            .iter()
            .map(|sample| match sample {
                Sample::Integer(value) => *value,
                other => panic!("expected Integer, got {other:?}"),
            })
            .collect()
    }

    fn reals(series: &InputSeries) -> Vec<f64> {
        series
            .samples
            .iter()
            .map(|sample| match sample {
                Sample::Real(value) => *value,
                other => panic!("expected Real, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_last_five_scenarios_differ_from_a_single_evaluation_and_the_first_five_do_not() {
        let goldens = goldens();
        let params = [
            (1, 0.0, 0.02, 0),
            (4, 0.0, 0.001, 0),
            (4, 0.0, 0.05, 0),
            (4, 2.0, 0.05, 0),
            (4, 0.0, 0.05, 3),
            (4, 0.0, 0.005, 0),
            (2, 0.0, 0.01, 0),
            (2, 1.0, 0.01, 0),
            (2, 2.0, 0.01, 0),
            (8, 1.0, 0.0025, 0),
        ];
        assert_eq!(goldens.len(), params.len());
        for (index, (golden, (n, hold_duration, h, pre_y_start))) in
            goldens.iter().zip(params).enumerate()
        {
            let oracle = StageOracle {
                n,
                hold_duration,
                h,
                pre_y_start,
            };
            let once = single_evaluation(oracle, &golden.time, &reals(&golden.inputs[0]));
            assert_eq!(
                once == integers(&golden.samples),
                index < 5,
                "{:?}",
                golden.scenario
            );
        }
    }

    #[test]
    fn the_scenarios_on_pilot_traces_pin_openmodelica_outputs() {
        // OpenModelica 1.25.1 on the pinned `Stage.mo`: `stage.canonical.csv` columns
        // `sampled_ramp_s0`, `alternate_s0`, `alternate_s1` and `band_two_s2`.
        let openmodelica: [&[i64]; 4] = [
            &[0, 2, 2, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
            &[0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
            &[0, 1, 2, 1, 2, 1, 2, 2, 1, 1, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2],
            &[0, 0, 1, 1, 1, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 1, 1, 1],
        ];
        let goldens = goldens();
        for (golden, outputs) in goldens[5..9].iter().zip(openmodelica) {
            assert_eq!(integers(&golden.samples), outputs, "{:?}", golden.scenario);
        }
        assert_eq!(
            integers(&goldens[9].samples),
            [0, 1, 2, 3, 5, 8, 8, 6, 4, 1, 1, 8]
        );
    }
}
