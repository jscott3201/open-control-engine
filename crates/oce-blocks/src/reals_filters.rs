//! The first-order continuous `CDL.Reals` blocks `Derivative` and `LimitSlewRate`.
//!
//! Both follow the convention of `docs/design/block-wise-hold.md` §1. An input is held between
//! frames at the value of the last accepted frame, and the state is carried over the interval by
//! the block's exact response to that held input (the kernels of `held_input`), `h` being the frame
//! driver's step ([`Ctx::step`]). The advance pass does it once per frame, before any block emits,
//! so a frame shows the state up to its own time. The commit pass stores the frame's inputs for
//! the interval that starts there.
//!
//! Both feed through: `Derivative` from all of `k`, `T` and `u`, `LimitSlewRate` from `u`.
//! `CDL.Reals.MovingAverage` lives in `reals_moving_average`, and `CDL.Reals.Ramp`, which shares
//! the slew kernel, in `reals_ramp`.
//!
//! A non-finite input signal propagates in reference execution and stays in the state (decision D7
//! of the note); every NaN stored is the canonical one. Checked execution refuses the frame that
//! supplies it. Non-finite *parameters* are refused at load and at `set_param` (issue #362).

use oce_model::{
    ParamTable, Value,
    determinism::{canonicalize_real, det_max},
};

use crate::held_input::{decay_step, slew_step};
use crate::numeric::{Expression, Probe, Site};
use crate::slew_rate_limits::SlewLimits;
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, emit_real, read_real};

const EPS: f64 = 1e-15;
/// The floor of a time constant, `100*eps`: `Derivative.mo`'s `T_nonZero`.
pub(crate) const MIN_PARAM: f64 = 100.0 * EPS;

/// The state of both classes: `Derivative`'s filter state `x`, `LimitSlewRate`'s output `y`.
pub(crate) const X_WORD: usize = 0;

fn positive(x: f64) -> f64 {
    // Deterministic positive-floor clamp. `Derivative` feeds this live INPUT data (its time
    // constant `T` is a RealInput), so a NaN operand must resolve identically on every target:
    // raw `f64::max` lowers to arch intrinsics whose signaling-NaN results differ (aarch64
    // `fmaxnm` returns the quieted NaN; x86_64 returns the non-NaN operand). `det_max` branches
    // on `is_nan` before any intrinsic and is bit-identical to raw max for every non-NaN input
    // here, because the floor is strictly positive so the signed-zero fixup can never engage.
    det_max(x, MIN_PARAM)
}

fn derivative_x_for_start(probe: Probe<'_>, u: f64, k: f64, t: f64, y_start: f64) -> f64 {
    if k.abs() < EPS {
        u
    } else {
        let product = probe.real(Expression::DerivativeSeedProduct, t * y_start);
        let offset = probe.real(Expression::DerivativeSeedOffset, product / k);
        probe.real(Expression::DerivativeSeed, u - offset)
    }
}

/// Input indices for [`Derivative`], in the upstream connector declaration order.
const DERIVATIVE_K_INPUT: usize = 0;
const DERIVATIVE_T_INPUT: usize = 1;
const DERIVATIVE_U_INPUT: usize = 2;

/// One-shot warn latch for a clamped [`Derivative`] time-constant input (`0` = not yet warned).
const DERIVATIVE_T_WARNED_WORD: usize = 1;
/// The held `u`: its value at the last accepted frame, which the filter follows until the next.
pub(crate) const DERIVATIVE_HELD_U_WORD: usize = 2;
/// The held `T_nonZero`: the floored `T` of the last accepted frame. Never NaN and never below
/// [`MIN_PARAM`] once a frame has been committed; the seed is `0.0`, which no advance reads.
pub(crate) const DERIVATIVE_HELD_T_WORD: usize = 3;
pub(crate) const DERIVATIVE_STATE_WORDS: usize = 4;

/// `CDL.Reals.Derivative` — first-order filtered derivative of a held input:
/// `y = (k/T_nonZero)*(u-x)`, `der(x) = (u-x)/T_nonZero`, `T_nonZero = max(T, 100*eps)`.
///
/// - **The state over an interval** is the exact response to the `u` and the `T_nonZero` of the
///   frame that starts it: `x` moves toward `u(k-1)` by the fraction `1 - exp(-h/T_nonZero(k-1))`
///   of the distance, and is `u(k-1)` itself, bit for bit, once that fraction rounds to 1.
/// - **The output** of frame `k` reads that state and the frame's own `k`, `T` and `u`, so a step
///   of `D` in `u` gives `(k/T)*D` at its frame and `exp(-h/T)` of it a time `h` later.
/// - Upstream (Buildings `Reals/Derivative.mo`, pin `a131864`) declares the gain `k` and the time
///   constant `T` as **`RealInput` connectors** in declaration order `k, T, u` (input indices
///   `0/1/2`), so both may vary at runtime (the `PIDWithAutotuning` wiring); `y_start` is the only
///   parameter.
/// - The state starts from the upstream initial equation
///   `x = if |k| < eps then u else u - T*y_start/k` (raw `T`, not `T_nonZero`), evaluated on the
///   first frame from its inputs. No interval ends there, and none at a repeated time, which
///   keeps `x` and replaces the held `u` and `T_nonZero`.
/// - `[S]`, feedthrough `y <- {k, T, u}`, not a loop cut.
///
/// Non-finite/out-of-range input policy (the engine has no input-connector range validation;
/// upstream annotates `T(min=100*eps)`, "T > 0 required", which a Modelica tool asserts on).
/// The equations run under plain IEEE-754 semantics; the ONLY sanitized value is the `T` floor:
///
/// - **T floor + warn:** `T_nonZero = det_max(T, 100*eps)` floors every `T` that is NaN or
///   below `100*eps = 1e-13` (e.g. zero — the upstream-documented "ideal derivative" wiring —
///   or any negative value; the NaN is dropped before any arch intrinsic, so the floor is
///   bit-identical on every target). The first floored tick warns **once per instance**
///   through `Ctx::warn` during `update_state`. `T = +inf` is never floored and never warns:
///   it scales that frame's `y` by `k/inf` (a signed zero for finite `k`) and freezes `x` over
///   the interval after it (`h/inf = 0`).
/// - **Taint vs. poison:** the state never reads `k` after the first frame, so a non-finite `k`
///   taints only that frame's `y` (NaN emits leave canonicalized). A non-finite `u` shows in its
///   own frame's `y`. After the first frame it enters `x` over the interval that follows, so a
///   repeated time that replaces it leaves `x` untouched. `x` is poisoned by that, or by a
///   first-frame seed `x = u - T*y_start/k` that goes non-finite, which a repeated time keeps. The
///   `|k| < eps` guard seeds `x = u` without reading `T`, so even a NaN `T` leaves the state
///   recoverable there. A NaN `x` stays NaN. An infinite `x` becomes the held `u` again after an
///   interval long enough for the decay to round to complete (`h/T_nonZero` above about 37.4),
///   and NaN after a shorter one. Poisoning itself carries no diagnostic; a warn accompanies it only
///   when the same tick's `T` independently crossed the floor. Checked execution refuses the
///   frame at the input instead.
///
/// State words: `x`, the warn latch, the held `u`, the held `T_nonZero`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Derivative {
    pub(crate) y_start: f64,
}

impl Derivative {
    /// The state this frame's equations read: the seed from the live inputs at the initial
    /// frame, the advanced value after it. The seed's arithmetic is observed by `probe`, which
    /// need not be the context's own: `commit_state` repeats what emission already observed.
    fn x_now(self, ctx: &Ctx<'_>, probe: Probe<'_>, inputs: &[Value], region: &[u64]) -> f64 {
        if ctx.is_initial() {
            derivative_x_for_start(
                probe,
                read_real(inputs, DERIVATIVE_U_INPUT),
                read_real(inputs, DERIVATIVE_K_INPUT),
                read_real(inputs, DERIVATIVE_T_INPUT),
                self.y_start,
            )
        } else {
            f64::from_bits(region[X_WORD])
        }
    }

    fn output(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> f64 {
        let k = ctx.real_input(inputs, DERIVATIVE_K_INPUT);
        let t_non_zero = positive(ctx.real_input(inputs, DERIVATIVE_T_INPUT));
        let u = ctx.real_input(inputs, DERIVATIVE_U_INPUT);
        // Mirrors the upstream association exactly: `y = (k/T_nonZero)*(u-x)`.
        let gain = ctx.numeric.real(Expression::DerivativeGain, k / t_non_zero);
        let x = self.x_now(ctx, ctx.numeric, inputs, region);
        gain * ctx.numeric.real(Expression::DerivativeDifference, u - x)
    }
}

impl Block for Derivative {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Derivative",
            inputs: &[PortKind::Real, PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx < 3 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        DERIVATIVE_STATE_WORDS
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[X_WORD] = 0.0f64.to_bits();
        region[DERIVATIVE_T_WARNED_WORD] = 0;
        region[DERIVATIVE_HELD_U_WORD] = 0.0f64.to_bits();
        region[DERIVATIVE_HELD_T_WORD] = 0.0f64.to_bits();
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        let x = f64::from_bits(region[X_WORD]);
        let held_u = f64::from_bits(region[DERIVATIVE_HELD_U_WORD]);
        let held_t = f64::from_bits(region[DERIVATIVE_HELD_T_WORD]);
        // The advance raises no fault: the emit and the commit observe its result.
        let next = decay_step(x, held_u, ctx.step() / held_t);
        region[X_WORD] = canonicalize_real(next).to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_real(0, self.output(ctx, inputs, region), emit);
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let t_raw = read_real(inputs, DERIVATIVE_T_INPUT);
        // Diagnostic parity with the upstream `T(min=100*eps)` annotation ("T > 0 required"):
        // the clamp silently turns a faulted T wire into a huge-but-finite gain, so the first
        // clamped tick warns (once per instance).
        if (t_raw.is_nan() || t_raw < MIN_PARAM) && region[DERIVATIVE_T_WARNED_WORD] == 0 {
            ctx.warn(
                "CDL.Reals.Derivative",
                crate::RuntimeWarningCode::DerivativeTimeConstantClamped,
                crate::warning_budget::DERIVATIVE_WARNING,
            );
            region[DERIVATIVE_T_WARNED_WORD] = 1;
        }
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let x = canonicalize_real(self.x_now(ctx, Probe::default(), inputs, region));
        region[X_WORD] = ctx.numeric.state_bits(X_WORD, x);
        let u = canonicalize_real(read_real(inputs, DERIVATIVE_U_INPUT));
        region[DERIVATIVE_HELD_U_WORD] = ctx.numeric.state_bits(DERIVATIVE_HELD_U_WORD, u);
        let t_non_zero = positive(read_real(inputs, DERIVATIVE_T_INPUT));
        region[DERIVATIVE_HELD_T_WORD] = ctx.numeric.state_bits(DERIVATIVE_HELD_T_WORD, t_non_zero);
    }
}

/// [`LimitSlewRate`]'s held `u`: its value at the last accepted frame, which the output moves
/// toward until the next.
pub(crate) const LIMIT_SLEW_RATE_HELD_U_WORD: usize = 1;
const LIMIT_SLEW_RATE_STATE_WORDS: usize = 2;
/// The default `Td` is this many times `raisingSlewRate` (`Td=raisingSlewRate*10` in the source).
pub(crate) const LIMIT_SLEW_RATE_TD_PER_RATE: f64 = 10.0;

/// `CDL.Reals.LimitSlewRate` — a first-order lag toward a held input, its rate limited:
/// `der(y) = clamp((u-y)/Td, fallingSlewRate, raisingSlewRate)` while `enable` is true, and
/// `y = u` otherwise (Buildings `Reals/LimitSlewRate.mo`, pin `a131864`).
///
/// - **The parameters** are the two rates in units of value per second and `Td` in seconds. The
///   source's limits on them are `slew_rate_limits`, shared with `Ramp`: a load and a parameter
///   change refuse a value outside them (issue #1338), and a value inside them is used as it is.
/// - **Over an interval** `y` takes the exact response to the `u` of the frame that starts it: at
///   the limiting rate while `u - y` is more than `Td` times that rate, then the exponential
///   approach to `u`, the change between the two at its own instant inside the interval. The
///   output of frame `k` is the response up to `t(k)`; the frame's own `u` acts from there on.
/// - **The first frame** emits its `u` (the initial equation `y = u`). So does every frame of a
///   disabled block. A frame at the previous frame's time keeps `y` and replaces the held `u`.
/// - `[S]`, feedthrough `y <- {u}` whatever `enable` is, not a loop cut.
/// - **NaN sticks** (decision D7 of the design note). In reference execution one NaN `u` makes `y`
///   NaN from the next frame to the end of the run, because the source has no reinitialisation;
///   only a restored snapshot or a new run clears it. A repeated time that replaces the NaN keeps
///   it out of `y`, except at the first frame: `y` is that NaN at once, and stays. An infinite `u`
///   moves `y` at the finite limiting rate, or is `y` at the first frame.
///   Checked execution refuses the frame that supplies either.
///
/// State words: `y`, the held `u`. A disabled block stores `u` in both and reads neither.
#[derive(Clone, Copy, Debug)]
pub struct LimitSlewRate {
    pub(crate) raising_slew_rate: f64,
    pub(crate) falling_slew_rate: f64,
    pub(crate) td: f64,
    pub(crate) enable: bool,
}

impl Default for LimitSlewRate {
    fn default() -> Self {
        let raising_slew_rate = 1.0;
        Self {
            raising_slew_rate,
            falling_slew_rate: -raising_slew_rate,
            td: raising_slew_rate * LIMIT_SLEW_RATE_TD_PER_RATE,
            enable: true,
        }
    }
}

impl Block for LimitSlewRate {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.LimitSlewRate",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, _out_idx: usize) -> bool {
        in_idx == 0
    }

    fn state_len(&self) -> usize {
        LIMIT_SLEW_RATE_STATE_WORDS
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[X_WORD] = 0.0f64.to_bits();
        region[LIMIT_SLEW_RATE_HELD_U_WORD] = 0.0f64.to_bits();
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        if !self.enable {
            // `y = u`: no state to carry.
            return;
        }
        let y = f64::from_bits(region[X_WORD]);
        let held_u = f64::from_bits(region[LIMIT_SLEW_RATE_HELD_U_WORD]);
        let SlewLimits {
            falling,
            rising,
            td,
        } = SlewLimits::of(self.raising_slew_rate, self.falling_slew_rate, self.td);
        // The advance raises no fault: the emit and the commit observe its result.
        let next = slew_step(y, held_u, td, ctx.step(), falling, rising);
        region[X_WORD] = canonicalize_real(next).to_bits();
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        let y = if ctx.is_initial() || !self.enable {
            ctx.real_input(inputs, 0)
        } else {
            f64::from_bits(region[X_WORD])
        };
        emit_real(0, y, emit);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let u = canonicalize_real(read_real(inputs, 0));
        if ctx.is_initial() || !self.enable {
            region[X_WORD] = u.to_bits();
        }
        region[LIMIT_SLEW_RATE_HELD_U_WORD] = u.to_bits();
        if self.enable {
            let y = f64::from_bits(region[X_WORD]);
            ctx.numeric.observe(Site::State(X_WORD), y);
            ctx.numeric
                .observe(Site::State(LIMIT_SLEW_RATE_HELD_U_WORD), u);
        }
    }
}
