//! What the horizon bounds. It bounds instants: the last one is the largest at or before it, the
//! window around that instant is whole, and nothing after that window is in the cadence. So a host
//! that stamps a frame as the README says never hands the engine a time before the one it gave
//! last.

use oce_api::{Engine, Value};
use oce_cadence::CadenceError::PastHorizon;
use oce_cadence::{Cadence, Slot, Tolerance};

/// Two Real inputs and their sum.
const MODEL: &[u8] = include_bytes!("../../../oce-api/tests/fixtures/legacy_frame_add.jsonld");

/// The time a host gives the frame of a reading: the instant when it is on time, else the reading.
fn frame_time(cadence: &Cadence, reading: f64) -> f64 {
    match cadence.locate(reading) {
        Ok(Slot::OnTime { instant, .. }) => instant,
        Ok(Slot::Between { .. }) | Err(_) => reading,
    }
}

fn on_time(index: u64, instant: f64, margin: f64) -> Slot {
    Slot::OnTime {
        index,
        instant,
        margin,
    }
}

#[test]
fn a_horizon_on_an_instant_takes_it_and_its_whole_window() {
    let cadence = Cadence::new(0.0, 60.0, 120.0).unwrap();
    assert_eq!(cadence.instant(2), Ok(120.0));
    assert_eq!(cadence.instant(3), Err(PastHorizon));
    assert_eq!(cadence.locate(110.0), Ok(on_time(2, 120.0, 5.0)));
    // A late reading of the last instant is past the horizon and still on time.
    assert_eq!(cadence.locate(134.0), Ok(on_time(2, 120.0, 1.0)));
    assert_eq!(cadence.locate(135.0), Ok(on_time(2, 120.0, 0.0)));
    assert_eq!(cadence.locate(135.0_f64.next_up()), Err(PastHorizon));
}

#[test]
fn a_horizon_before_an_instant_leaves_that_instant_and_its_window_out() {
    // The horizon lies in the first half of a window, between two windows, in the second half of
    // the last window, and one unit before an instant.
    for horizon in [110.0, 90.0, 70.0, 120.0_f64.next_down()] {
        let cadence = Cadence::new(0.0, 60.0, horizon).unwrap();
        assert_eq!(cadence.instant(1), Ok(60.0), "{horizon}");
        assert_eq!(cadence.instant(2), Err(PastHorizon), "{horizon}");
        assert_eq!(cadence.locate(75.0), Ok(on_time(1, 60.0, 0.0)), "{horizon}");
        // Before the horizon, and past the last window all the same.
        for time in [75.0_f64.next_up(), 80.0, 104.0, 105.0, 110.0, 120.0] {
            assert_eq!(cadence.locate(time), Err(PastHorizon), "{horizon} {time}");
        }
    }
}

#[test]
fn at_the_half_the_end_of_the_last_window_is_past_the_horizon() {
    for horizon in [120.0, 130.0, 150.0, 179.0] {
        let cadence = Cadence::new(0.0, 60.0, horizon)
            .and_then(|cadence| cadence.with_tolerance(Tolerance::Half))
            .unwrap();
        let end = 150.0_f64;
        let inside = cadence.locate(end.next_down());
        assert!(
            matches!(inside, Ok(Slot::OnTime { index: 2, instant, .. }) if instant == 120.0),
            "{horizon}: {inside:?}"
        );
        // The shared end belongs to the window of index 3, which is not in the cadence.
        assert_eq!(cadence.locate(end), Err(PastHorizon), "{horizon}");
        assert_eq!(cadence.instant(3), Err(PastHorizon), "{horizon}");
    }
}

#[test]
fn a_cadence_of_one_instant_has_one_whole_window() {
    for (tolerance, end) in [
        (Tolerance::Quarter, 115.0),
        (Tolerance::Half, 130.0_f64.next_down()),
        (Tolerance::Seconds(0.0), 100.0),
    ] {
        let cadence = Cadence::new(100.0, 60.0, 100.0)
            .and_then(|cadence| cadence.with_tolerance(tolerance))
            .unwrap();
        assert_eq!(cadence.instant(0), Ok(100.0));
        assert_eq!(cadence.instant(1), Err(PastHorizon));
        assert!(matches!(
            cadence.locate(end),
            Ok(Slot::OnTime { index: 0, instant, .. }) if instant == 100.0
        ));
        assert_eq!(cadence.locate(end.next_up()), Err(PastHorizon));
    }
}

#[test]
fn no_stamp_depends_on_the_horizon() {
    let century = 100.0 * 366.0 * 86_400.0;
    for (t0, period) in [
        (0.0, 0.1),
        (30.0, 60.0),
        (-7_200.1, 1.0 / 3.0),
        (1.7e9, 0.1),
    ] {
        let near = Cadence::new(t0, period, t0 + 2_000.0 * period).unwrap();
        let far = Cadence::new(t0, period, t0 + century).unwrap();
        for k in 0..2_000 {
            let stamp = near.instant(k).unwrap();
            assert_eq!(far.instant(k).map(f64::to_bits), Ok(stamp.to_bits()));
            for reading in [stamp - 0.2 * period, stamp, stamp + 0.3 * period] {
                assert_eq!(near.locate(reading), far.locate(reading), "{t0} {period}");
            }
        }
    }
}

/// Readings that only move forward give frame times that only move forward, from before the first
/// window to far past the horizon, wherever in a period the horizon lies.
#[test]
fn frame_times_never_step_back_when_readings_do_not() {
    let (mut stamped, mut read) = (0, 0);
    for (t0, period) in [(0.0, 60.0), (-31.0, 0.1), (1.7e9, 1.0 / 3.0), (1.7e9, 60.0)] {
        for sixteenth in 0..=32_u32 {
            let horizon = t0 + period * (4.0 + f64::from(sixteenth) / 16.0);
            let quarter = Cadence::new(t0, period, horizon).unwrap();
            for tolerance in [
                Tolerance::Quarter,
                Tolerance::Half,
                Tolerance::Seconds(0.0),
                Tolerance::Seconds(period * 0.45),
            ] {
                let cadence = quarter.with_tolerance(tolerance).unwrap();
                let mut previous = f64::NEG_INFINITY;
                for step in 0..900_u32 {
                    let reading = t0 + period * (f64::from(step) / 100.0 - 1.0);
                    let time = frame_time(&cadence, reading);
                    assert!(
                        previous <= time,
                        "{cadence:?}: {time} at {reading} after {previous}"
                    );
                    previous = time;
                    if time.to_bits() == reading.to_bits() {
                        read += 1;
                    } else {
                        stamped += 1;
                    }
                }
            }
        }
    }
    assert!(stamped > 50_000 && read > 50_000, "{stamped} {read}");
}

/// The same on an engine, which refuses a time before the last one it accepted.
#[test]
fn the_engine_accepts_every_frame_from_the_last_window_on() {
    for horizon in [110.0, 119.0, 120.0, 130.0] {
        let cadence = Cadence::new(0.0, 60.0, horizon).unwrap();
        let mut engine = Engine::new();
        let _ = engine.load_cxf(MODEL).unwrap();
        let slots = engine.frame_slots().unwrap();
        let mut accepted = Vec::new();
        for reading in [0.4, 61.0, 110.0, 110.5, 115.0, 119.0, 181.0] {
            let time = frame_time(&cadence, reading);
            engine
                .execute_slots(&slots, time, &[Value::Real(1.0), Value::Real(2.0)])
                .unwrap_or_else(|error| panic!("{horizon}: {reading} at {time}: {error}"));
            accepted.push(time);
        }
        let stamped = [0.0, 60.0, 120.0, 120.0, 120.0, 120.0, 181.0];
        let raw = [0.0, 60.0, 110.0, 110.5, 115.0, 119.0, 181.0];
        let expected = if horizon < 120.0 { raw } else { stamped };
        assert_eq!(accepted, expected, "{horizon}");
    }
}
