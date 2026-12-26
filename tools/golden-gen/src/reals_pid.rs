//! Independent Tier-A oracle for the default-PI `CDL.Reals.PID` controllers.
//!
//! The traces are the solution of the Buildings `PID.mo` / `PIDWithReset.mo` equations for an error
//! held from each sample to the next ([`crate::held_pi`]). This module does not import or call any
//! `oce-*` code. The traces exercise an integral between the limits, the limiter's back-calculation
//! anti-windup at each limit, leaves and entries inside a step, and the local `PIDWithReset`
//! trigger plus `y_reset` parameter reset path. The reset follows Modelica's `when trigger then
//! reinit(...)`: it applies at the instant the trigger becomes true (the sample where it rises),
//! with the reinitialised integrator `y_reset - yP` computed from that sample's error, and no
//! `when` fires during initialisation (the first sample), where the trigger only seeds
//! `pre(trigger)`.

use crate::held_lag::MATH_LIBRARY;
use crate::held_pi::HeldPi;
use crate::oracle::{Golden, InputSeries, Sample, ValueKind};

const K: f64 = 0.37;
const TI: f64 = 0.3;
const NI: f64 = 0.9;

/// Build the PID-family goldens.
pub fn goldens() -> Vec<Golden> {
    vec![pid_pi_recurrence(), pid_with_reset_pi_recurrence()]
}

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

fn decimal_ticks(n: usize) -> Vec<f64> {
    (0..n).map(|idx| (idx as f64) * 0.1).collect()
}

#[derive(Clone, Copy)]
struct PiConfig {
    k: f64,
    ti: f64,
    ni: f64,
    xi_start: f64,
    y_min: f64,
    y_max: f64,
}

struct ResetInputs<'a> {
    trigger: &'a [bool],
    y_reset: f64,
}

fn pi_outputs(
    time: &[f64],
    u_s: &[f64],
    u_m: &[f64],
    config: PiConfig,
    reset: Option<ResetInputs<'_>>,
) -> Vec<Sample> {
    assert_eq!(time.len(), u_s.len());
    assert_eq!(time.len(), u_m.len());
    if let Some(reset) = &reset {
        assert_eq!(time.len(), reset.trigger.len());
    }

    let mut controller = HeldPi::new(
        config.k,
        config.ti,
        config.ni,
        config.y_min,
        config.y_max,
        config.xi_start,
    );
    time.iter()
        .enumerate()
        .map(|(idx, &t)| {
            let e = (u_s[idx] - u_m[idx]) / 1.0;
            r(match &reset {
                Some(reset) => {
                    controller.output_with_reset(t, e, reset.trigger[idx], reset.y_reset)
                }
                None => controller.output(t, e),
            })
        })
        .collect()
}

fn pid_pi_recurrence() -> Golden {
    let time = decimal_ticks(10);
    let u_s = [
        0.14, 0.16, 0.61, 0.65, -0.58, -0.63, -1.30, 1.20, -0.019, 0.021,
    ];
    let u_m = [0.0; 10];
    let config = PiConfig {
        k: K,
        ti: TI,
        ni: NI,
        xi_start: 0.19,
        y_min: -0.36,
        y_max: 0.42,
    };
    let y = pi_outputs(&time, &u_s, &u_m, config, None);

    Golden::new(
        "CDL.Reals.PID",
        "y",
        ValueKind::Real,
        time,
        y,
        "default controllerType=PI; k=0.37, Ti=0.3, Ni=default 0.9, xi_start=0.19, yMin=-0.36, yMax=0.42; dt=0.1 decimal grid; u_m=0; u_s drives high-limit, interior, and cancellation rows",
        "At each event after the first: xI := the solution at this time of der(xI) = (k/Ti)*(e-(yU-y)/(k*Ni)) from the event before, with that event's e held over the interval; then e=(u_s-u_m), yP=k*e, yU=yP+xI, y=max(yMin,min(yU,yMax)). Between the limits xI moves at k*e/Ti; at a limit yU-y relaxes to k*Ni*e with the time constant Ti*Ni; the instants at which yU leaves or reaches a limit are located inside the interval.",
    )
    .with_scenario("pi_recurrence")
    .with_inputs(vec![input_r("u_s", u_s), input_r("u_m", u_m)])
    .with_provenance("math_library", MATH_LIBRARY)
    .with_provenance("fp_residue_note", fp_residue_note("The interval into PID row 7 holds e=-1.30: yU reaches yMin inside it, and xI falls from about 0.166 to about 0.020, so the subtraction cancels."))
}

fn pid_with_reset_pi_recurrence() -> Golden {
    let time = decimal_ticks(10);
    let u_s = [
        0.20, 0.22, 0.95, 0.18, 0.18, -1.38, 1.10, -0.40, -0.40, 0.025,
    ];
    let u_m = [0.0; 10];
    let trigger = [
        false, false, false, true, true, false, false, true, true, false,
    ];
    let y_reset = 0.275;
    let config = PiConfig {
        k: K,
        ti: TI,
        ni: NI,
        xi_start: 0.11,
        y_min: -0.35,
        y_max: 0.45,
    };
    let y = pi_outputs(
        &time,
        &u_s,
        &u_m,
        config,
        Some(ResetInputs {
            trigger: &trigger,
            y_reset,
        }),
    );

    Golden::new(
        "CDL.Reals.PIDWithReset",
        "y",
        ValueKind::Real,
        time,
        y,
        "default controllerType=PI; k=0.37, Ti=0.3, Ni=default 0.9, xi_start=0.11, y_reset=0.275, yMin=-0.35, yMax=0.45; trigger rises at t=0.3 and t=0.7; dt=0.1 decimal grid",
        "Same limited PI solution as PID, with the canonical PIDWithReset.mo parameter reset applied at the event: at a sample after the first where trigger is true and was false at the previous sample, xI := y_reset - yP from that sample's error before y is emitted, so the reset sample emits y=max(yMin,min(yP+xI,yMax)) and nothing remains of what xI did over the interval before it. No reset fires at the first sample (initialisation). Rows t=0.3 and t=0.7 emit the reset target; rows t=0.4 and t=0.8 have the trigger still high, so they do not reset: they emit yP plus the xI that the reset sample's error moved for one interval.",
    )
    .with_scenario("pi_reset_recurrence")
    .with_inputs(vec![
        input_r("u_s", u_s),
        input_r("u_m", u_m),
        input_b("trigger", trigger),
    ])
    .with_provenance("math_library", MATH_LIBRARY)
    .with_provenance("fp_residue_note", fp_residue_note("The interval into PIDWithReset row 6 holds e=-1.38 after a non-dyadic reset state: yU reaches yMin inside it, so the relaxation behind the limit contributes before the later reset-target row."))
}

fn fp_residue_note(case_note: &str) -> String {
    format!(
        "The stimulus avoids the G36 dyadic PID cone: k=0.37, Ti=0.3, Ni=0.9, and dt=0.1 are all non-dyadic decimal literals in binary64, so k/Ti and the accumulated xI values carry rounding residue. {case_note}"
    )
}
