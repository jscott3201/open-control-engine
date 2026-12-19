//! Exact dyadic arithmetic in integers: what the instants and window ends must be, worked out
//! without one floating-point operation.
//!
//! An `f64` is an integer times a power of two, and so is every sum and product of two of them. An
//! [`Exact`] is that integer and that power, so nothing rounds until [`Exact::nearest`] rounds
//! once, to nearest with ties to even, by looking at the bits it drops. A case whose integer does
//! not fit in 128 bits panics: a test cannot skip it by accident.

// Each test binary that includes this file uses a part of it.
#![allow(dead_code)]

/// `integer * 2^exponent`, exactly.
#[derive(Clone, Copy, Debug)]
pub struct Exact {
    integer: i128,
    exponent: i32,
}

/// The number of bits in an `f64`'s significand, and the exponent of its smallest unit.
const SIGNIFICAND_BITS: i32 = 53;
const LEAST_EXPONENT: i32 = -1074;

impl Exact {
    /// The value of a finite `f64`, read from its bits.
    pub fn of(value: f64) -> Self {
        let bits = value.to_bits();
        let field = i32::try_from((bits >> 52) & 0x7ff).unwrap();
        assert!(field != 0x7ff, "{value} is not finite");
        let fraction = i128::from(bits & ((1 << 52) - 1));
        // A subnormal has no hidden bit and the same exponent as the smallest normal.
        let (magnitude, exponent) = if field == 0 {
            (fraction, LEAST_EXPONENT)
        } else {
            (fraction | 1 << 52, field - 1075)
        };
        if magnitude == 0 {
            return Self::whole(0);
        }
        // The smallest integer that will do leaves the most room for sums and products.
        let zeros = magnitude.trailing_zeros();
        let integer = magnitude >> zeros;
        Self {
            integer: if bits >> 63 == 1 { -integer } else { integer },
            exponent: exponent + i32::try_from(zeros).unwrap(),
        }
    }

    pub fn whole(integer: i128) -> Self {
        Self {
            integer,
            exponent: 0,
        }
    }

    pub fn times(self, other: Self) -> Self {
        Self {
            integer: self.integer.checked_mul(other.integer).expect("fits"),
            exponent: self.exponent + other.exponent,
        }
    }

    pub fn plus(self, other: Self) -> Self {
        if self.integer == 0 {
            return other;
        }
        if other.integer == 0 {
            return self;
        }
        let exponent = self.exponent.min(other.exponent);
        Self {
            integer: self
                .integer_at(exponent)
                .checked_add(other.integer_at(exponent))
                .expect("fits"),
            exponent,
        }
    }

    pub fn minus(self, other: Self) -> Self {
        self.plus(Self {
            integer: -other.integer,
            ..other
        })
    }

    pub fn magnitude(self) -> Self {
        Self {
            integer: self.integer.abs(),
            ..self
        }
    }

    pub fn at_most(self, other: Self) -> bool {
        self.minus(other).integer <= 0
    }

    /// The integer that goes with a smaller or equal exponent.
    fn integer_at(self, exponent: i32) -> i128 {
        let shift = u32::try_from(self.exponent - exponent).unwrap();
        let shifted = self.integer.checked_shl(shift).expect("fits");
        assert_eq!(shifted >> shift, self.integer, "fits");
        shifted
    }

    /// The exponent of the last place of an `f64` of this size, for a value that is not zero.
    fn last_place(self) -> i32 {
        let bits = i32::try_from(128 - self.integer.unsigned_abs().leading_zeros()).unwrap();
        (self.exponent + bits - SIGNIFICAND_BITS).max(LEAST_EXPONENT)
    }

    /// One unit in the last place of an `f64` of this size.
    pub fn unit(self) -> Self {
        Self {
            integer: 1,
            exponent: self.last_place(),
        }
    }

    /// The nearest `f64`, with ties to the one whose last bit is zero.
    pub fn nearest(self) -> f64 {
        if self.integer == 0 {
            return 0.0;
        }
        let place = self.last_place();
        let dropped = u32::try_from((place - self.exponent).max(0)).unwrap();
        let magnitude = self.integer.unsigned_abs();
        let (mut kept, rest) = match dropped {
            0 => (
                magnitude << u32::try_from(self.exponent - place).unwrap(),
                0,
            ),
            _ => (magnitude >> dropped, magnitude & ((1 << dropped) - 1)),
        };
        let half = if dropped == 0 { 1 } else { 1 << (dropped - 1) };
        if rest > half || (rest == half && kept & 1 == 1) {
            kept += 1;
        }
        // `kept` may have become 2^53, whose bits carry into the next exponent by themselves.
        let field = u64::try_from(place - LEAST_EXPONENT).unwrap();
        let kept = u64::try_from(kept).unwrap();
        let bits = if kept < 1 << 52 {
            kept // Subnormal: the exponent field is zero.
        } else {
            (field << 52) + kept
        };
        assert!(bits < 0x7ff0 << 48, "overflow");
        f64::from_bits(bits | u64::from(self.integer < 0) << 63)
    }
}

/// `t0 + k * period` with nothing rounded.
pub fn exact_instant(t0: f64, period: f64, k: u64) -> Exact {
    Exact::of(t0).plus(exact_product(period, k))
}

/// `k * period` with nothing rounded.
pub fn exact_product(period: f64, k: u64) -> Exact {
    Exact::whole(i128::from(k)).times(Exact::of(period))
}

/// The instant the note defines: the product rounded once, then the sum rounded once.
pub fn instant(t0: f64, period: f64, k: u64) -> f64 {
    let product = exact_product(period, k).nearest();
    Exact::of(t0).plus(Exact::of(product)).nearest()
}

/// The index of the last instant at or before the horizon, by doubling and then halving.
pub fn last_index(t0: f64, period: f64, horizon: f64) -> u64 {
    let reached = |k| instant(t0, period, k) <= horizon;
    assert!(reached(0));
    let mut past = 1;
    while reached(past) {
        past *= 2;
    }
    let mut last = past / 2;
    while past - last > 1 {
        let middle = last + (past - last) / 2;
        if reached(middle) {
            last = middle;
        } else {
            past = middle;
        }
    }
    last
}

/// The lower end of a window: the rounded instant less the tolerance, rounded once.
pub fn lower(t0: f64, period: f64, tolerance: f64, k: u64) -> f64 {
    let centre = Exact::of(instant(t0, period, k));
    centre.minus(Exact::of(tolerance)).nearest()
}

/// The upper end of a closed window.
pub fn upper(t0: f64, period: f64, tolerance: f64, k: u64) -> f64 {
    let centre = Exact::of(instant(t0, period, k));
    centre.plus(Exact::of(tolerance)).nearest()
}
