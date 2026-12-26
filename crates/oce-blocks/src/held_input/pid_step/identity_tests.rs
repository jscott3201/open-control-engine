//! The two identities of the step (section 11, item 5 of the note): a zero step returns the states
//! it was given, and one step agrees with the same step taken in two parts.

use super::fixture::{Exact, FILTER_TOLERANCE, INTEGRATOR_TOLERANCE, named, rows};
use super::integer_products::Magnitude;
use super::{PidStates, pid_step};

#[test]
fn a_zero_step_returns_both_states_bit_for_bit() {
    let states = [
        0.0,
        -0.0,
        1.25,
        f64::from_bits(1),
        -f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::from_bits(0x7ff8_0000_0000_0123),
        f64::from_bits(0xfff8_0000_0000_0321),
    ];
    let errors = [0.5, -0.0, f64::INFINITY, f64::NAN];
    let mut parameters = named("M1 quasi-steady leave, h = 2500").parameters;
    for (with_i, with_d) in [(false, false), (true, false), (false, true), (true, true)] {
        (parameters.with_i, parameters.with_d) = (with_i, with_d);
        for x_i in states {
            for x_d in states {
                for e in errors {
                    for h in [0.0, -0.0] {
                        let after = pid_step(&parameters, e, PidStates { x_i, x_d }, h);
                        assert_eq!(after.x_i.to_bits(), x_i.to_bits());
                        assert_eq!(after.x_d.to_bits(), x_d.to_bits());
                    }
                }
            }
        }
    }
    for row in rows() {
        let after = pid_step(&row.parameters, row.e, row.states, 0.0);
        assert_eq!(after.x_i.to_bits(), row.states.x_i.to_bits());
        assert_eq!(after.x_d.to_bits(), row.states.x_d.to_bits());
    }
}

/// Section 6 of the note: the two agree to the bound of a step, plus eight times what rounding the
/// stored filter state in its last place moves the derivative term by, which no algorithm removes.
#[test]
fn one_step_agrees_with_the_same_step_in_two_parts() {
    let ulp = f64::EPSILON;
    let fractions = [
        1e-16,
        1e-12,
        1e-6,
        0.01,
        0.37,
        0.5,
        0.92,
        1.0 - 1e-6,
        1.0 - 1e-12,
        1.0 - ulp,
    ];
    let (mut compared, mut inside, mut worst) = (0, 0, 0.0f64);
    for row in rows() {
        if !matches!(row.exact, Exact::Ordinary(_)) {
            continue;
        }
        let whole = row.run();
        for fraction in fractions {
            let first = row.h * fraction;
            let second = row.h - first;
            if first == 0.0 || second == 0.0 {
                continue;
            }
            let middle = pid_step(&row.parameters, row.e, row.states, first);
            // The state on the way can be beyond the double range although both ends are inside.
            if !middle.x_i.is_finite() {
                continue;
            }
            let end = pid_step(&row.parameters, row.e, middle, second);
            assert!(end.x_i.is_finite(), "{fraction:e} of {row:?}");
            let scale = row.integrator_scale(whole.x_i);
            let conditioning = if row.parameters.with_d {
                [row.e, row.states.x_d, middle.x_d]
                    .map(Magnitude::of)
                    .into_iter()
                    .max()
                    .unwrap()
                    .times(Magnitude::product(
                        &[row.parameters.k, row.parameters.nd, ulp],
                        &[],
                    ))
            } else {
                Magnitude::ZERO
            };
            let stored = if scale.is_zero() {
                0.0
            } else {
                conditioning.over(scale).to_double()
            };
            let error = row.integrator_error(end.x_i, whole.x_i);
            assert!(
                error <= INTEGRATOR_TOLERANCE + 8.0 * stored,
                "x_I in two parts at {fraction:e}: error {error:e} of {row:?}"
            );
            if row.parameters.with_d {
                let error = row.filter_error(end.x_d, whole.x_d);
                assert!(
                    error <= FILTER_TOLERANCE,
                    "x_D in two parts at {fraction:e}: error {error:e} of {row:?}"
                );
            }
            compared += 1;
            inside += u32::from(error <= INTEGRATOR_TOLERANCE);
            worst = worst.max(error);
        }
    }
    // As in the note's run, no comparison needs the term for the stored filter state.
    assert_eq!(compared, inside);
    assert!(compared > 21_000, "{compared}");
    assert!(worst > 0.0 && worst <= 1e-13, "worst {worst:e}");
}
