//! A relation with a disabled output of the same nested composite whose inside driver or lister
//! sits where the walk through pruned containers cannot tell its side (issue #866; owner ruling
//! of 2026-12-03, refuse as the active case is refused under the ruling on issue #855).
//!
//! Whether a disabled output had a driver inside its composite decides whether its relation with
//! the composite's input is read; a disabled node listed by two composites, or one past the
//! walk's bound of 65 hops, has no side to tell. Before, such a driver or lister was skipped, and
//! the document loaded with only the warning its missing wiring left. It is refused now as
//! `malformed-document`, the disabled output as subject, with the active case's words, whatever
//! else drives either port. Each test asserts every diagnostic and, for a document that loads,
//! the surviving edges and boundary IO.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::*;

/// `sub`, holding `children`, with `sub.u → sub.y → y` and the relation between `sub.u` and its
/// output `sub.yd` authored on `sub.yd` or on `sub.u`; `sub.yd`, disabled when `yd_guarded`, also
/// wired to `yd_to`.
fn sub_with_output_yd(
    children: &[&str],
    relation_on_output: bool,
    yd_guarded: bool,
    yd_to: &[&str],
) -> Vec<Value> {
    let mut nodes = composite("sub", children, &["sub.u"], &["sub.y", "sub.yd"]);
    let mut yd_targets = yd_to.to_vec();
    let u_to: &[&str] = if relation_on_output {
        yd_targets.insert(0, "sub.u");
        &["sub.y"]
    } else {
        &["sub.y", "sub.yd"]
    };
    nodes.push(real_in("sub.u", u_to, false));
    nodes.push(real_out("sub.yd", &yd_targets, yd_guarded));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// `refusal` of `sub.yd`, beside the undriven warning of `y`.
fn yd_refused_and_y_undriven(message: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, message, "sub.yd"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe n06 (delta review of GitHub #865): the disabled `dis`, listed by the root and by `sub`,
/// drives the disabled `sub.yd`. Whether it drove `sub.yd` from inside cannot be told. Before, it
/// loaded with `y` warned. Refused, whichever end authors either relation.
#[test]
fn disabled_output_whose_driver_two_composites_list_is_refused() {
    for (relation_on_output, driver_on_output) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let (yd_to, dis_to): (&[&str], &[&str]) = if driver_on_output {
            (&["dis.y"], &[])
        } else {
            (&[], &["sub.yd"])
        };
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_output_yd(
            &["sub.idle", "dis"],
            relation_on_output,
            true,
            yd_to,
        ));
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(constant("dis", dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "relation on the output: {relation_on_output}, driver on the output: \
             {driver_on_output}"
        );
    }
}

/// Probe n06b: the disabled `dis`, listed by the root and by `sub`, lists `sub.yd` as its own
/// output, with no connection to it.
#[test]
fn disabled_output_listed_by_a_node_two_composites_list_is_refused() {
    for relation_on_output in [false, true] {
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_output_yd(
            &["sub.idle", "dis"],
            relation_on_output,
            true,
            &[],
        ));
        graph.extend(constant("sub.idle", &[], false));
        let mut lister = constant("dis", &[], true);
        lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.yd"]);
        graph.extend(lister);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "relation on the output: {relation_on_output}"
        );
    }
}

/// `sub` over a pruned chain `depth` composites deep whose bottom, `deep`, is wired to `sub.yd`
/// or lists it as its own output; `src.y → sub.u` from outside when `outside_driver`.
fn disabled_output_over_pruned_chain(depth: usize, lister: bool, outside_driver: bool) -> Value {
    let mut graph = if outside_driver {
        let mut graph = root(&["src", "sub"], &[], &["y"]);
        graph.extend(constant("src", &["sub.u"], false));
        graph
    } else {
        root(&["sub"], &[], &["y"])
    };
    graph.extend(sub_with_output_yd(&["sub.d0"], true, true, &[]));
    graph.extend(pruned_chain("sub.d0", depth, "deep"));
    if lister {
        let mut deep = constant("deep", &[], false);
        deep[0]["S231:hasOutput"] = references(&["deep.y", "sub.yd"]);
        graph.extend(deep);
    } else {
        graph.extend(constant("deep", &["sub.yd"], false));
    }
    graph.push(real_out("y", &[], false));
    document(graph)
}

/// Probe n14: a disabled driver of the disabled `sub.yd` at the bottom of `depth` pruned
/// composites inside `sub`. Up to the walk's bound it is a dropped inside driver, and the
/// relation is refused at `sub.u` as before; one hop past it, its side cannot be told, and
/// `sub.yd` is refused for that.
#[test]
fn disabled_output_with_a_deep_driver_is_refused_one_hop_past_the_walks_bound() {
    for depth in [3, 64, 65, 200] {
        let expected = if depth <= 64 {
            refused_at_u_and_y_undriven()
        } else {
            yd_refused_and_y_undriven(TOO_DEEP)
        };
        assert_eq!(
            import(&disabled_output_over_pruned_chain(depth, false, false)),
            expected,
            "depth {depth}"
        );
    }
}

/// The same with a live driver of `sub.u` outside `sub`: up to the walk's bound the relation is
/// read, as before, and the document loads with `y` driven by `src.y`; one hop past it `sub.yd`
/// is refused, whatever else drives `sub.u`.
#[test]
fn disabled_output_with_a_deep_driver_loads_up_to_the_walks_bound_beside_an_outside_driver() {
    for depth in [3, 64, 65, 200] {
        let expected = if depth <= 64 {
            clean_load(Vec::new(), "src.y")
        } else {
            Outcome::Refused(vec![error(DiagCode::MalformedDocument, TOO_DEEP, "sub.yd")])
        };
        assert_eq!(
            import(&disabled_output_over_pruned_chain(depth, false, true)),
            expected,
            "depth {depth}"
        );
    }
}

/// A pruned node at the bottom of `depth` pruned composites inside `sub` lists the disabled
/// `sub.yd` as its own output: up to the walk's bound it drove `sub.yd` and the relation is
/// refused at `sub.u`, as before; one hop past it `sub.yd` is refused for its side.
#[test]
fn disabled_output_listed_by_a_deep_pruned_node_is_refused_one_hop_past_the_walks_bound() {
    for depth in [64, 65] {
        let expected = if depth <= 64 {
            refused_at_u_and_y_undriven()
        } else {
            yd_refused_and_y_undriven(TOO_DEEP)
        };
        assert_eq!(
            import(&disabled_output_over_pruned_chain(depth, true, false)),
            expected,
            "depth {depth}"
        );
    }
}

/// Probe n06 with a live driver of `sub.u` outside `sub`: the relation would be read whatever
/// drove `sub.yd`, but as for an active port, a driver whose side cannot be told refuses the
/// output whatever else drives either port.
#[test]
fn disabled_output_whose_driver_two_composites_list_is_refused_beside_an_outside_driver() {
    let mut graph = root(&["src", "sub", "dis"], &[], &["y"]);
    graph.extend(constant("src", &["sub.u"], false));
    graph.extend(sub_with_output_yd(&["sub.idle", "dis"], true, true, &[]));
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(constant("dis", &["sub.yd"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::MalformedDocument,
            LISTED_TWICE,
            "sub.yd"
        )])
    );
}

/// `sub.yd` is driven by `sub.src`, disabled inside `sub` and listed once, and by `dis`, listed
/// by the root and by `sub`. Both findings are true and both are reported, in `@graph` order: the
/// relation is refused at `sub.u` for the counted driver, and `sub.yd` for the other's side.
#[test]
fn disabled_output_with_a_counted_and_an_underivable_driver_gets_both_refusals() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(sub_with_output_yd(&["sub.src", "dis"], true, true, &[]));
    graph.extend(constant("sub.src", &["sub.yd"], true));
    graph.extend(constant("dis", &["sub.yd"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.yd"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// Probe n14b, the control: the same shapes with `sub.yd` ACTIVE were refused before this
/// change, by the dropped-driver pass of issue #855, with the same words; nothing is added.
#[test]
fn active_output_with_an_underivable_driver_keeps_its_refusal() {
    let mut deep = root(&["sub"], &[], &["y"]);
    deep.extend(sub_with_output_yd(&["sub.d0"], true, false, &[]));
    deep.extend(pruned_chain("sub.d0", 65, "deep"));
    deep.extend(constant("deep", &["sub.yd"], false));
    deep.push(real_out("y", &[], false));
    assert_eq!(import(&document(deep)), yd_refused_and_y_undriven(TOO_DEEP));

    let mut listed = root(&["sub", "dis"], &[], &["y"]);
    listed.extend(sub_with_output_yd(&["sub.idle", "dis"], true, false, &[]));
    listed.extend(constant("sub.idle", &[], false));
    listed.extend(constant("dis", &["sub.yd"], true));
    listed.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(listed)),
        yd_refused_and_y_undriven(LISTED_TWICE)
    );
}

/// A control: `sub.yd` feeds `dis.u`, an input of a disabled node listed by the root and by
/// `sub`. An input drives nothing, on either side of `sub`, and an edge whose ends are both
/// disabled is checked for nothing, so its side is not needed: today's outcome, `y` warned.
#[test]
fn disabled_reader_of_a_disabled_output_two_composites_list_keeps_todays_outcome() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(sub_with_output_yd(
        &["sub.idle", "dis"],
        true,
        true,
        &["dis.u"],
    ));
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(gain("dis", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}

/// A control: the disabled `sub.yd`, driven by a disabled node two composites list, is related
/// to no input of `sub`. No relation reads its drivers, so its side is not needed: today's
/// outcome, `y` warned.
#[test]
fn disabled_output_related_to_no_input_keeps_todays_outcome() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    let mut nested = composite(
        "sub",
        &["sub.idle", "dis"],
        &["sub.u"],
        &["sub.y", "sub.yd"],
    );
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.yd", &[], true));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(constant("dis", &["sub.yd"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}

/// A model that loads with nothing in it but the undriven warning of `y`.
fn y_undriven_only() -> Outcome {
    Outcome::Loaded {
        connections: Vec::new(),
        external_inputs: Vec::new(),
        boundary_inputs: Vec::new(),
        boundary_outputs: Vec::new(),
        diagnostics: vec![warning(
            DiagCode::UndrivenBoundaryOutput,
            UNDRIVEN_OUTPUT,
            "y",
        )],
    }
}
