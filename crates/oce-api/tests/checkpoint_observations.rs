//! A checkpoint captured into kept buffers: what it allocates, and that its bytes are those of the
//! moment it was taken, whatever happens to the engine afterwards and wherever it is encoded.
//!
//! The programs are the frame harness's five fixtures, in both execution modes. The counts are
//! exact, from the counting allocator this binary links. None is a time.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, EngineCheckpoint, ExecutionMode, Value};

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// One fixture's engine with the complete input set of a frame.
struct Run {
    name: &'static str,
    engine: Engine,
    inputs: Vec<(String, Value)>,
}

impl Run {
    fn all(mode: ExecutionMode) -> Vec<Self> {
        let cases = super::CASES.iter();
        cases
            .map(|&(name, bytes, _, _)| {
                let (engine, inputs) = super::setup(bytes, &super::options(mode, None));
                Self {
                    name,
                    engine,
                    inputs,
                }
            })
            .collect()
    }

    fn frames(&mut self, times: std::ops::Range<u32>) {
        let pairs: Vec<_> = self
            .inputs
            .iter()
            .map(|(path, value)| (path.as_str(), value.clone()))
            .collect();
        for time in times {
            let plan = self.engine.prepare_frame(f64::from(time), &pairs).unwrap();
            self.engine.execute_frame(plan).unwrap();
        }
    }

    /// The bytes of one `state_snapshot` call now.
    fn snapshot(&self) -> Vec<u8> {
        self.engine.state_snapshot().unwrap().into_bytes()
    }

    fn capture(&self, into: &mut EngineCheckpoint) -> AllocationInfo {
        measure(|| self.engine.checkpoint_into(into).unwrap())
    }
}

/// The bytes of `checkpoint`, which its two encoders agree on.
fn encoded(checkpoint: &EngineCheckpoint) -> Vec<u8> {
    let mut buffer = vec![0; checkpoint.snapshot_len()];
    assert_eq!(
        checkpoint.write_snapshot(&mut buffer).unwrap(),
        buffer.len()
    );
    assert_eq!(checkpoint.to_snapshot().unwrap().as_bytes(), buffer);
    buffer
}

#[test]
fn a_checkpoint_encodes_the_snapshot_of_its_moment_after_more_frames_on_a_thread_and_alone() {
    for mode in MODES {
        for mut run in Run::all(mode) {
            let context = format!("{} {mode:?}", run.name);
            let mut kept = run.engine.checkpoint().unwrap();
            assert_eq!(encoded(&kept), run.snapshot(), "{context}: before a frame");
            let mut at = 0;
            for frames in [1, 1, 5] {
                run.frames(at..at + frames);
                at += frames;
                let expected = run.snapshot();
                run.engine.checkpoint_into(&mut kept).unwrap();
                assert_eq!(encoded(&kept), expected, "{context}: frame {at}");

                run.frames(at..at + 3);
                at += 3;
                assert_ne!(run.snapshot(), expected, "{context}: the engine moved on");
                assert_eq!(encoded(&kept), expected, "{context}: after more frames");

                // The engine runs on while another thread encodes, and has its buffers back after.
                let encoder = std::thread::spawn(move || {
                    let bytes = encoded(&kept);
                    (kept, bytes)
                });
                run.frames(at..at + 3);
                at += 3;
                let bytes;
                (kept, bytes) = encoder.join().unwrap();
                assert_eq!(bytes, expected, "{context}: on another thread");
            }
            let expected = run.snapshot();
            run.engine.checkpoint_into(&mut kept).unwrap();
            drop(run);
            assert_eq!(encoded(&kept), expected, "{context}: without its engine");
        }
    }
}

#[test]
fn a_repeated_capture_allocates_nothing() {
    // The counter counts, so a zero below is a measurement.
    let positive = measure(|| drop(std::hint::black_box(vec![0_u8; 64])));
    assert_eq!((positive.count_total, positive.bytes_total), (1, 64));
    for mode in MODES {
        for mut run in Run::all(mode) {
            let context = format!("{} {mode:?}", run.name);
            let mut kept = run.engine.checkpoint().unwrap();
            // Before the first frame there is no previous time, and the check of the state words
            // compares them with fresh ones: one buffer, given back before the call returns.
            let first = run.capture(&mut kept);
            assert!(first.count_total <= 1, "{context}: {first:?}");
            assert_eq!(first.count_current, 0, "{context}: {first:?}");
            for time in 0..4 {
                run.frames(time..time + 1);
                let repeated = run.capture(&mut kept);
                assert_eq!(repeated, AllocationInfo::default(), "{context} {time}");
                assert_eq!(encoded(&kept), run.snapshot(), "{context} {time}");
            }
        }
    }
}

#[test]
fn one_checkpoint_serves_every_program_and_allocates_only_to_grow() {
    for mode in MODES {
        let mut runs = Run::all(mode);
        for run in &mut runs {
            run.frames(0..3);
        }
        let largest = runs.iter().find(|run| run.name == "controller").unwrap();
        let mut kept = largest.engine.checkpoint().unwrap();
        for run in &runs {
            assert_eq!(largest.capture(&mut kept), AllocationInfo::default());
            let smaller = run.capture(&mut kept);
            assert_eq!(smaller, AllocationInfo::default(), "{} {mode:?}", run.name);
            assert_eq!(encoded(&kept), run.snapshot(), "{} {mode:?}", run.name);
        }

        let smallest = runs.iter().find(|run| run.name == "arithmetic").unwrap();
        let mut kept = smallest.engine.checkpoint().unwrap();
        let grown = largest.capture(&mut kept);
        assert_eq!(grown.count_total, 2, "{mode:?}: the values and the words");
        assert_eq!(largest.capture(&mut kept), AllocationInfo::default());
        assert_eq!(encoded(&kept), largest.snapshot(), "{mode:?}");
    }
}
