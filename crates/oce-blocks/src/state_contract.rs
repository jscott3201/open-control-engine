//! Runtime-state revisions and structural validation owned by the block library.
//! The sample-clocked blocks' contracts are in `state_contract_sample_clock.rs`, and
//! `CDL.Integers.Stage`'s in `state_contract_stage.rs`.

use alloc::{format, string::String, string::ToString};
use oce_model::determinism::CANONICAL_NAN_BITS;

use crate::BlockKind;
use crate::reals_moving_average::META_WORDS as RING;
use crate::state_contract_registry::{self, Validator};

pub(crate) fn revision(class_path: &str, kind: BlockKind) -> u32 {
    if kind == BlockKind::Stateful && state_contract_registry::validator(class_path).is_some() {
        1
    } else {
        0
    }
}

pub(crate) fn validate(class_path: &str, region: &[u64], state_t: f64) -> Result<(), String> {
    let validator = state_contract_registry::validator(class_path)
        .ok_or_else(|| "stateful class has no registered state contract".to_string())?;
    match validator {
        Validator::TriggeredSampler => {
            expect_len(region, 2)?;
            bool_word(region, 1)
        }
        Validator::TriggeredMax => {
            expect_len(region, 3)?;
            bool_word(region, 1)?;
            exact_word(region, 2, 1, "has_history")
        }
        Validator::TriggeredMovingMean => validate_triggered_moving_mean(region),
        Validator::IntegerChange => expect_len(region, 1),
        Validator::OnCounter => {
            expect_len(region, 4)?;
            bool_word(region, 1)?;
            bool_word(region, 2)?;
            exact_word(region, 3, 1, "has_history")
        }
        Validator::LogicalEdge => {
            expect_len(region, 1)?;
            bool_word(region, 0)
        }
        Validator::LogicalLatch => {
            expect_len(region, 2)?;
            bool_word(region, 0)?;
            crate::logical_latch::validate_event_word(region, 1)
        }
        // No class stores a previous time (issue #1164): the contract of a timing class is the
        // region's length and the domain of its Boolean words, with the time checks noted. A
        // region of the length a class had with a previous-time word is refused by `expect_len`.
        Validator::Proof => validate_proof(region, state_t),
        Validator::Timer => validate_timer(region, state_t),
        Validator::TimerAccumulating => {
            expect_len(region, 4)?;
            bool_word(region, 1)?;
            bool_word(region, 2)?;
            bool_word(region, 3)
        }
        Validator::TrueDelay => {
            expect_len(region, 3)?;
            bool_word(region, 1)?;
            bool_word(region, 2)
        }
        Validator::TrueHold => {
            expect_len(region, 2)?;
            bool_word(region, 0)
        }
        Validator::VariablePulse => {
            expect_len(region, 4)?;
            finite_not_after(region, 1, state_t, "cycle_t0")?;
            bool_word(region, 2)
        }
        Validator::Comparator => {
            expect_len(region, 1)?;
            bool_word(region, 0)
        }
        // Each has a Real word first (the integral, the filter state, the limited value), then
        // a Boolean one: the previous trigger, the warning latch, the previous `active`. Their
        // third word is the held `u`, which may be any Real, as both words of `LimitSlewRate` may.
        Validator::Integrator | Validator::Ramp => {
            expect_len(region, 3)?;
            bool_word(region, 1)
        }
        Validator::Derivative => {
            expect_len(region, 4)?;
            bool_word(region, 1)?;
            held_time_constant(region, 3)
        }
        Validator::LimitSlewRate => expect_len(region, 2),
        Validator::SunRiseSet => validate_sun_rise_set(region),
        Validator::Sampled
        | Validator::SampleTrigger
        | Validator::IntegerStage
        | Validator::Pid
        | Validator::MovingAverage => Err("state validator requires resolved block data".into()),
    }
}

/// A held time constant: what every frame stores is floored, so a word that is NaN or below the
/// floor was not written by the block. A step divided by it would leave the domain of the decay.
fn held_time_constant(region: &[u64], index: usize) -> Result<(), String> {
    let held = f64::from_bits(region[index]);
    if held >= crate::reals_filters::MIN_PARAM {
        Ok(())
    } else {
        Err("held time constant is not at or above its floor".into())
    }
}

/// Validate a `CDL.Reals.PID` or `CDL.Reals.PIDWithReset` region against the resolved layout of
/// its `controllerType`: `words` state words (none in P mode), and a Boolean previous-trigger word
/// where the layout has one.
pub(crate) fn validate_pid(
    region: &[u64],
    words: usize,
    trigger_index: Option<usize>,
) -> Result<(), String> {
    expect_len(region, words)?;
    if let Some(trigger_index) = trigger_index {
        bool_word(region, trigger_index)?;
    }
    Ok(())
}

fn validate_triggered_moving_mean(region: &[u64]) -> Result<(), String> {
    if region.len() < 5 {
        return Err("state length is smaller than 4+n with n >= 1".into());
    }
    bool_word(region, 1)?;
    let n = region.len() - 4;
    let count = usize::try_from(region[2]).map_err(|_| "sample count exceeds usize".to_string())?;
    let next = usize::try_from(region[3]).map_err(|_| "next index exceeds usize".to_string())?;
    if !(1..=n).contains(&count) || next >= n {
        return Err(format!(
            "ring count/index out of range: count={count}, next={next}, n={n}"
        ));
    }
    if count < n {
        if next != count {
            return Err("partially filled ring must append at count".into());
        }
        if region[4 + count..]
            .iter()
            .any(|word| *word != 0.0f64.to_bits())
        {
            return Err("unoccupied sample word is not positive zero".into());
        }
    }
    Ok(())
}

/// `CDL.Logical.Timer`: three words, a finite entry time, Boolean previous-input and `passed`
/// words, and an active timer's entry time not after model time.
fn validate_timer(region: &[u64], state_t: f64) -> Result<(), String> {
    expect_len(region, 3)?;
    let entry = finite(region, 0, "entry time")?;
    bool_word(region, 1)?;
    bool_word(region, 2)?;
    if region[1] == 1 && entry > state_t {
        return Err("active timer entry time is later than model time".into());
    }
    Ok(())
}

/// `CDL.Logical.Proof`: 19 words; each delay's previous-input and held words Boolean; a finite
/// timer entry, not after model time while the timer is active; and the timer's previous
/// input, the edge word and the four latch words Boolean.
fn validate_proof(region: &[u64], state_t: f64) -> Result<(), String> {
    expect_len(region, 19)?;
    for base in [0, 3, 6, 9] {
        bool_word(region, base + 1)?;
        bool_word(region, base + 2)?;
    }
    let entry = finite(region, 12, "proof timer entry")?;
    bool_word(region, 13)?;
    if region[13] == 1 && entry > state_t {
        return Err("active proof timer entry is later than model time".into());
    }
    for index in 14..19 {
        bool_word(region, index)?;
    }
    Ok(())
}

/// Validate a `CDL.Reals.MovingAverage` region against its resolved ring `capacity` and
/// effective window `delta` (both derived from the block's `delta` parameter).
///
/// The block stores a checkpoint at every accepted frame that ends an interval, so the newest
/// checkpoint's time equals the engine's previous accepted time `prev_t`. It equals it by value: a
/// frame at `-0.0` after one at `+0.0` ends no interval, and the checkpoint keeps the first.
pub(crate) fn validate_moving_average(
    region: &[u64],
    state_t: f64,
    prev_t: f64,
    capacity: usize,
    delta: f64,
) -> Result<(), String> {
    expect_len(region, RING + 2 * capacity)?;
    finite_not_after(region, 1, state_t, "start time")?;
    let start = f64::from_bits(region[1]);
    let head = usize::try_from(region[2]).map_err(|_| "ring head exceeds usize".to_string())?;
    let len = usize::try_from(region[3]).map_err(|_| "ring length exceeds usize".to_string())?;
    bool_word(region, 4)?;
    if head >= capacity || !(1..=capacity).contains(&len) {
        return Err(format!(
            "ring head/length out of range: head={head}, len={len}, capacity={capacity}"
        ));
    }
    let mut prior = None;
    for logical in 0..len {
        let physical = (head + logical) % capacity;
        let time = finite(region, RING + physical, "history time")?;
        if time > state_t || prior.is_some_and(|prior| time < prior) {
            return Err("history times must be ordered and not later than model time".into());
        }
        prior = Some(time);
    }
    let oldest = f64::from_bits(region[RING + head]);
    if oldest < start {
        return Err("oldest history time precedes the start time".into());
    }
    if oldest.to_bits() != start.to_bits() && oldest > prev_t - delta {
        return Err("history no longer covers the window start".into());
    }
    let last = (head + len - 1) % capacity;
    if f64::from_bits(region[RING + last]) != prev_t {
        return Err("last history time differs from previous tick time".into());
    }
    Ok(())
}

fn validate_sun_rise_set(region: &[u64]) -> Result<(), String> {
    expect_len(region, 5)?;
    exact_word(region, 3, 1, "initialized")?;
    bool_word(region, 4)?;
    let rise = f64::from_bits(region[0]);
    let set = f64::from_bits(region[1]);
    let start = f64::from_bits(region[2]);
    if rise.is_finite() && set.is_finite() && start.is_finite() {
        return Ok(());
    }
    if region[0] == CANONICAL_NAN_BITS
        && region[1] == CANONICAL_NAN_BITS
        && region[2] == 0.0f64.to_bits()
        && region[4] == 1
    {
        return Ok(());
    }
    Err("solar event state is neither finite nor the canonical invalid-state tuple".into())
}

pub(crate) fn expect_len(region: &[u64], expected: usize) -> Result<(), String> {
    if region.len() == expected {
        Ok(())
    } else {
        Err(format!(
            "state length is {}, expected {expected}",
            region.len()
        ))
    }
}

pub(crate) fn exact_word(
    region: &[u64],
    index: usize,
    expected: u64,
    name: &str,
) -> Result<(), String> {
    match region.get(index) {
        Some(actual) if *actual == expected => Ok(()),
        Some(actual) => Err(format!("{name} word is {actual}, expected {expected}")),
        None => Err(format!("{name} word is missing")),
    }
}

pub(crate) fn bool_word(region: &[u64], index: usize) -> Result<(), String> {
    match region.get(index) {
        Some(0 | 1) => Ok(()),
        Some(value) => Err(format!("word {index} is not a canonical Boolean: {value}")),
        None => Err(format!("Boolean word {index} is missing")),
    }
}

pub(crate) fn finite(region: &[u64], index: usize, name: &str) -> Result<f64, String> {
    let bits = *region
        .get(index)
        .ok_or_else(|| format!("{name} word is missing"))?;
    let value = f64::from_bits(bits);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{name} is not finite"))
    }
}

fn finite_not_after(region: &[u64], index: usize, state_t: f64, name: &str) -> Result<(), String> {
    let value = finite(region, index, name)?;
    if value <= state_t {
        Ok(())
    } else {
        Err(format!("{name} is later than model time"))
    }
}

#[cfg(test)]
mod tests {
    use alloc::sync::Arc;

    use oce_model::{ParamTable, Value};

    use super::*;
    use crate::{Ctx, NoopDiagnostics, PortKind};

    #[test]
    fn revision_table_is_sorted_unique_complete_and_registry_backed() {
        let class_paths = crate::state_contract_registry::class_paths().collect::<Vec<_>>();
        assert_eq!(class_paths.len(), 37);
        assert!(class_paths.windows(2).all(|pair| pair[0] < pair[1]));
        for class_path in class_paths {
            assert!(crate::lookup(class_path).is_some(), "missing {class_path}");
        }
        for entry in crate::catalog() {
            let block = (crate::lookup(entry.class_path).unwrap().make)(&ParamTable::default());
            if block.kind() == BlockKind::Stateful {
                assert_eq!(
                    block.state_contract_revision(),
                    1,
                    "{} is stateful without a revision",
                    entry.class_path
                );
            } else {
                assert_eq!(block.state_contract_revision(), 0, "{}", entry.class_path);
            }
        }
    }

    #[test]
    fn parameter_resolved_stateful_variants_have_revision_one() {
        let hysteresis = ParamTable {
            values: vec![(Arc::from("h"), Value::Real(0.1))],
        };
        for class_path in [
            "CDL.Reals.Greater",
            "CDL.Reals.GreaterThreshold",
            "CDL.Reals.Less",
            "CDL.Reals.LessThreshold",
        ] {
            let block = (crate::lookup(class_path).unwrap().make)(&hysteresis);
            assert_eq!(block.kind(), BlockKind::Stateful, "{class_path}");
            assert_eq!(block.state_contract_revision(), 1, "{class_path}");
        }

        // PI, PD and PID as the enumeration values a qualified member grounds to: the reader
        // takes nothing else (issue #734, ruling R2), so an Integer here built PI three times.
        // Each variant really is built: its state words differ (PI, PD, PID).
        for (ordinal, pid_words, reset_words) in [(2, 2, 3), (3, 2, 2), (4, 3, 4)] {
            let params = ParamTable {
                values: vec![(
                    Arc::from("controllerType"),
                    Value::Enum {
                        class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                        ordinal,
                    },
                )],
            };
            for (class_path, words) in [
                ("CDL.Reals.PID", pid_words),
                ("CDL.Reals.PIDWithReset", reset_words),
            ] {
                let block = (crate::lookup(class_path).unwrap().make)(&params);
                assert_eq!(block.kind(), BlockKind::Stateful, "{class_path} {ordinal}");
                assert_eq!(block.state_contract_revision(), 1, "{class_path} {ordinal}");
                assert_eq!(block.state_len(), words, "{class_path} {ordinal}");
            }
        }
    }

    #[test]
    fn every_default_stateful_registry_instance_validates_after_one_tick() {
        for entry in crate::catalog() {
            let params = ParamTable::default();
            let block = (crate::lookup(entry.class_path).unwrap().make)(&params);
            if block.kind() != BlockKind::Stateful {
                continue;
            }
            let signature = block.resolved_signature();
            let inputs = signature
                .inputs
                .iter()
                .map(|kind| match kind {
                    PortKind::Real => Value::Real(0.0),
                    PortKind::Integer => Value::Integer(0),
                    PortKind::Boolean => Value::Boolean(false),
                })
                .collect::<Vec<_>>();
            let mut region = vec![0; block.state_len()];
            block.init_state(&mut region, &params);
            let context = Ctx::new(0.0, &NoopDiagnostics)
                .with_initial(true)
                .with_step(0.0);
            // The initial frame: the evaluator skips the advance.
            block.emit_from_state(&context, &inputs, &region, &mut |_, _| {});
            block.update_state(&context, &inputs, &mut region);
            block.commit_state(&context, &inputs, &mut region);
            block
                .validate_state(&region, 0.0, 0.0)
                .unwrap_or_else(|error| panic!("{}: {error}", entry.class_path));
        }
    }

    #[test]
    fn structural_state_roles_reject_noncanonical_words() {
        let cases = [
            ("CDL.Discrete.FirstOrderHold", 0, 2),
            ("CDL.Discrete.Sampler", 3, 2),
            ("CDL.Discrete.TriggeredMax", 2, 0),
            ("CDL.Discrete.TriggeredMovingMean", 2, 0),
            ("CDL.Discrete.UnitDelay", 4, 2),
            ("CDL.Integers.OnCounter", 3, 0),
            // The stored `when` condition disagreeing with the time, `tNext` and check words.
            ("CDL.Integers.Stage", 6, 1),
            // At the default `n = 1`, hold 0 and `pre_y_start = 0`, after one frame at 0 s: a
            // stage past `n`, a `tNext` past one hold after the stored time, and thresholds that
            // are not the ones the block assigns with stage 0.
            ("CDL.Integers.Stage", 0, 2),
            ("CDL.Integers.Stage", 1, 1.0f64.to_bits()),
            ("CDL.Integers.Stage", 2, 0.5f64.to_bits()),
            ("CDL.Integers.Stage", 3, 0.5f64.to_bits()),
            ("CDL.Logical.Pre", 0, 2),
            ("CDL.Logical.Latch", 0, 2),
            ("CDL.Logical.Proof", 14, 2),
            (
                "CDL.Logical.Sources.SampleTrigger",
                0,
                i64::MAX.cast_unsigned(),
            ),
            // Its flag word: `STARTED` cleared, and a bit outside the two flags.
            ("CDL.Logical.Sources.SampleTrigger", 1, 0),
            ("CDL.Logical.Sources.SampleTrigger", 1, 1 | 1 << 2),
            ("CDL.Logical.Timer", 1, 2),
            ("CDL.Logical.TimerAccumulating", 1, 2),
            ("CDL.Logical.TrueDelay", 1, 2),
            ("CDL.Logical.TrueFalseHold", 0, 2),
            ("CDL.Logical.VariablePulse", 1, f64::INFINITY.to_bits()),
            ("CDL.Reals.Greater", 0, 2),
            ("CDL.Reals.IntegratorWithReset", 1, 2),
            ("CDL.Reals.Derivative", 1, 2),
            // The held time constant: below the floor, negative, and NaN.
            ("CDL.Reals.Derivative", 3, 0.99e-13f64.to_bits()),
            ("CDL.Reals.Derivative", 3, (-1.0f64).to_bits()),
            ("CDL.Reals.Derivative", 3, CANONICAL_NAN_BITS),
            ("CDL.Reals.MovingAverage", 3, 0),
            // The newest checkpoint, in the first slot, at another time than the previous frame.
            ("CDL.Reals.MovingAverage", RING, (-1.0f64).to_bits()),
            ("CDL.Reals.PIDWithReset", 2, 2),
            ("CDL.Reals.Ramp", 1, 2),
            ("CDL.Utilities.SunRiseSet", 3, 0),
        ];
        for (class_path, word, bad_value) in cases {
            let params = if class_path == "CDL.Reals.Greater" {
                ParamTable {
                    values: vec![(Arc::from("h"), Value::Real(0.1))],
                }
            } else {
                ParamTable::default()
            };
            let block = (crate::lookup(class_path).unwrap().make)(&params);
            assert_eq!(block.kind(), BlockKind::Stateful, "{class_path}");
            let inputs = block
                .resolved_signature()
                .inputs
                .iter()
                .map(|kind| match kind {
                    PortKind::Real => Value::Real(0.0),
                    PortKind::Integer => Value::Integer(0),
                    PortKind::Boolean => Value::Boolean(false),
                })
                .collect::<Vec<_>>();
            let mut region = vec![0; block.state_len()];
            block.init_state(&mut region, &params);
            let initial = Ctx::new(0.0, &NoopDiagnostics)
                .with_initial(true)
                .with_step(0.0);
            block.update_state(&initial, &inputs, &mut region);
            block.commit_state(&initial, &inputs, &mut region);
            block.validate_state(&region, 0.0, 0.0).unwrap();
            region[word] = bad_value;
            assert!(
                block.validate_state(&region, 0.0, 0.0).is_err(),
                "{class_path} accepted corrupted word {word}"
            );
        }
    }

    #[test]
    fn time_bearing_roles_reject_future_history_and_invalid_event_state() {
        let state_t: f64 = 2.0;
        let prev_t: f64 = 2.0;

        let timer = [1.0f64.to_bits(), 1, 0];
        assert!(validate_timer(&timer, state_t).is_ok());
        let mut bad_timer = timer;
        bad_timer[0] = 3.0f64.to_bits();
        assert!(validate_timer(&bad_timer, state_t).is_err());
        // The region of the layout that stored a previous time is one word too long.
        let with_previous_time = [1.0f64.to_bits(), prev_t.to_bits(), 1, 0];
        assert!(validate_timer(&with_previous_time, state_t).is_err());

        let mut proof = [0; 19];
        proof[12] = 1.0f64.to_bits();
        proof[13] = 1;
        assert!(validate_proof(&proof, state_t).is_ok());
        proof[12] = 3.0f64.to_bits();
        assert!(validate_proof(&proof, state_t).is_err());
        assert!(validate_proof(&[0; 24], state_t).is_err());

        // A capacity-8 ring with a 1 s window: checkpoints at the start (0) and at `prev_t`.
        let mut moving = [0; RING + 2 * 8];
        moving[1] = 0.0f64.to_bits();
        moving[3] = 2;
        moving[RING] = 0.0f64.to_bits();
        moving[RING + 1] = prev_t.to_bits();
        assert!(validate_moving_average(&moving, state_t, prev_t, 8, 1.0).is_ok());
        // The newest checkpoint is judged against the engine's previous time.
        let mut early = moving;
        early[RING + 1] = 1.5f64.to_bits();
        assert!(validate_moving_average(&early, state_t, prev_t, 8, 1.0).is_err());
        assert!(validate_moving_average(&early, state_t, 1.5, 8, 1.0).is_ok());
        let mut bad_order = moving;
        bad_order[RING] = prev_t.to_bits();
        bad_order[RING + 1] = 1.0f64.to_bits();
        assert!(validate_moving_average(&bad_order, state_t, 1.0, 8, 1.0).is_err());
        let mut bad_length = moving;
        bad_length[3] = 0;
        assert!(validate_moving_average(&bad_length, state_t, prev_t, 8, 1.0).is_err());
        // The region of the layout without a held word is one word short, and one word more than
        // the layout is refused too.
        let short = [&moving[..RING - 1], &moving[RING..]].concat();
        assert!(validate_moving_average(&short, state_t, prev_t, 8, 1.0).is_err());
        let long = [&moving[..], &[0]].concat();
        assert!(validate_moving_average(&long, state_t, prev_t, 8, 1.0).is_err());
        // The newest checkpoint is at the previous time by value: a frame at `-0.0` after one at
        // `+0.0` is a zero step, which stores no checkpoint.
        let mut at_zero = [0; RING + 2 * 8];
        at_zero[3] = 1;
        assert!(validate_moving_average(&at_zero, 0.0, -0.0, 8, 1.0).is_ok());
        assert!(validate_moving_average(&at_zero, 0.0, 0.0, 8, 1.0).is_ok());

        let variable_pulse = [0, 1.0f64.to_bits(), 0, 0];
        assert!(validate("CDL.Logical.VariablePulse", &variable_pulse, state_t).is_ok());
        let mut future_cycle = variable_pulse;
        future_cycle[1] = 3.0f64.to_bits();
        assert!(validate("CDL.Logical.VariablePulse", &future_cycle, state_t).is_err());

        // `CDL.Integers.Stage`'s time words are judged against its hold:
        // `integers_stage_state_tests.rs`.

        let sun = [0, 0, 0, 1, 0];
        assert!(validate_sun_rise_set(&sun).is_ok());
        let mut bad_sun = sun;
        bad_sun[0] = CANONICAL_NAN_BITS;
        assert!(validate_sun_rise_set(&bad_sun).is_err());
    }
}
