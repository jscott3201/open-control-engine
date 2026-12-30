//! Restricted nested-composite pre-lowering for CXF import.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::bridge;
use crate::document_groundings::DocumentGroundings;
use crate::dto::{CxfDocument, Node};
use crate::node_map::NodeMap;
use crate::resolve::ResolverDiagnostics;
use crate::work;
use oce_diag::{DiagCode, Diagnostic};

use super::composite_orientation::{
    CanonicalConnections, CompositeOrientation, EndpointIx, SharedIris,
    refuse_undirected_inactive_ends,
};
use super::composite_rules::{BANNED_MODELICA_KEY, REPLACEABLE, ROOT_COUNT};
use super::declaration_scope::WithheldFindings;
use super::nested_port_types::NestedPortTypes;
use super::parameter_attrs::CheckedParameters;
use super::specialize::Specialization;
use crate::scope_chain::ScopeFrame;
use containment::Containment;
pub(super) use containment::MAX_COMPOSITE_NESTING_DEPTH;

mod containment;

/// Maximum non-top boundary nodes one rewritten connection path may enter.
const MAX_COMPOSITE_BOUNDARY_HOPS: usize = 64;

/// Maximum rewrite targets examined across one document's boundary traversal.
const MAX_COMPOSITE_BOUNDARY_TARGETS: usize = 65_536;

/// Maximum aggregate target-IRI bytes examined across one document's boundary traversal.
const MAX_COMPOSITE_BOUNDARY_TARGET_BYTES: usize = 8 * 1024 * 1024;

/// A CXF document lowered to the existing single-root, flat-child resolver shape, with a sidecar
/// for canonical connections whose source is a node-less derived connector.
///
/// Lowering reads the document in place and copies none of its nodes (issue #808: it cloned the
/// whole document, a third copy of every node for the rest of the read). What it changes is held
/// beside the document instead: the root's children in [`LoweredCxf::leaves`], and every node's
/// lowered edges. The document's own `containsBlock` and `isConnectedTo` lists stay as authored,
/// and no step after lowering reads them.
///
/// The lowered edges live beside the document, not in its `isConnectedTo` slots: each target is
/// one shared allocation per distinct IRI, so a lowered list that names one long IRI many times
/// (a swapped fan-out) holds it once (GitHub issue #480).
#[derive(Clone, Debug)]
pub(super) struct LoweredCxf<'a> {
    /// The document lowering read, as authored (after expansion): its `containsBlock` and
    /// `isConnectedTo` lists are not the lowered ones — see `leaves` and `targets`.
    doc: &'a CxfDocument,
    pub(super) root_iri: Option<String>,
    /// The root's children once lowering has flattened every nested composite away, in leaf
    /// order: what the root's `containsBlock` lowers to. Empty when lowering stopped first, and
    /// then `root_iri` is `None` or `boundary_traversal_failed` is set.
    pub(super) leaves: Vec<String>,
    pub(super) inherited_scope: HashMap<String, Arc<ScopeFrame>>,
    /// Lowered targets per `@graph` node, aligned with `doc.graph`.
    targets: Vec<Vec<Arc<str>>>,
    /// Whether each `@graph` node is a boundary port lowering erased, aligned with `doc.graph`.
    erased: Vec<bool>,
    pub(super) synthesized_connections: Vec<(Arc<str>, Vec<Arc<str>>)>,
    /// The declared types of the nested boundary ports lowering erased, and the relations that
    /// join them, held against the connector types once Step 6 has them (issue #831).
    pub(super) nested_port_types: NestedPortTypes,
    pub(super) boundary_traversal_failed: bool,
}

impl<'a> LoweredCxf<'a> {
    /// `doc` unlowered: its authored edges go to the side table as they stand.
    fn unlowered(
        doc: &'a CxfDocument,
        root_iri: Option<String>,
        inherited_scope: HashMap<String, Arc<ScopeFrame>>,
        boundary_traversal_failed: bool,
    ) -> Self {
        let targets = doc.graph.iter().map(authored_targets).collect();
        let erased = vec![false; doc.graph.len()];
        Self {
            doc,
            root_iri,
            leaves: Vec::new(),
            inherited_scope,
            targets,
            erased,
            synthesized_connections: Vec::new(),
            nested_port_types: NestedPortTypes::default(),
            boundary_traversal_failed,
        }
    }

    /// The `@id` of every boundary port of an active nested composite the root reaches: the ports
    /// lowering erased, which carry no connector. An edge Step 9 drops for an inactive end can
    /// still name one as its active end (an inactive node keeps its authored targets), and such
    /// an end resolves like the boundary it is (issue #837). Lookup-only.
    pub(super) fn erased_boundaries(&self) -> HashSet<&str> {
        self.doc
            .graph
            .iter()
            .zip(&self.erased)
            .filter(|(_, erased)| **erased)
            .map(|(node, _)| node.id.as_str())
            .collect()
    }

    /// Each lowered `@graph` node's `@id` with its lowered targets, in `@graph` order.
    /// Guarantees the same edges in the same order as the previously rewritten `isConnectedTo`.
    pub(super) fn graph_edge_groups(&self) -> impl Iterator<Item = (&str, &[Arc<str>])> {
        self.doc
            .graph
            .iter()
            .zip(&self.targets)
            .map(|(node, targets)| (node.id.as_str(), targets.as_slice()))
    }

    /// Authored edges followed by node-less derived-source edges in block-2 order.
    /// Guarantees the same edges in the same order as the previously rewritten `isConnectedTo`.
    pub(super) fn connection_edges(&self) -> impl Iterator<Item = (&str, &str)> {
        let synthesized = self
            .synthesized_connections
            .iter()
            .map(|(source, targets)| (&**source, targets.as_slice()));
        self.graph_edge_groups()
            .chain(synthesized)
            .flat_map(|(source, targets)| targets.iter().map(move |target| (source, &**target)))
    }
}

/// Lower the supported nested-composite subset before dense block/connector ids are assigned.
///
/// `withheld` carries the specialize pass's withheld tagged findings; the chains this pass
/// evaluates itself report from the lowering view, and the rest are released here (R20-7
/// reconciliation) — including on the no-root early return, where no chain is evaluated.
pub(super) fn lower<'a>(
    doc: &'a CxfDocument,
    by_id: &NodeMap<'_>,
    specialization: &Specialization,
    withheld: WithheldFindings<'_>,
    checked: &mut CheckedParameters,
    diags: &mut ResolverDiagnostics,
) -> LoweredCxf<'a> {
    let Some(root) = root_composite(doc, by_id, diags) else {
        withheld.emit_unvisited(&HashSet::new(), diags);
        return LoweredCxf::unlowered(doc, None, HashMap::new(), false);
    };
    let root_iri = Some(root.to_owned());

    reject_unsupported_constructs(doc, specialization, diags);

    // A declaration many composites list is grounded once for all of them when it reads no
    // name (issue #749).
    let mut groundings = DocumentGroundings::of(&doc.graph, by_id);
    let mut walk = Containment::new(by_id, specialization, diags, checked, &mut groundings);
    let nesting_exceeded = walk.walk_root(root);
    let Containment {
        leaf_order,
        inherited_scope,
        evaluated_chains,
        ..
    } = walk;
    withheld.emit_unvisited(&evaluated_chains, diags);
    if nesting_exceeded {
        return LoweredCxf::unlowered(doc, root_iri, inherited_scope, true);
    }

    let boundary = CompositeOrientation::new(doc, by_id, root, specialization);
    let canonical = boundary.canonical_connections(doc, by_id, specialization);
    // A nested composite's own boundary ports are erased below, so what they declare is read
    // here, and a port of one whose every driver is disabled is refused here (issues #849 and
    // #855).
    let nested_port_types =
        super::nested_boundaries::check(doc, by_id, specialization, &boundary, &canonical, diags);
    boundary.refuse_dropped_nested_drivers(&canonical, diags);
    // Two ports of one nested composite are read as an interior pass-through; a relation flat
    // CXF does not decide between that and exterior feedback is refused here (issue #862).
    boundary.refuse_unreadable_same_composite_relations(&canonical, diags);
    // Step 9 checks the directions of an edge with an inactive end where that end has one; a
    // port the inactive nodes' declarations give two is refused here, wherever its edges go.
    refuse_undirected_inactive_ends(
        &canonical,
        &super::inactive_edges::declared_dirs(doc, root, specialization),
        diags,
    );
    let (mut rewritten, deferred_diagnostic) = match rewrite_connections(doc, &boundary, &canonical)
    {
        Ok(rewritten) => rewritten,
        Err(diagnostic) => {
            diags.push(diagnostic);
            return LoweredCxf::unlowered(doc, root_iri, inherited_scope, true);
        }
    };
    if let Some(diagnostic) = deferred_diagnostic {
        diags.push(diagnostic);
    }
    let endpoints = &canonical.endpoints;
    let mut shared = SharedIris::new(endpoints);
    let mut share = |targets: Vec<EndpointIx>| -> Vec<Arc<str>> {
        targets
            .into_iter()
            .map(|target| shared.get(target))
            .collect()
    };
    let synthesized_connections = boundary
        .synthesized_sources()
        .filter_map(|source| {
            let targets = rewritten.remove(&endpoints.lookup(source)?)?;
            Some((Arc::from(source), share(targets)))
        })
        .collect();
    // The root's children are its leaves, in leaf order, held in `leaves`; every nested
    // composite's `containsBlock` lowers to nothing. Neither is written into the document: no
    // step after lowering reads a `containsBlock` or an `isConnectedTo` from it.
    let mut targets = Vec::with_capacity(doc.graph.len());
    let mut erased = Vec::with_capacity(doc.graph.len());
    for node in &doc.graph {
        erased.push(boundary.is_elided_boundary_source(&node.id));
        // An inactive node keeps its authored edges: Step 9 checks their active end and drops
        // them (issue #837). An erased nested port keeps the edges it authors toward an
        // inactive end driving it, which the walk never carries (issue #849).
        targets.push(if specialization.is_inactive(&node.id) {
            authored_targets(node)
        } else {
            endpoints
                .lookup(&node.id)
                .and_then(|source| {
                    rewritten.get(&source).cloned().or_else(|| {
                        let toward_inactive = canonical.toward_inactive(source);
                        (!toward_inactive.is_empty()).then(|| toward_inactive.to_vec())
                    })
                })
                .map(&mut share)
                .unwrap_or_default()
        });
    }
    LoweredCxf {
        doc,
        root_iri,
        leaves: leaf_order,
        inherited_scope,
        targets,
        erased,
        synthesized_connections,
        nested_port_types,
        boundary_traversal_failed: false,
    }
}

/// A node's authored `isConnectedTo` targets as shared IRIs.
fn authored_targets(node: &Node) -> Vec<Arc<str>> {
    node.is_connected_to
        .iter()
        .map(|target| {
            work::read_text(&target.id);
            Arc::from(target.id.as_str())
        })
        .collect()
}

fn root_composite<'a>(
    doc: &'a CxfDocument,
    by_id: &NodeMap<'_>,
    diags: &mut ResolverDiagnostics,
) -> Option<&'a str> {
    let composites: Vec<&str> = doc
        .graph
        .iter()
        .filter(|node| is_runtime_composite(node))
        .map(|node| node.id.as_str())
        .collect();
    let mut referenced = HashSet::new();
    for id in &composites {
        let Some(node) = by_id.get(id).copied() else {
            continue;
        };
        for child in node.contains_block.iter().map(|r| r.id.as_str()) {
            if by_id
                .get(child)
                .is_some_and(|node| is_runtime_composite(node))
            {
                referenced.insert(child);
            }
        }
    }
    let roots: Vec<&str> = composites
        .into_iter()
        .filter(|id| !referenced.contains(id))
        .collect();
    match roots.as_slice() {
        [root] => Some(*root),
        [] => {
            // A pure `containsBlock` cycle lands HERE, not in the cycle detector: every cycle
            // member is referenced, so classification yields zero candidate roots and `lower`
            // returns before `collect_leaves` can run.
            diags.push(Diagnostic::error(
                ROOT_COUNT.code,
                ROOT_COUNT.message(
                    "expected exactly one top composite root after nested classification, \
                     found zero candidate roots",
                ),
            ));
            None
        }
        candidates => {
            // Candidates are already in document `@graph` order (`composites` derives from
            // `doc.graph.iter()`); the first one is the deterministic subject.
            diags.push(
                Diagnostic::error(
                    ROOT_COUNT.code,
                    ROOT_COUNT.message(format!(
                        "expected exactly one top composite root after nested classification, \
                         found {} candidate roots: {}",
                        candidates.len(),
                        candidates
                            .iter()
                            .map(|id| oce_diag::quoted_identifier(id))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                )
                .with_subject(candidates[0].to_owned()),
            );
            None
        }
    }
}

pub(super) fn is_runtime_composite(node: &Node) -> bool {
    !node.contains_block.is_empty() && !is_registered_leaf(node)
}

fn is_registered_leaf(node: &Node) -> bool {
    first_type(node).is_some_and(|type_iri| {
        let class_path = bridge::class_path_of(type_iri);
        oce_blocks::lookup(class_path).is_some()
    })
}

fn first_type(node: &Node) -> Option<&str> {
    node.r#type
        .as_ref()
        .and_then(|t| t.as_slice().first())
        .map(String::as_str)
}

fn reject_unsupported_constructs(
    doc: &CxfDocument,
    specialization: &Specialization,
    diags: &mut ResolverDiagnostics,
) {
    for node in &doc.graph {
        if specialization.is_inactive(&node.id) {
            continue;
        }
        if node.is_replaceable == Some(true) {
            diags.push(
                Diagnostic::error(
                    REPLACEABLE.code,
                    REPLACEABLE
                        .message("replaceable CXF components must be resolved before import"),
                )
                .with_subject(node.id.clone()),
            );
        }
        let mut owner = None;
        for key in node.other.keys() {
            if unsupported_modelica_key(key) {
                diags.raise(|| {
                    Diagnostic::error(
                        BANNED_MODELICA_KEY.code,
                        BANNED_MODELICA_KEY.message(format!(
                            "unsupported Modelica construct `{}` survived CXF lowering",
                            crate::excerpt::quoted_key(key)
                        )),
                    )
                    .with_subject(Arc::clone(
                        owner.get_or_insert_with(|| Arc::from(node.id.as_str())),
                    ))
                });
            }
        }
    }
}

fn unsupported_modelica_key(key: &str) -> bool {
    let term = key.rsplit([':', '#', '/']).next().unwrap_or(key);
    matches!(
        term,
        "redeclare" | "constrainedby" | "extends" | "extendsFrom" | "moSource" | "modelicaSource"
    )
}

fn rewrite_connections(
    doc: &CxfDocument,
    boundary: &CompositeOrientation,
    canonical: &CanonicalConnections<'_>,
) -> Result<RewrittenConnections, Diagnostic> {
    let endpoints = &canonical.endpoints;
    let mut deferred = Vec::new();
    let mut budget = BoundaryBudget::default();
    let mut reached_boundaries = HashSet::new();
    for source in doc
        .graph
        .iter()
        .map(|node| node.id.as_str())
        .chain(boundary.synthesized_sources())
    {
        let Some(source) = endpoints.lookup(source) else {
            continue;
        };
        let authored_targets = canonical.targets(source);
        if authored_targets.is_empty() {
            continue;
        }
        let source_port = endpoints.get(source);
        if source_port.inactive {
            continue;
        }
        if source_port.synthesized {
            for _ in authored_targets {
                budget.examine_bytes(source_port.iri)?;
            }
        }
        if source_port.elided {
            continue;
        }
        let mut targets = Vec::new();
        for &target in authored_targets {
            resolve_authored_target(
                target,
                canonical,
                &mut budget,
                &mut reached_boundaries,
                &mut targets,
            )?;
        }
        // Lowered lists are NEVER deduplicated: forward+reverse restatements of one relation are
        // already collapsed in the canonical map, so any surviving duplicate is a genuine
        // double-drive that must stay visible to the single-assignment check.
        if canonical.is_crossed(source) {
            targets.sort_by_key(|target| endpoints.get(*target).position);
        }
        if !targets.is_empty() {
            deferred.push((source, targets));
        }
    }
    let preserved_missing_endpoints = deferred
        .iter()
        .flat_map(|(source, targets)| std::iter::once(*source).chain(targets.iter().copied()))
        .filter(|endpoint| {
            let port = endpoints.get(*endpoint);
            !port.node && !port.synthesized
        })
        .collect();
    let deferred_diagnostic = boundary
        .erased_relation_diagnostic(canonical, &reached_boundaries, &preserved_missing_endpoints)
        .or_else(|| boundary.inactive_relation_diagnostic(canonical, &reached_boundaries));
    Ok((deferred.into_iter().collect(), deferred_diagnostic))
}

/// Lowered targets per canonical source, and the deferred erased-relation diagnostic.
type RewrittenConnections = (HashMap<EndpointIx, Vec<EndpointIx>>, Option<Diagnostic>);

#[derive(Default)]
struct BoundaryBudget {
    examined_targets: usize,
    examined_target_bytes: usize,
}

impl BoundaryBudget {
    fn examine(&mut self, target: &str) -> Result<(), Diagnostic> {
        // Limit diagnostics omit the untrusted target because copying it would bypass the bound.
        if self.examined_targets >= MAX_COMPOSITE_BOUNDARY_TARGETS {
            return Err(Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "composite boundary resolution exceeds the supported target examination count \
                     ({MAX_COMPOSITE_BOUNDARY_TARGETS})"
                ),
            ));
        }
        self.examine_bytes(target)?;
        self.examined_targets += 1;
        Ok(())
    }

    fn examine_bytes(&mut self, iri: &str) -> Result<(), Diagnostic> {
        if iri.len() > MAX_COMPOSITE_BOUNDARY_TARGET_BYTES - self.examined_target_bytes {
            return Err(Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "composite boundary resolution exceeds the supported aggregate target IRI \
                     byte count ({MAX_COMPOSITE_BOUNDARY_TARGET_BYTES})"
                ),
            ));
        }
        self.examined_target_bytes += iri.len();
        Ok(())
    }
}

enum BoundaryFrame {
    Target(EndpointIx),
    Children {
        boundary: EndpointIx,
        next_child: usize,
    },
}

fn resolve_authored_target(
    target: EndpointIx,
    canonical: &CanonicalConnections<'_>,
    budget: &mut BoundaryBudget,
    reached_boundaries: &mut HashSet<EndpointIx>,
    out: &mut Vec<EndpointIx>,
) -> Result<(), Diagnostic> {
    if canonical.endpoints.get(target).elided {
        resolve_target(target, canonical, budget, reached_boundaries, out)
    } else {
        out.push(target);
        Ok(())
    }
}

/// Resolve one target with path-local cycle state and ordered depth-first expansion.
fn resolve_target(
    target: EndpointIx,
    canonical: &CanonicalConnections<'_>,
    budget: &mut BoundaryBudget,
    reached_boundaries: &mut HashSet<EndpointIx>,
    out: &mut Vec<EndpointIx>,
) -> Result<(), Diagnostic> {
    let mut active_path: HashSet<EndpointIx> = HashSet::new();
    let mut frames = vec![BoundaryFrame::Target(target)];
    while let Some(frame) = frames.pop() {
        let target = match frame {
            BoundaryFrame::Target(target) => target,
            BoundaryFrame::Children {
                boundary,
                next_child,
            } => {
                let Some(&child) = canonical.targets(boundary).get(next_child) else {
                    active_path.remove(&boundary);
                    continue;
                };
                frames.push(BoundaryFrame::Children {
                    boundary,
                    next_child: next_child + 1,
                });
                frames.push(BoundaryFrame::Target(child));
                continue;
            }
        };
        let port = canonical.endpoints.get(target);

        budget.examine(port.iri)?;
        if port.inactive {
            out.push(target);
            continue;
        }
        if !port.elided {
            out.push(target);
            continue;
        }

        // Preserve authored boundary-cycle and missing-node visibility before applying the resource
        // bound: both continue through the resolver's ordinary dangling-reference diagnostic.
        if active_path.contains(&target) || !port.node {
            out.push(target);
            continue;
        }
        if active_path.len() >= MAX_COMPOSITE_BOUNDARY_HOPS {
            // Keep the refusal path bounded for the same reason as BoundaryBudget::examine.
            return Err(Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "composite boundary resolution exceeds the supported isConnectedTo hop count \
                     ({MAX_COMPOSITE_BOUNDARY_HOPS})"
                ),
            ));
        }

        reached_boundaries.insert(target);
        active_path.insert(target);
        frames.push(BoundaryFrame::Children {
            boundary: target,
            next_child: 0,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_cdl_block_with_contains_block_is_not_a_runtime_composite() {
        let node: Node = serde_json::from_value(serde_json::json!({
            "@id": "http://example.org#B",
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Add",
            "S231:containsBlock": { "@id": "http://example.org#B.protected" }
        }))
        .expect("test node");
        assert!(!is_runtime_composite(&node));
    }

    #[test]
    fn boundary_target_budget_accepts_the_limit_and_refuses_before_overflow() {
        let mut budget = BoundaryBudget {
            examined_targets: MAX_COMPOSITE_BOUNDARY_TARGETS - 1,
            examined_target_bytes: 0,
        };
        assert!(budget.examine("http://example.org#at-limit").is_ok());
        assert_eq!(budget.examined_targets, MAX_COMPOSITE_BOUNDARY_TARGETS);
        let diagnostic = budget
            .examine("http://example.org#over-limit")
            .expect_err("the attempted target beyond the limit must reject");
        assert_eq!(diagnostic.code, DiagCode::MalformedDocument);
        assert_eq!(diagnostic.subject, None);
        assert_eq!(budget.examined_targets, MAX_COMPOSITE_BOUNDARY_TARGETS);
    }

    #[test]
    fn boundary_target_byte_budget_accepts_the_limit_and_refuses_before_overflow() {
        let mut budget = BoundaryBudget {
            examined_targets: 0,
            examined_target_bytes: MAX_COMPOSITE_BOUNDARY_TARGET_BYTES - 1,
        };
        assert!(budget.examine("x").is_ok());
        let diagnostic = budget
            .examine("y")
            .expect_err("the attempted byte beyond the limit must reject");
        assert_eq!(diagnostic.code, DiagCode::MalformedDocument);
        assert_eq!(diagnostic.subject, None);
        assert_eq!(
            budget.examined_target_bytes,
            MAX_COMPOSITE_BOUNDARY_TARGET_BYTES
        );
    }

    #[test]
    fn ordinary_direct_target_does_not_consume_boundary_budget() {
        let by_id = NodeMap::default();
        let specialization = Specialization::default();
        let boundary = CompositeOrientation::default();
        let mut endpoints = super::super::composite_orientation::LoweringEndpoints::default();
        let target = endpoints.intern(
            "http://example.org#leaf.u",
            &boundary,
            &by_id,
            &specialization,
        );
        let canonical =
            CanonicalConnections::new(endpoints, Vec::new(), vec![Vec::new()], HashSet::new());
        let mut budget = BoundaryBudget {
            examined_targets: MAX_COMPOSITE_BOUNDARY_TARGETS,
            examined_target_bytes: MAX_COMPOSITE_BOUNDARY_TARGET_BYTES,
        };
        let mut out = Vec::new();
        let mut reached_boundaries = HashSet::new();
        resolve_authored_target(
            target,
            &canonical,
            &mut budget,
            &mut reached_boundaries,
            &mut out,
        )
        .expect("ordinary wiring is outside boundary budgets");
        assert_eq!(out, [target]);
        assert_eq!(budget.examined_targets, MAX_COMPOSITE_BOUNDARY_TARGETS);
        assert_eq!(
            budget.examined_target_bytes,
            MAX_COMPOSITE_BOUNDARY_TARGET_BYTES
        );
    }
}
