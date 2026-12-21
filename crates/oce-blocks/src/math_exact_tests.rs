//! `frexp` and `scalbn` of [`crate::math`] against an integer definition of their bits.
//!
//! Both are exact operations (issue #1209, for the held-input PID step of issue #1214): `frexp`
//! rounds nothing, and `scalbn` rounds only a subnormal result, once, to nearest with ties to
//! even. The definitions below take the double apart into an integer significand and a power of
//! two, do the arithmetic on integers, and assemble the bits again, sharing no code with `libm`.

use crate::math;

/// A finite non-zero double as `(negative, m, e)` with `|x| = m * 2^e` exactly, `0 < m < 2^53`.
fn integer_parts(x: f64) -> (bool, u64, i64) {
    let bits = x.to_bits();
    let negative = bits >> 63 == 1;
    let field = (bits >> 52) & 0x7ff;
    let fraction = bits & ((1 << 52) - 1);
    if field == 0 {
        (negative, fraction, -1074)
    } else {
        (
            negative,
            fraction | (1 << 52),
            i64::try_from(field).unwrap() - 1075,
        )
    }
}

/// The number of significant bits of `m > 0`.
fn bit_length(m: u64) -> i64 {
    i64::from(64 - m.leading_zeros())
}

/// `frexp` by definition: `(f, p)` with `x = f * 2^p` and `0.5 <= |f| < 1`, built from the bits.
fn frexp_by_definition(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let (negative, m, e) = integer_parts(x);
    let length = bit_length(m);
    // |x| = (m / 2^length) * 2^(e + length); m / 2^length lies in [0.5, 1), so its biased exponent
    // field is 1022 and its 52 fraction bits are m shifted up to a 53-bit significand.
    let significand = m << (53 - length);
    let f = (u64::from(negative) << 63) | (1022 << 52) | (significand & ((1 << 52) - 1));
    (f64::from_bits(f), i32::try_from(e + length).unwrap())
}

/// `scalbn` by definition: `x * 2^n` rounded once to nearest, ties to even, to a double.
fn scalbn_by_definition(x: f64, n: i32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let (negative, m, e) = integer_parts(x);
    let e = e + i64::from(n);
    let sign = u64::from(negative) << 63;
    // The exponent of the leading bit of the exact result, then the exponent of its last unit:
    // 52 places below the leading bit, but never below the subnormal unit 2^-1074.
    let leading = bit_length(m) - 1 + e;
    if leading > 1023 {
        return f64::from_bits(sign | 0x7ff0_0000_0000_0000);
    }
    // A normal result has 53 significant bits and needs no rounding (`shift >= 0`); only a result
    // whose unit is clamped to 2^-1074 drops bits, and it stays at or below 2^52 units.
    let unit = (leading - 52).max(-1074);
    let shift = e - unit;
    let r = if shift >= 0 {
        m << shift
    } else {
        let s = -shift;
        if s > 63 {
            // m < 2^53 <= 2^(s - 11): far below half a unit.
            0
        } else {
            let kept = m >> s;
            let dropped = m & ((1 << s) - 1);
            let half = 1 << (s - 1);
            if dropped > half || (dropped == half && kept & 1 == 1) {
                kept + 1
            } else {
                kept
            }
        }
    };
    if unit == -1074 {
        // A subnormal result, or exactly 2^-1022 after rounding up: the bits are the units.
        return f64::from_bits(sign | r);
    }
    // `leading <= 1023`, so the biased exponent is at most 2046.
    let field = u64::try_from(unit + 1075).unwrap();
    f64::from_bits(sign | (field << 52) | (r & ((1 << 52) - 1)))
}

/// Finite doubles where the definitions branch: both zeros, every subnormal bit length, the normal
/// boundary, values whose low bits decide a subnormal rounding, and the largest double.
fn boundary_values() -> Vec<f64> {
    let mut values = vec![
        0.0,
        1.0,
        1.5,
        0.75,
        3.0,
        f64::from_bits(0x3ff0_0000_0000_0001),
        f64::from_bits(0x3ff8_0000_0000_0001),
        f64::from_bits(0x3fff_ffff_ffff_ffff),
        f64::MIN_POSITIVE,
        f64::from_bits(0x0010_0000_0000_0001),
        f64::MAX,
        f64::EPSILON,
        86_400.0,
        0.1,
    ];
    for k in 0..52 {
        values.push(f64::from_bits(1 << k));
        values.push(f64::from_bits((2 << k) - 1));
        values.push(f64::from_bits((1 << k) | 1));
    }
    let negated: Vec<f64> = values.iter().map(|x| -x).collect();
    values.extend(negated);
    values
}

/// A deterministic xorshift64* sweep of raw bit patterns, every exponent and sign reached.
fn swept_values(count: usize) -> Vec<f64> {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    (0..count)
        .map(|_| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            f64::from_bits(state.wrapping_mul(0x2545_f491_4f6c_dd1d))
        })
        .collect()
}

#[test]
fn frexp_splits_every_finite_value_exactly() {
    let mut values = boundary_values();
    values.extend(swept_values(1 << 16));
    for x in values {
        let (f, p) = math::frexp(x);
        let (want_f, want_p) = frexp_by_definition(x);
        if x.is_nan() {
            assert!(f.is_nan() && p == 0, "frexp(NaN) = ({f:e}, {p})");
            continue;
        }
        assert_eq!(
            (f.to_bits(), p),
            (want_f.to_bits(), want_p),
            "frexp({x:e} = {:#018x})",
            x.to_bits()
        );
        if x != 0.0 && x.is_finite() {
            assert!((0.5..1.0).contains(&f.abs()), "frexp({x:e}) = ({f:e}, {p})");
        }
    }
    for x in [f64::INFINITY, f64::NEG_INFINITY, -0.0] {
        let (f, p) = math::frexp(x);
        assert_eq!((f.to_bits(), p), (x.to_bits(), 0), "frexp({x:e})");
    }
}

#[test]
fn scalbn_scales_by_a_power_of_two_with_at_most_one_rounding() {
    let exponents = [
        i32::MIN,
        -2200,
        -2098,
        -1130,
        -1100,
        -1080,
        -1076,
        -1075,
        -1074,
        -1073,
        -1060,
        -1023,
        -1022,
        -1000,
        -53,
        -52,
        -1,
        0,
        1,
        52,
        1000,
        1023,
        1024,
        2046,
        2100,
        i32::MAX,
    ];
    let mut values = boundary_values();
    values.extend(swept_values(1 << 12));
    for x in values {
        for n in exponents {
            let (got, want) = (math::scalbn(x, n), scalbn_by_definition(x, n));
            assert!(
                got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()),
                "scalbn({x:e} = {:#018x}, {n}): {got:e}, by definition {want:e}",
                x.to_bits()
            );
        }
    }
    for n in exponents {
        for x in [-0.0, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                math::scalbn(x, n).to_bits(),
                x.to_bits(),
                "scalbn({x:e}, {n})"
            );
        }
        assert!(math::scalbn(f64::NAN, n).is_nan());
    }
}

#[test]
fn scalbn_reassembles_what_frexp_splits() {
    let mut values = boundary_values();
    values.extend(swept_values(1 << 16));
    for x in values.into_iter().filter(|x| x.is_finite()) {
        let (f, p) = math::frexp(x);
        assert_eq!(
            math::scalbn(f, p).to_bits(),
            x.to_bits(),
            "scalbn(frexp({x:e}))"
        );
    }
}

#[test]
fn the_definitions_round_subnormal_ties_to_even() {
    // Controls on the reference itself, from hand-worked values: 1.5 and 2.5 units of 2^-1074 are
    // ties that go to 2 and 2 units, 3.5 units to 4; 0.5 of a unit to zero, and a hair above it up.
    let unit = f64::from_bits(1);
    assert_eq!(scalbn_by_definition(1.5, -1074).to_bits(), 2);
    assert_eq!(scalbn_by_definition(2.5, -1074).to_bits(), 2);
    assert_eq!(scalbn_by_definition(3.5, -1074).to_bits(), 4);
    assert_eq!(scalbn_by_definition(0.5, -1074).to_bits(), 0);
    assert_eq!(
        scalbn_by_definition(f64::from_bits(0x3fe0_0000_0000_0001), -1074),
        unit
    );
    assert_eq!(scalbn_by_definition(-1.5, -1074).to_bits(), (1 << 63) | 2);
    // The largest subnormal plus half a unit rounds up to the smallest normal.
    let largest_subnormal = f64::from_bits(0x000f_ffff_ffff_ffff);
    assert_eq!(
        scalbn_by_definition(f64::from_bits(0x432f_ffff_ffff_ffff), -1074).to_bits(),
        f64::MIN_POSITIVE.to_bits(),
        "(2^53 - 1) * 2^-1075 is the largest subnormal {largest_subnormal:e} plus half a unit"
    );
    assert_eq!(scalbn_by_definition(1.0, 1024), f64::INFINITY);
    assert_eq!(
        scalbn_by_definition(1.0, 1023),
        f64::from_bits(0x7fe0_0000_0000_0000)
    );
    assert_eq!(frexp_by_definition(unit), (0.5, -1073));
    assert_eq!(frexp_by_definition(-8.0), (-0.5, 4));
}
