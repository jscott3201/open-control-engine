//! The shared step of the `CDL.Reals` classes whose state is a plain integral.
//!
//! `IntegratorWithReset` and `MovingAverage` hold their input over an interval, so the integral over
//! it is one product and one sum. The other continuous classes take the exact steps of `held_input`.
//! State layout stays owned by each block module, and the step's length `dt` is the frame driver's
//! ([`crate::Ctx::step`]): no block stores a previous time (issue #1164).

/// `x + slope * dt`: the integral after `dt` seconds of a `slope` that does not change over them.
/// The advance pass calls it, which observes nothing: the emit and the commit see the result.
#[must_use]
pub(crate) fn forward_euler_accumulate(x: f64, slope: f64, dt: f64) -> f64 {
    x + slope * dt
}
