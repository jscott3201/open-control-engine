//! What the tracker cannot see, as short sequences in seconds: each one reads true although
//! something was lost, under every rule. The note gives each to the host as a duty, and the last
//! lines of each test show the duty kept.

use crate::reviews::{Rig, frames, minutes, reported};
use crate::rules::{Break, Rules, Tracker};
use crate::windows::{Cadence, Schedule, Tolerance};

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
fn a_backward_step_before_a_restart_counts_again_after_a_re_seed() {
    let sequence = |report: bool| {
        // The old process ran frames at 0 and 60, the clock lost two minutes, and a frame read 0
        // again. The engine saved after that frame needs no report: its last frame is later than
        // the step. Then the host re-seeds it, and the run reaches back across the step.
        let schedule = minutes(Tolerance::Quarter);
        let mut rig = Rig::over(Tracker::new(Rules::NOTE, schedule), Some(0.0));
        rig.marks.last_frame = None;
        if report {
            rig.tracker.report(Break::ClockStep);
        }
        rig.frame(0.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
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
            let moved = Cadence::new(150.0, 60.0, Tolerance::Half, 36_000.0).unwrap();
            let state = rig.tracker.state();
            rig.tracker = Tracker::resume(Rules::NOTE, Schedule::Cadence(moved), state);
        }
        // Two seconds late, dropped, two seconds early. The first reads false either way.
        assert!(!rig.frame(152.0));
        rig.frame(268.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}

#[test]
fn a_cleared_cause_in_the_saved_state_leaves_no_trace() {
    let sequence = |keep: bool| {
        let schedule = minutes(Tolerance::Quarter);
        let mut rig = Rig::new(Rules::NOTE, schedule);
        rig.run(&[0.0, 60.0]);
        rig.tracker.report(Break::Other);
        let mut state = rig.tracker.state();
        if !keep {
            state.pending = 0;
        }
        rig.tracker = Tracker::resume(Rules::NOTE, schedule, state);
        rig.frame(120.0)
    };
    assert!(sequence(false));
    assert!(!sequence(true));
}
