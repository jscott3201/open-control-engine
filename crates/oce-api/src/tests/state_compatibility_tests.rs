//! Named compatibility matrix: what a restore refuses by identity, the manifests' comparison names.

use std::sync::Arc;

use super::common::*;
use super::state_images::{SnapshotImage, export_of, manifest_of};
use crate::state::{EXECUTION_ABI_REVISION, ExecutionManifest, Portability, WireValueType};
use crate::state_manifest::compare_manifests;
use crate::{EngineCheckpoint, EngineStateError};

fn checkpoint_and_target() -> (EngineCheckpoint, Engine) {
    let mut source = Engine::new();
    source
        .build_model_in_memory(build_accumulator_model().0, None)
        .unwrap();
    let checkpoint = source.checkpoint().unwrap();
    let mut target = Engine::new();
    target
        .build_model_in_memory(build_accumulator_model().0, None)
        .unwrap();
    (checkpoint, target)
}

/// Edit the manifest of a checkpoint's program, which no build has checked. The restore refuses the
/// identity the edited manifest has, and the comparison names `expected_subject`.
fn assert_incompatible(mutate: impl FnOnce(&mut ExecutionManifest), expected_subject: &str) {
    let (mut checkpoint, mut target) = checkpoint_and_target();
    let live = manifest_of(&target);
    let mut edited = live.clone();
    mutate(&mut edited);
    let identity = crate::program_identity::identify(EXECUTION_ABI_REVISION, &edited).unwrap();
    let mut program = (*checkpoint.program).clone();
    program.identity = identity;
    checkpoint.program = Arc::new(program);
    let before = target.state_snapshot().unwrap();
    assert!(
        matches!(
            target.restore_checkpoint(&checkpoint),
            Err(OcError::State { source: EngineStateError::ProgramMismatch { snapshot, target: held } })
                if snapshot.identity == identity && held.identity == before.program_identity()
        ),
        "accepted {expected_subject} mutation"
    );
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
    assert_refused_as_incompatible(
        compare_manifests(&edited, &live).map_err(OcError::from),
        expected_subject,
    );
}

fn assert_refused_as_incompatible(result: Result<(), OcError>, expected_subject: &str) {
    let error = match result {
        Err(error) => error,
        Ok(()) => panic!("accepted {expected_subject} mutation"),
    };
    assert!(matches!(
        error,
        OcError::State { source: EngineStateError::IncompatibleExecution { subject, .. } }
            if subject.contains(expected_subject)
    ));
}

#[test]
fn executable_manifest_differences_report_the_first_named_subject() {
    assert_incompatible(
        |manifest| manifest.blocks[0].class_path.push_str(".Changed"),
        "class",
    );
    assert_incompatible(
        |manifest| manifest.blocks[0].params[0].1 = crate::state::WireValue::Real(2.0f64.to_bits()),
        "parameter",
    );
    assert_incompatible(
        |manifest| {
            let block = manifest
                .blocks
                .iter_mut()
                .find(|block| block.state_revision != 0)
                .unwrap();
            block.state_revision += 1;
        },
        "state revision",
    );
    assert_incompatible(
        |manifest| {
            let block = manifest
                .blocks
                .iter_mut()
                .find(|block| block.state_len != 0)
                .unwrap();
            block.state_len += 1;
        },
        "state length",
    );
    assert_incompatible(
        |manifest| manifest.blocks[1].inputs.swap(0, 1),
        "input binding",
    );
    assert_incompatible(
        |manifest| manifest.connectors[0].value_type = WireValueType::Boolean,
        "connector",
    );
    assert_incompatible(
        |manifest| {
            manifest.connections.pop();
        },
        "connections",
    );
    assert_incompatible(|manifest| manifest.schedule.swap(0, 1), "block schedule");
    assert_incompatible(
        |manifest| {
            let current = manifest.driver_of[0].1.clone();
            let replacement = manifest
                .connectors
                .iter()
                .map(|entry| entry.key.clone())
                .find(|key| key != &current)
                .unwrap();
            manifest.driver_of[0].1 = replacement;
        },
        "driver map",
    );
    assert_incompatible(
        |manifest| {
            manifest
                .external_inputs
                .push(manifest.connectors[0].key.clone());
        },
        "external inputs",
    );
    assert_incompatible(
        |manifest| {
            manifest.boundary_outputs.push((
                "urn:test:changed-boundary".into(),
                manifest.connectors[0].key.clone(),
            ));
        },
        "boundary outputs",
    );
}

/// Only durable bytes carry the revision: a checkpoint never leaves the build that captured it.
#[test]
fn another_execution_abi_revision_is_incompatible() {
    let (checkpoint, mut target) = checkpoint_and_target();
    let mut image = SnapshotImage::of(&checkpoint.to_snapshot().unwrap());
    image.execution_revision += 1;
    // With the identity this build gives the program, and with the one the other revision would.
    assert_refused_as_incompatible(
        target.restore_state(&image.decode().unwrap()),
        "execution-state ABI revision",
    );
    image.claim(&manifest_of(&target));
    assert_refused_as_incompatible(
        target.restore_state(&image.decode().unwrap()),
        "execution-state ABI revision",
    );
}

#[test]
fn enum_member_identity_change_is_incompatible() {
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(
        "CDL.Reals.PID",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Real],
        vec![(
            Arc::from("controllerType"),
            Value::Enum {
                class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                ordinal: 2,
            },
        )],
    );
    let mut model = builder.finish();
    model.blocks[0].instance_iri = Some(Arc::from("urn:test:enum-block"));
    for (index, connector) in model.connectors.iter_mut().enumerate() {
        connector.iri = Some(Arc::from(format!("urn:test:enum-connector:{index}")));
    }
    model.external_inputs = inputs;
    let mut source = Engine::new();
    source
        .build_model_in_memory(model.clone(), Some("urn:test:enum-model"))
        .unwrap();
    let mut image = SnapshotImage::of(&source.state_snapshot().unwrap());
    let mut manifest = manifest_of(&source);
    manifest.enums[0].members.swap(0, 1);
    image.claim(&manifest);
    let mut target = Engine::new();
    target
        .build_model_in_memory(model, Some("urn:test:enum-model"))
        .unwrap();
    assert!(matches!(
        target.restore_state(&image.decode().unwrap()),
        Err(OcError::State { source: EngineStateError::ProgramMismatch { snapshot, .. } })
            if *snapshot.identity.digest() == image.identity
    ));
    let other = export_of(EXECUTION_ABI_REVISION, &manifest).unwrap();
    assert_eq!(other.identity().digest(), &image.identity);
    assert!(matches!(
        other.compare(&target.program_manifest().unwrap()),
        Err(EngineStateError::IncompatibleExecution { subject, .. })
            if subject.contains("enum class")
    ));
}

#[test]
fn a_program_record_rejects_an_enum_parameter_outside_its_canonical_descriptor() {
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(
        "CDL.Reals.PID",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Real],
        vec![(
            Arc::from("controllerType"),
            Value::Enum {
                class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                ordinal: 2,
            },
        )],
    );
    let mut model = builder.finish();
    model.external_inputs = inputs;
    let mut engine = Engine::new();
    engine.build_model_in_memory(model, None).unwrap();
    let Value::Enum { ordinal, .. } =
        &mut Arc::make_mut(&mut engine.model).blocks[0].params.values[0].1
    else {
        panic!("controllerType is an enum")
    };
    *ordinal = 99;

    assert!(matches!(
        record_edited_model(&mut engine),
        Err(EngineStateError::IneligibleModel { .. })
    ));
}

#[test]
fn foreign_target_domain_refuses_before_commit() {
    const MINIMAL_LOOP: &[u8] =
        include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
    let mut source = Engine::new();
    let _ = source.load_cxf(MINIMAL_LOOP).unwrap();
    let mut image = SnapshotImage::of(&source.state_snapshot().unwrap());
    // The target is the first check: another revision and another program do not hide it.
    image.execution_revision += 1;
    image.identity[0] ^= 1;
    image.placement = Portability::TargetBound {
        arch: "foreign-arch".into(),
        os: "foreign-os".into(),
    };
    let mut target = Engine::new();
    let _ = target.load_cxf(MINIMAL_LOOP).unwrap();
    assert!(matches!(
        target.restore_state(&image.decode().unwrap()),
        Err(OcError::State {
            source: EngineStateError::TargetDomainMismatch { .. }
        })
    ));
}
