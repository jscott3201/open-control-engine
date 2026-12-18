//! The pulse lattice of `Sources.Pulse` and of `VariablePulse`'s cycle window, restated for the
//! oracles (issue #910, owner ruling of 2026-12-06; design note
//! `docs/design/dwell-expiry-tolerance.md`, section 4.2).
//!
//! Both classes are a pulse train on cells one `period` long that start at `anchor + k * period`
//! for every integer `k`, true for the first `width` of each period, rising edge inclusive and
//! falling edge exclusive. A frame decides which cell it lies in and how far into it with a
//! tolerance in units of a cell:
//!
//! ```text
//! tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)
//! x   = (t - anchor) / period + tol
//! high when x - floor(x) < width
//! ```
//!
//! with `ulp(x)` the distance from `|x|` to the next larger `f64` (`crate::dwell::ulp`). This is
//! the generator's own copy, written from the note and not read from `oce-blocks`: the same
//! operations in the same order, so an oracle and the engine answer alike on the same frame. The
//! two copies are bound by `pulse_lattice_cases.txt`, which both answer in a test.
//!
//! `VariablePulse`'s cycle rounds each start as its source does (issue #1179):
//! `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)` and `t_end = t_sta + u*period`.
//! [`rounded_cycle_high`] picks the cell `k = floor(x)` as above and compares the frame's position
//! with the start moved by the rounding, `shift = (round(k * period, 6) - k * period) / period`:
//! true when `0 <= (x - k) - shift < width`. A width of 1 or more takes a cap of a quarter of a
//! cell. The two copies of that rule are bound by `variable_pulse_cycle_cases.txt`. This copy is a
//! restatement of the engine's rule, not an independent oracle of the source: the `VariablePulse`
//! tests check it against `VariablePulse.mo`'s formula in seconds on the frames of its goldens.

use crate::dwell::ulp;
use crate::source_pulse::buildings_round_six;

/// Whether frame time `t` (seconds) lies in the true stretch of its cell of the lattice anchored
/// at `anchor` (seconds) with cell length `period` (seconds) and true fraction `width`. Callers
/// make `0 < width < 1`. False for a `t` or an `anchor` that is not finite, and for a `period`
/// that is not finite or not positive (`VariablePulse`'s adjusted period `max(period,
/// 2.02 * minTruFalHol)` overflows to `+inf` for a minimum hold above about 8.9e307 s, where the
/// source's `integer((time-t0)/period)*period` is `0 * inf`, NaN, and its cycle is false).
pub(crate) fn pulse_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    if !t.is_finite() || !anchor.is_finite() {
        return false;
    }
    if !period.is_finite() || period <= 0.0 {
        return false;
    }
    let scale = if t.abs() > anchor.abs() {
        t.abs()
    } else {
        anchor.abs()
    };
    let units = 4.0 * ulp(scale) / period;
    let sum = 1e-9 + units;
    let cap_high = 0.25 * width;
    let cap_low = 0.25 * (1.0 - width);
    let cap = if cap_high < cap_low {
        cap_high
    } else {
        cap_low
    };
    let tolerance = if sum < cap { sum } else { cap };
    let x = (t - anchor) / period + tolerance;
    x - x.floor() < width
}

/// Whether frame time `t` (seconds) lies in `VariablePulse`'s cycle window `[t_sta, t_end)` of its
/// cell of the lattice anchored at `anchor` (seconds) with cell length `period` (seconds) and true
/// fraction `width`, the cell's start rounded to six decimals as the source rounds it. Callers
/// make `width` positive and not NaN; `+inf` is allowed. False where [`pulse_high`] is false for a
/// `t`, `anchor` or `period` that is not valid, and for a cell start whose rounding overflows
/// (`k * period * 1e6` past `f64::MAX`), where the source's start is infinite.
pub(crate) fn rounded_cycle_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    if !t.is_finite() || !anchor.is_finite() {
        return false;
    }
    if !period.is_finite() || period <= 0.0 {
        return false;
    }
    let scale = if t.abs() > anchor.abs() {
        t.abs()
    } else {
        anchor.abs()
    };
    let units = 4.0 * ulp(scale) / period;
    let sum = 1e-9 + units;
    let cap = if width < 1.0 {
        let cap_high = 0.25 * width;
        let cap_low = 0.25 * (1.0 - width);
        if cap_high < cap_low {
            cap_high
        } else {
            cap_low
        }
    } else {
        0.25
    };
    let tolerance = if sum < cap { sum } else { cap };
    let x = (t - anchor) / period + tolerance;
    let cell = x.floor();
    let whole = cell * period;
    let shift = (buildings_round_six(whole) - whole) / period;
    let position = (x - cell) - shift;
    (0.0..width).contains(&position)
}

/// The rule without its clock-unit term: the `1e-9` index tolerance alone, capped as
/// [`pulse_high`] caps it, for finite operands. The goldens that pin the unit term (the
/// `unix_time` scenarios) assert in a test that this reads some of their frames the other way.
#[cfg(test)]
pub(crate) fn pulse_high_without_clock_units(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    let cap_high = 0.25 * width;
    let cap_low = 0.25 * (1.0 - width);
    let cap = if cap_high < cap_low {
        cap_high
    } else {
        cap_low
    };
    let tolerance = if 1e-9 < cap { 1e-9 } else { cap };
    let x = (t - anchor) / period + tolerance;
    x - x.floor() < width
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases this copy and the engine's helper both answer. The generator links no engine
    /// crate, so the two copies of the rule are bound by data both read: the same file, checked
    /// here and by `pulse_lattice_tests` in `oce-blocks`.
    const SHARED_CASES: &str = include_str!("../pulse_lattice_cases.txt");

    /// One row of [`SHARED_CASES`]: `t`, `anchor`, `period` and `width`, the expected answer and
    /// the label.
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
            let ([t, anchor, period, width], expected, label) = shared_case(line);
            assert_eq!(pulse_high(t, anchor, period, width), expected, "{label}");
            answers[usize::from(expected)] += 1;
        }
        assert!(answers[0] >= 16 && answers[1] >= 12, "{answers:?}");
    }

    /// The rounded cycle's cases, which this copy and the engine's helper both answer.
    const CYCLE_CASES: &str = include_str!("../variable_pulse_cycle_cases.txt");

    #[test]
    fn the_rounded_cycle_answers_every_case_of_the_table_the_engine_shares() {
        let mut answers = [0_u32; 2];
        for line in CYCLE_CASES
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let ([t, anchor, period, width], expected, label) = shared_case(line);
            assert_eq!(
                rounded_cycle_high(t, anchor, period, width),
                expected,
                "{label}"
            );
            answers[usize::from(expected)] += 1;
        }
        assert!(answers[0] >= 16 && answers[1] >= 16, "{answers:?}");
    }

    /// Where every `k * period` is a multiple of 1e-6 s that rounds to itself, the rounded cycle
    /// is the plain lattice: 0.25 s cells and their quarter points from -500 s to 500 s.
    #[test]
    fn the_rounded_cycle_is_the_plain_lattice_where_the_rounding_moves_nothing() {
        for anchor in [0.0, -3.25, 7.5] {
            for quarter in -8000..8000_i32 {
                let t = anchor + f64::from(quarter) / 16.0;
                for width in [0.25, 0.5, 0.75] {
                    assert_eq!(
                        rounded_cycle_high(t, anchor, 0.25, width),
                        pulse_high(t, anchor, 0.25, width),
                        "t {t}, anchor {anchor}, width {width}"
                    );
                }
            }
        }
    }

    #[test]
    fn frames_of_a_tenth_and_a_third_of_a_second_open_and_close_cells_where_they_name() {
        // 0.1 s frames on cells of 0.3 s, a third of them true, from time zero and from a year
        // and 1.7e9 s in: frame k is true when k mod 3 is 0.
        for start in [0_i64, 315_360_000, 17_000_000_000] {
            let anchor = start as f64 / 10.0;
            for k in 0..3000_i64 {
                let t = (start + k) as f64 / 10.0;
                assert_eq!(
                    pulse_high(t, anchor, 0.3, 1.0 / 3.0),
                    k % 3 == 0,
                    "from {anchor}: frame {k} at {t}"
                );
            }
        }
        // 1/3 s frames on cells of 2/3 s, half of them true.
        for k in 0..3000_i64 {
            let t = k as f64 / 3.0;
            assert_eq!(pulse_high(t, 0.0, 2.0 / 3.0, 0.5), k % 2 == 0, "frame {k}");
        }
    }
}
