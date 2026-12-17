//! Load-time specialization helpers for source-pinned G36 profile constructs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use oce_expr::{EvalResult, Scope};
use oce_model::{EnumClassId, Value, enum_class_id, enum_member_ordinal};

use crate::bridge::class_path_of;
use crate::document_groundings::DocumentGroundings;
use crate::dto::{IriRef, Node};
use crate::resolve::ResolverDiagnostics;
use crate::scope_chain::ScopeFrame;

use super::composite::is_runtime_composite;
use super::declaration_scope::{Pass, WithheldFindings, evaluate_declarations};
use super::guard_expressions::evaluate_guard;
use super::instance_interface::{contains_block_referents, is_derivation_shaped};
use super::local_name;
use super::value_types::first_type;

/// The result of pruning load-time conditional components/connectors.
#[derive(Clone, Debug, Default)]
pub(super) struct Specialization {
    inactive: HashSet<String>,
}

impl Specialization {
    /// Whether a source node was pruned by a false conditional guard.
    pub(super) fn is_inactive(&self, iri: &str) -> bool {
        self.inactive.contains(iri)
    }
}

/// Evaluate source-profile conditional nodes and record the inactive subset.
///
/// Also returns the [`WithheldFindings`] this pass computed over the declaration chains it
/// grounded for guard scopes: tagged contract findings that must surface once per import, from
/// the lowering view when both passes visit a chain — `lower` reconciles and releases them.
///
/// Three sites read `S231:hasInstance`, each scoped to the **derivation-shaped** structural
/// shape and to nothing wider (`_spec/19` R19-15) — a root's list, a runtime composite's list,
/// an orphan's list and a both-carrying node's list are never read here:
/// - the conditional-child scan chains a derivation-shaped parent's member list, so a
///   conditional member is a candidate and its guard is evaluated like any other;
/// - a derivation-shaped parent's value-carrying members join its guard scope through the
///   shared declaration chain ([`complete_scope`]);
/// - a **pruned** derivation-shaped instance's members are marked inactive in a second pass
///   after the propagation loop completes ([`mark_pruned_instance_members`]).
pub(super) fn specialize<'a>(
    doc: &'a crate::dto::CxfDocument,
    by_id: &HashMap<&str, &'a Node>,
    diags: &mut ResolverDiagnostics,
) -> (Specialization, WithheldFindings<'a>) {
    let mut specialization = Specialization::default();
    let mut withheld = WithheldFindings::default();
    let mut decisions: HashMap<&str, bool> = HashMap::new();
    // The nodes a false guard of their own pruned, as against those pruned with another node.
    let mut own_false: HashSet<&str> = HashSet::new();
    let contains_referents = contains_block_referents(doc);
    // A declaration many guard scopes list is grounded once for all of them when it reads no
    // name (issue #749).
    let mut groundings = DocumentGroundings::of(&doc.graph, by_id);

    for parent in &doc.graph {
        let derivation_shaped = is_derivation_shaped(parent, &contains_referents);
        let member_list: &[IriRef] = if derivation_shaped {
            parent.has_instance.as_slice()
        } else {
            &[]
        };
        let conditional_children: Vec<&Node> = parent
            .contains_block
            .iter()
            .chain(parent.has_input.iter())
            .chain(parent.has_output.iter())
            .chain(member_list.iter())
            .map(|r| r.id.as_str())
            .filter_map(|child_id| by_id.get(child_id).copied())
            .filter(|child| child.is_conditional == Some(true))
            .collect();
        if conditional_children.is_empty() {
            continue;
        }
        let members = if derivation_shaped {
            valued_member_declarations(parent, by_id)
        } else {
            Vec::new()
        };
        let scope = complete_scope(
            parent,
            &members,
            by_id,
            &mut groundings,
            &mut withheld,
            diags,
        );
        for child in conditional_children {
            let active = match decisions.get(child.id.as_str()).copied() {
                Some(active) => active,
                None => {
                    let active = evaluate_guard(child, &scope, diags).unwrap_or(true);
                    decisions.insert(child.id.as_str(), active);
                    active
                }
            };
            if !active {
                own_false.insert(child.id.as_str());
                mark_inactive(child, by_id, &mut specialization.inactive);
            }
        }
    }

    reinstate_declared_ports(doc, &own_false, &mut specialization);
    mark_pruned_instance_members(doc, &contains_referents, &mut specialization);

    (specialization, withheld)
}

/// A derivation-shaped parent's value-carrying members in ASCII-sorted `local_name` order —
/// the extra declarations its guard scope evaluates (R19-15 site 3). Value presence, not
/// classification, is the criterion: the class resolves after this pass runs. Sorted rather
/// than in array order because `hasInstance` array order must decide no value; under the
/// mutual scope the order decides refusal attribution only. Bounded honestly: this sort is
/// stable, so two members sharing one `local_name` tie and fall back to array order. Such a
/// pair is never owner-legal — both members refuse under `colliding-member-identity` — so what
/// array order can still move there is the attribution on an already-refused import, never
/// whether a document is accepted and never a grounded value on one that is.
fn valued_member_declarations<'a>(
    parent: &'a Node,
    by_id: &HashMap<&str, &'a Node>,
) -> Vec<&'a str> {
    let mut members: Vec<&str> = parent
        .has_instance
        .iter()
        .map(|r| r.id.as_str())
        .filter(|iri| by_id.get(iri).is_some_and(|node| node.value.is_some()))
        .collect();
    members.sort_by_key(|iri| local_name(iri));
    members
}

/// Reinstate every port an active runtime composite declares (`hasInput`/`hasOutput`) that a
/// pruned node's own lists marked inactive (issue #837): a declared boundary port leaves the model
/// only through a false guard of its own. Without this, a disabled block listing the root's `y`
/// in its own `hasOutput` made `y`, and the connection driving it, vanish with no diagnostic.
/// Runs after the propagation loop, against the final pruning, and before the member pass reads
/// the active set; it reinstates ports, never a composite, so it cannot reopen the set.
fn reinstate_declared_ports(
    doc: &crate::dto::CxfDocument,
    own_false: &HashSet<&str>,
    specialization: &mut Specialization,
) {
    let mut reinstated: Vec<&str> = Vec::new();
    for node in &doc.graph {
        if specialization.is_inactive(&node.id) || !is_runtime_composite(node) {
            continue;
        }
        reinstated.extend(
            node.has_input
                .iter()
                .chain(node.has_output.iter())
                .map(|port| port.id.as_str())
                .filter(|port| specialization.is_inactive(port) && !own_false.contains(port)),
        );
    }
    for port in reinstated {
        specialization.inactive.remove(port);
    }
}

/// Mark a pruned derivation-shaped instance's `hasInstance` members inactive, under reference
/// exclusivity against the FINAL active set (R19-15 site 2): a member is marked only when no
/// node that remains active references it — through a `hasInput`/`hasOutput` list, through
/// `containsBlock`, or as a member of an active derivation-shaped list. An `isConnectedTo`
/// edge is deliberately NOT a reference: connection is not ownership, and counting it would
/// silence the inactive-node checks this traversal feeds. Runs as a second pass after the
/// propagation loop completes, because "remains active" is ambiguous mid-loop; one pass
/// suffices — it marks members, never instances, so no marking can prune another instance and
/// reopen the set.
fn mark_pruned_instance_members(
    doc: &crate::dto::CxfDocument,
    contains_referents: &std::collections::HashSet<&str>,
    specialization: &mut Specialization,
) {
    let mut active_referenced: HashSet<&str> = HashSet::new();
    for node in &doc.graph {
        if specialization.is_inactive(&node.id) {
            continue;
        }
        for r in node
            .has_input
            .iter()
            .chain(node.has_output.iter())
            .chain(node.contains_block.iter())
        {
            active_referenced.insert(r.id.as_str());
        }
        if is_derivation_shaped(node, contains_referents) {
            active_referenced.extend(node.has_instance.iter().map(|r| r.id.as_str()));
        }
    }
    let marks: Vec<String> = doc
        .graph
        .iter()
        .filter(|node| {
            specialization.is_inactive(&node.id) && is_derivation_shaped(node, contains_referents)
        })
        .flat_map(|node| node.has_instance.iter().map(|r| r.id.as_str()))
        .filter(|member| !active_referenced.contains(member))
        .map(str::to_owned)
        .collect();
    specialization.inactive.extend(marks);
}

fn mark_inactive(node: &Node, by_id: &HashMap<&str, &Node>, inactive: &mut HashSet<String>) {
    let mut work = vec![node];
    let mut visited = HashSet::new();
    while let Some(node) = work.pop() {
        if !visited.insert(node.id.clone()) {
            continue;
        }
        inactive.insert(node.id.clone());
        for child in node
            .has_input
            .iter()
            .chain(node.has_output.iter())
            .chain(node.has_parameter.iter())
            .chain(node.has_constant.iter())
        {
            inactive.insert(child.id.clone());
        }
        for child in node.contains_block.iter().map(|r| r.id.as_str()) {
            inactive.insert(child.to_owned());
            if let Some(child_node) = by_id.get(child).copied() {
                work.push(child_node);
            }
        }
    }
}

/// Build the guard-evaluation scope from the parent's own declarations through the shared
/// order-independent mechanism ([`super::declaration_scope`]) at its specialize invocation: no
/// inactive filter (no final [`Specialization`] exists while this pass runs) and non-emitting
/// generic machinery; a COMPOSITE chain's tagged findings are recorded on `withheld` for
/// post-lowering reconciliation, while a leaf chain records none (R20-9 — its cycle/duplicate
/// participants simply fail to ground). Guard-level contracts
/// (`ConditionalGuardUnknownParameter` et al.) are unaffected — they emit from guard
/// evaluation, not from scope construction. `members` is a derivation-shaped parent's
/// value-carrying member appendix (R19-15 site 3), empty everywhere else.
///
/// A leaf parent's members are held in the types its class's catalog gives them, through the
/// class its `@type` bridges to (issue #759): the guard reads the Real a Real member holds, as
/// the parameter table does, and a composite's declared types are applied as before (issue
/// #735).
fn complete_scope<'a>(
    parent: &'a Node,
    members: &[&'a str],
    by_id: &HashMap<&str, &'a Node>,
    groundings: &mut DocumentGroundings,
    withheld: &mut WithheldFindings<'a>,
    diags: &mut ResolverDiagnostics,
) -> CompleteScope<'a> {
    let composite_chain = is_runtime_composite(parent);
    let evaluation = evaluate_declarations(
        parent,
        members,
        &ScopeFrame::root(),
        by_id,
        groundings,
        Pass::Specialize {
            diags,
            composite_chain,
            leaf_class: (!composite_chain)
                .then(|| first_type(parent).map(class_path_of))
                .flatten(),
        },
    );
    withheld.record(&parent.id, evaluation.withheld);
    // The local names the chain declares, as `evaluate_declarations` binds them, whether or not
    // they ground: a guard naming one that did not is told so.
    let declared = parent
        .has_parameter
        .iter()
        .chain(parent.has_constant.iter())
        .map(|r| local_name(&r.id))
        .chain(members.iter().map(|iri| local_name(iri)))
        .collect();
    CompleteScope {
        scope: evaluation.scope,
        declared,
    }
}

/// A parent's own grounded declarations (one frame over the empty root; own names are unique),
/// hash-indexed for guard lookups: the scope a conditional guard reads
/// ([`super::guard_expressions`]).
pub(super) struct CompleteScope<'a> {
    scope: Arc<ScopeFrame>,
    /// Every local name the parent's chain declares, grounded or not.
    declared: HashSet<&'a str>,
}

impl CompleteScope<'_> {
    /// Whether the parent declares `name`, whether or not it grounded to a scalar.
    pub(super) fn declares(&self, name: &str) -> bool {
        self.declared.contains(name)
    }

    /// The grounded scalar value of the declaration `name`, `None` when it is not one.
    pub(super) fn value(&self, name: &str) -> Option<&Value> {
        // Every own entry is a grounded scalar (`evaluate_declarations` grounds scalars only).
        match self.scope.lookup(name) {
            Some(EvalResult::Scalar(value)) => Some(value),
            _ => None,
        }
    }
}

impl Scope for CompleteScope<'_> {
    fn lookup(&self, name: &str) -> Option<&EvalResult> {
        self.scope.lookup(name)
    }

    fn enum_class(&self, qualified: &str) -> Option<EnumClassId> {
        enum_class_id(qualified)
    }

    fn enum_ordinal(&self, class: EnumClassId, literal: &str) -> Option<u32> {
        enum_member_ordinal(class, literal)
    }
}
