//! A first-order lag, plain and with its rate limited, solved over an interval in which its input
//! does not change.
//!
//! These are the solutions of the differential equations in Buildings `Reals/Derivative.mo`,
//! `Reals/LimitSlewRate.mo` and `Reals/Ramp.mo` (pin `a131864`) under the project's convention for
//! an input between frames (`docs/design/block-wise-hold.md`, sections 1 and 2; issue #1213). The
//! module imports and calls no `oce-*` code. The goldens are compared bit for bit, so each solution
//! is written with the operations of the design note's section 2 in their order, and its
//! exponential is the pinned `libm`'s `expm1`. The tests below therefore hold the module against
//! something else: the solution written another way, and answers worked out in exact arithmetic.
//!
//! Finite operands with a finite difference only: no golden drives anything else, and the note's
//! rules for an overflow and for a NaN are left out rather than copied.

/// The provenance note of every golden that this module's exponential reaches.
pub(crate) const MATH_LIBRARY: &str =
    "libm 0.2.16, default-features=false, pure Rust deterministic math";

/// `x(h)` of `der(x) = (u - x) / T`, `a = h / T`: from `x`, the part `1 - exp(-a)` of the way to
/// `u`, and `u` itself where that part rounds to all of it.
pub(crate) fn lag(x: f64, u: f64, a: f64) -> f64 {
    let done = -libm::expm1(-a);
    if done == 1.0 { u } else { x + (u - x) * done }
}

/// `y(h)` of `der(y) = min(max((u - y) / td, falling), rising)`.
///
/// Farther than `td` times the limiting rate from `u`, `y` moves at that rate; it reaches that
/// distance once, at `linear_from`, and is the plain lag from there to the end of the interval.
pub(crate) fn rate_limited_lag(y: f64, u: f64, td: f64, h: f64, falling: f64, rising: f64) -> f64 {
    let distance = u - y;
    let rate = if distance < falling * td {
        falling
    } else if distance > rising * td {
        rising
    } else {
        return lag(y, u, h / td);
    };
    let edge = rate * td;
    let linear_from = (distance - edge) / rate;
    if h <= linear_from {
        return y + rate * h;
    }
    let done = -libm::expm1(-((h - linear_from) / td));
    if done == 1.0 {
        u
    } else {
        (u - edge) + edge * done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        close_beside(actual, expected, expected.abs());
    }

    fn close_beside(actual: f64, expected: f64, scale: f64) {
        assert!(
            (actual - expected).abs() <= 4.0 * f64::EPSILON * scale,
            "{actual:e} against {expected:e}"
        );
    }

    /// `u + (x - u) exp(-a)`, the textbook form, with the host's `exp` instead of the pinned one.
    /// That form cancels to a small result, so the error is measured beside `x` and `u`.
    #[test]
    fn the_lag_is_the_textbook_exponential() {
        for (x, u) in [(0.0, 1.0), (72.0, 21.3), (-3.5, 2.25), (0.2, -0.4)] {
            for a in [1e-3, 0.1, 0.2, 0.5, 1.0, 3.0, 30.0, 40.0] {
                let textbook = u + (x - u) * f64::exp(-a);
                close_beside(lag(x, u, a), textbook, x.abs().max(u.abs()));
            }
        }
        // 1e-12 time constants: `a - a^2/2`, where the textbook form keeps four digits.
        close(lag(0.0, 1.0, 1e-12), 9.999_999_999_995e-13);
        assert_eq!(lag(72.0, 21.3, 40.0).to_bits(), 21.3_f64.to_bits());
    }

    /// The limited lag in 200,000 steps of the midpoint rule, which knows no switch.
    #[test]
    fn the_rate_limited_lag_is_the_equation_integrated_in_small_steps() {
        let (td, falling, rising) = (0.2, -0.5, 1.0);
        let slope = |u: f64, y: f64| ((u - y) / td).max(falling).min(rising);
        for (y0, u, h) in [
            (0.0, 10.0, 1.0),
            (2.0, 3.0, 1.0),
            (5.0, 4.0, 2.5),
            (0.0, 0.1, 0.3),
            (0.0, -0.05, 0.3),
        ] {
            let steps = 200_000;
            let dt = h / f64::from(steps);
            let y = (0..steps).fold(y0, |y, _| {
                let middle = y + slope(u, y) * dt / 2.0;
                y + slope(u, middle) * dt
            });
            let solved = rate_limited_lag(y0, u, td, h, falling, rising);
            assert!((solved - y).abs() < 1e-9, "{solved} against {y}");
        }
    }

    /// 1 K away with a band of 0.2: 0.8 s at 1 K/s, then one time constant: `3 - 0.2 / e`.
    #[test]
    fn the_switch_is_inside_the_interval() {
        close(
            rate_limited_lag(2.0, 3.0, 0.2, 1.0, -0.5, 1.0),
            2.926_424_111_765_711_5,
        );
        close(
            rate_limited_lag(-2.0, -3.0, 0.2, 1.0, -1.0, 0.5),
            -2.926_424_111_765_711_5,
        );
    }
}
