//! Independent reload oracle and observations at the trial and replay boundaries.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use oce_api::{Engine, ExecutionMode, Value};
use oce_replay::{EngineRefusal, RefusalRow, Trace};

use crate::{
    MutantStatus, VectorInputs, VectorSet, VerifyError, VerifyLimits, VerifyOptions, run_vectors,
};

#[path = "../tests/support/receipt_cases.rs"]
mod receipt_cases;
#[path = "../tests/support/mod.rs"]
pub(crate) mod support;
use support::{body, edited, load, subject};

#[derive(Default, Debug, PartialEq)]
struct Evidence {
    tables: Vec<(String, Vec<(String, String)>)>,
    runs: Vec<ReplayEvidence>,
}

#[derive(Debug, PartialEq)]
struct ReplayEvidence {
    id: Option<String>,
    bytes: Vec<u8>,
    refused: Option<(u64, EngineRefusal)>,
    // Canonical trace bytes omit the facade's refusal message.
    refusals: Vec<RefusalRow>,
}

#[derive(Default)]
struct Capture {
    loads: BTreeMap<Vec<u8>, usize>,
    evidence: Evidence,
    live: usize,
    validation_peak: usize,
    scoring_peak: usize,
    scoring: bool,
    modes: Vec<ExecutionMode>,
    fail_validation: Option<usize>,
    id_reads: usize,
}

thread_local! {
    static RELOAD: Cell<bool> = const { Cell::new(false) };
    static LOADS: Cell<usize> = const { Cell::new(0) };
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

struct Scope {
    reload: bool,
    loads: usize,
    capture: Option<Capture>,
}

impl Scope {
    fn enter(reload: bool, capture: Option<Capture>) -> Self {
        Self {
            reload: RELOAD.replace(reload),
            loads: LOADS.replace(0),
            capture: CAPTURE.replace(capture),
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        RELOAD.set(self.reload);
        LOADS.set(self.loads);
        CAPTURE.set(self.capture.take());
    }
}

fn observe(f: impl FnOnce(&mut Capture)) {
    CAPTURE.with_borrow_mut(|slot| {
        if let Some(capture) = slot {
            f(capture);
        }
    });
}

/// Travels with the seed, including when a document moves into a collection.
pub(crate) struct LiveSeed;

impl LiveSeed {
    pub(crate) fn new() -> Self {
        observe(|c| {
            c.live += 1;
            let peak = if c.scoring {
                &mut c.scoring_peak
            } else {
                &mut c.validation_peak
            };
            *peak = (*peak).max(c.live);
        });
        Self
    }
}

impl Drop for LiveSeed {
    fn drop(&mut self) {
        observe(|c| c.live -= 1);
    }
}

pub(crate) fn scoring() {
    observe(|c| {
        c.scoring = true;
        c.scoring_peak = c.live;
    });
}

pub(crate) fn read_id() {
    observe(|c| c.id_reads += 1);
}

/// Holding a generation reference makes this particular load non-pristine.
pub(crate) fn validation(engine: &Engine) -> Option<oce_api::FrameSlots> {
    let mut slots = None;
    observe(|c| {
        if c.fail_validation == Some(c.modes.len()) {
            slots = Some(engine.frame_slots().unwrap());
        }
        c.modes.push(engine.execution_mode());
    });
    slots
}

pub(crate) fn reloading() -> bool {
    RELOAD.get()
}

pub(crate) fn loaded(bytes: &[u8]) {
    LOADS.set(LOADS.get() + 1);
    CAPTURE.with_borrow_mut(|slot| {
        if let Some(capture) = slot {
            *capture.loads.entry(bytes.to_vec()).or_default() += 1;
        }
    });
}

/// Fan one input out to a bank, observing the first leaf. Fill the few
/// remaining bytes with whitespace to match the original probe's byte count.
fn hysteresis_bank() -> Vec<u8> {
    let template = String::from_utf8(subject("hysteresis"))
        .unwrap()
        .replace("urn:verify:hysteresis#top", "urn:b#r");
    let mut doc: serde_json::Value = serde_json::from_str(&template).unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    let mut root = nodes[0].clone();
    let mut input = nodes[6].clone();
    let mut blocks = Vec::new();
    let mut targets = Vec::new();
    let mut bank = Vec::new();
    for i in 0..950 {
        let id = format!("urn:b#r.b{i}");
        blocks.push(serde_json::json!({"@id": id}));
        targets.push(serde_json::json!({"@id": format!("{id}.u")}));
        for node in &nodes[1..6] {
            let mut leaf: serde_json::Value =
                serde_json::from_str(&node.to_string().replace("urn:b#r.hys", &id)).unwrap();
            if i != 0 {
                leaf.as_object_mut().unwrap().remove("S231:isConnectedTo");
            }
            bank.push(leaf);
        }
    }
    root["S231:containsBlock"] = blocks.into();
    input["S231:isConnectedTo"] = targets.into();
    bank.extend([root, input, nodes[7].clone()]);
    *nodes = bank;
    let mut bytes = doc.to_string().into_bytes();
    assert!(bytes.len() <= 835_333, "{}", bytes.len());
    bytes.resize(835_333, b' ');
    bytes
}

#[test]
#[ignore = "wall-clock evidence only; run explicitly in dev and release"]
#[allow(
    clippy::print_stdout,
    reason = "report timing evidence without a latency assertion"
)]
fn short_clocks_measure_the_cost_of_repeated_starts() {
    let bank = hysteresis_bank();
    let small = subject("hysteresis");
    let copies: Vec<_> = (3..11)
        .map(|i| {
            (
                format!("m{i}"),
                edited(&small, &[(r#""2.0""#, &format!("\"{i}.0\""))]),
            )
        })
        .collect();
    let mutants: Vec<_> = copies
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    for (doc, count, horizon, supplied, expected) in [
        (&bank, 256, 0, &mutants[..0], [514, 2]),
        (&small, 16, 30, &mutants[..], [170, 18]),
    ] {
        let rows = (0..count)
            .map(|i| {
                support::named(
                    &format!("s{i}"),
                    r#""u":0"#,
                    &format!(r#"{{"output":"y","from_s":0,"to_s":{horizon},"equals":false}}"#),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let mut text = support::set_on("1", &horizon.to_string(), &rows);
        if !supplied.is_empty() {
            let paths = supplied
                .iter()
                .map(|(p, _)| format!(r#"{{"path":"{p}"}}"#))
                .collect::<Vec<_>>()
                .join(",");
            text = text.replace(
                "\"scenarios\":",
                &format!("\"mutants\":[{paths}],\"scenarios\":"),
            );
        }
        let set = load(&text).unwrap();
        let inputs = VectorInputs::new(doc).with_mutants(supplied);
        let mut previous = None;
        for (reload, loads) in [true, false].into_iter().zip(expected) {
            let _scope = Scope::enter(reload, None);
            let start = std::time::Instant::now();
            let result = run_vectors(&set, &inputs, &VerifyOptions::default()).unwrap();
            println!(
                "bytes={} scenarios={count} reload={reload} loads={} elapsed={:?}",
                doc.len(),
                LOADS.get(),
                start.elapsed()
            );
            assert_eq!(LOADS.get(), loads);
            assert!(result.receipt.header.passed);
            let bytes = result.receipt.to_canonical_json();
            if let Some(old) = previous.replace(bytes.clone()) {
                assert_eq!(old, bytes);
            }
        }
    }
}

pub(crate) fn parameters(engine: &Engine, place: &str) {
    CAPTURE.with_borrow_mut(|slot| {
        if let Some(capture) = slot {
            let table = engine
                .params()
                .iter()
                .map(|(path, value, _)| {
                    let exact = match value {
                        Value::Real(x) => format!("Real({:016x})", x.to_bits()),
                        other => format!("{other:?}"),
                    };
                    (path, exact)
                })
                .collect();
            capture.evidence.tables.push((place.to_owned(), table));
        }
    });
}

pub(crate) fn frames(trace: &Trace, refused: Option<(u64, EngineRefusal)>, id: &Option<String>) {
    CAPTURE.with_borrow_mut(|slot| {
        if let Some(capture) = slot {
            // Raw time/value bits and all ordered diagnostics, before comparison caps.
            capture.evidence.runs.push(ReplayEvidence {
                id: id.clone(),
                bytes: trace.canonical_bytes(),
                refused,
                refusals: trace.refusals().to_vec(),
            });
        }
    });
}

#[test]
fn reload_and_seed_match_every_checked_in_receipt_at_every_chunk_size() {
    let cases = receipt_cases::goldens();
    assert_eq!(cases.len(), 11);
    for case in cases {
        let expected = support::fixture_bytes(case.receipt);
        let set = VectorSet::from_json_bytes(&case.set, &VerifyLimits::default()).unwrap();
        let mutants = case.mutant_inputs();
        let inputs = VectorInputs::new(&case.subject).with_mutants(&mutants);
        for chunk_frames in [0, 1, 7, usize::MAX] {
            let [reloads, starts] = [true, false].map(|reload| {
                let _scope = Scope::enter(reload, None);
                let options = VerifyOptions {
                    chunk_frames,
                    ..VerifyOptions::default()
                };
                let receipt = run_vectors(&set, &inputs, &options).unwrap().receipt;
                assert_eq!(
                    receipt.to_canonical_json().as_bytes(),
                    expected,
                    "{} reload={reload}, chunk={chunk_frames}",
                    case.name
                );
                LOADS.get()
            });
            if set.scenarios().len() > 1 {
                assert!(reloads > starts, "{} chunk={chunk_frames}", case.name);
            }
        }
    }
}

fn compare(
    set: &VectorSet,
    inputs: &VectorInputs<'_>,
    counts: &[(usize, usize)],
) -> Result<crate::Receipt, VerifyError> {
    let run = |reload| {
        let _scope = Scope::enter(reload, Some(Capture::default()));
        let result = run_vectors(set, inputs, &VerifyOptions::default()).map(|run| run.receipt);
        let capture = CAPTURE.take().unwrap();
        let docs = std::iter::once(inputs.subject).chain(inputs.mutants.iter().map(|(_, b)| *b));
        assert_eq!(counts.len(), inputs.mutants.len() + 1);
        let mut expected = BTreeMap::new();
        for (doc, &(before, after)) in docs.zip(counts) {
            *expected.entry(doc.to_vec()).or_default() += if reload { before } else { after };
        }
        assert_eq!(capture.loads, expected);
        if result.is_err() {
            assert!(capture.evidence.runs.is_empty());
        } else {
            // In the reload oracle every load beyond initial validation is
            // exactly one trial or scenario, each with one observed table. The
            // subject is validated once in each execution mode, a mutant once.
            let validated = std::iter::once(2).chain(std::iter::repeat(1));
            let starts: usize = counts
                .iter()
                .zip(validated)
                .map(|((before, _), validated)| before - validated)
                .sum();
            assert_eq!(capture.evidence.tables.len(), starts);
            assert!(capture.evidence.runs.len() >= 2 * set.scenarios().len());
            assert_eq!(
                capture.id_reads,
                capture
                    .evidence
                    .runs
                    .iter()
                    .filter(|r| r.id.is_some())
                    .count()
            );
        }
        (result, capture.evidence)
    };
    let (old, reference) = run(true);
    let (new, actual) = run(false);
    assert_eq!(reference, actual);
    assert_eq!(
        old.as_ref().map(|r| r.to_canonical_json()),
        new.as_ref().map(|r| r.to_canonical_json())
    );
    new
}

fn ahu_run(fail_subject: bool, capture: Capture) -> (Result<crate::Receipt, VerifyError>, Capture) {
    let _scope = Scope::enter(false, Some(capture));
    let mut text = support::mutant_set();
    if fail_subject {
        text = text.replacen("\"equals\": false", "\"equals\": true", 1);
    }
    let result = support::run_mutants(
        &text,
        &support::library_subject("AHU-0016"),
        &support::ahu_mutants(),
    );
    (result.map(|run| run.receipt), CAPTURE.take().unwrap())
}

#[test]
fn validation_holds_the_subject_in_both_modes_and_one_mutant_and_scoring_only_one_mutant() {
    let (result, c) = ahu_run(false, Capture::default());
    assert!(result.unwrap().header.passed);
    assert_eq!(c.validation_peak, 3, "validation peak");
    assert_eq!(c.scoring_peak, 1, "scoring peak");
    assert_eq!(c.live, 0);
}

fn assert_ahu_loads(c: &Capture, per_mutant: usize) {
    let mutants = support::ahu_mutants();
    assert_eq!(
        c.loads.values().sum::<usize>(),
        2 + per_mutant * mutants.len()
    );
    // One load for each execution mode.
    assert_eq!(c.loads[&support::library_subject("AHU-0016")], 2);
    for (_, bytes) in mutants {
        assert_eq!(c.loads[&bytes], per_mutant);
    }
}

#[test]
fn scored_mutants_load_once_for_validation_and_once_for_all_scenarios() {
    let (result, c) = ahu_run(false, Capture::default());
    assert!(result.unwrap().header.passed);
    assert_ahu_loads(&c, 2);
}

#[test]
fn failing_subject_leaves_every_mutant_at_one_validation_load() {
    let (result, c) = ahu_run(true, Capture::default());
    assert!(!result.unwrap().header.passed);
    assert_ahu_loads(&c, 1);
}

#[test]
fn unedited_subject_and_mutant_scenarios_skip_edited_content_id_reads() {
    let (result, c) = ahu_run(false, Capture::default());
    assert!(result.unwrap().header.passed);
    assert!(!c.evidence.runs.is_empty());
    assert_eq!(c.id_reads, 0);
}

#[test]
fn every_mutant_is_validated_in_reference_mode() {
    let (result, c) = ahu_run(false, Capture::default());
    assert!(result.unwrap().header.passed);
    assert_eq!(c.modes, [ExecutionMode::Reference; 3]);
}

#[test]
fn validation_seed_failure_names_the_offending_mutant_before_replay() {
    let (result, c) = ahu_run(
        false,
        Capture {
            fail_validation: Some(1),
            ..Capture::default()
        },
    );
    let error = result.unwrap_err();
    assert_eq!(error.code(), "replay-failed");
    assert_eq!(error.cause(), Some("engine-setup"));
    assert_eq!(error.subject(), "mutants[1]");
    assert!(c.evidence.runs.is_empty());
    assert_eq!(c.live, 0);
}

#[test]
fn two_pass_edits_and_clock_restart_are_isolated_through_first_catch_and_survival() {
    let doc = subject("hysteresis");
    let caught = edited(&doc, &[(r#""2.0""#, r#""4.0""#)]);
    let survivor = edited(&doc, &[(r#""2.0""#, r#""2.5""#)]);
    let mutants = [("a", caught.as_slice()), ("b", survivor.as_slice())];
    let inputs = VectorInputs::new(&doc).with_mutants(&mutants);
    let text = r#"{"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":8},
        "mutants":[{"path":"a"},{"path":"b"}],"scenarios":[
        {"name":"lower","params":{"uLow":-2,"uHigh":-1},"inputs":{"u":0},
         "expect":[{"output":"y","from_s":0,"to_s":8,"equals":true}]},
        {"name":"original","inputs":{"u":[{"t":0,"value":3},{"t":1,"value":1.5}]},
         "expect":[{"output":"y","from_s":0,"to_s":8,"equals":true}]},
        {"name":"raise","params":{"uLow":10,"uHigh":20},"inputs":{"u":5},
         "expect":[{"output":"y","from_s":0,"to_s":8,"equals":false}]},
        {"name":"repeat","params":{"uLow":-2,"uHigh":-1},"inputs":{"u":0},
         "expect":[{"output":"y","from_s":0,"to_s":8,"equals":true}]}]}"#;
    let receipt = compare(&load(text).unwrap(), &inputs, &[(14, 2), (5, 2), (7, 2)]).unwrap();
    let result = body(&receipt);
    let ids: Vec<_> = result.scenarios.iter().map(|s| &s.content_id).collect();
    assert!(ids[0].is_some() && ids[1].is_none() && ids[2].is_some());
    assert_ne!(ids[0], ids[2]);
    assert_eq!(ids[0], ids[3]);
    let entries = &result.mutants.as_ref().unwrap().entries;
    assert_eq!(entries[0].caught_by.as_ref().unwrap().scenario, "original");
    assert_eq!(entries[1].status, MutantStatus::Survived);
    let failed = load(&text.replacen("\"equals\":true", "\"equals\":false", 1)).unwrap();
    let receipt = compare(&failed, &inputs, &[(14, 2), (3, 1), (3, 1)]).unwrap();
    assert!(
        body(&receipt)
            .mutants
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .all(|e| e.status == MutantStatus::NotRun)
    );
}

#[test]
fn delay_restarts_at_zero_with_the_current_scenarios_period() {
    let rows = [Some(300), None, Some(600), Some(300)]
        .into_iter()
        .enumerate()
        .map(|(i, delay)| {
            let params = delay.map_or_else(String::new, |seconds| {
                format!(r#""params":{{"delayTime":{seconds}}},"#)
            });
            let at = delay.unwrap_or(900);
            let before = at - 60;
            format!(
                r#"{{"name":"s{i}",{params}"inputs":{{"Valve_Position_Command__Heating_Valve":20,"Valve_Position_Command__Cooling_Valve":30}},
                "expect":[{{"output":"yFault","from_s":0,"to_s":{before},"equals":false}},
                {{"output":"yFault","from_s":{at},"to_s":1200,"equals":true}}]}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let set = load(&support::set_on("60", "1200", &rows)).unwrap();
    let doc = support::library_subject("AHU-0016");
    assert!(
        compare(&set, &VectorInputs::new(&doc), &[(14, 2)])
            .unwrap()
            .header
            .passed
    );
}

#[test]
fn untruncated_warnings_and_a_refusal_do_not_leak_to_the_next_scenario() {
    let scenario = |name, inputs| {
        support::named(
            name,
            inputs,
            r#"{"output":"limOut","from_s":0,"to_s":30,"equals":5}"#,
        )
    };
    let normal = support::SIGNALS_INPUTS;
    let scenarios = [
        scenario("warn", &normal.replace("true", "false")),
        scenario("refuse", &normal.replace("5.0", "11.0")),
        scenario("clean", normal),
    ]
    .join(",");
    let set = load(&support::set_on("1", "30", &scenarios)).unwrap();
    let receipt = compare(&set, &VectorInputs::new(&subject("signals")), &[(8, 2)]).unwrap();
    let rows = &body(&receipt).scenarios;
    assert_eq!(rows[0].warnings_total, 31);
    assert_eq!(rows[0].warnings.len(), 16);
    assert_eq!(rows[1].frames.refused, 1);
    assert_eq!(rows[2].frames.executed, 31);
    assert_eq!(rows[2].warnings_total, 0);
}

#[test]
fn invalid_mutants_keep_the_exact_bind_refusal_before_any_frame() {
    let doc = subject("threshold");
    for (mutant, code, trials) in [
        (subject("threshold_integer"), "mutant-param-refused", 1),
        (b"{".to_vec(), "mutant-load-failed", 0),
        (subject("signals"), "mutant-boundary-differs", 0),
        (doc.clone(), "mutant-identical", 0),
    ] {
        let set = load(
            r#"{"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":1},
            "mutants":[{"path":"bad"}],"scenarios":[{"name":"trial","params":{"cmp.t":2.5},
            "inputs":{"u":1},"expect":[]}]}"#,
        )
        .unwrap();
        let mutants = [("bad", mutant.as_slice())];
        let inputs = VectorInputs::new(&doc).with_mutants(&mutants);
        assert_eq!(
            compare(&set, &inputs, &[(4, 2), (1 + trials, 1)])
                .unwrap_err()
                .code(),
            code
        );
    }
}
