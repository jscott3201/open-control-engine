//! The work of the schedule, counted in test builds only (issue #1222).
//!
//! BUILD's schedule construction ([`crate::build`], [`crate::topo`]) and the blob decoder's
//! schedule check count here what grows with a model: each question they ask of a block's
//! feedthrough, and each step they take over a vertex or an edge. The counts are what
//! `tests/schedule_work.rs` holds to a bound linear in the model, instead of timing it. Outside
//! test builds both functions do nothing.

#[cfg(test)]
std::thread_local! {
    /// The calls of [`Block::feeds_through`](oce_blocks::Block::feeds_through) and
    /// [`Block::feedthrough_inputs`](oce_blocks::Block::feedthrough_inputs) on this thread.
    pub(crate) static QUERIES: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// The steps over vertices and edges on this thread: each edge drawn, each edge a sort
    /// follows, and each entry the search for a cycle sorts, passes or enters.
    pub(crate) static STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// The queries and steps together past which this thread panics: a test arms it at its
    /// linear bound, so quadratic work fails at once instead of running for hours, or filling
    /// the memory, on a wide block.
    pub(crate) static BUDGET: core::cell::Cell<usize> = const { core::cell::Cell::new(usize::MAX) };
}

/// Count `calls` questions asked of a block's feedthrough.
#[inline]
pub(crate) fn queries(calls: usize) {
    #[cfg(test)]
    add(&QUERIES, calls);
    #[cfg(not(test))]
    let _ = calls;
}

/// Count `units` steps over vertices or edges.
#[inline]
pub(crate) fn steps(units: usize) {
    #[cfg(test)]
    add(&STEPS, units);
    #[cfg(not(test))]
    let _ = units;
}

#[cfg(test)]
fn add(counter: &'static std::thread::LocalKey<core::cell::Cell<usize>>, units: usize) {
    counter.set(counter.get().saturating_add(units));
    let (total, budget) = (QUERIES.get().saturating_add(STEPS.get()), BUDGET.get());
    assert!(
        total <= budget,
        "the schedule passed its budget of {budget} queries and steps"
    );
}
