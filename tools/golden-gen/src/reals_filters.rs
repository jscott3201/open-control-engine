//! Tier-A oracles for `CDL.Reals.Derivative` and `CDL.Reals.LimitSlewRate`.
//!
//! Both solve the Buildings equations at the pin for inputs that hold each frame's value until the
//! next frame (`docs/design/block-wise-hold.md`, issue #1213). `Reals/Derivative.mo`:
//! `T_nonZero = max(T, 100*eps)`, `der(x) = (u-x)/T_nonZero`, `y = (k/T_nonZero)*(u-x)`, with the
//! gain `k` and time constant `T` as **RealInput connectors** (declaration order `k, T, u`) and the
//! initial equation `x = if |k| < eps then u else u - T*y_start/k` (raw `T`).
//! `Reals/LimitSlewRate.mo`: `der(y)` is `(u-y)/Td` limited to the two slew rates while `enable` is
//! true, and `y = u` otherwise. The solution over one interval is in `held_lag`. No `oce-*` code is
//! imported or called.
//!
//! The `time_varying_gain_and_time_constant` scenario is the oracle-diff golden for the
//! 2026-07-06 closeout divergence fix: the engine previously froze `k`/`T` as build-time
//! parameters (arity 1), making dynamically-wired gains unrepresentable.

use crate::held_lag::{MATH_LIBRARY, lag, rate_limited_lag};
use crate::oracle::{Golden, InputSeries, Sample, ValueKind};

const EPS: f64 = 1e-15;
const MIN_PARAM: f64 = 100.0 * EPS;

fn r(x: f64) -> Sample {
    Sample::Real(x)
}

fn input_r(name: &'static str, values: impl IntoIterator<Item = f64>) -> InputSeries {
    InputSeries::new(name, ValueKind::Real, values.into_iter().map(r).collect())
}

fn t_non_zero(t: f64) -> f64 {
    // Raw max is oracle-safe only while no golden drives a NaN T: the ENGINE floors a NaN T
    // deterministically via its det_max helper, which raw f64::max does not guarantee for
    // signaling NaN on aarch64. Re-derive that branch independently (NaN drops to MIN_PARAM)
    // before adding any non-finite-T golden.
    t.max(MIN_PARAM)
}

fn x_for_start(u: f64, k: f64, t: f64, y_start: f64) -> f64 {
    if k.abs() < EPS {
        u
    } else {
        u - t * y_start / k
    }
}

/// The solution at each frame: `x` starts from the initial equation and follows the `u` and the
/// `T_nonZero` of the frame that starts each interval; `y` is taken from it with the frame's own
/// `k`, `T` and `u`.
fn derivative_outputs(
    time: &[f64],
    k: &[f64],
    t_const: &[f64],
    u: &[f64],
    y_start: f64,
) -> Vec<Sample> {
    assert_eq!(time.len(), k.len());
    assert_eq!(time.len(), t_const.len());
    assert_eq!(time.len(), u.len());

    let mut x = x_for_start(u[0], k[0], t_const[0], y_start);
    (0..time.len())
        .map(|n| {
            if n > 0 {
                let time_constants = (time[n] - time[n - 1]) / t_non_zero(t_const[n - 1]);
                x = lag(x, u[n - 1], time_constants);
            }
            r((k[n] / t_non_zero(t_const[n])) * (u[n] - x))
        })
        .collect()
}

/// Build the Derivative and LimitSlewRate goldens.
pub fn goldens() -> Vec<Golden> {
    vec![
        constant_gain_filter(),
        time_varying_gain_and_time_constant(),
        rising_saturation(),
        falling_saturation(),
        lag_non_uniform_grid(),
        disabled_passthrough(),
    ]
}

/// The solution at each frame: `y` starts at `u` and, while enabled, follows the `u` of the frame
/// that starts each interval. Disabled, `y = u`.
fn limit_slew_rate_outputs(
    time: &[f64],
    u: &[f64],
    rising: f64,
    falling: f64,
    td: f64,
    enable: bool,
) -> Vec<Sample> {
    assert_eq!(time.len(), u.len());
    let mut y = u[0];
    (0..time.len())
        .map(|n| {
            if !enable {
                y = u[n];
            } else if n > 0 {
                let h = time[n] - time[n - 1];
                y = rate_limited_lag(y, u[n - 1], td, h, falling, rising);
            }
            r(y)
        })
        .collect()
}

/// At the rising rate, then across the switch into the lag within one interval.
fn rising_saturation() -> Golden {
    let time = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let u = [0.0, 10.0, 10.0, 3.0, 3.0];
    let y = limit_slew_rate_outputs(&time, &u, 1.0, -0.5, 0.2, true);
    Golden::new(
        "CDL.Reals.LimitSlewRate",
        "y",
        ValueKind::Real,
        time,
        y,
        "raisingSlewRate=1.0, fallingSlewRate=-0.5, Td=0.2, enable=true; u=[0,10,10,3,3]",
        "Buildings CDL.Reals.LimitSlewRate.mo solved with u held between frames; y(0)=u(0); y(1)=0, since u(0)=0 is held; y(2)=1 and y(3)=2 at the rising rate; toward u=3 the rate holds for 0.8 s and the lag for one time constant, so y(4)=3-0.2*exp(-1)",
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_scenario("rising_saturation")
    .with_inputs(vec![input_r("u", u)])
}

/// The falling rate under asymmetric slew-rate bounds.
fn falling_saturation() -> Golden {
    let time = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let u = [5.0, -5.0, -5.0, -5.0, -5.0];
    let y = limit_slew_rate_outputs(&time, &u, 0.5, -1.0, 0.2, true);
    Golden::new(
        "CDL.Reals.LimitSlewRate",
        "y",
        ValueKind::Real,
        time,
        y,
        "raisingSlewRate=0.5, fallingSlewRate=-1.0, Td=0.2, enable=true; u=[5,-5,-5,-5,-5]",
        "Buildings CDL.Reals.LimitSlewRate.mo solved with u held between frames; y(0)=u(0); y(1)=5, since u(0)=5 is held; then -1 per second at the falling rate: y=4,3,2",
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_scenario("falling_saturation")
    .with_inputs(vec![input_r("u", u)])
}

/// The lag alone on a non-uniform, non-dyadic time grid.
fn lag_non_uniform_grid() -> Golden {
    let time = vec![0.0, 0.1, 0.3, 0.7];
    let u = [0.2, 0.9, -0.4, 0.6];
    let y = limit_slew_rate_outputs(&time, &u, 100.0, -100.0, 0.5, true);
    Golden::new(
        "CDL.Reals.LimitSlewRate",
        "y",
        ValueKind::Real,
        time,
        y,
        "raisingSlewRate=100.0, fallingSlewRate=-100.0, Td=0.5, enable=true; non-uniform t=[0,0.1,0.3,0.7]; u=[0.2,0.9,-0.4,0.6]",
        "Buildings CDL.Reals.LimitSlewRate.mo solved with u held between frames; the rates are never reached, so each interval is y+(u-y)*(1-exp(-h/0.5)) with the u of its start",
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_scenario("lag_non_uniform_grid")
    .with_inputs(vec![input_r("u", u)])
}

/// Disabled mode passthrough at every tick.
fn disabled_passthrough() -> Golden {
    let time = vec![0.0, 1.0, 2.0, 3.0];
    let u = [0.0, 5.0, -3.0, 7.0];
    let y = limit_slew_rate_outputs(&time, &u, 1.0, -1.0, 0.5, false);
    Golden::new(
        "CDL.Reals.LimitSlewRate",
        "y",
        ValueKind::Real,
        time,
        y,
        "raisingSlewRate=1.0, fallingSlewRate=-1.0, Td=0.5, enable=false; u=[0,5,-3,7]",
        "Buildings CDL.Reals.LimitSlewRate.mo; disabled, y=u at every frame",
    )
    .with_scenario("disabled_passthrough")
    .with_inputs(vec![input_r("u", u)])
}

fn constant_gain_filter() -> Golden {
    let time = vec![0.0, 0.5, 1.0, 1.5, 2.0];
    let k = [2.0; 5];
    let t_const = [1.0; 5];
    let u = [1.0, 2.0, 2.0, 0.5, 0.5];
    let y = derivative_outputs(&time, &k, &t_const, &u, 0.25);

    Golden::new(
        "CDL.Reals.Derivative",
        "y",
        ValueKind::Real,
        time,
        y,
        "constant k=2, T=1 wired as inputs; y_start=0.25; dt=0.5 grid; initial x = u - T*y_start/k = 0.875, then x follows u up to 2 and down to 0.5",
        "Buildings Reals/Derivative.mo (k, T are RealInputs) solved with its inputs held between frames: x starts at u - T*y_start/k (raw T) and moves by (u-x)*(1-exp(-h/T_nonZero)) over an interval, with the u and T of its start; y=(k/T_nonZero)*(u-x) with the frame's own k, T and u; T_nonZero=max(T,100*eps)",
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_inputs(vec![
        input_r("k", k),
        input_r("T", t_const),
        input_r("u", u),
    ])
}

fn time_varying_gain_and_time_constant() -> Golden {
    let time = vec![0.0, 0.1, 0.2, 0.3, 0.4, 0.5];
    let k = [1.0, 1.0, 2.5, 2.5, 0.0, 1.0];
    let t_const = [0.5, 0.5, 0.5, 0.25, 0.25, 0.25];
    let u = [0.0, 1.0, 1.0, 1.0, 1.0, -1.0];
    let y = derivative_outputs(&time, &k, &t_const, &u, 0.0);

    Golden::new(
        "CDL.Reals.Derivative",
        "y",
        ValueKind::Real,
        time,
        y,
        "k steps 1 -> 2.5 -> 0 -> 1 and T steps 0.5 -> 0.25 mid-run while u steps 0 -> 1 -> -1; a same-tick k/T change scales y immediately (feedthrough) with no state re-initialization; k=0 row emits exactly 0",
        "Buildings Reals/Derivative.mo (k, T are RealInputs, PIDWithAutotuning wiring) solved with its inputs held between frames: y=(k/T_nonZero)*(u-x) with the frame's own k, T and u; x moves by (u-x)*(1-exp(-h/T_nonZero)) over an interval, with the u and T of its start",
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_scenario("time_varying_gain_and_time_constant")
    .with_inputs(vec![
        input_r("k", k),
        input_r("T", t_const),
        input_r("u", u),
    ])
}
