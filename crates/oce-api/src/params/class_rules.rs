//! What the parameter rules say about an edited engine (issue #1354).
//!
//! No rule is judged here. The load gate's own check (`oce-validate`) is asked about the values
//! that hold, pending edits included: about the edited block when an edit is staged, and about
//! the whole model when a host asks for the findings or resumes.

use oce_blocks::{ParamRule, lookup};
use oce_diag::Diagnostic;
use oce_model::{BlockInstance, ParamTable as BlockTable};
use oce_validate::{ValidationError, validate_instance_parameters, validate_model_parameters};

use crate::engine::Engine;

/// The result of a successful [`Engine::resume`].
///
/// ```compile_fail,E0639
/// use oce_api::ResumeReport;
/// fn rebuild(row: ResumeReport) { let _ = ResumeReport { ..row }; }
/// ```
///
/// ```
/// use oce_api::ResumeReport;
/// fn inspect(row: ResumeReport) { let ResumeReport { .. } = row; }
/// ```
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct ResumeReport {
    /// What the parameter rules advise about the values the engine now runs on: the list
    /// [`Engine::param_findings`] gives after the call. The engine runs whether or not a host
    /// reads it, as after a load that returns [`crate::LoadReport::warnings`].
    pub findings: Vec<Diagnostic>,
}

impl Engine {
    /// What the parameter rules advise about the values that hold now, for the whole model.
    ///
    /// The values judged are those of [`Engine::params`]: while halted, every edit staged so far
    /// is among them, before [`Engine::resume`] folds it in. The findings are the ones a load of
    /// a model with these values reports about its parameters, with the same code, subject, text
    /// and order. The other warnings of [`crate::LoadReport::warnings`] (about the document, its
    /// units or its unused inputs) are not repeated, because no parameter change moves them.
    ///
    /// Every finding is advisory: a value that a rule refuses is never held, since a load and
    /// [`Engine::set_param`] both refuse it. The one exception is a list past the diagnostic text
    /// budget (8 MiB). A load refuses such a model, and so does [`Engine::resume`]; this call
    /// then returns the one `resource-limit-exceeded` error that says how many were left out.
    ///
    /// May be called in any state of the engine; with no model loaded the list is empty. Changes
    /// nothing. Checks every parameter of the model on each call, so ask after a change and not
    /// for each frame. Never panics.
    ///
    /// ```
    /// use oce_api::Engine;
    ///
    /// # fn main() -> Result<(), oce_api::OcError> {
    /// let mut engine = Engine::new();
    /// engine.load_cxf(include_bytes!("../../tests/fixtures/legacy_frame_add.jsonld"))?;
    /// assert!(engine.param_findings().is_empty());
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn param_findings(&self) -> Vec<Diagnostic> {
        let staged = |block: &BlockInstance| self.staged_block(block);
        validate_model_parameters(&self.model, staged).unwrap_or_else(|refused| refused.diagnostics)
    }

    /// `block` with its pending edits in place, or `None` when it has none.
    fn staged_block(&self, block: &BlockInstance) -> Option<BlockInstance> {
        if !self.params_dirty {
            return None;
        }
        let rows = self.params.rows_of(block.id);
        // A block's rows are in the order of its own table (see `ParamTable::entries`).
        let edited = rows
            .iter()
            .zip(&block.params.values)
            .any(|(row, (_, held))| !row.value.bit_eq(held));
        edited.then(|| {
            let values = rows.iter().map(|row| (row.name.clone(), row.value.clone()));
            let params = BlockTable {
                values: values.collect(),
            };
            with_params(block, params)
        })
    }

    /// Judge the block of row `idx` with `params`, its table as it would be staged.
    ///
    /// # Errors
    /// The findings that refuse it. The text is a load's, and so is the subject.
    pub(super) fn check_staged_block(
        &self,
        idx: usize,
        params: BlockTable,
    ) -> Result<BlockTable, ValidationError> {
        let block = self.params.entries[idx].block;
        let Some(block) = self.model.blocks.get(block.0 as usize) else {
            return Ok(params);
        };
        let staged = with_params(block, params);
        validate_instance_parameters(&staged)?;
        Ok(staged.params)
    }

    /// Whether parameter `idx` changes the resolved block structure and therefore requires reload.
    pub(super) fn is_structural_param(&self, idx: usize) -> bool {
        let edited = &self.params.entries[idx];
        let Some(block) = self.model.blocks.get(edited.block.0 as usize) else {
            return false;
        };
        let Some(entry) = lookup(&block.class_iri) else {
            return false;
        };
        entry.param_rules().iter().any(|rule| {
            matches!(
                rule,
                ParamRule::Structural { .. } | ParamRule::StructuralArrayElements { .. }
            ) && rule.names_parameter(&edited.name)
        })
    }
}

/// `block` with `params` for its table, and without its ports: a parameter check reads none.
fn with_params(block: &BlockInstance, params: BlockTable) -> BlockInstance {
    BlockInstance {
        id: block.id,
        class_iri: block.class_iri.clone(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params,
        decl_order: block.decl_order,
        instance_iri: block.instance_iri.clone(),
    }
}
