use alloc::boxed::Box;
use oce_model::ParamTable;

use super::{bool_param, real_param};
use crate::{
    Block, FallingEdge, Latch, LogicalChange, ParamDefault, ParamRule, RegistryEntry, Timer,
    TimerAccumulating, Toggle, TrueDelay, TrueFalseHold, TrueHoldWithReset,
};

const PRE_U_START_DEFAULT: bool = false;
const TIMER_T_DEFAULT: f64 = 0.0;
const TRUE_DELAY_TIME_FALLBACK: f64 = 0.0;
const TRUE_DELAY_ON_INIT_DEFAULT: bool = false;
const TRUE_HOLD_DURATION_FALLBACK: f64 = 0.0;
const TRUE_HOLD_WITH_RESET_DURATION_DEFAULT: f64 = 0.0;

pub(super) const EDGE_PARAM_DEFAULTS: &[ParamDefault] =
    &[param_default_boolean!("pre_u_start", PRE_U_START_DEFAULT)];
pub(super) const TIMER_PARAM_DEFAULTS: &[ParamDefault] =
    &[param_default_real!("t", TIMER_T_DEFAULT)];
pub(super) const TRUE_DELAY_PARAM_DEFAULTS: &[ParamDefault] = &[
    param_default_required!("delayTime"),
    param_default_boolean!("delayOnInit", TRUE_DELAY_ON_INIT_DEFAULT),
];
pub(super) const TRUE_FALSE_HOLD_PARAM_DEFAULTS: &[ParamDefault] = &[
    param_default_required!("trueHoldDuration"),
    param_default_derived!("falseHoldDuration", "trueHoldDuration"),
];
pub(super) const TRUE_HOLD_WITH_RESET_PARAM_DEFAULTS: &[ParamDefault] = &[param_default_real!(
    "duration",
    TRUE_HOLD_WITH_RESET_DURATION_DEFAULT
)];

pub(super) const ENTRIES: &[RegistryEntry] = &[
    RegistryEntry {
        class_path: "CDL.Logical.FallingEdge",
        make: make_falling_edge,
    },
    RegistryEntry {
        class_path: "CDL.Logical.Change",
        make: make_logical_change,
    },
    RegistryEntry {
        class_path: "CDL.Logical.Latch",
        make: make_latch,
    },
    RegistryEntry {
        class_path: "CDL.Logical.Toggle",
        make: make_toggle,
    },
    RegistryEntry {
        class_path: "CDL.Logical.Timer",
        make: make_timer,
    },
    RegistryEntry {
        class_path: "CDL.Logical.TimerAccumulating",
        make: make_timer_accumulating,
    },
    RegistryEntry {
        class_path: "CDL.Logical.TrueDelay",
        make: make_true_delay,
    },
    RegistryEntry {
        class_path: "CDL.Logical.TrueFalseHold",
        make: make_true_false_hold,
    },
    RegistryEntry {
        class_path: "CDL.Logical.TrueHoldWithReset",
        make: make_true_hold_with_reset,
    },
];

/// Upstream `TrueDelay.mo` (pin `a131864`) declares `parameter Real delayTime` with NO default
/// value (`delayOnInit` defaults to `false`). Omitting it previously fell through to a silent
/// `delayTime=0` engine default, disabling the rising-edge delay; there is no upstream `min`
/// annotation and the equations guard with `delayTime > 0`, so `delayTime` is required with no
/// value bound.
pub(super) const TRUE_DELAY_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "delayTime",
    kind: oce_model::ValueType::Real,
}];

/// Upstream `TrueFalseHold.mo` (pin `a131864`) declares `parameter Real trueHoldDuration` with NO
/// default value; `falseHoldDuration` DOES have a default (`= trueHoldDuration`) and so stays
/// optional. Omitting `trueHoldDuration` previously fell through to a silent `0` engine default,
/// disabling the minimum-hold dwell (on/off chatter); no upstream `min` annotation, so it is
/// required with no value bound.
pub(super) const TRUE_FALSE_HOLD_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "trueHoldDuration",
    kind: oce_model::ValueType::Real,
}];

fn make_falling_edge(p: &ParamTable) -> Box<dyn Block> {
    Box::new(FallingEdge {
        pre_u_start: bool_param(p, "pre_u_start", PRE_U_START_DEFAULT),
    })
}

fn make_logical_change(p: &ParamTable) -> Box<dyn Block> {
    Box::new(LogicalChange {
        pre_u_start: bool_param(p, "pre_u_start", PRE_U_START_DEFAULT),
    })
}

fn make_latch(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Latch)
}

fn make_toggle(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Toggle)
}

fn make_timer(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Timer {
        t: real_param(p, "t", TIMER_T_DEFAULT),
    })
}

fn make_timer_accumulating(p: &ParamTable) -> Box<dyn Block> {
    Box::new(TimerAccumulating {
        t: real_param(p, "t", TIMER_T_DEFAULT),
    })
}

fn make_true_delay(p: &ParamTable) -> Box<dyn Block> {
    Box::new(TrueDelay {
        delay_time: real_param(p, "delayTime", TRUE_DELAY_TIME_FALLBACK),
        delay_on_init: bool_param(p, "delayOnInit", TRUE_DELAY_ON_INIT_DEFAULT),
    })
}

/// `TrueFalseHold.falseHoldDuration` where a model leaves it out.
pub(super) fn true_false_hold_false_hold_duration(p: &ParamTable) -> f64 {
    real_param(p, "trueHoldDuration", TRUE_HOLD_DURATION_FALLBACK)
}

fn make_true_false_hold(p: &ParamTable) -> Box<dyn Block> {
    Box::new(TrueFalseHold {
        true_hold_duration: real_param(p, "trueHoldDuration", TRUE_HOLD_DURATION_FALLBACK),
        false_hold_duration: real_param(
            p,
            "falseHoldDuration",
            true_false_hold_false_hold_duration(p),
        ),
    })
}

fn make_true_hold_with_reset(p: &ParamTable) -> Box<dyn Block> {
    Box::new(TrueHoldWithReset {
        duration: real_param(p, "duration", TRUE_HOLD_WITH_RESET_DURATION_DEFAULT),
    })
}
