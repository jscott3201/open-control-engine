//! Real refusals of a replay, for the tests of what `oce-verify` says about one. Only `oce-replay`
//! builds its errors (issue #1379), so each comes from a replay that ends with it.

use oce_api::Engine;
use oce_replay::{
    Column, ColumnKind, ColumnMap, ColumnSpec, ColumnarSource, EngineRefusal, InputMap,
    MissingPolicy, OnRefusal, RefusalCause, Replay, ReplayError, ReplayLimits, ReplayOptions,
    TimeBase, TimeColumn, Trace,
};

const RATIO: &[u8] = include_bytes!("../tests/fixtures/subjects/ratio_alarm.cxf.json");

/// Replay the ratio subject over `rows` of its inputs `den` and `num`, one second apart from
/// `t0`, with the options that `change` sets. A NaN is a missing sample.
pub(crate) fn replay(
    t0: f64,
    rows: &[[f64; 2]],
    change: impl FnOnce(&mut ReplayOptions),
) -> Result<Trace, ReplayError> {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(RATIO).expect("the subject loads");
    let definitions = engine.input_definitions().expect("loaded");
    let columns: Vec<ColumnSpec> = definitions
        .iter()
        .map(|input| ColumnSpec::new(input.path.clone(), ColumnKind::Real))
        .collect();
    let map = InputMap::resolve(
        &definitions,
        &columns,
        &ColumnMap::by_name(&columns),
        &MissingPolicy::Refuse,
        &[],
    )
    .expect("the map resolves");
    let mut options = ReplayOptions::new(TimeBase::Recorded);
    options.on_refusal = OnRefusal::RecordAndContinue;
    change(&mut options);
    let samples = columns
        .into_iter()
        .enumerate()
        .map(|(slot, column)| {
            let values = rows.iter().map(|row| row[slot]).collect();
            (column.name, Column::Real(values))
        })
        .collect();
    let times = (0..rows.len()).map(|row| t0 + row as f64).collect();
    let source = ColumnarSource::new(
        &map,
        TimeColumn::Seconds(times),
        samples,
        &ReplayLimits::default(),
    )?;
    let (_, trace) = Replay::new(engine, map, source, options)?.run()?;
    Ok(trace)
}

/// The cause of the one refused frame of a replay whose sample of `den` is `value`.
fn cause(value: f64) -> RefusalCause {
    let trace = replay(0.0, &[[value, 1.0]], |_| {}).expect("a recorded refusal");
    trace.refusals()[0].cause.clone()
}

/// The refusal of a frame for the missing input `den`.
pub(crate) fn missing_input() -> RefusalCause {
    cause(f64::NAN)
}

/// The engine's refusal of a frame, of the class `class` and with the text `text`.
pub(crate) fn engine_refusal(class: EngineRefusal, text: &str) -> RefusalCause {
    let mut cause = cause(f64::INFINITY);
    let RefusalCause::Engine {
        refusal, message, ..
    } = &mut cause
    else {
        panic!("expected the engine's refusal, got {cause:?}");
    };
    *refusal = class;
    *message = text.to_owned();
    cause
}
