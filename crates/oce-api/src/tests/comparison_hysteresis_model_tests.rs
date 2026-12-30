//! A negative hysteresis `h` of the four comparison blocks in a model built in code (issue #1344).
//! The load gate judges such a model, with no importer before it.
//! `tests/comparison_hysteresis.rs` has the other paths and says what each does.

use super::common::*;
use oce_diag::DiagCode;

const COMPARISONS: [(&str, usize); 4] = [
    ("CDL.Reals.Greater", 2),
    ("CDL.Reals.GreaterThreshold", 1),
    ("CDL.Reals.Less", 2),
    ("CDL.Reals.LessThreshold", 1),
];

/// One block of `class` with `h`, its `inputs` on the boundary.
fn model(class: &str, inputs: usize, h: Value) -> ModelGraph {
    let mut builder = Mb::new();
    let ports = vec![ValueType::Real; inputs];
    let params = vec![(Arc::from("h"), h)];
    let (_, inputs, _) = builder.block(class, &ports, &[ValueType::Boolean], params);
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

/// The engine that runs the model, or the code and the text of each finding of the refusal.
fn built(class: &str, inputs: usize, h: Value) -> Result<Engine, Vec<(DiagCode, String)>> {
    let mut engine = Engine::new();
    match engine.build_model_in_memory(model(class, inputs, h), None) {
        Ok(()) => Ok(engine),
        Err(OcError::Validate { source, .. }) => {
            let findings = source.diagnostics.iter();
            Err(findings.map(|d| (d.code, d.message.clone())).collect())
        }
        Err(other) => panic!("the load gate judges the model: {other:?}"),
    }
}

#[test]
fn a_model_with_a_negative_hysteresis_is_refused() {
    for (class, inputs) in COMPARISONS {
        let refused = |h| match built(class, inputs, h) {
            Ok(_) => panic!("{class} loads"),
            Err(findings) => findings,
        };
        for h in [-5e-324, -f64::MIN_POSITIVE, -1.0, f64::MIN] {
            let text = format!(
                "parameter `h` on block `{class}` must be >= 0; got {}",
                shown(h)
            );
            let expected = [(DiagCode::ParameterOutOfRange, text)];
            assert_eq!(refused(Value::Real(h)), expected);
        }
        let integer = refused(Value::Integer(-1));
        assert_eq!(integer.len(), 1);
        assert_eq!(integer[0].0, DiagCode::ParameterOutOfRange);
        for h in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let found = refused(Value::Real(h));
            assert_eq!(found.len(), 1, "{class}: {h}: {found:?}");
            assert_eq!(found[0].0, DiagCode::NonFiniteParameter);
        }
        // A value of another kind has its own finding, and only that one.
        let found = refused(Value::Boolean(false));
        assert_eq!(found.len(), 1, "{class}: {found:?}");
        assert_eq!(found[0].0, DiagCode::ParameterKindMismatch);
    }
}

#[test]
fn a_model_with_a_hysteresis_of_either_zero_or_above_loads_and_keeps_its_bits() {
    for (class, inputs) in COMPARISONS {
        for h in [0.0, -0.0, 5e-324, 1.0, f64::MAX] {
            let engine = built(class, inputs, Value::Real(h));
            let engine = engine.unwrap_or_else(|found| panic!("{class}: {h:e}: {found:?}"));
            assert_eq!(engine.param_findings(), []);
            let held: Vec<Value> = engine.params().iter().map(|row| row.1.clone()).collect();
            assert_eq!(held.len(), 1);
            assert!(held[0].bit_eq(&Value::Real(h)), "{h:e}: {held:?}");
        }
        assert!(built(class, inputs, Value::Integer(0)).is_ok());
    }
}
