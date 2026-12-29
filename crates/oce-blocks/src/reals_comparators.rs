//! Scalar `CDL.Reals` comparator blocks (`03` §4.1).
//!
//! Reals comparators use the Buildings asymmetric hysteresis band: set at the bare comparison point
//! and reset at `point - h` for `Greater*` or `point + h` for `Less*` (not a ±h/2 band). As in their
//! sources, there is a band only from `h = 1e-10` on; below that they compare without memory.
//! Comparator comparisons with NaN are false, so a held hysteretic latch resets to false.
//! Runtime non-finite *signal* diagnostics remain deferred; non-finite *parameters* (`t`, `h`,
//! `uLow`, `uHigh`) are refused engine-wide at load and at `set_param` (issue #362).

use crate::numeric::Expression;
use oce_model::{ParamTable, Value};

use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, read_real};

/// The smallest hysteresis with which `Greater`, `GreaterThreshold`, `Less` and `LessThreshold`
/// remember their output: `have_hysteresis=h >= 1E-10` in `Greater.mo` line 22,
/// `GreaterThreshold.mo` line 21, `Less.mo` line 21 and `LessThreshold.mo` line 20.
const SMALLEST_HYSTERESIS: f64 = 1e-10;

/// Whether the source has its inner block with `pre(y)`. If not, `y` is the plain comparison
/// (`y=u > t`, `GreaterThreshold.mo` line 46), whatever the output was before.
fn has_hysteresis(h: f64) -> bool {
    h >= SMALLEST_HYSTERESIS
}

/// Whether the block has a state word, which holds its previous output. A positive `h` below
/// [`SMALLEST_HYSTERESIS`] has the word too, and [`above`] and [`below`] do not read it: the state
/// layout of such a block stayed when it stopped remembering (issue #1429).
fn has_state_word(h: f64) -> bool {
    h > 0.0
}

fn kind_for_h(h: f64) -> BlockKind {
    if has_state_word(h) {
        BlockKind::Stateful
    } else {
        BlockKind::Algebraic
    }
}

fn state_len_for_h(h: f64) -> usize {
    usize::from(has_state_word(h))
}

fn prev_bool(region: &[u64]) -> bool {
    region.first().copied().unwrap_or(0) != 0
}

fn write_bool(region: &mut [u64], value: bool) {
    if let Some(word) = region.first_mut() {
        *word = u64::from(value);
    }
}

fn emit_bool(value: bool, emit: &mut dyn FnMut(usize, Value)) {
    emit(0, Value::Boolean(value));
}

/// `u > threshold`, or `u > threshold - h` while the output is on and there is a hysteresis.
fn above(ctx: &Ctx<'_>, u: f64, threshold: f64, h: f64, prev: bool) -> bool {
    u > if prev && has_hysteresis(h) {
        ctx.numeric
            .real(Expression::LowerHysteresisThreshold, threshold - h)
    } else {
        threshold
    }
}

/// `u < threshold`, or `u < threshold + h` while the output is on and there is a hysteresis.
fn below(ctx: &Ctx<'_>, u: f64, threshold: f64, h: f64, prev: bool) -> bool {
    u < if prev && has_hysteresis(h) {
        ctx.numeric
            .real(Expression::UpperHysteresisThreshold, threshold + h)
    } else {
        threshold
    }
}

/// `CDL.Reals.Greater` — `y = u1 > u2` with optional hysteresis `h` (`03` §4.1).
/// Param-dependent `[A]`/`[S]`: `h == 0` is combinational, `h > 0` stores `pre(y)` in one word.
/// The output depends on that word only from `h = 1e-10` on, as in the source.
/// Full feedthrough in both modes: even stateful hysteresis is **not** a loop cut (R-REALS-1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Greater {
    pub(crate) h: f64,
    pub(crate) pre_y_start: bool,
}

impl Greater {
    fn y_no_h(inputs: &[Value]) -> bool {
        read_real(inputs, 0) > read_real(inputs, 1)
    }

    fn y_h(&self, ctx: &Ctx<'_>, inputs: &[Value], prev: bool) -> bool {
        above(
            ctx,
            ctx.real_input(inputs, 0),
            ctx.real_input(inputs, 1),
            self.h,
            prev,
        )
    }
}

impl Block for Greater {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Greater",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        kind_for_h(self.h)
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        state_len_for_h(self.h)
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        write_bool(region, self.pre_y_start);
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_bool(Self::y_no_h(inputs), emit);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_bool(self.y_h(ctx, inputs, prev_bool(region)), emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let y = self.y_h(&ctx.already_emitted(), inputs, prev_bool(region));
        write_bool(region, y);
    }
}

/// `CDL.Reals.GreaterThreshold` — `y = u > t` with optional hysteresis `h` (`03` §4.1).
/// Param-dependent `[A]`/`[S]`: `h == 0` is combinational, `h > 0` stores `pre(y)` in one word.
/// The output depends on that word only from `h = 1e-10` on, as in the source.
/// Full feedthrough in both modes: even stateful hysteresis is **not** a loop cut (R-REALS-1).
#[derive(Clone, Copy, Debug, Default)]
pub struct GreaterThreshold {
    pub(crate) t: f64,
    pub(crate) h: f64,
    pub(crate) pre_y_start: bool,
}

impl GreaterThreshold {
    fn y_no_h(&self, inputs: &[Value]) -> bool {
        read_real(inputs, 0) > self.t
    }

    fn y_h(&self, ctx: &Ctx<'_>, inputs: &[Value], prev: bool) -> bool {
        above(ctx, ctx.real_input(inputs, 0), self.t, self.h, prev)
    }
}

impl Block for GreaterThreshold {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.GreaterThreshold",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        kind_for_h(self.h)
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        state_len_for_h(self.h)
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        write_bool(region, self.pre_y_start);
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_bool(self.y_no_h(inputs), emit);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_bool(self.y_h(ctx, inputs, prev_bool(region)), emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let y = self.y_h(&ctx.already_emitted(), inputs, prev_bool(region));
        write_bool(region, y);
    }
}

/// `CDL.Reals.Less` — `y = u1 < u2` with optional hysteresis `h` (`03` §4.1).
/// Param-dependent `[A]`/`[S]`: `h == 0` is combinational, `h > 0` stores `pre(y)` in one word.
/// The output depends on that word only from `h = 1e-10` on, as in the source.
/// Full feedthrough in both modes: even stateful hysteresis is **not** a loop cut (R-REALS-1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Less {
    pub(crate) h: f64,
    pub(crate) pre_y_start: bool,
}

impl Less {
    fn y_no_h(inputs: &[Value]) -> bool {
        read_real(inputs, 0) < read_real(inputs, 1)
    }

    fn y_h(&self, ctx: &Ctx<'_>, inputs: &[Value], prev: bool) -> bool {
        below(
            ctx,
            ctx.real_input(inputs, 0),
            ctx.real_input(inputs, 1),
            self.h,
            prev,
        )
    }
}

impl Block for Less {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Less",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        kind_for_h(self.h)
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        state_len_for_h(self.h)
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        write_bool(region, self.pre_y_start);
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_bool(Self::y_no_h(inputs), emit);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_bool(self.y_h(ctx, inputs, prev_bool(region)), emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let y = self.y_h(&ctx.already_emitted(), inputs, prev_bool(region));
        write_bool(region, y);
    }
}

/// `CDL.Reals.LessThreshold` — `y = u < t` with optional hysteresis `h` (`03` §4.1).
/// Param-dependent `[A]`/`[S]`: `h == 0` is combinational, `h > 0` stores `pre(y)` in one word.
/// The output depends on that word only from `h = 1e-10` on, as in the source.
/// Full feedthrough in both modes: even stateful hysteresis is **not** a loop cut (R-REALS-1).
#[derive(Clone, Copy, Debug, Default)]
pub struct LessThreshold {
    pub(crate) t: f64,
    pub(crate) h: f64,
    pub(crate) pre_y_start: bool,
}

impl LessThreshold {
    fn y_no_h(&self, inputs: &[Value]) -> bool {
        read_real(inputs, 0) < self.t
    }

    fn y_h(&self, ctx: &Ctx<'_>, inputs: &[Value], prev: bool) -> bool {
        below(ctx, ctx.real_input(inputs, 0), self.t, self.h, prev)
    }
}

impl Block for LessThreshold {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.LessThreshold",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        kind_for_h(self.h)
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        state_len_for_h(self.h)
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        write_bool(region, self.pre_y_start);
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_bool(self.y_no_h(inputs), emit);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_bool(self.y_h(ctx, inputs, prev_bool(region)), emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let y = self.y_h(&ctx.already_emitted(), inputs, prev_bool(region));
        write_bool(region, y);
    }
}

/// `CDL.Reals.Hysteresis` — Real-to-Boolean hysteresis with thresholds `uLow`/`uHigh`
/// (`03` §4.1). Always `[S]`, stores `pre(y)` in one word, and still feeds through on current
/// `u`: it is stateful, but not a loop cut. `uHigh > uLow` validation is deferred; the equation
/// remains panic-free for input-derived values.
#[derive(Clone, Copy, Debug)]
pub struct Hysteresis {
    pub(crate) u_low: f64,
    pub(crate) u_high: f64,
    pub(crate) pre_y_start: bool,
}

impl Default for Hysteresis {
    fn default() -> Self {
        Self {
            u_low: 0.0,
            u_high: 1.0,
            pre_y_start: false,
        }
    }
}

impl Hysteresis {
    fn y(&self, ctx: &Ctx<'_>, inputs: &[Value], prev: bool) -> bool {
        let u = ctx.real_input(inputs, 0);
        (!prev && u > self.u_high) || (prev && u >= self.u_low)
    }
}

impl Block for Hysteresis {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Hysteresis",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn state_len(&self) -> usize {
        1
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        write_bool(region, self.pre_y_start);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_bool(self.y(ctx, inputs, prev_bool(region)), emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let y = self.y(&ctx.already_emitted(), inputs, prev_bool(region));
        write_bool(region, y);
    }
}
