//! Where a time falls: both ends of every window to the last place, against window ends worked out
//! in exact integer arithmetic, and the whole search against every window counted.

#[path = "support/exact.rs"]
mod exact;

use exact::Exact;
use oce_cadence::CadenceError::{BeforeStart, NotFinite, PastHorizon};
use oce_cadence::{Cadence, Slot, Tolerance, seconds_from_nanos};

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
            let last = exact::last_index(t0, period, t0 + period * 3e6);
            for index in [0, 1, 2, 3, 7, 600, 86_400, 1_000_003, last - 1, last] {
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
                    // A shared end belongs to the later window, if the cadence has one.
                    let found = at.locate(upper);
                    let later = matches!(found, Ok(Slot::OnTime { index: later, margin, .. })
                        if later == index + 1 && margin == 0.0);
                    let past = found == Err(PastHorizon);
                    assert!(
                        later != past && past == (index == last),
                        "{context}: {found:?}"
                    );
                } else {
                    assert_eq!(at.locate(upper), Ok(inside(upper)), "{context}");
                    let time = upper.next_up();
                    let outside = if index == last {
                        Err(PastHorizon)
                    } else {
                        Ok(Slot::Between {
                            after: index,
                            margin: -distance(time, upper),
                        })
                    };
                    assert_eq!(at.locate(time), outside, "{context}");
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
    assert_eq!(windows, 6 * 5 * 5 * 10);
}

/// The definition, over every window of a short cadence and some beyond it: whether the time is on
/// time, and the window it is in or after. Nothing for a time past the last window's end.
fn by_counting(ends: &[(f64, f64)], last: u64, half: bool, time: f64) -> Option<(bool, u64)> {
    let begun = ends.iter().take_while(|&&(lower, _)| lower <= time).count() - 1;
    let on_time = half || time <= ends[begun].1;
    let index = begun as u64;
    (index < last || (index == last && on_time)).then_some((on_time, index))
}

#[test]
fn the_search_agrees_with_every_window_counted() {
    let (mut on_time, mut between, mut past) = (0, 0, 0);
    for (t0, period) in STARTS
        .into_iter()
        .flat_map(|t0| PERIODS.map(|period| (t0, period)))
    {
        for (tolerance, seconds) in tolerances(period) {
            // Half a period after an instant, or on one.
            let horizon = t0 + period * if seconds > 0.0 { 30.5 } else { 30.0 };
            let at = cadence(t0, period, horizon, tolerance);
            let last = exact::last_index(t0, period, horizon);
            let half = matches!(tolerance, Tolerance::Half);
            let ends: Vec<(f64, f64)> = (0..40)
                .map(|index| {
                    (
                        exact::lower(t0, period, seconds, index),
                        exact::upper(t0, period, seconds, index),
                    )
                })
                .collect();
            for step in 0..528_u32 {
                // Sixteen places in each period, and one unit either side.
                let time = t0 + period * (f64::from(step) / 16.0);
                for time in [time.next_down(), time, time.next_up()] {
                    if time < ends[0].0 {
                        assert_eq!(at.locate(time), Err(BeforeStart));
                        continue;
                    }
                    let counted = by_counting(&ends, last, half, time);
                    match at.locate(time) {
                        Ok(Slot::OnTime { index, .. }) => {
                            assert_eq!(counted, Some((true, index)), "{at:?} {time}");
                            on_time += 1;
                        }
                        Ok(Slot::Between { after, margin }) => {
                            assert_eq!(counted, Some((false, after)), "{at:?} {time}");
                            assert!(margin < 0.0, "{at:?} {time}");
                            between += 1;
                        }
                        Err(error) => {
                            assert_eq!(error, PastHorizon, "{at:?} {time}");
                            assert_eq!(counted, None, "{at:?} {time}");
                            past += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(
        on_time > 50_000 && between > 50_000 && past > 5_000,
        "{on_time} {between} {past}"
    );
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

/// Why a zero tolerance is for stamps: an ideal clock that counts nanoseconds reads each instant of
/// a 0.1 s period as the nearest number to it, and `k * 0.1` is often the number beside that.
#[test]
fn at_zero_tolerance_a_perfect_clock_is_not_always_on_time() {
    let quarter = Cadence::new(0.0, 0.1, 1e3).unwrap();
    let zero = quarter.with_tolerance(Tolerance::Seconds(0.0)).unwrap();
    let on_time = |at: &Cadence, k: i128| {
        let reading = seconds_from_nanos(k * 100_000_000);
        matches!(at.locate(reading), Ok(Slot::OnTime { .. }))
    };
    assert!(on_time(&zero, 2) && !on_time(&zero, 3));
    let late = (0..1_000).filter(|&k| !on_time(&zero, k)).count();
    assert_eq!(late, 352);
    assert!((0..1_000).all(|k| on_time(&quarter, k)));
}

#[test]
fn a_time_outside_the_cadence_is_refused_with_the_reason() {
    for (tolerance, seconds) in tolerances(60.0) {
        let at = cadence(120.0, 60.0, 600.0, tolerance);
        let start = 120.0 - seconds;
        assert!(matches!(at.locate(start), Ok(Slot::OnTime { .. })));
        assert_eq!(at.locate(start.next_down()), Err(BeforeStart));
        assert_eq!(at.locate(f64::MIN), Err(BeforeStart));
        // The last instant is on the horizon, and its window ends after it.
        let half = matches!(tolerance, Tolerance::Half);
        let end = 600.0 + seconds;
        let end = if half { end.next_down() } else { end };
        let last = at.locate(end);
        assert!(
            matches!(last, Ok(Slot::OnTime { index: 8, instant, .. }) if instant == 600.0),
            "{last:?}"
        );
        assert_eq!(at.locate(end.next_up()), Err(PastHorizon));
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
