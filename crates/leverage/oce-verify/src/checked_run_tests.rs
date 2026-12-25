//! The Checked run held to the Reference run: every kind of difference is found and named, a
//! refusal is none, and a run whose engine is not in Checked execution is never recorded as one.

use oce_api::ExecutionMode;
use oce_replay::Trace;

use super::{EXECUTION_MODES_DIFFER, difference, run};
use crate::bind::{self, Bound};
use crate::run::{Runs, replayed, run_scenario, started};
use crate::{VectorSet, VerifyError, VerifyLimits};

const SIGNALS: &[u8] = include_bytes!("../tests/fixtures/subjects/signals.cxf.json");
const RATIO: &[u8] = include_bytes!("../tests/fixtures/subjects/ratio_alarm.cxf.json");
const TWIN_ASSERTS: &[u8] = include_bytes!("../tests/fixtures/subjects/twin_asserts.cxf.json");

/// A set of one scenario of five ticks, `step_s` apart, with these `inputs`.
fn set(step_s: u32, inputs: &str) -> VectorSet {
    set_to(4 * step_s, step_s, inputs)
}

/// A set of one scenario with these `inputs`, its last tick at `horizon_s`.
fn set_to(horizon_s: u32, step_s: u32, inputs: &str) -> VectorSet {
    let text = format!(
        r#"{{"schema": "oce/vectors/v1", "clock": {{"step_s": {step_s}, "horizon_s": {horizon_s}}},
        "scenarios": [{{"name": "s", "inputs": {{{inputs}}}, "expect": []}}]}}"#
    );
    VectorSet::from_json_bytes(text.as_bytes(), &VerifyLimits::MAX).expect("the set loads")
}

/// Bind `set` to `subject` and hand the bound run to `body`.
fn with_runs<T>(
    set: &VectorSet,
    subject: &[u8],
    body: impl FnOnce(&Runs<'_>, &Bound<'_>) -> T,
) -> T {
    let limits = VerifyLimits::MAX;
    let bound = bind::bind(set, subject, &[], &limits).expect("the set binds");
    let runs = Runs {
        pairing_work: limits.max_total_pairing_work,
        set,
        inputs: &bound.inputs,
        outputs: &bound.outputs,
        edits: &bound.edits,
        scenarios: &bound.scenarios,
        limits: &limits,
        chunk: 2,
    };
    body(&runs, &bound)
}

/// The Reference and the Checked trace of `inputs` on `subject`, as a run makes them.
pub(crate) fn traces(step_s: u32, inputs: &str, subject: &[u8]) -> [Trace; 2] {
    traces_of(&set(step_s, inputs), subject)
}

/// The Reference and the Checked trace of the one scenario of `set` on `subject`.
fn traces_of(set: &VectorSet, subject: &[u8]) -> [Trace; 2] {
    with_runs(set, subject, |runs, bound| {
        [&bound.seed, &bound.checked].map(|document| {
            let scenario = &bound.scenarios[0];
            let engine = started(runs, "scenarios[0]", document, scenario).expect("starts");
            replayed(runs, "scenarios[0]", engine, scenario, &runs.limits.replay)
                .expect("replays")
                .0
        })
    })
}

/// The `signals` subject's inputs with one `(name, value)` replaced.
fn signals(name: &str, value: &str) -> String {
    [
        ("ahu.T", "1.0"),
        ("zone.T", "2.0"),
        ("n", "3"),
        ("b", "true"),
        ("lim", "5.0"),
    ]
    .map(|(input, held)| {
        let value = if input == name { value } else { held };
        format!(r#""{input}": {value}"#)
    })
    .join(", ")
}

/// `from` until 180 s, tick 3, then `to`.
fn at_tick_three(from: &str, to: &str) -> String {
    changed_at(180, from, to)
}

/// `from` until `t`, then `to`.
fn changed_at(t: u32, from: &str, to: &str) -> String {
    format!(r#"[{{"t": 0, "value": {from}}}, {{"t": {t}, "value": {to}}}]"#)
}

#[test]
fn the_two_modes_of_one_scenario_do_not_differ() {
    for (inputs, subject) in [
        (signals("", ""), SIGNALS),
        // Warnings on every tick.
        (signals("b", "false"), SIGNALS),
        // Checked stops at tick 3; the frames before it are the same.
        (
            format!(r#""num": 5.0, "den": {}"#, at_tick_three("1.0", "0.0")),
            RATIO,
        ),
        // Checked refuses the first frame, so it has no output columns at all.
        (r#""num": 5.0, "den": 0.0"#.to_owned(), RATIO),
    ] {
        let [reference, checked] = traces(60, &inputs, subject);
        assert_eq!(reference.meta().execution_mode, ExecutionMode::Reference);
        assert_eq!(checked.meta().execution_mode, ExecutionMode::Checked);
        assert_eq!(difference(&reference, &checked), None, "{inputs}");
    }
}

#[test]
fn another_value_of_each_kind_is_named_by_its_output_and_frame() {
    let [plain, _] = traces(60, &signals("", ""), SIGNALS);
    for (input, from, to, output) in [
        ("lim", "5.0", "5.000000000000001", "limOut"),
        ("n", "3", "4", "nOut"),
        ("b", "true", "false", "bOut"),
    ] {
        let changed = signals(input, &at_tick_three(from, to));
        let [_, other] = traces(60, &changed, SIGNALS);
        let difference = difference(&plain, &other).expect("they differ");
        assert_eq!(
            difference,
            format!("urn:verify:signals#top.{output} has another value at frame 3"),
        );
    }
    // A Real is compared by its bits: the two zeros are equal and differ.
    let zero = |sign: &str| traces(60, &signals("lim", &format!("{sign}0.0")), SIGNALS);
    let ([positive, _], [_, negative]) = (zero(""), zero("-"));
    assert!(difference(&positive, &negative).is_some());
}

#[test]
fn a_difference_on_the_last_frame_both_accept_is_found() {
    // The last frame of the run, tick 4.
    let [plain, _] = traces(60, &signals("", ""), SIGNALS);
    let last = signals("n", &changed_at(240, "3", "4"));
    let [_, other] = traces(60, &last, SIGNALS);
    assert_eq!(
        difference(&plain, &other).as_deref(),
        Some("urn:verify:signals#top.nOut has another value at frame 4")
    );
    // The last frame before a refusal: Checked refuses tick 3, and 5 / 5 at tick 2 is not above 2.
    let [reference, _] = traces(60, r#""num": 5.0, "den": 1.0"#, RATIO);
    let den = r#"[{"t": 0, "value": 1.0}, {"t": 120, "value": 5.0}, {"t": 180, "value": 0.0}]"#;
    let [_, refusing] = traces(60, &format!(r#""num": 5.0, "den": {den}"#), RATIO);
    assert_eq!(refusing.refusals()[0].frame, 3);
    assert_eq!(
        difference(&reference, &refusing).as_deref(),
        Some("urn:verify:ratio#top.high has another value at frame 2")
    );
}

#[test]
fn a_checked_run_that_ends_early_without_a_refusal_is_a_difference() {
    // No engine does this; the shorter trace here is of a shorter clock.
    let short = |inputs: &str| {
        let [_, checked] = traces_of(&set_to(120, 60, inputs), SIGNALS);
        assert!(checked.refusals().is_empty());
        checked
    };
    let plain = signals("", "");
    let [reference, _] = traces(60, &plain, SIGNALS);
    assert_eq!(
        difference(&reference, &short(&plain)).as_deref(),
        Some("Checked ended after 3 of 5 frames and refused none")
    );
    // Nor when Reference refused the frame that Checked never tried.
    let refusing = signals("lim", &at_tick_three("5.0", "11.0"));
    let [reference, _] = traces(60, &refusing, SIGNALS);
    assert_eq!(reference.refusals()[0].frame, 3);
    assert_eq!(
        difference(&reference, &short(&plain)).as_deref(),
        Some("Checked ended after 3 of 4 frames and refused none")
    );
}

#[test]
fn another_time_output_set_or_warning_is_found() {
    let [plain, _] = traces(60, &signals("", ""), SIGNALS);
    let [_, slower] = traces(61, &signals("", ""), SIGNALS);
    assert_eq!(
        difference(&plain, &slower).as_deref(),
        Some("frame 1 has another time")
    );
    let [_, ratio] = traces(60, r#""num": 5.0, "den": 1.0"#, RATIO);
    assert_eq!(
        difference(&plain, &ratio).as_deref(),
        Some("the output sets differ")
    );
    // Two Asserts warn on every tick, and one of them says something else: the same output.
    let text = std::str::from_utf8(TWIN_ASSERTS).expect("UTF-8");
    let reworded = text.replacen("b is false", "b is low", 1);
    let [warned, _] = traces(60, r#""b": false"#, TWIN_ASSERTS);
    let [_, reworded] = traces(60, r#""b": false"#, reworded.as_bytes());
    assert_eq!(warned.diagnostics().len(), 10);
    assert_eq!(
        difference(&warned, &reworded).as_deref(),
        Some("the warnings differ")
    );
}

#[test]
fn a_frame_only_reference_refuses_is_a_difference() {
    // No engine does this; the two traces here are of two input sets.
    let refusing = signals("lim", &at_tick_three("5.0", "11.0"));
    let ([reference, checked], [_, accepting]) = (
        traces(60, &refusing, SIGNALS),
        traces(60, &signals("", ""), SIGNALS),
    );
    assert_eq!(
        difference(&reference, &accepting).as_deref(),
        Some("Checked accepted frame 3, which Reference refused")
    );
    assert_eq!(difference(&reference, &checked), None, "both refuse it");
}

/// The outcome of the Checked step when its document is loaded in Reference execution, or when
/// the Reference run it is held to is another scenario's.
fn misused(own_document: bool, own_reference: bool) -> Result<(), VerifyError> {
    let set = set(60, r#""num": 5.0, "den": 1.0"#);
    let other = self::set(60, r#""num": 1.0, "den": 1.0"#);
    let reference = |set: &VectorSet| {
        with_runs(set, RATIO, |runs, bound| {
            run_scenario(runs, "scenarios[0]", &bound.seed, &bound.scenarios[0])
        })
        .expect("the Reference run")
    };
    let reference = reference(if own_reference { &set } else { &other });
    with_runs(&set, RATIO, |runs, bound| {
        let document = if own_document {
            &bound.checked
        } else {
            &bound.seed
        };
        run(
            runs,
            "scenarios[0]",
            document,
            &bound.scenarios[0],
            &reference,
        )
    })
    .map(|_| ())
}

#[test]
fn a_second_reference_run_is_never_recorded_as_a_checked_one() {
    assert!(misused(true, true).is_ok(), "the control");
    let error = misused(false, true).expect_err("Reference ran twice");
    assert_eq!(
        (error.code(), error.cause(), error.subject()),
        ("replay-failed", Some("engine-setup"), "scenarios[0]")
    );
    assert!(error.detail().contains("not in Checked"), "{error}");
}

#[test]
fn accepted_frames_that_differ_are_the_engines_fault_and_give_no_receipt() {
    let error = misused(true, false).expect_err("another scenario's frames");
    assert_eq!(
        (error.code(), error.cause(), error.subject()),
        (
            "replay-failed",
            Some(EXECUTION_MODES_DIFFER),
            "scenarios[0]"
        )
    );
    assert!(
        error.detail().contains("a fault of the engine")
            && error
                .detail()
                .contains("top.high has another value at frame 0"),
        "{error}"
    );
}
