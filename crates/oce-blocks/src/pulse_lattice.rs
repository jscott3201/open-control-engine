//! The pulse lattice of `Sources.Pulse` and of `VariablePulse`'s cycle window (issue #910, owner
//! ruling of 2026-12-06; design note `docs/design/dwell-expiry-tolerance.md`, section 4.2).
//!
//! Both classes are a pulse train on a lattice: cells one `period` long that start at
//! `anchor + k * period` for every integer `k`, each high for its first `width` of a period and
//! low for the rest, rising edge inclusive and falling edge exclusive. At a frame time `t` the
//! question is which cell `t` lies in and how far into it. A host frame clock whose period is not
//! a power of two (0.1 s, 0.3 s, 1/3 s) cannot hold its instants exactly, so the frame that should
//! open or close a cell is often a rounding short of it, and a plain floor of
//! `(t - anchor) / period` then answers one frame late. [`pulse_high_with_probe`] answers with a tolerance
//! in units of a cell:
//!
//! ```text
//! tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)
//! x   = (t - anchor) / period + tol
//! high when x - floor(x) < width
//! ```
//!
//! with `ulp(x)` the distance from `|x|` to the next larger `f64` (`crate::dwell::ulp`).
//!
//! - `1e-9` is the relative part of the periodic family's index tolerance.
//! - Four units of the clock, the dwell rule's term (issue #883), cover the rounding of the
//!   instants and of the quotient at any magnitude: one unit is 3.7e-9 s at 31,536,000 s and
//!   2.4e-7 s at 1.7e9 s, far more than `1e-9` of a sub-second period. Measured in a float-exact
//!   port at 0.1, 0.2, 0.3 and 1/3 s frames, from starts between -1.7e9 and 1.7e9 s, on clocks
//!   whose instants are the nearest `f64`, `t0 + k * dt` or `k * dt`: of 957 million frames the
//!   `1e-9` term alone read 33.9 million wrong (none near time zero), the capped rule none.
//! - The cap keeps each stretch, high and low, longer than its own tolerance, as the dwell rule's
//!   `d / 4` keeps a dwell just armed from having expired: a frame exactly at a cell's start reads
//!   high and one exactly at its fall reads low, however narrow the stretch, down to a few units
//!   of the quotient `(t - anchor) / period`, below which the quotient's own rounding decides. A
//!   stretch a few units wide therefore takes a tolerance of a quarter of itself and degrades
//!   toward the exact comparison; a width that underflows a quarter of itself takes none.
//!
//! **Cost.** A frame up to `tol * period` before an edge counts as on it: at most
//! `1e-9 * period + 4 * ulp(max(|t|, |anchor|))`, which is 9.5e-7 s at 1.7e9 s. **Limit.** A host
//! that adds the frame period (`t += dt`) runs a clock whose error grows with every frame; no
//! rounding tolerance covers that drift, and it is the host's (`docs/host-responsibilities.md`).
//!
//! **`VariablePulse` rounds each cycle start** (issue #1179). `VariablePulse.mo`'s cycle writes
//! its start as `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)` and its end as
//! `t_end = t_sta + u*period`, with `Buildings.Utilities.Math.Functions.round` rounding half away
//! from zero. [`rounded_cycle_high_with_probe`] answers that cycle by the same rule: the frame
//! picks its cell `k = floor(x)` as above, then compares its position with the cell's start moved
//! by the source's rounding of `k * period`:
//!
//! ```text
//! shift    = (round(k * period, 6) - k * period) / period
//! position = (x - k) - shift
//! high when 0 <= position < width
//! ```
//!
//! So a frame up to the tolerance before the rounded start or the rounded end counts as on it, as
//! a frame does before an edge of the plain lattice: where the tolerance's cost in seconds,
//! `1e-9 * period + 4 * ulp(max(|t|, |anchor|))`, exceeds the rounding's move, the frame on
//! `anchor + k * period` before a start moved later reads true, where the source reads false (from
//! about 2^29 s of clock for a third of a microsecond, or at a period above about 333 s), and a
//! frame that close before an end moved later reads false where the source reads true. Where
//! the rounding moves nothing the answer
//! is the plain lattice's, bit for bit. Where it moves a start later (`k * period` of 2/3 s
//! starts at 0.666667 s), a frame between `t0 + k * period` and the rounded start reads false, as
//! the source's `time >= t_sta` does; where it moves a start earlier, the cell still begins at
//! `t0 + k * period`, where the source's `integer` steps, and ends early. `Sources.Pulse` rounds
//! only its anchor and keeps [`pulse_high_with_probe`].
//!
//! Every operation is an IEEE-754 comparison, addition, subtraction, multiplication or division,
//! `floor` or `ceil` (exact), or an integer shift on the bit pattern, so the answer is the same bit
//! on every target. The periodic family (`SampleTrigger`, the sampled `Discrete` classes) keeps its
//! own index rule evaluated at the boundary (`crate::sample_lattice`, issue #919).

use crate::discrete_sampled::buildings_round_six;
use crate::dwell::ulp;
use crate::math;
use crate::numeric::Expression;
use crate::numeric::Probe;
use crate::sample_lattice::RELATIVE;

/// The tolerance's term in units in the last place of the larger of `|t|` and `|anchor|`.
const UNITS: f64 = 4.0;

/// The cap on the tolerance as a factor of the narrower of the high and the low stretch.
const CAP: f64 = 0.25;

/// Whether frame time `t` (seconds) lies in the high stretch of its cell of the lattice anchored at
/// `anchor` (seconds) with cell length `period` (seconds) and high fraction `width`.
///
/// The callers' guards make `0 < width < 1`. `Sources.Pulse`'s guard makes `period` positive and
/// finite; `VariablePulse`'s adjusted period, `max(period, 2.02 * minTruFalHol)`, is `+inf` for a
/// minimum hold above about 8.9e307 s. A `period` that is not finite, or not positive, reads low,
/// as the source's cycle does there: its `integer((time-t0)/period)*period` is `0 * inf`, NaN, so
/// no frame lies in `[t_sta, t_end)`. A `t` or an `anchor` that is not finite reads low, and so
/// does a quotient `(t - anchor) / period` that overflows. Where the quotient's magnitude reaches
/// `2^52` its fraction is 0 and every frame reads high: the lattice cannot be resolved there (a
/// period below about `|t| * 2^-52`). Never panics.
pub(crate) fn pulse_high_with_probe(
    t: f64,
    anchor: f64,
    period: f64,
    width: f64,
    probe: Probe<'_>,
) -> bool {
    if !t.is_finite() || !anchor.is_finite() {
        return false;
    }
    if !period.is_finite() || period <= 0.0 {
        return false;
    }
    let tolerance = tolerance_with_probe(t, anchor, period, width, probe);
    let elapsed = probe.real(Expression::TimeSinceAnchor, t - anchor);
    let index = probe.real(Expression::CycleIndex, elapsed / period);
    let x = index + tolerance;
    x - math::floor(x) < width
}

/// Whether frame time `t` (seconds) lies in the true window of its cycle of `VariablePulse`'s
/// cycle lattice anchored at `anchor` (seconds), cycle length `period` (seconds) and true fraction
/// `width`: the source's `[t_sta, t_end)` with `t_sta = anchor + round(k * period, 6)` and
/// `t_end = t_sta + width * period`, each edge with the lattice's tolerance (module docs).
///
/// The caller's guards make `width` positive, `+inf` included, and not NaN; a `width` of 1 or more
/// takes the cap of a quarter of a cell, since the cycle has no low stretch of its own there. The
/// window is then the whole cell except where the rounding opens a gap: a frame before a start
/// the rounding moved later reads false at any width, and at a `width` below
/// `1 + |shift|` a frame after a rounded end that came early does too, as the source's
/// comparisons read them. A `t` or an `anchor` that is not finite, a `period` that is not finite
/// or not positive and an overflowed quotient read low, as in [`pulse_high_with_probe`]; so does a
/// cell whose start `k * period` is too large to round, above about 1.8e302 s, whose
/// `k * period * 1e6` overflows (the source's start is then infinite and its cycle false). Past
/// `2^52` cells the lattice cannot be resolved: the fraction is 0 and the answer follows the
/// rounding error of the start. The probe observes `ClockTolerance` (at every width, `1` and
/// more included), `TimeSinceAnchor`, `CycleIndex`, `WholePeriods` and `ScaledPhase`; under
/// checked execution a non-finite value at any of them is a typed fault. Never panics.
pub(crate) fn rounded_cycle_high_with_probe(
    t: f64,
    anchor: f64,
    period: f64,
    width: f64,
    probe: Probe<'_>,
) -> bool {
    if !t.is_finite() || !anchor.is_finite() {
        return false;
    }
    if !period.is_finite() || period <= 0.0 {
        return false;
    }
    let tolerance = tolerance_with_probe(t, anchor, period, width, probe);
    let elapsed = probe.real(Expression::TimeSinceAnchor, t - anchor);
    let index = probe.real(Expression::CycleIndex, elapsed / period);
    let x = index + tolerance;
    let cell = math::floor(x);
    let whole = probe.real(Expression::WholePeriods, cell * period);
    let start = buildings_round_six(probe, whole);
    let shift = (start - whole) / period;
    let position = (x - cell) - shift;
    (0.0..width).contains(&position)
}

/// The lattice's tolerance in cells, `min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, cap)`, with
/// the cap a quarter of the narrower of `width` and `1 - width` for a `width` below 1, and a
/// quarter of a cell otherwise.
fn tolerance_with_probe(t: f64, anchor: f64, period: f64, width: f64, probe: Probe<'_>) -> f64 {
    let scale = if t.abs() > anchor.abs() {
        t.abs()
    } else {
        anchor.abs()
    };
    let units = probe.real(Expression::ClockTolerance, UNITS * ulp(scale) / period);
    let sum = RELATIVE + units;
    let cap = if width < 1.0 {
        let cap_high = CAP * width;
        let cap_low = CAP * (1.0 - width);
        if cap_high < cap_low {
            cap_high
        } else {
            cap_low
        }
    } else {
        CAP
    };
    if sum < cap { sum } else { cap }
}
