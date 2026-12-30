//! The same restarts over a trailing window kept by `Reals.MovingAverage`.
//!
//! The Library's AHU-0004 counted its state changes this way until it moved to the sampled counter
//! the parent module runs: `Integers.Change`, two conversions, a 3600 s `Reals.MovingAverage`, a
//! gain of 12 and a threshold, feeding a 3600 s `TrueDelay`. `fixtures/moving_window_count.jsonld`
//! is that graph under a name of the engine's own. It is not a Library rule and has no vectors:
//! the schedules are the Library's for AHU-0004, and the uninterrupted run is the reference.
//!
//! Those runs start at 0 s and store 73 checkpoints in a ring of 7204, so the start time and the
//! first checkpoint's time are 0 throughout, the ring never wraps and no checkpoint is ever
//! coalesced. [`late_start`], [`wrapped_ring`] and [`coalesced_checkpoints`] are for these.

use super::*;

const MOVING_WINDOW: Rule = Rule {
    id: "moving_window_count",
    cxf: include_bytes!("../fixtures/moving_window_count.jsonld"),
    vectors: "",
    frame_period: None,
};

/// AHU-0004's schedules on this graph's one input, with none of that rule's expectations.
fn schedules() -> Vec<Scenario> {
    let engine = load(&MOVING_WINDOW);
    let definitions = engine.input_definitions().unwrap();
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].value_type, ValueType::Integer);
    scenarios(&AHU_0004)
        .into_iter()
        .map(|mut scenario| {
            assert_eq!(scenario.schedule.len(), 1, "{}", scenario.name);
            scenario.schedule[0].0 = definitions[0].path.clone();
            Scenario {
                expect: Vec::new(),
                outputs: output_paths(&engine),
                ..scenario
            }
        })
        .collect()
}

mod single_restart_at_every_tick_continues_identically {
    use super::*;

    for_each_counting_scenario!(|name| {
        assert_single_restart_at_every_tick(
            &|| load(&MOVING_WINDOW),
            &MOVING_WINDOW,
            scenario(&schedules(), name),
        );
    });
}

mod restart_after_every_tick_continues_identically {
    use super::*;

    for_each_counting_scenario!(|name| {
        assert_restart_after_every_tick(
            &|| load(&MOVING_WINDOW),
            &MOVING_WINDOW,
            scenario(&schedules(), name),
        );
    });
}

/// The graph on a host that declares the Library's step: 29 checkpoints where the undeclared ring
/// has 7204, so that a run fills every slot and wraps.
const DECLARED_WINDOW: Rule = Rule {
    id: "moving_window_count, a frame every 300 s",
    frame_period: Some(300.0),
    ..MOVING_WINDOW
};

fn eight_changes_from(start: f64) -> Scenario {
    let mut all = schedules();
    let at = all.iter().position(|s| s.name == "eight_per_hour_trips");
    Scenario {
        name: format!("eight_per_hour_trips, from {start} s"),
        start,
        ..all.swap_remove(at.unwrap())
    }
}

/// A clock that started a day earlier: the window's start time and each checkpoint's are not 0.
/// The restarts end one window before the run does, so every checkpoint in a capture still comes
/// to lie at the window's start.
pub(super) fn late_start() -> Run {
    let mut run = Run::restarted_at_every_tick(MOVING_WINDOW, eight_changes_from(LATE_START));
    let end = run.scenario.time(run.scenario.ticks);
    let scenario = &run.scenario;
    run.points
        .retain(|tick| scenario.time(*tick) < end - 3600.0);
    run
}

/// The same run over the declared ring.
pub(super) fn wrapped_ring() -> Run {
    Run::restarted_at_every_tick(DECLARED_WINDOW, eight_changes_from(LATE_START))
}

/// Frames closer than each ring's resolution, which it answers by coalescing them: two hours at five
/// times the declared rate, and four frames a second where no period is declared.
pub(super) fn coalesced_checkpoints() -> [Run; 2] {
    [(DECLARED_WINDOW, 60.0, 120), (MOVING_WINDOW, 0.25, 12)].map(|(rule, step, ticks)| {
        let fast = Scenario {
            step,
            ticks,
            ..eight_changes_from(0.0)
        };
        Run::restarted_at_every_tick(rule, fast)
    })
}

#[test]
fn a_window_on_a_late_clock_continues_identically_after_every_tick() {
    let a = late_start().assert_restarts();
    assert_eq!(a[0].time, LATE_START);
}

#[test]
fn a_ring_that_wraps_continues_identically_after_every_tick() {
    let wrapped = wrapped_ring().assert_restarts();
    // The declared ring changes no output of a host that keeps its period.
    let undeclared = late_start();
    let whole = uninterrupted(&undeclared.rule, &undeclared.scenario);
    assert_eq!(wrapped.len(), whole.len());
    assert!(wrapped.iter().zip(&whole).all(|(l, r)| same_outputs(l, r)));
}

#[test]
fn the_coalesced_warning_is_not_repeated_after_a_restart_at_any_tick() {
    for run in coalesced_checkpoints() {
        let a = run.assert_restarts();
        let codes: Vec<_> = a.iter().flat_map(|row| &row.warnings).collect();
        assert!(
            matches!(codes[..], [(_, RuntimeWarningCode::MovingAverageCoalesced)]),
            "{}: {codes:?}",
            run.rule.id
        );
    }
}

/// So the restarts above are not all of a window that never fills.
#[test]
fn some_schedule_raises_the_fault() {
    let raises = |scenario: &Scenario| {
        let rows = uninterrupted(&MOVING_WINDOW, scenario);
        rows.iter()
            .any(|row| boundary_bool(row, &row.boundary[0].0))
    };
    assert!(schedules().iter().any(raises));
}

#[test]
fn moving_window_and_persistence_survive_mid_window_restarts() {
    let rule = &MOVING_WINDOW;
    let all = schedules();
    // (schedule, snapshot time, what the state holds at that instant)
    let points = [
        // Window still filling (t < 3600 s), count above the threshold, alarm delay running.
        ("sustained_thrash", 1800.0),
        // Full window, inside the 3600 s alarm delay after the count crossed.
        ("eight_per_hour_trips", 7800.0),
        // Fault asserted, burst over, count decaying as pulses leave the trailing hour.
        ("burst_ages_out_of_window", 11400.0),
        // Partially filled window carrying an extrapolated warm-up rate.
        ("warmup_rate_never_asserts", 900.0),
    ];
    for (name, seconds) in points {
        let scenario = scenario(&all, name);
        let a = uninterrupted(rule, scenario);
        let tick = tick_at(scenario, seconds);
        let count = connector(&a[tick as usize], "count.y");
        assert!(
            matches!(count, Value::Real(value) if value > 0.0),
            "{name}: window holds pulses at {seconds} s, count = {count:?}"
        );
        let b = interrupted(rule, scenario, &[Some(tick)]);
        assert_identical(rule, scenario, &format!("mid-window {seconds} s"), &a, &b);
        assert!(
            cold_start_diverges(rule, scenario, tick, &a),
            "{name}: a cold start at {seconds} s would empty the window"
        );
    }
}
