//! Every tracked CXF fixture imports byte-identically under strict-finite parameter grounding
//! (issue #362).
//!
//! Parameter grounding refuses non-finite literals and non-finite expression intermediates at every
//! composite level. That refusal must be invisible to every legitimate document: this suite walks
//! every `.jsonld` fixture checked into the workspace (crate fixtures and the vendored CXF
//! translations), imports it, and compares a SHA-256 of the historical import outcome — the full
//! `ModelGraph` debug rendering plus every diagnostic on success, or the full error on refusal —
//! against a checked-in golden. The corpus is the `git ls-files` set, so untracked local files never
//! enter it. The projection below excludes the new provenance sidecar and verifies the nine
//! newly read QUDT quantities before restoring their historical absence. It also writes a refusal
//! without the name that its field got later (issue #1387). All other fields and diagnostics must
//! still match, and no fixture may report `non-finite-parameter`.
//!
//! Regenerate deliberately with `OCE_BLESS=1 cargo test -p oce-cxf --test parameter_grounding_corpus`
//! and explain any diff.

mod bless;

use std::path::{Path, PathBuf};
use std::process::Command;

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use sha2::{Digest, Sha256};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn golden_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/fixture_corpus_import.txt")
}

/// Every git-tracked `.jsonld` under `crates/` and `third_party/`, as sorted workspace-relative
/// paths. Enumerated with `git ls-files` (as `hooks_truthiness` does) so an untracked local file
/// can neither join the corpus nor shift its pinned size.
fn corpus() -> Vec<(String, PathBuf)> {
    let root = workspace_root();
    let output = Command::new("git")
        .args(["ls-files", "-z", "--", "crates", "third_party"])
        .current_dir(&root)
        .output()
        .expect("enumerate tracked repository files");
    assert!(output.status.success(), "git ls-files failed");
    let mut corpus: Vec<_> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8(path.to_vec()).expect("tracked path is UTF-8"))
        .filter(|rel| rel.ends_with(".jsonld"))
        .map(|rel| {
            let path = root.join(&rel);
            (rel, path)
        })
        .collect();
    corpus.sort();
    corpus
}

fn historical_model(rel: &str, mut graph: oce_model::ModelGraph) -> String {
    use oce_model::Attrs;
    const G36: &str = "third_party/modelica-buildings-cdl/cxf/Buildings/Controls/OBC/ASHRAE/G36/";
    let ports: &[&str] = match rel.strip_prefix(G36) {
        Some("AHUs/MultiZone/VAV/SetPoints/ReliefFan.jsonld") => &["dpBui", "yDpBui"],
        Some("AHUs/MultiZone/VAV/SetPoints/SupplySignals.jsonld") => &["TAirSup", "TAirSupSet"],
        Some("Generic/TimeSuppression.jsonld") => &["TSet", "TZon"],
        Some("ThermalZones/ControlLoops.jsonld") => &["TCooSet", "THeaSet", "TZon"],
        _ => &[],
    };
    for port in ports {
        let mut attrs = graph
            .boundary_inputs
            .iter_mut()
            .map(|b| (&b.iri, &mut b.attrs))
            .chain(
                graph
                    .boundary_outputs
                    .iter_mut()
                    .map(|b| (&b.iri, &mut b.attrs)),
            )
            .filter(|(iri, _)| iri.rsplit('.').next() == Some(*port));
        let Some((_, Attrs::Real(real))) = attrs.next() else {
            panic!("{rel}: missing Real {port}")
        };
        let expected = if rel.ends_with("/ReliefFan.jsonld") {
            "http://qudt.org/vocab/quantitykind#Pressure"
        } else {
            "http://qudt.org/vocab/quantitykind#ThermodynamicTemperature"
        };
        assert_eq!(
            real.quantity.take().as_deref(),
            Some(expected),
            "{rel}: {port}"
        );
        assert!(attrs.next().is_none());
    }
    graph.signals.clear();
    // Invert the new cold field only, retaining the pre-interface Debug pin.
    graph.interface = None;
    let rendered =
        format!("{graph:?}").replacen("ModelGraph { interface: None, ", "ModelGraph { ", 1);
    format!("{} }}", rendered.strip_suffix(", signals: [] }").unwrap())
}

/// The debug rendering of a refusal from before its field had a name (issue #1387), which the pins
/// hold. What the field holds must still match them.
fn historical_refusal(error: &CxfError) -> String {
    match error {
        CxfError::Json { source, .. } => format!("Json({source:?})"),
        CxfError::Validation { diagnostics, .. } => format!("Validation({diagnostics:?})"),
        other => format!("{other:?}"),
    }
}

fn outcome_line(rel: &str, bytes: &[u8]) -> String {
    let (status, rendered) = match import_cxf(bytes, &ResolveOptions::default()) {
        Ok((graph, report)) => (
            "ok",
            format!("{}\n{:?}", historical_model(rel, graph), report.diagnostics),
        ),
        Err(error) => ("err", historical_refusal(&error)),
    };
    assert!(
        !rendered.contains("NonFiniteParameter"),
        "{rel}: no tracked fixture may carry a non-finite parameter"
    );
    let digest = Sha256::digest(rendered.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{rel} {status} {hex}")
}

#[test]
fn every_tracked_fixture_imports_byte_identically() {
    // The nested-boundary, conditional-driver and port-claim fixtures have separate ledgers. Partition
    // the tracked documents so each is compared exactly once and the original golden stays intact.
    let (controls, corpus): (Vec<_>, Vec<_>) = corpus().into_iter().partition(|(rel, _)| {
        matches!(
            rel.strip_prefix("crates/oce-cxf/tests/fixtures/composite_contract/"),
            Some(
                "accepted/disabled_nested_output_with_outside_driver.jsonld"
                    | "accepted/undirected_interior_port_with_outside_driver.jsonld"
                    | "accepted/nested_input_distinct_output_owners.jsonld"
                    | "rejected/disabled_nested_output_without_outside_driver.jsonld"
                    | "rejected/nested_input_one_active_owner_dropped.jsonld"
                    | "rejected/nested_input_shared_active_output.jsonld"
                    | "rejected/disabled_nested_output_undirected_driver.jsonld"
            )
        )
    });
    let (conditional, corpus): (Vec<_>, Vec<_>) = corpus.into_iter().partition(|(rel, _)| {
        matches!(
            rel.strip_prefix("crates/oce-cxf/tests/fixtures/composite_contract/"),
            Some(
                "accepted/conditional_alternatives.jsonld"
                    | "accepted/conditional_fan_out.jsonld"
                    | "accepted/conditional_leaf_target.jsonld"
                    | "accepted/conditional_root_slots.jsonld"
                    | "accepted/conditional_root_target.jsonld"
                    | "rejected/conditional_edge_direction.jsonld"
                    | "rejected/conditional_edge_type.jsonld"
                    | "rejected/conditional_edge_unresolved.jsonld"
                    | "rejected/conditional_input_lost_driver.jsonld"
                    | "rejected/conditional_leaf_target.jsonld"
                    | "rejected/conditional_output_lost_driver.jsonld"
                    | "rejected/conditional_root_target.jsonld"
            )
        )
    });
    let (port_claims, corpus): (Vec<_>, Vec<_>) = corpus.into_iter().partition(|(rel, _)| {
        matches!(
            rel.strip_prefix("crates/oce-cxf/tests/fixtures/composite_contract/rejected/"),
            Some(
                "conditional_nested_output_shared_with_leaf.jsonld"
                    | "disabled_nested_output_dual_boundary_driver.jsonld"
                    | "nested_input_dual_port_pruned_by_lister.jsonld"
                    | "nested_input_dual_port_with_guard.jsonld"
                    | "root_dual_port_claimed_by_leaf.jsonld"
                    | "root_dual_port_claimed_by_nested_composite.jsonld"
                    | "root_dual_port_to_disabled_nested_input.jsonld"
                    | "root_shares_disabled_nested_input.jsonld"
                    | "root_shares_disabled_nested_output.jsonld"
            )
        )
    });
    // The original corpus tracks 247 `.jsonld` files; a walk that silently shrinks fails here. One of
    // them, the vendored `cxf-core/CXF-Core.jsonld` (issue #499), is the upstream class library
    // rather than a sequence; its import outcome is pinned like every other file's. Two are the
    // extension-block refusal fixtures under `invalid/` (issue #537). One is the vendored
    // `CoolingCoilValve` translation of the Building 33 example (issue #661). One is the pulse
    // snapshot model of `oce-api`'s settled-value tests (issue #800). Four are the
    // `Utilities.OptimalStart` specializations under `fixtures/utilities/` (GitHub #832).
    // Seven are library fault-rule mutants (GitHub #517, issue #1235). One is the moving-average
    // counter of `oce-api`'s restart tests (issue #1235). Two are the models of `oce-api`'s
    // previous-time-layout refusal tests (issues #1231 and #1232). Five are the library rules with
    // moving windows of its frame-period tests (issue #1314). One is the `LimitSlewRate` model of
    // its replay tests (issue #1338).
    assert_eq!(corpus.len(), 247, "fixture corpus size changed");
    assert_eq!(controls.len(), 7, "nested-boundary fixture count changed");
    compare_corpus(&corpus, &golden_path());
    compare_corpus(
        &controls,
        &golden_path().with_file_name("nested_boundary_import.txt"),
    );
    assert_eq!(
        conditional.len(),
        12,
        "conditional fixture corpus size changed"
    );
    compare_corpus(
        &conditional,
        &golden_path().with_file_name("conditional_driver_import.txt"),
    );
    assert_eq!(port_claims.len(), 9, "port-claim fixture count changed");
    compare_corpus(
        &port_claims,
        &golden_path().with_file_name("port_claim_import.txt"),
    );
}

fn compare_corpus(corpus: &[(String, PathBuf)], golden: &Path) {
    let actual: String = corpus
        .iter()
        .map(|(rel, path)| {
            let bytes = std::fs::read(path).expect("fixture readable");
            outcome_line(rel, &bytes) + "\n"
        })
        .collect();
    if bless::enabled() {
        std::fs::write(golden, &actual).expect("write golden");
        return;
    }
    let expected = std::fs::read_to_string(golden)
        .expect("golden missing — regenerate deliberately with OCE_BLESS=1");
    for (want, got) in expected.lines().zip(actual.lines()) {
        assert_eq!(got, want, "fixture import outcome changed");
    }
    assert_eq!(actual, expected);
}
