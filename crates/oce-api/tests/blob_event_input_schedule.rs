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

use oce_api::BlobError;
use oce_graph::blob::{ENGINE_VERSION, EngineVersion, ScheduleFault, decode};

use crate::blob_image::restamped;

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
        Some(BlobError::EngineVersionMismatch {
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
const INSTANCES: u32 = 2;
const SCHEDULE: u32 = 3;

const OLD_SCHEDULE: &[u8] = include_bytes!("fixtures/blob_trigger_scheduled_after_its_reader.oceb");
const CURRENT: &[u8] = include_bytes!("fixtures/blob/thermal_zones_control_loops.oceb");
const SAMPLER_SEEDED_FALSE: &[u8] =
    include_bytes!("fixtures/blob_triggered_sampler_pre_trigger_false.oceb");
const SAMPLER_CURRENT: &[u8] = include_bytes!("fixtures/blob/generic_time_suppression.oceb");

#[test]
fn a_blob_scheduling_a_reset_pid_before_its_trigger_producer_is_refused() {
    match decode(&past_the_version_check(OLD_SCHEDULE)) {
        Err(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        }) => {}
        Err(other) => panic!("expected InvalidSchedule EmitBefore at position 0, got {other:?}"),
        Ok(_) => panic!("a blob with the trigger producer after its reader was accepted"),
    }
}

#[test]
fn the_refused_blob_differs_from_the_current_golden_only_by_its_schedule() {
    // The frozen blob is the golden's document: byte for byte the golden outside the schedule
    // section, the content id (stamped before issue #1234) and the trailer. So the refusal
    // comes from the schedule and nothing else, and the summaries agree on everything but the
    // id and the decoder's verdict.
    let old_schedule = past_the_version_check(OLD_SCHEDULE);
    assert_eq!(sections_that_differ(&old_schedule, CURRENT), [SCHEDULE]);
    let old = oce_api::inspect_blob(&old_schedule).expect("the old blob is well formed");
    let current = oce_api::inspect_blob(CURRENT).expect("the golden is well formed");
    assert_ne!(old.content_id, current.content_id);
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
        Some(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        })
    );
    assert_eq!(current.decode_refusal, None);
    decode(CURRENT).expect("the re-blessed golden decodes");
}

#[test]
fn a_blob_whose_triggered_sampler_starts_with_pre_trigger_false_is_refused() {
    let seeded_false = past_the_version_check(SAMPLER_SEEDED_FALSE);
    match decode(&seeded_false) {
        Err(BlobError::InitialStateMismatch { .. }) => {}
        Err(other) => panic!("expected InitialStateMismatch, got {other:?}"),
        Ok(_) => panic!("a TriggeredSampler seeded with pre(trigger) = false was accepted"),
    }
    // The frozen blob is the golden's document: byte for byte the golden outside the instances
    // section (which holds each block's initial-state CRC), the content id and the trailer.
    assert_eq!(
        sections_that_differ(&seeded_false, SAMPLER_CURRENT),
        [INSTANCES]
    );
    let old = oce_api::inspect_blob(&seeded_false).expect("well formed");
    let current = oce_api::inspect_blob(SAMPLER_CURRENT).expect("well formed");
    assert_ne!(old.content_id, current.content_id);
    assert_eq!(old.classes, current.classes);
    // Inside that section only the samplers' initial-state CRCs differ.
    assert_eq!(old.instances.len(), current.instances.len());
    let mut samplers = 0;
    for (then, now) in old.instances.iter().zip(&current.instances) {
        let mut reseeded = *then;
        reseeded.initial_state_crc = now.initial_state_crc;
        assert_eq!(&reseeded, now);
        if then.initial_state_crc != now.initial_state_crc {
            let class = &current.classes[now.class as usize];
            assert_eq!(class.class_path, "CDL.Discrete.TriggeredSampler");
            samplers += 1;
        }
    }
    assert!(samplers >= 1, "a sampler's initial state differs");
    assert!(matches!(
        old.decode_refusal,
        Some(BlobError::InitialStateMismatch { .. })
    ));
    assert_eq!(current.decode_refusal, None);
}
