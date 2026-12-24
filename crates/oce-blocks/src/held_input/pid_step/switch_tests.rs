//! Switches inside a step, starts on a limit, and equal and crossed limits, from values worked by
//! hand.
//!
//! The PI here has `k = 1`, `Ti = 0.5` and `Ni = 2`, so `Ti Ni = 1` s. With the error held at
//! `e = ±0.5`: `P = ±0.5`, the integral moves at `±1` per second between the limits, and at a limit
//! the excess relaxes towards `±1` with a time constant of one second.

use super::trace::{Trace, traced};
use super::{PidStates, PidStepParameters, pid_step};
use crate::held_input_test_support::{above, below, smallest, units_apart};

const PI: PidStepParameters = PidStepParameters {
    with_i: true,
    with_d: false,
    k: 1.0,
    ti: 0.5,
    td: 0.1,
    ni: 2.0,
    nd: 10.0,
    y_min: 0.0,
    y_max: 1.0,
};
/// `exp(-1)`.
const E_TO_THE_MINUS_1: f64 = 0.367_879_441_171_442_33;

fn step(parameters: PidStepParameters, e: f64, x_i: f64, h: f64) -> (f64, Trace) {
    let states = PidStates { x_i, x_d: 0.0 };
    let (after, trace) = traced(|| pid_step(&parameters, e, states, h));
    (after.x_i, trace)
}

#[track_caller]
fn assert_close(got: f64, want: f64) {
    assert!(units_apart(got, want) <= 4, "{got:e}, by hand {want:e}");
}

#[test]
fn a_start_on_a_limit_that_heads_outward_enters_it_at_once() {
    // `w = 0.5 + 0.5` is the limit exactly. The excess grows from 0 towards 1.
    let (x_i, trace) = step(PI, 0.5, 0.5, 1.0);
    assert_close(x_i, 1.0 + (1.0 - E_TO_THE_MINUS_1) - 0.5);
    assert_eq!((trace.switches, trace.end_regime), (1, Some(1.0)));
    // The lower limit, mirrored: `w = -0.5 + 0.5`.
    let (x_i, trace) = step(PI, -0.5, 0.5, 1.0);
    assert_close(x_i, 0.0 - (1.0 - E_TO_THE_MINUS_1) + 0.5);
    assert_eq!((trace.switches, trace.end_regime), (1, Some(-1.0)));
}

#[test]
fn a_start_on_a_limit_that_heads_inward_is_between_the_limits() {
    let (x_i, trace) = step(PI, -0.5, 1.5, 0.25);
    assert_eq!((x_i, trace.switches), (1.25, 0));
    let (x_i, trace) = step(PI, 0.5, -0.5, 0.25);
    assert_eq!((x_i, trace.switches), (-0.25, 0));
    // With no error the direction is 0, and a start on or between the limits does not move.
    for e in [0.0, -0.0] {
        for x_i in [0.0, 0.3, 1.0] {
            let (after, trace) = step(PI, e, x_i, 100.0);
            assert_eq!((after, trace.switches), (x_i, 0));
        }
        // A limited start with no error relaxes to the limit: `ε = 2 exp(-1)`.
        let (after, trace) = step(PI, e, 3.0, 1.0);
        assert_close(after, 1.0 + 2.0 * E_TO_THE_MINUS_1);
        assert_eq!((trace.switches, trace.end_regime), (0, Some(1.0)));
    }
}

#[test]
fn an_entry_inside_the_step_is_found_at_its_instant() {
    // From `w = 0.75`, rising at 1 per second, the output reaches 1 after a quarter of a second.
    let (_, before) = step(PI, 0.5, 0.25, below(0.25));
    assert_eq!(before.switches, 0);
    // At exactly the instant the output is on the limit and not beyond it.
    let (at, trace) = step(PI, 0.5, 0.25, 0.25);
    assert_eq!((at, trace.switches), (0.5, 0));
    let (after, trace) = step(PI, 0.5, 0.25, 1.25);
    assert_eq!((trace.switches, trace.end_regime), (1, Some(1.0)));
    assert_close(after, 1.0 + (1.0 - E_TO_THE_MINUS_1) - 0.5);
    // The first step length with a switch is the instant, to rounding, and the state is continuous
    // through it.
    let first = smallest(|h| step(PI, 0.5, 0.25, h).1.switches == 1, 0.1, 1.0);
    assert!(units_apart(first, 0.25) <= 4, "{first:e}");
    assert_close(
        step(PI, 0.5, 0.25, first).0,
        step(PI, 0.5, 0.25, below(first)).0,
    );
}

#[test]
fn a_leave_inside_the_step_is_found_at_its_instant() {
    // `ε = -1 + 2 exp(-t)` from an excess of 1 reaches zero at `t = ln 2`; the output then falls at
    // 1 per second.
    let start = 2.5;
    let ln_2 = core::f64::consts::LN_2;
    let switches = |h: f64| step(PI, -0.5, start, h).1.switches;
    assert_eq!(
        (switches(below(ln_2) - 1e-15), switches(ln_2 + 1e-15)),
        (0, 1)
    );
    let first = smallest(|h| switches(h) == 1, 0.1, 1.0);
    assert!(units_apart(first, ln_2) <= 4, "{first:e}");
    assert_close(
        step(PI, -0.5, start, first).0,
        step(PI, -0.5, start, below(first)).0,
    );
    let (x_i, trace) = step(PI, -0.5, start, 1.0);
    assert_close(x_i, 1.5 - (1.0 - ln_2));
    assert_eq!((trace.switches, trace.end_regime), (1, Some(0.0)));
    // A longer step also enters the lower limit, 1 s after the leave, and relaxes for the rest.
    // The state is then a small difference of terms near 1, so its error is a rounding of theirs.
    let (x_i, trace) = step(PI, -0.5, start, ln_2 + 2.0);
    let want = 0.5 - (1.0 - E_TO_THE_MINUS_1);
    assert!(
        (x_i - want).abs() <= 2.0 * f64::EPSILON,
        "{x_i:e}, by hand {want:e}"
    );
    assert_eq!((trace.switches, trace.end_regime), (2, Some(-1.0)));
}

#[test]
fn equal_limits_are_one_limited_piece() {
    // At equal limits there is no regime: `ε = 1 + (0.2 - 1) exp(-1)` from an excess of 0.2.
    let mut p = PI;
    (p.y_min, p.y_max) = (0.6, 0.6);
    for (x_i, excess) in [(0.3, 0.2), (0.1, 0.0), (-0.4, -0.5)] {
        let (after, trace) = step(p, 0.5, x_i, 1.0);
        let want = 0.6 + (1.0 + (excess - 1.0) * E_TO_THE_MINUS_1) - 0.5;
        assert!((after - want).abs() <= 1e-15, "{after:e}, by hand {want:e}");
        assert_eq!((trace.switches, trace.end_regime), (0, None));
    }
    // Zeros of either sign are equal limits.
    (p.y_min, p.y_max) = (-0.0, 0.0);
    assert_eq!(step(p, 0.5, 0.0, 1.0).1.end_regime, None);
    // Limits one double apart are not equal, and the state is the same to rounding.
    (p.y_min, p.y_max) = (0.6, above(0.6));
    let (after, trace) = step(p, 0.5, 0.3, 1.0);
    let want = 0.6 + (1.0 - 0.8 * E_TO_THE_MINUS_1) - 0.5;
    assert!((after - want).abs() <= 1e-15, "{after:e}, by hand {want:e}");
    assert!(trace.end_regime.is_some());
}

#[test]
fn crossed_limits_are_outside_the_domain_and_the_step_still_ends() {
    // C8: the load refuses `yMin > yMax`. The kernel does not test for it; it returns a state with
    // no meaning, without a panic and within the cost of any step.
    let mut p = PI;
    for (y_min, y_max) in [(1.0, 0.0), (above(0.6), 0.6), (f64::MAX, -f64::MAX)] {
        (p.y_min, p.y_max) = (y_min, y_max);
        for with_d in [false, true] {
            p.with_d = with_d;
            for e in [-0.5, 0.0, 0.5] {
                for x_i in [-3.0, 0.1, 0.5, 3.0] {
                    for h in [1e-3, 1.0, 1e6] {
                        let (after, trace) = step(p, e, x_i, h);
                        assert!(after.is_finite(), "{after:e}");
                        assert!(trace.switches <= 4 && trace.maths_calls <= 980);
                    }
                }
            }
        }
    }
}

#[test]
fn the_smallest_steps_move_the_states_by_their_ramps() {
    let tiny = f64::from_bits(1);
    let mut p = PI;
    p.with_d = true;
    // Between the limits, from zero states: the integral moves by `k e h / Ti = 2 h`, and the
    // filter state by `e h Nd / Td = 100 h`.
    let from_zero = PidStates { x_i: 0.0, x_d: 1.0 };
    let after = pid_step(&p, 1.0, from_zero, tiny);
    assert_eq!((after.x_i.to_bits(), after.x_d), (2, 1.0));
    let after = pid_step(&p, 1.0, PidStates { x_i: 0.0, x_d: 0.0 }, tiny);
    assert_eq!(after.x_d.to_bits(), 100);
    // From ordinary states the move is below rounding, at a limit, on one and between them.
    for x_i in [-3.0, 0.25, 0.5, 3.0] {
        for h in [tiny, f64::MIN_POSITIVE, 1e-200] {
            for e in [-0.5, 0.5] {
                let after = pid_step(&p, e, PidStates { x_i, x_d: 0.25 }, h);
                assert_eq!((after.x_i, after.x_d), (x_i, 0.25), "{x_i:e} {h:e} {e:e}");
            }
        }
    }
}
