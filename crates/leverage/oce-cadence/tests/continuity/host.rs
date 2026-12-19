//! A simulated host: it has a clock that can step, a timer, an engine, saved state, a
//! subscription and a process that can die. It drives the tracker as the note's host contract
//! says and writes down what really happened for the oracle.
//!
//! Time passes in whole ticks, [`PERIOD`] to a period. Each duty of the host contract can be
//! neglected ([`Duty`]), so a test can show what the tracker cannot see for itself.

use crate::oracle::{Fact, Loss, Ticks};
use crate::rules::{Break, Marks, Rules, SavedState, Token, Tracker};
use crate::script::{
    Beat, Boot, Damage, Duties, Duty, Fate, Happening, Idle, Mode, PERIOD, Script, Setup, Stamp,
    Timer, Width,
};
use crate::windows::{Cadence, MAX_FRAME_TIME_MAGNITUDE, MaxGap, Schedule, Slot, Tolerance};

/// The facade's clock, as far as the tracker can see it.
#[derive(Clone, Copy, Debug, Default)]
struct Engine {
    last_frame: Option<f64>,
    reanchors: u64,
    /// When the last frame really ran. No part of the marks.
    ran_at: Option<Ticks>,
}

impl Engine {
    fn execute(&mut self, time: f64) -> bool {
        let runs = time.abs() <= MAX_FRAME_TIME_MAGNITUDE
            && self.last_frame.is_none_or(|last| last <= time);
        if runs {
            self.last_frame = Some(time);
        }
        runs
    }

    fn reanchor(&mut self, time: f64) -> bool {
        let moves = self.last_frame.is_some_and(|last| last <= time);
        if moves {
            self.reanchors += 1;
        }
        moves
    }

    fn marks(&self) -> Marks {
        Marks {
            last_frame: self.last_frame,
            reanchors: self.reanchors,
        }
    }
}

struct Host<'a> {
    setup: &'a Setup,
    rules: Rules,
    duties: Duties,
    log: Vec<Fact>,
    engine: Engine,
    tracker: Tracker,
    /// The clock reading, in ticks, that the schedule calls its origin.
    origin: Ticks,
    /// The origin the run was declared with.
    run_origin: Ticks,
    /// The host's clock minus true time.
    offset: Ticks,
    running: bool,
    boot: Option<(Ticks, bool, Boot)>,
    engines: Vec<Engine>,
    states: Vec<SavedState>,
    last_step_back: Option<Ticks>,
    /// A step the host has not reported, and the latest sighting before it.
    unreported: bool,
    last_sighting: f64,
    /// When the host declared the run.
    declared_at: Ticks,
    phase_moved: bool,
    /// The cadence was declared again and no frame has run since. Over an engine with no frame
    /// that is a new run.
    unused_cadence: bool,
    accepting: Option<(Ticks, Token)>,
    held_reported: bool,
    beats: std::slice::Iter<'a, Beat>,
    /// The timer's next observation, and the first one its run schedules.
    next: i64,
    first_scheduled: i64,
    subscribed: bool,
    sent: u64,
    heard: u64,
    holds_value: bool,
}

/// Runs one script and returns what really happened.
pub fn run(setup: &Setup, script: &Script, rules: Rules, duties: Duties) -> Vec<Fact> {
    let mut host = Host::new(setup, script, rules, duties);
    let mut happenings = script.happenings.iter().peekable();
    for now in (setup.first - 1) * PERIOD..setup.periods * PERIOD {
        while let Some((_, happening)) = happenings.next_if(|(at, _)| *at <= now) {
            host.happen(now, *happening);
        }
        if host.accepting.is_some_and(|(at, _)| at <= now) {
            host.finish();
        }
        if host.boot.is_some_and(|(at, _, _)| at <= now) {
            host.start_process(now);
        }
        host.tick(now);
    }
    host.log
}

/// Whether the loss before a frame makes a true flag wrong, under the meaning of the mode.
pub fn is_missed(setup: &Setup, loss: &Loss) -> bool {
    match setup.mode {
        Mode::Cadence(_) => loss.observation,
        Mode::Frames(gap) => {
            loss.observation || loss.frame_silence > gap.unwrap_or(PERIOD + PERIOD / 2)
        }
        Mode::Reported(gap) => {
            // A nominal stamp moves a frame and a sighting by a quarter period at most, each.
            let moved = match setup.stamp {
                Stamp::Reading => 0,
                Stamp::Nominal => PERIOD / 2,
            };
            loss.input_silence
                .is_none_or(|silence| silence > gap + moved)
        }
    }
}

impl<'a> Host<'a> {
    fn new(setup: &'a Setup, script: &'a Script, rules: Rules, duties: Duties) -> Self {
        let schedule = declare(setup, 0);
        Self {
            setup,
            rules,
            duties,
            log: vec![Fact::RunStarted { at: 0 }],
            engine: Engine::default(),
            tracker: Tracker::new(rules, schedule),
            origin: 0,
            run_origin: 0,
            offset: 0,
            running: true,
            boot: None,
            engines: Vec::new(),
            states: Vec::new(),
            last_step_back: None,
            unreported: false,
            last_sighting: f64::NEG_INFINITY,
            declared_at: Ticks::MIN,
            phase_moved: false,
            unused_cadence: false,
            accepting: None,
            held_reported: false,
            beats: script.beats.iter(),
            next: setup.first,
            first_scheduled: 0,
            subscribed: true,
            sent: 0,
            heard: 0,
            holds_value: false,
        }
    }

    fn reading(&self, now: Ticks) -> f64 {
        seconds(self.setup, now + self.offset)
    }

    /// The time a frame taken at `reading` carries. A sighting made then carries the same.
    fn stamp(&self, reading: f64) -> f64 {
        if self.setup.stamp == Stamp::Nominal {
            let width = match self.setup.mode {
                Mode::Cadence(width) => width,
                Mode::Frames(_) | Mode::Reported(_) => Width::Quarter,
            };
            let grid = cadence(self.setup, self.origin, width);
            if let Some(Slot::OnTime { instant, .. }) = grid.locate(reading) {
                return instant;
            }
        }
        reading
    }

    // --- the timer --------------------------------------------------------------------------

    fn tick(&mut self, now: Ticks) {
        let beat = self.beats.as_slice().first().copied();
        let beat = beat.unwrap_or(Beat::PLAIN);
        let clock = match self.setup.timer {
            Timer::Free => now,
            Timer::OwnClock => now + self.offset,
        };
        if clock < self.next * PERIOD + self.setup.phase + beat.jitter {
            return;
        }
        self.beats.next();
        let due = self.log.len();
        self.due(now, self.next);
        self.next += 1;
        if !self.running || beat.fate == Fate::Stalls {
            return;
        }
        // A wrong finite reading is a clock that steps and steps back: before the frame when the
        // reading is early, and after it when the reading is late.
        let wrong = match beat.fate {
            Fate::BadReading(reading) if reading.is_finite() => reading,
            _ => 0.0,
        };
        if wrong < 0.0 {
            self.stepped_back(now);
        }
        self.frame(now, Some(due), beat);
        if wrong > 0.0 {
            self.stepped_back(now);
        }
    }

    /// The clock has lost time.
    fn stepped_back(&mut self, now: Ticks) {
        self.last_step_back = Some(now);
        if !self.running || !self.duties.keep(Duty::ReportBackwardSteps) {
            return;
        }
        if self.duties.keep(Duty::ReportVisibleSteps) {
            self.tracker.report(Break::ClockStep);
        } else {
            self.unreported = true;
        }
    }

    /// Before the tracker is given a time: a step the host kept to itself either shows now, as a
    /// time before one the tracker holds, or is reported now.
    fn show_step(&mut self, time: f64, held: f64) {
        if self.unreported && time.is_finite() {
            self.unreported = false;
            if held <= time {
                self.tracker.report(Break::ClockStep);
            }
        }
    }

    fn sighted(&mut self, time: f64) {
        if !matches!(self.setup.mode, Mode::Reported(_)) {
            return;
        }
        self.show_step(time, self.last_sighting);
        self.last_sighting = time;
        let _ = self.tracker.sighted(time);
    }

    fn flag(&mut self, time: f64) -> (bool, Option<Token>) {
        let last = self.engine.last_frame.unwrap_or(f64::NEG_INFINITY);
        self.show_step(time, last.max(self.last_sighting));
        self.tracker.flag(time, self.engine.marks())
    }

    /// The host means to make its observation number `index` now.
    fn due(&mut self, at: Ticks, index: i64) {
        let scheduled = index >= self.first_scheduled;
        self.log.push(Fact::Due { at, scheduled });
    }

    fn step_clock(&mut self, now: Ticks, by: Ticks) {
        self.offset += by;
        if by < 0 {
            self.stepped_back(now);
        }
        match self.setup.timer {
            // The timer's next tick is the first its clock has not reached. It jumps over the
            // rest, and each was an observation the host meant to make.
            Timer::OwnClock => {
                let clock = now + self.offset - self.setup.phase;
                let next = clock.div_euclid(PERIOD) + 1;
                for skipped in self.next..next {
                    self.due(now, skipped);
                }
                // A forward step never repeats an instant; a backward one does.
                self.next = if by > 0 { self.next.max(next) } else { next };
            }
            Timer::Free => self.phase_moved = !self.setup.any_phase,
        }
        if self.running && self.phase_moved && self.duties.keep(Duty::DeclareAgainAfterStep) {
            self.declare_again();
            self.tracker = Tracker::resume(self.rules, self.schedule(), self.tracker.state());
        }
    }

    fn schedule(&self) -> Schedule {
        declare(self.setup, self.origin)
    }

    /// Moves the declared origin onto the timer's next tick, as it now reads.
    fn declare_again(&mut self) {
        self.phase_moved = false;
        self.unused_cadence = true;
        self.origin = match self.setup.timer {
            Timer::Free => self.next * PERIOD + self.offset,
            Timer::OwnClock => self.next * PERIOD,
        };
    }

    /// A new run under the cadence as it is now declared.
    fn start_run(&mut self, now: Ticks) {
        self.run_origin = self.origin;
        self.first_scheduled = self.next;
        self.declared_at = now;
        let at = self.origin - self.offset;
        self.log.push(Fact::RunStarted { at });
    }

    // --- one frame --------------------------------------------------------------------------

    fn frame(&mut self, now: Ticks, serves: Option<usize>, beat: Beat) {
        self.finish();
        let reading = match beat.fate {
            Fate::BadReading(reading) => reading,
            _ => self.reading(now),
        };
        let time = self.stamp(reading);
        if self.setup.stamp == Stamp::Nominal && self.engine.last_frame == Some(time) {
            return; // A second frame for one instant.
        }
        let fresh = beat.fate != Fate::PollFails;
        if fresh {
            self.held_reported = false;
            if self.setup.rereads {
                self.value(now, time);
            }
        } else if self.duties.keep(Duty::ReportEveryHeldValue) || !self.held_reported {
            self.tracker.report(Break::MissedPoll);
            self.held_reported = true;
        }
        if beat.fate == Fate::RunsWithoutVerdict {
            if self.engine.execute(time) {
                self.ran(now, serves, fresh, false);
            }
            return;
        }
        let (mut flag, mut token) = self.flag(time);
        let mut runs_at = time;
        match beat.fate {
            Fate::Refused => return,
            Fate::Retried => (flag, token) = self.flag(time),
            Fate::BudgetExceeded if self.engine.reanchor(time) => {
                self.log.push(Fact::Reanchored);
                if self.duties.keep(Duty::JudgeAgainAfterReanchor) {
                    (flag, token) = self.flag(time);
                }
            }
            Fate::OldTokenFirst => {
                let old = token;
                (flag, token) = self.flag(time);
                if let Some(old) = old {
                    assert!(self.tracker.accept(old).is_err(), "an old token was taken");
                }
            }
            Fate::AcceptAfterRefusal => {
                // The marks show this mistake only when the frame would have moved the clock.
                let shows = self.engine.last_frame != Some(time);
                if let Some(token) = token
                    && (shows || !self.duties.keep(Duty::AcceptOnlyAccepted))
                {
                    let _ = self.tracker.accept(token);
                }
                return;
            }
            Fate::RunsAtAnotherTime => runs_at = time + self.setup.tick,
            Fate::RestoredBeforeExecute if !self.duties.keep(Duty::KeepFrameOrder) => {
                self.restore(false);
            }
            _ => {}
        }
        if !self.engine.execute(runs_at) {
            return;
        }
        self.ran(now, serves, fresh, flag);
        let Some(token) = token else { return };
        match beat.fate {
            Fate::AcceptLost => {}
            Fate::AcceptTwice => {
                let _ = self.tracker.accept(token);
                assert!(
                    self.tracker.accept(token).is_err(),
                    "a token was used twice"
                );
            }
            _ => {
                self.accepting = Some((now + beat.busy, token));
                if beat.busy == 0 {
                    self.finish();
                }
            }
        }
    }

    fn ran(&mut self, at: Ticks, serves: Option<usize>, fresh: bool, flag: bool) {
        self.engine.ran_at = Some(at);
        self.unused_cadence = false;
        self.log.push(Fact::Frame {
            at,
            serves,
            fresh,
            flag,
        });
    }

    /// The accept of the frame the engine last ran.
    fn finish(&mut self) {
        if let Some((_, token)) = self.accepting.take() {
            let _ = self.tracker.accept(token);
        }
    }

    // --- everything else --------------------------------------------------------------------

    fn happen(&mut self, now: Ticks, happening: Happening) {
        match happening {
            Happening::ClockStep(by) => self.step_clock(now, by),
            Happening::Change { lost } => {
                self.log.push(Fact::Changed);
                self.message(now, true, lost);
            }
            Happening::KeepAlive => self.message(now, false, false),
            Happening::SubscriptionDies => self.subscribed = false,
            _ if self.running => self.act(now, happening),
            _ => {}
        }
    }

    /// What only a running host does.
    fn act(&mut self, now: Ticks, happening: Happening) {
        match happening {
            Happening::Save { engine, state } => {
                if engine {
                    self.engines.push(self.engine);
                    self.log.push(Fact::Saved);
                }
                if state {
                    self.states.push(self.tracker.state());
                }
            }
            Happening::RollBack { older, paired } => {
                self.finish();
                if !self.restore(older) {
                    return;
                }
                match newest(&self.states, older) {
                    Some(state) if paired => {
                        self.tracker = Tracker::resume(self.rules, self.schedule(), state);
                        self.report_step_since_last_frame();
                    }
                    _ if self.duties.keep(Duty::ReportRestore) => {
                        self.tracker.report(Break::Restore);
                    }
                    _ => {}
                }
            }
            Happening::Reseed => {
                self.finish();
                self.engine.last_frame = None;
                if self.unused_cadence {
                    self.start_run(now);
                } else {
                    self.log.push(Fact::Reseeded);
                }
            }
            Happening::Reanchor { reported } => {
                self.finish();
                let time = self.reading(now);
                if self.engine.reanchor(time) {
                    self.log.push(Fact::Reanchored);
                    if reported {
                        self.tracker.report(Break::Reanchor);
                    }
                }
            }
            Happening::Crash { down, older, boot } => {
                self.running = false;
                self.subscribed = false;
                self.accepting = None;
                self.log.push(Fact::ProcessDied);
                self.boot = Some((now + down, older, boot));
            }
            Happening::ExtraFrame => self.frame(now, None, Beat::PLAIN),
            Happening::Report(cause) => self.tracker.report(cause),
            Happening::IdleVerdict(idle) => self.idle_verdict(now, idle),
            Happening::BadSighting(time) => {
                let _ = self.tracker.sighted(time);
            }
            Happening::DeathSeen => {
                self.subscribed = false;
                self.holds_value = false;
                self.log.push(Fact::KnownStale);
                self.tracker.report(Break::LapsedSubscription);
            }
            Happening::Resubscribe => {
                self.subscribed = true;
                self.heard = self.sent;
                self.value(now, self.stamp(self.reading(now)));
            }
            Happening::Reread => self.value(now, self.stamp(self.reading(now))),
            Happening::ClockStep(_)
            | Happening::Change { .. }
            | Happening::KeepAlive
            | Happening::SubscriptionDies => {}
        }
    }

    fn idle_verdict(&mut self, now: Ticks, idle: Idle) {
        let time = match idle {
            Idle::At(time) => time,
            Idle::BeforeStart => self.schedule().start() - self.setup.tick,
            Idle::BeforeLast => match self.engine.last_frame {
                Some(last) => last - self.setup.tick,
                None => f64::NAN,
            },
            Idle::Now => self.stamp(self.reading(now)),
        };
        let _ = self.flag(time);
    }

    /// A message from the source, if the subscription still stands.
    fn message(&mut self, now: Ticks, carries_value: bool, lost: bool) {
        if !self.subscribed {
            return;
        }
        self.sent += 1;
        if lost || !self.running {
            return;
        }
        if self.setup.numbered && self.sent != self.heard + 1 {
            self.holds_value = false;
            self.log.push(Fact::KnownStale);
            self.tracker.report(Break::LapsedSubscription);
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
    fn value(&mut self, now: Ticks, time: f64) {
        self.holds_value = true;
        self.log.push(Fact::ValueReceived { at: now });
        self.sighted(time);
    }

    /// Puts saved engine state back, if there is any.
    fn restore(&mut self, older: bool) -> bool {
        let Some(engine) = newest(&self.engines, older) else {
            return false;
        };
        self.engine = engine;
        self.log
            .push(Fact::Restored(index_of_newest(self.engines.len(), older)));
        true
    }

    /// After a restore the tracker may never have heard of a step that its engine's last frame
    /// came before.
    fn report_step_since_last_frame(&mut self) {
        let since = self.engine.ran_at.unwrap_or(self.declared_at);
        if self.last_step_back.is_some_and(|at| at >= since)
            && self.duties.keep(Duty::ReportBackwardSteps)
        {
            self.tracker.report(Break::ClockStep);
        }
    }

    fn start_process(&mut self, now: Ticks) {
        let Some((_, older, boot)) = self.boot.take() else {
            return;
        };
        self.running = true;
        self.holds_value = false;
        self.held_reported = false;
        self.engine = Engine::default();
        let moved = self.phase_moved && self.duties.keep(Duty::DeclareAgainAfterStep);
        if moved {
            self.declare_again();
        }
        self.unreported = false;
        self.last_sighting = f64::NEG_INFINITY;
        let restored = matches!(boot, Boot::Resume(_) | Boot::NewTracker) && self.restore(older);
        let state = newest(&self.states, older);
        // A new tracker over an engine with no frame starts a new run, unless it goes on under
        // the cadence the run was declared with.
        let goes_on = matches!(boot, Boot::Resume(_) | Boot::ColdEngine) && state.is_some();
        let empty = self.engine.last_frame.is_none() && !goes_on;
        if boot == Boot::NewRun || empty && self.origin != self.run_origin {
            self.declare_again();
            self.start_run(now);
            self.tracker = Tracker::new(self.rules, self.schedule());
            return;
        }
        if !restored {
            self.log.push(Fact::Reseeded);
        }
        self.tracker = match (boot, state) {
            (Boot::Resume(damage), Some(state)) => {
                let state = self.damaged(state, damage);
                Tracker::resume(self.rules, self.schedule(), state)
            }
            (Boot::ColdEngine, Some(state)) => Tracker::resume(self.rules, self.schedule(), state),
            _ => Tracker::new(self.rules, self.schedule()),
        };
        self.report_step_since_last_frame();
    }

    fn damaged(&self, mut state: SavedState, damage: Damage) -> SavedState {
        match damage {
            Damage::None => {}
            Damage::LastFrame(time) => state.last_frame = Some(time),
            Damage::LastSighting(time) => state.last_sighting = Some(time),
            Damage::LastFrameMoved => {
                state.last_frame = state
                    .last_frame
                    .map(|last| last + self.setup.tick * 16.0)
                    .or(Some(self.setup.origin));
            }
            Damage::LastSightingMoved => {
                state.last_sighting = Some(self.setup.origin + self.setup.tick * 4096.0);
            }
            Damage::UnknownCauses => state.pending <<= 8,
            Damage::OtherSchedule => state.schedule[2] ^= 1,
            Damage::CausesCleared => {
                if !self.duties.keep(Duty::ProtectSavedCauses) {
                    state.pending = 0;
                }
            }
        }
        state
    }
}

fn newest<T: Copy>(saves: &[T], older: bool) -> Option<T> {
    saves.get(index_of_newest(saves.len(), older)).copied()
}

/// The newest save, or the one before it when there is one.
fn index_of_newest(len: usize, older: bool) -> usize {
    len.saturating_sub(if older && len > 1 { 2 } else { 1 })
}

/// Seconds on the model clock of a clock reading in ticks.
#[allow(clippy::cast_precision_loss)] // Readings are small.
fn seconds(setup: &Setup, reading: Ticks) -> f64 {
    setup.origin + (reading as f64) * setup.tick
}

#[allow(clippy::cast_precision_loss)] // Gaps and tolerances are a few ticks.
fn declare(setup: &Setup, origin: Ticks) -> Schedule {
    let period = setup.tick * PERIOD as f64;
    let start = seconds(setup, origin);
    let built = match setup.mode {
        Mode::Cadence(width) => return Schedule::Cadence(cadence(setup, origin, width)),
        Mode::Frames(None) => MaxGap::frames(start, period),
        Mode::Frames(Some(gap)) => MaxGap::frames_with_gap(start, period, gap as f64 * setup.tick),
        Mode::Reported(gap) => MaxGap::reported(start, gap as f64 * setup.tick),
    };
    Schedule::MaxGap(built.expect("the generator declares schedules that can be built"))
}

#[allow(clippy::cast_precision_loss)] // A period and a tolerance are a few ticks.
fn cadence(setup: &Setup, origin: Ticks, width: Width) -> Cadence {
    let tolerance = match width {
        Width::Quarter => Tolerance::Quarter,
        Width::Half => Tolerance::Half,
        Width::Ticks(ticks) => Tolerance::Seconds(ticks as f64 * setup.tick),
    };
    let period = setup.tick * PERIOD as f64;
    let horizon = setup.origin + 1e6 * period;
    Cadence::new(seconds(setup, origin), period, tolerance, horizon)
        .expect("the generator declares schedules that can be built")
}
