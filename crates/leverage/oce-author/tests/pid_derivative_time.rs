//! A `PID` or `PIDWithReset` with a derivative time `Td/Nd` below the minimum that its source declares, in
//! an authored file, `.oce` or its JSON form (engine issue #1401). The validator refuses it with the code
//! and the text of the engine after the name of the block, and no CXF document is written from such a
//! file.

use crate::finding_codes::pair;
use crate::support::codes;

use oce_api::Engine;
use oce_author::{
    EmitError, EmitOptions, Sequence, emit, from_wire_str, parse_text, print_text, to_wire_string,
    validate,
};

const CLASSES: [&str; 2] = ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"];

/// A block of `class` with `params`, read from the text form and from the JSON form.
fn authored(class: &str, params: &str) -> [Sequence; 2] {
    let (input, connection) = if class == "CDL.Reals.PID" {
        ("", "")
    } else {
        ("in trigger : Boolean\n", "trigger -> blk.trigger\n")
    };
    let source = format!(
        "sequence S\nderived_from none\nin u_s : Real\nin u_m : Real\n{input}out y : Real\n\
         block blk = {class}({params})\nu_s -> blk.u_s\nu_m -> blk.u_m\n{connection}blk.y -> y\n"
    );
    let text = parse_text(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let text = parse_text(&print_text(&text).expect("prints")).expect("parses");
    let wire = from_wire_str(&to_wire_string(&text).expect("writes")).expect("reads");
    [text, wire]
}

/// The parameters of a controller in the mode `member`.
fn in_mode(member: &str, given: &str) -> String {
    format!("controllerType = SimpleController.{member}, {given}")
}

#[test]
fn an_authored_controller_below_the_smallest_derivative_time_is_refused() {
    let below = 1e-12_f64.next_down();
    let above = 1e12_f64.next_up();
    for class in CLASSES {
        for (given, at, got) in [
            (
                format!("Td = {below:?}"),
                "Td",
                "9.999999999999998e-13/10.0 = 9.999999999999998e-14; choose P or PI if no \
                 derivative is wanted; `Nd` is left out, so it has its default of 10",
            ),
            (
                format!("Nd = {above:?}"),
                "Nd",
                "0.1/1000000000000.0001 = 9.999999999999999e-14; choose P or PI if no \
                 derivative is wanted; `Td` is left out, so it has its default of 0.1",
            ),
            (
                "Td = 1e-12, Nd = 20.0".to_owned(),
                "Td",
                "1e-12/20.0 = 5e-14; choose P or PI if no derivative is wanted",
            ),
        ] {
            for member in ["PD", "PID"] {
                for sequence in authored(class, &in_mode(member, &given)) {
                    let found = validate(&sequence);
                    let expected = [pair("parameter-out-of-range", &format!("blk.{at}"))];
                    assert_eq!(codes(&found), expected, "{class}({given}): {found:?}");
                    let text = format!(
                        "block `blk`: parameters `Td` and `Nd` on block `{class}` must satisfy \
                         Td/Nd >= 1e-13 where `controllerType` is PD or PID; got {got}"
                    );
                    assert_eq!(found[0].detail, text);
                    let refused = emit(&sequence, &EmitOptions::new()).expect_err("refused");
                    let EmitError::Invalid { findings, .. } = refused else {
                        panic!("{class}({given}): {refused:?}");
                    };
                    assert_eq!(findings, found);
                }
            }
            for member in ["P", "PI"] {
                assert_accepted(class, &in_mode(member, &given));
            }
        }
        for given in ["Td = 1e-12", "Nd = 1e12", "Td = 1e-13, Nd = 1.0"] {
            for member in ["P", "PI", "PD", "PID"] {
                assert_accepted(class, &in_mode(member, given));
            }
        }
    }
}

fn assert_accepted(class: &str, params: &str) {
    for sequence in authored(class, params) {
        assert_eq!(validate(&sequence), [], "{class}({params})");
        let document = emit(&sequence, &EmitOptions::new()).expect("emits");
        let (report, _) = Engine::new().load_cxf(&document).expect("loads");
        assert_eq!(report.warnings, []);
    }
}
