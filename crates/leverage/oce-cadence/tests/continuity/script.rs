//! What a simulated host declares, which duties it keeps, and everything that happens to it.

use crate::oracle::Ticks;
use crate::rules::Break;

/// Ticks in one period.
pub const PERIOD: Ticks = 16;

/// One duty of the host contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Duty {
    /// Make a new tracker for an engine that this process has loaded, restored or seeded, instead
    /// of keeping the old process's.
    NewTracker,
    /// Report every loss of time by the clock that the running process sees.
    ReportBackwardSteps,
    /// Report also a loss of time that shows in the next time the tracker is given. The tracker
    /// sees those itself, so a host may neglect this one.
    ReportVisibleSteps,
    /// Report a clock step on every wake-up, when the clock stops while the machine is suspended.
    ReportWakeUp,
    /// Look at the clock after the frame's reading, not before it.
    ReadThenCheck,
    /// Take the reading again when the clock stepped after it.
    ReadAgain,
    /// Report a restore of the engine under a tracker that lives on.
    ReportRestore,
    /// Report a held value before every frame that runs on it, not once.
    ReportEveryHeldValue,
    /// Declare the cadence again, with a new tracker, when the timer restarted, and at a tolerance
    /// that a phase error defeats also when the clock stepped.
    DeclareAgain,
    /// With frames as sightings, submit no frame beside the scheduled ones.
    NoExtraFrames,
    /// Count a keep-alive only for a value the host holds: none before the first value, and none
    /// after a gap in the numbering until a value arrives.
    WaitForValue,
    /// Count a keep-alive only on a transport that numbers its messages.
    CountOnlyNumberedKeepAlives,
    /// Let nothing touch the engine between the marks and the execution.
    KeepFrameOrder,
    /// Take the marks and the verdict again after a re-anchor inside a frame.
    JudgeAgainAfterReanchor,
    /// Call accept only for a frame the engine accepted.
    AcceptOnlyAccepted,
    /// Give a new tracker a seed only from the last sighting the tracker it replaces still holds,
    /// read after every loss of time the host knows of was reported. A host that neglects this
    /// gives the sample time it kept for itself.
    SeedFromTheTracker,
}

/// Which duties the host keeps.
#[derive(Clone, Copy, Debug)]
pub struct Duties {
    neglected: u32,
}

impl Duties {
    /// All of them.
    pub const KEPT: Self = Self { neglected: 0 };

    /// The same duties without one.
    pub const fn without(self, duty: Duty) -> Self {
        Self {
            neglected: self.neglected | 1 << duty as u8,
        }
    }

    /// Whether the host keeps `duty`.
    pub const fn keep(self, duty: Duty) -> bool {
        self.neglected & 1 << duty as u8 == 0
    }
}

/// What the host declares, in ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Cadence(Width),
    /// Frames are the sightings, with the default gap or one the host chose.
    Frames(Option<Ticks>),
    /// Reported sightings at most this many ticks apart.
    Reported(Ticks),
}

/// A cadence's tolerance, in ticks where explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Quarter,
    Half,
    Ticks(Ticks),
}

/// What time a frame carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// The clock reading.
    Reading,
    /// The nominal instant when the reading is on time, else the reading.
    Nominal,
}

/// What makes the host tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    /// Intervals of its own: a clock step, a restart and its own drift move its phase.
    Free,
    /// The same clock that stamps the frames.
    OwnClock,
}

/// A host and its declaration.
#[derive(Clone, Copy, Debug)]
pub struct Setup {
    pub mode: Mode,
    pub stamp: Stamp,
    pub timer: Timer,
    /// How far the host's ticks really lie from the instants it declares.
    pub phase: Ticks,
    /// How far a free timer's phase drifts in every four periods.
    pub drift: Ticks,
    /// Whether the jitter is small enough that no phase error can hide a drop.
    pub any_phase: bool,
    pub origin: f64,
    pub tick: f64,
    pub periods: i64,
    /// The first observation: negative when the host starts before its schedule does.
    pub first: i64,
    /// The transport numbers its messages.
    pub numbered: bool,
    /// The host reads the input again at each frame.
    pub rereads: bool,
}

/// What happens to one observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    Runs,
    /// Nothing runs.
    Stalls,
    /// The frame runs on a held value.
    PollFails,
    /// The clock gives this reading.
    BadReading(f64),
    /// The engine refuses the frame, and the host gives it up.
    Refused,
    /// The engine refuses the frame once, and the host polls and tries again.
    Retried,
    /// The frame exceeds the event budget: the host re-anchors and submits it again.
    BudgetExceeded,
    AcceptLost,
    AcceptTwice,
    /// The host takes two verdicts and offers the first token before the second.
    OldTokenFirst,
    /// The host calls accept although the engine refused the frame.
    AcceptAfterRefusal,
    RunsWithoutVerdict,
    /// The engine runs the frame a tick later than its verdict.
    RunsAtAnotherTime,
    /// Another task restores the engine between the verdict and the execution.
    RestoredBeforeExecute,
    /// The clock steps inside the host's loop, beside the frame's reading.
    ClockStepsInside(Ticks),
}

/// One observation the host means to make.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub jitter: Ticks,
    pub fate: Fate,
    /// Ticks from the execution to the accept.
    pub busy: Ticks,
}

impl Beat {
    /// On time, and nothing goes wrong.
    pub const PLAIN: Self = Self {
        jitter: 0,
        fate: Fate::Runs,
        busy: 0,
    };
}

/// What the clock does while its machine is down. The host that comes back cannot know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhileDown {
    Runs,
    Stops,
    /// The machine boots at the reading it saved with the engine.
    BootsAtTheSave,
}

/// How a process comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boot {
    pub clock: WhileDown,
    /// Restore the engine's snapshot, or lose it.
    pub restores: bool,
    /// Declare a schedule that begins at the timer's next tick, or the old one.
    pub declares: bool,
    /// How far a free timer's phase moves.
    pub slip: Ticks,
}

/// What a restore in the running process puts back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollBack {
    /// A snapshot, under the old tracker.
    Snapshot,
    /// A snapshot, with a new tracker.
    SnapshotAndTracker,
    /// The blocks' state words, as the firmware entry does once a frame has run. The engine's
    /// last frame time stays, so nothing shows.
    StateWords,
}

/// A verdict the host asks for and does not act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Idle {
    At(f64),
    BeforeStart,
    BeforeLast,
    Now,
}

/// Something that happens beside the timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Happening {
    ClockStep(Ticks),
    /// The machine is suspended, or its virtual machine is paused.
    Suspend {
        ticks: Ticks,
        clock_stops: bool,
        /// A free timer may stop with it. A timer on the stamping clock does as the clock does.
        timer_stops: bool,
    },
    /// A free timer starts again, at another phase.
    TimerRestarts {
        slip: Ticks,
    },
    Save,
    /// Restore the engine in the running process, from the newest save or the one before.
    RollBack {
        older: bool,
        what: RollBack,
    },
    /// Reset the engine to its start values, with or without a new schedule.
    Reseed {
        declares: bool,
    },
    /// The running process puts a new engine in the place of the old one, with new trackers. A
    /// new schedule begins at the timer's next tick, and the new engine counts its time from
    /// there. The host may give the new tracker the time of the input's last sample, moved to
    /// the new engine's time.
    Replace {
        declares: bool,
        seeds: bool,
    },
    Reanchor {
        reported: bool,
    },
    Crash {
        down: Ticks,
        older: bool,
        boot: Boot,
    },
    ExtraFrame,
    Report(Break),
    IdleVerdict(Idle),
    BadSighting(f64),
    /// The source's value changes, and its message may be lost.
    Change {
        lost: bool,
    },
    KeepAlive,
    SubscriptionDies,
    /// The host learns that its subscription is dead.
    DeathSeen,
    Resubscribe,
    Reread,
}

/// Everything that happens to one host.
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub beats: Vec<Beat>,
    /// In time order.
    pub happenings: Vec<(Ticks, Happening)>,
}
