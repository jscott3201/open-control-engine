//! A relation with a disabled output of the same nested composite: whose drivers inside it
//! count, disabled with it, a pruned block listing it, or a disabled boundary port; and which
//! disabled peers do not.

use super::*;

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

/// Probe n11 (delta review of GitHub #865): P1 with the disabled driver written on the disabled
/// output, `sub.yd → sub.src.y`, both ends disabled; the relation with `sub.u` from either end.
#[test]
fn feedback_from_a_disabled_output_whose_disabled_driver_it_names_is_refused() {
    for authored_on_output in [false, true] {
        let mut graph = root(&["sub"], &[], &["y"]);
        let mut nested = composite("sub", &["sub.src"], &["sub.u"], &["sub.y", "sub.yd"]);
        if authored_on_output {
            nested.push(real_in("sub.u", &["sub.y"], false));
            nested.push(real_out("sub.yd", &["sub.u", "sub.src.y"], true));
        } else {
            nested.push(real_in("sub.u", &["sub.y", "sub.yd"], false));
            nested.push(real_out("sub.yd", &["sub.src.y"], true));
        }
        nested.push(real_out("sub.y", &["y"], false));
        nested.extend(constant("sub.src", &[], true));
        graph.extend(nested);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            refused_at_u_and_y_undriven(),
            "relation authored on the output: {authored_on_output}"
        );
    }
}

/// Probe n10: the disabled driver of the disabled `sub.yd` is `sub`'s own disabled input
/// `sub.u2`, a boundary port and no pruned node: it counts.
#[test]
fn feedback_from_a_disabled_output_driven_by_a_disabled_input_of_its_composite_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite(
        "sub",
        &["sub.idle"],
        &["sub.u", "sub.u2"],
        &["sub.y", "sub.yd"],
    );
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_in("sub.u2", &["sub.yd"], true));
    nested.push(real_out("sub.yd", &["sub.u"], true));
    nested.push(real_out("sub.y", &["y"], false));
    nested.extend(constant("sub.idle", &[], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// Probe n19: the disabled driver of the disabled `sub.yd` is the disabled output `sub.inner.o`
/// of an active composite inside `sub`, another boundary port: it counts.
#[test]
fn feedback_from_a_disabled_output_driven_by_an_inner_composites_disabled_output_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.inner"], &["sub.u"], &["sub.y", "sub.yd"]);
    nested.extend(composite(
        "sub.inner",
        &["sub.inner.src"],
        &[],
        &["sub.inner.o"],
    ));
    nested.extend(constant("sub.inner.src", &["sub.inner.o"], false));
    nested.push(real_out("sub.inner.o", &["sub.yd"], true));
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.yd", &["sub.u"], true));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(import(&document(graph)), refused_at_u_and_y_undriven());
}

/// Probe n21: a disabled block OUTSIDE `sub` lists `sub.yd` as its own output. It is on the side
/// `sub.yd` drives, no inside driver, so the relation keeps today's outcome: `sub.u` never had a
/// driver, and `y` warns.
#[test]
fn disabled_output_listed_by_a_disabled_block_outside_keeps_todays_outcome() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    let mut nested = composite("sub", &["sub.idle"], &["sub.u"], &["sub.y", "sub.yd"]);
    nested.extend(constant("sub.idle", &[], false));
    nested.push(real_in("sub.u", &["sub.y"], false));
    nested.push(real_out("sub.yd", &["sub.u"], true));
    nested.push(real_out("sub.y", &["y"], false));
    graph.extend(nested);
    let mut lister = constant("dis", &[], true);
    lister[0]["S231:hasOutput"] = references(&["dis.y", "sub.yd"]);
    graph.extend(lister);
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
