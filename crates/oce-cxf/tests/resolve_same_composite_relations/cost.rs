//! The cost of the rule on hostile fan-out: many relations, one long IRI authored many times,
//! and many distinct listers and readers of one disabled output, each walked to the bound.

use std::time::{Duration, Instant};

use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::*;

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

/// 5,000 nested composites, each holding F1's feedback: each refused once, in one pass.
#[test]
fn many_exterior_feedbacks_are_each_refused_once() {
    let names: Vec<String> = (0..5_000).map(|index| format!("s{index}")).collect();
    let children: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut graph = root(&children, &[], &[]);
    for name in &names {
        let [src, u, y, yd] = ["src", "u", "y", "yd"].map(|member| format!("{name}.{member}"));
        graph.extend(composite(
            name,
            &[src.as_str()],
            &[u.as_str()],
            &[y.as_str(), yd.as_str()],
        ));
        graph.extend(constant(&src, &[yd.as_str()], false));
        graph.push(real_in(&u, &[y.as_str()], false));
        graph.push(real_out(&yd, &[u.as_str()], false));
        graph.push(real_out(&y, &[], false));
    }
    let Outcome::Refused(diagnostics) = import_within_budget(graph) else {
        panic!("expected a refusal");
    };
    assert_eq!(diagnostics.len(), names.len());
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message == UNREADABLE)
    );
}

/// F1's feedback authored 65,535 times on a `sub.yd` with a one-mebibyte `@id`: each copy is
/// classified once, in time linear in the document, and `sub.u` is refused once.
#[test]
fn long_feedback_output_authored_many_times_is_refused_once() {
    let long = format!("sub.yd{}", "x".repeat(1024 * 1024));
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.src"],
        &["sub.u"],
        &["sub.y", long.as_str()],
    ));
    graph.extend(constant("sub.src", &[long.as_str()], false));
    graph.push(real_in("sub.u", &["sub.y"], false));
    let mut output = real_out(&long, &[], false);
    output["S231:isConnectedTo"] = Value::Array(vec![reference("sub.u"); usize::from(u16::MAX)]);
    graph.push(output);
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(import_within_budget(graph), refused_at_u_and_y_undriven());
}

/// A disabled driver with a one-mebibyte `@id` at the bottom of 200 pruned composites inside
/// `sub`, authored to 65,535 copies of the disabled `sub.yd`, which is related to `sub.u`: the
/// relation is walked once, the walk stops at its bound, and `sub.yd` is refused once for the
/// driver's side (issue #866).
#[test]
fn long_deep_driver_of_a_disabled_output_authored_many_times_is_refused_once() {
    let long = format!("deep{}", "x".repeat(1024 * 1024));
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(sub_relating(
        &["sub.d0"],
        &["sub.y", "sub.yd"],
        "sub.yd",
        true,
        true,
    ));
    graph.extend(pruned_chain("sub.d0", 200, &long));
    let mut driver = constant(&long, &[], false);
    driver[2]["S231:isConnectedTo"] =
        Value::Array(vec![reference("sub.yd"); usize::from(u16::MAX)]);
    graph.extend(driver);
    graph.push(real_out("y", &[], false));
    assert_eq!(import_within_budget(graph), yd_too_deep_and_y_undriven());
}

/// `sub.yd` refused once for a side past the walk's bound, beside the undriven warning of `y`.
fn yd_too_deep_and_y_undriven() -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, TOO_DEEP, "sub.yd"),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// `sub`, with `sub.u → sub.y → y` and the disabled output `sub.yd`, related to `sub.u` when
/// `related`, over a pruned chain 200 composites deep whose bottom composite holds 15,000
/// disabled gain blocks `n0`, `n1`, … (four nodes each, so the document stays within the
/// reader's 65,536 nodes); `meet` joins each block, by name, to `sub.yd`.
fn disabled_output_beside_many_deep_blocks(
    related: bool,
    meet: impl Fn(&str, &mut [Value]),
) -> Vec<Value> {
    let names: Vec<String> = (0..15_000).map(|index| format!("n{index}")).collect();
    let children: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.d0"],
        &["sub.u"],
        &["sub.y", "sub.yd"],
    ));
    let u_to: &[&str] = if related {
        &["sub.y", "sub.yd"]
    } else {
        &["sub.y"]
    };
    graph.push(real_in("sub.u", u_to, false));
    graph.push(real_out("sub.yd", &[], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.extend(pruned_chain("sub.d0", 200, "bottom"));
    graph.extend(composite("bottom", &children, &[], &[]));
    for name in &names {
        let mut block = gain(name, &[], false);
        meet(name, block.as_mut_slice());
        graph.extend(block);
    }
    graph.push(real_out("y", &[], false));
    graph
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each list the
/// disabled `sub.yd`, which is related to `sub.u`, as their own output: each lister's walk stops
/// at its bound, and `sub.yd` is refused once (issue #866).
#[test]
fn many_deep_listers_of_a_disabled_output_are_each_walked_to_the_bound_once() {
    let graph = disabled_output_beside_many_deep_blocks(true, |name, block| {
        let own = format!("{name}.y");
        block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.yd"]);
    });
    assert_eq!(import_within_budget(graph), yd_too_deep_and_y_undriven());
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each read the
/// disabled `sub.yd`, which is related to no input: each reader's walk stops at its bound, and
/// `sub.yd` is refused once (issue #866).
#[test]
fn many_deep_readers_of_a_disabled_output_are_each_walked_to_the_bound_once() {
    let graph = disabled_output_beside_many_deep_blocks(false, |_, block| {
        block[2]["S231:isConnectedTo"] = references(&["sub.yd"]);
    });
    assert_eq!(import_within_budget(graph), yd_too_deep_and_y_undriven());
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each both list the
/// disabled `sub.yd`, related to `sub.u`, as their own output and read it: every lister and
/// every reader is walked to the bound once, so the cost is their sum, never their product, and
/// `sub.yd` is refused once (issue #866).
#[test]
fn many_deep_blocks_that_both_list_and_read_a_disabled_output_are_each_walked_once() {
    let graph = disabled_output_beside_many_deep_blocks(true, |name, block| {
        let own = format!("{name}.y");
        block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.yd"]);
        block[2]["S231:isConnectedTo"] = references(&["sub.yd"]);
    });
    assert_eq!(import_within_budget(graph), yd_too_deep_and_y_undriven());
}
