//! Artefacts of the layout in which the Reals classes stored a previous time and a state snapshot
//! carried no skipped total, presented to this build (issue #1232, rule 10 of the agent guide).
//!
//! `development` carried 0.13.0 before and after, so neither header tells the layouts apart.
//! What does:
//!
//! - **The blob**: its class table carries each class's signature hash, which covers the class's
//!   state length. All six classes of the fixture lost a word, so decoding stops at
//!   [`BlobError::ClassSignatureMismatch`] for class 0, before any state is allocated. The
//!   model's content id, which the header also carries, is the same in both.
//! - **The snapshot**: its body is eight bytes short of this build's, whatever the model, so
//!   decoding stops at `MalformedSnapshot` where the skipped total belongs. The second snapshot
//!   fixture, of a model with no class that ever stored a previous time, is refused the same
//!   way; with the total put in it is this build's own snapshot of the same frames, byte for
//!   byte. Behind the decoder stands the manifest, which records each block's state length.
//!
//! The fixtures are never re-blessed. When the workspace version next moves, each is refused
//! one step earlier, by `EngineVersionMismatch`, and the tests follow the version the fixture
//! carries. `state_previous_time_layout.rs` has the Logical family's fixtures.
//!
//! **Capture recipe.** On `development` at the commit before this change (`707105d9`, workspace
//! version 0.13.0), with its own `target` directory, copy
//! `fixtures/previous_time_layout/reals.jsonld` there, save the test below as
//! `crates/oce-api/tests/layout_capture.rs`, name it in a `[[test]]` table of the crate's
//! `Cargo.toml` (the crate turns target discovery off) and run
//! `OCE_CAPTURE_DIR=<dir> cargo test -p oce-api --test layout_capture --locked`. The model is one
//! block each of `IntegratorWithReset`, `Derivative`, `LimitSlewRate`, `Ramp`, `PID` and
//! `PIDWithReset` (both with `controllerType` PID) on three shared inputs. `MovingAverage`, the
//! seventh class, is left out: its window alone would make a snapshot of 33 KB.
//!
//! ```text
//! use oce_api::{Engine, Value};
//!
//! fn run(document: &[u8], frames: &[(f64, &[(&str, Value)])]) -> (Vec<u8>, String) {
//!     let mut engine = Engine::new();
//!     engine.load_cxf(document).unwrap();
//!     // The blob is `Engine::compile_blob`'s bytes, before any frame.
//!     let blob = engine.compile_blob().unwrap().bytes;
//!     for (time, inputs) in frames {
//!         let frame = engine.prepare_frame(*time, inputs).unwrap();
//!         engine.execute_frame(frame).unwrap();
//!     }
//!     // The snapshot is `Engine::state_snapshot`'s bytes as one line of lowercase hex.
//!     let bytes = engine.state_snapshot().unwrap().into_bytes();
//!     let mut hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
//!     hex.push('\n');
//!     (blob, hex)
//! }
//!
//! #[test]
//! fn write_the_captures() {
//!     let dir = std::env::var("OCE_CAPTURE_DIR").unwrap();
//!     let reals = |u| [
//!         ("http://example.org#m.in_u", Value::Real(u)),
//!         ("http://example.org#m.in_m", Value::Real(1.5)),
//!         ("http://example.org#m.in_on", Value::Boolean(true)),
//!     ];
//!     let (blob, hex) = run(
//!         include_bytes!("fixtures/previous_time_layout/reals.jsonld"),
//!         &[(0.0, &reals(1.0)), (0.25, &reals(2.0)), (0.75, &reals(-0.5))],
//!     );
//!     std::fs::write(format!("{dir}/reals_with_previous_time_words.oceb"), blob).unwrap();
//!     std::fs::write(format!("{dir}/reals_with_previous_time_words.hex"), hex).unwrap();
//!     let delay = [("urn:frame:a", Value::Real(0.5)), ("urn:frame:b", Value::Real(2.0))];
//!     let (_, hex) = run(
//!         include_bytes!("fixtures/frame_delay.jsonld"),
//!         &[(0.0, &delay), (1.0, &delay)],
//!     );
//!     std::fs::write(format!("{dir}/delay_without_skipped_total.hex"), hex).unwrap();
//! }
//! ```

use std::collections::BTreeMap;

use oce_api::{BlobSummary, Engine, EngineStateSnapshot, Value};
use oce_graph::blob::{BlobError, ENGINE_VERSION, Executable, crc32c, decode};

use crate::state_old_layout::snapshot_bytes::{
    delay_after_two_frames, delay_target, restamp, restore_from_bytes, stamped_version, unhex,
    with_skipped_total,
};
use crate::state_previous_time_layout::{
    assert_refused_by_a_state_length, assert_refused_for_want_of_the_skipped_total,
};

const MODEL: &[u8] = include_bytes!("fixtures/previous_time_layout/reals.jsonld");
const BLOB: &[u8] =
    include_bytes!("fixtures/previous_time_layout/reals_with_previous_time_words.oceb");
const SNAPSHOT: &str =
    include_str!("fixtures/previous_time_layout/reals_with_previous_time_words.hex");
const DELAY_SNAPSHOT: &str =
    include_str!("fixtures/previous_time_layout/delay_without_skipped_total.hex");

/// The fixture's model, loaded by this build.
fn reals() -> Engine {
    let mut engine = Engine::new();
    engine.load_cxf(MODEL).expect("the Reals model loads");
    engine
}

/// The capture's three frames, run by this build.
fn after_three_frames() -> Engine {
    let mut engine = reals();
    for (time, u) in [(0.0, 1.0), (0.25, 2.0), (0.75, -0.5)] {
        let inputs = [
            ("http://example.org#m.in_u", Value::Real(u)),
            ("http://example.org#m.in_m", Value::Real(1.5)),
            ("http://example.org#m.in_on", Value::Boolean(true)),
        ];
        let frame = engine.prepare_frame(time, &inputs).expect("a frame");
        engine.execute_frame(frame).expect("the frame runs");
    }
    engine
}

/// Each class of a blob with its signature hash and the state length of its one instance.
fn classes(summary: &BlobSummary) -> BTreeMap<&str, (u64, u32)> {
    summary
        .instances
        .iter()
        .map(|instance| {
            let class = &summary.classes[instance.class as usize];
            (
                class.class_path.as_str(),
                (class.signature_hash, instance.state_words),
            )
        })
        .collect()
}

#[test]
fn a_blob_with_previous_time_words_is_refused_by_its_class_signature() {
    // The bytes are whole: the trailing CRC is the one the body gives.
    let (body, crc) = BLOB.split_at(BLOB.len() - 4);
    assert_eq!(crc, crc32c(body).to_le_bytes());
    let old = oce_api::inspect_blob(BLOB).expect("the structural pass reads the blob");
    let refusal = decode(BLOB).err();
    assert_eq!(Executable::from_blob(BLOB).err(), refusal);
    if old.engine_version == ENGINE_VERSION {
        assert!(
            matches!(
                refusal,
                Some(BlobError::ClassSignatureMismatch { class: 0, expected, found })
                    if expected != found
            ),
            "{refusal:?}"
        );
    } else {
        assert!(
            matches!(refusal, Some(BlobError::EngineVersionMismatch { .. })),
            "{refusal:?}"
        );
    }
    // The same model compiled by this build decodes, so the refusal is of the layout.
    let current = reals().compile_blob().expect("a blob").bytes;
    decode(&current).expect("this build's own blob");
    let new = oce_api::inspect_blob(&current).expect("a summary");
    // It is the same model: one content id, whatever the classes store.
    assert!(old.content_id.is_some());
    assert_eq!(old.content_id, new.content_id);
    // Each of the six classes lost its one word, and its hash moved with it.
    let (old, new) = (classes(&old), classes(&new));
    assert_eq!(old.len(), 6);
    assert!(old.keys().eq(new.keys()));
    for (class, (hash, words)) in old {
        let (new_hash, new_words) = new[class];
        assert_ne!(hash, new_hash, "{class}");
        assert_eq!(words, new_words + 1, "{class}");
    }
}

#[test]
fn a_snapshot_with_previous_time_words_is_refused_and_changes_nothing() {
    let bytes = unhex(SNAPSHOT);
    let mut target = reals();
    let loaded = target.state_snapshot().expect("a snapshot").into_bytes();
    assert_refused_for_want_of_the_skipped_total(&mut target, &bytes);
    assert_refused_by_a_state_length(&mut target, &bytes, "http://example.org#m.der", ("3", "2"));

    // The control: the same frames captured by this build restore into the same target and
    // move it, so the refusals above are of the layout and left the restore window open.
    let current = after_three_frames()
        .state_snapshot()
        .expect("a snapshot")
        .into_bytes();
    assert_ne!(current, loaded);
    assert_eq!(
        current.len() + 6 * 8,
        with_skipped_total(&bytes).len(),
        "one state word fewer in each of the six classes"
    );
    restore_from_bytes(&mut target, &current).expect("this build's own snapshot");
    assert_eq!(
        target.state_snapshot().expect("a snapshot").as_bytes(),
        current
    );
}

#[test]
fn a_snapshot_without_the_skipped_total_is_refused_for_a_model_that_lost_no_word() {
    let bytes = unhex(DELAY_SNAPSHOT);
    let mut target = delay_target();
    assert_refused_for_want_of_the_skipped_total(&mut target, &bytes);

    // Nothing but the total is missing: with it, and this build's version, the bytes are what
    // this build writes after the same two frames, and they restore.
    let whole = with_skipped_total(&bytes);
    let current = delay_after_two_frames()
        .state_snapshot()
        .expect("a snapshot")
        .into_bytes();
    assert_eq!(restamp(&whole, ENGINE_VERSION), current);
    if stamped_version(&bytes) == ENGINE_VERSION {
        EngineStateSnapshot::from_bytes(&whole).expect("a whole snapshot of this version");
        restore_from_bytes(&mut target, &whole).expect("the same model and layout");
        assert_eq!(
            target.state_snapshot().expect("a snapshot").as_bytes(),
            current
        );
    }
}
