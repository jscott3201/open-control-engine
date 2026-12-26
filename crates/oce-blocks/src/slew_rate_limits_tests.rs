//! The limits that the slew classes share: a value inside its limit reaches the step bit for bit,
//! and only a value outside it is replaced. The registry's rules and the operands use the same
//! constants, and the computed default of `Td` is judged with the value the constructor takes.

use alloc::sync::Arc;
use alloc::vec::Vec;

use oce_model::{ParamTable, Value};

use super::{SMALLEST_SLEW_RATE, SMALLEST_TIME_CONSTANT, SlewLimits};
use crate::tests::clocked_region::Region;
use crate::{NoopDiagnostics, derived_default_fault, lookup};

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

fn given<'a>(values: &'a [(&'a str, f64)]) -> impl Fn(&str) -> Option<f64> + 'a {
    move |name| {
        let row = values.iter().find(|(given, _)| *given == name);
        row.map(|&(_, value)| value)
    }
}

#[test]
fn a_time_constant_left_out_is_judged_by_the_value_it_takes() {
    let fault = |values: &[(&str, f64)]| derived_default_fault(LIMITER, given(values));
    // Ten times 1e-16 is the smallest time constant, and ten times the double below it is not.
    for rate in [1e-16, 1e-15, 1.0, 1e14, f64::MAX / 10.0] {
        assert_eq!(fault(&[("raisingSlewRate", rate)]), None, "{rate:e}");
    }
    for (rate, value) in [
        (below(1e-16), 9.999_999_999_999_999e-16),
        (1e-20, 1e-19),
        (SMALLEST_SLEW_RATE, 1e-37 * 10.0),
        (f64::MAX, f64::INFINITY),
    ] {
        let fault = fault(&[("raisingSlewRate", rate)]).expect("a default outside the limit");
        assert_eq!(fault.name, "Td");
        assert_eq!(fault.formula, "raisingSlewRate * 10.0");
        assert_eq!(fault.value.to_bits(), value.to_bits(), "{rate:e}");
        assert_eq!(fault.min.to_bits(), SMALLEST_TIME_CONSTANT.to_bits());
    }
    // A time constant that the model gives is a class rule's to judge, whatever it is.
    for td in [1e-15, 0.0, -1.0, f64::NAN] {
        assert_eq!(fault(&[("raisingSlewRate", 1e-20), ("Td", td)]), None);
    }
    // So is a rate that is outside its own limit, and one that is left out.
    for rate in [below(SMALLEST_SLEW_RATE), 0.0, -1.0, f64::NAN] {
        assert_eq!(fault(&[("raisingSlewRate", rate)]), None, "{rate:e}");
    }
    assert_eq!(fault(&[]), None);
}

#[test]
fn no_other_class_has_its_computed_defaults_judged() {
    for entry in crate::registry::all_entries() {
        let tiny = derived_default_fault(entry.class_path, given(&[("raisingSlewRate", 1e-20)]));
        assert_eq!(
            tiny.is_some(),
            entry.class_path == LIMITER,
            "{}",
            entry.class_path
        );
    }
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
fn the_judged_defaults_are_the_ones_the_constructor_takes() {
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
