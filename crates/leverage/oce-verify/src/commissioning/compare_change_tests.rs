use super::super::report::OutputStatus;
use super::*;
use crate::CompareLimits;

#[test]
fn an_invalid_engine_level_is_judged_at_expiry_but_not_one_ulp_after_it() {
    let settings = Comparing {
        envelope: Envelope::Funnel,
        role: FunnelReference::Trend,
        limits: CompareLimits::default(),
        bounds: true,
    };
    for (change, expected) in [
        (1., OutputStatus::Fail),
        (1.0_f64.next_up(), OutputStatus::NoData),
    ] {
        let plan = ChangePlan {
            path: "temp",
            value_type: ValueType::Real,
            engine: Sampled {
                times: &[0., change],
                values: Values::Real(&[1., f64::INFINITY]),
            },
            trend: Sampled {
                times: &[0.],
                values: Values::Real(&[1.]),
            },
            max_gap: Some(1.),
            window: (0., 2.),
            tolerances: PartialTolerances::default(),
            indicators: &[],
            stretches: &[],
        };
        let (report, _) = compare_change(&plan, &settings).expect("verdict");
        assert_eq!(report.status, expected);
        assert_eq!(report.worst.map(|x| x.t), (change == 1.).then_some(1.));
    }
}

#[test]
fn distinct_model_times_collapsing_on_the_window_clock_are_refused() {
    let settings = Comparing {
        envelope: Envelope::Funnel,
        role: FunnelReference::Engine,
        limits: CompareLimits::default(),
        bounds: false,
    };
    let start = -9_007_199_254_740_992.;
    let plan = ChangePlan {
        path: "stage",
        value_type: ValueType::Integer,
        engine: Sampled {
            times: &[start, 0.],
            values: Values::Discrete(&[1, 1]),
        },
        trend: Sampled {
            times: &[start, 0.],
            values: Values::Discrete(&[1, 1]),
        },
        max_gap: Some(1.),
        window: (start, 2.),
        tolerances: PartialTolerances::default(),
        indicators: &[],
        stretches: &[],
    };
    let error =
        compare_change(&plan, &settings).expect_err("0 and expiry at 1 coincide after shifting");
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
