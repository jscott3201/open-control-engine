//! Which rules compare two scalar parameters, and which of those parameters have a literal default.

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use oce_model::{ParamTable, Value};

use super::{compared, compared_defaults};
use crate::class_metadata::rule_parameters;
use crate::{DefaultSource, PARAM_LIMITS, ParamRule, class_parameters, registry};

/// Every rule of every class that compares two scalars, the limits beside the class rules
/// included: the class, the kind of rule, and each parameter with its default.
fn comparisons() -> Vec<String> {
    let mut rows = Vec::new();
    for entry in registry::all_entries() {
        let class = entry.class_path;
        let beside = PARAM_LIMITS.iter().filter(|row| row.class_path == class);
        for rule in entry
            .param_rules()
            .iter()
            .chain(beside.flat_map(|row| row.rules))
        {
            let [Some(first), Some(second)] = compared(*rule) else {
                assert_eq!(compared(*rule), [None, None]);
                continue;
            };
            let parameters = class_parameters(class).expect("registered");
            let default = |name: &str| {
                let found = parameters.iter().find(|parameter| parameter.name == name);
                match found.expect("declared").default {
                    DefaultSource::Literal(literal) => format!("{literal:?}"),
                    DefaultSource::Derived { formula } => format!("= {formula}"),
                    DefaultSource::Required => "required".into(),
                }
            };
            let kind = format!("{rule:?}");
            let kind = kind.split(' ').next().expect("a name");
            rows.push(format!(
                "{class} {kind}: {first} ({}), {second} ({})",
                default(first),
                default(second)
            ));
        }
    }
    rows
}

/// A new row here needs its cases in `oce-api`'s `left_out_parameters` tests.
#[test]
fn every_rule_that_compares_two_scalars_is_listed_with_the_defaults_it_reads() {
    let mut rows = comparisons();
    rows.sort();
    assert_eq!(
        rows,
        [
            "CDL.Integers.Stage RealTimesIntegerInclusiveRange: h (= 0.02 / n), n (required)",
            "CDL.Logical.Proof RealLessOrEqualWarning: debounce (required), feedbackDelay (required)",
            "CDL.Logical.VariablePulse RealGreaterOrEqualScaledWarning: period (required), \
         minTruFalHol (= 0.01 * period)",
            "CDL.Reals.Hysteresis RealEqualWarning: uLow (required), uHigh (required)",
            "CDL.Reals.Hysteresis RealLessOrEqual: uLow (required), uHigh (required)",
            "CDL.Reals.Limiter RealEqualWarning: uMin (required), uMax (required)",
            "CDL.Reals.Limiter RealLessOrEqual: uMin (required), uMax (required)",
            "CDL.Reals.MatrixMax IntegerProductLessOrEqualConstant: nRow (required), nCol (required)",
            "CDL.Reals.MatrixMin IntegerProductLessOrEqualConstant: nRow (required), nCol (required)",
            "CDL.Reals.PID RealEqualWarning: yMin (Real(0.0)), yMax (Real(1.0))",
            "CDL.Reals.PID RealLessOrEqual: yMin (Real(0.0)), yMax (Real(1.0))",
            "CDL.Reals.PID RealQuotientGreaterOrEqual: Td (Real(0.1)), Nd (Real(10.0))",
            "CDL.Reals.PIDWithReset RealEqualWarning: yMin (Real(0.0)), yMax (Real(1.0))",
            "CDL.Reals.PIDWithReset RealLessOrEqual: yMin (Real(0.0)), yMax (Real(1.0))",
            "CDL.Reals.PIDWithReset RealQuotientGreaterOrEqual: Td (Real(0.1)), Nd (Real(10.0))",
            "CDL.Routing.BooleanVectorReplicator IntegerProductLessOrEqualConstant: \
         nin (Integer(1)), nout (Integer(1))",
            "CDL.Routing.IntegerVectorReplicator IntegerProductLessOrEqualConstant: \
         nin (Integer(1)), nout (Integer(1))",
            "CDL.Routing.RealVectorReplicator IntegerProductLessOrEqualConstant: \
         nin (Integer(1)), nout (Integer(1))",
        ]
    );
}

/// The two parameters are the ones that the rule names, and nothing else is.
#[test]
fn a_rule_that_compares_two_scalars_names_no_other_parameter() {
    for entry in registry::all_entries() {
        for rule in entry.param_rules() {
            if compared(*rule) == [None, None] {
                continue;
            }
            let named: Vec<_> = rule_parameters(rule)
                .into_iter()
                .flatten()
                .map(|(name, _)| Some(name))
                .collect();
            assert_eq!(named, compared(*rule), "{}: {rule:?}", entry.class_path);
        }
    }
}

#[test]
fn a_default_is_read_only_where_it_is_literal_and_left_out() {
    let limits = ParamRule::RealLessOrEqual {
        lower: "yMin",
        upper: "yMax",
    };
    let read = |class: &str, rule: ParamRule, given: &[(&str, f64)]| -> Vec<String> {
        let values = given
            .iter()
            .map(|&(name, value)| (name.into(), Value::Real(value)));
        let params = ParamTable {
            values: values.collect(),
        };
        compared_defaults(class, rule, &params)
            .map(|(name, value)| format!("{name} = {value:?}"))
            .collect()
    };
    let none = Vec::<String>::new();
    for class in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        let (min, max) = ("yMin = Real(0.0)", "yMax = Real(1.0)");
        assert_eq!(read(class, limits, &[]), vec![min, max]);
        assert_eq!(read(class, limits, &[("yMin", 5.0)]), vec![max]);
        assert_eq!(read(class, limits, &[("yMax", -1.0)]), vec![min]);
        assert_eq!(read(class, limits, &[("yMax", 2.0), ("yMin", 0.0)]), none);
        let own = ParamRule::RealGreaterOrEqual {
            name: "k",
            min: 0.0,
        };
        assert_eq!(read(class, own, &[]), none, "a rule about one parameter");
    }
    let product = ParamRule::IntegerProductLessOrEqualConstant {
        left: "nin",
        right: "nout",
        max: 4,
    };
    assert_eq!(
        read("CDL.Routing.RealVectorReplicator", product, &[]),
        vec!["nin = Integer(1)", "nout = Integer(1)"]
    );
    // `uMin` is required, `minTruFalHol` is worked out, and the last class is not registered.
    let pair = |lower, upper| ParamRule::RealLessOrEqual { lower, upper };
    assert_eq!(read("CDL.Reals.Limiter", pair("uMin", "uMax"), &[]), none);
    let pulse = "CDL.Logical.VariablePulse";
    assert_eq!(read(pulse, pair("minTruFalHol", "period"), &[]), none);
    assert_eq!(read("CDL.Junk", limits, &[]), none);
}
