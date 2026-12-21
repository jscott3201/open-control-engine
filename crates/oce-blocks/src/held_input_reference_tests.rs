//! The held-input kernels against a fine-step numerical integration of the vendored equations.
//!
//! The reference here is not a closed form at all: a classical fourth-order Runge-Kutta
//! integration of `der(x) = (v - x) / T` and of
//! `der(y) = clamp((v - y) / Td, falling, rising)`, in plain `f64`, over the same step in many
//! sub-steps. It is a coarse instrument beside the oracle (`held_input_oracle_tests.rs`), and
//! it is here because it shares nothing with either the kernels or the oracle's algebra: a
//! wrong switch time or a wrong sign in the closed form cannot agree with it.
//!
//! **Tolerances.** For the decay, RK4's global error over `a` time constants in `n` sub-steps
//! is about `a (a / n)^4 / 120` of the distance, below `1e-13` for `a <= 8` and `n = 4000`,
//! and 4000 rounded sub-steps add at most `4000 * 4 * 2^-53`, about `2e-12`: the assertion is
//! `1e-11` of the larger operand. For the slew step the right-hand side has a kink at the
//! switch, where one sub-step of length `dt` makes an error of order `(dt / Td)^2` of the band
//! `rate * Td`; with `dt` at most `Td / 2000` that is `2.5e-7` of the band, and the assertion
//! is `1e-6` of the band plus `1e-11` of the larger operand.

use crate::held_input::{decay_step, slew_step};
use crate::held_input_test_support::{larger, uniform, xorshift};

/// The source's right-hand side: `clamp((v - y) / td, falling, rising)`, as its `if` chain.
fn slew_rate(y: f64, v: f64, td: f64, falling: f64, rising: f64) -> f64 {
    let thr = (v - y) / td;
    if thr < falling {
        falling
    } else if thr > rising {
        rising
    } else {
        thr
    }
}

/// Classical RK4 over `h` in `n` sub-steps of an autonomous equation `der(y) = f(y)`.
fn integrate(f: impl Fn(f64) -> f64, mut y: f64, h: f64, n: u32) -> f64 {
    let dt = h / f64::from(n);
    for _ in 0..n {
        let k1 = f(y);
        let k2 = f(y + 0.5 * dt * k1);
        let k3 = f(y + 0.5 * dt * k2);
        let k4 = f(y + dt * k3);
        y += dt / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
    }
    y
}

#[test]
fn the_decay_step_agrees_with_a_fine_step_integration() {
    let mut state = 0x1211_0201;
    let mut worst = 0.0f64;
    for _ in 0..300 {
        let (x, v) = (
            uniform(&mut state, -100.0, 100.0),
            uniform(&mut state, -100.0, 100.0),
        );
        let t = uniform(&mut state, 0.1, 100.0);
        let h = t * uniform(&mut state, 0.0, 8.0);
        let reference = integrate(|x| (v - x) / t, x, h, 4_000);
        let got = decay_step(x, v, h / t);
        let error = (got - reference).abs() / larger(x, v);
        assert!(
            error <= 1e-11,
            "decay_step({x:e}, {v:e}, {h:e} / {t:e}) = {got:e}, integrated {reference:e}"
        );
        worst = worst.max(error);
    }
    assert!(worst > 0.0, "the integration is not the closed form");
}

#[test]
fn the_slew_step_agrees_with_a_fine_step_integration_through_its_switch() {
    let mut state = 0x1211_0202;
    let (mut switched, mut limited, mut linear) = (0, 0, 0);
    for _ in 0..400 {
        let (rising, falling) = (
            uniform(&mut state, 0.05, 5.0),
            -uniform(&mut state, 0.05, 5.0),
        );
        let td = uniform(&mut state, 0.5, 50.0);
        let v = uniform(&mut state, -100.0, 100.0);
        // From inside the linear region to twelve bands outside it, on either side.
        let rate = if xorshift(&mut state) & 1 == 0 {
            rising
        } else {
            falling
        };
        let band = rate * td;
        let y = v - band * uniform(&mut state, 0.0, 12.0);
        let switch_time = ((v - y) - band) / rate;
        let h = uniform(&mut state, 0.0, 1.0) * (switch_time.max(0.0) * 2.0 + 6.0 * td);
        // Sub-steps of at most Td / 2000.
        let n = (h / td * 2_000.0) as u32 + 2_000;
        let reference = integrate(|y| slew_rate(y, v, td, falling, rising), y, h, n);
        let got = slew_step(y, v, td, h, falling, rising);
        let tolerance = 1e-6 * band.abs() + 1e-11 * larger(y, v);
        assert!(
            (got - reference).abs() <= tolerance,
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) = {got:e}, \
             integrated {reference:e}"
        );
        if switch_time <= 0.0 {
            linear += 1;
        } else if h <= switch_time {
            limited += 1;
        } else {
            switched += 1;
        }
    }
    // The sweep reaches every regime: wholly linear, wholly at the rate, and through the switch.
    assert!(
        linear >= 20 && limited >= 50 && switched >= 50,
        "{linear} {limited} {switched}"
    );
}
