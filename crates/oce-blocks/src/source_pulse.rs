//! Typed `CDL.*.Sources.Pulse` blocks.
//!
//! The three pulse sources are source roots: they have no input connectors and derive output only
//! from model time plus resolved parameters. `Reals` and `Integers` are CDL composites over the
//! logical pulse and the corresponding Boolean conversion block, so this module keeps one shared
//! timing predicate and typed output wrappers.

use crate::numeric::Expression;
use oce_model::Value;

use crate::math;
use crate::pulse_lattice::pulse_high_with_probe;
use crate::{Block, BlockKind, BlockSignature, Ctx, ParamRule, PortKind, emit_real};

/// Minimum valid `period` and `width` bound for source pulses, from `CDL.Constants.small`.
pub(crate) const MIN_SOURCE_PULSE_BOUND: f64 = 1e-37;

/// Parameter validation rules shared by Logical/Reals/Integers `Sources.Pulse`.
pub(crate) const SOURCE_PULSE_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "period",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealGreaterOrEqual {
        name: "period",
        min: MIN_SOURCE_PULSE_BOUND,
    },
    ParamRule::RealGreaterOrEqual {
        name: "width",
        min: MIN_SOURCE_PULSE_BOUND,
    },
    ParamRule::RealLessOrEqualConstant {
        name: "width",
        max: 1.0,
    },
];

/// `CDL.Logical.Sources.Pulse` - periodic Boolean pulse source.
///
/// `period` is measured in seconds and must be at least `CDL.Constants.small` in validated models.
/// `width` is the fraction of the period for which the output is true, in `(0, 1]`. `shift` is the
/// model-time phase anchor in seconds. Direct construction with invalid `period` or `width`
/// degrades to finite effective values so ticking is total and panic-free.
///
/// **Timing.** The output is true on `[a + k * period, a + (k + width) * period)` for every
/// integer `k`, where `a = round(mod(shift, period), 6)`: the first instant `Pulse.mo` computes,
/// `round(integer(time/period)*period + mod(shift, period), n=6)`, for a run that starts in
/// `[0, period)`, after which its `sample(t0, period)` instants are `t0 + k * period`, not rounded
/// one by one. A frame decides which cell it is in within the pulse lattice's tolerance
/// (`crate::pulse_lattice`, issue #910): at most `1e-9 * period` plus four units in the last
/// place of the larger of `|t|` and `|a|`, and never more than a quarter of the narrower of the
/// true and false stretches. So at a frame period that is not a power of two (0.1 s, 0.3 s,
/// 1/3 s) the frame that opens or closes a pulse does so at the frame it names, at any
/// magnitude of time on a host clock that supplies each instant to within a unit in the last
/// place (`docs/host-responsibilities.md`), and a frame up to that tolerance before an edge
/// counts as on it. A `width` of 1 is always true, and a time that is not finite is false.
#[derive(Clone, Copy, Debug)]
pub struct LogicalPulse {
    /// Fraction of each period for which the pulse is true.
    pub(crate) width: f64,
    /// Pulse period in seconds.
    pub(crate) period: f64,
    /// Phase anchor in seconds.
    pub(crate) shift: f64,
}

impl Default for LogicalPulse {
    fn default() -> Self {
        Self {
            width: 0.5,
            period: 1.0,
            shift: 0.0,
        }
    }
}

impl LogicalPulse {
    fn high_at(self, ctx: &Ctx<'_>) -> bool {
        source_pulse_high_at(ctx, self.width, self.period, self.shift)
    }
}

impl Block for LogicalPulse {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Sources.Pulse",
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

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(0, Value::Boolean(self.high_at(ctx)));
    }
}

/// `CDL.Reals.Sources.Pulse` - typed Real pulse source.
///
/// This is equivalent to `Logical.Sources.Pulse` followed by `BooleanToReal` with
/// `realTrue = offset + amplitude` and `realFalse = offset`. Non-finite Real parameters follow the
/// normal Real-output canonicalization path. The block has no inputs, no state, and never panics.
#[derive(Clone, Copy, Debug)]
pub struct RealPulse {
    /// Value added to `offset` while the logical pulse is true.
    pub(crate) amplitude: f64,
    /// Fraction of each period for which the pulse is true.
    pub(crate) width: f64,
    /// Pulse period in seconds.
    pub(crate) period: f64,
    /// Phase anchor in seconds.
    pub(crate) shift: f64,
    /// Output while the logical pulse is false.
    pub(crate) offset: f64,
}

impl Default for RealPulse {
    fn default() -> Self {
        Self {
            amplitude: 1.0,
            width: 0.5,
            period: 1.0,
            shift: 0.0,
            offset: 0.0,
        }
    }
}

impl RealPulse {
    fn output(self, ctx: &Ctx<'_>) -> f64 {
        if source_pulse_high_at(ctx, self.width, self.period, self.shift) {
            self.offset + self.amplitude
        } else {
            self.offset
        }
    }
}

impl Block for RealPulse {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Sources.Pulse",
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
        false
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit_real(0, self.output(ctx), emit);
    }
}

/// `CDL.Integers.Sources.Pulse` - typed Integer pulse source.
///
/// This is equivalent to `Logical.Sources.Pulse` followed by `BooleanToInteger` with
/// `integerTrue = offset + amplitude` and `integerFalse = offset`. The sum uses the crate's
/// deterministic two's-complement wrapping convention for Integer arithmetic. The block has no
/// inputs, no state, and never panics.
#[derive(Clone, Copy, Debug)]
pub struct IntegerPulse {
    /// Value added to `offset` while the logical pulse is true.
    pub(crate) amplitude: i64,
    /// Fraction of each period for which the pulse is true.
    pub(crate) width: f64,
    /// Pulse period in seconds.
    pub(crate) period: f64,
    /// Phase anchor in seconds.
    pub(crate) shift: f64,
    /// Output while the logical pulse is false.
    pub(crate) offset: i64,
}

impl Default for IntegerPulse {
    fn default() -> Self {
        Self {
            amplitude: 1,
            width: 0.5,
            period: 1.0,
            shift: 0.0,
            offset: 0,
        }
    }
}

impl IntegerPulse {
    fn output(self, ctx: &Ctx<'_>) -> i64 {
        if source_pulse_high_at(ctx, self.width, self.period, self.shift) {
            self.offset.wrapping_add(self.amplitude)
        } else {
            self.offset
        }
    }
}

impl Block for IntegerPulse {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Integers.Sources.Pulse",
            inputs: &[],
            outputs: &[PortKind::Integer],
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

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(0, Value::Integer(self.output(ctx)));
    }
}

/// The one timing predicate of the three typed pulses: whether the pulse is true at `t`.
///
/// Degrades invalid direct-construction parameters (a `period` that is not finite or below
/// `CDL.Constants.small` is 1 s, a `width` that is not finite is 0.5 and others clamp into
/// `[CDL.Constants.small, 1]`, a `shift` that is not finite is 0), answers true for `width = 1`
/// and false for a `t` that is not finite, and otherwise asks the lattice anchored at the folded
/// phase rounded to six decimals. An anchor that is not finite reads false. There are two ways to
/// one: a fold that overflows (a `shift` beyond about `period * 1.8e308`), and a folded phase above
/// about 1.8e302 s, whose rounding to six decimals overflows at `phase * 1e6` (a `period` of
/// 1e305 s with a `shift` of 5e304 s).
fn source_pulse_high_at(ctx: &Ctx<'_>, width: f64, period: f64, shift: f64) -> bool {
    let t = ctx.t();
    if !t.is_finite() {
        return false;
    }
    let period = valid_pulse_period(period);
    let width = valid_pulse_width(width);
    if width >= 1.0 {
        return true;
    }
    let phase = modelica_mod(ctx, finite_shift(shift), period);
    let anchor = buildings_round_six(ctx, phase);
    pulse_high_with_probe(t, anchor, period, width, ctx.numeric)
}

fn valid_pulse_period(period: f64) -> f64 {
    if period.is_finite() && period >= MIN_SOURCE_PULSE_BOUND {
        period
    } else {
        1.0
    }
}

fn valid_pulse_width(width: f64) -> f64 {
    if !width.is_finite() {
        return 0.5;
    }
    width.clamp(MIN_SOURCE_PULSE_BOUND, 1.0)
}

fn finite_shift(shift: f64) -> f64 {
    if shift.is_finite() { shift } else { 0.0 }
}

fn modelica_mod(ctx: &Ctx<'_>, x: f64, y: f64) -> f64 {
    let quotient = ctx.numeric.real(Expression::ShiftInPeriods, x / y);
    let multiple = ctx
        .numeric
        .real(Expression::WholePeriods, math::floor(quotient) * y);
    ctx.numeric.real(Expression::FoldedPhase, x - multiple)
}

fn buildings_round_six(ctx: &Ctx<'_>, x: f64) -> f64 {
    const FACTOR: f64 = 1_000_000.0;
    let scaled = ctx.numeric.real(Expression::ScaledPhase, x * FACTOR);
    if x > 0.0 {
        math::floor(scaled + 0.5) / FACTOR
    } else {
        math::ceil(scaled - 0.5) / FACTOR
    }
}
