//! `CDL.Logical` blocks (`03` §4.3): combinational Boolean algebra `[A]`, vector reductions,
//! the canonical loop-breaker `Pre` `[S]`, the rising-edge detector `Edge` `[S]`, and the
//! parameter-clocked Boolean source `Sources.SampleTrigger` `[S]` — the two discrete primitives of
//! `01` §11.

use alloc::borrow::Cow;
use alloc::{string::String, vec::Vec};

use oce_model::{ParamTable, Value};

use crate::constructed::buffer_words;
use crate::math;
use crate::state_contract_sample_clock::{
    self as sample_clock, SAMPLE_TRIGGER_FLAGS_WORD, SAMPLE_TRIGGER_INDEX_WORD,
    SAMPLE_TRIGGER_STARTED, SAMPLE_TRIGGER_WARNED,
};
use crate::{
    Block, BlockKind, BlockSignature, Ctx, EventSignal, PortKind, PortShape,
    ResolvedBlockSignature, Time, read_bool,
};

/// `CDL.Logical.Sources.Constant` — `y = k`. Stateless `[A]` source, no feedthrough edges.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogicalConstant {
    pub(crate) k: bool,
}

impl Block for LogicalConstant {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Sources.Constant",
            inputs: &[],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }
    fn step_algebraic(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Boolean(self.k));
    }
}

/// `CDL.Logical.And` — `y = u1 ∧ u2` (`03` §4.3).
#[derive(Clone, Copy, Debug, Default)]
pub struct And;

impl Block for And {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.And",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(
            0,
            Value::Boolean(read_bool(inputs, 0) && read_bool(inputs, 1)),
        );
    }
}

/// `CDL.Logical.Or` — `y = u1 ∨ u2` (`03` §4.3). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Or;

impl Block for Or {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Or",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(
            0,
            Value::Boolean(read_bool(inputs, 0) || read_bool(inputs, 1)),
        );
    }
}

/// `CDL.Logical.MultiAnd` — `y = u[1] ∧ ... ∧ u[nin]`; empty input yields `false`.
#[derive(Clone, Debug, Default)]
pub struct MultiAnd {
    pub(crate) inputs: Vec<PortKind>,
}

impl MultiAnd {
    pub(crate) fn new(nin: usize) -> Self {
        Self {
            inputs: PortShape::new(PortKind::Boolean, nin).to_kinds(),
        }
    }
}

impl Block for MultiAnd {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.MultiAnd",
            inputs: &[],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        static OUTPUTS: [PortKind; 1] = [PortKind::Boolean];
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(&OUTPUTS),
        }
    }
    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        out_idx == 0 && in_idx < self.inputs.len()
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let y = !self.inputs.is_empty() && (0..self.inputs.len()).all(|i| read_bool(inputs, i));
        emit(0, Value::Boolean(y));
    }
}

/// `CDL.Logical.MultiOr` — `y = u[1] ∨ ... ∨ u[nin]`; empty input yields `false`.
#[derive(Clone, Debug, Default)]
pub struct MultiOr {
    pub(crate) inputs: Vec<PortKind>,
}

impl MultiOr {
    pub(crate) fn new(nin: usize) -> Self {
        Self {
            inputs: PortShape::new(PortKind::Boolean, nin).to_kinds(),
        }
    }
}

impl Block for MultiOr {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.MultiOr",
            inputs: &[],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        static OUTPUTS: [PortKind; 1] = [PortKind::Boolean];
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(&OUTPUTS),
        }
    }
    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        out_idx == 0 && in_idx < self.inputs.len()
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let y = (0..self.inputs.len()).any(|i| read_bool(inputs, i));
        emit(0, Value::Boolean(y));
    }
}

/// `CDL.Logical.Not` — `y = ¬u` (`03` §4.3).
#[derive(Clone, Copy, Debug, Default)]
pub struct Not;

impl Block for Not {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Not",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(0, Value::Boolean(!read_bool(inputs, 0)));
    }
}

/// `CDL.Logical.Nand` — `y = ¬(u1 ∧ u2)` (`03` §4.3). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nand;

impl Block for Nand {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Nand",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(
            0,
            Value::Boolean(!(read_bool(inputs, 0) && read_bool(inputs, 1))),
        );
    }
}

/// `CDL.Logical.Nor` — `y = ¬(u1 ∨ u2)` (`03` §4.3). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nor;

impl Block for Nor {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Nor",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(
            0,
            Value::Boolean(!(read_bool(inputs, 0) || read_bool(inputs, 1))),
        );
    }
}

/// `CDL.Logical.Xor` — `y = u1 xor u2` (`03` §4.3). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Xor;

impl Block for Xor {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Xor",
            inputs: &[PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(
            0,
            Value::Boolean(read_bool(inputs, 0) ^ read_bool(inputs, 1)),
        );
    }
}

/// `CDL.Logical.Switch` — `y = if u2 then u1 else u3`; `u2` is the selector (`03` §4.3).
/// Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogicalSwitch;

impl Block for LogicalSwitch {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Switch",
            inputs: &[PortKind::Boolean, PortKind::Boolean, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let y = if read_bool(inputs, 1) {
            read_bool(inputs, 0)
        } else {
            read_bool(inputs, 2)
        };
        emit(0, Value::Boolean(y));
    }
}

/// `CDL.Logical.Pre` under the fixed HostTick v1 execution profile: one-transition Boolean memory.
/// The first transition emits `pre_u_start`; later transitions emit the input latched by the
/// preceding successful transition. It is stateful and reports `feeds_through == false`, so it cuts
/// the direct-feedthrough DAG. The scheduler performs no Modelica same-time event iteration or
/// convergence check. To an event input's cone it is a delay (issue #800,
/// [`crate::EventSignal::Delay`]): Modelica's `pre` settles in the second event iteration and this
/// block a frame later, so a cone that reads one keeps the rising edge.
///
/// The memory lives in one `[S]` state word (`0`/`1`), not in the struct. Methods do not panic when
/// the scheduler supplies the signature-defined input and state slices.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pre {
    pub(crate) y_start: bool,
}

impl Block for Pre {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Pre",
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
        EventSignal::Delay
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false // HostTick output is call-entry state, independent of the current input.
    }
    fn state_len(&self) -> usize {
        1 // One word carries the input to emit on the next HostTick transition.
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = u64::from(self.y_start);
    }
    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Boolean(region[0] != 0));
    }
    fn update_state(&self, _ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = u64::from(read_bool(inputs, 0));
    }
}

/// `CDL.Logical.Edge` — `y = u ∧ ¬pre(u)`, true exactly on a **rising edge** (`false → true`) of the
/// Boolean input (`03` §4.3; the rising-edge primitive of `01` §11.2). Stateful `[S]` — it owns the
/// one-tick-prior input bit — but it **feeds through** on the current `u`: the edge is a function of
/// the *current* input versus the prior `prev`, so unlike `Pre`/`UnitDelay` it is **NOT** a loop cut
/// (`feeds_through == true`, `01` §11.2 req 3). The prior bit lives in one `[S]` state word, seeded
/// from `pre_u_start` (CDL has no `start`; default `false` per the reference's `pre = false`
/// convention, so a `u` already `true` on tick 0 emits an edge on tick 0). Its output is a pulse to
/// an event input's cone (issue #800, [`crate::EventSignal::Pulse`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Edge {
    pub(crate) pre_u_start: bool,
}

impl Block for Edge {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Edge",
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
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true // the edge is a function of the CURRENT u vs the prior bit — feeds through, NOT a cut
    }
    fn state_len(&self) -> usize {
        1 // one word holds the one-tick-prior input bit
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[0] = u64::from(self.pre_u_start);
    }
    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let prev = region[0] != 0;
        let u = read_bool(inputs, 0);
        emit(0, Value::Boolean(u && !prev)); // rising edge: current true, prior false
    }
    fn update_state(&self, _ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        region[0] = u64::from(read_bool(inputs, 0)); // latch current input as next tick's prev
    }
}

/// Relative epsilon for [`SampleTrigger`]'s boundary test (`01` §11.1 req 3 — a *fixed, documented*
/// epsilon that is part of the discrete-block conformance contract). It is added to the
/// **period-normalized** sample position, so it is inherently relative to `period`: a tick that lands
/// a hair below an exact sample instant `phase + k·period` (floating-point rounding) still counts as
/// having reached boundary `k`, so the trigger never silently skips a sample.
///
/// The rounding is **symmetric**: because the epsilon is folded into the period-normalized quotient
/// (a deliberate departure from §11.1's *illustrative* pseudocode, which uses an absolute
/// `t + EPS < start` pre-gate plus a bare floor — both satisfy req 3), a tick up to `1e-9 · period`
/// seconds *before* an exact instant also rounds up to boundary `k`. So the trigger can fire at most
/// `1e-9 · period` s **early**, never late (≈1 ns at `period = 1 s`; ≈3.6 µs at `period = 1 h`). This
/// is bounded, well inside the conformance event-timing band (`07` §8 `atolx`), and never exercised
/// on the `EventAligned` grid, which lands a tick exactly on every instant (`01` §11.1 req 2).
///
/// The pulse lattice of `Sources.Pulse` and `VariablePulse`'s cycle window (`crate::pulse_lattice`,
/// issue #910) uses the same constant as the relative term of its tolerance.
pub(crate) const SAMPLE_INDEX_EPS: f64 = 1e-9;

/// The warning a `SampleTrigger` emits, once, the first time one frame spans more than one of its
/// sample instants (issue #800, decision 2): the frame fires once for all of them.
const SAMPLE_SPAN_WARNING: &str = "SampleTrigger: one frame spanned more than one sample instant; \
     the frame fires once for all of them (host frame step above the sample period)";

/// `CDL.Logical.Sources.SampleTrigger` — a parameter-clocked Boolean pulse that is `true` on exactly
/// the tick that first reaches each periodic sample instant `phase + k·period`, for **every integer
/// `k`**, where `phase = mod(shift, period)` is the floored Modelica modulo in `[0, period)`. This
/// is the lattice of Buildings `SampleTrigger.mo`, whose first instant is
/// `t0 = integer(start/period)·period + mod(shift, period)` of the run's start time (Modelica's
/// `integer` is a floor): a run that starts before `t = 0` fires the instants before zero, and the
/// lattice does not depend on where the run starts (issue #835). It is the trigger generator that
/// drives the `Discrete.*` / triggered families. A **source** (no inputs), so `feeds_through` is
/// vacuously `false` (the `Constant` convention).
///
/// Stateful `[S]`, two words: word 0 is the last reached lattice index, an `i64` of any sign, and
/// word 1 holds two flags, `STARTED` (bit 0: word 0 holds an index) and `WARNED` (bit 1: the span
/// warning was emitted). Both are seeded to zero, and the first call anchors the index.
///
/// Defined at **any host cadence** (`01` §11.1 req 1/2): frames coarser than `period` (fires on
/// the tick that first reaches/passes a boundary), equal to it, or finer (fires only on the
/// crossing tick). If one coarse tick spans several boundaries it fires **once** and snaps `last_k`
/// to the current `k` (samples the current instant — no sub-tick replay; a documented host-cadence
/// behavior OUT of the conformance guarantee, `01` §11.1 req 2 / `07` §13, since the `EventAligned`
/// driver pins a tick on every instant).
///
/// **The first frame** is the call that finds `STARTED` clear, whatever [`Ctx::is_initial`] says
/// (the frame driver marks that frame initial too, so the two agree there; a direct call on a
/// freshly seeded region is the first frame as well). It emits `true` only when its time is
/// itself a sample instant, within the same `1e-9 · period` as the index, on either side of it;
/// an off-grid start emits `false` and records the instant it passed, so the next frame fires on
/// the next instant (issue #800, decision 3: Modelica's `sample` fires at the start only when the
/// start is an instant). It never warns. One consequence is accepted and pinned (owner ruling of
/// 2026-12-01 on issue #835): a run that starts up to `1e-9 · period` *after* an instant fires on
/// its first frame (up to 8.64e-5 s at a daily period), where the pinned source, which anchors at
/// or after the start's own period, does not.
///
/// **What an event input sees** (issue #800, design note `docs/design/pulse-event-inputs.md`).
/// The output is a *sample* to an event input's cone: in Modelica `sample()` stays true through
/// every event iteration of its instant and falls in continuous time, where no `when` sees it.
/// An event input fed by it (directly or through stateless logic) fires on every frame it is
/// true, `Not` of it never fires, and at a `period` at or below the frame step every frame fires.
/// A frame that spans several instants still fires once: the first time that happens the block
/// warns, once (a host cadence above `period`; the `WARNED` flag lives in the state, so a
/// snapshot carries it).
#[derive(Clone, Copy, Debug)]
pub struct SampleTrigger {
    pub(crate) period: f64,
    pub(crate) shift: f64,
}

impl Default for SampleTrigger {
    fn default() -> Self {
        // Loaded models require finite `period > 0` and finite `shift`. These defaults keep direct
        // param-less registry construction well-defined.
        Self {
            period: 1.0,
            shift: 0.0,
        }
    }
}

impl SampleTrigger {
    /// Current sample index `k = floor((t − phase)/period + ε)`, of any sign, where
    /// `phase = mod(shift, period)` is the floored Modelica modulo in `[0, period)` for a positive
    /// period. A pure function of `t_now` and the block's
    /// parameters (`01` §11.1 req 1) — it never panics, including on a non-positive or NaN `period`:
    /// `period` is **input-derived**, so the degraded path stays panic-free in *all* builds (no
    /// `debug_assert`), and the `f64 → i64` cast saturates rather than wrapping at extreme horizons.
    fn sample_index(&self, t_now: Time) -> i64 {
        // The `> 0.0` test (not a negated `<=`) is deliberate: the else-branch also catches a NaN
        // `period`, since `NaN > 0.0` is false. `f64 → i64` saturates (no UB) at extreme horizons.
        if self.period > 0.0 {
            math::floor(self.position(t_now)) as i64
        } else {
            // Keep direct block construction panic-free even though loaded models reject this case.
            if t_now >= self.shift { 0 } else { -1 }
        }
    }

    /// The period-normalized sample position `(t - phase) / period + ε` (positive `period`).
    fn position(&self, t_now: Time) -> f64 {
        let phase = self.shift - math::floor(self.shift / self.period) * self.period;
        (t_now - phase) / self.period + SAMPLE_INDEX_EPS
    }

    /// Whether `t_now` is itself a sample instant `phase + k·period`, for any integer `k`, within
    /// `ε · period` on either side: the position lies in `[k, k + 2ε)` for its floor `k`. The
    /// degenerate non-positive `period` of a direct construction counts `t_now >= shift`.
    fn on_grid(&self, t_now: Time) -> bool {
        if self.period > 0.0 {
            let x = self.position(t_now);
            x - math::floor(x) < 2.0 * SAMPLE_INDEX_EPS
        } else {
            t_now >= self.shift
        }
    }
}

impl Block for SampleTrigger {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Sources.SampleTrigger",
            inputs: &[],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Sample
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false // a source: no inputs, nothing to feed through (the `Constant` convention)
    }
    fn state_len(&self) -> usize {
        2 // the last reached index (an `i64` in the `u64` word) and the flag word
    }
    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        // Not started: the index word means nothing until the first call sets `STARTED`.
        region[SAMPLE_TRIGGER_INDEX_WORD] = 0;
        region[SAMPLE_TRIGGER_FLAGS_WORD] = 0;
    }
    fn validate_state(&self, region: &[u64], state_t: Time, _prev_t: Time) -> Result<(), String> {
        sample_clock::validate_sample_trigger(region, state_t, self.period, self.shift)
    }
    fn time_is_representable(&self, t_now: Time, _region: &[u64]) -> bool {
        sample_clock::sample_trigger_time_representable(t_now, self.period, self.shift)
    }
    fn simulation_time_is_representable(&self, first: Time, last: Time, _region: &[u64]) -> bool {
        sample_clock::sample_trigger_horizon_representable(first, last, self.period, self.shift)
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        _inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let fires = if region[SAMPLE_TRIGGER_FLAGS_WORD] & SAMPLE_TRIGGER_STARTED == 0 {
            self.on_grid(ctx.t()) // the first frame: true iff the start is an instant
        } else {
            // True iff a new instant was reached, on either side of `t = 0`.
            self.sample_index(ctx.t()) > region[SAMPLE_TRIGGER_INDEX_WORD].cast_signed()
        };
        emit(0, Value::Boolean(fires));
    }
    fn update_state(&self, ctx: &Ctx<'_>, _inputs: &[Value], region: &mut [u64]) {
        let k = self.sample_index(ctx.t());
        let flags = region[SAMPLE_TRIGGER_FLAGS_WORD];
        if flags & SAMPLE_TRIGGER_STARTED == 0 {
            // The first frame anchors the index, of any sign, and never warns.
            region[SAMPLE_TRIGGER_INDEX_WORD] = k.cast_unsigned();
            region[SAMPLE_TRIGGER_FLAGS_WORD] = SAMPLE_TRIGGER_STARTED;
            return;
        }
        let last_k = region[SAMPLE_TRIGGER_INDEX_WORD].cast_signed();
        // More than one instant in the frame. `saturating_add` keeps the comparison exact over
        // the whole index range: from `i64::MIN` to the last representable index, `k - last_k`
        // would overflow.
        if flags & SAMPLE_TRIGGER_WARNED == 0 && k > last_k.saturating_add(1) {
            ctx.warn("CDL.Logical.Sources.SampleTrigger", SAMPLE_SPAN_WARNING);
            region[SAMPLE_TRIGGER_FLAGS_WORD] = flags | SAMPLE_TRIGGER_WARNED;
        }
        // Snap to the latest crossed boundary (fire-once).
        region[SAMPLE_TRIGGER_INDEX_WORD] = k.max(last_k).cast_unsigned();
    }
}
