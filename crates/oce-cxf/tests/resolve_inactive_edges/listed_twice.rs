//! A disabled node that more than one composite lists in `containsBlock`, at a nested boundary
//! (owner ruling of 2026-12-01, issue #855; the deep review of GitHub #860, probes Q18 to Q18g).
//!
//! The containment walk does not enter pruned nodes, so such a listing is refused by nothing
//! else, and the side of a nested composite the node sits on cannot be derived: it is neither a
//! driver to count nor an end whose direction can be checked. Where it is connected to an active
//! nested port, or lists one as its own output, the port is refused as `malformed-document`, the
//! port as subject, whatever else drives it. Where it meets no nested port it is dropped with
//! its edges as before (GitHub #194).

use super::*;

const LISTED_TWICE: &str = "the side of an inactive conditional node connected to this nested \
                            composite port cannot be derived: more than one composite lists it, \
                            or a disabled composite it sits in, in containsBlock";
const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";
const ONLY_DROPPED: &str = "declared boundary output is driven only by inactive conditional nodes";

/// `sub` passing its input straight through, `sub.u → sub.y → y`, `sub.u` also wired as `u_to`
/// says; an unwired constant inside makes `sub` a composite.
fn sub_passing_through(u_to: &[&str]) -> Vec<Value> {
    let mut nodes = composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]);
    nodes.extend(constant("sub.src", &[], false));
    nodes.push(real_in("sub.u", u_to, false));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// `sub2`, an active composite that also lists the disabled `dis`.
fn second_parent_of_dis() -> Vec<Value> {
    let mut nodes = composite("sub2", &["dis", "sub2.src"], &[], &[]);
    nodes.extend(constant("sub2.src", &[], false));
    nodes
}

/// The refusal of the nested port `port`, beside the undriven warning of the root output `y`.
fn port_refused_and_y_undriven(port: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, LISTED_TWICE, port),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe Q18: `dis`, listed by the root and by `sub2`, drives `sub.u`, which passes to `y`.
/// Before the ruling it loaded with only `y` warned. Refused from either end.
#[test]
fn disabled_driver_listed_by_two_composites_refuses_the_nested_input() {
    for authored_on_disabled in [false, true] {
        let (u_to, dis_to): (&[&str], &[&str]) = if authored_on_disabled {
            (&["sub.y"], &["sub.u"])
        } else {
            (&["sub.y", "dis.y"], &[])
        };
        let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
        graph.extend(sub_passing_through(u_to));
        graph.extend(second_parent_of_dis());
        graph.extend(constant("dis", dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            port_refused_and_y_undriven("sub.u"),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// Probe Q18b: `dis`, listed by the root and by `sub`, drives `sub.y`.
#[test]
fn disabled_driver_listed_by_two_composites_refuses_the_nested_output() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(constant("dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        port_refused_and_y_undriven("sub.y")
    );
}

/// Probe Q18g: the disabled composite `pc` is listed by the root and by `sub`, and its child
/// drives `sub.y`: the child's side is as unknown as `pc`'s.
#[test]
fn child_of_a_disabled_composite_listed_by_two_composites_refuses_the_nested_output() {
    let mut graph = root(&["sub", "pc"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "pc"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    let mut disabled = composite("pc", &["pc.dis"], &[], &[]);
    guard(&mut disabled[0]);
    graph.extend(disabled);
    graph.extend(constant("pc.dis", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        port_refused_and_y_undriven("sub.y")
    );
}

/// The lister variant: a disabled node listed by the root and by `sub` lists `sub.y` as its own
/// output, with no connection at all.
#[test]
fn disabled_node_listed_by_two_composites_listing_a_nested_output_refuses_it() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    let mut lister = constant("dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.y"]);
    graph.extend(lister);
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        port_refused_and_y_undriven("sub.y")
    );
}

/// Probe Q18f: the same as Q18 with a live root driver of `sub.u` beside it. As past the walk's
/// bound, the port is refused whatever else drives it: the relation's direction cannot be
/// checked. Before the ruling it loaded.
#[test]
fn disabled_driver_listed_by_two_composites_is_refused_beside_a_live_driver() {
    let mut graph = root(&["sub", "sub2", "dis"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(sub_passing_through(&["sub.y"]));
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["sub.u"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::MalformedDocument,
            LISTED_TWICE,
            "sub.u"
        )])
    );
}

/// Probe Q18d, a control: listed twice but wired to a block input, no nested port. The edge is
/// dropped as before, and the input it left undriven is refused by single assignment alone.
#[test]
fn disabled_driver_listed_by_two_composites_of_a_block_input_is_left_to_single_assignment() {
    let mut graph = root(&["sub2", "dis", "g"], &[], &["y"]);
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["g.u"], true));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "g.u")])
    );
}

/// Probe Q18e, a control: listed twice and wired to a root output, which is refused as an output
/// driven only by inactive conditional nodes, as before.
#[test]
fn disabled_driver_listed_by_two_composites_of_a_root_output_keeps_the_root_rule() {
    let mut graph = root(&["sub2", "dis"], &[], &["y"]);
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["y"], true));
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

/// Probe Q18c, a control: the same node ACTIVE is refused where the containment walk reaches it a
/// second time, and the relation lowering cannot orient beside it, as before; nothing is added.
#[test]
fn active_driver_listed_by_two_composites_keeps_the_shared_instance_refusal() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(constant("dis", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            Diagnostic::error(
                DiagCode::DirectionMismatch,
                "boundary connection direction cannot be derived",
            ),
            error(
                DiagCode::SharedInstance,
                &format!(
                    "containsBlock child {} is reached a second time (listed again by {M}); a \
                     CDL component instance has exactly one parent, so the second reach is \
                     refused rather than expanded again",
                    id("dis")
                ),
                "dis",
            ),
        ])
    );
}

/// A control: an ACTIVE node listed twice makes the containment no tree, which the containment
/// walk refuses as `shared-instance`, and lowering then cannot orient `sub.y → y` either, as
/// before. A disabled driver of `sub.y` in the same document has no side to tell, and this rule
/// adds nothing beside those refusals: `y` warns as undriven.
#[test]
fn active_node_listed_twice_beside_a_disabled_driver_adds_no_refusal_of_its_own() {
    let mut graph = root(&["sub", "dup"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.src", "dup", "sub.dis"],
        &[],
        &["sub.y"],
    ));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(constant("dup", &[], false));
    graph.extend(constant("sub.dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            Diagnostic::error(
                DiagCode::DirectionMismatch,
                "boundary connection direction cannot be derived",
            ),
            error(
                DiagCode::SharedInstance,
                &format!(
                    "containsBlock child {} is reached a second time (listed again by {M}); a \
                     CDL component instance has exactly one parent, so the second reach is \
                     refused rather than expanded again",
                    id("dup")
                ),
                "dup",
            ),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}
