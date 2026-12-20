//! Frame continuity: whether an observation was lost since the previous frame.

use core::cmp::Ordering;
use core::fmt;

use crate::breaks::{Break, Breaks};
use crate::cadence::{Cadence, CadenceError, MAX_FRAME_TIME_MAGNITUDE, Slot};
use crate::max_gap::{MaxGap, Sightings};

/// What a host declares about when it observes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Schedule {
    /// Scheduled instants, each with a window: a frame is continuous when no window was left
    /// empty since the previous one.
    Cadence(Cadence),
    /// No instants: sightings at most a gap apart.
    MaxGap(MaxGap),
}

impl From<Cadence> for Schedule {
    fn from(cadence: Cadence) -> Self {
        Self::Cadence(cadence)
    }
}

impl From<MaxGap> for Schedule {
    fn from(max_gap: MaxGap) -> Self {
        Self::MaxGap(max_gap)
    }
}

/// What the tracker reads from the engine a frame executes on, just before its verdict.
///
/// The marks must come from that engine, not from the host's own bookkeeping: the comparison
/// exists to catch that bookkeeping going wrong. On the facade the mark is
/// `oce_api::Engine::last_frame_time()`; on the `no_std` blob entry it is `Executable::time()`.
///
/// **The marks do not show a re-anchor.** The tracker cannot detect one until the engine reports
/// the model time it skipped, which arrives with the re-anchor call (issue #1167). A host that
/// skips model time by any means reports [`Break::Reanchor`] itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineMarks {
    last_frame_time: Option<f64>,
}

impl EngineMarks {
    /// The marks of an engine whose last accepted frame ran at `last_frame_time`, in model
    /// seconds: `None` before its first frame and after a re-seed.
    #[must_use]
    pub const fn new(last_frame_time: Option<f64>) -> Self {
        Self { last_frame_time }
    }
}

/// Why a [`Verdict`] reads as it does. When several apply, the first of `Pending`, `Missed` and
/// `Unplaced` is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Nothing was lost: the flag is true.
    Continuous,
    /// A cause was reported or detected since the last accepted frame: [`Verdict::breaks`] is not
    /// empty.
    Pending,
    /// Under a cadence, a window lies wholly between the previous accepted frame and this one, or
    /// before a first frame. Under a maximum gap, the silence is longer than the gap, the first
    /// frame is late after the start, or there is no sighting.
    Missed,
    /// The frame lies in no window of the cadence, so the tracker cannot say which instant it
    /// observes.
    Unplaced,
}

/// The receipt of one successful verdict, for [`FrameContinuity::accept`]. Only the latest
/// verdict's is taken, and only once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    serial: u64,
    time: f64,
}

/// The outcome for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// The flag: true when no observation was lost since the previous accepted frame. The same
    /// as `reason == Reason::Continuous`.
    pub continuous: bool,
    /// Why the flag reads as it does.
    pub reason: Reason,
    /// Under a cadence, the windows wholly between the previous accepted frame and this one; for
    /// a first frame, those wholly before it. Zero under a maximum gap.
    pub missed: u64,
    /// In seconds. Under a cadence, the distance to the nearer end of the frame's window, or for
    /// an unplaced frame minus the distance to the nearest window end. Under a maximum gap, the
    /// gap less the silence, and minus infinity when there is no sighting.
    pub margin: f64,
    /// Every cause this verdict consumed, reported or detected.
    pub breaks: Breaks,
    /// Give it to [`FrameContinuity::accept`] once the engine has accepted the frame.
    pub token: Token,
}

/// Why a call on a [`FrameContinuity`] was refused. A refused verdict reads false.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContinuityError {
    /// The time of a verdict or of a sighting is a NaN or an infinity.
    NotFinite,
    /// The engine's last frame time is a NaN or an infinity.
    EngineTime,
    /// The frame's time is before the schedule's start.
    BeforeStart,
    /// The frame's time is after the last window of the cadence, or under a maximum gap above
    /// the engine's frame-time limit.
    PastHorizon,
    /// The frame's time is before the engine's last frame.
    Regression,
    /// The token is not the latest successful verdict's, or was used already.
    StaleToken,
    /// A sighting was given to a schedule that does not take them: only
    /// [`MaxGap::reported`] does.
    NotReported,
}

impl fmt::Display for ContinuityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFinite => "the time is not finite",
            Self::EngineTime => "the engine's last frame time is not finite",
            Self::BeforeStart => "the frame's time is before the schedule's start",
            Self::PastHorizon => "the frame's time is after the schedule's last time",
            Self::Regression => "the frame's time is before the engine's last frame",
            Self::StaleToken => "the token is not the latest verdict's, or was used already",
            Self::NotReported => "the schedule does not take reported sightings",
        })
    }
}

impl core::error::Error for ContinuityError {}

/// What vouches for the host's copy of an input under reported sightings.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sighting {
    /// None yet: the first one is compared with the schedule's start.
    Never,
    /// The last one, in model seconds.
    At(f64),
    /// The last one was dropped, or the start can no longer stand in for it: the next sighting
    /// has nothing to be compared with.
    Dropped,
}

/// Where a frame's time lies in its schedule, once it is in range.
#[derive(Clone, Copy)]
enum Place {
    /// In a cadence, at this slot.
    Window(Cadence, Slot),
    /// From the start of a maximum gap up to the engine's frame-time limit.
    Gap(MaxGap),
}

/// Computes the frame-continuity flag for one engine and one schedule: true when no observation
/// was lost since the previous accepted frame, and false whenever the tracker cannot decide.
///
/// A frame goes through it in this order, and nothing else touches the engine from the marks to
/// the accept:
///
/// 1. poll the inputs, and [`report`](Self::report) what the poll revealed;
/// 2. read the [`EngineMarks`] from the engine;
/// 3. take the [`verdict`](Self::verdict), or the total [`flag`](Self::flag);
/// 4. write the flag into the frame's inputs;
/// 5. execute the frame at the verdict's time, the same `f64` bit for bit;
/// 6. call [`accept`](Self::accept) if the engine accepted the frame, and only then.
///
/// **A tracker belongs to one process and one declaration, and nothing of it can be saved.** Make
/// a new one for an engine this process has just loaded, restored or seeded, and for a new
/// declaration. A copy kept over a restart reads true after a loss nobody could report, because
/// the host cannot know what its clock did while it was down. A copy put back inside one process
/// is a saved tracker too, so the type is not `Clone`, and this does not compile:
///
/// ```compile_fail,E0277
/// fn copied<T: Clone>() {}
/// copied::<oce_cadence::FrameContinuity>();
/// ```
///
/// A new tracker costs one false frame on an engine that already holds one. Under
/// [`MaxGap::reported`] it also reads false until a sighting has come and one more frame has
/// passed, unless the host seeds it from the tracker it replaces ([`Self::last_sighting`]).
///
/// What the tracker cannot see is the host's to report: see the
/// host responsibilities, "Frame continuity is host-computed".
///
/// ```
/// use oce_cadence::{Cadence, EngineMarks, FrameContinuity, Reason};
///
/// let cadence = Cadence::new(0.0, 60.0, 3.2e9)?;
/// let mut continuity = FrameContinuity::new(cadence.into());
/// let mut last_frame_time = None; // Stands in for `engine.last_frame_time()`.
/// let mut flags = [true; 4];
/// // The frame due at 120 s never ran.
/// for (flag, time) in flags.iter_mut().zip([0.0, 60.0, 180.0, 240.0]) {
///     let verdict = continuity.verdict(time, EngineMarks::new(last_frame_time))?;
///     *flag = verdict.continuous;
///     if time == 180.0 {
///         assert_eq!((verdict.reason, verdict.missed), (Reason::Missed, 1));
///     }
///     last_frame_time = Some(time); // The engine accepts the frame ...
///     continuity.accept(verdict.token)?; // ... so the tracker is told.
/// }
/// assert_eq!(flags, [true, true, false, true]);
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct FrameContinuity {
    schedule: Schedule,
    /// The time of the last frame the tracker knows the engine accepted.
    last_frame: Option<f64>,
    sighting: Sighting,
    /// Every cause not yet consumed by a successful verdict.
    fresh: Breaks,
    /// The causes the outstanding verdict read. An accept clears exactly these.
    consumed: Breaks,
    /// The number of the latest successful verdict.
    serial: u64,
    /// The token of the latest successful verdict, until it is used.
    outstanding: Option<Token>,
}

impl FrameContinuity {
    /// A tracker for an engine this process has just loaded, restored or seeded, or for a
    /// schedule it has just declared. It holds no frame and no sighting.
    #[must_use]
    pub const fn new(schedule: Schedule) -> Self {
        Self {
            schedule,
            last_frame: None,
            sighting: Sighting::Never,
            fresh: Breaks::EMPTY,
            consumed: Breaks::EMPTY,
            serial: 0,
            outstanding: None,
        }
    }

    /// The host knows of a cause: the next frame reads false, whatever its time says.
    ///
    /// A report made after a verdict and before its accept stays for the next frame. Under
    /// reported sightings, [`Break::ClockStep`] and [`Break::LapsedSubscription`] also drop the
    /// last sighting, and so does [`Break::Restore`] before the first one: the flag then stays
    /// false until a new sighting has come and one more frame has passed.
    pub fn report(&mut self, cause: Break) {
        self.pend(cause);
    }

    /// A sighting at `time`, in model seconds: evidence that the host's copy of the input is
    /// current then. A notification that carries the value is one, and so is a successful
    /// re-read.
    ///
    /// `time` is the time a frame taken at the same moment would carry, so a value polled for a
    /// frame carries the frame's own time. It may lie before the schedule's start: for a new
    /// tracker in a process that kept running, the host reports every loss of time it knows of
    /// to the tracker being replaced, reads [`Self::last_sighting`] from it, and gives the new
    /// one that time, moved to the new engine's time, and nothing when it reads `None`. An
    /// earlier time than the true one is safe.
    ///
    /// A sighting more than the gap after the last one, or after the start for the first, pends
    /// [`Break::LapsedSubscription`]; so does one with nothing to be compared with, after a drop.
    /// One before the last pends [`Break::ClockStep`]. Each still becomes the last sighting.
    ///
    /// # Errors
    /// [`ContinuityError::NotReported`] on any schedule but [`MaxGap::reported`]; nothing
    /// changes. [`ContinuityError::NotFinite`] for a NaN or an infinity, which also pends
    /// [`Break::LapsedSubscription`] and drops the last sighting.
    pub fn sighted(&mut self, time: f64) -> Result<(), ContinuityError> {
        let Schedule::MaxGap(MaxGap {
            start,
            gap,
            sightings: Sightings::Reported,
        }) = self.schedule
        else {
            return Err(ContinuityError::NotReported);
        };
        if !time.is_finite() {
            self.pend(Break::LapsedSubscription);
            return Err(ContinuityError::NotFinite);
        }
        // Each comparison must succeed for the sighting to pend nothing.
        let cause = match self.sighting {
            Sighting::Never if time - start <= gap => None,
            Sighting::At(last) if is_before(time, last) => Some(Break::ClockStep),
            Sighting::At(last) if time - last <= gap => None,
            Sighting::Never | Sighting::At(_) | Sighting::Dropped => {
                Some(Break::LapsedSubscription)
            }
        };
        if let Some(cause) = cause {
            self.pend(cause);
        }
        self.sighting = Sighting::At(time);
        Ok(())
    }

    /// The time of the last sighting the tracker still holds, in model seconds: `None` before
    /// the first one, after the tracker dropped it, and on any schedule but
    /// [`MaxGap::reported`].
    ///
    /// The tracker drops its sighting whenever it can no longer vouch for the host's copy: on a
    /// reported [`Break::ClockStep`], on one it detects at a verdict (a frame earlier than the
    /// last sighting or than the last accepted frame), on a reported
    /// [`Break::LapsedSubscription`], on a sighting that is not finite, and on a
    /// [`Break::Restore`] before the first sighting. A sighting that finds a lapse, or that is
    /// earlier than the last one, is itself held: it is evidence at its own time.
    ///
    /// **This is the only source of a seed.** A host that replaces an engine in the running
    /// process reports every loss of time it knows of, reads this from the old tracker, and gives
    /// the new one that time, moved to the new engine's time, with [`Self::sighted`] before the
    /// first verdict. When it reads `None` the host gives nothing, and the new tracker waits for
    /// a real sighting. A sample time the host keeps for itself is not a seed: the host does not
    /// know of every step the tracker found.
    ///
    /// ```
    /// use oce_cadence::{EngineMarks, FrameContinuity, MaxGap};
    ///
    /// let mut old = FrameContinuity::new(MaxGap::reported(0.0, 60.0)?.into());
    /// old.sighted(100.0)?;
    /// assert_eq!(old.last_sighting(), Some(100.0));
    /// // A frame earlier than the sighting: the clock lost time, and the sighting is dropped.
    /// assert!(!old.flag(80.0, EngineMarks::new(None)).0);
    /// assert_eq!(old.last_sighting(), None);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn last_sighting(&self) -> Option<f64> {
        match self.sighting {
            Sighting::At(time) => Some(time),
            Sighting::Never | Sighting::Dropped => None,
        }
    }

    /// The verdict for a frame at `time`, in model seconds, taken before the frame runs. `engine`
    /// holds the marks read from the engine just before.
    ///
    /// The checks run in this order, each in constant time:
    ///
    /// 1. `time` is finite;
    /// 2. the engine's last frame time is finite, or there is none;
    /// 3. it has the same bits as the tracker's, or the tracker pends [`Break::Restore`] and
    ///    adopts it;
    /// 4. under reported sightings, the last sighting is at or before `time`, or the tracker
    ///    pends [`Break::ClockStep`] and drops the sighting;
    /// 5. the last accepted frame is at or before `time`;
    /// 6. `time` is in the schedule: from the start of the first window to the end of the last,
    ///    or under a maximum gap from the start to the engine's frame-time limit;
    /// 7. the rule: nothing is pending, and no window was left empty or the gap was kept.
    ///
    /// A successful verdict consumes every pending cause. The causes stay consumed until the
    /// verdict's token is accepted, so a verdict that consumed any is followed by false verdicts
    /// until then. One that consumed none leaves later verdicts to the rule.
    ///
    /// # Errors
    /// A refused verdict moves no cause, and the frame reads false:
    /// [`ContinuityError::NotFinite`] (check 1); [`ContinuityError::EngineTime`] (check 2), which
    /// pends [`Break::Restore`]; [`ContinuityError::Regression`] (check 5), which pends
    /// [`Break::ClockStep`]; [`ContinuityError::BeforeStart`] and
    /// [`ContinuityError::PastHorizon`] (check 6).
    pub fn verdict(&mut self, time: f64, engine: EngineMarks) -> Result<Verdict, ContinuityError> {
        let place = self.check(time, engine)?;
        self.consumed.extend(self.fresh);
        self.fresh = Breaks::EMPTY;
        let (judged, missed, margin) = self.judge(time, place);
        let reason = if self.consumed.is_empty() {
            judged
        } else {
            Reason::Pending
        };
        self.serial = self.serial.wrapping_add(1);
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

    /// The total form of [`Self::verdict`] for a host loop: the flag, and the token when the
    /// verdict was not refused. A refused verdict gives false and no token, so no error stops
    /// the loop; the host still runs the frame, and the next verdict sees the engine's newer
    /// time.
    pub fn flag(&mut self, time: f64, engine: EngineMarks) -> (bool, Option<Token>) {
        match self.verdict(time, engine) {
            Ok(verdict) => (verdict.continuous, Some(verdict.token)),
            Err(_) => (false, None),
        }
    }

    /// The engine accepted the frame of `token`'s verdict, at that verdict's time. Clears exactly
    /// the causes that verdict consumed and records the frame's time.
    ///
    /// Call it only for a frame the engine accepted. A host that never calls it reads false for
    /// ever. A token of another tracker is not told apart from this one's.
    ///
    /// # Errors
    /// [`ContinuityError::StaleToken`] when `token` is not the latest successful verdict's or was
    /// used already; nothing changes.
    pub fn accept(&mut self, token: Token) -> Result<(), ContinuityError> {
        let latest = self
            .outstanding
            .is_some_and(|held| held.serial == token.serial && same_bits(held.time, token.time));
        if !latest {
            return Err(ContinuityError::StaleToken);
        }
        self.outstanding = None;
        self.last_frame = Some(token.time);
        self.consumed = Breaks::EMPTY;
        Ok(())
    }

    /// Every report and every detection writes here, and only here.
    fn pend(&mut self, cause: Break) {
        self.fresh.insert(cause);
        let drops = match cause {
            Break::ClockStep | Break::LapsedSubscription => true,
            // The engine has run, and nobody knows what the clock did since the start.
            Break::Restore => self.sighting == Sighting::Never,
            Break::MissedPoll | Break::Reanchor | Break::Refused | Break::Other => false,
        };
        if drops {
            self.sighting = Sighting::Dropped;
        }
    }

    /// The checks before the rule. The clock is looked at before the range, because a clock that
    /// steps back far enough gives times before the start: refused without a cause, they would
    /// leave no trace once the clock caught up.
    fn check(&mut self, time: f64, engine: EngineMarks) -> Result<Place, ContinuityError> {
        if !time.is_finite() {
            return Err(ContinuityError::NotFinite);
        }
        if engine.last_frame_time.is_some_and(|last| !last.is_finite()) {
            self.pend(Break::Restore);
            return Err(ContinuityError::EngineTime);
        }
        if self.last_frame.map(f64::to_bits) != engine.last_frame_time.map(f64::to_bits) {
            self.pend(Break::Restore);
            self.last_frame = engine.last_frame_time;
        }
        if let Sighting::At(last) = self.sighting
            && is_before(time, last)
        {
            self.pend(Break::ClockStep);
        }
        if self.last_frame.is_some_and(|last| is_before(time, last)) {
            self.pend(Break::ClockStep);
            return Err(ContinuityError::Regression);
        }
        self.place(time)
    }

    /// Where `time` lies in the schedule, or why it is outside. Moves nothing.
    fn place(&self, time: f64) -> Result<Place, ContinuityError> {
        match self.schedule {
            Schedule::Cadence(cadence) => match cadence.locate(time) {
                Ok(slot) => Ok(Place::Window(cadence, slot)),
                Err(CadenceError::BeforeStart) => Err(ContinuityError::BeforeStart),
                Err(CadenceError::PastHorizon) => Err(ContinuityError::PastHorizon),
                // `locate` gives no other error for a finite time.
                Err(_) => Err(ContinuityError::NotFinite),
            },
            Schedule::MaxGap(max_gap) => {
                if is_before(time, max_gap.start) {
                    Err(ContinuityError::BeforeStart)
                } else if time <= MAX_FRAME_TIME_MAGNITUDE {
                    Ok(Place::Gap(max_gap))
                } else {
                    Err(ContinuityError::PastHorizon)
                }
            }
        }
    }

    /// The rule itself, with nothing pending: the reason, the missed windows and the margin.
    fn judge(&self, time: f64, place: Place) -> (Reason, u64, f64) {
        match place {
            Place::Window(cadence, slot) => {
                // Windows that ended before the frame: all before its own, and the one it lies
                // after when it is in none.
                let (ended, placed, margin) = match slot {
                    Slot::OnTime { index, margin, .. } => (index, true, margin),
                    Slot::Between { after, margin } => (after + 1, false, margin),
                };
                // Of those, the ones that began after the previous frame are empty. A first
                // frame has every window before it against it.
                let begun = self
                    .last_frame
                    .map_or(0, |previous| cadence.first_begun_after(previous));
                let missed = ended.saturating_sub(begun);
                let in_order = self.last_frame.is_none_or(|previous| previous <= time);
                let reason = if missed > 0 || !in_order {
                    Reason::Missed
                } else if placed {
                    Reason::Continuous
                } else {
                    Reason::Unplaced
                };
                (reason, missed, margin)
            }
            Place::Gap(max_gap) => match (max_gap.sightings, self.last_frame) {
                (Sightings::Frames { .. }, Some(previous)) => within(previous, max_gap.gap, time),
                (Sightings::Frames { period }, None) => within(max_gap.start, period / 4.0, time),
                (Sightings::Reported, _) => match self.sighting {
                    Sighting::At(last) => within(last, max_gap.gap, time),
                    // The start is not a sighting.
                    Sighting::Never | Sighting::Dropped => (Reason::Missed, 0, f64::NEG_INFINITY),
                },
            },
        }
    }
}

/// `from <= time` and `time - from <= limit`, each of which must succeed, with the margin
/// `limit - (time - from)`.
fn within(from: f64, limit: f64, time: f64) -> (Reason, u64, f64) {
    let silence = time - from;
    let reason = if from <= time && silence <= limit {
        Reason::Continuous
    } else {
        Reason::Missed
    };
    (reason, 0, limit - silence)
}

/// Whether `earlier <= time` fails: `time` lies before `earlier`, or the two cannot be compared.
/// Every check that a time is in order must succeed, so a NaN is out of order.
fn is_before(time: f64, earlier: f64) -> bool {
    earlier.partial_cmp(&time).is_none_or(Ordering::is_gt)
}

/// Whether two times are the same `f64`, bit for bit.
fn same_bits(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}
