//! `resume` re-validates the frozen schedule against the blocks it re-instantiates (issue #791).
//!
//! `set_param` refuses every edit known to change which inputs a block reads when it fires (a
//! `Structural` rule, or the schedule-shape guard of issue #768). The guard here is for an edit
//! neither knows about: each test reaches it either through a block whose feedthrough follows a
//! parameter no check knows about (a test-only wrapper of `CDL.Discrete.UnitDelay`, installed
//! through `engine::test_constructor` on the load and on `resume` alike), or by staging the edit
//! past `set_param` (`Engine::stage_unchecked`), which stands for the schedule-shape guard being
//! absent. A refusal is `ParamStructural`, and the engine stays halted, unchanged and usable.
//!
//! The engine has two load paths, a CXF document and a hand-built graph, and both are exercised.
//! A compiled-schedule blob is never edited (`oce_graph::blob::Executable` has no parameter
//! table), so its decoder's own emit-before check is the only one it needs.

use std::cell::Cell;

use oce_blocks::{
    Block, BlockKind, BlockSignature, Ctx, EventInputRole, EventSignal, ResolvedBlockSignature,
    Time,
};
use oce_model::{BlockInstance, ParamTable};

use super::event_documents::{Blk, Doc, iri};
use crate::engine::test_constructor;
use crate::{Engine, EnumClassId, ExecutionMode, OcError, RunMode, Value};

thread_local! {
    /// The `feeds_through` calls the test blocks have answered on this thread.
    static FEEDS_THROUGH_CALLS: Cell<usize> = const { Cell::new(0) };
}

/// A `CDL.Discrete.UnitDelay` whose output reads its input at emit whenever its `y_start`
/// parameter is positive: a block whose feedthrough depends on a non-`Structural` parameter,
/// which no `set_param` check knows about. Everything else is the delay's own.
struct ParameterFeedthrough {
    inner: Box<dyn Block>,
    feeds: bool,
}

impl Block for ParameterFeedthrough {
    fn signature(&self) -> &'static BlockSignature {
        self.inner.signature()
    }
    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        self.inner.resolved_signature()
    }
    fn kind(&self) -> BlockKind {
        self.inner.kind()
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        FEEDS_THROUGH_CALLS.set(FEEDS_THROUGH_CALLS.get() + 1);
        self.feeds
    }
    fn event_input_role(&self, in_idx: usize) -> Option<EventInputRole> {
        self.inner.event_input_role(in_idx)
    }
    fn settled_event_inputs(&self) -> &[usize] {
        self.inner.settled_event_inputs()
    }
    fn event_signal(&self) -> EventSignal {
        self.inner.event_signal()
    }
    fn state_len(&self) -> usize {
        self.inner.state_len()
    }
    fn constructed_words(&self) -> usize {
        self.inner.constructed_words()
    }
    fn init_state(&self, region: &mut [u64], params: &ParamTable) {
        self.inner.init_state(region, params);
    }
    fn state_contract_revision(&self) -> u32 {
        self.inner.state_contract_revision()
    }
    fn validate_state(&self, region: &[u64], state_t: Time, prev_t: Time) -> Result<(), String> {
        self.inner.validate_state(region, state_t, prev_t)
    }
    fn time_is_representable(&self, t_now: Time, region: &[u64]) -> bool {
        self.inner.time_is_representable(t_now, region)
    }
    fn simulation_time_is_representable(&self, first: Time, last: Time, region: &[u64]) -> bool {
        self.inner
            .simulation_time_is_representable(first, last, region)
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        self.inner.step_algebraic(ctx, inputs, emit);
    }
    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        self.inner.advance_state(ctx, region);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        self.inner.emit_from_state(ctx, inputs, region, emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        self.inner.update_state(ctx, inputs, region);
    }
    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        self.inner.commit_state(ctx, inputs, region);
    }
}

/// Every `UnitDelay` becomes a [`ParameterFeedthrough`]; every other class stays the registry's.
fn wrap_delays(instance: &BlockInstance, block: Box<dyn Block>) -> Box<dyn Block> {
    if &*instance.class_iri != "CDL.Discrete.UnitDelay" {
        return block;
    }
    let feeds =
        instance.params.values.iter().any(|(name, value)| {
            &**name == "y_start" && matches!(value, Value::Real(v) if *v > 0.0)
        });
    Box::new(ParameterFeedthrough {
        inner: block,
        feeds,
    })
}

/// `d` (a delay with `y_start = 0`) declared first, fed by `c` (a constant 3) declared after
/// it, driving the boundary output `y`; with `producer_first`, `c` is declared first. A delay
/// that does not feed through is scheduled first; after an edit that makes it read its input at
/// emit, its producer runs after it unless `producer_first`.
fn delay_after_its_producer(producer_first: bool) -> Doc {
    let delay = Blk {
        name: "d",
        class: "Discrete.UnitDelay",
        params: vec![("samplePeriod", "Real", "1"), ("y_start", "Real", "0")],
        ins: vec![("u", "Real")],
        outs: vec![("y", "Real")],
    };
    let constant = Blk {
        name: "c",
        class: "Reals.Sources.Constant",
        params: vec![("k", "Real", "3")],
        ins: vec![],
        outs: vec![("y", "Real")],
    };
    Doc {
        blocks: if producer_first {
            vec![constant, delay]
        } else {
            vec![delay, constant]
        },
        inputs: vec![],
        outputs: vec![("y", "Real")],
        wires: vec![("c.y", "d.u"), ("d.y", "y")],
    }
}

fn loaded(doc: &Doc) -> Engine {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&doc.bytes()).expect("loads");
    engine
}

/// The same model as `doc`, loaded as a hand-built graph: the CXF reader's graph, unified, through
/// the in-crate hand-built entry.
fn hand_built(doc: &Doc) -> Engine {
    let (mut model, _) = oce_cxf::import_cxf(&doc.bytes(), &oce_cxf::ResolveOptions::default())
        .expect("the document reads");
    let _ = oce_validate::unify_attributes(&mut model).expect("unifies");
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(model, Some("http://example.org#evt"))
        .expect("the hand-built graph loads");
    engine
}

/// The first boundary output at t = 0..4.
fn outputs(engine: &mut Engine) -> Vec<u64> {
    (0..4)
        .map(|t| {
            let prepared = engine.prepare_frame(f64::from(t), &[]).expect("prepares");
            let done = engine.execute_frame(prepared).expect("executes");
            done.outputs()[0].1.as_real().expect("a Real").to_bits()
        })
        .collect()
}

/// What a refused `resume` must leave as it was: the model (its topology carries every block's
/// parameters as the model holds them), the table with its pending edits, the schedule and the
/// run state.
#[derive(Debug, PartialEq)]
struct Observed {
    topology: crate::Topology,
    params: Vec<(String, String)>,
    order: Vec<u32>,
    state_words: Vec<u64>,
}

fn observe(engine: &Engine) -> Observed {
    Observed {
        topology: engine.topology(),
        params: engine
            .params()
            .iter()
            .map(|(path, value, _)| (path, format!("{value:?}")))
            .collect(),
        order: engine.schedule().order.iter().map(|b| b.0).collect(),
        state_words: engine.state.words.clone(),
    }
}

fn assert_structural<T: std::fmt::Debug>(result: Result<T, OcError>, path: &str, what: &str) {
    match result {
        Err(OcError::ParamStructural { path: named }) => assert_eq!(named, path, "{what}"),
        other => panic!("{what}: expected ParamStructural, got {other:?}"),
    }
}

#[test]
fn a_resume_order_violation_on_an_unedited_unnamed_block_reports_its_dense_name() {
    let mut engine = loaded(&delay_after_its_producer(false));
    engine.halt().unwrap();
    engine.set_param(&iri("c.k"), Value::Real(7.0)).unwrap();
    // Only the producer was edited. Force the unedited delay to read it early on rebuild.
    let delay = std::sync::Arc::make_mut(&mut engine.model)
        .blocks
        .iter_mut()
        .find(|block| block.class_iri.as_ref() == "CDL.Discrete.UnitDelay")
        .unwrap();
    delay.instance_iri = None;
    let expected = format!("b{}", delay.id.0);
    let _wrapped = test_constructor::install(|instance, inner| {
        if instance.class_iri.as_ref() == "CDL.Discrete.UnitDelay" {
            Box::new(ParameterFeedthrough { inner, feeds: true })
        } else {
            inner
        }
    });
    assert_structural(engine.resume(), &expected, "unedited delay");
}

#[test]
fn a_parameter_that_makes_a_block_read_a_later_producer_is_refused_at_resume_on_both_load_paths() {
    let _wrapped = test_constructor::install(wrap_delays);
    let y_start = iri("d.y_start");
    for (path, load) in [
        ("cxf", loaded as fn(&Doc) -> Engine),
        ("hand-built", hand_built),
    ] {
        let doc = delay_after_its_producer(false);
        let mut engine = load(&doc);
        assert_eq!(
            engine.schedule().order.first().map(|b| b.0),
            Some(0),
            "{path}: the delay runs before its producer"
        );
        let fresh = outputs(&mut engine);
        engine.halt().expect("halts");
        // `set_param` cannot see the wrapper's feedthrough: the edit is accepted.
        engine
            .set_param(&y_start, Value::Real(1.0))
            .expect("no set_param check knows this parameter changes feedthrough");
        let before = observe(&engine);
        assert_structural(engine.resume(), &y_start, path);
        assert_eq!(engine.mode(), RunMode::Halted, "{path}: still halted");
        assert_eq!(observe(&engine), before, "{path}: unchanged");
        assert!(
            engine
                .get_param(&y_start)
                .expect("a parameter")
                .bit_eq(&Value::Real(1.0)),
            "{path}: the edit stays pending"
        );
        // The model is the one loaded: its `y_start` is still 0, as a fresh load's.
        assert_eq!(
            before.topology,
            load(&doc).topology(),
            "{path}: the model's values were put back"
        );
        // Usable: the value set back resumes, and runs as the fresh load did.
        engine
            .set_param(&y_start, Value::Real(0.0))
            .expect("settable");
        let _ = engine.resume().expect("the schedule holds again");
        assert_eq!(engine.mode(), RunMode::Running);
        assert_eq!(outputs(&mut engine), fresh, "{path}: runs as loaded");
        // A value that keeps the delay off the feedthrough path resumes too.
        engine.halt().expect("halts");
        engine
            .set_param(&y_start, Value::Real(-2.0))
            .expect("settable");
        let _ = engine.resume().expect("still no feedthrough");
    }
}

#[test]
fn the_same_edit_resumes_when_the_producer_is_already_scheduled_first() {
    // Feedthrough after the edit is not the fault; reading a producer the schedule runs later is.
    let _wrapped = test_constructor::install(wrap_delays);
    let y_start = iri("d.y_start");
    for load in [loaded as fn(&Doc) -> Engine, hand_built] {
        let mut engine = load(&delay_after_its_producer(true));
        assert_eq!(engine.schedule().order.first().map(|b| b.0), Some(0));
        engine.halt().expect("halts");
        engine
            .set_param(&y_start, Value::Real(1.0))
            .expect("settable");
        let _ = engine.resume().expect("the producer runs first");
        assert_eq!(engine.mode(), RunMode::Running);
    }
}

#[test]
fn the_check_costs_one_feedthrough_call_for_each_port_pair() {
    // `n` delays, each fed by its own later-declared constant: the check asks each delay once
    // (one input, one output), so its cost grows with the schedule and nothing else.
    // [measured: 8 / 16 / 32 calls for 8 / 16 / 32 delays]
    let _wrapped = test_constructor::install(wrap_delays);
    for n in [8usize, 16, 32] {
        let names: Vec<&'static str> = (0..n)
            .map(|i| &*Box::leak(format!("d{i}").into_boxed_str()))
            .collect();
        let constants: Vec<&'static str> = (0..n)
            .map(|i| &*Box::leak(format!("c{i}").into_boxed_str()))
            .collect();
        let mut doc = Doc::default();
        for (&d, &c) in names.iter().zip(&constants) {
            doc.blocks.push(Blk {
                name: d,
                class: "Discrete.UnitDelay",
                params: vec![("samplePeriod", "Real", "1"), ("y_start", "Real", "-1")],
                ins: vec![("u", "Real")],
                outs: vec![("y", "Real")],
            });
            doc.blocks.push(Blk {
                name: c,
                class: "Reals.Sources.Constant",
                params: vec![("k", "Real", "3")],
                ins: vec![],
                outs: vec![("y", "Real")],
            });
            let from: &'static str = Box::leak(format!("{c}.y").into_boxed_str());
            let to: &'static str = Box::leak(format!("{d}.u").into_boxed_str());
            doc.wires.push((from, to));
        }
        doc.outputs.push(("y", "Real"));
        let out: &'static str = Box::leak(format!("{}.y", names[0]).into_boxed_str());
        doc.wires.push((out, "y"));
        let mut engine = loaded(&doc);
        engine.halt().expect("halts");
        engine
            .set_param(&iri(&format!("{}.y_start", names[0])), Value::Real(-2.0))
            .expect("settable");
        FEEDS_THROUGH_CALLS.set(0);
        let _ = engine.resume().expect("no feedthrough");
        assert_eq!(FEEDS_THROUGH_CALLS.get(), n, "{n} delays");
    }
}

/// `PIDWithReset` (`k = Ti = 1`, `y_reset = 5`) whose `trigger` comes from `CivilTime > 1.5`,
/// both declared after the controller; with `feedback`, from `y > 2.5` instead. The two
/// scenarios the review of GitHub #789 found.
fn reset_pid(member: &'static str, feedback: bool) -> Doc {
    let mut doc = Doc {
        blocks: vec![Blk {
            name: "pid",
            class: "Reals.PIDWithReset",
            params: vec![
                ("controllerType", "SimpleController", member),
                ("k", "Real", "1"),
                ("Ti", "Real", "1"),
                ("Td", "Real", "0.5"),
                ("y_reset", "Real", "5"),
                ("yMax", "Real", "100"),
                ("yMin", "Real", "-100"),
            ],
            ins: vec![("u_s", "Real"), ("u_m", "Real"), ("trigger", "Boolean")],
            outs: vec![("y", "Real")],
        }],
        inputs: vec![
            ("us", "Real", vec!["pid.u_s"]),
            ("um", "Real", vec!["pid.u_m"]),
        ],
        outputs: vec![("y", "Real")],
        wires: vec![("pid.y", "y")],
    };
    let threshold = |t: &'static str| Blk {
        name: "thr",
        class: "Reals.GreaterThreshold",
        params: vec![("t", "Real", t)],
        ins: vec![("u", "Real")],
        outs: vec![("y", "Boolean")],
    };
    if feedback {
        doc.blocks.push(threshold("2.5"));
        doc.wires
            .extend([("pid.y", "thr.u"), ("thr.y", "pid.trigger")]);
    } else {
        doc.blocks.push(Blk {
            name: "clock",
            class: "Reals.Sources.CivilTime",
            params: vec![],
            ins: vec![],
            outs: vec![("y", "Real")],
        });
        doc.blocks.push(threshold("1.5"));
        doc.wires
            .extend([("clock.y", "thr.u"), ("thr.y", "pid.trigger")]);
    }
    doc
}

fn simple_controller(ordinal: u32) -> Value {
    Value::Enum {
        class: EnumClassId::SIMPLE_CONTROLLER,
        ordinal,
    }
}

#[test]
fn both_reset_pid_scenarios_are_refused_at_resume_when_set_param_lets_them_through() {
    // `stage_unchecked` stands for `set_param` without its schedule-shape guard: PD -> PI makes
    // `trigger` feed through, and its producer is scheduled after the controller (a stale reset
    // one frame late), or is the controller's own output (a loop a fresh PI load refuses).
    let controller_type = iri("pid.controllerType");
    let (pd, pi, pid) = (
        simple_controller(3),
        simple_controller(2),
        simple_controller(4),
    );
    for feedback in [false, true] {
        for load in [loaded as fn(&Doc) -> Engine, hand_built] {
            let doc = reset_pid("PD", feedback);
            let mut engine = load(&doc);
            engine.halt().expect("halts");
            for target in [&pi, &pid] {
                engine.stage_unchecked(&controller_type, target.clone());
                let before = observe(&engine);
                assert_structural(
                    engine.resume(),
                    &controller_type,
                    &format!("feedback {feedback}: PD -> {target:?}"),
                );
                assert_eq!(engine.mode(), RunMode::Halted);
                assert_eq!(observe(&engine), before);
            }
            // Set back, the engine resumes and runs as a fresh PD load.
            engine
                .set_param(&controller_type, pd.clone())
                .expect("PD is the loaded shape");
            let _ = engine.resume().expect("resumes");
            let mut fresh = load(&doc);
            let frame = |engine: &mut Engine, t: f64| {
                let entries = [(iri("us"), Value::Real(1.0)), (iri("um"), Value::Real(0.0))];
                let entries: Vec<(&str, Value)> = entries
                    .iter()
                    .map(|(path, value)| (path.as_str(), value.clone()))
                    .collect();
                let prepared = engine.prepare_frame(t, &entries).expect("prepares");
                engine.execute_frame(prepared).expect("executes").outputs()[0]
                    .1
                    .as_real()
                    .expect("a Real")
                    .to_bits()
            };
            for t in 0..5 {
                let t = f64::from(t);
                assert_eq!(frame(&mut engine, t), frame(&mut fresh, t), "t = {t}");
            }
        }
    }
}

#[test]
fn a_refused_resume_leaves_the_time_of_the_last_accepted_frame() {
    let _wrapped = test_constructor::install(wrap_delays);
    let doc = delay_after_its_producer(false);
    let y_start = iri("d.y_start");
    for mode in [ExecutionMode::Checked, ExecutionMode::Reference] {
        let mut engine = Engine::with_execution_mode(mode);
        let _ = engine.load_cxf(&doc.bytes()).expect("loads");
        outputs(&mut engine);
        let last = Some(3.0_f64.to_bits());
        assert_eq!(engine.last_frame_time().map(f64::to_bits), last);
        engine.halt().expect("halts");
        engine
            .set_param(&y_start, Value::Real(1.0))
            .expect("settable");
        assert_structural(engine.resume(), &y_start, "reads its late producer");
        assert_eq!(engine.last_frame_time().map(f64::to_bits), last, "{mode:?}");
        // Every parameter back at its loaded value, the resume succeeds and still re-seeds.
        engine
            .set_param(&y_start, Value::Real(0.0))
            .expect("settable");
        let _ = engine.resume().expect("resumes");
        assert_eq!(engine.last_frame_time(), None, "{mode:?}");
    }
}

#[test]
fn an_edit_that_keeps_the_schedule_s_shape_is_not_refused() {
    // PI <-> PID keeps `trigger` feeding through: the producer must already run first, so a PI
    // model with its trigger producer declared late reorders nothing and resumes.
    let controller_type = iri("pid.controllerType");
    let mut engine = loaded(&reset_pid("PI", false));
    engine.halt().expect("halts");
    engine.stage_unchecked(&controller_type, simple_controller(4));
    let _ = engine.resume().expect("PI -> PID keeps the shape");
    assert_eq!(engine.mode(), RunMode::Running);
}

#[test]
fn a_block_wired_to_itself_is_refused_once_it_reads_its_own_output_at_emit() {
    // `d.y -> d.u`: a delay fed by itself loads (it does not feed through). An edit that makes it
    // read its input at emit makes the block its own producer, which no schedule can run first:
    // the order is strict, so a producer at the consumer's own position is refused.
    let _wrapped = test_constructor::install(wrap_delays);
    let y_start = iri("d.y_start");
    let doc = Doc {
        blocks: vec![Blk {
            name: "d",
            class: "Discrete.UnitDelay",
            params: vec![("samplePeriod", "Real", "1"), ("y_start", "Real", "0")],
            ins: vec![("u", "Real")],
            outs: vec![("y", "Real")],
        }],
        inputs: vec![],
        outputs: vec![("y", "Real")],
        wires: vec![("d.y", "d.u"), ("d.y", "y")],
    };
    for load in [loaded as fn(&Doc) -> Engine, hand_built] {
        let mut engine = load(&doc);
        engine.halt().expect("halts");
        engine
            .set_param(&y_start, Value::Real(1.0))
            .expect("no set_param check knows this parameter changes feedthrough");
        let before = observe(&engine);
        assert_structural(engine.resume(), &y_start, "a delay wired to itself");
        assert_eq!(observe(&engine), before);
        assert_eq!(engine.mode(), RunMode::Halted);
    }
}

#[test]
fn an_algebraic_block_reads_every_input_at_emit_even_one_that_does_not_feed_through() {
    // P mode holds no state, so `PIDWithReset` becomes an `[A]` block that reads `trigger` when it
    // fires, though `trigger` does not feed through to `y`. PD -> P with the trigger's producer
    // declared after the controller is refused: an `[A]` block reads every input at emit.
    let controller_type = iri("pid.controllerType");
    for load in [loaded as fn(&Doc) -> Engine, hand_built] {
        let mut engine = load(&reset_pid("PD", false));
        engine.halt().expect("halts");
        engine.stage_unchecked(&controller_type, simple_controller(1));
        let before = observe(&engine);
        assert_structural(engine.resume(), &controller_type, "PD -> P");
        assert_eq!(observe(&engine), before);
        assert_eq!(engine.mode(), RunMode::Halted);
    }
}

#[test]
fn a_refused_resume_of_several_edits_leaves_the_engine_bit_exact_with_one_that_never_tried() {
    // Edits to two blocks, one of them repeated: `c.k = 7`, `d.y_start` 0.5 then 1.0 (which makes
    // the delay read the producer scheduled after it) and `d.samplePeriod = 2`. The refused
    // resume leaves the model and the run state those of a fresh load; withdrawing the offending
    // edit, the same engine resumes and is bit for bit an engine that only ever made the two
    // others, in its state, its model, four frames of outputs and its durable snapshot.
    let _wrapped = test_constructor::install(wrap_delays);
    let doc = delay_after_its_producer(false);
    let (k, y_start, period) = (iri("c.k"), iri("d.y_start"), iri("d.samplePeriod"));
    for (path, load) in [
        ("cxf", loaded as fn(&Doc) -> Engine),
        ("hand-built", hand_built),
    ] {
        let fresh = load(&doc);
        let mut engine = load(&doc);
        engine.halt().expect("halts");
        engine.set_param(&k, Value::Real(7.0)).expect("settable");
        engine
            .set_param(&y_start, Value::Real(0.5))
            .expect("settable");
        engine
            .set_param(&y_start, Value::Real(1.0))
            .expect("settable");
        engine
            .set_param(&period, Value::Real(2.0))
            .expect("settable");
        // The refusal names the block's first edited parameter in row order, `samplePeriod`:
        // it identifies the block, not which of its edits is the cause.
        assert_structural(engine.resume(), &period, path);
        assert_eq!(engine.topology(), fresh.topology(), "{path}: the model");
        assert_eq!(
            engine.state.words, fresh.state.words,
            "{path}: the run state"
        );
        assert_eq!(engine.mode(), RunMode::Halted, "{path}");

        engine
            .set_param(&y_start, Value::Real(0.0))
            .expect("settable");
        let _ = engine.resume().expect("the offending edit withdrawn");
        let mut reference = load(&doc);
        reference.halt().expect("halts");
        reference.set_param(&k, Value::Real(7.0)).expect("settable");
        reference
            .set_param(&period, Value::Real(2.0))
            .expect("settable");
        let _ = reference.resume().expect("resumes");
        assert_eq!(engine.state.words, reference.state.words, "{path}: state");
        assert_eq!(engine.topology(), reference.topology(), "{path}: model");
        assert_eq!(
            outputs(&mut engine),
            outputs(&mut reference),
            "{path}: outputs"
        );
        assert_eq!(
            engine.state_snapshot().expect("a snapshot").as_bytes(),
            reference.state_snapshot().expect("a snapshot").as_bytes(),
            "{path}: the durable snapshot"
        );
    }
}
