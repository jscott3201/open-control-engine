//! The clock check of the design note's section 3.5 (`docs/design/frame-cadence.md`): a host finds
//! that its stamping clock lost time by comparing each frame's own reading with a second clock.
//!
//! Besides the helper's own behaviour, this holds the note's claim about the other ways to look,
//! which fail: a seeded simulation runs five of them over the same histories and counts the frames
//! that read true over a silence in which an observation was certainly lost. Its figures are this
//! file's own, not the note's: the note's table came from a simulation that is not in the tree.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use oce_cadence::{Break, Cadence, ClockCheck, Slot};
use rig::Rig;

const SECOND: i128 = 1_000_000_000;
/// A 60 s cadence at the quarter, frames within 5 s of their turn: the allowance stays below
/// `60 / 2 - 2 * 5 = 20` s.
const ALLOWANCE: u64 = 15 * SECOND as u64;

fn minutes() -> Cadence {
    Cadence::new(0.0, 60.0, 3.2e9).unwrap()
}

#[test]
fn the_first_pair_finds_nothing_and_a_steady_clock_never_does() {
    let mut check = ClockCheck::new(ALLOWANCE);
    // The clocks need not share an origin.
    let apart = 1_700_000_000 * SECOND;
    for turn in 0..1_000 {
        let second = turn * 60 * SECOND;
        assert!(!check.lost_time(second + apart, second), "{turn}");
    }
    // Noise within the allowance, in either direction, is not a finding.
    let mut check = ClockCheck::new(ALLOWANCE);
    for noise in [0, 14, -1, 14, 0, -1] {
        assert!(!check.lost_time(noise * SECOND, 0), "{noise}");
    }
}

#[test]
fn a_fall_of_more_than_the_allowance_is_found_once() {
    let mut check = ClockCheck::new(ALLOWANCE);
    assert!(!check.lost_time(0, 0));
    // Exactly the allowance is not a loss; one nanosecond more is.
    assert!(!check.lost_time(-15 * SECOND, 0));
    assert!(check.lost_time(-15 * SECOND - 1, 0));
    // The check starts again from the pair that showed it.
    assert!(!check.lost_time(-15 * SECOND - 1, 60 * SECOND - 60 * SECOND));
    assert!(!check.lost_time(-30 * SECOND, 0));
    assert!(check.lost_time(-31 * SECOND, 0));
    // An allowance of zero finds every fall.
    let mut strict = ClockCheck::new(0);
    assert!(!strict.lost_time(5, 0));
    assert!(strict.lost_time(4, 0));
    assert!(!strict.lost_time(4, 0));
}

#[test]
fn small_losses_add_up_to_a_finding() {
    // Four losses of 5 s, each within the allowance: the largest difference is kept, not the last.
    let mut check = ClockCheck::new(ALLOWANCE);
    let found: Vec<bool> = (0..5)
        .map(|step| check.lost_time(-5 * step * SECOND, 0))
        .collect();
    assert_eq!(found, [false, false, false, false, true]);
}

#[test]
fn readings_that_do_not_fit_are_a_finding_and_never_a_panic() {
    let mut check = ClockCheck::new(ALLOWANCE);
    assert!(!check.lost_time(0, 0));
    // The difference does not fit: a finding, and the check starts from nothing.
    assert!(check.lost_time(i128::MAX, i128::MIN));
    assert!(!check.lost_time(0, 0));
    assert!(check.lost_time(i128::MIN, i128::MAX));
    // The fall does not fit.
    let mut check = ClockCheck::new(u64::MAX);
    assert!(!check.lost_time(i128::MAX, 0));
    assert!(check.lost_time(i128::MIN + 1, 0));
    // A rise that does not fit is no loss.
    assert!(!check.lost_time(i128::MAX, 0));
    assert_eq!(ClockCheck::new(7), ClockCheck::new(7).clone());
}

/// What a host that looks another way does with a pair. Each is one of the note's failing rows.
#[derive(Default)]
struct FellFromLastReported {
    reported: Option<i128>,
}

impl FellFromLastReported {
    /// A loss when the difference fell from the one at the last report, and only then.
    fn lost_time(&mut self, stamping: i128, second: i128) -> bool {
        let difference = stamping - second;
        let reported = *self.reported.get_or_insert(difference);
        let lost = reported - difference > i128::from(ALLOWANCE);
        if lost {
            self.reported = Some(difference);
        }
        lost
    }
}

/// One whole frame stamped with `reading` seconds, after a report when the host found a loss.
fn frame(rig: &mut Rig, reading: i128, lost_time: bool) -> bool {
    if lost_time {
        rig.tracker.report(Break::ClockStep);
    }
    #[allow(clippy::cast_precision_loss)] // A few hundred seconds.
    rig.frame(reading as f64)
}

/// The note's first failing case. The stamping clock gains a minute and loses it again a few
/// frames later, while the frame due at 240 s is dropped. Pairs are (stamping, second) in seconds.
#[test]
fn a_clock_that_gains_and_later_loses_the_same_amount_is_found() {
    let pairs = [(0, 0), (60, 60), (180, 120), (240, 180), (300, 300)];
    // The helper keeps the largest difference, so it sees the minute go.
    let mut check = ClockCheck::new(ALLOWANCE);
    let mut rig = Rig::new(minutes());
    let flags = pairs.map(|(stamping, second)| {
        let lost = check.lost_time(stamping * SECOND, second * SECOND);
        frame(&mut rig, stamping, lost)
    });
    // The gain shows as an empty window. The last frame follows 120 s of silence: false.
    assert_eq!(flags, [true, true, false, true, false]);
    // A host that compares with the difference it last reported sees nothing: the difference is
    // back where it was. The last frame reads true over the dropped one.
    let mut check = FellFromLastReported::default();
    let mut rig = Rig::new(minutes());
    let flags = pairs.map(|(stamping, second)| {
        let lost = check.lost_time(stamping * SECOND, second * SECOND);
        frame(&mut rig, stamping, lost)
    });
    assert_eq!(flags, [true, true, false, true, true]);
}

/// The note's second failing case. The frame due at 120 s is dropped. At 180 s the clock reads a
/// minute too little when the frame takes its reading, and is right again a moment later.
#[test]
fn a_loss_corrected_between_the_reading_and_the_look_is_found() {
    // (the reading's own pair, the pair a moment later), each (stamping, second) in seconds.
    let turns = [
        ((0, 0), (0, 0)),
        ((60, 60), (60, 60)),
        ((120, 180), (180, 180)),
        ((240, 240), (240, 240)),
    ];
    // The helper is given the pair that stamps the frame.
    let mut check = ClockCheck::new(ALLOWANCE);
    let mut rig = Rig::new(minutes());
    let flags = turns.map(|((stamping, second), _)| {
        let lost = check.lost_time(stamping * SECOND, second * SECOND);
        frame(&mut rig, stamping, lost)
    });
    // The frame stamped 120 ran at 180, and the one at 240 follows an empty window of the clock.
    assert_eq!(flags, [true, true, false, false]);
    // A host that looks with a second pair, read after the reading, sees a good clock: the frame
    // stamped 120 reads true, though the observation due at 120 was never made.
    let mut check = ClockCheck::new(ALLOWANCE);
    let mut rig = Rig::new(minutes());
    let flags = turns.map(|((stamping, _), (later, second))| {
        let lost = check.lost_time(later * SECOND, second * SECOND);
        frame(&mut rig, stamping, lost)
    });
    assert_eq!(flags, [true, true, true, false]);
}

/// A small generator, so that every history runs again from its number.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

const TURNS: usize = 8;
/// The moments of a turn at which the clock can step: before the reading, between the reading and
/// a second look, and after the look.
const MOMENTS: usize = 3;
const STEPS: [i64; 14] = [
    -200, -120, -75, -60, -40, -25, -10, 10, 25, 40, 60, 75, 120, 200,
];

/// How a host looks for a loss of time.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Never,
    EarlierThanThePreviousReading,
    FellFromLastReported,
    SecondPairAfterTheReading,
    /// The helper, on the pair that stamps the frame.
    ReadingsOwnPair,
}

const LOOKS: [Look; 5] = [
    Look::Never,
    Look::EarlierThanThePreviousReading,
    Look::FellFromLastReported,
    Look::SecondPairAfterTheReading,
    Look::ReadingsOwnPair,
];

/// One host's state: how it looks, its tracker and its engine's clock.
struct Host {
    look: Look,
    rig: Rig,
    check: ClockCheck,
    fell: FellFromLastReported,
    previous_reading: Option<i64>,
    /// True time of the last frame the engine ran.
    ran_at: Option<i64>,
    reports: u64,
    judged: u64,
    wrongly_true: u64,
}

impl Host {
    fn new(look: Look) -> Self {
        Self {
            look,
            rig: Rig::new(minutes()),
            check: ClockCheck::new(ALLOWANCE),
            fell: FellFromLastReported::default(),
            previous_reading: None,
            ran_at: None,
            reports: 0,
            judged: 0,
            wrongly_true: 0,
        }
    }

    /// One turn at true time `now`: the reading that stamps the frame, and the clock a moment
    /// later, both in seconds on the stamping clock.
    fn turn(&mut self, now: i64, reading: i64, later: i64, nominal: bool) {
        let nanos = |seconds: i64| i128::from(seconds) * SECOND;
        let lost = match self.look {
            Look::Never => false,
            Look::EarlierThanThePreviousReading => self
                .previous_reading
                .is_some_and(|previous| reading < previous),
            Look::FellFromLastReported => self.fell.lost_time(nanos(reading), nanos(now)),
            Look::SecondPairAfterTheReading => self.check.lost_time(nanos(later), nanos(now)),
            Look::ReadingsOwnPair => self.check.lost_time(nanos(reading), nanos(now)),
        };
        self.previous_reading = Some(reading);
        if lost {
            self.reports += 1;
            self.rig.tracker.report(Break::ClockStep);
        }
        #[allow(clippy::cast_precision_loss)] // A few hundred seconds.
        let reading = reading as f64;
        let time = match minutes().locate(reading) {
            Ok(Slot::OnTime { instant, .. }) if nominal => instant,
            _ => reading,
        };
        if nominal && self.rig.last_frame_time == Some(time) {
            return; // A second frame for one instant is not run.
        }
        let before = self.rig.last_frame_time;
        let flag = self.rig.frame(time);
        if self.rig.last_frame_time.map(f64::to_bits) == before.map(f64::to_bits)
            && before != Some(time)
        {
            return; // The engine refused the frame.
        }
        // More than a period and twice the tolerance of silence: an observation was lost.
        if let Some(ran_at) = self.ran_at {
            self.judged += 1;
            self.wrongly_true += u64::from(flag && now - ran_at > 90);
        }
        self.ran_at = Some(now);
    }
}

/// Runs `histories` histories for each way to look. In each, the stamping clock steps up to four
/// times in eight turns, at any moment of a turn, and some steps are undone soon after. Up to
/// half of the turns after the first are dropped.
fn simulate(histories: u64, steps: bool, nominal: bool) -> Vec<Host> {
    let mut hosts: Vec<Host> = LOOKS.into_iter().map(Host::new).collect();
    for history in 0..histories {
        let mut rng = Rng(history.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ u64::from(nominal));
        let mut stepped = [[0_i64; MOMENTS]; TURNS + 1];
        for _ in 0..rng.below(5) * u64::from(steps) {
            let slot = rng.below((TURNS * MOMENTS) as u64) as usize;
            let by = STEPS[rng.below(STEPS.len() as u64) as usize];
            stepped[slot / MOMENTS][slot % MOMENTS] += by;
            if rng.below(2) == 0 {
                let undone = slot + 1 + rng.below(2) as usize;
                stepped[undone / MOMENTS][undone % MOMENTS] -= by;
            }
        }
        let drop_one_in = 2 + rng.below(4);
        for host in &mut hosts {
            *host = Host {
                reports: host.reports,
                judged: host.judged,
                wrongly_true: host.wrongly_true,
                ..Host::new(host.look)
            };
        }
        let mut offset = 0;
        for (turn, stepped) in stepped.iter().enumerate().take(TURNS) {
            let jitter = rng.below(11) as i64 - 5;
            let now = turn as i64 * 60 + if turn == 0 { 0 } else { jitter };
            let dropped = turn > 0 && rng.below(drop_one_in) == 0;
            offset += stepped[0];
            let reading = now + offset;
            offset += stepped[1];
            let later = now + offset;
            offset += stepped[2];
            if !dropped {
                for host in &mut hosts {
                    host.turn(now, reading, later, nominal);
                }
            }
        }
    }
    hosts
}

#[test]
fn only_the_readings_own_pair_never_reads_true_over_a_lost_observation() {
    for nominal in [false, true] {
        let hosts = simulate(200_000, true, nominal);
        for host in &hosts {
            assert!(host.judged > 400_000, "{:?} {}", host.look, host.judged);
            let found = host.wrongly_true > 0;
            assert_eq!(
                found,
                host.look != Look::ReadingsOwnPair,
                "{:?}, nominal stamps {nominal}: {} of {} wrongly true",
                host.look,
                host.wrongly_true,
                host.judged
            );
        }
    }
}

#[test]
fn no_way_to_look_reports_a_clock_that_keeps_time() {
    for nominal in [false, true] {
        let hosts = simulate(50_000, false, nominal);
        for host in &hosts {
            assert_eq!(host.reports, 0, "{:?}", host.look);
            assert_eq!(host.wrongly_true, 0, "{:?}", host.look);
            assert_eq!(host.judged, hosts[0].judged, "{:?}", host.look);
        }
    }
}
