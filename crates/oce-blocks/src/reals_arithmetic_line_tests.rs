//! The `CDL.Reals.Line` support-point warning: upstream `Line.mo`'s warning-level `x2 > x1`
//! assert (lines 35-39 of the pinned file), active while either limit is on. Each case checks
//! the warnings one evaluation raises and that raising them changes no output bit, against the
//! same evaluation through a sink that drops them. The outputs themselves are pinned in
//! `reals_arithmetic_tests`.

use std::cell::RefCell;

use oce_model::{BlockId, ParamTable, Value};

use super::Line;
use crate::{Block, Ctx, Diagnostics, NoopDiagnostics, RuntimeWarningCode, lookup};

const CLASS: &str = "CDL.Reals.Line";
const MESSAGE: &str = "x2 must be bigger than x1";
const BLOCK: u32 = 7;

/// One recorded warning: source, block index, code, message and the bits of its time.
type Warning = (String, u32, RuntimeWarningCode, String, u64);

#[derive(Default)]
struct Recorded {
    warnings: RefCell<Vec<Warning>>,
}

impl Diagnostics for Recorded {
    fn warn(&self, source: &str, index: u32, code: RuntimeWarningCode, message: &str, t: f64) {
        self.warnings.borrow_mut().push((
            source.to_owned(),
            index,
            code,
            message.to_owned(),
            t.to_bits(),
        ));
    }
}

const fn gates(limit_below: bool, limit_above: bool) -> Line {
    Line {
        limit_below,
        limit_above,
    }
}

/// The three gate settings under which upstream asserts `x2 > x1`.
const CHECKING: [Line; 3] = [gates(true, true), gates(true, false), gates(false, true)];

fn output_bits(line: &dyn Block, cx: &Ctx<'_>, inputs: [f64; 5]) -> u64 {
    let values = inputs.map(Value::Real);
    let mut out = None;
    line.step_algebraic(cx, &values, &mut |port, value| {
        assert_eq!(port, 0, "Line has one output");
        assert!(out.replace(value).is_none(), "Line emits its output once");
    });
    match out.expect("Line emits its output") {
        Value::Real(y) => y.to_bits(),
        other => panic!("expected a Real output, got {other:?}"),
    }
}

/// Evaluate `line` once at model time `t` on `[x1, f1, x2, f2, u]` and return its warnings,
/// after checking that the output equals the same evaluation's with the warnings dropped.
fn warnings(line: &dyn Block, t: f64, inputs: [f64; 5]) -> Vec<Warning> {
    let recorded = Recorded::default();
    let observed = output_bits(
        line,
        &Ctx::new(t, &recorded).for_block(BlockId(BLOCK)),
        inputs,
    );
    let silent = output_bits(line, &Ctx::new(t, &NoopDiagnostics), inputs);
    assert_eq!(
        observed, silent,
        "the warning changes no output bit: {inputs:?}"
    );
    recorded.warnings.into_inner()
}

fn expected(t: f64) -> Warning {
    (
        CLASS.to_owned(),
        BLOCK,
        RuntimeWarningCode::LineSupportPointsNotIncreasing,
        MESSAGE.to_owned(),
        t.to_bits(),
    )
}

/// Assert that every checking gate setting warns exactly once for `x1`, `x2`, and that both
/// limits off stays silent, whatever `f1`, `f2` and `u` are.
fn warns_only_while_checking(x1: f64, x2: f64) {
    for (f1, f2, u) in [(0.0, 10.0, 1.0), (4.0, -4.0, f64::NAN)] {
        let inputs = [x1, f1, x2, f2, u];
        for line in &CHECKING {
            assert_eq!(
                warnings(line, 0.0, inputs),
                [expected(0.0)],
                "{line:?} {inputs:?}"
            );
        }
        assert!(
            warnings(&gates(false, false), 0.0, inputs).is_empty(),
            "{inputs:?}"
        );
    }
}

fn never_warns(x1: f64, x2: f64) {
    for line in CHECKING.iter().chain(&[gates(false, false)]) {
        for inputs in [
            [x1, 0.0, x2, 10.0, 1.0],
            [x1, f64::INFINITY, x2, f64::NAN, f64::NAN],
        ] {
            assert!(
                warnings(line, 0.0, inputs).is_empty(),
                "{line:?} {inputs:?}"
            );
        }
    }
}

#[test]
fn equal_support_points_warn_while_either_limit_is_on() {
    for x in [3.0, -2.5, f64::MIN_POSITIVE, 5e-324, f64::MAX] {
        warns_only_while_checking(x, x);
    }
}

#[test]
fn signed_zero_support_points_are_equal_and_warn() {
    warns_only_while_checking(0.0, -0.0);
    warns_only_while_checking(-0.0, 0.0);
    warns_only_while_checking(-0.0, -0.0);
}

#[test]
fn a_falling_support_order_warns_while_either_limit_is_on() {
    warns_only_while_checking(5.0, 2.0);
    warns_only_while_checking(1.0, 1.0 - f64::EPSILON / 2.0);
    warns_only_while_checking(5e-324, 0.0);
    warns_only_while_checking(f64::MAX, -f64::MAX);
}

#[test]
fn a_nan_support_point_warns_because_the_comparison_is_false() {
    let negative_nan = -f64::NAN;
    for (x1, x2) in [
        (f64::NAN, 2.0),
        (1.0, f64::NAN),
        (f64::NAN, f64::NAN),
        (negative_nan, 2.0),
        (1.0, negative_nan),
    ] {
        warns_only_while_checking(x1, x2);
    }
}

#[test]
fn infinite_support_points_compare_as_ordered_values() {
    warns_only_while_checking(f64::INFINITY, f64::INFINITY);
    warns_only_while_checking(f64::NEG_INFINITY, f64::NEG_INFINITY);
    warns_only_while_checking(f64::INFINITY, f64::NEG_INFINITY);
    warns_only_while_checking(f64::INFINITY, 0.0);
    never_warns(f64::NEG_INFINITY, f64::INFINITY);
    never_warns(0.0, f64::INFINITY);
    never_warns(f64::NEG_INFINITY, 0.0);
}

#[test]
fn increasing_support_points_never_warn_whatever_the_other_inputs() {
    never_warns(2.0, 6.0);
    never_warns(-0.0, 5e-324);
    never_warns(0.0, 5e-324);
    never_warns(1.0, 1.0 + f64::EPSILON);
    never_warns(-f64::MAX, f64::MAX);
}

#[test]
fn the_warning_repeats_on_every_evaluation_with_each_frame_time() {
    // No warn-once state: the block is stateless, as upstream's assert is.
    let line = Line::default();
    assert!(!line.signature().stateful);
    assert_eq!(line.state_len(), 0);
    let times = [0.0, 60.0, 60.0, 61.5, -0.0];
    let raised: Vec<_> = times
        .iter()
        .flat_map(|&t| warnings(&line, t, [5.0, 0.0, 2.0, 10.0, 3.0]))
        .collect();
    let expected: Vec<_> = times.iter().map(|&t| expected(t)).collect();
    assert_eq!(raised, expected);
}

#[test]
fn a_silent_frame_between_two_warning_frames_raises_nothing() {
    let line = Line::default();
    assert_eq!(
        warnings(&line, 0.0, [5.0, 0.0, 2.0, 10.0, 3.0]),
        [expected(0.0)]
    );
    assert!(warnings(&line, 1.0, [2.0, 0.0, 5.0, 10.0, 3.0]).is_empty());
    assert_eq!(
        warnings(&line, 2.0, [2.0, 0.0, 2.0, 10.0, 3.0]),
        [expected(2.0)]
    );
}

#[test]
fn the_registered_line_warns_by_its_bound_limits() {
    let make = lookup(CLASS).expect("Line is registered").make;
    for (below, above, warns) in [
        (None, None, true),
        (Some(true), Some(true), true),
        (Some(true), Some(false), true),
        (Some(false), Some(true), true),
        (Some(false), None, true),
        (Some(false), Some(false), false),
    ] {
        let params = ParamTable {
            values: [("limitBelow", below), ("limitAbove", above)]
                .into_iter()
                .filter_map(|(name, on)| on.map(|on| (name.into(), Value::Boolean(on))))
                .collect(),
        };
        let line = make(&params);
        let raised = warnings(line.as_ref(), 3.0, [4.0, 1.0, 4.0, 2.0, 0.0]);
        let expected = if warns {
            vec![expected(3.0)]
        } else {
            Vec::new()
        };
        assert_eq!(
            raised, expected,
            "limitBelow {below:?}, limitAbove {above:?}"
        );
    }
}

#[test]
fn the_class_lists_its_one_warning_code() {
    assert_eq!(
        RuntimeWarningCode::for_class(CLASS),
        [RuntimeWarningCode::LineSupportPointsNotIncreasing]
    );
    assert_eq!(
        RuntimeWarningCode::LineSupportPointsNotIncreasing.as_str(),
        "line-support-points-not-increasing"
    );
    assert_eq!(
        RuntimeWarningCode::parse("line-support-points-not-increasing"),
        Some(RuntimeWarningCode::LineSupportPointsNotIncreasing)
    );
}
