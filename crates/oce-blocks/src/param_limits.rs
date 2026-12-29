//! Limits that the parameter check applies beside a class's own rules (issue #1354).
//!
//! A class's [`ParamRule`] list is part of its signature, and so of every content id and of the
//! catalog tag. A limit that only refuses more values changes no result a valid model computes, so
//! it goes into the table here instead: a row moves no content id, no class signature and no
//! catalog tag.
//!
//! The parameter check of `oce-validate` applies the table, at a load and after a parameter
//! change alike. `oce-api` shows its bounds in `ParamAttrs` and its rows in `parameter_limits()`,
//! which `oce catalog` prints. Nothing that builds or runs a block reads it, and neither does the
//! compiled-schedule blob decoder: like the class rules, a limit is the load gate's to enforce.

use crate::ParamRule;
use crate::logical::SMALLEST_SAMPLE_PERIOD;
use crate::reals_filters::MIN_PARAM as SMALLEST_DERIVATIVE_TIME;
use crate::reals_moving_average::MIN_DELTA;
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
    /// The parameters whose used value ([`crate::used_parameter_value`]) has to be finite. A class can
    /// run on another value than the given one, and that value can overflow although every given one is
    /// finite. The model is refused then, as for a worked-out value that overflows, and the value to
    /// correct is its operand ([`crate::used_parameter_operand`]).
    ///
    /// This check comes before every rule and waits for none. So a row may name a parameter here only
    /// where nothing else refuses a value of the operand from which the used value overflows: not its
    /// kind, not a rule that names it, and not the check of a value worked out from it. Otherwise one
    /// wrong value would have two findings. The one rule that waits for this check is
    /// [`ParamRule::RealGreaterOrEqualScaledWarning`] on the same parameter.
    pub finite_when_used: &'static [&'static str],
}

impl ParamLimits {
    /// The row of `class_path`, with no entry in [`Self::finite_when_used`].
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
            finite_when_used: &[],
        }
    }

    /// This row with `parameters` as its [`Self::finite_when_used`].
    #[must_use]
    pub const fn with_finite_when_used(self, parameters: &'static [&'static str]) -> Self {
        Self {
            finite_when_used: parameters,
            ..self
        }
    }
}

/// The one limit of the four comparison blocks: a hysteresis of zero or more (issue #1344).
/// `-0.0` is inside it, because `-0.0 >= 0` is true.
const HYSTERESIS_NOT_NEGATIVE: &[ParamRule] = &[ParamRule::RealGreaterOrEqual {
    name: "h",
    min: 0.0,
}];

/// The one limit of the two PID controllers (issue #1401). In the modes with a derivative part,
/// `PID.mo` and `PIDWithReset.mo` give `Td/Nd` to the input `T` of a `Derivative`, which declares
/// `min=100*Constants.eps` and divides by `max(T, 100*Constants.eps)`. The block here takes `Td/Nd`
/// as it is. Below that limit the gain of its derivative part, on the control error divided by `r`,
/// would be `k*Nd`, where that of the source is the smaller `k*Td/1E-13`.
///
/// The refused pairs are those whose `Td / Nd`, one division in `f64`, is below the double `1e-13`.
/// The source divides so for `T`, and the block does for the start value of its filter. The form
/// `Td >= 1e-13 * Nd` is another rule: it accepts `Td = 0.3` with `Nd = 3e12`, whose quotient is one
/// step below the limit.
const DERIVATIVE_TIME_NOT_TOO_SMALL: &[ParamRule] = &[ParamRule::RealQuotientGreaterOrEqual {
    dividend: "Td",
    divisor: "Nd",
    min: SMALLEST_DERIVATIVE_TIME,
    mode: "controllerType",
    members: &["PD", "PID"],
}];

/// The limits in force, at most one row for each class.
pub const PARAM_LIMITS: &[ParamLimits] = &[
    // `SampleTrigger.mo` declares `period` with `final min=Constants.small`. The class has a rule of
    // its own that the period is above 0, and the row adds the values between the two (issue #1346).
    ParamLimits::new(
        "CDL.Logical.Sources.SampleTrigger",
        &[ParamRule::RealGreaterOrEqual {
            name: "period",
            min: SMALLEST_SAMPLE_PERIOD,
        }],
        &[],
    ),
    // The class has the minimum that `VariablePulse.mo` declares for `minTruFalHol` as a rule of its
    // own. The row holds the value `0.01 * period` to it where the model leaves the parameter out, so
    // a `period` of zero or below is refused there (issue #1343). The block pulses with at least
    // `2.02 * minTruFalHol`, which overflows for a hold time above about `8.9e307` (issue #1428).
    ParamLimits::new("CDL.Logical.VariablePulse", &[], &["minTruFalHol"])
        .with_finite_when_used(&["period"]),
    // `Greater.mo`, `GreaterThreshold.mo`, `Less.mo` and `LessThreshold.mo` declare `h` with
    // `final min=0`, which is what the rows hold a model to. Their assertion of `h >= 0` is in the
    // inner block that exists only at `h >= 1E-10`, so it never sees a negative `h`. It is 0 where a
    // model leaves it out.
    ParamLimits::new("CDL.Reals.Greater", HYSTERESIS_NOT_NEGATIVE, &[]),
    ParamLimits::new("CDL.Reals.GreaterThreshold", HYSTERESIS_NOT_NEGATIVE, &[]),
    ParamLimits::new("CDL.Reals.Less", HYSTERESIS_NOT_NEGATIVE, &[]),
    ParamLimits::new("CDL.Reals.LessThreshold", HYSTERESIS_NOT_NEGATIVE, &[]),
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
    // `MovingAverage.mo` declares `delta` with `min=1E-5`. The class has a rule of its own that it is
    // above 0, and the row adds the values between the two (issue #1346).
    ParamLimits::new(
        "CDL.Reals.MovingAverage",
        &[ParamRule::RealGreaterOrEqual {
            name: "delta",
            min: MIN_DELTA,
        }],
        &[],
    ),
    // Both parameters have a literal default, and a rule about two parameters reads those. A model that
    // leaves `controllerType` out is a PI controller, which has no derivative part.
    ParamLimits::new("CDL.Reals.PID", DERIVATIVE_TIME_NOT_TOO_SMALL, &[]),
    ParamLimits::new("CDL.Reals.PIDWithReset", DERIVATIVE_TIME_NOT_TOO_SMALL, &[]),
    // The class has the three limits that `Ramp.mo` declares as rules of its own. The row holds the
    // value `raisingSlewRate * 0.001` of a `Td` that the model leaves out to the limit of `Td`
    // (issue #1346). `fallingSlewRate` needs no judging there, as for `LimitSlewRate`.
    ParamLimits::new("CDL.Reals.Ramp", &[], &["Td"]),
];

#[cfg(test)]
#[path = "param_limits_tests.rs"]
mod tests;
