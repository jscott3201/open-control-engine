//! Host-visible state compatibility. Expectations are derived from the authored IO contract,
//! not an external numerical oracle; runtime continuation has separate recurrence tests.

use oce_api::{Engine, EngineStateError, EngineStateSnapshot, OcError, StatePortability, Value};

const MODEL: &[u8] = include_bytes!("fixtures/legacy_frame_add.jsonld");

#[test]
fn portable_policy_is_public_owned_inspection_not_restore_authority() {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MODEL).unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    let policy = snapshot.portability().clone();
    assert_eq!(policy, StatePortability::Portable);
    let parsed = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    assert_eq!(parsed.portability(), &policy);
    drop(engine);
    drop(snapshot);
    assert_eq!(parsed.portability(), &StatePortability::Portable);
    let mut unloaded = Engine::new();
    assert!(matches!(
        unloaded.restore_state(&parsed),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
}

fn changed_node(path: &str, field: &str, value: serde_json::Value) -> Vec<u8> {
    let mut document: serde_json::Value = serde_json::from_slice(MODEL).unwrap();
    let node = document["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|node| node["@id"] == path)
        .unwrap();
    node[field] = value;
    serde_json::to_vec(&document).unwrap()
}

/// What a restore of `source`'s state into `target` refuses by, named by the exported manifests.
fn first_difference(source: &Engine, target: &Engine) -> String {
    let source = source.program_manifest().unwrap();
    match source.compare(&target.program_manifest().unwrap()) {
        Err(EngineStateError::IncompatibleExecution { subject, .. }) => subject,
        other => panic!("{other:?}"),
    }
}

#[test]
fn changed_input_acceptance_domain_refuses_before_mutation() {
    let mut source = Engine::new();
    let _ = source.load_cxf(MODEL).unwrap();
    let snapshot = source.state_snapshot().unwrap();
    for field in ["S231:min", "S231:max"] {
        let document = changed_node("urn:legacy-frame:a", field, 1.into());
        let mut target = Engine::new();
        let _ = target.load_cxf(&document).unwrap();
        let before = target.state_snapshot().unwrap();
        assert!(matches!(
            target.restore_state(&snapshot),
            Err(OcError::State {
                source: EngineStateError::ProgramMismatch { .. },
                ..
            })
        ));
        assert_eq!(
            first_difference(&source, &target),
            "input definition urn:legacy-frame:a"
        );
        assert_eq!(
            target.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        target.restore_state(&before).unwrap();
    }
}

#[test]
fn changed_computation_units_and_quantities_refuse_before_mutation() {
    let mut source = Engine::new();
    let _ = source.load_cxf(MODEL).unwrap();
    let snapshot = source.state_snapshot().unwrap();
    for (field, value) in [
        ("S231:unit", "K"),
        ("S231:quantity", "ThermodynamicTemperature"),
    ] {
        let document = changed_node("urn:legacy-frame:y", field, value.into());
        let mut target = Engine::new();
        let _ = target.load_cxf(&document).unwrap();
        let before = target.state_snapshot().unwrap();
        assert!(matches!(
            target.restore_state(&snapshot),
            Err(OcError::State {
                source: EngineStateError::ProgramMismatch { .. },
                ..
            })
        ));
        assert!(first_difference(&source, &target).starts_with("connector "));
        assert_eq!(
            target.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        target.restore_state(&before).unwrap();
    }
}

#[test]
fn parsed_snapshot_continuation_preserves_signed_zero_and_retained_results() {
    let mut source = Engine::new();
    let _ = source
        .load_cxf(include_bytes!("fixtures/frame_pre.jsonld"))
        .unwrap();
    assert!(source.input_definitions().unwrap().is_empty());
    let prepared = source.prepare_frame(-0.0, &[]).unwrap();
    let retained = source.execute_frame(prepared).unwrap();
    let snapshot = source.state_snapshot().unwrap();
    let parsed = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    let mut target = Engine::new();
    let _ = target
        .load_cxf(include_bytes!("fixtures/frame_pre.jsonld"))
        .unwrap();
    target.restore_state(&parsed).unwrap();
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        snapshot.as_bytes()
    );
    for (time, expected) in [(-0.0, true), (0.0, false), (1.0, true), (1.0, false)] {
        let left = source
            .execute_frame(source.prepare_frame(time, &[]).unwrap())
            .unwrap();
        let right = target
            .execute_frame(target.prepare_frame(time, &[]).unwrap())
            .unwrap();
        // Hand recurrence: Pre starts false and latches Not(Pre) exactly once per call.
        assert!(
            left.outputs()
                .iter()
                .all(|(_, value)| value.bit_eq(&Value::Boolean(expected)))
        );
        assert_eq!(left.time().to_bits(), right.time().to_bits());
        assert_eq!(left.outputs().len(), right.outputs().len());
        assert!(
            left.outputs()
                .iter()
                .zip(right.outputs())
                .all(|((a, x), (b, y))| a == b && x.bit_eq(y))
        );
        assert_eq!(
            source.state_snapshot().unwrap().as_bytes(),
            target.state_snapshot().unwrap().as_bytes()
        );
    }
    assert_eq!(retained.time().to_bits(), (-0.0f64).to_bits());
    assert_eq!(retained.sequence(), 1);
    assert!(
        retained
            .outputs()
            .iter()
            .all(|(_, value)| value.bit_eq(&Value::Boolean(false)))
    );
}
