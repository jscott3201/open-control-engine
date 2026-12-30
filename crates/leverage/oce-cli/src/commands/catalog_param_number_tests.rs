//! A `--param` number against a sequence that holds the same text (issues #534 and #1506): taken by
//! one exactly when it is taken by the other, and with the same bits.
//!
//! The oracle is the whole way of an author's file: the text form, both validation stages, the
//! emitter and a load. The value compared is the one the loaded engine holds.

use oce_api::{Engine, Value, class_metadata, class_ports};

use super::*;

/// The number forms, whole numbers at and around 2^53, 2^63 and 2^64 above all, each also tried with the signs of [`SIGNS`].
const BODIES: &[&str] = &[
    // Spellings.
    "0",
    "3",
    "10",
    "007",
    "00",
    "0.0",
    "1.0",
    "1.",
    ".5",
    "0.5",
    "00.5",
    "1.5e3",
    "1e3",
    "1E+3",
    "1e-3",
    "1e03",
    "0e0",
    "1e",
    "1e+",
    "1.e3",
    "e3",
    "1.5.2",
    "1_000",
    "0x10",
    "3s",
    "",
    ".",
    "\u{663}",
    "nan",
    "NaN",
    "inf",
    "infinity", // Around 2^53.
    "9007199254740991",
    "9007199254740992",
    "9007199254740993",
    "9007199254740994",
    "9007199254740992.0",
    "9007199254740993.0",
    "9007199254740993e0",
    "9.007199254740993e15",
    "9.007199254740993E+15",
    "90071992547409930e-1",
    // 2^53 from the other side, and a power of ten a binary64 holds exactly.
    "1000000000000000",
    "10000000000000000",
    "1e16",
    "18014398509481984",
    // Around 2^63.
    "9223372036854775807",
    "9223372036854775808",
    "9223372036854775809",
    "9223372036854775807.0",
    "9223372036854775808.0",
    "9223372036854775808e0",
    "9.223372036854775808e18",
    // Around 2^64.
    "18446744073709551615",
    "18446744073709551616",
    "18446744073709551617",
    "18446744073709551616.0",
    "18446744073709551616e0",
    "1.8446744073709551616e19",
    // Beyond, up to the edges of a binary64.
    "100000000000000000000000000000000000000000",
    "100000000000000000000000000000000000000000.0",
    "1e41",
    "1.7976931348623157e308",
    "1.7976931348623159e308",
    "1e308",
    "1e309",
    "1e999",
    "2.2250738585072014e-308",
    "5e-324",
    "2e-324",
    "1e-999",
    "0.1",
    "0.30000000000000004",
    "0.1000000000000000055511151231257827",
    "123456789.123456789",
    "4.35",
];

const SIGNS: [&str; 5] = ["", "-", "+", "--", "-+"];

/// A block with one parameter that takes any finite number of its type.
struct Slot {
    class: &'static str,
    /// The other `--param` values, as the option takes them.
    beside: &'static [&'static str],
    /// The parameter as `--param` names it.
    param: &'static str,
    /// The assignments of a sequence, with `{}` for the number.
    assigned: &'static str,
    /// The kind of the block's output `y`, and its port name.
    output: (&'static str, &'static str),
    /// The input that a sum of one element needs, declared and wired; empty for a source.
    input: (&'static str, &'static str),
}

const SLOTS: [Slot; 5] = [
    Slot {
        class: "CDL.Reals.Sources.Constant",
        beside: &[],
        param: "k",
        assigned: "k = {}",
        output: ("Real", "y"),
        input: ("", ""),
    },
    Slot {
        class: "CDL.Integers.Sources.Constant",
        beside: &[],
        param: "k",
        assigned: "k = {}",
        output: ("Integer", "y"),
        input: ("", ""),
    },
    // An element of a Real and of an Integer array, and a cell of a table.
    Slot {
        class: "CDL.Reals.MultiSum",
        beside: &["nin=1"],
        param: "k_1",
        assigned: "nin = 1, k = [{}]",
        output: ("Real", "y"),
        input: ("in u : Real\n", "u -> c.u_1\n"),
    },
    Slot {
        class: "CDL.Integers.MultiSum",
        beside: &["nin=1"],
        param: "k_1",
        assigned: "nin = 1, k = [{}]",
        output: ("Integer", "y"),
        input: ("in u : Integer\n", "u -> c.u_1\n"),
    },
    Slot {
        class: "CDL.Reals.Sources.TimeTable",
        beside: &["table_1_1=0"],
        param: "table_1_2",
        assigned: "table = [[0, {}]]",
        output: ("Real", "y_1"),
        input: ("", ""),
    },
];

/// The value's kind and bits.
fn bits(value: &Value) -> (&'static str, u64) {
    match value {
        Value::Real(v) => ("Real", v.to_bits()),
        Value::Integer(v) => ("Integer", v.cast_unsigned()),
        other => panic!("not a number: {other:?}"),
    }
}

/// The value a load gives the parameter in a sequence that holds `text`; `None` when any step of
/// the way refuses it.
fn loaded(slot: &Slot, text: &str) -> Option<(&'static str, u64)> {
    // The text form reads a space around a number as layout, which is no part of the number.
    if text.trim() != text {
        return None;
    }
    let ((kind, port), (declared, wired)) = (slot.output, slot.input);
    let written = format!(
        "sequence s\nderived_from none\n{declared}out y : {kind}\nblock c = {}({})\n{wired}c.{port} -> y\n",
        slot.class,
        slot.assigned.replace("{}", text)
    );
    let sequence = oce_author::parse_text(&written).ok()?;
    if !oce_author::validate(&sequence).is_empty() {
        return None;
    }
    let cxf = oce_author::emit(&sequence, &oce_author::EmitOptions::new()).ok()?;
    let mut engine = Engine::new();
    let (report, _) = engine.load_cxf(&cxf).ok()?;
    assert!(report.warnings.is_empty(), "{written}");
    let end = format!("c.{}", slot.param);
    let found: Vec<_> = engine
        .params()
        .iter()
        .filter(|(path, _, _)| path.ends_with(&end))
        .map(|(_, value, _)| bits(&value))
        .collect();
    assert_eq!(found.len(), 1, "{end} in {written}");
    found.first().copied()
}

/// The value `--param` gives the parameter; `None` when the option or the class rules refuse it.
fn given(slot: &Slot, text: &str) -> Option<(&'static str, u64)> {
    let meta = class_metadata()
        .iter()
        .find(|meta| meta.class_path == slot.class)
        .expect("a registered class");
    let mut params: Vec<String> = slot.beside.iter().map(|&param| param.to_owned()).collect();
    params.push(format!("{}={text}", slot.param));
    let table = parse_params(meta, &params).ok()?;
    let borrowed: Vec<(&str, Value)> = table
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    class_ports(slot.class, &borrowed).ok()?;
    table.last().map(|(_, value)| bits(value))
}

#[test]
fn a_number_is_taken_exactly_where_a_sequence_takes_it_and_with_the_same_bits() {
    let mut differences = Vec::new();
    for slot in &SLOTS {
        let (mut taken, mut refused) = (0, 0);
        for body in BODIES {
            for sign in SIGNS {
                let text = format!("{sign}{body}");
                let (option, sequence) = (given(slot, &text), loaded(slot, &text));
                if option != sequence {
                    differences.push(format!(
                        "{} {}={text}: --param {option:x?}, a sequence {sequence:x?}",
                        slot.class, slot.param
                    ));
                }
                if option.is_some() {
                    taken += 1
                } else {
                    refused += 1
                }
            }
        }
        // Both answers were seen often enough to compare.
        assert!(
            taken >= 20 && refused >= 200,
            "{}: {taken} {refused}",
            slot.class
        );
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// The two finds of issue #1506 and their neighbours, by value.
#[test]
fn a_whole_number_a_real_may_round_is_refused_and_its_neighbours_are_not() {
    let real = |text| real_number(text).map(f64::to_bits);
    let most = 9_007_199_254_740_992.0_f64;
    assert_eq!(real("9007199254740992"), Some(most.to_bits()));
    assert_eq!(real("-9007199254740992"), Some((-most).to_bits()));
    // Written as a Real the rounding is the author's, as in a sequence.
    assert_eq!(real("9007199254740993.0"), Some(most.to_bits()));
    for refused in [
        "9007199254740993",
        "-9007199254740993",
        // Exact as a binary64, and refused all the same: a sequence draws the line at 2^53.
        "9007199254740994",
        "9223372036854775807",
        "-9223372036854775808",
        "9223372036854775808",
        "18446744073709551616",
    ] {
        assert_eq!(real(refused), None, "{refused}");
        let hint = number_hint(ValueType::Real, refused);
        assert!(hint.contains("2^53"), "{refused}: {hint}");
    }
    // An Integer has no sign on its zero; a Real has.
    assert_eq!(real("-0"), Some(0.0_f64.to_bits()));
    assert_eq!(real("-0.0"), Some((-0.0_f64).to_bits()));
}

#[test]
fn a_refusal_explains_the_number_only_when_it_looks_like_a_good_one() {
    for (value_type, text) in [
        (ValueType::Integer, "+3"),
        (ValueType::Integer, "003"),
        (ValueType::Real, ".5"),
        (ValueType::Real, "1."),
        (ValueType::Real, "-01.5"),
    ] {
        let hint = number_hint(value_type, text);
        assert!(hint.contains("as a sequence does"), "{text}: {hint}");
    }
    for (value_type, text) in [
        (ValueType::Integer, "three"),
        (ValueType::Integer, "1.0"),
        (ValueType::Integer, "9223372036854775808"),
        (ValueType::Real, "inf"),
        (ValueType::Real, "+1e999"),
        (ValueType::Real, "1.5"),
        (ValueType::Boolean, "+1"),
        (ValueType::String, "+1"),
    ] {
        assert_eq!(number_hint(value_type, text), "", "{text}");
    }
}
