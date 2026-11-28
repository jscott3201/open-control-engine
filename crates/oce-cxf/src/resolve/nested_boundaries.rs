//! The §7.4.1 terms a nested composite's own boundary ports declare (issue #651; owner ruling of
//! 2026-11-28).
//!
//! Rule 6 of the composite subset erases a nested composite's boundary ports (`sub.u`, `sub.y`):
//! their edges are re-anchored on the connectors behind them and their nodes become no connector.
//! Nothing therefore read what such a node declares, so a `unit` of `5`, a blank one, one carrying
//! a zero-width space, and `"K"` on `sub.u` wired to an inner port declaring `"degC"` all loaded.
//! OBC §7.12 makes those ports connectors like any other ("connections are instantiated to
//! connect inputs connectors and output connectors of the composite block" with the blocks
//! inside), and OBC §7.10 holds every connection to one rule: where `quantity`, `unit`, `min` or
//! `max` "are set to a non-default value for both connector variables, then they must be equal".
//!
//! Two checks run here, on the document as authored, before lowering erases the ports:
//!
//! - **Shape** ([`check`], through [`nested_boundary_terms`]). The `unit`, `quantity` and
//!   `displayUnit` of every active boundary port of an active nested composite the root reaches
//!   are held to what every other role's are: the term shapes, the blank and the invisible
//!   character rules, the closed unit table for an IRI node, and no term at all on an Integer,
//!   Boolean or enumeration port. Codes, messages and subject are those of a connector.
//! - **Agreement** (`unit` and `quantity`). The connectors a signal passes through are one
//!   group: the connected component of the canonical connections, over every active endpoint.
//!   A group in which a nested boundary port declares a `unit` (or a `quantity`) and the members
//!   that declare one do not all declare the same is refused as `unit-quantity-mismatch`, once
//!   per group and term, subject the first such nested port in `@graph` order. Terms are
//!   compared as the gate compares them, by their exact text; a member whose term is malformed,
//!   or is a unit IRI the table does not map, declares nothing here and is refused where it is
//!   read. A group no nested port declares in is left to the §7.10 gate of `oce-validate`, which
//!   sees every other connector.
//!
//! Nothing is propagated: a nested port's term is compared and never copied to a peer, so a
//! document that loads holds exactly the units it held before this check existed (its content id
//! does not move). The port's `min`, `max` and `nominal` are not read.
//!
//! Work is linear in the canonical edge list for the grouping (a union-find over interned
//! endpoints), one node lookup per distinct endpoint, and `d log d` comparisons of terms to order
//! the `d` declarations, which only a document with a declaring nested port pays. A refusal
//! quotes at most [`LISTED_VALUES`] values, each an excerpt of at most 64 bytes with format and
//! control characters escaped, so a document sets neither a message's size nor its characters.

use std::collections::HashMap;

use oce_diag::{DiagCode, Diagnostic, DiagnosticList, excerpt, visible};

use crate::dto::{CxfDocument, Node, TermAttr};

use super::attrs::nested_boundary_terms;
use super::composite_orientation::{CanonicalConnections, CompositeOrientation, EndpointIx};
use super::specialize::Specialization;
use super::term_shape;
use super::value_types::try_derive_value_type;

/// The most distinct values one agreement refusal lists; the rest are counted.
const LISTED_VALUES: usize = 4;

/// The two terms the agreement check compares, as a refusal names them.
const COMPARED: [&str; 2] = ["unit", "quantity"];

/// Run both checks of the module documentation over `doc`, raising every refusal into `diags`.
///
/// `boundary` is the document's port-role index and `canonical` its canonical connections, both
/// built by lowering for the same root.
pub(super) fn check(
    doc: &CxfDocument,
    by_id: &HashMap<&str, &Node>,
    specialization: &Specialization,
    boundary: &CompositeOrientation,
    canonical: &CanonicalConnections<'_>,
    diags: &mut DiagnosticList,
) {
    let mut declares = false;
    for node in &doc.graph {
        let iri = node.id.as_str();
        if !is_nested_boundary(boundary, iri) || specialization.is_inactive(iri) {
            continue;
        }
        // A type that cannot be derived is reported where a connector's is; not here.
        let value_type = try_derive_value_type(node, &mut DiagnosticList::new());
        let (unit, quantity) = nested_boundary_terms(node, value_type, diags);
        declares |= unit.is_some() || quantity.is_some();
    }
    if declares {
        refuse_disagreement(by_id, canonical, diags);
    }
}

/// Whether `iri` is a boundary port of an active composite other than the root.
fn is_nested_boundary(boundary: &CompositeOrientation, iri: &str) -> bool {
    (boundary.inputs.contains(iri) && !boundary.top_inputs.contains(iri))
        || (boundary.outputs.contains(iri) && !boundary.top_outputs.contains(iri))
}

/// A term as the agreement check reads it on any member: its lexical text, or `None` when the
/// node declares none, the term is malformed, or it is a unit IRI the table does not map (each of
/// which is refused where the node is read).
fn declared(term: Option<&TermAttr>, unit: bool) -> Option<&str> {
    let term = term?;
    if term_shape::problem(term).is_some() || (unit && term_shape::unmapped_unit(term).is_some()) {
        return None;
    }
    term.as_term()
}

/// One member's declaration of one compared term.
struct Declaration<'n> {
    /// The group the member is in: its component's representative endpoint.
    group: usize,
    /// The index of the term in [`COMPARED`].
    term: usize,
    /// The declared text.
    value: &'n str,
    /// The member's `@graph` position and `@id` when it is a nested boundary port.
    nested: Option<(usize, &'n str)>,
}

/// Refuse every group in which a nested boundary port declares a compared term and the
/// declarations of that term differ.
fn refuse_disagreement(
    by_id: &HashMap<&str, &Node>,
    canonical: &CanonicalConnections<'_>,
    diags: &mut DiagnosticList,
) {
    let endpoints = &canonical.endpoints;
    let mut groups = Groups::of(endpoints.len());
    for source in (0..endpoints.len()).map(EndpointIx) {
        if endpoints.get(source).inactive {
            continue;
        }
        for &target in canonical.targets(source) {
            if !endpoints.get(target).inactive {
                groups.join(source.0, target.0);
            }
        }
    }
    let mut declarations = Vec::new();
    for member in (0..endpoints.len()).map(EndpointIx) {
        let port = endpoints.get(member);
        if port.inactive {
            continue;
        }
        let Some(node) = by_id.get(port.iri).copied() else {
            continue;
        };
        let nested = port.elided.then_some((port.position, node.id.as_str()));
        let group = groups.representative(member.0);
        let terms = [
            declared(node.unit.as_ref(), true),
            declared(node.quantity.as_ref(), false),
        ];
        for (term, value) in terms.into_iter().enumerate() {
            if let Some(value) = value {
                declarations.push(Declaration {
                    group,
                    term,
                    value,
                    nested,
                });
            }
        }
    }
    declarations.sort_unstable_by(|a, b| {
        #[cfg(test)]
        DECLARATION_COMPARISONS.with(|count| count.set(count.get() + 1));
        (a.group, a.term, a.value).cmp(&(b.group, b.term, b.value))
    });
    for cluster in declarations.chunk_by(|a, b| (a.group, a.term) == (b.group, b.term)) {
        let Some(subject) = cluster
            .iter()
            .filter_map(|declaration| declaration.nested)
            .min()
            .map(|(_, iri)| iri)
        else {
            continue;
        };
        let mut distinct: Vec<&str> = cluster
            .iter()
            .map(|declaration| declaration.value)
            .collect();
        distinct.dedup();
        if distinct.len() > 1 {
            diags.raise(|| disagreement(COMPARED[cluster[0].term], &distinct, subject));
        }
    }
}

/// The refusal of a group whose members declare the `distinct` values (sorted) of `term`, about
/// the nested boundary port `subject`.
fn disagreement(term: &str, distinct: &[&str], subject: &str) -> Diagnostic {
    let mut listed: Vec<String> = distinct
        .iter()
        .take(LISTED_VALUES)
        .map(|value| format!("`{}`", visible(&excerpt(value))))
        .collect();
    if distinct.len() > LISTED_VALUES {
        listed.push(format!("{} more", distinct.len() - LISTED_VALUES));
    }
    Diagnostic::error(
        DiagCode::UnitQuantityMismatch,
        format!(
            "a nested composite's boundary port declares a {term}, and the connectors it is \
             connected with declare conflicting {term} values: {}; §7.10 requires connected \
             connectors to agree",
            listed.join(", ")
        ),
    )
    .with_subject(subject.to_owned())
}

#[cfg(test)]
thread_local! {
    /// The comparisons the agreement check made between declarations on this thread, counted in
    /// test builds only.
    static DECLARATION_COMPARISONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run `run` and return how many comparisons between declarations the agreement check made on
/// this thread, with its result: a count, the same on every run and every host, never elapsed
/// time.
#[cfg(test)]
fn declaration_comparisons_counted_by<R>(run: impl FnOnce() -> R) -> (u64, R) {
    DECLARATION_COMPARISONS.with(|count| count.set(0));
    let result = run();
    (DECLARATION_COMPARISONS.with(std::cell::Cell::get), result)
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
