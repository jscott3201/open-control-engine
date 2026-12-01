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
//! **Past the walk's bound** (issue #855): the side of a pruned node is read by a walk through
//! pruned containers that takes at most
//! [`MAX_COMPOSITE_NESTING_DEPTH`](super::super::composite::MAX_COMPOSITE_NESTING_DEPTH) + 1
//! hops ([`CompositeOrientation::walk_through_pruned`]). An inactive end related to an active
//! nested port, or a pruned node listing one as its output, whose side that walk cannot reach is
//! neither a driver to count nor an end whose direction can be checked: the port is refused as
//! `malformed-document` (`composite/nesting-too-deep`), whatever else drives it. Only a chain of
//! more than 64 pruned containers, and a connection across them, makes one.
//!
//! Cost: one pass over the authored edges, each relation with an inactive end classified with at
//! most two bounded walks; one pass over the pruned listers of the boundary ports; one refusal
//! per port and kind, each subject one copy of an `@id`, raised through the bounded diagnostic
//! list.

use oce_diag::DiagnosticList;

use super::super::composite::MAX_COMPOSITE_NESTING_DEPTH;
use super::inactive::Sideless;
use super::*;

/// Why a nested boundary port is refused here.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Finding {
    /// Every driver it had was dropped; `input` tells an input from an output.
    Dropped { input: bool },
    /// An inactive node related to it sits past the walk's bound.
    TooDeep,
}

impl CompositeOrientation {
    /// Refuse every active nested composite boundary port whose every driver was dropped, and
    /// every one related to an inactive node past the walk's bound, in `@graph` order (see the
    /// module documentation).
    pub(in crate::resolve) fn refuse_dropped_nested_drivers(
        &self,
        canonical: &CanonicalConnections<'_>,
        diags: &mut DiagnosticList,
    ) {
        let endpoints = &canonical.endpoints;
        let mut dropped: HashSet<EndpointIx> = HashSet::new();
        let mut live: HashSet<EndpointIx> = HashSet::new();
        let mut too_deep: HashSet<EndpointIx> = HashSet::new();
        // A relation authored again classifies as it did: each distinct one is walked once.
        let mut classified: HashSet<(EndpointIx, EndpointIx)> = HashSet::new();
        for &(source, target) in canonical.authored() {
            if !classified.insert((source, target)) {
                continue;
            }
            let (source_port, target_port) = (endpoints.get(source), endpoints.get(target));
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
                        continue;
                    };
                    match self.on_driven_side(boundary, location) {
                        Ok(true) if polarity == Polarity::Source => {
                            dropped.insert(active);
                        }
                        Err(Sideless::TooDeep) => {
                            too_deep.insert(active);
                        }
                        Ok(_) | Err(Sideless::Ambiguous) => {}
                    }
                }
                (true, true) => {}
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
        refused.extend(too_deep.iter().map(|&port| {
            let endpoint = endpoints.get(port);
            (endpoint.position, endpoint.iri, Finding::TooDeep)
        }));
        // A pruned node on the driven side listing the port as its own output drove it.
        refused.extend(
            self.pruned_output_listers
                .iter()
                .filter_map(|(port, listers)| {
                    Some((port.as_str(), self.nested_owner(port)?, listers))
                })
                .flat_map(|(port, boundary, listers)| {
                    let (drove, deep) = self.listers_sides(boundary, listers);
                    let drove =
                        drove && !endpoints.lookup(port).is_some_and(|ix| live.contains(&ix));
                    let position = self.position(port);
                    let input = boundary.1;
                    [
                        drove.then_some((position, port, Finding::Dropped { input })),
                        deep.then_some((position, port, Finding::TooDeep)),
                    ]
                })
                .flatten(),
        );
        refused.sort_unstable();
        refused.dedup();
        for (_, port, finding) in refused {
            diags.raise(|| {
                let diagnostic = match finding {
                    Finding::Dropped { input: false } => Diagnostic::error(
                        DiagCode::InactiveConditionalNode,
                        "nested composite output is driven only by inactive conditional nodes",
                    ),
                    Finding::Dropped { input: true } => Diagnostic::error(
                        DiagCode::InactiveConditionalNode,
                        "nested composite input is driven only by inactive conditional nodes",
                    ),
                    Finding::TooDeep => Diagnostic::error(
                        DiagCode::MalformedDocument,
                        format!(
                            "composite/nesting-too-deep: the side of an inactive conditional \
                             node connected to this nested composite port cannot be derived \
                             within the supported containsBlock nesting depth \
                             ({MAX_COMPOSITE_NESTING_DEPTH})"
                        ),
                    ),
                };
                diagnostic.with_subject(port.to_owned())
            });
        }
    }

    /// Whether any of the pruned nodes `listers`, each listing the nested boundary port
    /// `boundary` as its own output, sits on the side the port is driven from, and whether the
    /// walk cannot reach the side of any of them; stops once both are known.
    fn listers_sides(&self, boundary: (NodeIx, bool), listers: &[NodeIx]) -> (bool, bool) {
        let (mut drove, mut deep) = (false, false);
        for &lister in listers {
            match self.on_driven_side(boundary, lister) {
                Ok(on_side) => drove |= on_side,
                Err(sideless) => deep |= sideless == Sideless::TooDeep,
            }
            if drove && deep {
                break;
            }
        }
        (drove, deep)
    }

    /// Whether `location` sits on the side the nested boundary port `(owner, input)` is driven
    /// from: outside `owner` for an input; `owner` itself (its own interface) or inside it for an
    /// output. `Err` where the walk through pruned containers cannot tell.
    fn on_driven_side(
        &self,
        (owner, input): (NodeIx, bool),
        location: NodeIx,
    ) -> Result<bool, Sideless> {
        let interior = location == owner || self.walk_through_pruned(location, owner)?;
        Ok(interior != input)
    }

    /// The owner of the active port `port` and whether it is an input, when it is a boundary port
    /// of an active nested composite: one lowering erases, claimed by that composite alone.
    fn nested_boundary(&self, port: &Endpoint<'_>) -> Option<(NodeIx, bool)> {
        if port.inactive || !port.elided {
            return None;
        }
        self.nested_role(port.role)
    }

    /// [`Self::nested_boundary`] by IRI, for an active port no authored edge names.
    fn nested_owner(&self, port: &str) -> Option<(NodeIx, bool)> {
        if self.top_inputs.contains(port) || self.top_outputs.contains(port) {
            return None;
        }
        self.nested_role(self.roles.get(port).copied())
    }

    /// The owner and direction of a boundary role of a composite other than the root.
    fn nested_role(&self, role: Option<Option<Role>>) -> Option<(NodeIx, bool)> {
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
