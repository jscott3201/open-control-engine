//! The host loop of the README on a real engine: the marks come from `Engine::last_frame_time`,
//! every frame runs whatever its flag, and the flag reads false where the loop could not keep the
//! schedule.

use oce_api::{Engine, EngineCheckpoint, Value};
use oce_cadence::{
    Break, Cadence, CadenceError, EngineMarks, FrameContinuity, Reason, Slot, seconds_from_nanos,
};

/// Two Real inputs and their sum. The second input stands in for the continuity input.
const MODEL: &[u8] = include_bytes!("../../../oce-api/tests/fixtures/legacy_frame_add.jsonld");
const SECOND: i128 = 1_000_000_000;

/// What one turn of the loop did.
#[derive(Debug, PartialEq)]
enum Turn {
    /// The frame ran at this time with this flag.
    Ran(f64, bool),
    /// The instant had its frame already.
    SecondFrameForAnInstant,
}

/// A host: its engine, its tracker, and the alarms it raised.
struct Host {
    engine: Engine,
    cadence: Cadence,
    continuity: FrameContinuity,
    alarms: Vec<CadenceError>,
}

impl Host {
    /// A new process: it loads the model, restores `saved` if it has one, and makes a new tracker.
    fn start(cadence: Cadence, saved: Option<&EngineCheckpoint>) -> Self {
        let mut engine = Engine::new();
        let _ = engine.load_cxf(MODEL).unwrap();
        if let Some(saved) = saved {
            engine.restore_checkpoint(saved).unwrap();
        }
        Self {
            engine,
            cadence,
            continuity: FrameContinuity::new(cadence.into()),
            alarms: Vec::new(),
        }
    }

    /// One turn, as the README's loop runs it: the tick was due for instant `due`, and the clock
    /// reads `since_origin` nanoseconds. `polled` is whether the inputs were read.
    fn turn(&mut self, due: u64, since_origin: i128, polled: bool) -> Turn {
        let reading = seconds_from_nanos(since_origin);
        let time = match self.cadence.locate(reading) {
            // On time for the instant this tick serves: stamp the instant.
            Ok(Slot::OnTime { index, instant, .. }) if index == due => instant,
            // In another instant's window, or between two: run at the reading.
            Ok(_) => reading,
            Err(error) => {
                self.alarms.push(error);
                reading
            }
        };
        if self.engine.last_frame_time() == Some(time) {
            return Turn::SecondFrameForAnInstant;
        }
        if !polled {
            self.continuity.report(Break::MissedPoll);
        }
        let marks = EngineMarks::new(self.engine.last_frame_time());
        let (continuous, token) = self.continuity.flag(time, marks);
        let values = [
            Value::Real(1.0),
            Value::Real(f64::from(u8::from(continuous))),
        ];
        let slots = self.engine.frame_slots().unwrap();
        if self.engine.execute_slots(&slots, time, &values).is_ok()
            && let Some(token) = token
        {
            self.continuity.accept(token).unwrap();
        }
        assert_eq!(self.engine.last_frame_time(), Some(time), "the frame ran");
        Turn::Ran(time, continuous)
    }
}

fn minutes() -> Cadence {
    Cadence::new(0.0, 60.0, 3.2e9).unwrap()
}

#[test]
fn frames_on_time_are_stamped_and_read_true() {
    let mut host = Host::start(minutes(), None);
    // Each tick wakes a little late or early.
    let turns: Vec<Turn> = [(0, 400), (1, 61_250), (2, 118_900), (3, 180_001)]
        .into_iter()
        .map(|(due, millis)| host.turn(due, millis * SECOND / 1_000, true))
        .collect();
    let stamped = [0.0, 60.0, 120.0, 180.0].map(|time| Turn::Ran(time, true));
    assert_eq!(turns, stamped);
    assert!(host.alarms.is_empty());
}

#[test]
fn a_second_tick_in_one_window_runs_no_second_frame() {
    let mut host = Host::start(minutes(), None);
    assert_eq!(host.turn(0, 0, true), Turn::Ran(0.0, true));
    assert_eq!(host.turn(1, 58 * SECOND, true), Turn::Ran(60.0, true));
    assert_eq!(
        host.turn(1, 63 * SECOND, true),
        Turn::SecondFrameForAnInstant
    );
    assert_eq!(host.turn(2, 120 * SECOND, true), Turn::Ran(120.0, true));
}

#[test]
fn a_tick_served_late_runs_at_its_reading_and_leaves_the_next_instant_its_frame() {
    // The tick for 120 s is served at 170 s, which is inside the window of 180 s. `locate` gives
    // the nearest window, so the loop compares the index with the instant it serves.
    let mut host = Host::start(minutes(), None);
    let turns = [
        host.turn(0, 0, true),
        host.turn(1, 60 * SECOND, true),
        host.turn(2, 170 * SECOND, true),
        host.turn(3, 180 * SECOND, true),
    ];
    let expected = [
        Turn::Ran(0.0, true),
        Turn::Ran(60.0, true),
        Turn::Ran(170.0, false),
        Turn::Ran(180.0, true),
    ];
    assert_eq!(turns, expected);
    // Late between two windows, the same: one false verdict.
    let mut host = Host::start(minutes(), None);
    host.turn(0, 0, true);
    host.turn(1, 60 * SECOND, true);
    assert_eq!(host.turn(2, 140 * SECOND, true), Turn::Ran(140.0, false));
    assert_eq!(host.turn(3, 180 * SECOND, true), Turn::Ran(180.0, true));
}

#[test]
fn a_frame_on_a_held_value_reads_false_each_time() {
    let mut host = Host::start(minutes(), None);
    let polled = [true, false, false, true];
    let flags: Vec<Turn> = (0..4)
        .map(|due| host.turn(due, i128::from(due) * 60 * SECOND, polled[due as usize]))
        .collect();
    let times = [0.0, 60.0, 120.0, 180.0];
    let expected: Vec<Turn> = (0..4)
        .map(|turn| Turn::Ran(times[turn], polled[turn]))
        .collect();
    assert_eq!(flags, expected);
}

#[test]
fn frames_before_a_start_set_too_late_run_with_the_flag_false_and_an_alarm() {
    // The schedule starts at 600 s, and the loop is running already.
    let cadence = Cadence::new(600.0, 60.0, 3.2e9).unwrap();
    let mut host = Host::start(cadence, None);
    let early = [
        host.turn(0, 480 * SECOND, true),
        host.turn(0, 540 * SECOND, true),
    ];
    assert_eq!(early, [Turn::Ran(480.0, false), Turn::Ran(540.0, false)]);
    assert_eq!(host.alarms, [CadenceError::BeforeStart; 2]);
    // The engine holds a frame the tracker gave no verdict for, so the first frame of the
    // schedule reads false as well. Control never stopped.
    assert_eq!(host.turn(0, 600 * SECOND, true), Turn::Ran(600.0, false));
    assert_eq!(host.turn(1, 660 * SECOND, true), Turn::Ran(660.0, true));
    assert_eq!(host.alarms.len(), 2);
}

#[test]
fn a_new_process_over_a_restored_engine_reads_false_once() {
    let mut host = Host::start(minutes(), None);
    host.turn(0, 0, true);
    host.turn(1, 60 * SECOND, true);
    let saved = host.engine.checkpoint().unwrap();
    // The process dies and comes back in time for the next instant, with a new tracker.
    let mut restarted = Host::start(minutes(), Some(&saved));
    assert_eq!(restarted.engine.last_frame_time(), Some(60.0));
    let marks = EngineMarks::new(restarted.engine.last_frame_time());
    let verdict = FrameContinuity::new(minutes().into())
        .verdict(120.0, marks)
        .unwrap();
    assert_eq!(verdict.reason, Reason::Pending);
    assert!(verdict.breaks.contains(Break::Restore));
    assert_eq!(
        restarted.turn(2, 120 * SECOND, true),
        Turn::Ran(120.0, false)
    );
    assert_eq!(
        restarted.turn(3, 180 * SECOND, true),
        Turn::Ran(180.0, true)
    );
    // An engine that holds no frame has lost nothing: its first frame reads true in its window.
    let mut fresh = Host::start(minutes(), None);
    assert_eq!(fresh.turn(0, SECOND, true), Turn::Ran(0.0, true));
}

#[test]
fn an_engine_restored_under_a_running_tracker_reads_false_without_a_report() {
    let mut host = Host::start(minutes(), None);
    host.turn(0, 0, true);
    let saved = host.engine.checkpoint().unwrap();
    host.turn(1, 60 * SECOND, true);
    host.turn(2, 120 * SECOND, true);
    // The saved state comes back: its last frame time is not the tracker's.
    host.engine.restore_checkpoint(&saved).unwrap();
    assert_eq!(host.turn(3, 180 * SECOND, true), Turn::Ran(180.0, false));
    assert_eq!(host.turn(4, 240 * SECOND, true), Turn::Ran(240.0, true));
}
