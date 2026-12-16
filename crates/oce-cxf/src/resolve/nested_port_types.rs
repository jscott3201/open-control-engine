//! The data type of a nested composite's own boundary ports (issue #831; owner ruling of
//! 2026-12-01: the type must be declared).
//!
//! Rule 6 erases a nested composite's boundary ports (`sub.u`, `sub.y`), and Step 10 compares the
//! types of the edges that survive, so nothing compared the type such a port declares: a port
//! with no `@type`, one whose `isOfDataType` names no type, and a Real port between two Integer
//! connectors all loaded. CDL §7.10 lets "only connectors that carry the same data type" be
//! connected, and a CDL connector is always an instance of a typed connector class, so two rules
//! now hold on every active boundary port of an active nested composite the root reaches:
//!
//! - **Declared.** Its type is derived as a connector's is, with the same diagnostics and the
//!   same codes: no recognised type is `malformed-document` naming the port, an `isOfDataType`
//!   that names no type `unresolved-reference` naming that IRI, and a String port
//!   `malformed-document` (§7.8). That is read where its terms are
//!   ([`nested_boundaries::check`](super::nested_boundaries::check)), which also holds the
//!   `min`, `max` and `nominal` of a port of no derivable type to grounding to a number.
//! - **Agreeing.** Its type equals that of every connector it is connected with: each relation
//!   between it and an active end (a block port, a node-less member the derivation synthesizes, a
//!   root boundary port or another nested port) whose type is known. A disagreement is
//!   `type-mismatch` with the message every other type refusal has, driving type first, subject
//!   the nested end (the driven one where both are nested), once per subject and pair of types:
//!   a port fanned out to many connectors of one other type is refused once.
//!
//! The relations are taken from lowering's canonical connections, before the ports are erased;
//! a block port's type is the connector's own, which Step 6 derives (from the class signature for
//! a member that declares none), so the comparison runs after Step 6
//! ([`NestedPortTypes::refuse_disagreement`]). A relation with an inactive end is Step 9's to
//! check, and is not recorded here. Work is linear in the canonical edge list: one set lookup a
//! relation, one map lookup an end, each IRI held once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::resolve::ResolverDiagnostics;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::ValueType;

use super::composite_orientation::{CanonicalConnections, EndpointIx, SharedIris};

/// One distinct end of the recorded relations.
#[derive(Clone, Debug)]
struct End {
    /// The endpoint IRI.
    iri: Arc<str>,
    /// The declared type of a nested boundary port; `None` for any other end, whose type is
    /// looked up once the connectors exist.
    nested: Option<ValueType>,
}

/// The relations that join a nested boundary port of a derived type, with each such port's type.
#[derive(Clone, Debug, Default)]
pub(super) struct NestedPortTypes {
    /// Every distinct end of a relation, in first-seen order.
    ends: Vec<End>,
    /// Active canonical components, for agreement after lowering.
    pub(super) signals: Vec<Vec<oce_model::SignalEndpoint>>,
    /// `(canonical source, canonical target)` as indices into `ends`, in canonical order, each
    /// pair of ends once.
    relations: Vec<(usize, usize)>,
}

impl NestedPortTypes {
    /// Record every canonical relation between two active ends at least one of which is a nested
    /// boundary port in `declared` (its type derived); a relation whose other end is a nested
    /// port of no derived type is not recorded, as that port is refused already.
    ///
    /// Each distinct endpoint's IRI is looked up in `declared` once and held once, so a long
    /// `@id` on many relations costs one hash and one allocation.
    pub(super) fn of(
        canonical: &CanonicalConnections<'_>,
        declared: &HashMap<&str, Option<ValueType>>,
    ) -> Self {
        if declared.is_empty() {
            return Self::default();
        }
        let endpoints = &canonical.endpoints;
        let kinds: Vec<Option<Option<ValueType>>> = (0..endpoints.len())
            .map(|ix| declared.get(endpoints.get(EndpointIx(ix)).iri).copied())
            .collect();
        let mut shared = SharedIris::new(endpoints);
        let mut end_of: Vec<Option<usize>> = vec![None; endpoints.len()];
        let mut ends = Vec::new();
        let mut end = |ix: EndpointIx| -> usize {
            *end_of[ix.0].get_or_insert_with(|| {
                ends.push(End {
                    iri: shared.get(ix),
                    nested: kinds[ix.0].flatten(),
                });
                ends.len() - 1
            })
        };
        let mut seen: HashSet<(EndpointIx, EndpointIx)> = HashSet::new();
        let mut relations = Vec::new();
        for source in (0..endpoints.len()).map(EndpointIx) {
            if endpoints.get(source).inactive {
                continue;
            }
            for &target in canonical.targets(source) {
                if endpoints.get(target).inactive {
                    continue;
                }
                let comparable = matches!(
                    (kinds[source.0], kinds[target.0]),
                    (Some(Some(_)), Some(Some(_)) | None) | (None, Some(Some(_)))
                );
                if comparable && seen.insert((source.min(target), source.max(target))) {
                    relations.push((end(source), end(target)));
                }
            }
        }
        Self {
            ends,
            relations,
            signals: Vec::new(),
        }
    }

    /// Refuse every recorded relation whose two ends' types are known and differ. `peer_type`
    /// gives the type of an end that is no nested port: a connector's, a root boundary port's,
    /// or `None` where there is none to compare (a dangling end is refused where it is read).
    /// It is asked once per distinct end.
    pub(super) fn refuse_disagreement(
        &self,
        peer_type: impl Fn(&str) -> Option<ValueType>,
        diags: &mut ResolverDiagnostics,
    ) {
        let types: Vec<Option<ValueType>> = self
            .ends
            .iter()
            .map(|end| end.nested.or_else(|| peer_type(&end.iri)))
            .collect();
        // A port fanned out to many connectors of one other type is one refusal, not one each.
        let mut raised: HashSet<(usize, ValueType, ValueType)> = HashSet::new();
        for &(source, target) in &self.relations {
            let (Some(from), Some(to)) = (types[source], types[target]) else {
                continue;
            };
            if from == to {
                continue;
            }
            let subject = if self.ends[target].nested.is_some() {
                target
            } else {
                source
            };
            if !raised.insert((subject, from, to)) {
                continue;
            }
            let subject = &self.ends[subject].iri;
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::TypeMismatch,
                    format!("connected types differ: {from:?} → {to:?}"),
                )
                .with_subject(Arc::clone(subject))
            });
        }
    }
}
