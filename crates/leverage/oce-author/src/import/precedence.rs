//! The fixed refusal precedence (importer note, "`ImportError`"; decision 16).
//!
//! A document with several out-of-subset constructs is refused for the first of these classes,
//! whatever its node order: nested composite, conditional component, expression value, port
//! attribute, name. The CXF reader checks the first (a second root) when it finds the root; this
//! pass checks the other four, class by class over the whole graph, before any value is read. The
//! pass skips malformed relations it does not need. If a conditional key is present, the root's
//! ownership and parameter relations must be readable to establish guard placement and scope.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::context::Context;
use super::error::{ImportError, ImportErrorKind as Kind};
use super::nodes::{self, Names, local_path, refuse, sequence_name};
use super::values::is_expression;

/// The nodes by `@id`, and the `@id`s in `@graph` order.
pub(super) struct Graph<'a> {
    pub(super) nodes: BTreeMap<&'a str, &'a Map<String, Value>>,
    pub(super) order: Vec<&'a str>,
}

/// Check conditional components, expression values, port attributes and names, in that order.
/// `context` says whether `qudt:hasUnit` is a port attribute in this document (issue #631).
pub(super) fn check<'a>(
    graph: &Graph<'a>,
    root: &str,
    context: &Context<'_>,
) -> Result<BTreeMap<&'a str, Option<String>>, ImportError> {
    record_placement(graph, root)?;
    let guards = conditional(graph, root)?;
    expression(graph, root)?;
    port_attribute(graph, root, context)?;
    names(graph, root)?;
    Ok(guards)
}

/// Check all holders, even stray nodes that the boundary reader will never visit.
fn record_placement(graph: &Graph<'_>, root: &str) -> Result<(), ImportError> {
    let mut holders = graph
        .order
        .iter()
        .copied()
        .filter(|id| {
            graph.nodes[id].contains_key(oce_api::semantic::PROPERTY)
                || graph.nodes[id].contains_key(oce_api::engineering::PROPERTY)
        })
        .peekable();
    if holders.peek().is_some() {
        let mut boundaries = BTreeSet::new();
        for key in ["S231:hasInput", "S231:hasOutput"] {
            boundaries.extend(nodes::references(root, graph.nodes[root], key)?);
        }
        for id in holders {
            if id != root
                && !boundaries.contains(id)
                && graph.nodes[id].contains_key(oce_api::engineering::PROPERTY)
            {
                return Err(refuse(
                    id,
                    Kind::Io {
                        source: crate::IoFault::at(id, crate::IoFaultKind::Placement, "io"),
                    },
                ));
            }
            if !boundaries.contains(id) && graph.nodes[id].contains_key(oce_api::semantic::PROPERTY)
            {
                return Err(refuse(id, Kind::SemanticPlacement));
            }
        }
    }
    Ok(())
}

/// The `@id`s a relation names, skipping anything that is not a reference.
fn lenient<'a>(node: &'a Map<String, Value>, key: &str) -> Vec<&'a str> {
    let one = |value: &'a Value| match value {
        Value::Object(map) => match map.get("@id") {
            Some(Value::String(iri)) => Some(iri.as_str()),
            _ => None,
        },
        _ => None,
    };
    match node.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(one).collect(),
        Some(value) => one(value).into_iter().collect(),
        None => Vec::new(),
    }
}

fn conditional<'a>(
    graph: &Graph<'a>,
    root: &str,
) -> Result<BTreeMap<&'a str, Option<String>>, ImportError> {
    let mut conditional_nodes = graph
        .order
        .iter()
        .filter_map(|&id| {
            let node = graph.nodes[id];
            let flag = node.get("S231:isConditionalComponent");
            let expr = node.get("S231:conditionalExpression");
            (flag.is_some() || expr.is_some()).then_some((id, flag, expr))
        })
        .peekable();
    if conditional_nodes.peek().is_none() {
        return Ok(BTreeMap::new());
    }
    let root_node = graph.nodes[root];
    // A malformed ownership reference must not make a valid guard appear misplaced or
    // its parameter undeclared. Read the relations needed to establish the scope strictly.
    let mut permitted = BTreeSet::new();
    for key in ["S231:containsBlock", "S231:hasInput", "S231:hasOutput"] {
        permitted.extend(nodes::references(root, root_node, key)?);
    }
    let types: BTreeMap<_, _> = nodes::references(root, root_node, "S231:hasParameter")?
        .into_iter()
        .filter_map(|iri| {
            let name = local_path(root, iri)?;
            let ty = graph.nodes.get(iri).and_then(|node| {
                super::values::sequence_type(iri, node)
                    .ok()
                    .map(|(ty, _)| ty)
            });
            Some((name, ty))
        })
        .collect();
    let mut guards = BTreeMap::new();
    for (id, flag, expr) in conditional_nodes {
        if id == root || !permitted.contains(id) {
            return Err(refuse(id, Kind::ConditionalComponent));
        }
        let guard = match (flag, expr) {
            (Some(Value::Bool(false)), None) => None,
            (Some(Value::Bool(true)), Some(Value::String(text))) => Some(
                crate::guard::translate(text, crate::guard::Spelling::Cxf, &|name| {
                    types
                        .get(name)
                        .map(Option::as_ref)
                        .ok_or("unknown guard parameter")
                })
                .map_err(|_| refuse(id, Kind::ConditionalComponent))?,
            ),
            _ => return Err(refuse(id, Kind::ConditionalComponent)),
        };
        guards.insert(id, guard);
    }
    Ok(guards)
}

fn expression(graph: &Graph<'_>, root: &str) -> Result<(), ImportError> {
    let Some(&root_node) = graph.nodes.get(root) else {
        return Ok(());
    };
    let params: Vec<&str> = lenient(root_node, "S231:hasParameter")
        .into_iter()
        .filter_map(|iri| local_path(root, iri))
        .collect();
    for owner in std::iter::once(root_node).chain(
        lenient(root_node, "S231:containsBlock")
            .into_iter()
            .filter_map(|id| graph.nodes.get(id).copied()),
    ) {
        for id in ["S231:hasInput", "S231:hasOutput"]
            .into_iter()
            .flat_map(|key| lenient(owner, key))
        {
            if let Some(node) = graph.nodes.get(id)
                && ["S231:min", "S231:max"]
                    .iter()
                    .any(|&key| node.get(key).is_some_and(Value::is_string))
            {
                return Err(refuse(id, Kind::ExpressionValue));
            }
        }
    }
    for id in &graph.order {
        let Some(value) = graph.nodes.get(id).and_then(|node| node.get("S231:value")) else {
            continue;
        };
        let texts: Vec<&str> = match value {
            Value::String(text) => vec![text.as_str()],
            Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if texts.iter().any(|text| is_expression(text, &params)) {
            return Err(refuse(id, Kind::ExpressionValue));
        }
    }
    Ok(())
}

fn port_attribute(graph: &Graph<'_>, root: &str, context: &Context<'_>) -> Result<(), ImportError> {
    let Some(root_node) = graph.nodes.get(root) else {
        return Ok(());
    };
    for block in lenient(root_node, "S231:containsBlock") {
        let Some(block_node) = graph.nodes.get(block) else {
            continue;
        };
        for key in ["S231:hasInput", "S231:hasOutput"] {
            for port in lenient(block_node, key) {
                let Some(port_node) = graph.nodes.get(port) else {
                    continue;
                };
                if let Some(attribute) = nodes::port_attribute(port_node, context) {
                    return Err(refuse(
                        port,
                        Kind::PortAttribute {
                            attribute: attribute.to_owned(),
                        },
                    ));
                }
            }
        }
    }
    Ok(())
}

fn names(graph: &Graph<'_>, root: &str) -> Result<(), ImportError> {
    sequence_name(root)?;
    let scheme = Names { root };
    for id in &graph.order {
        if local_path(root, id).is_some() {
            scheme.local(root, id)?;
        }
    }
    Ok(())
}
