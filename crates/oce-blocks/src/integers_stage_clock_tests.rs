//! Independent binary64 spacing oracle for the Stage admission domain.

use crate::{Block, IntegerStage};

fn stage(hold_duration: f64) -> IntegerStage {
    IntegerStage {
        hold_duration,
        ..Default::default()
    }
}

// Decode a positive magnitude as an integer significand in units of 2^(e-1075).
// At negative normal powers of two the next binade toward +infinity is finer,
// except at MIN_POSITIVE. Compare integer bit lengths to half that spacing;
// never form the deadline or a possibly underflowing halfway value.
fn moves(t: f64, hold: f64) -> bool {
    let parts = |x: f64| {
        let bits = x.abs().to_bits();
        let e = (bits >> 52) as i32;
        let significand = bits & ((1 << 52) - 1);
        (e.max(1), significand | (u64::from(e != 0) << 52))
    };
    let (e, m) = parts(t);
    let (h, n) = parts(hold);
    let half = e - 1 - i32::from(t < 0.0 && e > 1 && m == 1 << 52);
    let top = h + n.ilog2() as i32;
    top > half || (top == half && (!n.is_power_of_two() || m & 1 != 0))
}

#[test]
fn every_binade_and_its_neighbours_use_upward_spacing_and_even_ties() {
    let tiny = f64::from_bits(1);
    for e in 1..=2045_u64 {
        let power = f64::from_bits(e << 52);
        for t in [power, -power] {
            for t in [t.next_down(), t, t.next_up(), t.next_up().next_up()] {
                let half = (t.next_up() - t) * 0.5;
                for h in [tiny, half.next_down(), half, half.next_up(), 1.0, f64::MAX] {
                    if h > 0.0 {
                        assert_eq!(
                            stage(h).time_is_representable(t, &[]),
                            moves(t, h),
                            "{t} {h}"
                        );
                    }
                }
                for h in [-0.0, 0.0] {
                    assert!(stage(h).time_is_representable(t, &[]));
                }
            }
        }
    }
    for t in [0.0, -0.0, tiny, -tiny] {
        assert!(stage(tiny).time_is_representable(t, &[]));
        assert!(stage(1e-9).time_is_representable(t, &[]));
    }
    for t in [1.7e9, -1.7e9] {
        assert!(!stage(1e-9).time_is_representable(t, &[]));
    }
    assert!(stage(f64::MAX).time_is_representable(4e307, &[]));
}

#[test]
fn horizons_require_two_finite_endpoints_even_for_zero_holds() {
    for hold in [1.0, 0.0, -0.0] {
        let block = stage(hold);
        for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            for (first, last) in [(0.0, bad), (bad, 0.0), (bad, bad)] {
                assert!(!block.simulation_time_is_representable(first, last, &[]));
            }
        }
        assert!(block.simulation_time_is_representable(0.0, 0.0, &[]));
        assert!(block.simulation_time_is_representable(-1.0, 1.0, &[]));
    }
}

#[test]
fn endpoints_can_both_move_while_an_interior_tie_sticks() {
    let p = 9_007_199_254_740_992.0;
    for (t, pass) in [
        (p, false),
        (p + 2.0, true),
        (p + 4.0, false),
        (-p, true),
        (-p - 2.0, true),
        (-p - 4.0, false),
    ] {
        assert_eq!(stage(1.0).time_is_representable(t, &[]), pass);
        assert_eq!(stage(1.0).simulation_time_is_representable(t, t, &[]), pass);
    }
    for (a, b) in [
        (p + 2.0, p + 6.0),
        (-p - 6.0, -p - 2.0),
        (-p - 6.0, p + 6.0),
    ] {
        assert!(stage(1.0).time_is_representable(a, &[]));
        assert!(stage(1.0).time_is_representable(b, &[]));
        assert!(!stage(1.0).simulation_time_is_representable(a, b, &[]));
        for h in [1.0_f64.next_up(), -0.0, 0.0] {
            assert!(stage(h).simulation_time_is_representable(a, b, &[]));
        }
    }
    assert!(stage(1.0).simulation_time_is_representable(-p, p.next_down(), &[]));
    let tiny = f64::from_bits(1);
    assert!(stage(tiny).simulation_time_is_representable(-tiny, tiny, &[]));
}
