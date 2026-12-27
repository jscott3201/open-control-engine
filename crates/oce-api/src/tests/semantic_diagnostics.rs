//! Semantic resolution has no annotation producer yet. Inject its output at the shared
//! boundary, before either load path copies or publishes warnings.

use super::*;
use oce_diag::DiagCode;
use std::sync::Arc;

const MIB: usize = 1024 * 1024;

#[test]
fn receipt_conversion_never_copies_the_omitted_shared_subjects() {
    let warning =
        Diagnostic::warning(DiagCode::UnknownProperty, "w").with_subject("s".repeat(64 * 1024));
    let findings = vec![warning; 1024];
    let mut failure = None;
    let cost = allocation_counter::measure(|| {
        let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Semantics);
        let error = capture.semantic_warnings(findings).unwrap_err();
        failure = Some(OperationFailure::new(error, capture));
    });
    let failure = failure.unwrap();
    let records = failure.diagnostics().records();
    assert_eq!(records.len(), 128);
    assert!(
        records[0]
            .message()
            .starts_with("897 more diagnostic(s) are not listed")
    );
    // 127 subject copies and ample space for the records, sorting and closing error;
    // copying before admission would request at least 64 MiB.
    assert!(cost.bytes_total < 9 * 1024 * 1024, "{cost:?}");
}

fn warnings(count: usize) -> Vec<Diagnostic> {
    let subject: Arc<str> = "s".repeat(MIB - 1).into();
    (0..count)
        .map(|i| {
            Diagnostic::warning(DiagCode::UnknownProperty, i.to_string())
                .with_subject(subject.clone())
        })
        .collect()
}

#[test]
fn shared_subjects_fit_exactly_and_preserve_tie_order() {
    for enabled in [false, true] {
        let mut capture = DiagnosticCapture::new(enabled, DiagnosticStage::Semantics);
        let listed = capture.semantic_warnings(warnings(8)).unwrap();
        assert_eq!(listed.len(), 8);
        let receipt = capture.finish();
        assert_eq!(receipt.records().len(), if enabled { 8 } else { 0 });
        for (i, record) in receipt.records().iter().enumerate() {
            assert_eq!(record.message(), i.to_string());
            assert_eq!(record.key().severity(), DiagnosticSeverity::Warning);
            assert!(
                matches!(record.key().subject(), DiagnosticSubject::Opaque(s) if s.len() == MIB - 1)
            );
        }
    }
}

#[test]
fn warning_overflow_is_a_refusal_with_the_same_evidence_on_both_paths() {
    let run = |enabled| {
        let mut capture = DiagnosticCapture::new(enabled, DiagnosticStage::Semantics);
        let mut findings = warnings(8);
        findings.push(Diagnostic::warning(DiagCode::UnknownProperty, "x"));
        findings.push(Diagnostic::warning(DiagCode::UnknownProperty, "later"));
        let source = capture.semantic_warnings(findings).unwrap_err();
        assert_eq!(source.all_diagnostics().count(), 9);
        let [closing] = source.diagnostics() else {
            panic!("expected just the closing error")
        };
        assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
        assert!(
            closing
                .message
                .starts_with("2 more diagnostic(s) are not listed")
        );
        OperationFailure::new(source, capture)
    };
    let direct = run(false);
    let failure = run(true);
    assert!(
        direct
            .error()
            .all_diagnostics()
            .eq(failure.error().all_diagnostics())
    );
    let records = failure.diagnostics().records();
    assert_eq!(records.len(), 9);
    assert_eq!(records[0].key().severity(), DiagnosticSeverity::Error);
    assert_eq!(records[0].key().code(), "resource-limit-exceeded");
    assert_eq!(
        records[0].message(),
        direct.error().diagnostics()[0].message
    );
    assert!(
        records
            .iter()
            .all(|r| r.key().stage() == DiagnosticStage::Semantics)
    );
    assert!(
        records[1..]
            .iter()
            .all(|r| r.key().severity() == DiagnosticSeverity::Warning)
    );
}

#[test]
fn prior_and_admitted_warnings_flatten_before_the_terminal_semantic_error() {
    use std::error::Error as _;

    let prior = vec![Diagnostic::warning(DiagCode::AnalogCoercedToReal, "import")];
    let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Import);
    capture.record(&prior);
    capture.enter(DiagnosticStage::Semantics);
    let error = capture
        .semantic_warnings(warnings(9))
        .unwrap_err()
        .with_load_context(prior);
    assert!(matches!(error, OcError::LoadContext { .. }));
    assert!(matches!(
        error.source().and_then(|e| e.downcast_ref::<OcError>()),
        Some(OcError::Validate { .. })
    ));
    let failure = OperationFailure::new(error, capture);
    assert_eq!(failure.stage(), DiagnosticStage::Semantics);
    let [closing] = failure.error().diagnostics() else {
        panic!("expected one terminal error")
    };
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
    let messages: Vec<_> = failure
        .error()
        .all_diagnostics()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "import",
            "0",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            &closing.message
        ]
    );
    let records = failure.diagnostics().records();
    assert_eq!(records.len(), 10);
    assert_eq!(records[0].key().stage(), DiagnosticStage::Import);
    assert_eq!(records[0].message(), "import");
    assert!(
        records[1..]
            .iter()
            .all(|r| r.key().stage() == DiagnosticStage::Semantics)
    );
    assert_eq!(records[1].message(), closing.message);
    for (i, record) in records[2..].iter().enumerate() {
        assert_eq!(record.message(), i.to_string());
        assert_eq!(record.key().severity(), DiagnosticSeverity::Warning);
    }
}

#[test]
fn first_oversized_semantic_warning_leaves_validation_failure_unwrapped() {
    for enabled in [false, true] {
        let mut capture = DiagnosticCapture::new(enabled, DiagnosticStage::Semantics);
        let warning = Diagnostic::warning(DiagCode::UnknownProperty, "w".repeat(8 * MIB + 1));
        let error = capture
            .semantic_warnings(vec![warning])
            .unwrap_err()
            .with_load_context(vec![]);
        assert!(matches!(error, OcError::Validate { .. }));
        let [closing] = error.diagnostics() else {
            panic!("expected only the omission count")
        };
        assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
        assert!(
            closing
                .message
                .starts_with("1 more diagnostic(s) are not listed")
        );
        let failure = OperationFailure::new(error, capture);
        assert_eq!(failure.stage(), DiagnosticStage::Semantics);
        assert_eq!(failure.diagnostics().records().len(), usize::from(enabled));
    }
}

#[test]
fn semantic_errors_survive_truncation_and_are_captured_once() {
    let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Semantics);
    let mut findings = warnings(8);
    findings[0] = Diagnostic::error(DiagCode::MalformedDocument, "e")
        .with_subject(findings[0].subject.clone().unwrap());
    findings.push(Diagnostic::error(DiagCode::MalformedDocument, "omitted"));
    let source = capture.semantic_warnings(findings).unwrap_err();
    let errors = source.diagnostics();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].code, DiagCode::MalformedDocument);
    assert_eq!(errors[1].code, DiagCode::ResourceLimitExceeded);
    let failure = OperationFailure::new(source, capture);
    assert_eq!(failure.diagnostics().records().len(), 9);
}
