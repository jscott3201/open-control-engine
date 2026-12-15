//! Exact executable-boundary metadata, separate from the lossy resolved-model point projection.

use std::collections::{HashMap, HashSet};

use oce_model::{Attrs, ConnectorId, ModelGraph, Value, ValueType, enum_descriptor};

use crate::io::{connector_path, shared_path_address};

/// Owned definition of one required executable boundary input for complete-frame construction.
///
/// Entries are returned in canonical UTF-8 path order by `Engine::input_definitions`. Bounds
/// reflect explicit ends shared by all peers, including direct outputs. Integer defaults
/// use the corresponding CDL i32 limit only for a missing end, never narrowing an explicit
/// bound. Integer bounds remain exact. Enum bounds are inclusive legal ordinals
/// with the exact class identity. Boolean/String have no bounds. No implicit input defaults exist.
///
/// This is editable host-owned metadata, not a validation authority or reusable model reference.
/// Retain values if useful, but refresh the definition after successful load/reconfiguration.
/// Cloning allocates its path and shares any immutable `Value::String` storage. No persistence handles,
/// generation tokens or connector indices are exposed. Reading/cloning has no engine side effects.
///
/// ```compile_fail,E0639
/// use oce_api::InputDefinition;
/// fn rebuild(row: InputDefinition) { let _ = InputDefinition { ..row }; }
/// ```
///
/// ```
/// use oce_api::InputDefinition;
/// fn inspect(row: InputDefinition) { let InputDefinition { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct InputDefinition {
    /// Expanded canonical authored identity. No compact-IRI expansion occurs at submission time.
    pub path: String,
    /// Exact native type, including enum class; no projection-carrier coercion.
    pub value_type: ValueType,
    /// Inclusive lower bound in computation units, or absent. The non-finite policy applies separately.
    pub min: Option<Value>,
    /// Inclusive upper bound in computation units, or absent. The non-finite policy applies separately.
    pub max: Option<Value>,
}

impl InputDefinition {
    /// Describe a host input using its exact path, native type and optional inclusive bounds.
    /// Stores the supplied metadata unchanged; does not resolve paths, coerce values or validate a frame.
    ///
    /// ```
    /// use oce_api::{InputDefinition, Value, ValueType};
    ///
    /// let input = InputDefinition::new("ahu:stage", ValueType::Integer, Some(Value::Integer(1)), None);
    /// assert_eq!(input.path, "ahu:stage");
    /// assert_eq!(input.value_type, ValueType::Integer);
    /// assert!(matches!(input.min, Some(Value::Integer(1))));
    /// assert!(input.max.is_none());
    /// ```
    #[must_use]
    pub fn new(
        path: impl Into<String>,
        value_type: ValueType,
        min: Option<Value>,
        max: Option<Value>,
    ) -> Self {
        Self {
            path: path.into(),
            value_type,
            min,
            max,
        }
    }

    /// Test helper. Called only after exact type checking, including enum class: the core frame driver's
    /// domain rule ([`oce_graph::frame::accepts_domain`]) over this definition's bounds.
    #[cfg(test)]
    pub(crate) fn accepts_domain(&self, value: &Value) -> bool {
        oce_graph::frame::accepts_domain(value, self.min.as_ref(), self.max.as_ref())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct InputBinding {
    pub(crate) targets: Vec<ConnectorId>,
    pub(crate) value_type: ValueType,
    pub(crate) boundary_index: Option<usize>,
}

pub(crate) fn build_inputs(
    model: &ModelGraph,
) -> (HashMap<String, InputBinding>, Vec<InputDefinition>) {
    let external: HashSet<_> = model.external_inputs.iter().copied().collect();
    // Each path's binding, in first-seen order, found by its text, or first by the address of a
    // connector's shared path allocation: every input a boundary input drives holds the boundary's
    // IRI as one allocation, so its fan-out builds and hashes the path once rather than once an
    // input (issue #811). Equal addresses spell equal paths, so the answer is the text lookup's.
    let mut entries: Vec<(String, InputBinding)> = Vec::new();
    let mut position_of: HashMap<String, usize> = HashMap::new();
    let mut position_of_allocation = HashMap::new();
    let mut boundary_positions = Vec::new();
    for connector in model
        .connectors
        .iter()
        .filter(|c| c.dir == oce_model::Dir::In)
    {
        let address = shared_path_address(connector);
        let known = address.and_then(|address| position_of_allocation.get(&address).copied());
        let at = known.unwrap_or_else(|| {
            let path = connector_path(connector.iri.as_deref(), connector.id);
            *position_of.entry(path.clone()).or_insert_with(|| {
                entries.push((
                    path,
                    InputBinding {
                        targets: Vec::new(),
                        value_type: connector.value_type,
                        boundary_index: None,
                    },
                ));
                entries.len() - 1
            })
        });
        if let Some(address) = address {
            position_of_allocation.entry(address).or_insert(at);
        }
        let binding = &mut entries[at].1;
        binding.targets.push(connector.id);
        if external.contains(&connector.id) && binding.boundary_index.is_none() {
            binding.boundary_index = Some(0);
            boundary_positions.push(at);
        }
    }
    drop(position_of);
    // Distinct paths, so the order is total.
    boundary_positions.sort_unstable_by(|left, right| entries[*left].0.cmp(&entries[*right].0));
    let paths: Vec<String> = boundary_positions
        .iter()
        .map(|at| entries[*at].0.clone())
        .collect();
    let mut bindings: HashMap<String, InputBinding> = entries.into_iter().collect();
    let declarations: HashMap<_, _> = model
        .boundary_inputs
        .iter()
        .map(|d| (d.iri.as_ref(), &d.attrs))
        .collect();
    let definitions = paths
        .into_iter()
        .enumerate()
        .map(|(index, path)| {
            let binding = bindings
                .get_mut(&path)
                .expect("input path came from bindings");
            binding.boundary_index = Some(index);
            let mut definition = InputDefinition::new(path, binding.value_type, None, None);
            for target in &binding.targets {
                add_bounds(&mut definition, &model.connectors[target.0 as usize].attrs);
            }
            if let Some(attrs) = declarations.get(definition.path.as_str()) {
                add_bounds(&mut definition, attrs);
            }
            if definition.value_type == ValueType::Integer {
                let defaults = oce_model::IntAttrs::default();
                definition.min.get_or_insert(Value::Integer(defaults.min()));
                definition.max.get_or_insert(Value::Integer(defaults.max()));
            }
            if let ValueType::Enum(class) = definition.value_type {
                definition.min = Some(Value::Enum { class, ordinal: 1 });
                definition.max = Some(Value::Enum {
                    class,
                    ordinal: enum_descriptor(class).map_or(0, |d| d.members.len() as u32),
                });
            }
            definition
        })
        .collect();
    (bindings, definitions)
}

fn add_bounds(definition: &mut InputDefinition, attrs: &Attrs) {
    match attrs {
        Attrs::Real(attrs) => {
            if let Some(min) = attrs.min {
                let old = definition.min.as_ref().and_then(|v| v.as_real().ok());
                definition.min = Some(Value::Real(
                    old.map_or(min, |old| intersect_real(old, min, true)),
                ));
            }
            if let Some(max) = attrs.max {
                let old = definition.max.as_ref().and_then(|v| v.as_real().ok());
                definition.max = Some(Value::Real(
                    old.map_or(max, |old| intersect_real(old, max, false)),
                ));
            }
        }
        Attrs::Integer(attrs) => {
            let old_min = definition.min.as_ref().and_then(|v| v.as_integer().ok());
            let old_max = definition.max.as_ref().and_then(|v| v.as_integer().ok());
            if let Some(min) = attrs.min {
                definition.min = Some(Value::Integer(old_min.map_or(min, |old| old.max(min))));
            }
            if let Some(max) = attrs.max {
                definition.max = Some(Value::Integer(old_max.map_or(max, |old| old.min(max))));
            }
        }
        Attrs::Boolean(_) | Attrs::String(_) | Attrs::Enum(_) => {}
    }
}

fn intersect_real(old: f64, new: f64, lower: bool) -> f64 {
    // Unlike f64::min/max, never erase an unsatisfiable comparison with a NaN bound.
    // Total ordering makes equal-zero bound bits independent of target traversal order.
    if old.is_nan() || new.is_nan() {
        f64::NAN
    } else if old.total_cmp(&new).is_gt() == lower {
        old
    } else {
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oce_model::RealAttrs;

    #[test]
    fn intersected_bounds_cannot_discard_nan_or_accept_an_empty_domain() {
        for reverse in [false, true] {
            let mut definition = InputDefinition::new("u", ValueType::Real, None, None);
            let mut bounds = [f64::NAN, 1.0];
            if reverse {
                bounds.reverse();
            }
            for min in bounds {
                add_bounds(
                    &mut definition,
                    &Attrs::Real(RealAttrs {
                        min: Some(min),
                        ..RealAttrs::default()
                    }),
                );
            }
            assert!(!definition.accepts_domain(&Value::Real(2.0)));
        }
        let definition = InputDefinition::new(
            "u",
            ValueType::Real,
            Some(Value::Real(2.0)),
            Some(Value::Real(1.0)),
        );
        for value in [1.0, 1.5, 2.0, f64::NAN] {
            assert!(!definition.accepts_domain(&Value::Real(value)));
        }
    }
}
