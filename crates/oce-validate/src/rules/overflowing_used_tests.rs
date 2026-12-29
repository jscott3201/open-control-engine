//! A value that a block would run on in place of a given one, where it overflows (issue #1428).

use std::sync::Arc;

use oce_blocks::{PARAM_LIMITS, ParamLimits};
use oce_diag::Diagnostic;
use oce_model::{BlockId, BlockInstance, ParamTable, Value};

use super::check_block;
use crate::findings::Findings;
use crate::validate_changed_parameters;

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

/// The error comes from the row of the table. Without it the block has what it had before: the warning
/// on a short period, and nothing on a period of twice the hold time.
#[test]
fn the_refusal_comes_from_the_row_and_takes_the_place_of_the_warning() {
    let without = [ParamLimits::new(PULSE, &[], &["minTruFalHol"])];
    let used = |block: &BlockInstance| {
        let found = findings(block, &without);
        let used = found.iter().map(|found| found.replaced().map(|r| r.used()));
        used.collect::<Vec<_>>()
    };
    assert_eq!(used(&reals(4.0, 1e308)), [Some(f64::INFINITY)]);
    assert_eq!(used(&reals(1.79e308, 8.95e307)), []);
    for block in [reals(4.0, 1e308), reals(1.79e308, 8.95e307)] {
        let limits = [without[0].with_finite_when_used(&["period"])];
        let found = findings(&block, &limits);
        assert_eq!(found, findings(&block, PARAM_LIMITS));
        assert_eq!(found.len(), 1);
    }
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
