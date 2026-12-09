//! An inactive end its one pruned owner declares both an input and an output, beside a disabled
//! nested port (the deep review of GitHub #911, probes 6a, 6b and 6c).
//!
//! The rule for disabled nested ports reads only the side of an inactive end, never its
//! direction, so such an end is walked from its owner as any other is: where that walk fails, the
//! disabled port is refused as it is for an end declared one way. Where the walk succeeds, the
//! missing direction matters only if the pair's decision depends on whether this end drives it.

use crate::resolve_inactive_edges::listed_twice::LISTED_TWICE;
use crate::resolve_inactive_edges::nested_bounds::{TOO_DEEP, pruned_chain};

use super::scope_controls::{second_parent_of_dis, y_undriven_only};
use super::*;

/// The disabled nested port the probe meets: an input `sub.ud` or an output `sub.yd`.
#[derive(Clone, Copy, Debug)]
enum Port {
    Input,
    Output,
}

impl Port {
    fn iri(self) -> &'static str {
        match self {
            Self::Input => "sub.ud",
            Self::Output => "sub.yd",
        }
    }
}

/// `sub`, holding `children`, with `sub.u → sub.y → y` and the disabled `port`, wired to `to`.
fn sub_with(port: Port, children: &[&str], to: &[&str]) -> Vec<Value> {
    let (inputs, outputs): (&[&str], &[&str]) = match port {
        Port::Input => (&["sub.u", "sub.ud"], &["sub.y"]),
        Port::Output => (&["sub.u"], &["sub.y", "sub.yd"]),
    };
    let mut nodes = composite("sub", children, inputs, outputs);
    nodes.push(real_in("sub.u", &["sub.y"], false));
    match port {
        Port::Input => nodes.push(real_in("sub.ud", to, true)),
        Port::Output => nodes.push(real_out("sub.yd", to, true)),
    }
    nodes.push(real_out("sub.y", &["y"], false));
    nodes
}

/// A `Constant` block `name` whose output `name.y` drives `to`, disabled when `guarded`, and
/// which, when `both_ways`, lists `name.y` in its `hasInput` too.
fn source(name: &str, to: &[&str], guarded: bool, both_ways: bool) -> Vec<Value> {
    let mut nodes = constant(name, to, guarded);
    if both_ways {
        let own = format!("{name}.y");
        nodes[0]["S231:hasInput"] = references(&[own.as_str()]);
    }
    nodes
}

/// The relation between the disabled port and `end`: on the port (`port_to`) or on `end`
/// (`end_to`).
fn written(on_port: bool, port: Port, end: &'static str) -> (Vec<&'static str>, Vec<&'static str>) {
    if on_port {
        (vec![end], Vec::new())
    } else {
        (Vec::new(), vec![port.iri()])
    }
}

/// `refusal` of the disabled port, beside the undriven warning of `y`.
fn port_refused(port: Port, message: &str) -> Outcome {
    Outcome::Refused(vec![
        error(DiagCode::MalformedDocument, message, port.iri()),
        warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
    ])
}

/// Probe 6b: `dis.y` drives the disabled port; the root and `sub2` both list `dis`. Declared
/// both ways, it loaded with `y` warned; declared one way (the control) it was refused. Refused
/// now either way, for a disabled input and output, from either end.
#[test]
fn end_declared_both_ways_by_a_twice_listed_owner_refuses_the_disabled_nested_port() {
    for port in [Port::Input, Port::Output] {
        for both_ways in [false, true] {
            for on_port in [false, true] {
                let (port_to, dis_to) = written(on_port, port, "dis.y");
                let mut graph = root(&["sub", "sub2", "dis"], &[], &["y"]);
                graph.extend(sub_with(port, &["sub.idle"], &port_to));
                graph.extend(constant("sub.idle", &[], false));
                graph.extend(second_parent_of_dis());
                graph.extend(source("dis", &dis_to, true, both_ways));
                graph.push(real_out("y", &[], false));
                assert_eq!(
                    import(&document(graph)),
                    port_refused(port, LISTED_TWICE),
                    "{port:?}, both ways: {both_ways}, written on the port: {on_port}"
                );
            }
        }
    }
}

/// Probe 6c: `deep`, at the bottom of `depth` pruned composites inside `sub`, drives the
/// disabled port. At 64 its side is told and the document loads; at 65, declared both ways, it
/// loaded with `y` warned where the one-way control was refused. Refused now either way.
#[test]
fn end_declared_both_ways_past_the_walks_bound_refuses_the_disabled_nested_port() {
    for port in [Port::Input, Port::Output] {
        for depth in [64, 65] {
            for both_ways in [false, true] {
                for on_port in [false, true] {
                    let (port_to, deep_to) = written(on_port, port, "deep.y");
                    let mut graph = root(&["sub"], &[], &["y"]);
                    graph.extend(sub_with(port, &["sub.d0"], &port_to));
                    graph.extend(pruned_chain("sub.d0", depth, "deep"));
                    graph.extend(source("deep", &deep_to, false, both_ways));
                    graph.push(real_out("y", &[], false));
                    let expected = if depth <= 64 {
                        y_undriven_only()
                    } else {
                        port_refused(port, TOO_DEEP)
                    };
                    assert_eq!(
                        import(&document(graph)),
                        expected,
                        "{port:?}, depth {depth}, both ways: {both_ways}, written on the port: \
                         {on_port}"
                    );
                }
            }
        }
    }
}

/// A disabled `sub.yd` connected to both `sub.u` and a pruned interior `d1.y`; each relation
/// can be authored from either end.
fn disabled_output_pair(
    children: &[&str],
    both_ways: bool,
    on_port: bool,
    on_output: bool,
) -> Vec<Value> {
    let (mut yd_to, d1_to) = written(on_port, Port::Output, "d1.y");
    let mut u_to = vec!["sub.y"];
    if on_output {
        yd_to.push("sub.u");
    } else {
        u_to.push("sub.yd");
    }
    let mut nodes = composite("sub", children, &["sub.u"], &["sub.y", "sub.yd"]);
    nodes.push(real_in("sub.u", &u_to, false));
    nodes.push(real_out("sub.yd", &yd_to, true));
    nodes.push(real_out("sub.y", &["y"], false));
    nodes.extend(source("d1", &d1_to, true, both_ways));
    nodes.push(real_out("y", &[], false));
    nodes
}

/// Probe 6a, pinned for issue #912: `d1`, disabled inside `sub`, lists `d1.y` both ways, and
/// `d1.y` drives the disabled `sub.yd`, related to `sub.u`. Its side is told (inside `sub`), so
/// the rule for sides adds nothing; its direction is not, so the relation is not read and the
/// port is malformed, from either end. Declared one way (the control) it is a dropped inside
/// driver and the relation is refused at `sub.u`.
#[test]
fn undirected_interior_end_of_a_disabled_output_related_to_an_input_is_malformed() {
    for both_ways in [false, true] {
        for (on_port, on_output) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut graph = root(&["sub"], &[], &["y"]);
            graph.extend(disabled_output_pair(&["d1"], both_ways, on_port, on_output));
            let expected = if both_ways {
                Outcome::Refused(vec![
                    error(
                        DiagCode::MalformedDocument,
                        "inactive conditional port is declared both an input and an output, so a connection to it has no direction",
                        "d1.y",
                    ),
                    warning(DiagCode::UndrivenBoundaryOutput, UNDRIVEN_OUTPUT, "y"),
                ])
            } else {
                refused_at_u_and_y_undriven()
            };
            assert_eq!(
                import(&document(graph)),
                expected,
                "both ways: {both_ways}, driver on output: {on_port}, input relation on output: {on_output}"
            );
        }
    }
}

/// With an outside driver the pass-through loads. If a known dropped inside driver already
/// rules it out, only the input is refused. Neither decision needs the direction of `d1.y`.
#[test]
fn known_drivers_settle_the_pair_without_the_undirected_port() {
    for on_port in [false, true] {
        for on_output in [false, true] {
            let mut outside = root(&["sub", "src"], &[], &["y"]);
            outside.extend(disabled_output_pair(&["d1"], true, on_port, on_output));
            outside.extend(constant("src", &["sub.u"], false));
            assert_eq!(import(&document(outside)), clean_load(vec![], "src.y"));

            let mut inside = root(&["sub"], &[], &["y"]);
            inside.extend(disabled_output_pair(
                &["d1", "src"],
                true,
                on_port,
                on_output,
            ));
            inside.extend(constant("src", &["sub.yd"], true));
            assert_eq!(import(&document(inside)), refused_at_u_and_y_undriven());
        }
    }
}
