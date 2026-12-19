//! A compiled-schedule blob and two state snapshots release 0.6.0 wrote, presented to this build
//! (issues #835 and #874, standing rule 10).
//!
//! Every format stays at revision 1 until 1.0.0, so the engine version in a blob's and a
//! snapshot's header is what separates one layout, or one meaning, from the next. The workspace
//! moved from 0.6.0 to 0.7.0 so that `CDL.Logical.Sources.SampleTrigger` can fire its instants
//! before `t = 0`: its state becomes two words, the last reached index of any sign and a flag
//! word, where release 0.6.0 held one word that clamped the index at `-1`. The blob and the
//! first snapshot hold a `SampleTrigger`; the second holds a `CDL.Integers.Stage`, whose words
//! changed meaning in the same version (issue #874). All three are refused with
//! `EngineVersionMismatch`, on `BlobError` and on `EngineStateError`, and none is ever
//! re-blessed. `engine_0_5_0_artefacts.rs` holds the
//! artefacts of the release before, and `blob_old_layout.rs` and `state_old_layout.rs` those of
//! the layouts before 0.5.0.
//!
//! - `fixtures/blob_engine_0_6_0.oceb`: the `trim_and_respond_have_hol_false` blob exactly as
//!   release 0.6.0 encoded it (the golden at tag `v0.6.0`, path
//!   `crates/oce-api/tests/fixtures/blob/trim_and_respond_have_hol_false.oceb`; SHA-256
//!   `3099f709aadb3f3e190e1d77dd7f0979d202f8bb4439b89ea0ce7e68b910a304`). The sequence samples
//!   its requests on a `SampleTrigger`.
//! - `fixtures/state_engine_0_6_0.hex`: the snapshot of `fixtures/pulse_snapshot.jsonld`
//!   (`SampleTrigger(1 s)` into a `TriggeredSampler`, beside a `Change` into an `OnCounter` and a
//!   `Latch`) after frames at 0, 1 and 2 s with `u` false, true, false and `uR = 10 + t`,
//!   captured by a scratch program on a source export of tag `v0.6.0` (commit `14d97c76`;
//!   SHA-256 of the file `19a0acd9c197fd665e6a29bef013d56a6d5b27caf793d9974bb7aa3c2e0df31d`).
//!   [`this_builds_capture`] repeats the recipe here.
//! - `fixtures/state_engine_0_6_0_stage.hex`: the snapshot of `stage_settled_state.rs`'s
//!   document (one `CDL.Integers.Stage`, `n = 2`, `holdDuration = 1 s`) after frames at 0 and
//!   1 s with `u` 0.0 and 0.3, captured the same way on tag `v0.6.0` (SHA-256 of the file
//!   `672a304fdf0549d1e713140cff2ebabc1638be911a450343abe2d5450b781165`). The block fired at
//!   1 s, and release 0.6.0 stored that frame's own evaluation: the condition word is 1. Since
//!   issue #874 the block stores the settled state of a firing frame, with
//!   `state_contract_revision` unchanged, so the same words have another meaning: its version
//!   refuses the 0.6.0 snapshot. Since issue #1231 the block stores seven words (the previous
//!   time is the snapshot's own), so stamped with this version by hand the 0.6.0 snapshot is
//!   refused at the block's state length, and its first seven words, written into this build's
//!   capture, by the state contract's equality on the condition word.

use oce_api::{Engine, EngineStateError, EngineStateSnapshot, EngineVersion, OcError};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, FORMAT_VERSION, decode};

use crate::blob_image::restamped;
use crate::settled_event_state::{frame, loaded};
use crate::stage_settled_state;
// The snapshot byte helpers are declared once in this binary, by `state_old_layout`.
use crate::state_old_layout::snapshot_bytes::{
    ABI_FIELD, BODY_LENGTH_FIELD, FORMAT_FIELD, HEADER_BYTES, TRAILER_BYTES, VERSION_FIELD,
    computed_trailer, fingerprint, manifest_range, reseal, restamp, restore_from_bytes,
    stamped_version, trailer, unhex, version_field, with_skipped_total,
};

/// The `trim_and_respond_have_hol_false` blob as release 0.6.0 encoded it.
const RELEASE_0_6_0: &[u8] = include_bytes!("fixtures/blob_engine_0_6_0.oceb");
/// The same document's blob as this build encodes it (the checked-in golden).
const SAME_DOCUMENT_NOW: &[u8] =
    include_bytes!("fixtures/blob/trim_and_respond_have_hol_false.oceb");

const ENGINE_0_6_0: EngineVersion = EngineVersion {
    major: 0,
    minor: 6,
    patch: 0,
};

/// Where a blob header carries the engine version.
const VERSION_BYTES: core::ops::Range<usize> = 8..14;

fn release_0_6_0_snapshot() -> Vec<u8> {
    unhex(include_str!("fixtures/state_engine_0_6_0.hex"))
}

fn release_0_6_0_stage_snapshot() -> Vec<u8> {
    unhex(include_str!("fixtures/state_engine_0_6_0_stage.hex"))
}

/// The stage's eight state words in the 0.6.0 snapshot: `y = 1`, `tNext = 2`, thresholds 0.5
/// and 0, the checks against the thresholds before the firing (both true), the firing condition
/// (1) and the frame time 1 s.
const STAGE_WORDS_0_6_0: [u64; 8] = [
    1,
    0x4000_0000_0000_0000,
    0x3fe0_0000_0000_0000,
    0,
    1,
    1,
    1,
    0x3ff0_0000_0000_0000,
];

/// The Stage recipe on this build: the engine after its two frames.
fn stage_after_the_recipe_frames() -> Engine {
    let mut engine = stage_settled_state::loaded();
    for (t, u) in [(0.0, 0.0), (1.0, 0.3)] {
        stage_settled_state::frame(&mut engine, t, u);
    }
    engine
}

/// Where the stage's eight words sit in `bytes`, found by their 0.6.0 values.
fn stage_region(bytes: &[u8]) -> usize {
    let region: Vec<u8> = STAGE_WORDS_0_6_0
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    let found: Vec<usize> = (0..=bytes.len() - region.len())
        .filter(|&at| bytes[at..at + region.len()] == region[..])
        .collect();
    assert_eq!(found.len(), 1, "the stage's region is found once");
    found[0]
}

/// The fixture's recipe on this build: the engine after its three frames.
fn after_the_recipe_frames() -> Engine {
    let mut engine = loaded();
    for (t, u) in [(0.0, false), (1.0, true), (2.0, false)] {
        frame(&mut engine, t, u);
    }
    engine
}

/// This build's snapshot of the state the fixture holds.
fn this_builds_capture() -> Vec<u8> {
    after_the_recipe_frames()
        .state_snapshot()
        .expect("captures")
        .into_bytes()
}

#[test]
fn release_0_6_0_blob_is_sound_in_every_respect_but_its_engine_version() {
    assert_eq!(&RELEASE_0_6_0[..4], b"OCEB");
    assert_eq!(
        u16::from_le_bytes([RELEASE_0_6_0[4], RELEASE_0_6_0[5]]),
        FORMAT_VERSION
    );
    assert_eq!(RELEASE_0_6_0[VERSION_BYTES], [0, 0, 6, 0, 0, 0]);
    let total = u32::from_le_bytes(RELEASE_0_6_0[16..20].try_into().unwrap());
    assert_eq!(usize::try_from(total).unwrap(), RELEASE_0_6_0.len());
    let body_end = RELEASE_0_6_0.len() - 4;
    assert_eq!(
        u32::from_le_bytes(RELEASE_0_6_0[body_end..].try_into().unwrap()),
        oce_graph::blob::crc32c(&RELEASE_0_6_0[..body_end])
    );
}

#[test]
fn release_0_6_0_blob_is_refused_by_its_engine_version() {
    assert_ne!(ENGINE_0_6_0, ENGINE_VERSION);
    assert_eq!(
        decode(RELEASE_0_6_0).err(),
        Some(BlobError::EngineVersionMismatch {
            found: ENGINE_0_6_0,
            expected: ENGINE_VERSION,
        })
    );
    assert!(matches!(
        Executable::from_blob(RELEASE_0_6_0),
        Err(BlobError::EngineVersionMismatch { found, expected })
            if found == ENGINE_0_6_0 && expected == ENGINE_VERSION
    ));
    // The facade's summary reader refuses it the same way: it describes no other version's bytes.
    assert!(matches!(
        oce_api::inspect_blob(RELEASE_0_6_0),
        Err(OcError::Blob(BlobError::EngineVersionMismatch { found, expected }))
            if found == ENGINE_0_6_0 && expected == ENGINE_VERSION
    ));
}

#[test]
fn release_0_6_0_blob_under_this_version_is_refused_by_the_sample_triggers_signature() {
    // What the version stands in front of: with its version bytes and CRC rewritten the 0.6.0
    // blob is refused one check later, by the signature hash of `SampleTrigger`, which covers
    // the state length. The blob has the length of this build's golden of the same document:
    // a state word count is a field, and the initial state is a CRC, not the words.
    let moved = restamped(RELEASE_0_6_0);
    assert_eq!(moved.len(), SAME_DOCUMENT_NOW.len());
    assert_ne!(moved, SAME_DOCUMENT_NOW);
    assert!(decode(SAME_DOCUMENT_NOW).is_ok());
    match decode(&moved).err() {
        Some(BlobError::ClassSignatureMismatch {
            expected, found, ..
        }) => {
            // The two hashes are the `SampleTrigger` rows of the class-signature golden, at
            // release 0.6.0 and now.
            let pinned = include_str!("fixtures/blob/class_signatures.tsv");
            let row = pinned
                .lines()
                .find(|line| line.ends_with("\tCDL.Logical.Sources.SampleTrigger"))
                .expect("a SampleTrigger row");
            assert!(row.contains(&format!("{expected:016x}")), "{row}");
            assert!(!row.contains(&format!("{found:016x}")), "{row}");
        }
        other => panic!("expected ClassSignatureMismatch, got {other:?}"),
    }
}

#[test]
fn release_0_6_0_blob_damaged_after_its_version_field_is_still_refused_by_its_version() {
    let mut short = RELEASE_0_6_0.to_vec();
    short.pop();
    let mut trailer = RELEASE_0_6_0.to_vec();
    *trailer.last_mut().unwrap() ^= 0x01;
    let mut body = RELEASE_0_6_0.to_vec();
    body[52..].fill(0xa5);
    for (what, bytes) in [
        ("one byte short", short),
        ("a flipped trailer bit", trailer),
        ("a body of noise", body),
    ] {
        assert_eq!(
            decode(&bytes).err(),
            Some(BlobError::EngineVersionMismatch {
                found: ENGINE_0_6_0,
                expected: ENGINE_VERSION,
            }),
            "{what}"
        );
    }
}

#[test]
fn release_0_6_0_snapshot_is_sound_in_every_respect_but_its_engine_version() {
    // A whole, uncorrupted snapshot: both revisions, a consistent length, a valid trailer and a
    // fingerprint that matches the manifest under the version it carries.
    let bytes = release_0_6_0_snapshot();
    assert_eq!(&bytes[..8], b"OCESTAT\0");
    assert_eq!(bytes[FORMAT_FIELD], 1u32.to_le_bytes());
    assert_eq!(bytes[ABI_FIELD], 1u32.to_le_bytes());
    assert_eq!(bytes[VERSION_FIELD], [0, 0, 6, 0, 0, 0]);
    assert_eq!(stamped_version(&bytes), ENGINE_0_6_0);
    let body = u64::from_le_bytes(bytes[BODY_LENGTH_FIELD].try_into().unwrap());
    assert_eq!(
        usize::try_from(body).unwrap() + HEADER_BYTES + TRAILER_BYTES,
        bytes.len()
    );
    assert_eq!(trailer(&bytes), computed_trailer(&bytes));
    let manifest = manifest_range(&bytes, HEADER_BYTES);
    assert_eq!(
        u128::from_le_bytes(bytes[HEADER_BYTES..HEADER_BYTES + 16].try_into().unwrap()),
        fingerprint(1, ENGINE_0_6_0, &bytes[manifest])
    );
}

#[test]
fn release_0_6_0_snapshot_is_refused_by_its_engine_version() {
    assert_ne!(ENGINE_0_6_0, ENGINE_VERSION);
    match EngineStateSnapshot::from_bytes(&release_0_6_0_snapshot()) {
        Err(EngineStateError::EngineVersionMismatch { found, expected }) => {
            assert_eq!((found, expected), (ENGINE_0_6_0, ENGINE_VERSION));
        }
        Err(other) => panic!("expected EngineVersionMismatch, got {other:?}"),
        Ok(_) => panic!("a snapshot of release 0.6.0 was accepted"),
    }
}

#[test]
fn host_restore_path_stops_at_decode_for_the_release_0_6_0_snapshot() {
    let mut target = loaded();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    match restore_from_bytes(&mut target, &release_0_6_0_snapshot()) {
        Err(OcError::State(EngineStateError::EngineVersionMismatch { found, expected })) => {
            assert_eq!((found, expected), (ENGINE_0_6_0, ENGINE_VERSION));
        }
        other => panic!("expected EngineVersionMismatch, got {other:?}"),
    }
    // The target keeps its load state and its restore window: this build's own capture of the
    // same state still restores into it.
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);
    let captured = this_builds_capture();
    restore_from_bytes(&mut target, &captured).unwrap();
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), captured);
}

#[test]
fn release_0_6_0_snapshot_stamped_with_this_version_is_refused_by_its_state_length() {
    // What the version stands in front of: stamped with this version by hand (version field,
    // fingerprint, trailer; `restamp` shares no code with the codec) the 0.6.0 snapshot is a
    // whole snapshot of another execution. It holds one state word for the `SampleTrigger`
    // where this build holds two, so this build's capture of the same recipe is longer and the
    // restore refuses the old one without touching the target. (The skipped total, which no
    // release before 0.13.0 wrote, is put in first; without it the body does not decode.)
    let moved = with_skipped_total(&restamp(&release_0_6_0_snapshot(), ENGINE_VERSION));
    let captured = this_builds_capture();
    assert_eq!(moved.len() + 8, captured.len(), "one more state word");
    let mut target = loaded();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    match restore_from_bytes(&mut target, &moved) {
        Err(OcError::State(EngineStateError::IncompatibleExecution { subject, .. })) => {
            assert_eq!(
                subject,
                "block http://example.org#pulse_snapshot.s1 state length"
            );
        }
        other => panic!("expected IncompatibleExecution, got {other:?}"),
    }
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);
}

#[test]
fn release_0_6_0_snapshot_with_only_its_version_bytes_edited_fails_its_trailer_then_fingerprint() {
    // A host cannot move the snapshot forward by rewriting the six version bytes: the trailer
    // covers them, and with the trailer recomputed the fingerprint, which covers them too, does
    // not match its manifest.
    let mut edited = release_0_6_0_snapshot();
    edited[VERSION_FIELD].copy_from_slice(&version_field(ENGINE_VERSION));
    match EngineStateSnapshot::from_bytes(&edited) {
        Err(EngineStateError::IntegrityMismatch { expected, found }) => assert_eq!(
            (expected, found),
            (computed_trailer(&edited), trailer(&edited))
        ),
        Err(other) => panic!("expected IntegrityMismatch, got {other:?}"),
        Ok(_) => panic!("an edited 0.6.0 snapshot was accepted"),
    }
    reseal(&mut edited);
    match EngineStateSnapshot::from_bytes(&edited) {
        Err(EngineStateError::MalformedSnapshot { offset, detail }) => assert_eq!(
            (offset, detail.as_str()),
            (
                HEADER_BYTES as u64,
                "execution fingerprint does not match its manifest"
            )
        ),
        Err(other) => panic!("expected MalformedSnapshot, got {other:?}"),
        Ok(_) => panic!("an edited and resealed 0.6.0 snapshot was accepted"),
    }
}

#[test]
fn release_0_6_0_stage_snapshot_is_sound_and_refused_by_its_engine_version() {
    let bytes = release_0_6_0_stage_snapshot();
    assert_eq!(&bytes[..8], b"OCESTAT\0");
    assert_eq!(bytes[FORMAT_FIELD], 1u32.to_le_bytes());
    assert_eq!(bytes[ABI_FIELD], 1u32.to_le_bytes());
    assert_eq!(stamped_version(&bytes), ENGINE_0_6_0);
    assert_eq!(trailer(&bytes), computed_trailer(&bytes));
    let manifest = manifest_range(&bytes, HEADER_BYTES);
    assert_eq!(
        u128::from_le_bytes(bytes[HEADER_BYTES..HEADER_BYTES + 16].try_into().unwrap()),
        fingerprint(1, ENGINE_0_6_0, &bytes[manifest])
    );
    stage_region(&bytes);
    let mut target = stage_settled_state::loaded();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    match restore_from_bytes(&mut target, &bytes) {
        Err(OcError::State(EngineStateError::EngineVersionMismatch { found, expected })) => {
            assert_eq!((found, expected), (ENGINE_0_6_0, ENGINE_VERSION));
        }
        other => panic!("expected EngineVersionMismatch, got {other:?}"),
    }
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);
}

#[test]
fn release_0_6_0_stage_words_under_this_version_are_refused_by_length_then_by_the_condition_word() {
    // What the version stands in front of. Stamped with this version and given a skipped total
    // by hand, the 0.6.0 snapshot is one state word longer than this build's capture of the
    // same recipe: the block stored its previous time, which is now the snapshot's own (issue
    // #1231). The restore refuses it at the block's state length.
    let moved = with_skipped_total(&restamp(&release_0_6_0_stage_snapshot(), ENGINE_VERSION));
    let captured = stage_after_the_recipe_frames()
        .state_snapshot()
        .expect("captures")
        .into_bytes();
    assert_eq!(moved.len(), captured.len() + 8, "one state word fewer");
    let mut target = stage_settled_state::loaded();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    match restore_from_bytes(&mut target, &moved) {
        Err(OcError::State(EngineStateError::IncompatibleExecution {
            subject,
            snapshot,
            target,
        })) => {
            assert!(
                subject.ends_with("stage_settled.sta state length"),
                "{subject}"
            );
            assert_eq!((snapshot.as_str(), target.as_str()), ("8", "7"));
        }
        other => panic!("expected IncompatibleExecution, got {other:?}"),
    }
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);

    // The seven words the two layouts share differ in two: the check against the upper
    // threshold (word 4) and the condition (word 6), which this build stores settled. The
    // 0.6.0 snapshot's eighth word is the frame time, 1 s, which is this capture's own time.
    let released: [u64; 7] = STAGE_WORDS_0_6_0[..7].try_into().unwrap();
    assert_eq!(STAGE_WORDS_0_6_0[7], 1.0_f64.to_bits());
    let mut settled = released;
    (settled[4], settled[6]) = (0, 0);
    let region: Vec<u8> = settled.iter().flat_map(|word| word.to_le_bytes()).collect();
    let found: Vec<usize> = (0..=captured.len() - region.len())
        .filter(|&at| captured[at..at + region.len()] == region[..])
        .collect();
    assert_eq!(found.len(), 1, "the stage's region is found once");
    let at = found[0];
    // This build's capture holding the 0.6.0 words is refused by the condition word.
    let mut carried = captured.clone();
    for (index, word) in released.iter().enumerate() {
        carried[at + index * 8..at + (index + 1) * 8].copy_from_slice(&word.to_le_bytes());
    }
    reseal(&mut carried);
    assert_ne!(trailer(&carried), trailer(&captured));
    match restore_from_bytes(&mut target, &carried) {
        Err(OcError::State(EngineStateError::InvalidBlockState { block, detail })) => {
            assert!(block.ends_with("stage_settled.sta"), "{block}");
            assert!(detail.contains("when-condition word"), "{detail}");
        }
        other => panic!("expected InvalidBlockState, got {other:?}"),
    }
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);
    // The equality is the only check in front of it: with word 6 rewritten to the condition of
    // the other words (false: 1 s is before `tNext = 2 s`) and the trailer recomputed, it
    // restores. Word 4 keeps the 0.6.0 meaning, a value the contract cannot tell from a settled
    // one while word 5 is 1 (`integers_stage_state_tests.rs` pins that blind spot).
    let mut repaired = carried;
    repaired[at + 6 * 8..at + 7 * 8].copy_from_slice(&0u64.to_le_bytes());
    reseal(&mut repaired);
    restore_from_bytes(&mut target, &repaired).expect("restores");
}
