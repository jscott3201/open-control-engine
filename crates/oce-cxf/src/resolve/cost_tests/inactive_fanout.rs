//! The cost of a dropped connection on hostile fan-in, fan-out and depth: many disabled drivers of
//! one nested port, and one disabled node with a long IRI authored many times, at the root, inside
//! the composite and at the bottom of a pruned chain.

use super::*;

/// 20,000 disabled blocks outside `sub`, each driving `sub.u`, which is refused once. Each
/// relation is walked at most four times: to orient it, to compare its directions, for the dropped
/// driver and for the relations of `sub`.
#[test]
fn many_disabled_drivers_of_one_nested_input_refuse_it_once() {
    assert_linear([5_000, 20_000].map(|count| {
        let drivers: Vec<String> = (0..count).map(|index| format!("dis{index}")).collect();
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
        // The most measured is 6.7 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::new(count, 4), StepsPerItem(8));
        assert_eq!(
            outcome,
            refused_and_y_undriven(error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.u",
            ))
        );
        cost
    }));
}

/// A disabled driver of `sub.u` with a one-mebibyte `@id`, authored to 65,535 copies of `sub.u`:
/// classified edge by edge in work linear in the document, at most two walks an edge, and `sub.u`
/// refused once.
#[test]
fn long_disabled_driver_fanned_out_to_a_nested_input_is_refused_once() {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("dis{}", "x".repeat(padding));
        let mut graph = root(&["sub", long.as_str()], &[], &["y"]);
        graph.extend(composite("sub", &["sub.src"], &["sub.u"], &["sub.y"]));
        graph.extend(constant("sub.src", &[], false));
        graph.push(real_in("sub.u", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        let mut disabled = constant(&long, &[], true);
        disabled[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.u"); fanout]);
        graph.extend(disabled);
        graph.push(real_out("y", &[], false));
        // The most measured is 35.0 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::new(fanout, 2), StepsPerItem(40));
        assert_eq!(
            outcome,
            refused_and_y_undriven(error(
                DiagCode::InactiveConditionalNode,
                NESTED_INPUT_ONLY_DROPPED,
                "sub.u",
            ))
        );
        cost
    }));
}

/// A disabled driver with a one-mebibyte `@id` at the bottom of `depth` pruned composites, authored
/// to 65,535 copies of `sub.y`: at most two walks an edge, each stopping at its bound, and `sub.y`
/// is refused once, as `refusal` says. One test a depth, since each hop of each walk is taken.
fn assert_deep_driver_refused_once(depth: usize, refusal: &Diagnostic) {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("deep{}", "x".repeat(padding));
        let mut graph = sub_over_pruned_chain(depth, &long);
        let mut disabled = constant(&long, &[], false);
        disabled[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.y"); fanout]);
        graph.extend(disabled);
        // The most measured is 160.2 steps an item, the hops of two walks an edge for the most part.
        let (outcome, cost) = counted_import(graph, Walks::new(fanout, 2), StepsPerItem(180));
        assert_eq!(outcome, refused_and_y_undriven(refusal.clone()));
        cost
    }));
}

/// Under 64 pruned composites the walk reaches `sub`: the port is refused for its dropped driver.
#[test]
fn long_deep_disabled_driver_fanned_out_to_a_nested_output_is_refused_once() {
    let refusal = error(
        DiagCode::InactiveConditionalNode,
        NESTED_OUTPUT_ONLY_DROPPED,
        "sub.y",
    );
    assert_deep_driver_refused_once(64, &refusal);
}

/// Under 65 the walk stops one hop short: the port is refused for the driver's side.
#[test]
fn long_disabled_driver_one_level_past_the_bound_of_the_walk_is_refused_once() {
    let refusal = error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y");
    assert_deep_driver_refused_once(65, &refusal);
}

/// Under 200 the walk stops at the same hop, so the depth adds no work an edge.
#[test]
fn long_disabled_driver_far_past_the_bound_of_the_walk_is_refused_once() {
    let refusal = error(DiagCode::MalformedDocument, TOO_DEEP, "sub.y");
    assert_deep_driver_refused_once(200, &refusal);
}

/// A disabled driver of `sub.y` with a one-mebibyte `@id`, authored to 65,535 copies of
/// `sub.y`: anchored, dropped and checked edge by edge in work linear in the document, at most two
/// walks an edge, and the output refused once.
#[test]
fn long_disabled_interior_driver_fanned_out_to_a_nested_output_is_refused_once() {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("sub.dis{}", "x".repeat(padding));
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(composite("sub", &[long.as_str()], &[], &["sub.y"]));
        let mut disabled = constant(&long, &[], true);
        disabled[2]["S231:isConnectedTo"] = Value::Array(vec![reference("sub.y"); fanout]);
        graph.extend(disabled);
        graph.push(real_out("sub.y", &["y"], false));
        graph.push(real_out("y", &[], false));
        // The most measured is 33.0 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::new(fanout, 2), StepsPerItem(40));
        assert_eq!(
            outcome,
            refused_and_y_undriven(error(
                DiagCode::InactiveConditionalNode,
                NESTED_OUTPUT_ONLY_DROPPED,
                "sub.y"
            ))
        );
        cost
    }));
}

/// A disabled source with a one-mebibyte `@id`, authored to 65,535 copies of one missing
/// target: dropped edge by edge in work linear in the document and with no walk, the target
/// reported once.
#[test]
fn long_disabled_source_fanned_out_to_a_missing_target_reports_it_once() {
    assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
        let long = format!("dis{}", "x".repeat(padding));
        let mut graph = root(&["src", long.as_str(), "g"], &[], &["y"]);
        graph.extend(constant("src", &["g.u"], false));
        let mut disabled = constant(&long, &[], true);
        disabled[2]["S231:isConnectedTo"] = Value::Array(vec![reference("typo.u"); fanout]);
        graph.extend(disabled);
        graph.extend(gain("g", &["y"], false));
        graph.push(real_out("y", &[], false));
        // The most measured is 30.0 steps an item.
        let (outcome, cost) = counted_import(graph, Walks::FIXED, StepsPerItem(35));
        assert_eq!(
            outcome,
            Outcome::Refused(vec![error(
                DiagCode::UnresolvedReference,
                "connection target not found",
                "typo.u",
            )])
        );
        cost
    }));
}
