//! First live Real faults, compared with the same scheduled blocks in reference execution.

use core::cell::Cell;
use oce_blocks::numeric::Expression;

use oce_blocks::numeric::{Fault, NonFinite, Probe, Site};

use super::*;
use crate::tick::{EvaluationFault, Pass, eval_with_probe, seed_state};

mod continuation;
mod equations;
mod expression_witnesses;
mod state_writes;

/// Evaluate `frame` with a recorder, in place. A refused attempt leaves `state` part-written, and
/// no frame may continue from it ([`eval_tick`]): a test that goes on runs the attempt on a copy.
fn observed_tick(
    b: &ModelBuilder,
    schedule: &Schedule,
    state: &mut RunState,
    frame: ClockFrame,
) -> Result<(), EvaluationFault> {
    let cell = Cell::new(None);
    tick_with_recorder(b, schedule, state, frame, Probe::recording(&cell))
}

fn tick_with_recorder(
    b: &ModelBuilder,
    schedule: &Schedule,
    state: &mut RunState,
    frame: ClockFrame,
    probe: Probe<'_>,
) -> Result<(), EvaluationFault> {
    eval_with_probe(
        &mut EvalContext {
            model: &b.model,
            schedule,
            blocks: &b.blocks,
            diagnostics: &NoopDiagnostics,
            state,
            initial: frame.initial,
            step: frame.step,
            skipped: 0.0,
        },
        frame.t,
        probe,
    )
}

fn expected(block: BlockId, pass: Pass, site: Site, kind: NonFinite) -> EvaluationFault {
    EvaluationFault {
        block,
        pass,
        fault: Fault::new(site, kind),
    }
}

#[test]
fn divide_fault_names_the_producer_before_line_cast_or_unselected_switch_arm() {
    let mut b = ModelBuilder::default();
    let (_, healthy, _) = b.block_real(make("CDL.Reals.Divide", &[]));
    let (producer, operands, quotient) = b.block_real(make("CDL.Reals.Divide", &[]));
    let (_, line, line_out) = b.block_real(make("CDL.Reals.Line", &[]));
    let (_, cast, integer) = b.block_real(make("CDL.Conversions.RealToInteger", &[]));
    let (_, switch, selected) = b.block_real(make("CDL.Reals.Switch", &[]));
    for consumer in [line[4], cast[0], switch[0]] {
        b.connect(quotient[0], consumer);
    }
    let schedule = compile(&b.model, &b.blocks).unwrap();
    for (numerator, denominator, kind, raw, limited, converted) in [
        (0.0, 0.0, NonFinite::Nan, f64::NAN, 18.0, 0),
        (
            1.0,
            0.0,
            NonFinite::PositiveInfinity,
            f64::INFINITY,
            12.0,
            i64::MAX,
        ),
        (
            1.0,
            -0.0,
            NonFinite::NegativeInfinity,
            f64::NEG_INFINITY,
            18.0,
            i64::MIN,
        ),
    ] {
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        for (port, x) in [
            (healthy[1], 1.0),
            (operands[0], numerator),
            (operands[1], denominator),
            (line[0], 10.0),
            (line[1], 18.0),
            (line[2], 20.0),
            (line[3], 12.0),
            (switch[2], 17.0),
        ] {
            state.values[port.0 as usize] = Value::Real(x);
        }
        let frame = clock.frame(0.0);
        let mut attempt = state.clone();
        assert_eq!(
            observed_tick(&b, &schedule, &mut attempt, frame),
            Err(expected(producer, Pass::Emit, Site::Output(0), kind))
        );
        assert!(attempt.values[quotient[0].0 as usize].bit_eq(&Value::Real(0.0)));
        assert!(attempt.values[selected[0].0 as usize].bit_eq(&Value::Real(0.0)));

        tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
        for (port, want) in [
            (quotient[0], Value::Real(raw)),
            (line_out[0], Value::Real(limited)),
            (integer[0], Value::Integer(converted)),
            (selected[0], Value::Real(17.0)),
        ] {
            assert!(
                state.values[port.0 as usize].bit_eq(&want),
                "port {port:?} expected {want:?}"
            );
        }
    }
}

#[test]
fn log_zero_faults_each_time_and_reference_keeps_its_domain_warning() {
    let mut b = ModelBuilder::default();
    let (id, inputs, out) = b.block_real(make("CDL.Reals.Log", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    let diag = CapturingDiagnostics::default();
    for t in [0.0, 1.0] {
        let frame = clock.frame(t);
        assert_eq!(
            observed_tick(&b, &schedule, &mut state.clone(), frame),
            Err(expected(
                id,
                Pass::Emit,
                Site::Output(0),
                NonFinite::NegativeInfinity
            ))
        );
        tick_with_diag(&b.model, &schedule, &b.blocks, &mut state, frame, &diag);
        assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::NEG_INFINITY)));
    }
    let events = diag.events.borrow();
    assert_eq!(events.len(), 2);
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.source, "CDL.Reals.Log");
        assert_eq!(event.code, oce_blocks::RuntimeWarningCode::LogDomain);
        assert_eq!(event.block_index, id.0);
        assert!(event.message.contains("greater than zero"));
        assert_eq!(event.time_bits, (i as f64).to_bits());
    }
    state.values[inputs[0].0 as usize] = Value::Real(1.0);
    observed_tick(&b, &schedule, &mut state, clock.frame(2.0)).unwrap();
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(0.0)));
}

#[test]
fn an_emission_used_only_on_the_unselected_switch_arm_is_live() {
    let mut b = ModelBuilder::default();
    let (id, _, quotient) = b.block_real(make("CDL.Reals.Divide", &[]));
    let (_, switch, out) = b.block_real(make("CDL.Reals.Switch", &[]));
    b.connect(quotient[0], switch[0]);
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[switch[2].0 as usize] = Value::Real(9.0);
    let frame = clock.frame(0.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(id, Pass::Emit, Site::Output(0), NonFinite::Nan))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(9.0)));
}

#[test]
fn gather_checks_min_operands_before_min_can_drop_a_nan() {
    let mut b = ModelBuilder::default();
    let (id, input, out) = b.block_real(make("CDL.Reals.Min", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[input[0].0 as usize] = Value::Real(8.0);
    state.values[input[1].0 as usize] = Value::Real(f64::NAN);
    let frame = clock.frame(0.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(id, Pass::Emit, Site::Input(1), NonFinite::Nan))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(8.0)));
    state.values[input[1].0 as usize] = Value::Real(-0.0);
    observed_tick(&b, &schedule, &mut state, clock.frame(1.0)).unwrap();
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(-0.0)));
}

#[test]
fn average_reports_overflow_in_the_sum_before_halving() {
    let mut b = ModelBuilder::default();
    let (id, inputs, out) = b.block_real(make("CDL.Reals.Average", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    for port in &inputs {
        state.values[port.0 as usize] = Value::Real(f64::MAX);
    }
    let frame = clock.frame(0.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(
            id,
            Pass::Emit,
            Site::Expression(Expression::Sum),
            NonFinite::PositiveInfinity
        ))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::INFINITY)));
    state.values[inputs[1].0 as usize] = Value::Real(-f64::MAX);
    observed_tick(&b, &schedule, &mut state, clock.frame(1.0)).unwrap();
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(0.0)));
}

#[test]
fn comparator_checks_a_shifted_threshold_only_when_the_latch_uses_it() {
    for (class, threshold, site, kind) in [
        (
            "CDL.Reals.GreaterThreshold",
            -f64::MAX,
            Expression::LowerHysteresisThreshold,
            NonFinite::NegativeInfinity,
        ),
        (
            "CDL.Reals.LessThreshold",
            f64::MAX,
            Expression::UpperHysteresisThreshold,
            NonFinite::PositiveInfinity,
        ),
    ] {
        let mut b = ModelBuilder::default();
        let (id, _, out) = b.block_real(make(
            class,
            &[
                ("t", Value::Real(threshold)),
                ("h", Value::Real(f64::MAX)),
                ("pre_y_start", Value::Boolean(false)),
            ],
        ));
        let schedule = compile(&b.model, &b.blocks).unwrap();
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
        assert!(state.values[out[0].0 as usize].bit_eq(&Value::Boolean(true)));
        let frame = clock.frame(1.0);
        assert_eq!(
            observed_tick(&b, &schedule, &mut state.clone(), frame),
            Err(expected(id, Pass::Emit, Site::Expression(site), kind))
        );
        tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
        assert!(state.values[out[0].0 as usize].bit_eq(&Value::Boolean(true)));
    }
}

#[test]
fn pulse_overflow_is_live_only_in_its_high_interval_including_source_seeding() {
    for (shift, high_at_zero) in [(0.0, true), (0.5, false)] {
        let mut b = ModelBuilder::default();
        let (id, _, out) = b.block_real(make(
            "CDL.Reals.Sources.Pulse",
            &[
                ("offset", Value::Real(f64::MAX)),
                ("amplitude", Value::Real(f64::MAX)),
                ("period", Value::Real(1.0)),
                ("shift", Value::Real(shift)),
            ],
        ));
        let schedule = compile(&b.model, &b.blocks).unwrap();
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        let reference = if high_at_zero {
            f64::INFINITY
        } else {
            f64::MAX
        };
        assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(reference)));
        state.values[out[0].0 as usize] = Value::Real(0.0);
        let cell = Cell::new(None);
        let result = seed_state(
            &b.model,
            &b.blocks,
            &state.slots,
            &mut state.words,
            &mut state.values,
            Probe::recording(&cell),
        );
        if high_at_zero {
            assert_eq!(
                result,
                Err(expected(
                    id,
                    Pass::Seed,
                    Site::Output(0),
                    NonFinite::PositiveInfinity
                ))
            );
            assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(0.0)));
        } else {
            result.unwrap();
            assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::MAX)));
            let frame = clock.frame(0.5);
            assert_eq!(
                observed_tick(&b, &schedule, &mut state.clone(), frame),
                Err(expected(
                    id,
                    Pass::Emit,
                    Site::Output(0),
                    NonFinite::PositiveInfinity
                ))
            );
        }
    }
}

#[test]
fn empty_extrema_seed_their_reference_identities_but_nonempty_extrema_are_finite() {
    for (class, kind, identity) in [
        (
            "CDL.Reals.MultiMin",
            NonFinite::PositiveInfinity,
            f64::INFINITY,
        ),
        (
            "CDL.Reals.MultiMax",
            NonFinite::NegativeInfinity,
            f64::NEG_INFINITY,
        ),
    ] {
        for width in [0, 1] {
            let mut b = ModelBuilder::default();
            let (id, inputs, out) = b.block_real(make(class, &[("nin", Value::Integer(width))]));
            let schedule = compile(&b.model, &b.blocks).unwrap();
            let mut state = allocate_state(&b.model, &b.blocks).unwrap();
            let mut clock = Clock::default();
            let cell = Cell::new(None);
            let seeded = seed_state(
                &b.model,
                &b.blocks,
                &state.slots,
                &mut state.words,
                &mut state.values,
                Probe::recording(&cell),
            );
            if width == 0 {
                assert_eq!(seeded, Err(expected(id, Pass::Seed, Site::Output(0), kind)));
                assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(identity)));
                let frame = clock.frame(0.0);
                assert_eq!(
                    observed_tick(&b, &schedule, &mut state.clone(), frame),
                    Err(expected(id, Pass::Emit, Site::Output(0), kind))
                );
            } else {
                seeded.unwrap();
                state.values[inputs[0].0 as usize] = Value::Real(-7.0);
                observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
                assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(-7.0)));
            }
        }
    }
}

#[test]
fn sample_trigger_checks_the_clock_boundary_used_for_its_boolean_decision() {
    let period = f64::MAX;
    let shift = period / 8.0;
    let mut b = ModelBuilder::default();
    let (id, _, out) = b.block_real(make(
        "CDL.Logical.Sources.SampleTrigger",
        &[
            ("period", Value::Real(period)),
            ("shift", Value::Real(shift)),
        ],
    ));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    // Exactly on the grid, no neighboring boundary is consulted.
    observed_tick(&b, &schedule, &mut state, clock.frame(shift)).unwrap();
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Boolean(true)));
    let later = period / 4.0;
    let frame = clock.frame(later);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(
            id,
            Pass::Emit,
            Site::Expression(Expression::SampleBoundary),
            NonFinite::PositiveInfinity
        ))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Boolean(false)));
}

#[test]
fn moving_average_names_an_overflowed_interval_where_the_interpolation_reads_it() {
    let mut b = ModelBuilder::default();
    let (id, inputs, out) = b.block_real(make(
        "CDL.Reals.MovingAverage",
        &[("delta", Value::Real(1.0))],
    ));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    for value in [4.0, f64::MAX] {
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        // Held for 2 s, against a window of 1 s: its start lies inside the interval.
        state.values[inputs[0].0 as usize] = Value::Real(value);
        observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
        let frame = clock.frame(2.0);
        let mut attempt = state.clone();
        let result = observed_tick(&b, &schedule, &mut attempt, frame);
        tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
        if value == f64::MAX {
            assert_eq!(
                result,
                Err(expected(
                    id,
                    Pass::Emit,
                    Site::Expression(Expression::CheckpointDifference),
                    NonFinite::PositiveInfinity
                ))
            );
            assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::NAN)));
        } else {
            result.unwrap();
            assert_eq!(attempt.words, state.words);
            assert!(attempt.values[out[0].0 as usize].bit_eq(&Value::Real(value)));
        }
    }
}

#[test]
fn solar_event_checks_the_calendar_sum_before_comparing_rise_and_set() {
    for zone in [0.0, f64::MAX] {
        let mut b = ModelBuilder::default();
        let (id, _, out) = b.block_real(make(
            "CDL.Utilities.SunRiseSet",
            &[
                ("lat", Value::Real(0.0)),
                ("lon", Value::Real(0.0)),
                ("timZon", Value::Real(zone)),
            ],
        ));
        let schedule = compile(&b.model, &b.blocks).unwrap();
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        let t = f64::MAX / 8.0;
        let frame = clock.frame(t);
        let mut attempt = state.clone();
        let result = observed_tick(&b, &schedule, &mut attempt, frame);
        tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
        if zone == 0.0 {
            result.unwrap();
            assert_eq!(attempt.words, state.words);
            assert!(matches!(attempt.values[out[0].0 as usize], Value::Real(x) if x.is_finite()));
        } else {
            assert_eq!(
                result,
                Err(expected(
                    id,
                    Pass::Emit,
                    Site::Expression(Expression::SolarEventTime),
                    NonFinite::PositiveInfinity
                ))
            );
            assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::INFINITY)));
        }
    }
}

#[test]
fn triggered_mean_checks_only_the_sum_of_an_active_sample() {
    let mut b = ModelBuilder::default();
    let (id, input, out) = b.block_real(make(
        "CDL.Discrete.TriggeredMovingMean",
        &[("n", Value::Integer(2))],
    ));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[input[0].0 as usize] = Value::Real(f64::MAX);
    observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
    observed_tick(&b, &schedule, &mut state, clock.frame(1.0)).unwrap();
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::MAX)));
    state.values[input[1].0 as usize] = Value::Boolean(true);
    let frame = clock.frame(2.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(
            id,
            Pass::Emit,
            Site::Expression(Expression::SampleSum),
            NonFinite::PositiveInfinity
        ))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(f64::INFINITY)));
}

#[test]
fn stage_checks_an_overflowed_deadline_when_it_can_affect_the_emitted_stage() {
    let t = f64::MAX / 4.0;
    for hold in [1.0, f64::MAX] {
        let mut b = ModelBuilder::default();
        let (id, input, out) = b.block_real(make(
            "CDL.Integers.Stage",
            &[("holdDuration", Value::Real(hold))],
        ));
        let schedule = compile(&b.model, &b.blocks).unwrap();
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        let mut clock = Clock::default();
        // The initial integer output is fixed. Its continuation is the first live fault.
        let first = clock.frame(t);
        let update_fault = (hold == f64::MAX).then(|| {
            expected(
                id,
                Pass::Update,
                Site::State(1),
                NonFinite::PositiveInfinity,
            )
        });
        assert_eq!(
            observed_tick(&b, &schedule, &mut state.clone(), first).err(),
            update_fault
        );
        // Continue the reference state to exercise the later emit-side decision.
        tick_once(&b.model, &schedule, &b.blocks, &mut state, first);
        state.values[input[0].0 as usize] = Value::Real(1.0);
        let second = clock.frame(t);
        let mut attempt = state.clone();
        let result = observed_tick(&b, &schedule, &mut attempt, second);
        tick_once(&b.model, &schedule, &b.blocks, &mut state, second);
        if hold == 1.0 {
            result.unwrap();
            assert_eq!(attempt.words, state.words);
            assert!(attempt.values[out[0].0 as usize].bit_eq(&Value::Integer(1)));
        } else {
            assert_eq!(
                result,
                Err(expected(
                    id,
                    Pass::Emit,
                    Site::Expression(Expression::StageDeadline),
                    NonFinite::PositiveInfinity
                ))
            );
            assert!(state.values[out[0].0 as usize].bit_eq(&Value::Integer(0)));
        }
    }
}

#[test]
fn triggered_max_checks_a_nan_sample_only_on_the_rising_edge() {
    let mut b = ModelBuilder::default();
    let (id, input, out) = b.block_real(make("CDL.Discrete.TriggeredMax", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[input[0].0 as usize] = Value::Real(3.0);
    observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
    state.values[input[0].0 as usize] = Value::Real(f64::NAN);
    observed_tick(&b, &schedule, &mut state, clock.frame(1.0)).unwrap();
    state.values[input[1].0 as usize] = Value::Boolean(true);
    let frame = clock.frame(2.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(id, Pass::Emit, Site::Input(0), NonFinite::Nan))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(3.0)));
}

#[test]
fn a_stateful_emission_is_checked_before_storing_the_held_value() {
    let mut b = ModelBuilder::default();
    let (id, input, out) = b.block_real(make(
        "CDL.Discrete.UnitDelay",
        &[("samplePeriod", Value::Real(1.0))],
    ));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[input[0].0 as usize] = Value::Real(f64::NEG_INFINITY);
    tick_once(&b.model, &schedule, &b.blocks, &mut state, clock.frame(0.0));
    state.values[input[0].0 as usize] = Value::Real(1.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state, clock.frame(1.0)),
        Err(expected(
            id,
            Pass::Emit,
            Site::Output(0),
            NonFinite::NegativeInfinity
        ))
    );
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(0.0)));
}

#[test]
fn finite_proportional_clipping_is_clean_but_an_overflow_clipped_to_the_same_limit_faults() {
    let mut b = ModelBuilder::default();
    let (id, inputs, out) = b.block_real(make(
        "CDL.Reals.PID",
        &[
            (
                "controllerType",
                Value::Enum {
                    class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                    ordinal: 1,
                },
            ),
            ("k", Value::Real(2.0)),
        ],
    ));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    for (setpoint, result) in [
        (3.0, Ok(())),
        (
            f64::MAX,
            Err(expected(
                id,
                Pass::Emit,
                Site::Expression(Expression::ProportionalTerm),
                NonFinite::PositiveInfinity,
            )),
        ),
    ] {
        state.values[inputs[0].0 as usize] = Value::Real(setpoint);
        let frame = clock.frame(0.0);
        assert_eq!(
            observed_tick(&b, &schedule, &mut state.clone(), frame),
            result
        );
        tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
        assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(1.0)));
    }
}

#[test]
fn a_nan_derivative_time_constant_faults_but_a_finite_floor_is_clean() {
    let mut b = ModelBuilder::default();
    let (id, inputs, out) = b.block_real(make("CDL.Reals.Derivative", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    state.values[inputs[1].0 as usize] = Value::Real(-1.0);
    observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
    state.values[inputs[1].0 as usize] = Value::Real(f64::NAN);
    let frame = clock.frame(1.0);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state.clone(), frame),
        Err(expected(id, Pass::Emit, Site::Input(1), NonFinite::Nan))
    );
    tick_once(&b.model, &schedule, &b.blocks, &mut state, frame);
    assert!(state.values[out[0].0 as usize].bit_eq(&Value::Real(0.0)));
}

/// The exact slew step is finite wherever the continuous response is, which for finite inputs is
/// everywhere: also where the distance to the input, the travel or the limit itself overflows.
#[test]
fn a_slew_limit_accepts_every_finite_input_and_rate() {
    const MAX: f64 = f64::MAX;
    for class in ["CDL.Reals.LimitSlewRate", "CDL.Reals.Ramp"] {
        for (rising, falling, first, then, after_2_s) in [
            (1.0, -1.0, 0.0, 8.0, 2.0),
            (1.0, -1.0, 0.0, MAX, 2.0),
            (1.0, -1.0, MAX, -MAX, MAX),
            // `rate * h` overflows, and `rate * Td` is all of the distance or half of it.
            (MAX, -1.0, 1.0, 1.0, 1.0),
            (1.0, -MAX, 1.0, 1.0, 1.0),
            (MAX / 4.0, -1.0, -MAX, MAX, -MAX / 2.0),
        ] {
            let mut b = ModelBuilder::default();
            let (_, inputs, out) = b.block_real(make(
                class,
                &[
                    ("Td", Value::Real(1.0)),
                    ("raisingSlewRate", Value::Real(rising)),
                    ("fallingSlewRate", Value::Real(falling)),
                ],
            ));
            let schedule = compile(&b.model, &b.blocks).unwrap();
            let mut state = allocate_state(&b.model, &b.blocks).unwrap();
            let mut clock = Clock::default();
            if let Some(active) = inputs.get(1) {
                state.values[active.0 as usize] = Value::Boolean(true);
            }
            for (t, u) in [(0.0, first), (0.0, then), (2.0, then), (1e300, then)] {
                state.values[inputs[0].0 as usize] = Value::Real(u);
                let mut reference = state.clone();
                let frame = clock.frame(t);
                assert_eq!(
                    observed_tick(&b, &schedule, &mut state, frame),
                    Ok(()),
                    "{class} from {first:e} to {then:e} at {t:e}"
                );
                tick_once(&b.model, &schedule, &b.blocks, &mut reference, frame);
                assert_eq!(state.words, reference.words);
                let Value::Real(now) = state.values[out[0].0 as usize] else {
                    panic!("{class} emits a Real");
                };
                assert!(now.is_finite(), "{class}: {now:e} at {t:e}");
                if t == 2.0 {
                    assert_eq!(now.to_bits(), after_2_s.to_bits(), "{class} to {then:e}");
                }
            }
        }
    }
}
