//! The parameter limits that `CDL.Reals.LimitSlewRate` and `CDL.Reals.Ramp` share.
//!
//! Both vendored sources (pin `a131864`) declare the same three parameters with the same limits,
//! and assert the signs of the two rates besides:
//!
//! | Parameter | Source | Limit |
//! | --- | --- | --- |
//! | `raisingSlewRate` | `min=Constants.small`, `assert(raisingSlewRate > 0)` | at least [`SMALLEST_SLEW_RATE`] |
//! | `fallingSlewRate` | `max=-Constants.small`, `assert(fallingSlewRate < 0)` | at most minus [`SMALLEST_SLEW_RATE`] |
//! | `Td` | `min=Constants.eps` | at least [`SMALLEST_TIME_CONSTANT`] |
//!
//! The limits are stricter than the asserts, so a value inside them passes both. This module holds
//! the class rules that refuse a value outside them ([`SLEW_RATE_PARAM_RULES`]) and the operands
//! that a block hands to its step ([`SlewLimits`]). A value that the rules admit is an operand as
//! it is, bit for bit.
//!
//! The rules judge a value that a model gives. A `Td` that the model leaves out is a multiple of
//! the rate, and [`crate::derived_default_fault`] judges it for `LimitSlewRate`.

use oce_model::ValueType;

use crate::ParamRule;

/// `CDL.Constants.small`: the smallest raising rate, and the smallest size of a falling one, in
/// units of value per second.
pub(crate) const SMALLEST_SLEW_RATE: f64 = 1e-37;

/// `CDL.Constants.eps`: the smallest derivative time constant, in seconds.
pub(crate) const SMALLEST_TIME_CONSTANT: f64 = 1e-15;

/// The class rules of both classes. `raisingSlewRate` has no default in either source.
pub(crate) const SLEW_RATE_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "raisingSlewRate",
        kind: ValueType::Real,
    },
    ParamRule::RealGreaterOrEqual {
        name: "raisingSlewRate",
        min: SMALLEST_SLEW_RATE,
    },
    ParamRule::RealLessOrEqualConstant {
        name: "fallingSlewRate",
        max: -SMALLEST_SLEW_RATE,
    },
    ParamRule::RealGreaterOrEqual {
        name: "Td",
        min: SMALLEST_TIME_CONSTANT,
    },
];

/// What the step of either class takes from its parameters: rates of the right sign and a
/// positive time constant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlewLimits {
    /// The rate the output falls at when it is limited, below zero.
    pub(crate) falling: f64,
    /// The rate the output rises at when it is limited, above zero.
    pub(crate) rising: f64,
    /// The derivative time constant in seconds, above zero.
    pub(crate) td: f64,
}

impl SlewLimits {
    /// The operands for three parameter values.
    ///
    /// Each value inside the source's limit is returned as it is. No load and no parameter change
    /// gives another one, but a compiled program runs its values as written, and so does a block
    /// built directly. There a raising rate or a time constant outside its limit, a NaN included,
    /// becomes the limit itself, and such a falling rate becomes the raising one with its sign
    /// changed, which is the source's default for it. So the step never divides by zero and never
    /// moves away from its input. Total; never panics.
    pub(crate) fn of(raising_slew_rate: f64, falling_slew_rate: f64, td: f64) -> Self {
        let rising = if raising_slew_rate >= SMALLEST_SLEW_RATE {
            raising_slew_rate
        } else {
            SMALLEST_SLEW_RATE
        };
        Self {
            falling: if falling_slew_rate <= -SMALLEST_SLEW_RATE {
                falling_slew_rate
            } else {
                -rising
            },
            rising,
            td: if td >= SMALLEST_TIME_CONSTANT {
                td
            } else {
                SMALLEST_TIME_CONSTANT
            },
        }
    }
}

#[cfg(test)]
#[path = "slew_rate_limits_tests.rs"]
mod tests;
