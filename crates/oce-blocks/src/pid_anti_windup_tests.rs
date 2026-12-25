//! What the anti-windup term of `CDL.Reals.PID` and `PIDWithReset` does against the frame period
//! (issue #1132, `docs/design/pid-anti-windup-discretisation.md`).
//!
//! At a limit the integral relaxes toward the value that keeps the output there, with the time
//! constant `Ti*Ni`. The block takes the exact solution of that over the interval between two
//! frames, the error held (issue #1214), so the distance from the settled value is multiplied by
//! `exp(-dt/(Ti*Ni))` a frame: positive and below 1 at any period. A forward-Euler step, which the
//! block had before, multiplies it by `1 - dt/(Ti*Ni)` instead. That is below -1 for a period above
//! `2*Ti*Ni`: the integral grew, and the output flipped between its limits under a constant error.
//! The tests here run the periods at which it did, up to ten times that bound and beyond.
//!
//! Expected values come from the closed form of the limited integral ([`reference_integral`]),
//! written about the settled value of whichever limit is active, another arithmetic form than the
//! block's, and compared to a relative tolerance. Traces that leave or reach a limit inside an
//! interval are in `pid_tests/continuous_solution.rs`.

use oce_model::{SimpleController, Value};

use super::{Block, NoopDiagnostics, Pid, PidWithReset};
use crate::math::exp;
use crate::pid::ControllerConfig;
use crate::tests::clocked_region::Region;

/// The Buildings defaults: PI, `k = 1`, `Ti = 0.5 s`, `Ni = 0.9`, limits `[0, 1]`. `Ti*Ni` is
/// 0.45 s, so the explicit step's bound `2*Ti*Ni` was 0.9 s.
fn defaults() -> ControllerConfig {
    ControllerConfig::default()
}

/// The defaults with `Ti = 10 s`: `Ti*Ni` is 9 s, so the frame periods 4.5, 9, 18 and 90 s are
/// 0.5, 1, 2 and 10 times it.
fn slow() -> ControllerConfig {
    ControllerConfig {
        ti: 10.0,
        ..defaults()
    }
}

/// `Ti*Ni` of [`slow`], in seconds.
const SLOW_TIME_CONSTANT: f64 = 9.0;

/// Frame periods from inside the explicit step's bound for the defaults to a day.
const PERIODS: [f64; 8] = [0.25, 0.5, 0.9, 1.0, 2.0, 5.0, 60.0, 86_400.0];

/// One frame: the output it emitted and the integral state at its time.
#[derive(Clone, Copy, Debug)]
struct Frame {
    y: f64,
    integral: f64,
}

/// Run frames `dt` seconds apart from the initial state, with `u_m = 0` and `u_s` the frame's
/// error; a block with a `trigger` input reads the frame's Boolean.
fn drive(block: &dyn Block, dt: f64, frames: &[(f64, bool)]) -> Vec<Frame> {
    let times: Vec<f64> = (0..frames.len()).map(|index| index as f64 * dt).collect();
    drive_at(block, &times, frames)
}

/// [`drive`] with each frame at its own time.
fn drive_at(block: &dyn Block, times: &[f64], frames: &[(f64, bool)]) -> Vec<Frame> {
    assert_eq!(times.len(), frames.len());
    let with_trigger = block.signature().inputs.len() == 3;
    let mut region = Region::seeded(block, &oce_model::ParamTable::default());
    let mut out = Vec::with_capacity(frames.len());
    for (&t, &(error, trigger)) in times.iter().zip(frames) {
        let mut inputs = vec![Value::Real(error), Value::Real(0.0)];
        if with_trigger {
            inputs.push(Value::Boolean(trigger));
        }
        let y = match region.frame(block, t, &inputs, &NoopDiagnostics)[..] {
            [Value::Real(y)] => y,
            ref other => panic!("the controller emits one Real, got {other:?}"),
        };
        // Word 0 is the integral state in every mode with an integrator.
        out.push(Frame {
            y,
            integral: f64::from_bits(region[0]),
        });
    }
    out
}

/// A constant error on every frame, no trigger.
fn constant(error: f64, frames: usize) -> Vec<(f64, bool)> {
    vec![(error, false); frames]
}

fn pi(config: ControllerConfig) -> Pid {
    Pid { config }
}

/// The integral state of a PI at each time, with each error held until the next: with the unlimited
/// output `k*e + xI` above `yMax` (below `yMin`) the state relaxes toward `yMax - k*e + k*Ni*e`
/// (`yMin - ...`) with the time constant `Ti*Ni`; between the limits it gains `k*e/Ti` a second.
/// For errors that keep the output on one side of a limit over each interval, which it asserts.
fn reference_integral_at(config: ControllerConfig, times: &[f64], errors: &[f64]) -> Vec<f64> {
    let mut integral = config.xi_start;
    let mut trace = vec![integral];
    for (interval, &error) in times.windows(2).zip(errors) {
        let dt = interval[1] - interval[0];
        let proportional = config.k * error;
        let side = |x: f64| {
            i8::from(proportional + x > config.y_max) - i8::from(proportional + x < config.y_min)
        };
        let start = side(integral);
        integral = if start == 0 {
            integral + proportional * dt / config.ti
        } else {
            let limit = if start > 0 {
                config.y_max
            } else {
                config.y_min
            };
            let settled = limit - proportional + config.k * config.ni * error;
            settled + (integral - settled) * exp(-dt / (config.ti * config.ni))
        };
        assert_eq!(side(integral), start, "no switch inside an interval");
        trace.push(integral);
    }
    trace
}

/// [`reference_integral_at`] under a constant error on frames `dt` apart.
fn reference_integral(config: ControllerConfig, dt: f64, error: f64, frames: usize) -> Vec<f64> {
    let times: Vec<f64> = (0..frames).map(|index| index as f64 * dt).collect();
    reference_integral_at(config, &times, &vec![error; frames])
}

fn assert_close(got: f64, want: f64, what: &str) {
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= 1e-13 * scale,
        "{what}: got {got}, want {want}"
    );
}

fn assert_follows_reference(trace: &[Frame], reference: &[f64], what: &str) {
    assert_eq!(trace.len(), reference.len());
    for (frame, (got, want)) in trace.iter().zip(reference).enumerate() {
        assert_close(got.integral, *want, &format!("{what}, frame {frame}"));
    }
}

/// With `k*e = 2` and the default limits the integral settles at `1 - 2 + 0.9*2 = 0.8`.
const SETTLED: f64 = 0.8;

#[test]
fn saturated_integral_converges_monotonically_at_half_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 0.5 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 80));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 80), "0.5x");
    for pair in trace.windows(2) {
        assert!(
            pair[0].integral <= pair[1].integral && pair[1].integral <= SETTLED + 1e-15,
            "the state rises to the settled value without passing it: {pair:?}"
        );
    }
    assert_close(trace[79].integral, SETTLED, "settled");
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

#[test]
fn saturated_integral_keeps_an_eth_of_its_distance_a_frame_at_the_anti_windup_time_constant() {
    let config = slow();
    let trace = drive(&pi(config), SLOW_TIME_CONSTANT, &constant(2.0, 20));
    assert_eq!(trace[0].integral, 0.0, "no interval ends at frame 0");
    for (frame, got) in trace.iter().enumerate() {
        let kept = exp(-(frame as f64));
        assert_close(got.integral, SETTLED * (1.0 - kept), "one e-fold a frame");
    }
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

/// At `dt = 2*Ti*Ni` the explicit step's factor was -1: the state alternated between 0 and 1.6 for
/// as long as the output was limited.
#[test]
fn saturated_integral_converges_without_alternating_at_twice_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 2.0 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 400));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 400), "2x");
    assert_close(trace[1].integral, SETTLED * (1.0 - exp(-2.0)), "2x");
    for pair in trace.windows(2) {
        // Settled, the last place or two still move.
        assert!(pair[0].integral <= pair[1].integral + 1e-15, "{pair:?}");
    }
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

/// At `dt = 10*Ti*Ni` the explicit step's factor was -9: the state was past 1e50 after 59 frames
/// and the output flipped between `yMax` and `yMin` from frame 3 on.
#[test]
fn saturated_integral_settles_within_a_few_frames_at_ten_times_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 10.0 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 60));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 60), "10x");
    for frame in &trace[4..] {
        assert_close(frame.integral, SETTLED, "settled");
    }
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

/// While the output stays limited, a frame multiplies the distance from the settled value by
/// `exp(-dt/(Ti*Ni))`, whatever the gain: never negative, never above 1. The explicit step's
/// factor `1 - dt/(Ti*Ni)` passed -1 between the two ratios in the middle.
#[test]
fn saturated_step_factor_is_the_exponential_decay_for_any_gain_and_frame_period() {
    for k in [0.1, 1.0, 10.0] {
        let config = ControllerConfig { k, ..slow() };
        // `k*e = 2` keeps the proportional term, and so the settled value 0.8, the same.
        let error = 2.0 / k;
        for ratio in [1e-3, 0.5, 1.9, 2.1, 10.0, 1e3] {
            let dt = ratio * SLOW_TIME_CONSTANT;
            let trace = drive(&pi(config), dt, &constant(error, 9));
            let factor = exp(-ratio);
            let mut distance = -SETTLED;
            for frame in &trace[1..] {
                distance *= factor;
                let what = format!("k = {k}, {ratio}x");
                assert_close(frame.integral, SETTLED + distance, &what);
                assert_eq!(frame.y, 1.0);
            }
        }
    }
}

/// The defaults under a constant error of 2 hold the upper limit at every frame period, and the
/// integral settles. The explicit step dipped to 0.133 at 1 s frames and never settled; at 2 s it
/// flipped between 1 and 0 from frame 3 on.
#[test]
fn default_tuning_holds_its_upper_limit_at_any_frame_period() {
    for dt in PERIODS {
        let trace = drive(&pi(defaults()), dt, &constant(2.0, 200));
        let what = format!("defaults at {dt} s");
        assert_follows_reference(&trace, &reference_integral(defaults(), dt, 2.0, 200), &what);
        assert_close(trace[199].integral, SETTLED, &what);
        for frame in &trace {
            assert_eq!(frame.y, 1.0, "{what}");
            assert!((0.0..=SETTLED + 1e-15).contains(&frame.integral), "{what}");
        }
    }
}

/// The lower limit is the same: a constant error of -1 holds the output at 0, and the integral
/// settles at `0 + 1 - 0.9 = 0.1`.
#[test]
fn default_tuning_holds_its_lower_limit_at_any_frame_period() {
    for dt in PERIODS {
        let trace = drive(&pi(defaults()), dt, &constant(-1.0, 200));
        let what = format!("lower limit at {dt} s");
        let reference = reference_integral(defaults(), dt, -1.0, 200);
        assert_follows_reference(&trace, &reference, &what);
        assert_close(trace[199].integral, 0.1, &what);
        assert!(trace.iter().all(|frame| frame.y == 0.0), "{what}");
    }
}

/// The explicit step overflowed after about 574 frames of 2 s, and the output was NaN from there
/// on. A held error now has a bound on the state whatever the period and however long the run: the
/// settled value lies between the limits plus the error's own terms.
#[test]
fn saturated_integral_stays_bounded_and_the_output_finite_over_a_long_run() {
    for dt in [2.0, 100.0, 1e9] {
        let trace = drive(&pi(defaults()), dt, &constant(2.0, 5000));
        assert!(
            trace
                .iter()
                .all(|frame| frame.y == 1.0 && frame.integral.abs() <= 1.0),
            "at {dt} s"
        );
        for frame in &trace[100..] {
            assert_close(frame.integral, SETTLED, "and it stays settled");
        }
    }
}

/// Once the error returns to zero the integral alone is inside the limits, so the output is the
/// settled 0.8 and stays there, at every frame period. The explicit step kept growing at 2 s
/// frames, and at 1 s frames it came to rest wherever its swing had left it (0.445).
#[test]
fn settled_integral_releases_the_limit_when_the_error_returns_to_zero() {
    for dt in PERIODS {
        let mut frames = constant(2.0, 80);
        frames.extend(constant(0.0, 20));
        let trace = drive(&pi(defaults()), dt, &frames);
        assert_close(trace[79].integral, SETTLED, "settled under the error");
        for frame in &trace[80..] {
            // The interval that ends at frame 80 still has the error of 2.
            assert_close(frame.y, SETTLED, "y = 0 + xI, inside the limits");
            assert_close(frame.integral, SETTLED, "the integral holds");
        }
    }
}

/// `PIDWithReset` shares the step. A reset puts the integral at `y_reset - k*e` (here `0 - 2`) at
/// its frame; from there the output rises by `k*e/Ti = 4` a second, so it is back at its limit
/// after a quarter of a second, and stays. The explicit step started to grow again.
#[test]
fn reset_reseats_the_integral_and_the_output_returns_to_its_limit() {
    let block = PidWithReset { config: defaults() };
    for dt in [0.125, 0.25, 0.5, 2.0, 3600.0] {
        let mut frames = constant(2.0, 60);
        frames[10].1 = true;
        let trace = drive(&block, dt, &frames);
        let free = reference_integral(defaults(), dt, 2.0, 10);
        assert_follows_reference(&trace[..10], &free, "before the reset");
        assert_eq!(trace[10].integral, -2.0, "y_reset - P");
        assert_eq!(trace[10].y, 0.0, "the reset output");
        // At the limit from a quarter of a second on, with an excess that starts at 0 there:
        // xI = -1 + 1.8 (1 - e^(-(t - 0.25)/0.45)).
        for (after, frame) in trace[10..].iter().enumerate() {
            let t = after as f64 * dt;
            let want = if t <= 0.25 {
                -2.0 + 4.0 * t
            } else {
                -1.0 + 1.8 * (1.0 - exp(-(t - 0.25) / 0.45))
            };
            assert_close(frame.integral, want, &format!("{t} s after a reset"));
            assert_close(frame.y, (2.0 + want).clamp(0.0, 1.0), "the output");
        }
    }
}

/// In PID mode a step of the error from 2 to 3 adds a derivative term of `k*Nd*(3 - 2) = 10`, which
/// decays with `Td/Nd = 0.01 s` and pushes further into the limit. While it lasts the anti-windup
/// term pulls the integral down by its share of the kick, `10 * 0.01 / (0.45 - 0.01)` of what is
/// left after a frame; then both settle at `1 - 3 + 2.7 = 0.7`. The explicit step held the whole kick
/// for the whole frame (400/9 at 2 s frames) and diverged.
#[test]
fn a_derivative_kick_at_a_limit_decays_and_the_integral_settles() {
    let config = ControllerConfig {
        controller_type: SimpleController::Pid,
        ..defaults()
    };
    for dt in PERIODS {
        let mut frames = constant(2.0, 80);
        frames.extend(constant(3.0, 80));
        let with_derivative = drive(&pi(config), dt, &frames);
        let without = drive(&pi(defaults()), dt, &frames);
        for frame in 0..=80 {
            assert_eq!(
                with_derivative[frame].integral, without[frame].integral,
                "a constant error leaves the derivative term at zero, frame {frame}"
            );
        }
        // One frame on, by the textbook form for D = 10 e^(-t/0.01).
        let (slow, fast) = (exp(-dt / 0.45), exp(-dt / 0.01));
        let pull = 10.0 * 0.01 / (0.45 - 0.01) * (slow - fast);
        let got = without[81].integral - with_derivative[81].integral;
        assert_close(got, pull, &format!("the kick's share at {dt} s"));
        assert_close(with_derivative[159].integral, 0.7, "settled");
        assert!(with_derivative.iter().all(|frame| frame.y == 1.0));
    }
}

/// With equal limits the output cannot show anything: it is the one limit on every frame. The
/// integral behind it settles at `0.5 - 2 + 1.8 = 0.3` at every period, where the explicit step
/// grew until it overflowed. There is no upstream oracle for this case: `PID.mo` asserts
/// `yMin < yMax`, and the engine accepts equal limits.
#[test]
fn equal_limits_hold_a_settled_integral_behind_a_constant_output() {
    let config = ControllerConfig {
        y_min: 0.5,
        y_max: 0.5,
        ..defaults()
    };
    for dt in PERIODS {
        let trace = drive(&pi(config), dt, &constant(2.0, 80));
        let reference = reference_integral(config, dt, 2.0, 80);
        assert_follows_reference(&trace, &reference, "equal limits");
        assert_close(trace[79].integral, 0.3, "settled");
        assert!(trace.iter().all(|frame| frame.y == 0.5));
    }
}

/// A direct-acting controller negates the error and nothing else: with the setpoint 2 below the
/// measurement it is the reverse-acting run bit for bit, at its limit and settled.
#[test]
fn direct_acting_controller_is_its_mirror_bit_for_bit() {
    let direct = pi(ControllerConfig {
        reverse_acting: false,
        ..defaults()
    });
    for dt in PERIODS {
        let mirrored = drive(&direct, dt, &constant(-2.0, 60));
        let reverse = drive(&pi(defaults()), dt, &constant(2.0, 60));
        for (frame, (got, want)) in mirrored.iter().zip(&reverse).enumerate() {
            assert_eq!(got.integral.to_bits(), want.integral.to_bits(), "{frame}");
            assert_eq!(got.y.to_bits(), want.y.to_bits(), "frame {frame}");
        }
        assert!(mirrored.iter().all(|frame| frame.y == 1.0));
        assert_close(mirrored[59].integral, SETTLED, "settled");
    }
}

/// What the step integrates, with no limit in reach: the interval after frame `n` takes the error of
/// frame `n`, `xI(n+1) = xI(n) + (k/Ti) * e(n) * (t(n+1) - t(n))`. Uneven frames and a changing error
/// tell that from crediting each error to the interval before its frame, as the explicit step did.
#[test]
fn unlimited_step_credits_each_error_to_the_interval_after_its_frame() {
    let config = ControllerConfig {
        y_min: -1e9,
        y_max: 1e9,
        ..defaults()
    };
    let times = [0.0, 0.25, 1.0, 1.125, 3.0];
    let errors = [1.0, 2.0, -3.0, 5.0, 0.5];
    let frames: Vec<(f64, bool)> = errors.iter().map(|error| (*error, false)).collect();
    let trace = drive_at(&pi(config), &times, &frames);
    // (k/Ti) = 2: 2*1*0.25, then 2*2*0.75, then 2*(-3)*0.125, then 2*5*1.875.
    let held = [0.0, 0.5, 3.5, 2.75, 21.5];
    for ((frame, want), error) in trace.iter().zip(held).zip(errors) {
        assert_eq!(frame.integral, want, "these sums are exact in binary");
        assert_eq!(frame.y, error + want, "beside the frame's own error");
    }
}

/// Uneven frames give the same integral as even ones at the times they share. The explicit step's
/// factor over a cycle of 0.25 s and 1.5 s was `(1 - 5/9) * (1 - 10/3) = -1.04`, though the mean
/// period was inside its bound, and the output left its limit.
#[test]
fn uneven_frames_reach_the_state_of_even_ones() {
    let mut times = vec![0.0];
    for frame in 1..400usize {
        let dt = if !frame.is_multiple_of(2) { 0.25 } else { 1.5 };
        times.push(times[frame - 1] + dt);
    }
    let trace = drive_at(&pi(defaults()), &times, &constant(2.0, 400));
    let reference = reference_integral_at(defaults(), &times, &[2.0; 400]);
    assert_follows_reference(&trace, &reference, "uneven frames");
    assert!(trace.iter().all(|frame| frame.y == 1.0));
    let even = drive(&pi(defaults()), 1.75, &constant(2.0, 200));
    for (cycle, frame) in even.iter().enumerate().take(199) {
        assert_close(trace[2 * cycle].integral, frame.integral, "a whole cycle");
    }
    assert_close(trace[399].integral, SETTLED, "settled");
}

/// The derivative filter moves toward the error by `1 - exp(-dt/(Td/Nd))` of the distance, so it
/// gets there monotonically and without changing sign at any frame period. In PD mode (word 0 is
/// the filter) after an error step from 2 to 0.5, with `Td/Nd = 0.01 s`. The first step after the
/// error moves tells at every ratio but the largest two, where nothing of the distance is left.
#[test]
fn derivative_filter_state_approaches_the_error_monotonically_at_any_frame_period() {
    let config = ControllerConfig {
        controller_type: SimpleController::Pd,
        y_min: -1e12,
        y_max: 1e12,
        ..defaults()
    };
    let time_constant = config.td / config.nd;
    for ratio in [0.5, 1.0, 2.0, 10.0, 1e3, 1e9] {
        let mut frames = constant(2.0, 3);
        frames.extend(constant(0.5, 40));
        // Frame 3 is the first with the error of 0.5, which acts from there on.
        let trace = drive(&pi(config), ratio * time_constant, &frames);
        let distances: Vec<f64> = trace[3..].iter().map(|f| f.integral - 0.5).collect();
        assert_eq!(distances[0], 1.5, "the filter starts on the first error");
        let factor = exp(-ratio);
        for pair in distances.windows(2) {
            assert_close(pair[1], pair[0] * factor, &format!("ratio {ratio}"));
            assert!(
                pair[1] >= 0.0 && pair[1] <= pair[0],
                "ratio {ratio}: {pair:?}"
            );
        }
    }
}
