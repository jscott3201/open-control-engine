//! Limited `CDL.Reals` PID controllers.
//!
//! The classes follow the convention of `docs/design/block-wise-hold.md` §1. The normalised error
//! is held between frames at its value of the last accepted frame, and the integrator and the
//! derivative filter are carried over the interval by the exact response of the limited
//! controller to that held error ([`pid_step`], `docs/design/pid-held-input-step.md`), `h` being
//! the frame driver's step ([`Ctx::step`]). The equations are those of Buildings `PID.mo`, with
//! `e = revAct * (u_s - u_m) / r`:
//!
//! `P = k * e`, `D = k * Nd * (e - xD)`, `w = P + D + xI`, `y = min(max(w, yMin), yMax)`
//!
//! `der(xD) = (e - xD) * Nd / Td`
//!
//! `der(xI) = k * e / Ti - (w - y) / (Ti * Ni)`
//!
//! What the passes of a frame do:
//!
//! - The advance moves both states over the interval that ends at the frame. The output may leave
//!   and reach a limit inside the interval, up to four times, each at its own instant. Skipped at
//!   the first frame and at a repeated time.
//! - The emit shows the states up to the frame's time beside the frame's own error.
//! - The update applies a reset of `PIDWithReset` (upstream
//!   `when trigger then reinit(I.y, y_reset - (P + D))`): at a frame `k > 0` where `trigger` is
//!   true and was false at frame `k - 1`, the integrator is `xI = y_reset - (P + D)`, from the
//!   frame's own error and the filter state as advanced to the frame. The frame emits through the
//!   normal path, `P + D + xI`, which can differ from the limited `y_reset` by an ulp. The integral
//!   of the interval that ends at the event is discarded, and the next interval starts from the
//!   reset value; the filter state is not touched.
//! - The commit stores the frame's error for the interval that starts there. No regime is stored:
//!   the step classifies the limiter afresh from the states and the held error.
//!
//! Frame 0 is initialisation: a trigger already true there does not reset, and becomes
//! `pre(trigger)` for frame 1. In the modes with an integrator `trigger` feeds through to `y`, and
//! feedback from `y` into `trigger` is an algebraic loop that a `CDL.Logical.Pre` on the trigger
//! path breaks. `trigger` is the only reset input, as in `PIDWithReset.mo`: `y_reset` is a
//! parameter that defaults to the resolved `xi_start`.
//!
//! Non-finite input *signals* propagate in reference execution; the class docs say into which
//! state, and what clears them. Checked execution refuses the frame that supplies one. Non-finite
//! *parameters* are refused engine-wide at load and at `set_param` (issue #362), so the gains,
//! time constants, limits and start values seen here are always finite.

use crate::numeric::{Expression, Site};
use alloc::string::String;
use oce_model::{ParamTable, SimpleController, Value, determinism::canonicalize_real};

use crate::held_input::{
    PidStates, PidStepParameters, derivative_term, pid_step, proportional_term,
};
use crate::settled::{fire, settled_input};
use crate::{Block, BlockKind, BlockSignature, Ctx, EventInputRole, PortKind, emit_real};

const CDL_EPS: f64 = 1e-15;
/// `PIDWithReset`'s `trigger` input index.
const TRIGGER_PORT: usize = 2;
/// `PIDWithReset`'s declared inputs `u_s`, `u_m`, `trigger`; hidden settled values follow them.
const PID_WITH_RESET_INPUTS: usize = 3;
/// The upstream `min=100*Constants.eps` parameter floor (Buildings `Constants.mo`: `eps=1E-15`),
/// shared with the registry's load-time PID range rules so validation and the runtime
/// defense-in-depth floor agree bit-exactly.
pub(crate) const MIN_PARAM: f64 = 100.0 * CDL_EPS;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ControllerConfig {
    pub(crate) controller_type: SimpleController,
    pub(crate) k: f64,
    pub(crate) ti: f64,
    pub(crate) td: f64,
    pub(crate) r: f64,
    pub(crate) y_max: f64,
    pub(crate) y_min: f64,
    pub(crate) ni: f64,
    pub(crate) nd: f64,
    pub(crate) xi_start: f64,
    pub(crate) yd_start: f64,
    pub(crate) y_reset: f64,
    pub(crate) reverse_acting: bool,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            controller_type: SimpleController::Pi,
            k: 1.0,
            ti: 0.5,
            td: 0.1,
            r: 1.0,
            y_max: 1.0,
            y_min: 0.0,
            ni: 0.9,
            nd: 10.0,
            xi_start: 0.0,
            yd_start: 0.0,
            y_reset: 0.0,
            reverse_acting: true,
        }
    }
}

impl ControllerConfig {
    fn with_i(self) -> bool {
        matches!(
            self.controller_type,
            SimpleController::Pi | SimpleController::Pid
        )
    }

    fn with_d(self) -> bool {
        matches!(
            self.controller_type,
            SimpleController::Pd | SimpleController::Pid
        )
    }

    fn guarded_positive(x: f64) -> f64 {
        // Defense-in-depth positive-floor clamp for the effective controller parameters. Unlike
        // `Derivative`'s `positive()` (reals_filters.rs), the operand here is a resolved
        // build-time PARAMETER, never live Real input data: load-time rules floor k/Ti/Td/r/Ni/Nd
        // at this same `MIN_PARAM`, and a value that bypasses validation (direct in-crate
        // construction, unvalidated embedding) is a parsed constant — at worst a quiet NaN,
        // never a computed signaling NaN — so raw `f64::max` cannot hit the sNaN arch-intrinsic
        // divergence and is bit-identical to `det_max` here. The strictly positive floor keeps
        // the signed-zero fixup irrelevant.
        x.max(MIN_PARAM)
    }

    fn k_eff(self) -> f64 {
        Self::guarded_positive(self.k)
    }

    fn ti_eff(self) -> f64 {
        Self::guarded_positive(self.ti)
    }

    fn td_eff(self) -> f64 {
        Self::guarded_positive(self.td)
    }

    fn r_eff(self) -> f64 {
        Self::guarded_positive(self.r)
    }

    fn ni_eff(self) -> f64 {
        Self::guarded_positive(self.ni)
    }

    fn nd_eff(self) -> f64 {
        Self::guarded_positive(self.nd)
    }

    fn error(self, ctx: &Ctx<'_>, inputs: &[Value]) -> f64 {
        let rev_act = if self.reverse_acting { 1.0 } else { -1.0 };
        let difference = ctx.numeric.real(
            Expression::SetpointMinusMeasurement,
            ctx.real_input(inputs, 0) - ctx.real_input(inputs, 1),
        );
        ctx.numeric.real(
            Expression::NormalizedError,
            rev_act * difference / self.r_eff(),
        )
    }

    fn limit(self, y_u: f64) -> f64 {
        // Upstream PID instantiates `CDL.Reals.Limiter lim(final uMax=yMax, final uMin=yMin)`
        // for the output clamp; mirror its comparison chain exactly (see
        // `Limiter::step_algebraic`): a NaN control signal passes through fail-visible instead
        // of being silently absorbed into `y_min`.
        if y_u > self.y_max {
            self.y_max
        } else if y_u < self.y_min {
            self.y_min
        } else {
            y_u
        }
    }

    fn derivative_gain(self) -> f64 {
        self.k_eff() * self.td_eff()
    }

    fn derivative_time(self) -> f64 {
        self.td_eff() / self.nd_eff()
    }

    fn step_parameters(self) -> PidStepParameters {
        PidStepParameters {
            with_i: self.with_i(),
            with_d: self.with_d(),
            k: self.k_eff(),
            ti: self.ti_eff(),
            td: self.td_eff(),
            ni: self.ni_eff(),
            nd: self.nd_eff(),
            y_min: self.y_min,
            y_max: self.y_max,
        }
    }
}

/// Where a mode keeps its state words, in this order: the integrator, the derivative filter, the
/// error held since the last accepted frame, the previous `trigger`. P mode has none.
#[derive(Clone, Copy, Debug)]
struct StateLayout {
    i: Option<usize>,
    d: Option<usize>,
    held_e: Option<usize>,
    prev_trigger: Option<usize>,
    len: usize,
}

fn layout(config: ControllerConfig, with_reset: bool) -> StateLayout {
    let mut next = 0usize;
    let mut word = |present: bool| {
        present.then(|| {
            let slot = next;
            next += 1;
            slot
        })
    };
    let i = word(config.with_i());
    let d = word(config.with_d());
    let held_e = word(config.with_i() || config.with_d());
    let prev_trigger = word(with_reset && config.with_i());
    StateLayout {
        i,
        d,
        held_e,
        prev_trigger,
        len: next,
    }
}

fn kind_for(config: ControllerConfig, with_reset: bool) -> BlockKind {
    if layout(config, with_reset).len == 0 {
        BlockKind::Algebraic
    } else {
        BlockKind::Stateful
    }
}

pub(crate) fn observe_history(
    params: &ParamTable,
    words: &[u64],
    probe: crate::numeric::Probe<'_>,
) {
    let controller_type =
        crate::registry::controller_type_param(params, "controllerType", SimpleController::Pi);
    // Reset adds a Boolean after the numeric fields, without moving any of them.
    let state = layout(
        ControllerConfig {
            controller_type,
            ..Default::default()
        },
        false,
    );
    let real = |i: usize| {
        probe.observe(crate::numeric::Site::State(i), f64::from_bits(words[i]));
    };
    // The initial frame reseeds the filter state from the inputs and stores its own error; a
    // seeded region holds `0.0` in both words.
    for word in [state.i, state.d, state.held_e].into_iter().flatten() {
        real(word);
    }
}

/// Whether this frame is a reset event of `PIDWithReset`: the layout has a trigger word (a mode
/// with an integrator) and `trigger` fires by the settled-value rule (issue #800): at a later
/// frame, `trigger` rose from its stored `w` or rises to its settled value; at the initial frame
/// (initialisation leaves the upstream `when` inactive) it fires on `i -> w -> s`.
fn reset_event(ctx: &Ctx<'_>, inputs: &[Value], region: &[u64], state: StateLayout) -> bool {
    state.prev_trigger.is_some_and(|prev_trigger| {
        let trigger = settled_input(inputs, TRIGGER_PORT, PID_WITH_RESET_INPUTS, 0);
        fire(ctx.is_initial(), region[prev_trigger] != 0, trigger).any()
    })
}

fn derivative_x_for_start(ctx: &Ctx<'_>, e: f64, config: ControllerConfig) -> f64 {
    let gain = ctx
        .numeric
        .real(Expression::DerivativeGain, config.derivative_gain());
    if gain.abs() < CDL_EPS {
        e
    } else {
        let time = ctx
            .numeric
            .real(Expression::DerivativeTime, config.derivative_time());
        let product = ctx
            .numeric
            .real(Expression::DerivativeSeedProduct, time * config.yd_start);
        let offset = ctx
            .numeric
            .real(Expression::DerivativeSeedOffset, product / gain);
        ctx.numeric.real(Expression::DerivativeSeed, e - offset)
    }
}

/// `P + D` of a frame with the error `e`. `region` holds the filter state as advanced to the
/// frame; it is `None` in P mode, which has no state. The two terms are formed as the step forms
/// them, so the regime the next step starts from is the one the output shows.
fn proportional_plus_derivative(
    ctx: &Ctx<'_>,
    e: f64,
    config: ControllerConfig,
    region: Option<&[u64]>,
    state: StateLayout,
) -> f64 {
    let y_p = ctx.numeric.real(
        Expression::ProportionalTerm,
        proportional_term(config.k_eff(), e),
    );
    let y_d = match (state.d, region) {
        (Some(_), Some(_)) if ctx.is_initial() => config.yd_start,
        (Some(d), Some(region)) => {
            let x_d = f64::from_bits(region[d]);
            ctx.numeric.real(
                Expression::DerivativeTerm,
                derivative_term(config.k_eff(), config.nd_eff(), e, x_d),
            )
        }
        _ => 0.0,
    };
    ctx.numeric
        .real(Expression::ProportionalPlusDerivative, y_p + y_d)
}

/// The integrator a reset gives the frame: `y_reset - (P + D)`, so that the output is `y_reset`
/// within the limits (`addPID` in `PIDWithReset.mo`).
fn reset_integral(ctx: &Ctx<'_>, config: ControllerConfig, y_pd: f64) -> f64 {
    canonicalize_real(
        ctx.numeric
            .real(Expression::ResetIntegralTerm, config.y_reset - y_pd),
    )
}

fn init_pid(config: ControllerConfig, with_reset: bool, region: &mut [u64]) {
    let state = layout(config, with_reset);
    if let Some(i) = state.i {
        region[i] = config.xi_start.to_bits();
    }
    for word in [state.d, state.held_e].into_iter().flatten() {
        region[word] = 0.0f64.to_bits();
    }
    if let Some(prev_trigger) = state.prev_trigger {
        region[prev_trigger] = 0;
    }
}

fn advance_pid(ctx: &Ctx<'_>, config: ControllerConfig, with_reset: bool, region: &mut [u64]) {
    let state = layout(config, with_reset);
    let word = |slot: Option<usize>| slot.map_or(0.0, |word| f64::from_bits(region[word]));
    // The advance raises no fault: a reset at this frame may discard the integral, and otherwise
    // the emit and the commit observe the result.
    let next = pid_step(
        &config.step_parameters(),
        word(state.held_e),
        PidStates {
            x_i: word(state.i),
            x_d: word(state.d),
        },
        ctx.step(),
    );
    if let Some(i) = state.i {
        region[i] = canonicalize_real(next.x_i).to_bits();
    }
    if let Some(d) = state.d {
        region[d] = canonicalize_real(next.x_d).to_bits();
    }
}

fn emit_pid(
    ctx: &Ctx<'_>,
    inputs: &[Value],
    config: ControllerConfig,
    region: Option<&[u64]>,
    state: StateLayout,
    emit: &mut dyn FnMut(usize, Value),
) {
    let e = config.error(ctx, inputs);
    let y_pd = proportional_plus_derivative(ctx, e, config, region, state);
    let y_i = match (state.i, region) {
        (Some(_), Some(region)) if reset_event(ctx, inputs, region, state) => {
            reset_integral(ctx, config, y_pd)
        }
        (Some(i), Some(region)) => f64::from_bits(region[i]),
        _ => 0.0,
    };
    let y_u = ctx.numeric.real(Expression::UnlimitedOutput, y_pd + y_i);
    emit_real(0, config.limit(y_u), emit);
}

fn commit_pid(
    ctx: &Ctx<'_>,
    inputs: &[Value],
    config: ControllerConfig,
    with_reset: bool,
    region: &mut [u64],
) {
    let state = layout(config, with_reset);
    let e = canonicalize_real(config.error(&ctx.already_emitted(), inputs));
    if let Some(i) = state.i {
        ctx.numeric
            .observe(Site::State(i), f64::from_bits(region[i]));
    }
    if let Some(d) = state.d {
        let x_d = if ctx.is_initial() {
            canonicalize_real(derivative_x_for_start(ctx, e, config))
        } else {
            f64::from_bits(region[d])
        };
        region[d] = ctx.numeric.state_bits(d, x_d);
    }
    if let Some(held_e) = state.held_e {
        region[held_e] = ctx.numeric.state_bits(held_e, e);
    }
}

/// `CDL.Reals.PID` — limited P, PI, PD or PID controller with back-calculation anti-windup, its
/// error held between frames.
///
/// - **Over an interval** the integrator and the filter state take the exact response to the error
///   of the frame that starts it. At a limit the integrator relaxes toward the value that keeps the
///   unlimited output `k*Ni*e` beyond the limit, with the time constant `Ti*Ni`, however long the
///   interval is. The output of frame `k` is the response up to `t(k)`, with the frame's own error
///   in `P` and `D`; that error acts on the states from there on.
/// - **The first frame** emits `k*e + yd_start + xi_start` within the limits, and seeds the filter
///   state from its own error so that the derivative term is `yd_start`. A frame at the previous
///   frame's time keeps both states bit for bit and replaces the held error.
/// - The mode decides the kind and the state: P mode has no state; PI, PD and PID keep the states of
///   their active terms and the held error. Feedthrough is always `y <- {u_s, u_m}`; the class is
///   never a loop cut.
/// - **Non-finite signals in reference execution.** A NaN or infinite error held over an interval
///   makes the integrator NaN, and the filter state the sum of the two (a NaN, or an infinity).
///   So does a finite error whose `k*e` or `k*Nd*(e - xD)` is beyond the double range, for the
///   integrator only; the frame that supplies it usually still emits a limit. The class has no
///   reinitialisation: only a restored snapshot or a new run clears a NaN state. A repeated time
///   that replaces such an error before an interval has passed keeps it out of both states, except
///   that the first frame seeds the filter state from its own error at once. Checked execution
///   refuses the frame that supplies the error.
///
/// State words, those of the mode only: the integrator, the filter state, the held error.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pid {
    pub(crate) config: ControllerConfig,
}

impl Block for Pid {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.PID",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        kind_for(self.config, false)
    }

    fn feeds_through(&self, in_idx: usize, _out_idx: usize) -> bool {
        in_idx < 2
    }

    fn state_len(&self) -> usize {
        layout(self.config, false).len
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        init_pid(self.config, false, region);
    }

    fn validate_state(&self, region: &[u64], _state_t: f64, _prev_t: f64) -> Result<(), String> {
        let state = layout(self.config, false);
        crate::state_contract::validate_pid(region, state.len, None)
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let state = layout(self.config, false);
        emit_pid(ctx, inputs, self.config, None, state, emit);
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        advance_pid(ctx, self.config, false, region);
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let state = layout(self.config, false);
        emit_pid(ctx, inputs, self.config, Some(region), state, emit);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        commit_pid(ctx, inputs, self.config, false, region);
    }
}

/// `CDL.Reals.PIDWithReset` — the controller of [`Pid`] with an integrator reset on `trigger`
/// events.
///
/// - **At a reset** (after frame 0) the frame emits `y_reset` within the limits: the integrator is
///   `y_reset - (P + D)` from that frame's own error and the filter state as advanced to it. The
///   integral of the interval that ends there is discarded, the next interval starts from the
///   reset value, and the filter state goes on. `y_reset` is a build-time parameter that defaults to
///   the resolved `xi_start`, as in `PIDWithReset.mo`.
/// - **`trigger`** takes the settled-value rule (issue #800, `docs/design/pulse-event-inputs.md`):
///   fed by a pulse true on consecutive frames (`Change` of an enable that falls and rises on
///   consecutive frames) it resets at each, as OpenModelica does; at the initial frame it resets on
///   `i -> w -> s` (a sample instant at the start, a negated initialisation pulse; never a level).
///   A tainted `u_s` or `u_m` keeps the rising edge.
/// - **Feedthrough** `y <- {u_s, u_m}`, and `trigger` in the modes with an integrator. In P and PD
///   mode a reset does nothing, no trigger state is kept, and `trigger` does not feed through (the
///   block still reads it when it fires, so feedback into it from `y` is a block-granularity loop).
/// - **A reset clears a NaN integrator, not a NaN filter state.** Upstream reinitialises only the
///   integrator. After a NaN or infinite error in PID mode the filter state is not finite either:
///   the reset frame then emits a NaN, and only a restored snapshot or a new run clears it. In PI
///   mode, and after a finite error whose terms are beyond the double range, a reset at a frame with
///   ordinary terms clears the integrator. Every other rule of [`Pid`] holds.
/// - With the integral held (`Ti = 1e20` s) OpenModelica 1.25.1 agrees at every frame of a PI, with
///   the trigger true from frame 0 and with it rising at frame 1 (`oce-conformance`'s
///   `open_modelica_event_triggers.rs`, issue #670).
///
/// State words, those of the mode only: the integrator, the filter state, the held error, the
/// previous `trigger`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PidWithReset {
    pub(crate) config: ControllerConfig,
}

impl Block for PidWithReset {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.PIDWithReset",
            inputs: &[PortKind::Real, PortKind::Real, PortKind::Boolean],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        kind_for(self.config, true)
    }

    fn feeds_through(&self, in_idx: usize, _out_idx: usize) -> bool {
        in_idx < 2 || (in_idx == TRIGGER_PORT && self.config.with_i())
    }

    fn event_input_role(&self, in_idx: usize) -> Option<EventInputRole> {
        (in_idx == TRIGGER_PORT && self.config.with_i()).then_some(EventInputRole::Condition)
    }

    fn settled_event_inputs(&self) -> &[usize] {
        if self.config.with_i() {
            &[TRIGGER_PORT]
        } else {
            &[]
        }
    }

    fn state_len(&self) -> usize {
        layout(self.config, true).len
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        init_pid(self.config, true, region);
    }

    fn validate_state(&self, region: &[u64], _state_t: f64, _prev_t: f64) -> Result<(), String> {
        let state = layout(self.config, true);
        crate::state_contract::validate_pid(region, state.len, state.prev_trigger)
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let state = layout(self.config, true);
        emit_pid(ctx, inputs, self.config, None, state, emit);
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        advance_pid(ctx, self.config, true, region);
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let state = layout(self.config, true);
        emit_pid(ctx, inputs, self.config, Some(region), state, emit);
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let state = layout(self.config, true);
        if let Some(i) = state.i
            && reset_event(ctx, inputs, region, state)
        {
            // Emission observed these terms: the frame's own error, the advanced filter state.
            let ctx = &ctx.already_emitted();
            let e = self.config.error(ctx, inputs);
            let y_pd = proportional_plus_derivative(ctx, e, self.config, Some(region), state);
            region[i] = reset_integral(ctx, self.config, y_pd).to_bits();
        }
        if let Some(prev_trigger) = state.prev_trigger {
            let trigger = settled_input(inputs, TRIGGER_PORT, PID_WITH_RESET_INPUTS, 0);
            region[prev_trigger] = u64::from(trigger.w);
        }
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        commit_pid(ctx, inputs, self.config, true, region);
    }
}
