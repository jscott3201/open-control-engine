//! A blob whose schedule fires an event input's reader before its producer is refused
//! (issue #768).
//!
//! The reset inputs of `PIDWithReset` (PI, PID), `IntegratorWithReset` and `OnCounter` feed
//! through since their events apply at the frame of the event, so the decoder's emit-before check
//! requires each such input's producer to fire first. A blob compiled before that change could
//! order a reset PID ahead of its trigger's producer, and running it would read last frame's
//! trigger; the decoder refuses it instead.
//!
//! `fixtures/blob_trigger_scheduled_after_its_reader.oceb` is the `thermal_zones_control_loops`
//! golden exactly as `development` encoded it before the change (at 84db2d76, path
//! `crates/oce-api/tests/fixtures/blob/thermal_zones_control_loops.oceb`; SHA-256
//! `18e46d3202b6fa65a8ac6facaab1f17526eea61bb7182e42780c682d3adcc6b7`). It is never
//! re-blessed. Its header carries engine version 0.6.0, which was already the version after the
//! v0.5.0 tag when the change landed, so the version never separated the two meanings and the
//! schedule check was what refused it. Since the workspace moved to 0.7.0 (issue #835) the
//! version check refuses both fixtures of this file first, as it refuses every 0.6.0 blob. Each
//! test asserts that, then restamps the fixture in memory with this build's version and a
//! recomputed CRC (`blob_image::restamped`) so the refusal it observes is the one it is about.
//!
//! `fixtures/blob_triggered_sampler_pre_trigger_false.oceb` is the `generic_time_suppression`
//! golden as `development` encoded it before the change (at 56c81a85, path
//! `crates/oce-api/tests/fixtures/blob/generic_time_suppression.oceb`; SHA-256
//! `09bb813f8f4b30afd954f43a47810f86432399f58fc439ab3643384db7dfd2d3`). Its `TriggeredSampler`
//! carries the initial previous-trigger word `false`; this build seeds it `true` (no event at frame
//! 0), so the initial-state CRC differs and the decoder refuses the blob with
//! `InitialStateMismatch`. It is never re-blessed.
//!
//! Since the classes that keep time lost their previous-time word (issues #1231 and #1232) each
//! model holds a class whose signature hash moved, so the restamped fixture stops at
//! `ClassSignatureMismatch`, which the decoder checks before the schedule and the initial state.
//! Each test asserts that too, then puts the one thing it is about (the fixture's schedule, or
//! the fixture's initial-state CRC for each sampler) into the current golden of the same model
//! with the test-side writer (`blob_image::Image`), so the refusal it observes is still the one
//! it is about, on a blob that is otherwise this build's.

use crate::expected_error::expected;
use oce_api::BlobError;
use oce_graph::blob::{ENGINE_VERSION, EngineVersion, ScheduleFault, decode};

use crate::blob_image::{Image, restamped};

/// The version both fixtures were written under.
const WRITTEN_BY: EngineVersion = EngineVersion {
    major: 0,
    minor: 6,
    patch: 0,
};

/// `fixture` as it sits on disk is refused by its engine version and by nothing later; the
/// same bytes under this build's version, which pass that check.
fn past_the_version_check(fixture: &[u8]) -> Vec<u8> {
    assert_eq!(
        decode(fixture).err(),
        expected!(BlobError::EngineVersionMismatch {
            found: WRITTEN_BY,
            expected: ENGINE_VERSION,
        })
    );
    let bytes = restamped(fixture);
    assert_eq!(bytes.len(), fixture.len());
    assert!(
        !matches!(decode(&bytes), Err(BlobError::EngineVersionMismatch { .. })),
        "the restamped bytes pass the version check"
    );
    bytes
}

/// The sections in which `old` and `current` differ, after checking that they are one document
/// in two encodings: the same length, the same bytes before the content id (header bytes 20 to
/// 52), and the same section frames. The id itself and the trailer over the whole blob are left
/// out: the frozen blobs record their document's id as it was stamped before issue #1234 took
/// the state layout out of it, a field the decoder carries without interpreting, and the two ids
/// must differ.
fn sections_that_differ(old: &[u8], current: &[u8]) -> Vec<u32> {
    const ID: core::ops::Range<usize> = 20..52;
    assert_eq!(old.len(), current.len());
    assert_eq!(old[..ID.start], current[..ID.start]);
    assert_ne!(old[ID], current[ID], "an id of the earlier stamping");
    let trailer = current.len() - 4;
    let mut differing = Vec::new();
    let mut at = ID.end;
    while at < trailer {
        let frame = at..at + 8;
        assert_eq!(old[frame.clone()], current[frame.clone()], "section frame");
        let id = u32::from_le_bytes(current[at..at + 4].try_into().unwrap());
        let length = u32::from_le_bytes(current[at + 4..at + 8].try_into().unwrap()) as usize;
        let payload = frame.end..frame.end + length;
        assert!(payload.end <= trailer, "section {id} overruns the blob");
        if old[payload.clone()] != current[payload.clone()] {
            differing.push(id);
        }
        at = payload.end;
    }
    assert_eq!(at, trailer, "the sections fill the blob");
    differing
}

/// Section ids of the blob format (`docs/design/compiled-schedule-blob.md`).
const CLASSES: u32 = 1;
const INSTANCES: u32 = 2;
const SCHEDULE: u32 = 3;

/// `fixture`, restamped, is refused by a class signature: a class of its model has another
/// state length in this build (issues #1231 and #1232).
fn assert_stops_at_a_class_signature(restamped_fixture: &[u8]) {
    assert!(
        matches!(
            decode(restamped_fixture),
            Err(BlobError::ClassSignatureMismatch { .. })
        ),
        "{:?}",
        decode(restamped_fixture).err()
    );
}

/// The schedule section of a blob, read by its framing alone: after the 52-byte header each
/// section is its number, its length and its payload, and section 3 is a count and that many
/// block ids.
fn schedule_of(blob: &[u8]) -> Vec<u32> {
    let u32_at = |at: usize| u32::from_le_bytes(blob[at..at + 4].try_into().unwrap());
    let mut at = 52;
    loop {
        let (number, length) = (u32_at(at), u32_at(at + 4) as usize);
        if number == 3 {
            let count = u32_at(at + 8) as usize;
            assert_eq!(length, 4 + 4 * count, "the schedule section is its ids");
            return (0..count).map(|k| u32_at(at + 12 + 4 * k)).collect();
        }
        assert!(number < 3, "section 3 follows sections 1 and 2");
        at += 8 + length;
    }
}

/// `golden` with one edit, written by the test-side writer, which first reproduces the golden.
fn golden_with(golden: &[u8], edit: impl FnOnce(&mut Image)) -> Vec<u8> {
    let decoded = decode(golden).expect("the golden decodes");
    let mut image = Image::from_decoded(&decoded);
    assert_eq!(image.to_bytes(), golden, "the writer reproduces the golden");
    edit(&mut image);
    image.to_bytes()
}

/// The current golden of the model carrying the frozen fixture's schedule.
fn current_with_the_old_schedule() -> Vec<u8> {
    let fixture = past_the_version_check(OLD_SCHEDULE);
    assert_stops_at_a_class_signature(&fixture);
    let (old, current) = (schedule_of(&fixture), schedule_of(CURRENT));
    assert_ne!(old, current);
    let sorted = |ids: &[u32]| {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids
    };
    assert_eq!(sorted(&old), sorted(&current), "the same blocks, reordered");
    golden_with(CURRENT, |image| image.schedule = old)
}

const OLD_SCHEDULE: &[u8] = include_bytes!("fixtures/blob_trigger_scheduled_after_its_reader.oceb");
const CURRENT: &[u8] = include_bytes!("fixtures/blob/thermal_zones_control_loops.oceb");
const SAMPLER_SEEDED_FALSE: &[u8] =
    include_bytes!("fixtures/blob_triggered_sampler_pre_trigger_false.oceb");
const SAMPLER_CURRENT: &[u8] = include_bytes!("fixtures/blob/generic_time_suppression.oceb");

#[test]
fn a_blob_scheduling_a_reset_pid_before_its_trigger_producer_is_refused() {
    match decode(&current_with_the_old_schedule()) {
        Err(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
            ..
        }) => {}
        Err(other) => panic!("expected InvalidSchedule EmitBefore at position 0, got {other:?}"),
        Ok(_) => panic!("a blob with the trigger producer after its reader was accepted"),
    }
}

#[test]
fn the_refused_blob_differs_from_the_current_golden_only_by_its_schedule() {
    // The frozen blob is the golden's document: byte for byte the golden outside the content
    // id (stamped before issue #1234), the trailer and three sections: the schedule, which is
    // what it was frozen for, and the class table and the instances, where the classes that
    // lost their previous-time word (issues #1231 and #1232) have another signature hash, state
    // length and initial-state CRC. The connections, the boundary and every section frame are
    // the golden's.
    let frozen = past_the_version_check(OLD_SCHEDULE);
    assert_eq!(
        sections_that_differ(&frozen, CURRENT),
        [CLASSES, INSTANCES, SCHEDULE]
    );
    // With the frozen schedule in the golden, the summaries agree on everything but the
    // decoder's verdict, so the refusal comes from the schedule and nothing else.
    let old_schedule = current_with_the_old_schedule();
    assert_eq!(old_schedule.len(), CURRENT.len());
    assert_ne!(old_schedule, CURRENT);
    let old = oce_api::inspect_blob(&old_schedule).expect("the old blob is well formed");
    let current = oce_api::inspect_blob(CURRENT).expect("the golden is well formed");
    assert_eq!(old.content_id, current.content_id);
    assert_eq!(old.inputs, current.inputs);
    assert_eq!(old.outputs, current.outputs);
    assert_eq!(old.engine_version, current.engine_version);
    assert_eq!(
        (
            old.engine_version.major,
            old.engine_version.minor,
            old.engine_version.patch
        ),
        (
            ENGINE_VERSION.major,
            ENGINE_VERSION.minor,
            ENGINE_VERSION.patch
        )
    );
    assert_eq!(old.classes, current.classes);
    assert_eq!(old.instances, current.instances);
    assert_eq!(
        old.decode_refusal,
        expected!(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        })
    );
    assert_eq!(current.decode_refusal, None);
    decode(CURRENT).expect("the re-blessed golden decodes");
}

#[test]
fn a_blob_whose_triggered_sampler_starts_with_pre_trigger_false_is_refused() {
    let fixture = past_the_version_check(SAMPLER_SEEDED_FALSE);
    assert_stops_at_a_class_signature(&fixture);
    assert_eq!(fixture.len(), SAMPLER_CURRENT.len());
    // Each sampler's initial-state CRC as the fixture carries it, in the current golden.
    let frozen = oce_api::inspect_blob(&fixture).expect("well formed");
    let current = oce_api::inspect_blob(SAMPLER_CURRENT).expect("well formed");
    assert_eq!(frozen.instances.len(), current.instances.len());
    let samplers: Vec<usize> = (0..current.instances.len())
        .filter(|&k| {
            let class = current.instances[k].class as usize;
            current.classes[class].class_path == "CDL.Discrete.TriggeredSampler"
        })
        .collect();
    assert!(!samplers.is_empty(), "the model holds a TriggeredSampler");
    for &sampler in &samplers {
        assert_eq!(
            frozen.instances[sampler].state_words,
            current.instances[sampler].state_words
        );
        assert_ne!(
            frozen.instances[sampler].initial_state_crc,
            current.instances[sampler].initial_state_crc
        );
    }
    let seeded_false = golden_with(SAMPLER_CURRENT, |image| {
        for &sampler in &samplers {
            image.instances[sampler].state_crc = frozen.instances[sampler].initial_state_crc;
        }
    });
    match decode(&seeded_false) {
        Err(BlobError::InitialStateMismatch {
            block, expected, ..
        }) => {
            // The first sampler in block order is where the decoder stops.
            assert_eq!(block as usize, samplers[0]);
            assert_eq!(expected, frozen.instances[samplers[0]].initial_state_crc);
        }
        Err(other) => panic!("expected InitialStateMismatch, got {other:?}"),
        Ok(_) => panic!("a TriggeredSampler seeded with pre(trigger) = false was accepted"),
    }
    // The frozen blob is the golden's document: byte for byte the golden outside the content
    // id, the trailer, the instances (each block's state length and initial-state CRC) and the
    // class table (the signature hashes of the classes issues #1231 and #1232 changed).
    assert_eq!(
        sections_that_differ(&fixture, SAMPLER_CURRENT),
        [CLASSES, INSTANCES]
    );
    let old = oce_api::inspect_blob(&seeded_false).expect("well formed");
    assert_eq!(old.content_id, current.content_id);
    assert_eq!(old.classes, current.classes);
    // In the edited golden only the samplers' initial-state CRCs differ.
    assert_eq!(old.instances.len(), current.instances.len());
    for (index, (then, now)) in old.instances.iter().zip(&current.instances).enumerate() {
        let mut reseeded = *then;
        reseeded.initial_state_crc = now.initial_state_crc;
        assert_eq!(&reseeded, now);
        assert_eq!(
            then.initial_state_crc != now.initial_state_crc,
            samplers.contains(&index)
        );
    }
    assert!(matches!(
        old.decode_refusal,
        Some(BlobError::InitialStateMismatch { .. })
    ));
    assert_eq!(current.decode_refusal, None);
}
