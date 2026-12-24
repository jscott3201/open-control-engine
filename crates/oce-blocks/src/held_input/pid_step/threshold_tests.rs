//! The five exact equalities of the listing's thresholds (section 11, item 3 of the note), each hit
//! on purpose. Every test asserts that the kernel met the equality, from the record of its own
//! comparison, and then the result and what the kernel does one double to each side.

use super::fixture::{Exact, Row, named};
use super::trace::{Threshold, Trace, traced};
use super::{LN2, PidStates, Product, log, pid_step, q, xprod};
use crate::held_input_test_support::{above, below, units_apart};

fn at_step(row: &Row, h: f64) -> (PidStates, Trace) {
    traced(|| pid_step(&row.parameters, row.e, row.states, h))
}

/// Runs a named case, requires the equality and the exact response, and returns the record.
fn assert_meets(case: &str, threshold: Threshold) -> (Row, Trace) {
    let row = named(case);
    let (_, trace) = at_step(&row, row.h);
    assert!(trace.equalities.contains(&threshold), "{case}: {trace:?}");
    row.assert_agrees();
    (row, trace)
}

/// The states one double to each side of a step length are neighbours of the ones at it, and the
/// equality is not met there.
fn assert_continuous(row: &Row, h: f64, threshold: Threshold) {
    let (at, _) = at_step(row, h);
    for beside in [below(h), above(h)] {
        let (states, trace) = at_step(row, beside);
        assert!(!trace.equalities.contains(&threshold), "{beside:e}");
        assert!(
            units_apart(states.x_i, at.x_i) <= 8,
            "x_I {:e} at {beside:e}, {:e} at {h:e}",
            states.x_i,
            at.x_i
        );
    }
}

#[test]
fn a_step_of_one_time_constant_in_the_gain() {
    // G2: `Ti Ni = h = 1`, and a PI held at a limit.
    let (row, trace) = assert_meets("equality: a = 1 in G2", Threshold::UnitStepInGain);
    assert_eq!((trace.switches, trace.end_regime), (0, Some(1.0)));
    assert_continuous(&row, row.h, Threshold::UnitStepInGain);
}

#[test]
fn a_step_of_one_time_constant_in_the_leave_test() {
    // L2: the first test of `LEFT` is at the end of the piece, where `a = 1`.
    let (row, trace) = assert_meets("equality: a = 1 in L2", Threshold::UnitStepInLeave);
    assert_eq!((trace.switches, trace.end_regime), (1, Some(0.0)));
    assert_continuous(&row, row.h, Threshold::UnitStepInLeave);
}

#[test]
fn a_shape_at_the_change_of_its_form() {
    // H5: `ρ = 0.5` and `a = 2` give `z = 1`.
    let (row, trace) = assert_meets("equality: z = 1 in H5", Threshold::UnitShape);
    assert_eq!((trace.switches, trace.end_regime), (0, Some(1.0)));
    assert_continuous(&row, row.h, Threshold::UnitShape);
}

/// I11, from the kernel's own helpers: the instant at which the output changes its direction.
fn second_phase(row: &Row) -> f64 {
    let p = &row.parameters;
    let d0 = q(&[p.k, p.nd, row.e - row.states.x_d], &[]);
    let Product { m, exponent, .. } =
        xprod(&[d0.abs(), p.ti, p.nd], &[1.0, p.k, row.e.abs(), p.td]);
    q(&[f64::from(exponent) * LN2 + log(m), p.td], &[p.nd])
}

#[test]
fn a_step_that_ends_where_the_second_phase_would_start() {
    // The equality depends on the maths functions, so the step is set to this kernel's own instant.
    let mut row = named("equality: t_σ = h in I11");
    let fixture_step = row.h;
    row.h = second_phase(&row);
    assert!(units_apart(row.h, fixture_step) <= 2);
    let (_, trace) = at_step(&row, row.h);
    assert!(
        trace.equalities.contains(&Threshold::SecondPhase),
        "{trace:?}"
    );
    // The exact state at the fixture's step is the state here to far below the bound.
    row.assert_agrees();
    // One phase at the equality and below it, two above.
    let phases = |h| at_step(&row, h).1.phases;
    assert_eq!([below(row.h), row.h, above(row.h)].map(phases), [1, 1, 2]);
    assert_continuous(&row, row.h, Threshold::SecondPhase);
    // The same tie where the output ends at the lower limit. A second phase of no length
    // would move no state, but would ask whether the output leaves again: 394 maths calls, where
    // `listing.py` over the pinned functions makes 388.
    row.parameters.y_min = 0.5;
    assert_eq!(at_step(&row, row.h).1.maths_calls, 388);
}

#[test]
fn a_leave_from_an_excess_of_exactly_zero() {
    // V2: the second phase starts at the limit with no excess, so the output leaves at `t = +0`,
    // which counts as a switch. The equality depends on the maths functions.
    let (row, trace) = assert_meets("equality: u₀ = 0 in V2", Threshold::NoExcess);
    assert_eq!((trace.switches, trace.end_regime), (4, Some(-1.0)));
    assert!(matches!(row.exact, Exact::Ordinary(_)));
    // A step that starts exactly on the limit does not come this way: `P = -0.5`, `x_I = 1.5` and
    // the limit 1. I9 calls that start between the limits, so nothing leaves and nothing switches.
    let mut row = named("equality: a = 1 in G2");
    (row.e, row.states.x_i, row.h) = (-0.5, 1.5, 0.25);
    let (states, trace) = at_step(&row, row.h);
    assert_eq!((states.x_i, trace.switches), (1.25, 0));
}
