//! The instants of a schedule, the window around each one, and where a time falls among them.

use core::fmt;

/// The largest frame-time magnitude the engine accepts, in model seconds. A copy of
/// `oce_api::MAX_FRAME_TIME_MAGNITUDE`, held equal to it by a test.
pub(crate) const MAX_FRAME_TIME_MAGNITUDE: f64 = f64::MAX / 4.0;

/// How many units in the last place instants and windows must lie apart.
const RESOLVABLE_UNITS: f64 = 4.0;

/// How far from its instant a frame may lie and still be that instant's observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tolerance {
    /// A quarter of the period: the default of [`Cadence::new`]. Windows are closed intervals with
    /// half a period between them.
    Quarter,
    /// Half the period, an explicit choice. The windows leave no gap: each runs from its lower end
    /// up to, and not including, the next one's, so a time midway between two instants belongs to
    /// the later one.
    Half,
    /// This many seconds, at least zero and below half the period. Windows are closed intervals.
    ///
    /// At zero only the instant itself is on time. That suits times that are stamps already, and
    /// not clock readings, however good the clock: with a period of 0.1 s the instant of index 3
    /// is `3 * 0.1`, which is not the `0.3` that a reading gives.
    Seconds(f64),
}

/// Instants `t0 + k * period` for `k = 0, 1, …`, each with a window of arrival times around it, up
/// to a horizon. All values are model seconds.
///
/// The horizon bounds the instants: the last one is the largest at or before it. The last window
/// is whole, so it can end after the horizon, and nothing after that window is in the cadence.
///
/// Immutable and `Copy`. Everything that could fail later is checked when it is built: no time
/// from the start of the first window to the end of the last is refused by [`Self::locate`].
///
/// ```
/// use oce_cadence::{Cadence, CadenceError, Slot, Tolerance};
///
/// // A poll each minute, with a horizon of 100 years.
/// let cadence = Cadence::new(0.0, 60.0, 100.0 * 366.0 * 86_400.0)?;
/// // 70 s is within a quarter period of the instant at 60 s; 80 s is not on time.
/// assert_eq!(
///     cadence.locate(70.0)?,
///     Slot::OnTime { index: 1, instant: 60.0, margin: 5.0 }
/// );
/// assert_eq!(cadence.locate(80.0)?, Slot::Between { after: 1, margin: -5.0 });
///
/// // At half a period every time belongs to an instant.
/// let half = cadence.with_tolerance(Tolerance::Half)?;
/// assert_eq!(
///     half.locate(80.0)?,
///     Slot::OnTime { index: 1, instant: 60.0, margin: 10.0 }
/// );
/// # Ok::<(), CadenceError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cadence {
    t0: f64,
    period: f64,
    horizon: f64,
    /// How far each window reaches from its instant, in seconds.
    tolerance: f64,
    /// The tolerance is half the period: a window ends where the next one begins.
    half: bool,
    /// The index of the last instant at or before the horizon.
    last: u64,
}

/// Where a time falls in a [`Cadence`]. Margins are in seconds, each rounded once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    /// In the window of instant `index`: stamp the frame with `instant`.
    ///
    /// A second time in a window already served is the same instant again: do not run a second
    /// frame for it.
    OnTime {
        /// The instant's index `k`.
        index: u64,
        /// The instant `t0 + k * period`, the same bits as [`Cadence::instant`] gives for `index`,
        /// so never past the horizon.
        instant: f64,
        /// How far the time lies from the nearer end of the window, at least zero. A margin that
        /// shrinks from frame to frame is drift between the host's timer and the schedule.
        margin: f64,
    },
    /// In no window, which a [`Tolerance::Half`] cadence never says: after the end of window
    /// `after` and before the start of the next. Run the frame at its own reading.
    Between {
        /// The index of the window that ended last.
        after: u64,
        /// Minus the distance to the nearest window end, so always below zero.
        margin: f64,
    },
}

/// Why a [`Cadence`] cannot be built, or why a time or an index has no place in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CadenceError {
    /// The first instant `t0` is not finite, or its magnitude is above the engine's frame-time
    /// limit (`oce_api::MAX_FRAME_TIME_MAGNITUDE`, about 4.49e307 s).
    Start,
    /// The period is not above zero, or above the engine's frame-time limit, or a NaN.
    Period,
    /// The seconds of a [`Tolerance::Seconds`] are below zero, not below half the period, or a NaN.
    Tolerance,
    /// The horizon is before `t0`, above the engine's frame-time limit, or a NaN.
    Horizon,
    /// At the largest time of the cadence the clock is too coarse: the windows, or at half a
    /// period the instants, lie less than four units in the last place apart.
    Resolution,
    /// The gap of a [`crate::MaxGap`] is outside its range: with frames as sightings, below one
    /// period or not below two; with reported sightings, not above zero or above the engine's
    /// frame-time limit. A NaN is outside both.
    Gap,
    /// The time to locate is a NaN or an infinity.
    NotFinite,
    /// The time to locate is before the start of the first window.
    BeforeStart,
    /// The time to locate is after the end of the last window, or the index is after the last
    /// instant.
    PastHorizon,
}

impl fmt::Display for CadenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Start => "the first instant is not a time the engine accepts",
            Self::Period => "the period is not above zero and within the frame-time limit",
            Self::Tolerance => "the tolerance is not at least zero and below half the period",
            Self::Horizon => "the horizon is not a time from the first instant to the limit",
            Self::Resolution => "the clock cannot tell the windows apart at the cadence's times",
            Self::Gap => "the maximum gap is outside its range",
            Self::NotFinite => "the time is not finite",
            Self::BeforeStart => "the time is before the first window",
            Self::PastHorizon => {
                "the time is after the last window, or the index after the last instant"
            }
        })
    }
}

impl core::error::Error for CadenceError {}

/// Refuse with `error` unless `condition` holds. A comparison with a NaN does not hold.
pub(crate) fn require(condition: bool, error: CadenceError) -> Result<(), CadenceError> {
    if condition { Ok(()) } else { Err(error) }
}

impl Cadence {
    /// The cadence `t0 + k * period` with the instants up to `horizon` and the
    /// [`Tolerance::Quarter`] tolerance.
    ///
    /// `t0` is where in the period the host's frames land as well as where they begin: a host that
    /// polls on the half minute says 30, not 0. Choose `horizon` far beyond the run: no stamp
    /// depends on it, and a far one only raises the shortest period accepted. That is eight units
    /// in the last place of the cadence's largest time. For a horizon of 100 years it is 4e-6 s
    /// when `t0` is zero and 8e-6 s when `t0` is in UNIX epoch seconds. It holds whatever tolerance
    /// [`Self::with_tolerance`] sets afterwards.
    ///
    /// # Errors
    /// The first that applies: [`CadenceError::Start`], [`CadenceError::Period`],
    /// [`CadenceError::Horizon`], [`CadenceError::Resolution`].
    pub fn new(t0: f64, period: f64, horizon: f64) -> Result<Self, CadenceError> {
        let limit = MAX_FRAME_TIME_MAGNITUDE;
        require(t0.abs() <= limit, CadenceError::Start)?;
        require(period > 0.0 && period <= limit, CadenceError::Period)?;
        require(t0 <= horizon && horizon <= limit, CadenceError::Horizon)?;
        let endless = Self {
            t0,
            period,
            horizon,
            tolerance: period / 4.0,
            half: false,
            last: u64::MAX,
        };
        // First, because the search for the last instant needs a clock this fine.
        endless.resolves_up_to(horizon)?;
        Self {
            last: endless.last_instant(),
            ..endless
        }
        .resolved()
    }

    /// The same instants and horizon with another tolerance.
    ///
    /// # Errors
    /// [`CadenceError::Tolerance`] for seconds outside their range, then
    /// [`CadenceError::Resolution`]. The cadence it was called on is unchanged.
    pub fn with_tolerance(self, tolerance: Tolerance) -> Result<Self, CadenceError> {
        let seconds = match tolerance {
            Tolerance::Quarter => self.period / 4.0,
            Tolerance::Half => self.period / 2.0,
            Tolerance::Seconds(seconds) => {
                let in_range = 0.0 <= seconds && seconds < self.period / 2.0;
                require(in_range, CadenceError::Tolerance)?;
                seconds
            }
        };
        Self {
            tolerance: seconds,
            half: matches!(tolerance, Tolerance::Half),
            ..self
        }
        .resolved()
    }

    /// The cadence, unless the clock is too coarse for one of its times: the start of the first
    /// window, the horizon, or the end of the last window, which can be the largest of the three.
    fn resolved(self) -> Result<Self, CadenceError> {
        self.resolves_up_to(self.horizon.abs().max(self.end(self.last).abs()))?;
        Ok(self)
    }

    /// Refuse a clock too coarse for times from the start of the first window to `latest`. Windows
    /// must lie four units in the last place of the largest time apart, so that they stay apart
    /// when their ends are rounded. At the half nothing lies between them, and the instants must
    /// be that far apart.
    ///
    /// This also keeps every index exact as an `f64`. The span is below `2^54` units and the period
    /// at least four, so no index passes `2^52`.
    fn resolves_up_to(&self, latest: f64) -> Result<(), CadenceError> {
        let largest = self.lower(0).abs().max(latest.abs());
        let unit = largest.next_up() - largest;
        let apart = if self.half {
            self.period
        } else {
            self.period - 2.0 * self.tolerance
        };
        require(apart >= RESOLVABLE_UNITS * unit, CadenceError::Resolution)
    }

    /// The last instant at or before the horizon.
    fn last_instant(&self) -> u64 {
        let begun = self.last_begun(self.horizon);
        // The horizon can lie in the first half of a window, before the instant.
        if self.nominal(begun) <= self.horizon {
            begun
        } else {
            begun - 1
        }
    }

    /// Instant `k`: `t0 + (k as f64) * period`, with one rounding of the product and one of the sum.
    ///
    /// It is computed from `k` each time and never accumulated. For `t0 >= 0` it lies within one
    /// unit in the last place of the exact `t0 + k * period` of the two `f64` values, and for a
    /// negative `t0` within one unit of the larger of the product and the result. A clock that
    /// adds the period instead is 5.7e-5 s off after 600 frames of 0.1 s from UNIX epoch seconds.
    ///
    /// `k` counts instants since `t0`, not frames run: a host that skips a frame still advances
    /// it. Use it where the scheduler guarantees the instant; a host that can be late uses
    /// [`Self::locate`], which sees the skip.
    ///
    /// # Errors
    /// [`CadenceError::PastHorizon`] when the instant is past the horizon.
    pub fn instant(&self, k: u64) -> Result<f64, CadenceError> {
        require(k <= self.last, CadenceError::PastHorizon)?;
        Ok(self.nominal(k))
    }

    /// Where `time` falls: in the window of an instant, or between two windows.
    ///
    /// `time` is the host's reading in model seconds, on the time base of `t0`
    /// ([`crate::seconds_from_nanos`] converts a nanosecond clock). It only picks the instant, so
    /// the reading's jitter and rounding stay out of the engine when the host stamps the frame with
    /// [`Slot::OnTime`]'s `instant`.
    ///
    /// All comparisons are exact comparisons of the window ends as `f64` computes them, one
    /// rounding after the instant. The cost does not grow with the time or with a gap before it.
    ///
    /// # Errors
    /// [`CadenceError::NotFinite`], [`CadenceError::BeforeStart`] or, after the end of the last
    /// window, [`CadenceError::PastHorizon`]. Each says that the cadence no longer describes the
    /// host: its declaration is wrong (a `t0` on another time base than the readings, for example),
    /// the clock is, or the horizon has passed. Raise an alarm, and run the frame at its own
    /// reading, because control must not stop. The engine refuses only a reading that is not finite
    /// or is beyond its frame-time limit. A time past the horizon is never before the last stamp, so
    /// the engine does not refuse it as a step back.
    pub fn locate(&self, time: f64) -> Result<Slot, CadenceError> {
        require(time.is_finite(), CadenceError::NotFinite)?;
        require(self.lower(0) <= time, CadenceError::BeforeStart)?;
        let index = self.last_begun(time);
        let end = self.end(index);
        let on_time = if self.half { time < end } else { time <= end };
        if on_time {
            return Ok(Slot::OnTime {
                index,
                instant: self.nominal(index),
                margin: (time - self.lower(index)).min(end - time),
            });
        }
        require(index < self.last, CadenceError::PastHorizon)?;
        Ok(Slot::Between {
            after: index,
            margin: (end - time).max(time - self.lower(index + 1)),
        })
    }

    /// The first window that begins after `time`: every earlier one begins at or before it. One
    /// past the last window when none does. `time` is finite.
    pub(crate) fn first_begun_after(&self, time: f64) -> u64 {
        if self.lower(0) <= time {
            self.last_begun(time) + 1
        } else {
            0
        }
    }

    /// Instant `index` as computed, wherever it lies.
    #[allow(clippy::cast_precision_loss)] // Exact: `resolved` keeps every index below 2^53.
    fn nominal(&self, index: u64) -> f64 {
        self.t0 + (index as f64) * self.period
    }

    /// The lower end of a window.
    fn lower(&self, index: u64) -> f64 {
        self.nominal(index) - self.tolerance
    }

    /// The upper end of a window: in it, or at the half the first time that is not.
    fn end(&self, index: u64) -> f64 {
        if self.half {
            self.lower(index + 1)
        } else {
            self.nominal(index) + self.tolerance
        }
    }

    /// The last window of the cadence that begins at or before `time`, which is not before the
    /// first one.
    ///
    /// The window starts decide, never the estimate, and the walk between them is at most one step.
    /// In periods, the estimate is within 1/2 of the exact quotient: 1/8 for the rounded start, 1/4
    /// for the difference and 1/8 for the division. A computed window start is within 1/2 of the
    /// exact one: 1/4 for the product and 1/8 for each of two sums. All of that follows from a
    /// period of at least four units, the least a wider tolerance can leave of the eight
    /// [`Self::new`] asks for. Together it is at most one period, so the whole parts differ by at
    /// most one. A time after the last window has an estimate no lower than the window's end has,
    /// and both stop at the last window.
    fn last_begun(&self, time: f64) -> u64 {
        let mut index = self.estimate(time);
        while index > 0 && self.lower(index) > time {
            index -= 1;
        }
        while index < self.last && self.lower(index + 1) <= time {
            index += 1;
        }
        index
    }

    /// The window `time` is in or just after, up to rounding. Only a place to start from.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Cut to a whole index.
    fn estimate(&self, time: f64) -> u64 {
        (((time - self.lower(0)) / self.period) as u64).min(self.last)
    }
}

#[cfg(test)]
#[path = "cadence_tests.rs"]
mod tests;
