//! Check authored listings before specialization can hide a disabled port. Accumulate
//! categories by graph position, not per owner: repeated references cost one lookup
//! each, never another scan of the target's type or another copy of its diagnostic.

use std::collections::HashMap;

use oce_diag::{DiagCode, Diagnostic, quoted_identifier};

use super::instance_interface::{catalog_entry, contains_block_referents, is_derivation_shaped};
use super::{CxfDocument, Node, ResolverDiagnostics, bridge, first_type, local_name};
use crate::expand::{Role, node_role};

#[derive(Clone, Copy, Default)]
struct Listings {
    block: bool,
    binding: bool,
    input: bool,
    output: bool,
}

impl Listings {
    fn mismatch(self, role: Role) -> Option<&'static str> {
        // A dual listing says connector, but does not decide direction. Composite
        // orientation and ownership still judge the resulting wiring.
        match (self.input, self.output) {
            (true, true) if !matches!(role, Role::Input | Role::Output | Role::Connector) => {
                return Some("a connector");
            }
            (true, false) if !matches!(role, Role::Input | Role::Connector) => {
                return Some("an input connector");
            }
            (false, true) if !matches!(role, Role::Output | Role::Connector) => {
                return Some("an output connector");
            }
            _ => {}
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
        for port in node.has_input.iter() {
            if let Some(&(i, _)) = index.get(port.id.as_str()) {
                listings[i].input = true;
            }
        }
        for port in node.has_output.iter() {
            if let Some(&(i, _)) = index.get(port.id.as_str()) {
                listings[i].output = true;
            }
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
