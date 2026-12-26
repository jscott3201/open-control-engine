//! The value a block works out for a parameter that a model leaves out, from the parameters it
//! gives (issue #1354).
//!
//! The catalog publishes such a default as text ([`crate::DefaultSource::Derived`]). Its value is
//! one function for each parameter, beside the constructor that uses it; this table names the same
//! functions, so a check that asks for the value and the block that runs on it cannot differ.
//!
//! Two kinds of derived default are not here. A flattened array's element (`extract_<i>`, which is
//! `i`) and a whole matrix (`MatrixGain.K`, the identity) follow from the shape and from no other
//! parameter's value.

use oce_model::{ParamTable, Value};

use super::{integers, logical_timing, logical_variable_pulse, pid, reals_filters, reals_ramp};
use crate::{DefaultSource, ParamRule, parameter_kind_fault};

/// One parameter that a class works out from another.
struct DerivedDefault {
    class_path: &'static str,
    parameter: &'static str,
    /// The parameter the value is worked out from.
    operand: &'static str,
    /// The value for a table that leaves `parameter` out: the one the constructor uses.
    value: fn(&ParamTable) -> f64,
}

const DERIVED_DEFAULTS: &[DerivedDefault] = &[
    DerivedDefault {
        class_path: "CDL.Integers.Stage",
        parameter: "h",
        operand: "n",
        value: integers::stage_h,
    },
    DerivedDefault {
        class_path: "CDL.Logical.TrueFalseHold",
        parameter: "falseHoldDuration",
        operand: "trueHoldDuration",
        value: logical_timing::true_false_hold_false_hold_duration,
    },
    DerivedDefault {
        class_path: "CDL.Logical.VariablePulse",
        parameter: "minTruFalHol",
        operand: "period",
        value: logical_variable_pulse::variable_pulse_min_tru_fal_hol,
    },
    DerivedDefault {
        class_path: "CDL.Reals.LimitSlewRate",
        parameter: "fallingSlewRate",
        operand: "raisingSlewRate",
        value: reals_filters::limit_slew_rate_falling_slew_rate,
    },
    DerivedDefault {
        class_path: "CDL.Reals.LimitSlewRate",
        parameter: "Td",
        operand: "raisingSlewRate",
        value: reals_filters::limit_slew_rate_td,
    },
    DerivedDefault {
        class_path: "CDL.Reals.PIDWithReset",
        parameter: "y_reset",
        operand: "xi_start",
        value: pid::pid_with_reset_y_reset,
    },
    DerivedDefault {
        class_path: "CDL.Reals.Ramp",
        parameter: "fallingSlewRate",
        operand: "raisingSlewRate",
        value: reals_ramp::ramp_falling_slew_rate,
    },
    DerivedDefault {
        class_path: "CDL.Reals.Ramp",
        parameter: "Td",
        operand: "raisingSlewRate",
        value: reals_ramp::ramp_td,
    },
];

/// The value a block works out for a parameter that its model leaves out.
///
/// ```compile_fail,E0639
/// use oce_blocks::DerivedParameterValue;
/// fn rebuild(row: DerivedParameterValue) { let _ = DerivedParameterValue { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::DerivedParameterValue;
/// fn inspect(row: DerivedParameterValue) { let DerivedParameterValue { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DerivedParameterValue {
    /// The value the block runs on.
    pub value: f64,
    /// How the class works it out: its [`DefaultSource::Derived`] formula.
    pub formula: &'static str,
}

/// The value that a block of `class_path` built from `params` works out for `parameter`.
///
/// `None` where nothing is worked out: `params` binds `parameter`, the class does not work it out
/// from another parameter, or the class is not registered. Also `None` where the other parameter
/// is required and left out, or holds a value of another kind: those are findings of their own,
/// and the constructor's stand-in for them is no value a model gave. Never judges the value.
/// Total; never panics.
///
/// ```
/// use oce_blocks::derived_parameter_value;
/// use oce_model::{ParamTable, Value};
///
/// let mut params = ParamTable { values: vec![("period".into(), Value::Real(4.0))] };
/// let hold = derived_parameter_value("CDL.Logical.VariablePulse", "minTruFalHol", &params);
/// assert_eq!(hold.map(|hold| (hold.value, hold.formula)), Some((0.04, "0.01 * period")));
///
/// params.values.push(("minTruFalHol".into(), Value::Real(1.0)));
/// let hold = derived_parameter_value("CDL.Logical.VariablePulse", "minTruFalHol", &params);
/// assert_eq!(hold, None);
/// ```
#[must_use]
pub fn derived_parameter_value(
    class_path: &str,
    parameter: &str,
    params: &ParamTable,
) -> Option<DerivedParameterValue> {
    let row = DERIVED_DEFAULTS
        .iter()
        .find(|row| row.class_path == class_path && row.parameter == parameter)?;
    let given = |name: &str| -> Option<&Value> { super::find(params, name) };
    if given(parameter).is_some() {
        return None;
    }
    let operand_is_usable = match given(row.operand) {
        Some(value) => parameter_kind_fault(class_path, row.operand, value).is_none(),
        None => !super::param_rules(class_path)
            .iter()
            .any(|rule| matches!(rule, ParamRule::Required { name, .. } if *name == row.operand)),
    };
    if !operand_is_usable {
        return None;
    }
    let formula = super::param_defaults(class_path)
        .iter()
        .find(|default| default.name == parameter)
        .and_then(|default| match default.default {
            DefaultSource::Derived { formula } => Some(formula),
            _ => None,
        })?;
    Some(DerivedParameterValue {
        value: (row.value)(params),
        formula,
    })
}

#[cfg(test)]
#[path = "derived_defaults_tests.rs"]
mod tests;
