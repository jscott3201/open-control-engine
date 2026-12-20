//! Seeded random hosts and histories, inside the premises the note states, and the search that
//! finds a wrong true flag and shrinks it.

use crate::host::{is_missed, run};
use crate::oracle::{Fact, Ticks, judge};
use crate::rules::{Break, Rules};
use crate::script::{
    Beat, Boot, Duties, Fate, Happening, Idle, Mode, PERIOD, RollBack, Script, Setup, Stamp, Timer,
    WhileDown, Width,
};

/// A small seeded generator (`splitmix64`).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// The generator for one numbered sequence of a seed.
    pub fn new(seed: u64, sequence: u64) -> Self {
        let mut rng = Self(seed ^ sequence.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        rng.next();
        rng
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `low..=high`.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        low + i64::try_from(self.next() % u64::try_from(high - low + 1).unwrap()).unwrap()
    }

    fn one_in(&mut self, n: i64) -> bool {
        self.between(1, n) == 1
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        let last = i64::try_from(from.len()).unwrap() - 1;
        from[usize::try_from(self.between(0, last)).unwrap()]
    }
}

/// The declarations a search covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// A cadence at the default tolerance.
    Quarter,
    /// A cadence at half a period.
    Half,
    /// A cadence at a tolerance in seconds, from zero to just below the half.
    Explicit,
    /// Frames as sightings, at the default gap.
    Frames,
    /// Frames as sightings, at a gap the host chose.
    WideFrames,
    Reported,
}

/// How much goes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Jitter only.
    None,
    /// Jitter and dropped observations.
    Drops,
    /// Everything.
    All,
}

/// How a host's phase and jitter stand to what the note asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Premise {
    /// Anywhere inside the bound under which the note says no drop is hidden.
    Kept,
    /// One tick beyond that bound.
    Overstepped,
    /// A well-set host: the declared phase is right, every observation is inside the tolerance
    /// and the input is read at every frame.
    OnTime,
}

/// A host, and the jitter it may have.
pub fn setup(rng: &mut Rng, family: Family, premise: Premise) -> (Setup, Ticks) {
    let stamp = rng.pick(&[Stamp::Reading, Stamp::Nominal]);
    let mut timer = rng.pick(&[Timer::Free, Timer::OwnClock]);
    let mut drift = rng.pick(&[0, 0, -1, 1]);
    let beyond = Ticks::from(premise == Premise::Overstepped);
    let (mode, phase, jitter, any_phase) = match family {
        Family::Quarter => scheduled(rng, Width::Quarter, PERIOD / 4, premise),
        Family::Half => scheduled(rng, Width::Half, PERIOD / 2, premise),
        Family::Explicit => {
            let ticks = rng.between(0, PERIOD / 2 - 1);
            scheduled(rng, Width::Ticks(ticks), ticks, premise)
        }
        Family::Frames => (Mode::Frames(None), 0, rng.between(0, 3 + beyond), true),
        Family::WideFrames => {
            // On time, a gap of exactly one period would be lost to the rounding of two times.
            let on_time = Ticks::from(premise == Premise::OnTime);
            let gap = rng.between(PERIOD + on_time, 2 * PERIOD - 1);
            // A dropped frame must still show: the jitter stays below (2T - gap) / 2.
            let most = ((2 * PERIOD - gap + 1) / 2 - 1).min(3) + beyond;
            let most = if premise == Premise::OnTime {
                most.min((gap - PERIOD - 1) / 2)
            } else {
                most
            };
            let jitter = rng.between(0, most);
            if jitter == most {
                drift = 0; // The drift would use up what is left of the bound.
            }
            (Mode::Frames(Some(gap)), 0, jitter, true)
        }
        Family::Reported => {
            // Sightings a period apart, each up to the jitter early or late.
            // Between two on time, a silence of exactly the gap would be lost to the rounding.
            let least = if premise == Premise::OnTime {
                PERIOD + 7
            } else {
                10
            };
            (
                Mode::Reported(rng.between(least, 60)),
                0,
                rng.between(0, 3),
                true,
            )
        }
    };
    let stamp = if matches!(mode, Mode::Frames(_)) {
        Stamp::Reading
    } else {
        stamp
    };
    if !any_phase {
        // Nothing tells a host of a drift, and at the half no host may depend on a free timer.
        drift = 0;
        if family == Family::Half {
            timer = Timer::OwnClock;
        }
    }
    if premise != Premise::Kept {
        drift = 0;
    }
    let setup = Setup {
        mode,
        stamp,
        timer,
        phase,
        drift,
        any_phase,
        origin: rng.pick(&[0.0, 1.7e9, -4096.0]),
        // Exactly half a period early needs times that `f64` holds exactly.
        tick: if phase - jitter == -PERIOD / 2 {
            rng.pick(&[3.75, 1.0])
        } else {
            rng.pick(&[3.75, 1.0, 0.1 / 16.0, 1.0 / 48.0])
        },
        periods: rng.between(4, 14),
        first: if premise == Premise::OnTime {
            0
        } else {
            rng.pick(&[0, 0, 0, -2])
        },
        numbered: rng.one_in(2),
        rereads: rng.one_in(2) || premise == Premise::OnTime,
    };
    (setup, jitter)
}

/// A phase and a jitter under which the note says no drop is hidden: either their sum stays below
/// `T - J`, or the jitter alone stays below `T/2 - J` and the phase may be anything.
fn scheduled(
    rng: &mut Rng,
    width: Width,
    tolerance: Ticks,
    premise: Premise,
) -> (Mode, Ticks, Ticks, bool) {
    let mode = Mode::Cadence(width);
    if premise == Premise::OnTime {
        // Inside the window also when a rounded time lies a rounding beyond the window's end.
        return (mode, 0, rng.between(0, (tolerance - 1).max(0)), true);
    }
    let beyond = Ticks::from(premise == Premise::Overstepped);
    let any_phase_jitter = PERIOD / 2 - tolerance - 1 + beyond;
    if any_phase_jitter >= 0 && rng.one_in(2) {
        let jitter = rng.between(0, any_phase_jitter);
        return (mode, rng.between(0, PERIOD - 1), jitter, true);
    }
    let most = PERIOD - tolerance - 1 + beyond;
    // The half's windows hold their lower end and not their upper one.
    let least = if width == Width::Half {
        -PERIOD / 2 - beyond
    } else {
        -most
    };
    let jitter = rng.between(0, most.min(PERIOD / 2 - 1));
    let phase = rng.between(least + jitter, most - jitter);
    (mode, phase, jitter, false)
}

/// A history for a host.
pub fn script(rng: &mut Rng, setup: &Setup, jitter: Ticks, trouble: Trouble) -> Script {
    let mut beats: Vec<Beat> = Vec::new();
    for _ in 0..setup.periods + 4 {
        let fate = match trouble {
            Trouble::None => Fate::Runs,
            Trouble::Drops if rng.one_in(6) => Fate::Stalls,
            Trouble::All if rng.one_in(4) => fate(rng),
            Trouble::Drops | Trouble::All => Fate::Runs,
        };
        beats.push(Beat {
            jitter: rng.between(-jitter, jitter),
            fate,
            busy: rng.pick(&[0, 0, 1, 2]),
        });
    }
    let reported = matches!(setup.mode, Mode::Reported(_));
    let mut happenings = Vec::new();
    if reported {
        happenings.push((rng.between(-4, 4), Happening::Resubscribe));
        for _ in 0..rng.between(0, 6) {
            let at = rng.between(0, setup.periods * PERIOD);
            let lost = trouble == Trouble::All && rng.one_in(3);
            happenings.push((
                at,
                rng.pick(&[
                    Happening::Change { lost },
                    Happening::KeepAlive,
                    Happening::KeepAlive,
                    Happening::Reread,
                ]),
            ));
        }
    }
    if trouble == Trouble::All {
        for _ in 0..rng.between(0, 5) {
            let period = rng.between(setup.first, setup.periods - 1) * PERIOD;
            let at = if rng.one_in(2) {
                period + rng.between(0, PERIOD - 1)
            } else {
                period + setup.phase + rng.between(-1, 3) // Around a frame.
            };
            happenings.push((at, happening(rng, reported)));
        }
    }
    // Drawn last, so every other part of a history is what its seed gave before this existed.
    if trouble == Trouble::All && rng.one_in(3) {
        let replace = Happening::Replace {
            declares: !rng.one_in(3),
            seeds: !rng.one_in(4),
        };
        happenings.push((rng.between(0, setup.periods * PERIOD - 1), replace));
    }
    happenings.sort_by_key(|(at, _)| *at);
    Script { beats, happenings }
}

/// How far a clock steps.
fn step(rng: &mut Rng) -> Ticks {
    let small_back = rng.between(-3 * PERIOD, -1);
    let small_forward = rng.between(1, 2 * PERIOD);
    rng.pick(&[-PERIOD, -2 * PERIOD, PERIOD, small_back, small_forward])
}

fn fate(rng: &mut Rng) -> Fate {
    let inside = step(rng);
    rng.pick(&[
        Fate::Stalls,
        Fate::Stalls,
        Fate::Stalls,
        Fate::PollFails,
        Fate::PollFails,
        Fate::BadReading(f64::NAN),
        Fate::BadReading(f64::INFINITY),
        Fate::BadReading(f64::NEG_INFINITY),
        Fate::BadReading(-1e12),
        Fate::BadReading(1e12),
        Fate::Refused,
        Fate::Retried,
        Fate::BudgetExceeded,
        Fate::AcceptLost,
        Fate::AcceptTwice,
        Fate::OldTokenFirst,
        Fate::AcceptAfterRefusal,
        Fate::RunsWithoutVerdict,
        Fate::RunsAtAnotherTime,
        Fate::RestoredBeforeExecute,
        Fate::ClockStepsInside(inside),
    ])
}

fn happening(rng: &mut Rng, reported: bool) -> Happening {
    let step = step(rng);
    let cause = rng.pick(&[
        Break::MissedPoll,
        Break::LapsedSubscription,
        Break::Restore,
        Break::ClockStep,
        Break::Refused,
        Break::Other,
    ]);
    let older = rng.one_in(3);
    let slip = rng.between(1 - PERIOD, PERIOD - 1);
    let boot = Boot {
        clock: rng.pick(&[WhileDown::Runs, WhileDown::Stops, WhileDown::BootsAtTheSave]),
        restores: !rng.one_in(4),
        declares: rng.one_in(2),
        slip,
    };
    let asleep = rng.pick(&[PERIOD / 4, PERIOD, 3 * PERIOD]);
    let suspend = Happening::Suspend {
        ticks: rng.between(1, asleep),
        clock_stops: rng.one_in(2),
        timer_stops: rng.one_in(2),
    };
    let idle = rng.pick(&[
        Idle::At(f64::NAN),
        Idle::At(f64::INFINITY),
        Idle::BeforeStart,
        Idle::BeforeLast,
        Idle::Now,
    ]);
    let common = [
        Happening::ClockStep(step),
        Happening::ClockStep(step),
        suspend,
        suspend,
        Happening::RollBack {
            older,
            what: rng.pick(&[
                RollBack::Snapshot,
                RollBack::SnapshotAndTracker,
                RollBack::StateWords,
            ]),
        },
        Happening::Crash {
            down: rng.between(1, 3 * PERIOD),
            older,
            boot,
        },
        Happening::Crash {
            down: rng.between(1, PERIOD),
            older,
            boot,
        },
        Happening::TimerRestarts { slip },
        Happening::Reseed {
            declares: rng.one_in(2),
        },
        Happening::Reanchor {
            reported: rng.one_in(2),
        },
        Happening::ExtraFrame,
        Happening::Report(cause),
        Happening::IdleVerdict(idle),
    ];
    let subscription = [
        Happening::BadSighting(f64::NAN),
        Happening::SubscriptionDies,
        Happening::SubscriptionDies,
        Happening::DeathSeen,
        Happening::Resubscribe,
    ];
    match rng.between(0, 9) {
        0..=2 => Happening::Save,
        3..=4 if reported => rng.pick(&subscription),
        _ => rng.pick(&common),
    }
}

/// A flag that read true although something was lost.
#[derive(Clone, Debug)]
pub struct WrongTrue {
    pub sequence: u64,
    pub setup: Setup,
    pub script: Script,
    pub log: Vec<Fact>,
    /// The log position of the frame.
    pub frame: usize,
}

/// What a search counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Count {
    pub sequences: u64,
    pub frames: u64,
    /// Frames that read false.
    pub read_false: u64,
    /// Frames before which something was lost.
    pub lost: u64,
    /// Frames that read false although nothing was lost.
    pub needless: u64,
}

impl Count {
    /// Frames that read true.
    pub fn read_true(&self) -> u64 {
        self.frames - self.read_false
    }
}

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        #[allow(clippy::cast_precision_loss)] // A percentage.
        let share = |part: u64| 100.0 * part as f64 / self.frames as f64;
        write!(
            f,
            "{} sequences, {} frames, {:.2}% after a loss, {:.2}% false, {:.2}% needlessly ({})",
            self.sequences,
            self.frames,
            share(self.lost),
            share(self.read_false),
            share(self.needless),
            self.needless,
        )
    }
}

/// What one search runs.
#[derive(Clone, Copy, Debug)]
pub struct Search {
    pub family: Family,
    pub trouble: Trouble,
    pub rules: Rules,
    pub duties: Duties,
    pub premise: Premise,
    pub seed: u64,
    /// The first sequence of the seed, and how many.
    pub from: u64,
    pub sequences: u64,
}

impl Search {
    /// The whole note under every duty, from the first sequence of seed 1.
    pub fn new(family: Family, trouble: Trouble, sequences: u64) -> Self {
        Self {
            family,
            trouble,
            rules: Rules::NOTE,
            duties: Duties::KEPT,
            premise: Premise::Kept,
            seed: 1,
            from: 0,
            sequences,
        }
    }

    /// Runs the sequences until a flag reads true wrongly.
    pub fn run(&self) -> Result<Count, Box<WrongTrue>> {
        let mut count = Count::default();
        for sequence in self.from..self.from + self.sequences {
            let mut rng = Rng::new(self.seed, sequence);
            let (setup, jitter) = setup(&mut rng, self.family, self.premise);
            let mut script = script(&mut rng, &setup, jitter, self.trouble);
            if self.premise == Premise::OnTime && !matches!(setup.mode, Mode::Cadence(_)) {
                // A maximum gap starts at its first frame.
                script.beats[0].jitter = 0;
            }
            let log = run(&setup, &script, self.rules, self.duties);
            count.sequences += 1;
            for (frame, flag, loss) in judge(&log, PERIOD) {
                let missed = is_missed(&setup, &loss);
                if flag && missed {
                    let found = WrongTrue {
                        sequence,
                        setup,
                        script,
                        log,
                        frame,
                    };
                    return Err(Box::new(self.shrink(found)));
                }
                count.frames += 1;
                count.read_false += u64::from(!flag);
                count.lost += u64::from(missed);
                count.needless += u64::from(!flag && !missed);
            }
        }
        Ok(count)
    }

    /// Takes away everything the wrong flag does not need.
    fn shrink(&self, mut found: WrongTrue) -> WrongTrue {
        loop {
            let smaller = smaller(&found).into_iter().find_map(|(setup, script)| {
                let log = run(&setup, &script, self.rules, self.duties);
                let frame = judge(&log, PERIOD)
                    .into_iter()
                    .find(|(_, flag, loss)| *flag && is_missed(&setup, loss))?
                    .0;
                Some(WrongTrue {
                    sequence: found.sequence,
                    setup,
                    script,
                    log,
                    frame,
                })
            });
            match smaller {
                Some(next) => found = next,
                None => return found,
            }
        }
    }
}

/// Every history one step simpler than this one.
fn smaller(found: &WrongTrue) -> Vec<(Setup, Script)> {
    let mut all = Vec::new();
    let setup = found.setup;
    let script = &found.script;
    if setup.periods > 1 {
        let shorter = Setup {
            periods: setup.periods - 1,
            ..setup
        };
        all.push((shorter, script.clone()));
    }
    for (plainer, changed) in [
        (Setup { first: 0, ..setup }, setup.first != 0),
        (
            Setup {
                rereads: false,
                ..setup
            },
            setup.rereads,
        ),
        (
            Setup {
                origin: 0.0,
                ..setup
            },
            setup.origin != 0.0,
        ),
        (
            Setup {
                tick: 3.75,
                ..setup
            },
            setup.tick != 3.75,
        ),
        (Setup { phase: 0, ..setup }, setup.phase != 0),
        (Setup { drift: 0, ..setup }, setup.drift != 0),
        (
            Setup {
                stamp: Stamp::Reading,
                ..setup
            },
            setup.stamp != Stamp::Reading,
        ),
    ] {
        if changed {
            all.push((plainer, script.clone()));
        }
    }
    for index in 0..script.happenings.len() {
        let mut fewer = script.clone();
        fewer.happenings.remove(index);
        all.push((setup, fewer));
    }
    for index in 0..script.beats.len() {
        let beat = script.beats[index];
        for plainer in [
            Beat {
                fate: Fate::Runs,
                ..beat
            },
            Beat { jitter: 0, ..beat },
            Beat { busy: 0, ..beat },
        ] {
            if plainer != beat && !same_beat(plainer, beat) {
                let mut simpler = script.clone();
                simpler.beats[index] = plainer;
                all.push((setup, simpler));
            }
        }
    }
    all
}

/// Equality that also holds for a reading that is not a number.
fn same_beat(a: Beat, b: Beat) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

impl std::fmt::Display for WrongTrue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let setup = &self.setup;
        writeln!(f, "sequence {}: {setup:?}", self.sequence)?;
        for (index, beat) in self.script.beats.iter().enumerate() {
            if !same_beat(*beat, Beat::PLAIN) && (index as i64) < setup.periods + 3 {
                writeln!(f, "  observation {index}: {beat:?}")?;
            }
        }
        for (at, happening) in &self.script.happenings {
            writeln!(f, "  at {at}: {happening:?}")?;
        }
        writeln!(f, "  what happened (a period is {PERIOD} ticks):")?;
        for (position, fact) in self.log.iter().enumerate().take(self.frame + 1) {
            let mark = if position == self.frame {
                "  <-- true, wrongly"
            } else {
                ""
            };
            writeln!(f, "    {position}: {fact:?}{mark}")?;
        }
        Ok(())
    }
}
