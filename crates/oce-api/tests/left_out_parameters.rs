//! What each path into the engine does with two parameters that a rule compares, where a model
//! leaves out one of them or both (issue #1369).
//!
//! The block runs on the default of a parameter that is left out. A `PID` with `yMin = 5` and no
//! `yMax` loaded without a finding and ran with a lower limit of 5 above its upper limit of 1,
//! while the same two values written down were refused.
//!
//! The cases are in `support/left_out_cases.rs`. Here they go through a file and a parameter
//! change, and in `src/tests/left_out_parameter_model_tests.rs` through a model built in code.

use crate::left_out_cases::{Case, Change, Given, Rule, all_rules, scalar_rules};
use crate::parameter_documents::{Param, Shape, document, load, typed, value};

use oce_api::{Diagnostic, Engine, EnumClassId, OcError, ParamRefusalCause, Value};

const BLOCK: &str = "http://example.org#S.blk";

fn written(name: &str, given: Given) -> Param {
    let literal = match given {
        Given::Real(number) => typed(&format!("{number:e}"), "double"),
        Given::Integer(number) => number.to_string(),
        Given::Boolean(truth) => truth.to_string(),
        Given::Extrapolation(member, _) => {
            format!(r#""Buildings.Controls.OBC.CDL.Types.Extrapolation.{member}""#)
        }
        Given::Controller(member, _) => {
            format!(r#""Buildings.Controls.OBC.CDL.Types.SimpleController.{member}""#)
        }
    };
    value(name, &literal)
}

fn held(given: Given) -> Value {
    match given {
        Given::Real(number) => Value::Real(number),
        Given::Integer(number) => Value::Integer(number),
        Given::Boolean(truth) => Value::Boolean(truth),
        Given::Extrapolation(_, ordinal) => Value::Enum {
            class: EnumClassId::EXTRAPOLATION,
            ordinal,
        },
        Given::Controller(_, ordinal) => Value::Enum {
            class: EnumClassId::SIMPLE_CONTROLLER,
            ordinal,
        },
    }
}

/// A file with a block of `class`, its ports as `rule` has them, and `given`.
fn file(rule: &Rule, given: &[(&str, Given)]) -> String {
    let shape = Shape {
        class: &rule.class,
        output: rule.output,
        inputs: &rule.inputs,
    };
    let params: Vec<Param> = given
        .iter()
        .map(|&(name, given)| written(name, given))
        .collect();
    let document = document(&shape, &params, &[]);
    if rule.class != "CDL.Logical.Proof" {
        return document;
    }
    // Its second output, which the document builder has no place for.
    let second = format!(r#"{{ "@id": "{BLOCK}.yLocTru" "#);
    let first = format!(r#""S231:hasOutput": {{ "@id": "{BLOCK}.yLocFal" }}"#);
    assert_eq!(document.matches(&first).count(), 1);
    let outputs = format!(r#""S231:hasOutput": [ {{ "@id": "{BLOCK}.yLocFal" }}, {second}}} ]"#);
    let node = format!(
        r#"    {second}, "@type": "S231:BooleanOutput",
      "S231:isOfDataType": {{ "@id": "S231:Boolean" }} }},
    {{ "@id": "http://example.org#S.out", "@type""#
    );
    let root = r#"    { "@id": "http://example.org#S.out", "@type""#;
    document.replace(&first, &outputs).replace(root, &node)
}

fn sound(case: &Case) -> Vec<(&'static str, Given)> {
    case.given
        .iter()
        .map(|&(name, sound, _)| (name, sound))
        .collect()
}

fn of_the_case(case: &Case) -> Vec<(&'static str, Given)> {
    case.given
        .iter()
        .map(|&(name, _, given)| (name, given))
        .collect()
}

/// The findings of a load of `document`: its errors or, where it loads, its warnings.
fn findings(document: &str) -> Vec<Diagnostic> {
    let mut engine = Engine::new();
    match engine.load_cxf(document.as_bytes()) {
        Ok((report, _)) => report.warnings,
        Err(error) => error.diagnostics().to_vec(),
    }
}

fn codes(findings: &[Diagnostic]) -> Vec<String> {
    let code = |found: &Diagnostic| format!("{} {}", found.severity, found.code);
    findings.iter().map(code).collect()
}

fn label(rule: &Rule, case: &Case) -> String {
    format!("{} with {:?}", rule.class, of_the_case(case))
}

#[test]
fn a_file_is_judged_by_the_values_that_hold_where_a_compared_parameter_is_left_out() {
    let mut judged = 0;
    for rule in &all_rules() {
        for case in &rule.cases {
            let found = findings(&file(rule, &of_the_case(case)));
            let expected = if case.other_ports {
                &["error malformed-document"][..]
            } else {
                &case.load
            };
            assert_eq!(codes(&found), expected, "{}: {found:?}", label(rule, case));
            judged += 1;
        }
    }
    assert_eq!(judged, 4 * 34);
}

/// A change is judged as a load of the final values, and a parameter that is left out has no path
/// to change it by.
#[test]
fn a_change_beside_a_parameter_left_out_gets_the_findings_of_a_load() {
    let (mut refused, mut warned, mut accepted) = (0, 0, 0);
    for rule in &all_rules() {
        for case in &rule.cases {
            let label = label(rule, case);
            let start = load(&file(rule, &sound(case)));
            if case.change == Change::NoEngine {
                assert!(start.is_err(), "{label}");
                continue;
            }
            let mut engine = start.unwrap_or_else(|error| panic!("{label}: {error:?}"));
            engine.halt().expect("halts");
            for name in rule.compares {
                if case.given.iter().any(|(given, ..)| *given == name) {
                    continue;
                }
                let path = format!("{BLOCK}.{name}");
                let change = engine.set_param(&path, Value::Real(0.5));
                assert!(
                    matches!(&change, Err(OcError::UnknownPoint { path: named, .. }) if *named == path),
                    "{label}: {name}: {change:?}"
                );
            }
            let paths: Vec<_> = case
                .given
                .iter()
                .map(|(name, ..)| format!("{BLOCK}.{name}"))
                .collect();
            let changes: Vec<(&str, Value)> = paths
                .iter()
                .zip(of_the_case(case))
                .map(|(path, (_, given))| (path.as_str(), held(given)))
                .collect();
            // A list of one gives the error of `set_param`, and a longer one every cause.
            let change = engine.set_params(&changes);
            if case.change == Change::Reload {
                let reload = match &change {
                    Err(OcError::ParamStructural { .. }) => true,
                    Err(OcError::ParamsRefused { source, .. }) => source
                        .refusals()
                        .any(|refusal| refusal.cause == ParamRefusalCause::Structural),
                    _ => false,
                };
                assert!(reload, "{label}: {change:?}");
                continue;
            }
            let load = findings(&file(rule, &of_the_case(case)));
            match change {
                Err(error) => {
                    let by_the_rules = match &error {
                        OcError::ParamRange { .. } => true,
                        OcError::ParamsRefused { source, .. } => source
                            .refusals()
                            .all(|refusal| refusal.cause == ParamRefusalCause::Range),
                        _ => false,
                    };
                    assert!(by_the_rules, "{label}: {error:?}");
                    assert_eq!(error.diagnostics(), load, "{label}");
                    for (path, (_, given)) in paths.iter().zip(sound(case)) {
                        let value = engine.get_param(path).expect("a parameter");
                        assert!(value.bit_eq(&held(given)), "{label}: {path}");
                    }
                    refused += 1;
                }
                Ok(report) => {
                    assert_eq!(report.findings, load, "{label}");
                    assert_eq!(engine.param_findings(), load, "{label}");
                    assert_eq!(engine.resume().expect("resumes").warnings, load, "{label}");
                    if load.is_empty() {
                        accepted += 1;
                    } else {
                        warned += 1;
                    }
                }
            }
        }
    }
    assert_eq!((refused, warned, accepted), (23, 10, 29));
}

const CONTROLLERS: [&str; 2] = ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"];

fn controller(class: &str) -> Rule {
    let mut rules = scalar_rules();
    rules.retain(|rule| rule.class == class && rule.compares == ["yMin", "yMax"]);
    rules.remove(0)
}

/// The finding names both values, the one that the model gives and the default it does not show.
#[test]
fn a_refused_controller_limit_says_which_default_it_was_compared_with() {
    for class in CONTROLLERS {
        let rule = controller(class);
        for (name, bad, sound, end) in [
            (
                "yMin",
                5.0,
                0.5,
                "got 5 > 1; `yMax` is left out, so it has its default of 1",
            ),
            (
                "yMax",
                -1.0,
                0.5,
                "got 0 > -1; `yMin` is left out, so it has its default of 0",
            ),
        ] {
            let found = findings(&file(&rule, &[(name, Given::Real(bad))]));
            let text = format!(
                "parameters `yMin` and `yMax` on block `{class}` must satisfy yMin <= yMax; {end}"
            );
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(
                (found[0].message.as_str(), found[0].subject.as_deref()),
                (&*text, Some(BLOCK))
            );

            let mut engine = load(&file(&rule, &[(name, Given::Real(sound))])).expect("loads");
            engine.halt().expect("halts");
            let path = format!("{BLOCK}.{name}");
            let refused = engine
                .set_param(&path, Value::Real(bad))
                .expect_err("refused");
            assert!(matches!(&refused, OcError::ParamRange { path: named, .. } if *named == path));
            assert_eq!(refused.diagnostics(), found);
        }
    }
}

/// A limit equal to the default of the other one is judged as two equal limits that are given.
#[test]
fn a_controller_limit_equal_to_the_default_of_the_other_one_loads_with_the_warning_on_equal_limits()
{
    for class in CONTROLLERS {
        let rule = controller(class);
        for (name, other, at) in [("yMin", "yMax", 1.0), ("yMax", "yMin", 0.0)] {
            let alone = findings(&file(&rule, &[(name, Given::Real(at))]));
            let both = findings(&file(
                &rule,
                &[(name, Given::Real(at)), (other, Given::Real(at))],
            ));
            assert_eq!(
                codes(&both),
                ["warning parameter-out-of-range"],
                "exactly one"
            );
            assert_eq!(codes(&alone), codes(&both));
            let note = format!("; `{other}` is left out, so it has its default of {at}");
            assert_eq!(alone[0].message, both[0].message.clone() + &note);
        }
    }
}
