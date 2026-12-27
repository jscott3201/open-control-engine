//! Frozen release-0.12.0 artefacts for the 0.13.0 version bump (issue #1197).
//!
//! The blob is the `generic_air_economizer_high_limits_ashrae_fixed_18.oceb` golden from tag
//! `v0.12.0` (`332e8287`), SHA-256
//! `9c63d2ae5571fe2eafcd3da97684ba451260e8b4d51d87ee6f727a1a0bcd0cc7`.
//! A scratch example built from that tag loaded `fixtures/pulse_snapshot.jsonld` in Reference
//! mode and executed frames at 0, 1 and 2 s with `u` false, true, false and `uR = 10 + t`. It
//! wrote the bytes of `Engine::state_snapshot()` as lowercase hex plus a newline, file SHA-256
//! `505e9149fe71a69ee8936353471c5cc7f927550cfc767651454b350b0c5ed825`.
//! Neither fixture is re-blessed.

use crate::expected_error::expected;
use oce_api::{EngineStateError, EngineStateSnapshot, EngineVersion, OcError};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, crc32c, decode};

use crate::settled_event_state::loaded;
use crate::state_old_layout::snapshot_bytes::{
    computed_trailer, restore_from_bytes, trailer, unhex,
};

const RELEASE: EngineVersion = EngineVersion {
    major: 0,
    minor: 12,
    patch: 0,
};

#[test]
fn release_blob_is_refused_by_its_engine_version() {
    let blob = include_bytes!("fixtures/blob_engine_0_12_0.oceb");
    let (body, crc) = blob.split_at(blob.len() - 4);
    assert_eq!(crc, crc32c(body).to_le_bytes());
    let mismatch = expected!(BlobError::EngineVersionMismatch {
        found: RELEASE,
        expected: ENGINE_VERSION,
    });
    assert_eq!(decode(blob).err(), mismatch);
    assert_eq!(Executable::from_blob(blob).err(), mismatch);
    assert!(
        matches!(oce_api::inspect_blob(blob), Err(OcError::Blob { source: e, .. }) if e == mismatch)
    );
}

#[test]
fn release_snapshot_is_refused_before_restore_changes_the_target() {
    let bytes = unhex(include_str!("fixtures/state_engine_0_12_0.hex"));
    assert_eq!(trailer(&bytes), computed_trailer(&bytes));
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::EngineVersionMismatch { found, expected, .. })
            if found == RELEASE && expected == ENGINE_VERSION
    ));
    let mut target = loaded();
    let before = target.state_snapshot().unwrap();
    assert!(matches!(
        restore_from_bytes(&mut target, &bytes),
        Err(OcError::State { source: EngineStateError::EngineVersionMismatch { found, expected, .. }, .. })
            if found == RELEASE && expected == ENGINE_VERSION
    ));
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
}
