//! Live Real fields of a seeded or structurally validated block region. State sites use
//! resolved offsets, including the physical cell of a history ring. Never used per tick.

use crate::dynamics::is_first_tick;
use crate::state_contract_registry::{Validator, validator};
use oce_model::ParamTable;

use super::{Probe, Site};

#[cfg(test)]
#[path = "numeric_state_tests.rs"]
mod tests;

/// Observe the live numeric fields of an initialized region or a proposed continuation.
/// Entry accepts a continuation before the next input is known: a field remains live if
/// some next frame can read it, even if a reset on a particular frame would replace it.
/// The state contract owns the integer tags, sentinels and occupancies; they are never
/// interpreted as floating point. The probe retains the first fault in declaration order.
///
/// # Panics
/// The caller must supply the matching resolved class, parameters and a seeded or
/// structurally validated region. This is not a validator for untrusted word arrays.
#[doc(hidden)]
pub fn observe_live_state(class: &str, params: &ParamTable, words: &[u64], probe: Probe<'_>) {
    if !probe.enabled() || words.is_empty() {
        return;
    }
    let Some(contract) = validator(class) else {
        return;
    };
    let real = |i: usize| {
        probe.observe(Site::State(i), f64::from_bits(words[i]));
    };
    let clock = |i: usize| {
        if !is_first_tick(words[i]) {
            real(i);
        }
    };
    let delay = |base: usize| {
        if !is_first_tick(words[base + 1]) && words[base + 2] != 0 && words[base + 3] == 0 {
            real(base);
        }
        clock(base + 1);
    };
    match contract {
        Validator::IntegerChange
        | Validator::OnCounter
        | Validator::LogicalEdge
        | Validator::LogicalLatch
        | Validator::SampleTrigger
        | Validator::Comparator => {}
        Validator::Sampled => match class {
            "CDL.Discrete.UnitDelay" => {
                real(0);
                real(1);
                if words[4] != 0 {
                    real(2);
                }
            }
            "CDL.Discrete.FirstOrderHold" => {
                if words[0] != 0 {
                    for i in [1, 3, 4, 5, 6] {
                        real(i);
                    }
                }
            }
            // Sampler and ZeroOrderHold share their update and layout.
            _ => {
                if words[3] != 0 {
                    real(0);
                    real(1);
                }
            }
        },
        Validator::TriggeredSampler => real(0),
        Validator::TriggeredMax => {
            if words[2] != 0 {
                real(0);
            }
        }
        Validator::TriggeredMovingMean => {
            if words[2] != 0 {
                real(0);
                for i in 0..words[2] as usize {
                    real(4 + i);
                }
            }
        }
        Validator::IntegerStage => {
            if !is_first_tick(words[7]) {
                for i in [1, 2, 3, 7] {
                    real(i);
                }
            }
        }
        Validator::Proof => {
            for base in [0, 4, 8, 12] {
                delay(base);
            }
            if words[18] != 0 && !is_first_tick(words[17]) {
                real(16);
            }
            clock(17);
        }
        Validator::Timer => {
            if words[2] != 0 && !is_first_tick(words[1]) {
                real(0);
            }
            clock(1);
        }
        Validator::TrueDelay => delay(0),
        Validator::Integrator | Validator::TimerAccumulating => {
            real(0);
            clock(1);
        }
        Validator::Derivative | Validator::LimitSlewRate => {
            if !is_first_tick(words[1]) {
                if matches!(contract, Validator::Derivative)
                    || crate::registry::bool_param(params, "enable", true)
                {
                    real(0);
                }
                real(1);
            }
        }
        Validator::TrueHold => {
            if !is_first_tick(words[2]) && (class == "CDL.Logical.TrueFalseHold" || words[0] != 0) {
                real(1);
            }
            clock(2);
        }
        Validator::VariablePulse => {
            real(0);
            if !is_first_tick(words[4]) {
                for i in [1, 3, 4] {
                    real(i);
                }
            }
        }
        Validator::MovingAverage => {
            real(0);
            if !is_first_tick(words[2]) {
                real(1);
                real(2);
            }
            let capacity = (words.len() - 6) / 2;
            for logical in 0..words[4] as usize {
                let slot = (words[3] as usize + logical) % capacity;
                real(6 + slot);
                real(6 + capacity + slot);
            }
        }
        Validator::Pid => crate::pid::observe_history(params, words, probe),
        Validator::Ramp => {
            if words[1] != 0 {
                real(0);
            }
            clock(2);
        }
        Validator::SunRiseSet => {
            if words[3] != 0 {
                for i in 0..3 {
                    real(i);
                }
            }
        }
    }
}
