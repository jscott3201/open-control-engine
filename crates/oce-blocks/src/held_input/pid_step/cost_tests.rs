//! The cost of a step (section 7 of the note): at most 980 calls of `exp`, `expm1` and `log`, 674
//! products, and 63 halvings in a bisection.
//!
//! What is counted is the kernel itself: in the crate's test build it calls the three functions
//! through the counters of `trace`, and marks each product and each halving.

use super::fixture::{named, rows};
use super::trace::{Trace, traced};
use super::{PidStates, PidStepParameters, pid_step};

const MOST_MATHS_CALLS: u32 = 980;
const MOST_PRODUCTS: u32 = 674;
const MOST_HALVINGS: u32 = 63;

fn assert_within_the_bound(trace: &Trace) {
    assert!(trace.maths_calls <= MOST_MATHS_CALLS, "{trace:?}");
    assert!(trace.products <= MOST_PRODUCTS, "{trace:?}");
    assert!(
        trace.bisections.iter().all(|&n| n <= MOST_HALVINGS),
        "{trace:?}"
    );
    // At most two phases, each with one leave and one entry.
    assert!(trace.bisections.len() <= 4, "{trace:?}");
    assert!(trace.switches <= 4, "{trace:?}");
    assert!(trace.phases <= 2, "{trace:?}");
    // One evaluation of a predicate at the end of a piece, then one per halving.
    assert!(trace.predicates <= 4 * (1 + MOST_HALVINGS), "{trace:?}");
}

#[test]
fn no_step_of_the_fixture_exceeds_the_counted_bound() {
    let mut most = Trace::default();
    let mut halvings = 0;
    for row in rows() {
        let (_, trace) = traced(|| row.run());
        assert_within_the_bound(&trace);
        most.maths_calls = most.maths_calls.max(trace.maths_calls);
        most.products = most.products.max(trace.products);
        most.switches = most.switches.max(trace.switches);
        halvings = halvings.max(trace.bisections.iter().copied().max().unwrap_or(0));
    }
    // The rows come close to the bound, so holding them to it says something.
    assert_eq!(
        (most.maths_calls, most.products, most.switches, halvings),
        (910, 603, 4, 63)
    );
}

/// The counts of steps short enough to count by hand from the listing.
#[test]
fn the_counters_count_the_steps_of_the_listing() {
    let class = |with_i, with_d| PidStepParameters {
        with_i,
        with_d,
        k: 1.0,
        ti: 0.5,
        td: 0.1,
        ni: 0.9,
        nd: 10.0,
        y_min: 0.0,
        y_max: 1.0,
    };
    let count = |parameters: PidStepParameters, e: f64, x_i: f64, x_d: f64, h: f64| {
        let (_, trace) = traced(|| pid_step(&parameters, e, PidStates { x_i, x_d }, h));
        assert_within_the_bound(&trace);
        (trace.maths_calls, trace.products, trace.predicates)
    };
    // P has nothing to advance, and a zero step advances nothing.
    assert_eq!(count(class(false, false), 0.1, 0.0, 0.0, 1.0), (0, 0, 0));
    assert_eq!(count(class(true, true), 0.1, 0.0, 0.0, 0.0), (0, 0, 0));
    // PD: F2 alone, one product and one `expm1`.
    assert_eq!(count(class(false, true), 0.1, 0.0, 0.0, 1.0), (1, 1, 0));
    // PI between the limits: `P`, `D₀`, `c` and `lnc` (one `log`), then `CROSSED` at the end of the
    // piece and P6, one product each.
    assert_eq!(count(class(true, false), 0.1, 0.2, 0.0, 0.5), (1, 6, 1));
    // PI held at a limit with the error pushing outward: the same four, then `G`: A1 and `expm1`
    // in G1, and `c` alone in G2 since `a = 2.2`.
    assert_eq!(count(class(true, false), 0.1, 3.0, 0.0, 1.0), (2, 5, 0));
    // The same at `a = 0.22`, where G2 forms the ramp.
    assert_eq!(count(class(true, false), 0.1, 3.0, 0.0, 0.1), (2, 6, 0));
}

#[test]
fn the_bound_holds_outside_the_domain_too() {
    let hostile = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        1e-300,
        f64::from_bits(1),
        f64::MAX,
        -f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let base = named("M1 quasi-steady leave, h = 2500");
    let mut steps = 0;
    for a in hostile {
        for b in hostile {
            for pair in 0..15 {
                let mut p = base.parameters;
                let (mut e, mut states, mut h) = (base.e, base.states, base.h);
                match pair {
                    0 => (p.k, p.ti) = (a, b),
                    1 => (p.ti, p.ni) = (a, b),
                    2 => (p.td, p.nd) = (a, b),
                    3 => (p.k, p.nd) = (a, b),
                    4 => (p.y_min, p.y_max) = (a, b),
                    5 => (p.ti, p.td) = (a, b),
                    6 => (p.ni, p.nd) = (a, b),
                    7 => (p.k, e) = (a, b),
                    8 => (p.ti, h) = (a, b),
                    9 => (p.td, h) = (a, b),
                    10 => (e, h) = (a, b),
                    11 => (states.x_i, states.x_d) = (a, b),
                    12 => (e, states.x_d) = (a, b),
                    13 => (p.y_max, states.x_i) = (a, b),
                    _ => (p.nd, states.x_d) = (a, b),
                }
                for with_d in [false, true] {
                    p.with_d = with_d;
                    let (_, trace) = traced(|| pid_step(&p, e, states, h));
                    assert_within_the_bound(&trace);
                    steps += 1;
                }
            }
        }
    }
    assert_eq!(steps, 11 * 11 * 15 * 2);
}
