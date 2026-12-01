//! Import of the four `Buildings.Controls.OBC.Utilities.OptimalStart` specializations under
//! `fixtures/utilities/`: heating only, cooling only, both, and neither (`fixtures/utilities/
//! README.md` says how they were made and how they differ from the pinned sources).
//!
//! Each fixture imports with the root interface of its specialization, with each
//! `OptimalStartCalculation` instance a nested composite that holds the class's two protected
//! constants, and renders to the checked-in ModelGraph snapshot (`OCE_BLESS=1` regenerates the
//! snapshots). The behaviour of the heating and cooling specializations is checked against the
//! Buildings reference results in `oce-conformance`'s `utilities_optimal_start_lbnl`.

use crate::bless;
use crate::render;

use std::path::PathBuf;

use oce_cxf::{ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Severity};
use oce_model::ModelGraph;
use serde_json::Value;

const CLASS: &str = "http://example.org#Buildings.Controls.OBC.Utilities.OptimalStart";
const CALCULATION: &str =
    "http://example.org#Buildings.Controls.OBC.Utilities.BaseClasses.OptimalStartCalculation";

/// The public parameters `OptimalStart` declares, in the fixtures' order.
const PARAMETERS: [&str; 7] = [
    "computeCooling",
    "computeHeating",
    "nDay",
    "thrOptOn",
    "tOptMax",
    "uHigh",
    "uLow",
];

/// One specialization: its fixture, root, the counts the root declares and the warnings it
/// imports with.
struct Specialization {
    name: &'static str,
    fixture: &'static str,
    /// The root's `containsBlock` entries: its own leaves and its calculation instances.
    entries: usize,
    /// The `OptimalStartCalculation` instances, each with the guard that keeps it.
    calculations: &'static [(&'static str, &'static str)],
    /// The leaf blocks the import lowers to.
    blocks: usize,
    inputs: usize,
    outputs: usize,
    /// The boundary inputs the specialization leaves unread (warned, not refused).
    unread_inputs: &'static [&'static str],
}

const HEATING: Specialization = Specialization {
    name: "optimal_start_heating",
    fixture: include_str!("fixtures/utilities/optimal_start_heating.jsonld"),
    entries: 9,
    calculations: &[("optHea", "computeHeating")],
    blocks: 40,
    inputs: 3,
    outputs: 2,
    unread_inputs: &[],
};

const COOLING: Specialization = Specialization {
    name: "optimal_start_cooling",
    fixture: include_str!("fixtures/utilities/optimal_start_cooling.jsonld"),
    entries: 9,
    calculations: &[("optCoo", "computeCooling")],
    blocks: 40,
    inputs: 3,
    outputs: 2,
    unread_inputs: &[],
};

const HEATING_COOLING: Specialization = Specialization {
    name: "optimal_start_heating_cooling",
    fixture: include_str!("fixtures/utilities/optimal_start_heating_cooling.jsonld"),
    entries: 9,
    calculations: &[("optCoo", "computeCooling"), ("optHea", "computeHeating")],
    blocks: 71,
    inputs: 4,
    outputs: 2,
    unread_inputs: &[],
};

// With neither heating nor cooling computed, `tOpt` is a constant 0 and `TZon` is read by nothing.
const NEITHER: Specialization = Specialization {
    name: "optimal_start_none",
    fixture: include_str!("fixtures/utilities/optimal_start_none.jsonld"),
    entries: 9,
    calculations: &[],
    blocks: 9,
    inputs: 2,
    outputs: 2,
    unread_inputs: &["TZon"],
};

fn root(spec: &Specialization) -> String {
    format!("http://example.org#utilities.source.{}", spec.name)
}

/// The `@id`s a node lists under `key`, one object or a list of them.
fn listed(node: &Value, key: &str) -> Vec<String> {
    let ids = match &node[key] {
        Value::Array(items) => items.iter().collect(),
        Value::Null => Vec::new(),
        one => vec![one],
    };
    ids.into_iter()
        .map(|item| item["@id"].as_str().expect("@id").to_owned())
        .collect()
}

/// The local names (after the last `.`) of `ids`.
fn names(ids: &[String]) -> Vec<&str> {
    ids.iter()
        .map(|id| id.rsplit('.').next().expect("local name"))
        .collect()
}

/// Assert the declared shape of `spec`: the root interface, and each calculation instance a
/// guarded composite with the class's five ports and its two protected constants, declaring no
/// parameter of its own.
fn assert_declared_shape(spec: &Specialization, document: &Value) {
    let graph = document["@graph"].as_array().expect("@graph array");
    let node = |id: &str| {
        graph
            .iter()
            .find(|node| node["@id"] == id)
            .unwrap_or_else(|| panic!("{}: no node {id}", spec.name))
    };
    let top = node(&root(spec));
    assert_eq!(top["@type"], Value::from(CLASS));
    assert_eq!(
        (
            listed(top, "S231:containsBlock").len(),
            listed(top, "S231:hasInput").len(),
            listed(top, "S231:hasOutput").len()
        ),
        (spec.entries, spec.inputs, spec.outputs),
        "{}: declared entries, inputs, outputs",
        spec.name
    );
    assert_eq!(
        names(&listed(top, "S231:hasParameter")),
        PARAMETERS,
        "{}: the root declares OptimalStart's public parameters and nothing else",
        spec.name
    );
    assert_eq!(listed(top, "S231:hasConstant"), Vec::<String>::new());
    let composites: Vec<&str> = graph
        .iter()
        .filter(|node| node["@type"] == CALCULATION)
        .map(|node| node["S231:label"].as_str().expect("label"))
        .collect();
    let wanted: Vec<&str> = spec.calculations.iter().map(|(name, _)| *name).collect();
    assert_eq!(composites, wanted, "{}: calculation instances", spec.name);
    for (name, guard) in spec.calculations {
        let calculation = node(&format!("{}.{name}", root(spec)));
        assert!(
            listed(top, "S231:containsBlock").contains(&format!("{}.{name}", root(spec))),
            "{}: {name} is one of the root's entries",
            spec.name
        );
        assert_eq!(
            calculation["S231:isConditionalComponent"],
            Value::Bool(true)
        );
        assert_eq!(
            calculation["S231:conditionalExpression"],
            Value::from(*guard)
        );
        assert_eq!(
            names(&listed(calculation, "S231:hasConstant")),
            ["tReaMin", "temSloDef"],
            "{}: {name} holds the two protected constants",
            spec.name
        );
        for constant in listed(calculation, "S231:hasConstant") {
            assert_eq!(node(&constant)["@type"], Value::from("S231:Constant"));
        }
        assert_eq!(
            listed(calculation, "S231:hasParameter"),
            Vec::<String>::new(),
            "{}: {name} reads the root's parameters through the enclosing scope",
            spec.name
        );
        assert_eq!(
            (
                names(&listed(calculation, "S231:hasInput")),
                names(&listed(calculation, "S231:hasOutput"))
            ),
            (vec!["TDif", "staCal", "tNexOcc"], vec!["tOpt", "optOn"]),
            "{}: {name} ports",
            spec.name
        );
    }
}

/// Import `spec`, asserting its declared shape and its exact warnings.
fn import(spec: &Specialization) -> ModelGraph {
    let document: Value = serde_json::from_str(spec.fixture).expect("fixture JSON");
    assert_declared_shape(spec, &document);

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
