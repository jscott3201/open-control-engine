//! A scenario's parameter edits applied on a fresh engine, in one step (vectors note, decision
//! 14): tried at bind for every scenario before any frame runs, then applied again to the
//! scenario's own engine when it runs, with the same result.
//!
//! The edits go to [`Engine::set_params`] as one list, inside one halt, and then `resume`. The
//! engine judges only the values that hold once every edit is made, as a load of the subject with
//! these values would, so a table is refused exactly when a load refuses it. No edit is judged on
//! its way, and the order of the list decides nothing.
//!
//! **What it costs.** The engine judges each block that the list touches once, whatever the
//! number of its edits, and the report and `resume` check the parameters of the document once
//! each. That stays within twice the load of the document that the budget charges for each
//! application ([`crate::budget`]), so the budget bounds it.
//!
//! **A refusal** gives every cause that the engine can tell ([`oce_api::RefusedParams`]). The
//! error carries the class and the path of the first one in path order. For edits of one block that
//! are refused together, that path is only a place to start: the first of the edits at fault. The
//! detail gives the text of each cause, and of every finding about the values of one block, up to
//! [`TEXTS`] of them, and then the number of the others.

use oce_api::{Diagnostic, Engine, OcError, ParamRefusalCause, quoted_identifier};

use crate::bind::setup_failed;
use crate::receipt::ReceiptValue;
use crate::refusal_classes::{mutant_param_refusal_cause, param_refusal_class};
use crate::verify_error::{VerifyError, VerifyErrorKind};

/// The errors whose text the detail of one refusal gives; the others are counted.
const TEXTS: usize = 8;

/// Apply `edits` (canonical path and typed value, sorted by path bytes) to the subject's
/// `engine` as the module documentation says; nothing happens for no edits. `subject` names the
/// scenario in a refusal.
///
/// # Errors
/// `param-refused` with the class and the path of the first cause when the engine refuses the
/// values; `replay-failed` with the cause `engine-setup` when the halt, the resume or a refusal
/// not about the values fails.
pub(crate) fn apply(
    engine: &mut Engine,
    edits: &[(&str, ReceiptValue)],
    subject: &str,
) -> Result<(), VerifyError> {
    change(engine, edits, subject, param_refusal_class).map_err(|refusal| match refusal {
        Refusal::Setup(error) => error,
        Refusal::Edits(causes) => causes.into_error(
            VerifyErrorKind::ParamRefused,
            subject,
            "the engine refuses the edits, judged by the values that hold after all of them \
             (decision 14)",
        ),
    })
}

/// Apply `edits`, the effective edits of the scenario `scenario`, to the `engine` of the mutant
/// `mutant` (its listed path) in the same way. The edits were resolved against the subject's
/// parameters, so the mutant may lack one: that is a refusal too.
///
/// # Errors
/// `mutant-param-refused` with the cause (one of [`crate::MUTANT_PARAM_REFUSAL_CAUSES`]) and the
/// path of the first cause when the engine refuses the edits; `replay-failed` with the cause
/// `engine-setup` as for [`apply`].
pub(crate) fn apply_to_mutant(
    engine: &mut Engine,
    edits: &[(&str, ReceiptValue)],
    subject: &str,
    mutant: &str,
    scenario: &str,
) -> Result<(), VerifyError> {
    change(engine, edits, subject, mutant_param_refusal_cause).map_err(|refusal| match refusal {
        Refusal::Setup(error) => error,
        Refusal::Edits(causes) => causes.into_error(
            VerifyErrorKind::MutantParamRefused,
            subject,
            &format!(
                "mutant `{mutant}` refuses the edits that the subject admits (scenario \
                 `{scenario}`)"
            ),
        ),
    })
}

/// Why the edits were not made.
enum Refusal {
    /// The engine refuses the values.
    Edits(Causes),
    /// A facade call refused for a reason that is not about the values.
    Setup(VerifyError),
}

/// One cause: the class the caller gives it, its first parameter in path order, and its errors.
struct Cause {
    class: &'static str,
    path: String,
    /// The engine's sentence, which has the first finding, and then every other finding.
    texts: Vec<String>,
}

impl Cause {
    fn new(class: &'static str, path: &str, sentence: String, findings: &[Diagnostic]) -> Self {
        // Cut to the length at which the engine cuts the finding in its sentence.
        let others = findings.iter().skip(1);
        let others = others.map(|finding| quoted_identifier(&finding.message));
        Self {
            class,
            path: path.to_owned(),
            texts: std::iter::once(sentence).chain(others).collect(),
        }
    }
}

/// Every cause of a refusal, in the order of their first paths. Never empty.
struct Causes {
    first: Cause,
    others: Vec<Cause>,
    /// Causes past the engine's own limit on the size of an error, counted by their parameters.
    unlisted: usize,
}

impl Causes {
    fn into_error(self, kind: VerifyErrorKind, subject: &str, what: &str) -> VerifyError {
        let causes = || std::iter::once(&self.first).chain(&self.others);
        let texts: Vec<&str> = causes()
            .flat_map(|cause| cause.texts.iter().map(String::as_str))
            .take(TEXTS)
            .collect();
        let mut detail = format!("{what}: {}", texts.join("; "));
        let more = causes().map(|cause| cause.texts.len()).sum::<usize>() - texts.len();
        if more > 0 {
            detail.push_str(&format!("; and {more} more errors"));
        }
        if self.unlisted > 0 {
            detail.push_str(&format!("; and {} more parameters", self.unlisted));
        }
        VerifyError::new(kind, subject, detail)
            .with_path(self.first.path)
            .with_cause(self.first.class)
    }
}

/// Halt, make every edit in one call, resume. `classify` names the causes that are about the
/// edits; any other refusal is `Setup`.
fn change(
    engine: &mut Engine,
    edits: &[(&str, ReceiptValue)],
    subject: &str,
    classify: fn(ParamRefusalCause) -> Option<&'static str>,
) -> Result<(), Refusal> {
    if edits.is_empty() {
        return Ok(());
    }
    let setup = |call: &str, error: &OcError| Refusal::Setup(setup_failed(subject, call, error));
    engine
        .halt()
        .map_err(|error| setup("the parameter halt", &error))?;
    let changes: Vec<_> = edits
        .iter()
        .map(|(path, value)| (*path, value.engine_value()))
        .collect();
    // The advisory findings about the edited values are not part of a receipt: it records those of
    // the load (`load_warnings`).
    engine.set_params(&changes).map(drop).map_err(|error| {
        causes(&error, classify)
            .map_or_else(|| setup("the parameter edits", &error), Refusal::Edits)
    })?;
    engine
        .resume()
        .map(drop)
        .map_err(|error| setup("the parameter resume", &error))
}

/// The causes of `error`, a refusal of `set_params`, or `None` when one of them has no class.
fn causes(
    error: &OcError,
    classify: fn(ParamRefusalCause) -> Option<&'static str>,
) -> Option<Causes> {
    let (mut listed, unlisted) = match error {
        OcError::ParamsRefused {
            source: refused, ..
        } => {
            let listed: Option<Vec<Cause>> = refused
                .refusals()
                .map(|refusal| {
                    Some(Cause::new(
                        classify(refusal.cause)?,
                        // The list is in path order, and so are the paths of a cause.
                        refusal.paths.first()?,
                        refusal.to_string(),
                        refusal.findings,
                    ))
                })
                .collect();
            (listed?, refused.omitted())
        }
        // A list of one edit is refused as the single edit.
        single => {
            let (cause, path) = match single {
                OcError::UnknownPoint { path, .. } => (ParamRefusalCause::UnknownPath, path),
                OcError::ParamType { path, .. } => (ParamRefusalCause::Type, path),
                OcError::ParamStructural { path, .. } => (ParamRefusalCause::Structural, path),
                OcError::ParamRange { path, .. } => (ParamRefusalCause::Range, path),
                _ => return None,
            };
            let sentence = single.to_string();
            let only = Cause::new(classify(cause)?, path, sentence, single.diagnostics());
            (vec![only], 0)
        }
    };
    listed.sort_by(|left, right| left.path.cmp(&right.path));
    let mut listed = listed.into_iter();
    Some(Causes {
        first: listed.next()?,
        others: listed.collect(),
        unlisted,
    })
}

#[cfg(test)]
#[path = "parameters_tests.rs"]
mod tests;
