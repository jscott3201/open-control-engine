//! The G36 sequences with an integrating PI, run at frames finer than their goldens'.
//!
//! `CDL.Reals.PID` and `PIDWithReset` take the exact response to the error each frame holds until
//! the next one (`docs/design/pid-held-input-step.md`), so splitting a frame under unchanged
//! inputs leaves their output at the golden's instants where it was. A frame period still shows
//! where the error itself moves between frames, because the loop sees it only at frames. Every
//! sequence here runs once at its golden's frames and once with each frame in parts, with the
//! inputs of the golden's frame in every part, and the two runs are compared at the golden's
//! instants. The outputs that differ must be exactly those whose reference carries a
//! `frame_rate_dependence` note; `g36_reference_frame_rate_labels` derives the same set from the
//! fixtures.

use std::collections::BTreeSet;

use oce_conformance::{DriveCadence, drive_trace_with_options};

use crate::g36_reference_frame_rate_labels::{
    fixtures_with_an_integrating_pi, frame_rate_dependent_outputs,
};
use crate::support::{SequenceSpec, config_for, options_for, seed_reference_at};

/// Largest change that rounding explains, over up to 1441 frames in 2 parts or 111 in 16.
const ROUNDING: f64 = 1e-13;

/// `(scenario, least, most)`: the supply fan speed alone follows an error that moves between
/// frames, the first-order hold of its pressure setpoint, slowly enough to need no note:
/// `k*dt/Ti` is 0.0017. In halves of a frame the speed moves by 3.2e-5, and it converges in
/// proportion to the frame period, so no finer frame can move it by more than twice that.
const SUPPLY_FAN_SPEED: (&str, f64, f64) = ("multizone_vav_supply_fan", 3.0e-5, 3.5e-5);

fn sequences() -> Vec<&'static SequenceSpec> {
    let holding_a_pi = fixtures_with_an_integrating_pi();
    let specs = crate::g36_determinism::SEQUENCES
        .iter()
        .chain([
            &crate::g36_cooling_only_controller_determinism::SPEC,
            &crate::g36_cooling_only_dampers_determinism::SPEC,
            &crate::g36_economizer_controller_determinism::SPEC,
            &crate::g36_economizer_limits_common_determinism::SPEC,
            &crate::g36_freeze_protection_determinism::SPEC,
            &crate::g36_thermal_zones_control_loops_determinism::SPEC,
        ])
        .filter(|spec| holding_a_pi.contains(spec.name))
        .collect::<Vec<_>>();
    assert_eq!(
        specs
            .iter()
            .map(|spec| spec.name.to_string())
            .collect::<BTreeSet<_>>(),
        holding_a_pi,
        "every fixture with an integrating PI runs here"
    );
    specs
}

/// The outputs at the golden's instants, one row each with the time first, from a run with every
/// frame of the golden in `parts` equal parts.
fn outputs_at_golden_instants(spec: &SequenceSpec, parts: u32) -> Vec<Vec<f64>> {
    let golden_instant = |frame: u32| f64::from(frame / parts) * spec.sample_step;
    let instant = |frame: u32| {
        golden_instant(frame) + f64::from(frame % parts) * (spec.sample_step / f64::from(parts))
    };
    let frames = 0..=spec.t_stop * parts;
    let reference = seed_reference_at(
        spec,
        frames
            .clone()
            .map(|frame| (instant(frame), golden_instant(frame))),
    );
    let mut options = options_for(spec);
    options.cadence = DriveCadence::EventAligned {
        instants: frames.map(instant).collect(),
    };
    let run =
        drive_trace_with_options(spec.cxf.as_bytes(), &config_for(spec), &reference, &options)
            .unwrap_or_else(|err| panic!("{} in {parts} parts: {err}", spec.name));
    let table = run.trace.to_table(spec.name);
    table
        .data
        .chunks(table.n_cols)
        .step_by(parts as usize)
        .map(<[f64]>::to_vec)
        .collect()
}

/// The largest change of each output, by the last segment of its name, over the golden's instants when its frames are split.
fn largest_changes(spec: &SequenceSpec) -> Vec<(&'static str, f64)> {
    let parts = if spec.t_stop > 1000 { 2 } else { 16 };
    let whole = outputs_at_golden_instants(spec, 1);
    let split = outputs_at_golden_instants(spec, parts);
    assert_eq!(whole.len(), spec.t_stop as usize + 1, "{}", spec.name);
    assert_eq!(whole.len(), split.len(), "{}", spec.name);
    spec.outputs
        .iter()
        .enumerate()
        .map(|(output, point)| {
            let change = whole
                .iter()
                .zip(&split)
                .map(|(whole, split)| {
                    assert_eq!(whole[0].to_bits(), split[0].to_bits(), "{}", spec.name);
                    (whole[output + 1] - split[output + 1]).abs()
                })
                .fold(0.0, f64::max);
            let name = point.reference_name.rsplit('.').next().expect("a name");
            (name, change)
        })
        .collect()
}

#[test]
fn splitting_a_frame_moves_exactly_the_outputs_labelled_frame_rate_dependent() {
    let labelled = frame_rate_dependent_outputs();
    let mut moved = BTreeSet::new();
    for spec in sequences() {
        for (output, change) in largest_changes(spec) {
            if labelled.contains(&(spec.name, output)) {
                assert!(change > 0.3, "{}/{output} moved by {change}", spec.name);
                moved.insert((spec.name, output));
            } else if (spec.name, output) == (SUPPLY_FAN_SPEED.0, "ySupFan") {
                assert!(
                    (SUPPLY_FAN_SPEED.1..=SUPPLY_FAN_SPEED.2).contains(&change),
                    "{}/{output} moved by {change}",
                    spec.name
                );
            } else {
                assert!(
                    change <= ROUNDING,
                    "{}/{output} moved by {change}; it needs a frame_rate_dependence note",
                    spec.name
                );
            }
        }
    }
    assert_eq!(moved, labelled, "every labelled output was measured");
}
