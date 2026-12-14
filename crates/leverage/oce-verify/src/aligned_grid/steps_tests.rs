//! Independent rational feasibility oracle and rounded-cut witnesses.

use super::*;

// In 1/32 s units, a source u in [a,b] reaches q iff
// (4+L)u >= 4(q-A) and (4-L)u <= 4(q+A), L in quarters.
// Intersect lower and upper constraints as fractions, without evaluating
// either endpoint's swept width. For L >= 4 the second is automatic.
fn feasible(a: i32, b: i32, q: i32, base: i32, local: i32) -> bool {
    let d = 4 + local;
    let least = (a * d).max(4 * (q - base));
    least <= b * d && (4 - local) * least <= 4 * (q + base) * d
}

#[test]
fn rational_intersections_match_every_edge_and_open_piece() {
    // Every operation is exact: small integers, products of quarters and
    // sixteenths. All possible cuts are on sixteenths, so odd probes lie
    // strictly inside pieces. Negative and repeated levels, a final jump.
    let holds = [(0, 32, -2), (32, 96, 4), (96, 128, -2), (128, 128, 1)];
    let x = [0., 1., 1., 3., 3., 4., 4.];
    let y = [-2., -2., 4., 4., -2., -2., 1.];
    for local in [0, 1, 3, 4, 5, 8] {
        for height in [0, 1, 4, 7] {
            let tolerances = Tolerances {
                atolx: 0.0625,
                rtolx: 0.0625,
                ltolx: f64::from(local) / 4.,
                atoly: 0.125,
                rtoly: 0.125,
                ltoly: f64::from(height) / 4.,
            };
            let band = sweep(
                Series::new(&x, &y),
                Series::new(&[0., 1., 3., 4.], &[0.; 4]),
                &tolerances,
                (4., 6.),
            )
            .unwrap();
            assert!(band.times.len() <= 4 + 2 * holds.len());
            let mut distances = Vec::new();
            for q in 0..=128 {
                let mut low = i32::MAX;
                let mut high = i32::MIN;
                for (a, b, v) in holds {
                    if feasible(a, b, q, 10, local) {
                        let h = 7 + 2 * height * i32::abs(v);
                        low = low.min(8 * v - h);
                        high = high.max(8 * v + h);
                    }
                }
                let t = f64::from(q) / 32.;
                // At a cut the closed hull contains both one-sided hulls.
                let first = band.lower.x().partition_point(|&x| x < t);
                let end = band.lower.x().partition_point(|&x| x <= t);
                let from = if first == end { end - 1 } else { first };
                let min = band.lower.y()[from..end]
                    .iter()
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                let max = band.upper.y()[from..end]
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
                assert_eq!(min.to_bits(), (f64::from(low) / 8.).to_bits());
                assert_eq!(max.to_bits(), (f64::from(high) / 8.).to_bits());
                distances.push(f64::from(low.max(-high).max(0)) / 8.);
            }
            // At every possible cut, compare the closed point with a rational
            // interior probe. A redundant cut must give the same held score.
            for q in (0..128).step_by(2) {
                let t = f64::from(u16::try_from(q).unwrap()) / 32.;
                let i = band.times.partition_point(|&cut| cut <= t) - 1;
                let expected = distances[q].max(distances[q + 1]);
                assert_eq!(band.errors[i].to_bits(), expected.to_bits());
            }
            assert_eq!(band.times.last(), Some(&4.));
            assert_eq!(
                band.errors.last().unwrap().to_bits(),
                distances[128].to_bits()
            );
        }
    }
}

#[test]
fn the_rounded_cut_decides_even_with_no_representable_interior() {
    // Units of 2^-54 above one. Adjacent significands differ by four units;
    // nearest integer quotient, ties to even, independent of float addition.
    for units in [1_u64, 2, 3, 6] {
        let (k, r) = (units / 4, units % 4);
        let rounded = k + u64::from(r > 2 || (r == 2 && k % 2 == 1));
        let edge = 1_f64.to_bits() + rounded;
        let logged = f64::from_bits(1_f64.to_bits() + 1);
        let width = f64::from(u32::try_from(units).unwrap()) * f64::EPSILON / 4.;
        let band = sweep(
            Series::new(&[0., 1., 1., logged, 2.], &[0., 0., 1., 1., 1.]),
            Series::new(&[0., 1., logged, logged, 2.], &[0., 0., 0., 1., 1.]),
            &Tolerances {
                atolx: width,
                ..Tolerances::ZERO
            },
            (2., 1.),
        )
        .unwrap();
        let last_low = band
            .lower
            .points()
            .filter(|&(_, y)| y == 0.)
            .last()
            .unwrap()
            .0;
        assert_eq!(last_low.to_bits(), edge);
        let i = band.times.iter().position(|&t| t == 1.).unwrap();
        assert_eq!(band.times[i + 1] - band.times[i], f64::EPSILON);
        assert_eq!(band.errors[i].to_bits(), f64::from(rounded == 0).to_bits());
        if units == 2 {
            // Translate the jump to zero in units of 2^-54. With no local
            // term only the last two units of the old hold can reach here.
            let midpoint = 1;
            let radius = i32::try_from(units).unwrap();
            let ideal_low = if feasible(-radius, 0, midpoint, radius, 0) {
                0.
            } else {
                1.
            };
            // Locate the rational probe in the exported staircase without
            // rounding it to the jump. Above one each ulp is four units.
            let at_probe = |x: f64| {
                x <= 1. || 4 * (x.to_bits() - 1_f64.to_bits()) <= u64::try_from(midpoint).unwrap()
            };
            let bound = band.lower.x().partition_point(|&x| at_probe(x)) - 1;
            let piece = band.times.partition_point(|&x| at_probe(x)) - 1;
            let rounded_low = band.lower.y()[bound];
            assert_eq!((ideal_low, rounded_low), (0., 1.));
            assert_eq!(band.errors[piece], rounded_low);
        }
    }
}

#[test]
fn a_full_alternating_series_has_at_most_two_extra_cuts_per_hold() {
    // Largest N with 2N-1 within the default cap. Every event is a change;
    // every interior support contributes two distinct quarter-second cuts.
    let n = 16_384;
    let mut times = Vec::new();
    let mut levels = Vec::new();
    for i in 0..n {
        if i > 0 {
            times.push(f64::from(i));
            levels.push(f64::from((i - 1) % 2));
        }
        times.push(f64::from(i));
        levels.push(f64::from(i % 2));
    }
    let series = Series::new(&times, &levels);
    let band = sweep(
        series,
        series,
        &Tolerances {
            atolx: 0.25,
            ..Tolerances::ZERO
        },
        (f64::from(n - 1), 1.),
    )
    .unwrap();
    assert_eq!(band.times.len(), 3 * 16_384 - 3);
    assert!(band.errors.iter().all(|e| e.to_bits() == 0));
    assert!(band.lower.len() <= 3 * band.times.len());
}

#[test]
fn overflowing_edges_and_exceedances_refuse() {
    let x = [0., 2.];
    let reference = Series::new(&x, &[-f64::MAX; 2]);
    for tol in [
        Tolerances {
            ltolx: f64::MAX,
            ..Tolerances::ZERO
        },
        Tolerances {
            atoly: f64::MAX,
            ..Tolerances::ZERO
        },
        Tolerances::ZERO,
    ] {
        assert!(matches!(
            sweep(reference, Series::new(&x, &[f64::MAX; 2]), &tol, (2., 0.)),
            Err(CompareError::NonFiniteEnvelope)
        ));
    }
}
