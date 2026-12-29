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

/// The value that a block of `class_path` built from `params` runs on for `parameter`, which
/// `params` gives, in a class that can replace the given value: today `VariablePulse`, whose
/// `period` is at least `2.02 * minTruFalHol`. It is the given value where the class takes that
/// one as it stands.
///
/// `None` in a class that replaces no value of `parameter`, where `params` leaves `parameter` out
/// or gives a value of another kind, and for a class that is not registered. Judges nothing: a
/// value that the parameter check refuses gets an answer too. The value can be infinite where the
/// given ones are finite. Total; never panics.
///
/// ```
/// use oce_blocks::used_parameter_value;
/// use oce_model::{ParamTable, Value};
///
/// let period = |period: f64| {
///     let values = [("period", period), ("minTruFalHol", 1.0)];
///     let values = values.map(|(name, value)| (name.into(), Value::Real(value)));
///     let params = ParamTable { values: values.to_vec() };
///     used_parameter_value("CDL.Logical.VariablePulse", "period", &params)
/// };
/// assert_eq!(period(-4.0), Some(2.02));
/// assert_eq!(period(4.0), Some(4.0));
/// ```
#[must_use]
pub fn used_parameter_value(class_path: &str, parameter: &str, params: &ParamTable) -> Option<f64> {
    let row = USED_VALUES
        .iter()
        .find(|row| row.class_path == class_path && row.parameter == parameter)?;
    let given = super::find(params, parameter)?;
    if parameter_kind_fault(class_path, parameter, given).is_some() {
        return None;
    }
    Some((row.value)(params))
}

/// The parameter from which a block of `class_path` works out the value that it runs on in place of
/// the given one for `parameter`: the one to correct where [`used_parameter_value`] overflows.
///
/// `None` in a class that replaces no value of `parameter`, and for a class that is not registered.
/// Total; never panics.
///
/// ```
/// use oce_blocks::used_parameter_operand;
///
/// let pulse = "CDL.Logical.VariablePulse";
/// assert_eq!(used_parameter_operand(pulse, "period"), Some("minTruFalHol"));
/// assert_eq!(used_parameter_operand(pulse, "minTruFalHol"), None);
/// ```
#[must_use]
pub fn used_parameter_operand(class_path: &str, parameter: &str) -> Option<&'static str> {
    USED_VALUES
        .iter()
        .find(|row| row.class_path == class_path && row.parameter == parameter)
        .map(|row| row.operand)
}

#[cfg(test)]
#[path = "used_values_tests.rs"]
mod tests;
