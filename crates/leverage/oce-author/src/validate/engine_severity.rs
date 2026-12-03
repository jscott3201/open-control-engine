//! The severity of the finding each engine diagnostic becomes (decision 14, as amended for
//! issue #879).
//!
//! An engine error is an error finding and an informational record is no finding. An engine
//! warning is an error finding, because accepted means warning-free, with one recorded
//! exception: a warning about a configuration CDL admits is advice, a warning finding that
//! `validate`, `emit` and `oce check` report and that refuses nothing (owner ruling of
//! 2026-12-03 on issue #879). Which warning is which is [`ENGINE_WARNINGS`], one row per code the
//! engine raises as a warning; today only `stage-zero-hold` is advice.
//!
//! **How a new engine warning is made to choose.** `DiagCode` is `#[non_exhaustive]` and
//! another crate's, so no `match` here can be exhaustive over it. The table is held to the
//! engine's sources instead: `engine_severity_tests.rs` reads every `Diagnostic::warning(…)`
//! call under `crates/oce-*/src` outside test files and `#[cfg(test)]` items, fails until the
//! code it raises has a row here, fails on a call whose code it cannot read, and fails on a row
//! no such call raises (a stale row). A warning whose code has no row, which only an engine newer
//! than this table can raise, is an error finding: decision 14's rule, failing closed.

use oce_api::{DiagCode, DiagnosticSeverity};

use super::Severity;

/// Every code the engine raises as a warning, with the severity of the finding it becomes, in
/// code order. `export-deferred` is raised by a CXF export, never by a load, so no finding
/// carries it; its row keeps the table equal to the engine's warnings.
pub(crate) const ENGINE_WARNINGS: [(DiagCode, Severity); 8] = [
    (DiagCode::AnalogCoercedToReal, Severity::Error),
    (DiagCode::ConflictingInterfaceDeclaration, Severity::Error),
    (DiagCode::DisplayUnitDivergence, Severity::Error),
    (DiagCode::ExportDeferred, Severity::Error),
    (DiagCode::ParameterOutOfRange, Severity::Error),
    // CDL admits `holdDuration = 0`; the warning is advice (issue #879).
    (DiagCode::StageZeroHold, Severity::Warning),
    (DiagCode::UndrivenBoundaryOutput, Severity::Error),
    (DiagCode::UnusedBoundaryInput, Severity::Error),
];

/// The severity of the finding an engine diagnostic of `severity` and `code` becomes, or `None`
/// for an informational record, which is no finding. Pure and total.
pub(crate) fn finding_severity(severity: DiagnosticSeverity, code: &str) -> Option<Severity> {
    match severity {
        DiagnosticSeverity::Error => Some(Severity::Error),
        DiagnosticSeverity::Warning => Some(warning_severity(code)),
        DiagnosticSeverity::Info => None,
    }
}

/// The severity of the finding an engine warning of `code` becomes: its row's, else an error.
fn warning_severity(code: &str) -> Severity {
    ENGINE_WARNINGS
        .iter()
        .find(|(known, _)| known.as_str() == code)
        .map_or(Severity::Error, |&(_, severity)| severity)
}

#[cfg(test)]
#[path = "engine_severity_tests.rs"]
mod tests;
