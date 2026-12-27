//! Fault controls for every actual precommit stage, and an instrumented evaluator boundary.
//! Private time/sequence injection reaches states unavailable through the opaque public plan.
//! There is no invented fallible postcommit stage. State bytes are preservation controls, not oracles.

use super::*;
use crate::ExecutionMode;
use std::sync::atomic::{AtomicUsize, Ordering};

const DELAY: &[u8] = include_bytes!("../tests/fixtures/frame_delay.jsonld");

#[test]
fn stage_clock_is_rechecked_before_input_sequence_or_any_write() {
    // Public preparation already refuses this timestamp. Inject it into a
    // valid plan to reach the independent execute-time check. Only the
    // second Stage loses its hold, so the first must not run either.
    let doc = include_str!("../../../tests/fixtures/determinism/stage_holds.jsonld")
        .replace("\"0.3\"", "\"2.0\"")
        .replace("\"0.35\"", "\"1.0\"");
    let t = 9_007_199_254_740_992.0;
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        for advanced in [false, true] {
            let mut engine = Engine::with_execution_mode(mode);
            let _ = engine.load_cxf(doc.as_bytes()).unwrap();
            let slots = engine.frame_slots().unwrap();
            let key = "http://example.org#stage_holds.u";
            if advanced {
                engine
                    .execute_slots(&slots, t - 2.0, &[Value::Real(0.0)])
                    .unwrap();
            }
            let make = |e: &Engine| {
                let mut plan = e
                    .prepare_frame(t + 2.0, &[(key, Value::Real(0.8))])
                    .unwrap();
                plan.time = t;
                plan
            };
            let mut stale = make(&engine);
            stale.generation = Arc::default();
            assert!(matches!(
                engine.execute_frame(stale),
                Err(OcError::StalePreparedFrame)
            ));
            let plan = make(&engine);
            engine.frame_tainted = true;
            assert_tainted(engine.execute_frame(plan));
            engine.frame_tainted = false;
            let seq = engine.accepted_frame_sequence;
            for exhausted in [false, true] {
                let mut plan = make(&engine);
                if exhausted {
                    engine.accepted_frame_sequence = u64::MAX;
                    plan.inputs[0].1 = Value::Real(f64::NAN);
                }
                let before = image(&engine);
                assert!(
                    matches!(engine.execute_frame(plan),Err(OcError::ModelTimeUnrepresentable { now }) if now == t)
                );
                assert_eq!(image(&engine), before);
                assert!(
                    matches!(engine.execute_slots(&slots,t,&[Value::Real(0.8)]),Err(OcError::ModelTimeUnrepresentable { now }) if now == t)
                );
                assert_eq!(image(&engine), before);
                assert!(!engine.frame_tainted);
            }
            engine.accepted_frame_sequence = seq;
            let retry = engine
                .prepare_frame(t + 2.0, &[(key, Value::Real(0.8))])
                .unwrap();
            let done = engine.execute_frame(retry).unwrap();
            assert_eq!(done.sequence(), seq + 1);
            assert!(
                done.outputs()
                    .iter()
                    .all(|(_, y)| y.bit_eq(&Value::Integer(if advanced { 2 } else { 0 })))
            );
        }
    }
}

fn loaded() -> Engine {
    loaded_in(crate::ExecutionMode::default())
}

fn loaded_in(mode: crate::ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(DELAY).unwrap();
    engine
}

fn plan(engine: &Engine, time: f64) -> PreparedInputFrame {
    engine
        .prepare_frame(
            time,
            &[
                ("urn:frame:a", Value::Real(-0.0)),
                ("urn:frame:b", Value::Real(2.0)),
            ],
        )
        .unwrap()
}

fn bits(values: impl Iterator<Item = Value>) -> Vec<crate::state::WireValue> {
    values
        .map(|value| crate::state::WireValue::from_value(&value).unwrap())
        .collect()
}

fn image(engine: &Engine) -> String {
    let checkpoint = engine
        .checkpoint()
        .map(|c| c.to_snapshot().unwrap().into_bytes())
        .map_err(|e| e.to_string());
    let snapshot = engine
        .state_snapshot()
        .map(|s| s.into_bytes())
        .map_err(|e| e.to_string());
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{}|{:?}|{}|{}|{}|{:?}|{:?}",
        bits(engine.state.values.iter().cloned()),
        engine.state.words,
        bits(engine.state.scratch.iter().cloned()),
        engine.state.slots,
        engine.state.slot_of,
        engine.state.t.to_bits(),
        engine.prev_t.map(f64::to_bits),
        engine.durable_restore_ready,
        engine.accepted_frame_sequence,
        engine.params_dirty,
        checkpoint,
        snapshot
    )
}

#[test]
fn each_preflight_refusal_preserves_every_execution_bit_and_sequence() {
    for advanced in [false, true] {
        for cause in PREFLIGHT_CAUSES {
            let mut engine = loaded();
            let retained = if advanced {
                let plan = plan(&engine, 4.0);
                Some(engine.execute_frame(plan).unwrap())
            } else {
                None
            };
            let mut frame = plan(&engine, 4.0);
            inject(cause, &mut engine, &mut frame);
            let before = image(&engine);
            let retained_before = format!("{retained:?}");
            let error = engine.execute_frame(frame).unwrap_err();
            assert!(refused_for(cause, &error), "{cause}: {error:?}");
            assert_eq!(image(&engine), before, "{cause}");
            assert_eq!(format!("{retained:?}"), retained_before);
        }
    }
}

const PREFLIGHT_CAUSES: [&str; 11] = [
    "unloaded",
    "dirty",
    "stale",
    "nan",
    "infinity",
    "negative-infinity",
    "regression",
    "range",
    "step",
    "unrepresentable",
    "sequence",
];

/// Put `engine`/`frame` into the state that makes execution refuse for `cause`.
fn inject(cause: &str, engine: &mut Engine, frame: &mut PreparedInputFrame) {
    match cause {
        "unloaded" => engine.loaded = false,
        "dirty" => {
            engine.halt().unwrap();
            engine
                .set_param("urn:frame:delay.samplePeriod", Value::Real(2.0))
                .unwrap();
        }
        "stale" => frame.generation = Arc::default(),
        "nan" => frame.time = f64::NAN,
        "infinity" => frame.time = f64::INFINITY,
        "negative-infinity" => frame.time = f64::NEG_INFINITY,
        "regression" => {
            engine.prev_t = Some(5.0);
            engine.state.t = 5.0;
        }
        "range" => frame.time = f64::MAX,
        "step" => {
            // Only a restored clock beyond the magnitude limit can still overflow.
            engine.prev_t = Some(-f64::MAX);
            engine.state.t = -f64::MAX;
            frame.time = crate::MAX_FRAME_TIME_MAGNITUDE;
        }
        // In range, but 1e305 * 1e6 overflows the sampled clock's rounding even fresh.
        "unrepresentable" => frame.time = 1.0e305,
        "sequence" => engine.accepted_frame_sequence = u64::MAX,
        _ => unreachable!(),
    }
}

/// The typed error execution must return first for `cause`.
fn refused_for(cause: &str, error: &OcError) -> bool {
    match cause {
        "unloaded" => matches!(
            error,
            OcError::State {
                source: EngineStateError::NoLoadedModel
            }
        ),
        "dirty" => matches!(
            error,
            OcError::State {
                source: EngineStateError::PendingParameterEdits
            }
        ),
        "stale" => matches!(error, OcError::StalePreparedFrame),
        "nan" | "infinity" | "negative-infinity" => matches!(error, OcError::NonFiniteTime { .. }),
        "regression" => matches!(error, OcError::TimeRegression { .. }),
        "range" => matches!(error, OcError::TimeOutOfRange { now, .. } if *now == f64::MAX),
        "step" => matches!(
            error,
            OcError::NonFiniteTimeStep { now, prev }
                if *now == crate::MAX_FRAME_TIME_MAGNITUDE && *prev == -f64::MAX
        ),
        "unrepresentable" => matches!(error, OcError::ModelTimeUnrepresentable { .. }),
        "sequence" => matches!(error, OcError::FrameSequenceExhausted),
        _ => unreachable!(),
    }
}

#[test]
fn the_non_finite_recheck_follows_every_time_and_incarnation_cause_and_precedes_exhaustion() {
    // A plan carrying a non-finite Real (injected privately: the public path would need an Admit
    // preparation and a switch), executed under Refuse. Every readiness, incarnation and time
    // cause still wins; only sequence exhaustion yields to `InputNonFinite`.
    for cause in PREFLIGHT_CAUSES {
        for bits in [0x7ff8_0000_0000_0000_u64, 0xfff0_0000_0000_0000] {
            let mut engine = loaded();
            let mut frame = plan(&engine, 4.0);
            frame.inputs[1].1 = Value::Real(f64::from_bits(bits));
            inject(cause, &mut engine, &mut frame);
            engine.set_non_finite_input_policy(crate::NonFiniteInputPolicy::Refuse);
            let before = image(&engine);
            let error = engine.execute_frame(frame).unwrap_err();
            if cause == "sequence" {
                assert!(
                    matches!(&error, OcError::InputNonFinite { path } if path == "urn:frame:b"),
                    "{cause} {bits:#018x}: {error:?}"
                );
            } else {
                assert!(
                    refused_for(cause, &error),
                    "{cause} {bits:#018x}: {error:?}"
                );
            }
            assert_eq!(image(&engine), before, "{cause}");
        }
    }
}

#[test]
fn final_sequence_is_accepted_once_then_never_wraps_or_rewinds() {
    let mut engine = loaded();
    let checkpoint = engine.checkpoint().unwrap();
    engine.accepted_frame_sequence = u64::MAX - 1;
    let frame = plan(&engine, 0.0);
    assert_eq!(engine.execute_frame(frame).unwrap().sequence(), u64::MAX);
    engine.restore_checkpoint(&checkpoint).unwrap();
    let _ = engine.load_cxf(DELAY).unwrap();
    let frame = plan(&engine, 0.0);
    let before = image(&engine);
    assert!(matches!(
        engine.execute_frame(frame),
        Err(OcError::FrameSequenceExhausted)
    ));
    assert_eq!(image(&engine), before);
}

struct CountedBlock {
    inner: Box<dyn oce_blocks::Block>,
    emits: Arc<AtomicUsize>,
    updates: Arc<AtomicUsize>,
}

impl oce_blocks::Block for CountedBlock {
    fn signature(&self) -> &'static oce_blocks::BlockSignature {
        self.inner.signature()
    }
    fn kind(&self) -> oce_blocks::BlockKind {
        self.inner.kind()
    }
    fn feeds_through(&self, input: usize, output: usize) -> bool {
        self.inner.feeds_through(input, output)
    }
    fn advance_state(&self, ctx: &oce_blocks::Ctx<'_>, words: &mut [u64]) {
        self.inner.advance_state(ctx, words);
    }
    fn emit_from_state(
        &self,
        ctx: &oce_blocks::Ctx<'_>,
        inputs: &[Value],
        words: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        self.emits.fetch_add(1, Ordering::SeqCst);
        self.inner.emit_from_state(ctx, inputs, words, emit);
    }
    fn update_state(&self, ctx: &oce_blocks::Ctx<'_>, inputs: &[Value], words: &mut [u64]) {
        self.updates.fetch_add(1, Ordering::SeqCst);
        self.inner.update_state(ctx, inputs, words);
    }
    fn commit_state(&self, ctx: &oce_blocks::Ctx<'_>, inputs: &[Value], words: &mut [u64]) {
        self.inner.commit_state(ctx, inputs, words);
    }
}

#[test]
fn reference_transition_emits_and_updates_once_in_the_original_arenas() {
    let mut engine = loaded_in(crate::ExecutionMode::Reference);
    let index = engine.state.slots[0].block.0 as usize;
    let emits = Arc::new(AtomicUsize::new(0));
    let updates = Arc::new(AtomicUsize::new(0));
    let inner = engine.blocks.remove(index);
    engine.blocks.insert(
        index,
        Box::new(CountedBlock {
            inner,
            emits: emits.clone(),
            updates: updates.clone(),
        }),
    );
    let words = engine.state.words.as_ptr();
    let values = engine.state.values.as_ptr();
    for expected in 1..=3 {
        let frame = plan(&engine, 0.0);
        engine.execute_frame(frame).unwrap();
        assert_eq!(emits.load(Ordering::SeqCst), expected);
        assert_eq!(
            updates.load(Ordering::SeqCst),
            expected,
            "also detects idempotent double state updates"
        );
        assert_eq!(engine.state.words.as_ptr(), words);
        assert_eq!(engine.state.values.as_ptr(), values);
        assert_eq!(engine.state.t.to_bits(), 0);
        assert_eq!(engine.prev_t.map(f64::to_bits), Some(0));
    }
}

#[test]
fn loaded_empty_executable_commits_without_allocations_or_outputs() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(oce_model::ModelGraph::new(), None)
        .unwrap();
    let frame = engine.prepare_frame(-0.0, &[]).unwrap();
    let census = allocation_counter::measure(|| {
        let result = engine.execute_frame(frame).unwrap();
        assert_eq!(result.sequence(), 1);
        assert_eq!(result.time().to_bits(), (-0.0_f64).to_bits());
        assert!(result.outputs().is_empty());
        assert!(result.diagnostics().is_empty());
    });
    assert_eq!(census.count_total, 0);
    assert!(!engine.durable_restore_ready);
}

/// Only installed for one call. Write an unmistakable partial state word in the update pass, after
/// staging and output emission, and unwind instead of returning to the driver's commit.
struct InterruptedUpdate(&'static oce_blocks::BlockSignature);

impl oce_blocks::Block for InterruptedUpdate {
    fn signature(&self) -> &'static oce_blocks::BlockSignature {
        self.0
    }
    fn kind(&self) -> oce_blocks::BlockKind {
        oce_blocks::BlockKind::Stateful
    }
    fn feeds_through(&self, _: usize, _: usize) -> bool {
        false
    }
    fn emit_from_state(
        &self,
        _: &oce_blocks::Ctx<'_>,
        _: &[Value],
        _: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Real(-17.5));
    }
    fn update_state(&self, _: &oce_blocks::Ctx<'_>, _: &[Value], words: &mut [u64]) {
        words[0] = u64::MAX;
        panic!("interrupted update");
    }
}

fn interrupt(engine: &mut Engine, slots: &crate::FrameSlots, use_slots: bool) {
    let frame = plan(engine, 1.0);
    let slot = engine.state.slots[0];
    let accepted_word = engine.state.words[slot.offset];
    let block = &mut engine.blocks[slot.block.0 as usize];
    let fault = InterruptedUpdate(block.signature());
    let original = std::mem::replace(block, Box::new(fault));
    // Engine is not UnwindSafe. AssertUnwindSafe is confined to this injected failure: the test
    // deliberately retains the damaged engine and verifies refusal before attempting recovery.
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if use_slots {
            engine
                .execute_slots(slots, 1.0, &[Value::Real(-0.0), Value::Real(2.0)])
                .unwrap();
        } else {
            engine.execute_frame(frame).unwrap();
        }
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"interrupted update"));
    engine.blocks[slot.block.0 as usize] = original;
    if engine.execution_mode() == crate::ExecutionMode::Reference {
        assert_eq!(engine.state.words[slot.offset], u64::MAX);
    } else {
        assert_eq!(engine.state.words[slot.offset], accepted_word);
    }
}

#[track_caller]
fn assert_tainted<T>(result: Result<T, OcError>) {
    assert!(matches!(
        result,
        Err(OcError::State {
            source: EngineStateError::FrameTainted
        })
    ));
}

#[test]
fn interrupted_frame_refuses_frames_and_capture_until_complete_recovery() {
    const OUTPUT: &str = "urn:frame:y";
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut control = loaded_in(mode);
        let seed = control.get_output(OUTPUT).unwrap();
        let healthy_frame = plan(&control, 2.0);
        let expected = control.execute_frame(healthy_frame).unwrap();
        let expected_bytes = control.state_snapshot().unwrap().into_bytes();
        for recovery in ["checkpoint", "durable", "reload"] {
            let mut engine = loaded_in(mode);
            let checkpoint = engine.checkpoint().unwrap();
            let snapshot = engine.state_snapshot().unwrap();
            let slots = engine.frame_slots().unwrap();
            let retained = plan(&engine, 2.0);
            interrupt(&mut engine, &slots, recovery == "durable");
            assert_eq!(engine.last_frame_time(), None);
            assert_eq!(engine.accepted_frame_sequence, 0);
            assert_tainted(engine.prepare_frame(f64::NAN, &[]));
            assert_tainted(engine.execute_frame(retained));
            assert_tainted(engine.execute_slots(&slots, f64::NAN, &[]));
            assert_tainted(engine.get_output(OUTPUT));
            assert_tainted(engine.get_output("unknown"));
            assert_tainted(engine.watch(&[OUTPUT]));
            assert_tainted(engine.watch(&["unknown"]));
            assert_tainted(engine.watch(&[]));
            assert_tainted(engine.checkpoint());
            assert_tainted(engine.state_snapshot());

            assert!(engine.load_cxf(b"invalid").is_err());
            let mut other = Engine::with_execution_mode(mode);
            let _ = other
                .load_cxf(include_bytes!("../tests/fixtures/assertion_model.jsonld"))
                .unwrap();
            assert!(
                engine
                    .restore_checkpoint(&other.checkpoint().unwrap())
                    .is_err()
            );
            engine.halt().unwrap();
            let _ = engine.resume().unwrap();
            assert_tainted(engine.prepare_frame(2.0, &[]));
            match recovery {
                "checkpoint" => engine.restore_checkpoint(&checkpoint).unwrap(),
                "durable" => engine.restore_state(&snapshot).unwrap(),
                "reload" => {
                    let _ = engine.load_cxf(DELAY).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(engine.get_output(OUTPUT).unwrap().bit_eq(&seed));
            let watched = engine.watch(&[OUTPUT]).unwrap();
            assert!(matches!(&watched[..], [(key, value)] if key == OUTPUT && value.bit_eq(&seed)));
            let frame = plan(&engine, 2.0);
            let actual = engine.execute_frame(frame).unwrap();
            assert_eq!(actual.sequence(), expected.sequence());
            assert_eq!(actual.time().to_bits(), expected.time().to_bits());
            assert_eq!(
                bits(actual.outputs().iter().map(|(_, v)| v.clone())),
                bits(expected.outputs().iter().map(|(_, v)| v.clone()))
            );
            assert_eq!(
                engine.state_snapshot().unwrap().into_bytes(),
                expected_bytes
            );
        }
    }
}

#[test]
fn failed_durable_restore_and_dirty_resume_preserve_taint() {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = loaded_in(mode);
        let snapshot = engine.state_snapshot().unwrap();
        let seed = engine.verification_words().to_vec();
        let frame = plan(&engine, 0.0);
        assert_eq!(engine.execute_frame(frame).unwrap().sequence(), 1);
        let accepted = engine.verification_words().to_vec();
        assert_ne!(accepted, seed);
        let slots = engine.frame_slots().unwrap();
        interrupt(&mut engine, &slots, false);
        assert!(matches!(
            engine.restore_state(&snapshot),
            Err(OcError::State {
                source: EngineStateError::DurableTargetAdvanced
            })
        ));
        assert_tainted(engine.get_output("urn:frame:y"));
        assert_tainted(engine.checkpoint());

        engine.halt().unwrap();
        engine
            .set_param("urn:frame:delay.samplePeriod", Value::Real(2.0))
            .unwrap();
        match mode {
            ExecutionMode::Reference => {
                assert_eq!(
                    engine.verification_words()[engine.state.slots[0].offset],
                    u64::MAX
                )
            }
            ExecutionMode::Checked => assert_eq!(engine.verification_words(), accepted),
        }
        let _ = engine.resume().unwrap();
        assert_eq!(engine.verification_words(), seed);
        assert_tainted(engine.prepare_frame(2.0, &[]));
        assert_tainted(engine.watch(&["urn:frame:y"]));
    }
}

#[test]
fn reference_raw_inspection_views_expose_partial_writes_after_an_unwind() {
    use oce_graph::blob::{Executable, decode};

    let mut engine = loaded_in(crate::ExecutionMode::Reference);
    let blob = engine.compile_blob().unwrap();
    let slots = engine.frame_slots().unwrap();
    interrupt(&mut engine, &slots, false);
    assert_eq!(
        engine.verification_words()[engine.state.slots[0].offset],
        u64::MAX
    );

    let mut decoded = decode(&blob.bytes).unwrap();
    let slot = decoded.state.slots[0];
    let block = &mut decoded.blocks[slot.block.0 as usize];
    *block = Box::new(InterruptedUpdate(block.signature()));
    let mut exec = Executable::from_decoded(decoded);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        exec.execute_frame(
            1.0,
            &[Value::Real(-0.0), Value::Real(2.0)],
            &oce_blocks::NoopDiagnostics,
        )
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"interrupted update"));
    assert!(exec.output(0).unwrap().bit_eq(&Value::Real(-17.5)));
    let mut outputs = exec.output_values();
    assert_eq!(outputs.len(), 1);
    assert!(outputs.next().unwrap().bit_eq(&Value::Real(-17.5)));
    assert_eq!(exec.state_words()[slot.offset], u64::MAX);
    assert_eq!(exec.decoded().state.t.to_bits(), 1.0_f64.to_bits());
    assert_eq!(exec.time(), None);
}

#[path = "warning_delivery_tests.rs"]
mod warning_delivery;

#[test]
fn blob_warning_unwind_requires_a_fresh_executable() {
    use oce_graph::blob::{Executable, StateWordsRefusal};
    struct InterruptedWarning;
    impl oce_blocks::Diagnostics for InterruptedWarning {
        fn warn(&self, _: &str, _: u32, _: oce_blocks::RuntimeWarningCode, _: &str, _: f64) {
            panic!("interrupted warning");
        }
    }
    let mut engine = Engine::new();
    let _ = engine
        .load_cxf(include_bytes!("../tests/fixtures/assertion_model.jsonld"))
        .unwrap();
    let blob = engine.compile_blob().unwrap();
    let mut exec = Executable::from_blob(&blob.bytes).unwrap();
    let input = [Value::Boolean(false)];
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        exec.execute_frame(1.0, &input, &InterruptedWarning)
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"interrupted warning"));
    assert_eq!(exec.sequence(), 0);
    assert_eq!(exec.time(), None);
    assert_eq!(
        exec.restore_state_words(&[]),
        Err(StateWordsRefusal::FrameTainted)
    );
    assert_eq!(
        exec.execute_frame(1.0, &input, &oce_blocks::NoopDiagnostics),
        Err(FrameRefusal::FrameTainted)
    );
    let mut fresh = Executable::from_blob(&blob.bytes).unwrap();
    assert_eq!(
        fresh.execute_frame(1.0, &input, &oce_blocks::NoopDiagnostics),
        Ok(1)
    );
}

#[test]
fn retained_context_is_private_and_survives_replacement_without_rebinding() {
    let mut engine = loaded();
    let prepared = plan(&engine, 0.0);
    let result = engine.execute_frame(prepared).unwrap();
    assert!(Arc::ptr_eq(&result.generation, &engine.frame_generation));
    let cloned = result.clone();
    assert!(Arc::ptr_eq(&result.generation, &cloned.generation));
    let debug = format!("{result:?}");
    assert!(!debug.contains("generation"));
    let _ = engine.load_cxf(DELAY).unwrap();
    assert!(!Arc::ptr_eq(&result.generation, &engine.frame_generation));
    assert_eq!(format!("{result:?}"), debug);
}
