//! The program record: built from the live program whenever it changes, shared while it does not,
//! and held to every check the snapshot decoder makes of a manifest.

use std::sync::Arc;

use oce_model::Value;

use super::*;
use crate::state::{EnumManifestEntry, StateImage};
use crate::state_codec::encode_snapshot;
use crate::{EngineStateSnapshot, ExecutionMode, OcError, RunMode, RunSeed};

const LOOP: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const GAIN: &str = "http://example.org#MinLoop.con.k";
const CONTROLLER: &[u8] =
    include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld");
const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

fn load(mode: ExecutionMode, bytes: &[u8]) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.load_cxf(bytes).unwrap();
    engine
}

fn seed(mode: ExecutionMode, bytes: &[u8]) -> RunSeed {
    load(mode, bytes)
        .into_run_seed()
        .unwrap_or_else(|(_, error)| panic!("{error}"))
}

/// Hold the record `engine` has to one built from its graph, blocks, schedule and state now.
fn assert_current(engine: &Engine, context: &str) {
    let fresh = ProgramRecord::build(&engine.manifest_source(), &engine.model_id, true).unwrap();
    assert!(**engine.program().unwrap() == fresh, "{context}: stale");
}

#[test]
fn a_load_its_seed_and_its_children_share_the_record_of_the_live_program() {
    for mode in MODES {
        let mut engine = Engine::with_execution_mode(mode);
        assert!(matches!(
            engine.program(),
            Err(EngineStateError::NoLoadedModel)
        ));
        for bytes in [LOOP, CONTROLLER] {
            engine.load_cxf(bytes).unwrap();
            assert_current(&engine, "a load and a reload");
        }
        let loaded = Arc::clone(engine.program().unwrap());
        // A refused load keeps the program, so it keeps the record.
        assert!(engine.load_cxf(b"{").is_err());
        assert!(Arc::ptr_eq(engine.program().unwrap(), &loaded));

        let seed = engine
            .into_run_seed()
            .unwrap_or_else(|(_, error)| panic!("{error}"));
        for _ in 0..2 {
            let mut child = seed.fresh_engine().unwrap();
            assert!(Arc::ptr_eq(child.program().unwrap(), &loaded));
            assert_current(&child, "a child");
            crate::tests::common::advance_synthetic(&mut child, 0.0).unwrap();
            assert!(Arc::ptr_eq(child.program().unwrap(), &loaded), "a frame");
        }
    }
}

#[test]
fn a_resume_replaces_the_record_only_with_edits_and_only_for_its_own_engine() {
    for mode in MODES {
        let seed = seed(mode, LOOP);
        let mut edited = seed.fresh_engine().unwrap();
        let sibling = seed.fresh_engine().unwrap();
        let shared = Arc::clone(sibling.program().unwrap());

        edited.halt().unwrap();
        edited.resume().unwrap();
        assert!(Arc::ptr_eq(edited.program().unwrap(), &shared), "no edit");

        for value in [3.0, 4.0] {
            edited.halt().unwrap();
            edited.set_param(GAIN, Value::Real(value)).unwrap();
            edited.resume().unwrap();
            assert_current(&edited, "a resume with edits");
            assert!(**edited.program().unwrap() != *shared, "{value}");
        }
        assert!(Arc::ptr_eq(sibling.program().unwrap(), &shared));
        assert_current(&sibling, "the sibling of an edited child");
        // The schedule is still one object, so it says nothing about the parameters.
        assert!(Arc::ptr_eq(&edited.schedule, &sibling.schedule));
    }
}

#[test]
fn a_refused_resume_keeps_a_true_record_and_the_corrected_one_replaces_it() {
    let seed = seed(ExecutionMode::Checked, LOOP);
    let mut engine = seed.fresh_engine().unwrap();
    let loaded = Arc::clone(engine.program().unwrap());
    engine.halt().unwrap();
    // `set_param` refuses this value. Checked refuses it again when it rebuilds the state.
    engine.stage_unchecked(GAIN, Value::Real(f64::INFINITY));
    for _ in 0..2 {
        assert!(matches!(engine.resume(), Err(OcError::CheckedLoad { .. })));
        // The resume has detached the graph and put the old values back into it.
        assert!(Arc::ptr_eq(engine.program().unwrap(), &loaded));
        assert_current(&engine, "after a refused resume");
    }
    engine.set_param(GAIN, Value::Real(3.0)).unwrap();
    engine.resume().unwrap();
    assert!(!Arc::ptr_eq(engine.program().unwrap(), &loaded));
    assert_current(&engine, "after the corrected resume");
}

#[test]
fn a_resume_the_record_refuses_puts_the_parameters_back() {
    const PID: &str =
        "http://example.org#g36.source.cooling_only_controller.dam.conPID.controllerType";
    for mode in MODES {
        let mut engine = load(mode, CONTROLLER);
        let loaded = Arc::clone(engine.program().unwrap());
        let authored = engine.get_param(PID).unwrap();
        let Value::Enum { class, .. } = authored else {
            panic!("an enumeration parameter")
        };
        engine.halt().unwrap();
        engine.stage_unchecked(PID, Value::Enum { class, ordinal: 99 });
        assert!(matches!(
            engine.resume(),
            Err(OcError::State(EngineStateError::IneligibleModel { detail, .. }))
                if detail == "enum ordinal 99 is outside its canonical descriptor"
        ));
        assert_eq!(engine.mode(), RunMode::Halted);
        assert!(Arc::ptr_eq(engine.program().unwrap(), &loaded));
        assert_current(&engine, "after the refusal");
        engine.set_param(PID, authored).unwrap();
        engine.resume().unwrap();
        assert_current(&engine, "with the authored value back");
        assert!(**engine.program().unwrap() == *loaded, "the same program");
    }
}

/// One break of a strict order, and the words both checks refuse it with.
type Disorder = (&'static str, &'static str, fn(&mut ExecutionManifest));

/// Every strict order of a manifest, broken by a repeated entry and by a swap of two, in the order
/// the bytes hold them.
fn disorders() -> Vec<Disorder> {
    fn repeat<T: Clone>(entries: &mut Vec<T>) {
        entries.push(entries.last().unwrap().clone());
    }
    fn with_params(m: &mut ExecutionManifest) -> &mut Vec<(String, WireValue)> {
        let mut blocks = m.blocks.iter_mut().map(|block| &mut block.params);
        blocks.find(|params| params.len() > 1).unwrap()
    }
    const ENUMS: &str = "enum classes are duplicate or out of order";
    const PARAMETERS: &str = "parameter names are duplicate or out of order";
    const BLOCKS: &str = "block keys are duplicate or out of order";
    const CONNECTORS: &str = "connector keys are duplicate or out of order";
    const CONNECTIONS: &str = "connections are duplicate or out of order";
    const DRIVERS: &str = "driver keys are duplicate or out of order";
    const SLOTS: &str = "state-slot block keys are duplicate or out of order";
    const INPUTS: &str = "input definitions are duplicate or out of order";
    vec![
        ("member", "duplicate enum member name", |m| {
            repeat(&mut m.enums[0].members)
        }),
        ("enum repeated", ENUMS, |m| repeat(&mut m.enums)),
        ("enum swapped", ENUMS, |m| m.enums.swap(0, 1)),
        ("parameter repeated", PARAMETERS, |m| repeat(with_params(m))),
        ("parameter swapped", PARAMETERS, |m| {
            with_params(m).swap(0, 1)
        }),
        ("block repeated", BLOCKS, |m| repeat(&mut m.blocks)),
        ("block swapped", BLOCKS, |m| m.blocks.swap(0, 1)),
        ("connector repeated", CONNECTORS, |m| {
            repeat(&mut m.connectors)
        }),
        ("connector swapped", CONNECTORS, |m| m.connectors.swap(0, 1)),
        ("connection repeated", CONNECTIONS, |m| {
            repeat(&mut m.connections)
        }),
        ("connection swapped", CONNECTIONS, |m| {
            m.connections.swap(0, 1)
        }),
        ("driver repeated", DRIVERS, |m| repeat(&mut m.driver_of)),
        ("driver swapped", DRIVERS, |m| m.driver_of.swap(0, 1)),
        ("slot repeated", SLOTS, |m| repeat(&mut m.state_slots)),
        ("slot swapped", SLOTS, |m| m.state_slots.swap(0, 1)),
        ("input repeated", INPUTS, |m| {
            repeat(&mut m.input_definitions)
        }),
        ("input swapped", INPUTS, |m| m.input_definitions.swap(0, 1)),
    ]
}

/// A controller, its snapshot's image, and the detail each side refuses an edited manifest with.
struct Refusals {
    engine: Engine,
    image: StateImage,
}

impl Refusals {
    fn new() -> Self {
        let engine = load(ExecutionMode::Reference, CONTROLLER);
        let mut image = (*engine.state_snapshot().unwrap().image).clone();
        // The controller may name one enumeration only. A second one, after it in order, is not
        // referenced, which the checks after the strict orders refuse.
        image.manifest.enums.push(EnumManifestEntry {
            class_path: "~last".into(),
            members: vec![Arc::from("one"), Arc::from("two")],
        });
        Self { engine, image }
    }

    fn at_the_record(&self, manifest: &ExecutionManifest) -> String {
        let program = self.engine.program().unwrap();
        let assembled = AssembledManifest {
            manifest: manifest.clone(),
            connector_order: program.connector_order.clone(),
        };
        let built =
            ProgramRecord::of_manifest(assembled, &self.engine.state, &program.model_id, false);
        match built {
            Err(EngineStateError::MalformedSnapshot { offset: 0, detail }) => detail,
            other => panic!("expected MalformedSnapshot at 0, got {:?}", other.map(drop)),
        }
    }

    fn in_the_decoder(&self, manifest: &ExecutionManifest) -> String {
        let mut image = self.image.clone();
        image.manifest = manifest.clone();
        let bytes = encode_snapshot(&image, false).unwrap();
        match EngineStateSnapshot::from_bytes(&bytes) {
            Err(EngineStateError::MalformedSnapshot { detail, .. }) => detail,
            other => panic!("expected MalformedSnapshot, got {:?}", other.map(drop)),
        }
    }
}

#[test]
fn every_strict_order_refuses_at_the_record_and_in_the_decoder_with_one_message() {
    let refusals = Refusals::new();
    // The unedited manifest passes every strict order: the first refusal is a later check's.
    let unreferenced = "enum descriptor set does not exactly match referenced classes";
    let unedited = &refusals.image.manifest;
    assert_eq!(refusals.at_the_record(unedited), unreferenced);
    for (name, message, disorder) in disorders() {
        let mut manifest = unedited.clone();
        disorder(&mut manifest);
        assert_eq!(refusals.at_the_record(&manifest), message, "{name}");
        assert_eq!(refusals.in_the_decoder(&manifest), message, "{name}");
    }
}

#[test]
fn of_several_disorders_the_first_in_the_bytes_is_reported() {
    let refusals = Refusals::new();
    let mut manifest = refusals.image.manifest.clone();
    // Broken from the last list to the first: each break comes before all that are there.
    let mut reported = Vec::new();
    for (name, message, disorder) in disorders().into_iter().rev() {
        if name.ends_with("swapped") {
            continue;
        }
        disorder(&mut manifest);
        assert_eq!(refusals.at_the_record(&manifest), message, "{name}");
        assert_eq!(refusals.in_the_decoder(&manifest), message, "{name}");
        reported.push(message);
    }
    assert_eq!(reported.len(), 9, "{reported:?}");
}
