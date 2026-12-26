//! What the frame driver and the checked candidate hand every block: the initial flag, the step
//! measured from the last *accepted* frame, and the skipped total, on every pass of a frame.
//!
//! No class stores a previous time (issue #1164), so a block cannot notice a wrong step: an
//! integral would simply advance by it. The rig's first block therefore records the context of
//! each evaluation in place of a library class.

use std::sync::Mutex;

use super::*;
use crate::frame::Candidate;

/// One evaluation: the pass, the time, the initial flag, the step's bits and the skipped total's.
type Seen = (&'static str, f64, bool, u64, u64);

/// A one-input, one-output stateful block that records its context and emits its input times
/// `f64::MAX`: finite for an input of 1, an overflow a checked frame refuses for a larger one.
struct Recorder(Arc<Mutex<Vec<Seen>>>);

impl Recorder {
    fn record(&self, pass: &'static str, ctx: &Ctx<'_>) {
        self.0.lock().unwrap().push((
            pass,
            ctx.t(),
            ctx.is_initial(),
            ctx.step().to_bits(),
            ctx.skipped().to_bits(),
        ));
    }
}

impl Block for Recorder {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature =
            BlockSignature::new("test.Recorder", &[PortKind::Real], &[PortKind::Real], true);
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }
    fn feeds_through(&self, _: usize, _: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        2
    }
    fn advance_state(&self, ctx: &Ctx<'_>, _: &mut [u64]) {
        self.record("advance", ctx);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        _: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        self.record("emit", ctx);
        let Value::Real(u) = inputs[0] else {
            panic!("a Real input, got {:?}", inputs[0]);
        };
        emit(0, real(u * f64::MAX));
    }
    fn update_state(&self, ctx: &Ctx<'_>, _: &[Value], _: &mut [u64]) {
        self.record("update", ctx);
    }
    fn commit_state(&self, ctx: &Ctx<'_>, _: &[Value], _: &mut [u64]) {
        self.record("commit", ctx);
    }
}

/// A skipped total no owner holds today, so that a driver that dropped it would be seen.
const SKIPPED: f64 = 0.25;

/// Run `frames` (a time, the recorder's input, and whether the frame is to be accepted) and
/// return every evaluation the recorder saw.
fn seen(frames: &[(f64, f64, bool)], checked: bool) -> Vec<Seen> {
    let log = Arc::new(Mutex::new(Vec::new()));
    // A class with as many state words as the recorder, whose block the recorder replaces.
    let mut rig = rig_with("CDL.Reals.LimitSlewRate", &[]);
    assert_eq!(rig.state.words.len(), 2);
    rig.blocks[0] = Box::new(Recorder(Arc::clone(&log)));
    let mut candidate = checked.then(|| Candidate::for_test_emitter(&rig.state, 8, 1024));
    for &(time, u, accepted) in frames {
        let mut driver = FrameDriver {
            model: &rig.model,
            schedule: &rig.schedule,
            blocks: &rig.blocks,
            state: &mut rig.state,
            prev_t: &mut rig.prev_t,
            sequence: &mut rig.sequence,
            tainted: &mut rig.tainted,
            skipped: SKIPPED,
        };
        let frame = Frame {
            slots: &rig.slots,
            values: &[real(u), real(1.0)],
        };
        let ok = match &mut candidate {
            Some(candidate) => candidate
                .execute(&mut driver, time, &frame, ADMIT, &NoopDiagnostics)
                .is_ok(),
            None => driver
                .execute(time, &frame, ADMIT, &NoopDiagnostics)
                .is_ok(),
        };
        assert_eq!(ok, accepted, "frame at {time}");
    }
    let log = log.lock().unwrap();
    log.clone()
}

/// Every pass of one frame, in order. The advance runs only where an interval ends.
fn frame(t: f64, initial: bool, step: f64) -> Vec<Seen> {
    let advances = !initial && step != 0.0;
    ["advance", "emit", "update", "commit"]
        .into_iter()
        .filter(|&pass| advances || pass != "advance")
        .map(|pass| (pass, t, initial, step.to_bits(), SKIPPED.to_bits()))
        .collect()
}

#[test]
fn both_drivers_hand_every_block_their_own_clock_on_every_pass() {
    let frames = [
        (0.0, 1.0, true),
        (0.1, 1.0, true),
        // A regression is refused before any block runs, and does not become the previous time.
        (0.05, 1.0, false),
        (0.4, 1.0, true),
        (0.4, 1.0, true),
        (2.5, 1.0, true),
    ];
    let want: Vec<Seen> = [
        frame(0.0, true, 0.0),
        frame(0.1, false, 0.1),
        frame(0.4, false, 0.4 - 0.1),
        frame(0.4, false, 0.0),
        frame(2.5, false, 2.5 - 0.4),
    ]
    .concat();
    assert_eq!(seen(&frames, false), want);
    assert_eq!(seen(&frames, true), want);
}

#[test]
fn a_frame_at_negative_zero_after_positive_zero_has_a_negative_zero_step() {
    let frames = [(0.0, 1.0, true), (-0.0, 1.0, true)];
    let want: Vec<Seen> = [frame(0.0, true, 0.0), frame(-0.0, false, -0.0)].concat();
    assert_eq!(seen(&frames, false), want);
    assert_eq!(seen(&frames, true), want);
}

/// A discarded checked attempt ran the blocks on the candidate's buffers, so the next frame's
/// step still starts at the last accepted one.
#[test]
fn a_discarded_checked_attempt_does_not_move_the_previous_time() {
    let frames = [(1.0, 1.0, true), (2.0, 2.0, false), (4.0, 1.0, true)];
    let seen = seen(&frames, true);
    assert_eq!(seen.first(), Some(&frame(1.0, true, 0.0)[0]));
    assert!(
        seen.iter().any(|&(_, t, ..)| t == 2.0),
        "the attempt reached the block: {seen:?}"
    );
    let last = frame(4.0, false, 3.0);
    assert_eq!(last.len(), 4);
    assert_eq!(seen[seen.len() - 4..], last);
}
