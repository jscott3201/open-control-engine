//! The closed kebab-case tables `oce-verify` owns for refusals it did not make (vectors note,
//! decision 25 and "Error codes"): the class of an engine-refused frame, the cause of a replay
//! that ended in an error, and the class of a refused parameter edit.
//!
//! Each table is a function and a pinned list constant. The source types are
//! `#[non_exhaustive]`, so every match has a last arm for a case this version does not name, and
//! `oce-cli`'s `public_errors_and_reports` test holds that each case of `oce-replay` is named, in
//! the match or in that test's list of the cases that share the last arm. No spelling is a Rust
//! variant name, and none moves when a variant is renamed.

use oce_api::ParamRefusalCause;
use oce_replay::{EngineRefusal, ReplayError};

/// The class spellings of [`EngineRefusal`], in its declaration (tag) order: the `refusal` of a
/// `frame-refused` failure record.
pub const ENGINE_REFUSAL_CLASSES: &[&str] = &[
    "input-type",
    "input-non-finite",
    "input-domain",
    "non-finite-time",
    "time-out-of-range",
    "time-regression",
    "non-finite-time-step",
    "model-time-unrepresentable",
    "run",
    "numeric",
    "warning-storage",
];

/// Classes a reference execution can report, in tag order. Commissioning and vector
/// verification load their own reference engines; checked-only replay classes are not CLI codes.
pub const REFERENCE_ENGINE_REFUSAL_CLASSES: &[&str] = ENGINE_REFUSAL_CLASSES
    .split_at(EngineRefusal::Numeric.tag() as usize)
    .0;

/// The kebab-case class of an engine refusal (decision 25), from [`ENGINE_REFUSAL_CLASSES`]. A
/// class that a later `oce-replay` adds is `unclassified`; the one this version is built with has
/// none.
#[must_use]
pub const fn engine_refusal_class(refusal: EngineRefusal) -> &'static str {
    match refusal {
        EngineRefusal::InputType => "input-type",
        EngineRefusal::InputNonFinite => "input-non-finite",
        EngineRefusal::InputDomain => "input-domain",
        EngineRefusal::NonFiniteTime => "non-finite-time",
        EngineRefusal::TimeOutOfRange => "time-out-of-range",
        EngineRefusal::TimeRegression => "time-regression",
        EngineRefusal::NonFiniteTimeStep => "non-finite-time-step",
        EngineRefusal::ModelTimeUnrepresentable => "model-time-unrepresentable",
        EngineRefusal::Run => "run",
        EngineRefusal::Numeric => "numeric",
        EngineRefusal::WarningStorage => "warning-storage",
        _ => "unclassified",
    }
}

/// The cause of a replay error, from [`crate::REPLAY_FAILURE_CAUSES`]. A coverage refusal never
/// reaches here: it is `window-uncovered`, its own code.
pub(crate) fn replay_failure_cause(error: &ReplayError) -> &'static str {
    match error {
        ReplayError::TraceTooLarge { .. } => "trace-too-large",
        ReplayError::OutputSetChanged { .. } => "output-set-changed",
        ReplayError::GridNotIncreasing { .. } => "grid-not-increasing",
        ReplayError::Source { .. } => "source",
        // Everything `Replay::new` refuses, a facade setup call refused (`Engine`), and every
        // error the table does not name: the run could not be set up or continued.
        _ => "engine-setup",
    }
}

/// The class of what is wrong with a parameter edit of the subject, from
/// [`crate::PARAM_REFUSAL_CLASSES`], or `None` for a cause that is not about the edited values (it
/// is then `engine-setup`): the edits are resolved against the subject's own parameters, each once.
pub(crate) fn param_refusal_class(cause: ParamRefusalCause) -> Option<&'static str> {
    match cause {
        ParamRefusalCause::Range => Some("param-range"),
        ParamRefusalCause::Type => Some("param-type"),
        ParamRefusalCause::Structural => Some("param-structural"),
        _ => None,
    }
}

/// The cause of a mutant's refusal of an edit the subject admits, from
/// [`crate::MUTANT_PARAM_REFUSAL_CAUSES`] (owner ruling of 2026-11-11): the subject's three
/// classes, and `param-path-unknown` for a parameter the mutant does not have, spelled as the bind
/// code for a key that names no parameter. `None` for any other cause (`engine-setup`).
pub(crate) fn mutant_param_refusal_cause(cause: ParamRefusalCause) -> Option<&'static str> {
    match cause {
        ParamRefusalCause::UnknownPath => Some("param-path-unknown"),
        other => param_refusal_class(other),
    }
}

#[cfg(test)]
#[path = "refusal_classes_tests.rs"]
mod tests;
