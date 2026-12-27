//! Arithmetic-portability classification and target descriptor tests.

use std::sync::Arc;

use oce_model::{
    BlockId, BlockInstance, Connector, ConnectorId, Dir, ModelGraph, ParamTable, Value, ValueType,
};

use super::common::advance;
use super::state_images::{SnapshotImage, manifest_of};
use crate::state::Portability;
use crate::{Engine, EngineStateError, EngineStateSnapshot, OcError};

fn matrix_artifact_path(variable: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(std::env::var_os(variable)?);
    Some(if path.is_absolute() {
        path
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    })
}

fn write_matrix_artifact(variable: &str, bytes: &[u8]) {
    if let Some(path) = matrix_artifact_path(variable) {
        std::fs::write(path, bytes).unwrap();
    }
}

fn portable_model() -> ModelGraph {
    let mut model = ModelGraph::new();
    model.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from("CDL.Reals.IntegratorWithReset"),
        inputs: vec![ConnectorId(0), ConnectorId(1), ConnectorId(2)],
        outputs: vec![ConnectorId(3)],
        params: ParamTable::default(),
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:portable-integrator")),
    });
    for (index, value_type) in [
        ValueType::Real,
        ValueType::Real,
        ValueType::Boolean,
        ValueType::Real,
    ]
    .into_iter()
    .enumerate()
    {
        let direction = if index < 3 { Dir::In } else { Dir::Out };
        model.connectors.push(
            Connector::new(
                ConnectorId(index as u32),
                BlockId(0),
                direction,
                value_type,
                index.min(3) as u32,
            )
            .with_iri(format!("urn:test:portable-integrator.c{index}")),
        );
    }
    model.external_inputs = vec![ConnectorId(0), ConnectorId(1), ConnectorId(2)];
    model
}

pub(super) fn target_bound_model() -> ModelGraph {
    let mut model = ModelGraph::new();
    model.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from("CDL.Utilities.SunRiseSet"),
        inputs: Vec::new(),
        outputs: vec![ConnectorId(0), ConnectorId(1), ConnectorId(2)],
        params: ParamTable {
            values: vec![
                (Arc::from("lat"), Value::Real(0.0)),
                (Arc::from("lon"), Value::Real(0.0)),
                (Arc::from("timZon"), Value::Real(0.0)),
            ],
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:sun")),
    });
    for (index, value_type) in [ValueType::Real, ValueType::Real, ValueType::Boolean]
        .into_iter()
        .enumerate()
    {
        model.connectors.push(
            Connector::new(
                ConnectorId(index as u32),
                BlockId(0),
                Dir::Out,
                value_type,
                index as u32,
            )
            .with_iri(format!("urn:test:sun.y{index}")),
        );
    }
    model
}

#[test]
fn target_bound_class_set_is_exactly_pinned() {
    assert_eq!(
        crate::state_manifest::target_bound_classes(),
        [
            "CDL.Psychrometrics.DewPoint_TDryBulPhi",
            "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
            "CDL.Psychrometrics.WetBulb_TDryBulPhi",
            "CDL.Reals.Acos",
            "CDL.Reals.Asin",
            "CDL.Reals.Atan",
            "CDL.Reals.Atan2",
            "CDL.Reals.Cos",
            "CDL.Reals.Exp",
            "CDL.Reals.Log",
            "CDL.Reals.Log10",
            "CDL.Reals.Sin",
            "CDL.Reals.Sources.Sin",
            "CDL.Reals.Tan",
            "CDL.Utilities.SunRiseSet",
        ]
    );
    for class_path in crate::state_manifest::target_bound_classes() {
        assert!(crate::state_manifest::requires_target(class_path));
    }
    assert!(!crate::state_manifest::requires_target("CDL.Reals.Add"));
}

#[test]
fn target_bound_capture_carries_the_compile_target() {
    let mut engine = Engine::with_execution_mode(crate::ExecutionMode::Reference);
    engine
        .build_model_in_memory(target_bound_model(), Some("urn:test:sun-model"))
        .unwrap();
    advance(&mut engine, 0.0, &[]).unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    assert!(matches!(
        snapshot.portability(),
        Portability::TargetBound { arch, os }
            if arch == std::env::consts::ARCH && os == std::env::consts::OS
    ));
    write_matrix_artifact("OCE_TARGET_STATE_OUT", snapshot.as_bytes());
}

#[test]
fn every_target_bound_class_round_trips_policy_and_refuses_each_foreign_target_component() {
    for class in crate::state_manifest::target_bound_classes() {
        let params = match class {
            "CDL.Reals.Sources.Sin" => vec![(Arc::from("freqHz"), Value::Real(1.0))],
            "CDL.Utilities.SunRiseSet" => vec![
                (Arc::from("lat"), Value::Real(0.0)),
                (Arc::from("lon"), Value::Real(0.0)),
                (Arc::from("timZon"), Value::Real(0.0)),
            ],
            _ => Vec::new(),
        };
        let graph = super::state_family_tests::model(class, ParamTable { values: params });
        let mut engine = Engine::with_execution_mode(crate::ExecutionMode::Reference);
        engine
            .build_model_in_memory(graph, Some("urn:test:placement"))
            .unwrap();
        let captured = engine.state_snapshot().unwrap();
        assert_eq!(
            captured.portability(),
            &crate::StatePortability::TargetBound {
                arch: std::env::consts::ARCH.into(),
                os: std::env::consts::OS.into(),
            },
            "{class}"
        );
        for foreign_arch in [false, true] {
            let mut image = SnapshotImage::of(&captured);
            let Portability::TargetBound { arch, os } = &mut image.placement else {
                unreachable!()
            };
            if foreign_arch {
                *arch = "foreign-arch".into();
            } else {
                *os = "foreign-os".into();
            }
            let expected_arch = arch.clone();
            let expected_os = os.clone();
            // The identity the foreign build would have written: its manifest holds its target.
            let mut manifest = manifest_of(&engine);
            manifest.portability = image.placement.clone();
            image.claim(&manifest);
            let parsed = image.decode().unwrap();
            assert_eq!(parsed.portability(), &image.placement);
            assert!(
                matches!(engine.restore_state(&parsed), Err(OcError::State { source: EngineStateError::TargetDomainMismatch { snapshot_arch, snapshot_os, target_arch, target_os } }) if snapshot_arch == expected_arch && snapshot_os == expected_os
                && target_arch == std::env::consts::ARCH && target_os == std::env::consts::OS),
                "{class}"
            );
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                captured.as_bytes(),
                "{class}"
            );
            assert!(engine.durable_restore_ready);
        }
        engine.restore_state(&captured).unwrap();
    }
}

/// No engine writes a placement its own identity contradicts. Bytes that do are refused after the
/// identity matched, and a foreign target before it is looked at.
#[test]
fn a_placement_that_contradicts_the_identity_is_refused_and_changes_nothing() {
    let here = Portability::TargetBound {
        arch: std::env::consts::ARCH.into(),
        os: std::env::consts::OS.into(),
    };
    for (model, forged) in [
        (portable_model(), here),
        (target_bound_model(), Portability::Portable),
    ] {
        let mut engine = Engine::new();
        engine
            .build_model_in_memory(model, Some("urn:test:placement"))
            .unwrap();
        let captured = engine.state_snapshot().unwrap();
        let mut image = SnapshotImage::of(&captured);
        image.placement = forged;
        assert!(matches!(
            engine.restore_state(&image.decode().unwrap()),
            Err(OcError::State { source: EngineStateError::IncompatibleExecution { subject, .. } })
                if subject == "arithmetic portability"
        ));
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            captured.as_bytes()
        );
        assert!(engine.durable_restore_ready);
        engine.restore_state(&captured).unwrap();
    }
}

#[test]
fn portable_engine_snapshot_continues_and_emits_matrix_artifact() {
    let model = portable_model();
    let mut source = Engine::with_execution_mode(crate::ExecutionMode::Reference);
    source
        .build_model_in_memory(model.clone(), Some("urn:test:portable-model"))
        .unwrap();
    let inputs = [
        ("urn:test:portable-integrator.c0", Value::Real(2.0)),
        ("urn:test:portable-integrator.c1", Value::Real(7.0)),
        ("urn:test:portable-integrator.c2", Value::Boolean(false)),
    ];
    advance(&mut source, 0.0, &inputs).unwrap();
    advance(&mut source, 0.25, &inputs).unwrap();

    let snapshot = source.state_snapshot().unwrap();
    assert!(matches!(snapshot.portability(), Portability::Portable));
    assert_eq!(
        manifest_of(&source).portability,
        Portability::Portable,
        "the identity covers the placement"
    );
    let decoded = EngineStateSnapshot::from_bytes(snapshot.as_bytes()).unwrap();
    write_matrix_artifact("OCE_PORTABLE_STATE_OUT", snapshot.as_bytes());

    let mut restored = Engine::with_execution_mode(crate::ExecutionMode::Reference);
    restored
        .build_model_in_memory(model, Some("urn:test:portable-model"))
        .unwrap();
    restored.restore_state(&decoded).unwrap();
    advance(&mut source, 0.5, &inputs).unwrap();
    advance(&mut restored, 0.5, &inputs).unwrap();
    assert_eq!(restored.state.words, source.state.words);
    assert!(
        restored
            .state
            .values
            .iter()
            .zip(&source.state.values)
            .all(|(left, right)| left.bit_eq(right))
    );
}

#[test]
fn foreign_matrix_target_snapshot_refuses_restore_when_supplied() {
    let Some(path) = matrix_artifact_path("OCE_FOREIGN_TARGET_STATE_IN") else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let snapshot = EngineStateSnapshot::from_bytes(&bytes).unwrap();
    let mut target = Engine::with_execution_mode(crate::ExecutionMode::Reference);
    target
        .build_model_in_memory(target_bound_model(), Some("urn:test:sun-model"))
        .unwrap();
    assert!(matches!(
        target.restore_state(&snapshot),
        Err(OcError::State {
            source: EngineStateError::TargetDomainMismatch { .. }
        })
    ));
}
