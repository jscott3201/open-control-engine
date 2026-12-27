//! Public compatibility observations for OCE's executable ordering profile.
//! The canonical content id (GitHub #470) names the loaded graph, not authored order and NOT
//! executable compatibility: restore is the public executable-identity probe, and authored order
//! still assigns dense ids, so a reordered document keeps its id but may refuse a snapshot. The
//! exported program manifests say what moved. No private manifest fields or identity byte offsets
//! are used.

#[path = "../../oce-cxf/tests/resolve_ordering/documents.rs"]
mod documents;

use documents::{COMPACT, EXPANDED, node_mut, reverse_object_keys};
use oce_api::{Engine, EngineStateError, OcError};
use serde_json::Value;

fn load(bytes: &[u8]) -> Engine {
    let mut engine = Engine::new();
    let (report, _) = engine.load_cxf(bytes).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    engine
}

fn content(engine: &Engine) -> oce_api::ContentId {
    engine.export_cxf().unwrap().complete().unwrap();
    engine.content_id().unwrap()
}

#[test]
fn normalized_spellings_preserve_content_and_public_restore_compatibility() {
    // Namespace prefixes and expanded IRIs may vary; port leaves are not free under ruling 2.
    let baseline = load(COMPACT.as_bytes());
    let snapshot = baseline.state_snapshot().unwrap();
    for source in [COMPACT, EXPANDED] {
        let mut doc: Value = serde_json::from_str(source).unwrap();
        for node in doc["@graph"].as_array_mut().unwrap() {
            for field in [
                "S231:hasInput",
                "S231:hasOutput",
                "S231:hasParameter",
                "S231:hasConstant",
            ] {
                if let Some(array) = node.get_mut(field).and_then(Value::as_array_mut) {
                    array.reverse();
                }
            }
        }
        for bytes in [
            source.as_bytes().to_vec(),
            reverse_object_keys(&doc).into_bytes(),
        ] {
            let mut target = load(&bytes);
            assert_eq!(content(&target), content(&baseline));
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                snapshot.as_bytes()
            );
            target.restore_state(&snapshot).unwrap();
        }
    }
}

#[test]
fn add_input_names_bind_independently_of_list_order_but_cannot_be_replaced() {
    let expected = load(COMPACT.as_bytes()).topology();
    for bytes in documents::add_input_orders(COMPACT) {
        let engine = load(&bytes);
        assert_eq!(engine.topology(), expected);
        assert_eq!(
            content(&engine).as_str(),
            "oce:canon1:3c009e9e5cc4a550f9705f831867fdbbdd329a1b8d488da87da30b731b2a7584"
        );
    }
    let misnamed = COMPACT.replace(".u1", ".inLeft").replace(".u2", ".inRight");
    for bytes in documents::add_input_orders(&misnamed) {
        let Err(error) = Engine::new().load_cxf(&bytes) else {
            panic!("unrecognized Add leaves must not bind positionally")
        };
        documents::assert_misnamed_adds(error.diagnostics());
    }
}

#[test]
fn transpositions_keep_the_content_id_but_move_dense_execution_identity() {
    let baseline = load(COMPACT.as_bytes());
    let snapshot = baseline.state_snapshot().unwrap();
    for axis in ["containsBlock", "@graph"] {
        let mut doc: Value = serde_json::from_str(COMPACT).unwrap();
        match axis {
            "containsBlock" => node_mut(&mut doc, "m:M")["S231:containsBlock"]
                .as_array_mut()
                .unwrap()
                .reverse(),
            _ => doc["@graph"].as_array_mut().unwrap().swap(5, 10),
        }
        let mut target = load(&serde_json::to_vec(&doc).unwrap());
        let names = |engine: &Engine| {
            let mut names: Vec<_> = engine.io().iter().map(|p| p.path).collect();
            names.sort();
            names
        };
        assert_eq!(
            names(&target),
            names(&baseline),
            "{axis}: authored names survive"
        );
        assert_eq!(content(&target), content(&baseline), "{axis}");
        let before = target.state_snapshot().unwrap();
        assert_ne!(before.as_bytes(), snapshot.as_bytes(), "{axis}");
        assert!(
            matches!(
                target.restore_state(&snapshot),
                Err(OcError::State {
                    source: EngineStateError::ProgramMismatch { .. },
                    ..
                })
            ),
            "{axis}"
        );
        let exported = baseline.program_manifest().unwrap();
        match exported.compare(&target.program_manifest().unwrap()) {
            Err(EngineStateError::IncompatibleExecution { subject, .. }) => {
                let expected = if axis == "@graph" {
                    "connector urn:order:M.branch.aSum:In:0"
                } else {
                    "block schedule"
                };
                assert_eq!(subject, expected, "{axis}");
            }
            other => panic!("{axis}: {other:?}"),
        }
        assert_eq!(
            target.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        target.restore_state(&before).unwrap();
    }
    assert_eq!(
        baseline.state_snapshot().unwrap().as_bytes(),
        snapshot.as_bytes()
    );
}

#[test]
fn direct_fanout_order_preserves_content_and_execution_compatibility() {
    let baseline = load(COMPACT.as_bytes());
    let mut doc: Value = serde_json::from_str(COMPACT).unwrap();
    node_mut(&mut doc, "m:M.branch.zSource.y")["S231:isConnectedTo"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let mut target = load(&serde_json::to_vec(&doc).unwrap());
    assert_eq!(content(&target), content(&baseline));
    let snapshot = baseline.state_snapshot().unwrap();
    // The executable manifest and the canonical id both canonicalize the connection edge set.
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        snapshot.as_bytes()
    );
    target.restore_state(&snapshot).unwrap();
}

#[test]
fn member_order_preserves_content_and_execution_compatibility() {
    let source = include_bytes!(
        "../../oce-cxf/tests/fixtures/composite_contract/accepted/synthesized_order_across_owners.jsonld"
    );
    let baseline = load(source);
    let mut doc: Value = serde_json::from_slice(source).unwrap();
    for node in doc["@graph"].as_array_mut().unwrap() {
        if let Some(members) = node
            .get_mut("S231:hasInstance")
            .and_then(Value::as_array_mut)
        {
            members.reverse();
        }
    }
    let mut target = load(reverse_object_keys(&doc).as_bytes());
    assert_eq!(content(&target), content(&baseline));
    let snapshot = baseline.state_snapshot().unwrap();
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        snapshot.as_bytes()
    );
    target.restore_state(&snapshot).unwrap();
}
