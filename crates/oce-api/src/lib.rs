#![forbid(unsafe_code)]
//! `oce-api` — the primary embeddable host facade for the Open Control Engine
//! (`08-embeddable-api-and-performance.md`). [`catalog()`] and [`contract_descriptors`] expose
//! independent host metadata; [`class_ports()`] and [`class_metadata()`] add the resolved port names,
//! class descriptions and settable flags an authoring tool needs, and [`enumerations()`] the
//! enumeration and Integer constant-package table, outside the revision-1 catalog. The supported `oce-blocks::catalog()` remains a companion surface. The `open-control-engine` umbrella name is reserved for a
//! future release; nothing is published to crates.io yet.
//!
//! # Posture (binding, FRAME §6)
//!
//! Library-only, synchronous, in-process, `#![forbid(unsafe_code)]`, edition 2024, rust 1.97.1,
//! **no async runtime, no server**. The host owns transport, TLS, authN/Z, multi-tenancy,
//! off-host durability, and metrics export.
//!
//! # Pure engine, host-owned durability
//!
//! [`Engine`] is a plain struct: plain data in, plain data out. It has no storage backend, no type
//! parameter and no dependency on the storage port, so the **only build has no database**
//! (D-OWNER-1). [`Engine::load_cxf`] returns a [`LoadedModel`] beside the [`LoadReport`]: the
//! resolved-model projection and the IO inventory as owned data. A host that wants durability
//! persists that value itself, through an app-side adapter behind the `oce-store` port; the engine
//! never calls it. No backend-specific type ever escapes this facade (R-API-8).
//! For independent runs from one pristine load, use [`Engine::into_run_seed`] and
//! [`RunSeed::fresh_engine`]. The seed is process-local and stores no run state.
//!
//! # Module layout
//!
//! The public surface is split across internal modules and re-exported **flat** here, so every path
//! stays `oce_api::Foo` (R-PUB-1/4): `engine` (the
//! [`Engine`] handle + load/core), `error` ([`OcError`]), `loading` ([`LoadReport`],
//! [`LoadedModel`]),
//! `params` (the live parameter table), `frame` (complete typed execution), `io` (the typed IO
//! inventory), and `observations` / `watch` (latest-state, non-receipt output inspection).
//!
//! [`Engine::load_cxf`] runs the end-to-end CXF ingest pipeline (resolve → validate → BUILD).
//! Execution is exclusively [`Engine::prepare_frame`] followed by consuming
//! [`Engine::execute_frame`], or its slot-indexed twin [`Engine::execute_slots`] over a
//! [`FrameSlots`] map resolved once by [`Engine::frame_slots`]; both run the one core frame driver.
//! [`CompletedFrame`] is the immutable committed boundary-output receipt; [`SlotFrame`] borrows the
//! same outputs from the engine. The facade also provides latest-state `get_output` / `watch`, the
//! live parameter table (`get_param` / `set_param` / `set_params` / `halt` / `resume` / `mode`), and
//! the typed IO inventory (`io` / `io_summary` / `point_list`). Executable ingest is CXF only; there is no source Modelica or
//! semantic-template loader. [`Engine::io`] exposes all connector rows; [`Engine::point_list`]
//! selects executable root declarations only on explicit opt-in. Hosts filter by controlled device.

// The in-crate tests read integration-test support files in place, which name this crate
// `oce_api`.
#[cfg(test)]
extern crate self as oce_api;

#[cfg(oce_state_verification)]
#[path = "../../../tests/state_verification.rs"]
pub mod state_verification;

mod admission;
mod blob;
mod blob_summary;
mod catalog;
mod catalog_adapter;
mod catalog_json;
mod catalog_rules;
mod class_ports;
mod compatibility;
mod content_id;
mod contracts;
mod diagnostics;
mod engine;
mod engine_options;
mod enumerations;
mod error;
mod execution_mode;
mod export;
mod frame;
mod frame_inputs;
mod frame_slots;
/// Compile-time PyO3 binding-shape guards (R-API-PY-1..8). A non-test module so a frozen surface
/// drift fails the normal `cargo build`, not only the release-gate test run.
mod guards;
mod input_policy;
mod io;
pub use oce_semantics::engineering;
mod loading;
mod observations;
mod parameter_limits;
mod params;
mod program_identity;
mod program_manifest;
mod projection;
mod replay;
mod replay_codec;
mod replay_descriptor;
mod replay_wire;
mod run_seed;
pub mod semantic;
mod snapshot_fit;
mod stable_hash;
mod state;
mod state_checkpoint;
mod state_codec;
mod state_diagnostics;
mod state_framing;
mod state_io;
mod state_key_order;
mod state_manifest;
mod state_manifest_codec;
mod state_manifest_validation;
mod state_program;
mod state_snapshot;
mod state_wire;
mod topology;
mod watch;

pub use admission::MAX_CXF_BYTES;
pub use blob::CompiledBlob;
pub use blob_summary::{BlobClass, BlobInstance, BlobSummary, inspect_blob};
pub use catalog::{
    CATALOG_JSON, CATALOG_SCHEMA_REVISION, CatalogDefault, CatalogEntry, CatalogParamDefault,
    CatalogPort, CatalogPortKind, CatalogPortNaming, CatalogValueKind, catalog, catalog_content_id,
    catalog_to_json,
};
pub use catalog_rules::CatalogRule;
pub use class_ports::{
    ClassMetadata, ClassParameter, ClassPort, ClassPorts, ClassPortsBudget, ClassPortsError,
    PARAM_COL_PLACEHOLDER, PARAM_INDEX_PLACEHOLDER, PARAM_ROW_PLACEHOLDER, class_metadata,
    class_ports, param_element_name,
};
pub use compatibility::{CatalogContentId, CompatibilityDescriptor, CompatibilityMismatch};
pub use content_id::{ContentId, ContentIdError, ContentIdParseError};
pub use contracts::{ContractDescriptor, ContractDomain, contract_descriptors};
pub use diagnostics::{
    DIAGNOSTIC_SCHEMA_REVISION, DiagnosticKey, DiagnosticReceipt, DiagnosticRecord,
    DiagnosticSeverity, DiagnosticStage, DiagnosticSubject, ExportReceipt, LoadReceipt,
    OperationFailure,
};
pub use engine::Engine;
pub use engine_options::EngineOptions;
pub use enumerations::{
    EnumClassId, EnumerationClass, EnumerationKind, MemberValue, enumeration, enumeration_by_id,
    enumeration_by_iri, enumeration_by_path, enumeration_class_path, enumeration_member_value,
    enumeration_types, enumerations,
};
pub use error::{LoadErrorContext, OcError, OcResult};
pub use execution_mode::ExecutionMode;
pub use export::{ExportIncomplete, ExportReport};
pub use frame::{CompletedFrame, PreparedInputFrame};
pub use frame_inputs::InputDefinition;
pub use frame_slots::{FrameSlots, SlotFrame};
pub use oce_graph::frame::{
    CheckedLoadError, NumericExpression, NumericFault, NumericKind, NumericOrigin, NumericPass,
    NumericSite,
};
pub use run_seed::RunSeed;
// The HostTick v1 time limit and the non-finite input policy are the core frame driver's own
// (`oce_graph::frame`), re-exported so the facade names no second copy.
pub use io::{
    DeclarationView, IoClass, IoInventory, IoSummary, KeyRoles, PointDirection, PointInfo,
    PointValueType, SignalDomain,
};
pub use loading::{LoadReport, LoadedModel};
pub use observations::{AssertEvent, AssertLevel};
pub use oce_blocks::RuntimeWarningCode;
/// The checked frame period a host declares, in seconds, and why a value is not one. An engine
/// takes it at construction ([`EngineOptions::frame_period`]). Its snapshots and checkpoints carry
/// it, and a compiled-schedule blob records it ([`BlobSummary::frame_period`]).
pub use oce_blocks::{FramePeriod, FramePeriodError};
/// This build's engine version: the major, minor and patch of the workspace version that the core
/// crates and `oce-api` share (`workspace.package.version`). A pre-release or build suffix is
/// dropped, so `0.5.0-rc.1` and `0.5.0` are the same engine version.
///
/// Every compiled-schedule blob ([`CompiledBlob`]), state snapshot ([`EngineStateSnapshot`]) and
/// program manifest ([`ProgramManifest`]) this build writes carries this value in its header. Each
/// decoder accepts only this value: any other version is refused with
/// [`BlobError::EngineVersionMismatch`] or [`EngineStateError::EngineVersionMismatch`], whose
/// `expected` field is this constant. A host that stores one of them can record this value's three
/// fields beside it. That tells, without parsing a header, an error or a version string, which
/// stored bytes this build will refuse by version. A match predicts only that check: the
/// integrity, program identity and restore checks can still refuse the bytes.
///
/// It is a release version, not a build identity: two builds of one version, from different
/// compilers, features or targets, carry the same value. It is also not the compatibility
/// descriptor's `oce-api-version` ([`CompatibilityDescriptor::oce_api_version`]), which is the
/// full package version string, suffix included.
pub use oce_graph::blob::ENGINE_VERSION;
/// Re-export of the compiled-schedule blob refusal type and its fault vocabularies, so a host
/// matches [`OcError::Blob`] without a direct `oce-graph` dependency (GitHub #400).
/// [`EngineVersion`] is also what [`EngineStateError::EngineVersionMismatch`] reports: a blob and a
/// state snapshot record the same version and each is accepted only by the engine that wrote it.
pub use oce_graph::blob::{
    BlobError, ConnectionFault, ConnectorFault, EncodeFault, EngineVersion, InputFault,
    InstanceField, MalformedFault, OutputFault, ScheduleFault,
};
pub use oce_graph::frame::{MAX_FRAME_TIME_MAGNITUDE, NonFiniteInputPolicy};
pub use parameter_limits::{ParameterLimits, WorkedOutLimit, parameter_limits};
pub use params::{
    ParamAttrs, ParamRefusal, ParamRefusalCause, ParamTable, RefusedParams, ResumeReport, RunMode,
    SetParamsReport,
};
pub use program_identity::{NamedProgram, ProgramIdentity};
pub use program_manifest::ProgramManifest;
pub use replay::{MAX_REPLAY_BYTES, ReplayContentId, ReplayError, ReplayExactness, ReplayRecord};
pub use state::EngineStateError;
pub use state_checkpoint::EngineCheckpoint;
pub use state_snapshot::{EngineStateSnapshot, StatePortability};
pub use topology::{
    DeclaredInput, DeclaredOutput, PassThroughPair, Topology, TopologyBlock, TopologyConnection,
};

/// Re-export of the two namespaces the loader reads the QUDT schema property `hasUnit` in, the
/// one the modelica-json translations bind `qudt` to (`#`) and the one QUDT publishes (`/`), so
/// a second reader accepts the bindings the loader does (issue #631).
pub use oce_cxf::QUDT_SCHEMA_NAMESPACES;
/// Re-export of the two namespaces the loader reads a QUDT unit IRI in, the one modelica-json
/// binds `unit` to (`#`) and the one QUDT publishes (`/`) (issue #631).
pub use oce_cxf::QUDT_UNIT_NAMESPACES;
/// Re-export of the CXF reader's closed unit table: `(QUDT unit local name, Modelica unit string)`,
/// 25 entries sorted by local name, the inverse of modelica-json's unit table less the two entries
/// whose QUDT identifier names another unit (issue #631, design note
/// `docs/design/unit-spellings.md`, decision 2). The loader reads a `unit` or `displayUnit` written
/// as an IRI node through it, so `{"@id": "unit:K"}` is the unit string `K`. It is here so a second
/// reader above the facade (the authoring importer, the vocabulary generator) reads units from
/// this table and never from a copy of it.
pub use oce_cxf::QUDT_UNITS;
/// Re-export of the loader's unit lookup: the unit string an absolute IRI stands for under
/// [`QUDT_UNITS`] and the S231 fallback, or `None` when the closed table does not map it (issue
/// #631). The caller expands the IRI against its document's `@context` first; two readers that
/// hand this the same IRI get the same answer, and a string it returns is never blank and never
/// carries whitespace or a CXF invisible character. Allocates nothing, never panics.
pub use oce_cxf::unit_of_iri;
/// Shared CXF input policy and the narrower Unicode category check.
pub use oce_cxf::{is_cxf_invisible, is_format_or_control};

/// Re-export of the diagnostic code vocabulary: the type of [`Diagnostic::code`], so a host
/// matches a refusal's code (for example [`ClassPortsError::InvalidParameters`]) as
/// `oce_api::DiagCode` without a direct `oce-diag` dependency. `DiagCode::as_str` is the stable
/// spelling.
pub use oce_diag::DiagCode;
/// Re-export of the shared diagnostic type: the element type of [`LoadReport::warnings`], so a
/// binder owns it as `oce_api::Diagnostic`.
pub use oce_diag::Diagnostic;
/// Re-export of the two values that a finding about a replaced parameter value carries: the type of
/// [`Diagnostic::replaced()`] and of [`DiagnosticRecord::replaced()`].
pub use oce_diag::ReplacedValue;
/// Render an identifier for a diagnostic, using the reader's 512-byte limit before escaping
/// invisible characters. Use the original identifier for lookup and identity comparisons.
pub use oce_diag::quoted_identifier;
/// Re-export of the plain-data resolved-model DTOs carried by [`LoadedModel`] (`08` §11 R-PUB-1).
/// They are defined in `oce-model` so that this facade and the storage port share them without
/// depending on each other; no storage trait or backend type is ever re-exported here.
pub use oce_model::resolved_model;
/// Flat re-exports of the two resolved-model names a host meets first: the model identity carried
/// by [`LoadReport::model_id`] and the projection carried by [`LoadedModel::model`].
pub use oce_model::resolved_model::{DomainKey, ResolvedModel};
/// Re-export of the `oce-model` value/IO types the frozen surface is typed in (R-PUB-1: `oce-api`
/// is the single public surface). A binder names `oce_api::Value` / `oce_api::ConnectorId` /
/// `oce_api::ValueType` — never a second direct `oce-model` dependency. These are the engine's value
/// types (`01` §3), explicitly whitelisted by R-PUB-1; no database type is ever re-exported (R-API-8).
pub use oce_model::{ConnectorId, Value, ValueType};

#[cfg(test)]
mod assert_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validation_bypass_tests;
