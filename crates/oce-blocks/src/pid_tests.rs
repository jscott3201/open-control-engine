//! Tests for limited `CDL.Reals.PID` blocks. Expected traces are hand-derived from the solution of
//! the Buildings limited-PID equations with the error held between frames, not recorded from the
//! implementation.
//!
//! `continuous_solution` compares whole traces with a separate oracle at several frame periods,
//! `interval_rules` holds the rules of the hold (`docs/design/block-wise-hold.md` §1),
//! `reset_values` what a reset of `PIDWithReset` stores, and `term_range` what terms and states
//! beyond the double range do.

use oce_model::Value;

use super::{Block, BlockKind, NoopDiagnostics, Pid, PidWithReset};
use crate::held_input_test_support::units_of;
use crate::pid::ControllerConfig;
use crate::tests::clocked_region::Region;

#[path = "pid_tests/continuous_solution.rs"]
mod continuous_solution;
#[path = "pid_tests/interval_rules.rs"]
mod interval_rules;
#[path = "pid_tests/reset_values.rs"]
mod reset_values;
#[path = "pid_tests/term_range.rs"]
mod term_range;

fn cfg(controller_type: oce_model::SimpleController) -> ControllerConfig {
    ControllerConfig {
        controller_type,
        y_min: -100.0,
        y_max: 100.0,
        ..ControllerConfig::default()
    }
}

fn pid_inputs(u_s: f64, u_m: f64) -> [Value; 2] {
    [Value::Real(u_s), Value::Real(u_m)]
}

fn pid_reset_inputs(u_s: f64, u_m: f64, trigger: bool) -> [Value; 3] {
    [Value::Real(u_s), Value::Real(u_m), Value::Boolean(trigger)]
}

fn init_region(block: &dyn Block) -> Region {
    Region::seeded(block, &oce_model::ParamTable::default())
}

/// What `block` emits at `t`, its region unchanged.
fn emit_real(block: &dyn Block, inputs: &[Value], region: &Region, t: f64) -> Value {
    let mut out = Vec::new();
    if block.kind() == BlockKind::Algebraic {
        let cx = region.ctx(t, &NoopDiagnostics);
        block.step_algebraic(&cx, inputs, &mut |_, value| out.push(value));
    } else {
        out = region.emitted(block, t, inputs);
    }
    assert_eq!(out.len(), 1, "PID has one output");
    out.remove(0)
}

/// What a freshly seeded `block` emits at its initial frame.
fn first_output(block: &dyn Block, inputs: &[Value]) -> Value {
    emit_real(block, inputs, &init_region(block), 0.0)
}

/// One whole frame of a stateful `block` at `t`.
fn tick(block: &dyn Block, inputs: &[Value], region: &mut Region, t: f64) -> Value {
    region.frame(block, t, inputs, &NoopDiagnostics).remove(0)
}

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(y) => *y,
        other => panic!("expected a Real, got {other:?}"),
    }
}

fn state(region: &Region, word: usize) -> f64 {
    f64::from_bits(region[word])
}

/// Within four units in the last place of `scale`, the largest term behind the value.
fn assert_near(got: f64, want: f64, scale: f64) {
    let units = units_of(scale, got, want);
    assert!(units <= 4.0, "got {got:e}, want {want:e}: {units} units");
}

fn assert_real_bits(got: &Value, want: u64) {
    let want = Value::Real(f64::from_bits(want));
    assert!(got.bit_eq(&want), "got {got:?}, want {want:?}");
}

fn assert_trace_bits(got: &[Value], want: &[u64]) {
    assert_eq!(got.len(), want.len());
    for (idx, (got, want)) in got.iter().zip(want).enumerate() {
        let want = Value::Real(f64::from_bits(*want));
        assert!(got.bit_eq(&want), "trace[{idx}] got {got:?}, want {want:?}");
    }
}

fn drive_pid(block: &dyn Block, steps: &[(f64, f64, f64)]) -> (Vec<Value>, Region) {
    let mut region = init_region(block);
    let mut trace = Vec::with_capacity(steps.len());
    for &(t, u_s, u_m) in steps {
        trace.push(tick(block, &pid_inputs(u_s, u_m), &mut region, t));
    }
    (trace, region)
}

fn drive_pid_with_reset(
    block: &dyn Block,
    steps: &[(f64, f64, f64, bool)],
) -> (Vec<Value>, Region) {
    let mut region = init_region(block);
    let mut trace = Vec::with_capacity(steps.len());
    for &(t, u_s, u_m, trigger) in steps {
        trace.push(tick(
            block,
            &pid_reset_inputs(u_s, u_m, trigger),
            &mut region,
            t,
        ));
    }
    (trace, region)
}

#[test]
fn pid_contract_feedthrough_and_state_layout_are_param_dependent() {
    use oce_model::SimpleController::{P, Pd, Pi, Pid as PidMode};

    let p = Pid { config: cfg(P) };
    assert_eq!(p.signature().class_path, "CDL.Reals.PID");
    assert!(p.signature().stateful, "class hint stays stateful-capable");
    assert_eq!(p.kind(), BlockKind::Algebraic);
    assert_eq!(p.state_len(), 0);
    assert!(p.feeds_through(0, 0));
    assert!(p.feeds_through(1, 0));

    // One word for each of the integral, the derivative filter, the held error and the previous
    // trigger.
    assert_eq!(Pid { config: cfg(Pi) }.state_len(), 2);
    assert_eq!(Pid { config: cfg(Pd) }.state_len(), 2);
    assert_eq!(
        Pid {
            config: cfg(PidMode)
        }
        .state_len(),
        3
    );
    assert_eq!(
        Pid {
            config: cfg(PidMode)
        }
        .kind(),
        BlockKind::Stateful
    );

    let p_reset = PidWithReset { config: cfg(P) };
    assert_eq!(p_reset.signature().class_path, "CDL.Reals.PIDWithReset");
    assert_eq!(p_reset.kind(), BlockKind::Algebraic);
    assert_eq!(p_reset.state_len(), 0);
    assert_eq!(p_reset.signature().inputs.len(), 3);
    assert!(p_reset.feeds_through(0, 0));
    assert!(p_reset.feeds_through(1, 0));
    assert!(!p_reset.feeds_through(2, 0));
    assert_eq!(p_reset.event_input_role(2), None);

    // `trigger` feeds through, and is an event input, exactly in the modes with an integrator.
    for (mode, with_i) in [(P, false), (Pi, true), (Pd, false), (PidMode, true)] {
        let block = PidWithReset { config: cfg(mode) };
        assert!(block.feeds_through(0, 0) && block.feeds_through(1, 0));
        assert_eq!(block.feeds_through(2, 0), with_i, "{mode:?}");
        assert_eq!(
            block.event_input_role(2),
            with_i.then_some(crate::EventInputRole::Condition),
            "{mode:?}"
        );
        assert_eq!(block.event_input_role(0), None);
        assert_eq!(block.event_input_role(1), None);
        let plain = Pid { config: cfg(mode) };
        assert_eq!(plain.event_input_role(0), None);
        assert_eq!(plain.event_input_role(1), None);
    }

    assert_eq!(PidWithReset { config: cfg(Pi) }.state_len(), 3);
    assert_eq!(PidWithReset { config: cfg(Pd) }.state_len(), 2);
    assert_eq!(
        PidWithReset {
            config: cfg(PidMode)
        }
        .state_len(),
        4
    );
}

#[test]
fn pid_mode_gating_reverse_acting_and_inactive_term_guards_are_pinned() {
    use oce_model::SimpleController::{P, Pd, Pi, Pid as PidMode};

    let p = Pid {
        config: ControllerConfig {
            controller_type: P,
            k: 2.0,
            ti: 0.0,
            td: 0.0,
            ni: 0.0,
            nd: 0.0,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    assert_real_bits(&first_output(&p, &pid_inputs(1.0, 0.0)), 2.0f64.to_bits());

    let direct = Pid {
        config: ControllerConfig {
            controller_type: P,
            k: 2.0,
            reverse_acting: false,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    assert_real_bits(
        &first_output(&direct, &pid_inputs(1.0, 0.0)),
        (-2.0f64).to_bits(),
    );

    let pi = Pid {
        config: ControllerConfig {
            controller_type: Pi,
            k: 2.0,
            xi_start: 3.0,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let pi_region = init_region(&pi);
    assert_real_bits(
        &emit_real(&pi, &pid_inputs(1.0, 0.0), &pi_region, 0.0),
        5.0f64.to_bits(),
    );

    let pd = Pid {
        config: ControllerConfig {
            controller_type: Pd,
            k: 2.0,
            yd_start: 0.25,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let pd_region = init_region(&pd);
    assert_real_bits(
        &emit_real(&pd, &pid_inputs(1.0, 0.0), &pd_region, 0.0),
        2.25f64.to_bits(),
    );

    let pid = Pid {
        config: ControllerConfig {
            controller_type: PidMode,
            k: 2.0,
            xi_start: 3.0,
            yd_start: 0.25,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let pid_region = init_region(&pid);
    assert_real_bits(
        &emit_real(&pid, &pid_inputs(1.0, 0.0), &pid_region, 0.0),
        5.25f64.to_bits(),
    );
}

#[test]
fn pid_inactive_divisors_do_not_leak_nan_or_inf() {
    use oce_model::SimpleController::{Pd, Pi};

    let pd = Pid {
        config: ControllerConfig {
            controller_type: Pd,
            k: 1.0,
            ti: 0.0,
            td: 1.0,
            nd: 1.0,
            y_min: -100.0,
            y_max: 100.0,
            ..ControllerConfig::default()
        },
    };
    let (pd_trace, _pd_region) = drive_pid(&pd, &[(0.0, 1.0, 0.0), (1.0, 2.0, 0.0)]);
    assert_trace_bits(&pd_trace, &[1.0f64.to_bits(), 3.0f64.to_bits()]);

    let pi = Pid {
        config: ControllerConfig {
            controller_type: Pi,
            k: 1.0,
            ti: 1.0,
            td: 0.0,
            nd: 0.0,
            y_min: -100.0,
            y_max: 100.0,
            ..ControllerConfig::default()
        },
    };
    let (pi_trace, _pi_region) =
        drive_pid(&pi, &[(0.0, 1.0, 0.0), (1.0, 1.0, 0.0), (2.0, 1.0, 0.0)]);
    assert_trace_bits(
        &pi_trace,
        &[1.0f64.to_bits(), 2.0f64.to_bits(), 3.0f64.to_bits()],
    );
}

#[test]
fn pid_limiter_boundaries_are_pinned() {
    use oce_model::SimpleController::P;
    let block = Pid {
        config: ControllerConfig {
            controller_type: P,
            y_min: -1.0,
            y_max: 1.0,
            ..ControllerConfig::default()
        },
    };
    assert_real_bits(
        &first_output(&block, &pid_inputs(1.0, 0.0)),
        1.0f64.to_bits(),
    );
    assert_real_bits(
        &first_output(&block, &pid_inputs(2.0, 0.0)),
        1.0f64.to_bits(),
    );
    assert_real_bits(
        &first_output(&block, &pid_inputs(-2.0, 0.0)),
        (-1.0f64).to_bits(),
    );
}

#[test]
fn pid_output_limiter_signed_zero_boundaries_are_pinned() {
    use oce_model::SimpleController::P;

    let lower_floor = Pid {
        config: ControllerConfig {
            controller_type: P,
            k: 1.0,
            y_min: -0.0,
            y_max: 1.0,
            ..ControllerConfig::default()
        },
    };
    let upper_ceiling = Pid {
        config: ControllerConfig {
            controller_type: P,
            k: 1.0,
            y_min: -1.0,
            y_max: -0.0,
            ..ControllerConfig::default()
        },
    };

    // The output clamp is the upstream Limiter comparison chain: IEEE comparisons treat +0.0
    // and -0.0 as EQUAL, so a boundary-equal y_u takes the passthrough arm and keeps ITS OWN
    // zero sign — +0.0 against a -0.0 ceiling stays +0.0 (the old det_min zero-pin returned
    // -0.0 here, an engine-invented bit upstream never produces).
    assert_real_bits(
        &first_output(&lower_floor, &pid_inputs(0.0, 0.0)),
        0.0f64.to_bits(),
    );
    assert_real_bits(
        &first_output(&upper_ceiling, &pid_inputs(0.0, 0.0)),
        0.0f64.to_bits(),
    );
    // A -0.0 setpoint still emits +0.0: the P term sums with the +0.0 I/D contributions before
    // the clamp, and IEEE addition flushes -0.0 + 0.0 to +0.0 — the passthrough sign itself is
    // pinned at the Limiter block level (reals_arithmetic_tests).
    assert_real_bits(
        &first_output(&lower_floor, &pid_inputs(-0.0, 0.0)),
        0.0f64.to_bits(),
    );
}

#[test]
fn stateful_pid_feeds_through_current_setpoint_and_measurement() {
    use oce_model::SimpleController::Pi;
    let block = Pid {
        config: ControllerConfig {
            controller_type: Pi,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let region = init_region(&block);
    let low = emit_real(&block, &pid_inputs(1.0, 0.0), &region, 0.0);
    let high = emit_real(&block, &pid_inputs(2.0, 0.0), &region, 0.0);
    let measured = emit_real(&block, &pid_inputs(2.0, 0.5), &region, 0.0);
    assert_real_bits(&low, 1.0f64.to_bits());
    assert_real_bits(&high, 2.0f64.to_bits());
    assert_real_bits(&measured, 1.5f64.to_bits());
}

#[test]
fn pid_anti_windup_leaves_saturation_promptly() {
    use oce_model::SimpleController::Pi;
    let block = Pid {
        config: ControllerConfig {
            controller_type: Pi,
            k: 1.0,
            ti: 1.0,
            ni: 1.0,
            y_min: 0.0,
            y_max: 1.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 10.0, 0.0),
        (1.0, 10.0, 0.0),
        (2.0, 10.0, 0.0),
        (3.0, 10.0, 0.0),
        (4.0, -1.0, 0.0),
        (5.0, -1.0, 0.0),
    ];
    let (trace, region) = drive_pid(&block, &steps);
    // With an error of 10 held from 0 s the integral rises from 0 toward 1 - 10 + 10 = 1 with the
    // time constant Ti*Ni = 1 s: 1 - e^-4 at 4 s. The error of that frame puts the output at the
    // lower limit at once, and the integral then relaxes toward 0 + 1 - 1 = 0.
    assert_trace_bits(
        &trace,
        &[
            1.0f64.to_bits(),
            1.0f64.to_bits(),
            1.0f64.to_bits(),
            1.0f64.to_bits(),
            0.0f64.to_bits(),
            0.0f64.to_bits(),
        ],
    );
    // (1 - e^-4) e^-1 at 5 s.
    assert_near(state(&region, 0), 0.361_141_494_172_356_86, 1.0);

    // Without back-calculation the integral reaches 40 and the output stays at the upper limit.
    let without: f64 = steps
        .windows(2)
        .take(4)
        .map(|pair| pair[0].1 * (pair[1].0 - pair[0].0))
        .sum();
    assert_eq!((without - 1.0).clamp(0.0, 1.0), 1.0);
}

#[test]
fn pid_integral_of_a_held_error_shows_the_residue_of_a_non_dyadic_grid() {
    use oce_model::SimpleController::Pi;
    let block = Pid {
        config: ControllerConfig {
            controller_type: Pi,
            k: 1.0,
            ti: 1.0,
            xi_start: 0.1,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 0.3, 0.0),
        (0.1, 0.3, 0.0),
        (0.2, 0.3, 0.0),
        (0.3, 0.3, 0.0),
        (0.4, 0.3, 0.0),
        (0.5, 0.3, 0.0),
    ];
    let (trace, region) = drive_pid(&block, &steps);
    // Hand-derived from xI = 0.1 and an increment of 0.3*h a frame, y = 0.3 + xI. The first
    // increment is the rounded 0.3*0.1 = 0x3f9eb851eb851eb8; later steps use the adjacent 0.1
    // encodings from decimal timestamps, so the rounding of the sum is visible in y and xI.
    assert_trace_bits(
        &trace,
        &[
            0x3fd9_9999_9999_999a,
            0x3fdb_851e_b851_eb85,
            0x3fdd_70a3_d70a_3d70,
            0x3fdf_5c28_f5c2_8f5c,
            0x3fe0_a3d7_0a3d_70a4,
            0x3fe1_9999_9999_999a,
        ],
    );
    assert_eq!(region[0], 0x3fd0_0000_0000_0000);
}

#[test]
fn pid_derivative_filter_starts_from_yd_start_and_decays_exponentially() {
    use oce_model::SimpleController::Pd;
    let block = Pid {
        config: ControllerConfig {
            controller_type: Pd,
            k: 1.0,
            td: 1.0,
            nd: 1.0,
            yd_start: 0.25,
            y_min: -10.0,
            y_max: 10.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [(0.0, 1.0, 0.0), (0.5, 2.0, 0.0), (1.0, 2.0, 0.0)];
    let (trace, region) = drive_pid(&block, &steps);
    // Td/Nd = 1 and k*Nd = 1. Frame 0 emits yd_start = 0.25 and seeds xD = 1 - 0.25 = 0.75. The
    // error of 1 acts until 0.5 s: xD = 1 - 0.25 e^-0.5 there, and y = 2 + (2 - xD). The error of 2
    // acts from there: at 1 s, 2 - xD = (1 + 0.25 e^-0.5) e^-0.5.
    assert_eq!(real(&trace[0]), 1.25);
    assert_near(real(&trace[1]), 3.151_632_664_928_158_5, 2.0);
    assert_near(real(&trace[2]), 2.698_500_520_005_494, 2.0);
    assert_near(state(&region, 0), 1.301_499_479_994_506, 2.0);
}

#[test]
fn pid_derivative_kick_is_gone_after_a_frame_of_many_filter_time_constants() {
    use oce_model::SimpleController::Pd;
    let block = Pid {
        config: ControllerConfig {
            controller_type: Pd,
            k: 1.0,
            td: 0.1,
            nd: 10.0,
            y_min: -1_000.0,
            y_max: 1_000.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 0.0, 0.0),
        (1.0, 1.0, 0.0),
        (2.0, 1.0, 0.0),
        (3.0, 1.0, 0.0),
        (4.0, 1.0, 0.0),
    ];
    let (trace, region) = drive_pid(&block, &steps);
    // Td/Nd = 0.01 s: a frame of 1 s is 100 time constants, and e^-100 of the kick of k*Nd = 10 is
    // below the rounding of the error, so the filter state is the held error itself.
    assert_trace_bits(&trace, &[0.0, 11.0, 1.0, 1.0, 1.0].map(f64::to_bits));
    assert_eq!(region[0], 1.0f64.to_bits());
}

#[test]
fn pid_non_finite_input_is_panic_free_and_nan_stays_visible() {
    use oce_model::SimpleController::P;
    let block = Pid {
        config: ControllerConfig {
            controller_type: P,
            y_min: 0.0,
            y_max: 1.0,
            ..ControllerConfig::default()
        },
    };
    // The output clamp mirrors the upstream `CDL.Reals.Limiter` comparison chain: a NaN
    // control signal fails both comparisons and PASSES THROUGH (canonicalized on emit) instead
    // of being silently absorbed into y_min — a faulted loop stays visible downstream.
    assert_real_bits(
        &first_output(&block, &pid_inputs(f64::NAN, 0.0)),
        0x7ff8_0000_0000_0000,
    );
    // An infinite error still saturates to the bound, exactly as upstream.
    assert_real_bits(
        &first_output(&block, &pid_inputs(f64::INFINITY, 0.0)),
        1.0f64.to_bits(),
    );
}

#[test]
fn pid_output_and_full_state_are_byte_deterministic_across_runs() {
    use oce_model::SimpleController::Pid as PidMode;
    let block = Pid {
        config: ControllerConfig {
            controller_type: PidMode,
            k: 1.5,
            ti: 0.75,
            td: 0.2,
            nd: 4.0,
            xi_start: 0.125,
            yd_start: -0.25,
            y_min: -2.0,
            y_max: 2.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 0.2, 0.0),
        (0.3, 0.4, 0.1),
        (0.7, -0.1, 0.2),
        (1.1, 0.5, -0.2),
        (1.8, 0.0, 0.0),
    ];
    let (trace_a, region_a) = drive_pid(&block, &steps);
    let (trace_b, region_b) = drive_pid(&block, &steps);
    for (idx, (a, b)) in trace_a.iter().zip(&trace_b).enumerate() {
        assert!(a.bit_eq(b), "trace[{idx}] {a:?} vs {b:?}");
    }
    assert_eq!(region_a, region_b);
}
