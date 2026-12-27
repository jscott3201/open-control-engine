//! The identity of a loaded program: one SHA-256 over what decides whether a run's state can
//! continue in it.

use std::fmt;

use oce_graph::blob::ENGINE_VERSION;
use sha2::{Digest, Sha256};

use crate::state::{EngineStateError, ExecutionManifest};
use crate::state_manifest_codec::write_manifest;
use crate::state_wire::Writer;

/// Which program a state belongs to: the SHA-256 over the execution-state ABI revision, the engine
/// version and the canonical bytes of the program's manifest.
///
/// Two engines have equal identities when a state of one continues in the other: the same blocks,
/// parameters, wires, schedule, boundary and input domains, under the same engine version. The
/// model id, the execution mode and the name of the file a program came from do not count.
/// Neither does the declared frame period ([`crate::Engine::declared_frame_period`]): a restore
/// compares it on its own, before the identities. It is in the identity only through the state
/// lengths it gives moving windows.
///
/// A snapshot carries the identity of its program in place of the authored names
/// ([`crate::EngineStateSnapshot::program_identity`]). A manifest that was exported once
/// ([`crate::Engine::program_manifest`]) says what an identity stands for, and what differs
/// between two of them.
///
/// It is **not** the [`crate::ContentId`], which names a graph whatever order its document lists
/// it in and whatever engine runs it. It is not a build identity either: two builds of one version
/// give one program one identity. It proves nothing about who wrote the bytes that carry it.
///
/// The text form is 64 lowercase hexadecimal digits:
///
/// ```
/// use oce_api::Engine;
/// # fn main() -> Result<(), oce_api::OcError> {
/// let mut engine = Engine::new();
/// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
/// let identity = engine.state_snapshot()?.program_identity();
/// assert_eq!(identity, engine.program_manifest()?.identity());
/// assert_eq!(identity.to_string().len(), 64);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramIdentity([u8; 32]);

impl ProgramIdentity {
    /// The bytes of an identity in a snapshot.
    pub(crate) const BYTES: usize = 32;

    pub(crate) const fn from_digest(digest: [u8; Self::BYTES]) -> Self {
        Self(digest)
    }

    /// The 32 SHA-256 digest bytes in output order, as a snapshot carries them. No allocation or
    /// panic.
    #[must_use]
    pub const fn digest(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for ProgramIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for ProgramIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ProgramIdentity({self})")
    }
}

/// A program as a refusal names it ([`EngineStateError::ProgramMismatch`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NamedProgram {
    /// Which program it is.
    pub identity: ProgramIdentity,
    /// Its model id, cut to at most 256 bytes. Two programs can have one model id.
    pub model_id: String,
}

impl fmt::Display for NamedProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (model '{}')", self.identity, self.model_id)
    }
}

/// The identity of the program of `manifest`, in one pass over the canonical bytes that holds none
/// of them and leaves none out, however many there are.
///
/// It reads a text once for every key that spells it, so a long name in many keys costs far more
/// than the document it came from. A load compares the counted length with its cap first
/// (`state_program.rs`).
///
/// # Errors
/// [`EngineStateError::SnapshotTooLarge`] when a count or a text passes the format's 32-bit
/// fields: there is nothing to hash then.
pub(crate) fn identify(
    execution_revision: u32,
    manifest: &ExecutionManifest,
) -> Result<ProgramIdentity, EngineStateError> {
    #[cfg(test)]
    HASHED.set(HASHED.get() + 1);
    let mut writer = Writer::over(prefix(execution_revision));
    write_manifest(&mut writer, manifest)?;
    Ok(finish(writer.into_sink()))
}

#[cfg(test)]
thread_local! {
    /// The manifests this thread has hashed, for a test that a refused load hashes none.
    pub(crate) static HASHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The identity of the program whose canonical manifest bytes are `manifest`.
pub(crate) fn identify_encoded(execution_revision: u32, manifest: &[u8]) -> ProgramIdentity {
    let mut hash = prefix(execution_revision);
    hash.update(manifest);
    finish(hash)
}

/// The hash of what comes before the manifest: the ABI revision and this build's version, spelled
/// as the header of a snapshot spells them. Bytes of another version are refused before anything
/// is hashed, so there is no other version to name.
fn prefix(execution_revision: u32) -> Sha256 {
    let mut hash = Sha256::new();
    hash.update(execution_revision.to_le_bytes());
    hash.update(ENGINE_VERSION.major.to_le_bytes());
    hash.update(ENGINE_VERSION.minor.to_le_bytes());
    hash.update(ENGINE_VERSION.patch.to_le_bytes());
    hash
}

fn finish(hash: Sha256) -> ProgramIdentity {
    ProgramIdentity::from_digest(hash.finalize().into())
}
