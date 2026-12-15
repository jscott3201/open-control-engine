//! The change-of-value comparison: the instants and the step series of a reference that gives no
//! `sampling` (commissioning note, "Comparison" and "As landed: the change-of-value comparison";
//! issue #746).
//!
//! A trend logged on change, and the engine's output between two frames, each hold their last
//! value until the next sample. Both series are therefore **step functions** of time, and the
//! comparison treats them as such:
//!
//! - **The series instants** ([`series_instants`]) are the window's `start` and `stop` and every
//!   sample time, within the window, of the engine series, the trend series and each of the
//!   output's indicators, and every end of an uncovered stretch: each once, in order. Between
//!   two of them neither series, no indicator and no stretch changes.
//! - **A step series** ([`step_series`]) is a series held at those instants and written so that
//!   the funnel's linear interpolation draws a step, not a ramp: where the value changes, the
//!   held value is carried to the instant first, then the new value starts there.
//! - **The pieces.** For a Real output the instants also take every corner of the envelope's two
//!   bounds inside the window ([`with_corners`]), so between two instants the test is constant
//!   and each bound is a straight line. An instant stands for the stretch from it to the next
//!   one, and its exceedance is the largest error over that stretch ([`piece_exceedances`]):
//!   taken at its two ends, the bounds read from inside the stretch at each, because the error
//!   of a constant against two straight lines is largest at an end. The last instant, `stop`,
//!   stands for itself.
//!
//! - **A corner on an instant.** The funnel computes a corner from `x` normalised by its
//!   magnitude, so a corner that is exactly one `x` tolerance from a step lands a few units in
//!   the last place off the instant where the other series steps, and the sliver between them
//!   would be judged with the whole step as its error. A corner within [`snap_radius`] of a
//!   series instant is read as lying on it ([`snapped`]): the boundary is decided by the
//!   inputs, never by the rounding. Only corners move; a series instant never does. The caller
//!   hands every function here times on the comparison's axis, seconds since the window's start
//!   (`super::window_time`; issue #795).
//!
//! Every list here is walked once, or merged once with another, so the work is linear in the
//! samples; each function that walks lists returns the steps it took, which the cost tests pin.

use crate::envelope::Curve;

/// The instants of one output: `start`, `stop`, and every time of `lists` within
/// `[start, stop]`, each value once, ascending; with the merge steps taken. Each list is
/// ascending (non-decreasing); `start <= stop`.
///
/// One two-way merge per list, so the steps are at most the sum, over the lists, of the
/// instants so far and the list's length.
pub(crate) fn series_instants(start: f64, stop: f64, lists: &[&[f64]]) -> (Vec<f64>, u64) {
    let mut instants = if start < stop {
        vec![start, stop]
    } else {
        vec![start]
    };
    let mut steps: u64 = 0;
    for list in lists {
        let from = list.partition_point(|t| *t < start);
        let to = list.partition_point(|t| *t <= stop);
        let within = &list[from..to];
        if within.is_empty() {
            continue;
        }
        let mut merged = Vec::with_capacity(instants.len() + within.len());
        let (mut a, mut b) = (0, 0);
        while a < instants.len() || b < within.len() {
            steps += 1;
            let next = if b == within.len() || (a < instants.len() && instants[a] <= within[b]) {
                a += 1;
                instants[a - 1]
            } else {
                b += 1;
                within[b - 1]
            };
            if merged.last() != Some(&next) {
                merged.push(next);
            }
        }
        instants = merged;
    }
    (instants, steps)
}

/// The step series of `values` held at `instants` (one value per instant): each instant once,
/// and where the value differs from the one before, first a point carrying the value before to
/// that instant. So a change from `a` at `t0` to `b` at `t1` is the three points `(t0, a)`,
/// `(t1, a)`, `(t1, b)`, which the funnel reads as a level and a vertical step.
/// Aligned holds distinguish the two zero signs for deterministic bound extrema.
pub(crate) fn step_series(
    instants: &[f64],
    values: &[f64],
    signed_zero: bool,
) -> (Vec<f64>, Vec<f64>) {
    let mut x = Vec::with_capacity(instants.len() * 2);
    let mut y = Vec::with_capacity(instants.len() * 2);
    for (k, (t, value)) in instants.iter().zip(values).enumerate() {
        if k > 0
            && (*value != values[k - 1]
                || (signed_zero && value.to_bits() != values[k - 1].to_bits()))
        {
            x.push(*t);
            y.push(values[k - 1]);
        }
        x.push(*t);
        y.push(*value);
    }
    (x, y)
}

/// `instants` with every corner `x` of `lower` and `upper` strictly inside `(start, stop)` added,
/// each value once and ascending, and for each the index of the last of `instants` at or before
/// it, which it inherits its fate and its test value from.
pub(crate) fn with_corners(
    instants: &[f64],
    lower: &Curve,
    upper: &Curve,
    start: f64,
    stop: f64,
) -> (Vec<f64>, Vec<usize>) {
    let mut corners: Vec<f64> = lower
        .x()
        .iter()
        .chain(upper.x())
        .copied()
        .filter(|x| start < *x && *x < stop)
        .collect();
    corners.sort_by(f64::total_cmp);
    let mut merged = Vec::with_capacity(instants.len() + corners.len());
    let mut origin = Vec::with_capacity(instants.len() + corners.len());
    let mut next_corner = 0;
    for (index, t) in instants.iter().enumerate() {
        // Corners before `t` follow the instant before it, which `start` always is.
        while next_corner < corners.len() && corners[next_corner] < *t {
            let corner = corners[next_corner];
            if merged.last() != Some(&corner) {
                merged.push(corner);
                origin.push(index - 1);
            }
            next_corner += 1;
        }
        while next_corner < corners.len() && corners[next_corner] == *t {
            next_corner += 1;
        }
        merged.push(*t);
        origin.push(index);
    }
    (merged, origin)
}

/// How far a band corner may lie from a series instant and still be read as lying on it, for
/// the window from `start` to `stop` (model seconds) and `w`, the largest half-width applied;
/// `ε` is the machine epsilon (`2^-52`) and `m` the window's largest recorded time magnitude,
/// the larger of `stop` and `|start|`:
///
/// - **a window that is shifted** (`start` not zero; issue #795, owner ruling 5 of
///   `docs/design/funnel-window-time.md`): `4 ε (L' + w) + 2.5 ε m`, `L' = stop ⊖ start` the
///   window's length, on which the funnel now works;
/// - **a window at zero**, which is not shifted: `4 ε (m + w)`, as before the shift.
///
/// Why this value. Let `u = ε / 2`, the most one rounding moves a value relative to itself, and
/// let the corner the inputs mean be `X ± W`, with `X` a sample time and `W` the tolerance as
/// written in decimal, meeting `Y`, the decimal instant the other series steps at. On the
/// shifted axis the corner as computed and the instant are apart by at most:
///
/// | Source | Bound |
/// | --- | --- |
/// | the decimal parse of `X` and of `Y`, at the recorded scale | `2 u m = ε m` |
/// | the two shifts, `X ⊖ start` and `Y ⊖ start` (zero far from zero) | `2 u L' = ε L'` |
/// | the funnel's four roundings (`x / L'`, `w / L'`, their sum, the product), at scale `L'` | `u (3 L' + w)` |
/// | `atolx`: its parse | `u w` |
/// | `ltolx`: its parse and the product, plus `ltolx` times the error of `x'`, `u (m + L')` | `2 u w + ltolx · u (m + L')` |
/// | `rtolx`: its parse and the product, plus `rtolx` times the range's error (the ends' parses, `2 u m`, and the shift, `u L'`) | `2 u w + rtolx · u (2 m + L')` |
///
/// So they are within `ε m + 2.5 ε L' + ε w` under `atolx`,
/// `(1 + 0.5 ltolx) ε m + (2.5 + 0.5 ltolx) ε L' + 1.5 ε w` under `ltolx`, and
/// `(1 + rtolx) ε m + (2.5 + 0.5 rtolx) ε L' + 1.5 ε w` under `rtolx`: each inside the radius
/// while `rtolx <= 1.5` and `ltolx <= 3`, where the `m` term binds (`1 + rtolx <= 2.5`,
/// `1 + 0.5 ltolx <= 2.5`). A larger `rtolx` makes the half-width more than one and a half
/// ranges, which puts every corner outside the window, where none is snapped. Above `ltolx` 3
/// the radius is not proved for a corner near `start` far from zero; the commissioning note
/// states that gap (a spec does not refuse such an `ltolx`). At zero the derivation is the one
/// before the shift, with `L' = m`: four roundings `u (3 m + w)`, two parses `2 u m`, and the
/// tolerance's share, at most `(2.5 + rtolx) ε m + 2 ε w`, inside `4 ε (m + w)` while
/// `rtolx <= 1.5`.
///
/// What still grows with `m` is only the parse of decimal times, which the recorded times carry
/// at their own resolution: the radius for a day's window is `7.7e-11 s` from zero, `9.4e-7 s`
/// at epoch seconds (`1.7e9`, where one unit in the last place is `2.4e-7 s`), `5.6e-4 s` at
/// `1e12` and `5 s` at `2^53`, each with `w` 1 s.
pub(crate) fn snap_radius(start: f64, stop: f64, half_width: f64) -> f64 {
    let magnitude = if stop > start.abs() {
        stop
    } else {
        start.abs()
    };
    if start == 0.0 {
        4.0 * f64::EPSILON * (magnitude + half_width)
    } else {
        4.0 * f64::EPSILON * ((stop - start) + half_width) + 2.5 * f64::EPSILON * magnitude
    }
}

/// `bound` with every corner within `radius` of one of `instants` (ascending) moved onto the
/// nearest such instant, the earlier on a tie. The order of the corners is kept: the map from a
/// corner to its nearest instant never decreases.
pub(crate) fn snapped(bound: &Curve, instants: &[f64], radius: f64) -> Curve {
    let x = bound
        .x()
        .iter()
        .map(|corner| {
            let after = instants.partition_point(|t| t < corner);
            let below = after.checked_sub(1).map(|k| instants[k]);
            let above = instants.get(after).copied();
            let nearest = match (below, above) {
                (Some(b), Some(a)) => {
                    if corner - b <= a - corner {
                        b
                    } else {
                        a
                    }
                }
                (Some(b), None) => b,
                (None, Some(a)) => a,
                (None, None) => return *corner,
            };
            if (corner - nearest).abs() <= radius {
                nearest
            } else {
                *corner
            }
        })
        .collect();
    Curve::from_columns(x, bound.y().to_vec())
}

/// A bound's value at `t` read from the right of `t` (`from_right`) or from its left: the last
/// or the first corner at `t` when one is there, else the bound's straight line through `t` in
/// funnel's operation order; held before its first corner and after its last.
pub(super) fn bound_value(bound: &Curve, t: f64, from_right: bool) -> f64 {
    let (x, y) = (bound.x(), bound.y());
    let last = x.len() - 1;
    if from_right {
        let after = x.partition_point(|corner| *corner <= t);
        if after == 0 {
            return y[0];
        }
        if x[after - 1] == t || after > last {
            return y[after - 1];
        }
        interpolate(bound, after - 1, t)
    } else {
        let at = x.partition_point(|corner| *corner < t);
        if at > last {
            return y[last];
        }
        if x[at] == t || at == 0 {
            return y[at];
        }
        interpolate(bound, at - 1, t)
    }
}

/// The bound's straight line from corner `from` to the next, at `t` between them.
fn interpolate(bound: &Curve, from: usize, t: f64) -> f64 {
    let (x0, y0) = (bound.x()[from], bound.y()[from]);
    let (x1, y1) = (bound.x()[from + 1], bound.y()[from + 1]);
    y0 + (((y1 - y0) / (x1 - x0)) * (t - x0))
}

/// How far `y` lies outside `[lower, upper]`: funnel's error, in its branches.
fn error(y: f64, lower: f64, upper: f64) -> f64 {
    if y < lower {
        lower - y
    } else if y > upper {
        y - upper
    } else {
        0.0
    }
}

/// The exceedance each of `instants` (ascending, distinct, every bound corner inside the window
/// among them) stands for, `test` the value held from each: the larger of the error at the
/// instant, the bounds read from its right, and the error at the next instant, the bounds read
/// from its left. The last instant's is the error there, the bounds read from its left. Both
/// bounds have at least one corner.
pub(crate) fn piece_exceedances(
    instants: &[f64],
    test: &[f64],
    lower: &Curve,
    upper: &Curve,
) -> Vec<f64> {
    let mut exceedances = Vec::with_capacity(instants.len());
    for (k, (t, y)) in instants.iter().zip(test).enumerate() {
        let exceedance = match instants.get(k + 1) {
            Some(next) => {
                let at_start = error(
                    *y,
                    bound_value(lower, *t, true),
                    bound_value(upper, *t, true),
                );
                let at_end = error(
                    *y,
                    bound_value(lower, *next, false),
                    bound_value(upper, *next, false),
                );
                if at_end > at_start { at_end } else { at_start }
            }
            None => error(
                *y,
                bound_value(lower, *t, false),
                bound_value(upper, *t, false),
            ),
        };
        exceedances.push(exceedance);
    }
    exceedances
}

/// The number of `times` (ascending) within `[start, stop]`.
pub(crate) fn within(times: &[f64], start: f64, stop: f64) -> u64 {
    let count = times.partition_point(|t| *t <= stop) - times.partition_point(|t| *t < start);
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "change_of_value_tests.rs"]
mod tests;
