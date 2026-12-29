//! The limits of a slew rate and its time constant on a model built in code (issue #1338). The
//! load gate judges such a model, with no importer before it, so a value that is not finite has
//! the gate's own finding. `tests/slew_rate_limits.rs` has the other paths and says what each does.

use super::common::*;
use oce_diag::DiagCode;

const RAISING: &str = "raisingSlewRate";
const FALLING: &str = "fallingSlewRate";

/// One block of `class` with `params`, its inputs on the boundary.
fn model(class: &str, params: &[(&str, f64)]) -> ModelGraph {
    let inputs: &[ValueType] = if class.ends_with("Ramp") {
        &[ValueType::Real, ValueType::Boolean]
    } else {
        &[ValueType::Real]
    };
    let params = params
        .iter()
        .map(|&(name, value)| rp(name, value))
        .collect();
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(class, inputs, &[ValueType::Real], params);
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

/// The codes of the refusal, or none if the model loads.
fn refusal(class: &str, params: &[(&str, f64)]) -> Vec<DiagCode> {
    match Engine::new().build_model_in_memory(model(class, params), None) {
        Ok(_) => Vec::new(),
        Err(OcError::Validate { source, .. }) => {
            source.diagnostics.iter().map(|d| d.code).collect()
        }
        Err(other) => panic!("the load gate judges the model: {other:?}"),
    }
}

#[test]
fn a_model_built_in_code_is_refused_for_each_value_outside_its_limit() {
    let valid = [(RAISING, 1.0), (FALLING, -1.0), ("Td", 1.0)];
    for class in ["CDL.Reals.LimitSlewRate", "CDL.Reals.Ramp"] {
        for (at, limit, outside) in [
            (0, 1e-37, [1e-37_f64.next_down(), 0.0, -0.0, -1.0]),
            (1, -1e-37, [(-1e-37_f64).next_up(), -0.0, 0.0, 1.0]),
            (2, 1e-15, [1e-15_f64.next_down(), 0.0, -0.0, -1.0]),
        ] {
            let with = |value: f64| {
                let mut params = valid;
                params[at].1 = value;
                refusal(class, &params)
            };
            let name = valid[at].0;
            assert_eq!(with(limit), [], "{class}: {name} = {limit:e}");
            for value in outside {
                assert_eq!(
                    with(value),
                    [DiagCode::ParameterOutOfRange],
                    "{class}: {name} = {value:e}"
                );
            }
            for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert_eq!(
                    with(value),
                    [DiagCode::NonFiniteParameter],
                    "{class}: {name} = {value}"
                );
            }
        }
    }
}

#[test]
fn a_time_constant_left_out_of_a_model_built_in_code_is_judged_by_its_computed_value() {
    let class = "CDL.Reals.LimitSlewRate";
    let smallest = 1e-16_f64;
    assert_eq!(refusal(class, &[(RAISING, smallest)]), []);
    for (raising, code) in [
        (smallest.next_down(), DiagCode::ParameterOutOfRange),
        (1e-37, DiagCode::ParameterOutOfRange),
        (1e308, DiagCode::NonFiniteParameter),
        (f64::MAX, DiagCode::NonFiniteParameter),
    ] {
        assert_eq!(refusal(class, &[(RAISING, raising)]), [code], "{raising:e}");
        assert_eq!(refusal(class, &[(RAISING, raising), ("Td", 1.0)]), []);
    }
}
