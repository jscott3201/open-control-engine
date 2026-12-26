//! Limits beside the class rules, and values that a block works out for itself, judged through
//! rows that exist only here: the shipped table is empty.

use std::sync::Arc;

use oce_blocks::{PARAM_LIMITS, ParamLimits, ParamRule};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockId, BlockInstance, ModelGraph, ParamTable, Value};

use super::check_block;
use crate::findings::Findings;
use crate::validate_model_parameters;

const PULSE: &str = "CDL.Logical.VariablePulse";

/// One `VariablePulse` whose `minTruFalHol` is judged when it is left out, and one
/// `LimitSlewRate` with a limit of its own beside its class rules.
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
             0.0000000000000000000000000000000000001; got -0.04",
            "warning: parameters `period` and `minTruFalHol` on block \
             `CDL.Logical.VariablePulse` should satisfy period >= 2*minTruFalHol; got -4 < -0.08",
        ]
    );
    // Judged alike, whatever the rule kind, with the same severity and code.
    assert_eq!(left_out.len(), given.len());
    for (left_out, given) in left_out.iter().zip(&given) {
        assert_eq!(
            (left_out.severity, left_out.code),
            (given.severity, given.code)
        );
        assert_eq!(
            left_out.message,
            format!(
                "{}; `minTruFalHol` is left out, so it is `0.01 * period`",
                given.message
            )
        );
    }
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
fn a_limit_is_judged_beside_the_class_rules_and_each_cause_is_reported() {
    let class = "CDL.Reals.LimitSlewRate";
    assert_eq!(findings(class, &[("raisingSlewRate", 0.0)], &[]), []);
    assert_eq!(
        texts(&findings(class, &[("raisingSlewRate", 0.0)], LIMITS)),
        [
            "error: parameter `Td` on block `CDL.Reals.LimitSlewRate` must be > 0; got 0; `Td` is \
             left out, so it is `raisingSlewRate * 10.0`",
            "error: parameter `raisingSlewRate` on block `CDL.Reals.LimitSlewRate` must be >= \
             0.0000000000000000000000000000000000001; got 0",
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
          0.0000000000000000000000000000000000001; got 0"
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

/// The shipped table is empty, so a value that a block works out is not judged yet: these load
/// today, and each issue that adds a row changes that with a migration note of its own.
#[test]
fn the_shipped_table_judges_no_worked_out_value_yet() {
    assert!(PARAM_LIMITS.is_empty());
    for (class, name, value) in [
        (PULSE, "period", 0.0),
        (PULSE, "period", -4.0),
        ("CDL.Reals.LimitSlewRate", "raisingSlewRate", 0.0),
        ("CDL.Reals.Ramp", "raisingSlewRate", 1e-13),
    ] {
        assert_eq!(
            findings(class, &[(name, value)], PARAM_LIMITS),
            [],
            "{class}"
        );
    }
}

/// The findings of a whole model share the text budget of a load, and past it are refused as a
/// load is, although each of them is a warning.
#[test]
fn the_findings_of_a_model_share_one_text_budget() {
    let model = |blocks: u32| {
        let mut model = ModelGraph::default();
        model.blocks.extend((0..blocks).map(|id| BlockInstance {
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
            instance_iri: Some(Arc::from(format!("urn:test:block{id}"))),
        }));
        model
    };
    let warnings = validate_model_parameters(&model(100), |_| None).expect("warnings only");
    assert_eq!(warnings.len(), 100);
    let refused = validate_model_parameters(&model(20_000), |_| None).expect_err("past 8 MiB");
    let codes: Vec<_> = refused.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [DiagCode::ResourceLimitExceeded]);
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
    let refused = crate::validate_changed_parameters(&block).expect_err("an error");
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
