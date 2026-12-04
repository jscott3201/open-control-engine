//! A disabled output of a nested composite related to, or listed by, an inactive node whose side
//! the walk through pruned containers cannot tell (issue #866; owner rulings of 2026-12-03 and
//! 2026-12-04: refuse, as the active case is refused under the ruling on issue #855).
//!
//! Whether a disabled output had a driver inside its composite decides whether its relation with
//! the composite's input is read; a disabled node listed by two composites, or one past the
//! walk's bound of 65 hops, has no side to tell. Before, such a driver, reader or lister was
//! skipped, and the document loaded with only the warning its missing wiring left. It is refused
//! now as `malformed-document`, the disabled output as subject, with the active case's words,
//! whatever the output is related to and whatever else drives it. Each test asserts every
//! diagnostic and, for a document that loads, the surviving edges and boundary IO.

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
/// by the root and by `sub`. Both findings are true and both are reported: the relation is
/// refused at `sub.u` for the counted driver, and `sub.yd` for the other's side.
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

/// Probe P6 for a disabled output: `sub.yd` feeds `dis.u`, an input of a disabled node listed by
/// the root and by `sub`, written on either end. Whether `dis.u` faces the side `sub.yd` is
/// driven from cannot be told, so `sub.yd` is refused, as an active nested output is. Before, it
/// loaded with `y` warned.
#[test]
fn disabled_output_feeding_a_disabled_reader_two_composites_list_is_refused() {
    for reader_on_output in [false, true] {
        let yd_to: &[&str] = if reader_on_output { &["dis.u"] } else { &[] };
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_output_yd(&["sub.idle", "dis"], true, true, yd_to));
        graph.extend(constant("sub.idle", &[], false));
        let mut reader = gain("dis", &[], true);
        if !reader_on_output {
            reader[2]["S231:isConnectedTo"] = references(&["sub.yd"]);
        }
        graph.extend(reader);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "reader on the output: {reader_on_output}"
        );
    }
}

/// A disabled reader of the disabled `sub.yd` at the bottom of `depth` pruned composites inside
/// `sub`: within the walk's bound its side is told, and nothing is refused for it (`y` warned, as
/// before); one hop past it `sub.yd` is refused.
#[test]
fn disabled_output_with_a_deep_reader_is_refused_one_hop_past_the_walks_bound() {
    for depth in [64, 65] {
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(sub_with_output_yd(&["sub.d0"], true, true, &["deep.u"]));
        graph.extend(pruned_chain("sub.d0", depth, "deep"));
        graph.extend(gain("deep", &[], false));
        graph.push(real_out("y", &[], false));
        let expected = if depth <= 64 {
            y_undriven_only()
        } else {
            yd_refused_and_y_undriven(TOO_DEEP)
        };
        assert_eq!(import(&document(graph)), expected, "depth {depth}");
    }
}

/// The disabled `sub.yd` is driven by `dis`, a disabled node the root and `sub` list, written on
/// either end, and related to no input of `sub`, alone or beside a live driver inside `sub`. No
/// relation reads its drivers, but the rule is the active one: `sub.yd` is refused whatever it is
/// related to and whatever else drives it. Before, it loaded with `y` warned.
#[test]
fn disabled_output_whose_driver_two_composites_list_is_refused_without_a_relation() {
    for (driver_on_output, live_driver) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let (yd_to, dis_to): (&[&str], &[&str]) = if driver_on_output {
            (&["dis.y"], &[])
        } else {
            (&[], &["sub.yd"])
        };
        let src_to: &[&str] = if live_driver { &["sub.yd"] } else { &[] };
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        let mut nested = composite("sub", &["sub.src", "dis"], &["sub.u"], &["sub.y", "sub.yd"]);
        nested.push(real_in("sub.u", &["sub.y"], false));
        nested.push(real_out("sub.yd", yd_to, true));
        nested.push(real_out("sub.y", &["y"], false));
        graph.extend(nested);
        graph.extend(constant("sub.src", src_to, false));
        graph.extend(constant("dis", dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "driver on the output: {driver_on_output}, live driver inside: {live_driver}"
        );
    }
}

/// The disabled `sub.yd`, driven by a disabled node the root and `sub` list, is related to
/// `sub.ud`, a disabled input of `sub`, written on either end. A relation with a disabled input
/// is removed with it, but `sub.yd` is refused for its driver's side all the same.
#[test]
fn disabled_output_related_to_a_disabled_input_is_refused_for_its_drivers_side() {
    for relation_on_output in [false, true] {
        let (ud_to, yd_to): (&[&str], &[&str]) = if relation_on_output {
            (&[], &["sub.ud"])
        } else {
            (&["sub.yd"], &[])
        };
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        let mut nested = composite(
            "sub",
            &["sub.idle", "dis"],
            &["sub.u", "sub.ud"],
            &["sub.y", "sub.yd"],
        );
        nested.push(real_in("sub.u", &["sub.y"], false));
        nested.push(real_in("sub.ud", ud_to, true));
        nested.push(real_out("sub.yd", yd_to, true));
        nested.push(real_out("sub.y", &["y"], false));
        graph.extend(nested);
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(constant("dis", &["sub.yd"], true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "relation on the output: {relation_on_output}"
        );
    }
}

/// The disabled `sub.yd`, driven by a disabled node the root and `sub` list, feeds `other.u`, an
/// active input of another nested composite, which passes it to `y`. `sub.yd` is refused for its
/// driver's side, beside `other.u`'s own refusal under issue #855: its only driver was dropped.
#[test]
fn disabled_output_feeding_another_composites_input_is_refused_beside_that_inputs_refusal() {
    let mut graph = root(&["sub", "other", "dis"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.idle", "dis"], &[], &["sub.yd"]);
    nested.push(real_out("sub.yd", &["other.u"], true));
    graph.extend(nested);
    graph.extend(constant("sub.idle", &[], false));
    let mut other = composite("other", &["other.idle"], &["other.u"], &["other.y"]);
    other.push(real_in("other.u", &["other.y"], false));
    other.push(real_out("other.y", &["y"], false));
    graph.extend(other);
    graph.extend(constant("other.idle", &[], false));
    graph.extend(constant("dis", &["sub.yd"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "other.u",
            ),
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.yd"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// Both tags on one disabled output: `sub.yd` is driven, or listed as an output, by `dis`, a
/// disabled node the root and `sub` list, and by `deep`, at the bottom of 65 pruned composites
/// inside `sub`. Every driver and lister is read past the first finding, and both refusals are
/// reported.
#[test]
fn disabled_output_beside_a_twice_listed_and_a_too_deep_node_gets_both_refusals() {
    for (dis_lists, deep_lists) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_output_yd(&["sub.d0", "dis"], true, true, &[]));
        graph.extend(pruned_chain("sub.d0", 65, "deep"));
        for (name, lists) in [("dis", dis_lists), ("deep", deep_lists)] {
            let to: &[&str] = if lists { &[] } else { &["sub.yd"] };
            let mut node = constant(name, to, name == "dis");
            if lists {
                let own = format!("{name}.y");
                node[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.yd"]);
            }
            graph.extend(node);
        }
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, TOO_DEEP, "sub.yd"),
                error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.yd"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ]),
            "dis lists sub.yd: {dis_lists}, deep lists it: {deep_lists}"
        );
    }
}

/// How `pc.dis` meets the disabled `sub.yd` in
/// [`disabled_output_beside_a_child_of_a_disabled_composite_two_composites_list_is_refused`].
#[derive(Clone, Copy, Debug)]
enum Meets {
    Drives,
    Reads,
    Lists,
}

/// Probe Q18g for a disabled output: `pc`, a disabled composite the root and `sub` both list,
/// holds `pc.dis`, which drives the disabled `sub.yd`, reads it, or lists it as its own output.
/// `pc.dis` itself is listed once, but its side is as unknown as `pc`'s, so `sub.yd` is refused.
#[test]
fn disabled_output_beside_a_child_of_a_disabled_composite_two_composites_list_is_refused() {
    for meets in [Meets::Drives, Meets::Reads, Meets::Lists] {
        let yd_to: &[&str] = match meets {
            Meets::Reads => &["pc.dis.u"],
            Meets::Drives | Meets::Lists => &[],
        };
        let dis_to: &[&str] = match meets {
            Meets::Drives => &["sub.yd"],
            Meets::Reads | Meets::Lists => &[],
        };
        let mut graph = root(&["sub", "pc"], &[], &["y"]);
        graph.extend(sub_with_output_yd(&["sub.idle", "pc"], true, true, yd_to));
        graph.extend(constant("sub.idle", &[], false));
        let mut pc = composite("pc", &["pc.dis"], &[], &[]);
        guard(&mut pc[0]);
        graph.extend(pc);
        let mut dis = gain("pc.dis", dis_to, false);
        if matches!(meets, Meets::Lists) {
            dis[0]["S231:hasOutput"] = references(&["pc.dis.y", "sub.yd"]);
        }
        graph.extend(dis);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            yd_refused_and_y_undriven(LISTED_TWICE),
            "{meets:?}"
        );
    }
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
