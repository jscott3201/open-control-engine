//! The continuous-loop search costs work linear in the model (issue #1208): counted, not timed.
//!
//! Two counts bound it. The search's own successor steps (`continuous::STEPS`, compiled into test
//! builds only) are at most twice the connectors plus the edges: once for Tarjan's pass and once
//! for the breadth-first search that names the cycle. The [`Block::feeds_through`] queries,
//! counted by a wrapper block, are at most twice the sum of Real inputs times outputs. A search
//! quadratic in the model, such as one reachability search per state edge, takes about 25,000
//! times more on the ring below; the wrapper refuses to answer past the linear budget, so such a
//! search fails at once instead of running for minutes.

use super::*;

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::build_driver_of;
use crate::continuous::{self, STEPS};

/// A real block whose feedthrough queries are counted against a shared budget.
struct Counted {
    inner: Box<dyn Block>,
    calls: Arc<AtomicUsize>,
    budget: usize,
}

impl Block for Counted {
    fn signature(&self) -> &'static BlockSignature {
        self.inner.signature()
    }
    fn kind(&self) -> BlockKind {
        self.inner.kind()
    }
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        let calls = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        assert!(
            calls <= self.budget,
            "more than {} feedthrough queries: the search is not linear in the model",
            self.budget
        );
        self.inner.feeds_through(in_idx, out_idx)
    }
}

/// Pairs of an integrator and a gain, each gain feeding the next integrator: a chain of `pairs`
/// pairs fed from a constant, or a ring when `closed`. Every block is counted against `budget`.
fn integrators_and_gains(
    pairs: usize,
    closed: bool,
    calls: &Arc<AtomicUsize>,
    budget: usize,
) -> ModelBuilder {
    let counted = |inner| -> Box<dyn Block> {
        Box::new(Counted {
            inner,
            calls: Arc::clone(calls),
            budget,
        })
    };
    let mut b = ModelBuilder::default();
    let (_, _, zero) = b.block_real(counted(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    )));
    let (_, _, off) = b.block_real(counted(make(
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    )));
    let mut ends = Vec::with_capacity(pairs);
    for _ in 0..pairs {
        let (_, int_in, int_out) =
            b.block_real(counted(make("CDL.Reals.IntegratorWithReset", &[])));
        b.connect(zero[0], int_in[1]);
        b.connect(off[0], int_in[2]);
        let (_, gain_in, gain_out) = b.block_real(counted(make(
            "CDL.Reals.MultiplyByParameter",
            &[("k", Value::Real(0.5))],
        )));
        b.connect(int_out[0], gain_in[0]);
        ends.push((int_in[0], gain_out[0]));
    }
    for k in 1..pairs {
        b.connect(ends[k - 1].1, ends[k].0);
    }
    if closed {
        b.connect(ends[pairs - 1].1, ends[0].0);
    } else {
        b.connect(zero[0], ends[0].0);
    }
    b
}

/// The two linear bounds of a model: `2 × (connectors + connections + Σ inputs × outputs)` steps
/// and `2 × Σ inputs × outputs` feedthrough queries.
fn bounds(b: &ModelBuilder) -> (usize, usize) {
    let pairs: usize = b
        .model
        .blocks
        .iter()
        .map(|block| block.inputs.len() * block.outputs.len())
        .sum();
    let steps = 2 * (b.model.connectors.len() + b.model.connections.len() + pairs);
    (steps, 2 * pairs)
}

/// Run the search with the step counter reset; returns the steps and queries it took.
fn measured(
    b: &ModelBuilder,
    calls: &AtomicUsize,
    want_cycle: bool,
) -> (Option<continuous::ContinuousLoop>, usize, usize) {
    let driver_of = build_driver_of(&b.model);
    STEPS.with(|steps| steps.set(0));
    calls.store(0, Ordering::Relaxed);
    let found = continuous::find(&b.model, &b.blocks, &driver_of, want_cycle);
    (
        found,
        STEPS.with(std::cell::Cell::get),
        calls.load(Ordering::Relaxed),
    )
}

/// 25,000 pairs: 50,002 blocks, 150,004 connectors.
const PAIRS: usize = 25_000;

#[test]
fn a_fifty_thousand_block_chain_is_searched_in_linear_work() {
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = integrators_and_gains(PAIRS, false, &calls, usize::MAX);
    let (step_bound, query_bound) = bounds(&probe);
    let b = integrators_and_gains(PAIRS, false, &calls, query_bound);
    assert_eq!(b.model.blocks.len(), 2 * PAIRS + 2);
    let (found, steps, queries) = measured(&b, &calls, true);
    assert!(found.is_none(), "an open chain is no loop");
    assert!(steps <= step_bound, "{steps} steps, bound {step_bound}");
    assert!(
        queries <= query_bound,
        "{queries} queries, bound {query_bound}"
    );
}

#[test]
fn a_fifty_thousand_block_ring_is_found_and_named_in_linear_work() {
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = integrators_and_gains(PAIRS, true, &calls, usize::MAX);
    let (step_bound, query_bound) = bounds(&probe);
    let b = integrators_and_gains(PAIRS, true, &calls, query_bound);
    // Detection alone, as the blob decoder runs it, then with the cycle, as BUILD runs it.
    let (found, quick_steps, _) = measured(&b, &calls, false);
    assert!(found.is_some_and(|found| found.cycle.is_empty()));
    let (found, steps, queries) = measured(&b, &calls, true);
    let found = found.expect("the ring is a continuous loop");
    assert_eq!(found.cycle.len(), 4 * PAIRS, "the whole ring");
    assert!(quick_steps < steps);
    assert!(steps <= step_bound, "{steps} steps, bound {step_bound}");
    assert!(
        queries <= query_bound,
        "{queries} queries, bound {query_bound}"
    );
    // Through BUILD: the refusal names the first members and the ring's length.
    calls.store(0, Ordering::Relaxed);
    let unbounded = integrators_and_gains(PAIRS, true, &calls, usize::MAX);
    match compile(&unbounded.model, &unbounded.blocks) {
        Err(BuildError::ContinuousLoop {
            members, cycle_len, ..
        }) => {
            assert_eq!(cycle_len, 4 * PAIRS);
            assert_eq!(members.len(), crate::MAX_CONTINUOUS_LOOP_MEMBERS);
        }
        other => panic!("expected a continuous loop, got {other:?}"),
    }
}

#[test]
fn the_work_grows_in_proportion_to_the_ring() {
    // Four times the ring, four times the work: a quadratic search would take sixteen.
    let calls = Arc::new(AtomicUsize::new(0));
    let small = integrators_and_gains(PAIRS / 4, true, &calls, usize::MAX);
    let (_, small_steps, small_queries) = measured(&small, &calls, true);
    let large = integrators_and_gains(PAIRS, true, &calls, usize::MAX);
    let (_, large_steps, large_queries) = measured(&large, &calls, true);
    let steps_ratio = large_steps as f64 / small_steps as f64;
    let queries_ratio = large_queries as f64 / small_queries as f64;
    assert!(
        (3.9..4.1).contains(&steps_ratio),
        "steps grew {steps_ratio:.3}x"
    );
    assert!(
        (3.9..4.1).contains(&queries_ratio),
        "queries grew {queries_ratio:.3}x"
    );
}
