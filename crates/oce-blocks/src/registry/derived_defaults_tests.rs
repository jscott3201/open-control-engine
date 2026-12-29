//! Every derived default the catalog publishes has its value here, and the value is the formula's.

use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use oce_model::{ParamTable, Value};

use super::{
    DERIVED_DEFAULTS, derived_parameter_operand, derived_parameter_value, derived_parameter_values,
};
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
    let cases: [(&str, &str, &str, Value, &str, f64); 15] = [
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
        // The source's `0.01*period`, one double above what `period / 100` gives for both.
        (
            "CDL.Logical.VariablePulse",
            "minTruFalHol",
            "period",
            real(35.0),
            "0.01 * period",
            f64::from_bits(0x3fd6_6666_6666_6667),
        ),
        (
            "CDL.Logical.VariablePulse",
            "minTruFalHol",
            "period",
            real(70.0),
            "0.01 * period",
            f64::from_bits(0x3fe6_6666_6666_6667),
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
        // The smallest rate whose worked-out `Td` is inside the limit of `1e-15`, and the next one
        // below it. `raisingSlewRate / 1000` gives other bits for the second, and for 0.9.
        (
            "CDL.Reals.Ramp",
            "Td",
            "raisingSlewRate",
            real(1e-12),
            "raisingSlewRate * 0.001",
            1e-15,
        ),
        (
            "CDL.Reals.Ramp",
            "Td",
            "raisingSlewRate",
            real(1e-12_f64.next_down()),
            "raisingSlewRate * 0.001",
            1e-15_f64.next_down(),
        ),
        (
            "CDL.Reals.Ramp",
            "Td",
            "raisingSlewRate",
            real(0.9),
            "raisingSlewRate * 0.001",
            f64::from_bits(0x3f4d_7dbf_487f_cb93),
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
        assert_eq!((derived.parameter, derived.operand), (parameter, operand));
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

/// A formula names the parameter that the row works the value out from, so a finding that shows the
/// formula names it too.
#[test]
fn each_formula_reads_the_operand_of_its_row() {
    for row in DERIVED_DEFAULTS {
        let given = class_parameters(row.class_path).expect("registered");
        let parameter = given.iter().find(|given| given.name == row.parameter);
        let Some(DefaultSource::Derived { formula }) = parameter.map(|given| given.default) else {
            panic!("{}.{}", row.class_path, row.parameter);
        };
        let mut words = formula.split(|c: char| !c.is_alphanumeric() && c != '_');
        assert!(words.any(|word| word == row.operand), "{formula}");
    }
}

#[test]
fn all_values_of_a_class_are_those_of_its_parameters_one_by_one() {
    let values = [
        ("n", Value::Integer(3)),
        ("trueHoldDuration", Value::Real(2.0)),
        ("period", Value::Real(3.0)),
        ("raisingSlewRate", Value::Real(5.0)),
        ("xi_start", Value::Real(7.0)),
        ("Td", Value::Real(0.5)),
    ];
    for given in [&values[..], &values[..5], &[]] {
        let params = table(given.to_vec());
        for entry in catalog() {
            let class = entry.class_path;
            let one_by_one: Vec<_> = DERIVED_DEFAULTS
                .iter()
                .filter(|row| row.class_path == class)
                .filter_map(|row| derived_parameter_value(class, row.parameter, &params))
                .collect();
            let all: Vec<_> = derived_parameter_values(class, &params).collect();
            assert_eq!(all, one_by_one, "{class}");
        }
    }
    let of =
        |class, count| derived_parameter_values(class, &table(values[..count].to_vec())).count();
    assert_eq!(of("CDL.Reals.LimitSlewRate", 5), 2);
    assert_eq!(of("CDL.Reals.LimitSlewRate", 6), 1);
    assert_eq!(of("CDL.Reals.PID", 6), 0);
    assert_eq!(of("CDL.Junk", 6), 0);
}

/// The operand is the one that the value names, and a parameter that is not worked out has none.
#[test]
fn a_derived_parameter_names_its_operand_without_a_block() {
    for row in DERIVED_DEFAULTS {
        let operand = derived_parameter_operand(row.class_path, row.parameter);
        assert_eq!(operand, Some(row.operand), "{}", row.class_path);
        assert_eq!(derived_parameter_operand(row.class_path, row.operand), None);
    }
    for (class, parameter) in [
        ("CDL.Reals.Ramp", "junk"),
        ("CDL.Junk", "Td"),
        // Follows from the shape and from no other parameter.
        ("CDL.Reals.MatrixGain", "K_<row>_<col>"),
        ("CDL.Routing.BooleanExtractSignal", "extract_<i>"),
    ] {
        assert_eq!(derived_parameter_operand(class, parameter), None);
    }
}
