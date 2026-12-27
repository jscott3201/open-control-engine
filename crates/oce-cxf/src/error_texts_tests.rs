//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.

use std::error::Error;

use oce_diag::{DiagCode, Diagnostic};

use crate::{CxfError, parse_document};

#[test]
fn a_json_error_keeps_its_text_and_its_cause() {
    let error = parse_document(b"{").expect_err("this is no JSON");
    assert!(matches!(error, CxfError::Json { .. }));
    assert_eq!(
        error.to_string(),
        "CXF JSON parse error: EOF while parsing an object at line 1 column 1"
    );
    let cause = error.source().expect("the error of the JSON reader");
    assert!(cause.is::<serde_json::Error>());
    assert_eq!(
        cause.to_string(),
        "EOF while parsing an object at line 1 column 1"
    );
    assert!(cause.source().is_none());
}

#[test]
fn a_validation_error_keeps_its_text_and_has_no_cause() {
    let finding = || Diagnostic::error(DiagCode::MalformedDocument, "refused");
    let error = CxfError::Validation {
        diagnostics: vec![finding(), finding()],
    };
    assert_eq!(
        error.to_string(),
        "CXF validation failed with 2 diagnostic(s)"
    );
    assert!(error.source().is_none());
}
