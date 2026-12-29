//! Resource-bound and bounded-debug tests for state snapshots and program manifests.

use std::sync::Arc;

use oce_model::{
    BlockId, BlockInstance, Connector, ConnectorId, Dir, ModelGraph, ParamTable, Value, ValueType,
};

use super::state_images::{SnapshotImage, exported, manifest_of};
use super::state_portability_tests::target_bound_model;
use crate::state::EXECUTION_ABI_REVISION;
use crate::{Engine, EngineStateError, EngineStateSnapshot, OcError, ProgramManifest};

fn assert_model(message: Arc<str>) -> ModelGraph {
    let mut model = ModelGraph::new();
    model.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from("CDL.Utilities.Assert"),
        inputs: vec![ConnectorId(0)],
        outputs: Vec::new(),
        params: ParamTable {
            values: vec![(Arc::from("message"), Value::String(message))],
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:assert")),
    });
    model.connectors.push(
        Connector::new(ConnectorId(0), BlockId(0), Dir::In, ValueType::Boolean, 0)
            .with_iri("urn:test:assert.u"),
    );
    model.external_inputs.push(ConnectorId(0));
    model
}

/// The assert model with the message `message`. The message is set by a parameter edit after the
/// load: a model loaded with a message this long would be refused for its canonical encoding and
/// for its manifest (issue #815). A `String` edit is the host's own bytes and the one way a loaded
/// program's manifest can grow past what the load counted.
fn engine_with_message(message: Arc<str>) -> Engine {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(assert_model(Arc::from("")), Some("urn:test:resource-model"))
        .unwrap();
    engine.halt().unwrap();
    engine
        .set_param("urn:test:assert.message", Value::String(message))
        .unwrap();
    let _ = engine.resume().unwrap();
    engine
}

/// The message with which a manifest is exactly at the cap is this long.
fn message_at_the_cap() -> usize {
    let short = engine_with_message(Arc::from(""));
    crate::state::MAX_SNAPSHOT_BYTES as usize - short.program_manifest().unwrap().as_bytes().len()
}

#[test]
fn an_export_at_the_cap_round_trips() {
    let exact = engine_with_message(Arc::from("x".repeat(message_at_the_cap())));
    let manifest = exact.program_manifest().unwrap();
    assert_eq!(
        manifest.as_bytes().len() as u64,
        crate::state::MAX_SNAPSHOT_BYTES
    );
    let decoded = ProgramManifest::from_bytes(manifest.as_bytes()).unwrap();
    assert_eq!(decoded.identity(), manifest.identity());
}

/// A manifest `past` bytes over the cap refuses the export and nothing else: each run hashes the
/// whole text several times, so each size has a test of its own (issue #1461).
fn assert_only_the_export_is_refused(past: usize) {
    let mut short = engine_with_message(Arc::from(""));
    let length = short.state_snapshot_len().unwrap();
    super::common::advance_synthetic(&mut short, 0.0).unwrap();
    let state = SnapshotImage::of(&short.state_snapshot().unwrap());

    let mut over = engine_with_message(Arc::from("x".repeat(message_at_the_cap() + past)));
    assert!(matches!(
        over.program_manifest(),
        Err(OcError::State { source: EngineStateError::SnapshotTooLarge { actual_bytes, max_bytes } })
            if actual_bytes == max_bytes + past as u64
    ));
    // The snapshot holds an identity in place of the text, so every capture works, and what
    // it holds differs from the short text's in the identity alone.
    super::common::advance_synthetic(&mut over, 0.0).unwrap();
    let snapshot = over.state_snapshot().unwrap();
    assert_eq!(snapshot.as_bytes().len(), length);
    assert_eq!(over.state_snapshot_len().unwrap(), length);
    let mut image = SnapshotImage::of(&snapshot);
    assert_ne!(image.identity, state.identity);
    image.identity = state.identity;
    assert_eq!(image.encode(), state.encode());
    let mut kept = short.checkpoint().unwrap();
    over.checkpoint_into(&mut kept).unwrap();
    over.restore_checkpoint(&kept).unwrap();
    assert!(matches!(
        short.restore_checkpoint(&kept),
        Err(OcError::State {
            source: EngineStateError::ProgramMismatch { .. }
        })
    ));
}

#[test]
fn one_byte_past_the_cap_refuses_only_the_export() {
    assert_only_the_export_is_refused(1);
}

#[test]
fn a_manifest_of_twice_the_cap_refuses_only_the_export() {
    assert_only_the_export_is_refused(crate::state::MAX_SNAPSHOT_BYTES as usize);
}

#[test]
fn opaque_image_debug_output_is_bounded() {
    let model_id = format!("urn:test:{}", "x".repeat(32 * 1024));
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(ModelGraph::new(), Some(&model_id))
        .unwrap();
    let checkpoint = format!("{:?}", engine.checkpoint().unwrap());
    let snapshot = engine.state_snapshot().unwrap();
    let manifest = engine.program_manifest().unwrap();
    assert_eq!(snapshot.model_id(), &model_id[..256]);
    assert_eq!(manifest.model_id(), &model_id[..256]);
    let snapshot = format!("{snapshot:?}");
    let manifest = format!("{manifest:?}");
    assert!(checkpoint.len() < 256, "{checkpoint}");
    assert!(snapshot.len() < 256, "{snapshot}");
    assert!(manifest.len() < 512, "{manifest}");
    assert!(!checkpoint.contains(&model_id));
    assert!(!snapshot.contains(&model_id));
    assert!(!manifest.contains(&model_id));
}

#[test]
fn a_model_id_is_cut_in_front_of_a_character_that_crosses_the_limit() {
    // The two bytes of the last letter are bytes 256 and 257. A document can name its model so.
    let model_id = format!("urn:{}\u{394}tail", "x".repeat(251));
    assert_eq!(model_id.char_indices().nth(255), Some((255, '\u{394}')));
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(ModelGraph::new(), Some(&model_id))
        .unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    let manifest = engine.program_manifest().unwrap();
    assert_eq!(snapshot.model_id(), &model_id[..255]);
    assert_eq!(manifest.model_id(), &model_id[..255]);
    assert_eq!(
        engine.state_snapshot_len().unwrap(),
        snapshot.as_bytes().len()
    );
    let read = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    assert_eq!(read.model_id(), snapshot.model_id());
}

#[test]
fn the_record_states_the_length_the_encoder_writes_before_and_after_a_frame() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(assert_model(Arc::from("sized")), None)
        .unwrap();
    let mut lengths = Vec::new();
    for frame in [false, true] {
        if frame {
            super::common::advance_synthetic(&mut engine, 0.0).unwrap();
        }
        let checkpoint = engine.checkpoint().unwrap();
        assert_eq!(checkpoint.prev_t.is_some(), frame);
        assert_eq!(
            checkpoint.snapshot_len(),
            checkpoint.to_snapshot().unwrap().as_bytes().len()
        );
        lengths.push(checkpoint.snapshot_len());
    }
    assert_eq!(lengths[0], lengths[1]);
}

#[test]
fn compact_many_block_manifest_round_trips_within_the_decode_budget() {
    let mut model = ModelGraph::new();
    for index in 0..1_000u32 {
        let block = BlockId(index);
        let output = ConnectorId(index);
        model.blocks.push(BlockInstance {
            id: block,
            class_iri: Arc::from("CDL.Reals.Sources.CivilTime"),
            inputs: Vec::new(),
            outputs: vec![output],
            params: ParamTable::default(),
            decl_order: index,
            instance_iri: Some(Arc::from(format!("u:{index:03}"))),
        });
        model.connectors.push(
            Connector::new(output, block, Dir::Out, ValueType::Real, 0)
                .with_iri(format!("v:{index:03}")),
        );
    }
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(model, Some("urn:test:compact-manifest"))
        .unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    let manifest = engine.program_manifest().unwrap();
    ProgramManifest::from_bytes(manifest.as_bytes()).unwrap();
}

#[test]
fn compatibility_diagnostics_bound_large_parameter_values_and_model_ids() {
    let long_id = |text: &str| format!("urn:test:{}", text.repeat(1024 * 1024));
    let load = |text: &str| {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(
                assert_model(Arc::from(text.repeat(1024 * 1024))),
                Some(&long_id(text)),
            )
            .unwrap();
        engine
    };
    let source = load("x");
    let mut target = load("y");
    let error = target
        .restore_checkpoint(&source.checkpoint().unwrap())
        .unwrap_err();
    let OcError::State {
        source:
            EngineStateError::ProgramMismatch {
                snapshot,
                target: held,
            },
    } = &error
    else {
        panic!("parameter mismatch returned the wrong error: {error:?}")
    };
    assert_eq!(snapshot.model_id, long_id("x")[..256]);
    assert_eq!(held.model_id, long_id("y")[..256]);
    assert!(error.to_string().len() < 1024, "{error}");

    let was = source.program_manifest().unwrap();
    let error = was
        .compare(&target.program_manifest().unwrap())
        .unwrap_err();
    let EngineStateError::IncompatibleExecution {
        subject,
        snapshot,
        target,
    } = error
    else {
        panic!("parameter mismatch returned the wrong error: {error:?}")
    };
    assert!(subject.len() <= 259, "{subject}");
    assert!(snapshot.len() <= 259);
    assert!(target.len() <= 259);
}

#[test]
fn hostile_placement_texts_are_bounded_before_they_are_read() {
    let mut target = Engine::new();
    target
        .build_model_in_memory(target_bound_model(), Some("urn:test:sun-model"))
        .unwrap();
    let mut image = SnapshotImage::of(&target.state_snapshot().unwrap());
    for length in [33, 1024 * 1024] {
        image.placement = crate::StatePortability::TargetBound {
            arch: "x".repeat(length),
            os: "foreign-os".into(),
        };
        let EngineStateError::MalformedSnapshot { offset, detail } = image.decode().unwrap_err()
        else {
            panic!("a placement text past its bound returned the wrong error")
        };
        assert_eq!(offset as usize, super::state_images::PLACEMENT + 1);
        assert_eq!(
            detail,
            format!("placement architecture is {length} bytes long, outside 1 to 32")
        );
    }
    // The longest that decode leave a bounded refusal behind them.
    image.placement = crate::StatePortability::TargetBound {
        arch: "x".repeat(32),
        os: "y".repeat(32),
    };
    let OcError::State {
        source:
            EngineStateError::TargetDomainMismatch {
                snapshot_arch,
                snapshot_os,
                target_arch,
                target_os,
            },
    } = target.restore_state(&image.decode().unwrap()).unwrap_err()
    else {
        panic!("foreign target returned the wrong error")
    };
    assert_eq!((snapshot_arch.len(), snapshot_os.len()), (32, 32));
    assert_eq!(target_arch, std::env::consts::ARCH);
    assert_eq!(target_os, std::env::consts::OS);
}

#[test]
fn malformed_diagnostics_bound_hostile_enum_class_paths() {
    let mut source = Engine::new();
    source
        .build_model_in_memory(target_bound_model(), Some("urn:test:sun-model"))
        .unwrap();
    let mut manifest = manifest_of(&source);
    manifest.blocks[0].params[0].1 = crate::state::WireValue::Enum {
        class_path: "x".repeat(1024 * 1024),
        ordinal: 1,
    };
    let EngineStateError::MalformedSnapshot { detail, .. } =
        ProgramManifest::from_bytes(&exported(EXECUTION_ABI_REVISION, &manifest)).unwrap_err()
    else {
        panic!("unknown enum descriptor returned the wrong error")
    };
    assert!(
        detail.starts_with("unknown enum value class 'xxx"),
        "{detail}"
    );
    assert!(detail.len() <= 320, "{}", detail.len());
}
