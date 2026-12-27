//! The exported manifest: what an engine refuses to export, and what the decoder refuses to read.
//! `state_manifest_refusal_tests.rs` changes each field of the content, and `snapshot_fit_tests.rs`
//! compares the length, the bytes and the identity of every fixture's export.

use oce_graph::blob::ENGINE_VERSION;

use crate::tests::common::advance_synthetic;
use crate::tests::state_images::{BODY, TRAILER, fnv, framed, manifest_of, put_text, reseal};
use crate::{Engine, EngineStateError, EngineStateSnapshot, OcError, ProgramManifest, Value};

const MINIMAL_LOOP: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
/// Offset of the engine version, and of the body length behind it.
const VERSION: usize = 16;
const BODY_LENGTH: usize = 22;

fn engine() -> Engine {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MINIMAL_LOOP).unwrap();
    engine
}

fn exported() -> Vec<u8> {
    engine().program_manifest().unwrap().as_bytes().to_vec()
}

/// Offset of the manifest's own length, behind the model id.
fn manifest_length(bytes: &[u8]) -> usize {
    let id: [u8; 4] = bytes[BODY..BODY + 4].try_into().unwrap();
    BODY + 4 + u32::from_le_bytes(id) as usize
}

/// Where the decoder refuses `bytes`, and why.
fn refused(bytes: &[u8]) -> (usize, String) {
    match ProgramManifest::from_bytes(bytes) {
        Err(EngineStateError::MalformedSnapshot { offset, detail }) => (offset as usize, detail),
        other => panic!("expected MalformedSnapshot, got {other:?}"),
    }
}

/// [`refused`], of `bytes` with `patch` at `at` and a trailer that matches.
fn refusal(bytes: &[u8], at: usize, patch: &[u8]) -> (usize, String) {
    let mut edited = bytes.to_vec();
    edited[at..at + patch.len()].copy_from_slice(patch);
    assert_ne!(edited, bytes, "an edit at {at}");
    reseal(&mut edited);
    refused(&edited)
}

#[test]
fn an_export_is_the_programs_and_never_the_runs() {
    let mut engine = engine();
    let first = engine.program_manifest().unwrap();
    for time in 0..3 {
        advance_synthetic(&mut engine, f64::from(time)).unwrap();
        let later = engine.program_manifest().unwrap();
        assert_eq!(later.as_bytes(), first.as_bytes());
    }
    let decoded = ProgramManifest::from_bytes(first.as_bytes()).unwrap();
    assert_eq!(decoded.as_bytes(), first.as_bytes());
    assert_eq!(decoded.identity(), first.identity());
    assert_eq!(decoded.model_id(), first.model_id());
    first.compare(&decoded).unwrap();
    let snapshot = engine.state_snapshot().unwrap();
    assert_eq!(snapshot.program_identity(), first.identity());
    assert_eq!(snapshot.model_id(), first.model_id());
}

#[test]
fn an_export_needs_a_loaded_model_with_no_edit_waiting() {
    assert!(matches!(
        Engine::new().program_manifest(),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel
        })
    ));
    let mut engine = engine();
    let before = engine.program_manifest().unwrap();
    engine.halt().unwrap();
    engine.program_manifest().unwrap();
    let (path, value) = engine
        .params()
        .iter()
        .find_map(|(path, value, _)| match value {
            Value::Real(value) => Some((path.clone(), value + 1.0)),
            _ => None,
        })
        .unwrap();
    engine.set_param(&path, Value::Real(value)).unwrap();
    assert!(matches!(
        engine.program_manifest(),
        Err(OcError::State {
            source: EngineStateError::PendingParameterEdits
        })
    ));
    let _ = engine.resume().unwrap();
    let after = engine.program_manifest().unwrap();
    assert_ne!(after.identity(), before.identity());
    match before.compare(&after) {
        Err(EngineStateError::IncompatibleExecution { subject, .. }) => {
            assert_eq!(subject, format!("parameter {path}"));
        }
        other => panic!("expected the edited parameter, got {other:?}"),
    }
}

#[test]
fn every_truncation_and_every_single_bit_change_is_a_typed_refusal() {
    let mut bytes = exported();
    for length in 0..bytes.len() {
        let at = if length < BODY + TRAILER {
            0
        } else {
            BODY_LENGTH
        };
        assert_eq!(refused(&bytes[..length]).0, at, "length {length}");
    }
    for at in 0..bytes.len() {
        for bit in 0..8 {
            bytes[at] ^= 1 << bit;
            let refused = ProgramManifest::from_bytes(&bytes).unwrap_err();
            let expected = match at {
                0..8 => matches!(
                    refused,
                    EngineStateError::MalformedSnapshot { offset: 0, .. }
                ),
                8..12 => matches!(refused, EngineStateError::UnsupportedFormat { .. }),
                VERSION..BODY_LENGTH => {
                    matches!(refused, EngineStateError::EngineVersionMismatch { .. })
                }
                BODY_LENGTH..BODY => matches!(
                    refused,
                    EngineStateError::MalformedSnapshot { offset, .. }
                        if offset == BODY_LENGTH as u64
                ),
                _ => matches!(refused, EngineStateError::IntegrityMismatch { .. }),
            };
            assert!(expected, "bit {bit} of byte {at}: {refused:?}");
            bytes[at] ^= 1 << bit;
        }
    }
    ProgramManifest::from_bytes(&bytes).unwrap();
}

/// Every bit of the body, turned on its own under a trailer that matches: the decoder refuses the
/// bytes or reads another program out of them, and never panics.
#[test]
fn a_changed_body_under_a_matching_trailer_is_refused_or_another_program() {
    let mut bytes = exported();
    let original = ProgramManifest::from_bytes(&bytes).unwrap();
    let model_id = BODY + 4..manifest_length(&bytes);
    let (mut refused, mut read) = (0, 0);
    for at in BODY..bytes.len() - TRAILER {
        for bit in 0..8 {
            bytes[at] ^= 1 << bit;
            reseal(&mut bytes);
            match ProgramManifest::from_bytes(&bytes) {
                Err(EngineStateError::MalformedSnapshot { offset, .. }) => {
                    assert!((BODY as u64..bytes.len() as u64).contains(&offset));
                    refused += 1;
                }
                Err(other) => panic!("bit {bit} of byte {at}: {other:?}"),
                Ok(other) => {
                    // The model id is a label. Every other byte is the program's.
                    let same = model_id.contains(&at);
                    assert_eq!(other.identity() == original.identity(), same, "byte {at}");
                    assert_eq!(original.compare(&other).is_ok(), same, "byte {at}");
                    read += 1;
                }
            }
            bytes[at] ^= 1 << bit;
        }
    }
    assert!(refused > 0 && read > 0, "{refused} refused, {read} read");
}

#[test]
fn the_size_cap_the_two_magics_and_the_engine_version_are_checked_first() {
    let cap = crate::state::MAX_SNAPSHOT_BYTES;
    let too_long = vec![0; usize::try_from(cap).unwrap() + 1];
    assert!(matches!(
        ProgramManifest::from_bytes(&too_long),
        Err(EngineStateError::SnapshotTooLarge { actual_bytes, max_bytes })
            if actual_bytes == cap + 1 && max_bytes == cap
    ));
    let mut bytes = exported();
    let snapshot = engine().state_snapshot().unwrap().into_bytes();
    assert_eq!(
        refused(&snapshot),
        (0, "invalid program-manifest magic".into())
    );
    match EngineStateSnapshot::from_bytes(&bytes) {
        Err(EngineStateError::MalformedSnapshot { offset: 0, detail }) => {
            assert_eq!(detail, "invalid state-snapshot magic");
        }
        other => panic!("{:?}", other.map(drop)),
    }
    assert_eq!(
        refused(&bytes[..BODY + TRAILER - 1]),
        (
            0,
            "program manifest is shorter than the fixed header and trailer".into()
        )
    );
    bytes[BODY_LENGTH - 2] ^= 1;
    reseal(&mut bytes);
    assert!(matches!(
        ProgramManifest::from_bytes(&bytes),
        Err(EngineStateError::EngineVersionMismatch { found, expected })
            if found.patch == ENGINE_VERSION.patch ^ 1 && expected == ENGINE_VERSION
    ));
}

#[test]
fn the_model_id_and_the_manifest_length_are_bounded_before_use() {
    let bytes = exported();
    for length in [257, u32::MAX] {
        assert_eq!(
            refusal(&bytes, BODY, &length.to_le_bytes()),
            (
                BODY,
                format!("model id is {length} bytes long, outside 0 to 256")
            )
        );
    }
    assert_eq!(
        refusal(&bytes, BODY + 4, &[0xff]),
        (BODY + 4, "string is not valid UTF-8".into())
    );
    // The manifest fills the body, so any other length is wrong, however near or far.
    let at = manifest_length(&bytes);
    let fills = (bytes.len() - TRAILER - at - 8) as u64;
    assert_eq!(bytes[at..at + 8], fills.to_le_bytes());
    for length in [0, fills - 1, fills + 1, u64::from(u32::MAX), u64::MAX] {
        assert_eq!(
            refusal(&bytes, at, &length.to_le_bytes()),
            (
                at,
                format!("manifest length {length} does not fill the rest of the body")
            )
        );
    }
    // The longest model id, 256 bytes, and none at all.
    let encoded = &bytes[at..bytes.len() - TRAILER];
    for (id, reads) in [(0, true), (256, true), (257, false)] {
        let mut body = Vec::new();
        put_text(&mut body, &"i".repeat(id));
        body.extend_from_slice(encoded);
        let read = ProgramManifest::from_bytes(&framed(b"OCEPROG\0", 1, &body));
        assert_eq!(read.is_ok(), reads, "an id of {id} bytes");
    }
}

/// Each count in front of a list claims more entries than the bytes behind it can hold. The
/// decoder compares it with what is left before it reserves anything for the list.
#[test]
fn a_hostile_count_is_refused_before_its_list_is_reserved() {
    let bytes = exported();
    let start = manifest_length(&bytes) + 8;
    assert_eq!(bytes[start], 0, "a portable program");
    let remaining = |at: usize| (bytes.len() - TRAILER - at - 4) as u32;
    // The enumerations' count, which is zero, and the blocks' count behind it.
    for at in [start + 1, start + 5] {
        for count in [remaining(at), remaining(at) + 1, u32::MAX] {
            let (offset, detail) = refusal(&bytes, at, &count.to_le_bytes());
            assert!(
                (at..bytes.len()).contains(&offset),
                "count {count} at {at}: {offset} {detail}"
            );
        }
    }
    // The body can end inside any list of the canonical encoding.
    let encoded = &bytes[start..bytes.len() - TRAILER];
    for length in 0..encoded.len() {
        let mut body = Vec::new();
        put_text(&mut body, "");
        body.extend_from_slice(&(length as u64).to_le_bytes());
        body.extend_from_slice(&encoded[..length]);
        refused(&framed(b"OCEPROG\0", 1, &body));
    }
}

#[test]
fn one_program_under_two_abi_revisions_is_two_programs() {
    let ours = engine().program_manifest().unwrap();
    let theirs =
        crate::tests::state_images::export_of(2, &manifest_of(&engine())).expect("decodes");
    assert_ne!(ours.identity(), theirs.identity());
    for (left, right, revisions) in [(&ours, &theirs, ("1", "2")), (&theirs, &ours, ("2", "1"))] {
        match left.compare(right) {
            Err(EngineStateError::IncompatibleExecution {
                subject,
                snapshot,
                target,
            }) => {
                assert_eq!(subject, "execution-state ABI revision");
                assert_eq!((snapshot.as_str(), target.as_str()), revisions);
            }
            other => panic!("expected the revisions, got {other:?}"),
        }
    }
    assert_eq!(fnv(b""), 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
}
