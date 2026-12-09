//! Private checked frame transaction. The reference driver owns none of these buffers.

use alloc::{string::String, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    mem,
};

use oce_blocks::{Diagnostics, numeric::Probe};

use super::{FrameDriver, FrameInputs, FrameRefusal, NonFiniteInputPolicy, stage};
use crate::{
    EvalContext, RunState,
    tick::{EvaluationFault, eval_frame},
};

/// Allocation/size refusal at checked build or decode, before any frame can run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CandidateUnavailable;

#[derive(Debug, PartialEq)]
pub(crate) enum CheckedRefusal {
    Admission(FrameRefusal),
    Numeric(EvaluationFault),
    WarningStorage,
}

#[derive(Default)]
struct Warnings {
    // Two successive UTF-8 spans per record; offsets remain valid when the buffer moves.
    text: String,
    records: Vec<(usize, usize, f64)>,
    unavailable: bool,
    #[cfg(test)]
    record_limit: Option<usize>,
}

struct WarningBuffer<'a>(RefCell<&'a mut Warnings>);

impl Diagnostics for WarningBuffer<'_> {
    fn warn(&self, source: &str, message: &str, time: f64) {
        let mut warnings = self.0.borrow_mut();
        if warnings.unavailable {
            return;
        }
        let size = source.len().checked_add(message.len());
        // Exercise a real try_reserve error on the selected record without exhausting the host.
        #[cfg(test)]
        let size = if warnings.record_limit == Some(warnings.records.len()) {
            Some(usize::MAX)
        } else {
            size
        };
        if size.is_none_or(|size| warnings.text.try_reserve(size).is_err())
            || warnings.records.try_reserve(1).is_err()
        {
            warnings.unavailable = true;
            return;
        }
        warnings.text.push_str(source);
        let split = warnings.text.len();
        warnings.text.push_str(message);
        let end = warnings.text.len();
        warnings.records.push((split, end, time));
    }
}

impl Warnings {
    fn deliver(&self, sink: &dyn Diagnostics) {
        let mut start = 0;
        for &(split, end, time) in &self.records {
            sink.warn(&self.text[start..split], &self.text[split..end], time);
            start = end;
        }
    }

    fn clear(&mut self) {
        self.records.clear();
        self.text.clear();
        self.unavailable = false;
    }
}

fn reserved<T>(len: usize) -> Result<Vec<T>, CandidateUnavailable> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(len)
        .map_err(|_| CandidateUnavailable)?;
    Ok(values)
}

fn workspace<T: Clone>(live: &[T]) -> Result<Vec<T>, CandidateUnavailable> {
    let mut values = reserved(live.len())?;
    values.extend_from_slice(live);
    Ok(values)
}

/// Reserved on top of the admitted state, never by a reference build.
pub(crate) struct Candidate {
    state: RunState,
    warnings: Warnings,
    #[cfg(test)]
    pub(crate) discarded_warnings: (usize, bool),
}

impl Candidate {
    #[cfg(test)]
    pub(crate) fn limit_warning_records(&mut self, limit: usize) {
        self.warnings.record_limit = Some(limit);
    }

    pub(crate) fn reserve(live: &RunState) -> Result<Self, CandidateUnavailable> {
        Self::reserve_with_limit(live, usize::MAX)
    }

    fn reserve_with_limit(
        live: &RunState,
        available_bytes: usize,
    ) -> Result<Self, CandidateUnavailable> {
        // Each existing slice fits in address space. Their sum may not on a small target.
        let bytes = [
            size_of_val(live.values.as_slice()),
            size_of_val(live.words.as_slice()),
            size_of_val(live.scratch.as_slice()),
            size_of_val(live.shadow_scratch.as_slice()),
            live.shadow_w.len(),
            live.shadow_s.len(),
            live.shadow_i.len(),
        ]
        .into_iter()
        .try_fold(0usize, usize::checked_add)
        .ok_or(CandidateUnavailable)?;
        if bytes > available_bytes {
            return Err(CandidateUnavailable);
        }
        Ok(Self {
            state: RunState {
                values: workspace(&live.values)?,
                words: workspace(&live.words)?,
                scratch: workspace(&live.scratch)?,
                shadow_scratch: workspace(&live.shadow_scratch)?,
                shadow_w: workspace(&live.shadow_w)?,
                shadow_s: workspace(&live.shadow_s)?,
                shadow_i: workspace(&live.shadow_i)?,
                ..RunState::default()
            },
            warnings: Warnings::default(),
            #[cfg(test)]
            discarded_warnings: (0, false),
        })
    }

    /// `driver` owns the state for which these arrays were reserved.
    pub(crate) fn execute<I: FrameInputs + ?Sized>(
        &mut self,
        driver: &mut FrameDriver<'_>,
        time: f64,
        inputs: &I,
        policy: NonFiniteInputPolicy,
        diagnostics: &dyn Diagnostics,
    ) -> Result<u64, CheckedRefusal> {
        let next = driver
            .admit(time, inputs, policy)
            .map_err(CheckedRefusal::Admission)?;
        // A trusted restore can clear taint after evaluation or delivery unwound.
        // Its next admitted attempt starts with no warnings from that run.
        self.warnings.clear();
        *driver.tainted = true;
        let live = &mut driver.state;
        self.state.values.clone_from(&live.values);
        self.state.words.clone_from(&live.words);
        // Some scratch tails and the initial-event flags are not rewritten every frame.
        // Preserve those too: the entire accepted RunState is visible through decoded().
        self.state.scratch.clone_from_slice(&live.scratch);
        self.state
            .shadow_scratch
            .clone_from_slice(&live.shadow_scratch);
        self.state.shadow_w.copy_from_slice(&live.shadow_w);
        self.state.shadow_s.copy_from_slice(&live.shadow_s);
        self.state.shadow_i.copy_from_slice(&live.shadow_i);
        stage(&mut self.state.values, inputs);
        let fault = Cell::new(None);
        let result = eval_frame(
            &mut EvalContext {
                model: driver.model,
                schedule: driver.schedule,
                blocks: driver.blocks,
                diagnostics: &WarningBuffer(RefCell::new(&mut self.warnings)),
                state: &mut self.state,
                initial: driver.prev_t.is_none(),
            },
            time,
            Probe::recording(&fault),
            Some((&live.slots, &live.slot_of)),
        );
        let warnings = &mut self.warnings;
        let refusal = match result {
            Err(fault) => Some(CheckedRefusal::Numeric(fault)),
            Ok(()) if warnings.unavailable => Some(CheckedRefusal::WarningStorage),
            Ok(()) => None,
        };
        if let Some(reason) = refusal {
            #[cfg(test)]
            {
                self.discarded_warnings = (warnings.records.len(), warnings.unavailable);
            }
            self.state.values.clear();
            self.state.words.clear();
            warnings.clear();
            *driver.tainted = false;
            return Err(reason);
        }
        // The directory belongs to the model. Swap it into the new image, then install
        // the entire image, including the accepted gather and event workspace.
        mem::swap(&mut live.slots, &mut self.state.slots);
        mem::swap(&mut live.slot_of, &mut self.state.slot_of);
        mem::swap(*live, &mut self.state);
        *driver.prev_t = Some(time);
        *driver.sequence = next;
        // An unwinding host callback may already have consumed warnings. Never retry it.
        warnings.deliver(diagnostics);
        warnings.clear();
        *driver.tainted = false;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oce_model::Value;

    #[test]
    fn candidate_budget_includes_connectors_as_well_as_words() {
        let state = RunState {
            values: vec![Value::Real(3.0); 3],
            words: vec![1; 32],
            ..RunState::default()
        };
        let bytes = size_of_val(state.values.as_slice()) + size_of_val(state.words.as_slice());
        assert!(matches!(
            Candidate::reserve_with_limit(&state, bytes - 1),
            Err(CandidateUnavailable)
        ));
        let candidate = Candidate::reserve_with_limit(&state, bytes).unwrap();
        assert_eq!(candidate.state.values.len(), state.values.len());
        assert!(
            candidate
                .state
                .values
                .iter()
                .zip(&state.values)
                .all(|(a, b)| a.bit_eq(b))
        );
        assert_eq!(candidate.state.words, state.words);
        assert!(matches!(
            reserved::<Value>(usize::MAX),
            Err(CandidateUnavailable)
        ));
    }

    // A valid layout larger than the entire user address space on these hosts. Unlike
    // CapacityOverflow this reaches the allocator; it cannot consume physical memory.
    #[cfg(all(
        target_pointer_width = "64",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(target_os = "macos", target_os = "linux")
    ))]
    #[test]
    fn allocator_refusal_of_a_valid_layout_maps_to_candidate_unavailable() {
        let words = 1usize << 59;
        let layout = core::alloc::Layout::array::<u64>(words).unwrap();
        let attempts = allocation_counter::measure(|| {
            assert!(matches!(reserved::<u64>(words), Err(CandidateUnavailable)));
        });
        assert_eq!(
            (attempts.count_total, attempts.bytes_total),
            (1, layout.size() as u64)
        );
    }
}
