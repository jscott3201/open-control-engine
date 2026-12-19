//! Where a time falls: both ends of every window to the last place, against window ends worked out
//! in exact integer arithmetic, and the whole search against every window counted.

#[path = "support/exact.rs"]
mod exact;

use exact::Exact;
use oce_cadence::CadenceError::{BeforeStart, NotFinite, PastHorizon};
use oce_cadence::{Cadence, Slot, Tolerance};

/// Start times with the units a host meets: a run from zero, a phase within the minute, a negative
/// clock, a start no decimal fraction gives exactly, UNIX epoch seconds and 2^40 s.
const STARTS: [f64; 6] = [0.0, 31.0, -7_200.1, 0.1, 1.7e9, 1_099_511_627_776.0];
const PERIODS: [f64; 5] = [60.0, 1.0, 0.1, 1.0 / 3.0, 900.0];

fn tolerances(period: f64) -> [(Tolerance, f64); 5] {
    [
        (Tolerance::Quarter, period / 4.0),
        (Tolerance::Half, period / 2.0),
        (Tolerance::Seconds(0.0), 0.0),
        (Tolerance::Seconds(period / 16.0), period / 16.0),
        (Tolerance::Seconds(period * 0.4375), period * 0.4375),
    ]
}

fn cadence(t0: f64, period: f64, horizon: f64, tolerance: Tolerance) -> Cadence {
    Cadence::new(t0, period, horizon)
        .and_then(|cadence| cadence.with_tolerance(tolerance))
        .unwrap()
}

/// `later - earlier`, exactly and then rounded once.
fn distance(later: f64, earlier: f64) -> f64 {
    Exact::of(later).minus(Exact::of(earlier)).nearest()
}

#[test]
fn both_ends_of_a_window_belong_to_it_and_one_unit_beyond_does_not() {
    let mut windows = 0;
    for (t0, period) in STARTS
        .into_iter()
        .flat_map(|t0| PERIODS.map(|period| (t0, period)))
    {
        for (tolerance, seconds) in tolerances(period) {
            let at = cadence(t0, period, t0 + period * 3e6, tolerance);
            for index in [0, 1, 2, 3, 7, 600, 86_400, 1_000_003, 2_999_998] {
                let instant = exact::instant(t0, period, index);
                let lower = exact::lower(t0, period, seconds, index);
                let next = exact::lower(t0, period, seconds, index + 1);
                let half = matches!(tolerance, Tolerance::Half);
                let upper = if half {
                    next
                } else {
                    exact::upper(t0, period, seconds, index)
                };
                let inside = |time| Slot::OnTime {
                    index,
                    instant,
                    margin: distance(time, lower).min(distance(upper, time)),
                };
                let context = format!("{at:?} window {index}");
                // The lower end, and one unit either side of it.
                assert_eq!(at.locate(lower), Ok(inside(lower)), "{context}");
                if seconds > 0.0 {
                    let time = lower.next_up();
                    assert_eq!(at.locate(time), Ok(inside(time)), "{context}");
                }
                let time = lower.next_down();
                match (index, at.locate(time)) {
                    (0, found) => assert_eq!(found, Err(BeforeStart), "{context}"),
                    (_, Ok(Slot::OnTime { index: before, .. })) => {
                        assert!(half && before == index - 1, "{context}");
                    }
                    (_, Ok(Slot::Between { after, margin })) => {
                        assert!(!half && after == index - 1, "{context}");
                        // Nearer to this window than to the one before: one unit away.
                        assert_eq!(margin, -distance(lower, time), "{context}");
                    }
                    (_, Err(error)) => panic!("{context}: {error}"),
                }
                // The upper end, and one unit either side of it.
                let time = upper.next_down();
                if seconds > 0.0 {
                    assert_eq!(at.locate(time), Ok(inside(time)), "{context}");
                }
                if half {
                    // A shared end belongs to the later window.
                    let found = at.locate(upper);
                    let later = matches!(found, Ok(Slot::OnTime { index: later, margin, .. })
                        if later == index + 1 && margin == 0.0);
                    assert!(later, "{context}: {found:?}");
                } else {
                    assert_eq!(at.locate(upper), Ok(inside(upper)), "{context}");
                    let time = upper.next_up();
                    let outside = Slot::Between {
                        after: index,
                        margin: -distance(time, upper),
                    };
                    assert_eq!(at.locate(time), Ok(outside), "{context}");
                }
                // The instant itself, with the bits a frame would carry.
                let Ok(Slot::OnTime { instant: found, .. }) = at.locate(instant) else {
                    panic!("{context}: the instant is not on time");
                };
                assert_eq!(found.to_bits(), instant.to_bits(), "{context}");
                windows += 1;
            }
        }
    }
    assert_eq!(windows, 6 * 5 * 5 * 9);
}

/// The definition, over every window of a short cadence.
fn by_counting(ends: &[(f64, f64)], half: bool, time: f64) -> (bool, u64) {
    let begun = ends.iter().take_while(|&&(lower, _)| lower <= time).count() - 1;
    let on_time = half || time <= ends[begun].1;
    (on_time, begun as u64)
}

#[test]
fn the_search_agrees_with_every_window_counted() {
    let (mut on_time, mut between) = (0, 0);
    for (t0, period) in STARTS
        .into_iter()
        .flat_map(|t0| PERIODS.map(|period| (t0, period)))
    {
        for (tolerance, seconds) in tolerances(period) {
            let at = cadence(t0, period, t0 + period * 30.0, tolerance);
            let half = matches!(tolerance, Tolerance::Half);
            let ends: Vec<(f64, f64)> = (0..40)
                .map(|index| {
                    (
                        exact::lower(t0, period, seconds, index),
                        exact::upper(t0, period, seconds, index),
                    )
                })
                .collect();
            for step in 0..480_u32 {
                // Sixteen places in each period, and one unit either side.
                let time = t0 + period * (f64::from(step) / 16.0);
                for time in [time.next_down(), time, time.next_up()] {
                    if time < ends[0].0 {
                        assert_eq!(at.locate(time), Err(BeforeStart));
                        continue;
                    }
                    let (inside, index) = by_counting(&ends, half, time);
                    match at.locate(time) {
                        Ok(Slot::OnTime { index: found, .. }) => {
                            assert!(inside && found == index, "{at:?} {time}");
                            on_time += 1;
                        }
                        Ok(Slot::Between { after, margin }) => {
                            assert!(!inside && after == index, "{at:?} {time}");
                            assert!(margin < 0.0, "{at:?} {time}");
                            between += 1;
                        }
                        Err(error) => panic!("{at:?} {time}: {error}"),
                    }
                }
            }
        }
    }
    assert!(on_time > 50_000 && between > 50_000, "{on_time} {between}");
}

#[test]
fn margins_measure_to_the_nearer_end() {
    let quarter = Cadence::new(0.0, 60.0, 3_600.0).unwrap();
    let on_time = |index, instant, margin| {
        Ok(Slot::OnTime {
            index,
            instant,
            margin,
        })
    };
    let between = |after, margin| Ok(Slot::Between { after, margin });
    assert_eq!(quarter.locate(60.0), on_time(1, 60.0, 15.0));
    assert_eq!(quarter.locate(50.0), on_time(1, 60.0, 5.0));
    assert_eq!(quarter.locate(74.0), on_time(1, 60.0, 1.0));
    assert_eq!(quarter.locate(76.0), between(1, -1.0));
    assert_eq!(quarter.locate(90.0), between(1, -15.0));
    assert_eq!(quarter.locate(102.0), between(1, -3.0));
    let half = quarter.with_tolerance(Tolerance::Half).unwrap();
    assert_eq!(half.locate(60.0), on_time(1, 60.0, 30.0));
    assert_eq!(half.locate(89.0), on_time(1, 60.0, 1.0));
    assert_eq!(half.locate(90.0), on_time(2, 120.0, 0.0));
    assert_eq!(half.locate(-30.0), on_time(0, 0.0, 0.0));
    let exact = quarter.with_tolerance(Tolerance::Seconds(0.0)).unwrap();
    assert_eq!(exact.locate(60.0), on_time(1, 60.0, 0.0));
    assert_eq!(exact.locate(61.0), between(1, -1.0));
}

#[test]
fn a_time_outside_the_cadence_is_refused_with_the_reason() {
    for (tolerance, seconds) in tolerances(60.0) {
        let at = cadence(120.0, 60.0, 600.0, tolerance);
        let start = 120.0 - seconds;
        assert!(matches!(at.locate(start), Ok(Slot::OnTime { .. })));
        assert_eq!(at.locate(start.next_down()), Err(BeforeStart));
        assert_eq!(at.locate(f64::MIN), Err(BeforeStart));
        assert!(matches!(at.locate(600.0), Ok(Slot::OnTime { .. })));
        assert_eq!(at.locate(600.0_f64.next_up()), Err(PastHorizon));
        assert_eq!(at.locate(f64::MAX), Err(PastHorizon));
        for time in [f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(at.locate(time), Err(NotFinite));
        }
    }
}

/// A million frames of each long run: every nominal stamp is found again at zero tolerance, and a
/// late reading gives the same stamp back.
#[test]
fn a_million_stamps_on_a_large_clock_are_each_found_again() {
    for t0 in [1.7e9, 1_099_511_627_776.0] {
        for period in [0.1, 1.0 / 3.0, 60.0] {
            let horizon = t0 + period * 1.1e6;
            let quarter = Cadence::new(t0, period, horizon).unwrap();
            let exact = quarter.with_tolerance(Tolerance::Seconds(0.0)).unwrap();
            let mut previous = f64::NEG_INFINITY;
            for k in 0..1_000_000 {
                let stamp = quarter.instant(k).unwrap();
                assert!(previous < stamp, "{t0} {period} {k}");
                previous = stamp;
                let found = Slot::OnTime {
                    index: k,
                    instant: stamp,
                    margin: 0.0,
                };
                assert_eq!(exact.locate(stamp), Ok(found));
                let late = quarter.locate(stamp + period * 0.2).unwrap();
                assert!(
                    matches!(late, Slot::OnTime { index, instant, .. }
                        if index == k && instant.to_bits() == stamp.to_bits()),
                    "{t0} {period} {k}: {late:?}"
                );
            }
        }
    }
}
