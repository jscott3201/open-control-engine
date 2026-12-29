//! The causes of a break in frame continuity, and a set of them.

use core::fmt;

/// Why an observation may be missing from the engine's state. A host reports one with
/// [`crate::FrameContinuity::report`]; the tracker finds [`Break::Restore`],
/// [`Break::ClockStep`] and [`Break::LapsedSubscription`] itself where the times show them.
///
/// Whatever the cause, the next frame reads false. The cause only says why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Break {
    /// A frame runs on a held or default value because its poll failed. Report it before every
    /// such frame, not once. One exception: for a rule that states the longest gap between readings
    /// that it accepts, [`crate::MaxGap::reported`] measures the loss, and the host does not report
    /// this for a lost poll whose frame runs on the last value, never on a default (the host
    /// responsibilities, "A rule that states the longest gap it accepts").
    MissedPoll,
    /// A subscription lapsed: a change of the input's value may have been lost. Under reported
    /// sightings this also ends what the last sighting vouched for.
    LapsedSubscription,
    /// The engine's state was put back or replaced under the tracker: a snapshot, state words, a
    /// re-seed, or a frame the tracker gave no verdict for.
    Restore,
    /// The host re-anchored the engine's clock: no block evaluated the interval. The tracker
    /// cannot detect this until the engine reports the model time it skipped (issue #1167), so a
    /// host that skips model time reports it.
    Reanchor,
    /// The clock that stamps the frames lost time: it stepped back, stopped, or read ahead and
    /// was corrected. Under reported sightings this also ends what the last sighting vouched for.
    ClockStep,
    /// The engine refused a frame and the host did not run it again.
    Refused,
    /// Any other loss the host knows of.
    Other,
}

impl Break {
    /// Every cause, in declaration order.
    pub const ALL: [Self; 7] = [
        Self::MissedPoll,
        Self::LapsedSubscription,
        Self::Restore,
        Self::Reanchor,
        Self::ClockStep,
        Self::Refused,
        Self::Other,
    ];

    /// This cause's bit in a [`Breaks`].
    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of [`Break`] causes, so that none is lost when several arrive before one frame.
///
/// ```
/// use oce_cadence::{Break, Breaks};
///
/// let mut causes = Breaks::default();
/// assert!(causes.is_empty());
/// causes.insert(Break::MissedPoll);
/// causes.insert(Break::ClockStep);
/// assert!(causes.contains(Break::ClockStep) && !causes.contains(Break::Restore));
/// assert_eq!(format!("{causes:?}"), "{MissedPoll, ClockStep}");
/// ```
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Breaks(u8);

impl Breaks {
    /// The set with no cause in it, which [`Default`] gives too.
    pub const EMPTY: Self = Self(0);

    /// Whether the set holds no cause.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether the set holds `cause`.
    #[must_use]
    pub const fn contains(self, cause: Break) -> bool {
        self.0 & cause.bit() != 0
    }

    /// Adds `cause` to the set.
    pub fn insert(&mut self, cause: Break) {
        self.0 |= cause.bit();
    }

    /// Adds every cause of `other`.
    pub(crate) fn extend(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

impl From<Break> for Breaks {
    fn from(cause: Break) -> Self {
        Self(cause.bit())
    }
}

impl fmt::Debug for Breaks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set()
            .entries(Break::ALL.iter().filter(|cause| self.contains(**cause)))
            .finish()
    }
}
