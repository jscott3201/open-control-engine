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

/// The tracker of the frames that stands beside those of the inputs: the time of each accepted frame
/// is a sighting. Returns the flags.
fn tracked_frames(rig: &mut Rig, times: &[f64]) -> Vec<bool> {
    let mut flags = Vec::new();
    for &time in times {
        flags.push(rig.frame(time));
        assert_eq!(rig.last_frame_time, Some(time), "the engine accepts it");
        rig.tracker.sighted(time).unwrap();
    }
    flags
}

#[test]
fn a_tracker_of_the_frames_shows_a_stall_that_the_notifications_hide() {
    let mut input = reported(180.0);
    let mut frames = reported(180.0);
    input.tracker.sighted(0.0).unwrap();
    // The first frame of the new tracker has no accepted frame to be measured from.
    assert!(input.frame(0.0));
    assert_eq!(tracked_frames(&mut frames, &[0.0, 60.0]), [false, true]);
    // The notifications go on every minute. No frame runs from 60 s to 600 s.
    for minute in 1..=10 {
        input.tracker.sighted(60.0 * f64::from(minute)).unwrap();
    }
    // The input's own flag, and that of the frames: false at the first frame and at the next one.
    let after = [600.0, 660.0, 720.0];
    assert!(input.frame(after[0]));
    assert_eq!(tracked_frames(&mut frames, &after), [false, false, true]);
    // Seeded from the tracker that it replaces, a new one has no false first frame.
    let mut seeded = reported_from(780.0, 180.0);
    seeded
        .tracker
        .sighted(frames.tracker.last_sighting().unwrap())
        .unwrap();
    assert_eq!(tracked_frames(&mut seeded, &[780.0, 840.0]), [true; 2]);
}

#[test]
fn a_tracker_of_the_frames_accepts_a_dropped_frame_up_to_the_gap() {
    // The frame due at 120 s is dropped, which leaves 120 s between two accepted frames.
    let mut frames = reported(180.0);
    assert_eq!(
        tracked_frames(&mut frames, &[0.0, 60.0, 180.0, 240.0]),
        [false, true, true, true]
    );
    // Exactly the gap after the last accepted frame, and the next time after that.
    for (time, flag) in [(420.0, true), (420.0_f64.next_up(), false)] {
        let mut frames = reported(180.0);
        assert_eq!(
            tracked_frames(&mut frames, &[0.0, 60.0, 240.0, time])[2..],
            [true, flag]
        );
    }
}

#[test]
fn a_polled_input_shows_a_stall_for_certain_only_where_it_is_polled_for_the_frame() {
    // Frames at 0 s and 200 s under a gap of 180 s. The reading of the second is as old as it says.
    for (age, flag) in [(0.0, false), (19.0, false), (20.0, true), (50.0, true)] {
        let mut polls = reported(180.0);
        assert!(polled(&mut polls, Some(0.0), 0.0));
        assert_eq!(polled(&mut polls, Some(200.0 - age), 200.0), flag, "{age}");
    }
    // A lost poll at the first frame after the stall does not hide it.
    let mut lost = reported(180.0);
    assert!(polled(&mut lost, Some(0.0), 0.0));
    assert!(!polled(&mut lost, None, 200.0));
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
/// 100 s. The next frame reads `frame` seconds. Returns its flag.
fn flag_after_a_loss(gap: f64, lost: i128, frame: i32, seeded: bool) -> bool {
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
    let read = i128::from(frame);
    if check.lost_time(read * SECOND, (read - 100 + lost) * SECOND) {
        rig.tracker.report(Break::ClockStep);
    }
    rig.frame(f64::from(frame))
}

#[test]
fn a_loss_within_the_allowance_is_silence_that_a_maximum_gap_does_not_count() {
    for seeded in [false, true] {
        // 75 s of silence read as 60 s. One second more is found.
        assert!(flag_after_a_loss(60.0, 15, 160, seeded));
        assert!(!flag_after_a_loss(60.0, 16, 160, seeded));
        // Declared smaller by the allowance, the gap ends at a true silence of 60 s: the frame that
        // reads 145 s comes 60 s after the sighting, and the one that reads 146 s comes 61 s after.
        assert!(flag_after_a_loss(45.0, 15, 145, seeded));
        assert!(!flag_after_a_loss(45.0, 15, 146, seeded));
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
    // From its first accepted frame on, it finds one.
    assert!(!seeded.frame(40.0));
    // A frame before the sighting is still found.
    let mut earlier = reported_from(-60.0, 180.0);
    earlier.tracker.sighted(0.0).unwrap();
    let verdict = earlier.verdict(-10.0).unwrap();
    assert!(!verdict.continuous && verdict.breaks.contains(Break::ClockStep));
}
