//! Edge cases of `slew_step` in [`crate::held_input`]: each region edge and the switch on both
//! sides, saturation after the switch, and the special values the design note rules on
//! (`docs/design/block-wise-hold.md`, section 2, with the errata of issue #1211).
//!
//! As in `held_input_tests.rs`, a branch is identified by restating its form and comparing bits;
//! the oracle and the fine-step reference show the forms are the right responses.

use crate::held_input::{decay_fraction, decay_step, slew_step};
use crate::held_input_test_support::{
    above, below, larger, log_uniform, signed, smallest, uniform, units_of, xorshift,
};

/// Rates and a time constant whose products are exact, so the edges below are exact doubles:
/// rising 0.5 U/s, falling -0.25 U/s, 8 s: the linear region is `-2 <= v - y <= 4`.
const RISING: f64 = 0.5;
const FALLING: f64 = -0.25;
const TD: f64 = 8.0;

fn step(y: f64, v: f64, h: f64) -> f64 {
    slew_step(y, v, TD, h, FALLING, RISING)
}

/// The step from outside the linear region, restated from the note: at `rate` until the switch
/// time, then the written decay form, with no saturation shortcut.
fn written_form(y: f64, v: f64, td: f64, h: f64, rate: f64) -> f64 {
    let (d, band) = (v - y, rate * td);
    let switch_time = (d - band) / rate;
    if h <= switch_time {
        y + rate * h
    } else {
        (v - band) + band * decay_fraction((h - switch_time) / td)
    }
}

#[test]
fn the_linear_region_is_the_decay_step_and_includes_both_edges() {
    let v = 100.0;
    for h in [1e-9, 1.0, 8.0, 300.0, 1e6] {
        // d = 4 and d = -2 are the edges themselves: inside.
        for y in [96.0, 98.0, 100.0, 101.0, 102.0] {
            assert_eq!(
                step(y, v, h).to_bits(),
                decay_step(y, v, h / TD).to_bits(),
                "y = {y}, h = {h}"
            );
        }
    }
    // One double outside either edge the step is rate-limited: it switches almost at once and
    // then follows the written decay form, not the decay step from `y`.
    for h in [1e-9, 1.0, 8.0] {
        let rising_side = below(96.0);
        assert_eq!(
            step(rising_side, v, h).to_bits(),
            written_form(rising_side, v, TD, h, RISING).to_bits()
        );
        let falling_side = above(102.0);
        assert_eq!(
            step(falling_side, v, h).to_bits(),
            written_form(falling_side, v, TD, h, FALLING).to_bits()
        );
    }
    // Well outside, a short step moves at the rate, which the decay step would not.
    assert_eq!(step(90.0, v, 1.0).to_bits(), 90.5f64.to_bits());
    assert_ne!(
        step(90.0, v, 1.0).to_bits(),
        decay_step(90.0, v, 1.0 / TD).to_bits()
    );
    assert_eq!(step(110.0, v, 1.0).to_bits(), 109.75f64.to_bits());
    assert_ne!(
        step(110.0, v, 1.0).to_bits(),
        decay_step(110.0, v, 1.0 / TD).to_bits()
    );
}

#[test]
fn each_region_edge_found_by_bisection_separates_the_two_forms() {
    // Inexact products this time: the rates of the note's example.
    let (rising, falling, td, v, h) = (0.7, -0.3, 10.0, 21.3, 2.0);
    let slew = |y: f64| slew_step(y, v, td, h, falling, rising);
    // The smallest state that is not above the rising band: the rising edge.
    let edge = smallest(|y| v - y <= rising * td, 10.0, 20.0);
    assert_eq!(slew(edge).to_bits(), decay_step(edge, v, h / td).to_bits());
    let outside = below(edge);
    assert_eq!(
        slew(outside).to_bits(),
        written_form(outside, v, td, h, rising).to_bits()
    );
    assert!(units_of(v, slew(edge), slew(outside)) <= 4.0);
    // The smallest state below the falling band: the falling edge.
    let first = smallest(|y| v - y < falling * td, 22.0, 30.0);
    assert_eq!(
        slew(first).to_bits(),
        written_form(first, v, td, h, falling).to_bits()
    );
    let inside = below(first);
    assert_eq!(
        slew(inside).to_bits(),
        decay_step(inside, v, h / td).to_bits()
    );
    assert!(units_of(first, slew(first), slew(inside)) <= 4.0);
    // The two forms differ in general, so the comparisons above tell them apart.
    assert_ne!(
        written_form(edge, v, td, h, rising).to_bits(),
        decay_step(below(edge), v, h / td).to_bits()
    );
}

#[test]
fn the_switch_time_itself_is_still_at_the_rate() {
    // y = 0, v = 100: d = 100, the band 4, so the switch is at (100 - 4) / 0.5 = 192 s exactly.
    let (y, v) = (0.0, 100.0);
    assert_eq!(
        step(y, v, below(192.0)).to_bits(),
        (RISING * below(192.0)).to_bits()
    );
    assert_eq!(step(y, v, 192.0).to_bits(), 96.0f64.to_bits());
    let after = above(192.0);
    let decayed = (v - 4.0) + 4.0 * decay_fraction((after - 192.0) / TD);
    assert_eq!(step(y, v, after).to_bits(), decayed.to_bits());
    assert!(units_of(v, step(y, v, after), 96.0) <= 1.0);
    // The mirror image: y = 100, v = 0, d = -100, the band -2, the switch at 392 s.
    let (y, v) = (100.0, 0.0);
    assert_eq!(step(y, v, 392.0).to_bits(), 2.0f64.to_bits());
    assert_eq!(
        step(y, v, below(392.0)).to_bits(),
        (y + FALLING * below(392.0)).to_bits()
    );
    let after = above(392.0);
    let decayed = (v + 2.0) + -2.0 * decay_fraction((after - 392.0) / TD);
    assert_eq!(step(y, v, after).to_bits(), decayed.to_bits());
    // With inexact operands the same holds against the restated switch time.
    let mut state = 0x1211_0101;
    for _ in 0..5_000 {
        let (rising, td) = (
            log_uniform(&mut state, -8, 8),
            log_uniform(&mut state, -8, 8),
        );
        let v = signed(&mut state, -8, 8);
        let y = v - rising * td * uniform(&mut state, 1.5, 50.0);
        let switch_time = ((v - y) - rising * td) / rising;
        for h in [below(switch_time), switch_time] {
            let got = slew_step(y, v, td, h, -rising, rising);
            assert_eq!(got.to_bits(), (y + rising * h).to_bits());
        }
        let h = above(switch_time);
        let got = slew_step(y, v, td, h, -rising, rising);
        assert_eq!(got.to_bits(), written_form(y, v, td, h, rising).to_bits());
    }
}

/// `(v, rate, td)` for which the written form with `g = 1` does not give `v`: the first two are
/// the erratum's example, rising and falling.
const OFF_TARGET_WITHOUT_THE_RULE: [(f64, f64, f64); 5] = [
    (0.1, 0.3, 3.0),
    (0.1, -0.3, 3.0),
    (0.3, 1.0, 10.0),
    (0.1, 1.0, 10.0),
    (0.7, -1.0, 10.0),
];

#[test]
fn a_saturated_decay_after_the_switch_returns_the_input_bit_for_bit() {
    for (v, rate, td) in OFF_TARGET_WITHOUT_THE_RULE {
        let band = rate * td;
        assert_ne!(
            ((v - band) + band * 1.0).to_bits(),
            v.to_bits(),
            "({v}, {rate}, {td})"
        );
        let y = v - 5.0 * band;
        let slew = |h: f64| slew_step(y, v, td, h, -rate.abs(), rate.abs());
        let switch_time = ((v - y) - band) / rate;
        // The first step whose remaining decay saturates, on the kernel's own fraction.
        let saturates = |h: f64| decay_fraction((h - switch_time) / td) == 1.0;
        let first = smallest(saturates, switch_time + 37.0 * td, switch_time + 38.0 * td);
        for h in [
            first,
            above(first),
            switch_time + 40.0 * td,
            1e9,
            1e300,
            f64::MAX / 2.0,
        ] {
            assert_eq!(
                slew(h).to_bits(),
                v.to_bits(),
                "({v}, {rate}, {td}) over {h:e}"
            );
        }
        // One double earlier the step is the written form, to the bit.
        let h = below(first);
        assert_eq!(slew(h).to_bits(), written_form(y, v, td, h, rate).to_bits());
    }
}

#[test]
fn a_long_step_always_ends_at_the_input_where_the_written_form_often_would_not() {
    let mut state = 0x1211_0102;
    let mut would_miss = 0;
    for _ in 0..20_000 {
        let (rising, falling) = (
            log_uniform(&mut state, -10, 7),
            -log_uniform(&mut state, -10, 7),
        );
        let td = log_uniform(&mut state, -7, 10);
        let v = signed(&mut state, -7, 7);
        let rate = if xorshift(&mut state) & 1 == 0 {
            rising
        } else {
            falling
        };
        let y = v - rate * td * uniform(&mut state, 0.0, 40.0);
        let switch_time = (((v - y) - rate * td) / rate).max(0.0);
        let h = switch_time + td * uniform(&mut state, 38.0, 1e4);
        let got = slew_step(y, v, td, h, falling, rising);
        assert_eq!(got.to_bits(), v.to_bits(), "({y:e}, {v:e}, {td:e}, {h:e})");
        if ((v - rate * td) + rate * td).to_bits() != v.to_bits() {
            would_miss += 1;
        }
    }
    // About 16 % in the script check recorded on issue #1211.
    assert!(would_miss > 2_000, "only {would_miss} cases show the rule");
}

#[test]
fn a_nan_gives_nan_in_every_region_and_at_every_step_length() {
    let nans = [f64::NAN, -f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001)];
    let at = smallest(|a| decay_fraction(a) == 1.0, 37.0, 38.0);
    let steps = [
        0.0,
        1e-300,
        1e-9,
        1.0,
        TD * below(at),
        TD * at,
        TD * 38.0,
        1e9,
        f64::MAX / 2.0,
    ];
    for nan in nans {
        for h in steps {
            for other in [
                0.0,
                21.3,
                -1e308,
                f64::MAX,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ] {
                // A NaN distance takes the source chain's last branch, the linear one, where
                // the bare saturation rule would have returned a finite input (issue #1211).
                assert!(
                    step(nan, other, h).is_nan(),
                    "state NaN, v = {other:e}, h = {h:e}"
                );
                assert!(
                    step(other, nan, h).is_nan(),
                    "input NaN, y = {other:e}, h = {h:e}"
                );
            }
            assert!(step(nan, nan, h).is_nan());
        }
        // A NaN step, from each region.
        for y in [0.0, 99.0, 500.0] {
            assert!(step(y, 100.0, nan).is_nan(), "y = {y}, h NaN");
        }
        // A NaN time constant or rate: the classes floor theirs, the kernel still never panics.
        assert!(slew_step(0.0, 1.0, nan, 1.0, FALLING, RISING).is_nan());
    }
}

#[test]
fn a_nan_state_stays_nan_over_any_sequence_of_steps() {
    let mut state = 0x1211_0103;
    let mut y = step(0.0, f64::NAN, 1.0);
    for _ in 0..1_000 {
        let v = signed(&mut state, -20, 20);
        let h = log_uniform(&mut state, -30, 30);
        y = step(y, v, h);
        assert!(y.is_nan(), "washed out by v = {v:e} over {h:e}");
    }
}

#[test]
fn an_infinite_input_slews_at_the_finite_rate() {
    let mut state = 0x1211_0104;
    for _ in 0..5_000 {
        let y = signed(&mut state, -30, 30);
        let h = log_uniform(&mut state, -30, 30);
        assert_eq!(
            step(y, f64::INFINITY, h).to_bits(),
            (y + RISING * h).to_bits()
        );
        assert_eq!(
            step(y, f64::NEG_INFINITY, h).to_bits(),
            (y + FALLING * h).to_bits()
        );
    }
    // Even the longest step moves by the rate times the step, never to the infinity itself
    // while that product is finite.
    assert_eq!(step(0.0, f64::INFINITY, 1e300), 5e299);
    // An infinite state stays infinite toward a finite input, and is NaN toward an infinity of
    // its own sign (the distance is `inf - inf`).
    assert_eq!(step(f64::INFINITY, 0.0, 1.0), f64::INFINITY);
    assert_eq!(step(f64::NEG_INFINITY, 0.0, 1e300), f64::NEG_INFINITY);
    assert_eq!(step(f64::INFINITY, f64::NEG_INFINITY, 1.0), f64::INFINITY);
    assert!(step(f64::INFINITY, f64::INFINITY, 1.0).is_nan());
    // An infinite time constant freezes the state: the band is infinite, the step number zero.
    assert_eq!(
        slew_step(3.0, 100.0, f64::INFINITY, 1e9, FALLING, RISING),
        3.0
    );
}

#[test]
fn a_zero_step_returns_the_state_by_value_in_every_region() {
    let v = 100.0;
    for y in [
        -1e6, 0.0, 95.0, 96.0, 99.5, 100.0, 101.0, 102.0, 103.0, 1e6, 1e300,
    ] {
        for h in [0.0, -0.0] {
            assert_eq!(step(y, v, h).to_bits(), y.to_bits(), "y = {y}");
        }
    }
    // A `-0.0` state comes back `+0.0` in the linear region and while rising; while falling the
    // increment is `falling * 0`, a `-0.0`, and the sign stays. Equal by value in each case.
    assert_eq!(step(-0.0, 1.0, 0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(step(-0.0, 100.0, 0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(step(-0.0, -100.0, 0.0).to_bits(), (-0.0f64).to_bits());
}

#[test]
fn a_state_at_its_input_is_held_bit_for_bit() {
    let mut state = 0x1211_0105;
    for _ in 0..20_000 {
        let v = signed(&mut state, -1022, 1023);
        let (rising, td) = (
            log_uniform(&mut state, -100, 100),
            log_uniform(&mut state, -100, 100),
        );
        let h = log_uniform(&mut state, -200, 200);
        let got = slew_step(v, v, td, h, -rising, rising);
        assert_eq!(got.to_bits(), v.to_bits(), "({v:e}, {td:e}, {h:e})");
    }
}

/// **A limit of the written form, pinned as it is** (reported on the pull request of issue
/// #1211 for a decision; the note's section 1 says such a step "still has a finite, correct
/// result", which holds only for the first case here). When `v - y` overflows for finite
/// operands the distance is infinite, so the switch time is, and the whole step is at the rate.
#[test]
fn an_overflowing_distance_moves_at_the_rate_for_the_whole_step() {
    let (y, v): (f64, f64) = (-1e308, 1e308);
    assert!((v - y).is_infinite());
    // Before the true switch, with a finite travel: the exact response.
    assert_eq!(slew_step(y, v, 10.0, 1e7, -1e300, 1e300), -9e307);
    // Past the true switch (band 1e308, so the true switch is at 10 s): the step keeps the rate
    // and overshoots the exact response, which is `v - 1e308 e^-0.5`, about 3.93e307.
    assert_eq!(slew_step(y, v, 10.0, 15.0, -1e307, 1e307), 5e307);
    // A travel that overflows gives an infinity.
    assert_eq!(slew_step(y, v, 10.0, 1e3, -1e307, 1e307), f64::INFINITY);
    assert_eq!(slew_step(v, y, 10.0, 1e3, -1e307, 1e307), f64::NEG_INFINITY);
    // Only where both bands overflow too is the step linear, and then the decay step's
    // fallback keeps it finite.
    let got = slew_step(y, v, 1e200, 5e199, -1e200, 1e200);
    assert_eq!(got.to_bits(), decay_step(y, v, 0.5).to_bits());
    assert!(got.is_finite());
}

#[test]
fn a_step_stays_between_state_and_input_and_within_the_rate() {
    let mut state = 0x1211_0106;
    for round in 0..40_000 {
        let wide = round % 4 == 0;
        let (rising, falling) = if wide {
            (
                log_uniform(&mut state, -100, 100),
                -log_uniform(&mut state, -100, 100),
            )
        } else {
            (
                log_uniform(&mut state, -10, 10),
                -log_uniform(&mut state, -10, 10),
            )
        };
        let td = log_uniform(&mut state, -40, 40);
        let (y, v) = if wide {
            (signed(&mut state, -200, 200), signed(&mut state, -200, 200))
        } else {
            (signed(&mut state, -10, 10), signed(&mut state, -10, 10))
        };
        let h = td * log_uniform(&mut state, -60, 60);
        let got = slew_step(y, v, td, h, falling, rising);
        let scale = larger(y, v);
        let (low, high) = (y.min(v), y.max(v));
        let outside = if got < low {
            units_of(scale, got, low)
        } else if got > high {
            units_of(scale, got, high)
        } else {
            0.0
        };
        assert!(
            got.is_finite() && outside <= 1.0,
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) = {got:e}"
        );
        // It never moves further than the rate allows over the step.
        let rate = if v > y { rising } else { -falling };
        let allowed = rate * h;
        let moved = (got - y).abs();
        assert!(
            moved <= allowed || units_of(scale, moved, allowed) <= 4.0,
            "moved {moved:e}, the rate allows {allowed:e}: \
             slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e})"
        );
    }
}
