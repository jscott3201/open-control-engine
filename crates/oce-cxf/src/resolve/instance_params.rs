//! Ground-mode instance parameter grounding (resolver Step 7).
//!
//! Parameters ground in `hasParameter`/`hasConstant` array order, followed by the instance's
//! classified `hasInstance` parameter members in class-signature order
//! ([`InstanceDerivation::param_appendix`], R19-13 — appending last leaves existing goldens
//! unmoved, and duplicate names inside one instance were refused at derivation). A later
//! binding may reference an earlier one via the incrementally-built
//! [`ParamScope`]. VALUE references resolve on the split view — the inherited (enclosing)
//! region wins over a same-named sibling member (issue #239) — while array DIMENSION parsing
//! keeps the undivided latest-wins view (see `arrays.rs`). The appended members enter
//! `expand_array_param`'s sibling-name collision set, which is built once per instance from
//! `param_iris` itself (issue #731); that set is lookup-only and never iterated into a model id or
//! a vector order.
//!
//! Each binding is held in its catalog type as it is grounded (`real_parameters`): an Integer
//! bound to a parameter its class types Real becomes that Real, or is refused above 2^53 in
//! magnitude (issue #683), before it enters the table **and** the sibling scope, so a later
//! member's expression or reference reads the Real the parameter holds (issue #735).
//!
//! Bounded on hostile input: each instance reads its enclosing scope through the shared,
//! hash-indexed [`ScopeFrame`] its parent composite built (never a per-instance copy), siblings
//! are read from the instance's own table through a name index ([`SiblingBindings`], issue #864:
//! no second copy of a written array beside it), and every preserved array parameter in the document draws
//! on one [`ArrayElementBudget`]. A value the instance reads more than once (a node it lists
//! again, a broadcast array's one value) is grounded once ([`InstanceReads`], issues #711 and
//! #736), a value of a node many leaves list is grounded once for the document when it reads no
//! name ([`DocumentGroundings`], issue #749), every string value a table holds is counted against one [`StringParameterBudget`] for
//! the document, and each diagnostic is raised, so none is built once the list has ended.

use std::collections::HashMap;
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockId, BlockInstance, ParamTable};

use crate::arrays::{ArrayElementBudget, expand_array_param};
use crate::document_groundings::DocumentGroundings;
use crate::dto::Node;
use crate::instance_path_budget::{InstancePath::Parameter, InstancePathBudget};
use crate::node_map::NodeMap;
use crate::parameter_reads::{InstanceReads, StringParameterBudget};
use crate::resolve::ResolverDiagnostics;
use crate::scope_chain::{ParamScope, ScopeFrame};
use crate::sibling_bindings::SiblingBindings;

use super::enumeration_parameters::validate_enumeration_parameter_value;
use super::instance_interface::InstanceDerivation;
use super::local_name;
use super::parameter_attrs::CheckedParameters;
use super::real_parameters::hold_in_catalog_type;

/// One resolved instance's wiring state, carried from Step 3 through Steps 5-8.
pub(super) struct Inst<'a> {
    /// The dense block id assigned in `containsBlock` order.
    pub(super) id: BlockId,
    /// The instance's `@graph` node.
    pub(super) node: &'a Node,
    /// Active authored `hasInput` references in array order (empty on the `hasInstance`
    /// dialect — the derived vectors live on the side, keyed by instance IRI).
    pub(super) input_iris: Vec<&'a str>,
    /// Active authored `hasOutput` references in array order.
    pub(super) output_iris: Vec<&'a str>,
    /// The enclosing composite scope this instance grounds under (issue #239), shared with every
    /// sibling leaf of the same composite.
    pub(super) inherited_scope: Arc<ScopeFrame>,
}

/// One order for the payload lifetime pass and the actual reads.
fn listings<'a>(
    node: &'a Node,
    derivation: &'a InstanceDerivation,
) -> impl Iterator<Item = &'a str> {
    node.has_parameter
        .iter()
        .chain(node.has_constant.iter())
        .map(|r| r.id.as_str())
        .chain(
            derivation
                .param_appendix(&node.id)
                .iter()
                .map(String::as_str),
        )
}

/// Ground every instance's parameter table (Ground mode). A member with no `S231:value` is
/// `GroundingFailed`; a reference with no node at all is `UnresolvedReference` — the latter
/// arm is unreachable for `hasInstance` members, which the derivation refuses before this
/// loop runs (R19-3).
#[allow(clippy::too_many_arguments)]
pub(super) fn ground_instance_params(
    insts: &[Inst<'_>],
    derivation: &InstanceDerivation,
    by_id: &NodeMap<'_>,
    lists: &mut crate::array_lists::ArrayLists,
    blocks: &mut [BlockInstance],
    checked: &mut CheckedParameters,
    paths: &mut InstancePathBudget,
    diags: &mut ResolverDiagnostics,
) {
    lists.prepare(
        insts
            .iter()
            .flat_map(|inst| listings(inst.node, derivation))
            .filter_map(|iri| by_id.get(iri).copied()),
    );
    let mut array_budget = ArrayElementBudget::per_document();
    let mut dimensions = HashMap::new();
    let mut string_budget = StringParameterBudget::per_document();
    // A value many leaves list is grounded once for all of them when it reads no name (#749).
    let mut document = DocumentGroundings::of(insts.iter().map(|inst| inst.node), by_id);
    let mut paged = Vec::new();
    for inst in insts {
        // The instance's table, which is also the scope of its own grounded members (issue
        // #864); the inherited scope stays in its shared frame.
        let mut table = SiblingBindings::default();
        let mut classes = super::enumeration_parameters::SiblingClasses::default();
        let class_path = Arc::clone(&blocks[inst.id.0 as usize].class_iri);
        let enclosing: &ScopeFrame = &inst.inherited_scope;
        // Collected (not lazily iterated) so the array branch can build the sibling-name set
        // for its collision check. Order = hasParameter array order, then hasConstant array
        // order, then the derived member appendix in class-signature order.
        // Each listing that is not of an array node is charged its path, `<IRI>.<name>`, before
        // it enters this list; one that does not fit is refused and reserves nothing (issue #807).
        let mut param_iris: Vec<&str> = Vec::new();
        for piri in listings(inst.node, derivation) {
            let array = by_id.get(piri).is_some_and(|n| n.is_array == Some(true));
            if !array {
                let owner = inst.node.id.as_str();
                let charged = paths.take_path(Parameter, owner.len(), local_name(piri).len());
                if let Err(refusal) = charged {
                    diags.raise(|| refusal.diagnostic(piri, owner));
                    continue;
                }
            }
            param_iris.push(piri);
        }
        let mut reads = InstanceReads::of(inst.id, &param_iris, &mut document);
        for &piri in &param_iris {
            let Some(pnode) = by_id.get(piri).copied() else {
                diags.raise_borrowed(|| {
                    (
                        Diagnostic::error(
                            DiagCode::UnresolvedReference,
                            "parameter node not found",
                        ),
                        piri,
                    )
                });
                continue;
            };
            checked.refuse_malformed(pnode, piri, Some((&class_path, local_name(piri))), diags);
            let Some(cxf_val) = &pnode.value else {
                diags.raise_borrowed(|| {
                    (
                        Diagnostic::error(
                            DiagCode::GroundingFailed,
                            "parameter has no value (Ground mode)",
                        ),
                        piri,
                    )
                });
                continue;
            };
            validate_enumeration_parameter_value(
                pnode,
                cxf_val,
                &ParamScope::with_enclosing(enclosing, &table),
                &mut reads.groundings.document().enumerations,
                &mut checked.names,
                |names, key| {
                    enclosing
                        .binding_class(key)
                        .unwrap_or_else(|| classes.lookup(names, key, &table))
                },
                diags,
            );
            if pnode.is_array == Some(true) {
                // A preserved array parameter expands to per-element scalar entries (doc 04
                // §3.6.1). Both CXF encodings (this, and pre-flattened k_1/k_2 scalars)
                // converge here.
                let mut list = lists.listing(pnode);
                expand_array_param(
                    piri,
                    inst.node,
                    &class_path,
                    pnode,
                    cxf_val,
                    list.as_deref_mut(),
                    enclosing,
                    &mut reads,
                    &mut table,
                    &mut array_budget,
                    &mut dimensions,
                    &mut string_budget,
                    diags,
                );
                if let Some(list) = list {
                    list.finish();
                }
            } else {
                // Scalar parameter: grounded once however often the instance lists it.
                let scope = ParamScope::with_enclosing(enclosing, &table);
                let repeated = reads.groundings.is_repeated(piri);
                match &*reads.groundings.ground(pnode, cxf_val, &scope, repeated) {
                    Ok(v) => match string_budget.take(v) {
                        Ok(()) => {
                            // The shared grounding stays as grounded; each listing holds its
                            // own copy in this parameter's catalog type (issues #683, #735).
                            let name: Arc<str> = Arc::from(local_name(piri));
                            let v = hold_in_catalog_type(
                                &class_path,
                                &inst.node.id,
                                piri,
                                &name,
                                v.clone(),
                                diags,
                            );
                            table.push(name, v);
                        }
                        Err(refusal) => diags.raise(|| refusal.diagnostic(piri, &inst.node.id)),
                    },
                    Err(e) => diags.binding_failure(inst.node, pnode, e, false),
                }
            }
        }
        // Later leaves read their own sibling table, never this one. Avoid overlapping
        // the contiguous copy with positional values retained for those later owners.
        if table.is_paged() {
            paged.push((inst.id, table.into_rows()));
        } else {
            blocks[inst.id.0 as usize].params = ParamTable {
                values: table.into_table(),
            };
        }
    }
    drop(document);
    for (id, rows) in paged {
        blocks[id.0 as usize].params = ParamTable {
            values: rows.into_table(),
        };
    }
}
