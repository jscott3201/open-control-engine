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
    fn shared_sample_lattice_cases() {
        let cases = include_str!("../sample_lattice_cases.txt");
        let mut rows = 0;
        for line in cases
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let mut fields = line.split_whitespace();
            let mut bits =
                || f64::from_bits(u64::from_str_radix(fields.next().unwrap(), 16).unwrap());
            let (t, anchor, period) = (bits(), bits(), bits());
            let closed = fields.next().unwrap().parse().unwrap();
            let index: i64 = fields.next().unwrap().parse().unwrap();
            let on_grid: bool = fields.next().unwrap().parse().unwrap();
            let answer = sample_position(t, anchor, period, closed);
            match fields.next().unwrap() {
                "exact" => assert_eq!(answer, (index, on_grid), "{line}"),
                "early-band" => assert!(
                    [(index - 1, false), (index, on_grid)].contains(&answer),
                    "{line}: {answer:?}"
                ),
                "trailing-band" => assert_eq!(answer.0, index, "{line}"),
                _ => panic!("unknown case: {line}"),
            }
            assert!(fields.next().is_none());
            rows += 1;
        }
        assert!(rows >= 29);
    }

    #[test]
    fn exact_quarter_cell_comparisons_distinguish_the_two_first_frame_gates() {
        // These dyadic offsets exercise equality in the reference arithmetic itself.
        let anchor = (1_u64 << 48) as f64;
        assert_eq!(
            sample_position(anchor + 0.25, anchor, 1.0, false),
            (0, false)
        );
        assert_eq!(sample_position(anchor + 0.25, anchor, 1.0, true), (0, true));
        for closed in [false, true] {
            assert_eq!(
                sample_position(anchor + 0.75, anchor, 1.0, closed),
                (1, true)
            );
        }
    }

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
