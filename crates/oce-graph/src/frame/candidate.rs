//! Private checked frame transaction. The reference driver owns none of these buffers.

use alloc::{string::String, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    mem,
};

use oce_blocks::{Diagnostics, numeric::Probe};
use oce_model::Value;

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
}

struct WarningBuffer<'a>(RefCell<&'a mut Warnings>);

impl Diagnostics for WarningBuffer<'_> {
    fn warn(&self, source: &str, message: &str, time: f64) {
        let mut warnings = self.0.borrow_mut();
        if warnings.unavailable {
            return;
        }
        let size = source.len().checked_add(message.len());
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

/// Reserved on top of the admitted state, never by a reference build.
pub(crate) struct Candidate {
    values: Vec<Value>,
    words: Vec<u64>,
    warnings: Warnings,
}

impl Candidate {
    pub(crate) fn reserve(live: &RunState) -> Result<Self, CandidateUnavailable> {
        Self::reserve_with_limit(live, usize::MAX)
    }

    fn reserve_with_limit(
        live: &RunState,
        available_bytes: usize,
    ) -> Result<Self, CandidateUnavailable> {
        let words = live
            .words
            .len()
            .checked_mul(size_of::<u64>())
            .ok_or(CandidateUnavailable)?;
        let bytes = live
            .values
            .len()
            .checked_mul(size_of::<Value>())
            .and_then(|values| values.checked_add(words))
            .ok_or(CandidateUnavailable)?;
        if bytes > available_bytes {
            return Err(CandidateUnavailable);
        }
        Ok(Self {
            values: reserved(live.values.len())?,
            words: reserved(live.words.len())?,
            warnings: Warnings::default(),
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
        *driver.tainted = true;
        let live = &mut driver.state;
        self.values.clone_from(&live.values);
        self.words.clone_from(&live.words);
        stage(&mut self.values, inputs);
        let fault = Cell::new(None);
        let result = eval_frame(
            &mut EvalContext {
                model: driver.model,
                schedule: driver.schedule,
                blocks: driver.blocks,
                diagnostics: &WarningBuffer(RefCell::new(&mut self.warnings)),
                state: live,
                initial: driver.prev_t.is_none(),
            },
            time,
            Probe::recording(&fault),
            Some((&mut self.values, &mut self.words)),
        );
        let warnings = &mut self.warnings;
        let result = result.map_err(CheckedRefusal::Numeric).and_then(|()| {
            if warnings.unavailable {
                Err(CheckedRefusal::WarningStorage)
            } else {
                Ok(())
            }
        });
        if let Err(reason) = result {
            self.values.clear();
            self.words.clear();
            warnings.clear();
            *driver.tainted = false;
            return Err(reason);
        }
        mem::swap(&mut live.values, &mut self.values);
        mem::swap(&mut live.words, &mut self.words);
        live.t = time;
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
        assert!(Candidate::reserve_with_limit(&state, bytes).is_ok());
    }
}
