//! A relation between an input and an output of one nested composite (issue #862; owner ruling
//! of 2026-12-01; design note `docs/design/same-composite-relations.md`).
//!
//! The importer reads which way a nested boundary relation runs from the side of the composite
//! its peer sits on, and counts the composite as its own interior. So a relation between an
//! input `u` and an output `y` of one nested composite is always read as the interior
//! pass-through `connect(u, y)`, `u` driving `y`. Flat CXF spells exterior feedback,
//! `connect(sub.y, sub.u)` written in the composite's parent, with the same two IRIs, and CDL
//! §7.10 gives the arguments of `connect` no order, so the authored direction cannot decide it.
//! Read as a pass-through, feedback loses its driver and the document loads with an output
//! undriven (the review of GitHub #860, probes F1 and Q14).
//!
//! The interior reading is kept where it is the only consistent one, or where both readings give
//! the same model and the same findings; every other such relation is refused. With `u` active,
//! the relation is accepted when:
//!
//! - nothing else drives `y` from inside the composite, live or dropped: then `u` is `y`'s only
//!   possible driver; or
//! - `u` has a live driver outside the composite and nothing else drives `y` live from inside:
//!   the feedback reading would drive `u` twice, and the pass-through complements `y`'s dropped
//!   drivers.
//!
//! Otherwise it is refused as `direction-mismatch`, the input as subject, once per input. A
//! relation with a disabled input is removed with it under either reading, so it keeps today's
//! outcome, and so do two inputs and two outputs, which the orientation already refuses as
//! contradictory, and a port related to itself, refused as contradictory when nothing drives it
//! from outside and as the boundary walk's cycle (`unresolved-reference` on the port) when
//! something does. A disabled output counts: its interior drivers,
//! active or disabled with it (a conditional output driven by a block under the same guard) or a
//! pruned node listing it, are dropped with it, and whether `u` is driven from outside decides
//! whether the feedback reading would leave `u` with only a dropped driver (probe Q14). Where
//! the relation is refused, an `inactive-conditional-node` refusal of `u` beside it (issue #855,
//! `u`'s only outside driver disabled) is kept: it is true under the pass-through reading, the
//! reading in question, and the document is refused either way. Composite lowering (M7) is to read
//! both readings correctly.
//!
//! A disabled output's inside driver or pruned lister whose side the walk through pruned
//! containers cannot tell (one more than one composite lists, or one past the walk's bound) can
//! be counted neither way, so the rule cannot read the relation. Such an output, related to an
//! active input of its composite, is refused as `malformed-document`, the output as subject, in
//! the words the dropped-driver pass gives an active nested port in the same case, whatever else
//! drives either port (owner ruling of 2026-12-03, issue #866, as the ruling on issue #855 refuses
//! the active case). Only a possible driver counts: a disabled input the output feeds drives
//! nothing on either side, and a relation whose ends are both disabled is checked for nothing
//! else. A disabled output related to no active input of its composite is not refused for it,
//! because no relation reads its drivers.
//!
//! Cost: one pass over the authored relations, each distinct one classified once and only when
//! an end is a nested boundary port; each port keeps at most two distinct live drivers, two
//! distinct dropped ones, one flag for a pruned lister and two flags for a side that cannot be
//! told, however many relations drive it; one bounded walk per pruned lister of an active nested
//! output until one drove it, and of a disabled one until every finding is known; one refusal per
//! input, and per disabled output and kind, its subject one copy of an `@id`, raised through the
//! bounded diagnostic list.

use oce_diag::DiagnosticList;

use super::dropped_drivers::Finding;
use super::*;

/// Up to two distinct ends, in the order they were seen: enough to tell whether one other than a
/// given end exists.
#[derive(Clone, Copy, Debug, Default)]
struct FirstTwo([Option<EndpointIx>; 2]);

impl FirstTwo {
    /// Record `end` unless two distinct ends are already recorded.
    fn add(&mut self, end: EndpointIx) {
        match self.0 {
            [None, _] => self.0[0] = Some(end),
            [Some(first), None] if first != end => self.0[1] = Some(end),
            _ => {}
        }
    }

    /// Whether an end other than `end` is recorded.
    fn other_than(&self, end: EndpointIx) -> bool {
        self.0.iter().flatten().any(|&recorded| recorded != end)
    }
}

/// The drivers of one nested boundary port the rule reads.
#[derive(Clone, Copy, Debug, Default)]
struct Drivers {
    /// Active ends of oriented relations that drive the port.
    live: FirstTwo,
    /// Disabled ends that drive the port from the side it is driven from; for a disabled output,
    /// every end, active or disabled, that drives it from inside its composite.
    dropped: FirstTwo,
    /// A pruned node inside the composite lists the port, an output active or disabled, as its
    /// own output.
    listed: bool,
}

impl CompositeOrientation {
    /// Refuse every relation between an active input and an output of one nested composite that
    /// flat CXF does not decide between an interior pass-through and exterior feedback, the
    /// input as subject, and every disabled output in such a relation whose inside driver or
    /// lister has no side to tell, the output as subject, in `@graph` order of the subject (see
    /// the module documentation).
    pub(in crate::resolve) fn refuse_unreadable_same_composite_relations(
        &self,
        canonical: &CanonicalConnections<'_>,
        diags: &mut DiagnosticList,
    ) {
        let endpoints = &canonical.endpoints;
        let mut drivers: HashMap<EndpointIx, Drivers> = HashMap::new();
        // Disabled nested outputs with an inside driver or lister whose side cannot be told.
        let mut sideless: HashSet<(EndpointIx, Finding)> = HashSet::new();
        let mut pairs: Vec<(EndpointIx, EndpointIx)> = Vec::new();
        // A relation authored again classifies as it did: each distinct one is read once.
        let mut classified: HashSet<(EndpointIx, EndpointIx)> = HashSet::new();
        for &(source, target) in canonical.authored() {
            let (source_port, target_port) = (endpoints.get(source), endpoints.get(target));
            let roles = [source_port, target_port].map(|port| self.nested_role(port.role));
            if roles == [None, None] || !classified.insert((source, target)) {
                continue;
            }
            if let [
                Some((source_owner, source_input)),
                Some((target_owner, target_input)),
            ] = roles
                && source_owner == target_owner
                && source_input != target_input
            {
                let (input, output) = if source_input {
                    (source, target)
                } else {
                    (target, source)
                };
                if !endpoints.get(input).inactive {
                    pairs.push((input, output));
                }
            }
            match (source_port.inactive, target_port.inactive) {
                (false, false) => {
                    let (driver, driven, verdict) = self.canonical_pair(endpoints, source, target);
                    if matches!(verdict, Verdict::Keep | Verdict::Swap)
                        && driver != driven
                        && self.nested_role(endpoints.get(driven).role).is_some()
                    {
                        drivers.entry(driven).or_default().live.add(driver);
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
                    if let Some(boundary) = self.nested_boundary(active_port)
                        && let Some((Polarity::Source, location)) =
                            self.inactive_end(inactive_port, active_port)
                        && self.on_driven_side(boundary, location) == Ok(true)
                    {
                        drivers.entry(active).or_default().dropped.add(inactive);
                    }
                    if matches!(self.nested_role(inactive_port.role), Some((_, false)))
                        && self.polarity(active_port, inactive_port) == Some(Polarity::Source)
                        && self.polarity(inactive_port, active_port) == Some(Polarity::Sink)
                    {
                        drivers.entry(inactive).or_default().dropped.add(active);
                    }
                }
                (true, true) => {
                    // A disabled end driving a disabled output from inside its composite: the
                    // output's own drivers are often disabled with it, under one guard. One
                    // whose side the walk cannot tell is kept for the output's refusal.
                    for (output, other) in [(source, target), (target, source)] {
                        let (output_port, other_port) =
                            (endpoints.get(output), endpoints.get(other));
                        let Some(boundary @ (_, false)) = self.nested_role(output_port.role) else {
                            continue;
                        };
                        let Some((Polarity::Source, location)) =
                            self.inactive_end(other_port, output_port)
                        else {
                            continue;
                        };
                        match self.on_driven_side(boundary, location) {
                            Ok(true) => drivers.entry(output).or_default().dropped.add(other),
                            Ok(false) => {}
                            Err(reason) => sideless
                                .extend(Finding::of_sideless(reason).map(|kind| (output, kind))),
                        }
                    }
                }
            }
        }
        if pairs.is_empty() {
            return;
        }
        // A pruned node inside the composite listing an output, active or disabled, as its own
        // output drove it. A lister of a disabled output whose side the walk cannot tell is kept
        // for the output's refusal; of an active output, the dropped-driver pass refuses it.
        let mut listed: Vec<EndpointIx> = self
            .pruned_output_listers
            .iter()
            .filter_map(|(port, listers)| {
                let boundary @ (_, false) = self.nested_owner(port)? else {
                    return None;
                };
                listers
                    .iter()
                    .any(|&lister| self.on_driven_side(boundary, lister) == Ok(true))
                    .then_some(port)
            })
            .filter_map(|port| endpoints.lookup(port))
            .collect();
        for (port, sides) in self
            .disabled_output_listers
            .iter()
            .filter_map(|(port, listers)| {
                let boundary @ (_, false) = self.nested_owner(port)? else {
                    return None;
                };
                Some((
                    endpoints.lookup(port)?,
                    self.listers_sides(boundary, listers),
                ))
            })
            .collect::<Vec<_>>()
        {
            if sides.drove {
                listed.push(port);
            }
            if sides.too_deep {
                sideless.insert((port, Finding::TooDeep));
            }
            if sides.listed_twice {
                sideless.insert((port, Finding::ListedTwice));
            }
        }
        for port in listed {
            drivers.entry(port).or_default().listed = true;
        }
        // Collected from hash containers, then put in `@graph` order: no hash order leaks.
        let mut refused: Vec<(usize, &str, Option<Finding>)> = pairs
            .iter()
            .filter(|&&(input, output)| {
                let inner = drivers.get(&output).copied().unwrap_or_default();
                let outer = drivers.get(&input).copied().unwrap_or_default();
                let inner_live = inner.live.other_than(input);
                let inner_any = inner_live || inner.dropped.other_than(input) || inner.listed;
                let outer_live = outer.live.other_than(output);
                inner_any && !(outer_live && !inner_live)
            })
            .map(|&(input, _)| {
                let port = endpoints.get(input);
                (port.position, port.iri, None)
            })
            .collect();
        // A disabled output related to an active input of its composite, whose inside driver
        // or lister has no side to tell (issue #866), whatever else drives either port.
        let related: HashSet<EndpointIx> = pairs.iter().map(|&(_, output)| output).collect();
        refused.extend(
            sideless
                .iter()
                .filter(|(output, _)| related.contains(output))
                .map(|&(output, finding)| {
                    let port = endpoints.get(output);
                    (port.position, port.iri, Some(finding))
                }),
        );
        refused.sort_unstable();
        refused.dedup();
        for (_, port, finding) in refused {
            diags.raise(|| {
                let diagnostic = match finding {
                    None => Diagnostic::error(
                        DiagCode::DirectionMismatch,
                        "connection between an input and an output of one nested composite \
                         cannot be read: it is a pass-through inside the composite or feedback \
                         outside it, and the composite's other connections do not decide which",
                    ),
                    Some(finding) => finding.diagnostic(),
                };
                diagnostic.with_subject(port.to_owned())
            });
        }
    }
}
