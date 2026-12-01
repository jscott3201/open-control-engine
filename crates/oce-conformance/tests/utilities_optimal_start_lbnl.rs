//! `Utilities.OptimalStart` replayed in closed loop against the Buildings library's Dymola
//! reference results for three of its validation models.
//!
//! Each test loads a flattened specialization from `oce-cxf/tests/fixtures/utilities/`, closes
//! the loop with the validation model's zone plant (an integrator room fed by a PI-driven heating or
//! cooling load and an outdoor sine), and compares `tOpt` and `optOn` with the reference trace at
//! its 101 recorded instants (`fixtures/lbnl/README.md` names the source files).
//!
//! `OptimalStartHeating` and `OptimalStartCoolingNegativeStartTime` start at negative model time
//! (`-172800 s` and `-660000 s`). The engine's `SampleTrigger` fires no instant before `t = 0`,
//! where the pinned `SampleTrigger.mo` anchors its first instant at
//! `integer(time/period)*period + mod(shift, period)` of the start time, so those two traces are
//! replayed on a frame clock moved forward by a whole number of days. Every time dependence of
//! the validation model is periodic in one day (the midnight trigger inside `OptimalStart`, the
//! occupancy schedule, the outdoor sine), so the shift leaves the reference trace unchanged.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::PathBuf;

use oce_api::{CompletedFrame, Engine, Value};

const COOLING: &str =
    include_str!("../../oce-cxf/tests/fixtures/utilities/optimal_start_cooling.jsonld");
const HEATING: &str =
    include_str!("../../oce-cxf/tests/fixtures/utilities/optimal_start_heating.jsonld");

/// One day, the period of every time dependence of the validation models.
const DAY: f64 = 86_400.0;

/// The Buildings reference result of a validation model: `name=[v0, v1, ...]` lines.
fn reference(file: &str) -> BTreeMap<String, Vec<f64>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/lbnl")
        .join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    let mut series = BTreeMap::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once("=[") else {
            continue;
        };
        let Some(body) = rest.strip_suffix(']') else {
            continue;
        };
        let values = body
            .split(',')
            .map(|v| v.trim().parse::<f64>().expect("numeric reference value"))
            .collect();
        series.insert(name.to_owned(), values);
    }
    series
}

/// The zone plant and schedule of one validation model.
struct Plant {
    /// Initial room temperature in K.
    t_room_start: f64,
    /// Integrator gain of the room temperature, `TRoo.k`.
    gain: f64,
    /// Overall heat loss coefficient `UA` in W/K.
    ua: f64,
    /// Load at full controller output in W (negative for cooling).
    load: f64,
    /// PI integral time constant in s.
    ti: f64,
    /// `+1` for heating (reverse-acting error), `-1` for cooling.
    sign: f64,
    /// Outdoor temperature in K at model time `t`.
    outdoor: fn(f64) -> f64,
    /// Zone setpoint in K from occupancy and `optOn`.
    setpoint: fn(bool, bool) -> f64,
}

/// Occupied 07:00 to 19:00 every day, and the seconds to the next occupied start.
fn occupancy(t: f64) -> (bool, f64) {
    let s = t.rem_euclid(DAY);
    let start = 7.0 * 3600.0;
    let occupied = (start..19.0 * 3600.0).contains(&s);
    let next = if s < start {
        start - s
    } else {
        start + DAY - s
    };
    (occupied, next)
}

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(x) => *x,
        Value::Boolean(b) => f64::from(u8::from(*b)),
        other => panic!("unexpected output value {other:?}"),
    }
}

fn output(frame: &CompletedFrame, name: &str) -> f64 {
    frame
        .outputs()
        .iter()
        .find(|(path, _)| path.rsplit(['.', '#']).next() == Some(name))
        .map(|(_, v)| real(v))
        .unwrap_or_else(|| panic!("output {name} missing"))
}

/// How a replay compares with its reference trace.
#[derive(Debug)]
struct Comparison {
    points: usize,
    t_opt_matched: usize,
    opt_on_matched: usize,
    max_t_opt_error: f64,
}

/// Tick `fixture` at 1 s frames over the reference's time span, with the frame clock moved by
/// `clock_shift` (a whole number of days), and compare at the reference's 101 instants: `tOpt`
/// within `max(60 s, 2 % of the reference)`, `optOn` exactly.
fn replay(fixture: &str, file: &str, prefix: &str, plant: &Plant, clock_shift: f64) -> Comparison {
    assert_eq!(clock_shift.rem_euclid(DAY), 0.0, "shift by whole days only");
    let reference = reference(file);
    let time = &reference["time"];
    let (t0, t1) = (time[0], time[time.len() - 1]);
    let t_opt_ref = &reference[&format!("{prefix}.tOpt")];
    let opt_on_ref = &reference[&format!("{prefix}.optOn")];
    let points = t_opt_ref.len();
    let at = |i: usize| t0 + (t1 - t0) * (i as f64) / ((points - 1) as f64);

    let mut engine = Engine::new();
    engine.load_cxf(fixture.as_bytes()).expect("fixture loads");
    let inputs = engine.input_definitions().expect("input definitions");
    let key = |name: &str| {
        inputs
            .iter()
            .find(|d| d.path.rsplit(['.', '#']).next() == Some(name))
            .map(|d| d.path.clone())
    };
    let (zone, next_occupied) = (key("TZon").expect("TZon"), key("tNexOcc").expect("tNexOcc"));
    let (heating_set, cooling_set) = (key("TSetZonHea"), key("TSetZonCoo"));

    let (mut room, mut integral) = (plant.t_room_start, 0.0);
    let mut comparison = Comparison {
        points,
        t_opt_matched: 0,
        opt_on_matched: 0,
        max_t_opt_error: 0.0,
    };
    let mut next = 0usize;
    let mut t = t0;
    while next < points {
        let (occupied, to_next) = occupancy(t);
        let mut frame_inputs = vec![
            (next_occupied.as_str(), Value::Real(to_next)),
            (zone.as_str(), Value::Real(room)),
        ];
        if let Some(path) = &heating_set {
            frame_inputs.push((path.as_str(), Value::Real(294.15)));
        }
        if let Some(path) = &cooling_set {
            frame_inputs.push((path.as_str(), Value::Real(297.15)));
        }
        let plan = engine
            .prepare_frame(t + clock_shift, &frame_inputs)
            .unwrap_or_else(|e| panic!("prepare t={t}: {e:?}"));
        let frame = engine
            .execute_frame(plan)
            .unwrap_or_else(|e| panic!("execute t={t}: {e:?}"));
        let (t_opt, opt_on) = (output(&frame, "tOpt"), output(&frame, "optOn"));
        while next < points && at(next) <= t + 1e-6 {
            let error = (t_opt - t_opt_ref[next]).abs();
            comparison.max_t_opt_error = comparison.max_t_opt_error.max(error);
            if error <= 60.0_f64.max(0.02 * t_opt_ref[next].abs()) {
                comparison.t_opt_matched += 1;
            }
            if (opt_on - opt_on_ref[next]).abs() < 0.5 {
                comparison.opt_on_matched += 1;
            }
            next += 1;
        }
        // The validation plant between frames: PI with anti-windup, 20 explicit substeps.
        let setpoint = (plant.setpoint)(occupied, opt_on != 0.0);
        let outdoor = (plant.outdoor)(t);
        for _ in 0..20 {
            let error = plant.sign * (setpoint - room);
            let unlimited = error + integral / plant.ti;
            let y = unlimited.clamp(0.0, 1.0);
            integral += 0.05 * (error + (y - unlimited) / 0.9);
            room += plant.gain * 0.05 * (plant.ua * (outdoor - room) + plant.load * y);
        }
        t += 1.0;
    }
    comparison
}

fn assert_matches(comparison: &Comparison) {
    assert_eq!(comparison.points, 101, "reference trace length");
    assert_eq!(comparison.t_opt_matched, 101, "tOpt: {comparison:?}");
    assert_eq!(comparison.opt_on_matched, 101, "optOn: {comparison:?}");
}

fn cooling_plant(outdoor: fn(f64) -> f64) -> Plant {
    Plant {
        t_room_start: 297.15,
        gain: 5e-7,
        ua: 100.0,
        load: -2000.0,
        ti: 1.0,
        sign: -1.0,
        outdoor,
        setpoint: |occupied, on| {
            (if occupied { 297.15 } else { 303.15 }) + if on { -6.0 } else { 0.0 }
        },
    }
}

#[test]
fn cooling_from_a_positive_start_time_matches_the_reference_trace() {
    let plant = cooling_plant(|t| 301.15 + 5.0 * (2.0 * PI * t / DAY).sin());
    let comparison = replay(
        COOLING,
        "Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingPositiveStartTime.txt",
        "optStaCoo",
        &plant,
        0.0,
    );
    assert_matches(&comparison);
}

#[test]
fn cooling_from_a_negative_start_time_matches_the_reference_trace_a_week_later() {
    let plant = cooling_plant(|t| 301.15 + 5.0 * (2.0 * PI * (t + 691_200.0) / DAY).sin());
    let comparison = replay(
        COOLING,
        "Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingNegativeStartTime.txt",
        "optStaCoo",
        &plant,
        8.0 * DAY,
    );
    assert_matches(&comparison);
}

#[test]
fn heating_matches_the_reference_trace_two_days_later() {
    let plant = Plant {
        t_room_start: 294.15,
        gain: 5e-6,
        ua: 10.0,
        load: 500.0,
        ti: 1.5,
        sign: 1.0,
        outdoor: |t| 283.15 + 10.0 * (2.0 * PI * (t + 172_800.0) / DAY + PI).sin(),
        setpoint: |occupied, on| {
            (if occupied { 294.15 } else { 288.15 }) + if on { 6.0 } else { 0.0 }
        },
    };
    let comparison = replay(
        HEATING,
        "Buildings_Controls_OBC_Utilities_Validation_OptimalStartHeating.txt",
        "optStaHea",
        &plant,
        2.0 * DAY,
    );
    assert_matches(&comparison);
}
