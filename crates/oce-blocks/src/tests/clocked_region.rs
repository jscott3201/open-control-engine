//! A block's state region together with the clock of the frames it has taken, for tests that
//! tick one block by hand.
//!
//! The classes that keep time read each frame's step and initial flag from the frame driver
//! ([`Ctx::step`], [`Ctx::is_initial`]); none stores a previous time (issue #1164). A test that
//! drives a block without a driver therefore has to keep the driver's clock itself. [`Region`]
//! does: it holds the state words and the time of the last frame the block accepted, and
//! builds each frame's context as the frame driver does, the step being the frame time less
//! the previous accepted time and `0.0` at the initial frame.
//!
//! It dereferences to its words, so a test reads and writes them as it would a `Vec<u64>`.

use core::ops::{Deref, DerefMut};

use oce_model::{ParamTable, Value};

use crate::{Block, Ctx, Diagnostics};

/// State words and the time of the last accepted frame (`None` before the first).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Region {
    words: Vec<u64>,
    previous: Option<f64>,
}

impl Region {
    /// The region `block` seeds from `params`, before any frame.
    pub(crate) fn seeded(block: &dyn Block, params: &ParamTable) -> Self {
        let mut words = vec![0; block.state_len()];
        block.init_state(&mut words, params);
        Self {
            words,
            previous: None,
        }
    }

    /// Hand-built words as a completed frame at `previous` left them: a restored state.
    pub(crate) fn after(words: Vec<u64>, previous: f64) -> Self {
        Self {
            words,
            previous: Some(previous),
        }
    }

    /// The time of the last accepted frame of a region that has taken one.
    ///
    /// # Panics
    ///
    /// Panics on a region that has taken no frame.
    pub(crate) fn time(&self) -> f64 {
        self.previous.expect("a region after a frame")
    }

    /// The context of a frame at `t`, as the frame driver builds it for this region.
    pub(crate) fn ctx<'a>(&self, t: f64, diag: &'a dyn Diagnostics) -> Ctx<'a> {
        Ctx::new(t, diag)
            .with_initial(self.previous.is_none())
            .with_step(self.previous.map_or(0.0, |previous| t - previous))
    }

    /// Whether a frame at `t` ends an interval, so that the evaluator runs the advance pass:
    /// not at the initial frame, and not at a step equal to zero.
    pub(crate) fn advances_at(&self, t: f64) -> bool {
        self.previous.is_some_and(|previous| t - previous != 0.0)
    }

    /// Run one frame of `block` at `t` and accept it: the four passes in the evaluator's order,
    /// the advance skipped where the evaluator skips it. Returns the outputs in port order.
    pub(crate) fn frame(
        &mut self,
        block: &dyn Block,
        t: f64,
        inputs: &[Value],
        diag: &dyn Diagnostics,
    ) -> Vec<Value> {
        let cx = self.ctx(t, diag);
        if self.advances_at(t) {
            block.advance_state(&cx, &mut self.words);
        }
        let mut out = Vec::new();
        block.emit_from_state(&cx, inputs, &self.words, &mut |port, value| {
            assert_eq!(port, out.len(), "outputs must be emitted in port order");
            out.push(value);
        });
        block.update_state(&cx, inputs, &mut self.words);
        block.commit_state(&cx, inputs, &mut self.words);
        self.accept(t);
        out
    }

    /// What `block` would emit at `t`, on a copy of the words: the advance, where it runs, then
    /// the emit. The region is unchanged.
    pub(crate) fn emitted(&self, block: &dyn Block, t: f64, inputs: &[Value]) -> Vec<Value> {
        let cx = self.ctx(t, &crate::NoopDiagnostics);
        let mut words = self.words.clone();
        if self.advances_at(t) {
            block.advance_state(&cx, &mut words);
        }
        let mut out = Vec::new();
        block.emit_from_state(&cx, inputs, &words, &mut |port, value| {
            assert_eq!(port, out.len(), "outputs must be emitted in port order");
            out.push(value);
        });
        out
    }

    /// Record that the block accepted the frame at `t`: call after the frame's last pass.
    pub(crate) fn accept(&mut self, t: f64) {
        self.previous = Some(t);
    }
}

impl Deref for Region {
    type Target = Vec<u64>;

    fn deref(&self) -> &Vec<u64> {
        &self.words
    }
}

impl DerefMut for Region {
    fn deref_mut(&mut self) -> &mut Vec<u64> {
        &mut self.words
    }
}
