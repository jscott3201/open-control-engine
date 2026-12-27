//! `SampleTrigger` from a start before `t = 0`, through the facade, the decoded blob and a state
//! snapshot (issue #835, `docs/design/sample-trigger-negative-start.md`).
//!
//! The model is `fixtures/pulse_snapshot.jsonld`: `SampleTrigger(1 s)` into a `TriggeredSampler`
//! of `uR`, whose `y_start` is 7, driven here with `uR = 10 + t`. An instant the trigger fires
//! shows as the sample `10 + t` of its frame, so the sampler's output names the frames that
//! fired. The block's own rule and its state contract are pinned in `oce-blocks`
//! (`logical_tests.rs`, `sample_trigger_rule`).

use oce_api::{EngineStateError, OcError};

use crate::settled_event_state::{loaded, samples};
use crate::state_old_layout::snapshot_bytes::{reseal, restore_from_bytes};

#[test]
fn a_run_from_before_zero_samples_at_every_instant_it_reaches() {
    // From an instant: the first frame fires, and every frame after it.
    let on = samples(&mut loaded(), &[-4.0, -3.0, -2.0, -1.0, 0.0, 1.0]);
    assert_eq!(
        on,
        [(6.0, 0), (7.0, 0), (8.0, 0), (9.0, 0), (10.0, 0), (11.0, 0)]
    );
    // From between instants: the first frame holds `y_start`, then -3, -2, -1 and 0 s are each
    // reached at the next frame.
    let off = samples(&mut loaded(), &[-3.5, -2.5, -1.5, -0.5, 0.5]);
    assert_eq!(off, [(7.0, 0), (7.5, 0), (8.5, 0), (9.5, 0), (10.5, 0)]);
    // Frames finer than the period: only the frame that reaches an instant samples.
    let fine = samples(&mut loaded(), &[-1.5, -1.25, -1.0, -0.75, -0.25, 0.0]);
    assert_eq!(
        fine,
        [(7.0, 0), (7.0, 0), (9.0, 0), (9.0, 0), (9.0, 0), (10.0, 0)]
    );
    // A frame that spans instants before zero fires once and warns once.
    let span = samples(&mut loaded(), &[-6.0, -3.5, -2.5, 2.0]);
    assert_eq!(span, [(4.0, 0), (6.5, 1), (7.5, 0), (12.0, 0)]);
}

#[test]
fn the_span_warning_before_zero_survives_capture_and_restore() {
    // Warned before zero: a restore is "already warned", and a span across zero warns no more.
    let mut engine = loaded();
    assert_eq!(samples(&mut engine, &[-6.0, -3.5]), [(4.0, 0), (6.5, 1)]);
    let warned = engine.state_snapshot().expect("captures");
    let mut target = loaded();
    target.restore_state(&warned).expect("restores");
    assert_eq!(samples(&mut target, &[2.0]), [(12.0, 0)]);

    // Not yet warned: the span across zero warns after the restore.
    let mut engine = loaded();
    samples(&mut engine, &[-6.0]);
    let not_yet = engine.state_snapshot().expect("captures");
    let mut target = loaded();
    target.restore_state(&not_yet).expect("restores");
    assert_eq!(samples(&mut target, &[2.0, 6.0]), [(12.0, 1), (16.0, 0)]);
}

/// A snapshot at -3.5 s, where the trigger holds index -4 and `started`, and where its two
/// state words sit in the bytes.
fn capture_at_minus_3_5() -> (Vec<u8>, usize) {
    let mut source = loaded();
    samples(&mut source, &[-4.5, -3.5]);
    let bytes = source.state_snapshot().expect("captures").into_bytes();
    let mut region = (-4i64).to_le_bytes().to_vec();
    region.extend_from_slice(&1u64.to_le_bytes());
    let found: Vec<usize> = (0..bytes.len() - 15)
        .filter(|&at| bytes[at..at + 16] == region[..])
        .collect();
    assert_eq!(found.len(), 1, "the trigger's region is found once");
    (bytes, found[0])
}

#[test]
fn a_restore_refuses_a_corrupted_trigger_region_at_a_negative_index() {
    let (bytes, at) = capture_at_minus_3_5();
    let target_at_load = loaded().state_snapshot().unwrap().into_bytes();
    let restore = |index: i64, flags: u64| {
        let mut edited = bytes.clone();
        edited[at..at + 8].copy_from_slice(&index.to_le_bytes());
        edited[at + 8..at + 16].copy_from_slice(&flags.to_le_bytes());
        reseal(&mut edited);
        let mut target = loaded();
        let result = restore_from_bytes(&mut target, &edited);
        if result.is_err() {
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                target_at_load.as_slice(),
                "a refused restore leaves the target at its load state"
            );
        }
        result
    };
    // Controls: the bytes as captured, and the same region already warned, both restore.
    restore(-4, 1).expect("the captured region restores");
    restore(-4, 3).expect("a warned region at a negative index restores");
    // Refused, each with the typed error that names the trigger and the broken invariant.
    for (index, flags, invariant) in [
        (-5, 1, "does not match model time"),
        (-3, 1, "does not match model time"),
        (4, 1, "does not match model time"),
        (-1, 1, "does not match model time"),
        (0, 1, "does not match model time"),
        (i64::MIN, 1, "does not match model time"),
        (i64::MAX, 3, "does not match model time"),
        (-4, 0, "not started"),
        (-4, 2, "not started"),
        (-4, 1 | 1 << 2, "outside its two flags"),
        (-4, 3 | 1 << 63, "outside its two flags"),
        (-4, u64::MAX, "outside its two flags"),
    ] {
        match restore(index, flags) {
            Err(OcError::State {
                source: EngineStateError::InvalidBlockState { block, detail, .. },
                ..
            }) => {
                assert!(block.ends_with("pulse_snapshot.s1"), "{block}");
                assert!(detail.contains(invariant), "{index} {flags:#x}: {detail}");
            }
            other => panic!("index {index}, flags {flags:#x}: {other:?}"),
        }
    }
}

#[test]
fn a_run_from_before_zero_repeats_bit_for_bit() {
    super::negative_start::a_run_from_before_zero_repeats_bit_for_bit();
}

#[test]
fn the_decoded_blob_runs_the_same_frames_before_zero() {
    super::negative_start::the_decoded_blob_runs_the_same_frames_before_zero();
}

#[test]
fn a_capture_before_zero_restores_and_continues_bit_for_bit() {
    super::negative_start::a_capture_before_zero_restores_and_continues_bit_for_bit();
}
