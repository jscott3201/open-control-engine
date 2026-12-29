//! The literal defaults that a rule about two parameters compares (issue #1369).
//!
//! A block runs on the default of a parameter that its model leaves out, so a rule that compares
//! two parameters holds for the block only where it holds for that default. The default is the one
//! the catalog publishes and the constructor uses. A value that is worked out from another
//! parameter is no literal: [`crate::derived_parameter_value`] has those.

use oce_model::{ParamTable, Value};

use crate::{DefaultLiteral, DefaultSource, ParamRule, registry};

/// The parameters that `rule` compares with each other, each a scalar: none for a rule about one
/// parameter, whose default is inside its limit in every class, and none for a rule about an array
/// or a table, which reads the defaults of its length, its shape and its elements itself.
///
/// Exhaustive with no wildcard arm, so a new rule variant fails compilation here until it is
/// classified.
fn compared(rule: ParamRule) -> [Option<&'static str>; 2] {
    match rule {
        ParamRule::RealLessOrEqual { lower, upper }
        | ParamRule::RealLessOrEqualWarning { lower, upper } => [Some(lower), Some(upper)],
        ParamRule::RealEqualWarning { left, right }
        | ParamRule::RealGreaterOrEqualScaledWarning { left, right, .. }
        | ParamRule::IntegerProductLessOrEqualConstant { left, right, .. } => {
            [Some(left), Some(right)]
        }
        ParamRule::RealTimesIntegerInclusiveRange { real, integer, .. } => {
            [Some(real), Some(integer)]
        }
        // The mode is no number and is compared with nothing.
        ParamRule::RealQuotientGreaterOrEqual {
            dividend, divisor, ..
        } => [Some(dividend), Some(divisor)],
        ParamRule::Required { .. }
        | ParamRule::Structural { .. }
        | ParamRule::StructuralArrayElements { .. }
        | ParamRule::Boolean { .. }
        | ParamRule::Real { .. }
        | ParamRule::RealFinite { .. }
        | ParamRule::RealGreaterThan { .. }
        | ParamRule::RealFiniteGreaterThan { .. }
        | ParamRule::RealGreaterOrEqual { .. }
        | ParamRule::RealLessOrEqualConstant { .. }
        | ParamRule::IntegerGreaterOrEqual { .. }
        | ParamRule::IntegerLessOrEqualConstant { .. }
        | ParamRule::EnumMembers { .. }
        | ParamRule::IntegerArrayElements { .. }
        | ParamRule::IntegerArrayElementsInRange { .. }
        | ParamRule::RealArrayElements { .. }
        | ParamRule::BooleanArrayElements { .. }
        | ParamRule::BooleanArrayTrueCountEquals { .. }
        | ParamRule::RealMatrixElements { .. }
        | ParamRule::TimeTableMatrix { .. }
        | ParamRule::TimeTableOffset { .. } => [None, None],
    }
}

/// The parameters that `rule` compares, that `params` leaves out and that have a literal default
/// in `class_path`, each with that default: the value a block built from `params` runs on.
///
/// Empty for a rule that does not compare two scalars, and for a class that is not registered. A
/// parameter without a literal default is not among them: one that is required is a finding of its
/// own, and one that is worked out is [`crate::derived_parameter_value`]'s. Judges nothing.
/// Total; never panics.
///
/// ```
/// use oce_blocks::{ParamRule, compared_defaults};
/// use oce_model::{ParamTable, Value};
///
/// let limits = ParamRule::RealLessOrEqual { lower: "yMin", upper: "yMax" };
/// let params = ParamTable { values: vec![("yMin".into(), Value::Real(5.0))] };
/// let left_out: Vec<_> = compared_defaults("CDL.Reals.PID", limits, &params).collect();
/// assert!(matches!(left_out[..], [("yMax", Value::Real(default))] if default == 1.0));
/// ```
pub fn compared_defaults<'a>(
    class_path: &'a str,
    rule: ParamRule,
    params: &'a ParamTable,
) -> impl Iterator<Item = (&'static str, Value)> + 'a {
    compared(rule)
        .into_iter()
        .flatten()
        .filter(|name| registry::find(params, name).is_none())
        .filter_map(|name| {
            let default = registry::param_defaults(class_path)
                .iter()
                .find(|default| default.name == name)?;
            match default.default {
                DefaultSource::Literal(DefaultLiteral::Real(value)) => {
                    Some((name, Value::Real(value)))
                }
                DefaultSource::Literal(DefaultLiteral::Integer(value)) => {
                    Some((name, Value::Integer(value)))
                }
                // No rule compares a value of another kind, and the others are no literals.
                DefaultSource::Literal(
                    DefaultLiteral::Boolean(_)
                    | DefaultLiteral::Str(_)
                    | DefaultLiteral::EnumMember(_),
                )
                | DefaultSource::Derived { .. }
                | DefaultSource::Required => None,
            }
        })
}

#[cfg(test)]
#[path = "compared_defaults_tests.rs"]
mod tests;
