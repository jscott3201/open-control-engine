//! The layout in which a state snapshot carried its program's whole manifest and an authored key
//! with every connector value: what every build wrote until 0.14.0 (issue #1261), read by hand.
//!
//! The frozen fixtures of `state_old_layout.rs` and of the releases are in it, and none is ever
//! re-blessed. A test here does three things with one: it checks that the bytes are whole, it
//! presents them to this build under this build's version ([`restamp`]), which the layout then
//! refuses, and it writes the state they hold in this build's layout ([`in_this_layout`],
//! [`as_export`]) to show what a snapshot of that program would meet.
//!
//! Nothing here calls the codec. The body, after a header like this build's, was: the execution
//! fingerprint (FNV-1a-128 over the ABI revision, the version and the manifest), the model id,
//! model time, a tag and the previous time only when the tag was 1, the manifest behind its
//! length, the values under a count, the words under a count, a skipped total in the last builds,
//! and the reserved flags.

#![allow(dead_code)]

use std::ops::Range;

use oce_api::{EngineStateError, EngineVersion};
use oce_graph::blob::ENGINE_VERSION;

use super::snapshot_bytes::{
    ABI_FIELD, BODY_LENGTH_FIELD, ConnectorReal, HEADER_BYTES, IDENTITY_FIELD, PERIOD_FIELD,
    TRAILER_BYTES, VERSION_FIELD, fnv, framed, identity, reseal, version_field,
};

/// Bytes in the header of a snapshot written before the engine version was stamped: magic, both
/// revisions, then the body length at `16..24`.
pub(crate) const UNSTAMPED_HEADER_BYTES: usize = 24;

/// Require that `error` refuses `bytes`, a snapshot of that layout under this build's version, for
/// its layout.
///
/// The old fingerprint starts where the declared frame period lies now. About half of all
/// fingerprints spell no period there, and the body is refused at once. The others do, any 32 bytes
/// can be an identity, and the walk ends at the first field behind it that is out of its bound.
#[track_caller]
pub(crate) fn assert_refused_by_the_layout(bytes: &[u8], error: &EngineStateError) {
    let EngineStateError::MalformedSnapshot { offset, .. } = error else {
        panic!("expected MalformedSnapshot, got {error:?}");
    };
    let offset = usize::try_from(*offset).unwrap();
    let bits = u64_at(bytes, PERIOD_FIELD.start);
    let seconds = f64::from_bits(bits);
    if bits == 0 || (seconds.is_finite() && seconds > 0.0) {
        let behind = IDENTITY_FIELD.end..bytes.len() - TRAILER_BYTES;
        assert!(behind.contains(&offset), "{error}");
    } else {
        assert_eq!(offset, PERIOD_FIELD.start, "{error}");
    }
}

/// What followed the state words before a snapshot carried the skipped total: the reserved flags
/// alone. No release wrote anything else.
pub(crate) const TAIL_WITHOUT_SKIPPED_TOTAL: &[u8] = &[0; 4];

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// The model id's text in a snapshot whose fixed header is `header_bytes` long. Model time, eight
/// bytes, follows it.
fn model_id_range(bytes: &[u8], header_bytes: usize) -> Range<usize> {
    let start = header_bytes + 16 + 4;
    start..start + u32_at(bytes, start - 4)
}

/// Where the canonical manifest sits in a snapshot whose fixed header is `header_bytes` long: the
/// length-prefixed manifest follows the optional previous time.
pub(crate) fn manifest_range(bytes: &[u8], header_bytes: usize) -> Range<usize> {
    let tag = model_id_range(bytes, header_bytes).end + 8;
    let start = tag + 1 + usize::from(bytes[tag] == 1) * 8 + 8;
    let length = usize::try_from(u64_at(bytes, start - 8)).unwrap();
    start..start + length
}

/// The execution fingerprint a stamped snapshot carried for `manifest`: FNV-1a-128 over the ABI
/// revision, the engine-version field and the canonical manifest bytes.
pub(crate) fn fingerprint(abi_revision: u32, version: EngineVersion, manifest: &[u8]) -> u128 {
    let mut preimage = abi_revision.to_le_bytes().to_vec();
    preimage.extend_from_slice(&version_field(version));
    preimage.extend_from_slice(manifest);
    fnv(&preimage)
}

/// The fingerprint of a snapshot written before the engine version was stamped: FNV-1a-128 over
/// the ABI revision and the canonical manifest bytes.
pub(crate) fn unstamped_fingerprint(abi_revision: u32, manifest: &[u8]) -> u128 {
    let mut preimage = abi_revision.to_le_bytes().to_vec();
    preimage.extend_from_slice(manifest);
    fnv(&preimage)
}

/// `bytes` in their own layout, as a build of `version` would have written them: the version
/// field, the fingerprint that covers it and the trailer all say `version`.
pub(crate) fn restamp(bytes: &[u8], version: EngineVersion) -> Vec<u8> {
    let mut stamped = bytes.to_vec();
    stamped[VERSION_FIELD].copy_from_slice(&version_field(version));
    let manifest = manifest_range(&stamped, HEADER_BYTES);
    let fingerprint = fingerprint(abi_revision(&stamped), version, &stamped[manifest]);
    stamped[HEADER_BYTES..HEADER_BYTES + 16].copy_from_slice(&fingerprint.to_le_bytes());
    reseal(&mut stamped);
    stamped
}

fn abi_revision(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[ABI_FIELD].try_into().unwrap())
}

/// The same snapshot with a skipped total of `+0.0` put between its state words and its reserved
/// flags, and the body length and the trailer recomputed: the last layout before this build's,
/// which no release wrote.
pub(crate) fn with_skipped_total(bytes: &[u8]) -> Vec<u8> {
    let flags = bytes.len() - TRAILER_BYTES - 4;
    let mut whole = bytes[..flags].to_vec();
    whole.extend_from_slice(&[0; 8]);
    whole.extend_from_slice(&bytes[flags..]);
    let body = whole.len() - HEADER_BYTES - TRAILER_BYTES;
    whole[BODY_LENGTH_FIELD].copy_from_slice(&u64::try_from(body).unwrap().to_le_bytes());
    reseal(&mut whole);
    whole
}

/// The state a stamped release snapshot holds, as this build writes a snapshot of the program the
/// old manifest describes: this build's version, the identity the manifest has under it, the
/// placement the manifest starts with, the values without their keys and a skipped total of
/// `+0.0`.
///
/// Such bytes decode. Whether an engine takes them depends on the program alone, which is what a
/// test of an older state layout wants to see refused.
pub(crate) fn in_this_layout(bytes: &[u8]) -> Vec<u8> {
    let model_id = model_id_range(bytes, HEADER_BYTES);
    let state_t = &bytes[model_id.end..model_id.end + 8];
    let flag = bytes[model_id.end + 8];
    let manifest = manifest_range(bytes, HEADER_BYTES);

    let mut body = vec![0; 8];
    body.extend_from_slice(&identity(
        abi_revision(bytes),
        ENGINE_VERSION,
        &bytes[manifest.clone()],
    ));
    // The manifest starts with its placement, spelled as this build's snapshot spells it.
    let placement = match bytes[manifest.start] {
        0 => manifest.start + 1,
        _ => (0..2).fold(manifest.start + 1, |at, _| at + 4 + u32_at(bytes, at)),
    };
    body.extend_from_slice(&bytes[manifest.start..placement]);
    body.extend_from_slice(&bytes[model_id.start - 4..model_id.end]);
    body.extend_from_slice(state_t);
    body.push(flag);
    body.extend_from_slice(if flag == 1 { state_t } else { &[0; 8] });

    let mut at = manifest.end;
    let count = u32_at(bytes, at);
    body.extend_from_slice(&bytes[at..at + 4]);
    at += 4;
    for _ in 0..count {
        // The key: the owning block's, one text or two, then a direction and a port index.
        let texts = 1 + usize::from(bytes[at]);
        at = (0..texts).fold(at + 1, |at, _| at + 4 + u32_at(bytes, at)) + 5;
        let payload = match bytes[at] {
            0 | 1 => 8,
            2 => 1,
            tag => panic!("no fixture holds a value of tag {tag}"),
        };
        body.extend_from_slice(&bytes[at..=at + payload]);
        at += 1 + payload;
    }
    // The words as they are, then the total, then the flags.
    let flags = bytes.len() - TRAILER_BYTES - TAIL_WITHOUT_SKIPPED_TOTAL.len();
    let words = usize::try_from(u64_at(bytes, at)).unwrap();
    assert_eq!(at + 8 + words * 8, flags, "a release snapshot has no total");
    body.extend_from_slice(&bytes[at..flags]);
    body.extend_from_slice(&[0; 8]);
    body.extend_from_slice(&bytes[flags..flags + 4]);
    framed(b"OCESTAT\0", abi_revision(bytes), ENGINE_VERSION, &body)
}

/// The manifest a stamped snapshot carried, as this build exports it.
pub(crate) fn as_export(bytes: &[u8]) -> Vec<u8> {
    let model_id = model_id_range(bytes, HEADER_BYTES);
    let manifest = manifest_range(bytes, HEADER_BYTES);
    let mut body = bytes[model_id.start - 4..model_id.end].to_vec();
    body.extend_from_slice(&(manifest.len() as u64).to_le_bytes());
    body.extend_from_slice(&bytes[manifest]);
    framed(b"OCEPROG\0", abi_revision(bytes), ENGINE_VERSION, &body)
}

/// The part of a snapshot of the delay model that follows the manifest, read by hand: the keyed
/// connector values, then the state words, then `tail`. Every key of that model is an authored
/// block key and every value a Real; anything else, or any other bytes between the words and the
/// trailer, fails the test.
pub(crate) fn delay_payload(
    bytes: &[u8],
    header_bytes: usize,
    tail: &[u8],
) -> (Vec<ConnectorReal>, Vec<u64>) {
    let mut at = manifest_range(bytes, header_bytes).end;
    let value_count = u32_at(bytes, at);
    at += 4;
    let mut values = Vec::new();
    for _ in 0..value_count {
        assert_eq!(bytes[at], 0, "an authored block key");
        let owner_len = u32_at(bytes, at + 1);
        let owner = std::str::from_utf8(&bytes[at + 5..at + 5 + owner_len]).unwrap();
        at += 5 + owner_len;
        let (direction, port) = (bytes[at], u32_at(bytes, at + 1) as u32);
        assert_eq!(bytes[at + 5], 0, "a Real value");
        values.push((owner.to_owned(), direction, port, u64_at(bytes, at + 6)));
        at += 14;
    }
    let word_count = usize::try_from(u64_at(bytes, at)).unwrap();
    at += 8;
    let words = (0..word_count)
        .map(|index| u64_at(bytes, at + index * 8))
        .collect();
    at += word_count * 8;
    assert_eq!(
        &bytes[at..bytes.len() - TRAILER_BYTES],
        tail,
        "after the words"
    );
    (values, words)
}
