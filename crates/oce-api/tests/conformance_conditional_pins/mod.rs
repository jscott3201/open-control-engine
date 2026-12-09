//! Facade outcomes for conditional wiring, including frame slots after specialization.

use oce_api::Engine;
use oce_diag::DiagCode;
use serde_json::Value;

use super::{CompositeRejection, composite_corpus_dir};

pub(super) const REJECTIONS: &[CompositeRejection] = &[
    (
        "conditional_leaf_target.jsonld",
        None,
        &[(
            DiagCode::SingleAssignment,
            Some("http://example.org#Choice.sink.u"),
            "input is multiply driven (in-degree 2)",
        )],
    ),
    (
        "conditional_root_target.jsonld",
        None,
        &[(
            DiagCode::SingleAssignment,
            Some("http://example.org#Choice.y"),
            "boundary output is multiply driven (distinct drivers 2)",
        )],
    ),
    (
        "conditional_input_lost_driver.jsonld",
        None,
        &[(
            DiagCode::SingleAssignment,
            Some("http://example.org#Choice.sink.u"),
            "input is undriven (in-degree 0)",
        )],
    ),
    (
        "conditional_output_lost_driver.jsonld",
        None,
        &[(
            DiagCode::InactiveConditionalNode,
            Some("http://example.org#Choice.y"),
            "declared boundary output is driven only by inactive conditional nodes",
        )],
    ),
    (
        "conditional_edge_direction.jsonld",
        None,
        &[(
            DiagCode::DirectionMismatch,
            Some("http://example.org#Choice.src.y"),
            "connection to an inactive conditional node is not output→input",
        )],
    ),
    (
        "conditional_edge_type.jsonld",
        None,
        &[(
            DiagCode::TypeMismatch,
            Some("http://example.org#Choice.src.y"),
            "connected types differ: Real → Boolean",
        )],
    ),
    (
        "conditional_edge_unresolved.jsonld",
        None,
        &[(
            DiagCode::UnresolvedReference,
            Some("http://example.org#Choice.unknown.u"),
            "connection target not found",
        )],
    ),
];

fn fixture(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(composite_corpus_dir().join(name)).unwrap()).unwrap()
}

fn declaration<'a>(document: &'a mut Value, local: &str) -> &'a mut Value {
    let id = format!("http://example.org#Choice.{local}");
    document["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|node| node["@id"] == id)
        .unwrap()
}

#[test]
fn false_root_ports_have_no_frame_slots() {
    let mut document = fixture("accepted/conditional_root_slots.jsonld");
    for (enabled, inputs, outputs) in [
        (false, vec!["v"], vec!["z"]),
        (true, vec!["u", "v"], vec!["y", "z"]),
    ] {
        declaration(&mut document, "have")["S231:value"] = Value::Bool(enabled);
        let mut engine = Engine::new();
        let (report, _) = engine
            .load_cxf(&serde_json::to_vec(&document).unwrap())
            .unwrap();
        assert!(report.warnings.is_empty());
        let slots = engine.frame_slots().unwrap();
        let names = |locals: &[&str]| {
            locals
                .iter()
                .map(|s| format!("http://example.org#Choice.{s}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            slots.inputs().iter().map(|i| &i.path).collect::<Vec<_>>(),
            names(&inputs).iter().collect::<Vec<_>>()
        );
        assert_eq!(slots.outputs(), names(&outputs));
    }
}

#[test]
fn unread_root_input_and_never_connected_root_output_warn_instead_of_refusing() {
    let mut unread = fixture("accepted/conditional_root_slots.jsonld");
    let port = declaration(&mut unread, "u").as_object_mut().unwrap();
    port.remove("S231:isConditionalComponent");
    port.remove("S231:conditionalExpression");
    let mut never_connected = fixture("rejected/conditional_output_lost_driver.jsonld");
    declaration(&mut never_connected, "src.y")
        .as_object_mut()
        .unwrap()
        .remove("S231:isConnectedTo");
    for (document, code, subject) in [
        (
            unread,
            DiagCode::UnusedBoundaryInput,
            "http://example.org#Choice.u",
        ),
        (
            never_connected,
            DiagCode::UndrivenBoundaryOutput,
            "http://example.org#Choice.y",
        ),
    ] {
        let (report, _) = Engine::new()
            .load_cxf(&serde_json::to_vec(&document).unwrap())
            .unwrap();
        assert_eq!(report.warnings.len(), 1);
        let warning = &report.warnings[0];
        assert_eq!(
            (warning.code, warning.subject.as_deref(), warning.is_error()),
            (code, Some(subject), false)
        );
    }
}
