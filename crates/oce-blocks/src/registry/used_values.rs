//! The value that a block runs on for a parameter whose given value its class does not take as it
//! stands (issue #1343).
//!
//! A class can define what a value outside its limit means: it goes on with another value and
//! warns. The finding about such a value then says which value that is. It takes the value from
//! here, and the function here is the one that the block itself uses, so the two cannot differ.

use oce_model::ParamTable;

use super::logical_variable_pulse;
use crate::parameter_kind_fault;

/// One parameter for which a class can run on another value than the one given.
struct UsedValue {
    class_path: &'static str,
    parameter: &'static str,
    /// The parameter that the other value is worked out from.
    operand: &'static str,
    /// The value the block built from the table runs on.
    value: fn(&ParamTable) -> f64,
}

const USED_VALUES: &[UsedValue] = &[UsedValue {
    class_path: "CDL.Logical.VariablePulse",
    parameter: "period",
    operand: "minTruFalHol",
    value: logical_variable_pulse::variable_pulse_used_period,
}];

/// The value that a block runs on for a parameter that its model gives.
///
/// ```compile_fail,E0639
/// use oce_blocks::UsedParameterValue;
/// fn rebuild(row: UsedParameterValue) { let _ = UsedParameterValue { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::UsedParameterValue;
/// fn inspect(row: UsedParameterValue) { let UsedParameterValue { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsedParameterValue {
    /// The parameter that the model gives.
    pub parameter: &'static str,
    /// The parameter that a value in place of the given one is worked out from: the one to correct
    /// where [`Self::value`] overflows.
    pub operand: &'static str,
    /// The value the block runs on: the given one where the class takes it as it stands.
    pub value: f64,
}

/// The values that a block of `class_path` built from `params` runs on, for each parameter that
/// `params` gives and that the class can replace. Today that is `period` of `VariablePulse`, which is
/// at least `2.02 * minTruFalHol`.
///
/// Nothing for a class that replaces no value, for a parameter that `params` leaves out or gives a
/// value of another kind, and for a class that is not registered. Judges nothing: a value that the
/// parameter check refuses gets an answer too. Where `params` gives two values for one name, the first
/// counts. A value can be infinite where the given ones are finite. Total; never panics.
///
/// ```
/// use oce_blocks::used_parameter_values;
/// use oce_model::{ParamTable, Value};
///
/// let used = |period: f64| {
///     let values = [("period", period), ("minTruFalHol", 1.0)];
///     let values = values.map(|(name, value)| (name.into(), Value::Real(value)));
///     let params = ParamTable { values: values.to_vec() };
///     let used = used_parameter_values("CDL.Logical.VariablePulse", &params);
///     used.map(|used| (used.parameter, used.operand, used.value)).collect::<Vec<_>>()
/// };
/// assert_eq!(used(-4.0), [("period", "minTruFalHol", 2.02)]);
/// assert_eq!(used(4.0), [("period", "minTruFalHol", 4.0)]);
/// ```
pub fn used_parameter_values(
    class_path: &str,
    params: &ParamTable,
) -> impl Iterator<Item = UsedParameterValue> {
    USED_VALUES
        .iter()
        .filter(move |row| row.class_path == class_path)
        .filter_map(move |row| {
            let given = super::find(params, row.parameter)?;
            if parameter_kind_fault(class_path, row.parameter, given).is_some() {
                return None;
            }
            Some(UsedParameterValue {
                parameter: row.parameter,
                operand: row.operand,
                value: (row.value)(params),
            })
        })
}

#[cfg(test)]
#[path = "used_values_tests.rs"]
mod tests;
