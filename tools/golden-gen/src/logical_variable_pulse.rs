//! `CDL.Logical.VariablePulse` goldens derived from Buildings source equations.

use crate::dwell::dwell_reached;
use crate::oracle::{Golden, InputSeries, Sample, ValueKind};
use crate::pulse_lattice::rounded_cycle_high;

const CLASS: &str = "CDL.Logical.VariablePulse";

/// The reference rule of the goldens whose cycle window decides the output: the source's cycle,
/// its rounded start (issue #1179), and the rule a frame decides its cycle by (issue #910).
const CYCLE_RULE: &str = "Buildings VariablePulse.mo Cycle: t0 reset on initial width sample; true on [t_sta, t_end) with t_sta=t0+round(integer((time-t0)/period)*period,n=6) (Buildings.Utilities.Math.Functions.round, half away from zero) and t_end=t_sta+u*period; a frame t decides its cycle and its place against the rounded edges by the pulse lattice rule (issues #910, #1179): x=(t-t0)/period+tol, tol=min(1e-9+4*ulp(max(|t|,|t0|))/period, u/4, (1-u)/4) for u<1 and min(1e-9+4*ulp(max(|t|,|t0|))/period, 1/4) for u>=1, k=floor(x), shift=(round(k*period,6)-k*period)/period, true when 0<=x-k-shift<u; then TrueFalseHold";

/// The `unix_time` scenario's cycle anchor: 1767225600 s, 2026-01-01 on a Unix-time clock.
const UNIX_TIME_T0: f64 = 1_767_225_600.0;

/// The `unix_time` scenario's steps: 0.4 s frames from [`UNIX_TIME_T0`] at a constant duty ratio
/// of 0.2, each frame the nearest `f64` to its instant (a test checks it).
fn unix_time_steps() -> Vec<(f64, f64)> {
    (0..21)
        .map(|k| (UNIX_TIME_T0 + f64::from(k) * 0.4, 0.2))
        .collect()
}

/// The `rounded_start` scenario's steps: 1/6 s frames from 0 at a constant duty ratio of 0.5,
/// each the nearest `f64` to `k/6` (one correctly rounded division).
fn rounded_start_steps() -> Vec<(f64, f64)> {
    (0..13).map(|k| (f64::from(k) / 6.0, 0.5)).collect()
}

/// The `rounded_full_duty` scenario's steps: 1/3 s frames from 0 at a duty ratio of 1, each the
/// nearest `f64` to `k/3`.
fn rounded_full_duty_steps() -> Vec<(f64, f64)> {
    (0..10).map(|k| (f64::from(k) / 3.0, 1.0)).collect()
}

/// The parameters of the `rounded_start` scenario: a period of 1/3 s (the nearest `f64`,
/// `0.3333333333333333`), whose multiples are not multiples of 1e-6 s.
const ROUNDED_START_PARAMS: TraceParams = TraceParams {
    period: 1.0 / 3.0,
    delta_u: 0.01,
    min_hold: 0.01,
};

/// The parameters of the `rounded_full_duty` scenario: a period of 2/3 s (the nearest `f64`,
/// `0.6666666666666666`).
const ROUNDED_FULL_DUTY_PARAMS: TraceParams = TraceParams {
    period: 2.0 / 3.0,
    delta_u: 0.01,
    min_hold: 0.01,
};

/// The parameters of the base scenario, which `endpoints` and `unix_time` share.
const BASE_PARAMS: TraceParams = TraceParams {
    period: 4.0,
    delta_u: 0.01,
    min_hold: 0.04,
};

fn b(x: bool) -> Sample {
    Sample::Boolean(x)
}

fn r(x: f64) -> Sample {
    Sample::Real(x)
}

/// Build `CDL.Logical.VariablePulse` oracle traces.
pub fn goldens() -> Vec<Golden> {
    vec![
        golden(
            None,
            BASE_PARAMS,
            &[
                (0.0, 0.75),
                (2.999_999, 0.75),
                (3.0, 0.75),
                (3.5, 0.75),
                (4.0, 0.75),
            ],
            "period=4, deltaU=0.01, minTruFalHol=0.04; constant u=0.75",
            CYCLE_RULE,
        ),
        golden(
            Some("endpoints"),
            BASE_PARAMS,
            &[(0.0, 0.0), (1.0, 0.0), (2.0, 1.0), (5.0, 1.0)],
            "scenario=endpoints; period=4, deltaU=0.01, minTruFalHol=0.04; u exercises exact 0 and 1 duty-ratio endpoints",
            "Source declares u in [0,1]; Cycle output is always false for u<=0, and for u>=1 true from each cycle's start t_sta=t0+round(k*period,n=6), which period=4 does not move, so true at every frame",
        ),
        golden(
            Some("delta_reset"),
            TraceParams {
                period: 4.0,
                delta_u: 0.125,
                min_hold: 0.04,
            },
            &[(0.0, 0.25), (1.0, 0.25), (2.0, 0.375), (2.001, 0.75)],
            "scenario=delta_reset; period=4, deltaU=0.125, minTruFalHol=0.04; u diff exactly equal to delta then above delta just after the non-reset tick",
            "GreaterThreshold(t=deltaU,h=0) is strict: abs(sampled_u-u)>deltaU resets Cycle.t0, equality does not",
        ),
        golden(
            Some("minimum_hold"),
            TraceParams {
                period: 3.0,
                delta_u: 0.01,
                min_hold: 1.0,
            },
            &[
                (0.0, 0.5),
                (1.5, 0.5),
                (1.6, 0.9),
                (2.49, 0.9),
                (2.6, 0.9),
                (3.2, 0.5),
                (4.7, 0.5),
                (5.0, 0.5),
            ],
            "scenario=minimum_hold; Buildings Validation/VariablePulseMinHold-style width jump while previous output state has not met minTruFalHol",
            "TrueFalseHold keeps the previous Boolean output until the current held state has lasted at least minTruFalHol",
        ),
        golden(
            Some("adjusted_period"),
            TraceParams {
                period: 1.0,
                delta_u: 0.01,
                min_hold: 1.0,
            },
            &[(0.0, 0.5), (0.75, 0.5), (1.02, 0.5)],
            "scenario=adjusted_period; period=1, minTruFalHol=1",
            "Source warning path uses adjustedPeriod=max(period,2.02*minTruFalHol) for Cycle while warning that period must be >= 2*minTruFalHol",
        ),
        golden(
            Some("unix_time"),
            BASE_PARAMS,
            &unix_time_steps(),
            "scenario=unix_time; period=4, deltaU=0.01, minTruFalHol=0.04; constant u=0.2 from t0=1767225600 s (2026-01-01 on a Unix-time clock), 0.4 s frames each the nearest f64 to its instant; the clock-unit term of the tolerance decides the falls at frames 2 and 12 (counted from 0), which the 1e-9 term alone reads true",
            CYCLE_RULE,
        ),
        golden(
            Some("rounded_start"),
            ROUNDED_START_PARAMS,
            &rounded_start_steps(),
            "scenario=rounded_start; period=1/3 (0.3333333333333333), deltaU=0.01, minTruFalHol=0.01; constant u=0.5 on frames k/6 s for k=0..12, each the nearest f64 to its instant, from t0=0; the source's rounding decides rows 4, 5, 10 and 11 (counted from 0; t=2/3, 5/6, 5/3 and 11/6 s): the cycles at 2/3 and 5/3 s start at 0.666667 and 1.666667 s, after the frames on them, so those frames are false and the next ones, before the ends at 0.8333337 and 1.8333337 s, true, where the unrounded lattice reads 1, 0, 1, 0",
            CYCLE_RULE,
        ),
        golden(
            Some("rounded_full_duty"),
            ROUNDED_FULL_DUTY_PARAMS,
            &rounded_full_duty_steps(),
            "scenario=rounded_full_duty; period=2/3 (0.6666666666666666), deltaU=0.01, minTruFalHol=0.01; constant u=1 on frames k/3 s for k=0..9, each the nearest f64 to its instant, from t0=0; the source's rounding decides rows 2 and 8 (counted from 0; t=2/3 and 8/3 s): the cycles there start at 0.666667 and 2.666667 s, after the frames on them, so both are false where the unrounded lattice reads every frame true",
            CYCLE_RULE,
        ),
    ]
}

fn golden(
    scenario: Option<&'static str>,
    params: TraceParams,
    steps: &[(f64, f64)],
    input_desc: &'static str,
    rule_desc: &'static str,
) -> Golden {
    let time = steps.iter().map(|(t, _)| *t).collect::<Vec<_>>();
    let u = steps.iter().map(|(_, u)| *u).collect::<Vec<_>>();
    let samples = trace(params, steps).into_iter().map(b).collect();
    let mut golden = Golden::new(
        CLASS,
        "y",
        ValueKind::Boolean,
        time,
        samples,
        input_desc,
        rule_desc,
    )
    .with_inputs(vec![InputSeries::new(
        "u",
        ValueKind::Real,
        u.into_iter().map(r).collect(),
    )]);
    if let Some(scenario) = scenario {
        golden = golden.with_scenario(scenario);
    }
    golden
}

#[derive(Clone, Copy)]
struct TraceParams {
    period: f64,
    delta_u: f64,
    min_hold: f64,
}

#[derive(Clone, Copy)]
struct TraceState {
    sampled_u: f64,
    t0: f64,
    held: bool,
    timer: f64,
    prev_t: f64,
    initialized: bool,
}

fn trace(params: TraceParams, steps: &[(f64, f64)]) -> Vec<bool> {
    let mut state = TraceState {
        sampled_u: 0.0,
        t0: 0.0,
        held: false,
        timer: 0.0,
        prev_t: 0.0,
        initialized: false,
    };
    let mut out = Vec::with_capacity(steps.len());
    for &(time, u) in steps {
        let first = !state.initialized;
        let changed = (state.sampled_u - u).abs() > params.delta_u;
        let t0 = if first || changed { time } else { state.t0 };
        let sampled_u = if changed { u } else { state.sampled_u };
        let cycle_y = cycle_y(time, u, t0, adjusted_period(params));

        let (held, timer) = if first {
            (cycle_y, 0.0)
        } else {
            let timer = state.timer + (time - state.prev_t);
            if cycle_y == state.held {
                (state.held, timer)
            } else if dwell_reached(timer, params.min_hold, params.min_hold, time) {
                (cycle_y, 0.0)
            } else {
                (state.held, timer)
            }
        };

        state = TraceState {
            sampled_u,
            t0,
            held,
            timer,
            prev_t: time,
            initialized: true,
        };
        out.push(held);
    }
    out
}

/// The cycle window: true on `[t_sta, t_sta + u * period)` with the source's cycle start
/// `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)` (issue #1179), the frame deciding
/// its cycle and its place against the rounded edges by the pulse lattice's rule
/// (`crate::pulse_lattice`, issue #910). The rounding moves a start by up to 5e-7 s where
/// `k * period` is not a multiple of 1e-6 s: the `rounded_start` (1/3 s) and `rounded_full_duty`
/// (2/3 s) goldens have such periods; the older goldens' periods (4, 3 and 2.02 s) move no start
/// they reach. No frame lies before `t_end` for `u <= 0` or NaN.
fn cycle_y(time: f64, u: f64, t0: f64, period: f64) -> bool {
    if !time.is_finite() || !t0.is_finite() || !period.is_finite() || period <= 0.0 {
        return false;
    }
    if !((time - t0) / period).is_finite() {
        return false;
    }
    if u.is_nan() || u <= 0.0 {
        return false;
    }
    rounded_cycle_high(time, t0, period, u)
}

fn adjusted_period(params: TraceParams) -> f64 {
    params.period.max(params.min_hold * 2.02)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dwell::{Pair, assert_each_dwell_ends_at_its_named_frame};
    use crate::pulse_lattice::pulse_high_without_clock_units;

    #[test]
    fn non_finite_widths_follow_the_cycle_end_comparison() {
        // At these dyadic instants the source cycle starts at 0, then at 4.
        for u in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let steps = [(0.0, u), (3.0, u), (4.0, u)];
            let expected = [0.0, 3.0, 0.0].map(|phase| phase < u * BASE_PARAMS.period);
            assert_eq!(trace(BASE_PARAMS, &steps), expected, "u {u}");
        }
        for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(trace(BASE_PARAMS, &[(t, 1.0)]), [false], "t {t}, u 1");
            assert_eq!(trace(BASE_PARAMS, &[(t, f64::INFINITY)]), [false], "t {t}");
        }
    }

    /// `VariablePulse.mo`'s Cycle as written, evaluated in `f64` with no tolerance:
    /// `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)`, `t_end = t_sta + u*period`,
    /// `y = time >= t_sta and time < t_end`.
    fn source_cycle(time: f64, u: f64, t0: f64, period: f64) -> bool {
        let t_sta =
            t0 + crate::source_pulse::buildings_round_six(((time - t0) / period).floor() * period);
        let t_end = t_sta + u * period;
        time >= t_sta && time < t_end
    }

    /// Issue #1179: with a period of 1/3 s the source starts the second cycle at
    /// round(1/3, 6) = 0.333333 and the third at round(2/3, 6) = 0.666667, each true for 1/6 s
    /// from its rounded start. On a 1/6 s clock the third cycle opens and closes a frame late, as
    /// the source's arithmetic puts it; at full duty the frame on 2/3 s is false.
    #[test]
    fn cycle_starts_are_rounded_to_six_decimals_as_the_source_does() {
        let params = TraceParams {
            period: 1.0 / 3.0,
            delta_u: 0.01,
            min_hold: 0.001,
        };
        let steps: Vec<(f64, f64)> = (0..7).map(|k| (f64::from(k) / 6.0, 0.5)).collect();
        let expected = [true, false, true, false, false, true, true];
        assert_eq!(trace(params, &steps), expected);
        for (&(t, u), &y) in steps.iter().zip(&expected) {
            assert_eq!(source_cycle(t, u, 0.0, params.period), y, "t {t}");
        }
        let params = TraceParams {
            period: 2.0 / 3.0,
            ..params
        };
        for u in [1.0, f64::INFINITY] {
            let steps: Vec<(f64, f64)> = (0..7).map(|k| (f64::from(k) / 3.0, u)).collect();
            let expected = [true, true, false, true, true, true, true];
            assert_eq!(trace(params, &steps), expected, "u {u}");
            for (&(t, u), &y) in steps.iter().zip(&expected) {
                assert_eq!(source_cycle(t, u, 0.0, params.period), y, "t {t}, u {u}");
            }
        }
    }

    /// The two rounding goldens: every frame reads as the source's formula reads it, and the rows
    /// their provenance names are the only ones where the unrounded lattice reads otherwise
    /// (`pulse_high` for `u < 1`, true at `u >= 1` as before issue #1179).
    #[test]
    fn the_rounding_goldens_differ_from_the_unrounded_lattice_on_the_rows_they_name() {
        let cases = [
            (
                ROUNDED_START_PARAMS,
                rounded_start_steps(),
                vec![4, 5, 10, 11],
            ),
            (
                ROUNDED_FULL_DUTY_PARAMS,
                rounded_full_duty_steps(),
                vec![2, 8],
            ),
        ];
        for (params, steps, named) in cases {
            let traced = trace(params, &steps);
            let mut moved = Vec::new();
            for (row, (&(t, u), &y)) in steps.iter().zip(&traced).enumerate() {
                assert_eq!(
                    source_cycle(t, u, 0.0, params.period),
                    y,
                    "row {row} at {t}"
                );
                let unrounded =
                    u >= 1.0 || crate::pulse_lattice::pulse_high(t, 0.0, params.period, u);
                if unrounded != y {
                    moved.push(row);
                }
            }
            assert_eq!(moved, named, "period {}", params.period);
        }
    }

    /// Issue #910: on a 0.3 s clock each cycle of 0.6 s opens at the frame it names, from time
    /// zero (frame 6 is a rounding short of 1.8 s) and from an anchor a year in.
    #[test]
    fn cycles_open_and_close_at_the_frames_they_name() {
        let params = TraceParams {
            period: 0.6,
            delta_u: 0.01,
            min_hold: 0.001,
        };
        for t0 in [0.0, 31_536_000.0, 1e9 + 0.7] {
            let steps: Vec<(f64, f64)> = (0..40).map(|k| (t0 + f64::from(k) * 0.3, 0.5)).collect();
            let expected: Vec<bool> = (0..40).map(|k| k % 2 == 0).collect();
            assert_eq!(trace(params, &steps), expected, "from {t0}");
        }
    }

    /// Issue #883: the minimum hold ends at the frame it names. The width is 0 or 1, so the
    /// cycle window (the pulse lattice, issue #910) is a level and only the hold decides.
    #[test]
    fn the_minimum_hold_ends_at_the_frame_it_names() {
        assert_each_dwell_ends_at_its_named_frame(Pair::Elapsed, |clock, arm, d| {
            let params = TraceParams {
                period: 4.0 * d,
                delta_u: 0.01,
                min_hold: d,
            };
            // Width 1 at the first instant, so `y` starts true there; width 0 from the next.
            let steps: Vec<(f64, f64)> = clock[arm..]
                .iter()
                .enumerate()
                .map(|(k, &t)| (t, if k == 0 { 1.0 } else { 0.0 }))
                .collect();
            let y = trace(params, &steps);
            y.iter().position(|value| !*value).map(|k| arm + k)
        });
    }

    /// The `unix_time` golden pins the clock-unit term: every frame is the nearest `f64` to its
    /// instant and reads as the frame it names (true for the first 0.8 s of every 4 s cycle), and
    /// the `1e-9` term alone reads the falls at frames 2 and 12 as still true.
    #[test]
    fn the_clock_unit_term_decides_frames_of_the_unix_time_golden() {
        let steps = unix_time_steps();
        for (k, &(t, _)) in (0_i64..).zip(&steps) {
            let tenths = 17_672_256_000_i64 + 4 * k;
            let instant = format!("{}.{}", tenths / 10, tenths % 10);
            assert_eq!(instant.parse::<f64>(), Ok(t), "frame {k}");
        }
        let named: Vec<bool> = (0..steps.len()).map(|k| k % 10 < 2).collect();
        assert_eq!(trace(BASE_PARAMS, &steps), named);
        let period = adjusted_period(BASE_PARAMS);
        let decided: Vec<usize> = steps
            .iter()
            .enumerate()
            .filter(|&(_, &(t, u))| {
                cycle_y(t, u, UNIX_TIME_T0, period)
                    != pulse_high_without_clock_units(t, UNIX_TIME_T0, period, u)
            })
            .map(|(k, _)| k)
            .collect();
        assert_eq!(decided, [2, 12]);
    }

    /// A minimum hold above about 8.9e307 s makes the adjusted period `+inf`. The source's cycle
    /// start is then NaN (`0 * inf`) and its cycle false; so is the trace, where an unguarded
    /// quotient of 0 would read every frame true.
    #[test]
    fn an_adjusted_period_that_overflows_reads_false() {
        let params = TraceParams {
            period: 4.0,
            delta_u: 0.01,
            min_hold: 1e308,
        };
        assert_eq!(adjusted_period(params), f64::INFINITY);
        for u in [1.0, 1.5, 1e308, f64::INFINITY] {
            assert_eq!(
                trace(params, &[(0.0, u)]),
                [false],
                "overflowed period, u {u}"
            );
        }
        let steps = [(0.0, 0.5), (1.0, 0.5), (4.0, 0.5), (8.0, 0.5)];
        assert_eq!(trace(params, &steps), [false; 4]);
    }

    #[test]
    fn an_overflowed_cycle_index_closes_the_window_even_at_full_duty() {
        for (start, period) in [(-1e308, 1.0), (0.0, 0.25)] {
            let params = TraceParams {
                period,
                min_hold: 0.01,
                ..BASE_PARAMS
            };
            for u in [0.5, 1.0, 1.5, f64::INFINITY] {
                assert_eq!(
                    trace(params, &[(start, u), (1e308, u)]),
                    [true, false],
                    "start {start}, u {u}"
                );
            }
        }
    }
}
