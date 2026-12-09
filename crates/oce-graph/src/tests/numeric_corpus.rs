//! Run the public blob path and the recording evaluator over the same G36 frame schedule.

#[path = "../../tests/support/frame_schedule.rs"]
mod frame_schedule;

use core::cell::Cell;
use std::path::Path;

use frame_schedule::{TICKS, input_value, time_at};
use oce_blocks::{Diagnostics, NoopDiagnostics, numeric::Probe};
use oce_model::Value;

use crate::EvalContext;
use crate::blob::{Executable, RestoreFault, StateWordsRefusal, decode};
use crate::tick::{check_continuation, eval_with_probe, seed_state};

fn relief_fan_group() -> (Executable<'static>, Vec<Value>) {
    let bytes =
        include_bytes!("../../../oce-api/tests/fixtures/blob/multizone_vav_relief_fan_group.oceb");
    let mut exec = Executable::from_blob(bytes).unwrap();
    let inputs: Vec<_> = exec
        .decoded()
        .inputs
        .iter()
        .enumerate()
        .map(|(slot, input)| {
            input_value(
                input.value_type,
                input.min.as_ref(),
                input.max.as_ref(),
                slot,
                0,
            )
        })
        .collect();
    exec.execute_frame(0.0, &inputs, &NoopDiagnostics).unwrap();
    (exec, inputs)
}

fn moving_average(exec: &Executable<'_>) -> crate::StateSlot {
    let slot = exec
        .decoded()
        .state
        .slots
        .iter()
        .find(|slot| {
            exec.decoded().blocks[slot.block.0 as usize]
                .signature()
                .class_path
                == "CDL.Reals.MovingAverage"
        })
        .unwrap();
    *slot
}

#[test]
fn restore_checks_occupied_checkpoint_integrals_before_installing_structurally_valid_words() {
    use crate::tick::{EvaluationFault, Pass};
    use oce_blocks::numeric::{Fault, NonFinite, Site};
    let (mut exec, _) = relief_fan_group();
    let slot = moving_average(&exec);
    let (block, offset) = (slot.block, slot.offset);
    let initial = exec.state_words().to_vec();
    let cap = (slot.len - 6) / 2;
    assert_eq!(&initial[offset + 3..offset + 5], &[0, 1]);
    let first = 6 + cap;
    let mut words = initial.clone();
    words[offset + first + 1] = f64::NAN.to_bits(); // unused checkpoint
    let cell = Cell::new(None);
    exec.restore_state_words_with_probe(&words, Probe::recording(&cell))
        .unwrap();
    let accepted = words.clone();
    words[offset + first] = f64::NEG_INFINITY.to_bits();
    assert_eq!(
        exec.restore_state_words_with_probe(&words, Probe::recording(&cell)),
        Err(RestoreFault::Numeric(EvaluationFault {
            block,
            pass: Pass::StateEntry,
            fault: Fault {
                site: Site::State(first),
                kind: NonFinite::NegativeInfinity
            },
        }))
    );
    assert_eq!(exec.state_words(), accepted);
    assert_eq!((exec.time(), exec.sequence()), (Some(0.0), 1));
    exec.restore_state_words(&words).unwrap();
    assert_eq!(exec.state_words(), words);
}

#[test]
fn invalid_ring_occupancy_precedes_a_nonfinite_accumulator() {
    let (mut exec, _) = relief_fan_group();
    let slot = moving_average(&exec);
    let initial = exec.state_words().to_vec();
    let mut words = initial.clone();
    words[slot.offset] = f64::NAN.to_bits();
    let cell = Cell::new(None);
    assert!(matches!(
        exec.restore_state_words_with_probe(&words, Probe::recording(&cell)),
        Err(RestoreFault::Numeric(_))
    ));
    words[slot.offset + 4] = 0; // initialized ring must have at least one checkpoint
    assert_eq!(
        exec.restore_state_words_with_probe(&words, Probe::recording(&cell)),
        Err(RestoreFault::Structural(StateWordsRefusal::InvalidRegion {
            block: slot.block.0
        }))
    );
    assert_eq!(cell.get(), None);
    assert_eq!(exec.state_words(), initial);
}

#[test]
fn an_interrupted_frame_refuses_even_a_numerically_faulting_continuation() {
    struct InterruptOnCoalescing;
    impl Diagnostics for InterruptOnCoalescing {
        fn warn(&self, source: &str, _: &str, _: f64) {
            assert_ne!(source, "CDL.Reals.MovingAverage", "interrupt coalescing");
        }
    }
    let (mut exec, inputs) = relief_fan_group();
    exec.execute_frame(1e-9, &inputs, &NoopDiagnostics).unwrap();
    let mut words = exec.state_words().to_vec();
    words[moving_average(&exec).offset] = f64::INFINITY.to_bits();
    let cell = Cell::new(None);
    assert!(matches!(
        exec.restore_state_words_with_probe(&words, Probe::recording(&cell)),
        Err(RestoreFault::Numeric(_))
    ));
    // The third closely spaced checkpoint coalesces and notifies the host mid-update.
    let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        exec.execute_frame(2e-9, &inputs, &InterruptOnCoalescing)
    }));
    assert!(interrupted.is_err());
    let interrupted_words = exec.state_words().to_vec();
    assert_eq!(
        exec.restore_state_words_with_probe(&words, Probe::recording(&cell)),
        Err(RestoreFault::Structural(StateWordsRefusal::FrameTainted))
    );
    assert_eq!(cell.get(), None);
    assert_eq!(exec.state_words(), interrupted_words);
}

#[test]
fn every_g36_frame_is_clean_and_matches_the_reference_bits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../oce-api/tests/fixtures/blob");
    let table = include_str!("../../tests/fixtures/blob_frame_digests.tsv");
    let fixtures = frame_schedule::parse_digests(table);
    assert_eq!(fixtures.len(), 46);
    for (name, _) in fixtures {
        let bytes = std::fs::read(root.join(format!("{name}.oceb"))).unwrap();
        let mut reference = Executable::from_blob(&bytes).unwrap();
        let mut checked = crate::blob::CheckedExecutable::from_blob(&bytes).unwrap();
        let mut recorded = decode(&bytes).unwrap();
        let cell = Cell::new(None);
        // Decode has already seeded the reference values; run recording from type-zero slots.
        for (value, connector) in recorded
            .state
            .values
            .iter_mut()
            .zip(&recorded.model.connectors)
        {
            *value = connector.value_type.zero_value();
        }
        recorded.state.words.fill(0);
        seed_state(
            &recorded.model,
            &recorded.blocks,
            &recorded.state.slots,
            &mut recorded.state.words,
            &mut recorded.state.values,
            Probe::recording(&cell),
        )
        .unwrap_or_else(|fault| panic!("{name} seed: {fault:?}"));
        assert_eq!(
            recorded.state.words,
            reference.decoded().state.words,
            "{name} seed"
        );
        for (slot, expected) in reference.decoded().state.values.iter().enumerate() {
            assert!(
                recorded.state.values[slot].bit_eq(expected),
                "{name} seed connector {slot}"
            );
        }
        for frame in 0..TICKS {
            let time = time_at(frame);
            let mut inputs = Vec::new();
            for (slot, input) in recorded.inputs.iter().enumerate() {
                let value = input_value(
                    input.value_type,
                    input.min.as_ref(),
                    input.max.as_ref(),
                    slot,
                    frame,
                );
                for target in &input.targets {
                    recorded.state.values[target.0 as usize] = value.clone();
                }
                inputs.push(value);
            }
            let warnings = super::CapturingDiagnostics::default();
            let checked_warnings = super::CapturingDiagnostics::default();
            let seq = reference.execute_frame(time, &inputs, &warnings).unwrap();
            assert_eq!(
                checked.execute_frame(time, &inputs, &checked_warnings),
                Ok(seq),
                "{name} frame {frame}"
            );
            assert_eq!(
                *checked_warnings.events.borrow(),
                *warnings.events.borrow(),
                "{name} frame {frame}"
            );
            assert_eq!(
                checked.live.state_words(),
                reference.state_words(),
                "{name} frame {frame}"
            );
            assert_eq!(
                checked.live.time().map(f64::to_bits),
                reference.time().map(f64::to_bits)
            );
            eval_with_probe(
                &mut EvalContext {
                    model: &recorded.model,
                    schedule: &recorded.schedule,
                    blocks: &recorded.blocks,
                    state: &mut recorded.state,
                    diagnostics: &NoopDiagnostics,
                    initial: frame == 0,
                },
                time,
                Probe::recording(&cell),
            )
            .unwrap_or_else(|fault| panic!("{name} frame {frame}: {fault:?}"));
            check_continuation(
                &recorded.model,
                &recorded.blocks,
                &recorded.state.slots,
                &recorded.state.words,
                &recorded.state.values,
                Probe::recording(&cell),
            )
            .unwrap_or_else(|fault| panic!("{name} continuation after frame {frame}: {fault:?}"));
            assert_eq!(
                recorded.state.words,
                reference.decoded().state.words,
                "{name} frame {frame} state words"
            );
            // Includes every internal block output, even if no boundary path exposes it.
            for (slot, expected) in reference.decoded().state.values.iter().enumerate() {
                assert!(
                    checked.live.decoded().state.values[slot].bit_eq(expected),
                    "{name} frame {frame} checked connector {slot}"
                );
                assert!(
                    recorded.state.values[slot].bit_eq(expected),
                    "{name} frame {frame} connector {slot}"
                );
            }
        }
    }
}
