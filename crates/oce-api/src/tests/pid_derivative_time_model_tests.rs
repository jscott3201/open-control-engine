//! A `PID` or `PIDWithReset` with a derivative time `Td/Nd` below the minimum that its source declares, in
//! a model built in code (issue #1401). The load gate judges such a model, with no importer before it.
//! `tests/pid_derivative_time.rs` has the other paths and says what each does.

use super::common::*;
use oce_diag::DiagCode;

const CLASSES: [&str; 2] = ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"];

/// One controller with the member `ordinal` of `SimpleController`, or without one, and `params`.
fn model(class: &str, ordinal: Option<u32>, params: &[(&str, Value)]) -> ModelGraph {
    let mut inputs = vec![ValueType::Real, ValueType::Real];
    if class == "CDL.Reals.PIDWithReset" {
        inputs.push(ValueType::Boolean);
    }
    let mode = ordinal.map(|ordinal| {
        let class = oce_model::EnumClassId::SIMPLE_CONTROLLER;
        (Arc::from("controllerType"), Value::Enum { class, ordinal })
    });
    let params = params
        .iter()
        .map(|(name, value)| (Arc::from(*name), value.clone()))
        .chain(mode)
        .collect();
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(class, &inputs, &[ValueType::Real], params);
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

/// The code and the text of each finding of the refusal; none if the model loads without a finding.
fn findings(model: ModelGraph) -> Vec<(DiagCode, String)> {
    let mut engine = Engine::new();
    match engine.build_model_in_memory(model, None) {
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
fn a_model_below_the_smallest_derivative_time_is_refused_in_the_modes_with_a_derivative_part() {
    let real = |name, number| (name, Value::Real(number));
    let below = 1e-12_f64.next_down();
    let above = 1e12_f64.next_up();
    for class in CLASSES {
        for (params, got) in [
            (vec![real("Td", 1e-12)], None),
            (vec![real("Nd", 1e12)], None),
            (vec![real("Td", 1e-13), real("Nd", 1.0)], None),
            (
                vec![real("Td", below)],
                Some("9.999999999999998e-13/10.0 = 9.999999999999998e-14"),
            ),
            (
                vec![real("Nd", above)],
                Some("0.1/1000000000000.0001 = 9.999999999999999e-14"),
            ),
            (
                vec![real("Nd", 1e300), real("Td", 1.0)],
                Some("1.0/1e300 = 1e-300"),
            ),
        ] {
            // P, PI, PD and PID, and the default, which is PI.
            for (mode, derivative) in [
                (Some(1), false),
                (Some(2), false),
                (Some(3), true),
                (Some(4), true),
                (None, false),
            ] {
                let found = findings(model(class, mode, &params));
                let label = format!("{class} {mode:?} {params:?}: {found:?}");
                let Some(got) = got.filter(|_| derivative) else {
                    assert_eq!(found, [], "{label}");
                    continue;
                };
                assert_eq!(found.len(), 1, "{label}");
                assert_eq!(found[0].0, DiagCode::ParameterOutOfRange, "{label}");
                let text = format!(
                    "parameters `Td` and `Nd` on block `{class}` must satisfy Td/Nd >= 1e-13 where \
                     `controllerType` is PD or PID; got {got}; choose P or PI"
                );
                assert!(found[0].1.starts_with(&text), "{label}");
            }
        }
    }
}

/// A wrong `Td` or `Nd` has its own finding and no other, on whichever side the quotient lies.
#[test]
fn a_model_with_one_wrong_operand_has_one_finding() {
    for class in CLASSES {
        for (wrong, other) in [("Td", "Nd"), ("Nd", "Td")] {
            for (value, code) in [
                (Value::Real(1e-14), DiagCode::ParameterOutOfRange),
                (Value::Real(0.0), DiagCode::ParameterOutOfRange),
                (Value::Real(-1.0), DiagCode::ParameterOutOfRange),
                (Value::Real(f64::NAN), DiagCode::NonFiniteParameter),
                (Value::Real(f64::INFINITY), DiagCode::NonFiniteParameter),
                (Value::Boolean(true), DiagCode::ParameterOutOfRange),
            ] {
                for beside in [1e-13, 1.0, 1e300] {
                    let params = [(wrong, value.clone()), (other, Value::Real(beside))];
                    let found = findings(model(class, Some(4), &params));
                    let codes: Vec<_> = found.iter().map(|each| each.0).collect();
                    assert!(!found[0].1.contains("Td/Nd"), "{found:?}");
                    assert_eq!(codes, [code], "{class} {params:?}: {found:?}");
                }
            }
        }
    }
}
