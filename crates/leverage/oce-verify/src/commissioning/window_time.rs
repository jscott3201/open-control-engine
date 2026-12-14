//! The comparison's time axis: seconds since the window's `start` (design note
//! `docs/design/funnel-window-time.md`, ruled by the owner on 2026-11-28; issue #795).
//!
//! LBL funnel normalises `x` by its largest magnitude and then compares with an equality that is
//! `1e-10` relative to it, so on recorded model seconds its time tolerance grew with the window's
//! distance from model time zero: about 0.17 s at epoch seconds and 100 s at `1e12`. Both
//! comparison paths therefore hand the envelope `x' = x ⊖ start` (one rounded subtraction per
//! time), so what it sees is the window's own length, wherever the window lies:
//!
//! - **Only the envelope's axis moves.** Every instant a report names is read from the recorded
//!   times by index ([`WindowTime::reported`]); only a band corner that becomes an instant is new,
//!   and it is reported as `start ⊕ c'` ([`WindowTime::recorded`]).
//! - **Durations are differences on this axis.** Far from zero every shift is exact (Sterbenz's
//!   lemma: `x ⊖ start` is exact when `x` and `start` have one sign and `|start| / 2 <= |x| <=
//!   2 |start|`), so a duration is bit-equal to the difference of the recorded times. For a
//!   window above zero that is `start >= stop - start`; for one below zero, `|stop| >=
//!   |start| / 2`; a window crossing zero has no such guarantee. Elsewhere a shift rounds by at
//!   most half a unit in the last place of the window's length (it may still be exact, as for
//!   whole seconds).
//! - **A window that starts at zero is not shifted** (owner ruling 4, either sign of zero), so it
//!   runs exactly the code it ran before the shift existed.
//!
//! `funnel()` and `aligned_grid()` are unchanged (rulings 1 and 2): the shift is the caller's.

use std::borrow::Cow;

/// The axis of one window's comparison: recorded model seconds when the window starts at zero,
/// else seconds since its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowTime {
    /// The window's start, model seconds; finite.
    start: f64,
}

impl WindowTime {
    /// The axis of a window starting at `start`.
    pub(crate) fn new(start: f64) -> Self {
        Self { start }
    }

    /// Whether times are shifted: the window does not start at zero (`-0.0` is zero).
    pub(crate) fn shifts(self) -> bool {
        self.start != 0.0
    }

    /// `t` on the axis: `t ⊖ start`, or `t` itself for a window at zero.
    pub(crate) fn relative(self, t: f64) -> f64 {
        if self.shifts() { t - self.start } else { t }
    }

    /// Every time of `times` on the axis, in order; borrowed unchanged for a window at zero.
    /// Rounding never reverses two times, so non-decreasing times stay non-decreasing, though
    /// two that differ by less than the rounding may become one.
    pub(crate) fn relative_all(self, times: &[f64]) -> Cow<'_, [f64]> {
        if self.shifts() {
            Cow::Owned(times.iter().map(|t| self.relative(*t)).collect())
        } else {
            Cow::Borrowed(times)
        }
    }

    /// A point of the axis that is no recorded time (a band corner) in model seconds:
    /// `start ⊕ x'`, or `x'` itself for a window at zero. It rounds by at most half a unit in the
    /// last place of the recorded times.
    pub(crate) fn recorded(self, x: f64) -> f64 {
        if self.shifts() { self.start + x } else { x }
    }

    /// The model seconds of each of `points` on the axis, `origin` the index in `instants` (the
    /// recorded times) and `axis` (the same times on the axis) of the instant each point follows:
    /// a point that lies on that instant reads the instant's recorded time, never recomputed;
    /// any other point is a corner and is [`Self::recorded`].
    pub(crate) fn reported(
        self,
        points: &[f64],
        origin: &[usize],
        instants: &[f64],
        axis: &[f64],
    ) -> Vec<f64> {
        points
            .iter()
            .zip(origin)
            .map(|(x, index)| {
                if *x == axis[*index] {
                    instants[*index]
                } else {
                    self.recorded(*x)
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "window_time_tests.rs"]
mod tests;
