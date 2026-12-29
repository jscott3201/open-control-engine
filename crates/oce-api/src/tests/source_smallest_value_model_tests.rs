//! A value below the smallest one of `MovingAverage`, `Ramp` or `SampleTrigger`, and an `h` of `Stage`
//! outside its limits, in a model built in code (issue #1346). The load gate judges such a model, with
//! no importer before it. `tests/source_smallest_values.rs` has the other paths and says what each does.

use super::common::*;
use oce_diag::DiagCode;

/// One block of `class` with `params`, its inputs on the boundary.
fn model(class: &str, params: &[(&str, Value)]) -> ModelGraph {
    let (inputs, output): (&[ValueType], _) = match class {
        "CDL.Reals.MovingAverage" => (&[ValueType::Real], ValueType::Real),
        "CDL.Reals.Ramp" => (&[ValueType::Real, ValueType::Boolean], ValueType::Real),
        "CDL.Integers.Stage" => (&[ValueType::Real], ValueType::Integer),
        _ => (&[], ValueType::Boolean),
    };
    let params = params
        .iter()
        .map(|(name, value)| (Arc::from(*name), value.clone()))
        .collect();
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(class, inputs, &[output], params);
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

/// The code and the text of each finding of the refusal; none if the model loads without a finding.
fn findings(class: &str, params: &[(&str, Value)]) -> Vec<(DiagCode, String)> {
    let mut engine = Engine::new();
    match engine.build_model_in_memory(model(class, params), None) {
        Ok(()) => {
            assert_eq!(engine.param_findings(), []);
            Vec::new()
        }
        Err(OcError::Validate { source, .. }) => {
            let findings = source.diagnostics.iter();
            findings.map(|d| (d.code, d.message.clone())).collect()
        }
        Err(other) => panic!("the load gate judges the model: {other:?}"),
    }
}

#[test]
fn a_model_below_the_smallest_value_is_refused_with_one_finding() {
    for (class, name, smallest, limit) in [
        (
            "CDL.Reals.MovingAverage",
            "delta",
            1e-5_f64,
            "`delta` on block `CDL.Reals.MovingAverage` must be >= 0.00001; got ",
        ),
        (
            "CDL.Reals.Ramp",
            "raisingSlewRate",
            1e-12,
            "`Td` on block `CDL.Reals.Ramp` must be >= 0.000000000000001; got ",
        ),
        (
            "CDL.Logical.Sources.SampleTrigger",
            "period",
            1e-37,
            "`period` on block `CDL.Logical.Sources.SampleTrigger` must be >= \
             0.0000000000000000000000000000000000001; got ",
        ),
    ] {
        let found = |value| findings(class, &[(name, value)]);
        for allowed in [smallest, smallest.next_up(), 1.0] {
            assert_eq!(found(Value::Real(allowed)), [], "{class}: {allowed:e}");
        }
        assert_eq!(found(Value::Integer(1)), []);
        let below = found(Value::Real(smallest.next_down()));
        assert_eq!(below.len(), 1, "{below:?}");
        assert_eq!(below[0].0, DiagCode::ParameterOutOfRange);
        let text = format!("parameter {limit}");
        assert!(below[0].1.starts_with(&text), "{below:?}");
        for (value, code) in [
            (Value::Real(5e-324), DiagCode::ParameterOutOfRange),
            (Value::Real(0.0), DiagCode::ParameterOutOfRange),
            (Value::Real(-0.0), DiagCode::ParameterOutOfRange),
            (Value::Real(f64::MIN), DiagCode::ParameterOutOfRange),
            (Value::Integer(0), DiagCode::ParameterOutOfRange),
            (Value::Real(f64::NAN), DiagCode::NonFiniteParameter),
            (Value::Real(f64::INFINITY), DiagCode::NonFiniteParameter),
            (Value::Real(f64::NEG_INFINITY), DiagCode::NonFiniteParameter),
            (Value::Boolean(true), DiagCode::ParameterKindMismatch),
            (
                Value::String(Arc::from("1")),
                DiagCode::ParameterKindMismatch,
            ),
        ] {
            let codes: Vec<_> = found(value.clone()).iter().map(|found| found.0).collect();
            assert_eq!(codes, [code], "{class}: {value:?}");
        }
    }
}

#[test]
fn a_model_with_a_hysteresis_of_a_stage_is_judged_by_the_divided_limits() {
    for n in [3_i64, 5, 7, 1000] {
        let count = n as f64;
        let (least, most) = (0.001 / count, 0.5 / count);
        for (h, count) in [
            (least, 0),
            (most, 0),
            (least.next_down(), 1),
            (most.next_up(), 1),
        ] {
            let found = findings(
                "CDL.Integers.Stage",
                &[
                    ("n", Value::Integer(n)),
                    ("holdDuration", Value::Real(1.0)),
                    ("h", Value::Real(h)),
                ],
            );
            assert_eq!(found.len(), count, "{n} {h:e}: {found:?}");
            assert!(
                found
                    .iter()
                    .all(|each| each.0 == DiagCode::ParameterOutOfRange)
            );
        }
    }
}
