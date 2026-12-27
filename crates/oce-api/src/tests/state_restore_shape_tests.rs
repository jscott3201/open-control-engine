//! Snapshots whose identity is the target's and whose payload is not of the target's shape. No
//! engine writes one: a program fixes how many values it has, of which types, and how many words.
//! Forged bytes can say otherwise, and every restore of them is refused with the engine unchanged.

use std::sync::Arc;

use oce_model::{Attrs, EnumClassId, ParamTable, Value, ValueType, enum_descriptor};

use super::common::{advance_synthetic, rp};
use super::state_family_tests;
use super::state_images::SnapshotImage;
use crate::diagnostics::{DiagnosticCapture, DiagnosticStage};
use crate::state_codec::SnapshotValue;
use crate::{Engine, EngineStateError, ExecutionMode, OcError};

const MINIMAL_LOOP: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// Restore `image` into `target`, which refuses it, keeps its state and its restore window, and
/// takes `sound` afterwards.
fn refused(target: &mut Engine, image: &SnapshotImage, sound: &SnapshotImage) -> EngineStateError {
    let snapshot = image.decode().expect("every payload here decodes");
    let before = target.state_snapshot().unwrap().into_bytes();
    let error = match target.restore_state(&snapshot) {
        Err(OcError::State { source: error }) => error,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), before);
    assert!(target.durable_restore_ready);
    target.restore_state(&sound.decode().unwrap()).unwrap();
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), sound.encode());
    error
}

fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(MINIMAL_LOOP).unwrap();
    engine
}

/// The loop's state after one frame.
fn sound(mode: ExecutionMode) -> SnapshotImage {
    let mut source = loaded(mode);
    advance_synthetic(&mut source, 1.0).unwrap();
    SnapshotImage::of(&source.state_snapshot().unwrap())
}

#[test]
fn another_number_of_values_is_refused_by_the_count() {
    for mode in MODES {
        let sound = sound(mode);
        let held = sound.values.len();
        for count in [0, held - 1, held + 1, 2 * held] {
            let mut image = sound.clone();
            image.values.resize(count, SnapshotValue::Real(0));
            match refused(&mut loaded(mode), &image, &sound) {
                EngineStateError::IncompatibleExecution {
                    subject,
                    snapshot,
                    target,
                } => {
                    assert_eq!(subject, "connector value count");
                    assert_eq!((snapshot, target), (count.to_string(), held.to_string()));
                }
                other => panic!("{count} values: {other:?}"),
            }
        }
    }
}

#[test]
fn a_value_of_another_type_is_refused_by_its_connector() {
    for mode in MODES {
        let sound = sound(mode);
        let engine = loaded(mode);
        // The manifest's order, which the paths of the refusals must follow.
        let paths: Vec<String> = super::state_images::manifest_of(&engine)
            .connectors
            .iter()
            .map(|connector| connector.path.to_string())
            .collect();
        assert_eq!(paths.len(), sound.values.len());
        for (at, path) in paths.iter().enumerate() {
            let held = sound.values[at].type_name();
            for (value, name) in [
                (SnapshotValue::Real(0), "Real"),
                (SnapshotValue::Integer(0), "Integer"),
                (SnapshotValue::Boolean(true), "Boolean"),
                (SnapshotValue::Enum(1), "Enum"),
            ] {
                if name == held {
                    continue;
                }
                let mut image = sound.clone();
                image.values[at] = value;
                match refused(&mut loaded(mode), &image, &sound) {
                    EngineStateError::IncompatibleExecution {
                        subject,
                        snapshot,
                        target,
                    } => {
                        assert_eq!(subject, format!("connector {path}"));
                        assert_eq!((snapshot.as_str(), target.as_str()), (name, held));
                    }
                    other => panic!("{path} {name}: {other:?}"),
                }
            }
        }
    }
}

#[test]
fn another_number_of_state_words_is_an_invalid_state() {
    for mode in MODES {
        let sound = sound(mode);
        let held = sound.words.len();
        assert!(held > 0);
        for count in [0, held - 1, held + 1] {
            let mut image = sound.clone();
            image.words.resize(count, 0);
            match refused(&mut loaded(mode), &image, &sound) {
                EngineStateError::InvalidBlockState { block, detail } => {
                    assert_eq!(block, "<engine>");
                    assert!(detail.starts_with("state word count"), "{detail}");
                }
                other => panic!("{count} words: {other:?}"),
            }
        }
    }
}

/// Both counts are compared before the first value is read, so a payload of another size costs a
/// restore nothing that grows with it.
#[test]
fn both_counts_are_refused_before_a_value_of_another_type() {
    for mode in MODES {
        let sound = sound(mode);
        let mut image = sound.clone();
        image.values[0] = SnapshotValue::Enum(1);
        image.words.push(0);
        match refused(&mut loaded(mode), &image, &sound) {
            EngineStateError::InvalidBlockState { detail, .. } => {
                assert!(detail.starts_with("state word count"), "{detail}");
            }
            other => panic!("the word count is compared after a value: {other:?}"),
        }
        image.values.push(SnapshotValue::Real(0));
        match refused(&mut loaded(mode), &image, &sound) {
            EngineStateError::IncompatibleExecution { subject, .. } => {
                assert_eq!(subject, "connector value count");
            }
            other => panic!("the value count is not compared first: {other:?}"),
        }
    }
}

/// An ordinal decodes unless it is 0, because the bytes do not say which class it is of. The
/// restore refuses one outside the class of its connector.
#[test]
fn an_enumeration_ordinal_outside_its_connectors_class_is_an_invalid_state() {
    let class = EnumClassId::SIMPLE_CONTROLLER;
    let members = enum_descriptor(class).unwrap().members.len() as u32;
    let parameters = ParamTable {
        values: vec![rp("samplePeriod", 1.0)],
    };
    let mut model = state_family_tests::model("CDL.Discrete.UnitDelay", parameters);
    // No registered class has an enumeration port. An input of the graph stands in for one: no
    // frame runs here, and a load does not compare its type with the port's.
    let at = model.external_inputs[0];
    let connector = &mut model.connectors[at.0 as usize];
    connector.value_type = ValueType::Enum(class);
    connector.attrs = Attrs::default_for(connector.value_type);
    let path: Arc<str> = connector.iri.clone().unwrap();
    let load = |mode| {
        let mut engine = Engine::with_execution_mode(mode);
        let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Validation);
        engine
            .build_validated_model_in_memory(model.clone(), None, Vec::new(), &mut capture)
            .unwrap();
        engine
    };
    for mode in MODES {
        let source = load(mode);
        let mut sound = SnapshotImage::of(&source.state_snapshot().unwrap());
        let slot = super::state_images::manifest_of(&source)
            .connectors
            .iter()
            .position(|connector| *connector.path == *path)
            .unwrap();
        assert!(matches!(sound.values[slot], SnapshotValue::Enum(_)));
        sound.values[slot] = SnapshotValue::Enum(members);
        for ordinal in [members + 1, u32::MAX] {
            let mut image = sound.clone();
            image.values[slot] = SnapshotValue::Enum(ordinal);
            let mut target = load(mode);
            match refused(&mut target, &image, &sound) {
                EngineStateError::InvalidBlockState { block, detail } => {
                    assert_eq!(block, "<engine>");
                    assert_eq!(detail, "enum ordinal is outside its declared class");
                }
                other => panic!("ordinal {ordinal}: {other:?}"),
            }
            assert!(matches!(
                target.state.values[at.0 as usize],
                Value::Enum { class: held, ordinal } if held == class && ordinal == members
            ));
        }
    }
}
