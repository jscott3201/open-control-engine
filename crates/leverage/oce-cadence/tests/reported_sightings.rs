//! Reported sightings, and how a host gives a new tracker the time of an input's last sample.
//!
//! A sighting may lie before the schedule's start. That is how a tracker made in a process that
//! kept running starts with what the process knows: the time of the last good sample, moved to
//! the new engine's time. A new process knows nothing of the kind, and reads every input again.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use oce_cadence::{Break, ContinuityError, MaxGap, Reason};
use rig::Rig;

fn reported(start: f64, gap: f64) -> MaxGap {
    MaxGap::reported(start, gap).unwrap()
}

#[test]
fn the_start_is_not_a_sighting() {
    let mut rig = Rig::new(reported(0.0, 900.0));
    let verdict = rig.verdict(0.0).unwrap();
    assert_eq!((verdict.reason, verdict.missed), (Reason::Missed, 0));
    assert_eq!(verdict.margin, f64::NEG_INFINITY);
    assert!(verdict.breaks.is_empty());
}

#[test]
fn a_frame_reads_true_up_to_the_gap_after_the_last_sighting() {
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.sighted(0.0).unwrap();
    assert_eq!(rig.run(&[0.0, 60.0, 900.0]), [true; 3]);
    let late = rig.verdict(900.0_f64.next_up()).unwrap();
    assert_eq!(late.reason, Reason::Missed);
    assert!(late.margin < 0.0 && late.breaks.is_empty());
    // A sighting at the frame's own time vouches for the frame.
    rig.tracker.sighted(960.0).unwrap();
    assert_eq!(rig.verdict(960.0).unwrap().margin, 900.0);
}

#[test]
fn a_sighting_after_a_silence_longer_than_the_gap_pends_a_lapse() {
    // The first sighting is measured from the start.
    for (first, lapsed) in [(900.0, false), (900.5, true)] {
        let mut rig = Rig::new(reported(0.0, 900.0));
        rig.tracker.sighted(first).unwrap();
        let verdict = rig.verdict(first).unwrap();
        assert_eq!(verdict.breaks.contains(Break::LapsedSubscription), lapsed);
        assert_eq!(verdict.continuous, !lapsed);
    }
    // A later one is measured from the one before.
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.sighted(0.0).unwrap();
    assert!(rig.frame(0.0));
    rig.tracker.sighted(901.0).unwrap();
    assert_eq!(rig.run(&[901.0, 960.0]), [false, true]);
}

#[test]
fn a_sighting_before_the_last_one_is_a_clock_step() {
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.sighted(120.0).unwrap();
    rig.tracker.sighted(60.0).unwrap();
    let verdict = rig.verdict(120.0).unwrap();
    assert!(verdict.breaks.contains(Break::ClockStep));
    assert!(!verdict.breaks.contains(Break::LapsedSubscription));
    // The earlier one became the last sighting, so the frame after the false one reads true.
    rig.execute(120.0);
    rig.tracker.accept(verdict.token).unwrap();
    assert!(rig.frame(180.0));
}

#[test]
fn a_sighting_that_is_no_number_is_a_lapse_and_ends_the_last_one() {
    for wrong in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut rig = Rig::new(reported(0.0, 900.0));
        rig.tracker.sighted(0.0).unwrap();
        assert!(rig.frame(0.0));
        assert_eq!(rig.tracker.sighted(wrong), Err(ContinuityError::NotFinite));
        // False until a sighting has come, and for one more frame, which has nothing to measure
        // the silence from.
        assert_eq!(rig.run(&[60.0, 120.0]), [false, false]);
        rig.tracker.sighted(180.0).unwrap();
        assert_eq!(rig.run(&[180.0, 240.0]), [false, true]);
    }
}

#[test]
fn a_reported_clock_step_or_lapse_ends_the_last_sighting_and_other_causes_do_not() {
    for cause in Break::ALL {
        let mut rig = Rig::new(reported(0.0, 900.0));
        rig.tracker.sighted(0.0).unwrap();
        assert!(rig.frame(0.0));
        rig.tracker.report(cause);
        let ends = matches!(cause, Break::ClockStep | Break::LapsedSubscription);
        assert_eq!(rig.run(&[60.0, 120.0]), [false, !ends], "{cause:?}");
    }
}

#[test]
fn a_new_tracker_given_the_last_sample_time_reads_true_at_once() {
    // The last good sample came 240 s before the new engine's time zero.
    let mut seeded = Rig::new(reported(0.0, 900.0));
    seeded.tracker.sighted(-240.0).unwrap();
    let verdict = seeded.verdict(0.0).unwrap();
    assert!(verdict.continuous);
    assert_eq!(verdict.margin, 660.0);
    // The silence is measured from the sample, not from the start.
    assert_eq!(
        seeded.run(&[0.0, 600.0, 660.0, 720.0]),
        [true, true, true, false]
    );
    // A sample older than the gap is no use: the silence since it is too long already.
    let mut stale = Rig::new(reported(0.0, 900.0));
    stale.tracker.sighted(-901.0).unwrap();
    assert!(stale.verdict(0.0).unwrap().breaks.is_empty());
    assert_eq!(stale.verdict(0.0).unwrap().reason, Reason::Missed);
}

#[test]
fn a_seed_later_than_the_first_frame_is_a_clock_step() {
    let mut rig = Rig::new(reported(0.0, 900.0));
    // The host gave its reading, which is later than the stamp of the frame it polled for.
    rig.tracker.sighted(10.0).unwrap();
    let verdict = rig.verdict(0.0).unwrap();
    assert!(verdict.breaks.contains(Break::ClockStep));
    rig.execute(0.0);
    rig.tracker.accept(verdict.token).unwrap();
    // The sighting is gone with it.
    assert_eq!(rig.run(&[60.0, 120.0]), [false, false]);
    // With the frame's own time the first frame reads true.
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.sighted(0.0).unwrap();
    assert_eq!(rig.run(&[0.0, 60.0, 120.0]), [true; 3]);
}

/// A restored engine holds a frame at 600 s. The input's next sample comes at the fourth frame.
fn frames_after_a_restore(
    prepare: impl Fn(&mut Rig),
    after_the_first: impl Fn(&mut Rig),
) -> Vec<bool> {
    let mut rig = Rig::over(reported(660.0, 900.0), Some(600.0));
    prepare(&mut rig);
    let mut flags = vec![rig.frame(660.0)];
    after_the_first(&mut rig);
    flags.extend(rig.run(&[720.0, 780.0]));
    rig.tracker.sighted(840.0).unwrap();
    flags.extend(rig.run(&[840.0, 900.0, 960.0]));
    flags
}

#[test]
fn a_restored_engine_costs_one_false_frame_when_its_tracker_is_seeded_first() {
    let nothing = |_: &mut Rig| {};
    let seed = |rig: &mut Rig| rig.tracker.sighted(600.0).unwrap();
    // The frame after a restore reads false by design, and only that one.
    assert_eq!(
        frames_after_a_restore(seed, nothing),
        [false, true, true, true, true, true]
    );
    // An empty tracker stays false until the input's next sample, and for that frame too.
    assert_eq!(
        frames_after_a_restore(nothing, nothing),
        [false, false, false, false, true, true]
    );
    // The sighting comes before the first verdict. After it, the restore has already ended what
    // the start stood for, so the seed has nothing to be compared with and pends a lapse.
    assert_eq!(
        frames_after_a_restore(nothing, seed),
        [false, false, true, true, true, true]
    );
}

#[test]
fn a_reported_restore_before_the_first_sighting_ends_the_start_too() {
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.report(Break::Restore);
    rig.tracker.sighted(0.0).unwrap();
    let verdict = rig.verdict(0.0).unwrap();
    assert!(verdict.breaks.contains(Break::Restore));
    assert!(verdict.breaks.contains(Break::LapsedSubscription));
    // After a sighting, a restore leaves the sighting alone.
    let mut rig = Rig::new(reported(0.0, 900.0));
    rig.tracker.sighted(0.0).unwrap();
    rig.tracker.report(Break::Restore);
    assert_eq!(rig.run(&[0.0, 60.0]), [false, true]);
}

/// A host with two change-of-value inputs, each heard every fifth frame, that starts a new engine
/// and new trackers after every false verdict. One poll fails at frame 8. Returns the flags.
fn replace_on_every_false_verdict(seed_new_trackers: bool) -> Vec<bool> {
    const HEARD_AT: [usize; 2] = [0, 2];
    let new_trackers = || [(); 2].map(|()| Rig::new(reported(0.0, 900.0)));
    let mut inputs = new_trackers();
    // The frame at which the running engine's time is zero, and each input's last sample.
    let mut began = 0;
    let mut sampled: [Option<usize>; 2] = [None, None];
    let mut flags = Vec::new();
    for frame in 0..200_usize {
        let time = 60.0 * (frame - began) as f64;
        for (input, rig) in inputs.iter_mut().enumerate() {
            if frame % 5 == HEARD_AT[input] || frame == 0 {
                sampled[input] = Some(frame);
                rig.tracker.sighted(time).unwrap();
            }
            if frame == 8 {
                rig.tracker.report(Break::MissedPoll);
            }
        }
        // Every tracker runs its frame; the host supplies the conjunction.
        let each: Vec<bool> = inputs.iter_mut().map(|rig| rig.frame(time)).collect();
        let flag = each.iter().all(|flag| *flag);
        flags.push(flag);
        if !flag {
            // A fresh engine for the next frame, whose time starts at zero again.
            began = frame + 1;
            inputs = new_trackers();
            if seed_new_trackers {
                for (input, rig) in inputs.iter_mut().enumerate() {
                    let ago = (began - sampled[input].unwrap()) as f64;
                    rig.tracker.sighted(-60.0 * ago).unwrap();
                }
            }
        }
    }
    flags
}

#[test]
fn a_host_that_replaces_its_trackers_recovers_only_when_it_seeds_them() {
    // Empty new trackers never read true together: the two inputs are never heard at one frame.
    let empty = replace_on_every_false_verdict(false);
    assert!(empty[..8].iter().all(|flag| *flag));
    assert!(empty[8..].iter().all(|flag| !flag));
    // Given the last sample times, the new trackers read true at their first frame.
    let seeded = replace_on_every_false_verdict(true);
    let false_frames: Vec<usize> = (0..seeded.len()).filter(|&frame| !seeded[frame]).collect();
    assert_eq!(false_frames, [8]);
}
