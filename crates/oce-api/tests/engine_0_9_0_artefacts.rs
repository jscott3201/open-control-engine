//! Frozen release-0.9.0 artefacts for the library integration version bump (issue #984).
//!
//! The blob is the `trim_and_respond_have_hol_false.oceb` golden from tag `v0.9.0`
//! (`69b30d01`), SHA-256 `82948a9168f0878b9b661a70a0d835195566c52f7b0014ee0eab8d97f2f5bf3e`.
//! A scratch test built from that tag loaded `fixtures/pulse_snapshot.jsonld` and executed
//! frames at 0, 1 and 2 s with `u` false, true, false and `uR = 10 + t`. It wrote the bytes of
//! `Engine::state_snapshot()` as lowercase hex plus a newline, file SHA-256
//! `bd8c52bc4561239a5a98d48d555b9f1fd18e267bed508922f3337f593ff7d7ae`.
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
    minor: 9,
    patch: 0,
};

#[test]
fn release_blob_is_refused_by_its_engine_version() {
    let blob = include_bytes!("fixtures/blob_engine_0_9_0.oceb");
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
    let bytes = unhex(include_str!("fixtures/state_engine_0_9_0.hex"));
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
