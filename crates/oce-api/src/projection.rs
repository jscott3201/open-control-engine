//! Load-time projection from the flat executable model into the plain-data resolved-model DTOs
//! (`oce_model::resolved_model`) that [`crate::LoadedModel`] carries to the host. No storage is
//! touched; an internal inconsistency is refused as [`OcError::Load`] before the engine commits.

use std::collections::HashMap;
use std::sync::Arc;

use oce_model::resolved_model::{
    BlockClassDto, BlockInstanceDto, BlockKind, ConnectionDto, DeclarationDto, DomainKey,
    InventoryDto, OcValue, PointDirection, PointDto, PointType, PointValueType, ResolvedModel,
    SignalDomain,
};
use oce_model::{BlockInstance, ConnectorId, ModelGraph, Value};
use oce_semantics::{EffectivePoint, PointKey, ResolvedSemantics};

use crate::error::OcError;

type ProjectionResult<T> = Result<T, OcError>;

use crate::io::{
    PointInventoryRow, external_input_set, point_row, point_row_with_path, shared_path_address,
};
use crate::stable_hash::StableHash;

const MODEL_SCHEMA_REV: u32 = 1;
const MODEL_ID_PREFIX: &str = "model:fnv1a128:";

pub(crate) fn project_resolved_model(
    model: &ModelGraph,
    semantics: &ResolvedSemantics,
    model_iri: Option<&str>,
    io: &crate::IoInventory,
) -> ProjectionResult<ResolvedModel> {
    let metadata_by_connector = metadata_index(semantics)?;
    let classes = project_classes(model);
    let block_keys = block_keys(model);
    let blocks = project_blocks(model, &block_keys)?;
    let (points, point_keys_by_connector) =
        project_points(model, &metadata_by_connector, &block_keys, io.len())?;
    let connections = project_connections(model, &point_keys_by_connector)?;
    let mut resolved = ResolvedModel {
        inventory: project_inventory(model, io, &point_keys_by_connector)?,
        model_id: DomainKey::default(),
        schema_rev: MODEL_SCHEMA_REV,
        classes,
        blocks,
        points,
        connections,
        containment: Vec::new(),
    };
    resolved.model_id = model_iri
        .map(DomainKey::new)
        .unwrap_or_else(|| synthesize_model_id(&resolved));
    Ok(resolved)
}

fn project_inventory(
    model: &ModelGraph,
    io: &crate::IoInventory,
    keys: &[Option<DomainKey>],
) -> ProjectionResult<Option<InventoryDto>> {
    let Some(source) = &model.interface else {
        return Ok(None);
    };
    let linked_key = |id: &ConnectorId| {
        let index = id.0 as usize;
        if let Some(endpoint) = source.endpoints.get(index) {
            return Some(DomainKey::new(endpoint.as_ref()?.iri.clone()));
        }
        // Only lowered wires follow the original endpoint arena. Their opposite
        // port names the other declaration, never the synthetic lowering block.
        let c = model.connectors.get(index)?;
        let block = model.blocks.get(c.block.0 as usize)?;
        let opposite = match c.dir {
            oce_model::Dir::In => block.outputs.first()?,
            oce_model::Dir::Out => block.inputs.first()?,
        };
        keys.get(opposite.0 as usize).cloned().flatten()
    };
    let mut declarations = Vec::with_capacity(source.declarations.len());
    for view in io.declarations() {
        let d = view.source;
        let mut links = d
            .links
            .iter()
            .map(linked_key)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| malformed(format!("missing endpoint for {}", d.iri)))?;
        links.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        declarations.push(DeclarationDto {
            key: DomainKey::new(d.iri.clone()),
            direction: d.direction,
            domain: view.roles.domain,
            settings: d.io,
            links,
            required: view.roles.required,
            receipt: view.roles.receipt,
            driver: view.roles.driver.clone().map(DomainKey::new),
            listed: view.listed,
            records: d.records.clone(),
        });
    }
    if declarations.len() != source.declarations.len() {
        return Err(malformed("ambiguous root declaration identity".into()));
    }
    Ok(Some(InventoryDto {
        root: DomainKey::new(source.root.clone()),
        settings: source.io.clone(),
        declarations,
    }))
}

fn metadata_index(
    semantics: &ResolvedSemantics,
) -> ProjectionResult<HashMap<ConnectorId, &EffectivePoint>> {
    let mut by_connector = HashMap::with_capacity(semantics.points.len());
    for point in &semantics.points {
        if by_connector.insert(point.connector_id, point).is_some() {
            return Err(malformed(format!(
                "duplicate semantic metadata for connector {}",
                point.connector_id.0
            )));
        }
    }
    Ok(by_connector)
}

fn project_classes(model: &ModelGraph) -> Vec<BlockClassDto> {
    let mut classes = Vec::new();
    for block in &model.blocks {
        let class_iri = block.class_iri.to_string();
        if classes
            .iter()
            .any(|class: &BlockClassDto| class.class_iri == class_iri)
        {
            continue;
        }
        classes.push(BlockClassDto {
            class_iri,
            kind: BlockKind::Elementary,
            is_library: true,
            shape_json: "{}".to_owned(),
        });
    }
    classes
}

/// The key of each block, by dense index: built once a block, so every point a block owns names it
/// through the one shared key, however many points that is (issue #811).
fn block_keys(model: &ModelGraph) -> Vec<DomainKey> {
    model.blocks.iter().map(block_key).collect()
}

fn project_blocks(
    model: &ModelGraph,
    block_keys: &[DomainKey],
) -> ProjectionResult<Vec<BlockInstanceDto>> {
    model
        .blocks
        .iter()
        .zip(block_keys)
        .map(|(block, key)| {
            if key.as_str().is_empty() {
                return Err(malformed(format!(
                    "block {} projected an empty DomainKey",
                    block.id.0
                )));
            }
            Ok(BlockInstanceDto {
                key: key.clone(),
                class_iri: block.class_iri.to_string(),
                params: block
                    .params
                    .values
                    .iter()
                    .map(|(name, value)| (name.to_string(), value_to_oc_value(value)))
                    .collect(),
                config_json: "{}".to_owned(),
            })
        })
        .collect()
}

/// What the point walk keeps of a path it has projected, to tell a boundary input's further
/// fan-out targets (which share its key) from a duplicate key (a refusal).
#[derive(Clone)]
struct SeenPoint {
    index: usize,
    direction: PointDirection,
    value_type: PointValueType,
    key: DomainKey,
    external_input: bool,
}

fn project_points(
    model: &ModelGraph,
    metadata_by_connector: &HashMap<ConnectorId, &EffectivePoint>,
    block_keys: &[DomainKey],
    point_count: usize,
) -> ProjectionResult<(Vec<PointDto>, Vec<Option<DomainKey>>)> {
    // Inventory already counted distinct non-String rows, including fan-out.
    let mut points: Vec<PointDto> = Vec::with_capacity(point_count);
    let mut seen: HashMap<Arc<str>, SeenPoint> = HashMap::new();
    // The same entries by the address of the connector's shared path allocation. A connector at
    // an address here spells the path of the entry, so it is answered from that entry without
    // copying or hashing its path: a boundary input's `n` targets cost its path once (issue #811).
    let mut seen_shared: HashMap<*const u8, SeenPoint> = HashMap::new();
    let external_inputs = external_input_set(model);
    let mut point_keys_by_connector = vec![None; model.connectors.len()];
    for connector in &model.connectors {
        let address = shared_path_address(connector);
        let known = address
            .and_then(|address| seen_shared.get(&address))
            .cloned();
        // A connector the walk knows by its allocation gets its row without its path, which the
        // known entry already holds.
        let row = match known {
            Some(_) => point_row_with_path(connector, String::new),
            None => point_row(connector),
        };
        let Some(PointInventoryRow { info, connector_id }) = row else {
            continue;
        };
        // `connector` is the arena entry at its own position, which the row was built from; the
        // checks below keep the names and order of the walk they replace.
        let indexed = model
            .connectors
            .get(connector_id.0 as usize)
            .ok_or_else(|| malformed(format!("connector {} is out of range", connector_id.0)))?;
        let metadata = metadata_by_connector.get(&connector_id).ok_or_else(|| {
            malformed(format!(
                "missing semantic metadata for connector {}",
                connector_id.0
            ))
        })?;
        validate_metadata_key(indexed.iri.as_ref(), indexed.id, metadata)?;

        let is_external_input =
            info.direction == PointDirection::In && external_inputs.contains(&connector_id);
        let existing = match known {
            Some(existing) => Some(existing),
            None => {
                if info.path.is_empty() {
                    return Err(malformed(format!(
                        "connector {} projected an empty DomainKey",
                        connector_id.0
                    )));
                }
                seen.get(info.path.as_str()).cloned()
            }
        };
        let endpoint = model
            .interface
            .as_ref()
            .and_then(|source| source.endpoints.get(connector_id.0 as usize))
            .cloned()
            .flatten();
        if let Some(existing) = existing {
            if existing.external_input
                && is_external_input
                && existing.direction == info.direction
                && existing.value_type == info.value_type
            {
                points[existing.index].endpoints.extend(endpoint);
                point_keys_by_connector[connector_id.0 as usize] = Some(existing.key.clone());
                if let Some(address) = address {
                    seen_shared.entry(address).or_insert(existing);
                }
                continue;
            }
            return Err(malformed(format!(
                "duplicate point DomainKey: {}",
                existing.key.as_str()
            )));
        }
        block_keys
            .get(indexed.block.0 as usize)
            .cloned()
            .ok_or_else(|| {
                malformed(format!("connector {} has out-of-range owner", indexed.id.0))
            })?;
        let path: Arc<str> = info.path.into();
        let key = DomainKey::new(Arc::clone(&path));
        point_keys_by_connector[connector_id.0 as usize] = Some(key.clone());
        let entry = SeenPoint {
            index: points.len(),
            direction: info.direction,
            value_type: info.value_type,
            key: key.clone(),
            external_input: is_external_input,
        };
        if let Some(address) = address {
            seen_shared.insert(address, entry.clone());
        }
        seen.insert(path, entry);
        points.push(PointDto {
            key,
            endpoints: endpoint.into_iter().collect(),
            domain: info.domain,
            direction: info.direction,
            value_type: info.value_type,
            point_type: metadata.point_type,
            quantity: metadata.quantity.as_deref().map(str::to_owned),
            unit: metadata.unit.as_deref().map(str::to_owned),
            display_unit: metadata.display_unit.as_deref().map(str::to_owned),
            description: metadata.description.as_deref().map(str::to_owned),
            search_text: None,
            tags_json: None,
            embedding: None,
        });
    }
    for point in &mut points {
        point.endpoints.sort_by(|a, b| a.iri.cmp(&b.iri));
    }
    points.sort_unstable_by(|a, b| a.key.as_str().cmp(b.key.as_str()));
    Ok((points, point_keys_by_connector))
}

fn project_connections(
    model: &ModelGraph,
    point_keys_by_connector: &[Option<DomainKey>],
) -> ProjectionResult<Vec<ConnectionDto>> {
    let mut connections = Vec::with_capacity(model.connections.len());
    for connection in &model.connections {
        let from_point = point_keys_by_connector
            .get(connection.from.0 as usize)
            .ok_or_else(|| {
                malformed(format!(
                    "connection from {} is out of range",
                    connection.from.0
                ))
            })?;
        let to_point = point_keys_by_connector
            .get(connection.to.0 as usize)
            .ok_or_else(|| {
                malformed(format!("connection to {} is out of range", connection.to.0))
            })?;
        match (from_point, to_point) {
            // Both keys are shared with the points they name: a connection holds two pointers.
            (Some(from_point), Some(to_point)) => {
                connections.push(ConnectionDto {
                    from_point: from_point.clone(),
                    to_point: to_point.clone(),
                });
            }
            (None, None) => {}
            (Some(_), None) | (None, Some(_)) => {
                return Err(malformed(format!(
                    "connection {} -> {} has exactly one projected endpoint",
                    connection.from.0, connection.to.0
                )));
            }
        }
    }
    connections.sort_by(|left, right| {
        left.from_point
            .as_str()
            .cmp(right.from_point.as_str())
            .then_with(|| left.to_point.as_str().cmp(right.to_point.as_str()))
    });
    Ok(connections)
}

fn validate_metadata_key(
    iri: Option<&std::sync::Arc<str>>,
    id: ConnectorId,
    metadata: &EffectivePoint,
) -> ProjectionResult<()> {
    let expected = PointKey::from_connector(iri, id);
    if metadata.key == expected {
        Ok(())
    } else {
        Err(malformed(format!(
            "semantic metadata key mismatch for connector {}",
            id.0
        )))
    }
}

fn block_key(block: &BlockInstance) -> DomainKey {
    block
        .instance_iri
        .as_deref()
        .map(|iri| DomainKey::new(iri.to_owned()))
        .unwrap_or_else(|| DomainKey::new(format!("block#{}", block.id.0)))
}

fn value_to_oc_value(value: &Value) -> OcValue {
    // Durable model parameters retain native enum identity. Frame execution does not convert
    // outputs into persisted samples; any external delivery mapping belongs to the host.
    match value {
        Value::Real(v) => OcValue::Real(*v),
        Value::Integer(v) => OcValue::Int(*v),
        Value::Boolean(v) => OcValue::Bool(*v),
        Value::String(v) => OcValue::String(v.to_string()),
        Value::Enum { class, ordinal } => OcValue::Enum {
            type_iri: format!("enum#{}", class.0),
            literal: ordinal.to_string(),
        },
    }
}

fn malformed(message: String) -> OcError {
    OcError::Load {
        detail: format!("model projection failed: {message}"),
    }
}

fn synthesize_model_id(model: &ResolvedModel) -> DomainKey {
    let mut hash = StableHash::new();
    hash.write_str("ResolvedModel");
    hash.write_u32(model.schema_rev);
    hash_classes(&mut hash, &model.classes);
    hash_blocks(&mut hash, &model.blocks);
    hash_points(&mut hash, &model.points);
    hash_connections(&mut hash, &model.connections);
    hash.write_usize(model.containment.len());
    for (parent, child) in &model.containment {
        hash.write_domain_key(parent);
        hash.write_domain_key(child);
    }
    DomainKey::new(format!("{MODEL_ID_PREFIX}{:032x}", hash.finish()))
}

fn hash_classes(hash: &mut StableHash, classes: &[BlockClassDto]) {
    hash.write_usize(classes.len());
    for class in classes {
        hash.write_str(&class.class_iri);
        hash.write_str(match class.kind {
            BlockKind::Elementary => "elementary",
            BlockKind::Composite => "composite",
            BlockKind::Extension => "extension",
        });
        hash.write_bool(class.is_library);
        hash.write_str(&class.shape_json);
    }
}

fn hash_blocks(hash: &mut StableHash, blocks: &[BlockInstanceDto]) {
    hash.write_usize(blocks.len());
    for block in blocks {
        hash.write_domain_key(&block.key);
        hash.write_str(&block.class_iri);
        hash.write_usize(block.params.len());
        for (name, value) in &block.params {
            hash.write_str(name);
            hash_oc_value(hash, value);
        }
        hash.write_str(&block.config_json);
    }
}

fn hash_points(hash: &mut StableHash, points: &[PointDto]) {
    hash.write_usize(points.len());
    for point in points {
        hash.write_domain_key(&point.key);
        match point.domain {
            SignalDomain::Real { min, max } => {
                for bound in [min, max] {
                    hash.write_bool(bound.is_some());
                    if let Some(bits) = bound {
                        hash.write_u64(bits);
                    }
                }
            }
            SignalDomain::Integer { min, max } => {
                hash.write_i64(min);
                hash.write_i64(max);
            }
            SignalDomain::Boolean => {}
            SignalDomain::Enumeration { class, last } => {
                hash.write_u32(class.0);
                hash.write_usize(last);
            }
        }
        hash.write_str(match point.direction {
            PointDirection::In => "in",
            PointDirection::Out => "out",
        });
        hash.write_str(match point.value_type {
            PointValueType::Real => "real",
            PointValueType::Int => "int",
            PointValueType::Bool => "bool",
            PointValueType::Enum(_) => "enum",
        });
        hash.write_str(match point.point_type {
            PointType::Ai => "ai",
            PointType::Ao => "ao",
            PointType::Di => "di",
            PointType::Do => "do",
            PointType::Ei => "ei",
            PointType::Eo => "eo",
        });
        hash.write_opt_str(point.quantity.as_deref());
        hash.write_opt_str(point.unit.as_deref());
        hash.write_opt_str(point.display_unit.as_deref());
        hash.write_opt_str(point.description.as_deref());
        hash.write_opt_str(point.search_text.as_deref());
        hash.write_opt_str(point.tags_json.as_deref());
        hash.write_usize(point.embedding.as_ref().map_or(0, Vec::len));
        if let Some(embedding) = &point.embedding {
            for v in embedding {
                hash.write_u32(v.to_bits());
            }
        }
    }
}

fn hash_connections(hash: &mut StableHash, connections: &[ConnectionDto]) {
    hash.write_usize(connections.len());
    for connection in connections {
        hash.write_domain_key(&connection.from_point);
        hash.write_domain_key(&connection.to_point);
    }
}

fn hash_oc_value(hash: &mut StableHash, value: &OcValue) {
    match value {
        OcValue::Bool(v) => {
            hash.write_str("bool");
            hash.write_bool(*v);
        }
        OcValue::Int(v) => {
            hash.write_str("int");
            hash.write_i64(*v);
        }
        OcValue::Real(v) => {
            hash.write_str("real");
            hash.write_u64(v.to_bits());
        }
        OcValue::Decimal(v) => {
            hash.write_str("decimal");
            hash.write_str(v);
        }
        OcValue::Enum { type_iri, literal } => {
            hash.write_str("enum");
            hash.write_str(type_iri);
            hash.write_str(literal);
        }
        OcValue::String(v) => {
            hash.write_str("string");
            hash.write_str(v);
        }
    }
}
