//! What a check of a text found.

use crate::validate::{Finding, Severity};

/// The result of [`validate_text`](crate::validate_text) and
/// [`validate_text_author_side`](crate::validate_text_author_side) for a text that parses.
///
/// It is `Ok` also when a finding is an error: the list is the answer that the caller asked for,
/// as in [`Validated`](crate::Validated). An `Err` means that there is no sequence to judge.
///
/// ```
/// use oce_author::{ParseError, validate_text};
///
/// fn may_be_emitted(text: &str) -> Result<bool, ParseError> {
///     let report = validate_text(text)?;
///     for finding in &report.findings {
///         eprintln!("{finding}");
///     }
///     Ok(!report.has_errors())
/// }
/// # assert!(!may_be_emitted("sequence s\nderived_from none\n").unwrap());
/// ```
///
/// A later version can add a field, so no other crate can write one out:
///
/// ```compile_fail,E0639
/// use oce_author::ValidateTextReport;
/// fn rebuild(row: ValidateTextReport) { let _ = ValidateTextReport { ..row }; }
/// ```
///
/// ```
/// use oce_author::ValidateTextReport;
/// fn inspect(row: ValidateTextReport) { let ValidateTextReport { .. } = row; }
/// ```
#[must_use = "the report can hold errors that forbid the use of the text, and warnings: read `findings`"]
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidateTextReport {
    /// Every finding of the stages that ran, errors and warnings, in the order of
    /// [`validate()`](crate::validate()), each with its place in the text
    /// ([`Finding::span`]) where its subject has one.
    pub findings: Vec<Finding>,
}

impl ValidateTextReport {
    /// Whether a finding is an error ([`Severity::Error`]): the sequence must not be emitted.
    /// `false` for an empty list and for one that holds only warnings. After
    /// [`validate_text_author_side`](crate::validate_text_author_side), `false` says nothing about
    /// what the engine would find, because that call does not ask it.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.severity == Severity::Error)
    }
}
