//! TICK evaluation (`01` §7 state allocation + §9 the eval loop): the hot path. IO-free,
//! hashing-free, store-free, selene-free. The loop itself allocates nothing — schedule, state and
//! gather scratch are all preallocated at BUILD — but it calls into `Block::step_algebraic`,
//! which is not required to be allocation-free: `CDL.Reals.Sort` uses stack buffers through width
//! 64 and two `Vec`s above that width. `Reals.Log`/`Reals.Log10` warning messages allocate nothing
//! block-side, though a diagnostics sink may allocate while recording them. Do not read "the tick
//! never allocates" as a whole-engine guarantee.
//!
//! **HostTick v1.** Every `eval_tick` call is one state transition, even if a facade caller repeats
//! the model timestamp. The evaluator does not yet perform Modelica same-time event iteration or
//! convergence checks (issue #1166 builds them). `CDL.Logical.Pre` is therefore one-transition
//! memory.
//!
//! **Four passes per tick (binding correction to the §9 sketch).** Each runs over the whole schedule
//! before the next starts.
//!
//! 1. *Advance*: every `[S]` block carries its interval state over the step via `advance_state`,
//!    reading only its own state and the step. Skipped at the initial frame and at a zero step.
//! 2. *Emit*: every block produces all its outputs atomically (`[A]` via `step_algebraic`, `[S]`
//!    via `emit_from_state` from **prior** state).
//! 3. *Update*: every `[S]` block stores what the frame's inputs and events change via
//!    `update_state`.
//! 4. *Commit*: every `[S]` block stores the inputs it holds until the next frame via
//!    `commit_state`.
//!
//! `docs/design/block-wise-hold.md` §1 defines the four. The eight classes that hold their inputs
//! between frames override the advance and the commit: `CDL.Reals.IntegratorWithReset`,
//! `MovingAverage`, `Derivative`, `LimitSlewRate`, `Ramp`, `PID` and `PIDWithReset`, and
//! `CDL.Logical.TimerAccumulating`. For every other class both are no-ops.
//!
//! The update pass is **separate** — run after every emit — so a loop-breaker's `update_state`
//! reads its feedback input at the **current** tick's value. (An inline per-block "emit then
//! update" would make a loop-breaker scheduled before its input's producer latch the *previous*
//! tick's input, yielding a two-tick delay instead of one for the canonical `Pre`/`UnitDelay`
//! feedback loop.)

use alloc::{boxed::Box, vec, vec::Vec};
use oce_blocks::numeric::{Fault, Probe, Site};
use oce_blocks::{Block, BlockKind, Ctx, NoopDiagnostics};
use oce_model::{BlockId, BlockInstance, Model, Value};

use crate::topo::block_path;
use crate::{BuildError, MAX_STATE_WORDS, RunState, Schedule, ShadowSource, StateSlot};

/// The per-tick evaluation bundle (`01` §9): the frozen artifacts (`model`, `schedule`, immutable
/// block impls) plus the sole mutable [`RunState`]. The block impls are `&` (not `&mut`): the arena
/// model keeps every `Block` method `&self`, with all mutable `[S]` state in `RunState.words`.
///
/// Literal construction is part of the API (#367): the caller supplies the tick's execution context.
pub struct EvalContext<'a> {
    /// The flattened model the schedule was compiled from.
    pub model: &'a Model,
    /// The frozen schedule (`order`/`connector_order`/`driver_of`).
    pub schedule: &'a Schedule,
    /// Instantiated, parameter-resolved block impls, indexed by `BlockId.0`.
    pub blocks: &'a [Box<dyn Block>],
    /// Scheduler-owned diagnostics sink borrowed into block contexts.
    pub diagnostics: &'a dyn oce_blocks::Diagnostics,
    /// The sole mutable per-tick structure.
    pub state: &'a mut RunState,
    /// Whether this is the initial frame: the first since every state region was seeded (the
    /// frame driver's previous accepted time is unset). Blocks read it through
    /// [`Ctx::is_initial`]; issue #800, decision 3.
    pub initial: bool,
    /// The frame's time step in seconds: this frame's time less the previous accepted frame's,
    /// and `0.0` at the initial frame ([`crate::frame::frame_step`] is the one computation).
    /// Blocks read it through [`Ctx::step`], and it is the only step they have: no class stores
    /// a previous time (issue #1164). A caller of the raw entry supplies the same value the frame
    /// driver would. A wrong one is not detected: every integral, filter and slew limit advances
    /// by it.
    pub step: f64,
    /// The driver's skipped total in seconds: the sum of the intervals the host re-anchored
    /// over. No re-anchor call exists yet, so it is `+0.0`; blocks read it through
    /// [`Ctx::skipped`], and none does today.
    pub skipped: f64,
}

/// BUILD step 4 (`01` §7): allocate the mutable [`RunState`] for a model. Lays out one fixed-size
/// state region per `[S]` block in a flat word buffer, seeds it from the block's parameters via
/// [`Block::init_state`] (CDL has no `start` attribute), seeds connector values (constant/source
/// outputs hold their value before tick 0; all others the type zero), and preallocates the
/// input-gather scratch so the eval loop itself never allocates. Individual blocks may still
/// allocate inside `step_algebraic` — see the module header.
///
/// The state buffer is sized before anything is written: region lengths are summed with checked
/// arithmetic against [`MAX_STATE_WORDS`] and reserved with `try_reserve_exact`, so no
/// input-derived [`Block::state_len`] can panic on capacity overflow or abort on allocation
/// failure.
///
/// # Errors
/// [`BuildError::StateTooLarge`] when the summed `[S]` regions exceed [`MAX_STATE_WORDS`] (or the
/// allocator refuses the in-budget buffer). Nothing is seeded on that path.
pub fn allocate_state(model: &Model, blocks: &[Box<dyn Block>]) -> Result<RunState, BuildError> {
    let nb = model.blocks.len();
    let total = state_words_needed(model, blocks)?;
    let mut words: Vec<u64> = Vec::new();
    if words.try_reserve_exact(total).is_err() {
        let last = model
            .blocks
            .iter()
            .rev()
            .find(|blk| blocks[blk.id.0 as usize].kind() == BlockKind::Stateful)
            .map_or(BlockId(0), |blk| blk.id);
        return Err(BuildError::StateTooLarge {
            block: block_path(model, last),
            requested: total as u64,
            limit: MAX_STATE_WORDS,
        });
    }
    let mut slots: Vec<StateSlot> = Vec::new();
    let mut slot_of: Vec<usize> = vec![usize::MAX; nb];
    let mut max_arity = 0usize;

    for blk in &model.blocks {
        let blk_impl = blocks[blk.id.0 as usize].as_ref();
        // Declared inputs plus the `w`, `s` pair the event plan may append per settled input.
        let settled = blk_impl.settled_event_inputs().len();
        max_arity = max_arity.max(blk.inputs.len().saturating_add(settled.saturating_mul(2)));
        if blk_impl.kind() == BlockKind::Stateful {
            let len = blk_impl.state_len();
            let offset = words.len();
            // In budget and reserved above: `offset + len <= total <= MAX_STATE_WORDS`.
            words.resize(offset + len, 0);
            slot_of[blk.id.0 as usize] = slots.len();
            slots.push(StateSlot {
                block: blk.id,
                offset,
                len,
            });
        }
    }

    let mut values = model
        .connectors
        .iter()
        .map(|c| c.value_type.zero_value())
        .collect::<Vec<_>>();
    // The public build path does not install a fault recorder.
    let _ = seed_state(
        model,
        blocks,
        &slots,
        &mut words,
        &mut values,
        Probe::default(),
    );
    let scratch = vec![Value::Real(0.0); max_arity];
    // The settled-value shadow buffers (issue #800), only for a model that can need them.
    let (shadow_w, shadow_s, shadow_i, shadow_scratch) = if crate::needs_plan(blocks) {
        (
            vec![false; model.connectors.len()],
            vec![false; model.connectors.len()],
            vec![false; model.connectors.len()],
            vec![Value::Real(0.0); max_arity],
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new(), Vec::new())
    };
    Ok(RunState {
        values,
        words,
        slots,
        slot_of,
        scratch,
        shadow_w,
        shadow_s,
        shadow_i,
        shadow_scratch,
        t: 0.0,
    })
}

/// Sum every `[S]` region length in declaration order, refusing at the first block whose region
/// overflows `usize` or crosses [`MAX_STATE_WORDS`]. Pure; allocates nothing.
fn state_words_needed(model: &Model, blocks: &[Box<dyn Block>]) -> Result<usize, BuildError> {
    let mut total = 0usize;
    for blk in &model.blocks {
        let blk_impl = blocks[blk.id.0 as usize].as_ref();
        if blk_impl.kind() != BlockKind::Stateful {
            continue;
        }
        let len = blk_impl.state_len();
        match total.checked_add(len) {
            Some(next) if next <= MAX_STATE_WORDS => total = next,
            over => {
                let requested = over.map_or(u64::MAX, |n| u64::try_from(n).unwrap_or(u64::MAX));
                return Err(BuildError::StateTooLarge {
                    block: block_path(model, blk.id),
                    requested,
                    limit: MAX_STATE_WORDS,
                });
            }
        }
    }
    Ok(total)
}

/// Seed each resolved state region and inspect its live fields before the source firings.
pub(crate) fn seed_state(
    model: &Model,
    blocks: &[Box<dyn Block>],
    slots: &[StateSlot],
    words: &mut [u64],
    values: &mut [Value],
    probe: Probe<'_>,
) -> Result<(), EvaluationFault> {
    for slot in slots {
        let index = slot.block.0 as usize;
        let region = &mut words[slot.offset..slot.offset + slot.len];
        let params = &model.blocks[index].params;
        let block = &blocks[index];
        block.init_state(region, params);
        if probe.enabled() {
            oce_blocks::numeric::observe_live_state(
                block.signature().class_path,
                params,
                region,
                probe,
            );
            finish_firing(probe, slot.block, Pass::Seed)?;
        }
    }
    seed_sources(model, blocks, values, probe)
}

/// Inspect the occupied history of a structurally validated continuation before installing it
/// or entering recording on existing state. Never called by a per-frame pass.
pub(crate) fn check_continuation(
    model: &Model,
    blocks: &[Box<dyn Block>],
    slots: &[StateSlot],
    words: &[u64],
    values: &[Value],
    probe: Probe<'_>,
) -> Result<(), EvaluationFault> {
    if probe.enabled() {
        for instance in &model.blocks {
            for (ports, site) in [
                (&instance.inputs, Site::Input as fn(usize) -> Site),
                (&instance.outputs, Site::Output),
            ] {
                for (i, port) in ports.iter().enumerate() {
                    if let Value::Real(value) = values[port.0 as usize] {
                        probe.observe(site(i), value);
                    }
                }
            }
            finish_firing(probe, instance.id, Pass::StateEntry)?;
        }
        for slot in slots {
            let index = slot.block.0 as usize;
            oce_blocks::numeric::observe_live_state(
                blocks[index].signature().class_path,
                &model.blocks[index].params,
                &words[slot.offset..slot.offset + slot.len],
                probe,
            );
            finish_firing(probe, slot.block, Pass::StateEntry)?;
        }
    }
    Ok(())
}

/// Fire no-input algebraic sources once into the pre-zeroed connector array (`01` §7 req 3),
/// so downstream blocks see source values through the alias map before tick zero.
pub(crate) fn seed_sources(
    model: &Model,
    blocks: &[Box<dyn Block>],
    values: &mut [Value],
    probe: Probe<'_>,
) -> Result<(), EvaluationFault> {
    let noop = NoopDiagnostics;
    let cx = Ctx::new(0.0, &noop).with_numeric(probe);
    for blk in &model.blocks {
        let blk_impl = blocks[blk.id.0 as usize].as_ref();
        if blk_impl.kind() == BlockKind::Algebraic && blk.inputs.is_empty() {
            blk_impl.step_algebraic(&cx, &[], &mut |o, v| store_output(blk, values, probe, o, v));
            finish_firing(probe, blk.id, Pass::Seed)?;
        }
    }
    Ok(())
}

/// A fault belongs to an instance (not a class), even for two identical blocks.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EvaluationFault {
    pub(crate) block: BlockId,
    pub(crate) pass: Pass,
    pub(crate) fault: Fault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pass {
    Seed,
    StateEntry,
    Advance,
    Emit,
    Update,
    Commit,
}

fn finish_firing(probe: Probe<'_>, block: BlockId, pass: Pass) -> Result<(), EvaluationFault> {
    if probe.is_faulted()
        && let Some(fault) = probe.fault()
    {
        return Err(EvaluationFault { block, pass, fault });
    }
    Ok(())
}

fn store_output(
    blk: &BlockInstance,
    values: &mut [Value],
    probe: Probe<'_>,
    port: usize,
    value: Value,
) {
    debug_assert!(port < blk.outputs.len(), "out-of-range output {port}");
    if probe.enabled() {
        if let Value::Real(real) = value {
            probe.observe(Site::Output(port), real);
        }
        if probe.is_faulted() {
            return;
        }
    }
    values[blk.outputs[port].0 as usize] = value;
}

/// The shadow arrays of the settled-value rule: `w`, `s`, and `i` at the initial frame only.
#[derive(Clone, Copy)]
struct ShadowView<'a> {
    w: &'a [bool],
    s: &'a [bool],
    i: Option<&'a [bool]>,
}

/// Gather a block's inputs into `scratch` via the alias map: `scratch[i]` is the current value of
/// the output driving input `i` (or the input's own seeded slot if undriven). When the event plan
/// gives the block settled inputs, their `w`, `s` pairs follow the declared inputs, and at the
/// initial frame each settled declared input reads its cone at initialisation `i` in place of its
/// frame value (`settled` lists the block's settled ports, in the plan's order). Returns the
/// number of values gathered.
fn gather(
    blk: &BlockInstance,
    settled: &[usize],
    schedule: &Schedule,
    values: &[Value],
    shadow: ShadowView<'_>,
    scratch: &mut [Value],
) -> usize {
    for (i, &input) in blk.inputs.iter().enumerate() {
        scratch[i] = values[schedule.driver_of[input.0 as usize].0 as usize].clone();
    }
    let mut n = blk.inputs.len();
    if let Some(hidden) = schedule.events.hidden(blk.id.0 as usize) {
        for (slot, source) in hidden.iter().enumerate() {
            let (w, s, i) = shadow_values(*source, values, shadow);
            scratch[n] = w;
            scratch[n + 1] = s;
            n += 2;
            if shadow.i.is_some()
                && let Some(&port) = settled.get(slot)
                && port < blk.inputs.len()
            {
                scratch[port] = i;
            }
        }
    }
    n
}

/// The `(w, s, i)` values of one shadow source at this tick (`i` is meaningful at the initial
/// frame only; at a later frame it is the frame value or `false`, and nothing reads it).
fn shadow_values(
    source: ShadowSource,
    values: &[Value],
    shadow: ShadowView<'_>,
) -> (Value, Value, Value) {
    match source {
        ShadowSource::Level(c) => {
            let v = values[c.0 as usize].clone();
            (v.clone(), v.clone(), v)
        }
        ShadowSource::Pulse(c) => (
            Value::Boolean(false),
            Value::Boolean(false),
            values[c.0 as usize].clone(),
        ),
        ShadowSource::Sample(c) => (
            Value::Boolean(false),
            values[c.0 as usize].clone(),
            Value::Boolean(false),
        ),
        ShadowSource::Node(c) => (
            Value::Boolean(shadow.w[c.0 as usize]),
            Value::Boolean(shadow.s[c.0 as usize]),
            Value::Boolean(shadow.i.is_some_and(|i| i[c.0 as usize])),
        ),
    }
}

/// The shadow arrays of the settled-value rule and the scratch their evaluation gathers into.
struct Shadow<'a> {
    w: &'a mut [bool],
    s: &'a mut [bool],
    i: &'a mut [bool],
    scratch: &'a mut [Value],
}

/// Evaluate a marked logic block of the event plan twice more, on its inputs' `w` and `s`
/// values, into the shadow arrays at its output connectors, and at the initial frame a third
/// time on its inputs' `i` values. The diagnostics of these evaluations are dropped: the block's
/// own evaluation already reported them.
fn shadow_step(
    blk: &BlockInstance,
    blk_impl: &dyn Block,
    sources: &[ShadowSource],
    values: &[Value],
    shadow: &mut Shadow<'_>,
    initial: bool,
    t_now: f64,
) {
    let noop = NoopDiagnostics;
    let cx = Ctx::new(t_now, &noop);
    let passes = if initial { 3 } else { 2 };
    for pass in 0..passes {
        for (k, source) in sources.iter().enumerate() {
            let view = ShadowView {
                w: shadow.w,
                s: shadow.s,
                i: Some(&*shadow.i),
            };
            let (w, s, i) = shadow_values(*source, values, view);
            shadow.scratch[k] = match pass {
                0 => w,
                1 => s,
                _ => i,
            };
        }
        let target: &mut [bool] = match pass {
            0 => shadow.w,
            1 => shadow.s,
            _ => shadow.i,
        };
        blk_impl.step_algebraic(&cx, &shadow.scratch[..sources.len()], &mut |o, v| {
            if let (Some(out), Value::Boolean(b)) = (blk.outputs.get(o), v) {
                target[out.0 as usize] = b;
            }
        });
    }
}

/// Evaluate exactly one HostTick v1 transition at absolute model time `t_now` in seconds.
/// This raw entry bypasses admission. Before staging any input, callers must run
/// [`crate::frame::check_time`] on every frame, including startup and repeats, to
/// prevent sampled-clock errors and positive Stage holds rounding away.
/// Host-driven external inputs must already be staged into `state.values`. Calling this function
/// again with the same `t_now` performs another transition; it is not an internal event iteration.
/// The hot path is allocation/IO/hashing/store-free (`01` §9). See the module docs for the order of
/// the four passes and why the update is separate from the emit. This function does not panic when
/// BUILD's validated model, schedule, block, and state-layout invariants hold.
///
/// **After an unwind.** A diagnostics sink or a caller-supplied [`Block`] can panic. The frame is
/// then part-evaluated: some blocks of `ctx.state` hold this frame's state and others the previous
/// frame's, and nothing in the state records which. A caller that catches the unwind must replace
/// the whole [`RunState`] (with a copy taken before the call, or a newly allocated state and a new
/// clock) before it evaluates again; running the same frame a second time would advance by `step`
/// again every block the first attempt had already updated. This raw entry does not refuse such
/// a state. The frame driver does: it refuses every later frame with
/// [`FrameRefusal::FrameTainted`](crate::frame::FrameRefusal::FrameTainted).
pub fn eval_tick(ctx: &mut EvalContext, t_now: f64) {
    // Reference execution: without a recorder no firing can return a numeric fault.
    let _ = eval_frame::<false>(ctx, t_now, Probe::default(), None);
}

/// In-place instrumented evaluator. Refusal here is *not* an atomic frame operation: it leaves the
/// state part-written, as an unwind of [`eval_tick`] does.
#[cfg(test)]
pub(crate) fn eval_with_probe(
    ctx: &mut EvalContext,
    t_now: f64,
    probe: Probe<'_>,
) -> Result<(), EvaluationFault> {
    eval_frame::<true>(ctx, t_now, probe, None)
}

/// A checked attempt owns all writable buffers but borrows the accepted state's slot directory.
pub(crate) fn eval_frame<const CHECKED: bool>(
    ctx: &mut EvalContext,
    t_now: f64,
    probe: Probe<'_>,
    layout: Option<(&[StateSlot], &[usize])>,
) -> Result<(), EvaluationFault> {
    let model = ctx.model;
    let schedule = ctx.schedule;
    let blocks = ctx.blocks;
    let diag = ctx.diagnostics;
    let initial = ctx.initial;
    let step = ctx.step;
    let skipped = ctx.skipped;
    let RunState {
        values,
        words,
        slots,
        slot_of,
        scratch,
        shadow_w,
        shadow_s,
        shadow_i,
        shadow_scratch,
        t,
    } = &mut *ctx.state;
    // Specialize the reference loop even in a host that links both execution modes.
    let probe = if CHECKED { probe } else { Probe::default() };
    let (slots, slot_of) = layout.unwrap_or((slots, slot_of));
    *t = t_now;
    let cx = Ctx::new(t_now, diag)
        .with_initial(initial)
        .with_step(step)
        .with_skipped(skipped)
        .with_numeric(probe);
    // The schedule must be tick-ready: `compile` fills `driver_of` (a bare `topo_sort` result does
    // not). Caught in debug so a direct `topo_sort` → `eval_tick` misuse fails loudly, not via an
    // out-of-range gather.
    debug_assert_eq!(
        schedule.driver_of.len(),
        values.len(),
        "Schedule.driver_of not populated — build the schedule with compile(), not topo_sort()"
    );

    // ADVANCE — carry [S] interval state to this frame. No interval ends at the initial frame or at
    // a repeated time; the comparison is by value, because `-0.0` after `+0.0` steps by `-0.0`.
    if !initial && step != 0.0 {
        for &bid in &schedule.order {
            let blk_impl = blocks[bid.0 as usize].as_ref();
            if blk_impl.kind() != BlockKind::Stateful {
                continue;
            }
            let slot = slots[slot_of[bid.0 as usize]];
            let region = &mut words[slot.offset..slot.offset + slot.len];
            blk_impl.advance_state(&cx.for_block(bid), region);
            finish_firing(probe, bid, Pass::Advance)?;
        }
    }

    // EMIT — atomic block firing: all of a block's outputs are produced in one call.
    for &bid in &schedule.order {
        let cx = cx.for_block(bid);
        let blk = &model.blocks[bid.0 as usize];
        let blk_impl = blocks[bid.0 as usize].as_ref();
        let view = ShadowView {
            w: shadow_w,
            s: shadow_s,
            i: initial.then_some(&shadow_i[..]),
        };
        let n = gather(
            blk,
            blk_impl.settled_event_inputs(),
            schedule,
            values,
            view,
            scratch,
        );
        let inputs = &scratch[..n];
        let mut emit = |o, v| {
            // Blocks call this through dyn FnMut; specialize the callback itself as well.
            let output_probe = if CHECKED { probe } else { Probe::default() };
            store_output(blk, values, output_probe, o, v);
        };
        match blk_impl.kind() {
            BlockKind::Algebraic => {
                // Observe gathered Real wires before a comparison, reduction or cast.
                // Stateful blocks can have feedback cuts: gathering is not a read by the equation.
                if probe.enabled() {
                    for (port, value) in inputs.iter().enumerate() {
                        if let Value::Real(real) = value {
                            probe.observe(Site::Input(port), *real);
                            finish_firing(probe, bid, Pass::Emit)?;
                        }
                    }
                }
                blk_impl.step_algebraic(&cx, inputs, &mut emit);
            }
            BlockKind::Stateful => {
                let slot = slots[slot_of[bid.0 as usize]];
                let region = &words[slot.offset..slot.offset + slot.len];
                blk_impl.emit_from_state(&cx, inputs, region, &mut emit);
            }
        }
        finish_firing(probe, bid, Pass::Emit)?;
        // The event plan's shadow pass: a marked logic block's `w` and `s`, right after it emits
        // (its inputs' producers come earlier in the order).
        if let Some(sources) = schedule.events.step(bid.0 as usize) {
            let mut shadow = Shadow {
                w: shadow_w,
                s: shadow_s,
                i: shadow_i,
                scratch: shadow_scratch,
            };
            shadow_step(blk, blk_impl, sources, values, &mut shadow, initial, t_now);
        }
    }

    // Nothing writes a connector or a shadow value after the emit, so a block's update and commit
    // gather the same inputs.
    let view = ShadowView {
        w: shadow_w,
        s: shadow_s,
        i: initial.then_some(&shadow_i[..]),
    };
    let gather_inputs = |bid: BlockId, scratch: &mut [Value]| {
        let index = bid.0 as usize;
        let settled = blocks[index].settled_event_inputs();
        gather(
            &model.blocks[index],
            settled,
            schedule,
            values,
            view,
            scratch,
        )
    };

    // UPDATE — [S] state, after every emit, so updates read current-tick inputs.
    for &bid in &schedule.order {
        let blk_impl = blocks[bid.0 as usize].as_ref();
        if blk_impl.kind() != BlockKind::Stateful {
            continue;
        }
        let n = gather_inputs(bid, scratch);
        let slot = slots[slot_of[bid.0 as usize]];
        let region = &mut words[slot.offset..slot.offset + slot.len];
        blk_impl.update_state(&cx.for_block(bid), &scratch[..n], region);
        finish_firing(probe, bid, Pass::Update)?;
    }

    // COMMIT — the inputs an [S] block holds until the next frame, after every update.
    for &bid in &schedule.order {
        let blk_impl = blocks[bid.0 as usize].as_ref();
        if blk_impl.kind() != BlockKind::Stateful {
            continue;
        }
        let n = gather_inputs(bid, scratch);
        let slot = slots[slot_of[bid.0 as usize]];
        let region = &mut words[slot.offset..slot.offset + slot.len];
        blk_impl.commit_state(&cx.for_block(bid), &scratch[..n], region);
        finish_firing(probe, bid, Pass::Commit)?;
    }
    Ok(())
}

/// Public alias for [`eval_tick`] used by `06`/`08` (`01` §6.2: the same function).
pub use eval_tick as run_tick;
