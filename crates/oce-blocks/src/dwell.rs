//! The expiry rule of the dwell-time classes (issue #883, design note
//! `docs/design/dwell-expiry-tolerance.md`, owner rulings of 2026-12-04).
//!
//! A class that waits a duration `d` decides that it has run by comparing a `value` with a
//! `target`: the frame time with a stored expiry (`Integers.Stage`), or an elapsed time with `d`
//! (`Logical.Timer`, `TrueDelay`, `TrueFalseHold`, `Proof`, `TimerAccumulating`,
//! `TrueHoldWithReset` and `VariablePulse`'s hold). A host frame clock whose period is not a
//! power of two cannot hold its instants exactly, so the frame a whole-frame duration names is
//! often a rounding short of the computed expiry, and an exact comparison then answers one frame
//! late. [`dwell_reached_with_probe`] is the one comparison all of those classes make instead:
//!
//! ```text
//! value >= target   or   target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)
//! ```
//!
//! One class also asks whether a dwell had run *before* the frame: `TimerAccumulating` at the
//! frame where its input falls. [`dwell_passed_before`] answers it with the same tolerance: a
//! `value` within it of `target`, on either side, is taken as reached at the frame, not before.
//!
//! In both, `t` is the frame time and `ulp(x)` the distance from `|x|` to the next larger `f64`. The
//! term in `d` covers a clock whose rate is slightly off and a summed timer's own rounding; the
//! four units cover the rounding of the instants themselves, at any magnitude; the cap keeps a
//! dwell that has just been armed from being inside its own tolerance. A duration that is not
//! positive and finite takes no tolerance, so `Stage`'s `holdDuration = 0` latches exactly as
//! `Stage.mo` does.
//!
//! Every operation is an IEEE-754 comparison, subtraction, addition or multiplication, or an
//! integer shift on the bit pattern: no division, no library function, no fused multiply-add.
//! The result is therefore the same bit on every target.

use crate::numeric::Expression;
/// The tolerance's term in the authored duration, as a factor: `1e-9 * d`.
const RELATIVE: f64 = 1e-9;

/// The tolerance's term in units in the last place of the larger of `|t|` and `|target|`.
const UNITS: f64 = 4.0;

/// The cap on the tolerance as a factor of the authored duration: `d / 4`. With it a dwell armed
/// at `t` with `target = fl(t + d) != t` is never inside its own tolerance, because
/// `target - t >= d / 2` (design note, section 2.3).
const CAP: f64 = 0.25;

/// Whether a dwell of authored duration `duration` (seconds) has expired at frame time `t`
/// (seconds): `value` has reached `target`, or is short of it by no more than the tolerance.
///
/// `value` and `target` are the class's own pair, in seconds: the frame time and the stored
/// expiry, or an elapsed time and the duration.
///
/// The answer is the exact `value >= target` whenever `duration` is zero, negative, NaN or
/// `+inf`, and whenever the gap `target - value` or the scale `max(|t|, |target|)` is not finite
/// (a NaN operand, an expiry that overflowed). It is therefore false for a NaN `value` or
/// `target`, as the exact comparison is. Wherever the exact comparison is true this is true.
///
/// On a clock at or above zero the answer, once true, stays true as `value` grows with `t`. On a
/// negative clock the scale shrinks toward zero, so that does not hold across a power of two
/// (design note, section 2.4). Never panics.
#[cfg(test)]
pub(crate) fn dwell_reached(value: f64, target: f64, duration: f64, t: f64) -> bool {
    dwell_reached_with_probe(crate::numeric::Probe::default(), value, target, duration, t)
}

/// Observe the gap only when the expiry decision uses the tolerance.
pub(crate) fn dwell_reached_with_probe(
    probe: crate::numeric::Probe<'_>,
    value: f64,
    target: f64,
    duration: f64,
    t: f64,
) -> bool {
    if value >= target {
        return true;
    }
    if !takes_tolerance(duration) {
        return false;
    }
    let gap = probe.real(Expression::DwellGap, target - value);
    within_tolerance(gap, target, duration, t)
}

/// Whether a dwell of authored duration `duration` (seconds) had expired before the frame at `t`
/// (seconds), not only at it: `value` is past `target` by more than the tolerance.
///
/// The operands are those of [`dwell_reached_with_probe`]. A dwell whose expiry coincides with
/// the frame answers false here and true there, so on a frame clock that cannot hold its instants
/// the two agree on which frame the expiry belongs to. The answer is the exact `value > target`
/// where that rule takes no tolerance, and false for a NaN operand. Never panics.
pub(crate) fn dwell_passed_before(value: f64, target: f64, duration: f64, t: f64) -> bool {
    value > target
        && !(takes_tolerance(duration) && within_tolerance(value - target, target, duration, t))
}

/// Whether the rule has a tolerance for `duration`: only for a positive, finite one.
fn takes_tolerance(duration: f64) -> bool {
    duration > 0.0 && duration < f64::INFINITY
}

/// Whether a distance `gap >= 0` from `target` is within the tolerance at frame time `t`.
fn within_tolerance(gap: f64, target: f64, duration: f64, t: f64) -> bool {
    let scale = if t.abs() > target.abs() {
        t.abs()
    } else {
        target.abs()
    };
    if !gap.is_finite() || !scale.is_finite() {
        return false;
    }
    let relative = RELATIVE * duration;
    let units = UNITS * ulp(scale);
    let sum = relative + units;
    let cap = CAP * duration;
    gap <= if sum < cap { sum } else { cap }
}

/// The distance from `|x|` to the next larger `f64`, for finite `x`: `2^-1074` for zero and the
/// subnormals, and `2^(E - 1075)` for a normal `x` with biased exponent field `E`.
///
/// Read from the exponent field, so it is integer arithmetic on the bit pattern and stays finite
/// at `f64::MAX` (`2^971`), where `next_up(|x|) - |x|` would not. The pulse lattice
/// (`crate::pulse_lattice`, issue #910) takes its unit term from here too.
pub(crate) fn ulp(x: f64) -> f64 {
    let exponent = (x.to_bits() >> 52) & 0x7ff;
    if exponent <= 52 {
        f64::from_bits(1 << exponent.saturating_sub(1))
    } else {
        f64::from_bits((exponent - 52) << 52)
    }
}

#[cfg(test)]
pub(crate) fn ulp_for_tests(x: f64) -> f64 {
    ulp(x)
}
