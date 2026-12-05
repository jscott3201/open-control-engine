//! The walk through pruned containers that tells which side of a nested composite a disabled
//! node sits on, past its bound (issue #855), and the cost of the dropped-driver rule on hostile
//! fan-in, fan-out and depth.
//!
//! The walk takes at most 65 hops. Where an inactive end related to an active nested port, or a
//! pruned node listing one as its output, sits beyond it, its side cannot be derived: before
//! #855 such a document loaded with only the warnings the missing wiring left (reviewer probe
//! P10: depth 3, 63 and 64 refused, 65 and 70 loaded). It is refused now, the port as subject.

use std::time::{Duration, Instant};

use super::*;

pub(crate) const TOO_DEEP: &str = "composite/nesting-too-deep: the side of an inactive \
                                   conditional node connected to, or listing, this nested \
                                   composite port cannot be derived: its containsBlock \
                                   containment is a cycle or nests deeper than the supported \
                                   depth (64)";
const NESTED_INPUT_ONLY_DROPPED: &str =
    "nested composite input is driven only by inactive conditional nodes";
const NESTED_OUTPUT_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";
const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";

/// `depth` composites, each holding the next, the first (`top`) disabled by a guard; the last
/// holds `leaf`. Everything in the chain is pruned with the first.
pub(crate) fn pruned_chain(top: &str, depth: usize, leaf: &str) -> Vec<Value> {
    let mut graph = Vec::new();
    let mut name = top.to_owned();
    for level in 0..depth {
        let child = if level + 1 == depth {
            leaf.to_owned()
        } else {
            format!("{name}.d{}", level + 1)
        };
        let mut nodes = composite(&name, &[child.as_str()], &[], &[]);
        if level == 0 {
            guard(&mut nodes[0]);
        }
        graph.extend(nodes);
        name = child;
    }
    graph
}

/// `refusal` beside the undriven warning of the root output `y`.
fn refused_and_y_undriven(refusal: Diagnostic) -> Outcome {
    Outcome::Refused(vec![
        refusal,
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// `sub` holding the pruned chain `sub.d0` and passing nothing through: `sub.y → y`.
fn sub_over_pruned_chain(depth: usize, leaf: &str) -> Vec<Value> {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.d0"], &[], &["sub.y"]));
    graph.extend(pruned_chain("sub.d0", depth, leaf));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    graph
}

/// Probe P10: a disabled driver at the bottom of `depth` pruned composites inside `sub`, wired
/// across them to `sub.y`. Within the walk's bound it is a dropped interior driver; past it its
/// side cannot be derived, and `sub.y` is refused for that.
#[test]
fn disabled_driver_deep_in_a_pruned_chain_inside_a_nested_output_is_refused_at_any_depth() {
    for depth in [3, 63, 64, 65, 70, 200] {
        let mut graph = sub_over_pruned_chain(depth, "deep");
        graph.extend(constant("deep", &["sub.y"], false));
        let refusal = if depth <= 64 {
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sub.y",
            )
        } else {
            error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y")
        };
        assert_eq!(
            import(&document(graph)),
            refused_and_y_undriven(refusal),
            "depth {depth}"
        );
    }
}

/// The input side: the chain sits outside `sub`, under the root, and its bottom drives `sub.u`.
/// The walk climbs to the top to tell the driver is outside `sub`, one hop more than from
/// inside: within the bound (63) it is a dropped driver, past it `sub.u` is refused for its side.
#[test]
fn disabled_driver_deep_in_a_pruned_chain_outside_a_nested_input_is_refused_at_any_depth() {
    for depth in [3, 62, 63, 64, 200] {
        let mut graph = root(&["sub", "d0"], &[], &["y"]);
        graph.extend(composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]));
        graph.extend(constant("sub.src", &[], false));
        graph.push(real_in("sub.u", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        graph.extend(pruned_chain("d0", depth, "deep"));
        graph.extend(constant("deep", &["sub.u"], false));
        graph.push(real_out("y", &[], false));
        let refusal = if depth <= 63 {
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.u",
            )
        } else {
            error(DiagCode::MalformedDocument, TOO_DEEP, "sub.u")
        };
        assert_eq!(
            import(&document(graph)),
            refused_and_y_undriven(refusal),
            "depth {depth}"
        );
    }
}

/// A pruned node deep inside `sub` listing `sub.y` as its own output, with no connection at all:
/// within the bound it drove `sub.y`; past it its side cannot be derived.
#[test]
fn deep_pruned_node_listing_a_nested_output_is_refused_at_any_depth() {
    for depth in [64, 65] {
        let mut graph = sub_over_pruned_chain(depth, "deep");
        let mut lister = constant("deep", &[], false);
        lister[0]["S231:hasOutput"] = references(&["deep.y", "sub.y"]);
        graph.extend(lister);
        let refusal = if depth <= 64 {
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sub.y",
            )
        } else {
            error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y")
        };
        assert_eq!(
            import(&document(graph)),
            refused_and_y_undriven(refusal),
            "depth {depth}"
        );
    }
}

/// A disabled READER deep inside `sub`, wired from `sub.u`, which `u` drives: within the bound it
/// is dropped and the document loads; past it the reader's side, and so whether the relation is
/// output to input, cannot be derived, and `sub.u` is refused though it has a live driver.
#[test]
fn deep_disabled_reader_of_a_nested_input_is_refused_past_the_bound() {
    for depth in [3, 64, 65] {
        let mut graph = root(&["sub"], &["u"], &["y"]);
        graph.push(real_in("u", &["sub.u"], false));
        graph.extend(composite(
            "sub",
            &["sub.g", "sub.d0"],
            &["sub.u"],
            &["sub.y"],
        ));
        graph.push(real_in("sub.u", &["sub.g.u", "deep.u"], false));
        graph.extend(gain("sub.g", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        graph.extend(pruned_chain("sub.d0", depth, "deep"));
        graph.extend(gain("deep", &[], false));
        graph.push(real_out("y", &[], false));
        let expected = if depth <= 64 {
            Outcome::Loaded {
                connections: Vec::new(),
                external_inputs: vec![(id("sub.g"), id("u"))],
                boundary_inputs: vec![id("u")],
                boundary_outputs: vec![edge("y", "sub.g.y")],
                diagnostics: Vec::new(),
            }
        } else {
            Outcome::Refused(vec![error(DiagCode::MalformedDocument, TOO_DEEP, "sub.u")])
        };
        assert_eq!(import(&document(graph)), expected, "depth {depth}");
    }
}

/// `import`, asserting it took less than 30 seconds.
fn import_within_budget(graph: Vec<Value>) -> Outcome {
    let document = document(graph);
    let started = Instant::now();
    let outcome = import(&document);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
    outcome
}

/// 20,000 disabled blocks outside `sub`, each driving `sub.u`: one pass, and `sub.u` refused
/// once.
#[test]
fn many_disabled_drivers_of_one_nested_input_refuse_it_once() {
    let drivers: Vec<String> = (0..20_000).map(|index| format!("dis{index}")).collect();
    let mut children = vec!["sub"];
    children.extend(drivers.iter().map(String::as_str));
    let mut graph = root(&children, &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.push(real_in("sub.u", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    for driver in &drivers {
        graph.extend(constant(driver, &["sub.u"], true));
    }
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import_within_budget(graph),
        refused_and_y_undriven(error(
            DiagCode::InactiveConditionalNode,
            NESTED_INPUT_ONLY_DROPPED,
            "sub.u",
        ))
    );
}

/// A disabled driver of `sub.u` with a one-mebibyte `@id`, authored to 65,535 copies of `sub.u`:
/// classified edge by edge in time linear in the document, and `sub.u` refused once.
#[test]
fn long_disabled_driver_fanned_out_to_a_nested_input_is_refused_once() {
    let long = format!("dis{}", "x".repeat(1024 * 1024));
    let mut graph = root(&["sub", long.as_str()], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.push(real_in("sub.u", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    let mut disabled = constant(&long, &[], true);
    disabled[2]["S231:isConnectedTo"] =
        Value::Array(vec![reference("sub.u"); usize::from(u16::MAX)]);
    graph.extend(disabled);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import_within_budget(graph),
        refused_and_y_undriven(error(
            DiagCode::InactiveConditionalNode,
            NESTED_INPUT_ONLY_DROPPED,
            "sub.u",
        ))
    );
}

/// A disabled driver with a one-mebibyte `@id` at the bottom of 64, 65 and 200 pruned
/// composites, authored to 65,535 copies of `sub.y`: each walk stops at its bound, and `sub.y`
/// is refused once, for its dropped driver or for that driver's side.
#[test]
fn long_deep_disabled_driver_fanned_out_to_a_nested_output_is_refused_once() {
    let long = format!("deep{}", "x".repeat(1024 * 1024));
    for depth in [64, 65, 200] {
        let mut graph = sub_over_pruned_chain(depth, &long);
        let mut disabled = constant(&long, &[], false);
        disabled[2]["S231:isConnectedTo"] =
            Value::Array(vec![reference("sub.y"); usize::from(u16::MAX)]);
        graph.extend(disabled);
        let refusal = if depth <= 64 {
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sub.y",
            )
        } else {
            error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y")
        };
        assert_eq!(
            import_within_budget(graph),
            refused_and_y_undriven(refusal),
            "depth {depth}"
        );
    }
}
