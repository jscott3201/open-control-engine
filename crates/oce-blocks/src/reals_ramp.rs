//! Stateful base `CDL.Reals.Ramp` rate limiter.
//!
//! This is the base Reals block, not `CDL.Reals.Sources.Ramp`. It follows the convention of
//! `docs/design/block-wise-hold.md` §1 and shares its step, `held_input`'s [`slew_step`], with
//! `LimitSlewRate`: while `active` was true at the last accepted frame, the internal value takes
//! the exact response to that frame's `u` over the interval. The `active` input selects limited
//! output or same-tick pass-through, and a rising one reinitializes the internal value.

use oce_model::{ParamTable, Value, determinism::canonicalize_real};

use crate::held_input::slew_step;
use crate::numeric::Site;
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, emit_real, read_bool, read_real};

const CDL_EPS: f64 = 1e-15;
const CDL_SMALL: f64 = 1e-37;

const U_PORT: usize = 0;
const ACTIVE_PORT: usize = 1;

pub(crate) const Y_INTERNAL_WORD: usize = 0;
/// `pre(active)`, which is also the held `active`: one word serves both, because a frame's last
/// pass leaves the event memory of an input equal to its held value (the note's §1).
pub(crate) const PREV_ACTIVE_WORD: usize = 1;
/// The held `u`: its value at the last accepted frame.
pub(crate) const HELD_U_WORD: usize = 2;
const STATE_LEN: usize = 3;

fn bool_word(value: bool) -> u64 {
    u64::from(value)
}

fn word_bool(word: u64) -> bool {
    word != 0
}

/// Whether `active` rises at this frame. At the initial frame there is no previous value, and the
/// block starts from `u` either way (the initial equation `y_internal = u`).
fn active_rises(ctx: &Ctx<'_>, active: bool, region: &[u64]) -> bool {
    active && (ctx.is_initial() || !word_bool(region[PREV_ACTIVE_WORD]))
}

/// `CDL.Reals.Ramp` — rate-limit `u` while `active`, otherwise pass `u` through (Buildings
/// `Reals/Ramp.mo`, pin `a131864`).
///
/// Parameters are `raisingSlewRate` in units of value/second, `fallingSlewRate`, and derivative
/// time constant `Td` in seconds. Source parameter bounds use `CDL.Constants.small = 1e-37` and
/// `CDL.Constants.eps = 1e-15`; validation rejects out-of-range resolved parameters, while direct
/// construction floors to those source constants to avoid division by zero. The block has current
/// input feedthrough on both `u` and `active`.
///
/// - **Over an interval** that starts with `active` true, the internal value takes the exact
///   response of `der(y) = clamp((u-y)/Td, fallingSlewRate, raisingSlewRate)` to the `u` of the
///   frame that starts it. Over any other interval it is frozen.
/// - **The output** is that value while `active` is true, up to the frame's own time, and `u`
///   otherwise. At the frame where `active` rises it is `u`, which reinitialises the internal value;
///   at the frame where `active` falls it is `u` at once, without a limit.
/// - A frame at the previous frame's time keeps the internal value and replaces the held inputs.
/// - **NaN sticks until `active` next rises** (decision D7 of the design note). In reference
///   execution a NaN `u` while `active` makes the internal value NaN from the next frame on; the
///   source reinitialises it only on a rising `active`. A repeated time that replaces the NaN keeps
///   it out, except where the internal value starts from it: at the first frame, or where `active`
///   rises. An infinite `u` moves the value at the finite rate, or is its start there.
///   Checked execution refuses the frame that supplies either.
///
/// State words: the internal value, the previous `active`, the held `u`.
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    /// Maximum rising slew rate.
    pub(crate) raising_slew_rate: f64,
    /// Maximum falling slew rate.
    pub(crate) falling_slew_rate: f64,
    /// Derivative time constant in seconds.
    pub(crate) td: f64,
}

impl Default for Ramp {
    fn default() -> Self {
        let raising_slew_rate = 1.0;
        Self {
            raising_slew_rate,
            falling_slew_rate: -raising_slew_rate,
            td: raising_slew_rate * 0.001,
        }
    }
}

impl Ramp {
    fn rising(self) -> f64 {
        if self.raising_slew_rate >= CDL_SMALL {
            self.raising_slew_rate
        } else {
            CDL_SMALL
        }
    }

    fn falling(self) -> f64 {
        if self.falling_slew_rate <= -CDL_SMALL {
            self.falling_slew_rate
        } else {
            -self.rising()
        }
    }

    fn td_eff(self) -> f64 {
        if self.td >= CDL_EPS { self.td } else { CDL_EPS }
    }
}

impl Block for Ramp {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Ramp",
            inputs: &[PortKind::Real, PortKind::Boolean],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        out_idx == 0 && (in_idx == U_PORT || in_idx == ACTIVE_PORT)
    }

    fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[Y_INTERNAL_WORD] = 0.0f64.to_bits();
        region[PREV_ACTIVE_WORD] = 0;
        region[HELD_U_WORD] = 0.0f64.to_bits();
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        if !word_bool(region[PREV_ACTIVE_WORD]) {
            // The source's `thr` is 0 while `active` is false.
            return;
        }
        let y_internal = f64::from_bits(region[Y_INTERNAL_WORD]);
        let held_u = f64::from_bits(region[HELD_U_WORD]);
        // The advance raises no fault: this frame may turn `active` off and never show its result.
        let next = slew_step(
            y_internal,
            held_u,
            self.td_eff(),
            ctx.step(),
            self.falling(),
            self.rising(),
        );
        region[Y_INTERNAL_WORD] = canonicalize_real(next).to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let active = read_bool(inputs, ACTIVE_PORT);
        let y = if active && !active_rises(ctx, active, region) {
            f64::from_bits(region[Y_INTERNAL_WORD])
        } else {
            ctx.real_input(inputs, U_PORT)
        };
        emit_real(0, y, emit);
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let active = read_bool(inputs, ACTIVE_PORT);
        if ctx.is_initial() || active_rises(ctx, active, region) {
            let u = canonicalize_real(read_real(inputs, U_PORT));
            region[Y_INTERNAL_WORD] = u.to_bits();
        }
        region[PREV_ACTIVE_WORD] = bool_word(active);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let u = canonicalize_real(read_real(inputs, U_PORT));
        region[HELD_U_WORD] = u.to_bits();
        // Inactive, no later frame reads either word: the next rising `active` replaces both.
        if read_bool(inputs, ACTIVE_PORT) {
            let y_internal = f64::from_bits(region[Y_INTERNAL_WORD]);
            ctx.numeric
                .observe(Site::State(Y_INTERNAL_WORD), y_internal);
            ctx.numeric.observe(Site::State(HELD_U_WORD), u);
        }
    }
}
