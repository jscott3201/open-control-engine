//! The kernel against a fine-step numerical integration of the class's own equations.
//!
//! The oracle of the fixture and the listing were written by one author, and both solve the
//! equations in closed form. The reference here solves nothing: a classical fourth-order
//! Runge-Kutta integration, in plain `f64`, of the equations of `Reals.PID` as the class has them,
//!
//! ```text
//! der(x_I) = (k / Ti) (e - (y_u - y) / (k Ni)),   y = clamp(y_u, yMin, yMax)
//! der(x_D) = (e - x_D) / (Td / Nd),               y_u = k e + k Nd (e - x_D) + x_I
//! ```
//!
//! over the same step in many sub-steps. It is coarse beside the oracle, and a wrong sign, regime
//! or switch count cannot agree with it.
//!
//! **Tolerance.** The right-hand side is continuous with a kink where the output meets a limit. A
//! sub-step of length `dt` across a kink makes an error of order `(dt / T)^2` of the terms, for the
//! smaller time constant `T`; with `dt <= T / 1000` and at most four kinks that is a few `1e-6`,
//! and the smooth stretches are far below it. The assertion is `1e-5` of the terms.

use super::trace::traced;
use super::{PidStates, PidStepParameters, pid_step};
use crate::held_input_test_support::{uniform, xorshift};

fn derivatives(p: &PidStepParameters, e: f64, [x_i, x_d]: [f64; 2]) -> [f64; 2] {
    let y_d = if p.with_d {
        p.k * p.nd * (e - x_d)
    } else {
        0.0
    };
    let y_u = p.k * e + y_d + x_i;
    let y = if y_u > p.y_max {
        p.y_max
    } else if y_u < p.y_min {
        p.y_min
    } else {
        y_u
    };
    [
        p.k / p.ti * (e - (y_u - y) / (p.k * p.ni)),
        (e - x_d) / (p.td / p.nd),
    ]
}

fn integrate(p: &PidStepParameters, e: f64, mut x: [f64; 2], h: f64, n: u32) -> [f64; 2] {
    let dt = h / f64::from(n);
    let moved = |x: [f64; 2], by: f64, k: [f64; 2]| [x[0] + by * k[0], x[1] + by * k[1]];
    for _ in 0..n {
        let k1 = derivatives(p, e, x);
        let k2 = derivatives(p, e, moved(x, 0.5 * dt, k1));
        let k3 = derivatives(p, e, moved(x, 0.5 * dt, k2));
        let k4 = derivatives(p, e, moved(x, dt, k3));
        for i in 0..2 {
            x[i] += dt / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    x
}

#[test]
fn the_step_agrees_with_a_fine_step_integration_through_its_switches() {
    let mut state = 0x1229_0002;
    let mut switched = [0u32; 5];
    let mut worst = 0.0f64;
    for _ in 0..400 {
        let mut draw = |lo, hi| uniform(&mut state, lo, hi);
        let excess_time = draw(0.2, 4.0);
        let filter_time = draw(0.2, 4.0);
        let (ni, nd) = (draw(0.3, 3.0), draw(1.0, 12.0));
        let e = draw(-1.0, 1.0);
        let h = draw(0.0, 12.0);
        let (x_i, derivative_term) = (draw(-4.0, 4.0), draw(-4.0, 4.0));
        let k = draw(0.3, 3.0);
        let p = PidStepParameters {
            with_i: true,
            with_d: !xorshift(&mut state).is_multiple_of(4),
            k,
            ti: excess_time / ni,
            td: filter_time * nd,
            ni,
            nd,
            y_min: 0.0,
            y_max: 1.0,
        };
        let x_d = e - derivative_term / (k * nd);
        // Sub-steps of at most a thousandth of the smaller time constant.
        let n = (h / excess_time.min(filter_time) * 1_000.0) as u32 + 1_000;
        let reference = integrate(&p, e, [x_i, x_d], h, n);
        let (got, trace) = traced(|| pid_step(&p, e, PidStates { x_i, x_d }, h));
        let scale = [x_i, reference[0], k * e, derivative_term, k * ni * e, 1.0]
            .iter()
            .fold(0.0f64, |scale, x| scale.max(x.abs()));
        let error = (got.x_i - reference[0]).abs() / scale;
        assert!(
            error <= 1e-5,
            "x_I {:e}, integrated {:e}, {h:e} s of {p:?} from {x_i:e}, {x_d:e} at {e:e}",
            got.x_i,
            reference[0]
        );
        if p.with_d {
            assert!((got.x_d - reference[1]).abs() <= 1e-9 * (1.0 + x_d.abs()));
        }
        switched[usize::try_from(trace.switches).unwrap()] += 1;
        worst = worst.max(error);
    }
    assert!(worst > 0.0, "the integration is not the closed form");
    // The sweep reaches steps with no switch, one, two and three.
    assert!(
        switched[0] >= 50 && switched[1] >= 50 && switched[2] >= 20 && switched[3] >= 1,
        "{switched:?}"
    );
}
