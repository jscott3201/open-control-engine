//! Independent periodic-clock reference, in cells (`docs/design/periodic-sample-index.md`).

use crate::dwell::ulp;

pub(crate) fn tolerance(boundary: f64, anchor: f64, period: f64) -> f64 {
    (1e-9 + 4.0 * ulp(boundary.abs().max(anchor.abs())) / period).min(0.25)
}

/// Index and first-frame membership. The trailing endpoint is closed only for UnitDelay.
pub(crate) fn sample_position(t: f64, anchor: f64, period: f64, closed: bool) -> (i64, bool) {
    let ratio = (t - anchor) / period;
    let lower = ratio.floor();
    let offset = ratio - lower;
    if offset == 0.0 {
        return (lower as i64, true);
    }
    let upper = lower + 1.0;
    if 1.0 - offset <= tolerance(anchor + upper * period, anchor, period) {
        return (upper as i64, true);
    }
    let after = tolerance(anchor + lower * period, anchor, period);
    (lower as i64, offset < after || (closed && offset == after))
}

#[cfg(test)]
mod tests {
    use super::sample_position;

    #[test]
    fn fractional_epoch_boundary_takes_the_intended_input() {
        let start = 31_536_000.;
        let t = start + 8. * 0.3;
        assert_eq!(sample_position(t, start, 0.6, true), (4, true));
        let instant = 1_767_225_600_f64;
        assert_eq!(
            sample_position(instant.next_down(), 0., 1., false),
            (1_767_225_600, true)
        );
    }
}
