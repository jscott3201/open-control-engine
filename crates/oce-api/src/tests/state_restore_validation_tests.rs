//! Restore-side block-state and time-invariant refusal tests.

use std::sync::Arc;

use oce_model::{
    BlockId, BlockInstance, Connector, ConnectorId, Dir, ModelGraph, ParamTable, Value, ValueType,
};

use super::common::{advance, output_image};
const INPUTS: [(&str, Value); 1] = [("urn:test:sampled.u", Value::Real(0.0))];
use crate::{Engine, EngineCheckpoint, EngineStateError, EngineStateSnapshot, OcError, RunMode};

fn sampled_model(class_path: &str, period: f64) -> ModelGraph {
    let mut model = ModelGraph::new();
    model.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class_path),
        inputs: vec![ConnectorId(0)],
        outputs: vec![ConnectorId(1)],
        params: ParamTable {
            values: vec![(Arc::from("samplePeriod"), Value::Real(period))],
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:sampled")),
    });
    model.connectors.push(
        Connector::new(ConnectorId(0), BlockId(0), Dir::In, ValueType::Real, 0)
            .with_iri("urn:test:sampled.u"),
    );
    model.connectors.push(
        Connector::new(ConnectorId(1), BlockId(0), Dir::Out, ValueType::Real, 0)
            .with_iri("urn:test:sampled.y"),
    );
    model.external_inputs.push(ConnectorId(0));
    model
}

fn assert_atomic_refusal(engine: &mut Engine, checkpoint: EngineCheckpoint) {
    let values = engine.state.values.clone();
    let words = engine.state.words.clone();
    let state_t = engine.state.t.to_bits();
    let prev_t = engine.prev_t.map(f64::to_bits);
    let outputs = output_image(engine);
    assert!(matches!(
        engine.restore_checkpoint(&checkpoint),
        Err(OcError::State(EngineStateError::InvalidBlockState { .. }))
    ));
    assert!(
        engine
            .state
            .values
            .iter()
            .zip(&values)
            .all(|(left, right)| left.bit_eq(right))
    );
    assert_eq!(engine.state.words, words);
    assert_eq!(engine.state.t.to_bits(), state_t);
    assert_eq!(engine.prev_t.map(f64::to_bits), prev_t);
    let restored_outputs = output_image(engine);
    assert_eq!(restored_outputs.len(), outputs.len());
    assert!(
        restored_outputs
            .iter()
            .zip(&outputs)
            .all(|((left_key, left), (right_key, right))| {
                left_key == right_key && left.bit_eq(right)
            })
    );
}

#[test]
fn upward_rounded_sample_origins_remain_capturable_and_restorable() {
    for period in [1.000_000_6, 1.000_001_5] {
        for (class_path, t0_word) in [
            ("CDL.Discrete.Sampler", 1),
            ("CDL.Discrete.ZeroOrderHold", 1),
            ("CDL.Discrete.UnitDelay", 2),
            ("CDL.Discrete.FirstOrderHold", 1),
        ] {
            let graph = sampled_model(class_path, period);
            let mut source = Engine::new();
            source.build_model_in_memory(graph.clone(), None).unwrap();
            advance(&mut source, period, &INPUTS).unwrap();
            assert!(f64::from_bits(source.state.words[t0_word]) > source.state.t);
            let checkpoint = source.checkpoint().unwrap();
            let mut target = Engine::new();
            target.build_model_in_memory(graph, None).unwrap();
            target.restore_checkpoint(&checkpoint).unwrap();
            assert_eq!(target.state.words, source.state.words);
            assert_eq!(target.state.t.to_bits(), source.state.t.to_bits());
        }
    }
}

#[test]
fn downward_rounded_late_first_order_sample_remains_capturable_and_restorable() {
    let period = 1.000_000_4;
    let first_tick = 2.000_000_7;
    let graph = sampled_model("CDL.Discrete.FirstOrderHold", period);
    let mut source = Engine::new();
    source.build_model_in_memory(graph.clone(), None).unwrap();
    advance(&mut source, first_tick, &INPUTS).unwrap();
    assert_eq!(
        f64::from_bits(source.state.words[1]).to_bits(),
        1.0f64.to_bits()
    );
    assert_eq!(source.state.words[2].cast_signed(), 1);
    assert_eq!(source.state.words[3], source.state.words[1]);
    let checkpoint = source.checkpoint().unwrap();
    let mut target = Engine::new();
    target.build_model_in_memory(graph, None).unwrap();
    target.restore_checkpoint(&checkpoint).unwrap();
    assert_eq!(target.state.words, source.state.words);
}

#[test]
fn sample_origin_quotient_outside_i64_remains_capturable() {
    let graph = sampled_model("CDL.Discrete.Sampler", 1.0);
    let mut engine = Engine::new();
    engine.build_model_in_memory(graph, None).unwrap();
    advance(&mut engine, 1.0e20, &INPUTS).unwrap();
    engine.checkpoint().unwrap();
}

#[test]
fn epsilon_early_first_order_sample_remains_capturable_and_restorable() {
    let period = 1.000_000_6;
    let graph = sampled_model("CDL.Discrete.FirstOrderHold", period);
    let mut source = Engine::new();
    source
        .build_model_in_memory(graph.clone(), Some("urn:test:sampled-model"))
        .unwrap();
    advance(&mut source, period, &INPUTS).unwrap();
    let t0 = f64::from_bits(source.state.words[1]);
    advance(&mut source, t0 - period * 0.5e-9, &INPUTS).unwrap();
    assert!(f64::from_bits(source.state.words[3]) < t0);

    let checkpoint = source.checkpoint().unwrap();
    let snapshot = source.state_snapshot().unwrap();
    let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    let mut local = Engine::new();
    local
        .build_model_in_memory(graph.clone(), Some("urn:test:sampled-model"))
        .unwrap();
    local.restore_checkpoint(&checkpoint).unwrap();
    let mut durable = Engine::new();
    durable
        .build_model_in_memory(graph, Some("urn:test:sampled-model"))
        .unwrap();
    durable.restore_state(&decoded).unwrap();
    assert_eq!(local.state.words, source.state.words);
    assert_eq!(durable.state.words, source.state.words);
}

#[test]
fn a_latch_precedes_checked_numeric_validation_of_an_overflowing_deadline() {
    let doc = include_str!("../../../../tests/fixtures/determinism/stage_holds.jsonld")
        .replace("\"0.3\"", "\"1.7976931348623157e308\"")
        .replace("\"0.35\"", "\"5.0e291\"");
    let mut source = Engine::with_execution_mode(crate::ExecutionMode::Reference);
    source.load_cxf(doc.as_bytes()).unwrap();
    let slots = source.frame_slots().unwrap();
    source
        .execute_slots(&slots, 4e307, &[Value::Real(0.0)])
        .unwrap();
    let overflow = source.checkpoint().unwrap();
    let mut image = (*overflow.image).clone();
    // An old negative deadline that the second hold cannot move. Each `Stage` holds seven
    // words, so the second block's `tNext`, upper check and condition are words 8, 11 and 13.
    image.words[8] = f64::MIN.to_bits();
    image.words[11] = 1;
    image.words[13] = 1;
    assert_eq!(image.words[1], f64::INFINITY.to_bits());
    assert_eq!((image.words[6], image.words[13]), (0, 1));

    let mut target = Engine::with_execution_mode(crate::ExecutionMode::Checked);
    target.load_cxf(doc.as_bytes()).unwrap();
    let clean = target.checkpoint().unwrap();
    assert!(
        matches!(target.restore_checkpoint(&EngineCheckpoint { image: Arc::new(image) }),
        Err(OcError::State(EngineStateError::InvalidBlockState { block, detail }))
        if block.ends_with("offGrid") && detail.contains("positive hold"))
    );
    assert!(matches!(
        target.restore_checkpoint(&overflow),
        Err(OcError::State(EngineStateError::Numeric { .. }))
    ));
    assert!(target.durable_restore_ready);
    target.restore_checkpoint(&clean).unwrap();
}

#[test]
fn a_latched_checkpoint_fails_at_the_first_bad_slot_without_rewinding() {
    let doc = include_bytes!("../../../../tests/fixtures/determinism/stage_holds.jsonld");
    for mode in [
        crate::ExecutionMode::Reference,
        crate::ExecutionMode::Checked,
    ] {
        for t in [-1e300_f64, 1e300] {
            let mut source = Engine::with_execution_mode(mode);
            source.load_cxf(doc).unwrap();
            let slots = source.frame_slots().unwrap();
            source
                .execute_slots(&slots, 0.0, &[Value::Real(0.0)])
                .unwrap();
            let clean = source.checkpoint().unwrap();
            // Reconstruct the old quiet frame, then its top-stage firing, without
            // asking live admission to accept this clock.
            source.prev_t = Some(t);
            source.state.t = t;
            // The previous time is the engine's, set above; each block stores only `tNext`.
            for region in source.state.words.chunks_exact_mut(7) {
                region[1] = t.to_bits();
            }
            let quiet = source.checkpoint().unwrap();
            let quiet_snapshot = source.state_snapshot().unwrap();
            for durable in [false, true] {
                let mut resumed = Engine::with_execution_mode(mode);
                resumed.load_cxf(doc).unwrap();
                if durable {
                    resumed.restore_state(&quiet_snapshot).unwrap();
                } else {
                    resumed.restore_checkpoint(&quiet).unwrap();
                }
                // A previously admitted quiet frame is legal state, but even
                // a repeated timestamp now needs a fresh clock check.
                let map = resumed.frame_slots().unwrap();
                assert!(matches!(resumed.prepare_frame(t,&[]),
                    Err(OcError::ModelTimeUnrepresentable { now }) if now == t));
                assert!(matches!(resumed.execute_slots(&map,t,&[Value::Real(0.8)]),
                    Err(OcError::ModelTimeUnrepresentable { now }) if now == t));
                assert_eq!(
                    resumed.state_snapshot().unwrap().as_bytes(),
                    quiet_snapshot.as_bytes()
                );
                if t < 0.0 {
                    let done = resumed
                        .execute_slots(&map, 1000.0, &[Value::Real(0.8)])
                        .unwrap();
                    assert_eq!(done.sequence(), 1);
                    assert!(done.outputs().all(|y| y.bit_eq(&Value::Integer(2))));
                }
            }
            let half = 0.5_f64.to_bits();
            let latched = [2, t.to_bits(), half, half, 1, 1, 1].repeat(2);
            source.state.words.copy_from_slice(&latched);
            assert_eq!((latched[6], latched[13]), (1, 1));
            let subject = |i| crate::state_manifest::block_subject(&source, i);
            for capture in [
                source.checkpoint().map(drop),
                source.state_snapshot().map(drop),
            ] {
                assert!(matches!(capture,
                    Err(OcError::State(EngineStateError::InvalidBlockState { block, detail }))
                    if block == subject(0) && detail.contains("positive hold")));
            }
            assert_eq!(source.verification_words(), latched);

            // A public checkpoint is opaque. Start with its valid manifest and
            // substitute the old words, first both slots, then just the second.
            let mut target = Engine::with_execution_mode(mode);
            target.load_cxf(doc).unwrap();
            let target_slots = target.frame_slots().unwrap();
            target
                .execute_slots(&target_slots, 10.0, &[Value::Real(0.3)])
                .unwrap();
            let before = target.state_snapshot().unwrap();
            for first in [0, 1] {
                let mut image = (*quiet.image).clone();
                let offset = first * 7;
                image.words[offset..].copy_from_slice(&latched[offset..]);
                let incoming = EngineCheckpoint {
                    image: Arc::new(image),
                };
                assert!(matches!(target.restore_checkpoint(&incoming),
                    Err(OcError::State(EngineStateError::InvalidBlockState { block, detail }))
                    if block == subject(first) && detail.contains("positive hold")));
                assert_eq!(
                    target.state_snapshot().unwrap().as_bytes(),
                    before.as_bytes()
                );
                assert_eq!(target.accepted_frame_sequence, 1);
                assert!(!target.frame_tainted && !target.durable_restore_ready);
            }
            target.restore_checkpoint(&clean).unwrap();
            let done = target
                .execute_slots(&target_slots, 1.0, &[Value::Real(0.8)])
                .unwrap();
            assert_eq!(done.sequence(), 2);
            assert_eq!(
                (
                    target.verification_words()[0],
                    target.verification_words()[7]
                ),
                (2, 2)
            );
        }
    }
}

#[test]
fn removing_previous_time_from_an_advanced_image_refuses_atomically() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(sampled_model("CDL.Discrete.UnitDelay", 1.0), None)
        .unwrap();
    advance(&mut engine, 0.0, &INPUTS).unwrap();
    let mut image = (*engine.checkpoint().unwrap().image).clone();
    image.prev_t = None;
    assert_atomic_refusal(
        &mut engine,
        EngineCheckpoint {
            image: Arc::new(image),
        },
    );
}

#[test]
fn invalid_state_errors_bound_hostile_block_identity() {
    let mut graph = sampled_model("CDL.Discrete.UnitDelay", 1.0);
    graph.blocks[0].instance_iri = Some(Arc::from("x".repeat(1024 * 1024)));
    let mut engine = Engine::new();
    engine.build_model_in_memory(graph, None).unwrap();
    advance(&mut engine, 0.0, &INPUTS).unwrap();
    let mut image = (*engine.checkpoint().unwrap().image).clone();
    image.words[4] = 2;
    let error = engine
        .restore_checkpoint(&EngineCheckpoint {
            image: Arc::new(image),
        })
        .unwrap_err();
    let OcError::State(EngineStateError::InvalidBlockState { block, .. }) = error else {
        panic!("invalid state returned the wrong error: {error:?}")
    };
    assert!(block.len() <= 259, "{}", block.len());
}

#[test]
fn a_latch_event_word_with_an_undefined_bit_refuses_atomically() {
    // `Latch` and `Toggle` hold `u`'s previous `w` in bit 0 of word 1 and `clr`'s in bit 1
    // (issue #810). Every other bit is undefined: a restored word above 3 is refused, the
    // engine untouched, and the error names the block and the word.
    for class_path in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let graph = super::state_family_tests::model(class_path, ParamTable::default());
        let entries: Vec<(String, Value)> = graph
            .connectors
            .iter()
            .filter(|connector| connector.dir == Dir::In)
            .map(|connector| {
                (
                    connector.iri.as_deref().unwrap().to_owned(),
                    Value::Boolean(true),
                )
            })
            .collect();
        let entries: Vec<(&str, Value)> = entries
            .iter()
            .map(|(path, value)| (path.as_str(), value.clone()))
            .collect();
        let mut engine = Engine::new();
        engine.build_model_in_memory(graph, None).unwrap();
        advance(&mut engine, 0.0, &entries).unwrap();
        assert_eq!(engine.state.words, [0, 3], "{class_path}");
        let image = (*engine.checkpoint().unwrap().image).clone();
        for hostile in [4u64, 5, 8, 1 << 32, 1 << 63, u64::MAX] {
            let mut bad = image.clone();
            bad.words[1] = hostile;
            let checkpoint = EngineCheckpoint {
                image: Arc::new(bad),
            };
            let error = engine.restore_checkpoint(&checkpoint).unwrap_err();
            let OcError::State(EngineStateError::InvalidBlockState { block, detail }) = error
            else {
                panic!("{class_path} {hostile}: the wrong error: {error:?}")
            };
            assert!(block.contains(class_path), "{block}");
            assert_eq!(
                detail,
                format!("word 1 is not a latch event word (bits 0 and 1 only): {hostile}"),
                "{class_path}"
            );
            assert_atomic_refusal(&mut engine, checkpoint);
        }
        // Each defined word restores.
        for defined in 0..=3u64 {
            let mut good = image.clone();
            good.words[1] = defined;
            engine
                .restore_checkpoint(&EngineCheckpoint {
                    image: Arc::new(good),
                })
                .unwrap_or_else(|error| panic!("{class_path} {defined}: {error:?}"));
            assert_eq!(engine.state.words[1], defined, "{class_path}");
        }
    }
}

/// `Latch(u = SampleTrigger(2 s), clr = Not(SampleTrigger(2 s)))`, its output the model's `y`.
fn negated_sample_latch_document() -> String {
    let m = "http://example.org#held";
    let boolean = r#""S231:isOfDataType": { "@id": "S231:Boolean" }"#;
    let double = "http://www.w3.org/2001/XMLSchema#double";
    let class = "http://example.org#Buildings.Controls.OBC.CDL.Logical";
    format!(
        r#"{{
  "@context": {{ "S231": "http://data.ashrae.org/S231#", "base": "http://example.org#" }},
  "@graph": [
    {{ "@id": "{m}", "@type": "S231:Block", "S231:label": "held",
      "S231:containsBlock": [{{ "@id": "{m}.s" }}, {{ "@id": "{m}.n" }}, {{ "@id": "{m}.lat" }}],
      "S231:hasOutput": {{ "@id": "{m}.y" }} }},
    {{ "@id": "{m}.s", "@type": "{class}.Sources.SampleTrigger", "S231:label": "s",
      "S231:hasParameter": [{{ "@id": "{m}.s.period" }}, {{ "@id": "{m}.s.shift" }}],
      "S231:hasOutput": {{ "@id": "{m}.s.y" }} }},
    {{ "@id": "{m}.s.period", "S231:value": {{ "@value": "2.0", "@type": "{double}" }} }},
    {{ "@id": "{m}.s.shift", "S231:value": {{ "@value": "0.0", "@type": "{double}" }} }},
    {{ "@id": "{m}.n", "@type": "{class}.Not", "S231:label": "n",
      "S231:hasInput": {{ "@id": "{m}.n.u" }}, "S231:hasOutput": {{ "@id": "{m}.n.y" }} }},
    {{ "@id": "{m}.lat", "@type": "{class}.Latch", "S231:label": "lat",
      "S231:hasInput": [{{ "@id": "{m}.lat.u" }}, {{ "@id": "{m}.lat.clr" }}],
      "S231:hasOutput": {{ "@id": "{m}.lat.y" }} }},
    {{ "@id": "{m}.s.y", "@type": "S231:BooleanOutput", {boolean},
      "S231:isConnectedTo": [{{ "@id": "{m}.n.u" }}, {{ "@id": "{m}.lat.u" }}] }},
    {{ "@id": "{m}.n.u", "@type": "S231:BooleanInput", {boolean} }},
    {{ "@id": "{m}.n.y", "@type": "S231:BooleanOutput", {boolean},
      "S231:isConnectedTo": {{ "@id": "{m}.lat.clr" }} }},
    {{ "@id": "{m}.lat.u", "@type": "S231:BooleanInput", {boolean} }},
    {{ "@id": "{m}.lat.clr", "@type": "S231:BooleanInput", {boolean} }},
    {{ "@id": "{m}.lat.y", "@type": "S231:BooleanOutput", {boolean},
      "S231:isConnectedTo": {{ "@id": "{m}.y" }} }},
    {{ "@id": "{m}.y", "@type": "S231:BooleanOutput", {boolean} }}
  ]
}}"#
    )
}

#[test]
fn a_snapshot_from_before_clr_was_stored_clears_once_after_restore_then_follows_the_rule() {
    // A 0.6.0 build before issue #810 wrote `u`'s `w` alone in the latch's second word, so
    // bit 1 (`clr`'s `w`) is clear in its snapshots. Under `clr = Not(SampleTrigger(2 s))` that
    // build held the latch set at an instant (output word 1) with that word 0. Restored here,
    // `clr` true at the next frame meets a stored false and reads as a rise: one clear, as that
    // build cleared at every such frame. Every word written from then on carries `clr`'s `w`,
    // and the latch set at the next instant stays set.
    let latch = |engine: &Engine| {
        let value = engine.get_output("http://example.org#held.y").unwrap();
        matches!(value, Value::Boolean(true))
    };
    let mut engine = Engine::new();
    engine
        .load_cxf(negated_sample_latch_document().as_bytes())
        .unwrap();
    advance(&mut engine, 0.0, &[]).unwrap();
    assert!(latch(&engine), "set at the instant at t = 0");
    let image = (*engine.checkpoint().unwrap().image).clone();
    // The latch's two words: the output, then the event word with `clr`'s bit alone.
    let at: Vec<usize> = (0..image.words.len() - 1)
        .filter(|&i| image.words[i] == 1 && image.words[i + 1] == 2)
        .collect();
    assert_eq!(at.len(), 1, "{:?}", image.words);
    let event_word = at[0] + 1;

    // This build's own state: `clr` was true before every later frame, so nothing clears.
    let mut continued = Vec::new();
    for k in 1..=6 {
        advance(&mut engine, f64::from(k), &[]).unwrap();
        continued.push(latch(&engine));
    }
    assert_eq!(continued, [true; 6]);

    // The earlier build's word for the same state.
    let mut earlier = image.clone();
    earlier.words[event_word] = 0;
    engine
        .restore_checkpoint(&EngineCheckpoint {
            image: Arc::new(earlier),
        })
        .expect("a snapshot with clr's bit clear restores");
    assert!(latch(&engine), "the restored output is the snapshot's");
    let mut restored = Vec::new();
    let mut words = Vec::new();
    for k in 1..=6 {
        advance(&mut engine, f64::from(k), &[]).unwrap();
        restored.push(latch(&engine));
        words.push(engine.state.words[event_word]);
    }
    // 1 s: the one old-style clear. 2 s: set again at the instant. 3 s and 5 s: `clr` true
    // between instants no longer clears, where the earlier build cleared again.
    assert_eq!(restored, [false, true, true, true, true, true]);
    assert_eq!(words, [2; 6], "every word written here carries clr's w");
}

#[test]
fn off_grid_sample_origin_refuses_atomically() {
    for (class, origin) in [
        ("CDL.Discrete.Sampler", 1),
        ("CDL.Discrete.ZeroOrderHold", 1),
        ("CDL.Discrete.FirstOrderHold", 1),
        ("CDL.Discrete.UnitDelay", 2),
    ] {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(sampled_model(class, 1.0), None)
            .unwrap();
        for time in [0.0, 1.0, 2.0] {
            advance(&mut engine, time, &INPUTS).unwrap();
        }
        let mut image = (*engine.checkpoint().unwrap().image).clone();
        image.words[origin] = 0.5f64.to_bits();
        image.words[origin + 1] = 1i64.cast_unsigned();
        assert_atomic_refusal(
            &mut engine,
            EngineCheckpoint {
                image: Arc::new(image),
            },
        );
    }
}

#[test]
fn resigned_future_first_order_history_refuses_durable_restore_atomically() {
    let graph = sampled_model("CDL.Discrete.FirstOrderHold", 1.0);
    let mut source = Engine::new();
    source
        .build_model_in_memory(graph.clone(), Some("urn:test:sampled-model"))
        .unwrap();
    advance(&mut source, 0.0, &INPUTS).unwrap();
    let mut image = (*source.state_snapshot().unwrap().image).clone();
    image.words[3] = f64::MAX.to_bits();
    let bytes = crate::state_codec::encode_snapshot(&image, false).unwrap();
    let corrupted = EngineStateSnapshot::from_bytes(&bytes).unwrap();

    let mut target = Engine::new();
    target
        .build_model_in_memory(graph, Some("urn:test:sampled-model"))
        .unwrap();
    target.halt().unwrap();
    let model = Arc::clone(&target.model);
    let schedule = format!("{:?}", target.schedule);
    let params = format!("{:?}", target.params);
    let io = format!("{:?}", target.io);
    let warnings = format!("{:?}", target.semantic_warnings);
    let values = target.state.values.clone();
    let words = target.state.words.clone();
    let state_t = target.state.t.to_bits();
    let prev_t = target.prev_t.map(f64::to_bits);
    let outputs = output_image(&target);

    assert!(matches!(
        target.restore_state(&corrupted),
        Err(OcError::State(EngineStateError::InvalidBlockState { .. }))
    ));
    assert!(Arc::ptr_eq(&target.model, &model));
    assert_eq!(format!("{:?}", target.schedule), schedule);
    assert_eq!(format!("{:?}", target.params), params);
    assert_eq!(format!("{:?}", target.io), io);
    assert_eq!(format!("{:?}", target.semantic_warnings), warnings);
    assert!(
        target
            .state
            .values
            .iter()
            .zip(&values)
            .all(|(left, right)| left.bit_eq(right))
    );
    assert_eq!(target.state.words, words);
    assert_eq!(target.state.t.to_bits(), state_t);
    assert_eq!(target.prev_t.map(f64::to_bits), prev_t);
    let restored_outputs = output_image(&target);
    assert_eq!(restored_outputs.len(), outputs.len());
    assert!(restored_outputs.iter().zip(&outputs).all(
        |((left_path, left), (right_path, right))| left_path == right_path && left.bit_eq(right)
    ));
    assert_eq!(target.mode(), RunMode::Halted);
    assert!(target.durable_restore_ready);
}

/// Stateless `Add` engine whose clock has been forced to `time`, as a snapshot captured before
/// the frame-time limit existed (or forged) would carry it. Capture itself does not police time.
fn engine_at_forced_clock(time: f64) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_cxf(include_bytes!(
            "../../tests/fixtures/legacy_frame_add.jsonld"
        ))
        .unwrap();
    let entries = [
        ("urn:legacy-frame:a", Value::Real(1.0)),
        ("urn:legacy-frame:b", Value::Real(2.0)),
    ];
    let plan = engine.prepare_frame(0.0, &entries).unwrap();
    engine.execute_frame(plan).unwrap();
    engine.prev_t = Some(time);
    engine.state.t = time;
    engine
}

#[test]
fn restore_refuses_a_clock_beyond_the_frame_time_limit_and_accepts_the_limit() {
    let limit = crate::MAX_FRAME_TIME_MAGNITUDE;
    let above = f64::from_bits(limit.to_bits() + 1);
    for time in [above, -above, f64::MAX, f64::MIN] {
        let source = engine_at_forced_clock(time);
        let snapshot = source.state_snapshot().unwrap();
        let checkpoint = source.checkpoint().unwrap();
        let mut target = Engine::new();
        target
            .load_cxf(include_bytes!(
                "../../tests/fixtures/legacy_frame_add.jsonld"
            ))
            .unwrap();
        let before = target.state_snapshot().unwrap();
        for result in [
            target.restore_state(&snapshot),
            target.restore_checkpoint(&checkpoint),
        ] {
            assert!(
                matches!(
                    result,
                    Err(OcError::State(EngineStateError::InvalidBlockState { ref detail, .. }))
                        if detail == "model time exceeds MAX_FRAME_TIME_MAGNITUDE"
                ),
                "{time:e}: {result:?}"
            );
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        }
    }
    // At the limit itself the clock restores and the engine keeps accepting frames.
    for time in [limit, -limit] {
        let snapshot = engine_at_forced_clock(time).state_snapshot().unwrap();
        let mut target = Engine::new();
        target
            .load_cxf(include_bytes!(
                "../../tests/fixtures/legacy_frame_add.jsonld"
            ))
            .unwrap();
        target.restore_state(&snapshot).unwrap();
        let entries = [
            ("urn:legacy-frame:a", Value::Real(1.0)),
            ("urn:legacy-frame:b", Value::Real(2.0)),
        ];
        let plan = target.prepare_frame(limit, &entries).unwrap();
        target.execute_frame(plan).unwrap();
    }
}
