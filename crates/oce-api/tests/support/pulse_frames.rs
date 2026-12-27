//! Shared scenario inputs and frame drivers.

use oce_api::{Engine, Value};
pub(crate) const MODEL: &str = include_str!("../fixtures/pulse_snapshot.jsonld");
pub(crate) const ROOT: &str = "http://example.org#pulse_snapshot.";

pub(crate) fn loaded() -> Engine {
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(MODEL.as_bytes()).expect("loads");
    engine
}

/// One frame: the count, the latch, the sample, and how many warnings it emitted.
pub(crate) fn frame(engine: &mut Engine, t: f64, u: bool) -> (i64, bool, f64, usize) {
    let (pu, pr) = (format!("{ROOT}u"), format!("{ROOT}uR"));
    let prepared = engine
        .prepare_frame(
            t,
            &[
                (pu.as_str(), Value::Boolean(u)),
                (pr.as_str(), Value::Real(10.0 + t)),
            ],
        )
        .expect("prepares");
    let done = engine.execute_frame(prepared).expect("executes");
    for warning in done.diagnostics() {
        assert_eq!(warning.code, oce_api::RuntimeWarningCode::SampleTriggerSpan);
        assert_eq!(
            done.instance_path(warning.block_index),
            Some("http://example.org#pulse_snapshot.s1")
        );
    }
    let get = |name: &str| {
        done.outputs()
            .iter()
            .find(|(p, _)| *p == format!("{ROOT}{name}"))
            .map(|(_, v)| v.clone())
            .expect(name)
    };
    let count = match get("y_cnt") {
        Value::Integer(n) => n,
        other => panic!("{other:?}"),
    };
    let latch = matches!(get("y_lat"), Value::Boolean(true));
    let sample = match get("y_ts") {
        Value::Real(x) => x,
        other => panic!("{other:?}"),
    };
    (count, latch, sample, done.diagnostics().len())
}

/// The sampler's output and the warnings of each frame at `times`.
pub(crate) fn samples(engine: &mut Engine, times: &[f64]) -> Vec<(f64, usize)> {
    times
        .iter()
        .map(|&t| {
            let (_, _, sample, warnings) = frame(engine, t, false);
            (sample, warnings)
        })
        .collect()
}
