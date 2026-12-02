//! The parameter tables the emitted-output-kind test (`emitted_output_kinds`) builds each class at,
//! and the pinned list of declared parameters none of them varies.
//!
//! A class is built from the empty table (its defaults) and at every point of the
//! mixed-feedthrough grid (`mixed_feedthrough_grid`: every structural width over `0..=3`, every
//! Boolean, every enumeration member, every structural selector vector and mask). On each of those
//! points it is built again:
//!
//! - with each shape a matrix rule lets the table set ([`MATRIX_SHAPES`] for `RealMatrixElements`;
//!   [`TABLE_SHAPES`] for `TimeTableMatrix`, with the period and offsets the same rules name, and
//!   one shape again at [`TABLE_TIME_SCALE`]);
//! - with the members of each non-structural Real or Integer array whose length the point sets
//!   ([`MEMBER_GAINS`]);
//! - with each scalar probe of one declared parameter that is not a grid axis: the grid's probes
//!   and the parameter's own inclusive bounds for a Real or Integer (and, for the Real of a
//!   product rule, each bound of the product over each positive probe of its Integer), both
//!   Booleans, an empty and a non-empty String;
//! - with each pair probe of the two parameters a two-parameter rule reads (every combination of
//!   their single probes).
//!
//! A probe is kept only if `admits` (`emitted_output_probe_filter`) finds no rule of the class
//! that refuses it, judged as far as the rule reads only probed parameters; one that a rule cannot
//! judge alone (an array length, a table's scale, half of a pair) is dropped. A declared
//! parameter is varied when some table binds it, to a value off its default when that default is
//! a Real, Integer, Boolean or String literal, and to two distinct members when it is an
//! enumeration member. One that is not is listed in [`UNVARIED`], reviewed by hand: a change that
//! stops varying a parameter, or a class added with a parameter nothing varies, fails
//! `every_declared_parameter_but_the_pinned_ones_is_varied` until the list is reviewed.

use std::collections::BTreeSet;

use super::common::*;
use super::emitted_output_probe_filter::{admits, as_real};
use super::mixed_feedthrough_grid::{Axis, INTEGER_PROBES, Point, REAL_PROBES, axes, grid};
use crate::{
    DefaultLiteral, DefaultSource, ParamNameTemplate, ParamRule, RegistryEntry, TimeTableValues,
    registry,
};
use oce_model::ValueType;

/// `(rows, columns)` of each matrix a `RealMatrixElements` rule lets a table set: a scalar gain, a
/// rectangle, a column and a row.
const MATRIX_SHAPES: [(usize, usize); 4] = [(1, 1), (2, 3), (3, 1), (1, 4)];

/// Each `TimeTable` matrix: its time stamps (a repeated stamp is a jump) and value-column count.
const TABLE_SHAPES: [(&[f64], usize); 3] = [
    (&[0.0, 5.0], 1),
    (&[0.0, 5.0, 10.0], 2),
    (&[0.0, 5.0, 5.0, 15.0], 3),
];

/// The period of a periodic step table, after its last stamp.
const TABLE_PERIOD: f64 = 30.0;

/// The time scale the last table shape is built at again: below one, so its last scaled stamp
/// stays before [`TABLE_PERIOD`].
const TABLE_TIME_SCALE: f64 = 0.5;

/// Array members, cycled: gains of both signs, zero and a large one. An Integer array takes them
/// truncated.
const MEMBER_GAINS: [f64; 4] = [1.5, -2.0, 0.0, 1.0e6];

/// Declared parameters (`class_parameters`) that no table varies, as `(class, parameter)` sorted,
/// each reviewed by hand. Empty: every declared parameter of every registered class is varied by
/// at least one table. With [`admits`] refusing every probe, 111 would be listed here.
const UNVARIED: &[(&str, &str)] = &[];

/// The values a declared scalar parameter is probed at, by its declared type: the grid's probes
/// and each inclusive bound a rule sets on it for a Real or Integer, both Booleans, an empty and a
/// non-empty String. None for an enumeration (the grid sweeps those it can name). The Real of a
/// `RealTimesIntegerInclusiveRange` also takes each bound of the product divided by each positive
/// candidate of its Integer, so the pair probe builds the class at every such Integer.
fn candidates(entry: &RegistryEntry, name: &str) -> Vec<Value> {
    let rules = entry.param_rules();
    let mut values = Vec::new();
    match crate::parameter_value_type(entry.class_path, name) {
        Some(ValueType::Real) => {
            let mut bounds = Vec::new();
            for rule in rules {
                match *rule {
                    ParamRule::RealGreaterOrEqual { name: n, min } if n == name => bounds.push(min),
                    ParamRule::RealLessOrEqualConstant { name: n, max } if n == name => {
                        bounds.push(max);
                    }
                    ParamRule::RealTimesIntegerInclusiveRange {
                        real,
                        integer,
                        min,
                        max,
                    } if real == name => {
                        for factor in candidates(entry, integer) {
                            if let Value::Integer(n @ 1..) = factor {
                                bounds.extend([min / n as f64, max / n as f64]);
                            }
                        }
                    }
                    _ => {}
                }
            }
            values.extend(REAL_PROBES.iter().copied().chain(bounds).map(Value::Real));
        }
        Some(ValueType::Integer) => {
            let bounds = rules.iter().filter_map(|rule| match *rule {
                ParamRule::IntegerGreaterOrEqual { name: n, min } if n == name => Some(min),
                ParamRule::IntegerLessOrEqualConstant { name: n, max } if n == name => Some(max),
                _ => None,
            });
            values.extend(
                INTEGER_PROBES
                    .iter()
                    .copied()
                    .chain(bounds)
                    .map(Value::Integer),
            );
        }
        Some(ValueType::Boolean) => values.extend([false, true].map(Value::Boolean)),
        Some(ValueType::String) => {
            values.extend(["", "probe"].map(|s| Value::String(Arc::from(s))))
        }
        Some(ValueType::Enum(_)) | None => {}
    }
    let mut distinct: Vec<Value> = Vec::with_capacity(values.len());
    for value in values {
        if !distinct.iter().any(|seen| seen.bit_eq(&value)) {
            distinct.push(value);
        }
    }
    distinct
}

/// The two parameters a rule reads together, if it is a rule over two scalar parameters.
fn pair(rule: &ParamRule) -> Option<(&'static str, &'static str)> {
    match *rule {
        ParamRule::RealLessOrEqual { lower, upper } => Some((lower, upper)),
        ParamRule::RealTimesIntegerInclusiveRange { real, integer, .. } => Some((real, integer)),
        ParamRule::IntegerProductLessOrEqualConstant { left, right, .. } => Some((left, right)),
        _ => None,
    }
}

/// Every admitted probe of `entry`: one declared scalar parameter that is not a grid axis, or the
/// pair a two-parameter rule reads, each with the values it takes.
fn probe_sets(entry: &RegistryEntry, axis_names: &BTreeSet<&str>) -> Vec<Point> {
    let rules = entry.param_rules();
    let probed = |name: &str| !name.contains('<') && !axis_names.contains(name);
    let mut sets = Vec::new();
    for parameter in crate::class_parameters(entry.class_path).expect("registered") {
        if !probed(parameter.name) {
            continue;
        }
        for value in candidates(entry, parameter.name) {
            if admits(rules, &[(parameter.name, &value)]) {
                sets.push(vec![(parameter.name.to_owned(), value)]);
            }
        }
    }
    for (a, b) in rules.iter().filter_map(pair) {
        if !probed(a) || !probed(b) {
            continue;
        }
        for first in candidates(entry, a) {
            for second in candidates(entry, b) {
                if admits(rules, &[(a, &first), (b, &second)]) {
                    sets.push(vec![(a.to_owned(), first.clone()), (b.to_owned(), second)]);
                }
            }
        }
    }
    sets
}

/// A `TimeTable` value cell of the rule's kind: Reals of both signs, integer-valued Reals at the
/// 32-bit limit, or Booleans encoded `0`/`1`.
fn table_cell(values: TimeTableValues, row: usize, column: usize) -> f64 {
    let index = row + column;
    match values {
        TimeTableValues::Real => [-2.5, 0.0, 1.25, 1.0e6, -0.0][index % 5],
        TimeTableValues::Integer => [3.0, -1.0, 0.0, 2_147_483_647.0, -7.0][index % 5],
        TimeTableValues::Boolean => (index % 2) as f64,
    }
}

/// The parameters each matrix rule of `entry` lets a table set, one point per shape.
fn shapes(entry: &RegistryEntry) -> Vec<Point> {
    let rules = entry.param_rules();
    let mut shapes = Vec::new();
    for rule in rules {
        match *rule {
            ParamRule::RealMatrixElements { base, .. } => {
                for (rows, cols) in MATRIX_SHAPES {
                    let mut point = Point::new();
                    for row in 1..=rows {
                        for col in 1..=cols {
                            let sign = if (row + col) % 2 == 0 { 1.0 } else { -0.5 };
                            let gain = sign * ((row - 1) * cols + col - 1) as f64;
                            point.push((format!("{base}_{row}_{col}"), Value::Real(gain)));
                        }
                    }
                    shapes.push(point);
                }
            }
            ParamRule::TimeTableMatrix {
                base,
                values,
                time_scale,
                period,
                ..
            } => {
                let offsets = rules.iter().find_map(|rule| match *rule {
                    ParamRule::TimeTableOffset {
                        base: offset,
                        table,
                    } if table == base => Some(offset),
                    _ => None,
                });
                for (stamps, columns) in TABLE_SHAPES {
                    let mut point = Point::new();
                    for (row, stamp) in stamps.iter().enumerate() {
                        point.push((format!("{base}_{}_1", row + 1), Value::Real(*stamp)));
                        for column in 1..=columns {
                            let cell = table_cell(values, row, column);
                            let name = format!("{base}_{}_{}", row + 1, column + 1);
                            point.push((name, Value::Real(cell)));
                        }
                    }
                    if let Some(period) = period {
                        point.push((period.to_owned(), Value::Real(TABLE_PERIOD)));
                    }
                    if let Some(offset) = offsets {
                        for column in 1..=columns {
                            let value = Value::Real(-1.5 * column as f64);
                            point.push((format!("{offset}_{column}"), value));
                        }
                    }
                    shapes.push(point);
                }
                let mut scaled = shapes.last().expect("a table shape").clone();
                scaled.push((time_scale.to_owned(), Value::Real(TABLE_TIME_SCALE)));
                shapes.push(scaled);
            }
            _ => {}
        }
    }
    shapes
}

/// The members of each non-structural Real or Integer array of `entry` whose length `point` sets,
/// or `None` when it sets none.
fn members(entry: &RegistryEntry, point: &[(String, Value)]) -> Option<Point> {
    let mut added = Point::new();
    for rule in entry.param_rules() {
        let (base, len, integer) = match *rule {
            ParamRule::RealArrayElements { base, len } => (base, len, false),
            ParamRule::IntegerArrayElements { base, len } => (base, len, true),
            _ => continue,
        };
        let Some(Value::Integer(n)) = point.iter().find(|(name, _)| name == len).map(|(_, v)| v)
        else {
            continue;
        };
        for index in 1..=usize::try_from(*n).unwrap_or(0) {
            let gain = MEMBER_GAINS[(index - 1) % MEMBER_GAINS.len()];
            let value = if integer {
                Value::Integer(gain as i64)
            } else {
                Value::Real(gain)
            };
            added.push((format!("{base}_{index}"), value));
        }
    }
    (!added.is_empty()).then_some(added)
}

/// Every parameter table `entry` is built at: its defaults and every grid point, and each of those
/// again with each shape, with its array members, and with each admitted probe.
pub(super) fn tables(entry: &RegistryEntry) -> Vec<Point> {
    let axes = axes(entry);
    let mut axis_names = BTreeSet::new();
    for axis in &axes {
        match *axis {
            Axis::Width { name, .. } | Axis::Flag { name } | Axis::Enum { name, .. } => {
                axis_names.insert(name);
            }
            Axis::Selector { len, max, .. } => axis_names.extend([len, max]),
            Axis::Mask { len, count, .. } => axis_names.extend([len].into_iter().chain(count)),
        }
    }
    let mut points: Vec<Point> = vec![Vec::new()];
    points.extend(grid(&axes).into_iter().filter(|p| !p.is_empty()));
    let shapes = shapes(entry);
    let probes = probe_sets(entry, &axis_names);
    let mut tables = Vec::new();
    for point in &points {
        let extended = |extension: &[(String, Value)]| {
            let mut table = point.clone();
            table.extend(extension.iter().cloned());
            table
        };
        tables.push(point.clone());
        tables.extend(shapes.iter().map(|shape| extended(shape)));
        tables.extend(members(entry, point).map(|added| extended(&added)));
        tables.extend(probes.iter().map(|probe| extended(probe)));
    }
    tables
}

/// `class [name=value ...]`, or `class [defaults]`, for a breach message.
pub(super) fn label(class_path: &str, point: &[(String, Value)]) -> String {
    if point.is_empty() {
        return format!("{class_path} [defaults]");
    }
    let params: Vec<String> = point
        .iter()
        .map(|(name, value)| format!("{name}={value:?}"))
        .collect();
    format!("{class_path} [{}]", params.join(" "))
}

/// Whether `value` differs from a literal default: numerically for a Real or Integer (so `-0.0`
/// is not off a `0.0` default, and NaN is off every one), exactly for a Boolean or String. `None`
/// for an enumeration member, whose ordinal the literal's token does not give.
fn off_default(literal: DefaultLiteral, value: &Value) -> Option<bool> {
    Some(match literal {
        DefaultLiteral::Real(default) => as_real(value).is_none_or(|x| x != default),
        DefaultLiteral::Integer(default) => as_real(value).is_none_or(|x| x != default as f64),
        DefaultLiteral::Boolean(default) => !matches!(value, Value::Boolean(b) if *b == default),
        DefaultLiteral::Str(default) => !matches!(value, Value::String(s) if &**s == default),
        DefaultLiteral::EnumMember(_) => return None,
    })
}

/// Whether the values a parameter is bound to vary it: with a Real, Integer, Boolean or String
/// literal default, one of them is off it; with an enumeration member default, two of them are
/// distinct (so at least one is not the default); with a derived or required one, any is.
fn varies(default: DefaultSource, values: &[&Value]) -> bool {
    let Some(first) = values.first() else {
        return false;
    };
    match default {
        DefaultSource::Literal(DefaultLiteral::EnumMember(_)) => {
            values.iter().any(|value| !value.bit_eq(first))
        }
        DefaultSource::Literal(literal) => values
            .iter()
            .any(|value| off_default(literal, value) == Some(true)),
        DefaultSource::Derived { .. } | DefaultSource::Required => true,
    }
}

#[test]
fn a_parameter_bound_only_to_its_literal_default_is_not_varied() {
    let real = |x| DefaultSource::Literal(DefaultLiteral::Real(x));
    let (one, minus_zero, two) = (Value::Real(1.0), Value::Real(-0.0), Value::Integer(2));
    assert!(!varies(real(1.0), &[]));
    assert!(!varies(real(1.0), &[&one, &Value::Integer(1)]));
    assert!(
        !varies(real(0.0), &[&minus_zero]),
        "-0 is not off a 0 default"
    );
    assert!(varies(real(1.0), &[&one, &two]));
    assert!(varies(real(1.0), &[&Value::Real(f64::NAN)]));
    let flag = DefaultSource::Literal(DefaultLiteral::Boolean(true));
    assert!(!varies(flag, &[&Value::Boolean(true)]));
    assert!(varies(flag, &[&Value::Boolean(false)]));
    let text = DefaultSource::Literal(DefaultLiteral::Str(""));
    assert!(!varies(text, &[&Value::String(Arc::from(""))]));
    assert!(varies(text, &[&Value::String(Arc::from("probe"))]));
    // An enumeration member default: two distinct members, since one may be the default.
    let member = DefaultSource::Literal(DefaultLiteral::EnumMember("First"));
    let enumeration = |ordinal| Value::Enum {
        class: oce_model::EnumClassId(0),
        ordinal,
    };
    assert!(!varies(member, &[&enumeration(1), &enumeration(1)]));
    assert!(varies(member, &[&enumeration(1), &enumeration(2)]));
    // A derived or required parameter has no literal to be off: being bound varies it.
    assert!(varies(DefaultSource::Required, &[&one]));
    assert!(!varies(DefaultSource::Required, &[]));
}

#[test]
fn every_declared_parameter_but_the_pinned_ones_is_varied() {
    let mut unvaried = Vec::new();
    for entry in registry::all_entries() {
        let bound: Vec<(String, Value)> = tables(entry).into_iter().flatten().collect();
        for parameter in crate::class_parameters(entry.class_path).expect("registered") {
            let template = ParamNameTemplate::parse(parameter.name);
            let values: Vec<&Value> = bound
                .iter()
                .filter(|(name, _)| template.names(name))
                .map(|(_, value)| value)
                .collect();
            if !varies(parameter.default, &values) {
                unvaried.push((entry.class_path, parameter.name));
            }
        }
    }
    unvaried.sort_unstable();
    assert_eq!(
        unvaried, UNVARIED,
        "the declared parameters no table varies moved; review each one before pinning it"
    );
}

#[test]
fn a_probe_is_judged_only_by_rules_it_can_satisfy_alone() {
    let real = Value::Real(0.5);
    let wide = Value::Real(1.0e6);
    let limiter = registry::lookup("CDL.Reals.Limiter").expect("registered");
    // Half of a `RealLessOrEqual` pair is refused; the ordered pair is admitted, the reverse not.
    assert!(!admits(limiter.param_rules(), &[("uMin", &real)]));
    assert!(admits(
        limiter.param_rules(),
        &[("uMin", &real), ("uMax", &wide)]
    ));
    assert!(!admits(
        limiter.param_rules(),
        &[("uMin", &wide), ("uMax", &real)]
    ));
    // An inclusive bound is a probe value, and one past it is refused.
    let calendar = registry::lookup("CDL.Reals.Sources.CalendarTime").expect("registered");
    let years = candidates(calendar, "yearRef");
    assert!(years.iter().any(|v| v.bit_eq(&Value::Integer(2031))));
    let rules = calendar.param_rules();
    assert!(admits(rules, &[("yearRef", &Value::Integer(2031))]));
    assert!(!admits(rules, &[("yearRef", &Value::Integer(2032))]));
    // A Boolean parameter is probed at both values.
    let constant = registry::lookup("CDL.Logical.Sources.Constant").expect("registered");
    let k = candidates(constant, "k");
    assert!(k.iter().any(|v| v.bit_eq(&Value::Boolean(true))), "{k:?}");
}
