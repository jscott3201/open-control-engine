//! A disabled node that more than one composite lists in `containsBlock`, at a nested boundary
//! (owner ruling of 2026-12-01, issue #855; the deep and delta reviews of GitHub #860), and the
//! walk's bound met through a cycle among disabled composites.
//!
//! The containment walk does not enter pruned nodes, so such a listing is refused by nothing
//! else, and the side of a nested composite the node sits on cannot be derived: it is neither a
//! driver to count nor an end whose direction can be checked. Where it is connected to an active
//! nested port, or lists one as its own output, the port is refused as `malformed-document`, the
//! port as subject, whatever else drives it. Where it meets no nested port it is dropped with
//! its edges as before (GitHub #194).

use super::nested_bounds::TOO_DEEP;
use super::*;

const NESTED_INPUT_ONLY_DROPPED: &str =
    "nested composite input is driven only by inactive conditional nodes";
const NESTED_OUTPUT_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";
pub(crate) const LISTED_TWICE: &str = "composite/shared-inactive-instance: the side of an inactive \
                            conditional node connected to, or listing, this nested composite \
                            port cannot be derived: more than one composite lists it, or a \
                            disabled composite it sits in, in containsBlock";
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

/// A guarded composite `name` holding `children`: pruned, with everything it holds.
fn disabled_composite(name: &str, children: &[&str]) -> Vec<Value> {
    let mut nodes = composite(name, children, &[], &[]);
    guard(&mut nodes[0]);
    nodes
}

/// `refusal` at `sub.y`, beside the undriven warning of `y`.
fn sub_y_refused(message: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, message, "sub.y"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe P4 (delta review of GitHub #860): `dis` is listed by the active `sub` and by the
/// disabled composite `pc`. A pruned composite's listing counts toward "more than one composite"
/// as an active one's does.
#[test]
fn disabled_driver_listed_by_an_active_and_a_disabled_composite_is_refused() {
    let mut graph = root(&["sub", "pc"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(disabled_composite("pc", &["dis"]));
    graph.extend(constant("dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), sub_y_refused(LISTED_TWICE));
}

/// Probe P5: `dis` is listed by two disabled composites and by no active one.
#[test]
fn disabled_driver_listed_by_two_disabled_composites_is_refused() {
    let mut graph = root(&["sub", "pa", "pb"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(disabled_composite("pa", &["dis"]));
    graph.extend(disabled_composite("pb", &["dis"]));
    graph.extend(constant("dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), sub_y_refused(LISTED_TWICE));
}

/// Probe LVin: a disabled node listed by the root and by `sub2` lists the nested INPUT `sub.u`
/// as its own output, with no connection at all.
#[test]
fn disabled_node_listed_by_two_composites_listing_a_nested_input_refuses_it() {
    let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
    graph.extend(sub_passing_through(&["sub.y"]));
    graph.extend(second_parent_of_dis());
    let mut lister = constant("dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.u"]);
    generic_port(&mut graph, "sub.u");
    graph.extend(lister);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        port_refused_and_y_undriven("sub.u")
    );
}

/// Probe P6, the reader shape: `sub.y`, driven from inside, also feeds `dis.u`, an input of a
/// disabled node listed by the root and by `sub2`. Whether `dis.u` faces `sub.y`'s driven side
/// cannot be told, so neither can whether the relation joins two inputs.
#[test]
fn nested_output_feeding_a_disabled_reader_listed_by_two_composites_is_refused() {
    let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(second_parent_of_dis());
    graph.extend(gain("dis", &[], true));
    graph.push(real_out("sub.y", &["y", "dis.u"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::MalformedDocument,
            LISTED_TWICE,
            "sub.y"
        )])
    );
}

/// Probe P8: `sub.u` is driven by `dis1`, listed once, and by `dis2`, listed by the root and by
/// `sub2`. Both findings are true of the one port and both are reported: every driver it had
/// was dropped, and one of them has no side to tell.
#[test]
fn nested_input_with_a_dropped_driver_and_one_listed_twice_gets_both_refusals() {
    let mut graph = root(&["sub", "sub2", "dis1", "dis2"], &[], &["y"]);
    graph.extend(sub_passing_through(&["sub.y"]));
    graph.extend(composite("sub2", &["dis2", "sub2.src"], &[], &[]));
    graph.extend(constant("sub2.src", &[], false));
    graph.extend(constant("dis1", &["sub.u"], true));
    graph.extend(constant("dis2", &["sub.u"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.u"
            ),
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.u"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// The lister form of P8: `sub.y` is listed as an output by `sub.d1`, a disabled child listed
/// once (first in `@graph`), and by `dis`, a disabled node listed by the root and by `sub`.
/// Every lister is read past the first finding: both refusals are reported.
#[test]
fn nested_output_listed_by_a_once_and_a_twice_listed_disabled_node_gets_both_refusals() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.d1", "dis"], &[], &["sub.y"]));
    for name in ["sub.d1", "dis"] {
        let mut lister = constant(name, &[], true);
        lister[0]["S231:hasOutput"] = references(&[&format!("{name}.y"), "sub.y"]);
        graph.extend(lister);
    }
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sub.y"
            ),
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.y"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// Probe P2: the disabled composite `pc` lists itself, and no other composite lists it; its
/// child drives `sub.y`. The walk goes round `pc` until its bound, and the refusal's text names
/// a containment cycle as well as depth.
#[test]
fn child_of_a_disabled_composite_that_lists_itself_is_refused_at_the_walks_bound() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(disabled_composite("pc", &["pc", "pc.dis"]));
    graph.extend(constant("pc.dis", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), sub_y_refused(TOO_DEEP));
}

/// Probe P3: the disabled composites `pa` and `pb` list each other, and `pa`'s child drives
/// `sub.y`: the same cycle, two composites long.
#[test]
fn child_of_a_cycle_of_disabled_composites_is_refused_at_the_walks_bound() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(disabled_composite("pa", &["pb", "pa.dis"]));
    graph.extend(disabled_composite("pb", &["pa"]));
    graph.extend(constant("pa.dis", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), sub_y_refused(TOO_DEEP));
}
