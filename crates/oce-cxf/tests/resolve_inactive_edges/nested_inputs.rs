//! A nested composite's input whose every driver outside it was dropped (issue #855, the input
//! side of the owner ruling of 2026-12-01 on issue #849), one test per shape.
//!
//! - An active nested input that had a driver outside its composite, all of whose drivers there
//!   were dropped, is refused with `inactive-conditional-node`, the input as subject; one live
//!   driver is enough, and one that never had a driver keeps the findings it had.
//! - What the refused input fed keeps its own findings beside the refusal (a block input it fed
//!   is refused by single assignment, a root output warns), as on the output side.
//! - A disabled output INSIDE the composite is no driver of its input, which drives that side.

use super::*;

const NESTED_INPUT_ONLY_DROPPED: &str =
    "nested composite input is driven only by inactive conditional nodes";
const NESTED_OUTPUT_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";
const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";
const UNREAD: &str = "declared boundary input is read by no connection";
const NOT_OUTPUT_TO_INPUT: &str = "connection to an inactive conditional node is not output→input";

/// The refusal of the nested input `port`, beside the undriven warning of the root output `y`
/// it fed through `sub.y`.
fn nested_input_refused_and_y_undriven(port: &str) -> Outcome {
    Outcome::Refused(vec![
        error(
            DiagCode::InactiveConditionalNode,
            NESTED_INPUT_ONLY_DROPPED,
            port,
        ),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// The refusal of the nested input `port`, beside the single-assignment refusal of the block
/// input `fed` it left undriven.
fn nested_input_refused_and_block_input_undriven(port: &str, fed: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::SingleAssignment, UNDRIVEN, fed),
        error(
            DiagCode::InactiveConditionalNode,
            NESTED_INPUT_ONLY_DROPPED,
            port,
        ),
    ])
}

/// The targets of `sub.u` and of the disabled block's output, with the relation between them
/// authored on the disabled output or on `sub.u`.
fn relation<'a>(
    u_to: &[&'a str],
    disabled_output: &'a str,
    authored_on_disabled: bool,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let mut u_to = u_to.to_vec();
    if authored_on_disabled {
        (u_to, vec!["sub.u"])
    } else {
        u_to.push(disabled_output);
        (u_to, Vec::new())
    }
}

/// `sub` holding the gain `sub.g`: `sub.u → sub.g.u` and `sub.g.y → sub.y → y`, `sub.u` also
/// wired as `u_to` says.
fn sub_with_gain(u_to: &[&str]) -> Vec<Value> {
    let mut nodes = composite("sub", &["sub.g"], &["sub.u"], &["sub.y"]);
    nodes.push(real_in("sub.u", u_to, false));
    nodes.extend(gain("sub.g", &["sub.y"], false));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// `sub` passing its input straight through: `sub.u → sub.y → y`, `sub.u` also wired as `u_to`
/// says; an unwired constant inside makes `sub` a composite.
fn sub_passing_through(name: &str, u_to: &[&str], y_to: &str) -> Vec<Value> {
    let [src, u, y] = ["src", "u", "y"].map(|member| format!("{name}.{member}"));
    let mut nodes = composite(name, &[src.as_str()], &[u.as_str()], &[y.as_str()]);
    nodes.extend(constant(&src, &[], false));
    nodes.push(real_in(&u, u_to, false));
    nodes.push(real_out(&y, &[y_to], false));
    nodes
}

/// Probe P1b (review of GitHub #853): `dis.y → sub.u → sub.y → y`, the only driver of `sub.u` a
/// disabled block outside `sub`. Before #855 it loaded with `y` only warned as undriven.
#[test]
fn nested_input_whose_only_driver_is_disabled_is_refused_from_either_end() {
    for authored_on_disabled in [false, true] {
        let (u_to, dis_to) = relation(&["sub.y"], "dis.y", authored_on_disabled);
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_passing_through("sub", &u_to, "y"));
        graph.extend(constant("dis", &dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            nested_input_refused_and_y_undriven("sub.u"),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// Probe P1a: the same input feeding a block input inside `sub`: refused, and the block input it
/// left undriven too, as N2c reports on the output side.
#[test]
fn nested_input_with_only_a_disabled_driver_feeding_a_block_input_is_refused() {
    for authored_on_disabled in [false, true] {
        let (u_to, dis_to) = relation(&["sub.g.u"], "dis.y", authored_on_disabled);
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_gain(&u_to));
        graph.extend(constant("dis", &dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            nested_input_refused_and_block_input_undriven("sub.u", "sub.g.u"),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// A live block driver and a disabled one load with the live one driving the gain inside `sub`.
#[test]
fn nested_input_with_a_live_and_a_disabled_driver_keeps_the_live_one() {
    let mut graph = root(&["src", "dis", "sub"], &[], &["y"]);
    graph.extend(constant("src", &["sub.u"], false));
    graph.extend(constant("dis", &["sub.u"], true));
    graph.extend(sub_with_gain(&["sub.g.u"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "sub.g.u")], "sub.g.y")
    );
}

/// A nested input that never had a driver is not refused: passed straight through, the root
/// output it feeds warns as before.
#[test]
fn nested_input_with_no_driver_at_all_leaves_the_root_output_warning() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_passing_through("sub", &["sub.y"], "y"));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: Vec::new(),
            diagnostics: vec![warning(
                DiagCode::UndrivenBoundaryOutput,
                UNDRIVEN_OUTPUT,
                "y"
            )],
        }
    );
}

/// Nor is one feeding a block input: single assignment alone refuses the document, as before.
#[test]
fn nested_input_with_no_driver_feeding_a_block_input_is_left_to_single_assignment() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_with_gain(&["sub.g.u"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u")])
    );
}

/// Two levels deep, `dis.y → sub.u → sub.inner.u → sub.inner.g.u`: `sub.u` is the input whose
/// driver was dropped; `sub.inner.u`'s driver `sub.u` is active, so it is refused once.
#[test]
fn nested_input_two_levels_deep_is_refused_where_its_driver_was_dropped() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.inner"], &["sub.u"], &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.inner.u"], false));
    graph.extend(composite(
        "sub.inner",
        &["sub.inner.g"],
        &["sub.inner.u"],
        &["sub.inner.y"],
    ));
    graph.push(real_in("sub.inner.u", &["sub.inner.g.u"], false));
    graph.extend(gain("sub.inner.g", &["sub.inner.y"], false));
    graph.push(real_out("sub.inner.y", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.extend(constant("dis", &["sub.u"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven("sub.u", "sub.inner.g.u")
    );
}

/// Two levels deep, the disabled driver inside `sub` and outside `sub.inner`: `sub.inner.u` is
/// driven from `sub`'s interior, which is its outside, and refused.
#[test]
fn nested_input_driven_only_by_a_disabled_block_of_its_parent_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.inner", "sub.dis"], &[], &["sub.y"]));
    graph.extend(composite(
        "sub.inner",
        &["sub.inner.g"],
        &["sub.inner.u"],
        &["sub.inner.y"],
    ));
    graph.push(real_in("sub.inner.u", &["sub.inner.g.u"], false));
    graph.extend(gain("sub.inner.g", &["sub.inner.y"], false));
    graph.push(real_out("sub.inner.y", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.extend(constant("sub.dis", &["sub.inner.u"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven("sub.inner.u", "sub.inner.g.u")
    );
}

/// A disabled root input as the only driver, from either end: `sub.u` is refused, and the block
/// input it fed left undriven. The disabled root input is no declared input, so it does not warn.
#[test]
fn nested_input_driven_only_by_a_disabled_root_input_is_refused_from_either_end() {
    for authored_on_disabled in [false, true] {
        let (u_to, root_to) = relation(&["sub.g.u"], "u", authored_on_disabled);
        let mut graph = root(&["sub"], &["u"], &["y"]);
        graph.push(real_in("u", &root_to, true));
        graph.extend(sub_with_gain(&u_to));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            nested_input_refused_and_block_input_undriven("sub.u", "sub.g.u"),
            "authored on the disabled root input: {authored_on_disabled}"
        );
    }
}

/// `sub`'s own disabled input passed to `sub.inner.u` was its only driver: `sub.inner.u` is
/// refused, the gain it fed is undriven, and `u`, which fed only the disabled input, warns.
#[test]
fn nested_input_fed_only_by_its_parents_disabled_input_is_refused() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(composite("sub", &["sub.inner"], &["sub.u"], &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.inner.u"], true));
    graph.extend(composite(
        "sub.inner",
        &["sub.inner.g"],
        &["sub.inner.u"],
        &["sub.inner.y"],
    ));
    graph.push(real_in("sub.inner.u", &["sub.inner.g.u"], false));
    graph.extend(gain("sub.inner.g", &["sub.inner.y"], false));
    graph.push(real_out("sub.inner.y", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.inner.g.u"),
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.inner.u"
            ),
            warning(DiagCode::UnusedBoundaryInput, UNREAD, "u"),
        ])
    );
}

/// `sub.u` fed by `sib.y`, a nested output whose only interior driver is disabled: `sib.y` is
/// refused, and `sub.u`, whose driver `sib.y` is active, is not: the chain is refused once.
#[test]
fn nested_input_fed_by_a_nested_output_whose_driver_was_dropped_is_refused_once() {
    let mut graph = root(&["sib", "sub"], &[], &["y"]);
    graph.extend(composite("sib", &["sib.dis"], &[], &["sib.y"]));
    graph.extend(constant("sib.dis", &["sib.y"], true));
    graph.push(real_out("sib.y", &["sub.u"], false));
    graph.extend(sub_with_gain(&["sub.g.u"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sib.y"
            ),
        ])
    );
}

/// `sub.u` fed only by `sib.y`, a disabled conditional output of another nested composite: a
/// dropped driver outside `sub`, so `sub.u` is refused.
#[test]
fn nested_input_fed_only_by_a_disabled_output_of_another_nested_composite_is_refused() {
    let mut graph = root(&["sib", "sub"], &[], &["y"]);
    graph.extend(composite("sib", &["sib.src"], &[], &["sib.y"]));
    graph.extend(constant("sib.src", &["sib.y"], false));
    graph.push(real_out("sib.y", &["sub.u"], true));
    graph.extend(sub_with_gain(&["sub.g.u"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven("sub.u", "sub.g.u")
    );
}

/// The only driver a member of a disabled `hasInstance` instance outside `sub`, directed by its
/// class's port names: a dropped driver, so `sub.u` is refused.
#[test]
fn nested_input_driven_only_by_a_disabled_instance_member_is_refused() {
    let mut graph = root(&["dis", "sub"], &[], &["y"]);
    let mut instance = pruned_instance("dis");
    instance[3] = wired(instance[3].take(), &["sub.u"]);
    graph.extend(instance);
    graph.extend(sub_with_gain(&["sub.g.u"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven("sub.u", "sub.g.u")
    );
}

/// A live driver that is a node-less member of an active `hasInstance` instance (`sub.u`
/// authors the relation toward it) keeps `sub.u` driven beside a disabled one.
#[test]
fn nested_input_with_a_live_instance_member_and_a_disabled_driver_keeps_the_member() {
    let mut graph = root(&["blk", "dis", "sub"], &[], &["y"]);
    graph.push(json!({ "@id": id("blk"), "@type": CONSTANT,
        "S231:hasInstance": references(&["blk.k", "blk.y"]) }));
    graph.push(json!({ "@id": id("blk.k"), "@type": "S231:Parameter", "S231:value": 1 }));
    graph.extend(constant("dis", &["sub.u"], true));
    graph.extend(sub_with_gain(&["sub.g.u", "blk.y"]));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("blk.y", "sub.g.u")], "sub.g.y")
    );
}

/// One disabled output fanned out to two nested inputs: each is refused once, and each root
/// output it fed warns.
#[test]
fn disabled_driver_fanned_out_to_two_nested_inputs_refuses_both() {
    let mut graph = root(&["dis", "sub", "sub2"], &[], &["y", "y2"]);
    graph.extend(constant("dis", &["sub.u", "sub2.u"], true));
    graph.extend(sub_passing_through("sub", &["sub.y"], "y"));
    graph.extend(sub_passing_through("sub2", &["sub2.y"], "y2"));
    graph.push(real_out("y", &[], false));
    graph.push(real_out("y2", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.u"
            ),
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub2.u"
            ),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y2"),
        ])
    );
}

/// The side check: a disabled block INSIDE `sub` wired to `sub.u`, which nothing outside drives,
/// faces the side `sub.u` drives. It is no dropped driver: the relation is refused for its
/// directions alone, without a subject, and `sub.u` is not refused.
#[test]
fn disabled_output_inside_a_nested_input_is_no_dropped_driver() {
    for authored_on_disabled in [false, true] {
        let (u_to, dis_to) = relation(&["sub.g.u"], "sub.dis.y", authored_on_disabled);
        let mut graph = root(&["sub"], &[], &["y"]);
        let mut nested = sub_with_gain(&u_to);
        nested[0]["S231:containsBlock"] = references(&["sub.g", "sub.dis"]);
        graph.extend(nested);
        graph.extend(constant("sub.dis", &dis_to, true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![
                error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
                Diagnostic::error(DiagCode::DirectionMismatch, NOT_OUTPUT_TO_INPUT),
            ]),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// The polarity check: a disabled block outside `sub` whose INPUT is wired to `sub.u` sits on
/// the side `sub.u` is driven from, but reads; two inputs meet. It is no dropped driver: the
/// relation is refused for its directions alone, without a subject, and `sub.u` is not refused.
#[test]
fn disabled_reader_outside_a_nested_input_is_no_dropped_driver() {
    for authored_on_disabled in [false, true] {
        let (u_to, reader_to) = relation(&["sub.g.u"], "dis.u", authored_on_disabled);
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        graph.extend(sub_with_gain(&u_to));
        let mut reader = gain("dis", &[], true);
        if authored_on_disabled {
            reader[2] = wired(reader[2].take(), &reader_to);
        }
        graph.extend(reader);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![
                error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
                Diagnostic::error(DiagCode::DirectionMismatch, NOT_OUTPUT_TO_INPUT),
            ]),
            "authored on the disabled input: {authored_on_disabled}"
        );
    }
}

/// A disabled block outside `sub` listing `sub.u` among its own INPUTS read it; it never drove
/// it, so `sub.u`, which nothing drives, never had a driver: not refused.
#[test]
fn disabled_reader_listing_a_nested_input_as_its_input_is_no_dropped_driver() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(sub_passing_through("sub", &["sub.y"], "y"));
    let mut reader = gain("dis", &[], true);
    reader[0]["S231:hasInput"] = references(&["dis.u", "sub.u"]);
    graph.extend(reader);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: Vec::new(),
            diagnostics: vec![warning(
                DiagCode::UndrivenBoundaryOutput,
                UNDRIVEN_OUTPUT,
                "y"
            )],
        }
    );
}

/// The input-side twin of N7d: `sub` lists its disabled sibling's port `dis.y` as its own
/// input, which keeps the port active; the disabled sibling was its driver.
#[test]
fn nested_composite_listing_a_disabled_siblings_port_as_its_input_is_refused() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    let mut nested = sub_with_gain(&[]);
    nested[0]["S231:hasInput"] = references(&["dis.y"]);
    nested.remove(2);
    graph.extend(nested);
    graph.extend(constant("dis", &["sub.g.u"], true));
    generic_port(&mut graph, "dis.y");
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven("dis.y", "sub.g.u")
    );
}

/// The same input listing also driven by a live block outside `sub` keeps that driver.
#[test]
fn nested_composite_listing_a_disabled_siblings_port_with_a_live_driver_loads() {
    let mut graph = root(&["src", "sub", "dis"], &[], &["y"]);
    graph.extend(constant("src", &["dis.y"], false));
    let mut nested = sub_with_gain(&[]);
    nested[0]["S231:hasInput"] = references(&["dis.y"]);
    nested.remove(2);
    graph.extend(nested);
    graph.extend(constant("dis", &["sub.g.u"], true));
    generic_port(&mut graph, "dis.y");
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "sub.g.u")], "sub.g.y")
    );
}

/// At the deepest nesting that loads (63 composites under the root), the innermost input, driven
/// only by a disabled block of its parent, is refused.
#[test]
fn nested_input_at_the_deepest_nesting_is_refused_where_its_driver_was_dropped() {
    let depth = 63;
    let names: Vec<String> = (0..depth)
        .scan(String::new(), |path, level| {
            *path = if level == 0 {
                String::from("n0")
            } else {
                format!("{path}.n{level}")
            };
            Some(path.clone())
        })
        .collect();
    let (innermost, parent) = (&names[depth - 1], &names[depth - 2]);
    let (input, gain_name, disabled) = (
        format!("{innermost}.u"),
        format!("{innermost}.g"),
        format!("{parent}.dis"),
    );
    let mut graph = root(&["n0"], &[], &[]);
    for (level, name) in names.iter().enumerate() {
        if level + 1 == depth {
            graph.extend(composite(
                name,
                &[gain_name.as_str()],
                &[input.as_str()],
                &[],
            ));
        } else if level + 2 == depth {
            graph.extend(composite(
                name,
                &[innermost.as_str(), disabled.as_str()],
                &[],
                &[],
            ));
        } else {
            graph.extend(composite(name, &[names[level + 1].as_str()], &[], &[]));
        }
    }
    graph.push(real_in(&input, &[format!("{gain_name}.u").as_str()], false));
    graph.extend(gain(&gain_name, &[], false));
    graph.extend(constant(&disabled, &[input.as_str()], true));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_block_input_undriven(&input, &format!("{gain_name}.u"))
    );
}

/// Probe L1 (deep review of GitHub #860): `sub.u` is listed as an output by two pruned nodes,
/// first in `@graph` one INSIDE `sub`, on the side `sub.u` drives, then one outside, on the side
/// it is driven from. Every lister is read, not only the first: the outside one drove it.
#[test]
fn nested_input_listed_by_pruned_nodes_on_both_sides_is_refused_for_the_outside_one() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.src", "sub.in"],
        &["sub.u"],
        &["sub.y"],
    ));
    graph.extend(constant("sub.src", &[], false));
    let mut inside = constant("sub.in", &[], true);
    inside[0]["S231:hasOutput"] = references(&["sub.in.y", "sub.u"]);
    graph.extend(inside);
    let mut outside = constant("dis", &[], true);
    outside[0]["S231:hasOutput"] = references(&["dis.y", "sub.u"]);
    graph.extend(outside);
    graph.push(real_in("sub.u", &["sub.y"], false));
    generic_port(&mut graph, "sub.u");
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_input_refused_and_y_undriven("sub.u")
    );
}
