//! Helpers shared by the test files of [`crate::held_input`]: distances in units in the last
//! place, bisection on bit patterns, and the seeded generator of the sweeps. Everything here is
//! formed from bits and the four arithmetic operations, so it needs no `std` float method.

/// `f64` bits in an order that follows the values: `-0` and `+0` both map to 0, and neighbouring
/// doubles map to neighbouring integers.
pub(crate) fn ordered(x: f64) -> i128 {
    let bits = x.to_bits() as i64;
    i128::from(if bits < 0 { i64::MIN - bits } else { bits })
}

/// The number of doubles between `a` and `b`, plus one when they differ: units in the last place
/// of the values themselves.
pub(crate) fn units_apart(a: f64, b: f64) -> u128 {
    (ordered(a) - ordered(b)).unsigned_abs()
}

/// The unit in the last place of a finite magnitude `m`: `2^(e - 52)` for `2^e <= |m| < 2^(e+1)`,
/// and the smallest subnormal for a subnormal or a zero.
pub(crate) fn unit(m: f64) -> f64 {
    assert!(m.is_finite(), "unit of {m:e}");
    let exponent = (m.to_bits() >> 52) & 0x7ff;
    if exponent > 52 {
        f64::from_bits((exponent - 52) << 52)
    } else if exponent > 0 {
        f64::from_bits(1 << (exponent - 1))
    } else {
        f64::from_bits(1)
    }
}

/// How far `got` is from `want`, in units in the last place of `scale` (the larger operand of a
/// step, whose result can be far smaller than either operand). The difference of two finite
/// doubles is exact to within half a unit of the larger, so the measure is good to that.
pub(crate) fn units_of(scale: f64, got: f64, want: f64) -> f64 {
    let unit = unit(scale);
    let difference = got - want;
    if difference.is_finite() {
        difference.abs() / unit
    } else {
        (got * 0.5 - want * 0.5).abs() / (unit * 0.5)
    }
}

/// The larger magnitude of two operands.
pub(crate) fn larger(a: f64, b: f64) -> f64 {
    a.abs().max(b.abs())
}

/// The next double above a positive finite `x`.
pub(crate) fn above(x: f64) -> f64 {
    assert!(x >= 0.0 && x.is_finite());
    f64::from_bits(x.to_bits() + 1)
}

/// The next double below a positive `x`.
pub(crate) fn below(x: f64) -> f64 {
    assert!(x > 0.0);
    f64::from_bits(x.to_bits() - 1)
}

/// The smallest positive double in `(lo, hi]` for which `holds` is true, by bisection on the bit
/// patterns, as the generator of the strict-bit function table finds a branch threshold. `holds`
/// must be false at `lo` and true at `hi`.
pub(crate) fn smallest(holds: impl Fn(f64) -> bool, lo: f64, hi: f64) -> f64 {
    assert!(0.0 <= lo && lo < hi, "bracket {lo:e}..{hi:e}");
    assert!(
        !holds(lo) && holds(hi),
        "bracket {lo:e}..{hi:e} does not straddle"
    );
    let (mut a, mut b) = (lo.to_bits(), hi.to_bits());
    while b - a > 1 {
        let mid = a + (b - a) / 2;
        if holds(f64::from_bits(mid)) {
            b = mid;
        } else {
            a = mid;
        }
    }
    f64::from_bits(b)
}

/// The deterministic xorshift64* generator of the sweeps.
pub(crate) fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

/// A value spread evenly over the binades of `[2^lo, 2^hi)`: a random binade, then a random
/// significand, formed from bits alone.
pub(crate) fn log_uniform(state: &mut u64, lo: i32, hi: i32) -> f64 {
    let span = u64::try_from(hi - lo).expect("hi > lo");
    let exponent = lo + i32::try_from(xorshift(state) % span).expect("small span");
    let significand = xorshift(state) >> 12;
    let biased = u64::try_from(exponent + 1023).expect("a normal exponent");
    f64::from_bits((biased << 52) | significand)
}

/// A value uniform in `[lo, hi)`.
pub(crate) fn uniform(state: &mut u64, lo: f64, hi: f64) -> f64 {
    let fraction = (xorshift(state) >> 11) as f64 / (1u64 << 53) as f64;
    lo + (hi - lo) * fraction
}

/// [`log_uniform`] with a random sign.
pub(crate) fn signed(state: &mut u64, lo: i32, hi: i32) -> f64 {
    let magnitude = log_uniform(state, lo, hi);
    if xorshift(state) & 1 == 0 {
        magnitude
    } else {
        -magnitude
    }
}

/// A table word, `label:hhhhhhhhhhhhhhhh`, as the value it encodes.
pub(crate) fn word_value(word: &str) -> f64 {
    let (_, hex) = word.split_once(':').expect("labelled word");
    f64::from_bits(u64::from_str_radix(hex, 16).expect("16 hex digits"))
}
