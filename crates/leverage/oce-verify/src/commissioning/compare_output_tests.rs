use super::super::report::MAX_MASKED_EXCEEDANCE;
use super::*;

use Fate::{Compared, Masked, Uncovered};

#[test]
fn sampled_endpoint_exports_use_the_same_interpolation_as_the_verdict() {
    let times = &[0.0, 0.5, 1.0];
    let plan = OutputPlan {
        path: "ramp",
        value_type: ValueType::Real,
        engine: Sampled {
            times,
            values: Values::Real(&[0.0, 1.0, 0.0]),
        },
        trend: Sampled {
            times,
            values: Values::Real(&[1.0, 1.0, 0.0]),
        },
        instants: times,
        time: WindowTime::new(0.0),
        tolerances: PartialTolerances::default(),
        active: &[true, true, false],
        uncovered: &[false; 3],
    };
    // Funnel's interpolation guard sees .5 * 1e-10 as zero. The upper
    // bound stays at its first corner's height instead of rising to 3e-10.
    for (envelope, height) in [(Envelope::Funnel, 1e-10), (Envelope::AlignedGrid, 0.0)] {
        let settings = Comparing {
            envelope,
            role: FunnelReference::Engine,
            limits: CompareLimits::default(),
            bounds: true,
        };
        let (report, curves) = compare_output(&plan, &settings).expect("judged");
        assert_eq!(report.worst.expect("early rise").exceedance, 1.0 - height);
        assert_eq!(curves.bounds.expect("kept").upper.y()[0], height);
    }
}

#[test]
fn an_invalid_level_masked_then_held_into_an_uncovered_stretch_is_never_judged() {
    use super::super::compare_change::{ChangePlan, compare_change};
    use super::super::drive::Stretch;
    use super::super::indicator_mask::IndicatorSeries;

    let times = [0.0, 1.0, 2.0, 3.0];
    let indicator = IndicatorSeries {
        times: vec![0.0, 1.0, 2.0],
        values: vec![true, false, true],
    };
    for bad in [f64::NAN, f64::INFINITY, -f64::INFINITY, 2e301] {
        let values = [1.0, bad, 1.0];
        let plan = OutputPlan {
            path: "ratio",
            value_type: ValueType::Real,
            engine: Sampled {
                times: &[0.0, 1.0, 3.0],
                values: Values::Real(&values),
            },
            trend: Sampled {
                times: &times,
                values: Values::Real(&[1.0; 4]),
            },
            instants: &times,
            time: WindowTime::new(0.0),
            tolerances: PartialTolerances::default(),
            active: &[true, false, true, true],
            uncovered: &[false, false, true, false],
        };
        let steps = ChangePlan {
            path: plan.path,
            value_type: plan.value_type,
            engine: plan.engine,
            trend: plan.trend,
            window: (0.0, 3.0),
            tolerances: plan.tolerances,
            indicators: &[&indicator],
            stretches: &[Stretch {
                from: 2.0,
                until: Some(3.0),
            }],
        };
        let settings = Comparing {
            envelope: Envelope::Funnel,
            role: FunnelReference::Engine,
            limits: CompareLimits::default(),
            bounds: true,
        };
        for result in [
            compare_change(&steps, &settings),
            compare_output(&plan, &settings),
            compare_output(
                &plan,
                &Comparing {
                    envelope: Envelope::AlignedGrid,
                    ..settings
                },
            ),
        ] {
            let (report, curves) = result.expect("invalid samples are ineligible");
            assert_eq!(report.status, OutputStatus::Pass);
            assert_eq!(
                (report.compared, report.masked, report.uncovered),
                (2, 1, 1)
            );
            assert_eq!(report.worst, None);
            assert_eq!(curves.errors.to_csv(), "x,y\n0,0\n1,nan\n2,nan\n3,0\n");
            let bounds = curves.bounds.expect("two eligible observations");
            for bound in [bounds.lower, bounds.upper] {
                assert_eq!(bound.points().filter(|(x, _)| *x == 3.0).count(), 1);
                assert!(
                    bound
                        .y()
                        .iter()
                        .all(|v| v.is_nan() || (v - 1.0).abs() < 1e-9)
                );
            }
        }
    }
}

#[test]
fn two_to_the_thousand_is_the_out_of_range_bound() {
    assert_eq!(MAX_ENGINE_MAGNITUDE, 2.0_f64.powi(1000));
    assert_eq!(MAX_ENGINE_MAGNITUDE.to_bits(), 0x7e70_0000_0000_0000);
}

#[test]
fn the_time_in_exceedance_adds_the_step_to_the_next_instant_and_the_last_adds_nothing() {
    let times = [0.0, 1.0, 3.0, 6.0];
    let fates = [Compared, Compared, Compared, Compared];
    let verdict = verdict(&times, &times, &fates, &[0.0, 0.5, 0.0, 0.25]);
    assert_eq!(verdict.status, OutputStatus::Fail);
    // 1 -> 3 counts 2; the last instant adds nothing.
    assert_eq!(verdict.exceedance_time_s, 2.0);
    assert_eq!(verdict.first, Some(1.0));
    assert_eq!(
        verdict.worst,
        Some(Exceedance {
            t: 1.0,
            exceedance: 0.5
        })
    );
}

#[test]
fn the_figures_name_recorded_instants_and_a_duration_is_a_difference_on_the_axis() {
    // Issue #795: the instants are recorded model seconds; the axis is the same instants since
    // the window's start, which is what a duration is measured on. Here the two disagree on
    // purpose: the time outside is 0.25, the axis's step, never 1e12 + 3 - (1e12 + 1).
    let times = [1e12, 1e12 + 1.0, 1e12 + 3.0];
    let axis = [0.0, 0.75, 1.0];
    let verdict = verdict(&times, &axis, &[Compared; 3], &[0.0, 0.5, 0.0]);
    assert_eq!(verdict.exceedance_time_s, 0.25);
    assert_eq!(verdict.first, Some(1e12 + 1.0));
    assert_eq!(verdict.worst.map(|w| w.t), Some(1e12 + 1.0));
    let masked = verdict_of_mask(&times, &axis);
    assert_eq!(
        masked,
        [MaskedInterval {
            from: 1e12,
            to: 1e12 + 1.0
        }]
    );
}

/// The masked intervals over `times` with the first two instants masked.
fn verdict_of_mask(times: &[f64], axis: &[f64]) -> Vec<MaskedInterval> {
    verdict(times, axis, &[Masked, Masked, Compared], &[0.0; 3])
        .masked_intervals
        .0
}

#[test]
fn the_worst_is_the_earliest_instant_with_the_largest_exceedance() {
    let times = [0.0, 1.0, 2.0];
    let verdict = verdict(&times, &times, &[Compared; 3], &[0.5, 0.75, 0.75]);
    assert_eq!(
        verdict.worst,
        Some(Exceedance {
            t: 1.0,
            exceedance: 0.75
        })
    );
}

#[test]
fn masked_and_uncovered_instants_never_fail_and_never_count_as_compared() {
    let times = [0.0, 1.0, 2.0, 3.0];
    let fates = [Masked, Uncovered, Compared, Masked];
    let verdict = verdict(&times, &times, &fates, &[9.0, f64::NAN, 0.0, 9.0]);
    assert_eq!(verdict.status, OutputStatus::Pass);
    assert_eq!(verdict.worst, None);
    assert_eq!(verdict.first, None);
    assert_eq!(verdict.exceedance_time_s, 0.0);
}

#[test]
fn nothing_compared_is_no_data_never_pass() {
    let gated = verdict(
        &[0.0, 1.0],
        &[0.0, 1.0],
        &[Masked, Uncovered],
        &[0.0, f64::NAN],
    );
    assert_eq!(gated.status, OutputStatus::NoData);
    let empty = verdict(&[], &[], &[], &[]);
    assert_eq!(empty.status, OutputStatus::NoData);
}

#[test]
fn a_masked_run_is_its_first_and_last_instant_and_any_other_fate_ends_it() {
    let times = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let fates = [Masked, Masked, Compared, Masked, Uncovered, Masked, Masked];
    let verdict = verdict(&times, &times, &fates, &[0.0; 7]);
    let (intervals, total) = verdict.masked_intervals;
    assert_eq!(total, 3);
    assert_eq!(
        intervals,
        [
            MaskedInterval { from: 0.0, to: 1.0 },
            MaskedInterval { from: 3.0, to: 3.0 },
            MaskedInterval { from: 5.0, to: 6.0 },
        ]
    );
}

#[test]
fn masked_intervals_are_capped_with_their_total() {
    let n = MAX_MASKED_INTERVALS + 1;
    let times: Vec<f64> = (0..2 * n).map(|k| k as f64).collect();
    let fates: Vec<Fate> = (0..2 * n)
        .map(|k| if k % 2 == 0 { Masked } else { Compared })
        .collect();
    let verdict = verdict(&times, &times, &fates, &vec![0.0; 2 * n]);
    assert_eq!(verdict.masked_intervals.0.len(), MAX_MASKED_INTERVALS);
    assert_eq!(verdict.masked_intervals.1, n as u64);
}

#[test]
fn an_infinite_exceedance_fails_and_adds_its_step() {
    let verdict = verdict(
        &[0.0, 2.0],
        &[0.0, 2.0],
        &[Compared; 2],
        &[f64::INFINITY, f64::INFINITY],
    );
    assert_eq!(verdict.status, OutputStatus::Fail);
    assert_eq!(verdict.exceedance_time_s, 2.0);
}

#[test]
fn masked_exceedances_are_capped_at_16_with_their_total() {
    let all: Vec<Exceedance> = (0..=MAX_MASKED_EXCEEDANCE)
        .map(|k| Exceedance {
            t: k as f64,
            exceedance: 1.0,
        })
        .collect();
    let (kept, total) = capped(all, MAX_MASKED_EXCEEDANCE);
    assert_eq!((kept.len(), total), (16, 17));
    assert_eq!(kept[15].t, 15.0, "the first in time order are kept");
}
