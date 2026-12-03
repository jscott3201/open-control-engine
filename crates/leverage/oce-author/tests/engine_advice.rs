//! Stage 2's one kind of advice (decision 14 as amended for issue #879, owner ruling of
//! 2026-12-03): a `CDL.Integers.Stage` at `holdDuration = 0`, which CDL admits, loads with the
//! engine's `stage-zero-hold` warning, and that warning is a **warning** finding at the hold's
//! assignment, not an error: `validate` reports it, `emit_validated` returns the bytes with it,
//! and those bytes load. Every other engine warning stays an error finding
//! (`engine_findings.rs`), and an error beside the advice still refuses, with both reported.

use oce_api::Engine;
use oce_author::{
    Assignment, Block, Boundary, Connection, EmitOptions, Endpoint, Finding, Literal, Origin,
    ParamValue, Sequence, Severity, SignalType, Validated, emit, emit_validated, validate,
    validate_author_side,
};

use crate::support::{econ_enable, id};

/// The engine's message, as the finding's detail carries it.
const DETAIL: &str = "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for \
     good and stop following `u`, as in the source `Stage.mo`: at `pre_y_start` if `u` starts \
     outside [-h, h], at the top stage `n`, or at 0 after `u < 0`; set a hold longer than zero, \
     such as one frame period, to re-arm the block after each change";

fn connect(s: &mut Sequence, from: &str, to: &str) {
    s.connections
        .push(Connection::new(Endpoint::parse(from), Endpoint::parse(to)));
}

/// `econ_enable` with a `Stage` `sta` (`n = 2`, the hold given) on `TOut`, driving the Integer
/// output `yS`.
fn with_stage(hold: Literal) -> Sequence {
    let mut s = econ_enable();
    let mut stage = Block::new(id("sta"), "CDL.Integers.Stage");
    stage.assignments.push(Assignment::new(
        id("n"),
        ParamValue::Literal(Literal::Integer(2)),
    ));
    stage.assignments.push(Assignment::new(
        id("holdDuration"),
        ParamValue::Literal(hold),
    ));
    s.blocks.push(stage);
    s.outputs.push(Boundary::new(id("yS"), SignalType::Integer));
    connect(&mut s, "TOut", "sta.u");
    connect(&mut s, "sta.y", "yS");
    s
}

/// `(code, severity, origin, subject)` of each finding.
fn rows(findings: &[Finding]) -> Vec<(&'static str, Severity, Origin, String)> {
    findings
        .iter()
        .map(|f| (f.code, f.severity, f.origin, f.subject.clone()))
        .collect()
}

fn advice() -> (&'static str, Severity, Origin, String) {
    (
        "stage-zero-hold",
        Severity::Warning,
        Origin::Engine,
        "sta.holdDuration".to_owned(),
    )
}

#[test]
fn a_zero_hold_is_a_warning_finding_at_its_assignment() {
    for hold in [Literal::Real(0.0), Literal::Real(-0.0), Literal::Integer(0)] {
        let s = with_stage(hold.clone());
        assert_eq!(validate_author_side(&s), vec![], "stage 1 passes {hold:?}");
        let findings = validate(&s);
        assert_eq!(rows(&findings), [advice()], "{hold:?}");
        assert_eq!(findings[0].detail, DETAIL);
        assert_eq!(findings[0].span, None, "a model has no text");
    }
}

#[test]
fn a_positive_hold_has_no_finding() {
    for hold in [
        Literal::Real(1.0),
        Literal::Real(1e-300),
        Literal::Integer(60),
    ] {
        assert_eq!(validate(&with_stage(hold.clone())), vec![], "{hold:?}");
    }
}

#[test]
fn emit_validated_returns_the_bytes_with_the_warning_and_they_load() {
    let s = with_stage(Literal::Real(0.0));
    let options = EmitOptions::new();
    let Validated {
        bytes, findings, ..
    } = emit_validated(&s, &options).expect("advice refuses nothing");
    assert_eq!(findings, validate(&s));
    assert_eq!(rows(&findings), [advice()]);
    // The bytes are the emitter's own, and the engine loads them with the one warning.
    assert_eq!(bytes, emit(&s, &options).expect("stage 1 passes"));
    let (report, _) = Engine::new().load_cxf(&bytes).expect("the document loads");
    let codes: Vec<&str> = report.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(codes, ["stage-zero-hold"]);
}

#[test]
fn an_engine_error_beside_the_advice_refuses_and_both_are_reported() {
    // An unused input is an engine warning the authoring layer counts as an error.
    let mut s = with_stage(Literal::Real(0.0));
    s.inputs.push(Boundary::new(id("spare"), SignalType::Real));
    let expected = vec![
        (
            "unused-boundary-input",
            Severity::Error,
            Origin::Engine,
            "spare".to_owned(),
        ),
        advice(),
    ];
    assert_eq!(rows(&validate(&s)), expected);
    let validated = emit_validated(&s, &EmitOptions::new()).expect("stage 1 passes");
    assert_eq!(rows(&validated.findings), expected);
    assert!(
        validated
            .findings
            .iter()
            .any(|f| f.severity == Severity::Error),
        "the caller must not use these bytes"
    );
}

#[test]
fn a_parameter_rule_warning_beside_the_advice_stays_an_error() {
    // `uLow == uHigh` is the engine's `parameter-out-of-range` warning: an error finding.
    let mut s = with_stage(Literal::Real(0.0));
    s.blocks[1].assignments[0].value = ParamValue::Literal(Literal::Real(1.0));
    assert_eq!(
        rows(&validate(&s)),
        [
            (
                "parameter-out-of-range",
                Severity::Error,
                Origin::Engine,
                "hys.uLow".to_owned()
            ),
            advice(),
        ]
    );
}

#[test]
fn a_stage_one_error_stops_before_the_engine_so_no_advice_is_reported() {
    let mut s = with_stage(Literal::Real(0.0));
    s.blocks[0].class_path = "CDL.Reals.Subtrakt".to_owned();
    let findings = validate(&s);
    assert_eq!(
        rows(&findings),
        [(
            "class-not-found",
            Severity::Error,
            Origin::Author,
            "sub".to_owned()
        )]
    );
}
