//! Typed `CDL.*.Sources.Pulse` goldens derived from the Buildings source equations.

use crate::oracle::{Golden, Sample, ValueKind};
use crate::pulse_lattice::pulse_high;

/// The reference rule of the `CDL.Logical.Sources.Pulse` goldens that state the timing: the
/// source's lattice, and the rule a frame decides its cell by (issue #910).
const LATTICE_RULE: &str = "Buildings Logical/Sources/Pulse.mo: sample(t0,period) walks the lattice a+k*period from a=round(mod(shift,period),n=6), y true on [a+k*period, a+(k+width)*period) for every whole k; a frame t decides its cell by the pulse lattice rule (issue #910): x=(t-a)/period+tol, tol=min(1e-9+4*ulp(max(|t|,|a|))/period, width/4, (1-width)/4), y true when x-floor(x)<width";

/// The `unix_time` scenario: cells of 0.9 s, a third of each true, on 0.3 s frames from
/// 1767225600 s (2026-01-01 on a Unix-time clock).
const UNIX_TIME_WIDTH: f64 = 1.0 / 3.0;
const UNIX_TIME_PERIOD: f64 = 0.9;
const UNIX_TIME_START: f64 = 1_767_225_600.0;
const UNIX_TIME_FRAME: f64 = 0.3;
const UNIX_TIME_FRAMES: i32 = 30;

/// The `unix_time` scenario's frame times: `start + k * 0.3`, each the nearest `f64` to its
/// instant (a test checks it).
fn unix_time_frames() -> Vec<f64> {
    (0..UNIX_TIME_FRAMES)
        .map(|k| UNIX_TIME_START + f64::from(k) * UNIX_TIME_FRAME)
        .collect()
}

fn b(x: bool) -> Sample {
    Sample::Boolean(x)
}

fn r(x: f64) -> Sample {
    Sample::Real(x)
}

fn i(x: i64) -> Sample {
    Sample::Integer(x)
}

/// Build Logical/Reals/Integers `Sources.Pulse` goldens.
pub fn goldens() -> Vec<Golden> {
    let mut out = Vec::new();

    {
        let time = vec![-1.4, -1.0, 0.0, 0.6, 1.0, 2.6, 3.0, 9.0, 10.6];
        let width = 0.2;
        let period = 2.0;
        let shift = 0.6;
        let samples = time
            .iter()
            .copied()
            .map(|t| b(logical_pulse_y(t, width, period, shift)))
            .collect();
        out.push(Golden::new(
            "CDL.Logical.Sources.Pulse",
            "y",
            ValueKind::Boolean,
            time,
            samples,
            "width=0.2, period=2, shift=0.6; negative start, exact rising and falling boundaries",
            LATTICE_RULE,
        ));
    }

    {
        let time = vec![0.0, 0.1, 0.49, 0.5, 2.1, 2.5, 4.1, 4.5];
        let width = 0.2;
        let period = 2.0;
        let shift = -1.9;
        let samples = time
            .iter()
            .copied()
            .map(|t| b(logical_pulse_y(t, width, period, shift)))
            .collect();
        out.push(
            Golden::new(
                "CDL.Logical.Sources.Pulse",
                "y",
                ValueKind::Boolean,
                time,
                samples,
                "scenario=negative_shift_folded; width=0.2, period=2, shift=-1.9",
                "Modelica mod(shift,period) folds negative shifts into the positive period interval; falling boundary is exclusive",
            )
            .with_scenario("negative_shift_folded"),
        );
    }

    {
        let time = vec![-10.0, -1.4, -1.0, 0.0, 0.6, 1.0, 2.6, 9.0];
        let width = 1.0;
        let period = 2.0;
        let shift = 0.6;
        let samples = time
            .iter()
            .copied()
            .map(|t| b(logical_pulse_y(t, width, period, shift)))
            .collect();
        out.push(
            Golden::new(
                "CDL.Logical.Sources.Pulse",
                "y",
                ValueKind::Boolean,
                time,
                samples,
                "scenario=width_one; width=1, period=2, shift=0.6",
                "width=1 yields coincident periodic false/true sample times; the first when-branch keeps y true",
            )
            .with_scenario("width_one"),
        );
    }

    {
        let time = unix_time_frames();
        let samples = time
            .iter()
            .copied()
            .map(|t| b(logical_pulse_y(t, UNIX_TIME_WIDTH, UNIX_TIME_PERIOD, 0.0)))
            .collect();
        out.push(
            Golden::new(
                "CDL.Logical.Sources.Pulse",
                "y",
                ValueKind::Boolean,
                time,
                samples,
                "scenario=unix_time; width=1/3, period=0.9, shift=0; 0.3 s frames from 1767225600 s (2026-01-01 on a Unix-time clock), each the nearest f64 to its instant; the clock-unit term of the tolerance decides frames 1, 4, 7, 10, 12, 16, 19, 22, 25 and 27 (counted from 0), which the 1e-9 term alone reads the other way",
                LATTICE_RULE,
            )
            .with_scenario("unix_time"),
        );
    }

    {
        let time = vec![0.0, 0.5, 1.0, 1.5, 2.0];
        let amplitude = 2.0;
        let width = 0.5;
        let period = 1.0;
        let shift = 0.0;
        let offset = 0.2;
        let samples = time
            .iter()
            .copied()
            .map(|t| r(real_pulse_y(t, amplitude, width, period, shift, offset)))
            .collect();
        out.push(Golden::new(
            "CDL.Reals.Sources.Pulse",
            "y",
            ValueKind::Real,
            time,
            samples,
            "amplitude=2, width=0.5, period=1, shift=0, offset=0.2",
            "Buildings Reals/Sources/Pulse.mo composite: Logical.Sources.Pulse -> BooleanToReal(realTrue=offset+amplitude, realFalse=offset)",
        ));
    }

    {
        let time = vec![0.0, 0.25, 0.75, 1.25];
        let amplitude = 3_i64;
        let width = 0.5;
        let period = 1.0;
        let shift = -1.25;
        let offset = -2_i64;
        let samples = time
            .iter()
            .copied()
            .map(|t| i(integer_pulse_y(t, amplitude, width, period, shift, offset)))
            .collect();
        out.push(Golden::new(
            "CDL.Integers.Sources.Pulse",
            "y",
            ValueKind::Integer,
            time,
            samples,
            "amplitude=3, width=0.5, period=1, shift=-1.25, offset=-2",
            "Buildings Integers/Sources/Pulse.mo composite: Logical.Sources.Pulse -> BooleanToInteger(integerTrue=offset+amplitude, integerFalse=offset)",
        ));
    }

    out
}

fn real_pulse_y(t: f64, amplitude: f64, width: f64, period: f64, shift: f64, offset: f64) -> f64 {
    if logical_pulse_y(t, width, period, shift) {
        offset + amplitude
    } else {
        offset
    }
}

fn integer_pulse_y(
    t: f64,
    amplitude: i64,
    width: f64,
    period: f64,
    shift: f64,
    offset: i64,
) -> i64 {
    if logical_pulse_y(t, width, period, shift) {
        offset + amplitude
    } else {
        offset
    }
}

/// `Pulse.mo`'s output at `t`: true on `[a + k * period, a + (k + width) * period)` for every
/// integer `k`, with `a = round(mod(shift, period), 6)`, the first instant the source computes
/// (`round(integer(time/period)*period + mod(shift,period), n=6)`) for a run starting in
/// `[0, period)`; its later `sample(t0, period)` instants are `a + k * period`, not rounded one
/// by one. The frame decides its cell by the pulse lattice's rule (`crate::pulse_lattice`, issue
/// #910). A `width` of 1 is always true.
fn logical_pulse_y(t: f64, width: f64, period: f64, shift: f64) -> bool {
    if width >= 1.0 {
        return true;
    }
    let anchor = buildings_round_six(modelica_mod(shift, period));
    pulse_high(t, anchor, period, width)
}

fn modelica_mod(x: f64, y: f64) -> f64 {
    x - (x / y).floor() * y
}

/// `Buildings.Utilities.Math.Functions.round(x, n=6)`: `floor(x*1e6 + 0.5)/1e6` for `x > 0`,
/// otherwise `ceil(x*1e6 - 0.5)/1e6` (half away from zero). Also `VariablePulse`'s cycle start
/// (`crate::pulse_lattice::rounded_cycle_high`).
pub(crate) fn buildings_round_six(x: f64) -> f64 {
    const FACTOR: f64 = 1_000_000.0;
    if x > 0.0 {
        (x * FACTOR + 0.5).floor() / FACTOR
    } else {
        (x * FACTOR - 0.5).ceil() / FACTOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pulse_lattice::pulse_high_without_clock_units;

    /// Issue #910: 6 * 0.3 is a rounding short of the fourth cell's start at 1.8 s. Compared raw
    /// against that start rounded to six decimals, the frame read as in the third cell.
    #[test]
    fn a_frame_a_rounding_short_of_a_cell_start_opens_the_pulse() {
        let frames: Vec<bool> = (0..12)
            .map(|k| logical_pulse_y(f64::from(k) * 0.3, 0.5, 0.6, 0.0))
            .collect();
        let expected: Vec<bool> = (0..12).map(|k| k % 2 == 0).collect();
        assert_eq!(frames, expected);
    }

    /// The golden row this rule moved: -1.0 is the exclusive fall of the cell [-1.4, -1.0). An
    /// f64 evaluation of the source's `t1 = -1.4 + 0.4` is -0.9999999999999999 and reads true
    /// there; the lattice reads the frame on the fall.
    #[test]
    fn the_fall_of_the_negative_cell_is_exclusive() {
        assert_eq!(-1.4 + 0.2 * 2.0, -0.9999999999999999);
        assert!(logical_pulse_y(-1.4, 0.2, 2.0, 0.6));
        assert!(!logical_pulse_y(-1.0, 0.2, 2.0, 0.6));
    }

    /// A shift off the microsecond grid anchors the lattice at its fold rounded to six decimals.
    #[test]
    fn the_phase_is_the_folded_shift_rounded_to_six_decimals() {
        for shift in [0.300_000_4, -0.699_999_6] {
            let y: Vec<bool> = [0.299_999_9, 0.3, 0.799_999_9, 0.8]
                .iter()
                .map(|&t| logical_pulse_y(t, 0.5, 1.0, shift))
                .collect();
            assert_eq!(y, [false, true, true, false], "shift {shift}");
        }
    }

    /// The `unix_time` golden pins the clock-unit term: every frame is the nearest `f64` to its
    /// instant and reads as the frame it names (the first of every three true), and the `1e-9`
    /// term alone reads ten of them the other way, two starts read false and eight falls true.
    #[test]
    fn the_clock_unit_term_decides_frames_of_the_unix_time_golden() {
        let frames = unix_time_frames();
        for (k, &t) in (0_i64..).zip(&frames) {
            let tenths = 17_672_256_000_i64 + 3 * k;
            let instant = format!("{}.{}", tenths / 10, tenths % 10);
            assert_eq!(instant.parse::<f64>(), Ok(t), "frame {k}");
        }
        let y: Vec<bool> = frames
            .iter()
            .map(|&t| logical_pulse_y(t, UNIX_TIME_WIDTH, UNIX_TIME_PERIOD, 0.0))
            .collect();
        let named: Vec<bool> = (0..frames.len()).map(|k| k % 3 == 0).collect();
        assert_eq!(y, named);
        let anchor = buildings_round_six(modelica_mod(0.0, UNIX_TIME_PERIOD));
        let decided: Vec<usize> = frames
            .iter()
            .enumerate()
            .filter(|&(k, &t)| {
                pulse_high_without_clock_units(t, anchor, UNIX_TIME_PERIOD, UNIX_TIME_WIDTH) != y[k]
            })
            .map(|(k, _)| k)
            .collect();
        assert_eq!(decided, [1, 4, 7, 10, 12, 16, 19, 22, 25, 27]);
    }
}
