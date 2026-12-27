//! The refusals of the state surface, the execution manifest they compare, and the checks and the
//! commit a restore makes of either form of a state. The process-local form is in
//! `state_checkpoint.rs`, the durable one in `state_snapshot.rs`.

use std::sync::Arc;

use oce_blocks::{BlockKind, FramePeriod};
use oce_graph::blob::EngineVersion;
use oce_model::{Dir, Value, enum_descriptor};

use crate::engine::Engine;
use crate::error::OcError;
use crate::program_identity::NamedProgram;
use crate::state_snapshot::EngineStateSnapshot;

pub(crate) const FORMAT_REVISION: u32 = 1;
pub(crate) const EXECUTION_ABI_REVISION: u32 = 1;
pub(crate) const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;

/// The state words of every model `oce-graph` admits (at most [`oce_graph::MAX_STATE_WORDS`], 8
/// bytes each = 32 MiB) leave at least 32 MiB of a snapshot's [`MAX_SNAPSHOT_BYTES`] for the
/// connector values. A program whose manifest fits in as many bytes needs less than 19 MiB of
/// them: a connector takes at most 9 bytes of a snapshot and at least 31 of a manifest.
const _: () = assert!(
    (oce_graph::MAX_STATE_WORDS as u64) * 8 + 32 * 1024 * 1024 <= MAX_SNAPSHOT_BYTES,
    "MAX_STATE_WORDS must leave 32 MiB of a snapshot for connector values"
);

pub(crate) use crate::state_snapshot::StatePortability as Portability;

/// Typed failures from checkpoint or snapshot capture, decoding, state restore, the export of a
/// program manifest and run-seed conversion ([`Self::NotPristine`]).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EngineStateError {
    /// A structurally valid continuation contained non-finite live numeric state.
    #[error("numeric restore fault at {}: {fault}", crate::error::display_subject(.subject.as_deref()))]
    #[non_exhaustive]
    Numeric {
        /// Authored IRI of the instance, when present.
        subject: Option<std::sync::Arc<str>>,
        /// First invalid live observation, relative to the target executable.
        fault: crate::NumericFault,
    },
    /// A frame unwound during staging or evaluation. Frames, `get_output`, `watch` and state
    /// capture refuse until a successful reload or compatible full restore.
    #[error("a previous frame unwound during evaluation; reload or restore known-good state")]
    FrameTainted,
    /// Capture or restore was requested before a model loaded successfully.
    #[error("no model is loaded")]
    NoLoadedModel,
    /// Capture or restore was requested while tune-at-rest edits were pending.
    #[error("engine has pending parameter edits")]
    PendingParameterEdits,
    /// The model lacks stable state identity or a registered state contract.
    ///
    /// A load refuses a model no durable snapshot can be taken of with it, as
    /// [`OcError::State`] (issue #817), so a model that loads is eligible
    /// for a durable snapshot.
    #[error("model is ineligible for state capture at '{subject}': {detail}")]
    #[non_exhaustive]
    IneligibleModel {
        /// First block, connector, enum, or parameter that makes capture ineligible.
        subject: String,
        /// Human-readable reason.
        detail: String,
    },
    /// The bytes of a snapshot or of a program manifest exceed the fixed resource cap.
    ///
    /// A load refuses a program whose manifest or snapshot would, as [`OcError::Validate`], and no
    /// run can lengthen either. So only bytes handed to a decoder get here, the export of a
    /// program whose `String` parameter a host has lengthened, and a resume with a text too long
    /// to have a length in the format.
    #[error("state snapshot or program manifest is {actual_bytes} bytes; maximum is {max_bytes}")]
    #[non_exhaustive]
    SnapshotTooLarge {
        /// Actual encoded or supplied byte count.
        actual_bytes: u64,
        /// Maximum accepted byte count.
        max_bytes: u64,
    },
    /// The fixed header names an unsupported wire-format revision.
    #[error("unsupported format revision {revision} of a state snapshot or program manifest")]
    #[non_exhaustive]
    UnsupportedFormat {
        /// Unsupported revision from the byte stream.
        revision: u32,
    },
    /// The fixed header names another engine version than this build's. A snapshot restores, and a
    /// program manifest is read, only by the version that wrote it; no later field is read.
    #[error(
        "state snapshot or program manifest written by engine {}.{}.{}; this build is {}.{}.{}",
        .found.major, .found.minor, .found.patch,
        .expected.major, .expected.minor, .expected.patch
    )]
    #[non_exhaustive]
    EngineVersionMismatch {
        /// The six version bytes of the header, as major, minor and patch.
        found: EngineVersion,
        /// This build's engine version.
        expected: EngineVersion,
    },
    /// Bytes violate the structural or canonical encoding contract. A load, and a resume with
    /// edits, refuse with it at offset 0 a program whose own manifest would.
    #[error(
        "malformed or non-canonical state snapshot or program manifest at byte {offset}: {detail}"
    )]
    #[non_exhaustive]
    MalformedSnapshot {
        /// Byte offset where validation first proves the problem.
        offset: u64,
        /// Human-readable reason.
        detail: String,
    },
    /// The integrity trailer differs from the checksum of the preceding bytes.
    #[error(
        "integrity mismatch in a state snapshot or program manifest: expected {expected}, found {found}"
    )]
    #[non_exhaustive]
    IntegrityMismatch {
        /// Checksum recomputed from the stream.
        expected: u128,
        /// Checksum carried in the trailer.
        found: u128,
    },
    /// The state was captured with another declared frame period than the target engine has. Every
    /// restore makes this check before it compares the programs, also for a program without a moving
    /// window, so that one rule covers all of them.
    ///
    /// Start the target with the period the state was captured with
    /// ([`crate::EngineOptions::frame_period`]), or start the program cold.
    #[error(
        "frame periods differ: the state's is {}, the target engine's is {}",
        period_text(.snapshot), period_text(.target)
    )]
    #[non_exhaustive]
    FramePeriodMismatch {
        /// The period of the snapshot or the checkpoint, `None` when none was declared.
        snapshot: Option<FramePeriod>,
        /// The period of the target engine, `None` when none was declared.
        target: Option<FramePeriod>,
    },
    /// The state belongs to another program than the target engine's: other blocks, parameters,
    /// wires, order or input domains, or the same under another engine version.
    ///
    /// The identities say that the programs differ and not where. The comparison of their manifests
    /// names the first difference ([`crate::ProgramManifest::compare`]).
    #[error("state belongs to program {snapshot}, target is program {target}")]
    #[non_exhaustive]
    ProgramMismatch {
        /// The program the snapshot or the checkpoint was taken in.
        snapshot: Box<NamedProgram>,
        /// The program the target engine holds.
        target: Box<NamedProgram>,
    },
    /// Two programs differ at a named place ([`crate::ProgramManifest::compare`]), or a snapshot
    /// has another execution-state ABI revision than this build.
    ///
    /// A restore returns it too for bytes that claim the target's program and do not have its
    /// shape: another placement, value count or value type. No engine writes such bytes.
    #[error("incompatible execution at '{subject}': snapshot={snapshot}, target={target}")]
    #[non_exhaustive]
    IncompatibleExecution {
        /// First named manifest subject that differs.
        subject: String,
        /// Snapshot-side value summary.
        snapshot: String,
        /// Target-side value summary.
        target: String,
    },
    /// A target-bound snapshot was presented on another architecture or operating system.
    #[error(
        "target-bound state snapshot requires {snapshot_arch}/{snapshot_os}, target is {target_arch}/{target_os}"
    )]
    #[non_exhaustive]
    TargetDomainMismatch {
        /// Architecture encoded by the snapshot.
        snapshot_arch: String,
        /// Operating system encoded by the snapshot.
        snapshot_os: String,
        /// Architecture of this build.
        target_arch: String,
        /// Operating system of this build.
        target_os: String,
    },
    /// The buffer a host lent for a snapshot is shorter than the snapshot. Nothing was written.
    #[error("snapshot buffer is {given} bytes; the snapshot takes {needed}")]
    #[non_exhaustive]
    BufferTooSmall {
        /// The snapshot's length ([`crate::EngineCheckpoint::snapshot_len`]).
        needed: usize,
        /// The length of the buffer.
        given: usize,
    },
    /// Durable restore was attempted after the target crossed a mutation boundary.
    #[error("durable restore target has already crossed a mutation boundary")]
    DurableTargetAdvanced,
    /// Run-seed conversion requires a pristine load with no live frame artifacts.
    #[error("engine is not pristine for run-seed conversion")]
    NotPristine,
    /// A block state region violates its class-specific invariant.
    #[error("invalid state for block '{block}': {detail}")]
    #[non_exhaustive]
    InvalidBlockState {
        /// Stable block key rendered for diagnostics.
        block: String,
        /// Human-readable invariant failure.
        detail: String,
    },
}

/// A declared period in seconds, or that there is none, as [`oce_graph::blob::BlobError`] says it.
fn period_text(period: &Option<FramePeriod>) -> String {
    period.map_or_else(
        || "not declared".to_owned(),
        |period| format!("{:?} s", period.seconds()),
    )
}

/// A block's identity in an execution manifest.
///
/// The paths are shared with the loaded graph, so the key that every one of a block's ports and
/// wires carries in a manifest is a pointer, not a copy of the block's IRI: a block named by
/// many connector keys costs its IRI once however many keys name it (issue #811). The keys
/// compare and encode as the text they hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BlockKey {
    Authored(Arc<str>),
    PassThrough {
        input_path: Arc<str>,
        output_path: Arc<str>,
    },
}

impl BlockKey {
    pub(crate) fn subject(&self) -> String {
        match self {
            Self::Authored(value) => value.to_string(),
            Self::PassThrough {
                input_path,
                output_path,
            } => format!("{input_path} -> {output_path}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum WireDir {
    In,
    Out,
}

impl From<Dir> for WireDir {
    fn from(value: Dir) -> Self {
        match value {
            Dir::In => Self::In,
            Dir::Out => Self::Out,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectorKey {
    pub(crate) owner: BlockKey,
    pub(crate) direction: WireDir,
    pub(crate) port_index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WireValueType {
    Real,
    Integer,
    Boolean,
    String,
    Enum(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WireValue {
    Real(u64),
    Integer(i64),
    Boolean(bool),
    String(String),
    Enum { class_path: String, ordinal: u32 },
}

impl WireValue {
    pub(crate) fn from_value(value: &Value) -> Result<Self, EngineStateError> {
        Ok(match value {
            Value::Real(value) => Self::Real(value.to_bits()),
            Value::Integer(value) => Self::Integer(*value),
            Value::Boolean(value) => Self::Boolean(*value),
            Value::String(value) => Self::String(value.to_string()),
            Value::Enum { class, ordinal } => {
                let descriptor =
                    enum_descriptor(*class).ok_or_else(|| EngineStateError::IneligibleModel {
                        subject: format!("enum-class#{}", class.0),
                        detail: "enum class has no canonical reverse descriptor".into(),
                    })?;
                Self::Enum {
                    class_path: descriptor.class_path.to_owned(),
                    ordinal: *ordinal,
                }
            }
        })
    }

    pub(crate) fn value_type(&self) -> WireValueType {
        match self {
            Self::Real(_) => WireValueType::Real,
            Self::Integer(_) => WireValueType::Integer,
            Self::Boolean(_) => WireValueType::Boolean,
            Self::String(_) => WireValueType::String,
            Self::Enum { class_path, .. } => WireValueType::Enum(class_path.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EnumManifestEntry {
    pub(crate) class_path: String,
    pub(crate) members: Vec<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BlockManifestEntry {
    pub(crate) key: BlockKey,
    pub(crate) class_path: String,
    pub(crate) kind: BlockKind,
    pub(crate) state_revision: u32,
    pub(crate) state_len: u64,
    pub(crate) params: Vec<(String, WireValue)>,
    pub(crate) inputs: Vec<ConnectorKey>,
    pub(crate) outputs: Vec<ConnectorKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectorManifestEntry {
    pub(crate) key: ConnectorKey,
    /// Shared with the connector, so the inputs a boundary input drives, which all carry its
    /// IRI, hold it once between them (issue #811).
    pub(crate) path: Arc<str>,
    pub(crate) declaration_order: u32,
    pub(crate) value_type: WireValueType,
    /// Shared with the connector's attributes, which §7.10 unification may have propagated to
    /// many connectors from one.
    pub(crate) unit: Option<Arc<str>>,
    /// Shared as `unit` is.
    pub(crate) quantity: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExecutionManifest {
    pub(crate) portability: Portability,
    pub(crate) enums: Vec<EnumManifestEntry>,
    pub(crate) blocks: Vec<BlockManifestEntry>,
    pub(crate) connectors: Vec<ConnectorManifestEntry>,
    pub(crate) connections: Vec<(ConnectorKey, ConnectorKey)>,
    pub(crate) schedule: Vec<BlockKey>,
    pub(crate) connector_order: Vec<ConnectorKey>,
    pub(crate) driver_of: Vec<(ConnectorKey, ConnectorKey)>,
    pub(crate) state_slots: Vec<(BlockKey, u64, u64)>,
    pub(crate) external_inputs: Vec<ConnectorKey>,
    pub(crate) boundary_outputs: Vec<(String, ConnectorKey)>,
    pub(crate) input_definitions: Vec<crate::state_io::InputManifestEntry>,
}

impl Engine {
    /// Capture canonical durable continuation bytes for the loaded executable model.
    ///
    /// Persistence, build qualification, authentication, freshness, generation fencing and actuator
    /// ownership remain host-owned; this method performs no store call or evaluation. Every success
    /// has passed the walk that [`EngineStateSnapshot::from_bytes`] makes; capture never returns an
    /// unparseable artifact.
    /// After a frame unwind, capture refuses with [`EngineStateError::FrameTainted`] so a partial
    /// transition cannot become a durable continuation.
    ///
    /// This is [`Self::checkpoint`] and [`crate::EngineCheckpoint::to_snapshot`] in one call, and
    /// refuses what either refuses. A host that must not spend the time to encode between two frames makes
    /// the two calls itself, the second on another thread. One that must not allocate keeps a
    /// checkpoint and a buffer ([`Self::checkpoint_into`],
    /// [`crate::EngineCheckpoint::write_snapshot`]).
    pub fn state_snapshot(&self) -> Result<EngineStateSnapshot, OcError> {
        Ok(self.checkpoint()?.to_snapshot()?)
    }

    /// The length in bytes of every snapshot of the loaded program, before any is captured.
    ///
    /// It is the same before the first frame, after it and after any number of frames. Only a load
    /// and a [`Self::resume`] with edits can change it, the second because a parameter can size a
    /// block's state. So a host asks once after either and sizes its buffers and its storage. The
    /// answer comes from the program's record in constant time.
    ///
    /// # Errors
    /// [`EngineStateError::NoLoadedModel`], and [`EngineStateError::PendingParameterEdits`]
    /// between a `set_param` and the `resume` that folds it in, inside [`OcError::State`].
    ///
    /// ```
    /// use oce_api::Engine;
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// let mut engine = Engine::new();
    /// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
    /// let length = engine.state_snapshot_len()?;
    /// assert_eq!(engine.state_snapshot()?.as_bytes().len(), length);
    /// # Ok(())
    /// # }
    /// ```
    pub fn state_snapshot_len(&self) -> Result<usize, OcError> {
        self.capture_preconditions()?;
        Ok(self.program()?.snapshot_len())
    }

    /// Continue a durable snapshot in a freshly loaded compatible engine.
    ///
    /// The host verifies its authenticated build/deployment envelope before decoding the bytes.
    /// The target must not have accepted a frame, dirty-parameter resume, or either restore since
    /// successful load. Preparation, refusal and clean resume leave this window open. Full
    /// validation precedes commit; every returned error preserves the engine. No
    /// evaluation or persistence call occurs. Panic/allocation failure and external effects are excluded.
    ///
    /// # Errors
    /// All inside [`OcError::State`], in this order:
    /// - [`EngineStateError::NoLoadedModel`], [`EngineStateError::PendingParameterEdits`], and
    ///   [`EngineStateError::DurableTargetAdvanced`] if the target is no longer fresh.
    /// - [`EngineStateError::TargetDomainMismatch`] for a target-bound snapshot of another
    ///   architecture or operating system.
    /// - [`EngineStateError::IncompatibleExecution`] for another execution-state ABI revision.
    /// - [`EngineStateError::FramePeriodMismatch`] for a snapshot captured with another declared
    ///   frame period, or with one where the target has none.
    /// - [`EngineStateError::ProgramMismatch`] for a snapshot of another program.
    /// - [`EngineStateError::IncompatibleExecution`] and [`EngineStateError::InvalidBlockState`]
    ///   for a payload that is not of the program's shape, or that a block's own contract refuses.
    /// - In Checked mode, [`EngineStateError::Numeric`] for a non-finite value in the incoming
    ///   state.
    pub fn restore_state(&mut self, snapshot: &EngineStateSnapshot) -> Result<(), OcError> {
        self.restore_preconditions(true)?;
        let prepared = self.prepare_restore(snapshot)?;
        self.commit_restore(prepared);
        Ok(())
    }

    pub(crate) fn capture_preconditions(&self) -> Result<(), EngineStateError> {
        if !self.loaded {
            return Err(EngineStateError::NoLoadedModel);
        }
        if self.params_dirty {
            return Err(EngineStateError::PendingParameterEdits);
        }
        Ok(())
    }

    pub(crate) fn restore_preconditions(&self, durable: bool) -> Result<(), EngineStateError> {
        self.capture_preconditions()?;
        if durable && !self.durable_restore_ready {
            return Err(EngineStateError::DurableTargetAdvanced);
        }
        Ok(())
    }

    /// The state `snapshot` holds, checked against this engine. The declared period comes before the
    /// program, so that a refusal names the cause, and the program before the payload: a snapshot
    /// of another one says nothing about this engine's connectors. The counts come before the first
    /// value, so nothing is reserved for a payload of another size.
    fn prepare_restore(
        &self,
        snapshot: &EngineStateSnapshot,
    ) -> Result<PreparedRestore, EngineStateError> {
        let parts = &snapshot.parts;
        check_target_domain(&snapshot.placement)?;
        if parts.execution_revision != EXECUTION_ABI_REVISION {
            return Err(crate::state_diagnostics::incompatible(
                "execution-state ABI revision",
                &parts.execution_revision,
                &EXECUTION_ABI_REVISION,
            ));
        }
        let target = self.program()?;
        target.check_frame_period(parts.frame_period)?;
        target.check_identity(parts.identity, snapshot.model_id())?;
        // The identity covers the placement, so only forged bytes disagree here.
        if snapshot.placement != target.placement {
            return Err(crate::state_diagnostics::incompatible(
                "arithmetic portability",
                &snapshot.placement,
                &target.placement,
            ));
        }
        target.check_value_count(parts.value_count)?;
        target.check_word_count(parts.word_count())?;
        // Every entry is replaced: the order is a permutation of the target's connectors.
        let mut values = vec![Value::Boolean(false); target.connector_count()];
        let mut incoming = parts.values(&snapshot.bytes);
        for dense in target.dense_order() {
            let value = incoming.read()?;
            let want = self.model.connectors[dense].value_type;
            values[dense] = value.of_type(want).ok_or_else(|| {
                crate::state_diagnostics::incompatible_text(
                    &format!(
                        "connector {}",
                        crate::state_manifest::connector_subject(&self.model, dense)
                    ),
                    value.type_name(),
                    &format!("{want:?}"),
                )
            })?;
        }
        self.prepare_payload(
            values,
            parts.words(&snapshot.bytes).collect(),
            parts.state_t,
            parts.prev_t,
            parts.skipped,
        )
    }

    /// The checks a restore makes of a run's values, words and clock once their program is known
    /// to be this engine's, whichever form they came in. `values` are in dense connector order.
    pub(crate) fn prepare_payload(
        &self,
        values: Vec<Value>,
        words: Vec<u64>,
        state_t: f64,
        prev_t: Option<f64>,
        skipped: f64,
    ) -> Result<PreparedRestore, EngineStateError> {
        validate_payload(self, &values, &words, state_t, prev_t, skipped)?;
        // A clock beyond the frame-time limit would refuse every later frame; refuse it here.
        if state_t.abs() > crate::MAX_FRAME_TIME_MAGNITUDE {
            return invalid_global("model time exceeds MAX_FRAME_TIME_MAGNITUDE");
        }
        if self.checked.is_some() {
            oce_graph::frame::Candidate::check_restore(
                &self.model,
                &self.blocks,
                &self.state,
                &words,
                &values,
            )
            .map_err(|fault| EngineStateError::Numeric {
                subject: self.numeric_subject(fault),
                fault,
            })?;
        }
        Ok(PreparedRestore {
            values,
            words,
            state_t,
            prev_t,
            skipped,
        })
    }

    pub(crate) fn commit_restore(&mut self, prepared: PreparedRestore) {
        self.state.values = prepared.values;
        self.state.words = prepared.words;
        self.state.t = prepared.state_t;
        self.prev_t = prepared.prev_t;
        self.skipped = prepared.skipped;
        self.durable_restore_ready = false;
        self.frame_tainted = false;
    }
}

/// A checked run state, ready to replace an engine's.
pub(crate) struct PreparedRestore {
    values: Vec<Value>,
    words: Vec<u64>,
    state_t: f64,
    prev_t: Option<f64>,
    skipped: f64,
}

/// The checks of a run's state that need the loaded program: its shape, its clock and every
/// block's own words. A capture makes them of the live state before it copies it, and a restore of
/// the state that comes in, so what one gives out the other takes.
///
/// It allocates nothing but its refusals when there is a previous time. Without one it allocates
/// a word image to compare with what the blocks initialize.
pub(crate) fn validate_payload(
    engine: &Engine,
    values: &[Value],
    words: &[u64],
    state_t: f64,
    prev_t: Option<f64>,
    skipped: f64,
) -> Result<(), EngineStateError> {
    if values.len() != engine.model.connectors.len() {
        return invalid_global("connector value count differs from loaded model");
    }
    for (connector, value) in engine.model.connectors.iter().zip(values) {
        if connector.value_type != value.value_type() {
            return invalid_global("connector value type differs from loaded model");
        }
        if let Value::Enum { class, ordinal } = value {
            let descriptor =
                enum_descriptor(*class).ok_or_else(|| EngineStateError::InvalidBlockState {
                    block: "<connector arena>".into(),
                    detail: format!("enum class {} has no descriptor", class.0),
                })?;
            if *ordinal == 0 || *ordinal as usize > descriptor.members.len() {
                return invalid_global("enum ordinal is outside its declared class");
            }
        }
    }
    if words.len() != engine.state.words.len() {
        return invalid_global("state word count differs from loaded model");
    }
    if !state_t.is_finite() {
        return invalid_global("model time is not finite");
    }
    // No call moves the total off zero yet, and no block reads it (issue #1164, recorded
    // decision): a run that claims to have skipped an interval is not one this engine can continue.
    if skipped.to_bits() != 0.0f64.to_bits() {
        return invalid_global("skipped total must be +0.0: this engine cannot skip an interval");
    }
    match prev_t {
        None => {
            let mut expected = vec![0; words.len()];
            for slot in &engine.state.slots {
                let block_index = slot.block.0 as usize;
                engine.blocks[block_index].init_state(
                    &mut expected[slot.offset..slot.offset + slot.len],
                    &engine.model.blocks[block_index].params,
                );
            }
            if expected != words {
                return invalid_global("pre-first-tick words differ from block init_state output");
            }
        }
        Some(prev_t) => {
            if !prev_t.is_finite() || prev_t.to_bits() != state_t.to_bits() {
                return invalid_global(
                    "previous tick time must be finite and bit-equal to model time",
                );
            }
            for slot in &engine.state.slots {
                let block_index = slot.block.0 as usize;
                let block = &engine.blocks[block_index];
                if block.kind() != BlockKind::Stateful || block.state_contract_revision() == 0 {
                    return Err(EngineStateError::IneligibleModel {
                        subject: crate::state_manifest::block_subject(engine, block_index),
                        detail: "stateful block has no registered state-contract revision".into(),
                    });
                }
                let end = slot.offset.checked_add(slot.len).ok_or_else(|| {
                    EngineStateError::InvalidBlockState {
                        block: crate::state_manifest::block_subject(engine, block_index),
                        detail: "state slot offset overflow".into(),
                    }
                })?;
                let region = words.get(slot.offset..end).ok_or_else(|| {
                    EngineStateError::InvalidBlockState {
                        block: crate::state_manifest::block_subject(engine, block_index),
                        detail: "state slot exceeds the word arena".into(),
                    }
                })?;
                block
                    .validate_state(region, state_t, prev_t)
                    .map_err(|detail| EngineStateError::InvalidBlockState {
                        block: crate::state_manifest::block_subject(engine, block_index),
                        detail,
                    })?;
            }
        }
    }
    Ok(())
}

pub(crate) fn invalid_global<T>(detail: &str) -> Result<T, EngineStateError> {
    Err(EngineStateError::InvalidBlockState {
        block: "<engine>".into(),
        detail: detail.into(),
    })
}

fn check_target_domain(portability: &Portability) -> Result<(), EngineStateError> {
    let Portability::TargetBound { arch, os } = portability else {
        return Ok(());
    };
    let target_arch = std::env::consts::ARCH;
    let target_os = std::env::consts::OS;
    if arch == target_arch && os == target_os {
        Ok(())
    } else {
        Err(EngineStateError::TargetDomainMismatch {
            snapshot_arch: crate::state_diagnostics::bounded_text(arch),
            snapshot_os: crate::state_diagnostics::bounded_text(os),
            target_arch: target_arch.into(),
            target_os: target_os.into(),
        })
    }
}

pub(crate) fn enforce_size(actual: usize) -> Result<(), EngineStateError> {
    if u64::try_from(actual).unwrap_or(u64::MAX) > MAX_SNAPSHOT_BYTES {
        return Err(too_large(actual));
    }
    Ok(())
}

/// The refusal of a length, or of a count no field of the format can hold.
pub(crate) fn too_large(actual: usize) -> EngineStateError {
    EngineStateError::SnapshotTooLarge {
        actual_bytes: u64::try_from(actual).unwrap_or(u64::MAX),
        max_bytes: MAX_SNAPSHOT_BYTES,
    }
}
