//! Capture active source identities before lowering replaces target names. Bind
//! the surviving roles only after pass-through connectors have been allocated.
use super::{CxfDocument, CxfError, Node};
use crate::engineering;
use crate::semantic::{invalid, read};
use oce_model::{
    Dir, ModelGraph, ValueType,
    interface::{Declaration, Endpoint, Interface},
};
use oce_semantics::engineering::{Fault, IoBudget, IoError, PROPERTY as IO};
use oce_semantics::records::{PROPERTY, RecordBudget};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(super) fn capture(
    doc: &CxfDocument,
    top: &Node,
    inputs: &HashSet<&str>,
    types: &HashMap<&str, Option<ValueType>>,
) -> Result<Interface, CxfError> {
    let mut candidates: Vec<_> = doc
        .graph
        .iter()
        .filter(|n| {
            types.contains_key(n.id.as_str())
                || n.other.contains_key(PROPERTY)
                || n.other.contains_key(IO)
        })
        .collect();
    candidates.sort_by_key(|n| (!inputs.contains(n.id.as_str()), &n.id));
    let mut budget = RecordBudget::default();
    let mut io_budget = IoBudget::default();
    let root_io = top
        .other
        .get(IO)
        .map(|v| {
            io_budget
                .decode_root(&engineering::text(&top.id, v)?)
                .map_err(|e| engineering::invalid(&top.id, e))
        })
        .transpose()?;
    let mut declarations = Vec::new();
    let mut counts = HashMap::new();
    for r in top.has_input.iter().chain(top.has_output.iter()) {
        *counts.entry(r.id.as_str()).or_insert(0usize) += 1;
    }
    for n in candidates {
        let id = n.id.as_str();
        let ty = types.get(id).copied().flatten();
        let direction = if inputs.contains(id) {
            Dir::In
        } else {
            Dir::Out
        };
        let scalar = ty.is_some()
            && counts.get(id) == Some(&1)
            && n.is_array != Some(true)
            && n.size_dims.is_none()
            && n.n_dims.is_none_or(|d| d == 0);
        let io = if let Some(v) = n.other.get(IO)
            && id != top.id
        {
            if !scalar {
                return Err(engineering::invalid(
                    id,
                    IoError {
                        kind: Fault::Placement,
                        field: "scalar root port",
                    },
                ));
            }
            Some(
                io_budget
                    .decode_port(&engineering::text(id, v)?, direction)
                    .map_err(|e| engineering::invalid(id, e))?,
            )
        } else {
            None
        };
        let (records, projection) = if let Some(value) = n.other.get(PROPERTY) {
            if !scalar {
                return Err(invalid(
                    id,
                    "placement: expected one surviving scalar root port",
                ));
            }
            read(id, value, &mut budget)?
        } else {
            Default::default()
        };
        if let Some(value_type) = ty {
            declarations.push(Declaration {
                direction,
                io,
                iri: id.into(),
                value_type,
                links: Vec::new(),
                records,
                projection,
            });
        }
    }
    Ok(Interface {
        io: root_io,
        root: top.id.as_str().into(),
        declarations,
        endpoints: Vec::new(),
    })
}

pub(super) fn link(interface: &mut Interface, g: &ModelGraph, originals: &[Option<Arc<str>>]) {
    // Build the index after dropping the resolver's temporary arenas. Both the
    // signature order and the original names were frozen before elision.
    interface.endpoints.resize(originals.len(), None);
    for b in &g.blocks {
        let Some(owner) = &b.instance_iri else {
            continue;
        };
        for (direction, ports) in [(Dir::In, &b.inputs), (Dir::Out, &b.outputs)] {
            for (port, id) in ports.iter().enumerate() {
                let index = id.0 as usize;
                if let Some(Some(iri)) = originals.get(index) {
                    interface.endpoints[index] = Some(Endpoint {
                        iri: iri.clone(),
                        owner: owner.clone(),
                        direction,
                        port,
                    });
                }
            }
        }
    }
    // The endpoint table interns the subject once. Group by allocation before
    // touching its bytes: a long input name may drive thousands of short ports.
    let mut groups = HashMap::new();
    for &id in &g.external_inputs {
        if let Some(iri) = &g.connectors[id.0 as usize].iri {
            groups
                .entry(Arc::as_ptr(iri))
                .or_insert_with(|| (iri, Vec::new()))
                .1
                .push(id);
        }
    }
    let mut links = HashMap::new();
    for (iri, ids) in groups.into_values() {
        links
            .entry((false, iri))
            .or_insert_with(Vec::new)
            .extend(ids);
    }
    for b in &g.boundary_outputs {
        links.entry((true, &b.iri)).or_default().push(b.source);
    }
    for c in &g.connectors[interface.endpoints.len()..] {
        if c.dir == Dir::Out
            && let Some(iri) = &c.iri
        {
            links.entry((true, iri)).or_default().push(c.id);
        }
    }
    for d in &mut interface.declarations {
        d.links = links
            .remove(&(d.direction == Dir::Out, &d.iri))
            .unwrap_or_default();
        d.links.sort_by_key(|id| {
            let i = id.0 as usize;
            interface
                .endpoints
                .get(i)
                .and_then(Option::as_ref)
                .map(|e| &e.iri)
                .or_else(|| g.connectors.get(i + 1).and_then(|c| c.iri.as_ref()))
        });
    }
}
