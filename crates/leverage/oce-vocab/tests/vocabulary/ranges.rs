//! The joined view's range rendering over the catalog's own rules (design note test plan,
//! "Serving"): one pinned rendering for every rule kind the catalog uses, every line plain text
//! an agent can read, and every kind of line held against what the engine actually accepts,
//! refuses and warns about. The rendering must never say `>=` where the engine checks `>`.

use std::collections::{BTreeMap, BTreeSet};

use oce_api::{
    CatalogRule, ClassPortsError, DiagCode, Engine, OcError, Value, catalog, class_ports,
    enumeration_types, parameter_limits,
};
use oce_vocab::{
    NOT_IN_CATALOG_TAG, class_vocab, parameter_base_name, parameter_range, vocabulary,
};

use crate::engine_agreement::one_block;

/// The rule's variant name, as `Debug` spells it.
fn kind(rule: &CatalogRule) -> String {
    let debug = format!("{rule:?}");
    debug
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The range of `parameter` of `class_path` in the served view.
pub(crate) fn range(class_path: &str, parameter: &str) -> Vec<String> {
    let class = class_vocab(class_path).unwrap_or_else(|| panic!("{class_path} is authorable"));
    class
        .parameters
        .iter()
        .find(|found| found.name == parameter)
        .unwrap_or_else(|| panic!("{class_path} has no parameter {parameter}"))
        .range
        .clone()
}

/// One example per rule kind that renders a line: the class, the parameter and its whole range.
/// The rule is one of the catalog's or, for the last kind, one of the limits beside them.
const RENDERED: &[(&str, &str, &str, &[&str])] = &[
    (
        "RealFinite",
        "CDL.Logical.Sources.SampleTrigger",
        "shift",
        &["shift is finite"],
    ),
    (
        "RealGreaterThan",
        "CDL.Reals.MovingAverage",
        "delta",
        &["delta > 0.0", "delta >= 1e-5 (not part of the catalog tag)"],
    ),
    (
        "RealFiniteGreaterThan",
        "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
        "pAtm",
        &["pAtm > 0.0 and finite"],
    ),
    (
        "RealGreaterOrEqual",
        "CDL.Reals.PID",
        "Ti",
        &["Ti >= 1e-13"],
    ),
    (
        "RealLessOrEqualConstant",
        "CDL.Reals.Sources.Pulse",
        "width",
        &["width >= 1e-37", "width <= 1.0"],
    ),
    (
        "IntegerGreaterOrEqual",
        "CDL.Reals.Sources.CalendarTime",
        "yearRef",
        &["yearRef >= 2010", "yearRef <= 2031"],
    ),
    (
        "IntegerLessOrEqualConstant",
        "CDL.Reals.MultiSum",
        "nin",
        &["nin >= 0", "nin <= 1048576"],
    ),
    (
        "RealLessOrEqual",
        "CDL.Reals.Hysteresis",
        "uLow",
        &["uLow <= uHigh", "uLow == uHigh warns"],
    ),
    (
        "RealEqualWarning",
        "CDL.Reals.PID",
        "yMax",
        &["yMin <= yMax", "yMin == yMax warns"],
    ),
    (
        "RealLessOrEqualWarning",
        "CDL.Logical.Proof",
        "feedbackDelay",
        &["debounce > feedbackDelay warns"],
    ),
    (
        "RealGreaterOrEqualScaledWarning",
        "CDL.Logical.VariablePulse",
        "minTruFalHol",
        &[
            "minTruFalHol >= 1e-37",
            "period < 2.0 * minTruFalHol warns",
            "minTruFalHol left out is checked as 0.01 * period (not part of the catalog tag)",
        ],
    ),
    (
        "RealTimesIntegerInclusiveRange",
        "CDL.Integers.Stage",
        "h",
        &["0.001 <= h * n <= 0.5"],
    ),
    (
        "IntegerProductLessOrEqualConstant",
        "CDL.Routing.RealVectorReplicator",
        "nin",
        &["nin >= 0", "nin <= 1048576", "nin * nout <= 1048576"],
    ),
    (
        "IntegerArrayElementsInRange",
        "CDL.Routing.BooleanExtractSignal",
        "extract",
        &["1 <= extract_<i> <= nin"],
    ),
    (
        "BooleanArrayTrueCountEquals",
        "CDL.Routing.BooleanVectorFilter",
        "msk",
        &["the number of true msk_<i> == nout"],
    ),
    (
        "RealQuotientGreaterOrEqual",
        "CDL.Reals.PIDWithReset",
        "controllerType",
        &["Td / Nd >= 1e-13 if controllerType is PD or PID (not part of the catalog tag)"],
    ),
];

/// One example per rule kind that renders nothing (type, shape, structure): a parameter whose
/// rules are all of such kinds, so its range is empty.
const UNRENDERED: &[(&str, &str, &str)] = &[
    ("Required", "CDL.Logical.TrueDelay", "delayTime"),
    ("Boolean", "CDL.Reals.MatrixMax", "rowMax"),
    ("Real", "CDL.Reals.Sources.Sin", "amplitude"),
    ("EnumMembers", "CDL.Reals.Sources.TimeTable", "smoothness"),
    ("Structural", "CDL.Logical.MultiAnd", "nin"),
    (
        "StructuralArrayElements",
        "CDL.Routing.BooleanVectorFilter",
        "msk",
    ),
    ("IntegerArrayElements", "CDL.Integers.MultiSum", "k"),
    ("RealArrayElements", "CDL.Reals.MultiSum", "k"),
    (
        "BooleanArrayElements",
        "CDL.Routing.BooleanVectorFilter",
        "msk",
    ),
    ("RealMatrixElements", "CDL.Reals.MatrixGain", "K"),
    ("TimeTableMatrix", "CDL.Reals.Sources.TimeTable", "table"),
    ("TimeTableOffset", "CDL.Reals.Sources.TimeTable", "offset"),
];

/// The limits beside the catalog's rules for the class.
fn limits_of(class_path: &str) -> &'static [CatalogRule] {
    let row = parameter_limits()
        .iter()
        .find(|row| row.class_path == class_path);
    row.map_or(&[], |row| &row.rules)
}

/// Whether a rule of `kind` names `parameter` in the class's catalog entry or its limits.
fn class_has_rule(class_path: &str, wanted: &str, parameter: &str) -> bool {
    let entry = catalog()
        .iter()
        .find(|entry| entry.class_path == class_path)
        .unwrap_or_else(|| panic!("{class_path} is a catalog class"));
    let mut rules = entry.param_rules.iter().chain(limits_of(class_path));
    rules.any(|rule| {
        kind(rule) == wanted && format!("{rule:?}").contains(&format!("\"{parameter}\""))
    })
}

#[test]
fn every_rule_kind_that_a_load_uses_has_a_pinned_rendering() {
    for (rule, class_path, parameter, expected) in RENDERED {
        assert!(
            class_has_rule(class_path, rule, parameter),
            "{class_path} {parameter}: no {rule} rule"
        );
        assert_eq!(range(class_path, parameter), *expected, "{rule}");
    }
    for (rule, class_path, parameter) in UNRENDERED {
        assert!(
            class_has_rule(class_path, rule, parameter),
            "{class_path} {parameter}: no {rule} rule"
        );
    }
    // A parameter under unrendered kinds only has no range.
    for (class_path, parameter) in [
        ("CDL.Logical.TrueDelay", "delayTime"),
        ("CDL.Reals.MatrixMax", "rowMax"),
        ("CDL.Reals.Sources.Sin", "amplitude"),
        ("CDL.Reals.Sources.TimeTable", "smoothness"),
        ("CDL.Integers.MultiSum", "k"),
        ("CDL.Reals.MultiSum", "k"),
        ("CDL.Reals.MatrixGain", "K"),
        ("CDL.Reals.Sources.TimeTable", "table"),
        ("CDL.Reals.Sources.TimeTable", "offset"),
    ] {
        assert!(
            range(class_path, parameter).is_empty(),
            "{class_path} {parameter}"
        );
    }
    // The two tables are every kind that the catalog or a limit beside it uses, and no other.
    let pinned: BTreeSet<String> = RENDERED
        .iter()
        .map(|(rule, ..)| (*rule).to_owned())
        .chain(UNRENDERED.iter().map(|(rule, ..)| (*rule).to_owned()))
        .collect();
    let mut used: BTreeSet<String> = catalog()
        .iter()
        .flat_map(|entry| entry.param_rules.iter().map(kind))
        .collect();
    assert_eq!(used.len(), 27);
    // One kind is of a limit alone, so no entry of the catalog has it.
    assert!(used.insert("RealQuotientGreaterOrEqual".to_owned()));
    let limits = parameter_limits().iter().flat_map(|row| &row.rules);
    assert!(limits.map(kind).all(|limit| used.contains(&limit)));
    assert_eq!(pinned, used);
}

#[test]
fn every_value_rule_of_every_class_reaches_a_parameter_of_that_class() {
    let unrendered: BTreeSet<&str> = UNRENDERED.iter().map(|(rule, ..)| *rule).collect();
    let (mut lines, mut ranged, mut classes) = (0, 0, 0);
    for entry in catalog() {
        // The catalog's rules and the limits beside them, each of which is one line.
        let row = parameter_limits()
            .iter()
            .find(|row| row.class_path == entry.class_path);
        let limits = row.map_or(&[][..], |row| &row.rules);
        let value_rules = entry
            .param_rules
            .iter()
            .chain(limits)
            .filter(|rule| !unrendered.contains(kind(rule).as_str()))
            .count()
            + row.map_or(0, |row| row.worked_out.len());
        // Every catalog parameter the rules could name, by its CDL name.
        let names: BTreeSet<&str> = entry
            .param_defaults
            .iter()
            .map(|parameter| parameter_base_name(parameter.name))
            .collect();
        let mut distinct = BTreeSet::new();
        for name in &names {
            let range = parameter_range(entry.class_path, name);
            let unique: BTreeSet<&String> = range.iter().collect();
            assert_eq!(unique.len(), range.len(), "{} {name}", entry.class_path);
            ranged += usize::from(!range.is_empty());
            lines += range.len();
            distinct.extend(range);
        }
        // A rule that named a parameter the class does not have would render for no one.
        assert_eq!(distinct.len(), value_rules, "{}", entry.class_path);
        classes += usize::from(value_rules > 0);
    }
    // Volume pins: a change that stops finding rules must not leave this vacuously green.
    // 191 lines. 170 are the catalog's: 129 one-parameter bounds, 3 element bounds and 19 relations
    // listed twice. (176 before issue #773: `MatrixGain`'s four bounds on `nin`/`nout` and their
    // product.) 21 are of the limits beside it (issue #1399): nine one-parameter bounds, three
    // worked-out values listed twice, and the quotient of two controllers listed three times.
    assert_eq!((classes, ranged, lines), (54, 107, 191));
}

#[test]
fn the_served_view_carries_the_enforced_range_for_every_parameter() {
    let mut checked = 0;
    for class in vocabulary().classes() {
        for parameter in &class.parameters {
            assert_eq!(
                parameter.range,
                parameter_range(class.class_path, parameter.name),
                "{} {}",
                class.class_path,
                parameter.name
            );
            for line in &parameter.range {
                assert!(line.is_ascii() && !line.is_empty(), "{line:?}");
                assert_eq!(line.trim(), line, "{line:?}");
                assert!(!line.chars().any(char::is_control), "{line:?}");
                assert!(line.len() <= 80, "{line:?}");
                assert!(line.contains(parameter.name), "{line:?}");
                checked += 1;
            }
        }
    }
    // The three reserved lowering identities have no rules, so the view has every line.
    assert_eq!(checked, 191);
}

/// The mark tells an author, and a tool that compares catalog tags, which lines the tag covers. The
/// bounds themselves are held to a load over every row in `oce-cli`'s `tests/enforced_limits.rs`.
#[test]
fn the_lines_that_are_not_in_the_catalog_tag_are_marked_and_no_others_are() {
    let mark = format!(" {NOT_IN_CATALOG_TAG}");
    for entry in catalog() {
        let row = parameter_limits()
            .iter()
            .find(|row| row.class_path == entry.class_path);
        let (mut marked, mut unmarked) = (BTreeSet::new(), BTreeSet::new());
        for parameter in &entry.param_defaults {
            for line in parameter_range(entry.class_path, parameter_base_name(parameter.name)) {
                match line.strip_suffix(&mark) {
                    Some(limit) => marked.insert(limit.to_owned()),
                    None => unmarked.insert(line),
                };
            }
        }
        let limits = row.map_or(0, |row| row.rules.len() + row.worked_out.len());
        assert_eq!(marked.len(), limits, "{}: {marked:?}", entry.class_path);
        for line in &unmarked {
            assert!(!line.contains("catalog"), "{line}");
        }
    }
    assert_eq!(
        range("CDL.Reals.LimitSlewRate", "Td"),
        [
            "Td > 0.0",
            "Td >= 1e-15 (not part of the catalog tag)",
            "Td left out is checked as raisingSlewRate * 10.0 (not part of the catalog tag)",
        ]
    );
}

/// Whether the class rules accept the table, by the same checks a load runs.
pub(crate) fn accepted(class_path: &str, table: &[(&str, Value)]) -> bool {
    match class_ports(class_path, table) {
        Ok(_) => true,
        Err(ClassPortsError::InvalidParameters { diagnostics, .. }) => {
            assert!(
                diagnostics.iter().any(|diagnostic| matches!(
                    diagnostic.code,
                    DiagCode::ParameterOutOfRange | DiagCode::NonFiniteParameter
                )),
                "{class_path} {table:?}: {diagnostics:?}"
            );
            false
        }
        Err(other) => panic!("{class_path} {table:?}: {other}"),
    }
}

/// A line is a bound or a relation, so a refusal of another kind has none, and an empty range does not
/// say that every value loads. `parameter_range` and the two READMEs list these kinds; each but the
/// size of the whole model has a case here.
#[test]
fn a_refusal_that_is_no_bound_or_relation_gives_no_line() {
    let whole = Value::Integer;
    let real_table = "CDL.Reals.Sources.TimeTable";
    let times = |last| {
        vec![
            ("table_1_1", real(0.0)),
            ("table_1_2", real(1.0)),
            ("table_2_1", real(5.0)),
            ("table_2_2", real(1.0)),
            ("table_3_1", real(last)),
            ("table_3_2", real(0.0)),
        ]
    };
    let step = |first, output| {
        vec![
            ("period", real(9.0)),
            ("table_1_1", real(first)),
            ("table_1_2", real(output)),
        ]
    };
    let constant = "CDL.Reals.Sources.Constant";
    let sum = |last| vec![("nin", whole(2)), ("k_1", real(1.0)), (last, real(1.0))];
    let gain = |last| vec![("K_1_1", real(1.0)), (last, real(1.0))];
    let outside = DiagCode::ParameterOutOfRange;
    let kind = DiagCode::ParameterKindMismatch;
    for (class_path, parameter, sound, refused, code) in [
        (real_table, "table", times(9.0), times(3.0), outside),
        (
            "CDL.Integers.Sources.TimeTable",
            "table",
            step(0.0, 2.0),
            step(0.0, 0.5),
            outside,
        ),
        (
            "CDL.Integers.Sources.TimeTable",
            "table",
            step(0.0, 2.0),
            step(1.0, 2.0),
            outside,
        ),
        (
            "CDL.Logical.Sources.TimeTable",
            "table",
            step(0.0, 1.0),
            step(0.0, 2.0),
            outside,
        ),
        ("CDL.Reals.MultiSum", "k", sum("k_2"), sum("k_3"), outside),
        (
            "CDL.Reals.MatrixGain",
            "K",
            gain("K_1_2"),
            gain("K_2_2"),
            outside,
        ),
        (
            constant,
            "k",
            vec![("k", whole(1 << 53))],
            vec![("k", whole((1 << 53) + 1))],
            outside,
        ),
        (
            constant,
            "k",
            vec![("k", real(1.0))],
            vec![("k", Value::Boolean(true))],
            kind,
        ),
        (
            constant,
            "k",
            vec![("k", real(f64::MAX))],
            vec![("k", real(f64::INFINITY))],
            DiagCode::NonFiniteParameter,
        ),
    ] {
        assert!(
            class_ports(class_path, &sound).is_ok(),
            "{class_path} {sound:?}"
        );
        let error = class_ports(class_path, &refused).expect_err("refused");
        let ClassPortsError::InvalidParameters { diagnostics, .. } = error else {
            panic!("{class_path} {refused:?}: {error}");
        };
        let codes: Vec<DiagCode> = diagnostics.iter().map(|found| found.code).collect();
        assert_eq!(codes, [code], "{class_path} {refused:?}");
        assert_eq!(parameter_range(class_path, parameter), Vec::<String>::new());
    }
    // A Checked load refuses an extremum of nothing, which the bounds of `nin` allow.
    for class_path in ["CDL.Reals.MultiMax", "CDL.Reals.MultiMin"] {
        assert_eq!(range(class_path, "nin"), ["nin >= 0", "nin <= 1048576"]);
        let load =
            |nin| Engine::new().load_cxf(&one_block(class_path, &[("nin", whole(nin))], None));
        assert!(load(1).is_ok(), "{class_path}");
        let error = load(0).expect_err("refused");
        assert!(
            matches!(error, OcError::CheckedLoad { .. }),
            "{class_path}: {error}"
        );
    }
}

/// Whether a load of one block of the class with these parameters reports a range warning.
fn warns(class_path: &str, table: &[(&str, Value)]) -> bool {
    let (report, _) = Engine::new()
        .load_cxf(&one_block(class_path, table, None))
        .unwrap_or_else(|error| panic!("{class_path} {table:?}: {error}"));
    report
        .warnings
        .iter()
        .any(|warning| warning.code == DiagCode::ParameterOutOfRange)
}

pub(crate) fn real(value: f64) -> Value {
    Value::Real(value)
}

/// The next `f64` toward negative infinity of a positive finite value.
pub(crate) fn below(value: f64) -> f64 {
    f64::from_bits(value.to_bits() - 1)
}

/// The next `f64` toward positive infinity of a positive finite value.
pub(crate) fn above(value: f64) -> f64 {
    f64::from_bits(value.to_bits() + 1)
}

#[test]
fn a_bound_line_is_the_bound_the_class_rules_enforce() {
    // `Ti >= 1e-13`: inclusive.
    assert_eq!(range("CDL.Reals.PID", "Ti"), ["Ti >= 1e-13"]);
    assert!(accepted("CDL.Reals.PID", &[("Ti", real(1e-13))]));
    assert!(!accepted("CDL.Reals.PID", &[("Ti", real(below(1e-13)))]));

    // `width <= 1.0`: inclusive.
    let pulse = "CDL.Reals.Sources.Pulse";
    assert!(range(pulse, "width").contains(&"width <= 1.0".to_owned()));
    let period = ("period", real(1.0));
    assert!(accepted(pulse, &[period.clone(), ("width", real(1.0))]));
    assert!(!accepted(
        pulse,
        &[period.clone(), ("width", real(above(1.0)))]
    ));

    // `delta > 0.0`: exclusive. `delta >= 1e-5` beside it: inclusive.
    let average = "CDL.Reals.MovingAverage";
    assert_eq!(
        range(average, "delta"),
        ["delta > 0.0", "delta >= 1e-5 (not part of the catalog tag)"]
    );
    assert!(!accepted(average, &[("delta", real(0.0))]));
    assert!(!accepted(average, &[("delta", real(below(1e-5)))]));
    assert!(accepted(average, &[("delta", real(1e-5))]));

    // `pAtm > 0.0 and finite`: exclusive, and infinity is refused.
    let enthalpy = "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi";
    assert_eq!(range(enthalpy, "pAtm"), ["pAtm > 0.0 and finite"]);
    assert!(!accepted(enthalpy, &[("pAtm", real(0.0))]));
    assert!(!accepted(enthalpy, &[("pAtm", real(f64::INFINITY))]));
    assert!(accepted(enthalpy, &[("pAtm", real(f64::MIN_POSITIVE))]));
    assert!(accepted(enthalpy, &[("pAtm", real(f64::MAX))]));

    // `shift is finite`: any finite value, no infinity, no NaN.
    let trigger = "CDL.Logical.Sources.SampleTrigger";
    assert_eq!(range(trigger, "shift"), ["shift is finite"]);
    for (shift, expected) in [
        (-1e300, true),
        (0.0, true),
        (f64::MAX, true),
        (f64::INFINITY, false),
        (f64::NEG_INFINITY, false),
        (f64::NAN, false),
    ] {
        let table = [period.clone(), ("shift", real(shift))];
        assert_eq!(accepted(trigger, &table), expected, "{shift}");
    }

    // `yearRef >= 2010` and `yearRef <= 2031`: both inclusive.
    let calendar = "CDL.Reals.Sources.CalendarTime";
    assert_eq!(
        range(calendar, "yearRef"),
        ["yearRef >= 2010", "yearRef <= 2031"]
    );
    let zero_time = enumeration_types()
        .find(|row| row.class_path == "CDL.Types.ZeroTime")
        .and_then(|row| row.id)
        .expect("the ZeroTime enumeration");
    let custom = Value::Enum {
        class: zero_time,
        ordinal: 3,
    };
    for (year, expected) in [(2009, false), (2010, true), (2031, true), (2032, false)] {
        let table = [
            ("zerTim", custom.clone()),
            ("yearRef", Value::Integer(year)),
        ];
        assert_eq!(accepted(calendar, &table), expected, "{year}");
    }
}

#[test]
fn a_relation_line_is_the_relation_the_class_rules_enforce() {
    // `uLow <= uHigh`: equal is accepted, crossed is refused.
    let hysteresis = "CDL.Reals.Hysteresis";
    assert_eq!(
        range(hysteresis, "uHigh"),
        ["uLow <= uHigh", "uLow == uHigh warns"]
    );
    let table = |low: f64, high: f64| [("uLow", real(low)), ("uHigh", real(high))];
    assert!(accepted(hysteresis, &table(0.0, 1.0)));
    assert!(accepted(hysteresis, &table(1.0, 1.0)));
    assert!(!accepted(hysteresis, &table(above(1.0), 1.0)));

    // `0.001 <= h * n <= 0.5`: inclusive at both ends.
    let stage = "CDL.Integers.Stage";
    assert_eq!(range(stage, "h"), ["0.001 <= h * n <= 0.5"]);
    assert!(range(stage, "n").contains(&"0.001 <= h * n <= 0.5".to_owned()));
    let table = |n: i64, h: f64| {
        [
            ("n", Value::Integer(n)),
            ("holdDuration", real(1.0)),
            ("h", real(h)),
        ]
    };
    assert!(accepted(stage, &table(2, 0.25)));
    assert!(!accepted(stage, &table(2, above(0.25))));
    assert!(accepted(stage, &table(1, 0.001)));
    assert!(!accepted(stage, &table(1, below(0.001))));
    // The engine divides the limits by `n`. A product that rounds to one does not let `h` in.
    for (n, count) in [(5, 5.0), (3, 3.0)] {
        let (least, most) = (0.001 / count, 0.5 / count);
        assert!(accepted(stage, &table(n, least)) && accepted(stage, &table(n, most)));
        assert!(!accepted(stage, &table(n, below(least))));
        assert!(!accepted(stage, &table(n, above(most))));
    }
    assert!(below(0.001 / 5.0) * 5.0 >= 0.001 && above(0.5 / 3.0) * 3.0 <= 0.5);

    // `nin * nout <= 1048576`: inclusive. (`MatrixGain` carried this bound on `nout * nin` until
    // issue #773; its counts are now `K`'s shape, and the replicator carries the product rule.)
    let replicator = "CDL.Routing.RealVectorReplicator";
    assert!(range(replicator, "nout").contains(&"nin * nout <= 1048576".to_owned()));
    let table =
        |nin: i64, nout: i64| [("nin", Value::Integer(nin)), ("nout", Value::Integer(nout))];
    assert!(accepted(replicator, &table(1024, 1024)));
    assert!(!accepted(replicator, &table(1024, 1025)));

    // `1 <= extract_<i> <= nin`: inclusive at both ends, for every element.
    let extract = "CDL.Routing.BooleanExtractSignal";
    assert_eq!(range(extract, "extract"), ["1 <= extract_<i> <= nin"]);
    let table = |element: i64| {
        [
            ("nin", Value::Integer(3)),
            ("nout", Value::Integer(1)),
            ("extract_1", Value::Integer(element)),
        ]
    };
    for (element, expected) in [(0, false), (1, true), (3, true), (4, false)] {
        assert_eq!(accepted(extract, &table(element)), expected, "{element}");
    }

    // `the number of true msk_<i> == nout`.
    let filter = "CDL.Routing.BooleanVectorFilter";
    assert_eq!(range(filter, "msk"), ["the number of true msk_<i> == nout"]);
    let table = |nout: i64, first: bool| {
        [
            ("nin", Value::Integer(2)),
            ("nout", Value::Integer(nout)),
            ("msk_1", Value::Boolean(first)),
            ("msk_2", Value::Boolean(true)),
        ]
    };
    assert!(accepted(filter, &table(2, true)));
    assert!(accepted(filter, &table(1, false)));
    assert!(!accepted(filter, &table(1, true)));
    assert!(!accepted(filter, &table(2, false)));
}

#[test]
fn a_warns_line_is_the_case_the_engine_warns_about_and_still_loads() {
    // `uLow == uHigh warns`.
    let table = |low: f64, high: f64| [("uLow", real(low)), ("uHigh", real(high))];
    assert!(warns("CDL.Reals.Hysteresis", &table(1.0, 1.0)));
    assert!(!warns("CDL.Reals.Hysteresis", &table(1.0, above(1.0))));

    // `debounce > feedbackDelay warns`: equal does not.
    let proof = "CDL.Logical.Proof";
    assert_eq!(range(proof, "debounce"), ["debounce > feedbackDelay warns"]);
    let table =
        |debounce: f64, delay: f64| [("debounce", real(debounce)), ("feedbackDelay", real(delay))];
    assert!(warns(proof, &table(above(1.0), 1.0)));
    assert!(!warns(proof, &table(1.0, 1.0)));
    assert!(!warns(proof, &table(0.5, 1.0)));

    // `period < 2.0 * minTruFalHol warns`: equal does not.
    let pulse = "CDL.Logical.VariablePulse";
    assert_eq!(
        range(pulse, "period"),
        [
            "period < 2.0 * minTruFalHol warns",
            "minTruFalHol left out is checked as 0.01 * period (not part of the catalog tag)"
        ]
    );
    let table = |period: f64, hold: f64| [("period", real(period)), ("minTruFalHol", real(hold))];
    assert!(warns(pulse, &table(below(1.0), 0.5)));
    assert!(!warns(pulse, &table(1.0, 0.5)));
    assert!(!warns(pulse, &table(2.0, 0.5)));
}

#[test]
fn the_ranges_of_two_classes_with_the_same_rules_are_the_same_lines() {
    // PID and PIDWithReset share their rules; a per-class cache or a stale join would differ.
    let mut by_class: BTreeMap<&str, Vec<Vec<String>>> = BTreeMap::new();
    for class_path in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        for parameter in ["k", "Ti", "Td", "r", "yMax", "yMin", "Ni", "Nd", "xi_start"] {
            by_class
                .entry(class_path)
                .or_default()
                .push(range(class_path, parameter));
        }
    }
    assert_eq!(
        by_class["CDL.Reals.PID"],
        by_class["CDL.Reals.PIDWithReset"]
    );
    assert!(range("CDL.Reals.PID", "xi_start").is_empty());
}
