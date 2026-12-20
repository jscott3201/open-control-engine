//! The crate's tracker beside the reference one: every call goes to both, and every answer must
//! be the same, to the last bit of a margin.
//!
//! The crate's tracker has no rule to switch off, so it runs only where every rule of the note
//! holds. A test that takes a rule away runs the reference tracker alone.
//!
//! **The re-anchor count.** The reference tracker compares the engine's re-anchor count from frame
//! to frame. The crate's marks gain that count with the re-anchor call itself (issue #1167); until
//! then a re-anchor is the host's to report. So where the reference tracker sees the count move,
//! this module reports [`oce_cadence::Break::Reanchor`] to the crate's tracker, at the same point
//! of the verdict's checks.
//!
//! **A saved tracker.** The crate's tracker cannot be copied, because a copy put back later is a
//! saved tracker, which the contract forbids. A test that shows what such a host gets wrong asks
//! for [`Tracker::saved`]: the reference tracker copied, and the crate's built again from every
//! call it was given.

use oce_cadence as built;

use crate::rules::{self, Break, Breaks, Marks, Reason, Refusal, Rules};
use crate::windows::{Cadence, MaxGap, Schedule, Slot, Tolerance};

const CAUSES: [(Break, built::Break); 7] = [
    (Break::MissedPoll, built::Break::MissedPoll),
    (Break::LapsedSubscription, built::Break::LapsedSubscription),
    (Break::Restore, built::Break::Restore),
    (Break::Reanchor, built::Break::Reanchor),
    (Break::ClockStep, built::Break::ClockStep),
    (Break::Refused, built::Break::Refused),
    (Break::Other, built::Break::Other),
];

/// The receipts of one verdict, from both trackers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    reference: rules::Token,
    built: Option<built::Token>,
}

/// The outcome for one frame, on which both trackers agreed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub continuous: bool,
    pub reason: Reason,
    pub missed: u64,
    pub margin: f64,
    pub breaks: Breaks,
    pub token: Token,
}

/// Both trackers.
#[derive(Debug)]
pub struct Tracker {
    reference: rules::Tracker,
    built: Option<Built>,
    /// The re-anchor count the reference tracker has seen.
    reanchors: u64,
}

/// The crate's tracker, and every call it was given.
#[derive(Debug)]
struct Built {
    schedule: built::Schedule,
    tracker: built::FrameContinuity,
    calls: Vec<Call>,
}

/// One call on the crate's tracker.
#[derive(Clone, Copy, Debug)]
enum Call {
    Report(built::Break),
    Sighted(f64),
    Verdict(f64, built::EngineMarks),
    Accept(built::Token),
}

impl Built {
    fn new(schedule: built::Schedule) -> Self {
        Self {
            schedule,
            tracker: built::FrameContinuity::new(schedule),
            calls: Vec::new(),
        }
    }

    fn report(&mut self, cause: built::Break) {
        self.calls.push(Call::Report(cause));
        self.tracker.report(cause);
    }

    fn sighted(&mut self, time: f64) -> Result<(), built::ContinuityError> {
        self.calls.push(Call::Sighted(time));
        self.tracker.sighted(time)
    }

    fn verdict(
        &mut self,
        time: f64,
        marks: built::EngineMarks,
    ) -> Result<built::Verdict, built::ContinuityError> {
        self.calls.push(Call::Verdict(time, marks));
        self.tracker.verdict(time, marks)
    }

    fn accept(&mut self, token: built::Token) -> Result<(), built::ContinuityError> {
        self.calls.push(Call::Accept(token));
        self.tracker.accept(token)
    }

    /// A tracker in the same state: a new one that was given the same calls. Its tokens are the
    /// same, since a token is the number and the time of its verdict.
    fn again(&self) -> Self {
        let mut again = Self::new(self.schedule);
        for call in &self.calls {
            match *call {
                Call::Report(cause) => again.report(cause),
                Call::Sighted(time) => drop(again.sighted(time)),
                Call::Verdict(time, marks) => drop(again.verdict(time, marks)),
                Call::Accept(token) => drop(again.accept(token)),
            }
        }
        again
    }
}

impl Tracker {
    /// A reference tracker under `rules`, and the crate's beside it when they are the note's.
    pub fn new(rules: Rules, schedule: Schedule) -> Self {
        Self {
            reference: rules::Tracker::new(rules, schedule),
            built: (rules == Rules::NOTE).then(|| Built::new(declared(&schedule))),
            reanchors: 0,
        }
    }

    /// This tracker as a host would have saved it, against the contract.
    pub fn saved(&self) -> Self {
        Self {
            reference: self.reference,
            built: self.built.as_ref().map(Built::again),
            reanchors: self.reanchors,
        }
    }

    /// The last sighting both trackers still hold.
    pub fn last_sighting(&self) -> Option<f64> {
        let reference = self.reference.last_sighting();
        if let Some(built) = &self.built {
            let built = built.tracker.last_sighting();
            assert_eq!(
                built.map(f64::to_bits),
                reference.map(f64::to_bits),
                "the last sighting: {built:?} beside {reference:?}"
            );
        }
        reference
    }

    pub fn report(&mut self, cause: Break) {
        self.reference.report(cause);
        if let Some(tracker) = &mut self.built {
            tracker.report(the_same_cause(cause));
        }
    }

    pub fn sighted(&mut self, time: f64) -> Result<(), Refusal> {
        let reference = self.reference.sighted(time);
        if let Some(tracker) = &mut self.built {
            let built = tracker.sighted(time).map_err(the_same_refusal);
            assert_eq!(built, reference, "a sighting at {time}");
        }
        reference
    }

    pub fn verdict(&mut self, time: f64, marks: Marks) -> Result<Verdict, Refusal> {
        let reference = self.reference.verdict(time, marks);
        let Some(tracker) = &mut self.built else {
            return reference.map(|verdict| Verdict {
                continuous: verdict.continuous,
                reason: verdict.reason,
                missed: verdict.missed,
                margin: verdict.margin,
                breaks: verdict.breaks,
                token: Token {
                    reference: verdict.token,
                    built: None,
                },
            });
        };
        // The reference tracker looks at the count after its first two checks.
        let compared = time.is_finite() && marks.last_frame.is_none_or(f64::is_finite);
        if compared && self.reanchors != marks.reanchors {
            self.reanchors = marks.reanchors;
            tracker.report(built::Break::Reanchor);
        }
        let built = tracker.verdict(time, built::EngineMarks::new(marks.last_frame));
        match (reference, built) {
            (Ok(reference), Ok(built)) => {
                let same = reference.continuous == built.continuous
                    && reference.reason == the_same_reason(built.reason)
                    && reference.missed == built.missed
                    && reference.margin.to_bits() == built.margin.to_bits()
                    && CAUSES.iter().all(|&(cause, built_cause)| {
                        reference.breaks.has(cause) == built.breaks.contains(built_cause)
                    });
                assert!(same, "at {time}, {marks:?}: {reference:?} beside {built:?}");
                Ok(Verdict {
                    continuous: built.continuous,
                    reason: reference.reason,
                    missed: built.missed,
                    margin: built.margin,
                    breaks: reference.breaks,
                    token: Token {
                        reference: reference.token,
                        built: Some(built.token),
                    },
                })
            }
            (Err(reference), Err(built)) => {
                assert_eq!(the_same_refusal(built), reference, "at {time}, {marks:?}");
                Err(reference)
            }
            (reference, built) => {
                panic!("at {time}, {marks:?}: {reference:?} beside {built:?}")
            }
        }
    }

    /// The total form. With both trackers, the flag is the crate's.
    pub fn flag(&mut self, time: f64, marks: Marks) -> (bool, Option<Token>) {
        match self.verdict(time, marks) {
            Ok(verdict) => (verdict.continuous, Some(verdict.token)),
            Err(_) => (false, None),
        }
    }

    pub fn accept(&mut self, token: Token) -> Result<(), Refusal> {
        let reference = self.reference.accept(token.reference);
        if let (Some(tracker), Some(built_token)) = (&mut self.built, token.built) {
            let built = tracker.accept(built_token).map_err(the_same_refusal);
            assert_eq!(built, reference, "the accept of {token:?}");
        }
        reference
    }
}

/// Where the crate's cadence puts `time`, which must be where the reference one puts it.
pub fn locate(cadence: &Cadence, time: f64) -> Option<Slot> {
    let reference = cadence.locate(time);
    let built = the_same_cadence(cadence).locate(time);
    let same = match (reference, built) {
        (
            Some(Slot::OnTime { index, instant }),
            Ok(built::Slot::OnTime {
                index: i,
                instant: t,
                margin,
            }),
        ) => {
            u64::try_from(index) == Ok(i)
                && instant.to_bits() == t.to_bits()
                && margin.to_bits() == cadence.margin(time).to_bits()
        }
        (Some(Slot::Between), Ok(built::Slot::Between { margin, .. })) => {
            margin.to_bits() == cadence.margin(time).to_bits()
        }
        (None, Err(_)) => true,
        _ => false,
    };
    assert!(
        same,
        "{time} in {cadence:?}: {reference:?} beside {built:?}"
    );
    reference
}

/// The crate's schedule for the same declaration. Whatever the reference model can build, the
/// crate must build.
pub fn declared(schedule: &Schedule) -> built::Schedule {
    let max_gap = match *schedule {
        Schedule::Cadence(cadence) => return the_same_cadence(&cadence).into(),
        Schedule::MaxGap(MaxGap::Frames { start, period, gap }) => {
            built::MaxGap::frames_with_gap(start, period, gap)
        }
        Schedule::MaxGap(MaxGap::Reported { start, gap }) => built::MaxGap::reported(start, gap),
    };
    max_gap
        .unwrap_or_else(|refusal| panic!("{schedule:?}: the crate refuses it, {refusal:?}"))
        .into()
}

fn the_same_cadence(cadence: &Cadence) -> built::Cadence {
    let tolerance = match cadence.declared() {
        Tolerance::Quarter => built::Tolerance::Quarter,
        Tolerance::Half => built::Tolerance::Half,
        Tolerance::Seconds(seconds) => built::Tolerance::Seconds(seconds),
    };
    built::Cadence::new(cadence.t0(), cadence.period(), cadence.horizon())
        .and_then(|quarter| quarter.with_tolerance(tolerance))
        .unwrap_or_else(|refusal| panic!("{cadence:?}: the crate refuses it, {refusal:?}"))
}

fn the_same_cause(cause: Break) -> built::Break {
    let (_, built) = CAUSES[cause as usize];
    built
}

fn the_same_reason(reason: built::Reason) -> Reason {
    match reason {
        built::Reason::Continuous => Reason::Continuous,
        built::Reason::Pending => Reason::Pending,
        built::Reason::Missed => Reason::Missed,
        built::Reason::Unplaced => Reason::Unplaced,
    }
}

fn the_same_refusal(refusal: built::ContinuityError) -> Refusal {
    match refusal {
        built::ContinuityError::NotFinite => Refusal::NotFinite,
        built::ContinuityError::EngineTime => Refusal::EngineTime,
        built::ContinuityError::BeforeStart => Refusal::BeforeStart,
        built::ContinuityError::PastHorizon => Refusal::PastHorizon,
        built::ContinuityError::Regression => Refusal::Regression,
        built::ContinuityError::StaleToken => Refusal::StaleToken,
        built::ContinuityError::NotReported => Refusal::NotReported,
        other => panic!("the note has no refusal for {other:?}"),
    }
}
