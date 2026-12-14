//! A port that two or more pruned nodes claim, where it meets a nested boundary port (issue #907;
//! owner ruling of 2026-12-04).
//!
//! The walk through pruned containers tells which side of a nested composite an inactive port
//! sits on from the one pruned node that claims it. Where two distinct pruned nodes list one
//! port in `hasOutput`, it has no owner to start from, and every pass skipped it: a document
//! every reading refuses loaded (the deep review of GitHub #905). Such a port has no side, and
//! where it meets a nested boundary port, active or disabled, that port is refused as
//! `malformed-document` under the `composite/shared-inactive-port` tag. Where it meets none, it
//! keeps today's outcome. Claims that also disagree on direction stay with the refusal of issue
//! #849 where the relation's other end is active.
//!
//! In each probe the disabled `d1` sits inside the composite `sub` (at the root where it drives
//! `sub.u` from the side an input is driven from) and the disabled `d2` (and `d3`) at the root.
//! Each test asserts every diagnostic and, for a document that loads, the surviving edges and
//! boundary IO.

use super::*;

pub(crate) const SHARED_PORT: &str = "composite/shared-inactive-port: the side of an inactive \
                                      conditional port connected to this nested composite port \
                                      cannot be derived: more than one inactive node lists it \
                                      in hasInput or hasOutput";
const NESTED_OUTPUT_ONLY_DROPPED: &str =
    "nested composite output is driven only by inactive conditional nodes";
pub(crate) const NOT_OUTPUT_TO_INPUT: &str =
    "connection to an inactive conditional node is not output→input";
const NO_DIRECTION: &str = "inactive conditional port is declared both an input and an output, so \
                            a connection to it has no direction";

/// Where `d1.y` meets `sub`, one row of the issue's table.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// `d1.y → sub.yd`, `sub.yd` disabled and related to the active `sub.u`.
    DisabledOutputBesideInput,
    /// `d1.y → sub.yd`, `sub.yd` active and driving the root output `y2`.
    ActiveOutput,
    /// `d1.y → sub.u`, `sub.u` active, `d1` at the root, the side `sub.u` is driven from.
    ActiveInput,
    /// `d1.y → sub.u`, `sub.u` active, `d1` inside `sub`: two sources joined.
    ActiveInputFromInside,
}

/// Which pruned nodes claim `d1.y`, besides `d1` itself.
#[derive(Clone, Copy, Debug)]
enum Claims {
    /// `d1` alone: the control.
    One,
    /// `d1` lists `d1.y` twice: still one claimant.
    OneTwice,
    /// `d2` lists it in `hasOutput` too.
    Two,
    /// `d2` and `d3` list it in `hasOutput` too.
    Three,
    /// `d2` lists it in `hasInput`: the claims also disagree on its direction.
    TwoDisagreeing,
}

/// The pruned node `name` at the root, listing `d1.y` as `claims` says.
fn claimant(name: &str, claims: Claims) -> Vec<Value> {
    let own_output = format!("{name}.y");
    let own_input = format!("{name}.u");
    let mut nodes = gain(name, &[], true);
    match claims {
        Claims::TwoDisagreeing => {
            nodes[0]["S231:hasInput"] = references(&[own_input.as_str(), "d1.y"]);
        }
        _ => nodes[0]["S231:hasOutput"] = references(&[own_output.as_str(), "d1.y"]),
    }
    nodes
}

/// The probe document for `shape` and `claims`, the relation between `d1.y` and `sub`'s port
/// written on `d1.y` or, when `on_port`, on the port.
fn probe(shape: Shape, claims: Claims, on_port: bool) -> Value {
    let claimants: &[&str] = match claims {
        Claims::One | Claims::OneTwice => &[],
        Claims::Two | Claims::TwoDisagreeing => &["d2"],
        Claims::Three => &["d2", "d3"],
    };
    let mut children = vec!["sub"];
    children.extend_from_slice(claimants);
    let outputs: &[&str] = match shape {
        Shape::ActiveOutput => &["y", "y2"],
        Shape::DisabledOutputBesideInput | Shape::ActiveInput | Shape::ActiveInputFromInside => {
            &["y"]
        }
    };
    let d1_outside = matches!(shape, Shape::ActiveInput);
    if d1_outside {
        children.push("d1");
    }
    let mut graph = root(&children, &[], outputs);
    let port = port_of(shape);
    let (d1_to, port_to): (&[&str], &[&str]) = if on_port {
        (&[], &["d1.y"])
    } else {
        (&[port], &[])
    };
    let wired_to = |base: &[&'static str]| -> Vec<&str> {
        let mut to = base.to_vec();
        to.extend_from_slice(port_to);
        to
    };
    let outputs_of_sub: &[&str] = match shape {
        Shape::ActiveInput | Shape::ActiveInputFromInside => &["sub.y"],
        Shape::DisabledOutputBesideInput | Shape::ActiveOutput => &["sub.y", "sub.yd"],
    };
    let inside: &[&str] = if d1_outside { &["sub.idle"] } else { &["d1"] };
    graph.extend(composite("sub", inside, &["sub.u"], outputs_of_sub));
    if d1_outside {
        graph.extend(constant("sub.idle", &[], false));
    }
    match shape {
        Shape::DisabledOutputBesideInput => {
            graph.push(real_in("sub.u", &["sub.y", "sub.yd"], false));
            graph.push(real_out("sub.yd", &wired_to(&[]), true));
        }
        Shape::ActiveOutput => {
            graph.push(real_in("sub.u", &["sub.y"], false));
            graph.push(real_out("sub.yd", &wired_to(&["y2"]), false));
        }
        Shape::ActiveInput | Shape::ActiveInputFromInside => {
            graph.push(real_in("sub.u", &wired_to(&["sub.y"]), false));
        }
    }
    graph.push(real_out("sub.y", &["y"], false));
    let mut d1 = constant("d1", d1_to, true);
    if matches!(claims, Claims::TwoDisagreeing) {
        generic_port(&mut d1, "d1.y");
    }
    if matches!(claims, Claims::OneTwice) {
        d1[0]["S231:hasOutput"] = references(&["d1.y", "d1.y"]);
    }
    graph.extend(d1);
    for name in claimants {
        graph.extend(claimant(name, claims));
    }
    graph.push(real_out("y", &[], false));
    if matches!(shape, Shape::ActiveOutput) {
        graph.push(real_out("y2", &[], false));
    }
    document(graph)
}

/// What the probe's `shape` reports beside the refusal of its nested port.
fn beside(shape: Shape) -> Vec<Diagnostic> {
    let mut warnings = vec![warning(
        DiagCode::UndrivenBoundaryOutput,
        UNDRIVEN_OUTPUT,
        "y",
    )];
    if matches!(shape, Shape::ActiveOutput) {
        warnings.push(warning(
            DiagCode::UndrivenBoundaryOutput,
            UNDRIVEN_OUTPUT,
            "y2",
        ));
    }
    warnings
}

/// `refusal` beside what `shape` reports, in the importer's order.
fn refused_with(shape: Shape, refusal: Diagnostic) -> Outcome {
    let mut diagnostics = vec![refusal];
    diagnostics.extend(beside(shape));
    Outcome::Refused(diagnostics)
}

/// `shape`'s nested port: `sub.u` for an input, `sub.yd` otherwise.
fn port_of(shape: Shape) -> &'static str {
    match shape {
        Shape::ActiveInput | Shape::ActiveInputFromInside => "sub.u",
        Shape::DisabledOutputBesideInput | Shape::ActiveOutput => "sub.yd",
    }
}

const SHAPES: [Shape; 4] = [
    Shape::DisabledOutputBesideInput,
    Shape::ActiveOutput,
    Shape::ActiveInput,
    Shape::ActiveInputFromInside,
];

/// The controls: with `d1` the only claimant, or `d1` listing `d1.y` twice, each shape keeps the
/// refusal it had before issue #907, from either end of the relation.
#[test]
fn port_one_pruned_node_claims_keeps_each_shapes_refusal() {
    for shape in SHAPES {
        let expected = match shape {
            Shape::DisabledOutputBesideInput => refused_with(
                shape,
                error(DiagCode::DirectionMismatch, UNREADABLE, "sub.u"),
            ),
            Shape::ActiveOutput => refused_with(
                shape,
                error(
                    DiagCode::InactiveConditionalNode,
                    NESTED_OUTPUT_ONLY_DROPPED,
                    "sub.yd",
                ),
            ),
            Shape::ActiveInput => refused_with(
                shape,
                error(
                    DiagCode::InactiveConditionalNode,
                    NESTED_INPUT_ONLY_DROPPED,
                    "sub.u",
                ),
            ),
            Shape::ActiveInputFromInside => {
                let mut diagnostics = vec![Diagnostic::error(
                    DiagCode::DirectionMismatch,
                    NOT_OUTPUT_TO_INPUT,
                )];
                diagnostics.extend(beside(shape));
                Outcome::Refused(diagnostics)
            }
        };
        for claims in [Claims::One, Claims::OneTwice] {
            for on_port in [false, true] {
                assert_eq!(
                    import(&probe(shape, claims, on_port)),
                    expected,
                    "{shape:?}, {claims:?}, written on the port: {on_port}"
                );
            }
        }
    }
}

/// The probes: two or three pruned nodes list `d1.y` in `hasOutput`. Before, each loaded with
/// only the warnings its missing wiring left. The nested port is refused, active or disabled,
/// input or output, from either end of the relation.
#[test]
fn port_two_or_more_pruned_nodes_claim_refuses_the_nested_port_it_meets() {
    for shape in SHAPES {
        for claims in [Claims::Two, Claims::Three] {
            for on_port in [false, true] {
                assert_eq!(
                    import(&probe(shape, claims, on_port)),
                    refused_with(
                        shape,
                        error(DiagCode::MalformedDocument, SHARED_PORT, port_of(shape))
                    ),
                    "{shape:?}, {claims:?}, written on the port: {on_port}"
                );
            }
        }
    }
}

/// `d2` lists `d1.y` as an INPUT: the claims disagree on its direction as well as its owner.
/// Where the relation's other end is active, the refusal of issue #849 owns it (`d1.y` refused
/// as `direction-mismatch`) and nothing is added for the nested port. Where the nested port is
/// disabled, that refusal does not reach the relation, and the port is refused for the shared
/// claim, as it is when the claims agree.
#[test]
fn port_claimed_both_ways_by_two_pruned_nodes_is_refused_once_by_its_owner() {
    for shape in SHAPES {
        let expected = match shape {
            Shape::DisabledOutputBesideInput => refused_with(
                shape,
                error(DiagCode::MalformedDocument, SHARED_PORT, "sub.yd"),
            ),
            Shape::ActiveOutput | Shape::ActiveInput | Shape::ActiveInputFromInside => {
                refused_with(
                    shape,
                    error(DiagCode::DirectionMismatch, NO_DIRECTION, "d1.y"),
                )
            }
        };
        for on_port in [false, true] {
            assert_eq!(
                import(&probe(shape, Claims::TwoDisagreeing, on_port)),
                expected,
                "{shape:?}, written on the port: {on_port}"
            );
        }
    }
}

/// A shared port that meets no nested boundary port keeps today's outcome: driving the root
/// output `y`, `y` is refused as driven only by inactive nodes, as with one claimant; driving an
/// active block input, the edge is dropped and `g.u` left undriven; driving a disabled port of
/// a pruned composite, it is dropped with its edges.
#[test]
fn shared_port_that_meets_no_nested_boundary_port_keeps_its_outcome() {
    for claims in [Claims::One, Claims::Two] {
        let second: &[&'static str] = if matches!(claims, Claims::Two) {
            &["d2"]
        } else {
            &[]
        };
        let with = |children: &[&'static str]| -> Vec<&'static str> {
            let mut all = children.to_vec();
            all.extend_from_slice(second);
            all
        };
        let claimed = |to: &[&str]| {
            let mut nodes = constant("d1", to, true);
            if matches!(claims, Claims::Two) {
                nodes.extend(claimant("d2", Claims::Two));
            }
            nodes
        };

        let mut to_root = root(&with(&["d1"]), &[], &["y"]);
        to_root.extend(claimed(&["y"]));
        to_root.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(to_root)),
            Outcome::Refused(vec![error(
                DiagCode::InactiveConditionalNode,
                ONLY_DROPPED,
                "y"
            )]),
            "{claims:?}: to the root output"
        );

        let mut to_block = root(&with(&["d1", "g"]), &[], &["y"]);
        to_block.extend(claimed(&["g.u"]));
        to_block.extend(gain("g", &["y"], false));
        to_block.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(to_block)),
            Outcome::Refused(vec![error(DiagCode::SingleAssignment, UNDRIVEN, "g.u")]),
            "{claims:?}: to a block input"
        );

        let mut to_pruned = root(&with(&["d1", "pc"]), &[], &["y"]);
        let mut pruned = composite("pc", &["pc.idle"], &["pc.ud"], &[]);
        guard(&mut pruned[0]);
        to_pruned.extend(pruned);
        to_pruned.extend(constant("pc.idle", &[], false));
        to_pruned.push(real_in("pc.ud", &[], false));
        to_pruned.extend(claimed(&["pc.ud"]));
        to_pruned.push(real_out("y", &[], false));
        assert_eq!(
            import(&document(to_pruned)),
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
            },
            "{claims:?}: to a pruned composite's port"
        );
    }
}

/// The port `p`, a node of its own, listed in `hasOutput` by `active` active constants and
/// `pruned` disabled ones at the root, and connected to `target`, a port of `sub`.
fn port_of_active_and_pruned_claimants(
    active: usize,
    pruned: usize,
    target: &str,
    reversed: bool,
) -> Value {
    let names: Vec<String> = (0..active)
        .map(|index| format!("a{index}"))
        .chain((0..pruned).map(|index| format!("d{index}")))
        .collect();
    let mut children: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut graph = if target == "y" {
        root(&children, &[], &["y"])
    } else {
        children.push("sub");
        let mut graph = root(&children, &[], &["y"]);
        graph.extend(composite(
            "sub",
            &["sub.idle"],
            &["sub.u", "sub.ud"],
            &["sub.y"],
        ));
        graph.push(real_in("sub.u", &["sub.y"], false));
        graph.push(real_in("sub.ud", &[], true));
        graph.push(real_out("sub.y", &["y"], false));
        graph.extend(constant("sub.idle", &[], false));
        graph
    };
    graph.push(real_out("y", &[], false));
    for (index, name) in names.iter().enumerate() {
        let mut claimant = constant(name, &[], index >= active);
        let own = format!("{name}.y");
        claimant[0]["S231:hasOutput"] = references(&[own.as_str(), "p"]);
        graph.extend(claimant);
    }
    if reversed {
        let target_id = id(target);
        let peer = graph
            .iter_mut()
            .find(|node| node["@id"] == target_id)
            .unwrap();
        if let Some(to) = peer["S231:isConnectedTo"].as_array_mut() {
            to.push(reference("p"));
        } else {
            peer["S231:isConnectedTo"] = references(&["p"]);
        }
        graph.push(real_out("p", &[], false));
    } else {
        graph.push(real_out("p", &[target], false));
    }
    document(graph)
}

/// An inactive port with conflicting active owners is refused from either end, even where
/// Step 5b cannot see the connector. One active owner keeps its original refusal.
#[test]
fn port_with_two_active_claimants_at_a_nested_boundary_is_malformed() {
    for reversed in [false, true] {
        for (active, pruned, target) in [
            (2, 2, "sub.u"),
            (2, 2, "sub.ud"),
            (2, 1, "sub.u"),
            (2, 1, "sub.ud"),
        ] {
            assert_eq!(
                import(&port_of_active_and_pruned_claimants(
                    active, pruned, target, reversed
                )),
                Outcome::Refused(vec![
                    error(
                        DiagCode::MalformedDocument,
                        "connector referenced by multiple instance ports",
                        "p"
                    ),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ]),
                "{active} active, {pruned} pruned, to {target}"
            );
        }
        // The control: with ONE active claimant `p` has an owner, and `sub.u`, driven only by it, is
        // refused as issue #855 refuses it.
        assert_eq!(
            import(&port_of_active_and_pruned_claimants(
                1, 1, "sub.u", reversed
            )),
            Outcome::Refused(vec![
                error(
                    DiagCode::InactiveConditionalNode,
                    NESTED_INPUT_ONLY_DROPPED,
                    "sub.u"
                ),
                warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
            ]),
            "one active claimant"
        );
    }
}

/// The flat root output still owns the dropped-driver finding. Its inactive peer has no
/// nested-boundary relation that needs an owner.
#[test]
fn shared_inactive_connector_driving_only_a_root_output_keeps_the_flat_refusal() {
    let flat = port_of_active_and_pruned_claimants(2, 1, "y", false);
    assert_eq!(
        import(&flat),
        Outcome::Refused(vec![error(
            DiagCode::InactiveConditionalNode,
            ONLY_DROPPED,
            "y"
        )])
    );
}

/// With no pruned claimant the flat connector is present for the ordinary ownership check.
#[test]
fn shared_active_connector_at_root_is_refused_by_instance_wiring() {
    let flat = port_of_active_and_pruned_claimants(2, 0, "y", false);
    let Outcome::Refused(diagnostics) = import(&flat) else {
        panic!("two active owners of one connector must not load");
    };
    assert!(
        diagnostics.contains(&error(
            DiagCode::MalformedDocument,
            "connector referenced by multiple instance ports",
            "p"
        )),
        "{diagnostics:?}"
    );
}
