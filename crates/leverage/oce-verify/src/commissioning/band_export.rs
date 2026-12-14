//! Combine span statistics and optional commissioning curves without joining gaps.

use super::change_of_value::bound_value;
use super::report::OutputReport;
use super::run_options::OutputBounds;
use crate::envelope::{Curve, Envelope, FunnelResult, HalfSize};

/// Record the extrema across all eligible rectangles, including step carry points.
pub(super) fn record(report: &mut OutputReport, result: &FunnelResult) {
    record_sizes(report, result.half_width(), result.half_height());
}

pub(super) fn record_sizes(report: &mut OutputReport, width: HalfSize, height: HalfSize) {
    fn include(current: &mut Option<HalfSize>, next: HalfSize) {
        let value = current.get_or_insert(next);
        if next.min < value.min {
            value.min = next.min;
        }
        if next.max > value.max {
            value.max = next.max;
        }
    }
    include(&mut report.half_width, width);
    include(&mut report.half_height, height);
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

    pub(super) fn span(
        &mut self,
        result: FunnelResult,
        gapped: bool,
        snapped: Option<(&Curve, &Curve)>,
    ) {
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
        let (lower, upper) = snapped.unwrap_or((&result.lower_bound, &result.upper_bound));
        for (dest, bound) in [(&mut self.lower, lower), (&mut self.upper, upper)] {
            let endpoint = |t| {
                if snapped.is_some() {
                    // A step singleton, like the actual stop, is read from the left.
                    bound_value(bound, t, t < stop)
                } else if result.envelope == Envelope::Funnel {
                    crate::funnel::sampled_value(bound, t)
                } else {
                    // The aligned grid includes every sample as a vertex.
                    bound_value(bound, t, false)
                }
            };
            dest.append([(start, endpoint(start))]);
            if start < stop {
                dest.append(bound.points().filter(|(x, _)| start < *x && *x < stop));
                dest.append([(stop, endpoint(stop))]);
            }
        }
    }
}
