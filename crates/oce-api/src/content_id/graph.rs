//! The canonical graph: the loaded flat model reduced to sorted, name-keyed records with no
//! `BlockId`, `ConnectorId`, declaration order or schedule in them (`docs/design/content-id.md`,
//! "The canonical graph").

use oce_model::{Attrs, BlockInstance, ModelGraph, Value, ValueType};
use std::collections::{BTreeMap, HashMap};

use super::ContentIdError;
use crate::io::IoInventory;

/// A reduced IRI. `form` 0 is the name after the namespace (relative); 1 is the whole IRI
/// (absolute), kept when the remainder is empty or collides with another of the same kind.
/// Ordered by `(form, UTF-8 bytes)`, which is the derived order of these fields.
///
/// The text is borrowed from the model's IRI (a relative name is its tail), so a name that many
/// records carry (a fanned-out block in every connection it drives) is never copied: each record
/// holds a pointer and a length, whatever the name's length (issue #811).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Name<'a> {
    pub(super) form: u8,
    pub(super) text: &'a str,
}

/// One boundary input record.
pub(super) struct InputRecord<'a> {
    pub(super) name: Name<'a>,
    pub(super) value_type: ValueType,
    pub(super) labels: Labels<'a>,
    pub(super) min: Option<&'a Value>,
    pub(super) max: Option<&'a Value>,
    /// `(block name, input port index)`, sorted; pass-through blocks excluded.
    pub(super) targets: Vec<(Name<'a>, u32)>,
}

/// One boundary output record.
pub(super) struct OutputRecord<'a> {
    pub(super) name: Name<'a>,
    pub(super) value_type: ValueType,
    pub(super) labels: Labels<'a>,
    pub(super) driver: Driver<'a>,
}

/// What drives a boundary output.
pub(super) enum Driver<'a> {
    /// A block's output port, by index.
    Block(Name<'a>, u32),
    /// A boundary input, through a reserved pass-through block.
    Input(Name<'a>),
}

/// The signal's effective `quantity` and `unit` and the boundary's own `displayUnit`, each optional.
#[derive(Default)]
pub(crate) struct Labels<'a> {
    pub(crate) quantity: Option<&'a str>,
    pub(crate) unit: Option<&'a str>,
    pub(crate) display_unit: Option<&'a str>,
}

/// One non-reserved block record, parameters sorted by name.
pub(super) struct BlockRecord<'a> {
    pub(super) name: Name<'a>,
    pub(super) class_path: &'a str,
    pub(super) identity_hash: oce_blocks::ClassIdentityHash,
    pub(super) params: Vec<(&'a str, &'a Value)>,
}

/// One connection: target block and input port, then source block and output port.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ConnectionRecord<'a> {
    pub(super) target: Name<'a>,
    pub(super) input_port: u32,
    pub(super) source: Name<'a>,
    pub(super) output_port: u32,
}

/// The whole canonical graph, every list already in its canonical order.
pub(super) struct CanonicalGraph<'a> {
    pub(super) inputs: Vec<InputRecord<'a>>,
    pub(super) outputs: Vec<OutputRecord<'a>>,
    pub(super) blocks: Vec<BlockRecord<'a>>,
    pub(super) connections: Vec<ConnectionRecord<'a>>,
}

/// The namespace is the IRI up to and including its last `#`, `/` or `:`; the rest is the name.
/// `None` when the rest is empty (the IRI ends in a delimiter).
fn relative_name(iri: &str) -> Option<&str> {
    let start = iri.rfind(['#', '/', ':']).map_or(0, |at| at + 1);
    Some(&iri[start..]).filter(|rest| !rest.is_empty())
}

/// Name every IRI of one kind: relative unless its remainder is empty or another IRI of the same
/// kind reduces to the same remainder, in which case every IRI in that collision stays whole.
/// Full IRIs are unique per kind in a loadable document, so the names are unique too.
fn name_all<'i>(iris: impl Iterator<Item = &'i str> + Clone) -> BTreeMap<&'i str, Name<'i>> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for relative in iris.clone().filter_map(relative_name) {
        *seen.entry(relative).or_default() += 1;
    }
    iris.map(|iri| {
        let name = match relative_name(iri) {
            Some(relative) if seen.get(relative) == Some(&1) => Name {
                form: 0,
                text: relative,
            },
            _ => Name { form: 1, text: iri },
        };
        (iri, name)
    })
    .collect()
}

/// The labels of a boundary's attribute set: only a `Real` set holds any. The one extraction
/// the id and the topology view ([`crate::Topology`]) both read a boundary's labels through.
pub(crate) fn labels(attrs: &Attrs) -> Labels<'_> {
    let [quantity, unit, display_unit] = shared_labels(attrs);
    Labels {
        quantity: quantity.map(|label| &**label),
        unit: unit.map(|label| &**label),
        display_unit: display_unit.map(|label| &**label),
    }
}

/// [`labels`] as the model's shared allocations, `quantity`, `unit` and `displayUnit` in that
/// order, for a view that hands them on without copying them (the topology, issue #814).
pub(crate) fn shared_labels(attrs: &Attrs) -> [Option<&std::sync::Arc<str>>; 3] {
    attrs.as_real().map_or([None, None, None], |real| {
        [
            real.quantity.as_ref(),
            real.unit.as_ref(),
            real.display_unit.as_ref(),
        ]
    })
}

/// Each connector's index among its owner's input or output ports, by dense connector index:
/// what a search of the owner's port list for the connector finds, its first position, built in
/// one pass over the blocks. A wired port is then found at a fixed cost, where searching the
/// owner's ports for each wire was quadratic in the width of a block every port of which is wired
/// (issue #811). `None` for a connector its owner does not list on that side, as the search's.
struct PortIndex {
    inputs: Vec<Option<u32>>,
    outputs: Vec<Option<u32>>,
}

impl PortIndex {
    fn new(model: &ModelGraph) -> Self {
        let mut inputs = vec![None; model.connectors.len()];
        let mut outputs = vec![None; model.connectors.len()];
        for (index, block) in model.blocks.iter().enumerate() {
            for (ports, table) in [(&block.inputs, &mut inputs), (&block.outputs, &mut outputs)] {
                for (position, id) in ports.iter().enumerate() {
                    // Only the owner's own list is searched for a connector, and only its first
                    // listing found.
                    let owned_here = model
                        .connectors
                        .get(id.0 as usize)
                        .is_some_and(|connector| connector.block.0 as usize == index);
                    if let Some(slot) = table.get_mut(id.0 as usize)
                        && owned_here
                        && slot.is_none()
                    {
                        *slot = u32::try_from(position).ok();
                    }
                }
            }
        }
        Self { inputs, outputs }
    }

    fn input(&self, id: oce_model::ConnectorId) -> Option<u32> {
        self.inputs.get(id.0 as usize).copied().flatten()
    }

    fn output(&self, id: oce_model::ConnectorId) -> Option<u32> {
        self.outputs.get(id.0 as usize).copied().flatten()
    }
}

/// Whether a class path is an engine-reserved lowering identity: the catalog's `reserved` flag,
/// set for exactly the three `urn:oce:lowering#PassThrough.*` classes.
fn is_reserved(class_path: &str) -> bool {
    oce_blocks::catalog()
        .iter()
        .any(|entry| entry.reserved && entry.class_path == class_path)
}

/// Build the canonical graph of a loaded model and its boundary I/O table, every list in its
/// canonical order.
///
/// # Errors
/// [`ContentIdError`] for a hand-built model no public load path produces: an unnamed
/// non-reserved block, an unregistered class, a dangling connector or a reserved block wired
/// through an ordinary connection. Never panics.
pub(super) fn canonical_graph<'a>(
    model: &'a ModelGraph,
    io: &'a IoInventory,
) -> Result<CanonicalGraph<'a>, ContentIdError> {
    records(model, io, Order::Canonical)
}

/// The same records as [`canonical_graph`], in the order the model lists them: what the
/// encoding's length needs, which does not depend on order, without the sorts' comparisons.
///
/// # Errors
/// As [`canonical_graph`].
pub(super) fn unsorted_graph<'a>(
    model: &'a ModelGraph,
    io: &'a IoInventory,
) -> Result<CanonicalGraph<'a>, ContentIdError> {
    records(model, io, Order::AsListed)
}

/// Whether [`records`] puts its lists in canonical order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Canonical,
    AsListed,
}

/// Every record of the canonical graph, sorted when `order` asks.
///
/// Each lookup a record makes costs a fixed amount, whatever the length of the names it carries:
/// a block's name is found by its index, and a pass-through's boundary input by the address of
/// its one shared path allocation before its text (issue #815). So building the records walks
/// each name only where the model spells it, and a canonical length counted from them costs the
/// records, not the bytes they encode.
fn records<'a>(
    model: &'a ModelGraph,
    io: &'a IoInventory,
    order: Order,
) -> Result<CanonicalGraph<'a>, ContentIdError> {
    let sorted = order == Order::Canonical;
    let reserved: Vec<bool> = model
        .blocks
        .iter()
        .map(|block| is_reserved(&block.class_iri))
        .collect();
    let mut block_iris: Vec<Option<&str>> = vec![None; model.blocks.len()];
    for (block, is_reserved) in model.blocks.iter().zip(&reserved) {
        if *is_reserved {
            continue;
        }
        let iri = block
            .instance_iri
            .as_deref()
            .ok_or(ContentIdError::UnnamedBlock { block: block.id.0 })?;
        if let Some(slot) = block_iris.get_mut(block.id.0 as usize) {
            *slot = Some(iri);
        }
    }
    let block_names = name_all(block_iris.iter().flatten().copied());
    // Each block's name by its index, looked up once a block.
    let names_by_block: Vec<Option<Name<'a>>> = block_iris
        .iter()
        .map(|iri| iri.and_then(|iri| block_names.get(iri).copied()))
        .collect();
    let block_name = |index: usize| -> Result<Name<'a>, ContentIdError> {
        names_by_block
            .get(index)
            .copied()
            .flatten()
            .ok_or(ContentIdError::MalformedModel)
    };
    let ports = PortIndex::new(model);
    let connector = |id: oce_model::ConnectorId| {
        model
            .connectors
            .get(id.0 as usize)
            .ok_or(ContentIdError::MalformedModel)
    };
    let owner = |index: usize| -> Result<&BlockInstance, ContentIdError> {
        model
            .blocks
            .get(index)
            .ok_or(ContentIdError::MalformedModel)
    };

    let input_names = name_all(io.frame_definitions.iter().map(|d| d.path.as_str()));
    let declared_inputs: BTreeMap<&str, &Attrs> = model
        .boundary_inputs
        .iter()
        .map(|declaration| (declaration.iri.as_ref(), &declaration.attrs))
        .collect();
    let mut inputs = Vec::with_capacity(io.frame_definitions.len());
    for definition in &io.frame_definitions {
        let path = definition.path.as_str();
        let mut targets = Vec::new();
        for target in io.input_targets(path).unwrap_or_default() {
            let block = connector(*target)?.block.0 as usize;
            if reserved.get(block).copied().unwrap_or(false) {
                continue;
            }
            owner(block)?;
            let port = ports.input(*target).ok_or(ContentIdError::MalformedModel)?;
            targets.push((block_name(block)?, port));
        }
        if sorted {
            targets.sort_unstable();
        }
        inputs.push(InputRecord {
            name: input_names[path],
            value_type: definition.value_type,
            labels: declared_inputs
                .get(path)
                .map_or_else(Labels::default, |attrs| labels(attrs)),
            min: definition.min.as_ref(),
            max: definition.max.as_ref(),
            targets,
        });
    }
    if sorted {
        inputs.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    }

    let output_names = name_all(io.frame_outputs.iter().map(|(path, _)| path.as_str()));
    let declared_outputs: BTreeMap<&str, &Attrs> = model
        .boundary_outputs
        .iter()
        .map(|declaration| (declaration.iri.as_ref(), &declaration.attrs))
        .collect();
    let mut outputs = Vec::with_capacity(io.frame_outputs.len());
    // A pass-through's boundary input by the address and length of its path allocation, which
    // every pass-through of one input shares: equal views are equal text.
    let mut input_by_view: HashMap<(*const u8, usize), Name<'a>> = HashMap::new();
    for (path, source) in &io.frame_outputs {
        let source_connector = connector(*source)?;
        let block_index = source_connector.block.0 as usize;
        let block = owner(block_index)?;
        let (attrs, driver) = if reserved.get(block_index).copied().unwrap_or(false) {
            // A pass-through: the minted output carries the signal's effective quantity and
            // unit and the output's own display unit. The boundary input is the driver.
            let feed = block
                .inputs
                .first()
                .copied()
                .ok_or(ContentIdError::MalformedModel)?;
            let feed_path = connector(feed)?
                .iri
                .as_deref()
                .ok_or(ContentIdError::MalformedModel)?;
            let view = (feed_path.as_ptr(), feed_path.len());
            let input = match input_by_view.get(&view) {
                Some(input) => *input,
                None => {
                    let input = *input_names
                        .get(feed_path)
                        .ok_or(ContentIdError::MalformedModel)?;
                    input_by_view.insert(view, input);
                    input
                }
            };
            (&source_connector.attrs, Driver::Input(input))
        } else {
            let port = ports
                .output(*source)
                .ok_or(ContentIdError::MalformedModel)?;
            let attrs = declared_outputs
                .get(path.as_str())
                .copied()
                .ok_or(ContentIdError::MalformedModel)?;
            (attrs, Driver::Block(block_name(block_index)?, port))
        };
        outputs.push(OutputRecord {
            name: output_names[path.as_str()],
            value_type: source_connector.value_type,
            labels: labels(attrs),
            driver,
        });
    }
    if sorted {
        outputs.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    }

    let mut identities: BTreeMap<&str, oce_blocks::ClassIdentityHash> = BTreeMap::new();
    let mut blocks = Vec::with_capacity(model.blocks.len());
    for (index, block) in model.blocks.iter().enumerate() {
        if reserved.get(index).copied().unwrap_or(false) {
            continue;
        }
        let class_path = block.class_iri.as_ref();
        let identity_hash = match identities.get(class_path) {
            Some(hash) => *hash,
            None => {
                let hash = oce_blocks::class_identity_hash(class_path).ok_or_else(|| {
                    ContentIdError::UnregisteredClass {
                        class_path: class_path.to_owned(),
                    }
                })?;
                identities.insert(class_path, hash);
                hash
            }
        };
        let mut params: Vec<(&str, &Value)> = block
            .params
            .values
            .iter()
            .map(|(name, value)| (name.as_ref(), value))
            .collect();
        params.sort_unstable_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        blocks.push(BlockRecord {
            name: block_name(index)?,
            class_path,
            identity_hash,
            params,
        });
    }
    if sorted {
        blocks.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    }

    let mut connections = Vec::with_capacity(model.connections.len());
    for edge in &model.connections {
        let from = connector(edge.from)?;
        let to = connector(edge.to)?;
        let (source, target) = (from.block.0 as usize, to.block.0 as usize);
        let target_name = block_name(target)?;
        owner(target)?;
        let input_port = ports.input(edge.to).ok_or(ContentIdError::MalformedModel)?;
        let source_name = block_name(source)?;
        owner(source)?;
        let output_port = ports
            .output(edge.from)
            .ok_or(ContentIdError::MalformedModel)?;
        connections.push(ConnectionRecord {
            target: target_name,
            input_port,
            source: source_name,
            output_port,
        });
    }
    if sorted {
        connections.sort_unstable();
    }

    Ok(CanonicalGraph {
        inputs,
        outputs,
        blocks,
        connections,
    })
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
