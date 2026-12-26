//! Products by definition, in integers: the reference the kernel's `XPROD` and `Q` are held to, and
//! the arithmetic in which the tests form the scale of an error.
//!
//! A magnitude here is `m 2^e` with a 53-bit integer `m` and an exponent of any size. A product or
//! a quotient is formed exactly in 128-bit integers and rounded once to 53 bits, to nearest with
//! ties to even. There is no `frexp`, no `scalbn` and no floating-point operation in it, so it
//! shares nothing with the kernel.

use core::cmp::Ordering;

/// A magnitude `m 2^e`: zero (`m = 0`), or `2^52 <= m < 2^53`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Magnitude {
    m: u64,
    e: i64,
}

impl Magnitude {
    pub(super) const ZERO: Self = Self { m: 0, e: 0 };

    /// The magnitude of a finite double, exactly.
    pub(super) fn of(x: f64) -> Self {
        assert!(x.is_finite(), "the magnitude of {x:e}");
        let bits = x.to_bits();
        let field = (bits >> 52) & 0x7ff;
        let fraction = bits & ((1 << 52) - 1);
        if field == 0 {
            Self::nearest(u128::from(fraction), -1074, false)
        } else {
            Self {
                m: fraction | (1 << 52),
                e: i64::try_from(field).unwrap() - 1075,
            }
        }
    }

    /// `(value + t) 2^e` rounded once to 53 bits, ties to even, where `t` is 0, or an unknown part
    /// of a unit strictly between 0 and 1 when `more` is set (the remainder of a division). A value
    /// with a remainder has at least 55 bits here, so `more` only ever breaks a tie.
    fn nearest(value: u128, e: i64, more: bool) -> Self {
        if value == 0 {
            assert!(!more);
            return Self::ZERO;
        }
        let length = 128 - i64::from(value.leading_zeros());
        if length <= 53 {
            assert!(!more);
            let up = 53 - length;
            return Self {
                m: u64::try_from(value << up).unwrap(),
                e: e - up,
            };
        }
        let down = length - 53;
        assert!(down >= 2 || !more);
        let (kept, dropped) = (value >> down, value & ((1 << down) - 1));
        let half = 1u128 << (down - 1);
        let up = dropped > half || (dropped == half && (more || kept & 1 == 1));
        let m = u64::try_from(kept).unwrap() + u64::from(up);
        if m == 1 << 53 {
            Self {
                m: 1 << 52,
                e: e + down + 1,
            }
        } else {
            Self { m, e: e + down }
        }
    }

    pub(super) fn is_zero(self) -> bool {
        self.m == 0
    }

    /// The product, rounded once.
    pub(super) fn times(self, other: Self) -> Self {
        Self::nearest(
            u128::from(self.m) * u128::from(other.m),
            self.e + other.e,
            false,
        )
    }

    /// The quotient, rounded once.
    pub(super) fn over(self, other: Self) -> Self {
        assert!(!other.is_zero());
        let dividend = u128::from(self.m) << 66;
        let divisor = u128::from(other.m);
        Self::nearest(
            dividend / divisor,
            self.e - other.e - 66,
            !dividend.is_multiple_of(divisor),
        )
    }

    /// The product of `nums` over the product of `dens`, each factor rounded in as it comes.
    pub(super) fn product(nums: &[f64], dens: &[f64]) -> Self {
        let mut product = Self::of(1.0);
        for &x in nums {
            product = product.times(Self::of(x));
        }
        for &y in dens {
            product = product.over(Self::of(y));
        }
        product
    }

    /// `(f, p)` with the magnitude `f 2^p` and `0.5 <= f < 1`. Not for zero.
    pub(super) fn fraction_and_exponent(self) -> (f64, i64) {
        assert!(!self.is_zero());
        // The biased exponent of [0.5, 1) is 1022, and `m` is already a 53-bit significand.
        let f = f64::from_bits((1022 << 52) | (self.m & ((1 << 52) - 1)));
        (f, self.e + 53)
    }

    /// The nearest double: infinite beyond the range, and rounded once more where it is subnormal.
    pub(super) fn to_double(self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let leading = self.e + 52;
        if leading > 1023 {
            return f64::INFINITY;
        }
        if leading >= -1022 {
            let field = u64::try_from(leading + 1023).unwrap();
            return f64::from_bits((field << 52) | (self.m & ((1 << 52) - 1)));
        }
        let down = -1074 - self.e;
        if down > 53 {
            return 0.0;
        }
        let (kept, dropped) = (self.m >> down, self.m & ((1 << down) - 1));
        let half = 1 << (down - 1);
        let up = dropped > half || (dropped == half && kept & 1 == 1);
        f64::from_bits(kept + u64::from(up))
    }
}

impl Ord for Magnitude {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_zero(), other.is_zero()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => (self.e, self.m).cmp(&(other.e, other.m)),
        }
    }
}

impl PartialOrd for Magnitude {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Controls on the reference itself, from hand-worked values.
#[test]
fn the_reference_rounds_once_to_nearest_with_ties_to_even() {
    let one = Magnitude::of(1.0);
    assert_eq!(one.fraction_and_exponent(), (0.5, 1));
    assert_eq!(one.over(Magnitude::of(3.0)).to_double(), 1.0 / 3.0);
    assert_eq!(
        Magnitude::product(&[0.1, 0.1], &[0.3]).to_double(),
        0.1 * 0.1 / 0.3
    );
    // (2^53 - 1) (2^53 + 2) / 2^53 is 2^53 + 1 - 2^-52: just under the tie, so down to 2^53.
    let below_tie = Magnitude::product(&[9_007_199_254_740_991.0, 9_007_199_254_740_994.0], &[]);
    assert_eq!(
        below_tie.to_double(),
        9_007_199_254_740_991.0 * 9_007_199_254_740_994.0
    );
    // 3 (2^52 + 1) / 2 is an exact tie between two 53-bit neighbours.
    let tie = 3.0 * 4_503_599_627_370_497.0;
    assert_eq!(
        Magnitude::product(&[3.0, 4_503_599_627_370_497.0], &[]).to_double(),
        tie
    );
    let smallest = f64::from_bits(1);
    let units = |x: f64| {
        Magnitude::product(&[x, smallest], &[])
            .to_double()
            .to_bits()
    };
    assert_eq!(
        [units(0.5), units(0.75), units(1.5), units(2.5), units(3.5)],
        [0, 1, 2, 2, 4]
    );
    assert_eq!(Magnitude::product(&[f64::MAX], &[]).to_double(), f64::MAX);
    assert_eq!(
        Magnitude::product(&[f64::MAX, 1.5], &[]).to_double(),
        f64::INFINITY
    );
    assert!(Magnitude::of(smallest) > Magnitude::ZERO && Magnitude::of(2.0) > one);
}
