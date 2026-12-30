//! `resume` refuses the warnings that a load would refuse for their amount (issue #1354): past the
//! 8 MiB budget on diagnostic text it leaves the engine stopped, with every change pending.

use super::common::advance;
use super::text_budget::{LEFT_OUT, STAGES, ZERO_HOLD, most_that_fit};
use crate::{DiagCode, Engine, EngineStateError, OcError, RunMode, Value};

/// The hold that every block of [`STAGES`] is loaded with.
const LOADED: f64 = 1.0;

/// A stopped engine with `count` blocks and the paths of their hold times.
fn stopped(count: usize) -> (Engine, Vec<String>) {
    let mut engine = Engine::new();
    let (report, _) = engine
        .load_cxf(STAGES.document(count).as_bytes())
        .expect("loads");
    assert!(report.warnings.is_empty());
    engine.halt().unwrap();
    (engine, (0..count).map(|block| STAGES.path(block)).collect())
}

#[test]
fn resume_past_the_text_budget_keeps_every_change_pending_and_works_once_they_are_taken_back() {
    let (mut one, path) = stopped(1);
    one.set_param(&path[0], Value::Real(ZERO_HOLD)).unwrap();
    let warnings = one.resume().unwrap().warnings;
    assert_eq!(warnings.len(), 1);

    // More blocks than have room for their warnings.
    let (mut engine, holds) = stopped(most_that_fit(&warnings[0]) + LEFT_OUT);
    let before = engine.state_snapshot().unwrap().into_bytes();
    let set_all = |engine: &mut Engine, value: f64| {
        for path in &holds {
            engine.set_param(path, Value::Real(value)).unwrap();
        }
    };
    let all_are = |engine: &Engine, value: f64| {
        let is = |path: &String| engine.get_param(path).unwrap().bit_eq(&Value::Real(value));
        holds.iter().all(is)
    };

    set_all(&mut engine, ZERO_HOLD);
    let refused = engine.resume().unwrap_err();
    assert!(matches!(refused, OcError::Validate { .. }), "{refused:?}");
    let codes = |error: &OcError| {
        let codes = error.diagnostics().iter().map(|found| found.code);
        codes.collect::<Vec<_>>()
    };
    assert_eq!(codes(&refused), [DiagCode::ResourceLimitExceeded]);
    let counted = format!("{LEFT_OUT} more diagnostic(s) are not listed");
    assert!(refused.diagnostics()[0].message.starts_with(&counted));
    assert_eq!(engine.param_findings(), refused.diagnostics());
    assert_eq!(engine.mode(), RunMode::Halted);
    assert!(all_are(&engine, ZERO_HOLD), "every change is pending");
    assert!(matches!(
        advance(&mut engine, 0.0, &[]),
        Err(OcError::State {
            source: EngineStateError::PendingParameterEdits
        })
    ));
    let held = |block: &oce_model::BlockInstance| block.params.values[1].1.clone();
    assert!(
        engine
            .model
            .blocks
            .iter()
            .all(|block| held(block).bit_eq(&Value::Real(LOADED))),
        "the model has its own values"
    );

    set_all(&mut engine, LOADED);
    assert!(all_are(&engine, LOADED));
    assert!(engine.resume().unwrap().warnings.is_empty());
    assert_eq!(engine.mode(), RunMode::Running);
    assert_eq!(engine.state_snapshot().unwrap().into_bytes(), before);
}
