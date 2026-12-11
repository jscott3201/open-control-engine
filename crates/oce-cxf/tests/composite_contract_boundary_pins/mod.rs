//! Pin-table data for the contract corpus's untagged boundary-interface machinery — the root
//! `hasOutput` / `hasInput` declarations that load but enter no point surface, and the three
//! double-driver shapes of a child input (§7.10 single assignment) — consumed by
//! `composite_contract_corpus.rs`'s assembled warned and rejected tables, which the guards there
//! compare against the disk as one table each.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value, json};

/// The two spellings preserve the same live outside driver and surviving boundary output.
const OUTSIDE_DRIVER_GRAPH: &str = "tests/fixtures/golden/composite_contract_disabled_nested_output_with_outside_driver.modelgraph.txt";

/// Accepted near-misses at a nested boundary, with their warning-free model graphs.
pub(crate) const ACCEPTED: [(&str, &str); 3] = [
    (
        "accepted/disabled_nested_output_with_outside_driver.jsonld",
        OUTSIDE_DRIVER_GRAPH,
    ),
    (
        "accepted/undirected_interior_port_with_outside_driver.jsonld",
        OUTSIDE_DRIVER_GRAPH,
    ),
    (
        "accepted/nested_input_distinct_output_owners.jsonld",
        "tests/fixtures/golden/composite_contract_nested_input_distinct_output_owners.modelgraph.txt",
    ),
];

/// Removing a nested port's live driver leaves its root output undriven as well.
pub(crate) fn nested_rejections() -> Vec<(&'static str, Vec<Diagnostic>)> {
    [
        (
            "rejected/disabled_nested_output_undirected_driver.jsonld",
            DiagCode::MalformedDocument,
            "p.sub.d.y",
            "inactive conditional port is declared both an input and an output, so a connection to it has no direction",
        ),
        (
            "rejected/nested_input_shared_active_output.jsonld",
            DiagCode::MalformedDocument,
            "p.p",
            "connector referenced by multiple instance ports",
        ),
        (
            "rejected/disabled_nested_output_without_outside_driver.jsonld",
            DiagCode::DirectionMismatch,
            "p.sub.u",
            "connection between an input and an output of one nested composite cannot be read: it \
          is a pass-through inside the composite or feedback outside it, and the composite's \
          other connections do not decide which",
        ),
        (
            "rejected/nested_input_one_active_owner_dropped.jsonld",
            DiagCode::InactiveConditionalNode,
            "p.sub.u",
            "nested composite input is driven only by inactive conditional nodes",
        ),
    ]
    .into_iter()
    .map(|(fixture, code, subject, message)| {
        (
            fixture,
            vec![
                Diagnostic::error(code, message)
                    .with_subject(format!("http://example.org#{subject}")),
                Diagnostic::warning(
                    DiagCode::UndrivenBoundaryOutput,
                    "declared boundary output has no internal driver",
                )
                .with_subject("http://example.org#p.y".to_owned()),
            ],
        )
    })
    .collect()
}

fn conflicting_port(subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "connector referenced by multiple instance ports",
    )
    .with_subject(format!("http://example.org#{subject}"))
}

fn undirected_root_port() -> Diagnostic {
    Diagnostic::error(
        DiagCode::DirectionMismatch,
        "inactive conditional port is declared both an input and an output, so a connection to it has no direction",
    )
    .with_subject("http://example.org#p.p".to_owned())
}

/// Active port declarations still conflict when specialization removes the connector.
pub(crate) fn port_claim_rejections() -> Vec<(&'static str, Vec<Diagnostic>)> {
    [
        (
            "rejected/nested_input_dual_port_pruned_by_lister.jsonld",
            "p.p",
        ),
        ("rejected/nested_input_dual_port_with_guard.jsonld", "p.p"),
        (
            "rejected/disabled_nested_output_dual_boundary_driver.jsonld",
            "p.outer.inner.p",
        ),
        (
            "rejected/conditional_nested_output_shared_with_leaf.jsonld",
            "p.sub.p",
        ),
        (
            "rejected/root_dual_port_to_disabled_nested_input.jsonld",
            "p.p",
        ),
        ("rejected/root_shares_disabled_nested_input.jsonld", "p.p"),
        ("rejected/root_shares_disabled_nested_output.jsonld", "p.p"),
    ]
    .into_iter()
    .map(|(fixture, subject)| (fixture, vec![conflicting_port(subject)]))
    .chain(
        [
            "rejected/root_dual_port_claimed_by_leaf.jsonld",
            "rejected/root_dual_port_claimed_by_nested_composite.jsonld",
        ]
        .map(|fixture| (fixture, vec![undirected_root_port()])),
    )
    .collect()
}

fn node<'a>(document: &'a mut Value, local: &str) -> &'a mut Value {
    let iri = format!("http://example.org#{local}");
    document["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|node| node["@id"] == iri)
        .expect("fixture node")
}

#[test]
fn either_nested_input_exposes_the_dual_leaf_claim_on_its_own() {
    for fixture in [
        "rejected/nested_input_dual_port_pruned_by_lister.jsonld",
        "rejected/nested_input_dual_port_with_guard.jsonld",
    ] {
        let mut document: Value = serde_json::from_str(&super::read_fixture(fixture)).unwrap();
        for peer in ["p.sub.u", "p.sub.ud"] {
            node(&mut document, "p.p")["S231:isConnectedTo"] =
                json!({ "@id": format!("http://example.org#{peer}") });
            assert_eq!(
                super::reject(&document.to_string()),
                vec![conflicting_port("p.p")],
                "{fixture} to {peer}"
            );
        }
    }
}

#[test]
fn the_leaf_can_author_the_shared_nested_port_relation() {
    let fixture = "rejected/conditional_nested_output_shared_with_leaf.jsonld";
    let mut document: Value = serde_json::from_str(&super::read_fixture(fixture)).unwrap();
    node(&mut document, "p.sub.p")
        .as_object_mut()
        .unwrap()
        .remove("S231:isConnectedTo");
    node(&mut document, "p.c.y")["S231:isConnectedTo"] =
        json!({ "@id": "http://example.org#p.sub.p" });
    assert_eq!(
        super::reject(&document.to_string()),
        vec![conflicting_port("p.sub.p")]
    );
    // With only the composite claiming its port, the two outputs have known directions.
    node(&mut document, "p.a")["S231:hasOutput"] = json!({ "@id": "http://example.org#p.a.y" });
    assert_eq!(
        super::reject(&document.to_string()),
        vec![Diagnostic::error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input"
        )]
    );
}

#[test]
fn a_pruned_lister_declaring_both_directions_does_not_duplicate_the_claim_error() {
    let fixture = "rejected/nested_input_dual_port_pruned_by_lister.jsonld";
    let mut document: Value = serde_json::from_str(&super::read_fixture(fixture)).unwrap();
    node(&mut document, "p.d")["S231:hasInput"] = json!({ "@id": "http://example.org#p.p" });
    assert_eq!(
        super::reject(&document.to_string()),
        vec![conflicting_port("p.p")]
    );
}

#[test]
fn the_root_port_with_a_disabled_nested_output_peer_is_refused_once() {
    let fixture = "rejected/root_dual_port_to_disabled_nested_input.jsonld";
    let mut document: Value = serde_json::from_str(&super::read_fixture(fixture)).unwrap();
    let sub = node(&mut document, "p.sub").as_object_mut().unwrap();
    let port = sub.remove("S231:hasInput").unwrap();
    sub.insert("S231:hasOutput".to_owned(), port);
    node(&mut document, "p.sub.ud")["@type"] = json!("S231:RealOutput");
    assert_eq!(
        super::reject(&document.to_string()),
        vec![conflicting_port("p.p")]
    );
}

#[test]
fn one_active_peer_decides_the_root_port_diagnostic_in_either_edge_order() {
    let fixture = "rejected/root_dual_port_to_disabled_nested_input.jsonld";
    let mut document: Value = serde_json::from_str(&super::read_fixture(fixture)).unwrap();
    // The disabled nested peer requires a port-claim check. The active leaf, even though
    // it is not a nested boundary, makes the direction diagnostic take precedence.
    for (first, second) in [("p.sub.ud", "p.sub.c.y"), ("p.sub.c.y", "p.sub.ud")] {
        node(&mut document, "p.p")["S231:isConnectedTo"] = json!([
            { "@id": format!("http://example.org#{first}") },
            { "@id": format!("http://example.org#{second}") }
        ]);
        assert_eq!(
            super::reject(&document.to_string()),
            vec![undirected_root_port()]
        );
    }
}

/// The warned boundary-interface fixtures with their exact, complete warning vectors: an
/// undriven declared output and an unread declared input, each its declaration's only
/// representation.
pub(crate) fn warnings() -> Vec<(&'static str, Vec<Diagnostic>)> {
    [
        (
            "warned/undriven_boundary_output.jsonld",
            DiagCode::UndrivenBoundaryOutput,
            "http://example.org#M.y",
            "declared boundary output has no internal driver",
        ),
        (
            "warned/unused_boundary_input.jsonld",
            DiagCode::UnusedBoundaryInput,
            "http://example.org#M.v",
            "declared boundary input is read by no connection",
        ),
    ]
    .into_iter()
    .map(|(fixture, code, subject, message)| {
        (
            fixture,
            vec![Diagnostic::warning(code, message).with_subject(subject.to_owned())],
        )
    })
    .collect()
}

/// The double-driver fixtures with their exact, complete refusal vectors: every shape of a child
/// input with two drivers — two block outputs, two root boundary inputs, one of each (issue #472)
/// — refuses with `single-assignment` at the driven input's authored IRI, plus the authoring
/// note's `econ_enable` worked example with the issue's extra `TOut -> hys.u` connection.
pub(crate) fn rejections() -> Vec<(&'static str, Vec<Diagnostic>)> {
    [
        (
            "rejected/double_driver_two_block_outputs.jsonld",
            "http://example.org#M.abs.u",
            "input is multiply driven (in-degree 2)",
        ),
        (
            "rejected/double_driver_two_boundary_inputs.jsonld",
            "http://example.org#M.abs.u",
            "input is driven by distinct boundary inputs",
        ),
        (
            "rejected/double_driver_block_output_and_boundary_input.jsonld",
            "http://example.org#M.abs.u",
            "input is driven by a block output and a boundary input",
        ),
        (
            "rejected/double_driver_econ_enable.jsonld",
            "http://example.org#econ_enable.hys.u",
            "input is driven by a block output and a boundary input",
        ),
    ]
    .into_iter()
    .map(|(fixture, subject, message)| {
        (
            fixture,
            vec![
                Diagnostic::error(DiagCode::SingleAssignment, message)
                    .with_subject(subject.to_owned()),
            ],
        )
    })
    .collect()
}
