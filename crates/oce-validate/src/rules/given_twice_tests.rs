//! A parameter given twice has the finding `duplicate-parameter`, and no other error rests on its
//! value (issue #1458).

use std::collections::BTreeSet;
use std::slice::from_ref;
use std::sync::Arc;

use oce_blocks::{ParamNameTemplate, catalog, class_parameters};
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockId, BlockInstance, EnumClassId, ParamTable, Value};

use super::check_block;
use crate::findings::Findings;

const PULSE: &str = "CDL.Logical.VariablePulse";
const LIMITER: &str = "CDL.Reals.Limiter";
const SLEW: &str = "CDL.Reals.LimitSlewRate";
const SUM: &str = "CDL.Reals.MultiSum";
const TABLE: &str = "CDL.Integers.Sources.TimeTable";
const PID: &str = "CDL.Reals.PID";

type Given<'a> = (&'a str, Value);
/// A class, the values beside a parameter given twice, its two values, and the codes expected.
type Case<'a> = (&'a str, &'a [Given<'a>], [Given<'a>; 2], &'a [&'a str]);

fn real(name: &str, number: f64) -> Given<'_> {
    (name, Value::Real(number))
}

fn integer(name: &str, number: i64) -> Given<'_> {
    (name, Value::Integer(number))
}

/// The type of controller with this number.
fn mode(ordinal: u32) -> Given<'static> {
    let class = EnumClassId::SIMPLE_CONTROLLER;
    ("controllerType", Value::Enum { class, ordinal })
}

/// What the check says about a block of `class` with `values`.
fn findings(class: &str, values: &[Given<'_>]) -> Vec<Diagnostic> {
    let values = values.iter();
    let values = values.map(|(name, value)| (Arc::from(*name), value.clone()));
    let block = BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(class),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable {
            values: values.collect(),
        },
        decl_order: 0,
        instance_iri: Some(Arc::from("urn:test:block")),
    };
    let mut found = Findings::default();
    check_block(&block, oce_blocks::PARAM_LIMITS, &mut found);
    found.to_vec()
}

/// The code of each finding, with `warning` before that of a warning.
fn codes(class: &str, values: &[Given<'_>]) -> Vec<String> {
    let code = |found: &Diagnostic| match found.is_error() {
        true => found.code.as_str().to_owned(),
        false => format!("warning {}", found.code.as_str()),
    };
    findings(class, values).iter().map(code).collect()
}

/// The codes about a block with `beside`, and with `first` and `second` for one parameter in both
/// orders, which must give the same.
fn codes_in_both_orders<'a>(
    class: &str,
    beside: &[Given<'a>],
    [first, second]: [Given<'a>; 2],
) -> Vec<String> {
    let with = |pair: [&Given<'a>; 2]| {
        let given = beside.iter().chain(pair);
        codes(class, &given.cloned().collect::<Vec<_>>())
    };
    let found = with([&first, &second]);
    assert_eq!(found, with([&second, &first]), "{class} {first:?}");
    found
}

const TWICE: &str = "duplicate-parameter";
const RANGE: &str = "parameter-out-of-range";
const KIND: &str = "parameter-kind-mismatch";
const NOT_FINITE: &str = "non-finite-parameter";

/// The three cases of the issue come first. Each value has an error where it is given once.
#[test]
fn an_error_about_the_value_goes_wherever_the_check_finds_it() {
    let bottom = || vec![real("uMin", 0.0)];
    for (class, beside, wrong, code) in [
        (
            PULSE,
            vec![real("period", 4.0)],
            real("minTruFalHol", 1e308),
            NOT_FINITE,
        ),
        (
            PULSE,
            vec![real("period", 4.0)],
            real("minTruFalHol", -1.0),
            RANGE,
        ),
        // Two values are worked out from the rate, and one of them overflows.
        (SLEW, vec![], real("raisingSlewRate", 1e308), NOT_FINITE),
        // The `Td` that is worked out from this rate is below its limit.
        (SLEW, vec![], real("raisingSlewRate", 1e-17), RANGE),
        (LIMITER, bottom(), real("uMax", f64::NAN), NOT_FINITE),
        // Another kind, an Integer that no Real holds, and a number that names no member.
        (LIMITER, bottom(), ("uMax", Value::Boolean(true)), KIND),
        (LIMITER, bottom(), integer("uMax", (1 << 53) + 1), RANGE),
        (PID, vec![], mode(9), RANGE),
    ] {
        let once = [&beside[..], from_ref(&wrong)].concat();
        assert_eq!(codes(class, &once), [code], "{once:?}");
        let twice = [&beside[..], &[wrong.clone(), wrong.clone()]].concat();
        assert_eq!(codes(class, &twice), [TWICE], "{twice:?}");
        // Beside a sound value the answer does not depend on which of the two comes first.
        let sound = match wrong.0 {
            "controllerType" => mode(1),
            name => real(name, 1.0),
        };
        assert_eq!(
            codes_in_both_orders(class, &beside, [wrong, sound]),
            [TWICE]
        );
    }
}

/// A rule that compares the value with another parameter says nothing, whichever of the two is given
/// twice, and an error about the other one alone stays.
#[test]
fn a_comparison_with_a_parameter_given_twice_raises_no_error() {
    let crossed = [real("uMin", 3.0), real("uMax", 1.0)];
    assert_eq!(codes(LIMITER, &crossed), [RANGE]);
    let [bottom, top] = crossed;
    let sound = [real("uMin", 0.0), real("uMax", 4.0)];
    assert_eq!(
        codes_in_both_orders(LIMITER, from_ref(&bottom), [top.clone(), sound[1].clone()]),
        [TWICE]
    );
    assert_eq!(
        codes_in_both_orders(LIMITER, from_ref(&top), [bottom, sound[0].clone()]),
        [TWICE]
    );

    // The quotient of `Td` and `Nd`, one of them left out, and the other one wrong by itself.
    let derivative = |nd: f64| [mode(4), real("Nd", nd)];
    assert_eq!(codes(PID, &[mode(4), real("Td", 1e-13)]), [RANGE]);
    assert_eq!(
        codes_in_both_orders(PID, &[mode(4)], [real("Td", 1e-13), real("Td", 1.0)]),
        [TWICE]
    );
    let nd = findings(
        PID,
        &[&derivative(-1.0)[..], &[real("Td", 1e-13), real("Td", 1.0)]].concat(),
    );
    assert_eq!(nd.len(), 2, "{nd:?}");
    assert!(nd[1].message.starts_with("parameter `Nd`"), "{nd:?}");
}

/// The names are compared before any value is judged. With a value that is not finite, the class
/// rules still wait for the whole block, as they do where it is given once.
#[test]
fn a_value_that_is_not_finite_still_holds_back_the_class_rules() {
    let wrong_k = real("k", -1.0);
    assert_eq!(codes(PID, from_ref(&wrong_k)), [RANGE]);
    for wrong in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let pair = [real("Td", wrong), real("Td", 1.0)];
        assert_eq!(codes_in_both_orders(PID, from_ref(&wrong_k), pair), [TWICE]);
    }
    let finite = [real("Td", 1.0), real("Td", 2.0)];
    assert_eq!(
        codes_in_both_orders(PID, &[wrong_k], finite),
        [TWICE, RANGE]
    );
}

/// Where the length is given twice, no element is past it. An element of another kind is wrong at
/// each length.
#[test]
fn a_length_given_twice_refuses_no_element_for_its_index() {
    let lengths = || [integer("nin", 2), integer("nin", 3)];
    let beside = [real("k_1", 1.0), real("k_3", 1.0), real("k_9", 1.0)];
    assert_eq!(
        codes(SUM, &[&beside[..], &[integer("nin", 2)]].concat()),
        [RANGE; 2]
    );
    assert_eq!(codes_in_both_orders(SUM, &beside, lengths()), [TWICE]);
    for name in ["k_1", "k_3", "k_9"] {
        let wrong = [(name, Value::Boolean(true))];
        assert_eq!(
            codes_in_both_orders(SUM, &wrong, lengths()),
            [TWICE, RANGE],
            "{name}"
        );
        let other = [integer("nin", 2), ("nin", Value::Boolean(true))];
        assert_eq!(
            codes_in_both_orders(SUM, &wrong, other),
            [TWICE, RANGE],
            "{name}"
        );
    }

    // Nor one that no length holds.
    for name in ["k_0", "k_99999999999999999999999"] {
        let once = [real(name, 1.0), integer("nin", 2)];
        assert_eq!(codes(SUM, &once), [RANGE], "{name}");
        let beside = [real(name, 1.0)];
        assert_eq!(codes_in_both_orders(SUM, &beside, lengths()), [TWICE]);
    }

    // A selector has a length and an upper limit, and each element left out is its own index.
    let selector = "CDL.Routing.RealExtractSignal";
    let beside = [integer("extract_1", 9)];
    let given = |nin, nout| [&beside[..], &[integer("nin", nin), integer("nout", nout)]].concat();
    assert_eq!(
        codes(selector, &given(2, 3)),
        [RANGE; 2],
        "9, and a third element"
    );
    let nin = [integer("nin", 2), integer("nin", 3)];
    let nout = [integer("nout", 3), integer("nout", 1)];
    let with = |more| [&beside[..], &[more]].concat();
    assert_eq!(
        codes_in_both_orders(selector, &with(integer("nout", 3)), nin),
        [TWICE]
    );
    // Above `nin`, 9 is wrong at each length.
    assert_eq!(
        codes_in_both_orders(selector, &with(integer("nin", 2)), nout),
        [TWICE, RANGE]
    );
}

/// One element given twice says nothing about the others, and the count of a mask rests on each of
/// its members and on no element past them.
#[test]
fn an_element_given_twice_leaves_the_errors_about_the_others() {
    let pair = [("k_2", Value::Boolean(true)), real("k_2", 1.0)];
    let beside = [
        integer("nin", 3),
        ("k_1", Value::Boolean(true)),
        real("k_4", 1.0),
    ];
    assert_eq!(
        codes_in_both_orders(SUM, &beside, pair),
        [TWICE, RANGE, RANGE]
    );

    let mask = "CDL.Routing.RealVectorFilter";
    let member = |name, value| (name, Value::Boolean(value));
    let beside = [
        integer("nin", 3),
        integer("nout", 1),
        member("msk_1", true),
        member("msk_2", true),
    ];
    assert_eq!(codes(mask, &beside), [RANGE], "three members are true");
    let third = [member("msk_3", true), member("msk_3", false)];
    assert_eq!(codes_in_both_orders(mask, &beside, third), [TWICE]);
    let past = [member("msk_4", true), member("msk_4", false)];
    assert_eq!(
        codes_in_both_orders(mask, &beside, past),
        [TWICE, RANGE, RANGE, RANGE]
    );
    for (name, one, other) in [("nin", 3, 2), ("nout", 1, 2)] {
        let rest: Vec<_> = beside
            .iter()
            .filter(|(given, _)| *given != name)
            .cloned()
            .collect();
        let pair = [integer(name, one), integer(name, other)];
        assert_eq!(codes_in_both_orders(mask, &rest, pair), [TWICE], "{name}");
    }
}

/// Each error of an array or a table rests on what it was read from: an element of another kind on that
/// element, a selector on the number of inputs too, and a missing cell or an index on no value.
#[test]
fn an_error_of_an_array_rests_on_the_values_it_was_read_from() {
    let boolean = |name| (name, Value::Boolean(true));
    let table = "CDL.Reals.Sources.TimeTable";
    let cells = [
        real("table_1_1", 0.0),
        real("table_1_2", 1.0),
        real("table_2_1", 1.0),
        real("table_2_2", 1.0),
    ];
    let times = [cells[0].clone(), cells[2].clone()];
    let mask = [integer("nin", 2), integer("nout", 1)];
    let selector = "CDL.Routing.RealExtractSignal";
    let cases: [Case<'_>; 7] = [
        (
            "CDL.Reals.MatrixGain",
            &[],
            [boolean("K_1_1"), real("K_1_1", 1.0)],
            &[TWICE],
        ),
        (
            table,
            &cells,
            [boolean("offset_1"), real("offset_1", 1.0)],
            &[TWICE],
        ),
        // The table has one output, so each of the two is past the offsets.
        (
            table,
            &cells,
            [real("offset_2", 2.0), real("offset_2", 1.0)],
            &[TWICE, RANGE, RANGE],
        ),
        // `table_2_2` is missing.
        (
            table,
            &times,
            [real("table_1_2", 2.0), real("table_1_2", 1.0)],
            &[TWICE, RANGE],
        ),
        (
            "CDL.Routing.RealVectorFilter",
            &mask,
            [real("msk_1", 1.0), boolean("msk_1")],
            &[TWICE],
        ),
        // A selector of 0 is too small for every `nin`, and its error goes with those that rest on
        // `nin`. Open question to the planning project (review of #1505): does an error stay that is
        // true for every value of the parameter given twice? If so, this row gets `RANGE`.
        (
            selector,
            &[integer("nout", 1), integer("extract_1", 0)],
            [integer("nin", 2), integer("nin", 3)],
            &[TWICE],
        ),
        (
            selector,
            &[integer("nout", 1), boolean("extract_1")],
            [integer("nin", 2), boolean("nin")],
            &[TWICE, RANGE],
        ),
    ];
    for (class, beside, pair, expected) in cases {
        let label = format!("{class} {pair:?}");
        assert_eq!(
            codes_in_both_orders(class, beside, pair),
            expected,
            "{label}"
        );
    }
}

/// A table is compared row by row. A time given twice is compared with no other, and the rows after it
/// still are.
#[test]
fn a_cell_of_a_table_given_twice_leaves_the_errors_about_the_other_rows() {
    let cells = |times: [f64; 4]| -> Vec<Given<'_>> {
        let names = ["table_1_1", "table_2_1", "table_3_1", "table_4_1"];
        let levels = ["table_1_2", "table_2_2", "table_3_2", "table_4_2"];
        let times = names.into_iter().zip(times);
        let times = times.map(|(name, time)| real(name, time));
        times
            .chain(levels.map(|name| real(name, 1.0)))
            .chain([real("period", 9.0)])
            .collect()
    };
    let without = |values: Vec<Given<'static>>, name: &str| -> Vec<Given<'static>> {
        values
            .into_iter()
            .filter(|(given, _)| *given != name)
            .collect()
    };
    let falls = |found: &[Diagnostic], row: usize| {
        let text = format!("row {row} is before row {}", row - 1);
        found
            .iter()
            .filter(|found| found.message.contains(&text))
            .count()
    };
    let second = [real("table_2_1", 7.0), real("table_2_1", 1.0)];
    for (times, expected) in [([0.0, 0.0, 3.0, 4.0], 0), ([0.0, 0.0, 3.0, 2.0], 1)] {
        let beside = without(cells(times), "table_2_1");
        let found = codes_in_both_orders(TABLE, &beside, second.clone());
        assert_eq!(found.len(), 1 + expected, "{found:?}");
        let found = findings(TABLE, &[&beside[..], &second].concat());
        assert_eq!(falls(&found, 4), expected, "{found:?}");
    }
    // The first time is not 0 at any scale. The other errors rest on the scale or on the period.
    let late = cells([1.0, 5.0, 4.0, 20.0]);
    assert_eq!(codes(TABLE, &late), [RANGE; 3]);
    let scales = [real("timeScale", 1.0), real("timeScale", -1.0)];
    assert_eq!(codes_in_both_orders(TABLE, &late, scales), [TWICE, RANGE]);
    let periods = [real("period", 9.0), real("period", 99.0)];
    let late = without(late, "period");
    assert_eq!(
        codes_in_both_orders(TABLE, &late, periods),
        [TWICE, RANGE, RANGE]
    );
    // A level that is no Integer, one above 2^53 in either kind of number, and one of another kind.
    let sound = without(cells([0.0, 1.0, 2.0, 3.0]), "table_3_2");
    for other in [
        Value::Real(0.5),
        Value::Real(1e300),
        Value::Integer((1 << 53) + 2),
        Value::Boolean(true),
    ] {
        let once = [&sound[..], &[("table_3_2", other.clone())]].concat();
        assert_eq!(codes(TABLE, &once), [RANGE], "{other:?}");
        let pair = [("table_3_2", other), real("table_3_2", 1.0)];
        assert_eq!(codes_in_both_orders(TABLE, &sound, pair), [TWICE]);
    }
}

/// A warning is about a block that runs, and this rule neither adds one nor takes one away.
#[test]
fn a_warning_stays() {
    let equal = [real("uMin", 1.0), real("uMax", 1.0)];
    assert_eq!(codes(LIMITER, &equal), ["warning parameter-out-of-range"]);
    let twice = [&equal[..], &[real("uMax", 1.0)]].concat();
    assert_eq!(
        codes(LIMITER, &twice),
        [TWICE, "warning parameter-out-of-range"]
    );
    // The warning silences nothing: `-1` is an error of its own.
    let short = [
        real("period", 1.0),
        real("minTruFalHol", 0.8),
        real("amplitude", 1.0),
    ];
    assert_eq!(
        codes(PULSE, &short),
        ["unknown-parameter", "warning parameter-out-of-range"]
    );
}

/// What the class says about a name is true of both values.
#[test]
fn an_error_about_the_name_stays() {
    for (class, name, code) in [
        (LIMITER, "uMaximum", "unknown-parameter"),
        (SUM, "k_01", "non-canonical-element-name"),
        ("CDL.Reals.MatrixGain", "K_0_1", RANGE),
        ("CDL.Reals.MatrixGain", "K_x", RANGE),
    ] {
        let found = codes(class, &[real(name, 1.0), real(name, 2.0)]);
        assert_eq!(
            found.iter().filter(|found| *found == TWICE).count(),
            1,
            "{found:?}"
        );
        assert_eq!(
            found.iter().filter(|found| *found == code).count(),
            2,
            "{class}: {found:?}"
        );
    }
}

/// Every parameter of every class, given twice, alone and beside each other one with a wrong value. An
/// error beside `duplicate-parameter` is one that a block with either value has, and an error that both
/// have is missing only where it speaks of that parameter.
#[test]
fn in_every_class_the_errors_left_are_those_that_both_values_have() {
    let values = |name: &'static str| {
        [
            Value::Real(-1.0),
            Value::Real(1e308),
            Value::Real(1e-17),
            Value::Integer(2),
            Value::Boolean(true),
        ]
        .map(|value| (name, value))
    };
    let errors = |class: &str, values: &[Given<'_>]| -> BTreeSet<String> {
        let found = findings(class, values).into_iter();
        let found = found.filter(Diagnostic::is_error);
        let found = found.filter(|found| found.code != DiagCode::DuplicateParameter);
        found.map(|found| found.message).collect()
    };
    let (mut kept, mut dropped) = (0, 0);
    for class in catalog().iter().map(|entry| entry.class_path) {
        let parameters = class_parameters(class).expect("registered");
        let scalars = parameters.iter().map(|parameter| parameter.name);
        let scalars: Vec<_> = scalars
            .filter(|name| ParamNameTemplate::parse(name).rank() == 0)
            .collect();
        for name in &scalars {
            let others = scalars.iter().filter(|other| *other != name);
            let others = others.flat_map(|other| {
                [Value::Real(-1.0), Value::Real(1e308), Value::Boolean(true)]
                    .map(|value| vec![(*other, value)])
            });
            for beside in others.chain([Vec::new()]) {
                let given = |pair: &[Given<'static>]| errors(class, &[&beside[..], pair].concat());
                let values = values(name);
                for (at, first) in values.iter().enumerate() {
                    for second in &values[at + 1..] {
                        let label = format!("{class} {beside:?} {first:?} {second:?}");
                        let twice = given(&[first.clone(), second.clone()]);
                        assert_eq!(twice, given(&[second.clone(), first.clone()]), "{label}");
                        let (one, two) = (given(from_ref(first)), given(from_ref(second)));
                        let both: BTreeSet<_> = one.intersection(&two).cloned().collect();
                        assert!(
                            twice.is_subset(&both),
                            "{label}: {twice:?} and not {both:?}"
                        );
                        let gone = both.difference(&twice);
                        for gone in gone {
                            assert!(gone.contains(&format!("`{name}`")), "{label}: {gone}");
                            dropped += 1;
                        }
                        kept += twice.len();
                    }
                }
            }
        }
    }
    assert!(
        kept > 5_000 && dropped > 500,
        "{kept} kept, {dropped} dropped"
    );
}
