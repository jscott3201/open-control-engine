use alloc::boxed::Box;
use oce_model::ParamTable;

use super::real_param;
use crate::slew_rate_limits::{SMALLEST_SLEW_RATE, SMALLEST_TIME_CONSTANT};
use crate::{Block, ParamDefault, ParamRule, Ramp, RegistryEntry};

const RAISING_SLEW_RATE_FALLBACK: f64 = 1.0;

pub(super) const RAMP_PARAM_DEFAULTS: &[ParamDefault] = &[
    param_default_required!("raisingSlewRate"),
    param_default_derived!("fallingSlewRate", "-raisingSlewRate"),
    param_default_derived!("Td", "raisingSlewRate * 0.001"),
];

pub(super) const ENTRIES: &[RegistryEntry] = &[RegistryEntry {
    class_path: "CDL.Reals.Ramp",
    make: make_ramp,
}];

pub(super) const RAMP_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "raisingSlewRate",
        kind: oce_model::ValueType::Real,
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

/// `Ramp.fallingSlewRate` where a model leaves it out.
pub(super) fn ramp_falling_slew_rate(p: &ParamTable) -> f64 {
    -real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK)
}

/// `Ramp.Td` where a model leaves it out.
pub(super) fn ramp_td(p: &ParamTable) -> f64 {
    real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK) * 0.001
}

fn make_ramp(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Ramp {
        raising_slew_rate: real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK),
        falling_slew_rate: real_param(p, "fallingSlewRate", ramp_falling_slew_rate(p)),
        td: real_param(p, "Td", ramp_td(p)),
    })
}
