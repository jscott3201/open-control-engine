//! The frame period a host declares, and the one function that builds a block with it.
//!
//! A host that knows how often it runs frames can say so. One class uses the answer:
//! `CDL.Reals.MovingAverage` sizes its checkpoint ring for the declared period, not for a
//! one-second host (`docs/design/declared-frame-period.md`). Without a declared period every
//! block is exactly what its registry constructor makes.
//!
//! No loader calls [`RegistryEntry::build`] yet, so no loaded program differs. The
//! compiled-schedule blob (issue #1313) and the facade (issue #1314) take it up next.

use alloc::boxed::Box;

use oce_model::ParamTable;

use crate::{Block, RegistryEntry};

#[cfg(test)]
#[path = "frame_period_tests.rs"]
mod tests;

/// The time between two frames that a host declares, in seconds.
///
/// It is what the host plans, not a measurement: nothing compares it with the frames that come.
/// It has no upper or lower limit beyond the invariant.
///
/// # Invariants
/// The value is finite and greater than zero. It is never NaN, so equality is total and two equal
/// periods have equal bits.
///
/// ```
/// use oce_blocks::{FramePeriod, FramePeriodError};
///
/// assert_eq!(FramePeriod::from_seconds(60.0)?.seconds(), 60.0);
/// assert_eq!(FramePeriod::from_seconds(0.0), Err(FramePeriodError::NotPositive));
/// # Ok::<(), FramePeriodError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePeriod(f64);

// Sound because the constructor refuses NaN, the one value that is not equal to itself.
impl Eq for FramePeriod {}

impl FramePeriod {
    /// Check `seconds` and declare it as the frame period.
    ///
    /// # Errors
    /// [`FramePeriodError::NotFinite`] for NaN and either infinity;
    /// [`FramePeriodError::NotPositive`] for either zero and any finite negative value. Never
    /// panics.
    pub const fn from_seconds(seconds: f64) -> Result<Self, FramePeriodError> {
        if !seconds.is_finite() {
            Err(FramePeriodError::NotFinite)
        } else if seconds <= 0.0 {
            Err(FramePeriodError::NotPositive)
        } else {
            Ok(Self(seconds))
        }
    }

    /// The period in seconds: finite, greater than zero, and the bits that were declared.
    #[must_use]
    pub const fn seconds(self) -> f64 {
        self.0
    }
}

/// Why [`FramePeriod::from_seconds`] refused a value.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePeriodError {
    /// The value is NaN or infinite.
    NotFinite,
    /// The value is zero or negative.
    NotPositive,
}

impl core::fmt::Display for FramePeriodError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotFinite => "the frame period must be a finite number of seconds",
            Self::NotPositive => "the frame period must be greater than zero seconds",
        })
    }
}

impl core::error::Error for FramePeriodError {}

impl RegistryEntry {
    /// Build one block of this class from its resolved parameters and the declared frame period.
    ///
    /// Every path that builds blocks to run has to use this one function with the same period:
    /// the period can change [`Block::state_len`], so two paths that disagree would lay out
    /// different state for one program. `None` declares nothing, and the block is then exactly
    /// what [`RegistryEntry::make`] returns. With a period, the constructor runs first and
    /// [`Block::declare_frame_period`] second.
    ///
    /// The period changes no port, kind, feedthrough or parameter rule, so code that builds a
    /// block only to read its signature may keep calling [`RegistryEntry::make`]. The class
    /// signature hash ([`crate::class_signature_hash`]) is taken that way, from a default
    /// instance, and does not depend on any declared period.
    ///
    /// No loader calls this yet, so a host cannot declare a period (issues #1313 and #1314).
    ///
    /// Never panics for a registered class.
    #[must_use]
    pub fn build(&self, params: &ParamTable, frame_period: Option<FramePeriod>) -> Box<dyn Block> {
        let mut block = (self.make)(params);
        if let Some(period) = frame_period {
            block.declare_frame_period(period);
        }
        block
    }
}
