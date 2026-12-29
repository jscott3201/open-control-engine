//! The limits that `LimitSlewRate` and `Ramp` take from their sources, value by value (issue
//! #1338). `Ramp` has them in its class rules and `LimitSlewRate` in `oce_blocks::PARAM_LIMITS`,
//! beside a class rule that `Td` is above 0.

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
    let td_limit = |class: &str, td: f64| {
        if class.ends_with("LimitSlewRate") && td <= 0.0 {
            "> 0"
        } else {
            ">= 0.000000000000001"
        }
    };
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
            // One finding also where the class rule and the limit both refuse the value.
            let limit = td_limit(class, td);
            assert_eq!(
                findings(vec![rp("raisingSlewRate", 1.0), rp("Td", td)]),
                [out_of_range(class, "Td", limit, td)]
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
                out_of_range(class, "Td", td_limit(class, 0.0), 0.0),
                out_of_range(class, "fallingSlewRate", FALLING, 1.0),
                out_of_range(class, "raisingSlewRate", RAISING, -1.0),
            ]
        );
    }
}

#[test]
fn a_time_constant_left_out_is_judged_by_the_value_it_takes() {
    let [(limiter, inputs), (ramp, ramp_inputs)] = SLEW_RATE_CLASSES;
    let origin = |raising: f64| {
        format!(
            "`Td` is left out, so it is `raisingSlewRate * 10.0` with `raisingSlewRate` = {raising}"
        )
    };
    let out_of_range = |raising: f64| {
        format!(
            "parameter-out-of-range: parameter `Td` on block `{limiter}` must be >= \
             0.000000000000001; got {}; {}",
            raising * 10.0,
            origin(raising)
        )
    };
    let infinite = |raising: f64| {
        format!(
            "non-finite-parameter: parameter `Td` on block `{limiter}` must be finite; got inf; {}",
            origin(raising)
        )
    };
    let smallest = 1e-16_f64;
    let largest = f64::MAX / 10.0;
    for (raising, findings) in [
        (smallest, vec![]),
        (
            smallest.next_down(),
            vec![out_of_range(smallest.next_down())],
        ),
        (1e-37, vec![out_of_range(1e-37)]),
        (largest, vec![]),
        (
            largest.next_up().next_up(),
            vec![infinite(largest.next_up().next_up())],
        ),
        (f64::MAX, vec![infinite(f64::MAX)]),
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
        // The same rate with a time constant of its own is inside the limits.
        assert_eq!(
            slew_rate_findings(limiter, inputs, given(Some(1.0))),
            Vec::<String>::new()
        );
        // `Ramp`, whose default is a thousandth of the rate, is not judged by it yet (#1346).
        assert_eq!(
            slew_rate_findings(ramp, ramp_inputs, given(None)),
            Vec::<String>::new()
        );
    }
}

/// The rate is the one value to correct. What the block works out from it is not judged, neither
/// the falling rate nor a time constant that is below zero or minus infinity.
#[test]
fn a_rate_outside_its_limit_is_the_only_finding() {
    let (limiter, inputs) = SLEW_RATE_CLASSES[0];
    for raising in [1e-37_f64.next_down(), 0.0, -0.0, -1.0, -1e308, f64::MIN] {
        assert_eq!(
            slew_rate_findings(limiter, inputs, vec![rp("raisingSlewRate", raising)]),
            [format!(
                "parameter-out-of-range: parameter `raisingSlewRate` on block `{limiter}` must be \
                 >= 0.0000000000000000000000000000000000001; got {raising}"
            )]
        );
    }
    // A value that is wrong on its own is still found beside it.
    let both = vec![rp("raisingSlewRate", -1.0), rp("fallingSlewRate", 1.0)];
    assert_eq!(slew_rate_findings(limiter, inputs, both).len(), 2);
}

/// A value of another kind is one finding, whichever rule makes it: the class's own for the rate
/// and `Td`, the rule about kinds for the falling rate.
#[test]
fn a_boolean_for_a_limited_parameter_is_one_finding() {
    let (limiter, inputs) = SLEW_RATE_CLASSES[0];
    for name in ["raisingSlewRate", "fallingSlewRate", "Td"] {
        let mut params = vec![
            rp("raisingSlewRate", 1.0),
            rp("fallingSlewRate", -1.0),
            rp("Td", 1.0),
        ];
        params.retain(|(given, _)| &**given != name);
        params.push((Arc::from(name), Value::Boolean(true)));
        let found = slew_rate_findings(limiter, inputs, params);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert!(found[0].contains(&format!("`{name}`")), "{found:?}");
        // Alone it hides nothing about the values that are left out.
        if name == "raisingSlewRate" {
            let alone = vec![(Arc::from(name), Value::Boolean(true))];
            assert_eq!(slew_rate_findings(limiter, inputs, alone), found);
        }
    }
}
