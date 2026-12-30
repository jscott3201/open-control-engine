//! The warning `oce import` leaves on stderr about a sequence that `oce validate` refuses (GitHub
//! issue #1430).
//!
//! `import` translates and `validate` judges, so an import of a value outside its limits exits `0`
//! with the file written. The warning says so at once: it names each error finding that
//! `oce validate` gives for the written sequence, by its code and its subject (the block, and the
//! parameter where the finding is about one). It changes neither the exit status nor stdout. A
//! warning finding (`stage-zero-hold`) refuses nothing and gives no warning here.
//!
//! The document can be hostile, so the text is bounded whatever the file holds: at most
//! [`MAX_SHOWN`] findings, each with at most [`MAX_SUBJECT_BYTES`] of its subject and
//! [`MAX_DETAIL_BYTES`] of its detail, and a count of the rest. The work is that of one
//! `oce validate`, which holds what it builds to its own limits, and it runs after the document is
//! written (`super::finish`).

use oce_author::{Finding, Sequence, Severity, validate};

use crate::report::{excerpt, printable};

/// The most findings the warning names; the rest are counted.
const MAX_SHOWN: usize = 10;
/// The most bytes shown of one finding's subject, escapes and the mark of a cut included.
const MAX_SUBJECT_BYTES: usize = 160;
/// The same for its detail.
const MAX_DETAIL_BYTES: usize = 480;

/// The warning about `sequence`, imported from `input`, or `None` when `oce validate` accepts it.
/// Every line is safe for a terminal. Never panics.
pub(super) fn about(input: &str, sequence: &Sequence) -> Option<String> {
    let mut findings = validate(sequence);
    findings.retain(|finding| finding.severity == Severity::Error);
    (!findings.is_empty()).then(|| text(input, &findings))
}

/// The lines about `findings`, in the validator's order: one for each finding shown, one that
/// counts the others, and one that says what they mean for the file.
fn text(input: &str, findings: &[Finding]) -> String {
    // The caller's own argument, as the rendering shows it: escaped, not cut.
    let input = printable(input);
    let mut out = String::new();
    for finding in findings.iter().take(MAX_SHOWN) {
        out.push_str(&format!(
            "{input}: warning[{}] {}: {}\n",
            finding.code,
            excerpt(&finding.subject, MAX_SUBJECT_BYTES),
            excerpt(&finding.detail, MAX_DETAIL_BYTES),
        ));
    }
    let hidden = findings.len().saturating_sub(MAX_SHOWN);
    if hidden > 0 {
        out.push_str(&format!(
            "{input}: {hidden} more not shown; oce validate lists them all\n"
        ));
    }
    out.push_str(&format!(
        "oce import {input}: warning: written, but oce validate refuses it: {} error finding(s)\n",
        findings.len()
    ));
    out
}
