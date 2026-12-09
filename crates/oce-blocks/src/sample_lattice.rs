//! The periodic sample index and first-frame window (issue #919).
//! A boundary has one tolerance for its entire cell, even across a negative power of two.
//! See `docs/design/periodic-sample-index.md` for the arithmetic error bound and host domain.

use crate::{dwell::ulp, math};

/// Relative term shared by the sample and pulse lattices and the first full moving-average window.
pub(crate) const RELATIVE: f64 = 1e-9;

/// Buildings' floored modulo for a trigger's anchor; non-finite intermediates propagate.
pub(crate) fn folded_phase(shift: f64, period: f64) -> f64 {
    shift - math::floor(shift / period) * period
}

/// Keep the index as an integral `f64` until preflight has checked the `i64` limits.
pub(crate) struct SamplePosition {
    pub(crate) index: f64,
    pub(crate) on_grid: bool,
}

/// `closed_after` includes the trailing endpoint for `UnitDelay`; the trigger excludes it.
/// The leading endpoint is included for both. No FMA, integer addition, or accumulating clock.
pub(crate) fn locate(t: f64, anchor: f64, period: f64, closed_after: bool) -> SamplePosition {
    let tolerance = |k: f64| {
        let boundary = anchor + k * period;
        (RELATIVE + 4.0 * ulp(boundary.abs().max(anchor.abs())) / period).min(0.25)
    };
    let position = (t - anchor) / period;
    let cell = math::floor(position);
    let fraction = position - cell;
    if fraction == 0.0 {
        return SamplePosition {
            index: cell,
            on_grid: true,
        };
    }
    let next = cell + 1.0;
    if 1.0 - fraction <= tolerance(next) {
        return SamplePosition {
            index: next,
            on_grid: true,
        };
    }
    let epsilon = tolerance(cell);
    SamplePosition {
        index: cell,
        on_grid: fraction < epsilon || (closed_after && fraction == epsilon),
    }
}
