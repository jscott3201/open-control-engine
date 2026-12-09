//! A nested composite's boundary port whose every driver was dropped (CDL §7.7.4; owner rulings
//! of 2026-12-01, issues #849 and #855).
//!
//! Step 9 refuses a declared root output whose every connection was dropped for an inactive end
//! (issue #837), because §7.7.4 assumes the block upstream of an output is present. A nested
//! composite's boundary ports are erased by lowering, so Step 9 never sees their drivers: with
//! the only driver disabled, whatever the port fed was left with no driver and only warned, or
//! refused for its own reason. Modelica's balanced-model rule holds each component's outputs to
//! an equation inside it and its inputs to a connection outside it, so the same refusal applies
//! at a nested boundary, at any depth, on either side:
//!
//! - an active nested output that had an interior driver, all of whose interior drivers were
//!   dropped (`sub.dis.y → sub.y → y`; issue #849);
//! - an active nested input that had a driver outside its composite, all of whose drivers there
//!   were dropped (`dis.y → sub.u → sub.y → y`; issue #855).
//!
//! Each is refused with `inactive-conditional-node`, the nested port as subject. The rule is
//! local to the nested boundary, read from the authored relations and the containment index,
//! pruned nodes included. A port is driven from one side of its composite: an output from inside
//! it (or from the composite's own interface), an input from outside it.
//!
//! - **A dropped driver** is an inactive end related to the port that drives it from the side it
//!   is driven from ([`CompositeOrientation::inactive_end`]), whichever end authors the relation;
//!   or a pruned node on that side that lists the port as its own output, which the composite
//!   declares and so keeps active (`sub` listing its disabled child's `sub.dis.y` as its output,
//!   or its disabled sibling's `dis.y` as its input).
//! - **A live driver** is any active end related to the port, unless the relation orients with
//!   the port driving it. An unoriented or contradictory relation counts as live: it is refused
//!   where it is checked, and this rule refuses only a port with no possible driver left.
//!
//! A port that never had a driver is not refused here: a root output it feeds still warns
//! `undriven-boundary-output`, and a block input it feeds is refused by single assignment. What a
//! refused port fed keeps its own findings beside this one, as it does for a dropped root-level
//! driver. An active port that drives another (a nested output whose own driver was dropped,
//! feeding `sub.u`) is a live driver, so a chain is refused once, where its driver was dropped.
//!
//! **A side the walk cannot tell** (issue #855): the side of a pruned node is read by a walk
//! through pruned containers ([`CompositeOrientation::walk_through_pruned`]). An inactive end
//! related to an active nested port, or a pruned node listing one as its output, whose side that
//! walk cannot tell is neither a driver to count nor an end whose direction can be checked, so
//! the port is refused as `malformed-document`, the port as subject, whatever else drives it:
//!
//! - past the walk's bound of [`MAX_COMPOSITE_NESTING_DEPTH`] + 1 hops, with the
//!   `composite/nesting-too-deep` tag: a connection across about 64 pruned containers, or across
//!   a cycle among pruned composites, which the walk follows round until its bound;
//! - where the node, or a pruned composite it sits in, is listed by more than one composite
//!   (owner ruling of 2026-12-01), with the `composite/shared-inactive-instance` tag. The
//!   containment walk does not enter pruned nodes, so nothing else refuses such a listing, and it
//!   is refused only here, at a nested boundary: a disabled node listed twice that meets no
//!   nested port is dropped with its edges as before (GitHub #194);
//! - where the inactive end is a port two or more distinct pruned nodes list in `hasInput` or
//!   `hasOutput`, two of which do not nest in one another, and no active node does (owner
//!   rulings of 2026-12-04, issue #907), with the `composite/shared-inactive-port` tag: the walk
//!   starts from a port's one owner, so such a port has no side. Claimants each of which
//!   contains the next (a pruned composite listing its pruned child's port as its own output)
//!   give the port its innermost claimant as owner, and it is read as one claimant's port is.
//!   Siblings, two claimants that share a pruned parent but nest in neither direction, stay
//!   shared even where that parent lists the port too. Otherwise each claimant's walk is taken,
//!   whatever their `@graph` order, and the port is refused once for each reason found, under
//!   that reason's tag: claimants two of which do not nest, a walk past its bound, a walk
//!   meeting a node two composites list. The tag is a sibling of
//!   `composite/shared-inactive-instance`, which says that a composite's `containsBlock` lists a
//!   node twice, not a port. A port whose claims also
//!   disagree on its direction is refused itself, as `direction-mismatch`, where a relation to an
//!   active end names it ([`refuse_undirected_inactive_ends`]), so it adds nothing at an active
//!   nested port; at a disabled one that refusal does not reach, and the port is refused here. A
//!   shared port that meets no nested boundary port keeps its outcome.
//!
//! The tags are written inline, as the containment walk's own `composite/nesting-too-deep` is;
//! none is a rule of the published composite-rule catalog.
//! If distinct active nodes claim an inactive connector at a nested boundary, the connector
//! itself gets the ordinary untagged multiple-instance-port refusal (issue #912).
//!
//! **A disabled nested port**, input or output, is held to the same rule (issues #866 and #907;
//! owner rulings of 2026-12-03 and 2026-12-04, one rule with no exception): a disabled boundary
//! port of an active nested composite is refused, with the same code and words, when an inactive
//! end related to it, a driver or a reader, or a pruned node listing it as its own output, has a
//! side the walk cannot tell, whatever it is related to and whatever else drives it. Only the
//! end's side is read, so an end its one pruned owner declares both an input and an output is
//! walked from that owner too. Its
//! neighbours are often disabled with it, under one guard, and whether a disabled output's
//! drivers sat inside its composite decides how a relation with an input of that composite reads
//! (`same_composite`). An active end related to it sits in active containment, which the
//! containment walk has already bounded and held to a tree, so only a relation whose ends are
//! both disabled is read for it. It is refused for nothing else here: a disabled port is removed
//! with its connections.
//!
//! Active containment that is no tree is already refused (`shared-instance`,
//! `composite/contains-cycle`), so it adds nothing here.
//!
//! The pass raises its refusals in `@graph` order of their subject, so which of them a full
//! diagnostic list keeps does not depend on hash order. The importer sorts the list it reports
//! (`finalize_diags`): first by the subject's connector id where the subject is a connector's
//! IRI, those subjects first, then by the subject itself, the code and the message.
//!
//! Cost: one pass over the authored edges, each distinct relation with an inactive end
//! classified with one bounded walk, and each distinct relation between two disabled ends with
//! at most two; whether a port's claimants nest is told once per port when the index is built,
//! with at most two bounded walks per claimant, and read from the interned claim; one bounded walk
//! per pruned lister of a boundary port or of a disabled nested port; one refusal per port and
//! kind, each subject one copy of an `@id`, raised through the bounded diagnostic list.

use oce_diag::DiagnosticList;

use super::super::composite::MAX_COMPOSITE_NESTING_DEPTH;
use super::inactive::{ClaimOwner, PrunedClaim, Sideless, inactive_owner};
use super::*;

/// Why a nested boundary port or its peer is refused here.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Finding {
    /// Every driver it had was dropped; `input` tells an input from an output.
    Dropped { input: bool },
    /// An inactive node related to it sits past the walk's bound.
    TooDeep,
    /// An inactive node related to it, or a pruned composite that node sits in, is listed by
    /// more than one composite.
    ListedTwice,
    /// An inactive port related to it is claimed by two or more distinct pruned nodes.
    SharedPort,
    /// The inactive port itself has conflicting active owners (issue #912).
    ActiveOwners,
}

impl Finding {
    /// The refusal a side the walk cannot tell makes, if any: none for active containment that
    /// is no tree, which is refused where the containment walk meets it.
    fn of_sideless(reason: Sideless) -> Option<Self> {
        match reason {
            Sideless::TooDeep => Some(Self::TooDeep),
            Sideless::ListedTwice => Some(Self::ListedTwice),
            Sideless::NotATree => None,
        }
    }

    /// The refusal of the port the finding is about, without its subject.
    fn diagnostic(self) -> Diagnostic {
        match self {
            Self::Dropped { input: false } => Diagnostic::error(
                DiagCode::InactiveConditionalNode,
                "nested composite output is driven only by inactive conditional nodes",
            ),
            Self::Dropped { input: true } => Diagnostic::error(
                DiagCode::InactiveConditionalNode,
                "nested composite input is driven only by inactive conditional nodes",
            ),
            Self::TooDeep => Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "composite/nesting-too-deep: the side of an inactive conditional node \
                     connected to, or listing, this nested composite port cannot be derived: its \
                     containsBlock containment is a cycle or nests deeper than the supported \
                     depth ({MAX_COMPOSITE_NESTING_DEPTH})"
                ),
            ),
            Self::ListedTwice => Diagnostic::error(
                DiagCode::MalformedDocument,
                "composite/shared-inactive-instance: the side of an inactive conditional node \
                 connected to, or listing, this nested composite port cannot be derived: more \
                 than one composite lists it, or a disabled composite it sits in, in \
                 containsBlock",
            ),
            Self::SharedPort => Diagnostic::error(
                DiagCode::MalformedDocument,
                "composite/shared-inactive-port: the side of an inactive conditional port \
                 connected to this nested composite port cannot be derived: more than one \
                 inactive node lists it in hasInput or hasOutput",
            ),
            Self::ActiveOwners => crate::resolve::diags::shared_instance_port(),
        }
    }
}

/// What the pruned nodes listing one nested port as their own output tell about it.
#[derive(Clone, Copy, Debug, Default)]
struct ListerSides {
    /// One sits on the side the port is driven from.
    drove: bool,
    /// The side of one sits past the walk's bound.
    too_deep: bool,
    /// One, or a pruned composite it sits in, is listed by more than one composite.
    listed_twice: bool,
}

impl CompositeOrientation {
    /// Refuse every active nested composite boundary port whose every driver was dropped, and
    /// every nested boundary port, active or disabled, related to or listed by an inactive node
    /// whose side the walk cannot tell (see the module documentation).
    pub(in crate::resolve) fn refuse_dropped_nested_drivers(
        &self,
        canonical: &CanonicalConnections<'_>,
        diags: &mut DiagnosticList,
    ) {
        let endpoints = &canonical.endpoints;
        let mut dropped: HashSet<EndpointIx> = HashSet::new();
        let mut live: HashSet<EndpointIx> = HashSet::new();
        let mut sideless: HashSet<(EndpointIx, Finding)> = HashSet::new();
        // A relation authored again classifies as it did: each distinct one is walked once.
        let mut classified: HashSet<(EndpointIx, EndpointIx)> = HashSet::new();
        for &(source, target) in canonical.authored() {
            let (source_port, target_port) = (endpoints.get(source), endpoints.get(target));
            // A relation with no nested boundary port is no concern here: flat documents build no
            // per-relation set.
            let roles = [source_port, target_port].map(|port| self.nested_role(port.role));
            if roles == [None, None] || !classified.insert((source, target)) {
                continue;
            }
            // Step 5b does not see an inactive connector. Its active ownership was classified
            // once at interning; report the connector once however many nested ports it meets.
            for (other, peer_role) in [(source, roles[1]), (target, roles[0])] {
                let end = endpoints.get(other);
                if peer_role.is_some() && end.inactive && end.shared_active {
                    sideless.insert((other, Finding::ActiveOwners));
                }
            }
            match (source_port.inactive, target_port.inactive) {
                (false, false) => {
                    let nested = [source, target]
                        .map(|port| self.nested_boundary(endpoints.get(port)).is_some());
                    if nested == [false, false] {
                        continue;
                    }
                    let (driver, _, verdict) = self.canonical_pair(endpoints, source, target);
                    let oriented = matches!(verdict, Verdict::Keep | Verdict::Swap);
                    for (port, other, nested) in
                        [(source, target, nested[0]), (target, source, nested[1])]
                    {
                        if nested && !(oriented && driver == port && other != port) {
                            live.insert(port);
                        }
                    }
                }
                (false, true) | (true, false) => {
                    let (active, inactive) = if source_port.inactive {
                        (target, source)
                    } else {
                        (source, target)
                    };
                    let (active_port, inactive_port) =
                        (endpoints.get(active), endpoints.get(inactive));
                    let Some(boundary) = self.nested_boundary(active_port) else {
                        continue;
                    };
                    let Some((polarity, location)) = self.inactive_end(inactive_port, active_port)
                    else {
                        // A port two pruned nodes claim one way, which do not nest, has no side
                        // (issue #907); one whose claims disagree is refused itself, where
                        // `refuse_undirected_inactive_ends` meets this relation.
                        if inactive_port.pruned.is_some_and(PrunedClaim::directed)
                            && let Some(owner) = inactive_owner(inactive_port)
                        {
                            for finding in self.side_findings(boundary, owner).into_iter().flatten()
                            {
                                sideless.insert((active, finding));
                            }
                        }
                        continue;
                    };
                    match self.on_driven_side(boundary, location) {
                        Ok(true) if polarity == Polarity::Source => {
                            dropped.insert(active);
                        }
                        Ok(_) => {}
                        Err(reason) => {
                            if let Some(finding) = Finding::of_sideless(reason) {
                                sideless.insert((active, finding));
                            }
                        }
                    }
                }
                (true, true) => {
                    // A disabled nested port, input or output, related to an inactive end, a
                    // driver or a reader, whose side the walk cannot tell (issues #866 and #907).
                    // Only the side is read, so the end's direction is not needed: a port its one
                    // owner declares both ways is walked from that owner.
                    for (port, other) in [(source, target), (target, source)] {
                        let (port_end, other_end) = (endpoints.get(port), endpoints.get(other));
                        let Some(boundary) = self.nested_role(port_end.role) else {
                            continue;
                        };
                        if let Some(owner) = inactive_owner(other_end) {
                            for finding in self.side_findings(boundary, owner).into_iter().flatten()
                            {
                                sideless.insert((port, finding));
                            }
                        }
                    }
                }
            }
        }
        // Collected from hash containers, then put in `@graph` order: no hash order leaks.
        let mut refused: Vec<(usize, &str, Finding)> = Vec::new();
        refused.extend(
            dropped
                .iter()
                .filter(|port| !live.contains(port))
                .filter_map(|&port| {
                    let endpoint = endpoints.get(port);
                    let (_, input) = self.nested_boundary(endpoint)?;
                    Some((endpoint.position, endpoint.iri, Finding::Dropped { input }))
                }),
        );
        refused.extend(sideless.iter().map(|&(port, finding)| {
            let endpoint = endpoints.get(port);
            (endpoint.position, endpoint.iri, finding)
        }));
        // A pruned node on the driven side listing an active port as its own output drove it; one
        // listing an active port or a disabled nested port may have no side to tell.
        let active_listers = self.pruned_output_listers.iter().map(|entry| (entry, true));
        let disabled_listers = self
            .disabled_boundary_listers
            .iter()
            .map(|entry| (entry, false));
        refused.extend(
            active_listers
                .chain(disabled_listers)
                .filter_map(|((port, listers), active)| {
                    Some((port.as_str(), self.nested_owner(port)?, listers, active))
                })
                .flat_map(|(port, boundary, listers, active)| {
                    let sides = self.listers_sides(boundary, listers);
                    let drove = active
                        && sides.drove
                        && !endpoints.lookup(port).is_some_and(|ix| live.contains(&ix));
                    let position = self.position(port);
                    let input = boundary.1;
                    [
                        drove.then_some((position, port, Finding::Dropped { input })),
                        sides.too_deep.then_some((position, port, Finding::TooDeep)),
                        sides
                            .listed_twice
                            .then_some((position, port, Finding::ListedTwice)),
                    ]
                })
                .flatten(),
        );
        refused.sort_unstable();
        refused.dedup();
        for (_, port, finding) in refused {
            diags.raise(|| finding.diagnostic().with_subject(port.to_owned()));
        }
    }

    /// The refusals of the nested boundary port `boundary` that an inactive end sitting in
    /// `owner` makes when its side cannot be told: none, one, or, for a port with no one owner,
    /// one per condition found.
    fn side_findings(&self, boundary: (NodeIx, bool), owner: ClaimOwner) -> [Option<Finding>; 3] {
        match owner {
            ClaimOwner::One(location) => [
                self.on_driven_side(boundary, location)
                    .err()
                    .and_then(Finding::of_sideless),
                None,
                None,
            ],
            ClaimOwner::Unowned(unowned) => [
                unowned.shared.then_some(Finding::SharedPort),
                unowned.too_deep.then_some(Finding::TooDeep),
                unowned.listed_twice.then_some(Finding::ListedTwice),
            ],
        }
    }

    /// What the pruned nodes `listers`, each listing the nested boundary port `boundary` as its
    /// own output, tell about it ([`ListerSides`]); stops once everything is known.
    fn listers_sides(&self, boundary: (NodeIx, bool), listers: &[NodeIx]) -> ListerSides {
        let mut sides = ListerSides::default();
        for &lister in listers {
            match self.on_driven_side(boundary, lister) {
                Ok(on_side) => sides.drove |= on_side,
                Err(Sideless::TooDeep) => sides.too_deep = true,
                Err(Sideless::ListedTwice) => sides.listed_twice = true,
                Err(Sideless::NotATree) => {}
            }
            if sides.drove && sides.too_deep && sides.listed_twice {
                break;
            }
        }
        sides
    }

    /// Whether `location` sits on the side the nested boundary port `(owner, input)` is driven
    /// from: outside `owner` for an input; `owner` itself (its own interface) or inside it for an
    /// output. `Err` where the walk through pruned containers cannot tell.
    pub(super) fn on_driven_side(
        &self,
        (owner, input): (NodeIx, bool),
        location: NodeIx,
    ) -> Result<bool, Sideless> {
        let interior = location == owner || self.walk_through_pruned(location, owner)?;
        Ok(interior != input)
    }

    /// The owner of the active port `port` and whether it is an input, when it is a boundary port
    /// of an active nested composite: one lowering erases, claimed by that composite alone.
    pub(super) fn nested_boundary(&self, port: &Endpoint<'_>) -> Option<(NodeIx, bool)> {
        if port.inactive || !port.elided {
            return None;
        }
        self.nested_role(port.role)
    }

    /// [`Self::nested_boundary`] by IRI, for an active port no authored edge names.
    pub(super) fn nested_owner(&self, port: &str) -> Option<(NodeIx, bool)> {
        if self.top_inputs.contains(port) || self.top_outputs.contains(port) {
            return None;
        }
        self.nested_role(self.roles.get(port).copied())
    }

    /// The owner and direction of a boundary role of a composite other than the root.
    pub(super) fn nested_role(&self, role: Option<Option<Role>>) -> Option<(NodeIx, bool)> {
        match role {
            Some(Some(Role::BoundaryInput(owner))) if Some(owner) != self.root => {
                Some((owner, true))
            }
            Some(Some(Role::BoundaryOutput(owner))) if Some(owner) != self.root => {
                Some((owner, false))
            }
            _ => None,
        }
    }
}
