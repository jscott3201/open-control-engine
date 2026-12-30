//! Interned connection endpoints for resolve Step 9.
//!
//! Step 9 classifies both ends of every `isConnectedTo` edge against the resolver's lookup
//! tables: specialization inactivity, the top composite's boundary inputs and outputs, the
//! connector map, the `@id` index, the derived boundary types, the nested boundaries lowering
//! erased, and an inactive port's declared direction and type (issue #837). Classifying by string content
//! hashes the endpoint IRI once per lookup. A re-anchored synthesized source (or any authored
//! source node) is one string shared by every edge of its fan-out, so per-edge classification
//! costs fan-out × source length: a 1 MiB source with 65,535 targets took about a minute of
//! release CPU before it was refused (GitHub issue #479).
//!
//! [`EndpointTable`] classifies each distinct endpoint IRI once and hands Step 9 a dense
//! [`EndpointId`]. The source of an edge group is interned once per group — every edge of a
//! group yields the same borrowed slice, so a pointer-identity memo skips the hash — and each
//! target once per edge, with the same memo for a run of edges to one shared lowered target (a
//! swapped fan-out, GitHub issue #480), so Step 9 costs time linear in the bytes of the edge
//! list. A diagnostic subject is minted once per endpoint and shared by reference count, so a
//! per-edge diagnostic never copies a long IRI.
//!
//! Ids are assigned in first-seen edge order and are used only as set and map keys; no hash
//! iteration order reaches a diagnostic, a model id or a vector position.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::node_map::NodeMap;
use crate::resolve::ResolverDiagnostics;
use oce_model::{ConnectorId, Dir, ValueType};

use crate::dto::Node;
use crate::work;

use super::specialize::Specialization;
use super::value_types::try_derive_value_type;

/// Dense identity of one distinct endpoint IRI within one Step 9 pass.
///
/// Two endpoints have the same id exactly when their IRIs are byte-equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct EndpointId(pub(super) usize);

/// Everything Step 9 asks about one endpoint IRI, computed once per distinct IRI.
pub(super) struct Endpoint<'a> {
    /// The endpoint IRI as authored or re-anchored.
    pub(super) iri: &'a str,
    /// Pruned by a false load-time conditional guard.
    pub(super) inactive: bool,
    /// A declared (active) boundary input of the top composite.
    pub(super) boundary_in: bool,
    /// A declared (active) boundary output of the top composite.
    pub(super) boundary_out: bool,
    /// The instance-port connector this IRI names, if any.
    pub(super) connector: Option<ConnectorId>,
    /// That connector's direction.
    pub(super) dir: Option<Dir>,
    /// The lowered `@graph` node with this `@id`, if any.
    pub(super) node: Option<&'a Node>,
    /// The derived boundary value type, when one was derived without error.
    pub(super) boundary_type: Option<ValueType>,
    /// A boundary port of an active nested composite, which lowering erased: it has no
    /// connector, and an edge Step 9 drops may still name it as its active end.
    pub(super) erased: bool,
    /// For an inactive endpoint, the direction its declaration gives it (`Out` drives), when
    /// its declarations agree on one ([`declared_dirs`](super::inactive_edges::declared_dirs)).
    pub(super) declared_dir: Option<Dir>,
    /// For an inactive endpoint or an erased boundary port with a node, the value type that node
    /// declares, read without a diagnostic: an inactive node's declarations are not checked, and
    /// an erased port's are reported where lowering reads it.
    pub(super) declared_type: Option<ValueType>,
    /// An end of an edge that survived the inactivity screen.
    survives: bool,
    /// A declared boundary output that an edge dropped for an inactive end drove.
    lost_driver: bool,
    subject: OnceCell<Arc<str>>,
}

/// The lookup tables an endpoint is classified against. All are read-only in Step 9.
pub(super) struct EndpointLookups<'a> {
    /// Load-time specialization (inactive conditional nodes).
    pub(super) specialization: &'a Specialization,
    /// Active declared boundary inputs of the top composite.
    pub(super) boundary_in: &'a HashSet<&'a str>,
    /// Active declared boundary outputs of the top composite.
    pub(super) boundary_out: &'a HashSet<&'a str>,
    /// Instance-port connector ids by IRI.
    pub(super) conn_of_iri: &'a HashMap<&'a str, ConnectorId>,
    /// Connector directions indexed by `ConnectorId`; Step 9 never changes a direction.
    pub(super) connector_dirs: &'a [Dir],
    /// The lowered `@graph` index.
    pub(super) by_id: &'a NodeMap<'a>,
    /// Derived boundary types (`None` where the derivation already diagnosed the declaration).
    pub(super) boundary_types: &'a HashMap<&'a str, Option<ValueType>>,
    /// Each inactive port's declared direction
    /// ([`declared_dirs`](super::inactive_edges::declared_dirs)).
    pub(super) inactive_dirs: &'a HashMap<&'a str, Option<Dir>>,
    /// The boundary ports lowering erased (`LoweredCxf::erased_boundaries`).
    pub(super) erased_boundaries: &'a HashSet<&'a str>,
}

/// Interning table from endpoint IRI to [`EndpointId`] and its classification.
pub(super) struct EndpointTable<'a> {
    lookups: EndpointLookups<'a>,
    ids: HashMap<&'a str, EndpointId>,
    endpoints: Vec<Endpoint<'a>>,
    last_source: Option<(&'a str, EndpointId)>,
    last_target: Option<(&'a str, EndpointId)>,
}

impl<'a> EndpointTable<'a> {
    /// An empty table over `lookups`.
    pub(super) fn new(lookups: EndpointLookups<'a>) -> Self {
        Self {
            lookups,
            ids: HashMap::new(),
            endpoints: Vec::new(),
            last_source: None,
            last_target: None,
        }
    }

    /// Intern an edge's source. Consecutive edges of one group pass the same borrowed slice, so
    /// a pointer-and-length match on the previous source reuses its id without hashing the IRI.
    /// A miss falls back to [`Self::intern`], so the result never depends on the memo.
    pub(super) fn intern_source(&mut self, iri: &'a str) -> EndpointId {
        if let Some((last, id)) = self.last_source
            && std::ptr::eq(last, iri)
        {
            return id;
        }
        let id = self.intern(iri);
        self.last_source = Some((iri, id));
        id
    }

    /// Intern an edge's target. Lowering hands every copy of one lowered target the same shared
    /// allocation (GitHub issue #480), so a run of edges to one long target (a swapped fan-out)
    /// reuses the previous target's id on a pointer-and-length match without hashing the IRI. A
    /// miss falls back to [`Self::intern`], so the result never depends on the memo.
    pub(super) fn intern_target(&mut self, iri: &'a str) -> EndpointId {
        if let Some((last, id)) = self.last_target
            && std::ptr::eq(last, iri)
        {
            return id;
        }
        let id = self.intern(iri);
        self.last_target = Some((iri, id));
        id
    }

    /// Intern an endpoint IRI, classifying it on first sight.
    pub(super) fn intern(&mut self, iri: &'a str) -> EndpointId {
        work::read_text(iri);
        if let Some(&id) = self.ids.get(iri) {
            return id;
        }
        // A `usize` index cannot overflow: every id is a distinct entry already held in memory.
        let id = EndpointId(self.endpoints.len());
        let endpoint = self.classify(iri);
        self.endpoints.push(endpoint);
        self.ids.insert(iri, id);
        id
    }

    /// The classification of an interned endpoint.
    pub(super) fn get(&self, id: EndpointId) -> &Endpoint<'a> {
        work::steps(1);
        &self.endpoints[id.0]
    }

    /// The endpoint's IRI as a diagnostic subject, allocated once and shared by every diagnostic
    /// that names this endpoint.
    pub(super) fn subject(&self, id: EndpointId) -> Arc<str> {
        let endpoint = &self.endpoints[id.0];
        Arc::clone(endpoint.subject.get_or_init(|| {
            work::read_text(endpoint.iri);
            Arc::from(endpoint.iri)
        }))
    }

    /// Mark `id` an end of an edge that survived the inactivity screen.
    pub(super) fn mark_surviving(&mut self, id: EndpointId) {
        self.endpoints[id.0].survives = true;
    }

    /// Mark `id`, a declared boundary output, as driven by an edge dropped for an inactive end.
    pub(super) fn mark_lost_driver(&mut self, id: EndpointId) {
        self.endpoints[id.0].lost_driver = true;
    }

    /// Every declared boundary input that is an end, in either authored role, of an edge that
    /// survived the inactivity screen: an edge dropped for an inactive end reads nothing.
    pub(super) fn boundary_inputs_read(&self) -> HashSet<&'a str> {
        self.endpoints
            .iter()
            .filter(|endpoint| endpoint.boundary_in && endpoint.survives)
            .map(|endpoint| endpoint.iri)
            .collect()
    }

    /// Every declared boundary output that a dropped edge drove and that no surviving edge names.
    pub(super) fn boundary_outputs_only_dropped(&self) -> HashSet<&'a str> {
        self.endpoints
            .iter()
            .filter(|endpoint| endpoint.boundary_out && endpoint.lost_driver && !endpoint.survives)
            .map(|endpoint| endpoint.iri)
            .collect()
    }

    fn classify(&self, iri: &'a str) -> Endpoint<'a> {
        let lookups = &self.lookups;
        let connector = lookups.conn_of_iri.get(iri).copied();
        let inactive = lookups.specialization.is_inactive(iri);
        let erased = lookups.erased_boundaries.contains(iri);
        let node = lookups.by_id.get(iri).copied();
        Endpoint {
            iri,
            inactive,
            boundary_in: lookups.boundary_in.contains(iri),
            boundary_out: lookups.boundary_out.contains(iri),
            connector,
            dir: connector.map(|id| lookups.connector_dirs[id.0 as usize]),
            node,
            boundary_type: lookups.boundary_types.get(iri).copied().flatten(),
            erased,
            declared_dir: inactive
                .then(|| lookups.inactive_dirs.get(iri).copied().flatten())
                .flatten(),
            declared_type: (inactive || erased)
                .then(|| {
                    node.and_then(|node| {
                        try_derive_value_type(node, &mut ResolverDiagnostics::new())
                    })
                })
                .flatten(),
            survives: false,
            lost_driver: false,
            subject: OnceCell::new(),
        }
    }
}

#[cfg(test)]
#[path = "connection_endpoints_tests.rs"]
mod tests;
