//! Verify settled event images at load and after the final frame.
use super::pulse_frames::{frame, loaded};
use oce_api::Value;
use oce_graph::blob::Executable;
pub(crate) fn the_blob_entry_derives_the_same_plan_and_runs_the_same_frames() {
    let mut engine = loaded();
    let blob = engine.compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    assert!(
        !executable.decoded().schedule.events.is_empty(),
        "the decoder derived the plan"
    );
    let inputs = executable.inputs().to_vec();
    for (t, u) in [
        (0.0, false),
        (1.0, true),
        (2.0, false),
        (3.0, true),
        (6.5, true),
    ] {
        let (count, latch, sample, _) = frame(&mut engine, t, u);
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
        executable
            .execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
            .expect("executes");
        let outs: Vec<Value> = executable.output_values().cloned().collect();
        let paths: Vec<&str> = executable.outputs().iter().map(|o| o.path).collect();
        let at =
            |name: &str| outs[paths.iter().position(|p| p.ends_with(name)).expect(name)].clone();
        assert!(at(".y_cnt").bit_eq(&Value::Integer(count)), "t {t}");
        assert!(at(".y_lat").bit_eq(&Value::Boolean(latch)), "t {t}");
        assert!(at(".y_ts").bit_eq(&Value::Real(sample)), "t {t}");
    }
    super::observations::entry(&engine, &executable);
}

pub(crate) fn a_restore_to_before_the_first_frame_runs_the_same_initial_frame() {
    // Captured right after load: the stored words are `init_state`'s, and the next frame is the
    // initial one, where the sample instant at t = 0 samples and `Latch` reads `Change`'s
    // initialisation pulse (decision 3 as revised).
    let fresh = loaded();
    let before = fresh.state_snapshot().expect("captures before any frame");
    let mut restored = loaded();
    restored.restore_state(&before).expect("restores");
    assert_eq!(
        super::observations::state(&restored),
        super::observations::state(&loaded())
    );
    let mut fresh = fresh;
    for (t, u) in [(0.0, true), (1.0, true), (2.0, false), (3.0, true)] {
        assert_eq!(frame(&mut restored, t, u), frame(&mut fresh, t, u), "t {t}");
    }
    let mut again = loaded();
    again.restore_state(&before).expect("restores");
    let first = frame(&mut again, 0.0, true);
    assert_eq!((first.0, first.1, first.2), (0, true, 10.0));
}
