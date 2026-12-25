//! The Checked run of a scenario: the same frames a second time, as a host runs them (vectors
//! note, "Both execution modes"; issue #1279).
//!
//! The subject is loaded once more, in Checked execution, because the facade fixes the mode when
//! an engine is built and a run seed keeps it. Every scenario then starts a fresh child of that
//! load with the same parameter edits, the same step source and the same grid as its Reference
//! run, and stops at the first refused frame, as `OnRefusal::Stop` does there. The next scenario
//! runs whatever this one did.
//!
//! **A refusal is a verdict**: the scenario fails and its receipt names the tick, the block and
//! the site ([`crate::CheckedRefusal`]). **A difference is not.** The frames Checked accepts must
//! have the times, the output bits and the warnings of the Reference frames, and a Checked run that
//! refuses none must have as many frames as the Reference run. The engine's own
//! tests hold it to that; this is a second look at the subject in hand, and it costs one pass over
//! the two traces. A difference is a fault of the engine, never of the rule, so it is the error
//! `replay-failed` with the cause `execution-modes-differ`, and there is no receipt.
//!
//! **What it counts against.** The work budgets count the second run and the second load
//! ([`crate::budget`]). Both traces of a scenario are in memory together, so together they are
//! held to one replay's `max_trace_bytes`: the Checked run gets what the Reference trace left.

use oce_api::ExecutionMode;
use oce_replay::{FrameStatus, Trace, TraceColumn};

use crate::bind::{self, BoundScenario, Document};
use crate::execution_modes::{CheckedRun, ExecutionModes};
use crate::run::{self, Ran, Runs};
use crate::verify_error::{VerifyError, VerifyErrorKind};

/// The cause of the `replay-failed` that reports an engine whose two modes disagree on a frame
/// both accept.
pub(crate) const EXECUTION_MODES_DIFFER: &str = "execution-modes-differ";

/// The cause of the `replay-failed` that reports a trace past its byte cap.
const TRACE_TOO_LARGE: &str = "trace-too-large";

/// Load `subject` in Checked execution, for every scenario's Checked run to start from.
///
/// # Errors
/// `subject-load-failed` for a subject that Reference execution loads and Checked refuses (an
/// initial value that is not finite, say); the detail names the mode.
pub(crate) fn document(subject: &[u8]) -> Result<Document, VerifyError> {
    let (engine, _) =
        bind::load(subject, ExecutionMode::Checked).map_err(VerifyError::in_checked_execution)?;
    Document::new(
        engine,
        "subject",
        #[cfg(test)]
        subject,
    )
}

/// Run `scenario` in Checked execution and hold it to the scenario's Reference run: the Checked
/// record, and the modes the two traces say they ran in.
///
/// # Errors
/// As [`run::run_scenario`], with the mode named; `replay-failed` with the cause
/// `execution-modes-differ` when an accepted frame is not the Reference frame.
pub(crate) fn run(
    runs: &Runs<'_>,
    subject: &str,
    checked: &Document,
    scenario: &BoundScenario,
    reference: &Ran,
) -> Result<(CheckedRun, ExecutionModes), VerifyError> {
    let mut limits = runs.limits.replay;
    limits.max_trace_bytes = limits
        .max_trace_bytes
        .saturating_sub(reference.trace.byte_size());
    let failed = |detail: String, cause| {
        VerifyError::new(VerifyErrorKind::ReplayFailed, subject, detail).with_cause(cause)
    };
    let trace = run::started(runs, subject, checked, scenario)
        .and_then(|engine| run::replayed(runs, subject, engine, scenario, &limits))
        .map(|(trace, _)| trace)
        .map_err(|error| match error.cause() {
            // The replay names the limit it ran under, which is what the Reference trace left. The
            // caller set the whole one.
            Some(TRACE_TOO_LARGE) => failed(
                format!(
                    "the replay failed: the scenario's two traces, one for each execution mode, would exceed {} bytes together",
                    runs.limits.replay.max_trace_bytes
                ),
                TRACE_TOO_LARGE,
            ),
            _ => error,
        })
        .map_err(VerifyError::in_checked_execution)?;
    #[cfg(test)]
    crate::reuse_tests::frames(&trace, None, &None);
    let Some(record) = CheckedRun::of(&trace) else {
        return Err(failed(
            "the Checked run's engine was not in Checked execution".to_owned(),
            "engine-setup",
        ));
    };
    if let Some(difference) = difference(&reference.trace, &trace) {
        return Err(failed(
            format!(
                "Checked and Reference execution disagree, a fault of the engine and not of the subject: {difference}"
            ),
            EXECUTION_MODES_DIFFER,
        ));
    }
    let modes = ExecutionModes::of(&[&reference.trace, &trace]);
    Ok((record, modes))
}

/// The leading rows of `trace` whose frames the engine accepted. A vector run stops at its first
/// refusal, so they are all of them.
fn accepted(trace: &Trace) -> usize {
    trace
        .status()
        .iter()
        .take_while(|status| FrameStatus::from_byte(**status).is_some_and(FrameStatus::executed))
        .count()
}

/// How the frames `checked` accepted differ from the same frames of `reference`; `None` when each
/// has the same time, output bits and warnings, and `checked` either refused a frame or has every
/// frame that `reference` has.
fn difference(reference: &Trace, checked: &Trace) -> Option<String> {
    let rows = accepted(checked);
    let kept = accepted(reference);
    if kept < rows {
        return Some(format!(
            "Checked accepted frame {kept}, which Reference refused"
        ));
    }
    // Only a refusal ends the Checked run early. Without one, a missing frame was never tried, and
    // nothing here may pass for accepted.
    let (all, tried) = (reference.rows(), checked.rows());
    if checked.refusals().is_empty() && tried != all {
        return Some(format!(
            "Checked ended after {tried} of {all} frames and refused none"
        ));
    }
    let time = |trace: &Trace, row: usize| trace.times().get(row).map(|t| t.to_bits());
    if let Some(row) = (0..rows).find(|&row| time(reference, row) != time(checked, row)) {
        return Some(format!("frame {row} has another time"));
    }
    // A run that refused its first frame fixed no output set.
    if rows > 0 {
        let (left, right) = (reference.outputs(), checked.outputs());
        if !left.iter().map(|(p, _)| p).eq(right.iter().map(|(p, _)| p)) {
            return Some("the output sets differ".to_owned());
        }
        for ((path, left), (_, right)) in left.iter().zip(right) {
            if let Some(row) = first_unequal(left, right, rows) {
                return Some(format!("{path} has another value at frame {row}"));
            }
        }
    }
    let warnings = |trace: &Trace| {
        let bound = u64::try_from(rows).unwrap_or(u64::MAX);
        trace
            .diagnostics()
            .partition_point(|warning| warning.frame < bound)
    };
    let (left, right) = (warnings(reference), warnings(checked));
    (reference.diagnostics()[..left] != checked.diagnostics()[..right])
        .then(|| "the warnings differ".to_owned())
}

/// The first of the leading `rows` cells that is not the same in both columns, a Real by its bits.
fn first_unequal(left: &TraceColumn, right: &TraceColumn, rows: usize) -> Option<usize> {
    fn first<T>(left: &[T], right: &[T], rows: usize, same: fn(&T, &T) -> bool) -> Option<usize> {
        (0..rows).find(|&row| match (left.get(row), right.get(row)) {
            (Some(left), Some(right)) => !same(left, right),
            _ => true,
        })
    }
    match (left, right) {
        (TraceColumn::Real(left), TraceColumn::Real(right)) => {
            first(left, right, rows, |a, b| a.to_bits() == b.to_bits())
        }
        (TraceColumn::Integer(left), TraceColumn::Integer(right)) => {
            first(left, right, rows, i64::eq)
        }
        (TraceColumn::Boolean(left), TraceColumn::Boolean(right)) => {
            first(left, right, rows, u8::eq)
        }
        (TraceColumn::Enum(left), TraceColumn::Enum(right)) => first(left, right, rows, u32::eq),
        _ => Some(0),
    }
}

#[cfg(test)]
#[path = "checked_run_tests.rs"]
pub(crate) mod tests;
