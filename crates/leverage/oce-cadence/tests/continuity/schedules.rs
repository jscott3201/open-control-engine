//! What can be declared, and the window search against the definition.

use crate::beside::Tracker;
use crate::generate::Rng;
use crate::rules::{Marks, Reason, Refusal, Rules, judge_frames};
use crate::windows::{
    BuildRefusal, Cadence, MAX_FRAME_TIME_MAGNITUDE, MaxGap, Schedule, Slot, Tolerance,
};

const NOT_FINITE: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
const PAST_THE_LIMIT: f64 = MAX_FRAME_TIME_MAGNITUDE * 2.0;

#[test]
fn a_cadence_refuses_what_it_cannot_place() {
    let build = |t0, period, seconds, horizon| {
        Cadence::new(t0, period, horizon)
            .and_then(|quarter| quarter.with_tolerance(Tolerance::Seconds(seconds)))
            .err()
    };
    assert_eq!(build(0.0, 60.0, 15.0, 3_600.0), None);
    for bad in NOT_FINITE
        .into_iter()
        .chain([PAST_THE_LIMIT, -PAST_THE_LIMIT])
    {
        assert_eq!(build(bad, 60.0, 15.0, 3_600.0), Some(BuildRefusal::Start));
        assert_eq!(build(0.0, bad, 15.0, 3_600.0), Some(BuildRefusal::Period));
        assert_eq!(
            build(0.0, 60.0, bad, 3_600.0),
            Some(BuildRefusal::Tolerance)
        );
        assert_eq!(build(0.0, 60.0, 15.0, bad), Some(BuildRefusal::Horizon));
    }
    for bad in [0.0, -60.0] {
        assert_eq!(build(0.0, bad, 0.0, 3_600.0), Some(BuildRefusal::Period));
    }
    for bad in [-1.0, 30.0] {
        assert_eq!(
            build(0.0, 60.0, bad, 3_600.0),
            Some(BuildRefusal::Tolerance)
        );
    }
    // Before the origin, and too far for a period of a nanosecond to be told apart.
    assert_eq!(build(0.0, 60.0, 15.0, -1.0), Some(BuildRefusal::Horizon));
    assert_eq!(
        build(1.7e9, 1e-9, 0.0, 1.8e9),
        Some(BuildRefusal::Resolution)
    );
}

#[test]
fn a_maximum_gap_refuses_what_it_cannot_hold_to() {
    let frames = |start, period, gap| MaxGap::frames_with_gap(start, period, gap).err();
    let reported = |start, gap| MaxGap::reported(start, gap).err();
    assert_eq!(frames(0.0, 60.0, 60.0), None);
    assert_eq!(frames(0.0, 60.0, 120.0_f64.next_down()), None);
    assert_eq!(reported(0.0, 900.0), None);
    for bad in NOT_FINITE.into_iter().chain([PAST_THE_LIMIT]) {
        assert_eq!(frames(bad, 60.0, 90.0), Some(BuildRefusal::Start));
        assert_eq!(frames(0.0, bad, 90.0), Some(BuildRefusal::Period));
        assert_eq!(frames(0.0, 60.0, bad), Some(BuildRefusal::Gap));
        assert_eq!(reported(bad, 900.0), Some(BuildRefusal::Start));
        assert_eq!(reported(0.0, bad), Some(BuildRefusal::Gap));
    }
    for bad in [60.0_f64.next_down(), 120.0] {
        assert_eq!(frames(0.0, 60.0, bad), Some(BuildRefusal::Gap));
    }
    assert_eq!(reported(0.0, 0.0), Some(BuildRefusal::Gap));
    assert_eq!(
        MaxGap::frames(0.0, 60.0),
        MaxGap::frames_with_gap(0.0, 60.0, 90.0)
    );
}

/// The definition, over every instant: the windows that hold a time, and how many lie wholly
/// between two times.
struct Enumerated {
    ends: Vec<(f64, f64)>,
    half_open: bool,
}

impl Enumerated {
    fn new(t0: f64, period: f64, tolerance: f64, half_open: bool) -> Self {
        let instant = |k: u32| t0 + f64::from(k) * period;
        let ends = (0..40).map(|k| {
            let lower = instant(k) - tolerance;
            let upper = if half_open {
                instant(k + 1) - tolerance
            } else {
                instant(k) + tolerance
            };
            (lower, upper)
        });
        Self {
            ends: ends.collect(),
            half_open,
        }
    }

    fn ended(&self, upper: f64, time: f64) -> bool {
        if self.half_open {
            upper <= time
        } else {
            upper < time
        }
    }

    fn holding(&self, time: f64) -> Option<usize> {
        self.ends
            .iter()
            .position(|&(lower, upper)| lower <= time && !self.ended(upper, time))
    }

    fn between(&self, previous: Option<f64>, time: f64) -> usize {
        let after = |lower| previous.is_none_or(|previous| lower > previous);
        let empty = |&&(lower, upper): &&(f64, f64)| after(lower) && self.ended(upper, time);
        self.ends.iter().filter(empty).count()
    }
}

#[test]
fn the_window_search_agrees_with_every_window_counted() {
    let mut placed = 0;
    for sequence in 0..20_000 {
        let mut rng = Rng::new(3, sequence);
        let t0 = rng.pick(&[0.0, 1.7e9, -4_096.0, 0.1, 1e-3]);
        let period = rng.pick(&[60.0, 1.0, 0.1, 1.0 / 3.0, 1e-3, 900.0]);
        let tolerance = rng.pick(&[
            Tolerance::Quarter,
            Tolerance::Half,
            Tolerance::Seconds(0.0),
            Tolerance::Seconds(period * 0.4),
        ]);
        let seconds = match tolerance {
            Tolerance::Quarter => period / 4.0,
            Tolerance::Half => period / 2.0,
            Tolerance::Seconds(seconds) => seconds,
        };
        let horizon = t0 + 30.0 * period;
        let built =
            Cadence::new(t0, period, horizon).and_then(|quarter| quarter.with_tolerance(tolerance));
        let Ok(cadence) = built else {
            panic!("{t0} {period} {tolerance:?}");
        };
        let truth = Enumerated::new(t0, period, seconds, tolerance == Tolerance::Half);
        // Times around window ends and instants, to the last place, and anywhere else.
        let mut time = || {
            let index = rng.between(0, 24);
            #[allow(clippy::cast_precision_loss)] // Indices are small.
            let instant = t0 + index as f64 * period;
            let offset = rng.pick(&[0.0, seconds, -seconds, period * 0.3, -period * 0.45]);
            let time = instant + offset;
            match rng.between(0, 2) {
                0 => time.next_down(),
                1 => time,
                _ => time.next_up(),
            }
        };
        let (a, b) = (time(), time());
        let (previous, time) = (a.min(b), a.max(b));
        let slot = cadence.locate(time);
        let holding = truth.holding(time);
        match slot {
            Some(Slot::OnTime { index, instant }) => {
                assert_eq!(Some(usize::try_from(index).unwrap()), holding);
                assert!((time - instant).abs() <= seconds + period * 1e-3);
                placed += 1;
            }
            Some(Slot::Between) => assert_eq!(holding, None),
            None => assert!(time < cadence.start()),
        }
        for previous in [None, Some(previous)] {
            let schedule = Schedule::Cadence(cadence);
            let (reason, missed, margin) = judge_frames(Rules::NOTE, &schedule, previous, time);
            let empty = truth.between(previous, time);
            assert_eq!(missed, empty as u64, "{cadence:?} {previous:?} {time}");
            assert_eq!(
                reason == Reason::Continuous,
                empty == 0 && holding.is_some()
            );
            assert_eq!(margin >= 0.0, holding.is_some());
        }
    }
    assert!(placed > 5_000, "only {placed} times lay in a window");
}

#[test]
fn only_times_inside_the_schedule_have_a_place() {
    let cadence = Cadence::new(0.0, 60.0, 600.0).unwrap();
    for outside in NOT_FINITE.into_iter().chain([-15.1, 615.1, PAST_THE_LIMIT]) {
        assert_eq!(cadence.locate(outside), None, "{outside}");
    }
    assert_eq!(cadence.locate(30.0), Some(Slot::Between));
    let on_time = |index, instant| Some(Slot::OnTime { index, instant });
    assert_eq!(cadence.locate(-15.0), on_time(0, 0.0));
    assert_eq!(cadence.locate(75.0), on_time(1, 60.0));
    let half = cadence.with_tolerance(Tolerance::Half).unwrap();
    assert_eq!(half.locate(30.0), on_time(1, 60.0));
}

#[test]
fn the_horizon_bounds_the_instants_and_the_last_window_is_whole() {
    let on_time = |index, instant| Some(Slot::OnTime { index, instant });
    // The last instant is the largest at or before the horizon. Its window ends after it.
    let cadence = Cadence::new(0.0, 60.0, 600.0).unwrap();
    assert_eq!(cadence.last(), 10);
    assert_eq!(cadence.locate(615.0), on_time(10, 600.0));
    // A horizon inside a window's first half leaves that window out, so a time before the
    // horizon can lie after the last window.
    let early = Cadence::new(0.0, 60.0, 110.0).unwrap();
    assert_eq!(early.last(), 1);
    assert_eq!(early.locate(75.0), on_time(1, 60.0));
    for outside in [75.1, 105.0, 110.0] {
        assert_eq!(early.locate(outside), None, "{outside}");
    }
    // At the half the shared end belongs to the next window, which is not in the cadence.
    let half = early.with_tolerance(Tolerance::Half).unwrap();
    assert_eq!(half.locate(90.0_f64.next_down()), on_time(1, 60.0));
    assert_eq!(half.locate(90.0), None);
    for schedule in [Schedule::Cadence(early), Schedule::Cadence(half)] {
        let mut tracker = Tracker::new(Rules::NOTE, schedule);
        let marks = Marks {
            last_frame: None,
            reanchors: 0,
        };
        assert_eq!(
            tracker.verdict(100.0, marks).err(),
            Some(Refusal::PastHorizon)
        );
    }
}

#[test]
fn the_crate_refuses_the_declarations_the_reference_model_refuses() {
    let kind = |refusal| match refusal {
        oce_cadence::CadenceError::Start => BuildRefusal::Start,
        oce_cadence::CadenceError::Period => BuildRefusal::Period,
        oce_cadence::CadenceError::Tolerance => BuildRefusal::Tolerance,
        oce_cadence::CadenceError::Horizon => BuildRefusal::Horizon,
        oce_cadence::CadenceError::Resolution => BuildRefusal::Resolution,
        oce_cadence::CadenceError::Gap => BuildRefusal::Gap,
        other => panic!("not a refusal of a declaration: {other:?}"),
    };
    let values = [
        f64::NAN,
        f64::INFINITY,
        -1.0,
        0.0,
        1e-9,
        0.1,
        15.0,
        29.0,
        30.0,
        60.0,
        90.0,
        119.0,
        120.0,
        3_600.0,
        1.7e9,
        9_007_199_254_740_992.0,
        PAST_THE_LIMIT,
    ];
    let mut built = 0;
    for t0 in values {
        for period in values {
            for third in values {
                for seconds in values {
                    let tolerance = Tolerance::Seconds(seconds);
                    let reference = Cadence::new(t0, period, third)
                        .and_then(|quarter| quarter.with_tolerance(tolerance));
                    let crate_built = oce_cadence::Cadence::new(t0, period, third)
                        .and_then(|q| q.with_tolerance(oce_cadence::Tolerance::Seconds(seconds)));
                    assert_eq!(
                        reference.err(),
                        crate_built.err().map(kind),
                        "{t0} {period} {third} {seconds}"
                    );
                    built += usize::from(reference.is_ok());
                }
                let frames = MaxGap::frames_with_gap(t0, period, third).err();
                let crate_frames = oce_cadence::MaxGap::frames_with_gap(t0, period, third).err();
                assert_eq!(frames, crate_frames.map(kind), "{t0} {period} {third}");
            }
            let reported = MaxGap::reported(t0, period).err();
            let crate_reported = oce_cadence::MaxGap::reported(t0, period).err();
            assert_eq!(reported, crate_reported.map(kind), "{t0} {period}");
            let frames = MaxGap::frames(t0, period).err();
            assert_eq!(
                frames,
                oce_cadence::MaxGap::frames(t0, period).err().map(kind)
            );
        }
    }
    assert!(built > 200, "only {built} declarations could be built");
}
