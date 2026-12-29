//! Whether the clock that stamps a host's frames lost time, found with a second clock.

/// Finds a loss of time by the clock that stamps a host's frames: a step back, a stop, or a wrong
/// reading ahead that was corrected later. The frame after one must read false, and often the
/// frame times alone do not show it, so the host reports [`crate::Break::ClockStep`].
///
/// A host that stamps with a clock nobody sets and that runs through a suspend needs none of
/// this. A host whose stamping clock can be set reads it together with a second clock of that
/// kind, as one pair, for **every** frame, and gives the pair to [`Self::lost_time`]. The
/// difference between the two is constant while the stamping clock keeps time. The check holds
/// the largest difference seen since its last finding, and finds a loss when a pair's difference
/// lies below it by more than the allowance.
///
/// **Stamp the frame from the very reading that was checked.** A pair read before or after the
/// one that stamps the frame misses a loss that came, or was undone, in between.
///
/// The allowance is in nanoseconds. It lies above the noise of reading the two clocks as a pair,
/// or a good clock is reported for ever. On a cadence of period `T` at the quarter tolerance,
/// with frame jitter `j`, it stays below `T / 2 - 2 * j`: 20 s for a 60 s cadence with 5 s of
/// jitter.
///
/// The check belongs to one process. A new process starts a new one, and makes a new
/// [`crate::FrameContinuity`] as well, because nobody knows what the clock did meanwhile. The
/// two clocks need not share an origin, and only their difference is kept.
///
/// ```
/// use oce_cadence::ClockCheck;
///
/// const SECOND: i128 = 1_000_000_000;
/// let mut check = ClockCheck::new(2 * SECOND as u64);
/// // (stamping clock, second clock), in nanoseconds.
/// assert!(!check.lost_time(1_000 * SECOND, 0));
/// assert!(!check.lost_time(1_060 * SECOND, 60 * SECOND));
/// // The stamping clock was set back a minute: the frame due at 1 120 s reads 1 120 s again
/// // two minutes later, and only the second clock shows it.
/// assert!(check.lost_time(1_120 * SECOND, 180 * SECOND));
/// assert!(!check.lost_time(1_180 * SECOND, 240 * SECOND));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockCheck {
    allowance: u64,
    /// The largest difference, stamping clock less second clock, since the last finding.
    largest: Option<i128>,
}

impl ClockCheck {
    /// A check that finds a loss of more than `allowance_nanos` nanoseconds. It has seen no pair.
    ///
    /// Under a [`crate::MaxGap`] the tracker counts that much less silence after a loss up to the
    /// allowance, so declare a gap that is smaller by the allowance than the one the rule needs.
    #[must_use]
    pub const fn new(allowance_nanos: u64) -> Self {
        Self {
            allowance: allowance_nanos,
            largest: None,
        }
    }

    /// Whether the stamping clock lost time, judged from one pair of readings in nanoseconds:
    /// the clock that stamps the frame, and the second clock read with it.
    ///
    /// True when this pair's difference lies more than the allowance below the largest seen since
    /// the last finding; the check then starts again from this pair. Report
    /// [`crate::Break::ClockStep`] before the frame's verdict. The first pair finds nothing: it
    /// has nothing to be compared with.
    ///
    /// A clock that gains time is not a finding, but the gain raises the largest difference, so
    /// the later loss of the same amount is one.
    ///
    /// Never panics. A pair whose difference does not fit an `i128` is a finding, and the check
    /// starts again from nothing.
    pub fn lost_time(&mut self, stamping_nanos: i128, second_nanos: i128) -> bool {
        let Some(difference) = stamping_nanos.checked_sub(second_nanos) else {
            self.largest = None;
            return true;
        };
        let Some(largest) = self.largest else {
            self.largest = Some(difference);
            return false;
        };
        // A fall too large for an `i128` is above every allowance.
        let lost = difference < largest
            && largest
                .checked_sub(difference)
                .is_none_or(|fall| fall > i128::from(self.allowance));
        self.largest = Some(if lost {
            difference
        } else {
            largest.max(difference)
        });
        lost
    }
}
