//! A new engine in the place of another, in a process that kept running: what the time of the
//! input's last sample does for the new tracker, as scripted histories of the simulated host and
//! as calls on the trackers. The searches of [`crate::properties`] make the same happening at
//! random.
//!
//! The only source of a seed is the last sighting the old tracker still holds.

use std::sync::atomic::Ordering;

use crate::beside::Tracker;
use crate::host::{SEEDS, is_missed, run, run_counting_seeds};
use crate::oracle::{Fact, Ticks, judge};
use crate::reviews::{Rig, reported};
use crate::rules::{Refusal, Rules};
use crate::script::{Duties, Duty, Happening, Mode, PERIOD, Script, Setup, Stamp, Timer};
use crate::windows::{MaxGap, Schedule};

/// A host that polls every 16 s and has one input, which arrives by change of value and may be
/// silent for a minute.
fn host(periods: i64) -> Setup {
    Setup {
        mode: Mode::Reported(60),
        stamp: Stamp::Reading,
        timer: Timer::OwnClock,
        phase: 0,
        drift: 0,
        any_phase: true,
        origin: 0.0,
        tick: 1.0,
        periods,
        first: 0,
        numbered: false,
        rereads: false,
    }
}

/// The true time and the flag of every frame, with the oracle's word that no true flag is wrong.
fn flags(setup: &Setup, happenings: &[(Ticks, Happening)], duties: Duties) -> Vec<(Ticks, bool)> {
    let script = Script {
        beats: Vec::new(),
        happenings: happenings.to_vec(),
    };
    let log = run(setup, &script, Rules::NOTE, duties);
    for (frame, flag, loss) in judge(&log, PERIOD) {
        assert!(!(flag && is_missed(setup, &loss)), "{frame}: {log:?}");
    }
    let frames = log.iter().filter_map(|fact| match *fact {
        Fact::Frame { at, flag, .. } => Some((at, flag)),
        _ => None,
    });
    frames.collect()
}

/// How many seeds the host of this history gave a new tracker.
fn seeds_given(setup: &Setup, happenings: &[(Ticks, Happening)], duties: Duties) -> u64 {
    let script = Script {
        beats: Vec::new(),
        happenings: happenings.to_vec(),
    };
    run_counting_seeds(setup, &script, Rules::NOTE, duties).1
}

fn replace(seeds: bool) -> Happening {
    Happening::Replace {
        declares: true,
        seeds,
    }
}

#[test]
fn the_last_sample_carries_over_a_replaced_engine_and_its_silence_still_counts() {
    // The input's value arrives at 0 and never again. The engine is replaced at 40, and the new
    // one counts its time from its first frame, at 48: there the sample lies at -48.
    let history = |seeds| {
        flags(
            &host(8),
            &[(0, Happening::Resubscribe), (40, replace(seeds))],
            Duties::KEPT,
        )
    };
    let given = SEEDS.given.load(Ordering::Relaxed);
    let before_start = SEEDS.before_start.load(Ordering::Relaxed);
    assert_eq!(
        history(true),
        [
            (0, true),
            (16, true),
            (32, true),
            // 48 s after the sample: inside the minute.
            (48, true),
            // 64 s after it. The silence began before the new engine did, and it counts.
            (64, false),
            (80, false),
            (96, false),
            (112, false),
        ]
    );
    assert!(SEEDS.given.load(Ordering::Relaxed) > given);
    assert!(SEEDS.before_start.load(Ordering::Relaxed) > before_start);
    // Without the sample's time the new tracker reads false until the input is heard again.
    let unseeded = history(false);
    assert_eq!(unseeded[..3], [(0, true), (16, true), (32, true)]);
    assert!(unseeded[3..].iter().all(|(_, flag)| !flag));
}

#[test]
fn a_host_that_saw_its_clock_lose_time_gives_no_seed() {
    // The clock loses 48 s at 20, and the host sees it. The old tracker dropped its sighting
    // then, and the new one gets none: it reads false until the input has been read again.
    let happenings = [
        (0, Happening::Resubscribe),
        (20, Happening::ClockStep(-48)),
        (21, replace(true)),
        (70, Happening::Reread),
    ];
    let after = flags(&host(9), &happenings, Duties::KEPT);
    assert_eq!(seeds_given(&host(9), &happenings, Duties::KEPT), 0);
    assert_eq!(
        after,
        [
            (0, true),
            (16, true),
            (32, false),
            (48, false),
            (64, false),
            (80, true),
            (96, true),
            (112, true),
            (128, true),
        ]
    );
}

#[test]
fn a_seed_later_than_the_first_frame_is_dropped_as_a_clock_step() {
    // The same history, and the host gives the sample's time all the same. On the clock that
    // lost 48 s the sample lies 16 s after the new engine's first frame, so the tracker takes it
    // for a clock step and drops it. The reading at 70 has nothing to be compared with, and the
    // frame after it reads false too: one false frame more than with no seed at all.
    let happenings = [
        (0, Happening::Resubscribe),
        (20, Happening::ClockStep(-48)),
        (21, replace(true)),
        (70, Happening::Reread),
    ];
    let later = SEEDS.after_first_frame.load(Ordering::Relaxed);
    let neglectful = Duties::KEPT.without(Duty::SeedFromTheTracker);
    assert_eq!(
        flags(&host(9), &happenings, neglectful),
        [
            (0, true),
            (16, true),
            (32, false),
            (48, false),
            (64, false),
            (80, false),
            (96, true),
            (112, true),
            (128, true),
        ]
    );
    assert!(SEEDS.after_first_frame.load(Ordering::Relaxed) > later);
}

#[test]
fn a_seed_from_before_a_loss_of_time_the_tracker_cannot_see_reads_true_wrongly() {
    // The clock loses 16 s at 20, less than the time since the sample, so the seed still lies
    // before the first frame and nothing shows. The new engine's second frame runs 48 s after
    // the sample by its clock and 64 s after it in truth: the flag reads true over a silence
    // longer than the minute. This is why a host forgets the sample's time when its clock loses
    // time.
    let happenings = [
        (0, Happening::Resubscribe),
        (20, Happening::ClockStep(-16)),
        (40, replace(true)),
    ];
    let setup = host(6);
    let script = Script {
        beats: Vec::new(),
        happenings: happenings.to_vec(),
    };
    let neglectful = Duties::KEPT.without(Duty::SeedFromTheTracker);
    let log = run(&setup, &script, Rules::NOTE, neglectful);
    let wrong: Vec<Ticks> = judge(&log, PERIOD)
        .into_iter()
        .filter(|(_, flag, loss)| *flag && is_missed(&setup, loss))
        .map(|(frame, ..)| match log[frame] {
            Fact::Frame { at, .. } => at,
            _ => unreachable!("the oracle judges frames"),
        })
        .collect();
    assert_eq!(wrong, [64]);
    // The host that keeps the duty gives no seed, and every frame of the new engine reads false.
    let kept = flags(&setup, &happenings, Duties::KEPT);
    assert_eq!(kept[3..], [(48, false), (64, false), (80, false)]);
}

#[test]
fn a_step_the_tracker_found_leaves_nothing_to_seed() {
    // The second review of the build. One input, silent for a minute at most. The sample at 100
    // is the last; then the clock loses 30 s, and the host reports nothing.
    let after_the_step = || {
        let mut old = Rig::new(Rules::NOTE, reported(60.0));
        old.tracker.sighted(100.0).unwrap();
        // The first sighting comes late after the start, so this frame reads false. It is
        // accepted, and the tracker holds the sighting.
        old.frame(100.0);
        assert_eq!(old.tracker.last_sighting(), Some(100.0));
        // The next frame reads 80. The tracker takes it for a clock step and drops the sighting.
        assert_eq!(
            old.tracker.verdict(80.0, old.marks),
            Err(Refusal::Regression)
        );
        old.tracker.last_sighting()
    };
    assert_eq!(after_the_step(), None);
    // The host replaces the engine in the same process, for a schedule that starts at 140, and
    // runs its first frame at 150 by the clock: 180 in truth, 80 s after the sample.
    let replaced = || {
        let schedule = Schedule::MaxGap(MaxGap::reported(140.0, 60.0).unwrap());
        Rig::over(Tracker::new(Rules::NOTE, schedule), None)
    };
    // A host that gives the sample time it kept for itself reads true over the silence.
    let mut own_copy = replaced();
    own_copy.tracker.sighted(100.0).unwrap();
    assert!(own_copy.frame(150.0), "true, wrongly");
    // The host that keeps the duty reads the old tracker, finds nothing and gives nothing. The
    // new tracker reads false until the input has really been read again.
    let mut dutiful = replaced();
    if let Some(seed) = after_the_step() {
        dutiful.tracker.sighted(seed).unwrap();
    }
    assert_eq!(dutiful.run(&[150.0, 160.0]), [false, false]);
    dutiful.tracker.sighted(165.0).unwrap();
    assert_eq!(dutiful.run(&[170.0, 180.0]), [true, true]);
}

#[test]
fn the_tracker_holds_no_sighting_after_anything_that_drops_it() {
    use crate::rules::Break;
    let held = |act: &dyn Fn(&mut Rig)| {
        let mut rig = Rig::new(Rules::NOTE, reported(60.0));
        rig.tracker.sighted(10.0).unwrap();
        assert!(rig.frame(20.0));
        act(&mut rig);
        rig.tracker.last_sighting()
    };
    assert_eq!(held(&|_| {}), Some(10.0));
    assert_eq!(held(&|rig| rig.tracker.report(Break::ClockStep)), None);
    assert_eq!(
        held(&|rig| rig.tracker.report(Break::LapsedSubscription)),
        None
    );
    // A frame earlier than the sighting, and one earlier than the last frame.
    assert_eq!(held(&|rig| _ = rig.flag(5.0)), None);
    assert_eq!(held(&|rig| _ = rig.flag(15.0)), None);
    assert_eq!(held(&|rig| _ = rig.tracker.sighted(f64::NAN)), None);
    // A sighting that finds a lapse, or a clock step, is itself held: it is evidence at its time.
    assert_eq!(
        held(&|rig| rig.tracker.sighted(200.0).unwrap()),
        Some(200.0)
    );
    assert_eq!(held(&|rig| rig.tracker.sighted(4.0).unwrap()), Some(4.0));
    // The causes that say nothing of the input leave it.
    for cause in [
        Break::MissedPoll,
        Break::Restore,
        Break::Reanchor,
        Break::Refused,
        Break::Other,
    ] {
        assert_eq!(
            held(&|rig| rig.tracker.report(cause)),
            Some(10.0),
            "{cause:?}"
        );
    }
    // Before the first sighting there is none, and a restore then ends the start's standing.
    let mut new = Rig::new(Rules::NOTE, reported(60.0));
    assert_eq!(new.tracker.last_sighting(), None);
    new.tracker.report(Break::Restore);
    assert_eq!(new.tracker.last_sighting(), None);
    // A schedule that takes no sightings holds none.
    let mut frames = Rig::new(Rules::NOTE, crate::reviews::frames(90.0));
    assert!(frames.frame(0.0));
    assert_eq!(frames.tracker.last_sighting(), None);
}

#[test]
fn a_loss_of_time_the_host_knows_of_is_reported_before_the_old_tracker_is_read() {
    // A host may leave a step for the next time to show. When the engine is replaced first, that
    // time never comes to the old tracker, so the host reports the step before it reads the
    // sighting, and gives no seed.
    let happenings = [
        (0, Happening::Resubscribe),
        (50, Happening::ClockStep(-30)),
        (64, replace(true)),
    ];
    let leaves_steps = Duties::KEPT.without(Duty::ReportVisibleSteps);
    let after = flags(&host(7), &happenings, leaves_steps);
    assert_eq!(seeds_given(&host(7), &happenings, leaves_steps), 0);
    assert!(
        after.iter().all(|(at, flag)| *at < 64 || !flag),
        "{after:?}"
    );
}
