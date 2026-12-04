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
use super::shared_claims::{NOT_OUTPUT_TO_INPUT, SHARED_PORT};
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

/// A claimant that lists the port twice is one claimant: `pc`, a composite pruned by its own
/// guard, lists `pc.x.y`, and its child `pc.x` lists it twice in `hasOutput`, with `pc` before or
/// after `pc.x` in `@graph`. The two claimants nest, so the port is read from `pc.x` as one
/// claimant's port is: driving the disabled `sub.ud` it loads with `y` warned, and driving the
/// active `sub.u` from outside `sub` it refuses `sub.u` as driven only by inactive nodes.
#[test]
fn port_a_nested_claimant_lists_twice_is_read_from_its_innermost_claimant() {
    for target in ["sub.ud", "sub.u"] {
        for parent_first in [true, false] {
            let mut graph = root(&["sub", "pc"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
            graph.extend(constant("sub.idle", &[], false));
            let parent = lister("pc", &["pc.x"], &["pc.x.y"], true);
            let mut child = constant("pc.x", &[target], false);
            child[0]["S231:hasOutput"] = references(&["pc.x.y", "pc.x.y"]);
            if parent_first {
                graph.extend(parent);
                graph.extend(child);
            } else {
                graph.extend(child);
                graph.extend(parent);
            }
            graph.push(real_out("y", &[], false));
            let expected = if target == "sub.ud" {
                y_undriven_only()
            } else {
                Outcome::Refused(vec![
                    error(
                        DiagCode::InactiveConditionalNode,
                        NESTED_INPUT_ONLY_DROPPED,
                        "sub.u",
                    ),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ])
            };
            assert_eq!(
                import(&document(graph)),
                expected,
                "{target}, pc first: {parent_first}"
            );
        }
    }
}

/// Siblings stay shared (owner ruling of 2026-12-04): `pc`, a composite pruned by its own guard,
/// holds `pc.b` and `pc.c`, which both list `pc.b.y`, with `pc` listing it too or not, and the
/// two siblings in either `@graph` order. `pc.b` and `pc.c` nest in neither direction, so the
/// port has no side, and the nested port it drives, the disabled `sub.ud` or the active `sub.u`,
/// is refused as meeting a shared port: a common parent's claim does not make them one.
#[test]
fn port_sibling_claimants_claim_is_shared_with_or_without_their_parent() {
    for target in ["sub.ud", "sub.u"] {
        for pc_lists in [false, true] {
            for c_first in [false, true] {
                let mut graph = root(&["sub", "pc"], &[], &["y"]);
                graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
                graph.extend(constant("sub.idle", &[], false));
                let lists: &[&str] = if pc_lists { &["pc.b.y"] } else { &[] };
                graph.extend(lister("pc", &["pc.b", "pc.c"], lists, true));
                let first = constant("pc.b", &[target], false);
                let mut second = constant("pc.c", &[], false);
                second[0]["S231:hasOutput"] = references(&["pc.c.y", "pc.b.y"]);
                if c_first {
                    graph.extend(second);
                    graph.extend(first);
                } else {
                    graph.extend(first);
                    graph.extend(second);
                }
                graph.push(real_out("y", &[], false));
                assert_eq!(
                    import(&document(graph)),
                    Outcome::Refused(vec![
                        error(DiagCode::MalformedDocument, SHARED_PORT, target),
                        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                    ]),
                    "{target}, pc lists: {pc_lists}, pc.c first: {c_first}"
                );
            }
        }
    }
}

/// Two claimants that each contain the other: the disabled composites `pa` and `pb` list each
/// other, and both list `pa.p`, which drives `sub`'s disabled `sub.ud` or its active `sub.u`,
/// in either `@graph` order. Each walk meets the other claimant, so neither is innermost; the
/// cycle has no top, so the port's side cannot be derived and the nested port is refused as past
/// the walk's bound, never read from whichever claimant comes first.
#[test]
fn port_claimants_containing_each_other_refuse_the_nested_port_at_the_walks_bound() {
    for target in ["sub.ud", "sub.u"] {
        for b_first in [false, true] {
            let mut graph = root(&["sub"], &[], &["y"]);
            graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
            graph.extend(constant("sub.idle", &[], false));
            let first = lister("pa", &["pb"], &["pa.p"], true);
            let second = lister("pb", &["pa"], &["pa.p"], true);
            if b_first {
                graph.extend(second);
                graph.extend(first);
            } else {
                graph.extend(first);
                graph.extend(second);
            }
            graph.push(real_out("pa.p", &[target], false));
            graph.push(real_out("y", &[], false));
            assert_eq!(
                import(&document(graph)),
                Outcome::Refused(vec![
                    error(DiagCode::MalformedDocument, TOO_DEEP, target),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ]),
                "{target}, pb first: {b_first}"
            );
        }
    }
}

/// A chain of `depth` pruned composites inside `sub`, its top `sub.d0` and its bottom block
/// `deep` both claiming `deep.y`, which drives `sub`'s disabled `sub.ud` or its active `sub.u`,
/// with the chain before `deep` in `@graph` or after it and reversed: at 64 the walk tells that
/// they nest and the port's side, and the document keeps the outcome of `deep` its only
/// claimant; at 65 the walk from `deep` to `sub` passes its bound, and the nested port is
/// refused. The claimants nest, so the port is never shared.
#[test]
fn port_claimants_nesting_past_the_walks_bound_refuses_the_nested_port() {
    for target in ["sub.ud", "sub.u"] {
        for chain_first in [true, false] {
            for depth in [64, 65] {
                let mut graph = root(&["sub"], &[], &["y"]);
                graph.extend(sub_with_disabled_input(&["sub.d0"], &[]));
                let mut chain = pruned_chain("sub.d0", depth, "deep");
                chain[0]["S231:hasOutput"] = references(&["deep.y"]);
                let deep = constant("deep", &[target], false);
                if chain_first {
                    graph.extend(chain);
                    graph.extend(deep);
                } else {
                    graph.extend(deep);
                    graph.extend(chain.into_iter().rev());
                }
                graph.push(real_out("y", &[], false));
                let expected = if depth <= 64 && target == "sub.ud" {
                    y_undriven_only()
                } else if depth <= 64 {
                    // `deep`, inside `sub`, drives `sub.u` from the side an input is read on.
                    Outcome::Refused(vec![
                        Diagnostic::error(DiagCode::DirectionMismatch, NOT_OUTPUT_TO_INPUT),
                        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                    ])
                } else {
                    Outcome::Refused(vec![
                        error(DiagCode::MalformedDocument, TOO_DEEP, target),
                        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                    ])
                };
                assert_eq!(
                    import(&document(graph)),
                    expected,
                    "{target}, chain first: {chain_first}, depth {depth}"
                );
            }
        }
    }
}
