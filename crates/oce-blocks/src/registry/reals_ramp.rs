use alloc::boxed::Box;
use oce_model::ParamTable;

use super::real_param;
use crate::{Block, ParamDefault, Ramp, RegistryEntry};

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

fn make_ramp(p: &ParamTable) -> Box<dyn Block> {
    let raising_slew_rate = real_param(p, "raisingSlewRate", RAISING_SLEW_RATE_FALLBACK);
    Box::new(Ramp {
        raising_slew_rate,
        falling_slew_rate: real_param(p, "fallingSlewRate", -raising_slew_rate),
        td: real_param(p, "Td", raising_slew_rate * 0.001),
    })
}
