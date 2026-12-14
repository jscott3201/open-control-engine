//! End-to-end durable continuation across the state-layout families.

use std::sync::Arc;

use super::common::advance;
use oce_blocks::PortKind;
use oce_model::{
    BlockId, BlockInstance, Connector, ConnectorId, Dir, EnumClassId, ModelGraph, ParamTable,
    Value, ValueType,
};

use crate::{Engine, EngineCheckpoint, EngineStateSnapshot};

pub(super) fn model(class_path: &str, params: ParamTable) -> ModelGraph {
    let block = (oce_blocks::lookup(class_path).unwrap().make)(&params);
    let signature = block.resolved_signature();
    let mut graph = ModelGraph::new();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for (index, kind) in signature.inputs.iter().enumerate() {
        let id = ConnectorId(graph.connectors.len() as u32);
        graph.connectors.push(
            Connector::new(id, BlockId(0), Dir::In, value_type(*kind), index as u32)
                .with_iri(format!("urn:test:{class_path}:input:{index}")),
        );
        graph.external_inputs.push(id);
        inputs.push(id);
    }
    for (index, kind) in signature.outputs.iter().enumerate() {
        let id = ConnectorId(graph.connectors.len() as u32);
        graph.connectors.push(
            Connector::new(id, BlockId(0), Dir::Out, value_type(*kind), index as u32)
                .with_iri(format!("urn:test:{class_path}:output:{index}")),
        );
        outputs.push(id);
    }
    graph.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class_path),
        inputs,
        outputs,
        params,
        decl_order: 0,
        instance_iri: Some(Arc::from(format!("urn:test:{class_path}:block"))),
    });
    graph
}

fn value_type(kind: PortKind) -> ValueType {
    match kind {
        PortKind::Real => ValueType::Real,
        PortKind::Integer => ValueType::Integer,
        PortKind::Boolean => ValueType::Boolean,
    }
}

fn params(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn inputs(graph: &ModelGraph, boolean: bool) -> Vec<(&str, Value)> {
    let mut entries = Vec::new();
    for connector in &graph.connectors {
        if connector.dir != Dir::In {
            continue;
        }
        let value = match connector.value_type {
            ValueType::Real => Value::Real(1.0),
            ValueType::Integer => Value::Integer(1),
            ValueType::Boolean => Value::Boolean(boolean),
            ValueType::String => Value::String(Arc::from("value")),
            ValueType::Enum(class) => Value::Enum { class, ordinal: 1 },
        };
        entries.push((connector.iri.as_deref().unwrap(), value));
    }
    entries
}

fn assert_same_state(left: &Engine, right: &Engine, class_path: &str) {
    assert_eq!(left.state.words, right.state.words, "{class_path}");
    assert_eq!(
        left.state.t.to_bits(),
        right.state.t.to_bits(),
        "{class_path}"
    );
    assert_eq!(
        left.prev_t.map(f64::to_bits),
        right.prev_t.map(f64::to_bits),
        "{class_path}"
    );
    assert_eq!(left.state.values.len(), right.state.values.len());
    assert!(
        left.state
            .values
            .iter()
            .zip(&right.state.values)
            .all(|(left, right)| left.bit_eq(right)),
        "{class_path}"
    );
}

fn assert_family_round_trip(class_path: &str, parameters: ParamTable, capture_tick: usize) {
    let graph = model(class_path, parameters);
    let mut uninterrupted = Engine::new();
    uninterrupted
        .build_model_in_memory(graph.clone(), Some("urn:test:family-model"))
        .unwrap();
    for tick in 0..=capture_tick {
        advance(
            &mut uninterrupted,
            tick as f64 * 0.1,
            &inputs(&graph, tick % 2 == 1),
        )
        .unwrap();
    }
    if class_path == "CDL.Integers.Stage" {
        assert!(f64::from_bits(uninterrupted.state.words[1]) > uninterrupted.state.t);
    }
    if class_path == "CDL.Reals.MovingAverage" {
        assert_ne!(uninterrupted.state.words[3], 0, "ring head did not advance");
    }
    if class_path == "CDL.Utilities.SunRiseSet" {
        assert!(f64::from_bits(uninterrupted.state.words[0]) > uninterrupted.state.t);
        assert!(f64::from_bits(uninterrupted.state.words[1]) > uninterrupted.state.t);
    }
    let snapshot = uninterrupted.state_snapshot().unwrap();
    let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    let mut restored = Engine::new();
    restored
        .build_model_in_memory(graph.clone(), Some("urn:test:family-model"))
        .unwrap();
    restored.restore_state(&decoded).unwrap();
    assert_same_state(&uninterrupted, &restored, class_path);

    let next = (capture_tick + 1) as f64 * 0.1;
    advance(&mut uninterrupted, next, &inputs(&graph, true)).unwrap();
    advance(&mut restored, next, &inputs(&graph, true)).unwrap();
    assert_same_state(&uninterrupted, &restored, class_path);
}

#[test]
fn four_weeks_offline_count_once_for_timer_and_integral_unless_reset() {
    let start = 1_700_000_000.0;
    let gap = 28.0 * 86_400.0;
    for (class, initial, resumed, expected) in [
        ("CDL.Logical.Timer", true, true, [gap, gap + 1.0]),
        // Unit gain, unit input: the first output is the old integral. The
        // next exposes exactly one gap's increment, without intermediate ticks.
        ("CDL.Reals.IntegratorWithReset", false, false, [0.0, gap]),
        // Rising trigger instead emits and stores y_reset_in = 1, dropping the gap.
        ("CDL.Reals.IntegratorWithReset", false, true, [1.0, 1.0]),
    ] {
        let graph = model(class, ParamTable::default());
        let load = || {
            let mut engine = Engine::new();
            engine.build_model_in_memory(graph.clone(), None).unwrap();
            engine
        };
        let mut live = load();
        advance(&mut live, start, &inputs(&graph, initial)).unwrap();
        let mut restored = load();
        restored
            .restore_state(&live.state_snapshot().unwrap())
            .unwrap();
        for (step, y) in expected.into_iter().enumerate() {
            for engine in [&mut live, &mut restored] {
                advance(engine, start + gap + step as f64, &inputs(&graph, resumed)).unwrap();
                let output = graph.blocks[0].outputs[0].0 as usize;
                assert!(
                    engine.state.values[output].bit_eq(&Value::Real(y)),
                    "{class} step {step}"
                );
            }
            assert_same_state(&live, &restored, class);
        }
    }
}

#[test]
fn integrator_and_pid_state_continue_bit_exactly() {
    assert_family_round_trip("CDL.Reals.IntegratorWithReset", ParamTable::default(), 2);
    assert_family_round_trip(
        "CDL.Reals.PID",
        params(&[(
            "controllerType",
            Value::Enum {
                class: EnumClassId::SIMPLE_CONTROLLER,
                ordinal: 2,
            },
        )]),
        2,
    );
}

#[test]
fn timer_and_hold_state_continue_bit_exactly() {
    assert_family_round_trip("CDL.Logical.Timer", ParamTable::default(), 2);
    assert_family_round_trip(
        "CDL.Logical.TrueDelay",
        params(&[("delayTime", Value::Real(1.0))]),
        2,
    );
}

#[test]
fn edge_and_latch_state_continue_bit_exactly() {
    assert_family_round_trip("CDL.Logical.Edge", ParamTable::default(), 2);
    assert_family_round_trip("CDL.Logical.Latch", ParamTable::default(), 2);
}

#[test]
fn every_latch_and_toggle_event_word_survives_capture_and_restore() {
    // Word 1 is the event word: `u`'s previous `w` in bit 0, `clr`'s in bit 1 (issue #810).
    // Host levels reach all four values; each is captured, restored into a fresh engine and
    // continued one frame beside the uninterrupted run, through bytes and through a checkpoint.
    let frames = [(true, false), (false, true), (true, true), (false, false)];
    for class_path in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let graph = model(class_path, ParamTable::default());
        let entries = |u: bool, clr: bool| {
            let mut entries = inputs(&graph, false);
            entries[0].1 = Value::Boolean(u);
            entries[1].1 = Value::Boolean(clr);
            entries
        };
        let mut seen = Vec::new();
        for capture in 0..frames.len() {
            let mut uninterrupted = Engine::new();
            uninterrupted
                .build_model_in_memory(graph.clone(), Some("urn:test:family-model"))
                .unwrap();
            for (tick, (u, clr)) in frames.iter().enumerate().take(capture + 1) {
                advance(&mut uninterrupted, tick as f64, &entries(*u, *clr)).unwrap();
            }
            let (u, clr) = frames[capture];
            assert_eq!(
                uninterrupted.state.words[1],
                u64::from(u) | u64::from(clr) << 1,
                "{class_path} frame {capture}"
            );
            seen.push(uninterrupted.state.words[1]);
            let snapshot = uninterrupted.state_snapshot().unwrap();
            let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
            let checkpoint = uninterrupted.checkpoint().unwrap();
            let mut from_bytes = Engine::new();
            let mut from_checkpoint = Engine::new();
            for engine in [&mut from_bytes, &mut from_checkpoint] {
                engine
                    .build_model_in_memory(graph.clone(), Some("urn:test:family-model"))
                    .unwrap();
            }
            from_bytes.restore_state(&decoded).unwrap();
            from_checkpoint.restore_checkpoint(&checkpoint).unwrap();
            assert_same_state(&uninterrupted, &from_bytes, class_path);
            assert_same_state(&uninterrupted, &from_checkpoint, class_path);
            // Continue with `clr` true and `u` true: a rise or not by the restored word.
            let next = (capture + 1) as f64;
            for engine in [&mut uninterrupted, &mut from_bytes, &mut from_checkpoint] {
                advance(engine, next, &entries(true, true)).unwrap();
            }
            assert_same_state(&uninterrupted, &from_bytes, class_path);
            assert_same_state(&uninterrupted, &from_checkpoint, class_path);
            assert_eq!(uninterrupted.state.words, [0, 3], "{class_path}");
        }
        assert_eq!(seen, [1, 2, 3, 0], "{class_path}");
    }
}

#[test]
fn sampled_clock_state_continues_bit_exactly() {
    assert_family_round_trip(
        "CDL.Discrete.UnitDelay",
        params(&[("samplePeriod", Value::Real(0.1))]),
        2,
    );
}

#[test]
fn periodic_clocks_resume_from_their_own_bytes_at_the_resolution_limit_and_beyond() {
    for class in [
        "CDL.Logical.Sources.SampleTrigger",
        "CDL.Discrete.Sampler",
        "CDL.Discrete.ZeroOrderHold",
        "CDL.Discrete.FirstOrderHold",
        "CDL.Discrete.UnitDelay",
    ] {
        for (start, period, shift) in [
            (31_536_000.0_f64, 0.6, 0.0),
            (-(1_i64 << 47) as f64, 1.0, 0.5),
            (-(1_i64 << 48) as f64, 1.0, 0.5),
            (-(1_i64 << 52) as f64, 1.0, 0.5),
            (-(1_i64 << 50) as f64, 0.3, 0.0),
        ] {
            let parameters = if class.ends_with("SampleTrigger") {
                params(&[
                    ("period", Value::Real(period)),
                    ("shift", Value::Real(shift)),
                ])
            } else {
                params(&[("samplePeriod", Value::Real(period))])
            };
            let graph = model(class, parameters);
            let fresh = || {
                let mut engine = Engine::new();
                engine
                    .build_model_in_memory(graph.clone(), Some("urn:test:periodic-clock"))
                    .unwrap();
                engine
            };
            let mut run = fresh();
            let mut entries = inputs(&graph, false);
            advance(&mut run, start, &entries).unwrap();
            if period.to_bits() == 0.3_f64.to_bits() && !class.ends_with("SampleTrigger") {
                // round(t0/period) selected the wrong lattice point in shipped code.
                let word = if class.ends_with("UnitDelay") { 2 } else { 1 };
                assert_eq!(run.state.words[word], (start - 0.25).to_bits());
            }
            for (i, next) in [start.next_up(), start + period * 2.0, start + period * 4.0]
                .into_iter()
                .enumerate()
            {
                let snapshot = run.state_snapshot().unwrap();
                let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
                let mut resumed = fresh();
                resumed.restore_state(&decoded).unwrap();
                assert_eq!(
                    snapshot.as_bytes(),
                    resumed.state_snapshot().unwrap().as_bytes()
                );
                if let Some(entry) = entries.first_mut() {
                    entry.1 = Value::Real((i + 2) as f64);
                }
                advance(&mut run, next, &entries).unwrap();
                advance(&mut resumed, next, &entries).unwrap();
                assert_same_state(&run, &resumed, class);
            }
        }
    }
}

#[test]
fn triggered_moving_mean_state_continues_bit_exactly() {
    assert_family_round_trip(
        "CDL.Discrete.TriggeredMovingMean",
        params(&[("n", Value::Integer(3))]),
        2,
    );
}

#[test]
fn integer_stage_future_deadline_continues_bit_exactly() {
    assert_family_round_trip(
        "CDL.Integers.Stage",
        params(&[
            ("n", Value::Integer(2)),
            ("holdDuration", Value::Real(10.0)),
        ]),
        2,
    );
}

/// A hold of one 0.1 s frame: `u = 1` fires at 0.1 s (to the top stage) and again at every
/// frame after it. The settled state of a firing frame (issue #874) has the condition false and
/// both checks true; captured after the frame before, the firing frame itself and the frame
/// after, each continues bit for bit.
#[test]
fn integer_stage_settled_state_of_a_firing_frame_continues_bit_exactly() {
    let parameters = || params(&[("n", Value::Integer(2)), ("holdDuration", Value::Real(0.1))]);
    for capture_tick in 0..=2 {
        assert_family_round_trip("CDL.Integers.Stage", parameters(), capture_tick);
    }
    let graph = model("CDL.Integers.Stage", parameters());
    let mut engine = Engine::new();
    engine.build_model_in_memory(graph.clone(), None).unwrap();
    for tick in 0..=1 {
        advance(&mut engine, tick as f64 * 0.1, &inputs(&graph, false)).unwrap();
    }
    let words = &engine.state.words;
    assert_eq!(words[0], 2, "fired to the top stage");
    assert_eq!(f64::from_bits(words[1]), 0.2, "tNext");
    assert_eq!(words[4..7], [1, 1, 0], "the settled checks and condition");
}

#[test]
fn wrapped_moving_average_state_continues_bit_exactly() {
    assert_family_round_trip(
        // A 0.25 s window over 7 s of 0.1 s ticks: the head advances past pruned checkpoints.
        "CDL.Reals.MovingAverage",
        params(&[("delta", Value::Real(0.25))]),
        70,
    );
}

#[test]
fn initialized_sun_events_continue_bit_exactly() {
    assert_family_round_trip(
        "CDL.Utilities.SunRiseSet",
        params(&[
            ("lat", Value::Real(0.0)),
            ("lon", Value::Real(0.0)),
            ("timZon", Value::Real(0.0)),
        ]),
        2,
    );
}

#[test]
fn moving_average_warn_once_state_survives_restore() {
    // delta=1000 s gives a ~0.98 s history resolution, so 0.1 s ticks coalesce and set the latch.
    let graph = model(
        "CDL.Reals.MovingAverage",
        params(&[("delta", Value::Real(1000.0))]),
    );
    let mut source = Engine::new();
    source.build_model_in_memory(graph.clone(), None).unwrap();
    for tick in 0..=70 {
        advance(&mut source, tick as f64 * 0.1, &inputs(&graph, false)).unwrap();
    }
    assert_eq!(source.state.words[5], 1);
    let checkpoint = source.checkpoint().unwrap();

    let mut preserved = Engine::new();
    preserved
        .build_model_in_memory(graph.clone(), None)
        .unwrap();
    preserved.restore_checkpoint(&checkpoint).unwrap();
    let mut cleared_image = (*checkpoint.image).clone();
    cleared_image.words[5] = 0;
    let mut cleared = Engine::new();
    cleared.build_model_in_memory(graph.clone(), None).unwrap();
    cleared
        .restore_checkpoint(&EngineCheckpoint {
            image: Arc::new(cleared_image),
        })
        .unwrap();

    let preserved_frame = advance(&mut preserved, 7.1, &inputs(&graph, false)).unwrap();
    let cleared_frame = advance(&mut cleared, 7.1, &inputs(&graph, false)).unwrap();
    assert_eq!(preserved_frame.diagnostics().len(), 0);
    assert_eq!(cleared_frame.diagnostics().len(), 1);
}

#[test]
fn sampled_and_triggered_state_contracts_continue_bit_exactly() {
    for class_path in [
        "CDL.Discrete.Sampler",
        "CDL.Discrete.ZeroOrderHold",
        "CDL.Discrete.FirstOrderHold",
    ] {
        assert_family_round_trip(class_path, params(&[("samplePeriod", Value::Real(0.1))]), 2);
    }
    for class_path in ["CDL.Discrete.TriggeredSampler", "CDL.Discrete.TriggeredMax"] {
        assert_family_round_trip(class_path, ParamTable::default(), 2);
    }
    assert_family_round_trip(
        "CDL.Logical.Sources.SampleTrigger",
        params(&[("period", Value::Real(0.1))]),
        2,
    );
}

#[test]
fn integer_edge_state_contracts_continue_bit_exactly() {
    for class_path in ["CDL.Integers.Change", "CDL.Integers.OnCounter"] {
        assert_family_round_trip(class_path, ParamTable::default(), 2);
    }
}

#[test]
fn logical_timing_latch_and_proof_state_contracts_continue_bit_exactly() {
    for class_path in [
        "CDL.Logical.Pre",
        "CDL.Logical.FallingEdge",
        "CDL.Logical.Change",
        "CDL.Logical.Toggle",
        "CDL.Logical.TimerAccumulating",
        "CDL.Logical.TrueFalseHold",
        "CDL.Logical.TrueHoldWithReset",
        "CDL.Logical.VariablePulse",
        "CDL.Logical.Proof",
    ] {
        let parameters = match class_path {
            "CDL.Logical.TrueFalseHold" => params(&[("trueHoldDuration", Value::Real(1.0))]),
            // `TrueHoldWithReset` declares `duration`. This table once gave it `trueHoldDuration`,
            // which it does not declare, and the block ran on its default; the load gate now
            // refuses the name (issue #748).
            "CDL.Logical.TrueHoldWithReset" => params(&[("duration", Value::Real(1.0))]),
            "CDL.Logical.VariablePulse" => params(&[("period", Value::Real(1.0))]),
            "CDL.Logical.Proof" => params(&[
                ("debounce", Value::Real(1.0)),
                ("feedbackDelay", Value::Real(1.0)),
            ]),
            _ => ParamTable::default(),
        };
        assert_family_round_trip(class_path, parameters, 2);
    }
}

#[test]
fn real_filter_comparator_and_controller_state_contracts_continue_bit_exactly() {
    for class_path in [
        "CDL.Reals.Greater",
        "CDL.Reals.GreaterThreshold",
        "CDL.Reals.Less",
        "CDL.Reals.LessThreshold",
    ] {
        assert_family_round_trip(class_path, params(&[("h", Value::Real(0.1))]), 2);
    }
    assert_family_round_trip(
        "CDL.Reals.Hysteresis",
        params(&[("uHigh", Value::Real(1.0)), ("uLow", Value::Real(0.0))]),
        2,
    );
    for class_path in [
        "CDL.Reals.Derivative",
        "CDL.Reals.LimitSlewRate",
        "CDL.Reals.Ramp",
    ] {
        let parameters = match class_path {
            "CDL.Reals.LimitSlewRate" | "CDL.Reals.Ramp" => {
                params(&[("raisingSlewRate", Value::Real(1.0))])
            }
            _ => ParamTable::default(),
        };
        assert_family_round_trip(class_path, parameters, 2);
    }
    assert_family_round_trip(
        "CDL.Reals.PIDWithReset",
        params(&[(
            "controllerType",
            Value::Enum {
                class: EnumClassId::SIMPLE_CONTROLLER,
                ordinal: 2,
            },
        )]),
        2,
    );
}

/// The classes whose events apply at the frame of the event (issue #768), continued from a
/// snapshot taken after frame 0 (the next frame is a rising event), after the event frame itself
/// (the next frame holds the trigger high) and after a falling frame (the next frame rises again).
#[test]
fn event_at_the_frame_classes_continue_bit_exactly_across_an_event_frame() {
    let mode = |ordinal| {
        params(&[(
            "controllerType",
            Value::Enum {
                class: EnumClassId::SIMPLE_CONTROLLER,
                ordinal,
            },
        )])
    };
    for capture_tick in 0..=2 {
        assert_family_round_trip(
            "CDL.Reals.IntegratorWithReset",
            ParamTable::default(),
            capture_tick,
        );
        assert_family_round_trip("CDL.Reals.PIDWithReset", mode(2), capture_tick);
        assert_family_round_trip("CDL.Reals.PIDWithReset", mode(4), capture_tick);
        assert_family_round_trip(
            "CDL.Integers.OnCounter",
            ParamTable::default(),
            capture_tick,
        );
        assert_family_round_trip(
            "CDL.Discrete.TriggeredSampler",
            ParamTable::default(),
            capture_tick,
        );
        assert_family_round_trip(
            "CDL.Discrete.TriggeredMax",
            ParamTable::default(),
            capture_tick,
        );
    }
}

/// `TriggeredSampler` seeds `pre(trigger) = true`, so frame 0 samples nothing whatever its
/// trigger. A snapshot taken before the first frame (restore compares its words with the
/// `init_state` output) round-trips exactly, and the restored engine treats its next frame as
/// frame 0. After a frame the word is still a canonical Boolean, and a word outside that domain is
/// refused by the block's state contract, which capture and restore both run
/// (`validate_payload`); the capture side is exercised here.
#[test]
fn triggered_sampler_pre_frame_snapshot_round_trips_and_frame_zero_samples_nothing() {
    let graph = model(
        "CDL.Discrete.TriggeredSampler",
        params(&[("y_start", Value::Real(7.0))]),
    );
    let fresh = || {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(graph.clone(), Some("urn:test:sampler-model"))
            .unwrap();
        engine
    };
    let original = fresh();
    assert_eq!(original.state.words[1], 1, "init seeds pre(trigger) true");
    let snapshot = original
        .state_snapshot()
        .expect("a pre-frame state is capturable");
    let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    let mut restored = fresh();
    restored.restore_state(&decoded).unwrap();
    assert_eq!(restored.state.words, original.state.words);

    // Frame 0 with the trigger already true: y_start, no sample, the trigger latched.
    let u = "urn:test:CDL.Discrete.TriggeredSampler:input:0";
    let trigger = "urn:test:CDL.Discrete.TriggeredSampler:input:1";
    let output = |engine: &mut Engine, t: f64, value: f64, rising: bool| {
        let frame = advance(
            engine,
            t,
            &[(u, Value::Real(value)), (trigger, Value::Boolean(rising))],
        )
        .unwrap();
        assert!(
            frame.outputs().is_empty(),
            "the single-block model has no boundary output"
        );
        // Connector 2 is the block's output (inputs 0 and 1 are declared first).
        engine.state.values[2].clone()
    };
    for (t, value, high, want) in [
        (0.0, 3.0, true, 7.0),
        (0.1, 4.0, true, 7.0),
        (0.2, 5.0, false, 7.0),
        (0.3, 6.0, true, 6.0),
    ] {
        assert!(
            output(&mut restored, t, value, high).bit_eq(&Value::Real(want)),
            "t = {t}"
        );
        assert!(matches!(restored.state.words[1], 0 | 1));
    }

    // After a frame a non-Boolean word is not a state any frame produces: capture refuses it.
    let mut advanced = fresh();
    output(&mut advanced, 0.0, 3.0, false);
    advanced.state.words[1] = 2;
    assert!(advanced.state_snapshot().is_err());
}
