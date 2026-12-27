//! The program manifest: everything a [`ProgramIdentity`] stands for, spelled out for a host that
//! wants to know what differs between two programs.
//!
//! The frame is `state_framing.rs`'s, with its own magic. The body is the model id, cut as in a
//! snapshot so that the two compare equal, and the canonical manifest behind its length. The
//! identity is not in the bytes: it is computed from them, so the two cannot disagree.
//!
//! An engine does not hold a manifest. It assembles one on request, from the loaded model, and
//! hands it out only after the decoder has read it back.

use std::fmt;
use std::sync::Arc;

use crate::engine::Engine;
use crate::error::OcError;
use crate::program_identity::{ProgramIdentity, identify_encoded};
use crate::state::{EXECUTION_ABI_REVISION, EngineStateError, ExecutionManifest};
use crate::state_codec::{MODEL_ID_BYTES, cut_text};
use crate::state_framing::{HEADER_BYTES, PROGRAM_MANIFEST, framed_len};
use crate::state_manifest::{assemble_manifest, compare_manifests};
use crate::state_manifest_codec::{decode_manifest, write_manifest};
use crate::state_wire::{DecodeBudget, Reader, Writer};

/// The names, parameters, wires and orders of one loaded program, exported to compare it with
/// another ([`crate::Engine::program_manifest`]).
///
/// A snapshot carries only its program's identity. When a restore refuses with
/// [`EngineStateError::ProgramMismatch`], the manifests of the two programs say what differs. A
/// host stores one manifest for each program it takes snapshots of, not one with each snapshot, and
/// finds it again by [`Self::identity`], which equals
/// [`crate::EngineStateSnapshot::program_identity`].
///
/// It holds the canonical bytes and the manifest decoded from them, so it costs several times its
/// length. A host that only wants to store it keeps [`Self::as_bytes`]. `Clone` shares both.
///
/// Like a snapshot it is readable by the engine version that wrote it and by no other, and it
/// authenticates nothing.
///
/// ```
/// use oce_api::{Engine, EngineStateError, ProgramManifest};
/// # fn main() -> Result<(), oce_api::OcError> {
/// let mut engine = Engine::new();
/// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
/// let stored = engine.program_manifest()?.as_bytes().to_vec();
///
/// // Later, another program is loaded, and a snapshot of the first one does not fit it.
/// let mut other = Engine::new();
/// let _ = other.load_cxf(include_bytes!("../tests/fixtures/frame_delay.jsonld"))?;
/// let was = ProgramManifest::from_bytes(&stored)?;
/// assert!(matches!(
///     was.compare(&other.program_manifest()?),
///     Err(EngineStateError::IncompatibleExecution { .. })
/// ));
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct ProgramManifest {
    bytes: Arc<[u8]>,
    content: Arc<Content>,
}

/// What the bytes hold.
struct Content {
    execution_revision: u32,
    identity: ProgramIdentity,
    model_id: String,
    manifest: ExecutionManifest,
}

impl fmt::Debug for ProgramManifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgramManifest")
            .field("identity", &self.content.identity)
            .field("model_id", &self.content.model_id)
            .field("blocks", &self.content.manifest.blocks.len())
            .field("connectors", &self.content.manifest.connectors.len())
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

impl ProgramManifest {
    /// Parse the bytes of an exported manifest.
    ///
    /// Checks, in this order: the 64 MiB cap, the shortest possible length, the magic, the format
    /// revision, the engine version, the total length, the corruption checksum, then the canonical
    /// encoding and the consistency of the content. The decoder bounds what it allocates by a
    /// multiple of the input's length. A manifest under another execution-state ABI revision
    /// parses, and [`Self::compare`] tells it apart.
    ///
    /// # Errors
    /// [`EngineStateError::SnapshotTooLarge`], [`EngineStateError::UnsupportedFormat`],
    /// [`EngineStateError::EngineVersionMismatch`] before anything after the version field is read,
    /// [`EngineStateError::IntegrityMismatch`] and [`EngineStateError::MalformedSnapshot`]. Never
    /// panics.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EngineStateError> {
        let content = decode(bytes)?;
        Ok(Self {
            bytes: Arc::from(bytes),
            content: Arc::new(content),
        })
    }

    /// Borrow the bytes to store: the ones [`Self::from_bytes`] accepts.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The identity of the program, computed from the bytes. A snapshot of the program carries the
    /// same one.
    #[must_use]
    pub fn identity(&self) -> ProgramIdentity {
        self.content.identity
    }

    /// The model id, cut to at most 256 bytes as in a snapshot. It is a label for messages and not
    /// part of the identity.
    #[must_use]
    pub fn model_id(&self) -> &str {
        &self.content.model_id
    }

    /// Name the first difference between this program and `other`: `Ok` when a state of one
    /// continues in the other, provided that both engines declared the same frame period. A
    /// manifest does not hold the period, and a restore refuses another one by itself
    /// ([`EngineStateError::FramePeriodMismatch`]).
    ///
    /// The model ids are not compared. The refusal calls this manifest's side `snapshot` and
    /// `other`'s `target`, as a restore does.
    ///
    /// # Errors
    /// [`EngineStateError::IncompatibleExecution`]. Its `subject` names the execution-state ABI
    /// revision, or the block, parameter, connector, schedule or input definition that differs.
    /// Long values in it are cut.
    pub fn compare(&self, other: &Self) -> Result<(), EngineStateError> {
        let (left, right) = (&self.content, &other.content);
        // The manifest does not hold the revision.
        if left.execution_revision != right.execution_revision {
            return Err(crate::state_diagnostics::incompatible(
                "execution-state ABI revision",
                &left.execution_revision,
                &right.execution_revision,
            ));
        }
        compare_manifests(&left.manifest, &right.manifest)
    }

    #[cfg(test)]
    pub(crate) fn content(&self) -> &ExecutionManifest {
        &self.content.manifest
    }
}

impl Engine {
    /// Export the loaded program's manifest: what its identity stands for, to store once beside the
    /// snapshots of the program and to compare with another program's later.
    ///
    /// The manifest is assembled for this call, which costs what the program's names and wires
    /// take. Nothing a run changes is in it, so any time between two frames gives the same bytes.
    ///
    /// # Errors
    /// All inside [`OcError::State`]:
    /// - [`EngineStateError::NoLoadedModel`], and [`EngineStateError::PendingParameterEdits`]
    ///   between a `set_param` and the `resume` that folds it in.
    /// - [`EngineStateError::SnapshotTooLarge`] past 64 MiB. A load refuses such a program, so only
    ///   a `String` parameter that a host lengthened gets there. Snapshots do not hold the
    ///   parameter and keep working.
    /// - [`EngineStateError::MalformedSnapshot`] when the decoder's allocation budget refuses a
    ///   program with very long names.
    pub fn program_manifest(&self) -> Result<ProgramManifest, OcError> {
        self.capture_preconditions()?;
        let program = self.program()?;
        let length = program.export_len();
        crate::state::enforce_size(length)?;
        let manifest = assemble_manifest(&self.manifest_source())?.manifest;
        let bytes = encode(
            EXECUTION_ABI_REVISION,
            program.model_id.as_str(),
            &manifest,
            length,
        )?;
        drop(manifest);
        let content = decode(&bytes)?;
        Ok(ProgramManifest {
            bytes: Arc::from(bytes),
            content: Arc::new(content),
        })
    }
}

/// The length of the export of a program with this model id, whose canonical manifest takes
/// `manifest_len` bytes.
pub(crate) fn export_len(model_id: &str, manifest_len: usize) -> usize {
    framed_len((4 + cut_text(model_id, MODEL_ID_BYTES).len() + 8).saturating_add(manifest_len))
}

/// The bytes of an export, `length` of them ([`export_len`]).
pub(crate) fn encode(
    execution_revision: u32,
    model_id: &str,
    manifest: &ExecutionManifest,
    length: usize,
) -> Result<Vec<u8>, EngineStateError> {
    let model_id = cut_text(model_id, MODEL_ID_BYTES);
    let mut writer = Writer::with_capacity(length);
    crate::state_framing::write_header(
        &mut writer,
        &PROGRAM_MANIFEST,
        execution_revision,
        length.saturating_sub(framed_len(0)),
    );
    writer.string(model_id)?;
    let manifest_len = length.saturating_sub(export_len(model_id, 0));
    writer.u64(manifest_len as u64);
    write_manifest(&mut writer, manifest)?;
    let mut bytes = writer.finish()?;
    let trailer = crate::state_framing::trailer(&bytes);
    bytes.extend_from_slice(&trailer);
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<Content, EngineStateError> {
    let framed = crate::state_framing::open(bytes, &PROGRAM_MANIFEST)?;
    let budget = DecodeBudget::for_input(bytes.len());
    let mut reader = Reader::new(framed.body, HEADER_BYTES as u64, budget.clone());
    let model_id = reader.text(0..=MODEL_ID_BYTES, "model id")?.to_owned();
    let offset = reader.offset();
    let length = reader.u64()?;
    if usize::try_from(length) != Ok(reader.remaining()) {
        return Err(EngineStateError::MalformedSnapshot {
            offset,
            detail: format!("manifest length {length} does not fill the rest of the body"),
        });
    }
    let manifest_offset = reader.offset();
    let manifest_bytes = reader.slice(reader.remaining())?;
    let manifest = decode_manifest(
        manifest_bytes,
        manifest_offset,
        framed.execution_revision,
        budget,
    )?;
    Ok(Content {
        execution_revision: framed.execution_revision,
        identity: identify_encoded(framed.execution_revision, manifest_bytes),
        model_id,
        manifest,
    })
}

#[cfg(test)]
#[path = "program_manifest_tests.rs"]
mod tests;
