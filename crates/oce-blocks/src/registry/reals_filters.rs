use alloc::boxed::Box;
use oce_model::ParamTable;

use super::{bool_param, real_param};
use crate::{
    Block, Derivative, LimitSlewRate, MovingAverage, ParamDefault, ParamRule, RegistryEntry,
};

const DERIVATIVE_Y_START_DEFAULT: f64 = 0.0;
const RAISING_SLEW_RATE_FALLBACK: f64 = 1.0;
const ENABLE_DEFAULT: bool = true;
const MOVING_AVERAGE_DELTA_FALLBACK: f64 = 1.0;

pub(super) const DERIVATIVE_PARAM_DEFAULTS: &[ParamDefault] =
    &[param_default_real!("y_start", DERIVATIVE_Y_START_DEFAULT)];
pub(super) const LIMIT_SLEW_RATE_PARAM_DEFAULTS: &[ParamDefault] = &[
    param_default_required!("raisingSlewRate"),
    param_default_derived!("fallingSlewRate", "-raisingSlewRate"),
    param_default_derived!("Td", "raisingSlewRate * 10.0"),
    param_default_boolean!("enable", ENABLE_DEFAULT),
];
pub(super) const MOVING_AVERAGE_PARAM_DEFAULTS: &[ParamDefault] =
    &[param_default_required!("delta")];

pub(super) const ENTRIES: &[RegistryEntry] = &[
    RegistryEntry {
        class_path: "CDL.Reals.Derivative",
        make: make_derivative,
    },
    RegistryEntry {
        class_path: "CDL.Reals.LimitSlewRate",
        make: make_limit_slew_rate,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MovingAverage",
        make: make_moving_average,
    },
];

/// Upstream `LimitSlewRate.mo` (pin `a131864`) declares `raisingSlewRate` with NO default
/// (`fallingSlewRate` and `Td` default derived from it). Its limits on the three are the class's row
/// in [`crate::PARAM_LIMITS`], because a rule here is part of every content id (issue #1338).
pub(super) const LIMIT_SLEW_RATE_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "raisingSlewRate",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealGreaterThan {
        name: "Td",
        min: 0.0,
    },
];

/// Upstream `MovingAverage.mo` (pin `a131864`) declares `delta(min=1E-5)` with NO default.
pub(super) const MOVING_AVERAGE_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "delta",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealGreaterThan {
        name: "delta",
        min: 0.0,
    },
];

fn make_derivative(p: &ParamTable) -> Box<dyn Block> {
    // `k` and `T` are RealInput connectors upstream (declaration order k, T, u), not parameters;
    // `y_start` is the block's only parameter.
    Box::new(Derivative {
        y_start: real_param(p, "y_start", DERIVATIVE_Y_START_DEFAULT),
    })
}

/// `LimitSlewRate.fallingSlewRate` where a model leaves it out.
pub(super) fn limit_slew_rate_falling_slew_rate(p: &ParamTable) -> f64 {
    -real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK)
}

/// `LimitSlewRate.Td` where a model leaves it out.
pub(super) fn limit_slew_rate_td(p: &ParamTable) -> f64 {
    real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK) * 10.0
}

fn make_limit_slew_rate(p: &ParamTable) -> Box<dyn Block> {
    Box::new(LimitSlewRate {
        raising_slew_rate: real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK),
        falling_slew_rate: real_param(p, "fallingSlewRate", limit_slew_rate_falling_slew_rate(p)),
        td: real_param(p, "Td", limit_slew_rate_td(p)),
        enable: bool_param(p, "enable", ENABLE_DEFAULT),
    })
}

fn make_moving_average(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MovingAverage::new(real_param(
        p,
        "delta",
        MOVING_AVERAGE_DELTA_FALLBACK,
    )))
}
