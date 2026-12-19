//! The instants against exact integer arithmetic: the two roundings the note defines, to the bit,
//! and how far they can lie from the instant with nothing rounded.

#[path = "support/exact.rs"]
mod exact;

use exact::{Exact, exact_instant, exact_product};
use oce_cadence::{Cadence, seconds_from_nanos};

/// Frame counts from the first frame to 2^40, 2,000 years of minutes.
fn counts() -> impl Iterator<Item = u64> {
    let first = 0..1_000;
    let powers = (10..=40).flat_map(|power| {
        let k = 1_u64 << power;
        [k - 1, k, k + 1, k + k / 3]
    });
    // A step that shares no factor with a power of two or ten.
    let spread = (1..20_000).map(|step| (step * 5_497_558_139) % (1 << 40));
    first.chain(powers).chain(spread)
}

const PERIODS: [f64; 12] = [
    0.001,
    0.01,
    0.1,
    0.25,
    1.0 / 3.0,
    1.0,
    1.1,
    10.0,
    59.94,
    60.0,
    299.999,
    900.0,
];

fn far_horizon(t0: f64, period: f64) -> f64 {
    t0.abs() + period * 2.0_f64.powi(41)
}

/// Every instant the crate gives, with the exact one and the number of units between them.
fn worst_error(t0: f64, unit: impl Fn(Exact, f64) -> Exact) -> f64 {
    let mut worst = 0.0_f64;
    for period in PERIODS {
        let cadence = Cadence::new(t0, period, far_horizon(t0, period)).unwrap();
        for k in counts() {
            let found = cadence.instant(k).unwrap();
            let expected = exact::instant(t0, period, k);
            assert_eq!(
                found.to_bits(),
                expected.to_bits(),
                "{t0} + {k} * {period}: {found:e}, not {expected:e}"
            );
            let error = Exact::of(found)
                .minus(exact_instant(t0, period, k))
                .magnitude();
            let unit = unit(exact_product(period, k), found);
            assert!(error.at_most(unit), "{t0} + {k} * {period}");
            worst = worst.max(error.nearest() / unit.nearest());
        }
    }
    worst
}

#[test]
fn an_instant_is_within_one_unit_of_the_exact_one() {
    let mut worst = 0.0_f64;
    for t0 in [0.0, 0.1, 30.0, 86_399.7, 3.2e7, 1.7e9, 1.7e9 + 1.0 / 3.0] {
        let unit = |_, found: f64| Exact::of(if found == 0.0 { 1.0 } else { found }).unit();
        worst = worst.max(worst_error(t0, unit));
    }
    // The bound is one unit; the worst case comes close, so it is not a loose one.
    assert!(worst > 0.9, "{worst}");
}

#[test]
fn from_a_negative_start_the_unit_is_the_larger_of_the_product_and_the_result() {
    for t0 in [-0.1, -30.0, -86_399.7, -1.7e9] {
        worst_error(t0, |product, found| {
            let found = Exact::of(found).magnitude();
            let larger = if found.at_most(product) {
                product
            } else {
                found
            };
            larger.unit()
        });
    }
}

#[test]
fn a_clock_that_adds_the_period_drifts_and_the_instants_do_not() {
    let t0 = 1.7e9;
    let cadence = Cadence::new(t0, 0.1, t0 + 1e3).unwrap();
    let added = (0..600).fold(t0, |time, _| time + 0.1);
    let exact = exact_instant(t0, 0.1, 600).nearest();
    let drift = (added - exact).abs();
    assert!((5.6e-5..5.8e-5).contains(&drift), "{drift:e}");
    let unit = Exact::of(exact).unit().nearest();
    assert!((cadence.instant(600).unwrap() - exact).abs() <= unit);
}

/// The nearest `f64` to `numerator / 10^9`, by long division in integers.
fn nearest_billionth(numerator: i128) -> f64 {
    // 110 more bits than the quotient needs leave a remainder only in the last one, so setting that
    // bit when the division is not exact keeps the rounding right.
    let scaled = numerator << 90;
    let quotient = scaled / 1_000_000_000;
    let inexact = i128::from(scaled % 1_000_000_000 != 0);
    let power = Exact::of(2.0_f64.powi(-90));
    Exact::whole(quotient | inexact).times(power).nearest()
}

#[test]
fn nanoseconds_become_whole_seconds_plus_a_fraction_each_rounded_once() {
    const SECOND: i128 = 1_000_000_000;
    let offsets = [
        0,
        1,
        999_999_999,
        SECOND,
        SECOND + 1,
        121_250_000_000,
        100_000_000,
        1_700_000_000 * SECOND + 333_333_333,
        (1 << 53) * SECOND + 500_000_001,
        ((1 << 53) + 1) * SECOND + 999_999_999,
        i128::from(i64::MAX),
        i128::MAX,
    ];
    for offset in offsets.into_iter().flat_map(|offset| [offset, -offset - 1]) {
        let (mut whole, mut rest) = (offset / SECOND, offset % SECOND);
        if rest < 0 {
            (whole, rest) = (whole - 1, rest + SECOND);
        }
        let whole = Exact::of(Exact::whole(whole).nearest());
        let rest = Exact::of(nearest_billionth(rest));
        // Above 2^100 ns the fraction is far below half a unit, and the exact sum would not fit.
        let expected = if offset.unsigned_abs() > 1 << 100 {
            whole.nearest()
        } else {
            whole.plus(rest).nearest()
        };
        let found = seconds_from_nanos(offset);
        assert_eq!(
            found.to_bits(),
            expected.to_bits(),
            "{offset}: {found:e}, not {expected:e}"
        );
    }
}

#[test]
fn a_time_before_the_origin_has_negative_whole_seconds_and_a_positive_fraction() {
    assert_eq!(seconds_from_nanos(-1_500_000_000), -1.5);
    // -1 + 0.999999999: not the nearest number to -1e-9, but the one `oce-replay` writes.
    assert_eq!(seconds_from_nanos(-1), -1.0 + 0.999_999_999);
    assert_ne!(seconds_from_nanos(-1), -1e-9);
}

/// Controls of the exact arithmetic itself, against values known by hand.
#[test]
fn the_exact_arithmetic_rounds_to_nearest_with_ties_to_even() {
    let top = 1_i128 << 53;
    for (integer, nearest) in [
        (top - 1, 9_007_199_254_740_991.0),
        (top, 9_007_199_254_740_992.0),
        (top + 1, 9_007_199_254_740_992.0), // a tie, down to even
        (top + 2, 9_007_199_254_740_994.0),
        (top + 3, 9_007_199_254_740_996.0), // a tie, up to even
        (2 * top - 1, 18_014_398_509_481_984.0), // carries into the next exponent
        (-top - 3, -9_007_199_254_740_996.0),
        (0, 0.0),
    ] {
        assert_eq!(Exact::whole(integer).nearest(), nearest, "{integer}");
    }
    let sum = Exact::of(0.1).plus(Exact::of(0.2)).nearest();
    assert_eq!(sum.to_bits(), 0x3fd3_3333_3333_3334);
    let product = Exact::of(0.1).times(Exact::of(3.0)).nearest();
    assert_eq!(product.to_bits(), 0x3fd3_3333_3333_3334);
    for value in [
        1.0,
        -0.1,
        f64::MAX,
        f64::MIN_POSITIVE,
        f64::MIN_POSITIVE.next_down(),
        f64::from_bits(1),
    ] {
        assert_eq!(Exact::of(value).nearest().to_bits(), value.to_bits());
    }
    // Half of the smallest number is a tie with zero, which is even; three halves go up to two.
    let half = Exact::of(0.5);
    assert_eq!(Exact::of(f64::from_bits(1)).times(half).nearest(), 0.0);
    let three = Exact::of(f64::from_bits(3)).times(half).nearest();
    assert_eq!(three.to_bits(), 2);
}
