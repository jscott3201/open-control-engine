//! Shared discrete-time helpers for dynamic `CDL.Reals` blocks.
//!
//! State layout stays owned by each block module; this
//! module centralizes the tick-delta sentinel convention and the stable one-pole filter step so
//! integrators, PID, derivatives, and slew limiters do not drift.

use crate::numeric::Expression;
use crate::numeric::Probe;
use crate::{Ctx, Time};
use oce_model::determinism::{det_max, det_min};

#[cfg(test)]
#[path = "dynamics_tests.rs"]
mod tests;

/// First-tick sentinel for a stored previous-time word.
///
/// This deliberately aliases a NaN bit pattern. Model time is contractually non-NaN, and callers
/// compare raw bits before any `from_bits`, so the sentinel is never interpreted as a time.
pub(crate) const PREV_T_UNSET: u64 = u64::MAX;

#[must_use]
pub(crate) fn is_first_tick(prev_t_word: u64) -> bool {
    prev_t_word == PREV_T_UNSET
}

#[must_use]
pub(crate) fn tick_dt(t_now: Time, prev_t_word: u64) -> f64 {
    if is_first_tick(prev_t_word) {
        0.0
    } else {
        t_now - f64::from_bits(prev_t_word)
    }
}

/// Check a class's previous-time word against the frame driver's clock, in debug builds, before
/// the class's update overwrites the word.
///
/// The driver computes each frame's step and initial flag from its own previous accepted time
/// (issue #1164). Until the words retire, every class that stores one calls this once per
/// evaluation: the word must be unset exactly at the initial frame, and the step the class
/// derives from it must equal the driver's bit for bit. A context with no step supplied
/// ([`Ctx::with_step`]) is a direct single-block context and is not checked.
///
/// # Panics
/// In a debug build, when the word and a supplied driver clock disagree. Never in release.
#[inline]
pub(crate) fn check_driver_clock(ctx: &Ctx<'_>, prev_t_word: u64) {
    if cfg!(debug_assertions)
        && let Some(step) = ctx.step
    {
        assert_eq!(
            is_first_tick(prev_t_word),
            ctx.is_initial(),
            "previous-time word and the driver's initial flag disagree (issue #1164)"
        );
        assert_eq!(
            tick_dt(ctx.t(), prev_t_word).to_bits(),
            step.to_bits(),
            "previous-time word and the driver's step disagree (issue #1164)"
        );
    }
}

#[must_use]
pub(crate) fn forward_euler_accumulate(probe: Probe<'_>, x: f64, slope: f64, dt: f64) -> f64 {
    let increment = probe.real(Expression::IntegralIncrement, slope * dt);
    probe.real(Expression::IntegralSum, x + increment)
}

#[must_use]
pub(crate) fn first_order_filter_implicit(
    probe: Probe<'_>,
    x: f64,
    input: f64,
    time_const: f64,
    dt: f64,
) -> f64 {
    let alpha = probe.real(Expression::FilterStepRatio, dt / time_const);
    let contribution = probe.real(Expression::WeightedFilterInput, alpha * input);
    let numerator = probe.real(Expression::FilterNumerator, x + contribution);
    probe.real(Expression::FilteredValue, numerator / (1.0 + alpha))
}

/// Limit the implicit filter's increment to the falling and rising steps for this frame.
pub(crate) fn slew_limited_step(
    probe: Probe<'_>,
    x: f64,
    input: f64,
    time_const: f64,
    dt: f64,
    falling: f64,
    rising: f64,
) -> f64 {
    let filtered = first_order_filter_implicit(probe, x, input, time_const, dt);
    let increment = probe.real(Expression::FilterIncrement, filtered - x);
    let lower = probe.real(Expression::FallingStep, falling * dt);
    let upper = probe.real(Expression::RisingStep, rising * dt);
    x + det_min(det_max(increment, lower), upper)
}
