//! The `stage-zero-hold` warning (issue #879) at the validator: which bound values of
//! `holdDuration` warn, at every stage count, once per instance in the pinned order, beside the
//! other warnings, through both entry points, and within the diagnostic list's budget.

use std::sync::Arc;

use crate::findings::Findings;
use oce_diag::{DiagCode, Diagnostic, Severity};
use oce_model::{
    BlockId, BlockInstance, Connector, ConnectorId, Dir, ModelGraph, ParamTable, Value, ValueType,
};

use super::{check_stage_zero_hold, holds_zero};
use crate::{validate, validate_block_parameters};

const STAGE: &str = "CDL.Integers.Stage";

/// The warning's text, spelled out so that a change to it is a reviewed change.
const MESSAGE: &str = "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for \
     good and stop following `u`, as in the source `Stage.mo`: at `pre_y_start` if `u` starts \
     outside [-h, h], at the top stage `n`, or at 0 after `u < 0`; set a hold longer than zero, \
     such as one frame period, to re-arm the block after each change";

/// The budget of message and subject text a validator pass holds (8 MiB), restated.
const BUDGET: usize = 8 * 1024 * 1024;

fn table(entries: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: entries
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

/// A `Stage`'s table: `n` and `holdDuration` only, so `h` takes its derived default.
fn stage_table(n: i64, hold: Value) -> ParamTable {
    table(&[("n", Value::Integer(n)), ("holdDuration", hold)])
}

/// One block per entry, `class`, `instance_iri` and table as given, each wired as the class's
/// ports require: a `Stage` takes a Real input (an external boundary input) and gives an
/// Integer output, and a `Hysteresis` takes a Real and gives a Boolean.
fn model(blocks: &[(&str, Option<&str>, ParamTable)]) -> ModelGraph {
    let mut model = ModelGraph::default();
    for (index, (class, iri, params)) in blocks.iter().enumerate() {
        let id = index as u32;
        let output = if *class == STAGE {
            ValueType::Integer
        } else {
            ValueType::Boolean
        };
        let input = ConnectorId(2 * id);
        let out = ConnectorId(2 * id + 1);
        model.connectors.push(Connector::new(
            input,
            BlockId(id),
            Dir::In,
            ValueType::Real,
            input.0,
        ));
        model
            .connectors
            .push(Connector::new(out, BlockId(id), Dir::Out, output, out.0));
        model.external_inputs.push(input);
        model.blocks.push(BlockInstance {
            id: BlockId(id),
            class_iri: Arc::from(*class),
            inputs: vec![input],
            outputs: vec![out],
            params: params.clone(),
            decl_order: id,
            instance_iri: iri.map(Arc::from),
        });
    }
    model
}

/// One `Stage` named `iri`, at `n` and `hold`.
fn one_stage(iri: &str, n: i64, hold: Value) -> ModelGraph {
    model(&[(STAGE, Some(iri), stage_table(n, hold))])
}

fn warning_on(subject: &str) -> Diagnostic {
    Diagnostic::warning(DiagCode::StageZeroHold, MESSAGE).with_subject(subject)
}

#[test]
fn a_zero_hold_loads_with_one_warning_that_names_the_instance_and_the_latches() {
    let warnings = validate(&one_stage("http://example.org#S.sta", 2, Value::Real(0.0)))
        .expect("CDL admits a zero hold: the model loads")
        .warnings;
    assert_eq!(warnings, [warning_on("http://example.org#S.sta")]);
    assert_eq!(warnings[0].severity, Severity::Warning);
    assert_eq!(warnings[0].code.as_str(), "stage-zero-hold");
    assert_eq!(
        warnings[0].to_string(),
        format!("[warning] stage-zero-hold: {MESSAGE} (at http://example.org#S.sta)")
    );
}

#[test]
fn every_stage_count_warns_at_a_zero_hold_one_stage_included() {
    // At `n = 1` both thresholds are 0 at either stage, so the first change is the last: the
    // tool runs `one_stage` (0, then 1 to the end) and `start_high_one` (`pre_y_start` at every
    // frame) in `open_modelica_stage.rs`.
    for n in [1, 2, 3, 4, 8, 1_000, i64::from(i32::MAX), i64::MAX] {
        assert_eq!(
            validate(&one_stage("urn:sta", n, Value::Real(0.0)))
                .expect("loads")
                .warnings,
            [warning_on("urn:sta")],
            "n = {n}"
        );
    }
}

#[test]
fn every_spelling_of_zero_warns_alike() {
    // `-0.0` moves no clock either (`t + -0.0 == t`), and an Integer `0` on this Real
    // parameter is the Real 0 (a hand-built model can carry one; the CXF reader writes a Real).
    for hold in [Value::Real(0.0), Value::Real(-0.0), Value::Integer(0)] {
        assert_eq!(
            validate(&one_stage("urn:sta", 2, hold.clone()))
                .expect("loads")
                .warnings,
            [warning_on("urn:sta")],
            "{hold:?}"
        );
    }
}

#[test]
fn a_positive_hold_does_not_warn_however_small() {
    // Both signs of zero warn. Positive holds do not: the clock is unknown at load.
    // If t + holdDuration == t for a positive hold, HostTick refuses the whole
    // frame with ModelTimeUnrepresentable.
    for hold in [
        Value::Real(f64::from_bits(1)),
        Value::Real(f64::MIN_POSITIVE),
        Value::Real(1e-300),
        Value::Real(1e-9),
        Value::Real(0.5),
        Value::Real(1.0),
        Value::Real(2.5),
        Value::Real(f64::MAX),
        Value::Integer(1),
    ] {
        assert_eq!(
            validate(&one_stage("urn:sta", 2, hold.clone()))
                .expect("loads")
                .warnings,
            [],
            "{hold:?}"
        );
    }
}

#[test]
fn a_hold_the_class_rules_refuse_is_refused_and_raises_no_warning() {
    let refused = |hold: Option<Value>| {
        let params = match hold {
            Some(hold) => stage_table(2, hold),
            None => table(&[("n", Value::Integer(2))]),
        };
        let error = validate(&model(&[(STAGE, Some("urn:sta"), params)]))
            .expect_err("the class rules refuse it");
        error
            .diagnostics
            .iter()
            .map(|diag| diag.code)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        refused(Some(Value::Real(-1.0))),
        [DiagCode::ParameterOutOfRange]
    );
    assert_eq!(
        refused(Some(Value::Real(-f64::from_bits(1)))),
        [DiagCode::ParameterOutOfRange]
    );
    for non_finite in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            refused(Some(Value::Real(non_finite))),
            [DiagCode::NonFiniteParameter]
        );
    }
    assert_eq!(refused(None), [DiagCode::MissingRequiredParameter]);
    assert_eq!(
        refused(Some(Value::Boolean(false))),
        [DiagCode::ParameterKindMismatch]
    );
    // And the rule itself sees no zero in any of them.
    for hold in [
        Value::Real(-1.0),
        Value::Real(f64::NAN),
        Value::Boolean(false),
        Value::String(Arc::from("0")),
        Value::Integer(-1),
    ] {
        let mut diags = Findings::default();
        check_stage_zero_hold(&stage_block(hold.clone()), &mut diags);
        assert!(diags.is_empty(), "{hold:?}");
    }
}

/// A port-less `Stage` block binding `holdDuration` to `hold`, for the rule alone.
fn stage_block(hold: Value) -> BlockInstance {
    BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(STAGE),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: stage_table(2, hold),
        decl_order: 0,
        instance_iri: None,
    }
}

#[test]
fn the_first_binding_of_the_name_is_the_one_read_as_the_constructor_reads_it() {
    // Two bindings are a `duplicate-parameter` error at load; the rule still reads the block's
    // own value, the first.
    let mut zero_first = stage_block(Value::Real(0.0));
    zero_first
        .params
        .values
        .push((Arc::from("holdDuration"), Value::Real(1.0)));
    assert!(holds_zero(&zero_first));
    let mut zero_second = stage_block(Value::Real(1.0));
    zero_second
        .params
        .values
        .push((Arc::from("holdDuration"), Value::Real(0.0)));
    assert!(!holds_zero(&zero_second));
}

#[test]
fn several_instances_warn_once_each_in_the_pinned_order() {
    // Declared c, a, b, then one with no IRI. A synthetic `block#N` subject sorts first, then
    // the IRIs in byte order; the instance at a two-second hold does not warn.
    let blocks = [
        (
            STAGE,
            Some("http://example.org#S.c"),
            stage_table(4, Value::Real(0.0)),
        ),
        (
            STAGE,
            Some("http://example.org#S.a"),
            stage_table(4, Value::Real(2.0)),
        ),
        (
            STAGE,
            Some("http://example.org#S.b"),
            stage_table(1, Value::Real(-0.0)),
        ),
        (STAGE, None, stage_table(2, Value::Real(0.0))),
    ];
    let expected = [
        warning_on("block#3"),
        warning_on("http://example.org#S.b"),
        warning_on("http://example.org#S.c"),
    ];
    let warnings = validate(&model(&blocks)).expect("loads").warnings;
    assert_eq!(warnings, expected);
    assert_eq!(validate(&model(&blocks)).expect("again").warnings, warnings);
    // Declared in another order, the named instances keep theirs.
    let reordered = [
        blocks[1].clone(),
        blocks[2].clone(),
        blocks[0].clone(),
        blocks[3].clone(),
    ];
    assert_eq!(
        validate(&model(&reordered)).expect("loads").warnings,
        expected
    );
}

#[test]
fn a_nested_instance_is_named_by_its_flattened_path() {
    let path = "http://example.org#Plant.ahu.coolingStages.sta";
    assert_eq!(
        validate(&one_stage(path, 3, Value::Real(0.0)))
            .expect("loads")
            .warnings,
        [warning_on(path)]
    );
}

#[test]
fn the_warning_sits_beside_other_parameter_warnings_in_the_pinned_order() {
    let hysteresis = table(&[("uLow", Value::Real(1.0)), ("uHigh", Value::Real(1.0))]);
    let warnings = validate(&model(&[
        (STAGE, Some("urn:b.sta"), stage_table(2, Value::Real(0.0))),
        ("CDL.Reals.Hysteresis", Some("urn:a.hys"), hysteresis),
    ]))
    .expect("both are warnings")
    .warnings;
    let found: Vec<(DiagCode, Option<&str>)> = warnings
        .iter()
        .map(|diag| (diag.code, diag.subject.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            (DiagCode::ParameterOutOfRange, Some("urn:a.hys")),
            (DiagCode::StageZeroHold, Some("urn:b.sta")),
        ]
    );
}

#[test]
fn the_standalone_parameter_check_reports_what_the_load_gate_reports() {
    for (n, hold) in [(1, Value::Real(0.0)), (4, Value::Real(-0.0))] {
        let params = stage_table(n, hold);
        let alone = validate_block_parameters(STAGE, &params)
            .expect("loads")
            .warnings;
        assert_eq!(alone, [warning_on("block#0")]);
        assert_eq!(
            validate(&model(&[(STAGE, None, params)]))
                .expect("loads")
                .warnings,
            alone
        );
    }
    assert_eq!(
        validate_block_parameters(STAGE, &stage_table(2, Value::Real(1.0)))
            .expect("loads")
            .warnings,
        []
    );
}

#[test]
fn a_zero_hold_on_another_class_does_not_warn() {
    for (class, params) in [
        (
            "CDL.Logical.TrueFalseHold",
            table(&[
                ("trueHoldDuration", Value::Real(0.0)),
                ("falseHoldDuration", Value::Real(0.0)),
            ]),
        ),
        (
            "CDL.Logical.TrueHoldWithReset",
            table(&[("duration", Value::Real(0.0))]),
        ),
    ] {
        assert_eq!(
            validate_block_parameters(class, &params)
                .expect("loads")
                .warnings,
            [],
            "{class}"
        );
    }
    // A class the registry does not hold gets no class rule and no class warning.
    assert_eq!(
        validate_block_parameters(
            "CDL.Integers.StageWithHold",
            &stage_table(2, Value::Real(0.0))
        )
        .expect("only the class-independent checks run")
        .warnings,
        []
    );
}

#[test]
fn zero_hold_warnings_fill_the_budget_and_one_byte_more_refuses_the_model() {
    // 16,384 warnings of exactly 512 bytes fill the list. Add a byte to just
    // the last subject; that warning alone is counted in the refusal.
    let subject = "s".repeat(512 - MESSAGE.len());
    let longer = format!("{subject}x");
    let mut graph = model(&vec![
        (
            STAGE,
            Some(subject.as_str()),
            stage_table(2, Value::Real(0.0))
        );
        BUDGET / 512
    ]);
    let warnings = validate(&graph).expect("exactly the budget").warnings;
    assert_eq!(warnings.len(), BUDGET / 512);
    assert!(warnings.iter().all(|d| d == &warning_on(&subject)));
    graph.blocks.last_mut().unwrap().instance_iri = Some(longer.as_str().into());
    let error = validate(&graph).expect_err("one byte over");
    assert_eq!(
        error.diagnostics,
        [Diagnostic::error(
            DiagCode::ResourceLimitExceeded,
            format!(
                "1 more diagnostic(s) are not listed, the first of them `stage-zero-hold` on `{longer}`: a diagnostic list holds at most 8388608 bytes of message and subject text"
            )
        )]
    );
}

#[test]
fn many_zero_hold_instances_fill_the_budget_at_the_count_their_text_gives() {
    // 70-byte subjects (a document's shortest that reaches the budget; `docs/execution-profile.md`):
    // 21,788 warnings take 8,388,380 bytes, and the 21,789th does not fit.
    let subject = |k: usize| format!("urn:{}{k:06}", "s".repeat(60));
    let count = BUDGET / (MESSAGE.len() + subject(0).len());
    assert_eq!(count, 21_788);
    let stages = |n: usize| {
        let names: Vec<String> = (0..n).map(subject).collect();
        let blocks: Vec<_> = names
            .iter()
            .map(|name| (STAGE, Some(name.as_str()), stage_table(2, Value::Real(0.0))))
            .collect();
        model(&blocks)
    };

    let warnings = validate(&stages(count))
        .expect("every warning fits")
        .warnings;
    let expected: Vec<_> = (0..count).map(|k| warning_on(&subject(k))).collect();
    assert_eq!(warnings, expected);

    let error = validate(&stages(count + 1)).expect_err("one more refuses the model");
    assert_eq!(
        error.diagnostics,
        [Diagnostic::error(
            DiagCode::ResourceLimitExceeded,
            format!(
                "1 more diagnostic(s) are not listed, the first of them `stage-zero-hold` on \
                 `{}`: a diagnostic list holds at most 8388608 bytes of message and \
                 subject text",
                subject(count)
            ),
        )]
    );
}
