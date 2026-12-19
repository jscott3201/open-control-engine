//! What a simulated host declares, which duties it keeps, and everything that happens to it.

use crate::oracle::Ticks;
use crate::rules::Break;

/// Ticks in one period.
pub const PERIOD: Ticks = 16;

/// One duty of the host contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Duty {
    /// Report every loss of time by the clock, also one since the last frame that a restored
    /// engine holds.
    ReportBackwardSteps,
    /// Report also a loss of time that shows in the next time the tracker is given. The tracker
    /// sees those itself, so a host may neglect this one.
    ReportVisibleSteps,
    /// Report a restore of the engine under a tracker that was not restored with it.
    ReportRestore,
    /// Report a held value before every frame that runs on it, not once.
    ReportEveryHeldValue,
    /// At a tolerance that a phase error defeats, declare the cadence again after a step.
    DeclareAgainAfterStep,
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
    /// Keep the causes in the saved state. Every other damaged field shows by itself.
    ProtectSavedCauses,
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
    /// Intervals that a clock step does not move, such as a monotonic timer.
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

/// How saved state comes back wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    None,
    LastFrame(f64),
    LastSighting(f64),
    /// The last frame time is off by a period: finite, in range and wrong.
    LastFrameMoved,
    /// The last sighting lies far in the future.
    LastSightingMoved,
    /// Another build wrote the causes as bits this one does not define.
    UnknownCauses,
    OtherSchedule,
    /// The pending causes are gone.
    CausesCleared,
}

/// How a process comes back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Boot {
    /// Restore the engine and resume the tracker.
    Resume(Damage),
    /// Restore the engine and start a new tracker.
    NewTracker,
    /// Lose the engine's snapshot but resume the tracker.
    ColdEngine,
    /// Start a new run.
    NewRun,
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
    Save {
        engine: bool,
        state: bool,
    },
    /// Restore the engine in the running process, from the newest save or the one before.
    RollBack {
        older: bool,
        paired: bool,
    },
    Reseed,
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
