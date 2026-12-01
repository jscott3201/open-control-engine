//! A nested composite's output whose every interior driver was dropped (CDL §7.7.4; owner ruling
//! of 2026-12-01, issue #849).
//!
//! Step 9 refuses a declared root output whose every connection was dropped for an inactive end
//! (issue #837), because §7.7.4 assumes the block upstream of an output is present. A nested
//! composite's output is erased by lowering, so Step 9 never sees its drivers: with its only
//! interior driver disabled (`sub.dis.y → sub.y → y`), `y` was left with no driver and only
//! warned, as an output nothing drives. Modelica's balanced-model rule holds each component's
//! outputs to an equation inside it, so the same refusal applies one level down, at any depth:
//! an active nested output that had an interior driver, all of whose interior drivers were
//! dropped, is refused with `inactive-conditional-node`, the output as subject.
//!
//! The rule is local to the nested boundary, read from the authored relations and the
//! containment index, pruned nodes included:
//!
//! - **A dropped interior driver** is an inactive end related to the output that sits on the
//!   side the output is driven from (inside its composite, or the composite's own interface) and
//!   drives it ([`CompositeOrientation::inactive_end`]), whichever end authors the relation; or a
//!   pruned node inside the composite that lists the output as its own output, which the
//!   composite declares and so keeps active (`sub` listing its disabled child's `sub.dis.y`).
//! - **A live interior driver** is any active end related to the output, unless the relation
//!   orients with the output driving it. An unoriented or contradictory relation counts as live:
//!   it is refused where it is checked, and this rule refuses only an output with no possible
//!   driver left.
//!
//! An output that never had an interior driver is not refused here: the root output it feeds
//! still warns `undriven-boundary-output`. The outputs it feeds keep their own findings beside
//! this one (a block input left undriven is refused by single assignment, a root output with no
//! driver warns), as they do for a dropped root-level driver.
//!
//! Cost: one pass over the authored edges, each relation with an inactive end classified with at
//! most [`MAX_COMPOSITE_NESTING_DEPTH`](super::super::composite::MAX_COMPOSITE_NESTING_DEPTH)
//! parent hops; one pass over the pruned listers of the output ports; one refusal per output,
//! each subject one copy of an `@id`, raised through the bounded diagnostic list.

use oce_diag::DiagnosticList;

use super::*;

impl CompositeOrientation {
    /// Refuse every active nested composite output whose every interior driver was dropped, in
    /// `@graph` order (see the module documentation).
    pub(in crate::resolve) fn refuse_dropped_interior_drivers(
        &self,
        canonical: &CanonicalConnections<'_>,
        diags: &mut DiagnosticList,
    ) {
        let endpoints = &canonical.endpoints;
        let mut dropped: HashSet<EndpointIx> = HashSet::new();
        let mut live: HashSet<EndpointIx> = HashSet::new();
        for &(source, target) in canonical.authored() {
            let (source_port, target_port) = (endpoints.get(source), endpoints.get(target));
            match (source_port.inactive, target_port.inactive) {
                (false, false) => {
                    let nested =
                        [source, target].map(|port| self.is_nested_output(endpoints.get(port)));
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
                    if self.is_nested_output(active_port)
                        && let Some((Polarity::Source, location)) =
                            self.inactive_end(inactive_port, active_port)
                        && self.polarity_toward(active_port, location) == Some(Polarity::Sink)
                    {
                        dropped.insert(active);
                    }
                }
                (true, true) => {}
            }
        }
        // A pruned node inside the composite listing the output as its own output drove it.
        let listed = self
            .pruned_output_listers
            .iter()
            .filter_map(|(port, listers)| {
                let owner = self.nested_owner(port)?;
                listers
                    .iter()
                    .any(|&lister| self.inside_through_pruned(lister, owner) == Some(true))
                    .then_some(port.as_str())
            });
        // Collected from hash containers, then put in `@graph` order: no hash order leaks.
        let mut refused: Vec<(usize, &str)> = dropped
            .iter()
            .filter(|port| !live.contains(port))
            .map(|&port| {
                let port = endpoints.get(port);
                (port.position, port.iri)
            })
            .chain(
                listed
                    .filter(|port| !endpoints.lookup(port).is_some_and(|ix| live.contains(&ix)))
                    .map(|port| (self.position(port), port)),
            )
            .collect();
        refused.sort_unstable();
        refused.dedup();
        for (_, port) in refused {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::InactiveConditionalNode,
                    "nested composite output is driven only by inactive conditional nodes",
                )
                .with_subject(port.to_owned())
            });
        }
    }

    /// Whether `port` is an active output of an active nested composite: a boundary port
    /// lowering erases, claimed by that composite alone.
    fn is_nested_output(&self, port: &Endpoint<'_>) -> bool {
        !port.inactive
            && port.elided
            && matches!(
                port.role,
                Some(Some(Role::BoundaryOutput(owner))) if Some(owner) != self.root
            )
    }

    /// The composite whose output the active port `port` is, when it is a nested composite's
    /// ([`Self::is_nested_output`] by IRI, for a port no authored edge names); `None` otherwise.
    fn nested_owner(&self, port: &str) -> Option<NodeIx> {
        if self.top_outputs.contains(port) {
            return None;
        }
        match self.roles.get(port) {
            Some(Some(Role::BoundaryOutput(owner))) if Some(*owner) != self.root => Some(*owner),
            _ => None,
        }
    }
}
