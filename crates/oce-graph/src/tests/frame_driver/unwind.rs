//! In-place recovery with the reserved candidate, including workspace not written by the next tick.

use super::*;
use crate::frame::{Candidate, CheckedFrameError};
use crate::tests::checked_frames::same_run_state;

struct InterruptedSource {
    panic_in_emit: bool,
}

impl Block for InterruptedSource {
    fn signature(&self) -> &'static BlockSignature {
        WarningSource.signature()
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _: usize, _: usize) -> bool {
        false
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        if ctx.t() == 2.0 {
            ctx.warn(
                "interrupted source",
                oce_blocks::RuntimeWarningCode::AssertConditionFalse,
                "first",
            );
            ctx.warn(
                "interrupted source",
                oce_blocks::RuntimeWarningCode::AssertConditionFalse,
                "second",
            );
            assert!(!self.panic_in_emit, "interrupted during emission");
        } else {
            WarningSource.step_algebraic(ctx, inputs, emit);
        }
    }
}

struct InterruptedSink(CapturingDiagnostics);

impl Diagnostics for InterruptedSink {
    fn warn(
        &self,
        source: &str,
        block_index: u32,
        code: oce_blocks::RuntimeWarningCode,
        message: &str,
        time: f64,
    ) {
        self.0.warn(source, block_index, code, message, time);
        panic!("interrupted during publication");
    }
}

fn recover(panic_in_emit: bool, record_limit: usize) {
    let mut checked = rig();
    let mut reference = rig();
    let before = [real(1.0), real(2.0)];
    // Give even the unused gather tails / shadow flags observable contents. They must
    // follow the accepted workspace after recovery, not the abandoned candidate.
    for r in [&mut checked, &mut reference] {
        r.state.scratch.push(real(0.0));
        r.state.shadow_scratch.push(real(0.0));
        let n = r.state.values.len();
        r.state.shadow_w.resize(n, false);
        r.state.shadow_s.resize(n, false);
        r.state.shadow_i.resize(n, false);
        r.execute(1.0, &before, REFUSE, &NoopDiagnostics).unwrap();
    }
    *checked.blocks.last_mut().unwrap() = Box::new(InterruptedSource { panic_in_emit });
    let mut candidate = Candidate::for_test_emitter(&checked.state, record_limit.min(2), 256);
    let mut driver = FrameDriver {
        blocks: &checked.blocks,
        model: &checked.model,
        schedule: &checked.schedule,
        state: &mut checked.state,
        prev_t: &mut checked.prev_t,
        sequence: &mut checked.sequence,
        tainted: &mut checked.tainted,
        skipped: 0.0,
    };
    let interrupted = Frame {
        slots: &checked.slots,
        values: &[real(3.0), real(-2.0)],
    };
    let sink = InterruptedSink(CapturingDiagnostics::default());
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        candidate.execute(&mut driver, 2.0, &interrupted, REFUSE, &sink)
    }));
    assert!(unwind.is_err());
    assert_eq!(
        candidate.execute(&mut driver, 2.0, &interrupted, REFUSE, &sink),
        Err(CheckedFrameError::Admission {
            source: FrameRefusal::FrameTainted
        })
    );
    if panic_in_emit {
        same_run_state(driver.state, &reference.state);
        assert!(sink.0.events.borrow().is_empty());
    } else {
        assert_eq!(sink.0.events.borrow().len(), 1);
        assert_eq!(*driver.sequence, 2); // publication follows commit
    }
    // Install trusted values, words and clock, then clear taint as commit_restore does.
    // The sequence is that of the receiving driver; the same candidate survives.
    driver.state.values.clone_from(&reference.state.values);
    driver.state.words.clone_from(&reference.state.words);
    driver.state.t = reference.state.t;
    *driver.prev_t = reference.prev_t;
    reference.sequence = *driver.sequence;
    *driver.tainted = false;
    for state in [&mut *driver.state, &mut reference.state] {
        *state.scratch.last_mut().unwrap() = real(-0.0);
        state.shadow_scratch.fill(real(-0.0));
        state.shadow_w.fill(true);
        state.shadow_s.fill(true);
        state.shadow_i.fill(true);
    }
    let clean = Frame {
        slots: &checked.slots,
        values: &[real(4.0), real(5.0)],
    };
    let received = CapturingDiagnostics::default();
    let oracle = CapturingDiagnostics::default();
    let sequence = reference
        .execute(3.0, clean.values, REFUSE, &oracle)
        .unwrap();
    assert_eq!(
        candidate.execute(&mut driver, 3.0, &clean, REFUSE, &received),
        Ok(sequence)
    );
    assert_eq!(received.events.borrow().len(), 1);
    assert_eq!(*received.events.borrow(), *oracle.events.borrow());
    same_run_state(driver.state, &reference.state);
}

#[test]
fn evaluation_unwind_discards_buffered_warnings_after_restore() {
    recover(true, usize::MAX);
}

#[test]
fn evaluation_unwind_discards_warning_storage_failure_after_restore() {
    recover(true, 1); // first record buffered; second marks storage unavailable
}

#[test]
fn publication_unwind_discards_partly_delivered_warnings_after_restore() {
    recover(false, usize::MAX);
}
