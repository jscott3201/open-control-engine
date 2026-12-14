//! Closed supports of whole reference holds, for unsampled commissioning only.
//! See `docs/design/aligned-grid-steps.md`. No chord, midpoint or corner snap.

use std::collections::BTreeSet;

use super::{
    CompareError, Curve, HalfSize, Rectangle, Series, Tolerances, larger, scaled_rectangles,
    smaller,
};

/// Each cut belongs to the last union instant at or before it. The final cut
/// stands alone; at a gap opening the caller keeps its left limit only.
pub(crate) struct StepBand {
    pub(crate) times: Vec<f64>,
    pub(crate) indices: Vec<usize>,
    pub(crate) errors: Vec<f64>,
    pub(crate) lower: Curve,
    pub(crate) upper: Curve,
    pub(crate) width: HalfSize,
    pub(crate) height: HalfSize,
}

/// Finite ordinates, with negative zero ordered first. Include the hold index
/// so ending one of two equal levels never removes the other.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Level(u64, usize);

impl Ord for Level {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        f64::from_bits(self.0)
            .total_cmp(&f64::from_bits(other.0))
            .then(self.1.cmp(&other.1))
    }
}

impl PartialOrd for Level {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Default)]
struct Active {
    low: BTreeSet<Level>,
    high: BTreeSet<Level>,
}

impl Active {
    fn change(&mut self, r: Rectangle, id: usize, entering: bool) {
        let low = Level((r.y - r.half_height).to_bits(), id);
        let high = Level((r.y + r.half_height).to_bits(), id);
        if entering {
            self.low.insert(low);
            self.high.insert(high);
        } else {
            self.low.remove(&low);
            self.high.remove(&high);
        }
    }

    fn hull(&self) -> Option<(f64, f64)> {
        Some((
            f64::from_bits(self.low.first()?.0),
            f64::from_bits(self.high.last()?.0),
        ))
    }
}

fn error(y: f64, (low, high): (f64, f64)) -> f64 {
    if y < low {
        low - y
    } else if y > high {
        y - high
    } else {
        0.0
    }
}

/// The validated reference and test are step series (carry before change)
/// over the same strictly increasing union times, including the span ends.
pub(crate) fn sweep(
    reference: Series<'_>,
    test: Series<'_>,
    tolerances: &Tolerances,
    ranges: (f64, f64),
) -> Result<StepBand, CompareError> {
    let points: Vec<_> = super::pairs(reference).collect();
    let rectangles = scaled_rectangles(&points, tolerances, ranges)?;
    let start = reference.x[0];
    let stop = reference.x[reference.x.len() - 1];
    let mut times = reference.x.to_vec();
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut first = 0;
    for (i, &b) in rectangles.iter().enumerate() {
        if rectangles
            .get(i + 1)
            .is_some_and(|next| next.y.to_bits() == b.y.to_bits())
        {
            continue;
        }
        let a = rectangles[first];
        // Both edge functions are affine on the nonnegative axis, but
        // the left edge reverses direction above ltolx = 1.
        let left = larger(start, smaller(a.x - a.half_width, b.x - b.half_width));
        let right = smaller(stop, larger(a.x + a.half_width, b.x + b.half_width));
        starts.push((left, first));
        ends.push((right, first));
        times.extend([left, right]);
        first = i + 1;
    }
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    starts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    ends.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut starts = starts.into_iter().peekable();
    let mut ends = ends.into_iter().peekable();
    let mut active = Active::default();
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    let mut indices = Vec::with_capacity(times.len());
    let mut errors = Vec::with_capacity(times.len());
    let (mut index, mut sample) = (0, 0);
    for &t in &times {
        while sample + 1 < test.x.len() && test.x[sample + 1] <= t {
            index += usize::from(test.x[sample + 1] != test.x[sample]);
            sample += 1;
        }
        indices.push(index);
        let before = active.hull();
        while let Some((_, id)) = starts.next_if(|e| e.0 == t) {
            active.change(rectangles[id], id, true);
        }
        // Every point is covered by at least its own hold. On the open
        // piece the active set is a subset, so its error cannot be smaller.
        let at = active.hull().ok_or(CompareError::NonFiniteEnvelope)?;
        while let Some((_, id)) = ends.next_if(|e| e.0 == t) {
            active.change(rectangles[id], id, false);
        }
        let after = active.hull();
        let distance = error(test.y[sample], after.unwrap_or(at));
        if !distance.is_finite() {
            return Err(CompareError::NonFiniteEnvelope);
        }
        errors.push(distance);
        let mut previous = None;
        for (lo, hi) in [before, Some(at), after].into_iter().flatten() {
            if previous != Some((lo.to_bits(), hi.to_bits())) {
                lower.push((t, lo));
                upper.push((t, hi));
                previous = Some((lo.to_bits(), hi.to_bits()));
            }
        }
    }
    Ok(StepBand {
        times,
        indices,
        errors,
        lower: Curve::from_points(lower),
        upper: Curve::from_points(upper),
        width: HalfSize::of(rectangles.iter().map(|r| r.half_width)),
        height: HalfSize::of(rectangles.iter().map(|r| r.half_height)),
    })
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
