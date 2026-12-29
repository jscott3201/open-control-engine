//! Limits that the parameter check applies beside a class's own rules (issue #1354).
//!
//! A class's [`ParamRule`] list is part of its signature, and so of every content id and of the
//! catalog tag. A limit that only refuses more values changes no result a valid model computes, so
//! it goes into the table here instead: a row moves no content id, no class signature and no
//! catalog tag.
//!
//! The parameter check of `oce-validate` applies the table, at a load and after a parameter
//! change alike, and `oce-api` shows its bounds in `ParamAttrs`. Nothing that builds or runs a
//! block reads it, and neither does the compiled-schedule blob decoder: like the class rules, a
//! limit is the load gate's to enforce.

use crate::ParamRule;
use crate::slew_rate_limits::{SMALLEST_SLEW_RATE, SMALLEST_TIME_CONSTANT};

/// What the parameter check applies to one class beside its own rules.
///
/// ```compile_fail,E0639
/// use oce_blocks::ParamLimits;
/// fn rebuild(row: ParamLimits) { let _ = ParamLimits { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::ParamLimits;
/// fn inspect(row: ParamLimits) { let ParamLimits { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct ParamLimits {
    /// The class, by its canonical path.
    pub class_path: &'static str,
    /// Further rules, judged like the class's own, but not about a parameter that the class's own
    /// rules or its kind already refuse: one wrong value is one finding.
    pub rules: &'static [ParamRule],
    /// The parameters that are judged where a model leaves them out: by the class's rules and by
    /// [`Self::rules`], on the value that the block works out
    /// ([`crate::derived_parameter_value`]), where the parameter it is worked out from is not
    /// refused itself. A parameter with a literal default needs no entry: a rule that compares two
    /// parameters reads that default in every class ([`crate::compared_defaults()`]), and a rule
    /// about one parameter holds for its default. A rule says nothing about any other parameter
    /// that is left out.
    pub judged_when_left_out: &'static [&'static str],
}

impl ParamLimits {
    /// The row of `class_path`.
    #[must_use]
    pub const fn new(
        class_path: &'static str,
        rules: &'static [ParamRule],
        judged_when_left_out: &'static [&'static str],
    ) -> Self {
        Self {
            class_path,
            rules,
            judged_when_left_out,
        }
    }
}

/// The limits in force, at most one row for each class.
pub const PARAM_LIMITS: &[ParamLimits] = &[
    // The class has the minimum that `VariablePulse.mo` declares for `minTruFalHol` as a rule of its
    // own. The row holds the value `0.01 * period` to it where the model leaves the parameter out, so
    // a `period` of zero or below is refused there (issue #1343).
    ParamLimits::new("CDL.Logical.VariablePulse", &[], &["minTruFalHol"]),
    // The limits that `LimitSlewRate.mo` declares (issue #1338). `fallingSlewRate` needs no
    // judging where it is left out: it is then the raising rate with its sign changed, and so
    // inside its limit exactly where that one is.
    ParamLimits::new(
        "CDL.Reals.LimitSlewRate",
        &[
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
        ],
        &["Td"],
    ),
];

#[cfg(test)]
#[path = "param_limits_tests.rs"]
mod tests;
