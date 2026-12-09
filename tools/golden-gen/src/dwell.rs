//! The expiry rule of the dwell-time classes, restated for the oracles (issue #883, design note
//! `docs/design/dwell-expiry-tolerance.md`, section 6).
//!
//! A class that waits a duration `d` has run when its `value` has reached its `target`, or is
//! short of it by no more than a tolerance:
//!
//! ```text
//! value >= target   or   target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)
//! ```
//!
//! with `t` the frame time and `ulp(x)` the distance from `|x|` to the next larger `f64`. A
//! duration that is not positive and finite takes no tolerance. This is the generator's own
//! copy, written from the note and not read from `oce-blocks`: the same operations in the same
//! order, so an oracle and the engine answer alike on the same pair. Each oracle applies it to
//! the pair its own recurrence compares (an elapsed time from an entry time, a summed timer, a
//! stored expiry); that independence of form is kept.

/// Whether a dwell of authored duration `duration` (seconds) has expired at frame time `t`
/// (seconds), `value` and `target` being the oracle's own pair. The exact `value >= target`
/// for a zero, negative, NaN or infinite `duration` and for a non-finite gap or scale.
pub(crate) fn dwell_reached(value: f64, target: f64, duration: f64, t: f64) -> bool {
    if value >= target {
        return true;
    }
    if duration.is_nan() || duration <= 0.0 || duration == f64::INFINITY {
        return false;
    }
    let gap = target - value;
    let scale = if t.abs() > target.abs() {
        t.abs()
    } else {
        target.abs()
    };
    if !gap.is_finite() || !scale.is_finite() {
        return false;
    }
    let relative = 1e-9 * duration;
    let units = 4.0 * ulp(scale);
    let sum = relative + units;
    let cap = 0.25 * duration;
    gap <= if sum < cap { sum } else { cap }
}

/// The distance from `|x|` to the next larger `f64`, read from the exponent field: `2^-1074`
/// for zero and the subnormals, `2^(E - 1075)` for a normal `x` with biased exponent `E`. The
/// pulse lattice's copy (`crate::pulse_lattice`, issue #910) takes its unit term from here.
pub(crate) fn ulp(x: f64) -> f64 {
    let exponent = (x.to_bits() >> 52) & 0x7ff;
    if exponent <= 52 {
        f64::from_bits(1 << exponent.saturating_sub(1))
    } else {
        f64::from_bits((exponent - 52) << 52)
    }
}

/// A host clock that cannot hold its instants: the nearest `f64` to `1.7e9 + k / 10` seconds,
/// for `frames` frames. At that magnitude one unit is 2.4e-7 s, so `n` frames after frame `k`
/// the elapsed time is short of `n / 10` s for about half of the `k`, and an oracle comparing
/// exactly then answers a frame late. The per-oracle tests of issue #883 drive each recurrence
/// on this clock.
#[cfg(test)]
pub(crate) fn epoch_tenth_second_clock(frames: usize) -> Vec<f64> {
    (0..frames as u64)
        .map(|k| (17_000_000_000 + k) as f64 / 10.0)
        .collect()
}

/// Which pair an oracle compares, for counting the dwells an exact comparison would end late.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) enum Pair {
    /// An elapsed time (from an entry time, or a summed timer) against the duration.
    Elapsed,
    /// The frame time against a stored expiry, `entry + duration`.
    Expiry,
}

/// A host clock that adds its period: 0.1 s added `k` times to 1e6 s. Each addition rounds, and
/// over 6000 frames the clock is 1.4e-7 s short of 600 s. The 600 s holds are tested here: on
/// [`epoch_tenth_second_clock`] 600 s is a whole number of units of the clock, so every
/// elapsed time over 6000 frames is exact and no comparison is late.
#[cfg(test)]
pub(crate) fn summed_tenth_second_clock(frames: usize) -> Vec<f64> {
    let mut t = 1_000_000.0;
    (0..frames)
        .map(|_| {
            let now = t;
            t += 0.1;
            now
        })
        .collect()
}

/// The per-oracle test of issue #883: on `clock(frames)`, a 0.1 s frame clock, a dwell of `n`
/// frames (authored as `n / 10` s) armed at frame `arm` must be seen to end at frame
/// `arm + n`, for each `n` in `frames` and each of 60 arming frames.
/// `expiry_frame(clock, arm, duration)` drives one oracle's own recurrence and answers the
/// frame at which it shows the expiry.
///
/// Also requires that an exact comparison of the oracle's `pair` would have been a frame late
/// for at least an eighth of the arming frames, so an oracle left exact fails here. Which `n`
/// that holds for depends on the pair: at 1.7e9 s a frame is 419430.4 units of the clock, so an
/// elapsed time is short where `0.4 * n` has a fraction below a half (1, 3, 6 frames) and a
/// stored expiry rounds up where it is above (2, 4, 9 frames).
#[cfg(test)]
pub(crate) fn assert_each_dwell_ends_at_its_named_frame_on(
    clock: fn(usize) -> Vec<f64>,
    pair: Pair,
    frames: &[usize],
    expiry_frame: impl Fn(&[f64], usize, f64) -> Option<usize>,
) {
    const ARMS: usize = 60;
    for &n in frames {
        let clock = clock(ARMS + n + 12);
        let duration = n as f64 / 10.0;
        let mut exact_is_late = 0;
        for arm in 1..=ARMS {
            let (start, end) = (clock[arm], clock[arm + n]);
            exact_is_late += usize::from(match pair {
                Pair::Elapsed => end - start < duration,
                Pair::Expiry => end < start + duration,
            });
            assert_eq!(
                expiry_frame(&clock, arm, duration),
                Some(arm + n),
                "a dwell of {n} frames armed at frame {arm}"
            );
        }
        assert!(exact_is_late >= ARMS / 8, "{n} frames: {exact_is_late}");
    }
}

/// [`assert_each_dwell_ends_at_its_named_frame_on`] the [`epoch_tenth_second_clock`], at the
/// frame counts where the exact comparison of `pair` is late.
#[cfg(test)]
pub(crate) fn assert_each_dwell_ends_at_its_named_frame(
    pair: Pair,
    expiry_frame: impl Fn(&[f64], usize, f64) -> Option<usize>,
) {
    let frames: &[usize] = match pair {
        Pair::Elapsed => &[1, 3, 6],
        Pair::Expiry => &[2, 4, 9],
    };
    assert_each_dwell_ends_at_its_named_frame_on(
        epoch_tenth_second_clock,
        pair,
        frames,
        expiry_frame,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases this copy and the engine's helper both answer. The generator links no engine
    /// crate, so the two copies of the rule are bound by data both read: the same file,
    /// checked here and by `dwell_tests` in `oce-blocks`.
    const SHARED_CASES: &str = include_str!("../dwell_expiry_cases.txt");

    /// One row of [`SHARED_CASES`]: `value`, `target`, `duration` and `t`, the expected answer
    /// and the label.
    fn shared_case(line: &str) -> ([f64; 4], bool, &str) {
        let fields: Vec<&str> = line.splitn(6, ' ').collect();
        assert_eq!(fields.len(), 6, "{line}");
        let operand = |field: &str| {
            let hex = field.strip_prefix("0x").expect("a hex bit pattern");
            f64::from_bits(u64::from_str_radix(hex, 16).expect("a 64-bit pattern"))
        };
        let expected = match fields[4] {
            "true" => true,
            "false" => false,
            other => panic!("an answer, not {other:?}"),
        };
        let operands = [
            operand(fields[0]),
            operand(fields[1]),
            operand(fields[2]),
            operand(fields[3]),
        ];
        (operands, expected, fields[5].trim())
    }

    #[test]
    fn the_copy_answers_every_case_of_the_table_the_engine_shares() {
        let mut answers = [0_u32; 2];
        for line in SHARED_CASES
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let ([value, target, duration, t], expected, label) = shared_case(line);
            assert_eq!(
                dwell_reached(value, target, duration, t),
                expected,
                "{label}"
            );
            answers[usize::from(expected)] += 1;
        }
        assert!(answers[0] >= 12 && answers[1] >= 12, "{answers:?}");
    }

    #[test]
    fn the_unit_is_the_gap_to_the_next_larger_magnitude() {
        let values = [
            0.0,
            f64::from_bits(1),
            f64::MIN_POSITIVE,
            0.1,
            1.0,
            -1.0,
            600.0,
            1.7e9,
            1e300,
        ];
        for x in values {
            let magnitude = f64::abs(x);
            assert_eq!(ulp(x), magnitude.next_up() - magnitude, "{x:e}");
        }
        assert_eq!(ulp(f64::MAX), 2.0_f64.powi(971));
    }

    #[test]
    fn the_edge_the_cap_and_the_exact_durations_are_as_the_note_states() {
        // Four units of the clock and 1e-9 of the duration, summed.
        let t = 1.7e9_f64;
        let unit = t.next_up() - t;
        let tolerance = 1e-9 * 60.0 + 4.0 * unit;
        assert!(dwell_reached(60.0 - tolerance, 60.0, 60.0, t));
        assert!(!dwell_reached(
            60.0 - tolerance - 60.0 * f64::EPSILON,
            60.0,
            60.0,
            t
        ));
        // The cap: a dwell armed half its duration from a rounded expiry has not run.
        let armed = 1.0_f64.next_down();
        assert_eq!(armed + f64::EPSILON, 1.0);
        assert!(!dwell_reached(armed, 1.0, f64::EPSILON, armed));
        // No tolerance for a duration that is not positive and finite, or a NaN operand.
        for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(!dwell_reached(1.0_f64.next_down(), 1.0, duration, 1.0));
            assert!(dwell_reached(1.0, 1.0, duration, 1.0));
        }
        assert!(dwell_reached(1.0_f64.next_down(), 1.0, 1.0, 1.0));
        assert!(!dwell_reached(f64::NAN, 1.0, 1.0, 1.0));
        assert!(!dwell_reached(1.0, f64::NAN, 1.0, 1.0));
    }

    #[test]
    fn the_test_clocks_are_within_the_tolerance_of_every_dwell_they_time() {
        let clock = epoch_tenth_second_clock(200);
        for n in [1, 2, 3, 4, 6, 9] {
            for k in 0..100 {
                let gap = n as f64 / 10.0 - (clock[k + n] - clock[k]);
                assert!(gap.abs() < 1.5 * 2.4e-7);
            }
        }
        // 600 s is exact on that clock, and a rounding short on the summed one.
        let clock = epoch_tenth_second_clock(6100);
        assert!((0..100).all(|k| clock[k + 6000] - clock[k] == 600.0));
        let clock = summed_tenth_second_clock(6100);
        for k in 0..100 {
            let gap = 600.0 - (clock[k + 6000] - clock[k]);
            assert!(gap > 1e-7 && gap < 2e-7, "{gap:e}");
        }
    }
}
