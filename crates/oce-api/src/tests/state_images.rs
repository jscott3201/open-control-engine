//! A state snapshot and a program manifest in parts, for tests that change one part and write the
//! bytes again with a matching trailer.
//!
//! The snapshot's layout is written out here from `docs/state-compatibility.md` and calls nothing
//! of the codec, so a test built on it holds the decoder to the document. A manifest goes through
//! the production encoder: `state_format_golden_tests.rs` has the hand-written one that holds that.

use oce_graph::blob::ENGINE_VERSION;
use sha2::{Digest, Sha256};

use crate::state::ExecutionManifest;
use crate::state_codec::SnapshotValue;
use crate::{Engine, EngineStateError, EngineStateSnapshot, ProgramManifest, StatePortability};

/// Offset of the body, which starts with the declared frame period.
pub(crate) const BODY: usize = 30;
/// Offset of the program identity.
pub(crate) const IDENTITY: usize = BODY + 8;
/// Offset of the placement tag.
pub(crate) const PLACEMENT: usize = IDENTITY + 32;
/// Bytes in the trailer.
pub(crate) const TRAILER: usize = 16;

/// FNV-1a-128 as `docs/state-compatibility.md` specifies it.
pub(crate) fn fnv(bytes: &[u8]) -> u128 {
    bytes
        .iter()
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, byte| {
            (hash ^ u128::from(*byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        })
}

/// Make the trailer the one the bytes before it call for.
pub(crate) fn reseal(bytes: &mut [u8]) {
    let trailer = bytes.len() - TRAILER;
    let checksum = fnv(&bytes[..trailer]);
    bytes[trailer..].copy_from_slice(&checksum.to_le_bytes());
}

/// The six bytes a header names this build's engine version with.
pub(crate) fn engine_version_field() -> [u8; 6] {
    let mut field = [0; 6];
    let parts = [
        ENGINE_VERSION.major,
        ENGINE_VERSION.minor,
        ENGINE_VERSION.patch,
    ];
    for (pair, part) in field.chunks_exact_mut(2).zip(parts) {
        pair.copy_from_slice(&part.to_le_bytes());
    }
    field
}

/// The header, `body` and the trailer.
pub(crate) fn framed(magic: &[u8; 8], execution_revision: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&execution_revision.to_le_bytes());
    bytes.extend_from_slice(&engine_version_field());
    bytes.extend_from_slice(&(body.len() as u64).to_le_bytes());
    bytes.extend_from_slice(body);
    bytes.extend_from_slice(&[0; TRAILER]);
    reseal(&mut bytes);
    bytes
}

pub(crate) fn put_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
}

/// Everything a snapshot holds.
#[derive(Clone, Debug)]
pub(crate) struct SnapshotImage {
    pub(crate) execution_revision: u32,
    /// The bits of the declared frame period, zero for none.
    pub(crate) period: u64,
    pub(crate) identity: [u8; 32],
    pub(crate) placement: StatePortability,
    pub(crate) model_id: String,
    pub(crate) state_t: u64,
    pub(crate) prev_flag: u8,
    pub(crate) prev_t: u64,
    pub(crate) values: Vec<SnapshotValue>,
    pub(crate) words: Vec<u64>,
    pub(crate) skipped: u64,
    pub(crate) flags: u32,
}

impl SnapshotImage {
    /// The parts of `snapshot`, which [`Self::encode`] is held to give back byte for byte.
    pub(crate) fn of(snapshot: &EngineStateSnapshot) -> Self {
        let parts = &snapshot.parts;
        let mut values = parts.values(&snapshot.bytes);
        let image = Self {
            execution_revision: parts.execution_revision,
            period: parts
                .frame_period
                .map_or(0, |period| period.seconds().to_bits()),
            identity: *parts.identity.digest(),
            placement: snapshot.placement.clone(),
            model_id: snapshot.model_id().to_owned(),
            state_t: parts.state_t.to_bits(),
            prev_flag: u8::from(parts.prev_t.is_some()),
            prev_t: parts.prev_t.map_or(0, f64::to_bits),
            values: (0..parts.value_count)
                .map(|_| values.read().unwrap())
                .collect(),
            words: parts.words(&snapshot.bytes).collect(),
            skipped: parts.skipped.to_bits(),
            flags: 0,
        };
        assert_eq!(image.encode(), snapshot.as_bytes(), "the documented layout");
        image
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut body = self.period.to_le_bytes().to_vec();
        body.extend_from_slice(&self.identity);
        match &self.placement {
            StatePortability::Portable => body.push(0),
            StatePortability::TargetBound { arch, os } => {
                body.push(1);
                put_text(&mut body, arch);
                put_text(&mut body, os);
            }
        }
        put_text(&mut body, &self.model_id);
        body.extend_from_slice(&self.state_t.to_le_bytes());
        body.push(self.prev_flag);
        body.extend_from_slice(&self.prev_t.to_le_bytes());
        body.extend_from_slice(&(self.values.len() as u32).to_le_bytes());
        for value in &self.values {
            match value {
                SnapshotValue::Real(bits) => {
                    body.push(0);
                    body.extend_from_slice(&bits.to_le_bytes());
                }
                SnapshotValue::Integer(value) => {
                    body.push(1);
                    body.extend_from_slice(&value.to_le_bytes());
                }
                SnapshotValue::Boolean(value) => body.extend([2, u8::from(*value)]),
                SnapshotValue::Enum(ordinal) => {
                    body.push(4);
                    body.extend_from_slice(&ordinal.to_le_bytes());
                }
            }
        }
        body.extend_from_slice(&(self.words.len() as u64).to_le_bytes());
        for word in &self.words {
            body.extend_from_slice(&word.to_le_bytes());
        }
        body.extend_from_slice(&self.skipped.to_le_bytes());
        body.extend_from_slice(&self.flags.to_le_bytes());
        framed(b"OCESTAT\0", self.execution_revision, &body)
    }

    /// The bytes, decoded: the snapshot a host would hand to a restore.
    pub(crate) fn decode(&self) -> Result<EngineStateSnapshot, EngineStateError> {
        EngineStateSnapshot::from_bytes(&self.encode())
    }

    /// Give the snapshot the identity of the program `manifest` describes, under the image's own
    /// execution revision: SHA-256 over the revision, the engine version and the manifest bytes.
    pub(crate) fn claim(&mut self, manifest: &ExecutionManifest) {
        let mut hash = Sha256::new();
        hash.update(self.execution_revision.to_le_bytes());
        hash.update(engine_version_field());
        hash.update(crate::state_manifest_codec::encode_manifest(manifest).unwrap());
        self.identity = hash.finalize().into();
    }
}

/// The manifest `engine`'s program has now.
pub(crate) fn manifest_of(engine: &Engine) -> ExecutionManifest {
    engine.program_manifest().unwrap().content().clone()
}

/// The bytes a program with this manifest exports, whether or not its decoder takes them.
pub(crate) fn exported(execution_revision: u32, manifest: &ExecutionManifest) -> Vec<u8> {
    let encoded = crate::state_manifest_codec::encode_manifest(manifest).unwrap();
    let mut body = Vec::new();
    put_text(&mut body, "urn:test:exported");
    body.extend_from_slice(&(encoded.len() as u64).to_le_bytes());
    body.extend_from_slice(&encoded);
    framed(b"OCEPROG\0", execution_revision, &body)
}

/// [`exported`], decoded.
pub(crate) fn export_of(
    execution_revision: u32,
    manifest: &ExecutionManifest,
) -> Result<ProgramManifest, EngineStateError> {
    ProgramManifest::from_bytes(&exported(execution_revision, manifest))
}
