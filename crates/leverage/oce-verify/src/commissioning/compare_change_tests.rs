use super::*;
use crate::number::Number;
use crate::{CompareLimits, OutputStatus};

fn settings() -> Comparing {
    Comparing {
        envelope: Envelope::AlignedGrid,
        role: FunnelReference::Engine,
        limits: CompareLimits::default(),
        bounds: true,
    }
}

fn plan<'a>(times: &'a [f64], reference: &'a [f64], test: &'a [f64]) -> ChangePlan<'a> {
    ChangePlan {
        path: "ratio",
        value_type: ValueType::Real,
        engine: Sampled {
            times,
            values: Values::Real(reference),
        },
        trend: Sampled {
            times,
            values: Values::Real(test),
        },
        window: (times[0], times[times.len() - 1]),
        max_gap: None,
        tolerances: PartialTolerances::EMPTY,
        indicators: &[],
        stretches: &[],
    }
}

#[test]
fn freshness_boundaries_split_both_real_envelopes() {
    for envelope in [Envelope::Funnel, Envelope::AlignedGrid] {
        for role in [FunnelReference::Engine, FunnelReference::Trend] {
            let comparing = Comparing {
                envelope,
                role,
                ..settings()
            };
            let mut p = plan(&[0., 3.], &[1., 4.], &[1., 4.]);
            p.max_gap = Some(1.);
            p.tolerances.written[0] = Some(Number::Integer(30));
            let (report, curves) = compare_change(&p, &comparing).unwrap();
            assert_eq!(report.status, OutputStatus::NoData);
            assert_eq!((report.compared, report.uncovered), (3, 0));
            let b = curves.bounds.unwrap();
            for curve in [&curves.errors, &b.reference, &b.test, &b.lower, &b.upper] {
                let expiry: Vec<_> = curve
                    .points()
                    .filter(|(x, _)| *x == 1.)
                    .map(|(_, y)| y.is_nan())
                    .collect();
                assert_eq!(expiry, [false, true]);
            }
            // At stop only the new pair counts. The old reference would
            // admit the unchanged test if horizontal support crossed the gap.
            match role {
                FunnelReference::Engine => p.trend.values = Values::Real(&[1., 1.]),
                FunnelReference::Trend => p.engine.values = Values::Real(&[1., 1.]),
            }
            let (report, _) = compare_change(&p, &comparing).unwrap();
            assert_eq!(report.status, OutputStatus::Fail);
            assert_eq!(report.first_exceedance_t, Some(3.));
            assert_eq!(report.exceedance_time_s.to_bits(), 0);

            // A seed expiring exactly at start is still judged once.
            p.window = (1., 3.);
            p.engine.values = Values::Real(&[2., 1.]);
            p.trend.values = Values::Real(&[1., 1.]);
            let (report, _) = compare_change(&p, &comparing).unwrap();
            assert_eq!(report.first_exceedance_t, Some(1.));
            assert_eq!(report.exceedance_time_s.to_bits(), 0);
        }
    }
}

#[test]
fn a_test_only_change_at_expiry_fails_but_one_ulp_later_is_stale() {
    for envelope in [Envelope::Funnel, Envelope::AlignedGrid] {
        let comparing = Comparing {
            envelope,
            role: FunnelReference::Trend,
            ..settings()
        };
        for value in [2., f64::INFINITY] {
            for (change, expected) in [
                (1., OutputStatus::Fail),
                (1_f64.next_up(), OutputStatus::NoData),
            ] {
                let times = [0., change, 2.];
                let engine = [1., value, value];
                let mut p = plan(&times, &engine, &[1.]);
                p.trend.times = &[0.];
                p.max_gap = Some(1.);
                let (report, _) = compare_change(&p, &comparing).unwrap();
                assert_eq!(report.status, expected);
                assert_eq!(report.worst.map(|x| x.t), (change == 1.).then_some(1.));
                // An eligible infinity fails every compared point, including
                // the preceding second. A finite jump fails only at expiry.
                let duration: f64 = if value.is_infinite() && change == 1. {
                    1.
                } else {
                    0.
                };
                assert_eq!(report.exceedance_time_s.to_bits(), duration.to_bits());
                if value.is_finite() {
                    assert_eq!(report.first_exceedance_t, (change == 1.).then_some(1.));
                }
            }
        }
    }
}

#[test]
fn input_outage_still_requires_distinct_unmasked_freshness_cuts() {
    // At 2^52 the shifted expiry and stop both round to 2^52 + 2.
    // Move the start two seconds later and the final half second survives.
    let far = -4_503_599_627_370_496.;
    for envelope in [Envelope::Funnel, Envelope::AlignedGrid] {
        let comparing = Comparing {
            envelope,
            ..settings()
        };
        for start in [far, far + 2.] {
            let times = [start, 1.];
            let mut p = plan(&times, &[1.; 2], &[1.; 2]);
            p.window = (start, 2.);
            let outage = [Stretch {
                from: start,
                until: None,
            }];
            p.stretches = &outage;
            let mask = IndicatorSeries {
                times: vec![start, 1.],
                values: vec![false, true],
            };
            let indicators = [&mask];
            p.indicators = &indicators;
            // Without maxGap an outage needs no comparison axis, even if
            // an actual engine frame at 1.5 collapses onto stop.
            let frames = [start, 1., 1.5];
            p.engine.times = &frames;
            p.engine.values = Values::Real(&[1.; 3]);
            let (report, _) = compare_change(&p, &comparing).unwrap();
            assert_eq!(report.status, OutputStatus::NoData);
            assert!(report.freshness.is_none());

            p.engine.times = &times;
            p.engine.values = Values::Real(&[1.; 2]);
            p.max_gap = Some(0.5);
            let result = compare_change(&p, &comparing);
            if start == far {
                let err = result.expect_err("expiry and stop collapse during input outage");
                assert_eq!(
                    (err.code(), err.cause(), err.path()),
                    ("replay-failed", Some("grid-not-increasing"), Some("ratio"))
                );
            } else {
                let (report, _) = result.unwrap();
                assert_eq!(
                    (report.status, report.compared, report.uncovered),
                    (OutputStatus::NoData, 0, 3)
                );
                let evidence = report.freshness.unwrap();
                assert_eq!(evidence.stale_time_s.to_bits(), 0.5_f64.to_bits());
                assert_eq!(
                    evidence.intervals,
                    [crate::StaleInterval {
                        from: 1.5,
                        from_inclusive: false,
                        to: 2.,
                        to_inclusive: true,
                    }]
                );
            }
        }
    }
}

#[test]
fn distinct_model_times_collapsing_on_the_window_clock_are_refused() {
    let start = -9_007_199_254_740_992.;
    let times = [start, 0., 2.];
    let mut p = plan(&times, &[1., f64::NAN, 1.], &[1.; 3]);
    p.max_gap = Some(1.);
    let mask = IndicatorSeries {
        times: vec![start],
        values: vec![false],
    };
    let indicators = [&mask];
    for envelope in [Envelope::Funnel, Envelope::AlignedGrid] {
        for role in [FunnelReference::Engine, FunnelReference::Trend] {
            let comparing = Comparing {
                envelope,
                role,
                ..settings()
            };
            let error = compare_change(&p, &comparing)
                .expect_err("expiry at 1 collapses onto 0 before NaN judgement");
            assert_eq!(
                (error.code(), error.cause(), error.path()),
                ("replay-failed", Some("grid-not-increasing"), Some("ratio"))
            );
            p.indicators = &indicators;
            let (report, _) = compare_change(&p, &comparing).unwrap();
            assert_eq!((report.status, report.compared), (OutputStatus::NoData, 0));
            p.indicators = &[];
            p.trend.times = &times[1..];
            let (report, curves) = compare_change(&p, &comparing).unwrap();
            assert!(curves.errors.is_empty());
            assert_eq!(report.last_sample_t, None);
            p.trend.times = &times;
        }
    }
    p.value_type = ValueType::Integer;
    p.engine.values = Values::Discrete(&[1; 3]);
    p.trend.values = Values::Discrete(&[1; 3]);
    let error = compare_change(
        &p,
        &Comparing {
            envelope: Envelope::Funnel,
            ..settings()
        },
    )
    .unwrap_err();
    assert_eq!(error.cause(), Some("grid-not-increasing"));
}

#[test]
fn a_gap_closes_at_its_left_limit_and_an_isolated_stop_has_no_predecessor() {
    let mut p = plan(
        &[100., 125., 130., 140.],
        &[0., 0., 999., 4.],
        &[0., 0., 999., 0.],
    );
    p.tolerances.written = [
        None,
        None,
        Some(Number::Real(0.5)),
        None,
        Some(Number::Real(1.)),
        Some(Number::Real(0.25)),
    ];
    let indicator = IndicatorSeries {
        times: vec![100., 130., 140.],
        values: vec![true, false, true],
    };
    let indicators = [&indicator];
    p.indicators = &indicators;
    for uncovered in [false, true] {
        if uncovered {
            p.indicators = &[];
            p.stretches = &[Stretch {
                from: 130.,
                until: Some(140.),
            }];
        }
        let (report, curves) = compare_change(&p, &settings()).unwrap();
        assert_eq!(report.first_exceedance_t, Some(140.));
        assert_eq!(report.worst.unwrap().exceedance, 3.);
        assert_eq!(report.exceedance_time_s.to_bits(), 0);
        assert_eq!(report.masked + report.uncovered, 1);
        let bounds = curves.bounds.unwrap();
        assert_eq!(bounds.reference.x(), &[0., 25., 30., 30., 40.]);
        assert_eq!(bounds.reference.y()[2], 0.);
        assert!(bounds.reference.y()[3].is_nan());
        assert_eq!(bounds.lower.y().last(), Some(&3.));
        assert_eq!(bounds.upper.y()[0], 1.);
    }
    p.stretches = &[Stretch {
        from: 130.,
        until: None,
    }];
    let (report, _) = compare_change(&p, &settings()).unwrap();
    // Last eligible observation at 25, held until 30: X=30, max width=30+15.
    assert_eq!(report.half_width.unwrap().max, 45.);
    assert_eq!(report.half_height.unwrap().max, 0.);
    p.stretches = &[Stretch {
        from: 100.,
        until: None,
    }];
    let (report, curves) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.status, OutputStatus::NoData);
    assert!(curves.bounds.is_none());
}

#[test]
fn a_terminal_jump_allows_intermediate_levels_but_a_test_only_change_fails() {
    let p = plan(&[0., 1.], &[0., 2.], &[0., 1.]);
    let (report, curves) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.status, OutputStatus::Pass);
    assert_eq!(curves.bounds.unwrap().upper.y(), &[0., 0., 2.]);
    let p = plan(&[0., 1.], &[0., 0.], &[0., 1.]);
    let (report, _) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.first_exceedance_t, Some(1.));
    assert_eq!(report.exceedance_time_s.to_bits(), 0);
}

#[test]
fn a_half_ulp_width_does_not_snap_to_a_one_ulp_late_test() {
    let times = [0., 1., 1_f64.next_up(), 2.];
    let mut p = plan(&times, &[0., 1., 1., 1.], &[0., 0., 1., 1.]);
    p.tolerances.written[0] = Some(Number::Real(f64::EPSILON / 2.));
    let (report, curves) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.first_exceedance_t, Some(1.));
    assert_eq!(report.exceedance_time_s.to_bits(), f64::EPSILON.to_bits());
    assert_eq!(curves.errors.y(), &[0., 0., 1., 0., 0.]);
}

#[test]
fn closed_early_and_late_edges_admit_equality_but_not_the_next_float() {
    for (t, expected) in [
        (9_f64.next_down(), OutputStatus::Fail),
        (9., OutputStatus::Pass),
        (11., OutputStatus::Pass),
        (11_f64.next_up(), OutputStatus::Fail),
    ] {
        let mut p = plan(&[0., 10., 20.], &[0., 1., 1.], &[0., 1., 1.]);
        let trend = [0., t, 20.];
        p.trend.times = &trend;
        p.tolerances.written[0] = Some(Number::Integer(1));
        let (report, _) = compare_change(&p, &settings()).unwrap();
        assert_eq!(report.status, expected);
        assert_eq!(
            report.exceedance_time_s.to_bits(),
            ((t - 10.).abs() - 1.).to_bits()
        );
    }
}

#[test]
fn signed_zero_carries_preserve_the_old_lower_bound_until_the_jump() {
    let p = plan(&[0., 1., 2.], &[-0., 0., 0.], &[0.; 3]);
    let (report, curves) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.status, OutputStatus::Pass);
    let bounds = curves.bounds.unwrap();
    assert_eq!(bounds.reference.x(), &[0., 1., 1., 2.]);
    assert_eq!(
        bounds
            .lower
            .y()
            .iter()
            .map(|y| y.to_bits())
            .collect::<Vec<_>>(),
        [-0_f64, -0., 0., 0.].map(f64::to_bits)
    );
}

#[test]
fn discrete_mismatch_requires_distinct_window_instants() {
    let eps = f64::EPSILON;
    let start = eps / 2.;
    let from = 1. + 2. * eps;
    let until = 1. + 3. * eps;
    let times = [start, from, until, 2.];
    let neighbor = [start, from, until.next_up(), 2.];
    for value_type in [ValueType::Boolean, ValueType::Integer] {
        let mut p = plan(&times, &[], &[]);
        p.value_type = value_type;
        p.engine.values = Values::Discrete(&[0, 1, 0, 0]);
        p.trend.values = Values::Discrete(&[0; 4]);
        let err = compare_change(&p, &settings()).unwrap_err();
        assert_eq!(
            (err.code(), err.cause()),
            ("replay-failed", Some("grid-not-increasing"))
        );

        // A missing seed still leaves the output empty.
        p.trend.times = &times[1..];
        p.trend.values = Values::Discrete(&[0; 3]);
        let (report, curves) = compare_change(&p, &settings()).unwrap();
        assert_eq!(report.status, OutputStatus::NoData);
        assert!(curves.errors.is_empty());

        p.trend.times = &times;
        p.trend.values = Values::Discrete(&[0; 4]);
        let mask = IndicatorSeries {
            times: vec![start],
            values: vec![false],
        };
        let indicators = [&mask];
        p.indicators = &indicators;
        let (report, _) = compare_change(&p, &settings()).unwrap();
        assert_eq!((report.status, report.masked), (OutputStatus::NoData, 4));

        // One float later, the shifted endpoints are two ulps apart.
        p.indicators = &[];
        p.engine.times = &neighbor;
        p.trend.times = &neighbor;
        let (report, curves) = compare_change(&p, &settings()).unwrap();
        assert_eq!(report.status, OutputStatus::Fail);
        assert_eq!(report.first_exceedance_t, Some(from));
        assert_eq!(report.exceedance_time_s.to_bits(), (2. * eps).to_bits());
        assert_eq!(curves.errors.y(), &[0., 1., 0., 0.]);
    }
}

#[test]
fn aligned_axis_validation_precedes_non_finite_engine_failure() {
    let eps = f64::EPSILON;
    let times = [eps / 2., 1. + 2. * eps, 1. + 3. * eps, 2.];
    let valid = [times[0], times[1], times[2].next_up(), times[3]];
    let mut p = plan(&times, &[0., f64::NAN, 1., 1.], &[0.; 4]);
    let error = compare_change(&p, &settings()).unwrap_err();
    assert_eq!(
        (error.code(), error.cause()),
        ("replay-failed", Some("grid-not-increasing"))
    );
    p.engine.times = &valid;
    p.trend.times = &valid;
    let (report, curves) = compare_change(&p, &settings()).unwrap();
    assert_eq!(report.status, OutputStatus::Fail);
    assert_eq!(report.first_exceedance_t, Some(valid[0]));
    let worst = report.worst.unwrap();
    assert_eq!((worst.t, worst.exceedance), (valid[1], f64::INFINITY));
    assert_eq!(curves.errors.y(), &[f64::INFINITY; 4]);
    assert!(curves.bounds.is_none());
}

#[test]
fn distinct_instants_lost_in_the_shift_are_refused_not_merged() {
    let times = [-1., 0., f64::from_bits(1), 1.];
    let p = plan(&times, &[0., 1., 0., 0.], &[0.; 4]);
    let error = compare_change(&p, &settings()).unwrap_err();
    assert_eq!(
        (error.code(), error.cause()),
        ("replay-failed", Some("grid-not-increasing"))
    );
}

#[test]
fn the_ends_of_the_stretches_are_each_from_and_each_closing_until_in_order() {
    let stretches = [
        Stretch {
            from: 5.0,
            until: Some(7.0),
        },
        Stretch {
            from: 9.0,
            until: None,
        },
    ];
    assert_eq!(stretch_ends(&stretches), [5.0, 7.0, 9.0]);
}
