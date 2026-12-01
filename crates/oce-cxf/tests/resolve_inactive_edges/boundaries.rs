//! Dropped connections at the root's declared ports and through nested composites.

use super::*;

const ONLY_DROPPED: &str = "declared boundary output is driven only by inactive conditional nodes";
const UNREAD: &str = "declared boundary input is read by no connection";

/// Probe c1: `u → sub.u → sub.gain.u` with `sub.u` disabled leaves the inner input undriven,
/// and `u`, read only through the dropped edge, warns.
#[test]
fn disabled_nested_input_leaves_the_inner_input_undriven_and_the_root_input_unread() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub(true, false, &["y"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.gain.u"),
            warning(DiagCode::UnusedBoundaryInput, UNREAD, "u"),
        ])
    );
}

/// Probe c2: `sub.gain.y → sub.y → y` with `sub.y` disabled leaves the root output with no
/// driver it had: refused with the output as subject, and no undriven warning beside it.
#[test]
fn disabled_nested_output_refuses_the_root_output_it_drove() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub(false, true, &["y"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y"
        )])
    );
}

/// Probe c3: the same disabled nested output feeding a block input leaves that input undriven.
#[test]
fn disabled_nested_output_leaves_the_block_input_it_drove_undriven() {
    let mut graph = root(&["sub", "g"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub(false, true, &["g.u"]));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "g.u")])
    );
}

/// Probe d1: a root output whose only driver is a disabled block is refused.
#[test]
fn root_output_driven_only_by_a_disabled_block_is_refused() {
    let mut graph = root(&["src"], &[], &["y"]);
    graph.extend(constant("src", &["y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y"
        )])
    );
}

/// The same edge authored on the output itself (`y isConnectedTo src.y`) is the same relation.
#[test]
fn root_output_authoring_its_disabled_driver_is_refused() {
    let mut graph = root(&["src"], &[], &["y"]);
    graph.extend(constant("src", &[], true));
    graph.push(real_out("y", &["src.y"], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y"
        )])
    );
}

/// Probe d1': of two root outputs, only the one whose every driver is disabled is refused.
#[test]
fn only_the_root_output_with_no_surviving_driver_is_refused() {
    let mut graph = root(&["src", "dis"], &[], &["y", "y2"]);
    graph.extend(constant("src", &["y"], false));
    graph.extend(constant("dis", &["y2"], true));
    graph.push(real_out("y", &[], false));
    graph.push(real_out("y2", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y2"
        )])
    );
}

/// Complementary guards on a root output (Title 24 `yCO2`'s shape): one surviving driver loads.
#[test]
fn root_output_with_an_active_and_a_disabled_driver_keeps_the_active_one() {
    let mut graph = root(&["src", "dis"], &[], &["y"]);
    graph.extend(constant("src", &["y"], false));
    graph.extend(constant("dis", &["y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), clean_load(Vec::new(), "src.y"));
}

/// A disabled root output is no declared output: the edge into it is dropped and nothing warns.
#[test]
fn edge_into_a_disabled_root_output_is_dropped_silently() {
    let mut graph = root(&["src"], &[], &["y"]);
    graph.extend(constant("src", &["y"], false));
    graph.push(real_out("y", &[], true));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: Vec::new(),
            diagnostics: Vec::new(),
        }
    );
}

/// A root input wired to a disabled block's output is driven from inside the model: refused,
/// and the input, which no surviving edge reads, also warns.
#[test]
fn root_input_wired_to_a_disabled_output_is_a_direction_mismatch() {
    let mut graph = root(&["src", "dis"], &["u"], &["y"]);
    graph.push(real_in("u", &["dis.y"], false));
    graph.extend(constant("src", &["y"], false));
    graph.extend(constant("dis", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::DirectionMismatch,
                "connection to an inactive conditional node is not output→input",
                "u",
            ),
            warning(DiagCode::UnusedBoundaryInput, UNREAD, "u"),
        ])
    );
}

/// Probe g2: a disabled block listing the root's output in its own `hasOutput` does not remove
/// it; the output keeps its active driver.
#[test]
fn disabled_block_cannot_remove_the_root_output_it_lists() {
    let mut graph = root(&["src", "dis"], &[], &["y"]);
    graph.extend(constant("src", &["y"], false));
    let mut disabled = constant("dis", &[], true);
    disabled[0]["S231:hasOutput"] = references(&["dis.y", "y"]);
    graph.extend(disabled);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), clean_load(Vec::new(), "src.y"));
}

/// Probe g3: nor does one listing the root's input remove it; the input keeps its reader.
#[test]
fn disabled_block_cannot_remove_the_root_input_it_lists() {
    let mut graph = root(&["dis", "g"], &["u"], &["y"]);
    graph.push(real_in("u", &["g.u"], false));
    let mut disabled = constant("dis", &[], true);
    disabled[0]["S231:hasInput"] = references(&["u"]);
    graph.extend(disabled);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: vec![(id("g"), id("u"))],
            boundary_inputs: vec![id("u")],
            boundary_outputs: vec![edge("y", "g.y")],
            diagnostics: Vec::new(),
        }
    );
}

/// Probe h: an output driving a nested composite's output from outside is contradictory, and
/// the only continuation of that output being a disabled block's input does not hide it.
#[test]
fn contradictory_route_ending_at_a_disabled_input_is_refused() {
    let mut graph = root(&["src", "sub", "dis"], &["u"], &[]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(constant("src", &["sub.y"], false));
    graph.extend(sub(false, false, &["dis.u"]));
    graph.extend(gain("dis", &[], true));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![Diagnostic::error(
            DiagCode::DirectionMismatch,
            "boundary connection has contradictory endpoint directions",
        )])
    );
}

/// Probe h2: the same route also reaching an active input refuses the contradiction and the
/// input's two drivers.
#[test]
fn contradictory_route_reaching_an_active_and_a_disabled_input_is_refused() {
    let mut graph = root(&["src", "sub", "dis", "g"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(constant("src", &["sub.y"], false));
    graph.extend(sub(false, false, &["dis.u", "g.u"]));
    graph.extend(gain("dis", &[], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::SingleAssignment,
                "input is multiply driven (in-degree 2)",
                "g.u",
            ),
            Diagnostic::error(
                DiagCode::DirectionMismatch,
                "boundary connection has contradictory endpoint directions",
            ),
        ])
    );
}

/// `sub` with a disabled block `sub.dis` inside it driving `sub.y`, and `sub.gain.y` wired to
/// nothing, so `sub.y`'s only driver is disabled.
fn sub_driven_by_a_disabled_inner_block() -> Vec<Value> {
    let mut nodes = sub(false, false, &["y"]);
    nodes[0]["S231:containsBlock"] = references(&["sub.gain", "sub.dis"]);
    let gain_output = nodes.len() - 1;
    nodes[gain_output]
        .as_object_mut()
        .expect("sub.gain.y")
        .remove("S231:isConnectedTo");
    let mut disabled = constant("sub.dis", &["sub.y"], false);
    // Guarded by `sub`'s own parameter, which is in scope where `sub` lists it.
    guard(&mut disabled[0]);
    nodes.extend(disabled);
    nodes
}

/// A disabled block OUTSIDE a nested composite driving that composite's output is output-to-output
/// from outside: lowering erases the relation, and refuses it itself, without a subject.
#[test]
fn disabled_output_driving_a_nested_output_from_outside_is_refused() {
    let mut graph = root(&["sub", "dis"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub(false, false, &["y"]));
    graph.extend(constant("dis", &["sub.y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![Diagnostic::error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input",
        )])
    );
}

/// A disabled Boolean output wired to a nested composite's Real input, which the root input also
/// drives: the dropped edge's erased end is held to the type its node declares.
#[test]
fn disabled_output_of_another_type_wired_to_a_nested_input_is_a_type_mismatch() {
    let mut graph = root(&["sub", "dis"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub(false, false, &["y"]));
    let mut disabled = constant("dis", &["sub.u"], true);
    disabled[2]["@type"] = json!("S231:BooleanOutput");
    disabled[2]["S231:isOfDataType"] = json!({ "@id": "S231:Boolean" });
    graph.extend(disabled);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::TypeMismatch,
            "connected types differ: Boolean → Real",
            "sub.u",
        )])
    );
}

/// The same block INSIDE the composite is its output's interior driver: the relation is well
/// formed and dropped. The root output it reached through `sub.y` is then undriven, and warns as
/// an output no connection drives: Step 9 sees `sub.y` only as an erased end, so the dropped
/// driver is not traced through the nested boundary to `y`. Current behaviour, pinned on purpose:
/// the owner ruled on 2026-12-01 to refuse it, and issue #849 (item 1) makes this pin change.
#[test]
fn disabled_interior_driver_of_a_nested_output_leaves_the_root_output_undriven() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub_driven_by_a_disabled_inner_block());
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: vec![(id("sub.gain"), id("u"))],
            boundary_inputs: vec![id("u")],
            boundary_outputs: Vec::new(),
            diagnostics: vec![warning(
                DiagCode::UndrivenBoundaryOutput,
                "declared boundary output has no internal driver",
                "y",
            )],
        }
    );
}

/// A composite `name` holding `children`, with its own guard parameter `have = false`.
fn composite(name: &str, children: &[&str], inputs: &[&str], outputs: &[&str]) -> Vec<Value> {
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

/// Current behaviour, wrong and pinned on purpose (issue #849, item 2): `sub.y`, live through
/// `sub.src.y`, also lists its own disabled interior driver `sub.dis.y`. The dropped relation is
/// legal, but it is oriented from `sub.y` toward `sub.dis.y` and checked expanded onto
/// `sub.src.y`, so two outputs appear joined. The fix of #849 makes this load, with `y` driven
/// by `sub.src.y`; this test is then the pin that changes.
#[test]
fn nested_output_listing_its_disabled_interior_driver_is_refused_until_issue_849() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(constant("sub.dis", &[], true));
    graph.push(real_out("sub.y", &["sub.dis.y", "y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input",
            "sub.src.y",
        )])
    );
}

/// Current behaviour, wrong and pinned on purpose (issue #849, item 2): `sub.u`, fed by `u`, also
/// lists `dis.y`, the output of a disabled block outside `sub`. The dropped relation is legal
/// (`dis.y` would be a second driver of `sub.u`), but it is checked expanded onto `u`, so a root
/// input appears to drive an output. The fix of #849 makes this load; this test is then the pin
/// that changes.
#[test]
fn nested_input_listing_a_disabled_outside_output_is_refused_until_issue_849() {
    let mut graph = root(&["sub", "dis"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(composite("sub", &["sub.g"], &["sub.u"], &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.g.u", "dis.y"], false));
    graph.extend(gain("sub.g", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.extend(constant("dis", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            "connection to an inactive conditional node is not output→input",
            "u",
        )])
    );
}

/// A disabled source with a one-mebibyte `@id`, authored to 65,535 copies of one missing
/// target: dropped edge by edge in time linear in the document, the target reported once.
#[test]
fn long_disabled_source_fanned_out_to_a_missing_target_reports_it_once() {
    let long = format!("dis{}", "x".repeat(1024 * 1024));
    let mut graph = root(&["src", long.as_str(), "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    let mut disabled = constant(&long, &[], true);
    disabled[2]["S231:isConnectedTo"] =
        Value::Array(vec![reference("typo.u"); usize::from(u16::MAX)]);
    graph.extend(disabled);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    let started = std::time::Instant::now();
    let outcome = import(&document(graph));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(
        outcome,
        Outcome::Refused(vec![error(
            DiagCode::UnresolvedReference,
            "connection target not found",
            "typo.u",
        )])
    );
}
