//! The frame that a state snapshot and a program manifest have in common: a 30-byte header in
//! front of the body, and a checksum of everything before it behind.
//!
//! The header is the magic, the format revision, the execution-state ABI revision, the engine
//! version that wrote the bytes and the body length. The engine version is the same constant a
//! compiled-schedule blob records ([`oce_graph::blob::ENGINE_VERSION`]: major, minor and patch of
//! the workspace version, a pre-release suffix not recorded), and [`open`] accepts only its own.
//! It is checked straight after the two revision fields, before the body length, the trailer or
//! any body byte is read: both revisions stay 1 until 1.0.0, so the version is the only field that
//! tells one release's layout from another's.
//!
//! The trailer is FNV-1a-128. It finds corruption and authenticates nothing.

use oce_graph::blob::{ENGINE_VERSION, EngineVersion};

use crate::stable_hash::StableHash;
use crate::state::{EngineStateError, FORMAT_REVISION};
use crate::state_wire::{Reader, Sink, Writer};

const MAGIC_BYTES: usize = 8;
/// Bytes in the engine-version field: major, minor and patch, each a little-endian `u16`.
const ENGINE_VERSION_BYTES: usize = 6;
/// Offset of the body-length field: after the magic, both revisions and the engine version.
const BODY_LENGTH_OFFSET: usize = MAGIC_BYTES + 4 + 4 + ENGINE_VERSION_BYTES;
/// Bytes in front of the body.
pub(crate) const HEADER_BYTES: usize = BODY_LENGTH_OFFSET + 8;
/// Bytes behind the body.
pub(crate) const TRAILER_BYTES: usize = 16;

/// What the bytes are: the magic they start with, and the words a refusal names them by.
pub(crate) struct Kind {
    magic: &'static [u8; MAGIC_BYTES],
    too_short: &'static str,
    wrong_magic: &'static str,
}

/// A state snapshot (`state_codec.rs`).
pub(crate) const STATE_SNAPSHOT: Kind = Kind {
    magic: b"OCESTAT\0",
    too_short: "snapshot is shorter than the fixed header and trailer",
    wrong_magic: "invalid state-snapshot magic",
};

/// A program manifest (`program_manifest.rs`).
pub(crate) const PROGRAM_MANIFEST: Kind = Kind {
    magic: b"OCEPROG\0",
    too_short: "program manifest is shorter than the fixed header and trailer",
    wrong_magic: "invalid program-manifest magic",
};

/// The body of framed bytes whose header and trailer hold, and the one header field that the
/// caller still has to judge.
pub(crate) struct Framed<'a> {
    /// The execution-state ABI revision. Any value opens: a restore, and the comparison of two
    /// manifests, refuse another one.
    pub(crate) execution_revision: u32,
    /// Everything between the header and the trailer.
    pub(crate) body: &'a [u8],
}

/// The length of a frame around `body_length` bytes.
pub(crate) fn framed_len(body_length: usize) -> usize {
    body_length.saturating_add(HEADER_BYTES + TRAILER_BYTES)
}

/// Write the header in front of a body of `body_length` bytes.
pub(crate) fn write_header<S: Sink>(
    writer: &mut Writer<S>,
    kind: &Kind,
    execution_revision: u32,
    body_length: usize,
) {
    writer.bytes(kind.magic);
    writer.u32(FORMAT_REVISION);
    writer.u32(execution_revision);
    writer.u16(ENGINE_VERSION.major);
    writer.u16(ENGINE_VERSION.minor);
    writer.u16(ENGINE_VERSION.patch);
    writer.u64(u64::try_from(body_length).unwrap_or(u64::MAX));
}

/// The trailer behind `bytes`, the header and the body.
pub(crate) fn trailer(bytes: &[u8]) -> [u8; TRAILER_BYTES] {
    checksum(bytes).to_le_bytes()
}

/// Check the header and the trailer of `bytes` and lend the body. It allocates nothing but the
/// text of a refusal, and the checksum is the only thing it reads the whole input for.
///
/// # Errors
/// In this order: [`EngineStateError::SnapshotTooLarge`] past `MAX_SNAPSHOT_BYTES`,
/// [`EngineStateError::MalformedSnapshot`] for bytes too short to hold a frame or with another
/// magic, [`EngineStateError::UnsupportedFormat`], [`EngineStateError::EngineVersionMismatch`],
/// [`EngineStateError::MalformedSnapshot`] for a body length that is not this input's, and
/// [`EngineStateError::IntegrityMismatch`].
pub(crate) fn open<'a>(bytes: &'a [u8], kind: &Kind) -> Result<Framed<'a>, EngineStateError> {
    crate::state::enforce_size(bytes.len())?;
    if bytes.len() < HEADER_BYTES + TRAILER_BYTES {
        return malformed(0, kind.too_short);
    }
    let mut header = Reader::borrowing(&bytes[..HEADER_BYTES], 0);
    if header.slice(MAGIC_BYTES)? != kind.magic {
        return malformed(0, kind.wrong_magic);
    }
    let format_revision = header.u32()?;
    if format_revision != FORMAT_REVISION {
        return Err(EngineStateError::UnsupportedFormat {
            revision: format_revision,
        });
    }
    let execution_revision = header.u32()?;
    let found = EngineVersion {
        major: header.u16()?,
        minor: header.u16()?,
        patch: header.u16()?,
    };
    // Nothing after this field is read from bytes another engine version wrote: the length field,
    // the trailer and the body may all be laid out differently under the same revision numbers.
    if found != ENGINE_VERSION {
        return Err(EngineStateError::EngineVersionMismatch {
            found,
            expected: ENGINE_VERSION,
        });
    }
    let expected_length = usize::try_from(header.u64()?)
        .ok()
        .and_then(|body| body.checked_add(HEADER_BYTES + TRAILER_BYTES))
        .ok_or_else(|| EngineStateError::MalformedSnapshot {
            offset: BODY_LENGTH_OFFSET as u64,
            detail: "total length overflows".into(),
        })?;
    if expected_length != bytes.len() {
        return malformed(
            BODY_LENGTH_OFFSET as u64,
            format!(
                "body length names {expected_length} total bytes, found {}",
                bytes.len()
            ),
        );
    }
    let trailer_offset = bytes.len() - TRAILER_BYTES;
    let found = Reader::borrowing(&bytes[trailer_offset..], trailer_offset as u64).u128()?;
    let expected = checksum(&bytes[..trailer_offset]);
    if expected != found {
        return Err(EngineStateError::IntegrityMismatch { expected, found });
    }
    Ok(Framed {
        execution_revision,
        body: &bytes[HEADER_BYTES..trailer_offset],
    })
}

fn checksum(bytes: &[u8]) -> u128 {
    let mut hash = StableHash::new();
    hash.write_bytes(bytes);
    hash.finish()
}

fn malformed<T>(offset: u64, detail: impl Into<String>) -> Result<T, EngineStateError> {
    Err(EngineStateError::MalformedSnapshot {
        offset,
        detail: detail.into(),
    })
}
