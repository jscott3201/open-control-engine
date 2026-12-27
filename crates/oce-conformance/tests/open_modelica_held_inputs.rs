//! The eight classes that hold their input between frames against OpenModelica, over a sweep of
//! solver tolerances. This file has six of them (issue #1215). `PID` and `PIDWithReset` are in
//! `pid_step`, with a third witness (issue #1216).
//!
//! `Derivative`, `LimitSlewRate`, `Ramp`, `MovingAverage`, `TimerAccumulating` and
//! `IntegratorWithReset` hold each frame's inputs until the next frame and answer them exactly
//! (`docs/design/block-wise-hold.md`). One pilot per class
//! (`tools/openmodelica-event-reference/events/`, `regenerate.sh ... held-inputs`) feeds
//! OpenModelica 1.27.1 the same held inputs from a table with constant segments, over ten 1 s
//! frames, and cvode integrates the class's own equations. The engine runs the one-block model
//! through the facade on the same inputs.
//!
//! **What a difference is made of.** One run at one tolerance cannot say whose error a difference
//! is. The solver sees every step of the table late, and the row read at the frame is the one after
//! that event (`row_time` in the tables). The lateness has two parts. OpenModelica's runtime turns a
//! relation `time >= t` true only `1e-4 * tolerance * (t + 1)` s after `t` (`GreaterEqZC` in the pinned
//! image's `model_help.c`): up to 1e-9 s at `1e-6`, and nothing that shows at `1e-12`. Up to about
//! 1e-12 s more stays at every tolerance over these ten seconds. That part grows with the time: at
//! `1e-12` the rows are 7.9e-12 s late at 480 s and 1.0e-10 s at 9000 s (`row_time` of
//! `zero_error.period-60` and `-900` in `reals_pid/`). Its cause is not known.
//! So `held_input.sweep.csv` has three columns per tolerance, each the largest over all frames
//! and Real outputs:
//!
//! | Column | Between |
//! | --- | --- |
//! | `difference` | the engine at the frames, and OpenModelica |
//! | `delay` | the engine at the frames, and the engine run at the `row_time`s: the table's lateness |
//! | `solver` | the engine run at the `row_time`s, and OpenModelica: the solver's own error |
//!
//! For `Derivative`, `LimitSlewRate` and `Ramp`, `difference` is the error of the solver's steps, and
//! falls with the tolerance. The other three are linear between frames, so theirs is the lateness:
//! it falls from `1e-6` to `1e-12`, where the part that no tolerance lowers is left. This file works
//! the table out again from the canonical tables and the engine; `OCE_BLESS_HELD_INPUTS=1` rewrites it.
//!
//! **The pilots can fail.** `readings` writes each class in textbook form under the hold and under
//! the mistakes a hold can make (the formula of 0.13.0, a hold one frame late, the frame's own
//! input over the interval before it, and for the two limiters a missed switch). Each mistake
//! moves the pinned frames by more than [`VISIBLE`], over a million times the largest bound, and
//! one of them by more than [`PLAIN`].
//!
//! One more run, `sampled_integrand`, is recorded as a reference only: nothing here compares the
//! engine with it.
//!
//! This file is in the `conformance` binary, which no per-PR job runs (nightly
//! `release-gate.yml` and `gate.sh full`).

mod pid_step;
mod pilots;
mod readings;

use oce_api::{Engine, ExecutionMode, Value};
use oce_conformance::CombiTimeTable;

use self::pilots::{Instance, PILOTS, Pilot, Run};
use self::readings::{Reading, Trace};
use crate::block_harness::{B, build_cxf};
use crate::open_modelica_event_triggers::{IMAGE, columns, sha256, vendored_source};

const FRAMES: usize = 10;

/// The distance at which a mistake in the hold counts as seen, in the output's own unit.
const VISIBLE: f64 = 1e-2;

/// The distance every mistake reaches at one frame at least, in the output's own unit.
const PLAIN: f64 = 0.14;

const TEMPLATE: &[u8] =
    include_bytes!("../../../tools/openmodelica-event-reference/events/simulate_held_inputs.mos");
/// The log of a whole run, with placeholders for its settings.
const WHOLE_LOG: &str =
    include_str!("../../../tools/openmodelica-event-reference/events/simulate_held_inputs.log");

/// A canonical table, a value per frame in each column.
struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn parse(text: &str) -> Self {
        let table = Self::of_frames(text, FRAMES, 0.0, 1.0);
        assert_eq!(table.names[1], "row_time");
        table
    }

    /// A table of `frames` frames from `start` on, `period` seconds apart.
    fn of_frames(text: &str, frames: usize, start: f64, period: f64) -> Self {
        let (names, rows) = columns(&CombiTimeTable::parse(text).expect("the canonical table"));
        assert_eq!(names[0], "time");
        assert_eq!(rows.len(), frames);
        for (k, row) in rows.iter().enumerate() {
            let time = start + k as f64 * period;
            assert_eq!(row[0], time, "frame {k} is at {time} s");
        }
        Self { names, rows }
    }

    fn column(&self, name: &str) -> Vec<f64> {
        let index = self
            .names
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("no column {name}"));
        self.rows.iter().map(|row| row[index]).collect()
    }

    fn inputs(&self, instance: &Instance) -> Vec<Vec<f64>> {
        let ports = instance.case.inputs.iter();
        ports.map(|port| self.column(port.name)).collect()
    }
}

/// `instance`'s outputs at the ten instants `switches`, where its inputs change to those of the
/// next frame: a column per output, a Boolean as 1 or 0. Between two of them the engine runs
/// `parts` equal steps, whose frames repeat the held inputs.
fn engine(instance: &Instance, inputs: &[Vec<f64>], switches: &[f64], parts: u32) -> Vec<Vec<f64>> {
    let case = &instance.case;
    let mut engine = Engine::with_execution_mode(ExecutionMode::Reference);
    let _ = engine
        .load_cxf(build_cxf(case).as_bytes())
        .expect("the block loads");
    let point = |name: &str| format!("http://example.org#{}.{name}", case.slug);
    let paths: Vec<String> = case.inputs.iter().map(|port| point(port.name)).collect();
    let mut out = vec![Vec::new(); case.outputs.len()];
    for k in 0..switches.len() {
        let entries: Vec<(&str, Value)> = paths
            .iter()
            .zip(case.inputs)
            .zip(inputs)
            .map(|((path, port), column)| {
                let value = if port.kind == B {
                    Value::Boolean(column[k] == 1.0)
                } else {
                    Value::Real(column[k])
                };
                (path.as_str(), value)
            })
            .collect();
        let next = switches.get(k + 1).copied();
        for part in 0..next.map_or(1, |_| parts) {
            let length = next.map_or(0.0, |next| next - switches[k]);
            let t = switches[k] + length * f64::from(part) / f64::from(parts);
            let frame = engine.prepare_frame(t, &entries).expect("prepares");
            let done = engine.execute_frame(frame).expect("executes");
            if part > 0 {
                continue;
            }
            for (port, column) in case.outputs.iter().zip(&mut out) {
                let path = point(port.name);
                match done.outputs().iter().find(|(name, _)| *name == path) {
                    Some((_, Value::Real(value))) => column.push(*value),
                    Some((_, Value::Boolean(value))) => column.push(f64::from(u8::from(*value))),
                    other => panic!("{path} at {t}: {other:?}"),
                }
            }
        }
    }
    out
}

/// A pilot's outputs, a column per output of each instance in order.
type Columns = Vec<Vec<f64>>;

fn engine_columns(pilot: &Pilot, table: &Table, switches: &[f64], parts: u32) -> Columns {
    let instances = pilot.instances.iter();
    instances
        .flat_map(|instance| engine(instance, &table.inputs(instance), switches, parts))
        .collect()
}

/// Every output of `pilot`: its column in the table, and whether it is Boolean.
fn outputs(pilot: &Pilot) -> Vec<(&'static str, bool)> {
    let instances = pilot.instances.iter();
    instances
        .flat_map(|instance| {
            let names = instance.columns.iter().zip(instance.case.outputs);
            names.map(|(name, port)| (*name, port.kind == B))
        })
        .collect()
}

fn openmodelica_columns(pilot: &Pilot, table: &Table) -> Columns {
    let names = outputs(pilot).into_iter();
    names.map(|(name, _)| table.column(name)).collect()
}

/// The first output and frame where `a` and `b` are further apart than `bound`: a Boolean at
/// all, a Real by more than `bound`, a NaN always.
fn compare(pilot: &Pilot, a: &Columns, b: &Columns, bound: f64) -> Result<(), String> {
    compare_outputs(pilot.class, &outputs(pilot), a, b, bound)
}

/// [`compare`], with the name of each output and whether it is Boolean.
fn compare_outputs(
    class: &str,
    outputs: &[(&str, bool)],
    a: &Columns,
    b: &Columns,
    bound: f64,
) -> Result<(), String> {
    for ((name, boolean), (a, b)) in outputs.iter().zip(a.iter().zip(b)) {
        assert_eq!(a.len(), b.len());
        for (k, (a, b)) in a.iter().zip(b).enumerate() {
            let near = if *boolean {
                a == b
            } else {
                (a - b).abs() <= bound
            };
            if !near {
                return Err(format!("{class} {name}, frame {k}: {a} and {b}"));
            }
        }
    }
    Ok(())
}

/// The largest distance of a Real output at any frame.
fn largest(pilot: &Pilot, a: &Columns, b: &Columns) -> f64 {
    let columns = outputs(pilot).into_iter().zip(a.iter().zip(b));
    let reals = columns.filter(|((_, boolean), _)| !boolean);
    reals
        .flat_map(|(_, (a, b))| a.iter().zip(b).map(|(a, b)| (a - b).abs()))
        .fold(0.0, f64::max)
}

/// One line of a sweep table.
struct Split {
    difference: f64,
    delay: f64,
    solver: f64,
}

fn split(pilot: &Pilot, run: &Run) -> Split {
    let table = Table::parse(run.canonical);
    let openmodelica = openmodelica_columns(pilot, &table);
    let at_frames = engine_columns(pilot, &table, &table.column("time"), 1);
    let at_rows = engine_columns(pilot, &table, &table.column("row_time"), 1);
    Split {
        difference: largest(pilot, &at_frames, &openmodelica),
        delay: largest(pilot, &at_frames, &at_rows),
        solver: largest(pilot, &at_rows, &openmodelica),
    }
}

fn sweep_table(pilot: &Pilot) -> String {
    let mut text = String::from("tolerance,difference,delay,solver\n");
    for run in pilot.runs {
        let Split {
            difference,
            delay,
            solver,
        } = split(pilot, run);
        let tolerance = run.tolerance;
        text.push_str(&format!(
            "{tolerance},{difference:.3e},{delay:.3e},{solver:.3e}\n"
        ));
    }
    text
}

fn tightest(pilot: &Pilot) -> Table {
    Table::parse(pilot.runs.last().expect("a run").canonical)
}

#[test]
fn the_engine_equals_openmodelica_at_every_frame_on_coarse_and_on_fine_steps() {
    for pilot in &PILOTS {
        let table = tightest(pilot);
        let openmodelica = openmodelica_columns(pilot, &table);
        for parts in [1, 16, 64] {
            let engine = engine_columns(pilot, &table, &table.column("time"), parts);
            compare(pilot, &engine, &openmodelica, pilot.bound.total())
                .unwrap_or_else(|what| panic!("{parts} steps per frame: {what}"));
        }
    }
}

#[test]
fn each_sweep_table_is_what_the_engine_and_the_canonical_tables_give() {
    let bless = oce_bless::enabled("OCE_BLESS_HELD_INPUTS");
    for pilot in &PILOTS {
        let table = sweep_table(pilot);
        if bless {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/open_modelica")
                .join(pilot.directory)
                .join("held_input.sweep.csv");
            std::fs::write(path, &table).expect("bless");
        } else {
            assert_eq!(table, pilot.sweep, "{}", pilot.class);
        }
    }
}

/// The two parts of each bound hold on their own at the tightest tolerance, and each tighter
/// tolerance of the sweep brings OpenModelica closer to the engine.
#[test]
fn the_difference_shrinks_with_the_solver_tolerance_and_ends_within_the_bound() {
    for pilot in &PILOTS {
        let splits: Vec<Split> = pilot.runs.iter().map(|run| split(pilot, run)).collect();
        let last = splits.last().expect("a run");
        assert!(last.delay <= pilot.bound.delay, "{}", pilot.class);
        assert!(last.solver <= pilot.bound.solver, "{}", pilot.class);
        assert!(last.difference <= pilot.bound.total(), "{}", pilot.class);
        for pair in splits.windows(2) {
            assert!(pair[1].difference < pair[0].difference, "{}", pilot.class);
        }
    }
}

#[test]
fn moving_one_engine_value_by_ten_times_the_bound_fails_the_comparison() {
    for pilot in &PILOTS {
        let table = tightest(pilot);
        let openmodelica = openmodelica_columns(pilot, &table);
        let engine = engine_columns(pilot, &table, &table.column("time"), 1);
        let bound = pilot.bound.total();
        for (index, (name, boolean)) in outputs(pilot).into_iter().enumerate() {
            for k in 0..FRAMES {
                let value = engine[index][k];
                let moved = if boolean {
                    vec![1.0 - value]
                } else {
                    vec![value + 10.0 * bound, value - 10.0 * bound]
                };
                for value in moved {
                    let mut engine = engine.clone();
                    engine[index][k] = value;
                    let refused = compare(pilot, &engine, &openmodelica, bound)
                        .expect_err("a moved value is refused");
                    let place = format!("{} {name}, frame {k}:", pilot.class);
                    assert!(refused.starts_with(&place), "{refused}");
                }
            }
        }
    }
}

/// The textbook form under the hold is OpenModelica's table; under each mistake it is further
/// from it than [`VISIBLE`] at exactly the pinned frames, and than [`PLAIN`] at one of them.
#[test]
fn openmodelica_tells_the_hold_from_every_mistake_a_hold_can_make() {
    for pilot in &PILOTS {
        let table = tightest(pilot);
        let openmodelica = openmodelica_columns(pilot, &table);
        let inputs = table.inputs(&pilot.instances[0]);
        let times = table.column("time");
        let trace = Trace {
            times: &times,
            inputs: &inputs,
        };
        let bound = pilot.bound.total();
        assert!(VISIBLE >= 1e6 * bound, "{}", pilot.class);
        let held = (pilot.reading)(&trace, Reading::Held);
        compare(pilot, &held, &openmodelica, bound).expect("the hold");
        for (reading, frames) in pilot.mistakes {
            let wrong = (pilot.reading)(&trace, *reading);
            let distance = |k: usize| {
                let outputs = wrong.iter().zip(&openmodelica);
                let distances = outputs.map(|(wrong, right)| (wrong[k] - right[k]).abs());
                distances.fold(0.0, f64::max)
            };
            let seen: Vec<usize> = (0..FRAMES).filter(|&k| distance(k) > VISIBLE).collect();
            assert_eq!(seen, *frames, "{} {reading:?}", pilot.class);
            let furthest = (0..FRAMES).map(distance).fold(0.0, f64::max);
            assert!(furthest > PLAIN, "{} {reading:?}: {furthest}", pilot.class);
        }
    }
}

/// The instants of a raw result's rows, in order.
fn raw_times(raw: &str) -> Vec<f64> {
    let rows = raw.lines().skip(1);
    rows.map(|row| {
        let time = row.split(',').next().expect("a time");
        time.parse().expect("a number")
    })
    .collect()
}

/// The rows of a raw result that are not at a frame: events of the model itself.
fn events_between_frames(raw: &str) -> Vec<f64> {
    let times = raw_times(raw).into_iter();
    let mut between: Vec<f64> = times.filter(|t| (t - t.round()).abs() > 1e-6).collect();
    between.dedup();
    between
}

/// Where a limiter leaves its rate for the decay is not an event: `LimitSlewRate.mo` and
/// `Ramp.mo` write the choice as `smooth(1, noEvent(..))`, so the solver steps over it and only
/// its tolerance bounds the error there. The pilots switch at 4.2 s and about 8.48 s, and at 7.375 s
/// and about 8.81 s. A threshold of `TimerAccumulating` and the end of the first window of
/// `MovingAverage` are events, and their rows show that such a row would be seen.
#[test]
fn the_solver_steps_over_the_switch_of_a_limiter_without_an_event() {
    for (class, expected) in [
        ("CDL.Reals.Derivative", &[][..]),
        ("CDL.Reals.LimitSlewRate", &[][..]),
        ("CDL.Reals.Ramp", &[][..]),
        ("CDL.Reals.MovingAverage", &[2.5][..]),
        ("CDL.Logical.TimerAccumulating", &[2.5, 3.5, 7.5, 9.5][..]),
        ("CDL.Reals.IntegratorWithReset", &[][..]),
    ] {
        let pilot = PILOTS.iter().find(|pilot| pilot.class == class);
        let events = events_between_frames(pilot.expect("a pilot").raw);
        assert_eq!(events.len(), expected.len(), "{class}: {events:?}");
        for (event, expected) in events.iter().zip(expected) {
            assert!((event - expected).abs() < 1e-6, "{class}: {events:?}");
        }
    }
}

fn assert_record(
    record: &serde_json::Value,
    model: &str,
    source: &str,
    template: &[u8],
    classes: &[&str],
) {
    let field = |key: &str| record[key].as_str().expect(key);
    let pilot = format!("tools/openmodelica-event-reference/events/{model}.mo");
    for (key, value) in [
        ("omc", "OpenModelica 1.27.1"),
        ("image", IMAGE),
        ("architecture", "arm64"),
        (
            "buildings_commit",
            "a131864e4c4df22ebcd52bb8da439de0087ac365",
        ),
        ("buildings_tree", "a2f4b04c59bdaac9c3fb64a7cda8c532a5fcae09"),
        ("msl_commit", "7a4bf7de77a3986e8eb1e88cbb515d646f78f834"),
        ("msl_tree", "43d7d8fc1a991358e9e5e91976e27cdc4280173f"),
        ("pilot", pilot.as_str()),
    ] {
        assert_eq!(field(key), value, "{model} {key}");
    }
    assert_eq!(field("pilot_sha256"), sha256(source.as_bytes()), "{model}");
    let recorded = field("simulate_template_sha256");
    assert_eq!(recorded, sha256(template), "{model}");
    // Each class OpenModelica simulated is the vendored copy, byte for byte.
    let recorded = record["class_sources"].as_object().expect("the sources");
    assert_eq!(recorded.len(), classes.len(), "{model}");
    for class in classes {
        let path = format!("Buildings/Controls/OBC/{}.mo", class.replace('.', "/"));
        let digest = recorded[&path].as_str().expect("a digest");
        assert_eq!(digest, sha256(vendored_source(class)), "{class}");
    }
}

fn assert_digest(record: &serde_json::Value, key: &str, tolerance: &str, bytes: &str) {
    let digest = record[key][tolerance].as_str().expect("a digest");
    assert_eq!(digest, sha256(bytes.as_bytes()), "{key} {tolerance}");
}

/// Every line of `log` is that of `whole`, the text regenerate.sh checks a new log against:
/// `settings` are put into its placeholders, and the solver's counts are left out of `log`.
fn assert_whole_log(log: &str, whole: &str, settings: &[(&str, &str)]) {
    let mut whole = whole.to_owned();
    for (placeholder, value) in settings {
        whole = whole.replace(placeholder, value);
    }
    let without_count = |line: &str| {
        let (bars, text) = line.rsplit_once('|').unwrap_or(("", line));
        let count = text.trim_start();
        let label = count.trim_start_matches(|c: char| c.is_ascii_digit());
        if bars.is_empty() || label == count {
            line.to_owned()
        } else {
            format!("{bars}| #{label}")
        }
    };
    let lines: Vec<String> = log.lines().map(without_count).collect();
    let whole: Vec<&str> = whole.lines().collect();
    assert_eq!(lines, whole, "{settings:?}");
}

fn assert_ten_second_log(log: &str, model: &str, tolerance: &str) {
    let settings = [
        ("@PILOT@", model),
        ("@START@", "0.0"),
        ("@STOP@", "10.0"),
        ("@FRAMES@", "10"),
        ("@TOLERANCE@", tolerance),
    ];
    assert_whole_log(log, WHOLE_LOG, &settings);
}

#[test]
fn each_pilot_s_provenance_binds_its_model_tables_logs_and_raw_result() {
    for pilot in &PILOTS {
        let record: serde_json::Value =
            serde_json::from_str(pilot.provenance).expect("provenance JSON");
        assert_eq!(record["class"], pilot.class);
        assert_eq!(record["use"], "compared with the engine at every frame");
        assert_record(&record, pilot.model, pilot.source, TEMPLATE, &[pilot.class]);
        for run in pilot.runs {
            assert_digest(&record, "canonical_sha256", run.tolerance, run.canonical);
            assert_digest(&record, "run_log_sha256", run.tolerance, run.log);
            assert_ten_second_log(run.log, pilot.model, run.tolerance);
        }
        let last = pilot.runs.last().expect("a run").tolerance;
        assert_digest(&record, "raw_sha256", last, pilot.raw);
        assert_eq!(record["raw"], format!("held_input.tol-{last}.raw.csv"));
        for key in ["canonical_sha256", "run_log_sha256", "raw_sha256"] {
            let digests = record[key].as_object().expect("digests per tolerance");
            assert_eq!(digests.len(), pilot.runs.len(), "{} {key}", pilot.class);
        }
        // The pilot declares each instance with the parameters this file gives the engine.
        let source: String = pilot.source.split_whitespace().collect();
        let declared = source.matches("Buildings.Controls.OBC.CDL.").count();
        assert_eq!(declared, pilot.instances.len(), "{}", pilot.class);
        for instance in pilot.instances {
            let declaration = format!("Buildings.Controls.OBC.CDL.{}", instance.declaration);
            assert!(source.contains(&declaration), "{declaration}");
        }
    }
}

const SAMPLED_INTEGRAND: &str = include_str!(
    "fixtures/open_modelica/reals_integrator_with_reset/sampled_integrand.tol-1e-12.canonical.csv"
);

/// The run of `BooleanToReal(SampleTrigger)` into `IntegratorWithReset` is bound to its record and
/// shows a sample that fires and an integral that stays 0. **It is a reference only.** The engine
/// integrates the sample for one frame until event iteration (issue #1166), so the comparison with
/// the engine belongs to that issue and is not made here.
#[test]
fn the_sampled_integrand_run_is_recorded_as_a_reference_only() {
    const RAW: &str = include_str!(
        "fixtures/open_modelica/reals_integrator_with_reset/sampled_integrand.tol-1e-12.raw.csv"
    );
    const LOG: &str = include_str!(
        "fixtures/open_modelica/reals_integrator_with_reset/sampled_integrand.tol-1e-12.run.log"
    );
    const PROVENANCE: &str = include_str!(
        "fixtures/open_modelica/reals_integrator_with_reset/sampled_integrand.provenance.json"
    );
    const SOURCE: &str =
        include_str!("../../../tools/openmodelica-event-reference/events/SampledIntegrandPilot.mo");
    let record: serde_json::Value = serde_json::from_str(PROVENANCE).expect("provenance JSON");
    let purpose = record["use"].as_str().expect("a use");
    assert!(purpose.starts_with("reference only"), "{purpose}");
    assert!(SOURCE.contains("REFERENCE ONLY"));
    assert_record(
        &record,
        "SampledIntegrandPilot",
        SOURCE,
        TEMPLATE,
        &[
            "CDL.Reals.IntegratorWithReset",
            "CDL.Logical.Sources.SampleTrigger",
            "CDL.Conversions.BooleanToReal",
            "CDL.Integers.OnCounter",
        ],
    );
    assert_digest(&record, "canonical_sha256", "1e-12", SAMPLED_INTEGRAND);
    assert_digest(&record, "run_log_sha256", "1e-12", LOG);
    assert_ten_second_log(LOG, "SampledIntegrandPilot", "1e-12");
    assert_digest(&record, "raw_sha256", "1e-12", RAW);
    let table = Table::parse(SAMPLED_INTEGRAND);
    assert_eq!(table.column("y"), [0.0; FRAMES]);
    let samples = [0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0];
    assert_eq!(
        table.column("samples"),
        samples,
        "a sample at 1, 3, 5, 7 and 9 s"
    );
}
