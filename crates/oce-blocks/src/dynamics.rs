//! Shared discrete-time helpers for dynamic `CDL.Reals` blocks.
//!
//! State layout stays owned by each block module; this
//! module centralizes the tick-delta sentinel convention and the stable one-pole filter step so
//! integrators, PID, derivatives, and slew limiters do not drift.

use crate::Time;
use crate::numeric::Expression;
use crate::numeric::Probe;
use oce_model::determinism::{det_max, det_min};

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
