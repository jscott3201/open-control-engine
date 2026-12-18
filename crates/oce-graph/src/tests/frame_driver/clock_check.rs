//! The frame driver and the checked candidate evaluate with the driver's clock, so a state whose
//! previous-time words disagree with the previous accepted time trips the debug check of
//! `oce_blocks`' classes (issue #1164). These tests hold both paths to it: if either evaluated
//! without the clock, or the evaluator dropped the step, they would stop panicking.
//!
//! The rig's first block is a `CDL.Reals.LimitSlewRate`, whose second state word is its previous
//! time. Debug builds only: a release build carries no check.

#![cfg(debug_assertions)]

use super::*;
use crate::frame::Candidate;

fn slew_rig() -> Rig {
    rig_with("CDL.Reals.LimitSlewRate", &[])
}

fn checked(rig: &mut Rig, candidate: &mut Candidate, time: f64) {
    let _ = candidate.execute(
        &mut FrameDriver {
            model: &rig.model,
            blocks: &rig.blocks,
            schedule: &rig.schedule,
            state: &mut rig.state,
            prev_t: &mut rig.prev_t,
            sequence: &mut rig.sequence,
            tainted: &mut rig.tainted,
            skipped: 0.0,
        },
        time,
        &Frame {
            slots: &rig.slots,
            values: &[real(1.0), real(2.0)],
        },
        ADMIT,
        &NoopDiagnostics,
    );
}

fn reference(rig: &mut Rig, time: f64) {
    let _ = rig.execute(time, &[real(1.0), real(2.0)], ADMIT, &NoopDiagnostics);
}

#[test]
fn a_run_whose_words_agree_with_the_clock_passes_on_both_paths() {
    let mut rig = slew_rig();
    for time in [0.0, 1.0, 1.0, 2.5] {
        reference(&mut rig, time);
    }
    assert_eq!((rig.prev_t, rig.sequence), (Some(2.5), 4));
    let mut rig = slew_rig();
    let mut candidate = Candidate::for_test_emitter(&rig.state, 1, 64);
    for time in [0.0, 1.0, 1.0, 2.5] {
        checked(&mut rig, &mut candidate, time);
    }
    assert_eq!((rig.prev_t, rig.sequence), (Some(2.5), 4));
}

#[test]
#[should_panic(expected = "driver's initial flag disagree")]
fn the_reference_driver_trips_on_set_words_under_an_unset_clock() {
    let mut rig = slew_rig();
    reference(&mut rig, 0.0);
    rig.prev_t = None;
    reference(&mut rig, 1.0);
}

#[test]
#[should_panic(expected = "driver's step disagree")]
fn the_reference_driver_trips_on_words_from_another_previous_time() {
    let mut rig = slew_rig();
    reference(&mut rig, 0.0);
    rig.prev_t = Some(0.5);
    reference(&mut rig, 1.0);
}

#[test]
#[should_panic(expected = "driver's initial flag disagree")]
fn the_checked_candidate_trips_on_set_words_under_an_unset_clock() {
    let mut rig = slew_rig();
    let mut candidate = Candidate::for_test_emitter(&rig.state, 1, 64);
    checked(&mut rig, &mut candidate, 0.0);
    rig.prev_t = None;
    checked(&mut rig, &mut candidate, 1.0);
}

#[test]
#[should_panic(expected = "driver's step disagree")]
fn the_checked_candidate_trips_on_words_from_another_previous_time() {
    let mut rig = slew_rig();
    let mut candidate = Candidate::for_test_emitter(&rig.state, 1, 64);
    checked(&mut rig, &mut candidate, 0.0);
    rig.prev_t = Some(0.5);
    checked(&mut rig, &mut candidate, 1.0);
}
