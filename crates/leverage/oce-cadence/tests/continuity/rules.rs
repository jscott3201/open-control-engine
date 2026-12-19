//! The reference implementation of the note's rules: the tracker, its verdicts, tokens, reports,
//! sightings and resume.
//!
//! It favours saying what the note says over speed. Each rule whose absence lets the flag read
//! true wrongly can be switched off ([`Rule`]), so a test can show that the search finds the
//! defect the rule exists for.

use crate::windows::{MaxGap, Schedule};

/// One rule of the note that a property test must miss when it is taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Rule {
    /// At half a period the windows are a partition, not closed intervals (review 1, B3).
    HalfIsAPartition,
    /// A cadence's first frame is continuous only in the first window (review 1, B1).
    FirstFrameInFirstWindow,
    /// The engine's last frame time is compared with the tracker's (review 1, B1).
    MarksAreCompared,
    /// The engine's re-anchor count is compared with the tracker's (review 1, should-fix 1).
    ReanchorsAreCompared,
    /// A refused clock regression pends a break (review 1, B7).
    RegressionPends,
    /// A clock step is looked for before the range is checked (found by the search).
    ClockBeforeRange,
    /// Resume compares the saved schedule (review 1, B1).
    ResumeChecksSchedule,
    /// Accept clears what its verdict consumed and nothing else (review 1, B2; review 2, N1).
    AcceptClearsOnlyConsumed,
    /// A refused verdict moves no cause (review 2, N1).
    RefusedVerdictMovesNothing,
    /// Resume validates every saved field (review 2, N2).
    ResumeChecksFields,
    /// The start time is not a sighting (review 3, A, reported mode).
    StartIsNotASighting,
    /// With frames as sightings, the first frame is near the start (review 3, A).
    FirstFrameNearStart,
    /// A clock step drops the last sighting (review 3, B).
    ClockStepDropsSighting,
    /// The previous time must be at or before the frame (review 3, should-fix).
    PreviousNotLater,
    /// A sighting earlier than the last one is a clock step (review 3, should-fix).
    EarlierSightingIsClockStep,
    /// Resume drops the last sighting (found by the search).
    ResumeDropsSighting,
    /// A sighting with no earlier one to compare with pends a lapse (found by the search).
    UncomparedSightingLapses,
    /// A reported lapse drops the last sighting (found by the search).
    ReportedLapseDropsSighting,
    /// A restore that the marks show ends the first sighting's comparison with the start (found
    /// by the search).
    RestoreEndsTheStart,
}

/// Which rules hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    off: u32,
}

impl Rules {
    /// Every rule of the note.
    pub const NOTE: Self = Self { off: 0 };

    /// The same rules without one.
    pub const fn without(self, rule: Rule) -> Self {
        Self {
            off: self.off | 1 << rule as u8,
        }
    }

    /// The rules as the note stated them when the third review read it.
    pub const AS_REVIEWED: Self = Self::NOTE
        .without(Rule::StartIsNotASighting)
        .without(Rule::FirstFrameNearStart)
        .without(Rule::ClockStepDropsSighting)
        .without(Rule::ClockBeforeRange)
        .without(Rule::PreviousNotLater)
        .without(Rule::EarlierSightingIsClockStep)
        .without(Rule::ResumeDropsSighting)
        .without(Rule::UncomparedSightingLapses)
        .without(Rule::ReportedLapseDropsSighting)
        .without(Rule::RestoreEndsTheStart);

    /// Whether `rule` holds.
    pub const fn hold(self, rule: Rule) -> bool {
        self.off & 1 << rule as u8 == 0
    }
}

/// Why an observation was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Break {
    MissedPoll,
    LapsedSubscription,
    Restore,
    Reanchor,
    ClockStep,
    Refused,
    Other,
}

/// A set of causes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breaks(pub u16);

impl Breaks {
    /// Every bit the crate defines.
    pub const DEFINED: u16 = 0x7f;

    /// One cause.
    pub fn of(cause: Break) -> Self {
        Self(1 << cause as u8)
    }

    /// Whether the set holds `cause`.
    pub fn has(self, cause: Break) -> bool {
        self.0 & Self::of(cause).0 != 0
    }

    fn add(&mut self, other: Self) {
        self.0 |= other.0;
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// What the tracker reads from the engine just before a verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    pub last_frame: Option<f64>,
    pub reanchors: u64,
}

/// Why a verdict reads as it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Continuous,
    Pending,
    /// An empty window, or a silence longer than the gap.
    Missed,
    Unplaced,
}

/// Why a call was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotFinite,
    BadMarks,
    BeforeStart,
    PastHorizon,
    Regression,
    StaleToken,
    NotReportedMode,
}

/// A verdict's single-use receipt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    serial: u64,
    time: f64,
}

/// The outcome for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub continuous: bool,
    pub reason: Reason,
    /// Windows wholly between the previous accepted frame and this one.
    pub missed: u64,
    pub margin: f64,
    pub breaks: Breaks,
    pub token: Token,
}

/// What a host saves beside an engine snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedState {
    pub schedule: [u64; 6],
    pub last_frame: Option<f64>,
    /// Read only with [`Rule::ResumeDropsSighting`] off.
    pub last_sighting: Option<f64>,
    pub pending: u16,
    pub reanchors: u64,
}

/// What the next sighting is compared with, and what vouches for the host's copy.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sighted {
    /// No sighting yet in this run: the first is compared with the start.
    Never,
    At(f64),
    /// The last sighting was dropped, or the start can no longer stand in for it.
    Dropped,
}

/// The tracker.
#[derive(Clone, Copy, Debug)]
pub struct Tracker {
    rules: Rules,
    schedule: Schedule,
    last_frame: Option<f64>,
    reanchors: u64,
    sighted: Sighted,
    fresh: Breaks,
    consumed: Breaks,
    serial: u64,
    outstanding: Option<Token>,
}

impl Tracker {
    /// A tracker for a new run.
    pub fn new(rules: Rules, schedule: Schedule) -> Self {
        Self {
            rules,
            schedule,
            last_frame: None,
            reanchors: 0,
            sighted: Sighted::Never,
            fresh: Breaks::default(),
            consumed: Breaks::default(),
            serial: 0,
            outstanding: None,
        }
    }

    /// A tracker that continues from saved state. Never fails: what it cannot use becomes a
    /// pending restore.
    pub fn resume(rules: Rules, schedule: Schedule, state: SavedState) -> Self {
        let mut tracker = Self::new(rules, schedule);
        let check = rules.hold(Rule::ResumeChecksFields);
        tracker.fresh = Breaks(state.pending & Breaks::DEFINED);
        tracker.reanchors = state.reanchors;
        if check && state.pending & !Breaks::DEFINED != 0 {
            tracker.pend(Break::Restore);
        }
        if rules.hold(Rule::ResumeChecksSchedule) && state.schedule != schedule.bits() {
            tracker.pend(Break::Restore);
        }
        let usable =
            |time: &f64| !check || (schedule.start() <= *time && *time <= schedule.horizon());
        tracker.last_frame = state.last_frame.filter(usable);
        if tracker.last_frame.is_none() && state.last_frame.is_some() {
            tracker.pend(Break::Restore);
        }
        if rules.hold(Rule::ResumeDropsSighting) {
            tracker.sighted = Sighted::Dropped;
        } else if let Some(time) = state.last_sighting {
            if usable(&time) {
                tracker.sighted = Sighted::At(time);
            } else {
                tracker.pend(Break::Restore);
            }
        }
        tracker
    }

    /// What to save. Causes a verdict consumed and no accept cleared are still pending.
    pub fn state(&self) -> SavedState {
        SavedState {
            schedule: self.schedule.bits(),
            last_frame: self.last_frame,
            last_sighting: match self.sighted {
                Sighted::At(time) => Some(time),
                Sighted::Never | Sighted::Dropped => None,
            },
            pending: self.fresh.0 | self.consumed.0,
            reanchors: self.reanchors,
        }
    }

    /// The host knows of a cause.
    pub fn report(&mut self, cause: Break) {
        self.pend(cause);
        if cause == Break::LapsedSubscription && self.rules.hold(Rule::ReportedLapseDropsSighting) {
            self.sighted = Sighted::Dropped;
        }
    }

    /// Every report and every detection writes here, and only here.
    fn pend(&mut self, cause: Break) {
        self.fresh.add(Breaks::of(cause));
        if cause == Break::ClockStep && self.rules.hold(Rule::ClockStepDropsSighting) {
            self.sighted = Sighted::Dropped;
        }
    }

    /// Evidence that the host's copy of the input was current at `time`.
    pub fn sighted(&mut self, time: f64) -> Result<(), Refusal> {
        let Schedule::MaxGap(MaxGap::Reported { start, gap }) = self.schedule else {
            return Err(Refusal::NotReportedMode);
        };
        if !time.is_finite() {
            self.pend(Break::LapsedSubscription);
            if self.rules.hold(Rule::ReportedLapseDropsSighting) {
                self.sighted = Sighted::Dropped;
            }
            return Err(Refusal::NotFinite);
        }
        match self.sighted {
            Sighted::Never => {
                if !(time - start <= gap) {
                    self.pend(Break::LapsedSubscription);
                }
            }
            Sighted::At(last) => {
                if self.rules.hold(Rule::EarlierSightingIsClockStep) && !(last <= time) {
                    self.pend(Break::ClockStep);
                } else if !(time - last <= gap) {
                    self.pend(Break::LapsedSubscription);
                }
            }
            Sighted::Dropped => {
                if self.rules.hold(Rule::UncomparedSightingLapses) {
                    self.pend(Break::LapsedSubscription);
                }
            }
        }
        self.sighted = Sighted::At(time);
        Ok(())
    }

    /// The verdict for a frame at `time`, taken before the frame runs.
    pub fn verdict(&mut self, time: f64, marks: Marks) -> Result<Verdict, Refusal> {
        let checked = self.check(time, marks);
        if checked.is_err() && !self.rules.hold(Rule::RefusedVerdictMovesNothing) {
            self.consume();
        }
        checked?;
        self.consume();
        let (mut reason, missed, margin) = self.judge(time);
        if !self.consumed.is_empty() {
            reason = Reason::Pending;
        }
        self.serial += 1;
        let token = Token {
            serial: self.serial,
            time,
        };
        self.outstanding = Some(token);
        Ok(Verdict {
            continuous: reason == Reason::Continuous,
            reason,
            missed,
            margin,
            breaks: self.consumed,
            token,
        })
    }

    /// The total form: false and no token on any refusal.
    pub fn flag(&mut self, time: f64, marks: Marks) -> (bool, Option<Token>) {
        match self.verdict(time, marks) {
            Ok(verdict) => (verdict.continuous, Some(verdict.token)),
            Err(_) => (false, None),
        }
    }

    /// The engine accepted the frame of `token`'s verdict.
    pub fn accept(&mut self, token: Token) -> Result<(), Refusal> {
        if self.outstanding != Some(token) {
            return Err(Refusal::StaleToken);
        }
        self.outstanding = None;
        self.last_frame = Some(token.time);
        self.consumed = Breaks::default();
        if !self.rules.hold(Rule::AcceptClearsOnlyConsumed) {
            self.fresh = Breaks::default();
        }
        Ok(())
    }

    fn consume(&mut self) {
        self.consumed.add(self.fresh);
        self.fresh = Breaks::default();
    }

    /// The checks before the rule, in the note's order.
    fn check(&mut self, time: f64, marks: Marks) -> Result<(), Refusal> {
        if !time.is_finite() {
            return Err(Refusal::NotFinite);
        }
        if marks.last_frame.is_some_and(|last| !last.is_finite()) {
            self.pend(Break::Restore);
            return Err(Refusal::BadMarks);
        }
        let same_frame = self.last_frame.map(f64::to_bits) == marks.last_frame.map(f64::to_bits);
        if !same_frame && self.rules.hold(Rule::MarksAreCompared) {
            self.pend(Break::Restore);
            self.last_frame = marks.last_frame;
            if self.sighted == Sighted::Never && self.rules.hold(Rule::RestoreEndsTheStart) {
                self.sighted = Sighted::Dropped;
            }
        }
        if self.reanchors != marks.reanchors && self.rules.hold(Rule::ReanchorsAreCompared) {
            self.pend(Break::Reanchor);
            self.reanchors = marks.reanchors;
        }
        // The clock before the range: a time before one the tracker holds is a clock step, also
        // when it lies outside the schedule.
        let in_range = self.in_range(time);
        if in_range.is_err() && !self.rules.hold(Rule::ClockBeforeRange) {
            return in_range;
        }
        if let Sighted::At(last) = self.sighted
            && !(last <= time)
        {
            self.pend(Break::ClockStep);
        }
        if self.last_frame.is_some_and(|last| !(last <= time)) {
            if self.rules.hold(Rule::RegressionPends) {
                self.pend(Break::ClockStep);
            }
            return Err(Refusal::Regression);
        }
        in_range
    }

    fn in_range(&self, time: f64) -> Result<(), Refusal> {
        if !(self.schedule.start() <= time) {
            return Err(Refusal::BeforeStart);
        }
        if !(time <= self.schedule.horizon()) {
            return Err(Refusal::PastHorizon);
        }
        Ok(())
    }

    /// The rule itself, with nothing pending.
    fn judge(&self, time: f64) -> (Reason, u64, f64) {
        judge(
            self.rules,
            &self.schedule,
            self.last_frame,
            self.sighted,
            time,
        )
    }
}

/// The rule for a frame at `time` after `previous`, for a schedule whose sightings are frames.
pub fn judge_frames(
    rules: Rules,
    schedule: &Schedule,
    previous: Option<f64>,
    time: f64,
) -> (Reason, u64, f64) {
    judge(rules, schedule, previous, Sighted::Never, time)
}

fn judge(
    rules: Rules,
    schedule: &Schedule,
    previous: Option<f64>,
    sighted: Sighted,
    time: f64,
) -> (Reason, u64, f64) {
    match *schedule {
        Schedule::Cadence(cadence) => {
            let window = cadence.window_of(rules, time);
            let ordered = !rules.hold(Rule::PreviousNotLater)
                || previous.is_none_or(|previous| previous <= time);
            let judged = previous.is_some() || rules.hold(Rule::FirstFrameInFirstWindow);
            let missed = if judged {
                cadence.empty_windows(rules, previous, time)
            } else {
                0
            };
            let reason = if missed > 0 || !ordered {
                Reason::Missed
            } else if window.is_none() {
                Reason::Unplaced
            } else {
                Reason::Continuous
            };
            (reason, missed, cadence.margin(time))
        }
        Schedule::MaxGap(MaxGap::Frames { start, period, gap }) => {
            let (from, limit) = match previous {
                Some(previous) => (previous, gap),
                None if rules.hold(Rule::FirstFrameNearStart) => (start, period / 4.0),
                None => (start, gap),
            };
            within(rules, from, limit, time)
        }
        Schedule::MaxGap(MaxGap::Reported { start, gap }) => match sighted {
            Sighted::At(last) => within(rules, last, gap, time),
            Sighted::Never | Sighted::Dropped if !rules.hold(Rule::StartIsNotASighting) => {
                within(rules, start, gap, time)
            }
            Sighted::Never | Sighted::Dropped => (Reason::Missed, 0, f64::NEG_INFINITY),
        },
    }
}

/// `from <= time` and `time - from <= limit`.
fn within(rules: Rules, from: f64, limit: f64, time: f64) -> (Reason, u64, f64) {
    let silence = time - from;
    let ordered = from <= time || !rules.hold(Rule::PreviousNotLater);
    let reason = if ordered && silence <= limit {
        Reason::Continuous
    } else {
        Reason::Missed
    };
    (reason, 0, limit - silence)
}
