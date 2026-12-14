//! Combine span statistics and optional commissioning curves without joining gaps.

use super::change_of_value::bound_value;
use super::report::OutputReport;
use super::run_options::OutputBounds;
use crate::envelope::{Curve, FunnelResult, HalfSize};

/// Record the extrema across all eligible rectangles, including step carry points.
pub(super) fn record(report: &mut OutputReport, result: &FunnelResult) {
    fn include(current: &mut Option<HalfSize>, next: HalfSize) {
        let value = current.get_or_insert(next);
        if next.min < value.min {
            value.min = next.min;
        }
        if next.max > value.max {
            value.max = next.max;
        }
    }
    include(&mut report.half_width, result.half_width());
    include(&mut report.half_height, result.half_height());
}

/// A gap breaks all four curves. Where a step ends at a gap, its left limit
/// precedes the marker at the same time.
impl OutputBounds {
    pub(super) fn empty() -> Self {
        let empty = || Curve::from_columns(Vec::new(), Vec::new());
        Self {
            reference: empty(),
            test: empty(),
            lower: empty(),
            upper: empty(),
        }
    }

    pub(super) fn gap(&mut self, times: &[f64]) {
        for curve in [
            &mut self.reference,
            &mut self.test,
            &mut self.lower,
            &mut self.upper,
        ] {
            curve.append(times.iter().map(|t| (*t, f64::NAN)));
        }
    }

    pub(super) fn span(&mut self, result: FunnelResult, gapped: bool) {
        if !gapped {
            *self = Self {
                reference: result.reference,
                test: result.test,
                lower: result.lower_bound,
                upper: result.upper_bound,
            };
            return;
        }
        let x = result.reference.x();
        let (start, stop) = (x[0], x[x.len() - 1]);
        self.reference.append(result.reference.points());
        self.test.append(result.test.points());
        for (dest, bound) in [
            (&mut self.lower, &result.lower_bound),
            (&mut self.upper, &result.upper_bound),
        ] {
            let mut points = bound
                .points()
                .filter(|(x, _)| start <= *x && *x <= stop)
                .peekable();
            if points.peek().is_none_or(|(x, _)| *x != start) {
                dest.append([(start, bound_value(bound, start, true))]);
            }
            dest.append(points);
            if dest.x().last() != Some(&stop) {
                dest.append([(stop, bound_value(bound, stop, false))]);
            }
        }
    }
}
