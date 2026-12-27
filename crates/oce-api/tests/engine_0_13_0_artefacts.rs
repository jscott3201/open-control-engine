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

use crate::expected_error::expected;
use oce_api::{EngineStateError, EngineStateSnapshot, EngineVersion, OcError};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, crc32c, decode};

use crate::settled_event_state::loaded;
use crate::state_old_layout::snapshot_bytes::{
    computed_trailer, restore_from_bytes, trailer, unhex,
};
use crate::state_old_layout::snapshot_with_manifest::{
    assert_refused_by_the_layout, restamp, with_skipped_total,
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
    let bytes = unhex(include_str!("fixtures/state_engine_0_13_0.hex"));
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

/// Release 0.13.0 wrote the program's manifest and a key with every value into a snapshot. This
/// build does not (issue #1261), so when the version no longer tells the two apart the layout
/// does: the bytes are whole, consistent and under this build's version, and the decoder refuses
/// them. So it does the last layout `development` had between the two, which no release wrote.
#[test]
fn release_snapshot_under_this_builds_version_is_refused_by_its_layout() {
    let released = unhex(include_str!("fixtures/state_engine_0_13_0.hex"));
    let mut target = loaded();
    let before = target.state_snapshot().unwrap();
    for bytes in [released.clone(), with_skipped_total(&released)] {
        let moved = restamp(&bytes, ENGINE_VERSION);
        assert_eq!(trailer(&moved), computed_trailer(&moved));
        match restore_from_bytes(&mut target, &moved) {
            Err(OcError::State { source: error, .. }) => {
                assert_refused_by_the_layout(&moved, &error)
            }
            other => panic!("expected MalformedSnapshot, got {other:?}"),
        }
        assert_eq!(
            target.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
    }
}
