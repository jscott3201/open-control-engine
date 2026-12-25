//! Checkpoint and durable snapshot continuation tests.

use super::common::*;
use crate::{EngineStateError, EngineStateSnapshot};

const MINIMAL_LOOP: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const LOOP_INPUTS: [(&str, Value); 1] = [("http://example.org#MinLoop.uSet", Value::Real(0.0))];

pub(super) fn sampled_model(class_path: &str, period: f64) -> ModelGraph {
    let mut model = ModelGraph::new();
    let block = BlockId(0);
    let parameter = if class_path == "CDL.Logical.Sources.SampleTrigger" {
        "period"
    } else {
        "samplePeriod"
    };
    let mut inputs = Vec::new();
    if class_path != "CDL.Logical.Sources.SampleTrigger" {
        inputs.push(ConnectorId(0));
        model.connectors.push(Connector::new(
            ConnectorId(0),
            block,
            Dir::In,
            ValueType::Real,
            0,
        ));
        model.external_inputs.push(ConnectorId(0));
    }
    let output = ConnectorId(model.connectors.len() as u32);
    let output_type = if class_path == "CDL.Logical.Sources.SampleTrigger" {
        ValueType::Boolean
    } else {
        ValueType::Real
    };
    model.connectors.push(Connector::new(
        output,
        block,
        Dir::Out,
        output_type,
        output.0,
    ));
    model.blocks.push(BlockInstance {
        id: block,
        class_iri: Arc::from(class_path),
        inputs,
        outputs: vec![output],
        params: ParamTable {
            values: vec![(Arc::from(parameter), Value::Real(period))],
        },
        decl_order: 0,
        instance_iri: None,
    });
    identified(model)
}

#[test]
fn capture_requires_a_loaded_model() {
    let engine = Engine::new();
    assert!(matches!(
        engine.checkpoint(),
        Err(OcError::State(EngineStateError::NoLoadedModel))
    ));
    assert!(matches!(
        engine.state_snapshot(),
        Err(OcError::State(EngineStateError::NoLoadedModel))
    ));
}

#[test]
fn checkpoint_rewinds_and_replays_a_hand_built_stateful_model() {
    let (model, add_output, _, _) = build_accumulator_model();
    let mut engine = Engine::new();
    engine.build_model_in_memory(model, None).unwrap();
    advance(&mut engine, 0.0, &[]).unwrap();
    advance(&mut engine, 1.0, &[]).unwrap();
    let checkpoint = engine.checkpoint().unwrap();

    advance(&mut engine, 2.0, &[]).unwrap();
    let expected = engine.state.values[add_output.0 as usize].clone();
    advance(&mut engine, 3.0, &[]).unwrap();
    engine.restore_checkpoint(&checkpoint).unwrap();
    advance(&mut engine, 2.0, &[]).unwrap();
    let replayed = engine.state.values[add_output.0 as usize].clone();

    assert!(replayed.bit_eq(&expected));
    assert_eq!(engine.state.t.to_bits(), 2.0f64.to_bits());
    assert_eq!(engine.prev_t.map(f64::to_bits), Some(2.0f64.to_bits()));
}

#[test]
fn one_checkpoint_branches_into_independently_loaded_engines() {
    let mut builder = Mb::new();
    let (_, inputs, outputs) = builder.block(
        "CDL.Reals.IntegratorWithReset",
        &[ValueType::Real, ValueType::Real, ValueType::Boolean],
        &[ValueType::Real],
        Vec::new(),
    );
    let mut model = builder.finish();
    model.external_inputs = inputs;
    let mut source = Engine::new();
    source.build_model_in_memory(model.clone(), None).unwrap();
    let checkpoint = source.checkpoint().unwrap();

    let mut left = Engine::new();
    left.build_model_in_memory(model.clone(), None).unwrap();
    let mut right = Engine::new();
    right.build_model_in_memory(model, None).unwrap();
    left.restore_checkpoint(&checkpoint).unwrap();
    right.restore_checkpoint(&checkpoint).unwrap();

    let inputs = |value| {
        [
            ("conn#0", Value::Real(value)),
            ("conn#1", Value::Real(0.0)),
            ("conn#2", Value::Boolean(false)),
        ]
    };
    advance(&mut left, 0.0, &inputs(1.0)).unwrap();
    advance(&mut right, 0.0, &inputs(2.0)).unwrap();
    let left_initial = left.state.values[outputs[0].0 as usize].clone();
    let right_initial = right.state.values[outputs[0].0 as usize].clone();
    assert!(left_initial.bit_eq(&right_initial));
    advance(&mut left, 1.0, &inputs(1.0)).unwrap();
    advance(&mut right, 1.0, &inputs(2.0)).unwrap();
    advance(&mut left, 2.0, &inputs(1.0)).unwrap();
    advance(&mut right, 2.0, &inputs(2.0)).unwrap();
    let left_value = left.state.values[outputs[0].0 as usize].clone();
    let right_value = right.state.values[outputs[0].0 as usize].clone();
    assert!(!left_value.bit_eq(&right_value));
    advance(&mut left, 3.0, &inputs(1.0)).unwrap();
    assert_eq!(right.state.t.to_bits(), 2.0f64.to_bits());
}

#[test]
fn anonymous_hand_built_model_is_refused_at_load() {
    // Until issue #817 this model loaded and only its snapshot was refused; a model with no
    // content id and no durable snapshot is now refused by the load itself, at its first unnamed
    // block, and the engine stays unloaded.
    let mut model = build_accumulator_model().0;
    for block in &mut model.blocks {
        block.instance_iri = None;
    }
    for connector in &mut model.connectors {
        connector.iri = None;
    }
    let mut engine = Engine::new();
    let error = engine
        .build_model_in_memory(model, None)
        .expect_err("an anonymous model has no content id");
    assert!(
        matches!(
            error,
            OcError::ContentId(crate::ContentIdError::UnnamedBlock { block: 0 })
        ),
        "{error:?}"
    );
    assert!(matches!(
        engine.state_snapshot(),
        Err(OcError::State(EngineStateError::NoLoadedModel))
    ));
    assert!(matches!(
        engine.content_id(),
        Err(OcError::State(EngineStateError::NoLoadedModel))
    ));
}

#[test]
fn only_local_checkpoints_can_key_an_unnamed_block_and_connector() {
    use crate::state::BlockKey;

    let mut engine = Engine::new();
    engine.load_cxf(MINIMAL_LOOP).unwrap();
    // Bypass admission one identity at a time, so neither durable refusal masks the other.
    let model = Arc::make_mut(&mut engine.model);
    let connector = model.blocks[0].outputs[0];
    model.connectors[connector.0 as usize].iri = None;
    assert!(matches!(
        record_edited_model(&mut engine, true),
        Err(EngineStateError::IneligibleModel { detail, .. })
            if detail == "durable connector has no authored host-visible path"
    ));
    Arc::make_mut(&mut engine.model).blocks[0].instance_iri = None;
    assert!(matches!(
        record_edited_model(&mut engine, true),
        Err(EngineStateError::IneligibleModel { detail, .. })
            if detail == "durable block has no authored identity"
    ));
    record_edited_model(&mut engine, false).unwrap();
    let checkpoint = engine.checkpoint().unwrap();
    assert!(matches!(
        checkpoint.to_snapshot(),
        Err(EngineStateError::IneligibleModel { detail, .. })
            if detail == "dense block identity is checkpoint-only"
    ));
    let manifest = &checkpoint.program.manifest;
    let block = manifest
        .blocks
        .iter()
        .find(|b| b.key == BlockKey::Dense(0))
        .unwrap();
    let row = manifest
        .connectors
        .iter()
        .find(|c| c.key == block.outputs[0])
        .unwrap();
    assert_eq!(row.path.as_ref(), format!("conn#{}", connector.0));
    engine.restore_checkpoint(&checkpoint).unwrap();
}

#[test]
fn durable_restore_refuses_an_advanced_target() {
    let mut source = Engine::new();
    source.load_cxf(MINIMAL_LOOP).unwrap();
    let snapshot = source.state_snapshot().unwrap();

    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    advance(&mut target, 0.0, &LOOP_INPUTS).unwrap();
    assert!(matches!(
        target.restore_state(&snapshot),
        Err(OcError::State(EngineStateError::DurableTargetAdvanced))
    ));
}

#[test]
fn checksum_corruption_is_typed() {
    let mut engine = Engine::new();
    engine.load_cxf(MINIMAL_LOOP).unwrap();
    let mut bytes = engine.state_snapshot().unwrap().into_bytes();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x80;
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::IntegrityMismatch { .. })
    ));
}

#[test]
fn every_g36_fixture_captures_before_and_after_its_first_tick() {
    let fixture_dir = format!(
        "{}/../oce-cxf/tests/fixtures/g36",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut fixtures = std::fs::read_dir(fixture_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonld")
        })
        .collect::<Vec<_>>();
    fixtures.sort();
    assert_eq!(fixtures.len(), 47);

    for fixture in fixtures {
        let bytes = std::fs::read(&fixture).unwrap();
        let mut engine = Engine::new();
        engine
            .load_cxf(&bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", fixture.display()));
        let initial = engine
            .state_snapshot()
            .unwrap_or_else(|error| panic!("{} initial: {error}", fixture.display()));
        EngineStateSnapshot::from_bytes(initial.as_bytes())
            .unwrap_or_else(|error| panic!("{} initial decode: {error}", fixture.display()));
        advance_synthetic(&mut engine, 0.0)
            .unwrap_or_else(|error| panic!("{} tick: {error}", fixture.display()));
        let advanced = engine
            .state_snapshot()
            .unwrap_or_else(|error| panic!("{} advanced: {error}", fixture.display()));
        EngineStateSnapshot::from_bytes(advanced.as_bytes())
            .unwrap_or_else(|error| panic!("{} advanced decode: {error}", fixture.display()));
    }
}

#[test]
fn sampled_clocks_refuse_unrepresentable_time_before_mutation() {
    for class_path in [
        "CDL.Discrete.Sampler",
        "CDL.Discrete.ZeroOrderHold",
        "CDL.Discrete.FirstOrderHold",
        "CDL.Discrete.UnitDelay",
        "CDL.Logical.Sources.SampleTrigger",
    ] {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(sampled_model(class_path, 1.0), None)
            .unwrap();
        let words = engine.state.words.clone();
        let values = engine.state.values.clone();
        let error = engine.prepare_frame(1.0e305, &[]).unwrap_err();
        assert!(
            matches!(error, OcError::ModelTimeUnrepresentable { now } if now == 1.0e305),
            "{class_path}: {error:?}"
        );
        assert_eq!(engine.state.words, words, "{class_path}");
        assert!(
            engine
                .state
                .values
                .iter()
                .zip(&values)
                .all(|(left, right)| left.bit_eq(right)),
            "{class_path}"
        );
        assert_eq!(engine.prev_t, None, "{class_path}");
        assert!(engine.durable_restore_ready, "{class_path}");
    }
}

#[test]
fn initialized_max_period_clocks_accept_the_maximum_frame_time() {
    for class_path in [
        "CDL.Discrete.Sampler",
        "CDL.Discrete.ZeroOrderHold",
        "CDL.Discrete.FirstOrderHold",
        "CDL.Discrete.UnitDelay",
        "CDL.Logical.Sources.SampleTrigger",
    ] {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(sampled_model(class_path, f64::MAX), None)
            .unwrap();
        let inputs = if class_path == "CDL.Logical.Sources.SampleTrigger" {
            vec![]
        } else {
            vec![("conn#0", Value::Real(0.0))]
        };
        advance(&mut engine, 0.0, &inputs).unwrap();
        let max = crate::MAX_FRAME_TIME_MAGNITUDE;
        advance(&mut engine, max, &inputs).unwrap_or_else(|error| panic!("{class_path}: {error}"));
        assert_eq!(engine.prev_t.map(f64::to_bits), Some(max.to_bits()));
        engine
            .checkpoint()
            .unwrap_or_else(|error| panic!("{class_path}: {error}"));
    }
}

#[test]
fn unrepresentable_preparation_time_preserves_the_prior_run() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(sampled_model("CDL.Discrete.Sampler", 1.0), None)
        .unwrap();
    advance(&mut engine, 1.0, &[("conn#0", Value::Real(0.0))]).unwrap();
    let words = engine.state.words.clone();
    let state_t = engine.state.t.to_bits();
    let prev_t = engine.prev_t.map(f64::to_bits);
    assert!(matches!(
        engine.prepare_frame(1.0e305, &[("conn#0", Value::Real(0.0))]),
        Err(OcError::ModelTimeUnrepresentable { .. })
    ));
    assert_eq!(engine.state.words, words);
    assert_eq!(engine.state.t.to_bits(), state_t);
    assert_eq!(engine.prev_t.map(f64::to_bits), prev_t);
}

fn minimal_loop_snapshot() -> EngineStateSnapshot {
    let mut source = Engine::new();
    source.load_cxf(MINIMAL_LOOP).unwrap();
    advance(&mut source, 0.0, &LOOP_INPUTS).unwrap();
    source.state_snapshot().unwrap()
}

fn authored_empty_snapshot() -> EngineStateSnapshot {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(ModelGraph::new(), Some("urn:test:empty-model"))
        .unwrap();
    engine.state_snapshot().unwrap()
}

#[test]
fn read_only_lifecycle_calls_keep_the_durable_restore_window_open() {
    let snapshot = minimal_loop_snapshot();
    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    target.state_snapshot().unwrap();
    target.checkpoint().unwrap();
    target.halt().unwrap();
    target.resume().unwrap();
    target.halt().unwrap();
    target.restore_state(&snapshot).unwrap();
    assert_eq!(target.mode(), RunMode::Halted);
}

#[test]
fn refused_inputs_and_time_keep_the_durable_restore_window_open() {
    let snapshot = minimal_loop_snapshot();
    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    assert!(matches!(
        target.prepare_frame(0.0, &[("missing", Value::Real(1.0))]),
        Err(OcError::FrameUnknownInput { .. })
    ));
    assert!(matches!(
        target.prepare_frame(
            0.0,
            &[("http://example.org#MinLoop.uSet", Value::Boolean(true))]
        ),
        Err(OcError::InputType(_))
    ));
    assert!(matches!(
        target.prepare_frame(f64::NAN, &LOOP_INPUTS),
        Err(OcError::NonFiniteTime { .. })
    ));
    target.restore_state(&snapshot).unwrap();
}

#[test]
fn mutation_boundaries_close_the_durable_restore_window() {
    let snapshot = minimal_loop_snapshot();

    let mut input_target = Engine::new();
    input_target.load_cxf(MINIMAL_LOOP).unwrap();
    let prepared = input_target.prepare_frame(0.0, &LOOP_INPUTS).unwrap();
    assert!(
        input_target.durable_restore_ready,
        "preparation is not a mutation"
    );
    input_target.execute_frame(prepared).unwrap();
    assert!(matches!(
        input_target.restore_state(&snapshot),
        Err(OcError::State(EngineStateError::DurableTargetAdvanced))
    ));

    let mut resume_target = Engine::new();
    resume_target.load_cxf(MINIMAL_LOOP).unwrap();
    resume_target.halt().unwrap();
    resume_target
        .set_param("http://example.org#MinLoop.con.k", Value::Real(3.0))
        .unwrap();
    resume_target.resume().unwrap();
    assert!(matches!(
        resume_target.restore_state(&snapshot),
        Err(OcError::State(EngineStateError::DurableTargetAdvanced))
    ));

    let mut checkpoint_target = Engine::new();
    checkpoint_target.load_cxf(MINIMAL_LOOP).unwrap();
    let checkpoint = checkpoint_target.checkpoint().unwrap();
    checkpoint_target.restore_checkpoint(&checkpoint).unwrap();
    assert!(matches!(
        checkpoint_target.restore_state(&snapshot),
        Err(OcError::State(EngineStateError::DurableTargetAdvanced))
    ));
}

#[test]
fn pending_parameter_edits_take_precedence_over_restore_readiness() {
    let snapshot = minimal_loop_snapshot();
    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    target.halt().unwrap();
    target
        .set_param("http://example.org#MinLoop.con.k", Value::Real(3.0))
        .unwrap();
    assert!(matches!(
        target.state_snapshot(),
        Err(OcError::State(EngineStateError::PendingParameterEdits))
    ));
    assert!(matches!(
        target.restore_state(&snapshot),
        Err(OcError::State(EngineStateError::PendingParameterEdits))
    ));
}

#[test]
fn failed_reload_preserves_the_prior_durable_restore_window() {
    let snapshot = minimal_loop_snapshot();
    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    assert!(target.load_cxf(b"not json").is_err());
    target.restore_state(&snapshot).unwrap();
}

#[test]
fn a_successfully_loaded_empty_model_is_capture_eligible() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(ModelGraph::new(), None)
        .unwrap();
    engine.checkpoint().unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
}

#[test]
fn checkpoint_refusal_is_bit_atomic() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(sampled_model("CDL.Discrete.UnitDelay", 1.0), None)
        .unwrap();
    advance(&mut engine, 0.0, &[("conn#0", Value::Real(0.0))]).unwrap();
    engine.halt().unwrap();
    let mut corrupted = engine.checkpoint().unwrap();
    corrupted.words[4] = 2;
    let words = engine.state.words.clone();
    let values = engine.state.values.clone();
    let state_t = engine.state.t.to_bits();
    let prev_t = engine.prev_t.map(f64::to_bits);
    let outputs = output_image(&engine);
    let ready = engine.durable_restore_ready;

    assert!(matches!(
        engine.restore_checkpoint(&corrupted),
        Err(OcError::State(EngineStateError::InvalidBlockState { .. }))
    ));
    assert_eq!(engine.state.words, words);
    assert!(
        engine
            .state
            .values
            .iter()
            .zip(&values)
            .all(|(left, right)| left.bit_eq(right))
    );
    assert_eq!(engine.state.t.to_bits(), state_t);
    assert_eq!(engine.prev_t.map(f64::to_bits), prev_t);
    assert_eq!(output_image(&engine).len(), outputs.len());
    assert!(output_image(&engine).iter().zip(&outputs).all(
        |((left_path, left), (right_path, right))| left_path == right_path && left.bit_eq(right)
    ));
    assert_eq!(engine.mode(), RunMode::Halted);
    assert_eq!(engine.durable_restore_ready, ready);
}

#[test]
fn connection_vector_permutation_does_not_change_execution_identity() {
    let (model, _, _, _) = build_accumulator_model();
    let mut permuted = model.clone();
    permuted.connections.reverse();
    let mut left = Engine::new();
    left.build_model_in_memory(model, None).unwrap();
    let mut right = Engine::new();
    right.build_model_in_memory(permuted, None).unwrap();
    let left = left.checkpoint().unwrap();
    let right = right.checkpoint().unwrap();
    assert_eq!(
        left.program.fingerprint().unwrap(),
        right.program.fingerprint().unwrap()
    );
    assert_eq!(left.program.manifest, right.program.manifest);
}

#[test]
fn diagnostic_model_identity_is_not_an_execution_compatibility_key() {
    let snapshot = minimal_loop_snapshot();
    let mut target = Engine::new();
    target.load_cxf(MINIMAL_LOOP).unwrap();
    let checkpoint = target.checkpoint().unwrap();
    target.model_id = DomainKey::new("urn:test:different-diagnostic-model-id");
    record_edited_model(&mut target, true).unwrap();
    assert_ne!(
        target.program().unwrap().model_id,
        checkpoint.program.model_id
    );
    target.restore_state(&snapshot).unwrap();
    target.restore_checkpoint(&checkpoint).unwrap();
}

#[test]
fn changed_parameter_refuses_checkpoint_restore() {
    let mut source = Engine::new();
    source
        .build_model_in_memory(build_accumulator_model().0, None)
        .unwrap();
    let checkpoint = source.checkpoint().unwrap();

    let (mut changed, _, _, _) = build_accumulator_model();
    changed.blocks[0].params.values[0].1 = Value::Real(2.0);
    let mut target = Engine::new();
    target.build_model_in_memory(changed, None).unwrap();
    assert!(matches!(
        target.restore_checkpoint(&checkpoint),
        Err(OcError::State(
            EngineStateError::IncompatibleExecution { .. }
        ))
    ));
}

#[test]
fn decoder_size_cap_precedes_header_validation() {
    let exact = vec![0; crate::state::MAX_SNAPSHOT_BYTES as usize];
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&exact),
        Err(EngineStateError::MalformedSnapshot { .. })
    ));
    let over = vec![0; crate::state::MAX_SNAPSHOT_BYTES as usize + 1];
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&over),
        Err(EngineStateError::SnapshotTooLarge {
            actual_bytes,
            max_bytes
        }) if actual_bytes == max_bytes + 1
    ));
}

#[test]
fn decoder_size_cap_precedes_the_engine_version_check() {
    // A header of another engine version in front of a buffer at the cap and one byte past it:
    // the cap refuses the longer one by size, and the version refuses the other without reading
    // the 64 MiB behind it (its length field and trailer are both wrong).
    let other = oce_graph::blob::EngineVersion {
        minor: oce_graph::blob::ENGINE_VERSION.minor.wrapping_add(1),
        ..oce_graph::blob::ENGINE_VERSION
    };
    let mut bytes = authored_empty_snapshot().into_bytes();
    bytes[18..20].copy_from_slice(&other.minor.to_le_bytes());
    bytes.resize(crate::state::MAX_SNAPSHOT_BYTES as usize, 0xff);
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::EngineVersionMismatch { found, expected })
            if found == other && expected == oce_graph::blob::ENGINE_VERSION
    ));
    bytes.push(0xff);
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::SnapshotTooLarge {
            actual_bytes,
            max_bytes
        }) if actual_bytes == max_bytes + 1
    ));
}

#[test]
fn empty_authored_model_has_pinned_durable_bytes_and_fingerprint() {
    let snapshot = authored_empty_snapshot();
    let bytes = snapshot.into_bytes();
    let fingerprint = u128::from_le_bytes(bytes[30..46].try_into().unwrap());
    let actual = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    // Both pins carry the engine version (the header field, and the fingerprint and trailer that
    // cover it), so they move with every workspace version bump: these are for 0.14.0.
    assert_eq!(
        fingerprint,
        5_001_633_975_880_226_642_031_197_641_092_310_678
    );
    assert_eq!(
        actual,
        "4f43455354415400010000000100000000000e0000007e0000000000000096262b75b204597c20a4be179847c3031400000075726e3a746573743a656d7074792d6d6f64656c0000000000000000002d0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000070a7f96a32dda8961b06eb9072490470"
    );
}
