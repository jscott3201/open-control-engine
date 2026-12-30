//! A negative hysteresis `h` of the four comparison blocks in an authored file, `.oce` or its JSON
//! form (engine issue #1344). The validator refuses it with the code and the text of the engine after
//! the name of the block, and no CXF document is written from such a file.

use crate::finding_codes::pair;
use crate::support::{codes, shown};

use oce_api::Engine;
use oce_author::{
    EmitError, EmitOptions, Sequence, emit, from_wire_str, parse_text, print_text, to_wire_string,
    validate,
};

/// A block of `class` with `h`, read from the text form and from the JSON form.
fn authored(class: &str, h: f64) -> [Sequence; 2] {
    let second = if class.ends_with("Threshold") {
        ""
    } else {
        "u -> compare.u2\n"
    };
    let first = if second.is_empty() { "u" } else { "u1" };
    let source = format!(
        "sequence S\nderived_from none\nin u : Real\nout y : Boolean\n\
         block compare = {class}(h = {h:?})\n\
         u -> compare.{first}\n{second}compare.y -> y\n"
    );
    let text = parse_text(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let text = parse_text(&print_text(&text).expect("prints")).expect("parses");
    let wire = from_wire_str(&to_wire_string(&text).expect("writes")).expect("reads");
    [text, wire]
}

#[test]
fn an_authored_file_with_a_negative_hysteresis_is_refused() {
    let at_the_hysteresis = [pair("parameter-out-of-range", "compare.h")];
    for class in [
        "CDL.Reals.Greater",
        "CDL.Reals.GreaterThreshold",
        "CDL.Reals.Less",
        "CDL.Reals.LessThreshold",
    ] {
        for h in [-5e-324, -1e-10, -1.0, f64::MIN] {
            for sequence in authored(class, h) {
                let found = validate(&sequence);
                assert_eq!(codes(&found), at_the_hysteresis, "{class}: {h:e}");
                // The words of the engine, which `oce-api` pins for a CXF document.
                let text = format!(
                    "parameter `h` on block `{class}` must be >= 0; got {}",
                    shown(h)
                );
                assert_eq!(found[0].detail, format!("block `compare`: {text}"));
                let refused = emit(&sequence, &EmitOptions::new()).expect_err("refused");
                let EmitError::Invalid { findings, .. } = refused else {
                    panic!("{class}: {h:e}: {refused:?}");
                };
                assert_eq!(findings, found, "{class}: {h:e}");
            }
        }
        for h in [0.0, -0.0, 5e-324, 1.0] {
            for sequence in authored(class, h) {
                assert_eq!(validate(&sequence), [], "{class}: {h:?}");
                let document = emit(&sequence, &EmitOptions::new()).expect("emits");
                let (report, _) = Engine::new().load_cxf(&document).expect("loads");
                assert_eq!(report.warnings, []);
            }
        }
    }
}
