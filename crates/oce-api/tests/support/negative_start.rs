//! Negative-start repetition, entry and continuation word parity.
use super::pulse_frames::{frame, loaded, samples};
use oce_api::{EngineStateSnapshot, Value};
use oce_graph::blob::Executable;
use std::cell::Cell;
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

pub(crate) fn a_run_from_before_zero_repeats_bit_for_bit() {
    let times = [-5.5, -4.5, -3.0, -2.75, -1.0, 0.0, 0.5, 3.0];
    let (mut a, mut b) = (loaded(), loaded());
    for (k, &t) in times.iter().enumerate() {
        let u = k % 2 == 1;
        let (fa, fb) = (frame(&mut a, t, u), frame(&mut b, t, u));
        assert_eq!(
            (fa.0, fa.1, fa.2.to_bits(), fa.3),
            (fb.0, fb.1, fb.2.to_bits(), fb.3)
        );
        assert_eq!(
            super::observations::state(&a),
            super::observations::state(&b),
            "t {t}"
        );
    }
}

pub(crate) fn the_decoded_blob_runs_the_same_frames_before_zero() {
    let mut engine = loaded();
    let blob = engine.compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    let inputs = executable.inputs().to_vec();
    super::observations::entry(&engine, &executable);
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
        super::observations::entry(&engine, &executable);
    }
    assert_eq!(warned, 1, "the block warns once in a run");
}

pub(crate) fn a_capture_before_zero_restores_and_continues_bit_for_bit() {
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
    assert_eq!(
        super::observations::state(&restored),
        super::observations::state(&source)
    );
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
        assert_eq!(
            super::observations::state(&restored),
            super::observations::state(&source),
            "t {t}"
        );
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
    assert_eq!(
        super::observations::state(&whole),
        super::observations::state(&source)
    );
}
