//! Limits beside the class rules, and values that a block works out for itself, judged through
//! rows that exist only here, and what holds for every value that a class works out.

use std::sync::Arc;

use oce_blocks::{
    PARAM_LIMITS, ParamLimits, ParamRule, catalog, class_parameters, derived_parameter_value,
};
use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES, ReplacedValue};
use oce_model::{BlockId, BlockInstance, ModelGraph, ParamTable, Value, ValueType};

use super::check_block;
use crate::findings::Findings;
use crate::tests::common::shown;
use crate::{validate, validate_changed_parameters, validate_model_parameters};

const PULSE: &str = "CDL.Logical.VariablePulse";

/// One `VariablePulse` whose `minTruFalHol` is judged when it is left out, and one
/// `LimitSlewRate` with a single limit beside its class rules.
const LIMITS: &[ParamLimits] = &[
    ParamLimits::new(PULSE, &[], &["minTruFalHol"]),
    ParamLimits::new(
        "CDL.Reals.LimitSlewRate",
        &[ParamRule::RealGreaterOrEqual {
            name: "raisingSlewRate",
            min: 1e-37,
        }],
        &["Td"],
    ),
];

fn findings(class: &str, values: &[(&str, f64)], limits: &[ParamLimits]) -> Vec<Diagnostic> {
    let block = BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable {
            values: values
                .iter()
                .map(|(name, value)| (Arc::from(*name), Value::Real(*value)))
                .collect(),
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:block")),
    };
    let mut found = Findings::default();
    check_block(&block, limits, &mut found);
    assert!(
        found
            .iter()
            .all(|finding| finding.subject.as_deref() == Some("urn:test:block")),
        "{:?}",
        &*found
    );
    found.to_vec()
}

fn texts(findings: &[Diagnostic]) -> Vec<String> {
    findings
        .iter()
        .map(|finding| format!("{}: {}", finding.severity, finding.message))
        .collect()
}

#[test]
fn a_value_worked_out_is_judged_like_the_same_value_given_and_says_where_it_comes_from() {
    let left_out = findings(PULSE, &[("period", -4.0)], LIMITS);
    let given = findings(PULSE, &[("period", -4.0), ("minTruFalHol", -0.04)], LIMITS);
    assert_eq!(
        texts(&given),
        [
            "error: parameter `minTruFalHol` on block `CDL.Logical.VariablePulse` must be >= \
             1e-37; got -0.04",
            "warning: parameters `period` and `minTruFalHol` on block \
             `CDL.Logical.VariablePulse` should satisfy period >= 2*minTruFalHol; got -4 < -0.08; \
             the block would run on `period` = 2.02e-37 instead",
        ]
    );
    // Judged alike, whatever the rule kind, with the same severity and code.
    assert_eq!(left_out.len(), given.len());
    for (left_out, given) in left_out.iter().zip(&given) {
        assert_eq!(
            (left_out.severity, left_out.code, left_out.replaced()),
            (given.severity, given.code, given.replaced())
        );
        assert_eq!(
            left_out.message,
            format!(
                "{}; `minTruFalHol` is left out, so it is `0.01 * period` with `period` = -4",
                given.message
            )
        );
    }
    // The note takes nothing of a finding away.
    let replaced = ReplacedValue::new(-4.0, 1e-37 * 2.02);
    assert_eq!(left_out[1].replaced(), Some(replaced));
    // A value inside the rules raises nothing, given or worked out.
    assert_eq!(findings(PULSE, &[("period", 4.0)], LIMITS), []);
}

#[test]
fn a_finding_about_given_values_carries_no_note() {
    // `deltaU` is a class rule's finding here; the worked-out hold is inside its limits.
    let found = findings(PULSE, &[("period", 4.0), ("deltaU", 0.0)], LIMITS);
    assert_eq!(
        found,
        findings(PULSE, &[("period", 4.0), ("deltaU", 0.0)], &[])
    );
    assert_eq!(found.len(), 1);
}

#[test]
fn a_limit_is_judged_beside_the_class_rules_and_one_wrong_value_is_one_finding() {
    let class = "CDL.Reals.LimitSlewRate";
    assert_eq!(findings(class, &[("raisingSlewRate", 0.0)], &[]), []);
    assert_eq!(
        texts(&findings(class, &[("raisingSlewRate", 0.0)], LIMITS)),
        [
            "error: parameter `raisingSlewRate` on block `CDL.Reals.LimitSlewRate` must be >= \
             1e-37; got 0",
        ]
    );
    assert_eq!(
        texts(&findings(
            class,
            &[("raisingSlewRate", 0.0), ("Td", 1.0)],
            LIMITS
        )),
        [
            "error: parameter `raisingSlewRate` on block `CDL.Reals.LimitSlewRate` must be >= \
          1e-37; got 0"
        ]
    );
    assert_eq!(findings(class, &[("raisingSlewRate", 1.0)], LIMITS), []);
}

#[test]
fn a_required_parameter_left_out_is_one_finding_and_no_worked_out_one() {
    assert_eq!(
        texts(&findings(PULSE, &[], LIMITS)),
        ["error: block `CDL.Logical.VariablePulse` is missing required parameter `period`"]
    );
}

/// A class without a row has none of its worked-out values judged, here `Ramp` with a `Td` of
/// `1e-16`. The class rule that refuses the same `Td` where it is given is no row's.
#[test]
fn a_class_without_a_row_has_no_worked_out_value_judged() {
    let class = "CDL.Reals.Ramp";
    let left_out = [("raisingSlewRate", 1e-13)];
    assert_eq!(findings(class, &left_out, &[]), []);
    assert_eq!(findings(class, &left_out, PARAM_LIMITS).len(), 1);
    let given = [("raisingSlewRate", 1e-13), ("Td", 1e-16)];
    assert_eq!(findings(class, &given, &[]).len(), 1);
    assert_eq!(findings(class, &given, PARAM_LIMITS).len(), 1);
}

/// A block of `class` that gives `operand` and, if there is one, `parameter`.
fn with_operand(
    class: &str,
    operand: (&str, Value),
    parameter: Option<(&str, f64)>,
) -> BlockInstance {
    let mut values = vec![(Arc::from(operand.0), operand.1)];
    values.extend(parameter.map(|(name, value)| (Arc::from(name), Value::Real(value))));
    // `Stage` requires this one beside its operand.
    if class == "CDL.Integers.Stage" {
        values.push((Arc::from("holdDuration"), Value::Real(1.0)));
    }
    BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable { values },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:block")),
    }
}

/// The scalar parameters that a class works out from another one, with that one and its type.
fn worked_out() -> Vec<(&'static str, &'static str, &'static str, ValueType)> {
    let mut rows = Vec::new();
    for entry in catalog() {
        let class = entry.class_path;
        for parameter in class_parameters(class).expect("registered") {
            for operand in class_parameters(class).expect("registered") {
                let one = match operand.value_type {
                    ValueType::Integer => Value::Integer(1),
                    _ => Value::Real(1.0),
                };
                let params = ParamTable {
                    values: vec![(Arc::from(operand.name), one)],
                };
                let derived = derived_parameter_value(class, parameter.name, &params);
                if derived.is_some_and(|derived| derived.operand == operand.name) {
                    rows.push((class, parameter.name, operand.name, operand.value_type));
                }
            }
        }
    }
    rows
}

/// A worked-out value that overflows is refused as the same value given by the model is, whatever
/// the class, and a load says nothing about one that does not overflow beyond what the rules say.
#[test]
fn a_worked_out_value_that_overflows_is_refused_in_every_class() {
    let rows = worked_out();
    assert_eq!(rows.len(), 8, "{rows:?}");
    let refused = |block: &BlockInstance, parameter: &str| -> Vec<Diagnostic> {
        let mut found = Findings::default();
        check_block(block, PARAM_LIMITS, &mut found);
        let about = format!("parameter `{parameter}` on block");
        let mut found = found.to_vec();
        found.retain(|finding| {
            finding.code == DiagCode::NonFiniteParameter && finding.message.starts_with(&about)
        });
        found
    };
    let mut overflowed = Vec::new();
    for &(class, parameter, operand, kind) in &rows {
        let operands: Vec<Value> = match kind {
            ValueType::Integer => [1, 2, 1 << 30, i64::MAX].map(Value::Integer).to_vec(),
            _ => [5e-324, 1.0, 1e300, 1e307, 2e307, 1e308, f64::MAX]
                .map(Value::Real)
                .to_vec(),
        };
        for given in operands {
            let label = format!("{class}.{parameter} from {operand} = {given:?}");
            let number = match given {
                Value::Integer(given) => given.to_string(),
                Value::Real(given) => shown(given),
                _ => unreachable!("numbers"),
            };
            let left_out = with_operand(class, (operand, given.clone()), None);
            let derived = derived_parameter_value(class, parameter, &left_out.params);
            let derived = derived.expect("worked out");
            let found = refused(&left_out, parameter);
            if derived.value.is_finite() {
                assert_eq!(found, [], "{label}");
                continue;
            }
            overflowed.push((class, parameter));
            let by_hand = with_operand(class, (operand, given), Some((parameter, derived.value)));
            let by_hand = refused(&by_hand, parameter);
            assert_eq!((found.len(), by_hand.len()), (1, 1), "{label}");
            assert_eq!(found[0].subject, by_hand[0].subject, "{label}");
            assert_eq!(
                found[0].message,
                format!(
                    "{}; `{parameter}` is left out, so it is `{}` with `{operand}` = {number}",
                    by_hand[0].message, derived.formula
                )
            );
            let refusal = validate_changed_parameters(&left_out).expect_err("refused");
            assert!(
                refusal.reads(operand) && refusal.reads(parameter),
                "{label}"
            );
        }
    }
    // The only formula today whose value is larger than its operand.
    overflowed.dedup();
    assert_eq!(overflowed, [("CDL.Reals.LimitSlewRate", "Td")]);
}

/// An error about a worked-out value was read from the parameter it is worked out from, so a host
/// that changed that one is told which change to correct (issue #1370).
#[test]
fn an_error_about_a_worked_out_value_names_what_it_is_worked_out_from() {
    let real = Value::Real;
    let limiter = "CDL.Reals.LimitSlewRate";
    let rates = [
        ("raisingSlewRate", real(1e-20)),
        ("fallingSlewRate", real(-1.0)),
    ];
    assert_eq!(at_fault(limiter, &rates), ["raisingSlewRate"]);
    let rates = [
        ("fallingSlewRate", real(1.0)),
        ("raisingSlewRate", real(1e308)),
    ];
    assert_eq!(
        at_fault(limiter, &rates),
        ["fallingSlewRate", "raisingSlewRate"],
        "two causes"
    );
    // For every class that works a value out, under a limit that no value meets.
    for (class, parameter, operand, kind) in worked_out() {
        let limits: &'static [ParamRule] =
            Box::leak(Box::new([ParamRule::RealLessOrEqualConstant {
                name: parameter,
                max: -1e300,
            }]));
        let judged: &'static [&'static str] = Box::leak(Box::new([parameter]));
        let one = match kind {
            ValueType::Integer => Value::Integer(1),
            _ => Value::Real(1.0),
        };
        let block = with_operand(class, (operand, one), None);
        let mut found = Findings::default();
        check_block(
            &block,
            &[ParamLimits::new(class, limits, judged)],
            &mut found,
        );
        let at_fault = found.take_at_fault();
        let texts = texts(&found);
        assert_eq!(texts.len(), 1, "{class}.{parameter}: {texts:?}");
        assert!(
            at_fault.reads(operand) && at_fault.reads(parameter),
            "{class}.{parameter}"
        );
    }
}

/// The same where the value is worked out: the class rule refuses the hold of 0, so the stricter
/// limit on it adds nothing. Where only the limit refuses it, the limit is the finding.
#[test]
fn a_limit_on_a_worked_out_value_waits_for_the_class_rule_that_refuses_it() {
    let limits = [ParamLimits::new(
        PULSE,
        &[ParamRule::RealGreaterOrEqual {
            name: "minTruFalHol",
            min: 1e-3,
        }],
        &["minTruFalHol"],
    )];
    let texts = |period: f64| texts(&findings(PULSE, &[("period", period)], &limits));
    let class_rule = "must be >= 1e-37; got 0;";
    let refused = texts(0.0);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains(class_rule), "{refused:?}");
    let refused = texts(0.05);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("must be >= 0.001; got 0.0005;"),
        "{refused:?}"
    );
    assert_eq!(texts(1.0), Vec::<String>::new());
}

/// `judged_when_left_out` names the worked-out values that the rules read. A rule that reads one of
/// them and another parameter left out finds nothing, as where the model gives the first.
#[test]
fn a_rule_does_not_read_a_worked_out_value_that_is_not_judged() {
    const LIMITER: &str = "CDL.Reals.LimitSlewRate";
    const RULES: &[ParamRule] = &[ParamRule::RealLessOrEqual {
        lower: "Td",
        upper: "fallingSlewRate",
    }];
    let limits = |judged| [ParamLimits::new(LIMITER, RULES, judged)];
    let td = limits(&["Td"]);
    let left_out = [("raisingSlewRate", 1.0)];
    let given = [("raisingSlewRate", 1.0), ("Td", 10.0)];
    assert_eq!(findings(LIMITER, &given, &td), []);
    assert_eq!(findings(LIMITER, &left_out, &td), []);
    // With the falling rate given, or judged as well, the rule has both values.
    let falling = [("raisingSlewRate", 1.0), ("fallingSlewRate", -1.0)];
    assert_eq!(findings(LIMITER, &falling, &td).len(), 1);
    let both = limits(&["Td", "fallingSlewRate"]);
    assert_eq!(findings(LIMITER, &left_out, &both).len(), 1);
}

/// A limit waits for the class rule that refuses the same value, and only for that.
#[test]
fn a_limit_waits_only_where_the_same_value_is_refused_already() {
    let limits = [ParamLimits::new(
        "CDL.Reals.PID",
        &[
            ParamRule::RealGreaterOrEqual {
                name: "Ti",
                min: 5.0,
            },
            ParamRule::RealGreaterOrEqual {
                name: "Td",
                min: 5.0,
            },
        ],
        &[],
    )];
    let judged = |ti: f64, td: f64| -> Vec<String> {
        let found = findings("CDL.Reals.PID", &[("Ti", ti), ("Td", td)], &limits);
        texts(&found)
            .iter()
            .map(|text| text.replace(" on block `CDL.Reals.PID`", ""))
            .collect()
    };
    let class_rule = "must be >= 1e-13; got 0";
    assert_eq!(
        judged(0.0, 1.0),
        [
            format!("error: parameter `Ti` {class_rule}"),
            "error: parameter `Td` must be >= 5; got 1".to_owned(),
        ]
    );
    assert_eq!(
        judged(1.0, 9.0),
        ["error: parameter `Ti` must be >= 5; got 1"]
    );
    assert_eq!(judged(9.0, 9.0), Vec::<String>::new());
}

/// The findings of a whole model share the text budget of a load, and past it are refused as a
/// load is, although each of them is a warning. Every block's warning takes the same text, so the
/// number of blocks follows from the budget and the text of one.
#[test]
fn the_findings_of_a_model_share_one_text_budget() {
    // With one left out, a count that stops at the first would look like a count of them all.
    const LEFT_OUT: usize = 3;
    let model = |blocks: usize| {
        assert!(blocks <= 100_000, "a name has five digits");
        let mut model = ModelGraph::default();
        let ids = 0..u32::try_from(blocks).unwrap();
        model.blocks.extend(ids.map(|id| BlockInstance {
            id: BlockId(id),
            class_iri: Arc::from(PULSE),
            inputs: Vec::new(),
            outputs: Vec::new(),
            params: ParamTable {
                values: vec![
                    (Arc::from("period"), Value::Real(4.0)),
                    // Printed with 308 digits.
                    (Arc::from("minTruFalHol"), Value::Real(8e307)),
                ],
            },
            decl_order: id,
            instance_iri: Some(Arc::from(format!("urn:test:block{id:05}"))),
        }));
        model
    };
    let warnings = |blocks| {
        validate_model_parameters(&model(blocks), |_| None)
            .expect("warnings only")
            .warnings
    };
    let one = warnings(1);
    assert_eq!(one.len(), 1);
    let text = one[0].message.len() + one[0].subject.as_deref().unwrap().len();
    let most = MAX_DIAGNOSTIC_TEXT_BYTES / text;
    assert_eq!(warnings(most).len(), most);

    let refused = validate_model_parameters(&model(most + LEFT_OUT), |_| None)
        .expect_err("past the text budget");
    let [error] = refused.diagnostics.as_slice() else {
        panic!("one error, got {}", refused.diagnostics.len());
    };
    assert_eq!(error.code, DiagCode::ResourceLimitExceeded);
    let counted = format!("{LEFT_OUT} more diagnostic(s) are not listed");
    assert!(error.message.starts_with(&counted), "{}", error.message);
}

/// A staged block is judged in place of the model's own.
#[test]
fn a_staged_block_is_judged_in_place_of_the_one_the_model_holds() {
    let block = |id: u32, hold: f64| BlockInstance {
        id: BlockId(id),
        class_iri: Arc::from(PULSE),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable {
            values: vec![
                (Arc::from("period"), Value::Real(4.0)),
                (Arc::from("minTruFalHol"), Value::Real(hold)),
            ],
        },
        decl_order: id,
        instance_iri: Some(Arc::from(format!("urn:test:block{id}"))),
    };
    let mut model = ModelGraph::default();
    model
        .blocks
        .extend([block(0, 40.0), block(1, 1.0), block(2, 40.0)]);
    let subjects = |staged: &dyn Fn(&BlockInstance) -> Option<BlockInstance>| -> Vec<String> {
        validate_model_parameters(&model, staged)
            .expect("warnings only")
            .warnings
            .iter()
            .map(|found| found.subject.as_deref().unwrap_or_default().to_owned())
            .collect()
    };
    assert_eq!(subjects(&|_| None), ["urn:test:block0", "urn:test:block2"]);
    assert_eq!(
        subjects(&|held| (held.id.0 < 2)
            .then(|| block(held.id.0, 41.0 - 40.0 * f64::from(1 - held.id.0)))),
        ["urn:test:block1", "urn:test:block2"]
    );
}

/// The check of one changed block, of a whole model and of a model with a pending edit all give the
/// refusal of a load for a limit beside the class rules.
#[test]
fn every_check_of_parameters_refuses_a_value_outside_a_limit_as_a_load_does() {
    for class in ["Greater", "GreaterThreshold", "Less", "LessThreshold"] {
        let model = |h: f64| {
            let mut model = ModelGraph::default();
            model.blocks.push(BlockInstance {
                id: BlockId(0),
                class_iri: Arc::from(format!("CDL.Reals.{class}")),
                inputs: Vec::new(),
                outputs: Vec::new(),
                params: ParamTable {
                    values: vec![(Arc::from("h"), Value::Real(h))],
                },
                decl_order: 0,
                instance_iri: Some(Arc::from("urn:test:block")),
            });
            model
        };
        let (negative, sound) = (model(-0.5), model(0.5));
        // The model has no ports, which only the load refuses.
        let mut of_a_load = validate(&negative).expect_err("refused").diagnostics;
        of_a_load.retain(|found| found.code == DiagCode::ParameterOutOfRange);
        assert_eq!(of_a_load.len(), 1, "{class}");

        let changed = validate_changed_parameters(&negative.blocks[0]).expect_err("refused");
        assert!(changed.reads("h"));
        assert_eq!(changed.into_error().diagnostics, of_a_load);
        let held = validate_model_parameters(&negative, |_| None).expect_err("refused");
        assert_eq!(held.diagnostics, of_a_load);
        let edit = |_: &BlockInstance| Some(negative.blocks[0].clone());
        let staged = validate_model_parameters(&sound, edit).expect_err("refused");
        assert_eq!(staged.diagnostics, of_a_load);

        let repair = |_: &BlockInstance| Some(sound.blocks[0].clone());
        assert_eq!(
            validate_model_parameters(&negative, repair)
                .expect("sound")
                .warnings,
            []
        );
    }
}

/// The parameters of `values` that an error was read from, as
/// [`crate::validate_changed_parameters`] tells it.
fn at_fault<'a>(class: &str, values: &[(&'a str, Value)]) -> Vec<&'a str> {
    let block = BlockInstance {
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
    };
    let refused = validate_changed_parameters(&block).expect_err("an error");
    let read = values.iter().map(|(name, _)| *name);
    let read = read.filter(|name| refused.reads(name)).collect();
    let same = crate::validate_instance_parameters(&block).expect_err("the same answer");
    assert_eq!(refused.into_error().diagnostics, same.diagnostics);
    read
}

#[test]
fn a_refusal_tells_which_parameters_its_errors_were_read_from() {
    let real = Value::Real;
    let limiter = "CDL.Reals.Limiter";
    assert_eq!(
        at_fault(limiter, &[("uMin", real(3.0)), ("uMax", real(1.0))]),
        ["uMin", "uMax"],
        "a rule that compares two"
    );
    assert_eq!(
        at_fault(limiter, &[("uMin", real(3.0)), ("uMax", real(f64::NAN))]),
        ["uMax"],
        "a value that is not finite is judged first and alone"
    );
    let pid = [
        ("k", real(0.0)),
        ("Ti", real(1.0)),
        ("Td", real(0.0)),
        ("yMax", real(2.0)),
    ];
    assert_eq!(at_fault("CDL.Reals.PID", &pid), ["k", "Td"], "two rules");
    let two = [("raisingSlewRate", real(1.0)), ("Td", real(0.0))];
    assert_eq!(
        at_fault("CDL.Reals.LimitSlewRate", &two),
        ["Td"],
        "a limit of one parameter says nothing of the others"
    );
    let sum = [
        ("nin", Value::Integer(2)),
        ("k_1", real(2.0)),
        ("k_2", Value::Integer(1)),
    ];
    assert_eq!(
        at_fault("CDL.Integers.MultiSum", &sum),
        ["k_1"],
        "the kind of one element says nothing of the others or of the length"
    );
}

/// An error about a table was read from the cells it names and from what they are compared with,
/// not from the whole table.
#[test]
fn an_error_about_a_table_was_read_from_the_cells_it_names() {
    let table = |cells: [f64; 6], scale: f64, period: f64| {
        let names = [
            "table_1_1",
            "table_1_2",
            "table_2_1",
            "table_2_2",
            "table_3_1",
            "table_3_2",
        ];
        let mut values: Vec<_> = names.into_iter().zip(cells.map(Value::Real)).collect();
        values.push(("timeScale", Value::Real(scale)));
        values.push(("period", Value::Real(period)));
        values
    };
    let class = "CDL.Integers.Sources.TimeTable";
    let read = |cells, scale, period| at_fault(class, &table(cells, scale, period));
    assert_eq!(
        read([0.0, 1.0, 5.0, 1.0, 4.0, 1.0], 1.0, 9.0),
        ["table_2_1", "table_3_1", "timeScale"],
        "times that fall"
    );
    assert_eq!(
        read([0.0, 1.0, 1.0, 1.5, 2.0, 1.0], 1.0, 9.0),
        ["table_2_2"],
        "a level that is no Integer"
    );
    assert_eq!(
        read([0.5, 1.0, 1.0, 1.0, 2.0, 1.0], 1.0, 9.0),
        ["table_1_1"],
        "a start after 0"
    );
    assert_eq!(
        read([0.0, 1.0, 1.0, 1.0, 2.0, 1.0], 6.0, 9.0),
        ["table_3_1", "timeScale", "period"],
        "an end after the period"
    );
    let mut flat = table([0.0, 1.0, 0.0, 1.0, 0.0, 1.0], 1.0, 9.0);
    flat.pop();
    assert_eq!(
        at_fault("CDL.Reals.Sources.TimeTable", &flat),
        ["table_1_1", "table_3_1", "timeScale"],
        "a periodic table that spans no time"
    );
}
