//! Reuse a validated load without retaining a run or its mutable state.

use std::sync::Arc;

use oce_graph::{Schedule, allocate_state};
use oce_model::{ModelGraph, resolved_model::DomainKey};

use crate::engine::{FrameGeneration, instantiate_blocks};
use crate::io::IoInventory;
use crate::{
    Engine, EngineStateError, ExecutionMode, NonFiniteInputPolicy, OcError, ParamTable, RunMode,
};

/// An immutable, process-local validated load for starting independent runs.
///
/// Created by [`Engine::into_run_seed`]. The seed retains the graph, schedule, I/O,
/// load metadata and host settings, but no state template. It has no stored form.
/// Use a checkpoint or snapshot instead to continue an existing run.
pub struct RunSeed {
    model: Arc<ModelGraph>,
    schedule: Schedule,
    io: IoInventory,
    model_id: DomainKey,
    semantic_warnings: Vec<oce_diag::Diagnostic>,
    execution_mode: ExecutionMode,
    cxf_byte_limit: usize,
    non_finite_input_policy: NonFiniteInputPolicy,
}

impl Engine {
    /// Consume a pristine load for reuse within this process.
    ///
    /// The engine must be loaded, running, clean and untainted, with no previous
    /// time, no frame accepted in its lifetime and durable restore still available.
    /// Drop prepared frames and slot maps for the current generation first.
    /// A halt followed by a clean resume is allowed.
    ///
    /// On refusal returns the original engine intact alongside
    /// `OcError::State(EngineStateError::NotPristine)`.
    pub fn into_run_seed(self) -> Result<RunSeed, (Box<Engine>, OcError)> {
        if !self.loaded
            || self.mode != RunMode::Running
            || self.params_dirty
            || self.frame_tainted
            || self.prev_t.is_some()
            || self.accepted_frame_sequence != 0
            || !self.durable_restore_ready
            // Prepared frames and slot maps both retain this incarnation.
            || Arc::strong_count(&self.frame_generation) != 1
        {
            return Err((
                Box::new(self),
                OcError::State(EngineStateError::NotPristine),
            ));
        }
        Ok(RunSeed {
            execution_mode: self.execution_mode(),
            model: self.model,
            schedule: self.schedule,
            io: self.io,
            model_id: self.model_id,
            semantic_warnings: self.semantic_warnings,
            cxf_byte_limit: self.cxf_byte_limit,
            non_finite_input_policy: self.non_finite_input_policy,
        })
    }
}

impl RunSeed {
    /// Start an independent running engine at the original load's initial state.
    ///
    /// Each child inherits the execution mode, CXF byte limit and non-finite input
    /// policy. It shares the graph until a parameter rebuild detaches it, but has
    /// its own blocks, state, frame generation and sequence starting at zero.
    ///
    /// Returns [`OcError::Load`] for an unknown class, [`OcError::Build`] for
    /// construction or state limits, or [`OcError::CheckedLoad`] if checked
    /// initialization fails. The seed remains reusable.
    pub fn fresh_engine(&self) -> Result<Engine, OcError> {
        let blocks = instantiate_blocks(&self.model)?;
        let mut state = allocate_state(&self.model, &blocks)?;
        let candidate = self
            .execution_mode
            .build(&self.model, &blocks, &mut state)?;
        let mut child = Engine::with_execution_mode(self.execution_mode);
        if let Some(workspace) = child.checked.as_mut() {
            workspace.candidate = candidate;
        }
        child.model = Arc::clone(&self.model);
        child.blocks = blocks;
        child.state = state;
        child.params = ParamTable::build_at_load(&self.model);
        child.schedule = self.schedule.clone();
        child.io = self.io.clone();
        child.model_id = self.model_id.clone();
        child.semantic_warnings = self.semantic_warnings.clone();
        child.cxf_byte_limit = self.cxf_byte_limit;
        child.non_finite_input_policy = self.non_finite_input_policy;
        child.frame_generation = FrameGeneration::for_model(&self.model);
        child.loaded = true;
        child.durable_restore_ready = true;
        Ok(child)
    }
}

#[cfg(test)]
#[path = "run_seed_tests.rs"]
mod tests;
