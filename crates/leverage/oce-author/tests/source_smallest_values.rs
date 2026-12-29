//! A value below the smallest one that the source of `MovingAverage`, `Ramp` or `SampleTrigger`
//! allows, and an `h` of `Stage` outside its limits, in an authored file, `.oce` or its JSON form
//! (engine issue #1346). The validator refuses it with the code and the text of the engine after the
//! name of the block, and no CXF document is written from such a file.

use crate::finding_codes::pair;
use crate::support::codes;

use oce_api::Engine;
use oce_author::{
    EmitError, EmitOptions, Sequence, emit, from_wire_str, parse_text, print_text, to_wire_string,
    validate,
};

/// A block of `class` with `params`, read from the text form and from the JSON form.
fn authored(class: &str, params: &str) -> [Sequence; 2] {
    let (inputs, output, connections) = match class {
        "CDL.Reals.MovingAverage" => ("in u : Real\n", "Real", "u -> blk.u\n"),
        "CDL.Reals.Ramp" => (
            "in u : Real\nin active : Boolean\n",
            "Real",
            "u -> blk.u\nactive -> blk.active\n",
        ),
        "CDL.Integers.Stage" => ("in u : Real\n", "Integer", "u -> blk.u\n"),
        _ => ("", "Boolean", ""),
    };
    let source = format!(
        "sequence S\nderived_from none\n{inputs}out y : {output}\n\
         block blk = {class}({params})\n{connections}blk.y -> y\n"
    );
    let text = parse_text(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let text = parse_text(&print_text(&text).expect("prints")).expect("parses");
    let wire = from_wire_str(&to_wire_string(&text).expect("writes")).expect("reads");
    [text, wire]
}

fn assert_accepted(class: &str, params: &str) {
    for sequence in authored(class, params) {
        assert_eq!(validate(&sequence), [], "{class}({params})");
        let document = emit(&sequence, &EmitOptions::new()).expect("emits");
        let (report, _) = Engine::new().load_cxf(&document).expect("loads");
        assert_eq!(report.warnings, []);
    }
}

/// The one finding is at the parameter `at` and has the words of the engine, which `oce-api` pins for
/// a CXF document.
fn assert_refused(class: &str, params: &str, at: &str, text: &str) {
    for sequence in authored(class, params) {
        let found = validate(&sequence);
        let expected = [pair("parameter-out-of-range", &format!("blk.{at}"))];
        assert_eq!(codes(&found), expected, "{class}({params}): {found:?}");
        assert_eq!(found[0].detail, format!("block `blk`: {text}"));
        let refused = emit(&sequence, &EmitOptions::new()).expect_err("refused");
        let EmitError::Invalid { findings, .. } = refused else {
            panic!("{class}({params}): {refused:?}");
        };
        assert_eq!(findings, found);
    }
}

#[test]
fn an_authored_file_below_the_smallest_value_is_refused() {
    let average = "CDL.Reals.MovingAverage";
    let trigger = "CDL.Logical.Sources.SampleTrigger";
    for (class, name, smallest, limit) in [
        (average, "delta", 1e-5_f64, "0.00001"),
        (
            trigger,
            "period",
            1e-37,
            "0.0000000000000000000000000000000000001",
        ),
    ] {
        assert_accepted(class, &format!("{name} = {smallest:?}"));
        for value in [smallest.next_down(), smallest / 10.0, 5e-324] {
            let text =
                format!("parameter `{name}` on block `{class}` must be >= {limit}; got {value}");
            assert_refused(class, &format!("{name} = {value:?}"), name, &text);
        }
    }
    // The finding is at the rate that the file gives and says what the time constant works out to.
    let ramp = "CDL.Reals.Ramp";
    assert_accepted(ramp, "raisingSlewRate = 1e-12");
    assert_accepted(ramp, "raisingSlewRate = 1e-13, Td = 1e-15");
    for rate in [1e-12_f64.next_down(), 1e-13, 1e-37] {
        let td = rate * 0.001;
        let text = format!(
            "parameter `Td` on block `{ramp}` must be >= 0.000000000000001; got {td}; `Td` is left \
             out, so it is `raisingSlewRate * 0.001` with `raisingSlewRate` = {rate}"
        );
        let params = format!("raisingSlewRate = {rate:?}");
        assert_refused(ramp, &params, "raisingSlewRate", &text);
        let text =
            format!("parameter `Td` on block `{ramp}` must be >= 0.000000000000001; got {td}");
        assert_refused(
            ramp,
            &format!("raisingSlewRate = 1.0, Td = {td:?}"),
            "Td",
            &text,
        );
    }
}

#[test]
fn an_authored_hysteresis_of_a_stage_is_judged_by_the_divided_limits() {
    let stage = "CDL.Integers.Stage";
    for (n, h) in [(5, 0.001 / 5.0_f64), (3, 0.5 / 3.0)] {
        let (least, most) = (0.001 / f64::from(n), 0.5 / f64::from(n));
        assert_accepted(stage, &format!("n = {n}, holdDuration = 1.0, h = {h:?}"));
        let outside = if h == least {
            h.next_down()
        } else {
            h.next_up()
        };
        let text = format!(
            "parameter `h` on block `{stage}` must satisfy 0.001/n <= h <= 0.5/n, which is \
             {least} <= h <= {most}; got {outside}"
        );
        let params = format!("n = {n}, holdDuration = 1.0, h = {outside:?}");
        assert_refused(stage, &params, "h", &text);
    }
}
