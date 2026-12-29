//! A `VariablePulse` with a short, zero or negative `period` in a model built in code (issue
//! #1343). The load gate judges such a model, with no importer before it.
//! `tests/variable_pulse_periods.rs` has the other paths and says what each does.

use super::common::*;
use oce_diag::{DiagCode, ReplacedValue};

/// One `VariablePulse` with `params`, its input on the boundary.
fn model(params: Vec<(Arc<str>, Value)>) -> ModelGraph {
    let mut builder = Mb::new();
    let ports = (&[ValueType::Real], &[ValueType::Boolean]);
    let (_, inputs, _) = builder.block("CDL.Logical.VariablePulse", ports.0, ports.1, params);
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

fn pulse(period: f64, hold: Option<f64>) -> ModelGraph {
    let hold = hold.map(|hold| rp("minTruFalHol", hold));
    model([rp("period", period)].into_iter().chain(hold).collect())
}

/// The engine that runs `model`, or the codes of the refusal.
fn built(model: ModelGraph) -> Result<Engine, Vec<DiagCode>> {
    let mut engine = Engine::new();
    match engine.build_model_in_memory(model, None) {
        Ok(()) => Ok(engine),
        Err(OcError::Validate { source, .. }) => {
            Err(source.diagnostics.iter().map(|d| d.code).collect())
        }
        Err(other) => panic!("the load gate judges the model: {other:?}"),
    }
}

/// The output at each quarter of `period`, over two periods, with `u` held.
fn quarters(engine: &mut Engine, period: f64, u: f64) -> Vec<bool> {
    let frame = |k: i32| {
        let time = f64::from(k) * period / 4.0;
        let inputs = [("conn#0", Value::Real(u))];
        let frame = engine.prepare_frame(time, &inputs).expect("prepares");
        engine.execute_frame(frame).expect("executes");
        match engine.get_output("conn#1").expect("the output") {
            Value::Boolean(on) => on,
            other => panic!("a Boolean output: {other:?}"),
        }
    };
    (0..8).map(frame).collect()
}

#[test]
fn a_model_without_a_hold_time_is_refused_for_a_period_that_gives_none() {
    for period in [1e-36, 0.0, -0.0, -4.0, f64::MIN] {
        let refused = built(pulse(period, None)).err();
        assert_eq!(refused, Some(vec![DiagCode::ParameterOutOfRange]));
    }
    for hold in [1e-37_f64.next_down(), 0.0, -0.0, -1.0] {
        let refused = built(pulse(4.0, Some(hold))).err();
        assert_eq!(refused, Some(vec![DiagCode::ParameterOutOfRange]));
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for model in [
            pulse(value, None),
            pulse(value, Some(1.0)),
            pulse(4.0, Some(value)),
        ] {
            assert_eq!(built(model).err(), Some(vec![DiagCode::NonFiniteParameter]));
        }
    }
    for (model, start_only) in [
        (pulse(4.0, None), [true, false, false, false]),
        (pulse(4.0, Some(1.5)), [true, true, false, false]),
    ] {
        let run = |u| {
            let mut engine = built(model.clone()).expect("loads");
            assert_eq!(engine.param_findings(), []);
            quarters(&mut engine, 4.0, u)
        };
        assert_eq!(run(0.0), [false; 8]);
        assert_eq!(run(1e-9), start_only.repeat(2));
        assert_eq!(run(1.0), [true; 8]);
    }
}

#[test]
fn a_model_with_a_short_period_has_a_finding_with_both_periods_and_pulses_with_the_used_one() {
    let just_below = (2.0 * 0.04_f64).next_down();
    let mut cases = Vec::new();
    for period in [0.0, -0.0, -4.0, just_below] {
        cases.push((pulse(period, Some(0.04)), period, 0.04 * 2.02));
    }
    let integers = [("period", -4), ("minTruFalHol", 1)];
    let integers = integers.map(|(name, value)| (Arc::from(name), Value::Integer(value)));
    cases.push((model(integers.to_vec()), -4.0, 2.02));
    for (model, given, used) in cases {
        let run = |u| {
            let mut engine = built(model.clone()).expect("loads");
            let found = engine.param_findings();
            let replaced: Vec<_> = found.iter().map(|finding| finding.replaced()).collect();
            assert_eq!(replaced, [Some(ReplacedValue::new(given, used))]);
            quarters(&mut engine, used, u)
        };
        assert_eq!(run(0.0), [false; 8], "{given}");
        assert_eq!(run(1e-9), [true, true, false, false].repeat(2), "{given}");
        assert_eq!(run(1.0), [true; 8], "{given}");
    }
}

/// The longest hold time that leaves a finite period, and the next double (issue #1428).
#[test]
fn a_model_whose_used_period_overflows_is_refused_from_one_double_on() {
    let longest = 8.899470964664929e307_f64;
    let too_long = longest.next_up();
    assert!((longest * 2.02).is_finite() && !(too_long * 2.02).is_finite());
    // A short period had a warning, and one of twice the hold time or more had no finding.
    for (period, hold) in [
        (4.0, too_long),
        (-4.0, f64::MAX),
        (1.79e308, 8.95e307),
        (f64::MAX, too_long),
    ] {
        let refused = built(pulse(period, Some(hold))).err();
        assert_eq!(refused, Some(vec![DiagCode::NonFiniteParameter]));
    }
    for (period, used) in [(4.0, Some(f64::MAX)), (1.79e308, None), (f64::MAX, None)] {
        let mut engine = built(pulse(period, Some(longest))).expect("loads");
        let found = engine.param_findings();
        let replaced: Vec<_> = found.iter().map(|finding| finding.replaced()).collect();
        let expected = used.map(|used| Some(ReplacedValue::new(period, used)));
        assert_eq!(replaced, Vec::from_iter(expected));
        assert_eq!(quarters(&mut engine, 4.0, 1.0), [true; 8]);
    }
}
