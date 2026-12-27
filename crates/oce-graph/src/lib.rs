#![forbid(unsafe_code)]
#![cfg_attr(not(any(feature = "std", test)), no_std)]
// `clippy.toml` lists every `std`-only float method; the core calls `math` (libm) instead (#399).
#![deny(clippy::disallowed_methods)]
// `clippy.toml` lists `std`'s hash collections; the core uses ordered collections only (#398).
#![deny(clippy::disallowed_types)]
//! `oce-graph` — the deterministic dataflow scheduler/executor for the Open Control Engine
//! (`01-execution-model.md`).
//!
//! Two strict passes. **BUILD** (once per load, off the tick): build the direct-feedthrough
//! DAG over connector vertices, hard-reject algebraic loops (CDL §7.16), run an own Kahn
//! topological sort with declaration-order tie-break (FRAME D6), and allocate `[S]` state
//! seeded from parameters. **TICK** (the hot path): evaluate the frozen [`Schedule`] over flat
//! arrays — no graph walks, no hashing, no IO, no store. The scheduler itself allocates nothing
//! per tick, but allocation-freedom is **not** a property of the whole tick: a block's
//! `step_algebraic` may allocate. `CDL.Reals.Sort` uses stack buffers through width 64 and
//! heap-backed vectors above that width. `CDL.Reals.Log` and `CDL.Reals.Log10` warning messages
//! allocate nothing block-side, though the installed diagnostics sink may allocate. This crate is
//! **Group A**: it has zero dependency on `oce-store` or any store/database
//! crate (D-OWNER-1; `01` §10).
//!
//! Public API names (normative, `01` §6.2): the frozen schedule is [`Schedule`] (alias
//! [`CompiledSchedule`]); BUILD entry point is [`compile`]; TICK entry point is [`eval_tick`]
//! (alias [`run_tick`]) operating on an [`EvalContext`].
//!
//! BUILD (DAG + dual Kahn sorts + loop rejection) and TICK (state allocation + the four-pass eval
//! loop) are implemented; catalog breadth and ingest features grow around this scheduler contract.
//!
//! **FRAME.** [`frame`] is the HostTick v1 frame driver around [`eval_tick`]: time and input
//! checks, the accepted-frame sequence, staging and the previous-time update, slot-indexed. The
//! `oce-api` facade and the `no_std` blob entry ([`blob::Executable`]) both call it, so the
//! profile exists once.

// `no_std + alloc` without the `std` feature (docs/architecture.md, "Embeddability posture"):
// `alloc` is the floor, so a build with neither feature is refused here rather than failing
// on the first `Vec`.
extern crate alloc;

#[cfg(not(feature = "alloc"))]
compile_error!(
    "`oce-graph` needs the `alloc` feature: build with the default `std` feature, or with \
     `--no-default-features --features alloc`"
);

use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt;

use oce_blocks::{Block, EventInputRole};
use oce_model::{BlockId, ConnectorId, Model, Value};

pub mod blob;
mod build;
mod constructed;
mod continuous;
mod events;
pub mod frame;
mod tick;
mod topo;
mod work;

pub use build::{FeedthroughDag, build_driver_of, build_feedthrough_dag};
pub use constructed::charge_instance;
pub use events::{ConsumerCensus, EventPlan, ShadowSource, needs_plan};
pub use oce_blocks::{ConstructedBudget, MAX_CONSTRUCTED_WORDS};
pub use tick::{EvalContext, allocate_state, eval_tick, run_tick};
pub use topo::topo_sort;

/// The remedy for an algebraic loop that enters a block through an event input with `role`: a
/// fixed sentence, shared by [`BuildError::AlgebraicLoop`]'s message and the per-member load
/// diagnostic `oce-api` records.
///
/// The delay makes the model load and moves that input's events (or values) one frame later. It
/// does not reproduce the output of an engine that applied such events one frame late
/// internally: the integrating blocks take the reset value from the frame the delayed event fires
/// at and skip the integration step across it (`docs/execution-profile.md`).
#[must_use]
pub fn event_input_remedy(role: EventInputRole) -> &'static str {
    match role {
        EventInputRole::Condition => {
            "This input is an event input: its block applies the event at the frame where it \
             rises, so feedback into it is a loop. Remedy: insert CDL.Logical.Pre on the path into \
             it, which delays its events by one frame (it does not reproduce the output of an \
             engine that applied the event one frame late)."
        }
        EventInputRole::ResetValue => {
            "This input is the value a reset event assigns at the frame of the event, so feedback \
             into it is a loop. Remedy: insert CDL.Discrete.UnitDelay on the path into it; it \
             delays the value by one frame when its samplePeriod equals the host frame period \
             and frames land on its sample grid."
        }
    }
}

/// Display adaptor for [`BuildError::AlgebraicLoop`]'s event-input remedies: nothing when the
/// cycle passes through no event input, otherwise one ` <path>: <remedy>` clause per member.
struct EventInputHints<'a>(&'a [(ConnectorPath, EventInputRole)]);

impl fmt::Display for EventInputHints<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (path, role) in self.0 {
            write!(f, " {path}: {}", event_input_remedy(*role))?;
        }
        Ok(())
    }
}

/// The frozen per-tick evaluation order, computed once in BUILD and reused every tick (`01` §6.2).
///
/// ```compile_fail,E0639
/// use oce_graph::Schedule;
/// fn rebuild(row: Schedule) { let _ = Schedule { ..row }; }
/// ```
///
/// ```
/// use oce_graph::Schedule;
/// fn inspect(row: Schedule) { let Schedule { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, Default)]
pub struct Schedule {
    /// Blocks in topological evaluation order (block granularity; the hot loop iterates this).
    pub order: Vec<BlockId>,
    /// The underlying connector-level toposort, retained for trace tooling/debugging.
    pub connector_order: Vec<ConnectorId>,
    /// Alias/gather map (`01` §9 note (i)): `driver_of[input] = output` for every connection target,
    /// `driver_of[c] = c` otherwise. `gather_inputs` reads `values[driver_of[input]]`, so no per-tick
    /// connection copies are needed. Built in BUILD; indexed by `ConnectorId.0`.
    pub driver_of: Vec<ConnectorId>,
    /// The event plan (issue #800): which logic blocks the shadow pass evaluates and which blocks
    /// receive settled values. Derived from the wiring by [`EventPlan::derive`] in [`compile`] and
    /// in the blob decoder; empty when no event input has a pulse or sample upstream.
    pub events: EventPlan,
}

/// Public alias for [`Schedule`] used by `06`/`08` (`01` §6.2: the same type).
pub type CompiledSchedule = Schedule;

/// A `[S]` block's fixed-size state region within [`RunState::words`] (`01` §7).
///
/// ```compile_fail,E0639
/// use oce_graph::StateSlot;
/// fn rebuild(row: StateSlot) { let _ = StateSlot { ..row }; }
/// ```
///
/// ```
/// use oce_graph::StateSlot;
/// fn inspect(row: StateSlot) { let StateSlot { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct StateSlot {
    /// The owning block instance.
    pub block: BlockId,
    /// Start offset within `RunState::words`.
    pub offset: usize,
    /// Length of the region in words.
    pub len: usize,
}

impl StateSlot {
    /// Describe a block's region by its offset and length in state words.
    #[must_use]
    pub const fn new(block: BlockId, offset: usize, len: usize) -> Self {
        Self { block, offset, len }
    }
}

/// All mutable execution state — one per running model instance, owned by the engine handle.
/// The **sole** mutable structure on the tick (`01` §7).
///
/// ```compile_fail,E0639
/// use oce_graph::RunState;
/// fn rebuild(row: RunState) { let _ = RunState { ..row }; }
/// ```
///
/// ```
/// use oce_graph::RunState;
/// fn inspect(row: RunState) { let RunState { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, Default)]
pub struct RunState {
    /// Flat connector-value array, indexed by `ConnectorId.0`. These are the values that persist
    /// between ticks (CDL §7.16 principle 1); never cleared between ticks.
    pub values: Vec<Value>,
    /// Flat per-`[S]`-block state words (reinterpreted per block: `f64::to_bits`, bools, counters).
    pub words: Vec<u64>,
    /// Slot directory (immutable after BUILD): one [`StateSlot`] per `[S]` block.
    pub slots: Vec<StateSlot>,
    /// `BlockId.0` → index into [`RunState::slots`] for that block's state region, or `usize::MAX`
    /// for an `[A]` (stateless) block. Lets the tick find a block's region in O(1) (immutable after
    /// BUILD).
    pub slot_of: Vec<usize>,
    /// Preallocated per-tick input-gather scratch, sized at BUILD to the maximum block input arity.
    /// Reused every tick so the hot path performs zero heap allocation (`01` §9 req 4).
    pub scratch: Vec<Value>,
    /// Per-tick shadow values `w` of the settled-value rule (issue #800), indexed by
    /// `ConnectorId.0`: the cone with pulses and samples false. Transient: rewritten each tick
    /// before it is read, never part of a snapshot.
    pub shadow_w: Vec<bool>,
    /// Per-tick shadow values `s`: the cone with pulses false. Transient, as `shadow_w`.
    pub shadow_s: Vec<bool>,
    /// Shadow values `i` at the initial frame only: the cone at initialisation, with pulses at
    /// their frame value (the initialisation pulse) and samples false (issue #800, decision 3 as
    /// revised). Transient, as `shadow_w`; never read at a later frame.
    pub shadow_i: Vec<bool>,
    /// Preallocated scratch for the shadow pass's logic-block inputs, sized as `scratch`.
    pub shadow_scratch: Vec<Value>,
    /// Current model time `t` (seconds); advanced by the host, read by elementary blocks (`01` §8).
    pub t: f64,
}

/// A human-readable identity for a connector or block named in BUILD diagnostics (e.g. the members
/// of a [`BuildError::AlgebraicLoop`]). CXF-resolved graphs carry the authored identity: the
/// connector's [`iri`](oce_model::Connector::iri) or the block's
/// [`instance_iri`](oce_model::BlockInstance::instance_iri). Hand-built graphs without one are
/// rendered from the block class IRI and the dense block/connector ids
/// (`<class-iri>#b<block>.<dir>#c<conn>` or `<class-iri>#b<block>`).
///
/// Literal construction is part of the API (#367): callers supply connector paths by name.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectorPath(pub String);

impl fmt::Display for ConnectorPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for ConnectorPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Render as the bare quoted path so `{members:?}` on the error reads cleanly.
        write!(f, "{:?}", self.0)
    }
}

/// A BUILD error (typed; never a panic).
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BuildError {
    /// One or more connection cycles are not broken by a state-holding block. CDL §7.16 forbids
    /// algebraic loops. Carries the dotted connector paths of one concrete cycle (a single
    /// back-edge path from a deterministic DFS over the residual subgraph) for actionable
    /// diagnostics.
    ///
    /// The remedy names a delay, not an integrator: OBC also suggests an integrator, but a loop
    /// closed through one is [`BuildError::ContinuousLoop`], which this engine refuses too.
    ///
    /// When the cycle enters a block through an input that the block reads at the frame of a
    /// `when` event (a reset `trigger`, a counter's `reset`, an integrator's `y_reset_in`:
    /// [`oce_blocks::Block::event_input_role`]), `event_inputs` names those members with their
    /// role and the message adds the delay that breaks the loop there
    /// ([`event_input_remedy`]).
    #[error(
        "algebraic loop detected: {} connector(s) form a cycle not broken by a state-holding \
         block. CDL §7.16 forbids algebraic loops. Remedy: insert a delay block (CDL.Logical.Pre, \
         CDL.Discrete.UnitDelay) into the loop, since its output does not depend directly on the \
         current input.{} Cycle members: {members:?}",
        .members.len(),
        EventInputHints(.event_inputs)
    )]
    #[non_exhaustive]
    AlgebraicLoop {
        /// The dotted connector paths participating in one concrete cycle.
        members: Vec<ConnectorPath>,
        /// The members of `members` that are event inputs of their block, in cycle order, with
        /// their role. Empty when the cycle passes through none.
        event_inputs: Vec<(ConnectorPath, EventInputRole)>,
    },

    /// The connector feedthrough graph is acyclic, but **atomic block firing** (one `emit` call
    /// produces all of a block's outputs, `01` §9) still cannot schedule the model: the block-level
    /// *emit-before* graph has a cycle. This arises when one of a block's outputs feeds a path back
    /// to an input the block reads when it fires but that output does not depend on. Every
    /// registered class with that shape is stateless with mixed feedthrough: the
    /// `CDL.Routing.*ExtractSignal`, `*VectorFilter` and `*VectorReplicator` classes with two or
    /// more inputs and at least one output, `CDL.Reals.MatrixMax` / `MatrixMin` with two or more
    /// outputs, and `CDL.Reals.PIDWithReset` with `controllerType = P` (stateless, so it reads
    /// `trigger` at emit time although `y` does not depend on it). The scheduler also refuses the
    /// same shape from a stateful block's state-only output next to a feedthrough output, though
    /// no registered class has one. There is no single position at which the block can emit all
    /// its outputs consistently.
    ///
    /// The model may be **CDL-legal**: CDL §7.16 is satisfied, because no connector-level
    /// feedthrough cycle exists. This is an engine coverage limit (GitHub issue #347), refused
    /// fail-closed rather than mis-ordered. Remedy: split the block so the fed-back signal does not
    /// enter the block that produces the loop's output (or connect the element directly), or insert
    /// a delay where that is semantically acceptable. Carries the dotted block paths of one
    /// concrete cycle.
    #[error(
        "block-granularity algebraic loop: {} block(s) form an emit-before cycle that single-pass \
         atomic block firing cannot schedule, although no connector-level feedthrough cycle \
         exists. The model may be CDL-legal: the cycle arises only because each block fires all \
         of its outputs together, so a block whose output feeds back into one of its own inputs \
         cannot be ordered even when that output does not depend on that input. \
         Remedy: split the block so the fed-back signal does not enter the block that produces \
         the loop's output (e.g. a separate routing block per output, or a direct connection), \
         or insert a delay block (CDL.Logical.Pre, CDL.Discrete.UnitDelay) into the loop where \
         that is semantically acceptable. Cycle members: {members:?}",
        .members.len()
    )]
    #[non_exhaustive]
    BlockAlgebraicLoop {
        /// The dotted block paths participating in one concrete block-level feedthrough cycle.
        members: Vec<ConnectorPath>,
    },

    /// A feedback loop closes through the state of a continuous block (issue #1208,
    /// `docs/design/block-wise-hold.md` §8). The model passed both algebraic-loop checks, but a
    /// cycle of its Real connectors runs through the `u → y` state edge of a
    /// `CDL.Reals.IntegratorWithReset` or a `CDL.Reals.MovingAverage` with no `CDL.Discrete.*`
    /// block on it (a `Discrete` block's declared feedthrough is a sample and cuts the loop, and
    /// Boolean and Integer connectors are not part of the graph).
    ///
    /// The model is **CDL-legal**. The engine refuses it because it does not yet solve loops
    /// closed through continuous blocks: it would advance each block on its own, and the loop's
    /// trajectory would then depend on the frame period. Remedy: insert a
    /// `CDL.Discrete.UnitDelay` or a sampler (`CDL.Discrete.Sampler`,
    /// `CDL.Discrete.ZeroOrderHold`) into the loop, which makes it a sampled loop the engine runs.
    ///
    /// The cycle named is the shortest one through the state edge of the loop's block first in
    /// declaration order, so one model names one cycle on every run and target. It is listed from
    /// that block's input `u`, then its output `y`, and at most
    /// [`MAX_CONTINUOUS_LOOP_MEMBERS`] of its members are carried, so the error and its message
    /// stay bounded however long the cycle is.
    #[error(
        "continuous loop detected: a cycle of {cycle_len} connector(s) closes through the state \
         of continuous block(s) {state_edges:?}. The model is CDL-legal, but this engine does not \
         yet solve loops closed through continuous blocks (CDL.Reals.IntegratorWithReset, \
         CDL.Reals.MovingAverage). Remedy: insert a CDL.Discrete.UnitDelay or a sampler \
         (CDL.Discrete.Sampler, CDL.Discrete.ZeroOrderHold) into the loop; it then runs as a \
         sampled loop. Cycle members ({} of {cycle_len} listed): {members:?}",
        .members.len()
    )]
    #[non_exhaustive]
    ContinuousLoop {
        /// The dotted connector paths of the cycle in cycle order, from the input `u` of the
        /// first state edge, then its output `y`: the first [`MAX_CONTINUOUS_LOOP_MEMBERS`] of
        /// them, or all when the cycle is shorter.
        members: Vec<ConnectorPath>,
        /// The number of connectors on the whole cycle, at least 2; more than `members.len()`
        /// when the list is cut.
        cycle_len: usize,
        /// The dotted block paths of the blocks whose state edge the listed members use, in cycle
        /// order: never empty, since the list starts with one.
        state_edges: Vec<ConnectorPath>,
    },

    /// The model's `[S]` state regions would exceed [`MAX_STATE_WORDS`] words, or the allocator
    /// refused the (in-budget) state buffer. State size is input-derived — a block parameter such
    /// as `CDL.Discrete.TriggeredMovingMean.n` sizes its region — so allocation is checked and
    /// fallible rather than an uncatchable capacity-overflow panic or OOM abort. `block` is the
    /// first block (declaration order) whose region crosses the budget, or the last stateful block
    /// when the allocator itself refused. Remedy: reduce the state-sizing parameters (window
    /// lengths) or split the model.
    #[error(
        "run state too large: {requested} state word(s) requested through block {block} exceed \
         the supported maximum ({limit} words) or could not be allocated"
    )]
    #[non_exhaustive]
    StateTooLarge {
        /// Authored identity of the block at which the budget was crossed.
        block: ConnectorPath,
        /// Words requested up to and including `block`, saturated at `u64::MAX`.
        requested: u64,
        /// The enforced budget, [`MAX_STATE_WORDS`].
        limit: usize,
    },

    /// The model's constructed blocks would hold more than [`MAX_CONSTRUCTED_WORDS`] words
    /// outside their `[S]` state regions. What a block holds is input-derived: a
    /// `CDL.*.Sources.TimeTable` sizes its table from its `table_<row>_<col>` parameter names, a
    /// `CDL.Reals.MatrixGain` holds `nin × nout` gains, and every width-driven class holds its
    /// resolved port kinds. Each block is capped; this budget is the bound for a model of many,
    /// so a small document cannot make the build hold an unbounded amount. `block` is the first
    /// block (declaration order) whose construction takes the running total past the budget;
    /// it and every later block are not kept. Raised while the blocks are constructed, so
    /// before any schedule or state refusal. Remedy: reduce the table, matrix or vector sizes,
    /// or split the model.
    #[error(
        "constructed blocks too large: {requested} word(s) held by the blocks through block \
         {block} exceed the supported maximum ({limit} words)"
    )]
    #[non_exhaustive]
    ConstructedTooLarge {
        /// Authored identity of the block at which the budget was crossed.
        block: ConnectorPath,
        /// Words held by the blocks up to and including `block`, saturated at `u64::MAX`.
        requested: u64,
        /// The enforced budget, [`MAX_CONSTRUCTED_WORDS`].
        limit: usize,
    },
}

/// Maximum total `[S]` state words one model may allocate (`1 << 22` words = 32 MiB).
///
/// Every [`RunState::words`] word is input-derived through [`Block::state_len`], and some block
/// parameters size their regions with no class-level ceiling: `CDL.Discrete.TriggeredMovingMean`
/// owns `4 + n` words for an unbounded authored `n`, and `CDL.Reals.MovingAverage` (GitHub #373)
/// owns `6 + 2·(slots + 4)` words with `slots = clamp(2·ceil(delta), 2048, 131072)`. This budget
/// is the bound for all of them: crossing it is the typed [`BuildError::StateTooLarge`], never a
/// panic or allocation abort. It admits a moving mean with `n` up to about four million, about 15
/// maximum-window moving averages (`delta >= 65536 s`) or about 290 at `delta = 3600 s`, while
/// realistic equipment models use a few thousand words.
///
/// Relation to snapshots: the facade's durable snapshot cap (`MAX_SNAPSHOT_BYTES`, 64 MiB in
/// `oce-api`) is twice the budget's 32 MiB of state words, so any model that loads can always be
/// snapshotted with about 32 MiB left for connector values and the manifest. `oce-api` keeps that
/// relation with a compile-time assertion.
pub const MAX_STATE_WORDS: usize = 1 << 22;

/// The most cycle members a [`BuildError::ContinuousLoop`] carries (issue #1208). A longer cycle
/// is named by its first members and its length, so a model with a huge loop cannot make the
/// refusal, its message or the load receipt grow with it.
pub const MAX_CONTINUOUS_LOOP_MEMBERS: usize = 32;

/// BUILD: compile a flattened, validated [`Model`] into a frozen [`Schedule`] — build the
/// direct-feedthrough DAG, then run the deterministic own Kahn sort with a declaration-order
/// tie-break and algebraic-loop rejection ([`topo_sort`]); `01` §4–§6. A model that passes is then
/// searched for a continuous loop (issue #1208). Runs once per load, off the tick.
///
/// `blocks[i]` is the instantiated, parameter-resolved block impl for `BlockId(i)` (index equals
/// `BlockId.0`); its feedthrough is asked of these instances, never the bare class.
///
/// The schedule and every refusal are those of [`topo_sort`] over [`build_feedthrough_dag`]. That
/// graph has an entry for every edge, inputs times outputs of them for a block whose every output
/// reads every input, so this sorts a form of it that holds such a block's edges once per port.
/// Time and memory are then linear in the connectors, blocks and connections of a model of registry
/// blocks, up to the logarithm of the sorts, however wide a block is (issue #1222).
///
/// State allocation (`01` §7, [`allocate_state`]) is a sibling BUILD step the engine invokes
/// alongside `compile`; it is kept separate so the frozen [`Schedule`] stays a shareable,
/// state-free value.
///
/// # Errors
/// Returns [`BuildError::AlgebraicLoop`] if the direct-feedthrough graph contains a cycle that no
/// loop-breaker block cuts, or [`BuildError::BlockAlgebraicLoop`] if the connector graph is acyclic
/// but atomic block firing still cannot schedule it (`01` §9). A model that passes both and has a
/// feedback loop through the state of a continuous block is refused with
/// [`BuildError::ContinuousLoop`].
pub fn compile(model: &Model, blocks: &[Box<dyn Block>]) -> Result<Schedule, BuildError> {
    let dag = build::build_hub_dag(model, blocks);
    let mut schedule = topo_sort(&dag, model, blocks)?;
    drop(dag);
    schedule.driver_of = build_driver_of(model);
    if let Some(found) = continuous::find(model, blocks, &schedule.driver_of, true) {
        return Err(continuous_loop_error(model, blocks, &found));
    }
    schedule.events = EventPlan::derive(model, blocks, &schedule);
    Ok(schedule)
}

/// The [`BuildError::ContinuousLoop`] naming `found`: its first
/// [`MAX_CONTINUOUS_LOOP_MEMBERS`] connectors, the cycle's length, and the blocks whose state
/// edge those members use (an input of such a block followed by its state output).
fn continuous_loop_error(
    model: &Model,
    blocks: &[Box<dyn Block>],
    found: &continuous::ContinuousLoop,
) -> BuildError {
    let listed = &found.cycle[..found.cycle.len().min(MAX_CONTINUOUS_LOOP_MEMBERS)];
    let mut state_edges = Vec::new();
    for pair in listed.windows(2) {
        let (from, to) = (&model.connectors[pair[0].0 as usize], pair[1]);
        let b = from.block.0 as usize;
        let uses_state_edge = continuous::state_edge(blocks[b].as_ref()).is_some_and(|(i, j)| {
            model.blocks[b].inputs.get(i) == Some(&pair[0])
                && model.blocks[b].outputs.get(j) == Some(&to)
        });
        if uses_state_edge {
            state_edges.push(topo::block_path(model, from.block));
        }
    }
    if state_edges.is_empty() {
        // The cycle always starts with a state edge; name its block even if the list is cut short.
        state_edges.push(topo::block_path(model, found.block));
    }
    BuildError::ContinuousLoop {
        members: listed
            .iter()
            .map(|&c| topo::connector_path(model, c))
            .collect(),
        cycle_len: found.cycle.len(),
        state_edges,
    }
}

#[cfg(test)]
mod tests;
