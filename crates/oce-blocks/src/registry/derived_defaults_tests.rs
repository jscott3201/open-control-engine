//! Every derived default the catalog publishes has its value here, and the value is the formula's.

use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use oce_model::{ParamTable, Value};

use super::{DERIVED_DEFAULTS, derived_parameter_value};
use crate::{DefaultSource, ParamNameTemplate, catalog, class_parameters};

fn table(values: Vec<(&str, Value)>) -> ParamTable {
    ParamTable {
        values: values
            .into_iter()
            .map(|(name, value)| (Arc::from(name), value))
            .collect(),
    }
}

/// `MatrixGain.K` is a whole matrix, and an array template names elements: neither follows from
/// another parameter's value.
#[test]
fn the_table_covers_every_scalar_the_catalog_calls_derived() {
    let mut published = BTreeSet::new();
    for entry in catalog() {
        for parameter in class_parameters(entry.class_path).expect("registered") {
            if matches!(parameter.default, DefaultSource::Derived { .. })
                && ParamNameTemplate::parse(parameter.name).rank() == 0
                && (entry.class_path, parameter.name) != ("CDL.Reals.MatrixGain", "K")
            {
                published.insert((entry.class_path, parameter.name));
            }
        }
    }
    let covered: BTreeSet<_> = DERIVED_DEFAULTS
        .iter()
        .map(|row| (row.class_path, row.parameter))
        .collect();
    assert_eq!(covered, published);
    assert_eq!(covered.len(), DERIVED_DEFAULTS.len(), "a row is repeated");
    assert_eq!(covered.len(), 8);
}

#[test]
fn each_value_is_what_its_published_formula_gives() {
    let real = Value::Real;
    let cases: [(&str, &str, &str, Value, &str, f64); 10] = [
        (
            "CDL.Integers.Stage",
            "h",
            "n",
            Value::Integer(4),
            "0.02 / n",
            0.02 / 4.0,
        ),
        (
            "CDL.Logical.TrueFalseHold",
            "falseHoldDuration",
            "trueHoldDuration",
            real(3.5),
            "trueHoldDuration",
            3.5,
        ),
        (
            "CDL.Logical.VariablePulse",
            "minTruFalHol",
            "period",
            real(-4.0),
            "0.01 * period",
            0.01 * -4.0,
        ),
        (
            "CDL.Reals.LimitSlewRate",
            "fallingSlewRate",
            "raisingSlewRate",
            real(0.3),
            "-raisingSlewRate",
            -0.3,
        ),
        (
            "CDL.Reals.LimitSlewRate",
            "Td",
            "raisingSlewRate",
            real(0.3),
            "raisingSlewRate * 10.0",
            0.3 * 10.0,
        ),
        (
            "CDL.Reals.PIDWithReset",
            "y_reset",
            "xi_start",
            real(0.7),
            "xi_start",
            0.7,
        ),
        (
            "CDL.Reals.Ramp",
            "fallingSlewRate",
            "raisingSlewRate",
            real(0.0),
            "-raisingSlewRate",
            -0.0,
        ),
        (
            "CDL.Reals.Ramp",
            "Td",
            "raisingSlewRate",
            real(0.3),
            "raisingSlewRate * 0.001",
            0.3 * 0.001,
        ),
        // An Integer on a Real parameter is its Real value.
        (
            "CDL.Reals.Ramp",
            "Td",
            "raisingSlewRate",
            Value::Integer(3),
            "raisingSlewRate * 0.001",
            3.0 * 0.001,
        ),
        // The constructor never divides by zero; the class rule on `n` is what refuses it.
        (
            "CDL.Integers.Stage",
            "h",
            "n",
            Value::Integer(0),
            "0.02 / n",
            0.02,
        ),
    ];
    for (class, parameter, operand, given, formula, value) in cases {
        let derived = derived_parameter_value(class, parameter, &table(vec![(operand, given)]))
            .unwrap_or_else(|| panic!("{class}.{parameter}"));
        assert_eq!(
            derived.value.to_bits(),
            value.to_bits(),
            "{class}.{parameter}"
        );
        assert_eq!(derived.formula, formula, "{class}.{parameter}");
    }
}

#[test]
fn nothing_is_worked_out_for_a_given_parameter_or_from_an_unusable_one() {
    let hold = |values| {
        derived_parameter_value("CDL.Logical.VariablePulse", "minTruFalHol", &table(values))
    };
    // Given, of whatever kind; the required `period` left out; `period` of another kind.
    assert_eq!(
        hold(vec![
            ("period", Value::Real(4.0)),
            ("minTruFalHol", Value::Real(1.0))
        ]),
        None
    );
    assert_eq!(
        hold(vec![
            ("period", Value::Real(4.0)),
            ("minTruFalHol", Value::Boolean(true))
        ]),
        None
    );
    assert_eq!(hold(vec![]), None);
    assert_eq!(hold(vec![("period", Value::Boolean(true))]), None);
    // An optional operand has its own default, and the value follows from that.
    let reset = derived_parameter_value("CDL.Reals.PIDWithReset", "y_reset", &table(vec![]));
    assert_eq!(reset.map(|reset| reset.value), Some(0.0));
    // A parameter with a literal default, an unknown name and an unregistered class.
    for (class, parameter) in [
        ("CDL.Logical.VariablePulse", "deltaU"),
        ("CDL.Logical.VariablePulse", "period"),
        ("CDL.Logical.VariablePulse", "junk"),
        ("CDL.Junk", "minTruFalHol"),
    ] {
        assert_eq!(
            derived_parameter_value(class, parameter, &table(vec![])),
            None
        );
    }
}
