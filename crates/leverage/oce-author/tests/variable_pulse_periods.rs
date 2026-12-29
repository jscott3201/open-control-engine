//! A `VariablePulse` with a short, zero or negative `period` in an authored file, `.oce` or its JSON
//! form (engine issue #1343).
//!
//! Without `minTruFalHol` the engine has no hold time for such a period, and refuses it in every
//! form. With one, a CXF document loads with a warning and pulses with a period of
//! `2.02 * minTruFalHol`. The validator makes that warning an error, so an authored file is refused.

use crate::finding_codes::pair;
use crate::support::codes;

use oce_api::{Engine, ReplacedValue, Value};
use oce_author::{
    EmitOptions, Sequence, emit, from_wire_str, parse_text, print_text, to_wire_string, validate,
};

/// A pulse with `period` and, where there is one, `minTruFalHol`, read from the text form and from
/// the JSON form.
fn authored(period: f64, hold: Option<f64>) -> [Sequence; 2] {
    let hold = hold.map_or_else(String::new, |hold| format!(", minTruFalHol = {hold:?}"));
    let source = format!(
        "sequence S\nderived_from none\nin u : Real\nout y : Boolean\n\
         block pulse = CDL.Logical.VariablePulse(period = {period:?}{hold})\n\
         u -> pulse.u\npulse.y -> y\n"
    );
    let text = parse_text(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let text = parse_text(&print_text(&text).expect("prints")).expect("parses");
    let wire = from_wire_str(&to_wire_string(&text).expect("writes")).expect("reads");
    [text, wire]
}

/// The output at each quarter of `period`, over two periods, of the CXF document that `sequence`
/// is written as, with `u` held.
fn quarters(sequence: &Sequence, period: f64, u: f64) -> Vec<bool> {
    let document = emit(sequence, &EmitOptions::new()).expect("emits");
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&document).expect("loads");
    let path = engine.input_definitions().expect("inputs")[0].path.clone();
    let frame = |k: i32| {
        let time = f64::from(k) * period / 4.0;
        let inputs = [(path.as_str(), Value::Real(u))];
        let frame = engine.prepare_frame(time, &inputs).expect("prepares");
        match engine.execute_frame(frame).expect("executes").outputs()[0].1 {
            Value::Boolean(on) => on,
            ref other => panic!("a Boolean output: {other:?}"),
        }
    };
    (0..8).map(frame).collect()
}

fn assert_quarters(sequence: &Sequence, period: f64, just_above_zero: [bool; 4]) {
    assert_eq!(quarters(sequence, period, 0.0), [false; 8]);
    assert_eq!(quarters(sequence, period, 1e-9), just_above_zero.repeat(2));
    assert_eq!(quarters(sequence, period, 1.0), [true; 8]);
}

#[test]
fn a_file_without_a_hold_time_is_refused_for_a_period_that_gives_none() {
    let at_the_period = [pair("parameter-out-of-range", "pulse.period")];
    for period in [1e-36, 0.0, -0.0, -4.0] {
        for sequence in authored(period, None) {
            let found = validate(&sequence);
            assert_eq!(codes(&found), at_the_period, "{period:e}");
        }
    }
    let at_the_hold = [pair("parameter-out-of-range", "pulse.minTruFalHol")];
    for hold in [1e-37_f64.next_down(), 0.0, -0.0] {
        for sequence in authored(4.0, Some(hold)) {
            let found = validate(&sequence);
            assert_eq!(codes(&found), at_the_hold, "{hold:e}");
        }
    }
    for sequence in authored(4.0, Some(1e-37)) {
        assert_eq!(validate(&sequence), []);
        assert_quarters(&sequence, 4.0, [true, false, false, false]);
    }
    for sequence in authored(4.0, None) {
        assert_eq!(validate(&sequence), []);
        assert_quarters(&sequence, 4.0, [true, false, false, false]);
    }
}

#[test]
fn a_file_with_a_short_period_is_refused_although_the_document_written_from_it_loads() {
    let at_the_period = [pair("parameter-out-of-range", "pulse.period")];
    for period in [0.0, -0.0, -4.0, 0.05, 0.08_f64.next_down()] {
        let used = 0.04 * 2.02;
        for sequence in authored(period, Some(0.04)) {
            let found = validate(&sequence);
            assert_eq!(codes(&found), at_the_period, "{period:e}");
            let both =
                format!("got {period} < 0.08; the block would run on `period` = {used} instead");
            assert!(found[0].detail.ends_with(&both), "{}", found[0].detail);

            let document = emit(&sequence, &EmitOptions::new()).expect("emits");
            let (report, _) = Engine::new().load_cxf(&document).expect("loads");
            assert_eq!(report.warnings.len(), 1);
            let replaced = report.warnings[0].replaced();
            assert_eq!(replaced, Some(ReplacedValue::new(period, used)));
            assert_quarters(&sequence, used, [true, true, false, false]);
        }
    }
    for sequence in authored(0.08, Some(0.04)) {
        assert_eq!(validate(&sequence), [], "twice the hold time is enough");
    }
}

/// The value to correct is the hold time, also where the period alone would have no finding (engine
/// issue #1428).
#[test]
fn a_file_whose_used_period_overflows_is_refused_at_the_hold_time() {
    let at_the_hold = [pair("non-finite-parameter", "pulse.minTruFalHol")];
    let longest = 8.899470964664929e307_f64;
    for (period, hold) in [
        (4.0, longest.next_up()),
        (1.79e308, 8.95e307),
        (f64::MAX, longest.next_up()),
    ] {
        for sequence in authored(period, Some(hold)) {
            let found = validate(&sequence);
            assert_eq!(codes(&found), at_the_hold, "{period:e} {hold:e}");
        }
    }
    for sequence in authored(f64::MAX, Some(longest)) {
        assert_eq!(validate(&sequence), []);
    }
}
