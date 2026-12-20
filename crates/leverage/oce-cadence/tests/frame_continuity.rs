//! The tracker's checks in their order, its tokens, and what a late frame, a long gap and a large
//! clock do to a verdict. The rule itself is held against the reference model in `continuity/`.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use oce_cadence::{
    Break, Cadence, ContinuityError, EngineMarks, FrameContinuity, MaxGap, Reason, Schedule,
    Tolerance,
};
use rig::Rig;

/// A poll each minute from zero, at the quarter.
fn minutes() -> Cadence {
    Cadence::new(0.0, 60.0, 400_000.0).unwrap()
}

fn causes(rig: &mut Rig, time: f64) -> Vec<Break> {
    let verdict = rig.verdict(time).unwrap();
    assert_eq!(verdict.breaks.is_empty(), verdict.reason != Reason::Pending);
    Break::ALL
        .into_iter()
        .filter(|cause| verdict.breaks.contains(*cause))
        .collect()
}

#[test]
fn a_time_that_is_no_number_is_refused_and_moves_nothing() {
    let mut rig = Rig::new(minutes());
    rig.tracker.report(Break::Other);
    for time in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(rig.verdict(time).err(), Some(ContinuityError::NotFinite));
    }
    // The report is still there, and nothing was added to it.
    assert_eq!(causes(&mut rig, 0.0), [Break::Other]);
}

#[test]
fn an_engine_time_that_is_no_number_is_refused_and_pends_a_restore() {
    for wrong in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut rig = Rig::new(minutes());
        let marks = EngineMarks::new(Some(wrong));
        let refused = rig.tracker.verdict(0.0, marks).err();
        assert_eq!(refused, Some(ContinuityError::EngineTime));
        assert_eq!(causes(&mut rig, 0.0), [Break::Restore]);
    }
}

#[test]
fn an_engine_time_that_differs_by_one_bit_pends_a_restore_and_is_adopted() {
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.run(&[0.0, 60.0]), [true, true]);
    // The engine holds the neighbouring number: a frame the tracker gave no verdict for.
    rig.last_frame_time = Some(60.0_f64.next_up());
    assert_eq!(causes(&mut rig, 120.0), [Break::Restore]);
    // Zero and minus zero are different frames too.
    let mut rig = Rig::new(minutes());
    assert!(rig.frame(0.0));
    rig.last_frame_time = Some(-0.0);
    assert_eq!(causes(&mut rig, 60.0), [Break::Restore]);
    // The verdict counts from the engine's frame, not from the tracker's.
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.run(&[0.0, 60.0]), [true, true]);
    rig.last_frame_time = Some(180.0);
    let verdict = rig.verdict(240.0).unwrap();
    assert_eq!((verdict.reason, verdict.missed), (Reason::Pending, 0));
    assert_eq!(rig.verdict(120.0).err(), Some(ContinuityError::Regression));
}

#[test]
fn a_frame_before_the_last_one_is_refused_and_pends_a_clock_step() {
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.run(&[0.0, 60.0]), [true, true]);
    assert_eq!(rig.verdict(30.0).err(), Some(ContinuityError::Regression));
    // The clock is looked at before the range: a time before the start is a step back as well.
    assert_eq!(rig.verdict(-100.0).err(), Some(ContinuityError::Regression));
    assert_eq!(causes(&mut rig, 120.0), [Break::ClockStep]);
    // An equal time is not a step back.
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.run(&[0.0, 60.0, 60.0, 120.0]), [true; 4]);
}

#[test]
fn a_time_outside_the_schedule_is_refused_without_a_cause() {
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.verdict(-15.1).err(), Some(ContinuityError::BeforeStart));
    // The last instant is 399 960 s, and its window is whole.
    let end = 399_975.0;
    assert_eq!(
        rig.verdict(f64::next_up(end)).err(),
        Some(ContinuityError::PastHorizon)
    );
    assert_eq!(rig.verdict(end).unwrap().missed, 6_666);
    assert_eq!(causes(&mut rig, -15.0), []);

    let half = minutes().with_tolerance(Tolerance::Half).unwrap();
    let mut rig = Rig::new(half);
    // At the half the end of the last window belongs to a window that is not in the cadence.
    assert_eq!(
        rig.verdict(399_990.0).err(),
        Some(ContinuityError::PastHorizon)
    );
    assert!(rig.verdict(399_990.0_f64.next_down()).is_ok());

    for max_gap in [
        MaxGap::frames(100.0, 60.0).unwrap(),
        MaxGap::reported(100.0, 900.0).unwrap(),
    ] {
        let mut rig = Rig::new(max_gap);
        let before = rig.verdict(100.0_f64.next_down()).err();
        assert_eq!(before, Some(ContinuityError::BeforeStart));
        let limit = oce_api::MAX_FRAME_TIME_MAGNITUDE;
        let past = rig.verdict(limit.next_up()).err();
        assert_eq!(past, Some(ContinuityError::PastHorizon));
        assert!(rig.verdict(limit).is_ok());
        assert_eq!(causes(&mut rig, 100.0), []);
    }
}

#[test]
fn a_frame_the_engine_refused_keeps_its_causes_for_the_retry() {
    let mut rig = Rig::new(minutes());
    assert!(rig.frame(0.0));
    rig.tracker.report(Break::MissedPoll);
    let first = rig.verdict(60.0).unwrap();
    assert!(!first.continuous);
    // The engine refuses the frame, so the host does not accept. A cause arrives meanwhile.
    rig.tracker.report(Break::Refused);
    assert_eq!(causes(&mut rig, 60.0), [Break::MissedPoll, Break::Refused]);
}

#[test]
fn a_report_made_while_a_frame_runs_stays_for_the_next_one() {
    let mut rig = Rig::new(minutes());
    let verdict = rig.verdict(0.0).unwrap();
    assert!(verdict.continuous);
    rig.tracker.report(Break::LapsedSubscription);
    rig.execute(0.0);
    rig.tracker.accept(verdict.token).unwrap();
    assert_eq!(causes(&mut rig, 60.0), [Break::LapsedSubscription]);
}

#[test]
fn a_token_is_taken_once_and_only_while_it_is_the_latest() {
    let mut rig = Rig::new(minutes());
    let older = rig.verdict(0.0).unwrap();
    let latest = rig.verdict(0.0).unwrap();
    assert_ne!(older.token, latest.token);
    let stale = Err(ContinuityError::StaleToken);
    assert_eq!(rig.tracker.accept(older.token), stale);
    assert_eq!(rig.tracker.accept(latest.token), Ok(()));
    assert_eq!(rig.tracker.accept(latest.token), stale);
    // A stale token changed nothing: the tracker holds the frame at zero.
    rig.execute(0.0);
    assert!(rig.frame(60.0));
}

#[test]
fn a_host_that_never_accepts_reads_false_for_ever() {
    let mut rig = Rig::new(minutes());
    let mut flags = Vec::new();
    for minute in 0..50 {
        let time = f64::from(minute) * 60.0;
        let verdict = rig.verdict(time).unwrap();
        flags.push(verdict.continuous);
        rig.execute(time);
        if minute > 0 {
            assert_eq!(verdict.reason, Reason::Pending);
            assert!(verdict.breaks.contains(Break::Restore));
        }
    }
    assert!(flags[0] && flags[1..].iter().all(|flag| !flag));
}

#[test]
fn the_total_flag_is_the_verdict_and_false_when_it_is_refused() {
    let mut rig = Rig::new(minutes());
    let mut beside = FrameContinuity::new(minutes().into());
    for time in [0.0, 60.0, f64::NAN, 30.0, 140.0, 180.0, -20.0, 1e9, 240.0] {
        let marks = EngineMarks::new(rig.last_frame_time);
        let verdict = beside.verdict(time, marks);
        let (flag, token) = rig.tracker.flag(time, marks);
        assert_eq!(flag, verdict.is_ok_and(|verdict| verdict.continuous));
        assert_eq!(token, verdict.ok().map(|verdict| verdict.token));
        if let Some(token) = token
            && rig.execute(time)
        {
            rig.tracker.accept(token).unwrap();
            beside.accept(token).unwrap();
        }
    }
}

#[test]
fn one_late_frame_gives_one_false_verdict() {
    // A frame due at 120 runs late: between two windows, or inside the next instant's window.
    // Either way the window of 120 is empty, and the margin says where the frame lies.
    for (late, margin) in [(140.0, -5.0), (170.0, 5.0)] {
        let mut rig = Rig::new(minutes());
        assert_eq!(rig.run(&[0.0, 60.0]), [true, true]);
        let verdict = rig.verdict(late).unwrap();
        assert_eq!((verdict.reason, verdict.missed), (Reason::Missed, 1));
        assert_eq!(verdict.margin, margin, "{late}");
        rig.execute(late);
        rig.tracker.accept(verdict.token).unwrap();
        // The frame on the next instant reads true: the late one was accepted.
        assert!(rig.frame(180.0), "{late}");
        let mut rig = Rig::new(minutes());
        assert_eq!(
            rig.run(&[0.0, 60.0, late, 180.0]),
            [true, true, false, true]
        );
    }
}

#[test]
fn a_late_frame_left_unaccepted_makes_the_next_one_read_false_with_a_restore() {
    let mut rig = Rig::new(minutes());
    assert_eq!(rig.run(&[0.0, 60.0]), [true, true]);
    assert!(!rig.verdict(140.0).unwrap().continuous);
    rig.execute(140.0);
    // No accept. The engine's time is then one the tracker did not record.
    assert_eq!(causes(&mut rig, 180.0), [Break::Restore]);
    assert!(!rig.frame(180.0));
    assert!(rig.frame(240.0));
}

#[test]
fn a_gap_of_any_length_is_counted_exactly() {
    // A year at a period of one second.
    let seconds = Cadence::new(0.0, 1.0, 1e9).unwrap();
    let mut rig = Rig::new(seconds);
    assert!(rig.frame(0.0));
    let year = 366.0 * 86_400.0;
    let verdict = rig.verdict(year).unwrap();
    assert_eq!(
        (verdict.reason, verdict.missed),
        (Reason::Missed, 31_622_399)
    );
    assert_eq!(verdict.margin, 0.25);
    // 2^40 instants.
    let far = 2.0_f64.powi(40);
    let mut rig = Rig::new(Cadence::new(0.0, 1.0, 2.0 * far).unwrap());
    assert!(rig.frame(0.0));
    let verdict = rig.verdict(far + 0.125).unwrap();
    assert_eq!(
        (verdict.reason, verdict.missed),
        (Reason::Missed, (1 << 40) - 1)
    );
    assert_eq!(verdict.margin, 0.125);
    // A first frame that is late has every window before it against it.
    let mut rig = Rig::new(seconds);
    let verdict = rig.verdict(year + 0.5).unwrap();
    assert_eq!(
        (verdict.reason, verdict.missed),
        (Reason::Missed, 31_622_401)
    );
    assert_eq!(verdict.margin, -0.25);
}

#[test]
fn nominal_stamps_on_a_large_clock_stay_continuous_and_show_every_drop() {
    let third = 1.0 / 3.0;
    for t0 in [1.7e9, 2.0_f64.powi(40)] {
        for period in [0.1, third, 60.0] {
            let cadence = Cadence::new(t0, period, t0 + 2e6 * period)
                .and_then(|quarter| quarter.with_tolerance(Tolerance::Seconds(0.0)))
                .unwrap();
            // A million frames, each on its instant: only the instant itself is on time.
            let mut rig = Rig::new(cadence);
            for index in 0..1_000_000 {
                let time = cadence.instant(index).unwrap();
                let verdict = rig.verdict(time).unwrap();
                assert!(verdict.continuous, "{t0} {period} {index}");
                assert_eq!(verdict.margin, 0.0);
                rig.execute(time);
                rig.tracker.accept(verdict.token).unwrap();
            }
            // Every seventh instant is dropped, and one run of three.
            let mut rig = Rig::new(cadence);
            let mut dropped = 0;
            for index in 0..100_000_u64 {
                if index % 7 == 3 || (50_000..50_003).contains(&index) {
                    dropped += 1;
                    continue;
                }
                let time = cadence.instant(index).unwrap();
                let verdict = rig.verdict(time).unwrap();
                assert_eq!(verdict.missed, dropped, "{t0} {period} {index}");
                assert_eq!(verdict.continuous, dropped == 0);
                rig.execute(time);
                rig.tracker.accept(verdict.token).unwrap();
                dropped = 0;
            }
        }
    }
}

#[test]
fn a_sighting_is_refused_where_frames_are_the_schedule() {
    for schedule in [
        Schedule::Cadence(minutes()),
        Schedule::MaxGap(MaxGap::frames(0.0, 60.0).unwrap()),
    ] {
        let mut tracker = FrameContinuity::new(schedule);
        for time in [0.0, f64::NAN] {
            assert_eq!(tracker.sighted(time), Err(ContinuityError::NotReported));
        }
        // Nothing was pended by the refusal.
        let verdict = tracker.verdict(0.0, EngineMarks::new(None)).unwrap();
        assert!(verdict.continuous && verdict.breaks.is_empty());
    }
}

#[test]
fn every_refusal_says_what_was_wrong() {
    let refusals = [
        ContinuityError::NotFinite,
        ContinuityError::EngineTime,
        ContinuityError::BeforeStart,
        ContinuityError::PastHorizon,
        ContinuityError::Regression,
        ContinuityError::StaleToken,
        ContinuityError::NotReported,
    ];
    let mut texts: Vec<String> = refusals.iter().map(ToString::to_string).collect();
    assert!(texts.iter().all(|text| text.starts_with("the ")));
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), refusals.len());
    let error: &dyn std::error::Error = &ContinuityError::StaleToken;
    assert!(error.source().is_none());
}
