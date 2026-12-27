//! The process-local copy of a run's state: captured on the engine's thread, into buffers the
//! host keeps, and restored or encoded later without the engine that made it.

use std::fmt;
use std::sync::Arc;

use oce_model::Value;

use crate::engine::Engine;
use crate::error::OcError;
use crate::state::{EngineStateError, PreparedRestore, enforce_size, validate_payload};
use crate::state_codec::{cut_text, write_snapshot};
use crate::state_program::ProgramRecord;
use crate::state_snapshot::EngineStateSnapshot;

/// A copy of a run's state, held in this process: to rewind an engine, to branch another one, or
/// to encode a durable snapshot from later.
///
/// A checkpoint owns two buffers, the connector values and the state words, and counts a
/// reference to a record of the program they belong to. It holds no engine, model graph or block:
/// the engine can run on, be edited or be dropped, and the checkpoint still restores and encodes.
/// The record also holds the engine's declared frame period, for both.
/// It has no stored form of its own. [`Self::to_snapshot`] and [`Self::write_snapshot`] make the
/// bytes a host stores.
///
/// # Capturing without allocating
/// [`Engine::checkpoint_into`] captures into a checkpoint the host already has. Its buffers grow
/// when a program needs more room and never shrink, so one checkpoint can serve many engines.
/// [`Self::write_snapshot`] then encodes into a buffer the host already has. So a whole capture
/// takes these three buffers and nothing in between, and a host can bound all of it.
///
/// # Threads
/// A checkpoint is `Send + Sync`. A host can capture on the thread that runs the frames and encode
/// on another. [`Engine::checkpoint_into`] needs the checkpoint for itself,
/// so a host that is still encoding one captures into a second one.
///
/// `Clone` copies both buffers and shares the program record.
///
/// ```
/// use oce_api::{Engine, EngineStateSnapshot};
/// # fn main() -> Result<(), oce_api::OcError> {
/// let mut engine = Engine::new();
/// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
///
/// // Once, before the run: this allocates the buffers.
/// let mut checkpoint = engine.checkpoint()?;
/// let mut buffer = vec![0; engine.state_snapshot_len()?];
///
/// // Between two frames: this copies into them.
/// engine.checkpoint_into(&mut checkpoint)?;
///
/// // Later, on any thread, without the engine.
/// let expected = engine.state_snapshot()?;
/// drop(engine);
/// let bytes = std::thread::spawn(move || {
///     let written = checkpoint.write_snapshot(&mut buffer)?;
///     buffer.truncate(written);
///     Ok::<_, oce_api::EngineStateError>(buffer)
/// })
/// .join()
/// .expect("the encoder does not panic")?;
/// assert_eq!(bytes, expected.as_bytes());
/// # EngineStateSnapshot::from_bytes(&bytes)?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct EngineCheckpoint {
    /// The program the state belongs to, with the order of its connectors.
    pub(crate) program: Arc<ProgramRecord>,
    /// Every connector value, in the captured engine's dense connector order.
    pub(crate) values: Vec<Value>,
    /// The state words, as the run state holds them.
    pub(crate) words: Vec<u64>,
    /// Model time.
    pub(crate) state_t: f64,
    /// The previous accepted time, absent before the first frame.
    pub(crate) prev_t: Option<f64>,
    /// The skipped total: `+0.0` in every checkpoint an engine captures.
    pub(crate) skipped: f64,
}

impl fmt::Debug for EngineCheckpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let model_id = self.program.model_id.as_str();
        f.debug_struct("EngineCheckpoint")
            .field("model_id_prefix", &cut_text(model_id, 64))
            .field("model_id_bytes", &model_id.len())
            .field("connectors", &self.values.len())
            .field("state_words", &self.words.len())
            .field("time", &self.state_t)
            .finish_non_exhaustive()
    }
}

impl EngineCheckpoint {
    /// Encode the captured state as a durable snapshot: the bytes [`Engine::state_snapshot`] would
    /// have returned when the checkpoint was taken.
    ///
    /// This reads the checkpoint alone. The engine it came from can have run on, been tainted by a
    /// later frame or been dropped, and the call can run on any thread. It allocates the bytes, and
    /// for a target-bound program its two short placement texts. Every success has passed the walk
    /// that [`EngineStateSnapshot::from_bytes`] makes.
    ///
    /// # Errors
    /// As [`Self::write_snapshot`], for the same checkpoints, except that there is no buffer to be
    /// too small.
    pub fn to_snapshot(&self) -> Result<EngineStateSnapshot, EngineStateError> {
        enforce_size(self.snapshot_len())?;
        // One allocation, shared as it is: a vector would be copied into the shared one.
        let mut bytes: Arc<[u8]> = std::iter::repeat_n(0, self.snapshot_len()).collect();
        let buffer = Arc::get_mut(&mut bytes).expect("a new allocation has one owner");
        let parts = write_snapshot(self, buffer)?;
        Ok(EngineStateSnapshot {
            bytes,
            placement: self.program.placement.clone(),
            parts,
        })
    }

    /// The length in bytes of this checkpoint's snapshot: what [`Self::write_snapshot`] writes.
    ///
    /// It follows the program and not the state, so it is the same for every checkpoint of one
    /// program ([`Engine::state_snapshot_len`]). A checkpoint that a host captures engines of
    /// several programs into changes its length with the program.
    #[must_use]
    pub fn snapshot_len(&self) -> usize {
        self.program.snapshot_len()
    }

    /// Encode the captured state into a buffer the host already has, and return the length written:
    /// the bytes [`Self::to_snapshot`] would hold, without allocating.
    ///
    /// The snapshot takes the first [`Self::snapshot_len`] bytes of `buffer`, and what lies behind
    /// them stays as it was, so one buffer of the greatest length serves many programs. A buffer
    /// that is too short is refused before anything is written into it. What was written is then
    /// read again with the walk that [`EngineStateSnapshot::from_bytes`] makes.
    ///
    /// Like [`Self::to_snapshot`] this reads the checkpoint alone, on any thread.
    ///
    /// # Errors
    /// [`EngineStateError::BufferTooSmall`] with both lengths, and `buffer` as it was. A checkpoint
    /// an engine captured holds nothing else to refuse: the load has bounded its program and the
    /// capture has checked its state.
    ///
    /// ```
    /// use oce_api::{Engine, EngineStateError};
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// let mut engine = Engine::new();
    /// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
    /// let checkpoint = engine.checkpoint()?;
    ///
    /// let mut buffer = [0xaa; 4096];
    /// let written = checkpoint.write_snapshot(&mut buffer)?;
    /// assert_eq!(&buffer[..written], checkpoint.to_snapshot()?.as_bytes());
    /// assert!(buffer[written..].iter().all(|byte| *byte == 0xaa));
    ///
    /// let refused = checkpoint.write_snapshot(&mut buffer[..written - 1]);
    /// assert!(matches!(
    ///     refused,
    ///     Err(EngineStateError::BufferTooSmall { needed, given, .. })
    ///         if needed == written && given == written - 1
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    pub fn write_snapshot(&self, buffer: &mut [u8]) -> Result<usize, EngineStateError> {
        let needed = self.snapshot_len();
        let given = buffer.len();
        let out = buffer
            .get_mut(..needed)
            .ok_or(EngineStateError::BufferTooSmall { needed, given })?;
        enforce_size(needed)?;
        write_snapshot(self, out)?;
        Ok(needed)
    }

    /// Make this the copy of `engine`'s state under `program`, its record. The caller has admitted
    /// the capture ([`Engine::admit_capture`]): nothing here refuses.
    fn overwrite(&mut self, engine: &Engine, program: &Arc<ProgramRecord>) {
        let (values, words) = (&engine.state.values, &engine.state.words);
        // Room for both before the first write, and no more room than the program needs.
        self.values
            .reserve_exact(values.len().saturating_sub(self.values.len()));
        self.words
            .reserve_exact(words.len().saturating_sub(self.words.len()));
        self.values.clear();
        self.values.extend_from_slice(values);
        self.words.clear();
        self.words.extend_from_slice(words);
        self.state_t = engine.state.t;
        self.prev_t = engine.prev_t;
        self.skipped = engine.skipped;
        if !Arc::ptr_eq(&self.program, program) {
            self.program = Arc::clone(program);
        }
    }
}

impl Engine {
    /// Capture the run's state as an opaque process-local checkpoint, in buffers of its own.
    ///
    /// Use it to rewind this engine or to branch a compatible one
    /// ([`Self::restore_checkpoint`]), and for the first checkpoint of a host that captures
    /// repeatedly: every later capture can go into it with [`Self::checkpoint_into`], which
    /// refuses exactly what this call refuses.
    ///
    /// # Errors
    /// As [`Self::checkpoint_into`].
    pub fn checkpoint(&self) -> Result<EngineCheckpoint, OcError> {
        let program = self.admit_capture()?;
        let mut checkpoint = EngineCheckpoint {
            program: Arc::clone(program),
            values: Vec::new(),
            words: Vec::new(),
            state_t: 0.0,
            prev_t: None,
            skipped: 0.0,
        };
        checkpoint.overwrite(self, program);
        Ok(checkpoint)
    }

    /// Capture the run's state into a checkpoint the host already has, replacing what it held.
    ///
    /// `into` can have come from any engine and any program. The live state is checked first, with
    /// the checks a restore makes, and nothing is written until all of them have passed: **a
    /// refused capture leaves `into` bit for bit as it was**, so an earlier capture stays the
    /// host's recovery point. The call reads the engine, evaluates nothing and calls no storage
    /// port.
    ///
    /// # When it allocates
    /// Not at all while the engine has a previous frame time and `into` last held a program of at
    /// least this many connectors and state words. A program that needs more room grows the
    /// buffers, which never shrink. Without a previous frame time (before the first frame, after a
    /// reload, after a resume with edits, or after restoring state from before a first frame) the
    /// check compares the state words with freshly initialized ones, and allocates those for the
    /// length of the call. Encoding is a separate call, [`EngineCheckpoint::write_snapshot`] or
    /// [`EngineCheckpoint::to_snapshot`].
    ///
    /// # Errors
    /// All inside [`OcError::State`]:
    /// - [`EngineStateError::FrameTainted`] after a frame unwound: a partial transition is not a
    ///   recovery point. An earlier checkpoint still restores and encodes.
    /// - [`EngineStateError::NoLoadedModel`], and [`EngineStateError::PendingParameterEdits`]
    ///   between a `set_param` and the `resume` that folds it in.
    /// - [`EngineStateError::InvalidBlockState`] for state no restore would take, for example a
    ///   latched `Stage` transition.
    ///
    /// The snapshot's size is not among them: a load refuses a program whose snapshot would pass
    /// 64 MiB, and nothing a host edits afterwards can lengthen it that far.
    pub fn checkpoint_into(&self, into: &mut EngineCheckpoint) -> Result<(), OcError> {
        let program = self.admit_capture()?;
        into.overwrite(self, program);
        Ok(())
    }

    /// Restore a compatible process-local checkpoint, including its absolute model time.
    ///
    /// Unlike durable restore, this operation may rewind a running engine. Validation is complete
    /// before any field changes; a refusal leaves engine and store state untouched.
    ///
    /// The checkpoint can come from this engine, from another child of its [`crate::RunSeed`], or
    /// from an engine that loaded the same program on its own. Within one seed, while neither
    /// engine has resumed with edits, the program is known to be the same. Otherwise the declared
    /// frame periods are compared, and then the two identities ([`crate::ProgramIdentity`]).
    ///
    /// # Errors
    /// All inside [`OcError::State`]: [`EngineStateError::NoLoadedModel`] and
    /// [`EngineStateError::PendingParameterEdits`] for the target,
    /// [`EngineStateError::FramePeriodMismatch`] for a checkpoint of an engine with another declared
    /// frame period, [`EngineStateError::ProgramMismatch`] for one of another program, and
    /// [`EngineStateError::InvalidBlockState`] for state a block's own contract refuses. In Checked
    /// mode, [`EngineStateError::Numeric`] identifies a non-finite value in the incoming state.
    pub fn restore_checkpoint(&mut self, checkpoint: &EngineCheckpoint) -> Result<(), OcError> {
        self.restore_preconditions(false)?;
        let prepared = self.prepare_checkpoint(checkpoint)?;
        self.commit_restore(prepared);
        Ok(())
    }

    /// Every refusal of a capture, in order, before anything is written: the lifecycle, then the
    /// live state. Returns the record the captured state belongs to. The length of the snapshot is
    /// not compared with the cap here: it is a constant of the program that the load has checked.
    fn admit_capture(&self) -> Result<&Arc<ProgramRecord>, EngineStateError> {
        self.frame_preconditions()?;
        let program = self.program()?;
        validate_payload(
            self,
            &self.state.values,
            &self.state.words,
            self.state.t,
            self.prev_t,
            self.skipped,
        )?;
        Ok(program)
    }

    fn prepare_checkpoint(
        &self,
        checkpoint: &EngineCheckpoint,
    ) -> Result<PreparedRestore, EngineStateError> {
        let target = self.program()?;
        let source = &checkpoint.program;
        let values = if Arc::ptr_eq(source, target) {
            target.check_value_count(checkpoint.values.len())?;
            checkpoint.values.clone()
        } else {
            target.check_frame_period(source.frame_period)?;
            target.check_identity(source.identity, source.model_id.as_str())?;
            target.reordered(source, &checkpoint.values)?
        };
        self.prepare_payload(
            values,
            checkpoint.words.clone(),
            checkpoint.state_t,
            checkpoint.prev_t,
            checkpoint.skipped,
        )
    }
}

#[cfg(test)]
#[path = "state_checkpoint_tests.rs"]
mod tests;
