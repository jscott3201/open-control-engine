//! The edge of the rule for disabled nested ports of issues #866 and #907 (owner rulings of
//! 2026-12-03 and 2026-12-04): controls that keep today's outcome.
//!
//! The rule refuses a disabled boundary port, input or output, of an ACTIVE nested composite
//! whose disabled neighbour, or pruned lister, has a side the walk through pruned containers
//! cannot tell. Each control here holds such a neighbour, or a disabled port that meets one,
//! outside that scope, and loads with only the warning its missing wiring leaves: `y`, the root
//! output, undriven. A control that moved would mean the rule reached past the ports it was
//! ruled for. Since issue #907 the rule has no input exception, so the controls of a pruned
//! composite's port and of a root port each have an input twin.

use super::*;

/// `sub2`, an active composite that also lists `dis`, so `dis` is listed by two composites.
pub(super) fn second_parent_of_dis() -> Vec<Value> {
    let mut nodes = composite("sub2", &["dis", "sub2.idle"], &[], &[]);
    nodes.extend(constant("sub2.idle", &[], false));
    nodes
}

/// A model that loads with nothing in it but the undriven warning of `y`.
pub(super) fn y_undriven_only() -> Outcome {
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
/// on either end. Both are nested ports the rule reads, the input too since issue #907, and each
/// one's side is told (each port's composite is active), so nothing is refused.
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

/// The twice-listed `dis` meets `pc.ud`, a disabled input of `pc`, a composite pruned by its own
/// guard, written on either end: a pruned composite's ports are no nested boundary, inputs no
/// more than outputs.
#[test]
fn disabled_input_of_a_pruned_composite_beside_a_twice_listed_driver_loads() {
    for on_input in [false, true] {
        let (ud_to, dis_to): (&[&str], &[&str]) = if on_input {
            (&["dis.y"], &[])
        } else {
            (&[], &["pc.ud"])
        };
        let mut graph = root(&["pc", "sub2", "dis"], &[], &["y"]);
        let mut pruned = composite("pc", &["pc.idle"], &["pc.ud"], &[]);
        guard(&mut pruned[0]);
        graph.extend(pruned);
        graph.extend(constant("pc.idle", &[], false));
        graph.push(real_in("pc.ud", ud_to, true));
        graph.extend(second_parent_of_dis());
        graph.extend(constant("dis", dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            y_undriven_only(),
            "written on the input: {on_input}"
        );
    }
}

/// The twice-listed `dis` reads `ud`, a disabled input of the root: the root has no outside, so
/// its inputs are outside the rule too.
#[test]
fn disabled_root_input_beside_a_twice_listed_reader_loads() {
    let mut graph = root(&["sub2", "dis"], &["ud"], &["y"]);
    graph.extend(second_parent_of_dis());
    graph.extend(gain("dis", &[], true));
    graph.push(real_in("ud", &["dis.u"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), y_undriven_only());
}
