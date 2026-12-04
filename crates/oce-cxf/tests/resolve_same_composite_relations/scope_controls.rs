//! The edge of the disabled-output rule of issue #866 (owner rulings of 2026-12-03 and
//! 2026-12-04): controls that keep today's outcome.
//!
//! The rule refuses a disabled output of an ACTIVE nested composite whose disabled neighbour, or
//! pruned lister, has a side the walk through pruned containers cannot tell. Each control here
//! holds such a neighbour, or a disabled port that meets one, outside that scope, and loads with
//! only the warning its missing wiring leaves: `y`, the root output, undriven. A control that
//! moved would mean the rule reached past the ports it was ruled for.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::pruned_chain;

use super::*;

/// `sub2`, an active composite that also lists `dis`, so `dis` is listed by two composites.
fn second_parent_of_dis() -> Vec<Value> {
    let mut nodes = composite("sub2", &["dis", "sub2.idle"], &[], &[]);
    nodes.extend(constant("sub2.idle", &[], false));
    nodes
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

/// The twice-listed `dis` drives `pc.yd`, a disabled output of `pc`, a composite pruned by its own
/// guard: a pruned composite's ports are no nested boundary, so nothing is refused for them.
#[test]
fn disabled_output_of_a_pruned_composite_beside_a_twice_listed_driver_loads() {
    let mut graph = root(&["pc", "dis"], &[], &["y"]);
    let mut pruned = composite("pc", &["dis"], &[], &["pc.yd"]);
    guard(&mut pruned[0]);
    graph.extend(pruned);
    graph.push(real_out("pc.yd", &[], true));
    graph.extend(constant("dis", &["pc.yd"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}

/// The twice-listed `dis` drives `yd`, a disabled output of the root: the root has no outside,
/// so its ports are outside the rule.
#[test]
fn disabled_root_output_beside_a_twice_listed_driver_loads() {
    let mut graph = root(&["sub2", "dis"], &[], &["y", "yd"]);
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["yd"], true));
    graph.push(real_out("y", &[], false));
    graph.push(real_out("yd", &[], true));
    assert_eq!(import(&document(graph)), y_undriven_only());
}

/// The twice-listed `dis` drives `dis2.u`, an input of a disabled block: two disabled ends and no
/// nested port, so the edge is dropped as before (GitHub #194).
#[test]
fn twice_listed_driver_of_a_disabled_block_input_loads() {
    let mut graph = root(&["sub2", "dis", "dis2"], &[], &["y"]);
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["dis2.u"], true));
    graph.extend(gain("dis2", &[], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}

/// The disabled `sub.yd` feeds `other.ud`, a disabled input of another active composite, written
/// on either end. Both sides are told (each port's composite is active), so nothing is refused.
#[test]
fn disabled_output_joined_to_another_composites_disabled_input_loads() {
    for on_output in [false, true] {
        let (yd_to, ud_to): (&[&str], &[&str]) = if on_output {
            (&["other.ud"], &[])
        } else {
            (&[], &["sub.yd"])
        };
        let mut graph = root(&["sub", "other"], &[], &["y"]);
        graph.extend(composite("sub", &["sub.idle"], &[], &["sub.yd"]));
        graph.extend(constant("sub.idle", &[], false));
        graph.push(real_out("sub.yd", yd_to, true));
        graph.extend(composite("other", &["other.idle"], &["other.ud"], &[]));
        graph.extend(constant("other.idle", &[], false));
        graph.push(real_in("other.ud", ud_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            y_undriven_only(),
            "written on the output: {on_output}"
        );
    }
}

/// `sub` with `sub.u → sub.y → y` and the disabled input `sub.ud`, wired to `ud_to`.
fn sub_with_disabled_input(children: &[&str], ud_to: &[&str]) -> Vec<Value> {
    let mut nodes = composite("sub", children, &["sub.u", "sub.ud"], &["sub.y"]);
    nodes.push(real_in("sub.u", &["sub.y"], false));
    nodes.push(real_in("sub.ud", ud_to, true));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// A disabled nested INPUT `sub.ud` driven by the twice-listed `dis`: no rule reads a disabled
/// input's drivers today, so it loads with `y` warned. The ruling of 2026-12-04 covers it too,
/// and issue #907 will refuse it (`shared-inactive-instance` on `sub.ud`): this pin is expected
/// to flip there. The same driver of an ACTIVE `sub.ud` is refused already.
#[test]
fn disabled_nested_input_beside_a_twice_listed_driver_loads_until_issue_907() {
    let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
    graph.extend(sub_with_disabled_input(&["sub.idle"], &[]));
    graph.extend(constant("sub.idle", &[], false));
    graph.extend(second_parent_of_dis());
    graph.extend(constant("dis", &["sub.ud"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());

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
        Outcome::Refused(vec![
            error(DiagCode::MalformedDocument, LISTED_TWICE, "sub.ud"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// A disabled nested INPUT `sub.ud` read by `deep`, at the bottom of 65 pruned composites inside
/// `sub`, past the walk's bound: it loads with `y` warned today. Issue #907 will refuse it
/// (`nesting-too-deep` on `sub.ud`, owner ruling of 2026-12-04): this pin is expected to flip
/// there.
#[test]
fn disabled_nested_input_with_a_reader_past_the_walks_bound_loads_until_issue_907() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_with_disabled_input(&["sub.d0"], &["deep.u"]));
    graph.extend(pruned_chain("sub.d0", 65, "deep"));
    graph.extend(gain("deep", &[], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}
