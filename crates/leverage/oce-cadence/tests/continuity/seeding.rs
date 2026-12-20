//! A new engine in the place of another, in a process that kept running: what the time of the
//! input's last sample does for the new tracker, as scripted histories of the simulated host.
//! The searches of [`crate::properties`] make the same happening at random.

use std::sync::atomic::Ordering;

use crate::host::{SEEDS, is_missed, run};
use crate::oracle::{Fact, Ticks, judge};
use crate::rules::Rules;
use crate::script::{Duties, Duty, Happening, Mode, PERIOD, Script, Setup, Stamp, Timer};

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
    let given = SEEDS.given.load(Ordering::Relaxed);
    let after = flags(&host(9), &happenings, Duties::KEPT);
    assert_eq!(SEEDS.given.load(Ordering::Relaxed), given);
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
    let neglectful = Duties::KEPT.without(Duty::SeedOnlyAVouchedSample);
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
    let neglectful = Duties::KEPT.without(Duty::SeedOnlyAVouchedSample);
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
