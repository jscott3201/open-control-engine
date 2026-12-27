#![forbid(unsafe_code)]
//! `oce-store` — **THE SEAM** (FRAME D-OWNER-1). The database-free storage ports a host uses to
//! reach a durable/queryable backend (`06-storage-abstraction-and-selene-adapter.md` Part 1). The
//! engine never calls them: `oce-api` does not depend on this crate, and a host persists the
//! plain-data `LoadedModel` a load returns through these ports itself.
//!
//! This crate defines three object-safe port traits — [`ModelStore`], [`PointStore`],
//! [`SemanticStore`] — an umbrella [`Store`] trait, the plain-Rust DTOs they exchange, and a
//! typed [`StoreError`]. **No type defined here exposes, embeds, or refers to a database type**
//! (R-SEAM-1): no database type name appears in this crate. The execution core never calls
//! these traits on the tick; they are off-tick ports (except [`PointSnapshot::read_resolved`],
//! the single permitted hot-path read). Adapters use named constructors for port records.
//! The store-defined types supporting serde are [`PointSample`], [`EquipmentDto`], [`RelationDto`],
//! [`SemanticPayloadDto`], [`PointStatus`], [`RelationKind`], [`ElementKind`] and [`Durability`].
//!
//! Beside the ports it carries:
//!
//! - [`host`] — the post-load sequence a host runs once after a load
//!   ([`host::persist_loaded_model`]: recover → save the model → validate the input points),
//!   generic over the plain-data load result so this crate never names the facade.
//! - `MemStore` — the in-memory backend, behind the default `mem` feature. Build with
//!   `default-features = false` for the ports, DTOs and [`host`] helper alone.
//!
//! Durable/queryable backends remain app-side adapters behind these ports.

use serde::{Deserialize, Serialize};

pub mod host;
#[cfg(feature = "mem")]
mod memory;
#[cfg(feature = "mem")]
pub use memory::MemStore;

/// The resolved-model DTOs live in `oce-model` so that the engine facade can return them as plain
/// load data without depending on this crate; they are re-exported here unchanged as the shapes
/// the ports exchange.
pub use oce_model::interface::{Physical, PortSettings, RootSettings, TrendCadence, TrendRequest};
pub use oce_model::resolved_model::{
    BlockClassDto, BlockInstanceDto, BlockKind, ConnectionDto, DeclarationDto, DomainKey,
    InventoryDto, OcValue, PointDirection, PointDto, PointType, PointValueType, ResolvedModel,
    SignalDomain,
};

/// The kind of element a [`DomainKey`] identifies. Drives node-label selection in adapters but is
/// itself DB-free. Adapters must return [`StoreError::Unsupported`] for an unrecognized kind,
/// never map it to a known kind.
///
/// ```compile_fail,E0004
/// use oce_store::ElementKind::{self, *};
/// fn classify(kind: ElementKind) {
///     match kind { BlockClass | CdlBlock | Point | Equipment | Zone | Package => () }
/// }
/// ```
///
/// ```
/// use oce_store::ElementKind::{self, *};
/// fn classify(kind: ElementKind) {
///     match kind { BlockClass | CdlBlock | Point | Equipment | Zone | Package => (), _ => () }
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ElementKind {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// A CDL class definition.
    BlockClass,
    /// A CDL block instance (dotted `instance_path`).
    CdlBlock,
    /// One connector instance.
    Point,
    /// A physical/topological device.
    Equipment,
    /// A spatial entity.
    Zone,
    /// A namespace grouping.
    Package,
}

/// Quality/status flags travelling with a runtime point value. This is adapter-owned point state,
/// not the engine-owned continuation bytes returned by `Engine::state_snapshot`.
/// Only [`PointStatus::Ok`] denotes a current and valid value. What other statuses mean for an
/// input is host policy; an unrecognized status is never treated as `Ok`.
///
/// ```
/// use oce_store::PointStatus;
///
/// fn current_and_valid(status: PointStatus) -> bool {
///     matches!(status, PointStatus::Ok)
/// }
///
/// assert!(current_and_valid(PointStatus::Ok));
/// assert!(!current_and_valid(PointStatus::Stale));
/// ```
///
/// ```compile_fail,E0004
/// use oce_store::PointStatus::{self, *};
/// fn inspect(status: PointStatus) {
///     match status { Ok | Stale | Override | Fault | Uninitialized => () }
/// }
/// ```
///
/// ```
/// use oce_store::PointStatus::{self, *};
/// fn inspect(status: PointStatus) {
///     match status { Ok | Stale | Override | Fault | Uninitialized => (), _ => () }
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub enum PointStatus {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Value is current and valid.
    Ok,
    /// Value is stale.
    Stale,
    /// Value is operator-overridden.
    Override,
    /// Value is faulted.
    Fault,
    /// Value has never been written.
    Uninitialized,
}

/// A timestamped, status-tagged point sample written off-tick. The host/engine owns the clock;
/// the seam never invents time (resolves the D7 HLC-ownership item — Part 1 §2).
///
/// ```compile_fail,E0639
/// use oce_store::PointSample;
/// fn copy(sample: PointSample) { let _ = PointSample { ..sample }; }
/// ```
///
/// ```
/// use oce_store::PointSample;
/// fn inspect(sample: PointSample) { let PointSample { .. } = sample; }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PointSample {
    /// The runtime value.
    pub value: OcValue,
    /// The quality/status flag.
    pub status: PointStatus,
    /// Wall-clock of the sample in UNIX nanoseconds.
    pub at_unix_nanos: u64,
}

impl PointSample {
    /// Record a value with its reported status and host-supplied UNIX timestamp in nanoseconds.
    #[must_use]
    pub fn new(value: OcValue, status: PointStatus, at_unix_nanos: u64) -> Self {
        Self {
            value,
            status,
            at_unix_nanos,
        }
    }
}

/// Durability class for a batched point write — the Part 1 surface for the D4/D7 tiered policy.
/// The seam expresses *intent*; the adapter maps it to a concrete durability mechanism.
///
/// Deliberately exhaustive (#367): a new guarantee must force every backend to decide
/// how to honor it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Durability {
    /// Safety-relevant (setpoint/override/command): must be durable-per-commit.
    Critical,
    /// Re-derivable telemetry: may group-commit (a bounded lost-write window is acceptable).
    Telemetry,
}

/// One entry in an off-tick point write batch.
///
/// ```compile_fail,E0639
/// use oce_store::PointWrite;
/// fn copy(write: PointWrite) { let _ = PointWrite { ..write }; }
/// ```
///
/// ```
/// use oce_store::PointWrite;
/// fn inspect(write: PointWrite) { let PointWrite { .. } = write; }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PointWrite {
    /// The point's domain key.
    pub key: DomainKey,
    /// The sample to write.
    pub sample: PointSample,
    /// The durability intent.
    pub durability: Durability,
}

impl PointWrite {
    /// Write `sample` to `key` with an explicit durability intent.
    #[must_use]
    pub fn new(key: DomainKey, sample: PointSample, durability: Durability) -> Self {
        Self {
            key,
            sample,
            durability,
        }
    }
}

/// An equipment (or, in v1, zone) subject node.
///
/// ```compile_fail,E0639
/// use oce_store::EquipmentDto;
/// fn copy(eq: EquipmentDto) { let _ = EquipmentDto { ..eq }; }
/// ```
///
/// ```
/// use oce_store::EquipmentDto;
/// fn inspect(eq: EquipmentDto) { let EquipmentDto { .. } = eq; }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EquipmentDto {
    /// Stable tag/uuid identity.
    pub key: DomainKey,
    /// Subtype (AHU | VAV | Chiller | Zone | …).
    pub subtype: Option<String>,
    /// 223P/Brick/Haystack class tags as JSON.
    pub tags_json: String,
    /// Optional equipment embedding.
    pub embedding: Option<Vec<f32>>,
}

impl EquipmentDto {
    /// Identify a subject with `tags_json` set to `"{}"`, no subtype and no embedding.
    /// Upserting this record may replace the subject's existing tags with the empty object.
    #[must_use]
    pub fn new(key: DomainKey) -> Self {
        Self {
            key,
            subtype: None,
            tags_json: "{}".to_owned(),
            embedding: None,
        }
    }

    /// Set the equipment or zone subtype.
    #[must_use]
    pub fn with_subtype(mut self, subtype: impl Into<String>) -> Self {
        self.subtype = Some(subtype.into());
        self
    }

    /// Supply the adapter's tag JSON verbatim.
    #[must_use]
    pub fn with_tags_json(mut self, tags_json: impl Into<String>) -> Self {
        self.tags_json = tags_json.into();
        self
    }

    /// Attach the equipment's embedding.
    #[must_use]
    pub fn with_embedding(mut self, embedding: Vec<f32>) -> Self {
        self.embedding = Some(embedding);
        self
    }
}

/// A directed semantic/topology relationship type (the seam carries the type as an enum so
/// adapters never see free-form edge labels). Adapters must return [`StoreError::Unsupported`]
/// for an unrecognized kind, never map it to a known edge.
///
/// ```compile_fail,E0004
/// use oce_store::RelationKind::{self, *};
/// fn classify(kind: RelationKind) {
///     match kind { HasPoint | Exposes | Controls | Contains | Feeds | ConnectedTo => () }
/// }
/// ```
///
/// ```
/// use oce_store::RelationKind::{self, *};
/// fn classify(kind: RelationKind) {
///     match kind { HasPoint | Exposes | Controls | Contains | Feeds | ConnectedTo => (), _ => () }
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RelationKind {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Equipment → Point.
    HasPoint,
    /// CdlBlock → Point.
    Exposes,
    /// CdlBlock → Equipment.
    Controls,
    /// Containment hierarchy.
    Contains,
    /// Equipment → Equipment|Zone media flow (223P).
    Feeds,
    /// Point → Point (CDL `connect()`).
    ConnectedTo,
}

/// A directed relationship DTO.
///
/// ```compile_fail,E0639
/// use oce_store::RelationDto;
/// fn copy(rel: RelationDto) { let _ = RelationDto { ..rel }; }
/// ```
///
/// ```
/// use oce_store::RelationDto;
/// fn inspect(rel: RelationDto) { let RelationDto { .. } = rel; }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RelationDto {
    /// Source element.
    pub src: DomainKey,
    /// Destination element.
    pub dst: DomainKey,
    /// Relationship type.
    pub kind: RelationKind,
}

impl RelationDto {
    /// Relate `src` to `dst` in that direction, preserving `kind` for the adapter.
    /// [`SemanticStore::add_relation`] must refuse a kind the adapter does not recognize.
    #[must_use]
    pub fn new(src: DomainKey, dst: DomainKey, kind: RelationKind) -> Self {
        Self { src, dst, kind }
    }
}

/// A raw semantic payload kept for lossless re-emit (OBC §7.17.2).
///
/// ```compile_fail,E0639
/// use oce_store::SemanticPayloadDto;
/// fn copy(payload: SemanticPayloadDto) { let _ = SemanticPayloadDto { ..payload }; }
/// ```
///
/// ```
/// use oce_store::SemanticPayloadDto;
/// fn inspect(payload: SemanticPayloadDto) { let SemanticPayloadDto { .. } = payload; }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SemanticPayloadDto {
    /// The subject element.
    pub subject: DomainKey,
    /// The semantic language, e.g. `"Brick 1.3"`.
    pub language: String,
    /// MIME type (turtle / JSON-LD / plain).
    pub mime: String,
    /// Optional version string.
    pub version: Option<String>,
    /// Verbatim payload.
    pub payload: String,
}

impl SemanticPayloadDto {
    /// Associate verbatim payload text, its language and MIME type with a subject. Version is absent.
    #[must_use]
    pub fn new(
        subject: DomainKey,
        language: impl Into<String>,
        mime: impl Into<String>,
        payload: impl Into<String>,
    ) -> Self {
        Self {
            subject,
            language: language.into(),
            mime: mime.into(),
            version: None,
            payload: payload.into(),
        }
    }

    /// Attach the semantic language version.
    #[must_use]
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }
}

/// A point-list row — the result of the §7.7.5 traversal.
///
/// ```compile_fail,E0639
/// use oce_store::PointListRow;
/// fn copy(row: PointListRow) { let _ = PointListRow { ..row }; }
/// ```
///
/// ```
/// use oce_store::PointListRow;
/// fn inspect(row: PointListRow) { let PointListRow { .. } = row; }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PointListRow {
    /// System/Equipment.
    pub controlled_device: Option<String>,
    /// The point's domain key.
    pub point: DomainKey,
    /// The point name.
    pub name: String,
    /// Native signal class.
    pub point_type: PointType,
    /// Explicit declaration requests, independent of commissioned policy.
    pub settings: Option<PortSettings>,
    /// Description.
    pub description: Option<String>,
}

impl PointListRow {
    /// Identify the point with its requested settings.
    /// The device and description are absent.
    #[must_use]
    pub fn new(
        point: DomainKey,
        name: impl Into<String>,
        point_type: PointType,
        settings: Option<PortSettings>,
    ) -> Self {
        Self {
            controlled_device: None,
            point,
            name: name.into(),
            point_type,
            settings,
            description: None,
        }
    }

    /// Name the controlled equipment or system.
    #[must_use]
    pub fn with_controlled_device(mut self, device: impl Into<String>) -> Self {
        self.controlled_device = Some(device.into());
        self
    }

    /// Supply the human-readable point description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A scored retrieval hit (`score` is always higher-is-better at the seam).
///
/// ```compile_fail,E0639
/// use oce_store::RetrievalHit;
/// fn copy(hit: RetrievalHit) { let _ = RetrievalHit { ..hit }; }
/// ```
///
/// ```
/// use oce_store::RetrievalHit;
/// fn inspect(hit: RetrievalHit) { let RetrievalHit { .. } = hit; }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RetrievalHit {
    /// The matched element.
    pub key: DomainKey,
    /// Normalized higher-is-better score.
    pub score: f64,
}

impl RetrievalHit {
    /// Return a matched element with the adapter's higher-is-better score.
    #[must_use]
    pub fn new(key: DomainKey, score: f64) -> Self {
        Self { key, score }
    }
}

/// A required-point signature element for the Ch.13 reverse `match_template` flow.
///
/// ```compile_fail,E0639
/// use oce_store::TemplatePointReq;
/// fn copy(req: TemplatePointReq) { let _ = TemplatePointReq { ..req }; }
/// ```
///
/// ```
/// use oce_store::TemplatePointReq;
/// fn inspect(req: TemplatePointReq) { let TemplatePointReq { .. } = req; }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TemplatePointReq {
    /// Required physical quantity; `None` matches any quantity.
    pub quantity: Option<String>,
    /// Required value type.
    pub value_type: PointValueType,
    /// Required direction.
    pub direction: PointDirection,
}

impl TemplatePointReq {
    /// Require a value type and direction without restricting the physical quantity.
    #[must_use]
    pub fn new(value_type: PointValueType, direction: PointDirection) -> Self {
        Self {
            quantity: None,
            value_type,
            direction,
        }
    }

    /// Restrict the required point to the named physical quantity.
    #[must_use]
    pub fn with_quantity(mut self, quantity: impl Into<String>) -> Self {
        self.quantity = Some(quantity.into());
        self
    }
}

/// Query selectors for off-tick retrieval (DB-free).
///
/// ```compile_fail,E0004
/// use oce_store::SemanticQuery::{self, *};
/// fn inspect(query: SemanticQuery) {
///     match query { TagContains { .. } | FuzzyText { .. } | Embedding { .. } => () }
/// }
/// ```
///
/// ```
/// use oce_store::SemanticQuery::{self, *};
/// fn inspect(query: SemanticQuery) {
///     match query { TagContains { .. } | FuzzyText { .. } | Embedding { .. } => (), _ => () }
/// }
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum SemanticQuery {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Exact tag containment (Brick/Haystack JSON fragment).
    TagContains {
        /// JSON containment fragment.
        containment_json: String,
    },
    /// Fuzzy point match by free text (BM25 over name + search_text).
    FuzzyText {
        /// Query text.
        query: String,
        /// Top-k.
        k: usize,
    },
    /// Embedding nearest-neighbour discovery.
    Embedding {
        /// Query embedding.
        query: Vec<f32>,
        /// Top-k.
        k: usize,
    },
}

/// An opaque, adapter-defined fast handle for a pre-resolved point. Carries no DB type inside.
///
/// Deliberately mintable (#367): an external adapter creates and round-trips its own handles.
/// Validity is limited to that adapter's mapping from resolution through compatible snapshot reads;
/// no durable, global, cross-adapter, cross-reload, or host-control identity is implied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PointHandle(pub u64);

/// The typed store error model. `Backend`/`Durability`/`Validation` carry a `String` only — a
/// database error type may **never** appear in an `oce-store` signature (Part 1 §3).
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum StoreError {
    /// The requested element was not found.
    #[error("element not found: {key:?}")]
    NotFound {
        /// The key of the element.
        key: DomainKey,
    },
    /// The requested model is not loaded.
    #[error("model not loaded: {key:?}")]
    ModelNotLoaded {
        /// The key of the model.
        key: DomainKey,
    },
    /// A durable write failed; a bounded window may be lost.
    #[error("durable write failed (window may be lost): {detail}")]
    Durability {
        /// What the backend reported.
        detail: String,
    },
    /// A schema/validation check rejected a write at commit time.
    #[error("schema/validation rejected at commit: {detail}")]
    Validation {
        /// What the backend reported.
        detail: String,
    },
    /// A backend error, flattened to a string (never a DB type).
    #[error("backend error: {detail}")]
    Backend {
        /// What the backend reported.
        detail: String,
    },
    /// The backend does not support this store operation.
    #[error("operation unsupported by this backend: {detail}")]
    Unsupported {
        /// What the backend does not support: a name or a sentence.
        detail: &'static str,
    },
    /// The backend does not support the requested retrieval.
    #[error("retrieval unsupported by this backend: {detail}")]
    RetrievalUnsupported {
        /// What the backend does not support: a name or a sentence.
        detail: &'static str,
    },
}

/// Convenience result alias for store operations.
pub type StoreResult<T> = Result<T, StoreError>;

/// Persists and loads RESOLVED sequence models (D1: the flat `oce-model` is the tick truth; this
/// is the durable projection). Off-tick only.
pub trait ModelStore: Send + Sync {
    /// Persist a fully resolved model as a self-contained snapshot artifact.
    ///
    /// # Errors
    /// Returns [`StoreError`] if the write fails or is rejected at commit.
    fn save_model(&self, model: &ResolvedModel) -> StoreResult<()>;

    /// Load a previously saved model by id (e.g. when the host recovers after a restart).
    ///
    /// # Errors
    /// Returns [`StoreError::ModelNotLoaded`] / [`StoreError::Backend`] on failure.
    fn load_model(&self, model_id: &DomainKey) -> StoreResult<ResolvedModel>;

    /// List the ids of all persisted models.
    ///
    /// # Errors
    /// Returns [`StoreError`] on backend failure.
    fn list_models(&self) -> StoreResult<Vec<DomainKey>>;

    /// Drop a model and all its projected elements.
    ///
    /// # Errors
    /// Returns [`StoreError`] on backend failure.
    fn delete_model(&self, model_id: &DomainKey) -> StoreResult<()>;
}

/// Reads/writes runtime point values + status. Resolution and writes are off-tick; a store-backed
/// control tick calls [`PointStore::snapshot`] once and then [`PointSnapshot::read_resolved`] for
/// its resolved inputs. This typed point channel does not carry engine continuation snapshot bytes.
pub trait PointStore: Send + Sync {
    /// Pre-resolve a set of domain keys into opaque fast handles for the hot read path. Called
    /// once at model load.
    ///
    /// # Errors
    /// Returns [`StoreError`] on backend failure.
    fn resolve_points(&self, keys: &[DomainKey]) -> StoreResult<Vec<PointHandle>>;

    /// Acquire a consistent, cheap-to-read snapshot of current point state — one per tick.
    ///
    /// # Errors
    /// Returns [`StoreError`] on backend failure.
    fn snapshot(&self) -> StoreResult<Box<dyn PointSnapshot>>;

    /// Batch-write runtime point samples off-tick, honoring [`Durability`]. Returns the count of
    /// samples accepted into the durable path — for [`Durability::Critical`], the count made durable
    /// on return; for [`Durability::Telemetry`], the count accepted pending the next `flush`/`commit`
    /// (§4.1 "Durability ordering"). The in-memory default accepts all and durabilizes none (§5 R-6),
    /// so it returns the full batch length.
    /// An accepted sample's [`PointStatus`] is stored and returned unchanged, even if the
    /// adapter does not recognize it; only [`PointStatus::Ok`] denotes a current, valid value.
    ///
    /// # Errors
    /// Returns [`StoreError::Durability`] if a critical write is not durably committed.
    fn write_points(&self, batch: &[PointWrite]) -> StoreResult<usize>;
}

/// A consistent, immutable view of point state for the duration of one tick. Read-only, lock-free.
pub trait PointSnapshot: Send {
    /// O(1) read of a pre-resolved point handle — the only call the hot path makes.
    fn read_resolved(&self, handle: PointHandle) -> Option<PointSample>;
    /// Fallback read by key (slower; off-tick / diagnostics).
    fn read_by_key(&self, key: &DomainKey) -> Option<PointSample>;
}

/// Equipment/point/tag graph queries + retrieval (D5). Entirely off-tick.
pub trait SemanticStore: Send + Sync {
    /// Upsert an equipment/zone subject node.
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot store semantic graph nodes.
    fn upsert_equipment(&self, eq: &EquipmentDto) -> StoreResult<()>;

    /// Add a directed relationship.
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot store semantic graph edges
    /// or does not recognize the relation kind. Never map an unknown kind to a known edge.
    fn add_relation(&self, rel: &RelationDto) -> StoreResult<()>;

    /// Store a raw semantic payload for lossless re-emit.
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot store semantic payloads.
    fn put_semantic_payload(&self, p: &SemanticPayloadDto) -> StoreResult<()>;

    /// Fetch all semantic payloads for a subject.
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot query semantic payloads.
    fn get_semantic_payloads(&self, subject: &DomainKey) -> StoreResult<Vec<SemanticPayloadDto>>;

    /// §7.7.5 point list — a graph traversal (Equipment -HAS_POINT-> Point WHERE in_pointlist).
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot serve the point-list traversal.
    fn point_list(&self, controlled_device: Option<&str>) -> StoreResult<Vec<PointListRow>>;

    /// Off-tick retrieval (tag containment / fuzzy text / vector).
    ///
    /// # Errors
    /// Return [`StoreError::RetrievalUnsupported`] for a selector the backend cannot serve,
    /// including an unrecognized [`SemanticQuery`] variant.
    fn retrieve(&self, q: &SemanticQuery) -> StoreResult<Vec<RetrievalHit>>;

    /// Ch.13 reverse flow: find equipment whose point signature matches a template signature.
    /// A requirement with [`TemplatePointReq::quantity`] set to `None` matches any quantity.
    ///
    /// # Errors
    /// Returns [`StoreError::Unsupported`] if the backend cannot serve template matching.
    fn match_template(&self, required_points: &[TemplatePointReq]) -> StoreResult<Vec<DomainKey>>;
}

/// Crash-safety hooks a durable adapter implements; the in-memory default no-ops them (`06` §4.1,
/// D4 / D7). All hooks are **off-tick** — the control tick never calls them — and DB-free (no
/// backend type appears). The library prescribes only this contract + the per-write [`Durability`]
/// intent; *how* durability is achieved (WAL, snapshot cadence, fsync, lost-write window) is wholly
/// the adapter's concern.
///
/// **Durability ordering (normative, `06` §4.1):** `write_points` with [`Durability::Critical`] is
/// self-durabilizing (durable the instant it returns `Ok`); [`Durability::Telemetry`] samples and
/// all model/semantic mutations are accepted on the call but become durable only at the next
/// `flush` (telemetry tier) or `commit` (the full set + atomic-visibility barrier).
pub trait Durable: Send + Sync {
    /// Make every write accepted since the last `commit` durable and atomically visible (the model
    /// writes, the semantic mutations, and any not-yet-flushed `Telemetry` samples). `Critical`
    /// samples are already durable from `write_points`. The in-memory default returns `Ok(())`.
    ///
    /// # Errors
    /// Returns [`StoreError::Durability`] / [`StoreError::Backend`] if the durable commit fails.
    fn commit(&self) -> StoreResult<()>;

    /// Flush only the pending group-committed (`Telemetry`) point writes to stable storage now.
    /// `Critical` writes are already durable on return from `write_points`. The in-memory default
    /// no-ops.
    ///
    /// # Errors
    /// Returns [`StoreError::Durability`] / [`StoreError::Backend`] if the flush fails.
    fn flush(&self) -> StoreResult<()>;

    /// Recover durable state on (re)open: rehydrate persisted models, the `domain_key → handle`
    /// map, and the last durable runtime point state, then truncate/replay any uncommitted tail per
    /// the adapter's policy. Runs once before the first tick. The in-memory default returns `Ok(())`
    /// (there is no persistent state — the live maps are the only state).
    ///
    /// # Errors
    /// Returns [`StoreError::Backend`] if recovery fails.
    fn recover(&self) -> StoreResult<()>;
}

/// The umbrella a host-side backend implements: all three ports + the durability hooks; the blanket impl makes any type satisfying the parts a `Store` automatically.
pub trait Store: ModelStore + PointStore + SemanticStore + Durable + Send + Sync {}
impl<T> Store for T where T: ModelStore + PointStore + SemanticStore + Durable + Send + Sync {}
