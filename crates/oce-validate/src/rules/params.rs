//! What each class rule says about a block, one rule at a time. [`super::block_params`] decides
//! which rules and which values.

use std::cmp::Ordering;

use crate::findings::Findings;
use oce_blocks::{ParamRule, ParameterKindFault, parameter_kind_fault, used_parameter_values};
use oce_diag::{DiagCode, Diagnostic, ReplacedValue};
use oce_model::{BlockInstance, Value, ValueType};

use super::number_text::number_text;
use super::params_flattened::{
    boolean_value, find_param, integer_value, push_range_error, real_value,
};
use super::{block_subject_of, params_arrays, params_flattened, params_quotient};

/// Judge one class rule on the values `blk` binds. A rule about a parameter that is not bound
/// raises nothing, except [`ParamRule::Required`] and the rules that need a whole table.
pub(super) fn check_rule(blk: &BlockInstance, rule: ParamRule, diags: &mut Findings) {
    match rule {
        ParamRule::Required { name, .. } if find_param(&blk.params, name).is_none() => {
            diags.push(
                Diagnostic::error(
                    DiagCode::MissingRequiredParameter,
                    format!(
                        "block `{}` is missing required parameter `{name}`",
                        blk.class_iri
                    ),
                )
                .with_subject(block_subject_of(blk)),
            );
        }
        ParamRule::Required { name, kind } => {
            let value = find_param(&blk.params, name).expect("presence checked by preceding arm");
            if !required_kind_matches(value, kind) {
                diags.push(
                    Diagnostic::error(
                        DiagCode::ParameterKindMismatch,
                        format!(
                            "parameter `{name}` on block `{}` must have kind {kind:?}; got {}",
                            blk.class_iri,
                            value_kind_name(value)
                        ),
                    )
                    .with_subject(block_subject_of(blk)),
                );
            }
        }
        ParamRule::Structural { .. } => {}
        ParamRule::StructuralArrayElements { .. } => {}
        ParamRule::Boolean { name } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            if boolean_value(value).is_none() {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be Boolean",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::Real { name } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            if real_value(value).is_none() {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::RealFinite { name } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric and finite",
                        blk.class_iri
                    ),
                );
                return;
            };
            if !v.is_finite() {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be finite; got {}",
                        blk.class_iri,
                        number_text(v)
                    ),
                );
            }
        }
        ParamRule::RealGreaterThan { name, min } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric and > {}",
                        blk.class_iri,
                        number_text(min)
                    ),
                );
                return;
            };
            if !real_greater_than(v, min) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be > {}; got {}",
                        blk.class_iri,
                        number_text(min),
                        number_text(v)
                    ),
                );
            }
        }
        ParamRule::RealFiniteGreaterThan { name, min } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric, finite, and > {}",
                        blk.class_iri,
                        number_text(min)
                    ),
                );
                return;
            };
            if !v.is_finite() || !real_greater_than(v, min) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be finite and > {}; got {}",
                        blk.class_iri,
                        number_text(min),
                        number_text(v)
                    ),
                );
            }
        }
        ParamRule::IntegerGreaterOrEqual { name, min } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = integer_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be an integer and >= {min}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if v < min {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be >= {min}; got {v}",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::IntegerLessOrEqualConstant { name, max } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = integer_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be an integer and <= {max}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if v > max {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be <= {max}; got {v}",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::IntegerArrayElements { base, len } => {
            params_arrays::check_integer_array_elements(blk, diags, base, len);
        }
        ParamRule::IntegerArrayElementsInRange {
            base,
            len,
            len_default,
            min,
            max,
            max_default,
            default_to_index,
        } => {
            params_arrays::check_integer_array_elements_in_range(
                blk,
                diags,
                params_arrays::IntegerArrayRangeRule {
                    base,
                    len,
                    len_default,
                    min,
                    max,
                    max_default,
                    default_to_index,
                },
            );
        }
        ParamRule::RealArrayElements { base, len } => {
            params_arrays::check_real_array_elements(blk, diags, base, len);
        }
        ParamRule::RealMatrixElements { base, .. } => {
            params_flattened::check_real_matrix_elements(blk, diags, base);
        }
        ParamRule::TimeTableMatrix {
            base,
            values,
            time_scale,
            period,
            extrapolation,
        } => {
            params_flattened::check_time_table_matrix(
                blk,
                diags,
                params_flattened::TimeTableRule {
                    base,
                    values,
                    time_scale,
                    period,
                    extrapolation,
                },
            );
        }
        ParamRule::TimeTableOffset { base, table } => {
            params_flattened::check_time_table_offset(blk, diags, base, table);
        }
        ParamRule::BooleanArrayElements { base, len } => {
            params_arrays::check_boolean_array_elements(blk, diags, base, len);
        }
        ParamRule::BooleanArrayTrueCountEquals {
            base,
            len,
            count,
            default,
        } => {
            params_flattened::check_boolean_array_true_count_equals(
                blk, diags, base, len, count, default,
            );
        }
        ParamRule::EnumMembers { name, members } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            // An ordinal, a string or another enumeration's member is the kind rule's finding.
            if let Some(ParameterKindFault::WrongKind { .. }) =
                parameter_kind_fault(&blk.class_iri, name, value)
            {
                return;
            }
            if !enum_member_value(value, members) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be one of {} source enum members",
                        blk.class_iri,
                        members.len()
                    ),
                );
            }
        }
        ParamRule::RealGreaterOrEqual { name, min } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric and >= {}",
                        blk.class_iri,
                        number_text(min)
                    ),
                );
                return;
            };
            if !real_greater_or_equal(v, min) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be >= {}; got {}",
                        blk.class_iri,
                        number_text(min),
                        number_text(v)
                    ),
                );
            }
        }
        ParamRule::RealLessOrEqualConstant { name, max } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric and <= {}",
                        blk.class_iri,
                        number_text(max)
                    ),
                );
                return;
            };
            if !real_less_or_equal(v, max) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be <= {}; got {}",
                        blk.class_iri,
                        number_text(max),
                        number_text(v)
                    ),
                );
            }
        }
        ParamRule::RealTimesIntegerInclusiveRange {
            real,
            integer,
            min,
            max,
        } => {
            let (Some(real_raw), Some(integer_raw)) = (
                find_param(&blk.params, real),
                find_param(&blk.params, integer),
            ) else {
                return;
            };
            let (Some(real_param), Some(integer_param)) =
                (real_value(real_raw), integer_value(integer_raw))
            else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{real}` and `{integer}` on block `{}` must be numeric \
                         and integer, respectively",
                        blk.class_iri
                    ),
                );
                return;
            };
            // Divided as `Stage.mo` writes its limits. The product of the two parameters rounds
            // differently, and lets the double next to a limit pass for some values (issue #1346).
            let divisor = integer_param as f64;
            let (least, most) = (min / divisor, max / divisor);
            if !real_greater_or_equal(real_param, least) || !real_less_or_equal(real_param, most) {
                let [min, max, least, most, given] =
                    [min, max, least, most, real_param].map(number_text);
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{real}` on block `{}` must satisfy {min}/{integer} <= {real} \
                         <= {max}/{integer}, which is {least} <= {real} <= {most}; got {given}",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::RealQuotientGreaterOrEqual {
            dividend,
            divisor,
            min,
            mode,
            members,
        } => params_quotient::check_quotient(
            blk,
            diags,
            &params_quotient::QuotientRule {
                dividend,
                divisor,
                min,
                mode,
                members,
            },
        ),
        ParamRule::IntegerProductLessOrEqualConstant { left, right, max } => {
            let (Some(left_raw), Some(right_raw)) = (
                find_param(&blk.params, left),
                find_param(&blk.params, right),
            ) else {
                return;
            };
            let (Some(left_value), Some(right_value)) =
                (integer_value(left_raw), integer_value(right_raw))
            else {
                return;
            };
            let Some(product) = left_value.checked_mul(right_value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{left}` and `{right}` on block `{}` overflow their product",
                        blk.class_iri
                    ),
                );
                return;
            };
            if product > max {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{left}` and `{right}` on block `{}` must satisfy \
                         {left}*{right} <= {max}; got {product}",
                        blk.class_iri
                    ),
                );
            }
        }
        ParamRule::RealLessOrEqual { lower, upper } => {
            let (Some(lo), Some(hi)) = (
                find_param(&blk.params, lower).map(real_value),
                find_param(&blk.params, upper).map(real_value),
            ) else {
                return;
            };
            match (lo, hi) {
                (Some(lo), Some(hi)) if real_less_or_equal(lo, hi) => {}
                (Some(lo), Some(hi)) => push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{lower}` and `{upper}` on block `{}` must satisfy \
                         {lower} <= {upper}; got {} > {}",
                        blk.class_iri,
                        number_text(lo),
                        number_text(hi)
                    ),
                ),
                _ => push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{lower}` and `{upper}` on block `{}` must both be numeric",
                        blk.class_iri
                    ),
                ),
            }
        }
        ParamRule::RealLessOrEqualWarning { lower, upper } => {
            let (Some(lo), Some(hi)) = (
                find_param(&blk.params, lower).map(real_value),
                find_param(&blk.params, upper).map(real_value),
            ) else {
                return;
            };
            match (lo, hi) {
                (Some(lo), Some(hi)) if real_less_or_equal(lo, hi) => {}
                (Some(lo), Some(hi)) => diags.push(
                    Diagnostic::warning(
                        DiagCode::ParameterOutOfRange,
                        format!(
                            "parameters `{lower}` and `{upper}` on block `{}` should satisfy \
                             {lower} <= {upper}; got {} > {}",
                            blk.class_iri,
                            number_text(lo),
                            number_text(hi)
                        ),
                    )
                    .with_subject(block_subject_of(blk)),
                ),
                _ => push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{lower}` and `{upper}` on block `{}` must both be numeric",
                        blk.class_iri
                    ),
                ),
            }
        }
        ParamRule::RealGreaterOrEqualScaledWarning {
            left,
            right,
            factor,
        } => {
            let (Some(left_value), Some(right_value)) = (
                find_param(&blk.params, left).map(real_value),
                find_param(&blk.params, right).map(real_value),
            ) else {
                return;
            };
            match (left_value, right_value) {
                (Some(left_value), Some(right_value))
                    if real_greater_or_equal(left_value, right_value * factor) => {}
                (Some(left_value), Some(right_value)) => {
                    let mut finding = Diagnostic::warning(
                        DiagCode::ParameterOutOfRange,
                        format!(
                            "parameters `{left}` and `{right}` on block `{}` should satisfy \
                             {left} >= {}*{right}; got {} < {}",
                            blk.class_iri,
                            number_text(factor),
                            number_text(left_value),
                            number_text(right_value * factor)
                        ),
                    )
                    .with_subject(block_subject_of(blk));
                    let used = used_parameter_values(&blk.class_iri, &blk.params);
                    let mut used = used.filter(|used| used.parameter == left);
                    if let Some(used) = used.next().map(|used| used.value) {
                        finding.message.push_str(&format!(
                            "; the block would run on `{left}` = {} instead",
                            number_text(used)
                        ));
                        finding = finding.with_replaced(ReplacedValue::new(left_value, used));
                    }
                    diags.push(finding);
                }
                _ => push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameters `{left}` and `{right}` on block `{}` must both be numeric",
                        blk.class_iri
                    ),
                ),
            }
        }
        ParamRule::RealEqualWarning { left, right } => {
            let (Some(left_value), Some(right_value)) = (
                find_param(&blk.params, left).and_then(real_value),
                find_param(&blk.params, right).and_then(real_value),
            ) else {
                return;
            };
            if real_equal(left_value, right_value) {
                diags.push(
                    Diagnostic::warning(
                        DiagCode::ParameterOutOfRange,
                        format!(
                            "parameters `{left}` and `{right}` on block `{}` are equal; the \
                             interval they bound collapses to a single value",
                            blk.class_iri
                        ),
                    )
                    .with_subject(block_subject_of(blk)),
                );
            }
        }
        _ => {}
    }
}

fn required_kind_matches(value: &Value, kind: ValueType) -> bool {
    match (kind, value) {
        (ValueType::Real, Value::Real(_) | Value::Integer(_))
        | (ValueType::Integer, Value::Integer(_))
        | (ValueType::Boolean, Value::Boolean(_))
        | (ValueType::String, Value::String(_)) => true,
        // A qualified member of the enumeration only: no ordinal or string stand-in (R2, #734).
        (ValueType::Enum(class), Value::Enum { class: actual, .. }) => class == *actual,
        _ => false,
    }
}

fn value_kind_name(value: &Value) -> &'static str {
    match value {
        Value::Real(_) => "Real",
        Value::Integer(_) => "Integer",
        Value::Boolean(_) => "Boolean",
        Value::String(_) => "String",
        Value::Enum { .. } => "Enum",
    }
}

fn enum_member_value(value: &Value, members: &[&str]) -> bool {
    match value {
        Value::Enum { ordinal, .. } => {
            usize::try_from(*ordinal).is_ok_and(|ordinal| (1..=members.len()).contains(&ordinal))
        }
        _ => false,
    }
}

fn real_greater_than(value: f64, min: f64) -> bool {
    matches!(value.partial_cmp(&min), Some(Ordering::Greater))
}

fn real_greater_or_equal(value: f64, min: f64) -> bool {
    matches!(
        value.partial_cmp(&min),
        Some(Ordering::Greater | Ordering::Equal)
    )
}

fn real_less_or_equal(lower: f64, upper: f64) -> bool {
    matches!(
        lower.partial_cmp(&upper),
        Some(Ordering::Less | Ordering::Equal)
    )
}

fn real_equal(left: f64, right: f64) -> bool {
    matches!(left.partial_cmp(&right), Some(Ordering::Equal))
}
