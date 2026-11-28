//! Stateful `CDL.Logical` edge and latch blocks.
//!
//! These blocks all feed through on their current Boolean inputs: their outputs compare current
//! inputs with prior state or apply same-tick set/clear decisions. They are stateful but not loop
//! cuts (`01` §4.3), unlike `Logical.Pre`.

use alloc::{format, string::String};

use oce_model::{ParamTable, Value};

use crate::settled::{Settled, settled_input};
use crate::{Block, BlockKind, BlockSignature, Ctx, EventSignal, PortKind, read_bool};

/// One iteration of `Latch` or `Toggle`'s `when` within a frame's event iteration: whether `u`
/// rose, whether `clr` rose, and the two inputs' values in that iteration.
#[derive(Clone, Copy)]
struct Iteration {
    u_rose: bool,
    clr_rose: bool,
    u: bool,
    clr: bool,
}

/// The two iterations of a frame (issue #800, design note `docs/design/pulse-event-inputs.md`).
///
/// At a later frame each input goes `before -> v -> s`, and its before is its stored `w(k-1)`:
/// the cone at the previous frame's levels with every pulse and sample false, which is the
/// input's left limit at this frame's instant. `clr`'s is stored as `u`'s is (issue #810), so
/// `when clr` fires on `clr`'s rise and a `clr` that was already true before the frame does not
/// clear (a negated sample, true between instants and false at one). At the initial frame `v` is
/// the cone at initialisation `i` and the inputs go `i -> w -> s` (decision 3 as revised).
fn iterations(u: Settled, clr: Settled, before: Before, initial: bool) -> [Iteration; 2] {
    let (u0, u1, clr0, clr1) = if initial {
        (u.v, u.w, clr.v, clr.w)
    } else {
        (before.u, u.v, before.clr, clr.v)
    };
    [
        Iteration {
            u_rose: u1 && !u0,
            clr_rose: clr1 && !clr0,
            u: u1,
            clr: clr1,
        },
        Iteration {
            u_rose: u.s && !u1,
            clr_rose: clr.s && !clr1,
            u: u.s,
            clr: clr.s,
        },
    ]
}

/// The two inputs' values before a frame: the `w` each took at the previous frame.
#[derive(Clone, Copy)]
struct Before {
    u: bool,
    clr: bool,
}

/// Bit 0 of the event word: `u`'s `w` at the last frame.
const BEFORE_U: u64 = 1;
/// Bit 1 of the event word: `clr`'s `w` at the last frame.
const BEFORE_CLR: u64 = 2;

/// The state contract's check of the event word at `region[index]`: `u`'s previous `w` in
/// bit 0 and `clr`'s in bit 1 (issue #810). A word with any other bit set, or a missing word,
/// is no state `Latch` or `Toggle` writes and is refused with a message naming it.
pub(crate) fn validate_event_word(region: &[u64], index: usize) -> Result<(), String> {
    match region.get(index) {
        Some(value) if *value <= (BEFORE_U | BEFORE_CLR) => Ok(()),
        Some(value) => Err(format!(
            "word {index} is not a latch event word (bits 0 and 1 only): {value}"
        )),
        None => Err(format!("latch event word {index} is missing")),
    }
}

/// Decode the event word (state word 1). Only the two defined bits are read.
fn before(word: u64) -> Before {
    Before {
        u: word & BEFORE_U != 0,
        clr: word & BEFORE_CLR != 0,
    }
}

/// The event word after a frame: `u`'s `w` in bit 0 and `clr`'s in bit 1.
fn event_word(u: Settled, clr: Settled) -> u64 {
    (if u.w { BEFORE_U } else { 0 }) | (if clr.w { BEFORE_CLR } else { 0 })
}

/// `u` and `clr` with their settled values, when the graph appended them.
fn latch_inputs(inputs: &[Value]) -> (Settled, Settled) {
    (
        settled_input(inputs, 0, 2, 0),
        settled_input(inputs, 1, 2, 1),
    )
}

fn bool_word(b: bool) -> u64 {
    u64::from(b)
}

fn word_bool(w: u64) -> bool {
    w != 0
}

/// `CDL.Logical.FallingEdge` — true exactly on a `true -> false` transition.
/// `[S]`, feedthrough `y <- {u}`, not a loop cut. Its output is a pulse to an event input's cone
/// (issue #800, [`crate::EventSignal::Pulse`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct FallingEdge {
    pub(crate) pre_u_start: bool,
}

impl Block for FallingEdge {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.FallingEdge",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Pulse
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        1
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = bool_word(self.pre_u_start);
    }

    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let u = read_bool(inputs, 0);
        emit(0, Value::Boolean(word_bool(region[0]) && !u));
    }

    fn update_state(&self, _ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = bool_word(read_bool(inputs, 0));
    }
}

/// `CDL.Logical.Change` — true when the current Boolean input differs from the prior input.
/// `[S]`, feedthrough `y <- {u}`, not a loop cut. Its output is a pulse to an event input's cone
/// (issue #800, [`crate::EventSignal::Pulse`]): Modelica's `change(u)` is true only at the
/// instant, so an event input it feeds fires on every frame it is true.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogicalChange {
    pub(crate) pre_u_start: bool,
}

impl Block for LogicalChange {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Change",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Pulse
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        1
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = bool_word(self.pre_u_start);
    }

    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(
            0,
            Value::Boolean(read_bool(inputs, 0) != word_bool(region[0])),
        );
    }

    fn update_state(&self, _ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = bool_word(read_bool(inputs, 0));
    }
}

/// `CDL.Logical.Latch` — clear-dominant set/reset latch.
/// `[S]`, feedthrough `y <- {u, clr}`, not a loop cut. Both inputs take the settled-value rule of
/// issue #800 (`docs/design/pulse-event-inputs.md`), and `when {clr, u} then y = not clr and u`
/// (`Latch.mo`) is evaluated per iteration of the frame's event iteration: in the first
/// (before -> during) if `u` or `clr` rose from its stored `w(k-1)`, with the frame values; in
/// the second (during -> settled) if either rose, with the settled values. `clr` clears on its
/// rise, as `Latch.mo` documents it ("The output remains `true` until the clear input `clr`
/// rises from `false` to `true`"): a `clr` already true before the frame fires nothing, so a
/// latch set at a sample instant stays set while a negated sample holds `clr` true between
/// instants (issue #810).
///
/// State: word 0 is the output; word 1 is the event word, which only the event test reads:
/// bit 0 `u`'s `w` at the last frame, bit 1 `clr`'s, every other bit zero (a word above 3 is
/// refused on restore). At the initial frame (decision 3 as revised) the initial equation reads
/// the cones at initialisation `i` (pulses at their frame value, samples false), then the `when`
/// runs on the two steps `i -> w -> s`. Where no pulse or sample is upstream (`i = v = s`) this
/// is the clear-dominant rising-edge latch, bit for bit in its outputs. Never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Latch;

impl Latch {
    fn output(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> bool {
        let (u, clr) = latch_inputs(inputs);
        let held = word_bool(region[0]);
        let initial = ctx.is_initial();
        // At the initial frame `v` is the cone at initialisation `i`: the initial equation first.
        let start = if initial {
            !clr.v && (u.v || held)
        } else {
            held
        };
        iterations(u, clr, before(region[1]), initial)
            .iter()
            .fold(start, |y, it| {
                if it.u_rose || it.clr_rose {
                    !it.clr && it.u
                } else {
                    y
                }
            })
    }
}

impl Block for Latch {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Latch",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx < 2 && out_idx == 0
    }

    fn settled_event_inputs(&self) -> &[usize] {
        &[0, 1]
    }

    fn state_len(&self) -> usize {
        2
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = 0;
        region[1] = 0;
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Boolean(Self::output(ctx, inputs, region)));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = bool_word(Self::output(ctx, inputs, region));
        let (u, clr) = latch_inputs(inputs);
        region[1] = event_word(u, clr);
    }
}

/// `CDL.Logical.Toggle` — clear-dominant toggle on each event of `u`.
/// `[S]`, feedthrough `y <- {u, clr}`, not a loop cut. Both inputs take the settled-value rule of
/// issue #800 as `Latch`'s do, and `Toggle.mo`'s `when`/`elsewhen` chain is evaluated per
/// iteration: `u` rising with `clr` false toggles, otherwise `clr` rising (`elsewhen clr`)
/// clears, otherwise the output holds (a falling `u` keeps `pre(y)`). State is `Latch`'s: word 0
/// the output, word 1 the event word (bit 0 `u`'s `w` at the last frame, bit 1 `clr`'s, issue
/// #810; a word above 3 is refused on restore). The initial frame applies `when initial() then
/// y = if clr then false else u` to the cones at initialisation `i`, then the chain on the two
/// steps `i -> w -> s` (decision 3 as revised). Never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Toggle;

impl Toggle {
    fn output(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> bool {
        let (u, clr) = latch_inputs(inputs);
        let held = word_bool(region[0]);
        let initial = ctx.is_initial();
        // At the initial frame `v` is the cone at initialisation `i`: `when initial()` first.
        let start = if initial {
            !clr.v && if u.v { !held } else { held }
        } else {
            held
        };
        iterations(u, clr, before(region[1]), initial)
            .iter()
            .fold(start, |y, it| {
                if !it.clr && it.u_rose {
                    !y
                } else if it.clr_rose {
                    false
                } else {
                    y
                }
            })
    }
}

impl Block for Toggle {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Toggle",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx < 2 && out_idx == 0
    }

    fn settled_event_inputs(&self) -> &[usize] {
        &[0, 1]
    }

    fn state_len(&self) -> usize {
        2
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = 0;
        region[1] = 0;
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Boolean(Self::output(ctx, inputs, region)));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = bool_word(Self::output(ctx, inputs, region));
        let (u, clr) = latch_inputs(inputs);
        region[1] = event_word(u, clr);
    }
}
