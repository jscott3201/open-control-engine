//! Complete input preparation and one HostTick transition with an owned outcome.
//!
//! The HostTick v1 rules themselves (time checks, per-input type/non-finite/domain checks, the
//! accepted-frame sequence, staging, evaluation and the previous-time update) live once in the core
//! frame driver, [`oce_graph::frame`], which the `no_std` blob entry calls too. This module keeps
//! what needs names or `std`: key resolution and the unknown/duplicate/missing refusals, the
//! prepared plan with its incarnation token, load and pending-edit preconditions, the
//! durable-restore window, and the owned [`CompletedFrame`] with its `String` diagnostics.

use std::fmt;
use std::sync::Arc;

use oce_graph::frame::{FrameDriver, FrameInputs, FrameRefusal, InputSlot};
use oce_model::{ConnectorId, Value};

use crate::{AssertEvent, Engine, EngineStateError, InputDefinition, OcError};

/// One fully resolved complete input submission, owned independently of its caller's buffers.
///
/// Preparation does not execute or stage inputs. This opaque artifact retains every fan-out
/// target and the exact values, including Real bits. It belongs to one engine-local successful
/// load incarnation. Every successful reload and dirty parameter resume invalidates it; clean
/// resume and compatible state restore alone do not. Later execution must recheck compatibility
/// and the time guard. [`Engine::execute_frame`] consumes it, including on refusal.
///
/// Allocations are proportional to boundary inputs and targets. Strings use `Value`'s shared
/// immutable ownership. There is deliberately no serialization, public constructor, resolved
/// handle access, or durable/cross-engine identity. Debug prints counts and model seconds only.
///
/// ```compile_fail
/// fn persist(frame: &oce_api::PreparedInputFrame) {
///     let _ = serde_json::to_vec(frame); // No Serialize implementation.
/// }
/// ```
pub struct PreparedInputFrame {
    pub(crate) generation: Arc<crate::engine::FrameGeneration>,
    pub(crate) time: f64,
    inputs: Vec<(Vec<ConnectorId>, Value)>,
}

/// An independently owned, immutable result of one accepted complete-frame HostTick transition.
///
/// Retains accepted boundary inputs and executable root boundary outputs in lexical UTF-8
/// identity order, with exact
/// native [`Value`] types/bits, plus warnings in evaluator emission order. Internal driver aliases
/// are not extra outputs; distinct declared outputs sharing one driver remain distinct. Undriven
/// declarations absent from the executable are not fabricated. An empty output set is valid.
///
/// Retaining or cloning this result does not retain mutable engine state. Later frames,
/// restore, reload and parameter resume cannot change it. A private load/rebuild fence
/// binds it to its executable/IO/build/profile context; it exposes no portable identity or authority.
/// This is computation evidence, not persistence, freshness or equipment-delivery authority.
/// [`Self::replay_record`] captures a separate canonical record without executing again.
/// No serialization or public constructor is provided. Accessors do not allocate or panic.
///
/// ```compile_fail
/// fn persist(frame: &oce_api::CompletedFrame) {
///     let _ = serde_json::to_vec(frame); // Deliberately not a wire record.
/// }
/// ```
#[derive(Clone)]
pub struct CompletedFrame {
    // Retain the allocation, but never expose even its Debug representation as an identity.
    generation: Arc<crate::engine::FrameGeneration>,
    time: f64,
    sequence: u64,
    inputs: Vec<(String, Value)>,
    pub(crate) target_bound: bool,
    outputs: Vec<(String, Value)>,
    diagnostics: Vec<AssertEvent>,
}

impl fmt::Debug for CompletedFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompletedFrame")
            .field("time", &self.time)
            .field("sequence", &self.sequence)
            .field("outputs", &self.outputs)
            .field("diagnostics", &self.diagnostics)
            .finish_non_exhaustive()
    }
}

impl CompletedFrame {
    /// Accepted boundary inputs in canonical lexical UTF-8 path order, with exact native bits.
    /// Borrowing does not allocate or consult the engine; later execution cannot change them.
    #[must_use]
    pub fn inputs(&self) -> &[(String, Value)] {
        &self.inputs
    }

    /// Model time in seconds, preserving the supplied finite binary64 bits (including signed zero).
    #[must_use]
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Accepted-frame position within one [`Engine`] lifetime, starting at one and never wrapping.
    ///
    /// Only successful complete-frame execution increments it. Refusals do not;
    /// reload, clean/dirty resume and restore never reset or rewind it. It is not a persisted
    /// replay position, deployment generation, lease, authentication or cross-engine identity.
    #[must_use]
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// All completed executable boundary `(identity, value)` pairs, sorted lexically by identity.
    /// Values retain their native type, units as declared by the executable, and exact Real bits.
    #[must_use]
    pub fn outputs(&self) -> &[(String, Value)] {
        &self.outputs
    }

    /// Owned warning records borrowed in deterministic evaluator emission order, without sorting
    /// or deduplication. Each row identifies the class and the executable-local instance.
    /// Warnings neither refuse execution nor escalate to an error or equipment interlock.
    #[must_use]
    pub fn diagnostics(&self) -> &[AssertEvent] {
        &self.diagnostics
    }

    /// Resolve an executable-local block index to its authored IRI, if present.
    /// This lookup uses the frame's own immutable map, including after engine reload.
    #[must_use]
    pub fn instance_path(&self, block_index: u32) -> Option<&str> {
        self.generation.instance_path(block_index)
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "frame_commit_tests.rs"]
mod commit_tests;

#[cfg(test)]
#[path = "replay_capture_tests.rs"]
mod replay_tests;

#[cfg(test)]
#[path = "shared_transition_tests.rs"]
mod transition_tests;

/// Count one accepted transition for the instrumented core controls; both entries call it.
#[cfg(test)]
pub(crate) fn count_transition() {
    transition_tests::TRANSITIONS.with(|count| count.set(count.get() + 1));
}

/// The accepted transitions counted on this thread so far.
#[cfg(test)]
pub(crate) fn transition_count() -> usize {
    transition_tests::TRANSITIONS.with(std::cell::Cell::get)
}

impl fmt::Debug for PreparedInputFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedInputFrame")
            .field("time", &self.time)
            .field("inputs", &self.inputs.len())
            .field(
                "targets",
                &self.inputs.iter().map(|(ids, _)| ids.len()).sum::<usize>(),
            )
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// Consume a prepared submission and commit exactly one HostTick v1 transition.
    ///
    /// Rechecks readiness, incarnation and time, then the [`crate::NonFiniteInputPolicy`] in force
    /// against the plan's Real values, then sequence capacity, before any mutation.
    /// Stages all resolved fan-out targets, closes durable-restore readiness, evaluates once,
    /// refreshes latest-state inspection and returns an independent [`CompletedFrame`]. Equal
    /// finite time advances again; there is no event iteration. No persistence call or host callback
    /// is invoked. This and its slot-indexed twin [`Self::execute_slots`], which runs the same core
    /// driver, are the only public state-advancing execution surfaces; cadence and persistence
    /// orchestration are host responsibilities, not alternative execution profiles.
    ///
    /// Allocation/copy costs beyond normal evaluation scale with boundary inputs/outputs and emitted
    /// warnings; staging scales with prepared fan-out. Reference mode evaluates in place.
    /// Checked mode also copies the accepted arenas and evaluator workspace into its reserved
    /// candidate. Only a clean evaluation commits and delivers its buffered warnings.
    /// Placement capture scans block classes using the state portability policy.
    ///
    /// ```
    /// use oce_api::{CompletedFrame, Engine, OcError, Value};
    /// fn advance(engine: &mut Engine, time: f64, observations: &[(&str, Value)])
    ///     -> Result<CompletedFrame, OcError>
    /// {
    ///     let prepared = engine.prepare_frame(time, observations)?;
    ///     engine.execute_frame(prepared)
    /// }
    /// ```
    ///
    /// ```compile_fail
    /// fn twice(engine: &mut oce_api::Engine, frame: oce_api::PreparedInputFrame) {
    ///     let _ = engine.execute_frame(frame);
    ///     let _ = engine.execute_frame(frame); // A submission cannot be reused.
    /// }
    /// ```
    ///
    /// # Errors
    /// An unwind during frame staging or evaluation leaves the engine tainted until a successful
    /// reload or compatible restore. First cause: `State { source: FrameTainted }`,
    /// `State { source: NoLoadedModel }`, `State { source: PendingParameterEdits }`,
    /// `StalePreparedFrame`, `NonFiniteTime`, `TimeOutOfRange`, `TimeRegression`,
    /// `NonFiniteTimeStep`, `ModelTimeUnrepresentable`, `InputNonFinite` (only under
    /// [`crate::NonFiniteInputPolicy::Refuse`], for the first such input in canonical order),
    /// `FrameSequenceExhausted`.
    /// After admission, checked execution can return [`OcError::Numeric`] naming the first live
    /// non-finite observation. Every refusal preserves the accepted image, restore readiness,
    /// sequence and retained results. The moved plan is consumed even on refusal.
    /// Panic, process death, allocation failure, cancellation and concurrency outside the existing
    /// exclusive-borrow guarantee are excluded. No persistence/actuator atomicity is promised.
    pub fn execute_frame(&mut self, frame: PreparedInputFrame) -> Result<CompletedFrame, OcError> {
        if self.checked.is_some() {
            self.execute_prepared::<true>(frame)
        } else {
            self.execute_prepared::<false>(frame)
        }
    }

    // Keep checked transaction setup and fault translation out of the reference frame body.
    #[inline(never)]
    fn execute_prepared<const CHECKED: bool>(
        &mut self,
        frame: PreparedInputFrame,
    ) -> Result<CompletedFrame, OcError> {
        self.check_incarnation(&frame)?;
        let collector = crate::observations::AssertCollector::default();
        // The core driver rechecks time, then every input against the plan's own targets and the
        // definitions' domains under the policy in force now (a plan prepared under `Admit` cannot
        // carry a non-finite value past a switch to `Refuse`), then sequence capacity, and only
        // then stages, evaluates once and advances the clock and sequence. The incarnation token
        // binds the plan to these definitions, so its type and domain checks cannot fail here.
        let planned = PlannedInputs {
            definitions: &self.io.frame_definitions,
            inputs: &frame.inputs,
        };
        let mut driver = FrameDriver {
            model: &self.model,
            schedule: &self.schedule,
            blocks: &self.blocks,
            state: &mut self.state,
            prev_t: &mut self.prev_t,
            sequence: &mut self.accepted_frame_sequence,
            tainted: &mut self.frame_tainted,
            skipped: self.skipped,
        };
        let policy = self.non_finite_input_policy;
        let sequence = if CHECKED {
            self.checked
                .as_mut()
                .and_then(|w| w.candidate.as_mut())
                .expect("loaded checked engine has a candidate")
                .execute(&mut driver, frame.time, &planned, policy, &collector)
                .map_err(|error| self.execution_refusal(error))?
        } else {
            driver
                .execute(frame.time, &planned, policy, &collector)
                .map_err(|error| self.frame_refusal(error))?
        };
        // An accepted frame is the first mutation boundary: it closes startup restore.
        self.durable_restore_ready = false;
        #[cfg(test)]
        count_transition();
        Ok(CompletedFrame {
            generation: frame.generation,
            time: frame.time,
            sequence,
            inputs: self
                .io
                .frame_definitions
                .iter()
                .zip(frame.inputs)
                .map(|(definition, (_, value))| (definition.path.clone(), value))
                .collect(),
            target_bound: oce_graph::frame::target_bound(&self.blocks),
            outputs: self
                .io
                .frame_outputs
                .iter()
                .map(|(path, id)| {
                    let value = oce_graph::frame::output_value(&self.state, *id);
                    (path.clone(), value.clone())
                })
                .collect(),
            diagnostics: collector.events.into_inner(),
        })
    }

    /// The model time in seconds of the last frame this engine accepted, with the bits the host
    /// submitted, or `None` when its run holds no accepted frame.
    ///
    /// A host that keeps its own record of the last frame compares the two before the next one:
    /// different bits mean that the run was restored, re-seeded or advanced without that record.
    /// Equal bits do not prove that nothing happened; a host reports its own restores. A run to
    /// 7 s, a checkpoint, a second frame at 7 s and a restore read 7 throughout, and the state of
    /// that second frame is gone. Both execution modes keep the time alike.
    ///
    /// What sets it:
    /// - An accepted frame, through [`Self::execute_frame`] or [`Self::execute_slots`], also at
    ///   an equal time. `-0.0` and `0.0` are equal times with different bits.
    /// - A restore ([`Self::restore_checkpoint`], [`Self::restore_state`]), to the time the image
    ///   was captured with, bit for bit, or to `None` for an image captured before a first frame.
    ///
    /// What clears it to `None`:
    /// - A successful load, a reload of the same document included.
    /// - A re-seed: [`Self::resume`] after any accepted [`Self::set_param`], or
    ///   [`Self::set_params`] with a change, since the halt, even to the value the parameter
    ///   already had. The engines of [`crate::RunSeed::fresh_engine`] start at `None`.
    ///
    /// What leaves it as it was:
    /// - Preparing a frame, and a refused frame, in either mode and for any reason.
    /// - A frame that unwound during evaluation: it was not accepted.
    /// - A refused load, reload, restore or resume: the previous run is still there.
    /// - [`Self::halt`], [`Self::set_param`], [`Self::set_params`], and a resume with no accepted
    ///   edit since the halt.
    ///
    /// A re-anchor of the run's clock, once a call for one exists (issue #1167), accepts no frame
    /// and leaves this time as it is, whatever time the engine then steps from.
    ///
    /// Reads one field: it never allocates, refuses or panics.
    ///
    /// ```
    /// use oce_api::{Engine, OcError, Value};
    /// # fn main() -> Result<(), OcError> {
    /// let mut engine = Engine::new();
    /// let _ = engine.load_cxf(include_bytes!("../tests/fixtures/legacy_frame_add.jsonld"))?;
    /// assert_eq!(engine.last_frame_time(), None);
    ///
    /// let slots = engine.frame_slots()?;
    /// let values = [Value::Real(1.0), Value::Real(2.0)];
    /// engine.execute_slots(&slots, 60.0, &values)?;
    /// assert_eq!(engine.last_frame_time(), Some(60.0));
    ///
    /// // A refused frame leaves it: here, one that goes back in time.
    /// assert!(engine.execute_slots(&slots, 30.0, &values).is_err());
    /// assert_eq!(engine.last_frame_time(), Some(60.0));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn last_frame_time(&self) -> Option<f64> {
        self.prev_t
    }

    /// Own a canonical-path-ordered snapshot of all executable boundary input definitions.
    ///
    /// Each input is required exactly once. Internal driven inputs and output aliases are not
    /// determinants. Paths are expanded authored identities, not positional handles; there is
    /// currently no accepted input-alias namespace. The snapshot is metadata, not a reusable
    /// schema or capability: refresh after load or reconfiguration. Allocates owned paths and
    /// definitions proportional to the schema. No engine mutation occurs.
    ///
    /// A declared root input that no connection reads is not listed — nothing would consume its
    /// value — and is reported instead by the `unused-boundary-input` load warning, whose subject
    /// is its expanded identity.
    ///
    /// # Errors
    /// Returns `State { source: NoLoadedModel }` before a successful load, or
    /// `State { source: PendingParameterEdits }` while edits await resume. Does not panic on caller
    /// input.
    pub fn input_definitions(&self) -> Result<Vec<crate::InputDefinition>, OcError> {
        self.capture_preconditions()?;
        Ok(self.io.frame_definitions.clone())
    }

    /// Resolve an entire typed input frame without changing any engine state.
    ///
    /// `time` is finite nondecreasing model seconds; equal time is allowed. Keys use the same
    /// canonical identity resolver as the input definitions; only executable boundary inputs are
    /// accepted here. All values are required exactly once, with exact types and declared domains.
    /// Under [`crate::NonFiniteInputPolicy::Admit`], unbounded Real signals admit
    /// nonfinite values; a declared bound requires its comparison to hold (thus rejects NaN).
    /// Under the default [`crate::NonFiniteInputPolicy::Refuse`], every
    /// non-finite Real value, bounded or not, is refused with `InputNonFinite`.
    /// Values are never coerced through projection carriers.
    /// `|time|` must not exceed [`crate::MAX_FRAME_TIME_MAGNITUDE`] (`TimeOutOfRange`; see its bounds on
    /// differences and accumulations); the step from the previous time must be finite too.
    /// Every sampled clock must represent `time` and every positive Stage hold must
    /// advance it, including on startup and equal-time submissions.
    ///
    /// Returns an owned opaque plan, not a completed transition. Borrowed keys are not retained.
    /// Allocates in proportion to schema inputs and resolved fan-out targets, not key length.
    /// Collect all observations before preparation, then consume the plan with
    /// [`Self::execute_frame`]. No sparse staging or seed/hold-last substitution is available.
    ///
    /// ```
    /// use oce_api::{Engine, OcError, PreparedInputFrame, Value};
    /// fn prepare_observations(
    ///     engine: &Engine, time: f64, observed: &[(String, Value)],
    /// ) -> Result<PreparedInputFrame, OcError> {
    ///     // Obtain each required observation from the host, never from type seeds or bounds.
    ///     let entries: Vec<_> = observed.iter()
    ///         .map(|(key, value)| (key.as_str(), value.clone())).collect();
    ///     engine.prepare_frame(time, &entries)
    /// }
    /// ```
    ///
    /// # Errors
    /// Deterministic precedence: `State { source: FrameTainted }`, unloaded, pending edits,
    /// nonfinite/out-of-range/regressing time, nonfinite time step, unrepresentable time; then
    /// unknown/non-boundary keys in lexical UTF-8 order; duplicate canonical input; missing
    /// canonical input; finally type/non-finite/domain in canonical input order (type, then
    /// `InputNonFinite` under the `Refuse` policy, then domain).
    /// Only the first typed cause is returned. Unknown/non-boundary key errors retain at most
    /// 64 UTF-8 bytes plus the original byte count; schema-key errors name the canonical path.
    /// No staging prefix, time advance, diagnostic replacement or restore-window closure occurs
    /// on either success or refusal. Does not panic on caller input; allocation failure is excluded.
    pub fn prepare_frame(
        &self,
        time: f64,
        entries: &[(&str, Value)],
    ) -> Result<PreparedInputFrame, OcError> {
        let mut frame = PreparedInputFrame {
            generation: Arc::clone(&self.frame_generation),
            time,
            inputs: Vec::new(),
        };
        self.check_prepared_frame(&frame)?;
        let definitions = &self.io.frame_definitions;
        let mut values = vec![None; definitions.len()];
        let mut invalid: Option<(&str, bool)> = None;
        let mut duplicate: Option<usize> = None;
        for &(key, ref value) in entries {
            let binding = self.io.input_binding(key);
            if let Some(index) = binding.and_then(|binding| binding.boundary_index) {
                if values[index].replace(value).is_some() {
                    duplicate = Some(duplicate.map_or(index, |old| old.min(index)));
                }
            } else if invalid.is_none_or(|(old, _)| key < old) {
                invalid = Some((
                    key,
                    binding.is_some() || self.io.resolve_output(key).is_some(),
                ));
            }
        }
        if let Some((key, known)) = invalid {
            let mut end = key.len().min(64);
            while !key.is_char_boundary(end) {
                end -= 1;
            }
            let prefix = key[..end].to_owned();
            let bytes = key.len();
            return Err(if known {
                OcError::FrameNotInput { prefix, bytes }
            } else {
                OcError::FrameUnknownInput { prefix, bytes }
            });
        }
        if let Some(index) = duplicate {
            return Err(OcError::FrameDuplicateInput {
                path: definitions[index].path.clone(),
            });
        }
        if let Some(index) = values.iter().position(Option::is_none) {
            return Err(OcError::FrameMissingInput {
                path: definitions[index].path.clone(),
            });
        }
        let mut inputs = Vec::with_capacity(definitions.len());
        for (slot, (definition, value)) in definitions.iter().zip(values).enumerate() {
            let value = value.expect("completeness checked");
            let binding = self
                .io
                .input_binding(&definition.path)
                .expect("schema binding");
            let input = InputSlot {
                targets: &binding.targets,
                min: definition.min.as_ref(),
                max: definition.max.as_ref(),
            };
            oce_graph::frame::check_input(
                &self.model,
                slot,
                &input,
                value,
                self.non_finite_input_policy,
            )
            .map_err(|refusal| self.frame_refusal(refusal))?;
            inputs.push((binding.targets.clone(), value.clone()));
        }
        frame.inputs = inputs;
        Ok(frame)
    }

    /// An interrupted frame may have written only part of the connector and word arenas.
    pub(crate) fn ensure_frame_untainted(&self) -> Result<(), EngineStateError> {
        if self.frame_tainted {
            return Err(EngineStateError::FrameTainted);
        }
        Ok(())
    }

    pub(crate) fn frame_preconditions(&self) -> Result<(), EngineStateError> {
        self.ensure_frame_untainted()?;
        self.capture_preconditions()
    }

    /// Readiness and incarnation preflight: no name rebinding, time check or mutation.
    fn check_incarnation(&self, frame: &PreparedInputFrame) -> Result<(), OcError> {
        self.frame_preconditions()?;
        if !Arc::ptr_eq(&self.frame_generation, &frame.generation) {
            return Err(OcError::StalePreparedFrame);
        }
        Ok(())
    }

    /// Shared compatibility/time preflight: readiness, incarnation, then the core driver's time
    /// checks ([`oce_graph::frame::check_time`]). No name rebinding or mutation.
    pub(crate) fn check_prepared_frame(&self, frame: &PreparedInputFrame) -> Result<(), OcError> {
        self.check_incarnation(frame)?;
        oce_graph::frame::check_time(&self.blocks, &self.state, self.prev_t, frame.time)
            .map_err(|refusal| self.frame_refusal(refusal))
    }

    /// Name a core-driver refusal: a slot becomes its canonical input path.
    pub(crate) fn frame_refusal(&self, refusal: FrameRefusal) -> OcError {
        let path = |slot: usize| {
            self.io
                .frame_definitions
                .get(slot)
                .map_or_else(String::new, |definition| definition.path.clone())
        };
        match refusal {
            FrameRefusal::FrameTainted => EngineStateError::FrameTainted.into(),
            FrameRefusal::NonFiniteTime { now, .. } => OcError::NonFiniteTime { now },
            FrameRefusal::TimeOutOfRange { now, limit, .. } => {
                OcError::TimeOutOfRange { now, limit }
            }
            FrameRefusal::TimeRegression { now, prev, .. } => OcError::TimeRegression { now, prev },
            FrameRefusal::NonFiniteTimeStep { now, prev, .. } => {
                OcError::NonFiniteTimeStep { now, prev }
            }
            FrameRefusal::ModelTimeUnrepresentable { now, .. } => {
                OcError::ModelTimeUnrepresentable { now }
            }
            // A prepared plan always carries one value per definition (the incarnation token
            // binds it to this table), so only a slot frame reaches this arm. A short frame is
            // missing the input at its first absent slot, as the named path reports the same
            // omission; a long one has no input to name.
            FrameRefusal::InputCount {
                expected, found, ..
            } if found < expected => OcError::FrameMissingInput { path: path(found) },
            FrameRefusal::InputCount {
                expected, found, ..
            } => OcError::FrameExtraInputs { expected, found },
            FrameRefusal::InputType { slot, .. } => OcError::InputType { path: path(slot) },
            FrameRefusal::InputNonFinite { slot, .. } => {
                OcError::InputNonFinite { path: path(slot) }
            }
            FrameRefusal::InputDomain { slot, .. } => OcError::InputDomain { path: path(slot) },
            FrameRefusal::SequenceExhausted => OcError::FrameSequenceExhausted,
            // `oce-cli`'s `public_errors_and_reports` test holds that every refusal is named above.
            other => OcError::CheckedFrame {
                source: other.into(),
            },
        }
    }
}

/// A prepared plan beside the input definitions it was prepared against, as the core driver reads
/// it: each slot's targets are the plan's own, its domain the definition's.
struct PlannedInputs<'a> {
    definitions: &'a [InputDefinition],
    inputs: &'a [(Vec<ConnectorId>, Value)],
}

impl FrameInputs for PlannedInputs<'_> {
    fn slot_count(&self) -> usize {
        self.definitions.len()
    }

    fn value_count(&self) -> usize {
        self.inputs.len()
    }

    fn slot(&self, slot: usize) -> InputSlot<'_> {
        let definition = &self.definitions[slot];
        InputSlot {
            targets: &self.inputs[slot].0,
            min: definition.min.as_ref(),
            max: definition.max.as_ref(),
        }
    }

    fn value(&self, slot: usize) -> &Value {
        &self.inputs[slot].1
    }
}
