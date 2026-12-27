//! `CDL.Reals.IntegratorWithReset` integrating a nonzero input against OpenModelica (issues #670,
//! #787 and #1212).
//!
//! `IntegratorWithResetRampPilot` (`tools/openmodelica-event-reference/events/`) integrates
//! `u = 0.5`, stepping to `u = 2` at 5 s, with `k = 1` and `y_start = 0`, and resets at 3 s (to
//! `y_reset_in = -4`) and 7 s (to `6`), at 1 s frames with each input held. OpenModelica
//! integrates `der(y) = k*u` continuously (cvode, tolerance 1e-6); the canonical table keeps, at
//! each frame, the value after any event there.
//!
//! The engine integrates the same held input exactly (issue #1212, `docs/design/block-wise-hold.md`
//! §2): each frame first adds `k * u * h`, `u` the input of the frame before, and a reset frame
//! then replaces the integral with its own `y_reset_in`. So it equals the table at every frame, on
//! 1 s frames and on finer ones, with nothing to converge. Only the solver's own error is allowed
//! for, and at frame 0 and at each reset frame, where OpenModelica assigns the value, none is.

use oce_api::{Engine, Value};
use oce_conformance::CombiTimeTable;

use crate::block_harness::{B, BlockCase, Param, ParamValue, Port, R, build_cxf, case};
use crate::open_modelica_event_triggers::{assert_run_record, columns, sha256, vendored_source};

const CANONICAL: &str =
    include_str!("fixtures/open_modelica/reals_integrator_with_reset/ramp.canonical.csv");
const PROVENANCE: &str =
    include_str!("fixtures/open_modelica/reals_integrator_with_reset/ramp.provenance.json");
const RAW: &[u8] =
    include_bytes!("fixtures/open_modelica/reals_integrator_with_reset/ramp.raw.csv");
const PILOT: &[u8] = include_bytes!(
    "../../../tools/openmodelica-event-reference/events/IntegratorWithResetRampPilot.mo"
);

const RAMP: BlockCase = case(
    "openmodelica_reals_integrator_with_reset_ramp",
    "CDL.Reals.IntegratorWithReset",
    "external",
    &[
        Port { name: "u", kind: R },
        Port {
            name: "y_reset_in",
            kind: R,
        },
        Port {
            name: "trigger",
            kind: B,
        },
    ],
    &[
        Param {
            name: "k",
            value: ParamValue::Real("1.0"),
        },
        Param {
            name: "y_start",
            value: ParamValue::Real("0.0"),
        },
    ],
    &[Port { name: "y", kind: R }],
);

/// OpenModelica's own error at the frames: each table event lands `1e-10 * (t + 1)` s after its
/// frame at this run's tolerance of 1e-6, so the held input is integrated that much longer
/// (4e-10 at most here), plus cvode's.
const SOLVER: f64 = 1e-8;

/// The reference's frames: `(t, u, y_reset_in, trigger, y)`.
fn frames() -> Vec<[f64; 5]> {
    let table = CombiTimeTable::parse(CANONICAL).expect("the canonical table");
    let (names, rows) = columns(&table);
    assert_eq!(names, ["time", "u", "y_reset_in", "trigger", "y"]);
    rows.iter()
        .map(|row| [row[0], row[1], row[2], row[3], row[4]])
        .collect()
}

/// The engine's `y` at the reference's frame instants, run on a grid of `step` seconds from 0 to
/// the last frame with each frame's inputs held until the next.
fn engine(step: f64) -> Vec<f64> {
    let frames = frames();
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine
        .load_cxf(build_cxf(&RAMP).as_bytes())
        .expect("the block loads");
    // The model's root connectors, which the frame reports.
    let input = |name: &str| format!("http://example.org#{}.{name}", RAMP.slug);
    let (u, reset_in, trigger) = (input("u"), input("y_reset_in"), input("trigger"));
    let y = input("y");
    let last = frames.last().expect("frames")[0];
    let mut out = Vec::new();
    let mut held = 0;
    for n in 0..=((last / step).round() as u64) {
        let t = n as f64 * step;
        while held + 1 < frames.len() && frames[held + 1][0] <= t {
            held += 1;
        }
        let row = frames[held];
        let entries = [
            (u.as_str(), Value::Real(row[1])),
            (reset_in.as_str(), Value::Real(row[2])),
            (trigger.as_str(), Value::Boolean(row[3] == 1.0)),
        ];
        let frame = engine.prepare_frame(t, &entries).expect("prepares");
        let done = engine.execute_frame(frame).expect("executes");
        if frames.iter().any(|f| f[0] == t) {
            match done.outputs().iter().find(|(path, _)| *path == y) {
                Some((_, Value::Real(value))) => out.push(*value),
                other => panic!("t {t}: {other:?}"),
            }
        }
    }
    assert_eq!(out.len(), frames.len());
    out
}

/// The frames where OpenModelica assigns `y`: the start, and each frame where `trigger` rises.
fn assigned(frames: &[[f64; 5]]) -> Vec<bool> {
    (0..frames.len())
        .map(|k| k == 0 || (frames[k][3] == 1.0 && frames[k - 1][3] == 0.0))
        .collect()
}

#[test]
fn the_engine_equals_openmodelica_at_every_frame_on_coarse_and_on_fine_steps() {
    let frames = frames();
    let assigned = assigned(&frames);
    let at: Vec<usize> = (0..frames.len()).filter(|&k| assigned[k]).collect();
    assert_eq!(at, [0, 3, 7], "the start and the resets at 3 s and 7 s");
    for step in [1.0, 1.0 / 16.0, 1.0 / 32.0, 1.0 / 64.0] {
        for (k, (row, y)) in frames.iter().zip(engine(step)).enumerate() {
            let [t, .., want] = *row;
            if assigned[k] {
                assert_eq!(y.to_bits(), want.to_bits(), "step {step}, t {t} s");
            } else {
                assert!(
                    (y - want).abs() <= SOLVER,
                    "step {step}, t {t} s: engine {y}, OpenModelica {want}"
                );
            }
        }
    }
}

/// The inputs, the instants and every partial area are dyadic, so on any of these grids the
/// engine's answer is the exact solution of the held input, not only within the solver's error.
#[test]
fn the_engine_s_ramp_is_the_exact_solution_of_the_held_input_on_every_step() {
    let exact = [0.0, 0.5, 1.0, -4.0, -3.5, -3.0, -1.0, 6.0, 8.0, 10.0];
    for step in [1.0, 1.0 / 16.0, 1.0 / 32.0, 1.0 / 64.0] {
        let bits: Vec<u64> = engine(step).into_iter().map(f64::to_bits).collect();
        assert_eq!(bits, exact.map(f64::to_bits), "step {step}");
    }
}

#[test]
fn the_ramp_run_s_provenance_binds_its_pilot_table_and_raw_result() {
    let record: serde_json::Value = serde_json::from_str(PROVENANCE).expect("provenance JSON");
    assert_eq!(record["class"], "CDL.Reals.IntegratorWithReset");
    assert_run_record(
        &record,
        "ramp",
        PILOT,
        vendored_source("CDL.Reals.IntegratorWithReset"),
        RAW,
    );
    assert_eq!(
        record["ramp_sha256"].as_str(),
        Some(sha256(CANONICAL.as_bytes()).as_str())
    );
}
