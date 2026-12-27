//! Connections with an inactive conditional end (CDL §7.7.4; owner ruling of 2026-12-01, issue
//! #837): the edge is dropped, and the checks Modelica still applies stay.
//!
//! One test per shape of the probe table the review of GitHub #833 ran against that head and its
//! base, each asserting every diagnostic (severity, code, message, subject) and, for a document
//! that loads, the surviving edges and boundary IO. Disabled blocks are guarded by a root
//! parameter `have = false`; a nested composite `sub` carries its own.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::ModelGraph;
use serde_json::{Value, json};

#[path = "resolve_inactive_edges/boundaries.rs"]
mod boundaries;
#[path = "resolve_inactive_edges/listed_twice.rs"]
pub(crate) mod listed_twice;
#[path = "resolve_inactive_edges/nested_bounds.rs"]
pub(crate) mod nested_bounds;
#[path = "resolve_inactive_edges/nested_drivers.rs"]
mod nested_drivers;
#[path = "resolve_inactive_edges/nested_inputs.rs"]
mod nested_inputs;

const M: &str = "http://example.org#p";
const CONSTANT: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";
const GAIN: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter";
pub(crate) const UNDRIVEN: &str = "input is undriven (in-degree 0)";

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
fn have(owner: &str) -> Value {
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

/// The nested composite `sub`: `sub.u → sub.gain.u` and `sub.gain.y → sub.y`, its boundary
/// ports guarded by its own `have` when asked, `sub.y` driving `y_to`.
fn sub(u_guarded: bool, y_guarded: bool, y_to: &[&str]) -> Vec<Value> {
    let mut nodes = vec![
        json!({ "@id": id("sub"), "@type": "S231:Block",
            "S231:containsBlock": reference("sub.gain"), "S231:hasInput": reference("sub.u"),
            "S231:hasOutput": reference("sub.y"),
            "S231:hasParameter": { "@id": format!("{}.have", id("sub")) } }),
        have(&id("sub")),
        real_in("sub.u", &["sub.gain.u"], u_guarded),
        real_out("sub.y", y_to, y_guarded),
    ];
    nodes.extend(gain("sub.gain", &["sub.y"], false));
    nodes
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

/// `node` with `S231:isConnectedTo` set to `to`.
pub(crate) fn wired(mut node: Value, to: &[&str]) -> Value {
    node["S231:isConnectedTo"] = references(to);
    node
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

pub(crate) fn import(document: &Value) -> Outcome {
    let bytes = serde_json::to_vec(document).expect("serialize");
    match import_cxf(&bytes, &ResolveOptions::default()) {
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
        Err(CxfError::Validation { 0: diagnostics, .. }) => Outcome::Refused(diagnostics),
        Err(error) => panic!("unexpected import error: {error:?}"),
    }
}

pub(crate) fn error(code: DiagCode, message: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(code, message).with_subject(id(subject))
}

pub(crate) fn warning(code: DiagCode, message: &str, subject: &str) -> Diagnostic {
    Diagnostic::warning(code, message).with_subject(id(subject))
}

pub(crate) fn edge(source: &str, target: &str) -> (String, String) {
    (id(source), id(target))
}

/// A model that loads with no diagnostic, these connections and `y` driven by `y_source`.
pub(crate) fn clean_load(connections: Vec<(String, String)>, y_source: &str) -> Outcome {
    Outcome::Loaded {
        connections,
        external_inputs: Vec::new(),
        boundary_inputs: Vec::new(),
        boundary_outputs: vec![edge("y", y_source)],
        diagnostics: Vec::new(),
    }
}

/// The control: every block active, `src.y → g.u → g.y → y`.
#[test]
fn all_active_control_loads_its_one_connection() {
    let mut graph = root(&["src", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// Probe a: a disabled source feeding an active input leaves exactly that input undriven.
#[test]
fn disabled_source_leaves_its_active_target_undriven() {
    let mut graph = root(&["src", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "g.u")])
    );
}

/// Probe b: a disabled root input feeding an active input; the disabled input is no declared
/// input, so it does not warn as unread.
#[test]
fn disabled_root_input_leaves_its_active_target_undriven() {
    let mut graph = root(&["g"], &["u"], &["y"]);
    graph.push(real_in("u", &["g.u"], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "g.u")])
    );
}

/// Probe d2-control: a declared root input nothing reads warns.
#[test]
fn root_input_read_by_nothing_warns() {
    let mut graph = root(&["src"], &["u"], &["y"]);
    graph.push(real_in("u", &[], false));
    graph.extend(constant("src", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: vec![edge("y", "src.y")],
            diagnostics: vec![warning(
                DiagCode::UnusedBoundaryInput,
                "declared boundary input is read by no connection",
                "u",
            )],
        }
    );
}

/// Probe d2: a root input read only by a disabled block warns exactly as one read by nothing.
#[test]
fn root_input_read_only_by_a_disabled_block_warns_unread() {
    let mut graph = root(&["src", "g"], &["u"], &["y"]);
    graph.push(real_in("u", &["g.u"], false));
    graph.extend(constant("src", &["y"], false));
    graph.extend(gain("g", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: vec![edge("y", "src.y")],
            diagnostics: vec![warning(
                DiagCode::UnusedBoundaryInput,
                "declared boundary input is read by no connection",
                "u",
            )],
        }
    );
}

/// Probe d3/e1: a fan-out keeps its active branch and drops the one into a disabled block.
#[test]
fn fan_out_keeps_the_active_branch_and_drops_the_disabled_one() {
    let mut graph = root(&["src", "g", "dis"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "dis.u"], false));
    graph.extend(gain("g", &["y"], false));
    graph.extend(gain("dis", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// Probe e2: a disabled source fanned out to two active inputs leaves both undriven.
#[test]
fn disabled_source_fanned_out_leaves_every_target_undriven() {
    let mut graph = root(&["src", "g1", "g2"], &[], &["y"]);
    graph.extend(constant("src", &["g1.u", "g2.u"], true));
    graph.extend(gain("g1", &["y"], false));
    graph.extend(gain("g2", &[], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "g1.u"),
            error(DiagCode::SingleAssignment, UNDRIVEN, "g2.u"),
        ])
    );
}

/// Probe e3: complementary guards — an input driven by an active and a disabled source loads
/// with the active one.
#[test]
fn input_driven_by_an_active_and_a_disabled_source_keeps_the_active_one() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    graph.extend(constant("dis", &["g.u"], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// Probe f1: a disabled source wired to a node that does not exist is the ordinary dangling
/// reference.
#[test]
fn dangling_active_end_of_a_dropped_edge_is_unresolved() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    graph.extend(constant("dis", &["typo.u"], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::UnresolvedReference,
            "connection target not found",
            "typo.u",
        )])
    );
}

/// Probe f1-control: the same dangling target from an active source.
#[test]
fn dangling_target_of_an_active_source_is_unresolved() {
    let mut graph = root(&["src", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "typo.u"], false));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::UnresolvedReference,
            "connection target not found",
            "typo.u",
        )])
    );
}

/// Probe f2: a disabled block lists an output that has no node, and an active input authors the
/// edge to it; the active input resolves and keeps its active driver, the edge is dropped.
#[test]
fn edge_to_a_node_less_port_of_a_disabled_block_is_dropped() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    let mut disabled = constant("dis", &[], true);
    disabled[0]["S231:hasOutput"] = references(&["dis.y", "dis.ghost"]);
    graph.extend(disabled);
    let mut active = gain("g", &["y"], false);
    active[2]["S231:isConnectedTo"] = references(&["dis.ghost"]);
    graph.extend(active);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// Probe g1: a disabled block listing an active block's input removes it from that block, whose
/// interface is then one input short: the refusal is the arity check's, and no other.
#[test]
fn disabled_block_listing_an_active_blocks_input_leaves_it_short() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    let mut disabled = constant("dis", &[], true);
    disabled[0]["S231:hasInput"] = references(&["g.u"]);
    graph.extend(disabled);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::MalformedDocument,
            "block interface mismatch for `CDL.Reals.MultiplyByParameter`: declared 0 input(s)/1 \
             output(s), class requires 1/1",
            "g",
        )])
    );
}

/// Probe i: an active output wired to a disabled block's output is output-to-output.
#[test]
fn output_wired_to_a_disabled_output_is_a_direction_mismatch() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "dis.y"], false));
    graph.extend(gain("dis", &[], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input",
            "src.y",
        )])
    );
}

/// A disabled derivation-shaped instance `name` (`hasInstance`, no port lists): its members
/// `u` and `y` are ports only by its class's port names, `k` a parameter.
fn pruned_instance(name: &str) -> Vec<Value> {
    let [u, y, k] = ["u", "y", "k"].map(|member| format!("{name}.{member}"));
    let mut instance = json!({ "@id": id(name), "@type": GAIN,
        "S231:hasInstance": references(&[u.as_str(), y.as_str(), k.as_str()]) });
    guard(&mut instance);
    vec![
        instance,
        json!({ "@id": id(&k), "@type": "S231:Parameter", "S231:value": 1 }),
        real_in(&u, &[], false),
        real_out(&y, &[], false),
    ]
}

/// Probe N9b (second review): an active output wired to a pruned `hasInstance` member that its
/// class names an output is output-to-output.
#[test]
fn output_wired_to_a_pruned_instance_members_output_is_a_direction_mismatch() {
    let mut graph = root(&["src", "inst", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "inst.y"], false));
    graph.extend(pruned_instance("inst"));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input",
            "src.y",
        )])
    );
}

/// The same output wired to the pruned instance's member input is well formed and dropped.
#[test]
fn output_wired_to_a_pruned_instance_members_input_is_dropped() {
    let mut graph = root(&["src", "inst", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "inst.u"], false));
    graph.extend(pruned_instance("inst"));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// An input wired to a disabled block's input is input-to-input, from either authored end.
#[test]
fn input_wired_to_a_disabled_input_is_a_direction_mismatch_from_either_end() {
    for authored_on_disabled in [false, true] {
        let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
        graph.extend(constant("src", &["g.u"], false));
        let mut disabled = gain("dis", &[], true);
        let mut active = gain("g", &["y"], false);
        if authored_on_disabled {
            disabled[2]["S231:isConnectedTo"] = references(&["g.u"]);
        } else {
            active[2]["S231:isConnectedTo"] = references(&["dis.u"]);
        }
        graph.extend(disabled);
        graph.extend(active);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![error(
                DiagCode::DirectionMismatch,
                "connection to an inactive conditional node is not output→input",
                "g.u",
            )]),
            "authored on the disabled input: {authored_on_disabled}"
        );
    }
}

/// An edge into a disabled block whose port declares another type is a type mismatch, reported
/// once however many times the edge is authored.
#[test]
fn type_mismatch_with_a_disabled_end_is_reported_once() {
    let mut graph = root(&["src", "dis", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "dis.u", "dis.u"], false));
    let mut disabled = gain("dis", &[], true);
    disabled[2]["S231:isOfDataType"] = json!({ "@id": "S231:Boolean" });
    graph.extend(disabled);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::TypeMismatch,
            "connected types differ: Real → Boolean",
            "src.y",
        )])
    );
}
