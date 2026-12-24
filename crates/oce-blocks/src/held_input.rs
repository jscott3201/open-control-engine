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
//! | [`decay_step`] | `der(x) = (v - x) / T` over `a = h / T` time constants | `Derivative` |
//! | [`slew_step`] | `der(y) = clamp((v - y) / Td, falling, rising)` over a step `h` | `LimitSlewRate`, `Ramp` |
//!
//! The PID classes need more than these three: their integrator has an anti-windup term that acts
//! only at a limit, and their derivative filter has rules of its own for an error or a state that is
//! not finite. Their step is in the child module [`pid_step`], which states its own contract; what
//! follows here is about the three kernels above.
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
//! **A `-0.0` state does not survive an advance.** For the same reason the first positive step
//! from a `-0.0` state toward a `-0.0` or `+0.0` target gives `+0.0`, as today's steps do. The
//! classes that switch (issue #1213) should check any fixture that holds a `-0.0` input.
//!
//! **NaN propagates and sticks** (decision D7 and the lead decision of 2026-12-18 on issue
//! #1211). A NaN state, target, step or step number gives a NaN, in every branch and at every
//! step length: the saturation shortcut below never returns the target for a NaN state.

use crate::math;

mod pid_step;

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
/// Outside the domain (`a < 0`) the fraction is negative and the result is the IEEE value of
/// the forms above: the state moves away from the target, to an infinity for a large `|a|`. It
/// has no meaning as a response and is not tested beyond never panicking.
///
/// Accuracy, for finite operands: within 9 units in the last place of the larger of `|x|` and
/// `|target|` of the exact response (the result itself can be far smaller than either, so its own
/// last place is not the measure). One step and the same step in two parts agree within 30 such
/// units. Over the oracle's table the worst distance is 2 units, and 3 in the split sweep: the
/// worst over those inputs, not bounds. `held_input_oracle_tests.rs`
/// and `held_input_split_tests.rs` derive the two bounds and test them.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Derivative calls it when it switches to the held-input step (issue #1165)"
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
/// **The result is finite whenever the exact response is representable** (lead decision of
/// 2026-12-18 on issue #1211), which for finite `y` and `v` is always: the response lies
/// between them, and the result is between them **to within three units** in the last place of
/// the larger of `|y|` and `|v|`. (It can pass `v` by that much only at the rate, with `h` within
/// rounding of `t1` and a band far below one such unit: the distance, the division behind `t1`
/// and the travel `rate * h` each round by at most one.) Two places need care, and neither
/// changes a bit of a step whose distance and result were already finite:
///
/// - **The distance in halves.** When `v - y` overflows for finite `y` and `v` (both near the
///   largest `f64`, with opposite signs), the same three rules are applied to half the distance
///   and half the bands, which are finite: `ds = v/2 - y/2` against `bs = (rate * td) / 2`,
///   formed as `(rate / 2) * td` when the product itself overflows; `t1 = ((ds - bs) / rate) * 2`;
///   at the rate `(y/2 + rate * (h/2)) * 2`; after the switch `((v/2 - bs) + bs * g) * 2`, and
///   `v` itself when `g` is exactly 1. A half band that is still infinite puts the step in rule 3.
/// - **The end of the rate phase.** Where `y + rate * h` is not finite although `y` is and
///   `h <= t1` (the travel rounds past the largest `f64`), the result is the state at the
///   switch, `v - rate * td`, which the exact response is within rounding of.
///
/// Special values: a NaN `y`, `v`, `h` or `td` gives a NaN. `td = +inf` freezes the state in
/// the linear region (`h / td` is zero). A zero step with finite operands gives `y` by value.
/// Never panics.
///
/// - **An infinite `y` in a rate region keeps its infinity**, bit for bit, for every step,
///   whether or not `rate * h` overflows (lead decision of 2026-12-18 on issue #1211): the
///   source's `der(y)` is the finite rate there, which never brings an infinite state back. An
///   infinite `y` toward an infinite `v` of its own sign is a NaN (`inf - inf`), and so is an
///   infinite `y` where the band `rate * td` is infinite too, short of saturation.
/// - **An infinite held `v` is outside the promise above**, which covers finite `y` and `v`.
///   The state slews toward it at the finite rate (`t1` is infinite), so the exact response is
///   finite for a finite `y`; the kernel returns it while `y + rate * h` is finite, and where
///   that travel rounds past the largest `f64` it returns `v - rate * td`, the infinity itself,
///   although the exact value can still be finite (`y = -1.7e308`, `v = +inf`, `td = 1`,
///   `h = 2.5`, rates of `1e308`: exact `8.0e307`, returned `+inf`).
///
/// Outside the domain (`h < 0`, `td <= 0`, a rate of the wrong sign or zero, or an infinite
/// rate) the result is the IEEE value of the forms above for those operands, with no meaning as
/// a response: it may be infinite or NaN, and it is not tested beyond never panicking.
///
/// **An infinite step is outside the domain too** (the frame driver bounds the step). What
/// comes back for `h = +inf` with finite `y`, `v` and `td`: `v` itself, the limit of the
/// response, in the linear region and wherever `t1` is finite; and `v - rate * td`, the state
/// at the switch, where `t1` itself rounds to an infinity (a rate so small that the switch is
/// past the largest `f64`). An infinite `y` in a rate region is returned as it is, and
/// `td = +inf` gives a NaN (`inf / inf`).
///
/// Accuracy, for finite `y` and `v` and **`td` of at least `1e-290` s**: within 13 units in the
/// last place of the larger of `|y|` and `|v|` of the exact response, and one step agrees with
/// the same step in two parts within 42 such units. Over the oracle's table the worst distance is
/// 3 units, on the rows beside the switch time of an overflowing distance (1.08 away from the
/// largest doubles), and 1.63 in the split sweep; those are the worst over those inputs, not
/// bounds. Below that time constant the switch time and the time
/// left after it can be subnormal, where a division loses the digits the bound rests on: the
/// result is still defined and finite, but the bound does not hold. The classes floor `td` at
/// `1e-13` (`LimitSlewRate`) and `1e-15` (`Ramp`), far inside it. `held_input_oracle_tests.rs`
/// and `held_input_split_tests.rs` derive the two bounds and test them.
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
    if d.is_infinite() && y.is_finite() && v.is_finite() {
        return slew_step_in_halves(y, v, td, h, falling, rising);
    }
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
        // An infinite state stays where it is at a finite rate, as the source's `der(y)` has
        // it, even where `rate * h` overflows against it. (`y` is not NaN in a rate region.)
        if y.is_infinite() {
            return y;
        }
        let moved = y + rate * h;
        // The travel can round past the largest `f64` just before the switch; the response
        // cannot.
        return if moved.is_finite() { moved } else { v - band };
    }
    let g = decay_fraction((h - switch_time) / td);
    if g == 1.0 { v } else { (v - band) + band * g }
}

/// [`slew_step`] for finite `y` and `v` whose difference overflows: the same rules on half the
/// distance and half the bands. Halving and doubling are exact here (every halved quantity is
/// far above the subnormals, or negligible beside one that is), so the result is rounded as
/// often as the direct form's.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "only the slew step calls it (issue #1165)")
)]
fn slew_step_in_halves(y: f64, v: f64, td: f64, h: f64, falling: f64, rising: f64) -> f64 {
    let half_distance = v * 0.5 - y * 0.5;
    let falling_half_band = half_band(falling, td);
    let rising_half_band = half_band(rising, td);
    let (rate, half_band) = if half_distance < falling_half_band {
        (falling, falling_half_band)
    } else if half_distance > rising_half_band {
        (rising, rising_half_band)
    } else {
        return decay_step(y, v, h / td);
    };
    let switch_time = ((half_distance - half_band) / rate) * 2.0;
    if h <= switch_time {
        let moved = (y * 0.5 + rate * (h * 0.5)) * 2.0;
        return if moved.is_finite() {
            moved
        } else {
            (v * 0.5 - half_band) * 2.0
        };
    }
    let g = decay_fraction((h - switch_time) / td);
    if g == 1.0 {
        v
    } else {
        ((v * 0.5 - half_band) + half_band * g) * 2.0
    }
}

/// Half of `rate * td`: the product halved, or `(rate / 2) * td` where the product overflows
/// (which can still be infinite: then no finite distance is outside the band).
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "only the slew step calls it (issue #1165)")
)]
fn half_band(rate: f64, td: f64) -> f64 {
    let band = rate * td;
    if band.is_finite() {
        band * 0.5
    } else {
        (rate * 0.5) * td
    }
}
