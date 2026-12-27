//! The checked transaction through the facade: cold refusal, warm publication, and retry.

use oce_api::{Engine, EngineOptions, ExecutionMode, FramePeriod, OcError, Value};

#[test]
fn a_warn_then_fault_storm_and_a_warmed_slot_frame_allocate_nothing() {
    let mut checked = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = checked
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

/// A window sized for a declared period joins history points and reports it in the third frame of
/// a host three times as fast. That frame allocates the engine's first warning record. No other
/// frame of the run allocates, the first and those that go on joining history included.
#[test]
fn a_window_that_joins_history_under_a_declared_period_allocates_only_its_warning() {
    let mut options = EngineOptions::default();
    options.execution_mode = ExecutionMode::Checked;
    options.frame_period = Some(FramePeriod::from_seconds(60.0).unwrap());
    let mut engine = Engine::with_options(options);
    let _ = engine
        .load_cxf(include_bytes!("fixtures/moving_window_count.jsonld"))
        .unwrap();
    let slots = engine.frame_slots().unwrap();
    let (mut warnings, mut allocating) = (Vec::new(), Vec::new());
    for k in 0..400u32 {
        let state = [Value::Integer(i64::from(k / 7 % 3))];
        let time = 20.0 * f64::from(k);
        let mut warned = 0;
        let frame = allocation_counter::measure(|| {
            let frame = engine.execute_slots(&slots, time, &state).unwrap();
            warned = frame.diagnostics().len();
        });
        warnings.extend((0..warned).map(|_| k));
        if frame.count_total > 0 {
            allocating.push(k);
        }
    }
    assert_eq!(
        warnings,
        [2],
        "one warning, in the first frame with two before it"
    );
    assert_eq!(allocating, [2], "and nothing allocates for joining history");
}
