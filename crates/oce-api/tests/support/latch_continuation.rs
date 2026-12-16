//! Set-under-clear words, snapshot suffixes and entry parity.
use super::latch_frames::*;
use oce_api::{EngineStateSnapshot, Value};
use oce_graph::blob::Executable;
pub(crate) fn the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame(
    under_clear: impl Fn(&oce_api::Engine) -> bool,
) -> [usize; 2] {
    [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ]
    .map(|(graph, start)| {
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
            set_under_clr += usize::from(under_clear(&first));
            let snapshot = first.state_snapshot().expect("captures");
            let decoded =
                EngineStateSnapshot::from_bytes(snapshot.as_bytes()).expect("the bytes decode");
            let (mut second, _) = loaded(&graph);
            second.restore_state(&decoded).expect("restores");
            assert_eq!(
                super::observations::state(&second),
                super::observations::state(&first),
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
                    super::observations::state(&second),
                    super::observations::state(&first),
                    "frame {k}"
                );
            }
        }
        set_under_clr
    })
}

pub(crate) fn the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame() {
    for (graph, start) in [
        (negated_sample_clear(), 0.0),
        (sample_beside_a_level(), 1.5),
    ] {
        let (mut engine, outputs) = loaded(&graph);
        let blob = engine.compile_blob().expect("compiles").bytes;
        let mut executable = Executable::from_blob(&blob).expect("decodes");
        let inputs = executable.inputs().to_vec();
        super::observations::entry(&engine, &executable);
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
            super::observations::entry(&engine, &executable);
        }
    }
}
