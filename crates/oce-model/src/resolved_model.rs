//! Plain-data projection of a loaded model: the resolved-model DTOs a host persists.
//!
//! These types are the durable, serde-serializable view of the flat [`crate::ModelGraph`] that the
//! engine facade computes at load and returns to the host. They live in the core model crate,
//! not in the storage port or the facade, because of the dependency direction: the facade
//! (`oce-api`) must never depend on the storage port (`oce-store`), and the storage port must
//! never depend on the facade. Both depend on this crate, so `oce-api` returns these values from
//! its load entry points and `oce-store` re-exports them unchanged as the DTOs its ports take.
//! Nothing here refers to a database type, an adapter handle or an `Arc<dyn …>`; the engine's
//! tick never reads them.

use crate::{Attrs, EnumClassId, ValueType};
use alloc::{string::String, sync::Arc, vec::Vec};
use serde::{Deserialize, Serialize};
/// Effective native signal bounds. Real endpoints are binary64 bits to keep
/// the two zero spellings distinct. Output bounds are descriptive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalDomain {
    /// Optional finite inclusive endpoints in computation units.
    Real {
        /// Lower binary64 bits.
        min: Option<u64>,
        /// Upper binary64 bits.
        max: Option<u64>,
    },
    /// Inclusive exact Integer endpoints after defaults.
    Integer {
        /// Lower endpoint.
        min: i64,
        /// Upper endpoint.
        max: i64,
    },
    /// No numeric bounds.
    Boolean,
    /// Legal ordinals are one through `last` for this class only.
    Enumeration {
        /// Native class.
        class: EnumClassId,
        /// Last legal ordinal.
        last: usize,
    },
}

impl SignalDomain {
    /// Native connector domain after propagation. Returns `None` for metadata-only or invalid attributes.
    #[must_use]
    pub fn effective(ty: ValueType, attrs: &Attrs) -> Option<Self> {
        Some(match ty {
            ValueType::Real => {
                let a = attrs.as_real()?;
                Self::Real {
                    min: a.min.map(f64::to_bits),
                    max: a.max.map(f64::to_bits),
                }
            }
            ValueType::Integer => {
                let a = attrs.as_integer()?;
                Self::Integer {
                    min: a.min(),
                    max: a.max(),
                }
            }
            ValueType::Boolean => Self::Boolean,
            ValueType::Enum(class) => Self::Enumeration {
                class,
                last: crate::enum_descriptor(class)?.members.len(),
            },
            ValueType::String => return None,
        })
    }
}

/// A stable semantic domain key for any storable element — the IRI/dotted-path identity from
/// CDL/CXF (FRAME §2). It is database-free and **never** carries an adapter handle (Part 1 §1).
///
/// The text is shared: cloning a key copies a pointer, never the text, so a key that many
/// records name (a fanned-out output's point in every [`ConnectionDto`] it drives, a block in
/// every [`PointDto`] it owns) is held once however many name it (issue #811). It compares,
/// hashes and serializes as the text alone, exactly as an owned string would, so the
/// serialized bytes of every DTO are those of a key held as `Box<str>`.
///
/// ```compile_fail,E0616
/// use oce_model::resolved_model::DomainKey;
/// let key = DomainKey::new("urn:ahu");
/// let _ = key.0;
/// ```
///
/// ```
/// use oce_model::resolved_model::DomainKey;
/// let key = DomainKey::new("urn:ahu");
/// assert_eq!(key.as_str(), "urn:ahu");
/// ```
#[derive(Clone, Default, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct DomainKey(Arc<str>);

impl DomainKey {
    /// Construct a domain key from any string-like value. Copies the text once; clones of the
    /// result share it.
    pub fn new(s: impl Into<Arc<str>>) -> Self {
        Self(s.into())
    }
    /// Borrow the key as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The runtime value of a point or the ground value of a parameter — the store-facing form of the
/// `oce-model` value lattice. DB-free; adapters map it onto their own value union (Part 1 §2).
///
/// Deliberately exhaustive (#367): adapters must explicitly map each persisted variant.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum OcValue {
    /// Boolean.
    Bool(bool),
    /// Integer.
    Int(i64),
    /// Real (IEEE-754 double).
    Real(f64),
    /// Exact-decimal carrier for setpoints that must not suffer binary-float rounding (stored as
    /// a normalized decimal string at the seam).
    Decimal(String),
    /// An enumeration literal, by class IRI + literal name.
    Enum {
        /// The enumeration class IRI.
        type_iri: String,
        /// The literal name.
        literal: String,
    },
    /// A string value.
    String(String),
}

/// Direction of a point.
///
/// Deliberately exhaustive (#367): adapters must explicitly map each persisted variant.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PointDirection {
    /// Input.
    In,
    /// Output.
    Out,
}

/// The signal value type of a point.
///
/// Deliberately exhaustive (#367): adapters must explicitly map each persisted variant.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PointValueType {
    /// Real.
    Real,
    /// Integer.
    Int,
    /// Boolean.
    Bool,
    /// Enumeration in the given native class, never an Integer carrier.
    Enum(EnumClassId),
}

impl PointValueType {
    /// Project a signal type without admitting metadata-only strings.
    #[must_use]
    pub fn signal(ty: ValueType) -> Option<Self> {
        Some(match ty {
            ValueType::Boolean => Self::Bool,
            ValueType::Real => Self::Real,
            ValueType::Integer => Self::Int,
            ValueType::Enum(class) => Self::Enum(class),
            ValueType::String => return None,
        })
    }
}

/// Signal class by direction and native type; independent of installation.
///
/// Deliberately exhaustive (#367): adapters must explicitly map each persisted variant.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PointType {
    /// Analog input.
    Ai,
    /// Analog output.
    Ao,
    /// Digital input.
    Di,
    /// Digital output.
    Do,
    /// Enumerated input.
    Ei,
    /// Enumerated output.
    Eo,
}

/// The kind of a resolved block class.
///
/// Deliberately exhaustive (#367): adapters must explicitly map each persisted variant.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BlockKind {
    /// Built-in elementary block.
    Elementary,
    /// User-defined composite block.
    Composite,
    /// Extension / FMI block (surfaced as an unresolved external in v1).
    Extension,
}

/// A resolved block-class DTO.
///
/// Literal construction is part of the API (#367): hosts assemble these shared interchange records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockClassDto {
    /// The class IRI (UNIQUE identity).
    pub class_iri: String,
    /// Elementary / composite / extension.
    pub kind: BlockKind,
    /// Whether this is a library class.
    pub is_library: bool,
    /// Opaque class shape (JSON); adapters may index it.
    pub shape_json: String,
}

/// A resolved block-instance DTO. Parameters are typed properties on the block (D5).
///
/// Literal construction is part of the API (#367): hosts assemble these shared interchange records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockInstanceDto {
    /// The `instance_path` identity.
    pub key: DomainKey,
    /// The instantiated class IRI.
    pub class_iri: String,
    /// Ground parameter values.
    pub params: Vec<(String, OcValue)>,
    /// Long-tail CDL config blob (JSON).
    pub config_json: String,
}

/// A resolved point (connector) DTO carrying effective (post-propagation) metadata, resolved
/// once at ingest (OBC §7.7.5/§7.11/§7.17.1).
///
/// Literal construction is part of the API (#367): hosts assemble these shared interchange records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PointDto {
    /// The connector dotted-path identity.
    pub key: DomainKey,
    /// All original child endpoints, in expanded IRI order. A lowered direct
    /// wire has no original child endpoint.
    pub endpoints: Vec<crate::interface::Endpoint>,
    /// Exact inclusive bounds, with native class for enumerations.
    pub domain: SignalDomain,
    /// Input or output.
    pub direction: PointDirection,
    /// Real/Int/Bool.
    pub value_type: PointValueType,
    /// Direction and native signal class.
    pub point_type: PointType,
    /// OBC §7.17.1 physical quantity.
    pub quantity: Option<String>,
    /// SI computation unit.
    pub unit: Option<String>,
    /// Presentation-only display unit (never affects computation).
    pub display_unit: Option<String>,
    /// Human-readable description.
    pub description: Option<String>,
    /// Write-time alias-normalized text for fuzzy match.
    pub search_text: Option<String>,
    /// Brick/Haystack marker-tag set as JSON.
    pub tags_json: Option<String>,
    /// Optional point-description embedding.
    pub embedding: Option<Vec<f32>>,
}

/// Stable root interface rebuilt on load, without local connector or slot IDs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventoryDto {
    /// Expanded root, never a computation hash.
    pub root: DomainKey,
    /// Explicit root request only.
    pub settings: Option<crate::interface::RootSettings>,
    /// Expanded-IRI order, including unused and undriven subjects.
    pub declarations: Vec<DeclarationDto>,
}

/// Durable declaration and exact executable roles. Join connector keys in
/// `links` to the edition's points; reconstruct evidence from ordered records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeclarationDto {
    /// Expanded subject.
    pub key: DomainKey,
    /// Root direction.
    pub direction: crate::Dir,
    /// Native effective domain. Metadata-only subjects have no signal domain.
    pub domain: Option<SignalDomain>,
    /// Explicit subject settings only.
    pub settings: Option<crate::interface::PortSettings>,
    /// All original target endpoint keys or the driver key, including direct wires.
    pub links: Vec<DomainKey>,
    /// Mandatory complete-frame key.
    pub required: bool,
    /// Boundary receipt key.
    pub receipt: bool,
    /// Distinct driver for an elided output, otherwise absent.
    pub driver: Option<DomainKey>,
    /// Selected by the root request.
    pub listed: bool,
    /// Source evidence in original order.
    pub records: Vec<crate::interface::SemanticRecord>,
}

/// A connection (output→input) DTO.
///
/// Literal construction is part of the API (#367): hosts assemble these shared interchange records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionDto {
    /// The driving output connector.
    pub from_point: DomainKey,
    /// The driven input connector.
    pub to_point: DomainKey,
}

/// A fully resolved sequence model ready to schedule — the durable projection of the flat
/// `oce-model` graph (D1). Self-contained and serde-serializable so any adapter can persist it.
///
/// Literal construction is part of the API (#367): hosts assemble these shared interchange records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolvedModel {
    /// Root inventory for this edition; absent for hand-built flat graphs.
    pub inventory: Option<InventoryDto>,
    /// Identity of this loaded sequence model.
    pub model_id: DomainKey,
    /// open-control's own model-format version.
    pub schema_rev: u32,
    /// Block classes.
    pub classes: Vec<BlockClassDto>,
    /// Block instances.
    pub blocks: Vec<BlockInstanceDto>,
    /// Points (connectors).
    pub points: Vec<PointDto>,
    /// Connections.
    pub connections: Vec<ConnectionDto>,
    /// `(parent CdlBlock, child CdlBlock)` containment pairs.
    pub containment: Vec<(DomainKey, DomainKey)>,
}
