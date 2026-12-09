//! The pulse lattice of `Sources.Pulse` and of `VariablePulse`'s cycle window (issue #910, owner
//! ruling of 2026-12-06; design note `docs/design/dwell-expiry-tolerance.md`, section 4.2).
//!
//! Both classes are a pulse train on a lattice: cells one `period` long that start at
//! `anchor + k * period` for every integer `k`, each high for its first `width` of a period and
//! low for the rest, rising edge inclusive and falling edge exclusive. At a frame time `t` the
//! question is which cell `t` lies in and how far into it. A host frame clock whose period is not
//! a power of two (0.1 s, 0.3 s, 1/3 s) cannot hold its instants exactly, so the frame that should
//! open or close a cell is often a rounding short of it, and a plain floor of
//! `(t - anchor) / period` then answers one frame late. [`pulse_high`] answers with a tolerance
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
//! Every operation is an IEEE-754 comparison, addition, subtraction, multiplication or division,
//! `floor` (exact), or an integer shift on the bit pattern, so the answer is the same bit on every
//! target. The periodic family (`SampleTrigger`, the sampled `Discrete` classes) keeps its own
//! index rule evaluated at the boundary (`crate::sample_lattice`, issue #919).

use crate::dwell::ulp;
use crate::math;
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
pub(crate) fn pulse_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    pulse_high_with_probe(t, anchor, period, width, Probe::default())
}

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
    let scale = if t.abs() > anchor.abs() {
        t.abs()
    } else {
        anchor.abs()
    };
    let units = probe.real("clock tolerance", UNITS * ulp(scale) / period);
    let sum = RELATIVE + units;
    let cap_high = CAP * width;
    let cap_low = CAP * (1.0 - width);
    let cap = if cap_high < cap_low {
        cap_high
    } else {
        cap_low
    };
    let tolerance = if sum < cap { sum } else { cap };
    let elapsed = probe.real("time since anchor", t - anchor);
    let index = probe.real("cycle index", elapsed / period);
    let x = index + tolerance;
    x - math::floor(x) < width
}
