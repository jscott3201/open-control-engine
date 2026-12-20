//! A simulated host: it has a clock that can step and stop, a timer, an engine, saved state, a
//! subscription, a machine that can be suspended and a process that can die. It drives the
//! tracker as the note's host contract says and writes down what really happened for the oracle.
//!
//! Time passes in whole ticks, [`PERIOD`] to a period. Each duty of the host contract can be
//! neglected ([`Duty`]), so a test can show what the tracker cannot see for itself. What happens
//! to the clock while the process is down the host never learns.

use crate::beside::{self, Token, Tracker};
use crate::oracle::{Fact, Loss, Ticks};
use crate::rules::{Break, Marks, Rules};
use crate::script::{
    Beat, Boot, Duties, Duty, Fate, Happening, Idle, Mode, PERIOD, RollBack, Script, Setup, Stamp,
    Timer, WhileDown, Width,
};
use crate::windows::{Cadence, MAX_FRAME_TIME_MAGNITUDE, MaxGap, Schedule, Slot, Tolerance};

/// The facade's clock, as far as the tracker can see it.
#[derive(Clone, Copy, Debug, Default)]
struct Engine {
    last_frame: Option<f64>,
    reanchors: u64,
}

/// What a save keeps: the engine, the clock reading, and the tracker for a host that neglects to
/// make a new one.
#[derive(Clone)]
struct Save {
    engine: Engine,
    reading: Ticks,
    tracker: Tracker,
}

/// Whether the host's process runs.
#[derive(Clone, Copy)]
enum Process {
    Up,
    /// Suspended since `from` until `until`.
    Asleep {
        from: Ticks,
        until: Ticks,
        clock_stops: bool,
        timer_stops: bool,
    },
    /// Dead since `from` until `until`.
    Down {
        from: Ticks,
        until: Ticks,
        older: bool,
        boot: Boot,
    },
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
    /// The host's clock minus true time.
    offset: Ticks,
    process: Process,
    saves: Vec<Save>,
    /// A loss of time the host has not reported, and the latest sighting before it.
    unreported: bool,
    last_sighting: f64,
    accepting: Option<(Ticks, Token)>,
    held_reported: bool,
    beats: std::slice::Iter<'a, Beat>,
    /// The timer's next observation, and the phase of a free timer.
    next: i64,
    phase: Ticks,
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
        if host.accepting.is_some_and(|(at, _)| at <= now) && host.awake() {
            host.finish();
        }
        match host.process {
            Process::Asleep { until, .. } if until <= now => host.wake(now),
            Process::Down { until, .. } if until <= now => host.start_process(now),
            _ => {}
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
            log: vec![Fact::TakenUp { at: 0 }],
            engine: Engine::default(),
            tracker: Tracker::new(rules, schedule),
            origin: 0,
            offset: 0,
            process: Process::Up,
            saves: Vec::new(),
            unreported: false,
            last_sighting: f64::NEG_INFINITY,
            accepting: None,
            held_reported: false,
            beats: script.beats.iter(),
            next: setup.first,
            phase: setup.phase,
            subscribed: true,
            sent: 0,
            heard: 0,
            holds_value: false,
        }
    }

    fn awake(&self) -> bool {
        matches!(self.process, Process::Up)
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
            if let Some(Slot::OnTime { instant, .. }) = beside::locate(&grid, reading) {
                return instant;
            }
        }
        reading
    }

    // --- the timer --------------------------------------------------------------------------

    /// When the clock that drives the timer reaches observation number `index`.
    fn instant(&self, index: i64) -> Ticks {
        match self.setup.timer {
            Timer::Free => index * PERIOD + self.phase + index.div_euclid(4) * self.setup.drift,
            Timer::OwnClock => index * PERIOD + self.setup.phase,
        }
    }

    /// That clock.
    fn timer_clock(&self, now: Ticks) -> Ticks {
        match self.setup.timer {
            Timer::Free => now,
            Timer::OwnClock => now + self.offset,
        }
    }

    fn tick(&mut self, now: Ticks) {
        if matches!(self.process, Process::Asleep { .. }) {
            return;
        }
        let beat = self.beats.as_slice().first().copied();
        let beat = beat.unwrap_or(Beat::PLAIN);
        if self.timer_clock(now) < self.instant(self.next) + beat.jitter {
            return;
        }
        self.beats.next();
        let due = self.log.len();
        self.due(now, self.next);
        self.next += 1;
        if !self.awake() || beat.fate == Fate::Stalls {
            return;
        }
        // A wrong finite reading is a clock that steps and steps back: before the frame when the
        // reading is early, and after it when the reading is late.
        let wrong = match beat.fate {
            Fate::BadReading(reading) if reading.is_finite() => reading,
            _ => 0.0,
        };
        if wrong < 0.0 {
            self.lost_time(Duty::ReportBackwardSteps);
        }
        self.frame(now, Some(due), beat);
        if wrong > 0.0 {
            self.lost_time(Duty::ReportBackwardSteps);
        }
    }

    /// The instants that went by while the host could not act, the first possible at `from`: each
    /// was an observation it meant to make.
    fn skip_past_instants(&mut self, from: Ticks, now: Ticks) {
        while self.instant(self.next) <= self.timer_clock(now) {
            let at = now - (self.timer_clock(now) - self.instant(self.next));
            self.due(at.max(from), self.next);
            self.next += 1;
        }
    }

    /// The running process sees that its clock has lost time, and that it owes `duty`.
    fn lost_time(&mut self, duty: Duty) {
        if !self.awake() || !self.duties.keep(duty) {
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
        if time.is_finite() {
            self.last_sighting = time;
        }
        let _ = self.tracker.sighted(time);
    }

    fn flag(&mut self, time: f64) -> (bool, Option<Token>) {
        let last = self.engine.last_frame.unwrap_or(f64::NEG_INFINITY);
        self.show_step(time, last.max(self.last_sighting));
        self.tracker.flag(time, self.engine.marks())
    }

    /// The host means to make its observation number `index` now. Before the schedule begins it
    /// makes them for nothing.
    fn due(&mut self, at: Ticks, index: i64) {
        let since_start = match self.setup.timer {
            Timer::Free => self.instant(index) + self.offset - self.origin,
            Timer::OwnClock => index * PERIOD - self.origin,
        };
        let known = match self.setup.timer {
            Timer::Free if !self.setup.any_phase => self.setup.phase,
            _ => 0,
        };
        let scheduled = since_start - known > -PERIOD / 2;
        self.log.push(Fact::Due { at, scheduled });
    }

    fn step_clock(&mut self, now: Ticks, by: Ticks, duty: Duty) {
        self.offset += by;
        if by < 0 {
            self.lost_time(duty);
        }
        match self.setup.timer {
            // The timer's next tick is the first its clock has not reached. A forward step never
            // repeats an instant; a backward one does.
            Timer::OwnClock if by > 0 => self.skip_past_instants(now, now),
            Timer::OwnClock => {
                let clock = self.timer_clock(now) - self.setup.phase;
                self.next = clock.div_euclid(PERIOD) + 1;
            }
            Timer::Free if self.awake() && !self.setup.any_phase => self.phase_moved(now),
            Timer::Free => {}
        }
    }

    /// A free timer starts at another phase. Its first tick is still to come.
    fn restart_timer(&mut self, now: Ticks, slip: Ticks) {
        self.phase += slip;
        while self.instant(self.next) <= now {
            self.next += 1;
        }
    }

    /// A free timer no longer ticks at the declared instants.
    fn phase_moved(&mut self, now: Ticks) {
        if self.duties.keep(Duty::DeclareAgain) {
            self.take_up(now, true);
        }
    }

    fn schedule(&self) -> Schedule {
        declare(self.setup, self.origin)
    }

    /// Makes a tracker for the engine as it stands. A new declaration begins at the timer's next
    /// tick, as it now reads.
    fn take_up(&mut self, now: Ticks, declares: bool) {
        if declares {
            self.origin = match self.setup.timer {
                Timer::Free => self.instant(self.next) + self.offset - self.setup.phase,
                Timer::OwnClock => self.next * PERIOD,
            };
        }
        self.tracker = Tracker::new(self.rules, self.schedule());
        self.last_sighting = f64::NEG_INFINITY;
        let at = (self.origin - self.offset).max(now);
        self.log.push(Fact::TakenUp { at });
    }

    // --- one frame --------------------------------------------------------------------------

    fn frame(&mut self, now: Ticks, serves: Option<usize>, beat: Beat) {
        self.finish();
        let mut reading = match beat.fate {
            Fate::BadReading(reading) => reading,
            _ => self.reading(now),
        };
        let mut serves = serves;
        let inside = match beat.fate {
            Fate::ClockStepsInside(by) => by,
            _ => 0,
        };
        let looks_after = self.duties.keep(Duty::ReadThenCheck);
        if inside < 0 && looks_after {
            self.step_clock(now, inside, Duty::ReportBackwardSteps);
        } else if inside < 0 {
            // The host has looked already, and sees the loss in its next turn.
            self.step_clock(now, inside, Duty::ReadThenCheck);
        }
        if inside < 0 && (!looks_after || self.duties.keep(Duty::ReadAgain)) {
            // At its new reading the frame is an extra one: the timer may tick there again.
            reading = self.reading(now);
            serves = None;
        }
        self.observe(now, serves, beat, reading);
        if inside < 0 && !looks_after {
            self.lost_time(Duty::ReportBackwardSteps);
        }
        if inside > 0 {
            // The host looks for a loss of time only, so it keeps the reading from before.
            self.step_clock(now, inside, Duty::ReportBackwardSteps);
        }
    }

    fn observe(&mut self, now: Ticks, serves: Option<usize>, beat: Beat, reading: f64) {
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
            // A clock that runs through a suspend is not one that steps in it.
            Happening::ClockStep(_) if matches!(self.process, Process::Asleep { .. }) => {}
            Happening::ClockStep(by) => self.step_clock(now, by, Duty::ReportBackwardSteps),
            Happening::Change { lost } => {
                self.log.push(Fact::Changed);
                self.message(now, true, lost);
            }
            Happening::KeepAlive => self.message(now, false, false),
            Happening::SubscriptionDies => self.subscribed = false,
            _ if self.awake() => self.act(now, happening),
            _ => {}
        }
    }

    /// What only a running host does.
    fn act(&mut self, now: Ticks, happening: Happening) {
        match happening {
            Happening::Suspend {
                ticks,
                clock_stops,
                timer_stops,
            } => {
                self.process = Process::Asleep {
                    from: now,
                    until: now + ticks,
                    clock_stops,
                    timer_stops,
                };
            }
            Happening::TimerRestarts { slip } if self.setup.timer == Timer::Free => {
                self.restart_timer(now, slip);
                self.phase_moved(now);
            }
            Happening::Save => {
                self.log.push(Fact::Saved);
                self.saves.push(Save {
                    engine: self.engine,
                    reading: now + self.offset,
                    tracker: self.tracker.clone(),
                });
            }
            Happening::RollBack { older, what } => {
                self.finish();
                let before = self.engine;
                let words = what == RollBack::StateWords;
                if words && before.last_frame.is_none() || !self.restore(older) {
                    return;
                }
                if words {
                    self.engine = before;
                }
                if what == RollBack::SnapshotAndTracker {
                    self.take_up(now, false);
                } else if self.duties.keep(Duty::ReportRestore) {
                    self.tracker.report(Break::Restore);
                }
            }
            Happening::Reseed { declares } => {
                self.finish();
                self.engine.last_frame = None;
                self.log.push(Fact::Reseeded);
                if self.duties.keep(Duty::NewTracker) {
                    self.take_up(now, declares);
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
                self.process = Process::Down {
                    from: now,
                    until: now + down,
                    older,
                    boot,
                };
                self.subscribed = false;
                self.accepting = None;
                self.log.push(Fact::ProcessDied);
            }
            Happening::ExtraFrame => {
                let frames = matches!(self.setup.mode, Mode::Frames(_));
                if !(frames && self.duties.keep(Duty::NoExtraFrames)) {
                    self.frame(now, None, Beat::PLAIN);
                }
            }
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
            | Happening::TimerRestarts { .. }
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
        if lost || !self.awake() {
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
        let Some(number) = newest(&self.saves, older) else {
            return false;
        };
        self.engine = self.saves[number].engine;
        self.log.push(Fact::Restored(number));
        true
    }

    /// The machine runs again after a suspend.
    fn wake(&mut self, now: Ticks) {
        let Process::Asleep {
            from,
            clock_stops,
            timer_stops,
            ..
        } = self.process
        else {
            return;
        };
        self.process = Process::Up;
        let slept = now - from;
        let own = self.setup.timer == Timer::OwnClock;
        let first = from + self.instant(self.next) - self.timer_clock(from);
        if clock_stops {
            self.offset -= slept;
        }
        if if own { clock_stops } else { timer_stops } {
            // The timer goes on where it stopped: whole periods are lost, and the rest is late.
            for lost in 0..slept / PERIOD {
                self.due(first + lost * PERIOD, self.next);
                self.next += i64::from(!own);
            }
            if !own {
                self.phase += slept % PERIOD;
            }
        } else {
            self.skip_past_instants(from, now);
        }
        if clock_stops {
            self.lost_time(Duty::ReportWakeUp);
        }
        if !own && !self.setup.any_phase {
            self.phase_moved(now);
        }
    }

    /// A new process starts. It knows what is on its disk and in its configuration, and nothing
    /// of what the clock did.
    fn start_process(&mut self, now: Ticks) {
        let Process::Down {
            from, older, boot, ..
        } = self.process
        else {
            return;
        };
        let save = newest(&self.saves, older);
        let lost = match boot.clock {
            WhileDown::Runs => 0,
            WhileDown::Stops => from - now,
            WhileDown::BootsAtTheSave => {
                save.map_or(0, |save| self.saves[save].reading - (now + self.offset))
            }
        };
        if lost != 0 {
            self.step_clock(now, lost, Duty::ReportBackwardSteps);
        }
        if self.setup.timer == Timer::Free {
            self.restart_timer(now, boot.slip);
        }
        self.process = Process::Up;
        self.holds_value = false;
        self.held_reported = false;
        self.unreported = false;
        self.engine = Engine::default();
        let restored = boot.restores && self.restore(older);
        if !restored {
            self.log.push(Fact::Reseeded);
        }
        if let Some(save) = save
            && restored
            && !self.duties.keep(Duty::NewTracker)
        {
            self.tracker = self.saves[save].tracker.clone();
            return;
        }
        let moved = self.setup.timer == Timer::Free && !self.setup.any_phase;
        self.take_up(
            now,
            boot.declares || moved && self.duties.keep(Duty::DeclareAgain),
        );
    }
}

/// The number of the newest save, or of the one before it when there is one.
fn newest(saves: &[Save], older: bool) -> Option<usize> {
    saves
        .len()
        .checked_sub(if older && saves.len() > 1 { 2 } else { 1 })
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
    Cadence::new(seconds(setup, origin), period, horizon)
        .and_then(|quarter| quarter.with_tolerance(tolerance))
        .expect("the generator declares schedules that can be built")
}
