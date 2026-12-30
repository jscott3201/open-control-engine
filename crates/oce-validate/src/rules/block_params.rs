//! The one check of a block's parameters, at a load and after a parameter change (issue #1354).
//!
//! [`check_block`] takes a block as it stands, with every value that holds, and reports what the
//! class's rules say about it. The load gate runs it over every block of a model, and
//! `oce-api`'s `set_param` runs it over the edited block with the pending edits in place, so the
//! same values give the same findings whichever way they came.
//!
//! **What a rule judges.** A class rule judges the values that a model gives, and says nothing
//! about a parameter that the model leaves out, with these exceptions. In each of them the finding
//! says which parameter was left out and what value it has:
//!
//! - A rule that compares two parameters compares the literal default of one that is left out with
//!   the other ([`oce_blocks::compared_defaults`], issue #1369). That holds in every class and
//!   needs no table, because the default is a constant that the block runs on. A rule about one
//!   parameter does not read its default: every default is inside its own limit.
//! - For a parameter that [`oce_blocks::PARAM_LIMITS`] names as judged when it is left out, the
//!   rules are applied to the value that the block works out for it.
//!
//! That table also holds limits beside the class rules, which move no content id. A worked-out
//! value that overflows is refused in every class, listed there or not (issue #1338). So is a value that
//! a block runs on in place of a given one (issues #1428 and #1453).
//!
//! **A parameter given twice** has the finding `duplicate-parameter`, and no other error is read from
//! its value: nobody knows which of the two is meant (issue #1458). So the names are compared first,
//! before any value is judged, and [`Findings`] drops each later error that rests on such a value: one
//! about that value, one of a rule that compares it with another parameter, and one about an array
//! whose length it sets. An error stays that is true for both values, as is one about a name that the
//! class does not declare. So does an error about another parameter, and every warning.

use std::collections::HashSet;
use std::sync::Arc;

use crate::findings::Findings;
use oce_blocks::{
    DerivedParameterValue, PARAM_LIMITS, ParamLimits, ParamRule, UsedParameterValue,
    compared_defaults, derived_parameter_values, lookup, parameter_kind_fault,
    used_parameter_values,
};
use oce_diag::{DiagCode, Diagnostic, quoted_identifier};
use oce_model::{BlockInstance, ModelGraph, Value, enum_descriptor};

use super::number_text::number_text;
use super::params::check_rule;
use super::params_flattened::{range_error, real_value};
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
    diags.start_block();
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
            diags.also_about([name.clone()]);
            diags.doubt([name.clone()]);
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
    let limits = limits
        .iter()
        .find(|row| row.class_path == blk.class_iri.as_ref());
    let used = used_parameter_values(&blk.class_iri, &blk.params);
    // A block runs on no value in place of one of another kind. Where the parameter is given twice, one
    // such value is enough, whichever comes first.
    let has_its_kind = |used: &UsedParameterValue| {
        let mut given = blk.params.values.iter();
        !given.any(|(name, value)| {
            name.as_ref() == used.parameter
                && parameter_kind_fault(&blk.class_iri, name, value).is_some()
        })
    };
    let overflowing: Vec<_> = used
        .filter(|used| !used.value.is_finite() && has_its_kind(used))
        .collect();
    judge_values(blk, entry.param_rules(), limits, &overflowing, diags);
    // Advisory, beside the class rules and not one of them (issue #879).
    super::stage_hold::check_stage_zero_hold(blk, diags);
}

/// Judge the finite values of `blk`: their kinds, then the class rules `own` and the `limits` beside
/// them, then the values in `overflowing`, which it would run on in place of given ones. The last check
/// asks what the others found, so the order is part of the result.
fn judge_values(
    blk: &BlockInstance,
    own: &[ParamRule],
    limits: Option<&ParamLimits>,
    overflowing: &[UsedParameterValue],
    diags: &mut Findings,
) {
    // Every parameter the catalog types holds a value of its kind (issue #734). The class
    // rules below judge the kind of the parameters they name; this fills the rest.
    params_kinds::check_parameter_kinds(blk, own, diags);
    judge_rules(blk, own, limits, overflowing, diags);
    refuse_overflowing_used(blk, overflowing, diags);
}

/// Judge the class rules `own` and the limits beside them, so that one wrong value gives one
/// finding.
///
/// - A value that its type does not admit has one finding, and the other rules that read it wait
///   ([`params_kinds::repeats_a_kind_finding`]).
/// - The values that the model gives come first. A limit waits where a class rule or the kind of
///   the value already refuses a parameter that the limit names.
/// - A rule that compares a literal default waits in the same way: the value beside the default is
///   the one to correct, and one finding says so.
/// - So does a rule that divides by a parameter which is refused: its limits mean nothing.
/// - A value that the block works out waits where the value it is worked out from is refused: that
///   one is the value to correct.
/// - A value worked out from a parameter that is given twice is in doubt as that one is, and no error
///   is read from it.
/// - A worked-out value that is not finite is refused in every class, as the same value given by
///   the model is, and no rule reads it.
/// - So is a value in `overflowing`, which the block would run on in place of a given one, but later
///   ([`refuse_overflowing_used`]). The warning about that replacement would add nothing to an error.
fn judge_rules(
    blk: &BlockInstance,
    own: &[ParamRule],
    limits: Option<&ParamLimits>,
    overflowing: &[UsedParameterValue],
    diags: &mut Findings,
) {
    let worked_out: Vec<_> = derived_parameter_values(&blk.class_iri, &blk.params).collect();
    for value in &worked_out {
        if diags.is_in_doubt(value.operand) {
            diags.doubt([Arc::from(value.parameter)]);
        }
    }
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
        if !is_limit && params_kinds::repeats_a_kind_finding(blk, own, rule) {
            continue;
        }
        if matches!(rule, ParamRule::RealGreaterOrEqualScaledWarning { left, .. }
            if overflowing.iter().any(|used| used.parameter == left))
        {
            continue;
        }
        if !read.is_empty() {
            waiting.push((rule, is_limit, read));
        } else if judge_rule(blk, rule, is_limit, String::new(), &refused, diags) {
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
        if !read.iter().all(|value| usable.contains(value)) {
            continue;
        }
        let origins = read.iter().map(|value| origin(&block, value)).collect();
        if judge_rule(&block, rule, is_limit, origins, &refused, diags) {
            diags.also_about(read.iter().map(|value| Arc::from(value.operand)));
            refused.push(rule);
        }
    }
}

/// Refuse `blk` for the values in `overflowing`, those that it would run on in place of given ones and
/// that are not finite. The given values are finite here, so the one to correct is the one that the used
/// value is worked out from. Comes after every other error about the parameters of `blk`, and is silent
/// where that one has an error already, whatever check found it: one wrong value gives one finding.
fn refuse_overflowing_used(
    blk: &BlockInstance,
    overflowing: &[UsedParameterValue],
    diags: &mut Findings,
) {
    for used in overflowing {
        if !diags.has_error_about(used.operand) {
            let error = params_finite::non_finite_used(blk, used);
            diags.push_about([Arc::from(used.operand)], error);
        }
    }
}

/// Judge `rule` on `blk` and on the literal defaults that it compares, unless it waits for a rule
/// in `refused`, and say whether it raised an error. Each finding ends with `origins`, where the
/// values in `blk` that the model leaves out come from, and with the defaults compared.
fn judge_rule(
    blk: &BlockInstance,
    rule: ParamRule,
    is_limit: bool,
    mut origins: String,
    refused: &[ParamRule],
    diags: &mut Findings,
) -> bool {
    let mut defaults = compared_defaults(&blk.class_iri, rule, &blk.params).peekable();
    let is_given = |(name, _): &(Arc<str>, Value)| rule.names_parameter(name);
    // Defaults alone need no judging: those of a class agree with each other.
    let reads_a_default = defaults.peek().is_some() && blk.params.values.iter().any(is_given);
    if (is_limit || reads_a_default) && is_refused_already(blk, rule, refused)
        || divides_by_a_refused_parameter(rule, refused)
    {
        return false;
    }
    if !reads_a_default {
        return diags.judge(rule, |diags| check_noted(blk, rule, &origins, diags));
    }
    let mut block = blk.clone();
    for (name, value) in defaults {
        if let Some(number) = real_value(&value) {
            origins.push_str(&format!(
                "; `{name}` is left out, so it has its default of {}",
                number_text(number)
            ));
        }
        block.params.values.push((Arc::from(name), value));
    }
    diags.judge(rule, |diags| check_noted(&block, rule, &origins, diags))
}

/// Whether the kind of a value or one of the rules in `refused` already refuses a parameter of
/// `blk` that `rule` names.
fn is_refused_already(blk: &BlockInstance, rule: ParamRule, refused: &[ParamRule]) -> bool {
    blk.params.values.iter().any(|(name, value)| {
        rule.names_parameter(name)
            && (refused.iter().any(|other| other.names_parameter(name))
                || parameter_kind_fault(&blk.class_iri, name, value).is_some())
    })
}

/// Whether the limits of `rule` are divided by a parameter that one of the rules in `refused` names.
fn divides_by_a_refused_parameter(rule: ParamRule, refused: &[ParamRule]) -> bool {
    let ParamRule::RealTimesIntegerInclusiveRange { integer, .. } = rule else {
        return false;
    };
    refused.iter().any(|other| other.names_parameter(integer))
}

/// What `rule` says about `blk`, with `origins` at the end of each finding.
fn check_noted(blk: &BlockInstance, rule: ParamRule, origins: &str, diags: &mut Findings) {
    if origins.is_empty() {
        return check_rule(blk, rule, diags);
    }
    let mut found = Findings::default();
    check_rule(blk, rule, &mut found);
    for finding in found.iter() {
        diags.raise(|| {
            let mut noted = finding.clone().with_subject(block_subject_of(blk));
            noted.message.push_str(origins);
            noted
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
        Some((name, Value::Real(given))) => {
            text.push_str(&format!(" with `{name}` = {}", number_text(*given)))
        }
        Some((name, Value::Integer(given))) => text.push_str(&format!(" with `{name}` = {given}")),
        _ => {}
    }
    text
}

#[cfg(test)]
#[path = "block_params_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "one_finding_tests.rs"]
mod one_finding_tests;

#[cfg(test)]
#[path = "overflowing_used_tests.rs"]
mod overflowing_used_tests;

#[cfg(test)]
#[path = "stage_hysteresis_tests.rs"]
mod stage_hysteresis_tests;

#[cfg(test)]
#[path = "left_out_defaults_tests.rs"]
mod left_out_defaults_tests;

#[cfg(test)]
#[path = "given_twice_tests.rs"]
mod given_twice_tests;
