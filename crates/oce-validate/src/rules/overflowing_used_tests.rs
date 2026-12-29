//! A value that a block would run on in place of a given one, where it overflows (issues #1428 and
//! #1453).

use std::sync::Arc;

use oce_blocks::{
    PARAM_LIMITS, ParamLimits, ParamRule, UsedParameterValue, lookup, used_parameter_values,
};
use oce_diag::Diagnostic;
use oce_model::{BlockId, BlockInstance, ModelGraph, ParamTable, Value};

use super::{check_block, judge_values};
use crate::findings::Findings;
use crate::{validate_changed_parameters, validate_model_parameters};

const PULSE: &str = "CDL.Logical.VariablePulse";
/// 2.02 times it is `f64::MAX`, and 2.02 times the next double is infinite.
const LONGEST: f64 = 8.899470964664929e307;

fn pulse(values: &[(&str, Value)]) -> BlockInstance {
    let values = values.iter();
    BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(PULSE),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable {
            values: values
                .map(|(name, v)| (Arc::from(*name), v.clone()))
                .collect(),
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:block")),
    }
}

fn reals(period: f64, hold: f64) -> BlockInstance {
    pulse(&[
        ("period", Value::Real(period)),
        ("minTruFalHol", Value::Real(hold)),
    ])
}

fn findings(block: &BlockInstance, limits: &[ParamLimits]) -> Vec<Diagnostic> {
    let mut found = Findings::default();
    check_block(block, limits, &mut found);
    found.to_vec()
}

fn codes(block: &BlockInstance) -> Vec<(&'static str, &'static str)> {
    let found = findings(block, PARAM_LIMITS);
    let code = |found: &Diagnostic| (found.severity.as_str(), found.code.as_str());
    found.iter().map(code).collect()
}

const OVERFLOWS: (&str, &str) = ("error", "non-finite-parameter");
const SHORT_PERIOD: (&str, &str) = ("warning", "parameter-out-of-range");
const OUT_OF_RANGE: (&str, &str) = ("error", "parameter-out-of-range");
const WRONG_KIND: (&str, &str) = ("error", "parameter-kind-mismatch");

#[test]
fn a_hold_time_is_refused_from_the_double_on_whose_used_period_overflows() {
    for period in [f64::MIN, -4.0, 0.0, 4.0, 1.7e308] {
        assert_eq!(codes(&reals(period, LONGEST)), [SHORT_PERIOD], "{period:e}");
        assert_eq!(codes(&reals(period, LONGEST.next_up())), [OVERFLOWS]);
    }
    for period in [2.0 * LONGEST, 1.79e308, f64::MAX] {
        assert_eq!(codes(&reals(period, LONGEST)), [], "{period:e}");
        assert_eq!(codes(&reals(period, LONGEST.next_up())), [OVERFLOWS]);
    }
    assert_eq!(codes(&reals(1.79e308, 8.95e307)), [OVERFLOWS]);
    // No Integer is that large.
    let largest = [
        ("period", Value::Integer(4)),
        ("minTruFalHol", Value::Integer(1 << 53)),
    ];
    assert_eq!(codes(&pulse(&largest)), [SHORT_PERIOD]);
}

/// The refusal needs no row in the table of limits: it holds for each class with a used value.
#[test]
fn the_refusal_needs_no_row_and_takes_the_place_of_the_warning() {
    for block in [reals(4.0, 1e308), reals(1.79e308, 8.95e307)] {
        let found = findings(&block, &[]);
        assert_eq!(found, findings(&block, PARAM_LIMITS));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code.as_str(), OVERFLOWS.1);
    }
}

/// What the kind check, the rules `own` and `limits`, and the check of `overflowing` say about `block`.
fn judged(
    block: &BlockInstance,
    own: &[ParamRule],
    limits: Option<&ParamLimits>,
    overflowing: &[UsedParameterValue],
) -> Vec<String> {
    let mut found = Findings::default();
    judge_values(block, own, limits, overflowing, &mut found);
    let text = |found: &Diagnostic| format!("{}: {}", found.code.as_str(), found.message);
    found.iter().map(text).collect()
}

/// A value that overflows, of a made-up row that names `parameter` and `operand`.
fn made_up(parameter: &'static str, operand: &'static str) -> UsedParameterValue {
    let block = reals(4.0, 1e308);
    let mut used = used_parameter_values(PULSE, &block.params);
    let mut used = used.next().expect("a used period");
    assert!(!used.value.is_finite());
    (used.parameter, used.operand) = (parameter, operand);
    used
}

const AT_MOST_ONE: ParamRule = ParamRule::RealLessOrEqualConstant {
    name: "minTruFalHol",
    max: 1.0,
};

/// The class rules of the pulse refuse no hold time that overflows, so the rules here are made up.
/// Neither the overflow nor the warning about the short period then adds a second finding.
#[test]
fn an_operand_that_a_rule_refuses_has_that_one_finding() {
    let warning = ParamRule::RealGreaterOrEqualScaledWarning {
        left: "period",
        right: "minTruFalHol",
        factor: 2.0,
    };
    let limits = ParamLimits::new(PULSE, &[AT_MOST_ONE], &[]);
    let block = reals(4.0, 1e308);
    let used = [made_up("period", "minTruFalHol")];
    let by_a_class_rule = judged(&block, &[warning, AT_MOST_ONE], None, &used);
    let by_a_limit = judged(&block, &[warning], Some(&limits), &used);
    for found in [by_a_class_rule, by_a_limit] {
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("parameter-out-of-range: parameter `minTruFalHol`"));
    }
    // A rule that refuses another value leaves the overflow its finding.
    let period = ParamRule::RealLessOrEqualConstant {
        name: "period",
        max: 1.0,
    };
    let found = judged(&block, &[warning, period], None, &used);
    assert_eq!(found.len(), 2, "{found:?}");
}

/// A warning is no error: with it alone, the block would load and overflow.
#[test]
fn a_warning_about_the_operand_leaves_the_overflow_its_error() {
    let warning = ParamRule::RealLessOrEqualWarning {
        lower: "minTruFalHol",
        upper: "period",
    };
    let used = [made_up("period", "minTruFalHol")];
    let found = judged(&reals(4.0, 1e308), &[warning], None, &used);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("parameter-out-of-range: "),
        "{found:?}"
    );
    assert!(found[1].starts_with("non-finite-parameter: parameter `minTruFalHol`"));
}

/// The kind check gives that finding, or the class rule that it leaves the kind to.
#[test]
fn an_operand_of_a_kind_that_is_refused_has_that_one_finding() {
    let used = [made_up("period", "minTruFalHol")];
    let own = lookup(PULSE).expect("registered").param_rules();
    for (hold, code) in [
        (Value::Integer((1 << 53) + 1), "parameter-out-of-range"),
        (Value::Boolean(true), "parameter-out-of-range"),
        (Value::Integer(1), "non-finite-parameter"),
    ] {
        let block = pulse(&[("period", Value::Real(4.0)), ("minTruFalHol", hold)]);
        let found = judged(&block, own, None, &used);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(code), "{found:?}");
    }
}

/// A check outside the rules counts too: the one that finds two values for the operand.
#[test]
fn an_operand_that_is_given_twice_has_that_one_finding() {
    let period = || ("period", Value::Real(4.0));
    let hold = || ("minTruFalHol", Value::Real(1e308));
    let twice = pulse(&[period(), hold(), hold()]);
    assert_eq!(codes(&twice), [("error", "duplicate-parameter")]);
    let other = pulse(&[period(), period(), hold()]);
    assert_eq!(codes(&other), [("error", "duplicate-parameter"), OVERFLOWS]);
}

/// An error in one block says nothing about the same parameter of the next.
#[test]
fn each_block_of_a_model_has_its_own_finding() {
    let model = ModelGraph {
        blocks: vec![reals(4.0, 1e308), reals(4.0, 1e308)],
        ..ModelGraph::default()
    };
    let error = validate_model_parameters(&model, |_| None).expect_err("two blocks refused");
    let codes = error.diagnostics.iter().map(|found| found.code.as_str());
    assert_eq!(codes.collect::<Vec<_>>(), [OVERFLOWS.1; 2]);
}

/// The time constant of a `LimitSlewRate` is worked out from the raising rate where it is left out. An
/// error about it is an error of that rate, so a used value worked out from the rate adds none.
#[test]
fn an_operand_that_a_worked_out_value_is_refused_for_has_that_one_finding() {
    let class = "CDL.Reals.LimitSlewRate";
    let used = [made_up("fallingSlewRate", "raisingSlewRate")];
    let block = |rate| BlockInstance {
        class_iri: Arc::from(class),
        ..pulse(&[("raisingSlewRate", Value::Real(rate))])
    };
    let small = ParamRule::RealLessOrEqualConstant {
        name: "Td",
        max: 1.0,
    };
    let limits = ParamLimits::new(class, &[], &["Td"]);
    // The worked-out value overflows, or a rule about it refuses it.
    for (rate, code) in [
        (1e308, "non-finite-parameter: parameter `Td`"),
        (5.0, "parameter-out-of-range: parameter `Td`"),
    ] {
        let found = judged(&block(rate), &[small], Some(&limits), &used);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(code), "{found:?}");
    }
    let found = judged(&block(0.01), &[small], Some(&limits), &used);
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("non-finite-parameter: parameter `raisingSlewRate`"));
}

#[test]
fn an_operand_from_which_two_used_values_overflow_has_one_finding() {
    let used = [
        made_up("period", "minTruFalHol"),
        made_up("deltaU", "minTruFalHol"),
        made_up("deltaU", "period"),
    ];
    let found = judged(&reals(4.0, 1e308), &[], None, &used);
    assert_eq!(found.len(), 2, "one for each operand: {found:?}");
    assert!(found[0].contains("parameter `minTruFalHol`"));
    assert!(found[1].contains("parameter `period`"));
}

#[test]
fn another_wrong_value_has_its_own_finding_beside_the_overflow() {
    let hold = ("minTruFalHol", Value::Real(1e308));
    let period = |value| ("period", value);
    let mut two = codes(&pulse(&[
        period(Value::Real(4.0)),
        hold.clone(),
        ("deltaU", Value::Real(0.0)),
    ]));
    two.sort_unstable();
    assert_eq!(two, [OVERFLOWS, OUT_OF_RANGE]);
    // With no number for the period there is no used one to judge until it is corrected.
    assert_eq!(
        codes(&pulse(&[period(Value::Boolean(true)), hold.clone()])),
        [WRONG_KIND]
    );
    assert_eq!(
        codes(&pulse(&[hold])),
        [("error", "missing-required-parameter")]
    );
}

#[test]
fn the_overflow_was_read_from_the_hold_time_and_not_from_the_period() {
    for (period, hold) in [(4.0, 1e308), (1.79e308, 8.95e307)] {
        let refused = validate_changed_parameters(&reals(period, hold)).expect_err("refused");
        assert!(refused.reads("minTruFalHol"));
        assert!(!refused.reads("period") && !refused.reads("deltaU"));
        let error = refused.into_error();
        assert_eq!(
            error.diagnostics[0].subject.as_deref(),
            Some("urn:test:block")
        );
    }
}
