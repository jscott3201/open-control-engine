//! Materialization and interface checks for authored top-composite boundary outputs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{Attrs, BoundaryOutput, ConnectorId, NoAttrs, ValueType};

use crate::dto::{CxfDocument, Node};
use crate::node_map::NodeMap;
use crate::resolve::ResolverDiagnostics;

use super::attrs::connector_attrs;
use super::connections::OutputDriver;

/// Materialize outputs in their boundary nodes' source-document positions, parsing each declared
/// node's §7.4.1 attributes through the same path instance-port connectors use. `boundary_types`
/// is Step 9's derived boundary-type map; its outer lookup cannot miss here, because `sources`
/// keys are a subset of `boundary_out` and `derive_boundary_types` keys every graph node in it.
pub(super) fn materialize(
    doc: &CxfDocument,
    sources: &HashMap<String, ConnectorId>,
    boundary_types: &HashMap<&str, Option<ValueType>>,
    diags: &mut ResolverDiagnostics,
) -> Vec<BoundaryOutput> {
    doc.graph
        .iter()
        .filter_map(|node| {
            sources
                .get(node.id.as_str())
                .copied()
                .map(|source| BoundaryOutput {
                    iri: Arc::from(node.id.as_str()),
                    source,
                    attrs: declared_attrs(node, boundary_types, diags),
                })
        })
        .collect()
}

/// The declared node's parsed §7.4.1 attributes, tagged by its derived boundary type. The
/// `None` arm EXECUTES for a declared output whose type failed to derive — `materialize` runs
/// before the Step-12 gate — but its result is WITHHELD: `try_derive_value_type` pushed an
/// Error for every failure, so Step 12 returns `Err` and no graph carries the placeholder.
/// Never invent a type tag here: on a surviving graph the tag must match the driver's type.
fn declared_attrs(
    node: &Node,
    boundary_types: &HashMap<&str, Option<ValueType>>,
    diags: &mut ResolverDiagnostics,
) -> Attrs {
    match boundary_types.get(node.id.as_str()).copied().flatten() {
        Some(vt) => connector_attrs(node, vt, diags),
        None => Attrs::Boolean(NoAttrs),
    }
}

/// The declared outputs and connections the declared-interface checks read.
pub(super) struct DeclaredOutputs<'s, 'a> {
    /// The top composite's active declared boundary inputs.
    pub(super) boundary_in: &'s HashSet<&'a str>,
    /// The top composite's active declared boundary outputs.
    pub(super) boundary_out: &'s HashSet<&'a str>,
    /// Instance-port connector ids by IRI.
    pub(super) conn_of_iri: &'s HashMap<&'a str, ConnectorId>,
    /// The lowered `@graph` index.
    pub(super) by_id: &'s NodeMap<'a>,
    /// Step 9's distinct drivers per declared output.
    pub(super) drivers: &'s HashMap<String, HashSet<OutputDriver>>,
    /// The declared outputs whose every connection Step 9 dropped for an inactive end.
    pub(super) only_dropped: &'s HashSet<&'a str>,
}

/// Run the four declared-interface checks in one pass over the top composite's `hasOutput`
/// contract: refuse shadowed identities, refuse multiply driven outputs, refuse outputs whose
/// every driver was dropped with an inactive conditional node, and warn for undriven
/// declarations.
pub(super) fn check_declared_interface(
    top: &Node,
    outputs: &DeclaredOutputs<'_, '_>,
    diags: &mut ResolverDiagnostics,
) {
    let mut refused = refuse_shadowed(
        top,
        outputs.boundary_in,
        outputs.boundary_out,
        outputs.conn_of_iri,
        diags,
    );
    refuse_multiply_driven(outputs.drivers, diags);
    refuse_only_dropped(top, outputs, &mut refused, diags);
    warn_undriven(
        top,
        outputs.boundary_out,
        outputs.by_id,
        outputs.drivers,
        &refused,
        diags,
    );
}

/// Refuse every declared boundary output whose node exists and whose only connections were
/// dropped for an inactive conditional end (CDL §7.7.4; owner ruling of 2026-12-01, issue #837).
/// CDL §7.7.4 assumes the block upstream of an output is present, so removing every one leaves
/// an active output with no value: refused with the output as subject, where an output that no
/// connection names at all only warns ([`warn_undriven`]). One surviving driver is enough to
/// load. A shadowed output keeps its own refusal; the refused IRIs join `refused` so the
/// undriven warning skips them. In `hasOutput` order, once per IRI.
fn refuse_only_dropped<'doc>(
    top: &'doc Node,
    outputs: &DeclaredOutputs<'_, '_>,
    refused: &mut HashSet<&'doc str>,
    diags: &mut ResolverDiagnostics,
) {
    for iri in top.has_output.iter().map(|r| r.id.as_str()) {
        if outputs.only_dropped.contains(iri)
            && outputs.boundary_out.contains(iri)
            && outputs.by_id.contains_key(iri)
            && refused.insert(iri)
        {
            diags.push(
                Diagnostic::error(
                    DiagCode::InactiveConditionalNode,
                    "declared boundary output is driven only by inactive conditional nodes",
                )
                .with_subject(iri.to_owned()),
            );
        }
    }
}

/// Refuse every declared boundary output whose IRI is also an existing connector identity.
///
/// Such a name would answer as two different points: the connector's own slot on the
/// connector-path surfaces and a different driver through the declared-output alias — and in the
/// hasInput∩hasOutput form the "declared output" is also an input determinant, breaking
/// the output-only alias contract by construction. The refusal is the identity-level analogue of
/// the `SingleAssignment` value-level refusal. Checked in `hasOutput` array order; the returned
/// set lets [`refuse_only_dropped`] and [`warn_undriven`] skip refused IRIs — the refusal owns
/// the class.
fn refuse_shadowed<'doc>(
    top: &'doc Node,
    boundary_in: &HashSet<&str>,
    boundary_out: &HashSet<&str>,
    conn_of_iri: &HashMap<&str, ConnectorId>,
    diags: &mut ResolverDiagnostics,
) -> HashSet<&'doc str> {
    let mut shadowed: HashSet<&str> = HashSet::new();
    for iri in top
        .has_output
        .iter()
        .map(|r| r.id.as_str())
        .filter(|iri| boundary_out.contains(iri))
    {
        let message = if boundary_in.contains(iri) {
            "boundary output IRI is also a boundary input"
        } else if conn_of_iri.contains_key(iri) {
            "boundary output shadows an instance port connector"
        } else {
            continue;
        };
        if shadowed.insert(iri) {
            diags.push(
                Diagnostic::error(DiagCode::BoundaryOutputShadowsConnector, message)
                    .with_subject(iri.to_owned()),
            );
        }
    }
    shadowed
}

/// Refuse every boundary output with more than one distinct driver (§7.10 single assignment):
/// post-specialization multiplicity means two surviving values claim one declared name.
fn refuse_multiply_driven(
    drivers: &HashMap<String, HashSet<OutputDriver>>,
    diags: &mut ResolverDiagnostics,
) {
    // Emit in output-IRI order rather than hash order. `finalize_diags` re-sorts the resolver's
    // diagnostics before they leave the crate; sorting here keeps the push order canonical too.
    let mut multiply_driven: Vec<(&String, usize)> = drivers
        .iter()
        .map(|(output, distinct)| (output, distinct.len()))
        .filter(|&(_, count)| count > 1)
        .collect();
    multiply_driven.sort_unstable();
    for (output, count) in multiply_driven {
        diags.push(
            Diagnostic::error(
                DiagCode::SingleAssignment,
                format!("boundary output is multiply driven (distinct drivers {count})"),
            )
            .with_subject(output.clone()),
        );
    }
}

/// Warn for every declared boundary output whose node exists but that nothing drives.
///
/// Such a declaration previously imported with zero diagnostics and vanished from re-export.
/// Advisory only: no CDL sentence requires a top composite's declared output to be internally
/// driven, and refusal would be an acceptance change. The undriven output enters neither
/// `boundary_outputs` nor any point surface, so this warning is its only representation. A
/// missing node already carries its `UnresolvedReference` error, and a shadowed IRI or one whose
/// every driver was dropped its refusal — neither warns again here.
fn warn_undriven(
    top: &Node,
    boundary_out: &HashSet<&str>,
    by_id: &NodeMap<'_>,
    drivers: &HashMap<String, HashSet<OutputDriver>>,
    refused: &HashSet<&str>,
    diags: &mut ResolverDiagnostics,
) {
    let mut seen: HashSet<&str> = HashSet::new();
    for iri in top.has_output.iter().map(|r| r.id.as_str()) {
        if boundary_out.contains(iri)
            && by_id.contains_key(iri)
            && !drivers.contains_key(iri)
            && !refused.contains(iri)
            && seen.insert(iri)
        {
            diags.push(
                Diagnostic::warning(
                    DiagCode::UndrivenBoundaryOutput,
                    "declared boundary output has no internal driver",
                )
                .with_subject(iri.to_owned()),
            );
        }
    }
}

#[cfg(test)]
#[path = "boundary_outputs_tests.rs"]
mod tests;
