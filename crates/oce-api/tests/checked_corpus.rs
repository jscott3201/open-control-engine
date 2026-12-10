//! Compare the two public execution modes after every frame of the G36 corpus.

use crate::blob_corpus::{FIXTURES, fixture_bytes};
use crate::frame_schedule::{TICKS, input_value, time_at};
use oce_api::{AssertEvent, Engine, ExecutionMode};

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

#[test]
fn all_catalog_frames_match_between_reference_and_checked_engines() {
    assert_eq!(FIXTURES.len(), 46);
    for &name in FIXTURES {
        let bytes = fixture_bytes(name);
        let [mut reference, mut checked] =
            [ExecutionMode::Reference, ExecutionMode::Checked].map(|mode| {
                let mut engine = Engine::with_execution_mode(mode);
                engine
                    .load_cxf(&bytes)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                engine
            });
        let a = reference.frame_slots().unwrap();
        let b = checked.frame_slots().unwrap();
        assert_eq!(a.outputs(), b.outputs(), "{name}");
        for k in 0..TICKS {
            let values: Vec<_> = a
                .inputs()
                .iter()
                .enumerate()
                .map(|(i, d)| input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), i, k))
                .collect();
            let left = reference.execute_slots(&a, time_at(k), &values).unwrap();
            let right = checked
                .execute_slots(&b, time_at(k), &values)
                .unwrap_or_else(|e| panic!("{name} frame {k}: {e}"));
            assert_eq!(left.sequence(), u64::from(k) + 1, "{name} frame {k}");
            assert_eq!(left.sequence(), right.sequence(), "{name} frame {k}");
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
            assert_eq!(
                reference.state_words(),
                checked.state_words(),
                "{name} frame {k}"
            );
        }
    }
}
