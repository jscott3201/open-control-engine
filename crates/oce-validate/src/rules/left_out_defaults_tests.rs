//! A rule that compares two parameters, where the model leaves one of them out and the block runs
//! on its literal default (issue #1369).

use std::sync::Arc;

use oce_blocks::{
    DefaultLiteral, DefaultSource, PARAM_LIMITS, ParamLimits, ParamRule, catalog, class_parameters,
    compared_defaults, parameter_kind_fault,
};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockId, BlockInstance, ParamTable, Value, ValueType};

use super::super::params::check_rule;
use super::check_block;
use crate::findings::Findings;

const PID: &str = "CDL.Reals.PID";
const PID_CLASSES: [&str; 2] = [PID, "CDL.Reals.PIDWithReset"];

fn block(class: &str, values: &[(&str, Value)]) -> BlockInstance {
    BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable {
            values: values
                .iter()
                .map(|(name, value)| (Arc::from(*name), value.clone()))
                .collect(),
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:block")),
    }
}

fn findings(class: &str, values: &[(&str, Value)], limits: &[ParamLimits]) -> Vec<Diagnostic> {
    let mut found = Findings::default();
    check_block(&block(class, values), limits, &mut found);
    found.to_vec()
}

/// The findings of one controller that gives `values`, as `severity: message`.
fn texts(class: &str, values: &[(&str, f64)]) -> Vec<String> {
    let values: Vec<_> = values
        .iter()
        .map(|&(name, v)| (name, Value::Real(v)))
        .collect();
    findings(class, &values, PARAM_LIMITS)
        .iter()
        .map(|finding| format!("{}: {}", finding.severity, finding.message))
        .collect()
}

#[test]
fn a_controller_limit_is_compared_with_the_default_of_the_other_one() {
    for class in PID_CLASSES {
        let refused = |lower: f64, upper: f64| {
            format!(
                "error: parameters `yMin` and `yMax` on block `{class}` must satisfy yMin <= yMax; \
                 got {lower} > {upper}"
            )
        };
        assert_eq!(
            texts(class, &[("yMin", 5.0)]),
            [refused(5.0, 1.0) + "; `yMax` is left out, so it has its default of 1"]
        );
        assert_eq!(
            texts(class, &[("yMax", -1.0)]),
            [refused(0.0, -1.0) + "; `yMin` is left out, so it has its default of 0"]
        );
        assert_eq!(
            texts(class, &[("yMin", 5.0), ("yMax", -1.0)]),
            [refused(5.0, -1.0)]
        );
        let above = 1.0_f64.next_up();
        assert_eq!(texts(class, &[("yMin", above)]).len(), 1);
        assert_eq!(texts(class, &[("yMax", (0.0_f64).next_down())]).len(), 1);
        // Inside the default of the other one, and with that one given.
        for inside in [
            &[][..],
            &[("yMin", 1.0_f64.next_down())],
            &[("yMin", -5.0)],
            &[("yMax", 0.0_f64.next_up())],
            &[("yMax", 100.0)],
            &[("yMin", 5.0), ("yMax", 6.0)],
            &[("yMin", -6.0), ("yMax", -5.0)],
            &[("k", 2.0)],
        ] {
            assert_eq!(texts(class, inside), Vec::<String>::new(), "{inside:?}");
        }
    }
}

/// The verdict on equal limits is the one that two given limits get, whatever that is.
#[test]
fn a_controller_limit_equal_to_the_default_of_the_other_one_is_judged_as_two_equal_ones() {
    for class in PID_CLASSES {
        let both = |at: f64| texts(class, &[("yMin", at), ("yMax", at)]);
        for zero in [0.0, -0.0] {
            assert_eq!(
                texts(class, &[("yMax", zero)]),
                [both(zero)[0].clone() + "; `yMin` is left out, so it has its default of 0"]
            );
        }
        assert_eq!(
            texts(class, &[("yMin", 1.0)]),
            [both(1.0)[0].clone() + "; `yMax` is left out, so it has its default of 1"]
        );
        assert_eq!(both(1.0).len(), 1);
        assert!(both(1.0)[0].starts_with("warning: "));
    }
}

/// An Integer is a Real of the same value, given beside a default as well.
#[test]
fn an_integer_limit_is_compared_with_a_default_too() {
    let refused = findings(PID, &[("yMin", Value::Integer(5))], PARAM_LIMITS);
    assert_eq!(refused.len(), 1);
    assert!(refused[0].message.contains("got 5 > 1; `yMax` is left out"));
    assert_eq!(
        findings(PID, &[("yMin", Value::Integer(-5))], PARAM_LIMITS),
        []
    );
}

/// A value that is refused already gives one finding, with nothing about a default.
#[test]
fn a_value_that_is_refused_already_is_not_compared_with_a_default() {
    let boolean = findings(PID, &[("yMin", Value::Boolean(true))], PARAM_LIMITS);
    let codes: Vec<_> = boolean.iter().map(|found| found.code).collect();
    assert_eq!(codes, [DiagCode::ParameterKindMismatch]);
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let codes: Vec<_> = findings(PID, &[("yMin", Value::Real(value))], PARAM_LIMITS)
            .iter()
            .map(|found| found.code)
            .collect();
        assert_eq!(codes, [DiagCode::NonFiniteParameter], "{value}");
    }
    // `nin * nout` with a default of 1 is past its limit only where the other one is past its own.
    let widest = 1 << 20;
    for kind in ["Real", "Integer", "Boolean"] {
        let class = format!("CDL.Routing.{kind}VectorReplicator");
        for name in ["nin", "nout"] {
            let given = |width: i64| {
                let found = findings(&class, &[(name, Value::Integer(width))], PARAM_LIMITS);
                found
                    .into_iter()
                    .map(|found| found.message)
                    .collect::<Vec<_>>()
            };
            assert_eq!(given(widest), Vec::<String>::new());
            assert_eq!(
                given(widest + 1),
                [format!(
                    "parameter `{name}` on block `{class}` must be <= 1048576; got 1048577"
                )]
            );
        }
    }
}

/// The refusal of a change names the parameter that was changed, and only that one.
#[test]
fn a_refusal_against_a_default_was_read_from_the_value_beside_it() {
    let given = [("k", Value::Real(2.0)), ("yMin", Value::Real(5.0))];
    let refused = crate::validate_changed_parameters(&block(PID, &given)).expect_err("refused");
    assert!(refused.reads("yMin") && !refused.reads("k"));
}

/// A limit beside the class rules reads a default as a class rule does, together with a value that
/// the block works out, and still waits where the class refuses a value.
#[test]
fn a_limit_beside_the_class_rules_reads_defaults_and_worked_out_values_together() {
    const RULES: &[ParamRule] = &[ParamRule::RealLessOrEqual {
        lower: "y_reset",
        upper: "yMax",
    }];
    const CLASS: &str = "CDL.Reals.PIDWithReset";
    let judged = [ParamLimits::new(CLASS, RULES, &["y_reset"])];
    let messages = |values: &[(&str, f64)], limits: &[ParamLimits]| -> Vec<String> {
        let values: Vec<_> = values
            .iter()
            .map(|&(name, v)| (name, Value::Real(v)))
            .collect();
        let found = findings(CLASS, &values, limits);
        found.into_iter().map(|found| found.message).collect()
    };
    assert_eq!(
        messages(&[("xi_start", 5.0)], &judged),
        [
            "parameters `y_reset` and `yMax` on block `CDL.Reals.PIDWithReset` must satisfy \
             y_reset <= yMax; got 5 > 1; `y_reset` is left out, so it is `xi_start` with \
             `xi_start` = 5; `yMax` is left out, so it has its default of 1"
        ]
    );
    assert_eq!(
        messages(&[("xi_start", 0.5)], &judged),
        Vec::<String>::new()
    );
    assert_eq!(messages(&[], &judged), Vec::<String>::new());
    // Not judged when it is left out, `y_reset` is read by no rule, whatever `yMax` is.
    let not_judged = [ParamLimits::new(CLASS, RULES, &[])];
    assert_eq!(
        messages(&[("xi_start", 5.0)], &not_judged),
        Vec::<String>::new()
    );
    assert_eq!(messages(&[("y_reset", 5.0)], &not_judged).len(), 1);
    // The class refuses `yMax` of -1 against `yMin`, so the limit on it adds nothing.
    let refused = messages(&[("y_reset", 5.0), ("yMax", -1.0)], &not_judged);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("yMin <= yMax"), "{refused:?}");
}

fn value_of(default: DefaultLiteral) -> Option<Value> {
    match default {
        DefaultLiteral::Real(value) => Some(Value::Real(value)),
        DefaultLiteral::Integer(value) => Some(Value::Integer(value)),
        DefaultLiteral::Boolean(value) => Some(Value::Boolean(value)),
        DefaultLiteral::Str(_) | DefaultLiteral::EnumMember(_) => None,
    }
}

/// What lets a rule about one parameter say nothing about a default, and a rule about two say
/// nothing where both are left out: in every class the literal defaults obey every rule.
#[test]
fn the_literal_defaults_of_every_class_obey_its_rules() {
    let mut judged = 0;
    for entry in catalog() {
        let class = entry.class_path;
        let defaults: Vec<(&str, Value)> = class_parameters(class)
            .expect("registered")
            .iter()
            .filter_map(|parameter| match parameter.default {
                DefaultSource::Literal(literal) => Some((parameter.name, value_of(literal)?)),
                _ => None,
            })
            .filter(|(name, _)| !name.contains('<'))
            .collect();
        let block = block(class, &defaults);
        let beside = PARAM_LIMITS.iter().filter(|row| row.class_path == class);
        let rules = entry
            .param_rules
            .iter()
            .chain(beside.flat_map(|row| row.rules));
        for rule in rules.filter(|rule| !matches!(rule, ParamRule::Required { .. })) {
            if !defaults.iter().any(|(name, _)| rule.names_parameter(name)) {
                continue;
            }
            // A table is required, and its own rule asks for it.
            if matches!(rule, ParamRule::TimeTableMatrix { .. }) {
                continue;
            }
            let mut found = Findings::default();
            check_rule(&block, *rule, &mut found);
            assert_eq!(found.to_vec(), [], "{class}: {rule:?}");
            judged += 1;
        }
    }
    assert!(judged > 60, "{judged} rules");
}

/// In every class, for every rule that compares a literal default: the findings about a value
/// beside a default that is left out are those that the same two values get when both are given,
/// each with a note that names the default. The one difference is a value that is refused on its
/// own, which gives no second finding.
#[test]
fn a_default_left_out_gets_the_findings_of_the_same_value_given() {
    let mut compared = Vec::new();
    let mut found = [0, 0];
    for entry in catalog() {
        let class = entry.class_path;
        let parameters = class_parameters(class).expect("registered");
        for rule in entry.param_rules {
            let defaults: Vec<_> =
                compared_defaults(class, *rule, &ParamTable::default()).collect();
            for (left_out, default) in &defaults {
                let other = parameters
                    .iter()
                    .find(|other| other.name != *left_out && rule.names_parameter(other.name))
                    .expect("two parameters");
                compared.push(format!("{class}.{left_out}"));
                let grid: Vec<Value> = match other.value_type {
                    ValueType::Integer => [-1, 0, 1, 2, 1 << 20, (1 << 20) + 1, i64::MAX]
                        .map(Value::Integer)
                        .to_vec(),
                    _ => [
                        -1e300, -1.0, -5e-324, -0.0, 0.0, 5e-324, 0.5, 1.0, 1.5, 1e300,
                    ]
                    .map(Value::Real)
                    .to_vec(),
                };
                for value in grid {
                    assert!(parameter_kind_fault(class, other.name, &value).is_none());
                    let label = format!("{class}.{} = {value:?}", other.name);
                    let alone = findings(class, &[(other.name, value.clone())], PARAM_LIMITS);
                    let given = [(other.name, value), (left_out, default.clone())];
                    let given = findings(class, &given, PARAM_LIMITS);
                    let about = format!("`{left_out}`");
                    let refused_alone = given
                        .iter()
                        .any(|found| found.is_error() && !found.message.contains(&about));
                    let expected: Vec<_> = given
                        .into_iter()
                        .filter(|found| !refused_alone || !found.message.contains(&about))
                        .map(|mut found| {
                            if found.message.contains(&about) {
                                let default = match default {
                                    Value::Real(value) => value.to_string(),
                                    Value::Integer(value) => value.to_string(),
                                    other => panic!("{other:?}"),
                                };
                                found.message += &format!(
                                    "; `{left_out}` is left out, so it has its default of {default}"
                                );
                            }
                            found
                        })
                        .collect();
                    assert_eq!(alone, expected, "{label}");
                    found[0] += alone.iter().filter(|found| found.is_error()).count();
                    found[1] += alone.iter().filter(|found| !found.is_error()).count();
                }
            }
        }
    }
    compared.dedup();
    let class_of = |row: &String| row.rsplit_once('.').map(|(class, _)| class.to_owned());
    let mut classes: Vec<_> = compared.iter().filter_map(class_of).collect();
    classes.dedup();
    assert_eq!(
        classes,
        [
            "CDL.Reals.PID",
            "CDL.Reals.PIDWithReset",
            "CDL.Routing.BooleanVectorReplicator",
            "CDL.Routing.IntegerVectorReplicator",
            "CDL.Routing.RealVectorReplicator",
        ]
    );
    assert!(found[0] > 10 && found[1] > 5, "{found:?}");
}
