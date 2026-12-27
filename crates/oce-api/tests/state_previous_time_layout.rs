//! A blob and a state snapshot of the layout in which the Logical timing classes stored a
//! previous time, presented to this build (issue #1231, rule 10 of the agent guide).
//!
//! The words went inside one engine version: `development` carried 0.13.0 before and after, so
//! the version field in each header, which separates the layouts of different releases
//! (`engine_0_12_0_artefacts.rs`), did not separate these. Since 0.14.0 (issue #1212) it does, and
//! each fixture is refused by `EngineVersionMismatch` first. What separated them until then still
//! stands behind the version, so each test also presents its fixture restamped in memory with
//! this build's version:
//!
//! - **The blob**: its class table carries each class's signature hash, which covers the class's
//!   state length. `Logical.Proof` had 24 state words and has 19, so decoding stops at
//!   [`BlobError::ClassSignatureMismatch`] for class 0, before any state is allocated.
//! - **The snapshot**: it carries its program's manifest, as every snapshot did until 0.14.0 (issue
//!   #1261), so under this build's version decoding stops at the start of the body with
//!   [`EngineStateError::MalformedSnapshot`]. That holds for every model, with or without such a
//!   class (`reals_previous_time_layout.rs`), and for the layout with the skipped total that
//!   `development` wrote last (issue #1232). The program stands behind it: the test also writes
//!   the fixture's state in this build's layout, which decodes, and a restore then refuses it as
//!   [`EngineStateError::ProgramMismatch`]. The comparison of the two manifests names the reason,
//!   the block's state length, 24 against 19.
//!   Both leave the target unchanged.
//!
//! Every class that lost a word lost at least one, so no region of the old layout has the
//! length of the new one. The fixtures are never re-blessed.
//!
//! **Capture recipe.** On `development` at the commit before this change (`7697b632`, GitHub
//! #1236, workspace version 0.13.0), with its own `target` directory, save the test below as
//! `crates/oce-api/tests/layout_capture.rs` and run
//! `OCE_CAPTURE_DIR=<dir> cargo test -p oce-api --test layout_capture --locked`. The model is
//! `fixtures/previous_time_layout/proof.jsonld`: one `Logical.Proof` with a `debounce` of 0.25 s
//! and a `feedbackDelay` of 0.5000001 s, its two inputs and two outputs at the boundary.
//!
//! ```text
//! //! Capture recipe of the previous-time-layout fixtures. Scratch: never committed.
//! use oce_api::{Engine, Value};
//!
//! #[test]
//! fn write_the_capture() {
//!     let dir = std::env::var("OCE_CAPTURE_DIR").unwrap();
//!     let mut engine = Engine::new();
//!     engine
//!         .load_cxf(include_bytes!("fixtures/previous_time_layout/proof.jsonld"))
//!         .unwrap();
//!     // The blob is `Engine::compile_blob`'s bytes, before any frame.
//!     let blob = engine.compile_blob().unwrap().bytes;
//!     std::fs::write(format!("{dir}/proof_with_previous_time_words.oceb"), blob).unwrap();
//!     // Three accepted frames, with the status true and the measurement false.
//!     for time in [0.0, 0.25, 0.5] {
//!         let inputs = [
//!             ("http://example.org#m.in_u_s", Value::Boolean(true)),
//!             ("http://example.org#m.in_u_m", Value::Boolean(false)),
//!         ];
//!         let frame = engine.prepare_frame(time, &inputs).unwrap();
//!         engine.execute_frame(frame).unwrap();
//!     }
//!     // The snapshot is `Engine::state_snapshot`'s bytes as one line of lowercase hex.
//!     let bytes = engine.state_snapshot().unwrap().into_bytes();
//!     let mut hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
//!     hex.push('\n');
//!     std::fs::write(format!("{dir}/proof_with_previous_time_words.hex"), hex).unwrap();
//! }
//! ```

use crate::expected_error::expected;
use oce_api::{
    Engine, EngineStateError, EngineStateSnapshot, EngineVersion, OcError, ProgramManifest, Value,
};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, crc32c, decode};

use crate::blob_image::restamped;
use crate::state_old_layout::snapshot_bytes::{
    computed_trailer, restore_from_bytes, stamped_version, trailer, unhex,
};
use crate::state_old_layout::snapshot_with_manifest::{
    as_export, assert_refused_by_the_layout, in_this_layout, restamp, with_skipped_total,
};

const MODEL: &[u8] = include_bytes!("fixtures/previous_time_layout/proof.jsonld");
const BLOB: &[u8] =
    include_bytes!("fixtures/previous_time_layout/proof_with_previous_time_words.oceb");
const SNAPSHOT: &str =
    include_str!("fixtures/previous_time_layout/proof_with_previous_time_words.hex");

/// The version `development` carried when the fixtures were captured.
const CAPTURED_BY: EngineVersion = EngineVersion {
    major: 0,
    minor: 13,
    patch: 0,
};

/// The capture's inputs: the status true and the measurement false.
const INPUTS: [(&str, Value); 2] = [
    ("http://example.org#m.in_u_s", Value::Boolean(true)),
    ("http://example.org#m.in_u_m", Value::Boolean(false)),
];

/// The fixture's model, loaded by this build.
fn proof() -> Engine {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MODEL).expect("the Proof model loads");
    engine
}

/// The capture's three frames, run by this build.
fn after_three_frames() -> Engine {
    let mut engine = proof();
    for time in [0.0, 0.25, 0.5] {
        let frame = engine.prepare_frame(time, &INPUTS).expect("a frame");
        engine.execute_frame(frame).expect("the frame runs");
    }
    engine
}

#[test]
fn a_blob_with_previous_time_words_is_refused_by_its_class_signature() {
    // The one class, `Logical.Proof`, has another state length, which its signature hash covers.
    assert_refused_by_the_version_then_by_class_zero(BLOB);
    // The same model compiled by this build decodes, so the refusal is of the layout.
    let current = proof().compile_blob().expect("a blob").bytes;
    assert_ne!(current, BLOB);
    decode(&current).expect("this build's own blob");
}

/// `blob`, whole and written by a 0.13.0 development build, is refused by its version, and, once
/// restamped with this build's version, by the signature of the first class it holds.
pub(crate) fn assert_refused_by_the_version_then_by_class_zero(blob: &[u8]) {
    // The bytes are whole: the trailing CRC is the one the body gives.
    let (body, crc) = blob.split_at(blob.len() - 4);
    assert_eq!(crc, crc32c(body).to_le_bytes());
    let by_version = expected!(BlobError::EngineVersionMismatch {
        found: CAPTURED_BY,
        expected: ENGINE_VERSION,
    });
    assert_eq!(decode(blob).err(), by_version);
    assert_eq!(Executable::from_blob(blob).err(), by_version);

    let blob = restamped(blob);
    let refusal = decode(&blob).err();
    assert_eq!(Executable::from_blob(&blob).err(), refusal);
    assert!(
        matches!(
            refusal,
            Some(BlobError::ClassSignatureMismatch { class: 0, expected, found, .. })
                if expected != found
        ),
        "{refusal:?}"
    );
}

/// `bytes`, a whole snapshot a 0.13.0 development build wrote, are refused before any program is
/// compared and leave `target` as it was: by their version, and, once restamped with this build's
/// version, because the body is laid out otherwise. So is the same snapshot in the layout that
/// `development` wrote after it, with the skipped total.
pub(crate) fn assert_refused_by_the_version_then_by_the_layout(target: &mut Engine, bytes: &[u8]) {
    assert_eq!(trailer(bytes), computed_trailer(bytes), "a whole snapshot");
    assert_eq!(stamped_version(bytes), CAPTURED_BY);
    let before = target.state_snapshot().expect("a snapshot").into_bytes();
    for bytes in [bytes.to_vec(), with_skipped_total(bytes)] {
        match restore_from_bytes(target, &bytes) {
            Err(OcError::State {
                source:
                    EngineStateError::EngineVersionMismatch {
                        found, expected, ..
                    },
                ..
            }) => {
                assert_eq!((found, expected), (CAPTURED_BY, ENGINE_VERSION));
            }
            other => panic!("expected a refusal of the version, got {other:?}"),
        }
        assert_unchanged(target, &before);
        let restamped = restamp(&bytes, ENGINE_VERSION);
        match restore_from_bytes(target, &restamped) {
            Err(OcError::State { source: error, .. }) => {
                assert_refused_by_the_layout(&restamped, &error)
            }
            other => panic!("expected a refusal of the layout, got {other:?}"),
        }
        assert_unchanged(target, &before);
    }
}

/// The state and the manifest `bytes` hold, written in this build's layout, decode. A restore
/// refuses the program, with `target` left as it was, and the comparison of the two manifests
/// names the state length of the block named `block`.
pub(crate) fn assert_refused_by_a_state_length(
    target: &mut Engine,
    bytes: &[u8],
    block: &str,
    lengths: (&str, &str),
) {
    let before = target.state_snapshot().expect("a snapshot");
    let snapshot = EngineStateSnapshot::from_bytes(&in_this_layout(bytes)).expect("decodes");
    let manifest = ProgramManifest::from_bytes(&as_export(bytes)).expect("decodes");
    assert_eq!(snapshot.program_identity(), manifest.identity());
    match target.restore_state(&snapshot) {
        Err(OcError::State {
            source:
                EngineStateError::ProgramMismatch {
                    snapshot: found,
                    target: held,
                    ..
                },
            ..
        }) => {
            assert_eq!(found.identity, snapshot.program_identity());
            assert_eq!(held.identity, before.program_identity());
        }
        other => panic!("expected ProgramMismatch, got {other:?}"),
    }
    assert_unchanged(target, before.as_bytes());
    match manifest.compare(&target.program_manifest().expect("an export")) {
        Err(EngineStateError::IncompatibleExecution {
            subject,
            snapshot,
            target,
            ..
        }) => {
            assert_eq!(subject, format!("block {block} state length"));
            assert_eq!((snapshot.as_str(), target.as_str()), lengths);
        }
        other => panic!("expected a state-length difference, got {other:?}"),
    }
}

fn assert_unchanged(target: &Engine, before: &[u8]) {
    let after = target.state_snapshot().expect("a snapshot");
    assert!(after.as_bytes() == before, "a refused restore moved state");
}

#[test]
fn a_snapshot_with_previous_time_words_is_refused_and_changes_nothing() {
    let bytes = unhex(SNAPSHOT);
    let mut target = proof();
    let loaded = target.state_snapshot().expect("a snapshot").into_bytes();
    assert_refused_by_the_version_then_by_the_layout(&mut target, &bytes);
    assert_refused_by_a_state_length(&mut target, &bytes, "http://example.org#m.b", ("24", "19"));

    // The control: the same frames captured by this build restore into the same target and
    // move it, so the refusals above are of the layout and left the restore window open.
    let current = after_three_frames()
        .state_snapshot()
        .expect("a snapshot")
        .into_bytes();
    assert_ne!(current, loaded);
    assert_eq!(
        current.len() + 5 * 8,
        in_this_layout(&bytes).len(),
        "five state words fewer"
    );
    restore_from_bytes(&mut target, &current).expect("this build's own snapshot");
    assert_eq!(
        target.state_snapshot().expect("a snapshot").as_bytes(),
        current
    );
}
