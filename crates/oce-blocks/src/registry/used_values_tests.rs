//! The published used value is the block's own, and there is none where nothing is replaced.

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use oce_model::{ParamTable, Value};

use super::{USED_VALUES, used_parameter_value};
use crate::{LogicalVariablePulse, catalog, class_parameters};

const PULSE: &str = "CDL.Logical.VariablePulse";

fn table(values: Vec<(&str, Value)>) -> ParamTable {
    let values = values.into_iter();
    ParamTable {
        values: values.map(|(name, v)| (Arc::from(name), v)).collect(),
    }
}

fn used(period: f64, hold: Option<f64>) -> f64 {
    let mut values = vec![("period", Value::Real(period))];
    values.extend(hold.map(|hold| ("minTruFalHol", Value::Real(hold))));
    used_parameter_value(PULSE, "period", &table(values)).expect("a given period")
}

#[test]
fn the_used_period_is_the_larger_of_the_given_one_and_2_02_hold_times() {
    for (period, hold, expected) in [
        (4.0, 0.04, 4.0),
        (0.0, 0.04, 0.04 * 2.02),
        (-0.0, 0.04, 0.04 * 2.02),
        (-4.0, 0.04, 0.04 * 2.02),
        (f64::MIN, 0.04, 0.04 * 2.02),
        ((0.08_f64).next_down(), 0.04, 0.04 * 2.02),
        // The assertion of the source holds from twice the hold time on, and the period is replaced
        // up to 2.02 times.
        (0.08, 0.04, 0.04 * 2.02),
        ((0.04 * 2.02_f64).next_down(), 0.04, 0.04 * 2.02),
        (
            (0.04 * 2.02_f64).next_up(),
            0.04,
            (0.04 * 2.02_f64).next_up(),
        ),
        (-1.0, 1e-37, 1e-37 * 2.02),
        (4.0, 1e308, f64::INFINITY),
    ] {
        let found = used(period, Some(hold));
        assert_eq!(found.to_bits(), expected.to_bits(), "{period:e} {hold:e}");
    }
    // Worked out from the period, the hold time leaves it as it is.
    for period in [4.0, 1e-30, f64::MAX] {
        assert_eq!(used(period, None).to_bits(), period.to_bits());
    }
}

#[test]
fn an_integer_period_is_its_real_value() {
    let values = vec![
        ("period", Value::Integer(5)),
        ("minTruFalHol", Value::Integer(1)),
    ];
    assert_eq!(
        used_parameter_value(PULSE, "period", &table(values)),
        Some(5.0)
    );
}

#[test]
fn there_is_no_answer_where_no_value_is_given_or_none_can_be_replaced() {
    let period = table(vec![("period", Value::Real(-4.0))]);
    assert!(used_parameter_value(PULSE, "period", &period).is_some());
    for (class, parameter, params) in [
        (PULSE, "minTruFalHol", &period),
        (PULSE, "deltaU", &period),
        (PULSE, "junk", &period),
        ("CDL.Logical.Sources.Pulse", "period", &period),
        ("CDL.Junk", "period", &period),
        (PULSE, "period", &table(vec![])),
        (
            PULSE,
            "period",
            &table(vec![("period", Value::Boolean(true))]),
        ),
    ] {
        assert_eq!(used_parameter_value(class, parameter, params), None);
    }
}

#[test]
fn values_that_are_not_finite_get_an_answer_and_no_panic() {
    let awkward = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, -1.0];
    for period in awkward {
        for hold in awkward.map(Some).into_iter().chain([None]) {
            assert!(!used(period, hold).is_nan(), "{period} {hold:?}");
        }
    }
}

#[test]
fn every_row_names_a_registered_class_and_a_parameter_of_it_once() {
    for (index, row) in USED_VALUES.iter().enumerate() {
        assert!(
            catalog()
                .iter()
                .any(|entry| entry.class_path == row.class_path)
        );
        let parameters = class_parameters(row.class_path).expect("registered");
        assert!(parameters.iter().any(|p| p.name == row.parameter));
        let same = |other: &&super::UsedValue| {
            (other.class_path, other.parameter) == (row.class_path, row.parameter)
        };
        assert_eq!(USED_VALUES[..index].iter().filter(same).count(), 0);
    }
}

/// The one function: the block that the registry builds holds these values, and pulses with the
/// period that this module publishes.
#[test]
fn the_block_pulses_with_the_published_period() {
    for (period, hold) in [(-4.0, 0.04), (0.0, 3.0), (1.0, 0.7), (4.0, 0.04)] {
        let block = LogicalVariablePulse {
            period,
            min_true_false_hold: hold,
            ..LogicalVariablePulse::default()
        };
        let pulses_with = block.adjusted_period(crate::numeric::Probe::default());
        assert_eq!(pulses_with.to_bits(), used(period, Some(hold)).to_bits());
    }
}
