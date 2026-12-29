//! `CDL.Reals.MovingAverage` — the sliding-window mean and its parameter-sized checkpoint ring.
//!
//! Upstream (`Buildings/Controls/OBC/CDL/Reals/MovingAverage.mo`) integrates `mu = ∫u`, delays it
//! by `delta` and emits `y = (mu - delay(mu, delta))/delta` once `time >= tStart + delta`, or
//! `(mu - delay(mu, delta))/(time - tStart + 1e-3)` during warm-up. The engine holds `u` between
//! frames at its value at the last accepted one (`docs/design/block-wise-hold.md` §1). `mu` is then
//! exactly linear between two frames, so `delay(mu, delta)` is the linear interpolation of `mu`
//! between the two retained checkpoints that bracket `t - delta`.
//!
//! The ring that holds those checkpoints is sized at build time, from `delta` and from the frame
//! period when the host declares one (see [`MovingAverage`]), so the window always spans the full
//! `delta`; the ring never evicts an in-window checkpoint.

use crate::numeric::Expression;
use alloc::string::String;
use oce_model::{ParamTable, Value, determinism::canonicalize_real};

use crate::dwell::ulp;
use crate::dynamics::forward_euler_accumulate;
use crate::math;
use crate::numeric::{Probe, Site};
use crate::sample_lattice::RELATIVE;
use crate::{Block, BlockKind, BlockSignature, Ctx, FramePeriod, PortKind, emit_real, read_real};

/// The smallest `delta`, in seconds: `MovingAverage.mo` declares it with `min=1E-5`. A load and a
/// parameter change refuse a smaller one ([`crate::PARAM_LIMITS`]), and a block that has one all the
/// same averages over this window.
pub(crate) const MIN_DELTA: f64 = 1e-5;

const MU_WORD: usize = 0;
const T_START_WORD: usize = 1;
const HEAD_WORD: usize = 2;
const LEN_WORD: usize = 3;
const COALESCED_WORD: usize = 4;
/// The held `u`: its value at the last accepted frame, integrated over the interval after it.
const HELD_U_WORD: usize = 5;
/// Words before the ring: the checkpoint times start here, and their `mu` values one capacity on.
pub(crate) const META_WORDS: usize = 6;

/// Fewest history slots a window gets without a declared frame period, so short windows keep a
/// fine resolution.
const MIN_SLOTS: usize = 2048;

/// History slots per second of window: two, so the resolution stays at or below 0.5 s.
const SLOTS_PER_SECOND: f64 = 2.0;

/// Most history slots any window gets (2 MiB of checkpoints). Windows up to 65536 s keep a
/// resolution of at most 0.5 s; longer windows share these slots, so their resolution is
/// `delta/MAX_SLOTS`.
const MAX_SLOTS: usize = 131_072;

/// Fewest history slots a window gets with a declared frame period. A window of fewer than eight
/// evenly spaced frames then stays exact, however much faster than declared they come.
const MIN_DECLARED_SLOTS: usize = 8;

/// Ring capacity beyond `slots`. The coalescing rule bounds the retained checkpoints by
/// `slots + 3` (see [`MovingAverage`]); one more slot absorbs floating-point rounding. A ring
/// sized for a declared period `p` needs the spare entries too: frames on the limit of the
/// coalescing rule can keep `2*ceil(delta/p) + 1` checkpoints, which can be one more than `slots`.
const SLACK_SLOTS: usize = 4;

/// The warning of a ring that has the slot count of a host that declared no frame period.
pub(crate) const COALESCED_WARNING: &str = "MovingAverage: ticks arrived closer than the window history resolution; \
     checkpoints coalesced (window still spans delta)";

/// The warning of a ring that the declared frame period made smaller. It does not give the
/// period: printing a real number here could link float formatting into a firmware image.
pub(crate) const DECLARED_PERIOD_WARNING: &str = "MovingAverage: frames closer than the declared frame period allows; checkpoints coalesced \
     (window still spans delta)";

/// The longer of the two texts: what checked execution has to reserve for one block's warning.
pub(crate) const LONGEST_COALESCED_WARNING: &str =
    if DECLARED_PERIOD_WARNING.len() > COALESCED_WARNING.len() {
        DECLARED_PERIOD_WARNING
    } else {
        COALESCED_WARNING
    };

/// Resolved ring geometry for one `delta` and one declared frame period, if there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RingGeometry {
    /// Number of checkpoint slots (`slots + SLACK_SLOTS`).
    pub(crate) capacity: usize,
    /// History resolution `r` in seconds: ticks at least `r` apart are all retained.
    pub(crate) resolution: f64,
    /// The text of the coalesced warning: it names what limits the ring.
    pub(crate) coalesced_warning: &'static str,
}

/// History slots of a window with no declared frame period:
/// `clamp(2*ceil(delta), MIN_SLOTS, MAX_SLOTS)`.
fn undeclared_slots(delta: f64) -> usize {
    let whole = SLOTS_PER_SECOND * math::ceil(delta);
    if whole >= MAX_SLOTS as f64 {
        MAX_SLOTS
    } else if whole <= MIN_SLOTS as f64 {
        MIN_SLOTS
    } else {
        whole as usize
    }
}

/// History slots for frames `period` apart:
/// `min(undeclared, max(MIN_DECLARED_SLOTS, ceil(2*delta/period) + 1))`.
///
/// The `+ 1` keeps twice the resolution below one period. Without it the two are equal when the
/// quotient is whole, and for a host exactly twice as fast as declared the rounding of a frame
/// time would decide whether two checkpoints coalesce.
fn declared_slots(delta: f64, period: FramePeriod, undeclared: usize) -> usize {
    let quotient = 2.0 * delta / period.seconds();
    // Also the way out for an infinite quotient, so the cast below is exact.
    if quotient >= undeclared as f64 {
        return undeclared;
    }
    // Not `clamp`: its panic message would link integer formatting into a firmware image.
    (math::ceil(quotient) as usize + 1)
        .max(MIN_DECLARED_SLOTS)
        .min(undeclared)
}

fn checkpoint_indices(region: &[u64], logical: usize, capacity: usize) -> (usize, usize) {
    let slot = (region[HEAD_WORD] as usize + logical) % capacity;
    (META_WORDS + slot, META_WORDS + capacity + slot)
}

pub(crate) fn visit_history(region: &[u64], real: impl Fn(usize)) {
    // A seeded region holds `0.0` in both, so nothing here needs to tell it from a continuation.
    real(MU_WORD);
    real(T_START_WORD);
    real(HELD_U_WORD);
    let capacity = (region.len() - META_WORDS) / 2;
    for logical in 0..len(region) {
        let (time, integral) = checkpoint_indices(region, logical, capacity);
        real(time);
        real(integral);
    }
}

impl RingGeometry {
    /// Word count of the whole state region.
    pub(crate) fn state_words(self) -> usize {
        META_WORDS + 2 * self.capacity
    }

    fn point(self, region: &[u64], logical: usize) -> (f64, f64) {
        let (time, integral) = checkpoint_indices(region, logical, self.capacity);
        (
            f64::from_bits(region[time]),
            f64::from_bits(region[integral]),
        )
    }

    fn write(self, region: &mut [u64], logical: usize, t: f64, mu: f64) {
        let (time, integral) = checkpoint_indices(region, logical, self.capacity);
        region[time] = t.to_bits();
        region[integral] = mu.to_bits();
    }

    /// Drop the oldest checkpoint while the next one is still at or before `cutoff`, so exactly
    /// one retained checkpoint sits at or before the window start.
    fn prune(self, region: &mut [u64], cutoff: f64) {
        while len(region) > 1 && self.point(region, 1).0 <= cutoff {
            region[HEAD_WORD] = ((region[HEAD_WORD] as usize + 1) % self.capacity) as u64;
            region[LEN_WORD] -= 1;
        }
    }

    /// Append `(t, mu)`, or coalesce it into the newest checkpoint when it lands within `2r` of
    /// the checkpoint before that (or, defensively, when the ring is full). Coalescing never
    /// touches logical slot 0, so the window start stays covered.
    fn store(self, region: &mut [u64], t: f64, mu: f64, ctx: &Ctx<'_>) {
        let count = len(region);
        let too_close = count >= 2 && t - self.point(region, count - 2).0 < 2.0 * self.resolution;
        if too_close || count >= self.capacity {
            if region[COALESCED_WORD] == 0 {
                ctx.warn(
                    "CDL.Reals.MovingAverage",
                    crate::RuntimeWarningCode::MovingAverageCoalesced,
                    self.coalesced_warning,
                );
                region[COALESCED_WORD] = 1;
            }
            self.write(region, count - 1, t, mu);
            return;
        }
        self.write(region, count, t, mu);
        region[LEN_WORD] = (count + 1) as u64;
    }

    /// `mu` at the start of the window, `t - delta`, by linear interpolation over the retained
    /// checkpoints. The newest is `(t, mu)`: the advance stored it, or no time has passed since.
    fn mu_at_window_start(self, ctx: &Ctx<'_>, region: &[u64], delta: f64, mu: f64) -> f64 {
        let target = ctx.numeric.real(Expression::DelayedTime, ctx.t() - delta);
        let mut prev = self.point(region, 0);
        if target <= prev.0 {
            return prev.1;
        }
        for logical in 1..len(region) {
            let next = self.point(region, logical);
            if target <= next.0 {
                return interpolate(ctx.numeric, prev, next, target);
            }
            prev = next;
        }
        mu
    }
}

fn len(region: &[u64]) -> usize {
    region[LEN_WORD] as usize
}

fn interpolate(probe: Probe<'_>, prev: (f64, f64), next: (f64, f64), target: f64) -> f64 {
    // A restored, ordered pair of finite clocks can span more than f64::MAX.
    // Since t_start <= prev.0 <= next.0 <= t, ElapsedWindows sees that overflow
    // later in this emission even if division by the infinite span gave zero.
    let den = next.0 - prev.0;
    if den == 0.0 {
        next.1
    } else {
        let difference = probe.real(Expression::CheckpointDifference, next.1 - prev.1);
        let fraction = probe.real(Expression::CheckpointFraction, (target - prev.0) / den);
        let increment = probe.real(Expression::CheckpointIncrement, difference * fraction);
        probe.real(Expression::InterpolatedIntegral, prev.1 + increment)
    }
}

/// `CDL.Reals.MovingAverage` — sliding-window mean over exactly `delta` seconds.
///
/// **The held input.** `u` is held between frames at its value at the last accepted one, so
/// `mu_k = mu_{k-1} + u_{k-1}*(t_k - t_{k-1})` is the exact integral, and `delay(mu, delta)`, `mu`
/// interpolated linearly at `t - delta` between retained checkpoints, is exact too, also when a
/// step is longer than `delta`. Once the first window is full the output is
/// `(mu(t) - mu(t - delta))/delta`, the mean of the held input over `[t - delta, t]`, and before
/// that it is the upstream warm-up quotient `(mu(t) - mu(tStart))/(t - tStart + 1e-3)`. The output
/// reads no input of its own frame: the first frame emits 0 whatever `u` is, and a new `u` shows
/// from the next frame on. A frame uses the full-window divisor when
/// `(t - tStart)/delta + tol >= 1`, with `tol = min(1e-9 + 4*ulp(max(|t|, |tStart|))/delta, 1/4)`.
/// Only the divisor gets this tolerance: the history lookup still uses `t - delta`. With a fixed
/// start, both elapsed time and the clock magnitude used for `tol` are nondecreasing in forward
/// time, so the switch is one-way without a stored mode.
///
/// **Ring sizing.** The checkpoint ring is sized at build time. With no declared frame period the
/// size comes from `delta` alone:
/// `slots = clamp(2*ceil(delta), 2048, 131072)`, history resolution `r = delta/slots`
/// (so `r <= delta/2048`, and `r <= 0.5 s` for every `delta <= 65536 s`), and capacity
/// `slots + 4`. The state region is `6 + 2*capacity` words: `mu`, `tStart`, ring head, ring
/// length, the coalesce warn latch, the held `u`, then the checkpoint times and the checkpoint
/// `mu` values. That is 4110 words (about 33 KB) for every `delta <= 1024 s` — including the G36
/// `delta = 300` — 14414 words for `delta = 3600`, and at most 262158 words (about 2.1 MB) for
/// `delta >= 65536 s`. A window longer than 65536 s keeps the full `delta` span at the coarser
/// resolution `delta/131072`; it is not shortened.
///
/// **Declared frame period.** When the block is built with a declared period `p`
/// ([`RegistryEntry::build`](crate::RegistryEntry::build)), the count is
/// `min(slots, max(8, ceil(2*delta/p) + 1))`, with `slots` the count above, the quotient computed
/// as `2.0*delta/p`, and `slots` kept when the quotient is at least `slots` or infinite. The
/// resolution, the capacity and the state region follow from that count as before: `delta = 1800 s`
/// takes 7214 words with no period and 136 with `p = 60 s`. A period can only make the ring
/// smaller, and a very short one changes nothing.
///
/// **Snapshot size.** These words are part of every engine state snapshot, and a snapshot is
/// capped at 64 MiB (`oce-api`). A model can hold 15 maximum-size windows: a load refuses more
/// than 4,194,304 state words in all, and a model whose snapshot would pass the cap. Budget long
/// windows accordingly.
///
/// **Exactness and coalescing.** A new tick coalesces into the newest checkpoint only when it is
/// less than `2r` after the checkpoint before that. The output is therefore bit-identical to an
/// unbounded history exactly as long as every pair of consecutive tick gaps sums to at least `2r`
/// (`t_k - t_{k-2} >= 2r`). With no declared period and `delta <= 65536 s`, `2r <= 1 s`, so on a
/// nominal 1 s host no tick ever coalesces while each tick time stays within ±0.5 s of its nominal
/// slot. In a ring that a declared period `p` made smaller, `2r < p`: a tick coalesces only when
/// two consecutive gaps together are shorter than one declared period. A host up to twice as fast
/// as declared, one extra frame between two planned ones that are a whole period apart, and a frame
/// up to a whole period late all stay exact, as long as one unit in the last place of the clock is smaller than
/// `p/(2*delta/p + 1)`. A faster host can coalesce: 1 s ticks do with `delta = 1800 s` and
/// `p = 60 s`. Denser ticks are coalesced so that any two retained checkpoints two apart are at
/// least `2r` apart, which bounds the ring at `slots + 3` entries. The window still spans `delta`;
/// only the interpolation inside a coalesced gap (shorter than `2r`) is coarser, which moves `y` by
/// at most `r*range/(2*delta)` for an input spanning `range` over that gap. That is
/// `range/(2*slots)`: at most 0.025 % of `range` with no declared period, and 6.25 % at 8 slots.
/// The first coalesce warns once per instance through `Ctx::warn` during the advance pass, and
/// every later one is silent. The warning names the declared period, without its value, when that
/// period made the ring smaller, and otherwise the history resolution. Nothing is ever evicted
/// from inside the window.
///
/// `[S]`, no feedthrough. A loop closed through `u` and only Real connectors is a continuous loop,
/// which the build refuses (`continuous-loop`). Never panics; the tick path never allocates.
#[derive(Clone, Copy, Debug)]
pub struct MovingAverage {
    delta: f64,
    /// What [`Block::declare_frame_period`] was given; `None` when no period is declared.
    frame_period: Option<FramePeriod>,
}

impl Default for MovingAverage {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl MovingAverage {
    /// A window of `delta` seconds with no declared frame period.
    pub(crate) const fn new(delta: f64) -> Self {
        Self {
            delta,
            frame_period: None,
        }
    }

    fn delta_eff(self) -> f64 {
        // No load and no parameter change gives a smaller `delta`, but a compiled program and a
        // block built directly can have one. `f64::max` drops a NaN `delta` to the limit too.
        self.delta.max(MIN_DELTA)
    }

    /// Ring geometry resolved from `delta` and the declared frame period.
    pub(crate) fn geometry(self) -> RingGeometry {
        let delta = self.delta_eff();
        let undeclared = undeclared_slots(delta);
        let slots = match self.frame_period {
            Some(period) => declared_slots(delta, period, undeclared),
            None => undeclared,
        };
        RingGeometry {
            capacity: slots + SLACK_SLOTS,
            resolution: delta / slots as f64,
            // A block that keeps the undeclared count keeps its text: the ring's own limit, not
            // the declared period, is why its checkpoints coalesce.
            coalesced_warning: if slots < undeclared {
                DECLARED_PERIOD_WARNING
            } else {
                COALESCED_WARNING
            },
        }
    }

    fn output(self, ctx: &Ctx<'_>, region: &[u64]) -> f64 {
        if ctx.is_initial() {
            // `mu` is 0 at `tStart`; the commit of this frame stores the first checkpoint.
            return 0.0;
        }
        let t = ctx.t();
        let t_start = f64::from_bits(region[T_START_WORD]);
        let mu = f64::from_bits(region[MU_WORD]);
        let delta = self.delta_eff();
        let mu_del = self.geometry().mu_at_window_start(ctx, region, delta, mu);
        let denom = if first_window_full(ctx.numeric, t, t_start, delta) {
            delta
        } else {
            t - t_start + 1e-3
        };
        ctx.numeric.real(Expression::WindowIntegral, mu - mu_del) / denom
    }
}

/// Whether the frame has reached the end of the first window, in units of its effective `delta`.
fn first_window_full(probe: Probe<'_>, t: f64, t_start: f64, delta: f64) -> bool {
    if !t.is_finite() || !t_start.is_finite() || !delta.is_finite() {
        return t >= t_start + delta;
    }
    let scale = t.abs().max(t_start.abs());
    let units = probe.real(Expression::WindowClockTolerance, 4.0 * ulp(scale) / delta);
    let tol = (RELATIVE + units).min(0.25);
    probe.real(Expression::ElapsedWindows, (t - t_start) / delta) + tol >= 1.0
}

#[cfg(test)]
#[path = "reals_moving_average_tests/divisor.rs"]
mod divisor_tests;

impl Block for MovingAverage {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.MovingAverage",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIG
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }

    fn declare_frame_period(&mut self, period: FramePeriod) {
        self.frame_period = Some(period);
    }

    fn state_len(&self) -> usize {
        self.geometry().state_words()
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        // Every Real word starts at `+0.0`, whose bits are 0.
        region.fill(0);
    }

    fn validate_state(&self, region: &[u64], state_t: f64, prev_t: f64) -> Result<(), String> {
        let geometry = self.geometry();
        crate::state_contract::validate_moving_average(
            region,
            state_t,
            prev_t,
            geometry.capacity,
            self.delta_eff(),
        )
    }

    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        let mu = f64::from_bits(region[MU_WORD]);
        let held_u = f64::from_bits(region[HELD_U_WORD]);
        // The advance raises no fault: the emit and the commit observe its result.
        let mu = forward_euler_accumulate(mu, held_u, ctx.step());
        let mu = canonicalize_real(mu);
        region[MU_WORD] = mu.to_bits();
        let geometry = self.geometry();
        geometry.prune(region, ctx.t() - self.delta_eff());
        geometry.store(region, ctx.t(), mu, ctx);
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        _inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit_real(0, self.output(ctx, region), emit);
    }

    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let mu = f64::from_bits(region[MU_WORD]);
        ctx.numeric.observe(Site::State(MU_WORD), mu);
        if ctx.is_initial() {
            region[T_START_WORD] = ctx.numeric.state_bits(T_START_WORD, ctx.t());
            self.geometry().store(region, ctx.t(), mu, ctx);
        }
        let u = canonicalize_real(read_real(inputs, 0));
        region[HELD_U_WORD] = ctx.numeric.state_bits(HELD_U_WORD, u);
    }
}
