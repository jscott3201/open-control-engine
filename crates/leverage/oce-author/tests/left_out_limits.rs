//! A limit that is left out has its default, and the author-side check compares the other one with it.

use oce_author::{
    Boundary, Connection, Endpoint, SignalType, from_wire_str, parse_text, print_text,
    to_wire_string, validate,
};

use crate::finding_codes::{assigned, pair, real, with_block};
use crate::support::{codes, id};

/// A controller limit that is left out has its default, and the finding is about the one that the
/// sequence gives (engine issue #1369). A limit equal to that default is two equal limits.
#[test]
fn a_controller_limit_past_the_default_of_the_other_one_is_out_of_range() {
    for (class, inputs) in [
        ("CDL.Reals.PID", &["u_s", "u_m"][..]),
        ("CDL.Reals.PIDWithReset", &["u_s", "u_m", "trigger"]),
    ] {
        for (name, value, sound) in [
            ("yMin", 0.5, true),
            ("yMin", 1.0, false),
            ("yMin", 5.0, false),
            ("yMax", 0.5, true),
            ("yMax", 0.0, false),
            ("yMax", -1.0, false),
        ] {
            let mut sequence = with_block(assigned("con", class, &[(name, real(value))]));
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
            let expected = if sound {
                vec![]
            } else {
                vec![pair("parameter-out-of-range", &format!("con.{name}"))]
            };
            let wire = from_wire_str(&to_wire_string(&sequence).unwrap()).expect("reads");
            let text = parse_text(&print_text(&sequence).unwrap()).expect("parses");
            for sequence in [&sequence, &wire, &text] {
                assert_eq!(
                    codes(&validate(sequence)),
                    expected,
                    "{class}.{name} = {value}"
                );
            }
        }
    }
}
