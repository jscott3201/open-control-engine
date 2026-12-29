//! Several parameters of a stopped engine changed in one step (issue #1370).
//!
//! [`Engine::set_params`] judges only the values that hold once every change of the list is made,
//! together with the changes already pending, so no order of the changes counts and no value in
//! between is judged. [`Engine::set_param`] is the same code with a list of one.
//!
//! **All or nothing.** Everything is judged before anything is written: a refused list leaves the
//! table, the pending changes, the dirty flag and the run state as they were.
//!
//! **Cost.** The list is sorted by the rows of the table, which are in the model's block order, so
//! the changes of one block sit together and merge with its rows in one walk. Each block that the
//! list touches is judged once, however many of its parameters change: one copy of its table, one
//! check of a load and one trial instance, and a second copy without the refused values where the
//! check refuses some. A block refused for its schedule shape gets one more trial for each of its
//! changes, to name the one that does it; no class with such a value has a table that a model can
//! make long. For a list of `n` changes that is `n` lookups, a sort
//! of `n` and work in proportion to the tables touched. A list needs no limit of its own: a
//! parameter that it names twice refuses it, so past one change for each parameter of the model
//! each further entry only adds its lookup.

use oce_blocks::{ParamRule, lookup};
use oce_diag::Diagnostic;
use oce_model::{ParamTable as BlockTable, Value};

use super::RunMode;
use super::refused::{ParamRefusalCause, Refusals, RefusedParams};
use crate::engine::Engine;
use crate::error::OcError;

/// The result of an accepted [`Engine::set_params`].
///
/// ```compile_fail,E0639
/// use oce_api::SetParamsReport;
/// fn rebuild(row: SetParamsReport) { let _ = SetParamsReport { ..row }; }
/// ```
///
/// ```
/// use oce_api::SetParamsReport;
/// fn inspect(row: SetParamsReport) { let SetParamsReport { .. } = row; }
/// ```
#[must_use = "the report can hold warnings about the values that now hold, or the error that there are too many to list: read `findings`"]
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct SetParamsReport {
    /// What the parameter rules advise about the values that hold after the change, for the whole
    /// model: the list [`Engine::param_findings`] gives after the call. The changes are made
    /// whether or not a host reads it.
    ///
    /// Each finding is a warning, with one exception. When the findings of the whole model take
    /// more than 8 MiB of text, the list is one `resource-limit-exceeded` error, which says how
    /// many were left out, and no warning. The changes are then pending all the same, and
    /// [`Engine::resume`] refuses them with [`OcError::Validate`] until later changes bring the
    /// findings within the budget.
    pub findings: Vec<Diagnostic>,
}

/// One change of a list, found in the table.
#[derive(Clone, Copy)]
pub(super) struct Placed {
    /// The row of the parameter.
    pub(super) row: usize,
    /// The position of the change in the list.
    pub(super) entry: usize,
}

impl Engine {
    /// Set several parameters in one step, judged only by the values that hold at the end.
    /// **Only permitted when `mode() == Halted`**, as [`Engine::set_param`], and staged like it:
    /// [`Engine::resume`] folds the values into block state.
    ///
    /// `changes` gives each parameter by its dotted instance path, with its new value. All of the
    /// changes are made or none. No order of the list matters, and no value in between is judged:
    /// each block that the list touches is checked once, with every change of the list and every
    /// earlier pending one in place, as a load checks a model that holds these values. So a list is
    /// accepted where each single change would be refused on its way, such as `CDL.Integers.Stage`
    /// from 1 stage with `h = 0.5` to 1000 stages with `h = 0.0005`, or a whole new table for a
    /// `TimeTable`. An accepted list and [`Engine::resume`] give the engine that a load of the
    /// model with the final values gives.
    ///
    /// The [`SetParamsReport`] carries what the rules advise about the values that now hold, or
    /// one error when that is more text than a load would accept: the changes are then made, and
    /// [`Engine::resume`] refuses them ([`SetParamsReport::findings`]).
    ///
    /// A list with one change does what [`Engine::set_param`] does, with the same errors. An empty
    /// list is accepted in any mode and changes nothing.
    ///
    /// ```
    /// use oce_api::{Engine, OcError, ParamRefusalCause, Value};
    ///
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// # let mut engine = Engine::new();
    /// # let _ = engine.load_cxf(include_bytes!("../../tests/fixtures/previous_time_layout/proof.jsonld"))?;
    /// // A `Proof` that waits 0.25 s for a steady input and 0.5 s for the feedback.
    /// let debounce = "http://example.org#m.b.debounce";
    /// let feedback = "http://example.org#m.b.feedbackDelay";
    /// engine.halt()?;
    /// let report = engine.set_params(&[
    ///     (debounce, Value::Real(2.0)),
    ///     (feedback, Value::Real(1.0)),
    /// ])?;
    /// // The changes are made. A load of these values warns that `feedbackDelay` is too short.
    /// for finding in &report.findings {
    ///     println!("{}: {}", finding.severity, finding.message);
    /// }
    /// assert_eq!(report.findings.len(), 1);
    ///
    /// // One change that cannot be made refuses the list, and the error names every cause.
    /// let refused = engine.set_params(&[
    ///     (debounce, Value::Integer(3)),
    ///     (feedback, Value::Real(4.0)),
    ///     ("http://example.org#m.b.delay", Value::Real(1.0)),
    /// ]);
    /// let Err(OcError::ParamsRefused { source: refused, .. }) = refused else {
    ///     panic!("two of the changes cannot be made");
    /// };
    /// let causes: Vec<_> = refused.refusals().map(|refusal| refusal.cause).collect();
    /// assert_eq!(causes, [ParamRefusalCause::UnknownPath, ParamRefusalCause::Type]);
    /// assert!(matches!(engine.get_param(feedback)?, Value::Real(held) if held == 1.0));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// **Cost.** A lookup for each change, and for each block that the list touches one copy of its
    /// parameter table (two where a load would refuse its values), one check of it and one trial
    /// instance, never one for each change. Only a list that is refused because values change what
    /// the schedule was built from costs one trial for each change of that block. The
    /// report checks every parameter of the model once. A list has no limit of its own, because a
    /// parameter named twice refuses it.
    ///
    /// # Errors
    /// For a list of two or more changes, [`OcError::ParamsRefused`] with every cause that can be
    /// told, each with its parameters: a path that names no parameter, a value of another type, a
    /// change that needs a reload, a parameter that the list names more than once, and values that
    /// a load would refuse, with the findings of the load. [`RefusedParams`] says what is not told
    /// until the named causes are corrected: the values of a block with a parameter named twice,
    /// with another type or a structural one, the value of an unknown path, and what a load does
    /// not report at once.
    ///
    /// For a list of one change, the error of [`Engine::set_param`]. For any list that is not
    /// empty, [`OcError::ParamWhileRunning`] with the first path if not `Halted`.
    ///
    /// After an error the engine is as it was: its values, its earlier pending changes, its
    /// findings and its run state. Never panics (R-ERR-1).
    pub fn set_params(&mut self, changes: &[(&str, Value)]) -> Result<SetParamsReport, OcError> {
        self.stage(changes)?;
        Ok(SetParamsReport {
            findings: self.param_findings(),
        })
    }

    /// Judge `changes` and stage them all, or none.
    pub(super) fn stage(&mut self, changes: &[(&str, Value)]) -> Result<(), OcError> {
        let Some((first, _)) = changes.first() else {
            return Ok(());
        };
        if self.mode != RunMode::Halted {
            return Err(OcError::ParamWhileRunning {
                path: (*first).to_string(),
            });
        }
        let mut refusals = Refusals::default();
        let mut placed = Vec::with_capacity(changes.len().min(self.params.entries.len()));
        for (entry, (path, _)) in changes.iter().enumerate() {
            match self.params.find(path) {
                Some(row) => placed.push(Placed { row, entry }),
                None => refusals.push(ParamRefusalCause::UnknownPath, changes, &[entry], vec![]),
            }
        }
        // By row, so by block; the entries that name one row in the order of the list.
        placed.sort_unstable_by_key(|change| (change.row, change.entry));
        let block_of = |change: &Placed| self.params.entries[change.row].block;
        for block in placed.chunk_by(|left, right| block_of(left) == block_of(right)) {
            self.judge_block(block, changes, &mut refusals);
        }
        if let Some(refused) = refusals.finish() {
            return Err(refused_list(refused, changes.len()));
        }
        for change in placed {
            self.params.entries[change.row].value = changes[change.entry].1.clone();
        }
        self.params_dirty = true;
        Ok(())
    }

    /// Judge the changes of one block, sorted by row, and record what refuses them.
    fn judge_block(&self, block: &[Placed], changes: &[(&str, Value)], refusals: &mut Refusals) {
        let Some(first) = block.first() else {
            return;
        };
        let id = self.params.entries[first.row].block;
        let instance = self.model.blocks.get(id.0 as usize);
        let rules = instance
            .and_then(|instance| lookup(&instance.class_iri))
            .map_or(&[][..], |entry| entry.param_rules());
        let mut one_value_each = true;
        for named in block.chunk_by(|left, right| left.row == right.row) {
            let row = &self.params.entries[named[0].row];
            let declared = row.declared.value_type;
            let other_type = |change: &&Placed| changes[change.entry].1.value_type() != declared;
            if let Some(change) = named.iter().find(other_type) {
                refusals.push(ParamRefusalCause::Type, changes, &[change.entry], vec![]);
                one_value_each = false;
            } else if rules.iter().any(|rule| is_structural(rule, &row.name)) {
                let cause = ParamRefusalCause::Structural;
                refusals.push(cause, changes, &[named[0].entry], vec![]);
                one_value_each = false;
            }
            if named.len() > 1 {
                let cause = ParamRefusalCause::Repeated;
                refusals.push(cause, changes, &[named[0].entry], vec![]);
                one_value_each = false;
            }
        }
        let (true, Some(instance)) = (one_value_each, instance) else {
            return;
        };
        // The load gate's own check, on the block as `resume` would fold it in (issue #1354).
        let staged = self.params.staged_table(block, changes);
        let not_refused: Vec<Placed>;
        let (kept, staged) = match self.check_staged_block(instance, staged) {
            Ok(staged) => (block, staged),
            Err(refused) => {
                let is_read =
                    |change: &Placed| refused.reads(&self.params.entries[change.row].name);
                let (mut about, mut kept): (Vec<Placed>, Vec<Placed>) =
                    block.iter().copied().partition(is_read);
                if about.is_empty() {
                    // No error says that it was read from a changed parameter. None is known to
                    // do that: a value that the block works out names what it comes from. Any
                    // change can then be the one to correct, so nothing else holds for certain.
                    std::mem::swap(&mut about, &mut kept);
                }
                let findings = refused.into_error().diagnostics;
                let cause = ParamRefusalCause::Range;
                refusals.push(cause, changes, &in_list_order(&about), findings);
                if kept.is_empty() {
                    return;
                }
                // The refused values will be corrected, and what to is not known. So the shape is
                // compared with the held values in their place: a reload that the other changes
                // need is needed whatever the corrected values are.
                not_refused = kept;
                let staged = self.params.staged_table(&not_refused, changes);
                (&not_refused[..], staged)
            }
        };
        // Values that, with the block's other pending ones, change what the frozen schedule was
        // derived from (feedthrough, reads at emit, event roles) need a reload: `resume` does not
        // reschedule (issue #768; `PIDWithReset.controllerType` across P/PD, PI/PID).
        if self.changes_schedule_shape(id, &staged) {
            // The change that does it on its own is the one to name, not a sound one beside it.
            // One trial for each change, and only for a class with a value that decides a shape.
            let does_it = |change: &Placed| {
                let staged = self.params.staged_table(&[*change], changes);
                self.changes_schedule_shape(id, &staged)
            };
            let alone: Vec<Placed> = kept.iter().copied().filter(does_it).collect();
            let named = if alone.is_empty() { kept } else { &alone };
            let cause = ParamRefusalCause::Structural;
            refusals.push(cause, changes, &in_list_order(named), vec![]);
        }
    }
}

/// The entries of `changes`, in the order of the list.
fn in_list_order(changes: &[Placed]) -> Vec<usize> {
    let mut entries: Vec<usize> = changes.iter().map(|change| change.entry).collect();
    entries.sort_unstable();
    entries
}

/// Whether `rule` says that every change of the parameter `name` needs a reload.
fn is_structural(rule: &ParamRule, name: &str) -> bool {
    matches!(
        rule,
        ParamRule::Structural { .. } | ParamRule::StructuralArrayElements { .. }
    ) && rule.names_parameter(name)
}

/// The error for a refused list of `changes` changes: [`Engine::set_param`]'s own for one.
fn refused_list(refused: RefusedParams, changes: usize) -> OcError {
    if changes == 1 {
        refused.into_single()
    } else {
        OcError::ParamsRefused { source: refused }
    }
}

impl super::ParamTable {
    /// The table of the block that `changes` belong to, as `resume` would fold it in: with every
    /// pending edit of that block, and the values of `list` that `changes` point to. `changes` are
    /// of one block, sorted by row, each row once. One walk over the block's rows, copying them.
    pub(super) fn staged_table(&self, changes: &[Placed], list: &[(&str, Value)]) -> BlockTable {
        let Some(block) = changes.first().map(|change| self.entries[change.row].block) else {
            return BlockTable::default();
        };
        let rows = self.rows_of(block);
        let mut changes = changes.iter().peekable();
        let staged = self.entries[rows.clone()]
            .iter()
            .zip(rows)
            .map(|(held, row)| {
                let changed = changes.next_if(|change| change.row == row);
                let value = changed.map_or(&held.value, |change| &list[change.entry].1);
                (held.name.clone(), value.clone())
            });
        BlockTable {
            values: staged.collect(),
        }
    }
}
