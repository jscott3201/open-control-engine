//! The host's copy of an input: the messages of its subscription, the sightings it gives the
//! tracker, and what it gives a new tracker of them.
//!
//! A host that replaces an engine in the running process still holds the input's value. It gives
//! the new tracker the last sighting the old one still holds, moved to the new engine's time, and
//! nothing when the old tracker had dropped its sighting: the tracker knows of steps and lapses
//! that the host never reported.

use std::sync::atomic::{AtomicU64, Ordering};

use super::Host;
use crate::oracle::{Fact, Ticks};
use crate::rules::Break;
use crate::script::{Duty, Mode};

/// How many seeds every host of this process gave a new tracker.
#[derive(Debug, Default)]
pub struct Seeds {
    pub given: AtomicU64,
    /// Those that lay before the schedule's start.
    pub before_start: AtomicU64,
    /// Those that lay after the time of the first verdict that met them.
    pub after_first_frame: AtomicU64,
}

/// The seeds given so far, for a search to show what it reached.
pub static SEEDS: Seeds = Seeds {
    given: AtomicU64::new(0),
    before_start: AtomicU64::new(0),
    after_first_frame: AtomicU64::new(0),
};

impl Host<'_> {
    pub(super) fn report(&mut self, cause: Break) {
        self.tracker.report(cause);
    }

    pub(super) fn sighted(&mut self, time: f64) {
        if !matches!(self.setup.mode, Mode::Reported(_)) {
            return;
        }
        self.show_step(time, self.last_sighting);
        if time.is_finite() {
            self.last_sighting = time;
            self.sample = Some(time);
        }
        let _ = self.tracker.sighted(time);
    }

    /// What a new tracker may be given, read before the old one goes: the last sighting the old
    /// tracker still holds, once every loss of time the host knows of is reported. A step the
    /// host left for the next time to show has not shown yet, and never will in this tracker.
    pub(super) fn seed_source(&mut self) -> Option<f64> {
        if !self.duties.keep(Duty::SeedFromTheTracker) {
            return self.sample;
        }
        if self.unreported {
            self.unreported = false;
            self.report(Break::ClockStep);
        }
        self.tracker.last_sighting()
    }

    /// Gives the new tracker the seed, moved to the new engine's time.
    pub(super) fn give_seed(&mut self) {
        let Some(sample) = self.sample else { return };
        SEEDS.given.fetch_add(1, Ordering::Relaxed);
        self.seeds_given += 1;
        if sample < self.schedule().start() {
            SEEDS.before_start.fetch_add(1, Ordering::Relaxed);
        }
        self.seed = Some(sample);
        self.sighted(sample);
    }

    /// The first verdict after a seed.
    pub(super) fn meet_seed(&mut self, time: f64) {
        if self.seed.take().is_some_and(|seed| seed > time) {
            SEEDS.after_first_frame.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// A message from the source, if the subscription still stands.
    pub(super) fn message(&mut self, now: Ticks, carries_value: bool, lost: bool) {
        if !self.subscribed {
            return;
        }
        self.sent += 1;
        if lost || !self.awake() {
            return;
        }
        if self.setup.numbered && self.sent != self.heard + 1 {
            self.holds_value = false;
            self.log.push(Fact::KnownStale);
            self.report(Break::LapsedSubscription);
        }
        self.heard = self.sent;
        let time = self.stamp(self.reading(now));
        if carries_value {
            self.value(now, time);
            return;
        }
        self.log.push(Fact::Heard { at: now });
        let vouches = self.setup.numbered || !self.duties.keep(Duty::CountOnlyNumberedKeepAlives);
        if vouches && (self.holds_value || !self.duties.keep(Duty::WaitForValue)) {
            self.sighted(time);
        }
    }

    /// The host receives the input's value.
    pub(super) fn value(&mut self, now: Ticks, time: f64) {
        self.holds_value = true;
        self.log.push(Fact::ValueReceived { at: now });
        self.sighted(time);
    }
}
