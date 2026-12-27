//! The settled-value rule (issue #800, design note `docs/design/pulse-event-inputs.md`) at the
//! facade: what a stored word means across capture, restore, `set_param` and the blob entry.
//!
//! `fixtures/pulse_snapshot.jsonld`: `Change(u)` into `OnCounter.trigger` and `Latch.u`, and
//! `SampleTrigger(1 s)` into `TriggeredSampler.trigger` (`u` from `uR`).
//! `fixtures/state_before_settled_rule.hex`: that model's snapshot after frames at 0, 1 and 2 s
//! with `u` false, true, false (a change at 1 s and at 2 s) and `uR = 10 + t`, captured by a
//! scratch program on `development` 56f93247, the commit before the rule. Its previous-trigger
//! words hold the frame value `v` (true: `Change` was true at 2 s), where this build stores `w`
//! (false for a direct pulse), and its `SampleTrigger` word is the plain index 2 (not warned).
//! It carries engine version 0.6.0. While the workspace was at 0.6.0 it restored, merging at
//! most one event at the boundary; since the workspace moved to 0.7.0 (issue #835, standing
//! rule 10) its version refuses it, and that is all this file still asks of it.
//! `engine_0_6_0_artefacts.rs` holds the snapshot release 0.6.0 itself wrote of this model.

use crate::pulse_frames;
use oce_api::{EngineStateError, EngineStateSnapshot, Value};
use pulse_frames::ROOT;
pub(crate) use pulse_frames::{frame, loaded, samples};
const BEFORE_RULE: &str = include_str!("fixtures/state_before_settled_rule.hex");

fn unhex(text: &str) -> Vec<u8> {
    let hex = text.trim();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}
#[test]
fn every_change_is_counted_from_the_first_frame_on() {
    // This build from the start: changes at 1, 2, 3 and 5 s, all counted.
    let mut fresh = loaded();
    let mut counts = Vec::new();
    for (t, u) in [
        (0.0, false),
        (1.0, true),
        (2.0, false),
        (3.0, true),
        (4.0, true),
        (5.0, false),
    ] {
        counts.push(frame(&mut fresh, t, u).0);
    }
    assert_eq!(counts, [0, 1, 2, 3, 3, 4]);
}

#[test]
fn a_snapshot_written_before_the_rule_is_refused_by_its_engine_version() {
    // The pre-rule snapshot after 2 s holds count 1 (it merged 1 and 2 s) and the stored frame
    // value `true` where this build stores `w = false`. Engine 0.6.0 restored it and merged the
    // change at 3 s with the one before the snapshot. This build is another engine version, so
    // the snapshot never reaches a restore: the decoder refuses it at its version field.
    match EngineStateSnapshot::from_bytes(&unhex(BEFORE_RULE)) {
        Err(EngineStateError::EngineVersionMismatch {
            found, expected, ..
        }) => {
            assert_eq!((found.major, found.minor, found.patch), (0, 6, 0));
            assert_eq!(expected, oce_graph::blob::ENGINE_VERSION);
        }
        Err(other) => panic!("expected EngineVersionMismatch, got {other:?}"),
        Ok(_) => panic!("a snapshot of engine 0.6.0 was accepted"),
    }
}

#[test]
fn the_span_warning_mark_survives_capture_and_restore() {
    // After the warning: a restore is "already warned", the next span warns no more.
    let mut engine = loaded();
    assert_eq!(frame(&mut engine, 0.0, false).3, 0);
    assert_eq!(frame(&mut engine, 2.5, false).3, 1);
    let warned = engine.state_snapshot().expect("captures");
    let mut target = loaded();
    target.restore_state(&warned).expect("restores");
    assert_eq!(frame(&mut target, 5.0, false).3, 0);

    // Before it: "not yet", the next span warns.
    let mut engine = loaded();
    frame(&mut engine, 0.0, false);
    let not_yet = engine.state_snapshot().expect("captures");
    let mut target = loaded();
    target.restore_state(&not_yet).expect("restores");
    assert_eq!(frame(&mut target, 2.5, false).3, 1);
    assert_eq!(frame(&mut target, 5.0, false).3, 0);
}

#[test]
fn sample_trigger_period_and_shift_edits_keep_the_plan_and_resume_rearms_the_warning() {
    // `period` and `shift` change when the trigger pulses, never what it is to a cone: the edit
    // is accepted, `resume` keeps the schedule, and the sampler samples on the new grid.
    let mut engine = loaded();
    frame(&mut engine, 0.0, false);
    assert_eq!(frame(&mut engine, 2.5, false).3, 1);
    engine.halt().unwrap();
    engine
        .set_param(&format!("{ROOT}s1.period"), Value::Real(2.0))
        .expect("not structural");
    engine
        .set_param(&format!("{ROOT}s1.shift"), Value::Real(1.0))
        .expect("not structural");
    let _ = engine.resume().expect("resumes");
    // Instants at 1, 3, 5, ... s. A fresh state: frame 0 (t = 0) is off the grid and the next
    // span warns again (the state was re-seeded).
    let rows: Vec<(f64, usize)> = [
        (0.0, false),
        (1.0, true),
        (2.0, false),
        (3.0, true),
        (8.0, false),
    ]
    .into_iter()
    .map(|(t, u)| {
        let (_, _, sample, warnings) = frame(&mut engine, t, u);
        (sample, warnings)
    })
    .collect();
    assert_eq!(rows, [(7.0, 0), (11.0, 0), (11.0, 0), (13.0, 0), (18.0, 1)]);
    // The counter still counts consecutive changes (1, 2 and 3 s) after the resume.
    let mut engine = loaded();
    engine.halt().unwrap();
    engine
        .set_param(&format!("{ROOT}s1.period"), Value::Real(0.25))
        .unwrap();
    let _ = engine.resume().unwrap();
    let counts: Vec<i64> = [(0.0, false), (1.0, true), (2.0, false), (3.0, true)]
        .into_iter()
        .map(|(t, u)| frame(&mut engine, t, u).0)
        .collect();
    assert_eq!(counts, [0, 1, 2, 3]);
}

#[test]
fn the_blob_entry_derives_the_same_plan_and_runs_the_same_frames() {
    super::event_continuation::the_blob_entry_derives_the_same_plan_and_runs_the_same_frames();
}

#[test]
fn a_restore_to_before_the_first_frame_runs_the_same_initial_frame() {
    super::event_continuation::a_restore_to_before_the_first_frame_runs_the_same_initial_frame();
}
