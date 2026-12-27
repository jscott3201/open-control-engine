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
    let _ = engine.load_cxf(bytes).unwrap();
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
    let settings = |e: &Engine| {
        (
            e.execution_mode(),
            e.declared_frame_period(),
            e.cxf_byte_limit(),
            e.non_finite_input_policy(),
        )
    };
    // Dirty, unloaded and tainted cases may refuse inspection. Compare those
    // refusals too rather than silently treating all failures as absent data.
    let identity = |e: &Engine| e.content_id().map_err(|err| format!("{err:?}"));
    let snapshot = |e: &Engine| {
        e.state_snapshot()
            .map(|s| s.into_bytes())
            .map_err(|err| format!("{err:?}"))
    };
    let before = (settings(&engine), identity(&engine), snapshot(&engine));
    let model_id = engine.model_id.clone();
    let semantic_warnings = engine.semantic_warnings.clone();
    let params = engine.params().to_vec();
    let warnings = engine.slot_warnings.clone();
    let Err((
        engine,
        OcError::State {
            source: EngineStateError::NotPristine,
        },
    )) = engine.into_run_seed()
    else {
        panic!("expected the original engine and NotPristine");
    };
    assert_eq!(generation, Arc::as_ptr(&engine.frame_generation));
    assert_eq!(model, Arc::as_ptr(&engine.model));
    assert_eq!(model_id, engine.model_id);
    assert_eq!(semantic_warnings, engine.semantic_warnings);
    assert_eq!(
        before,
        (settings(&engine), identity(&engine), snapshot(&engine))
    );
    assert_eq!(params.len(), engine.params().len());
    for (path, value, _) in params {
        assert!(engine.get_param(&path).unwrap().bit_eq(&value), "{path}");
    }
    same_warnings(&warnings, &engine.slot_warnings);
    *engine
}

fn tick(engine: &mut Engine, t: f64) -> CompletedFrame {
    let plan = engine.prepare_frame(t, &INPUT).unwrap();
    engine.execute_frame(plan).unwrap()
}

#[test]
fn unloaded_engine_can_still_load_after_refusal() {
    let mut engine = refused(Engine::new());
    let _ = engine.load_cxf(LOOP).unwrap();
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
    let _ = engine.load_cxf(LOOP).unwrap();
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
    engine.semantic_warnings = Arc::new([oce_diag::Diagnostic::warning(
        oce_diag::DiagCode::UnitQuantityMismatch,
        "retained load warning",
    )]);
    drop(engine.prepare_frame(0.0, &INPUT).unwrap());
    engine.halt().unwrap();
    let mut engine = refused(engine);
    assert_eq!(engine.mode(), RunMode::Halted);
    let _ = engine.resume().unwrap();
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
    let _ = engine.resume().unwrap();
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
fn refusal_preserves_populated_slot_warnings() {
    let mut engine = load(ExecutionMode::Checked, ASSERTION);
    let slots = engine.frame_slots().unwrap();
    engine
        .execute_slots(&slots, 0.0, &[Value::Boolean(false)])
        .unwrap();
    drop(slots);
    assert_eq!(engine.slot_warnings.len(), 1);
    let mut engine = refused(engine);
    let slots = engine.frame_slots().unwrap();
    assert_eq!(
        engine
            .execute_slots(&slots, 1.0, &[Value::Boolean(true)])
            .unwrap()
            .sequence(),
        2
    );
}

#[test]
fn restoring_a_checkpoint_closes_the_seed_window() {
    let mut engine = pristine();
    let checkpoint = engine.checkpoint().unwrap();
    engine.restore_checkpoint(&checkpoint).unwrap();
    assert_eq!(tick(&mut refused(engine), 0.0).sequence(), 1);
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
    same_warnings(child.diagnostics(), fresh.diagnostics());
    for (a, b) in child.diagnostics().iter().zip(fresh.diagnostics()) {
        assert_eq!(
            child.instance_path(a.block_index),
            fresh.instance_path(b.block_index)
        );
    }
}

fn same_warnings(left: &[crate::AssertEvent], right: &[crate::AssertEvent]) {
    assert_eq!(left.len(), right.len());
    for (a, b) in left.iter().zip(right) {
        assert_eq!(a.block, b.block);
        assert_eq!(a.block_index, b.block_index);
        assert_eq!(a.code, b.code);
        assert_eq!(a.message, b.message);
        assert_eq!(a.level, b.level);
        assert_eq!(a.t.to_bits(), b.t.to_bits());
    }
}

#[test]
fn dirty_resume_detaches_only_the_edited_child() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let original = Arc::as_ptr(&seed.model);
        let mut a = seed.fresh_engine().unwrap();
        let b = seed.fresh_engine().unwrap();
        let id = b.content_id().unwrap();
        let params = b.params().to_vec();
        assert!(Arc::ptr_eq(&a.model, &seed.model));
        assert!(Arc::ptr_eq(&b.model, &seed.model));
        a.halt().unwrap();
        a.set_param(PARAM, Value::Real(3.0)).unwrap();
        let _ = a.resume().unwrap();
        assert!(!Arc::ptr_eq(&a.model, &seed.model));
        tick(&mut a, 10.0);
        assert_eq!(original, Arc::as_ptr(&seed.model));

        assert!(Arc::ptr_eq(&b.model, &seed.model));
        assert_eq!(b.content_id().unwrap(), id);
        assert_eq!(b.params().len(), params.len());
        for (path, value, _) in params {
            assert!(b.get_param(&path).unwrap().bit_eq(&value), "{path}");
        }
        assert_ne!(a.content_id().unwrap(), b.content_id().unwrap());
    }
}

/// Which allocations of `right`'s program `left` holds: the graph, then the schedule, the I/O
/// inventory, the semantic warnings and the model id.
fn shared(left: &Engine, right: &Engine) -> (bool, [bool; 4]) {
    (
        Arc::ptr_eq(&left.model, &right.model),
        [
            Arc::ptr_eq(&left.schedule, &right.schedule),
            Arc::ptr_eq(&left.io, &right.io),
            Arc::ptr_eq(&left.semantic_warnings, &right.semantic_warnings),
            std::ptr::eq(left.model_id.as_str(), right.model_id.as_str()),
        ],
    )
}

#[test]
fn children_share_one_program_until_an_edit_detaches_the_graph_or_a_reload_replaces_it_all() {
    const SHARED: [bool; 4] = [true; 4];
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut a = seed.fresh_engine().unwrap();
        let mut b = seed.fresh_engine().unwrap();
        assert_eq!(shared(&a, &b), (true, SHARED));

        // Neither frames nor either restore touches the program.
        tick(&mut a, 1.0);
        let checkpoint = a.checkpoint().unwrap();
        b.restore_state(&a.state_snapshot().unwrap()).unwrap();
        tick(&mut a, 2.0);
        a.restore_checkpoint(&checkpoint).unwrap();
        assert_eq!(shared(&a, &b), (true, SHARED));

        // An edited graph is a child's own. The rest stays shared, so one schedule under two
        // children does not mean equal parameters: only one graph does.
        a.halt().unwrap();
        a.set_param(PARAM, Value::Real(3.0)).unwrap();
        let _ = a.resume().unwrap();
        let later = seed.fresh_engine().unwrap();
        assert_eq!(shared(&a, &b), (false, SHARED));
        assert_eq!(shared(&later, &b), (true, SHARED));

        let _ = a.load_cxf(LOOP).unwrap();
        assert_eq!(shared(&a, &b), (false, [false; 4]));
        assert_eq!(shared(&seed.fresh_engine().unwrap(), &b), (true, SHARED));
    }
}

fn edit(engine: &mut Engine, value: f64) {
    engine.halt().unwrap();
    engine.set_param(PARAM, Value::Real(value)).unwrap();
    let _ = engine.resume().unwrap();
}

#[test]
fn the_only_holder_of_a_graph_is_edited_in_place_and_keeps_its_pointer() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut only = seed.fresh_engine().unwrap();
        let sibling = seed.fresh_engine().unwrap();
        drop((seed, sibling));
        let (graph, id) = (Arc::as_ptr(&only.model), only.content_id().unwrap());
        edit(&mut only, 3.0);
        assert_eq!(Arc::as_ptr(&only.model), graph);
        assert_ne!(only.content_id().unwrap(), id, "other parameters");

        // So an address kept from earlier proves nothing. A counted reference does: while one is
        // held, the edit goes to a new graph.
        let kept = Arc::clone(&only.model);
        edit(&mut only, 4.0);
        assert!(!Arc::ptr_eq(&only.model, &kept));
    }
}

#[test]
fn graph_pointers_do_not_follow_staged_edits_and_detach_without_a_new_value() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut a = seed.fresh_engine().unwrap();
        let b = seed.fresh_engine().unwrap();

        // One graph, two answers: a staged edit is in the table alone until the resume.
        a.halt().unwrap();
        a.set_param(PARAM, Value::Real(3.0)).unwrap();
        assert!(Arc::ptr_eq(&a.model, &b.model));
        let authored = b.get_param(PARAM).unwrap();
        assert!(!a.get_param(PARAM).unwrap().bit_eq(&authored));

        // Two graphs, one set of parameters: the resume detaches for any staged edit.
        a.set_param(PARAM, authored).unwrap();
        let _ = a.resume().unwrap();
        assert!(!Arc::ptr_eq(&a.model, &b.model));
        assert_eq!(a.content_id().unwrap(), b.content_id().unwrap());
    }

    // A refused resume detaches too, and puts the old values back. Only Checked refuses this one.
    let seed = seed(pristine());
    let mut a = seed.fresh_engine().unwrap();
    a.stage_unchecked(PARAM, Value::Real(f64::INFINITY));
    assert!(matches!(a.resume(), Err(OcError::CheckedLoad { .. })));
    assert!(!Arc::ptr_eq(&a.model, &seed.model));
    let parameters = |graph: &ModelGraph| {
        let blocks = graph.blocks.iter();
        format!("{:?}", blocks.map(|b| &b.params).collect::<Vec<_>>())
    };
    assert_eq!(parameters(&a.model), parameters(&seed.model));
}

fn after_sibling_edit(mode: ExecutionMode) -> Engine {
    let seed = seed(load(mode, LOOP));
    let mut first = seed.fresh_engine().unwrap();
    first.halt().unwrap();
    first.set_param(PARAM, Value::Real(3.0)).unwrap();
    let _ = first.resume().unwrap();
    tick(&mut first, 10.0);
    seed.fresh_engine().unwrap()
}

#[test]
fn later_children_keep_the_original_parameters_and_identity() {
    for mode in MODES {
        let b = after_sibling_edit(mode);
        let fresh = load(mode, LOOP);
        assert_eq!(b.model_id, fresh.model_id);
        assert_eq!(b.content_id().unwrap(), fresh.content_id().unwrap());
        assert_eq!(b.params().len(), fresh.params().len());
        for (path, value, _) in fresh.params().iter() {
            assert!(b.get_param(&path).unwrap().bit_eq(&value));
        }
    }
}

#[test]
fn later_children_start_at_the_fresh_load_snapshot() {
    for mode in MODES {
        let b = after_sibling_edit(mode);
        let fresh = load(mode, LOOP);
        assert_eq!(b.execution_mode(), mode);
        assert_eq!(b.mode(), RunMode::Running);
        assert!(b.slot_warnings.is_empty() && b.durable_restore_ready);
        assert!(!b.params_dirty && !b.frame_tainted && b.prev_t.is_none());
        assert_eq!(b.accepted_frame_sequence, 0);
        assert_eq!(
            b.state_snapshot().unwrap().as_bytes(),
            fresh.state_snapshot().unwrap().as_bytes()
        );
    }
}

#[test]
fn later_children_match_fresh_frame_and_state_bits() {
    for mode in MODES {
        let mut b = after_sibling_edit(mode);
        let mut fresh = load(mode, LOOP);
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
fn semantic_diagnostics_survive_conversion_and_child_creation() {
    let warning =
        oce_diag::Diagnostic::warning(oce_diag::DiagCode::UnitQuantityMismatch, "unit mismatch");
    let warnings = [warning.clone(), warning.with_subject("sensor")];
    let mut source = pristine();
    source.semantic_warnings = warnings.to_vec().into();
    let seed = seed(source);
    assert_eq!(*seed.semantic_warnings, warnings);
    let child = seed.fresh_engine().unwrap();
    assert_eq!(*child.semantic_warnings, warnings);
}

#[test]
fn fresh_child_can_continue_a_siblings_durable_snapshot() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut a = seed.fresh_engine().unwrap();
        tick(&mut a, 1.0);
        let snapshot = a.state_snapshot().unwrap();
        let mut b = seed.fresh_engine().unwrap();
        b.restore_state(&snapshot).unwrap();
        assert_eq!(b.state_snapshot().unwrap().as_bytes(), snapshot.as_bytes());
        let mut fresh = load(mode, LOOP);
        fresh.restore_state(&snapshot).unwrap();
        same_frame(&tick(&mut b, 2.0), &tick(&mut fresh, 2.0));
    }
}

#[test]
fn running_child_can_rewind_to_a_siblings_checkpoint() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut a = seed.fresh_engine().unwrap();
        let mut b = seed.fresh_engine().unwrap();
        tick(&mut a, 1.0);
        let checkpoint = a.checkpoint().unwrap();
        tick(&mut b, 10.0);
        b.restore_checkpoint(&checkpoint).unwrap();
        assert_eq!(
            b.state_snapshot().unwrap().as_bytes(),
            a.state_snapshot().unwrap().as_bytes()
        );
        let resumed = tick(&mut b, 2.0);
        assert_eq!(resumed.sequence(), 2);
        same_frame(&resumed, &tick(&mut a, 2.0));
    }
}

#[test]
fn sibling_slots_are_stale_and_local_slots_match_fresh_bits() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let a = seed.fresh_engine().unwrap();
        let mut b = seed.fresh_engine().unwrap();
        let mut fresh = load(mode, LOOP);
        let inputs = [Value::Real(-0.0)];
        assert!(matches!(
            b.execute_slots(&a.frame_slots().unwrap(), 0.0, &inputs),
            Err(OcError::StalePreparedFrame)
        ));
        let actual = b.frame_slots().unwrap();
        let expected = fresh.frame_slots().unwrap();
        for time in [0.0, 0.5, 1.0] {
            let x = b.execute_slots(&actual, time, &inputs).unwrap();
            let y = fresh.execute_slots(&expected, time, &inputs).unwrap();
            assert_eq!(x.sequence(), y.sequence());
            assert_eq!(x.time().to_bits(), y.time().to_bits());
            assert_eq!(x.output_count(), y.output_count());
            assert!(x.output_count() > 0);
            assert!(x.outputs().zip(y.outputs()).all(|(a, b)| a.bit_eq(b)));
            same_warnings(x.diagnostics(), y.diagnostics());
            assert_eq!(
                b.state_snapshot().unwrap().as_bytes(),
                fresh.state_snapshot().unwrap().as_bytes()
            );
        }
    }
}

#[test]
fn inherited_limit_refuses_one_extra_byte_before_reload() {
    for mode in MODES {
        let mut child = seed(load(mode, LOOP)).fresh_engine().unwrap();
        let mut padded = LOOP.to_vec();
        padded.push(b' ');
        assert!(
            matches!(child.load_cxf(&padded), Err(OcError::CxfTooLarge { limit_bytes, .. }) if limit_bytes == LOOP.len())
        );
        let _ = child.load_cxf(LOOP).unwrap();
    }
}

#[test]
fn inherited_admit_policy_allows_nan_through_preparation_in_both_modes() {
    for mode in MODES {
        let mut child = seed(load(mode, LOOP)).fresh_engine().unwrap();
        let plan = child
            .prepare_frame(0.0, &[(INPUT[0].0, Value::Real(f64::NAN))])
            .unwrap();
        let result = child.execute_frame(plan);
        if mode == ExecutionMode::Reference {
            assert_eq!(result.unwrap().sequence(), 1);
        } else {
            assert!(matches!(result, Err(OcError::Numeric { .. })));
        }
    }
}

#[test]
fn interleaved_children_outlive_the_seed_and_follow_independent_histories() {
    for mode in MODES {
        let seed = seed(load(mode, LOOP));
        let mut a = seed.fresh_engine().unwrap();
        let mut b = seed.fresh_engine().unwrap();
        drop(seed);
        let mut first = load(mode, LOOP);
        let mut second = load(mode, LOOP);
        for (time, value) in [(0.0, -2.0), (1.0, 3.5), (4.0, 0.0)] {
            same_frame(&tick(&mut a, time), &tick(&mut first, time));
            let other = |engine: &mut Engine| {
                let plan = engine
                    .prepare_frame(time + 10.0, &[(INPUT[0].0, Value::Real(value))])
                    .unwrap();
                engine.execute_frame(plan).unwrap()
            };
            same_frame(&other(&mut b), &other(&mut second));
            for (child, independent) in [(&a, &first), (&b, &second)] {
                assert_eq!(
                    child.state_snapshot().unwrap().as_bytes(),
                    independent.state_snapshot().unwrap().as_bytes()
                );
            }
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
