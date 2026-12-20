//! What the tracker cannot see, as short sequences in seconds: each one reads true although
//! something was lost, under every rule. The note gives each to the host as a duty, and the last
//! lines of each test show the duty kept.

use crate::beside::Tracker;
use crate::reviews::{Rig, frames, minutes, minutes_from, reported};
use crate::rules::{Break, Rules};
use crate::windows::Tolerance;

#[test]
fn a_backward_step_inside_an_outage_is_the_hosts_to_report() {
    let sequence = |report: bool| {
        let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        // The frame due at 120 is lost, and the clock loses a minute meanwhile.
        if report {
            rig.tracker.report(Break::ClockStep);
        }
        rig.frame(120.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}

#[test]
fn a_tracker_kept_over_a_restart_hides_what_happened_meanwhile() {
    // Review 4, M1. The engine and the tracker are saved after the frame at 60, the power is out
    // for three hours, and the machine has no clock that runs on a battery: it boots at its saved
    // time, and nothing tells the host.
    let sequence = |new_tracker: bool| {
        let schedule = minutes(Tolerance::Quarter);
        let mut rig = Rig::new(Rules::NOTE, schedule);
        rig.run(&[0.0, 60.0]);
        let saved = rig.tracker.saved();
        // What the old process learned after the save is gone too.
        rig.tracker.report(Break::LapsedSubscription);
        rig.tracker = if new_tracker {
            Tracker::new(Rules::NOTE, schedule)
        } else {
            saved
        };
        rig.run(&[120.0, 180.0])
    };
    assert_eq!(sequence(false), [true, true]);
    // A new tracker costs one false frame.
    assert_eq!(sequence(true), [false, true]);
}

#[test]
fn a_clock_that_stops_while_the_machine_is_suspended_hides_the_suspend() {
    // Review 4, M2. The machine sleeps for an hour after the frame at 60.
    for schedule in [minutes(Tolerance::Quarter), frames(90.0)] {
        let sequence = |next: f64, report: bool| {
            let mut rig = Rig::new(Rules::NOTE, schedule);
            rig.run(&[0.0, 60.0]);
            if report {
                rig.tracker.report(Break::ClockStep);
            }
            rig.frame(next)
        };
        assert!(sequence(120.0, false));
        assert!(!sequence(120.0, true));
        // A clock that runs through the suspend shows it.
        assert!(!sequence(3_720.0, false));
    }
}

#[test]
fn a_step_beside_the_reading_is_seen_only_by_a_check_after_it() {
    // The clock loses a minute inside the host's loop. Frames at 0 and 60 have run.
    let before = || {
        let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        rig
    };
    // The check comes first and finds nothing; then the clock steps. The frame due at 120 was
    // lost, and the one due at 180 reads 120.
    assert!(before().frame(120.0));
    // The check comes after the reading and finds the step, but the frame keeps the reading of
    // 120 from before it. It uses up the cause. The next is lost, and the one after reads 180.
    let mut kept = before();
    kept.tracker.report(Break::ClockStep);
    assert_eq!(kept.run(&[120.0, 180.0]), [false, true]);
    // The host takes the reading again: 60. The lost frame now shows.
    let mut again = before();
    again.tracker.report(Break::ClockStep);
    assert_eq!(again.run(&[60.0, 180.0]), [false, false]);
}

#[test]
fn a_forward_step_below_the_tolerance_reads_true() {
    // The clock gains ten seconds. No frame is lost, and the engine's elapsed time is ten seconds
    // too long.
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    assert_eq!(rig.run(&[0.0, 60.0, 130.0]), [true; 3]);
}

#[test]
fn a_restore_between_the_marks_and_the_execution_is_never_seen() {
    // Review 3, D. The state saved after the frame at 0 comes back while the frame at 120 is
    // under way, so the state holds frames 0 and 120 and has lost the one at 60.
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    rig.run(&[0.0, 60.0]);
    let (flag, token) = rig.flag(120.0);
    assert!(flag);
    rig.marks.last_frame = Some(0.0);
    rig.marks.last_frame = Some(120.0);
    rig.tracker.accept(token.unwrap()).unwrap();
    assert!(rig.frame(180.0), "nothing shows at a later frame either");
}

#[test]
fn a_restore_to_a_state_with_the_same_last_time_is_the_hosts_to_report() {
    let sequence = |report: bool| {
        let mut rig = Rig::new(Rules::NOTE, frames(90.0));
        rig.run(&[0.0, 60.0]); // The engine is saved here.
        rig.tracker.report(Break::ClockStep); // The clock loses two minutes.
        assert!(!rig.frame(60.0)); // The frame due at 180 reads 60.
        if report {
            rig.tracker.report(Break::Restore); // The saved state comes back.
        }
        rig.frame(120.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}

#[test]
fn a_held_value_is_reported_before_every_frame_that_runs_on_it() {
    let sequence = |every_frame: bool| {
        let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
        rig.frame(0.0);
        rig.tracker.report(Break::MissedPoll);
        assert!(!rig.frame(60.0));
        if every_frame {
            rig.tracker.report(Break::MissedPoll);
        }
        rig.frame(120.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}

#[test]
fn the_accept_of_a_refused_frame_shows_only_when_its_time_is_new() {
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    rig.run(&[0.0, 60.0]);
    // At a new time the engine's mark gives the mistake away.
    let (_, token) = rig.flag(120.0);
    rig.tracker.accept(token.unwrap()).unwrap();
    assert!(!rig.frame(120.0));
    // At an equal time it does not, and the cause is gone.
    rig.tracker.report(Break::Other);
    let (_, token) = rig.flag(120.0);
    rig.tracker.accept(token.unwrap()).unwrap();
    assert!(rig.frame(180.0));
}

#[test]
fn the_verdict_is_taken_again_after_a_reanchor_inside_the_frame() {
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    rig.run(&[0.0, 60.0]);
    let (flag, _) = rig.flag(120.0);
    assert!(flag, "the frame submitted again unchanged would carry this");
    rig.marks.reanchors += 1;
    assert!(!rig.frame(120.0));
    assert!(rig.frame(180.0));
}

#[test]
fn one_tracker_for_two_subscriptions_hides_the_one_that_lapsed() {
    // Review 2, N3. The second subscription dies after the sighting at 0.
    let mut shared = Rig::new(Rules::NOTE, reported(100.0));
    shared.tracker.sighted(0.0).unwrap();
    for minute in [60.0, 120.0, 180.0] {
        shared.tracker.sighted(minute).unwrap(); // Only ever the first one.
        assert!(shared.frame(minute));
    }
    let mut own = Rig::new(Rules::NOTE, reported(100.0));
    own.tracker.sighted(0.0).unwrap();
    assert_eq!(own.run(&[60.0, 120.0, 180.0]), [true, false, false]);
}

#[test]
fn reported_sightings_say_nothing_about_lost_frames() {
    let mut inputs = Rig::new(Rules::NOTE, reported(100.0));
    let mut observed = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    inputs.tracker.sighted(0.0).unwrap();
    assert!(inputs.frame(0.0) && observed.frame(0.0));
    inputs.tracker.sighted(60.0).unwrap();
    inputs.tracker.sighted(120.0).unwrap();
    // The frame at 60 did not run.
    assert!(inputs.frame(120.0));
    assert!(!observed.frame(120.0));
}

#[test]
fn a_step_that_moves_the_phase_of_a_free_timer_is_declared_again() {
    let sequence = |declared_again: bool| {
        let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Half));
        rig.run(&[0.0, 60.0]);
        // The clock gains 30 seconds. The timer does not: its ticks now read 150, 210 and 270.
        if declared_again {
            rig.tracker = Tracker::new(Rules::NOTE, minutes_from(150.0, Tolerance::Half));
        }
        // Two seconds late, dropped, two seconds early. The first reads false either way.
        assert!(!rig.frame(152.0));
        rig.frame(268.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}

#[test]
fn a_restarted_free_timer_hides_a_drop_at_the_half_and_not_at_the_quarter() {
    // Review 4, S1. After a restart the timer ticks at 151, 211, 271 and 331. The frame due at
    // 271 is dropped, and the next is two seconds early.
    let sequence = |start: f64, tolerance| {
        let mut rig = Rig::new(Rules::NOTE, minutes(tolerance));
        rig.run(&[0.0, 60.0]);
        rig.tracker = Tracker::new(Rules::NOTE, minutes_from(start, tolerance));
        rig.run(&[151.0, 211.0, 329.0])
    };
    assert_eq!(sequence(0.0, Tolerance::Half), [false, true, true]);
    assert_eq!(sequence(151.0, Tolerance::Half), [false, true, false]);
    assert_eq!(sequence(0.0, Tolerance::Quarter), [false; 3]);
}

#[test]
fn a_free_timer_drifts_until_the_half_hides_a_drop() {
    // Review 4, S1. A timer 100 ppm slow is half a minute behind after three and a half days, and
    // its ticks are a second early or late.
    let last_flag = |period: f64| {
        let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Half));
        let tick = |minute: i32, jitter: f64| f64::from(minute) * period + jitter;
        for minute in 0..4_984 {
            assert!(rig.frame(tick(minute, 0.0)), "minute {minute}");
        }
        rig.frame(tick(4_984, 1.0));
        rig.frame(tick(4_986, -1.0)) // The one before it is dropped.
    };
    assert!(last_flag(60.006));
    assert!(!last_flag(60.0)); // On the clock that stamps the frames.
}

#[test]
fn an_extra_frame_hides_a_drop_from_a_maximum_gap() {
    // Review 4, S3. The frames due at 120 and 180 are dropped, and one extra frame runs at 150.
    let times = [0.0, 60.0, 150.0, 240.0];
    assert_eq!(Rig::new(Rules::NOTE, frames(90.0)).run(&times), [true; 4]);
    let mut cadence = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    assert_eq!(cadence.run(&times), [true, true, false, false]);
}
