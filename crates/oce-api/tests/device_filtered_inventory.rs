//! Opt-in engineering listing never mutates execution.

use oce_api::{Engine, OcError, Value};

#[test]
fn unrequested_list_is_empty_without_engine_mutation() {
    let mut engine = Engine::new();
    let _ = engine
        .load_cxf(include_bytes!("fixtures/assertion_model.jsonld"))
        .unwrap();
    let prepared = engine
        .prepare_frame(2.0, &[("urn:assert#u", Value::Boolean(true))])
        .unwrap();
    engine.execute_frame(prepared).unwrap();
    let before = engine.state_snapshot().unwrap();
    let output = engine.get_output("urn:assert#invert.y").unwrap();
    for _ in 0..3 {
        assert!(engine.point_list().is_empty());
        let own = engine.io().to_vec();
        // One declared boundary input fans out to both sinks; it remains one host point.
        assert_eq!(
            own.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
            ["urn:assert#invert.y", "urn:assert#u"]
        );
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        assert!(
            engine
                .get_output("urn:assert#invert.y")
                .unwrap()
                .bit_eq(&output)
        );
    }
    assert!(
        matches!(engine.prepare_frame(1.0, &[]), Err(OcError::TimeRegression { now, prev, .. })
        if now.to_bits() == 1.0_f64.to_bits() && prev.to_bits() == 2.0_f64.to_bits())
    );
}
