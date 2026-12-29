//! Every parameter of a registered class holds a value of the kind its catalog type admits
//! (issue #734).
//!
//! The block readers fall back to a default for an absent parameter, and used to for a present
//! one of another kind too, so a document that gave `Integers.Sources.Pulse.amplitude` a Real
//! loaded clean and ran on the default amplitude. This rule is table-driven: for every parameter a
//! registered class's catalog types ([`oce_blocks::parameter_value_type`], scalars and flattened
//! array elements alike), the bound value must be one [`oce_blocks::admits_parameter_value`]
//! admits, the predicate the compiled-schedule blob decoder applies too. A class added to the
//! registry is covered by the same table, with no rule to write.
//!
//! - A value of the wrong kind is [`DiagCode::ParameterKindMismatch`]: a Real (`2.0` included),
//!   Boolean or String on an Integer parameter, an Integer on a Boolean one, and on an enumeration
//!   parameter anything but a qualified member of that enumeration (an ordinal, a G36 integer
//!   constant, a string, another enumeration's member; the owner's ruling R2).
//! - An Integer above 2^53 in magnitude on a Real parameter is [`DiagCode::ParameterOutOfRange`],
//!   the code the CXF resolver refuses the same binding with.
//! - An enumeration value whose ordinal is outside its own class is reported by the
//!   enumeration-ordinal check beside this one, not here.
//!
//! A value that its type does not admit is reported once: [`repeats_a_kind_finding`] holds back every
//! other rule that reads it (issue #1346). A `Required` rule reports a present value of another kind
//! with the same finding, so a parameter it names is left to it. A single-parameter class rule
//! that types the parameter (a bound, an array element rule) refuses another scalar kind itself
//! and keeps its own finding; this rule then adds only what no class rule checks, an enumeration
//! value of another class and an Integer past 2^53 on a Real parameter. An `EnumMembers` rule
//! judges members only and leaves every other kind here. Every other parameter, the ones typed
//! by their default alone, is judged here, which is where the silent defaults were:
//! `Pulse.amplitude`, the threshold `t` of the comparators, the PID limits and the rest the
//! catalog-wide test lists. The subject is the block, as for every class-level parameter finding,
//! and the message names the parameter. A parameter the catalog does not type is outside the rule.

use crate::findings::Findings;
use oce_blocks::{ParamRule, ParameterKindFault, parameter_kind_fault, parameter_kind_is_ruled};
use oce_diag::quoted_identifier;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockInstance, Value};

use super::block_subject_of;

/// Report every parameter of `blk` whose value its catalog type does not admit and no class rule
/// already refuses, in parameter order. Total and panic-free.
pub(super) fn check_parameter_kinds(
    blk: &BlockInstance,
    rules: &[ParamRule],
    diags: &mut Findings,
) {
    for (name, value) in &blk.params.values {
        let Some(fault) = parameter_kind_fault(&blk.class_iri, name, value) else {
            continue;
        };
        let class = &blk.class_iri;
        let (code, message) = match fault {
            ParameterKindFault::WrongKind { .. }
                if is_left_to_a_rule(class, rules, name, value) =>
            {
                continue;
            }
            ParameterKindFault::WrongKind { declared, .. } => (
                DiagCode::ParameterKindMismatch,
                format!(
                    "parameter `{name}` on block `{class}` must have kind {declared:?}; got {}",
                    value_kind_name(value),
                    name = quoted_identifier(name.as_ref())
                ),
            ),
            ParameterKindFault::InexactInteger => (
                DiagCode::ParameterOutOfRange,
                format!(
                    "parameter `{name}` on block `{class}` binds the Integer {} to a Real \
                     parameter; an Integer above 2^53 in magnitude is not exact as a Real",
                    integer_text(value),
                    name = quoted_identifier(name.as_ref())
                ),
            ),
            // Only an enumeration value of the parameter's own class names no member, and the
            // enumeration-ordinal check beside this rule reports it.
            ParameterKindFault::UnknownMember { .. } => continue,
            // `oce-cli`'s `public_errors_and_reports` test holds that every fault is named above.
            // One that is not is refused in general terms, never passed over.
            _ => (
                DiagCode::ParameterKindMismatch,
                format!(
                    "parameter `{name}` on block `{class}` has a value that its type does not admit",
                    name = quoted_identifier(name.as_ref())
                ),
            ),
        };
        let error = Diagnostic::error(code, message).with_subject(block_subject_of(blk));
        diags.push_about([name.clone()], error);
    }
}

/// Whether one of the class rules `rules` reports the value of another kind that the parameter
/// `name` of `class` has, so that the kind rule says nothing.
fn is_left_to_a_rule(class: &str, rules: &[ParamRule], name: &str, value: &Value) -> bool {
    // A `Required` rule reports it with the kind rule's very finding, an enumeration value of
    // another class included. A single-parameter rule that judges the parameter's kind refuses any
    // other kind itself, except an enumeration value of another class.
    required_by_rule(rules, name)
        || !matches!(value, Value::Enum { .. }) && parameter_kind_is_ruled(class, name)
}

/// Whether `rule`, one of the class rules `rules`, waits because a scalar of `blk` that it reads has a
/// value that its type does not admit. That is one wrong value and has one finding, which the kind rule
/// or another class rule gives.
///
/// - About a value of the wrong kind, `rule` could only say again that the kind is wrong.
/// - About an Integer above 2^53 in magnitude on a Real parameter it could say more, because it can
///   read the number: -2^60 for a `period` is also not above 0. The one finding is that the Integer is
///   not exact as a Real. The limit is judged once the value is corrected.
///
/// The one rule that reports a value of the wrong kind is the `Required` rule about it, else the first rule about
/// that parameter alone, whatever the order of the rules. A rule about an array or a table is never
/// held back, because it judges more than the scalars it names.
pub(super) fn repeats_a_kind_finding(
    blk: &BlockInstance,
    rules: &[ParamRule],
    rule: ParamRule,
) -> bool {
    if !reads_scalars_alone(&rule) {
        return false;
    }
    blk.params.values.iter().any(|(name, value)| {
        if !rule.names_parameter(name) {
            return false;
        }
        let Some(fault) = parameter_kind_fault(&blk.class_iri, name, value) else {
            return false;
        };
        let by_a_rule = matches!(fault, ParameterKindFault::WrongKind { .. })
            && is_left_to_a_rule(&blk.class_iri, rules, name, value);
        !by_a_rule || reporting_rule(rules, name) != Some(&rule)
    })
}

/// The class rule that reports a value of the wrong kind of the scalar `name`.
fn reporting_rule<'a>(rules: &'a [ParamRule], name: &str) -> Option<&'a ParamRule> {
    let mut about = rules
        .iter()
        .filter(|rule| scalar_judged_alone(rule) == Some(name));
    let required = about
        .clone()
        .find(|rule| matches!(rule, ParamRule::Required { .. }));
    required.or_else(|| about.next())
}

/// The scalar that `rule` judges the kind of, if that one is all it reads.
fn scalar_judged_alone(rule: &ParamRule) -> Option<&'static str> {
    match *rule {
        ParamRule::Required { name, .. }
        | ParamRule::Boolean { name }
        | ParamRule::Real { name }
        | ParamRule::RealFinite { name }
        | ParamRule::RealGreaterThan { name, .. }
        | ParamRule::RealFiniteGreaterThan { name, .. }
        | ParamRule::RealGreaterOrEqual { name, .. }
        | ParamRule::RealLessOrEqualConstant { name, .. }
        | ParamRule::IntegerGreaterOrEqual { name, .. }
        | ParamRule::IntegerLessOrEqualConstant { name, .. } => Some(name),
        _ => None,
    }
}

/// Whether `rule` reads nothing but scalars, so that it has nothing of its own to say while one of them
/// waits to be corrected.
fn reads_scalars_alone(rule: &ParamRule) -> bool {
    scalar_judged_alone(rule).is_some()
        || matches!(
            rule,
            ParamRule::RealTimesIntegerInclusiveRange { .. }
                | ParamRule::RealQuotientGreaterOrEqual { .. }
                | ParamRule::IntegerProductLessOrEqualConstant { .. }
                | ParamRule::RealLessOrEqual { .. }
                | ParamRule::RealLessOrEqualWarning { .. }
                | ParamRule::RealGreaterOrEqualScaledWarning { .. }
                | ParamRule::RealEqualWarning { .. }
        )
}

/// Whether a `Required` rule names the parameter `name`: that rule refuses a present value of
/// another kind with the finding this rule would raise.
fn required_by_rule(rules: &[ParamRule], name: &str) -> bool {
    rules
        .iter()
        .any(|rule| matches!(rule, ParamRule::Required { name: required, .. } if *required == name))
}

/// The kind of a value as a parameter-kind finding names it.
fn value_kind_name(value: &Value) -> &'static str {
    match value {
        Value::Real(_) => "Real",
        Value::Integer(_) => "Integer",
        Value::Boolean(_) => "Boolean",
        Value::String(_) => "String",
        Value::Enum { .. } => "Enum",
    }
}

/// The decimal text of an Integer value (the only kind [`ParameterKindFault::InexactInteger`]
/// names).
fn integer_text(value: &Value) -> String {
    match value {
        Value::Integer(integer) => integer.to_string(),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
#[path = "params_kinds_tests.rs"]
mod tests;
