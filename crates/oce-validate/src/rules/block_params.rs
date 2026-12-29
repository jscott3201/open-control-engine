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
//! table also holds limits beside the class rules, which move no content id. A worked-out value
//! that overflows is refused in every class, listed there or not (issue #1338).

use std::collections::HashSet;
use std::sync::Arc;

use crate::findings::Findings;
use oce_blocks::{
    DerivedParameterValue, PARAM_LIMITS, ParamLimits, ParamRule, derived_parameter_values, lookup,
    parameter_kind_fault,
};
use oce_diag::{DiagCode, Diagnostic, quoted_identifier};
use oce_model::{BlockInstance, ModelGraph, Value, enum_descriptor};

use super::params::check_rule;
use super::params_flattened::range_error;
use super::{block_subject_of, params_finite, params_kinds};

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
    let has_non_finite = params_finite::check_finite_params(blk, diags);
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
    judge_rules(blk, entry.param_rules(), limits, diags);
    // Advisory, beside the class rules and not one of them (issue #879).
    super::stage_hold::check_stage_zero_hold(blk, diags);
}

/// Judge the class rules `own` and the limits beside them, so that one wrong value gives one
/// finding.
///
/// - The values that the model gives come first. A limit waits where a class rule or the kind of
///   the value already refuses a parameter that the limit names.
/// - A value that the block works out waits where the value it is worked out from is refused: that
///   one is the value to correct.
/// - A worked-out value that is not finite is refused in every class, as the same value given by
///   the model is, and no rule reads it.
fn judge_rules(
    blk: &BlockInstance,
    own: &[ParamRule],
    limits: Option<&ParamLimits>,
    diags: &mut Findings,
) {
    let worked_out: Vec<_> = derived_parameter_values(&blk.class_iri, &blk.params).collect();
    let judged = limits.map_or(&[][..], |row| row.judged_when_left_out);
    let beside = limits.map_or(&[][..], |row| row.rules);
    let rules = own.iter().map(|rule| (*rule, false));
    let rules = rules.chain(beside.iter().map(|rule| (*rule, true)));

    let mut refused = Vec::new();
    let mut waiting = Vec::new();
    for (rule, is_limit) in rules {
        let read: Vec<_> = worked_out
            .iter()
            .filter(|value| judged.contains(&value.parameter))
            .filter(|value| rule.names_parameter(value.parameter))
            .collect();
        if !read.is_empty() {
            waiting.push((rule, is_limit, read));
        } else if !(is_limit && is_refused_already(blk, rule, &refused))
            && diags.judge(rule, |diags| check_rule(blk, rule, diags))
        {
            refused.push(rule);
        }
    }

    let mut usable = Vec::new();
    for value in &worked_out {
        if refused
            .iter()
            .any(|rule| rule.names_parameter(value.operand))
        {
            continue;
        }
        if value.value.is_finite() {
            usable.push(value);
            continue;
        }
        diags.push_about(
            [value.parameter, value.operand].map(Arc::from),
            params_finite::non_finite(blk, value.parameter, value.value, &origin(blk, value)),
        );
    }
    if waiting.is_empty() {
        return;
    }
    // The block with the judged values in place, as if the model gave them. A rule finds any other
    // parameter left out here too, so a value gets the same verdict given or worked out.
    let mut block = blk.clone();
    let values = usable
        .iter()
        .filter(|value| judged.contains(&value.parameter));
    let values = values.map(|value| (Arc::from(value.parameter), Value::Real(value.value)));
    block.params.values.extend(values);
    for (rule, is_limit, read) in waiting {
        if !read.iter().all(|value| usable.contains(value))
            || is_limit && is_refused_already(&block, rule, &refused)
        {
            continue;
        }
        if diags.judge(rule, |diags| check_worked_out(&block, rule, &read, diags)) {
            diags.also_about(read.iter().map(|value| Arc::from(value.operand)));
            refused.push(rule);
        }
    }
}

/// Whether the kind of a value or one of the rules in `refused` already refuses a parameter of
/// `blk` that the limit `rule` names.
fn is_refused_already(blk: &BlockInstance, rule: ParamRule, refused: &[ParamRule]) -> bool {
    blk.params.values.iter().any(|(name, value)| {
        rule.names_parameter(name)
            && (refused.iter().any(|other| other.names_parameter(name))
                || parameter_kind_fault(&blk.class_iri, name, value).is_some())
    })
}

/// Judge `rule` on a block that holds the worked-out values `read`, and say in each finding how
/// they were worked out.
fn check_worked_out(
    block: &BlockInstance,
    rule: ParamRule,
    read: &[&DerivedParameterValue],
    diags: &mut Findings,
) {
    let origins: String = read.iter().map(|value| origin(block, value)).collect();
    let mut found = Findings::default();
    check_rule(block, rule, &mut found);
    for finding in found.iter() {
        diags.raise(|| {
            Diagnostic::new(
                finding.severity,
                finding.code,
                format!("{}{origins}", finding.message),
            )
            .with_subject(block_subject_of(block))
        });
    }
}

/// What a finding says about a worked-out value: its formula, and the value that the model gives
/// for the parameter in it. An authoring tool finds the value to correct by that name.
fn origin(blk: &BlockInstance, value: &DerivedParameterValue) -> String {
    let mut text = format!(
        "; `{}` is left out, so it is `{}`",
        value.parameter, value.formula
    );
    let mut given = blk.params.values.iter();
    match given.find(|(name, _)| name.as_ref() == value.operand) {
        Some((name, Value::Real(given))) => text.push_str(&format!(" with `{name}` = {given}")),
        Some((name, Value::Integer(given))) => text.push_str(&format!(" with `{name}` = {given}")),
        _ => {}
    }
    text
}

#[cfg(test)]
#[path = "block_params_tests.rs"]
mod tests;
