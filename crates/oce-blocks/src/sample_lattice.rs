//! The periodic sample index and first-frame window (issue #919).
//! A boundary has one tolerance for its entire cell, even across a negative power of two.
//! See `docs/design/periodic-sample-index.md` for the arithmetic error bound and host domain.

use crate::numeric::Expression;
use crate::{dwell::ulp, math, numeric::Probe};

/// Relative term shared by the sample and pulse lattices and the first full moving-average window.
pub(crate) const RELATIVE: f64 = 1e-9;

/// Buildings' floored modulo for a trigger's anchor; non-finite intermediates propagate.
pub(crate) fn folded_phase(probe: Probe<'_>, shift: f64, period: f64) -> f64 {
    let cycles = probe.real(Expression::SamplePhaseQuotient, shift / period);
    let multiple = probe.real(
        Expression::SamplePhaseMultiple,
        math::floor(cycles) * period,
    );
    probe.real(Expression::SamplePhase, shift - multiple)
}

/// Keep the index as an integral `f64` until preflight has checked the `i64` limits.
pub(crate) struct SamplePosition {
    pub(crate) index: f64,
    pub(crate) on_grid: bool,
}

/// `closed_after` includes the trailing endpoint for `UnitDelay`; the trigger excludes it.
/// The leading endpoint is included for both. No FMA, integer addition, or accumulating clock.
pub(crate) fn locate(t: f64, anchor: f64, period: f64, closed_after: bool) -> SamplePosition {
    locate_with_probe(Probe::default(), t, anchor, period, Some(closed_after))
}

/// An index-only caller never consults the current cell's trailing-edge window.
/// `window` is `None` in that case, or says whether its trailing endpoint is closed.
pub(crate) fn locate_with_probe(
    probe: Probe<'_>,
    t: f64,
    anchor: f64,
    period: f64,
    window: Option<bool>,
) -> SamplePosition {
    let tolerance = |k: f64| {
        let offset = probe.real(Expression::SampleBoundaryOffset, k * period);
        let boundary = probe.real(Expression::SampleBoundary, anchor + offset);
        let units = probe.real(
            Expression::SampleClockTolerance,
            4.0 * ulp(boundary.abs().max(anchor.abs())) / period,
        );
        (RELATIVE + units).min(0.25)
    };
    let elapsed = probe.real(Expression::SampleElapsedTime, t - anchor);
    let position = probe.real(Expression::SampleIndex, elapsed / period);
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
    SamplePosition {
        index: cell,
        on_grid: window.is_some_and(|closed_after| {
            let epsilon = tolerance(cell);
            fraction < epsilon || (closed_after && fraction == epsilon)
        }),
    }
}
