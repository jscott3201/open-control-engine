//! Artefacts of the layout in which the Reals classes stored a previous time and a state snapshot
//! carried no skipped total, presented to this build (issue #1232, rule 10 of the agent guide).
//!
//! `development` carried 0.13.0 before and after, so neither header told the layouts apart.
//! Since 0.14.0 (issue #1212) both do, and each fixture is refused by `EngineVersionMismatch`
//! first. What told them apart until then still stands behind the version, so each test also
//! presents its fixture restamped in memory with this build's version:
//!
//! - **The blob**: its class table carries each class's signature hash, which covers the class's
//!   state length. All six classes of the fixture lost a word, so decoding stops at
//!   [`BlobError::ClassSignatureMismatch`] for class 0 (`Derivative`), before any state is
//!   allocated. All six have since taken words for the inputs they hold (issues #1212, #1213 and
//!   #1214). `Derivative` took two, so it is one longer than in the fixture. The other five took
//!   one, which gave them their old hashes again, so for those the version alone tells the layouts
//!   apart. `LimitSlewRate` has since taken the limits of its source as parameter rules (issue
//!   #1338), which moved its hash once more and with it the model's content id, which the header
//!   also carries.
//! - **The snapshot**: it carries its program's manifest, as every snapshot did until 0.14.0 (issue
//!   #1261), so under this build's version decoding stops at `MalformedSnapshot` at the start of
//!   the body, whatever the model. The second snapshot fixture, of a model with no class that ever
//!   stored a previous time, is refused the same way; its state, written in this build's layout,
//!   is this build's own snapshot of the same frames, byte for byte. Behind the decoder stands the
//!   program identity, which covers each block's state length.
//!
//! The fixtures are never re-blessed. `state_previous_time_layout.rs` has the Logical family's.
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
use oce_graph::blob::decode;

use crate::blob_image::restamped;
use crate::state_old_layout::snapshot_bytes::{
    delay_after_two_frames, delay_target, restore_from_bytes, unhex,
};
use crate::state_old_layout::snapshot_with_manifest::in_this_layout;
use crate::state_previous_time_layout::{
    assert_refused_by_a_state_length, assert_refused_by_the_version_then_by_class_zero,
    assert_refused_by_the_version_then_by_the_layout,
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
    assert_refused_by_the_version_then_by_class_zero(BLOB);
    let old = oce_api::inspect_blob(&restamped(BLOB)).expect("the structural pass reads the blob");
    // The same model compiled by this build decodes, so the refusal is of the layout.
    let current = reals().compile_blob().expect("a blob").bytes;
    decode(&current).expect("this build's own blob");
    let new = oce_api::inspect_blob(&current).expect("a summary");
    // It is the same model. What the classes store is no part of its content id, but their
    // parameter rules are, and `LimitSlewRate` has other ones since (issue #1338).
    assert!(old.content_id.is_some() && new.content_id.is_some());
    assert_ne!(old.content_id, new.content_id);
    // Each class lost the word, and its hash moved with it. All six have since taken words for
    // the inputs they hold (issues #1212, #1213 and #1214): where that is one word, the length and
    // the hash are the old ones again with another meaning in the words, and only the engine
    // version tells the two apart. `Derivative` holds two inputs, and the hash of `LimitSlewRate`
    // has moved with its parameter rules.
    let (old, new) = (classes(&old), classes(&new));
    assert_eq!(old.len(), 6);
    assert!(old.keys().eq(new.keys()));
    for (class, (hash, words)) in old {
        let (new_hash, new_words) = new[class];
        let held_inputs = if class == "CDL.Reals.Derivative" {
            2
        } else {
            1
        };
        let same_hash = held_inputs == 1 && class != "CDL.Reals.LimitSlewRate";
        assert_eq!(hash == new_hash, same_hash, "{class}");
        assert_eq!(words - 1 + held_inputs, new_words, "{class}");
    }
}

#[test]
fn a_snapshot_with_previous_time_words_is_refused_and_changes_nothing() {
    let bytes = unhex(SNAPSHOT);
    let mut target = reals();
    let loaded = target.state_snapshot().expect("a snapshot").into_bytes();
    assert_refused_by_the_version_then_by_the_layout(&mut target, &bytes);
    assert_refused_by_a_state_length(&mut target, &bytes, "http://example.org#m.der", ("3", "4"));

    // The control: the same frames captured by this build restore into the same target and
    // move it, so the refusals above are of the layout and left the restore window open.
    let current = after_three_frames()
        .state_snapshot()
        .expect("a snapshot")
        .into_bytes();
    assert_ne!(current, loaded);
    assert_eq!(
        current.len(),
        in_this_layout(&bytes).len() + 8,
        "six previous times fewer, seven held inputs more"
    );
    restore_from_bytes(&mut target, &current).expect("this build's own snapshot");
    assert_eq!(
        target.state_snapshot().expect("a snapshot").as_bytes(),
        current
    );
}

#[test]
fn a_snapshot_of_the_old_layout_is_refused_for_a_model_that_lost_no_word() {
    let bytes = unhex(DELAY_SNAPSHOT);
    let mut target = delay_target();
    assert_refused_by_the_version_then_by_the_layout(&mut target, &bytes);

    // Nothing but the layout separates them: in this build's, the state is what this build writes
    // after the same two frames, and it restores.
    let whole = in_this_layout(&bytes);
    let current = delay_after_two_frames()
        .state_snapshot()
        .expect("a snapshot")
        .into_bytes();
    assert_eq!(whole, current);
    EngineStateSnapshot::from_bytes(&whole).expect("a whole snapshot of this version");
    restore_from_bytes(&mut target, &whole).expect("the same model and layout");
    assert_eq!(
        target.state_snapshot().expect("a snapshot").as_bytes(),
        current
    );
}
