//! The checked transaction through the facade: cold refusal, warm publication, and retry.

use oce_api::{Engine, ExecutionMode, OcError, Value};

#[test]
fn a_warn_then_fault_storm_and_a_warmed_slot_frame_allocate_nothing() {
    let mut checked = Engine::with_execution_mode(ExecutionMode::Checked);
    checked
        .load_cxf(include_bytes!(
            "../../../tests/fixtures/checked_execution/divide_stage.jsonld"
        ))
        .unwrap();
    let slots = checked.frame_slots().unwrap();
    let values = [Value::Real(0.0), Value::Boolean(false), Value::Real(1.0)];
    let storm = allocation_counter::measure(|| {
        for _ in 0..512 {
            assert!(matches!(
                checked.execute_slots(&slots, 0.0, &values),
                Err(OcError::Numeric { .. })
            ));
        }
    });
    assert_eq!((storm.count_total, storm.bytes_total), (0, 0));
    let good = [Value::Real(1.0), Value::Boolean(false), Value::Real(0.5)];
    let first = checked.execute_slots(&slots, 0.0, &good).unwrap();
    assert_eq!((first.sequence(), first.diagnostics().len()), (1, 2));
    let accepted = allocation_counter::measure(|| {
        for _ in 0..512 {
            assert_eq!(
                checked
                    .execute_slots(&slots, 1.0, &good)
                    .unwrap()
                    .diagnostics()
                    .len(),
                2
            );
        }
    });
    assert_eq!((accepted.count_total, accepted.bytes_total), (0, 0));
}
