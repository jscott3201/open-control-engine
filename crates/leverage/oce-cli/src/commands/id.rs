//! `oce id`: the canonical content id of a CXF document or an authored sequence (content-id note
//! `docs/design/content-id.md`, "Mapping table for the library re-stamp"; GitHub issue #513).
//!
//! Stdout is the id (`oce_api::Engine::content_id`: `oce:canon1:` and 64 lowercase hex digits)
//! and one line feed, exit `0`. Anything that leaves the input without an id is exit `2` with the
//! `oce-report/1` report; the verb never answers `1`. `--json` prints the report in place of the
//! id line, with `content_id` and `form`.
//!
//! Order, the first refusal winning:
//!
//! 1. the form: `--from` when given; else stdin is `missing-from`; else CXF for a name ending in
//!    `.jsonld` or `.cxf.json` (tested before the `.json` rule, as `verify` reads a subject),
//!    text for `.oce`, wire for any other `.json`; else `unknown-form`;
//! 2. `--namespace` beside a CXF document is `namespace-needs-authored`: the flag names the
//!    namespace the emitter writes, and a CXF document is never rewritten;
//! 3. a bounded read: a CXF document at `oce_api::MAX_CXF_BYTES`, a text or wire file at its
//!    form's own limit, a file's size from its metadata before a byte is read;
//! 4. for a text or wire file, what `oce emit` does: the parse, the emitter under the
//!    `--namespace` rule, then both validation stages over the bytes emitted. An error finding is
//!    `not-loadable` with the findings in the report, an emitted document larger than an engine
//!    loads included (`document-too-large`, the finding `emit` reports); a malformed namespace
//!    is `invalid-namespace`. A warning finding (stage 2's `stage-zero-hold`, decision 14 as
//!    amended for issue #879) stops nothing: the id is printed, and the finding is in the
//!    report (`--json`, or the stderr rendering);
//! 5. a fresh engine loads the CXF bytes (`not-loadable`, with the engine's diagnostic codes)
//!    and names the loaded model.
//!
//! The report's `stages` is written only once a validation stage ran: never after a read, parse
//! or namespace refusal, and never for a CXF document.
//!
//! The id leaves the instance namespace out, so a namespace never moves it. Since issue #677 the
//! namespace rule refuses one with no scheme (`#` alone, which made every IRI relative) as
//! `invalid-namespace`, and stage 2 loads the bytes emitted under the namespace given
//! (`oce_author::emit_validated`), the bytes step 5 loads again; a namespace whose IRIs the
//! engine still refused would be a stage-2 finding, `not-loadable`.
//!
//! `oce check` (`check.rs`) runs steps 1 to 5 through the same functions ([`form_of`],
//! [`document`], [`load`]), so the two verbs agree on every input: `check` exits `0` exactly
//! when `id` does, and its `content_id` is the line `id` prints. [`document`] leaves the answer
//! to an authored file's error findings to its caller ([`Stop::Findings`]): `id` answers
//! `not-loadable` (exit `2`, it has no id to print), `check` exits `1` with `validate`'s report.

use std::ffi::OsStr;
use std::path::Path;

use oce_api::{ContentId, Engine, ExecutionMode, LoadReport};
use oce_author::{DOCUMENT_TOO_LARGE, EmitError, EmitOptions, Severity, Validated, emit_validated};
use serde_json::Value;

use super::Outcome;
use super::validate::record;
use crate::input::{self, Loaded};
use crate::report::{Facts, Report};
use crate::{Form, IdArgs, IdForm, Streams, codes};

/// A refusal: its code and a path-free detail.
type Refusal = (&'static str, String);

/// Run `id`.
pub(crate) fn run(args: &IdArgs, streams: &mut Streams<'_>) -> Outcome {
    let mut report = Report::new("id", Some(input::display_name(&args.file)));
    report.set("form", Value::Null);
    let form = match form_of(&args.file, args.from) {
        Ok(form) => form,
        Err((code, detail)) => {
            report.error(code, detail, None);
            return refused(report);
        }
    };
    report.set("form", Value::from(form_name(form)));
    let namespace = args.namespace.as_deref();
    let cxf = match document(&args.file, namespace, form, streams, &mut report) {
        Ok(cxf) => cxf,
        Err(stop) => {
            if let Stop::Findings { emitted } = stop {
                // Findings leave the sequence with no id: the refusal `id` has always given.
                let detail = if emitted {
                    "the sequence has error findings; it has no id"
                } else {
                    "the sequence has error findings; it was not emitted"
                };
                report.error(codes::NOT_LOADABLE, detail, None);
            }
            return refused(report);
        }
    };
    let id = match load(&cxf, "document") {
        Ok((_, _, id)) => id.to_string(),
        Err(refusal) => {
            refusal.record(&mut report, "input");
            return refused(report);
        }
    };
    report.set("content_id", Value::from(id.clone()));
    report.verdict(id.clone());
    if args.json {
        return Outcome::judged(report);
    }
    Outcome::document(report, format!("{id}\n").into_bytes())
}

/// The form of the input `file` names: `from` when given (`--from`), else read from the name.
pub(crate) fn form_of(file: &OsStr, from: Option<IdForm>) -> Result<IdForm, Refusal> {
    if let Some(form) = from {
        return Ok(form);
    }
    if input::is_stdin(file) {
        return Err((
            codes::MISSING_FROM,
            "reading stdin needs --from cxf, --from text or --from wire".to_owned(),
        ));
    }
    form_by_name(file).ok_or_else(|| {
        (
            codes::UNKNOWN_FORM,
            "the file name ends in none of .jsonld, .cxf.json (CXF), .oce (text) and .json \
             (wire); pass --from cxf, text or wire"
                .to_owned(),
        )
    })
}

/// The form a file's name gives, when it gives one: CXF for a name ending in `.jsonld` or
/// `.cxf.json` (tested before the `.json` rule), text for `.oce`, wire for any other `.json`.
/// `import -o` reads an output's name with this same function, so a file it agrees to write is
/// one this verb reads back in the form written, or declines to guess.
pub(crate) fn form_by_name(file: &OsStr) -> Option<IdForm> {
    let path = Path::new(file);
    let name = path
        .file_name()
        .map(OsStr::to_string_lossy)
        .unwrap_or_default();
    if name.ends_with(".jsonld") || name.ends_with(".cxf.json") {
        return Some(IdForm::Cxf);
    }
    match path.extension().and_then(OsStr::to_str) {
        Some("oce") => Some(IdForm::Text),
        Some("json") => Some(IdForm::Wire),
        _ => None,
    }
}

/// The form as a report spells it.
pub(crate) fn form_name(form: IdForm) -> &'static str {
    match form {
        IdForm::Cxf => "cxf",
        IdForm::Text => "text",
        IdForm::Wire => "wire",
    }
}

/// Why [`document`] gave no CXF bytes. The report already says why in both cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The authored file has error findings: they and `stages` are recorded, and no error is.
    Findings {
        /// Whether the emitter wrote a document whose stage 2 then found an error, rather than
        /// refusing one (a stage-1 error, or `document-too-large`).
        emitted: bool,
    },
    /// A refusal, recorded in the report as an error: a read, a parse, the namespace.
    Refused,
}

/// The CXF bytes an engine is given for the input `file` in `form`: a CXF document as read, or
/// the document a text or wire file emits under `namespace` once both validation stages found
/// no error in exactly those bytes (`oce_author::emit_validated`). Otherwise what stopped it is
/// recorded in `report` and returned.
pub(crate) fn document(
    file: &OsStr,
    namespace: Option<&str>,
    form: IdForm,
    streams: &mut Streams<'_>,
    report: &mut Report,
) -> Result<Vec<u8>, Stop> {
    let authored = match form {
        IdForm::Cxf => {
            if namespace.is_some() {
                report.error(
                    codes::NAMESPACE_NEEDS_AUTHORED,
                    "--namespace names what the emitter writes for a text or wire file; a CXF \
                     document is read as it is",
                    None,
                );
                return Err(Stop::Refused);
            }
            return read(file, oce_api::MAX_CXF_BYTES, streams, report);
        }
        IdForm::Text => Form::Text,
        IdForm::Wire => Form::Wire,
    };
    let bytes = read(file, input::limit(authored), streams, report)?;
    let loaded = Loaded {
        form: authored,
        bytes,
    };
    let parsed = input::parse(&loaded, report).ok_or(Stop::Refused)?;
    let mut options = EmitOptions::new();
    if let Some(namespace) = namespace {
        options = options.with_namespace(namespace);
    }
    let Validated {
        bytes: emitted,
        mut findings,
        ..
    } = match emit_validated(&parsed.sequence, &options) {
        Ok(validated) => validated,
        Err(EmitError::Invalid {
            0: mut findings, ..
        }) => {
            if let Some(spans) = &parsed.spans {
                spans.apply(&parsed.sequence, &mut findings);
            }
            record(report, &findings, false);
            return Err(Stop::Findings { emitted: false });
        }
        Err(EmitError::TooLarge { bytes, limit, .. }) => {
            // The finding `oce emit` reports for the same file, so the two reports agree.
            report.set("stages", Value::Array(vec![Value::from("author")]));
            report.finding_raw(
                DOCUMENT_TOO_LARGE,
                "sequence",
                &format!("the document is {bytes} bytes; an engine loads at most {limit}"),
                "author",
            );
            return Err(Stop::Findings { emitted: false });
        }
        Err(EmitError::InvalidNamespace {
            namespace, problem, ..
        }) => {
            report.error(
                codes::INVALID_NAMESPACE,
                format!("namespace `{namespace}` {problem}"),
                None,
            );
            return Err(Stop::Refused);
        }
        Err(other) => {
            report.error(
                codes::NOT_LOADABLE,
                format!("the sequence could not be emitted: {other}"),
                None,
            );
            return Err(Stop::Refused);
        }
    };
    if let Some(spans) = &parsed.spans {
        spans.apply(&parsed.sequence, &mut findings);
    }
    record(report, &findings, false);
    if findings.iter().any(|f| f.severity == Severity::Error) {
        return Err(Stop::Findings { emitted: true });
    }
    Ok(emitted)
}

/// Read the input, stdin or a file, at most `bound` bytes; a refusal is recorded in `report`.
fn read(
    file: &OsStr,
    bound: usize,
    streams: &mut Streams<'_>,
    report: &mut Report,
) -> Result<Vec<u8>, Stop> {
    input::read_named(file, bound, streams.stdin).map_err(|(code, detail)| {
        report.error(code, detail, None);
        Stop::Refused
    })
}

/// Why a CXF document has no id: the code, the detail and the engine's diagnostic codes.
pub(crate) struct Unnamed {
    code: &'static str,
    detail: String,
    diagnostic_codes: Vec<&'static str>,
}

impl Unnamed {
    /// Record the refusal about the input, or the side of a diff that failed.
    pub(crate) fn record(&self, report: &mut Report, at: &str) {
        let facts = Facts {
            diagnostic_codes: &self.diagnostic_codes,
            ..Facts::about(at)
        };
        report.error_at(self.code, self.detail.clone(), None, &facts);
    }
}

/// Load and name `cxf` under Reference; identity and inspection do not require a Checked host.
/// `subject` names the document in a load refusal.
pub(crate) fn load(cxf: &[u8], subject: &str) -> Result<(Engine, LoadReport, ContentId), Unnamed> {
    load_in_mode(cxf, subject, ExecutionMode::Reference)
}

/// Replay names the model loaded by the engine that will execute it.
pub(super) fn load_in_mode(
    cxf: &[u8],
    subject: &str,
    mode: ExecutionMode,
) -> Result<(Engine, LoadReport, ContentId), Unnamed> {
    let (engine, report, _) = load_edition(cxf, subject, mode)?;
    let id = content_id(&engine)?;
    Ok((engine, report, id))
}

/// Keep the durable projection when the caller must reconcile original and lowered links.
pub(super) fn load_edition(
    cxf: &[u8],
    subject: &str,
    mode: ExecutionMode,
) -> Result<(Engine, LoadReport, oce_api::LoadedModel), Unnamed> {
    let mut engine = Engine::with_execution_mode(mode);
    match engine.load_cxf(cxf) {
        Ok((report, edition)) => Ok((engine, report, edition)),
        Err(error) => Err(Unnamed {
            code: codes::NOT_LOADABLE,
            detail: format!("the engine refused to load the {subject}: {error}"),
            diagnostic_codes: error.all_diagnostics().map(|d| d.code.as_str()).collect(),
        }),
    }
}

/// The canonical content id of the model `engine` loaded (`no-content-id` if the facade cannot
/// name it, never expected).
pub(super) fn content_id(engine: &Engine) -> Result<ContentId, Unnamed> {
    engine.content_id().map_err(|error| Unnamed {
        code: codes::NO_CONTENT_ID,
        detail: format!("the loaded model has no content id: {error}"),
        diagnostic_codes: Vec::new(),
    })
}

/// A run that produced no id: exit `2`, the report on stdout.
fn refused(mut report: Report) -> Outcome {
    report.verdict("refused: no content id");
    Outcome::judged(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_comes_from_the_flag_then_the_name_cxf_before_wire() {
        let form = |file: &str, flag| form_of(OsStr::new(file), flag).map_err(|e| e.0);
        assert_eq!(form("rule.cxf.jsonld", None), Ok(IdForm::Cxf));
        assert_eq!(form("rule.jsonld", None), Ok(IdForm::Cxf));
        assert_eq!(form("rule.cxf.json", None), Ok(IdForm::Cxf));
        assert_eq!(form("dir/rule.cxf.json", None), Ok(IdForm::Cxf));
        assert_eq!(form("rule.json", None), Ok(IdForm::Wire));
        assert_eq!(form("rule.oce", None), Ok(IdForm::Text));
        assert_eq!(form("rule.json", Some(IdForm::Cxf)), Ok(IdForm::Cxf));
        assert_eq!(form("rule.cxf.json", Some(IdForm::Wire)), Ok(IdForm::Wire));
        assert_eq!(form("rule.txt", Some(IdForm::Text)), Ok(IdForm::Text));
        for file in [
            "rule",
            "rule.txt",
            "rule.OCE",
            "rule.JSONLD",
            ".oce",
            "dir/",
        ] {
            assert_eq!(form(file, None), Err(codes::UNKNOWN_FORM), "{file}");
        }
    }

    #[test]
    fn stdin_has_no_name_to_read_a_form_from() {
        let stdin = OsStr::new("-");
        assert_eq!(
            form_of(stdin, None).map_err(|e| e.0),
            Err(codes::MISSING_FROM)
        );
        for from in [IdForm::Cxf, IdForm::Text, IdForm::Wire] {
            assert_eq!(form_of(stdin, Some(from)), Ok(from));
        }
    }

    #[test]
    fn a_document_the_engine_refuses_carries_the_engines_codes() {
        let Err(refusal) = load(b"{}", "document") else {
            panic!("an empty object is no CXF document")
        };
        assert_eq!(refusal.code, codes::NOT_LOADABLE);
        assert!(refusal.detail.starts_with("the engine refused to load"));
        let Err(junk) = load(b"\xff\x00", "document") else {
            panic!("junk is no CXF document")
        };
        assert_eq!(junk.code, codes::NOT_LOADABLE);
    }

    #[test]
    fn a_missing_id_is_reported_at_the_input_or_the_failed_diff_side() {
        let engine = Engine::new();
        let cause = engine.content_id().unwrap_err();
        let Err(refusal) = content_id(&engine) else {
            panic!("an unloaded engine has no id")
        };
        for (verb, at) in [("id", "input"), ("diff", "base"), ("diff", "head")] {
            let mut report = Report::new(verb, None);
            refusal.record(&mut report, at);
            let json: Value = serde_json::from_str(&report.to_json(false)).unwrap();
            let error = &json["errors"][0];
            assert_eq!(error["code"], codes::NO_CONTENT_ID);
            assert_eq!(error["at"], at);
            assert_eq!(
                error["detail"],
                format!("the loaded model has no content id: {cause}")
            );
        }
    }
}
