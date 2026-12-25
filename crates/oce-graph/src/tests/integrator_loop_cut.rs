use super::*;

fn real_value(state: &RunState, conn: ConnectorId) -> f64 {
    match &state.values[conn.0 as usize] {
        Value::Real(y) => *y,
        other => panic!("expected Real at {conn:?}, got {other:?}"),
    }
}

fn set(state: &mut RunState, conn: ConnectorId, value: Value) {
    state.values[conn.0 as usize] = value;
}

/// The loop closes through a `Sampler` firing every frame, which emits `add`'s current output at
/// each sample instant, so the integrator sees the same input as with a direct connection. Without
/// it the loop runs through the integrator's state only and is refused as a continuous loop
/// (issue #1208).
#[test]
fn integrator_with_reset_cuts_a_sampled_feedback_loop_and_integrates_what_it_held() {
    let mut b = ModelBuilder::default();
    let (integrator, integrator_in, integrator_out) = b.block_real(make(
        "CDL.Reals.IntegratorWithReset",
        &[("y_start", Value::Real(0.0))],
    ));
    let (_one, _, one_out) = b.block_real(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(1.0))],
    ));
    let (_reset, _, reset_out) = b.block_real(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    ));
    let (_trigger, _, trigger_out) = b.block_real(make(
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    ));
    let (add, add_in, add_out) = b.block_real(make("CDL.Reals.Add", &[]));
    let (_sampler, sampler_in, sampler_out) = b.block_real(make(
        "CDL.Discrete.Sampler",
        &[("samplePeriod", Value::Real(1.0))],
    ));

    b.connect(integrator_out[0], add_in[0]);
    b.connect(one_out[0], add_in[1]);
    b.connect(add_out[0], sampler_in[0]);
    b.connect(sampler_out[0], integrator_in[0]);
    b.connect(reset_out[0], integrator_in[1]);
    b.connect(trigger_out[0], integrator_in[2]);

    let sched = compile(&b.model, &b.blocks).expect("IntegratorWithReset must cut the loop");
    let pos = |id: BlockId| sched.order.iter().position(|&x| x == id).unwrap();
    assert!(
        pos(integrator) < pos(add),
        "the loop-cut output must be emitted before its feedback producer"
    );

    let mut state = allocate_state(&b.model, &b.blocks).expect("state within budget");
    let mut clock = Clock::default();
    let mut integrator_trace = Vec::new();
    let mut add_trace = Vec::new();
    for k in 0..5u32 {
        tick_once(
            &b.model,
            &sched,
            &b.blocks,
            &mut state,
            clock.frame(f64::from(k)),
        );
        integrator_trace.push(Value::Real(real_value(&state, integrator_out[0])));
        add_trace.push(Value::Real(real_value(&state, add_out[0])));
    }

    // Each second integrates the sum of the frame before: y(k) = y(k-1) + (y(k-1) + 1) * 1.
    for (idx, (got, want)) in integrator_trace
        .iter()
        .zip([0.0, 1.0, 3.0, 7.0, 15.0])
        .enumerate()
    {
        assert!(got.bit_eq(&Value::Real(want)), "integrator[{idx}]={got:?}");
    }
    for (idx, (got, want)) in add_trace.iter().zip([1.0, 2.0, 4.0, 8.0, 16.0]).enumerate() {
        assert!(got.bit_eq(&Value::Real(want)), "add[{idx}]={got:?}");
    }

    let repeat = {
        let mut state = allocate_state(&b.model, &b.blocks).expect("state within budget");
        let mut clock = Clock::default();
        (0..5u32)
            .map(|k| {
                tick_once(
                    &b.model,
                    &sched,
                    &b.blocks,
                    &mut state,
                    clock.frame(f64::from(k)),
                );
                Value::Real(real_value(&state, integrator_out[0]))
            })
            .collect::<Vec<_>>()
    };
    for (idx, (a, b)) in integrator_trace.iter().zip(&repeat).enumerate() {
        assert!(a.bit_eq(b), "determinism trace[{idx}] {a:?} vs {b:?}");
    }
}

#[test]
fn integrator_emit_ignores_current_tick_input_until_next_tick() {
    fn run(second_tick_u: f64) -> (Value, Value) {
        let mut b = ModelBuilder::default();
        let (_integrator, integrator_in, integrator_out) = b.block_real(make(
            "CDL.Reals.IntegratorWithReset",
            &[("y_start", Value::Real(5.0))],
        ));
        let sched = compile(&b.model, &b.blocks).unwrap();
        let mut state = allocate_state(&b.model, &b.blocks).expect("state within budget");
        let mut clock = Clock::default();
        set(&mut state, integrator_in[1], Value::Real(0.0));
        set(&mut state, integrator_in[2], Value::Boolean(false));

        set(&mut state, integrator_in[0], Value::Real(2.0));
        tick_once(&b.model, &sched, &b.blocks, &mut state, clock.frame(0.0));

        set(&mut state, integrator_in[0], Value::Real(second_tick_u));
        tick_once(&b.model, &sched, &b.blocks, &mut state, clock.frame(1.0));
        let current_tick_y = state.values[integrator_out[0].0 as usize].clone();

        set(&mut state, integrator_in[0], Value::Real(0.0));
        tick_once(&b.model, &sched, &b.blocks, &mut state, clock.frame(2.0));
        let next_tick_y = state.values[integrator_out[0].0 as usize].clone();
        (current_tick_y, next_tick_y)
    }

    let (small_now, small_next) = run(1.0);
    let (large_now, large_next) = run(999.0);
    assert!(
        small_now.bit_eq(&large_now),
        "current-tick output must ignore current u: {small_now:?} vs {large_now:?}"
    );
    // 5 + 2*1 at the second tick, whatever `u` it brings; that `u` counts from there on.
    assert!(small_now.bit_eq(&Value::Real(7.0)));
    assert!(small_next.bit_eq(&Value::Real(8.0)));
    assert!(large_next.bit_eq(&Value::Real(1006.0)));
}

/// An `IntegratorWithReset` (`u = 1`) whose output reaches its own `trigger` (through
/// `GreaterThreshold`, optionally then `Logical.Pre`) or its own `y_reset_in` (directly, or
/// through `Discrete.UnitDelay`). The other event input comes from a constant.
fn self_resetting_integrator(into_trigger: bool, delayed: bool) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let (_integrator, integrator_in, integrator_out) = b.block_real(make(
        "CDL.Reals.IntegratorWithReset",
        &[("y_start", Value::Real(0.0))],
    ));
    let (_one, _, one_out) = b.block_real(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(1.0))],
    ));
    b.connect(one_out[0], integrator_in[0]);
    if into_trigger {
        let (_reset, _, reset_out) = b.block_real(make(
            "CDL.Reals.Sources.Constant",
            &[("k", Value::Real(0.0))],
        ));
        let (_thr, thr_in, thr_out) = b.block_real(make(
            "CDL.Reals.GreaterThreshold",
            &[("t", Value::Real(2.5))],
        ));
        b.connect(reset_out[0], integrator_in[1]);
        b.connect(integrator_out[0], thr_in[0]);
        if delayed {
            let (_pre, pre_in, pre_out) = b.block_real(make("CDL.Logical.Pre", &[]));
            b.connect(thr_out[0], pre_in[0]);
            b.connect(pre_out[0], integrator_in[2]);
        } else {
            b.connect(thr_out[0], integrator_in[2]);
        }
    } else {
        let (_trigger, _, trigger_out) = b.block_real(make(
            "CDL.Logical.Sources.Constant",
            &[("k", Value::Boolean(false))],
        ));
        b.connect(trigger_out[0], integrator_in[2]);
        if delayed {
            let (_delay, delay_in, delay_out) = b.block_real(make(
                "CDL.Discrete.UnitDelay",
                &[("samplePeriod", Value::Real(1.0))],
            ));
            b.connect(integrator_out[0], delay_in[0]);
            b.connect(delay_out[0], integrator_in[1]);
        } else {
            b.connect(integrator_out[0], integrator_in[1]);
        }
    }
    b
}

#[test]
fn integrator_feedback_into_an_event_input_is_a_loop_naming_its_delay() {
    for (into_trigger, role, remedy) in [
        (
            true,
            oce_blocks::EventInputRole::Condition,
            "insert CDL.Logical.Pre on the path into it",
        ),
        (
            false,
            oce_blocks::EventInputRole::ResetValue,
            "insert CDL.Discrete.UnitDelay on the path into it",
        ),
    ] {
        let b = self_resetting_integrator(into_trigger, false);
        let err = compile(&b.model, &b.blocks).expect_err("feedback into an event input loops");
        let BuildError::AlgebraicLoop {
            members,
            event_inputs,
        } = &err
        else {
            panic!("expected a connector-level loop, got {err:?}");
        };
        assert_eq!(event_inputs.len(), 1, "{err}");
        assert_eq!(event_inputs[0].1, role);
        assert!(members.contains(&event_inputs[0].0));
        assert!(err.to_string().contains(remedy), "{err}");
    }
}

#[test]
fn integrator_feedback_through_its_delay_compiles() {
    for into_trigger in [true, false] {
        let b = self_resetting_integrator(into_trigger, true);
        compile(&b.model, &b.blocks)
            .unwrap_or_else(|err| panic!("into_trigger {into_trigger}: {err:?}"));
    }
}
