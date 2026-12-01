//! Direction of an authored relation with an inactive end at a nested-composite boundary (CDL
//! §7.7.4; owner ruling of 2026-12-01, issue #837).
//!
//! Step 9 drops a connection with an inactive end and compares the two ends' directions where
//! both have a flat role: a connector or a root port on the active side, a port its pruned owner
//! or the root declares on the inactive side. A relation touching a boundary port of a nested
//! composite is erased or re-anchored by lowering, so Step 9 never sees it whole: either the
//! relation is gone, or the nested port arrives as an erased end, whose role depends on which
//! side of its composite the peer sits. This pass orients such a relation from the containment
//! index, pruned nodes included, and refuses one whose ends both drive or are both driven, as a
//! deferred diagnostic without a subject like the other relations lowering erases.
//!
//! Pruned nodes claim no port in the active index, so their claims and their containment parents
//! are indexed separately ([`CompositeOrientation::index_pruned`]). A parent walk through pruned
//! containers takes at most [`MAX_COMPOSITE_NESTING_DEPTH`] hops, so the pass costs a bounded
//! number of lookups per authored edge; a relation beyond that depth is not oriented.

use oce_model::Dir;

use super::super::composite::MAX_COMPOSITE_NESTING_DEPTH;
use super::super::inactive_edges::listed_port_members;
use super::endpoints::Endpoint;
use super::*;

impl CompositeOrientation {
    /// Index each pruned node's port claims (its `hasInput` and `hasOutput`, and a pruned
    /// derivation-shaped instance's listed class ports) and the composite listing each pruned
    /// node in its `containsBlock`. Ports a pruned node lists are claimed only while they are
    /// inactive: a reinstated declared port keeps its owner's claim.
    pub(super) fn index_pruned(
        &mut self,
        doc: &CxfDocument,
        specialization: &Specialization,
        contains_referents: &HashSet<&str>,
    ) {
        let positions = &self.positions;
        for node in &doc.graph {
            let Some(&position) = positions.get(node.id.as_str()) else {
                continue;
            };
            if specialization.is_inactive(&node.id) {
                let mut claim = |port: &str, input: bool| {
                    if specialization.is_inactive(port) {
                        disagree_to_none(
                            self.pruned_claims.entry(port.to_owned()),
                            (position, input),
                        );
                    }
                };
                for port in node.has_input.iter() {
                    claim(&port.id, true);
                }
                for port in node.has_output.iter() {
                    claim(&port.id, false);
                }
                if is_derivation_shaped(node, contains_referents) {
                    for (member, dir) in listed_port_members(node) {
                        claim(member, dir == Dir::In);
                    }
                }
            }
            if is_runtime_composite(node) {
                for child in node.contains_block.iter().map(|child| child.id.as_str()) {
                    if let Some(&child_ix) = positions.get(child)
                        && specialization.is_inactive(child)
                    {
                        disagree_to_none(self.pruned_parents.entry(child_ix), position);
                    }
                }
            }
        }
    }

    /// First authored relation with exactly one inactive end that touches a nested composite's
    /// boundary and whose ends both drive or are both driven, as a deferred refusal.
    ///
    /// A relation Step 9 checks itself is skipped: one between flat roles, and one leaving a
    /// boundary the walk reached toward an inactive end its owner or the root declares, which
    /// Step 9 meets expanded onto the canonical driver.
    pub(in crate::resolve) fn inactive_relation_diagnostic(
        &self,
        canonical: &CanonicalConnections<'_>,
        reached_boundaries: &HashSet<EndpointIx>,
    ) -> Option<Diagnostic> {
        let endpoints = &canonical.endpoints;
        canonical.authored().iter().find_map(|&(source, target)| {
            let (active_ix, inactive_ix) = match (
                endpoints.get(source).inactive,
                endpoints.get(target).inactive,
            ) {
                (false, true) => (source, target),
                (true, false) => (target, source),
                _ => return None,
            };
            let (active, inactive) = (endpoints.get(active_ix), endpoints.get(inactive_ix));
            if !self.is_non_root_boundary(active) && !self.is_non_root_boundary(inactive) {
                return None;
            }
            let pruned = self.pruned_claims.get(inactive.iri).copied().flatten();
            let declared_flat = pruned.is_some() || self.is_root_port(inactive);
            if active_ix == source
                && active.elided
                && reached_boundaries.contains(&source)
                && declared_flat
            {
                return None;
            }
            let (inactive_polarity, location) = match inactive.role {
                Some(Some(_)) => (self.polarity(inactive, active)?, inactive.location?),
                Some(None) => return None,
                None => {
                    let (owner, input) = pruned?;
                    let polarity = if input {
                        Polarity::Sink
                    } else {
                        Polarity::Source
                    };
                    (polarity, owner)
                }
            };
            (self.polarity_toward(active, location)? == inactive_polarity).then(|| {
                Diagnostic::error(
                    DiagCode::DirectionMismatch,
                    "connection to an inactive conditional node is not output→input",
                )
            })
        })
    }

    /// Whether `port` is a boundary port the root itself claims.
    fn is_root_port(&self, port: &Endpoint<'_>) -> bool {
        matches!(
            port.role,
            Some(Some(Role::BoundaryInput(owner) | Role::BoundaryOutput(owner)))
                if Some(owner) == self.root
        )
    }

    /// `port`'s polarity toward a peer sitting in `location`, which may be a pruned node.
    fn polarity_toward(&self, port: &Endpoint<'_>, location: NodeIx) -> Option<Polarity> {
        let toward_interior = |composite: NodeIx| -> Option<bool> {
            Some(location == composite || self.inside_through_pruned(location, composite)?)
        };
        match port.role?? {
            Role::LeafOutput => Some(Polarity::Source),
            Role::LeafInput => Some(Polarity::Sink),
            Role::BoundaryInput(composite) if Some(composite) == self.root => {
                Some(Polarity::Source)
            }
            Role::BoundaryOutput(composite) if Some(composite) == self.root => Some(Polarity::Sink),
            Role::BoundaryInput(composite) => Some(if toward_interior(composite)? {
                Polarity::Source
            } else {
                Polarity::Sink
            }),
            Role::BoundaryOutput(composite) => Some(if toward_interior(composite)? {
                Polarity::Sink
            } else {
                Polarity::Source
            }),
        }
    }

    /// Whether `item` sits strictly inside `composite`, walking active parents and the parents of
    /// pruned nodes; `None` for non-tree containment, a pruned node two composites list, or a walk
    /// past [`MAX_COMPOSITE_NESTING_DEPTH`] hops.
    fn inside_through_pruned(&self, item: NodeIx, composite: NodeIx) -> Option<bool> {
        if !self.tree {
            return None;
        }
        let mut cursor = item;
        for _ in 0..=MAX_COMPOSITE_NESTING_DEPTH {
            let parent = match self.node_parents.get(&cursor) {
                Some(&parent) => parent,
                None => match self.pruned_parents.get(&cursor) {
                    Some(&parent) => parent?,
                    None => return Some(false),
                },
            };
            if parent == composite {
                return Some(true);
            }
            cursor = parent;
        }
        None
    }
}

/// Record `value` in an entry, or `None` where an earlier record disagrees.
fn disagree_to_none<K, V: PartialEq>(
    entry: std::collections::hash_map::Entry<'_, K, Option<V>>,
    value: V,
) {
    entry
        .and_modify(|recorded| {
            if recorded.as_ref() != Some(&value) {
                *recorded = None;
            }
        })
        .or_insert(Some(value));
}
