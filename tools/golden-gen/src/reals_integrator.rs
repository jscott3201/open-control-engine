//! Independent Tier-A oracle for `CDL.Reals.IntegratorWithReset`.
//!
//! Solves the Buildings `Reals/IntegratorWithReset.mo` equations, `der(y) = k * u` (gain `k`
//! defaults to `1`) with `when trigger then reinit(y, y_reset_in)` on a rising edge, for an input
//! that holds each frame's value until the next frame
//! (`docs/design/block-wise-hold.md`, issue #1212): at every frame, the start value of the current
//! segment plus the areas of the held rectangles since. The reset value is assigned directly,
//! never scaled by `k`. It intentionally does not import or call any `oce-*` code.
//!
//! The `gain` scenario is the oracle-diff golden for the 2026-07-06 closeout divergence fix:
//! the engine previously dropped `k` entirely, so any `k != 1` model mis-integrated silently.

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

fn decimal_ticks(n: usize) -> Vec<f64> {
    (0..n).map(|idx| (idx as f64) * 0.1).collect()
}

/// The solution at each frame. A segment starts at the first frame, from `y_start`, and at each
/// frame after it where `trigger` is true and was false at the frame before, from that frame's own
/// `y_reset_in`: the area up to the event belongs to the segment it ends. A held-high trigger
/// starts no segment, and the first frame (initialisation) never resets. Within a segment that
/// starts at frame `s`,
///
/// ```text
/// y(t[n]) = y(t[s]) + sum over j in s..n of k * u[j] * (t[j + 1] - t[j])
/// ```
///
/// with the sum taken afresh from the segment's start at every frame, in time order.
fn integrator_outputs(
    time: &[f64],
    u: &[f64],
    y_reset_in: &[f64],
    trigger: &[bool],
    k: f64,
    y_start: f64,
) -> Vec<Sample> {
    assert_eq!(time.len(), u.len());
    assert_eq!(time.len(), y_reset_in.len());
    assert_eq!(time.len(), trigger.len());

    (0..time.len())
        .map(|n| {
            let event = (1..=n).rev().find(|&j| trigger[j] && !trigger[j - 1]);
            let (start, from) = event.map_or((0, y_start), |j| (j, y_reset_in[j]));
            r((start..n).fold(from, |y, j| y + k * u[j] * (time[j + 1] - time[j])))
        })
        .collect()
}

/// Build the IntegratorWithReset goldens.
pub fn goldens() -> Vec<Golden> {
    vec![default_gain_reset_edges(), gain_scales_integrand()]
}

fn default_gain_reset_edges() -> Golden {
    let time = decimal_ticks(8);
    let u = [2.0, 2.0, -1.0, 4.0, 0.5, 10.0, 0.0, 3.0];
    let y_reset_in = [0.0, 0.0, 0.0, 7.0, 11.0, 0.0, 0.0, -5.0];
    let trigger = [false, false, false, true, true, false, false, true];
    let y = integrator_outputs(&time, &u, &y_reset_in, &trigger, 1.0, 1.0);

    Golden::new(
        "CDL.Reals.IntegratorWithReset",
        "y",
        ValueKind::Real,
        time,
        y,
        "default k=1, y_start=1.0; dt=0.1 decimal grid (non-dyadic residue); rising trigger at row 3 emits and stores 7.0, held-high row 4 integrates row 3's held u=4 to 7.4 instead of re-resetting to 11.0, second rising trigger at row 7 emits and stores -5.0",
        "Held input: each row's u holds until the next row, so y is the start value of the segment plus the sum of k*u[j]*(t[j+1]-t[j]) over its frames so far. A segment starts at the first row from y_start, and at a later row where trigger is true and was false at the previous row from that row's y_reset_in; no reset at the first row (initialisation); reinit is direct assignment, never scaled by k; Buildings Reals/IntegratorWithReset.mo der(y)=k*u + when trigger reinit(y, y_reset_in)",
    )
    .with_inputs(vec![
        input_r("u", u),
        input_r("y_reset_in", y_reset_in),
        input_b("trigger", trigger),
    ])
}

fn gain_scales_integrand() -> Golden {
    let time = decimal_ticks(6);
    let u = [2.0, 2.0, -1.0, -1.0, 4.0, 4.0];
    let y_reset_in = [7.0; 6];
    let trigger = [false, false, false, false, true, false];
    let y = integrator_outputs(&time, &u, &y_reset_in, &trigger, 2.5, 1.0);

    Golden::new(
        "CDL.Reals.IntegratorWithReset",
        "y",
        ValueKind::Real,
        time,
        y,
        "k=2.5, y_start=1.0; dt=0.1 decimal grid; the integral grows by k*u*dt with the u of the row before (y_start=1, +2.5*2*0.1 over each of the first two intervals), and the rising trigger at row 4 emits and stores exactly 7.0 — NOT 2.5*7.0 — proving reinit is unscaled",
        "Held input: y is the start value of the segment plus the sum of k*u[j]*(t[j+1]-t[j]) over its frames so far, and a rising trigger after the first row starts a segment from y_reset_in; oracle-diff for the 2026-07-06 closeout fix (engine previously dropped the upstream gain k entirely); Buildings Reals/IntegratorWithReset.mo der(y)=k*u",
    )
    .with_scenario("gain")
    .with_inputs(vec![
        input_r("u", u),
        input_r("y_reset_in", y_reset_in),
        input_b("trigger", trigger),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The inputs are whole halves, the gains whole halves and the grid whole tenths, so the exact
    /// solution is a whole number of fortieths, summed here in integers.
    #[test]
    fn each_golden_is_the_exact_solution_to_rounding() {
        let exact = |u: &[f64], reset: &[f64], trigger: &[bool], k: f64, start: f64| {
            let whole = |x: f64, parts: f64| {
                assert_eq!((x * parts).fract(), 0.0);
                (x * parts) as i64
            };
            let mut fortieths = whole(start, 40.0);
            let mut trace = vec![fortieths];
            for n in 1..u.len() {
                fortieths += whole(k, 2.0) * whole(u[n - 1], 2.0);
                if trigger[n] && !trigger[n - 1] {
                    fortieths = whole(reset[n], 40.0);
                }
                trace.push(fortieths);
            }
            trace
        };
        for (golden, k) in goldens().iter().zip([1.0, 2.5]) {
            let reals = |samples: &[Sample]| -> Vec<f64> {
                samples
                    .iter()
                    .map(|sample| match sample {
                        Sample::Real(x) => *x,
                        other => panic!("expected Real, got {other:?}"),
                    })
                    .collect()
            };
            let trigger: Vec<bool> = golden.inputs[2]
                .samples
                .iter()
                .map(|sample| matches!(sample, Sample::Boolean(true)))
                .collect();
            let (u, reset) = (
                reals(&golden.inputs[0].samples),
                reals(&golden.inputs[1].samples),
            );
            let want = exact(&u, &reset, &trigger, k, 1.0);
            for (row, (got, want)) in reals(&golden.samples).iter().zip(want).enumerate() {
                let want = want as f64 / 40.0;
                assert!((got - want).abs() <= 1e-15 * 8.0, "row {row}: {got} {want}");
            }
        }
    }
}
