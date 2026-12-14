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
//! - **Shape** ([`check`]). The `unit`, `quantity`, `displayUnit`, `min`, `max` and `nominal` of
//!   every active boundary port of an active nested composite the root reaches are read by
//!   [`connector_attrs`], the reading every other role's get: the term shapes, the blank and the
//!   invisible character rules, the closed unit table for an IRI node, a bound that grounds to a
//!   number of the port's type, no term and no `nominal` on an Integer port, and no attribute at
//!   all on a Boolean or enumeration port. Codes, messages and subject are those of a connector.
//!   A port whose type cannot be derived is refused for that, as a connector is (issue #831,
//!   [`nested_port_types`](super::nested_port_types)); its three terms are held to their shape
//!   and its `min`, `max` and `nominal` to grounding to a number ([`untyped_terms`]).
//! - **Agreement** (`unit`, `quantity`, `min` and `max`). The connectors a signal passes through
//!   are one group: the connected component of the canonical connections, over every active
//!   endpoint. A group in which a nested boundary port declares one of the four and the members
//!   that declare it do not all declare the same is refused as `unit-quantity-mismatch`, once per
//!   group and attribute, subject the first such nested port in `@graph` order. Each member is
//!   read as the gate reads it ([`connector_attrs`]): a term by its exact text, a bound by its
//!   bits (`0.0` and `-0.0` differ, as in `oce-validate`), a Real bound only against Real bounds
//!   and an Integer one only against Integer ones. A member whose attribute is malformed, does
//!   not ground, or is a unit IRI the table does not map declares nothing here and is refused
//!   where it is read. A group no nested port declares in is left to the §7.10 gate of
//!   `oce-validate`, which sees every other connector.
//!
//! Nothing is propagated (owner ruling of 2026-11-28): §7.10's other half, a value set on one
//! connector variable that "is applied to both", is not built for a nested port. What a nested
//! port declares is compared and never copied to a peer, so a document that loads holds exactly
//! the units and bounds it held before this check existed (its content id does not move).
//! Propagation is deferred to the issue that decides it together with a root input's
//! (issue #632). `nominal` is held to its shape and compared with nothing: §7.10 does not name
//! it, and the gate excludes it from unification.
//!
//! Work is linear in the canonical edge list for the grouping (a union-find over interned
//! endpoints), one node lookup and one reading of its attributes per distinct endpoint, and
//! `d log d` comparisons to order the `d` declarations, which only a document with a declaring
//! nested port pays. A refusal quotes at most [`LISTED_VALUES`] values, each an excerpt of at
//! most 64 bytes with every character outside printable ASCII escaped, so a document sets neither
//! a message's size nor its characters, and two values that differ are never printed alike.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use crate::resolve::ResolverDiagnostics;
use oce_diag::{DiagCode, Diagnostic, reader_text_excerpt as excerpt};
use oce_model::Attrs;

use crate::dto::{CxfDocument, Node};

use super::attrs::{Findings, connector_attrs, untyped_terms};
use super::composite_orientation::{CanonicalConnections, CompositeOrientation, EndpointIx};
use super::nested_port_types::NestedPortTypes;
use super::specialize::Specialization;
use super::value_types::try_derive_value_type;

/// The most distinct values one agreement refusal lists; the rest are counted.
const LISTED_VALUES: usize = 4;

/// The four attributes the agreement check compares, as a refusal names them.
const COMPARED: [&str; 4] = ["unit", "quantity", "min", "max"];

/// Run both checks of the module documentation over `doc`, raising every refusal into `diags`,
/// and derive each nested port's type, as a connector's is and with its diagnostics (issue
/// #831): the returned relations hold those types against the connectors once they exist.
///
/// `boundary` is the document's port-role index and `canonical` its canonical connections, both
/// built by lowering for the same root.
pub(super) fn check(
    doc: &CxfDocument,
    by_id: &HashMap<&str, &Node>,
    specialization: &Specialization,
    boundary: &CompositeOrientation,
    canonical: &CanonicalConnections<'_>,
    diags: &mut ResolverDiagnostics,
) -> NestedPortTypes {
    let mut declares = false;
    let mut declared = HashMap::new();
    let mut validated = HashMap::new();
    for node in &doc.graph {
        let iri = node.id.as_str();
        if !is_nested_boundary(boundary, iri) || specialization.is_inactive(iri) {
            continue;
        }
        let value_type = try_derive_value_type(node, diags);
        declared.insert(iri, value_type);
        let values = read_values(node, value_type, diags);
        declares |= values.iter().any(Option::is_some);
        validated.insert(iri, values);
    }
    if declares {
        refuse_disagreement(by_id, canonical, validated, diags);
    }
    NestedPortTypes::of(canonical, &declared)
}

fn read_values(
    node: &Node,
    ty: Option<oce_model::ValueType>,
    findings: &mut impl Findings,
) -> [Option<Declared>; 4] {
    if let Some(ty) = ty {
        return compared(&connector_attrs(node, ty, findings));
    }
    let (unit, quantity) = untyped_terms(node, findings);
    [
        unit.map(Declared::Term),
        quantity.map(Declared::Term),
        None,
        None,
    ]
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
    (boundary.inputs.contains(iri) && !boundary.top_inputs.contains(iri))
        || (boundary.outputs.contains(iri) && !boundary.top_outputs.contains(iri))
}

/// One value of a compared attribute, as a member declares it.
#[derive(Clone, Debug, PartialEq)]
enum Declared {
    /// A `unit` or a `quantity`: its exact text.
    Term(Arc<str>),
    /// A bound of a Real connector.
    Real(f64),
    /// A bound of an Integer connector.
    Integer(i64),
}

impl Declared {
    /// The kind of the value: values of two kinds are never compared.
    fn kind(&self) -> u8 {
        match self {
            Self::Term(_) => 0,
            Self::Real(_) => 1,
            Self::Integer(_) => 2,
        }
    }

    /// A total order over values: by kind, then terms by their text, Real bounds by
    /// [`f64::total_cmp`] (so two bounds are equal only when their bits are) and Integer bounds
    /// by value.
    fn order(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Term(a), Self::Term(b)) => a.cmp(b),
            (Self::Real(a), Self::Real(b)) => a.total_cmp(b),
            (Self::Integer(a), Self::Integer(b)) => a.cmp(b),
            _ => self.kind().cmp(&other.kind()),
        }
    }

    /// The value as a refusal quotes it: a term as an excerpt of at most 64 bytes with every
    /// character outside printable ASCII escaped (a Kelvin sign is not printed as the letter `K`
    /// it is compared against), a bound as Rust writes the number.
    fn quoted(&self) -> String {
        match self {
            Self::Term(text) => match excerpt(text) {
                // The excerpt's own ellipsis says the text was cut, and stays as it is.
                Cow::Owned(cut) => {
                    let kept = cut.strip_suffix('…').unwrap_or(&cut);
                    format!("`{}…`", kept.escape_default())
                }
                Cow::Borrowed(whole) => format!("`{}`", whole.escape_default()),
            },
            Self::Real(bound) => format!("`{bound:?}`"),
            Self::Integer(bound) => format!("`{bound}`"),
        }
    }
}

/// What `attrs` declares of each attribute in [`COMPARED`], in that order.
fn compared(attrs: &Attrs) -> [Option<Declared>; 4] {
    match attrs {
        Attrs::Real(real) => [
            real.unit.clone().map(Declared::Term),
            real.quantity.clone().map(Declared::Term),
            real.min.map(Declared::Real),
            real.max.map(Declared::Real),
        ],
        Attrs::Integer(integer) => [
            None,
            None,
            integer.min.map(Declared::Integer),
            integer.max.map(Declared::Integer),
        ],
        Attrs::Boolean(_) | Attrs::String(_) | Attrs::Enum(_) => [None, None, None, None],
    }
}

/// One member's declaration of one compared attribute.
struct Declaration<'n> {
    /// The group the member is in: its component's representative endpoint.
    group: usize,
    /// The index of the attribute in [`COMPARED`].
    attribute: usize,
    /// The declared value.
    value: Declared,
    /// The member's `@graph` position and `@id` when it is a nested boundary port.
    nested: Option<(usize, &'n str)>,
}

impl Declaration<'_> {
    /// What two declarations must share to be compared: the group, the attribute and the kind of
    /// value.
    fn cluster(&self) -> (usize, usize, u8) {
        (self.group, self.attribute, self.value.kind())
    }
}

/// Refuse every group in which a nested boundary port declares a compared attribute and the
/// declarations of that attribute differ.
fn refuse_disagreement(
    by_id: &HashMap<&str, &Node>,
    canonical: &CanonicalConnections<'_>,
    mut validated: HashMap<&str, [Option<Declared>; 4]>,
    diags: &mut ResolverDiagnostics,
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
    let mut unraised = Comparison::default();
    for member in (0..endpoints.len()).map(EndpointIx) {
        let port = endpoints.get(member);
        if port.inactive {
            continue;
        }
        let Some(node) = by_id.get(port.iri).copied() else {
            continue;
        };
        // An attribute that is refused declares nothing here; it is reported where the member
        // is read, so nothing is raised for it again. A member of no derivable type declares
        // its terms and no bound.
        let values = validated.remove(port.iri).unwrap_or_else(|| {
            let ty = try_derive_value_type(node, &mut ResolverDiagnostics::new());
            read_values(node, ty, &mut unraised)
        });
        let nested = port.elided.then_some((port.position, node.id.as_str()));
        let group = groups.representative(member.0);
        for (attribute, value) in values.into_iter().enumerate() {
            if let Some(value) = value {
                declarations.push(Declaration {
                    group,
                    attribute,
                    value,
                    nested,
                });
            }
        }
    }
    diags.comparison_failure = unraised.0;
    declarations.sort_unstable_by(|a, b| {
        #[cfg(test)]
        DECLARATION_COMPARISONS.with(|count| count.set(count.get() + 1));
        (a.group, a.attribute)
            .cmp(&(b.group, b.attribute))
            .then_with(|| a.value.order(&b.value))
    });
    for cluster in declarations.chunk_by(|a, b| a.cluster() == b.cluster()) {
        let Some(subject) = cluster
            .iter()
            .filter_map(|declaration| declaration.nested)
            .min()
            .map(|(_, iri)| iri)
        else {
            continue;
        };
        let mut distinct: Vec<&Declared> = cluster
            .iter()
            .map(|declaration| &declaration.value)
            .collect();
        distinct.dedup_by(|a, b| a.order(b) == Ordering::Equal);
        if distinct.len() > 1 {
            diags.raise(|| disagreement(COMPARED[cluster[0].attribute], &distinct, subject));
        }
    }
}

/// The refusal of a group whose members declare the `distinct` values (in order) of `attribute`,
/// about the nested boundary port `subject`.
fn disagreement(attribute: &str, distinct: &[&Declared], subject: &str) -> Diagnostic {
    let mut listed: Vec<String> = distinct
        .iter()
        .take(LISTED_VALUES)
        .map(|value| value.quoted())
        .collect();
    if distinct.len() > LISTED_VALUES {
        listed.push(format!("{} more", distinct.len() - LISTED_VALUES));
    }
    Diagnostic::error(
        DiagCode::UnitQuantityMismatch,
        format!(
            "a nested composite's boundary port declares a {attribute}, and the connectors it is \
             connected with declare conflicting {attribute} values: {}; §7.10 requires connected \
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
