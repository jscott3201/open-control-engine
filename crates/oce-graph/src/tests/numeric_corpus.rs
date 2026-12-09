//! Run the public blob path and the recording evaluator over the same G36 frame schedule.

#[path = "../../tests/support/frame_schedule.rs"]
mod frame_schedule;

use core::cell::Cell;
use std::path::Path;

use frame_schedule::{TICKS, input_value, time_at};
use oce_blocks::{NoopDiagnostics, numeric::Probe};

use crate::EvalContext;
use crate::blob::{Executable, decode};
use crate::tick::{eval_with_probe, seed_state};

#[test]
fn every_g36_frame_is_clean_and_matches_the_reference_bits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../oce-api/tests/fixtures/blob");
    let table = include_str!("../../tests/fixtures/blob_frame_digests.tsv");
    let fixtures = frame_schedule::parse_digests(table);
    assert_eq!(fixtures.len(), 46);
    for (name, _) in fixtures {
        let bytes = std::fs::read(root.join(format!("{name}.oceb"))).unwrap();
        let mut reference = Executable::from_blob(&bytes).unwrap();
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
            reference
                .execute_frame(time, &inputs, &NoopDiagnostics)
                .unwrap();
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
            assert_eq!(
                recorded.state.words,
                reference.decoded().state.words,
                "{name} frame {frame} state words"
            );
            // Includes every internal block output, even if no boundary path exposes it.
            for (slot, expected) in reference.decoded().state.values.iter().enumerate() {
                assert!(
                    recorded.state.values[slot].bit_eq(expected),
                    "{name} frame {frame} connector {slot}"
                );
            }
        }
    }
}
