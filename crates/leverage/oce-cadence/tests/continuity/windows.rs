//! The schedules of the note: a cadence with its windows, and the two maximum-gap forms.
//!
//! Every comparison that can make a frame read true is written so that it must succeed, so a NaN
//! makes it fail.

use crate::rules::{Rule, Rules};

/// The facade's magnitude limit for a frame time, `f64::MAX / 4`.
pub const MAX_FRAME_TIME_MAGNITUDE: f64 = f64::MAX / 4.0;

/// How far a frame may lie from its instant and still be that instant's observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tolerance {
    /// A quarter of the period: the default.
    Quarter,
    /// Half the period: the windows become a partition. An explicit opt-in.
    Half,
    /// Seconds, at least zero and below half the period.
    Seconds(f64),
}

/// Why a schedule cannot be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildRefusal {
    /// The start is not finite or is beyond the facade's limit.
    Start,
    /// The period is not finite, not above zero, or beyond the facade's limit.
    Period,
    /// The tolerance is outside its range.
    Tolerance,
    /// The horizon is not finite, before the origin, beyond the limit, or unresolvable there.
    Horizon,
    /// The maximum gap is outside its range.
    Gap,
}

/// Instants `t0 + k * period`, each with a window, up to a horizon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cadence {
    t0: f64,
    period: f64,
    tolerance: f64,
    partition: bool,
    horizon: f64,
}

/// Where a time falls in a cadence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    /// In the window of instant `index`.
    OnTime { index: i64, instant: f64 },
    /// In no window.
    Between,
}

impl Cadence {
    /// A cadence, or the first reason it cannot be built. Each condition must succeed.
    pub fn new(
        t0: f64,
        period: f64,
        tolerance: Tolerance,
        horizon: f64,
    ) -> Result<Self, BuildRefusal> {
        let limit = MAX_FRAME_TIME_MAGNITUDE;
        if !(t0.abs() <= limit) {
            return Err(BuildRefusal::Start);
        }
        if !(period > 0.0 && period <= limit) {
            return Err(BuildRefusal::Period);
        }
        let seconds = match tolerance {
            Tolerance::Quarter => period / 4.0,
            Tolerance::Half => period / 2.0,
            Tolerance::Seconds(j) => {
                if !(0.0 <= j && j < period / 2.0) {
                    return Err(BuildRefusal::Tolerance);
                }
                j
            }
        };
        let cadence = Self {
            t0,
            period,
            tolerance: seconds,
            partition: tolerance == Tolerance::Half,
            horizon,
        };
        if !(t0 <= horizon && horizon <= limit) {
            return Err(BuildRefusal::Horizon);
        }
        // At the horizon: an exact index, resolvable instants, and windows disjoint as computed.
        let index = (horizon - t0) / period;
        let unit = 4.0 * ulp(horizon.abs().max(t0.abs()));
        let spacing = cadence.partition || period - 2.0 * seconds >= unit;
        if !(index <= 9_007_199_254_740_992.0 && period >= unit && spacing) {
            return Err(BuildRefusal::Horizon);
        }
        Ok(cadence)
    }

    /// Instant `index`, with one rounding of the product and one of the sum.
    #[allow(clippy::cast_precision_loss)] // Indices stay far below 2^53.
    pub fn instant(&self, index: i64) -> f64 {
        self.t0 + (index as f64) * self.period
    }

    fn lower(&self, index: i64) -> f64 {
        self.instant(index) - self.tolerance
    }

    fn upper(&self, index: i64) -> f64 {
        self.instant(index) + self.tolerance
    }

    /// Whether `time` is at or before the end of window `index`.
    fn not_after(&self, rules: Rules, time: f64, index: i64) -> bool {
        if self.partition && rules.hold(Rule::HalfIsAPartition) {
            time < self.lower(index + 1)
        } else {
            time <= self.upper(index)
        }
    }

    fn contains(&self, rules: Rules, index: i64, time: f64) -> bool {
        self.lower(index) <= time && self.not_after(rules, time, index)
    }

    /// The index a time is near. Only a place to start a search from: no result depends on it.
    #[allow(clippy::cast_possible_truncation)] // Saturates, and the searches look around it.
    fn near(&self, time: f64) -> i64 {
        ((time - self.t0) / self.period) as i64
    }

    /// The windows a search around `time` looks at.
    fn around(&self, time: f64) -> std::ops::RangeInclusive<i64> {
        let near = self.near(time);
        near.saturating_sub(3).max(0)..=near.saturating_add(3)
    }

    /// The latest window that holds `time`.
    pub fn window_of(&self, rules: Rules, time: f64) -> Option<i64> {
        self.around(time)
            .rev()
            .find(|&index| self.contains(rules, index, time))
    }

    /// Where `time` falls, or nothing when it is not finite, before the start or past the horizon.
    pub fn locate(&self, time: f64) -> Option<Slot> {
        if !(self.start() <= time && time <= self.horizon) {
            return None;
        }
        Some(match self.window_of(Rules::NOTE, time) {
            Some(index) => Slot::OnTime {
                index,
                instant: self.instant(index),
            },
            None => Slot::Between,
        })
    }

    /// The lower end of the first window.
    pub fn start(&self) -> f64 {
        self.lower(0)
    }

    /// How many windows lie wholly between `previous` and `time`, where no previous frame means
    /// every window before `time` counts.
    pub fn empty_windows(&self, rules: Rules, previous: Option<f64>, time: f64) -> u64 {
        let from = previous.map_or(0, |previous| *self.around(previous).start());
        let mut empty = 0;
        for index in from..=*self.around(time).end() {
            let before = previous.is_some_and(|previous| self.lower(index) <= previous);
            if !(before || self.not_after(rules, time, index)) {
                empty += 1;
            }
        }
        empty
    }

    /// Distance to the nearer end of the window that holds `time`, or minus the distance to the
    /// nearest window end when none does.
    pub fn margin(&self, time: f64) -> f64 {
        match self.window_of(Rules::NOTE, time) {
            Some(index) => {
                let upper = if self.partition {
                    self.lower(index + 1)
                } else {
                    self.upper(index)
                };
                (time - self.lower(index)).min(upper - time)
            }
            None => -self
                .around(time)
                .flat_map(|index| [self.lower(index), self.upper(index)])
                .map(|end| (time - end).abs())
                .fold(f64::INFINITY, f64::min),
        }
    }
}

/// A maximum gap between sightings, for a host with no fixed phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaxGap {
    /// Each accepted frame is a sighting.
    Frames { start: f64, period: f64, gap: f64 },
    /// Each reported sighting counts, and frames do not.
    Reported { start: f64, gap: f64 },
}

impl MaxGap {
    /// Frames are the sightings, with the default gap of one and a half periods.
    pub fn frames(start: f64, period: f64) -> Result<Self, BuildRefusal> {
        Self::frames_with_gap(start, period, 1.5 * period)
    }

    /// Frames are the sightings, with a gap the caller chose: one period or more, below two.
    pub fn frames_with_gap(start: f64, period: f64, gap: f64) -> Result<Self, BuildRefusal> {
        if !(start.abs() <= MAX_FRAME_TIME_MAGNITUDE) {
            return Err(BuildRefusal::Start);
        }
        if !(period > 0.0 && period <= MAX_FRAME_TIME_MAGNITUDE) {
            return Err(BuildRefusal::Period);
        }
        if !(period <= gap && gap < 2.0 * period) {
            return Err(BuildRefusal::Gap);
        }
        Ok(Self::Frames { start, period, gap })
    }

    /// Reported sightings, at most `gap` apart.
    pub fn reported(start: f64, gap: f64) -> Result<Self, BuildRefusal> {
        if !(start.abs() <= MAX_FRAME_TIME_MAGNITUDE) {
            return Err(BuildRefusal::Start);
        }
        if !(gap > 0.0 && gap <= MAX_FRAME_TIME_MAGNITUDE) {
            return Err(BuildRefusal::Gap);
        }
        Ok(Self::Reported { start, gap })
    }
}

/// What a host declares about when it observes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Schedule {
    /// Scheduled instants.
    Cadence(Cadence),
    /// A maximum gap.
    MaxGap(MaxGap),
}

impl Schedule {
    /// The earliest time a frame may carry.
    pub fn start(&self) -> f64 {
        match self {
            Self::Cadence(cadence) => cadence.start(),
            Self::MaxGap(MaxGap::Frames { start, .. } | MaxGap::Reported { start, .. }) => *start,
        }
    }

    /// The latest time a frame may carry.
    pub fn horizon(&self) -> f64 {
        match self {
            Self::Cadence(cadence) => cadence.horizon,
            Self::MaxGap(_) => MAX_FRAME_TIME_MAGNITUDE,
        }
    }

    /// The defining values as bits: two schedules are the same when these are.
    pub fn bits(&self) -> [u64; 6] {
        match self {
            Self::Cadence(c) => [
                0,
                c.t0.to_bits(),
                c.period.to_bits(),
                c.tolerance.to_bits(),
                u64::from(c.partition),
                c.horizon.to_bits(),
            ],
            Self::MaxGap(MaxGap::Frames { start, period, gap }) => {
                [1, start.to_bits(), period.to_bits(), gap.to_bits(), 0, 0]
            }
            Self::MaxGap(MaxGap::Reported { start, gap }) => {
                [2, start.to_bits(), gap.to_bits(), 0, 0, 0]
            }
        }
    }
}

/// The unit in the last place of a finite value at or above zero.
fn ulp(value: f64) -> f64 {
    f64::from_bits(value.to_bits() + 1) - value
}
