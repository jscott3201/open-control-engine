//! A corpus of manifest edits, one or more for every field, run twice: a snapshot that claims the
//! edited program is refused by its identity, whatever the field, and the exported manifest is
//! refused by its decoder or named by its comparison. The oracle is the explicit compatibility
//! grammar. No external state-codec oracle exists.

use std::sync::Arc;

use super::state_images::{SnapshotImage, exported, manifest_of};
use crate::state::{
    BlockKey, EXECUTION_ABI_REVISION, ExecutionManifest, Portability, WireValue, WireValueType,
};
use crate::{Engine, EngineStateError, OcError, ProgramManifest};

const MODEL: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

enum Refusal {
    Malformed(&'static str),
    Incompatible(&'static str),
}

type Mutation = (&'static str, fn(&mut ExecutionManifest), Refusal);

fn set_first_param(manifest: &mut ExecutionManifest, value: f64) {
    manifest
        .blocks
        .iter_mut()
        .find(|b| !b.params.is_empty())
        .unwrap()
        .params[0]
        .1 = WireValue::Real(value.to_bits());
}

fn mutations() -> Vec<Mutation> {
    use Refusal::{Incompatible as I, Malformed as M};
    vec![
        (
            "portability",
            |m| {
                m.portability = Portability::TargetBound {
                    arch: "x".into(),
                    os: "y".into(),
                }
            },
            M("arithmetic-portability tag disagrees with manifest class set"),
        ),
        (
            "enum set",
            |m| {
                m.enums.push(crate::state::EnumManifestEntry {
                    class_path: "future".into(),
                    members: vec!["member".into()],
                })
            },
            M("enum descriptor set does not exactly match referenced classes"),
        ),
        (
            "block key",
            |m| m.blocks[0].key = BlockKey::Authored("different".into()),
            M("block input key disagrees with ordered port position"),
        ),
        (
            "class",
            |m| m.blocks[0].class_path.push_str(".Changed"),
            I("block http://example.org#MinLoop.gt class"),
        ),
        (
            "kind",
            |m| m.blocks[0].kind = oce_blocks::BlockKind::Stateful,
            M("has no state contract"),
        ),
        (
            "state revision",
            |m| {
                m.blocks
                    .iter_mut()
                    .find(|b| b.state_revision != 0)
                    .unwrap()
                    .state_revision += 1
            },
            I("block http://example.org#MinLoop.del state revision"),
        ),
        (
            "state length",
            |m| {
                m.blocks
                    .iter_mut()
                    .find(|b| b.state_len != 0)
                    .unwrap()
                    .state_len += 1
            },
            M("state-slot length differs from its block descriptor"),
        ),
        (
            "parameter name",
            |m| {
                m.blocks
                    .iter_mut()
                    .find(|b| !b.params.is_empty())
                    .unwrap()
                    .params[0]
                    .0 = "changed".into()
            },
            I("parameter http://example.org#MinLoop.con name"),
        ),
        (
            "parameter value",
            |m| {
                m.blocks
                    .iter_mut()
                    .find(|b| !b.params.is_empty())
                    .unwrap()
                    .params[0]
                    .1 = WireValue::Real(3.0f64.to_bits())
            },
            I("parameter http://example.org#MinLoop.con.k"),
        ),
        // Crafted bytes cannot carry a non-finite parameter past the finiteness gate: a snapshot
        // holds no parameter, and a manifest's are only compared, bit for bit, with those of the
        // gate-checked loaded model, so every non-finite value is another program.
        (
            "parameter value NaN",
            |m| set_first_param(m, f64::NAN),
            I("parameter http://example.org#MinLoop.con.k"),
        ),
        (
            "parameter value +inf",
            |m| set_first_param(m, f64::INFINITY),
            I("parameter http://example.org#MinLoop.con.k"),
        ),
        (
            "parameter value -inf",
            |m| set_first_param(m, f64::NEG_INFINITY),
            I("parameter http://example.org#MinLoop.con.k"),
        ),
        (
            "parameter count",
            |m| {
                m.blocks
                    .iter_mut()
                    .find(|b| !b.params.is_empty())
                    .unwrap()
                    .params
                    .clear();
            },
            I("block http://example.org#MinLoop.con parameter count"),
        ),
        (
            "input binding",
            |m| m.blocks[0].inputs.swap(0, 1),
            M("block input key disagrees with ordered port position"),
        ),
        (
            "output binding",
            |m| m.blocks[0].outputs[0].port_index += 1,
            M("block output key disagrees with ordered port position"),
        ),
        (
            "connector key",
            |m| m.connectors[0].key.port_index = 99,
            M("connector keys are duplicate or out of order"),
        ),
        (
            "connector path",
            |m| {
                let path = &mut m.connectors[0].path;
                *path = format!("{path}.changed").into();
            },
            I("connector http://example.org#MinLoop.gt:In:0"),
        ),
        (
            "declaration order",
            |m| m.connectors[0].declaration_order += 1,
            I("connector http://example.org#MinLoop.gt:In:0"),
        ),
        (
            "connector type",
            |m| m.connectors[0].value_type = WireValueType::Boolean,
            I("connector http://example.org#MinLoop.gt:In:0"),
        ),
        (
            "computation unit",
            |m| m.connectors[0].unit = Some("K".into()),
            I("connector http://example.org#MinLoop.gt:In:0"),
        ),
        (
            "quantity",
            |m| m.connectors[0].quantity = Some("Temperature".into()),
            I("connector http://example.org#MinLoop.gt:In:0"),
        ),
        (
            "connections",
            |m| {
                m.connections.pop();
            },
            I("connections"),
        ),
        (
            "block schedule",
            |m| m.schedule.swap(0, 1),
            I("block schedule"),
        ),
        (
            "connector schedule",
            |m| m.connector_order.swap(0, 1),
            I("connector schedule"),
        ),
        (
            "driver map",
            |m| m.driver_of[0].1 = m.driver_of[0].0.clone(),
            I("driver map"),
        ),
        (
            "slot offset",
            |m| m.state_slots[0].1 = 1,
            M("state-slot ranges are not contiguous"),
        ),
        (
            "external inputs",
            |m| {
                m.external_inputs.clear();
                m.input_definitions.clear();
            },
            I("external inputs"),
        ),
        (
            "boundary outputs",
            |m| m.boundary_outputs[0].0.push_str(".changed"),
            I("boundary outputs"),
        ),
        (
            "input definition path",
            |m| m.input_definitions[0].path.push_str(".changed"),
            M("input definition path or type differs from connectors"),
        ),
        (
            "input definition type",
            |m| m.input_definitions[0].value_type = WireValueType::Integer,
            M("input definition path or type differs from connectors"),
        ),
        (
            "input min",
            |m| m.input_definitions[0].min = Some(WireValue::Real(0)),
            I("input definition http://example.org#MinLoop.uSet"),
        ),
        (
            "input max",
            |m| m.input_definitions[0].max = Some(WireValue::Real(0)),
            I("input definition http://example.org#MinLoop.uSet"),
        ),
        (
            "input bound type",
            |m| m.input_definitions[0].min = Some(WireValue::Boolean(false)),
            M("input bound type differs from its domain"),
        ),
        (
            "input definition count",
            |m| m.input_definitions.clear(),
            M("input definitions differ from external input paths"),
        ),
        (
            "duplicate input definition",
            |m| m.input_definitions.push(m.input_definitions[0].clone()),
            M("input definitions are duplicate or out of order"),
        ),
    ]
}

/// An engine that has loaded [`MODEL`] and halts, and everything of it a refusal must leave alone.
struct Untouched {
    engine: Engine,
    snapshot: Vec<u8>,
    frame_generation: Arc<crate::engine::FrameGeneration>,
    model: Arc<oce_model::ModelGraph>,
    inspection: String,
}

impl Untouched {
    fn new() -> Self {
        let mut engine = Engine::new();
        let _ = engine.load_cxf(MODEL).unwrap();
        engine.halt().unwrap();
        Self {
            snapshot: engine.state_snapshot().unwrap().into_bytes(),
            frame_generation: Arc::clone(&engine.frame_generation),
            model: Arc::clone(&engine.model),
            inspection: inspection(&engine),
            engine,
        }
    }

    fn check(&self, name: &str) {
        let engine = &self.engine;
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            self.snapshot,
            "{name}"
        );
        assert!(engine.durable_restore_ready, "{name}");
        assert_eq!(engine.accepted_frame_sequence, 0);
        assert_eq!(engine.mode(), crate::RunMode::Halted);
        assert!(Arc::ptr_eq(
            &engine.frame_generation,
            &self.frame_generation
        ));
        assert!(Arc::ptr_eq(&engine.model, &self.model));
        assert_eq!(inspection(engine), self.inspection);
    }
}

fn inspection(engine: &Engine) -> String {
    format!(
        "{:?}{:?}{:?}{:?}{:?}",
        engine.io, engine.params, engine.schedule, engine.semantic_warnings, engine.program
    )
}

#[test]
fn every_manifest_field_refuses_deterministically_without_mutating_the_engine() {
    let mut held = Untouched::new();
    let before = held.engine.state_snapshot().unwrap();
    let checkpoint = held.engine.checkpoint().unwrap();
    let live = manifest_of(&held.engine);
    let mut identities = std::collections::BTreeSet::from([before.program_identity()]);
    for (name, mutate, _) in mutations() {
        let mut manifest = live.clone();
        mutate(&mut manifest);
        assert_ne!(manifest, live, "{name}");
        let mut image = SnapshotImage::of(&before);
        image.claim(&manifest);
        // The digest takes in the field, and the bytes that carry it decode: a decoder without a
        // program cannot tell one identity from another.
        let snapshot = image.decode().unwrap();
        let identity =
            crate::program_identity::identify(EXECUTION_ABI_REVISION, &manifest).unwrap();
        assert_eq!(snapshot.program_identity(), identity, "{name}");
        assert!(identities.insert(identity), "{name}: an identity twice");
        let mut edited = checkpoint.clone();
        let mut program = (*edited.program).clone();
        program.identity = identity;
        edited.program = Arc::new(program);
        for _ in 0..2 {
            for result in [
                held.engine.restore_state(&snapshot),
                held.engine.restore_checkpoint(&edited),
            ] {
                assert!(
                    matches!(
                        &result,
                        Err(OcError::State { source: EngineStateError::ProgramMismatch { snapshot, target } })
                            if snapshot.identity == identity
                                && target.identity == before.program_identity()
                                && snapshot.model_id == before.model_id()
                                && target.model_id == before.model_id()
                    ),
                    "{name}: {result:?}"
                );
                held.check(name);
            }
        }
    }
    assert_eq!(identities.len(), mutations().len() + 1);
    held.engine.restore_state(&before).unwrap();
    held.engine.restore_checkpoint(&checkpoint).unwrap();
}

#[test]
fn every_manifest_field_is_named_by_the_export_or_refused_by_its_decoder() {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MODEL).unwrap();
    let live = engine.program_manifest().unwrap();
    for (name, mutate, expected) in mutations() {
        let mut manifest = live.content().clone();
        mutate(&mut manifest);
        let bytes = exported(EXECUTION_ABI_REVISION, &manifest);
        let mut prior_error = None;
        for _ in 0..2 {
            let error = match ProgramManifest::from_bytes(&bytes) {
                Err(error) => {
                    assert!(
                        matches!((&expected, &error), (Refusal::Malformed(want), EngineStateError::MalformedSnapshot { detail, .. }) if detail.contains(want)),
                        "{name}: {error:?}"
                    );
                    error
                }
                Ok(edited) => {
                    assert_ne!(edited.identity(), live.identity(), "{name}");
                    let error = edited.compare(&live).expect_err(name);
                    assert!(
                        matches!((&expected, &error), (Refusal::Incompatible(want), EngineStateError::IncompatibleExecution { subject, .. }) if subject == want),
                        "{name}: {error:?}"
                    );
                    error
                }
            };
            let error = format!("{error:?}");
            if let Some(prior) = &prior_error {
                assert_eq!(&error, prior, "{name}");
            }
            prior_error = Some(error);
        }
    }
    // The revision is beside the manifest, and it is compared first.
    let mut manifest = live.content().clone();
    set_first_param(&mut manifest, 3.0);
    let other = exported(EXECUTION_ABI_REVISION + 1, &manifest);
    assert!(matches!(
        ProgramManifest::from_bytes(&other).unwrap().compare(&live),
        Err(EngineStateError::IncompatibleExecution { subject, snapshot, target })
            if subject == "execution-state ABI revision" && snapshot == "2" && target == "1"
    ));
    live.compare(&engine.program_manifest().unwrap()).unwrap();
}

#[test]
fn capture_cannot_return_a_snapshot_rejected_by_the_canonical_decoder() {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MODEL).unwrap();
    // Inject a future producer defect: the existing encoder permits duplicate edges, but the
    // canonical decoder does not. Public ingest need not be able to manufacture this defect.
    let model = Arc::make_mut(&mut engine.model);
    model.connections.push(model.connections[0]);
    // The record makes the decoder's checks, so no engine holds a program to capture.
    assert!(matches!(
        super::common::record_edited_model(&mut engine),
        Err(EngineStateError::MalformedSnapshot { offset: 0, detail })
            if detail == "connections are duplicate or out of order"
    ));
    assert!(engine.durable_restore_ready);
}
