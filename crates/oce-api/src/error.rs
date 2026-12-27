//! The unified, typed facade error (`08` §7). Never panics on host input (R-ERR-1);
//! `#[non_exhaustive]` so variants evolve additively (R-ERR-2). It wraps the Group A pipeline
//! errors and the facade's own refusals, and **never wraps a backend-specific error type**: the
//! engine reaches no storage backend, so no storage failure can surface here (R-ERR-3). A host's
//! persistence errors stay in the host's own error type.

use oce_diag::{Diagnostic, identifier_excerpt, quoted_identifier};

/// Render an optional authored subject only at the display boundary.
pub(crate) fn display_subject(subject: Option<&str>) -> String {
    subject.map_or_else(|| "<unknown>".into(), quoted_identifier)
}

/// What the message of a refused parameter change says after the parameter: the text of the first
/// finding, already escaped by the check that wrote it, cut to a fixed length.
pub(crate) fn first_finding(findings: &[Diagnostic]) -> String {
    findings.first().map_or_else(String::new, |finding| {
        format!(": {}", identifier_excerpt(&finding.message))
    })
}

/// Opaque diagnostics retained before a load's terminal errors.
///
/// [`OcError::all_diagnostics`] exposes the complete stream without cloning the terminal error's
/// diagnostic payload. The standard error source is the terminal [`OcError`], and display delegates
/// to that terminal failure.
#[derive(Debug)]
pub struct LoadErrorContext {
    source: Box<OcError>,
    prior_diagnostics: Vec<Diagnostic>,
}

impl std::fmt::Display for LoadErrorContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.source, formatter)
    }
}

impl std::error::Error for LoadErrorContext {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

/// The single typed error returned by every fallible `oce-api` operation.
///
/// A later version can add a variant, or a field to one (issue #1379). So a `match` in another crate
/// ends the fields in `..` and has a last arm. No other crate can write out a variant with fields: a
/// host's test takes a real error from an engine that refuses.
///
/// A variant that only wraps another error calls the field `source`, also where
/// [`std::error::Error::source`] reports no cause.
///
/// ```
/// use oce_api::{Engine, OcError, Value};
///
/// # fn main() -> Result<(), OcError> {
/// # let mut engine = Engine::new();
/// # let _ = engine.load_cxf(include_bytes!("../tests/fixtures/previous_time_layout/proof.jsonld"))?;
/// engine.halt()?;
/// let error = engine.set_param("urn:site#no-such-parameter", Value::Real(1.0)).unwrap_err();
/// let shown = match &error {
///     OcError::UnknownPoint { path, .. } => format!("correct the path {path}"),
///     OcError::ParamType { path, .. } => format!("correct the type of {path}"),
///     other => other.to_string(), // also each variant that a later version adds
/// };
/// assert_eq!(shown, "correct the path urn:site#no-such-parameter");
/// # Ok(())
/// # }
/// ```
///
/// ```compile_fail,E0638
/// fn path(error: &oce_api::OcError) -> Option<&str> {
///     match error {
///         oce_api::OcError::ParamType { path } => Some(path),
///         _ => None,
///     }
/// }
/// ```
///
/// ```compile_fail,E0639
/// let error = oce_api::OcError::Load { detail: String::new() };
/// ```
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum OcError {
    /// Checked initialization failed before installation of the new model.
    #[error("checked load at {}: {reason}", display_subject(.subject.as_deref()))]
    #[non_exhaustive]
    CheckedLoad {
        /// Authored instance IRI when the refusal names a block.
        subject: Option<std::sync::Arc<str>>,
        /// Specific checked construction refusal.
        reason: crate::CheckedLoadError,
    },
    /// Checked evaluation refused the frame. The clock and last accepted image are unchanged.
    #[error("numeric fault at {}: {fault}", display_subject(.subject.as_deref()))]
    #[non_exhaustive]
    Numeric {
        /// Canonical boundary path or authored block IRI when available.
        subject: Option<std::sync::Arc<str>>,
        /// Numeric classification and first observation.
        fault: crate::NumericFault,
    },
    /// The attempted frame exceeded its warning reservation without publishing anything.
    #[error("checked frame exceeded its warning reservation")]
    #[non_exhaustive]
    WarningStorage,
    /// A checked driver refusal without a more specific facade translation.
    #[error("checked frame refused: {source}")]
    #[non_exhaustive]
    CheckedFrame {
        /// The refusal of the driver.
        // `r#`: thiserror reports a field written as `source` as the cause, and there is none here.
        r#source: oce_graph::frame::CheckedFrameError,
    },
    /// Serialized CXF exceeded the engine's byte limit, before parsing or engine mutation.
    /// Carries counts only, never input content; has no source or structured diagnostics.
    #[error("serialized CXF size {actual_bytes} bytes exceeds limit {limit_bytes} bytes")]
    #[non_exhaustive]
    CxfTooLarge {
        /// Length of the supplied serialized byte slice.
        actual_bytes: usize,
        /// Effective per-engine admission limit in bytes.
        limit_bytes: usize,
    },
    /// A requested admission limit exceeded the supported maximum; configuration is unchanged.
    #[error("CXF byte limit {actual_bytes} exceeds supported maximum {limit_bytes}")]
    #[non_exhaustive]
    CxfByteLimitTooLarge {
        /// Requested configuration value in bytes.
        actual_bytes: usize,
        /// Maximum supported configuration value in bytes.
        limit_bytes: usize,
    },
    /// A CXF ingest failure.
    #[error("CXF ingest error: {source}")]
    #[non_exhaustive]
    Cxf {
        /// What the ingest refused.
        #[from]
        source: oce_cxf::CxfError,
    },
    /// A loader-conformance failure.
    #[error("validation failed: {source}")]
    #[non_exhaustive]
    Validate {
        /// The findings of the validation.
        #[from]
        source: oce_validate::ValidationError,
    },
    /// A model build/schedule failure (algebraic loop, etc.).
    #[error("model build/schedule error: {source}")]
    #[non_exhaustive]
    Build {
        /// Why no schedule could be built.
        #[from]
        source: oce_graph::BuildError,
    },
    /// A failed load with earlier-stage diagnostics or warnings admitted by the failing
    /// semantic stage.
    ///
    /// The opaque payload exposes the terminal failure through [`std::error::Error::source`].
    /// [`OcError::all_diagnostics`] is the authoritative, stage-ordered facade stream. It yields
    /// completed-stage findings, then any admitted semantic warnings, then terminal errors, without retaining
    /// a second copy of the terminal payload.
    #[error(transparent)]
    #[non_exhaustive]
    LoadContext {
        /// The terminal failure with the findings of the earlier stages.
        source: LoadErrorContext,
    },
    /// A generic load failure (also the typed surface for deferred load paths).
    #[error("load failed: {detail}")]
    #[non_exhaustive]
    Load {
        /// Human-readable detail.
        detail: String,
    },
    /// `set_param` or `set_params` attempted while `Running` (CDL §7.4.2: params never change while
    /// advancing).
    #[error("cannot set parameter '{path}' while Running; halt() first (CDL §7.4.2)")]
    #[non_exhaustive]
    ParamWhileRunning {
        /// The dotted instance path of the parameter.
        path: String,
    },
    /// A `set_param` value that a load would refuse: a non-finite Real (`NaN`, `+inf`, `-inf` —
    /// refused for every Real parameter, issue #362), a value outside the declared `[min, max]`
    /// (CDL §7.4.1), or one that breaks a parameter rule of the class together with the block's
    /// other values.
    ///
    /// The message names the parameter and gives the text of the first finding, each cut at 512
    /// bytes. `findings`, which [`OcError::diagnostics`] returns too, holds them all in full.
    #[error(
        "a load would refuse this value of '{}'{}",
        quoted_identifier(path),
        first_finding(findings)
    )]
    #[non_exhaustive]
    ParamRange {
        /// The dotted instance path of the parameter.
        path: String,
        /// The errors a load of the model with this value would report about the block, with the
        /// same code, subject and text (issue #1354). Never empty.
        findings: Vec<Diagnostic>,
    },
    /// A list of two or more changes that `set_params` refused: none of them was made, and the
    /// payload names every cause that can be told, with its parameters (issue #1370). A change
    /// that no cause names is not always in order: [`crate::RefusedParams`] says which values are
    /// not judged until the named causes are corrected. A list of one change gives the
    /// error of `set_param` instead. [`OcError::diagnostics`] returns the findings of every cause.
    #[error("{source}")]
    #[non_exhaustive]
    ParamsRefused {
        /// Every cause, with its parameters and findings.
        // `r#`: thiserror reports a field written as `source` as the cause, and there is none here.
        r#source: crate::RefusedParams,
    },
    /// A `set_param` value whose type does not match the parameter's declared type (no coercion).
    #[error("parameter '{path}' type mismatch")]
    #[non_exhaustive]
    ParamType {
        /// The dotted instance path of the parameter.
        path: String,
    },
    /// An edit that changes the block structure the frozen schedule was built from.
    ///
    /// From `set_param`: a structural (conditional-instance) parameter, or a value that changes
    /// the block's schedule shape: its port counts, its feedthrough, which inputs it reads when it
    /// fires, or an input's event role (such as `PIDWithReset.controllerType` into or out of the
    /// modes with an integrator, or between P and PD). The edit is not staged; nothing else is
    /// pending because of it.
    ///
    /// From `resume` (issue #791): the pending edits make a re-instantiated block run before the
    /// producer of an input it now reads when it fires, an edit no `set_param` check refused.
    /// `path` is then the block's first edited parameter in table order: it identifies the
    /// block, not which of its edits is the cause. The engine stays halted with every edit
    /// pending; withdraw every pending edit to that block (set each back) and resume, or reload.
    ///
    /// The message says "reload required" in both cases (CDL §7.7.4): an edit of this kind takes
    /// effect only through a reload of a document that declares it. After a `resume` refusal the
    /// engine is also usable again once the block's pending edits are withdrawn.
    #[error(
        "parameter '{path}' is structural (conditional-instance), or this value changes the \
         block's schedule shape (its feedthrough, or which inputs it reads when it fires); reload \
         required (CDL §7.7.4)"
    )]
    #[non_exhaustive]
    ParamStructural {
        /// The dotted instance path of the parameter.
        path: String,
    },
    /// `t_now` was NaN or infinite (host error; CDL §7.16 time is a finite real).
    #[error("non-finite tick time: t_now={now}")]
    #[non_exhaustive]
    NonFiniteTime {
        /// The supplied (non-finite) time.
        now: f64,
    },
    /// `t_now` is finite but its magnitude exceeds [`crate::MAX_FRAME_TIME_MAGNITUDE`], so an
    /// elapsed-time difference against another accepted time could overflow (host error;
    /// checked for every model, whatever its blocks).
    #[error("frame time out of range: |t_now={now:e}| exceeds {limit:e}")]
    #[non_exhaustive]
    TimeOutOfRange {
        /// The supplied (finite) time.
        now: f64,
        /// The accepted magnitude limit, [`crate::MAX_FRAME_TIME_MAGNITUDE`].
        limit: f64,
    },
    /// `t_now` went backwards (host error; CDL §7.16 monotonic time).
    #[error("time regression: t_now={now} < previous {prev}")]
    #[non_exhaustive]
    TimeRegression {
        /// The supplied (too-small) time.
        now: f64,
        /// The previous tick's time.
        prev: f64,
    },
    /// Both times are finite and nondecreasing, but `now - prev` overflows to infinity, so no
    /// block could integrate the step (host error; checked for every model, whatever its blocks).
    /// Defensive: accepted and restored clocks are both bounded by
    /// [`crate::MAX_FRAME_TIME_MAGNITUDE`], so no public sequence of calls produces it today.
    #[error("non-finite time step: t_now={now} - previous {prev} is not finite")]
    #[non_exhaustive]
    NonFiniteTimeStep {
        /// The supplied (finite) time.
        now: f64,
        /// The previous accepted tick's (finite) time.
        prev: f64,
    },
    /// A sampled clock cannot represent this finite time, or adding a positive Stage
    /// hold leaves it unchanged. Changing inputs alone cannot make this frame admissible.
    #[error("model time cannot be represented by loaded block state: t_now={now}")]
    #[non_exhaustive]
    ModelTimeUnrepresentable {
        /// Finite time refused before any engine mutation.
        now: f64,
    },
    /// A point/connector name that does not resolve for the requested operation: either not
    /// present in the loaded model's IO inventory, or present with the wrong direction
    /// (e.g. `get_output` on an input point). Also returned by
    /// the parameter surface for a path that is not a parameter.
    #[error("unknown point/connector '{path}'")]
    #[non_exhaustive]
    UnknownPoint {
        /// The name as the host gave it.
        path: String,
    },
    /// A staged input value whose type does not match the target connector (no coercion; `01` §5).
    #[error("input type mismatch for '{path}'")]
    #[non_exhaustive]
    InputType {
        /// The path of the input.
        path: String,
    },
    /// A prepared frame or a [`crate::FrameSlots`] map belongs to another engine or a superseded
    /// executable incarnation (a successful reload or a dirty parameter resume); nothing is
    /// rebound and nothing is mutated.
    #[error("prepared input frame or slot map is stale for this executable context")]
    StalePreparedFrame,
    /// The lifetime-local accepted-frame sequence has no next position; nothing was mutated.
    #[error("accepted frame sequence is exhausted")]
    FrameSequenceExhausted,
    /// Complete-frame key is unknown; payload is bounded and does not retain the supplied key.
    #[error("unknown frame input '{prefix}' ({bytes} UTF-8 bytes)")]
    #[non_exhaustive]
    FrameUnknownInput {
        /// At most the first 64 UTF-8 bytes, cut at a character boundary.
        prefix: String,
        /// Full submitted key length in bytes, not characters.
        bytes: usize,
    },
    /// Complete-frame key names an output or an internal driven input, not a boundary input.
    #[error("frame key is not a boundary input '{prefix}' ({bytes} UTF-8 bytes)")]
    #[non_exhaustive]
    FrameNotInput {
        /// At most the first 64 UTF-8 bytes, cut at a character boundary.
        prefix: String,
        /// Full submitted key length in bytes, not characters.
        bytes: usize,
    },
    /// One canonical boundary input was supplied more than once, even with identical values.
    #[error("duplicate frame input '{path}'")]
    #[non_exhaustive]
    FrameDuplicateInput {
        /// The path of the input.
        path: String,
    },
    /// One required canonical boundary input was omitted; no hold-last or seed substitution.
    #[error("missing frame input '{path}'")]
    #[non_exhaustive]
    FrameMissingInput {
        /// The path of the first input without a value.
        path: String,
    },
    /// A slot-indexed frame ([`crate::Engine::execute_slots`]) supplied more values than the
    /// executable has input slots. Refused before any value is read; nothing is staged. A frame
    /// with fewer values is [`Self::FrameMissingInput`] instead, naming the first absent slot.
    #[error("{found} frame input values supplied for {expected} input slots")]
    #[non_exhaustive]
    FrameExtraInputs {
        /// The executable's input slot count.
        expected: usize,
        /// The number of values supplied.
        found: usize,
    },
    /// A Real boundary input value was NaN (either sign, any payload) or infinite while
    /// [`crate::NonFiniteInputPolicy::Refuse`] (the default) was in force. Names the canonical input path;
    /// nothing is staged and model time does not advance. The host substitutes a finite value
    /// (for example a sensor-fault fallback) or does not execute the frame. Never returned under
    /// [`crate::NonFiniteInputPolicy::Admit`].
    #[error("non-finite Real value for input '{path}'; the host must substitute a finite value")]
    #[non_exhaustive]
    InputNonFinite {
        /// The path of the input.
        path: String,
    },
    /// Exact type matched but the value violates the canonical input's declared domain.
    #[error("input value outside declared domain for '{path}'")]
    #[non_exhaustive]
    InputDomain {
        /// The path of the input.
        path: String,
    },
    /// A checkpoint, snapshot, restore or run-seed conversion failure
    /// ([`crate::EngineStateError::NotPristine`] for a non-pristine source).
    ///
    /// Also a load's refusal of a model no durable snapshot can be taken of (issue #817, owner
    /// ruling of 2026-11-28): the last refusal before the engine commits, recorded by a receipt at
    /// stage `Projection`. The engine keeps its prior model. It carries
    /// [`crate::EngineStateError::IneligibleModel`] for a block or connector with no authored
    /// identity, a connector or a value no snapshot carries, or a stateful block with no registered
    /// state contract, and [`crate::EngineStateError::MalformedSnapshot`] at offset 0 for a program
    /// whose manifest breaks a rule of its format. Only a hand-built model reaches either; no
    /// public load path builds one. [`crate::Engine::state_snapshot`] does not look for them again,
    /// except for the state contract.
    #[error(transparent)]
    #[non_exhaustive]
    State {
        /// Why the snapshot was refused.
        #[from]
        source: crate::state::EngineStateError,
    },
    /// The loaded executable cannot be compiled to a compiled-schedule blob, or the blob it
    /// produced did not decode ([`crate::Engine::compile_blob`]); or bytes given to
    /// [`crate::inspect_blob`] are not a blob this build reads.
    #[error("compiled-schedule blob: {source}")]
    #[non_exhaustive]
    Blob {
        /// Why the blob was refused.
        #[from]
        source: crate::BlobError,
    },
    /// A model has no canonical content id ([`crate::ContentIdError`]).
    ///
    /// A load refuses such a model with it (issue #817, owner ruling of 2026-11-28), before any
    /// block is constructed, and a receipt records the refusal at stage `Validation`; the engine
    /// keeps its prior model. Only a hand-built model reaches it, such as one with an unnamed
    /// block; no public load path builds one. [`crate::Engine::content_id`] returns it for the
    /// same reasons.
    #[error("canonical content id: {source}")]
    #[non_exhaustive]
    ContentId {
        /// Why there is no content id.
        #[from]
        source: crate::ContentIdError,
    },
}

impl OcError {
    /// Attach diagnostics returned before this terminal load failure.
    pub(crate) fn with_load_context(self, mut prior: Vec<Diagnostic>) -> Self {
        if prior.is_empty() {
            return self;
        }
        match self {
            Self::LoadContext { source: context } => {
                prior.extend(context.prior_diagnostics);
                Self::LoadContext {
                    source: LoadErrorContext {
                        source: context.source,
                        prior_diagnostics: prior,
                    },
                }
            }
            source => Self::LoadContext {
                source: LoadErrorContext {
                    source: Box::new(source),
                    prior_diagnostics: prior,
                },
            },
        }
    }

    /// The structured diagnostics behind this failure, or an empty slice for a failure that carries
    /// none.
    ///
    /// A rejected load already knows why it rejected — [`Diagnostic`] carries a stable
    /// [`code`](Diagnostic::code), a severity, the offending subject, and a message. A refused
    /// parameter change carries the same diagnostics as a load of its values
    /// ([`Self::ParamRange`], [`Self::ParamsRefused`]). Two variants are a load's own, and until
    /// this accessor existed only one of those two could be read through this crate: `Validate`'s
    /// payload is a struct with a public field, which Rust reaches through a type the caller
    /// cannot name, while `Cxf`'s sits in a variant of another enum, which needs the variant path
    /// and therefore a dependency on `oce-cxf`. That asymmetry was an accident of how the two
    /// errors happen to be shaped, and it fell on the wrong side: the resolver arm is where the
    /// composite-contract rejections land, and its `Display` is a bare count, so two documents
    /// refused for unrelated reasons print the same sentence.
    ///
    /// **The seams filter differently, so read severity rather than position.** `Validate`
    /// carries `shall`-level errors only — `oce-validate` drops the warnings before constructing
    /// it. `Cxf` carries the whole finalized stream, warnings included, and the stream is sorted
    /// into its pinned order rather than by severity, so its first element is not necessarily an
    /// error: `composite_contract/rejected/partial_port_declaration.jsonld` leads with a warning
    /// and carries two errors behind it. For `LoadContext`, this method retains the terminal error's
    /// existing semantics; use [`OcError::all_diagnostics`] to also see completed-stage findings
    /// and warnings admitted before a semantic refusal. Filter with [`Diagnostic::is_error`]
    /// instead of indexing.
    ///
    /// **Empty means the failure carried no structured diagnostics, not that it passed.** Every
    /// engine-produced diagnostic-bearing variant carries a non-empty vector, so an empty slice
    /// identifies the other failures — malformed JSON, a build failure without prior warnings, a
    /// host misuse — for which the [`Display`](std::fmt::Display) message is the whole description.
    /// A build or projection failure after a warning can therefore return an empty slice here even though
    /// [`OcError::all_diagnostics`] yields its prior warnings. A loop build refusal's coded
    /// `algebraic-loop`/`block-algebraic-loop`/`continuous-loop` records (one per cycle member
    /// while they fit, then a count of omitted members) are captured
    /// only on the receipt path, [`Engine::load_cxf_with_receipt`](crate::Engine::load_cxf_with_receipt),
    /// where [`OperationFailure::diagnostics`](crate::OperationFailure::diagnostics) carries them at
    /// stage `Schedule`.
    ///
    /// Codes are compared as strings via [`DiagCode::as_str`](oce_diag::DiagCode::as_str), which
    /// resolves without naming the type. The enum is deliberately not re-exported: it is
    /// `#[non_exhaustive]`, so matching it exhaustively is impossible anyway, and its membership
    /// has moved often enough that publishing it would promise a stability nothing yet guards.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            Self::Cxf {
                source: oce_cxf::CxfError::Validation { diagnostics, .. },
            } => diagnostics,
            Self::Validate { source: error } => &error.diagnostics,
            Self::ParamRange { findings, .. } => findings,
            Self::ParamsRefused { source: refused } => refused.findings(),
            Self::LoadContext { source: context } => context.source.diagnostics(),
            _ => &[],
        }
    }

    /// All diagnostics available for this failure in facade stage order.
    ///
    /// For an ordinary error this is the same stream as [`OcError::diagnostics`]. For
    /// [`OcError::LoadContext`], completed-stage diagnostics come first, then warnings admitted
    /// by a failing semantic stage, then the terminal error's diagnostics. The iterator borrows
    /// both vectors and allocates nothing.
    pub fn all_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        let prior = match self {
            Self::LoadContext { source: context } => context.prior_diagnostics.as_slice(),
            _ => &[],
        };
        prior.iter().chain(self.diagnostics())
    }
}

/// Convenience result alias for facade operations.
pub type OcResult<T> = Result<T, OcError>;

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use allocation_counter::measure;
    use oce_diag::{DiagCode, Diagnostic};

    use super::OcError;

    fn warning(subject: &str) -> Diagnostic {
        Diagnostic::warning(DiagCode::AnalogCoercedToReal, "prior warning")
            .with_subject(subject.to_owned())
    }

    #[test]
    fn empty_prior_stream_preserves_the_terminal_variant() {
        let error = OcError::Load {
            detail: "terminal".to_owned(),
        }
        .with_load_context(Vec::new());
        assert!(matches!(error, OcError::Load { .. }));
    }

    #[test]
    fn context_delegates_display_and_exposes_the_terminal_source() {
        let terminal = OcError::Load {
            detail: "terminal".to_owned(),
        };
        let terminal_display = terminal.to_string();
        let error = terminal.with_load_context(vec![warning("first")]);
        assert_eq!(error.to_string(), terminal_display);
        let source = error
            .source()
            .and_then(|source| source.downcast_ref::<OcError>())
            .expect("terminal OcError source");
        assert!(matches!(source, OcError::Load { .. }));
    }

    #[test]
    fn context_preserves_the_terminal_lower_level_source_chain() {
        let terminal = OcError::Validate {
            source: oce_validate::ValidationError::from_diagnostics(vec![Diagnostic::error(
                DiagCode::UnitQuantityMismatch,
                "terminal error",
            )]),
        };
        let error = terminal.with_load_context(vec![warning("first")]);
        let terminal = error
            .source()
            .and_then(|source| source.downcast_ref::<OcError>())
            .expect("terminal OcError source");
        assert!(matches!(terminal, OcError::Validate { .. }));
        assert!(terminal.source().is_some());
    }

    #[test]
    fn attaching_context_flattens_the_stream_and_keeps_terminal_diagnostics_once() {
        let terminal = OcError::Validate {
            source: oce_validate::ValidationError::from_diagnostics(vec![Diagnostic::error(
                DiagCode::UnitQuantityMismatch,
                "terminal error",
            )]),
        };
        let nested = terminal.with_load_context(vec![warning("second")]);
        let error = nested.with_load_context(vec![warning("first")]);
        let OcError::LoadContext { source: context } = &error else {
            panic!("context must be flattened")
        };
        assert!(matches!(context.source.as_ref(), OcError::Validate { .. }));
        assert_eq!(
            error
                .all_diagnostics()
                .map(|diag| diag.code)
                .collect::<Vec<_>>(),
            [
                DiagCode::AnalogCoercedToReal,
                DiagCode::AnalogCoercedToReal,
                DiagCode::UnitQuantityMismatch,
            ]
        );
        assert_eq!(
            error
                .all_diagnostics()
                .filter(|diag| diag.code == DiagCode::UnitQuantityMismatch)
                .count(),
            1
        );
        assert_eq!(context.prior_diagnostics.len(), 2);
        assert_eq!(error.diagnostics().len(), 1);
    }

    #[test]
    fn complete_diagnostic_iteration_allocates_nothing() {
        let terminal = OcError::Validate {
            source: oce_validate::ValidationError::from_diagnostics(vec![Diagnostic::error(
                DiagCode::UnitQuantityMismatch,
                "terminal error",
            )]),
        };
        let error = terminal.with_load_context(vec![warning("first")]);
        let mut count = 0;

        let allocations = measure(|| {
            for diagnostic in error.all_diagnostics() {
                std::hint::black_box(diagnostic);
                count += 1;
            }
        });

        assert_eq!(count, 2);
        assert_eq!(allocations.count_total, 0, "{allocations:?}");
        assert_eq!(allocations.bytes_total, 0, "{allocations:?}");
    }

    /// The message of a refusal is cut to a fixed length, however long the names in it are; the
    /// finding is not.
    #[test]
    fn the_message_of_a_refused_change_has_a_bounded_length() {
        let refusal = |path: String, message: String| OcError::ParamRange {
            path,
            findings: vec![Diagnostic::error(DiagCode::ParameterOutOfRange, message)],
        };
        let long = refusal("p".repeat(100_000), "m".repeat(100_000));
        let (path, message) = ("p".repeat(509), "m".repeat(509));
        assert_eq!(
            long.to_string(),
            format!("a load would refuse this value of '{path}…': {message}…")
        );
        assert_eq!(long.diagnostics()[0].message.len(), 100_000);
        // A control character in a path that a document gives is shown escaped.
        let hidden = refusal("a\u{202e}b".to_owned(), "m".to_owned()).to_string();
        assert!(!hidden.contains('\u{202e}'), "{hidden}");
        // The engine never makes a refusal without a finding, but a host can take the findings out.
        let bare = OcError::ParamRange {
            path: "p".to_owned(),
            findings: Vec::new(),
        };
        assert_eq!(bare.to_string(), "a load would refuse this value of 'p'");
    }
}
