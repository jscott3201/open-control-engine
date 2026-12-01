//! Import of the four flattened `Buildings.Controls.OBC.Utilities.OptimalStart` specializations
//! under `fixtures/utilities/`: heating only, cooling only, both, and neither.
//!
//! Each fixture imports with the block and boundary counts of its specialization and renders to
//! the checked-in ModelGraph snapshot (`OCE_BLESS=1` regenerates the snapshots). The behaviour of
//! the heating and cooling specializations is checked against the Buildings reference results in
//! `oce-conformance`'s `utilities_optimal_start_lbnl`.

use crate::bless;
use crate::render;

use std::path::PathBuf;

use oce_cxf::{ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Severity};
use oce_model::ModelGraph;

const CLASS: &str = "http://example.org#Buildings.Controls.OBC.Utilities.OptimalStart";

/// One specialization: its fixture, root, the counts the root declares and the warnings it
/// imports with.
struct Specialization {
    name: &'static str,
    fixture: &'static str,
    blocks: usize,
    inputs: usize,
    outputs: usize,
    /// The boundary inputs the specialization leaves unread (warned, not refused).
    unread_inputs: &'static [&'static str],
}

const HEATING: Specialization = Specialization {
    name: "optimal_start_heating",
    fixture: include_str!("fixtures/utilities/optimal_start_heating.jsonld"),
    blocks: 40,
    inputs: 3,
    outputs: 2,
    unread_inputs: &[],
};

const COOLING: Specialization = Specialization {
    name: "optimal_start_cooling",
    fixture: include_str!("fixtures/utilities/optimal_start_cooling.jsonld"),
    blocks: 40,
    inputs: 3,
    outputs: 2,
    unread_inputs: &[],
};

const HEATING_COOLING: Specialization = Specialization {
    name: "optimal_start_heating_cooling",
    fixture: include_str!("fixtures/utilities/optimal_start_heating_cooling.jsonld"),
    blocks: 71,
    inputs: 4,
    outputs: 2,
    unread_inputs: &[],
};

// With neither heating nor cooling computed, `tOpt` is a constant 0 and `TZon` is read by nothing.
const NEITHER: Specialization = Specialization {
    name: "optimal_start_none",
    fixture: include_str!("fixtures/utilities/optimal_start_none.jsonld"),
    blocks: 9,
    inputs: 2,
    outputs: 2,
    unread_inputs: &["TZon"],
};

fn root(spec: &Specialization) -> String {
    format!("http://example.org#utilities.source.{}", spec.name)
}

/// Import `spec`, asserting its declared shape and its exact warnings.
fn import(spec: &Specialization) -> ModelGraph {
    let document: serde_json::Value = serde_json::from_str(spec.fixture).expect("fixture JSON");
    let top = document["@graph"]
        .as_array()
        .expect("@graph array")
        .iter()
        .find(|node| node["@id"] == serde_json::json!(root(spec)))
        .expect("root composite node");
    assert_eq!(top["@type"], serde_json::json!(CLASS));
    let count = |key: &str| top[key].as_array().map_or(0, Vec::len);
    assert_eq!(
        (
            count("S231:containsBlock"),
            count("S231:hasInput"),
            count("S231:hasOutput")
        ),
        (spec.blocks, spec.inputs, spec.outputs),
        "{}: declared blocks, inputs, outputs",
        spec.name
    );

    let (graph, report) = import_cxf(spec.fixture.as_bytes(), &ResolveOptions::default())
        .unwrap_or_else(|diags| panic!("{} must import: {diags:?}", spec.name));
    let warnings: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.code, d.subject.as_deref().map(str::to_owned)))
        .collect();
    let wanted: Vec<_> = spec
        .unread_inputs
        .iter()
        .map(|input| {
            (
                Severity::Warning,
                DiagCode::UnusedBoundaryInput,
                Some(format!("{}.{input}", root(spec))),
            )
        })
        .collect();
    assert_eq!(warnings, wanted, "{}: import diagnostics", spec.name);
    assert_eq!(
        graph.blocks.len(),
        spec.blocks,
        "{}: imported blocks",
        spec.name
    );
    graph
}

fn assert_snapshot(spec: &Specialization) {
    let actual = render::render(&import(spec));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(format!("utilities_{}.modelgraph.txt", spec.name));
    if bless::enabled() {
        std::fs::write(&path, &actual).expect("write snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; regenerate with OCE_BLESS=1", path.display()));
    assert_eq!(actual, expected, "{}: ModelGraph snapshot", spec.name);
}

#[test]
fn heating_only_imports_and_matches_its_snapshot() {
    assert_snapshot(&HEATING);
}

#[test]
fn cooling_only_imports_and_matches_its_snapshot() {
    assert_snapshot(&COOLING);
}

#[test]
fn heating_and_cooling_imports_and_matches_its_snapshot() {
    assert_snapshot(&HEATING_COOLING);
}

#[test]
fn neither_imports_warning_only_of_the_unread_zone_temperature() {
    assert_snapshot(&NEITHER);
}
