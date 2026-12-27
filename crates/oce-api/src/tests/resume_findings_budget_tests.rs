//! `resume` refuses the warnings that a load would refuse for their amount (issue #1354): past the
//! 8 MiB budget on diagnostic text it leaves the engine stopped, with every change pending.

use std::sync::Arc;

use oce_model::ValueType;

use super::common::{Mb, advance, identified, rp};
use crate::{DiagCode, Engine, EngineStateError, OcError, RunMode, Value};

/// The hold that every block is loaded with, and one that its period of `7e307` is too short for.
/// The warning prints both numbers with all their digits.
const LOADED: f64 = 0.04;
const TOO_LONG: f64 = 8e307;

#[test]
fn resume_past_the_text_budget_keeps_every_change_pending_and_works_once_they_are_taken_back() {
    let mut builder = Mb::new();
    let mut inputs = Vec::new();
    for _ in 0..10_500 {
        let (_, input, _) = builder.block(
            "CDL.Logical.VariablePulse",
            &[ValueType::Real],
            &[ValueType::Boolean],
            vec![rp("period", 7e307), rp("minTruFalHol", LOADED)],
        );
        inputs.push(input[0]);
    }
    let mut model = builder.finish();
    model.external_inputs = inputs;
    // A name of 104 bytes for each block: the budget counts the subject too.
    for block in &mut model.blocks {
        block.instance_iri = Some(Arc::from(format!("urn:{:0>100}", block.id.0)));
    }
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(identified(model), Some("urn:many"))
        .unwrap();
    let before = engine.state_snapshot().unwrap().into_bytes();
    engine.halt().unwrap();
    let holds: Vec<String> = engine
        .params()
        .to_vec()
        .into_iter()
        .map(|(path, ..)| path)
        .filter(|path| path.ends_with(".minTruFalHol"))
        .collect();
    let set_all = |engine: &mut Engine, value: f64| {
        for path in &holds {
            engine.set_param(path, Value::Real(value)).unwrap();
        }
    };
    let all_are = |engine: &Engine, value: f64| {
        let is = |path: &String| engine.get_param(path).unwrap().bit_eq(&Value::Real(value));
        holds.iter().all(is)
    };

    set_all(&mut engine, TOO_LONG);
    let refused = engine.resume().unwrap_err();
    assert!(matches!(refused, OcError::Validate { .. }), "{refused:?}");
    let codes = |error: &OcError| {
        let codes = error.diagnostics().iter().map(|found| found.code);
        codes.collect::<Vec<_>>()
    };
    assert_eq!(codes(&refused), [DiagCode::ResourceLimitExceeded]);
    assert_eq!(engine.param_findings(), refused.diagnostics());
    assert_eq!(engine.mode(), RunMode::Halted);
    assert!(all_are(&engine, TOO_LONG), "every change is pending");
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
    assert!(engine.resume().unwrap().findings.is_empty());
    assert_eq!(engine.mode(), RunMode::Running);
    assert_eq!(engine.state_snapshot().unwrap().into_bytes(), before);
}
