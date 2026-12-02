//! State contracts of the sample-clocked blocks: the sampled `Discrete` family (`Sampler`,
//! `ZeroOrderHold`, `FirstOrderHold`, `UnitDelay`) and `Logical.Sources.SampleTrigger`.
//!
//! Each of them stores a sample index, an `i64` that must equal the index of the model time on
//! the block's own grid, so a restored region cannot make a block fire a sample it has already
//! taken or skip one it has not. The same index decides which model times a block can represent
//! at all: a time whose index does not fit an `i64` is refused before the block runs.

use alloc::{format, string::String, string::ToString};

use crate::math;
use crate::state_contract::{exact_word, expect_len, finite};

/// The tolerance every sample index is taken with, relative to the period (see
/// `SAMPLE_INDEX_EPS` in `logical.rs` and `discrete_sampled.rs`).
const INDEX_EPS: f64 = 1e-9;

/// Word 0 of a `SampleTrigger` region: the last reached lattice index `k`, an `i64` in two's
/// complement, of any sign. Meaningful only while [`SAMPLE_TRIGGER_STARTED`] is set.
pub(crate) const SAMPLE_TRIGGER_INDEX_WORD: usize = 0;
/// Word 1 of a `SampleTrigger` region: the flags [`SAMPLE_TRIGGER_STARTED`] and
/// [`SAMPLE_TRIGGER_WARNED`]; every other bit is zero.
pub(crate) const SAMPLE_TRIGGER_FLAGS_WORD: usize = 1;
/// Flag bit 0: the block has run a frame, so the index word holds an index.
pub(crate) const SAMPLE_TRIGGER_STARTED: u64 = 1;
/// Flag bit 1: the span warning was emitted. A diagnostic latch; it changes no output.
pub(crate) const SAMPLE_TRIGGER_WARNED: u64 = 1 << 1;

pub(crate) fn validate_sampled(
    region: &[u64],
    state_t: f64,
    period: f64,
    first_order: bool,
    unit_delay: bool,
) -> Result<(), String> {
    let (initialized, t0, last, sample_time) = if first_order {
        expect_len(region, 7)?;
        (0, 1, 2, Some(3))
    } else if unit_delay {
        expect_len(region, 5)?;
        (4, 2, 3, None)
    } else {
        expect_len(region, 4)?;
        (3, 1, 2, None)
    };
    exact_word(region, initialized, 1, "initialized")?;
    let t0_value = finite(region, t0, "sample origin")?;
    if !rounded_grid_origin(t0_value, period) {
        return Err("sample origin is not on the rounded period grid".into());
    }
    if t0_value > state_t {
        let quotient = math::floor(state_t / period);
        let product = quotient * period;
        if !quotient.is_finite()
            || !product.is_finite()
            || round_six(product).to_bits() != region[t0]
        {
            return Err("sample origin is later than its rounded grid origin".into());
        }
    }
    let expected = sampled_index(state_t, t0_value, period)
        .ok_or_else(|| "sample index is not representable".to_string())?;
    let stored = region[last].cast_signed();
    if stored != expected {
        return Err(format!(
            "sample index {stored} does not match model time ({expected})"
        ));
    }
    if let Some(sample_time) = sample_time {
        let sample = finite(region, sample_time, "sample time")?;
        if region[sample_time] == region[t0] {
        } else if sampled_index(sample, t0_value, period) != Some(stored) {
            return Err("sample time does not belong to the stored sample index".into());
        }
        if sample > state_t && region[sample_time] != region[t0] {
            return Err("sample time is later than model time".into());
        }
    }
    Ok(())
}

/// Validate a `SampleTrigger` region after a completed frame at `state_t`: exactly two words, the
/// flags [`SAMPLE_TRIGGER_STARTED`] alone or with [`SAMPLE_TRIGGER_WARNED`], and the index of
/// `state_t` on the lattice `phase + k·period`, of any sign. A warned region is accepted at any
/// index: the block does not store where its run started, so no index is too early for a span.
pub(crate) fn validate_sample_trigger(
    region: &[u64],
    state_t: f64,
    period: f64,
    shift: f64,
) -> Result<(), String> {
    expect_len(region, 2)?;
    let flags = region[SAMPLE_TRIGGER_FLAGS_WORD];
    if flags & !(SAMPLE_TRIGGER_STARTED | SAMPLE_TRIGGER_WARNED) != 0 {
        return Err(format!(
            "flag word {flags:#x} has a bit outside its two flags"
        ));
    }
    if flags & SAMPLE_TRIGGER_STARTED == 0 {
        return Err("sample index is not started after a completed tick".into());
    }
    let expected = sample_trigger_index(state_t, period, shift)
        .ok_or_else(|| "sample index is not representable".to_string())?;
    let index = region[SAMPLE_TRIGGER_INDEX_WORD].cast_signed();
    if index == expected {
        Ok(())
    } else {
        Err(format!(
            "sample index {index} does not match model time ({expected})"
        ))
    }
}

pub(crate) fn sampled_time_representable(
    t_now: f64,
    region: &[u64],
    period: f64,
    initialized_word: usize,
    t0_word: usize,
) -> bool {
    let Some(&initialized) = region.get(initialized_word) else {
        return false;
    };
    if initialized > 1 || !period.is_finite() || period <= 0.0 {
        return false;
    }
    let t0 = if initialized == 0 {
        let q = math::floor(t_now / period);
        let r = q * period;
        let rounded = round_six(r);
        if !q.is_finite() || !r.is_finite() || !rounded.is_finite() {
            return false;
        }
        rounded
    } else {
        let Some(&bits) = region.get(t0_word) else {
            return false;
        };
        let value = f64::from_bits(bits);
        if !value.is_finite() {
            return false;
        }
        value
    };
    sampled_index(t_now, t0, period).is_some()
}

pub(crate) fn sampled_horizon_representable(first: f64, last: f64, period: f64) -> bool {
    if !period.is_finite() || period <= 0.0 {
        return false;
    }
    let quotient = math::floor(first / period);
    let product = quotient * period;
    let t0 = round_six(product);
    quotient.is_finite()
        && product.is_finite()
        && t0.is_finite()
        && sampled_index(first, t0, period).is_some()
        && sampled_index(last, t0, period).is_some()
}

pub(crate) fn sample_trigger_time_representable(t_now: f64, period: f64, shift: f64) -> bool {
    sample_trigger_index(t_now, period, shift).is_some()
}

pub(crate) fn sample_trigger_horizon_representable(
    first: f64,
    last: f64,
    period: f64,
    shift: f64,
) -> bool {
    sample_trigger_index(first, period, shift).is_some()
        && sample_trigger_index(last, period, shift).is_some()
}

fn sampled_index(t_now: f64, t0: f64, period: f64) -> Option<i64> {
    if !period.is_finite() || period <= 0.0 || !t0.is_finite() {
        return None;
    }
    checked_index(math::floor((t_now - t0) / period + INDEX_EPS))
}

fn rounded_grid_origin(t0: f64, period: f64) -> bool {
    if !period.is_finite() || period <= 0.0 || !t0.is_finite() {
        return false;
    }
    let quotient = math::round(t0 / period);
    let product = quotient * period;
    quotient.is_finite() && product.is_finite() && round_six(product).to_bits() == t0.to_bits()
}

fn sample_trigger_index(t_now: f64, period: f64, shift: f64) -> Option<i64> {
    if !period.is_finite() || period <= 0.0 || !shift.is_finite() {
        return None;
    }
    let quotient = math::floor(shift / period);
    let product = quotient * period;
    let phase = shift - product;
    if !quotient.is_finite() || !product.is_finite() || !phase.is_finite() {
        return None;
    }
    checked_index(math::floor((t_now - phase) / period + INDEX_EPS))
}

fn checked_index(value: f64) -> Option<i64> {
    const I64_MIN_F64: f64 = -9_223_372_036_854_775_808.0;
    const I64_END_F64: f64 = 9_223_372_036_854_775_808.0;
    (value.is_finite() && (I64_MIN_F64..I64_END_F64).contains(&value)).then_some(value as i64)
}

fn round_six(value: f64) -> f64 {
    const FACTOR: f64 = 1_000_000.0;
    if value > 0.0 {
        math::floor(value * FACTOR + 0.5) / FACTOR
    } else {
        math::ceil(value * FACTOR - 0.5) / FACTOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampled_index_bounds_do_not_saturate() {
        assert_eq!(checked_index(-9_223_372_036_854_775_808.0), Some(i64::MIN));
        assert_eq!(
            checked_index(9_223_372_036_854_773_760.0),
            Some(i64::MAX - 2047)
        );
        assert_eq!(checked_index(9_223_372_036_854_775_808.0), None);
        assert_eq!(checked_index(f64::INFINITY), None);
        assert_eq!(checked_index(f64::NAN), None);
    }

    #[test]
    fn a_sample_trigger_index_is_the_floor_of_the_lattice_position_at_any_sign() {
        // period 1, shift 0: the lattice is the integers.
        for (t, k) in [
            (0.0, 0),
            (-0.0, 0),
            (0.5, 0),
            (-0.5, -1),
            (-1.0, -1),
            (-1.5, -2),
            (-660_000.0, -660_000),
            (3.0, 3),
        ] {
            assert_eq!(sample_trigger_index(t, 1.0, 0.0), Some(k), "t {t}");
        }
        // A daily period: -660000 s lies in the day that starts at -8 days.
        assert_eq!(sample_trigger_index(-660_000.0, 86_400.0, 0.0), Some(-8));
        assert_eq!(sample_trigger_index(-604_800.0, 86_400.0, 0.0), Some(-7));
        // A phase of half a period moves every instant by it.
        assert_eq!(sample_trigger_index(-0.5, 1.0, 0.5), Some(-1));
        assert_eq!(sample_trigger_index(-0.6, 1.0, 0.5), Some(-2));
        // Not representable: a period or shift outside the loaded domain, a time past `i64`.
        assert_eq!(sample_trigger_index(0.0, 0.0, 0.0), None);
        assert_eq!(sample_trigger_index(0.0, f64::NAN, 0.0), None);
        assert_eq!(sample_trigger_index(0.0, 1.0, f64::INFINITY), None);
        assert_eq!(sample_trigger_index(-1e30, 1.0, 0.0), None);
        assert_eq!(sample_trigger_index(f64::NAN, 1.0, 0.0), None);
    }
}
