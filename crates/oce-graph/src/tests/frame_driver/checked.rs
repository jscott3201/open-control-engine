//! Checked admission before staging and workspace pairing before taint.

use super::*;
use crate::frame::{Candidate, CheckedFrameError, NumericFault, NumericKind, NumericOrigin};
use crate::tests::checked_frames::same_run_state;

fn execute(
    rig: &mut Rig,
    candidate: &mut Candidate,
    values: &[Value],
    sink: &dyn Diagnostics,
) -> Result<u64, CheckedFrameError> {
    candidate.execute(
        &mut FrameDriver {
            model: &rig.model,
            blocks: &rig.blocks,
            schedule: &rig.schedule,
            state: &mut rig.state,
            prev_t: &mut rig.prev_t,
            sequence: &mut rig.sequence,
            tainted: &mut rig.tainted,
            skipped: 0.0,
        },
        0.0,
        &Frame {
            slots: &rig.slots,
            values,
        },
        ADMIT,
        sink,
    )
}

#[test]
fn a_zero_target_slot_is_checked_under_admit_before_staging() {
    let mut rig = rig();
    rig.slots.push((vec![], None, None));
    let mut candidate = Candidate::for_test_emitter(&rig.state, 1, 64);
    let before = rig.state.clone();
    let sink = CapturingDiagnostics::default();
    for (value, kind) in [
        (f64::NAN, NumericKind::Nan),
        (f64::INFINITY, NumericKind::PositiveInfinity),
        (f64::NEG_INFINITY, NumericKind::NegativeInfinity),
    ] {
        assert_eq!(
            execute(
                &mut rig,
                &mut candidate,
                &[real(1.0), real(2.0), real(value)],
                &sink
            ),
            Err(CheckedFrameError::Numeric {
                source: NumericFault {
                    kind,
                    origin: NumericOrigin::BoundaryInput { slot: 2 }
                }
            })
        );
        same_run_state(&rig.state, &before);
        assert_eq!((rig.prev_t, rig.sequence, rig.tainted), (None, 0, false));
        assert!(sink.events.borrow().is_empty());
    }
    assert_eq!(
        execute(
            &mut rig,
            &mut candidate,
            &[real(1.0), real(2.0), real(0.0)],
            &sink
        ),
        Ok(1)
    );
    assert!(rig.state.values[rig.sum_out.0 as usize].bit_eq(&real(3.0)));
}

#[test]
fn foreign_state_and_resized_scratch_are_refused_without_taint_or_mutation() {
    let mut rig = rig();
    let foreign = rig.state.clone();
    let mut candidate = Candidate::for_test_emitter(&foreign, 1, 64);
    let inputs = [real(1.0), real(2.0)];
    let sink = CapturingDiagnostics::default();
    for same_directory in [false, true] {
        if same_directory {
            candidate = Candidate::for_test_emitter(&rig.state, 1, 64);
            rig.state.scratch.push(real(-0.0));
        }
        let before = rig.state.clone();
        assert_eq!(
            execute(&mut rig, &mut candidate, &inputs, &sink),
            Err(CheckedFrameError::CandidateMismatch)
        );
        same_run_state(&rig.state, &before);
        assert_eq!((rig.prev_t, rig.sequence, rig.tainted), (None, 0, false));
        assert!(sink.events.borrow().is_empty());
    }
    rig.state.scratch.pop();
    assert_eq!(execute(&mut rig, &mut candidate, &inputs, &sink), Ok(1));
}
