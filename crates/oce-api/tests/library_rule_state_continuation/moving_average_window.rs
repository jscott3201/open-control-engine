//! The same restarts over a trailing window kept by `Reals.MovingAverage`.
//!
//! The Library's AHU-0004 counted its state changes this way until it moved to the sampled counter
//! the parent module runs: `Integers.Change`, two conversions, a 3600 s `Reals.MovingAverage`, a
//! gain of 12 and a threshold, feeding a 3600 s `TrueDelay`. `fixtures/moving_window_count.jsonld`
//! is that graph under a name of the engine's own. It is not a Library rule and has no vectors:
//! the schedules are the Library's for AHU-0004, and the uninterrupted run is the reference.

use super::*;

const MOVING_WINDOW: Rule = Rule {
    id: "moving_window_count",
    cxf: include_bytes!("../fixtures/moving_window_count.jsonld"),
    vectors: "",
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
        assert_single_restart_at_every_tick(&MOVING_WINDOW, scenario(&schedules(), name));
    });
}

mod restart_after_every_tick_continues_identically {
    use super::*;

    for_each_counting_scenario!(|name| {
        assert_restart_after_every_tick(&MOVING_WINDOW, scenario(&schedules(), name));
    });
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
