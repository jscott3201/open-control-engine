//! Checked blob construction, transactional execution and word restore.

use super::*;
use crate::frame::{Candidate, CheckedFrameError, CheckedLoadError, NumericFault};

/// Failure to decode a blob or prepare the validated model for checked execution.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckedBlobError {
    /// Refused by the regular blob decoder.
    #[non_exhaustive]
    Decode {
        /// The refusal of the decoder.
        source: BlobError,
    },
    /// Refused while constructing checked execution.
    #[non_exhaustive]
    Checked {
        /// The refusal of the construction.
        source: CheckedLoadError,
    },
}

/// A proposed replacement for state words failed validation. No words were replaced.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckedStateWordsError {
    /// Word-layout or state-contract refusal.
    #[non_exhaustive]
    Structural {
        /// The refusal of the words.
        source: StateWordsRefusal,
    },
    /// Non-finite live continuation state.
    #[non_exhaustive]
    Numeric {
        /// The first non-finite value.
        source: NumericFault,
    },
}

/// Checked blob runtime with privately reserved candidate and warning storage.
/// Slot numbering, model time in seconds and lifetime sequence match [`Executable`].
pub struct CheckedExecutable<'a> {
    pub(crate) live: Executable<'a>,
    pub(crate) candidate: Candidate,
}

impl<'a> CheckedExecutable<'a> {
    /// Decode a blob and reserve its checked transaction before the first frame.
    ///
    /// # Errors
    /// Blob errors are distinct from checked construction refusals.
    pub fn from_blob(bytes: &'a [u8]) -> Result<Self, CheckedBlobError> {
        Self::from_decoded(decode(bytes).map_err(|source| CheckedBlobError::Decode { source })?)
            .map_err(|source| CheckedBlobError::Checked { source })
    }

    /// [`Self::from_blob`], refusing a blob that records another frame period than `requested`.
    /// `None` is "not declared", as in [`Executable::from_blob_declared`].
    ///
    /// # Errors
    /// [`CheckedBlobError::Decode`] with [`BlobError::FramePeriodMismatch`] when the periods
    /// differ; otherwise as [`Self::from_blob`].
    pub fn from_blob_declared(
        bytes: &'a [u8],
        requested: Option<FramePeriod>,
    ) -> Result<Self, CheckedBlobError> {
        Self::from_decoded(
            decode_declared(bytes, requested)
                .map_err(|source| CheckedBlobError::Decode { source })?,
        )
        .map_err(|source| CheckedBlobError::Checked { source })
    }

    /// Prepare a freshly decoded executable for checked operation.
    ///
    /// # Errors
    /// Returns an empty-extremum, initialized numeric or reservation refusal.
    pub fn from_decoded(mut decoded: Decoded<'a>) -> Result<Self, CheckedLoadError> {
        let candidate = Candidate::build(&decoded.model, &decoded.blocks, &mut decoded.state)?;
        Ok(Self {
            live: Executable::from_decoded(decoded),
            candidate,
        })
    }

    /// Execute at `time` seconds, delivering warnings to `diagnostics` once after commit.
    ///
    /// # Errors
    /// Refuses on ordinary admission or the first live non-finite observation. A numeric
    /// refusal preserves the clock and the complete accepted state; a sink panic leaves taint.
    pub fn execute_frame(
        &mut self,
        time: f64,
        inputs: &[Value],
        diagnostics: &dyn Diagnostics,
    ) -> Result<u64, CheckedFrameError> {
        let policy = self.live.policy;
        let (mut driver, table) = self.live.frame_driver();
        self.candidate.execute(
            &mut driver,
            time,
            &SlotValues {
                table,
                values: inputs,
            },
            policy,
            diagnostics,
        )
    }

    /// Validate layout, then live numeric fields, before replacing the words.
    ///
    /// # Errors
    /// Refuses structural or numeric faults without changing any word.
    pub fn restore_state_words(&mut self, words: &[u64]) -> Result<(), CheckedStateWordsError> {
        let cell = core::cell::Cell::new(None);
        self.live
            .restore_state_words_with_probe(words, oce_blocks::numeric::Probe::recording(&cell))
            .map_err(|fault| match fault {
                RestoreFault::Structural(reason) => {
                    CheckedStateWordsError::Structural { source: reason }
                }
                RestoreFault::Numeric(reason) => CheckedStateWordsError::Numeric {
                    source: NumericFault::block(&self.live.decoded.blocks, reason),
                },
            })
    }

    /// Select the host's input admission policy. Checked numeric observation follows admission.
    pub fn set_non_finite_input_policy(&mut self, policy: NonFiniteInputPolicy) {
        self.live.set_non_finite_input_policy(policy);
    }

    /// Inspect the effective boundary admission policy.
    #[must_use]
    pub fn non_finite_input_policy(&self) -> NonFiniteInputPolicy {
        self.live.policy
    }
    /// Sorted input table.
    #[must_use]
    pub fn inputs(&self) -> &[BlobInput<'a>] {
        self.live.inputs()
    }
    /// Sorted output table.
    #[must_use]
    pub fn outputs(&self) -> &[BlobOutput<'a>] {
        self.live.outputs()
    }
    /// Resolve an input path once at startup.
    #[must_use]
    pub fn input_slot(&self, path: &str) -> Option<usize> {
        self.live.input_slot(path)
    }
    /// Resolve an output path once at startup.
    #[must_use]
    pub fn output_slot(&self, path: &str) -> Option<usize> {
        self.live.output_slot(path)
    }
    /// Output by slot, or `None` past the end.
    #[must_use]
    pub fn output(&self, slot: usize) -> Option<&Value> {
        self.live.output(slot)
    }
    /// Output values in slot order.
    pub fn output_values(&self) -> impl ExactSizeIterator<Item = &Value> + '_ {
        self.live.output_values()
    }
    /// Most recently committed time in seconds.
    #[must_use]
    pub fn time(&self) -> Option<f64> {
        self.live.time()
    }
    /// Count of committed frames.
    #[must_use]
    pub fn sequence(&self) -> u64 {
        self.live.sequence()
    }
    /// Whether an instance uses target-dependent arithmetic.
    #[must_use]
    pub fn target_bound(&self) -> bool {
        self.live.target_bound()
    }
    /// Content identity as recorded in the blob.
    #[must_use]
    pub fn content_id(&self) -> Option<[u8; 32]> {
        self.live.content_id()
    }
    /// The declared frame period the blob records, or `None`
    /// ([`Executable::declared_frame_period`]).
    #[must_use]
    pub fn declared_frame_period(&self) -> Option<FramePeriod> {
        self.live.declared_frame_period()
    }
    /// Inspect the live image. A tainted image is not a recovery point.
    #[must_use]
    pub fn decoded(&self) -> &Decoded<'a> {
        self.live.decoded()
    }
    /// Raw words in this executable's layout. Do not restore from a tainted image.
    #[must_use]
    pub fn state_words(&self) -> &[u64] {
        self.live.state_words()
    }
}
