//! Oracle cross-checks for [`crate::math`]: the helpers it defines in place of `std`-only `f64`
//! methods return the bits those methods return, and `expm1` and `log1p` hold their IEEE special
//! values, their identities and the decimal references of the pinned strict-bit table, through
//! the module the blocks call. The re-exported `libm` functions are checked against `std` in
//! `crates/oce-blocks/tests/libm_std_parity.rs`; `frexp` and `scalbn` against an integer definition
//! of their bits in `math_exact_tests.rs`.

use crate::math;

/// The `no_std` `rem_euclid` helper is the expression `f64::rem_euclid` evaluates, so it returns
/// the method's bits for every operand pair the periodic table can see: signed, zero, subnormal,
/// non-finite and NaN dividends against positive, negative and non-finite periods.
#[test]
// The oracle is the `std` method itself, which the crate root denies everywhere else.
#[allow(clippy::disallowed_methods)]
fn rem_euclid_helper_reproduces_the_std_method_bit_for_bit() {
    let operands = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        -0.5,
        3.0,
        -3.0,
        7.25,
        -7.25,
        86_400.0,
        -86_400.0,
        1e-300,
        -1e-300,
        f64::from_bits(1),
        1e300,
        -1e300,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    for x in operands {
        for rhs in operands {
            let (got, want) = (math::rem_euclid(x, rhs), x.rem_euclid(rhs));
            assert!(
                got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()),
                "rem_euclid({x:e}, {rhs:e}): helper {got:e}, std {want:e}"
            );
        }
    }
}

/// The pinned strict-bit table of `expm1` and `log1p` (issue #1209): each input with its correctly
/// rounded reference from `derive_functions.py` (Python's `decimal`, no `libm`) and the bits the
/// pinned `libm` returned. The native Linux strict-bit cells hold every cell to `observed` exactly;
/// here the module's result is held to one unit of `reference`, a claim that does not depend on the
/// target, so it holds on every target this suite runs on.
const FUNCTION_TABLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../oce-conformance/tests/fixtures/strict_bits/functions.tsv"
));

/// `f64` bits in an order that follows the values: `-0` and `+0` both map to 0, and neighbouring
/// doubles map to neighbouring integers.
fn ordered(x: f64) -> i128 {
    let bits = x.to_bits() as i64;
    i128::from(if bits < 0 { i64::MIN - bits } else { bits })
}

/// The number of doubles between `a` and `b`, plus one when they differ: units in the last place.
fn units_apart(a: f64, b: f64) -> u128 {
    (ordered(a) - ordered(b)).unsigned_abs()
}

/// Bits equal, or both NaN.
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// A table word, `label:hhhhhhhhhhhhhhhh`, as the value it encodes.
fn word_value(word: &str) -> f64 {
    let (_, hex) = word.split_once(':').expect("labelled word");
    f64::from_bits(u64::from_str_radix(hex, 16).expect("16 hex digits"))
}

/// The deterministic xorshift64* generator of the sweeps below.
fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

/// A value spread evenly over the exponents of `[2^lo, 2^hi)`: a random binade, then a random
/// significand, formed from bits alone so the sweep needs no `std` power function.
fn log_uniform(state: &mut u64, lo: i32, hi: i32) -> f64 {
    let span = u64::try_from(hi - lo).expect("hi > lo");
    let exponent = lo + i32::try_from(xorshift(state) % span).expect("small span");
    let significand = xorshift(state) >> 12;
    let biased = u64::try_from(exponent + 1023).expect("a normal exponent");
    f64::from_bits((biased << 52) | significand)
}

/// A function's name, the function, an argument and the result IEEE 754 defines for it.
type SpecialValue = (&'static str, fn(f64) -> f64, f64, f64);

#[test]
fn expm1_and_log1p_give_the_ieee_special_values_bit_for_bit() {
    let max = f64::MAX;
    let above_threshold = f64::from_bits(0x4086_2e42_fefa_39f0);
    let cases: [SpecialValue; 21] = [
        ("expm1", math::expm1, 0.0, 0.0),
        ("expm1", math::expm1, -0.0, -0.0),
        ("expm1", math::expm1, f64::INFINITY, f64::INFINITY),
        ("expm1", math::expm1, f64::NEG_INFINITY, -1.0),
        ("expm1", math::expm1, above_threshold, f64::INFINITY),
        ("expm1", math::expm1, max, f64::INFINITY),
        ("expm1", math::expm1, -max, -1.0),
        ("expm1", math::expm1, -40.0, -1.0),
        ("expm1", math::expm1, f64::NAN, f64::NAN),
        ("expm1", math::expm1, -f64::NAN, f64::NAN),
        ("log1p", math::log1p, 0.0, 0.0),
        ("log1p", math::log1p, -0.0, -0.0),
        ("log1p", math::log1p, -1.0, f64::NEG_INFINITY),
        (
            "log1p",
            math::log1p,
            f64::from_bits(0xbff0_0000_0000_0001),
            f64::NAN,
        ),
        ("log1p", math::log1p, -2.0, f64::NAN),
        ("log1p", math::log1p, -max, f64::NAN),
        ("log1p", math::log1p, f64::NEG_INFINITY, f64::NAN),
        ("log1p", math::log1p, f64::INFINITY, f64::INFINITY),
        ("log1p", math::log1p, f64::NAN, f64::NAN),
        ("log1p", math::log1p, -f64::NAN, f64::NAN),
        ("log1p", math::log1p, f64::from_bits(1), f64::from_bits(1)),
    ];
    for (name, function, x, expected) in cases {
        let got = function(x);
        assert!(
            same(got, expected),
            "{name}({x:e}): {got:e}, expected {expected:e}"
        );
    }
    // At the overflow threshold the result is still finite, and the largest double's logarithm is.
    assert!(math::expm1(f64::from_bits(0x4086_2e42_fefa_39ef)).is_finite());
    assert!(math::log1p(max).is_finite());
    // `expm1` hands a NaN back as it came: the module does not canonicalise, the engine does.
    for payload in [0x7ff8_0000_0000_0123_u64, 0xfff8_0000_0000_0321] {
        assert_eq!(math::expm1(f64::from_bits(payload)).to_bits(), payload);
    }
}

#[test]
fn tiny_arguments_come_back_unchanged_subnormals_included() {
    // Below 2^-54 (expm1) and 2^-53 (log1p) `e^x - 1` and `ln(1 + x)` round to `x` itself, and the
    // pinned sources return `x` without arithmetic: every subnormal, the smallest normal, and the
    // last double below each threshold.
    let mut inputs = vec![
        f64::from_bits(1),
        f64::from_bits(0x0008_0000_0000_0000),
        f64::from_bits(0x000f_ffff_ffff_ffff),
        f64::MIN_POSITIVE,
        1e-300,
        1e-100,
        1e-20,
        f64::from_bits(0x3c8f_ffff_ffff_ffff),
    ];
    for k in 0..52 {
        inputs.push(f64::from_bits(1 << k));
        inputs.push(f64::from_bits((2 << k) - 1));
    }
    let negated: Vec<f64> = inputs.iter().map(|x| -x).collect();
    inputs.extend(negated);
    for x in &inputs {
        assert_eq!(math::expm1(*x).to_bits(), x.to_bits(), "expm1({x:e})");
        assert_eq!(math::log1p(*x).to_bits(), x.to_bits(), "log1p({x:e})");
    }
    for x in [
        f64::from_bits(0x3c9f_ffff_ffff_ffff),
        -f64::from_bits(0x3c9f_ffff_ffff_ffff),
    ] {
        assert_eq!(math::log1p(x).to_bits(), x.to_bits(), "log1p({x:e})");
    }
}

#[test]
fn every_table_input_is_within_one_unit_of_its_decimal_reference() {
    let mut rows = 0;
    for line in FUNCTION_TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, case, input, reference, _observed] = fields[..] else {
            panic!("row {line:?}");
        };
        let function: fn(f64) -> f64 = match name {
            "expm1" => math::expm1,
            "log1p" => math::log1p,
            _ => panic!("unknown function {name}"),
        };
        let (x, reference) = (word_value(input), word_value(reference));
        let got = function(x);
        let within = if reference.is_nan() || reference.is_infinite() || reference == 0.0 {
            same(got, reference)
        } else {
            got.is_sign_negative() == reference.is_sign_negative()
                && units_apart(got, reference) <= 1
        };
        assert!(
            within,
            "{name}({x:e}) [{case}]: {got:e}, reference {reference:e}"
        );
        rows += 1;
    }
    // Pinned with the table: a row lost from it, or a broken include, cannot pass vacuously.
    assert_eq!(rows, 178);
}

#[test]
fn log1p_and_expm1_undo_each_other_to_rounding() {
    // Each side is within one unit. The first error is carried through the second function's
    // condition number: at most `e - 1` for `log1p` at `expm1(x)` with `x >= -1`, and at most
    // `ln(11) * 1.1` for `expm1` at `log1p(x)` with `x <= 10`, so the round trip stays within four
    // units; two were measured. Outside those ranges the conditioning, not the functions, loses
    // the digits (`expm1(-40)` is exactly -1).
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..(1 << 16) {
        let x = log_uniform(&mut state, -1074 + 52, 9);
        for x in [x.min(709.0), -x.min(1.0)] {
            let back = math::log1p(math::expm1(x));
            assert!(units_apart(back, x) <= 4, "log1p(expm1({x:e})) = {back:e}");
        }
        let x = log_uniform(&mut state, -1074 + 52, 4);
        for x in [x.min(10.0), -x.min(f64::from_bits(0x3fef_ffff_ffff_ffff))] {
            let back = math::expm1(math::log1p(x));
            assert!(units_apart(back, x) <= 4, "expm1(log1p({x:e})) = {back:e}");
        }
    }
}

#[test]
fn expm1_matches_exp_minus_one_where_the_subtraction_cannot_cancel() {
    // For `|x| >= 1` the difference `exp(x) - 1` loses nothing to cancellation: `exp`'s error of
    // under one unit is scaled by at most `e / (e - 1)` and the subtraction rounds once, so the two
    // forms agree to within three units (one was measured). Below that the difference form loses
    // digits, which is why `expm1` exists.
    let mut state = 0xd1b5_4a32_d192_ed03_u64;
    for _ in 0..(1 << 16) {
        let x = log_uniform(&mut state, 0, 10);
        for x in [x.min(709.78), -x.min(745.0)] {
            let (got, difference) = (math::expm1(x), math::exp(x) - 1.0);
            assert!(
                units_apart(got, difference) <= 3,
                "expm1({x:e}) = {got:e}, exp(x) - 1 = {difference:e}"
            );
        }
    }
}

#[test]
fn expm1_and_log1p_never_step_down_across_a_branch_threshold() {
    // Both functions increase. Each threshold of the pinned sources is a branch, where two forms of
    // the result meet: 4,097 consecutive doubles centred on each must give results that never
    // decrease, and so must an even spread over each domain.
    let expm1_thresholds = [
        0x3c90_0000_0000_0000_u64,
        0x3fd6_2e43_0000_0000,
        0x3fdc_5c85_fdf4_73de,
        0x3ff0_a2b2_0000_0000,
        0x402b_0861_a6c0_f69b,
        0x4043_687a_0000_0000,
        0x4043_94d7_2518_e725,
        0x4086_2b7d_369a_5aa8,
        0x4086_2e42_fefa_39ef,
    ];
    let log1p_thresholds = [
        0x3ca0_0000_0000_0000_u64,
        0x3fda_827a_0000_0000,
        0xbfd2_bec5_0000_0000,
        0x3ffd_413b_ffff_ffff,
        0x4346_a09d_ffff_ffff,
    ];
    let around = |centre: u64| -> Vec<f64> {
        let x = f64::from_bits(centre);
        let mut values: Vec<f64> = (0..=4096_u64)
            .map(|i| f64::from_bits(centre.wrapping_sub(2048).wrapping_add(i)))
            .collect();
        values.sort_by(f64::total_cmp);
        assert!(
            values
                .iter()
                .all(|v| v.is_sign_negative() == x.is_sign_negative())
        );
        values
    };
    let increasing = |name: &str, function: fn(f64) -> f64, values: &[f64]| {
        for pair in values.windows(2) {
            let (a, b) = (function(pair[0]), function(pair[1]));
            assert!(
                a <= b,
                "{name}({:e}) = {a:e} > {name}({:e}) = {b:e}",
                pair[0],
                pair[1]
            );
        }
    };
    for centre in expm1_thresholds {
        increasing("expm1", math::expm1, &around(centre));
        increasing("expm1", math::expm1, &around(centre ^ (1 << 63)));
    }
    for centre in log1p_thresholds {
        increasing("log1p", math::log1p, &around(centre));
    }
    let spread = |lo: f64, hi: f64| -> Vec<f64> {
        (0..=(1_u32 << 16))
            .map(|i| lo + (hi - lo) * (f64::from(i) / f64::from(1_u32 << 16)))
            .collect()
    };
    increasing("expm1", math::expm1, &spread(-40.0, 709.78));
    increasing("expm1", math::expm1, &spread(-1e-3, 1e-3));
    increasing("log1p", math::log1p, &spread(-1.0, 10.0));
    increasing("log1p", math::log1p, &spread(-1e-3, 1e-3));
}
