//! Shared discrete-time helpers for dynamic `CDL.Reals` blocks.
//!
//! State layout stays owned by each block module; this module centralizes the forward-Euler
//! accumulation and the stable one-pole filter step so integrators, PID, derivatives, and slew
//! limiters do not drift. Each step's length `dt` is the frame driver's ([`crate::Ctx::step`]):
//! no block stores a previous time (issue #1164).

use crate::numeric::Expression;
use crate::numeric::Probe;
use oce_model::determinism::{det_max, det_min};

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
