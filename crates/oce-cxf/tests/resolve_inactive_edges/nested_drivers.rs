//! Dropped connections at a nested composite's boundary (issue #849, owner ruling of
//! 2026-12-01), one test per shape of the second review of GitHub #833 (N1, N1o, N2, N3, N7d,
//! N11 and their controls).
//!
//! - An active nested output whose every interior driver was dropped is refused with
//!   `inactive-conditional-node`, the output as subject; one live driver is enough, and one
//!   that never had a driver still only leaves the root output it feeds undriven.
//! - A legal relation with a disabled end loads whichever end authors it.
//! - A port inactive nodes declare both an input and an output is refused where an edge names it.

use super::*;

const ONLY_DROPPED: &str = "declared boundary output is driven only by inactive conditional nodes";
const NESTED_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";
const UNDRIVEN_OUTPUT: &str = "declared boundary output has no internal driver";
const UNREAD: &str = "declared boundary input is read by no connection";
const NO_DIRECTION: &str = "inactive conditional port is declared both an input and an output, so \
                            a connection to it has no direction";

/// The refusal of the nested output `port`, beside the undriven warning of the root output `y`
/// it fed.
fn nested_output_refused_and_y_undriven(port: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::InactiveConditionalNode, NESTED_ONLY_DROPPED, port),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe N2: `sub.dis.y → sub.y → y`, the only interior driver disabled. Before #849 `y` only
/// warned as undriven.
#[test]
fn nested_output_whose_only_interior_driver_is_disabled_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.y")
    );
}

/// The same relation authored on the nested output (`sub.y → [sub.dis.y, y]`) is the same
/// relation, and refused the same way.
#[test]
fn nested_output_authoring_its_only_disabled_driver_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.dis", &[], true));
    graph.push(real_out("sub.y", &["sub.dis.y", "y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.y")
    );
}

/// The shape #833 pinned: `sub` also holds the gain its input feeds, and `sub.y`'s only driver,
/// a disabled block guarded by `sub`'s own parameter, is inside it.
#[test]
fn nested_output_driven_only_by_a_disabled_inner_block_is_refused() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    let mut nested = sub(false, false, &["y"]);
    nested[0]["S231:containsBlock"] = references(&["sub.gain", "sub.dis"]);
    let gain_output = nested.len() - 1;
    nested[gain_output]
        .as_object_mut()
        .expect("sub.gain.y")
        .remove("S231:isConnectedTo");
    let mut disabled = constant("sub.dis", &["sub.y"], false);
    guard(&mut disabled[0]);
    nested.extend(disabled);
    graph.extend(nested);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.y")
    );
}

/// Probe N3: two levels deep, `sub.inner.dis.y → sub.inner.y → sub.y → y`. The innermost output
/// is the one whose every interior driver was dropped; `sub.y`'s driver `sub.inner.y` is active.
#[test]
fn nested_output_two_levels_deep_is_refused_where_its_driver_was_dropped() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.inner"], &[], &["sub.y"]));
    graph.extend(composite(
        "sub.inner",
        &["sub.inner.dis"],
        &[],
        &["sub.inner.y"],
    ));
    graph.extend(constant("sub.inner.dis", &["sub.inner.y"], true));
    graph.push(real_out("sub.inner.y", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.inner.y")
    );
}

/// Probe N7d: `sub` lists its disabled child's port `sub.dis.y` as its own output, which keeps
/// the port active; the disabled child was its driver.
#[test]
fn nested_composite_listing_its_disabled_childs_port_as_its_output_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.dis"], &[], &["sub.dis.y"]));
    graph.extend(constant("sub.dis", &["y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.dis.y")
    );
}

/// The same output listing also driven by a live block inside `sub` keeps that driver.
#[test]
fn nested_composite_listing_a_disabled_childs_port_with_a_live_driver_loads() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.src", "sub.dis"],
        &[],
        &["sub.dis.y"],
    ));
    graph.extend(constant("sub.src", &["sub.dis.y"], false));
    graph.extend(constant("sub.dis", &["y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(Vec::new(), "sub.src.y")
    );
}

/// Probe N4: one live and one disabled interior driver of a nested output load with the live
/// one driving `y`.
#[test]
fn nested_output_with_a_live_and_a_disabled_interior_driver_keeps_the_live_one() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(constant("sub.dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(Vec::new(), "sub.src.y")
    );
}

/// Probe N2b: a nested output that never had a driver is not refused; the root output it feeds
/// warns as before.
#[test]
fn nested_output_with_no_driver_at_all_leaves_the_root_output_warning() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.push(real_out("sub.y", &["y"], false));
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

/// Probe N2c: the same nested output feeding a block input: refused, and the input it left
/// undriven too.
#[test]
fn nested_output_with_only_a_disabled_driver_feeding_a_block_input_is_refused() {
    let mut graph = root(&["sub", "g"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["g.u"], false));
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "g.u"),
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_ONLY_DROPPED,
                "sub.y"
            ),
        ])
    );
}

/// A nested output whose only driver was dropped is refused even when nothing reads it: the
/// rule is the composite's own balance, not the root's.
#[test]
fn nested_output_read_by_nothing_whose_driver_was_dropped_is_refused() {
    let mut graph = root(&["sub", "src"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &[], false));
    graph.extend(constant("src", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            NESTED_ONLY_DROPPED,
            "sub.y"
        )])
    );
}

/// The composite's own disabled input passed straight through to its output was that output's
/// only driver: the output is refused, and the root input that fed only the disabled input warns.
#[test]
fn nested_output_fed_only_by_its_composites_disabled_input_is_refused() {
    let mut graph = root(&["sub"], &["u"], &["y"]);
    graph.push(real_in("u", &["sub.u"], false));
    graph.extend(composite("sub", &["sub.g"], &["sub.u"], &["sub.y"]));
    graph.push(real_in("sub.u", &["sub.y"], true));
    graph.extend(gain("sub.g", &[], false));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::SingleAssignment, UNDRIVEN, "sub.g.u"),
            error(
                DiagCode::InactiveConditionalNode,
                NESTED_ONLY_DROPPED,
                "sub.y"
            ),
            warning(DiagCode::UnusedBoundaryInput, UNREAD, "u"),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// A disabled block OUTSIDE `sub` wired to `sub.y`, which nothing inside drives, is no interior
/// driver of it: the relation is refused for its directions alone, without a subject, and
/// `sub.y`, which never had an interior driver, is not refused.
#[test]
fn disabled_driver_outside_a_nested_output_is_no_interior_driver() {
    let mut graph = root(&["sub", "dis"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    graph.extend(constant("dis", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            Diagnostic::error(
                DiagCode::DirectionMismatch,
                "connection to an inactive conditional node is not output→input",
            ),
            warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
        ])
    );
}

/// A disabled nested output itself is the root rule's: `y`, whose only connection was dropped,
/// is refused, and nothing is said of the disabled port.
#[test]
fn disabled_nested_output_is_left_to_the_root_output_rule() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.push(real_out("sub.y", &["y"], true));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y"
        )])
    );
}

/// Probe N1 (pinned as refused by GitHub #833): `sub.y`, live through `sub.src.y`, also lists
/// its own disabled interior driver `sub.dis.y`. The relation is legal and anchored on
/// `sub.dis.y`, so it loads with `y` driven by `sub.src.y`, as its forward spelling does.
#[test]
fn nested_output_listing_its_disabled_interior_driver_loads() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(constant("sub.dis", &[], true));
    graph.push(real_out("sub.y", &["sub.dis.y", "y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(Vec::new(), "sub.src.y")
    );
}

/// Probe N1o (pinned as refused by GitHub #833): `sub.u`, fed by `u`, also lists `dis.y`, the
/// output of a disabled block outside `sub`, a second driver. It loads, as the relation authored
/// on `dis.y` does.
#[test]
fn nested_input_listing_a_disabled_outside_output_loads_from_either_end() {
    for authored_on_disabled in [false, true] {
        let mut graph = root(&["sub", "dis"], &["u"], &["y"]);
        graph.push(real_in("u", &["sub.u"], false));
        graph.extend(composite("sub", &["sub.g"], &["sub.u"], &["sub.y"]));
        let mut disabled = constant("dis", &[], true);
        if authored_on_disabled {
            graph.push(real_in("sub.u", &["sub.g.u"], false));
            disabled[2] = wired(disabled[2].take(), &["sub.u"]);
        } else {
            graph.push(real_in("sub.u", &["sub.g.u", "dis.y"], false));
        }
        graph.extend(gain("sub.g", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        graph.extend(disabled);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Loaded {
                connections: Vec::new(),
                external_inputs: vec![(id("sub.g"), id("u"))],
                boundary_inputs: vec![id("u")],
                boundary_outputs: vec![edge("y", "sub.g.y")],
                diagnostics: Vec::new(),
            },
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// Probe P21 (deep review of GitHub #853): a disabled block INSIDE `sub` whose output is wired to
/// `sub`'s own input `sub.u`, which `u` drives from outside. The disabled output faces `sub.u`'s
/// interior side, which `sub.u` drives, so two drivers meet: the relation is no disabled driver of
/// `sub.u` and is not anchored on its disabled end. Authored on `sub.u` it is expanded onto `u`
/// and refused by Step 9 naming `u`; authored on the disabled output it is refused by lowering,
/// without a subject.
#[test]
fn interior_disabled_output_wired_to_its_composites_input_is_refused_from_either_end() {
    for authored_on_disabled in [false, true] {
        let mut graph = root(&["sub"], &["u"], &["y"]);
        graph.push(real_in("u", &["sub.u"], false));
        graph.extend(composite(
            "sub",
            &["sub.g", "sub.dis"],
            &["sub.u"],
            &["sub.y"],
        ));
        let mut disabled = constant("sub.dis", &[], true);
        if authored_on_disabled {
            graph.push(real_in("sub.u", &["sub.g.u"], false));
            disabled[2] = wired(disabled[2].take(), &["sub.u"]);
        } else {
            graph.push(real_in("sub.u", &["sub.g.u", "sub.dis.y"], false));
        }
        graph.extend(gain("sub.g", &["sub.y"], false));
        graph.push(real_out("sub.y", &["y"], false));
        graph.extend(disabled);
        graph.push(real_out("y", &[], false));
        let refusal = if authored_on_disabled {
            Diagnostic::error(
                DiagCode::DirectionMismatch,
                "connection to an inactive conditional node is not output→input",
            )
        } else {
            error(
                DiagCode::DirectionMismatch,
                "connection to an inactive conditional node is not output→input",
                "u",
            )
        };
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![refusal]),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// Probe P22 (deep review of GitHub #853): a disabled block inside `sub` lists `sub.y` among its
/// own INPUTS. It read `sub.y`; it never drove it, so `sub.y`, which nothing drives, is a nested
/// output that never had a driver: not refused, and `y` warns as an undriven output.
#[test]
fn disabled_reader_listing_a_nested_output_as_its_input_is_no_dropped_driver() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.src", "sub.dis"], &[], &["sub.y"]));
    graph.extend(constant("sub.src", &[], false));
    let mut reader = gain("sub.dis", &[], true);
    reader[0]["S231:hasInput"] = references(&["sub.dis.u", "sub.y"]);
    graph.extend(reader);
    graph.push(real_out("sub.y", &["y"], false));
    generic_port(&mut graph, "sub.y");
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

/// The relation anchored on its disabled end is still held to the types of its two ends, from
/// either end: a Boolean disabled driver of a Real nested output.
#[test]
fn disabled_interior_driver_of_another_type_is_a_type_mismatch_from_either_end() {
    for authored_on_disabled in [false, true] {
        let mut graph = root(&["sub"], &[], &["y"]);
        graph.extend(composite("sub", &["sub.src", "sub.dis"], &[], &["sub.y"]));
        graph.extend(constant("sub.src", &["sub.y"], false));
        let mut disabled = constant("sub.dis", &[], true);
        disabled[2]["@type"] = json!("S231:BooleanOutput");
        disabled[2]["S231:isOfDataType"] = json!({ "@id": "S231:Boolean" });
        if authored_on_disabled {
            disabled[2] = wired(disabled[2].take(), &["sub.y"]);
            graph.push(real_out("sub.y", &["y"], false));
        } else {
            graph.push(real_out("sub.y", &["sub.dis.y", "y"], false));
        }
        graph.extend(disabled);
        graph.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(graph)),
            Outcome::Refused(vec![error(
                DiagCode::TypeMismatch,
                "connected types differ: Boolean → Real",
                "sub.y",
            )]),
            "authored on the disabled output: {authored_on_disabled}"
        );
    }
}

/// Probe N11: a second disabled node lists `dis.y` as an input, so the inactive nodes'
/// declarations give it two directions, and `src.y → dis.y`, two outputs, loaded. The port is
/// refused.
#[test]
fn port_declared_both_ways_by_disabled_nodes_is_refused_where_an_edge_names_it() {
    let mut graph = root(&["src", "dis", "dis2", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u", "dis.y"], false));
    graph.extend(constant("dis", &[], true));
    let mut second = gain("dis2", &[], true);
    second[0]["S231:hasInput"] = references(&["dis2.u", "dis.y"]);
    generic_port(&mut graph, "dis.y");
    graph.extend(second);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            NO_DIRECTION,
            "dis.y"
        )])
    );
}

/// Probe N10: one disabled block lists `dis.y` as both an input and an output, and `dis.y` was
/// `y`'s only driver: the port is refused, and so is `y`.
#[test]
fn port_one_disabled_block_declares_both_ways_is_refused() {
    let mut graph = root(&["dis"], &[], &["y"]);
    let mut disabled = constant("dis", &["y"], true);
    disabled[0]["S231:hasInput"] = references(&["dis.y"]);
    graph.extend(disabled);
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![
            error(DiagCode::DirectionMismatch, NO_DIRECTION, "dis.y"),
            error(DiagCode::InactiveConditionalNode, ONLY_DROPPED, "y"),
        ])
    );
}

/// A port declared both ways that no edge names is not refused: nothing it joins is masked.
#[test]
fn port_declared_both_ways_that_no_edge_names_loads() {
    let mut graph = root(&["src", "dis", "dis2", "g"], &[], &["y"]);
    graph.extend(constant("src", &["g.u"], false));
    graph.extend(constant("dis", &[], true));
    let mut second = gain("dis2", &[], true);
    second[0]["S231:hasInput"] = references(&["dis2.u", "dis.y"]);
    generic_port(&mut graph, "dis.y");
    graph.extend(second);
    graph.extend(gain("g", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        clean_load(vec![edge("src.y", "g.u")], "g.y")
    );
}

/// At a nested boundary too: `sub.y` listing a port two disabled nodes inside `sub` declare both
/// ways is refused for that port, though no flat direction reaches Step 9.
#[test]
fn port_declared_both_ways_at_a_nested_boundary_is_refused() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite(
        "sub",
        &["sub.src", "sub.dis", "sub.dis2"],
        &[],
        &["sub.y"],
    ));
    graph.extend(constant("sub.src", &["sub.y"], false));
    graph.extend(constant("sub.dis", &[], true));
    let mut second = gain("sub.dis2", &[], true);
    second[0]["S231:hasInput"] = references(&["sub.dis2.u", "sub.dis.y"]);
    generic_port(&mut graph, "sub.dis.y");
    graph.extend(second);
    graph.push(real_out("sub.y", &["sub.dis.y", "y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        Outcome::Refused(vec![error(
            DiagCode::DirectionMismatch,
            NO_DIRECTION,
            "sub.dis.y"
        )])
    );
}

/// Probe H6 at the deepest nesting that loads (63 composites under the root): the innermost
/// output, whose only driver is disabled, is refused, and every output above it, driven by the
/// one below, is not.
#[test]
fn nested_output_at_the_deepest_nesting_is_refused_where_its_driver_was_dropped() {
    let depth = 63;
    let mut graph = root(&["n0"], &[], &["y"]);
    let mut name = String::from("n0");
    let mut fed = String::from("y");
    for level in 0..depth {
        let innermost = level + 1 == depth;
        let child = if innermost {
            format!("{name}.dis")
        } else {
            format!("{name}.n{}", level + 1)
        };
        let output = format!("{name}.y");
        graph.extend(composite(&name, &[child.as_str()], &[], &[output.as_str()]));
        graph.push(real_out(&output, &[fed.as_str()], false));
        if innermost {
            graph.extend(constant(&child, &[output.as_str()], true));
        }
        fed = output;
        name = child;
    }
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven(&fed)
    );
}

/// A disabled driver of `sub.y` with a one-mebibyte `@id`, authored to 65,535 copies of
/// `sub.y`: anchored, dropped and checked edge by edge in time linear in the document, and the
/// output refused once.
#[test]
fn long_disabled_interior_driver_fanned_out_to_a_nested_output_is_refused_once() {
    let long = format!("sub.dis{}", "x".repeat(1024 * 1024));
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &[long.as_str()], &[], &["sub.y"]));
    let mut disabled = constant(&long, &[], true);
    disabled[2]["S231:isConnectedTo"] =
        Value::Array(vec![reference("sub.y"); usize::from(u16::MAX)]);
    graph.extend(disabled);
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    let started = std::time::Instant::now();
    let outcome = import(&document(graph));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(outcome, nested_output_refused_and_y_undriven("sub.y"));
}

/// Probe L2 (deep review of GitHub #860): `sub.y` is both listed as an output by the pruned
/// child `sub.d1` and driven by the disabled child `sub.d2`. Two dropped drivers of one port are
/// one refusal.
#[test]
fn nested_output_listed_and_driven_by_disabled_children_is_refused_once() {
    let mut graph = root(&["sub"], &[], &["y"]);
    graph.extend(composite("sub", &["sub.d1", "sub.d2"], &[], &["sub.y"]));
    let mut lister = constant("sub.d1", &[], true);
    lister[0]["S231:hasOutput"] = references(&["sub.d1.y", "sub.y"]);
    graph.extend(lister);
    graph.extend(constant("sub.d2", &["sub.y"], true));
    graph.push(real_out("sub.y", &["y"], false));
    graph.push(real_out("y", &[], false));
    assert_eq!(
        import(&document(graph)),
        nested_output_refused_and_y_undriven("sub.y")
    );
}
