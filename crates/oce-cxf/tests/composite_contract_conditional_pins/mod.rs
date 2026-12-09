//! Authored edges survive in the document; only edges between active endpoints enter the graph.

use oce_diag::{DiagCode, Diagnostic};

use super::{error_with_subject, import_ok, read_fixture};

pub(super) fn accepted() -> impl Iterator<Item = (String, String)> {
    [
        "conditional_leaf_target",
        "conditional_root_target",
        "conditional_fan_out",
        "conditional_alternatives",
        "conditional_root_slots",
    ]
    .into_iter()
    .map(|stem| {
        (
            format!("accepted/{stem}.jsonld"),
            format!("tests/fixtures/golden/composite_contract_{stem}.modelgraph.txt"),
        )
    })
}

pub(super) fn rejections() -> Vec<(&'static str, Vec<Diagnostic>)> {
    [
        (
            "rejected/conditional_leaf_target.jsonld",
            DiagCode::SingleAssignment,
            "sink.u",
            "input is multiply driven (in-degree 2)",
        ),
        (
            "rejected/conditional_root_target.jsonld",
            DiagCode::SingleAssignment,
            "y",
            "boundary output is multiply driven (distinct drivers 2)",
        ),
        (
            "rejected/conditional_input_lost_driver.jsonld",
            DiagCode::SingleAssignment,
            "sink.u",
            "input is undriven (in-degree 0)",
        ),
        (
            "rejected/conditional_output_lost_driver.jsonld",
            DiagCode::InactiveConditionalNode,
            "y",
            "declared boundary output is driven only by inactive conditional nodes",
        ),
        (
            "rejected/conditional_edge_direction.jsonld",
            DiagCode::DirectionMismatch,
            "src.y",
            "connection to an inactive conditional node is not output→input",
        ),
        (
            "rejected/conditional_edge_type.jsonld",
            DiagCode::TypeMismatch,
            "src.y",
            "connected types differ: Real → Boolean",
        ),
        (
            "rejected/conditional_edge_unresolved.jsonld",
            DiagCode::UnresolvedReference,
            "unknown.u",
            "connection target not found",
        ),
    ]
    .into_iter()
    .map(|(file, code, end, message)| {
        (
            file,
            vec![error_with_subject(
                code,
                &format!("http://example.org#Choice.{end}"),
                message,
            )],
        )
    })
    .collect()
}

#[test]
fn activating_only_the_common_target_changes_both_dropped_edges_to_a_conflict() {
    for target in ["conditional_leaf_target", "conditional_root_target"] {
        let disabled = read_fixture(&format!("accepted/{target}.jsonld"));
        let enabled = read_fixture(&format!("rejected/{target}.jsonld"));
        assert_eq!(
            disabled.replace("\"S231:value\": false", "\"S231:value\": true"),
            enabled
        );
    }
}

#[test]
fn complementary_guards_keep_the_selected_source_at_either_binding() {
    let fixture = read_fixture("accepted/conditional_alternatives.jsonld");
    for (binding, source) in [("false", "second"), ("true", "first")] {
        let graph = import_ok(&fixture.replace(
            "\"S231:value\": false",
            &format!("\"S231:value\": {binding}"),
        ));
        assert_eq!(graph.connections.len(), 1);
        let edge = &graph.connections[0];
        assert_eq!(
            graph.connectors[edge.from.0 as usize].iri.as_deref(),
            Some(format!("http://example.org#Choice.{source}.y").as_str())
        );
        assert_eq!(
            graph.connectors[edge.to.0 as usize].iri.as_deref(),
            Some("http://example.org#Choice.sink.u")
        );
    }
}
