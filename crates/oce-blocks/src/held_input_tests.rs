//! Edge cases of the decay kernels in [`crate::held_input`]: `decay_fraction` and `decay_step`
//! at each branch threshold, on both sides, and at the special values the design note rules on
//! (`docs/design/block-wise-hold.md`, sections 1 and 2, with the errata of issue #1211).
//!
//! A branch is identified by restating its form here and comparing bits: these tests pin *which*
//! form a step takes. That the forms are the right responses is the oracle's to show
//! (`held_input_oracle_tests.rs`) and the fine-step reference's (`held_input_reference_tests.rs`).

use crate::held_input::{decay_fraction, decay_step};
use crate::held_input_test_support::{
    above, below, larger, log_uniform, signed, smallest, units_apart, units_of,
};
use crate::math;

/// The step number from which `g` is exactly 1, found on the kernel's own bits.
fn saturation() -> f64 {
    smallest(|a| decay_fraction(a) == 1.0, 37.0, 38.0)
}

/// Step numbers on both sides of every threshold `decay_step` has in `a`, and the ends of the
/// range: below and at saturation, far past it, and infinite.
fn step_numbers() -> Vec<f64> {
    let at = saturation();
    vec![
        f64::from_bits(1),
        1e-300,
        1e-18,
        1e-8,
        0.5,
        1.0,
        36.0,
        below(at),
        at,
        above(at),
        40.0,
        1e18,
        f64::MAX,
        f64::INFINITY,
    ]
}

/// The increment form of the note, restated.
fn increment_form(x: f64, target: f64, a: f64) -> f64 {
    x + (target - x) * decay_fraction(a)
}

#[test]
fn the_fraction_has_its_special_values_bit_for_bit() {
    assert_eq!(decay_fraction(0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(decay_fraction(-0.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(decay_fraction(f64::INFINITY).to_bits(), 1.0f64.to_bits());
    assert_eq!(decay_fraction(f64::MAX).to_bits(), 1.0f64.to_bits());
    assert_eq!(decay_fraction(1e18).to_bits(), 1.0f64.to_bits());
    assert!(decay_fraction(f64::NAN).is_nan());
    assert!(decay_fraction(-f64::NAN).is_nan());
    // Outside the domain the result is the expression's IEEE value, and never a panic.
    assert_eq!(decay_fraction(f64::NEG_INFINITY), f64::NEG_INFINITY);
    assert!(decay_fraction(-1.0) < 0.0);
}

#[test]
fn a_step_number_below_two_to_the_minus_54_is_its_own_fraction() {
    let mut inputs = vec![
        f64::MIN_POSITIVE,
        1e-300,
        1e-100,
        1e-18,
        f64::from_bits(0x3c8f_ffff_ffff_ffff),
    ];
    for k in 0..52 {
        inputs.push(f64::from_bits(1 << k));
        inputs.push(f64::from_bits((2 << k) - 1));
    }
    for a in inputs {
        assert_eq!(decay_fraction(a).to_bits(), a.to_bits(), "g({a:e})");
    }
    // At 2^-54 itself the polynomial runs, and the result is still within a unit of `a`.
    let at = f64::from_bits(0x3c90_0000_0000_0000);
    assert!(units_apart(decay_fraction(at), at) <= 1);
}

#[test]
fn the_fraction_rounds_to_one_from_54_ln_2_on_and_never_before() {
    let at = saturation();
    // 54 ln 2 is 37.429947750237046...; the kernel's threshold is within a few doubles of it.
    let exact = f64::from_bits(0x4042_b708_8723_20e2);
    assert!(
        units_apart(at, exact) <= 8,
        "saturation at {at:e} ({:#x})",
        at.to_bits()
    );
    // The neighbourhood has no stray value: 4096 doubles on each side.
    let (mut lower, mut upper) = (at, at);
    for _ in 0..4096 {
        lower = below(lower);
        let g = decay_fraction(lower);
        assert!(g < 1.0 && g > 0.999_999_999_999_999, "g({lower:e}) = {g:e}");
        assert_eq!(
            decay_fraction(upper).to_bits(),
            1.0f64.to_bits(),
            "{upper:e}"
        );
        upper = above(upper);
    }
    // And no value of the fraction leaves [0, 1] or passes 1 early, over the whole range.
    let mut state = 0x1211_0001;
    for _ in 0..20_000 {
        let a = log_uniform(&mut state, -1074 + 53, 1023);
        let g = decay_fraction(a);
        assert!((0.0..=1.0).contains(&g), "g({a:e}) = {g:e}");
        assert_eq!(g == 1.0, a >= at, "g({a:e}) = {g:e}");
    }
}

/// Pairs for which the increment form with `g = 1` does not give the target: the reason for the
/// saturation rule. The first is the note's example.
const OFF_TARGET_WITHOUT_THE_RULE: [(f64, f64); 4] =
    [(72.0, 21.3), (-72.0, 21.3), (1e10, 0.1), (-0.3, 1e-3)];

#[test]
fn a_saturated_step_returns_the_target_bit_for_bit() {
    let at = saturation();
    for (x, target) in OFF_TARGET_WITHOUT_THE_RULE {
        assert_ne!(
            (x + (target - x) * 1.0).to_bits(),
            target.to_bits(),
            "({x:e}, {target:e}) would not show the rule"
        );
        for a in [
            at,
            above(at),
            38.0,
            40.0,
            746.0,
            1e18,
            f64::MAX,
            f64::INFINITY,
        ] {
            let got = decay_step(x, target, a);
            assert_eq!(
                got.to_bits(),
                target.to_bits(),
                "({x:e}, {target:e}, {a:e})"
            );
        }
        // One double before saturation the step is the increment form, to the bit.
        let got = decay_step(x, target, below(at));
        assert_eq!(
            got.to_bits(),
            increment_form(x, target, below(at)).to_bits()
        );
    }
    // Every target comes back with its own bits, a zero of either sign included.
    let mut state = 0x1211_0002;
    for _ in 0..20_000 {
        let (x, target) = (signed(&mut state, -300, 300), signed(&mut state, -300, 300));
        let a = at * (1.0 + log_uniform(&mut state, -52, 60));
        assert_eq!(decay_step(x, target, a).to_bits(), target.to_bits());
    }
    for target in [0.0, -0.0, f64::from_bits(1), -f64::MAX] {
        assert_eq!(decay_step(1.0, target, at).to_bits(), target.to_bits());
    }
}

#[test]
fn a_steady_state_is_held_bit_for_bit_at_every_step_number() {
    let mut state = 0x1211_0003;
    let mut values = vec![21.3, -1e308, f64::MAX, -f64::MAX, f64::from_bits(1), 1e-300];
    for _ in 0..2_000 {
        values.push(signed(&mut state, -1022, 1023));
    }
    for x in values {
        for a in step_numbers() {
            assert_eq!(decay_step(x, x, a).to_bits(), x.to_bits(), "({x:e}, {a:e})");
        }
        let a = log_uniform(&mut state, -60, 60);
        assert_eq!(decay_step(x, x, a).to_bits(), x.to_bits(), "({x:e}, {a:e})");
    }
}

#[test]
fn zeros_of_either_sign_stay_zero_and_only_saturation_keeps_a_negative_sign() {
    let at = saturation();
    for (x, target) in [(0.0, 0.0), (0.0, -0.0), (-0.0, 0.0), (-0.0, -0.0)] {
        for a in [f64::from_bits(1), 1e-18, 0.5, below(at)] {
            // `x + (target - x) g`: the sum of two zeros is `+0` unless both are `-0`, and the
            // increment is `-0` only for `(+0, -0)`.
            assert_eq!(decay_step(x, target, a).to_bits(), 0.0f64.to_bits());
        }
        for a in [at, 1e18, f64::INFINITY] {
            assert_eq!(decay_step(x, target, a).to_bits(), target.to_bits());
        }
    }
}

#[test]
fn a_zero_step_number_returns_the_state_by_value() {
    let mut state = 0x1211_0004;
    for _ in 0..20_000 {
        let (x, target) = (
            signed(&mut state, -1022, 1023),
            signed(&mut state, -1022, 1023),
        );
        for a in [0.0, -0.0] {
            // Equal by value, and for a non-zero state that is equal bits; this holds through
            // the overflow fallback too, which is `x * 1 + target * 0`.
            assert_eq!(decay_step(x, target, a).to_bits(), x.to_bits());
        }
    }
    assert_eq!(
        decay_step(-1e308, 1e308, 0.0).to_bits(),
        (-1e308f64).to_bits()
    );
    // A `-0.0` state comes back `+0.0`: the state plus an increment that is exactly zero.
    assert_eq!(decay_step(-0.0, 5.0, 0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(decay_step(0.0, -5.0, 0.0).to_bits(), 0.0f64.to_bits());
    // The rule is for finite operands: an infinity times the zero fraction is NaN, which is why
    // the evaluator skips the advance at a zero step and does not rest on the kernel.
    assert!(decay_step(1.0, f64::INFINITY, 0.0).is_nan());
    assert!(decay_step(f64::NEG_INFINITY, 1.0, 0.0).is_nan());
}

#[test]
fn the_overflow_fallback_is_finite_where_the_increment_form_is_not() {
    // The note's case: the increment form gives an infinity, the fallback about -2.13e307.
    let got = decay_step(-1e308, 1e308, 0.5);
    assert!(increment_form(-1e308, 1e308, 0.5).is_infinite());
    assert_eq!(
        got.to_bits(),
        (-1e308 * math::exp(-0.5) + 1e308 * decay_fraction(0.5)).to_bits()
    );
    assert!(
        got.is_finite() && (-2.14e307..-2.12e307).contains(&got),
        "{got:e}"
    );
    // Every pair whose difference overflows gives a finite state between the two operands, at
    // every step number, in both directions.
    let mut state = 0x1211_0005;
    let mut pairs = vec![
        (-1e308, 1e308),
        (f64::MAX, -f64::MAX),
        (-f64::MAX, f64::MAX),
    ];
    for _ in 0..5_000 {
        let pair = (
            log_uniform(&mut state, 1023, 1024),
            -log_uniform(&mut state, 1023, 1024),
        );
        pairs.push(pair);
        pairs.push((pair.1, pair.0));
    }
    for (x, target) in pairs {
        assert!((target - x).is_infinite());
        let mut numbers = step_numbers();
        numbers.push(log_uniform(&mut state, -60, 6));
        for a in numbers {
            let got = decay_step(x, target, a);
            let (low, high) = (x.min(target), x.max(target));
            assert!(
                got.is_finite() && low <= got && got <= high,
                "decay_step({x:e}, {target:e}, {a:e}) = {got:e}"
            );
        }
    }
}

#[test]
fn the_fallback_starts_exactly_where_the_difference_stops_being_finite() {
    // From x = -MAX, `target - x` first rounds to infinity at target = 2^970.
    let x = -f64::MAX;
    let first = smallest(|target| (target - x).is_infinite(), 1.0, f64::MAX);
    assert_eq!(first.to_bits(), 0x7c90_0000_0000_0000);
    let last = below(first);
    for a in [1e-18, 1e-3, 0.5, 1.0, 10.0, 36.0] {
        let (g, e) = (decay_fraction(a), math::exp(-a));
        assert_eq!(
            decay_step(x, first, a).to_bits(),
            (x * e + first * g).to_bits(),
            "fallback at {a:e}"
        );
        assert_eq!(
            decay_step(x, last, a).to_bits(),
            increment_form(x, last, a).to_bits(),
            "increment form at {a:e}"
        );
        // The two forms meet: neighbouring targets give neighbouring states.
        let apart = units_of(f64::MAX, decay_step(x, first, a), decay_step(x, last, a));
        assert!(
            apart <= 4.0,
            "{apart} units apart across the switch at {a:e}"
        );
    }
    // An infinite operand never takes the fallback: the IEEE result of the increment form.
    assert_eq!(decay_step(1.0, f64::INFINITY, 0.5), f64::INFINITY);
    assert_eq!(decay_step(-f64::MAX, f64::INFINITY, 1e-18), f64::INFINITY);
    assert_eq!(
        decay_step(f64::MAX, f64::NEG_INFINITY, 36.0),
        f64::NEG_INFINITY
    );
}

#[test]
fn a_nan_operand_gives_nan_in_every_branch_and_at_every_step_length() {
    let nans = [f64::NAN, -f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001)];
    let others = [
        0.0,
        -0.0,
        21.3,
        -1e308,
        1e308,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for nan in nans {
        for a in step_numbers().into_iter().chain([0.0]) {
            for other in others {
                // The erratum of issue #1211: a NaN state with a finite target is NaN on both
                // sides of saturation, where the bare rule would have returned the target.
                assert!(
                    decay_step(nan, other, a).is_nan(),
                    "state NaN, {other:e}, {a:e}"
                );
                assert!(
                    decay_step(other, nan, a).is_nan(),
                    "target NaN, {other:e}, {a:e}"
                );
            }
            assert!(decay_step(nan, nan, a).is_nan());
        }
        // A NaN step number, with a pair that would take each of the two forms.
        for (x, target) in [(1.0, 2.0), (2.0, 2.0), (-1e308, 1e308)] {
            assert!(
                decay_step(x, target, nan).is_nan(),
                "({x:e}, {target:e}, NaN)"
            );
        }
    }
}

#[test]
fn a_nan_state_stays_nan_over_any_sequence_of_steps() {
    let mut state = 0x1211_0006;
    let mut x = f64::NAN;
    for _ in 0..1_000 {
        let target = signed(&mut state, -20, 20);
        let a = log_uniform(&mut state, -60, 60);
        x = decay_step(x, target, a);
        assert!(x.is_nan(), "washed out by target {target:e} over {a:e}");
    }
}

#[test]
fn an_infinite_target_gives_that_infinity_and_an_infinite_state_the_stated_form() {
    let at = saturation();
    for infinity in [f64::INFINITY, f64::NEG_INFINITY] {
        for x in [0.0, -0.0, 21.3, -1e308, f64::MAX, -f64::MAX] {
            for a in [
                f64::from_bits(1),
                1e-18,
                0.5,
                below(at),
                at,
                1e18,
                f64::INFINITY,
            ] {
                assert_eq!(decay_step(x, infinity, a), infinity, "({x:e}, {a:e})");
            }
        }
        // An infinite state: below saturation the increment form is `inf + (-inf) g`, a NaN,
        // also toward the same infinity; at saturation the step returns the target itself.
        for target in [0.0, 21.3, -1e308, infinity, -infinity] {
            for a in [f64::from_bits(1), 0.5, below(at)] {
                assert!(
                    decay_step(infinity, target, a).is_nan(),
                    "({target:e}, {a:e})"
                );
            }
            for a in [at, 1e18, f64::INFINITY] {
                assert_eq!(decay_step(infinity, target, a).to_bits(), target.to_bits());
            }
        }
    }
}

#[test]
fn a_step_never_leaves_the_span_of_its_operands_by_more_than_a_unit() {
    let mut state = 0x1211_0007;
    for round in 0..40_000 {
        let (x, target) = if round % 2 == 0 {
            (signed(&mut state, -30, 30), signed(&mut state, -30, 30))
        } else {
            (
                signed(&mut state, -1022, 1023),
                signed(&mut state, -1022, 1023),
            )
        };
        let a = log_uniform(&mut state, -60, 60);
        let got = decay_step(x, target, a);
        let (low, high) = (x.min(target), x.max(target));
        let outside = if got < low {
            units_of(larger(x, target), got, low)
        } else if got > high {
            units_of(larger(x, target), got, high)
        } else {
            0.0
        };
        assert!(
            got.is_finite() && outside <= 1.0,
            "decay_step({x:e}, {target:e}, {a:e}) = {got:e}"
        );
        // And it moves toward the target: a longer step is never further from it.
        let longer = decay_step(x, target, a * 2.0);
        let (near, far) = ((longer - target).abs(), (got - target).abs());
        assert!(
            near <= far || units_of(larger(x, target), longer, got) <= 2.0,
            "({x:e}, {target:e}): {a:e} gives {got:e}, twice that {longer:e}"
        );
    }
}
