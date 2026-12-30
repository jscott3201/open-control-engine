//! Boundary type derivation and materialization for native scalar pass-through blocks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{
    Attrs, BlockId, BlockInstance, Connector, ConnectorId, Dir, ParamTable, ValueType,
};

use crate::dto::{CxfDocument, Node};
use crate::node_map::NodeMap;
use crate::resolve::ResolverDiagnostics;
use crate::work;

use super::attrs::{FindingCount, connector_attrs};
use super::connections::SharedIri;
use super::value_types::{first_type, try_derive_value_type};

/// Derive boundary types, retaining `String` only for endpoints of a native pass-through edge.
///
/// `edge_groups` is the lowered `@graph` edge list, one group per source node. A source is
/// classified once per group and a target only when its source is a boundary port, with the
/// previous target skipped when the next one is the same shared allocation, so a long
/// IRI repeated across a fan-out is hashed once, not once per edge (GitHub issue #480).
pub(super) fn derive_boundary_types<'a, 'e>(
    doc: &'a CxfDocument,
    edge_groups: impl Iterator<Item = (&'e str, &'e [Arc<str>])>,
    boundary_in: &HashSet<&str>,
    boundary_out: &HashSet<&str>,
    diags: &mut ResolverDiagnostics,
) -> HashMap<&'a str, Option<ValueType>> {
    let mut pass_endpoints: HashSet<&str> = HashSet::new();
    for (source, targets) in edge_groups {
        work::read_text(source);
        let source_in = boundary_in.contains(source);
        let source_out = boundary_out.contains(source);
        if !source_in && !source_out {
            continue;
        }
        let mut previous: Option<&Arc<str>> = None;
        for target in targets {
            if previous.is_some_and(|last| Arc::ptr_eq(last, target)) {
                continue;
            }
            previous = Some(target);
            work::read_text(target);
            if (source_in && boundary_out.contains(&**target))
                || (source_out && boundary_in.contains(&**target))
            {
                pass_endpoints.insert(source);
                pass_endpoints.insert(&**target);
            }
        }
    }
    doc.graph
        .iter()
        .filter_map(|node| {
            let iri = node.id.as_str();
            (boundary_in.contains(iri) || boundary_out.contains(iri)).then(|| {
                let value_type = if pass_endpoints.contains(iri) {
                    try_derive_pass_through_value_type(node, diags)
                } else {
                    try_derive_value_type(node, diags)
                };
                (iri, value_type)
            })
        })
        .collect()
}

fn try_derive_pass_through_value_type(
    node: &Node,
    diags: &mut ResolverDiagnostics,
) -> Option<ValueType> {
    if let Some(datatype) = &node.is_of_data_type {
        if crate::expand::s231_term(&datatype.id) == Some("String") {
            return Some(ValueType::String);
        }
        return try_derive_value_type(node, diags);
    }
    if matches!(
        first_type(node).and_then(crate::expand::s231_term),
        Some("StringInput" | "StringOutput")
    ) {
        return Some(ValueType::String);
    }
    try_derive_value_type(node, diags)
}

/// Append reserved identity blocks after authored nodes have received their stable positions.
/// `by_id` locates each declared output's node so its authored §7.4.1 attributes ride the
/// minted output connector instead of being silently replaced by the type's empty defaults.
///
/// A declared output's attributes are read once for each type a pair reads them as, and every
/// pair that reads them shares that reading (issue #750): its terms (`Arc<str>`) are one
/// allocation however many pairs a boundary output is wired from, and its findings, recorded
/// once, are raised again for each pair in the order the read raised them, so the list is the
/// one a read per pair makes. Before, each pair copied the output's `quantity`, `unit` and
/// `displayUnit` again: a 64 KiB `quantity` wired from 1,024 boundary inputs, a 232 KB
/// document, peaked at 74 MB before the multiply driven output was refused. A reading made once
/// the import's list has ended builds no finding and keeps only their count, so the findings the
/// readings hold are those of readings made while the list was open: at most what the list
/// holds and one reading's more. The readings are looked up, never iterated.
pub(super) fn materialize(
    pairs: Vec<(SharedIri, SharedIri)>,
    boundary_types: &HashMap<&str, Option<ValueType>>,
    by_id: &NodeMap<'_>,
    blocks: &mut Vec<BlockInstance>,
    connectors: &mut Vec<Connector>,
    external_inputs: &mut Vec<ConnectorId>,
    diags: &mut ResolverDiagnostics,
) {
    let mut readings: HashMap<(&str, ValueType), (Attrs, Raised)> = HashMap::new();
    for (input_iri, output_iri) in pairs {
        let value_type = boundary_types
            .get(input_iri.as_str())
            .copied()
            .flatten()
            .or_else(|| boundary_types.get(output_iri.as_str()).copied().flatten())
            .unwrap_or(ValueType::Real);
        let class_path = match value_type {
            ValueType::Real => "urn:oce:lowering#PassThrough.Real",
            ValueType::Integer => "urn:oce:lowering#PassThrough.Integer",
            ValueType::Boolean => "urn:oce:lowering#PassThrough.Boolean",
            ValueType::Enum(_) | ValueType::String => {
                diags.push(
                    Diagnostic::error(
                        DiagCode::NonSubsetConstruct,
                        "non-scalar boundary pass-through type is unsupported",
                    )
                    .with_subject(output_iri.into_shared()),
                );
                continue;
            }
        };
        let block_id = BlockId(blocks.len() as u32);
        let input_id = ConnectorId(connectors.len() as u32);
        let output_id = ConnectorId(input_id.0 + 1);
        let mut input = Connector::new(input_id, block_id, Dir::In, value_type, input_id.0);
        // The pair's input IRI is the boundary input's one shared allocation: every pass-through
        // of one input holds it once between them.
        input.iri = Some(input_iri.into_shared());
        let mut output = Connector::new(output_id, block_id, Dir::Out, value_type, output_id.0);
        // The declared output node's authored §7.4.1 attributes ride the minted connector. A
        // pass-through pair elides to no `Connection`, so no other connector joins this output's
        // §7.10 cluster; declared boundary aliases are joined to their source separately.
        // A missing node cannot happen on a surviving graph (Step 2 refuses it); the default
        // attrs it would leave behind are withheld with the graph.
        let output_iri = output_iri.into_shared();
        if let Some(node) = by_id.get(output_iri.as_ref()).copied() {
            let ended = diags.has_ended();
            let (attrs, raised) = readings
                .entry((node.id.as_str(), value_type))
                .or_insert_with(|| read_output(node, value_type, ended));
            raised.raise_again(&output_iri, diags);
            output.attrs = attrs.clone();
        }
        output.iri = Some(output_iri);
        connectors.push(input);
        connectors.push(output);
        external_inputs.push(input_id);
        blocks.push(BlockInstance {
            id: block_id,
            class_iri: Arc::from(class_path),
            inputs: vec![input_id],
            outputs: vec![output_id],
            params: ParamTable::default(),
            decl_order: block_id.0,
            instance_iri: None,
        });
    }
}

/// What one reading of a declared output raised: every finding, in order, while the import's
/// list may still keep one; their count once it has ended, when each will only be counted.
enum Raised {
    /// Every finding of the reading, in the order it raised them.
    Listed(Vec<Diagnostic>),
    /// How many findings the reading raised.
    Counted(usize),
}

impl Raised {
    /// Raise every finding again into `diags`, in order, as a read of its own would.
    fn raise_again(&mut self, subject: &Arc<str>, diags: &mut ResolverDiagnostics) {
        match self {
            Raised::Listed(findings) => {
                for finding in &*findings {
                    diags.raise(|| finding.clone().with_subject(Arc::clone(subject)));
                }
            }
            Raised::Counted(count) => {
                for _ in 0..*count {
                    // The list has ended, so it counts the finding and never calls this.
                    diags.raise(|| Diagnostic::error(DiagCode::MalformedDocument, String::new()));
                }
            }
        }
    }
}

/// Read the declared output `node` as `value_type` once for every pair that reads it: its
/// attributes, and its findings recorded whole, or only counted when the import's list has
/// already `ended`.
fn read_output(node: &Node, value_type: ValueType, ended: bool) -> (Attrs, Raised) {
    if ended {
        let mut count = FindingCount::default();
        let attrs = connector_attrs(node, value_type, &mut count);
        (attrs, Raised::Counted(count.0))
    } else {
        let mut findings = Vec::new();
        let attrs = connector_attrs(node, value_type, &mut findings);
        (attrs, Raised::Listed(findings))
    }
}

#[cfg(test)]
#[path = "pass_through_tests.rs"]
mod tests;
