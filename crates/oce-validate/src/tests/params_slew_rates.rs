//! The limits that `LimitSlewRate` and `Ramp` take from their sources, value by value.

use super::common::*;

/// The two classes whose three parameters take one set of limits, with their input connectors.
const SLEW_RATE_CLASSES: [(&str, &[ValueType]); 2] = [
    ("CDL.Reals.LimitSlewRate", &[ValueType::Real]),
    ("CDL.Reals.Ramp", &[ValueType::Real, ValueType::Boolean]),
];

/// The findings of `validate` for one block of `class` that has `params`, one line each.
fn slew_rate_findings(
    class: &str,
    inputs: &[ValueType],
    params: Vec<(Arc<str>, Value)>,
) -> Vec<String> {
    let model = one_block_model(class, inputs, &[ValueType::Real], params);
    match validate(&model) {
        Ok(warnings) => {
            assert!(warnings.is_empty(), "{warnings:?}");
            Vec::new()
        }
        Err(err) => err
            .diagnostics
            .iter()
            .map(|diag| {
                assert_eq!(diag.severity, Severity::Error);
                format!("{}: {}", diag.code.as_str(), diag.message)
            })
            .collect(),
    }
}

#[test]
fn slew_rate_parameter_bounds_are_pinned() {
    let out_of_range = |class: &str, name: &str, limit: &str, got: f64| {
        format!(
            "parameter-out-of-range: parameter `{name}` on block `{class}` must be {limit}; got \
             {got}"
        )
    };
    const RAISING: &str = ">= 0.0000000000000000000000000000000000001";
    const FALLING: &str = "<= -0.0000000000000000000000000000000000001";
    const TD: &str = ">= 0.000000000000001";
    for (class, inputs) in SLEW_RATE_CLASSES {
        let findings = |params| slew_rate_findings(class, inputs, params);
        // The limits themselves are allowed, and only the raising rate has no default.
        for params in [
            vec![
                rp("raisingSlewRate", 1e-37),
                rp("fallingSlewRate", -1e-37),
                rp("Td", 1e-15),
            ],
            vec![rp("raisingSlewRate", 2.0)],
        ] {
            assert_eq!(findings(params), Vec::<String>::new(), "{class}");
        }
        assert_eq!(
            findings(Vec::new()),
            [format!(
                "missing-required-parameter: block `{class}` is missing required parameter \
                 `raisingSlewRate`"
            )]
        );
        // The value next to each limit, both zeros, a value of the other sign.
        for raising in [1e-37_f64.next_down(), 0.0, -0.0, -1.0] {
            assert_eq!(
                findings(vec![rp("raisingSlewRate", raising), rp("Td", 1.0)]),
                [out_of_range(class, "raisingSlewRate", RAISING, raising)]
            );
        }
        for falling in [(-1e-37_f64).next_up(), -0.0, 0.0, 1.0] {
            assert_eq!(
                findings(vec![
                    rp("raisingSlewRate", 1.0),
                    rp("fallingSlewRate", falling)
                ]),
                [out_of_range(class, "fallingSlewRate", FALLING, falling)]
            );
        }
        for td in [1e-15_f64.next_down(), 0.0, -0.0, -1.0] {
            assert_eq!(
                findings(vec![rp("raisingSlewRate", 1.0), rp("Td", td)]),
                [out_of_range(class, "Td", TD, td)]
            );
        }
        // Each parameter that is wrong has its own finding, in the order of the report.
        assert_eq!(
            findings(vec![
                rp("raisingSlewRate", -1.0),
                rp("fallingSlewRate", 1.0),
                rp("Td", 0.0),
            ]),
            [
                out_of_range(class, "Td", TD, 0.0),
                out_of_range(class, "fallingSlewRate", FALLING, 1.0),
                out_of_range(class, "raisingSlewRate", RAISING, -1.0),
            ]
        );
    }
}

#[test]
fn a_time_constant_left_out_is_judged_by_the_value_it_takes() {
    let [(limiter, inputs), (ramp, ramp_inputs)] = SLEW_RATE_CLASSES;
    let derived = |got: &str| {
        format!(
            "parameter-out-of-range: parameter `Td` on block `{limiter}` is left out and takes \
             its default `raisingSlewRate * 10.0`, which must be finite and >= \
             0.000000000000001; got {got}"
        )
    };
    let smallest = 1e-16_f64;
    let largest = f64::MAX / 10.0;
    for (raising, findings) in [
        (smallest, vec![]),
        (
            smallest.next_down(),
            vec![derived(&(smallest.next_down() * 10.0).to_string())],
        ),
        (largest, vec![]),
        (largest.next_up().next_up(), vec![derived("inf")]),
        (f64::MAX, vec![derived("inf")]),
    ] {
        let given = |td: Option<f64>| {
            let mut params = vec![rp("raisingSlewRate", raising)];
            params.extend(td.map(|td| rp("Td", td)));
            params
        };
        assert_eq!(
            slew_rate_findings(limiter, inputs, given(None)),
            findings,
            "{raising:e}"
        );
        // The same rate with a time constant of its own is inside the limits, and `Ramp`, whose
        // default is a thousandth of the rate, keeps the default it had.
        assert_eq!(
            slew_rate_findings(limiter, inputs, given(Some(1.0))),
            Vec::<String>::new()
        );
        assert_eq!(
            slew_rate_findings(ramp, ramp_inputs, given(None)),
            Vec::<String>::new()
        );
    }
    // A rate outside its own limit has that finding alone.
    assert_eq!(
        slew_rate_findings(limiter, inputs, vec![rp("raisingSlewRate", 0.0)]).len(),
        1
    );
}
