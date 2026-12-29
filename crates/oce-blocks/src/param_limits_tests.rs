//! What a row of the limits table must satisfy, checked on the table and on planted rows.

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::{PARAM_LIMITS, ParamLimits};
use crate::class_metadata::rule_parameters;
use crate::{DefaultSource, ParamRule, class_parameters, lookup};

/// Why `rows` is not a table the parameter check can apply.
fn faults(rows: &[ParamLimits]) -> Vec<String> {
    let mut faults = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let class = row.class_path;
        let Some(parameters) = class_parameters(class) else {
            faults.push(format!("{class} is not registered"));
            continue;
        };
        if rows[..index].iter().any(|other| other.class_path == class) {
            faults.push(format!("{class} has two rows"));
        }
        let own = lookup(class).expect("registered").param_rules();
        for rule in row.rules {
            if own.contains(rule) {
                faults.push(format!("{class} has {rule:?} as a class rule"));
            }
            for (name, _) in rule_parameters(rule).into_iter().flatten() {
                if !parameters.iter().any(|parameter| parameter.name == name) {
                    faults.push(format!("{class} has no parameter {name}"));
                }
            }
        }
        for name in row.judged_when_left_out {
            if !parameters.iter().any(|parameter| {
                parameter.name == *name
                    && matches!(parameter.default, DefaultSource::Derived { .. })
            }) {
                faults.push(format!("{class} does not work out {name}"));
            }
        }
    }
    faults
}

#[test]
fn every_row_names_a_class_its_parameters_and_what_it_works_out() {
    assert_eq!(faults(PARAM_LIMITS), Vec::<String>::new());

    const POSITIVE_PERIOD: &[ParamRule] = &[ParamRule::RealGreaterThan {
        name: "period",
        min: 0.0,
    }];
    const PULSE: &str = "CDL.Logical.VariablePulse";
    let good = ParamLimits::new(PULSE, POSITIVE_PERIOD, &["minTruFalHol"]);
    assert_eq!(faults(&[good]), Vec::<String>::new());
    for (rows, fault) in [
        (
            vec![ParamLimits::new("CDL.Junk", &[], &[])],
            "CDL.Junk is not registered",
        ),
        (vec![good, good], "CDL.Logical.VariablePulse has two rows"),
        (
            vec![ParamLimits::new("CDL.Reals.Ramp", POSITIVE_PERIOD, &[])],
            "CDL.Reals.Ramp has no parameter period",
        ),
        (
            vec![ParamLimits::new(PULSE, &[], &["deltaU"])],
            "CDL.Logical.VariablePulse does not work out deltaU",
        ),
    ] {
        assert_eq!(faults(&rows), [fault]);
    }
}

/// The rows that hold the smallest values of three sources (issue #1346). `MovingAverage` and
/// `SampleTrigger` have a class rule that is less strict, so the row has the limit itself. `Ramp` has
/// the limit as a class rule, so its row says only that a `Td` left out is judged too.
#[test]
fn the_smallest_values_of_the_three_sources_are_in_force() {
    let row = |class: &str| {
        let row = PARAM_LIMITS.iter().find(|row| row.class_path == class);
        *row.unwrap_or_else(|| panic!("{class} has a row"))
    };
    for (class, parameter, smallest) in [
        ("CDL.Reals.MovingAverage", "delta", 1e-5_f64),
        ("CDL.Logical.Sources.SampleTrigger", "period", 1e-37),
    ] {
        let row = row(class);
        let [ParamRule::RealGreaterOrEqual { name, min }] = *row.rules else {
            panic!("{class}: {:?}", row.rules);
        };
        assert_eq!((name, min.to_bits()), (parameter, smallest.to_bits()));
        assert!(row.judged_when_left_out.is_empty());
    }
    let ramp = row("CDL.Reals.Ramp");
    assert!(ramp.rules.is_empty());
    assert_eq!(ramp.judged_when_left_out, ["Td"]);
    let own = lookup(ramp.class_path).expect("registered").param_rules();
    assert!(own.contains(&ParamRule::RealGreaterOrEqual {
        name: "Td",
        min: 1e-15
    }));
}

/// The four comparison blocks have one limit each, the `final min=0` that their sources declare for
/// `h`. The class default is inside it, and nothing is worked out.
#[test]
fn the_comparison_blocks_limit_their_hysteresis_and_nothing_else() {
    for class in [
        "CDL.Reals.Greater",
        "CDL.Reals.GreaterThreshold",
        "CDL.Reals.Less",
        "CDL.Reals.LessThreshold",
    ] {
        let row = PARAM_LIMITS.iter().find(|row| row.class_path == class);
        let row = row.unwrap_or_else(|| panic!("{class} has a row"));
        let [ParamRule::RealGreaterOrEqual { name: "h", min }] = row.rules else {
            panic!("{class}: {:?}", row.rules);
        };
        assert_eq!(min.to_bits(), 0.0_f64.to_bits());
        assert!(row.judged_when_left_out.is_empty());
        let own = lookup(class).expect("registered").param_rules();
        assert!(own.iter().all(|rule| !rule.names_parameter("h")));
    }
}
