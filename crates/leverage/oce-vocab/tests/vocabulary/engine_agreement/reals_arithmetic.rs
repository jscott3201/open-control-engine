//! Scalar Real notes. Exercise finite frame inputs, including values just outside a
//! function's mathematical domain. Pin the returned bits and warnings separately.

use super::{Engine, ROOT, Value, assert_real, complete, execute, loaded, one_block, real};
use oce_api::RuntimeWarningCode::{self, Atan2BothZero, LogDomain};
use oce_api::{
    ExecutionMode, NumericExpression, NumericKind, NumericOrigin, NumericPass, NumericSite, OcError,
};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, LN_2, PI};

const NAN: f64 = f64::from_bits(0x7ff8_0000_0000_0000);

pub(super) fn expression(name: &str) -> NumericSite {
    NumericSite::Expression(
        *NumericExpression::ALL
            .iter()
            .find(|e| e.as_str() == name)
            .unwrap(),
    )
}

fn sample(
    path: &str,
    engine: &mut Engine,
    step: usize,
    inputs: &[(&str, Value)],
    want: f64,
    warning: Option<RuntimeWarningCode>,
) {
    let frame = if want.is_finite() {
        complete(engine, step as f64, inputs)
    } else {
        let (kind, site) = match path {
            "CDL.Reals.Average" => (NumericKind::PositiveInfinity, expression("sum")),
            "CDL.Reals.Modulo" => (NumericKind::PositiveInfinity, expression("quotient")),
            _ if want.is_nan() => (NumericKind::Nan, NumericSite::Output(0)),
            _ if want.is_sign_negative() => (NumericKind::NegativeInfinity, NumericSite::Output(0)),
            _ => (NumericKind::PositiveInfinity, NumericSite::Output(0)),
        };
        numeric_refusal(engine, path, step as f64, inputs, kind, site);
        // These invalid scalar cases have no parameters or history. Only explicit
        // reference execution publishes their IEEE results and accompanying warnings.
        let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
        let _ = reference.load_cxf(&one_block(path, &[], None)).unwrap();
        complete(&mut reference, step as f64, inputs)
    };
    let [(name, got)] = frame.outputs() else {
        panic!("one scalar output")
    };
    assert_eq!(name, &format!("{ROOT}.yOut"));
    assert_real(got, want);
    let codes: Vec<_> = frame.diagnostics().iter().map(|d| d.code).collect();
    assert_eq!(codes, warning.into_iter().collect::<Vec<_>>(), "{inputs:?}");
}

pub(super) fn numeric_refusal(
    engine: &mut Engine,
    path: &str,
    time: f64,
    inputs: &[(&str, Value)],
    kind: NumericKind,
    site: NumericSite,
) {
    let error = execute(engine, time, inputs).expect_err("checked frame must refuse");
    let OcError::Numeric { fault, .. } = error else {
        panic!("{path}: {error:?}")
    };
    assert_eq!(fault.kind, kind, "{path}");
    let NumericOrigin::Block {
        class,
        pass: NumericPass::Emit,
        site: observed,
        ..
    } = fault.origin
    else {
        panic!("{fault:?}")
    };
    assert_eq!(class, path);
    assert_eq!(observed, site);
}

fn unary(path: &str, params: &[(&str, Value)], cases: &[(f64, f64)]) {
    let mut engine = loaded(path, params);
    for (step, &(u, want)) in cases.iter().enumerate() {
        sample(path, &mut engine, step, &[("u", real(u))], want, None);
    }
}

fn binary(path: &str, cases: &[(f64, f64, f64)]) {
    let mut engine = loaded(path, &[]);
    for (step, &(a, b, want)) in cases.iter().enumerate() {
        sample(
            path,
            &mut engine,
            step,
            &[("u1", real(a)), ("u2", real(b))],
            want,
            None,
        );
    }
}

#[test]
fn finite_operands_can_lose_a_count_or_overflow_before_scaling() {
    let exact = 9_007_199_254_740_992.0;
    binary(
        "CDL.Reals.Add",
        &[(exact, 1.0, exact), (exact, 2.0, 9_007_199_254_740_994.0)],
    );
    binary(
        "CDL.Reals.Multiply",
        &[
            (f64::MAX, 1.0, f64::MAX),
            (f64::MAX, 2.0, f64::INFINITY),
            (-2.0, 0.0, -0.0),
        ],
    );
    binary(
        "CDL.Reals.Average",
        &[
            (2.0, 6.0, 4.0),
            (f64::MAX, -f64::MAX, 0.0),
            (f64::MAX, f64::MAX, f64::INFINITY),
        ],
    );
}

#[test]
fn offsets_shift_the_zero_crossing_while_negative_gains_reverse_sign() {
    unary(
        "CDL.Reals.AddParameter",
        &[("p", real(-2.5))],
        &[(0.0, -2.5), (2.5, 0.0), (3.0, 0.5)],
    );
    unary(
        "CDL.Reals.MultiplyByParameter",
        &[("k", real(-2.5))],
        &[(-2.0, 5.0), (0.0, -0.0), (2.0, -5.0)],
    );
}

#[test]
fn extrema_and_magnitude_resolve_signed_zero_differently() {
    unary(
        "CDL.Reals.Abs",
        &[],
        &[(-3.0, 3.0), (-0.0, 0.0), (0.0, 0.0)],
    );
    binary(
        "CDL.Reals.Min",
        &[(-0.0, 0.0, -0.0), (0.0, -0.0, -0.0), (2.0, -3.0, -3.0)],
    );
    binary(
        "CDL.Reals.Max",
        &[(-0.0, 0.0, 0.0), (0.0, -0.0, 0.0), (-2.0, -3.0, -2.0)],
    );
}

#[test]
fn negative_divisors_use_floor_and_zero_has_no_remainder() {
    binary(
        "CDL.Reals.Modulo",
        &[
            (-5.0, 3.0, 1.0),
            (3.0, -5.0, -2.0),
            (5.0, -3.0, -1.0),
            (5.0, 0.0, NAN),
        ],
    );
}

#[test]
fn decimal_ties_and_zero_take_the_signed_branches() {
    unary(
        "CDL.Reals.Round",
        &[("n", Value::Integer(1))],
        &[
            (1.24, 1.2),
            (1.25, 1.3),
            (-1.25, -1.3),
            (-1.24, -1.2),
            (0.0, -0.0),
        ],
    );
}

#[test]
fn square_root_preserves_negative_zero_but_not_negative_values() {
    unary(
        "CDL.Reals.Sqrt",
        &[],
        &[(-1.0, NAN), (-0.0, -0.0), (0.0, 0.0), (4.0, 2.0)],
    );
}

#[test]
fn radian_inputs_distinguish_quarter_and_half_turns() {
    unary(
        "CDL.Reals.Sin",
        &[],
        &[(-FRAC_PI_2, -1.0), (-0.0, -0.0), (FRAC_PI_2, 1.0)],
    );
    unary("CDL.Reals.Cos", &[], &[(0.0, 1.0), (PI, -1.0), (-PI, -1.0)]);
    // The binary64 approximation to pi/4 is just below the mathematical angle.
    let below_one = f64::from_bits(0x3fef_ffff_ffff_ffff);
    unary(
        "CDL.Reals.Tan",
        &[],
        &[(-FRAC_PI_4, -below_one), (0.0, 0.0), (FRAC_PI_4, below_one)],
    );
}

#[test]
fn inverse_angles_include_endpoints_without_clamping() {
    let outside = 1.0 + f64::EPSILON;
    unary(
        "CDL.Reals.Asin",
        &[],
        &[
            (-outside, NAN),
            (-1.0, -FRAC_PI_2),
            (0.0, 0.0),
            (1.0, FRAC_PI_2),
            (outside, NAN),
        ],
    );
    unary(
        "CDL.Reals.Acos",
        &[],
        &[
            (-outside, NAN),
            (-1.0, PI),
            (0.0, FRAC_PI_2),
            (1.0, 0.0),
            (outside, NAN),
        ],
    );
    unary(
        "CDL.Reals.Atan",
        &[],
        &[(-1.0, -FRAC_PI_4), (-0.0, -0.0), (1.0, FRAC_PI_4)],
    );
}

#[test]
fn vertical_coordinate_comes_first_and_the_origin_warns() {
    let mut engine = loaded("CDL.Reals.Atan2", &[]);
    for (step, (a, b, y, warning)) in [
        (1.0, 0.0, FRAC_PI_2, None),
        (0.0, 1.0, 0.0, None),
        (0.0, -1.0, PI, None),
        (-0.0, -1.0, -PI, None),
        (0.0, 0.0, 0.0, Some(Atan2BothZero)),
        (-0.0, -0.0, -PI, Some(Atan2BothZero)),
    ]
    .into_iter()
    .enumerate()
    {
        sample(
            "CDL.Reals.Atan2",
            &mut engine,
            step,
            &[("u1", real(a)), ("u2", real(b))],
            y,
            warning,
        );
    }
}

#[test]
fn exponential_extremes_and_logarithm_domains_have_distinct_results() {
    unary(
        "CDL.Reals.Exp",
        &[],
        &[(-1000.0, 0.0), (0.0, 1.0), (710.0, f64::INFINITY)],
    );
    for (path, positive, y) in [
        ("CDL.Reals.Log", 2.0, LN_2),
        ("CDL.Reals.Log10", 100.0, 2.0),
    ] {
        let mut engine = loaded(path, &[]);
        for (step, (u, want, warning)) in [
            (-1.0, NAN, Some(LogDomain)),
            (0.0, f64::NEG_INFINITY, Some(LogDomain)),
            (1.0, 0.0, None),
            (positive, y, None),
        ]
        .into_iter()
        .enumerate()
        {
            sample(path, &mut engine, step, &[("u", real(u))], want, warning);
        }
    }
}
