//! The limits that the slew classes share: a value inside its limit reaches the step bit for bit,
//! and only a value outside it is replaced. Both classes are judged by the limits the operands use.

use alloc::sync::Arc;
use alloc::vec::Vec;

use oce_model::{ParamTable, Value};

use super::{SMALLEST_SLEW_RATE, SMALLEST_TIME_CONSTANT, SlewLimits};
use crate::tests::clocked_region::Region;
use crate::{NoopDiagnostics, PARAM_LIMITS, ParamRule, lookup};

const LIMITER: &str = "CDL.Reals.LimitSlewRate";

/// The largest double below the positive `x`.
fn below(x: f64) -> f64 {
    f64::from_bits(x.to_bits() - 1)
}

fn bits(limits: SlewLimits) -> [u64; 3] {
    [limits.falling, limits.rising, limits.td].map(f64::to_bits)
}

/// One step of splitmix64.
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A double from `least` up to the largest, uniform over the bit patterns: every exponent as often
/// as every other.
fn at_least(seed: &mut u64, least: f64) -> f64 {
    let first = least.to_bits();
    f64::from_bits(first + next(seed) % (f64::MAX.to_bits() - first + 1))
}

#[test]
fn a_value_inside_its_limit_reaches_the_step_bit_for_bit() {
    let mut seed = 0x1338;
    let mut tiny = 0;
    for _ in 0..200_000 {
        let rising = at_least(&mut seed, SMALLEST_SLEW_RATE);
        let falling = -at_least(&mut seed, SMALLEST_SLEW_RATE);
        let td = at_least(&mut seed, SMALLEST_TIME_CONSTANT);
        assert_eq!(
            bits(SlewLimits::of(rising, falling, td)),
            [falling, rising, td].map(f64::to_bits),
            "{rising:e} {falling:e} {td:e}"
        );
        tiny += u32::from(rising < 1e-13) + u32::from(td < 1e-13);
    }
    // `LimitSlewRate` ran both of these at 1e-13 before it took the source's limits.
    assert!(tiny > 10_000, "the draw reaches the small values: {tiny}");
    // The limits themselves are inside.
    assert_eq!(
        bits(SlewLimits::of(1e-37, -1e-37, 1e-15)),
        [-1e-37, 1e-37, 1e-15].map(f64::to_bits)
    );
}

#[test]
fn a_value_outside_its_limit_becomes_the_limit_or_the_mirrored_rate() {
    // What only a compiled program or a block built directly can bring here.
    for rate in [
        below(SMALLEST_SLEW_RATE),
        f64::from_bits(1),
        0.0,
        -0.0,
        -1.0,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
    ] {
        let limits = SlewLimits::of(rate, -2.0, 3.0);
        assert_eq!(
            bits(limits),
            [-2.0, 1e-37, 3.0].map(f64::to_bits),
            "{rate:e}"
        );
        // A falling rate that is outside too takes the replacement with its sign changed.
        let both = SlewLimits::of(rate, 0.0, 3.0);
        assert_eq!(
            bits(both),
            [-1e-37, 1e-37, 3.0].map(f64::to_bits),
            "{rate:e}"
        );
    }
    for rate in [
        -below(SMALLEST_SLEW_RATE),
        -f64::from_bits(1),
        -0.0,
        0.0,
        1.0,
        f64::INFINITY,
        f64::NAN,
        -f64::NAN,
    ] {
        let limits = SlewLimits::of(2.0, rate, 3.0);
        assert_eq!(bits(limits), [-2.0, 2.0, 3.0].map(f64::to_bits), "{rate:e}");
    }
    for td in [
        below(SMALLEST_TIME_CONSTANT),
        f64::from_bits(1),
        0.0,
        -0.0,
        -1.0,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
    ] {
        let limits = SlewLimits::of(2.0, -1.0, td);
        assert_eq!(bits(limits), [-1.0, 2.0, 1e-15].map(f64::to_bits), "{td:e}");
    }
}

/// The rules that the two classes are judged by, wherever each keeps them: the same three limits.
#[test]
fn both_classes_are_held_to_the_same_three_limits() {
    let limits = [
        ParamRule::RealGreaterOrEqual {
            name: "raisingSlewRate",
            min: 1e-37,
        },
        ParamRule::RealLessOrEqualConstant {
            name: "fallingSlewRate",
            max: -1e-37,
        },
        ParamRule::RealGreaterOrEqual {
            name: "Td",
            min: 1e-15,
        },
    ];
    let ramp = lookup("CDL.Reals.Ramp").expect("registered").param_rules();
    let beside = PARAM_LIMITS.iter().find(|row| row.class_path == LIMITER);
    let beside = beside.expect("a row").rules;
    assert_eq!(ramp[1..], limits);
    assert_eq!(beside, limits);
}

/// The state words of the registry's block for `values` after each of a few frames.
fn trace(values: &[(&str, f64)]) -> Vec<Vec<u64>> {
    let table = ParamTable {
        values: values
            .iter()
            .map(|&(name, value)| (Arc::from(name), Value::Real(value)))
            .collect(),
    };
    let block = (lookup(LIMITER).expect("registered").make)(&table);
    let mut region = Region::seeded(block.as_ref(), &table);
    [
        (0.0, 0.0),
        (1.0, 10.0),
        (3.0, 10.0),
        (40.0, -7.0),
        (90.0, 1.0),
    ]
    .into_iter()
    .map(|(t, u)| {
        region.frame(block.as_ref(), t, &[Value::Real(u)], &NoopDiagnostics);
        region.to_vec()
    })
    .collect()
}

#[test]
fn a_block_built_directly_with_a_falling_rate_outside_its_limit_falls_at_the_raising_rate() {
    let with = |falling: f64| {
        trace(&[
            ("raisingSlewRate", 0.3),
            ("fallingSlewRate", falling),
            ("Td", 3.0),
        ])
    };
    let mirrored = with(-0.3);
    for falling in [-1e-38, -f64::from_bits(1), -0.0, 0.0, 2.0] {
        assert_eq!(with(falling), mirrored, "{falling:e}");
    }
    // The limit itself is inside: the block falls at that rate, so its trace is another one.
    assert_ne!(with(-1e-37), mirrored);
}

#[test]
fn a_value_left_out_runs_as_the_worked_out_value_given() {
    for rate in [1e-16, 0.3, 7.0] {
        let left_out = trace(&[("raisingSlewRate", rate)]);
        let written = trace(&[
            ("raisingSlewRate", rate),
            ("fallingSlewRate", -rate),
            ("Td", rate * 10.0),
        ]);
        assert_eq!(left_out, written, "{rate:e}");
        let other = trace(&[("raisingSlewRate", rate), ("Td", rate * 11.0)]);
        assert!(rate < 0.1 || left_out != other, "Td shows in the trace");
    }
}
