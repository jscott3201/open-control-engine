//! The rule about the quotient of two parameters, in the modes of a block that form it (issue #1401).

use crate::findings::Findings;
use oce_model::{BlockInstance, Value, enum_descriptor};

use super::number_text::number_text;
use super::params_flattened::{find_param, push_range_error, real_value};

/// The fields of [`oce_blocks::ParamRule::RealQuotientGreaterOrEqual`].
pub(super) struct QuotientRule {
    pub(super) dividend: &'static str,
    pub(super) divisor: &'static str,
    pub(super) min: f64,
    pub(super) mode: &'static str,
    pub(super) members: &'static [&'static str],
}

/// Refuse `blk` if its mode is one of `rule.members` and `dividend / divisor`, one division in `f64`,
/// is below `rule.min`. The finding names both values and the quotient, and the modes in which the
/// block does not form it.
///
/// Says nothing where one of the three is not bound or is of another kind: a value of another kind
/// is a finding of the kind rule, and the literal default of an operand is bound by the caller.
pub(super) fn check_quotient(blk: &BlockInstance, diags: &mut Findings, rule: &QuotientRule) {
    let QuotientRule {
        dividend,
        divisor,
        min,
        mode,
        members,
    } = *rule;
    let Some(Value::Enum { class, ordinal }) = find_param(&blk.params, mode) else {
        return;
    };
    let Some(descriptor) = enum_descriptor(*class) else {
        return;
    };
    let ordinal = usize::try_from(*ordinal).unwrap_or(0);
    let chosen = ordinal
        .checked_sub(1)
        .and_then(|index| descriptor.members.get(index));
    if !chosen.is_some_and(|member| members.contains(member)) {
        return;
    }
    let operand = |name| find_param(&blk.params, name).and_then(real_value);
    let (Some(above), Some(below)) = (operand(dividend), operand(divisor)) else {
        return;
    };
    let quotient = above / below;
    if quotient >= min {
        return;
    }
    let without: Vec<&str> = descriptor
        .members
        .iter()
        .filter(|member| !members.contains(member))
        .copied()
        .collect();
    push_range_error(
        blk,
        diags,
        format!(
            "parameters `{dividend}` and `{divisor}` on block `{}` must satisfy \
             {dividend}/{divisor} >= {} where `{mode}` is {}; got {}/{} = \
             {}; choose {} if no derivative is wanted",
            blk.class_iri,
            number_text(min),
            members.join(" or "),
            number_text(above),
            number_text(below),
            number_text(quotient),
            without.join(" or "),
        ),
    );
}

#[cfg(test)]
#[path = "params_quotient_tests.rs"]
mod tests;
