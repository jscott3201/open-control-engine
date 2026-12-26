//! The durable snapshot: its bytes, their bounded admission and their inspection, separate from the
//! authority to restore.

use std::fmt;
use std::sync::Arc;

use crate::program_identity::ProgramIdentity;
use crate::state::{EngineStateError, FORMAT_REVISION};
use crate::state_codec::{SnapshotParts, cut_text, read_snapshot};

/// Placement restriction encoded by a canonical state snapshot, not numerical qualification.
///
/// Host build/deployment qualification is a separate mandatory precondition. Neither variant
/// authenticates bytes or proves arbitrary-input, cross-build or cross-platform exactness. The
/// retained 21-signal Linux corpus does not relax the conservative 15-class target-bound policy;
/// it is finite-corpus evidence, not a whole-executable or macOS guarantee.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatePortability {
    /// No architecture/OS restriction in this execution ABI's class policy. A restore still
    /// compares the program identity, which covers the whole execution manifest, and then checks
    /// the values, words and clock. This is not universal mathematical equivalence.
    Portable,
    /// At least one class requires the capture architecture and operating system. These are
    /// Rust's `std::env::consts` labels, not a compiler, ABI triple or build identity.
    TargetBound {
        /// Capture architecture, compared exactly at restore.
        arch: String,
        /// Capture operating system, compared exactly at restore.
        os: String,
    },
}

/// Canonical durable bytes for same-loaded-executable continuation in another engine process.
///
/// The bytes hold the state and the identity of its program ([`Self::program_identity`]), not the
/// program's authored names. Their length follows the program and never the run:
/// [`crate::Engine::state_snapshot_len`] states it before any capture. They hold the frame period
/// the engine was constructed for too ([`crate::Engine::declared_frame_period`]), and only an
/// engine with the same one takes them.
///
/// The header names the engine version that wrote the bytes, and [`Self::from_bytes`] accepts
/// only this build's. A version is not a build: the host first authenticates an envelope binding
/// these exact bytes to an approved build and deployment, freshness and generation, which OCE
/// cannot do. Compatibility and the corruption checksum are not permission to actuate.
///
/// `Clone` shares the bytes.
#[derive(Clone)]
pub struct EngineStateSnapshot {
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) placement: StatePortability,
    /// Where everything lies in `bytes`, from the walk that admitted them.
    pub(crate) parts: SnapshotParts,
}

impl fmt::Debug for EngineStateSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineStateSnapshot")
            .field("format_revision", &FORMAT_REVISION)
            .field("model_id_prefix", &cut_text(self.model_id(), 64))
            .field("model_id_bytes", &self.model_id().len())
            .field("connectors", &self.parts.value_count)
            .field("state_words", &self.parts.word_count())
            .field("time", &self.parts.state_t)
            .finish_non_exhaustive()
    }
}

impl EngineStateSnapshot {
    /// Parse one bounded canonical snapshot after the host has verified its sealed envelope.
    ///
    /// Checks, in this order: the 64 MiB cap, the shortest possible length, the magic, the format
    /// revision, the engine version, the total length, the corruption checksum, then every field
    /// of the body against its bounds. Bytes written by another engine
    /// version return [`EngineStateError::EngineVersionMismatch`] before anything after the
    /// version field is read, so [`crate::Engine::restore_state`] never sees them. The field is the
    /// major, minor and patch of the workspace version, like a compiled-schedule blob's; a
    /// pre-release suffix is not recorded. It neither authenticates bytes nor admits a build:
    /// two builds of one version are not told apart. Unknown execution ABI revisions can parse.
    /// Whether the program, the counts, the types and each class's own state fit is checked only by
    /// [`crate::Engine::restore_state`], against the target and before mutation.
    ///
    /// The walk reads each byte a fixed number of times and allocates nothing. Only when all of it
    /// holds are the bytes copied, and for a target-bound snapshot its two short placement texts.
    /// A refusal allocates its message, whose length does not follow the input's. Malformed input
    /// returns [`EngineStateError`], not a caller-input panic; allocation failure and process
    /// termination are outside the contract.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EngineStateError> {
        let parts = read_snapshot(bytes)?;
        let placement = match &parts.placement {
            None => StatePortability::Portable,
            Some((arch, os)) => StatePortability::TargetBound {
                arch: text(bytes, arch.clone()).to_owned(),
                os: text(bytes, os.clone()).to_owned(),
            },
        };
        Ok(Self {
            bytes: Arc::from(bytes),
            placement,
            parts,
        })
    }

    /// Borrow the canonical byte stream without allocation or mutation.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Copy the canonical byte stream to an owned vector, consuming this handle.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes.as_ref().to_vec()
    }

    /// Borrow the encoded placement policy without allocation or panic.
    ///
    /// Inspection is not restore admission, especially for an unknown execution ABI. Always use
    /// [`crate::Engine::restore_state`] on a fresh compatible target after host-envelope approval.
    ///
    /// ```
    /// use oce_api::{EngineStateSnapshot, StatePortability};
    /// fn capture_target(snapshot: &EngineStateSnapshot) -> Option<(&str, &str)> {
    ///     match snapshot.portability() {
    ///         StatePortability::TargetBound { arch, os } => Some((arch, os)),
    ///         _ => None, // Absence of a target restriction is not build approval.
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn portability(&self) -> &StatePortability {
        &self.placement
    }

    /// The identity of the program the state belongs to. A restore into an engine whose program has
    /// another refuses with [`EngineStateError::ProgramMismatch`].
    ///
    /// A host that stores a program's manifest finds the one that belongs to a snapshot by it
    /// ([`crate::ProgramManifest::identity`]). No allocation or panic.
    #[must_use]
    pub fn program_identity(&self) -> ProgramIdentity {
        self.parts.identity
    }

    /// The model id of the captured engine, cut to at most 256 bytes between two characters. It is
    /// a label for messages. A restore does not compare it.
    #[must_use]
    pub fn model_id(&self) -> &str {
        text(&self.bytes, self.parts.model_id.clone())
    }
}

/// A text the walk has checked.
fn text(bytes: &[u8], at: std::ops::Range<usize>) -> &str {
    std::str::from_utf8(&bytes[at]).expect("the walk checked the text")
}
