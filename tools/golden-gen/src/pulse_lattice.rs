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

use crate::dwell::ulp;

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
