//! One wrong value is one finding (issue #1346).
//!
//! A class can have several rules about one parameter, a row in the table of limits besides, and a
//! value that it works out from the parameter. A value of the wrong kind has one finding all the same,
//! in every registered class. The classes with a row are held to more: the finding is the only one
//! about the block.

use std::sync::Arc;

use oce_blocks::{
    ClassParameter, DefaultSource, PARAM_LIMITS, ParamNameTemplate, admits_parameter_value,
    catalog, class_parameters, derived_parameter_operand,
};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{ParamTable, Value, ValueType};

use crate::validate_block_parameters;

type Values = Vec<(Arc<str>, Value)>;

/// The errors about a block of `class` with `values`.
fn errors(class: &str, values: Values) -> Vec<Diagnostic> {
    let checked = validate_block_parameters(class, &ParamTable { values });
    checked.map_or_else(|error| error.diagnostics, |_| Vec::new())
}

/// A value of each kind, and an Integer that no Real holds exactly.
fn one_of_each_kind() -> [Value; 6] {
    [
        Value::Boolean(true),
        Value::String(Arc::from("1")),
        Value::Real(1.0),
        Value::Integer(1),
        Value::Integer(-(1 << 60)),
        Value::Integer((1 << 53) + 1),
    ]
}

fn scalars(class: &str) -> Vec<ClassParameter> {
    let parameters = class_parameters(class).expect("registered");
    let is_scalar =
        |parameter: &ClassParameter| ParamNameTemplate::parse(parameter.name).rank() == 0;
    parameters.into_iter().filter(is_scalar).collect()
}

/// A value of the type of `parameter`, if it is a number or a Boolean. It is 1 for most numbers; a
/// falling rate is below zero and the `deltaU` of `VariablePulse` is at most 0.5.
fn sound(parameter: &ClassParameter) -> Option<Value> {
    match parameter.value_type {
        ValueType::Real if parameter.name == "fallingSlewRate" => Some(Value::Real(-1.0)),
        ValueType::Real if parameter.name == "deltaU" => Some(Value::Real(0.5)),
        ValueType::Real => Some(Value::Real(1.0)),
        ValueType::Integer => Some(Value::Integer(1)),
        ValueType::Boolean => Some(Value::Boolean(true)),
        _ => None,
    }
}

/// The sound values of `parameters`, without that of `name`: of the required ones alone, or of all.
fn beside(parameters: &[ClassParameter], name: &str, all: bool) -> Values {
    parameters
        .iter()
        .filter(|parameter| parameter.name != name)
        .filter(|parameter| all || matches!(parameter.default, DefaultSource::Required))
        .filter_map(|parameter| Some((Arc::from(parameter.name), sound(parameter)?)))
        .collect()
}

/// Every scalar of every class with a row, with every kind of value that its type does not admit,
/// where the model gives only what it must and where it gives everything. In the first case the class
/// works out its values from the wrong one, if there are any.
#[test]
fn a_value_of_the_wrong_kind_is_the_only_finding_in_every_class_with_a_row() {
    let mut operands = 0;
    for row in PARAM_LIMITS {
        let class = row.class_path;
        let parameters = scalars(class);
        for parameter in &parameters {
            let name = parameter.name;
            let wrong = one_of_each_kind()
                .into_iter()
                .filter(|value| admits_parameter_value(parameter.value_type, value).is_err());
            for value in wrong {
                for all in [false, true] {
                    let mut values = beside(&parameters, name, all);
                    values.push((Arc::from(name), value.clone()));
                    // The order of the parameters does not count.
                    for _ in 0..2 {
                        values.reverse();
                        let label = format!("{class}.{name} = {value:?}, all given: {all}");
                        let found = errors(class, values.clone());
                        assert_eq!(found.len(), 1, "{label}: {found:?}");
                        let about = format!("parameter `{name}` on block `{class}`");
                        assert!(found[0].message.starts_with(&about), "{label}: {found:?}");
                    }
                }
                operands +=
                    usize::from(parameters.iter().any(|left_out| {
                        derived_parameter_operand(class, left_out.name) == Some(name)
                    }));
            }
        }
        // The values that the test puts beside a wrong one are sound themselves.
        for all in [false, true] {
            assert_eq!(errors(class, beside(&parameters, "", all)), [], "{class}");
        }
    }
    // `period` of `VariablePulse`, the rate of the two slew limiters and `xi_start` of `PIDWithReset`,
    // with a Boolean, a String and two Integers past 2^53 each.
    assert_eq!(operands, 16);
}

/// The same for every scalar of every registered class. The finding is counted by the parameter that
/// it names, since a time table or a calendar block has findings of its own here.
#[test]
fn a_value_of_the_wrong_kind_has_one_finding_in_every_class() {
    let (mut classes, mut refused) = (0, 0);
    for entry in catalog().iter().filter(|entry| !entry.reserved) {
        let class = entry.class_path;
        let parameters = scalars(class);
        classes += usize::from(!parameters.is_empty());
        for parameter in &parameters {
            let name = parameter.name;
            for value in one_of_each_kind() {
                if admits_parameter_value(parameter.value_type, &value).is_ok() {
                    continue;
                }
                for all in [false, true] {
                    let mut values = beside(&parameters, name, all);
                    values.push((Arc::from(name), value.clone()));
                    let mut found = errors(class, values);
                    found.retain(|found| found.message.contains(&format!("`{name}`")));
                    let label = format!("{class}.{name} = {value:?}, all given: {all}");
                    assert_eq!(found.len(), 1, "{label}: {found:?}");
                    refused += 1;
                }
            }
        }
    }
    assert!(classes > 60 && refused > 1000, "{classes} {refused}");
}

/// An Integer that no Real holds exactly can be outside a limit too. The finding is that it is not exact.
/// Only a model built in code gets here with such a value, or a direct call.
#[test]
fn an_integer_that_is_not_exact_as_a_real_has_that_finding_and_not_the_one_of_a_limit() {
    let inexact = -(1 << 60);
    for (class, name) in [
        ("CDL.Logical.Sources.SampleTrigger", "period"),
        ("CDL.Reals.MovingAverage", "delta"),
        ("CDL.Reals.Ramp", "raisingSlewRate"),
        ("CDL.Integers.Stage", "holdDuration"),
        ("CDL.Integers.Stage", "h"),
    ] {
        let mut values = beside(&scalars(class), name, false);
        values.push((Arc::from(name), Value::Integer(inexact)));
        let found = errors(class, values);
        let texts: Vec<_> = found.iter().map(|found| found.message.as_str()).collect();
        let expected = format!(
            "parameter `{name}` on block `{class}` binds the Integer {inexact} to a Real parameter; an \
             Integer above 2^53 in magnitude is not exact as a Real"
        );
        assert_eq!(texts, [expected]);
        assert_eq!(found[0].code, DiagCode::ParameterOutOfRange);
    }
}

/// Two wrong values are two findings, also where one rule reads both.
#[test]
fn two_values_of_the_wrong_kind_are_two_findings() {
    let boolean = |name| (Arc::from(name), Value::Boolean(true));
    for (class, names) in [
        ("CDL.Reals.Hysteresis", ["uLow", "uHigh"]),
        ("CDL.Reals.PID", ["yMin", "yMax"]),
        ("CDL.Logical.VariablePulse", ["period", "minTruFalHol"]),
        ("CDL.Reals.Ramp", ["raisingSlewRate", "Td"]),
        ("CDL.Routing.RealVectorReplicator", ["nin", "nout"]),
    ] {
        let found = errors(class, names.map(boolean).into());
        assert_eq!(found.len(), 2, "{class}: {found:?}");
        for name in names {
            let about = format!("parameter `{name}` on block `{class}`");
            let count = found
                .iter()
                .filter(|found| found.message.starts_with(&about));
            assert_eq!(count.count(), 1, "{class}.{name}: {found:?}");
        }
    }
}

/// A finding about the kind of one scalar hides nothing that a table has wrong by itself.
#[test]
fn a_table_is_still_judged_beside_a_scalar_of_the_wrong_kind() {
    let cells = [("table_1_1", 0.0), ("table_1_2", 1.0), ("table_2_2", 1.0)];
    let mut values: Values = cells
        .map(|(name, value)| (Arc::from(name), Value::Real(value)))
        .into();
    values.push((Arc::from("timeScale"), Value::Boolean(true)));
    let found = errors("CDL.Reals.Sources.TimeTable", values);
    let about = |name: &str| found.iter().filter(|f| f.message.contains(name)).count();
    assert_eq!(
        (about("`timeScale`"), about("cell table_2_1")),
        (1, 1),
        "{found:?}"
    );
}

/// The one finding is about the kind, not about a limit that such a value cannot be inside.
#[test]
fn the_one_finding_about_a_value_of_the_wrong_kind_names_the_kind() {
    for (class, name) in [
        ("CDL.Reals.Ramp", "raisingSlewRate"),
        ("CDL.Reals.MovingAverage", "delta"),
        ("CDL.Logical.Sources.SampleTrigger", "period"),
        ("CDL.Logical.VariablePulse", "period"),
        ("CDL.Integers.Stage", "holdDuration"),
        ("CDL.Integers.Stage", "n"),
    ] {
        let parameters = scalars(class);
        let mut values = beside(&parameters, name, true);
        values.push((Arc::from(name), Value::Boolean(true)));
        let mut found = errors(class, values);
        found.retain(|found| found.message.contains(&format!("`{name}`")));
        let codes: Vec<_> = found.iter().map(|found| found.code).collect();
        assert_eq!(codes, [DiagCode::ParameterKindMismatch], "{class}.{name}");
    }
}
