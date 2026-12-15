//! Set-under-clear words, snapshot suffixes and entry parity.
use super::latch_frames::*;
use oce_api::{EngineStateSnapshot, Value};
use oce_graph::blob::Executable;
#[test]
fn the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame() {
    for (graph, start) in [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ] {
        let (mut whole, outputs) = loaded(&graph);
        let expected: Vec<Vec<bool>> = (0..10)
            .map(|k| frame(&mut whole, &outputs, start + k as f64, A[k]))
            .collect();
        let mut set_under_clr = 0;
        for capture in 0..9 {
            let (mut first, _) = loaded(&graph);
            for (k, a) in A.iter().enumerate().take(capture + 1) {
                frame(&mut first, &outputs, start + k as f64, *a);
            }
            // The state the engine could not hold before: an output word 1 followed by an
            // event word with `clr`'s bit set (the latch set while `clr` was true).
            set_under_clr += usize::from(
                first
                    .verification_words()
                    .windows(2)
                    .any(|pair| pair[0] == 1 && pair[1] & 2 == 2),
            );
            let snapshot = first.state_snapshot().expect("captures");
            let decoded =
                EngineStateSnapshot::from_bytes(snapshot.as_bytes()).expect("the bytes decode");
            let (mut second, _) = loaded(&graph);
            second.restore_state(&decoded).expect("restores");
            assert_eq!(
                second.verification_words(),
                first.verification_words(),
                "frame {capture}"
            );
            for k in capture + 1..10 {
                let t = start + k as f64;
                assert_eq!(
                    frame(&mut second, &outputs, t, A[k]),
                    expected[k],
                    "captured after frame {capture}, frame {k}"
                );
                frame(&mut first, &outputs, t, A[k]);
                assert_eq!(
                    second.verification_words(),
                    first.verification_words(),
                    "frame {k}"
                );
            }
        }
        assert!(
            set_under_clr >= 4,
            "{set_under_clr} captures held a set latch under clr"
        );
    }
}

#[test]
fn the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame() {
    for (graph, start) in [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ] {
        let (mut engine, outputs) = loaded(&graph);
        let blob = engine.compile_blob().expect("compiles").bytes;
        let mut executable = Executable::from_blob(&blob).expect("decodes");
        let inputs = executable.inputs().to_vec();
        assert_eq!(
            engine.verification_words(),
            executable.state_words(),
            "at load"
        );
        for (k, a) in A.iter().enumerate() {
            let t = start + k as f64;
            let row = frame(&mut engine, &outputs, t, *a);
            let values: Vec<Value> = inputs
                .iter()
                .map(|input| {
                    if input.path.ends_with(".a") {
                        Value::Boolean(*a)
                    } else if input.path.ends_with(".r") {
                        Value::Real(0.0)
                    } else {
                        Value::Boolean(false)
                    }
                })
                .collect();
            executable
                .execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
                .expect("executes");
            let outs: Vec<Value> = executable.output_values().cloned().collect();
            let paths: Vec<&str> = executable.outputs().iter().map(|o| o.path).collect();
            for (path, want) in outputs.iter().zip(&row) {
                let at = paths.iter().position(|p| p == path).expect("an output");
                assert!(outs[at].bit_eq(&Value::Boolean(*want)), "frame {k} {path}");
            }
            assert_eq!(
                engine.verification_words(),
                executable.state_words(),
                "frame {k}"
            );
        }
    }
}
