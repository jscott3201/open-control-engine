//! `CDL.Logical.VariablePulse` duty-cycle pulse generator.
//!
//! The Buildings block is a protected composite around a sampled input-width detector, an inner
//! pulse-cycle block, and `TrueFalseHold`. This native implementation keeps the same observable
//! scalar state in arena words: last sampled width, current cycle anchor time, held Boolean output,
//! current held-state dwell timer, and previous tick time.

use crate::numeric::Expression;
use oce_model::{ParamTable, Value, determinism::canonicalize_real};

use crate::dwell::dwell_reached_with_probe;
use crate::dynamics::{PREV_T_UNSET, is_first_tick, tick_dt};
use crate::numeric::Probe;
use crate::pulse_lattice::rounded_cycle_high_with_probe;
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind, Time};

pub(crate) const SAMPLED_U_WORD: usize = 0;
pub(crate) const T0_WORD: usize = 1;
const HELD_WORD: usize = 2;
pub(crate) const TIMER_WORD: usize = 3;
pub(crate) const PREV_T_WORD: usize = 4;

/// Minimum valid `minTruFalHol` parameter from `CDL.Constants.small`.
pub(crate) const MIN_VARIABLE_PULSE_TIME: f64 = 1e-37;
/// Source minimum for `deltaU`.
pub(crate) const MIN_DELTA_U: f64 = 0.001;
/// Source maximum for `deltaU`.
pub(crate) const MAX_DELTA_U: f64 = 0.5;

/// `CDL.Logical.VariablePulse` - Boolean pulse with runtime duty ratio.
///
/// `period` is the nominal pulse period in seconds and is required by the source but has no hard
/// lower-bound assertion. `deltaU` is the minimum duty-ratio change that resets the cycle anchor.
///
/// The minimum hold has run once the held-state timer has reached `minTruFalHol` or is within
/// the tolerance of the dwell-expiry rule (issue #883, `docs/design/dwell-expiry-tolerance.md`).
///
/// The cycle window is not a dwell: it is a position on a lattice anchored at the cycle anchor
/// `t0`. As in the source's inner cycle, cycle `k` starts at `t_sta = t0 + round(k * period, 6)`
/// (the `Buildings.Utilities.Math.Functions.round` of `integer((time-t0)/period)*period`, half
/// away from zero) and is true on `[t_sta, t_sta + u * period)` (issue #1179); the on-time
/// `u * period` itself is not rounded. The frame decides which cycle it is in, and where it lies
/// against the rounded edges, by the pulse lattice's rule (`crate::pulse_lattice`, issue #910,
/// owner ruling of 2026-12-06), within at most `1e-9 * period` plus four units in the last place
/// of the larger of `|t|` and `|t0|`, and never more than a quarter of the narrower of the true
/// and false stretches. So at a frame period that is not a power of two the frame that starts or
/// ends a cycle does so at the frame it names, including at a large `t0`, on a host clock that
/// supplies each instant to within a unit in the last place (`docs/host-responsibilities.md`),
/// and a frame up to that tolerance before an edge counts as on it. Where `k * period` is not a
/// multiple of 1e-6 s (a period of 1/3 s) the rounding moves a start by up to 5e-7 s: a start
/// moved later reads false from `t0 + k * period` until it, and one moved earlier ends its cycle
/// early, as the source's own instants are, while the tolerance's cost in seconds,
/// `1e-9 * period + 4 * ulp(max(|t|, |t0|))`, is below the move. Where the cost exceeds the move
/// the frame on `t0 + k * period` counts as on the rounded start and reads true where the source's
/// `time >= t_sta` is false: the tolerance's documented cost (a frame up to it early). For the
/// third of a microsecond that periods in thirds of a second move, that is from about 2^29 s of
/// `max(|t|, |t0|)` at any period (four units pass 5e-7 s, the largest move, from 2^30 s), and
/// from time 0 at a period above about 333 s: at a period of 2000/3 s, from `t0 = 0`, the frame on
/// 2000/3 s reads true at `u = 0.5` and at `u = 1`, where the source's start is 666.666667 s.
/// The mirror holds at an end the rounding moved later: a frame up to the tolerance before it
/// reads false where the source reads it true (at 2000/3 s and `u = 0.5`, the frame at 1000 s,
/// before the end at 1000.0000003 s). For
/// a finite positive adjusted period and finite cycle index
/// `(t - t0) / period`, `u <= 0` (including `-inf`) and NaN are false, as in the source's
/// `time < t_sta + u * period`; `u >= 1` (including `+inf`) is true except before a start the
/// rounding moved later, and at `u` below `1 + 5e-7 / period` after an end it moved earlier. A
/// non-finite `t` or `t0` reads false. A minimum hold above about 8.9e307 s makes the adjusted
/// period `+inf`: the source's cycle start is then NaN (`0 * inf`). Either an overflowed period or
/// an overflowed index reads false for every duty, and so does a cycle start above about
/// 1.8e302 s, whose rounding overflows.
///
/// `minTruFalHol` is the minimum dwell time for either output state. If
/// `period < 2*minTruFalHol`, the Buildings source emits a warning and uses
/// `max(period, 2.02*minTruFalHol)` internally; the registry publishes that warning and this block
/// uses the adjusted period. The block has one `Real` input `u` in the source-declared `[0, 1]`
/// duty-ratio range and one `Boolean` output `y`. It is stateful and feeds through from `u` because
/// a same-tick width change can reset the cycle and affect the held output.
///
/// The block never panics for finite or non-finite direct-construction values. Validated models
/// reject invalid bounded parameters before runtime; direct non-finite or invalid bounded
/// parameters degrade to deterministic defaults.
#[derive(Clone, Copy, Debug)]
pub struct LogicalVariablePulse {
    /// Nominal period in seconds.
    pub(crate) period: f64,
    /// Duty-ratio change threshold.
    pub(crate) delta_u: f64,
    /// Minimum true/false dwell time in seconds.
    pub(crate) min_true_false_hold: f64,
}

impl Default for LogicalVariablePulse {
    fn default() -> Self {
        Self {
            period: 1.0,
            delta_u: 0.01,
            min_true_false_hold: 0.01,
        }
    }
}

impl LogicalVariablePulse {
    fn step(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> VariablePulseStep {
        let first_tick = is_first_tick(region[PREV_T_WORD]);
        let t = ctx.t();
        let u = ctx.real_input(inputs, 0);
        let sampled_u = f64::from_bits(region[SAMPLED_U_WORD]);
        let old_t0 = if first_tick {
            t
        } else {
            f64::from_bits(region[T0_WORD])
        };

        let difference = ctx.numeric.real(Expression::DutyChange, sampled_u - u);
        let width_changed = difference.abs() > effective_delta_u(self);
        let next_t0 = if first_tick || width_changed {
            t
        } else {
            old_t0
        };
        let next_sampled_u = if width_changed { u } else { sampled_u };
        let cycle_y = cycle_output(ctx, u, next_t0, adjusted_period(self, ctx.numeric));

        let (next_held, next_timer) = if first_tick {
            (cycle_y, 0.0)
        } else {
            held_output_and_timer(
                cycle_y,
                region,
                ctx,
                effective_min_hold(self.min_true_false_hold),
            )
        };

        VariablePulseStep {
            y: next_held,
            sampled_u: next_sampled_u,
            t0: next_t0,
            held: next_held,
            timer: next_timer,
        }
    }
}

impl Block for LogicalVariablePulse {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.VariablePulse",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Boolean],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx == 0
    }

    fn state_len(&self) -> usize {
        5
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[SAMPLED_U_WORD] = 0.0f64.to_bits();
        region[T0_WORD] = 0.0f64.to_bits();
        region[HELD_WORD] = bool_word(false);
        region[TIMER_WORD] = 0.0f64.to_bits();
        region[PREV_T_WORD] = PREV_T_UNSET;
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Boolean(self.step(ctx, inputs, region).y));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let step = self.step(&ctx.already_emitted(), inputs, region);
        region[SAMPLED_U_WORD] = ctx
            .numeric
            .state_bits(SAMPLED_U_WORD, canonicalize_real(step.sampled_u));
        region[T0_WORD] = ctx.numeric.state_bits(T0_WORD, canonicalize_real(step.t0));
        region[HELD_WORD] = bool_word(step.held);
        region[TIMER_WORD] = ctx
            .numeric
            .state_bits(TIMER_WORD, canonicalize_real(step.timer));
        crate::dynamics::check_driver_clock(ctx, region[PREV_T_WORD]);
        region[PREV_T_WORD] = ctx.numeric.state_bits(PREV_T_WORD, ctx.t());
    }
}

#[derive(Clone, Copy, Debug)]
struct VariablePulseStep {
    y: bool,
    sampled_u: f64,
    t0: f64,
    held: bool,
    timer: f64,
}

fn held_output_and_timer(
    cycle_y: bool,
    region: &[u64],
    ctx: &Ctx<'_>,
    min_hold: f64,
) -> (bool, f64) {
    let held = word_bool(region[HELD_WORD]);
    let elapsed = tick_dt(ctx.t(), region[PREV_T_WORD]);
    let previous = f64::from_bits(region[TIMER_WORD]);
    if cycle_y == held {
        // Only the update pass needs the next timer when no edge is pending.
        return (held, previous + elapsed);
    }
    let timer = ctx.numeric.real(
        Expression::HoldTimer,
        previous + ctx.numeric.real(Expression::HoldElapsedTime, elapsed),
    );
    if dwell_reached_with_probe(ctx.numeric, timer, min_hold, min_hold, ctx.t()) {
        (cycle_y, 0.0)
    } else {
        (held, timer)
    }
}

fn cycle_output(ctx: &Ctx<'_>, u: f64, t0: Time, period: f64) -> bool {
    let t = ctx.t();
    if !t.is_finite() || !t0.is_finite() || !period.is_finite() || period <= 0.0 {
        return false;
    }
    let elapsed = ctx.numeric.real(Expression::TimeSinceAnchor, t - t0);
    if !ctx
        .numeric
        .real(Expression::CycleIndex, elapsed / period)
        .is_finite()
    {
        return false;
    }
    // `t_end = t_sta + u * period` is at or before `t_sta` (or NaN) here, so no instant lies in
    // `[t_sta, t_end)`.
    if u.is_nan() || u <= 0.0 {
        return false;
    }
    rounded_cycle_high_with_probe(t, t0, period, u, ctx.numeric)
}

fn adjusted_period(block: LogicalVariablePulse, probe: Probe<'_>) -> f64 {
    let period = effective_period(block.period);
    let min_hold = effective_min_hold(block.min_true_false_hold);
    period.max(probe.real(Expression::MinimumCyclePeriod, min_hold * 2.02))
}

fn effective_period(period: f64) -> f64 {
    if period.is_finite() { period } else { 1.0 }
}

fn effective_delta_u(block: LogicalVariablePulse) -> f64 {
    if block.delta_u.is_finite() {
        block.delta_u.clamp(MIN_DELTA_U, MAX_DELTA_U)
    } else {
        0.01
    }
}

fn effective_min_hold(min_hold: f64) -> f64 {
    if min_hold.is_finite() && min_hold >= MIN_VARIABLE_PULSE_TIME {
        min_hold
    } else {
        MIN_VARIABLE_PULSE_TIME
    }
}

fn bool_word(value: bool) -> u64 {
    u64::from(value)
}

fn word_bool(word: u64) -> bool {
    word != 0
}
