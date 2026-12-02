//! A relation between two ports of one nested composite (issue #862; owner ruling of
//! 2026-12-01; design note `docs/design/same-composite-relations.md`).
//!
//! Flat CXF writes an interior pass-through `connect(u, y)` inside `sub` and exterior feedback
//! `connect(sub.y, sub.u)` in its parent with the same two IRIs, and the importer reads both as
//! the pass-through. A relation between an active input and an output of one nested composite
//! is kept where that reading is the only consistent one, or where both give the same model and
//! findings, and refused as `direction-mismatch`, the input as subject, otherwise. One test per
//! row of the note's table, each asserting every diagnostic and, for a document that loads, the
//! surviving edges and boundary IO; each relation from both of its ends.

use oce_cxf::{ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value, json};

use crate::resolve_inactive_edges::{
    Outcome, UNDRIVEN, clean_load, composite, constant, document, edge, error, gain, guard, id,
    import, real_in, real_out, reference, references, root, warning,
};

#[path = "resolve_same_composite_relations/cost.rs"]
mod cost;

const UNREADABLE: &str = "connection between an input and an output of one nested composite \
                          cannot be read: it is a pass-through inside the composite or feedback \
                          outside it, and the composite's other connections do not decide which";
const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";
const UNREAD: &str = "declared boundary input is read by no connection";
const ONLY_DROPPED: &str = "declared boundary output is driven only by inactive conditional nodes";
const NESTED_INPUT_ONLY_DROPPED: &str =
    "nested composite input is driven only by inactive conditional nodes";
const CONTRADICTORY: &str = "boundary connection has contradictory endpoint directions";

/// `sub`, holding `children`, with input `sub.u` passed to `sub.y → y` and the relation between
/// `sub.u` and `other` (an output of `sub`) authored on `other` or on `sub.u`.
fn sub_relating(
    children: &[&str],
    outputs: &[&str],
    other: &str,
    other_guarded: bool,
    authored_on_other: bool,
) -> Vec<Value> {
    let mut nodes = composite("sub", children, &["sub.u"], outputs);
    if authored_on_other {
        nodes.push(real_in("sub.u", &["sub.y"], false));
        nodes.push(real_out(other, &["sub.u"], other_guarded));
    } else {
        nodes.push(real_in("sub.u", &["sub.y", other], false));
        nodes.push(real_out(other, &[], other_guarded));
    }
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// The refusal of the relation at `sub.u`, beside the undriven warning of `y`.
fn refused_at_u_and_y_undriven() -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe F1: exterior feedback `sub.yd → sub.u`, every node active, `sub.yd` driven from inside
/// by `sub.src`. Read as a pass-through `sub.yd` had two drivers and `sub.u` none, and the
/// document loaded with `y` undriven. Refused from either end of the relation, and with the
/// inside driver written on either end too (`sub.src.y → sub.yd` or `sub.yd → sub.src.y`).
#[test]
fn exterior_feedback_with_an_inside_driver_is_refused_from_either_end() {
    for (authored_on_output, driver_on_output) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let mut graph = root(&["sub"], &[], &["y"]);
        let mut nested = sub_relating(
            &["sub.src"],
            &["sub.y", "sub.yd"],
            "sub.yd",
            false,
            authored_on_output,
        );
        let driver_to: &[&str] = if driver_on_output {
            let output = nested
                .iter_mut()
                .find(|node| node["@id"] == json!(id("sub.yd")))
                .expect("sub.yd");
            let mut targets = output["S231:isConnectedTo"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            targets.push(reference("sub.src.y"));
            output["S231:isConnectedTo"] = Value::Array(targets);
            &[]
        } else {
            &["sub.yd"]
        };
        graph.extend(nested);
        graph.extend(constant("sub.src", driver_to, false));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            refused_at_u_and_y_undriven(),
            "relation on the output: {authored_on_output}, driver on the output: \
             {driver_on_output}"
        );
    }
}

/// Probe Q14: the same feedback from a disabled `sub.yd`. Read as feedback, `sub.u`'s only
/// driver was dropped (issue #855 would refuse it); read as a pass-through, it never had one and
/// the document loaded with `y` undriven. Refused from either end.
#[test]
fn exterior_feedback_from_a_disabled_output_is_refused_from_either_end() {
    for authored_on_output in [false, true] {
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(sub_relating(
            &["sub.src"],
            &["sub.y", "sub.yd"],
            "sub.yd",
            true,
            authored_on_output,
        ));
        graph.extend(constant("sub.src", &["sub.yd"], false));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            refused_at_u_and_y_undriven(),
            "authored on the output: {authored_on_output}"
        );
    }
}

/// F1 with a live driver of `sub.u` outside `sub` too: read either way one port has two
/// drivers. Refused.
#[test]
fn relation_that_drives_a_port_twice_either_way_is_refused() {
    for authored_on_output in [false, true] {
        let mut graph = root(&["src", "sub"], &[], &["y"]);
        graph.extend(constant("src", &["sub.u"], false));
        graph.extend(sub_relating(
            &["sub.src"],
            &["sub.y", "sub.yd"],
            "sub.yd",
            false,
            authored_on_output,
        ));
        graph.extend(constant("sub.src", &["sub.yd"], false));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![error(
                DiagCode::DirectionMismatch,
                UNREADABLE,
                "sub.u"
            )]),
            "authored on the output: {authored_on_output}"
        );
    }
}

/// The interior pass-through: `src.y → sub.u`, `sub.u` with `sub.y`, and nothing else drives
/// `sub.y` from inside. It loads as before, `y` driven by `src.y`.
#[test]
fn pass_through_with_no_other_inside_driver_loads_from_either_end() {
    for authored_on_output in [false, true] {
        let mut graph = root(&["src", "sub"], &[], &["y"]);
        graph.extend(constant("src", &["sub.u"], false));
        let mut nested = composite("sub", &["sub.idle"], &["sub.u"], &["sub.y"]);
        if authored_on_output {
            nested.push(real_in("sub.u", &[], false));
            nested.push(real_out("sub.y", &["y", "sub.u"], false));
        } else {
            nested.push(real_in("sub.u", &["sub.y"], false));
            nested.push(real_out("sub.y", &["y"], false));
        }
        nested.extend(constant("sub.idle", &[], false));
        graph.extend(nested);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            clean_load(Vec::new(), "src.y"),
            "authored on the output: {authored_on_output}"
        );
    }
}

/// Complementary guards on the inside: `sub.y` is also driven by the disabled `sub.dis`, and
/// `sub.u` has a live driver outside, written on either end (`src.y → sub.u` or
/// `sub.u → src.y`). Read as feedback `sub.u` would have two drivers, so the pass-through is the
/// reading, and it loads, `y` driven by `src.y`.
#[test]
fn pass_through_beside_a_disabled_inside_driver_loads_with_an_outside_driver() {
    for driver_on_input in [false, true] {
        let mut graph = root(&["src", "sub"], &[], &["y"]);
        let (src_to, u_to): (&[&str], &[&str]) = if driver_on_input {
            (&[], &["sub.y", "src.y"])
        } else {
            (&["sub.u"], &["sub.y"])
        };
        graph.extend(constant("src", src_to, false));
        let mut nested = composite("sub", &["sub.dis"], &["sub.u"], &["sub.y"]);
        nested.push(real_in("sub.u", u_to, false));
        nested.push(real_out("sub.y", &["y"], false));
        nested.extend(constant("sub.dis", &["sub.y"], true));
        graph.extend(nested);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            clean_load(Vec::new(), "src.y"),
            "outside driver authored on the input: {driver_on_input}"
        );
    }
}

/// The same with nothing driving `sub.u` from outside: read as feedback, `sub.y`'s only driver
/// was dropped (issue #849 would refuse it); read as a pass-through, it is driven by an input
/// nothing drives. Refused.
#[test]
fn pass_through_beside_a_disabled_inside_driver_without_an_outside_driver_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.dis"], &["sub.u"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.dis", &["sub.y"], true));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// A pruned node inside `sub` listing `sub.y` as its own output counts as a dropped inside
/// driver of it: with nothing driving `sub.u` from outside, the relation is refused.
#[test]
fn pass_through_beside_a_pruned_lister_of_the_output_without_an_outside_driver_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.dis"], &["sub.u"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    let mut lister = constant("sub.dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["sub.dis.y", "sub.y"]);
    nested.extend(lister);
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// A disabled input: the relation is removed with it under either reading, so the outcome is
/// today's. `sub.y` keeps its live inside driver, and `u`, which fed only the disabled input,
/// warns.
#[test]
fn relation_from_a_disabled_input_beside_a_live_inside_driver_keeps_todays_outcome() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    let mut nested = composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], true));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Loaded {
            connections: Vec::new(),
            external_inputs: Vec::new(),
            boundary_inputs: Vec::new(),
            boundary_outputs: vec![edge("y", "sub.src.y")],
            diagnostics: vec![warning(DiagCode::UnusedBoundaryInput, UNREAD, "u")],
        }
    );
}

/// Q14 with a live driver of `sub.u` outside `sub`: both readings remove the relation with
/// `sub.yd` and keep `sub.u` driven, so it loads, `y` driven by `src.y` through `sub.u`.
#[test]
fn feedback_from_a_disabled_output_with_an_outside_driver_loads() {
    let mut graph = root(&["src", "sub"], &[], &["y"]);
    graph.extend(constant("src", &["sub.u"], false));
    graph.extend(sub_relating(
        &["sub.src"],
        &["sub.y", "sub.yd"],
        "sub.yd",
        true,
        true,
    ));
    graph.extend(constant("sub.src", &["sub.yd"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), clean_load(Vec::new(), "src.y"));
}

/// A disabled output nothing drives from inside, related to `sub.u`: it cannot have been the
/// feedback's driver, so the pass-through is the reading and the outcome is today's: `sub.u`
/// never had a driver, and `y` warns.
#[test]
fn disabled_output_with_no_inside_driver_keeps_todays_outcome() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_relating(
        &["sub.idle"],
        &["sub.y", "sub.yd"],
        "sub.yd",
        true,
        true,
    ));
    graph.extend(constant("sub.idle", &[], false));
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

/// Two inputs related to one output, each driven from outside: read as pass-throughs the output
/// has two drivers. Each relation is refused at its input, beside the root output's own
/// double-drive refusal.
#[test]
fn two_inputs_related_to_one_output_are_both_refused() {
    let mut graph = root(&["src1", "src2", "sub"], &[], &["y"]);
    graph.extend(constant("src1", &["sub.u1"], false));
    graph.extend(constant("src2", &["sub.u2"], false));
    let mut nested = composite("sub", &["sub.idle"], &["sub.u1", "sub.u2"], &["sub.y"]);
    nested.push(real_in("sub.u1", &["sub.y"], false));
    nested.push(real_in("sub.u2", &["sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.idle", &[], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u1"),
            error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u2"),
            error(
                DiagCode::SingleAssignment,
                "boundary output is multiply driven (distinct drivers 2)",
                "y",
            ),
        ])
    );
}

/// Two inputs of one nested composite: the orientation refuses the relation as contradictory, as
/// before, and nothing is added.
#[test]
fn two_inputs_of_one_nested_composite_keep_the_contradiction_refusal() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u1"], false));
    let mut nested = composite("sub", &["sub.g"], &["sub.u1", "sub.u2"], &["sub.y"]);
    nested.push(real_in("sub.u1", &["sub.u2"], false));
    nested.push(real_in("sub.u2", &["sub.g.u"], false));
    nested.extend(gain("sub.g", &["sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![Diagnostic::error(
            DiagCode::DirectionMismatch,
            CONTRADICTORY
        )])
    );
}

/// A nested input related to itself beside a pass-through `src.y → sub.u → sub.y → y`: the
/// boundary walk meets the cycle and refuses it as it did, and this rule adds nothing.
#[test]
fn nested_input_related_to_itself_keeps_the_boundary_cycle_refusal() {
    let mut graph = root(&["src", "sub"], &[], &["y"]);
    graph.extend(constant("src", &["sub.u"], false));
    let mut nested = composite("sub", &["sub.idle"], &["sub.u"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.u", "sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.idle", &[], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::UnresolvedReference,
            "connection target not found",
            "sub.u"
        )])
    );
}

/// Two outputs of one nested composite: refused as contradictory, as before.
#[test]
fn two_outputs_of_one_nested_composite_keep_the_contradiction_refusal() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.src"], &[], &["sub.y1", "sub.y2"]);
    nested.extend(constant("sub.src", &["sub.y1"], false));
    nested.push(real_out("sub.y1", &["sub.y2"], false));
    nested.push(real_out("sub.y2", &["y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![Diagnostic::error(
            DiagCode::DirectionMismatch,
            CONTRADICTORY
        )])
    );
}

/// A root pass-through is outside the rule: the root has no outside.
#[test]
fn root_pass_through_is_outside_the_rule() {
    let mut graph = root(&["src"], &["u"], &["y", "y2"]);
    graph.push(real_in("u", &["y"], false));
    graph.extend(constant("src", &["y2"], false));
    graph.push(real_out("y", &[], false));
    graph.push(real_out("y2", &[], false));
    let bytes = serde_json::to_vec(&document(graph)).expect("serialize");
    let (graph, report) =
        import_cxf(&bytes, &ResolveOptions::default()).expect("root pass-through");
    assert!(report.diagnostics.is_empty(), "{report:?}");
    assert_eq!(graph.boundary_outputs.len(), 1);
}

/// A guard on the root's own child composite does not reach this rule: a disabled composite's
/// ports are no nested boundary, and the feedback is dropped with it.
#[test]
fn feedback_on_a_disabled_composite_is_dropped_with_it() {
    let mut graph = root(&["src", "sub"], &[], &["y"]);
    graph.extend(constant("src", &["y"], false));
    let mut nested = sub_relating(&["sub.src"], &["sub.y", "sub.yd"], "sub.yd", false, true);
    guard(&mut nested[0]);
    nested.last_mut().expect("sub.y")["S231:isConnectedTo"] = json!([]);
    graph.extend(nested);
    graph.extend(constant("sub.src", &["sub.yd"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), clean_load(Vec::new(), "src.y"));
}

/// F1's `sub.u` feeding a block input instead of `sub.y`: the block input's single-assignment
/// refusal stays beside the relation's.
#[test]
fn exterior_feedback_into_a_block_input_is_refused_beside_the_undriven_block_input() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite(
        "sub",
        &["sub.src", "sub.g"],
        &["sub.u"],
        &["sub.y", "sub.yd"],
    );
    nested.push(real_in("sub.u", &["sub.g.u"], false));
    nested.push(real_out("sub.yd", &["sub.u"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.src", &["sub.yd"], false));
    nested.extend(gain("sub.g", &["sub.y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
            error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
        ])
    );
}

/// Probe P1 (deep review of GitHub #865): the disabled `sub.yd` is driven from inside by
/// `sub.src`, disabled under the same guard, the common CDL form of a conditional output. Read
/// as feedback, `sub.u`'s only driver was dropped. Refused from either end.
#[test]
fn feedback_from_a_disabled_output_with_a_disabled_inside_driver_is_refused() {
    for authored_on_output in [false, true] {
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(sub_relating(
            &["sub.src"],
            &["sub.y", "sub.yd"],
            "sub.yd",
            true,
            authored_on_output,
        ));
        graph.extend(constant("sub.src", &["sub.yd"], true));
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            refused_at_u_and_y_undriven(),
            "authored on the output: {authored_on_output}"
        );
    }
}

/// Probe P1c: the disabled `sub.yd` is listed as its own output by a pruned block inside `sub`.
#[test]
fn feedback_from_a_disabled_output_a_pruned_block_lists_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_relating(
        &["sub.dis"],
        &["sub.y", "sub.yd"],
        "sub.yd",
        true,
        true,
    ));
    let mut lister = constant("sub.dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["sub.dis.y", "sub.yd"]);
    graph.extend(lister);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// Probe P1b: P1 with `sub.u` feeding a block input; before, only single assignment refused it.
#[test]
fn feedback_from_a_disabled_output_into_a_block_input_is_refused_beside_it() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite(
        "sub",
        &["sub.src", "sub.g"],
        &["sub.u"],
        &["sub.y", "sub.yd"],
    );
    nested.push(real_in("sub.u", &["sub.g.u"], false));
    nested.push(real_out("sub.yd", &["sub.u"], true));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.src", &["sub.yd"], true));
    nested.extend(gain("sub.g", &["sub.y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
            error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
        ])
    );
}

/// Probe P08: the F1 relation written from both ends, each copy repeated: one refusal.
#[test]
fn relation_written_from_both_ends_and_repeated_is_refused_once() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.src"], &["sub.u"], &["sub.y", "sub.yd"]);
    nested.push(real_in("sub.u", &["sub.y", "sub.yd", "sub.yd"], false));
    nested.push(real_out("sub.yd", &["sub.u", "sub.u", "sub.u"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.src", &["sub.yd"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// Probe P19: one input related to two outputs, each driven from inside: one refusal, at the
/// input.
#[test]
fn input_related_to_two_driven_outputs_is_refused_once() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite(
        "sub",
        &["sub.src"],
        &["sub.u"],
        &["sub.y", "sub.yd", "sub.ye"],
    );
    nested.push(real_in("sub.u", &["sub.y", "sub.yd", "sub.ye"], false));
    nested.push(real_out("sub.yd", &[], false));
    nested.push(real_out("sub.ye", &[], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.src", &["sub.yd", "sub.ye"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// Probe P20: the disabled `sub.yd`, which nothing drives from inside, also feeds the root output
/// `y2` outside. `y2` is no inside driver of it, so the relation keeps today's outcome: `sub.u`
/// is not refused, and `y2`, whose only connection was dropped, is.
#[test]
fn disabled_output_feeding_a_reader_outside_is_no_inside_driver() {
    let mut graph = root(&["sub"], &[], &["y", "y2"]);
    let mut nested = composite("sub", &["sub.idle"], &["sub.u"], &["sub.y", "sub.yd"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.yd", &["sub.u", "y2"], true));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.idle", &[], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    graph.push(real_out("y2", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            error(DiagCode::InactiveConditionalNode, ONLY_DROPPED, "y2"),
        ])
    );
}

/// Probe P2: F1 with `sub.u`'s only outside driver disabled. Both refusals of `sub.u` are kept:
/// the relation cannot be read, and under the pass-through reading, the reading in question,
/// every driver `sub.u` had was dropped (issue #855).
#[test]
fn feedback_beside_a_disabled_outside_driver_keeps_both_refusals_of_the_input() {
    let mut graph = root(&["dis", "sub"], &[], &["y"]);
    graph.extend(constant("dis", &["sub.u"], true));
    graph.extend(sub_relating(
        &["sub.src"],
        &["sub.y", "sub.yd"],
        "sub.yd",
        false,
        true,
    ));
    graph.extend(constant("sub.src", &["sub.yd"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        both_refusals_of_u_and_y_undriven()
    );
}

/// Probe P3b: a pass-through whose output's only other inside driver and whose input's only
/// outside driver are both disabled: both refusals of `sub.u`, as in P2.
#[test]
fn pass_through_with_only_disabled_drivers_on_both_sides_keeps_both_refusals() {
    let mut graph = root(&["dis", "sub"], &[], &["y"]);
    graph.extend(constant("dis", &["sub.u"], true));
    let mut nested = composite("sub", &["sub.dis"], &["sub.u"], &["sub.y"]);
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.dis", &["sub.y"], true));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        both_refusals_of_u_and_y_undriven()
    );
}

/// The two refusals of `sub.u`, beside the undriven warning of `y`.
fn both_refusals_of_u_and_y_undriven() -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
        error(
            DiagCode::InactiveConditionalNode,
            NESTED_INPUT_ONLY_DROPPED,
            "sub.u",
        ),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Disabled ends that are no inside driver of a disabled output: a disabled block OUTSIDE `sub`
/// driving `sub.yd`, and a disabled reader inside `sub` that `sub.yd` feeds. The relation with
/// `sub.u` keeps today's outcome: `sub.u` never had a driver, and `y` warns.
#[test]
fn disabled_output_with_only_disabled_peers_that_drive_nothing_inside_keeps_todays_outcome() {
    for outside_driver in [true, false] {
        let mut graph = root(&["sub", "dis"], &[], &["y"]);
        let mut nested = composite("sub", &["sub.reader"], &["sub.u"], &["sub.y", "sub.yd"]);
        nested.push(real_in("sub.u", &["sub.y"], false));
        let yd_to: &[&str] = if outside_driver {
            &["sub.u"]
        } else {
            &["sub.u", "sub.reader.u"]
        };
        nested.push(real_out("sub.yd", yd_to, true));
        nested.push(real_out("sub.y", &["y"], false));
        nested.extend(gain("sub.reader", &[], true));
        graph.extend(nested);
        let dis_to: &[&str] = if outside_driver { &["sub.yd"] } else { &[] };
        graph.extend(constant("dis", dis_to, true));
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
            },
            "disabled driver outside: {outside_driver}"
        );
    }
}
