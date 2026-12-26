//! The one check of a block's parameters, at a load and after a parameter change (issue #1354).
//!
//! [`check_block`] takes a block as it stands, with every value that holds, and reports what the
//! class's rules say about it. The load gate runs it over every block of a model, and
//! `oce-api`'s `set_param` runs it over the edited block with the pending edits in place, so the
//! same values give the same findings whichever way they came.
//!
//! **What a rule judges.** A class rule judges the values that a model gives, and says nothing
//! about a parameter that the model leaves out. The exceptions are listed in
//! [`oce_blocks::PARAM_LIMITS`]: for a parameter named there as judged when it is left out, the
//! rules are applied to the value that the block works out for it, and the finding says so. That
//! table also holds limits beside the class rules, which move no content id.

use std::collections::HashSet;
use std::sync::Arc;

use crate::findings::Findings;
use oce_blocks::{PARAM_LIMITS, ParamLimits, ParamRule, derived_parameter_value, lookup};
use oce_diag::{DiagCode, Diagnostic, quoted_identifier};
use oce_model::{BlockInstance, ModelGraph, Value, enum_descriptor};

use super::params::check_rule;
use super::params_flattened::range_error;
use super::{block_subject_of, params_kinds};

/// Check raw resolved block parameters against the registry-published class rules.
///
/// Unknown classes are skipped here for parity with `check_port_types`: `oce-api` owns the typed
/// load error for unresolved block implementations.
pub(crate) fn check_block_params(model: &ModelGraph, diags: &mut Findings) {
    for blk in &model.blocks {
        check_block(blk, PARAM_LIMITS, diags);
    }
}

/// Check the parameters of `blk` as they stand, with `limits` beside the class rules (always
/// [`PARAM_LIMITS`] outside tests). Reads no port and nothing else of the model.
pub(crate) fn check_block(blk: &BlockInstance, limits: &[ParamLimits], diags: &mut Findings) {
    let mut names = HashSet::with_capacity(blk.params.values.len());
    for (name, _) in &blk.params.values {
        if !names.insert(name.as_ref()) {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::DuplicateParameter,
                    format!(
                        "block `{}` carries duplicate parameter name `{name}`",
                        quoted_identifier(&blk.class_iri),
                        name = quoted_identifier(name.as_ref())
                    ),
                )
                .with_subject(block_subject_of(blk))
            });
        }
    }
    super::params_element_names::check_element_name_spelling(blk, diags);
    // Engine-wide finiteness gate (issue #362): runs for every block, registered or not.
    let has_non_finite = super::params_finite::check_finite_params(blk, diags);
    let Some(entry) = lookup(&blk.class_iri) else {
        return;
    };
    // A name the class does not declare is read by no block (issue #748), whatever its value.
    super::params_declared::check_declared_parameter_names(blk, entry.param_rules(), diags);
    for (name, value) in &blk.params.values {
        if let Value::Enum { class, ordinal } = value
            && enum_descriptor(*class).is_none_or(|descriptor| {
                *ordinal == 0 || *ordinal as usize > descriptor.members.len()
            })
        {
            diags.push_about(
                [name.clone()],
                range_error(
                    blk,
                    format!(
                        "enum parameter `{name}` on block `{}` is outside its canonical descriptor",
                        quoted_identifier(&blk.class_iri),
                        name = quoted_identifier(name.as_ref())
                    ),
                ),
            );
        }
    }
    // Every class rule presumes finite Real operands. A block already refused for a
    // non-finite parameter reports only that cause: its range/ordering, required-parameter,
    // kind and array-shape rules all wait until the value is fixed (the load fails anyway).
    if has_non_finite {
        return;
    }
    // Every parameter the catalog types holds a value of its kind (issue #734). The class
    // rules below judge the kind of the parameters they name; this fills the rest.
    params_kinds::check_parameter_kinds(blk, entry.param_rules(), diags);
    let limits = limits
        .iter()
        .find(|row| row.class_path == blk.class_iri.as_ref());
    let rules = entry
        .param_rules()
        .iter()
        .chain(limits.map_or(&[][..], |row| row.rules));
    match limits.and_then(|row| WorkedOut::of(blk, row.judged_when_left_out)) {
        None => rules.for_each(|rule| diags.judge(*rule, |diags| check_rule(blk, *rule, diags))),
        Some(worked_out) => rules.for_each(|rule| {
            diags.judge(*rule, |diags| worked_out.check_rule(blk, *rule, diags));
        }),
    }
    // Advisory, beside the class rules and not one of them (issue #879).
    super::stage_hold::check_stage_zero_hold(blk, diags);
}

/// A block with the judged values it works out for itself in place, as if the model gave them.
struct WorkedOut {
    /// Each parameter left out and judged, with what the finding says about its value.
    notes: Vec<(&'static str, String)>,
    block: BlockInstance,
}

impl WorkedOut {
    /// `None` when `blk` gives every parameter in `judged`, or works none of the others out.
    fn of(blk: &BlockInstance, judged: &[&'static str]) -> Option<Self> {
        let derived: Vec<_> = judged
            .iter()
            .filter_map(|&name| {
                derived_parameter_value(&blk.class_iri, name, &blk.params)
                    .map(|value| (name, value))
            })
            .collect();
        if derived.is_empty() {
            return None;
        }
        let mut block = blk.clone();
        let notes = derived
            .into_iter()
            .map(|(name, derived)| {
                let value = Value::Real(derived.value);
                block.params.values.push((Arc::from(name), value));
                let note = format!("; `{name}` is left out, so it is `{}`", derived.formula);
                (name, note)
            })
            .collect();
        Some(Self { notes, block })
    }

    /// Judge `rule` on the block with its worked-out values, and say in each finding which of the
    /// values the rule reads were worked out and how.
    fn check_rule(&self, blk: &BlockInstance, rule: ParamRule, diags: &mut Findings) {
        let notes: String = self
            .notes
            .iter()
            .filter(|(name, _)| rule.names_parameter(name))
            .map(|(_, note)| note.as_str())
            .collect();
        if notes.is_empty() {
            return check_rule(blk, rule, diags);
        }
        let mut found = Findings::default();
        check_rule(&self.block, rule, &mut found);
        for finding in found.iter() {
            diags.raise(|| {
                Diagnostic::new(
                    finding.severity,
                    finding.code,
                    format!("{}{notes}", finding.message),
                )
                .with_subject(block_subject_of(blk))
            });
        }
    }
}

#[cfg(test)]
#[path = "block_params_tests.rs"]
mod tests;
