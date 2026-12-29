//! The probe filter of the emitted-output-kind tables (`emitted_output_tables`): which single and
//! pair probes a class's parameter rules admit, and the pins that it refuses what each refusing
//! rule kind refuses.
//!
//! Of the 28 `ParamRule` kinds, 22 can refuse a probe and each is pinned to refuse at least one
//! (and to admit one where a value can pass). The other six never refuse, and are pinned to admit
//! whatever is bound to the names they read: `StructuralArrayElements`, `RealMatrixElements` and
//! `TimeTableOffset` read array members and table cells, which a probe never sets, and the three
//! warning kinds (`RealLessOrEqualWarning`, `RealGreaterOrEqualScaledWarning`,
//! `RealEqualWarning`) never refuse a load.

use std::collections::BTreeSet;

use super::common::*;
use crate::{ParamRule, TimeTableValues};
use oce_model::ValueType;

/// The value of `name` among `bound`, if bound.
fn bound_value<'a>(bound: &[(&str, &'a Value)], name: &str) -> Option<&'a Value> {
    bound
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, value)| *value)
}

/// A value as a Real, as CDL widens an Integer to a Real parameter.
pub(super) fn as_real(value: &Value) -> Option<f64> {
    match value {
        Value::Real(x) => Some(*x),
        Value::Integer(n) => Some(*n as f64),
        _ => None,
    }
}

/// Whether no rule of a class refuses the probed `bound` parameters. A rule over parameters that
/// are all bound, or that reads none of them, is judged; one that reads a bound parameter beside
/// an unbound one (an array's length, a table's scale, half of a pair) refuses rather than guess.
/// Warning rules never refuse a load. Exhaustive, so a new rule kind does not build until it is
/// placed here.
pub(super) fn admits(rules: &[ParamRule], bound: &[(&str, &Value)]) -> bool {
    let value = |name: &str| bound_value(bound, name);
    let real = |name: &str, test: &dyn Fn(f64) -> bool| {
        value(name).is_none_or(|v| as_real(v).is_some_and(test))
    };
    let integer = |name: &str, test: &dyn Fn(i64) -> bool| {
        value(name).is_none_or(|v| matches!(v, Value::Integer(n) if test(*n)))
    };
    let unbound = |names: &[&str]| names.iter().all(|name| value(name).is_none());
    rules.iter().all(|rule| match *rule {
        ParamRule::Required { name, kind } => value(name).is_none_or(|v| match kind {
            ValueType::Real => as_real(v).is_some(),
            other => v.value_type() == other,
        }),
        ParamRule::Boolean { name } => value(name).is_none_or(|v| matches!(v, Value::Boolean(_))),
        ParamRule::Real { name } => real(name, &|_| true),
        ParamRule::RealFinite { name } => real(name, &f64::is_finite),
        ParamRule::RealGreaterThan { name, min } => real(name, &|x| x > min),
        ParamRule::RealFiniteGreaterThan { name, min } => real(name, &|x| x.is_finite() && x > min),
        ParamRule::RealGreaterOrEqual { name, min } => real(name, &|x| x >= min),
        ParamRule::RealLessOrEqualConstant { name, max } => real(name, &|x| x <= max),
        ParamRule::IntegerGreaterOrEqual { name, min } => integer(name, &|n| n >= min),
        ParamRule::IntegerLessOrEqualConstant { name, max } => integer(name, &|n| n <= max),
        ParamRule::Structural { name } | ParamRule::EnumMembers { name, .. } => unbound(&[name]),
        ParamRule::RealLessOrEqual { lower, upper } => match (value(lower), value(upper)) {
            (Some(l), Some(u)) => matches!((as_real(l), as_real(u)), (Some(l), Some(u)) if l <= u),
            (l, u) => l.is_none() && u.is_none(),
        },
        ParamRule::RealTimesIntegerInclusiveRange {
            real: r,
            integer: i,
            min,
            max,
        } => match (value(r).and_then(as_real), value(i)) {
            (Some(x), Some(Value::Integer(n))) => (min / *n as f64..=max / *n as f64).contains(&x),
            _ => unbound(&[r, i]),
        },
        // A limit beside the class rules, which are the ones that a caller gives. A probe that binds one of
        // its parameters is refused rather than guessed.
        ParamRule::RealQuotientGreaterOrEqual {
            dividend,
            divisor,
            mode,
            ..
        } => unbound(&[dividend, divisor, mode]),
        ParamRule::IntegerProductLessOrEqualConstant { left, right, max } => {
            match (value(left), value(right)) {
                (Some(Value::Integer(l)), Some(Value::Integer(r))) => {
                    l.checked_mul(*r).is_some_and(|product| product <= max)
                }
                _ => unbound(&[left, right]),
            }
        }
        ParamRule::IntegerArrayElements { len, .. }
        | ParamRule::RealArrayElements { len, .. }
        | ParamRule::BooleanArrayElements { len, .. } => unbound(&[len]),
        ParamRule::IntegerArrayElementsInRange { len, max, .. } => unbound(&[len, max]),
        ParamRule::BooleanArrayTrueCountEquals { len, count, .. } => unbound(&[len, count]),
        ParamRule::TimeTableMatrix {
            time_scale,
            period,
            extrapolation,
            ..
        } => {
            unbound(&[time_scale])
                && period.is_none_or(|p| unbound(&[p]))
                && extrapolation.is_none_or(|e| unbound(&[e]))
        }
        // Array members and table cells: a probe sets a scalar, never one of these.
        ParamRule::StructuralArrayElements { .. }
        | ParamRule::RealMatrixElements { .. }
        | ParamRule::TimeTableOffset { .. } => true,
        ParamRule::RealLessOrEqualWarning { .. }
        | ParamRule::RealGreaterOrEqualScaledWarning { .. }
        | ParamRule::RealEqualWarning { .. } => true,
    })
}

/// A rule kind's name, as its `Debug` form opens.
fn kind_name(rule: &ParamRule) -> String {
    let debug = format!("{rule:?}");
    debug
        .split([' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// One probe: the parameters it binds, each with its value.
type Probe = Vec<(&'static str, Value)>;

/// A single-parameter probe binding `name` to `value`.
fn single(name: &'static str, value: Value) -> Probe {
    vec![(name, value)]
}

/// A pair probe.
fn both(first: (&'static str, Value), second: (&'static str, Value)) -> Probe {
    vec![first, second]
}

/// Whether `admits` admits `probe` under `rule` alone.
fn judged(rule: ParamRule, probe: &Probe) -> bool {
    let bound: Vec<(&str, &Value)> = probe.iter().map(|(name, value)| (*name, value)).collect();
    admits(&[rule], &bound)
}

/// Each rule kind that can refuse a probe, with probes it admits and probes it refuses.
fn refusing_cases() -> Vec<(ParamRule, Vec<Probe>, Vec<Probe>)> {
    let (real, int, flag) = (Value::Real, Value::Integer, Value::Boolean);
    let p = |value| single("p", value);
    let nan = f64::NAN;
    let required = |kind| ParamRule::Required { name: "p", kind };
    let product = ParamRule::RealTimesIntegerInclusiveRange {
        real: "h",
        integer: "n",
        min: 0.25,
        max: 1.0,
    };
    let scaled = |h, n| both(("h", real(h)), ("n", int(n)));
    let factors = |a, b| both(("a", int(a)), ("b", int(b)));
    let ordered = |l, u| both(("lower", real(l)), ("upper", real(u)));
    vec![
        // A Real parameter takes an Integer, as CDL widens it; other kinds take their own type.
        (
            required(ValueType::Real),
            vec![p(int(2)), p(real(2.0))],
            vec![p(flag(true))],
        ),
        (
            required(ValueType::Integer),
            vec![p(int(2))],
            vec![p(real(2.0))],
        ),
        (ParamRule::Structural { name: "p" }, vec![], vec![p(int(1))]),
        (
            ParamRule::Boolean { name: "p" },
            vec![p(flag(false))],
            vec![p(int(1))],
        ),
        (
            ParamRule::Real { name: "p" },
            vec![p(real(nan)), p(int(1))],
            vec![p(flag(true))],
        ),
        (
            ParamRule::RealFinite { name: "p" },
            vec![p(real(f64::MAX))],
            vec![
                p(real(f64::INFINITY)),
                p(real(-f64::INFINITY)),
                p(real(nan)),
            ],
        ),
        (
            ParamRule::RealGreaterThan {
                name: "p",
                min: 0.0,
            },
            vec![p(real(f64::from_bits(1)))],
            vec![p(real(0.0)), p(real(-0.0)), p(real(nan))],
        ),
        (
            ParamRule::RealFiniteGreaterThan {
                name: "p",
                min: 0.0,
            },
            vec![p(real(f64::MAX))],
            vec![p(real(f64::INFINITY)), p(real(0.0)), p(real(nan))],
        ),
        (
            ParamRule::RealGreaterOrEqual {
                name: "p",
                min: 0.0,
            },
            vec![p(real(0.0)), p(int(0))],
            vec![p(real(-f64::from_bits(1))), p(real(nan))],
        ),
        (
            ParamRule::RealLessOrEqualConstant {
                name: "p",
                max: 1.0,
            },
            vec![p(real(1.0))],
            vec![p(real(1.0 + f64::EPSILON)), p(real(nan))],
        ),
        (
            ParamRule::IntegerGreaterOrEqual { name: "p", min: 1 },
            vec![p(int(1))],
            vec![p(int(0)), p(real(2.0))],
        ),
        (
            ParamRule::IntegerLessOrEqualConstant { name: "p", max: 3 },
            vec![p(int(3))],
            vec![p(int(4)), p(real(1.0))],
        ),
        // An array's or a mask's length and bounds are read with its members, never alone.
        (
            ParamRule::IntegerArrayElements {
                base: "k",
                len: "nin",
            },
            vec![single("k_1", int(1))],
            vec![single("nin", int(1))],
        ),
        (
            ParamRule::RealArrayElements {
                base: "k",
                len: "nin",
            },
            vec![single("k_1", real(1.0))],
            vec![single("nin", int(1))],
        ),
        (
            ParamRule::BooleanArrayElements {
                base: "k",
                len: "nin",
            },
            vec![single("k_1", flag(true))],
            vec![single("nin", int(1))],
        ),
        (
            ParamRule::IntegerArrayElementsInRange {
                base: "k",
                len: "nout",
                len_default: 1,
                min: 1,
                max: "nin",
                max_default: 1,
                default_to_index: true,
            },
            vec![single("k_1", int(1))],
            vec![single("nout", int(1)), single("nin", int(1))],
        ),
        (
            ParamRule::BooleanArrayTrueCountEquals {
                base: "msk",
                len: "nin",
                count: "nout",
                default: true,
            },
            vec![single("msk_1", flag(true))],
            vec![single("nin", int(1)), single("nout", int(1))],
        ),
        (
            ParamRule::TimeTableMatrix {
                base: "table",
                values: TimeTableValues::Real,
                time_scale: "timeScale",
                period: Some("period"),
                extrapolation: Some("extrapolation"),
            },
            vec![single("table_1_1", real(0.0))],
            ["timeScale", "period", "extrapolation"]
                .map(|name| single(name, real(1.0)))
                .to_vec(),
        ),
        // An enumeration is swept by the grid, never probed.
        (
            ParamRule::EnumMembers {
                name: "p",
                members: &["First", "Second"],
            },
            vec![],
            vec![p(int(1))],
        ),
        // Pair rules: refused alone, or out of order or range; admitted at either bound.
        (
            product,
            vec![scaled(0.125, 2), scaled(0.5, 2)],
            vec![
                scaled(0.0625, 2),
                scaled(0.75, 2),
                scaled(0.5, 0),
                single("h", real(0.5)),
                single("n", int(1)),
            ],
        ),
        (
            ParamRule::IntegerProductLessOrEqualConstant {
                left: "a",
                right: "b",
                max: 6,
            },
            vec![factors(2, 3)],
            vec![
                factors(2, 4),
                factors(i64::MAX, 2),
                single("a", int(1)),
                single("b", int(1)),
            ],
        ),
        (
            ParamRule::RealLessOrEqual {
                lower: "lower",
                upper: "upper",
            },
            vec![ordered(0.5, 1.0), ordered(1.0, 1.0)],
            vec![
                ordered(1.0, 0.5),
                ordered(nan, 1.0),
                single("lower", real(0.5)),
                single("upper", real(1.0)),
            ],
        ),
        (
            ParamRule::RealQuotientGreaterOrEqual {
                dividend: "above",
                divisor: "below",
                min: 0.5,
                mode: "mode",
                members: &["PD"],
            },
            vec![single("p", real(1.0))],
            vec![
                both(("above", real(1.0)), ("below", real(1.0))),
                single("above", real(1.0)),
                single("below", real(1.0)),
                single("mode", int(1)),
            ],
        ),
    ]
}

#[test]
fn admits_refuses_a_probe_each_refusing_rule_kind_refuses() {
    let mut kinds = BTreeSet::new();
    for (rule, admitted, refused) in refusing_cases() {
        assert!(!refused.is_empty(), "{rule:?}");
        for probe in &admitted {
            assert!(judged(rule, probe), "{rule:?} refused {probe:?}");
        }
        for probe in &refused {
            assert!(!judged(rule, probe), "{rule:?} admitted {probe:?}");
        }
        kinds.insert(kind_name(&rule));
    }
    assert_eq!(kinds.len(), 22, "{kinds:?}");
}

#[test]
fn admits_never_refuses_on_a_rule_kind_a_probe_cannot_break() {
    let wrong = Value::Boolean(true);
    let never = [
        ParamRule::StructuralArrayElements { base: "p" },
        ParamRule::RealMatrixElements {
            base: "p",
            default_rows: 1,
            default_cols: 1,
        },
        ParamRule::TimeTableOffset {
            base: "p",
            table: "q",
        },
        ParamRule::RealLessOrEqualWarning {
            lower: "p",
            upper: "q",
        },
        ParamRule::RealGreaterOrEqualScaledWarning {
            left: "p",
            right: "q",
            factor: 2.0,
        },
        ParamRule::RealEqualWarning {
            left: "p",
            right: "q",
        },
    ];
    let mut kinds: BTreeSet<String> = refusing_cases()
        .iter()
        .map(|(rule, ..)| kind_name(rule))
        .collect();
    for rule in never {
        for probe in [
            single("p", wrong.clone()),
            both(("p", wrong.clone()), ("q", wrong.clone())),
        ] {
            assert!(judged(rule, &probe), "{rule:?} refused {probe:?}");
        }
        assert!(
            kinds.insert(kind_name(&rule)),
            "{rule:?} is also a refusing kind"
        );
    }
    // Every `ParamRule` kind is one or the other.
    assert_eq!(kinds.len(), 28, "{kinds:?}");
}
