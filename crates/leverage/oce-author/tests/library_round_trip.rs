//! Gate item 1 (authoring note; importer note, "Test plan"; issues #464, #475 and #496): every
//! G36 corpus fixture inside the M2 authoring subset imports into the model, emits, loads
//! warning-free and has the same identity as the committed fixture loaded directly; every other
//! fixture is refused by the importer with a typed error, listed with its kind.
//!
//! **Coverage.** Both author forms retain the local root qualifier. For all 40 admitted
//! originals the direct load and both emissions must match the independently pinned content ID.
//!
//! **Node order (GitHub #458).** The canonical content id ignores order, but the export bytes do
//! not. One flat fixture's `@graph` block order differs from its `containsBlock` order
//! (`multizone_vav_outdoor_airflow_sumzone`), which the emitter's layout cannot reproduce; it is
//! compared on its identity like the others and its export bytes are left out ([`ORDER_DIFFERS`]).
//! `node_order_alone_moves_the_sumzone_export_but_not_its_identity` pins the mismatch itself.

use crate::support;

use oce_api::Value;
use oce_author::{
    Bound, DroppedProperty, EmitOptions, ImportOptions, ParameterType, SignalType, emit, import_cxf,
};

use support::cxf::{IMPORTED, REFUSED, corpus_fixture, export_text, identity, load_clean};
use support::imported;

#[path = "../../../oce-api/tests/support/blob_corpus.rs"]
mod blob_corpus;

/// The namespace the round trip emits under.
const LIBRARY_NAMESPACE: &str = "http://example.org#";

/// The imported fixtures whose `@graph` block order differs from `containsBlock` order, so the
/// emitter's export bytes cannot equal the committed fixture's (GitHub #458).
const ORDER_DIFFERS: &[&str] = &["multizone_vav_outdoor_airflow_sumzone"];

/// Independently enumerated intersection of the admitted corpus and the deferred
/// rows in `g36_export_content.txt`. Neither export decides what the other must do.
const DEFERRED: &[&str] = &[
    "cooling_only_dampers",
    "multizone_vav_economizer_limits_common",
    "multizone_vav_freeze_protection",
    "multizone_vav_relief_damper",
    "multizone_vav_relief_fan_group",
    "multizone_vav_return_fan_airflow_tracking",
    "multizone_vav_return_fan_direct_pressure",
    "multizone_vav_supply_signals",
    "thermal_zones_control_loops",
];

fn committed(name: &str) -> String {
    let path = corpus_fixture(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn the_tables_partition_the_corpus() {
    let mut listed: Vec<&str> = IMPORTED
        .iter()
        .copied()
        .chain(REFUSED.iter().map(|(n, _)| *n))
        .collect();
    listed.sort_unstable();
    let mut deduped = listed.clone();
    deduped.dedup();
    assert_eq!(listed, deduped, "a fixture is listed twice");
    let mut corpus = blob_corpus::FIXTURES.to_vec();
    corpus.sort_unstable();
    assert_eq!(listed, corpus);
    assert_eq!((IMPORTED.len(), REFUSED.len()), (40, 6));
    let count = |code: &str| REFUSED.iter().filter(|(_, c)| *c == code).count();
    assert_eq!(
        [
            count("nested-composite"),
            count("conditional-component"),
            count("expression-value"),
            count("port-attribute"),
        ],
        [4, 0, 2, 0]
    );
}

#[test]
fn every_covered_fixture_round_trips_to_the_committed_identity() {
    for name in IMPORTED {
        let text = committed(name);
        let sequence = imported(text.as_bytes());
        let wire = oce_author::to_wire_string(&sequence).unwrap();
        let source = oce_author::print_text(&sequence).expect("print");
        let path = format!("crates/oce-cxf/tests/fixtures/g36/{name}.jsonld");
        let pin = include_str!("../../../oce-api/tests/fixtures/content_id/pin.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, file)| *file == path)
            .expect("committed ID")
            .0;
        let direct = load_clean(text.as_bytes());
        assert_eq!(identity(&direct), pin, "{name}: original");
        let options = EmitOptions::new().with_namespace(LIBRARY_NAMESPACE);
        let emitted = emit(&sequence, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
        for model in [
            oce_author::from_wire_str(&wire).expect("wire"),
            oce_author::parse_text(&source).expect("text"),
        ] {
            assert_eq!(oce_author::to_wire_string(&model).unwrap(), wire, "{name}");
            assert_eq!(
                oce_author::print_text(&model).expect("print"),
                source,
                "{name}"
            );
            let again = emit(&model, &options).expect("emit");
            assert_eq!(again, emitted, "{name}");
            assert_eq!(identity(&load_clean(&again)), pin, "{name}");
        }
        let reloaded = load_clean(&emitted);
        if DEFERRED.contains(name) {
            let original = direct.export_cxf().expect_err(name);
            let authored = reloaded.export_cxf().expect_err(name);
            for error in [&original, &authored] {
                let diagnostics = error.diagnostics();
                assert_eq!(diagnostics.len(), 1, "{name}");
                assert_eq!(
                    diagnostics[0].code,
                    oce_api::DiagCode::IoIdentityLoss,
                    "{name}"
                );
                assert!(diagnostics[0].subject.is_some(), "{name}");
            }
            assert_eq!(original.diagnostics(), authored.diagnostics(), "{name}");
        } else {
            let original = direct.export_cxf().expect(name);
            let authored = reloaded.export_cxf().expect(name);
            original.complete().expect(name);
            authored.complete().expect(name);
            if !ORDER_DIFFERS.contains(name) {
                assert_eq!(original.bytes, authored.bytes, "{name}");
            }
        }
    }
}

#[test]
fn every_other_fixture_is_refused_with_its_kind() {
    for (name, code) in REFUSED {
        match import_cxf(committed(name).as_bytes(), &ImportOptions::new()) {
            Err(error) => assert_eq!(error.code(), *code, "{name}: {error}"),
            Ok(_) => panic!("{name}: expected `{code}`, but it imported"),
        }
    }
}

#[test]
fn re_emitting_an_imported_document_is_byte_stable() {
    for name in IMPORTED {
        let sequence = imported(committed(name).as_bytes());
        let options = EmitOptions::new();
        let once = emit(&sequence, &options).expect("emit");
        let again = import_cxf(&once, &ImportOptions::new()).expect("re-import");
        // An emitted document drops nothing: no label, no root class, no parameter attribute.
        assert!(again.report.is_empty(), "{name}: {:?}", again.report);
        let again = again.sequence;
        assert_eq!(emit(&again, &options).expect("emit"), once, "{name}");
        // The model reads back whole; only connections regroup, by source node in the
        // emitter's layout (each source's targets keep their order).
        assert_eq!(
            (&again.params, &again.inputs, &again.outputs, &again.blocks),
            (
                &sequence.params,
                &sequence.inputs,
                &sequence.outputs,
                &sequence.blocks
            ),
            "{name}"
        );
        let spelled = |s: &oce_author::Sequence| {
            let mut all: Vec<String> = s.connections.iter().map(|c| c.spelling()).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(spelled(&again), spelled(&sequence), "{name}");
    }
}

#[test]
fn every_imported_input_bound_is_the_engines_bound_bit_for_bit() {
    // The effective input domain is inside the content id (content-id note, decision 10): one ulp
    // of drift between the importer's conversion and the loader's would move it.
    let mut compared = 0usize;
    for name in IMPORTED {
        let text = committed(name);
        let sequence = imported(text.as_bytes());
        let engine = load_clean(text.as_bytes());
        let definitions = engine.input_definitions().expect("definitions");
        for input in &sequence.inputs {
            if input.min.is_none() && input.max.is_none() {
                continue;
            }
            let suffix = format!(".{}", input.name);
            let loaded = definitions
                .iter()
                .find(|d| d.path.ends_with(&suffix))
                .unwrap_or_else(|| panic!("{name}: no definition for {}", input.name));
            for (declared, engine_bound) in [(input.min, &loaded.min), (input.max, &loaded.max)] {
                let Some(declared) = declared else { continue };
                let same = match (input.value_type, declared, engine_bound) {
                    (SignalType::Real, Bound::Real(v), Some(Value::Real(e))) => {
                        v.to_bits() == e.to_bits()
                    }
                    (SignalType::Integer, Bound::Integer(v), Some(Value::Integer(e))) => v == *e,
                    _ => false,
                };
                assert!(
                    same,
                    "{name}.{}: {declared:?} vs {engine_bound:?}",
                    input.name
                );
                compared += 1;
            }
        }
    }
    assert!(compared >= 20, "{compared} bounds compared");
}

#[test]
fn the_package_typed_boundary_is_normalised_to_integer_and_reported() {
    // Decision 21: `uOpeMod` is an `S231:IntegerInput` typed by the constant package
    // `OperationModes`; the engine reads it as an Integer, so the importer does too.
    let text = committed("multizone_vav_economizer_limits_common");
    let read = import_cxf(text.as_bytes(), &ImportOptions::new()).expect("import");
    let normalised: Vec<(&str, &str, SignalType)> = read
        .report
        .normalised
        .iter()
        .map(|n| (n.subject.as_str(), n.data_type.as_str(), n.to))
        .collect();
    assert_eq!(
        normalised,
        [(
            "http://example.org#g36.source.multizone_vav_economizer_limits_common.uOpeMod",
            "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.OperationModes",
            SignalType::Integer
        )]
    );
    let input = read
        .sequence
        .inputs
        .iter()
        .find(|b| b.name.as_str() == "uOpeMod")
        .expect("uOpeMod");
    assert_eq!(input.value_type, SignalType::Integer);
    let emitted = String::from_utf8(
        emit(
            &read.sequence,
            &EmitOptions::new().with_namespace(LIBRARY_NAMESPACE),
        )
        .expect("emit"),
    )
    .expect("UTF-8");
    let node = "{\n      \"@id\": \"http://example.org#g36.source.multizone_vav_economizer_limits_common.uOpeMod\",\n      \"@type\": \"S231:IntegerInput\",\n      \"S231:isOfDataType\": {\n        \"@id\": \"S231:Integer\"\n      }";
    assert!(emitted.contains(node), "{emitted}");
    // The normalised boundary loads to the same identity as the package-typed one.
    assert_eq!(
        identity(&load_clean(emitted.as_bytes())),
        identity(&load_clean(text.as_bytes()))
    );
}

#[test]
fn an_unreferenced_enumeration_parameter_is_carried_and_emitted_as_the_corpus_writes_it() {
    // `eneStd` is read by no leaf: it does not survive flattening, but it is what the author
    // wrote, so the importer carries it with its enumeration type.
    let text = committed("generic_air_economizer_high_limits_ashrae_differential");
    let sequence = imported(text.as_bytes());
    let param = sequence
        .params
        .iter()
        .find(|p| p.name.as_str() == "eneStd")
        .expect("eneStd");
    assert_eq!(
        param.value_type,
        ParameterType::Enum("EnergyStandard".to_owned())
    );
    assert_eq!(param.value, support::member("EnergyStandard.ASHRAE90_1"));
    let emitted = emit(&sequence, &EmitOptions::new()).expect("emit");
    load_clean(&emitted);
    let text = String::from_utf8(emitted).expect("UTF-8");
    assert!(text.contains(
        "\"S231:isOfDataType\": {\n        \"@id\": \"http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.EnergyStandard\"\n      },\n      \"S231:value\": \"Buildings.Controls.OBC.ASHRAE.G36.Types.EnergyStandard.ASHRAE90_1\""
    ));
}

#[test]
fn the_report_lists_what_the_corpus_import_dropped() {
    // The root's library class, labels that differ from the local name and descriptive parameter
    // attributes; never a property the engine reads.
    let text = committed("cooling_only_dampers");
    let read = import_cxf(text.as_bytes(), &ImportOptions::new()).expect("import");
    let root = "http://example.org#g36.source.cooling_only_dampers";
    let first = read.report.dropped.first().expect("an entry");
    assert_eq!(
        (first.subject.as_str(), first.property, first.value.as_str()),
        (
            root,
            DroppedProperty::RootType,
            "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.TerminalUnits.CoolingOnly.Subsequences.Dampers"
        )
    );
    for entry in &read.report.dropped {
        assert!(
            entry.subject == root || entry.subject.starts_with(&format!("{root}.")),
            "{entry:?}"
        );
    }
    let kinds: std::collections::BTreeSet<DroppedProperty> =
        read.report.dropped.iter().map(|d| d.property).collect();
    assert!(kinds.contains(&DroppedProperty::Unit), "{kinds:?}");
    assert!(read.report.normalised.is_empty() && read.report.truncated.is_empty());
}

/// Reorder a fixture's `@graph` so block nodes follow `containsBlock` (keeping every other node
/// where it is relative to its block), the order the emitter's layout would write.
fn blocks_in_contains_order(text: &str) -> String {
    let mut value: serde_json::Value = serde_json::from_str(text).expect("JSON");
    let graph = value["@graph"].as_array().expect("graph").clone();
    let root = graph
        .iter()
        .find(|n| n.get("S231:containsBlock").is_some())
        .expect("root")
        .clone();
    let blocks: Vec<String> = root["S231:containsBlock"]
        .as_array()
        .expect("blocks")
        .iter()
        .map(|r| r["@id"].as_str().expect("id").to_owned())
        .collect();
    let owner = |id: &str| -> Option<usize> {
        blocks
            .iter()
            .position(|b| id == b || id.starts_with(&format!("{b}.")))
    };
    let mut head: Vec<serde_json::Value> = Vec::new();
    let mut per_block: Vec<Vec<serde_json::Value>> = vec![Vec::new(); blocks.len()];
    let mut tail: Vec<serde_json::Value> = Vec::new();
    for node in graph {
        let id = node["@id"].as_str().expect("id").to_owned();
        match owner(&id) {
            Some(b) => per_block[b].push(node),
            None if per_block.iter().all(Vec::is_empty) => head.push(node),
            None => tail.push(node),
        }
    }
    let reordered: Vec<serde_json::Value> = head
        .into_iter()
        .chain(per_block.into_iter().flatten())
        .chain(tail)
        .collect();
    value["@graph"] = serde_json::Value::Array(reordered);
    serde_json::to_string(&value).expect("write")
}

#[test]
fn node_order_alone_moves_the_sumzone_export_but_not_its_identity() {
    // GitHub #458: `multizone_vav_outdoor_airflow_sumzone` lists its blocks in `@graph` as
    // groFlo, groFlo1, groFlo2, groFlo3, booToRea_1, … while `containsBlock` reads groFlo,
    // groFlo1, booToRea_1, booToRea_2, mul_1, … (first divergence at the third block). Moving
    // only the block nodes into `containsBlock` order — the emitter's layout — moves the export
    // bytes; the canonical content id (GitHub #470) ignores order, so it does not move.
    let text = committed("multizone_vav_outdoor_airflow_sumzone");
    let reordered = blocks_in_contains_order(&text);
    let direct = support::cxf::load(text.as_bytes()).expect("load").0;
    let moved = support::cxf::load(reordered.as_bytes()).expect("load").0;
    assert_ne!(export_text(&direct), export_text(&moved));
    assert_eq!(identity(&direct), identity(&moved));
    // The same reordering leaves a fixture whose order already agrees unchanged.
    let agreeing = committed("reheat_overrides");
    let same = identity(&support::cxf::load(agreeing.as_bytes()).expect("load").0);
    let again = identity(
        &support::cxf::load(blocks_in_contains_order(&agreeing).as_bytes())
            .expect("load")
            .0,
    );
    assert_eq!(same, again);
}
