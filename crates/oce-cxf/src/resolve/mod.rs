//! The Layer-A → flat-`ModelGraph` resolver (doc 04 §7.1).
//!
//! AD-1: there is **no** hierarchical Layer-B — composites are flattened away here and the resolver
//! emits the flat `oce_model::ModelGraph` (D1's executable truth) directly. Only the elementary
//! instances named by the top composite's `containsBlock` become [`oce_model::BlockInstance`]s; the
//! composite itself contributes only its boundary ports (`hasInput`/`hasOutput`) and child list.
//! An instance's interface comes from its own `hasInput`/`hasOutput` lists, or — for an instance
//! declaring neither — from its `S231:hasInstance` member list, classified against the resolved
//! class signature (`instance_interface`, `_spec/19`).
//!
//! ## Determinism
//! Every assignment of a `BlockId`, `ConnectorId`, vector position, or sort key is driven by an
//! **array** order — `@graph` array position, `containsBlock` order, an instance's `hasInput`/
//! `hasOutput`/`hasParameter` array order, or `isConnectedTo` array order. The `by_id` /
//! `block_of_iri` / `conn_of_iri` maps are **lookup-only**: their iteration order never feeds a
//! model id, a vector position, or a diagnostic order. The resolver's determinism tests re-import
//! twice and byte-compare the whole `ModelGraph`, so any `HashMap`-iteration-order leak here is a
//! defect.
//!
//! The order contract, stated once: array order is load-bearing wherever the resolver reads an
//! array — `@graph` node position, `containsBlock` order, each instance's port and parameter
//! lists, `isConnectedTo` order. Two carve-outs: the boundary-input elision vector
//! (`external_inputs`) and the pass-through pair list are re-keyed on the boundary port's
//! own `@graph` node position instead of inheriting the order of that port's `isConnectedTo`
//! array (Step 9's re-key below); and a `S231:hasInstance` member array's order is load-bearing
//! for nothing — derived ports bind by name, synthesized connectors key on
//! `(owner @graph position, class-signature position)`, and classified parameter members append
//! in class-signature order (R19-13). Neither array order nor node position is a stable
//! identity: key by authored name, never by position.
//!
//! ## Boundary-input elision (AD-2)
//! A flat `Connection` is output→input only. A composite boundary **input** wired to a child input
//! is an illegal `In→In` edge: instead of a connection, the driven child input is recorded in
//! `ModelGraph.external_inputs` (legal in-degree 0) and tagged with the boundary's IRI. A child
//! **output** wired to a composite boundary output is likewise elided — the child output *is* the
//! model output. Boundary ports therefore receive **no `ConnectorId`**.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic, has_errors};
use oce_model::{BlockId, BlockInstance, Connector, ConnectorId, Dir, ModelGraph, ParamTable};

use crate::dto::{CxfDocument, Node};
use crate::instance_path_budget::InstancePathBudget;
use crate::{CxfError, bridge};
mod diagnostic_list;
pub(crate) use diagnostic_list::ResolverDiagnostics;

mod array_nodes;
mod attrs;
mod boundary_inputs;
mod boundary_outputs;
mod composite;
mod composite_orientation;
mod composite_rules;
#[cfg(test)]
mod composite_rules_tests;
mod connection_endpoints;
mod connection_orientation;
mod connections;
mod declaration_scope;
pub(crate) use declaration_scope::identifier_heads;
#[cfg(test)]
mod declaration_scope_leaf_types_tests;
#[cfg(test)]
mod declaration_scope_tests;
#[cfg(test)]
mod declaration_scope_withheld_tests;
mod diags;
pub(crate) mod enumeration_parameters;
pub(crate) mod extension_blocks;
mod guard_expressions;
#[cfg(test)]
mod guard_expressions_tests;
mod inactive_edges;
mod instance_interface;
mod instance_params;
mod instance_paths;
mod interface;
mod nested_boundaries;
mod nested_port_types;
mod parameter_attrs;
mod pass_through;
mod port_binding;
#[cfg(test)]
mod port_binding_tests;
mod real_parameters;
mod signal_sources;
pub(crate) use real_parameters::hold_in_catalog_type;
#[cfg(test)]
mod real_parameters_tests;
mod reference_keys;
mod report;
mod shared_iris;
mod single_assignment;
mod specialize;
pub(crate) mod term_shape;
mod value_types;
mod vocabulary_roles;

pub use report::ValidationReport;

use attrs::connector_attrs;
use composite::lower;
use connection_endpoints::EndpointLookups;
use diags::{finalize_diags, subject_of};
use instance_params::{Inst, ground_instance_params};
use specialize::specialize;
use value_types::{derive_value_type, first_type};

/// The refusal of the block `child`, whose `@type` `type_iri` names no class: its fragment, after
/// the last `#`, is empty once the `Buildings.Controls.OBC.` package is taken off (issue #612). It
/// imported with an empty class path, and only the facade refused it, at the content id.
/// `class-not-found`, subject the block, the type quoted as an excerpt.
fn empty_class(type_iri: &str, child: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ClassNotFound,
        format!(
            "`@type` `{}` names no block class: nothing follows its `#` once the \
             `Buildings.Controls.OBC.` package is taken off",
            oce_diag::quoted_identifier(type_iri)
        ),
    )
    .with_subject(child.to_owned())
}

/// The Ground-mode import mode. Only `Ground` exists today: `oce_model::Value` has no symbolic
/// variant, so a `Symbolic` mode would have no representable output. `#[non_exhaustive]` reserves
/// the future `Symbolic`/round-trip mode (OQ-3) without a breaking change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub enum ImportMode {
    /// Evaluate all parameter bindings to ground literals (the executable mode).
    #[default]
    Ground,
}

/// Options for [`import_cxf`](crate::import_cxf). `#[non_exhaustive]` + [`Default`] so a future
/// `LibraryIndex` / `shacl` field is non-breaking. (A `LibraryIndex` is deferred: current fixtures
/// declare their elementary interfaces inline, so the "library join" collapses to a registry
/// existence check via the internal `bridge` module.)
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct ResolveOptions {
    /// Import mode (Ground only today).
    pub mode: ImportMode,
    /// If `true`, any `Warning` also fails the load (doc 04 §9). Default `false`.
    pub deny_warnings: bool,
}

/// The local member name of a dotted instance-member `@id` — the segment after the **last `.`**,
/// e.g. `http://example.org#MinLoop.con.k` → `k`. This is the parameter key the block registry
/// looks up (`oce_blocks` reads `real_param(p, "k", …)`), so it MUST be the bare member name, not
/// the dotted path — a wrong name would silently fall back to the block's default value.
pub(crate) fn local_name(iri: &str) -> &str {
    iri.rsplit('.').next().unwrap_or(iri)
}

/// Identify authored connector nodes using the same pre-lowering roles as orientation.
/// Synthesized output identities have no authored node to read.
pub(crate) fn connector_ids(doc: &CxfDocument) -> std::collections::HashSet<&str> {
    let owners = instance_interface::contains_block_referents(doc);
    let mut ports = std::collections::HashSet::new();
    for owner in &doc.graph {
        ports.extend(
            owner
                .has_input
                .iter()
                .chain(owner.has_output.iter())
                .map(|r| r.id.as_str()),
        );
        if !instance_interface::is_derivation_shaped(owner, &owners) {
            continue;
        }
        let Some(names) = first_type(owner)
            .map(crate::bridge::class_path_of)
            .and_then(oce_blocks::port_names::port_names)
        else {
            continue;
        };
        for member in owner.has_instance.iter() {
            let name = local_name(&member.id);
            if names.inputs.contains(&name) || names.outputs.contains(&name) {
                ports.insert(member.id.as_str());
            }
        }
    }
    ports
}

/// An instance's effective port IRI views: the derived signature-ordered vectors where an
/// interface was derived (`hasInstance` dialect), the authored array-ordered lists otherwise.
fn port_views<'a>(
    derivation: &'a instance_interface::InstanceDerivation,
    inst: &'a Inst<'_>,
) -> (Vec<&'a str>, Vec<&'a str>) {
    match derivation.interface(&inst.node.id) {
        Some(d) => (
            d.inputs.iter().map(String::as_str).collect(),
            d.outputs.iter().map(String::as_str).collect(),
        ),
        None => (inst.input_iris.clone(), inst.output_iris.clone()),
    }
}

/// The refusal of the instance `iri` whose signature probe takes the probes' constructed total
/// to `requested` words, past [`oce_blocks::MAX_CONSTRUCTED_WORDS`] (issue #722). The message
/// is the one the facade records for the same budget at instantiation.
fn constructed_too_large(iri: &str, requested: u64) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "constructed blocks too large: {requested} word(s) held by the blocks through this \
             block exceed the supported maximum ({} words). Remedy: reduce table, matrix or \
             vector sizes, or split the model.",
            oce_blocks::MAX_CONSTRUCTED_WORDS
        ),
    )
    .with_subject(iri.to_owned())
}

/// `diags`, a refusal list raised before any connector exists, in the order every refusal list
/// is sorted in: by subject, then code, then message, the closing error of a list that ended last.
pub(crate) fn sorted_refusals(
    diags: crate::authored_diagnostics::AuthoredDiagnostics,
) -> Vec<Diagnostic> {
    let (list, sources) = diags.into_list();
    diags::sort_findings(list, &HashMap::new(), &sources)
}

/// Resolve a CXF document into the flat [`ModelGraph`] (doc 04 §7.1). See the module docs for the
/// determinism and boundary-elision contracts.
///
/// The read holds one copy of the document's nodes (issue #808): `doc` is expanded in place and
/// lowered in place, and every later step reads that one document.
pub(crate) fn resolve(
    doc: CxfDocument,
    raw: &[u8],
    opts: &ResolveOptions,
) -> Result<(ModelGraph, ValidationReport), CxfError> {
    // --- Step 0: expand identity and typing tokens against `@context`, in place (doc 04 R-3),
    // BEFORE any `@id` index exists — expansion must precede the by_id build or
    // `ex:A` and its absolute spelling become two nodes instead of a `DuplicateId`. A document
    // whose identity tokens cannot be canonicalized is refused here with typed diagnostics.
    let mut sources = crate::expand::Sources::default();
    let expanded = match crate::expand::expand_with_sources(doc, Some(raw), &mut sources) {
        Ok(expanded) => expanded,
        Err(diags) => return Err(CxfError::Validation(sorted_refusals(diags))),
    };
    let (mut graph, report, mut pending) = resolve_expanded(expanded, opts, &mut sources)?;
    sources
        .collect(raw, &mut graph)
        .map_err(|d| CxfError::Validation(vec![d]))?;
    interface::link(&mut pending.interface, &graph, &pending.originals);
    graph.interface = Some(Arc::new(pending.interface));
    Ok((graph, report))
}

struct PendingInterface {
    interface: oce_model::interface::Interface,
    originals: Vec<Option<Arc<str>>>,
}

fn resolve_expanded(
    mut expanded: CxfDocument,
    opts: &ResolveOptions,
    sources: &mut crate::expand::Sources,
) -> Result<(ModelGraph, ValidationReport, PendingInterface), CxfError> {
    // The source pass retains the resolved prefix table. Lowering reads only
    // expanded identities, so release the original (potentially large) bindings.
    expanded.context = crate::dto::Context::List(Vec::new());
    let mut lists = crate::array_lists::ArrayLists::take(&mut expanded.graph);
    let doc = &expanded;
    let mut diags = ResolverDiagnostics::new();

    // --- Step 1: @graph presence + index by @id (DuplicateId / MalformedDocument), and every
    // reference read as its `@id` alone (`reference_keys`). by_id is lookup-only. A poisoned index
    // (empty graph, duplicate ids) or a reference carrying other keys is fatal — return
    // immediately.
    if doc.graph.is_empty() {
        return Err(CxfError::Validation(vec![Diagnostic::error(
            DiagCode::MalformedDocument,
            "CXF @graph is empty — nothing to resolve",
        )]));
    }
    let mut by_id: HashMap<&str, (usize, &Node)> = HashMap::with_capacity(doc.graph.len());
    for (index, node) in doc.graph.iter().enumerate() {
        if node.id.is_empty() {
            let subject = format!("connector at @graph[{index}]");
            diags.push(
                Diagnostic::error(
                    DiagCode::MissingConnectorId,
                    format!("{subject} is missing its authored @id"),
                )
                .with_subject(subject),
            );
            continue;
        }
        if let Some((first_index, _)) = by_id.insert(node.id.as_str(), (index, node)) {
            diags.push(
                Diagnostic::error(
                    DiagCode::DuplicateId,
                    format!(
                        "duplicate @id `{}` on @graph nodes {first_index} and {index}",
                        oce_diag::quoted_identifier(&node.id)
                    ),
                )
                .with_subject(node.id.clone()),
            );
        }
    }
    reference_keys::refuse(doc, &mut diags);
    if !has_errors(&diags) {
        vocabulary_roles::check(doc, &by_id, &mut diags);
    }
    if has_errors(&diags) {
        return Err(CxfError::Validation(finalize_diags(diags, &HashMap::new())));
    }

    let by_id: HashMap<&str, &Node> = by_id
        .into_iter()
        .map(|(id, (_, node))| (id, node))
        .collect();
    let (specialization, withheld) = specialize(doc, &by_id, &mut diags);
    // --- Step 1b: an active extension block refuses the document before lowering reads its
    // structure (see `extension_blocks`); the withheld findings are released on this path too.
    if extension_blocks::refuse(doc, &specialization, &mut diags) {
        withheld.emit_unvisited(&HashSet::new(), &mut diags);
        return Err(CxfError::Validation(finalize_diags(diags, &HashMap::new())));
    }
    array_nodes::reject_unsupported(doc, &specialization, &mut diags);
    // The identities held under instance IRIs (issue #807): padded outputs now, before lowering
    // builds them; parameter listings in Step 7; boundary-driven inputs after Step 9.
    let mut instance_paths = InstancePathBudget::per_document();
    if !instance_paths::charge_padded_outputs(doc, &specialization, &mut instance_paths, &mut diags)
    {
        withheld.emit_unvisited(&HashSet::new(), &mut diags);
        return Err(CxfError::Validation(finalize_diags(diags, &HashMap::new())));
    }
    // One set for the whole resolve: lowering's declarations and Step 7's leaf parameters both
    // shape-check through it, so a parameter node read twice is reported once (issue #559).
    let mut checked_parameters = parameter_attrs::CheckedParameters::default();
    // Lowering reads `doc` in place and holds what it changes beside it, so every step below
    // reads the one document, through the one index (issue #808).
    let lowered = lower(
        doc,
        &by_id,
        &specialization,
        withheld,
        &mut checked_parameters,
        &mut diags,
    );

    // --- Step 2: classify — the top composite selected by the pre-lowering pass names the flattened
    // instances and boundary ports. The root may have zero active children after specialization, so it
    // cannot be inferred from a non-empty `containsBlock` after pruning. Its instances are the
    // leaves lowering collected, never its authored `containsBlock`.
    let top = match lowered
        .root_iri
        .as_deref()
        .filter(|_| !lowered.boundary_traversal_failed)
        .and_then(|root| by_id.get(root).copied())
    {
        Some(top) => top,
        None => {
            return Err(CxfError::Validation(finalize_diags(diags, &HashMap::new())));
        }
    };
    // Only an executable graph has a root. Vocabulary data (notably CXF-Core's class
    // declarations) can still carry several types through the document reader.
    for node in &doc.graph {
        if node
            .r#type
            .as_ref()
            .is_some_and(|types| types.as_slice().len() > 1)
        {
            diags.raise_on(&node.id, || {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "an instance may declare at most one @type; write one IRI or a singleton array",
                )
            });
        }
    }
    let child_iris: Vec<&str> = lowered
        .leaves
        .iter()
        .map(String::as_str)
        .filter(|iri| !specialization.is_inactive(iri))
        .collect();
    let boundary_in: HashSet<&str> = top
        .has_input
        .iter()
        .map(|r| r.id.as_str())
        .filter(|iri| !specialization.is_inactive(iri))
        .collect();
    let boundary_out: HashSet<&str> = top
        .has_output
        .iter()
        .map(|r| r.id.as_str())
        .filter(|iri| !specialization.is_inactive(iri))
        .collect();
    let mut missing_boundaries: HashSet<&str> = HashSet::new();
    for iri in top
        .has_input
        .iter()
        .chain(top.has_output.iter())
        .map(|r| r.id.as_str())
    {
        // Re-apply the specialization-filtered sets so an inactive conditional boundary whose
        // node is absent does not diagnose.
        if (boundary_in.contains(iri) || boundary_out.contains(iri))
            && !by_id.contains_key(iri)
            && missing_boundaries.insert(iri)
        {
            diags.push(
                Diagnostic::error(DiagCode::UnresolvedReference, "boundary node not found")
                    .with_subject(iri.to_owned()),
            );
        }
    }

    // --- Step 3: assign BlockId in containsBlock array order; bridge @type → class_path and check
    // the registry (Step 4 folded in). block_of_iri is lookup-only.
    let mut block_of_iri: HashMap<&str, BlockId> = HashMap::with_capacity(child_iris.len());
    let mut blocks: Vec<BlockInstance> = Vec::with_capacity(child_iris.len());
    let mut insts: Vec<Inst> = Vec::with_capacity(child_iris.len());
    for (k, &child) in child_iris.iter().enumerate() {
        let Some(node) = by_id.get(child).copied() else {
            diags.push(
                Diagnostic::error(
                    DiagCode::UnresolvedReference,
                    "containsBlock child not found",
                )
                .with_subject(child.to_owned()),
            );
            continue;
        };
        let id = BlockId(k as u32);
        block_of_iri.insert(child, id);
        // IRI → class_path bridge + registry existence (ClassNotFound covers non-subset, e.g. PID;
        // an extension block never reaches here — Step 1b refused it).
        let class_path = match first_type(node) {
            Some(t) => {
                let class_path = bridge::class_path_of(t);
                // A type whose fragment is empty, once the OBC package is taken off, names no class
                // (issue #612): `http://example.org#`, `urn:x#`, `…#Buildings.Controls.OBC.`.
                if class_path.is_empty() {
                    diags.push(empty_class(t, child));
                }
                class_path
            }
            None => {
                diags.push(
                    Diagnostic::error(DiagCode::ClassNotFound, "instance node has no @type")
                        .with_subject(child.to_owned()),
                );
                ""
            }
        };
        if !class_path.is_empty() && oce_blocks::lookup(class_path).is_none() {
            diags.push(
                Diagnostic::error(
                    DiagCode::ClassNotFound,
                    format!(
                        "no registered block class for `{}`",
                        oce_diag::quoted_identifier(class_path)
                    ),
                )
                .with_subject(child.to_owned()),
            );
        }
        insts.push(Inst {
            id,
            node,
            input_iris: node
                .has_input
                .iter()
                .map(|r| r.id.as_str())
                .filter(|iri| !specialization.is_inactive(iri))
                .collect(),
            output_iris: node
                .has_output
                .iter()
                .map(|r| r.id.as_str())
                .filter(|iri| !specialization.is_inactive(iri))
                .collect(),
            inherited_scope: lowered
                .inherited_scope
                .get(child)
                .cloned()
                .unwrap_or_default(),
        });
        blocks.push(BlockInstance {
            id,
            // NOTE: `class_iri` holds the *bridged class_path* (e.g. "CDL.Reals.Add"), the join key
            // for `oce_blocks::lookup` — NOT the full @type IRI. Field name is a known wart inherited
            // from the spec sketch.
            class_iri: Arc::from(class_path),
            inputs: Vec::new(),            // filled in Step 5b
            outputs: Vec::new(),           // filled in Step 5b
            params: ParamTable::default(), // filled in Step 7
            decl_order: k as u32,
            instance_iri: Some(Arc::from(child)),
        });
    }

    // Positions of every lowered `@graph` node — block-2 ordering below and Step 9's re-key
    // both read it. Lookup-only.
    let graph_pos: HashMap<&str, usize> = doc
        .graph
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();

    // --- Step 4b: derive `hasInstance` child interfaces and compare both-carrying instances
    // (`_spec/19`; see `instance_interface`). Everything the derivation consumes is readable
    // here (R19-4), and every skip verdict is reached before Step 5a numbers anything.
    let derivation = {
        let inst_meta: Vec<(BlockId, &Node, &str)> = insts
            .iter()
            .map(|i| (i.id, i.node, blocks[i.id.0 as usize].class_iri.as_ref()))
            .collect();
        instance_interface::derive(
            &expanded,
            &inst_meta,
            &by_id,
            &graph_pos,
            &specialization,
            &lists,
            &mut diags,
        )
    };

    // --- Step 5a: assign ConnectorId in @graph array order to every node referenced by an
    // instance port (boundary ports are referenced by the COMPOSITE, never an instance, so they are
    // naturally excluded → no ConnectorId), the union taken over both dialects — authored
    // references and derived member identities alike (node-less and padded identities are inert
    // here, matching no `@graph` node). Synthesized connectors then number as one appended
    // block, ordered by `(owner @graph position, class-signature concatenation position)` —
    // the one total ConnectorId order of R19-5. conn_of_iri is lookup-only.
    let mut instance_port_ids: HashSet<&str> = insts
        .iter()
        .flat_map(|i| i.input_iris.iter().chain(i.output_iris.iter()).copied())
        .collect();
    instance_port_ids.extend(derivation.derived_port_identities());
    let mut conn_nodes: Vec<&Node> = Vec::new();
    let mut conn_of_iri: HashMap<&str, ConnectorId> = HashMap::new();
    for node in &doc.graph {
        if instance_port_ids.contains(node.id.as_str())
            && !conn_of_iri.contains_key(node.id.as_str())
        {
            let id = ConnectorId(conn_nodes.len() as u32);
            conn_of_iri.insert(node.id.as_str(), id);
            conn_nodes.push(node);
        }
    }
    for (k, synth) in derivation.synthesized.iter().enumerate() {
        conn_of_iri.insert(
            synth.identity.as_str(),
            ConnectorId((conn_nodes.len() + k) as u32),
        );
    }
    let role_aliases =
        boundary_inputs::refuse_role_aliases(top, &boundary_in, &conn_of_iri, &insts, &mut diags);

    // --- Step 5b: wiring — direction + owner come authoritatively from the instance port lists
    // (the side a connector is referenced on; a derived instance's signature-ordered vectors
    // stand in for its absent authored lists). Fill instance.inputs/outputs in array order.
    let mut owner_dir: Vec<Option<(BlockId, Dir)>> =
        vec![None; conn_nodes.len() + derivation.synthesized.len()];
    for inst in &insts {
        let (derived_in, derived_out) = port_views(&derivation, inst);
        for (slot, iris, dir) in [
            (true, &derived_in, Dir::In),
            (false, &derived_out, Dir::Out),
        ] {
            for &iri in iris {
                match conn_of_iri.get(iri).copied() {
                    Some(cid) if owner_dir[cid.0 as usize].is_some() => {
                        // A connector IRI referenced by more than one instance port would otherwise
                        // be silently wired into two blocks (last-writer-wins owner + double-listed
                        // in both `inputs` vectors), which the scheduler would treat as one shared
                        // runtime cell. Reject it as malformed; do not overwrite or double-list.
                        diags.push(diags::shared_instance_port().with_subject(iri.to_owned()));
                    }
                    Some(cid) => {
                        owner_dir[cid.0 as usize] = Some((inst.id, dir));
                        let b = &mut blocks[inst.id.0 as usize];
                        if slot {
                            b.inputs.push(cid)
                        } else {
                            b.outputs.push(cid)
                        }
                    }
                    None => diags.push(
                        Diagnostic::error(DiagCode::UnresolvedReference, "instance port not found")
                            .with_subject(iri.to_owned()),
                    ),
                }
            }
        }
    }

    // --- Step 6: build connectors in ConnectorId order (value_type from isOfDataType, falling back
    // to the @type port term; dir/owner from Step 5b). The resolver PARSES each connector's declared
    // §7.4.1 attributes (unit/quantity/displayUnit/min/max/nominal) onto `Connector.attrs` so the
    // §7.10 deep gate (oce-validate) has something to *unify* — unification is oce-validate's job
    // (AD-8), but the declared attrs must flow from CXF first or the gate is dead on real input.
    let mut connectors: Vec<Connector> =
        Vec::with_capacity(conn_nodes.len() + derivation.synthesized.len());
    for (i, &node) in conn_nodes.iter().enumerate() {
        // A derived member node types by R19-6's precedence — the signature `PortKind` with a
        // resolvable declared type winning — and absence of a type is not a diagnostic there.
        let vt = match derivation.member_value_fallback(node.id.as_str()) {
            Some(fallback) => {
                instance_interface::derive_member_value_type(node, fallback, &mut diags)
            }
            None => derive_value_type(node, &mut diags),
        };
        let (block, dir) = owner_dir[i].unwrap_or_else(|| {
            diags.push(
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "connector owned by no instance",
                )
                .with_subject(node.id.clone()),
            );
            (BlockId(0), Dir::In)
        });
        let mut c = Connector::new(ConnectorId(i as u32), block, dir, vt, i as u32);
        c.iri = Some(Arc::from(node.id.as_str()));
        c.attrs = connector_attrs(node, vt, &mut diags);
        connectors.push(c);
    }
    // Block 2: synthesized connectors, in the ruled order, `decl_order` following the same
    // total ConnectorId order (R19-5). Owner and direction come from the derivation — every
    // synthesized identity is referenced by exactly the instance that derived it.
    for (k, synth) in derivation.synthesized.iter().enumerate() {
        let id = ConnectorId((conn_nodes.len() + k) as u32);
        let mut c = Connector::new(id, synth.owner, synth.dir, synth.value_type, id.0);
        c.iri = Some(Arc::from(synth.identity.as_str()));
        connectors.push(c);
    }

    // --- Step 7: ground parameters (Ground mode) — see `instance_params` for the order and
    // the #239 enclosing-wins split.
    ground_instance_params(
        &insts,
        &derivation,
        &by_id,
        &mut lists,
        &mut blocks,
        &mut checked_parameters,
        &mut instance_paths,
        &mut diags,
    );

    // --- Step 8: interface agreement — arity, then port identity. Arity must match or the
    // engine's emit-by-port-index would later index past `inputs`/`outputs` and PANIC on the tick.
    // Identity is the separate question of WHICH connector belongs at each index: a document that
    // names its ports after the class's declared ports is permuted into signature order rather than
    // read positionally, because the reference toolchain orders connectors alphabetically and a
    // same-kind transposition is invisible to every other guard. See `port_binding`.
    //
    // Each probe is charged to the constructed budget before the next is built (issue #722): a
    // document whose probes cross it is refused here, and no later block is constructed, so the
    // work a hostile document costs is bounded by the budget and not by its block count.
    let mut probes = oce_blocks::ConstructedBudget::new();
    for inst in &insts {
        let idx = inst.id.0 as usize;
        // A derivation-refused instance never reaches the agreement check: its tagged refusal
        // REPLACES the arity diagnostic — the same carve-out an unregistered class takes
        // (R19-10) — and its members were withdrawn before anything was numbered.
        if derivation.is_skipped(&inst.node.id) {
            continue;
        }
        let class_path = blocks[idx].class_iri.clone();
        if class_path.is_empty() {
            continue;
        }
        let Some(entry) = oce_blocks::lookup(&class_path) else {
            continue;
        };
        let probe = (entry.make)(&blocks[idx].params);
        if let Err(requested) = probes.charge(probe.as_ref()) {
            diags.raise(|| constructed_too_large(&inst.node.id, requested));
            break;
        }
        let (derived_in, derived_out) = port_views(&derivation, inst);
        port_binding::check_and_bind(
            &mut blocks[idx],
            &probe.resolved_signature(),
            &inst.node.id,
            (&derived_in, &derived_out),
            &mut diags,
        );
    }

    // --- Step 9: collect connections with boundary elision (authored source @graph order followed
    // by node-less derived sources in block-2 order; target array order within each source).
    // Mutates connectors[].iri for the elided boundary-input child. See `connections`.
    // Boundary nodes never enter Step 6, so derive their types separately in deterministic graph
    // order. Keep failed derivations as `None`: the helper has already diagnosed the declaration,
    // and the elision arms must not add a placeholder-based TypeMismatch.
    let boundary_types = pass_through::derive_boundary_types(
        doc,
        lowered.graph_edge_groups(),
        &boundary_in,
        &boundary_out,
        &mut diags,
    );
    // A nested boundary port's declared type against the connectors it joins, now that each
    // has its type (issue #831; `nested_port_types`).
    lowered.nested_port_types.refuse_disagreement(
        |iri| match conn_of_iri.get(iri) {
            Some(id) => Some(connectors[id.0 as usize].value_type),
            None => boundary_types.get(iri).copied().flatten(),
        },
        &mut diags,
    );
    let connector_dirs: Vec<Dir> = connectors.iter().map(|c| c.dir).collect();
    // External input lowering replaces the child IRI with its host path. Keep
    // the original allocation for agreement diagnostics, including flat graphs.
    let original_iris: Vec<_> = connectors.iter().map(|c| c.iri.clone()).collect();
    let interface = interface::capture(doc, top, &boundary_in, &boundary_types)?;
    // What an edge dropped for an inactive end is checked against (`inactive_edges`).
    let inactive_dirs = inactive_edges::declared_dirs(&expanded, &top.id, &specialization);
    let erased_boundaries = lowered.erased_boundaries();
    let connections::CollectedConnections {
        connections,
        mut external_inputs,
        boundary_input_assignments,
        mut pass_through_pairs,
        boundary_output_drivers,
        boundary_output_sources,
        boundary_inputs_read,
        boundary_outputs_only_dropped,
    } = connections::collect(
        lowered.connection_edges(),
        EndpointLookups {
            specialization: &specialization,
            boundary_in: &boundary_in,
            boundary_out: &boundary_out,
            conn_of_iri: &conn_of_iri,
            connector_dirs: &connector_dirs,
            by_id: &by_id,
            boundary_types: &boundary_types,
            inactive_dirs: &inactive_dirs,
            erased_boundaries: &erased_boundaries,
        },
        &mut connectors,
        &mut diags,
    );

    boundary_input_assignments.emit_diagnostics(&connections, &connectors, &mut diags);

    // Declared-interface checks (`boundary_outputs`): refuse a declared output whose IRI
    // shadows an existing connector identity, one with multiple distinct drivers, and one whose
    // every driver was dropped with an inactive node, and warn for one that nothing drives.
    boundary_outputs::check_declared_interface(
        top,
        &boundary_outputs::DeclaredOutputs {
            boundary_in: &boundary_in,
            boundary_out: &boundary_out,
            conn_of_iri: &conn_of_iri,
            by_id: &by_id,
            drivers: &boundary_output_drivers,
            only_dropped: &boundary_outputs_only_dropped,
        },
        &mut diags,
    );

    // `external_inputs` was filled by walking `@graph`, appending each boundary target as it was
    // met — so within one boundary port the vector inherited the order of that port's
    // `isConnectedTo` ARRAY. Two documents that list one port's fan-out targets in different orders
    // describe the same model and produced transposed vectors.
    //
    // The order is observable, which is what makes this worth fixing rather than tidying: `export`
    // emits the composite's boundary nodes in `external_inputs` first-occurrence order AND fills
    // each boundary node's own `isConnectedTo` array from the same vector, so a transposition here
    // is a same-kind port swap — the hazard `port_binding` exists to prevent, and one no arity or
    // kind check can see, because the count and the kinds are unchanged.
    //
    // Re-key on the boundary port's own node position (`graph_pos`, built before Step 4b). Note
    // the scope of the claim: `@graph` is an unordered set in JSON-LD, so this makes the order
    // independent of the *array* spelling, not of node order — node order remains load-bearing
    // here exactly as `resolve_golden` already records for the rest of the resolver.
    let boundary_outputs =
        boundary_outputs::materialize(doc, &boundary_output_sources, &boundary_types, &mut diags);
    // Each key once per pair (`sort_by_cached_key`, stable like `sort_by_key`), and each IRI's
    // position once per allocation: a boundary input passed to `n` outputs is looked up once.
    let mut positions = shared_iris::PositionsByView::new(&graph_pos);
    pass_through_pairs.sort_by_cached_key(|(input, output)| {
        (
            positions.get(input.as_str()).unwrap_or(usize::MAX),
            positions.get(output.as_str()).unwrap_or(usize::MAX),
        )
    });
    pass_through::materialize(
        pass_through_pairs,
        &boundary_types,
        &by_id,
        &mut blocks,
        &mut connectors,
        &mut external_inputs,
        &mut diags,
    );
    let mut graph = ModelGraph {
        interface: None,
        signals: Vec::new(),
        blocks,
        connectors,
        connections,
        external_inputs,
        boundary_inputs: Vec::new(),
        boundary_outputs,
    };
    instance_paths::charge_boundary_inputs(&graph, &mut instance_paths, &mut diags);
    let boundary_inputs =
        boundary_inputs::materialize(doc, &graph, &role_aliases, &boundary_types, &mut diags);
    graph.boundary_inputs = boundary_inputs;
    boundary_inputs::warn_unread(
        top,
        &boundary_in,
        &boundary_out,
        &by_id,
        &role_aliases,
        &boundary_inputs_read,
        &mut diags,
    );
    graph.signals = lowered.nested_port_types.signals;
    signal_sources::attach(
        &mut graph,
        doc,
        sources,
        &conn_of_iri,
        &original_iris,
        &boundary_in,
        &boundary_types,
        &mut diags,
    );
    // `ConnectorId` is not a tie-break here, it is the whole discriminator, and calling it a
    // tie-break would misdescribe what changed: every entry belonging to ONE boundary port shares
    // that port's node position, so the first key component only orders port GROUPS relative to
    // each other, and `ConnectorId` alone orders within a group. That second component is what
    // moved all fifteen goldens. It is assigned in Step 5a from `@graph` order over instance port
    // nodes, so it does not follow the boundary port's array spelling.
    // The same keys as before, each computed once per input and each boundary's position looked
    // up once per allocation, where the key used to hash the IRI on every comparison (issue #815).
    let mut positions = shared_iris::PositionsByView::new(&graph_pos);
    graph.external_inputs.sort_by_cached_key(|id| {
        let pos = graph.connectors[id.0 as usize]
            .iri
            .as_deref()
            .and_then(|iri| positions.get(iri))
            .unwrap_or(usize::MAX);
        (pos, id.0)
    });

    // --- Step 10: gross direction/type fail-fast on emitted edges (AD-8; deep §7.10 is oce-validate).
    let connectors = &graph.connectors;
    for c in &graph.connections {
        let (f, t) = (&connectors[c.from.0 as usize], &connectors[c.to.0 as usize]);
        if f.dir != Dir::Out || t.dir != Dir::In {
            diags.push(
                Diagnostic::error(
                    DiagCode::DirectionMismatch,
                    "connection is not output→input",
                )
                .with_subject(subject_of(f)),
            );
        }
        if f.value_type != t.value_type {
            diags.push(
                Diagnostic::error(
                    DiagCode::TypeMismatch,
                    format!(
                        "connected types differ: {:?} → {:?}",
                        f.value_type, t.value_type
                    ),
                )
                .with_subject(subject_of(t)),
            );
        }
    }

    // --- Step 11: boundary-aware single-assignment pre-check (AD-2). in-degree per input over the
    // emitted connections; in-degree 0 is legal iff the input is an external boundary input.
    single_assignment::check(
        &graph.connectors,
        &graph.connections,
        &graph.external_inputs,
        &mut diags,
    );

    if !has_errors(&diags) {
        term_shape::refuse_unread_identities(doc, &mut diags);
    }
    if !has_errors(&diags)
        && let Some(failure) = diags.comparison_failure.take()
    {
        diags.push(failure);
    }
    // --- Step 12: deterministic sort + return. On any Error (or any Warning under deny_warnings),
    // withhold the graph and return Err(CxfError::Validation).
    let diags = finalize_diags(diags, &conn_of_iri);
    if has_errors(&diags) || (opts.deny_warnings && !diags.is_empty()) {
        return Err(CxfError::Validation(diags));
    }
    Ok((
        graph,
        ValidationReport {
            model_iri: Some(top.id.clone()),
            diagnostics: diags,
        },
        PendingInterface {
            interface,
            originals: original_iris,
        },
    ))
}
