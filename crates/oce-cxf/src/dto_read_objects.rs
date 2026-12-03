//! How the DTO's objects are read: a [`Node`], a reference ([`IriRef`]), the document
//! ([`CxfDocument`]) and its `@context` ([`Context`]), each key read once (issue #847).
//!
//! The derived impls these replace read every key a struct does not model into serde's buffered
//! `Content` first and built the flattened map from that copy when the struct ended. These read
//! such a key's value straight into the map, the last of a repeated key winning as before. A
//! modeled key written twice is refused as `duplicate field`, a missing required one as
//! `missing field`, and an object of no struct's shape with `expected struct …`, as the derived
//! impls refused them. [`crate::dto_read`] has the rest of the account.

use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::dto::{Context, CxfDocument, IriRef, Node, OneOrMany};
use crate::dto_read::{Field, Key, exact};
use crate::json_members::JsonMembers;
use crate::json_text::JsonText;

/// The message serde's untagged derive gave a [`Context`] of no arm's shape, kept word for word.
const NO_CONTEXT: &str = "data did not match any variant of untagged enum Context";

/// The keys [`Node`] models, in the order of its fields: each is the field's `rename`.
const NODE_KEYS: [&str; 27] = [
    "@id",
    "@type",
    "S231:hasInput",
    "S231:hasOutput",
    "S231:hasParameter",
    "S231:hasConstant",
    "S231:containsBlock",
    "S231:hasInstance",
    "S231:isConnectedTo",
    "S231:isOfDataType",
    "S231:label",
    "S231:accessSpecifier",
    "S231:value",
    "S231:min",
    "S231:max",
    "S231:nominal",
    "S231:unit",
    "S231:quantity",
    "S231:displayUnit",
    "S231:isFinal",
    "S231:isArray",
    "S231:numberDimensions",
    "S231:sizeOfDimensions",
    "S231:hasFmuPath",
    "S231:isConditionalComponent",
    "S231:conditionalExpression",
    "S231:isReplaceable",
];

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NodeVisitor)
    }
}

/// A `@graph` node: every modeled key at most once and absent ones at their defaults, every other
/// key in [`Node::other`].
struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("struct Node")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        let mut node = empty_node();
        let mut other = Vec::new();
        let mut seen: u32 = 0;
        while let Some(key) = map.next_key_seed(Key { names: &NODE_KEYS })? {
            let index = match key {
                Field::Named(index) => index,
                Field::Other(key) => {
                    other.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
                    continue;
                }
            };
            if seen & (1 << index) != 0 {
                return Err(de::Error::duplicate_field(NODE_KEYS[index]));
            }
            seen |= 1 << index;
            read_field(&mut node, index, &mut map)?;
        }
        node.other = JsonMembers::from_written(other);
        Ok(node)
    }
}

/// Read the value of the modeled key `NODE_KEYS[index]` into its field of `node`.
fn read_field<'de, A: MapAccess<'de>>(
    node: &mut Node,
    index: usize,
    map: &mut A,
) -> Result<(), A::Error> {
    match index {
        0 => node.id = map.next_value()?,
        1 => node.r#type = map.next_value()?,
        2 => node.has_input = map.next_value()?,
        3 => node.has_output = map.next_value()?,
        4 => node.has_parameter = map.next_value()?,
        5 => node.has_constant = map.next_value()?,
        6 => node.contains_block = map.next_value()?,
        7 => node.has_instance = map.next_value()?,
        8 => node.is_connected_to = map.next_value()?,
        9 => node.is_of_data_type = map.next_value()?,
        10 => node.label = map.next_value()?,
        11 => node.access = map.next_value()?,
        12 => node.value = map.next_value()?,
        13 => node.min = map.next_value()?,
        14 => node.max = map.next_value()?,
        15 => node.nominal = map.next_value()?,
        16 => node.unit = map.next_value()?,
        17 => node.quantity = map.next_value()?,
        18 => node.display_unit = map.next_value()?,
        19 => node.is_final = map.next_value()?,
        20 => node.is_array = map.next_value()?,
        21 => node.n_dims = map.next_value()?,
        22 => node.size_dims = map.next_value()?,
        23 => node.fmu_path = map.next_value()?,
        24 => node.is_conditional = map.next_value()?,
        25 => node.cond_expr = map.next_value()?,
        _ => node.is_replaceable = map.next_value()?,
    }
    Ok(())
}

/// Whether `node` writes the modeled key `key`: the field holds what a write does not skip.
/// `false` for a key that is not one of [`NODE_KEYS`].
pub(crate) fn writes_field(node: &Node, key: &str) -> bool {
    let Some(index) = NODE_KEYS.iter().position(|name| *name == key) else {
        return false;
    };
    match index {
        0 => true,
        1 => node.r#type.is_some(),
        2 => !node.has_input.is_empty(),
        3 => !node.has_output.is_empty(),
        4 => !node.has_parameter.is_empty(),
        5 => !node.has_constant.is_empty(),
        6 => !node.contains_block.is_empty(),
        7 => !node.has_instance.is_empty(),
        8 => !node.is_connected_to.is_empty(),
        9 => node.is_of_data_type.is_some(),
        10 => node.label.is_some(),
        11 => node.access.is_some(),
        12 => node.value.is_some(),
        13 => node.min.is_some(),
        14 => node.max.is_some(),
        15 => node.nominal.is_some(),
        16 => node.unit.is_some(),
        17 => node.quantity.is_some(),
        18 => node.display_unit.is_some(),
        19 => node.is_final.is_some(),
        20 => node.is_array.is_some(),
        21 => node.n_dims.is_some(),
        22 => node.size_dims.is_some(),
        23 => node.fmu_path.is_some(),
        24 => node.is_conditional.is_some(),
        25 => node.cond_expr.is_some(),
        _ => node.is_replaceable.is_some(),
    }
}

/// Move the field of the modeled key `key` from `from` to `into`, whose own goes the other way.
/// Nothing moves for a key that is not one of [`NODE_KEYS`].
pub(crate) fn move_field(from: &mut Node, into: &mut Node, key: &str) {
    use std::mem::swap;
    let Some(index) = NODE_KEYS.iter().position(|name| *name == key) else {
        return;
    };
    match index {
        0 => swap(&mut from.id, &mut into.id),
        1 => swap(&mut from.r#type, &mut into.r#type),
        2 => swap(&mut from.has_input, &mut into.has_input),
        3 => swap(&mut from.has_output, &mut into.has_output),
        4 => swap(&mut from.has_parameter, &mut into.has_parameter),
        5 => swap(&mut from.has_constant, &mut into.has_constant),
        6 => swap(&mut from.contains_block, &mut into.contains_block),
        7 => swap(&mut from.has_instance, &mut into.has_instance),
        8 => swap(&mut from.is_connected_to, &mut into.is_connected_to),
        9 => swap(&mut from.is_of_data_type, &mut into.is_of_data_type),
        10 => swap(&mut from.label, &mut into.label),
        11 => swap(&mut from.access, &mut into.access),
        12 => swap(&mut from.value, &mut into.value),
        13 => swap(&mut from.min, &mut into.min),
        14 => swap(&mut from.max, &mut into.max),
        15 => swap(&mut from.nominal, &mut into.nominal),
        16 => swap(&mut from.unit, &mut into.unit),
        17 => swap(&mut from.quantity, &mut into.quantity),
        18 => swap(&mut from.display_unit, &mut into.display_unit),
        19 => swap(&mut from.is_final, &mut into.is_final),
        20 => swap(&mut from.is_array, &mut into.is_array),
        21 => swap(&mut from.n_dims, &mut into.n_dims),
        22 => swap(&mut from.size_dims, &mut into.size_dims),
        23 => swap(&mut from.fmu_path, &mut into.fmu_path),
        24 => swap(&mut from.is_conditional, &mut into.is_conditional),
        25 => swap(&mut from.cond_expr, &mut into.cond_expr),
        _ => swap(&mut from.is_replaceable, &mut into.is_replaceable),
    }
}

/// Make each edge `node` holds as an empty list [`OneOrMany::None`]: what reading the node back
/// from what it writes gives, since a write skips an empty edge.
pub(crate) fn drop_empty_edges(node: &mut Node) {
    for edge in [
        &mut node.has_input,
        &mut node.has_output,
        &mut node.has_parameter,
        &mut node.has_constant,
        &mut node.contains_block,
        &mut node.has_instance,
        &mut node.is_connected_to,
    ] {
        if edge.is_empty() {
            *edge = OneOrMany::None;
        }
    }
}

/// A node that writes nothing: every field at the default an absent key takes.
fn empty_node() -> Node {
    Node {
        id: String::new(),
        r#type: None,
        has_input: OneOrMany::None,
        has_output: OneOrMany::None,
        has_parameter: OneOrMany::None,
        has_constant: OneOrMany::None,
        contains_block: OneOrMany::None,
        has_instance: OneOrMany::None,
        is_connected_to: OneOrMany::None,
        is_of_data_type: None,
        label: None,
        access: None,
        value: None,
        min: None,
        max: None,
        nominal: None,
        unit: None,
        quantity: None,
        display_unit: None,
        is_final: None,
        is_array: None,
        n_dims: None,
        size_dims: None,
        fmu_path: None,
        is_conditional: None,
        cond_expr: None,
        is_replaceable: None,
        other: JsonMembers::new(),
    }
}

impl<'de> Deserialize<'de> for IriRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(IriRefVisitor)
    }
}

/// A reference object: `@id` exactly once, every other key kept, the last of a repeated one
/// winning.
struct IriRefVisitor;

impl<'de> Visitor<'de> for IriRefVisitor {
    type Value = IriRef;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("struct IriRef")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<IriRef, A::Error> {
        let mut id: Option<String> = None;
        let mut other = Vec::new();
        while let Some(key) = map.next_key_seed(Key { names: &["@id"] })? {
            match key {
                Field::Named(_) => {
                    if id.is_some() {
                        return Err(de::Error::duplicate_field("@id"));
                    }
                    id = Some(map.next_value()?);
                }
                Field::Other(key) => {
                    other.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
                }
            }
        }
        let id = id.ok_or_else(|| de::Error::missing_field("@id"))?;
        Ok(IriRef {
            id,
            other: JsonMembers::from_written(other),
        })
    }
}

impl<'de> Deserialize<'de> for Context {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ContextVisitor)
    }
}

/// The untagged arms of [`Context`] in their order: a map, a list, a string.
struct ContextVisitor;

impl<'de> Visitor<'de> for ContextVisitor {
    type Value = Context;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(NO_CONTEXT)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Context, A::Error> {
        let mut entries = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, JsonText>()? {
            entries.push((key.into_boxed_str(), value));
        }
        Ok(Context::Map(JsonMembers::from_written(entries)))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Context, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = seq.next_element::<JsonText>()? {
            entries.push(entry);
        }
        Ok(Context::List(exact(entries)))
    }

    fn visit_str<E: de::Error>(self, iri: &str) -> Result<Context, E> {
        Ok(Context::Iri(iri.to_owned()))
    }

    fn visit_string<E: de::Error>(self, iri: String) -> Result<Context, E> {
        Ok(Context::Iri(iri))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Context, E> {
        Err(E::custom(NO_CONTEXT))
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Context, E> {
        Err(E::custom(NO_CONTEXT))
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Context, E> {
        Err(E::custom(NO_CONTEXT))
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Context, E> {
        Err(E::custom(NO_CONTEXT))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Context, E> {
        Err(E::custom(NO_CONTEXT))
    }
}

impl<'de> Deserialize<'de> for CxfDocument {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(DocumentVisitor)
    }
}

/// The top-level object: `@context` and `@graph` each exactly once (`@context` reported first
/// when both are missing), every other key kept, the last of a repeated one winning.
struct DocumentVisitor;

impl<'de> Visitor<'de> for DocumentVisitor {
    type Value = CxfDocument;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("struct CxfDocument")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<CxfDocument, A::Error> {
        const NAMES: [&str; 2] = ["@context", "@graph"];
        let mut context: Option<Context> = None;
        let mut graph: Option<Vec<Node>> = None;
        let mut other = Vec::new();
        while let Some(key) = map.next_key_seed(Key { names: &NAMES })? {
            match key {
                Field::Named(0) => {
                    if context.is_some() {
                        return Err(de::Error::duplicate_field(NAMES[0]));
                    }
                    context = Some(map.next_value()?);
                }
                Field::Named(_) => {
                    if graph.is_some() {
                        return Err(de::Error::duplicate_field(NAMES[1]));
                    }
                    graph = Some(map.next_value()?);
                }
                Field::Other(key) => {
                    other.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
                }
            }
        }
        let context = context.ok_or_else(|| de::Error::missing_field(NAMES[0]))?;
        let graph = graph.ok_or_else(|| de::Error::missing_field(NAMES[1]))?;
        Ok(CxfDocument {
            context,
            graph,
            other: JsonMembers::from_written(other),
        })
    }
}
