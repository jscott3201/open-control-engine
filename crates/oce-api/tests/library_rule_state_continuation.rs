//! Durable state continuation over two published open-control-library fault rules.
//!
//! AHU-0016 holds a `Logical.TrueDelay` persistence timer (900 s). AHU-0004 counts state changes
//! over the trailing hour with an `Integers.OnCounter`, a `Discrete.Sampler` and twelve
//! `Discrete.UnitDelay` stages on a 300 s grid, feeds the count to a `TrueDelay` (3600 s), and
//! reports with a second output, `yWindowValid`, whether the count can be read. Both CXF graphs
//! are byte-copied from the Library, never edited; their scenario vectors are the Library's in the
//! `oce/vectors/v1` format (see `fixtures/library_rules/README.md`). An engine crate cannot depend
//! on the leverage crate that owns that format (`oce-verify`), so this test keeps its own small
//! reader of the shape. `moving_average_window` runs the same schedules through the counter that
//! AHU-0004 had before, a `Reals.MovingAverage`, which neither rule holds any more.
//!
//! Run A drives one engine uninterrupted across each scenario. Run B captures
//! `Engine::state_snapshot` partway, takes the bytes through a host-envelope stand-in, parses them
//! with `EngineStateSnapshot::from_bytes`, restores into a fresh engine with
//! `restore_state`, and continues. Every observable output (boundary and internal connectors,
//! compared with `Value::bit_eq`) and the full canonical state bytes after every frame must equal
//! Run A's. The Library vectors' own expectations are checked against Run A, and a cold start at
//! the same point must diverge, so equality cannot come from state that was never at risk.
//!
//! The sweeps over the thirteen scenarios of AHU-0004 load the document for Run A, for the restart
//! before the first frame and for the one halfway, and take the engine of every other restart from
//! one [`RunSeed`], because the loads, one a restart, were most of their time (issue #1464). The
//! damaged captures of `state_words` go into children of a seed as well. The restart tests of all
//! other runs load the document each time, the sweeps of `moving_average_window` included, where a
//! capture of the window costs more than a load. That covers each kind of saved state: the runs
//! whose captures `state_words` damages all have such a restart test, and it holds that each state
//! word of every stateful class in these rules is noticed in one of them when it is lost.
//!
//! `sampled_window` places AHU-0004's named restarts: inside the counting window, inside a sample
//! interval, while the alarm delay runs, and across an outage.
//!
//! `state_words` then asks whether these restarts would notice a lost state word: it zeroes each
//! word of each stateful class in a capture and continues. `level_counter`, `delay_expiry` and
//! the late and declared windows of `moving_average_window` are the runs that the Library's
//! schedules lack for that: in those, some words hold 0 from the first frame to the last, or hold
//! what another word tells as well.

/// `$check(name)` as one test for each scenario of AHU-0004, named after it, so that nextest runs
/// them side by side: a sweep restarts the rule after every tick, about 950 restarts for the
/// thirteen (issue #1461). A scenario without a test, or a test without a scenario, fails the last
/// one.
macro_rules! for_each_counting_scenario {
    ($check:expr) => {
        for_each_counting_scenario! { $check;
            stable_state
            startup_pulse_is_inert
            four_transitions_per_hour
            sustained_thrash
            seven_per_hour_stays_clear
            eight_per_hour_trips
            thrash_stops_before_delay
            burst_ages_out_of_window
            warmup_rate_never_asserts
            aging_drop_coincides_with_maturity
            eight_changes_spanning_window_less_one_sample
            eight_changes_spanning_exactly_window
            long_run_alarm_clears_and_returns
        }
    };
    ($check:expr; $($name:ident)+) => {
        $(
            #[test]
            fn $name() {
                $check(stringify!($name));
            }
        )+

        #[test]
        fn every_scenario_of_the_rule_has_its_test() {
            let all = scenarios(&AHU_0004);
            let names: Vec<&str> = all.iter().map(|scenario| scenario.name.as_str()).collect();
            assert_eq!(names, [$(stringify!($name)),+]);
        }
    };
}

mod delay_expiry;
mod level_counter;
mod moving_average_window;
mod restarted_run;
mod sampled_window;
mod state_words;

use restarted_run::{LATE_START, Run};

use oce_api::{
    Engine, EngineOptions, EngineStateError, EngineStateSnapshot, FramePeriod, OcError,
    PointDirection, RunSeed, RuntimeWarningCode, StatePortability, Value, ValueType,
};

#[derive(Clone, Copy)]
struct Rule {
    id: &'static str,
    cxf: &'static [u8],
    vectors: &'static str,
    /// The frame period its host declares, in seconds.
    frame_period: Option<f64>,
}

const AHU_0016: Rule = Rule {
    id: "AHU-0016",
    cxf: include_bytes!("fixtures/library_rules/AHU-0016/graph.cxf.jsonld"),
    vectors: include_str!("fixtures/library_rules/AHU-0016/vectors.json"),
    frame_period: None,
};

const AHU_0004: Rule = Rule {
    id: "AHU-0004",
    cxf: include_bytes!("fixtures/library_rules/AHU-0004/graph.cxf.jsonld"),
    vectors: include_str!("fixtures/library_rules/AHU-0004/vectors.json"),
    frame_period: None,
};

/// One Library expectation window: `output` equals `equals` for every tick in `from..=to`.
struct Expect {
    output: String,
    from: f64,
    to: f64,
    equals: bool,
}

/// A Library scenario resolved against a loaded engine's own input definitions.
struct Scenario {
    name: String,
    /// Model time of the first frame. The schedule and the expectations count from it.
    start: f64,
    step: f64,
    ticks: u64,
    /// Per boundary input: its canonical path and its `(time, value)` steps, ascending.
    schedule: Vec<(String, Vec<(f64, Value)>)>,
    expect: Vec<Expect>,
    /// Every output connector of the loaded rule, in the engine's own listing order.
    outputs: Vec<String>,
}

impl Scenario {
    /// Seconds from the first frame to `tick`.
    fn elapsed(&self, tick: u64) -> f64 {
        // Multiply-based cadence, as the Library verifier drives it; no accumulated error.
        tick as f64 * self.step
    }

    fn time(&self, tick: u64) -> f64 {
        self.start + self.elapsed(tick)
    }

    /// The complete frame for `tick`: every input holds its latest step at or before that time.
    fn frame(&self, tick: u64) -> Vec<(String, Value)> {
        let t = self.elapsed(tick);
        self.schedule
            .iter()
            .map(|(path, steps)| {
                let (_, value) = steps
                    .iter()
                    .rev()
                    .find(|(at, _)| *at <= t)
                    .expect("every Library input is defined from t = 0");
                (path.clone(), value.clone())
            })
            .collect()
    }
}

/// Everything a host can observe after one accepted frame.
#[derive(Debug)]
struct Row {
    time: f64,
    /// Committed boundary outputs from the `CompletedFrame` receipt.
    boundary: Vec<(String, Value)>,
    /// Latest value of every output connector, internal ones included.
    connectors: Vec<(String, Value)>,
    /// The warnings of the frame, each with the block that raised it.
    warnings: Vec<(u32, RuntimeWarningCode)>,
    /// Canonical durable state bytes after the frame, when the caller captured them.
    state: Option<Vec<u8>>,
}

fn same_values(left: &[(String, Value)], right: &[(String, Value)]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|((lp, lv), (rp, rv))| lp == rp && lv.bit_eq(rv))
}

fn same_outputs(left: &Row, right: &Row) -> bool {
    left.time.to_bits() == right.time.to_bits()
        && same_values(&left.boundary, &right.boundary)
        && same_values(&left.connectors, &right.connectors)
        && left.warnings == right.warnings
}

fn load(rule: &Rule) -> Engine {
    let mut options = EngineOptions::default();
    options.frame_period = rule
        .frame_period
        .map(|seconds| FramePeriod::from_seconds(seconds).unwrap());
    let mut engine = Engine::with_options(options);
    let (report, _) = engine.load_cxf(rule.cxf).unwrap();
    assert!(
        report.warnings.is_empty(),
        "{}: unexpected load warnings {:?}",
        rule.id,
        report.warnings
    );
    engine
}

/// The engines that restarts after a frame continue in: children of one load of `rule`.
fn seed(rule: &Rule) -> RunSeed {
    let seed = load(rule).into_run_seed();
    seed.map_err(|(_, error)| error).unwrap()
}

fn json_value(json: &serde_json::Value, want: &ValueType) -> Value {
    match want {
        ValueType::Real => Value::Real(json.as_f64().unwrap()),
        ValueType::Integer => Value::Integer(json.as_i64().unwrap()),
        ValueType::Boolean => Value::Boolean(json.as_bool().unwrap()),
        other => panic!("Library vectors stage no {other:?} inputs"),
    }
}

/// Resolve a point name to the one engine path ending in `.<name>`: the vector format's name
/// rule, a unique suffix at a `.` boundary.
fn resolve<'a>(paths: impl Iterator<Item = &'a str>, name: &str) -> String {
    let hits: Vec<_> = paths
        .filter(|path| path.ends_with(&format!(".{name}")))
        .collect();
    assert_eq!(hits.len(), 1, "point `{name}` must resolve once: {hits:?}");
    hits[0].to_owned()
}

fn scenarios(rule: &Rule) -> Vec<Scenario> {
    let doc: serde_json::Value = serde_json::from_str(rule.vectors).unwrap();
    assert_eq!(doc["schema"], "oce/vectors/v1");
    let step = doc["clock"]["step_s"].as_f64().unwrap();
    let horizon = doc["clock"]["horizon_s"].as_f64().unwrap();
    let ticks = (horizon / step).floor() as u64;
    assert_eq!(
        ticks as f64 * step,
        horizon,
        "{}: horizon is on the cadence",
        rule.id
    );

    let engine = load(rule);
    let definitions = engine.input_definitions().unwrap();
    let boundary: Vec<String> = engine
        .topology()
        .boundary_outputs
        .into_iter()
        .map(|declared| declared.path.to_string())
        .collect();
    doc["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scenario| {
            let mut schedule = Vec::new();
            for (name, spec) in scenario["inputs"].as_object().unwrap() {
                let path = resolve(definitions.iter().map(|d| d.path.as_str()), name);
                let want = &definitions
                    .iter()
                    .find(|d| d.path == path)
                    .unwrap()
                    .value_type;
                let steps = match spec {
                    serde_json::Value::Array(steps) => steps
                        .iter()
                        .map(|s| (s["t"].as_f64().unwrap(), json_value(&s["value"], want)))
                        .collect::<Vec<_>>(),
                    constant => vec![(0.0, json_value(constant, want))],
                };
                assert!(steps.windows(2).all(|w| w[0].0 < w[1].0));
                assert_eq!(steps[0].0, 0.0, "{name} is defined from t = 0");
                schedule.push((path, steps));
            }
            assert_eq!(schedule.len(), definitions.len(), "every frame is complete");
            let expect = scenario["expect"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| Expect {
                    output: resolve(
                        boundary.iter().map(String::as_str),
                        e["output"].as_str().unwrap(),
                    ),
                    from: e["from_s"].as_f64().unwrap(),
                    to: e["to_s"].as_f64().unwrap(),
                    equals: e["equals"].as_bool().unwrap(),
                })
                .collect();
            Scenario {
                name: scenario["name"].as_str().unwrap().to_owned(),
                start: 0.0,
                step,
                ticks,
                schedule,
                expect,
                outputs: output_paths(&engine),
            }
        })
        .collect()
}

/// Every output connector the engine lists, in its own deterministic order.
fn output_paths(engine: &Engine) -> Vec<String> {
    engine
        .io()
        .iter()
        .filter(|point| point.direction == PointDirection::Out)
        .map(|point| point.path)
        .collect()
}

fn advance(engine: &mut Engine, scenario: &Scenario, tick: u64, capture: bool) -> Row {
    let inputs = scenario.frame(tick);
    let entries: Vec<_> = inputs
        .iter()
        .map(|(p, v)| (p.as_str(), v.clone()))
        .collect();
    let prepared = engine.prepare_frame(scenario.time(tick), &entries).unwrap();
    let completed = engine.execute_frame(prepared).unwrap();
    let connectors = scenario
        .outputs
        .iter()
        .map(|path| (path.clone(), engine.get_output(path).unwrap()))
        .collect();
    Row {
        time: completed.time(),
        boundary: completed.outputs().to_vec(),
        connectors,
        warnings: completed
            .diagnostics()
            .iter()
            .map(|warning| (warning.block_index, warning.code))
            .collect(),
        state: capture.then(|| engine.state_snapshot().unwrap().into_bytes()),
    }
}

/// Stand-in for the host's authenticated sealed envelope (docs/host-responsibilities.md).
///
/// OCE authenticates nothing; the host binds the exact snapshot bytes to its approved
/// build/deployment qualifier and generation and checks them **before** `from_bytes`. This
/// stand-in models that ordering only. It is not an authentication scheme.
struct SealedEnvelope {
    deployment: &'static str,
    generation: u64,
    payload: Vec<u8>,
}

const DEPLOYMENT: &str = "library-rule-continuation-test";

impl SealedEnvelope {
    fn seal(generation: u64, payload: Vec<u8>) -> Self {
        Self {
            deployment: DEPLOYMENT,
            generation,
            payload,
        }
    }

    /// Release the OCE bytes only for the approved deployment and the expected generation.
    fn approve(self, deployment: &str, generation: u64) -> Option<Vec<u8>> {
        (self.deployment == deployment && self.generation == generation).then_some(self.payload)
    }
}

/// Capture, retire the process, approve the envelope, parse and restore into a `fresh` engine.
fn restart(fresh: impl FnOnce() -> Engine, retiring: Engine, generation: u64) -> Engine {
    let captured = retiring.state_snapshot().unwrap().into_bytes();
    drop(retiring);
    resume(fresh, captured, generation)
}

/// The restart path from durable bytes: host approval, bounded parse, a `fresh` engine, restore.
fn resume(fresh: impl FnOnce() -> Engine, captured: Vec<u8>, generation: u64) -> Engine {
    let sealed = SealedEnvelope::seal(generation, captured);
    let approved = sealed.approve(DEPLOYMENT, generation).unwrap();
    let snapshot = EngineStateSnapshot::from_bytes(&approved).unwrap();
    // No target-bound class participates in either rule.
    assert_eq!(snapshot.portability(), &StatePortability::Portable);
    let mut fresh = fresh();
    fresh.restore_state(&snapshot).unwrap();
    assert_eq!(
        fresh.state_snapshot().unwrap().as_bytes(),
        approved.as_slice(),
        "restore reproduces the captured state exactly"
    );
    fresh
}

/// Run A: one engine, no interruption.
fn uninterrupted(rule: &Rule, scenario: &Scenario) -> Vec<Row> {
    let mut engine = load(rule);
    (0..=scenario.ticks)
        .map(|tick| advance(&mut engine, scenario, tick, true))
        .collect()
}

/// Run B: restart through a durable snapshot after each tick in `restart_after`. `None` is the
/// startup window itself — a snapshot captured after load and before any frame.
fn interrupted(rule: &Rule, scenario: &Scenario, restart_after: &[Option<u64>]) -> Vec<Row> {
    interrupted_into(&|| load(rule), rule, scenario, restart_after)
}

/// [`interrupted`], where each restart after a frame continues in a `fresh` engine. The one before
/// the first frame and the one after the tick [`halfway`] load the rule.
fn interrupted_into(
    fresh: &dyn Fn() -> Engine,
    rule: &Rule,
    scenario: &Scenario,
    restart_after: &[Option<u64>],
) -> Vec<Row> {
    let mut engine = load(rule);
    let mut generation = 0;
    if restart_after.contains(&None) {
        generation += 1;
        engine = restart(|| load(rule), engine, generation);
    }
    let mut rows = Vec::new();
    for tick in 0..=scenario.ticks {
        rows.push(advance(&mut engine, scenario, tick, true));
        if restart_after.contains(&Some(tick)) {
            generation += 1;
            engine = if tick == halfway(scenario) {
                restart(|| load(rule), engine, generation)
            } else {
                restart(fresh, engine, generation)
            };
        }
    }
    rows
}

fn assert_identical(rule: &Rule, scenario: &Scenario, label: &str, a: &[Row], b: &[Row]) {
    assert_eq!(a.len(), b.len());
    for (tick, (left, right)) in a.iter().zip(b).enumerate() {
        assert!(
            same_outputs(left, right) && left.state.is_some() && left.state == right.state,
            "{} / {} / {label}: run B diverged at row {tick} (t = {} s)\n\
             A: {:?} {:?}\nB: {:?} {:?}",
            rule.id,
            scenario.name,
            left.time,
            left.connectors,
            left.warnings,
            right.connectors,
            right.warnings
        );
    }
}

fn boundary_bool(row: &Row, path: &str) -> bool {
    match row.boundary.iter().find(|(p, _)| p == path) {
        Some((_, Value::Boolean(value))) => *value,
        other => panic!("{path} is a Boolean boundary output, found {other:?}"),
    }
}

fn connector(row: &Row, suffix: &str) -> Value {
    let path = resolve(row.connectors.iter().map(|(p, _)| p.as_str()), suffix);
    row.connectors
        .iter()
        .find(|(p, _)| *p == path)
        .unwrap()
        .1
        .clone()
}

/// The Library's own expectations hold on Run A, so the fixtures execute as verified upstream.
fn assert_library_expectations(rule: &Rule, scenario: &Scenario, rows: &[Row]) {
    for row in rows {
        for e in &scenario.expect {
            if row.time >= e.from && row.time <= e.to {
                assert_eq!(
                    boundary_bool(row, &e.output),
                    e.equals,
                    "{} / {}: t = {} s",
                    rule.id,
                    scenario.name,
                    row.time
                );
            }
        }
    }
}

fn scenario<'a>(all: &'a [Scenario], name: &str) -> &'a Scenario {
    all.iter().find(|s| s.name == name).unwrap()
}

/// Cold start at `tick + 1`: a fresh engine continues with no restore. Its rows must differ from
/// Run A's, or the restored state at that point was not load-bearing.
fn cold_start_diverges(rule: &Rule, scenario: &Scenario, tick: u64, a: &[Row]) -> bool {
    let mut cold = load(rule);
    ((tick + 1)..=scenario.ticks).any(|next| {
        let row = advance(&mut cold, scenario, next, false);
        let reference = &a[next as usize];
        !same_values(&row.boundary, &reference.boundary)
            || !same_values(&row.connectors, &reference.connectors)
    })
}

fn tick_at(scenario: &Scenario, seconds: f64) -> u64 {
    let tick = (seconds / scenario.step) as u64;
    assert_eq!(scenario.time(tick), seconds);
    tick
}

#[test]
fn library_fixtures_meet_their_own_vectors_uninterrupted() {
    for rule in [&AHU_0016, &AHU_0004] {
        let all = scenarios(rule);
        assert!(!all.is_empty());
        for scenario in &all {
            let first = uninterrupted(rule, scenario);
            assert_library_expectations(rule, scenario, &first);
            // Determinism: a second uninterrupted run is bit-identical, state bytes included.
            assert_identical(
                rule,
                scenario,
                "repeat",
                &first,
                &uninterrupted(rule, scenario),
            );
        }
    }
}

/// Run B for one restart point: the bytes Run A captured after tick `point` (or after load, before
/// any frame) resume a `fresh` engine, which must then reproduce Run A's remaining rows.
///
/// To keep the sweeps inside the per-PR CI budget, continuation rows compare every boundary and
/// internal output bit-exactly and the first and the final row also compare the full canonical state
/// bytes.
/// The chained and mid-window tests compare state bytes after every frame.
fn assert_single_restart(
    fresh: impl FnOnce() -> Engine,
    rule: &Rule,
    scenario: &Scenario,
    a: &[Row],
    point: Option<u64>,
) {
    let captured = match point {
        None => load(rule).state_snapshot().unwrap().into_bytes(),
        Some(tick) => a[tick as usize].state.clone().unwrap(),
    };
    let mut engine = resume(fresh, captured, 1);
    let next = point.map_or(0, |k| k + 1);
    let departure = departure(&mut engine, scenario, a, next);
    let label = format!("{} / {} / restart after {point:?}", rule.id, scenario.name);
    if let Some((reference, row)) = departure.outputs {
        panic!(
            "{label}: diverged at t = {} s\nA: {:?} {:?}\nB: {:?} {:?}",
            row.time, reference.connectors, reference.warnings, row.connectors, row.warnings
        );
    }
    let state = departure.state;
    assert_eq!(state, None, "{label}: the state bytes diverged");
}

/// Where a continuation leaves Run A.
struct Departure<'a> {
    /// The first row of Run A, and of the continuation, that differ in an output or a warning.
    /// The continuation stops there.
    outputs: Option<(&'a Row, Row)>,
    /// The time of the first row with other state bytes, of the two that compare them: the first
    /// and the last.
    state: Option<f64>,
}

/// Drive `engine` from tick `next` to the end of the scenario beside Run A.
fn departure<'a>(
    engine: &mut Engine,
    scenario: &Scenario,
    a: &'a [Row],
    next: u64,
) -> Departure<'a> {
    let mut departure = Departure {
        outputs: None,
        state: None,
    };
    for tick in next..=scenario.ticks {
        let capture = tick == next || tick == scenario.ticks;
        let row = advance(engine, scenario, tick, capture);
        let reference = &a[tick as usize];
        if !same_outputs(reference, &row) {
            departure.outputs = Some((reference, row));
            break;
        }
        if capture && departure.state.is_none() && reference.state != row.state {
            departure.state = Some(row.time);
        }
    }
    departure
}

/// The tick after which a sweep restarts into a loaded rule, whatever its other restarts continue
/// in: a restore that goes wrong only in an engine loaded alone, and only from a capture taken
/// after a frame, then fails every sweep.
fn halfway(scenario: &Scenario) -> u64 {
    scenario.ticks / 2
}

/// One restart before the first frame, into a loaded rule, and one after every tick but the last,
/// each into a `fresh` engine but for the one [`halfway`].
fn assert_single_restart_at_every_tick(
    fresh: &dyn Fn() -> Engine,
    rule: &Rule,
    scenario: &Scenario,
) {
    let a = uninterrupted(rule, scenario);
    assert_single_restart(|| load(rule), rule, scenario, &a, None);
    for tick in 0..scenario.ticks {
        if tick == halfway(scenario) {
            assert_single_restart(|| load(rule), rule, scenario, &a, Some(tick));
        } else {
            assert_single_restart(fresh, rule, scenario, &a, Some(tick));
        }
    }
}

/// Run B restarts after load and after every tick, the last one included.
fn assert_restart_after_every_tick(fresh: &dyn Fn() -> Engine, rule: &Rule, scenario: &Scenario) {
    let a = uninterrupted(rule, scenario);
    let every: Vec<_> = std::iter::once(None)
        .chain((0..=scenario.ticks).map(Some))
        .collect();
    let b = interrupted_into(fresh, rule, scenario, &every);
    assert_identical(rule, scenario, "restart after every tick", &a, &b);
}

#[test]
fn persistence_rule_single_restart_at_every_tick_continues_identically() {
    for scenario in &scenarios(&AHU_0016) {
        assert_single_restart_at_every_tick(&|| load(&AHU_0016), &AHU_0016, scenario);
    }
}

#[test]
fn persistence_rule_restart_after_every_tick_continues_identically() {
    for scenario in &scenarios(&AHU_0016) {
        assert_restart_after_every_tick(&|| load(&AHU_0016), &AHU_0016, scenario);
    }
}

mod counting_rule_single_restart_at_every_tick_continues_identically {
    use super::*;

    for_each_counting_scenario!(|name| {
        let seed = seed(&AHU_0004);
        let child = || seed.fresh_engine().unwrap();
        let all = scenarios(&AHU_0004);
        assert_single_restart_at_every_tick(&child, &AHU_0004, scenario(&all, name));
    });
}

mod counting_rule_restart_after_every_tick_continues_identically {
    use super::*;

    for_each_counting_scenario!(|name| {
        let seed = seed(&AHU_0004);
        let child = || seed.fresh_engine().unwrap();
        let all = scenarios(&AHU_0004);
        assert_restart_after_every_tick(&child, &AHU_0004, scenario(&all, name));
    });
}

#[test]
fn persistence_timer_survives_a_mid_dwell_restart() {
    let rule = &AHU_0016;
    let all = scenarios(rule);
    let both_open = scenario(&all, "both_open");
    let a = uninterrupted(rule, both_open);
    let fault = &both_open.expect[0].output;
    // t = 480 s: both valves have been open since t = 0, the 900 s delay is half elapsed, and the
    // fault is not yet asserted. Same point in `transient_overlap`, whose overlap ends at 600 s.
    let mid = tick_at(both_open, 480.0);
    assert!(!boundary_bool(&a[mid as usize], fault));
    assert!(connector(&a[mid as usize], "bothOpen.y").bit_eq(&Value::Boolean(true)));
    let first_true = a.iter().position(|row| boundary_bool(row, fault)).unwrap();
    assert_eq!(
        a[first_true].time, 900.0,
        "TrueDelay asserts at exactly delayTime"
    );
    let b = interrupted(rule, both_open, &[Some(mid)]);
    assert_identical(rule, both_open, "mid-dwell", &a, &b);
    assert!(
        cold_start_diverges(rule, both_open, mid, &a),
        "a cold start would restart the 900 s clock"
    );

    let transient = scenario(&all, "transient_overlap");
    let a = uninterrupted(rule, transient);
    let b = interrupted(rule, transient, &[Some(mid)]);
    assert_identical(rule, transient, "mid-dwell, released", &a, &b);
}

#[test]
fn restore_guards_refuse_advanced_and_foreign_targets_without_mutation() {
    let all = scenarios(&AHU_0016);
    let both_open = scenario(&all, "both_open");
    let a = uninterrupted(&AHU_0016, both_open);
    let mid = tick_at(both_open, 480.0) as usize;
    let snapshot = EngineStateSnapshot::from_bytes(a[mid].state.as_deref().unwrap()).unwrap();

    // A target that already accepted a frame has left the durable restore window.
    let mut advanced = load(&AHU_0016);
    advance(&mut advanced, both_open, 0, false);
    let before = advanced.state_snapshot().unwrap().into_bytes();
    assert!(matches!(
        advanced.restore_state(&snapshot),
        Err(OcError::State {
            source: EngineStateError::DurableTargetAdvanced,
            ..
        })
    ));
    assert_eq!(advanced.state_snapshot().unwrap().as_bytes(), before);

    // The other rule's executable refuses the bytes: they are of another program.
    let mut foreign = load(&AHU_0004);
    let before = foreign.state_snapshot().unwrap().into_bytes();
    assert!(matches!(
        foreign.restore_state(&snapshot),
        Err(OcError::State {
            source: EngineStateError::ProgramMismatch { .. },
            ..
        })
    ));
    let exported = advanced.program_manifest().unwrap();
    match exported.compare(&foreign.program_manifest().unwrap()) {
        Err(EngineStateError::IncompatibleExecution { subject, .. }) => {
            assert_eq!(subject, "block key");
        }
        other => panic!("expected a difference, got {other:?}"),
    }
    assert_eq!(foreign.state_snapshot().unwrap().as_bytes(), before);
    // A refusal leaves the window open: the matching capture still restores afterwards.
    let own = foreign.state_snapshot().unwrap();
    foreign.restore_state(&own).unwrap();
}
