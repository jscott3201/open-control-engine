//! The property over random hosts and histories, and the proof that each rule and each duty
//! carries its weight.
//!
//! Every search has a fixed seed, so a failure names a sequence that runs again.
//! `OCE_CADENCE_SEQUENCES` sets how many sequences the long search runs per declaration and
//! trouble level.

use crate::generate::{Count, Family, Premise, Rng, Search, Trouble, WrongTrue};
use crate::reviews::{Rig, minutes};
use crate::rules::{Rule, Rules};
use crate::script::Duty;
use crate::windows::Tolerance;

const FAMILIES: [Family; 6] = [
    Family::Quarter,
    Family::Half,
    Family::Explicit,
    Family::Frames,
    Family::WideFrames,
    Family::Reported,
];

const TROUBLES: [Trouble; 3] = [Trouble::None, Trouble::Drops, Trouble::All];

#[track_caller]
fn clean(search: Search) -> Count {
    match search.run() {
        Ok(count) => count,
        Err(found) => panic!("{search:?}\n{found}"),
    }
}

#[track_caller]
fn wrong(search: Search) -> Box<WrongTrue> {
    match search.run() {
        Ok(count) => panic!("nothing found: {search:?} {count:?}"),
        Err(found) => found,
    }
}

#[test]
fn a_flag_never_reads_true_after_a_loss() {
    for family in FAMILIES {
        for trouble in TROUBLES {
            let count = clean(Search::new(family, trouble, 15_000));
            assert!(
                count.read_true() > count.frames / 5,
                "{family:?} {trouble:?} {count:?}"
            );
            let lossy = trouble != Trouble::None;
            assert!(
                !lossy || count.lost > count.frames / 20,
                "{family:?} {count:?}"
            );
        }
    }
}

#[test]
fn a_step_that_shows_in_the_next_time_needs_no_report() {
    for family in FAMILIES {
        let mut search = Search::new(family, Trouble::All, 15_000);
        search.duties = search.duties.without(Duty::ReportVisibleSteps);
        clean(search);
    }
}

#[test]
fn a_host_on_time_reads_true_exactly_when_nothing_was_lost() {
    for family in FAMILIES {
        for trouble in [Trouble::None, Trouble::Drops] {
            let mut search = Search::new(family, trouble, 15_000);
            search.premise = Premise::OnTime;
            let count = clean(search);
            if family == Family::Reported && trouble == Trouble::Drops {
                // A dropped frame reads no input, so its silence may or may not pass the gap.
                continue;
            }
            assert_eq!(count.needless, 0, "{family:?} {trouble:?} {count:?}");
            assert_eq!(
                count.lost > 0,
                trouble == Trouble::Drops,
                "{family:?} {count:?}"
            );
        }
    }
}

#[test]
fn the_verdict_counts_the_observations_that_were_dropped() {
    for sequence in 0..2_000 {
        let mut rng = Rng::new(4, sequence);
        let tolerance = rng.pick(&[Tolerance::Quarter, Tolerance::Half]);
        let mut rig = Rig::new(Rules::NOTE, minutes(tolerance));
        let mut dropped = 0;
        for minute in 0..60 {
            if rng.between(0, 3) == 0 {
                dropped += 1;
                continue;
            }
            let jitter = rng.between(-15, if tolerance == Tolerance::Half { 29 } else { 15 });
            #[allow(clippy::cast_precision_loss)] // A few thousand seconds.
            let time = (minute * 60 + jitter) as f64;
            let verdict = rig.tracker.verdict(time, rig.marks).unwrap();
            assert_eq!(verdict.missed, dropped, "sequence {sequence}, {time}");
            assert_eq!(verdict.continuous, dropped == 0);
            assert!(verdict.margin >= 0.0);
            rig.marks.last_frame = Some(time);
            rig.tracker.accept(verdict.token).unwrap();
            dropped = 0;
        }
    }
}

#[test]
fn the_bound_on_phase_and_jitter_is_sharp() {
    // One tick more than the note allows, and a drop is hidden.
    for family in [
        Family::Quarter,
        Family::Half,
        Family::Explicit,
        Family::Frames,
        Family::WideFrames,
    ] {
        let mut search = Search::new(family, Trouble::Drops, 15_000);
        search.premise = Premise::Overstepped;
        wrong(search);
    }
}

#[test]
fn the_search_finds_what_the_third_review_found() {
    for family in [Family::Frames, Family::WideFrames, Family::Reported] {
        let mut search = Search::new(family, Trouble::Drops, 1_000);
        search.rules = Rules::AS_REVIEWED;
        wrong(search);
    }
}

/// A rule, and a declaration, a starting sequence and a duty whose search needs it. The duty is
/// [`Duty::ReportVisibleSteps`] where the rule sees a step for itself.
///
/// The search has not needed [`Rule::ResumeChecksSchedule`], [`Rule::ResumeChecksFields`] or
/// [`Rule::PreviousNotLater`]. The named sequences do.
const NEEDED: [(Rule, Family, u64, Option<Duty>); 23] = {
    use Family::{Explicit, Frames, Half, Quarter, Reported, WideFrames};
    const VISIBLE: Option<Duty> = Some(Duty::ReportVisibleSteps);
    [
        (Rule::HalfIsAPartition, Half, 0, None),
        (Rule::FirstFrameInFirstWindow, Quarter, 0, None),
        (Rule::FirstFrameInFirstWindow, Half, 0, None),
        (Rule::FirstFrameInFirstWindow, Explicit, 0, None),
        (Rule::MarksAreCompared, Quarter, 0, None),
        (Rule::MarksAreCompared, Frames, 0, None),
        (Rule::MarksAreCompared, Reported, 0, None),
        (Rule::ReanchorsAreCompared, Quarter, 0, None),
        (Rule::ReanchorsAreCompared, Frames, 0, None),
        (Rule::RegressionPends, Quarter, 0, VISIBLE),
        (Rule::RegressionPends, Frames, 0, VISIBLE),
        (Rule::ClockBeforeRange, Quarter, 0, VISIBLE),
        (Rule::ClockBeforeRange, Frames, 0, VISIBLE),
        (Rule::ClockBeforeRange, Reported, 0, VISIBLE),
        (Rule::AcceptClearsOnlyConsumed, Quarter, 0, None),
        (Rule::RefusedVerdictMovesNothing, Reported, 144_000, None),
        (Rule::StartIsNotASighting, Reported, 0, None),
        (Rule::FirstFrameNearStart, Frames, 0, None),
        (Rule::FirstFrameNearStart, WideFrames, 0, None),
        (Rule::ClockStepDropsSighting, Reported, 0, VISIBLE),
        (Rule::EarlierSightingIsClockStep, Reported, 0, VISIBLE),
        (Rule::UncomparedSightingLapses, Reported, 0, None),
        (Rule::ReportedLapseDropsSighting, Reported, 0, None),
    ]
};

#[test]
fn each_rule_that_is_taken_away_is_missed() {
    for (rule, family, from, neglected) in NEEDED {
        let mut search = Search::new(family, Trouble::All, 5_000);
        search.from = from;
        if let Some(duty) = neglected {
            search.duties = search.duties.without(duty);
        }
        clean(search);
        search.rules = Rules::NOTE.without(rule);
        wrong(search);
    }
}

#[test]
fn a_resume_that_keeps_its_sighting_is_found() {
    let mut search = Search::new(Family::Reported, Trouble::All, 10_000);
    clean(search);
    search.rules = Rules::NOTE.without(Rule::ResumeDropsSighting);
    wrong(search);
}

#[test]
fn each_duty_that_is_neglected_is_missed() {
    use Family::{Explicit, Frames, Half, Quarter, Reported, WideFrames};
    for (duty, family) in [
        (Duty::ReportBackwardSteps, Quarter),
        (Duty::ReportBackwardSteps, Half),
        (Duty::ReportBackwardSteps, Frames),
        (Duty::ReportBackwardSteps, Reported),
        (Duty::ReportRestore, WideFrames),
        (Duty::ReportEveryHeldValue, Quarter),
        (Duty::ReportEveryHeldValue, Frames),
        (Duty::DeclareAgainAfterStep, Half),
        (Duty::DeclareAgainAfterStep, Explicit),
        (Duty::WaitForValue, Reported),
        (Duty::CountOnlyNumberedKeepAlives, Reported),
        (Duty::KeepFrameOrder, Quarter),
        (Duty::KeepFrameOrder, Frames),
        (Duty::KeepFrameOrder, Reported),
        (Duty::JudgeAgainAfterReanchor, Quarter),
        (Duty::JudgeAgainAfterReanchor, Frames),
        (Duty::AcceptOnlyAccepted, Quarter),
    ] {
        let mut search = Search::new(family, Trouble::All, 5_000);
        search.duties = search.duties.without(duty);
        wrong(search);
    }
}

#[test]
fn a_start_that_a_restart_made_stale_is_found() {
    let mut search = Search::new(Family::Reported, Trouble::All, 1_000);
    (search.seed, search.from) = (2, 7_363_000);
    clean(search);
    search.rules = Rules::NOTE.without(Rule::RestoreEndsTheStart);
    wrong(search);
}

#[test]
#[ignore = "a long run in release code: OCE_CADENCE_SEQUENCES and OCE_CADENCE_SEED, with --nocapture"]
#[allow(clippy::print_stderr)] // The counts are the point of the run.
fn the_long_search_is_clean() {
    let number = |name, otherwise| std::env::var(name).map_or(otherwise, |n| n.parse().unwrap());
    let sequences = number("OCE_CADENCE_SEQUENCES", 1_000_000);
    let seed = number("OCE_CADENCE_SEED", 2);
    let search_family = |family| {
        for trouble in TROUBLES {
            for premise in [Premise::Kept, Premise::OnTime] {
                if premise == Premise::OnTime && trouble == Trouble::All {
                    continue;
                }
                let mut search = Search::new(family, trouble, sequences);
                search.premise = premise;
                search.seed = seed;
                let count = clean(search);
                eprintln!("{family:?} {trouble:?} {premise:?}: {count}");
            }
        }
    };
    // One thread for each declaration. A panic in one fails the test once all have ended.
    std::thread::scope(|scope| {
        for family in FAMILIES {
            scope.spawn(move || search_family(family));
        }
    });
}
