//! Reuse a validated load without retaining a run or its mutable state.

use std::{fmt, sync::Arc};

use oce_blocks::FramePeriod;
use oce_graph::{Schedule, allocate_state};
use oce_model::{ModelGraph, resolved_model::DomainKey};

use crate::engine::{FrameGeneration, instantiate_blocks};
use crate::io::IoInventory;
use crate::state_program::ProgramRecord;
use crate::{
    Engine, EngineStateError, ExecutionMode, NonFiniteInputPolicy, OcError, ParamTable, RunMode,
};

/// An immutable, process-local validated load for starting independent runs.
///
/// Created by [`Engine::into_run_seed`]. The seed retains the graph, schedule, I/O,
/// load metadata, the program record that its children's checkpoints refer to and host settings,
/// the declared frame period among them, but no state template. It has no stored form.
/// Use a checkpoint or snapshot instead to continue an existing run.
///
/// Its children share what it retains instead of copying it. When the seed is dropped first,
/// they keep alive what they still share: a child has a graph of its own after a parameter
/// rebuild, and nothing of the seed's after a reload.
///
/// `RunSeed` is `Send + Sync`. It deliberately does not implement `Clone`: any number of
/// children can start from one seed. Share `&RunSeed` or `Arc<RunSeed>`.
///
/// ```
/// use oce_api::{Engine, OcError};
/// # fn main() -> Result<(), OcError> {
/// let mut source = Engine::new();
/// let _ = source.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
/// let seed = source.into_run_seed().map_err(|(_, error)| error)?;
/// let first = seed.fresh_engine()?;
/// let second = seed.fresh_engine()?;
/// assert_eq!(first.content_id()?, second.content_id()?);
/// # Ok(())
/// # }
/// ```
pub struct RunSeed {
    model: Arc<ModelGraph>,
    schedule: Arc<Schedule>,
    io: Arc<IoInventory>,
    model_id: DomainKey,
    semantic_warnings: Arc<[oce_diag::Diagnostic]>,
    program: Arc<ProgramRecord>,
    execution_mode: ExecutionMode,
    frame_period: Option<FramePeriod>,
    cxf_byte_limit: usize,
    non_finite_input_policy: NonFiniteInputPolicy,
}

impl fmt::Debug for RunSeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunSeed")
            .field("blocks", &self.model.blocks.len())
            .field("execution_mode", &self.execution_mode)
            .field("frame_period", &self.frame_period)
            .field("semantic_warnings", &self.semantic_warnings.len())
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// Consume a pristine load for reuse within this process.
    ///
    /// The engine must be loaded, running, clean and untainted, with no previous
    /// time, no frame accepted in its lifetime and durable restore still available.
    /// Drop prepared frames and slot maps for the current generation first.
    /// A halt followed by a clean resume is allowed.
    ///
    /// # Errors
    /// On refusal returns the original engine intact alongside
    /// `OcError::State { source: EngineStateError::NotPristine }`.
    ///
    /// # Panics
    /// Never panics.
    ///
    /// # Allocation failure
    /// Success moves existing allocations. Boxing a refused engine uses the
    /// standard allocation failure handler, which may abort the process.
    pub fn into_run_seed(self) -> Result<RunSeed, (Box<Engine>, OcError)> {
        let pristine = self.loaded
            && self.mode == RunMode::Running
            && !self.params_dirty
            && !self.frame_tainted
            && self.prev_t.is_none()
            && self.accepted_frame_sequence == 0
            && self.durable_restore_ready
            // Prepared frames and slot maps both retain this incarnation.
            && Arc::strong_count(&self.frame_generation) == 1;
        let program = match &self.program {
            Some(program) if pristine => Arc::clone(program),
            _ => {
                return Err((
                    Box::new(self),
                    OcError::State {
                        source: EngineStateError::NotPristine,
                    },
                ));
            }
        };
        let execution_mode = self.execution_mode();
        // Decide explicitly which fields travel whenever Engine grows.
        let Engine {
            model,
            schedule,
            io,
            model_id,
            semantic_warnings,
            frame_period,
            cxf_byte_limit,
            non_finite_input_policy,
            program: _,
            checked: _,
            blocks: _,
            state: _,
            prev_t: _,
            skipped: _,
            frame_tainted: _,
            params: _,
            mode: _,
            params_dirty: _,
            loaded: _,
            durable_restore_ready: _,
            frame_generation: _,
            accepted_frame_sequence: _,
            slot_warnings: _,
        } = self;
        Ok(RunSeed {
            execution_mode,
            frame_period,
            model,
            schedule,
            io,
            model_id,
            semantic_warnings,
            program,
            cxf_byte_limit,
            non_finite_input_policy,
        })
    }
}

impl RunSeed {
    /// Start an independent running engine at the original load's initial state.
    ///
    /// Each child inherits the execution mode, declared frame period, CXF byte limit and
    /// non-finite input policy, and it cannot choose another period. It shares the seed's
    /// schedule, I/O inventory and load metadata, and the graph until a parameter rebuild
    /// detaches it. It has its own blocks, state, parameter table, frame generation and sequence
    /// starting at zero, so no child observes another's run or edits.
    ///
    /// # Errors
    /// In either mode, failure to reserve the state words returns
    /// `OcError::Build { source: BuildError::StateTooLarge { .. } }` even when the state
    /// fits the size limit. Checked workspace reservation can also fail with
    /// [`OcError::CheckedLoad`] (`Reservation`). Either leaves the seed reusable.
    ///
    /// The initializers also propagate [`OcError::Load`] for an unknown class,
    /// [`OcError::Build`] for exceeded construction or state limits and
    /// `CheckedLoad` for `EmptyExtremum` or `Numeric`. These model-dependent
    /// checks already passed for this seed's model and execution mode.
    ///
    /// # Panics
    /// Never panics.
    ///
    /// # Allocation failure
    /// State-word reservation is fallible: on
    /// `OcError::Build { source: BuildError::StateTooLarge { .. } }`, the host can retry
    /// with the same seed. Outside this and the checked workspace reservation,
    /// allocations such as blocks, state slots and the parameter table use the
    /// standard allocation failure handler, which may abort the process.
    pub fn fresh_engine(&self) -> Result<Engine, OcError> {
        let blocks = instantiate_blocks(&self.model, self.frame_period)?;
        let mut state = allocate_state(&self.model, &blocks)?;
        let candidate = self
            .execution_mode
            .build(&self.model, &blocks, &mut state)?;
        Ok(Engine {
            checked: candidate.map(|candidate| {
                Box::new(crate::execution_mode::CheckedWorkspace {
                    candidate: Some(candidate),
                })
            }),
            model: Arc::clone(&self.model),
            blocks,
            state,
            params: ParamTable::build_at_load(&self.model),
            schedule: Arc::clone(&self.schedule),
            io: Arc::clone(&self.io),
            model_id: self.model_id.clone(),
            semantic_warnings: Arc::clone(&self.semantic_warnings),
            program: Some(Arc::clone(&self.program)),
            frame_period: self.frame_period,
            cxf_byte_limit: self.cxf_byte_limit,
            non_finite_input_policy: self.non_finite_input_policy,
            frame_generation: FrameGeneration::for_model(&self.model),
            loaded: true,
            durable_restore_ready: true,
            prev_t: None,
            skipped: 0.0,
            frame_tainted: false,
            mode: RunMode::Running,
            params_dirty: false,
            accepted_frame_sequence: 0,
            slot_warnings: Vec::new(),
        })
    }
}

#[cfg(test)]
#[path = "run_seed_allocations.rs"]
mod allocations;

#[cfg(test)]
#[path = "run_seed_tests.rs"]
mod tests;
