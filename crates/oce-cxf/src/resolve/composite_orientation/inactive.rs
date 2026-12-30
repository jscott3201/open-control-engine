//! Direction of an authored relation with an inactive end at a nested-composite boundary (CDL
//! §7.7.4; owner ruling of 2026-12-01, issues #837 and #849).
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
//! The same orientation anchors a relation whose inactive end drives an active nested port on
//! that inactive end, whichever end authors it ([`CompositeOrientation::inactive_pair`], issue
//! #849): authored on the nested port, the walk used to carry the port's live driver onto the
//! disabled driver, and Step 9 then saw two outputs joined, though the relation is legal.
//!
//! Pruned nodes claim no port in the active index, so their claims and their containment parents
//! are indexed separately ([`CompositeOrientation::index_pruned`]). A parent walk through pruned
//! containers takes at most [`MAX_COMPOSITE_NESTING_DEPTH`] + 1 hops, so the pass costs a bounded
//! number of lookups per authored edge. A relation beyond that depth is not oriented here; where
//! it meets a nested boundary port, active or disabled, `dropped_drivers` refuses that port
//! (issues #855, #866 and #907).
//!
//! A port the declarations of inactive nodes give two directions has none to check, so a relation
//! to it would load whatever it joins: such a port is refused where a relation names it
//! ([`refuse_undirected_inactive_ends`], issue #849). A port two or more distinct pruned nodes
//! claim, two of which do not nest in one another, has no owner to start the walk from, so no
//! side either ([`ClaimOwner::Unowned`]): where it meets a nested boundary port, `dropped_drivers`
//! refuses that port (issue #907). Claimants each of which contains the next (a pruned composite
//! listing its pruned child's port as its own output) give the port its innermost claimant as
//! owner (owner ruling of 2026-12-04), and a walk that cannot tell whether they nest leaves the
//! port's side underivable. [`Unowned`] records every reason found, from every claimant's walk,
//! so what is refused does not depend on the claimants' order in `@graph`.

use std::collections::hash_map::Entry;

use crate::key::KeySet;
use crate::resolve::ResolverDiagnostics;
use crate::work;
use oce_model::Dir;

use super::super::composite::MAX_COMPOSITE_NESTING_DEPTH;
use super::super::inactive_edges::listed_port_members;
use super::endpoints::{Endpoint, LoweringEndpoints};
use super::*;

pub(super) const UNDIRECTED_PORT: &str = "inactive conditional port is declared both an input and \
    an output, so a connection to it has no direction";

impl CompositeOrientation {
    /// Index each pruned node's port claims (its `hasInput` and `hasOutput`, and a pruned
    /// derivation-shaped instance's listed class ports) and the composite listing each pruned
    /// node in its `containsBlock`. Ports a pruned node lists are claimed only while they are
    /// inactive: a reinstated declared port keeps its owner's claim. The pruned nodes that list a
    /// port as their own output are recorded beside it, active ports apart from disabled
    /// boundary ports of nested composites, inputs and outputs alike (issue #907).
    ///
    /// A port two or more distinct pruned nodes claim is resolved once the parents are indexed
    /// ([`Self::claimant_owner`]): owned by the innermost where the claimants nest in one
    /// another, otherwise owned by none, with every reason found. Runs after the active parents
    /// are indexed.
    pub(super) fn index_pruned<'d>(
        &mut self,
        doc: &'d CxfDocument,
        specialization: &Specialization,
        contains_referents: &HashSet<&str>,
    ) {
        // Every distinct claimant, in `@graph` order, of each port more than one pruned node
        // claims; the first claimant first.
        let mut claimants: HashMap<&'d str, Vec<Key<NodeIx>>> = HashMap::new();
        let positions = &self.positions;
        for node in &doc.graph {
            let Some(&position) = positions.get(node.id.as_str()) else {
                continue;
            };
            if specialization.is_inactive(&node.id) {
                let mut claim = |port: &'d str, input: bool| {
                    work::read_text(port);
                    if specialization.is_inactive(port) {
                        match self.pruned_claims.entry(port.to_owned()) {
                            Entry::Occupied(mut entry) => {
                                let claim = entry.get_mut();
                                claim.record_direction(input);
                                if let ClaimOwner::One(first) = claim.owner
                                    && first != position
                                {
                                    claimants
                                        .entry(port)
                                        .or_insert_with(|| vec![Key::new(first)])
                                        .push(Key::new(position));
                                }
                            }
                            Entry::Vacant(entry) => {
                                entry.insert(PrunedClaim::new(position, input));
                            }
                        }
                        // A disabled boundary port of a nested composite, input or output.
                        let nested = (self.outputs.contains(port)
                            && !self.top_outputs.contains(port))
                            || (self.inputs.contains(port) && !self.top_inputs.contains(port));
                        if !input && nested {
                            self.disabled_boundary_listers
                                .entry(port.to_owned())
                                .or_default()
                                .push(Key::new(position));
                        }
                    } else if !input {
                        self.pruned_output_listers
                            .entry(port.to_owned())
                            .or_default()
                            .push(Key::new(position));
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
        #[expect(
            clippy::iter_over_hash_type,
            reason = "each port's owner is resolved from its own set of claimants alone; \
                      visit order is unobservable"
        )]
        for (port, owners) in claimants {
            let owner = self.claimant_owner(&owners);
            if let Some(claim) = self.pruned_claims.get_mut(port) {
                claim.owner = owner;
            }
        }
    }

    /// The owner of a port the pruned nodes `owners` all claim (owner ruling of 2026-12-04 on
    /// issue #907), a property of the set of claimants, whatever their `@graph` order.
    ///
    /// The innermost claimant where each contains the next, as a pruned composite listing its
    /// pruned child's port as its own output does: all of them then sit on one side of any active
    /// composite. That claimant is the only one whose walk up through its parents, within the
    /// walk's bound, meets every other claimant. Otherwise [`ClaimOwner::Unowned`],
    /// with every condition found: `shared` where the claimants whose walk reaches the top do not
    /// nest in one another, and `too_deep` or `listed_twice` where a claimant's walk fails, past
    /// its bound or at a node two composites list, so that its place, and the port's side, cannot
    /// be derived. Each claimant costs at most two bounded walks, and nothing returns early on a
    /// condition, so no condition depends on the order the claimants are read in.
    fn claimant_owner(&self, owners: &[Key<NodeIx>]) -> ClaimOwner {
        work::steps(owners.len());
        let mut distinct = owners.to_vec();
        distinct.sort_unstable();
        distinct.dedup();
        if let [only] = &distinct[..] {
            return ClaimOwner::One(*only.value());
        }
        let claimants: KeySet<NodeIx> = distinct.iter().copied().collect();
        let mut unowned = Unowned::default();
        let mut innermost = Vec::new();
        let mut reached_top = Vec::new();
        for &claimant in &distinct {
            match self.meets_every_other(claimant, &claimants) {
                Ok(true) => innermost.push(claimant),
                Ok(false) => reached_top.push(claimant),
                Err(Sideless::TooDeep) => unowned.too_deep = true,
                Err(Sideless::ListedTwice) => unowned.listed_twice = true,
                Err(Sideless::NotATree) => {}
            }
        }
        match &innermost[..] {
            [only] => return ClaimOwner::One(*only.value()),
            // Claimants that each contain the other sit in a cycle among pruned composites,
            // whose walks never reach the top: as past the bound (issue #855).
            [] => {}
            _ => unowned.too_deep = true,
        }
        let topped: KeySet<NodeIx> = reached_top.iter().copied().collect();
        // Every walk from a member of `topped` reached the top before, so none fails here.
        unowned.shared = reached_top.len() > 1
            && !reached_top
                .iter()
                .any(|&claimant| self.meets_every_other(claimant, &topped) == Ok(true));
        ClaimOwner::Unowned(unowned)
    }

    /// Whether the walk up from `item` (one of `claimants`) through active and pruned parents
    /// meets every other member of `claimants` within the walk's bound: `Ok(false)` where it
    /// reaches the top first, and the failures of [`Self::walk_through_pruned`], whose hops it
    /// takes, where it stops short of both. A walk into a cycle among pruned composites meets
    /// each of its members in one lap and then goes round until the bound, so a member counts
    /// once and `item` never counts as met.
    fn meets_every_other(
        &self,
        item: Key<NodeIx>,
        claimants: &KeySet<NodeIx>,
    ) -> Result<bool, Sideless> {
        let item = *item.value();
        let mut met = KeySet::default();
        self.walk_up(item, |parent| {
            let key = Key::new(parent);
            if parent != item && claimants.contains(&key) {
                met.insert(key);
            }
            met.len() + 1 == claimants.len()
        })
    }

    /// The canonical orientation of an authored relation with an inactive end (issue #849).
    ///
    /// One whose inactive end drives an active nested boundary port (a pruned output on the side
    /// the port is driven from, or a disabled port of the composite's own interface feeding it) is
    /// anchored on the inactive end: kept when the inactive end authors it, swapped when the port
    /// does. Any other is left as authored. Neither end is ever dropped here; Step 9 drops the
    /// edge and the walk, which skips an inactive source, never carries the port's driver onto it.
    pub(super) fn inactive_pair(
        &self,
        endpoints: &LoweringEndpoints<'_>,
        source: EndpointIx,
        target: EndpointIx,
    ) -> (EndpointIx, EndpointIx, Verdict) {
        let untouched = (source, target, Verdict::Untouched);
        let (active, inactive) = match (
            endpoints.get(source).inactive,
            endpoints.get(target).inactive,
        ) {
            (false, true) => (source, target),
            (true, false) => (target, source),
            _ => return untouched,
        };
        let active_port = endpoints.get(active);
        if !active_port.elided {
            return untouched;
        }
        let Some((Polarity::Source, location)) =
            self.inactive_end(endpoints.get(inactive), active_port)
        else {
            return untouched;
        };
        if self.polarity_toward(active_port, location) != Some(Polarity::Sink) {
            return untouched;
        }
        let verdict = if inactive == source {
            Verdict::Keep
        } else {
            Verdict::Swap
        };
        (inactive, active, verdict)
    }

    /// The polarity of the inactive end `port` toward its active `peer`, and the node it sits in:
    /// from its role in the active index (a conditional port of an active composite, the root's
    /// included), or from the claim of the pruned node that lists it, read like a leaf's port.
    /// `None` for a conflicted claim, a port two pruned nodes claim ([`ClaimOwner::Unowned`]) or a
    /// location that cannot be derived.
    pub(super) fn inactive_end(
        &self,
        port: &Endpoint<'_>,
        peer: &Endpoint<'_>,
    ) -> Option<(Polarity, NodeIx)> {
        match port.role {
            Some(Some(_)) => Some((self.polarity(port, peer)?, port.location?)),
            Some(None) => None,
            None => {
                let (owner, input) = port.pruned?.sole()?;
                let polarity = if input {
                    Polarity::Sink
                } else {
                    Polarity::Source
                };
                Some((polarity, owner))
            }
        }
    }

    /// First authored relation with exactly one inactive end that touches a nested composite's
    /// boundary and whose ends both drive or are both driven, as a deferred refusal.
    ///
    /// A relation Step 9 checks itself is skipped: one between flat roles, and one leaving a
    /// boundary the walk reached toward an inactive end its owner or the root declares, which
    /// Step 9 meets expanded onto the canonical driver. A relation anchored on its inactive end
    /// ([`Self::inactive_pair`]) has ends of two polarities and is never refused here.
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
            let declared_flat = inactive.pruned.and_then(PrunedClaim::sole).is_some()
                || self.is_root_port(inactive);
            if active_ix == source
                && active.elided
                && reached_boundaries.contains(&source)
                && declared_flat
            {
                return None;
            }
            let (inactive_polarity, location) = self.inactive_end(inactive, active)?;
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
    pub(super) fn polarity_toward(
        &self,
        port: &Endpoint<'_>,
        location: NodeIx,
    ) -> Option<Polarity> {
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

    /// Whether `item` sits strictly inside `composite` ([`Self::walk_through_pruned`]); `None`
    /// where the walk cannot tell.
    pub(super) fn inside_through_pruned(&self, item: NodeIx, composite: NodeIx) -> Option<bool> {
        self.walk_through_pruned(item, composite).ok()
    }

    /// Whether `item` sits strictly inside `composite`, walking active parents and the parents of
    /// pruned nodes. [`Sideless::NotATree`] for active containment that is no tree;
    /// [`Sideless::ListedTwice`] where a pruned node on the way is listed by more than one
    /// composite; [`Sideless::TooDeep`] for a walk that takes [`MAX_COMPOSITE_NESTING_DEPTH`] + 1
    /// hops without reaching `composite` or the top, which only a chain of pruned containers can
    /// make: the containment walk refuses an active chain that deep before this index is built.
    pub(super) fn walk_through_pruned(
        &self,
        item: NodeIx,
        composite: NodeIx,
    ) -> Result<bool, Sideless> {
        self.walk_up(item, |parent| parent == composite)
    }

    /// Walk up from `item` through active and pruned parents, at most
    /// [`MAX_COMPOSITE_NESTING_DEPTH`] + 1 hops, offering each parent to `stop`: `Ok(true)` at
    /// the first parent it accepts, `Ok(false)` at the top, or why the walk cannot go on. A
    /// cycle among pruned composites is gone round until the bound.
    fn walk_up(
        &self,
        item: NodeIx,
        mut stop: impl FnMut(NodeIx) -> bool,
    ) -> Result<bool, Sideless> {
        if !self.tree {
            return Err(Sideless::NotATree);
        }
        work::walk();
        let mut cursor = item;
        for _ in 0..=MAX_COMPOSITE_NESTING_DEPTH {
            work::steps(1);
            let parent = match self.node_parents.get(&cursor) {
                Some(&parent) => parent,
                None => match self.pruned_parents.get(&cursor) {
                    Some(&parent) => parent.ok_or(Sideless::ListedTwice)?,
                    None => return Ok(false),
                },
            };
            if stop(parent) {
                return Ok(true);
            }
            cursor = parent;
        }
        Err(Sideless::TooDeep)
    }
}

/// Why [`CompositeOrientation::walk_through_pruned`] cannot tell which side of a composite a node
/// sits on.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Sideless {
    /// Active containment is not a tree: a child two composites list, or a cycle, each refused
    /// where the containment walk meets it (`shared-instance`, `composite/contains-cycle`).
    NotATree,
    /// A pruned node on the way is listed by more than one composite (owner ruling of
    /// 2026-12-01, issue #855). The containment walk does not enter pruned nodes, so nothing
    /// else refuses that.
    ListedTwice,
    /// The walk took [`MAX_COMPOSITE_NESTING_DEPTH`] + 1 hops through pruned containers without
    /// reaching the composite or the top (issue #855).
    TooDeep,
}

/// Refuse every port that the declarations of inactive nodes give two directions (a pruned node
/// listing it as an input and another, or the same one, as an output; or the root declaring it
/// one way and a pruned node the other) and that is the inactive end of an authored relation
/// whose other end is active (issue #849). Step 9 compares such a relation's directions only
/// where the inactive end has one, so without this a second disabled node listing `dis.y` as an
/// input let `src.y → dis.y`, two outputs, load.
///
/// `declared` is [`declared_dirs`](super::super::inactive_edges::declared_dirs) of the document
/// for its root: `Some(None)` is a port whose declarations disagree. Refused as
/// `direction-mismatch` with the port as subject, once per port, in authored order, unless a
/// conflicting active declaration already accounts for it (see [`Endpoint::malformed_port_claim`]). Each
/// distinct inactive end is looked up once, so a long `@id` authored on many edges is hashed
/// once, not once an edge.
pub(in crate::resolve) fn refuse_undirected_inactive_ends(
    canonical: &CanonicalConnections<'_>,
    declared: &HashMap<&str, Option<Dir>>,
    diags: &mut ResolverDiagnostics,
) {
    let endpoints = &canonical.endpoints;
    let mut seen = vec![false; endpoints.len()];
    for &(source, target) in canonical.authored() {
        let inactive = match (
            endpoints.get(source).inactive,
            endpoints.get(target).inactive,
        ) {
            (false, true) => target,
            (true, false) => source,
            _ => continue,
        };
        if std::mem::replace(&mut seen[inactive.0], true) {
            continue;
        }
        let port = endpoints.get(inactive);
        if !port.malformed_port_claim() && declared.get(port.iri) == Some(&None) {
            diags.raise(|| {
                Diagnostic::error(DiagCode::DirectionMismatch, UNDIRECTED_PORT)
                    .with_subject(port.iri.to_owned())
            });
        }
    }
}

/// What the pruned nodes listing one inactive port in their `hasInput` or `hasOutput` claim
/// about it ([`CompositeOrientation::index_pruned`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct PrunedClaim {
    /// The pruned node it sits in.
    owner: ClaimOwner,
    /// Whether it is claimed as an input; `None` where the claims disagree.
    input: Option<bool>,
}

/// The pruned node an inactive port sits in, as its claims tell it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ClaimOwner {
    /// One pruned node claims it, or each of its claimants contains the next and this is the
    /// innermost (owner ruling of 2026-12-04 on issue #907).
    One(NodeIx),
    /// No one claimant owns it, so it has no side (issue #907): what was found.
    Unowned(Unowned),
}

/// Why a port several pruned nodes claim has no one owner
/// ([`CompositeOrientation::claimant_owner`]); every condition found is set.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Unowned {
    /// Two claimants whose walk reaches the top do not nest in one another.
    pub(super) shared: bool,
    /// A claimant's walk passes its bound.
    pub(super) too_deep: bool,
    /// A claimant's walk meets a pruned node more than one composite lists.
    pub(super) listed_twice: bool,
}

impl PrunedClaim {
    /// The claim of one pruned node, `owner`.
    fn new(owner: NodeIx, input: bool) -> Self {
        Self {
            owner: ClaimOwner::One(owner),
            input: Some(input),
        }
    }

    /// Add the direction of another claim: a direction that disagrees is lost.
    fn record_direction(&mut self, input: bool) {
        if self.input != Some(input) {
            self.input = None;
        }
    }

    /// The owner and direction of a port its claims give one owner and one direction.
    pub(super) fn sole(self) -> Option<(NodeIx, bool)> {
        match self.owner {
            ClaimOwner::One(owner) => Some((owner, self.input?)),
            ClaimOwner::Unowned(_) => None,
        }
    }

    /// Whether every claim gives the port one direction.
    pub(super) fn directed(self) -> bool {
        self.input.is_some()
    }
}

/// Where the inactive end `port` sits, whatever its direction: the node its role in the active
/// index places it in, or the owner its pruned claims give ([`ClaimOwner`]). `None` for a
/// conflicted active claim, no claim, or a location that cannot be named; the caller then reads
/// nothing for it.
pub(super) fn inactive_owner(port: &Endpoint<'_>) -> Option<ClaimOwner> {
    match port.role {
        Some(Some(_)) => port.location.map(ClaimOwner::One),
        Some(None) => None,
        None => port.pruned.map(|claim| claim.owner),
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
