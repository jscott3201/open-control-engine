//! `SampleTrigger` from a start before `t = 0`, through the facade, the decoded blob and a state
//! snapshot (issue #835, `docs/design/sample-trigger-negative-start.md`).
//!
//! The model is `fixtures/pulse_snapshot.jsonld`: `SampleTrigger(1 s)` into a `TriggeredSampler`
//! of `uR`, whose `y_start` is 7, driven here with `uR = 10 + t`. An instant the trigger fires
//! shows as the sample `10 + t` of its frame, so the sampler's output names the frames that
//! fired. The block's own rule and its state contract are pinned in `oce-blocks`
//! (`logical_tests.rs`, `sample_trigger_rule`).

use std::cell::Cell;

use oce_api::{Engine, EngineStateError, EngineStateSnapshot, OcError, Value};
use oce_graph::blob::Executable;

use crate::settled_event_state::{frame, loaded};
use crate::state_old_layout::snapshot_bytes::{reseal, restore_from_bytes};

/// Counts the warnings a decoded blob's frame emits.
#[derive(Default)]
struct Warnings(Cell<usize>);

impl oce_blocks::Diagnostics for Warnings {
    fn warn(
        &self,
        _source: &str,
        _: u32,
        code: oce_blocks::RuntimeWarningCode,
        _message: &str,
        _t: f64,
    ) {
        assert_eq!(code, oce_blocks::RuntimeWarningCode::SampleTriggerSpan);
        self.0.set(self.0.get() + 1);
    }
}

/// The sampler's output and the warnings of each frame at `times`.
fn samples(engine: &mut Engine, times: &[f64]) -> Vec<(f64, usize)> {
    times
        .iter()
        .map(|&t| {
            let (_, _, sample, warnings) = frame(engine, t, false);
            (sample, warnings)
        })
        .collect()
}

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
fn a_run_from_before_zero_repeats_bit_for_bit() {
    let times = [-5.5, -4.5, -3.0, -2.75, -1.0, 0.0, 0.5, 3.0];
    let (mut a, mut b) = (loaded(), loaded());
    for (k, &t) in times.iter().enumerate() {
        let u = k % 2 == 1;
        let (fa, fb) = (frame(&mut a, t, u), frame(&mut b, t, u));
        assert_eq!(
            (fa.0, fa.1, fa.2.to_bits(), fa.3),
            (fb.0, fb.1, fb.2.to_bits(), fb.3)
        );
        assert_eq!(a.state_words(), b.state_words(), "t {t}");
    }
}

#[test]
fn the_decoded_blob_runs_the_same_frames_before_zero() {
    let mut engine = loaded();
    let blob = engine.compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    let inputs = executable.inputs().to_vec();
    assert_eq!(engine.state_words(), executable.state_words(), "at load");
    let mut warned = 0;
    for (t, u) in [
        (-4.25, false),
        (-3.25, true),
        (-2.0, false),
        (-1.0, true),
        (0.0, true),
        (2.5, false),
    ] {
        let (count, latch, sample, warnings) = frame(&mut engine, t, u);
        let values: Vec<Value> = inputs
            .iter()
            .map(|input| {
                if input.path.ends_with(".uR") {
                    Value::Real(10.0 + t)
                } else {
                    Value::Boolean(u)
                }
            })
            .collect();
        let sink = Warnings::default();
        executable
            .execute_frame(t, &values, &sink)
            .expect("executes");
        // The same warnings at the same frames. Only the frame from -3.25 s to -2 s warns: the
        // frame from 0 s to 2.5 s spans two instants too, after the block has already warned.
        assert_eq!(sink.0.get(), warnings, "warnings at t {t}");
        assert_eq!(
            warnings,
            usize::from(t == -2.0),
            "the warning's frame, t {t}"
        );
        warned += warnings;
        let outs: Vec<Value> = executable.output_values().cloned().collect();
        let paths: Vec<&str> = executable.outputs().iter().map(|o| o.path).collect();
        let at =
            |name: &str| outs[paths.iter().position(|p| p.ends_with(name)).expect(name)].clone();
        assert!(at(".y_cnt").bit_eq(&Value::Integer(count)), "t {t}");
        assert!(at(".y_lat").bit_eq(&Value::Boolean(latch)), "t {t}");
        assert!(at(".y_ts").bit_eq(&Value::Real(sample)), "t {t}");
        // The raw state words agree after every frame, the trigger's index and flags among them.
        assert_eq!(engine.state_words(), executable.state_words(), "t {t}");
    }
    assert_eq!(warned, 1, "the block warns once in a run");
}

#[test]
fn a_capture_before_zero_restores_and_continues_bit_for_bit() {
    // Captured at -3.5 s, between two instants before zero, and carried as bytes.
    let mut source = loaded();
    assert_eq!(
        samples(&mut source, &[-4.5, -3.5]),
        [(7.0, 0), (6.5, 0)],
        "off the grid, then the instant at -4 s"
    );
    let bytes = source.state_snapshot().expect("captures").into_bytes();
    let snapshot = EngineStateSnapshot::from_bytes(&bytes).expect("decodes");
    let mut restored = loaded();
    restored.restore_state(&snapshot).expect("restores");
    assert_eq!(restored.state_words(), source.state_words());
    assert_eq!(
        restored.state_snapshot().expect("captures").as_bytes(),
        bytes.as_slice()
    );
    // The restored run fires the instants the source fires: none at -3.25 s (no new index),
    // then -3, -2, -1, 0 and 1 s.
    let onward = [-3.25, -2.5, -2.0, -1.0, 0.0, 1.0];
    for t in onward {
        assert_eq!(
            frame(&mut restored, t, false),
            frame(&mut source, t, false),
            "t {t}"
        );
        assert_eq!(restored.state_words(), source.state_words(), "t {t}");
    }
    // And they are the instants of a run that was never captured.
    let mut whole = loaded();
    assert_eq!(
        samples(&mut whole, &[-4.5, -3.5, -3.25, -2.5, -2.0, -1.0, 0.0, 1.0]),
        [
            (7.0, 0),
            (6.5, 0),
            (6.5, 0),
            (7.5, 0),
            (8.0, 0),
            (9.0, 0),
            (10.0, 0),
            (11.0, 0)
        ]
    );
    assert_eq!(whole.state_words(), source.state_words());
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
            Err(OcError::State(EngineStateError::InvalidBlockState { block, detail })) => {
                assert!(block.ends_with("pulse_snapshot.s1"), "{block}");
                assert!(detail.contains(invariant), "{index} {flags:#x}: {detail}");
            }
            other => panic!("index {index}, flags {flags:#x}: {other:?}"),
        }
    }
}
