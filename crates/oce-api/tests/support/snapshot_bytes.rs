//! A state snapshot and an exported program manifest as bytes, for tests that read or edit one the
//! way a host could.
//!
//! Nothing here calls the codec: the offsets, FNV-1a-128 and the program identity are
//! written out from `docs/state-compatibility.md`, so a test built on them checks the decoder
//! against the documented layout and not against itself. `snapshot_with_manifest.rs` reads the
//! layout before this one.
//!
//! The capture recipe the fixtures share is here too ([`delay_after_two_frames`]).

#![allow(dead_code)]

use std::ops::Range;

use oce_api::{Engine, EngineStateSnapshot, EngineVersion, OcError, Value};
use sha2::{Digest, Sha256};

/// The format-revision field, a little-endian `u32`.
pub(crate) const FORMAT_FIELD: Range<usize> = 8..12;
/// The execution-state ABI revision field, a little-endian `u32`.
pub(crate) const ABI_FIELD: Range<usize> = 12..16;
/// The engine-version field: major, minor and patch, each a little-endian `u16`.
pub(crate) const VERSION_FIELD: Range<usize> = 16..22;
/// The body-length field, a little-endian `u64`.
pub(crate) const BODY_LENGTH_FIELD: Range<usize> = 22..30;
/// Bytes in the fixed header, of a snapshot and of an exported manifest; the body follows.
pub(crate) const HEADER_BYTES: usize = 30;
/// The declared frame period, the first field of a snapshot's body: its bits, or eight zero bytes for
/// none.
pub(crate) const PERIOD_FIELD: Range<usize> = 30..38;
/// The identity of the snapshot's program, a SHA-256.
pub(crate) const IDENTITY_FIELD: Range<usize> = 38..70;
/// Bytes in the FNV-1a-128 trailer.
pub(crate) const TRAILER_BYTES: usize = 16;
/// The smallest input the decoder reads a header from: a header and a trailer with no body.
pub(crate) const SHORTEST_INSPECTED: usize = HEADER_BYTES + TRAILER_BYTES;

/// The subject of the capture recipe: an `Add` feeding a `UnitDelay` (sample period 1 s), with
/// boundary inputs `urn:frame:a` (bounded to [-1, 1]) and `urn:frame:b`.
pub(crate) const DELAY_MODEL: &[u8] = include_bytes!("../fixtures/frame_delay.jsonld");

/// The frames of the capture recipe, in order: model time, then `urn:frame:a` and `urn:frame:b`.
pub(crate) const DELAY_FRAMES: [(f64, f64, f64); 2] = [(0.0, 0.5, 2.0), (1.0, 0.5, 2.0)];

/// A freshly loaded [`DELAY_MODEL`], inside its durable restore window.
pub(crate) fn delay_target() -> Engine {
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(DELAY_MODEL).unwrap();
    engine
}

/// Accept one complete frame of [`DELAY_MODEL`] at `time` and return its boundary output
/// `urn:frame:y`.
pub(crate) fn delay_frame(engine: &mut Engine, time: f64, a: f64, b: f64) -> Value {
    let frame = engine
        .prepare_frame(
            time,
            &[
                ("urn:frame:a", Value::Real(a)),
                ("urn:frame:b", Value::Real(b)),
            ],
        )
        .unwrap();
    let completed = engine.execute_frame(frame).unwrap();
    let [(path, value)] = completed.outputs() else {
        panic!("the delay model has one boundary output");
    };
    assert_eq!(&**path, "urn:frame:y");
    value.clone()
}

/// The capture recipe: load [`DELAY_MODEL`] and accept [`DELAY_FRAMES`]. `state_snapshot()` on the
/// result is the populated snapshot the fixtures hold (model time 1.0, `UnitDelay` output 2.5).
pub(crate) fn delay_after_two_frames() -> Engine {
    let mut engine = delay_target();
    for (time, a, b) in DELAY_FRAMES {
        delay_frame(&mut engine, time, a, b);
    }
    engine
}

/// Decode one line of lowercase hex, as the `.hex` fixtures store their bytes.
pub(crate) fn unhex(text: &str) -> Vec<u8> {
    let hex = text.trim();
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

/// FNV-1a-128 as `docs/state-compatibility.md` specifies it.
pub(crate) fn fnv(bytes: &[u8]) -> u128 {
    bytes.iter().fold(
        0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128,
        |hash, byte| {
            (hash ^ u128::from(*byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        },
    )
}

/// The trailer a snapshot carries.
pub(crate) fn trailer(bytes: &[u8]) -> u128 {
    u128::from_le_bytes(bytes[bytes.len() - TRAILER_BYTES..].try_into().unwrap())
}

/// The trailer the bytes before it call for.
pub(crate) fn computed_trailer(bytes: &[u8]) -> u128 {
    fnv(&bytes[..bytes.len() - TRAILER_BYTES])
}

/// Recompute the trailer after an edit, as a host editing the bytes would.
pub(crate) fn reseal(bytes: &mut [u8]) {
    let checksum = computed_trailer(bytes);
    let start = bytes.len() - TRAILER_BYTES;
    bytes[start..].copy_from_slice(&checksum.to_le_bytes());
}

/// A header with this build's revision numbers but for `abi_revision`, `body` and a trailer.
pub(crate) fn framed(
    magic: &[u8; 8],
    abi_revision: u32,
    version: EngineVersion,
    body: &[u8],
) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&abi_revision.to_le_bytes());
    bytes.extend_from_slice(&version_field(version));
    bytes.extend_from_slice(&u64::try_from(body.len()).unwrap().to_le_bytes());
    bytes.extend_from_slice(body);
    bytes.extend_from_slice(&[0; TRAILER_BYTES]);
    reseal(&mut bytes);
    bytes
}

/// The six bytes the header spells `version` with.
pub(crate) fn version_field(version: EngineVersion) -> [u8; 6] {
    let mut field = [0u8; 6];
    field[..2].copy_from_slice(&version.major.to_le_bytes());
    field[2..4].copy_from_slice(&version.minor.to_le_bytes());
    field[4..].copy_from_slice(&version.patch.to_le_bytes());
    field
}

/// The engine version a stamped header names.
pub(crate) fn stamped_version(bytes: &[u8]) -> EngineVersion {
    let field = &bytes[VERSION_FIELD];
    EngineVersion {
        major: u16::from_le_bytes([field[0], field[1]]),
        minor: u16::from_le_bytes([field[2], field[3]]),
        patch: u16::from_le_bytes([field[4], field[5]]),
    }
}

/// Where the parts of a snapshot behind its placement lie.
struct Fields {
    /// Model time. The flag and the eight bytes of the previous time follow it.
    state_t: usize,
    value_count: usize,
}

fn fields(bytes: &[u8]) -> Fields {
    let text = |at: usize| at + 4 + u32_at(bytes, at);
    let tag = IDENTITY_FIELD.end;
    let model_id = match bytes[tag] {
        0 => tag + 1,
        1 => text(text(tag + 1)),
        other => panic!("placement tag {other}"),
    };
    let state_t = text(model_id);
    Fields {
        state_t,
        value_count: state_t + 8 + 1 + 8,
    }
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// The previous accepted time a snapshot carries, `None` before the first frame.
pub(crate) fn previous_time(bytes: &[u8]) -> Option<f64> {
    let flag = fields(bytes).state_t + 8;
    (bytes[flag] == 1).then(|| f64::from_bits(u64_at(bytes, flag + 1)))
}

/// The connector values, which must all be Reals, and the state words of a snapshot whose skipped
/// total and reserved flags are zero, read by hand.
pub(crate) fn reals_and_words(bytes: &[u8]) -> (Vec<u64>, Vec<u64>) {
    let mut at = fields(bytes).value_count;
    let count = u32_at(bytes, at);
    at += 4;
    let mut values = Vec::new();
    for _ in 0..count {
        assert_eq!(bytes[at], 0, "a Real value");
        values.push(u64_at(bytes, at + 1));
        at += 9;
    }
    let words = usize::try_from(u64_at(bytes, at)).unwrap();
    at += 8;
    let end = at + words * 8;
    assert_eq!(
        bytes[end..bytes.len() - TRAILER_BYTES],
        [0; 12],
        "the skipped total and the flags"
    );
    let words = (at..end).step_by(8).map(|at| u64_at(bytes, at)).collect();
    (values, words)
}

/// Where the canonical manifest sits in an exported one: behind the model id and its own length.
pub(crate) fn exported_manifest(export: &[u8]) -> Range<usize> {
    let start = HEADER_BYTES + 4 + u32_at(export, HEADER_BYTES) + 8;
    start..start + usize::try_from(u64_at(export, start - 8)).unwrap()
}

/// The identity of the program with the canonical manifest `manifest`: SHA-256 over the ABI
/// revision, the engine-version field and the manifest bytes.
pub(crate) fn identity(abi_revision: u32, version: EngineVersion, manifest: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(abi_revision.to_le_bytes());
    hash.update(version_field(version));
    hash.update(manifest);
    hash.finalize().into()
}

/// The same state as `bytes` holds, as an engine of `version` with this build's layout would have
/// written it: the version field, the identity that covers it and the trailer all say `version`,
/// so the result is consistent in every respect and differs from `bytes` in nothing else.
/// `manifest` is the canonical manifest of the program.
pub(crate) fn restamp(bytes: &[u8], manifest: &[u8], version: EngineVersion) -> Vec<u8> {
    let mut stamped = bytes.to_vec();
    stamped[VERSION_FIELD].copy_from_slice(&version_field(version));
    let abi_revision = u32::from_le_bytes(stamped[ABI_FIELD].try_into().unwrap());
    stamped[IDENTITY_FIELD].copy_from_slice(&identity(abi_revision, version, manifest));
    reseal(&mut stamped);
    stamped
}

/// What a host does with snapshot bytes its envelope has approved: decode them, then restore into
/// the target. A decode refusal returns before `restore_state` is called.
pub(crate) fn restore_from_bytes(target: &mut Engine, bytes: &[u8]) -> Result<(), OcError> {
    let snapshot = EngineStateSnapshot::from_bytes(bytes)?;
    target.restore_state(&snapshot)
}

/// One connector value of [`DELAY_MODEL`]: the owning block, the direction (0 in,
/// 1 out), the port index and the Real value's bits.
pub(crate) type ConnectorReal = (String, u8, u32, u64);

/// The connector values the capture recipe leaves, in the order of the program's manifest: the
/// second frame's inputs on the `Add` (0.5 and 2.0), its sum 2.5, the `UnitDelay` input connector
/// (0.0 in every capture, on every commit the recipe was run on) and the delayed output 2.5, the
/// first frame's sum.
pub(crate) fn delay_recipe_values() -> Vec<ConnectorReal> {
    [
        ("urn:frame:add", 0, 0, 0.5f64),
        ("urn:frame:add", 0, 1, 2.0),
        ("urn:frame:add", 1, 0, 2.5),
        ("urn:frame:delay", 0, 0, 0.0),
        ("urn:frame:delay", 1, 0, 2.5),
    ]
    .map(|(owner, direction, port, value)| (owner.to_owned(), direction, port, value.to_bits()))
    .to_vec()
}

/// The five `UnitDelay` state words the capture recipe leaves: 2.5 twice, negative zero, and two
/// words equal to 1. Pinned from the captures, not derived here from the block's state layout.
pub(crate) fn delay_recipe_words() -> Vec<u64> {
    vec![
        2.5f64.to_bits(),
        2.5f64.to_bits(),
        (-0.0f64).to_bits(),
        1,
        1,
    ]
}
