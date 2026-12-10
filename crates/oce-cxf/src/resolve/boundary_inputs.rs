//! Materialization of represented top-composite boundary-input declarations.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{
    Attrs, BoundaryInput, Connection, Connector, ConnectorId, Dir, ModelGraph, NoAttrs, ValueType,
};

use crate::dto::{CxfDocument, Node};
use crate::export::EXPORT_ROOT_IRI;
use crate::export_defer::deferral_set;
use crate::export_pass_through::is_pass_through_class;
use crate::resolve::ResolverDiagnostics;

use super::attrs::connector_attrs;
use super::connection_endpoints::EndpointId;
use super::instance_params::Inst;

struct Assignment {
    source: EndpointId,
    target: String,
    count: usize,
    has_distinct_sources: bool,
}

/// Assignment cardinality for child inputs reached through top-composite boundary inputs.
///
/// Ordered by `ConnectorId` so [`Self::emit_diagnostics`] pushes its refusals in connector order;
/// `finalize_diags` sorts the resolver's diagnostics again before they leave the crate, so this is
/// defence in depth, not the canonicalizing step.
#[derive(Default)]
pub(super) struct AssignmentTracker {
    by_target: BTreeMap<ConnectorId, Assignment>,
}

impl AssignmentTracker {
    /// Record an assignment and return whether it is the first assignment to the child input.
    ///
    /// `source` is the boundary input's interned identity, so a repeated assignment from one long
    /// boundary IRI compares two integers rather than two strings (GitHub issue #479).
    pub(super) fn record(
        &mut self,
        target_id: ConnectorId,
        source: EndpointId,
        target: &str,
    ) -> bool {
        match self.by_target.entry(target_id) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let assignment = entry.get_mut();
                assignment.count += 1;
                assignment.has_distinct_sources |= assignment.source != source;
                false
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(Assignment {
                    source,
                    target: target.to_owned(),
                    count: 1,
                    has_distinct_sources: false,
                });
                true
            }
        }
    }

    /// Emit one `single-assignment` refusal for each child input a boundary input reaches that
    /// has more than one driver, counting both kinds of driver against one total.
    ///
    /// `connections` is the complete wire list Step 9 collected and `connectors` the table its
    /// ids index. A tracked input that is also the target of a wire from an output connector is
    /// driven by a block output AND a boundary input: at run time the wire would win (the gather
    /// reads the driving output's slot) and the host-staged boundary value would be discarded
    /// without a trace, so CDL §7.10's one driver per input is refused here with the authored
    /// input IRI as the subject. A wire from an input is not a driver; Step 10 refuses it as a
    /// direction mismatch and it is not counted twice. This is the only pass that sees both
    /// counts for an elided input — the wire-only check in `single_assignment` leaves every
    /// boundary-reached input to it.
    ///
    /// One refusal per input, by precedence: any driving wire gives `input is driven by a block
    /// output and a boundary input` (with no count, so a mixed input with three or more drivers —
    /// say two block outputs and a boundary input — reads the same); otherwise two or more
    /// distinct boundary sources give `input is driven by distinct boundary inputs`; otherwise a
    /// repeated assignment from one source gives `input is multiply driven (in-degree N)`.
    pub(super) fn emit_diagnostics(
        self,
        connections: &[Connection],
        connectors: &[Connector],
        diags: &mut ResolverDiagnostics,
    ) {
        let wired = connections
            .iter()
            .filter(|connection| {
                connectors
                    .get(connection.from.0 as usize)
                    .is_some_and(|from| from.dir == Dir::Out)
            })
            .map(|connection| connection.to)
            .collect::<BTreeSet<_>>();
        for (target_id, assignment) in self.by_target {
            let message = if wired.contains(&target_id) {
                "input is driven by a block output and a boundary input".to_owned()
            } else if assignment.count <= 1 {
                continue;
            } else if assignment.has_distinct_sources {
                "input is driven by distinct boundary inputs".to_owned()
            } else {
                format!("input is multiply driven (in-degree {})", assignment.count)
            };
            diags.push(
                Diagnostic::error(DiagCode::SingleAssignment, message)
                    .with_subject(assignment.target),
            );
        }
    }
}

/// Refuse a root input IRI that is also owned by an instance or one of its members.
///
/// Export emits root declarations, blocks, parameters, and child ports as separate nodes. Sharing
/// one authored IRI would therefore produce duplicate `@id` values even though import has only one
/// source node.
pub(super) fn refuse_role_aliases<'a>(
    top: &'a Node,
    boundary_in: &HashSet<&str>,
    conn_of_iri: &HashMap<&str, ConnectorId>,
    insts: &[Inst<'_>],
    diags: &mut ResolverDiagnostics,
) -> HashSet<&'a str> {
    let block_iris = insts
        .iter()
        .map(|inst| inst.node.id.as_str())
        .collect::<HashSet<_>>();
    let instance_member_iris = insts
        .iter()
        .flat_map(|inst| {
            inst.node
                .has_parameter
                .iter()
                .chain(inst.node.has_constant.iter())
                .chain(inst.node.has_instance.iter())
        })
        .map(|reference| reference.id.as_str())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    for iri in top
        .has_input
        .iter()
        .map(|reference| reference.id.as_str())
        .filter(|iri| boundary_in.contains(iri))
    {
        let message = if conn_of_iri.contains_key(iri) {
            "boundary input shadows an instance port connector"
        } else if block_iris.contains(iri) {
            "boundary input shadows a contained block"
        } else if instance_member_iris.contains(iri) {
            "boundary input shadows an instance member"
        } else {
            continue;
        };
        if seen.insert(iri) {
            diags.push(
                Diagnostic::error(DiagCode::MalformedDocument, message)
                    .with_subject(iri.to_owned()),
            );
        }
    }
    seen
}

/// Warn for every declared root boundary input whose node exists but that no connection reads.
///
/// `read` holds every boundary input that is an endpoint, in either authored role, of an edge in
/// the lowered connection list that survives Step 9's inactivity screen — Step 9 marks it while
/// interning endpoints, so this pass never walks the edges again. The list is taken after
/// nested-composite boundary hops are rewritten to their leaf endpoints, so an input reaching a
/// block only through a composite boundary, or passing through to a boundary output, appears as
/// an endpoint and stays silent. An input whose only route ends at a nested composite boundary
/// nothing reads loses that edge in lowering and warns: no block, and no boundary output,
/// observes its value. So does one read only by inactive conditional nodes: the edges to them
/// are dropped (CDL §7.7.4, issue #837).
///
/// Advisory only: an unread top-composite input is legal CDL, and listing it in the frame
/// contract would require every frame to supply a value the model never reads. It therefore
/// enters neither `external_inputs` nor `boundary_inputs`, and this warning is its only
/// representation. Declarations other checks already refuse stay silent here: a missing node
/// (`UnresolvedReference`), an IRI also declared as a boundary output (the shadowing refusal),
/// and a role alias (`MalformedDocument`). An inactive conditional input is absent from
/// `boundary_in`. An input whose only surviving edge is itself refused (direction, type, missing
/// target) counts as read and stays silent: the load refuses anyway. Emitted once per IRI in `hasInput` array order; the resolver's final sort
/// fixes the reported order.
pub(super) fn warn_unread(
    top: &Node,
    boundary_in: &HashSet<&str>,
    boundary_out: &HashSet<&str>,
    by_id: &HashMap<&str, &Node>,
    role_aliases: &HashSet<&str>,
    read: &HashSet<&str>,
    diags: &mut ResolverDiagnostics,
) {
    let mut seen = HashSet::new();
    for iri in top.has_input.iter().map(|reference| reference.id.as_str()) {
        if boundary_in.contains(iri)
            && !boundary_out.contains(iri)
            && by_id.contains_key(iri)
            && !role_aliases.contains(iri)
            && !read.contains(iri)
            && seen.insert(iri)
        {
            diags.push(
                Diagnostic::warning(
                    DiagCode::UnusedBoundaryInput,
                    "declared boundary input is read by no connection",
                )
                .with_subject(iri.to_owned()),
            );
        }
    }
}

/// Materialize one declaration per boundary IRI represented by `external_inputs`.
///
/// Source-document iteration fixes declaration order to boundary-node `@graph` position. Target
/// order and fan-out cardinality remain independent in `external_inputs`.
pub(super) fn materialize(
    doc: &CxfDocument,
    graph: &ModelGraph,
    role_aliases: &HashSet<&str>,
    boundary_types: &HashMap<&str, Option<ValueType>>,
    diags: &mut ResolverDiagnostics,
) -> Vec<BoundaryInput> {
    // Each boundary's IRI hashed once per allocation, not once per input it drives (issue #815).
    let (represented, _) = super::shared_iris::distinct_texts(
        graph
            .external_inputs
            .iter()
            .filter_map(|id| graph.connectors.get(id.0 as usize))
            .filter_map(|connector| connector.iri.as_deref()),
    );
    // Only the set is read here; its warnings belong to an export and are dropped, held to the
    // list's budget while they are built.
    let deferred = deferral_set(
        graph,
        &mut oce_diag::DiagnosticList::with_displayed_subjects(),
    );
    refuse_minted_aliases(doc, &represented, graph, role_aliases, &deferred, diags);

    doc.graph
        .iter()
        .filter(|node| {
            represented.contains(node.id.as_str()) && !role_aliases.contains(node.id.as_str())
        })
        .map(|node| BoundaryInput {
            iri: Arc::from(node.id.as_str()),
            attrs: declared_attrs(node, boundary_types, diags),
        })
        .collect()
}

/// Refuse emitted declaration IRIs that collide with identities synthesized for the survivor cone.
///
/// The export spells the identities it synthesizes from parts: the root, each scalar parameter of
/// a block it writes as `<instance IRI>.<name>` (a name with no `.`), and each input a boundary
/// drives as `<instance IRI>.in<position>`. Neither suffix holds a `.`, so an `@id` is one of them
/// only when the text after its last `.` is the suffix and the text before it a block's instance
/// IRI. Each emitted declaration is split once there and its parts looked up, so no identity is
/// built: before, every parameter's and every such input's identity was spelled in full, a copy
/// of the block's IRI each, whatever the document wrote (issue #807).
fn refuse_minted_aliases<'a>(
    doc: &'a CxfDocument,
    represented: &HashSet<&str>,
    graph: &ModelGraph,
    role_aliases: &HashSet<&str>,
    deferred: &BTreeSet<usize>,
    diags: &mut ResolverDiagnostics,
) {
    let mints = |position: usize, class_iri: &str| {
        !deferred.contains(&position) && !is_pass_through_class(class_iri)
    };
    let (emitted_boundaries, _) = super::shared_iris::distinct_texts(
        graph
            .external_inputs
            .iter()
            .filter_map(|id| graph.connectors.get(id.0 as usize))
            .filter(|connector| !deferred.contains(&(connector.block.0 as usize)))
            .filter_map(|connector| connector.iri.as_deref()),
    );
    let candidates = doc
        .graph
        .iter()
        .map(|node| node.id.as_str())
        .filter(|id| {
            represented.contains(id)
                && emitted_boundaries.contains(id)
                && !role_aliases.contains(id)
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return;
    }

    // The blocks each instance IRI names, among those the export writes.
    let mut blocks_of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, block) in graph.blocks.iter().enumerate() {
        if let Some(instance) = block.instance_iri.as_deref()
            && mints(position, &block.class_iri)
        {
            blocks_of.entry(instance).or_default().push(position);
        }
    }
    // Each input's position among its owner's inputs (its first listing there), found in one pass
    // over the blocks rather than by searching the owner's list for every boundary-driven input,
    // which was quadratic in the width of a block every input of which a boundary drives.
    let mut input_position: Vec<Option<usize>> = vec![None; graph.connectors.len()];
    for (owner, block) in graph.blocks.iter().enumerate() {
        for (position, input) in block.inputs.iter().enumerate() {
            if let Some(slot) = input_position.get_mut(input.0 as usize)
                && slot.is_none()
                && graph
                    .connectors
                    .get(input.0 as usize)
                    .is_some_and(|connector| connector.block.0 as usize == owner)
            {
                *slot = Some(position);
            }
        }
    }
    // Each boundary-driven input the export mints, as its block and its position there.
    let mut minted_inputs: HashSet<(usize, usize)> = HashSet::new();
    for connector_id in &graph.external_inputs {
        let Some(connector) = graph.connectors.get(connector_id.0 as usize) else {
            continue;
        };
        let owner = connector.block.0 as usize;
        let Some(block) = graph.blocks.get(owner) else {
            continue;
        };
        if block.instance_iri.is_none() || !mints(owner, &block.class_iri) {
            continue;
        }
        if let Some(position) = input_position
            .get(connector_id.0 as usize)
            .copied()
            .flatten()
        {
            minted_inputs.insert((owner, position));
        }
    }
    // The parameter names of each block some declaration's prefix names, so a declaration costs
    // a lookup however many parameters its block binds.
    let split = |id: &'a str| -> Option<(&[usize], &'a str)> {
        let (instance, suffix) = id.rsplit_once('.')?;
        Some((blocks_of.get(instance)?.as_slice(), suffix))
    };
    let mut named: HashSet<(usize, &str)> = HashSet::new();
    let mut indexed: HashSet<usize> = HashSet::new();
    for (blocks, _) in candidates.iter().filter_map(|id| split(id)) {
        for &position in blocks {
            if indexed.insert(position) {
                named.extend(
                    graph.blocks[position]
                        .params
                        .values
                        .iter()
                        .map(|(name, _)| (position, &**name))
                        .filter(|(_, name)| !name.is_empty()),
                );
            }
        }
    }
    let collides = |id: &'a str| {
        if id == EXPORT_ROOT_IRI {
            return true;
        }
        let Some((blocks, suffix)) = split(id) else {
            return false;
        };
        let input = minted_input_position(suffix);
        blocks.iter().any(|&position| {
            named.contains(&(position, suffix))
                || input.is_some_and(|k| minted_inputs.contains(&(position, k)))
        })
    };

    for id in candidates {
        if collides(id) {
            diags.push(
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "boundary input collides with a canonical export node identity",
                )
                .with_subject(id.to_owned()),
            );
        }
    }
}

/// The position `suffix` names when it is `in` and a position as the export spells one (decimal,
/// no sign, no leading zero), else `None`.
fn minted_input_position(suffix: &str) -> Option<usize> {
    let digits = suffix.strip_prefix("in")?;
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    canonical.then(|| digits.parse().ok()).flatten()
}

/// Parse the declaration under its derived boundary type. A failed type derivation already carries
/// an error, so the placeholder never escapes the resolver's final error gate.
fn declared_attrs(
    node: &Node,
    boundary_types: &HashMap<&str, Option<ValueType>>,
    diags: &mut ResolverDiagnostics,
) -> Attrs {
    match boundary_types.get(node.id.as_str()).copied().flatten() {
        Some(value_type) => connector_attrs(node, value_type, diags),
        None => Attrs::Boolean(NoAttrs),
    }
}

#[cfg(test)]
#[path = "boundary_inputs_tests.rs"]
mod tests;
