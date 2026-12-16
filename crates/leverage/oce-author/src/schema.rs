//! The published JSON Schema of the wire form (decision 8).
//!
//! [`wire_schema`] derives the schema from the wire DTOs with `schemars` (draft 2020-12) and the
//! `class` enumeration from the non-reserved class paths of [`oce_api::catalog`] (and a sequence
//! parameter's `type` enumeration from [`parameter_type_names`]), and writes it
//! with the canonical writer (keys sorted). [`WIRE_SCHEMA`] is the checked-in copy,
//! `schema/sequence.schema.json`; a test regenerates it and compares byte for byte, and only the
//! `OCE_BLESS_AUTHOR` switch rewrites it.
//!
//! Every object is closed (`additionalProperties: false`). Outside the optional `io` extension
//! all properties are required. `anyOf` describes value shapes and requires at least one
//! explicit engineering field. There is no `oneOf`, `allOf`, `pattern` or `minItems`.
//! [`SCHEMA_PROFILE_KEYWORDS`] lists every keyword the profile allows.

use schemars::generate::SchemaSettings;
use schemars::{Schema, SchemaGenerator, json_schema};

use crate::json;
use crate::wire::WireSequence;

/// The checked-in wire-form schema, `schema/sequence.schema.json`.
pub const WIRE_SCHEMA: &str = include_str!("../schema/sequence.schema.json");

/// Every JSON Schema keyword the strict profile allows. A test walks the published schema and
/// refuses any other.
pub const SCHEMA_PROFILE_KEYWORDS: &[&str] = &[
    "$schema",
    "$defs",
    "$ref",
    "title",
    "description",
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "enum",
    "anyOf",
];

/// The non-reserved class paths of the catalog, in catalog order: the `class` enumeration.
#[must_use]
pub fn authorable_class_paths() -> Vec<&'static str> {
    oce_api::catalog()
        .iter()
        .filter(|entry| !entry.reserved)
        .map(|entry| entry.class_path)
        .collect()
}

/// The schema of a block's `class`: a string from the catalog's authorable class paths.
pub(crate) fn class_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "enum": authorable_class_paths(),
    })
}

/// The sequence parameter type names, in table order: `Real`, `Integer`, `Boolean`, then the
/// last segment of every enumeration row of `oce_api::enumeration_types()` (never a constant
/// package; importer note, decision 1).
#[must_use]
pub fn parameter_type_names() -> Vec<&'static str> {
    ["Real", "Integer", "Boolean"]
        .into_iter()
        .chain(oce_api::enumeration_types().map(oce_api::EnumerationClass::type_name))
        .collect()
}

/// The schema of a sequence parameter's `type`: a string from [`parameter_type_names`].
pub(crate) fn parameter_type_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "enum": parameter_type_names(),
    })
}

/// Derive the wire-form schema and write it canonically (sorted keys, two-space indentation, one
/// trailing newline). Deterministic: the bytes depend only on the DTOs and the catalog.
#[must_use]
pub fn wire_schema() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<WireSequence>();
    let mut value = schema.as_value().clone();
    // The DTO skips these values so that only the codec interprets the raw number tokens.
    value["properties"]["io"] = serde_json::json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "generatePointlist": {"type": "boolean"},
            "controlledDevice": {"type": "string"}
        },
        "anyOf": [{"required": ["generatePointlist"]}, {"required": ["controlledDevice"]}]
    });
    value["$defs"]["Boundary"]["properties"]["io"] = serde_json::json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "physical": {"type": "string", "enum": ["sensor", "actuator", "software"]},
            "hardwired": {"type": "boolean"},
            "trend": {
                "type": "object", "additionalProperties": false, "required": ["interval"],
                "properties": {"interval": {"type": "number"}, "enable": {"type": "boolean"}}
            }
        },
        "anyOf": [{"required": ["physical"]}, {"required": ["hardwired"]}, {"required": ["trend"]}]
    });
    json::sorted(&value).to_document()
}
