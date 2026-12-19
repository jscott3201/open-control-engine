//! The content id does not cover how the engine stores a class's state (issue #1234): it records
//! each block's class identity hash (`oce_blocks::class_identity_hash`), which leaves out the
//! state length, the state-contract revision and the target-bound flag. The blob keeps the class
//! signature hash and the snapshot its state lengths, so an artefact of another layout is still
//! refused with a typed error.
//!
//! The pair of layouts here is a real one. Releases 0.5.0 and 0.6.0 stored one state word for
//! `CDL.Logical.Sources.SampleTrigger` and this build stores two (issue #835), with the ports,
//! rules and defaults the class had: `oce-blocks`'s `class_signature_identity_tests.rs` shows
//! that today's record with one word has the released signature hash, the constant below, and
//! today's identity hash. The registry is static, so the test cannot load one document under two
//! layouts; it shows instead that the id's bytes take the class from the identity hash alone.

use oce_api::{EngineStateError, OcError};
use oce_graph::blob::{BlobError, ENGINE_VERSION, decode};

use crate::blob_image::rechecksum;
use crate::settled_event_state::loaded;
use crate::state_old_layout::snapshot_bytes::{
    restamp, restore_from_bytes, unhex, with_skipped_total,
};

const SAMPLE_TRIGGER: &str = "CDL.Logical.Sources.SampleTrigger";

/// `SampleTrigger`'s class signature hash when it stored one state word.
const SAMPLE_TRIGGER_WITH_ONE_STATE_WORD: u64 = 0x7e9a_42ca_e1e2_f6b9;

/// The `trim_and_respond_have_hol_false` blob as release 0.6.0 encoded it.
const RELEASE_0_6_0: &[u8] = include_bytes!("fixtures/blob_engine_0_6_0.oceb");
/// The same document's blob as this build encodes it (the checked-in golden).
const SAME_DOCUMENT_NOW: &[u8] =
    include_bytes!("fixtures/blob/trim_and_respond_have_hol_false.oceb");

/// Where `bytes` holds `class_path` followed by eight bytes: each position of those eight.
fn hashes_after(bytes: &[u8], class_path: &str) -> Vec<usize> {
    let path = class_path.as_bytes();
    (0..bytes.len().saturating_sub(path.len() + 8))
        .filter(|&at| &bytes[at..at + path.len()] == path)
        .map(|at| at + path.len())
        .collect()
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

#[test]
fn the_released_blob_carries_the_one_word_signature_hash_and_this_build_another() {
    let then = hashes_after(RELEASE_0_6_0, SAMPLE_TRIGGER);
    let now = hashes_after(SAME_DOCUMENT_NOW, SAMPLE_TRIGGER);
    assert_eq!((then.len(), now.len()), (1, 1), "one class record each");
    assert_eq!(
        u64_at(RELEASE_0_6_0, then[0]),
        SAMPLE_TRIGGER_WITH_ONE_STATE_WORD
    );
    let signature = oce_blocks::class_signature_hash(SAMPLE_TRIGGER).unwrap();
    assert_eq!(u64_at(SAME_DOCUMENT_NOW, now[0]), signature);
    assert_ne!(signature, SAMPLE_TRIGGER_WITH_ONE_STATE_WORD);
}

#[test]
fn the_content_id_bytes_name_each_class_by_its_identity_hash() {
    // The snapshot fixture's document holds one `SampleTrigger`. Its canonical bytes carry the
    // class path once, followed by the identity hash: not the signature hash of either layout.
    let engine = loaded();
    let bytes = engine.canonical_content_bytes().unwrap();
    let at = hashes_after(&bytes, SAMPLE_TRIGGER);
    assert_eq!(at.len(), 1, "one SampleTrigger block");
    let recorded = u64_at(&bytes, at[0]);
    assert_eq!(
        Some(recorded),
        oce_blocks::class_identity_hash(SAMPLE_TRIGGER).map(|identity| identity.get())
    );
    assert_ne!(
        Some(recorded),
        oce_blocks::class_signature_hash(SAMPLE_TRIGGER)
    );
    assert_ne!(recorded, SAMPLE_TRIGGER_WITH_ONE_STATE_WORD);
}

#[test]
fn no_document_of_the_corpus_records_a_class_signature_hash_in_its_id_bytes() {
    // Every block record of every G36 fixture: the eight bytes after the class path are the
    // class's identity hash. A signature hash anywhere would bring the state layout back.
    let mut records = 0;
    for name in crate::content_id_corpus::corpus() {
        let engine =
            crate::content_id_corpus::load(&crate::content_id_corpus::fixture_bytes(&name));
        let bytes = engine.canonical_content_bytes().unwrap();
        for entry in oce_blocks::catalog() {
            // A class path that is a prefix of another (`CDL.Reals.Add`, `CDL.Reals.AddParameter`)
            // is told apart by the length field in front of it.
            let mut needle = (entry.class_path.len() as u32).to_le_bytes().to_vec();
            needle.extend_from_slice(entry.class_path.as_bytes());
            let identity = oce_blocks::class_identity_hash(entry.class_path).unwrap();
            for at in 0..bytes.len().saturating_sub(needle.len() + 8) {
                if bytes[at..at + needle.len()] == needle[..] {
                    assert_eq!(
                        u64_at(&bytes, at + needle.len()),
                        identity.get(),
                        "{name}: {}",
                        entry.class_path
                    );
                    records += 1;
                }
            }
        }
    }
    assert!(records > 1000, "{records} block records checked");
}

#[test]
fn a_blob_with_the_other_layouts_signature_hash_is_refused_by_that_class() {
    // This build's golden with the one field rewritten and the checksum recomputed: the class
    // table is checked before any block, so the refusal names the class and both hashes.
    let mut other = SAME_DOCUMENT_NOW.to_vec();
    let at = hashes_after(&other, SAMPLE_TRIGGER)[0];
    other[at..at + 8].copy_from_slice(&SAMPLE_TRIGGER_WITH_ONE_STATE_WORD.to_le_bytes());
    rechecksum(&mut other);
    assert!(decode(SAME_DOCUMENT_NOW).is_ok());
    match decode(&other).err() {
        Some(BlobError::ClassSignatureMismatch {
            expected, found, ..
        }) => {
            assert_eq!(found, SAMPLE_TRIGGER_WITH_ONE_STATE_WORD);
            assert_eq!(
                Some(expected),
                oce_blocks::class_signature_hash(SAMPLE_TRIGGER)
            );
        }
        other => panic!("expected ClassSignatureMismatch, got {other:?}"),
    }
    // The facade's summary of it carries the same verdict.
    let summary = oce_api::inspect_blob(&other).expect("well formed");
    assert!(matches!(
        summary.decode_refusal,
        Some(BlobError::ClassSignatureMismatch { .. })
    ));
}

#[test]
fn a_snapshot_of_the_other_layout_is_refused_at_its_state_length_and_changes_nothing() {
    // The released snapshot of the fixture's document, stamped with this version and given the
    // skipped total by hand: one state word for the `SampleTrigger` where this build holds two.
    let released = unhex(include_str!("fixtures/state_engine_0_6_0.hex"));
    let other = with_skipped_total(&restamp(&released, ENGINE_VERSION));
    let mut target = loaded();
    let id = target.content_id().unwrap();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    match restore_from_bytes(&mut target, &other) {
        Err(OcError::State(EngineStateError::IncompatibleExecution {
            subject,
            snapshot,
            target,
        })) => {
            assert_eq!(
                subject,
                "block http://example.org#pulse_snapshot.s1 state length"
            );
            assert_eq!((snapshot.as_str(), target.as_str()), ("1", "2"));
        }
        other => panic!("expected IncompatibleExecution, got {other:?}"),
    }
    assert_eq!(target.state_snapshot().unwrap().as_bytes(), at_load);
    assert_eq!(target.content_id().unwrap(), id);
}
