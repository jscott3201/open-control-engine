//! Compare the two public execution modes after every frame of the G36 corpus.

use super::blob_corpus::{FIXTURES, fixture_bytes};
use super::frame_schedule::{TICKS, input_value, time_at};
use oce_api::{
    AssertEvent, Engine, EngineStateSnapshot, ExecutionMode, FrameSlots, SlotFrame, Value,
};

fn loaded(bytes: &[u8], mode: ExecutionMode) -> Engine {
    let mut engine = if mode == ExecutionMode::Checked {
        Engine::new()
    } else {
        Engine::with_execution_mode(mode)
    };
    assert_eq!(engine.execution_mode(), mode);
    engine.load_cxf(bytes).unwrap();
    engine
}

fn inputs(slots: &FrameSlots, k: u32) -> Vec<Value> {
    slots
        .inputs()
        .iter()
        .enumerate()
        .map(|(i, d)| input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), i, k))
        .collect()
}

fn warning(
    event: &AssertEvent,
) -> (
    &str,
    u32,
    oce_api::RuntimeWarningCode,
    &str,
    u64,
    oce_api::AssertLevel,
) {
    (
        &event.block,
        event.block_index,
        event.code,
        &event.message,
        event.t.to_bits(),
        event.level,
    )
}

fn assert_same_evaluation(name: &str, k: u32, left: &SlotFrame<'_>, right: &SlotFrame<'_>) {
    assert_eq!(
        left.time().to_bits(),
        right.time().to_bits(),
        "{name} frame {k}"
    );
    assert_eq!(
        left.output_count(),
        right.output_count(),
        "{name} frame {k}"
    );
    for (i, (x, y)) in left.outputs().zip(right.outputs()).enumerate() {
        assert!(x.bit_eq(y), "{name} frame {k} output {i}: {x:?} vs {y:?}");
    }
    assert!(
        left.diagnostics()
            .iter()
            .map(warning)
            .eq(right.diagnostics().iter().map(warning)),
        "{name} frame {k}: warnings"
    );
}

#[test]
fn all_catalog_frames_match_between_reference_and_checked_engines() {
    assert_eq!(FIXTURES.len(), 46);
    for &name in FIXTURES {
        let bytes = fixture_bytes(name);
        let [mut reference, mut checked] =
            [ExecutionMode::Reference, ExecutionMode::Checked].map(|mode| loaded(&bytes, mode));
        let a = reference.frame_slots().unwrap();
        let b = checked.frame_slots().unwrap();
        assert_eq!(a.outputs(), b.outputs(), "{name}");
        for k in 0..TICKS {
            let values = inputs(&a, k);
            let left = reference.execute_slots(&a, time_at(k), &values).unwrap();
            let right = checked
                .execute_slots(&b, time_at(k), &values)
                .unwrap_or_else(|e| panic!("{name} frame {k}: {e}"));
            assert_eq!(left.sequence(), u64::from(k) + 1, "{name} frame {k}");
            assert_eq!(left.sequence(), right.sequence(), "{name} frame {k}");
            assert_same_evaluation(name, k, &left, &right);
            assert_eq!(
                reference.verification_words(),
                checked.verification_words(),
                "{name} frame {k}"
            );
        }
    }
}

fn compare_restored_catalog(start: u32, source_mode: ExecutionMode) {
    assert_eq!(FIXTURES.len(), 46);
    for &name in FIXTURES {
        let bytes = fixture_bytes(name);
        let mut source = loaded(&bytes, source_mode);
        let slots = source.frame_slots().unwrap();
        for k in 0..start {
            source
                .execute_slots(&slots, time_at(k), &inputs(&slots, k))
                .unwrap();
        }
        let captured = source.state_snapshot().unwrap();
        let durable = EngineStateSnapshot::from_bytes(captured.as_bytes()).unwrap();
        let checkpoint = source.checkpoint().unwrap();
        let mut restored = Vec::new();
        for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
            for from_snapshot in [false, true] {
                let context = format!(
                    "{name}: {source_mode:?} -> {mode:?}, durable={from_snapshot}, after {start} frames"
                );
                let mut engine = loaded(&bytes, mode);
                let result = if from_snapshot {
                    engine.restore_state(&durable)
                } else {
                    engine.restore_checkpoint(&checkpoint)
                };
                result.unwrap_or_else(|e| panic!("{context}: {e}"));
                assert!(
                    engine.state_snapshot().unwrap().as_bytes() == captured.as_bytes(),
                    "{context}: snapshot differs"
                );
                let target_slots = engine.frame_slots().unwrap();
                assert_eq!(slots.outputs(), target_slots.outputs(), "{context}");
                restored.push((context, engine, target_slots));
            }
        }
        for k in start..start + 100 {
            let values = inputs(&slots, k);
            let expected = source.execute_slots(&slots, time_at(k), &values).unwrap();
            assert_eq!(expected.sequence(), u64::from(k) + 1);
            for (context, engine, target_slots) in &mut restored {
                let actual = engine
                    .execute_slots(target_slots, time_at(k), &values)
                    .unwrap_or_else(|e| panic!("{context} frame {k}: {e}"));
                // Receipt sequences count local commits; the image carries model time, not that counter.
                assert_eq!(actual.sequence(), u64::from(k - start) + 1, "{context}");
                assert_same_evaluation(context, k, &expected, &actual);
            }
            for (context, engine, _) in &restored {
                assert_eq!(
                    source.verification_words(),
                    engine.verification_words(),
                    "{context} frame {k}"
                );
            }
        }
        let continued = source.state_snapshot().unwrap();
        for (context, engine, _) in restored {
            assert!(
                engine.state_snapshot().unwrap().as_bytes() == continued.as_bytes(),
                "{context}: snapshot differs after continuation"
            );
        }
    }
}

#[test]
fn checked_captures_at_load_continue_in_both_modes() {
    compare_restored_catalog(0, ExecutionMode::Checked);
}

#[test]
fn reference_captures_at_load_continue_in_both_modes() {
    compare_restored_catalog(0, ExecutionMode::Reference);
}

#[test]
fn running_checked_captures_continue_in_both_modes() {
    compare_restored_catalog(7, ExecutionMode::Checked);
}

#[test]
fn running_reference_captures_continue_in_both_modes() {
    compare_restored_catalog(7, ExecutionMode::Reference);
}
