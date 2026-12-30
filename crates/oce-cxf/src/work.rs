//! The work of an import, counted in test builds only (issue #1456).
//!
//! The resolver and the `@context` reader count here what grows with a hostile document: each
//! time they read a text to look it up or to copy it, with its length; each endpoint, edge, claim
//! or hop they visit; and each walk they start through containers. The counts are what the cost
//! tests hold to a bound linear in the document, instead of timing the import. They are taken
//! where the passes reach their data (the endpoint tables, the walks, the lookups by text), so a
//! pass that asks again is counted again; work that reaches its data another way is not seen.
//! Outside test builds the three functions do nothing.

/// What an import did, as counted on one thread.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Counts {
    /// The texts read whole: hashed or compared to look them up, or copied.
    pub(crate) lookups: usize,
    /// The bytes of those texts.
    pub(crate) bytes: usize,
    /// The endpoints, edges and claims visited, and the hops of the walks.
    pub(crate) steps: usize,
    /// The walks started up through containers.
    pub(crate) walks: usize,
}

#[cfg(test)]
impl Counts {
    /// A budget nothing passes.
    pub(crate) const UNLIMITED: Self = Self {
        lookups: usize::MAX,
        bytes: usize::MAX,
        steps: usize::MAX,
        walks: usize::MAX,
    };

    /// Whether every count is within `budget`'s.
    pub(crate) fn within(self, budget: Self) -> bool {
        self.lookups <= budget.lookups
            && self.bytes <= budget.bytes
            && self.steps <= budget.steps
            && self.walks <= budget.walks
    }
}

#[cfg(test)]
std::thread_local! {
    /// The work counted on this thread.
    static COUNTS: std::cell::Cell<Counts> = const { std::cell::Cell::new(Counts {
        lookups: 0, bytes: 0, steps: 0, walks: 0,
    }) };
    /// The counts past which this thread panics: a test arms them at its bounds, so work of
    /// another complexity class fails at once instead of running for minutes.
    static BUDGET: std::cell::Cell<Counts> = const { std::cell::Cell::new(Counts::UNLIMITED) };
}

/// Count one text read whole: hashed, compared or copied.
#[inline]
pub(crate) fn read_text(text: &str) {
    #[cfg(test)]
    add(Counts {
        lookups: 1,
        bytes: text.len(),
        ..Counts::default()
    });
    #[cfg(not(test))]
    let _ = text;
}

/// Count `units` endpoints, edges, claims or hops visited.
#[inline]
pub(crate) fn steps(units: usize) {
    #[cfg(test)]
    add(Counts {
        steps: units,
        ..Counts::default()
    });
    #[cfg(not(test))]
    let _ = units;
}

/// Count one walk started up through containers; its hops are steps.
#[inline]
pub(crate) fn walk() {
    #[cfg(test)]
    add(Counts {
        walks: 1,
        ..Counts::default()
    });
}

#[cfg(test)]
fn add(work: Counts) {
    let held = COUNTS.get();
    let total = Counts {
        lookups: held.lookups.saturating_add(work.lookups),
        bytes: held.bytes.saturating_add(work.bytes),
        steps: held.steps.saturating_add(work.steps),
        walks: held.walks.saturating_add(work.walks),
    };
    COUNTS.set(total);
    let budget = BUDGET.get();
    assert!(
        total.within(budget),
        "the work passed its budget: {total:?} of {budget:?}"
    );
}

/// Run `run` with the counts at zero and the budget at `budget`: its result and what it counted
/// on this thread, the same on every run and every host. Panics as soon as a count passes the
/// budget.
#[cfg(test)]
pub(crate) fn counted_within<R>(budget: Counts, run: impl FnOnce() -> R) -> (R, Counts) {
    COUNTS.set(Counts::default());
    BUDGET.set(budget);
    let result = run();
    BUDGET.set(Counts::UNLIMITED);
    (result, COUNTS.get())
}
