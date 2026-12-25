//! Reference traces for base `CDL.Reals.Ramp`.
//!
//! These goldens solve the source `Ramp.mo` equations for a `u` and an `active` that hold each
//! frame's value until the next frame (`docs/design/block-wise-hold.md`, issue #1213). The solution
//! over one interval is `held_lag`'s, shared with `LimitSlewRate`. They keep this base block
//! separate from `Sources.Ramp`.

use crate::held_lag::{MATH_LIBRARY, rate_limited_lag};
use crate::oracle::{Golden, InputSeries, Sample, ValueKind};

fn r(x: f64) -> Sample {
    Sample::Real(x)
}

fn b(x: bool) -> Sample {
    Sample::Boolean(x)
}

fn input_r(name: &'static str, values: impl IntoIterator<Item = f64>) -> InputSeries {
    InputSeries::new(name, ValueKind::Real, values.into_iter().map(r).collect())
}

fn input_b(name: &'static str, values: impl IntoIterator<Item = bool>) -> InputSeries {
    InputSeries::new(
        name,
        ValueKind::Boolean,
        values.into_iter().map(b).collect(),
    )
}

/// Build base Ramp goldens.
pub fn goldens() -> Vec<Golden> {
    vec![
        ramp_golden(
            "inactive_passthrough",
            RampOracle {
                raising_slew_rate: 2.0,
                falling_slew_rate: -2.0,
                td: 1.0,
            },
            vec![0.0, 1.0, 2.0, 3.0],
            &[1.0, 3.0, -9.0, -8.0],
            &[true, true, false, false],
            "scenario=inactive_passthrough; raisingSlewRate=2, fallingSlewRate=-2, Td=1; active=[true,true,false,false]",
            "while inactive, Ramp emits current u directly while the internal limited state holds",
        ),
        ramp_golden(
            "active_reinitialize",
            RampOracle {
                raising_slew_rate: 0.5,
                falling_slew_rate: -0.5,
                td: 1.0,
            },
            vec![0.0, 1.0, 2.0, 3.0],
            &[0.0, 10.0, 20.0, 20.0],
            &[false, true, true, true],
            "scenario=active_reinitialize; raisingSlewRate=0.5, fallingSlewRate=-0.5, Td=1; active rises at t=1",
            "active rising reinitializes y_internal to the frame's u=10, which is held until t=2, so y(2)=10; toward u=20 it then moves at 0.5 per second, so y(3)=10.5",
        ),
        ramp_golden(
            "clamped_edges",
            RampOracle {
                raising_slew_rate: 2.0,
                falling_slew_rate: -3.0,
                td: 0.1,
            },
            vec![0.0, 1.0, 2.0, 3.0],
            &[0.0, 10.0, -10.0, -10.0],
            &[true, true, true, true],
            "scenario=clamped_edges; raisingSlewRate=2, fallingSlewRate=-3, Td=0.1; u=[0,10,-10,-10]",
            "each interval moves by its rate times its length toward the u of its start: 0 toward 0, then +2 toward 10, then -3 toward -10",
        ),
        ramp_golden(
            "implicit_residue",
            RampOracle {
                raising_slew_rate: 100.0,
                falling_slew_rate: -100.0,
                td: 1.0,
            },
            vec![0.0, 0.1, 0.2, 0.4],
            &[0.3, 0.5, 0.5, 0.1],
            &[true, true, true, true],
            "scenario=implicit_residue; raisingSlewRate=100, fallingSlewRate=-100, Td=1; non-dyadic decimal times/inputs; the name dates from the implicit step this golden first pinned",
            "the slew bounds are never reached, so each interval is the lag y+(u-y)*(1-exp(-h/Td)) with the u of its start, pinning f64 residue from non-dyadic steps and inputs",
        ),
    ]
}

#[derive(Clone, Copy)]
struct RampOracle {
    raising_slew_rate: f64,
    falling_slew_rate: f64,
    td: f64,
}

fn ramp_golden(
    scenario: &'static str,
    params: RampOracle,
    time: Vec<f64>,
    u: &[f64],
    active: &[bool],
    input_desc: &'static str,
    rule_desc: &'static str,
) -> Golden {
    let y = ramp_y(params, &time, u, active);
    Golden::new(
        "CDL.Reals.Ramp",
        "y",
        ValueKind::Real,
        time,
        y,
        input_desc,
        rule_desc,
    )
    .with_provenance("math_library", MATH_LIBRARY)
    .with_inputs(vec![
        input_r("u", u.iter().copied()),
        input_b("active", active.iter().copied()),
    ])
    .with_scenario(scenario)
}

/// The solution at each frame. The internal value starts at `u`, starts again at the `u` of a frame
/// where `active` rises, and follows the `u` of the frame that starts each interval in which
/// `active` is true. The output is that value while `active` is true and `u` otherwise.
fn ramp_y(params: RampOracle, time: &[f64], u: &[f64], active: &[bool]) -> Vec<Sample> {
    assert_eq!(time.len(), u.len());
    assert_eq!(time.len(), active.len());
    let mut y_internal = u[0];
    (0..time.len())
        .map(|n| {
            if n > 0 && active[n - 1] {
                y_internal = rate_limited_lag(
                    y_internal,
                    u[n - 1],
                    params.td,
                    time[n] - time[n - 1],
                    params.falling_slew_rate,
                    params.raising_slew_rate,
                );
            } else if active[n] {
                y_internal = u[n];
            }
            r(if active[n] { y_internal } else { u[n] })
        })
        .collect()
}
