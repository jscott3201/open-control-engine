//! What only the crate can see: its copy of the frame-time limit, the clock check on its own, and
//! how far the window search walks from its estimate.

extern crate std;

use super::{Cadence, CadenceError, MAX_FRAME_TIME_MAGNITUDE, Slot, Tolerance};

#[test]
fn the_frame_time_limit_is_the_facades() {
    assert_eq!(
        MAX_FRAME_TIME_MAGNITUDE.to_bits(),
        oce_api::MAX_FRAME_TIME_MAGNITUDE.to_bits()
    );
}

/// The clock check at the half, on a cadence that [`Cadence::new`] did not see first: `new` checks
/// the quarter's windows, which needs twice the period, so nothing built through it comes near.
#[test]
fn instants_at_the_half_need_four_units_between_them() {
    // The unit is 2^-22 s at 1.7e9 s and one second at 2^52 s.
    for (horizon, unit) in [(1.7e9, 2.0_f64.powi(-22)), (2.0_f64.powi(52), 1.0)] {
        let check = |period: f64| {
            Cadence {
                t0: horizon,
                period,
                horizon,
                tolerance: period / 2.0,
                half: true,
                last: 0,
            }
            .resolved()
        };
        assert!(check(4.0 * unit).is_ok());
        assert_eq!(
            check((4.0 * unit).next_down()),
            Err(CadenceError::Resolution)
        );
    }
}

/// A fixed stream of 64-bit words (SplitMix64).
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        word ^ (word >> 31)
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> T {
        options[usize::try_from(self.next() % options.len() as u64).unwrap()]
    }

    /// From 0 up to 1.
    #[allow(clippy::cast_precision_loss)] // 53 bits are exact.
    fn fraction(&mut self) -> f64 {
        (self.next() >> 11) as f64 / 2.0_f64.powi(53)
    }
}

/// A cadence where rounding is at its worst: the period a few units of the largest time, and the
/// start and the horizon at either end of the range those units hold to, so the index is as large
/// as it can be. The scale runs from far below a second to the frame-time limit.
fn coarse_clock(stream: &mut Stream) -> Option<Cadence> {
    let top = 2.0_f64.powi(stream.pick(&[-60, 0, 12, 31, 53, 200, 1022]));
    let unit = top / 2.0_f64.powi(53);
    let near_top = top - unit * stream.pick(&[1.0, 2.0, 3.0, 4.0, 5.0, 8.0, 13.0, 64.0]);
    let t0 = match stream.next() % 4 {
        0 | 1 => -near_top,
        2 => 0.0,
        _ => top * stream.fraction(),
    };
    let horizon = match stream.next() % 4 {
        0 => t0 + (near_top - t0) * stream.fraction(),
        _ => near_top,
    };
    let fine = 1.0 + stream.pick(&[0.0, f64::EPSILON, 1.0 / 3.0, 0.7]);
    let period = unit * stream.pick(&[8.0, 9.0, 10.0, 11.0, 12.0, 15.0, 17.0, 1e3, 1e9]) * fine;
    let tolerance = match stream.next() % 5 {
        0 => Tolerance::Quarter,
        1 | 2 => Tolerance::Half,
        3 => Tolerance::Seconds(0.0),
        _ => Tolerance::Seconds(period / 2.0 - 2.0 * unit),
    };
    Cadence::new(t0, period, horizon)
        .and_then(|cadence| cadence.with_tolerance(tolerance))
        .ok()
}

/// A time not before the first window: at or beside the start of a window the search may confuse with
/// its neighbours, at the horizon, at or beside the end of the last window, past it, or anywhere.
fn time_from(cadence: &Cadence, stream: &mut Stream) -> f64 {
    let start = cadence.lower(0);
    let end = cadence.end(cadence.last);
    let anywhere = start + (end - start) * stream.fraction();
    let time = match stream.next() % 6 {
        0 => anywhere,
        1 => cadence.horizon,
        2 => stream.pick(&[end.next_down(), end, end.next_up()]),
        3 => end + cadence.period * stream.pick(&[0.5, 1.0, 1e3, 1e30]),
        _ => {
            let index = cadence.estimate(anywhere) + stream.next() % 2;
            let begin = cadence.lower(index);
            stream.pick(&[begin.next_down(), begin, begin.next_up()])
        }
    };
    time.clamp(start, f64::MAX)
}

#[test]
fn the_window_search_walks_at_most_one_step_from_its_estimate() {
    let mut stream = Stream(0x00ca_de9c);
    let (mut up, mut down, mut highest) = (0_u32, 0_u32, 0);
    for _ in 0..400_000 {
        let Some(cadence) = coarse_clock(&mut stream) else {
            continue;
        };
        let time = time_from(&cadence, &mut stream);
        let (estimate, found) = (cadence.estimate(time), cadence.last_begun(time));
        assert!(
            estimate.abs_diff(found) <= 1,
            "{cadence:?} at {time:e}: from {estimate} to {found}"
        );
        // What the walk must end at: the last window that begins at or before the time.
        assert!(cadence.lower(found) <= time);
        assert!(found == cadence.last || time < cadence.lower(found + 1));
        up += u32::from(found > estimate);
        down += u32::from(found < estimate);
        highest = highest.max(found);
    }
    // The bound is reached both ways, and the indices went as high as a cadence can have them.
    assert!(up > 1_000 && down > 1_000, "{up} up, {down} down");
    assert!(highest > 1 << 50, "{highest}");
}

/// `new` finds the last instant with the same search, before it knows where the cadence ends.
#[test]
fn the_last_instant_is_the_largest_at_or_before_the_horizon() {
    let mut stream = Stream(0x1a57_1057);
    let (mut walked, mut on_it, mut cut) = (0_u32, 0_u32, 0_u32);
    for _ in 0..400_000 {
        let Some(cadence) = coarse_clock(&mut stream) else {
            continue;
        };
        let last = cadence.last;
        assert!(cadence.nominal(last) <= cadence.horizon, "{cadence:?}");
        assert!(cadence.horizon < cadence.nominal(last + 1), "{cadence:?}");
        let endless = Cadence {
            last: u64::MAX,
            ..cadence
        };
        let (estimate, found) = (
            endless.estimate(cadence.horizon),
            endless.last_begun(cadence.horizon),
        );
        assert!(estimate.abs_diff(found) <= 1, "{cadence:?}");
        walked += u32::from(estimate != found);
        on_it += u32::from(cadence.nominal(last).to_bits() == cadence.horizon.to_bits());
        cut += u32::from(found > last);
    }
    assert!(
        walked > 1_000 && on_it > 1_000 && cut > 1_000,
        "{walked} walked, {on_it} on an instant, {cut} in the first half of a window"
    );
}

/// The contract of the horizon where rounding is at its worst, the last window's end in the next
/// binade included.
#[test]
fn every_index_located_has_an_instant_and_nothing_past_the_horizon_is_before_the_last() {
    let mut stream = Stream(0x0e0d_0f17);
    let (mut on_last, mut past, mut across) = (0_u32, 0_u32, 0_u32);
    for _ in 0..400_000 {
        let Some(cadence) = coarse_clock(&mut stream) else {
            continue;
        };
        let last = cadence.nominal(cadence.last);
        let end = cadence.end(cadence.last);
        // The last instant is in its own window, so a late reading of it can be on time.
        assert!(last <= end && !(cadence.half && last == end), "{cadence:?}");
        across += u32::from(ulp(end) > ulp(cadence.horizon));
        let time = time_from(&cadence, &mut stream);
        match cadence.locate(time) {
            Ok(Slot::OnTime { index, instant, .. }) => {
                assert_eq!(cadence.instant(index), Ok(instant), "{cadence:?} {time:e}");
                assert!(instant <= cadence.horizon, "{cadence:?} {time:e}");
                on_last += u32::from(index == cadence.last);
            }
            Ok(Slot::Between { after, .. }) => assert!(after < cadence.last, "{cadence:?}"),
            Err(error) => {
                assert_eq!(error, CadenceError::PastHorizon, "{cadence:?} {time:e}");
                assert!(last <= time, "{cadence:?} {time:e}");
                past += 1;
            }
        }
    }
    assert!(
        on_last > 10_000 && past > 10_000 && across > 1_000,
        "{on_last} in the last window, {past} past it, {across} ends in the next binade"
    );
}

/// The estimate is close at any distance, so a year or 2^40 periods of silence cost no more.
#[test]
fn the_search_after_a_long_gap_walks_no_further() {
    let year = 366.0 * 86_400.0;
    for (period, horizon) in [
        (1.0, year),
        (60.0, 60.0 * 2.0_f64.powi(41)),
        (1.0 / 3.0, 1e9),
    ] {
        let cadence = Cadence::new(0.0, period, horizon).unwrap();
        let past = [2.0 * horizon, 1e300, f64::MAX];
        let within = [0.0, period, horizon / 2.0, horizon.next_down(), horizon];
        for time in within.into_iter().chain(past) {
            let walk = cadence.estimate(time).abs_diff(cadence.last_begun(time));
            assert!(walk <= 1, "{walk} steps to {time} at {period}");
        }
    }
}

fn ulp(value: f64) -> f64 {
    value.abs().next_up() - value.abs()
}
