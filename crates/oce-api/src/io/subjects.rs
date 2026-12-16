//! Cold exact-key roles. Join the executable tables rather than guessing from
//! direction, declaration presence or semantic evidence.
use super::{ConnectorId, InputDefinition, IoInventory, ModelGraph};
use crate::semantic::{Declaration, Dir, Interface};
use oce_model::{Attrs, Value, ValueType};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub use oce_model::resolved_model::SignalDomain;

fn admission(input: &InputDefinition) -> Option<SignalDomain> {
    match (&input.value_type, &input.min, &input.max) {
        (ValueType::Integer, Some(Value::Integer(min)), Some(Value::Integer(max))) => {
            Some(SignalDomain::Integer {
                min: *min,
                max: *max,
            })
        }
        (ValueType::Real, min, max) => {
            let bits = |v: &Option<Value>| {
                if let Some(Value::Real(x)) = v {
                    Some(x.to_bits())
                } else {
                    None
                }
            };
            Some(SignalDomain::Real {
                min: bits(min),
                max: bits(max),
            })
        }
        (
            ValueType::Enum(class),
            Some(Value::Enum {
                class: lo,
                ordinal: 1,
            }),
            Some(Value::Enum { class: hi, ordinal }),
        ) if lo == class && hi == class => Some(SignalDomain::Enumeration {
            class: *class,
            last: *ordinal as usize,
        }),
        (ValueType::Boolean, _, _) => Some(SignalDomain::Boolean),
        _ => None,
    }
}

/// Roles attached to a single spelling. A direct wire output has both a
/// connector and a receipt; an elided output has a driver and a receipt.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct KeyRoles {
    /// A surviving non-String connector has this key.
    pub connector: bool,
    /// Direction of the actual connector, absent on elided aliases.
    pub direction: Option<Dir>,
    /// This exact key names an internal output with no boundary receipt.
    pub diagnostic_output: bool,
    /// Required on every complete frame, irrespective of listing.
    pub required: bool,
    /// A named boundary receipt uses this key.
    pub receipt: bool,
    /// Distinct diagnostic driver IRI for an output alias only.
    pub driver: Option<Arc<str>>,
    /// Effective signal domain, absent for metadata-only subjects.
    pub domain: Option<SignalDomain>,
    /// Source declaration, when present, indexed in the captured interface.
    declaration: Option<usize>,
}

/// One declaration with source-local requests and executable roles.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct DeclarationView<'a> {
    /// Original expanded identity, links and ordered evidence.
    pub source: &'a Declaration,
    /// Exact-key roles for this edition.
    pub roles: &'a KeyRoles,
    /// Selected by the root request and executable.
    pub listed: bool,
}

#[derive(Debug, Default)]
pub(super) struct Subjects {
    source: Option<Arc<Interface>>,
    keys: BTreeMap<Arc<str>, KeyRoles>,
}

impl Subjects {
    pub(super) fn build(
        model: &ModelGraph,
        inputs: &[InputDefinition],
        outputs: &[(String, ConnectorId)],
        diagnostics: &HashMap<String, ConnectorId>,
        aliases: &HashMap<String, ConnectorId>,
    ) -> Arc<Self> {
        let mut keys = BTreeMap::<Arc<str>, KeyRoles>::new();
        let mut seen = std::collections::HashSet::new();
        for c in &model.connectors {
            let Some(iri) = &c.iri else { continue };
            if c.value_type == ValueType::String
                || !seen.insert((Arc::as_ptr(iri), c.dir == Dir::Out))
            {
                continue;
            }
            let role = keys.entry(iri.clone()).or_default();
            role.connector = true;
            role.direction = Some(c.dir);
            role.diagnostic_output = c.dir == Dir::Out;
            role.domain = SignalDomain::effective(c.value_type, &c.attrs);
        }
        for input in inputs {
            if let Some(role) = keys.get_mut(input.path.as_str()) {
                role.required = true;
                role.domain = admission(input);
            }
        }
        if let Some(source) = &model.interface {
            for (i, d) in source.declarations.iter().enumerate() {
                keys.entry(d.iri.clone()).or_default().declaration = Some(i);
            }
        }
        for (key, id) in outputs {
            if !diagnostics.contains_key(key) && !aliases.contains_key(key) {
                continue;
            }
            let Some(c) = model.connectors.get(id.0 as usize) else {
                continue;
            };
            let Some(role) = keys.get_mut(key.as_str()) else {
                continue;
            };
            role.receipt = true;
            role.diagnostic_output = false;
            if aliases.contains_key(key) {
                role.driver = c.iri.clone();
                role.domain = SignalDomain::effective(c.value_type, &c.attrs);
            }
        }
        for e in model.signals.iter().flatten().filter(|e| e.root.is_some()) {
            if let Some(a) = &e.erased
                && let Some(role) = keys.get_mut(&e.iri)
                && role.domain.is_none()
                && let Some(d) = role
                    .declaration
                    .and_then(|i| model.interface.as_ref()?.declarations.get(i))
            {
                role.domain = SignalDomain::effective(d.value_type, a);
            }
        }
        // Unlinked declarations need not carry any attribute row. Only after
        // admission, driver and erased facts have had precedence, supply the
        // native defaults. Strings have no signal domain.
        if let Some(source) = &model.interface {
            for role in keys.values_mut().filter(|role| role.domain.is_none()) {
                if let Some(i) = role.declaration {
                    let ty = source.declarations[i].value_type;
                    role.domain = SignalDomain::effective(ty, &Attrs::default_for(ty));
                }
            }
        }
        Arc::new(Self {
            source: model.interface.clone(),
            keys,
        })
    }
}

impl IoInventory {
    /// Every required binding with the same exact domains as frame admission.
    #[must_use]
    pub fn required_inputs(&self) -> &[InputDefinition] {
        &self.frame_definitions
    }

    /// All known exact keys, including internal diagnostics and unused declarations.
    pub fn keys(&self) -> impl Iterator<Item = (&str, &KeyRoles)> {
        self.subjects.keys.iter().map(|(k, v)| (k.as_ref(), v))
    }

    /// Lookup by expanded key without granting observation rights.
    #[must_use]
    pub fn roles(&self, key: &str) -> Option<&KeyRoles> {
        self.subjects.keys.get(key)
    }

    /// Explicit root switch, preserving omission separately from false.
    #[must_use]
    pub fn list_request(&self) -> Option<bool> {
        self.subjects
            .source
            .as_ref()?
            .io
            .as_ref()?
            .generate_pointlist
    }

    /// Root declarations in expanded IRI order, including those without executable keys.
    pub fn declarations(&self) -> impl Iterator<Item = DeclarationView<'_>> {
        let enabled = self.list_request() == Some(true);
        self.subjects.keys.values().filter_map(move |roles| {
            let source = self
                .subjects
                .source
                .as_ref()?
                .declarations
                .get(roles.declaration?)?;
            let executable = match source.direction {
                Dir::In => roles.required,
                Dir::Out => roles.receipt,
            };
            Some(DeclarationView {
                source,
                roles,
                listed: enabled && executable,
            })
        })
    }

    /// Opt-in engineering list. Aliases remain independent declarations.
    pub fn listed(&self) -> impl Iterator<Item = DeclarationView<'_>> {
        self.declarations().filter(|d| d.listed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oce_model::EnumClassId;

    #[test]
    fn unlinked_domains_keep_native_types_without_granting_roles() {
        let class = EnumClassId::SIMPLE_CONTROLLER;
        let cases = [
            (
                ValueType::Real,
                Some(SignalDomain::Real {
                    min: None,
                    max: None,
                }),
            ),
            (
                ValueType::Integer,
                Some(SignalDomain::Integer {
                    min: i64::from(i32::MIN),
                    max: i64::from(i32::MAX),
                }),
            ),
            (ValueType::Boolean, Some(SignalDomain::Boolean)),
            (
                ValueType::Enum(class),
                Some(SignalDomain::Enumeration { class, last: 4 }),
            ),
            (ValueType::String, None),
        ];
        for direction in [Dir::In, Dir::Out] {
            let mut model = ModelGraph::new();
            model.interface = Some(Arc::new(Interface {
                root: "urn:root".into(),
                io: None,
                endpoints: vec![],
                declarations: cases
                    .iter()
                    .enumerate()
                    .map(|(i, (ty, _))| Declaration {
                        iri: format!("urn:{i}").into(),
                        value_type: *ty,
                        direction,
                        io: None,
                        links: vec![],
                        records: vec![],
                        projection: Default::default(),
                    })
                    .collect(),
            }));
            let io = IoInventory::build_at_load(&model);
            assert_eq!(io.keys().count(), cases.len());
            for (i, (key, roles)) in io.keys().enumerate() {
                assert_eq!(key, format!("urn:{i}"));
                assert_eq!(roles.domain, cases[i].1);
                assert!(
                    !roles.connector
                        && !roles.required
                        && !roles.receipt
                        && !roles.diagnostic_output
                );
            }
        }
    }

    #[test]
    fn enum_admission_requires_both_bounds_in_the_declared_class() {
        let class = EnumClassId::SIMPLE_CONTROLLER;
        let other = EnumClassId::SMOOTHNESS;
        for (lo, hi) in [(class, class), (other, class), (class, other)] {
            let input = InputDefinition::new(
                "urn:mode",
                ValueType::Enum(class),
                Some(Value::Enum {
                    class: lo,
                    ordinal: 1,
                }),
                Some(Value::Enum {
                    class: hi,
                    ordinal: 4,
                }),
            );
            assert_eq!(
                admission(&input),
                (lo == class && hi == class)
                    .then_some(SignalDomain::Enumeration { class, last: 4 })
            );
        }
    }
}
