//! Reset timing of `CDL.Reals.PIDWithReset`: the reset applies at the frame where `trigger`
//! rises, and no reset fires at frame 0 (`docs/design/reset-timing.md` §2, decisions 4, 5 and 8).
//! Expected traces are hand-derived from the integral of the held error, not recorded from the
//! implementation: with `k = Ti = 1` and no limit in reach, an error `e` held for a second adds `e`.

use oce_model::{SimpleController, Value};

use super::{Block, BlockKind, NoopDiagnostics, PidWithReset};
use crate::held_input_test_support::units_of;
use crate::pid::ControllerConfig;
use crate::tests::clocked_region::Region;

/// `k = 1`, `Ti = 1`, `xi_start = 0`, limits `[-100, 100]`, reset target `y_reset`.
fn controller(mode: SimpleController, y_reset: f64) -> PidWithReset {
    PidWithReset {
        config: ControllerConfig {
            controller_type: mode,
            k: 1.0,
            ti: 1.0,
            td: 0.5,
            y_reset,
            y_min: -100.0,
            y_max: 100.0,
            ..ControllerConfig::default()
        },
    }
}

/// One frame at `t`: all four passes for a mode with state.
fn frame(block: &dyn Block, inputs: &[Value], region: &mut Region, t: f64) -> f64 {
    let out = if block.kind() == BlockKind::Algebraic {
        let mut out = Vec::new();
        let cx = region.ctx(t, &NoopDiagnostics);
        block.step_algebraic(&cx, inputs, &mut |_, value| out.push(value));
        region.accept(t);
        out
    } else {
        region.frame(block, t, inputs, &NoopDiagnostics)
    };
    match out[..] {
        [Value::Real(y)] => y,
        ref other => panic!("PIDWithReset emits one Real, got {other:?}"),
    }
}

/// Run `(t, u_s, u_m, trigger)` frames on `region`; returns the outputs.
fn drive_from(block: &dyn Block, region: &mut Region, steps: &[(f64, f64, f64, bool)]) -> Vec<f64> {
    steps
        .iter()
        .map(|&(t, u_s, u_m, trigger)| {
            let inputs = [Value::Real(u_s), Value::Real(u_m), Value::Boolean(trigger)];
            frame(block, &inputs, region, t)
        })
        .collect()
}

/// Run frames from the initial state; returns the outputs and the state.
fn drive(block: &dyn Block, steps: &[(f64, f64, f64, bool)]) -> (Vec<f64>, Region) {
    let mut region = Region::seeded(block, &oce_model::ParamTable::default());
    let trace = drive_from(block, &mut region, steps);
    (trace, region)
}

/// `u_m = 0` frames one second apart with the given setpoints and triggers.
fn frames(u_s: &[f64], trigger: &[bool]) -> Vec<(f64, f64, f64, bool)> {
    u_s.iter()
        .zip(trigger)
        .enumerate()
        .map(|(i, (&u, &t))| (i as f64, u, 0.0, t))
        .collect()
}

fn assert_bits(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(g.to_bits(), w.to_bits(), "frame {i}: got {g:?}, want {w:?}");
    }
}

fn bools(pattern: &str) -> Vec<bool> {
    pattern.chars().map(|c| c == 'T').collect()
}

#[test]
fn a_reset_emits_its_value_at_the_event_and_integrates_from_there() {
    // `docs/design/reset-timing.md` §3 with the error held: PI, k = 1, Ti = 1, xi_start = 0,
    // y_reset = 5, e = 1. Rising at t = 2: frame 2 emits 5 with xI = 5 - 1 = 4, and the intervals
    // after it add 1 each. True from t = 0: no reset; xI = 0, 1, 2, 3.
    //
    // With a constant error the filter state is seeded to the error and stays there, so D is 0
    // throughout and PID equals PI here.
    for mode in [SimpleController::Pi, SimpleController::Pid] {
        let block = controller(mode, 5.0);
        let (rising, _) = drive(&block, &frames(&[1.0; 5], &bools("FFTTT")));
        let (from_start, _) = drive(&block, &frames(&[1.0; 4], &bools("TTTT")));
        assert_bits(&rising, &[1.0, 2.0, 5.0, 6.0, 7.0]);
        assert_bits(&from_start, &[1.0, 2.0, 3.0, 4.0]);
    }
}

#[test]
fn trigger_true_from_frame_zero_never_resets_even_with_p_plus_d_nonzero() {
    // y_reset = 5 differs from xi_start = 0, and P + D = 2 at frame 0, so a frame-0 reset would
    // be visible (5 instead of 2). Frame 0 is initialisation; the held trigger is no event.
    let block = controller(SimpleController::Pi, 5.0);
    let (trace, region) = drive(&block, &frames(&[2.0; 4], &bools("TTTT")));
    assert_bits(&trace, &[2.0, 4.0, 6.0, 8.0]);
    assert_eq!(region[2], 1, "the held trigger is latched as pre(trigger)");
    // y_reset equal to xi_start but P + D = 2: a frame-0 reset would give xI = -2 and emit 0
    // instead of 2; none fires.
    let block = controller(SimpleController::Pi, 0.0);
    let (trace, _) = drive(&block, &frames(&[2.0; 3], &bools("TTT")));
    assert_bits(&trace, &[2.0, 4.0, 6.0]);
    // The first event is the next false-to-true transition.
    let block = controller(SimpleController::Pi, 5.0);
    let (trace, _) = drive(&block, &frames(&[1.0; 5], &bools("TTFTT")));
    assert_bits(&trace, &[1.0, 2.0, 3.0, 5.0, 6.0]);
}

#[test]
fn trigger_rising_at_frame_one_resets_at_frame_one() {
    let block = controller(SimpleController::Pi, 5.0);
    let (trace, _) = drive(&block, &frames(&[1.0; 5], &bools("FTTTT")));
    assert_bits(&trace, &[1.0, 5.0, 6.0, 7.0, 8.0]);
}

#[test]
fn falling_and_rising_on_consecutive_frames_resets_at_every_rise() {
    // Each rise emits 5 with xI = 4, discarding the interval that ends there; each falling frame
    // shows the interval after the rise, 6.
    let block = controller(SimpleController::Pi, 5.0);
    let (trace, region) = drive(&block, &frames(&[1.0; 6], &bools("FTFTFT")));
    assert_bits(&trace, &[1.0, 5.0, 6.0, 5.0, 6.0, 5.0]);
    assert_eq!(region[0], 4.0f64.to_bits());
}

#[test]
fn reset_uses_the_setpoint_and_measurement_of_its_own_frame() {
    // u_s steps 1 -> 3 in the frame where the trigger rises: P = 3 there, so xI = 5 - 3 = 2 and
    // the frame emits 5. The intervals after it add 3 each.
    let block = controller(SimpleController::Pi, 5.0);
    let (trace, _) = drive(&block, &frames(&[1.0, 1.0, 3.0, 3.0, 3.0], &bools("FFTTT")));
    assert_bits(&trace, &[1.0, 2.0, 5.0, 8.0, 11.0]);
    // The same with the step in u_m (e = u_s - u_m, reverse acting by default): u_m 0 -> -2.
    let steps = [
        (0.0, 1.0, 0.0, false),
        (1.0, 1.0, 0.0, false),
        (2.0, 1.0, -2.0, true),
        (3.0, 1.0, -2.0, true),
        (4.0, 1.0, -2.0, true),
    ];
    let (trace, _) = drive(&block, &steps);
    assert_bits(&trace, &[1.0, 2.0, 5.0, 8.0, 11.0]);
}

#[test]
fn reset_outside_the_limits_is_clamped_at_the_event() {
    // y_reset = 500 with yMax = 100: the rising frame has xI = 499 and emits lim(500) = 100. The
    // anti-windup term then pulls the excess of 400 toward k*Ni*e = 0.9 with Ti*Ni = 0.9 s:
    // xI = 99 + 0.9 + 399.1 e^(-1/0.9) a second later, and the output stays at its limit.
    let block = controller(SimpleController::Pi, 500.0);
    let (trace, region) = drive(&block, &frames(&[1.0; 4], &bools("FFTT")));
    assert_bits(&trace, &[1.0, 2.0, 100.0, 100.0]);
    let units = units_of(499.0, f64::from_bits(region[0]), 231.280_921_434_135_1);
    assert!(units <= 4.0, "{units} units");
    // However long after the event: xI settles at 99.9.
    let mut late = frames(&[1.0; 4], &bools("FFTT"));
    late[3].0 = 1e6;
    let (trace, region) = drive(&block, &late);
    assert_bits(&trace[3..], &[100.0]);
    assert!(units_of(499.0, f64::from_bits(region[0]), 99.9) <= 4.0);
    // Below the lower limit: y_reset = -500 emits yMin = -100.
    let block = controller(SimpleController::Pi, -500.0);
    let (trace, _) = drive(&block, &frames(&[1.0; 3], &bools("FFT")));
    assert_bits(&trace, &[1.0, 2.0, -100.0]);
}

#[test]
fn reset_frame_emits_through_the_normal_path_not_y_reset_exactly() {
    // Decision 8: the frame emits P + D + (y_reset - (P + D)), which can differ from y_reset by
    // an ulp. With e = 0.7 and y_reset = 0.1: 0.7 + (0.1 - 0.7) = 0.09999999999999998.
    let block = controller(SimpleController::Pi, 0.1);
    let (trace, region) = drive(&block, &frames(&[0.7; 3], &bools("FFT")));
    let pd: f64 = 0.7;
    let expected = pd + (0.1 - pd);
    assert_ne!(
        expected.to_bits(),
        0.1f64.to_bits(),
        "the example must show the ulp"
    );
    assert_bits(&trace, &[0.7, 1.4, expected]);
    assert_eq!(region[0], (0.1 - pd).to_bits());
}

#[test]
fn repeated_equal_timestamps_do_not_disturb_the_reset() {
    // t = 0, 1, 1, 1, 2. xI is 1 at t = 1; the rising frame at the repeated t = 1 emits 5 with
    // xI = 4; the held frame at the same time ends no interval; at t = 2 one second has been added.
    let block = controller(SimpleController::Pi, 5.0);
    let steps = [
        (0.0, 1.0, 0.0, false),
        (1.0, 1.0, 0.0, false),
        (1.0, 1.0, 0.0, true),
        (1.0, 1.0, 0.0, true),
        (2.0, 1.0, 0.0, true),
    ];
    let (trace, region) = drive(&block, &steps);
    assert_bits(&trace, &[1.0, 2.0, 5.0, 5.0, 6.0]);
    assert_eq!(region[0], 5.0f64.to_bits());
}

#[test]
fn modes_without_an_integrator_ignore_the_trigger() {
    // P and PD hold no trigger state and their output never depends on `trigger`.
    for mode in [SimpleController::P, SimpleController::Pd] {
        let block = controller(mode, 5.0);
        let (with_trigger, _) = drive(&block, &frames(&[1.0; 5], &bools("TFTTF")));
        let (without, _) = drive(&block, &frames(&[1.0; 5], &bools("FFFFF")));
        assert_bits(&with_trigger, &without);
        assert_bits(&with_trigger, &[1.0; 5]);
    }
}

#[test]
fn reset_frame_is_reproduced_from_a_copied_state() {
    // Continuing from a copy of the state and the clock taken just before the reset frame, or just
    // after it, gives the uninterrupted trace bit for bit (the block keeps nothing outside its
    // region, and the time of its last frame is the driver's).
    let block = controller(SimpleController::Pid, 5.0);
    let steps = frames(&[1.0, 2.0, 3.0, 1.5, 0.5, 2.5], &bools("FFTTFT"));
    let (whole, _) = drive(&block, &steps);
    for split in 1..steps.len() {
        let (head, region) = drive(&block, &steps[..split]);
        let mut region = Region::after(region.to_vec(), region.time());
        let tail = drive_from(&block, &mut region, &steps[split..]);
        let joined: Vec<f64> = head.into_iter().chain(tail).collect();
        assert_bits(&joined, &whole);
    }
}

#[test]
fn reset_traces_repeat_bit_exactly() {
    let block = controller(SimpleController::Pid, 0.3);
    let steps = frames(&[0.2, 0.4, -0.1, 0.5, 0.0, 0.7], &bools("FTTFTF"));
    let (a, region_a) = drive(&block, &steps);
    let (b, region_b) = drive(&block, &steps);
    assert_bits(&a, &b);
    assert_eq!(region_a, region_b);
}
