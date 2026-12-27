//! The CXF importer (importer note, "The CXF importer"): one flat, single-root document into the
//! model, in the document's own order.
//!
//! Blocks come in `containsBlock` order, boundaries in `hasInput` / `hasOutput` order,
//! assignments in `hasParameter` order (array elements row-major under the catalog's template
//! names), and connections by source node in `@graph` order with each source's targets in array
//! order. Sequence parameters may be Real, Integer, Boolean or an enumeration of the facade
//! table; boundaries carry `unit`, `quantity`, `displayUnit`, `min` and `max`; block values may be
//! members of an enumeration or of a library constant package. Names are carried, never
//! repaired (decision 13): a part that breaks the identifier syntax is refused, a reserved word
//! or a duplicate is left for the validator.
//!
//! A `unit` and a `displayUnit` are read under every spelling the engine reads (issue #631;
//! unit-spellings note, decision 6): `S231:unit`, `S231:hasUnit` and `qudt:hasUnit`,
//! `S231:displayUnit` and `S231:hasDisplayUnit`. On a boundary a string is the unit and an IRI
//! node is read through the engine's closed unit table; on a block port every spelling is a port
//! attribute (decision 8); on a parameter it is checked, dropped and reported (decision 9). Two
//! spellings of one property on one node are refused, and `qudt:hasQuantityKind` is an unknown
//! key everywhere.

use std::collections::{BTreeMap, BTreeSet};

use oce_api::{MAX_CXF_BYTES, ValueType, param_element_name};
use serde_json::{Map, Value};

use crate::identifier::Identifier;
use crate::model::{
    Assignment, Block, Boundary, Connection, Endpoint, ParameterType, PortBounds, Sequence,
    SequenceParameter, SignalType,
};
use crate::validate::catalog::{is_template, lookup_class, lookup_parameter};

use super::context::Context;
use super::error::{ImportError, ImportErrorKind as Kind, SourceForm};
use super::nodes::{
    DISPLAY_UNIT, DataType, Described, Names, NodeKind, OBC_PACKAGE, UNIT, check_keys,
    check_parameter_attribute, check_parameter_type, connector_type, references, refuse,
    root_parts, spelled, term_attribute, text_attribute, unit_attribute,
};
use super::precedence::{self, Graph};
use super::report::{Dropped, DroppedProperty, ImportOptions, ImportReport, Imported, Normalised};
use super::strict;
use super::values;

/// Read one flat CXF document (see [`crate::import_cxf`]).
pub(super) fn import(bytes: &[u8], options: &ImportOptions) -> Result<Imported, ImportError> {
    if bytes.len() > MAX_CXF_BYTES {
        return Err(refuse(
            "document",
            Kind::TooLarge {
                bytes: bytes.len(),
                limit: MAX_CXF_BYTES,
            },
        ));
    }
    let document = strict::parse(bytes).map_err(|kind| refuse("document", kind))?;
    let Value::Object(mut top) = document else {
        return Err(refuse(
            "document",
            Kind::WrongShape {
                key: "document".to_owned(),
            },
        ));
    };
    let graph = top.remove("@graph");
    let context = Context::read(&top)?;
    let mut graph = match graph {
        Some(Value::Array(graph)) => graph,
        Some(_) => {
            return Err(refuse(
                "document",
                Kind::WrongShape {
                    key: "@graph".to_owned(),
                },
            ));
        }
        None => {
            return Err(refuse(
                "document",
                Kind::MissingKey {
                    key: "@graph".to_owned(),
                },
            ));
        }
    };
    context.normalize(&mut graph)?;
    let mut nodes: BTreeMap<&str, &Map<String, Value>> = BTreeMap::new();
    let mut order: Vec<&str> = Vec::new();
    for node in &graph {
        let Value::Object(map) = node else {
            return Err(refuse(
                "document",
                Kind::WrongShape {
                    key: "@graph".to_owned(),
                },
            ));
        };
        let id = match map.get("@id") {
            Some(Value::String(id)) => id.as_str(),
            Some(_) => {
                return Err(refuse(
                    "document",
                    Kind::WrongShape {
                        key: "@id".to_owned(),
                    },
                ));
            }
            None => {
                return Err(refuse(
                    "document",
                    Kind::MissingKey {
                        key: "@id".to_owned(),
                    },
                ));
            }
        };
        if nodes.insert(id, map).is_some() {
            return Err(refuse(id, Kind::DuplicateId));
        }
        order.push(id);
    }
    let roots: Vec<&str> = order
        .iter()
        .copied()
        .filter(|id| {
            nodes
                .get(id)
                .is_some_and(|n| n.contains_key("S231:containsBlock"))
        })
        .collect();
    let root_id = match roots.as_slice() {
        [one] => *one,
        [] => return Err(refuse("document", Kind::NoRoot)),
        [_, second, ..] => return Err(refuse(second, Kind::NestedComposite)),
    };
    let graph = Graph { nodes, order };
    let guards = precedence::check(&graph, root_id, &context)?;
    let mut imported = Reader::new(&graph, root_id, &context, guards)?.read()?;
    imported
        .sequence
        .derived_from
        .clone_from(&options.derived_from);
    imported
        .sequence
        .check_evidence()
        .map_err(|(_, _, problem)| match problem {
            crate::EvidenceError::Io { source: e } => {
                ImportError::new(SourceForm::Cxf, e.subject.clone(), Kind::Io { source: e })
            }
            crate::EvidenceError::Record { source: e } => ImportError::new(
                SourceForm::Cxf,
                oce_api::quoted_identifier(&e.subject),
                Kind::Record { source: e },
            ),
            crate::EvidenceError::Invalid { .. } => refuse(root_id, Kind::InvalidName),
        })?;
    Ok(imported)
}

/// One import in progress.
struct Reader<'a> {
    nodes: &'a BTreeMap<&'a str, &'a Map<String, Value>>,
    order: &'a [&'a str],
    root_id: &'a str,
    root: &'a Map<String, Value>,
    names: Names<'a>,
    /// The document's `@context` bindings: which unit spellings and unit IRIs it can write.
    context: &'a Context<'a>,
    /// Every node the subset accounts for; any other node is refused.
    claimed: BTreeSet<&'a str>,
    report: ImportReport,
    records: oce_api::semantic::RecordBudget,
    io: oce_api::engineering::IoBudget,
    guards: BTreeMap<&'a str, Option<String>>,
}

impl<'a> Reader<'a> {
    fn new(
        graph: &'a Graph<'a>,
        root_id: &'a str,
        context: &'a Context<'a>,
        guards: BTreeMap<&'a str, Option<String>>,
    ) -> Result<Self, ImportError> {
        let root = graph
            .nodes
            .get(root_id)
            .copied()
            .ok_or_else(|| refuse(root_id, Kind::NoRoot))?;
        Ok(Self {
            nodes: &graph.nodes,
            order: &graph.order,
            root_id,
            root,
            names: Names { root: root_id },
            context,
            guards,
            claimed: BTreeSet::from([root_id]),
            report: ImportReport::new(SourceForm::Cxf),
            records: Default::default(),
            io: Default::default(),
        })
    }

    fn node(&mut self, holder: &str, iri: &'a str) -> Result<&'a Map<String, Value>, ImportError> {
        let node = self.nodes.get(iri).copied().ok_or_else(|| {
            refuse(
                holder,
                Kind::Unresolved {
                    reference: oce_api::quoted_identifier(iri),
                },
            )
        })?;
        if !self.claimed.insert(iri) {
            return Err(refuse(iri, Kind::StrayNode));
        }
        Ok(node)
    }

    fn drop(&mut self, subject: &str, property: DroppedProperty, value: &Value) {
        self.report.dropped.push(Dropped {
            subject: subject.to_owned(),
            property,
            value: spelled(value),
        });
    }

    /// Report a label that differs from the node's local name.
    fn label(
        &mut self,
        iri: &str,
        node: &Map<String, Value>,
        local: &str,
    ) -> Result<(), ImportError> {
        if let Some(label) = text_attribute(iri, node, "S231:label")?
            && label != local
        {
            self.report.dropped.push(Dropped {
                subject: iri.to_owned(),
                property: DroppedProperty::Label,
                value: label.to_owned(),
            });
        }
        Ok(())
    }

    fn read(mut self) -> Result<Imported, ImportError> {
        check_keys(self.root_id, self.root, NodeKind::Root, self.context)?;
        if self.root_id.len() > 512 {
            return Err(refuse(self.root_id, Kind::InvalidName));
        }
        let (prefix, name) = root_parts(self.root_id)?;
        match self.root.get("@type") {
            None => {}
            Some(Value::String(t)) if t == "S231:Block" => {}
            Some(value @ Value::String(_)) => {
                self.drop(self.root_id, DroppedProperty::RootType, value);
            }
            Some(_) => {
                return Err(refuse(
                    self.root_id,
                    Kind::WrongShape {
                        key: "@type".to_owned(),
                    },
                ));
            }
        }
        self.label(self.root_id, self.root, name)?;
        let mut sequence = Sequence::new(Identifier::unchecked(name));
        sequence.root_prefix = prefix.to_owned();
        sequence.origin_root = Some(self.root_id.to_owned());
        if let Some(v) = self.root.get(oce_api::engineering::PROPERTY) {
            sequence.io = Some(
                self.io
                    .decode_root(v.as_str().unwrap_or_default())
                    .map_err(|e| {
                        refuse(
                            self.root_id,
                            Kind::Io {
                                source: crate::IoFault::new(self.root_id, e),
                            },
                        )
                    })?,
            );
        }
        for iri in references(self.root_id, self.root, "S231:hasParameter")? {
            let node = self.node(self.root_id, iri)?;
            let param = self.sequence_parameter(iri, node)?;
            sequence.params.push(param);
        }
        let params: Vec<Identifier> = sequence.params.iter().map(|p| p.name.clone()).collect();
        for (key, output) in [("S231:hasInput", false), ("S231:hasOutput", true)] {
            for iri in references(self.root_id, self.root, key)? {
                let node = self.node(self.root_id, iri)?;
                let boundary = self.boundary(iri, node, output)?;
                if output {
                    sequence.outputs.push(boundary);
                } else {
                    sequence.inputs.push(boundary);
                }
            }
        }
        for iri in references(self.root_id, self.root, "S231:containsBlock")? {
            let node = self.node(self.root_id, iri)?;
            let block = self.block(iri, node, &params)?;
            sequence.blocks.push(block);
        }
        if let Some(stray) = self.order.iter().find(|id| !self.claimed.contains(**id)) {
            return Err(refuse(stray, Kind::StrayNode));
        }
        for &source in self.order {
            let Some(node) = self.nodes.get(source) else {
                continue;
            };
            for target in references(source, node, "S231:isConnectedTo")? {
                if !self.nodes.contains_key(target) {
                    return Err(refuse(
                        source,
                        Kind::Unresolved {
                            reference: oce_api::quoted_identifier(target),
                        },
                    ));
                }
                sequence.connections.push(Connection::new(
                    self.endpoint(source, source)?,
                    self.endpoint(source, target)?,
                ));
            }
        }
        Ok(Imported {
            sequence,
            report: self.report,
        })
    }

    fn endpoint(&self, holder: &str, iri: &'a str) -> Result<Endpoint, ImportError> {
        match self.names.local(holder, iri)?.as_slice() {
            [name] => Ok(Endpoint::Boundary(Identifier::unchecked(*name))),
            [block, port] => Ok(Endpoint::Port {
                block: Identifier::unchecked(*block),
                port: Identifier::unchecked(*port),
            }),
            _ => Err(refuse(iri, Kind::InvalidName)),
        }
    }

    fn single_local(&self, iri: &'a str) -> Result<&'a str, ImportError> {
        match self.names.local(self.root_id, iri)?.as_slice() {
            [name] => Ok(name),
            _ => Err(refuse(iri, Kind::InvalidName)),
        }
    }

    /// Check the shape of a parameter node's descriptive attributes, then drop and report them
    /// (decision 9; the shape check is GitHub issue #559), in the order unit, quantity, display
    /// unit, min, max. A `unit` or `displayUnit` is read under whichever spelling the node writes
    /// (issue #631) and reported as written; two spellings of one are refused.
    fn parameter_attributes(
        &mut self,
        iri: &str,
        node: &Map<String, Value>,
        forbidden: bool,
    ) -> Result<(), ImportError> {
        let context = self.context;
        let unit = Described::Unit(context);
        let written = |key: &'static str| node.get(key).map(|value| (key, value));
        let attributes = [
            (
                UNIT.written(iri, node, context)?,
                unit,
                DroppedProperty::Unit,
            ),
            (
                written("S231:quantity"),
                Described::Term,
                DroppedProperty::Quantity,
            ),
            (
                DISPLAY_UNIT.written(iri, node, context)?,
                unit,
                DroppedProperty::DisplayUnit,
            ),
            (written("S231:min"), Described::Bound, DroppedProperty::Min),
            (written("S231:max"), Described::Bound, DroppedProperty::Max),
        ];
        for (attribute, described, property) in attributes {
            if let Some((key, value)) = attribute {
                if forbidden && !matches!(described, Described::Bound) {
                    return Err(refuse(
                        iri,
                        Kind::WrongShape {
                            key: key.to_owned(),
                        },
                    ));
                }
                check_parameter_attribute(iri, key, value, described)?;
                self.drop(iri, property, value);
            }
        }
        Ok(())
    }

    fn sequence_parameter(
        &mut self,
        iri: &'a str,
        node: &Map<String, Value>,
    ) -> Result<SequenceParameter, ImportError> {
        check_keys(iri, node, NodeKind::SequenceParameter, self.context)?;
        check_parameter_type(iri, node)?;
        let local = self.single_local(iri)?;
        let (value_type, package) = values::sequence_type(iri, node)?;
        let value = node.get("S231:value").ok_or_else(|| {
            refuse(
                iri,
                Kind::MissingKey {
                    key: "S231:value".to_owned(),
                },
            )
        })?;
        let literal = values::sequence_literal(iri, &value_type, package, value)?;
        self.label(iri, node, local)?;
        self.parameter_attributes(
            iri,
            node,
            matches!(value_type, ParameterType::Integer | ParameterType::Boolean),
        )?;
        Ok(SequenceParameter::new(
            Identifier::unchecked(local),
            value_type,
            literal,
        ))
    }

    fn boundary(
        &mut self,
        iri: &'a str,
        node: &'a Map<String, Value>,
        output: bool,
    ) -> Result<Boundary, ImportError> {
        check_keys(iri, node, NodeKind::Boundary, self.context)?;
        let local = self.single_local(iri)?;
        let typed = connector_type(iri, node, if output { "Output" } else { "Input" })?;
        if output && node.contains_key("S231:isConnectedTo") {
            return Err(refuse(iri, Kind::DrivingSink));
        }
        let mut boundary = Boundary::new(Identifier::unchecked(local), typed.signal);
        boundary.origin_subject = Some(crate::OriginSubject {
            direction: if output {
                crate::Dir::Out
            } else {
                crate::Dir::In
            },
            iri: iri.to_owned(),
        });
        boundary.guard = self.guard(iri);
        if let Some(v) = node.get(oce_api::engineering::PROPERTY) {
            let dir = if output {
                crate::Dir::Out
            } else {
                crate::Dir::In
            };
            boundary.io = Some(
                self.io
                    .decode_port(v.as_str().unwrap_or_default(), dir)
                    .map_err(|e| {
                        refuse(
                            iri,
                            Kind::Io {
                                source: crate::IoFault::new(iri, e),
                            },
                        )
                    })?,
            );
        }
        if let Some(value) = node.get(oce_api::semantic::PROPERTY) {
            let failure = |e| {
                let subject = iri.to_owned();
                ImportError::new(
                    SourceForm::Cxf,
                    oce_api::quoted_identifier(&subject),
                    Kind::Record {
                        source: crate::RecordFault::new(subject, e),
                    },
                )
            };
            let array = value.as_str().ok_or_else(|| {
                failure(oce_api::semantic::RecordError::new(
                    oce_api::semantic::Fault::Shape,
                    0,
                    "records",
                ))
            })?;
            boundary.records = self.records.decode(array).map_err(failure)?.0;
        }
        boundary.unit = unit_attribute(iri, node, UNIT, self.context)?;
        boundary.quantity = term_attribute(iri, node, "S231:quantity")?.map(str::to_owned);
        boundary.display_unit = unit_attribute(iri, node, DISPLAY_UNIT, self.context)?;
        if let Some(value) = node.get("S231:min") {
            boundary.min = Some(values::connector_bound(
                iri,
                "S231:min",
                typed.signal,
                value,
            )?);
        }
        if let Some(value) = node.get("S231:max") {
            boundary.max = Some(values::connector_bound(
                iri,
                "S231:max",
                typed.signal,
                value,
            )?);
        }
        self.normalised(iri, typed.package, typed.signal);
        self.label(iri, node, local)?;
        Ok(boundary)
    }

    fn guard(&mut self, iri: &str) -> Option<String> {
        let guard = self.guards.remove(iri)?;
        if guard.is_none() {
            self.drop(
                iri,
                DroppedProperty::FalseConditionalFlag,
                &Value::Bool(false),
            );
        }
        guard
    }

    fn normalised(&mut self, iri: &str, package: Option<&str>, signal: crate::model::SignalType) {
        if let Some(package) = package {
            self.report.normalised.push(Normalised {
                subject: iri.to_owned(),
                data_type: package.to_owned(),
                to: signal,
            });
        }
    }

    fn block(
        &mut self,
        iri: &'a str,
        node: &'a Map<String, Value>,
        params: &[Identifier],
    ) -> Result<Block, ImportError> {
        check_keys(iri, node, NodeKind::Block, self.context)?;
        let name = self.single_local(iri)?;
        let class_path = match node.get("@type") {
            Some(Value::String(class)) => class
                .rsplit_once('#')
                .and_then(|(_, fragment)| fragment.strip_prefix(OBC_PACKAGE))
                .ok_or_else(|| refuse(iri, Kind::ClassOutsideObc))?,
            Some(_) => {
                return Err(refuse(
                    iri,
                    Kind::WrongShape {
                        key: "@type".to_owned(),
                    },
                ));
            }
            None => {
                return Err(refuse(
                    iri,
                    Kind::MissingKey {
                        key: "@type".to_owned(),
                    },
                ));
            }
        };
        self.label(iri, node, name)?;
        let mut block = Block::new(Identifier::unchecked(name), class_path);
        block.guard = self.guard(iri);
        for param_iri in references(iri, node, "S231:hasParameter")? {
            let param = self.node(iri, param_iri)?;
            let local = self.member(iri, name, param_iri)?;
            let read = self.assignments(param_iri, param, &block.class_path, local, params)?;
            block.assignments.extend(read);
        }
        for (key, side) in [("S231:hasInput", "Input"), ("S231:hasOutput", "Output")] {
            for port_iri in references(iri, node, key)? {
                let port = self.node(iri, port_iri)?;
                let local = self.member(iri, name, port_iri)?;
                check_keys(port_iri, port, NodeKind::Port, self.context)?;
                let typed = connector_type(port_iri, port, side)?;
                let bound = |key| {
                    port.get(key)
                        .map(|value| values::connector_bound(port_iri, key, typed.signal, value))
                        .transpose()
                };
                let min = bound("S231:min")?;
                let max = bound("S231:max")?;
                if min.is_some() || max.is_some() {
                    block
                        .ports
                        .push(PortBounds::new(Identifier::unchecked(local), min, max));
                }
                if side == "Input" && port.contains_key("S231:isConnectedTo") {
                    return Err(refuse(port_iri, Kind::DrivingSink));
                }
                self.normalised(port_iri, typed.package, typed.signal);
                self.label(port_iri, port, local)?;
            }
        }
        Ok(block)
    }

    /// The member name of `block.member`.
    fn member(&self, holder: &str, block: &str, iri: &'a str) -> Result<&'a str, ImportError> {
        match self.names.local(holder, iri)?.as_slice() {
            [owner, member] if *owner == block => Ok(member),
            _ => Err(refuse(iri, Kind::InvalidName)),
        }
    }

    fn assignments(
        &mut self,
        iri: &str,
        node: &Map<String, Value>,
        class_path: &str,
        local: &str,
        params: &[Identifier],
    ) -> Result<Vec<Assignment>, ImportError> {
        check_keys(iri, node, NodeKind::BlockParameter, self.context)?;
        check_parameter_type(iri, node)?;
        let read = read_assignments(iri, node, class_path, local, params)?;
        let declared = values::check_value_shapes(iri, node, &read)?;
        self.label(iri, node, local)?;
        let ty = lookup_class(class_path).and_then(|class| {
            lookup_parameter(class.metadata, read.first()?.name.as_str()).map(|p| p.value_type)
        });
        let declared_forbids = match declared {
            Some(DataType::Scalar(SignalType::Integer | SignalType::Boolean)) => true,
            Some(DataType::Named(row)) => row.kind == oce_api::EnumerationKind::ConstantPackage,
            _ => false,
        };
        self.parameter_attributes(
            iri,
            node,
            matches!(ty, Some(ValueType::Integer | ValueType::Boolean)) || declared_forbids,
        )?;
        Ok(read)
    }
}

/// The assignments one block parameter node holds: one for a scalar, one per element for an
/// array, named by the catalog template (`k_2`, `K_1_2`).
fn read_assignments(
    iri: &str,
    node: &Map<String, Value>,
    class_path: &str,
    local: &str,
    params: &[Identifier],
) -> Result<Vec<Assignment>, ImportError> {
    let shape = || refuse(iri, Kind::ArrayShape);
    let value = node.get("S231:value").ok_or_else(|| {
        refuse(
            iri,
            Kind::MissingKey {
                key: "S231:value".to_owned(),
            },
        )
    })?;
    match node.get("S231:isArray") {
        None | Some(Value::Bool(false)) => {
            if node.contains_key("S231:numberDimensions")
                || node.contains_key("S231:sizeOfDimensions")
            {
                return Err(shape());
            }
            let value = values::param_value(iri, value, params)?;
            return Ok(vec![Assignment::new(Identifier::unchecked(local), value)]);
        }
        Some(Value::Bool(true)) => {}
        Some(_) => {
            return Err(refuse(
                iri,
                Kind::WrongShape {
                    key: "S231:isArray".to_owned(),
                },
            ));
        }
    }
    let Some(Value::String(spelled)) = node.get("S231:sizeOfDimensions") else {
        return Err(shape());
    };
    let dims = values::dimensions(iri, spelled)?;
    let rank_ok = matches!(node.get("S231:numberDimensions"), Some(Value::Number(n)) if n.as_u64() == u64::try_from(dims.len()).ok());
    if !rank_ok {
        return Err(shape());
    }
    let Value::Array(items) = value else {
        return Err(shape());
    };
    // Checked: hostile sizes overflow `usize` (and wrap to 0 in release).
    let total = dims.iter().try_fold(1usize, |acc, &d| acc.checked_mul(d));
    if total != Some(items.len()) {
        return Err(shape());
    }
    let template = lookup_class(class_path)
        .and_then(|class| {
            class.metadata.parameters.iter().find(|p| {
                is_template(p.name)
                    && p.name
                        .split_once("_<")
                        .is_some_and(|(base, _)| base == local)
            })
        })
        .map(|p| p.name)
        .ok_or_else(shape)?;
    items
        .iter()
        .enumerate()
        .map(|(flat, item)| {
            let indices: Vec<usize> = match dims.as_slice() {
                [_] => vec![flat + 1],
                [_, cols] => vec![flat / cols + 1, flat % cols + 1],
                _ => Vec::new(),
            };
            let name = param_element_name(template, &indices).ok_or_else(shape)?;
            if matches!(item, Value::Array(_)) {
                return Err(shape());
            }
            let value = values::param_value(iri, item, params)?;
            Ok(Assignment::new(Identifier::unchecked(name), value))
        })
        .collect()
}
