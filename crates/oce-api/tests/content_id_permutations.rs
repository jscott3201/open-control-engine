//! Same-id permutation classes over the whole corpus (`docs/design/content-id.md`, "Permutation
//! classes"): every enumerated rewrite of each of the 47 documents (46 G36 catalog fixtures and
//! `member_list_interface`) that loads to the same ground values keeps the canonical content id,
//! and a complete export round-trips to byte-identical canonical bytes. No RNG.

// Shared helper, declared once for this binary in its root `facade.rs`.
use crate::content_id_corpus as corpus;

use corpus::*;
use serde_json::Value;

/// One named rewrite of a parsed document to serialized bytes.
type Rewrite = (&'static str, fn(&Value) -> Vec<u8>);

/// The rewrites that must keep the id for every corpus document.
const ALWAYS_SAME: &[Rewrite] = &[
    ("@graph reversed", |d| to_bytes(&reverse_graph(d))),
    ("@graph rotated by one", |d| to_bytes(&rotate_graph(d, 1))),
    ("@graph rotated by half", |d| {
        let half = d["@graph"].as_array().unwrap().len() / 2;
        to_bytes(&rotate_graph(d, half))
    }),
    ("containsBlock reversed", |d| {
        to_bytes(&reverse_relation(d, "S231:containsBlock", |_| true))
    }),
    ("isConnectedTo reversed", |d| {
        to_bytes(&reverse_relation(d, "S231:isConnectedTo", |_| true))
    }),
    ("root hasInput and hasOutput reversed", |d| {
        let d = reverse_relation(d, "S231:hasInput", is_composite);
        to_bytes(&reverse_relation(&d, "S231:hasOutput", is_composite))
    }),
    ("every hasParameter reversed", |d| {
        to_bytes(&reverse_relation(d, "S231:hasParameter", |_| true))
    }),
    ("object keys reversed, no whitespace", reverse_keys),
    ("pretty-printed", |d| serde_json::to_vec_pretty(d).unwrap()),
    ("compact instance IRIs", |d| to_bytes(&compact_ids(d))),
    ("namespace urn:oce:author:", |d| {
        to_bytes(&move_namespace(d, "urn:oce:author:"))
    }),
    ("namespace https://example.com/lib/", |d| {
        to_bytes(&move_namespace(d, "https://example.com/lib/"))
    }),
    ("everything at once", |d| {
        let d = move_namespace(&rotate_graph(&reverse_graph(d), 3), "urn:oce:author:");
        let d = reverse_relation(&d, "S231:containsBlock", |_| true);
        reverse_keys(&reverse_relation(&d, "S231:isConnectedTo", |_| true))
    }),
];

/// Every rewrite of each of `names` keeps its id; `documents` is how many they are.
fn assert_every_rewrite_keeps_the_id(names: &[String], documents: usize) {
    let mut checked = 0;
    for name in names {
        let document = fixture_json(name);
        let original = id_of(&fixture_bytes(name));
        for (rewrite, apply) in ALWAYS_SAME {
            let bytes = apply(&document);
            let mut engine = oce_api::Engine::new();
            if let Err(error) = engine.load_cxf(&bytes) {
                panic!("{name}: `{rewrite}` must still load: {error}");
            }
            assert_eq!(engine.content_id().unwrap(), original, "{name}: {rewrite}");
            checked += 1;
        }
    }
    assert_eq!(checked, documents * ALWAYS_SAME.len());
}

// The four tests below hold the 47 documents between them: 1 + 1 + 19 + 26.

#[test]
fn every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_cooling_only_controller() {
    assert_every_rewrite_keeps_the_id(&[COOLING_ONLY_CONTROLLER.to_owned()], 1);
}

#[test]
fn every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_relief_fan_group() {
    assert_every_rewrite_keeps_the_id(&[RELIEF_FAN_GROUP.to_owned()], 1);
}

#[test]
fn every_order_spelling_and_namespace_rewrite_keeps_the_id_of_every_smaller_multizone_document() {
    assert_every_rewrite_keeps_the_id(&smaller_documents_by_system().0, 19);
}

#[test]
fn every_order_spelling_and_namespace_rewrite_keeps_the_id_of_smaller_non_multizone_documents() {
    assert_every_rewrite_keeps_the_id(&smaller_documents_by_system().1, 26);
}

/// Compare the complete topology, including boundary fan-out and output drivers. Only
/// collection order without wiring meaning is normalized; each block's port order is retained.
fn wiring(engine: &oce_api::Engine) -> oce_api::Topology {
    let mut topology = engine.topology();
    for block in &mut topology.blocks {
        block.params.sort_by(|a, b| a.0.cmp(&b.0));
    }
    topology
        .connections
        .sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    topology.external_inputs.sort();
    topology
}

#[test]
fn leaf_list_reversals_preserve_the_full_binding_and_pinned_id() {
    let mut checked = 0;
    for row in include_str!("fixtures/content_id/pin.tsv")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let (pin, path) = row.split_once('\t').unwrap();
        let name = path
            .rsplit('/')
            .next()
            .unwrap()
            .strip_suffix(".jsonld")
            .unwrap();
        let document = fixture_json(name);
        let original = load(&fixture_bytes(name));
        assert_eq!(original.content_id().unwrap().as_str(), pin, "{name}");
        let expected = wiring(&original);
        for key in ["S231:hasInput", "S231:hasOutput", "S231:hasParameter"] {
            let reversed = reverse_relation(&document, key, |node| !is_composite(node));
            let variant = load(&to_bytes(&reversed));
            assert_eq!(wiring(&variant), expected, "{name}: leaf `{key}` reversed");
            assert_eq!(variant.content_id().unwrap().as_str(), pin, "{name}: {key}");
            checked += 1;
        }
    }
    assert_eq!(checked, 47 * 3);
}

#[test]
fn exchanging_two_same_kind_vector_targets_changes_the_wiring_and_id() {
    for (name, driver, receiver) in [
        ("multizone_vav_outdoor_airflow_sumzone", "mul", "mulSum"),
        (
            "multizone_vav_outdoor_airflow_title24_sumzone",
            "mul",
            "mulSum",
        ),
        ("multizone_vav_relief_fan_group", "intEqu", "mulAnd"),
    ] {
        let mut document = fixture_json(name);
        let original = load(&to_bytes(&document));
        let root = root(&document);
        let targets = [1, 2].map(|i| format!("{root}.{receiver}.u_{i}"));
        let kind = |target: &str| node(&document, target).unwrap()["@type"].as_str().unwrap();
        assert_eq!(kind(&targets[0]), kind(&targets[1]));
        for (index, target) in targets.iter().enumerate() {
            let source = format!("{root}.{driver}_{}.y", index + 1);
            let wire = &mut node_mut(&mut document, &source)["S231:isConnectedTo"]["@id"];
            assert_eq!(wire.as_str(), Some(target.as_str()));
            *wire = Value::String(targets[1 - index].clone());
        }
        let swapped = load(&to_bytes(&document));
        assert_ne!(
            wiring(&original).connections,
            wiring(&swapped).connections,
            "{name}"
        );
        assert_ne!(
            original.content_id().unwrap(),
            swapped.content_id().unwrap(),
            "{name}"
        );
    }
}

#[test]
fn a_complete_export_reloads_to_byte_identical_canonical_bytes() {
    let mut complete = 0;
    for name in corpus() {
        let engine = load(&fixture_bytes(&name));
        let export = match engine.export_cxf() {
            Ok(report) => report,
            Err(error) => {
                assert_eq!(
                    error.diagnostics()[0].code,
                    oce_diag::DiagCode::IoIdentityLoss
                );
                continue;
            }
        };
        export.complete().unwrap();
        let reloaded = load(&export.bytes);
        assert_eq!(
            reloaded.canonical_content_bytes().unwrap(),
            engine.canonical_content_bytes().unwrap(),
            "{name}"
        );
        assert_eq!(reloaded.content_id().unwrap(), engine.content_id().unwrap());
        complete += 1;
    }
    // 33 G36 fixtures and member_list_interface export completely.
    assert_eq!(complete, 34);
}
