//! `Trace::canonical_bytes()` goldens (design note, test plan: determinism goldens; decision 23).
//!
//! Four runs are pinned byte for byte under `tests/fixtures/`, each covering a different path:
//!
//! * `controller_minute_day.trace` — `cooling_only_controller`, its whole minute-by-minute
//!   reference day through `ColumnarSource` on the `Recorded` time base (1,441 rows, outputs only).
//! * `controller_grid_hold.trace` — the same fixture on a 5 s grid over two hours with every
//!   input on `HoldLast { max_age: 60 }`: ticks, holds and the substitution mask.
//! * `every_status.trace` — every status byte, the refusal table and retained inputs
//!   (`support/scenarios.rs`).
//! * `csv_instants.trace` — `generic_time_suppression` from a CSV whose times are RFC 3339 instants
//!   with `Z`, negative and positive offsets and a fraction, against a header-only origin, with a
//!   blank and an `NA` cell held and an ignored column.
//!
//! None takes a state snapshot: a snapshot may be target-bound, and these bytes must be equal on
//! x86_64 and aarch64. Regenerate only through the repository's bless switch:
//! `OCE_BLESS_REPLAY=1 cargo test -p oce-replay --test canonical_goldens`, then run again without
//! it; a regeneration names the files that moved and why.

#[path = "support/controller.rs"]
mod controller;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/scenarios.rs"]
mod scenarios;

use std::path::PathBuf;

use fixtures::load;
use oce_replay::{
    ColumnKind, ColumnMap, ColumnSpec, CsvFormat, CsvSource, CsvTime, InputMap, MissingPolicy,
    Replay, ReplayLimits, ReplayOptions, TRACE_MAGIC, TimeBase, TimeOrigin, Trace,
};

fn check(name: &str, trace: &Trace) {
    let bytes = trace.canonical_bytes();
    assert_eq!(&bytes[..8], TRACE_MAGIC);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.trace"));
    if oce_bless::enabled("OCE_BLESS_REPLAY") {
        std::fs::write(&path, &bytes).unwrap();
        return;
    }
    let golden =
        std::fs::read(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    if golden != bytes {
        let first = golden
            .iter()
            .zip(&bytes)
            .position(|(a, b)| a != b)
            .unwrap_or(golden.len().min(bytes.len()));
        panic!(
            "{name}: first difference at byte {first:#x}; golden {} bytes, trace {} bytes",
            golden.len(),
            bytes.len()
        );
    }
}

/// The CSV-instants scenario's text.
pub const CSV_INSTANTS: &str = "stamp,TZon,TSet,comment\n\
2026-11-08T00:00:00Z,293.15,295.15,start\n\
2026-11-08T00:00:05Z,293.65,295.15,\n\
2026-11-07T19:00:10-05:00,,295.15,blank TZon is held\n\
2026-11-08T05:30:15+05:30,294.5,NA,NA TSet is held\n\
2026-11-08T00:00:20.5Z,295.25,295.15,fraction\n";

fn csv_instants(engine: oce_api::Engine) -> Trace {
    let specs = [
        ColumnSpec::new("TZon", ColumnKind::Real),
        ColumnSpec::new("TSet", ColumnKind::Real),
    ];
    let map = InputMap::resolve(
        &engine.input_definitions().unwrap(),
        &specs,
        &ColumnMap::by_name(&specs),
        &MissingPolicy::HoldLast { max_age: 10.0 },
        &[],
    )
    .unwrap();
    let format = CsvFormat {
        time: CsvTime::Instant {
            origin: TimeOrigin::parse("2026-11-08T00:00:00Z").unwrap(),
        },
        ..CsvFormat::seconds("stamp")
    };
    let source = CsvSource::new(
        &map,
        CSV_INSTANTS.as_bytes(),
        format,
        &ReplayLimits::default(),
    )
    .unwrap();
    let mut options = ReplayOptions::new(TimeBase::Recorded);
    options.trace.inputs = true;
    let (_, trace) = Replay::new(engine, map, source, options)
        .unwrap()
        .run()
        .unwrap();
    trace
}

#[test]
fn the_controller_minute_day_trace_matches_its_golden() {
    let reference = controller::reference();
    let engine = load(controller::FIXTURE);
    let map = controller::map(&engine, &reference, &MissingPolicy::Refuse);
    let source = controller::columnar(&map, &reference);
    let replay = Replay::new(engine, map, source, ReplayOptions::new(TimeBase::Recorded)).unwrap();
    let (_, trace) = replay.run().unwrap();
    assert_eq!(trace.rows(), 1_441);
    check_controller_warnings(&trace, [69, 114, 112, 330]);
    check("controller_minute_day", &trace);
}

#[test]
fn the_controller_grid_hold_trace_matches_its_golden() {
    let (_, trace) = scenarios::controller_grid_hold().run().unwrap();
    assert_eq!(trace.rows(), 1_441, "ticks 0, 5, ..., 7200");
    assert!(trace.substitution_mask().is_some());
    check_controller_warnings(&trace, [0, 0, 0, 1_441]);
    check("controller_grid_hold", &trace);
}

fn check_controller_warnings(trace: &Trace, expected: [usize; 4]) {
    let mut counts = [0; 4];
    for row in trace.diagnostics() {
        assert_eq!(row.block, "CDL.Utilities.Assert");
        assert_eq!(row.code, oce_api::RuntimeWarningCode::AssertConditionFalse);
        let (n, name) = match row.block_index {
            78 => (0, "assMes"),
            81 => (1, "assMes1"),
            89 => (2, "assMes2"),
            96 => (3, "assMes3"),
            other => panic!("unexpected controller Assert index {other}"),
        };
        let path = format!("http://example.org#g36.source.cooling_only_controller.ala.{name}");
        assert_eq!(row.instance_path.as_deref(), Some(path.as_str()));
        assert_eq!(
            row.time.to_bits(),
            trace.times()[row.frame as usize].to_bits()
        );
        counts[n] += 1;
    }
    assert_eq!(counts, expected);
}

#[test]
fn the_every_status_trace_matches_its_golden() {
    let (_, trace) = scenarios::every_status(|_| {}).run().unwrap();
    let mut seen: Vec<u8> = trace.status().to_vec();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, [0, 1, 2, 3, 4], "every status is present");
    check("every_status", &trace);
}

#[test]
fn the_csv_instants_trace_matches_its_golden() {
    let trace = csv_instants(load("generic_time_suppression"));
    let times: Vec<f64> = trace.times().to_vec();
    assert_eq!(times, [0.0, 5.0, 10.0, 15.0, 20.5]);
    assert_eq!(trace.status(), [0, 0, 1, 1, 0]);
    assert_eq!(trace.meta().ignored_columns, ["comment"]);
    assert_eq!(
        trace.meta().origin.as_ref().map(TimeOrigin::as_str),
        Some("2026-11-08T00:00:00Z")
    );
    check("csv_instants", &trace);
}

#[test]
fn finite_replay_from_a_reference_checkpoint_differs_only_in_the_mode_byte() {
    use oce_api::{Engine, ExecutionMode, Value};
    let bytes = fixtures::g36_bytes("generic_time_suppression");
    let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
    let _ = reference.load_cxf(&bytes).unwrap();
    let slots = reference.frame_slots().unwrap();
    let initial = [Value::Real(292.0), Value::Real(296.0)];
    assert_eq!(
        reference
            .execute_slots(&slots, -1.0, &initial)
            .unwrap()
            .sequence(),
        1
    );
    let checkpoint = reference.checkpoint().unwrap();
    let mut checked = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = checked.load_cxf(&bytes).unwrap();
    checked.restore_checkpoint(&checkpoint).unwrap();
    let reference = csv_instants(reference);
    let checked = csv_instants(checked);
    assert_eq!(reference.status(), [0, 0, 1, 1, 0]);
    assert_eq!(checked.status(), reference.status());
    assert_eq!(reference.meta().execution_mode, ExecutionMode::Reference);
    assert_eq!(checked.meta().execution_mode, ExecutionMode::Checked);
    let (a, b) = (reference.canonical_bytes(), checked.canonical_bytes());
    assert_eq!(a.len(), b.len());
    assert_eq!(
        a.iter().zip(&b).filter(|(a, b)| a != b).collect::<Vec<_>>(),
        [(&0, &1)]
    );
}

#[test]
fn checked_replay_records_a_numeric_refusal_then_executes_the_next_row() {
    use oce_api::{Engine, ExecutionMode, Value};
    use oce_replay::{EngineRefusal, OnRefusal, RefusalCause};

    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = engine
        .load_cxf(include_bytes!(
            "../../../../tests/fixtures/checked_execution/divide_stage.jsonld"
        ))
        .unwrap();
    let map = fixtures::path_map(&engine, &MissingPolicy::Refuse);
    let frames = vec![
        (
            0.0,
            vec![Value::Real(0.0), Value::Boolean(false), Value::Real(1.0)],
        ),
        (
            1.0,
            vec![Value::Real(1.0), Value::Boolean(false), Value::Real(0.5)],
        ),
    ];
    let source = fixtures::columnar(&map, &frames);
    let mut options = ReplayOptions::new(TimeBase::Recorded);
    options.on_refusal = OnRefusal::RecordAndContinue;
    let (_, trace) = Replay::new(engine, map, source, options)
        .unwrap()
        .run()
        .unwrap();
    assert_eq!(trace.status(), [4, 0]);
    let [row] = trace.refusals() else {
        panic!("expected one refusal")
    };
    assert_eq!(row.frame, 0);
    assert!(matches!(
        row.cause,
        RefusalCause::Engine {
            refusal: EngineRefusal::Numeric,
            ..
        }
    ));
    assert_eq!(
        trace
            .diagnostics()
            .iter()
            .map(|w| (w.frame, w.message.as_str()))
            .collect::<Vec<_>>(),
        [(1, "first"), (1, "second")]
    );
}

#[test]
fn canonical_bytes_are_identical_across_runs() {
    let a = scenarios::every_status(|_| {})
        .run()
        .unwrap()
        .1
        .canonical_bytes();
    let b = scenarios::every_status(|_| {})
        .run()
        .unwrap()
        .1
        .canonical_bytes();
    assert_eq!(a, b);
}
