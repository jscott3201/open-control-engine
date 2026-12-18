//! The exact responses of the first-order continuous classes to an input held over a step.
//!
//! Under the block-wise hold (`docs/design/block-wise-hold.md`, sections 1 and 2) a continuous
//! block treats its input as constant between two evaluation instants and advances its state by
//! its own exact response over the interval. This module holds the three kernels the decay
//! classes share, as pure functions of their operands:
//!
//! | Kernel | Equation it solves, input `v` held | Classes it is for |
//! | --- | --- | --- |
//! | [`decay_fraction`] | the fraction `1 - e^-a` of a first-order decay completed after `a` time constants | every decay step |
//! | [`decay_step`] | `der(x) = (v - x) / T` over `a = h / T` time constants | `Derivative`, the PID's derivative filter |
//! | [`slew_step`] | `der(y) = clamp((v - y) / Td, falling, rising)` over a step `h` | `LimitSlewRate`, `Ramp` |
//!
//! No class calls them yet (issue #1211): the classes switch in later steps of issue #1165, so
//! each kernel carries a `dead_code` expectation outside the crate's tests, which its first
//! caller removes (an expectation that is no longer met is a warning the gate refuses).
//!
//! **What every kernel is.** `no_std`, allocation-free and panic-free for every `f64` operand;
//! the only transcendental calls are `math::expm1` and `math::exp`, at most two a step. A kernel
//! reads no connector, raises no fault and probes nothing (decision D6 of the note: the output
//! probe at emit and the state probe at commit see the stored result). It does not canonicalise a
//! NaN: the caller stores every state word through `canonicalize_real`.
//!
//! **The step is positive.** The evaluator skips the advance at a zero step, so a kernel is never
//! reached with one. Called directly with `a = 0` or `h = 0` and finite operands, each returns a
//! state equal to the one it was given **by value**: each form is the state plus an increment
//! that is exactly zero, and that sum turns a `-0.0` state into `+0.0` (unless the increment is
//! itself `-0.0`, as it is while falling).
//!
//! **NaN propagates and sticks** (decision D7 and the lead decision of 2026-12-18 on issue
//! #1211). A NaN state, target, step or step number gives a NaN, in every branch and at every
//! step length: the saturation shortcut below never returns the target for a NaN state.

use crate::math;

/// The fraction of a first-order decay completed after `a` time constants: `g(a) = 1 - e^-a`,
/// computed as `-expm1(-a)` so that it keeps every digit for a small `a` (`1 - exp(-a)` loses
/// half of them near `a = 1e-8`).
///
/// `a` is a step divided by a time constant, dimensionless, and is expected non-negative.
///
/// - `g(+0) = +0`; `g(a) = a` itself for `0 <= a < 2^-54`, subnormals included.
/// - `g` rises with `a` and **rounds to exactly 1** from `a = 54 ln 2` (about `37.43`) on, and
///   is 1 for every larger `a`, `+inf` included. That is the saturation the decay step tests.
/// - A NaN gives a NaN. A negative `a` is outside the domain: the result is the IEEE value of the
///   expression, negative, `-0` for `-0` and `-inf` for `-inf`.
///
/// Within one unit in the last place of `1 - e^-a`, as far as the pinned `expm1` is (see
/// `math::expm1`). Never panics.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the decay classes call it when they switch to the held-input step (issue #1165)"
    )
)]
#[must_use]
pub(crate) fn decay_fraction(a: f64) -> f64 {
    -math::expm1(-a)
}

/// One exact step of `der(x) = (target - x) / T` with `target` held: the state after
/// `a = h / T` time constants, `target + (x - target) * e^-a`.
///
/// `x` and `target` share a unit; `a` is dimensionless and positive (the caller forms it, since
/// the classes differ in how: `h / T_nonZero` for `Derivative`). With `g = decay_fraction(a)`:
///
/// 1. **Saturation.** When `g` is exactly 1 and `x` is not NaN, the result is `target` itself,
///    bit for bit. Without the rule a long step lands one unit in the last place from the target
///    in about 6 % of cases. An infinite `x` with a finite `target` therefore returns `target`.
/// 2. **Overflow fallback.** Otherwise, when `x` and `target` are finite and `target - x` is
///    not, the result is `x * exp(-a) + target * g`, which is finite there (the operands have
///    opposite signs).
/// 3. **Increment form.** In every other case the result is `x + (target - x) * g`. A steady
///    state, `x == target`, is held bit for bit (except that `-0.0 + 0.0` is `+0.0`); the
///    fallback is never reached there.
///
/// Special values: a NaN `x`, `target` or `a` gives a NaN in every case (a NaN `x` skips rule 1
/// and takes the increment form). An infinite `target` with a finite `x` gives that infinity for
/// `a > 0`. An infinite `x` with `g < 1` gives the IEEE result of the increment form: NaN for a
/// finite `target`, and NaN for a `target` that is the same infinity (`inf - inf`). A zero step
/// number with finite operands gives `x` by value. Never panics.
///
/// Accuracy, for finite operands: within 9 units in the last place of the larger of `|x|` and
/// `|target|` of the exact response (the result itself can be far smaller than either, so its own
/// last place is not the measure); 2 units is the worst over the oracle's table. One step and the
/// same step in two parts agree within 30 such units, 3 measured. `held_input_oracle_tests.rs`
/// and `held_input_split_tests.rs` derive the two bounds and test them.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Derivative and the PID filter call it when they switch to the held-input step (issue #1165)"
    )
)]
#[must_use]
pub(crate) fn decay_step(x: f64, target: f64, a: f64) -> f64 {
    let g = decay_fraction(a);
    // A NaN state is never replaced by the target: it takes the increment form below.
    if g == 1.0 && !x.is_nan() {
        return target;
    }
    let distance = target - x;
    if x.is_finite() && target.is_finite() && !distance.is_finite() {
        x * math::exp(-a) + target * g
    } else {
        x + distance * g
    }
}

/// One exact step of the slew-rate limiter `der(y) = clamp((v - y) / td, falling, rising)` with
/// the input `v` held over a step `h`: the equation of `CDL.Reals.LimitSlewRate` while enabled
/// and of `CDL.Reals.Ramp`'s internal state while active.
///
/// `y` and `v` share a unit `U`; `td` and `h` are in seconds, `td > 0` and `h > 0`; `rising > 0`
/// and `falling < 0` are in `U/s`. The classes floor their parameters before calling. With
/// `d = v - y`, the regions are tested in the source's order, against the products as written:
///
/// 1. `d < falling * td`: the output falls at `falling` until `t1 = (d - falling * td) / falling`.
///    For `h <= t1` the result is `y + falling * h`. Otherwise the step enters the linear region
///    at distance exactly `falling * td` from `v` and decays for the rest:
///    `(v - falling * td) + (falling * td) * g((h - t1) / td)`, and `v` itself, bit for bit, when
///    that `g` is exactly 1.
/// 2. `d > rising * td`: the mirror image with `rising`.
/// 3. Otherwise (the linear region, where a NaN `d` also lands): [`decay_step`] from `y` toward
///    `v` over `h / td`, with its saturation rule and its overflow fallback.
///
/// There is one switch at most and no iteration: the linear region is absorbing under a held
/// input, and the regime is carried across the switch, not re-classified from a rounded state.
///
/// Special values: a NaN `y`, `v` or `h` gives a NaN. An infinite `v` slews at the finite rate
/// (`t1` is infinite), and so does an infinite `y`, which stays infinite; an infinite `y` toward
/// an infinite `v` of its own sign is NaN (`inf - inf`). `td = +inf` freezes the state in the
/// linear region (`h / td` is zero). A zero step with finite operands gives `y` by value. Never
/// panics.
///
/// **A limit, when `v - y` overflows for finite operands** (both near the largest `f64`, with
/// opposite signs): `d` is then infinite, so `t1` is too and the whole step moves at the rate.
/// The result is the exact response only while the true switch time has not passed and
/// `rate * h` is finite; past it the result overshoots, and it is infinite when `rate * h`
/// overflows. Only when both products `rate * td` overflow as well does the step reach rule 3 and
/// its finite fallback. `held_input_slew_tests.rs` pins this.
///
/// Accuracy, where `v - y` is finite: within 13 units in the last place of the larger of `|y|`
/// and `|v|` of the exact response (1.08 is the worst over the oracle's table), and one step
/// agrees with the same step in two parts within 42 such units, 1.63 measured. The same two
/// test files derive and test the bounds.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "LimitSlewRate and Ramp call it when they switch to the held-input step (issue #1165)"
    )
)]
#[must_use]
pub(crate) fn slew_step(y: f64, v: f64, td: f64, h: f64, falling: f64, rising: f64) -> f64 {
    let d = v - y;
    let falling_band = falling * td;
    let rising_band = rising * td;
    if d < falling_band {
        rate_limited_step(y, v, d, td, h, falling, falling_band)
    } else if d > rising_band {
        rate_limited_step(y, v, d, td, h, rising, rising_band)
    } else {
        decay_step(y, v, h / td)
    }
}

/// The slew step from outside the linear region: at `rate` until the distance to `v` is `band`
/// (`rate * td`, the edge of the linear region on this side), then the decay toward `v`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "only the slew step calls it (issue #1165)")
)]
fn rate_limited_step(y: f64, v: f64, d: f64, td: f64, h: f64, rate: f64, band: f64) -> f64 {
    let switch_time = (d - band) / rate;
    if h <= switch_time {
        return y + rate * h;
    }
    let g = decay_fraction((h - switch_time) / td);
    if g == 1.0 { v } else { (v - band) + band * g }
}
