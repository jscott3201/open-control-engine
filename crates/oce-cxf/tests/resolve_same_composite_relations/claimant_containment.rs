//! A port several pruned nodes claim, each of which contains the next (owner ruling of 2026-12-04
//! on issue #907: containment means not shared).
//!
//! A pruned composite may list its pruned child's port as its own output, as an active one does
//! (probe N7d). Its claimants then sit on one side of every active composite, so the port has a
//! side: it is read from its innermost claimant, as one claimant's port is. Only claimants two of
//! which do not nest make a shared port. Whether they nest is told by the walk through pruned
//! parents; where that walk fails (a claimant two composites list, or one past its bound), the
//! port's side cannot be derived and the existing refusals apply.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::scope_controls::y_undriven_only;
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

/// `name`, a composite holding `children`, pruned by its own guard when `guarded`, listing
/// `lists` as its own outputs.
fn lister(name: &str, children: &[&str], lists: &[&str], guarded: bool) -> Vec<Value> {
    let mut nodes = composite(name, children, &[], lists);
    if guarded {
        guard(&mut nodes[0]);
    }
    nodes
}

/// The relation between `sub.ud` and `end`: on `sub.ud` (`ud_to`) or on `end` (`end_to`).
fn written(on_input: bool, end: &'static str) -> (Vec<&'static str>, Vec<&'static str>) {
    if on_input {
        (vec![end], Vec::new())
    } else {
        (Vec::new(), vec!["sub.ud"])
    }
}

/// The review's document: `pc`, a composite pruned by its own guard, lists its pruned child's
/// port `pc.dis.y` as its own output, and `pc.dis.y` drives the disabled `sub.ud`, written on
/// either end, with `pc` before or after `pc.dis` in `@graph`. Its side is told, so it loads with
/// `y` warned, as it did before the two-claims rule (measured on the base of GitHub #911).
#[test]
fn port_a_pruned_composite_and_its_child_claim_keeps_its_outcome() {
    for on_input in [false, true] {
        for child_first in [false, true] {
            let (ud_to, dis_to) = written(on_input, "pc.dis.y");
            let mut graph = root(&["sub", "pc"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
            graph.extend(constant("sub.idle", &[], false));
            let parent = lister("pc", &["pc.dis"], &["pc.dis.y"], true);
            let child = constant("pc.dis", &dis_to, false);
            if child_first {
                graph.extend(child);
                graph.extend(parent);
            } else {
                graph.extend(parent);
                graph.extend(child);
            }
            graph.push(real_out("y", &[], false));
            assert_eq!(
                import(&document(graph)),
                y_undriven_only(),
                "written on the input: {on_input}, child first: {child_first}"
            );
        }
    }
}

/// The same port driving the ACTIVE `sub.u` from outside `sub` is read as its innermost
/// claimant's: a dropped driver, so `sub.u` is refused as driven only by inactive nodes, exactly
/// as with `pc.dis` its only claimant. Before GitHub #911 the two claims hid the driver and the
/// document loaded with `y` warned (measured on its base); a side that can be derived is read.
#[test]
fn port_claimants_that_nest_are_read_as_one_claimant() {
    for pc_lists in [false, true] {
        let mut graph = root(&["sub", "pc"], &[], &["y"]);
        let mut nested = composite("sub", &["sub.idle"], &["sub.u"], &["sub.y"]);
        nested.push(real_in("sub.u", &["sub.y"], false));
        nested.push(real_out("sub.y", &["y"], false));
        graph.extend(nested);
        graph.extend(constant("sub.idle", &[], false));
        let lists: &[&str] = if pc_lists { &["pc.dis.y"] } else { &[] };
        graph.extend(lister("pc", &["pc.dis"], lists, true));
        graph.extend(constant("pc.dis", &["sub.u"], false));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![
                error(
                    DiagCode::InactiveConditionalNode,
                    NESTED_INPUT_ONLY_DROPPED,
                    "sub.u"
                ),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ]),
            "pc lists pc.dis.y: {pc_lists}"
        );
    }
}

/// A chain: `pc` holds `pc.mid`, which holds `pc.mid.dis`; the grandparent alone, or every level,
/// lists `pc.mid.dis.y` as its own output, which drives the disabled `sub.ud`. Each claimant
/// contains the next, so the port has a side and the document loads.
#[test]
fn port_a_chain_of_nested_claimants_claims_keeps_its_outcome() {
    for every_level in [false, true] {
        for on_input in [false, true] {
            let (ud_to, dis_to) = written(on_input, "pc.mid.dis.y");
            let mut graph = root(&["sub", "pc"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
            graph.extend(constant("sub.idle", &[], false));
            graph.extend(lister("pc", &["pc.mid"], &["pc.mid.dis.y"], true));
            let mid_lists: &[&str] = if every_level { &["pc.mid.dis.y"] } else { &[] };
            graph.extend(lister("pc.mid", &["pc.mid.dis"], mid_lists, false));
            graph.extend(constant("pc.mid.dis", &dis_to, false));
            graph.push(real_out("y", &[], false));
            assert_eq!(
                import(&document(graph)),
                y_undriven_only(),
                "every level: {every_level}, written on the input: {on_input}"
            );
        }
    }
}

/// Two claimants that nest and a third, `d2` at the root, that nests with neither: the port is
/// shared, and `sub.ud` refused, whichever end authors the relation and wherever `d2` sits in
/// `@graph`.
#[test]
fn port_two_nested_claimants_and_an_unrelated_third_claim_is_shared() {
    for on_input in [false, true] {
        for third_first in [false, true] {
            let (ud_to, dis_to) = written(on_input, "pc.dis.y");
            let mut graph = root(&["sub", "pc", "d2"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &ud_to));
            graph.extend(constant("sub.idle", &[], false));
            let mut third = constant("d2", &[], true);
            third[0]["S231:hasOutput"] = references(&["d2.y", "pc.dis.y"]);
            if third_first {
                graph.extend(third.clone());
            }
            graph.extend(lister("pc", &["pc.dis"], &["pc.dis.y"], true));
            graph.extend(constant("pc.dis", &dis_to, false));
            if !third_first {
                graph.extend(third);
            }
            graph.push(real_out("y", &[], false));
            assert_eq!(
                import(&document(graph)),
                Outcome::Refused(vec![
                    error(DiagCode::MalformedDocument, SHARED_PORT, "sub.ud"),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ]),
                "written on the input: {on_input}, third first: {third_first}"
            );
        }
    }
}

/// Where the walk telling whether the claimants nest fails, the port's side cannot be derived:
/// `pc.dis`, the inner claimant, is listed by `pc` and by the active `sub2`, so `sub.ud` is
/// refused with the shared-instance words.
#[test]
fn port_whose_claimants_nesting_cannot_be_told_refuses_the_nested_port() {
    let mut graph = root(&["sub", "pc", "sub2"], &[], &["y"]);
    graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(lister("pc", &["pc.dis"], &["pc.dis.y"], true));
    graph.extend(constant("pc.dis", &["sub.ud"], false));
    let mut second = composite("sub2", &["pc.dis", "sub2.idle"], &[], &[]);
    second.extend(constant("sub2.idle", &[], false));
    graph.extend(second);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.ud"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// A chain of `depth` pruned composites inside `sub`, its top `sub.d0` and its bottom block
/// `deep` both claiming `deep.y`, which drives the disabled `sub.ud`: at 64 the walk tells that
/// they nest and the port's side, and the document loads; at 65 the walk from `deep` to `sub`
/// passes its bound, and `sub.ud` is refused. The claimants nest, so the port is never shared.
#[test]
fn port_claimants_nesting_past_the_walks_bound_refuses_the_nested_port() {
    for depth in [64, 65] {
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(sub_with_disabled_input(&["sub.d0"], &[]));
        let mut chain = pruned_chain("sub.d0", depth, "deep");
        chain[0]["S231:hasOutput"] = references(&["deep.y"]);
        graph.extend(chain);
        graph.extend(constant("deep", &["sub.ud"], false));
        graph.push(real_out("y", &[], false));
        let expected = if depth <= 64 {
            y_undriven_only()
        } else {
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, TOO_DEEP, "sub.ud"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ])
        };
        assert_eq!(import(&document(graph)), expected, "depth {depth}");
    }
}
