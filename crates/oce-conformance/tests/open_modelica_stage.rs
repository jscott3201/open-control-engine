//! `CDL.Integers.Stage` at `holdDuration = 0` and above against OpenModelica 1.25.1 running the
//! pinned `Stage.mo` (issue #874).
//!
//! `StagePilot` (`tools/openmodelica-event-reference/events/`, `regenerate.sh ... stage`) drives
//! fifteen input traces at twenty 1 s frames with `u` held, each into a `Stage` at
//! `holdDuration = 0` and one at a hold above 0, at `n` = 1, 2 and 4. Every NaN-free trace
//! drives each `Stage` twice, from a variable set inside the frame's own sample event and from a
//! held table; the two copies agree at every frame. The engine runs the same block with the same
//! parameters through the facade at the same frames.
//!
//! **What OpenModelica confirms as upstream's behaviour** (the engine equals it at every frame):
//! at `holdDuration = 0` the output stays at `pre_y_start` when `u` starts above `h`, never
//! leaves the top stage `n` once it is there, and never leaves 0 once a negative sample took it
//! there. The `when` condition `checkUpper or not checkLower` is then true for good and has no
//! rising edge left. With a hold, `time >= pre(tNext)` falls at each event and rises again, and
//! the output follows. Every run at a zero hold loads with the `stage-zero-hold` warning (issue
//! #879), and no run at a positive hold does; the warning changes no output.
//!
//! **The engine equals OpenModelica at every frame of the 28 NaN-free runs.** OpenModelica
//! iterates an event until no discrete variable changes: after the `when` fires it evaluates
//! `checkUpper`, `checkLower` and `time >= pre(tNext)` again with the new thresholds and the new
//! `tNext`, so the condition can fall inside the event and rise at a later frame. The engine
//! stores that settled state: in a frame where the `when` fires it evaluates the checks and the
//! condition once more against what the firing assigned (`docs/design/stage-settled-state.md`,
//! listed in `docs/execution-profile.md` as a class whose one update may store what its own
//! equations settle to). Before that build it stored the firing evaluation's, and four NaN-free
//! runs differed: `alternate` at hold 1 s stopped at the top stage, where OpenModelica follows
//! `u`; at `holdDuration = 0` the engine stopped following after its first event where
//! OpenModelica goes on to the top stage (`sampled_ramp`, `alternate`); and a sample inside a
//! hysteresis band right after an event was read from the other side (`band_two`, hold 2 s).
//! Those runs were `DVG-000015`, resolved by issue #874's build; the register keeps the engine
//! table it was registered with, byte for byte, as `stage.single_evaluation.engine.csv`, and
//! `the_resolved_entry_keeps_the_table_of_the_single_evaluation` holds it to the frames where
//! it parted. The recurrence below, the pinned equations iterated to a fixed point, equals
//! OpenModelica and the engine at every frame of every NaN-free run; evaluated once a frame it
//! equals the kept table.
//!
//! `stage.engine.csv` is the engine's output over every run, written by this file: run
//! `OCE_BLESS_STAGE=1 cargo nextest run -p oce-conformance --test conformance -E
//! 'test(open_modelica_stage)'` to rewrite it from the engine (the pattern of
//! `open_modelica_pulse_events.rs`), then run again without the variable. A rewrite that moves
//! a column moves the pinned differing frames too, so it cannot pass unnoticed.
//!
//! A NaN sample is expressible in OpenModelica (`log(-1)` on a variable that is not discrete),
//! but what a relation answers for NaN is the tool's own: OpenModelica's run goes on to the top
//! stage at the next sample, the engine (IEEE comparisons, every one false) fires to 0 and stays.
//! That run is pinned as a difference ([`Expect::Differs`]), the one left. It is outside the
//! recurrence, and was outside `DVG-000015` by the owner's ruling 3 of 2026-12-02. Observing
//! it requires explicit admission: an ordinary host refuses this NaN at the frame boundary.
//!
//! This file is in the `conformance` binary, which no per-PR job runs (nightly
//! `release-gate.yml` and `gate.sh full`).

use std::collections::BTreeSet;

use oce_api::{Engine, NonFiniteInputPolicy, Value};
use oce_conformance::CombiTimeTable;

use crate::block_harness::{BlockCase, I, Param, ParamValue, Port, R, build_cxf, case};
use crate::known_divergence;
use crate::open_modelica_event_triggers::{IMAGE, columns, sha256, vendored_source};

/// The divergence of issue #874, resolved: `Stage` evaluated its `when` once a frame and stored
/// that evaluation, where OpenModelica iterates the event to a fixed point.
const SINGLE_EVALUATION: &str = "DVG-000015";
const CANONICAL: &str = include_str!("fixtures/open_modelica/integers_stage/stage.canonical.csv");
const ENGINE: &str = include_str!("fixtures/open_modelica/integers_stage/stage.engine.csv");
/// The engine table `DVG-000015` was registered with, kept byte for byte.
const KEPT: &str =
    include_str!("fixtures/open_modelica/integers_stage/stage.single_evaluation.engine.csv");
const KEPT_PATH: &str = "crates/oce-conformance/tests/fixtures/open_modelica/integers_stage/stage.single_evaluation.engine.csv";
const CANONICAL_PATH: &str =
    "crates/oce-conformance/tests/fixtures/open_modelica/integers_stage/stage.canonical.csv";
const PROVENANCE: &str =
    include_str!("fixtures/open_modelica/integers_stage/stage.provenance.json");
const RAW: &[u8] = include_bytes!("fixtures/open_modelica/integers_stage/stage.raw.csv");
const RUN_LOG: &str = include_str!("fixtures/open_modelica/integers_stage/stage.run.log");
const PILOT: &str =
    include_str!("../../../tools/openmodelica-event-reference/events/StagePilot.mo");
const TEMPLATE: &[u8] =
    include_bytes!("../../../tools/openmodelica-event-reference/events/simulate_stage.mos");
const FRAMES: usize = 20;

/// How the engine's output must relate to OpenModelica's over one run.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Expect {
    /// Equal at every frame.
    Equal,
    /// Different at exactly these frames, outside every registered entry (and equal to the
    /// committed engine table, as every run).
    Differs(&'static [usize]),
}

/// One `Stage` instance of the pilot: its hold duration, the engine case and the expectation.
struct Run {
    hold: &'static str,
    case: BlockCase,
    expect: Expect,
}

/// One input trace: its two runs, its parameters as numbers, and whether the pilot drives a
/// second copy of each run from the held table (every trace but the NaN one).
struct Trace {
    stem: &'static str,
    instance: &'static str,
    n: i64,
    pre_y_start: i64,
    table: bool,
    runs: [Run; 2],
}

const U: Port = Port { name: "u", kind: R };
const Y: Port = Port { name: "y", kind: I };

macro_rules! run {
    ($stem:literal, $n:literal, $pre:literal, $hold:literal, $expect:expr) => {
        Run {
            hold: $hold,
            case: case(
                concat!("openmodelica_integers_stage_", $stem, "_hold_", $hold),
                "CDL.Integers.Stage",
                "external",
                &[U],
                &[
                    Param {
                        name: "n",
                        value: ParamValue::Integer($n),
                    },
                    Param {
                        name: "holdDuration",
                        value: ParamValue::Real(concat!($hold, ".0")),
                    },
                    Param {
                        name: "pre_y_start",
                        value: ParamValue::Integer($pre),
                    },
                ],
                &[Y],
            ),
            expect: $expect,
        }
    };
}

macro_rules! trace {
    ($stem:literal, $instance:literal, $n:literal, $pre:literal, $table:literal,
     ($hold_a:literal, $expect_a:expr), ($hold_b:literal, $expect_b:expr)) => {
        Trace {
            stem: $stem,
            instance: $instance,
            n: parse($n),
            pre_y_start: parse($pre),
            table: $table,
            runs: [
                run!($stem, $n, $pre, $hold_a, $expect_a),
                run!($stem, $n, $pre, $hold_b, $expect_b),
            ],
        }
    };
}

fn parse(text: &str) -> i64 {
    text.parse().expect("an integer")
}

#[rustfmt::skip]
fn traces() -> [Trace; 15] {
    use Expect::{Differs, Equal};
    [
        trace!("top_latch", "topLatch", "2", "0", true, ("0", Equal), ("5", Equal)),
        trace!("start_high_one", "startHighOne", "1", "0", true, ("0", Equal), ("3", Equal)),
        trace!("start_high_two", "startHighTwo", "2", "0", true, ("0", Equal), ("3", Equal)),
        trace!("start_high_four", "startHighFour", "4", "0", true, ("0", Equal), ("3", Equal)),
        trace!("start_high_dip", "startHighDip", "2", "0", true, ("0", Equal), ("3", Equal)),
        trace!("negative", "negative", "4", "2", true, ("0", Equal), ("3", Equal)),
        trace!("zero_entry", "zeroEntry", "2", "1", true, ("0", Equal), ("2", Equal)),
        trace!("one_stage", "oneStage", "1", "0", true, ("0", Equal), ("2", Equal)),
        trace!("rise", "rise", "2", "0", true, ("0", Equal), ("3", Equal)),
        trace!("sampled_ramp", "sampledRamp", "4", "0", true, ("0", Equal), ("2", Equal)),
        trace!("ramp_down", "rampDown", "4", "0", true, ("0", Equal), ("2", Equal)),
        trace!("alternate", "alternate", "2", "0", true, ("0", Equal), ("1", Equal)),
        trace!("band_two", "bandTwo", "2", "0", true, ("0", Equal), ("2", Equal)),
        trace!("band_four", "bandFour", "4", "0", true, ("0", Equal), ("2", Equal)),
        trace!("not_a_number", "notANumber", "2", "0", false,
            ("0", Differs(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19])),
            ("3", Equal)),
    ]
}

/// One named column of a parsed table, a value per frame.
fn column(names: &[String], rows: &[Vec<f64>], name: &str) -> Vec<f64> {
    let index = names
        .iter()
        .position(|n| n == name)
        .unwrap_or_else(|| panic!("no column {name}"));
    rows.iter().map(|row| row[index]).collect()
}

/// The canonical table: its column names and its twenty rows.
fn reference() -> (Vec<String>, Vec<Vec<f64>>) {
    let table = CombiTimeTable::parse(CANONICAL).expect("the canonical table");
    let (names, rows) = columns(&table);
    assert_eq!(rows.len(), FRAMES);
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(row[0], k as f64, "frame {k} is at {k} s");
    }
    (names, rows)
}

/// `stage.engine.csv`: `time,<stem>_e<hold>,...`, one row per frame.
fn recorded_engine() -> (Vec<String>, Vec<Vec<f64>>) {
    engine_columns(ENGINE)
}

/// An engine table's text, `time,<stem>_e<hold>,...` then one row per frame, parsed.
fn engine_columns(table: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let mut lines = table.lines();
    let names = lines
        .next()
        .expect("a header")
        .split(',')
        .map(str::to_owned)
        .collect();
    let rows: Vec<Vec<f64>> = lines
        .map(|line| {
            line.split(',')
                .map(|field| field.parse().expect("a number"))
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), FRAMES);
    (names, rows)
}

/// The warning codes a `Stage` at `hold` seconds loads with: `stage-zero-hold` at a zero hold
/// (issue #879), whose latches the runs here show, and none at a positive hold.
pub(crate) fn stage_load_warnings(hold: &str) -> Vec<&'static str> {
    let hold: f64 = hold.parse().expect("a hold in seconds");
    if hold.partial_cmp(&0.0) == Some(std::cmp::Ordering::Equal) {
        vec!["stage-zero-hold"]
    } else {
        Vec::new()
    }
}

/// The engine's `y` at the twenty frames, loaded from the run's document and fed `u`.
fn engine_outputs(run: &Run, u: &[f64]) -> Vec<f64> {
    let case = &run.case;
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    // One reference run feeds Stage a NaN to compare its latch with OpenModelica's.
    engine.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    let (report, _) = engine
        .load_cxf(build_cxf(case).as_bytes())
        .unwrap_or_else(|error| panic!("{} loads: {error:?}", case.slug));
    let codes: Vec<&str> = report.warnings.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, stage_load_warnings(run.hold), "{}", case.slug);
    let point = format!("http://example.org#{}.u", case.slug);
    u.iter()
        .enumerate()
        .map(|(k, value)| {
            let entries = [(point.as_str(), Value::Real(*value))];
            let frame = engine.prepare_frame(k as f64, &entries).expect("prepares");
            let done = engine.execute_frame(frame).expect("executes");
            let outputs = done.outputs();
            assert_eq!(outputs.len(), 1, "{outputs:?}");
            match &outputs[0].1 {
                Value::Integer(y) => *y as f64,
                other => panic!("{} frame {k}: {other:?}", case.slug),
            }
        })
        .collect()
}

/// How often the recurrence evaluates the equations at a frame.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Evaluation {
    /// Until no variable changes: Modelica's event iteration.
    ToAFixedPoint,
    /// Once: the firing evaluation's condition and checks are what the next frame reads (the
    /// engine before issue #874's build).
    OnceAFrame,
}

/// `y` over `u` at 1 s frames, written from `Stage.mo`'s equations with the default
/// `h = 0.02 / n`; nothing here reads a reference's `y`. The `when` does not fire during
/// initialisation (frame 0's first evaluation only sets the `pre` values).
fn recurrence(n: i64, hold: f64, pre_y_start: i64, u: &[f64], evaluation: Evaluation) -> Vec<f64> {
    let h = 0.02 / n as f64;
    let threshold = |stage: i64| (stage - 1) as f64 / n as f64;
    let (mut y, mut t_next) = (pre_y_start, hold);
    let (mut upper, mut lower) = (0.0, 0.0);
    let (mut pre_check_upper, mut pre_check_lower) = (false, true);
    let mut pre_condition: Option<bool> = None;
    let mut out = Vec::with_capacity(u.len());
    for (k, &u) in u.iter().enumerate() {
        let time = k as f64;
        let mut evaluations = 0;
        loop {
            evaluations += 1;
            assert!(evaluations < 50, "no fixed point at frame {k}");
            let before = (
                pre_check_upper,
                pre_check_lower,
                pre_condition,
                y,
                t_next,
                upper,
                lower,
            );
            let check_upper =
                !pre_check_upper && u > upper + h || pre_check_upper && u >= upper - h;
            let check_lower =
                !pre_check_lower && u > lower + h || pre_check_lower && u >= lower - h;
            // Exact, and it stays exact: this recurrence is the tool's equations, and the tool
            // applies no early tolerance. The engine decides the same comparison by the
            // dwell-expiry rule of issue #883; at these whole-second frames the two agree.
            let condition = time >= t_next && (check_upper || !check_lower);
            if pre_condition == Some(false) && condition {
                y = if u >= threshold(n) {
                    n
                } else {
                    (2..=n)
                        .filter(|i| u < threshold(*i) && u >= threshold(i - 1))
                        .map(|i| i - 1)
                        .sum()
                };
                t_next = time + hold;
                upper = threshold(if y == n { n } else { y + 1 });
                if y != 0 {
                    lower = threshold(y);
                }
            }
            pre_check_upper = check_upper;
            pre_check_lower = check_lower;
            pre_condition = Some(condition);
            let after = (
                pre_check_upper,
                pre_check_lower,
                pre_condition,
                y,
                t_next,
                upper,
                lower,
            );
            if evaluation == Evaluation::OnceAFrame || after == before {
                break;
            }
        }
        out.push(y as f64);
    }
    out
}

fn differing_frames(a: &[f64], b: &[f64]) -> Vec<usize> {
    (0..a.len()).filter(|k| a[*k] != b[*k]).collect()
}

#[test]
fn openmodelica_gives_one_output_whichever_way_the_input_is_driven() {
    let (names, rows) = reference();
    for trace in traces() {
        // The pilot feeds NaN where its table holds -1; no other trace holds a NaN.
        let u = column(&names, &rows, &format!("{}_u", trace.stem));
        assert_eq!(
            u.iter().any(|value| value.is_nan()),
            trace.stem == "not_a_number",
            "{}",
            trace.stem
        );
        for run in &trace.runs {
            let sample = column(&names, &rows, &format!("{}_s{}", trace.stem, run.hold));
            assert!(
                sample.iter().all(|y| y.fract() == 0.0 && *y >= 0.0),
                "{sample:?}"
            );
            if trace.table {
                let table = column(&names, &rows, &format!("{}_t{}", trace.stem, run.hold));
                assert_eq!(sample, table, "{} hold {}", trace.stem, run.hold);
            } else {
                assert!(!names.contains(&format!("{}_t{}", trace.stem, run.hold)));
            }
        }
    }
    // time, then per trace u and two runs, twice over for all but the NaN trace.
    assert_eq!(names.len(), 1 + 14 * 5 + 3);
}

/// `stage.engine.csv` as the engine writes it: `time`, then `<stem>_e<hold>` per run.
fn engine_table() -> String {
    let (names, rows) = reference();
    let mut header = vec!["time".to_owned()];
    let mut outputs = Vec::new();
    for trace in traces() {
        let u = column(&names, &rows, &format!("{}_u", trace.stem));
        for run in &trace.runs {
            header.push(format!("{}_e{}", trace.stem, run.hold));
            outputs.push(engine_outputs(run, &u));
        }
    }
    let mut text = header.join(",");
    text.push('\n');
    for k in 0..FRAMES {
        text.push_str(&format!("{k}.0"));
        for run in &outputs {
            text.push_str(&format!(",{}", run[k]));
        }
        text.push('\n');
    }
    text
}

#[test]
fn the_engine_table_is_what_the_engine_writes() {
    let table = engine_table();
    if std::env::var_os("OCE_BLESS_STAGE").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/open_modelica/integers_stage/stage.engine.csv");
        std::fs::write(path, &table).expect("bless");
        return;
    }
    assert_eq!(table, ENGINE, "the engine table moved");
}

#[test]
fn the_engine_equals_openmodelica_or_differs_at_exactly_the_pinned_frames() {
    let (names, rows) = reference();
    let (engine_names, engine_rows) = recorded_engine();
    let mut differing = Vec::new();
    for trace in traces() {
        let u = column(&names, &rows, &format!("{}_u", trace.stem));
        for run in &trace.runs {
            let label = format!("{} hold {}", trace.stem, run.hold);
            let openmodelica = column(&names, &rows, &format!("{}_s{}", trace.stem, run.hold));
            let engine = engine_outputs(run, &u);
            // Every run's engine output is the committed table's (held as text too, by
            // `the_engine_table_is_what_the_engine_writes`), and a second run repeats it.
            let recorded = column(
                &engine_names,
                &engine_rows,
                &format!("{}_e{}", trace.stem, run.hold),
            );
            assert_eq!(engine, recorded, "{label}");
            assert_eq!(engine, engine_outputs(run, &u), "{label}");
            let frames = differing_frames(&engine, &openmodelica);
            match run.expect {
                Expect::Equal => assert_eq!(engine, openmodelica, "{label}"),
                Expect::Differs(pinned) => {
                    assert!(!pinned.is_empty(), "{label}");
                    assert_eq!(
                        frames, pinned,
                        "{label}: {engine:?} against {openmodelica:?}"
                    );
                    differing.push(label);
                }
            }
        }
    }
    assert_eq!(differing, ["not_a_number hold 0"]);
    assert_eq!(engine_names.len(), 1 + 30);
}

/// No open entry of the register is compared here: the one this file compared, `DVG-000015`,
/// is resolved (the check `open_modelica_pulse_events.rs` shares fails if an entry is open with
/// this file as its comparison and no run differs).
#[test]
fn no_open_entry_is_compared_here() {
    const HERE: &str = "crates/oce-conformance/tests/open_modelica_stage.rs";
    known_divergence::assert_rows_name_exactly_the_open_entries_compared_in(HERE, &BTreeSet::new());
}

/// The frames where each run of the engine before issue #874's build (`DVG-000015`'s
/// registration) parted from OpenModelica.
const PARTED: [(&str, &[usize]); 5] = [
    (
        "sampled_ramp_e0",
        &[3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
    ),
    ("alternate_e0", &[2, 3]),
    ("alternate_e1", &[2, 5, 8, 9, 10, 12]),
    ("band_two_e2", &[5, 7]),
    (
        "not_a_number_e0",
        &[
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
        ],
    ),
];

/// `DVG-000015` is resolved, as `DVG-000014` was: the entry keeps the engine table it was
/// registered with (`stage.single_evaluation.engine.csv`, byte for byte, bound by digest) and
/// the canonical table. The kept table parts from OpenModelica at exactly the frames the
/// registration recorded, and from this engine's table in exactly the four runs it named; the
/// NaN run, outside the entry, is the same in both.
#[test]
fn the_resolved_entry_keeps_the_table_of_the_single_evaluation() {
    let (state, evidence) = known_divergence::registered_evidence(SINGLE_EVALUATION);
    assert_eq!(state, known_divergence::reader::State::Resolved);
    let (kept, canonical) = (sha256(KEPT.as_bytes()), sha256(CANONICAL.as_bytes()));
    assert_eq!(
        evidence,
        [
            (KEPT_PATH.to_owned(), kept),
            (CANONICAL_PATH.to_owned(), canonical)
        ]
    );
    let (names, rows) = reference();
    let (kept_names, kept_rows) = engine_columns(KEPT);
    let (engine_names, engine_rows) = recorded_engine();
    assert_eq!(kept_names, engine_names);
    for name in kept_names.iter().skip(1) {
        let before = column(&kept_names, &kept_rows, name);
        let now = column(&engine_names, &engine_rows, name);
        let (stem, hold) = name.rsplit_once("_e").expect("<stem>_e<hold>");
        let openmodelica = column(&names, &rows, &format!("{stem}_s{hold}"));
        let parted = PARTED
            .iter()
            .find(|(run, _)| run == name)
            .map_or(&[][..], |(_, frames)| *frames);
        assert_eq!(differing_frames(&before, &openmodelica), parted, "{name}");
        if name == "not_a_number_e0" || parted.is_empty() {
            assert_eq!(before, now, "{name} did not move");
        } else {
            assert_eq!(now, openmodelica, "{name} moved to OpenModelica's");
        }
    }
}

#[test]
fn a_zero_hold_stops_following_the_input_in_openmodelica_as_in_the_engine() {
    let (names, rows) = reference();
    let y = |name: &str| column(&names, &rows, name);
    // The top stage is never left: u is 0 from 5 s but for one frame.
    assert_eq!(y("top_latch_u")[11..], [0.0; 9]);
    assert_eq!(y("top_latch_s0")[3..], [2.0; 17]);
    // With a hold it is left, five seconds after it was entered.
    assert_eq!(y("top_latch_s5")[15..], [1.0; 5]);
    // u above h from the start: pre_y_start for good, at n = 1, 2 and 4, whatever u does next.
    for stem in [
        "start_high_one",
        "start_high_two",
        "start_high_four",
        "start_high_dip",
    ] {
        assert_eq!(y(&format!("{stem}_s0")), [0.0; FRAMES], "{stem}");
        assert_ne!(y(&format!("{stem}_s3"))[3], 0.0, "{stem}");
    }
    assert_eq!(y("negative_s0"), [2.0; FRAMES]);
    // A negative sample takes y to 0, and 0 is never left.
    assert_eq!(y("zero_entry_s0")[..2], [1.0, 0.0]);
    assert_eq!(y("zero_entry_s0")[1..], [0.0; 19]);
    assert_eq!(y("zero_entry_u")[10..], [0.7; 10]);
    // The same trace with a hold reaches 0 at 9 s and leaves it when the hold ends.
    assert_eq!(y("zero_entry_s2")[9..12], [0.0, 0.0, 2.0]);
    // n = 1: on at the first sample above h, and never off again.
    assert_eq!(y("one_stage_s0")[1..], [1.0; 19]);
    assert_eq!(y("one_stage_s2")[8..10], [0.0, 0.0]);
}

/// The equations iterated to a fixed point are OpenModelica and the engine at every frame of
/// the 28 NaN-free runs; evaluated once a frame they are the kept table of the engine before
/// issue #874's build, and the two readings differ on exactly the four runs `DVG-000015` named.
#[test]
fn the_equations_iterated_to_a_fixed_point_are_openmodelica_and_the_engine() {
    let (names, rows) = reference();
    let (engine_names, engine_rows) = recorded_engine();
    let (kept_names, kept_rows) = engine_columns(KEPT);
    let mut told_apart = Vec::new();
    for trace in traces().iter().filter(|trace| trace.table) {
        let u = column(&names, &rows, &format!("{}_u", trace.stem));
        for run in &trace.runs {
            let label = format!("{} hold {}", trace.stem, run.hold);
            let hold: f64 = run.hold.parse().expect("a hold");
            let openmodelica = column(&names, &rows, &format!("{}_s{}", trace.stem, run.hold));
            let engine_column = format!("{}_e{}", trace.stem, run.hold);
            let engine = column(&engine_names, &engine_rows, &engine_column);
            let settled = recurrence(
                trace.n,
                hold,
                trace.pre_y_start,
                &u,
                Evaluation::ToAFixedPoint,
            );
            let once = recurrence(trace.n, hold, trace.pre_y_start, &u, Evaluation::OnceAFrame);
            assert_eq!(settled, openmodelica, "{label}");
            assert_eq!(settled, engine, "{label}");
            assert_eq!(
                once,
                column(&kept_names, &kept_rows, &engine_column),
                "{label}"
            );
            if settled != once {
                told_apart.push(label);
            }
        }
    }
    assert_eq!(
        told_apart,
        [
            "sampled_ramp hold 0",
            "alternate hold 0",
            "alternate hold 1",
            "band_two hold 2",
        ]
    );
}

#[test]
fn the_run_s_provenance_binds_the_pilot_the_tables_and_the_vendored_class() {
    let record: serde_json::Value = serde_json::from_str(PROVENANCE).expect("provenance JSON");
    let field = |key: &str| record[key].as_str().expect(key).to_owned();
    for (key, value) in [
        ("class", "CDL.Integers.Stage"),
        ("omc", "OpenModelica 1.25.1"),
        ("image", IMAGE),
        ("architecture", "arm64"),
        (
            "buildings_commit",
            "a131864e4c4df22ebcd52bb8da439de0087ac365",
        ),
        ("buildings_tree", "a2f4b04c59bdaac9c3fb64a7cda8c532a5fcae09"),
        ("msl_commit", "7a4bf7de77a3986e8eb1e88cbb515d646f78f834"),
        ("msl_tree", "43d7d8fc1a991358e9e5e91976e27cdc4280173f"),
        (
            "pilot",
            "tools/openmodelica-event-reference/events/StagePilot.mo",
        ),
        (
            "class_source",
            "Buildings/Controls/OBC/CDL/Integers/Stage.mo",
        ),
        ("raw", "stage.raw.csv"),
    ] {
        assert_eq!(field(key), value, "{key}");
    }
    assert_eq!(field("pilot_sha256"), sha256(PILOT.as_bytes()));
    assert_eq!(field("simulate_template_sha256"), sha256(TEMPLATE));
    assert_eq!(field("raw_sha256"), sha256(RAW));
    assert_eq!(field("canonical_sha256"), sha256(CANONICAL.as_bytes()));
    // The class OpenModelica simulated is the vendored copy, byte for byte.
    assert_eq!(
        field("class_source_sha256"),
        sha256(vendored_source("CDL.Integers.Stage"))
    );
    assert!(RUN_LOG.contains("The simulation finished successfully."));
    // The pilot declares each instance with the parameters this file gives the engine.
    for trace in traces() {
        for run in &trace.runs {
            for source in if trace.table { "ST" } else { "S" }.chars() {
                let pre = match trace.pre_y_start {
                    0 => String::new(),
                    start => format!(", pre_y_start={start}"),
                };
                let declaration = format!(
                    "Buildings.Controls.OBC.CDL.Integers.Stage {}{source}{}(n={}, holdDuration={}{pre});",
                    trace.instance, run.hold, trace.n, run.hold
                );
                assert!(PILOT.contains(&declaration), "{declaration}");
            }
        }
    }
    let declarations = PILOT
        .matches("  Buildings.Controls.OBC.CDL.Integers.Stage ")
        .count();
    assert_eq!(declarations, 14 * 4 + 2);
}
