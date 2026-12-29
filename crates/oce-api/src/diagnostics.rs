//! Immutable producer-stage evidence, independent of mutable legacy reports.

use oce_diag::{Diagnostic, DiagnosticList, ReplacedValue};
use std::cmp::Ordering;

use crate::{ExportReport, LoadReport, OcError};

/// Revision of receipt fields and the message-independent machine ordering.
pub const DIAGNOSTIC_SCHEMA_REVISION: u32 = 1;

/// Producer operation at which evidence was emitted or a terminal failure occurred.
///
/// These are facade pipeline boundaries; CXF import includes the resolver's internal passes.
/// Ranks are explicit and do not derive from code strings or diagnostic prose.
///
/// ```compile_fail,E0004
/// use oce_api::DiagnosticStage::{self, *};
/// fn inspect(value: DiagnosticStage) {
///     match value {
///         Import | AttributeUnification | Validation | Instantiation | Schedule
///         | Semantics | Projection | Export => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_api::DiagnosticStage::{self, *};
/// fn inspect(value: DiagnosticStage) {
///     match value {
///         Import | AttributeUnification | Validation | Instantiation | Schedule
///         | Semantics | Projection | Export => (),
///         _ => (),
///     }
/// }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticStage {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// CXF parse and resolution.
    Import,
    /// Connector attribute unification.
    AttributeUnification,
    /// Structural/type/parameter validation.
    Validation,
    /// Native block instantiation.
    Instantiation,
    /// Graph schedule construction.
    Schedule,
    /// Effective semantic metadata resolution.
    Semantics,
    /// Resolved-model projection into plain data.
    Projection,
    /// CXF emitted-document export.
    Export,
}

impl DiagnosticStage {
    /// Stable rank used by receipt machine ordering: the eight stages in pipeline order, 0 to 7.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Import => 0,
            Self::AttributeUnification => 1,
            Self::Validation => 2,
            Self::Instantiation => 3,
            Self::Schedule => 4,
            Self::Semantics => 5,
            Self::Projection => 6,
            Self::Export => 7,
        }
    }
}

/// Facade-owned diagnostic severity; codes remain extensible strings.
///
/// Deliberately exhaustive (#367): a fourth severity needs an explicit authoring policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticSeverity {
    /// A shall-level error.
    Error,
    /// An advisory warning.
    Warning,
    /// Informational evidence.
    Info,
}

impl DiagnosticSeverity {
    /// Stable rank: error, warning, info.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
            Self::Info => 2,
        }
    }
}

/// Truthful subject presence/category at current producer seams.
///
/// A present string can identify authored or synthetic content, including class-level or
/// positional subjects. No provenance is guessed from its spelling, code, or message. Hosts
/// own authored-target mapping. Receipts copy the producer's displayed text exactly. In the
/// CXF reader, validator and exporter, subjects and identifiers fit 512 bytes before escaping;
/// free text fits 64. Each includes `…` within that limit on truncation, then escapes control
/// and format characters. Distinct authored identities can have the same display.
///
/// ```compile_fail,E0004
/// use oce_api::DiagnosticSubject::{self, *};
/// fn inspect(value: DiagnosticSubject) {
///     match value {
///         Absent | Opaque(..) => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_api::DiagnosticSubject::{self, *};
/// fn inspect(value: DiagnosticSubject) {
///     match value {
///         Absent | Opaque(..) => (),
///         _ => (),
///     }
/// }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagnosticSubject {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// The producer supplied no subject. Sorts before every present subject.
    Absent,
    /// Complete opaque producer text, including a possibly empty string.
    Opaque(String),
}

/// Message-independent diagnostic identity/order fields; equal keys retain multiplicity.
///
/// Ordering is stage rank, subject category/presence and exact UTF-8 text, code string, severity
/// rank. Equality is not a uniqueness guarantee and excludes human display text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DiagnosticKey {
    stage: DiagnosticStage,
    subject: DiagnosticSubject,
    code: String,
    severity: DiagnosticSeverity,
}

impl DiagnosticKey {
    /// Producer boundary captured during the operation.
    #[must_use]
    pub fn stage(&self) -> DiagnosticStage {
        self.stage
    }
    /// Complete subject presence and opaque text.
    #[must_use]
    pub fn subject(&self) -> &DiagnosticSubject {
        &self.subject
    }
    /// Extensible machine code string, without inventing codes for other errors.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }
    /// Severity of this diagnostic, independent of operation outcome.
    #[must_use]
    pub fn severity(&self) -> DiagnosticSeverity {
        self.severity
    }
}

impl Ord for DiagnosticKey {
    fn cmp(&self, other: &Self) -> Ordering {
        (
            self.stage.rank(),
            &self.subject,
            &self.code,
            self.severity.rank(),
        )
            .cmp(&(
                other.stage.rank(),
                &other.subject,
                &other.code,
                other.severity.rank(),
            ))
    }
}

impl PartialOrd for DiagnosticKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One immutable machine record and its separate human display text.
#[derive(Clone, Debug)]
pub struct DiagnosticRecord {
    key: DiagnosticKey,
    message: String,
    replaced: Option<ReplacedValue>,
}

impl DiagnosticRecord {
    /// Stable machine fields. Compare these, not prose or full debug output.
    #[must_use]
    pub fn key(&self) -> &DiagnosticKey {
        &self.key
    }
    /// Human display text, excluded from ordering and identity; not a compatibility promise.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
    /// The value that the model gives for a parameter and the value that the block uses in its
    /// place, where the finding is about such a value: [`Diagnostic::replaced()`]. Excluded from
    /// ordering and identity.
    #[must_use]
    pub fn replaced(&self) -> Option<ReplacedValue> {
        self.replaced
    }
}

/// Immutable diagnostic stream from one load/export attempt, sorted by machine key: every
/// diagnostic each stage returned.
///
/// Equal machine records keep multiplicity and producer-relative tie order, without using prose
/// as a tie-breaker. The receipt itself drops, merges and remaps nothing. An empty failure
/// receipt is valid: inspect [`OperationFailure::stage`] and its error/source context.
///
/// Import, attribute unification, validation, instantiation, schedule evidence, semantics and export each
/// list up to 8 MiB of messages and subjects, counting a subject on every occurrence. A longer
/// list closes with a `resource-limit-exceeded` error counting the omitted diagnostics.
/// Its [`DiagnosticSubject::Absent`] sorts before present subjects at that stage. Instantiation,
/// schedule and semantic records charge exact subjects; only the closing error quotes a bounded,
/// escaped excerpt of the first omitted subject.
#[must_use = "the receipt can hold warnings: read `records()`"]
#[derive(Clone, Debug)]
pub struct DiagnosticReceipt {
    records: Vec<DiagnosticRecord>,
}

impl DiagnosticReceipt {
    /// Borrow records in machine order; no allocation.
    #[must_use]
    pub fn records(&self) -> &[DiagnosticRecord] {
        &self.records
    }
}

/// Successful load result with independently captured immutable producer evidence.
#[must_use = "the receipt can hold warnings about the loaded model: read `diagnostics()`"]
#[derive(Clone, Debug)]
pub struct LoadReceipt {
    report: LoadReport,
    diagnostics: DiagnosticReceipt,
}

impl LoadReceipt {
    /// Borrow the legacy result without granting mutable access to receipt evidence.
    pub fn report(&self) -> &LoadReport {
        &self.report
    }
    /// Borrow the captured machine-ordered diagnostic stream.
    pub fn diagnostics(&self) -> &DiagnosticReceipt {
        &self.diagnostics
    }
    /// Separate the legacy result and evidence; later report mutation cannot affect the receipt.
    pub fn into_parts(self) -> (LoadReport, DiagnosticReceipt) {
        (self.report, self.diagnostics)
    }
    pub(crate) fn new(report: LoadReport, capture: DiagnosticCapture) -> Self {
        Self {
            report,
            diagnostics: capture.finish(),
        }
    }
}

/// Successful export result with independently captured immutable producer evidence.
#[must_use = "the receipt can hold warnings about blocks that the document leaves out: read `diagnostics()`"]
#[derive(Debug)]
pub struct ExportReceipt {
    report: ExportReport,
    diagnostics: DiagnosticReceipt,
}

impl ExportReceipt {
    /// Borrow the legacy emitted bytes and warnings.
    pub fn report(&self) -> &ExportReport {
        &self.report
    }
    /// Borrow machine-ordered evidence, including any partial-export warnings.
    pub fn diagnostics(&self) -> &DiagnosticReceipt {
        &self.diagnostics
    }
    /// Separate mutable legacy data from the immutable evidence snapshot.
    pub fn into_parts(self) -> (ExportReport, DiagnosticReceipt) {
        (self.report, self.diagnostics)
    }
    pub(crate) fn new(report: ExportReport, capture: DiagnosticCapture) -> Self {
        Self {
            report,
            diagnostics: capture.finish(),
        }
    }
}

/// A failed load/export with completed-stage evidence, terminal stage, and original error chain.
///
/// This never fabricates a diagnostic code for JSON or projection errors without diagnostics. An
/// algebraic-loop schedule refusal is recorded at [`DiagnosticStage::Schedule`] as one
/// `algebraic-loop` (or `block-algebraic-loop`) error per cycle member, subject = that member's
/// identity, and a continuous-loop refusal as one `continuous-loop` error per listed member (at
/// most [`oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS`], in cycle order from the state edge); its
/// [`OperationFailure::error`] stays the legacy `OcError::Build` chain. Like every
/// receipt, those records are in subject order, not loop order: each message names its member's
/// position, the member count and the next member, so the loop is recovered by following
/// `subject → next member` when all members fit. Otherwise a subjectless error counts the
/// omitted suffix in cycle order; the build error retains the complete cycle.
/// Display retains the legacy terminal context; [`std::error::Error::source`] exposes the original
/// facade error and its sources. Failure atomicity is unchanged.
#[derive(Debug)]
pub struct OperationFailure {
    stage: DiagnosticStage,
    diagnostics: DiagnosticReceipt,
    source: Box<OcError>,
}

impl std::fmt::Display for OperationFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.source.fmt(formatter)
    }
}

impl std::error::Error for OperationFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

impl OperationFailure {
    /// Actual producer operation at the terminal failure.
    #[must_use]
    pub fn stage(&self) -> DiagnosticStage {
        self.stage
    }
    /// Prior-stage and terminal diagnostics, each captured once at its producer boundary.
    pub fn diagnostics(&self) -> &DiagnosticReceipt {
        &self.diagnostics
    }
    /// Borrow the original facade error, retaining existing typed variants and legacy order.
    #[must_use]
    pub fn error(&self) -> &OcError {
        &self.source
    }
    /// Recover the original error for legacy handling.
    #[must_use]
    pub fn into_error(self) -> OcError {
        *self.source
    }
    pub(crate) fn new(source: OcError, mut capture: DiagnosticCapture) -> Self {
        capture.record(source.diagnostics());
        Self {
            stage: capture.stage,
            diagnostics: capture.finish(),
            source: Box::new(source),
        }
    }
}

/// A disabled capture avoids cloning/allocating evidence on legacy operation paths.
pub(crate) struct DiagnosticCapture {
    stage: DiagnosticStage,
    records: Option<Vec<DiagnosticRecord>>,
}

impl DiagnosticCapture {
    pub(crate) fn new(enabled: bool, stage: DiagnosticStage) -> Self {
        Self {
            stage,
            records: enabled.then(Vec::new),
        }
    }
    pub(crate) fn enter(&mut self, stage: DiagnosticStage) {
        self.stage = stage;
    }
    pub(crate) fn record(&mut self, diagnostics: &[Diagnostic]) {
        self.record_owned(diagnostics.iter().cloned());
    }

    /// Build-only findings belong to the receipt; move their messages. Reports and terminal
    /// errors retain their own findings, cloned lazily by `record` only for enabled capture.
    fn record_owned(&mut self, diagnostics: impl IntoIterator<Item = Diagnostic>) {
        let Some(records) = &mut self.records else {
            return;
        };
        records.extend(diagnostics.into_iter().map(|diagnostic| {
            DiagnosticRecord {
                key: DiagnosticKey {
                    stage: self.stage,
                    subject: diagnostic
                        .subject
                        .as_ref()
                        .map_or(DiagnosticSubject::Absent, |text| {
                            DiagnosticSubject::Opaque(text.to_string())
                        }),
                    code: diagnostic.code.as_str().to_owned(),
                    severity: match diagnostic.severity {
                        oce_diag::Severity::Error => DiagnosticSeverity::Error,
                        oce_diag::Severity::Warning => DiagnosticSeverity::Warning,
                        oce_diag::Severity::Info => DiagnosticSeverity::Info,
                    },
                },
                replaced: diagnostic.replaced(),
                message: diagnostic.message,
            }
        }));
    }
    /// Bound the resolver's findings before copying any into the report or receipt. The resolver
    /// currently emits none. Even a warning-only overflow must fail on both load paths.
    pub(crate) fn semantic_warnings(
        &mut self,
        findings: Vec<Diagnostic>,
    ) -> Result<Vec<Diagnostic>, OcError> {
        let mut list = DiagnosticList::with_exact_subjects();
        list.extend(findings);
        let (errors, warnings): (Vec<_>, Vec<_>) = list.into_iter().partition(Diagnostic::is_error);
        self.record(&warnings);
        if errors.is_empty() {
            Ok(warnings)
        } else {
            // OperationFailure captures the terminal errors once, after the listed warnings.
            Err(OcError::Validate {
                source: oce_validate::ValidationError::from_diagnostics(errors),
            }
            .with_load_context(warnings))
        }
    }

    /// Record a schedule refusal as coded evidence and return it as the unchanged terminal
    /// [`OcError::Build`] error.
    ///
    /// Records one [`DiagnosticSeverity::Error`] per member while the cycle fits: code
    /// `algebraic-loop` (connector-level cycle), `block-algebraic-loop` (block-granularity
    /// cycle) or `continuous-loop` (a cycle through a continuous block's state), subject = the
    /// member's identity (the authored IRI for CXF graphs). Each message is bounded independently
    /// of the cycle length — it names the member's 1-based position, the member count and the
    /// **next** member's identity, never the whole member list — so total record bytes grow
    /// linearly with the cycle. See [`cycle_member_message`] for the exact form.
    ///
    /// A continuous loop carries at most [`oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS`] members, so
    /// its records are bounded too: the count in each message is the whole cycle's length, and the
    /// last listed member of a longer cycle names no next member, since it is not listed.
    ///
    /// A resource refusal (`StateTooLarge`, or `ConstructedTooLarge` from block instantiation)
    /// records the exact block identity and requested and maximum word counts while they fit.
    /// Otherwise only the subjectless `resource-limit-exceeded` omission count and escaped
    /// block excerpt are recorded. The typed build error always retains the counts and block.
    ///
    /// Receipts sort records by subject, not by loop position; the loop is the chain
    /// `subject → next member`, starting anywhere. Nothing is recorded or allocated when capture is
    /// disabled, and a future refusal kind without a reviewed code records nothing rather than an
    /// invented code.
    pub(crate) fn build_refusal(&mut self, error: oce_graph::BuildError) -> OcError {
        if self.records.is_some() {
            let mut list = DiagnosticList::with_exact_subjects();
            let coded = match &error {
                oce_graph::BuildError::AlgebraicLoop {
                    members,
                    event_inputs,
                    ..
                } => Some((
                    oce_diag::DiagCode::AlgebraicLoop,
                    members,
                    event_inputs.as_slice(),
                )),
                oce_graph::BuildError::BlockAlgebraicLoop { members, .. } => {
                    Some((oce_diag::DiagCode::BlockAlgebraicLoop, members, &[][..]))
                }
                oce_graph::BuildError::ContinuousLoop {
                    members, cycle_len, ..
                } => {
                    for (index, member) in members.iter().enumerate() {
                        list.raise(|| {
                            Diagnostic::error(
                                oce_diag::DiagCode::ContinuousLoop,
                                continuous_member_message(index, members, *cycle_len),
                            )
                            .with_subject(member.0.as_str())
                        });
                    }
                    None
                }
                oce_graph::BuildError::StateTooLarge {
                    block,
                    requested,
                    limit,
                    ..
                } => {
                    let message = format!(
                        "run state too large: {requested} state word(s) requested through \
                             this block exceed the supported maximum ({limit} words). Remedy: \
                             reduce state-sizing parameters such as window lengths."
                    );
                    list.push(
                        Diagnostic::error(oce_diag::DiagCode::ResourceLimitExceeded, message)
                            .with_subject(block.0.as_str()),
                    );
                    None
                }
                oce_graph::BuildError::ConstructedTooLarge {
                    block,
                    requested,
                    limit,
                    ..
                } => {
                    let message = format!(
                        "constructed blocks too large: {requested} word(s) held by the \
                             blocks through this block exceed the supported maximum ({limit} \
                             words). Remedy: reduce table, matrix or vector sizes, or split the \
                             model."
                    );
                    list.push(
                        Diagnostic::error(oce_diag::DiagCode::ResourceLimitExceeded, message)
                            .with_subject(block.0.as_str()),
                    );
                    None
                }
                _ => None,
            };
            if let Some((code, members, event_inputs)) = coded {
                for (index, member) in members.iter().enumerate() {
                    list.raise(|| {
                        let next = &members[(index + 1) % members.len()];
                        let role = event_inputs
                            .iter()
                            .find(|(path, _)| path == member)
                            .map(|(_, role)| *role);
                        Diagnostic::error(
                            code,
                            cycle_member_message(code, index + 1, members.len(), &next.0, role),
                        )
                        .with_subject(member.0.as_str())
                    });
                }
            }
            self.record_owned(list);
        }
        OcError::Build { source: error }
    }
    fn finish(self) -> DiagnosticReceipt {
        let mut records = self.records.unwrap_or_default();
        records.sort_by(|left, right| left.key.cmp(&right.key));
        DiagnosticReceipt { records }
    }
}

/// The bounded per-member message of an algebraic-loop record.
///
/// Form: `<kind> member <k> of <n>; next member: <next>. <cause and remedy>` where `<k>` is the
/// 1-based position in the reported cycle, `<n>` the member count and `<next>` the identity of the
/// member this one feeds (the first member for `k == n`; itself for a one-member cycle). Its length
/// is a fixed text plus the two counts plus `<next>`, so it never grows with the cycle. Display
/// text only: the stable machine fields remain the code, subject and stage.
///
/// A connector-level cycle is a CDL §7.16 violation and its remedy is a delay. A block-granularity
/// cycle is not: no connector-level cycle exists, so the model may be CDL-legal and the refusal is
/// an engine coverage limit of atomic block firing (GitHub issue #347). Its text says so, and leads
/// with splitting the block before the delay remedy.
///
/// A member that is an event input of its block (`role`) appends the fixed remedy for that role
/// ([`oce_graph::event_input_remedy`]): `CDL.Logical.Pre` for a Boolean event input,
/// `CDL.Discrete.UnitDelay` for a reset value. The message stays bounded.
fn cycle_member_message(
    code: oce_diag::DiagCode,
    position: usize,
    count: usize,
    next: &str,
    role: Option<oce_blocks::EventInputRole>,
) -> String {
    let (kind, cause_and_remedy) = match code {
        oce_diag::DiagCode::BlockAlgebraicLoop => (
            "block-granularity algebraic loop",
            "The model may be CDL-legal: no connector-level cycle exists; a block fires all its \
             outputs at once. Remedy: split that block so the looping output and the fed-back \
             input are on separate blocks, or insert a delay where acceptable.",
        ),
        _ => (
            "algebraic loop",
            "The connectors form a direct-feedthrough cycle not broken by a state-holding block. \
             CDL §7.16 forbids algebraic loops. Remedy: insert a delay block (CDL.Logical.Pre, \
             CDL.Discrete.UnitDelay) into the loop.",
        ),
    };
    match role {
        Some(role) => format!(
            "{kind} member {position} of {count}; next member: {next}. {cause_and_remedy} {}",
            oce_graph::event_input_remedy(role)
        ),
        None => {
            format!("{kind} member {position} of {count}; next member: {next}. {cause_and_remedy}")
        }
    }
}

/// The bounded per-member message of a continuous-loop record.
///
/// Form: `continuous loop member <k> of <n>; next member: <next>. <cause and remedy>`, with `<k>`
/// the 1-based position from the state edge's input `u`, `<n>` the length of the whole cycle and
/// `<next>` the member this one feeds. When the cycle is longer than the listed members, the last
/// listed one says `next member: not listed` instead. Like [`cycle_member_message`], its length
/// does not grow with the cycle.
fn continuous_member_message(
    index: usize,
    members: &[oce_graph::ConnectorPath],
    cycle_len: usize,
) -> String {
    let next = if index + 1 < members.len() {
        members[index + 1].0.as_str()
    } else if members.len() == cycle_len {
        members[0].0.as_str()
    } else {
        "not listed"
    };
    format!(
        "continuous loop member {} of {cycle_len}; next member: {next}. The loop closes through \
         the state of a continuous block (CDL.Reals.IntegratorWithReset, \
         CDL.Reals.MovingAverage). The model is CDL-legal, but this engine does not yet solve \
         loops closed through continuous blocks. Remedy: insert a CDL.Discrete.UnitDelay or a \
         sampler (CDL.Discrete.Sampler, CDL.Discrete.ZeroOrderHold) into the loop.",
        index + 1
    )
}

#[cfg(test)]
#[path = "tests/diagnostic_receipts.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/semantic_diagnostics.rs"]
mod semantic_diagnostics;
