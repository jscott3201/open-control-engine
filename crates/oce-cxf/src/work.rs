//! The work of an import, counted in test builds only (issue #1456).
//!
//! The resolver and the `@context` reader count here what grows with a hostile document: each
//! time they read a text to look it up or to copy it, with its length; each endpoint, edge, claim
//! or hop they visit; each walk they start through containers; and each time a [`crate::key::Key`]
//! of theirs is compared, hashed or looked at. The counts are what the cost
//! tests hold to a bound linear in the document, instead of timing the import. They are taken
//! where the passes reach their data (the endpoint tables, the walks, the lookups by text), so a
//! pass that asks again is counted again; work that reaches its data another way is not seen.
//! Outside test builds the four functions do nothing.
//!
//! The counts are the same on every run, because no counted container has a random seed in a test
//! build: a hashed set of keys is a [`crate::key::KeySet`], whose hasher is fixed there, and the
//! others are ordered or count each lookup alone. Between architectures the reads of a hashed set
//! may differ, since the standard library probes it in groups of another width.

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
    /// The reads of keys: one for each comparison of two, each hash of one and each look at the
    /// value one holds.
    pub(crate) keys: usize,
}

#[cfg(test)]
impl Counts {
    /// A budget nothing passes.
    pub(crate) const UNLIMITED: Self = Self {
        lookups: usize::MAX,
        bytes: usize::MAX,
        steps: usize::MAX,
        walks: usize::MAX,
        keys: usize::MAX,
    };

    /// Whether every count is within `budget`'s.
    pub(crate) fn within(self, budget: Self) -> bool {
        self.lookups <= budget.lookups
            && self.bytes <= budget.bytes
            && self.steps <= budget.steps
            && self.walks <= budget.walks
            && self.keys <= budget.keys
    }
}

#[cfg(test)]
std::thread_local! {
    /// The work counted on this thread.
    static COUNTS: std::cell::Cell<Counts> = const { std::cell::Cell::new(Counts {
        lookups: 0, bytes: 0, steps: 0, walks: 0, keys: 0,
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

/// Count one read of a key: a comparison with another, a hash, or a look at its value.
#[inline]
pub(crate) fn read_key() {
    #[cfg(test)]
    add(Counts {
        keys: 1,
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
        keys: held.keys.saturating_add(work.keys),
    };
    COUNTS.set(total);
    let budget = BUDGET.get();
    assert!(
        total.within(budget),
        "the work passed its budget: {total:?} of {budget:?}"
    );
}

/// Run `run` with the counts at zero and the budget at `budget`: its result and what it counted
/// on this thread, the same on every run (the module documentation says why). Panics as soon as a
/// count passes the budget.
#[cfg(test)]
pub(crate) fn counted_within<R>(budget: Counts, run: impl FnOnce() -> R) -> (R, Counts) {
    COUNTS.set(Counts::default());
    BUDGET.set(budget);
    let result = run();
    BUDGET.set(Counts::UNLIMITED);
    (result, COUNTS.get())
}
