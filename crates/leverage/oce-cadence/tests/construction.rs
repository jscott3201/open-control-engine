//! What a cadence refuses when it is built, each error on both sides of its boundary, and the
//! promise that follows: once built, no time from its start to its horizon is refused.

use oce_api::MAX_FRAME_TIME_MAGNITUDE as LIMIT;
use oce_cadence::CadenceError::{
    BeforeStart, Horizon, NotFinite, PastHorizon, Period, Resolution, Start, Tolerance as Range,
};
use oce_cadence::{Cadence, CadenceError, Slot, Tolerance};

const NOT_FINITE: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
/// One second is the unit in the last place of every time from here to twice this.
const UNIT_OF_ONE: f64 = 4_503_599_627_370_496.0; // 2^52
/// UNIX epoch seconds of late 2023, and the unit in the last place there: 2^-22 s.
const EPOCH: f64 = 1.7e9;
const EPOCH_UNIT: f64 = 1.0 / 4_194_304.0;

fn refused(t0: f64, period: f64, horizon: f64) -> Option<CadenceError> {
    Cadence::new(t0, period, horizon).err()
}

/// The refusal of `seconds` as the tolerance of a cadence that is sound at the quarter.
fn refused_tolerance(t0: f64, period: f64, horizon: f64, seconds: f64) -> Option<CadenceError> {
    let quarter = Cadence::new(t0, period, horizon).unwrap();
    quarter.with_tolerance(Tolerance::Seconds(seconds)).err()
}

#[test]
fn the_start_is_a_time_the_engine_accepts() {
    for t0 in [0.0, -0.0, EPOCH, -EPOCH] {
        assert_eq!(refused(t0, 60.0, t0 + 3_600.0), None);
    }
    assert_eq!(refused(LIMIT, LIMIT / 2.0, LIMIT), None);
    assert_eq!(refused(-LIMIT, LIMIT / 2.0, LIMIT), None);
    for t0 in [LIMIT.next_up(), -LIMIT.next_up(), f64::MAX, f64::MIN] {
        assert_eq!(refused(t0, LIMIT / 2.0, LIMIT), Some(Start), "{t0:e}");
    }
    for t0 in NOT_FINITE {
        assert_eq!(refused(t0, 60.0, 3_600.0), Some(Start), "{t0}");
    }
}

#[test]
fn the_period_is_above_zero_and_within_the_limit() {
    assert_eq!(refused(0.0, LIMIT, LIMIT), None);
    for period in [0.0, -0.0, -60.0, -f64::from_bits(1), LIMIT.next_up()] {
        assert_eq!(refused(0.0, period, 3_600.0), Some(Period), "{period:e}");
    }
    // The smallest number above zero is a period, but nothing is four units wide there.
    assert_eq!(refused(0.0, f64::from_bits(1), 0.0), Some(Resolution));
    for period in NOT_FINITE {
        assert_eq!(refused(0.0, period, 3_600.0), Some(Period), "{period}");
    }
}

#[test]
fn the_horizon_runs_from_the_first_instant_to_the_limit() {
    assert_eq!(refused(0.0, 60.0, 0.0), None);
    assert_eq!(refused(100.0, 60.0, 100.0), None);
    assert_eq!(refused(0.0, LIMIT / 4.0, LIMIT), None);
    assert_eq!(refused(100.0, 60.0, 100.0_f64.next_down()), Some(Horizon));
    assert_eq!(refused(0.0, LIMIT / 4.0, LIMIT.next_up()), Some(Horizon));
    for horizon in NOT_FINITE {
        assert_eq!(refused(0.0, 60.0, horizon), Some(Horizon), "{horizon}");
    }
}

#[test]
fn a_tolerance_in_seconds_is_at_least_zero_and_below_half_the_period() {
    let tolerance = |seconds| refused_tolerance(0.0, 60.0, 0.0, seconds);
    assert_eq!(tolerance(0.0), None);
    assert_eq!(tolerance(-0.0), None);
    assert_eq!(tolerance(-f64::from_bits(1)), Some(Range));
    assert_eq!(tolerance(30.0), Some(Range));
    // Just below the half the windows are too close for the clock, a different refusal. Two units
    // below it they are four units apart.
    assert_eq!(tolerance(30.0_f64.next_down()), Some(Resolution));
    assert_eq!(tolerance(30.0_f64.next_down().next_down()), None);
    for seconds in NOT_FINITE {
        assert_eq!(tolerance(seconds), Some(Range), "{seconds}");
    }
}

#[test]
fn windows_four_units_apart_are_resolved_and_no_closer() {
    // At the quarter half a period lies between two windows, so the period needs eight units.
    for (t0, unit) in [(EPOCH, EPOCH_UNIT), (UNIT_OF_ONE, 1.0)] {
        let horizon = t0 + 1_000.0;
        assert_eq!(refused(t0, 8.0 * unit, horizon), None);
        assert_eq!(
            refused(t0, (8.0 * unit).next_down(), horizon),
            Some(Resolution)
        );
        // A tolerance in seconds: 60 s periods with four units between the windows.
        let widest = 30.0 - 2.0 * unit;
        assert_eq!(refused_tolerance(t0, 60.0, horizon, widest), None);
        assert_eq!(
            refused_tolerance(t0, 60.0, horizon, widest.next_up()),
            Some(Resolution)
        );
    }
}

#[test]
fn the_unit_is_the_one_at_the_largest_time_of_the_cadence() {
    let top = 2.0 * UNIT_OF_ONE;
    // The horizon decides: from 2^53 on, the unit is two seconds.
    assert_eq!(refused(0.0, 8.0, top - 1.0), None);
    assert_eq!(refused(0.0, 8.0, top), Some(Resolution));
    assert_eq!(refused(0.0, 16.0, top), None);
    // The start of the first window decides: two seconds before `t0`, and past 2^53 when `t0` is
    // not.
    assert_eq!(refused(-(top - 3.0), 8.0, 0.0), None);
    assert_eq!(refused(-(top - 1.0), 8.0, 0.0), Some(Resolution));
    // A wider tolerance moves that start, so the check runs again: at four seconds the first of
    // these two begins at -2^53 and the second one second later.
    assert_eq!(
        refused_tolerance(-(top - 4.0), 12.0, 0.0, 4.0),
        Some(Resolution)
    );
    assert_eq!(refused_tolerance(-(top - 5.0), 12.0, 0.0, 4.0), None);
    // Eight units at the quarter are four at the half even where the unit doubles.
    let half = Cadence::new(-(top - 3.0), 8.0, 0.0)
        .and_then(|cadence| cadence.with_tolerance(Tolerance::Half));
    assert!(half.is_ok());
}

#[test]
fn the_first_condition_that_does_not_hold_is_the_one_reported() {
    let nan = f64::NAN;
    assert_eq!(refused(nan, nan, nan), Some(Start));
    assert_eq!(refused(0.0, nan, nan), Some(Period));
    assert_eq!(refused(0.0, 1e-30, -1.0), Some(Horizon));
    assert_eq!(refused(EPOCH, 1e-30, EPOCH), Some(Resolution));
    // The tolerance comes before the clock.
    assert_eq!(refused_tolerance(0.0, 60.0, 0.0, 31.0), Some(Range));
}

#[test]
fn a_refused_tolerance_leaves_the_cadence_as_it_was() {
    let cadence = Cadence::new(0.0, 60.0, 600.0).unwrap();
    assert!(cadence.with_tolerance(Tolerance::Seconds(30.0)).is_err());
    assert_eq!(Ok(cadence), Cadence::new(0.0, 60.0, 600.0));
    // Back to the default from any other tolerance is the default.
    let half = cadence.with_tolerance(Tolerance::Half).unwrap();
    assert_ne!(half, cadence);
    assert_eq!(half.with_tolerance(Tolerance::Quarter), Ok(cadence));
}

#[test]
fn no_cadence_reaches_an_index_that_f64_cannot_hold() {
    // The longest cadence there is: the period at its eight units, from one end of the range those
    // units hold to, to the other. Scaling by a power of two changes nothing.
    let top = 2.0 * UNIT_OF_ONE;
    let longest = Cadence::new(-(top - 3.0), 8.0, top - 1.0).unwrap();
    let last = (1_u64 << 51) - 1;
    assert_eq!(longest.instant(last), Ok(top - 5.0));
    assert_eq!(longest.instant(last + 1), Err(PastHorizon));
    // So 2^53, the last index `f64` holds with all its neighbours, is far past every horizon.
    for k in [1 << 53, (1 << 53) + 1, u64::MAX] {
        assert_eq!(longest.instant(k), Err(PastHorizon));
    }
}

#[test]
fn an_instant_at_the_limit_is_accepted_and_one_past_it_is_not() {
    let cadence = Cadence::new(0.0, LIMIT / 4.0, LIMIT).unwrap();
    assert_eq!(cadence.instant(4), Ok(LIMIT));
    assert_eq!(cadence.instant(5), Err(PastHorizon));
    // A product too large for `f64` is past the horizon too.
    let widest = Cadence::new(0.0, LIMIT, LIMIT).unwrap();
    assert_eq!(widest.instant(u64::MAX), Err(PastHorizon));
    let single = Cadence::new(LIMIT, LIMIT / 2.0, LIMIT).unwrap();
    assert_eq!(single.instant(0), Ok(LIMIT));
    assert_eq!(single.instant(1), Err(PastHorizon));
}

#[test]
fn an_instant_is_refused_by_the_horizon_and_not_by_the_window_the_horizon_is_in() {
    let on_an_instant = Cadence::new(0.0, 60.0, 120.0).unwrap();
    assert_eq!(on_an_instant.instant(2), Ok(120.0));
    assert_eq!(on_an_instant.instant(3), Err(PastHorizon));
    // The horizon cuts window 2, [105, 135], before its instant. A reading there is on time, and
    // the instant it belongs to is the one time a cadence gives that lies past its horizon.
    let before_it = Cadence::new(0.0, 60.0, 110.0).unwrap();
    assert_eq!(before_it.instant(2), Err(PastHorizon));
    assert_eq!(
        before_it.locate(110.0),
        Ok(Slot::OnTime {
            index: 2,
            instant: 120.0,
            margin: 5.0
        })
    );
}

/// Cadences of every kind the constructors accept, the extremes among them, each with the start of
/// its first window and its horizon.
fn sound_cadences() -> Vec<(Cadence, f64, f64)> {
    let top = 2.0 * UNIT_OF_ONE;
    let spans = [
        (0.0, 60.0, 3_600.0),
        (0.0, 60.0, 0.0),
        (-0.0, 0.1, 1e3),
        (-7_200.0, 1.0 / 3.0, 7_200.0),
        (30.0, 60.0, 3.2e9),
        (EPOCH, 60.0, EPOCH + 1e9),
        (EPOCH, 8.0 * EPOCH_UNIT, EPOCH + 1.0),
        (UNIT_OF_ONE, 8.0, UNIT_OF_ONE + 1e6),
        (-(top - 3.0), 8.0, top - 1.0),
        (-LIMIT, LIMIT / 2.0, LIMIT),
        (0.0, LIMIT, LIMIT),
        (LIMIT, LIMIT / 3.0, LIMIT),
        (0.0, f64::from_bits(8), f64::from_bits(1_000)),
    ];
    let mut cadences = Vec::new();
    for (t0, period, horizon) in spans {
        let quarter = Cadence::new(t0, period, horizon).unwrap();
        cadences.push((quarter, t0 - period / 4.0, horizon));
        let half = quarter.with_tolerance(Tolerance::Half).unwrap();
        cadences.push((half, t0 - period / 2.0, horizon));
        for seconds in [0.0, period / 8.0, period / 3.0] {
            if let Ok(cadence) = quarter.with_tolerance(Tolerance::Seconds(seconds)) {
                cadences.push((cadence, t0 - seconds, horizon));
            }
        }
    }
    cadences
}

#[test]
fn a_built_cadence_refuses_no_time_from_its_start_to_its_horizon() {
    let mut tried = 0;
    for (cadence, start, horizon) in sound_cadences() {
        for time in NOT_FINITE {
            assert_eq!(cadence.locate(time), Err(NotFinite), "{cadence:?}");
        }
        let first = cadence.locate(start);
        assert!(
            matches!(first, Ok(Slot::OnTime { index: 0, .. })),
            "{cadence:?}: {first:?}"
        );
        assert_eq!(cadence.locate(start.next_down()), Err(BeforeStart));
        assert_eq!(cadence.locate(horizon.next_up()), Err(PastHorizon));
        for step in 0..=1_000_u32 {
            let share = f64::from(step) / 1_000.0;
            // Weighted ends, because the widest span is half of `f64::MAX`.
            let time = start * (1.0 - share) + horizon * share;
            for time in [time.next_down(), time, time.next_up()] {
                let time = time.clamp(start, horizon);
                match cadence.locate(time) {
                    Ok(Slot::OnTime { margin, .. }) => assert!(margin >= 0.0, "{cadence:?}"),
                    Ok(Slot::Between { margin, .. }) => assert!(margin < 0.0, "{cadence:?}"),
                    Err(error) => panic!("{cadence:?} refuses {time:e}: {error}"),
                }
                tried += 1;
            }
        }
    }
    assert!(tried > 150_000, "{tried}");
}

#[test]
fn every_error_says_something_of_its_own() {
    let errors = [
        Start,
        Period,
        Range,
        Horizon,
        Resolution,
        CadenceError::Gap,
        NotFinite,
        BeforeStart,
        PastHorizon,
    ];
    let mut texts: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert!(texts.iter().all(|text| !text.is_empty()));
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), errors.len());
    let boxed: Box<dyn std::error::Error> = Box::new(Start);
    assert_eq!(boxed.to_string(), Start.to_string());
}
