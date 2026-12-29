//! [`ValidateTextReport`], the result of the two calls that check a text (issue #1427): the compiler
//! warns about one that is not used after `?`, it holds every finding of the check in its order, and
//! it says whether one of them is an error.

// Each `drops_…` below compiles only while the lint fires on its dropped report: an `#[expect]`
// that nothing meets is an error here.
#![deny(unfulfilled_lint_expectations)]

use oce_author::{
    Finding, MISSING_SEQUENCE, Origin, ParseError, Severity, ValidateTextReport,
    parse_text_with_spans, validate, validate_author_side, validate_text,
    validate_text_author_side,
};

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_text(text: &str) -> Result<(), ParseError> {
    validate_text(text)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_text_author_side(text: &str) -> Result<(), ParseError> {
    validate_text_author_side(text)?;
    Ok(())
}

/// A `Stage` with the hold time `hold` in seconds, and what `more` adds. A hold time of 0 is the one
/// configuration that the engine only warns about.
fn stage(hold: &str, more: &str) -> String {
    format!(
        "sequence s\nderived_from none\nin u : Real\n{more}out y : Integer\n\
         block b = CDL.Integers.Stage(n = 2, holdDuration = {hold} s)\nu -> b.u\nb.y -> y\n"
    )
}

/// `[code, severity]` of each finding.
fn told(findings: &[Finding]) -> Vec<(&str, Severity)> {
    findings.iter().map(|f| (f.code, f.severity)).collect()
}

#[test]
fn a_dropped_report_warns_and_leaves_the_result_of_the_call() {
    let sound = stage("60.0", "");
    drops_validate_text(&sound).unwrap();
    drops_validate_text_author_side(&sound).unwrap();
    // A text with an error still parses, so only the report says that something is wrong.
    let wrong = stage("60.0", "in u : Real\n");
    drops_validate_text(&wrong).unwrap();
    drops_validate_text_author_side(&wrong).unwrap();
}

#[test]
fn only_an_error_makes_a_report_say_that_it_has_errors() {
    const ZERO_HOLD: (&str, Severity) = ("stage-zero-hold", Severity::Warning);
    const UNUSED: (&str, Severity) = ("unused-boundary-input", Severity::Error);

    let none = validate_text(&stage("60.0", "")).unwrap();
    assert_eq!(told(&none.findings), []);
    assert!(!none.has_errors());

    let warning = validate_text(&stage("0.0", "")).unwrap();
    assert_eq!(told(&warning.findings), [ZERO_HOLD]);
    assert!(!warning.has_errors(), "a warning is no error");

    let error = validate_text(&stage("60.0", "in v : Real\n")).unwrap();
    assert_eq!(told(&error.findings), [UNUSED]);
    assert!(error.has_errors());

    // One error is enough, whichever place it has in the list.
    let mut both = validate_text(&stage("0.0", "in v : Real\n")).unwrap();
    assert_eq!(told(&both.findings), [UNUSED, ZERO_HOLD]);
    assert!(both.has_errors());
    both.findings.reverse();
    assert!(both.has_errors());

    assert!(!ValidateTextReport::default().has_errors());
}

#[test]
fn the_first_stage_alone_does_not_hear_from_the_engine() {
    let text = stage("0.0", "in v : Real\n");
    let report = validate_text_author_side(&text).unwrap();
    assert_eq!(told(&report.findings), []);
    assert!(!report.has_errors());

    let report = validate_text_author_side(&stage("0.0", "in u : Real\n")).unwrap();
    assert_eq!(
        told(&report.findings),
        [("duplicate-name", Severity::Error)]
    );
    assert!(report.has_errors());
}

/// The report is the list of the check of the parsed sequence, placed on the text: no finding is
/// left out and none moves.
#[test]
fn a_report_has_every_finding_of_the_sequence_in_its_order() {
    let several = stage("0.0", "in u : Real\nin v : Real\n")
        .replace("n = 2", "n = true, zeta = 1.0, alpha = 1.0");
    for (text, engine, count) in [
        (several, Origin::Author, 4),
        (
            stage("0.0", "in w : Real\nin v : Real\n"),
            Origin::Engine,
            3,
        ),
    ] {
        let (sequence, spans) = parse_text_with_spans(&text).unwrap();
        let mut found = validate(&sequence);
        spans.apply(&sequence, &mut found);
        assert_eq!(found.len(), count, "{found:#?}");
        assert!(found.iter().all(|f| f.origin == engine && f.span.is_some()));
        assert_eq!(validate_text(&text).unwrap().findings, found);

        let mut found = validate_author_side(&sequence);
        spans.apply(&sequence, &mut found);
        assert_eq!(validate_text_author_side(&text).unwrap().findings, found);
    }
}

#[test]
fn a_text_that_does_not_parse_has_no_report() {
    for refused in [validate_text(""), validate_text_author_side("")] {
        assert_eq!(refused.unwrap_err().code, MISSING_SEQUENCE);
    }
}
