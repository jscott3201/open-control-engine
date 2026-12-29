//! The single owned facade handle, [`Engine`], and the load → BUILD path. HostTick frames run
//! through the core frame driver, `oce_graph::frame`, from `frame.rs`. The parameter-table
//! (`params.rs`), complete-frame (`frame.rs`), and IO-inventory (`io.rs`) methods are additional
//! `impl Engine` blocks in their own modules; every field is `pub(crate)` so those sibling impls
//! can read/refresh engine state without a public accessor leaking it.
//!
//! The engine is pure: plain data in, plain data out. It owns no storage backend and calls no
//! storage port. A load returns the resolved model and its IO inventory as a [`LoadedModel`];
//! persisting it is the host's choice (see `docs/host-responsibilities.md`).

use std::sync::Arc;

use oce_blocks::{Block, BlockKind, FramePeriod, lookup};
use oce_graph::{ConstructedBudget, RunState, Schedule, allocate_state, compile};
use oce_model::ModelGraph;
use oce_model::resolved_model::DomainKey;

use crate::diagnostics::{DiagnosticCapture, DiagnosticStage, LoadReceipt, OperationFailure};
use crate::error::OcError;
use crate::io::IoInventory;
use crate::loading::{LoadReport, LoadedModel};
use crate::params::{ParamTable, RunMode};
use crate::projection::project_resolved_model;

/// Plans and results retain this load's identity and its immutable block index.
#[derive(Clone, Default)]
pub(crate) struct FrameGeneration {
    paths: Arc<[Option<Arc<str>>]>,
}

impl FrameGeneration {
    pub(crate) fn for_model(model: &ModelGraph) -> Arc<Self> {
        Arc::new(Self {
            paths: model
                .blocks
                .iter()
                .map(|block| block.instance_iri.clone())
                .collect(),
        })
    }

    pub(crate) fn instance_path(&self, block_index: u32) -> Option<&str> {
        self.paths.get(block_index as usize)?.as_deref()
    }
}

/// The single owned facade handle: a plain struct with no storage backend and no type parameter
/// (no database, D-OWNER-1). Durability is the host's, outside the engine.
/// Not `Clone` (it owns mutable run state); intended to be shared across threads as `Arc<Engine>`.
/// `Engine` **is** `Send + Sync` (`08` R-ENG-1 / R-API-PY-2): what a load freezes and the children
/// of a run seed share behind `Arc` (the graph, the schedule, the IO inventory, the model id, the
/// semantic warnings and the program record) is `Send + Sync`, `blocks: Vec<Box<dyn Block>>` is
/// `Send + Sync` now that `oce-blocks` declares `Block: Send + Sync`, and every other field is plain owned data — no
/// `unsafe`, no raw pointers (R-API-3). CI-asserted by `guards::_assert_engine_send_sync`.
/// Fields are `pub(crate)`: the split-out method modules (`params`/`frame`/`io`) and the
/// in-crate test harness read engine state directly, but nothing escapes the crate.
pub struct Engine {
    /// Allocated only by the checked constructor. Loads replace its candidate at commit.
    pub(crate) checked: Option<Box<crate::execution_mode::CheckedWorkspace>>,
    /// The declared frame period, fixed by the constructor. `blocks` are built for it, and
    /// `program` records it.
    pub(crate) frame_period: Option<FramePeriod>,
    /// Host admission policy, independent of the loaded model and continuation state.
    pub(crate) cxf_byte_limit: usize,
    /// Host frame-admission policy for non-finite Real inputs; outside run state and its codecs.
    pub(crate) non_finite_input_policy: crate::NonFiniteInputPolicy,
    /// The flat executable truth (D1), frozen at load. The one shared field that is ever edited:
    /// `resume` writes edited parameters through `Arc::make_mut`, which detaches a shared graph.
    pub(crate) model: Arc<ModelGraph>,
    /// The frozen Kahn schedule (D6; store-free). Only the load commit assigns it; the children of
    /// a run seed share it.
    pub(crate) schedule: Arc<Schedule>,
    /// Instantiated, parameter-resolved block impls, indexed by `BlockId.0` (frozen at load).
    pub(crate) blocks: Vec<Box<dyn Block>>,
    /// The sole mutable per-tick structure (`01` §8).
    pub(crate) state: RunState,
    /// Previous tick's absolute model time — enforces the monotonic-`t_now` contract (CDL §7.16).
    pub(crate) prev_t: Option<f64>,
    /// The frame driver's skipped total in seconds (issue #1164): run-level state beside
    /// `prev_t`, and every checkpoint and state snapshot carries it. No re-anchor call exists yet,
    /// so it is always `+0.0`, a restore refuses any other total and no block reads it. A
    /// compiled-schedule blob is an executable, not a run, and carries neither.
    pub(crate) skipped: f64,
    /// Runtime-only: an interrupted frame cannot be executed further or captured.
    pub(crate) frame_tainted: bool,
    /// Stable durable identity of the loaded model projection.
    pub(crate) model_id: DomainKey,
    /// Should-level semantic diagnostics from the load-time resolver. Assigned and shared as the
    /// schedule is.
    pub(crate) semantic_warnings: Arc<[oce_diag::Diagnostic]>,
    /// The record of the loaded program that a checkpoint counts a reference to, absent before the
    /// first load. A load builds it, a `resume` with edits builds another and nothing edits one,
    /// so it describes `model` as the last of them left it. Edits that are only staged
    /// (`params_dirty`) are not in it, and no state is captured or restored while there are any.
    pub(crate) program: Option<Arc<crate::state_program::ProgramRecord>>,
    /// The live parameter table (`08` §4): a dotted-path mirror of the model's block params.
    pub(crate) params: ParamTable,
    /// The tune-at-rest lifecycle gate (`08` §4); `Running` post-load.
    pub(crate) mode: RunMode,
    /// Set by an accepted `set_param` or `set_params`; drives the re-fold + re-instantiate on
    /// `resume`.
    pub(crate) params_dirty: bool,
    /// The typed IO inventory: built at load for frame preparation and latest-state inspection.
    /// Assigned and shared as the schedule is.
    pub(crate) io: Arc<IoInventory>,
    /// True only after a model has completed the full load path successfully.
    pub(crate) loaded: bool,
    /// Snapshot restore ([`Engine::restore_state`]) is a startup operation: open after a
    /// successful load, closed at the first mutation boundary. Snapshot-codec state, not storage.
    pub(crate) durable_restore_ready: bool,
    /// Process-local incarnation fence; retained artifacts keep old allocations alive (no ABA).
    pub(crate) frame_generation: Arc<FrameGeneration>,
    /// Lifetime-local complete-frame correlation, deliberately outside run state and its codecs.
    pub(crate) accepted_frame_sequence: u64,
    /// Warning records reused in place by slot-indexed frames ([`Engine::execute_slots`]): the
    /// latest accepted slot frame's warnings are a prefix, the rest retained capacity. Scratch
    /// outside run state and its codecs, observable only through a live [`crate::SlotFrame`].
    pub(crate) slot_warnings: Vec<crate::AssertEvent>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// The constructor: an empty engine with no model loaded and **no database** (D-OWNER-1).
    /// Loads and frames use [`crate::ExecutionMode::Checked`]. To run the reference equations,
    /// use [`Self::with_execution_mode`]. To declare how often the host runs frames, use
    /// [`Self::with_options`]: this constructor declares nothing. Never panics.
    #[must_use]
    pub fn new() -> Self {
        Self::with_options(crate::EngineOptions::default())
    }

    /// Construct an empty engine with a fixed execution mode. All loads and parameter rebuilds
    /// use this mode. To change it, restore a compatible continuation in a new target engine.
    /// It declares no frame period; [`Self::with_options`] sets both.
    #[must_use]
    pub fn with_execution_mode(mode: crate::ExecutionMode) -> Self {
        Self::with_options(crate::EngineOptions {
            execution_mode: mode,
            ..crate::EngineOptions::default()
        })
    }

    /// An engine with no model and no declared period.
    pub(crate) fn empty(mode: crate::ExecutionMode) -> Self {
        Self {
            checked: (mode == crate::ExecutionMode::Checked).then(Box::default),
            frame_period: None,
            cxf_byte_limit: crate::MAX_CXF_BYTES,
            non_finite_input_policy: crate::NonFiniteInputPolicy::default(),
            model: Arc::new(ModelGraph::new()),
            schedule: Arc::default(),
            blocks: Vec::new(),
            state: RunState::default(),
            prev_t: None,
            skipped: 0.0,
            frame_tainted: false,
            model_id: DomainKey::default(),
            semantic_warnings: Arc::default(),
            program: None,
            params: ParamTable::default(),
            mode: RunMode::Running,
            params_dirty: false,
            io: Arc::default(),
            loaded: false,
            durable_restore_ready: false,
            frame_generation: Arc::default(),
            accepted_frame_sequence: 0,
            slot_warnings: Vec::new(),
        }
    }

    /// Load a **hand-built**, already-flattened [`ModelGraph`] directly inside the crate, with **no
    /// parser** in front of it (CXF ingest in [`Engine::load_cxf`] shares this tail and supplies its
    /// top-composite model IRI).
    ///
    /// Instantiates each block from the `oce-blocks` registry by its `class_iri`, runs the
    /// `oce-graph` BUILD (direct-feedthrough DAG → deterministic Kahn schedule, hard-rejecting
    /// algebraic loops per CDL §7.16 and loops closed through a continuous block's state, which
    /// this engine does not yet solve), allocates the parameter-seeded run state, builds the IO
    /// inventory + parameter table, and projects the plain-data
    /// [`oce_model::resolved_model::ResolvedModel`]. No storage is touched. Replaces all per-run
    /// state, so calling it again reloads a fresh model.
    ///
    /// # Structural invariant
    /// `model` must be flattened before this tail. The tail runs the pure `oce-validate` structural
    /// gate before `oce-graph` consumes the graph, so malformed hand-built graphs become typed
    /// [`OcError::Validate`] failures instead of reaching hot-path arena indexing.
    ///
    /// # Model identity
    /// `model_iri` is `Some` only for CXF loads, where it is the top-composite `@id` from the
    /// resolver side-channel. `None` preserves the deterministic synthetic stable-hash fallback used
    /// by hand-built, resumed, and future non-CXF load paths.
    ///
    /// # Errors
    /// [`OcError::Validate`] if the graph is malformed; [`OcError::ContentId`] if it has no
    /// canonical content id (an unnamed non-reserved block, a `class_iri` not in the registry, an
    /// inconsistent reference), before any block is constructed; [`OcError::Build`] if the
    /// constructed blocks exceed [`oce_graph::MAX_CONSTRUCTED_WORDS`], the graph has an algebraic
    /// loop or its state exceeds [`oce_graph::MAX_STATE_WORDS`], in that order; [`OcError::Load`]
    /// if semantic resolution or the projection fails; [`OcError::State`] if no durable snapshot
    /// can be taken of it (a connector with no IRI, two blocks under one IRI), last. A test gives a hand-built graph the identities a load requires with `tests::common::identified` (issue
    /// #817). Never panics on host input covered by the validation seam (R-ERR-1).
    #[cfg(test)]
    pub(crate) fn build_model_in_memory(
        &mut self,
        model: ModelGraph,
        model_iri: Option<&str>,
    ) -> Result<(), OcError> {
        // Defense in depth for every in-crate caller: `oce-graph` assumes a validated graph and keeps
        // the tick/build arenas lean, so malformed hand-built graphs stop here as typed diagnostics.
        let validated = oce_validate::validate(&model)?;
        self.build_validated_model_in_memory(
            model,
            model_iri,
            validated.warnings,
            &mut DiagnosticCapture::new(false, DiagnosticStage::Validation),
        )
        .map(|_| ())
    }

    /// Build a graph that has already passed the structural gate, preserving prior diagnostics if a
    /// later registry, schedule, semantic or projection stage fails. On success the engine is
    /// committed and the plain-data [`LoadedModel`] is handed back; its `diagnostics` are every
    /// load diagnostic, in report order.
    pub(crate) fn build_validated_model_in_memory(
        &mut self,
        model: ModelGraph,
        model_iri: Option<&str>,
        mut diagnostics: Vec<oce_diag::Diagnostic>,
        capture: &mut DiagnosticCapture,
    ) -> Result<LoadedModel, OcError> {
        let result: Result<LoadedModel, OcError> = (|| {
            // The label budget (issue #815), after the validator's rules so a document's own
            // defect is reported first (issue #817), and before the inventory, the first thing
            // that copies a label for each connector that carries it.
            oce_validate::check_label_budget(&model)?;
            // The canonical encoding closes the load gate: a model with no content id is refused
            // (issue #817) and so is one past the budget (issue #815). Counted from the records,
            // before any block is constructed, so a model refused here costs its records and its
            // inventory, never its blocks.
            let io = IoInventory::build_at_load(&model);
            crate::content_id::check_canonical_encoding(&model, &io)?;
            // Resolve every block instance to its native impl up front — an unknown class is a typed
            // load error, never a panic (R-IMPL-2 / R-ERR-1).
            capture.enter(DiagnosticStage::Instantiation);
            let blocks =
                instantiate_blocks(&model, self.frame_period).map_err(|err| match err {
                    OcError::Build { source: refusal } => capture.build_refusal(refusal),
                    other => other,
                })?;
            // BUILD (off the tick): schedule + state. `?` on `compile` maps `BuildError` → `OcError`.
            capture.enter(DiagnosticStage::Schedule);
            let schedule = compile(&model, &blocks).map_err(|err| capture.build_refusal(err))?;
            let mut state =
                allocate_state(&model, &blocks).map_err(|err| capture.build_refusal(err))?;
            let candidate = self.execution_mode().build(&model, &blocks, &mut state)?;
            let params = ParamTable::build_at_load(&model);
            capture.enter(DiagnosticStage::Semantics);
            let mut semantics = oce_semantics::resolve(&model).map_err(|err| OcError::Load {
                detail: format!("semantic resolution failed: {err}"),
            })?;
            semantics.diagnostics = capture.semantic_warnings(semantics.diagnostics)?;
            diagnostics.extend(semantics.diagnostics.iter().cloned());
            capture.enter(DiagnosticStage::Projection);
            let resolved_model = project_resolved_model(&model, &semantics, model_iri, &io)?;
            // The last refusal before the commit: the model must have a durable snapshot (issue
            // #817), and its manifest and its snapshot, counted and not built, must each fit
            // `MAX_SNAPSHOT_BYTES` (issue #815). Capture separately validates live state.
            let program = crate::snapshot_fit::durable_program(
                &crate::state_manifest::ManifestSource {
                    model: &model,
                    blocks: &blocks,
                    schedule: &schedule,
                    state: &state,
                    frame_definitions: &io.frame_definitions,
                    frame_period: self.frame_period,
                },
                &resolved_model.model_id,
            )?;
            let semantic_warnings = semantics.diagnostics;
            // Commit boundary: every ordinary fallible stage is complete and nothing outside this
            // engine has been touched, so a refusal above leaves no external effect to compensate.
            let loaded = LoadedModel {
                interface: model.interface.clone(),
                model_id: resolved_model.model_id.clone(),
                model: resolved_model,
                io: io.clone(),
                semantic_warnings: semantic_warnings.clone(),
                diagnostics: Vec::new(),
            };
            self.model = Arc::new(model);
            self.blocks = blocks;
            self.schedule = Arc::new(schedule);
            self.state = state;
            if let Some(workspace) = self.checked.as_mut() {
                workspace.candidate = candidate;
            }
            self.io = Arc::new(io);
            self.params = params;
            self.mode = RunMode::Running;
            self.params_dirty = false;
            self.prev_t = None;
            self.skipped = 0.0;
            self.model_id = loaded.model_id.clone();
            self.semantic_warnings = semantic_warnings.into();
            self.program = Some(Arc::new(program));
            self.loaded = true;
            self.frame_generation = FrameGeneration::for_model(&self.model);
            self.durable_restore_ready = true;
            self.frame_tainted = false;
            Ok(loaded)
        })();
        match result {
            Ok(mut loaded) => {
                loaded.diagnostics = diagnostics;
                Ok(loaded)
            }
            Err(error) => Err(error.with_load_context(diagnostics)),
        }
    }

    /// Primary v1 ingest (D2: CXF JSON-LD only). Runs the Group A pipeline (`oce-cxf` resolve,
    /// which also lowers composites and grounds parameters → `oce-validate`), builds the
    /// `oce-graph` schedule via the shared crate-private build tail, and returns a [`LoadReport`]
    /// beside a plain-data [`LoadedModel`]. The returned `model_id` is the raw CXF top-composite
    /// `@id` carried by the resolver side-channel.
    /// Replaces all per-run state, so calling it again reloads a fresh model.
    ///
    /// The [`LoadedModel`] carries the resolved-model projection, the IO inventory and the load
    /// diagnostics as owned data. The engine keeps no storage backend and never persists it:
    /// a host that wants durability saves it through its own adapter after this call returns.
    ///
    /// The serialized length is checked against [`Self::cxf_byte_limit`] before parsing or
    /// engine mutation. On any returned error the prior in-memory executable and run image remain
    /// unchanged, and nothing outside the engine has been touched. This is not a panic/
    /// allocation-failure recovery guarantee. Successful reload replaces model-bound state
    /// and caches; prior ephemeral model references are invalid under their existing contract.
    ///
    /// ```
    /// use oce_api::{Engine, PointDirection};
    ///
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// let bytes = include_bytes!("../tests/fixtures/legacy_frame_add.jsonld");
    /// let mut engine = Engine::new();
    /// let (report, loaded) = engine.load_cxf(bytes)?;
    ///
    /// // Plain data, no store in scope: the projection and the IO inventory are owned values.
    /// assert_eq!(loaded.model_id, report.model_id);
    /// assert_eq!(loaded.model.model_id, loaded.model_id);
    /// assert!(!loaded.model.points.is_empty());
    /// let inputs: Vec<_> = loaded.input_points().collect();
    /// assert!(inputs.iter().any(|(path, _)| *path == "urn:legacy-frame:a"));
    /// assert!(loaded.io.iter().any(|point| point.direction == PointDirection::Out));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    /// Returns [`OcError`] on any ingest/validation/build failure (never panics; R-ERR-1):
    /// [`OcError::CxfTooLarge`], [`OcError::Cxf`], [`OcError::Validate`], [`OcError::Build`],
    /// or [`OcError::Load`]. The load also fails closed on a model it could not name or continue
    /// (issue #817, owner ruling of 2026-11-28): [`OcError::ContentId`] for a model with no
    /// canonical content id, and [`OcError::State`] for one no durable snapshot can be taken of.
    /// Only a hand-built model reaches either; no tracked CXF document does, so a document that
    /// loads always has an id and a snapshot. If a completed stage returned diagnostics or the
    /// failing semantic stage admitted warnings, [`OcError::LoadContext`] retains them in that
    /// order and exposes the terminal variant
    /// through [`std::error::Error::source`]. In Checked mode, [`OcError::CheckedLoad`] reports
    /// a zero-input extremum (`EmptyExtremum`), workspace reservation failure (`Reservation`)
    /// or a non-finite initialized value or source firing (`Numeric`).
    pub fn load_cxf(&mut self, bytes: &[u8]) -> Result<(LoadReport, LoadedModel), OcError> {
        self.load_cxf_pipeline(
            bytes,
            &mut DiagnosticCapture::new(false, DiagnosticStage::Import),
        )
    }

    /// Load CXF through the same pipeline as [`Self::load_cxf`], with immutable producer evidence.
    ///
    /// Captures every returned diagnostic at its actual producer boundary, independently of the
    /// legacy report. The receipt has its own revisioned machine order. Engine effects, the
    /// returned [`LoadedModel`], numerical behavior, error variants and legacy warning order
    /// remain unchanged. Allocates evidence only on this opt-in path; no runtime warning
    /// collection is enabled.
    ///
    /// # Errors
    /// Returns [`OperationFailure`] with prior evidence, terminal stage and original error context
    /// on any load failure, including failures without structured diagnostics. The terminal stage
    /// of a refusal is the stage the load is in: [`DiagnosticStage::Validation`] for a model with
    /// no canonical content id ([`OcError::ContentId`]) and [`DiagnosticStage::Projection`] for
    /// one no durable snapshot can be taken of ([`OcError::State`]), as for the canonical and the
    /// snapshot size budgets beside them (issue #817). As in [`Self::load_cxf`], Checked mode
    /// can refuse with [`OcError::CheckedLoad`] (`EmptyExtremum`, `Reservation` or `Numeric`).
    pub fn load_cxf_with_receipt(
        &mut self,
        bytes: &[u8],
    ) -> Result<(LoadReceipt, LoadedModel), OperationFailure> {
        let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Import);
        match self.load_cxf_pipeline(bytes, &mut capture) {
            Ok((report, loaded)) => Ok((LoadReceipt::new(report, capture), loaded)),
            Err(error) => Err(OperationFailure::new(error, capture)),
        }
    }

    fn load_cxf_pipeline(
        &mut self,
        bytes: &[u8],
        capture: &mut DiagnosticCapture,
    ) -> Result<(LoadReport, LoadedModel), OcError> {
        if bytes.len() > self.cxf_byte_limit {
            return Err(OcError::CxfTooLarge {
                actual_bytes: bytes.len(),
                limit_bytes: self.cxf_byte_limit,
            });
        }
        // 1. Resolve CXF → flat, ground ModelGraph (+ warning-only report; errors are Err here).
        //    The resolver owns all lowering: composites are flattened away, parameters grounded and
        //    array parameters normalized to per-element scalars, so no separate elaboration pass
        //    follows.
        let (mut model, report) = oce_cxf::import_cxf(bytes, &oce_cxf::ResolveOptions::default())?;
        let model_iri = report.model_iri.clone();
        capture.record(&report.diagnostics);
        let mut diagnostics = report.diagnostics;
        // 2. Deep gate: §7.10 unification (mutates the graph to propagate one-sided units), then
        //    the structural/type rules. A shall-violation propagates as OcError::Validate.
        capture.enter(DiagnosticStage::AttributeUnification);
        match oce_validate::unify_attributes(&mut model) {
            Ok(report) => {
                capture.record(&report.warnings);
                diagnostics.extend(report.warnings);
            }
            Err(error) => return Err(OcError::from(error).with_load_context(diagnostics)),
        }
        capture.enter(DiagnosticStage::Validation);
        match oce_validate::validate(&model) {
            Ok(report) => {
                capture.record(&report.warnings);
                diagnostics.extend(report.warnings);
            }
            Err(error) => return Err(OcError::from(error).with_load_context(diagnostics)),
        }
        // 3. The explicit gate above authorizes the validated tail. Hand-built callers still use
        //    `build_model_in_memory`, which validates defensively before entering this helper.
        let loaded = self.build_validated_model_in_memory(
            model,
            model_iri.as_deref(),
            diagnostics,
            capture,
        )?;
        let stateful_blocks = self
            .blocks
            .iter()
            .filter(|b| b.kind() == BlockKind::Stateful)
            .count();
        let report = LoadReport {
            model_id: self.model_id.clone(),
            warnings: loaded.diagnostics.clone(),
            io: self.io.summary(),
            block_count: self.model.blocks.len(),
            stateful_blocks,
        };
        Ok((report, loaded))
    }

    /// The frozen schedule (for trace tooling / determinism assertions; D6).
    ///
    /// This exposes an internal graph type and is retained only for compatibility with existing
    /// trace tooling. It is classified as implementation leakage for a future coordinated removal;
    /// new hosts should use output and topology facade views instead.
    #[must_use]
    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }
}

/// Instantiate every block instance from the `oce-blocks` registry for the declared frame period.
/// This loop of lookup and [`oce_blocks::RegistryEntry::build`] is shared by the validated load
/// tail, `Engine::resume` and `RunSeed::fresh_engine`, and each passes the engine's own period, so
/// they lay out one state for one program. An unknown `class_iri` is a typed [`OcError::Load`],
/// never a panic.
///
/// Each block is charged against the model-wide constructed budget
/// ([`oce_graph::MAX_CONSTRUCTED_WORDS`]) as soon as it is constructed, with the accumulator the
/// blob decoder uses. The first block that takes the total past the budget is dropped with the
/// blocks before it and the build is refused: [`OcError::Build`] carrying
/// [`oce_graph::BuildError::ConstructedTooLarge`]. So the blocks this call returns never exceed
/// the budget, whatever a document's parameters size. That bounds one set of blocks, not the
/// engine: `Engine::resume` calls this while the blocks of the loaded model are still alive, and
/// `Engine::compile_blob` decodes the bytes it encoded (a second set, under the decoder's same
/// budget) beside them, so for the length of either call up to twice the budget is held
/// (issue #722).
pub(crate) fn instantiate_blocks(
    model: &ModelGraph,
    frame_period: Option<FramePeriod>,
) -> Result<Vec<Box<dyn Block>>, OcError> {
    let mut blocks: Vec<Box<dyn Block>> = Vec::with_capacity(model.blocks.len());
    let mut constructed = ConstructedBudget::new();
    for blk in &model.blocks {
        let entry = lookup(&blk.class_iri).ok_or_else(|| OcError::Load {
            detail: format!("unknown block class: {}", blk.class_iri),
        })?;
        let block = entry.build(&blk.params, frame_period);
        #[cfg(test)]
        let block = test_constructor::wrap(blk, block);
        oce_graph::charge_instance(&mut constructed, model, blk.id, block.as_ref())?;
        blocks.push(block);
    }
    Ok(blocks)
}

/// A test-only seam in [`instantiate_blocks`]: a test installs a function that may replace the
/// registry's instance of a block with one of its own, on the load and on `resume` alike, so a
/// block whose feedthrough depends on a parameter no `set_param` check knows about can be loaded
/// and edited (issue #791). Thread-local, and empty unless a test installs one.
#[cfg(test)]
pub(crate) mod test_constructor {
    use std::cell::Cell;

    use oce_blocks::Block;
    use oce_model::BlockInstance;

    /// Given the model's instance and the registry's block, the block to run instead, or the
    /// registry's back.
    pub(crate) type Wrap = fn(&BlockInstance, Box<dyn Block>) -> Box<dyn Block>;

    thread_local! {
        static INSTALLED: Cell<Option<Wrap>> = const { Cell::new(None) };
    }

    /// Install `wrap` on this thread until the returned guard drops.
    pub(crate) fn install(wrap: Wrap) -> Installed {
        INSTALLED.set(Some(wrap));
        Installed
    }

    /// Uninstalls the seam when dropped.
    pub(crate) struct Installed;

    impl Drop for Installed {
        fn drop(&mut self) {
            INSTALLED.set(None);
        }
    }

    pub(super) fn wrap(instance: &BlockInstance, block: Box<dyn Block>) -> Box<dyn Block> {
        match INSTALLED.get() {
            Some(wrap) => wrap(instance, block),
            None => block,
        }
    }
}

/// Test inspection keys in connector declaration order, including metadata-only String outputs.
#[must_use]
#[cfg(test)]
pub(crate) fn out_connector_paths(model: &ModelGraph) -> Vec<String> {
    model
        .connectors
        .iter()
        .filter(|c| c.dir == oce_model::Dir::Out)
        .map(|c| crate::io::connector_path(c.iri.as_deref(), c.id))
        .collect()
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "engine_constructed_budget_tests.rs"]
mod constructed_budget_tests;
