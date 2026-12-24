//! `CDL.Reals.IntegratorWithReset`: the integral of a held input, with a reset on an event.
//!
//! The class follows the convention of `docs/design/block-wise-hold.md` §1. An input is held
//! between frames at the value of the last accepted frame, and the state is carried over the
//! interval by its exact response to that held input: here `x + (k*v)*h`, `v` the held `u` and `h`
//! the frame driver's step ([`Ctx::step`]), not a word of the block's state. The advance pass does
//! it once per frame, before any block emits, so a frame shows the integral up to its own time. A
//! reset event is applied at the frame where the trigger rises, so that frame emits the reset
//! value (the HostTick v1 rule for events on a Boolean input, `docs/execution-profile.md`).
//!
//! Non-finite input *signals* propagate through the integral in reference execution; checked
//! execution refuses the frame that supplies one, when it stores the held word. Non-finite
//! *parameters* (`k`, `y_start`) are refused engine-wide at load and at `set_param` (issue #362).

use oce_model::{ParamTable, Value, determinism::canonicalize_real};

use crate::dynamics::forward_euler_accumulate;
use crate::numeric::{Probe, Site};
use crate::settled::{fire, settled_input};
use crate::{
    Block, BlockKind, BlockSignature, Ctx, EventInputRole, PortKind, emit_real, read_real,
};

pub(crate) const X_WORD: usize = 0;
const PREV_TRIGGER_WORD: usize = 1;
/// The held `u`: its value at the last accepted frame, integrated over the interval after it.
pub(crate) const HELD_U_WORD: usize = 2;
const STATE_WORDS: usize = 3;
const U_PORT: usize = 0;
const Y_RESET_IN_PORT: usize = 1;
const TRIGGER_PORT: usize = 2;
/// `u`, `y_reset_in`, `trigger`; the hidden settled values of `trigger` follow them.
const DECLARED_INPUTS: usize = 3;

/// Whether this frame is a reset event by the settled-value rule (issue #800): at a later frame
/// `trigger` rose from its stored `w` or rises to its settled value; at the initial frame
/// (initialisation leaves the `when` inactive) it fires on `i -> w -> s`.
fn reset_event(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> bool {
    let trigger = settled_input(inputs, TRIGGER_PORT, DECLARED_INPUTS, 0);
    fire(ctx.is_initial(), region[PREV_TRIGGER_WORD] != 0, trigger).any()
}

/// `CDL.Reals.IntegratorWithReset` — integrator of a held input with a reset on `trigger` events:
///
/// - Integrates `der(y) = k * u` (Buildings `Reals/IntegratorWithReset.mo`), with the gain `k`
///   defaulting to `1` exactly as upstream. `u` is held between frames, so the integral over an
///   interval is exactly `(k * u(k-1)) * h`: frame `k` emits the integral up to `t(k)`, of the
///   inputs of the frames before it.
/// - `[S]`, with `u` a loop cut: away from a reset, `y` is the state, which no input of the frame
///   enters. `trigger` and `y_reset_in` feed through to `y` (`y <- {y_reset_in, trigger}`),
///   because the frame of a reset emits that frame's `y_reset_in`. Feedback from `y` into either
///   of them is therefore an algebraic loop; a `CDL.Logical.Pre` on the trigger path (or a
///   `CDL.Discrete.UnitDelay` on the `y_reset_in` path) breaks it.
/// - The initial frame emits `y_start`: no interval ends there. A frame at the previous frame's
///   time integrates nothing either, and replaces the held `u`.
/// - Reset at the event (upstream `when trigger then reinit(y, y_reset_in)`): at a frame `k > 0`
///   where `trigger` fires by the settled-value rule of issue #800 (true and false at frame
///   `k - 1` for a level; every frame a pulse upstream is true; see
///   `docs/design/pulse-event-inputs.md`), frame `k` emits `y_reset_in` and stores it over the
///   integral, whose last interval lies before the event. The interval after the event starts from
///   the reset value. A held-high trigger does not reset again. The reset value is **not** scaled
///   by `k` (`reinit` assigns the state directly), and it is not trapped: a NaN or infinite
///   `y_reset_in` is emitted and stored as is (NaN canonicalized).
/// - Frame 0 is initialisation: the `when` is inactive there (Modelica 3.6 §8.6), so a `trigger`
///   already true at frame 0 does not reset; it becomes `pre(trigger)` for frame 1, and the first
///   reset is its next false-to-true transition.
/// - With inputs held between frames, OpenModelica 1.25.1 agrees at every frame
///   (`oce-conformance`'s `open_modelica_event_triggers.rs` and `open_modelica_integrator_ramp.rs`,
///   issues #670 and #1212).
///
/// State words: the integral, the previous `trigger`, the held `u`.
#[derive(Clone, Copy, Debug)]
pub struct IntegratorWithReset {
    pub(crate) k: f64,
    pub(crate) y_start: f64,
}

impl Default for IntegratorWithReset {
    fn default() -> Self {
        Self {
            k: 1.0,
            y_start: 0.0,
        }
    }
}

impl Block for IntegratorWithReset {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.IntegratorWithReset",
            inputs: &[PortKind::Real, PortKind::Real, PortKind::Boolean],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, _out_idx: usize) -> bool {
        in_idx == Y_RESET_IN_PORT || in_idx == TRIGGER_PORT
    }

    fn event_input_role(&self, in_idx: usize) -> Option<EventInputRole> {
        match in_idx {
            TRIGGER_PORT => Some(EventInputRole::Condition),
            Y_RESET_IN_PORT => Some(EventInputRole::ResetValue),
            _ => None,
        }
    }

    fn settled_event_inputs(&self) -> &[usize] {
        &[TRIGGER_PORT]
    }

    fn state_len(&self) -> usize {
        STATE_WORDS
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[X_WORD] = canonicalize_real(self.y_start).to_bits();
        region[PREV_TRIGGER_WORD] = 0;
        region[HELD_U_WORD] = 0.0f64.to_bits();
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        let x = f64::from_bits(region[X_WORD]);
        let held_u = f64::from_bits(region[HELD_U_WORD]);
        // The advance raises no fault: a reset at this frame may discard its result.
        let next = forward_euler_accumulate(Probe::default(), x, self.k * held_u, ctx.step());
        region[X_WORD] = canonicalize_real(next).to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let y = if reset_event(ctx, inputs, region) {
            read_real(inputs, Y_RESET_IN_PORT)
        } else {
            f64::from_bits(region[X_WORD])
        };
        emit_real(0, y, emit);
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        if reset_event(ctx, inputs, region) {
            let y_reset_in = canonicalize_real(read_real(inputs, Y_RESET_IN_PORT));
            region[X_WORD] = y_reset_in.to_bits();
        }
        let trigger = settled_input(inputs, TRIGGER_PORT, DECLARED_INPUTS, 0);
        region[PREV_TRIGGER_WORD] = u64::from(trigger.w);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let x = f64::from_bits(region[X_WORD]);
        ctx.numeric.observe(Site::State(X_WORD), x);
        let u = canonicalize_real(read_real(inputs, U_PORT));
        region[HELD_U_WORD] = ctx.numeric.state_bits(HELD_U_WORD, u);
    }
}
