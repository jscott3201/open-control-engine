//! `Utilities.OptimalStart` replayed in closed loop against the Buildings library's Dymola
//! reference results for three of its validation models.
//!
//! Each test loads a specialization from `oce-cxf/tests/fixtures/utilities/` (that directory's
//! README says how they were made), closes the loop with the validation model's zone plant (an
//! integrator room fed by a PI-driven heating or cooling load and an outdoor sine), and compares
//! three signals with the reference trace at its 101 recorded instants (`fixtures/lbnl/README.md`
//! names the source files):
//!
//! - `optOn` exactly;
//! - the plant's `TZon` within [`T_ZON_BAND`], 5 mK. The plant is integrated here with explicit
//!   Euler steps of 0.05 s and switches its setpoint on 1 s frames, where Dymola integrates it
//!   with its own solver and switches at the event; the reference stores `TZon` in single
//!   precision (3e-5 K at 300 K). Measured largest differences: 1.49 mK (cooling, positive
//!   start), 1.68 mK (cooling, negative start), 3.41 mK (heating);
//! - `tOpt` within [`T_OPT_BAND`], 3 s. The engine runs on 1 s frames, so the time the
//!   calculation's timer measures to reach the setpoint, and the instant `optOn` switches the
//!   plant, are each known to a frame; `tOpt` scales that time by the ratio of the 04:00 control
//!   error to the one at start-up. Measured largest differences away from an update: 1.23 s
//!   (cooling, positive start), 1.22 s (cooling, negative start), 2.37 s (heating).
//!
//! `tOpt` changes only at one instant a day: when `hysSta`, `tNexOcc - tOptMax > 60 s` with a
//! 60 s hysteresis, falls, i.e. when the time to occupancy reaches `tOptMax`: 07:00 less 3 h,
//! 04:00 ([`UPDATE_INSTANT`]). The test checks that the engine's `tOpt` moves at no other frame.
//! A reference sample taken exactly at that instant may hold the value before or after the
//! update, as Dymola records an event: sample 76 of the negative-start cooling trace (04:00)
//! holds the value before it, 46.55 s from the one after. At such a sample, and only there, the
//! engine's value at the frame before the instant or at the instant is accepted, each within the
//! same band; each trace pins how many such samples it has.
//!
//! `OptimalStartHeating` and `OptimalStartCoolingNegativeStartTime` start at negative model time
//! (`-172800 s` and `-660000 s`) and are replayed at those start times. `OptimalStart` samples
//! its history on a midnight `SampleTrigger`, and the pinned `SampleTrigger.mo` anchors its first
//! instant at `integer(time/period)*period + mod(shift, period)` of the start time, so it fires
//! the midnights before `t = 0`. The engine did not until issue #835 (it fired its first instant
//! at `t = mod(shift, period)`), so these two replays ran on a frame clock moved forward by
//! whole days. Issue #835 measured them at their true start times on that engine: `tOpt`
//! matched at 67 and 37 of the 101 instants (figures from that issue, not re-measured here).
//! Both now match at all 101 on the reference's own clock.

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

/// The largest accepted `tOpt` difference from the reference, in s (module docs).
const T_OPT_BAND: f64 = 3.0;

/// The largest accepted `TZon` difference from the reference, in K (module docs).
const T_ZON_BAND: f64 = 0.005;

/// Occupancy starts at 07:00 and ends at 19:00 every day.
const OCCUPIED_FROM: f64 = 7.0 * 3600.0;
const OCCUPIED_UNTIL: f64 = 19.0 * 3600.0;

/// The fixtures' `tOptMax`, the upstream default.
const T_OPT_MAX: f64 = 10_800.0;

/// The time of day at which `tOpt` updates: occupancy start less `tOptMax`, 04:00.
const UPDATE_INSTANT: f64 = OCCUPIED_FROM - T_OPT_MAX;

/// Whether model time `t` is an update instant of `tOpt`.
fn is_update_instant(t: f64) -> bool {
    t.rem_euclid(DAY) == UPDATE_INSTANT
}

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
    let occupied = (OCCUPIED_FROM..OCCUPIED_UNTIL).contains(&s);
    let next = if s < OCCUPIED_FROM {
        OCCUPIED_FROM - s
    } else {
        OCCUPIED_FROM + DAY - s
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

/// Whether the engine's `tOpt` matches the reference sample `reference`: the value at the
/// sample's frame, or, when the sample is an update instant, the value at the frame before it.
fn t_opt_matches(reference: f64, at: f64, before: f64, update: bool) -> bool {
    (at - reference).abs() <= T_OPT_BAND || (update && (before - reference).abs() <= T_OPT_BAND)
}

/// How a replay compares with its reference trace.
#[derive(Debug, Default)]
struct Comparison {
    points: usize,
    t_opt_matched: usize,
    opt_on_matched: usize,
    t_zon_matched: usize,
    /// Reference samples taken at an update instant of `tOpt`.
    update_samples: usize,
    /// The largest `tOpt` difference at a sample that is not an update instant.
    max_t_opt_error: f64,
    max_t_zon_error: f64,
    /// Frames (model time) at which `tOpt` changed though they are no update instant.
    unexpected_updates: Vec<f64>,
    /// The first samples that did not match: index, signal, engine, reference.
    mismatches: Vec<(usize, &'static str, f64, f64)>,
}

impl Comparison {
    fn mismatch(&mut self, sample: usize, signal: &'static str, engine: f64, reference: f64) {
        if self.mismatches.len() < 8 {
            self.mismatches.push((sample, signal, engine, reference));
        }
    }
}

/// Tick `fixture` at 1 s frames over the reference's time span, on the reference's own clock,
/// and compare at the reference's 101 instants.
fn replay(fixture: &str, file: &str, prefix: &str, plant: &Plant) -> Comparison {
    let reference = reference(file);
    let time = &reference["time"];
    let (t0, t1) = (time[0], time[time.len() - 1]);
    let t_opt_ref = &reference[&format!("{prefix}.tOpt")];
    let opt_on_ref = &reference[&format!("{prefix}.optOn")];
    let t_zon_ref = &reference[&format!("{prefix}.TZon")];
    let points = t_opt_ref.len();
    let at = |i: usize| t0 + (t1 - t0) * (i as f64) / ((points - 1) as f64);

    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(fixture.as_bytes()).expect("fixture loads");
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
        ..Comparison::default()
    };
    let mut before: Option<f64> = None;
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
            .prepare_frame(t, &frame_inputs)
            .unwrap_or_else(|e| panic!("prepare t={t}: {e:?}"));
        let frame = engine
            .execute_frame(plan)
            .unwrap_or_else(|e| panic!("execute t={t}: {e:?}"));
        let (t_opt, opt_on) = (output(&frame, "tOpt"), output(&frame, "optOn"));
        if let Some(previous) = before
            && previous.to_bits() != t_opt.to_bits()
            && !is_update_instant(t)
        {
            comparison.unexpected_updates.push(t);
        }
        while next < points && at(next) <= t + 1e-6 {
            let update = is_update_instant(at(next));
            let previous = before.unwrap_or(t_opt);
            comparison.update_samples += usize::from(update);
            if !update {
                let error = (t_opt - t_opt_ref[next]).abs();
                comparison.max_t_opt_error = comparison.max_t_opt_error.max(error);
            }
            if t_opt_matches(t_opt_ref[next], t_opt, previous, update) {
                comparison.t_opt_matched += 1;
            } else {
                comparison.mismatch(next, "tOpt", t_opt, t_opt_ref[next]);
            }
            if opt_on.to_bits() == opt_on_ref[next].to_bits() {
                comparison.opt_on_matched += 1;
            } else {
                comparison.mismatch(next, "optOn", opt_on, opt_on_ref[next]);
            }
            let zone_error = (room - t_zon_ref[next]).abs();
            comparison.max_t_zon_error = comparison.max_t_zon_error.max(zone_error);
            if zone_error <= T_ZON_BAND {
                comparison.t_zon_matched += 1;
            } else {
                comparison.mismatch(next, "TZon", room, t_zon_ref[next]);
            }
            next += 1;
        }
        before = Some(t_opt);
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

/// Every sample matches, `tOpt` moved only at update instants, and `update_samples` reference
/// samples fell on one.
fn assert_matches(comparison: &Comparison, update_samples: usize) {
    assert_eq!(comparison.points, 101, "reference trace length");
    assert_eq!(
        comparison.unexpected_updates,
        Vec::<f64>::new(),
        "tOpt moved off an update instant: {comparison:?}"
    );
    assert_eq!(
        comparison.update_samples, update_samples,
        "samples at an update instant: {comparison:?}"
    );
    assert_eq!(comparison.t_opt_matched, 101, "tOpt: {comparison:?}");
    assert_eq!(comparison.opt_on_matched, 101, "optOn: {comparison:?}");
    assert_eq!(comparison.t_zon_matched, 101, "TZon: {comparison:?}");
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
    );
    assert_matches(&comparison, 0);
}

#[test]
fn cooling_from_a_negative_start_time_matches_the_reference_trace_at_its_own_start() {
    let plant = cooling_plant(|t| 301.15 + 5.0 * (2.0 * PI * (t + 691_200.0) / DAY).sin());
    let comparison = replay(
        COOLING,
        "Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingNegativeStartTime.txt",
        "optStaCoo",
        &plant,
    );
    assert_matches(&comparison, 1);
}

#[test]
fn heating_matches_the_reference_trace_at_its_own_negative_start() {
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
    );
    assert_matches(&comparison, 0);
}

#[test]
fn the_negative_start_traces_begin_before_zero_and_hold_midnights_there() {
    // The two replays above are evidence for the instants before `t = 0` only if their
    // references start there and hold midnights before zero: two for heating (its start is one) and
    // seven for cooling (its start lies between two).
    for (file, start, midnights_before_zero) in [
        (
            "Buildings_Controls_OBC_Utilities_Validation_OptimalStartHeating.txt",
            -172_800.0,
            2,
        ),
        (
            "Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingNegativeStartTime.txt",
            -660_000.0,
            7,
        ),
    ] {
        let time = &reference(file)["time"];
        assert_eq!(time[0], start, "{file}");
        let end = time[time.len() - 1];
        assert!(end >= 0.0, "{file} reaches zero");
        let midnights = (1..=10)
            .map(|day| -DAY * f64::from(day))
            .filter(|midnight| *midnight >= start && *midnight < end)
            .count();
        assert_eq!(midnights, midnights_before_zero, "{file}");
    }
}

#[test]
fn only_a_sample_at_an_update_instant_may_match_the_value_before_it() {
    // Sample 76 of the negative-start cooling trace, as replayed: the reference holds the value
    // before the 04:00 update.
    let (reference, after, before) = (5_743.866_211, 5_697.319_041, 5_744.451_724);
    assert!(is_update_instant(-158_400.0));
    assert!(t_opt_matches(reference, after, before, true));
    assert!(!t_opt_matches(reference, after, before, false));
    // At the band's edge, either side.
    assert!(t_opt_matches(100.0, 100.0 + T_OPT_BAND, 0.0, false));
    assert!(!t_opt_matches(100.0, 100.0 + T_OPT_BAND + 0.01, 0.0, false));
    assert!(t_opt_matches(100.0, 0.0, 100.0 - T_OPT_BAND, true));
    assert!(!t_opt_matches(100.0, 0.0, 100.0 - T_OPT_BAND - 0.01, true));
    // One second either side of 04:00 is no update instant; 04:00 of any day, before t = 0
    // included, is.
    assert!(!is_update_instant(UPDATE_INSTANT - 1.0));
    assert!(!is_update_instant(UPDATE_INSTANT + 1.0));
    assert!(is_update_instant(UPDATE_INSTANT + 9.0 * DAY));
    assert!(is_update_instant(UPDATE_INSTANT - 3.0 * DAY));
}
