//! Where a restart of AHU-0004 lands: the rule counts state changes with an `Integers.OnCounter`
//! read every 300 s by a `Discrete.Sampler`, and takes the total of an hour ago from twelve
//! `Discrete.UnitDelay` stages. A second chain watches the sample instants and drives
//! `yWindowValid`.
//!
//! The Library's clock is the sample period, so each of its frames is a sample instant.
//! `between_samples` drives the rule on a 60 s cadence with every change between two instants, so
//! that a restart can fall inside a sample interval.

use super::*;

/// `yFault` and `yWindowValid` after one frame.
fn outputs(row: &Row) -> (bool, bool) {
    let boundary = |name| {
        let path = resolve(row.boundary.iter().map(|(p, _)| p.as_str()), name);
        boundary_bool(row, &path)
    };
    (boundary("yFault"), boundary("yWindowValid"))
}

fn integer(row: &Row, suffix: &str) -> i64 {
    match connector(row, suffix) {
        Value::Integer(value) => value,
        other => panic!("{suffix} is an Integer, found {other:?}"),
    }
}

#[test]
fn window_and_persistence_survive_mid_window_restarts() {
    let rule = &AHU_0004;
    let all = scenarios(rule);
    // (scenario, snapshot time, changes in the window, `yFault`, `yWindowValid`)
    let points = [
        // First window filling, two changes in it, alarm delay not started.
        ("warmup_rate_never_asserts", 900.0, 2, false, false),
        // First window still filling; the count passed seven at 2400 s, so the alarm delay runs.
        ("sustained_thrash", 3000.0, 10, false, false),
        // Full window, 1800 s into the alarm delay after the count reached eight at 6000 s.
        ("eight_per_hour_trips", 7800.0, 8, false, true),
        // Fault asserted, burst over, count falling as changes leave the trailing hour.
        ("burst_ages_out_of_window", 11400.0, 10, true, true),
    ];
    for (name, seconds, count, fault, valid) in points {
        let scenario = scenario(&all, name);
        let a = uninterrupted(rule, scenario);
        let tick = tick_at(scenario, seconds);
        let row = &a[tick as usize];
        assert_eq!(
            (integer(row, "changeInWindowInt.y"), outputs(row)),
            (count, (fault, valid)),
            "{name}: the state the snapshot holds at {seconds} s"
        );
        let b = interrupted(rule, scenario, &[Some(tick)]);
        assert_identical(rule, scenario, &format!("mid-window {seconds} s"), &a, &b);
        // A cold start counts from zero and calls the count unreadable for another hour, whether
        // the window was filling (the uninterrupted run reads valid from 3600 s) or full.
        let mut cold = load(rule);
        let cold: Vec<Row> = ((tick + 1)..=scenario.ticks)
            .map(|next| advance(&mut cold, scenario, next, false))
            .collect();
        let differs = |of: fn((bool, bool)) -> bool| {
            cold.iter()
                .zip(&a[tick as usize + 1..])
                .any(|(cold, warm)| of(outputs(cold)) != of(outputs(warm)))
        };
        assert!(differs(|(_, valid)| valid), "{name}: yWindowValid");
        // The alarm that is standing or due is late or lost, where the scenario raises one.
        let raises = a.iter().any(|row| outputs(row).0);
        assert_eq!(differs(|(fault, _)| fault), raises, "{name}: yFault");
    }
}

/// `scenario` on a cadence `parts` times finer, with every change after t = 0 moved `shift` later.
fn between_samples(scenario: &Scenario, parts: u32, shift: f64) -> Scenario {
    let schedule = scenario
        .schedule
        .iter()
        .map(|(path, steps)| {
            let moved = steps
                .iter()
                .map(|(at, value)| (if *at > 0.0 { at + shift } else { 0.0 }, value.clone()));
            (path.clone(), moved.collect())
        })
        .collect();
    Scenario {
        name: format!("{}, changes {shift} s after a sample", scenario.name),
        start: scenario.start,
        step: scenario.step / f64::from(parts),
        ticks: scenario.ticks * u64::from(parts),
        schedule,
        // The Library's windows hold for its own schedule; Run A is the reference here.
        expect: Vec::new(),
        outputs: scenario.outputs.clone(),
    }
}

/// Eight changes, each 120 s after a sample instant, on a 60 s cadence. The restarts are one after
/// each frame of three stretches: around the eighth change, in the alarm delay up to the alarm, and
/// across the first full window, where `yWindowValid` rises.
pub(super) fn changes_between_samples() -> Run {
    let all = scenarios(&AHU_0004);
    let fine = between_samples(scenario(&all, "eight_per_hour_trips"), 5, 120.0);
    let points = [(5700.0, 6360.0), (9540.0, 9960.0), (3300.0, 3960.0)]
        .into_iter()
        .flat_map(|(from, to)| tick_at(&fine, from)..=tick_at(&fine, to))
        .collect();
    Run {
        rule: AHU_0004,
        scenario: fine,
        points,
    }
}

/// The same eight changes on the Library's cadence, on a clock that started a day earlier: the
/// sample grid of every `Sampler` and `UnitDelay` has another origin than zero.
pub(super) fn late_start() -> Run {
    let mut all = scenarios(&AHU_0004);
    let at = all.iter().position(|s| s.name == "eight_per_hour_trips");
    let late = Scenario {
        name: "eight_per_hour_trips, on a late clock".to_owned(),
        start: LATE_START,
        expect: Vec::new(),
        ..all.swap_remove(at.unwrap())
    };
    Run::restarted_at_every_tick(AHU_0004, late)
}

#[test]
fn a_rule_on_a_late_clock_continues_identically_after_every_tick() {
    let a = late_start().assert_restarts();
    assert_eq!(a[0].time, LATE_START);
    assert!(a.iter().any(|row| outputs(row).0), "the alarm rises");
}

#[test]
fn a_change_the_sampler_has_not_read_survives_a_restart_inside_the_sample_interval() {
    let run = changes_between_samples();
    let (rule, fine) = (&run.rule, &run.scenario);
    assert_eq!(fine.step, 60.0);
    let a = run.assert_restarts();
    // The eighth change comes at 6120 s and is counted at once, but the window reads it at the
    // next sample instant, 6300 s, where the alarm delay starts.
    let counted = |row: &Row| integer(row, "changeCount.y");
    let sampled = |row: &Row| match connector(row, "changeNow.y") {
        Value::Real(value) => value,
        other => panic!("the sampler holds a Real, found {other:?}"),
    };
    for (seconds, total, read) in [
        (6060.0, 7, 7.0),
        (6120.0, 8, 7.0),
        (6240.0, 8, 7.0),
        (6300.0, 8, 8.0),
    ] {
        let row = &a[tick_at(fine, seconds) as usize];
        assert_eq!((counted(row), sampled(row)), (total, read), "{seconds} s");
    }
    let rise = a.iter().position(|row| outputs(row).0).unwrap();
    assert_eq!(a[rise].time, 6300.0 + 3600.0);

    let between = |tick: &&u64| fine.time(**tick) % 300.0 != 0.0;
    let inside = run.points.iter().filter(between).count();
    assert_eq!(inside, 24, "restarts that fall between two sample instants");
    // And after every frame of the run, the state bytes compared each time.
    let every: Vec<_> = (0..=fine.ticks).map(Some).collect();
    let b = interrupted(rule, fine, &every);
    assert_identical(rule, fine, "restart after every tick", &a, &b);
}

#[test]
fn an_outage_over_a_sample_instant_invalidates_the_window_with_and_without_a_restart() {
    let rule = &AHU_0004;
    let all = scenarios(rule);
    let trips = scenario(&all, "eight_per_hour_trips");
    // The fault stands from 9600 s. No frame arrives at 10200 or 10500 s.
    let ticks: Vec<u64> = (0..=trips.ticks)
        .filter(|tick| !(10200.0..=10500.0).contains(&trips.time(*tick)))
        .collect();
    let drive = |restart_after: &dyn Fn(f64) -> bool| -> Vec<Row> {
        let mut engine = load(rule);
        let mut rows = Vec::new();
        for (generation, tick) in (1..).zip(&ticks) {
            rows.push(advance(&mut engine, trips, *tick, true));
            if restart_after(trips.time(*tick)) {
                engine = restart(|| load(rule), engine, generation);
            }
        }
        rows
    };
    let a = drive(&|_| false);
    for row in &a {
        let (fault, valid) = outputs(row);
        // The first frame after the outage sees a step of three samples. `yWindowValid` falls
        // there and comes back 7200 s (the window and the alarm delay) after the next regular
        // sample, at 11100 s. The alarm needs an hour without a skip and then its own delay.
        let expected = match row.time {
            t if t < 3600.0 => (false, false),
            t if t < 9600.0 => (false, true),
            t if t < 10800.0 => (true, true),
            t if t < 11100.0 + 7200.0 => (false, false),
            _ => (true, true),
        };
        assert_eq!((fault, valid), expected, "t = {} s", row.time);
    }
    // One restart in the outage; one while the window is invalid; one after every frame.
    assert_identical(rule, trips, "in the outage", &a, &drive(&|t| t == 9900.0));
    assert_identical(rule, trips, "invalid", &a, &drive(&|t| t == 14400.0));
    assert_identical(rule, trips, "every frame", &a, &drive(&|_| true));
}
