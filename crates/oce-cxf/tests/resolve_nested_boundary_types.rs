//! The data type a nested composite's own boundary port declares (issue #831; owner ruling of
//! 2026-12-01: the type must be declared).
//!
//! Rule 6 erases a nested composite's boundary ports, and nothing compared their type: a port
//! with no `@type`, one whose `isOfDataType` names no type and a Real port between Integer
//! connectors all loaded. CDL §7.10 lets only connectors of one data type be connected, and a CDL
//! connector is always an instance of a typed connector class. Two rules now hold:
//!
//! - the type is derived as a connector's is, refused with the diagnostic a connector gets;
//! - it equals the type of every active end it is connected with (a block port, a member the
//!   derivation synthesizes, a root port, another nested port), or each disagreeing relation is
//!   `type-mismatch`, subject the nested end (the driven one where both are nested).
//!
//! Every refusal is pinned as the complete diagnostic list, stated by hand.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::resolve_nested_boundary_terms::{
    INNER_INPUT, INNER_OUTPUT, NESTED, OUTER_INPUT, OUTER_OUTPUT, ROOT_INPUT, base, id, loaded,
    node_mut, refusal, typed,
};

const NO_TYPE: &str = "connector lacks a recognized data type";

fn type_mismatch(from: &str, to: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::TypeMismatch,
        format!("connected types differ: {from} → {to}"),
    )
    .with_subject(subject)
}

/// `doc` with the port `node` declared of the type `kind` (`Integer`, `Boolean`), by its `@type`
/// alone.
fn retyped(mut doc: Json, node: &str, kind: &str) -> Json {
    let role = if node.ends_with(".u") {
        "Input"
    } else {
        "Output"
    };
    node_mut(&mut doc, node).insert("@type".to_owned(), json!(format!("S231:{kind}{role}")));
    doc
}

#[test]
fn a_nested_port_with_no_type_is_refused_as_a_connector_is() {
    for node in NESTED {
        let mut doc = base();
        node_mut(&mut doc, node).remove("@type");
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(DiagCode::MalformedDocument, NO_TYPE).with_subject(node)],
            "{node}"
        );
    }
}

#[test]
fn a_nested_port_whose_datatype_names_no_type_is_refused_as_a_connector_is() {
    for node in NESTED {
        let mut doc = base();
        node_mut(&mut doc, node).insert(
            "S231:isOfDataType".to_owned(),
            json!({ "@id": "http://example.org#NoSuchType" }),
        );
        assert_eq!(
            refusal(&doc),
            [
                Diagnostic::error(DiagCode::UnresolvedReference, "unresolved isOfDataType")
                    .with_subject("http://example.org#NoSuchType")
            ],
            "{node}"
        );
    }
}

#[test]
fn a_string_nested_port_is_refused_as_a_connector_is() {
    for node in NESTED {
        let doc = retyped(base(), node, "String");
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(
                DiagCode::MalformedDocument,
                "String connector not permitted (§7.8)"
            )
            .with_subject(node)],
            "{node}"
        );
    }
}

#[test]
fn an_analog_nested_port_warns_as_a_connector_does_and_loads_as_real() {
    // Derived as a connector's type is, an `Analog` term is Real with the connector's warning:
    // new with issue #831, as nothing derived a nested port's type before. The model is the
    // Real one.
    let plain = loaded(&base());
    for node in [OUTER_INPUT, OUTER_OUTPUT] {
        let doc = retyped(base(), node, "Analog");
        let bytes = serde_json::to_vec(&doc).expect("serialize");
        let (mut graph, report) = oce_cxf::import_cxf(&bytes, &oce_cxf::ResolveOptions::default())
            .unwrap_or_else(|error| panic!("{node}: expected a load: {error:?}"));
        assert_eq!(
            report.diagnostics,
            [Diagnostic::warning(
                DiagCode::AnalogCoercedToReal,
                "Analog connector coerced to Real"
            )
            .with_subject(node)],
            "{node}"
        );
        let _ = oce_validate::unify_attributes(&mut graph).unwrap();
        graph.signals.clear();
        assert_eq!(format!("{graph:?}"), plain, "{node}");
    }
}

#[test]
fn a_declared_type_wins_over_the_type_term_as_on_a_connector() {
    // `isOfDataType` Real on a port whose `@type` reads Integer is Real, and agrees.
    let mut doc = retyped(base(), OUTER_INPUT, "Integer");
    node_mut(&mut doc, OUTER_INPUT).insert(
        "S231:isOfDataType".to_owned(),
        json!({ "@id": "S231:Real" }),
    );
    assert_eq!(loaded(&doc), loaded(&base()));
}

#[test]
fn a_nested_port_of_another_type_than_its_connectors_is_refused_once_per_relation() {
    // `outer.u` between the root input and `outer.inner.u`: the second relation joins two nested
    // ports, and names the driven one.
    assert_eq!(
        refusal(&retyped(base(), OUTER_INPUT, "Integer")),
        [
            type_mismatch("Integer", "Real", INNER_INPUT),
            type_mismatch("Real", "Integer", OUTER_INPUT),
        ]
    );
    // `outer.inner.u` between `outer.u` and the gain's input.
    assert_eq!(
        refusal(&retyped(base(), INNER_INPUT, "Integer")),
        [
            type_mismatch("Integer", "Real", INNER_INPUT),
            type_mismatch("Real", "Integer", INNER_INPUT),
        ]
    );
    // `outer.inner.y` between the gain's output and `outer.y`.
    assert_eq!(
        refusal(&retyped(base(), INNER_OUTPUT, "Boolean")),
        [
            type_mismatch("Real", "Boolean", INNER_OUTPUT),
            type_mismatch("Boolean", "Real", OUTER_OUTPUT),
        ]
    );
    // `outer.y`, fanned out to two Real gains: the two relations to them are one refusal.
    assert_eq!(
        refusal(&retyped(base(), OUTER_OUTPUT, "Boolean")),
        [
            type_mismatch("Boolean", "Real", OUTER_OUTPUT),
            type_mismatch("Real", "Boolean", OUTER_OUTPUT),
        ]
    );
}

#[test]
fn a_relation_authored_from_either_end_or_twice_is_one_refusal() {
    // `outer.inner.u` also authors the relation `outer.u` authors, and the gain's input authors
    // the one `outer.inner.u` authors: each relation is still compared once.
    let mut doc = retyped(base(), INNER_INPUT, "Integer");
    node_mut(&mut doc, INNER_INPUT).insert(
        "S231:isConnectedTo".to_owned(),
        json!([{ "@id": id("outer.inner.gain.u") }, { "@id": OUTER_INPUT }]),
    );
    node_mut(&mut doc, &id("outer.inner.gain.u")).insert(
        "S231:isConnectedTo".to_owned(),
        json!({ "@id": INNER_INPUT }),
    );
    assert_eq!(
        refusal(&doc),
        [
            type_mismatch("Integer", "Real", INNER_INPUT),
            type_mismatch("Real", "Integer", INNER_INPUT),
        ]
    );
}

/// [`typed`] (`u → outer.u → outer.blk.u`, Integer throughout, `outer.blk` an `IntegerToReal`)
/// with `outer.u` declared Real.
fn real_between_integers() -> Json {
    let mut doc = typed("Integer", "Conversions.IntegerToReal");
    node_mut(&mut doc, OUTER_INPUT).insert("@type".to_owned(), json!("S231:RealInput"));
    doc
}

#[test]
fn a_real_nested_port_between_integer_connectors_is_refused() {
    // The issue's repro: before #831 it loaded, as the model `u → outer.blk.u`.
    assert_eq!(
        refusal(&real_between_integers()),
        [
            type_mismatch("Integer", "Real", OUTER_INPUT),
            type_mismatch("Real", "Integer", OUTER_INPUT),
        ]
    );
}

#[test]
fn a_member_typed_by_its_class_alone_is_compared_by_that_type() {
    // `outer.blk` derives its interface from `hasInstance`: its input `u` has no node, so the
    // derivation synthesizes it, an Integer by the class signature, and a member node with no
    // declared type is typed the same way. Each is held against `outer.u`.
    for member_node in [false, true] {
        let mut doc = real_between_integers();
        let block = node_mut(&mut doc, &id("outer.blk"));
        block.remove("S231:hasInput");
        block.remove("S231:hasOutput");
        block.insert(
            "S231:hasInstance".to_owned(),
            json!([{ "@id": id("outer.blk.u") }, { "@id": id("outer.blk.y") }]),
        );
        let graph = doc["@graph"].as_array_mut().expect("@graph");
        graph.retain(|node| node["@id"] != json!(id("outer.blk.u")));
        if member_node {
            graph.push(json!({ "@id": id("outer.blk.u") }));
        }
        assert_eq!(
            refusal(&doc),
            [
                type_mismatch("Integer", "Real", OUTER_INPUT),
                type_mismatch("Real", "Integer", OUTER_INPUT),
            ],
            "member node: {member_node}"
        );
        // Declared Integer, the nested port agrees, and the model loads.
        node_mut(&mut doc, OUTER_INPUT).insert("@type".to_owned(), json!("S231:IntegerInput"));
        loaded(&doc);
    }
}

#[test]
fn a_nested_port_that_agrees_with_every_connector_loads_unchanged() {
    // Declared by `isOfDataType` alone, or by both spellings, the model is the one the `@type`
    // gives.
    let plain = loaded(&base());
    for node in NESTED {
        let mut doc = base();
        node_mut(&mut doc, node).remove("@type");
        node_mut(&mut doc, node).insert(
            "S231:isOfDataType".to_owned(),
            json!({ "@id": "S231:Real" }),
        );
        assert_eq!(loaded(&doc), plain, "{node}");
    }
    loaded(&typed("Integer", "Conversions.IntegerToReal"));
    loaded(&typed("Boolean", "Conversions.BooleanToReal"));
}

#[test]
fn a_disabled_end_is_left_to_the_dropped_edge_check() {
    // A disabled Boolean block inside `outer.inner` wired to the Real `outer.inner.u` is a
    // relation Step 9 drops and checks, expanded onto the root input that drives it, which it
    // names; this rule does not compare it again.
    let mut doc = base();
    let graph = doc["@graph"].as_array_mut().expect("@graph");
    graph.extend([
        json!({ "@id": id("outer.inner.have"), "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": "S231:Boolean" }, "S231:value": false }),
        json!({ "@id": id("outer.inner.dis"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Logical.Not",
            "S231:isConditionalComponent": true, "S231:conditionalExpression": "have",
            "S231:hasInput": { "@id": id("outer.inner.dis.u") },
            "S231:hasOutput": { "@id": id("outer.inner.dis.y") } }),
        json!({ "@id": id("outer.inner.dis.u"), "@type": "S231:BooleanInput" }),
        json!({ "@id": id("outer.inner.dis.y"), "@type": "S231:BooleanOutput" }),
    ]);
    let inner = node_mut(&mut doc, &id("outer.inner"));
    inner.insert(
        "S231:containsBlock".to_owned(),
        json!([{ "@id": id("outer.inner.gain") }, { "@id": id("outer.inner.dis") }]),
    );
    inner.insert(
        "S231:hasParameter".to_owned(),
        json!({ "@id": id("outer.inner.have") }),
    );
    node_mut(&mut doc, INNER_INPUT).insert(
        "S231:isConnectedTo".to_owned(),
        json!([{ "@id": id("outer.inner.gain.u") }, { "@id": id("outer.inner.dis.u") }]),
    );
    assert_eq!(
        refusal(&doc),
        [type_mismatch("Real", "Boolean", ROOT_INPUT)]
    );
}
