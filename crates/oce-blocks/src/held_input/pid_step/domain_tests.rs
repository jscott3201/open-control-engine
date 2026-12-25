//! The rules of section 5 of the note (section 11, item 6), each by a test that names it.

use oce_model::determinism::CANONICAL_NAN_BITS;

use super::fixture::{Exact, named};
use super::integer_products::Magnitude;
use super::trace::{Trace, traced};
use super::{BIG, PidStates, PidStepParameters, pid_step};
use crate::held_input_test_support::{above, below, smallest, units_apart};

/// The class defaults, as a PID.
const DEFAULTS: PidStepParameters = PidStepParameters {
    with_i: true,
    with_d: true,
    k: 1.0,
    ti: 0.5,
    td: 0.1,
    ni: 0.9,
    nd: 10.0,
    y_min: 0.0,
    y_max: 1.0,
};
const NON_FINITE: [f64; 4] = [f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

fn class(with_i: bool, with_d: bool) -> PidStepParameters {
    PidStepParameters {
        with_i,
        with_d,
        ..DEFAULTS
    }
}

fn step(parameters: &PidStepParameters, e: f64, x_i: f64, x_d: f64, h: f64) -> PidStates {
    pid_step(parameters, e, PidStates { x_i, x_d }, h)
}

#[test]
fn a_step_length_that_is_nan_negative_or_infinite_gives_nan_states() {
    let bad = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.0,
        -f64::from_bits(1),
    ];
    for h in bad {
        for (with_i, with_d) in [(false, false), (true, false), (false, true), (true, true)] {
            let after = step(&class(with_i, with_d), 0.5, 0.25, 0.125, h);
            let want = |has: bool, given: f64| {
                if has {
                    CANONICAL_NAN_BITS
                } else {
                    given.to_bits()
                }
            };
            assert_eq!(after.x_i.to_bits(), want(with_i, 0.25), "{h:e}");
            assert_eq!(after.x_d.to_bits(), want(with_d, 0.125), "{h:e}");
        }
    }
    // The largest step the driver can produce is inside the domain.
    let after = step(&DEFAULTS, 0.5, 0.25, 0.125, f64::MAX / 2.0);
    assert!(after.x_i.is_finite() && after.x_d == 0.5);
}

#[test]
fn a_non_finite_error_or_filter_state_carries_into_the_filter_state() {
    // F1: `e + x_D`.
    let ordinary = [0.0, 1.5, -f64::MAX];
    let mut pairs: Vec<(f64, f64)> = Vec::new();
    for bad in NON_FINITE {
        for good in ordinary {
            pairs.extend([(bad, good), (good, bad)]);
        }
        pairs.extend(NON_FINITE.map(|other| (bad, other)));
    }
    for (e, x_d) in pairs {
        for h in [1e-300, 1.0, 1e300] {
            for with_i in [false, true] {
                let after = step(&class(with_i, true), e, 0.25, x_d, h).x_d;
                if e.is_nan() || x_d.is_nan() || e == -x_d {
                    assert!(after.is_nan(), "{e:e} {x_d:e}: {after:e}");
                } else {
                    let infinity = if e.is_infinite() { e } else { x_d };
                    assert_eq!(after, infinity, "{e:e} {x_d:e}");
                }
            }
        }
    }
}

#[test]
fn a_non_finite_error_or_state_gives_a_nan_integrator_state() {
    // I1, with the canonical NaN whatever NaN came in.
    for bad in NON_FINITE {
        for h in [1e-300, 1.0, 1e300] {
            for x_i in [0.25, 3.0] {
                for (e, x_i, x_d) in [(bad, x_i, 0.5), (0.5, bad, 0.5), (0.5, x_i, bad)] {
                    let after = step(&DEFAULTS, e, x_i, x_d, h);
                    assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
                }
                // A PI has no filter state: a non-finite word there is not read.
                let pi = class(true, false);
                assert!(step(&pi, 0.5, x_i, bad, h).x_i.is_finite());
            }
            // A bad integrator state leaves the filter state alone.
            let after = step(&DEFAULTS, 0.5, bad, 0.125, h).x_d;
            assert_eq!(after, step(&DEFAULTS, 0.5, 0.0, 0.125, h).x_d);
        }
    }
}

#[test]
fn a_non_finite_operand_is_refused_before_any_arithmetic() {
    // I1 comes first in the listing. Without it most of these would still end as a NaN, by way of
    // sums of infinities whose NaN is the target's and not the canonical one.
    let pi = class(true, false);
    for bad in NON_FINITE {
        for (e, x_i) in [(bad, 0.5), (0.5, bad)] {
            let (after, trace) = traced(|| step(&pi, e, x_i, 0.0, 1.0));
            assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
            assert_eq!((trace.maths_calls, trace.products), (0, 0));
        }
        // H2 would show a NaN as an infinity in a product whose other factors are beyond the
        // range, as `2 k Nd` is here. With F1 and I1 in front, no product of the step meets one.
        let mut pid = DEFAULTS;
        pid.nd = 1e308;
        for (e, x_d) in [(bad, 0.5), (0.5, bad)] {
            let (after, trace) = traced(|| step(&pid, e, 0.25, x_d, 1.0));
            assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
            assert!(!after.x_d.is_finite());
            assert_eq!((trace.maths_calls, trace.products), (0, 0));
        }
    }
}

#[test]
fn a_decision_that_meets_a_nan_gives_a_nan_state_and_not_a_number() {
    // The backstop of L6 and K4. No input inside the domain is known to reach it, so a `Td` that the
    // load refuses stands in: every use of the filter's time constant is then a NaN.
    let mut p = DEFAULTS;
    p.td = f64::NAN;
    // K4: between the limits. The ramp alone would give a finite state.
    let (after, trace) = traced(|| step(&p, 0.1, 0.0, 0.05, 1e-3));
    assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
    assert_eq!((trace.predicates, trace.switches), (1, 0));
    // L6: leaving a limit with no error, over a step so long that the derivative form is cut (G6)
    // and the gain alone would be finite.
    let (after, trace) = traced(|| step(&p, 0.0, 3.0, -0.05, 1e6));
    assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
    assert_eq!((trace.predicates, trace.switches), (1, 0));
}

#[test]
fn rule_r_refuses_a_proportional_term_beyond_the_double_range() {
    let mut p = class(true, false);
    p.k = 1e300;
    // The first error whose exact `k e` rounds to an infinity, by integer arithmetic.
    let unrepresentable = |e: f64| Magnitude::product(&[p.k, e], &[]).to_double() == f64::INFINITY;
    let first = smallest(unrepresentable, 1.0, 1e10);
    for sign in [1.0, -1.0] {
        let after = step(&p, sign * first, 0.0, 0.0, 0.5);
        assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
        // One double below, the term is representable and the state is a number. The excess
        // relaxes from `P` towards `0.9 P`, and `x_I = ε - P` beside a limit that is nothing to it.
        let after = step(&p, sign * below(first), 0.0, 0.0, 0.5).x_i;
        assert!(after.is_finite());
        let decay = crate::math::expm1(-0.5 / 0.45);
        let want = sign * (p.k * below(first)) * (0.1 * decay);
        assert!((after / want - 1.0).abs() < 1e-13, "{after:e}, {want:e}");
    }
    named("proportional term beyond the double range").assert_agrees();
    named("proportional term just inside the double range").assert_agrees();
}

#[test]
fn rule_r_refuses_a_derivative_term_beyond_the_double_range() {
    let mut p = DEFAULTS;
    p.nd = 1e10;
    let unrepresentable =
        |e: f64| Magnitude::product(&[p.k, p.nd, e], &[]).to_double() == f64::INFINITY;
    let first = smallest(unrepresentable, 1.0, 1e300);
    let after = step(&p, first, 0.0, 0.0, 0.5);
    assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
    // The proportional term is representable there, so a PI is not refused, and the filter state
    // of the refused step is its own exact response.
    p.with_d = false;
    assert!(step(&p, first, 0.0, 0.0, 0.5).x_i.is_finite());
    assert_eq!(after.x_d, first);
    p.with_d = true;
    assert!(step(&p, below(first), 0.0, 0.0, 0.5).x_i.is_finite());
    // The derivative term also counts where only the halved difference is representable.
    p.nd = 1.0;
    let after = step(&p, 1.5e308, 0.0, -1.5e308, 1e-3);
    assert_eq!(after.x_i.to_bits(), CANONICAL_NAN_BITS);
    assert!(after.x_d.is_finite());

    let row = named("derivative term beyond the double range");
    assert_eq!(row.exact, Exact::RuleR);
    row.assert_agrees();
}

#[test]
fn a_filter_difference_beyond_the_double_range_takes_the_weighted_sum() {
    // F4: `x_D exp(-1) + e (1 - exp(-1))` with `e = -x_D = 1.5e308`, which is `1.5e308` times
    // `1 - 2 exp(-1) = 0.264241117657115356...`.
    let mut p = DEFAULTS;
    (p.k, p.td, p.nd) = (1e-13, 1.0, 1.0);
    let (e, x_d) = (1.5e308, -1.5e308);
    assert_eq!(e - x_d, f64::INFINITY);
    let after = step(&p, e, 0.0, x_d, 1.0);
    assert!((after.x_d / 1.5e308 - 0.264_241_117_657_115_4).abs() <= 4.0 * f64::EPSILON);
    // I2: the integrator's derivative term comes from the halved difference.
    assert!(after.x_i.is_finite());
    let row = named("M4 e − x_D overflows");
    assert!(!(row.e - row.states.x_d).is_finite());
    row.assert_agrees();
}

#[test]
fn a_saturated_filter_returns_the_error_bit_for_bit() {
    // F3: from about 37.43 time constants on, `1 - exp(-b)` is 1.
    for e in [0.1, -0.7, 1e-300, -0.0, f64::MAX] {
        for x_d in [0.3, -1e300, f64::from_bits(1)] {
            let after = step(&DEFAULTS, e, 0.0, x_d, 0.38).x_d;
            assert_eq!(after.to_bits(), e.to_bits(), "{e:e} {x_d:e}");
        }
    }
    let after = step(&DEFAULTS, 0.1, 0.0, 1e10, 0.37).x_d;
    assert!(after != 0.1, "{after:e}");
}

/// The inputs of a step whose terms are ordinary beside `2^890`.
#[derive(Clone, Copy)]
struct Large {
    parameters: PidStepParameters,
    e: f64,
    states: PidStates,
}

impl Large {
    fn new() -> Self {
        let mut parameters = DEFAULTS;
        (parameters.td, parameters.nd) = (0.3, 2.0);
        (parameters.y_min, parameters.y_max) = (-two_to(880), two_to(885));
        Self {
            parameters,
            e: two_to(890),
            states: PidStates {
                x_i: two_to(889),
                x_d: 0.5 * two_to(890),
            },
        }
    }

    /// Which of the five quantities of I4 are above `2^900`.
    fn above_the_trigger(&self) -> [bool; 5] {
        let p = &self.parameters;
        [
            self.states.x_i,
            p.y_min,
            p.y_max,
            p.k * self.e,
            p.k * p.nd * (self.e - self.states.x_d),
        ]
        .map(|x| x.abs() > BIG)
    }

    fn run(&self) -> (PidStates, Trace) {
        traced(|| pid_step(&self.parameters, self.e, self.states, 0.7))
    }

    /// The same step with the error, the states and the limits scaled by `2^-300`. The equations
    /// are linear in them together, so the exact states are scaled by it too.
    fn scaled_down(mut self) -> Self {
        let down = two_to(-300);
        self.e *= down;
        self.states.x_i *= down;
        self.states.x_d *= down;
        self.parameters.y_min *= down;
        self.parameters.y_max *= down;
        self
    }
}

fn two_to(exponent: i32) -> f64 {
    crate::math::scalbn(1.0, exponent)
}

#[test]
fn each_of_the_five_quantities_above_two_to_the_900_takes_the_prescale() {
    let large = 1.5 * two_to(900);
    let mut cases = [Large::new(); 5];
    cases[0].states.x_i = -large;
    cases[1].parameters.y_min = -large;
    cases[2].parameters.y_max = large;
    // A proportional term alone: the filter state is within `2^-30` of the error.
    cases[3].parameters.k = two_to(20);
    cases[3].e = 1.5 * two_to(880);
    cases[3].states.x_d = 1.5 * two_to(880) * (1.0 - two_to(-30));
    // A derivative term alone.
    cases[4].parameters.nd = 1.5 * two_to(12);
    for (i, case) in cases.iter().enumerate() {
        let mut alone = [false; 5];
        alone[i] = true;
        assert_eq!(case.above_the_trigger(), alone);
        let (got, trace) = case.run();
        assert!(trace.prescaled, "trigger {i}");
        let small = case.scaled_down();
        assert_eq!(small.above_the_trigger(), [false; 5]);
        let (want, trace) = small.run();
        assert!(!trace.prescaled);
        let want = want.x_i * two_to(300);
        assert!(got.x_i.is_finite());
        assert!(
            (got.x_i - want).abs() <= 1e-14 * large,
            "trigger {i}: {:e}, unscaled {want:e}",
            got.x_i
        );
    }
    // The trigger is strict: at 2^900 itself the step is not scaled, and one double above it is.
    // The state does not jump.
    let mut at = Large::new();
    at.states.x_i = BIG;
    let (on, trace) = at.run();
    assert!(!trace.prescaled);
    at.states.x_i = above(BIG);
    let (over, trace) = at.run();
    assert!(trace.prescaled);
    assert!(units_apart(on.x_i, over.x_i) <= 16);
}

#[test]
fn a_state_beyond_the_double_range_is_the_infinity_of_its_sign() {
    // `P = 1e300` is representable; the excess settles to `k Ni e = 1e310`, which is not.
    let mut p = class(true, false);
    (p.ti, p.ni) = (1.0, 1e10);
    for sign in [1.0, -1.0] {
        let after = step(&p, sign * 1e300, 0.0, 0.0, 1e12).x_i;
        assert_eq!(after, sign * f64::INFINITY);
        // A short step of the same block moves the integral by `k e h / Ti` and stays in range,
        // although the value it relaxes towards is infinite.
        let after = step(&p, sign * 1e300, 0.0, 0.0, 1.0).x_i;
        assert!((after / (sign * 1e300) - 1.0).abs() < 1e-9, "{after:e}");
    }
}

#[test]
fn a_parameter_outside_the_domain_never_panics() {
    // C8: the load refuses these. The kernel returns something, and `cost_tests.rs` holds the work
    // of such steps to the bound.
    let odd = [
        0.0,
        -0.0,
        -1.0,
        f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let mut steps = 0;
    for k in odd {
        for ti in odd {
            for ni in odd {
                for td in odd {
                    for nd in [1.0, 0.0, f64::INFINITY, f64::NAN] {
                        let p = PidStepParameters {
                            k,
                            ti,
                            td,
                            ni,
                            nd,
                            ..DEFAULTS
                        };
                        for (e, x_i) in [(0.5, 3.0), (-0.5, 3.0), (-0.0, -2.0)] {
                            let after = step(&p, e, x_i, 0.25, 1.0);
                            steps += u32::from(after.x_i.is_nan());
                        }
                    }
                }
            }
        }
    }
    assert!(steps > 0);
}
