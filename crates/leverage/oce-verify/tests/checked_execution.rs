//! Every scenario runs twice, in Reference execution and in Checked, the mode a host runs
//! (vectors note, "Both execution modes"; issue #1279): what a frame that only Checked refuses
//! does to a verdict and to a receipt.
//!
//! The `ratio_alarm` subject divides `num` by `den` and compares the quotient with 2, so an
//! infinity or a NaN never reaches its one output, `high`: the comparison with the expectations
//! cannot see it. `switched_ratio` puts the quotient on a Switch that does not select it while
//! `den` is zero. `latched_threshold` holds an equation that overflows, inside a block that uses it
//! on one of its two branches only.

mod support;

use oce_api::{Engine, ExecutionMode};
use oce_replay::{EngineRefusal, ReplayLimits};
use oce_verify::{
    CheckedRefusal, Failure, MutantStatus, Receipt, ReceiptBody, ScenarioReceipt, ScenarioStatus,
    VerifyLimits, VerifyOptions, execution_mode_name,
};

use support::{
    body, edited, named, only_scenario, receipt, refused, run_mutants, run_with, set_of, subject,
};

/// `high` equal to `value` on every tick of the 60 s clock to 1,800 s.
fn high(value: bool) -> String {
    format!(r#"{{"output": "high", "from_s": 0, "to_s": 1800, "equals": {value}}}"#)
}

/// `num` and `den`, each a JSON constant or step list.
fn ratio(num: &str, den: &str) -> String {
    format!(r#""num": {num}, "den": {den}"#)
}

/// `den` 1 until `t`, then `value`.
fn den_from(t: u32, value: &str) -> String {
    format!(r#"[{{"t": 0, "value": 1.0}}, {{"t": {t}, "value": {value}}}]"#)
}

/// The receipt of `scenarios` against the `ratio_alarm` subject.
fn ratio_receipt(scenarios: &[String]) -> Receipt {
    receipt(&set_of(&scenarios.join(", ")), &subject("ratio_alarm"))
}

fn refusal(scenario: &ScenarioReceipt) -> &CheckedRefusal {
    scenario
        .checked
        .refusal
        .as_ref()
        .unwrap_or_else(|| panic!("{} was refused in Checked execution", scenario.name))
}

/// `(executed, refused)` of the Reference run, then of the Checked run.
fn frames(scenario: &ScenarioReceipt) -> [(u64, u64); 2] {
    [&scenario.frames, &scenario.checked.frames].map(|frames| (frames.executed, frames.refused))
}

fn mode_names(receipt: &Receipt) -> Vec<&'static str> {
    receipt
        .header
        .execution_modes
        .as_slice()
        .iter()
        .map(|mode| execution_mode_name(*mode))
        .collect()
}

#[test]
fn a_division_by_zero_that_reaches_no_output_fails_the_vector_and_names_its_site() {
    // 5 / 1 is above 2, 0 / 1 and -5 / 1 are not, and each quotient over zero compares the same
    // way as the one before it: the output never moves, so Reference passes every tick.
    for (num, output, value) in [
        ("5.0", true, "positive-infinity"),
        ("-5.0", false, "negative-infinity"),
        ("0.0", false, "nan"),
    ] {
        let receipt = ratio_receipt(&[named(
            "zero",
            &ratio(num, &den_from(600, "0.0")),
            &high(output),
        )]);
        let scenario = only_scenario(&receipt);
        assert_eq!(scenario.reference_status, ScenarioStatus::Pass, "{num}");
        assert_eq!(scenario.status, ScenarioStatus::Fail, "{num}");
        assert_eq!((scenario.failures.len(), scenario.failures_total), (0, 0));
        assert_eq!(scenario.instants.passed, 31, "{num}");
        assert_eq!(frames(scenario), [(31, 0), (10, 1)], "{num}");
        let refusal = refusal(scenario);
        assert_eq!((refusal.t, refusal.tick), (600.0, 10));
        assert_eq!(refusal.refusal, EngineRefusal::Numeric);
        assert_eq!(refusal.subject(), Some("urn:verify:ratio#top.ratio"));
        assert_eq!(refusal.block(), Some("CDL.Reals.Divide"));
        assert_eq!(refusal.value(), Some(value));
        assert_eq!(refusal.pass(), Some("emit"));
        assert_eq!(refusal.site().as_deref(), Some("output port 0"));
        assert!(!receipt.header.passed);
        assert_eq!(body(&receipt).status, ScenarioStatus::Fail);
        // Both ran, whatever came of it.
        assert_eq!(mode_names(&receipt), ["reference", "checked"]);
    }
}

#[test]
fn a_refusal_names_its_own_tick_from_the_first_frame_to_the_last() {
    for (t, den, tick) in [
        (0.0, "0.0".to_owned(), 0),
        (60.0, den_from(60, "0.0"), 1),
        (900.0, den_from(900, "0.0"), 15),
        (1800.0, den_from(1800, "0.0"), 30),
    ] {
        let receipt = ratio_receipt(&[named("zero", &ratio("5.0", &den), &high(true))]);
        let scenario = only_scenario(&receipt);
        assert_eq!(frames(scenario), [(31, 0), (tick, 1)], "{tick}");
        assert_eq!((refusal(scenario).t, refusal(scenario).tick), (t, tick));
        assert_eq!(scenario.reference_status, ScenarioStatus::Pass, "{tick}");
        assert_eq!(scenario.status, ScenarioStatus::Fail, "{tick}");
    }
}

#[test]
fn a_refusal_in_the_second_of_three_vectors_stops_neither_of_the_others() {
    let receipt = ratio_receipt(&[
        named("before", &ratio("5.0", "1.0"), &high(true)),
        named("zero", &ratio("5.0", &den_from(120, "0.0")), &high(true)),
        named("after", &ratio("1.0", "1.0"), &high(false)),
    ]);
    let body = body(&receipt);
    let verdicts: Vec<_> = body
        .scenarios
        .iter()
        .map(|s| (s.name.as_str(), s.status, s.checked.refusal.is_some()))
        .collect();
    assert_eq!(
        verdicts,
        [
            ("before", ScenarioStatus::Pass, false),
            ("zero", ScenarioStatus::Fail, true),
            ("after", ScenarioStatus::Pass, false),
        ]
    );
    let counts: Vec<_> = body.scenarios.iter().map(frames).collect();
    assert_eq!(
        counts,
        [[(31, 0), (31, 0)], [(31, 0), (2, 1)], [(31, 0), (31, 0)]]
    );
    let (reference, checked) = (&body.totals.frames, &body.totals.checked_frames);
    assert_eq!((reference.executed, reference.refused), (93, 0));
    assert_eq!((checked.executed, checked.refused), (64, 1));
    let scenarios = &body.totals.scenarios;
    assert_eq!((scenarios.pass, scenarios.fail), (2, 1));
    assert_eq!(body.totals.failures, 0, "no expectation failed");
    assert!(!receipt.header.passed);
}

#[test]
fn every_refused_vector_reports_its_own_first_refusal() {
    // In `first` the divisor is zero twice, over 5 and then over 0; the record is the earlier
    // infinity, not the later NaN.
    let twice = r#"[{"t": 0, "value": 1.0}, {"t": 180, "value": 0.0}, {"t": 240, "value": 1.0},
        {"t": 600, "value": 0.0}]"#;
    let num = r#"[{"t": 0, "value": 5.0}, {"t": 600, "value": 0.0}]"#;
    let receipt = ratio_receipt(&[
        named("first", &ratio(num, twice), ""),
        named("second", &ratio("0.0", &den_from(300, "0.0")), &high(false)),
    ]);
    let seen: Vec<_> = body(&receipt)
        .scenarios
        .iter()
        .map(|s| (refusal(s).tick, refusal(s).value()))
        .collect();
    assert_eq!(
        seen,
        [(3, Some("positive-infinity")), (5, Some("nan"))],
        "one record each"
    );
}

#[test]
fn a_wrong_result_and_a_refusal_are_both_kept() {
    // Expected false where 5 / 1 is above 2: wrong from tick 0, and refused at tick 10.
    let receipt = ratio_receipt(&[named(
        "both",
        &ratio("5.0", &den_from(600, "0.0")),
        &high(false),
    )]);
    let scenario = only_scenario(&receipt);
    assert_eq!(scenario.reference_status, ScenarioStatus::Fail);
    assert_eq!(scenario.status, ScenarioStatus::Fail);
    assert_eq!(scenario.failures_total, 31);
    assert!(matches!(
        scenario.failures[0],
        Failure::ValueMismatch { t: 0.0, .. }
    ));
    assert_eq!(refusal(scenario).tick, 10);
}

#[test]
fn a_vector_that_checks_nothing_still_fails_on_a_refusal() {
    let receipt = ratio_receipt(&[named("unchecked", &ratio("5.0", "0.0"), "")]);
    let scenario = only_scenario(&receipt);
    assert_eq!(scenario.reference_status, ScenarioStatus::NoData);
    assert_eq!(scenario.status, ScenarioStatus::Fail);
    assert_eq!(body(&receipt).status, ScenarioStatus::Fail);
}

#[test]
fn a_rule_both_modes_accept_passes_and_says_that_both_ran() {
    let receipt = ratio_receipt(&[
        named("above", &ratio("5.0", "1.0"), &high(true)),
        named("below", &ratio("1.0", "1.0"), &high(false)),
    ]);
    assert!(receipt.header.passed);
    assert_eq!(mode_names(&receipt), ["reference", "checked"]);
    assert!(
        receipt
            .header
            .execution_modes
            .contains(ExecutionMode::Checked)
    );
    for scenario in &body(&receipt).scenarios {
        assert_eq!(scenario.status, ScenarioStatus::Pass);
        assert_eq!(scenario.reference_status, ScenarioStatus::Pass);
        assert!(scenario.checked.refusal.is_none());
        assert_eq!(frames(scenario), [(31, 0), (31, 0)]);
    }
}

#[test]
fn a_set_that_runs_nothing_claims_no_mode() {
    let receipt = receipt(&set_of(""), &subject("ratio_alarm"));
    assert!(mode_names(&receipt).is_empty());
    assert!(!receipt.header.passed);
    assert!(
        receipt
            .to_canonical_json()
            .contains("\"execution_modes\": []")
    );
}

#[test]
fn a_switch_after_a_divide_guards_nothing_and_one_before_it_does() {
    let vectors = |equals: &str| {
        set_of(&named(
            "guarded",
            &ratio("5.0", "0.0"),
            &format!(r#"{{"output": "y", "from_s": 0, "to_s": 1800, "equals": {equals}}}"#),
        ))
    };
    let after = subject("switched_ratio");
    let late = receipt(&vectors("5.0"), &after);
    let scenario = only_scenario(&late);
    // The Switch gives `num` on every tick, so the comparison sees nothing wrong.
    assert_eq!(scenario.reference_status, ScenarioStatus::Pass);
    assert_eq!(scenario.status, ScenarioStatus::Fail);
    assert_eq!(frames(scenario), [(31, 0), (0, 1)]);
    let refusal = refusal(scenario);
    assert_eq!(
        (refusal.tick, refusal.value()),
        (0, Some("positive-infinity"))
    );
    assert_eq!(refusal.subject(), Some("urn:verify:switched#top.ratio"));
    assert_eq!(refusal.site().as_deref(), Some("output port 0"));
    // The same three blocks with the Switch before the Divide: it chooses the divisor, `num` while
    // `den` is zero, and `num` over itself is 1.
    let node = |path: &str| format!(r##"{{"@id": "urn:verify:switched#top.{path}"}}"##);
    let to = |path: &str| format!(r#""S231:isConnectedTo": {}}}"#, node(path));
    let den = |path: &str| format!("[{}, {}]", node(path), node("pos.u"));
    let before = edited(
        &after,
        &[
            (&to("y"), &to("ratio.u2")),
            (&to("pick.u1"), &to("y")),
            (&den("ratio.u2"), &den("pick.u1")),
        ],
    );
    let early = receipt(&vectors("1.0"), &before);
    assert!(early.header.passed);
    assert_eq!(frames(only_scenario(&early)), [(31, 0), (31, 0)]);
}

#[test]
fn an_overflow_that_stays_inside_a_block_is_accepted_until_the_block_uses_it() {
    // `t + h` is the largest Real twice over, an infinity, and only a latched `low` reads it. A
    // `u` at the largest Real is not below `t`, so `low` stays false and nothing reads it.
    let largest = "1.7976931348623157e308";
    let low = |value: &str, to: u32| {
        format!(r#"{{"output": "low", "from_s": 0, "to_s": {to}, "equals": {value}}}"#)
    };
    let latched = subject("latched_threshold");
    let quiet = receipt(
        &set_of(&named(
            "inactive",
            &format!(r#""u": {largest}"#),
            &low("false", 1800),
        )),
        &latched,
    );
    assert!(quiet.header.passed);
    assert_eq!(frames(only_scenario(&quiet)), [(31, 0), (31, 0)]);
    // From 300 s `u` is below `t`: `low` latches there, and the frame after it reads `t + h`.
    let used = receipt(
        &set_of(&named(
            "active",
            &format!(r#""u": [{{"t": 0, "value": {largest}}}, {{"t": 300, "value": 0.0}}]"#),
            &low("false", 240),
        )),
        &latched,
    );
    let scenario = only_scenario(&used);
    assert_eq!(scenario.reference_status, ScenarioStatus::Pass);
    assert_eq!(scenario.status, ScenarioStatus::Fail);
    let refusal = refusal(scenario);
    assert_eq!(refusal.tick, 6);
    assert_eq!(refusal.subject(), Some("urn:verify:latched#top.below"));
    assert_eq!(refusal.block(), Some("CDL.Reals.LessThreshold"));
    assert_eq!(
        refusal.site().as_deref(),
        Some("expression upper-hysteresis-threshold")
    );
}

#[test]
fn a_frame_both_modes_refuse_is_in_both_records() {
    // `lim` is bounded to [0, 10]: neither mode takes 11, and neither value is non-finite.
    let inputs = r#""ahu.T": 1.0, "zone.T": 2.0, "n": 3, "b": true, "lim": [{"t": 0, "value": 5.0}, {"t": 120, "value": 11.0}]"#;
    let receipt = receipt(&support::one(inputs, ""), &subject("signals"));
    let scenario = only_scenario(&receipt);
    assert_eq!(scenario.reference_status, ScenarioStatus::Fail);
    assert!(matches!(
        scenario.failures.as_slice(),
        [Failure::FrameRefused {
            t: 120.0,
            refusal: EngineRefusal::InputDomain
        }]
    ));
    assert_eq!(frames(scenario), [(2, 1), (2, 1)]);
    let refusal = refusal(scenario);
    assert_eq!(refusal.refusal, EngineRefusal::InputDomain);
    assert_eq!((refusal.tick, refusal.t), (2, 120.0));
    assert!(refusal.numeric.is_none());
    assert_eq!((refusal.subject(), refusal.block()), (None, None));
    assert_eq!((refusal.value(), refusal.site()), (None, None));
}

/// `text` with one mutant, `m.cxf.json`, listed.
fn with_mutant(text: &str) -> String {
    text.replacen(
        r#""scenarios":"#,
        r#""mutants": [{"path": "m.cxf.json"}], "scenarios":"#,
        1,
    )
}

/// `ratio_alarm` with its operands swapped: `den / num`.
fn swapped() -> Vec<(String, Vec<u8>)> {
    let swapped = edited(
        &subject("ratio_alarm"),
        &[
            (r#""@id": "urn:verify:ratio#top.ratio.u1"}},"#, "NUM"),
            (r#""@id": "urn:verify:ratio#top.ratio.u2"}},"#, "DEN"),
            ("NUM", r#""@id": "urn:verify:ratio#top.ratio.u2"}},"#),
            ("DEN", r#""@id": "urn:verify:ratio#top.ratio.u1"}},"#),
        ],
    );
    vec![("m.cxf.json".to_owned(), swapped)]
}

#[test]
fn a_mutant_only_checked_would_refuse_is_scored_on_its_reference_run_alone() {
    // On the subject -0 / 1 is not above 2. The mutant's 1 / -0 is negative infinity, not above 2
    // either: the same output on every tick, so nothing catches it, and it says it survived.
    let text = with_mutant(&set_of(&named("s", &ratio("-0.0", "1.0"), &high(false))));
    let run = run_mutants(&text, &subject("ratio_alarm"), &swapped()).expect("a receipt");
    assert!(run.receipt.header.passed);
    let section = body(&run.receipt).mutants.as_ref().expect("a section");
    assert_eq!((section.caught, section.total), (0, 1));
    assert_eq!(section.entries[0].status, MutantStatus::Survived);
    // The mutant alone, as a subject, is what Checked refuses.
    let alone = receipt(
        &set_of(&named("s", &ratio("-0.0", "1.0"), &high(false))),
        &swapped()[0].1,
    );
    assert_eq!(only_scenario(&alone).reference_status, ScenarioStatus::Pass);
    assert_eq!(refusal(only_scenario(&alone)).tick, 0);
}

#[test]
fn a_subject_only_checked_refuses_scores_no_mutant() {
    let text = with_mutant(&set_of(&named("s", &ratio("5.0", "0.0"), &high(true))));
    let run = run_mutants(&text, &subject("ratio_alarm"), &swapped()).expect("a receipt");
    let ReceiptBody::Vectors(body) = &run.receipt.body else {
        panic!("a vector receipt");
    };
    assert_eq!(
        body.mutants.as_ref().expect("a section").entries[0].status,
        MutantStatus::NotRun
    );
}

#[test]
fn a_subject_only_checked_refuses_to_load_is_an_error_that_names_the_mode() {
    // `Pulse` seeds its output with amplitude + offset, an infinity: a Checked engine has no
    // initial state to start from, so there is no run to put in a receipt.
    let pulse = subject("pulse");
    let _ = Engine::with_execution_mode(ExecutionMode::Reference)
        .load_cxf(&pulse)
        .expect("Reference execution loads it");
    let error = refused(&set_of(&named("s", "", "")), &pulse);
    assert_eq!(
        (error.code(), error.subject()),
        ("subject-load-failed", "subject")
    );
    assert!(
        error.detail().starts_with("in Checked execution"),
        "{error}"
    );
}

#[test]
fn a_parameter_edit_only_checked_refuses_is_refused_at_bind() {
    // The same overflow brought in by an edit: the engine refuses to resume with it.
    let finite = edited(&subject("pulse"), &[("1.7976931348623157e308", "1.0")]);
    let text = |amplitude: &str| {
        set_of(&format!(
            r#"{{"name": "s", "params": {{"wave.amplitude": {amplitude}, "wave.offset": {amplitude}}}, "inputs": {{}}, "expect": []}}"#
        ))
    };
    assert_eq!(
        frames(only_scenario(&receipt(&text("2.0"), &finite))),
        [(31, 0), (31, 0)]
    );
    let error = refused(&text("1.7976931348623157e308"), &finite);
    assert_eq!(
        (error.code(), error.cause(), error.subject()),
        ("replay-failed", Some("engine-setup"), "scenarios[0]")
    );
    assert!(
        error.detail().starts_with("in Checked execution"),
        "{error}"
    );
}

#[test]
fn both_traces_of_a_scenario_share_one_replays_trace_bytes() {
    let text = support::one(support::SIGNALS_INPUTS, "");
    let signals = subject("signals");
    let under = |max_trace_bytes| VerifyOptions {
        limits: VerifyLimits {
            replay: ReplayLimits {
                max_trace_bytes,
                ..ReplayLimits::MAX
            },
            ..VerifyLimits::MAX
        },
        keep_traces: true,
        ..VerifyOptions::default()
    };
    let one = run_with(&text, &signals, &under(1 << 20))
        .expect("roomy")
        .traces[0]
        .1
        .byte_size();
    // The subject warns nothing and refuses nothing, so the two traces are the same size.
    assert!(run_with(&text, &signals, &under(2 * one)).is_ok());
    let cap = 2 * one - 1;
    let error = run_with(&text, &signals, &under(cap)).expect_err("one byte short");
    assert_eq!(
        (error.code(), error.cause(), error.subject()),
        ("replay-failed", Some("trace-too-large"), "scenarios[0]")
    );
    assert!(
        error.detail().starts_with("in Checked execution"),
        "{error}"
    );
    // It names the limit the caller set, not what the Reference trace left of it.
    assert!(
        error.detail().contains(&format!(" {cap} bytes together")),
        "{error}"
    );
}
