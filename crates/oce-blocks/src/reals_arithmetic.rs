//! Scalar algebraic `CDL.Reals` blocks (`03` §4.1).
//!
//! Non-finite policy is intentionally local: `Min`/`Max` absorb a single NaN operand to match
//! `oce-expr`, arithmetic follows IEEE NaN/±Inf value behavior, and every Real output canonicalizes
//! NaN bits for cross-architecture determinism. Runtime non-finite *signal* diagnostics remain
//! deferred; non-finite *parameters* (`AddParameter.p`, `MultiplyByParameter.k`, `MultiSum.k_i`)
//! are refused engine-wide at load and at `set_param` (issue #362).

use crate::numeric::Expression;
use oce_model::{
    Value,
    determinism::{det_max, det_min},
};

use crate::math;
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, emit_real, read_bool, read_real};

#[cfg(test)]
#[path = "reals_arithmetic_line_tests.rs"]
mod line_tests;

/// `CDL.Reals.Sources.Constant` — the only truly stateless source: `y = k` (`03` §4.1).
#[derive(Clone, Copy, Debug)]
pub struct Constant {
    pub(crate) k: f64,
}

impl Block for Constant {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Sources.Constant",
            inputs: &[],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false // no inputs — pure source root
    }
    fn step_algebraic(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_real(0, self.k, emit);
    }
}

/// `CDL.Reals.Add` — `y = u1 + u2` (`03` §4.1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Add;

impl Block for Add {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Add",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0) + read_real(inputs, 1), emit);
    }
}

/// `CDL.Reals.Subtract` — `y = u1 − u2` (`03` §4.1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Subtract;

impl Block for Subtract {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Subtract",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0) - read_real(inputs, 1), emit);
    }
}

/// `CDL.Reals.Multiply` — `y = u1·u2` (`03` §4.1). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Multiply;

impl Block for Multiply {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Multiply",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0) * read_real(inputs, 1), emit);
    }
}

/// `CDL.Reals.Divide` — `y = u1/u2` (`03` §4.1). Stateless `[A]`, full feedthrough; divide-by-zero
/// follows IEEE-754 `f64` semantics and never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Divide;

impl Block for Divide {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Divide",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0) / read_real(inputs, 1), emit);
    }
}

/// `CDL.Reals.Sqrt` computes `y = sqrt(u)`.
///
/// The block is stateless `[A]`, fully feedthrough, and uses IEEE-754 `f64::sqrt`, which is
/// correctly rounded and bit-portable for the determinism matrix. Domain violations such as
/// `u < 0` produce NaN; the engine canonicalizes emitted NaN bits and never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sqrt;

impl Block for Sqrt {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Sqrt",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, math::sqrt(read_real(inputs, 0)), emit);
    }
}

/// `CDL.Reals.Average` computes `y = 0.5 * (u1 + u2)`.
///
/// The block is stateless `[A]`, fully feedthrough, has no parameters, and follows ordinary
/// IEEE-754 addition and multiplication semantics. Overflow, infinities, and NaN propagation are
/// not clamped; emitted NaN bits are canonicalized and the block never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Average;

impl Block for Average {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Average",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let sum = ctx
            .numeric
            .real(Expression::Sum, read_real(inputs, 0) + read_real(inputs, 1));
        emit_real(0, 0.5 * sum, emit);
    }
}

/// `CDL.Reals.Modulo` computes Modelica `mod(u1, u2)`.
///
/// The block is stateless `[A]`, fully feedthrough, and intentionally uses the floored Modelica
/// definition `u1 - floor(u1 / u2) * u2`, so the result sign follows the divisor rather than Rust's
/// truncated-remainder `%` behavior. A zero divisor degrades through IEEE NaN and never panics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modulo;

impl Block for Modulo {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Modulo",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let u1 = read_real(inputs, 0);
        let u2 = read_real(inputs, 1);
        let quotient = ctx.numeric.real(Expression::Quotient, u1 / u2);
        let product = ctx
            .numeric
            .real(Expression::Multiple, math::floor(quotient) * u2);
        emit_real(0, u1 - product, emit);
    }
}

/// `CDL.Reals.Round` rounds `u` to decimal digit count `n`.
///
/// The block is stateless `[A]`, fully feedthrough, and implements the Buildings formula:
/// `fac = 10^n`; positive `u` uses `floor(u * fac + 0.5) / fac`, and all other values use
/// `ceil(u * fac - 0.5) / fac`, so exact zero yields `-0.0` through `ceil(-0.5)`. The factor is
/// built with deterministic repeated `* 10.0` operations, then reciprocated for negative `n`; no
/// `powi`/`powf` is used. Non-finite values and overflow follow IEEE behavior, emitted NaN bits
/// are canonicalized, and the block never panics.
#[derive(Clone, Copy, Debug)]
pub struct Round {
    pub(crate) n: i64,
}

impl Block for Round {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Round",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let u = read_real(inputs, 0);
        let fac = decimal_factor(ctx, self.n);
        let scaled = ctx.numeric.real(Expression::ScaledInput, u * fac);
        let y = if u > 0.0 {
            math::floor(scaled + 0.5) / fac
        } else {
            math::ceil(scaled - 0.5) / fac
        };
        emit_real(0, y, emit);
    }
}

fn decimal_factor(ctx: &Ctx<'_>, n: i64) -> f64 {
    let mut factor = 1.0_f64;
    let mut remaining = n.unsigned_abs();
    while remaining > 0 && factor.is_finite() {
        factor *= 10.0;
        remaining -= 1;
    }
    let factor = ctx.numeric.real(Expression::DecimalFactor, factor);
    if n >= 0 { factor } else { 1.0 / factor }
}

/// `CDL.Reals.AddParameter` — `y = u + p`, offset `p` (`03` §4.1). Stateless `[A]`, full
/// feedthrough.
#[derive(Clone, Copy, Debug)]
pub struct AddParameter {
    pub(crate) p: f64,
}

impl Block for AddParameter {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.AddParameter",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0) + self.p, emit);
    }
}

/// `CDL.Reals.MultiplyByParameter` — `y = k·u`, gain `k` (`03` §4.1).
#[derive(Clone, Copy, Debug)]
pub struct MultiplyByParameter {
    pub(crate) k: f64,
}

impl Block for MultiplyByParameter {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.MultiplyByParameter",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, self.k * read_real(inputs, 0), emit);
    }
}

/// `CDL.Reals.Abs` — `y = |u|` (`03` §4.1). Stateless `[A]`, full feedthrough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Abs;

impl Block for Abs {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Abs",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, read_real(inputs, 0).abs(), emit);
    }
}

/// `CDL.Reals.Min` — `y = min(u1,u2)` (`03` §4.1). Stateless `[A]`, full feedthrough. NaN handling
/// follows the scalar expression evaluator: a single NaN operand is dropped.
#[derive(Clone, Copy, Debug, Default)]
pub struct Min;

impl Block for Min {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Min",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, det_min(read_real(inputs, 0), read_real(inputs, 1)), emit);
    }
}

/// `CDL.Reals.Max` — `y = max(u1,u2)` (`03` §4.1). Stateless `[A]`, full feedthrough. NaN handling
/// follows the scalar expression evaluator: a single NaN operand is dropped.
#[derive(Clone, Copy, Debug, Default)]
pub struct Max;

impl Block for Max {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Max",
            inputs: &[PortKind::Real, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, det_max(read_real(inputs, 0), read_real(inputs, 1)), emit);
    }
}

/// `CDL.Reals.Limiter` — clip `u` to `[u_min, u_max]` (an explicit block, not an attribute clamp;
/// `03` §4.1) via the upstream comparison chain (Buildings `Reals/Limiter.mo`, pin `a131864`):
/// `if u > uMax then uMax elseif u < uMin then uMin else u`.
///
/// The chain — not `f64::clamp`, not a min/max pair — reproduces upstream bit-for-bit:
/// a NaN `u` fails both comparisons and PASSES THROUGH to `y` (canonicalized on emit) instead
/// of being silently absorbed into a bound (fail-visible: a faulted sensor stays visible
/// downstream); a boundary-equal `u` returns `u`'s own bits, including its zero sign;
/// `+inf`/`-inf` clamp to `u_max`/`u_min`. Inverted `u_min > u_max` bounds are rejected by the
/// load-time range rule; for unvalidated embedders the chain degrades panic-free with the
/// `u > u_max` arm winning first. A NaN bound disables only that side's clamp (also rejected
/// at load).
#[derive(Clone, Copy, Debug)]
pub struct Limiter {
    pub(crate) u_min: f64,
    pub(crate) u_max: f64,
}

impl Block for Limiter {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Limiter",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let u = read_real(inputs, 0);
        // Upstream equation verbatim: `if u > uMax then uMax elseif u < uMin then uMin else u`.
        let y = if u > self.u_max {
            self.u_max
        } else if u < self.u_min {
            self.u_min
        } else {
            u
        };
        emit_real(0, y, emit);
    }
}

/// `CDL.Reals.Line` — line through `(x1,f1),(x2,f2)` evaluated at `u`, with the input limit gates
/// from Buildings `Line.mo` (`03` §4.1). `limitBelow` clamps `u` to be at least `x1`, `limitAbove`
/// clamps `u` to be at most `x2`, both enabled clamps to `[x1,x2]`, and both disabled extrapolates
/// freely. Stateless `[A]`, full feedthrough. A degenerate `x1 == x2` follows the same `f64` formula
/// and degrades to IEEE NaN/Inf rather than panicking. A NaN `u` follows the deterministic min/max
/// policy in whichever limit gates are enabled; an inverted `x1 > x2` domain follows the same IEEE
/// formula.
///
/// # The support-point warning
///
/// Upstream `Line.mo` (lines 35-39 of the pinned file) asserts at warning level, when either
/// limit is on, that `x2 > x1`. The block mirrors that assert: with `limitBelow` or `limitAbove`
/// true, every evaluation in which `x2 > x1` is false emits one
/// [`RuntimeWarningCode::LineSupportPointsNotIncreasing`](crate::RuntimeWarningCode) through
/// [`Ctx::warn`], with upstream's sentence less its `getInstanceName()` suffix; the host names the
/// instance from the block index, as for every warning. With both limits off it never warns.
/// The comparison is IEEE `>`, so equal support points warn (`-0.0` against `0.0` included), and
/// so does a NaN in either; infinities compare as ordered values. The warning changes no output
/// bit: the line is evaluated through the support points as given.
///
/// It fires on **every** evaluation while the condition holds, not once. The upstream assert is a
/// stateless equation gated only by the two `Evaluate=true` parameters, with no `pre`, `edge` or
/// warn-once state, so the engine follows it as it follows `CDL.Utilities.Assert`; Modelica's
/// advice to report a warning-level assert once is a tool's reporting choice, and the engine's
/// sink never deduplicates. A host that wants one report per episode deduplicates.
///
/// Under checked execution no NaN or infinite value reaches the block: a non-finite support point
/// is refused before the block runs (at the boundary inputs, or where an upstream block produced
/// it), so it raises no warning. A finite order that does not increase warns, and the block's
/// arithmetic is then checked as for any line: the first non-finite intermediate refuses the
/// frame, and the warnings the frame raised are discarded with it. Equal support points are
/// always refused, since a zero run makes the slope non-finite. A falling order is refused when
/// its run overflows (`x1 = f64::MAX`, `x2 = -f64::MAX`), when its slope overflows (`x1 = 5e-324`,
/// `x2 = 0.0` with `f2 - f1 = 10` gives `-inf`), or when a later product or sum overflows;
/// otherwise its frame is accepted and keeps the warning. Reference execution keeps the warning in
/// every case.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub(crate) limit_below: bool,
    pub(crate) limit_above: bool,
}

impl Line {
    /// Whether upstream's `x2 > x1` assert is active: either limit on.
    pub(crate) const fn checks_support_points(&self) -> bool {
        self.limit_below || self.limit_above
    }
}

impl Default for Line {
    fn default() -> Self {
        Self {
            limit_below: true,
            limit_above: true,
        }
    }
}

impl Block for Line {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Line",
            inputs: &[
                PortKind::Real,
                PortKind::Real,
                PortKind::Real,
                PortKind::Real,
                PortKind::Real,
            ],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let x1 = read_real(inputs, 0);
        let f1 = read_real(inputs, 1);
        let x2 = read_real(inputs, 2);
        let f2 = read_real(inputs, 3);
        let u = read_real(inputs, 4);
        // Upstream's condition verbatim: false for equal support points and for a NaN in either.
        let increasing = x2 > x1;
        if self.checks_support_points() && !increasing {
            ctx.warn(
                self.signature().class_path,
                crate::RuntimeWarningCode::LineSupportPointsNotIncreasing,
                crate::warning_budget::LINE_WARNING,
            );
        }
        let x_lim = match (self.limit_below, self.limit_above) {
            (true, true) => det_min(det_max(u, x1), x2),
            (true, false) => det_max(u, x1),
            (false, true) => det_min(u, x2),
            (false, false) => u,
        };
        let rise = ctx.numeric.real(Expression::Rise, f2 - f1);
        let run = ctx.numeric.real(Expression::Run, x2 - x1);
        let b = ctx.numeric.real(Expression::Slope, rise / run);
        // The canonical point-slope vs slope-intercept form is still a compatibility decision.
        let intercept_term = ctx.numeric.real(Expression::SlopeTimesX2, b * x2);
        let a = ctx.numeric.real(Expression::Intercept, f2 - intercept_term);
        let term = ctx
            .numeric
            .real(Expression::SlopeTimesLimitedInput, b * x_lim);
        emit_real(0, a + term, emit);
    }
}
/// `CDL.Reals.Switch` — `y = u1 if u2 else u3`, with the Boolean selector `u2` in the **middle**
/// (`03` §4.1). All three inputs feed through to `y`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Switch;

impl Block for Switch {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Switch",
            inputs: &[PortKind::Real, PortKind::Boolean, PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }
    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let y = if read_bool(inputs, 1) {
            read_real(inputs, 0)
        } else {
            read_real(inputs, 2)
        };
        emit_real(0, y, emit);
    }
}
