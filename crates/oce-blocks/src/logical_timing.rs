//! Stateful `CDL.Logical` timing and hold blocks.
//!
//! The time-based blocks take each frame's step from the frame driver ([`Ctx::step`]: `0.0` at
//! the initial frame, otherwise the frame time less the previous accepted time) and its initial
//! flag ([`Ctx::is_initial`]). None stores a previous time, and none assumes a fixed step
//! (issue #1164). `TimerAccumulating` holds its `u` between frames and accumulates in the advance
//! pass (`docs/design/block-wise-hold.md`); the others do their timing in the emit and the update.
//!
//! State layouts, in words:
//!
//! | Class | Words |
//! | --- | --- |
//! | `Timer` | 0 entry time, 1 previous `u`, 2 `passed` |
//! | `TimerAccumulating` | 0 accumulated time, 1 previous and held `u`, 2 previous `reset` (`w`), 3 `passed` |
//! | `TrueDelay` | 0 timer, 1 previous `u`, 2 held output |
//! | `TrueFalseHold`, `TrueHoldWithReset` | 0 held output, 1 timer |

use oce_model::{
    ParamTable, Value,
    determinism::{canonicalize_real, det_max},
};

use crate::dwell::{dwell_passed_before, dwell_reached_with_probe};
use crate::numeric::{Expression, Site};
use crate::settled::{fire, settled_input};
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, emit_real, read_bool};

fn bool_word(b: bool) -> u64 {
    u64::from(b)
}

fn word_bool(w: u64) -> bool {
    w != 0
}

fn positive_duration(x: f64) -> f64 {
    det_max(x, 0.0)
}

pub(crate) const ACC_WORD: usize = 0;
pub(crate) const PREV_U_WORD: usize = 1;
const TIMER_PASSED_WORD: usize = 2;

/// `CDL.Logical.Timer` — elapsed time since the last rising edge of `u`.
///
/// Buildings `Controls/OBC/CDL/Logical/Timer.mo` computes elapsed time as
/// `time - entryTime`, a single subtraction from the stored rising-edge timestamp, instead of a
/// per-tick accumulation. The output resets to zero while `u` is false.
/// Outputs `(y, passed)`. `passed` is the upstream Modelica discrete latch: it initializes to
/// `t <= 0` (`pre(passed) = t <= 0`, so an input held false from the start reports `passed =
/// true` for the default non-positive threshold), a rising `u` re-arms it to `t <= 0`, crossing
/// the threshold `y >= t` while `u` is true sets it, a falling `u` clears it (`elsewhen not u`),
/// and it otherwise holds its previous value — no when-clause fires without an edge. `[S]`,
/// feedthrough `y,passed <- {u}`, not a loop cut.
///
/// The threshold crossing is the dwell-expiry rule (issue #883,
/// `docs/design/dwell-expiry-tolerance.md`): `passed` is set once `y` has reached `t` or is
/// within the tolerance of it, so a threshold of a whole number of frames passes at the frame it
/// names on a clock whose period is not a power of two. `y` is emitted as computed; a model that
/// compares `y` itself compares exactly. A threshold at or below 0 takes no tolerance.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timer {
    pub(crate) t: f64,
}

impl Timer {
    fn y_now(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> f64 {
        let u = read_bool(inputs, 0);
        if !u {
            return 0.0;
        }
        // A seeded region holds a false previous `u`, so the initial frame needs no test of
        // its own.
        if !word_bool(region[PREV_U_WORD]) {
            0.0
        } else {
            ctx.t() - f64::from_bits(region[ACC_WORD])
        }
    }

    fn passed_now(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64], live_y: f64) -> bool {
        let u = read_bool(inputs, 0);
        let prev_u = word_bool(region[PREV_U_WORD]);
        let pre_passed = word_bool(region[TIMER_PASSED_WORD]);
        if u && !prev_u {
            // Upstream `when u`: the first (highest-priority) clause re-arms the latch.
            self.t <= 0.0
        } else if u && dwell_reached_with_probe(ctx.numeric, live_y, self.t, self.t, ctx.t()) {
            // Upstream `elsewhen (u and time >= t + pre(entryTime))`.
            true
        } else if !u && prev_u {
            // Upstream `elsewhen not u`: a falling edge clears the latch.
            false
        } else {
            // No edge fired: the discrete latch holds its previous value.
            pre_passed
        }
    }
}

impl Block for Timer {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Timer",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Real, PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx < 2
    }

    fn state_len(&self) -> usize {
        3
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[ACC_WORD] = 0.0f64.to_bits();
        region[PREV_U_WORD] = 0;
        region[TIMER_PASSED_WORD] = bool_word(self.t <= 0.0);
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let y = self.y_now(ctx, inputs, region);
        let passed = self.passed_now(ctx, inputs, region, y);
        emit_real(0, y, emit);
        emit(1, Value::Boolean(passed));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let u = read_bool(inputs, 0);
        let y = self.y_now(ctx, inputs, region);
        let passed = self.passed_now(&ctx.already_emitted(), inputs, region, y);
        if u && !word_bool(region[PREV_U_WORD]) {
            region[ACC_WORD] = ctx.numeric.state_bits(ACC_WORD, ctx.t());
        }
        region[PREV_U_WORD] = bool_word(u);
        region[TIMER_PASSED_WORD] = bool_word(passed);
    }
}

const TA_PREV_RESET_WORD: usize = 2;
const TA_PASSED_WORD: usize = 3;

/// `CDL.Logical.TimerAccumulating` — accumulated true-time, cleared by a `reset` event. `reset`
/// takes the settled-value rule of issue #800 (`docs/design/pulse-event-inputs.md`; its previous
/// word holds `w`, read only by the event test), so a pulse true on consecutive frames resets at
/// each; `u`, read for its duration, keeps the rising edge.
/// Outputs `(y, passed)`. `u` is held between frames, so an interval is accumulated when `u` was
/// true at its start, the last one of each true run included (upstream's `yAcc = pre(y)` at a
/// falling `u`); `y` holds while `u` is false, and reset clears it to zero. `passed` is a Modelica
/// discrete latch: reset sets it to `t <= 0`, a rising `u` samples the accumulated value before the
/// new interval, crossing the threshold while `u` is true sets it, and `not u` holds the previous
/// value. `[S]`, feedthrough `y,passed <- {u,reset}`, not a loop cut: `passed` reads this frame's
/// `u`, and upstream's `y` depends on `u` structurally.
///
/// Both comparisons of the accumulated time with the threshold, while `u` is true and at a
/// rising `u`, are the dwell-expiry rule (issue #883, `docs/design/dwell-expiry-tolerance.md`):
/// reached, or within the tolerance. They are the same comparison of one value with one
/// threshold, so a `passed` set inside the tolerance is not cleared at the next rising edge.
/// `y` is emitted as computed. A threshold at or below 0 takes no tolerance.
///
/// **A falling `u`.** The threshold may have been crossed inside the interval that ends at the
/// frame where `u` falls, while `u` was still true, and then `passed` is true from that frame on.
/// A crossing at the falling frame itself does not set it: "In the limiting case where the timer
/// value reaches the threshold `t` and the input `u` becomes `false` simultaneously, the output
/// `passed` remains `false`" (`TimerAccumulating.mo`). An accumulated time within the dwell-expiry
/// tolerance of the threshold, on either side, is such a crossing. The next rising `u` then finds
/// the threshold reached and sets `passed`, as upstream's `passed = t <= yAcc` does.
///
/// **A limit on a negative clock.** The tolerance's unit is that of the frame time, which
/// shrinks as a negative clock runs toward zero. If the clock passes a power of two toward zero
/// between the frame that set `passed` and a later rising edge of `u`, with no accumulation in
/// between, the edge can find the same accumulated time outside its smaller tolerance and clear
/// `passed` for the frames until the threshold comparison sets it again: true, false, true.
/// For a threshold of 10 s it takes an accumulated time between 4.9e-7 s and 9.6e-7 s short and
/// a clock crossing `-2^30` s. A clock at or above 0 cannot do it (design note, section 2.4;
/// accepted by the lead session on 2026-12-04, not an owner ruling).
#[derive(Clone, Copy, Debug, Default)]
pub struct TimerAccumulating {
    pub(crate) t: f64,
}

impl TimerAccumulating {
    /// Whether `when reset` fires at this frame, by the settled-value rule (issue #800): at the
    /// initial frame (initialisation leaves the `when` inactive) it fires on `i -> w -> s`.
    fn reset_event(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> bool {
        let reset = settled_input(inputs, 1, 2, 0);
        fire(
            ctx.is_initial(),
            word_bool(region[TA_PREV_RESET_WORD]),
            reset,
        )
        .any()
    }

    /// The accumulated time at this frame: the advance added the interval that ends here.
    fn y_now(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> f64 {
        if Self::reset_event(ctx, inputs, region) {
            0.0
        } else {
            f64::from_bits(region[ACC_WORD])
        }
    }

    fn passed_now(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> bool {
        let u = read_bool(inputs, 0);
        let held_u = word_bool(region[PREV_U_WORD]);
        let pre_passed = word_bool(region[TA_PASSED_WORD]);
        let acc = f64::from_bits(region[ACC_WORD]);
        let reached = || dwell_reached_with_probe(ctx.numeric, acc, self.t, self.t, ctx.t());
        if Self::reset_event(ctx, inputs, region) {
            self.t <= 0.0
        } else if u && !held_u {
            // Upstream `when u then passed = t <= yAcc`: the same value against the same
            // threshold as the clause below, so the same rule, or a `passed` set inside the
            // tolerance would be cleared here.
            reached()
        } else if u {
            // Upstream `elsewhen u and time >= t + entryTime - yAcc`.
            pre_passed || reached()
        } else if held_u {
            // The same clause, if it fired inside the interval that ends at this falling edge;
            // upstream `elsewhen not u then passed = pre(passed)` keeps what it found.
            pre_passed || dwell_passed_before(acc, self.t, self.t, ctx.t())
        } else {
            pre_passed
        }
    }
}

impl Block for TimerAccumulating {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.TimerAccumulating",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Real, PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx < 2 && out_idx < 2
    }

    fn settled_event_inputs(&self) -> &[usize] {
        &[1]
    }

    fn state_len(&self) -> usize {
        4
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[ACC_WORD] = 0.0f64.to_bits();
        region[PREV_U_WORD] = 0;
        region[TA_PREV_RESET_WORD] = 0;
        region[TA_PASSED_WORD] = bool_word(self.t <= 0.0);
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        if word_bool(region[PREV_U_WORD]) {
            let acc = f64::from_bits(region[ACC_WORD]) + ctx.step();
            region[ACC_WORD] = canonicalize_real(acc).to_bits();
        }
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_real(0, Self::y_now(ctx, inputs, region), emit);
        emit(1, Value::Boolean(self.passed_now(ctx, inputs, region)));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let acc = Self::y_now(ctx, inputs, region);
        let passed = self.passed_now(&ctx.already_emitted(), inputs, region);
        region[ACC_WORD] = acc.to_bits();
        region[TA_PREV_RESET_WORD] = bool_word(settled_input(inputs, 1, 2, 0).w);
        region[TA_PASSED_WORD] = bool_word(passed);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let acc = f64::from_bits(region[ACC_WORD]);
        ctx.numeric.observe(Site::State(ACC_WORD), acc);
        // The previous `u` of the next frame's edge tests is also the `u` held until it.
        region[PREV_U_WORD] = bool_word(read_bool(inputs, 0));
    }
}

pub(crate) const TD_TIMER_WORD: usize = 0;
pub(crate) const TD_PREV_U_WORD: usize = 1;
pub(crate) const TD_HELD_WORD: usize = 2;

/// `CDL.Logical.TrueDelay` — delays rising edges by `delayTime`; falling edges pass immediately.
/// `[S]`, feedthrough `y <- {u}`, not a loop cut.
///
/// The delay has run once the summed timer has reached `delayTime` or is within the tolerance
/// of the dwell-expiry rule (issue #883, `docs/design/dwell-expiry-tolerance.md`), so a delay of
/// a whole number of frames ends at the frame it names on a clock whose period is not a power
/// of two. A `delayTime` at or below 0 takes no tolerance.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrueDelay {
    pub(crate) delay_time: f64,
    pub(crate) delay_on_init: bool,
}

impl TrueDelay {
    fn output_and_timer(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> (bool, f64) {
        let u = read_bool(inputs, 0);
        if !u {
            return (false, 0.0);
        }
        let first = ctx.is_initial();
        let held = word_bool(region[TD_HELD_WORD]);
        let prev_u = word_bool(region[TD_PREV_U_WORD]);
        let delay = positive_duration(self.delay_time);
        if first {
            if self.delay_on_init && delay > 0.0 {
                (false, 0.0)
            } else {
                (true, delay)
            }
        } else if held {
            (true, delay)
        } else if !prev_u {
            (delay <= 0.0, 0.0)
        } else {
            let timer = f64::from_bits(region[TD_TIMER_WORD]) + ctx.step();
            (
                dwell_reached_with_probe(
                    ctx.numeric,
                    ctx.numeric.real(Expression::DelayElapsedTime, timer),
                    delay,
                    delay,
                    ctx.t(),
                ),
                timer,
            )
        }
    }
}

impl Block for TrueDelay {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.TrueDelay",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        3
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[TD_TIMER_WORD] = 0.0f64.to_bits();
        region[TD_PREV_U_WORD] = 0;
        region[TD_HELD_WORD] = 0;
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(
            0,
            Value::Boolean(self.output_and_timer(ctx, inputs, region).0),
        );
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let (y, timer) = self.output_and_timer(&ctx.already_emitted(), inputs, region);
        region[TD_TIMER_WORD] = if !y && read_bool(inputs, 0) {
            ctx.numeric.state_bits(TD_TIMER_WORD, timer)
        } else {
            timer.to_bits()
        };
        region[TD_PREV_U_WORD] = bool_word(read_bool(inputs, 0));
        region[TD_HELD_WORD] = bool_word(y);
    }
}

pub(crate) const HOLD_HELD_WORD: usize = 0;
pub(crate) const HOLD_TIMER_WORD: usize = 1;

/// `CDL.Logical.TrueFalseHold` — minimum dwell time for both true and false output states.
/// `[S]`, feedthrough `y <- {u}`, not a loop cut.
///
/// A hold has run once the summed timer has reached its duration or is within the tolerance of
/// the dwell-expiry rule (issue #883, `docs/design/dwell-expiry-tolerance.md`). A duration at or
/// below 0 takes no tolerance.
///
/// The registry factory is the source of truth for parameter defaults: `falseHoldDuration` defaults
/// to the resolved `trueHoldDuration`, while the bare Rust [`Default`] uses zero durations.
#[derive(Clone, Copy, Debug)]
pub struct TrueFalseHold {
    pub(crate) true_hold_duration: f64,
    pub(crate) false_hold_duration: f64,
}

impl Default for TrueFalseHold {
    fn default() -> Self {
        Self {
            true_hold_duration: 0.0,
            false_hold_duration: 0.0,
        }
    }
}

impl TrueFalseHold {
    fn output_and_timer(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> (bool, f64) {
        let u = read_bool(inputs, 0);
        if ctx.is_initial() {
            return (u, 0.0);
        }
        let held = word_bool(region[HOLD_HELD_WORD]);
        let timer = f64::from_bits(region[HOLD_TIMER_WORD]) + ctx.step();
        if u == held {
            (held, timer)
        } else {
            let required = if held {
                positive_duration(self.true_hold_duration)
            } else {
                positive_duration(self.false_hold_duration)
            };
            if dwell_reached_with_probe(
                ctx.numeric,
                ctx.numeric.real(Expression::HoldTimer, timer),
                required,
                required,
                ctx.t(),
            ) {
                (u, 0.0)
            } else {
                (held, timer)
            }
        }
    }
}

impl Block for TrueFalseHold {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.TrueFalseHold",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        2
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[HOLD_HELD_WORD] = 0;
        region[HOLD_TIMER_WORD] = 0.0f64.to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(
            0,
            Value::Boolean(self.output_and_timer(ctx, inputs, region).0),
        );
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let (y, timer) = self.output_and_timer(&ctx.already_emitted(), inputs, region);
        region[HOLD_HELD_WORD] = bool_word(y);
        region[HOLD_TIMER_WORD] = ctx.numeric.state_bits(HOLD_TIMER_WORD, timer);
    }
}

/// `CDL.Logical.TrueHoldWithReset` — true output is held for at least `duration`; `clr` resets.
/// `[S]`, feedthrough `y <- {u, clr}`, not a loop cut.
///
/// The hold goes on while `timer < duration` and the dwell-expiry rule (issue #883,
/// `docs/design/dwell-expiry-tolerance.md`) does not find `duration` reached: it is released at
/// `duration`, or within the tolerance before it. The strict comparison is kept beside the
/// rule so that a timer word that is NaN (the state validator does not refuse one) releases
/// the hold, as it always has; the rule alone answers "not reached" for a NaN.
///
/// The min-hold behaviour follows the CDL specification's Logical block catalog
/// (`obc.lbl.gov/specification`), which still lists this class although current Buildings master
/// does not carry the `.mo` — it is equivalent to [`TrueFalseHold`] with `falseHoldDuration = 0`.
///
/// **The two-input interface is ours, not the catalog's.** The catalog declares `TrueHoldWithReset`
/// with a single `BooleanInput u`, a `BooleanOutput y`, and a `Real duration` — no clear connector.
/// The second input here is a deliberate local extension, carried per `_spec/03-block-library.md`
/// (`u:B,clr:B → y:B`). An earlier revision of this comment cited the catalog as the oracle for the
/// *interface* as well as the behaviour; that was wrong, and it went unchallenged for four review
/// passes. One consequence is worth stating rather than discovering: a conforming single-input
/// `TrueHoldWithReset` document is rejected by the resolver's arity guard. Whether to keep the
/// extension, alias it, or drop to the catalog interface is a tracked owner decision
/// (`_spec/oce_gap_specs_v2/01-gap-inventory.md`) and is not settled here.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrueHoldWithReset {
    pub(crate) duration: f64,
}

impl TrueHoldWithReset {
    fn output_and_timer(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> (bool, f64) {
        let u = read_bool(inputs, 0);
        let clr = read_bool(inputs, 1);
        if clr {
            return (false, 0.0);
        }
        if ctx.is_initial() {
            return (u, 0.0);
        }
        let held = word_bool(region[HOLD_HELD_WORD]);
        let timer = if held {
            f64::from_bits(region[HOLD_TIMER_WORD]) + ctx.step()
        } else {
            0.0
        };
        let duration = positive_duration(self.duration);
        // The exact `<` stays beside the rule: a NaN timer (a restored word the validator does
        // not check) fails it and releases, where the rule alone would answer "not reached".
        let y = u
            || (held
                && ctx.numeric.real(Expression::HoldTimer, timer) < duration
                && !dwell_reached_with_probe(ctx.numeric, timer, duration, duration, ctx.t()));
        let next_timer = if y {
            if held { timer } else { 0.0 }
        } else {
            0.0
        };
        (y, next_timer)
    }
}

impl Block for TrueHoldWithReset {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.TrueHoldWithReset",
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

    fn state_len(&self) -> usize {
        2
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[HOLD_HELD_WORD] = 0;
        region[HOLD_TIMER_WORD] = 0.0f64.to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(
            0,
            Value::Boolean(self.output_and_timer(ctx, inputs, region).0),
        );
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let (y, timer) = self.output_and_timer(&ctx.already_emitted(), inputs, region);
        region[HOLD_HELD_WORD] = bool_word(y);
        region[HOLD_TIMER_WORD] = ctx.numeric.state_bits(HOLD_TIMER_WORD, timer);
    }
}
