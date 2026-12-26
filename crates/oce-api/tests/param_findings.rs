//! `Engine::param_findings` and the report of `Engine::resume` (issue #1354): what a load warns
//! about is seen after a parameter change too, in every state of the engine, and a refused change
//! says what a load of the same values says.

use oce_api::{DiagCode, Diagnostic, Engine, OcError, RunMode, Value};

use crate::parameter_documents::{Shape, document, load, loaded, value};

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
    assert!(engine.resume().unwrap().findings.is_empty());

    engine.halt().unwrap();
    engine.set_param(HOLD, Value::Real(40.0)).unwrap();
    assert_eq!(engine.param_findings(), short, "pending, before `resume`");
    let report = engine.resume().unwrap();
    assert_eq!(engine.mode(), RunMode::Running, "a finding stops nothing");
    assert_eq!(report.findings, short);
    assert_eq!(engine.param_findings(), short, "running");

    // It stays until it is settled, whether or not the next round changes anything.
    engine.halt().unwrap();
    assert_eq!(engine.resume().unwrap().findings, short, "no change");
    engine.halt().unwrap();
    engine.set_param(PERIOD, Value::Real(100.0)).unwrap();
    assert_eq!(engine.param_findings(), [], "the next change settles it");
    assert!(engine.resume().unwrap().findings.is_empty());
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
        let Err(OcError::Validate(refused)) = load(&doc) else {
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

/// The message of a refusal is cut to a fixed length, however long the names in it are; the
/// finding is not.
#[test]
fn the_message_of_a_refused_change_has_a_bounded_length() {
    let refusal = |path: String, message: String| OcError::ParamRange {
        path,
        findings: vec![Diagnostic::error(DiagCode::ParameterOutOfRange, message)],
    };
    let long = refusal("p".repeat(100_000), "m".repeat(100_000));
    let (path, message) = ("p".repeat(509), "m".repeat(509));
    assert_eq!(
        long.to_string(),
        format!("a load would refuse this value of '{path}…': {message}…")
    );
    assert_eq!(long.diagnostics()[0].message.len(), 100_000);
    // A control character in a path that a document gives is shown escaped.
    let hidden = refusal("a\u{202e}b".to_owned(), "m".to_owned()).to_string();
    assert!(!hidden.contains('\u{202e}'), "{hidden}");
    // The engine never makes a refusal without a finding, but another crate can.
    let bare = OcError::ParamRange {
        path: "p".to_owned(),
        findings: Vec::new(),
    };
    assert_eq!(bare.to_string(), "a load would refuse this value of 'p'");
}
