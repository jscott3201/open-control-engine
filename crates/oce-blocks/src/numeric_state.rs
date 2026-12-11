//! Live Real fields of a seeded or structurally validated block region. State sites use
//! resolved offsets, including the physical cell of a history ring. Never used per tick.

use crate::dynamics::is_first_tick;
use crate::state_contract_registry::{Validator, validator};
use crate::{discrete, discrete_sampled, integers_stage, logical_proof, logical_timing as timing};
use crate::{
    logical_variable_pulse, reals_filters, reals_integrator, reals_moving_average, reals_ramp,
    utilities,
};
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
        if !is_first_tick(words[base + timing::TD_PREV_T_WORD])
            && words[base + timing::TD_PREV_U_WORD] != 0
            && words[base + timing::TD_HELD_WORD] == 0
        {
            real(base + timing::TD_TIMER_WORD);
        }
        clock(base + timing::TD_PREV_T_WORD);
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
                real(discrete::UNIT_DELAY_HELD_WORD);
                real(discrete::UNIT_DELAY_STAGED_WORD);
                if words[discrete::UNIT_DELAY_INITIALIZED_WORD] != 0 {
                    real(discrete::UNIT_DELAY_T0_WORD);
                }
            }
            "CDL.Discrete.FirstOrderHold" => {
                use discrete_sampled::{
                    FIRST_ORDER_HOLD_INITIALIZED_WORD, FIRST_ORDER_HOLD_PRE_U_SAMPLE_WORD,
                    FIRST_ORDER_HOLD_SLOPE_WORD, FIRST_ORDER_HOLD_T_SAMPLE_WORD,
                    FIRST_ORDER_HOLD_T0_WORD, FIRST_ORDER_HOLD_U_SAMPLE_WORD,
                };
                if words[FIRST_ORDER_HOLD_INITIALIZED_WORD] != 0 {
                    for i in [
                        FIRST_ORDER_HOLD_T0_WORD,
                        FIRST_ORDER_HOLD_T_SAMPLE_WORD,
                        FIRST_ORDER_HOLD_U_SAMPLE_WORD,
                        FIRST_ORDER_HOLD_PRE_U_SAMPLE_WORD,
                        FIRST_ORDER_HOLD_SLOPE_WORD,
                    ] {
                        real(i);
                    }
                }
            }
            // Sampler and ZeroOrderHold share their update and layout.
            _ => {
                if words[discrete_sampled::SAMPLED_INITIALIZED_WORD] != 0 {
                    real(discrete_sampled::SAMPLED_HELD_WORD);
                    real(discrete_sampled::SAMPLED_T0_WORD);
                }
            }
        },
        Validator::TriggeredSampler => real(discrete::TRIGGERED_SAMPLER_HELD_WORD),
        Validator::TriggeredMax => {
            if words[discrete::TRIGGERED_MAX_HAS_HISTORY_WORD] != 0 {
                real(discrete::TRIGGERED_MAX_HELD_WORD);
            }
        }
        Validator::TriggeredMovingMean => {
            let count = words[discrete::TRIGGERED_MOVING_MEAN_COUNTER_WORD] as usize;
            if count != 0 {
                real(discrete::TRIGGERED_MOVING_MEAN_HELD_WORD);
                for i in 0..count {
                    real(discrete::TRIGGERED_MOVING_MEAN_SAMPLE_WORDS_START + i);
                }
            }
        }
        Validator::IntegerStage => {
            use integers_stage::{
                LOWER_THRESHOLD_WORD, PREV_T_WORD, T_NEXT_WORD, UPPER_THRESHOLD_WORD,
            };
            if !is_first_tick(words[PREV_T_WORD]) {
                for i in [
                    T_NEXT_WORD,
                    UPPER_THRESHOLD_WORD,
                    LOWER_THRESHOLD_WORD,
                    PREV_T_WORD,
                ] {
                    real(i);
                }
            }
        }
        Validator::Proof => {
            use logical_proof::{DEL_CHE_FAL, DEL_CHE_TRU, PAS_DEB, TRU_DEL, VAL_TRU};
            for base in [VAL_TRU, TRU_DEL, DEL_CHE_TRU, DEL_CHE_FAL] {
                delay(base);
            }
            if words[PAS_DEB + logical_proof::TIMER_PREV_U_WORD] != 0
                && !is_first_tick(words[PAS_DEB + logical_proof::TIMER_PREV_T_WORD])
            {
                real(PAS_DEB + logical_proof::TIMER_ENTRY_WORD);
            }
            clock(PAS_DEB + logical_proof::TIMER_PREV_T_WORD);
        }
        Validator::Timer => {
            if words[timing::PREV_U_WORD] != 0 && !is_first_tick(words[timing::PREV_T_WORD]) {
                real(timing::ACC_WORD);
            }
            clock(timing::PREV_T_WORD);
        }
        Validator::TrueDelay => delay(0),
        Validator::TimerAccumulating => {
            real(timing::ACC_WORD);
            clock(timing::PREV_T_WORD);
        }
        Validator::Integrator => {
            real(reals_integrator::X_WORD);
            clock(reals_integrator::PREV_T_WORD);
        }
        Validator::Derivative | Validator::LimitSlewRate => {
            if !is_first_tick(words[reals_filters::PREV_T_WORD]) {
                if matches!(contract, Validator::Derivative)
                    || crate::registry::bool_param(params, "enable", true)
                {
                    real(reals_filters::X_WORD);
                }
                real(reals_filters::PREV_T_WORD);
            }
        }
        Validator::TrueHold => {
            if !is_first_tick(words[timing::HOLD_PREV_T_WORD])
                && (class == "CDL.Logical.TrueFalseHold" || words[timing::HOLD_HELD_WORD] != 0)
            {
                real(timing::HOLD_TIMER_WORD);
            }
            clock(timing::HOLD_PREV_T_WORD);
        }
        Validator::VariablePulse => {
            use logical_variable_pulse::{PREV_T_WORD, SAMPLED_U_WORD, T0_WORD, TIMER_WORD};
            real(SAMPLED_U_WORD);
            if !is_first_tick(words[PREV_T_WORD]) {
                for i in [T0_WORD, TIMER_WORD, PREV_T_WORD] {
                    real(i);
                }
            }
        }
        Validator::MovingAverage => reals_moving_average::visit_history(words, real),
        Validator::Pid => crate::pid::observe_history(params, words, probe),
        Validator::Ramp => {
            if words[reals_ramp::PREV_ACTIVE_WORD] != 0 {
                real(reals_ramp::Y_INTERNAL_WORD);
            }
            clock(reals_ramp::PREV_T_WORD);
        }
        Validator::SunRiseSet => {
            use utilities::{
                SUN_INITIALIZED_WORD, SUN_NEXT_RISE_WORD, SUN_NEXT_SET_WORD, SUN_START_TIME_WORD,
            };
            if words[SUN_INITIALIZED_WORD] != 0 {
                for i in [SUN_NEXT_RISE_WORD, SUN_NEXT_SET_WORD, SUN_START_TIME_WORD] {
                    real(i);
                }
            }
        }
    }
}
