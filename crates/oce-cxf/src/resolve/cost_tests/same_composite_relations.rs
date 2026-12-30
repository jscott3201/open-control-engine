//! The cost of the rule for relations of one nested composite on hostile fan-out: many relations,
//! one long IRI authored many times, many distinct listers and readers of one disabled output and
//! many distinct drivers, readers and listers of one disabled input, each walked to the bound, and
//! many claimants of one port: unrelated, nested in one chain past the bound, or one node listing
//! it many times.

use super::*;

/// 5,000 nested composites, each holding F1's feedback, are each refused once. The relation of the
/// driver inside each is oriented by four passes, each with at most one walk.
#[test]
fn many_exterior_feedbacks_are_each_refused_once() {
    assert_linear([1_250, 5_000].map(|count| {
        let names: Vec<String> = (0..count).map(|index| format!("s{index}")).collect();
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
        // The most measured is 6.5 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::new(count, 4), StepsPerItem(8));
        let Outcome::Refused(diagnostics) = outcome else {
            panic!("expected a refusal");
        };
        assert_eq!(diagnostics.len(), names.len());
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message == UNREADABLE)
        );
        cost
    }));
}

/// F1's feedback authored 65,535 times on a `sub.yd` with a one-mebibyte `@id`: each copy is
/// classified in work linear in the document, with no walk of its own, and `sub.u` is refused
/// once.
#[test]
fn long_feedback_output_authored_many_times_is_refused_once() {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("sub.yd{}", "x".repeat(padding));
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
        output["S231:isConnectedTo"] = Value::Array(vec![reference("sub.u"); fanout]);
        graph.push(output);
        graph.push(real_out("sub.y", &["y"], false));
        graph.push(real_out("y", &[], false));
        // The most measured is 27.0 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::FIXED, StepsPerItem(30));
        assert_eq!(outcome, refused_at_u_and_y_undriven());
        cost
    }));
}

/// A disabled driver with a one-mebibyte `@id` at the bottom of 200 pruned composites inside
/// `sub`, authored to 65,535 copies of the disabled `sub.yd`, which is related to `sub.u`: the
/// relation is walked once whatever its copies, the walk stops at its bound, and `sub.yd` is
/// refused once for the driver's side (issue #866).
#[test]
fn long_deep_driver_of_a_disabled_output_authored_many_times_is_refused_once() {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("deep{}", "x".repeat(padding));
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
        driver[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.yd"); fanout]);
        graph.extend(driver);
        graph.push(real_out("y", &[], false));
        // The most measured is 25.7 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::FIXED, StepsPerItem(30));
        assert_eq!(outcome, yd_too_deep_and_y_undriven());
        cost
    }));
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
    blocks: usize,
    related: bool,
    meet: impl Fn(&str, &mut [Value]),
) -> Vec<Value> {
    let names: Vec<String> = (0..blocks).map(|index| format!("n{index}")).collect();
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
/// disabled `sub.yd`, which is related to `sub.u`, as their own output: each lister is walked once
/// for its claim and once in each of the two passes that read the listers, every walk stops at its
/// bound, and `sub.yd` is refused once (issue #866).
#[test]
fn many_deep_listers_of_a_disabled_output_are_each_walked_to_the_bound_once_a_pass() {
    assert_linear([3_750, 15_000].map(|blocks| {
        let graph = disabled_output_beside_many_deep_blocks(blocks, true, |name, block| {
            let own = format!("{name}.y");
            block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.yd"]);
        });
        // The most measured is 17.8 steps an item and 75.1 reads of keys a lister.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(blocks, 3),
            Keys::new(blocks, 85),
            StepsPerItem(20),
        );
        assert_eq!(outcome, yd_too_deep_and_y_undriven());
        cost
    }));
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each list the active
/// `sub.y` as their own output: an active port keeps its composite's claim, so each lister is only
/// walked, once in each of the two passes that read the listers, and read there. Every walk stops
/// at its bound, and `sub.y` is refused once.
#[test]
fn many_deep_listers_of_an_active_output_are_each_walked_to_the_bound_once_a_pass() {
    assert_linear([3_750, 15_000].map(|blocks| {
        let graph = disabled_output_beside_many_deep_blocks(blocks, false, |name, block| {
            let own = format!("{name}.y");
            block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.y"]);
        });
        // The most measured is 11.8 steps an item and 2 reads of keys a lister.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(blocks, 2),
            Keys::new(blocks, 3),
            StepsPerItem(14),
        );
        assert_eq!(
            outcome,
            refused_and_y_undriven(error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y"))
        );
        cost
    }));
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each read the
/// disabled `sub.yd`, which is related to no input: each reader's walk stops at its bound, and
/// `sub.yd` is refused once (issue #866).
#[test]
fn many_deep_readers_of_a_disabled_output_are_each_walked_to_the_bound_once() {
    assert_linear([3_750, 15_000].map(|blocks| {
        let graph = disabled_output_beside_many_deep_blocks(blocks, false, |_, block| {
            block[2]["S231:isConnectedTo"] = references(&["sub.yd"]);
        });
        // The most measured is 9.6 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::new(blocks, 1), StepsPerItem(11));
        assert_eq!(outcome, yd_too_deep_and_y_undriven());
        cost
    }));
}

/// 15,000 distinct pruned blocks, under 201 pruned composites inside `sub`, each both list the
/// disabled `sub.yd`, related to `sub.u`, as their own output and read it: three walks as a lister
/// and one as a reader, so the cost is their sum, never their product, and `sub.yd` is refused
/// once (issue #866).
#[test]
fn many_deep_blocks_that_both_list_and_read_a_disabled_output_are_each_walked_once_a_pass() {
    assert_linear([3_750, 15_000].map(|blocks| {
        let graph = disabled_output_beside_many_deep_blocks(blocks, true, |name, block| {
            let own = format!("{name}.y");
            block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.yd"]);
            block[2]["S231:isConnectedTo"] = references(&["sub.yd"]);
        });
        // The most measured is 25.1 steps an item and 75.1 reads of keys a lister.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(blocks, 4),
            Keys::new(blocks, 85),
            StepsPerItem(28),
        );
        assert_eq!(outcome, yd_too_deep_and_y_undriven());
        cost
    }));
}

/// `sub`, with `sub.u → sub.y → y` and the disabled INPUT `sub.ud`, over a pruned chain 200
/// composites deep whose bottom composite holds 15,000 disabled gain blocks `n0`, `n1`, …; `meet`
/// joins each block, by name, to `sub.ud`.
fn disabled_input_beside_many_deep_blocks(
    blocks: usize,
    meet: impl Fn(&str, &mut [Value]),
) -> Vec<Value> {
    let names: Vec<String> = (0..blocks).map(|index| format!("n{index}")).collect();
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
    generic_port(&mut graph, "sub.ud");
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
/// disabled input `sub.ud`, read it, and list it as their own output: one walk as a driver, one as
/// a reader, and two as a lister, for its claim and for its side. The cost is their sum, and
/// `sub.ud` is refused once (issue #907).
#[test]
fn many_deep_drivers_readers_and_listers_of_a_disabled_input_are_each_walked_once_a_pass() {
    assert_linear([3_750, 15_000].map(|blocks| {
        let graph = disabled_input_beside_many_deep_blocks(blocks, |name, block| {
            let own = format!("{name}.y");
            block[0]["S231:hasOutput"] = references(&[own.as_str(), "sub.ud"]);
            block[2]["S231:isConnectedTo"] = references(&["sub.ud"]);
            block[3]["S231:isConnectedTo"] = references(&["sub.ud"]);
        });
        // The most measured is 26.3 steps an item and 74.1 reads of keys a lister.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(blocks, 4),
            Keys::new(blocks, 85),
            StepsPerItem(30),
        );
        assert_eq!(
            outcome,
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, TOO_DEEP, "sub.ud"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ])
        );
        cost
    }));
}

/// 20,000 distinct pruned blocks at the root each list `d1.y` as their own output beside `d1`,
/// inside `sub`, and `d1.y` drives `sub.u`, written 20,000 times: the claims are merged once
/// each, with at most two walks a claimant and none an edge, and `sub.u` is refused once (issue
/// #907).
#[test]
fn many_claimants_of_one_port_refuse_the_nested_port_it_meets_once() {
    assert_linear([5_000, 20_000].map(|count| {
        let names: Vec<String> = (0..count).map(|index| format!("c{index}")).collect();
        let mut children: Vec<&str> = names.iter().map(String::as_str).collect();
        children.push("sub");
        let mut graph = root(&children, &[], &["y"]);
        graph.extend(composite("sub", &["d1"], &["sub.u"], &["sub.y"]));
        graph.push(real_in("sub.u", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        let mut d1 = constant("d1", &[], true);
        d1[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.u"); count]);
        graph.extend(d1);
        for name in &names {
            let mut claimant = constant(name, &[], true);
            let own = format!("{name}.y");
            claimant[0]["S231:hasOutput"] = references(&[own.as_str(), "d1.y"]);
            graph.extend(claimant);
        }
        graph.push(real_out("y", &[], false));
        // The most measured is 4.1 steps an item and 8.1 reads of keys a claimant.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(count + 1, 2),
            Keys::new(count + 1, 10),
            StepsPerItem(5),
        );
        assert_eq!(
            outcome,
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, SHARED_PORT, "sub.u"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ])
        );
        cost
    }));
}

/// 10,000 distinct pruned blocks at the root each list `d1.y` as their own output, and `d1.y`
/// drives 10,000 distinct disabled inputs of `sub`: the claims are resolved once, not once a
/// relation, so the cost is their sum, never their product, and each input is refused once.
#[test]
fn many_claimants_of_a_port_in_many_relations_are_resolved_once() {
    assert_linear([2_500, 10_000].map(|count| {
        let claimants: Vec<String> = (0..count).map(|index| format!("c{index}")).collect();
        let inputs: Vec<String> = (0..count).map(|index| format!("sub.ud{index}")).collect();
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
        // The most measured is 3.8 steps an item and 8.1 reads of keys a claimant.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(count + 1, 2),
            Keys::new(count + 1, 10),
            StepsPerItem(5),
        );
        let Outcome::Refused(diagnostics) = outcome else {
            panic!("expected a refusal");
        };
        let shared = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message == SHARED_PORT)
            .count();
        assert_eq!(shared, inputs.len());
        assert_eq!(diagnostics.len(), inputs.len() + 1);
        cost
    }));
}

/// A chain of 64 pruned composites inside `sub` whose bottom block `deep` lists 1,500 outputs
/// `deep.p0`, `deep.p1`, …, every composite of the chain listing all of them too: 97,500
/// claims, each resolved with at most two walks of at most 65 hops. The claimants nest, so the
/// ports have a side, and `deep.p0 → sub.ud` loads with `y` warned.
#[test]
fn many_nested_claimants_of_many_ports_are_each_walked_at_most_twice() {
    // The document grows twelvefold, so that a pass reading one key for each pair of ports shows.
    assert_linear([125, 1_500].map(|count| {
        let ports: Vec<String> = (0..count).map(|index| format!("deep.p{index}")).collect();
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
        // The most measured is 34.8 steps an item and 144.5 reads of keys a claim.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(65 * count, 2),
            Keys::new(65 * count, 165),
            StepsPerItem(40),
        );
        assert_eq!(
            outcome,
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
        cost
    }));
}

/// `sub`, holding an idle block, with `sub.u → sub.y → y` and the disabled input `sub.ud`.
fn sub_with_disabled_input() -> Vec<Value> {
    let mut nodes = composite("sub", &["sub.idle"], &["sub.u", "sub.ud"], &["sub.y"]);
    nodes.push(real_in("sub.u", &["sub.y"], false));
    nodes.push(real_in("sub.ud", &[], true));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes.extend(constant("sub.idle", &[], false));
    nodes
}

/// A chain of 10,000 pruned composites `k0` ⊃ `k1` ⊃ … at the root, every one listing `leaf.y`,
/// the output of the block `leaf` at its bottom, which drives the disabled `sub.ud`: 10,001
/// claimants that all nest, each walked to the bound, so each does the most work a claimant can.
/// No claimant's walk meets every other within the bound, so the port's side cannot be derived
/// and `sub.ud` is refused once as past the bound, never as shared.
#[test]
fn many_claimants_nesting_in_one_chain_past_the_bound_are_each_walked_at_most_twice() {
    assert_linear([2_500, 10_000].map(|count| {
        let levels: Vec<String> = (0..count).map(|index| format!("k{index}")).collect();
        let mut graph = root(&["sub", "k0"], &[], &["y"]);
        graph.extend(sub_with_disabled_input());
        for (index, level) in levels.iter().enumerate() {
            let child = levels.get(index + 1).map_or("leaf", String::as_str);
            let mut nodes = composite(level, &[child], &[], &["leaf.y"]);
            if index == 0 {
                guard(&mut nodes[0]);
            }
            graph.extend(nodes);
        }
        graph.extend(constant("leaf", &["sub.ud"], false));
        graph.push(real_out("y", &[], false));
        // The most measured is 11.0 steps an item and 310.1 reads of keys a claimant.
        let (outcome, cost) = counted_claims(
            graph,
            Walks::new(count + 1, 2),
            Keys::new(count + 1, 350),
            StepsPerItem(13),
        );
        assert_eq!(
            outcome,
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, TOO_DEEP, "sub.ud"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ])
        );
        cost
    }));
}

/// `d1` and `d2`, pruned at the root, each list `d1.y` 100,000 times in `hasOutput`, and `d1.y`
/// drives the disabled `sub.ud`: the copies are one claim per node, the two claimants are
/// resolved once, and `sub.ud` is refused once as meeting a shared port.
#[test]
fn port_one_node_lists_many_times_is_claimed_once_per_node() {
    assert_linear([25_000, 100_000].map(|copies| {
        let mut graph = root(&["sub", "d1", "d2"], &[], &["y"]);
        graph.extend(sub_with_disabled_input());
        let mut first = constant("d1", &["sub.ud"], true);
        first[0]["S231:hasOutput"] = references(&vec!["d1.y"; copies]);
        graph.extend(first);
        let mut second = constant("d2", &[], true);
        let mut listed = vec!["d2.y"];
        listed.extend(vec!["d1.y"; copies]);
        second[0]["S231:hasOutput"] = references(&listed);
        graph.extend(second);
        graph.push(real_out("y", &[], false));
        // The most measured is 0.51 steps an item and 2.1 reads of keys a copy.
        let (outcome, cost) =
            counted_claims(graph, Walks::FIXED, Keys::new(copies, 3), StepsPerItem(1));
        assert_eq!(
            outcome,
            Outcome::Refused(vec![
                error(DiagCode::MalformedDocument, SHARED_PORT, "sub.ud"),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ])
        );
        // Two of the 8 texts read an item are lookups of a node by its `@id`, the most of any test
        // here: without their count it is 6.
        assert!(cost.counts.lookups >= 7 * cost.items, "{cost:?}");
        cost
    }));
}
