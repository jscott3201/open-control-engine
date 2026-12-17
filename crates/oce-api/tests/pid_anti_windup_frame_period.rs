//! A limited PI against the host's frame period, through facade frames (issue #1132,
//! `docs/design/pid-anti-windup-discretisation.md`).
//!
//! `CDL.Reals.PID` advances its integral state by a forward-Euler step that holds the anti-windup
//! term, which is stable only for a frame period below `2*Ti*Ni`: 0.9 s at the class defaults
//! (`Ti = 0.5 s`, `Ni = 0.9`). `oce-blocks`' `pid_anti_windup_tests.rs` measures the state; a host
//! sees only the output, and that is what these tests record: a constant error that holds the
//! continuous model at `yMax` gives a steady output inside the bound, and one that dips, then flips
//! between the limits, past it. No load warning or frame diagnostic says so, and in checked
//! execution the first refusal comes when the state overflows. A test whose rustdoc says it **pins a
//! defect** is flipped by the change that makes the step stable at any frame period.

use oce_api::{Engine, ExecutionMode, OcError, Value};

use crate::event_documents::{Blk, Doc, iri};

/// A `CDL.Reals.PID` with every parameter at its class default (PI, `k = 1`, `Ti = 0.5 s`,
/// `Ni = 0.9`, limits `[0, 1]`), between boundary inputs `us`, `um` and the boundary output `y`.
fn default_pi() -> Doc {
    Doc {
        blocks: vec![Blk {
            name: "pid",
            class: "Reals.PID",
            params: vec![],
            ins: vec![("u_s", "Real"), ("u_m", "Real")],
            outs: vec![("y", "Real")],
        }],
        inputs: vec![
            ("us", "Real", vec!["pid.u_s"]),
            ("um", "Real", vec!["pid.u_m"]),
        ],
        outputs: vec![("y", "Real")],
        wires: vec![("pid.y", "y")],
    }
}

fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let (report, _) = engine.load_cxf(&default_pi().bytes()).expect("loads");
    assert!(
        report.warnings.is_empty(),
        "no load diagnostic mentions the frame period: {:?}",
        report.warnings
    );
    engine
}

/// One frame at `t` with `u_s = 2`, `u_m = 0`: the output, having checked the frame raised no
/// diagnostic.
fn frame(engine: &mut Engine, t: f64) -> Result<f64, OcError> {
    let (us, um) = (iri("us"), iri("um"));
    let entries = [
        (us.as_str(), Value::Real(2.0)),
        (um.as_str(), Value::Real(0.0)),
    ];
    let prepared = engine.prepare_frame(t, &entries)?;
    let done = engine.execute_frame(prepared)?;
    assert!(done.diagnostics().is_empty(), "no frame diagnostic");
    Ok(done.outputs()[0].1.as_real().expect("a Real output"))
}

/// `frames` outputs at frame period `dt` from `t = 0`.
fn outputs(mode: ExecutionMode, dt: f64, frames: u32) -> Vec<f64> {
    let mut engine = loaded(mode);
    (0..frames)
        .map(|index| frame(&mut engine, f64::from(index) * dt).expect("the frame runs"))
        .collect()
}

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

#[test]
fn default_pi_holds_its_limit_at_frame_periods_inside_the_bound() {
    for mode in MODES {
        for dt in [0.25, 0.5, 0.875] {
            let y = outputs(mode, dt, 400);
            assert!(y.iter().all(|y| *y == 1.0), "{mode:?}, {dt} s frames");
        }
    }
}

/// **Pins a defect (issue #1132).** At a 1 s frame the output leaves `yMax` on frame 7
/// (`2 + xI` with the state swung to about -1.87) and keeps dipping, under a constant error. The
/// continuous model holds `y = 1`.
#[test]
fn default_pi_dips_below_its_limit_at_one_second_frames() {
    for mode in MODES {
        let y = outputs(mode, 1.0, 2000);
        assert!(y[..7].iter().all(|y| *y == 1.0), "{mode:?}");
        assert!(y[7] > 0.13 && y[7] < 0.14, "{mode:?}: got {}", y[7]);
        let dips = y[1000..].iter().filter(|y| **y < 1.0).count();
        assert!(dips > 100, "{mode:?}: {dips} dips in the last 1000 frames");
        assert!(y.iter().all(|y| (0.0..=1.0).contains(y)));
    }
}

/// **Pins a defect (issue #1132).** At a 2 s frame the output flips between `yMax` and `yMin`
/// every frame from frame 3, under a constant error. The continuous model holds `y = 1`.
#[test]
fn default_pi_flips_between_its_limits_at_two_second_frames() {
    for mode in MODES {
        let y = outputs(mode, 2.0, 200);
        assert_eq!(y[..3], [1.0, 1.0, 1.0], "{mode:?}");
        for (index, y) in y.iter().enumerate().skip(3) {
            let want = if index.is_multiple_of(2) { 1.0 } else { 0.0 };
            assert_eq!(*y, want, "{mode:?}, frame {index}");
        }
    }
}

/// **Pins a defect (issue #1132).** The state grows by about 3.44 a frame, so it passes `f64::MAX`
/// after about 574 frames (19 minutes at a 2 s frame). Reference execution then emits NaN. The
/// continuous model holds `y = 1` with the state at 0.8.
#[test]
fn reference_execution_emits_nan_once_the_integral_overflows() {
    let y = outputs(ExecutionMode::Reference, 2.0, 600);
    let first_nan = y.iter().position(|y| y.is_nan()).expect("NaN by frame 600");
    assert!((570..=582).contains(&first_nan), "got frame {first_nan}");
    assert!(y[first_nan..].iter().all(|y| y.is_nan()));
}

/// **Pins a defect (issue #1132).** Checked execution, the host default, flips the output for the
/// same frames and then refuses every frame with a numeric fault in the controller's update: its
/// first and only signal that the frame period was past the bound. The continuous model holds
/// `y = 1` and has nothing to refuse.
#[test]
fn checked_execution_flips_the_output_until_it_refuses_the_overflowing_frame() {
    let mut engine = loaded(ExecutionMode::Checked);
    let mut accepted = 0u32;
    let refusal = loop {
        match frame(&mut engine, f64::from(accepted) * 2.0) {
            Ok(y) => {
                let want = if accepted < 3 || accepted.is_multiple_of(2) {
                    1.0
                } else {
                    0.0
                };
                assert_eq!(y, want, "frame {accepted}");
                accepted += 1;
                assert!(accepted < 600, "no refusal by frame 600");
            }
            Err(refusal) => break refusal,
        }
    };
    assert!((570..=582).contains(&accepted), "refused frame {accepted}");
    let OcError::Numeric { subject, fault } = &refusal else {
        panic!("expected a numeric fault, got {refusal:?}");
    };
    assert_eq!(subject.as_deref(), Some(iri("pid").as_str()));
    let text = fault.to_string();
    assert!(
        text.contains("CDL.Reals.PID") && text.contains("update"),
        "got {text}"
    );
    // The refused frame commits nothing, so the same frame is refused again.
    assert!(matches!(
        frame(&mut engine, f64::from(accepted) * 2.0),
        Err(OcError::Numeric { .. })
    ));
}

/// A `CDL.Reals.PIDWithReset` at its class defaults (`y_reset = 0`), with its `trigger` on the
/// boundary input `reset`.
fn default_pi_with_reset() -> Doc {
    Doc {
        blocks: vec![Blk {
            name: "pid",
            class: "Reals.PIDWithReset",
            params: vec![],
            ins: vec![("u_s", "Real"), ("u_m", "Real"), ("trigger", "Boolean")],
            outs: vec![("y", "Real")],
        }],
        inputs: vec![
            ("us", "Real", vec!["pid.u_s"]),
            ("um", "Real", vec!["pid.u_m"]),
            ("reset", "Boolean", vec!["pid.trigger"]),
        ],
        outputs: vec![("y", "Real")],
        wires: vec![("pid.y", "y")],
    }
}

/// **Pins a defect (issue #1132).** `PIDWithReset` at a 2 s frame flips its output like `PID`. A
/// reset at frame 10 emits `lim(y_reset) = 0` there, where the flip pattern had 1, and re-seats the
/// state at `0 - 2`. Frame 11 reads that state (`2 - 2 = 0`), which is also what the pattern has
/// there, so frame 10 is the only output the reset changes; the flipping carries on from frame
/// 12. The trigger stays true and does not reset again. The continuous model emits 0 at the reset and is back at `y = 1`
/// a quarter of a second later (`der(xI) = k*e/Ti = 4` per second), for good.
#[test]
fn reset_controller_flips_its_output_and_a_reset_changes_only_its_own_frame() {
    for mode in MODES {
        let mut engine = Engine::with_execution_mode(mode);
        engine
            .load_cxf(&default_pi_with_reset().bytes())
            .expect("loads");
        let (us, um, reset) = (iri("us"), iri("um"), iri("reset"));
        let y: Vec<f64> = (0..40u32)
            .map(|index| {
                let entries = [
                    (us.as_str(), Value::Real(2.0)),
                    (um.as_str(), Value::Real(0.0)),
                    (reset.as_str(), Value::Boolean(index >= 10)),
                ];
                let prepared = engine
                    .prepare_frame(f64::from(index) * 2.0, &entries)
                    .unwrap();
                let done = engine.execute_frame(prepared).unwrap();
                done.outputs()[0].1.as_real().expect("a Real output")
            })
            .collect();
        assert_eq!(y[..3], [1.0, 1.0, 1.0], "{mode:?}");
        for (index, y) in y.iter().enumerate().skip(3) {
            let want = match index {
                10 => 0.0,
                _ if index.is_multiple_of(2) => 1.0,
                _ => 0.0,
            };
            assert_eq!(*y, want, "{mode:?}, frame {index}");
        }
    }
}
