//! State writes whose non-finite operands would otherwise stop the frame during emission.

use super::equations::{trace_in_pass, trace_with_probe};
use super::*;
use Value::{Boolean, Integer, Real};
use oce_blocks::Ctx;

/// The pass that observes `class`'s Real state writes. A class that holds an input over the
/// interval (issues #1212 and #1213) has written its last word only at the commit, and observes
/// them all there.
fn write_pass(class: &str) -> Pass {
    match class {
        "CDL.Reals.IntegratorWithReset"
        | "CDL.Reals.MovingAverage"
        | "CDL.Reals.Derivative"
        | "CDL.Reals.LimitSlewRate"
        | "CDL.Reals.Ramp"
        | "CDL.Logical.TimerAccumulating" => Pass::Commit,
        _ => Pass::Update,
    }
}

/// Poison just the observation at each selected write, then run the same frames with
/// finite observations and compare their outputs and words with reference execution.
fn writes(
    class: &str,
    params: &[(&str, Value)],
    frames: &[(f64, &[Value])],
    offsets: &[usize],
    emit_only: Option<Site>,
) {
    let pass = write_pass(class);
    trace_in_pass(class, params, frames, pass, None);
    for &offset in offsets {
        let site = Site::State(offset);
        trace_with_probe(
            class,
            params,
            frames,
            pass,
            Some((site, NonFinite::Nan)),
            Some(site),
        );
    }
    if let Some(site) = emit_only {
        assert_emit_only(class, params, frames, site);
    }
}

/// Replay the final firing with the same finite inputs and prior state. The selected
/// shared expression must be observed during emit and invisible in the passes after it.
fn assert_emit_only(class: &str, params: &[(&str, Value)], frames: &[(f64, &[Value])], site: Site) {
    let block = make(class, params);
    let mut words = vec![0; block.state_len()];
    block.init_state(&mut words, &param_table(params));
    let (&(time, values), previous) = frames.split_last().unwrap();
    let mut clock = Clock::default();
    let on_clock = |frame: ClockFrame| {
        Ctx::new(frame.t, &NoopDiagnostics)
            .with_initial(frame.initial)
            .with_step(frame.step)
    };
    // The evaluator's order, without the emission: it writes no state.
    let advances = |frame: &ClockFrame| !frame.initial && frame.step != 0.0;
    for &(t, inputs) in previous {
        let frame = clock.frame(t);
        let advance = advances(&frame);
        let ctx = on_clock(frame);
        if advance {
            block.advance_state(&ctx, &mut words);
        }
        block.update_state(&ctx, inputs, &mut words);
        block.commit_state(&ctx, inputs, &mut words);
    }
    let cell = Cell::new(None);
    let frame = clock.frame(time);
    let advance = advances(&frame);
    let ctx = on_clock(frame).with_numeric(Probe::recording(&cell).with_nan_at_site(site));
    if advance {
        block.advance_state(&ctx, &mut words);
        assert_eq!(cell.get(), None, "{class} raised {site:?} in the advance");
    }
    block.emit_from_state(&ctx, values, &words, &mut |_, _| {});
    assert_eq!(
        cell.take(),
        Some(Fault::new(site, NonFinite::Nan)),
        "{class} emit"
    );
    block.update_state(&ctx, values, &mut words);
    block.commit_state(&ctx, values, &mut words);
    assert_eq!(cell.get(), None, "{class} repeated {site:?} after the emit");
}

type Cases<'a> =
    dyn FnMut(&'static str, &[(&str, Value)], &[(f64, &[Value])], &[usize], Option<Site>) + 'a;

#[test]
fn scheduled_write_cases_cover_every_registered_class_with_real_state() {
    use std::collections::BTreeSet;
    let mut covered = BTreeSet::new();
    let mut check = |class: &'static str,
                     params: &[(&str, Value)],
                     frames: &[(f64, &[Value])],
                     offsets: &[usize],
                     site: Option<Site>| {
        // Each case names a state write or, for a frame that writes no Real word, the
        // expression only its emission observes.
        assert!(!offsets.is_empty() || site.is_some(), "{class}");
        writes(class, params, frames, offsets, site);
        covered.insert(class);
    };
    triggered_writes(&mut check);
    periodic_writes(&mut check);
    logical_timer_writes(&mut check);
    filter_accumulator_and_solar_writes(&mut check);
    controller_writes(&mut check);
    assert_eq!(covered.len(), 23);
    #[cfg(feature = "std")]
    {
        let real_state: BTreeSet<_> = oce_blocks::catalog()
            .iter()
            .filter(|entry| {
                entry.stateful
                    && !matches!(
                        entry.class_path,
                        "CDL.Integers.Change"
                            | "CDL.Integers.OnCounter"
                            | "CDL.Logical.Change"
                            | "CDL.Logical.Edge"
                            | "CDL.Logical.FallingEdge"
                            | "CDL.Logical.Latch"
                            | "CDL.Logical.Pre"
                            | "CDL.Logical.Sources.SampleTrigger"
                            | "CDL.Logical.Toggle"
                            | "CDL.Reals.Greater"
                            | "CDL.Reals.GreaterThreshold"
                            | "CDL.Reals.Hysteresis"
                            | "CDL.Reals.Less"
                            | "CDL.Reals.LessThreshold"
                    )
            })
            .map(|entry| entry.class_path)
            .collect();
        assert_eq!(covered, real_state);
    }
}

fn triggered_writes(writes: &mut Cases<'_>) {
    let frames: &[(f64, &[Value])] = &[
        (0.0, &[Real(1.0), Boolean(false)]),
        (1.0, &[Real(2.0), Boolean(true)]),
    ];
    writes("CDL.Discrete.TriggeredSampler", &[], frames, &[0], None);
    writes(
        "CDL.Discrete.TriggeredMax",
        &[],
        frames,
        &[0],
        Some(Site::Expression(Expression::PreviousMaximum)),
    );
    let mean = "CDL.Discrete.TriggeredMovingMean";
    let params = &[("n", Integer(2))];
    for (count, cell) in [(1, 4), (2, 5)] {
        writes(
            mean,
            params,
            &frames[..count],
            &[0, cell],
            Some(Site::Expression(Expression::SampleSum)),
        );
    }
}

fn periodic_writes(writes: &mut Cases<'_>) {
    let frames: &[(f64, &[Value])] = &[(0.0, &[Real(1.0)]), (1.0, &[Real(2.0)])];
    for (class, seed, sample, emit_due) in [
        ("CDL.Discrete.Sampler", &[0, 1][..], &[0][..], true),
        ("CDL.Discrete.ZeroOrderHold", &[0, 1], &[0], false),
        ("CDL.Discrete.UnitDelay", &[1, 2], &[0, 1], true),
        (
            "CDL.Discrete.FirstOrderHold",
            &[1, 3, 4, 5],
            &[3, 4, 5, 6],
            true,
        ),
    ] {
        let params = &[("samplePeriod", Real(1.0))];
        writes(class, params, &frames[..1], seed, None);
        writes(
            class,
            params,
            frames,
            sample,
            emit_due.then_some(Site::Expression(Expression::SampleIndex)),
        );
    }
}

fn logical_timer_writes(writes: &mut Cases<'_>) {
    let on: &[Value] = &[Boolean(true)];
    let off: &[Value] = &[Boolean(false)];
    let enabled: &[Value] = &[Boolean(true), Boolean(false)];
    let idle: &[Value] = &[Boolean(false), Boolean(false)];
    let timer = "CDL.Logical.Timer";
    let threshold = &[("t", Real(4.0))];
    writes(timer, threshold, &[(0.0, on)], &[0], None);
    // A later frame of a running timer writes no Real word: the entry time stands, and no
    // previous time is stored (issue #1164).
    writes(
        timer,
        threshold,
        &[(0.0, on), (1.0, on)],
        &[],
        Some(Site::Expression(Expression::DwellGap)),
    );
    writes(
        "CDL.Logical.TimerAccumulating",
        threshold,
        &[(0.0, enabled), (1.0, enabled)],
        &[0],
        Some(Site::Expression(Expression::DwellGap)),
    );
    writes(
        "CDL.Logical.TrueDelay",
        &[("delayTime", Real(4.0))],
        &[(0.0, off), (1.0, on), (2.0, on)],
        &[0],
        Some(Site::Expression(Expression::DelayElapsedTime)),
    );
    writes(
        "CDL.Logical.TrueFalseHold",
        &[("trueHoldDuration", Real(4.0))],
        &[(0.0, on), (1.0, off)],
        &[1],
        Some(Site::Expression(Expression::HoldTimer)),
    );
    writes(
        "CDL.Logical.TrueHoldWithReset",
        &[("duration", Real(4.0))],
        &[(0.0, enabled), (1.0, idle)],
        &[1],
        Some(Site::Expression(Expression::HoldTimer)),
    );
    let both: &[Value] = &[Boolean(true), Boolean(true)];
    let proof = "CDL.Logical.Proof";
    let params = &[("debounce", Real(4.0)), ("feedbackDelay", Real(5.0))];
    // The delay timers at 0, 3, 6 and 9, and the inner timer's entry time at 12.
    for (first, next, timers) in [(idle, both, [0, 6]), (both, idle, [3, 9])] {
        writes(
            proof,
            params,
            &[(0.0, first), (1.0, next)],
            &[timers[0], timers[1], 12],
            Some(Site::Expression(Expression::DelayThreshold)),
        );
    }
    writes(
        "CDL.Logical.VariablePulse",
        &[],
        &[(0.0, &[Real(0.5)])],
        &[0, 1, 3],
        Some(Site::Expression(Expression::DutyChange)),
    );
}

fn filter_accumulator_and_solar_writes(writes: &mut Cases<'_>) {
    let real: &[Value] = &[Real(2.0)];
    let enabled: &[Value] = &[Real(2.0), Boolean(true)];
    let frames: &[(f64, &[Value])] = &[(0.0, real), (1.0, real)];
    writes("CDL.Integers.Stage", &[], &frames[..1], &[1, 2, 3], None);
    writes(
        "CDL.Reals.IntegratorWithReset",
        &[],
        &[(0.0, &[Real(2.0), Real(1.0), Boolean(false)])],
        // The integral and the held `u`.
        &[0, 2],
        None,
    );
    writes(
        "CDL.Reals.Derivative",
        &[],
        &[(0.0, &[Real(1.0), Real(1.0), Real(0.0)])],
        // The filter state, the held `u` and the held time constant.
        &[0, 2, 3],
        Some(Site::Expression(Expression::DerivativeSeedProduct)),
    );
    // The output and the held `u`; the exact step evaluates no expression of its own.
    writes("CDL.Reals.LimitSlewRate", &[], frames, &[0, 1], None);
    // The internal value and the held `u`.
    writes(
        "CDL.Reals.Ramp",
        &[],
        &[(0.0, enabled), (1.0, enabled)],
        &[0, 2],
        None,
    );
    // The integral, the start time and the held `u`. A checkpoint copies the integral and the
    // frame time, so it has no observation of its own. The first frame evaluates no expression.
    for (n, offsets, site) in [
        (1, &[0, 1, 5][..], None),
        (2, &[0, 5][..], Some(Expression::WindowIntegral)),
    ] {
        writes(
            "CDL.Reals.MovingAverage",
            &[("delta", Real(1.0))],
            &frames[..n],
            offsets,
            site.map(Site::Expression),
        );
    }
    writes(
        "CDL.Utilities.SunRiseSet",
        &[],
        &[(0.0, &[])],
        &[0, 1, 2],
        Some(Site::Expression(Expression::SolarEventTime)),
    );
}

fn controller(ordinal: u32) -> Value {
    Value::Enum {
        class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
        ordinal,
    }
}

fn controller_writes(writes: &mut Cases<'_>) {
    for (class, inputs) in [
        ("CDL.Reals.PID", &[Real(2.0), Real(0.0)][..]),
        (
            "CDL.Reals.PIDWithReset",
            &[Real(2.0), Real(0.0), Boolean(false)],
        ),
    ] {
        writes(
            class,
            &[("controllerType", controller(4))],
            &[(0.0, inputs), (1.0, inputs)],
            &[0, 1],
            Some(Site::Expression(Expression::UnlimitedOutput)),
        );
    }
}

#[test]
fn clipped_controllers_emit_the_limit_before_an_update_equation_overflows() {
    for class in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        for (scale, extreme) in [(16.0, false), (f64::MAX, true)] {
            for (params, error, time, seed_frame, expression) in [
                (
                    vec![("Ni", Real(0.5))],
                    scale,
                    0.0,
                    false,
                    Expression::AntiWindupCorrection,
                ),
                (
                    vec![
                        ("xi_start", Real(scale / 2.0)),
                        ("Ni", Real(4.0)),
                        ("Ti", Real(1.0)),
                    ],
                    scale / 4.0,
                    12.0,
                    true,
                    Expression::IntegralSum,
                ),
                (
                    vec![
                        ("controllerType", controller(3)),
                        ("Td", Real(1.0)),
                        ("Nd", Real(1.0)),
                    ],
                    scale,
                    1.0,
                    true,
                    Expression::FilterNumerator,
                ),
            ] {
                let mut inputs = vec![Real(error), Real(0.0)];
                if class.ends_with("WithReset") {
                    inputs.push(Boolean(false));
                }
                let mut frames = Vec::new();
                if seed_frame {
                    frames.push((0.0, inputs.as_slice()));
                }
                frames.push((time, inputs.as_slice()));
                let y = trace_in_pass(
                    class,
                    &params,
                    &frames,
                    Pass::Update,
                    extreme.then_some((Site::Expression(expression), NonFinite::PositiveInfinity)),
                );
                assert!(y[0].bit_eq(&Real(1.0)), "{class} {expression:?}: yMax");
            }
        }
    }
}
