//! Shared scenario inputs and frame drivers.

use oce_api::{Engine, ExecutionMode, OcError, Value};
pub(crate) const MODEL: &[u8] =
    include_bytes!("../../../../tests/fixtures/checked_execution/divide_stage.jsonld");
pub(crate) const PATHS: [&str; 3] = [
    "urn:seq#denominator",
    "urn:seq#healthy",
    "urn:seq#numerator",
];

pub(crate) fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(MODEL).unwrap();
    engine
}

/// Capture observations before the slot result releases its borrow of the engine.
pub(crate) fn frame(
    engine: &mut Engine,
    named: bool,
    t: f64,
    numerator: f64,
    denominator: f64,
) -> Result<(u64, i64, Vec<String>), OcError> {
    let values = [
        Value::Real(denominator),
        Value::Boolean(false),
        Value::Real(numerator),
    ];
    if named {
        let entries = std::array::from_fn::<_, 3, _>(|i| (PATHS[i], values[i].clone()));
        let plan = engine.prepare_frame(t, &entries)?;
        let done = engine.execute_frame(plan)?;
        Ok((
            done.sequence(),
            done.outputs()[0].1.as_integer().unwrap(),
            done.diagnostics()
                .iter()
                .map(|w| w.message.clone())
                .collect(),
        ))
    } else {
        let slots = engine.frame_slots()?;
        let done = engine.execute_slots(&slots, t, &values)?;
        Ok((
            done.sequence(),
            done.output(0).unwrap().as_integer().unwrap(),
            done.diagnostics()
                .iter()
                .map(|w| w.message.clone())
                .collect(),
        ))
    }
}
