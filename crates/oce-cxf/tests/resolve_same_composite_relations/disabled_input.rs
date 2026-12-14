//! A disabled INPUT of a nested composite related to, or listed by, an inactive node whose side
//! the walk through pruned containers cannot tell (issue #907; owner ruling of 2026-12-04: one
//! rule with no exception, for any nested boundary port, active or disabled, input or output).
//!
//! Since GitHub #905 an active nested port and a disabled nested output were refused there, and
//! a disabled nested input with the same wiring loaded with only the warning its missing wiring
//! left. It is refused now as `malformed-document`, the disabled input as subject, with the words
//! the other ports get. Each test asserts every diagnostic and, for a document that loads, the
//! surviving edges and boundary IO.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::scope_controls::{second_parent_of_dis, y_undriven_only};
use super::shared_claims::SHARED_PORT;
use super::*;

/// `sub`, holding `children`, with `sub.u → sub.y → y` and the disabled input `sub.ud`, wired to
/// `ud_to`.
fn sub_with_disabled_input(children: &[&str], ud_to: &[&str]) -> Vec<Value> {
    let mut nodes = composite("sub", children, &["sub.u", "sub.ud"], &["sub.y"]);
    nodes.push(real_in("sub.u", &["sub.y"], false));
    nodes.push(real_in("sub.ud", ud_to, true));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// `refusal` of `sub.ud`, beside the undriven warning of `y`.
fn ud_refused_and_y_undriven(message: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, message, "sub.ud"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// The relation between `sub.ud` and the end `other`, written on `sub.ud` (`ud_to`) or on
/// `other` (`other_to`).
fn written(on_input: bool, other: &'static str) -> (Vec<&'static str>, Vec<&'static str>) {
    if on_input {
        (vec![other], Vec::new())
    } else {
        (Vec::new(), vec!["sub.ud"])
    }
}

/// The disabled `sub.ud` is driven by `dis`, a disabled node the root and `sub2` list, written on
/// either end. Before, it loaded with `y` warned (the pin GitHub #905 left for this issue). The
/// same driver of an ACTIVE `sub.ud` was refused already, with the same words.
#[test]
fn disabled_nested_input_whose_driver_two_composites_list_is_refused() {
    for on_input in [false, true] {
        let (ud_to, dis_to) = written(on_input, "dis.y");
        let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
        graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(second_parent_of_dis());
        graph.extend(constant("dis", &dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            ud_refused_and_y_undriven(LISTED_TWICE),
            "written on the input: {on_input}"
        );
    }

    let mut active = root(&["sub", "sub2", "dis"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.idle"], &["sub.u", "sub.ud"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_in("sub.ud", &[], false));
    nested.push(real_out("sub.y", &["y"], false));
    active.extend(nested);
    active.extend(constant("sub.idle", &[], false));
    active.extend(second_parent_of_dis());
    active.extend(constant("dis", &["sub.ud"], true));
    active.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(active)),
        ud_refused_and_y_undriven(LISTED_TWICE)
    );
}

/// The disabled `sub.ud` read by `dis.u`, an input of a disabled block the root and `sub2` list,
/// written on either end: a reader's side counts as a driver's does.
#[test]
fn disabled_nested_input_whose_reader_two_composites_list_is_refused() {
    for on_input in [false, true] {
        let (ud_to, dis_to) = written(on_input, "dis.u");
        let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
        graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(second_parent_of_dis());
        let mut reader = gain("dis", &[], true);
        if !dis_to.is_empty() {
            reader[2]["S231:isConnectedTo"] = references(&dis_to);
        }
        graph.extend(reader);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            ud_refused_and_y_undriven(LISTED_TWICE),
            "written on the input: {on_input}"
        );
    }
}

/// How `deep` meets the disabled `sub.ud` in
/// [`disabled_nested_input_with_a_deep_neighbour_inside_is_refused_one_hop_past_the_walks_bound`].
#[derive(Clone, Copy, Debug)]
enum Meets {
    /// `deep.u` reads it.
    Reads,
    /// `deep.y` drives it, from the side an input is not driven from.
    Drives,
    /// `deep` lists it as its own output.
    Lists,
}

/// The disabled `sub.ud` read, driven or listed by `deep`, at the bottom of `depth` pruned
/// composites inside `sub`, each relation written on either end: within the walk's bound the
/// side is told and the document loads with `y` warned, as before; one hop past it `sub.ud` is
/// refused (the second pin GitHub #905 left for this issue, a reader at 65).
#[test]
fn disabled_nested_input_with_a_deep_neighbour_inside_is_refused_one_hop_past_the_walks_bound() {
    for meets in [Meets::Reads, Meets::Drives, Meets::Lists] {
        for depth in [64, 65] {
            for on_input in [false, true] {
                let member = match meets {
                    Meets::Reads => "deep.u",
                    Meets::Drives | Meets::Lists => "deep.y",
                };
                let (ud_to, deep_to) = match meets {
                    Meets::Lists => (Vec::new(), Vec::new()),
                    Meets::Reads | Meets::Drives => written(on_input, member),
                };
                let mut graph = root(&["sub"], &[], &["y"]);
                graph.extend(sub_with_disabled_input(&["sub.d0"], &ud_to));
                graph.extend(pruned_chain("sub.d0", depth, "deep"));
                let mut neighbour = gain("deep", &[], false);
                let wired = if matches!(meets, Meets::Reads) { 2 } else { 3 };
                if !deep_to.is_empty() {
                    neighbour[wired]["S231:isConnectedTo"] = references(&deep_to);
                }
                if matches!(meets, Meets::Lists) {
                    generic_port(&mut graph, "sub.ud");
                    neighbour[0]["S231:hasOutput"] = references(&["deep.y", "sub.ud"]);
                }
                graph.extend(neighbour);
                graph.push(real_out("y", &[], false));
                let expected = if depth <= 64 {
                    y_undriven_only()
                } else {
                    ud_refused_and_y_undriven(TOO_DEEP)
                };
                assert_eq!(
                    import(&document(graph)),
                    expected,
                    "{meets:?}, depth {depth}, written on the input: {on_input}"
                );
            }
        }
    }
}

/// The disabled `sub.ud` driven by `deep`, at the bottom of `depth` pruned composites beside
/// `sub` at the root, written on either end. From outside `sub` the walk must reach the top to
/// tell the side, one hop more than from inside it: 63 pruned composites and the root fill its
/// 65 hops, and the document loads; at 64 the walk ends before the top and `sub.ud` is refused.
#[test]
fn disabled_nested_input_with_a_deep_driver_is_refused_one_hop_past_the_walks_bound() {
    for depth in [63, 64] {
        for on_input in [false, true] {
            let (ud_to, deep_to) = written(on_input, "deep.y");
            let mut graph = root(&["sub", "d0"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
            graph.extend(constant("sub.idle", &[], false));
            graph.extend(pruned_chain("d0", depth, "deep"));
            graph.extend(constant("deep", &deep_to, false));
            graph.push(real_out("y", &[], false));
            let expected = if depth <= 63 {
                y_undriven_only()
            } else {
                ud_refused_and_y_undriven(TOO_DEEP)
            };
            assert_eq!(
                import(&document(graph)),
                expected,
                "depth {depth}, written on the input: {on_input}"
            );
        }
    }
}

/// The disabled `sub.ud` read by `deep.u`, at the bottom of `depth` pruned composites beside
/// `sub` at the root, written on either end: as for a driver there, 63 composites and the root
/// fill the walk's 65 hops and the document loads; at 64 `sub.ud` is refused.
#[test]
fn disabled_nested_input_with_a_deep_reader_outside_is_refused_one_hop_past_the_walks_bound() {
    for depth in [63, 64] {
        for on_input in [false, true] {
            let (ud_to, deep_to) = written(on_input, "deep.u");
            let mut graph = root(&["sub", "d0"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
            graph.extend(constant("sub.idle", &[], false));
            graph.extend(pruned_chain("d0", depth, "deep"));
            let mut reader = gain("deep", &[], false);
            if !deep_to.is_empty() {
                reader[2]["S231:isConnectedTo"] = references(&deep_to);
            }
            graph.extend(reader);
            graph.push(real_out("y", &[], false));
            let expected = if depth <= 63 {
                y_undriven_only()
            } else {
                ud_refused_and_y_undriven(TOO_DEEP)
            };
            assert_eq!(
                import(&document(graph)),
                expected,
                "depth {depth}, written on the input: {on_input}"
            );
        }
    }
}

/// A pruned node lists the disabled `sub.ud` as its own output: `deep`, at the bottom of `depth`
/// pruned composites beside `sub`, loads up to the walk's bound (63 composites and the root, as
/// for a driver there) and is refused one hop past it; `dis`, which the root and `sub2` list, is
/// refused at any depth.
#[test]
fn disabled_nested_input_listed_by_a_sideless_pruned_node_is_refused() {
    for depth in [63, 64] {
        let mut graph = root(&["sub", "d0"], &[], &["y"]);
        graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(pruned_chain("d0", depth, "deep"));
        let mut lister = constant("deep", &[], false);
        lister[0]["S231:hasOutput"] = references(&["deep.y", "sub.ud"]);
        generic_port(&mut graph, "sub.ud");
        graph.extend(lister);
        graph.push(real_out("y", &[], false));
        let expected = if depth <= 63 {
            y_undriven_only()
        } else {
            ud_refused_and_y_undriven(TOO_DEEP)
        };
        assert_eq!(import(&document(graph)), expected, "depth {depth}");
    }

    let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
    graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(second_parent_of_dis());
    let mut lister = constant("dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.ud"]);
    generic_port(&mut graph, "sub.ud");
    graph.extend(lister);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        ud_refused_and_y_undriven(LISTED_TWICE)
    );
}

/// The disabled `sub.ud` driven by `d1.y`, a port the disabled `d1` and `d2` both list as their
/// output, written on either end: the port has no side (issue #907's first part), and `sub.ud` is
/// refused for it, as an active `sub.ud` is.
#[test]
fn disabled_nested_input_driven_by_a_port_two_pruned_nodes_claim_is_refused() {
    for guarded in [true, false] {
        for on_input in [false, true] {
            let (ud_to, d1_to) = written(on_input, "d1.y");
            let mut graph = root(&["sub", "d1", "d2"], &[], &["y"]);
            let mut nested = composite("sub", &["sub.idle"], &["sub.u", "sub.ud"], &["sub.y"]);
            nested.push(real_in("sub.u", &["sub.y"], false));
            nested.push(real_in("sub.ud", &ud_to, guarded));
            nested.push(real_out("sub.y", &["y"], false));
            graph.extend(nested);
            graph.extend(constant("sub.idle", &[], false));
            graph.extend(constant("d1", &d1_to, true));
            let mut second = constant("d2", &[], true);
            second[0]["S231:hasOutput"] = references(&["d2.y", "d1.y"]);
            graph.extend(second);
            graph.push(real_out("y", &[], false));
            assert_eq!(
                import(&document(graph)),
                ud_refused_and_y_undriven(SHARED_PORT),
                "disabled: {guarded}, written on the input: {on_input}"
            );
        }
    }
}

/// Controls: a disabled `sub.ud` whose disabled driver, reader or lister has a side the walk
/// tells (listed once, within the bound) loads with `y` warned, as before; so does one fed by an
/// active driver, whose side active containment already tells.
#[test]
fn disabled_nested_input_whose_neighbours_sides_are_told_loads() {
    for (driver, guarded) in [("dis.y", true), ("src.y", false)] {
        let name = &driver[..driver.len() - 2];
        let mut graph = root(&["sub", name], &[], &["y"]);
        graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
        graph.extend(constant("sub.idle", &[], false));
        graph.extend(constant(name, &["sub.ud"], guarded));
        graph.push(real_out("y", &[], false));
        assert_eq!(import(&document(graph)), y_undriven_only(), "{driver}");
    }

    let mut lister_and_reader = root(&["sub", "dis"], &[], &["y"]);
    lister_and_reader.extend(sub_with_disabled_input(&["sub.r"], &["sub.r.u"]));
    lister_and_reader.extend(gain("sub.r", &[], true));
    let mut lister = constant("dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.ud"]);
    generic_port(&mut lister_and_reader, "sub.ud");
    lister_and_reader.extend(lister);
    lister_and_reader.push(real_out("y", &[], false));
    assert_eq!(import(&document(lister_and_reader)), y_undriven_only());
}
