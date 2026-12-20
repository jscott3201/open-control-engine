//! The property over random hosts and histories, and the proof that each rule and each duty
//! carries its weight.
//!
//! Every search has a fixed seed, so a failure names a sequence that runs again. Where every rule
//! of the note holds, the crate's tracker runs beside the reference one ([`crate::beside`]), so
//! each search is a search of the crate too.
//!
//! The long search is ignored by default and runs in release code:
//!
//! ```text
//! OCE_CADENCE_SEED=11 OCE_CADENCE_SEQUENCES=15000000 cargo test --release -p oce-cadence \
//!     --locked --test continuity -- --ignored --nocapture the_long_search
//! ```
//!
//! `OCE_CADENCE_SEQUENCES` is the number of histories for each of thirty combinations of a
//! declaration, a trouble level and a premise, and for six more in which the host leaves a clock
//! step for the next time to show. Rare faults need seeds that were not used before:
//! the design note used 7, 8 and 9, the tests below use 1 to 4, and the pull request that built
//! the crate's tracker (#1271) used 11, 12, 13 and 17, then 21, 22 and 23 once a history could
//! replace its engine, and 41, 42 and 43 once the seed came from the old tracker; its reviews
//! used 29 and 31. The run ends with how many seeds the hosts gave a new tracker.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::generate::{Count, Family, Premise, Rng, Search, Trouble, WrongTrue};
use crate::host::SEEDS;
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
/// The search has not needed [`Rule::EngineTimeIsFinite`], [`Rule::PreviousNotLater`] or
/// [`Rule::UnusableSightingLapses`]. The named tests do.
const NEEDED: [(Rule, Family, u64, Option<Duty>); 25] = {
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
        (Rule::MarksAreAdopted, Reported, 95_000, VISIBLE),
        (Rule::RefusedVerdictMovesNothing, Half, 79_000, None),
        (Rule::StartIsNotASighting, Reported, 0, None),
        (Rule::FirstFrameNearStart, Frames, 0, None),
        (Rule::FirstFrameNearStart, WideFrames, 0, None),
        (Rule::ClockStepDropsSighting, Reported, 0, VISIBLE),
        (Rule::EarlierSightingIsClockStep, Reported, 9_000, VISIBLE),
        (Rule::UncomparedSightingLapses, Reported, 0, None),
        (Rule::LapseDropsSighting, Reported, 0, None),
        (Rule::RestoreEndsTheStart, Reported, 0, None),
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
fn each_duty_that_is_neglected_is_missed() {
    use Family::{Explicit, Frames, Half, Quarter, Reported, WideFrames};
    for (duty, family, from) in [
        (Duty::NewTracker, Quarter, 0),
        (Duty::NewTracker, Half, 0),
        (Duty::NewTracker, Explicit, 0),
        (Duty::NewTracker, Frames, 0),
        (Duty::NewTracker, WideFrames, 0),
        (Duty::NewTracker, Reported, 0),
        (Duty::ReportBackwardSteps, Quarter, 0),
        (Duty::ReportBackwardSteps, Half, 0),
        (Duty::ReportBackwardSteps, Frames, 0),
        (Duty::ReportBackwardSteps, Reported, 0),
        (Duty::ReportWakeUp, Quarter, 0),
        (Duty::ReportWakeUp, Half, 0),
        (Duty::ReportWakeUp, Frames, 0),
        (Duty::ReportWakeUp, Reported, 0),
        (Duty::ReadThenCheck, Quarter, 0),
        (Duty::ReadThenCheck, Frames, 0),
        (Duty::ReadThenCheck, Reported, 0),
        (Duty::ReadAgain, Quarter, 0),
        (Duty::ReadAgain, Frames, 0),
        (Duty::ReadAgain, Reported, 0),
        (Duty::ReportRestore, Quarter, 0),
        (Duty::ReportRestore, Half, 0),
        (Duty::ReportRestore, Frames, 0),
        (Duty::ReportRestore, Reported, 8_000),
        (Duty::ReportEveryHeldValue, Quarter, 0),
        (Duty::ReportEveryHeldValue, Frames, 0),
        (Duty::DeclareAgain, Quarter, 0),
        (Duty::DeclareAgain, Explicit, 0),
        (Duty::DeclareAgain, Frames, 0),
        (Duty::NoExtraFrames, WideFrames, 5_000),
        (Duty::WaitForValue, Reported, 0),
        (Duty::CountOnlyNumberedKeepAlives, Reported, 0),
        (Duty::KeepFrameOrder, Quarter, 0),
        (Duty::KeepFrameOrder, Frames, 0),
        (Duty::KeepFrameOrder, Reported, 0),
        (Duty::JudgeAgainAfterReanchor, Quarter, 0),
        (Duty::JudgeAgainAfterReanchor, Frames, 0),
        (Duty::AcceptOnlyAccepted, Quarter, 0),
        (Duty::SeedFromTheTracker, Reported, 0),
    ] {
        let mut search = Search::new(family, Trouble::All, 5_000);
        search.from = from;
        search.duties = search.duties.without(duty);
        wrong(search);
    }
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
        // A host may leave a step for the next time to show.
        let mut search = Search::new(family, Trouble::All, sequences);
        search.seed = seed;
        search.duties = search.duties.without(Duty::ReportVisibleSteps);
        let count = clean(search);
        eprintln!("{family:?} All Kept, visible steps not reported: {count}");
    };
    // One thread for each declaration. A panic in one fails the test once all have ended.
    std::thread::scope(|scope| {
        for family in FAMILIES {
            scope.spawn(move || search_family(family));
        }
    });
    let seeds = |count: &AtomicU64| count.load(Ordering::Relaxed);
    eprintln!(
        "seeds given to the tracker of a replaced engine: {}, {} before the start, {} after the \
         first frame",
        seeds(&SEEDS.given),
        seeds(&SEEDS.before_start),
        seeds(&SEEDS.after_first_frame),
    );
    assert!(seeds(&SEEDS.before_start) > 0, "no search reached a seed");
}
