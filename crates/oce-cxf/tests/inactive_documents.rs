//! The documents of the tests of inactive conditional nodes and of the relations of one nested
//! composite (`resolve_inactive_edges`, `resolve_same_composite_relations`), and of the tests in
//! `src/resolve/cost_tests/` that count what the same documents cost at a hostile size: blocks,
//! ports and composites by short name under one root, what an import of them produced, and the
//! refusals they share. Disabled nodes are guarded by a parameter `have = false`.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::ModelGraph;
use serde_json::{Value, json};

pub(crate) const M: &str = "http://example.org#p";
pub(crate) const CONSTANT: &str =
    "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";
pub(crate) const GAIN: &str =
    "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter";
pub(crate) const SHARED_PORT: &str = "composite/shared-inactive-port: the side of an inactive \
                                      conditional port connected to this nested composite port \
                                      cannot be derived: more than one inactive node lists it \
                                      in hasInput or hasOutput";
pub(crate) const UNREADABLE: &str = "connection between an input and an output of one nested composite \
                          cannot be read: it is a pass-through inside the composite or feedback \
                          outside it, and the composite's other connections do not decide which";
pub(crate) const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";
pub(crate) const TOO_DEEP: &str = "composite/nesting-too-deep: the side of an inactive \
                                   conditional node connected to, or listing, this nested \
                                   composite port cannot be derived: its containsBlock \
                                   containment is a cycle or nests deeper than the supported \
                                   depth (64)";
pub(crate) const NESTED_INPUT_ONLY_DROPPED: &str =
    "nested composite input is driven only by inactive conditional nodes";
pub(crate) const NESTED_OUTPUT_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";

pub(crate) fn id(local: &str) -> String {
    format!("{M}.{local}")
}

pub(crate) fn reference(local: &str) -> Value {
    json!({ "@id": id(local) })
}

pub(crate) fn references(locals: &[&str]) -> Value {
    Value::Array(locals.iter().map(|local| reference(local)).collect())
}

pub(crate) fn guard(node: &mut Value) {
    node["S231:isConditionalComponent"] = json!(true);
    node["S231:conditionalExpression"] = json!("have");
}

/// A Real port node wired to `to`, guarded when `guarded`.
fn port(kind: &str, name: &str, to: &[&str], guarded: bool) -> Value {
    let mut node = json!({ "@id": id(name), "@type": kind,
        "S231:isOfDataType": { "@id": "S231:Real" } });
    if !to.is_empty() {
        node["S231:isConnectedTo"] = references(to);
    }
    if guarded {
        guard(&mut node);
    }
    node
}

pub(crate) fn real_in(name: &str, to: &[&str], guarded: bool) -> Value {
    port("S231:RealInput", name, to, guarded)
}

pub(crate) fn real_out(name: &str, to: &[&str], guarded: bool) -> Value {
    port("S231:RealOutput", name, to, guarded)
}

/// Keep the explicit Real datatype but leave direction to the conflicting
/// owners so these probes reach the wiring rule rather than a type refusal.
pub(crate) fn generic_port(graph: &mut [Value], name: &str) {
    let iri = id(name);
    let node = graph.iter_mut().find(|node| node["@id"] == iri).unwrap();
    assert_eq!(node["S231:isOfDataType"]["@id"], "S231:Real");
    node["@type"] = json!("S231:Connector");
}

/// A `Constant` block `name` whose output drives `to`, disabled when `guarded`.
pub(crate) fn constant(name: &str, to: &[&str], guarded: bool) -> Vec<Value> {
    let mut block = json!({ "@id": id(name), "@type": CONSTANT,
        "S231:hasParameter": reference(&format!("{name}.k")),
        "S231:hasOutput": reference(&format!("{name}.y")) });
    if guarded {
        guard(&mut block);
    }
    vec![
        block,
        json!({ "@id": id(&format!("{name}.k")), "@type": "S231:Parameter", "S231:value": 1 }),
        real_out(&format!("{name}.y"), to, false),
    ]
}

/// A `MultiplyByParameter` block `name` whose output drives `to`, disabled when `guarded`.
pub(crate) fn gain(name: &str, to: &[&str], guarded: bool) -> Vec<Value> {
    let mut block = json!({ "@id": id(name), "@type": GAIN,
        "S231:hasParameter": reference(&format!("{name}.k")),
        "S231:hasInput": reference(&format!("{name}.u")),
        "S231:hasOutput": reference(&format!("{name}.y")) });
    if guarded {
        guard(&mut block);
    }
    vec![
        block,
        json!({ "@id": id(&format!("{name}.k")), "@type": "S231:Parameter", "S231:value": 1 }),
        real_in(&format!("{name}.u"), &[], false),
        real_out(&format!("{name}.y"), to, false),
    ]
}

/// The guard parameter `have = false` declared under `owner`.
pub(crate) fn have(owner: &str) -> Value {
    json!({ "@id": format!("{owner}.have"), "@type": "S231:Parameter",
        "S231:isOfDataType": { "@id": "S231:Boolean" }, "S231:value": false })
}

/// The root composite with its children and declared boundary ports, and its guard parameter.
pub(crate) fn root(children: &[&str], inputs: &[&str], outputs: &[&str]) -> Vec<Value> {
    let mut node = json!({ "@id": M, "@type": "S231:Block",
        "S231:containsBlock": references(children),
        "S231:hasParameter": { "@id": format!("{M}.have") } });
    if !inputs.is_empty() {
        node["S231:hasInput"] = references(inputs);
    }
    if !outputs.is_empty() {
        node["S231:hasOutput"] = references(outputs);
    }
    vec![node, have(M)]
}

/// A composite `name` holding `children`, with its own guard parameter `have = false`.
pub(crate) fn composite(
    name: &str,
    children: &[&str],
    inputs: &[&str],
    outputs: &[&str],
) -> Vec<Value> {
    let mut node = json!({ "@id": id(name), "@type": "S231:Block",
        "S231:containsBlock": references(children),
        "S231:hasParameter": { "@id": format!("{}.have", id(name)) } });
    if !inputs.is_empty() {
        node["S231:hasInput"] = references(inputs);
    }
    if !outputs.is_empty() {
        node["S231:hasOutput"] = references(outputs);
    }
    vec![node, have(&id(name))]
}

pub(crate) fn document(graph: Vec<Value>) -> Value {
    json!({ "@context": { "S231": "http://data.ashrae.org/S231#" }, "@graph": graph })
}

/// What one import produced. A loaded model is rendered by authored IRI: each connection as
/// `(source, target)`, each external input as `(owning block, boundary input)`, each boundary
/// output as `(output, driving connector)`.
#[derive(Debug, PartialEq)]
pub(crate) enum Outcome {
    Loaded {
        connections: Vec<(String, String)>,
        external_inputs: Vec<(String, String)>,
        boundary_inputs: Vec<String>,
        boundary_outputs: Vec<(String, String)>,
        diagnostics: Vec<Diagnostic>,
    },
    Refused(Vec<Diagnostic>),
}

fn connector_iri(graph: &ModelGraph, id: oce_model::ConnectorId) -> String {
    graph.connectors[id.0 as usize]
        .iri
        .as_deref()
        .expect("connector IRI")
        .to_owned()
}

/// What an import of the document written in `bytes` produced.
pub(crate) fn import_bytes(bytes: &[u8]) -> Outcome {
    match import_cxf(bytes, &ResolveOptions::default()) {
        Ok((graph, report)) => Outcome::Loaded {
            connections: graph
                .connections
                .iter()
                .map(|edge| {
                    (
                        connector_iri(&graph, edge.from),
                        connector_iri(&graph, edge.to),
                    )
                })
                .collect(),
            external_inputs: graph
                .external_inputs
                .iter()
                .map(|input| {
                    let block = graph.connectors[input.0 as usize].block;
                    let owner = graph.blocks[block.0 as usize].instance_iri.as_deref();
                    (
                        owner.expect("instance IRI").to_owned(),
                        connector_iri(&graph, *input),
                    )
                })
                .collect(),
            boundary_inputs: graph
                .boundary_inputs
                .iter()
                .map(|input| input.iri.to_string())
                .collect(),
            boundary_outputs: graph
                .boundary_outputs
                .iter()
                .map(|output| (output.iri.to_string(), connector_iri(&graph, output.source)))
                .collect(),
            diagnostics: report.diagnostics,
        },
        Err(CxfError::Validation { diagnostics, .. }) => Outcome::Refused(diagnostics),
        Err(error) => panic!("unexpected import error: {error:?}"),
    }
}

pub(crate) fn error(code: DiagCode, message: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(code, message).with_subject(id(subject))
}

pub(crate) fn warning(code: DiagCode, message: &str, subject: &str) -> Diagnostic {
    Diagnostic::warning(code, message).with_subject(id(subject))
}

/// `depth` composites, each holding the next, the first (`top`) disabled by a guard; the last
/// holds `leaf`. Everything in the chain is pruned with the first.
pub(crate) fn pruned_chain(top: &str, depth: usize, leaf: &str) -> Vec<Value> {
    let mut graph = Vec::new();
    let mut name = top.to_owned();
    for level in 0..depth {
        let child = if level + 1 == depth {
            leaf.to_owned()
        } else {
            format!("{name}.d{}", level + 1)
        };
        let mut nodes = composite(&name, &[child.as_str()], &[], &[]);
        if level == 0 {
            guard(&mut nodes[0]);
        }
        graph.extend(nodes);
        name = child;
    }
    graph
}

/// `refusal` beside the undriven warning of the root output `y`.
pub(crate) fn refused_and_y_undriven(refusal: Diagnostic) -> Outcome {
    Outcome::Refused(vec![
        refusal,
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// `sub` holding the pruned chain `sub.d0` and passing nothing through: `sub.y → y`.
pub(crate) fn sub_over_pruned_chain(depth: usize, leaf: &str) -> Vec<Value> {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.d0"], &[], &["sub.y"]));
    graph.extend(pruned_chain("sub.d0", depth, leaf));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    graph
}

/// `sub`, holding `children`, with input `sub.u` passed to `sub.y → y` and the relation between
/// `sub.u` and `other` (an output of `sub`) authored on `other` or on `sub.u`.
pub(crate) fn sub_relating(
    children: &[&str],
    outputs: &[&str],
    other: &str,
    other_guarded: bool,
    authored_on_other: bool,
) -> Vec<Value> {
    let mut nodes = composite("sub", children, &["sub.u"], outputs);
    if authored_on_other {
        nodes.push(real_in("sub.u", &["sub.y"], false));
        nodes.push(real_out(other, &["sub.u"], other_guarded));
    } else {
        nodes.push(real_in("sub.u", &["sub.y", other], false));
        nodes.push(real_out(other, &[], other_guarded));
    }
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// The refusal of the relation at `sub.u`, beside the undriven warning of `y`.
pub(crate) fn refused_at_u_and_y_undriven() -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}
