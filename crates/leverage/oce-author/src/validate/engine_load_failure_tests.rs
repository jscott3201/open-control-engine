//! A failed load always has an error finding: [`findings_of`], the pure step of `judge`, over
//! the records a load returns. A failure can carry no coded error (no record at all, only
//! informational records, or only `stage-zero-hold`, which the authoring layer keeps as advice),
//! and then it adds one `load-failed` error finding. A coded error among its records, or a
//! warning the authoring layer makes an error, adds none, and neither does a load that succeeded.

use oce_api::DiagnosticSeverity;

use crate::emit::Scheme;
use crate::identifier::Identifier;
use crate::model::{Assignment, Block, Literal, ParamValue, Sequence};
use crate::validate::{Anchor, Finding, Severity};

use super::{LOAD_FAILED, Record, findings_of};

const NAMESPACE: &str = "urn:oce:author:";

/// The message a failure is written with when it carries no coded diagnostic.
const FAILURE: &str = "the load failed after validation";

/// The engine's subject for the block `sta` of `s`.
const STAGE: &str = "urn:oce:author:s.sta";

const ADVICE: &str = "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for good";

/// `s`: one `Stage` `sta`, `n = 2`, at `holdDuration = 0`.
fn sequence() -> Sequence {
    let mut s = Sequence::new(Identifier::unchecked("s"));
    let mut sta = Block::new(Identifier::unchecked("sta"), "CDL.Integers.Stage");
    for (name, value) in [
        ("n", Literal::Integer(2)),
        ("holdDuration", Literal::Real(0.0)),
    ] {
        sta.assignments.push(Assignment::new(
            Identifier::unchecked(name),
            ParamValue::Literal(value),
        ));
    }
    s.blocks.push(sta);
    s
}

/// The `stage-zero-hold` warning on `sta`, as the engine raises it.
fn advice() -> Record<'static> {
    Record {
        severity: DiagnosticSeverity::Warning,
        code: "stage-zero-hold",
        subject: Some(STAGE),
        message: ADVICE,
    }
}

/// An informational record, which is no finding.
fn info() -> Record<'static> {
    Record {
        severity: DiagnosticSeverity::Info,
        code: "class-not-found",
        subject: Some(STAGE),
        message: "an informational record",
    }
}

/// A coded error with no subject.
fn coded_error() -> Record<'static> {
    Record {
        severity: DiagnosticSeverity::Error,
        code: "resource-limit-exceeded",
        subject: None,
        message: "a coded refusal",
    }
}

/// The findings of `records`, from a failed load when `failed`.
fn judged(records: &[Record<'static>], failed: bool) -> Vec<Finding> {
    findings_of(
        &sequence(),
        &Scheme::new(NAMESPACE, "", "s"),
        records.iter().copied(),
        failed.then(|| FAILURE.to_owned()),
    )
}

/// `(code, severity, subject)` of each finding, in the validator's order.
fn rows(findings: &[Finding]) -> Vec<(&'static str, Severity, String)> {
    findings
        .iter()
        .map(|f| (f.code, f.severity, f.subject.clone()))
        .collect()
}

fn load_failed() -> (&'static str, Severity, String) {
    (LOAD_FAILED, Severity::Error, "sequence".to_owned())
}

fn advice_row() -> (&'static str, Severity, String) {
    (
        "stage-zero-hold",
        Severity::Warning,
        "sta.holdDuration".to_owned(),
    )
}

#[test]
fn a_failure_with_no_record_is_one_load_failed_finding() {
    let findings = judged(&[], true);
    assert_eq!(rows(&findings), [load_failed()]);
    assert_eq!(findings[0].anchor, Anchor::Sequence);
    assert_eq!(findings[0].detail, FAILURE);
}

#[test]
fn a_failure_with_only_informational_records_is_one_load_failed_finding() {
    assert_eq!(rows(&judged(&[info(), info()], true)), [load_failed()]);
}

#[test]
fn a_failure_whose_only_findings_are_advice_also_has_load_failed() {
    // Without it, `oce validate` would answer yes and `oce emit` write the refused bytes.
    for records in [
        vec![advice()],
        vec![advice(), advice()],
        vec![info(), advice()],
    ] {
        let findings = judged(&records, true);
        let loads_failed = findings.iter().filter(|f| f.code == LOAD_FAILED).count();
        assert_eq!(loads_failed, 1, "{records:?}");
        assert!(findings.iter().any(|f| f.severity == Severity::Error));
        let mut found = rows(&findings);
        found.sort();
        let mut expected = vec![load_failed(), advice_row()];
        expected.sort();
        assert_eq!(found, expected, "{records:?}");
    }
}

#[test]
fn a_coded_error_beside_the_advice_adds_no_load_failed() {
    let findings = judged(&[advice(), coded_error()], true);
    let mut found = rows(&findings);
    found.sort();
    let mut expected = vec![
        (
            "resource-limit-exceeded",
            Severity::Error,
            "sequence".to_owned(),
        ),
        advice_row(),
    ];
    expected.sort();
    assert_eq!(found, expected);
}

#[test]
fn a_warning_the_authoring_layer_makes_an_error_is_the_failures_error_finding() {
    let promoted = Record {
        severity: DiagnosticSeverity::Warning,
        code: "parameter-out-of-range",
        subject: Some(STAGE),
        message: "a parameter-rule warning",
    };
    let findings = judged(&[advice(), promoted], true);
    assert!(findings.iter().all(|f| f.code != LOAD_FAILED));
    assert!(
        findings
            .iter()
            .any(|f| f.code == "parameter-out-of-range" && f.severity == Severity::Error)
    );
}

#[test]
fn a_load_that_succeeded_gets_no_load_failed_whatever_its_records() {
    assert_eq!(rows(&judged(&[], false)), []);
    assert_eq!(rows(&judged(&[info()], false)), []);
    assert_eq!(rows(&judged(&[advice()], false)), [advice_row()]);
}
