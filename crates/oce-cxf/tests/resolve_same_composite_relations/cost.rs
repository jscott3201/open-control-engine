//! The cost of the rule on hostile fan-out: many relations, one long IRI authored many times,
//! many distinct listers and readers of one disabled output and many distinct drivers, readers
//! and listers of one disabled input, each walked to the bound, and many claimants of one port.

use std::time::{Duration, Instant};

use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::shared_claims::SHARED_PORT;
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

/// `sub`, with `sub.u → sub.y → y` and the disabled INPUT `sub.ud`, over a pruned chain 200
/// composites deep whose bottom composite holds 15,000 disabled gain blocks `n0`, `n1`, …; `meet`
/// joins each block, by name, to `sub.ud`.
fn disabled_input_beside_many_deep_blocks(meet: impl Fn(&str, &mut [Value])) -> Vec<Value> {
    let names: Vec<String> = (0..15_000).map(|index| format!("n{index}")).collect();
    let children: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.d0"],
        &["sub.u", "sub.ud"],
        &["sub.y"],
    ));
    graph.push(real_in("sub.u", &["sub.y"], false));
    graph.push(real_in("sub.ud", &[], true));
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

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each drive the
/// disabled input `sub.ud`, read it, and list it as their own output: every driver, reader and
/// lister is walked to the bound once, so the cost is their sum, and `sub.ud` is refused once
/// (issue #907).
#[test]
fn many_deep_drivers_readers_and_listers_of_a_disabled_input_are_each_walked_once() {
    let graph = disabled_input_beside_many_deep_blocks(|name, block| {
        let own = format!("{name}.y");
        block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.ud"]);
        block[2]["S231:isConnectedTo"] = references(&["sub.ud"]);
        block[3]["S231:isConnectedTo"] = references(&["sub.ud"]);
    });
    assert_eq!(
        import_within_budget(graph),
        Outcome::Refused(vec![
            error(DiagCode::MalformedDocument, TOO_DEEP, "sub.ud"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// 20,000 distinct pruned blocks at the root each list `d1.y` as their own output beside `d1`,
/// inside `sub`, and `d1.y` drives `sub.u`, written 20,000 times: the claims are merged once
/// each, with no walk, and `sub.u` is refused once (issue #907).
#[test]
fn many_claimants_of_one_port_refuse_the_nested_port_it_meets_once() {
    let names: Vec<String> = (0..20_000).map(|index| format!("c{index}")).collect();
    let mut children: Vec<&str> = names.iter().map(String::as_str).collect();
    children.push("sub");
    let mut graph = root(&children, &[], &["y"]);
    graph.extend(composite("sub", &["d1"], &["sub.u"], &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    let mut d1 = constant("d1", &[], true);
    d1[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.u"); 20_000]);
    graph.extend(d1);
    for name in &names {
        let mut claimant = constant(name, &[], true);
        let own = format!("{name}.y");
        claimant[0]["S231:hasOutput"] = references(&[own.as_str(), "d1.y"]);
        graph.extend(claimant);
    }
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import_within_budget(graph),
        Outcome::Refused(vec![
            error(DiagCode::MalformedDocument, SHARED_PORT, "sub.u"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// 10,000 distinct pruned blocks at the root each list `d1.y` as their own output, and `d1.y`
/// drives 10,000 distinct disabled inputs of `sub`: the claims are resolved once, not once a
/// relation, so the cost is their sum, never their product, and each input is refused once.
#[test]
fn many_claimants_of_a_port_in_many_relations_are_resolved_once() {
    let claimants: Vec<String> = (0..10_000).map(|index| format!("c{index}")).collect();
    let inputs: Vec<String> = (0..10_000).map(|index| format!("sub.ud{index}")).collect();
    let input_refs: Vec<&str> = inputs.iter().map(String::as_str).collect();
    let mut children: Vec<&str> = claimants.iter().map(String::as_str).collect();
    children.push("sub");
    let mut graph = root(&children, &[], &["y"]);
    let mut sub_inputs = vec!["sub.u"];
    sub_inputs.extend_from_slice(&input_refs);
    graph.extend(composite("sub", &["d1"], &sub_inputs, &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.y"], false));
    for input in &input_refs {
        graph.push(real_in(input, &[], true));
    }
    graph.push(real_out("sub.y", &["y"], false));
    graph.extend(constant("d1", &input_refs, true));
    for name in &claimants {
        let mut claimant = constant(name, &[], true);
        let own = format!("{name}.y");
        claimant[0]["S231:hasOutput"] = references(&[own.as_str(), "d1.y"]);
        graph.extend(claimant);
    }
    graph.push(real_out("y", &[], false));
    let Outcome::Refused(diagnostics) = import_within_budget(graph) else {
        panic!("expected a refusal");
    };
    let shared = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message == SHARED_PORT)
        .count();
    assert_eq!(shared, inputs.len());
    assert_eq!(diagnostics.len(), inputs.len() + 1);
}

/// A chain of 64 pruned composites inside `sub` whose bottom block `deep` lists 2,000 outputs
/// `deep.p0`, `deep.p1`, …, every composite of the chain listing all of them too: 130,000
/// claims, each resolved with at most two walks of at most 65 hops. The claimants nest, so the
/// ports have a side, and `deep.p0 → sub.ud` loads with `y` warned.
#[test]
fn many_nested_claimants_of_many_ports_are_each_walked_at_most_twice() {
    let ports: Vec<String> = (0..2_000).map(|index| format!("deep.p{index}")).collect();
    let port_refs: Vec<&str> = ports.iter().map(String::as_str).collect();
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.d0"],
        &["sub.u", "sub.ud"],
        &["sub.y"],
    ));
    graph.push(real_in("sub.u", &["sub.y"], false));
    graph.push(real_in("sub.ud", &[], true));
    graph.push(real_out("sub.y", &["y"], false));
    let mut chain = pruned_chain("sub.d0", 64, "deep");
    for node in chain.iter_mut().step_by(2) {
        node["S231:hasOutput"] = references(&port_refs);
    }
    graph.extend(chain);
    let mut deep = constant("deep", &[], false);
    deep[0]["S231:hasOutput"] = references(&port_refs);
    graph.extend(deep);
    for (index, port) in port_refs.iter().enumerate() {
        let to: &[&str] = if index == 0 { &["sub.ud"] } else { &[] };
        graph.push(real_out(port, to, false));
    }
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import_within_budget(graph),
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
    );
}
