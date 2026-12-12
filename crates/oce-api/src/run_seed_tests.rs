//! Pristine ownership, fresh-load equivalence and isolation across runs.

use super::*;
use crate::{CompletedFrame, Value};

const LOOP: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const ASSERTION: &[u8] = include_bytes!("../tests/fixtures/assertion_model.jsonld");
const PARAM: &str = "http://example.org#MinLoop.con.k";
const INPUT: [(&str, Value); 1] = [("http://example.org#MinLoop.uSet", Value::Real(1.25))];
const MODES: [ExecutionMode; 2] = [ExecutionMode::Checked, ExecutionMode::Reference];

fn load(mode: ExecutionMode, bytes: &[u8]) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.set_cxf_byte_limit(bytes.len()).unwrap();
    engine.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    engine.load_cxf(bytes).unwrap();
    engine
}

fn pristine() -> Engine {
    load(ExecutionMode::Checked, LOOP)
}

fn seed(engine: Engine) -> RunSeed {
    engine
        .into_run_seed()
        .unwrap_or_else(|(_, err)| panic!("{err}"))
}

fn refused(engine: Engine) -> Engine {
    let generation = Arc::as_ptr(&engine.frame_generation);
    let model = Arc::as_ptr(&engine.model);
    let Err((engine, OcError::State(EngineStateError::NotPristine))) = engine.into_run_seed()
    else {
        panic!("expected the original engine and NotPristine");
    };
    assert_eq!(generation, Arc::as_ptr(&engine.frame_generation));
    assert_eq!(model, Arc::as_ptr(&engine.model));
    *engine
}

fn tick(engine: &mut Engine, t: f64) -> CompletedFrame {
    let plan = engine.prepare_frame(t, &INPUT).unwrap();
    engine.execute_frame(plan).unwrap()
}

#[test]
fn unloaded_engine_can_still_load_after_refusal() {
    let mut engine = refused(Engine::new());
    engine.load_cxf(LOOP).unwrap();
    seed(engine);
}

#[test]
fn accepted_run_keeps_its_state_and_sequence_even_across_reload() {
    let mut engine = pristine();
    tick(&mut engine, 1.0);
    let before = engine.state_snapshot().unwrap();
    let mut engine = refused(engine);
    assert_eq!(
        engine.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
    assert_eq!(tick(&mut engine, 2.0).sequence(), 2);
    engine.load_cxf(LOOP).unwrap();
    assert!(engine.prev_t.is_none() && engine.durable_restore_ready);
    assert_eq!(tick(&mut refused(engine), 0.0).sequence(), 3);
}

#[test]
fn previous_time_alone_precludes_conversion() {
    let mut engine = pristine();
    engine.prev_t = Some(1.0);
    assert_eq!(refused(engine).prev_t, Some(1.0));
}

#[test]
fn outstanding_plan_remains_executable_on_returned_engine() {
    let engine = pristine();
    let plan = engine.prepare_frame(0.0, &INPUT).unwrap();
    assert_eq!(refused(engine).execute_frame(plan).unwrap().sequence(), 1);
}

#[test]
fn slot_map_holds_the_generation_until_dropped() {
    let engine = pristine();
    let slots = engine.frame_slots().unwrap();
    let engine = refused(engine);
    drop(slots);
    seed(engine);
}

#[test]
fn halted_engine_can_resume_cleanly_after_dropping_a_plan() {
    let mut engine = pristine();
    drop(engine.prepare_frame(0.0, &INPUT).unwrap());
    engine.halt().unwrap();
    let mut engine = refused(engine);
    assert_eq!(engine.mode(), RunMode::Halted);
    engine.resume().unwrap();
    seed(engine);
}

#[test]
fn pending_edit_survives_refusal_and_dirty_resume_consumes_readiness() {
    let mut engine = pristine();
    engine.halt().unwrap();
    engine.set_param(PARAM, Value::Real(3.0)).unwrap();
    let mut engine = refused(engine);
    assert!(engine.params_dirty);
    assert!(engine.get_param(PARAM).unwrap().bit_eq(&Value::Real(3.0)));
    engine.resume().unwrap();
    assert_eq!(tick(&mut refused(engine), 0.0).sequence(), 1);
}

#[test]
fn dirty_flag_alone_precludes_conversion() {
    let mut engine = pristine();
    engine.params_dirty = true;
    assert!(refused(engine).params_dirty);
}

#[test]
fn taint_survives_refusal_until_recovery() {
    let mut engine = pristine();
    let checkpoint = engine.checkpoint().unwrap();
    engine.frame_tainted = true;
    let mut engine = refused(engine);
    assert!(engine.frame_tainted);
    engine.restore_checkpoint(&checkpoint).unwrap();
    assert_eq!(tick(&mut engine, 0.0).sequence(), 1);
}

#[test]
fn restoring_initial_state_still_consumes_readiness() {
    let mut engine = pristine();
    let snapshot = engine.state_snapshot().unwrap();
    engine.restore_state(&snapshot).unwrap();
    let mut engine = refused(engine);
    assert!(!engine.durable_restore_ready);
    assert_eq!(tick(&mut engine, 0.0).sequence(), 1);
}

#[test]
fn sibling_plans_are_stale_even_before_edits() {
    let seed = seed(pristine());
    let a = seed.fresh_engine().unwrap();
    let mut b = seed.fresh_engine().unwrap();
    let plan = a.prepare_frame(0.0, &INPUT).unwrap();
    assert!(matches!(
        b.execute_frame(plan),
        Err(OcError::StalePreparedFrame)
    ));
    assert_eq!(tick(&mut b, 0.0).sequence(), 1);
}

fn same_frame(child: &CompletedFrame, fresh: &CompletedFrame) {
    assert_eq!(child.time().to_bits(), fresh.time().to_bits());
    assert_eq!(child.sequence(), fresh.sequence());
    for (a, b) in [
        (child.inputs(), fresh.inputs()),
        (child.outputs(), fresh.outputs()),
    ] {
        assert_eq!(a.len(), b.len());
        for ((name, value), (expected, bits)) in a.iter().zip(b) {
            assert_eq!(name, expected);
            assert!(value.bit_eq(bits));
        }
    }
    assert_eq!(child.diagnostics().len(), fresh.diagnostics().len());
    for (a, b) in child.diagnostics().iter().zip(fresh.diagnostics()) {
        assert_eq!(a.block, b.block);
        assert_eq!(a.block_index, b.block_index);
        assert_eq!(
            child.instance_path(a.block_index),
            fresh.instance_path(b.block_index)
        );
        assert_eq!(a.code, b.code);
        assert_eq!(a.message, b.message);
        assert_eq!(a.level, b.level);
        assert_eq!(a.t.to_bits(), b.t.to_bits());
    }
}

#[test]
fn edited_child_detaches_and_later_runs_match_independent_loads_bit_for_bit() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let original = Arc::as_ptr(&seed.model);
        let mut a = seed.fresh_engine().unwrap();
        assert!(Arc::ptr_eq(&a.model, &seed.model));
        a.halt().unwrap();
        a.set_param(PARAM, Value::Real(3.0)).unwrap();
        a.resume().unwrap();
        assert!(!Arc::ptr_eq(&a.model, &seed.model));
        tick(&mut a, 10.0);
        assert_eq!(original, Arc::as_ptr(&seed.model));

        let mut b = seed.fresh_engine().unwrap();
        let mut fresh = load(mode, LOOP);
        assert!(Arc::ptr_eq(&b.model, &seed.model));
        assert_eq!(b.execution_mode(), mode);
        assert_eq!(b.cxf_byte_limit, LOOP.len());
        assert_eq!(b.non_finite_input_policy, NonFiniteInputPolicy::Admit);
        assert_eq!(b.model_id, fresh.model_id);
        assert_eq!(b.semantic_warnings, fresh.semantic_warnings);
        assert_eq!(b.content_id().unwrap(), fresh.content_id().unwrap());
        assert_ne!(a.content_id().unwrap(), b.content_id().unwrap());
        assert_eq!(b.params().len(), fresh.params().len());
        for (path, value, _) in fresh.params().iter() {
            assert!(b.get_param(&path).unwrap().bit_eq(&value));
        }
        assert_eq!(b.mode(), RunMode::Running);
        assert!(b.slot_warnings.is_empty() && b.durable_restore_ready);
        assert!(!b.params_dirty && !b.frame_tainted && b.prev_t.is_none());
        assert_eq!(b.accepted_frame_sequence, 0);
        assert_eq!(
            b.state_snapshot().unwrap().as_bytes(),
            fresh.state_snapshot().unwrap().as_bytes()
        );
        for time in [0.0, 0.5, 0.5, 2.0] {
            same_frame(&tick(&mut b, time), &tick(&mut fresh, time));
            assert_eq!(
                b.state_snapshot().unwrap().as_bytes(),
                fresh.state_snapshot().unwrap().as_bytes()
            );
        }
    }
}

#[test]
fn warnings_keep_their_producer_and_time_across_fresh_runs() {
    for mode in MODES {
        let seed = seed(load(mode, ASSERTION));
        let run = |mut engine: Engine| {
            let plan = engine
                .prepare_frame(0.25, &[("urn:assert#u", Value::Boolean(false))])
                .unwrap();
            engine.execute_frame(plan).unwrap()
        };
        let expected = run(load(mode, ASSERTION));
        assert_eq!(expected.diagnostics().len(), 1);
        same_frame(&run(seed.fresh_engine().unwrap()), &expected);
        same_frame(&run(seed.fresh_engine().unwrap()), &expected);
    }
}
