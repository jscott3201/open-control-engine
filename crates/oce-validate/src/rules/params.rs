//! Class-level block-parameter validation.

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::findings::Findings;
use oce_blocks::{
    ParamRule, ParameterKindFault, derived_default_fault, lookup, parameter_kind_fault,
};
use oce_diag::quoted_identifier;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockInstance, ModelGraph, ParamTable, Value, ValueType, enum_descriptor};

use super::{block_subject_of, params_arrays, params_flattened, params_kinds};

/// Check raw resolved block parameters against the registry-published class rules.
///
/// Unknown classes are skipped here for parity with `check_port_types`: `oce-api` owns the typed
/// load error for unresolved block implementations.
pub(crate) fn check_block_params(model: &ModelGraph, diags: &mut Findings) {
    for blk in &model.blocks {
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
            continue;
        };
        // A name the class does not declare is read by no block (issue #748), whatever its value.
        super::params_declared::check_declared_parameter_names(blk, entry.param_rules(), diags);
        for (name, value) in &blk.params.values {
            if let Value::Enum { class, ordinal } = value
                && enum_descriptor(*class).is_none_or(|descriptor| {
                    *ordinal == 0 || *ordinal as usize > descriptor.members.len()
                })
            {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "enum parameter `{name}` on block `{}` is outside its canonical descriptor",
                        quoted_identifier(&blk.class_iri),
                        name = quoted_identifier(name.as_ref())
                    ),
                );
            }
        }
        // Every class rule presumes finite Real operands. A block already refused for a
        // non-finite parameter reports only that cause: its range/ordering, required-parameter,
        // kind and array-shape rules all wait until the value is fixed (the load fails anyway).
        if has_non_finite {
            continue;
        }
        // Every parameter the catalog types holds a value of its kind (issue #734). The class
        // rules below judge the kind of the parameters they name; this fills the rest.
        params_kinds::check_parameter_kinds(blk, entry.param_rules(), diags);
        for rule in entry.param_rules() {
            check_rule(blk, *rule, diags);
        }
        // What the class rules do not see: a parameter left out whose computed default is
        // outside its limit (issue #1338).
        check_derived_default(blk, diags);
        // Advisory, beside the class rules and not one of them (issue #879).
        super::stage_hold::check_stage_zero_hold(blk, diags);
    }
}

fn check_rule(blk: &BlockInstance, rule: ParamRule, diags: &mut Findings) {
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
                        "parameter `{name}` on block `{}` must be finite; got {v}",
                        blk.class_iri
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
                        "parameter `{name}` on block `{}` must be numeric and > {min}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if !real_greater_than(v, min) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be > {min}; got {v}",
                        blk.class_iri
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
                        "parameter `{name}` on block `{}` must be numeric, finite, and > {min}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if !v.is_finite() || !real_greater_than(v, min) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be finite and > {min}; got {v}",
                        blk.class_iri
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
                        "parameter `{name}` on block `{}` must be numeric and >= {min}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if !real_greater_or_equal(v, min) {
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
        ParamRule::RealLessOrEqualConstant { name, max } => {
            let Some(value) = find_param(&blk.params, name) else {
                return;
            };
            let Some(v) = real_value(value) else {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{name}` on block `{}` must be numeric and <= {max}",
                        blk.class_iri
                    ),
                );
                return;
            };
            if !real_less_or_equal(v, max) {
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
            let scaled = real_param * integer_param as f64;
            if !real_greater_or_equal(scaled, min) || !real_less_or_equal(scaled, max) {
                push_range_error(
                    blk,
                    diags,
                    format!(
                        "parameter `{real}` on block `{}` must satisfy {min} <= \
                         {real}*{integer} <= {max}; got {scaled}",
                        blk.class_iri
                    ),
                );
            }
        }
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
                         {lower} <= {upper}; got {lo} > {hi}",
                        blk.class_iri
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
                             {lower} <= {upper}; got {lo} > {hi}",
                            blk.class_iri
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
                (Some(left_value), Some(right_value)) => diags.push(
                    Diagnostic::warning(
                        DiagCode::ParameterOutOfRange,
                        format!(
                            "parameters `{left}` and `{right}` on block `{}` should satisfy \
                             {left} >= {factor}*{right}; got {left_value} < {}",
                            blk.class_iri,
                            right_value * factor
                        ),
                    )
                    .with_subject(block_subject_of(blk)),
                ),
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

/// Refuse a parameter that `blk` leaves out and whose default, computed from the ones it gives, is
/// outside the class's limit ([`derived_default_fault`]): the value the block would run with.
fn check_derived_default(blk: &BlockInstance, diags: &mut Findings) {
    let given = |name: &str| {
        let value = find_param(&blk.params, name)?;
        // A value of another kind is given all the same, and is the class rules' finding.
        Some(real_value(value).unwrap_or(f64::NAN))
    };
    if let Some(fault) = derived_default_fault(&blk.class_iri, given) {
        push_range_error(
            blk,
            diags,
            format!(
                "parameter `{}` on block `{}` is left out and takes its default `{}`, which must \
                 be finite and >= {}; got {}",
                fault.name, blk.class_iri, fault.formula, fault.min, fault.value
            ),
        );
    }
}

fn find_param<'a>(params: &'a ParamTable, name: &str) -> Option<&'a Value> {
    params
        .values
        .iter()
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, v)| v)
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

fn real_value(value: &Value) -> Option<f64> {
    match value {
        Value::Real(v) => Some(*v),
        Value::Integer(v) => Some(*v as f64),
        _ => None,
    }
}

fn integer_value(value: &Value) -> Option<i64> {
    match value {
        Value::Integer(v) => Some(*v),
        _ => None,
    }
}

fn boolean_value(value: &Value) -> Option<bool> {
    match value {
        Value::Boolean(v) => Some(*v),
        _ => None,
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

fn push_range_error(blk: &BlockInstance, diags: &mut Findings, message: String) {
    diags.push(
        Diagnostic::error(DiagCode::ParameterOutOfRange, message)
            .with_subject(block_subject_of(blk)),
    );
}
