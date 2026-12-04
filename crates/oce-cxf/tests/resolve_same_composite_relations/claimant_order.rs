//! A port whose claimants give more than one reason it has no side is refused for every reason,
//! whatever the order of its claimants in `@graph` (issue #907, the review of GitHub #911).
//!
//! The owner of a port several pruned nodes claim is a property of the set of claimants: each
//! claimant's walk is taken, and every condition found (claimants that do not nest, a walk past
//! its bound, a walk meeting a node two composites list) refuses the nested port it meets. A
//! resolution that stopped at the first condition met gave a refusal that turned on which
//! claimant came first in `@graph`.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::scope_controls::second_parent_of_dis;
use super::shared_claims::SHARED_PORT;
use super::*;

/// Every order of `items`.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut orders = Vec::new();
    for (index, first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(index);
        for mut order in permutations(&rest) {
            order.insert(0, first.clone());
            orders.push(order);
        }
    }
    orders
}

/// The pruned constant `name` at the root, listing `dis.y` as its own output too.
fn claimant_of_dis_y(name: &str) -> Vec<Value> {
    let mut nodes = constant(name, &[], true);
    let own = format!("{name}.y");
    nodes[0]["S231:hasOutput"] = references(&[own.as_str(), "dis.y"]);
    nodes
}

/// The review's document: `d1` and `d2` pruned at the root, `dis` pruned and listed by the root
/// and by the active `sub2`, all three listing `dis.y`, which drives `target`, a nested port of
/// `sub` (the disabled `sub.ud` or the active `sub.u`); the three claimants in `order`.
fn review_document(target: &str, order: &[&str]) -> Value {
    let mut graph = root(&["sub", "sub2", "d1", "d2", "dis"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.idle"], &["sub.u", "sub.ud"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_in("sub.ud", &[], true));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(second_parent_of_dis());
    for &name in order {
        if name == "dis" {
            graph.extend(constant("dis", &[target], true));
        } else {
            graph.extend(claimant_of_dis_y(name));
        }
    }
    graph.push(real_out("y", &[], false));
    document(graph)
}

/// Two claimants that do not nest (`d1`, `d2`) and one whose place cannot be told (`dis`, listed
/// twice): `sub.ud` and `sub.u` are each refused as a shared port AND under the
/// shared-instance words, in all six orders of the claimants. Before, the order `d1 d2 dis` gave
/// only the first refusal and `dis d1 d2` or `d1 dis d2` only the second.
#[test]
fn port_claimants_refuse_the_nested_port_for_every_reason_in_any_graph_order() {
    for target in ["sub.ud", "sub.u"] {
        for order in permutations(&["d1", "d2", "dis"]) {
            assert_eq!(
                import(&review_document(target, &order)),
                Outcome::Refused(vec![
                    error(DiagCode::MalformedDocument, LISTED_TWICE, target),
                    error(DiagCode::MalformedDocument, SHARED_PORT, target),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ]),
                "{target}, order {order:?}"
            );
        }
    }
}

/// Where the third claimant beside a nested pair cannot be placed.
#[derive(Clone, Copy, Debug)]
enum Unplaced {
    /// `dis`, listed by the root and by the active `sub2`.
    ListedTwice,
    /// `deep`, at the bottom of a chain of 70 pruned composites at the root.
    TooDeep,
}

/// The nested pair `pc ⊃ pc.x`, both listing `pc.x.y`, and a third claimant of it that cannot be
/// placed (`unplaced`), the three in `order`; `pc.x.y` drives `target`, a nested port of `sub`.
fn nested_pair_and_unplaced(unplaced: Unplaced, target: &str, order: &[&str]) -> Value {
    let third = match unplaced {
        Unplaced::ListedTwice => "dis",
        Unplaced::TooDeep => "t0",
    };
    let mut graph = root(&["sub", "sub2", "pc", third], &[], &["y"]);
    let mut nested = composite("sub", &["sub.idle"], &["sub.u", "sub.ud"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_in("sub.ud", &[], true));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(match unplaced {
        Unplaced::ListedTwice => second_parent_of_dis(),
        Unplaced::TooDeep => {
            let mut idle = composite("sub2", &["sub2.idle"], &[], &[]);
            idle.extend(constant("sub2.idle", &[], false));
            idle
        }
    });
    for &name in order {
        match name {
            "pc" => {
                let mut parent = composite("pc", &["pc.x"], &[], &["pc.x.y"]);
                guard(&mut parent[0]);
                graph.extend(parent);
            }
            "pc.x" => graph.extend(constant("pc.x", &[target], false)),
            _ => match unplaced {
                Unplaced::ListedTwice => {
                    let mut dis = constant("dis", &[], true);
                    dis[0]["S231:hasOutput"] = references(&["dis.y", "pc.x.y"]);
                    graph.extend(dis);
                }
                Unplaced::TooDeep => {
                    graph.extend(pruned_chain("t0", 70, "deep"));
                    let mut deep = constant("deep", &[], false);
                    deep[0]["S231:hasOutput"] = references(&["deep.y", "pc.x.y"]);
                    graph.extend(deep);
                }
            },
        }
    }
    graph.push(real_out("y", &[], false));
    document(graph)
}

/// A nested pair `pc ⊃ pc.x` and a third claimant of `pc.x.y` whose walk fails, listed by two
/// composites or 70 pruned composites deep, in every `@graph` order, driving `sub.ud` or `sub.u`.
/// The pair nests, so only the failed walk is a reason: the nested port is refused under that
/// failure's tag alone, never as meeting a shared port. A port is shared only where claimants
/// whose walks reach the top do not nest.
#[test]
fn port_a_nested_pair_and_an_unplaced_claimant_claim_is_refused_for_the_failure_alone() {
    for (unplaced, tag) in [
        (Unplaced::ListedTwice, LISTED_TWICE),
        (Unplaced::TooDeep, TOO_DEEP),
    ] {
        for target in ["sub.ud", "sub.u"] {
            for order in permutations(&["pc", "pc.x", "third"]) {
                assert_eq!(
                    import(&nested_pair_and_unplaced(unplaced, target, &order)),
                    Outcome::Refused(vec![
                        error(DiagCode::MalformedDocument, tag, target),
                        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                    ]),
                    "{unplaced:?}, {target}, order {order:?}"
                );
            }
        }
    }
}
