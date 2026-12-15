//! Bind pre-lowering evidence to active endpoints. Each node's spellings move once,
//! never once per consumer. No additional runtime connector is created here.
use super::{CxfDocument, ResolverDiagnostics, connector_attrs};
use oce_model::{ConnectorId, Dir, ModelGraph, SignalEndpoint, ValueType};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[allow(clippy::too_many_arguments)]
pub(super) fn attach(
    graph: &mut ModelGraph,
    doc: &CxfDocument,
    mut sources: crate::expand::Sources,
    connectors: &HashMap<&str, ConnectorId>,
    originals: &[Option<Arc<str>>],
    inputs: &HashSet<&str>,
    roots: &HashMap<&str, Option<ValueType>>,
    diags: &mut ResolverDiagnostics,
) {
    let represented: HashSet<_> = graph
        .boundary_inputs
        .iter()
        .map(|b| b.iri.as_ref())
        .chain(graph.boundary_outputs.iter().map(|b| b.iri.as_ref()))
        .chain(
            graph
                .connectors
                .iter()
                .filter(|c| c.dir == Dir::Out)
                .filter_map(|c| c.iri.as_deref()),
        )
        .collect();
    let mut positions = HashMap::new();
    let mut retained = vec![false; originals.len()];
    for (group, signal) in graph.signals.iter_mut().enumerate() {
        for (slot, end) in signal.iter_mut().enumerate() {
            positions.insert(end.iri.clone(), (group, slot));
            end.connector = connectors.get(end.iri.as_ref()).copied();
            if let Some(id) = end.connector {
                retained[id.0 as usize] = true;
            }
        }
    }
    for (index, node) in doc.graph.iter().enumerate() {
        let iri = node.id.as_str();
        let position = positions.get(iri).copied();
        let connector = connectors.get(iri).copied();
        let root = roots.get(iri);
        if position.is_none() && connector.is_none() && root.is_none() {
            continue;
        }
        let declarations = sources.remove(&index).unwrap_or_default();
        let role = root.map(|_| {
            if inputs.contains(iri) {
                Dir::In
            } else {
                Dir::Out
            }
        });
        // All materialized roots have already had their role-specific read. An
        // unrepresented root still needs that read for its own declarations,
        // even if all targets were pruned. Use the derived type, not @type.
        let erased = if let Some(Some(ty)) = root
            && !represented.contains(iri)
            && (position.is_some() || !declarations.is_empty())
        {
            Some(connector_attrs(node, *ty, diags))
        } else {
            None
        };
        if let Some((group, slot)) = position {
            let end = &mut graph.signals[group][slot];
            end.root = role;
            end.declarations = declarations;
            if erased.is_some() {
                end.erased = erased;
            }
        } else if !declarations.is_empty() {
            if let Some(id) = connector {
                retained[id.0 as usize] = true;
            }
            graph.signals.push(vec![SignalEndpoint {
                iri: iri.into(),
                connector,
                erased,
                root: role,
                declarations,
            }]);
        }
    }
    // Renamed external targets with no declarations still need their source
    // identity for later diagnostics, including signature-synthesized targets.
    for &id in &graph.external_inputs {
        let i = id.0 as usize;
        if let Some(Some(iri)) = originals.get(i)
            && !retained[i]
        {
            graph.signals.push(vec![SignalEndpoint {
                iri: iri.clone(),
                connector: Some(id),
                erased: None,
                root: None,
                declarations: Vec::new(),
            }]);
        }
    }
    graph.signals.sort_by(|a, b| a[0].iri.cmp(&b[0].iri));
}
