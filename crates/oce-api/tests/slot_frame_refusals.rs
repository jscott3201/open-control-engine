//! Public slot refusal coverage, shared with the private arena checks.
use crate::slot_refusals::{DELAY, debug};
use oce_api::{EngineStateError, OcError, Value};
#[test]
fn lifecycle_refusals_match_the_named_path_and_a_map_never_rebinds_to_a_new_incarnation() {
    let good = [Value::Real(0.5), Value::Real(2.0)];
    let entries = [
        ("urn:frame:a", good[0].clone()),
        ("urn:frame:b", good[1].clone()),
    ];
    let mut engine = oce_api::Engine::new();
    let _ = engine.load_cxf(DELAY).unwrap();
    let slots = engine.frame_slots().unwrap();

    // Before any load: the empty engine refuses the map and the named path alike.
    let mut empty = oce_api::Engine::new();
    let unloaded = debug(&OcError::from(EngineStateError::NoLoadedModel));
    assert_eq!(debug(&empty.frame_slots().unwrap_err()), unloaded);
    assert_eq!(
        debug(&empty.execute_slots(&slots, 0.0, &good).unwrap_err()),
        unloaded
    );
    assert_eq!(
        debug(&empty.prepare_frame(0.0, &entries).unwrap_err()),
        unloaded
    );

    // A map from another engine of the same bytes is stale, never rebound.
    let mut other = oce_api::Engine::new();
    let _ = other.load_cxf(DELAY).unwrap();
    let stale = debug(&OcError::StalePreparedFrame);
    assert_eq!(
        debug(&other.execute_slots(&slots, 0.0, &good).unwrap_err()),
        stale
    );

    // Pending edits refuse both entries and the map; a dirty resume supersedes the map.
    engine.execute_slots(&slots, 1.0, &good).unwrap();
    let plan = engine.prepare_frame(2.0, &entries).unwrap();
    engine.halt().unwrap();
    engine
        .set_param("urn:frame:delay.samplePeriod", Value::Real(2.0))
        .unwrap();
    let pending = debug(&OcError::from(EngineStateError::PendingParameterEdits));
    assert_eq!(debug(&engine.frame_slots().unwrap_err()), pending);
    assert_eq!(
        debug(&engine.execute_slots(&slots, 2.0, &good).unwrap_err()),
        pending
    );
    let _ = engine.resume().unwrap();
    assert_eq!(
        debug(&engine.execute_slots(&slots, 2.0, &good).unwrap_err()),
        stale
    );
    assert_eq!(debug(&engine.execute_frame(plan).unwrap_err()), stale);

    // A clean resume and a failed load keep the map; a successful reload, even of identical
    // bytes, supersedes it.
    let slots = engine.frame_slots().unwrap();
    engine.halt().unwrap();
    let _ = engine.resume().unwrap();
    assert_eq!(
        engine.execute_slots(&slots, 2.0, &good).unwrap().sequence(),
        2
    );
    assert!(engine.load_cxf(b"not a document").is_err());
    assert_eq!(
        engine.execute_slots(&slots, 3.0, &good).unwrap().sequence(),
        3
    );
    let before = engine.state_snapshot().unwrap();
    let _ = engine.load_cxf(DELAY).unwrap();
    let reloaded = engine.state_snapshot().unwrap();
    assert_eq!(
        debug(&engine.execute_slots(&slots, 0.0, &good).unwrap_err()),
        stale
    );
    assert_eq!(
        reloaded.as_bytes(),
        engine.state_snapshot().unwrap().as_bytes()
    );
    assert_ne!(before.as_bytes(), reloaded.as_bytes());
    // The sequence continues across the reload, as on the named path.
    let slots = engine.frame_slots().unwrap();
    assert_eq!(
        engine.execute_slots(&slots, 0.0, &good).unwrap().sequence(),
        4
    );
}

#[test]
fn every_refusal_class_refuses_both_entries_alike_and_leaves_state_untouched() {
    super::slot_refusals::every_refusal_class_refuses_both_entries_alike_and_leaves_state_untouched(
    );
}

#[test]
fn refusal_precedence_is_the_named_path_order_on_both_entries() {
    super::slot_refusals::refusal_precedence_is_the_named_path_order_on_both_entries();
}

#[test]
fn an_oversized_slot_vector_is_refused_before_any_value_is_read() {
    super::slot_refusals::an_oversized_slot_vector_is_refused_before_any_value_is_read();
}

#[test]
fn a_first_frame_at_negative_zero_keeps_its_sign_bit_through_both_entries() {
    super::slot_refusals::a_first_frame_at_negative_zero_keeps_its_sign_bit_through_both_entries();
}
