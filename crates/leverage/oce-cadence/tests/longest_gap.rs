//! The recipe for a rule that states the longest gap between readings that it accepts, and what a
//! clock check leaves uncounted under a maximum gap. `docs/host-responsibilities.md`, "Maximum gap,
//! and what a sighting is" and the section after it, say each of these to a host.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use oce_cadence::{Break, ClockCheck, MaxGap, Reason};
use rig::Rig;

const SECOND: i128 = 1_000_000_000;

fn reported(gap: f64) -> Rig {
    reported_from(0.0, gap)
}

fn reported_from(start: f64, gap: f64) -> Rig {
    Rig::new(MaxGap::reported(start, gap).unwrap())
}

/// One frame of a polled input: the reading that it uses is given first, where it is a new one.
fn polled(rig: &mut Rig, reading: Option<f64>, frame: f64) -> bool {
    if let Some(time) = reading {
        rig.tracker.sighted(time).unwrap();
    }
    rig.frame(frame)
}

#[test]
fn a_lost_poll_within_the_longest_gap_keeps_the_flag_unless_it_is_reported() {
    for (reports, flags) in [(false, [true; 4]), (true, [true, true, false, true])] {
        let mut rig = reported(180.0);
        let mut got = Vec::new();
        for (time, answered) in [(0.0, true), (60.0, true), (120.0, false), (180.0, true)] {
            if !answered && reports {
                rig.tracker.report(Break::MissedPoll);
            }
            got.push(polled(&mut rig, answered.then_some(time), time));
        }
        assert_eq!(got, flags, "reported: {reports}");
    }
}

#[test]
fn a_silence_longer_than_the_gap_reads_false_without_a_report() {
    let mut rig = reported(180.0);
    assert!(polled(&mut rig, Some(0.0), 0.0));
    // Every poll from 60 s to 240 s is lost, and the frames run on the last value.
    for (time, flag) in [(60.0, true), (180.0, true), (240.0, false)] {
        assert_eq!(polled(&mut rig, None, time), flag, "{time}");
    }
    assert!(!polled(&mut rig, Some(300.0), 300.0));
    assert!(polled(&mut rig, Some(360.0), 360.0));
}

#[test]
fn a_stall_of_the_frames_shows_at_the_next_reading_that_a_frame_uses() {
    let mut rig = reported(180.0);
    assert!(polled(&mut rig, Some(0.0), 0.0));
    // Polls go on for ten minutes, and no frame uses one of them, so none is given.
    rig.tracker.sighted(600.0).unwrap();
    let verdict = rig.verdict(600.0).unwrap();
    assert_eq!(verdict.reason, Reason::Pending);
    assert!(verdict.breaks.contains(Break::LapsedSubscription));
}

#[test]
fn a_refused_frame_that_is_not_run_again_is_seen_only_when_it_is_reported() {
    for reports in [false, true] {
        let mut rig = reported(90.0);
        assert!(polled(&mut rig, Some(0.0), 0.0));
        // The reading at 60 s is given, and the engine refuses its frame.
        rig.tracker.sighted(60.0).unwrap();
        assert!(rig.verdict(60.0).unwrap().continuous);
        if reports {
            rig.tracker.report(Break::Refused);
        }
        // The engine used readings 120 s apart.
        assert_eq!(polled(&mut rig, Some(120.0), 120.0), !reports);
    }
}

#[test]
fn a_sighting_later_than_the_next_frame_is_a_clock_step_and_waits_for_its_own_frame() {
    // Frames run behind the clock: a notification of 90 s arrives before the frame of 60 s runs.
    let mut on_arrival = reported(180.0);
    on_arrival.tracker.sighted(0.0).unwrap();
    assert!(on_arrival.frame(0.0));
    on_arrival.tracker.sighted(90.0).unwrap();
    let verdict = on_arrival.verdict(60.0).unwrap();
    assert!(!verdict.continuous && verdict.breaks.contains(Break::ClockStep));

    // Given before the first frame at or after its time, it is a sighting like any other.
    for time in [90.0, 120.0] {
        let mut in_order = reported(180.0);
        in_order.tracker.sighted(0.0).unwrap();
        assert_eq!(in_order.run(&[0.0, 60.0]), [true; 2]);
        in_order.tracker.sighted(time).unwrap();
        assert!(in_order.frame(120.0));
        assert_eq!(in_order.tracker.last_sighting(), Some(time));
    }
}

#[test]
fn the_time_of_a_frame_on_a_held_value_hides_a_dead_subscription() {
    // The last notification came at 0 s. Without a re-read the flag falls once the gap is over.
    let mut honest = reported(180.0);
    honest.tracker.sighted(0.0).unwrap();
    assert_eq!(
        honest.run(&[0.0, 60.0, 120.0, 180.0, 240.0]),
        [true, true, true, true, false]
    );
    let mut wrong = reported(180.0);
    for frame in 0..100 {
        let time = 60.0 * f64::from(frame);
        assert!(polled(&mut wrong, Some(time), time));
    }
}

#[test]
fn sightings_that_come_while_the_frames_stall_do_not_show_the_stall() {
    // Notifications and re-reads go on every minute. No frame runs from 0 s to 600 s.
    let mut rig = reported(180.0);
    rig.tracker.sighted(0.0).unwrap();
    assert!(rig.frame(0.0));
    for minute in 1..=10 {
        rig.tracker.sighted(60.0 * f64::from(minute)).unwrap();
    }
    assert!(rig.frame(600.0));
}

/// A check with an allowance of 15 s, and a clock that loses `lost` seconds after a sighting at
/// 100 s. The next frame reads 160 s. Returns its flag.
fn flag_after_a_loss(gap: f64, lost: i128, seeded: bool) -> bool {
    let mut rig = reported_from(60.0, gap);
    if seeded {
        // The engine was replaced: the old tracker's sighting is all that the new one has.
        rig.tracker.sighted(100.0).unwrap();
    } else {
        rig.tracker.sighted(60.0).unwrap();
        assert!(rig.frame(60.0));
        rig.tracker.sighted(100.0).unwrap();
        assert!(rig.frame(100.0));
    }
    let mut check = ClockCheck::new(15 * SECOND as u64);
    assert!(!check.lost_time(100 * SECOND, 0));
    if check.lost_time(160 * SECOND, (60 + lost) * SECOND) {
        rig.tracker.report(Break::ClockStep);
    }
    rig.frame(160.0)
}

#[test]
fn a_loss_within_the_allowance_is_silence_that_a_maximum_gap_does_not_count() {
    for seeded in [false, true] {
        // 75 s of silence read as 60 s. One second more is found.
        assert!(flag_after_a_loss(60.0, 15, seeded));
        assert!(!flag_after_a_loss(60.0, 16, seeded));
        // Declared smaller by the allowance, the gap holds a rule to its minute.
        assert!(!flag_after_a_loss(45.0, 15, seeded));
    }
}

#[test]
fn a_step_back_is_no_regression_until_the_new_engine_has_run_a_frame() {
    // The sighting is at 0 s, and the clock steps back from after 100 s to 50 s.
    let mut running = reported(180.0);
    running.tracker.sighted(0.0).unwrap();
    assert_eq!(running.run(&[0.0, 100.0]), [true; 2]);
    assert!(!running.frame(50.0));
    // The engine was replaced after that frame, and the new one holds none.
    let mut seeded = reported(180.0);
    seeded.tracker.sighted(0.0).unwrap();
    assert!(seeded.frame(50.0));
    // A frame before the sighting is still found.
    let mut earlier = reported_from(-60.0, 180.0);
    earlier.tracker.sighted(0.0).unwrap();
    assert!(!earlier.frame(-10.0));
}
