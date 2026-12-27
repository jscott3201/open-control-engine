//! Frozen release-0.8.0 artefacts for the workspace bump ahead of the API pass (issue #949).
//!
//! The blob is the `trim_and_respond_have_hol_false.oceb` golden from tag `v0.8.0`
//! (`603641e2`), SHA-256 `1c963ea37f9a99d1ff597e9569385b331bb6d2c5f3fc6d3a4861cefff618cab5`.
//! A scratch program built from that tag loaded `fixtures/pulse_snapshot.jsonld` and executed
//! frames at 0, 1 and 2 s with `u` false, true, false and `uR = 10 + t`. It wrote the bytes of
//! `Engine::state_snapshot()` as lowercase hex plus a newline, file SHA-256
//! `b6947fefc71c56d0cb5dbb379bda9bf2bc0a476e31221cc487fa96d8aca6a7c9`.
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
    minor: 8,
    patch: 0,
};

#[test]
fn release_blob_is_refused_by_its_engine_version() {
    let blob = include_bytes!("fixtures/blob_engine_0_8_0.oceb");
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
    let bytes = unhex(include_str!("fixtures/state_engine_0_8_0.hex"));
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
