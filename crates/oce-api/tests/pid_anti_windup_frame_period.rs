//! A limited PI against the host's frame period, through facade frames (issue #1132,
//! `docs/design/pid-anti-windup-discretisation.md`).
//!
//! `CDL.Reals.PID` takes the exact response of its equations to the error held between two frames
//! (issue #1214, `docs/design/pid-held-input-step.md`). A constant error that holds the continuous
//! model at `yMax` therefore gives a steady output at any frame period. The forward-Euler step
//! before it was stable only for a period below `2*Ti*Ni`, which is 0.9 s at the class defaults
//! (`Ti = 0.5 s`, `Ni = 0.9`): at 1 s the output dipped, at 2 s it flipped between the limits every
//! frame until the state overflowed after 19 minutes, and no diagnostic said so. The tests here run
//! those periods and much longer ones. A host sees only the output; `oce-blocks`'
//! `pid_anti_windup_tests.rs` measures the state.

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

/// One frame at `t` with `u_s = error`, `u_m = 0`: the output, having checked the frame raised no
/// diagnostic.
fn frame(engine: &mut Engine, t: f64, error: f64) -> Result<f64, OcError> {
    let (us, um) = (iri("us"), iri("um"));
    let entries = [
        (us.as_str(), Value::Real(error)),
        (um.as_str(), Value::Real(0.0)),
    ];
    let prepared = engine.prepare_frame(t, &entries)?;
    let done = engine.execute_frame(prepared)?;
    assert!(done.diagnostics().is_empty(), "no frame diagnostic");
    Ok(done.outputs()[0].1.as_real().expect("a Real output"))
}

/// `frames` outputs at frame period `dt` from `t = 0`, under a constant error of 2.
fn outputs(engine: &mut Engine, dt: f64, frames: u32) -> Vec<f64> {
    (0..frames)
        .map(|index| frame(engine, f64::from(index) * dt, 2.0).expect("the frame runs"))
        .collect()
}

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// From inside the explicit step's bound of 0.9 s to a day, which is 192,000 times `Ti*Ni`.
const PERIODS: [f64; 10] = [0.25, 0.5, 0.875, 0.9, 1.0, 2.0, 5.0, 60.0, 3600.0, 86_400.0];

/// A run of 2000 frames: at 2 s the explicit step overflowed after about 574, and reference
/// execution emitted NaN from there while checked execution refused every frame.
#[test]
fn default_pi_holds_its_limit_at_any_frame_period() {
    for mode in MODES {
        for dt in PERIODS {
            let y = outputs(&mut loaded(mode), dt, 2000);
            assert!(y.iter().all(|y| *y == 1.0), "{mode:?}, {dt} s frames");
        }
    }
}

/// When the error goes, the output is the integral alone. It settled behind the limit at
/// `1 - 2 + 0.9*2 = 0.8`, so that is where the output goes, at its own frame and whatever the
/// period. With the explicit step it went wherever the swing of the state had left it.
#[test]
fn default_pi_leaves_its_limit_for_the_same_output_at_any_frame_period() {
    for mode in MODES {
        for dt in PERIODS {
            let mut engine = loaded(mode);
            outputs(&mut engine, dt, 80);
            for index in 80..90 {
                let y = frame(&mut engine, f64::from(index) * dt, 0.0).expect("the frame runs");
                assert!((y - 0.8).abs() < 1e-14, "{mode:?}, {dt} s frames: {y}");
            }
        }
    }
}

/// Between the limits the output is that of the continuous model at each frame's own time. With
/// `k*e/Ti = 0.2` a second it is `0.1 + 0.2 t` until it reaches 1 at 4.5 s, whatever frames the
/// host runs on the way.
#[test]
fn default_pi_rises_to_its_limit_along_one_line_at_any_frame_period() {
    for mode in MODES {
        for dt in [0.125, 0.25, 0.5, 1.0, 2.0, 3.0, 7.0, 60.0] {
            let mut engine = loaded(mode);
            for index in 0..100 {
                let t = f64::from(index) * dt;
                let y = frame(&mut engine, t, 0.1).expect("the frame runs");
                let want = (0.1 + 0.2 * t).min(1.0);
                assert!((y - want).abs() < 1e-14, "{mode:?}, {t} s: {y}, not {want}");
            }
        }
    }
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

/// A reset at frame 10 emits `lim(y_reset) = 0` there and starts the integral at `0 - 2`. From
/// there the output rises by `k*e/Ti = 4` a second and is back at its limit after a quarter of a
/// second, so every later frame shows 1. The trigger stays true and does not reset again.
#[test]
fn a_reset_changes_only_its_own_frame_at_any_frame_period_past_the_way_back() {
    for mode in MODES {
        for dt in PERIODS {
            let mut engine = Engine::with_execution_mode(mode);
            let _ = engine
                .load_cxf(&default_pi_with_reset().bytes())
                .expect("loads");
            let (us, um, reset) = (iri("us"), iri("um"), iri("reset"));
            for index in 0..40u32 {
                let entries = [
                    (us.as_str(), Value::Real(2.0)),
                    (um.as_str(), Value::Real(0.0)),
                    (reset.as_str(), Value::Boolean(index >= 10)),
                ];
                let prepared = engine
                    .prepare_frame(f64::from(index) * dt, &entries)
                    .unwrap();
                let done = engine.execute_frame(prepared).unwrap();
                let y = done.outputs()[0].1.as_real().expect("a Real output");
                let want = if index == 10 { 0.0 } else { 1.0 };
                assert_eq!(y, want, "{mode:?}, {dt} s frames, frame {index}");
            }
        }
    }
}
