//! A limit that is left out has its default, and the author-side check compares the other one with it.

use oce_author::{
    Boundary, Connection, Endpoint, Literal, ParamValue, Sequence, SignalType, from_wire_str,
    parse_text, print_text, to_wire_string, validate,
};

use crate::finding_codes::{assigned, pair, real, with_block};
use crate::support::{codes, id};

const CONTROLLERS: [(&str, &[&str]); 2] = [
    ("CDL.Reals.PID", &["u_s", "u_m"]),
    ("CDL.Reals.PIDWithReset", &["u_s", "u_m", "trigger"]),
];

/// A sequence with a controller `con` that has every input connected and only `limits` assigned.
fn with_controller(class: &str, inputs: &[&str], limits: &[(&str, ParamValue)]) -> Sequence {
    let mut sequence = with_block(assigned("con", class, limits));
    if inputs.contains(&"trigger") {
        let reset = Boundary::new(id("reset"), SignalType::Boolean);
        sequence.inputs.push(reset);
    }
    for input in inputs {
        let from = if *input == "trigger" {
            "reset"
        } else {
            "src.y"
        };
        sequence.connections.push(Connection::new(
            Endpoint::parse(from),
            Endpoint::parse(&format!("con.{input}")),
        ));
    }
    sequence
}

/// The model and the same sequence read back from both files have exactly the `expected` findings.
fn assert_findings(sequence: &Sequence, expected: &[(&'static str, String)], case: &str) {
    let wire = from_wire_str(&to_wire_string(sequence).unwrap()).expect("reads");
    let text = parse_text(&print_text(sequence).unwrap()).expect("parses");
    for sequence in [sequence, &wire, &text] {
        assert_eq!(codes(&validate(sequence)), expected, "{case}");
    }
}

/// A controller limit that is left out has its default, and the finding is about the one that the
/// sequence gives (engine issue #1369). A limit equal to that default is two equal limits.
#[test]
fn a_controller_limit_past_the_default_of_the_other_one_is_out_of_range() {
    for (class, inputs) in CONTROLLERS {
        for (name, value, sound) in [
            ("yMin", 0.5, true),
            ("yMin", 1.0, false),
            ("yMin", 5.0, false),
            ("yMax", 0.5, true),
            ("yMax", 0.0, false),
            ("yMax", -1.0, false),
        ] {
            let sequence = with_controller(class, inputs, &[(name, real(value))]);
            let expected = if sound {
                vec![]
            } else {
                vec![pair("parameter-out-of-range", &format!("con.{name}"))]
            };
            assert_findings(&sequence, &expected, &format!("{class}.{name} = {value}"));
        }
    }
}

/// A limit of the wrong kind is refused here and withheld from the engine, which then has only the
/// other limit and compares it with a default. The sequence does give both, so that comparison is no
/// finding: the wrong kind is the only one.
#[test]
fn a_controller_limit_beside_one_of_the_wrong_kind_is_not_compared_with_a_default() {
    let wrong = || ParamValue::Literal(Literal::Boolean(true));
    for (class, inputs) in CONTROLLERS {
        for (name, value, refused) in [
            ("yMin", 5.0, "yMax"),
            ("yMin", 1.0, "yMax"),
            ("yMax", -1.0, "yMin"),
            ("yMax", 0.0, "yMin"),
        ] {
            let limits = [(name, real(value)), (refused, wrong())];
            let sequence = with_controller(class, inputs, &limits);
            let expected = [pair("parameter-kind-mismatch", &format!("con.{refused}"))];
            let case = format!("{class}.{name} = {value} beside {refused} = true");
            assert_findings(&sequence, &expected, &case);
        }
    }
}
