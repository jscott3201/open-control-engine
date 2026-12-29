//! The rows of the engine's limits table as the facade gives them, held to the table itself.

use oce_blocks::PARAM_LIMITS;

use super::*;

/// The row of `class_path`.
fn row(class_path: &str) -> &'static ParameterLimits {
    parameter_limits()
        .iter()
        .find(|row| row.class_path == class_path)
        .unwrap_or_else(|| panic!("{class_path} has a row"))
}

/// But for the parameters whose used value has to be finite: no check for that is in the list.
#[test]
fn every_row_of_the_table_is_given_with_its_limits_and_in_its_order() {
    assert!(!PARAM_LIMITS.is_empty());
    assert_eq!(parameter_limits().len(), PARAM_LIMITS.len());
    for (given, held) in parameter_limits().iter().zip(PARAM_LIMITS) {
        assert_eq!(given.class_path, held.class_path);
        let rules: Vec<CatalogRule> = held
            .rules
            .iter()
            .map(|rule| rule.project::<RuleAdapter>())
            .collect();
        assert_eq!(given.rules, rules, "{}", held.class_path);
        let left_out: Vec<&str> = given
            .worked_out
            .iter()
            .map(|limit| limit.parameter)
            .collect();
        assert_eq!(left_out, held.judged_when_left_out, "{}", held.class_path);
        assert!(
            !given.rules.is_empty() || !given.worked_out.is_empty(),
            "{} has a row that says nothing",
            held.class_path
        );
    }
}

#[test]
fn a_worked_out_value_names_its_operand_and_the_formula_of_the_catalog() {
    let limit = |parameter, operand, formula| WorkedOutLimit {
        parameter,
        operand,
        formula,
    };
    assert_eq!(
        row("CDL.Logical.VariablePulse").worked_out,
        [limit("minTruFalHol", "period", "0.01 * period")]
    );
    assert_eq!(
        row("CDL.Reals.LimitSlewRate").worked_out,
        [limit("Td", "raisingSlewRate", "raisingSlewRate * 10.0")]
    );
    // The same words as the default that the catalog publishes.
    for row in parameter_limits() {
        let entry = crate::catalog()
            .iter()
            .find(|entry| entry.class_path == row.class_path)
            .expect("a catalog class");
        for limit in &row.worked_out {
            let default = entry
                .param_defaults
                .iter()
                .find(|parameter| parameter.name == limit.parameter);
            let default = default.map(|parameter| parameter.default.clone());
            assert_eq!(default, Some(crate::CatalogDefault::Derived(limit.formula)));
            let is_operand = |name: &str| name == limit.operand;
            assert!(entry.param_defaults.iter().any(|p| is_operand(p.name)));
        }
    }
}

#[test]
fn a_parameter_that_its_class_does_not_work_out_has_no_worked_out_limit() {
    let pulse = "CDL.Logical.VariablePulse";
    assert!(worked_out_limit(pulse, "minTruFalHol").is_some());
    for (class_path, parameter) in [
        (pulse, "period"),
        (pulse, "deltaU"),
        (pulse, "junk"),
        ("CDL.Junk", "minTruFalHol"),
    ] {
        assert_eq!(worked_out_limit(class_path, parameter), None, "{parameter}");
    }
}

/// The limits are beside the catalog and not in it: a rule of a row is no rule of its class's
/// entry, so the JSON and the tag, which are made of the entries, do not hold it. The tag itself is
/// pinned in `tests/catalog_contract.rs`.
#[test]
fn no_limit_is_a_rule_of_the_catalog() {
    for row in parameter_limits() {
        let entry = crate::catalog()
            .iter()
            .find(|entry| entry.class_path == row.class_path)
            .expect("a catalog class");
        for rule in &row.rules {
            assert!(!entry.param_rules.contains(rule), "{}", row.class_path);
        }
    }
}
