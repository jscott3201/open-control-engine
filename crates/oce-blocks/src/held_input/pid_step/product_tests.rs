//! The helpers of the listing, exactly (section 11, item 1 of the note): the products against
//! integer arithmetic, the logarithm of a product against decimal references, the bisection against
//! predicates with a known threshold, and what the listing requires of `exp`, `expm1` and `log`.
//!
//! `frexp` and `scalbn` are held to an integer definition of their bits, `frexp` at the infinities
//! and a NaN included, in `math_exact_tests.rs`.

use super::integer_products::Magnitude;
use super::trace::{self, traced};
use super::{BIG, CUT, DOWN, LN2, Product, UP, lnq, locate, q, shape, xprod};
use crate::held_input_test_support::{above, below, units_apart, xorshift};

/// The kernel's product of the lists against the integer one, in every field.
fn assert_product(nums: &[f64], dens: &[f64]) {
    let got = xprod(nums, dens);
    let odd = nums.iter().filter(|x| x.is_sign_negative()).count() % 2 == 1;
    assert_eq!(got.negative, odd, "the sign of {nums:?} / {dens:?}");
    let want = Magnitude::product(nums, dens);
    if want.is_zero() {
        assert_eq!((got.m.to_bits(), got.exponent), (0, 0));
    } else {
        let (m, exponent) = want.fraction_and_exponent();
        assert_eq!(
            (got.m.to_bits(), i64::from(got.exponent)),
            (m.to_bits(), exponent),
            "{nums:?} / {dens:?}"
        );
        let logarithm = f64::from(got.exponent) * LN2 + crate::math::log(got.m);
        assert_eq!(lnq(nums, dens).to_bits(), logarithm.to_bits());
    }
    let value = want.to_double();
    assert_eq!(
        q(nums, dens).to_bits(),
        if odd { -value } else { value }.to_bits(),
        "{nums:?} / {dens:?}"
    );
}

/// A finite non-zero double from a pool that reaches every exponent: raw bit patterns, subnormals
/// and the ends of the range.
fn factor(state: &mut u64) -> f64 {
    let ends = [
        f64::from_bits(1),
        f64::from_bits(0x000f_ffff_ffff_ffff),
        f64::MIN_POSITIVE,
        f64::MAX,
        1e-13,
        1.0,
        DOWN,
        BIG,
    ];
    loop {
        let bits = xorshift(state);
        let x = match bits % 8 {
            0 => ends[usize::try_from(xorshift(state) % 8).unwrap()],
            1 => f64::from_bits(xorshift(state) >> 12 | (xorshift(state) & (1 << 63))),
            _ => f64::from_bits(xorshift(state)),
        };
        if x.is_finite() && x != 0.0 {
            return x;
        }
    }
}

#[test]
fn a_product_is_its_factors_rounded_in_one_after_another() {
    let mut state = 0x1229_0001;
    // Products whose plain double form loses its value on the way although the product has one.
    let (mut overflows, mut vanishes, mut subnormals) = (0, 0, 0);
    for _ in 0..60_000 {
        let nums: Vec<f64> = (0..=xorshift(&mut state) % 9)
            .map(|_| factor(&mut state))
            .collect();
        let dens: Vec<f64> = (0..xorshift(&mut state) % 6)
            .map(|_| factor(&mut state).abs())
            .collect();
        assert_product(&nums, &dens);
        let result = q(&nums, &dens).abs();
        if result >= f64::MIN_POSITIVE && result.is_finite() {
            let mut partial = 1.0f64;
            let mut lost_to = [false; 3];
            for &x in &nums {
                partial *= x.abs();
                lost_to[0] |= partial == f64::INFINITY;
                lost_to[1] |= partial == 0.0;
                lost_to[2] |= partial.is_subnormal();
            }
            overflows += u32::from(lost_to[0]);
            vanishes += u32::from(lost_to[1]);
            subnormals += u32::from(lost_to[2]);
        }
    }
    assert!(
        overflows > 2_000 && vanishes > 2_000 && subnormals > 200,
        "{overflows} {vanishes} {subnormals}"
    );
}

#[test]
fn the_products_the_note_names_survive_their_partial_overflows() {
    // `Ti = 1e308` with `Ni = 10`: the time constant is beyond the range, the step number is not.
    assert_product(&[1.0], &[1e308, 10.0]);
    assert_eq!(q(&[1.0], &[1e308, 10.0]), 1e-309);
    // A `Td / Nd` that is infinite, and one that is subnormal.
    assert_product(&[1e300, 1e-13], &[f64::MAX]);
    assert_product(&[1e-13, 3.0], &[1e-13, f64::MAX]);
    // The nine-factor list of V6 at both ends: the exponent stays far inside C7's bound.
    let max = f64::MAX;
    let tiny = f64::from_bits(1);
    assert_product(&[max; 7], &[1e-13, 1e-13]);
    assert_product(&[tiny; 7], &[max, max]);
    assert!(xprod(&[max; 7], &[1e-13, 1e-13]).exponent.abs() < 1 << 15);
    assert!(xprod(&[tiny; 7], &[max, max]).exponent.abs() < 1 << 15);
}

#[test]
fn a_product_leaves_the_range_only_where_its_value_does() {
    let tiny = f64::from_bits(1);
    let max = f64::MAX;
    // The largest double, the product just above it, and the first that rounds to an infinity.
    assert_eq!(q(&[max], &[]), max);
    assert_eq!(q(&[max, above(1.0)], &[]), f64::INFINITY);
    assert_eq!(q(&[-max, 2.0, 0.5], &[]), -max);
    assert_eq!(q(&[-max, 2.0], &[]), f64::NEG_INFINITY);
    // Half the smallest double is a tie that goes to zero; a hair above it does not.
    assert_eq!(q(&[tiny, 0.5], &[]).to_bits(), 0);
    assert_eq!(q(&[tiny, -0.5], &[]).to_bits(), 1 << 63);
    assert_eq!(q(&[tiny, above(0.5)], &[]), tiny);
    assert_eq!(q(&[tiny, 0.25], &[]).to_bits(), 0);
    // A subnormal result is rounded once, ties to even.
    assert_eq!(q(&[tiny, 1.5], &[]).to_bits(), 2);
    assert_eq!(q(&[tiny, 2.5], &[]).to_bits(), 2);
    for (nums, dens) in [
        (vec![max, above(1.0)], vec![]),
        (vec![tiny, 0.5], vec![]),
        (vec![tiny, above(0.5)], vec![]),
        (vec![f64::MIN_POSITIVE, below(1.0)], vec![]),
        (vec![1e-160, 1.23e-160], vec![7.0]),
    ] {
        assert_product(&nums, &dens);
    }
}

#[test]
fn a_zero_factor_gives_a_zero_with_the_sign_of_the_list() {
    for (nums, negative) in [
        (&[0.0, 3.0][..], false),
        (&[-0.0, 3.0], true),
        (&[-0.0, -3.0], false),
        (&[f64::MAX, f64::MAX, -0.0], true),
        (&[0.0, -0.0], true),
    ] {
        let product = xprod(nums, &[2.0]);
        assert_eq!(
            (product.negative, product.m.to_bits(), product.exponent),
            (negative, 0, 0),
            "{nums:?}"
        );
        assert_eq!(
            q(nums, &[2.0]).to_bits(),
            u64::from(negative) << 63,
            "{nums:?}"
        );
    }
}

#[test]
fn a_non_finite_factor_passes_through_as_c3_defines_it() {
    // No step of the listing is known to form one (C9). `frexp` hands it back with the exponent 0.
    assert_eq!(q(&[f64::INFINITY, 2.0], &[]), f64::INFINITY);
    assert_eq!(q(&[f64::NEG_INFINITY, 2.0], &[3.0]), f64::NEG_INFINITY);
    assert!(q(&[f64::NAN, 2.0], &[]).is_nan());
}

/// The natural logarithm of the exact product, correctly rounded, from Python's `decimal` at 80
/// digits: `(product of Fraction(x)).ln()`.
type Logarithm = (&'static [f64], &'static [f64], f64);

/// The smallest double.
const TINY: f64 = f64::from_bits(1);

const LOGARITHMS: [Logarithm; 13] = [
    (&[1.0, 2.0], &[], core::f64::consts::LN_2),
    (&[f64::MAX, f64::MAX], &[], 1419.565425786768),
    (&[TINY, TINY], &[], -1488.8801438427624),
    (&[f64::MAX; 7], &[1e-13, 1e-13], 5028.346202671533),
    (&[TINY; 7], &[f64::MAX, f64::MAX], -6630.645929236437),
    (&[1.0], &[1e308, 10.0], -711.4987937351601),
    (&[0.1, 0.9, 0.03], &[0.5], -5.221356325411908),
    (&[1.0000000000000002], &[], 2.2204460492503128e-16),
    (&[0.9999999999999999], &[], -1.1102230246251565e-16),
    (&[3.0], &[2.9999999999999996], 1.4802973661668756e-16),
    (&[1e-320, 7.25], &[1e300], -1425.621767320321),
    (
        &[5.527147875260445e-76, 1e300, 1e300, 1e-300],
        &[],
        517.4887327582273,
    ),
    (&[1e200, 1e200, 1e-13], &[1e-13, 3.0], 919.9354249089502),
];

#[test]
fn the_logarithm_of_a_product_exists_where_the_product_does_not() {
    for (nums, dens, want) in LOGARITHMS {
        let got = lnq(nums, dens);
        // With `u = 2^-53`: the constant `ln 2` and its product with `E` are each within `u` of
        // `E ln 2`, the mantissa of `n` factors within `n u`, `log` within one unit of a value
        // below 1, and the sum rounds once more.
        let u = f64::EPSILON / 2.0;
        let factors = nums.len() + dens.len();
        let bound = u * (3.0 * want.abs() + factors as f64 + 3.0);
        assert!(
            (got - want).abs() <= bound,
            "ln({nums:?} / {dens:?}) = {got:e}, exact {want:e}"
        );
    }
    assert_eq!(q(&[f64::MAX, f64::MAX], &[]), f64::INFINITY);
    assert!(lnq(&[f64::MAX, f64::MAX], &[]).is_finite());
    // A power of two's logarithm: `E` is one more than the power, and `m` is 1/2.
    assert_eq!(lnq(&[1.0], &[]), LN2 + crate::math::log(0.5));
}

#[test]
fn a_bisection_finds_the_first_double_at_which_the_predicate_holds() {
    let tiny = f64::from_bits(1);
    let max = f64::MAX;
    let cases = [
        (tiny, 1.0),
        (tiny, tiny),
        (f64::from_bits(2), 1.0),
        (f64::from_bits(0x0004_5678_9abc_def0), 1e-300),
        (f64::from_bits(0x000f_ffff_ffff_ffff), 1.0),
        (f64::MIN_POSITIVE, 1.0),
        (0.3, 1e5),
        (below(2_500.0), 2_500.0),
        (2_500.0, 2_500.0),
        (below(max), max),
        (max, max),
        (1.0, max),
        (tiny, max),
    ];
    for (threshold, end) in cases {
        let mut evaluated = Vec::new();
        let (found, trace) = traced(|| {
            locate(
                |s| {
                    evaluated.push(s);
                    s >= threshold
                },
                end,
            )
        });
        assert_eq!(
            found.to_bits(),
            threshold.to_bits(),
            "{threshold:e} {end:e}"
        );
        assert!(evaluated.iter().all(|&s| s > 0.0 && s < end));
        assert_eq!(trace.bisections, [u32::try_from(evaluated.len()).unwrap()]);
        assert!(evaluated.len() <= 63);
    }
    // The bound is reached: 63 halvings from the largest double, where the predicate holds only
    // there. One that holds from the first pattern on takes the shorter half each time, and 62.
    let (_, trace) = traced(|| locate(|s| s >= max, max));
    assert_eq!(trace.bisections, [63]);
    let (_, trace) = traced(|| locate(|_| true, max));
    assert_eq!(trace.bisections, [62]);
    // Two equal thresholds one pattern apart are told apart at every scale.
    for end in [1e-310, 1e-100, 1.0, 1e300] {
        let threshold = end * 0.7;
        let next = above(threshold);
        assert_eq!(locate(|s| s >= next, end), next);
        assert_eq!(locate(|s| s > threshold, end), next);
    }
}

#[test]
fn the_shape_has_one_value_on_both_sides_of_its_form_change() {
    // `v (1 - exp(-z)) / z` with `z = v dq`.
    assert_eq!(shape(3.5, 0.0, 0.0), 3.5);
    assert_eq!(shape(f64::INFINITY, 0.0, 0.0), f64::INFINITY);
    assert_eq!(shape(4.0, f64::INFINITY, 0.25), 4.0);
    for dq in [1.0, 0.5, 0.25, 1e-10, below(1.0)] {
        let at = shape(1.0 / dq, 1.0, dq);
        let after = shape(1.0 / dq, above(1.0), dq);
        assert!(units_apart(at, after) <= 3, "{dq:e}: {at:e} {after:e}");
        let exact = (1.0 - 0.367_879_441_171_442_33) / dq;
        assert!(units_apart(at, exact) <= 3, "{dq:e}: {at:e} {exact:e}");
    }
    // At `z = 1` itself it is the first form, `v (1 - exp(-1))`: `v` and `dq` that do not belong
    // together tell the two apart.
    let g = 1.0 - 0.367_879_441_171_442_33;
    assert!(units_apart(shape(5.0, 1.0, 0.25), 5.0 * g) <= 3);
    assert!(units_apart(shape(5.0, above(1.0), 0.25), 4.0 * g) <= 3);
    // The form at `z <= 1` needs neither `v` nor `z` to be ordinary.
    let tiny = f64::from_bits(1);
    assert_eq!(shape(tiny, tiny, 1.0), tiny);
}

#[test]
fn the_constants_have_the_bits_of_the_listing() {
    assert_eq!(LN2.to_bits(), 0x3fe6_2e42_fefa_39ef);
    // 2^900 and 2^250 by repeated doubling.
    let power = |n: u32| (0..n).fold(1.0f64, |x, _| x * 2.0);
    assert_eq!(BIG, power(900));
    assert_eq!(UP, power(250));
    assert_eq!(DOWN, 1.0 / power(250));
    assert_eq!(CUT, 746.0);
}

/// C4, through the functions as the kernel calls them.
#[test]
fn the_maths_functions_meet_what_the_listing_relies_on() {
    let infinity = f64::INFINITY;
    assert_eq!(trace::exp(-infinity).to_bits(), 0);
    assert_eq!(trace::exp(-CUT).to_bits(), 0);
    assert_eq!(trace::exp(infinity), infinity);
    assert_eq!(trace::exp(710.0), infinity);
    assert_eq!(trace::expm1(-infinity), -1.0);
    assert_eq!(trace::expm1(-0.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(trace::expm1(710.0), infinity);
    assert_eq!(trace::log(0.0), -infinity);
    assert_eq!(trace::log(infinity), infinity);
    assert_eq!(trace::log(1.0).to_bits(), 0);
    for negative in [-f64::from_bits(1), -1.0, -f64::MAX, -infinity] {
        assert!(trace::log(negative).is_nan(), "log({negative:e})");
    }
    for function in [trace::exp, trace::expm1, trace::log] {
        assert!(function(f64::NAN).is_nan());
    }
    // `expm1(x) = x` bit for bit below 2^-54: a neighbour of `x` there would let `ga / a` differ
    // from 1 and turn a step into a NaN.
    for x in [
        f64::from_bits(1),
        f64::from_bits(0x000f_ffff_ffff_ffff),
        f64::MIN_POSITIVE,
        below(f64::from_bits(0x3c90_0000_0000_0000)),
    ] {
        for x in [x, -x] {
            assert_eq!(trace::expm1(x).to_bits(), x.to_bits(), "expm1({x:e})");
        }
    }
    let two_to_the_minus_54 = (0..54).fold(1.0f64, |x, _| x / 2.0);
    assert_eq!(two_to_the_minus_54.to_bits(), 0x3c90_0000_0000_0000);
}

#[test]
fn a_product_reports_its_parts_as_the_threshold_of_i11_reads_them() {
    // I11 asks whether the product is above 1, which is `E > 1 or (E = 1 and m > 0.5)`.
    let above_one = |nums: &[f64], dens: &[f64]| {
        let Product { m, exponent, .. } = xprod(nums, dens);
        exponent > 1 || (exponent == 1 && m > 0.5)
    };
    assert!(!above_one(&[1.0], &[]));
    assert!(above_one(&[above(1.0)], &[]));
    assert!(!above_one(&[below(1.0)], &[]));
    assert!(above_one(&[2.0], &[]));
    assert!(above_one(&[1e200, 1e200], &[1e300]));
    assert!(!above_one(&[1e-200, 1e-200], &[1e-300]));
}
