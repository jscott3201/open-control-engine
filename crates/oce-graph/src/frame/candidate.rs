//! Private checked frame transaction. The reference driver owns none of these buffers.

use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    mem,
};

use oce_blocks::{Block, Diagnostics, numeric::Probe};
use oce_model::{Model, Value};

use super::{
    CheckedFrameError, CheckedLoadError, FrameDriver, FrameInputs, NonFiniteInputPolicy,
    NumericFault, NumericKind, NumericOrigin, stage,
};
use crate::{
    EvalContext, RunState,
    tick::{check_continuation, eval_frame, seed_state},
};

/// Allocation/size refusal at checked build or decode, before any frame can run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CandidateUnavailable;

#[derive(Default)]
struct Warnings {
    // Two successive UTF-8 spans per record; offsets remain valid when the buffer moves.
    text: String,
    records: Vec<WarningRecord>,
    unavailable: bool,
    record_limit: usize,
    text_limit: usize,
}

struct WarningRecord {
    split: usize,
    end: usize,
    time: f64,
    block_index: u32,
    code: oce_blocks::RuntimeWarningCode,
}

// Keep the checked-warning reservation in the host budgets tied to both built image layouts.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<WarningRecord>() == 32);
#[cfg(all(
    target_pointer_width = "32",
    any(target_arch = "arm", target_arch = "riscv32")
))]
const _: () = assert!(size_of::<WarningRecord>() == 24);

struct WarningBuffer<'a>(RefCell<&'a mut Warnings>);

impl Diagnostics for WarningBuffer<'_> {
    fn warn(
        &self,
        source: &str,
        block_index: u32,
        code: oce_blocks::RuntimeWarningCode,
        message: &str,
        time: f64,
    ) {
        let mut warnings = self.0.borrow_mut();
        if warnings.unavailable {
            return;
        }
        let remaining = warnings.text_limit - warnings.text.len();
        if warnings.records.len() >= warnings.record_limit
            || source
                .len()
                .checked_add(message.len())
                .is_none_or(|size| size > remaining)
        {
            warnings.unavailable = true;
            return;
        }
        warnings.text.push_str(source);
        let split = warnings.text.len();
        warnings.text.push_str(message);
        let end = warnings.text.len();
        warnings.records.push(WarningRecord {
            split,
            end,
            time,
            block_index,
            code,
        });
    }
}

impl Warnings {
    fn reserve(records: usize, bytes: usize) -> Result<Self, CandidateUnavailable> {
        let mut text = String::new();
        text.try_reserve_exact(bytes)
            .map_err(|_| CandidateUnavailable)?;
        Ok(Self {
            text,
            records: reserved(records)?,
            record_limit: records,
            text_limit: bytes,
            unavailable: false,
        })
    }

    fn deliver(&self, sink: &dyn Diagnostics) {
        let mut start = 0;
        for record in &self.records {
            sink.warn(
                &self.text[start..record.split],
                record.block_index,
                record.code,
                &self.text[record.split..record.end],
                record.time,
            );
            start = record.end;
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
#[doc(hidden)]
pub struct Candidate {
    state: RunState,
    warnings: Warnings,
    // The block directory belongs to the live image through moves, commits and restores.
    // Compare its allocation address only; it is never dereferenced through this token.
    directory: usize,
    arena_lengths: (usize, usize),
    #[cfg(test)]
    pub(crate) discarded_warnings: (usize, bool),
}

impl Candidate {
    #[cfg(test)]
    pub(crate) fn for_test_emitter(live: &RunState, records: usize, bytes: usize) -> Self {
        let mut candidate = Self::reserve_with_limit(live, usize::MAX).unwrap();
        candidate.warnings = Warnings::reserve(records, bytes).unwrap();
        candidate
    }

    #[cfg(test)]
    pub(crate) fn limit_warning_records(&mut self, limit: usize) {
        self.warnings.record_limit = limit.min(self.warnings.records.capacity());
    }

    /// Check a fresh validated model's initialization and reserve its transaction workspace.
    /// Call before installing the model, and again on a parameter rebuild.
    ///
    /// # Errors
    /// Refuses empty extrema, non-finite seeds, or a size or allocation failure.
    pub fn build(
        model: &Model,
        blocks: &[Box<dyn Block>],
        live: &mut RunState,
    ) -> Result<Self, CheckedLoadError> {
        let mut records = 0usize;
        let mut bytes = 0usize;
        for (instance, block) in model.blocks.iter().zip(blocks) {
            let class = block.signature().class_path;
            if instance.inputs.is_empty()
                && matches!(class, "CDL.Reals.MultiMin" | "CDL.Reals.MultiMax")
            {
                return Err(CheckedLoadError::EmptyExtremum {
                    index: instance.id.0,
                    class,
                });
            }
            if let Some(length) = oce_blocks::warning_message_bytes(class, &instance.params) {
                records = records
                    .checked_add(1)
                    .ok_or(CheckedLoadError::Reservation)?;
                bytes = bytes
                    .checked_add(class.len())
                    .and_then(|n| n.checked_add(length))
                    .ok_or(CheckedLoadError::Reservation)?;
            }
        }
        let cell = Cell::new(None);
        seed_state(
            model,
            blocks,
            &live.slots,
            &mut live.words,
            &mut live.values,
            Probe::recording(&cell),
        )
        .map_err(|fault| CheckedLoadError::Numeric {
            source: NumericFault::block(blocks, fault),
        })?;
        let mut candidate = Self::reserve_with_limit(live, usize::MAX)
            .map_err(|_| CheckedLoadError::Reservation)?;
        candidate.warnings =
            Warnings::reserve(records, bytes).map_err(|_| CheckedLoadError::Reservation)?;
        Ok(candidate)
    }

    /// Check structurally validated connector values and occupied state before restoring them.
    ///
    /// # Errors
    /// Returns the first non-finite live value. Does not mutate the executable.
    pub fn check_restore(
        model: &Model,
        blocks: &[Box<dyn Block>],
        live: &RunState,
        words: &[u64],
        values: &[Value],
    ) -> Result<(), NumericFault> {
        let cell = Cell::new(None);
        check_continuation(
            model,
            blocks,
            &live.slots,
            words,
            values,
            Probe::recording(&cell),
        )
        .map_err(|fault| NumericFault::block(blocks, fault))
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
            directory: live.slot_of.as_ptr().addr(),
            arena_lengths: (live.values.len(), live.words.len()),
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

    /// Execute one transaction for the model for which these arrays were reserved.
    /// Deliver warnings in order only after commit. An unwind leaves the driver tainted.
    ///
    /// # Errors
    /// A mismatched state, admission, numeric and warning-storage refusals preserve
    /// the live image and clock. A pairing refusal never taints the driver.
    pub fn execute<I: FrameInputs + ?Sized>(
        &mut self,
        driver: &mut FrameDriver<'_>,
        time: f64,
        inputs: &I,
        policy: NonFiniteInputPolicy,
        diagnostics: &dyn Diagnostics,
    ) -> Result<u64, CheckedFrameError> {
        let live = &driver.state;
        if self.directory != live.slot_of.as_ptr().addr()
            || self.arena_lengths != (live.values.len(), live.words.len())
            || self.state.scratch.len() != live.scratch.len()
            || self.state.shadow_scratch.len() != live.shadow_scratch.len()
            || self.state.shadow_w.len() != live.shadow_w.len()
            || self.state.shadow_s.len() != live.shadow_s.len()
            || self.state.shadow_i.len() != live.shadow_i.len()
        {
            return Err(CheckedFrameError::CandidateMismatch);
        }
        let next = driver
            .admit(time, inputs, policy)
            .map_err(|source| CheckedFrameError::Admission { source })?;
        if policy == NonFiniteInputPolicy::Admit {
            for slot in 0..inputs.slot_count() {
                if let Value::Real(value) = inputs.value(slot)
                    && !value.is_finite()
                {
                    let kind = if value.is_nan() {
                        NumericKind::Nan
                    } else if value.is_sign_negative() {
                        NumericKind::NegativeInfinity
                    } else {
                        NumericKind::PositiveInfinity
                    };
                    return Err(CheckedFrameError::Numeric {
                        source: NumericFault {
                            origin: NumericOrigin::BoundaryInput { slot },
                            kind,
                        },
                    });
                }
            }
        }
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
        let result = eval_frame::<true>(
            &mut EvalContext {
                model: driver.model,
                schedule: driver.schedule,
                blocks: driver.blocks,
                diagnostics: &WarningBuffer(RefCell::new(&mut self.warnings)),
                state: &mut self.state,
                initial: driver.prev_t.is_none(),
                step: super::frame_step(*driver.prev_t, time),
                skipped: driver.skipped,
            },
            time,
            Probe::recording(&fault),
            Some((&live.slots, &live.slot_of)),
        );
        let warnings = &mut self.warnings;
        let refusal = match result {
            Err(fault) => Some(CheckedFrameError::Numeric {
                source: NumericFault::block(driver.blocks, fault),
            }),
            Ok(()) if warnings.unavailable => Some(CheckedFrameError::WarningStorage),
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
