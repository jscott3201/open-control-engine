//! The live parameter table — tune-at-rest (`08` §4). CDL parameters are time-invariant and
//! changeable only at rest (CDL §7.4.2), so the facade exposes a typed, dotted-path-addressable
//! table with an explicit **halt → set → resume** lifecycle. Setting a parameter while ticking is a
//! usage error (`OcError::ParamWhileRunning`), not a silent live patch — a mid-horizon change would
//! break the determinism contract (CDL §7.16).
//!
//! The at-rest source of truth is each `BlockInstance.params` on the flat model (D1); this table is
//! a flat, addressable **mirror** over them. The tick reads only the in-memory folded block state,
//! never this table (perf §6). `resume` re-folds any edits back into the model and re-instantiates
//! the affected blocks.

use oce_blocks::{ParamRule, lookup};
use oce_graph::allocate_state;
use oce_model::{BlockId, ModelGraph, Value, ValueType};

use crate::engine::{Engine, instantiate_blocks};
use crate::error::OcError;
use crate::state_manifest::ManifestSource;
use crate::state_program::{ProgramRecord, any_length};

mod class_rules;
mod emit_order;
mod path_index;
mod schedule_shape;

pub use class_rules::ResumeReport;
use path_index::{PathBase, PathIndex};

/// The engine's coarse lifecycle gate for tuning (`08` §4). `Running` is the post-load default;
/// `set_param` is permitted only in `Halted` (CDL §7.4.2 — params never change while advancing).
/// Hosts must treat an unrecognized mode as ineligible for tuning.
///
/// ```compile_fail,E0004
/// use oce_api::RunMode::{self, *};
/// fn inspect(value: RunMode) {
///     match value {
///         Halted | Running => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_api::RunMode::{self, *};
/// fn inspect(value: RunMode) {
///     match value {
///         Halted | Running => (),
///         _ => (),
///     }
/// }
/// ```
#[non_exhaustive]
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum RunMode {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Tune-at-rest window: `set_param` is permitted.
    Halted,
    /// Normal advancing state (the post-load default): `set_param` is rejected.
    #[default]
    Running,
}

/// Declared, non-computational metadata for a parameter (CDL §7.4.1) — a flat, owned, backend-free
/// DTO (R-API-8). `value_type` is read from the value; `min`/`max` come from registry-published
/// class parameter rules where they can be represented as static single-parameter bounds; `unit`
/// and `quantity` remain `None` until per-parameter attribute provenance is carried on
/// `oce_model::ParamTable`. Surfaced as the third element of [`ParamTable::iter`].
///
/// ```compile_fail,E0639
/// use oce_api::ParamAttrs;
/// fn rebuild(row: ParamAttrs) { let _ = ParamAttrs { ..row }; }
/// ```
///
/// ```
/// use oce_api::ParamAttrs;
/// fn inspect(row: ParamAttrs) { let ParamAttrs { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ParamAttrs {
    /// Structural type of the parameter.
    pub value_type: ValueType,
    /// Available static lower bound; absence does not exclude cross-parameter constraints.
    pub min: Option<f64>,
    /// Available static upper bound; absence does not exclude cross-parameter constraints.
    pub max: Option<f64>,
    /// SI computation unit; metadata only.
    pub unit: Option<String>,
    /// Physical quantity; metadata only.
    pub quantity: Option<String>,
}

/// One row of [`ParamTable`]: a dotted-path-addressed mirror of one `BlockInstance.params` entry.
/// Private — `block`/`name` are the write-back address (R-API-8: `BlockId` is an `oce-model` index,
/// kept internal and never yielded by `iter`).
#[derive(Clone, Debug)]
struct ParamEntry {
    /// What the row's path starts with; the path is this, `.` and `name`.
    base: PathBase,
    block: BlockId,
    name: std::sync::Arc<str>,
    value: Value,
    declared: ParamAttrs,
}

/// Addressable, typed, store-free view of every `parameter` in the loaded model (`08` §4). Keyed by
/// dotted instance path. A **mirror**: the at-rest source of truth is each `BlockInstance.params`.
///
/// Each row holds its block's instance IRI shared with the model and its name, never its path
/// spelled: a path is spelled when [`Self::iter`] hands it out, and found by its hash
/// (`path_index`), so the table holds a fixed size for each parameter whatever the IRI's length
/// (issue #807).
#[derive(Clone, Default)]
pub struct ParamTable {
    /// In the model's order: block after block, each block's rows in the order of its own table.
    /// No edit adds, removes, moves or renames a row.
    entries: Vec<ParamEntry>,
    index: PathIndex,
}

/// The rows, in their order; the index, a function of them, is left out.
impl std::fmt::Debug for ParamTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParamTable")
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

impl ParamTable {
    /// Build the table from a flattened model — one row per `(block, parameter)`, keyed by the
    /// dotted `"<instance_iri>.<name>"` path (a synthetic `b<id>` base for an unnamed hand-built
    /// block). First-wins on a duplicate path (a well-formed model has unique instance paths).
    pub(crate) fn build_at_load(model: &ModelGraph) -> ParamTable {
        let mut entries = Vec::new();
        for blk in &model.blocks {
            let base = PathBase::of(blk.instance_iri.as_ref(), blk.id);
            for (name, value) in &blk.params.values {
                let (min, max) = static_param_bounds(&blk.class_iri, name);
                let declared = ParamAttrs {
                    value_type: value.value_type(),
                    min,
                    max,
                    unit: None,
                    quantity: None,
                };
                entries.push(ParamEntry {
                    base: base.clone(),
                    block: blk.id,
                    name: name.clone(),
                    value: value.clone(),
                    declared,
                });
            }
        }
        let index = PathIndex::of(entries.iter().map(|e| (&e.base, &*e.name)));
        ParamTable { entries, index }
    }

    /// The row whose path is `path`, the first such row when two spell one path.
    fn find(&self, path: &str) -> Option<usize> {
        self.index.find(path, |row| {
            let entry = &self.entries[row];
            (&entry.base, &*entry.name)
        })
    }

    /// The rows of `block`, in the order of the block's own table; empty for a block without
    /// parameters. Costs a search for the first of them.
    fn rows_of(&self, block: BlockId) -> &[ParamEntry] {
        // Blocks are in ascending order (see `entries`), so a block's rows are one run.
        let first = self.entries.partition_point(|entry| entry.block < block);
        let run = &self.entries[first..];
        &run[..run.partition_point(|entry| entry.block == block)]
    }

    /// The table of the block that row `idx` belongs to, as `resume` would fold it in: with every
    /// pending edit of that block, and `value` for the row itself. Copies the block's rows.
    fn staged_table(&self, idx: usize, value: &Value) -> oce_model::ParamTable {
        let edited = &self.entries[idx];
        let staged = |row: &ParamEntry| {
            let value = if std::ptr::eq(row, edited) {
                value
            } else {
                &row.value
            };
            (row.name.clone(), value.clone())
        };
        oce_model::ParamTable {
            values: self.rows_of(edited.block).iter().map(staged).collect(),
        }
    }

    /// Owned enumeration yielding `(path, value, declared attributes)` (R-PUB-6; satisfies `08`
    /// §11.1 "(String, Value) plus declared attributes"). `ParamAttrs` is the flat DTO — never the
    /// `oce_model::Attrs` enum, which would leak the model's internal attribute shape (R-API-8).
    pub fn iter(&self) -> impl Iterator<Item = (String, Value, ParamAttrs)> + '_ {
        self.entries
            .iter()
            .map(|e| (e.base.path(&e.name), e.value.clone(), e.declared.clone()))
    }

    /// Eager owned snapshot (R-PUB-6).
    #[must_use]
    pub fn to_vec(&self) -> Vec<(String, Value, ParamAttrs)> {
        self.iter().collect()
    }

    /// Number of parameters in the table.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the model has no parameters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Engine {
    /// Read the current value of a parameter by dotted instance path. Always allowed (read-only).
    ///
    /// # Errors
    /// [`OcError::UnknownPoint`] if `path` is not a parameter in the loaded model. Never panics.
    pub fn get_param(&self, path: &str) -> Result<Value, OcError> {
        let idx = self
            .params
            .find(path)
            .ok_or_else(|| OcError::UnknownPoint(path.to_string()))?;
        // `idx` came from our own index of `entries`, so it is in-bounds (R-ERR-1).
        Ok(self.params.entries[idx].value.clone())
    }

    /// The full live parameter table (host GUI / owned enumeration via [`ParamTable::iter`]).
    #[must_use]
    pub fn params(&self) -> &ParamTable {
        &self.params
    }

    /// The current tune-at-rest lifecycle mode.
    #[must_use]
    pub fn mode(&self) -> RunMode {
        self.mode
    }

    /// Halt: enter the tune-at-rest window so `set_param` is accepted. Idempotent. This does
    /// **not** stop the engine: the tick loop is unaffected if the host continues calling it.
    ///
    /// # Errors
    /// Infallible today; returns `Result` for forward-compatibility (a future durable adapter may
    /// flush on halt). Never panics.
    pub fn halt(&mut self) -> Result<(), OcError> {
        self.mode = RunMode::Halted;
        Ok(())
    }

    /// Set a parameter by dotted instance path. **Only permitted when `mode() == Halted`** (CDL
    /// §7.4.2 — params never change while the model advances). The value must have the parameter's
    /// declared type; no coercion (`01` §5 invariant 3). It is then judged by the check a load
    /// makes: the block's parameters, with every edit still pending and this value in place,
    /// against the engine-wide finiteness rule and the class's registry parameter rules. A refused
    /// edit leaves the table, the model and the dirty flag unchanged. The edit is staged and folded
    /// into block state on [`Engine::resume`].
    ///
    /// **A finding that does not refuse** (a warning at a load) is not returned here, because the
    /// next edit may settle it: read [`Engine::param_findings`] once every edit is made, or the
    /// report of [`Engine::resume`].
    ///
    /// **The order of several edits** matters where a rule compares parameters, because each edit is
    /// judged with those made before it. `Stage` with both `n` and `h` changed may need a value in
    /// between, since `0.001 <= h * n <= 0.5` holds at every step. A `TimeTable` holds two rules at
    /// every step: its times must not fall, and in a Logical or Integer table they must end before
    /// `period` (issue #1345).
    ///
    /// - **Times that never fall, as they are written:** between two such tables that a load
    ///   accepts an order always exists. Make the edits, and make the refused ones again, until
    ///   none is left. An order without a refusal: for a longer table `period` first, then the
    ///   times from the last row to the first; for a shorter one the times from the first row to
    ///   the last, then `period`.
    /// - **A round of retries that accepts nothing:** a time, as it is written, is smaller than the
    ///   one before it, in the old table, in the new one or in the mix of both on the way. Such a
    ///   table can load, because the times are compared after `timeScale` has multiplied them and
    ///   the two can round to one number. Then go through 0, which is never refused: the times to 0
    ///   from the first row down, then `timeScale` and `period`, then the new times from the last
    ///   row up. A Real table leaves `Extrapolation.Periodic` before that and takes its own
    ///   `extrapolation` after it. Its times below 0, if it has any, go to 0 before the others,
    ///   from the last of them up, and come back after the others, from the first down.
    ///
    /// The values on the way are only for a stopped engine: no frame is accepted while an edit is
    /// pending, and [`Engine::resume`] takes the last value of each parameter.
    ///
    /// # Errors
    /// [`OcError::ParamWhileRunning`] if not `Halted`; [`OcError::UnknownPoint`] for an unknown path;
    /// [`OcError::ParamType`] on a type mismatch; [`OcError::ParamStructural`] for a structural
    /// parameter (one whose every edit changes the resolved block structure, such as `nin`) and
    /// for a value that, with the block's other pending edits, changes what the frozen schedule
    /// was derived from: the block's port counts, feedthrough, the inputs it reads when it fires,
    /// or an input's event role (for example `PIDWithReset.controllerType` between the modes with
    /// an integrator, PI and PID, and those without, P and PD; also between P and PD, which is
    /// refused even on a model where it would be harmless, so one rule matches a fresh load).
    /// [`OcError::ParamRange`] for a value that a load would refuse, with the findings the load
    /// would report. The checks cost, per edit: a copy of the block's parameter table, the load's
    /// check of it, one constructor call (`O(table size)` for a class with settable table
    /// elements) and an `O(inputs × outputs)` comparison; the trial instance is no larger than the
    /// live one. Never panics (R-ERR-1).
    pub fn set_param(&mut self, path: &str, value: Value) -> Result<(), OcError> {
        if self.mode != RunMode::Halted {
            return Err(OcError::ParamWhileRunning {
                path: path.to_string(),
            });
        }
        let idx = self
            .params
            .find(path)
            .ok_or_else(|| OcError::UnknownPoint(path.to_string()))?;
        if value.value_type() != self.params.entries[idx].declared.value_type {
            return Err(OcError::ParamType {
                path: path.to_string(),
            });
        }
        if self.is_structural_param(idx) {
            return Err(OcError::ParamStructural {
                path: path.to_string(),
            });
        }
        // The load gate's own check, on the block as `resume` would fold it in (issue #1354).
        let staged = self
            .check_staged_block(idx, self.params.staged_table(idx, &value))
            .map_err(|refused| OcError::ParamRange {
                path: path.to_string(),
                findings: refused.diagnostics,
            })?;
        // A value that, with the block's other pending edits, changes what the frozen schedule
        // was derived from (feedthrough, reads at emit, event roles) needs a reload: `resume`
        // does not reschedule (issue #768; `PIDWithReset.controllerType` across P/PD and PI/PID).
        if self.edit_changes_schedule_shape(idx, &staged) {
            return Err(OcError::ParamStructural {
                path: path.to_string(),
            });
        }
        self.params.entries[idx].value = value;
        self.params_dirty = true;
        Ok(())
    }

    /// Resume: re-fold any staged `set_param` edits into block state, re-instantiate the affected
    /// blocks, re-allocate run state, refresh the output snapshot, and return to `Running`. The
    /// schedule is **not** recomputed (structure is value-independent; R-PARAM-3) and conditional-
    /// instance removal is **not** re-run (a structural concern requiring a fresh load, CDL §7.7.4).
    /// Re-seeding `[S]` block state resets the run clock (`prev_t = None`) — a halt/set/resume cycle
    /// restarts the run, the simulation-sweep idiom (R-PARAM-6).
    ///
    /// The [`ResumeReport`] carries what the parameter rules advise about the values the engine now
    /// runs on, for the whole model, with or without an edit: [`Self::param_findings`], which a
    /// load of a model with these values would report too. No finding stops the engine.
    ///
    /// ```
    /// use oce_api::{Engine, Value};
    ///
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// # let mut engine = Engine::new();
    /// # engine.load_cxf(include_bytes!("../tests/fixtures/previous_time_layout/proof.jsonld"))?;
    /// // A `Proof` that waits 0.25 s for a steady input and 0.5 s for the feedback.
    /// engine.halt()?;
    /// engine.set_param("http://example.org#m.b.debounce", Value::Real(1.0))?;
    /// // The feedback delay is now the shorter of the two; the next edit settles it.
    /// assert_eq!(engine.param_findings().len(), 1);
    /// engine.set_param("http://example.org#m.b.feedbackDelay", Value::Real(2.0))?;
    /// let report = engine.resume()?;
    /// assert!(report.findings.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// A resume with edits also gives the program another identity, computed here from the whole
    /// program, so its cost follows the size of the program and not of the edit. No frame, capture
    /// or restore computes it. Checkpoints and snapshots taken before the call still encode, and
    /// restore only into an engine that has the parameters they were taken under. The length of a
    /// snapshot can change with the edit ([`Self::state_snapshot_len`]).
    ///
    /// The frozen schedule's block order is re-validated against the re-instantiated blocks (issue
    /// #791): every connection into an input its consumer reads when it fires must come from a
    /// block scheduled earlier, the emit-before check the blob decoder makes of a blob's schedule.
    /// It covers block order only, not the event plan (which inputs take settled values, what
    /// pulses reach an event input's cone), which is not re-checked (tracked as issue #824). `set_param` refuses every
    /// edit known to break that, so this guards a parameter whose value changes a block's
    /// feedthrough that neither a `Structural` rule nor the schedule-shape guard knows about. Its
    /// cost is bounded by the schedule's size: one pass over the blocks, connectors and
    /// connections, plus one `feeds_through` call for each input and output pair of every
    /// non-`[A]` block, no more than the load's own `compile` made.
    ///
    /// # Errors
    /// [`OcError::ParamStructural`] naming the first edited parameter, in table order, of the
    /// first block (in connection order) the frozen schedule would run before the producer of an
    /// input it now reads at emit time. The name identifies the block, not which of its edits is
    /// the cause: withdraw every pending edit to that block, or reload. [`OcError::Load`] only if a block class
    /// somehow fails to re-instantiate (unreachable on an already-loaded model);
    /// [`OcError::Build`] carrying [`oce_graph::BuildError::StateTooLarge`] if the edited
    /// state-sizing parameters push the re-seeded `[S]` state past
    /// [`oce_graph::MAX_STATE_WORDS`] or the allocator refuses the state-word reservation
    /// within that limit; [`oce_graph::BuildError::ConstructedTooLarge`] if the
    /// re-instantiated blocks exceed [`oce_graph::MAX_CONSTRUCTED_WORDS`] (unreachable while no
    /// editable parameter sizes a block's buffers: the loaded model was within the budget).
    /// A Checked rebuild can return [`OcError::CheckedLoad`] for an empty extremum
    /// (`EmptyExtremum`), workspace reservation failure (`Reservation`) or non-finite
    /// re-seeded value or source firing (`Numeric`). [`OcError::State`] if the edited program has
    /// no identity, as at a load: `SnapshotTooLarge` for a text value past 4 GiB, and
    /// `IneligibleModel` or `MalformedSnapshot` for a value `set_param` never accepts. A shorter
    /// text that takes the program's manifest past its 64 MiB resumes, and every capture works;
    /// only [`Self::program_manifest`] refuses then. [`OcError::Validate`] if the findings pass the
    /// 8 MiB budget on diagnostic text, as at a load: it takes thousands of blocks with a warning
    /// each. Any of these leaves the engine halted with its edits pending and otherwise unchanged:
    /// its model, blocks, run state, schedule and program record are the ones it had before the
    /// call, so a host can `set_param` the offending value back and resume. Never panics (R-ERR-1).
    pub fn resume(&mut self) -> Result<ResumeReport, OcError> {
        let findings = if self.params_dirty {
            // Fence before effective model mutation; even a failed rebuild cannot reuse old plans.
            self.frame_generation = std::sync::Arc::new((*self.frame_generation).clone());
            // Off-tick, `make_mut` deep-clones a graph still shared with a seed or sibling;
            // a sole owner edits in place. Re-fold
            // edits, keeping each replaced value so a refused rebuild can put it back, then rebuild
            // blocks/state/outputs via the shared helpers.
            let execution_mode = self.execution_mode();
            let frame_period = self.frame_period;
            let model = std::sync::Arc::make_mut(&mut self.model);
            let mut replaced: Vec<(usize, usize, Value)> = Vec::new();
            for (row, e) in self.params.entries.iter().enumerate() {
                let values = &mut model.blocks[e.block.0 as usize].params.values;
                if let Some(slot) = values.iter().position(|(n, _)| *n == e.name)
                    && !values[slot].1.bit_eq(&e.value)
                {
                    let old = std::mem::replace(&mut values[slot].1, e.value.clone());
                    replaced.push((row, slot, old));
                }
            }
            let rebuilt = (|| {
                let blocks = instantiate_blocks(model, frame_period)?;
                if let Some(block) =
                    emit_order::first_emit_before_violation(model, &self.schedule.order, &blocks)
                {
                    // The block's first edited parameter; a block that was not edited cannot
                    // read differently, but the block's own path names it if one ever does.
                    let edited = replaced
                        .iter()
                        .map(|&(row, _, _)| &self.params.entries[row])
                        .find(|entry| entry.block == block);
                    let path = edited.map_or_else(
                        || {
                            model.blocks[block.0 as usize]
                                .instance_iri
                                .as_deref()
                                .map_or_else(|| format!("b{}", block.0), str::to_owned)
                        },
                        |entry| entry.base.path(&entry.name),
                    );
                    return Err(OcError::ParamStructural { path });
                }
                let mut state = allocate_state(model, &blocks)?;
                let candidate = execution_mode.build(model, &blocks, &mut state)?;
                // Last, from the parts about to be committed: a refusal here must put the old
                // values back too, because the engine then keeps the record of those.
                let program = ProgramRecord::build(
                    &ManifestSource {
                        model,
                        blocks: &blocks,
                        schedule: &self.schedule,
                        state: &state,
                        frame_definitions: &self.io.frame_definitions,
                        frame_period,
                    },
                    &self.model_id,
                    any_length,
                )?;
                // Each edit was judged when it was staged, so only a list of warnings past the
                // text budget refuses here, as it does at a load.
                let findings = oce_validate::validate_model_parameters(model, |_| None)?;
                Ok((blocks, state, candidate, program, findings))
            })();
            let (blocks, state, candidate, program, findings) = match rebuilt {
                Ok(rebuilt) => rebuilt,
                Err(error) => {
                    for (row, slot, old) in replaced.into_iter().rev() {
                        let block = self.params.entries[row].block;
                        model.blocks[block.0 as usize].params.values[slot].1 = old;
                    }
                    return Err(error);
                }
            };
            self.blocks = blocks;
            self.state = state;
            self.program = Some(std::sync::Arc::new(program));
            if let Some(workspace) = self.checked.as_mut() {
                workspace.candidate = candidate;
            }
            self.prev_t = None;
            self.skipped = 0.0;
            self.params_dirty = false;
            self.durable_restore_ready = false;
            findings
        } else {
            self.param_findings()
        };
        self.mode = RunMode::Running;
        Ok(ResumeReport { findings })
    }

    /// Stage `value` for the parameter at `path` as `set_param` would, but without any of its
    /// checks (type, range, `Structural`, schedule shape): the path a bypass of `set_param`
    /// would take, which `resume`'s schedule check guards (issue #791). Test-only.
    #[cfg(test)]
    pub(crate) fn stage_unchecked(&mut self, path: &str, value: Value) {
        let row = self.params.find(path).expect("a parameter of the model");
        self.params.entries[row].value = value;
        self.params_dirty = true;
        self.mode = RunMode::Halted;
    }
}

fn static_param_bounds(class_path: &str, name: &str) -> (Option<f64>, Option<f64>) {
    let Some(entry) = lookup(class_path) else {
        return (None, None);
    };
    let mut min = None::<f64>;
    let mut max = None::<f64>;
    for rule in entry.param_rules() {
        if let ParamRule::RealGreaterThan {
            name: rule_name,
            min: lower,
        } = *rule
            && rule_name == name
        {
            min = Some(match min {
                Some(current) => current.max(lower),
                None => lower,
            });
        }
        if let ParamRule::RealFiniteGreaterThan {
            name: rule_name,
            min: lower,
        } = *rule
            && rule_name == name
        {
            min = Some(match min {
                Some(current) => current.max(lower),
                None => lower,
            });
        }
        if let ParamRule::RealGreaterOrEqual {
            name: rule_name,
            min: lower,
        } = *rule
            && rule_name == name
        {
            min = Some(match min {
                Some(current) => current.max(lower),
                None => lower,
            });
        }
        if let ParamRule::IntegerGreaterOrEqual {
            name: rule_name,
            min: lower,
        } = *rule
            && rule_name == name
        {
            let lower = lower as f64;
            min = Some(match min {
                Some(current) => current.max(lower),
                None => lower,
            });
        }
        if let ParamRule::IntegerLessOrEqualConstant {
            name: rule_name,
            max: upper,
        } = *rule
            && rule_name == name
        {
            let upper = upper as f64;
            max = Some(match max {
                Some(current) => current.min(upper),
                None => upper,
            });
        }
        if let ParamRule::RealLessOrEqualConstant {
            name: rule_name,
            max: upper,
        } = *rule
            && rule_name == name
        {
            max = Some(match max {
                Some(current) => current.min(upper),
                None => upper,
            });
        }
    }
    (min, max)
}

#[cfg(test)]
#[path = "params/staged_table_tests.rs"]
mod staged_table_tests;
