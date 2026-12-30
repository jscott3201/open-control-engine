//! Retain active nested declarations before boundary elision. The importer owns
//! shape, grounding and #831 type checks; agreement belongs to oce-validate.
//! The previous agreement pass also charged a speculative read of active peers,
//! including otherwise unmaterialized inputs. Preserve this budget and its refusal.

use std::collections::HashMap;
use std::sync::Arc;

use crate::node_map::NodeMap;
use crate::resolve::ResolverDiagnostics;
#[cfg(test)]
use oce_diag::DiagCode;
use oce_diag::Diagnostic;
use oce_model::Attrs;

use crate::dto::CxfDocument;
use crate::work;

use super::attrs::{Findings, connector_attrs, untyped_terms};
use super::composite_orientation::{CanonicalConnections, CompositeOrientation, EndpointIx};
use super::nested_port_types::NestedPortTypes;
use super::specialize::Specialization;
use super::value_types::try_derive_value_type;

pub(super) fn check(
    doc: &CxfDocument,
    by_id: &NodeMap<'_>,
    specialization: &Specialization,
    boundary: &CompositeOrientation,
    canonical: &CanonicalConnections<'_>,
    diags: &mut ResolverDiagnostics,
) -> NestedPortTypes {
    let mut erased = std::collections::BTreeMap::new();
    let mut declares = false;
    let mut declared = HashMap::new();

    for node in &doc.graph {
        let iri = node.id.as_str();
        if !is_nested_boundary(boundary, iri) || specialization.is_inactive(iri) {
            continue;
        }
        let value_type = try_derive_value_type(node, diags);
        declared.insert(iri, value_type);
        if let Some(ty) = value_type {
            let attrs = connector_attrs(node, ty, diags);
            declares |= match &attrs {
                Attrs::Real(a) => {
                    a.unit.is_some() || a.quantity.is_some() || a.min.is_some() || a.max.is_some()
                }
                Attrs::Integer(a) => a.min.is_some() || a.max.is_some(),
                _ => false,
            };
            erased.insert(iri, attrs);
        } else {
            let (unit, quantity) = untyped_terms(node, diags);
            declares |= unit.is_some() || quantity.is_some();
        }
    }
    let mut ports = NestedPortTypes::of(canonical, &declared);
    if declared.is_empty() {
        return ports;
    }
    let mut unraised = Comparison::default();
    let ends = &canonical.endpoints;
    let mut groups = Groups::of(ends.len());
    for source in (0..ends.len()).map(EndpointIx) {
        if ends.get(source).inactive {
            continue;
        }
        for &target in canonical.targets(source) {
            if !ends.get(target).inactive {
                groups.join(source.0, target.0);
            }
        }
    }
    let mut members = std::collections::BTreeMap::<usize, Vec<_>>::new();
    for i in 0..ends.len() {
        let end = ends.get(EndpointIx(i));
        if end.inactive {
            continue;
        }
        let declaration = erased.remove(end.iri);
        if declares
            && !declared.contains_key(end.iri)
            // Roots are read by their materializer or the erased-root reader,
            // independent of which other signals have declarations.
            && !boundary.top_inputs.contains(end.iri)
            && !boundary.top_outputs.contains(end.iri)
            && let Some(node) = by_id.get(end.iri)
        {
            if let Some(ty) = try_derive_value_type(node, &mut ResolverDiagnostics::new()) {
                let _ = connector_attrs(node, ty, &mut unraised);
            } else {
                let _ = untyped_terms(node, &mut unraised);
            }
        }
        members
            .entry(groups.representative(i))
            .or_default()
            .push(oce_model::SignalEndpoint {
                iri: Arc::from(end.iri),
                root: None,
                declarations: Vec::new(),
                connector: None,
                erased: declaration,
            });
    }
    diags.comparison_failure = unraised.0;
    ports.signals = members
        .into_values()
        .filter(|g| g.iter().any(|e| declared.contains_key(e.iri.as_ref())))
        .collect();
    // Isolated ports can have invalid effective ranges even without an edge.
    for (iri, attrs) in erased {
        ports.signals.push(vec![oce_model::SignalEndpoint {
            iri: Arc::from(iri),
            root: None,
            declarations: Vec::new(),
            connector: None,
            erased: Some(attrs),
        }]);
    }
    for g in &mut ports.signals {
        g.sort_by(|a, b| a.iri.cmp(&b.iri));
    }
    ports.signals.sort_by(|a, b| a[0].iri.cmp(&b[0].iri));
    ports
}

/// Other endpoints normally report their own findings later. Preserve the first budget
/// failure in case no later read reports it, without duplicating the ordinary diagnostics.
#[derive(Default)]
struct Comparison(Option<Diagnostic>);

impl Findings for Comparison {
    fn raise(&mut self, _: &str, _: impl FnOnce() -> Diagnostic) {}

    fn grounding(
        &mut self,
        subject: &str,
        error: &crate::ground::GroundErr,
        build: impl FnOnce() -> Diagnostic,
    ) {
        use crate::ground::GroundErr;
        if self.0.is_none()
            && matches!(
                error,
                GroundErr::ParseBudget(_)
                    | GroundErr::Expr(oce_expr::ExprError::ExpressionTooExpensive { .. })
            )
        {
            self.0 = Some(build().with_subject(subject.to_owned()));
        }
    }
}

/// Whether `iri` is a boundary port of an active composite other than the root.
fn is_nested_boundary(boundary: &CompositeOrientation, iri: &str) -> bool {
    work::read_text(iri);
    (boundary.inputs.contains(iri) && !boundary.top_inputs.contains(iri))
        || (boundary.outputs.contains(iri) && !boundary.top_outputs.contains(iri))
}

/// Disjoint groups of endpoint indices: a union-find with path halving and union by size.
struct Groups {
    /// Each index's parent; a representative is its own.
    parent: Vec<usize>,
    /// The size of the group each representative stands for.
    size: Vec<usize>,
}

impl Groups {
    /// `count` groups of one index each.
    fn of(count: usize) -> Self {
        Self {
            parent: (0..count).collect(),
            size: vec![1; count],
        }
    }

    /// The representative of `index`'s group.
    fn representative(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            work::steps(1);
            self.parent[index] = self.parent[self.parent[index]];
            index = self.parent[index];
        }
        index
    }

    /// Make the groups of `a` and `b` one.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.representative(a), self.representative(b));
        if a == b {
            return;
        }
        let (small, large) = if self.size[a] < self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[small] = large;
        self.size[large] += self.size[small];
    }
}

#[cfg(test)]
#[path = "nested_boundaries_tests.rs"]
mod tests;
