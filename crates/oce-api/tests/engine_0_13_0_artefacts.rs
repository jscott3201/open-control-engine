//! Frozen release-0.13.0 artefacts for the 0.14.0 version bump (issue #1212).
//!
//! The blob is the `generic_air_economizer_high_limits_ashrae_fixed_18.oceb` golden from tag
//! `v0.13.0` (`d7fb64cb`), SHA-256
//! `0feaabb5c58f17ac5c01b7ffeed4cc50fea6d3b937aa24d5d034ae8a598a309d`.
//! A scratch example built from that tag loaded `fixtures/pulse_snapshot.jsonld` in Reference
//! mode and executed frames at 0, 1 and 2 s with `u` false, true, false and `uR = 10 + t`. It
//! wrote the bytes of `Engine::state_snapshot()` as lowercase hex plus a newline, file SHA-256
//! `16e9e37a67a06d62d6323384b0767d7e1e0efe3bfcc8c390b0db6d188b711772`.
//! Neither fixture is re-blessed.

use oce_api::{EngineStateError, EngineStateSnapshot, EngineVersion, OcError};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, crc32c, decode};

use crate::settled_event_state::loaded;
use crate::state_old_layout::snapshot_bytes::{
    computed_trailer, restore_from_bytes, trailer, unhex,
};

const RELEASE: EngineVersion = EngineVersion {
    major: 0,
    minor: 13,
    patch: 0,
};

#[test]
fn release_blob_is_refused_by_its_engine_version() {
    let blob = include_bytes!("fixtures/blob_engine_0_13_0.oceb");
    let (body, crc) = blob.split_at(blob.len() - 4);
    assert_eq!(crc, crc32c(body).to_le_bytes());
    let mismatch = BlobError::EngineVersionMismatch {
        found: RELEASE,
        expected: ENGINE_VERSION,
    };
    assert_eq!(decode(blob).err(), Some(mismatch));
    assert_eq!(Executable::from_blob(blob).err(), Some(mismatch));
    assert!(matches!(oce_api::inspect_blob(blob), Err(OcError::Blob(e)) if e == mismatch));
}

#[test]
fn release_snapshot_is_refused_before_restore_changes_the_target() {
    let bytes = unhex(include_str!("fixtures/state_engine_0_13_0.hex"));
    assert_eq!(trailer(&bytes), computed_trailer(&bytes));
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::EngineVersionMismatch { found, expected })
            if found == RELEASE && expected == ENGINE_VERSION
    ));
    let mut target = loaded();
    let before = target.state_snapshot().unwrap();
    assert!(matches!(
        restore_from_bytes(&mut target, &bytes),
        Err(OcError::State(EngineStateError::EngineVersionMismatch { found, expected }))
            if found == RELEASE && expected == ENGINE_VERSION
    ));
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
}
