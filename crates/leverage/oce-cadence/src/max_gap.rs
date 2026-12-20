//! A maximum gap between sightings, for a host with no fixed phase and for an input that arrives
//! by change of value or more slowly than the frames.

use crate::cadence::{CadenceError, MAX_FRAME_TIME_MAGNITUDE, require};

/// What counts as a sighting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sightings {
    /// Each accepted frame, on a host that polls every `period` seconds.
    Frames {
        /// Seconds between two scheduled frames.
        period: f64,
    },
    /// Each [`crate::FrameContinuity::sighted`] call.
    Reported,
}

/// A schedule without instants: sightings at most a gap apart, from a start time on. All values
/// are model seconds.
///
/// Use it for a host with no fixed phase, such as a loop that sleeps a period after each frame,
/// and for an input that arrives by change of value or at a slower rate than the frames. A host
/// whose frames fall on declared instants uses a [`crate::Cadence`], which sees every dropped
/// instant; a maximum gap sees only a silence longer than the gap.
///
/// **It has no check of the clock's resolution**, because its future times are not known. Too
/// coarse a clock fails open: at a start of `2^62` s, four dropped frames of a 60 s period read
/// true. Keeping frame times at least four units in the last place apart is the host's duty.
///
/// ```
/// use oce_cadence::{CadenceError, MaxGap};
///
/// // A loop that sleeps a minute after each frame: frames at most 90 s apart.
/// let frames = MaxGap::frames(0.0, 60.0)?;
/// // A change-of-value input that is read again every 15 minutes at the latest.
/// let reported = MaxGap::reported(0.0, 900.0)?;
/// assert_ne!(frames, reported);
/// // Two periods or more would let a dropped frame pass.
/// assert_eq!(MaxGap::frames_with_gap(0.0, 60.0, 120.0), Err(CadenceError::Gap));
/// # Ok::<(), CadenceError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaxGap {
    pub(crate) start: f64,
    pub(crate) gap: f64,
    pub(crate) sightings: Sightings,
}

impl MaxGap {
    /// Frames are the sightings, at most one and a half periods apart.
    ///
    /// The host polls every input on every frame and **submits no frame beside its scheduled
    /// ones**: one extra frame can hide two dropped ones here. The first frame reads true only
    /// within a quarter period after `start`. With frame jitter below a quarter period no drop is
    /// hidden and no frame reads false without one.
    ///
    /// # Errors
    /// [`CadenceError::Start`] when `start` is not finite or beyond the engine's frame-time limit,
    /// then [`CadenceError::Period`] when `period` is not above zero, beyond that limit or a NaN.
    pub fn frames(start: f64, period: f64) -> Result<Self, CadenceError> {
        Self::frames_with_gap(start, period, 1.5 * period)
    }

    /// Frames are the sightings, at most `gap` seconds apart: an explicit choice.
    ///
    /// With frame jitter `j`, no drop is hidden while `j < (2 * period - gap) / 2`, and nothing
    /// reads false without a loss while `j <= (gap - period) / 2`. A wider gap hides more: 110 s
    /// on a 60 s period hides a drop at 5 s of jitter. A gap of exactly one period reads false
    /// whenever the subtraction of two frame times rounds up.
    ///
    /// # Errors
    /// [`CadenceError::Start`] and [`CadenceError::Period`] as for [`Self::frames`], then
    /// [`CadenceError::Gap`] unless `period <= gap && gap < 2 * period`.
    pub fn frames_with_gap(start: f64, period: f64, gap: f64) -> Result<Self, CadenceError> {
        let limit = MAX_FRAME_TIME_MAGNITUDE;
        require(start.abs() <= limit, CadenceError::Start)?;
        require(period > 0.0 && period <= limit, CadenceError::Period)?;
        require(period <= gap && gap < 2.0 * period, CadenceError::Gap)?;
        Ok(Self {
            start,
            gap,
            sightings: Sightings::Frames { period },
        })
    }

    /// [`crate::FrameContinuity::sighted`] calls are the sightings, at most `gap` seconds apart,
    /// and frames are not. Use one tracker per subscription: a tracker shared by two stays true
    /// while one of them is silent.
    ///
    /// True then means only "no silence longer than `gap`". It says nothing about dropped frames.
    ///
    /// # Errors
    /// [`CadenceError::Start`] when `start` is not finite or beyond the engine's frame-time limit,
    /// then [`CadenceError::Gap`] unless `gap` is above zero and within that limit.
    pub fn reported(start: f64, gap: f64) -> Result<Self, CadenceError> {
        let limit = MAX_FRAME_TIME_MAGNITUDE;
        require(start.abs() <= limit, CadenceError::Start)?;
        require(gap > 0.0 && gap <= limit, CadenceError::Gap)?;
        Ok(Self {
            start,
            gap,
            sightings: Sightings::Reported,
        })
    }
}
