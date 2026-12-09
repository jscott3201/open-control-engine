//! Construction and error translation for the facade's fixed execution mode.

use crate::{CheckedLoadError, Engine, NonFiniteInputPolicy, NumericFault, NumericOrigin, OcError};
use oce_blocks::{Block, Diagnostics};
use oce_graph::{
    RunState,
    frame::{Candidate, CheckedFrameError, FrameDriver, FrameInputs},
};
use oce_model::ModelGraph;
use std::sync::Arc;

/// Numeric execution contract, independent of boundary admission and run/halt state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
#[repr(u8)]
pub enum ExecutionMode {
    /// Preserve the reference equations' IEEE results.
    #[default]
    Reference = 0,
    /// Refuse the first live non-finite value without committing the attempted frame.
    Checked = 1,
}

impl ExecutionMode {
    pub(crate) fn build(
        self,
        model: &ModelGraph,
        blocks: &[Box<dyn Block>],
        state: &mut RunState,
    ) -> Result<Option<Candidate>, OcError> {
        if self == Self::Reference {
            return Ok(None);
        }
        Candidate::build(model, blocks, state)
            .map(Some)
            .map_err(|reason| {
                let index = match reason {
                    CheckedLoadError::EmptyExtremum { index, .. } => Some(index),
                    CheckedLoadError::Numeric(NumericFault {
                        origin: NumericOrigin::Block { index, .. },
                        ..
                    }) => Some(index),
                    _ => None,
                };
                let subject = index.and_then(|i| model.blocks[i as usize].instance_iri.clone());
                OcError::CheckedLoad { reason, subject }
            })
    }
}

impl Engine {
    /// The mode fixed by the constructor, including before the first load.
    #[must_use]
    pub fn execution_mode(&self) -> ExecutionMode {
        self.execution_mode
    }

    pub(crate) fn numeric_subject(&self, fault: NumericFault) -> Option<Arc<str>> {
        match fault.origin {
            NumericOrigin::BoundaryInput { slot } => {
                // build_inputs groups targets by connector IRI. Reuse the authored path;
                // a boundary refusal does not need to allocate a copy of it.
                let path = &self.io.frame_definitions[slot].path;
                let target = self.io.input_binding(path)?.targets.first()?;
                self.model.connectors[target.0 as usize].iri.clone()
            }
            NumericOrigin::Block { index, .. } => {
                self.model.blocks[index as usize].instance_iri.clone()
            }
            _ => None,
        }
    }

    pub(crate) fn execution_refusal(&self, error: CheckedFrameError) -> OcError {
        match error {
            CheckedFrameError::Admission(reason) => self.frame_refusal(reason),
            CheckedFrameError::Numeric(fault) => OcError::Numeric {
                subject: self.numeric_subject(fault),
                fault,
            },
            CheckedFrameError::WarningStorage => OcError::WarningStorage,
        }
    }
}

pub(crate) fn execute<I: FrameInputs + ?Sized>(
    candidate: Option<&mut Candidate>,
    mut driver: FrameDriver<'_>,
    time: f64,
    inputs: &I,
    policy: NonFiniteInputPolicy,
    sink: &dyn Diagnostics,
) -> Result<u64, CheckedFrameError> {
    match candidate {
        Some(candidate) => candidate.execute(&mut driver, time, inputs, policy, sink),
        None => driver
            .execute(time, inputs, policy, sink)
            .map_err(CheckedFrameError::Admission),
    }
}
