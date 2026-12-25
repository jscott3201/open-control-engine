//! Shared discrete-time helpers for dynamic `CDL.Reals` blocks.
//!
//! State layout stays owned by each block module; this module centralizes the forward-Euler
//! accumulation, which the integrator, the moving average and the PID classes share, and the
//! implicit one-pole filter step, which only the PID classes still use: `Derivative`,
//! `LimitSlewRate` and `Ramp` take the exact steps of `held_input` (issue #1213). Each step's
//! length `dt` is the frame driver's ([`crate::Ctx::step`]): no block stores a previous time
//! (issue #1164).

use crate::numeric::Expression;
use crate::numeric::Probe;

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
