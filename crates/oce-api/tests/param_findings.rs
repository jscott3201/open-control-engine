//! `Engine::param_findings` and the report of `Engine::resume` (issue #1354): what a load warns
//! about is seen after a parameter change too, in every state of the engine, and a refused change
//! says what a load of the same values says.

use oce_api::{DiagCode, Diagnostic, Engine, ExecutionMode, OcError, RunMode, Value};

use crate::parameter_documents::{Shape, document, load, loaded, value};
use crate::text_budget::{LEFT_OUT, PULSES, TOO_LONG, most_that_fit};

const PULSE: Shape<'static> = Shape {
    class: "CDL.Logical.VariablePulse",
    output: ("y", "Boolean"),
    inputs: &[("u", "Real")],
};
const PERIOD: &str = "http://example.org#S.blk.period";
const HOLD: &str = "http://example.org#S.blk.minTruFalHol";

fn pulse(period: &str, hold: &str) -> String {
    let params = [value("period", period), value("minTruFalHol", hold)];
    document(&PULSE, &params, &[])
}

/// The warnings of a load of `doc`.
fn warnings(doc: &str) -> Vec<Diagnostic> {
    let (report, _) = Engine::new().load_cxf(doc.as_bytes()).expect("loads");
    report.warnings
}

#[test]
fn a_change_that_a_load_would_warn_about_is_seen_while_stopped_and_after_resume() {
    let short = warnings(&pulse("4.0", "40.0"));
    assert_eq!(short.len(), 1, "{short:?}");
    assert_eq!(short[0].code, DiagCode::ParameterOutOfRange);
    assert_eq!(
        short[0].subject.as_deref(),
        Some("http://example.org#S.blk")
    );

    let mut engine = loaded(&pulse("4.0", "0.04"));
    assert_eq!(engine.param_findings(), []);
    engine.halt().unwrap();
    assert!(engine.resume().unwrap().warnings.is_empty());

    engine.halt().unwrap();
    engine.set_param(HOLD, Value::Real(40.0)).unwrap();
    assert_eq!(engine.param_findings(), short, "pending, before `resume`");
    let report = engine.resume().unwrap();
    assert_eq!(engine.mode(), RunMode::Running, "a finding stops nothing");
    assert_eq!(report.warnings, short);
    assert_eq!(engine.param_findings(), short, "running");

    // It stays until it is settled, whether or not the next round changes anything.
    engine.halt().unwrap();
    assert_eq!(engine.resume().unwrap().warnings, short, "no change");
    engine.halt().unwrap();
    engine.set_param(PERIOD, Value::Real(100.0)).unwrap();
    assert_eq!(engine.param_findings(), [], "the next change settles it");
    assert!(engine.resume().unwrap().warnings.is_empty());
}

#[test]
fn a_loaded_model_shows_the_findings_of_its_load() {
    let doc = pulse("4.0", "40.0");
    assert_eq!(loaded(&doc).param_findings(), warnings(&doc));
    assert_eq!(Engine::new().param_findings(), [], "no model");
    // A refused load leaves the model before it in place, and its findings with it.
    let mut engine = loaded(&doc);
    assert!(engine.load_cxf(b"{}").is_err());
    assert_eq!(engine.param_findings(), warnings(&doc));
}

#[test]
fn a_refused_change_carries_the_errors_of_a_load_of_the_same_values() {
    let mut engine = loaded(&pulse("4.0", "0.04"));
    engine.halt().unwrap();
    for (path, given, doc) in [
        (HOLD, 0.0, pulse("4.0", "0.0")),
        (HOLD, -1.0, pulse("4.0", "-1.0")),
    ] {
        let Err(OcError::Validate {
            source: refused, ..
        }) = load(&doc)
        else {
            panic!("a load refuses {given}");
        };
        let error = engine.set_param(path, Value::Real(given)).unwrap_err();
        assert_eq!(error.diagnostics(), refused.diagnostics, "{given}");
        assert_eq!(
            error.to_string(),
            format!(
                "a load would refuse this value of '{path}': {}",
                refused.diagnostics[0].message
            )
        );
        assert_eq!(engine.param_findings(), [], "nothing was staged");
    }
    // A value that no document can hold is refused with the finding of the load gate.
    let error = engine.set_param(HOLD, Value::Real(f64::NAN)).unwrap_err();
    let codes: Vec<_> = error.diagnostics().iter().map(|found| found.code).collect();
    assert_eq!(codes, [DiagCode::NonFiniteParameter]);
}

/// The report of giving each of `count` blocks a hold time that its period is too short for, and
/// the engine, stopped with those changes pending.
fn too_long_holds(count: usize) -> (Engine, Vec<Diagnostic>) {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let (report, _) = engine
        .load_cxf(PULSES.document(count).as_bytes())
        .expect("loads");
    assert_eq!(report.warnings, []);
    engine.halt().unwrap();
    let holds: Vec<String> = (0..count).map(|block| PULSES.path(block)).collect();
    let changes: Vec<(&str, Value)> = holds
        .iter()
        .map(|path| (path.as_str(), Value::Real(TOO_LONG)))
        .collect();
    let report = engine.set_params(&changes).expect("no refusal");
    assert_eq!(engine.param_findings(), report.findings);
    (engine, report.findings)
}

/// The most blocks whose warnings one list holds, from the text of the warning about one block.
fn most_warned_blocks() -> usize {
    let (_, one) = too_long_holds(1);
    let [warning] = one.as_slice() else {
        panic!("one warning, got {}", one.len());
    };
    assert!(!warning.is_error());
    most_that_fit(warning)
}

/// The other side of the boundary that the next test's count of findings left out starts at.
#[test]
fn a_list_of_changes_whose_warnings_just_fit_the_budget_lists_them_all_and_resumes() {
    let blocks = most_warned_blocks();
    let (mut engine, findings) = too_long_holds(blocks);
    assert_eq!(findings.len(), blocks);
    assert!(!findings.iter().any(Diagnostic::is_error));
    assert_eq!(engine.resume().unwrap().warnings, findings);
    assert_eq!(engine.mode(), RunMode::Running);
}

/// The warnings of a whole model can take more text than a load accepts, although no change of the
/// list is refused by itself. `set_params` makes such a change, and its report then has the one
/// error that `resume` refuses it with (issue #1426). So its list is called `findings`, and that of
/// `resume` `warnings`.
#[test]
fn a_list_of_changes_with_too_many_warnings_reports_an_error_and_cannot_be_resumed() {
    let blocks = most_warned_blocks() + LEFT_OUT;
    let (mut engine, findings) = too_long_holds(blocks);
    let [error] = findings.as_slice() else {
        panic!("one finding, got {}", findings.len());
    };
    assert!(error.is_error());
    assert_eq!(error.code, DiagCode::ResourceLimitExceeded);
    let counted = format!("{LEFT_OUT} more diagnostic(s) are not listed");
    assert!(error.message.starts_with(&counted), "{}", error.message);

    // The changes are pending, and `resume` refuses them with the same error.
    let last = engine.get_param(&PULSES.path(blocks - 1)).unwrap();
    assert!(last.bit_eq(&Value::Real(TOO_LONG)));
    let refused = engine.resume().unwrap_err();
    assert!(matches!(refused, OcError::Validate { .. }), "{refused:?}");
    assert_eq!(refused.diagnostics(), findings);
    assert_eq!(engine.mode(), RunMode::Halted);
}
