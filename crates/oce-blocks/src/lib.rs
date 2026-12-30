#![forbid(unsafe_code)]
#![cfg_attr(not(any(feature = "std", test)), no_std)]
// `clippy.toml` lists every `std`-only float method; the core calls `math` (libm) instead (#399).
#![deny(clippy::disallowed_methods)]
// `clippy.toml` lists `std`'s hash collections; the core uses ordered collections only (#398).
#![deny(clippy::disallowed_types)]
//! `oce-blocks` — the native CDL elementary-block library and the [`Block`] trait for the
//! Open Control Engine (`03-block-library.md`).
//!
//! Every elementary block (CDL §7.6) implements [`Block`], classified statically as stateless
//! `[A]` ([`BlockKind::Algebraic`]) or stateful `[S]` ([`BlockKind::Stateful`]). Per the **arena
//! model** (`01` §7/§9) a block object is an *immutable* description (class + resolved
//! parameters); all mutable `[S]` state lives in an engine-owned `RunState.words` region, never in
//! the block struct. The split between [`Block::emit_from_state`] (emit from **prior** state) and
//! [`Block::update_state`] (store state after) is what lets `oce-graph` evaluate a tick in
//! topological order and cut algebraic loops at non-feedthrough stateful blocks. This crate is
//! **Group A**: no store, no database (D-OWNER-1); a block carries behavior only — never per-tick
//! state in the struct, never non-computational metadata (OBC §7.17). The host-facing metadata the
//! registry publishes beside the blocks (the catalog, contract port names, class descriptions and
//! settable flags; GitHub #440) lives in static tables no block reads.
//!
//! The arena trait, per-tick context seam, scalar Reals, Logical/Conversions/Integers algebraic
//! blocks, Reals dynamic blocks, PID controllers, logical timing/latch blocks, integer edge/count
//! blocks, and the `Utilities.Assert` diagnostics sink are implemented and registered by canonical
//! CDL class path. The remaining CDL catalog breadth is added family-by-family behind the same
//! trait and registry contracts.

// `no_std + alloc` without the `std` feature (docs/architecture.md, "Embeddability posture"):
// `alloc` is the floor, so a build with neither feature is refused here rather than failing
// on the first `Vec`.
extern crate alloc;

#[cfg(not(feature = "alloc"))]
compile_error!(
    "`oce-blocks` needs the `alloc` feature: build with the default `std` feature, or with \
     `--no-default-features --features alloc`"
);

use alloc::{borrow::Cow, boxed::Box, string::String, vec::Vec};

use oce_model::{ParamTable, Value, ValueType};

mod catalog;
mod catalog_rules;
mod cdl_constants;
// Host-facing authoring metadata (GitHub #440): the descriptions are `std` only, so no bare-metal
// image carries them. The parameter typing beside them is built everywhere: the compiled-schedule
// blob decoder refuses a parameter of the wrong kind with it (issue #734).
#[cfg(feature = "std")]
mod class_descriptions;
mod class_metadata;
mod class_signature;
mod compared_defaults;
mod constructed;
mod declared_parameters;
mod element_extents;
mod feedthrough;
mod frame_period;
pub use catalog_rules::ParamRuleProjection;
pub use class_signature::{
    ClassIdentityHash, class_identity_hash, class_is_target_bound, class_signature_hash,
};
pub use compared_defaults::compared_defaults;
pub use constructed::{ConstructedBudget, MAX_CONSTRUCTED_WORDS, MAX_CONSTRUCTION_PEAK_BYTES};
pub use feedthrough::FeedthroughInputs;
pub use frame_period::{FramePeriod, FramePeriodError};
mod conversions;
mod discrete;
mod discrete_sampled;
mod dwell;
mod dynamics;
mod held_input;
mod integers;
mod integers_edge;
mod integers_stage;
mod logical;
mod logical_latch;
mod logical_proof;
mod logical_timing;
mod logical_variable_pulse;
mod lowering;
mod math;
#[doc(hidden)]
pub mod numeric;
mod param_kinds;
mod param_limits;
mod param_templates;
mod pid;
pub mod port_names;
mod port_values;
mod psychrometrics;
mod pulse_lattice;
mod reals_arithmetic;
mod reals_comparators;
mod reals_filters;
mod reals_integrator;
mod reals_matrix;
mod reals_moving_average;
mod reals_ramp;
mod reals_sources;
mod reals_transcendental;
mod reals_vector_reductions;
mod registry;
#[cfg(feature = "std")]
mod resolved_ports;
mod sample_lattice;

#[cfg(feature = "std")]
pub use catalog::catalog;
pub use catalog::{
    CatalogEntry, DefaultLiteral, DefaultSource, ParamDefault, PortInfo, PortNaming,
};
pub use cdl_constants::SMALL;
#[cfg(feature = "std")]
pub use class_metadata::class_description;
pub use class_metadata::{ClassParameter, class_parameters, parameter_value_type};
pub use declared_parameters::{
    MAX_COMPARED_NAME_BYTES, MAX_SUGGESTION_DISTANCE, declares_parameter,
    nearest_declared_parameter, spells_array_element,
};
pub use element_extents::{BoundCells, bound_cells, element_outside_extent};
pub use param_kinds::{
    MAX_EXACT_INTEGER_AS_REAL, ParameterKindFault, admits_parameter_value, exact_real,
    parameter_kind_fault, parameter_kind_is_ruled,
};
pub use param_templates::{
    PARAM_COL_PLACEHOLDER, PARAM_INDEX_PLACEHOLDER, PARAM_ROW_PLACEHOLDER, ParamNameTemplate,
};
#[cfg(feature = "std")]
pub use resolved_ports::{
    PortSide, ResolvedPort, ResolvedPorts, ResolvedPortsError, ports_for_signature, resolved_ports,
};
mod routing;
mod routing_boolean;
mod routing_integer;
mod runtime_warning;
mod settled;
mod slew_rate_limits;
mod source_pulse;
mod source_timetable;
mod state_contract;
mod state_contract_registry;
mod state_contract_sample_clock;
mod state_contract_stage;
mod utilities;
mod warning_budget;
pub use runtime_warning::RuntimeWarningCode;
#[doc(hidden)]
pub use warning_budget::warning_message_bytes;

pub use conversions::{BooleanToInteger, BooleanToReal, IntegerToReal, RealToInteger};
pub use discrete::{TriggeredMax, TriggeredMovingMean, TriggeredSampler, UnitDelay};
pub use discrete_sampled::{FirstOrderHold, Sampler, ZeroOrderHold};
pub use integers::{
    IntegerAbs, IntegerAdd, IntegerAddParameter, IntegerConstant, IntegerEqual, IntegerGreater,
    IntegerGreaterEqual, IntegerGreaterEqualThreshold, IntegerGreaterThreshold, IntegerLess,
    IntegerLessEqual, IntegerLessEqualThreshold, IntegerLessThreshold, IntegerMax, IntegerMin,
    IntegerMultiSum, IntegerMultiply, IntegerSubtract, IntegerSwitch,
};
pub use integers_edge::{IntegerChange, OnCounter};
pub use integers_stage::IntegerStage;
pub use logical::{
    And, Edge, LogicalConstant, LogicalSwitch, MultiAnd, MultiOr, Nand, Nor, Not, Or, Pre,
    SampleTrigger, Xor,
};
pub use logical_latch::{FallingEdge, Latch, LogicalChange, Toggle};
pub use logical_proof::Proof;
pub use logical_timing::{Timer, TimerAccumulating, TrueDelay, TrueFalseHold, TrueHoldWithReset};
pub use logical_variable_pulse::LogicalVariablePulse;
pub use lowering::{BooleanPassThrough, IntegerPassThrough, RealPassThrough};
pub use param_limits::{PARAM_LIMITS, ParamLimits};
pub use pid::{Pid, PidWithReset};
pub(crate) use port_values::{emit_real, read_bool, read_int, read_real};
pub use psychrometrics::{DewPointTDryBulPhi, SpecificEnthalpyTDryBulPhi, WetBulbTDryBulPhi};
pub use reals_arithmetic::{
    Abs, Add, AddParameter, Average, Constant, Divide, Limiter, Line, Max, Min, Modulo, Multiply,
    MultiplyByParameter, Round, Sqrt, Subtract, Switch,
};
pub use reals_comparators::{Greater, GreaterThreshold, Hysteresis, Less, LessThreshold};
pub use reals_filters::{Derivative, LimitSlewRate};
pub use reals_integrator::IntegratorWithReset;
pub use reals_matrix::{MatrixGain, MatrixMax, MatrixMin, MatrixReductionAxis, Sort};
pub use reals_moving_average::MovingAverage;
pub use reals_ramp::Ramp;
pub use reals_sources::{CalendarTime, CivilTime, SourceRamp, SourceSin};
pub use reals_transcendental::{Acos, Asin, Atan, Atan2, Cos, Exp, Log, Log10, Sin, Tan};
pub use reals_vector_reductions::{MultiMax, MultiMin, MultiSum};
pub use registry::{
    DerivedParameterValue, UsedParameterValue, derived_parameter_operand, derived_parameter_value,
    derived_parameter_values, lookup, used_parameter_values,
};
pub use routing::{
    RealExtractSignal, RealExtractor, RealScalarReplicator, RealVectorFilter, RealVectorReplicator,
};
pub use routing_boolean::{
    BooleanExtractSignal, BooleanExtractor, BooleanScalarReplicator, BooleanVectorFilter,
    BooleanVectorReplicator,
};
pub use routing_integer::{
    IntegerExtractSignal, IntegerExtractor, IntegerScalarReplicator, IntegerVectorFilter,
    IntegerVectorReplicator,
};
pub use settled::EventSignal;
pub use source_pulse::{IntegerPulse, LogicalPulse, RealPulse};
pub use source_timetable::{
    IntegerTimeTable, LogicalTimeTable, MIN_TIMETABLE_PERIOD, RealTimeTable,
    TimeTableExtrapolation, TimeTableSmoothness,
};
pub use utilities::{Assert, SunRiseSet};

/// Wall-clock-free model time in seconds, chosen by the host scheduler (CDL §7.16; `01` §8).
pub type Time = f64;

/// The two execution classes — the whole ballgame (`03` §1.1).
///
/// Deliberately exhaustive (#367): each execution class needs an allocation policy.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum BlockKind {
    /// Stateless `[A]`: `y = f(p, t, u)`. Empty state.
    Algebraic,
    /// Stateful `[S]`: `y = f(p, t, u, x)`; owns per-instance state across ticks.
    Stateful,
}

/// The part an input plays in a `when` event that its block applies at the frame of the event
/// (HostTick v1, `docs/execution-profile.md`). Such an input feeds through to the block's output,
/// so feedback into it from that output is an algebraic loop; the role names the delay that breaks
/// it. Reported by [`Block::event_input_role`] and used only to word load diagnostics.
///
/// Deliberately exhaustive (#367): feedback diagnostics depend on the event role.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum EventInputRole {
    /// A Boolean input whose false-to-true transition is the event (`trigger`, `reset`). A
    /// `CDL.Logical.Pre` on the path into it delays its events by one frame.
    Condition,
    /// A `Real` value the event assigns (`IntegratorWithReset.y_reset_in`). A
    /// `CDL.Discrete.UnitDelay` on the path into it delays the value by one frame when its
    /// `samplePeriod` equals the host frame period and frames land on its sample grid.
    ResetValue,
}

/// The kind of value a port carries on the hot path (Real/Integer/Boolean only; §7.8 admits no
/// String connector, and enumerations are parameters not signals).
///
/// Deliberately exhaustive (#367): each port kind needs a signal representation.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PortKind {
    /// A `Real` (`f64`) port.
    Real,
    /// An `Integer` (`i64`) port.
    Integer,
    /// A `Boolean` (`bool`) port.
    Boolean,
}

/// Static interface descriptor for an elementary block class. Fixed-width blocks use this directly
/// for their BUILD-time port contract. Parameter-width blocks publish their default-width class
/// descriptor here and override [`Block::resolved_signature`] for the authoritative instance
/// signature. Carries no non-computational metadata (OBC §7.17).
///
/// ```compile_fail,E0639
/// use oce_blocks::BlockSignature;
/// fn rebuild(row: BlockSignature) { let _ = BlockSignature { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::BlockSignature;
/// fn inspect(row: BlockSignature) { let BlockSignature { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct BlockSignature {
    /// Canonical class path, e.g. `"CDL.Reals.PID"`.
    pub class_path: &'static str,
    /// Input port kinds in declaration order (index = port index).
    pub inputs: &'static [PortKind],
    /// Output port kinds in declaration order (index = port index).
    pub outputs: &'static [PortKind],
    /// Static class-level state hint. For parameter-dependent classes, use [`Block::kind`] on the
    /// resolved instance for the authoritative `[A]`/`[S]` allocation decision.
    pub stateful: bool,
}

impl BlockSignature {
    /// Describe a class with static, declaration-ordered port slices and its class-level state hint.
    #[must_use]
    pub const fn new(
        class_path: &'static str,
        inputs: &'static [PortKind],
        outputs: &'static [PortKind],
        stateful: bool,
    ) -> Self {
        Self {
            class_path,
            inputs,
            outputs,
            stateful,
        }
    }
}

/// Maximum resolved width of one vector-style CDL port accepted by native block constructors.
///
/// This bounds input-derived BUILD-time allocation for blocks such as `MultiAnd(nin=...)` while
/// keeping any realistic equipment-control vector well inside the supported range.
pub const MAX_RESOLVED_PORT_WIDTH: usize = 1 << 20;

/// The largest resolved input or output arity any registered class constructs, for any parameter
/// table: twice [`MAX_RESOLVED_PORT_WIDTH`].
///
/// Every width-driven class bounds each vector port by [`MAX_RESOLVED_PORT_WIDTH`] (a product
/// width above it resolves to zero). No class has more than one vector port in one direction
/// except `CDL.Reals.Sort`, whose outputs are `y[nin]` and `yIdx[nin]`; the rest add at most one
/// scalar to a vector (`CDL.Routing.*Extractor`: `index` and `u[nin]`). The compiled-schedule
/// blob decoder refuses a port list longer than this before allocating for it, and
/// `tests/hostile_parameters.rs` checks the bound against every constructor.
pub const MAX_RESOLVED_ARITY: usize = 2 * MAX_RESOLVED_PORT_WIDTH;

/// A BUILD-time port shape for vector-style CDL connector declarations after parameter resolution.
///
/// The engine still stores and ticks one scalar [`oce_model::ConnectorId`] per element. A shape only
/// tells the block constructor or validator how many consecutive scalar ports a source connector such
/// as `u[nin]` expands to, in source declaration order.
///
/// ```compile_fail,E0639
/// use oce_blocks::PortShape;
/// fn rebuild(row: PortShape) { let _ = PortShape { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::PortShape;
/// fn inspect(row: PortShape) { let PortShape { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortShape {
    /// Scalar value kind for each flattened element.
    pub kind: PortKind,
    /// Number of flattened scalar elements. `0` is legal for source-verified empty vectors.
    pub width: usize,
}

impl PortShape {
    /// Build a resolved shape for `width` consecutive scalar ports of `kind`.
    #[must_use]
    pub const fn new(kind: PortKind, width: usize) -> Self {
        Self { kind, width }
    }

    /// Build a scalar one-element port shape.
    #[must_use]
    pub const fn scalar(kind: PortKind) -> Self {
        Self::new(kind, 1)
    }

    /// Append this shape's flattened scalar port kinds to `out`.
    pub fn extend_kinds(&self, out: &mut Vec<PortKind>) {
        out.extend(core::iter::repeat_n(self.kind, self.width));
    }

    /// Return this shape as a vector of flattened scalar port kinds.
    #[must_use]
    pub fn to_kinds(self) -> Vec<PortKind> {
        let mut out = Vec::with_capacity(self.width);
        self.extend_kinds(&mut out);
        out
    }
}

/// Instance-resolved block interface descriptor used by BUILD-time validators.
///
/// Fixed-width blocks borrow their static [`BlockSignature`] slices without allocation. Dynamic
/// blocks can borrow vectors stored on the immutable block instance, so port expansion happens once
/// at load and never on the tick.
///
/// ```compile_fail,E0639
/// use oce_blocks::ResolvedBlockSignature;
/// fn rebuild(row: ResolvedBlockSignature<'_>) { let _ = ResolvedBlockSignature { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::ResolvedBlockSignature;
/// fn inspect(row: ResolvedBlockSignature<'_>) { let ResolvedBlockSignature { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct ResolvedBlockSignature<'a> {
    /// Canonical class path, e.g. `"CDL.Reals.PID"`.
    pub class_path: &'static str,
    /// Input port kinds in resolved declaration order.
    pub inputs: Cow<'a, [PortKind]>,
    /// Output port kinds in resolved declaration order.
    pub outputs: Cow<'a, [PortKind]>,
}

impl<'a> ResolvedBlockSignature<'a> {
    /// Describe an instance with declaration-ordered ports, borrowing slices or taking owned vectors.
    ///
    /// ```
    /// use std::borrow::Cow;
    /// use oce_blocks::{BlockSignature, PortKind, ResolvedBlockSignature};
    ///
    /// static CLASS: BlockSignature =
    ///     BlockSignature::new("Example", &[PortKind::Real], &[], false);
    /// const FIXED: ResolvedBlockSignature<'static> = ResolvedBlockSignature::from_static(&CLASS);
    /// assert_eq!(&*FIXED.inputs, &[PortKind::Real]);
    ///
    /// let inputs = [PortKind::Real, PortKind::Real];
    /// let resolved = ResolvedBlockSignature::new(CLASS.class_path, &inputs[..], vec![PortKind::Real]);
    /// assert!(matches!(resolved.inputs, Cow::Borrowed(ports) if ports.as_ptr() == inputs.as_ptr()));
    /// assert!(matches!(resolved.outputs, Cow::Owned(ports) if ports == [PortKind::Real]));
    /// ```
    #[must_use]
    pub fn new(
        class_path: &'static str,
        inputs: impl Into<Cow<'a, [PortKind]>>,
        outputs: impl Into<Cow<'a, [PortKind]>>,
    ) -> Self {
        Self {
            class_path,
            inputs: inputs.into(),
            outputs: outputs.into(),
        }
    }

    /// Borrow a fixed-width class signature as a resolved instance signature.
    #[must_use]
    pub const fn from_static(signature: &'static BlockSignature) -> Self {
        Self {
            class_path: signature.class_path,
            inputs: Cow::Borrowed(signature.inputs),
            outputs: Cow::Borrowed(signature.outputs),
        }
    }
}

/// A diagnostics sink for `Utilities.Assert` and unit warnings — injected by the scheduler,
/// never a global, to keep the crate store-free and side-effect-explicit (`03` §2.4).
pub trait Diagnostics {
    /// Emit an advisory at model time `t`; `block_index` is local to the executing model.
    fn warn(
        &self,
        source: &str,
        block_index: u32,
        code: RuntimeWarningCode,
        message: &str,
        t: Time,
    );
}

/// Per-tick block execution context. The scheduler owns the diagnostics sink and supplies the
/// model time; blocks read time through [`Ctx::t`] and report warnings through [`Ctx::warn`].
pub struct Ctx<'a> {
    block_index: u32,
    t: Time,
    diag: &'a dyn Diagnostics,
    initial: bool,
    /// `None` on a context no frame driver built.
    step: Option<f64>,
    skipped: f64,
    numeric: numeric::Probe<'a>,
}

impl<'a> Ctx<'a> {
    /// Build a per-tick context from scheduler-owned time and diagnostics sink. The context is not
    /// the initial frame ([`Ctx::with_initial`]) and carries no time step: supply one with
    /// [`Ctx::with_step`] before evaluating a class that keeps time, because [`Ctx::step`] panics
    /// in a debug build without it.
    #[must_use]
    pub fn new(t: Time, diag: &'a dyn Diagnostics) -> Self {
        Self {
            t,
            diag,
            block_index: 0,
            initial: false,
            step: None,
            skipped: 0.0,
            numeric: numeric::Probe::default(),
        }
    }

    /// Attach the scheduler's per-evaluation numeric instrument.
    #[doc(hidden)]
    pub fn with_numeric(mut self, probe: numeric::Probe<'a>) -> Self {
        self.numeric = probe;
        self
    }

    /// Scope this firing to its executable block. Direct single-block contexts default to index 0.
    #[must_use]
    pub fn for_block(&self, block: oce_model::BlockId) -> Self {
        Self {
            block_index: block.0,
            ..*self
        }
    }

    /// Re-evaluate feedthrough maths already observed during emit, for the same inputs
    /// and prior state. Update-only arithmetic and state writes keep the original probe.
    fn already_emitted(&self) -> Self {
        Self {
            numeric: numeric::Probe::default(),
            ..*self
        }
    }

    /// Read a Real input used by the active equation, before a floor, cast or comparison.
    fn real_input(&self, inputs: &[Value], port: usize) -> f64 {
        self.numeric
            .observe(numeric::Site::Input(port), read_real(inputs, port))
    }

    /// The same context, marked as the initial frame when `initial` is true: the first frame after
    /// every state region was seeded by [`Block::init_state`] (a load, a `resume` after parameter
    /// edits, or a restore of a snapshot taken before any frame). The frame driver sets it from
    /// its previous accepted time being unset. Blocks whose `when` is inactive at initialisation
    /// read it through [`Ctx::is_initial`] (issue #800, decision 3).
    #[must_use]
    pub fn with_initial(mut self, initial: bool) -> Self {
        self.initial = initial;
        self
    }

    /// Whether this is the initial frame ([`Ctx::with_initial`]).
    #[must_use]
    pub fn is_initial(&self) -> bool {
        self.initial
    }

    /// The same context carrying the frame driver's time step in seconds: this frame's time
    /// less the previous accepted frame's, and `0.0` at the initial frame. The frame driver
    /// computes it from its own previous accepted time, and the evaluator sets it here on every
    /// evaluation. It is the only source of a block's step: no class stores a previous time
    /// (issue #1164). A direct single-block context must supply it, with `0.0` at the initial
    /// frame, before it evaluates a class that keeps time.
    #[must_use]
    pub fn with_step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    /// The same context carrying the driver's skipped total in seconds: the sum of the intervals
    /// the host re-anchored over. No re-anchor call exists yet, so the driver always supplies
    /// `+0.0`, and no class reads it.
    #[must_use]
    pub fn with_skipped(mut self, skipped: f64) -> Self {
        self.skipped = skipped;
        self
    }

    /// The frame's time step in seconds, as the frame driver computed it ([`Ctx::with_step`]):
    /// `0.0` at the initial frame and at a repeated time. On a driver's context it is never
    /// below zero; it is `-0.0` when a frame at `-0.0` follows one at `+0.0`, which the driver
    /// admits as a repeated time.
    ///
    /// # Panics
    /// In a debug build, on a context that was never given a step: a class that integrates would
    /// otherwise stand still and report nothing. A release build reads `0.0` there.
    #[must_use]
    pub fn step(&self) -> f64 {
        debug_assert!(self.step.is_some(), "no time step: see Ctx::with_step");
        self.step.unwrap_or(0.0)
    }

    /// The driver's skipped total in seconds ([`Ctx::with_skipped`]); `+0.0` today.
    #[must_use]
    pub fn skipped(&self) -> f64 {
        self.skipped
    }

    /// Current model time in seconds.
    #[must_use]
    pub fn t(&self) -> Time {
        self.t
    }

    /// Emit a warning at this context's model time.
    pub fn warn(&self, source: &str, code: RuntimeWarningCode, message: &str) {
        self.diag
            .warn(source, self.block_index, code, message, self.t);
    }
}

/// Zero-size diagnostics sink used where assertions are intentionally dropped.
pub struct NoopDiagnostics;

impl Diagnostics for NoopDiagnostics {
    fn warn(&self, _: &str, _: u32, _: RuntimeWarningCode, _: &str, _: Time) {}
}

/// The core elementary-block contract (CDL §7.6) — the **arena model** (`01` §7/§9, the binding
/// FRAME Block-trait resolution). A block object is an *immutable* description (class + parameters
/// resolved at construction); all mutable per-instance `[S]` state lives in an engine-owned flat
/// region (`RunState.words`), never in the block struct. This keeps the frozen schedule shareable
/// and keeps per-instance state out of the allocator (`01` §7 req 4, §9 req 4), so every method
/// takes `&self`, except [`Block::declare_frame_period`], which belongs to the construction. It
/// does **not** make the tick zero-allocation: an implementation may allocate inside
/// [`Block::step_algebraic`]; `CDL.Reals.Sort` uses stack buffers through width 64 and a
/// heap-backed fallback above that width.
///
/// `[A]` blocks override [`Block::step_algebraic`]. `[S]` blocks set [`Block::state_len`], seed via
/// [`Block::init_state`], and override [`Block::emit_from_state`] + [`Block::update_state`]. One
/// that integrates an input over the time between frames also overrides [`Block::advance_state`]
/// and [`Block::commit_state`]. The evaluator runs the four in the order advance, emit, update,
/// commit, each over the whole schedule before the next.
///
/// The trait is **`Send + Sync`** (R-API-PY-2 / `08` R-ENG-1): a block holds only resolved
/// parameters — plain owned `f64`/`bool` data, no `Rc`/`RefCell`/raw pointers (per-instance mutable
/// `[S]` state lives in the engine's `RunState`, never here) — so `Box<dyn Block>` is `Send + Sync`
/// and the frozen schedule is shareable across host threads as `Arc<oce_api::Engine>`. The bound is a
/// zero-cost marker; it is what lets `oce-api`'s `_assert_send_sync` compile.
pub trait Block: Send + Sync {
    /// Class-level interface descriptor. For fixed-width classes this is the same shape used at
    /// BUILD. For parameter-width classes this is the default-width descriptor; call
    /// [`Block::resolved_signature`] on the resolved instance for authoritative port arity.
    fn signature(&self) -> &'static BlockSignature;

    /// Parameter-resolved interface descriptor. Validators use this after the registry constructor
    /// has folded parameters such as `nin`, so variadic/vector CDL ports expand to scalar port kinds
    /// before `oce-graph` indexes the flattened connector arenas.
    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature::from_static(self.signature())
    }

    /// Stateless `[A]` vs stateful `[S]` (CDL §7.2/§7.6). Queried on the parameter-resolved
    /// instance, never the bare class (`01` §4.2 design note).
    fn kind(&self) -> BlockKind;

    /// Direct-feedthrough oracle: returns `true` iff output `out_idx` algebraically (zero-time,
    /// same-tick) depends on input `in_idx`. This is what cuts the DAG for loop-breakers
    /// (`01` §4.2; `03` §3). Loop-breaker `[S]` blocks return `false` for the state-bearing path.
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool;

    /// The inputs output `out_idx` feeds through from, described in constant space: exactly the
    /// inputs `i` below the resolved input count for which [`Block::feeds_through`]`(i, out_idx)`
    /// is true ([`FeedthroughInputs`] defines each form). A graph search reads this to follow each
    /// of a block's feedthrough edges once instead of asking every `(input, output)` pair, which
    /// for a wide routing block is quadratic in its ports.
    ///
    /// The default is [`FeedthroughInputs::Scan`], which makes no claim; it is exact for any
    /// block. Every registry class whose port count is set by a parameter answers a description
    /// instead, and `tests/feedthrough_inputs.rs` holds every registry class's answer to its own
    /// [`Block::feeds_through`] across parameter tables. Called only with `out_idx` below the
    /// resolved output count; any other value returns some answer. Never panics.
    ///
    /// # What a wrong answer costs
    ///
    /// `oce-graph`'s search for continuous loops, in BUILD and in the compiled-schedule decoder,
    /// reads only this answer for a block's feedthrough, whatever its [`Block::kind`]. There an
    /// answer that disagrees with [`Block::feeds_through`] is a safety defect, not a slow path:
    ///
    /// - **An input too few** hides that edge: a feedback loop closed through it and the state of
    ///   a continuous block loads, and runs with a frame-dependent trajectory instead of being
    ///   refused.
    /// - **An input too many** adds an edge the block does not have: a legal model is refused as
    ///   a continuous loop.
    ///
    /// BUILD's schedule reads this answer for an algebraic block only, and asks a stateful one
    /// [`Block::feeds_through`] for every pair. A wrong answer changes neither the order the blocks
    /// fire in nor whether a model is refused for an algebraic loop, because an algebraic block
    /// waits for all its inputs whatever it describes. It can change which loop that refusal names,
    /// and the connector order the schedule records. The decoder's check of the schedule it was
    /// given never reads this answer.
    ///
    /// **[`FeedthroughInputs::Scan`]** is always exact but costs one [`Block::feeds_through`] query
    /// per input for each output that is read: inputs × outputs for the block, quadratic in its
    /// ports when a parameter sets their count. Only a class with a fixed port count may answer it,
    /// and a stateful class with inputs pays it in BUILD whatever it answers.
    fn feedthrough_inputs(&self, _out_idx: usize) -> FeedthroughInputs {
        FeedthroughInputs::Scan
    }

    /// The role input `in_idx` plays in a `when` event this resolved block applies at the frame of
    /// the event, or `None` when it plays none. Every input with a role also feeds through
    /// ([`Block::feeds_through`]); the role only words the remedy of an algebraic loop through it.
    /// The default is `None`. Never panics.
    fn event_input_role(&self, _in_idx: usize) -> Option<EventInputRole> {
        None
    }

    /// The declared inputs (indices into the resolved signature, ascending) whose `when` events
    /// follow the settled-value rule of issue #800 (`docs/design/pulse-event-inputs.md`). For
    /// each, `oce-graph` may append two Boolean values after the declared inputs, `w` then `s`, in
    /// this order; when it appends none the block reads `w = s = v` (see the `settled` module).
    /// Every listed input feeds through to an output. The default is none. Never panics.
    fn settled_event_inputs(&self) -> &[usize] {
        &[]
    }

    /// What this block's outputs are to an event input's cone ([`EventSignal`]). A class property,
    /// independent of parameter values. The default is [`EventSignal::Level`].
    fn event_signal(&self) -> EventSignal {
        EventSignal::Level
    }

    /// Take the frame period the host declared, as the last step of the construction.
    ///
    /// [`RegistryEntry::build`] calls it once, right after the constructor and before anything
    /// reads the instance, and only when a period is declared: a block that never gets the call is
    /// a block with no declared period. Nothing calls it later, so a built block stays immutable.
    ///
    /// An implementation may size its state region ([`Block::state_len`]) for the period. It must
    /// not change its ports, its [`Block::kind`], its feedthrough or its
    /// [`Block::constructed_words`]: those are also read from instances built without the period.
    ///
    /// **The period may change a block only through its state length.** Two periods that give one
    /// parameter table the same length must give the same block: the same outputs, coefficients,
    /// initial state and warnings. The blob encoder (`oce_graph::blob::encode`) relies on it: the
    /// state length is all it compares to tell that a blob would record another period than its
    /// blocks were built for. A block that used the period in any other way would pass with a wrong
    /// period recorded. The decoder would then refuse a different initial state, by its CRC, and
    /// would run different outputs or coefficients without a word. So a class that needs more than
    /// a length must first give the encoder another way to tell.
    ///
    /// The default ignores the period. `CDL.Reals.MovingAverage` is the only registered class that
    /// uses it. A block that delegates to another must forward it. Never panics.
    fn declare_frame_period(&mut self, _period: FramePeriod) {}

    /// Word count of this block's `[S]` state region within `RunState.words` (0 for `[A]`). Fixed
    /// at BUILD; the tick never resizes it (`01` §7 req 1).
    fn state_len(&self) -> usize {
        0
    }

    /// Heap this resolved instance keeps alive beyond its own value and outside its `[S]` state
    /// region, in 64-bit words: every buffer the instance owns (resolved port-kind vectors,
    /// tables, gains, selectors, a message), counted by capacity and each rounded up to whole
    /// words. The instance's own value (`size_of_val`, what its `Box` holds) is not counted: it
    /// is a fixed size per class.
    ///
    /// The count does not depend on the target: an index (`usize`) element is one word on every
    /// pointer width, so a 32-bit target reports what a 64-bit host does and holds no more.
    ///
    /// A loader sums this over a model as it constructs the blocks and refuses a model past its
    /// budget ([`MAX_CONSTRUCTED_WORDS`]), so an implementation that owns a buffer sized
    /// by a parameter **must** count it: a block that holds more than it reports defeats the
    /// budget. `tests/constructed_words.rs` measures every registered class against this value
    /// under hostile parameter tables. The default is zero, for a block that owns no buffer.
    /// Never panics.
    fn constructed_words(&self) -> usize {
        0
    }

    /// Seed the `[S]` state `region` from resolved parameters (CDL has no `start` attribute; the
    /// initial state seeds from a parameter — §7.4, R-TRAIT-4 / `01` §7 req 2). `[A]` blocks: no-op.
    fn init_state(&self, _region: &mut [u64], _params: &ParamTable) {}

    /// Revision of this resolved instance's runtime-state contract.
    ///
    /// Stateless instances return zero. Stateful registry classes return a nonzero revision only
    /// when their word layout and validator are registered for continuation.
    fn state_contract_revision(&self) -> u32 {
        state_contract::revision(self.signature().class_path, self.kind())
    }

    /// Validate a post-tick state region against this resolved block's structural invariants.
    ///
    /// `state_t` and `prev_t` are finite absolute model times in seconds and have equal bits:
    /// `prev_t` is the engine's previous accepted time, which no block stores a copy of. The
    /// default implementation handles fixed schemas; parameter-dependent blocks override it.
    fn validate_state(&self, region: &[u64], state_t: Time, _prev_t: Time) -> Result<(), String> {
        state_contract::validate(self.signature().class_path, region, state_t)
    }

    /// Whether this resolved block can represent `t_now` in its current state words.
    ///
    /// Most blocks have no narrower domain than finite model time. Sample-index blocks and Stage override
    /// this to reject before a tick mutates state or stages store inputs.
    fn time_is_representable(&self, _t_now: Time, _region: &[u64]) -> bool {
        true
    }

    /// Whether every time in an increasing simulation horizon fits this block's time state.
    ///
    /// `region` is the block's fresh [`Block::init_state`] output. Sampled blocks derive their
    /// origin at `first` and reuse it when checking `last`; their index formula is monotonic between
    /// those endpoints. Stage gives a sufficient bound over the interval; a failed
    /// bound does not replace checking individual frame times.
    fn simulation_time_is_representable(&self, first: Time, last: Time, region: &[u64]) -> bool {
        self.time_is_representable(first, region) && self.time_is_representable(last, region)
    }

    /// `[A]` output: `y = f(p, t, u)`. Emit each output by port index via `emit` (R-TRAIT-1).
    /// `[S]` blocks leave this as the default no-op — their output is [`Block::emit_from_state`].
    fn step_algebraic(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        _emit: &mut dyn FnMut(usize, Value),
    ) {
    }

    /// `[S]` advance pass: carry the interval state in `region` across the step that ends at this
    /// frame, as the block's exact response over [`Ctx::step`] to the values it held since the
    /// previous frame. Runs once per frame, before any block emits.
    ///
    /// The evaluator skips it at the initial frame and at a step equal to zero (`-0.0` included):
    /// no interval ends there, so every word keeps its bits, and an implementation is never called
    /// with a zero step. It takes no inputs because this frame's are not yet computed.
    ///
    /// The evaluator does not inspect `region`, here or after any later pass, so a non-finite
    /// result refuses nothing by itself, checked execution included. An implementation should not
    /// report one here through the context's numeric probe either: it cannot know whether a reset
    /// at this frame will discard it. If it does, checked execution refuses the frame and the
    /// receipt names this pass. A non-finite advance is seen later: at emit, where the evaluator
    /// observes every `Real` output, if an output shows it, and otherwise only if the
    /// implementation observes the word it stores, normally in [`Block::commit_state`].
    ///
    /// The default is a no-op, for an `[A]` block and for an `[S]` block with no interval state. A
    /// block that delegates to another must forward it, as it does every state method.
    fn advance_state(&self, _ctx: &Ctx<'_>, _region: &mut [u64]) {}

    /// `[S]` output pass: emit outputs from **prior** state — `region` is read-only here — before
    /// any state update this tick (`01` §9 req 2, R-TRAIT-1). `[A]` blocks: default no-op.
    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        _region: &[u64],
        _emit: &mut dyn FnMut(usize, Value),
    ) {
    }

    /// `[S]` update pass: store what this frame's inputs and events change in the mutable `region`,
    /// exactly once per tick, after every block has emitted ([`Block::emit_from_state`]; `01` §9
    /// req 2, R-TRAIT-2). `[A]` blocks: default no-op.
    fn update_state(&self, _ctx: &Ctx<'_>, _inputs: &[Value], _region: &mut [u64]) {}

    /// `[S]` commit pass: store the held words, the value of each input this block integrates over
    /// the interval that starts at this frame. Runs once per frame, last: after every block has run
    /// [`Block::update_state`], so `region` holds this frame's update.
    ///
    /// `inputs` is what [`Block::update_state`] received at this frame, the values
    /// [`Block::settled_event_inputs`] appends included.
    ///
    /// **A non-finite word stored here is not refused automatically.** The evaluator does not
    /// inspect `region`. Checked execution refuses the frame only for a value the implementation
    /// itself observes through the context's numeric probe, as this crate's classes do for the live
    /// `Real` words they store; the refused frame then keeps none of its state. The probe is
    /// internal to this crate, so a block implemented elsewhere has no such check: a non-finite
    /// word it stores is kept, and the accepted frame's next advance starts from it.
    ///
    /// The default is a no-op, for an `[A]` block and for an `[S]` block that holds no input. A
    /// block that delegates to another must forward it, as it does every state method.
    fn commit_state(&self, _ctx: &Ctx<'_>, _inputs: &[Value], _region: &mut [u64]) {}
}

/// Output-column kind expected for a flattened `CDL.*.Sources.TimeTable` matrix.
///
/// Deliberately exhaustive (#367): table evaluation dispatches on the stored signal type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeTableValues {
    /// Output columns are numeric Real values.
    Real,
    /// Output columns must be integer-valued Reals, at most [`MAX_EXACT_INTEGER_AS_REAL`] in magnitude.
    Integer,
    /// Output columns must be `0`/`1` Boolean encodings.
    Boolean,
}

/// A class-level parameter validation rule published by the block registry.
///
/// Rules are static metadata for resolved block parameters: `oce-validate` uses them at load time,
/// and `oce-api` mirrors the single-parameter bounds into tune-at-rest metadata. They intentionally
/// describe only CDL semantics, not storage or host UI policy.
///
/// The check reads the literal default of a parameter that a model leaves out where a rule compares
/// two parameters ([`compared_defaults()`]).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamRule {
    /// The named parameter must appear in the resolved [`ParamTable`] with the declared semantic
    /// kind. `Real` accepts both [`Value::Real`] and [`Value::Integer`] because CDL widens Integer
    /// literals to Real parameters. Enumeration parameters retain their resolver-supported enum,
    /// integer-ordinal, and qualified-string representations.
    Required {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Semantic kind consumed by the block constructor.
        kind: ValueType,
    },
    /// The named parameter changes the block's resolved structure and cannot be edited at rest.
    ///
    /// Examples include vector widths such as `nin`, where changing the value changes the flattened
    /// port arity and therefore requires rebuilding the model rather than resuming an existing
    /// schedule.
    Structural {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
    },
    /// Flattened members of the named array parameter change the resolved block structure.
    ///
    /// Examples include selector arrays such as `extract[nout]` and masks such as `msk[nin]`,
    /// where editing one element changes the source-to-output feedthrough map. Flattened CXF names
    /// use `base_1`, `base_2`, ... and require a fresh model load when changed.
    StructuralArrayElements {
        /// Flattened array base name, for example `"extract"` matching `extract_1`, ...
        base: &'static str,
    },
    /// The named parameter, when present, must be a Boolean value.
    Boolean {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
    },
    /// The named parameter, when present, must be numeric and usable as a `Real`.
    Real {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
    },
    /// The named parameter, when present, must be numeric and finite as a `Real`.
    RealFinite {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
    },
    /// The named `Real` parameter must be strictly greater than `min`.
    RealGreaterThan {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Exclusive lower bound.
        min: f64,
    },
    /// The named `Real` parameter must be finite and strictly greater than `min`.
    RealFiniteGreaterThan {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Exclusive lower bound.
        min: f64,
    },
    /// The named `Integer` parameter must be greater than or equal to `min`.
    IntegerGreaterOrEqual {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Inclusive lower bound.
        min: i64,
    },
    /// The named `Integer` parameter must be less than or equal to `max`.
    IntegerLessOrEqualConstant {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Inclusive upper bound.
        max: i64,
    },
    /// Present members of a flattened integer array parameter must be integer values.
    ///
    /// The array may be sparse because some CDL array parameters, such as `k[nin]=fill(1,nin)`, have
    /// source defaults for every omitted element. When a member is supplied, this rule rejects a
    /// non-integer value instead of letting the constructor silently fall back to that default.
    IntegerArrayElements {
        /// Flattened array base name, for example `"k"` matching `k_1`, `k_2`, ...
        base: &'static str,
        /// Integer parameter carrying the resolved array length.
        len: &'static str,
    },
    /// Present members of a flattened integer array must be in an inclusive parameterized range.
    ///
    /// Sparse members may be allowed when a CDL source default supplies omitted values. When
    /// `default_to_index` is true, omitted member `base_i` validates as value `i`; this models
    /// defaults such as `extract[nout]=1:nout` and catches invalid defaulted selectors.
    IntegerArrayElementsInRange {
        /// Flattened array base name, for example `"extract"` matching `extract_1`, ...
        base: &'static str,
        /// Integer parameter carrying the resolved array length.
        len: &'static str,
        /// Default array length when `len` is omitted by source defaulting.
        len_default: i64,
        /// Inclusive lower bound.
        min: i64,
        /// Integer parameter carrying the inclusive upper bound.
        max: &'static str,
        /// Default upper bound when `max` is omitted by source defaulting.
        max_default: i64,
        /// Whether omitted `base_i` defaults to integer value `i`.
        default_to_index: bool,
    },
    /// Present members of a flattened real array parameter must be numeric values usable as `Real`.
    ///
    /// Like [`ParamRule::IntegerArrayElements`], sparse arrays are allowed when the source default
    /// supplies omitted elements. Supplied members accept CDL integer-to-real promotion.
    RealArrayElements {
        /// Flattened array base name, for example `"k"` matching `k_1`, `k_2`, ...
        base: &'static str,
        /// Integer parameter carrying the resolved array length.
        len: &'static str,
    },
    /// A flattened two-dimensional Real matrix parameter whose shape its cells set
    /// (`MatrixGain.K[:, :]`, with `nout = size(K, 1)` and `nin = size(K, 2)` protected upstream;
    /// issue #773): the bound cells must fill the rectangle their largest row and column span,
    /// each a numeric value, at most [`MAX_RESOLVED_PORT_WIDTH`] cells. A matrix with no bound
    /// cell is the class's default, `default_rows × default_cols`.
    ///
    /// Flattened CXF names use one-based row-major keys such as `K_1_1`, `K_1_2`, `K_2_1`, ...
    /// Supplied members accept CDL integer-to-real promotion.
    RealMatrixElements {
        /// Flattened matrix base name, for example `"K"` matching `K_1_1`, ...
        base: &'static str,
        /// The default matrix's row count, when no cell is bound.
        default_rows: i64,
        /// The default matrix's column count, when no cell is bound.
        default_cols: i64,
    },
    /// Flattened source `TimeTable` matrix elements must form a complete rectangular table.
    ///
    /// Flattened names use one-based row-major keys such as `table_1_1`, `table_1_2`, ...
    /// The first column is model time; remaining columns carry typed outputs. `period` is present
    /// only for periodic Integer/Logical sources; `extrapolation` is present only for the Real
    /// source so validation can reject a degenerate periodic range.
    TimeTableMatrix {
        /// Flattened matrix base name, normally `"table"`.
        base: &'static str,
        /// Required value kind for output columns.
        values: TimeTableValues,
        /// Time-scale parameter name.
        time_scale: &'static str,
        /// Optional period parameter name for periodic step tables.
        period: Option<&'static str>,
        /// Optional extrapolation parameter name for Real tables.
        extrapolation: Option<&'static str>,
    },
    /// Present members of a flattened TimeTable offset vector must be numeric and in shape.
    ///
    /// The valid vector length is inferred from the resolved table matrix column count as
    /// `size(table, 2)-1`. Missing members use the CDL source default `0`.
    TimeTableOffset {
        /// Flattened offset vector base name, normally `"offset"`.
        base: &'static str,
        /// Flattened table matrix base name that defines the output count.
        table: &'static str,
    },
    /// Present members of a flattened Boolean array parameter must be Boolean values.
    BooleanArrayElements {
        /// Flattened array base name, for example `"msk"` matching `msk_1`, `msk_2`, ...
        base: &'static str,
        /// Integer parameter carrying the resolved array length.
        len: &'static str,
    },
    /// The true count of a flattened Boolean array must equal another integer parameter.
    ///
    /// Missing members use the source default supplied in `default`, so sparse masks validate the
    /// same way source-expanded arrays do.
    BooleanArrayTrueCountEquals {
        /// Flattened array base name, for example `"msk"` matching `msk_1`, ...
        base: &'static str,
        /// Integer parameter carrying the resolved array length.
        len: &'static str,
        /// Integer parameter carrying the expected true count.
        count: &'static str,
        /// Source default for omitted Boolean array members.
        default: bool,
    },
    /// The named enum parameter must be one of the source-verified members.
    EnumMembers {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Allowed member names in source ordinal order.
        members: &'static [&'static str],
    },
    /// The named `Real` parameter must be greater than or equal to `min`.
    RealGreaterOrEqual {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Inclusive lower bound.
        min: f64,
    },
    /// The named `Real` parameter must be less than or equal to `max`.
    RealLessOrEqualConstant {
        /// Parameter name as it appears in CDL / the resolved model.
        name: &'static str,
        /// Inclusive upper bound.
        max: f64,
    },
    /// The named `Real` parameter must lie between two constants, each divided by an `Integer`
    /// parameter: `min / integer <= real <= max / integer`. The check divides, as the source does
    /// (`Stage.mo`), and does not multiply, because the two round differently.
    RealTimesIntegerInclusiveRange {
        /// Real-valued parameter name.
        real: &'static str,
        /// Integer-valued scale parameter name.
        integer: &'static str,
        /// What divided by `integer` is the inclusive lower bound of `real`.
        min: f64,
        /// What divided by `integer` is the inclusive upper bound of `real`.
        max: f64,
    },
    /// Two `Real` parameters must satisfy `dividend / divisor >= min` where the enumeration parameter
    /// `mode` has one of `members`, and nothing is asked in any other mode.
    ///
    /// The check divides in `f64` and compares the rounded quotient, as the source does. It
    /// does not multiply, because the two round differently. A model that leaves `mode` out is not
    /// judged, so the default of `mode` must be none of `members`.
    RealQuotientGreaterOrEqual {
        /// Parameter that is divided.
        dividend: &'static str,
        /// Parameter that it is divided by.
        divisor: &'static str,
        /// Inclusive lower bound of the quotient.
        min: f64,
        /// Enumeration parameter that says whether the block forms the quotient.
        mode: &'static str,
        /// Members of that enumeration in which it does.
        members: &'static [&'static str],
    },
    /// The product of two integer parameters must not exceed a constant upper bound.
    IntegerProductLessOrEqualConstant {
        /// Left-hand integer parameter name.
        left: &'static str,
        /// Right-hand integer parameter name.
        right: &'static str,
        /// Inclusive upper bound on `left * right`.
        max: i64,
    },
    /// The two named `Real` parameters must satisfy `lower <= upper`.
    RealLessOrEqual {
        /// Lower-bound parameter name.
        lower: &'static str,
        /// Upper-bound parameter name.
        upper: &'static str,
    },
    /// The two named `Real` parameters should satisfy `lower <= upper`; violations warn only.
    RealLessOrEqualWarning {
        /// Lower-bound parameter name.
        lower: &'static str,
        /// Upper-bound parameter name.
        upper: &'static str,
    },
    /// The left `Real` parameter should be at least `factor * right`; violations warn only.
    RealGreaterOrEqualScaledWarning {
        /// Left-hand parameter name.
        left: &'static str,
        /// Right-hand parameter name multiplied by `factor`.
        right: &'static str,
        /// Positive scale factor applied to `right`.
        factor: f64,
    },
    /// Equal `Real` parameter values are permitted but should produce a warning.
    RealEqualWarning {
        /// Left-hand parameter name.
        left: &'static str,
        /// Right-hand parameter name.
        right: &'static str,
    },
}

/// A `&'static` registry entry mapping a class path to its block constructor (R-IMPL-2).
///
/// ```compile_fail,E0639
/// use oce_blocks::RegistryEntry;
/// fn rebuild(row: RegistryEntry) { let _ = RegistryEntry { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::RegistryEntry;
/// fn inspect(row: RegistryEntry) { let RegistryEntry { .. } = row; }
/// ```
#[non_exhaustive]
pub struct RegistryEntry {
    /// Canonical (or accepted-alias) class path.
    pub class_path: &'static str,
    /// Constructor from a resolved parameter table, with no declared frame period.
    /// [`RegistryEntry::build`] runs it and then declares one, when there is one.
    pub make: fn(&ParamTable) -> Box<dyn Block>,
}

impl RegistryEntry {
    /// Class-level parameter rules for this registered block.
    #[must_use]
    pub fn param_rules(&self) -> &'static [ParamRule] {
        registry::param_rules(self.class_path)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod settled_tests;

#[cfg(all(test, feature = "std"))]
mod class_metadata_tests;

#[cfg(test)]
mod authority_claims_tests;

#[cfg(test)]
mod param_rules_tests;

#[cfg(test)]
mod math_exact_tests;
#[cfg(test)]
mod math_tests;
#[cfg(test)]
mod port_names_tests;

#[cfg(test)]
mod reals_arithmetic_tests;

#[cfg(test)]
mod reals_comparators_tests;

#[cfg(test)]
mod reals_transcendental_tests;

#[cfg(test)]
mod reals_matrix_tests;

#[cfg(test)]
mod reals_vector_reductions_tests;

#[cfg(test)]
mod routing_tests;

#[cfg(test)]
mod routing_boolean_tests;

#[cfg(test)]
mod routing_integer_tests;

#[cfg(test)]
mod logical_tests;

#[cfg(test)]
mod conversions_tests;

#[cfg(test)]
mod integers_tests;

#[cfg(test)]
mod logical_latch_clear_rise_tests;

#[cfg(test)]
mod logical_latch_tests;

#[cfg(test)]
mod logical_proof_tests;

#[cfg(test)]
mod logical_timing_tests;

#[cfg(test)]
mod logical_timing_contract_tests;

#[cfg(test)]
mod logical_variable_pulse_tests;

#[cfg(test)]
mod integers_edge_tests;

#[cfg(test)]
mod integers_stage_tests;

#[cfg(test)]
mod dwell_tests;

#[cfg(test)]
mod dwell_frame_clock_tests;

#[cfg(test)]
mod dwell_class_edge_tests;

#[cfg(test)]
mod integers_stage_settled_tests;

#[cfg(test)]
mod integers_stage_hold_tests;

#[cfg(test)]
mod integers_stage_clock_tests;

#[cfg(test)]
mod integers_stage_state_tests;

#[cfg(test)]
mod integers_stage_state_latch_tests;

#[cfg(test)]
mod integers_stage_state_closure_tests;

#[cfg(test)]
mod pid_anti_windup_tests;

#[cfg(test)]
mod pid_reset_tests;

#[cfg(test)]
mod pid_tests;

#[cfg(test)]
mod psychrometrics_tests;

#[cfg(test)]
mod pulse_lattice_tests;

#[cfg(test)]
mod pulse_lattice_rounding_tests;

#[cfg(test)]
mod held_input_oracle_tests;
#[cfg(test)]
mod held_input_reference_tests;
#[cfg(test)]
mod held_input_slew_overflow_tests;
#[cfg(test)]
mod held_input_slew_tests;
#[cfg(test)]
mod held_input_split_tests;
#[cfg(test)]
mod held_input_test_support;
#[cfg(test)]
mod held_input_tests;

#[cfg(test)]
mod reals_integrator_tests;

#[cfg(test)]
mod reals_filters_derivative_tests;

#[cfg(test)]
mod reals_filters_tests;

#[cfg(test)]
mod reals_moving_average_tests;

#[cfg(test)]
mod reals_ramp_tests;

#[cfg(test)]
mod reals_sources_tests;

#[cfg(test)]
mod source_pulse_tests;

#[cfg(test)]
mod source_timetable_tests;

#[cfg(test)]
mod discrete_tests;

#[cfg(test)]
mod utilities_tests;

#[cfg(test)]
mod sample_lattice_tests;
