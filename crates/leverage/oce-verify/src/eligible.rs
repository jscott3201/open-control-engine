//! Eligible-only comparisons: one scale and budget per window, one geometry per span.

use std::ops::Range;

use crate::compare_error::{CompareError, SeriesRole};
use crate::compare_limits::CompareLimits;
use crate::envelope::{Envelope, FunnelResult, Series, Tolerances, check_inputs};
use crate::funnel::{Extent, Work};

/// Maximal eligible runs on the original axis. In particular two isolated points
/// separated by a gap yield two singleton runs even under a very wide tolerance.
pub(crate) fn spans(
    len: usize,
    eligible: impl Fn(usize) -> bool,
) -> impl Iterator<Item = Range<usize>> {
    let mut next = 0;
    std::iter::from_fn(move || {
        while next < len && !eligible(next) {
            next += 1;
        }
        let first = next;
        while next < len && eligible(next) {
            next += 1;
        }
        (next > first).then_some(first..next)
    })
}

/// One pass (self-enclosure or judgement). Never reset a cap at a gap.
pub(crate) struct Bands {
    envelope: Envelope,
    extent: Extent,
    limit: usize,
    points: [usize; 2],
    work: Work,
}

impl Bands {
    /// The caller supplies a nonempty eligible reference, on the original time axis.
    /// A step span carries its last level up to the opening of the following gap.
    pub(crate) fn new(
        envelope: Envelope,
        limits: &CompareLimits,
        axis: &[f64],
        reference: &[f64],
        eligible: impl Fn(usize) -> bool,
        steps: bool,
    ) -> Self {
        let limits = limits.effective();
        let extent = if (0..axis.len()).all(&eligible) {
            Extent::of(Series::new(axis, reference))
        } else {
            let mut x = Vec::new();
            let mut y = Vec::new();
            for span in spans(axis.len(), eligible) {
                x.extend_from_slice(&axis[span.clone()]);
                y.extend_from_slice(&reference[span.clone()]);
                if steps && span.end < axis.len() {
                    x.push(axis[span.end]);
                    y.push(reference[span.end - 1]);
                }
            }
            Extent::of(Series::new(&x, &y))
        };
        Self {
            envelope,
            extent,
            limit: match envelope {
                Envelope::Funnel => limits.max_funnel_points,
                Envelope::AlignedGrid => limits.max_aligned_grid_points,
            },
            points: [0; 2],
            work: Work::new(limits.max_loop_removal_work),
        }
    }

    /// Sweep a pair of commissioning step series on the shared eligible ranges.
    pub(crate) fn aligned_steps(
        &mut self,
        reference: Series<'_>,
        test: Series<'_>,
        tolerances: &Tolerances,
    ) -> Result<crate::aligned_grid::steps::StepBand, CompareError> {
        self.charge(reference, test, tolerances)?;
        crate::aligned_grid::steps::sweep(
            reference,
            test,
            tolerances,
            (self.extent.range_x, self.extent.range_y),
        )
    }

    /// Charge the actual series (including step carry points) across all spans.
    fn charge(
        &mut self,
        reference: Series<'_>,
        test: Series<'_>,
        tolerances: &Tolerances,
    ) -> Result<(), CompareError> {
        for (total, (series, n)) in self.points.iter_mut().zip([
            (SeriesRole::Reference, reference.x.len()),
            (SeriesRole::Test, test.x.len()),
        ]) {
            *total += n;
            if *total > self.limit {
                return Err(CompareError::TooManyPoints {
                    series,
                    points: *total,
                    limit: self.limit,
                });
            }
        }
        check_inputs(reference, test, tolerances, self.limit)
    }

    pub(crate) fn compare(
        &mut self,
        reference: Series<'_>,
        test: Series<'_>,
        tolerances: &Tolerances,
    ) -> Result<FunnelResult, CompareError> {
        self.charge(reference, test, tolerances)?;
        match self.envelope {
            Envelope::Funnel => {
                crate::funnel::span(reference, test, tolerances, &self.extent, &mut self.work)
            }
            Envelope::AlignedGrid => crate::aligned_grid::span(
                reference,
                test,
                tolerances,
                Some((self.extent.range_x, self.extent.range_y)),
            ),
        }
    }
}
