//! A PI controller with a limited output, solved over an interval in which its error does not
//! change.
//!
//! These are the solutions of the equations in Buildings `Reals/PID.mo` and
//! `Reals/PIDWithReset.mo` (pin `a131864`) without a derivative part, under the project's
//! convention for an input between frames (`docs/design/block-wise-hold.md`, section 1; issue
//! #1214). With the error `e` held and `w = P + x_I`:
//!
//! - between the limits the integral moves at `k e / Ti`;
//! - at a limit `L` the excess `w - L` relaxes to `k Ni e` with the time constant `Ti Ni`.
//!
//! The error keeps its sign over the interval, so the output leaves at most one limit and reaches
//! at most one.
//!
//! The module imports and calls no `oce-*` code. The goldens are compared bit for bit, and another
//! form of the solution differs in the last places, so this is the listing of
//! `docs/design/pid-held-input-step.md` section 3 written out for the case without a derivative
//! term: its products in their order, its two forms on either side of one time constant, and its
//! search for the first double at which the output has left or passed a limit. The exponential and
//! the logarithm are the pinned `libm`'s. The tests below hold the module against something else:
//! the instants from their closed forms, the equation integrated in small steps, and answers
//! worked out in exact arithmetic.
//!
//! Two different limits, finite operands and products inside the double range only: no golden drives
//! anything else, and the listing's rules for equal limits, an overflow, a NaN and a very large
//! term are left out rather than copied.

use core::f64::consts::LN_2;

use crate::sequences::clamp;

/// `CDL.Reals.PID` or `PIDWithReset` with `controllerType = PI`, driven one frame at a time.
///
/// At a frame the integral first takes the response to the error of the frame before, then a reset
/// may replace it, and the output adds the frame's own proportional term.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldPi {
    k: f64,
    ti: f64,
    ni: f64,
    y_min: f64,
    y_max: f64,
    /// `x_I` at the last frame.
    integral: f64,
    /// The time of the last frame and its error, which acts until the next one.
    held: Option<(f64, f64)>,
    /// The trigger of the last frame.
    triggered: bool,
}

impl HeldPi {
    /// The controller before its first frame.
    pub(crate) fn new(k: f64, ti: f64, ni: f64, y_min: f64, y_max: f64, xi_start: f64) -> Self {
        Self {
            k,
            ti,
            ni,
            y_min,
            y_max,
            integral: xi_start,
            held: None,
            triggered: false,
        }
    }

    /// The output at `t` with the control error `error`.
    pub(crate) fn output(&mut self, t: f64, error: f64) -> f64 {
        self.advance(t);
        self.emit(t, error)
    }

    /// The output at `t` with the control error `error` and the `trigger` of `PIDWithReset`.
    ///
    /// `when trigger then reinit(I.y, y_reset - P)`: where the trigger is true and was not at the
    /// frame before, the integral starts again from `y_reset - P` of this frame, and what it did
    /// since the frame before is gone. Nothing resets at the first frame, the initialisation.
    pub(crate) fn output_with_reset(
        &mut self,
        t: f64,
        error: f64,
        trigger: bool,
        y_reset: f64,
    ) -> f64 {
        let rises = self.held.is_some() && trigger && !self.triggered;
        self.advance(t);
        if rises {
            self.integral = y_reset - self.k * error;
        }
        self.triggered = trigger;
        self.emit(t, error)
    }

    fn advance(&mut self, t: f64) {
        if let Some((previous, error)) = self.held
            && t > previous
        {
            self.integral = self.integral_after(error, self.integral, t - previous);
        }
    }

    fn emit(&mut self, t: f64, error: f64) -> f64 {
        self.held = Some((t, error));
        clamp(self.k * error + self.integral, self.y_min, self.y_max)
    }

    /// The integral after `h` seconds with `error` held, from `x`.
    fn integral_after(&self, error: f64, x: f64, h: f64) -> f64 {
        let proportional = self.k * error;
        let output = proportional + x;
        let side = if output > self.y_max {
            1.0
        } else if output < self.y_min {
            -1.0
        } else {
            0.0
        };
        let direction = if error == 0.0 { 0.0 } else { error.signum() };
        let excess = output - self.limit(side);
        if side != 0.0 && direction != -side {
            return x + self.gain_at_limit(error, excess, h);
        }

        // From here on the output is between the limits, or comes back from one.
        let (mut x, mut from, mut rest) = (x, output, h);
        if side != 0.0 {
            let has_left = |s: f64| side * excess + self.pull(error, side, s) <= 0.0;
            if !has_left(h) {
                return x + self.gain_at_limit(error, excess, h);
            }
            let leave = first_true(has_left, h);
            x += self.gain_at_limit(error, excess, leave);
            from = self.limit(side);
            rest = h - leave;
        }
        if rest == 0.0 || direction == 0.0 {
            return x;
        }
        let has_passed = |s: f64| {
            let output = from + self.ramp(error, s);
            if direction > 0.0 {
                output > self.y_max
            } else {
                output < self.y_min
            }
        };
        if !has_passed(rest) {
            return x + self.ramp(error, rest);
        }
        let enter = first_true(has_passed, rest);
        x += self.ramp(error, enter);
        if rest == enter {
            return x;
        }
        x + self.gain_at_limit(error, 0.0, rest - enter)
    }

    fn limit(&self, side: f64) -> f64 {
        if side > 0.0 { self.y_max } else { self.y_min }
    }

    /// What the integral gains in `s` seconds between the limits.
    fn ramp(&self, error: f64, s: f64) -> f64 {
        self.k * error * s / self.ti
    }

    /// What the integral gains in `s` seconds at a limit, from `excess` beyond it.
    ///
    /// Below one time constant the settled excess `k Ni e` is written as the ramp over its own
    /// time constant, so a very long time constant leaves the plain ramp.
    fn gain_at_limit(&self, error: f64, excess: f64, s: f64) -> f64 {
        let a = s / self.ti / self.ni;
        let done = -libm::expm1(-a);
        let settled = if error == 0.0 {
            0.0
        } else if a >= 1.0 {
            self.k * self.ni * error * done
        } else if a == 0.0 {
            self.ramp(error, s)
        } else {
            self.ramp(error, s) * (done / a)
        };
        settled - excess * done
    }

    /// How far the held error has pulled the output back from the limit on `side` after `s`
    /// seconds, times `exp(a)`: negative for an error that points inward. The output has left once
    /// the excess at the start is no larger.
    fn pull(&self, error: f64, side: f64, s: f64) -> f64 {
        let a = s / self.ti / self.ni;
        let done = -libm::expm1(-a);
        let size = error.abs();
        let ln_settled = if a >= 1.0 {
            ln_of_product(self.k * self.ni * size) + libm::log(done)
        } else if a == 0.0 {
            ln_of_product(self.k * size * s / self.ti)
        } else {
            ln_of_product(self.k * size * s / self.ti) + libm::log(done / a)
        };
        side * error.signum() * libm::exp(a + ln_settled)
    }
}

/// `ln(x)` from the two parts of `x`, as the listing forms it to reach products beyond the double
/// range. `x` is finite and positive.
fn ln_of_product(x: f64) -> f64 {
    let (m, exponent) = libm::frexp(x);
    f64::from(exponent) * LN_2 + libm::log(m)
}

/// The smallest positive double at which `holds` is true, given that it is true at `end`: halving
/// between the bit patterns, whose order is the order of the values.
fn first_true(holds: impl Fn(f64) -> bool, end: f64) -> f64 {
    let (mut below, mut at) = (0_u64, end.to_bits());
    while at - below > 1 {
        let middle = below + (at - below) / 2;
        if holds(f64::from_bits(middle)) {
            at = middle;
        } else {
            below = middle;
        }
    }
    f64::from_bits(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default tuning of `CDL.Reals.PID`: `k = 1`, `Ti = 0.5 s`, `Ni = 0.9`, limits 0 and 1.
    fn default_pi(xi_start: f64) -> HeldPi {
        HeldPi::new(1.0, 0.5, 0.9, 0.0, 1.0, xi_start)
    }

    fn close(actual: f64, expected: f64, scale: f64) {
        assert!(
            (actual - expected).abs() <= 8.0 * f64::EPSILON * scale,
            "{actual:?} against {expected:?}"
        );
    }

    /// The instants from their closed forms, which the module never uses: the excess
    /// `c + (excess - c) exp(-t / T)` is zero at `T ln(1 - excess / c)`, and the ramp then crosses
    /// the band in `(yMax - yMin) Ti / (k e)`.
    #[test]
    fn the_integral_is_the_closed_form_through_a_leave_and_an_entry() {
        let (time_constant, error) = (0.45, -2.0);
        let settled = 0.9 * error;
        // P = -2 and x = 5: 2 beyond the upper limit.
        let leave = time_constant * f64::ln_1p(-2.0 / settled);
        let enter = leave + 1.0 * 0.5 / 2.0;
        let mut between_limits = 0;
        for h in [
            1e-3, 0.1, 0.3, leave, 0.4, 0.5, 0.57, enter, 0.6, 1.0, 5.0, 60.0,
        ] {
            let excess =
                |from: f64, s: f64| settled + (from - settled) * f64::exp(-s / time_constant);
            let output = if h <= leave {
                1.0 + excess(2.0, h)
            } else if h <= enter {
                between_limits += 1;
                1.0 + error / 0.5 * (h - leave)
            } else {
                excess(0.0, h - enter)
            };
            close(
                default_pi(0.0).integral_after(error, 5.0, h),
                output + 2.0,
                5.0,
            );
        }
        assert!(between_limits > 1, "some step must end between the limits");
    }

    /// The equation in 400,000 steps of the midpoint rule, which knows no instant.
    #[test]
    fn the_integral_is_the_equation_integrated_in_small_steps() {
        let pi = HeldPi::new(0.37, 0.3, 0.9, -0.36, 0.42, 0.0);
        let slope = |error: f64, x: f64| {
            let output = pi.k * error + x;
            let excess = output - output.clamp(pi.y_min, pi.y_max);
            (pi.k * error - excess / pi.ni) / pi.ti
        };
        for (error, x0, h) in [
            (0.14, 0.19, 0.1),
            (0.61, 0.27, 0.1),
            (-1.3, 1.4, 1.5),
            (1.2, -1.9, 2.5),
            (0.2, -1.5, 0.2),
            (0.0, 0.9, 0.7),
            (0.0, 0.1, 0.7),
        ] {
            let steps = 400_000;
            let dt = h / f64::from(steps);
            let integrated = (0..steps).fold(x0, |x, _| {
                let middle = x + slope(error, x) * dt / 2.0;
                x + slope(error, middle) * dt
            });
            let solved = pi.integral_after(error, x0, h);
            assert!((solved - integrated).abs() < 1e-9, "{solved} {integrated}");
        }
    }

    /// Answers from exact arithmetic (`tools/pid-held-input-step/oracle.py`), rounded once.
    #[test]
    fn the_integral_is_the_exact_answer() {
        for ((k, ti, ni, y_min, y_max), error, x, h, exact) in [
            ((1.0, 0.5, 0.9, 0.0, 1.0), -2.0, 5.0, 1.0, 0.917727290782735),
            ((1.0, 0.5, 0.9, 0.0, 1.0), -2.0, 5.0, 0.5, 2.344985923294398),
            (
                (0.37, 0.3, 0.9, -0.36, 0.42),
                0.61,
                0.27,
                0.1,
                0.30944231831270197,
            ),
            ((0.37, 0.3, 0.9, -0.36, 0.42), -1.3, 1.4, 60.0, -0.3119),
            (
                (0.1, 900.0, 0.9, 0.0, 1.0),
                6.0,
                1.75,
                60.0,
                1.692168353773476,
            ),
            (
                (0.1, 900.0, 0.9, 0.0, 1.0),
                -1.5,
                1.75,
                600.0,
                1.3654190620716928,
            ),
            (
                (0.05, 600.0, 0.9, -1.0, 1.0),
                20.0,
                -1.2,
                1.0,
                -1.1983333333333333,
            ),
            (
                (0.25, 20.0, 0.9, 0.0, 1.0),
                0.0,
                1.5,
                7.0,
                1.3389047890027252,
            ),
        ] {
            let pi = HeldPi::new(k, ti, ni, y_min, y_max, 0.0);
            let scale = f64::abs(x).max(exact).max(f64::abs(k * error)).max(y_max);
            close(pi.integral_after(error, x, h), exact, scale);
        }
    }

    /// A reset replaces what the interval gave, and only where the trigger rises after the first
    /// frame.
    #[test]
    fn a_rising_trigger_starts_the_integral_again() {
        let mut pi = default_pi(0.25);
        assert_eq!(pi.output_with_reset(0.0, 0.25, true, 0.5), 0.5);
        assert_eq!(pi.output_with_reset(0.5, 0.0, true, 0.5), 0.5);
        assert_eq!(pi.output_with_reset(1.0, 0.125, false, 0.5), 0.625);
        assert_eq!(pi.output_with_reset(1.5, 0.125, true, 0.0), 0.0);
        assert_eq!(pi.output_with_reset(2.0, 0.0, true, 0.0), 0.0);
        assert_eq!(pi.output_with_reset(2.5, 0.0, true, 0.0), 0.0);
    }
}
