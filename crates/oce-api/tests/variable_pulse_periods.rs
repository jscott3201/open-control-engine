//! What each path into the engine does with a `VariablePulse` whose `period` is short, zero or
//! negative (issue #1343).
//!
//! The vendored `VariablePulse.mo` limits `minTruFalHol` to at least `1e-37`. It is `0.01 * period`
//! where a model leaves it out, so a period of zero or below has no hold time there and is refused.
//! Before, it loaded without a finding, and the output was on almost all the time at every `u` above
//! 0. With a hold time given the source only warns about a period below `2 * minTruFalHol`, and
//! pulses with `2.02 * minTruFalHol`. The finding then holds both periods.
//!
//! | Path | No hold time given, `period` 0 or below | Hold time given, `period` too short |
//! | --- | --- | --- |
//! | A CXF file | `parameter-out-of-range` | loads, with the finding as a warning |
//! | A model built in code (`src/tests/variable_pulse_model_tests.rs`) | the same | the same |
//! | An authored file (`oce-author`'s `tests/variable_pulse_periods.rs`) | the same | `parameter-out-of-range` |
//! | `Engine::set_param`, `Engine::set_params` | `OcError::ParamRange` | accepted, with the finding |

use crate::parameter_documents::{
    Param, Shape, document, load, loaded, outputs, param, refusal_codes, typed, value,
};

use oce_api::{
    DiagCode, Diagnostic, Engine, ExecutionMode, OcError, ParamRefusalCause, ReplacedValue, Value,
};

const PULSE: Shape<'static> = Shape {
    class: "CDL.Logical.VariablePulse",
    output: ("y", "Boolean"),
    inputs: &[("u", "Real")],
};
const BLOCK: &str = "http://example.org#S.blk";
const OUT_OF_RANGE: &str = "parameter-out-of-range";
const PERIOD: &str = "http://example.org#S.blk.period";
const HOLD: &str = "http://example.org#S.blk.minTruFalHol";

/// So little above 0 that the output is on only at the instant a cycle starts, and for the hold
/// time after it.
const JUST_ABOVE_ZERO: f64 = 1e-9;

/// A file with `period` and, where there is one, `minTruFalHol`, each read back to the same bits.
fn file(period: f64, hold: Option<f64>) -> String {
    let double = |name, number: f64| value(name, &typed(&format!("{number:e}"), "double"));
    let mut params: Vec<Param> = vec![double("period", period)];
    params.extend(hold.map(|hold| double("minTruFalHol", hold)));
    document(&PULSE, &params, &[])
}

/// The warnings of a load of `document`.
fn warnings(document: &str) -> Vec<Diagnostic> {
    let (report, _) = Engine::new()
        .load_cxf(document.as_bytes())
        .unwrap_or_else(|error| panic!("{error:?}\n{document}"));
    report.warnings
}

/// The bits of the two periods in the one finding of `findings`.
fn periods(findings: &[Diagnostic]) -> [u64; 2] {
    let [finding] = findings else {
        panic!("one finding: {findings:?}");
    };
    assert_eq!(
        (
            finding.severity.as_str(),
            finding.code,
            finding.subject.as_deref()
        ),
        ("warning", DiagCode::ParameterOutOfRange, Some(BLOCK))
    );
    let replaced = finding.replaced().expect("both periods");
    [replaced.given().to_bits(), replaced.used().to_bits()]
}

/// The output at each quarter of `period`, over three periods, with `u` held.
fn quarters(engine: &mut Engine, period: f64, u: f64) -> Vec<bool> {
    let times: Vec<f64> = (0..12).map(|k| f64::from(k) * period / 4.0).collect();
    booleans(engine, &times, u)
}

fn booleans(engine: &mut Engine, times: &[f64], u: f64) -> Vec<bool> {
    let values = outputs(engine, times, Some(Value::Real(u)));
    let boolean = |value: &Value| match value {
        Value::Boolean(on) => *on,
        other => panic!("a Boolean output: {other:?}"),
    };
    values.iter().map(boolean).collect()
}

/// `quarters` of a pulse of `period` whose hold time is between a quarter and half of it. At
/// [`JUST_ABOVE_ZERO`] the frame at the start of each cycle is on, and the hold time keeps the next
/// one on. That frame is on for no other period, so the pattern shows which one the block uses.
fn assert_pulses_with(period: f64, mut engine: impl FnMut() -> Engine) {
    let label = format!("a period of {period}");
    assert_eq!(quarters(&mut engine(), period, 0.0), [false; 12], "{label}");
    let start_only = [true, true, false, false].repeat(3);
    let pulses = quarters(&mut engine(), period, JUST_ABOVE_ZERO);
    assert_eq!(pulses, start_only, "{label}");
    assert_eq!(quarters(&mut engine(), period, 1.0), [true; 12], "{label}");
}

/// The smallest period of which a hundredth reaches the minimum hold time that the source declares,
/// and the next double below it, of which a hundredth does not.
fn smallest_period() -> [f64; 2] {
    let allowed = |period: f64| 0.01 * period >= 1e-37;
    let mut period = 1e-35_f64;
    while !allowed(period) {
        period = period.next_up();
    }
    while allowed(period.next_down()) {
        period = period.next_down();
    }
    [period, period.next_down()]
}

#[test]
fn a_file_without_a_hold_time_is_refused_for_a_period_that_gives_none() {
    let [_, too_small] = smallest_period();
    for period in [too_small, 1e-37, 5e-324, 0.0, -0.0, -5e-324, -4.0, f64::MIN] {
        let refused = load(&file(period, None)).err();
        let refused = refused.unwrap_or_else(|| panic!("{period:e} loads"));
        let [finding] = refused.diagnostics() else {
            panic!("{period:e}: {refused:?}");
        };
        assert_eq!(finding.code, DiagCode::ParameterOutOfRange, "{period:e}");
        assert_eq!(finding.subject.as_deref(), Some(BLOCK));
        assert_eq!(finding.replaced(), None, "no block runs on another value");
        let origin = format!(
            "; `minTruFalHol` is left out, so it is `0.01 * period` with `period` = {period}"
        );
        assert!(finding.message.ends_with(&origin), "{}", finding.message);
    }
}

#[test]
fn the_smallest_accepted_hold_time_is_the_limit_of_the_source_given_or_worked_out() {
    let [smallest, too_small] = smallest_period();
    assert!(0.01 * smallest >= 1e-37 && 0.01 * too_small < 1e-37);
    for (accepted, refused) in [(smallest, too_small), (smallest.next_up(), 0.0)] {
        assert_eq!(warnings(&file(accepted, None)), []);
        assert_eq!(refusal_codes(&file(refused, None)), [OUT_OF_RANGE]);
    }
    let limit = 1e-37_f64;
    for (accepted, refused) in [(limit, limit.next_down()), (limit.next_up(), -limit)] {
        assert_eq!(warnings(&file(4.0, Some(accepted))), []);
        assert_eq!(refusal_codes(&file(4.0, Some(refused))), [OUT_OF_RANGE]);
    }
    let times = [0.0, 1.0, 2.0, 3.0, 4.0];
    let run = |document: &str, u| booleans(&mut loaded(document), &times, u);
    // Given: a pulse of 4 s that holds its output for no frame.
    let given = file(4.0, Some(limit));
    assert_eq!(run(&given, 0.0), [false; 5]);
    let start_only = [true, false, false, false, true];
    assert_eq!(run(&given, JUST_ABOVE_ZERO), start_only);
    assert_eq!(run(&given, 1.0), [true; 5]);
    // Worked out: the clock cannot tell the instants of such a period apart, so which frames are on
    // means nothing. They are the ones of a block that is given the same hold time.
    let alone = file(smallest, None);
    let both = file(smallest, Some(0.01 * smallest));
    assert_eq!(run(&alone, 0.0), [false; 5]);
    for u in [JUST_ABOVE_ZERO, 1.0] {
        assert_eq!(run(&alone, u), run(&both, u));
        assert!(run(&alone, u)[0], "a cycle starts with the first frame");
    }
    // The hold time that is worked out from an ordinary period.
    assert_pulses_with(4.0, || loaded(&file(4.0, Some(1.5))));
    let mut alone = loaded(&file(4.0, None));
    let pulses = quarters(&mut alone, 4.0, JUST_ABOVE_ZERO);
    assert_eq!(pulses, [true, false, false, false].repeat(3));
}

/// Periods that a hold time of 0.04 s replaces.
fn short_periods() -> [f64; 7] {
    [
        0.0,
        -0.0,
        -4.0,
        -5e-324,
        f64::MIN,
        0.05,
        (2.0 * 0.04_f64).next_down(),
    ]
}

#[test]
fn a_file_with_a_short_period_loads_and_its_finding_holds_the_period_given_and_the_one_used() {
    for period in short_periods() {
        let document = file(period, Some(0.04));
        let found = warnings(&document);
        let used: f64 = 0.04 * 2.02;
        assert_eq!(periods(&found), [period.to_bits(), used.to_bits()]);
        assert_eq!(
            found[0].message,
            format!(
                "parameters `period` and `minTruFalHol` on block `CDL.Logical.VariablePulse` \
                 should satisfy period >= 2*minTruFalHol; got {period} < 0.08; the block would run on \
                 `period` = 0.0808 instead"
            )
        );
        assert_eq!(loaded(&document).param_findings(), found);
        assert_pulses_with(used, || loaded(&document));
    }
    // An Integer in the file is its Real value.
    let integers = [value("period", "-4"), value("minTruFalHol", "1")];
    let found = warnings(&document(&PULSE, &integers, &[]));
    assert_eq!(periods(&found), [-4.0_f64, 2.02].map(f64::to_bits));
}

/// Twice the hold time is long enough for the assertion of the source, although the source uses
/// 2.02 times it there as well.
#[test]
fn a_period_of_twice_the_hold_time_has_no_finding() {
    for period in [2.0 * 0.04, 0.0808, 4.0] {
        assert_eq!(warnings(&file(period, Some(0.04))), [], "{period}");
    }
    assert_pulses_with(0.04 * 2.02, || loaded(&file(0.08, Some(0.04))));
}

/// The number in the finding is the number the block runs on: an engine that is given it as its
/// period does the same in every frame, also between the quarters.
#[test]
fn the_block_pulses_with_the_used_period_of_its_finding() {
    for (period, hold) in [
        (-4.0, 0.04),
        (0.0, 3.0),
        (0.9, 0.5),
        (199.0, 100.0),
        (1.0, 1e6),
        (f64::MIN, 7.25),
    ] {
        let short = file(period, Some(hold));
        let used = f64::from_bits(periods(&warnings(&short))[1]);
        assert!(used >= 2.0 * hold, "{used} {hold}");
        assert_pulses_with(used, || loaded(&short));
        let given = file(used, Some(hold));
        assert_eq!(warnings(&given), []);
        let times: Vec<f64> = (0..200).map(|k| f64::from(k) * used / 37.0).collect();
        for u in [0.0, JUST_ABOVE_ZERO, 0.3, 0.7, 1.0] {
            assert_eq!(
                booleans(&mut loaded(&short), &times, u),
                booleans(&mut loaded(&given), &times, u),
                "{period} {hold} at {u}"
            );
        }
    }
}

#[test]
fn a_hold_time_left_out_keeps_a_pulse_on_for_a_hundredth_of_the_period() {
    // The pulse itself ends within a billionth of a period, so what keeps the output on is the
    // hold time that the block was built with.
    for period in [0.5, 1.0, 4.0, 3600.0] {
        let times = [0.0, 0.004, 0.0099, 0.0101, 0.5, 1.0, 1.0099, 1.0101].map(|k| k * period);
        let on = [true, true, true, false, false, true, true, false];
        for hold in [None, Some(0.01 * period)] {
            let mut engine = loaded(&file(period, hold));
            let pulses = booleans(&mut engine, &times, JUST_ABOVE_ZERO);
            assert_eq!(pulses, on, "a period of {period}, {hold:?}");
        }
    }
}

/// A hold time so long that 2.02 times it overflows. The finding of the load is the only notice of it
/// before a run: `Checked` refuses the first frame, and `Reference` leaves the output off.
#[test]
fn a_used_period_that_overflows_is_infinite_in_the_finding() {
    let document = file(4.0, Some(f64::MAX));
    let found = warnings(&document);
    assert_eq!(periods(&found), [4.0, f64::INFINITY].map(f64::to_bits));
    let mut checked = loaded(&document);
    let inputs = [("http://example.org#S.u", Value::Real(1.0))];
    let frame = checked.prepare_frame(0.0, &inputs).expect("prepares");
    let refused = checked.execute_frame(frame);
    assert!(matches!(refused, Err(OcError::Numeric { .. })));
    let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
    let _ = reference.load_cxf(document.as_bytes()).expect("loads");
    let times = [0.0, 1.0, 2.0, 1e9];
    assert_eq!(booleans(&mut reference, &times, 1.0), [false; 4]);
}

#[test]
fn a_load_receipt_keeps_both_periods() {
    let mut engine = Engine::new();
    let (receipt, _) = engine
        .load_cxf_with_receipt(file(-4.0, Some(0.04)).as_bytes())
        .expect("loads");
    let [record] = receipt.diagnostics().records() else {
        panic!("one record: {receipt:?}");
    };
    assert_eq!(record.replaced(), Some(ReplacedValue::new(-4.0, 0.0808)));
    assert_eq!(record.message(), receipt.report().warnings[0].message);
    // A finding of another kind has none.
    let refused = engine
        .load_cxf_with_receipt(file(-4.0, None).as_bytes())
        .expect_err("refused");
    let records = refused.diagnostics().records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].replaced(), None);
}

/// A stopped engine that was loaded with a period of 4 s and `hold`.
fn stopped(hold: Option<f64>) -> Engine {
    let mut engine = loaded(&file(4.0, hold));
    engine.halt().expect("halts");
    engine
}

#[test]
fn a_change_to_a_short_period_is_accepted_with_the_finding_of_a_load() {
    for period in short_periods() {
        let short = file(period, Some(0.04));
        let of_a_load = warnings(&short);
        let used: f64 = 0.04 * 2.02;
        assert_eq!(periods(&of_a_load), [period.to_bits(), used.to_bits()]);

        let change = Value::Real(period);
        let changed = || {
            let mut engine = stopped(Some(0.04));
            engine.set_param(PERIOD, change.clone()).expect("accepted");
            assert_eq!(engine.param_findings(), of_a_load, "before `resume`");
            assert_eq!(engine.resume().expect("resumes").warnings, of_a_load);
            assert_eq!(engine.param_findings(), of_a_load, "after `resume`");
            engine
        };
        assert_pulses_with(used, changed);
        let mut engine = stopped(Some(0.04));
        let report = engine.set_params(&[(PERIOD, change.clone())]);
        assert_eq!(report.expect("accepted").findings, of_a_load);
    }
}

#[test]
fn a_change_to_a_period_that_leaves_no_hold_time_is_refused_and_leaves_the_pulse() {
    let [smallest, too_small] = smallest_period();
    for period in [too_small, 0.0, -0.0, -4.0, f64::MIN] {
        let of_a_load = load(&file(period, None)).err().expect("refused");
        let changed = || {
            let mut engine = stopped(None);
            let refused = engine.set_param(PERIOD, Value::Real(period));
            let Err(error @ OcError::ParamRange { .. }) = refused else {
                panic!("{period:e}: {refused:?}");
            };
            assert_eq!(error.diagnostics(), of_a_load.diagnostics(), "{period:e}");
            assert!(param(&engine, "period").bit_eq(&Value::Real(4.0)));
            let report = engine.resume().expect("resumes");
            assert!(report.warnings.is_empty());
            engine
        };
        assert_eq!(quarters(&mut changed(), 4.0, 0.0), [false; 12]);
        assert_eq!(quarters(&mut changed(), 4.0, 1.0), [true; 12]);
        assert_eq!(
            quarters(&mut changed(), 4.0, JUST_ABOVE_ZERO),
            [true, false, false, false].repeat(3)
        );
    }
    let mut engine = stopped(None);
    engine
        .set_param(PERIOD, Value::Real(smallest))
        .expect("a hundredth of it is a hold time");
    // The hold time that the model leaves out has no path to give it by.
    let given = engine.set_param(HOLD, Value::Real(1.0));
    assert!(matches!(given, Err(OcError::UnknownPoint { .. })));
}

#[test]
fn a_change_of_either_value_is_judged_with_the_other_one_that_holds() {
    let bits = |pair: [f64; 2]| pair.map(f64::to_bits);
    let mut engine = stopped(Some(0.04));
    let mut set = |path, number| {
        engine.set_param(path, Value::Real(number)).expect(path);
        engine.param_findings()
    };
    // The hold time alone: the period stays, and is short for it.
    assert_eq!(periods(&set(HOLD, 3.0)), bits([4.0, 3.0 * 2.02]));
    // The period alone, against the hold time that was changed.
    assert_eq!(periods(&set(PERIOD, -1.0)), bits([-1.0, 3.0 * 2.02]));
    assert_eq!(set(PERIOD, 6.0), []);
    assert_eq!(periods(&set(HOLD, 5.0)), bits([6.0, 5.0 * 2.02]));
    assert_eq!(set(HOLD, 1.0), []);
}

/// Each value of a pair can be wrong beside the held value of the other one and right beside its
/// new value, so a list is judged once, by what holds at its end.
#[test]
fn a_list_that_changes_both_values_is_judged_by_both_new_ones_in_either_order() {
    for (period, hold, used) in [
        (-4.0, 1.0, Some(2.02)),
        (0.05, 0.03, Some(0.03 * 2.02)),
        (100.0, 40.0, None),
        (0.05, 0.02, None),
    ] {
        let of_a_load = warnings(&file(period, Some(hold)));
        let mut list = [(PERIOD, Value::Real(period)), (HOLD, Value::Real(hold))];
        for _ in 0..2 {
            list.reverse();
            let mut engine = stopped(Some(0.04));
            let report = engine.set_params(&list).expect("accepted");
            assert_eq!(report.findings, of_a_load);
            assert_eq!(engine.resume().expect("resumes").warnings, of_a_load);
            match used {
                Some(used) => {
                    assert_eq!(periods(&report.findings), [period, used].map(f64::to_bits));
                }
                None => assert!(report.findings.is_empty(), "{:?}", report.findings),
            }
        }
    }
    // A hold time of zero is refused beside any period, and the period is not at fault.
    for period in [4.0, -4.0] {
        let mut engine = stopped(Some(0.04));
        let refused = engine.set_params(&[(PERIOD, Value::Real(period)), (HOLD, Value::Real(0.0))]);
        let Err(OcError::ParamsRefused { source, .. }) = refused else {
            panic!("{refused:?}");
        };
        let refusals: Vec<_> = source.refusals().collect();
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].cause, ParamRefusalCause::Range);
        assert_eq!(refusals[0].paths, [HOLD]);
        assert_eq!(refusals[0].findings.len(), 1);
        assert!(param(&engine, "period").bit_eq(&Value::Real(4.0)));
    }
}

#[test]
fn a_value_that_is_not_finite_and_a_hold_time_of_either_zero_are_refused() {
    let double = |name, lexical: &str| value(name, &typed(lexical, "double"));
    for lexical in ["NaN", "INF", "-INF"] {
        for params in [
            vec![double("period", lexical)],
            vec![double("period", lexical), double("minTruFalHol", "0.04")],
            vec![double("period", "4.0"), double("minTruFalHol", lexical)],
        ] {
            let codes = refusal_codes(&document(&PULSE, &params, &[]));
            assert_eq!(codes, ["non-finite-parameter"], "{lexical}");
        }
    }
    for hold in [0.0, -0.0, -0.04] {
        for period in [4.0, -4.0] {
            let codes = refusal_codes(&file(period, Some(hold)));
            assert_eq!(codes, [OUT_OF_RANGE], "{period} {hold}");
        }
    }
    for (path, code, refused) in [
        (
            PERIOD,
            DiagCode::NonFiniteParameter,
            [f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        ),
        (
            HOLD,
            DiagCode::NonFiniteParameter,
            [f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        ),
        (HOLD, DiagCode::ParameterOutOfRange, [0.0, -0.0, -0.04]),
    ] {
        for number in refused {
            let mut engine = stopped(Some(0.04));
            let change = engine.set_param(path, Value::Real(number));
            let Err(error @ OcError::ParamRange { .. }) = change else {
                panic!("{path} = {number}: {change:?}");
            };
            let found = error.diagnostics();
            assert_eq!(found.len(), 1, "{path} = {number}: {found:?}");
            assert_eq!((found[0].code, found[0].replaced()), (code, None));
            assert_eq!(engine.param_findings(), []);
        }
    }
}
