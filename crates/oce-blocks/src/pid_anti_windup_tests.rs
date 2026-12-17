//! What the anti-windup term of `CDL.Reals.PID` and `PIDWithReset` does against the frame period
//! (issue #1132, `docs/design/pid-anti-windup-discretisation.md`).
//!
//! The integral state advances by a forward-Euler step whose slope holds the back-calculation term,
//! so while the output is limited each frame maps the state about a fixed point with the factor
//! `1 - dt/(Ti*Ni)`. That map contracts for `dt < 2*Ti*Ni` and expands past it; the continuous
//! model the block is taken from has no such limit. These tests record what the block does today on
//! both sides. A test whose rustdoc says it **pins a defect** asserts behaviour the continuous model
//! does not have: the change that makes the step stable at any frame period flips it. The tests
//! inside the bound hold the explicit map's values frame by frame as well, so they move with the
//! step too; what they assert of the settled state and the output survives it.
//!
//! Expected values come from the closed form of the limited recurrence (an affine map about the
//! fixed point of whichever limit is active, [`reference_integral`]), written in another arithmetic
//! form than the block's and compared to a relative tolerance, never recorded from the block.

use oce_model::{SimpleController, Value};

use super::{Block, Ctx, NoopDiagnostics, Pid, PidWithReset};
use crate::pid::ControllerConfig;

/// The Buildings defaults: PI, `k = 1`, `Ti = 0.5 s`, `Ni = 0.9`, limits `[0, 1]`.
/// `Ti*Ni = 0.45 s`, so the stability bound `2*Ti*Ni` is 0.9 s.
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

/// One frame: the output it emitted and the integral state its update stored.
#[derive(Clone, Copy, Debug)]
struct Frame {
    y: f64,
    integral: f64,
}

/// Run frames `dt` seconds apart from the initial state, with `u_m = 0` and `u_s` the frame's
/// error; a block with a `trigger` input reads the frame's Boolean.
fn drive(block: &dyn Block, dt: f64, frames: &[(f64, bool)]) -> Vec<Frame> {
    let with_trigger = block.signature().inputs.len() == 3;
    let mut region = vec![0u64; block.state_len()];
    block.init_state(&mut region, &oce_model::ParamTable::default());
    let mut out = Vec::with_capacity(frames.len());
    for (index, &(error, trigger)) in frames.iter().enumerate() {
        let mut inputs = vec![Value::Real(error), Value::Real(0.0)];
        if with_trigger {
            inputs.push(Value::Boolean(trigger));
        }
        let diag = NoopDiagnostics;
        let cx = Ctx::new(index as f64 * dt, &diag);
        let mut y = None;
        block.emit_from_state(&cx, &inputs, &region, &mut |_, value| y = Some(value));
        block.update_state(&cx, &inputs, &mut region);
        let Some(Value::Real(y)) = y else {
            panic!("the controller emits one Real, got {y:?}");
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

/// The integral state after each frame of a PI with the given error on each frame, from the closed
/// form: with the unlimited output above `yMax` (below `yMin`) the state moves about the fixed
/// point `yMax - k*e + k*Ni*e` (`yMin - ...`) by the factor `1 - dt/(Ti*Ni)`; between the limits it
/// gains `k*e*dt/Ti`. Frame 0 takes no step.
fn reference_integral_for(config: ControllerConfig, dt: f64, errors: &[f64]) -> Vec<f64> {
    let factor = 1.0 - dt / (config.ti * config.ni);
    let mut integral = config.xi_start;
    errors
        .iter()
        .enumerate()
        .map(|(frame, &error)| {
            let proportional = config.k * error;
            let fixed_point = |limit: f64| limit - proportional + config.k * config.ni * error;
            if frame > 0 {
                let unlimited = proportional + integral;
                integral = if unlimited > config.y_max {
                    fixed_point(config.y_max) + factor * (integral - fixed_point(config.y_max))
                } else if unlimited < config.y_min {
                    fixed_point(config.y_min) + factor * (integral - fixed_point(config.y_min))
                } else {
                    integral + proportional * dt / config.ti
                };
            }
            integral
        })
        .collect()
}

/// [`reference_integral_for`] under a constant error.
fn reference_integral(config: ControllerConfig, dt: f64, error: f64, frames: usize) -> Vec<f64> {
    reference_integral_for(config, dt, &vec![error; frames])
}

fn assert_close(got: f64, want: f64, what: &str) {
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= 1e-9 * scale,
        "{what}: got {got}, want {want}"
    );
}

fn assert_follows_reference(trace: &[Frame], reference: &[f64], what: &str) {
    assert_eq!(trace.len(), reference.len());
    for (frame, (got, want)) in trace.iter().zip(reference).enumerate() {
        assert_close(got.integral, *want, &format!("{what}, frame {frame}"));
    }
}

/// With `k*e = 2` and the default limits the high-limit fixed point is `1 - 2 + 0.9*2 = 0.8`.
const FIXED_POINT: f64 = 0.8;

#[test]
fn saturated_integral_converges_monotonically_at_half_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 0.5 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 60));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 60), "0.5x");
    for pair in trace.windows(2) {
        assert!(
            pair[0].integral <= pair[1].integral + 1e-12 && pair[1].integral <= FIXED_POINT + 1e-12,
            "the state rises to the fixed point without passing it: {pair:?}"
        );
    }
    // The factor is 1/2: after n steps the distance is 0.8 / 2^n.
    assert_close(trace[1].integral, 0.4, "one step");
    assert_close(trace[59].integral, FIXED_POINT, "settled");
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

#[test]
fn saturated_integral_lands_on_its_fixed_point_in_one_frame_at_the_anti_windup_time_constant() {
    let config = slow();
    let trace = drive(&pi(config), SLOW_TIME_CONSTANT, &constant(2.0, 20));
    assert_eq!(trace[0].integral, 0.0, "frame 0 takes no step");
    for frame in &trace[1..] {
        assert_close(frame.integral, FIXED_POINT, "the factor is 0");
    }
    assert!(trace.iter().all(|frame| frame.y == 1.0));
}

/// **Pins a defect (issue #1132).** At exactly `dt = 2*Ti*Ni` the factor is -1: the state alternates
/// between 0 and twice its fixed point for as long as the output is limited and never settles. The
/// continuous model settles at the fixed point with time constant `Ti*Ni`.
#[test]
fn saturated_integral_alternates_without_decay_at_twice_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 2.0 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 400));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 400), "2x");
    for (index, frame) in trace.iter().enumerate() {
        let want = if index.is_multiple_of(2) {
            0.0
        } else {
            2.0 * FIXED_POINT
        };
        assert_close(frame.integral, want, "alternation");
        // The output hides it: both values keep the unlimited output above `yMax`.
        assert_eq!(frame.y, 1.0);
    }
}

/// **Pins a defect (issue #1132).** At `dt = 10*Ti*Ni` the factor is -9. The state leaves the
/// high-limit region on the second step, lands below the low limit, and from then on each frame
/// multiplies its distance from the active limit's fixed point by -9: the magnitude grows every
/// frame and the output flips between `yMax` and `yMin` under a constant error. The continuous
/// model holds `y = yMax`.
#[test]
fn saturated_integral_grows_each_frame_at_ten_times_the_anti_windup_time_constant() {
    let config = slow();
    let dt = 10.0 * SLOW_TIME_CONSTANT;
    let trace = drive(&pi(config), dt, &constant(2.0, 60));
    assert_follows_reference(&trace, &reference_integral(config, dt, 2.0, 60), "10x");
    // 0, then 0.8 - 0.8 * (-9) = 8, then 0.8 + (-9) * (8 - 0.8) = -64, then about the low fixed
    // point -0.2: -0.2 + (-9) * (-64 + 0.2) = 574.
    assert_close(trace[1].integral, 8.0, "first step");
    assert_close(trace[2].integral, -64.0, "second step");
    assert_close(trace[3].integral, 574.0, "third step");
    for pair in trace[1..].windows(2) {
        assert!(
            pair[1].integral.abs() > 7.0 * pair[0].integral.abs(),
            "the magnitude grows eight- to ninefold a frame: {pair:?}"
        );
        assert!(pair[0].integral * pair[1].integral < 0.0, "the sign flips");
    }
    assert!(trace[59].integral.abs() > 1e50);
    // The output of frame n reads the state stored by frame n - 1.
    assert_eq!([trace[0].y, trace[1].y, trace[2].y], [1.0, 1.0, 1.0]);
    for (index, frame) in trace.iter().enumerate().skip(3) {
        let want = if index.is_multiple_of(2) { 1.0 } else { 0.0 };
        assert_eq!(frame.y, want, "frame {index} flips to the other limit");
    }
}

/// The measured bound. While the output stays limited, the distance from the fixed point is
/// multiplied each frame by `1 - dt/(Ti*Ni)` whatever the gain: by -0.9 at `dt = 1.9*Ti*Ni`
/// (contracting) and by -1.1 at `dt = 2.1*Ti*Ni` (expanding), so the map changes from stable to
/// unstable at `dt = 2*Ti*Ni`. The expanding half **pins a defect (issue #1132)**.
#[test]
fn saturated_step_factor_crosses_minus_one_at_twice_ti_times_ni_for_any_gain() {
    for k in [0.1, 1.0, 10.0] {
        let config = ControllerConfig { k, ..slow() };
        // `k*e = 2` keeps the proportional term, and so the fixed point 0.8, the same.
        let error = 2.0 / k;
        for (ratio, factor) in [(1.9, -0.9), (2.1, -1.1)] {
            let dt = ratio * SLOW_TIME_CONSTANT;
            // Eight steps: at 2.1x the ninth takes the unlimited output below `yMax`.
            let trace = drive(&pi(config), dt, &constant(error, 9));
            let mut distance = -FIXED_POINT;
            for frame in &trace[1..] {
                distance *= factor;
                assert_close(
                    frame.integral,
                    FIXED_POINT + distance,
                    &format!("k = {k}, {ratio}x"),
                );
                assert_eq!(frame.y, 1.0);
            }
        }
        let settled = drive(&pi(config), 1.9 * SLOW_TIME_CONSTANT, &constant(error, 400));
        assert_close(settled[399].integral, FIXED_POINT, "1.9x settles");
    }
}

#[test]
fn default_tuning_settles_at_quarter_and_half_second_frames() {
    for dt in [0.25, 0.5] {
        let trace = drive(&pi(defaults()), dt, &constant(2.0, 80));
        assert_follows_reference(
            &trace,
            &reference_integral(defaults(), dt, 2.0, 80),
            "defaults",
        );
        assert_close(trace[79].integral, FIXED_POINT, "settled");
        assert!(trace.iter().all(|frame| frame.y == 1.0));
        assert!(trace.iter().all(|frame| frame.integral.abs() < 1.0));
    }
}

/// **Pins a defect (issue #1132).** The defaults at a 1 s frame are past the 0.9 s bound (the
/// factor is `1 - 1/0.45`, about -1.22). The state swings out of the high-limit region into the
/// band between the limits, where a frame adds `k*e*dt/Ti = 4`, so it stays bounded but never
/// settles, and on the frames where it has swung low the output drops from `yMax` under a constant
/// error of 2. The continuous model holds `y = 1` and settles the state at 0.8.
#[test]
fn default_tuning_never_settles_and_dips_the_output_at_one_second_frames() {
    let trace = drive(&pi(defaults()), 1.0, &constant(2.0, 5000));
    // An expanding map also multiplies the rounding difference between two arithmetic forms each
    // frame (the closed form is 1e-9 away by frame 108), so the reference is held for 30 frames.
    assert_follows_reference(
        &trace[..30],
        &reference_integral(defaults(), 1.0, 2.0, 30),
        "defaults at 1 s",
    );
    // 0, then 0.8 * (1 + 11/9), then 0.8 - (11/9) * (0.8 * 11/9).
    assert_close(trace[1].integral, 16.0 / 9.0, "first step");
    assert_close(trace[2].integral, 0.8 - 0.8 * 121.0 / 81.0, "second step");
    assert!(
        trace
            .iter()
            .all(|frame| (-2.0..=3.0).contains(&frame.integral)),
        "the state stays bounded"
    );
    for pair in trace[4000..].windows(2) {
        assert!(
            (pair[1].integral - pair[0].integral).abs() > 1.0,
            "and still moves by more than the limiter's span each frame: {pair:?}"
        );
    }
    // Frame 7 is the first whose output leaves the limit: 2 + (-1.8668...) = 0.1332...
    assert!(trace[..7].iter().all(|frame| frame.y == 1.0));
    assert!(trace[7].y > 0.13 && trace[7].y < 0.14, "got {}", trace[7].y);
    let dips = trace[4000..].iter().filter(|frame| frame.y < 1.0).count();
    assert!(dips > 100, "the dips do not die out: {dips} in 1000 frames");
}

/// **Pins a defect (issue #1132).** The defaults at a 2 s frame: the factor is `1 - 2/0.45`, about
/// -3.44. The state grows without bound and, from frame 3, the output flips between `yMax` and
/// `yMin` every frame under a constant error of 2. The continuous model holds `y = 1`.
#[test]
fn default_tuning_diverges_and_flips_the_output_between_its_limits_at_two_second_frames() {
    let trace = drive(&pi(defaults()), 2.0, &constant(2.0, 60));
    assert_follows_reference(
        &trace,
        &reference_integral(defaults(), 2.0, 2.0, 60),
        "defaults at 2 s",
    );
    // 0.8 * (1 + 31/9) = 32/9.
    assert_close(trace[1].integral, 32.0 / 9.0, "first step");
    for pair in trace[1..].windows(2) {
        assert!(pair[1].integral.abs() > 2.0 * pair[0].integral.abs());
        assert!(pair[0].integral * pair[1].integral < 0.0);
    }
    assert!(trace[59].integral.abs() > 1e25);
    assert_eq!([trace[0].y, trace[1].y, trace[2].y], [1.0, 1.0, 1.0]);
    for (index, frame) in trace.iter().enumerate().skip(3) {
        let want = if index.is_multiple_of(2) { 1.0 } else { 0.0 };
        assert_eq!(frame.y, want, "frame {index}");
    }
}

/// **Pins a defect (issue #1132).** The low limit behaves the same way: a constant error of -1 holds
/// the continuous model at `yMin`; at a 2 s frame the state grows about the low limit's fixed point
/// (`0 + 1 - 0.9 = 0.1`), crosses to the high limit's on the fourth step, and the output flips
/// between the limits from then on.
#[test]
fn low_limit_saturation_diverges_and_flips_the_output() {
    let trace = drive(&pi(defaults()), 2.0, &constant(-1.0, 60));
    assert_follows_reference(
        &trace,
        &reference_integral(defaults(), 2.0, -1.0, 60),
        "low limit",
    );
    // 0.1 * (1 + 31/9) = 4/9.
    assert_close(trace[1].integral, 4.0 / 9.0, "first step");
    for pair in trace[1..].windows(2) {
        assert!(pair[1].integral.abs() > 2.0 * pair[0].integral.abs());
    }
    assert!(trace[59].integral.abs() > 1e25);
    assert!(trace[..4].iter().all(|frame| frame.y == 0.0));
    for (index, frame) in trace.iter().enumerate().skip(4) {
        let want = if index.is_multiple_of(2) { 1.0 } else { 0.0 };
        assert_eq!(frame.y, want, "frame {index}");
    }
}

/// **Pins a defect (issue #1132).** Growth by about 3.44 a frame passes `f64::MAX` after
/// `ln(1.8e308) / ln(31/9)`, about 574, frames (19 minutes at a 2 s frame). The state then holds an
/// infinity, the next step subtracts two infinities, and the block emits NaN from there on: the
/// reference equations have no trap (the module's header), and checked execution refuses the frame
/// instead (`oce-api`'s `pid_anti_windup_frame_period.rs`).
#[test]
fn diverged_integral_overflows_and_the_output_becomes_nan() {
    let trace = drive(&pi(defaults()), 2.0, &constant(2.0, 600));
    let first_non_finite = trace
        .iter()
        .position(|frame| !frame.integral.is_finite())
        .expect("the state overflows within 600 frames");
    assert!(
        (570..=580).contains(&first_non_finite),
        "got frame {first_non_finite}"
    );
    assert!(trace[..first_non_finite].iter().all(|f| f.y.is_finite()));
    assert!(
        trace[first_non_finite + 2..]
            .iter()
            .all(|frame| frame.y.is_nan() && frame.integral.is_nan()),
        "NaN is absorbing"
    );
}

/// **Pins a defect (issue #1132).** Once the state has grown, removing the error does not bring the
/// controller back: the state alone keeps the unlimited output outside the limits, so the same
/// expanding map keeps acting on it. The continuous model unwinds to `y = 0` within a few
/// `Ti*Ni`.
#[test]
fn diverged_integral_keeps_growing_after_the_error_returns_to_zero() {
    let mut frames = constant(2.0, 10);
    frames.extend(constant(0.0, 30));
    let trace = drive(&pi(defaults()), 2.0, &frames);
    for pair in trace[10..].windows(2) {
        assert!(pair[1].integral.abs() > 3.0 * pair[0].integral.abs());
    }
    for (index, frame) in trace.iter().enumerate().skip(10) {
        let want = if index.is_multiple_of(2) { 1.0 } else { 0.0 };
        assert_eq!(frame.y, want, "frame {index}, error 0");
    }
}

/// **Pins a defect (issue #1132).** At a 1 s frame the state stays bounded, so removing the error
/// does release the limit, but the output then holds wherever the swing left the state: after ten
/// frames of error, 1, 0, 1 and then 0.445 for good (the closed form's value; the state is caught
/// between the limits, where a zero error moves nothing). The continuous model releases to 0.8.
#[test]
fn released_output_holds_where_the_swing_left_it_at_one_second_frames() {
    let mut frames = constant(2.0, 10);
    frames.extend(constant(0.0, 30));
    let errors: Vec<f64> = frames.iter().map(|frame| frame.0).collect();
    let trace = drive(&pi(defaults()), 1.0, &frames);
    let reference = reference_integral_for(defaults(), 1.0, &errors);
    assert_follows_reference(&trace, &reference, "release at 1 s");
    assert_eq!([trace[10].y, trace[11].y, trace[12].y], [1.0, 0.0, 1.0]);
    for frame in &trace[13..] {
        assert_close(frame.y, reference[39], "y = 0 + xI, held");
        assert!(frame.y > 0.44 && frame.y < 0.45, "got {}", frame.y);
    }
}

/// The same error history at a 0.25 s frame, inside the bound: the state settles while the error is
/// held and the output follows the error back down once it is removed (with `e = 0` and no
/// limiting the integral simply holds).
#[test]
fn settled_integral_releases_the_limit_when_the_error_returns_to_zero() {
    let mut frames = constant(2.0, 80);
    frames.extend(constant(0.0, 20));
    let trace = drive(&pi(defaults()), 0.25, &frames);
    assert_close(trace[79].integral, FIXED_POINT, "settled under the error");
    for frame in &trace[80..] {
        assert_close(frame.y, FIXED_POINT, "y = 0 + xI, inside the limits");
        assert_close(frame.integral, FIXED_POINT, "the integral holds");
    }
}

/// **Pins a defect (issue #1132).** `PIDWithReset` shares the update. A reset re-seats the state at
/// `y_reset - k*e` (here `0 - 2`) on its frame, without a step, and the growth starts again from
/// there on the next frame.
#[test]
fn reset_reseats_a_diverged_integral_and_the_growth_resumes() {
    let block = PidWithReset { config: defaults() };
    let mut frames = constant(2.0, 30);
    frames[10].1 = true;
    let trace = drive(&block, 2.0, &frames);
    let free = reference_integral(defaults(), 2.0, 2.0, 10);
    assert_follows_reference(&trace[..10], &free, "before the reset");
    assert!(trace[9].integral.abs() > 1e4);
    assert_eq!(
        trace[10].integral, -2.0,
        "the reset frame stores y_reset - P"
    );
    assert_eq!(trace[10].y, 0.0, "and emits the reset output");
    // From -2 the unlimited output is 0: one frame between the limits (+ k*e*dt/Ti = 8), then the
    // high-limit map again.
    assert_close(trace[11].integral, 6.0, "first step after the reset");
    for pair in trace[11..].windows(2) {
        assert!(pair[1].integral.abs() > 2.0 * pair[0].integral.abs());
    }
    assert!(trace[29].integral.abs() > 1e8);
}

/// **Pins a defect (issue #1132).** The derivative term does not change the integral's map: in PID
/// mode under a constant error the derivative output is zero after its first frames and the state
/// grows as in PI mode.
#[test]
fn integral_diverges_in_pid_mode_as_in_pi_mode() {
    let config = ControllerConfig {
        controller_type: SimpleController::Pid,
        ..defaults()
    };
    let trace = drive(&pi(config), 2.0, &constant(2.0, 60));
    for pair in trace[2..].windows(2) {
        assert!(pair[1].integral.abs() > 2.0 * pair[0].integral.abs());
        assert!(pair[0].integral * pair[1].integral < 0.0);
    }
    assert!(trace[59].integral.abs() > 1e25);
    assert!(trace[3..].windows(2).all(|pair| pair[0].y != pair[1].y));
}

/// The derivative filter has no such bound. Its step is implicit, `x' = (x + a*e) / (1 + a)` with
/// `a = dt/(Td/Nd)`, so the distance from the error is divided by `1 + a` each frame: it shrinks
/// monotonically, without changing sign, at any frame period. In PD mode (state words: the clock,
/// then the filter) after an error step from 2 to 0.5 with `Td/Nd = 0.01 s`.
#[test]
fn derivative_filter_state_approaches_the_error_monotonically_at_any_frame_period() {
    let config = ControllerConfig {
        controller_type: SimpleController::Pd,
        y_min: -1e12,
        y_max: 1e12,
        ..defaults()
    };
    let block = pi(config);
    let time_constant = config.td / config.nd;
    for ratio in [0.5, 1.0, 2.0, 10.0, 1e3, 1e9] {
        let dt = ratio * time_constant;
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &oce_model::ParamTable::default());
        let mut distances = Vec::new();
        for index in 0..40 {
            let error = if index < 3 { 2.0 } else { 0.5 };
            let inputs = [Value::Real(error), Value::Real(0.0)];
            let diag = NoopDiagnostics;
            let cx = Ctx::new(f64::from(index) * dt, &diag);
            block.update_state(&cx, &inputs, &mut region);
            if index >= 2 {
                distances.push(f64::from_bits(region[1]) - 0.5);
            }
        }
        assert_close(distances[0], 1.5, "the filter starts on the first error");
        for pair in distances.windows(2) {
            assert_close(pair[1], pair[0] / (1.0 + ratio), &format!("ratio {ratio}"));
            assert!(
                pair[1] >= 0.0 && pair[1] <= pair[0],
                "ratio {ratio}: {pair:?}"
            );
        }
    }
}
