//! The validator (authoring note, "Validator"; decision 4).
//!
//! Validation runs in two stages. **Stage 1** ([`Stage::Author`], [`validate_author_side`]) judges
//! the model against the catalog alone: names, the sequence shape, connection syntax and
//! endpoints, class and parameter lookup, parameter kinds and catalog rules, unit suffixes against
//! declared units (through `oce-vocab`), references, arity and port names, duplicates,
//! enumeration types and members, boundary bounds, records, origins and `derived_from` syntax.
//! **Stage 2**
//! ([`Stage::Engine`], the `engine` module) runs only when stage 1 found no error: emit, load in a
//! throwaway engine and map each engine diagnostic back onto the model, every engine warning
//! becoming an error finding (decision 14) except a warning about a configuration CDL admits,
//! which stays a warning finding that refuses nothing (decision 14 as amended for issue #879:
//! `stage-zero-hold`). [`validate()`] runs both stages.
//!
//! Every finding carries an exact code string. [`STAGE_ONE_CODES`] lists the stage-1 codes;
//! a code the engine also uses has the engine's [`oce_api::DiagCode`] spelling. The returned list is
//! sorted by the subject's authored position, then code, then detail, and deduplicated, so it is
//! a pure function of the model.

mod blocks;
mod bounds;
pub(crate) mod catalog;
mod connections;
mod declarations;
mod engine;
mod engine_severity;
mod index;
pub(crate) mod members;
mod names;
pub(crate) use names::exact_as_real;
mod semantic;
mod suffixes;

pub use engine::{DOCUMENT_TOO_LARGE, LOAD_FAILED};
pub use names::MAX_EXACT_INTEGER;
pub use semantic::MAX_SEMANTIC_FIELD_BYTES;
pub(crate) use semantic::boundary_problems as boundary_syntax_problems;

use std::fmt;

use oce_api::ClassPorts;

use crate::counted::compared;
use crate::emit::{EmitError, EmitOptions, write};
use crate::location::Location;
use crate::model::Sequence;

pub use codes::*;

/// The finding code strings.
mod codes {
    /// No blocks: a sequence must contain at least one (pre-empts the engine's
    /// `malformed-document`).
    pub const EMPTY_SEQUENCE: &str = "empty-sequence";
    /// An invalid identifier, reserved word, keyword or overlong qualified diagnostic identity.
    pub const INVALID_NAME: &str = "invalid-name";
    /// A name is declared twice across parameters, inputs, outputs and blocks.
    pub const DUPLICATE_NAME: &str = "duplicate-name";
    /// A block's class path is not a registered class (the engine's code).
    pub const CLASS_NOT_FOUND: &str = "class-not-found";
    /// A block's class is an engine-reserved lowering identity.
    pub const CLASS_NOT_AUTHORABLE: &str = "class-not-authorable";
    /// An assignment names no parameter of the block's class (the engine's load gate refuses such
    /// a name under the same code, issue #748).
    pub const UNKNOWN_PARAMETER: &str = "unknown-parameter";
    /// An assignment names a parameter no author may set (reserved classes only).
    pub const PARAMETER_NOT_SETTABLE: &str = "parameter-not-settable";
    /// A block assigns one parameter twice (the class rules' code; in an emitted document the engine
    /// sees the repeated node as `duplicate-id`).
    pub const DUPLICATE_PARAMETER: &str = "duplicate-parameter";
    /// A required parameter is not assigned (the engine's code).
    pub const MISSING_REQUIRED_PARAMETER: &str = "missing-required-parameter";
    /// A value's kind does not fit the parameter (the engine's code).
    pub const PARAMETER_KIND_MISMATCH: &str = "parameter-kind-mismatch";
    /// A value breaks a catalog rule, widths included (the engine's code).
    pub const PARAMETER_OUT_OF_RANGE: &str = "parameter-out-of-range";
    /// A Real value, or one that a block works out from it or runs on in its place, is NaN or
    /// infinite (the engine's code).
    pub const NON_FINITE_PARAMETER: &str = "non-finite-parameter";
    /// A text-form unit suffix the parameter it is written on cannot take: one that does not
    /// reduce to the block parameter's declared unit (`delayTime = 5 K`), a scaled one (`1 h`)
    /// on a parameter that declares no unit or on a sequence parameter, or one that is no unit
    /// expression. Author-only: the suffix never reaches the engine (vocabulary note decision
    /// 14, ruling 6; issue #501).
    pub const UNIT_SUFFIX_MISMATCH: &str = "unit-suffix-mismatch";
    /// An enumeration member is not a member of the parameter's type (the engine refuses the same
    /// value as `grounding-failed`).
    pub const UNKNOWN_ENUM_LITERAL: &str = "unknown-enum-literal";
    /// A sequence parameter's type names no enumeration, or names a constant package, which is
    /// never a parameter type (the engine's code, raised for an unknown G36 type).
    pub const UNKNOWN_ENUM_TYPE: &str = "unknown-enum-type";
    /// A reference names no sequence parameter.
    pub const UNKNOWN_PARAMETER_REFERENCE: &str = "unknown-parameter-reference";
    /// A connection endpoint is not `name` or `block.port` with identifier parts.
    pub const MALFORMED_CONNECTION: &str = "malformed-connection";
    /// A connection source is neither a boundary input nor a block's output.
    pub const UNKNOWN_SOURCE: &str = "unknown-source";
    /// A connection target is neither a boundary output nor a block's input.
    pub const UNKNOWN_TARGET: &str = "unknown-target";
    /// A connection names a port the block, as configured, does not have on that side.
    pub const UNKNOWN_PORT: &str = "unknown-port";
    /// A boundary attribute, source identity or semantic record is malformed.
    pub const INVALID_SEMANTIC_POINT: &str = "invalid-semantic-point";
    /// A boundary bound the boundary cannot take: a bound on a Boolean boundary, a Real literal on
    /// an Integer boundary, or an Integer above 2^53 in magnitude on a Real boundary (pre-empts the
    /// engine's `malformed-document` or `grounding-failed`).
    pub const INVALID_BOUND: &str = "invalid-bound";
    /// A boundary bound is NaN or infinite (the engine's code).
    pub const NON_FINITE_BOUND: &str = "non-finite-bound";
    /// A boundary's `min` exceeds its `max` (the engine's code).
    pub const CROSSED_BOUNDS: &str = "crossed-bounds";
    /// The `derived_from` provenance id is malformed.
    pub const INVALID_PROVENANCE_ID: &str = "invalid-provenance-id";
    /// Two connections drive one block input or boundary output. Stage 1 refuses a target the
    /// connection list repeats; the engine's own `single-assignment` covers the rest in stage 2
    /// (it refuses every double-driver shape since GitHub #477).
    pub const SINGLE_ASSIGNMENT: &str = "single-assignment";
    /// A declaration's guard cannot be expressed or typed in its sequence scope.
    pub const INVALID_GUARD: &str = "invalid-guard";
    /// Cumulative constructed words or scalar ports exceeded the sequence budget.
    pub const RESOURCE_LIMIT_EXCEEDED: &str = "resource-limit-exceeded";

    /// Every stage-1 code, in the order of the authoring note's table.
    pub const STAGE_ONE_CODES: &[&str] = &[
        EMPTY_SEQUENCE,
        INVALID_NAME,
        DUPLICATE_NAME,
        CLASS_NOT_FOUND,
        CLASS_NOT_AUTHORABLE,
        UNKNOWN_PARAMETER,
        PARAMETER_NOT_SETTABLE,
        DUPLICATE_PARAMETER,
        MISSING_REQUIRED_PARAMETER,
        PARAMETER_KIND_MISMATCH,
        PARAMETER_OUT_OF_RANGE,
        NON_FINITE_PARAMETER,
        UNIT_SUFFIX_MISMATCH,
        UNKNOWN_ENUM_LITERAL,
        UNKNOWN_ENUM_TYPE,
        UNKNOWN_PARAMETER_REFERENCE,
        MALFORMED_CONNECTION,
        UNKNOWN_SOURCE,
        UNKNOWN_TARGET,
        UNKNOWN_PORT,
        INVALID_SEMANTIC_POINT,
        crate::IO_SETTINGS,
        INVALID_BOUND,
        NON_FINITE_BOUND,
        CROSSED_BOUNDS,
        INVALID_PROVENANCE_ID,
        SINGLE_ASSIGNMENT,
        INVALID_GUARD,
        RESOURCE_LIMIT_EXCEEDED,
    ];
}

/// The two validation stages (decision 4).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// Stage 1: the model and the catalog alone ([`validate_author_side`]).
    Author,
    /// Stage 2: emit, load in a throwaway engine and map the diagnostics back
    /// ([`validate()`]; findings with [`Origin::Engine`]).
    Engine,
}

/// How serious a finding is. Every stage-1 finding is an error; stage 2 turns every engine
/// warning into an error too (decision 14), except a warning about a configuration CDL admits,
/// which stays a warning (decision 14 as amended for issue #879; today only `stage-zero-hold`).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The sequence is wrong; it must not be emitted.
    Error,
    /// Advice: reported, and the sequence is still emitted and loads.
    Warning,
}

/// Who found it.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// The authoring layer (stage 1).
    Author,
    /// The engine (stage 2).
    Engine,
}

/// One validation finding.
///
/// Equality compares every field, including one callers cannot read: the position in the
/// authored model the validator reported the finding at (the element [`crate::SourceMap::apply`]
/// places it on). So two findings that print and serialise alike, about two declarations of one
/// name, are not equal.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// Structured cause when a boundary record failed the shared codec.
    pub record: Option<crate::RecordFault>,
    /// Checked engineering fault, with its original subject and field.
    pub io: Option<crate::IoFault>,
    /// The exact code (`duplicate-name`, …): a stage-1 code ([`STAGE_ONE_CODES`]), an engine
    /// `DiagCode` spelling passed through verbatim by stage 2, or [`LOAD_FAILED`] /
    /// [`DOCUMENT_TOO_LARGE`].
    pub code: &'static str,
    /// Its severity.
    pub severity: Severity,
    /// The model path it concerns: `sequence` (the sequence itself), `derived_from`, a declared
    /// name (`dTHys`, `TOut`, `hys`), an assignment (`hys.uHigh`) or a connection
    /// (`connection[2]`).
    pub subject: String,
    /// The text location, when the input was text. [`crate::validate_text`] fills it from the
    /// subject-to-location map built while parsing ([`crate::SourceMap`]); [`validate()`] on a
    /// model (from the wire form or the builder) leaves it `None`.
    pub span: Option<Location>,
    /// What is wrong, in the author's terms.
    pub detail: String,
    /// Who found it.
    pub origin: Origin,
    /// Where the subject sits in the authored model: the first key of the list's order and, with
    /// the subject, the element [`crate::SourceMap::apply`] places the finding on. A subject can
    /// name several elements (a declaration named like a header word, `sequence` or
    /// `derived_from`, or a name declared twice); the anchor says which one the finding is about.
    pub(crate) anchor: Anchor,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {}: {}", self.code, self.subject, self.detail)
    }
}

/// Where a subject sits in the authored model (crate-private); findings sort by it first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Anchor {
    Sequence,
    DerivedFrom,
    Param(usize),
    Input(usize),
    Output(usize),
    /// A block, then (`Some(j)`) its assignment `j`.
    Block(usize, Option<usize>),
    Port(usize, usize),
    Connection(usize),
}

/// The findings of one run, before ordering.
#[derive(Default)]
pub(crate) struct Findings {
    items: Vec<Finding>,
}

impl Findings {
    /// Record an author-side error.
    pub(crate) fn error(
        &mut self,
        position: Anchor,
        code: &'static str,
        subject: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.items.push(Finding {
            record: None,
            io: None,
            code,
            severity: Severity::Error,
            subject: subject.into(),
            span: None,
            detail: detail.into(),
            origin: Origin::Author,
            anchor: position,
        });
    }

    pub(crate) fn evidence(
        &mut self,
        anchor: Anchor,
        subject: String,
        problem: crate::EvidenceError,
    ) {
        let detail = problem.to_string();
        let (record, io) = match problem {
            crate::EvidenceError::Invalid { .. } => (None, None),
            crate::EvidenceError::Record { source: error } => (Some(error), None),
            crate::EvidenceError::Io { source: error } => (None, Some(error)),
        };
        self.push(Finding {
            record,
            anchor,
            subject,
            detail,
            code: if io.is_some() {
                crate::IO_SETTINGS
            } else {
                INVALID_SEMANTIC_POINT
            },
            io,
            severity: Severity::Error,
            span: None,
            origin: Origin::Author,
        });
    }

    /// Record a finding as it is, its anchor included.
    pub(crate) fn push(&mut self, finding: Finding) {
        self.items.push(finding);
    }

    pub(crate) fn finish(mut self) -> Vec<Finding> {
        self.items.sort_by(|a, b| {
            compared();
            (a.anchor, a.code, &a.detail, &a.subject)
                .cmp(&(b.anchor, b.code, &b.detail, &b.subject))
        });
        self.items.dedup();
        self.items
    }
}

/// Validate a sequence: stage 1 ([`validate_author_side`]), then, only when stage 1 found no
/// error, stage 2 — emit, load in a throwaway engine and map every engine diagnostic back onto the
/// model ([`Stage::Engine`]). Deterministic; the result is sorted by authored position, then code,
/// then detail, and deduplicated. Never panics and never touches an engine the caller owns.
#[must_use]
pub fn validate(sequence: &Sequence) -> Vec<Finding> {
    let (findings, ports) = author_side_with_ports(sequence, sequence.namespace());
    if findings.iter().any(|f| f.severity == Severity::Error) {
        return findings;
    }
    let mut all = findings;
    all.extend(engine::check(sequence, &ports));
    all
}

/// What [`emit_validated`] wrote, and what both stages found in exactly those bytes.
#[must_use = "the result can hold warnings, and errors that forbid the use of `bytes`: read `findings`"]
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validated {
    /// The flat CXF document, emitted under the caller's [`EmitOptions`]: the bytes stage 2
    /// loaded, byte for byte.
    pub bytes: Vec<u8>,
    /// Every finding of both stages, in [`validate()`]'s order. Stage 1 found no error (the
    /// emitter refuses otherwise), so an error finding here is stage 2's: the engine refused the
    /// bytes or warned about them, and they must not be used as an accepted document. A warning
    /// finding (`stage-zero-hold`) is advice: the bytes loaded and may be used.
    pub findings: Vec<Finding>,
}

/// Emit `sequence` under `options` and run both validation stages over the document written:
/// stage 1, then stage 2 loading **exactly the returned bytes** in a throwaway engine and mapping
/// each diagnostic back by the namespace of `options` (issue #677).
///
/// [`validate()`] judges the emission under [`EmitOptions::default`]; this judges the caller's.
/// A different namespace can push a qualified identity past the 512-byte stage-1 limit
/// (`invalid-name`) or change whether the emitted document fits the size bound. A caller that writes
/// the bytes it emits (the `oce emit` verb) uses this, so it never writes a document stage 2 did
/// not load.
///
/// # Errors
///
/// What [`emit`](fn@crate::emit) refuses, in its order: [`EmitError::InvalidNamespace`],
/// [`EmitError::Invalid`] with every stage-1 finding, and [`EmitError::TooLarge`]. Never panics.
pub fn emit_validated(sequence: &Sequence, options: &EmitOptions) -> Result<Validated, EmitError> {
    let namespace = options.resolve(sequence)?;
    let (findings, ports) = author_side_with_ports(sequence, namespace);
    if findings.iter().any(|f| f.severity == Severity::Error) {
        return Err(EmitError::Invalid { findings });
    }
    let bytes = write(sequence, namespace, &ports)?;
    let mut all = findings;
    all.extend(engine::judge(sequence, &bytes, namespace));
    Ok(Validated {
        bytes,
        findings: all,
    })
}

/// Stage 1: judge the model against the catalog using the default instance namespace.
/// Qualified identities must fit the reader's 512-byte diagnostic budget.
/// The first block past [`oce_api::ClassPortsBudget`] ends the pass with
/// [`RESOURCE_LIMIT_EXCEEDED`]. Earlier checks stand; dependent checks are skipped.
/// Pure, deterministic and panic-free; the
/// result is sorted by authored position, then code, then detail, and deduplicated.
#[must_use]
pub fn validate_author_side(sequence: &Sequence) -> Vec<Finding> {
    author_side_with_ports(sequence, sequence.namespace()).0
}

/// Stage 1, also returning each block's resolved ports: `Some` where the class and every
/// assignment passed the author-side checks, `None` otherwise. The emitter names port nodes from
/// these, so it never resolves a block's interface by a second route.
pub(crate) fn author_side_with_ports(
    sequence: &Sequence,
    namespace: &str,
) -> (Vec<Finding>, Vec<Option<ClassPorts>>) {
    let mut findings = Findings::default();
    let declared = index::Declared::new(sequence);
    names::check(sequence, &mut findings);
    if let Err((anchor, subject, problem)) = sequence.check_evidence() {
        let mut problem = problem;
        if let crate::EvidenceError::Record { source: error } = &mut problem {
            error.subject = format!("{namespace}{}.{subject}", sequence.qualified_name());
        }
        if let crate::EvidenceError::Io { source: error } = &mut problem {
            let mut id = format!("{namespace}{}", sequence.qualified_name());
            if anchor != Anchor::Sequence {
                id.push('.');
                id.push_str(&subject);
            }
            error.subject = oce_api::quoted_identifier(&id);
        }
        findings.evidence(anchor, subject, problem);
    }
    let Ok(resolved) = blocks::check(sequence, &declared, &mut findings) else {
        return (findings.finish(), Vec::new());
    };
    let ports: Vec<Option<index::Ports<'_>>> = resolved
        .iter()
        .map(|ports| ports.as_ref().map(index::Ports::new))
        .collect();
    declarations::check(sequence, &declared, &ports, &mut findings);
    connections::check(sequence, &declared, &ports, &mut findings);
    drop(ports);
    if !findings.items.iter().any(|f| f.severity == Severity::Error) {
        names::check_identities(sequence, namespace, &resolved, &mut findings);
    }
    (findings.finish(), resolved)
}
