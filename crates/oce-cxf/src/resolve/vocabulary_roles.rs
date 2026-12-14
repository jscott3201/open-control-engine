//! Check authored listings before specialization can hide a disabled port. Accumulate
//! constraints by graph position after resolving direction within each owner.
//! Repeated references never rescan the target's type or duplicate its diagnostic.

use std::collections::HashMap;

use oce_diag::{DiagCode, Diagnostic, quoted_identifier};

use super::instance_interface::{
    block_carriers, catalog_entry, contains_block_referents, is_derivation_shaped,
    member_domain_violation,
};
use super::{CxfDocument, Node, ResolverDiagnostics, bridge, first_type, local_name};
use crate::expand::{Role, node_role};

#[derive(Clone, Copy, Default)]
struct Listings {
    block: bool,
    binding: bool,
    dual: bool,
    input: bool,
    output: bool,
}

impl Listings {
    fn mismatch(self, role: Role) -> Option<&'static str> {
        // Each single-direction claim stands independently, even alongside a
        // dual listing on another owner. Report at most one mismatch per target.
        if self.input && !matches!(role, Role::Input | Role::Connector) {
            return Some("an input connector");
        }
        if self.output && !matches!(role, Role::Output | Role::Connector) {
            return Some("an output connector");
        }
        if self.dual && !matches!(role, Role::Input | Role::Output | Role::Connector) {
            return Some("a connector");
        }
        if self.binding && role != Role::Binding {
            return Some("a parameter or constant");
        }
        if self.block && role != Role::Block {
            return Some("a block");
        }
        None
    }
}

/// Read only the expanded, uniquely indexed graph. No type is required here, and
/// multi-type declarations and instance cardinality keep their existing reader.
pub(super) fn check(
    doc: &CxfDocument,
    index: &HashMap<&str, (usize, &Node)>,
    diags: &mut ResolverDiagnostics,
) {
    let mut listings = vec![Listings::default(); doc.graph.len()];
    let contained = contains_block_referents(doc);
    let carriers = block_carriers(doc);
    // Reset only touched slots between owners, never the whole graph. Repeating
    // a port on the same side cannot turn it into a dual listing.
    let mut directions = vec![(false, false); doc.graph.len()];
    let mut touched = Vec::new();
    for (position, node) in doc.graph.iter().enumerate() {
        if !node.contains_block.is_empty()
            || !node.has_input.is_empty()
            || !node.has_output.is_empty()
            || !node.has_parameter.is_empty()
            || !node.has_constant.is_empty()
        {
            listings[position].block = true;
        }
        for child in node.contains_block.iter() {
            if let Some(&(i, _)) = index.get(child.id.as_str()) {
                listings[i].block = true;
            }
        }
        for binding in node.has_parameter.iter().chain(node.has_constant.iter()) {
            if let Some(&(i, _)) = index.get(binding.id.as_str()) {
                listings[i].binding = true;
            }
        }
        for (ports, input) in [(&node.has_input, true), (&node.has_output, false)] {
            for port in ports.iter() {
                let Some(&(i, _)) = index.get(port.id.as_str()) else {
                    continue;
                };
                let (seen_in, seen_out) = &mut directions[i];
                if !*seen_in && !*seen_out {
                    touched.push(i);
                }
                *seen_in |= input;
                *seen_out |= !input;
            }
        }
        for i in touched.drain(..) {
            let (input, output) = std::mem::take(&mut directions[i]);
            listings[i].dual |= input && output;
            listings[i].input |= input && !output;
            listings[i].output |= output && !input;
        }

        // hasInstance is heterogeneous. Only a derived interface assigns roles by
        // signature. Ignore unclassified members here; R19 owns their diagnostics.
        if !is_derivation_shaped(node, &contained) {
            continue;
        }
        let Some(class) = first_type(node).map(bridge::class_path_of) else {
            continue;
        };
        let Some(names) = oce_blocks::port_names::port_names(class) else {
            continue;
        };
        let Some(entry) = catalog_entry(class) else {
            continue;
        };
        for member in node.has_instance.iter() {
            let Some(&(i, _)) = index.get(member.id.as_str()) else {
                continue;
            };
            if member_domain_violation(&node.id, &member.id, &contained, &carriers).is_some() {
                continue;
            }
            let name = local_name(&member.id);
            if names.inputs.contains(&name) {
                listings[i].input = true;
            } else if names.outputs.contains(&name) {
                listings[i].output = true;
            } else if entry.param_defaults.iter().any(|param| param.name == name) {
                listings[i].binding = true;
            }
        }
    }
    for (node, listed) in doc.graph.iter().zip(listings) {
        if let Some([token]) = node.r#type.as_ref().map(|types| types.as_slice())
            && let Some(role) = node_role(token)
            && let Some(expected) = listed.mismatch(role)
        {
            diags.raise_on(&node.id, || {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!("@type `{}` must name {expected}", quoted_identifier(token)),
                )
            });
        }
    }
}
