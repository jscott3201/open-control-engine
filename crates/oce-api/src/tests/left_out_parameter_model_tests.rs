//! Two parameters that a rule compares, one or both left out of a model built in code (issue
//! #1369). The load gate judges such a model, with no importer before it.
//! `tests/left_out_parameters.rs` has the same cases on the other paths.

#[path = "../../tests/support/left_out_cases.rs"]
mod left_out_cases;

use super::common::*;
use left_out_cases::{Change, Given, Rule, all_rules};

fn port(kind: &str) -> ValueType {
    match kind {
        "Real" => ValueType::Real,
        "Integer" => ValueType::Integer,
        "Boolean" => ValueType::Boolean,
        other => panic!("{other}"),
    }
}

/// The member of `class` with `ordinal`, which is `member`.
fn enumeration(class: oce_model::EnumClassId, member: &str, ordinal: u32) -> Value {
    let members = oce_model::enum_descriptor(class).expect("a class").members;
    assert_eq!(members[ordinal as usize - 1], member);
    Value::Enum { class, ordinal }
}

/// One block of the class of `rule` with `given`, its inputs on the boundary.
fn model(rule: &Rule, given: &[(&str, Given)]) -> ModelGraph {
    let inputs: Vec<_> = rule.inputs.iter().map(|(_, kind)| port(kind)).collect();
    let mut outputs = vec![port(rule.output.1)];
    if rule.class == "CDL.Logical.Proof" {
        outputs.push(ValueType::Boolean);
    }
    let params = given.iter().map(|&(name, given)| {
        let value = match given {
            Given::Real(number) => Value::Real(number),
            Given::Integer(number) => Value::Integer(number),
            Given::Boolean(truth) => Value::Boolean(truth),
            Given::Extrapolation(member, ordinal) => {
                enumeration(oce_model::EnumClassId::EXTRAPOLATION, member, ordinal)
            }
            Given::Controller(member, ordinal) => {
                enumeration(oce_model::EnumClassId::SIMPLE_CONTROLLER, member, ordinal)
            }
        };
        (Arc::from(name), value)
    });
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(&rule.class, &inputs, &outputs, params.collect());
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model
}

/// The findings of the load gate: its errors or, where the model loads, its warnings.
fn findings(model: ModelGraph) -> Vec<String> {
    let mut engine = Engine::new();
    let found = match engine.build_model_in_memory(model, None) {
        Ok(()) => engine.param_findings(),
        Err(OcError::Validate { source, .. }) => source.diagnostics,
        Err(other) => panic!("the load gate judges the model: {other:?}"),
    };
    let code = |found: &crate::Diagnostic| format!("{} {}", found.severity, found.code);
    found.iter().map(code).collect()
}

#[test]
fn a_model_built_in_code_is_judged_by_the_values_that_hold() {
    let mut judged = 0;
    for rule in &all_rules() {
        for case in &rule.cases {
            let values = |of_the_case: bool| -> Vec<(&str, Given)> {
                let given = case.given.iter();
                given
                    .map(|&(name, sound, given)| (name, if of_the_case { given } else { sound }))
                    .collect()
            };
            let label = format!("{} {:?} with {:?}", rule.class, rule.compares, values(true));
            // The gate says beside the rule that the ports do not fit the widths.
            let ports = case.other_ports.then_some("error malformed-document");
            let expected: Vec<_> = ports.into_iter().chain(case.load.iter().copied()).collect();
            assert_eq!(findings(model(rule, &values(true))), expected, "{label}");
            let start = findings(model(rule, &values(false)));
            if case.change == Change::NoEngine {
                assert!(start[0].starts_with("error"), "{label}: {start:?}");
            } else {
                assert_eq!(start, Vec::<String>::new(), "{label}");
            }
            judged += 1;
        }
    }
    assert_eq!(judged, 4 * 34);
}
