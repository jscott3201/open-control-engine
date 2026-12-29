//! The range rendering, rule kind by rule kind, on rules written here: the exact text, which
//! parameters each line is listed for, and how Real bounds are spelled. The catalog's own rules
//! are held to the rendering in `tests/vocabulary/ranges.rs`.

use oce_api::{CatalogPortKind, CatalogRule, CatalogValueKind};

use super::{parameter_range, range_lines};

fn range(rule: CatalogRule, parameter: &str) -> Vec<String> {
    range_lines(&[rule], &[], &[], parameter)
}

fn one(text: &str) -> Vec<String> {
    vec![text.to_owned()]
}

#[test]
fn a_bound_on_one_parameter_is_listed_for_that_parameter_only() {
    let cases = [
        (CatalogRule::RealFinite { name: "p" }, "p is finite"),
        (
            CatalogRule::RealGreaterThan {
                name: "p",
                min: 0.0,
            },
            "p > 0.0",
        ),
        (
            CatalogRule::RealFiniteGreaterThan {
                name: "p",
                min: 0.0,
            },
            "p > 0.0 and finite",
        ),
        (
            CatalogRule::RealGreaterOrEqual {
                name: "p",
                min: 1e-13,
            },
            "p >= 1e-13",
        ),
        (
            CatalogRule::RealLessOrEqualConstant {
                name: "p",
                max: -1e-13,
            },
            "p <= -1e-13",
        ),
        (
            CatalogRule::IntegerGreaterOrEqual { name: "p", min: -1 },
            "p >= -1",
        ),
        (
            CatalogRule::IntegerLessOrEqualConstant {
                name: "p",
                max: 1_048_576,
            },
            "p <= 1048576",
        ),
    ];
    for (rule, text) in cases {
        assert_eq!(range(rule.clone(), "p"), one(text));
        for other in ["", "q", "P", "p_", "p_1"] {
            assert!(range(rule.clone(), other).is_empty(), "{text}: {other:?}");
        }
    }
}

#[test]
fn a_relation_between_two_parameters_is_listed_for_both() {
    let cases = [
        (
            CatalogRule::RealLessOrEqual {
                lower: "a",
                upper: "b",
            },
            "a <= b",
        ),
        (
            CatalogRule::RealTimesIntegerInclusiveRange {
                real: "a",
                integer: "b",
                min: 0.001,
                max: 0.5,
            },
            "0.001 <= a * b <= 0.5",
        ),
        (
            CatalogRule::IntegerProductLessOrEqualConstant {
                left: "a",
                right: "b",
                max: 1_048_576,
            },
            "a * b <= 1048576",
        ),
        (
            CatalogRule::BooleanArrayTrueCountEquals {
                base: "a",
                len: "n",
                count: "b",
                default: true,
            },
            "the number of true a_<i> == b",
        ),
    ];
    for (rule, text) in cases {
        assert_eq!(range(rule.clone(), "a"), one(text));
        assert_eq!(range(rule.clone(), "b"), one(text));
        assert!(range(rule.clone(), "n").is_empty(), "{text}");
        assert!(range(rule, "c").is_empty(), "{text}");
    }
}

/// The mode decides whether the relation holds, so the line is listed for it as well.
#[test]
fn a_limit_on_a_quotient_is_listed_for_its_two_operands_and_the_mode() {
    let rule = |members| CatalogRule::RealQuotientGreaterOrEqual {
        dividend: "a",
        divisor: "b",
        min: 1e-13,
        mode: "m",
        members,
    };
    let two = rule(&["X", "Y"]);
    for parameter in ["a", "b", "m"] {
        assert_eq!(
            range(two.clone(), parameter),
            one("a / b >= 1e-13 if m is X or Y")
        );
    }
    assert_eq!(range(rule(&["X"]), "m"), one("a / b >= 1e-13 if m is X"));
    for other in ["X", "Y", "c", ""] {
        assert!(range(two.clone(), other).is_empty(), "{other}");
    }
}

#[test]
fn a_relation_that_only_warns_names_the_case_that_warns() {
    let cases = [
        (
            CatalogRule::RealLessOrEqualWarning {
                lower: "a",
                upper: "b",
            },
            "a > b warns",
        ),
        (
            CatalogRule::RealGreaterOrEqualScaledWarning {
                left: "a",
                right: "b",
                factor: 2.0,
            },
            "a < 2.0 * b warns",
        ),
        (
            CatalogRule::RealEqualWarning {
                left: "a",
                right: "b",
            },
            "a == b warns",
        ),
    ];
    for (rule, text) in cases {
        assert_eq!(range(rule.clone(), "a"), one(text));
        assert_eq!(range(rule, "b"), one(text));
    }
}

#[test]
fn an_element_bound_is_listed_for_the_array_under_its_template_name() {
    let rule = CatalogRule::IntegerArrayElementsInRange {
        base: "extract",
        len: "nout",
        len_default: 1,
        min: 1,
        max: "nin",
        max_default: 1,
        default_to_index: true,
    };
    assert_eq!(
        range(rule.clone(), "extract"),
        one("1 <= extract_<i> <= nin")
    );
    // The bound is the elements': it is not a range of the length or of the upper bound.
    assert!(range(rule.clone(), "nout").is_empty());
    assert!(range(rule.clone(), "nin").is_empty());
    assert!(range(rule, "extract_<i>").is_empty());
}

#[test]
fn rules_about_type_shape_and_structure_render_no_range() {
    let rules = [
        CatalogRule::Required {
            name: "p",
            kind: CatalogValueKind::Real,
        },
        CatalogRule::Boolean { name: "p" },
        CatalogRule::Real { name: "p" },
        CatalogRule::EnumMembers {
            name: "p",
            members: &["A", "B"],
        },
        CatalogRule::Structural { name: "p" },
        CatalogRule::StructuralArrayElements { base: "p" },
        CatalogRule::IntegerArrayElements {
            base: "p",
            len: "n",
        },
        CatalogRule::RealArrayElements {
            base: "p",
            len: "n",
        },
        CatalogRule::BooleanArrayElements {
            base: "p",
            len: "n",
        },
        CatalogRule::RealMatrixElements {
            base: "p",
            default_rows: 2,
            default_cols: 2,
        },
        CatalogRule::TimeTableMatrix {
            base: "p",
            values: CatalogPortKind::Real,
            time_scale: "n",
            period: Some("m"),
            extrapolation: Some("e"),
        },
        CatalogRule::TimeTableOffset {
            base: "p",
            table: "n",
        },
    ];
    for rule in rules {
        for parameter in ["p", "n", "m", "e"] {
            assert!(range(rule.clone(), parameter).is_empty(), "{rule:?}");
        }
    }
}

#[test]
fn lines_keep_rule_order_and_real_bounds_read_back_to_the_same_bits() {
    let rules = [
        CatalogRule::Required {
            name: "p",
            kind: CatalogValueKind::Real,
        },
        CatalogRule::RealGreaterOrEqual {
            name: "p",
            min: 1e-13,
        },
        CatalogRule::RealLessOrEqualConstant {
            name: "q",
            max: 1.0,
        },
        CatalogRule::RealLessOrEqual {
            lower: "p",
            upper: "q",
        },
        CatalogRule::RealEqualWarning {
            left: "p",
            right: "q",
        },
    ];
    assert_eq!(
        range_lines(&rules, &[], &[], "p"),
        ["p >= 1e-13", "p <= q", "p == q warns"]
    );
    assert_eq!(
        range_lines(&rules, &[], &[], "q"),
        ["q <= 1.0", "p <= q", "p == q warns"]
    );
    assert!(range_lines(&rules, &[], &[], "r").is_empty());
    assert!(range_lines(&[], &[], &[], "p").is_empty());

    // The spelling of a Real bound is exact: it parses back to the bits the rule holds.
    for bound in [
        1e-13,
        -1e-13,
        0.0,
        -0.0,
        0.001,
        0.1,
        f64::MIN_POSITIVE,
        5e-324,
        f64::MAX,
        9_007_199_254_740_993.0,
        1.0 / 3.0,
    ] {
        let line = range(
            CatalogRule::RealGreaterOrEqual {
                name: "p",
                min: bound,
            },
            "p",
        )
        .remove(0);
        let written = line.strip_prefix("p >= ").expect("the bound");
        let read: f64 = written.parse().expect("a Real");
        assert_eq!(read.to_bits(), bound.to_bits(), "{line}");
    }
    // A non-finite bound is spelled, not dropped and not a panic.
    assert_eq!(
        range(
            CatalogRule::RealGreaterThan {
                name: "p",
                min: f64::NEG_INFINITY
            },
            "p"
        ),
        one("p > -inf")
    );
    assert_eq!(
        range(
            CatalogRule::RealGreaterOrEqual {
                name: "p",
                min: f64::NAN
            },
            "p"
        ),
        one("p >= NaN")
    );
}

#[test]
fn a_limit_beside_the_catalogs_rules_comes_after_them_and_says_that_the_tag_does_not_cover_it() {
    let rules = [CatalogRule::RealGreaterThan {
        name: "p",
        min: 0.0,
    }];
    let limits = [
        CatalogRule::RealGreaterOrEqual {
            name: "p",
            min: 1e-15,
        },
        CatalogRule::RealLessOrEqual {
            lower: "p",
            upper: "q",
        },
        CatalogRule::Real { name: "p" },
    ];
    let lines = |parameter| range_lines(&rules, &limits, &[], parameter);
    assert_eq!(
        lines("p"),
        [
            "p > 0.0",
            "p >= 1e-15 (not part of the catalog tag)",
            "p <= q (not part of the catalog tag)",
        ]
    );
    assert_eq!(lines("q"), ["p <= q (not part of the catalog tag)"]);
    assert!(lines("r").is_empty());
    // The same rule in the catalog's own list has no mark.
    assert_eq!(
        range_lines(&limits, &[], &[], "p"),
        ["p >= 1e-15", "p <= q"]
    );
}

#[test]
fn a_worked_out_value_is_listed_for_the_parameter_left_out_and_for_the_one_it_comes_from() {
    let row = oce_api::parameter_limits()
        .iter()
        .find(|row| row.class_path == "CDL.Logical.VariablePulse")
        .expect("the pulse has a row");
    let lines = |parameter| range_lines(&[], &[], &row.worked_out, parameter);
    let line =
        one("minTruFalHol left out is checked as 0.01 * period (not part of the catalog tag)");
    assert_eq!(lines("minTruFalHol"), line);
    assert_eq!(lines("period"), line);
    assert!(lines("deltaU").is_empty());
}

#[test]
fn a_class_or_a_parameter_that_the_catalog_does_not_have_has_no_range() {
    assert!(!parameter_range("CDL.Reals.Greater", "h").is_empty());
    for (class_path, parameter) in [
        ("CDL.Reals.Greater", "junk"),
        ("CDL.Reals.Greater", ""),
        ("CDL.Junk", "h"),
        ("", "h"),
        // The same parameter name in a class without a row.
        ("CDL.Integers.Greater", "h"),
        ("CDL.Integers.GreaterThreshold", "t"),
    ] {
        assert!(
            parameter_range(class_path, parameter).is_empty(),
            "{class_path} {parameter}"
        );
    }
}
