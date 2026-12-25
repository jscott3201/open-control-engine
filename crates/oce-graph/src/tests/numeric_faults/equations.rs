//! Pair a finite control with an extreme at the same emission or state-update equation.

use super::*;
use NonFinite::{NegativeInfinity, PositiveInfinity};
use Value::{Boolean, Integer, Real};
use oce_blocks::numeric::Expression;

/// A stopped emission may not have stored its outputs. Use the reference ports to
/// pin the masked result in that case; an update fault returns the recorded ports.
fn trace(
    class: &str,
    params: &[(&str, Value)],
    frames: &[(f64, &[Value])],
    last_fault: Option<(Site, NonFinite)>,
) -> Vec<Value> {
    trace_in_pass(class, params, frames, Pass::Emit, last_fault)
}

/// Whether a fault of `pass` leaves every output of the frame stored.
fn after_the_emit(pass: Pass) -> bool {
    matches!(pass, Pass::Update | Pass::Commit)
}

pub(super) fn trace_in_pass(
    class: &str,
    params: &[(&str, Value)],
    frames: &[(f64, &[Value])],
    pass: Pass,
    last_fault: Option<(Site, NonFinite)>,
) -> Vec<Value> {
    trace_with_probe(class, params, frames, pass, last_fault, None)
}

pub(super) fn trace_with_probe(
    class: &str,
    params: &[(&str, Value)],
    frames: &[(f64, &[Value])],
    pass: Pass,
    last_fault: Option<(Site, NonFinite)>,
    inject: Option<Site>,
) -> Vec<Value> {
    let mut b = ModelBuilder::default();
    let (id, inputs, outputs) = b.block_real(make(class, params));
    b.model.blocks[id.0 as usize].params = param_table(params);
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut reference = state.clone();
    // The frames run in order from the seeded state, on the driver's clock: the classes that
    // keep time read their step and initial flag from it.
    let mut clock = Clock::default();
    for (index, &(time, values)) in frames.iter().enumerate() {
        let frame = clock.frame(time);
        assert_eq!(values.len(), inputs.len(), "{class}");
        for (port, value) in inputs.iter().zip(values) {
            state.values[port.0 as usize] = value.clone();
            reference.values[port.0 as usize] = value.clone();
        }
        let fault = last_fault.filter(|_| index + 1 == frames.len());
        let cell = Cell::new(None);
        let mut probe = Probe::recording(&cell);
        // Some state writes copy a value already checked during emit. At those
        // sites the fault fixture changes only the classification at the write.
        if let Some(site) = inject.filter(|_| index + 1 == frames.len()) {
            probe = probe.with_nan_at_site(site);
        }
        let result = tick_with_recorder(&b, &schedule, &mut state, frame, probe);
        assert_eq!(
            result.err(),
            fault.map(|(site, kind)| expected(id, pass, site, kind)),
            "{class} frame {index}"
        );
        tick_once(&b.model, &schedule, &b.blocks, &mut reference, frame);
        if fault.is_none() {
            assert_eq!(state.words, reference.words, "{class} frame {index} state");
        }
        if fault.is_none() || after_the_emit(pass) {
            for port in &outputs {
                assert!(
                    state.values[port.0 as usize].bit_eq(&reference.values[port.0 as usize]),
                    "{class} frame {index}"
                );
            }
        }
    }
    let emitted = if after_the_emit(pass) {
        &state
    } else {
        &reference
    };
    outputs
        .iter()
        .map(|port| emitted.values[port.0 as usize].clone())
        .collect()
}

#[test]
fn arithmetic_intermediates_are_named_before_rounding_reduction_and_clipping() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        for (class, params, values, expression) in [
            (
                "CDL.Reals.Round",
                vec![("n", Integer(1))],
                vec![Real(x)],
                Expression::ScaledInput,
            ),
            (
                "CDL.Reals.Modulo",
                vec![],
                vec![Real(x), Real(0.5)],
                Expression::Quotient,
            ),
            (
                "CDL.Reals.Line",
                vec![],
                vec![Real(0.0), Real(-x), Real(2.0), Real(x), Real(1.0)],
                Expression::Rise,
            ),
            (
                "CDL.Reals.Line",
                vec![],
                vec![Real(-x), Real(0.0), Real(x), Real(1.0), Real(1.0)],
                Expression::Run,
            ),
            (
                "CDL.Reals.Line",
                vec![],
                vec![Real(0.0), Real(0.0), Real(0.5), Real(x), Real(0.25)],
                Expression::Slope,
            ),
            (
                "CDL.Reals.Derivative",
                vec![("y_start", Real(x))],
                vec![Real(1.0), Real(2.0), Real(0.0)],
                Expression::DerivativeSeedProduct,
            ),
            (
                "CDL.Reals.Derivative",
                vec![("y_start", Real(x))],
                vec![Real(0.5), Real(1.0), Real(0.0)],
                Expression::DerivativeSeedOffset,
            ),
            (
                "CDL.Reals.PID",
                vec![],
                vec![Real(x), Real(-x)],
                Expression::SetpointMinusMeasurement,
            ),
            (
                "CDL.Reals.PID",
                vec![("r", Real(0.5))],
                vec![Real(x), Real(0.0)],
                Expression::NormalizedError,
            ),
            (
                "CDL.Reals.PID",
                vec![("xi_start", Real(x))],
                vec![Real(x), Real(0.0)],
                Expression::UnlimitedOutput,
            ),
            (
                "CDL.Psychrometrics.DewPoint_TDryBulPhi",
                vec![],
                vec![Real(300.0), Real(x)],
                Expression::VaporPressure,
            ),
            (
                "CDL.Psychrometrics.WetBulb_TDryBulPhi",
                vec![],
                vec![Real(300.0), Real(x)],
                Expression::PercentHumidity,
            ),
        ] {
            trace(
                class,
                &params,
                &[(0.0, &values)],
                extreme.then_some((Site::Expression(expression), PositiveInfinity)),
            );
        }
    }
}

#[test]
fn source_clocks_name_the_operation_before_a_guard_or_conversion() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        for (class, params, t, expression) in [
            (
                "CDL.Reals.Sources.Ramp",
                vec![("height", Real(x)), ("duration", Real(3.0))],
                2.0,
                Expression::RampProduct,
            ),
            (
                "CDL.Reals.Sources.Sin",
                vec![("freqHz", Real(x))],
                1.0,
                Expression::AngularFrequency,
            ),
            (
                "CDL.Reals.Sources.Sin",
                vec![("freqHz", Real(2.0))],
                x / 4.0,
                Expression::PhaseAdvance,
            ),
            (
                "CDL.Reals.Sources.CalendarTime",
                vec![("offset", Real(x))],
                x / 4.0,
                Expression::OffsetTime,
            ),
        ] {
            trace(
                class,
                &params,
                &[(t, &[])],
                extreme.then_some((Site::Expression(expression), PositiveInfinity)),
            );
        }
        for class in [
            "CDL.Integers.Sources.TimeTable",
            "CDL.Logical.Sources.TimeTable",
        ] {
            trace(
                class,
                &[
                    ("table_1_1", Real(0.0)),
                    ("table_1_2", Real(1.0)),
                    ("table_2_1", Real(x)),
                    ("table_2_2", Real(0.0)),
                    ("timeScale", Real(2.0)),
                ],
                &[(0.0, &[])],
                extreme.then_some((
                    Site::Expression(Expression::ScaledTableTime),
                    PositiveInfinity,
                )),
            );
        }
        for class in [
            "CDL.Reals.Sources.Pulse",
            "CDL.Logical.Sources.Pulse",
            "CDL.Integers.Sources.Pulse",
        ] {
            trace(
                class,
                &[("period", Real(0.25)), ("shift", Real(x))],
                &[(0.0, &[])],
                extreme.then_some((
                    Site::Expression(Expression::ShiftInPeriods),
                    PositiveInfinity,
                )),
            );
            trace(
                class,
                &[("period", Real(x)), ("shift", Real(x / 2.0))],
                &[(0.0, &[])],
                extreme.then_some((Site::Expression(Expression::ScaledPhase), PositiveInfinity)),
            );
        }
    }
}

#[test]
fn timetable_guards_observe_the_segment_and_periodic_elapsed_time() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        for (hi, extrapolation, t, site) in [
            (x, 1, 0.0, Expression::SegmentDuration),
            (-x / 2.0, 3, x / 4.0, Expression::TableElapsedTime),
        ] {
            trace(
                "CDL.Reals.Sources.TimeTable",
                &[
                    ("table_1_1", Real(-x)),
                    ("table_1_2", Real(0.0)),
                    ("table_2_1", Real(hi)),
                    ("table_2_2", Real(1.0)),
                    (
                        "extrapolation",
                        Value::Enum {
                            class: oce_model::EnumClassId::EXTRAPOLATION,
                            ordinal: extrapolation,
                        },
                    ),
                ],
                &[(t, &[])],
                extreme.then_some((Site::Expression(site), PositiveInfinity)),
            );
        }
    }
}

#[test]
fn clipped_falling_steps_and_window_decisions_preserve_the_first_fault() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        trace(
            "CDL.Reals.LimitSlewRate",
            &[("fallingSlewRate", Real(-x)), ("Td", Real(1.0))],
            &[(0.0, &[Real(1.0)]), (2.0, &[Real(1.0)])],
            extreme.then_some((Site::Expression(Expression::FallingStep), NegativeInfinity)),
        );
        trace(
            "CDL.Reals.MovingAverage",
            &[("delta", Real(1e-5))],
            &[(-x / 4.0, &[Real(0.0)]), (x / 4.0, &[Real(0.0)])],
            extreme.then_some((
                Site::Expression(Expression::ElapsedWindows),
                PositiveInfinity,
            )),
        );
    }
}

#[test]
fn active_ramp_end_and_wet_bulb_argument_are_observed_before_masking() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        trace(
            "CDL.Reals.Sources.Ramp",
            &[("duration", Real(x)), ("startTime", Real(x / 4.0))],
            &[(x / 4.0, &[])],
            extreme.then_some((Site::Expression(Expression::EndTime), PositiveInfinity)),
        );
        // Each term is finite, including the earlier dry-bulb product (~0.94 MAX).
        trace(
            "CDL.Psychrometrics.WetBulb_TDryBulPhi",
            &[],
            &[(0.0, &[Real(273.15 + 0.6 * x), Real(0.6 * x / 100.0)])],
            extreme.then_some((
                Site::Expression(Expression::TemperaturePlusHumidity),
                PositiveInfinity,
            )),
        );
    }
}

#[test]
fn variable_pulse_observes_the_guarded_period_index_and_width_change() {
    let class = "CDL.Logical.VariablePulse";
    for (x, extreme) in [(1.0, false), (f64::MAX, true)] {
        let period = trace(
            class,
            &[("minTruFalHol", Real(x))],
            &[(0.0, &[Real(1.0)])],
            extreme.then_some((
                Site::Expression(Expression::MinimumCyclePeriod),
                PositiveInfinity,
            )),
        );
        assert!(period[0].bit_eq(&Boolean(!extreme)));
        let index = trace(
            class,
            &[("period", Real(0.01)), ("minTruFalHol", Real(0.001))],
            &[(0.0, &[Real(1.0)]), (x / 4.0, &[Real(1.0)])],
            extreme.then_some((Site::Expression(Expression::CycleIndex), PositiveInfinity)),
        );
        assert!(index[0].bit_eq(&Boolean(!extreme)));
        let width = trace(
            class,
            &[],
            &[(0.0, &[Real(-x)]), (2.0, &[Real(x)])],
            extreme.then_some((Site::Expression(Expression::DutyChange), NegativeInfinity)),
        );
        assert!(width[0].bit_eq(&Boolean(true)));
    }
}

#[test]
fn elapsed_time_and_sample_arithmetic_follow_the_active_path() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        trace(
            "CDL.Logical.Proof",
            &[("debounce", Real(x)), ("feedbackDelay", Real(x))],
            &[
                (0.0, &[Boolean(false), Boolean(false)]),
                (1.0, &[Boolean(true), Boolean(true)]),
            ],
            extreme.then_some((
                Site::Expression(Expression::DelayThreshold),
                PositiveInfinity,
            )),
        );
        trace_in_pass(
            "CDL.Discrete.FirstOrderHold",
            &[("samplePeriod", Real(1.0))],
            &[(0.0, &[Real(-x)]), (1.0, &[Real(x)])],
            Pass::Update,
            extreme.then_some((
                Site::Expression(Expression::SampleDifference),
                PositiveInfinity,
            )),
        );
        for (class, active) in [("CDL.Reals.LimitSlewRate", false), ("CDL.Reals.Ramp", true)] {
            let mut inputs = vec![Real(1.0)];
            if active {
                inputs.push(Boolean(true));
            }
            trace(
                class,
                &[
                    ("raisingSlewRate", Real(x)),
                    ("fallingSlewRate", Real(-1.0)),
                    ("Td", Real(1.0)),
                ],
                &[(0.0, &inputs), (2.0, &inputs)],
                extreme.then_some((Site::Expression(Expression::RisingStep), PositiveInfinity)),
            );
        }
        trace(
            "CDL.Reals.MovingAverage",
            &[("delta", Real(1.0))],
            // The held `x` integrates to `x` at 1 s and overflows at 2 s. The advance raises no
            // fault, so the emission names it where it takes the window's integral.
            &[(0.0, &[Real(x)]), (1.0, &[Real(x)]), (2.0, &[Real(x)])],
            extreme.then_some((
                Site::Expression(Expression::WindowIntegral),
                PositiveInfinity,
            )),
        );
    }
}

#[test]
fn pulse_lattice_tolerance_is_checked_for_fractional_duty_at_a_large_epoch() {
    for (t, extreme) in [(1.0, false), (f64::MAX / 4.0, true)] {
        trace(
            "CDL.Logical.VariablePulse",
            &[("period", Real(1e-30)), ("minTruFalHol", Real(1e-37))],
            &[(t, &[Real(0.5)])],
            extreme.then_some((
                Site::Expression(Expression::ClockTolerance),
                PositiveInfinity,
            )),
        );
    }
}

#[test]
fn sample_index_is_checked_in_the_pass_that_uses_the_lattice() {
    // Exercise the evaluator directly: the host also has an independent sample-clock preflight.
    for (class, pass) in [
        ("CDL.Discrete.Sampler", Pass::Emit),
        ("CDL.Discrete.UnitDelay", Pass::Emit),
        ("CDL.Discrete.FirstOrderHold", Pass::Emit),
        ("CDL.Discrete.ZeroOrderHold", Pass::Update),
    ] {
        for (time, extreme) in [(0.125, false), (f64::MAX / 4.0, true)] {
            trace_in_pass(
                class,
                &[("samplePeriod", Real(0.125))],
                &[(0.0, &[Real(1.0)]), (time, &[Real(2.0)])],
                pass,
                extreme.then_some((Site::Expression(Expression::SampleIndex), PositiveInfinity)),
            );
        }
    }
}

#[test]
fn finite_sample_difference_can_overflow_the_saved_slope() {
    for (sample, extreme) in [(1.0, false), (f64::MAX, true)] {
        trace_in_pass(
            "CDL.Discrete.FirstOrderHold",
            &[("samplePeriod", Real(0.5))],
            &[(0.0, &[Real(0.0)]), (0.5, &[Real(sample)])],
            Pass::Update,
            extreme.then_some((Site::Expression(Expression::Slope), PositiveInfinity)),
        );
    }
}

#[test]
fn sample_origin_is_checked_before_rounding_and_integer_conversion() {
    for (t, period, fault) in [
        (1.0, 0.125, None),
        (f64::MAX / 4.0, 0.125, Some(Expression::SampleIndex)),
        (f64::MAX / 4.0, 1.0, Some(Expression::ScaledPhase)),
    ] {
        trace_in_pass(
            "CDL.Discrete.UnitDelay",
            &[("samplePeriod", Real(period))],
            &[(t, &[Real(1.0)])],
            Pass::Update,
            fault.map(|site| (Site::Expression(site), PositiveInfinity)),
        );
    }
}

#[test]
fn delayed_window_time_is_checked_before_selecting_the_first_checkpoint() {
    for (x, extreme) in [(2.0, false), (f64::MAX, true)] {
        trace(
            "CDL.Reals.MovingAverage",
            &[("delta", Real(x))],
            &[(-x / 4.0, &[Real(0.0)]), (-x / 8.0, &[Real(0.0)])],
            extreme.then_some((Site::Expression(Expression::DelayedTime), NegativeInfinity)),
        );
    }
}

#[test]
fn active_stateful_input_ports_are_named_before_any_masking() {
    for (x, fault) in [
        (f64::from_bits(1), None),
        (
            f64::from_bits(0xfff8_0000_0000_0000),
            Some((Site::Input(0), NonFinite::Nan)),
        ),
        (
            f64::from_bits(0x7ff0_0000_0000_0001),
            Some((Site::Input(0), NonFinite::Nan)),
        ),
        (
            f64::from_bits(0x7ff8_0000_0000_1234),
            Some((Site::Input(0), NonFinite::Nan)),
        ),
    ] {
        for (class, ports) in [
            ("CDL.Reals.Ramp", vec![Real(x), Boolean(true)]),
            ("CDL.Reals.LimitSlewRate", vec![Real(x)]),
            ("CDL.Logical.VariablePulse", vec![Real(x)]),
            ("CDL.Reals.Hysteresis", vec![Real(x)]),
        ] {
            trace(class, &[], &[(0.0, &ports)], fault);
        }
    }
}

#[test]
fn comparator_latches_and_pid_reset_and_derivative_name_the_active_terms() {
    for (x, extreme) in [(1.0, false), (f64::MAX, true)] {
        for (class, threshold, site, kind) in [
            (
                "CDL.Reals.Greater",
                -x,
                Expression::LowerHysteresisThreshold,
                NegativeInfinity,
            ),
            (
                "CDL.Reals.Less",
                x,
                Expression::UpperHysteresisThreshold,
                PositiveInfinity,
            ),
        ] {
            trace(
                class,
                &[("h", Real(x)), ("pre_y_start", Boolean(true))],
                &[(0.0, &[Real(0.0), Real(threshold)])],
                extreme.then_some((Site::Expression(site), kind)),
            );
        }
        trace(
            "CDL.Reals.PIDWithReset",
            &[("y_reset", Real(x))],
            &[
                (0.0, &[Real(0.0), Real(0.0), Boolean(false)]),
                (1.0, &[Real(-x), Real(0.0), Boolean(true)]),
            ],
            extreme.then_some((
                Site::Expression(Expression::ResetIntegralTerm),
                PositiveInfinity,
            )),
        );
        let pd = Value::Enum {
            class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
            ordinal: 3,
        };
        trace(
            "CDL.Reals.PID",
            &[("controllerType", pd), ("Td", Real(1.0)), ("Nd", Real(2.0))],
            &[(0.0, &[Real(0.0), Real(0.0)]), (1.0, &[Real(x), Real(0.0)])],
            extreme.then_some((
                Site::Expression(Expression::DerivativeTerm),
                PositiveInfinity,
            )),
        );
    }
}
