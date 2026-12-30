//! Checkpoints into kept buffers: what a refused capture leaves alone, which engines take a
//! checkpoint, and what a checkpoint keeps alive.

use std::hint::black_box;
use std::time::Instant;

use oce_model::{ConnectorId, ModelGraph, ValueType};

use super::*;
use crate::state::WireValue;
use crate::tests::common::{Mb, advance_synthetic, rp};
use crate::{ExecutionMode, RunSeed};

const LOOP: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const GAIN: &str = "http://example.org#MinLoop.con.k";
const CONTROLLER: &[u8] =
    include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld");
const STAGES: &[u8] = include_bytes!("../../../tests/fixtures/determinism/stage_holds.jsonld");
const ASSERTION: &[u8] = include_bytes!("../tests/fixtures/assertion_model.jsonld");
const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

fn load(mode: ExecutionMode, bytes: &[u8]) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(bytes).unwrap();
    engine
}

fn seed(mode: ExecutionMode, bytes: &[u8]) -> RunSeed {
    load(mode, bytes)
        .into_run_seed()
        .unwrap_or_else(|(_, error)| panic!("{error}"))
}

fn run(engine: &mut Engine, times: std::ops::Range<u32>) {
    for time in times {
        advance_synthetic(engine, f64::from(time)).unwrap();
    }
}

fn tune(engine: &mut Engine, path: &str, value: Value) {
    engine.halt().unwrap();
    engine.set_param(path, value).unwrap();
    let _ = engine.resume().unwrap();
}

fn bytes(engine: &Engine) -> Vec<u8> {
    engine.state_snapshot().unwrap().into_bytes()
}

/// Every bit a checkpoint holds, and where it holds them.
fn contents(checkpoint: &EngineCheckpoint) -> impl PartialEq + fmt::Debug + use<> {
    let values: Vec<_> = checkpoint
        .values
        .iter()
        .map(|value| WireValue::from_value(value).unwrap())
        .collect();
    (
        Arc::as_ptr(&checkpoint.program),
        (checkpoint.values.as_ptr(), checkpoint.values.capacity()),
        (checkpoint.words.as_ptr(), checkpoint.words.capacity()),
        values,
        checkpoint.words.clone(),
        checkpoint.state_t.to_bits(),
        checkpoint.prev_t.map(f64::to_bits),
        checkpoint.skipped.to_bits(),
    )
}

/// A checkpoint of another program, two frames into its run: a host's only recovery point.
fn recovery_point(mode: ExecutionMode) -> (EngineCheckpoint, Vec<u8>) {
    let mut engine = load(mode, LOOP);
    run(&mut engine, 0..2);
    let snapshot = bytes(&engine);
    (engine.checkpoint().unwrap(), snapshot)
}

#[test]
fn a_refused_capture_leaves_the_checkpoint_it_was_given_bit_for_bit() {
    type Refusal = fn(&OcError) -> bool;
    type Spoil = fn(&mut Engine);
    fn state(error: &OcError) -> &EngineStateError {
        match error {
            OcError::State { source: error } => error,
            other => panic!("{other:?}"),
        }
    }
    let cases: [(&str, &[u8], Spoil, Refusal); 4] = [
        (
            "a frame that unwound",
            CONTROLLER,
            |engine| engine.frame_tainted = true,
            |error| matches!(state(error), EngineStateError::FrameTainted),
        ),
        (
            "a latched Stage",
            STAGES,
            |engine| {
                // Both stages have moved at a time so large that adding a hold does not change
                // it: the words agree with each other, and the next event is not after now.
                let (now, half) = (1e300_f64, 0.5_f64.to_bits());
                engine.prev_t = Some(now);
                engine.state.t = now;
                let latched = [2, now.to_bits(), half, half, 1, 1, 1].repeat(2);
                engine.state.words.copy_from_slice(&latched);
            },
            |error| {
                matches!(state(error), EngineStateError::InvalidBlockState { detail, .. }
                    if detail.contains("positive hold"))
            },
        ),
        (
            "a skipped total",
            CONTROLLER,
            |engine| engine.skipped = 900.0,
            |error| {
                matches!(state(error), EngineStateError::InvalidBlockState { detail, .. }
                    if detail.contains("skipped total"))
            },
        ),
        (
            "a staged edit",
            CONTROLLER,
            |engine| {
                engine.halt().unwrap();
                engine.params_dirty = true;
            },
            |error| matches!(state(error), EngineStateError::PendingParameterEdits),
        ),
    ];
    for mode in MODES {
        let (mut kept, snapshot) = recovery_point(mode);
        let before = contents(&kept);
        assert!(matches!(
            Engine::with_execution_mode(mode).checkpoint_into(&mut kept),
            Err(OcError::State {
                source: EngineStateError::NoLoadedModel
            })
        ));
        assert_eq!(contents(&kept), before);
        for (name, document, spoil, refusal) in cases {
            let mut engine = load(mode, document);
            run(&mut engine, 0..1);
            spoil(&mut engine);
            let error = engine.checkpoint_into(&mut kept).expect_err(name);
            assert!(refusal(&error), "{name}: {error:?}");
            assert_eq!(contents(&kept), before, "{name}");
            // The call that allocates its own buffers, and the one that encodes, refuse alike.
            for other in [
                engine.checkpoint().map(drop),
                engine.state_snapshot().map(drop),
            ] {
                let other = other.expect_err(name);
                assert_eq!(format!("{other:?}"), format!("{error:?}"), "{name}");
            }
        }
        // It is still a recovery point, both ways.
        assert_eq!(kept.to_snapshot().unwrap().as_bytes(), snapshot);
        let mut recovered = load(mode, LOOP);
        recovered.restore_checkpoint(&kept).unwrap();
        assert_eq!(bytes(&recovered), snapshot);
    }
}

/// Two frames of a program whose manifest passes the cap, by a text parameter no manifest can hold,
/// and a new engine whose text has the same length and ends in `last`, where this one ends in `x`.
///
/// Setting such a text takes seconds in debug codegen, so each test below sets these two only and
/// takes one execution mode (issue #1464).
fn past_the_cap(mode: ExecutionMode, last: &str) -> [Engine; 2] {
    let cap = crate::state::MAX_SNAPSHOT_BYTES as usize;
    let seed = seed(mode, ASSERTION);
    let [mut source, other] = ["x", last].map(|last| {
        let text = format!("{}{last}", "x".repeat(cap + 1));
        let mut engine = seed.fresh_engine().unwrap();
        lengthen_message(&mut engine, &text);
        engine
    });
    run(&mut source, 0..2);
    [source, other]
}

/// A capture of `source` into a checkpoint that held another program's state.
fn captured_over_another(mode: ExecutionMode, source: &Engine) -> EngineCheckpoint {
    let (mut kept, _) = recovery_point(mode);
    source.checkpoint_into(&mut kept).unwrap();
    assert_eq!(kept.to_snapshot().unwrap().as_bytes(), bytes(source));
    kept
}

/// The program keeps an identity and every capture works, into a kept checkpoint too. Before
/// snapshots dropped the names, each of these calls refused. Only the manifest does now.
fn assert_a_program_past_the_cap_captures_encodes_and_restores(mode: ExecutionMode) {
    let [mut source, mut same] = past_the_cap(mode, "x");
    let _ = captured_over_another(mode, &source);
    assert_continues("the same text", &mut source, &mut same);
    assert!(matches!(
        source.program_manifest(),
        Err(OcError::State {
            source: EngineStateError::SnapshotTooLarge { .. }
        })
    ));
}

/// Two programs whose texts differ in the last byte, past the cap, are two programs.
fn assert_a_difference_past_the_cap_refuses_a_checkpoint(mode: ExecutionMode) {
    let [source, mut other] = past_the_cap(mode, "y");
    let kept = captured_over_another(mode, &source);
    let before = bytes(&other);
    assert!(matches!(
        other.restore_checkpoint(&kept),
        Err(OcError::State {
            source: EngineStateError::ProgramMismatch { .. }
        })
    ));
    assert_eq!(bytes(&other), before);
}

#[test]
fn a_reference_program_whose_manifest_passes_the_cap_captures_encodes_and_restores() {
    assert_a_program_past_the_cap_captures_encodes_and_restores(ExecutionMode::Reference);
}

#[test]
fn a_checked_program_whose_manifest_passes_the_cap_captures_encodes_and_restores() {
    assert_a_program_past_the_cap_captures_encodes_and_restores(ExecutionMode::Checked);
}

#[test]
fn a_reference_program_that_differs_past_the_cap_refuses_the_checkpoint() {
    assert_a_difference_past_the_cap_refuses_a_checkpoint(ExecutionMode::Reference);
}

#[test]
fn a_checked_program_that_differs_past_the_cap_refuses_the_checkpoint() {
    assert_a_difference_past_the_cap_refuses_a_checkpoint(ExecutionMode::Checked);
}

/// Set the text parameter of the assertion document's block, the one way a loaded program's
/// manifest can pass the cap.
fn lengthen_message(engine: &mut Engine, text: &str) {
    let parameters = engine.params().to_vec();
    let path = parameters
        .iter()
        .find(|(_, value, _)| matches!(value, Value::String(_)))
        .map(|(path, ..)| path.clone())
        .unwrap();
    tune(engine, &path, Value::String(Arc::from(text)));
}

/// The same program with its connectors in another dense order, and its blocks too when `blocks`.
/// The order of declarations, which the schedule breaks its ties by, stays.
///
/// The connectors rotate by one. A reversal is its own inverse, so it would not tell a map between
/// the two orders from the same map applied the wrong way round.
fn renumbered(model: &ModelGraph, blocks: bool) -> ModelGraph {
    let mut model = model.clone();
    let count = u32::try_from(model.connectors.len()).unwrap();
    assert!(count > 2, "a rotation of two is its own inverse");
    let moved = |id: &mut ConnectorId| id.0 = (id.0 + 1) % count;
    model.connectors.rotate_right(1);
    for connector in &mut model.connectors {
        moved(&mut connector.id);
    }
    for block in &mut model.blocks {
        block.inputs.iter_mut().for_each(moved);
        block.outputs.iter_mut().for_each(moved);
    }
    for connection in &mut model.connections {
        moved(&mut connection.from);
        moved(&mut connection.to);
    }
    model.external_inputs.iter_mut().for_each(moved);
    for output in &mut model.boundary_outputs {
        moved(&mut output.source);
    }
    for endpoint in model.signals.iter_mut().flatten() {
        endpoint.connector.iter_mut().for_each(moved);
    }
    if blocks {
        let last = u32::try_from(model.blocks.len()).unwrap() - 1;
        model.blocks.reverse();
        for block in &mut model.blocks {
            block.id.0 = last - block.id.0;
        }
        for connector in &mut model.connectors {
            connector.block.0 = last - connector.block.0;
        }
    }
    model
}

/// An engine that loaded [`renumbered`] in place of the document.
fn load_renumbered(mode: ExecutionMode, source: &Engine, blocks: bool) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let model = renumbered(&source.model, blocks);
    engine
        .build_model_in_memory(model, Some(source.model_id.as_str()))
        .unwrap();
    engine
}

/// Restore `from`'s state into `to`, then hold both to the same run, bit for bit.
fn assert_continues(context: &str, from: &mut Engine, to: &mut Engine) {
    let checkpoint = from.checkpoint().unwrap();
    to.restore_checkpoint(&checkpoint)
        .unwrap_or_else(|error| panic!("{context}: {error}"));
    assert_eq!(bytes(to), bytes(from), "{context}");
    let start = from.prev_t.map_or(0, |time| time as u32 + 1);
    for time in start..start + 6 {
        let [ours, theirs] = [&mut *to, &mut *from]
            .map(|engine| advance_synthetic(engine, f64::from(time)).unwrap());
        for (ours, theirs) in ours.outputs().iter().zip(theirs.outputs()) {
            assert_eq!(ours.0, theirs.0, "{context}");
            assert!(ours.1.bit_eq(&theirs.1), "{context} {time}: {}", ours.0);
        }
        assert_eq!(bytes(to), bytes(from), "{context} {time}");
    }
}

#[test]
fn a_checkpoint_restores_into_every_engine_of_its_program_through_both_connector_orders() {
    for mode in MODES {
        for (name, document) in [
            ("loop", LOOP),
            ("stages", STAGES),
            ("controller", CONTROLLER),
        ] {
            let first = seed(mode, document);
            let mut source = first.fresh_engine().unwrap();
            run(&mut source, 0..4);
            let program = Arc::clone(source.program().unwrap());

            let mut sibling = first.fresh_engine().unwrap();
            assert!(Arc::ptr_eq(sibling.program().unwrap(), &program));
            assert_continues(&format!("{name}: a sibling"), &mut source, &mut sibling);

            let mut permuted = load_renumbered(mode, &source, false);
            assert_ne!(
                permuted.program().unwrap(),
                &program,
                "{name}: the dense order differs"
            );
            assert_ne!(
                permuted.model.connectors[0].iri, source.model.connectors[0].iri,
                "{name}"
            );
            for (kind, target) in [
                (
                    "of another seed",
                    &mut seed(mode, document).fresh_engine().unwrap(),
                ),
                ("loaded alone", &mut load(mode, document)),
                ("with another dense order", &mut permuted),
            ] {
                let context = format!("{name}: an engine {kind}");
                assert!(
                    !Arc::ptr_eq(target.program().unwrap(), &program),
                    "{context}"
                );
                assert_continues(&context, &mut source, target);
                assert_continues(&format!("{context}, back"), target, &mut source);
            }
        }
    }
}

/// A constant added up through a unit delay: six connectors, and every one is a Real.
fn sum_of_reals() -> ModelGraph {
    const REAL: ValueType = ValueType::Real;
    let mut model = Mb::new();
    let (_, _, constant) = model.block(
        "CDL.Reals.Sources.Constant",
        &[],
        &[REAL],
        vec![rp("k", 1.0)],
    );
    let (_, terms, sum) = model.block("CDL.Reals.Add", &[REAL, REAL], &[REAL], vec![]);
    let (_, now, before) = model.block(
        "CDL.Discrete.UnitDelay",
        &[REAL],
        &[REAL],
        vec![rp("samplePeriod", 1.0)],
    );
    model.connect(constant[0], terms[0]);
    model.connect(before[0], terms[1]);
    model.connect(sum[0], now[0]);
    model.finish()
}

#[test]
fn every_value_follows_its_connector_into_another_dense_order() {
    // Every connector is a Real and holds a number of its own, so that a value in a wrong place is
    // a wrong number and nothing refuses it for its type.
    for mode in MODES {
        let mut source = Engine::with_execution_mode(mode);
        source
            .build_model_in_memory(sum_of_reals(), Some("urn:test:sum"))
            .unwrap();
        run(&mut source, 0..2);
        let mut checkpoint = source.checkpoint().unwrap();
        for (dense, value) in checkpoint.values.iter_mut().enumerate() {
            assert!(matches!(value, Value::Real(_)), "{dense}: {value:?}");
            *value = Value::Real(dense as f64 + 0.5);
        }
        let mut target = load_renumbered(mode, &source, false);
        target.restore_checkpoint(&checkpoint).unwrap();
        for (dense, connector) in source.model.connectors.iter().enumerate() {
            let there = target.model.connectors.iter();
            let there = there
                .enumerate()
                .find_map(|(there, other)| (other.iri == connector.iri).then_some(there))
                .unwrap();
            assert_ne!(there, dense);
            let held = &target.state.values[there];
            assert!(
                held.bit_eq(&checkpoint.values[dense]),
                "{:?}: {held:?}",
                connector.iri
            );
        }
    }
}

/// The subject the comparison of the two exports names.
fn first_difference(from: &Engine, to: &Engine) -> String {
    let [from, to] = [from, to].map(|engine| engine.program_manifest().unwrap());
    match from.compare(&to) {
        Err(EngineStateError::IncompatibleExecution { subject, .. }) => subject,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_program_with_its_state_slots_elsewhere_refuses_the_checkpoint() {
    // The words are copied as they lie, so where each block's words lie is part of the identity.
    let mut source = load(ExecutionMode::Reference, STAGES);
    run(&mut source, 0..2);
    let checkpoint = source.checkpoint().unwrap();
    let mut target = load_renumbered(ExecutionMode::Reference, &source, true);
    let before = bytes(&target);
    assert!(matches!(
        target.restore_checkpoint(&checkpoint),
        Err(OcError::State {
            source: EngineStateError::ProgramMismatch { .. }
        })
    ));
    assert_eq!(bytes(&target), before);
    assert_eq!(first_difference(&source, &target), "state slots");
}

#[test]
fn children_of_one_seed_with_different_parameters_refuse_each_others_checkpoints() {
    for mode in MODES {
        let seed = seed(mode, LOOP);
        let mut engines = [None, Some(3.0), Some(4.0)].map(|gain| {
            let mut child = seed.fresh_engine().unwrap();
            if let Some(gain) = gain {
                tune(&mut child, GAIN, Value::Real(gain));
            }
            run(&mut child, 0..2);
            child
        });
        for from in 0..engines.len() {
            let checkpoint = engines[from].checkpoint().unwrap();
            for to in 0..engines.len() {
                // One schedule under all three: it proves nothing about their parameters.
                assert!(Arc::ptr_eq(&engines[from].schedule, &engines[to].schedule));
                let before = bytes(&engines[to]);
                let restored = engines[to].restore_checkpoint(&checkpoint);
                if from == to {
                    restored.unwrap();
                } else {
                    let [snapshot, target] =
                        [from, to].map(|index| engines[index].program().unwrap().identity);
                    assert!(
                        matches!(&restored,
                            Err(OcError::State { source: EngineStateError::ProgramMismatch {
                                snapshot: theirs, target: ours,
                            } }) if (theirs.identity, ours.identity) == (snapshot, target)),
                        "{from} into {to}: {restored:?}"
                    );
                    assert_eq!(
                        first_difference(&engines[from], &engines[to]),
                        "parameter http://example.org#MinLoop.con.k"
                    );
                }
                assert_eq!(bytes(&engines[to]), before, "{from} into {to}");
            }
        }
        // The same edit in another child is the same program, in another record.
        let mut twin = seed.fresh_engine().unwrap();
        tune(&mut twin, GAIN, Value::Real(3.0));
        let tuned = &mut engines[1];
        assert!(!Arc::ptr_eq(
            twin.program().unwrap(),
            tuned.program().unwrap()
        ));
        assert_continues("the same edit", tuned, &mut twin);
    }
}

#[test]
fn a_checkpoint_from_before_an_edited_resume_no_longer_restores_and_still_encodes() {
    for mode in MODES {
        let mut engine = load(mode, LOOP);
        run(&mut engine, 0..2);
        let mut kept = engine.checkpoint().unwrap();
        let snapshot = bytes(&engine);
        tune(&mut engine, GAIN, Value::Real(3.0));
        assert!(matches!(
            engine.restore_checkpoint(&kept),
            Err(OcError::State {
                source: EngineStateError::ProgramMismatch { .. }
            })
        ));
        assert_eq!(kept.to_snapshot().unwrap().as_bytes(), snapshot);
        // The next capture into it belongs to the edited program.
        engine.checkpoint_into(&mut kept).unwrap();
        assert!(Arc::ptr_eq(&kept.program, engine.program().unwrap()));
        engine.restore_checkpoint(&kept).unwrap();
        assert_eq!(kept.to_snapshot().unwrap().as_bytes(), bytes(&engine));
    }
}

#[test]
fn a_checkpoint_keeps_no_engine_graph_or_schedule_alive() {
    for mode in MODES {
        let mut engine = load(mode, CONTROLLER);
        run(&mut engine, 0..1);
        let graph = Arc::as_ptr(&engine.model);
        let checkpoint = engine.checkpoint().unwrap();
        // Nothing shares the graph with the engine, so a resume still edits it in place.
        const GAIN: &str = "http://example.org#g36.source.cooling_only_controller.dam.conPID.k";
        tune(&mut engine, GAIN, Value::Real(0.25));
        assert_eq!(Arc::as_ptr(&engine.model), graph);

        let model = Arc::downgrade(&engine.model);
        let schedule = Arc::downgrade(&engine.schedule);
        let io = Arc::downgrade(&engine.io);
        drop(engine);
        assert_eq!(
            (
                model.strong_count(),
                schedule.strong_count(),
                io.strong_count()
            ),
            (0, 0, 0)
        );
        checkpoint.to_snapshot().unwrap();
        assert_eq!(Arc::strong_count(&checkpoint.program), 1);
    }
}

#[test]
fn a_clone_owns_its_buffers_and_shares_the_record() {
    let mut engine = load(ExecutionMode::Reference, LOOP);
    run(&mut engine, 0..2);
    let mut kept = engine.checkpoint().unwrap();
    let copy = kept.clone();
    let before = contents(&copy);
    assert!(Arc::ptr_eq(&copy.program, &kept.program));
    assert_ne!(copy.words.as_ptr(), kept.words.as_ptr());
    assert_ne!(copy.values.as_ptr(), kept.values.as_ptr());
    run(&mut engine, 2..4);
    engine.checkpoint_into(&mut kept).unwrap();
    assert_eq!(contents(&copy), before);
    assert_ne!(contents(&kept), before);
}

#[test]
fn buffers_grow_to_a_larger_program_and_never_shrink() {
    let mut small = load(ExecutionMode::Reference, LOOP);
    let mut large = load(ExecutionMode::Reference, CONTROLLER);
    run(&mut small, 0..1);
    run(&mut large, 0..1);
    let room = |c: &EngineCheckpoint| (c.values.capacity(), c.words.capacity());
    let sizes = |e: &Engine| (e.state.values.len(), e.state.words.len());
    let mut kept = small.checkpoint().unwrap();
    assert_eq!(room(&kept), sizes(&small), "no more room than the program");
    large.checkpoint_into(&mut kept).unwrap();
    assert_eq!(room(&kept), sizes(&large));
    small.checkpoint_into(&mut kept).unwrap();
    assert_eq!(room(&kept), sizes(&large));
    assert_eq!((kept.values.len(), kept.words.len()), sizes(&small));
    assert_eq!(kept.to_snapshot().unwrap().as_bytes(), bytes(&small));
    assert_eq!(kept.snapshot_len(), small.state_snapshot_len().unwrap());
}

/// The median time of `per` calls of `work`, over nine batches, in nanoseconds.
fn nanoseconds(per: u32, mut work: impl FnMut()) -> f64 {
    let mut batches = [0.0; 9].map(|_: f64| {
        let start = Instant::now();
        (0..per).for_each(|_| work());
        start.elapsed().as_nanos() as f64 / f64::from(per)
    });
    batches.sort_by(f64::total_cmp);
    batches[batches.len() / 2]
}

/// The figures of `docs/benchmarks.md`. Nothing here depends on elapsed time.
#[test]
#[allow(
    clippy::print_stdout,
    reason = "reports the copy with and without validation"
)]
fn report_capture_time_with_and_without_validation_without_a_threshold() {
    let window = |delta: f64| {
        let parameters = oce_model::ParamTable {
            values: vec![(Arc::from("delta"), Value::Real(delta))],
        };
        crate::tests::state_family_tests::model("CDL.Reals.MovingAverage", parameters)
    };
    let mut day = Engine::new();
    day.build_model_in_memory(window(86_400.0), None).unwrap();
    let mut short = Engine::new();
    short.build_model_in_memory(window(300.0), None).unwrap();
    // A frame a second fills the day's window only in the release build that is reported.
    let filled = if cfg!(debug_assertions) {
        1_000
    } else {
        90_000
    };
    for (name, mut engine, frames) in [
        ("loop", load(ExecutionMode::Checked, LOOP), 4),
        ("controller", load(ExecutionMode::Checked, CONTROLLER), 4),
        ("window 300 s", short, 400),
        ("window 1 day", day, filled),
    ] {
        run(&mut engine, 0..frames);
        let mut kept = engine.checkpoint().unwrap();
        let program = Arc::clone(engine.program().unwrap());
        let per = if engine.state.words.len() > 10_000 {
            20
        } else {
            500
        };
        let copied = nanoseconds(per, || black_box(&mut kept).overwrite(&engine, &program));
        let captured = nanoseconds(per, || {
            engine.checkpoint_into(black_box(&mut kept)).unwrap()
        });
        println!(
            "capture {name}: connectors={} words={} debug_assertions={} copy={copied:.0}ns \
             validated={captured:.0}ns",
            engine.state.values.len(),
            engine.state.words.len(),
            cfg!(debug_assertions),
        );
    }
}
