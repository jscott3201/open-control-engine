//! Step 9's handling of a connection with an inactive conditional end (CDL §7.7.4, issue #837).
//!
//! CDL §7.7.4: "Removing these instances also removes their connections between inputs and
//! outputs", as MLS §4.4.5 does for a disabled conditional component. Such an edge is dropped,
//! and the checks Modelica still applies stay (owner ruling of 2026-12-01, issue #837):
//!
//! - **The active end resolves.** It is held to what an end of a surviving edge is held to: a
//!   connector, a declared root boundary port, or a boundary port of a nested composite (which
//!   lowering erases). Anything else is `unresolved-reference`, once per endpoint, as on a
//!   surviving edge: inactivity never masks a dangling reference.
//! - **Direction and type agree** where both ends have them. The inactive end's direction is the
//!   one its declaration gives it ([`declared_dirs`]) and its type the one its node declares. A
//!   disagreement is `direction-mismatch` or `type-mismatch` naming the active end, once per
//!   distinct pair of ends. A port of a nested composite has no direction here, because its role
//!   depends on which side of its composite the peer sits: lowering orients those relations
//!   (`CompositeOrientation::inactive_relation_diagnostic`) before it erases the port. An
//!   inactive end whose declarations disagree has no direction either, and lowering refuses it
//!   wherever an authored edge names it (`refuse_undirected_inactive_ends`, issue #849).
//! - **What the edge fed is decided without it.** A block input it drove is left to single
//!   assignment; a root input it read does not count as read; and a declared root output it
//!   drove is marked, so that one with no surviving connection is refused
//!   ([`boundary_outputs`](super::boundary_outputs)).
//!
//! Every per-edge question is a field of an endpoint classified once
//! ([`connection_endpoints`](super::connection_endpoints)), and each finding is deduplicated by
//! interned id, so dropping an edge costs constant work beyond the interning Step 9 already does.

use std::collections::{HashMap, HashSet};

use crate::resolve::ResolverDiagnostics;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{Connector, Dir};

use crate::dto::{CxfDocument, Node};

use super::connection_endpoints::{EndpointId, EndpointTable};
use super::instance_interface::{contains_block_referents, is_derivation_shaped};
use super::local_name;
use super::specialize::Specialization;
use super::value_types::first_type;

/// The direction each inactive port's declaration gives it, `Out` for an end that drives: a port
/// a pruned node lists (`hasInput` is `In`, `hasOutput` is `Out`, and a pruned derivation-shaped
/// instance's listed member by its class's port names), and a conditional port of the `root`
/// itself (an input drives the model, an output is driven). `None` where two declarations
/// disagree.
///
/// A pruned node's ports face only peers outside it, because everything inside a pruned node is
/// pruned too, so a pruned composite's ports are read like a leaf's. A conditional port of an
/// active nested composite gets no entry: its role depends on which side of the composite its
/// peer sits. Only listed members are classified: an output the derivation would pad is never
/// marked inactive, so no edge can name it as an inactive end, and no identity is built for it.
pub(super) fn declared_dirs<'a>(
    doc: &'a CxfDocument,
    root: &str,
    specialization: &Specialization,
) -> HashMap<&'a str, Option<Dir>> {
    let contains_referents = contains_block_referents(doc);
    let mut dirs: HashMap<&'a str, Option<Dir>> = HashMap::new();
    let mut claim = |port: &'a str, dir: Dir| {
        if specialization.is_inactive(port) {
            dirs.entry(port)
                .and_modify(|claimed| {
                    if *claimed != Some(dir) {
                        *claimed = None;
                    }
                })
                .or_insert(Some(dir));
        }
    };
    for node in &doc.graph {
        let (inputs, outputs) = if node.id == root {
            (Dir::Out, Dir::In)
        } else if specialization.is_inactive(&node.id) {
            (Dir::In, Dir::Out)
        } else {
            continue;
        };
        for port in node.has_input.iter() {
            claim(port.id.as_str(), inputs);
        }
        for port in node.has_output.iter() {
            claim(port.id.as_str(), outputs);
        }
        if node.id != root && is_derivation_shaped(node, &contains_referents) {
            for (member, dir) in listed_port_members(node) {
                claim(member, dir);
            }
        }
    }
    dirs
}

/// A derivation-shaped node's listed members that its class names as ports, with their direction.
pub(super) fn listed_port_members(node: &Node) -> Vec<(&str, Dir)> {
    let Some(names) = first_type(node)
        .map(crate::bridge::class_path_of)
        .and_then(oce_blocks::port_names::port_names)
    else {
        return Vec::new();
    };
    node.has_instance
        .iter()
        .map(|member| member.id.as_str())
        .filter_map(|member| {
            let name = local_name(member);
            if names.inputs.contains(&name) {
                Some((member, Dir::In))
            } else if names.outputs.contains(&name) {
                Some((member, Dir::Out))
            } else {
                None
            }
        })
        .collect()
}

/// What dropping edges has recorded across one Step 9 pass.
#[derive(Default)]
pub(super) struct DroppedEdges {
    /// Pairs of ends whose direction and type were already compared.
    compared: HashSet<(EndpointId, EndpointId)>,
}

impl DroppedEdges {
    /// Drop the edge `source → target`, one of whose ends is inactive, after holding its active
    /// end to the module's checks. `missing` is Step 9's report-once set for dangling ends;
    /// `connectors` gives a connector end its type.
    pub(super) fn drop_edge(
        &mut self,
        table: &mut EndpointTable<'_>,
        (source, target): (EndpointId, EndpointId),
        connectors: &[Connector],
        missing: &mut HashSet<EndpointId>,
        diags: &mut ResolverDiagnostics,
    ) {
        let (active, inactive, active_is_source) =
            match (table.get(source).inactive, table.get(target).inactive) {
                (true, true) => return,
                (true, false) => (target, source, false),
                (false, _) => (source, target, true),
            };
        let end = table.get(active);
        if !(end.boundary_in || end.boundary_out || end.connector.is_some() || end.erased) {
            if missing.insert(active) {
                let message = if active_is_source {
                    "connection source not found"
                } else {
                    "connection target not found"
                };
                diags.push(
                    Diagnostic::error(DiagCode::UnresolvedReference, message)
                        .with_subject(table.subject(active)),
                );
            }
            return;
        }
        // A root output is driven by anything but a port known to be driven itself.
        if end.boundary_out && table.get(inactive).declared_dir != Some(Dir::In) {
            table.mark_lost_driver(active);
        }
        if !self.compared.insert((active, inactive)) {
            return;
        }
        let (end, other) = (table.get(active), table.get(inactive));
        let end_dir = if end.boundary_in {
            Some(Dir::Out)
        } else if end.boundary_out {
            Some(Dir::In)
        } else {
            end.dir
        };
        if end_dir.is_some() && end_dir == other.declared_dir {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::DirectionMismatch,
                    "connection to an inactive conditional node is not output→input",
                )
                .with_subject(table.subject(active))
            });
            return;
        }
        let end_type = if end.boundary_in || end.boundary_out {
            end.boundary_type
        } else if let Some(connector) = end.connector {
            Some(connectors[connector.0 as usize].value_type)
        } else {
            // An erased nested boundary port: the type its node declares.
            end.declared_type
        };
        if let (Some(end_type), Some(other_type)) = (end_type, other.declared_type)
            && end_type != other_type
        {
            // Name the driving end first, as every other type refusal does.
            let (from, to) = if end_dir == Some(Dir::In) || other.declared_dir == Some(Dir::Out) {
                (other_type, end_type)
            } else {
                (end_type, other_type)
            };
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::TypeMismatch,
                    format!("connected types differ: {from:?} → {to:?}"),
                )
                .with_subject(table.subject(active))
            });
        }
    }
}

#[cfg(test)]
#[path = "inactive_edges_tests.rs"]
mod tests;
