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
    // Same length, and under this build's version the summaries agree on everything but the
    // content id and the decoder's verdict, so the refusal comes from the schedule and nothing
    // else. The frozen blob records its document's id as it was stamped before issue #1234 took
    // the state layout out of the id: the same document, another id, and a field the decoder
    // carries without interpreting.
    let old_schedule = past_the_version_check(OLD_SCHEDULE);
    assert_eq!(old_schedule.len(), CURRENT.len());
    assert_ne!(old_schedule, CURRENT);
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
    assert_eq!(seeded_false.len(), SAMPLER_CURRENT.len());
    let old = oce_api::inspect_blob(&seeded_false).expect("well formed");
    let current = oce_api::inspect_blob(SAMPLER_CURRENT).expect("well formed");
    // The id is of the stamping before issue #1234, as in the test above.
    assert_ne!(old.content_id, current.content_id);
    assert_eq!(old.classes, current.classes);
    assert!(matches!(
        old.decode_refusal,
        Some(BlobError::InitialStateMismatch { .. })
    ));
    assert_eq!(current.decode_refusal, None);
}
