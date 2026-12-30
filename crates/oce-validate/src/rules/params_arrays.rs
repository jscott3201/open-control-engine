//! Validation of flattened CDL vector parameters, `base[len]`: `k[nin]` (`MultiSum`),
//! `extract[nout]` (the `ExtractSignal` blocks) and `msk[nin]` (the `VectorFilter` blocks).
//!
//! Each rule reads the block's elements of `base` in one pass over its parameters and judges
//! every element it finds against the resolved length `n`: the `len` parameter, or the class's
//! literal default when the block omits it (GitHub #626). An element whose index is 0 or past
//! `n` is refused as `parameter-out-of-range`, so a value the author wrote is never dropped
//! without a word, as the matrix and offset rules already refuse a cell outside their shape.
//! Inside the length, each present element is checked for its kind (and the selector rule for
//! its range) as before.
//!
//! Which names are elements: `<base>_<index>` with `index` in the one decimal spelling
//! `0|[1-9][0-9]*`. A signed index or one with a leading zero is the spelling check's
//! (`non-canonical-element-name`, `params_element_names`), so it is not judged here a second
//! time. An index too large for `usize` is past every length. A suffix that is not a decimal
//! index at all (`k_x`, `k_`, `k_1_2` on a vector) names no element of this vector; a parameter
//! name the class does not declare is GitHub #467's other half, not this check.
//!
//! A length that is given twice is in doubt ([`Findings::doubt`]), so no element is refused as past
//! it. The elements from index 1 to [`MAX_RESOLVED_PORT_WIDTH`] are then judged for their kind.
//!
//! Cost: one pass over the block's parameters per rule, then one ordered lookup per index the
//! rule judges, with no string built per index. The pass replaced a lookup that scanned every
//! parameter for each index up to `n`, quadratic in a block's parameters at the 2^20 width.

use std::collections::BTreeMap;

use crate::findings::Findings;
use oce_blocks::{DefaultLiteral, DefaultSource, MAX_RESOLVED_PORT_WIDTH};
use oce_diag::identifier_excerpt;
use oce_model::{BlockInstance, Value};

use super::params_absent::{Absent, absent_in};
use super::params_element_names::is_canonical_index;
use super::params_flattened::{
    boolean_value, find_param, integer_param_or_default, integer_value, push_range_error_about,
    push_sure_error, real_value,
};

pub(super) struct IntegerArrayRangeRule {
    pub(super) base: &'static str,
    pub(super) len: &'static str,
    pub(super) len_default: i64,
    pub(super) min: i64,
    pub(super) max: &'static str,
    pub(super) max_default: i64,
    pub(super) default_to_index: bool,
}

/// The present elements of one vector inside its resolved length, by index: the element's name
/// and value.
type Elements<'a> = BTreeMap<usize, (&'a str, &'a Value)>;

/// The resolved length of a vector whose length parameter is `len`: the block's value, else the
/// class's literal Integer default. `None` when the value is not a non-negative Integer, or the
/// default is required or derived: another rule refuses the length parameter itself, and no
/// element can be judged against an unknown length. Every index from 1 on is inside a length in
/// doubt.
fn resolved_length(blk: &BlockInstance, diags: &Findings, len: &str) -> Option<usize> {
    if diags.is_in_doubt(len) {
        return Some(usize::MAX);
    }
    let value = match find_param(&blk.params, len) {
        Some(value) => integer_value(value)?,
        None => class_default_integer(&blk.class_iri, len)?,
    };
    usize::try_from(value).ok()
}

/// The class's literal Integer default for parameter `name`, if it has one.
fn class_default_integer(class_iri: &str, name: &str) -> Option<i64> {
    oce_blocks::class_parameters(class_iri)?
        .iter()
        .find(|parameter| parameter.name == name)
        .and_then(|parameter| match parameter.default {
            DefaultSource::Literal(DefaultLiteral::Integer(value)) => Some(value),
            _ => None,
        })
}

/// One pass over `blk`'s parameters for the elements of `base`: refuse each element whose index
/// is 0 or past `n` (an index too large for `usize` included), unless the length `len` is in doubt,
/// and return the rest by index, the first of a repeated name kept (a repeat is refused as
/// `duplicate-parameter` on its own).
/// Every name shown here or from the returned map is a catalog base, `_`, and canonical
/// ASCII digits. Its identifier excerpt needs no escaping and borrows a fitting name.
fn elements<'a>(
    blk: &'a BlockInstance,
    diags: &mut Findings,
    base: &str,
    len: &str,
    n: usize,
) -> Elements<'a> {
    let mut present = Elements::new();
    for (name, value) in &blk.params.values {
        let Some(index) = name
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix('_'))
        else {
            continue;
        };
        if !is_canonical_index(index) {
            continue;
        }
        match index.parse::<usize>() {
            Ok(idx) if (1..=n).contains(&idx) => {
                present.entry(idx).or_insert((name.as_ref(), value));
            }
            _ if diags.is_in_doubt(len) => {}
            // The index is in the name, so this is true of both values of a repeated element.
            _ => push_sure_error(
                blk,
                diags,
                format!(
                    "parameter `{name}` on block `{}` is outside resolved array length {n}",
                    blk.class_iri,
                    name = identifier_excerpt(name)
                ),
            ),
        }
    }
    present
}

/// The present elements a rule checks for their kind: inside the length and the port-width
/// bound, in index order.
fn judged<'e, 'a>(
    present: &'e Elements<'a>,
    n: usize,
) -> impl Iterator<Item = &'e (&'a str, &'a Value)> {
    present
        .range(1..=n.min(MAX_RESOLVED_PORT_WIDTH))
        .map(|(_, element)| element)
}

pub(super) fn check_integer_array_elements(
    blk: &BlockInstance,
    diags: &mut Findings,
    base: &str,
    len: &str,
) {
    let Some(n) = resolved_length(blk, diags, len) else {
        return;
    };
    let present = elements(blk, diags, base, len, n);
    for (name, value) in judged(&present, n) {
        if integer_value(value).is_none() {
            push_range_error_about(
                blk,
                diags,
                [(*name).into()],
                format!(
                    "parameter `{name}` on block `{}` must be an integer array element",
                    blk.class_iri,
                    name = identifier_excerpt(name)
                ),
            );
        }
    }
}

pub(super) fn check_integer_array_elements_in_range(
    blk: &BlockInstance,
    diags: &mut Findings,
    rule: IntegerArrayRangeRule,
) {
    // Every number is inside a limit in doubt, and every index from 1 on inside a length in
    // doubt.
    let sure = |name, default| {
        if diags.is_in_doubt(name) {
            return Some(i64::MAX);
        }
        integer_param_or_default(&blk.params, name, default)
    };
    let (Some(n), Some(upper)) = (
        sure(rule.len, rule.len_default),
        sure(rule.max, rule.max_default),
    ) else {
        return;
    };
    let Ok(n) = usize::try_from(n) else {
        return;
    };
    let present = elements(blk, diags, rule.base, rule.len, n);
    let judged_len = n.min(MAX_RESOLVED_PORT_WIDTH);
    for &(name, value) in present.range(1..=judged_len).map(|(_, element)| element) {
        let Some(member) = integer_value(value) else {
            push_range_error_about(
                blk,
                diags,
                [(*name).into()],
                format!(
                    "parameter `{name}` on block `{}` must be an integer array element",
                    blk.class_iri,
                    name = identifier_excerpt(name)
                ),
            );
            continue;
        };
        if member < rule.min || member > upper {
            push_range_error_about(
                blk,
                diags,
                [name.into(), rule.max.into()],
                format!(
                    "parameter `{name}` on block `{}` must be in range {}..={upper}; got {member}",
                    blk.class_iri,
                    rule.min,
                    name = identifier_excerpt(name)
                ),
            );
        }
    }
    // Which elements are left out, and which of their defaults are too large, rests on both.
    if rule.default_to_index
        && ![rule.len, rule.max]
            .iter()
            .any(|name| diags.is_in_doubt(name))
    {
        check_defaulted_selectors(blk, diags, &rule, upper, &present, judged_len);
    }
}

/// The omitted elements of a `default_to_index` vector whose default, their own index, is
/// outside `rule.min..=upper`: one finding for all of them, found from the elements present
/// (issue #726). One such element keeps the message a present one gets; two or more are counted
/// and the first four named, in index order.
fn check_defaulted_selectors(
    blk: &BlockInstance,
    diags: &mut Findings,
    rule: &IntegerArrayRangeRule,
    upper: i64,
    present: &Elements<'_>,
    judged_len: usize,
) {
    // The indexes whose default is in range, `low_in..=high_in`, as `i128` so no bound wraps.
    let low_in = i128::from(rule.min).max(1);
    let high_in = i128::from(upper).min(judged_len as i128);
    let absent_between = |low: i128, high: i128| -> Absent {
        // Both ends lie in `1..=judged_len + 1` here, so they fit a `usize`.
        let (Ok(low), Ok(high)) = (usize::try_from(low), usize::try_from(high)) else {
            return Absent::default();
        };
        if low > high {
            return Absent::default();
        }
        absent_in(present.range(low..=high).map(|(&idx, _)| idx), low, high)
    };
    let defaulted = if low_in > high_in {
        absent_between(1, judged_len as i128)
    } else {
        absent_between(1, low_in - 1).then(absent_between(high_in + 1, judged_len as i128))
    };
    let base = rule.base;
    match (defaulted.count, defaulted.first.as_slice()) {
        (0, _) => {}
        (1, &[idx]) => push_sure_error(
            blk,
            diags,
            format!(
                "parameter `{base}_{idx}` on block `{}` must be in range {}..={upper}; got {idx}",
                blk.class_iri, rule.min
            ),
        ),
        (count, _) => push_sure_error(
            blk,
            diags,
            format!(
                "parameter `{base}` on block `{}` omits {count} elements whose default, the \
                 element's index, is outside range {}..={upper}: {}",
                blk.class_iri,
                rule.min,
                defaulted.named(|idx| format!("{base}_{idx}"))
            ),
        ),
    }
}

pub(super) fn check_real_array_elements(
    blk: &BlockInstance,
    diags: &mut Findings,
    base: &str,
    len: &str,
) {
    let Some(n) = resolved_length(blk, diags, len) else {
        return;
    };
    let present = elements(blk, diags, base, len, n);
    for (name, value) in judged(&present, n) {
        if real_value(value).is_none() {
            push_range_error_about(
                blk,
                diags,
                [(*name).into()],
                format!(
                    "parameter `{name}` on block `{}` must be a numeric real array element",
                    blk.class_iri,
                    name = identifier_excerpt(name)
                ),
            );
        }
    }
}

pub(super) fn check_boolean_array_elements(
    blk: &BlockInstance,
    diags: &mut Findings,
    base: &str,
    len: &str,
) {
    let Some(n) = resolved_length(blk, diags, len) else {
        return;
    };
    let present = elements(blk, diags, base, len, n);
    for (name, value) in judged(&present, n) {
        if boolean_value(value).is_none() {
            push_range_error_about(
                blk,
                diags,
                [(*name).into()],
                format!(
                    "parameter `{name}` on block `{}` must be a Boolean array element",
                    blk.class_iri,
                    name = identifier_excerpt(name)
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "params_arrays_tests.rs"]
mod tests;
