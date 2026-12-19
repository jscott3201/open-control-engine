//! The exact sequences of the three reviews of the note, and those the search found, in seconds.
//!
//! Each one runs twice: without the rule that answers it, where it must read true wrongly, and
//! with every rule, where it must read false.

use crate::rules::{Break, Marks, Refusal, Rule, Rules, SavedState, Token, Tracker, judge_frames};
use crate::windows::{Cadence, MaxGap, Schedule, Tolerance};

/// A minute's cadence from zero, with an hour's horizon.
pub fn minutes(tolerance: Tolerance) -> Schedule {
    every(60.0, tolerance)
}

fn every(period: f64, tolerance: Tolerance) -> Schedule {
    Schedule::Cadence(Cadence::new(0.0, period, tolerance, 36_000.0).unwrap())
}

/// Frames as sightings, a minute apart, at a gap the host chose.
pub fn frames(gap: f64) -> Schedule {
    Schedule::MaxGap(MaxGap::frames_with_gap(0.0, 60.0, gap).unwrap())
}

/// Reported sightings.
pub fn reported(gap: f64) -> Schedule {
    Schedule::MaxGap(MaxGap::reported(0.0, gap).unwrap())
}

/// A tracker beside an engine, with times in seconds.
pub struct Rig {
    pub tracker: Tracker,
    pub marks: Marks,
}

impl Rig {
    /// A new run.
    pub fn new(rules: Rules, schedule: Schedule) -> Self {
        Self::over(Tracker::new(rules, schedule), None)
    }

    /// A tracker over an engine whose state holds a last frame.
    pub fn over(tracker: Tracker, last_frame: Option<f64>) -> Self {
        let marks = Marks {
            last_frame,
            reanchors: 0,
        };
        Self { tracker, marks }
    }

    /// Takes a verdict and does not act on it.
    pub fn flag(&mut self, time: f64) -> (bool, Option<Token>) {
        self.tracker.flag(time, self.marks)
    }

    /// One whole frame: the marks, the verdict, the execution and the accept. Returns the flag.
    pub fn frame(&mut self, time: f64) -> bool {
        let (flag, token) = self.flag(time);
        if self.marks.last_frame.is_none_or(|last| last <= time) {
            self.marks.last_frame = Some(time);
            if let Some(token) = token {
                self.tracker.accept(token).unwrap();
            }
        }
        flag
    }

    /// Several whole frames.
    pub fn run(&mut self, times: &[f64]) -> Vec<bool> {
        times.iter().map(|&time| self.frame(time)).collect()
    }
}

/// `last_flag` must read true without `rules` and false with all of them.
#[track_caller]
fn needs(rules: &[Rule], last_flag: impl Fn(Rules) -> bool) {
    let without = rules
        .iter()
        .fold(Rules::NOTE, |all, &rule| all.without(rule));
    assert!(last_flag(without), "the sequence no longer needs {rules:?}");
    assert!(
        !last_flag(Rules::NOTE),
        "the rules let the sequence read true"
    );
}

/// `last_flag` must also read true under the text the third review read.
#[track_caller]
fn needs_since_review(rules: &[Rule], last_flag: impl Fn(Rules) -> bool) {
    assert!(last_flag(Rules::AS_REVIEWED), "the reviewed text was sound");
    needs(rules, last_flag);
}

fn saved(tracker: &Tracker) -> SavedState {
    tracker.state()
}

// --- review 1 -----------------------------------------------------------------------------------

#[test]
fn a_new_tracker_over_a_restored_engine_reads_false_without_a_report() {
    needs(
        &[Rule::MarksAreCompared, Rule::FirstFrameInFirstWindow],
        |rules| {
            let tracker = Tracker::new(rules, minutes(Tolerance::Quarter));
            Rig::over(tracker, Some(60.0)).frame(180.0)
        },
    );
}

#[test]
fn a_first_frame_after_the_first_window_reads_false() {
    needs(&[Rule::FirstFrameInFirstWindow], |rules| {
        Rig::new(rules, minutes(Tolerance::Quarter)).frame(120.0)
    });
}

#[test]
fn a_frame_before_the_first_window_is_refused() {
    let mut tracker = Tracker::new(Rules::NOTE, minutes(Tolerance::Quarter));
    let marks = Marks {
        last_frame: None,
        reanchors: 0,
    };
    let refused = tracker.verdict(-15.1, marks).unwrap_err();
    assert_eq!(refused, Refusal::BeforeStart);
    assert_eq!(tracker.flag(-15.1, marks), (false, None));
    assert!(tracker.flag(-15.0, marks).0);
}

#[test]
fn a_resume_under_another_period_reads_false() {
    needs(&[Rule::ResumeChecksSchedule], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        assert_eq!(rig.run(&[0.0, 60.0, 120.0]), [true; 3]);
        let state = saved(&rig.tracker);
        // Frames at 180 and 240 are lost, and the new cadence has no instant there.
        let slower = every(180.0, Tolerance::Half);
        Rig::over(Tracker::resume(rules, slower, state), Some(120.0)).frame(269.0)
    });
}

#[test]
fn a_tracker_newer_than_its_engine_reads_false() {
    needs(&[Rule::MarksAreCompared], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0, 120.0]);
        let newer = saved(&rig.tracker);
        // The engine's snapshot was taken after the frame at 60.
        let tracker = Tracker::resume(rules, minutes(Tolerance::Quarter), newer);
        Rig::over(tracker, Some(60.0)).frame(180.0)
    });
}

#[test]
fn a_report_raised_while_the_frame_runs_survives_its_accept() {
    needs(&[Rule::AcceptClearsOnlyConsumed], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        let (_, token) = rig.flag(0.0);
        rig.marks.last_frame = Some(0.0);
        rig.tracker.report(Break::MissedPoll);
        rig.tracker.accept(token.unwrap()).unwrap();
        rig.frame(60.0)
    });
}

#[test]
fn one_frame_never_counts_for_two_instants_at_half_a_period() {
    needs(&[Rule::HalfIsAPartition], |rules| {
        // Instants 60 and 120 each have one observation due. The frame at 90 is missing.
        let mut rig = Rig::new(rules, minutes(Tolerance::Half));
        rig.run(&[0.0, 30.0, 150.0])[2]
    });
}

#[test]
fn a_clock_that_steps_back_pends_a_break() {
    needs(&[Rule::RegressionPends], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        // The clock steps back an hour, and the engine refuses every frame until it catches up.
        assert!(!rig.frame(-3_540.0 + 3_560.0));
        rig.frame(120.0)
    });
}

#[test]
fn a_reanchor_between_frames_reads_false_without_a_report() {
    needs(&[Rule::ReanchorsAreCompared], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        rig.marks.reanchors += 1;
        rig.frame(120.0)
    });
}

#[test]
fn half_a_period_of_phase_error_hides_drops_at_the_half_and_shows_in_the_margin() {
    // The host's ticks lie at 30, 90 and 150, two seconds early or late, and the one at 90 is
    // dropped. The bound the note states is 30 s of phase error and jitter together.
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Half));
    rig.frame(31.0);
    let verdict = rig.tracker.verdict(149.0, rig.marks).unwrap();
    assert!(verdict.continuous);
    assert!(verdict.margin <= 1.0, "{}", verdict.margin);
    // At a quarter no such frame is placed at all.
    let mut quarter = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    assert_eq!(quarter.run(&[31.0, 149.0, 211.0]), [false; 3]);
}

// --- review 2 -----------------------------------------------------------------------------------

#[test]
fn a_lapse_a_sighting_finds_survives_the_accept_of_an_earlier_verdict() {
    needs(&[Rule::AcceptClearsOnlyConsumed], |rules| {
        let mut rig = Rig::new(rules, reported(100.0));
        rig.tracker.sighted(0.0).unwrap();
        let (flag, token) = rig.flag(99.0);
        assert!(flag);
        rig.marks.last_frame = Some(99.0);
        rig.tracker.sighted(101.0).unwrap();
        rig.tracker.accept(token.unwrap()).unwrap();
        rig.frame(150.0)
    });
}

#[test]
fn a_refused_verdict_leaves_a_report_for_the_next_one() {
    needs(&[Rule::RefusedVerdictMovesNothing], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        let (_, token) = rig.flag(0.0);
        rig.marks.last_frame = Some(0.0);
        rig.tracker.report(Break::MissedPoll);
        let early = Marks {
            last_frame: None,
            reanchors: 0,
        };
        assert_eq!(rig.tracker.flag(f64::NAN, early), (false, None));
        rig.tracker.accept(token.unwrap()).unwrap();
        rig.frame(60.0)
    });
}

#[test]
fn a_token_is_used_once_and_only_while_it_is_the_newest() {
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    let (_, old) = rig.flag(0.0);
    let (_, new) = rig.flag(0.0);
    assert_eq!(rig.tracker.accept(old.unwrap()), Err(Refusal::StaleToken));
    assert_eq!(rig.tracker.accept(new.unwrap()), Ok(()));
    assert_eq!(rig.tracker.accept(new.unwrap()), Err(Refusal::StaleToken));
}

#[test]
fn a_saved_field_that_cannot_be_used_pends_a_restore() {
    let schedule = minutes(Tolerance::Quarter);
    let mut rig = Rig::new(Rules::NOTE, schedule);
    rig.run(&[0.0, 60.0]);
    let good = saved(&rig.tracker);
    let resumed = |state| {
        let tracker = Tracker::resume(Rules::NOTE, schedule, state);
        let mut rig = Rig::over(tracker, Some(60.0));
        rig.tracker.verdict(120.0, rig.marks).unwrap()
    };
    assert!(resumed(good).continuous);
    let last_frame = |last_frame| SavedState { last_frame, ..good };
    for bad in [
        last_frame(None),
        last_frame(Some(f64::NAN)),
        last_frame(Some(f64::INFINITY)),
        last_frame(Some(-1e300)),
        last_frame(Some(1e300)),
        last_frame(Some(60.0_f64.next_up())),
        SavedState {
            pending: 1 << 9,
            ..good
        },
        SavedState {
            schedule: [7; 6],
            ..good
        },
    ] {
        let verdict = resumed(bad);
        assert!(!verdict.continuous, "{bad:?}");
        assert!(verdict.breaks.has(Break::Restore), "{bad:?}");
    }
}

#[test]
fn causes_of_another_build_are_not_dropped_in_silence() {
    needs(&[Rule::ResumeChecksFields], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        let state = SavedState {
            pending: 1 << 9,
            ..saved(&rig.tracker)
        };
        let tracker = Tracker::resume(rules, minutes(Tolerance::Quarter), state);
        Rig::over(tracker, Some(60.0)).frame(120.0)
    });
}

#[test]
fn a_saved_cause_stays_pending_until_a_frame_is_accepted() {
    let schedule = minutes(Tolerance::Quarter);
    let mut rig = Rig::new(Rules::NOTE, schedule);
    rig.run(&[0.0, 60.0]);
    rig.tracker.report(Break::Other);
    let reported = saved(&rig.tracker);
    let _ = rig.flag(120.0); // Consumes the cause; no frame runs.
    for state in [reported, saved(&rig.tracker)] {
        let tracker = Tracker::resume(Rules::NOTE, schedule, state);
        assert!(!Rig::over(tracker, Some(60.0)).frame(120.0));
    }
}

// --- review 3 -----------------------------------------------------------------------------------

#[test]
fn an_input_never_sighted_reads_false() {
    // A: start 0, gap 900, a frame every minute, and the input still at its default.
    for time in [0.0, 60.0, 900.0] {
        needs_since_review(&[Rule::StartIsNotASighting], |rules| {
            Rig::new(rules, reported(900.0)).frame(time)
        });
    }
}

#[test]
fn a_resume_without_a_usable_sighting_stays_false_until_one_arrives() {
    // A: the saved sighting is dropped, the first verdict uses up the restore, and the second
    // read true with no sighting since the resume.
    let after_resume = |rules| {
        let mut rig = Rig::new(rules, reported(900.0));
        rig.tracker.sighted(0.0).unwrap();
        rig.frame(0.0);
        let state = SavedState {
            last_sighting: Some(f64::NAN),
            ..saved(&rig.tracker)
        };
        Rig::over(Tracker::resume(rules, reported(900.0), state), Some(0.0))
    };
    needs_since_review(&[Rule::StartIsNotASighting], |rules| {
        after_resume(rules).run(&[60.0, 120.0])[1]
    });
    let mut rig = after_resume(Rules::NOTE);
    assert_eq!(rig.run(&[60.0, 120.0]), [false; 2]);
    rig.tracker.sighted(180.0).unwrap();
    assert_eq!(rig.run(&[180.0, 240.0]), [false, true]);
}

#[test]
fn a_first_frame_late_in_the_gap_reads_false() {
    // A, frames as sightings: `frames(0, 60, 110)` and a first frame at 105.
    needs_since_review(&[Rule::FirstFrameNearStart], |rules| {
        Rig::new(rules, frames(110.0)).frame(105.0)
    });
    // A quarter period of the start is the bound, whatever the gap is.
    assert!(Rig::new(Rules::NOTE, frames(110.0)).frame(15.0));
    assert!(!Rig::new(Rules::NOTE, frames(110.0)).frame(15.1));
}

#[test]
fn a_sighting_after_the_frame_never_vouches_for_a_later_one() {
    // B: a notification at 1000, the clock steps back to 500 and the subscription dies. The
    // frames run at 500 and then at 1020 to 1080, across 521 seconds of silence and more.
    for last in [1_020.0, 1_080.0] {
        needs_since_review(&[Rule::ClockStepDropsSighting], |rules| {
            let mut rig = Rig::new(rules, reported(100.0));
            rig.tracker.sighted(0.0).unwrap();
            rig.tracker.sighted(1_000.0).unwrap();
            rig.run(&[500.0, last])[1]
        });
    }
}

#[test]
fn a_saved_sighting_in_the_future_never_vouches() {
    // B: the maximum gap has no horizon, so the field check cannot refuse it.
    needs_since_review(
        &[Rule::ResumeDropsSighting, Rule::ClockStepDropsSighting],
        |rules| {
            let mut rig = Rig::new(rules, reported(100.0));
            rig.tracker.sighted(0.0).unwrap();
            rig.frame(0.0);
            let state = SavedState {
                last_sighting: Some(1_000.0),
                ..saved(&rig.tracker)
            };
            let tracker = Tracker::resume(rules, reported(100.0), state);
            Rig::over(tracker, Some(0.0)).run(&[500.0, 1_020.0])[1]
        },
    );
}

#[test]
fn the_default_gap_shows_a_drop_that_a_wider_gap_hides() {
    // C: frames at 0 and 66, the next one dropped, then 174.
    let times = [0.0, 66.0, 174.0];
    assert_eq!(
        Rig::new(Rules::AS_REVIEWED, frames(110.0)).run(&times),
        [true; 3]
    );
    let default = Schedule::MaxGap(MaxGap::frames(0.0, 60.0).unwrap());
    assert_eq!(
        Rig::new(Rules::NOTE, default).run(&times),
        [true, true, false]
    );
    // The wider gap is a choice, and what it hides is stated: (2 * 60 - 110) / 2 = 5 seconds.
    assert_eq!(Rig::new(Rules::NOTE, frames(110.0)).run(&times), [true; 3]);
    let steadier = [0.0, 64.9, 175.1];
    assert_eq!(
        Rig::new(Rules::NOTE, frames(110.0)).run(&steadier),
        [true, true, false]
    );
}

#[test]
fn a_previous_time_that_is_no_number_or_later_reads_false() {
    for schedule in [minutes(Tolerance::Quarter), frames(90.0)] {
        for previous in [f64::NAN, 180.0] {
            let judged = judge_frames(Rules::NOTE, &schedule, Some(previous), 120.0);
            assert_ne!(judged.0, crate::rules::Reason::Continuous, "{previous}");
        }
        assert_eq!(
            judge_frames(Rules::NOTE, &schedule, Some(60.0), 120.0).0,
            crate::rules::Reason::Continuous
        );
    }
    // Without the conjunct the window rule lets the NaN through.
    let reviewed = Rules::NOTE.without(Rule::PreviousNotLater);
    let judged = judge_frames(reviewed, &minutes(Tolerance::Quarter), Some(180.0), 120.0);
    assert_eq!(judged.0, crate::rules::Reason::Continuous);
}

#[test]
fn a_sighting_earlier_than_the_last_is_a_clock_step() {
    needs_since_review(&[Rule::EarlierSightingIsClockStep], |rules| {
        let mut rig = Rig::new(rules, reported(100.0));
        rig.tracker.sighted(0.0).unwrap();
        rig.tracker.sighted(90.0).unwrap();
        rig.frame(90.0);
        // Two minutes pass and the clock steps back by as much: silence the times do not show.
        rig.tracker.sighted(89.0).unwrap();
        rig.frame(95.0)
    });
}

#[test]
fn a_host_that_never_accepts_reads_false_for_ever() {
    let mut rig = Rig::new(Rules::NOTE, minutes(Tolerance::Quarter));
    assert!(rig.flag(0.0).0);
    for minute in 1..50 {
        rig.marks.last_frame = Some(f64::from(minute - 1) * 60.0);
        assert!(!rig.flag(f64::from(minute) * 60.0).0, "minute {minute}");
    }
}

// --- found by the search ------------------------------------------------------------------------

#[test]
fn a_time_before_the_start_is_still_a_clock_step() {
    needs_since_review(&[Rule::ClockBeforeRange], |rules| {
        let mut rig = Rig::new(rules, minutes(Tolerance::Quarter));
        rig.run(&[0.0, 60.0]);
        // The clock loses two minutes: one frame before the start, one frame twice at 60.
        assert!(!rig.frame(-60.0));
        rig.frame(60.0)
    });
}

#[test]
fn a_sighting_with_nothing_to_compare_with_pends_a_lapse() {
    needs(&[Rule::UncomparedSightingLapses], |rules| {
        let mut rig = Rig::new(rules, reported(100.0));
        rig.tracker.sighted(0.0).unwrap();
        rig.frame(0.0);
        let state = saved(&rig.tracker);
        // The host is away for ten minutes and reads the input again when it is back.
        let mut rig = Rig::over(Tracker::resume(rules, reported(100.0), state), Some(0.0));
        rig.tracker.sighted(600.0).unwrap();
        rig.frame(600.0)
    });
}

#[test]
fn a_resume_never_trusts_a_copy_the_old_process_held() {
    needs_since_review(&[Rule::ResumeDropsSighting], |rules| {
        let mut rig = Rig::new(rules, reported(100.0));
        rig.tracker.sighted(0.0).unwrap();
        rig.frame(0.0);
        // The new process has received nothing: its input is at the default.
        let tracker = Tracker::resume(rules, reported(100.0), saved(&rig.tracker));
        Rig::over(tracker, Some(0.0)).frame(60.0)
    });
}

#[test]
fn a_reported_lapse_ends_what_the_last_sighting_vouched_for() {
    needs_since_review(&[Rule::ReportedLapseDropsSighting], |rules| {
        let mut rig = Rig::new(rules, reported(900.0));
        rig.tracker.sighted(0.0).unwrap();
        rig.frame(0.0);
        rig.tracker.report(Break::LapsedSubscription);
        // The host knows its copy is stale, and the last sighting is only two minutes old.
        rig.run(&[60.0, 120.0])[1]
    });
}

#[test]
fn a_new_tracker_over_a_used_engine_does_not_measure_from_the_start() {
    needs(&[Rule::RestoreEndsTheStart], |rules| {
        // The clock lost minutes before the engine's frame at 0, and the old process knew. The new
        // one does not, and the first value it receives comes 80 seconds after the start by a
        // clock that cannot say how long that really was.
        let mut rig = Rig::over(Tracker::new(rules, reported(100.0)), Some(0.0));
        assert!(!rig.frame(60.0));
        rig.tracker.sighted(80.0).unwrap();
        rig.frame(120.0)
    });
}
