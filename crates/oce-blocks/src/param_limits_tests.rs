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
