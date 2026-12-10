//! Stateful `CDL.Integers.Stage` Real-to-Integer staging block.
//!
//! The Buildings block is an evented stage selector: the current Real input can trigger a
//! same-tick output update once the minimum hold time has elapsed, while the selected stage and
//! hysteresis thresholds persist between events.

use crate::numeric::{Expression, Probe};
use alloc::string::String;

use oce_model::{ParamTable, Value};

use crate::dwell::dwell_reached_with_probe;
use crate::dynamics::{PREV_T_UNSET, is_first_tick};
use crate::{Block, BlockKind, BlockSignature, Ctx, PortKind};

const Y_WORD: usize = 0;
pub(crate) const T_NEXT_WORD: usize = 1;
pub(crate) const UPPER_THRESHOLD_WORD: usize = 2;
pub(crate) const LOWER_THRESHOLD_WORD: usize = 3;
const PREV_CHECK_UPPER_WORD: usize = 4;
const PREV_CHECK_LOWER_WORD: usize = 5;
const PREV_WHEN_CONDITION_WORD: usize = 6;
pub(crate) const PREV_T_WORD: usize = 7;
const STATE_LEN: usize = 8;

fn bool_word(value: bool) -> u64 {
    u64::from(value)
}

fn word_bool(word: u64) -> bool {
    word != 0
}

fn i64_word(value: i64) -> u64 {
    value.cast_unsigned()
}

fn word_i64(word: u64) -> i64 {
    word.cast_signed()
}

/// `staThr[stage_idx]` of the source, `(stage_idx - 1) / n`, for `n >= 1`: the thresholds a
/// firing assigns, and what the state contract (`state_contract_stage.rs`) holds them to.
pub(crate) fn threshold(stage_idx: i64, n: i64) -> f64 {
    (stage_idx - 1) as f64 / n as f64
}

/// One of the source's two checks, `checkUpper` or `checkLower`, with `pre` value `pre_check`
/// against `threshold`: `not pre and u > threshold + h or pre and u >= threshold - h`.
///
/// For `h >= 0` a second evaluation from this one's result returns the same value (the lemma of
/// `docs/design/stage-settled-state.md`, section 2.1). Every comparison is false for a NaN `u`.
fn stage_check(probe: Probe<'_>, pre_check: bool, u: f64, threshold: f64, h: f64) -> bool {
    if pre_check {
        u >= probe.real(Expression::LowerHysteresisThreshold, threshold - h)
    } else {
        u > probe.real(Expression::UpperHysteresisThreshold, threshold + h)
    }
}

/// The source's `when` condition, `time >= pre(tNext) and (checkUpper or not checkLower)`, with
/// the time comparison made by the dwell-expiry rule ([`dwell_reached_with_probe`]) for the authored hold
/// `hold`: true at or after `tNext`, and within the tolerance before it.
///
/// After every update the stored condition word is this function of the stored time, `tNext`
/// and check words and of the hold (the frame that fires stores its settled evaluation, whose
/// condition reads the `tNext` it assigned), so the state validator holds a restored region to
/// it.
pub(crate) fn when_condition(
    t: f64,
    t_next: f64,
    check_upper: bool,
    check_lower: bool,
    hold: f64,
    probe: Probe<'_>,
) -> bool {
    (check_upper || !check_lower) && deadline_reached(probe, t, t_next, hold)
}

fn deadline_reached(probe: Probe<'_>, t: f64, deadline: f64, hold: f64) -> bool {
    dwell_reached_with_probe(
        probe,
        t,
        probe.real(Expression::StageDeadline, deadline),
        hold,
        t,
    )
}

/// `CDL.Integers.Stage` — select the number of enabled stages from a normalized Real input.
///
/// Parameters are `n` (maximum stage count), `holdDuration` (minimum dwell time), `h`
/// (hysteresis), and `pre_y_start` (initial `pre(y)`). The source output annotation says
/// `min=1`, but the equations can emit the authored `pre_y_start` before the first event and can
/// compute `0` for out-of-range low inputs; this implementation does not clamp that behavior.
///
/// The block is stateful but direct-feedthrough: once `time >= pre(tNext)`, the current `u` can
/// update and emit `y` on the same tick.
///
/// # When the hold has run
///
/// The hold has run at a frame at or after `tNext`, and at a frame short of it by no more than
/// the expiry tolerance of the dwell-time classes: `1e-9 * holdDuration` plus four units in the
/// last place of the larger of the frame time and `tNext`, capped at `holdDuration / 4` (issue
/// #883, `docs/design/dwell-expiry-tolerance.md`). A frame clock whose period is not a power of
/// two (0.1 s) cannot hold its instants exactly, and the frame a whole-frame hold names is often
/// a rounding short of `tNext`; without the tolerance the block fired one frame late there. A
/// hold of 0, a negative hold and a NaN hold take no tolerance.
///
/// # The settled state
///
/// The source's `when` condition reads `pre(tNext)` and both thresholds, three variables the
/// same `when` assigns, so a Modelica tool evaluates the equations again at the instant after
/// the `when` fires, until nothing changes. This block evaluates them once a frame and, in a
/// frame where the `when` fires, once more against the thresholds and `tNext` it has just
/// assigned, and stores that second evaluation's `checkUpper`, `checkLower` and condition: the
/// settled-state rule of `docs/design/stage-settled-state.md` (issue #874). For `h >= 0` and a
/// non-NaN `u` the second evaluation is the fixed point (a third changes nothing and cannot
/// fire), so there is no loop and no bound. The schedule is still evaluated once and `y` is
/// emitted once, the first evaluation's; the execution profile (`docs/execution-profile.md`,
/// HostTick v1) lists this class as one whose single update may store what its own equations
/// settle to. OpenModelica 1.25.1 running the pinned `Stage.mo` gives the same output at every
/// frame of the 28 NaN-free runs of `oce-conformance`'s `open_modelica_stage.rs`, whose holds
/// are whole numbers of frames.
///
/// # A zero hold can stop following the input
///
/// The source's `when` fires on a rising edge of
/// `time >= pre(tNext) and (checkUpper or not checkLower)`. With `holdDuration = 0` the first
/// operand is always true, and the second becomes true for good at the top stage `n` (the upper
/// and lower thresholds coincide), at 0 after a negative sample (the upper threshold is then at
/// or below the lower), from the start when `u` begins above `h` (both thresholds start at
/// 0, and nothing fires at the first tick), and from the start when `u` begins below `-h`
/// (`checkLower` starts false).
/// From then on `y` never changes, whatever `u` does. That is upstream's behaviour, not this
/// implementation's: OpenModelica 1.25.1 running the pinned `Stage.mo` gives the same outputs
/// (issue #874; `oce-conformance`'s `open_modelica_stage.rs` and
/// `open_modelica_stage_off_grid.rs`). A hold makes `time >= pre(tNext)` fall at each event and
/// rise when the hold ends, so the block looks at `u` again. CDL admits the value, so a model
/// with such an instance loads, with the load warning `stage-zero-hold` (issue #879) on it.
///
/// # A hold that is not a multiple of the frame period
///
/// The block compares the frame time with `tNext` at frame instants only, with `tNext` the last
/// firing's frame time plus `holdDuration`, so its effective hold ends at the first frame at or
/// after the expiry, less the tolerance; a Modelica tool fires at the hold's end, between
/// frames, on the input it holds. The accepted limit, in the owner's rulings of 2026-12-02 on
/// issue #874 and of 2026-12-04 on issue #883: "The engine never changes stage sooner than
/// `holdDuration`, less the expiry tolerance, after its own last change (the tolerance is at
/// most `1e-9 * holdDuration` plus four units in the last place of the larger of the frame time
/// and `tNext`, beside the rounding of `tNext` itself; `docs/design/dwell-expiry-tolerance.md`).
/// Against a Modelica tool, a hold that is not a multiple of the frame period gives a different
/// firing sequence; no bound on how far apart the two are is claimed, and the measured maxima
/// (lead 1.5 s, trail 4.5 s, 8 differing frames at a 2.5 s hold on 1 s frames) are observations.
/// A hold that is a multiple of the frame period is the documented way to follow the tool, at
/// any frame period whose instants the host supplies to within a unit in the last place."
/// `oce-conformance`'s `open_modelica_stage_off_grid.rs` and `open_modelica_stage_hold_claim.rs`
/// hold the evidence.
///
/// # Restored state
///
/// A restore, and a capture, check the eight words against one another and against `n`,
/// `holdDuration` and `pre_y_start` (issue #892; `state_contract_stage.rs` has each check and
/// its proof). They refuse with a message naming the broken rule:
/// - the condition word not equal to the condition of the time, `tNext` and check words under
///   the expiry rule. A 0.7.0 development build before issue #883 compared exactly, so a
///   snapshot it took at a frame inside the tolerance before an expiry, with the condition word
///   false, is refused;
/// - the condition word true where the hold moves `tNext`. A 0.7.0 development build before
///   issue #874 wrote this shape once a firing's hold had run; restored, the block would miss
///   the firing owed at the end of that hold, and at the top stage keep its stage for good;
/// - the condition word true at a negative `tNext` the hold cannot move, behind a stored time
///   the hold moves (owner ruling of 2026-12-03). Where no input can make the condition fall,
///   which is wherever the upper threshold is not above the lower (for example at stage 0, at
///   the top stage, before the first firing, and, for `n` above about `2^53`, at a middle stage
///   whose two thresholds round to the same `f64`), `y` would stay for good. This is the one
///   refusal of a state the block writes: a run that starts or fires at a negative time the
///   hold cannot move, always before `-holdDuration * 2^53` (at 1 s the nearest such time is
///   `-(2^53 + 4)` s, about 285 million years before time 0; at 1 ns any time before `-2^24` s,
///   about 194 days), latches there and, once it stands at a time the hold moves, can no
///   longer be captured or restored;
/// - `tNext` more than one hold after the stored time, which would freeze `y`. `+inf` is such a
///   `tNext` except where `word 7 + holdDuration` itself rounds to `+inf`, where the block
///   stores `+inf` and the restore accepts it;
/// - `y` that is neither `pre_y_start` nor a stage in `0..=n`, or thresholds that are not the
///   ones the block assigns with that `y` (thresholds far apart would freeze `y` too).
///
/// What it cannot see, because neither the input nor the time of the last firing is stored, is
/// pinned as accepted: with the condition word false, a `tNext` in the past, which a run that
/// started earlier writes and which lets one change come sooner than `holdDuration` after the
/// last change before the restore; a wrong stage in `0..=n` with its own thresholds, emitted
/// until the next firing; any pair of check words the condition word agrees with; and the
/// condition word true at a stored time the hold cannot move (at a hold of 0, at every time),
/// or at a positive `tNext` the hold cannot move and a stored time in its binade at which the
/// hold is exactly half an ulp of both (`tNext`'s significand even, the stored time's odd):
/// the block's own latch.
///
/// One freeze remains open to a host. A snapshot whose own clock is a time the hold cannot
/// move, with the condition word true, passes every check, being the block's own latch at its
/// own time (a run at `-1e300` s with `n = 2` and a 1 s hold writes
/// `[2, -1e300, 0.5, 0.5, 1, 1, 1, -1e300]`). The restore bounds only the clock's magnitude,
/// and the frame driver takes a later frame at an ordinary time; from then `y` stays latched,
/// for good where the upper threshold is not above the lower, and every later capture is
/// refused. It takes a host that restores a snapshot whose clock is that far from the present:
/// the clock and a snapshot's authenticity are the host's (`docs/host-responsibilities.md`).
///
/// # Non-finite input
///
/// A NaN `u` fails every comparison: both checks become false and a firing selects `y = 0`.
/// What the same run gives in OpenModelica differs (`open_modelica_stage.rs`, the NaN run) and
/// is decided with the engine's non-finite policy (issues #363 and #653).
#[derive(Clone, Copy, Debug)]
pub struct IntegerStage {
    /// Maximum number of stages.
    pub(crate) n: i64,
    /// Minimum time that the output must be held constant, seconds.
    pub(crate) hold_duration: f64,
    /// Hysteresis around stage thresholds.
    pub(crate) h: f64,
    /// Initial `pre(y)` value.
    pub(crate) pre_y_start: i64,
}

impl Default for IntegerStage {
    fn default() -> Self {
        Self {
            n: 1,
            hold_duration: 0.0,
            h: 0.02,
            pre_y_start: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct StageState {
    y: i64,
    t_next: f64,
    upper_threshold: f64,
    lower_threshold: f64,
    prev_check_upper: bool,
    prev_check_lower: bool,
    prev_when_condition: bool,
}

impl IntegerStage {
    /// What emission consulted: no deadline on an initial or already-latched firing,
    /// otherwise the deadline result. Only `Some(true)` reads the input in emission.
    fn emission_deadline(
        self,
        probe: Probe<'_>,
        region: &[u64],
        pre: StageState,
        t: f64,
    ) -> Option<bool> {
        (!is_first_tick(region[PREV_T_WORD]) && !pre.prev_when_condition)
            .then(|| deadline_reached(probe, t, pre.t_next, self.hold_duration))
    }

    /// The stage count the block computes with: `n`, or 1 for an `n` below 1, which only a
    /// direct construction can hold (the registry clamps it, and the loader refuses it).
    pub(crate) fn safe_n(self) -> i64 {
        self.n.max(1)
    }

    fn initial_state(self, t: f64) -> StageState {
        StageState {
            y: self.pre_y_start,
            t_next: t + self.hold_duration,
            upper_threshold: 0.0,
            lower_threshold: 0.0,
            prev_check_upper: false,
            prev_check_lower: true,
            prev_when_condition: false,
        }
    }

    fn stored_or_initial(self, ctx: &Ctx<'_>, region: &[u64]) -> StageState {
        if is_first_tick(region[PREV_T_WORD]) {
            return self.initial_state(ctx.t());
        }
        StageState {
            y: word_i64(region[Y_WORD]),
            t_next: f64::from_bits(region[T_NEXT_WORD]),
            upper_threshold: f64::from_bits(region[UPPER_THRESHOLD_WORD]),
            lower_threshold: f64::from_bits(region[LOWER_THRESHOLD_WORD]),
            prev_check_upper: word_bool(region[PREV_CHECK_UPPER_WORD]),
            prev_check_lower: word_bool(region[PREV_CHECK_LOWER_WORD]),
            prev_when_condition: word_bool(region[PREV_WHEN_CONDITION_WORD]),
        }
    }

    /// The source's stage search: `n` when `u >= threshold(n)`, else the first `i` in `2..=n`
    /// with `threshold(i - 1) <= u < threshold(i)`, answering `i - 1`, else `0`.
    ///
    /// Evaluated as an exact binary search, `O(log n)` per stage event, so an authored `n` (which
    /// has no class-level upper bound) cannot stall a tick. Equivalence with the source loop:
    /// `threshold(k) = (k - 1) as f64 / n as f64` is monotone non-decreasing in `k` (both the
    /// integer-to-`f64` conversion and division by a positive divisor are monotone), so
    /// `u < threshold(k)` holds on a suffix `k >= first` of `1..=n`. For `i <= first` the lower
    /// test `threshold(i - 1) <= u` is the negation of `u < threshold(i - 1)` for every non-NaN
    /// `u`, so the loop's first hit is exactly `i = first` when `2 <= first <= n`, and there is no
    /// hit when `first == 1` (`u < 0`). A NaN `u` fails every comparison, so the loop finds no
    /// hit and answers `0`; it is answered up front. Past the first branch a non-NaN `u` is below
    /// `threshold(n)`, so `first <= n` and the search range never needs `n + 1` (no overflow at
    /// `n == i64::MAX`). The unit tests pin this against the literal loop.
    pub(crate) fn stage_for_u(self, u: f64) -> i64 {
        let n = self.safe_n();
        if u >= threshold(n, n) {
            return n;
        }
        if u.is_nan() {
            return 0;
        }
        // Smallest `k` in `1..=n` with `u < threshold(k)`; `k = n` always qualifies here.
        let (mut lo, mut hi) = (1_i64, n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if u < threshold(mid, n) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        if lo >= 2 { lo - 1 } else { 0 }
    }

    /// The state after one frame at `ctx.t()` with input `u`, by the settled-state rule of
    /// `docs/design/stage-settled-state.md` (section 2).
    ///
    /// 1. Evaluate the two checks and the `when` condition once, from the stored state. The
    ///    `when` fires iff the condition is true, the stored condition is false and this is not
    ///    the block's first frame. The frame's `y` is this evaluation's.
    /// 2. A frame that does not fire stores these checks and this condition.
    /// 3. A frame that fires assigns `y`, `tNext = t + holdDuration` and the two thresholds, then
    ///    evaluates the checks once more, each from its step 1 value against its new threshold,
    ///    and the condition from those checks and the new `tNext`, and stores those.
    ///
    /// There is no loop. For `h >= 0` and a non-NaN `u` the stored words are the fixed point a
    /// Modelica tool's event iteration reaches at the instant: a third evaluation would change
    /// nothing and could not fire (the note's section 2.1). Outside that domain the same fixed
    /// arithmetic runs and its result is pinned by the tests, not claimed equal to a tool.
    fn next_state(self, ctx: &Ctx<'_>, inputs: &[Value], region: &[u64]) -> StageState {
        let t = ctx.t();
        let pre = self.stored_or_initial(ctx, region);
        let hold = self.hold_duration;
        let deadline = self.emission_deadline(Probe::default(), region, pre, t);
        // Emit read the input only if the previous condition could rise at this instant.
        let emit_read_input = deadline == Some(true);
        let u = if emit_read_input {
            crate::read_real(inputs, 0)
        } else {
            ctx.real_input(inputs, 0)
        };
        let upper_probe = if emit_read_input {
            Probe::default()
        } else {
            ctx.numeric
        };
        let check_upper = stage_check(
            upper_probe,
            pre.prev_check_upper,
            u,
            pre.upper_threshold,
            self.h,
        );
        // Emit short-circuits the lower check when the upper one is true.
        let lower_probe = if check_upper {
            ctx.numeric
        } else {
            upper_probe
        };
        let check_lower = stage_check(
            lower_probe,
            pre.prev_check_lower,
            u,
            pre.lower_threshold,
            self.h,
        );
        let condition = if deadline.is_some() {
            emit_read_input && (check_upper || !check_lower)
        } else {
            when_condition(t, pre.t_next, check_upper, check_lower, hold, ctx.numeric)
        };
        let mut next = StageState {
            prev_check_upper: check_upper,
            prev_check_lower: check_lower,
            prev_when_condition: condition,
            ..pre
        };

        if !is_first_tick(region[PREV_T_WORD]) && condition && !pre.prev_when_condition {
            let y = self.stage_for_u(u);
            let n = self.safe_n();
            next.y = y;
            next.t_next = t + self.hold_duration;
            next.upper_threshold = if y == n {
                threshold(n, n)
            } else {
                threshold(y + 1, n)
            };
            next.lower_threshold = if y == 0 {
                pre.lower_threshold
            } else {
                threshold(y, n)
            };
            // The settled evaluation: the checks against the thresholds just assigned and the
            // condition against the `tNext` just assigned. Its condition cannot fire again at
            // this instant, because the first evaluation's was true.
            next.prev_check_upper =
                stage_check(ctx.numeric, check_upper, u, next.upper_threshold, self.h);
            next.prev_check_lower =
                stage_check(ctx.numeric, check_lower, u, next.lower_threshold, self.h);
            next.prev_when_condition = when_condition(
                t,
                next.t_next,
                next.prev_check_upper,
                next.prev_check_lower,
                hold,
                ctx.numeric,
            );
        }

        next
    }

    fn write_state(state: StageState, ctx: &Ctx<'_>, region: &mut [u64]) {
        region[Y_WORD] = i64_word(state.y);
        region[T_NEXT_WORD] = ctx.numeric.state_bits(T_NEXT_WORD, state.t_next);
        region[UPPER_THRESHOLD_WORD] = ctx
            .numeric
            .state_bits(UPPER_THRESHOLD_WORD, state.upper_threshold);
        region[LOWER_THRESHOLD_WORD] = ctx
            .numeric
            .state_bits(LOWER_THRESHOLD_WORD, state.lower_threshold);
        region[PREV_CHECK_UPPER_WORD] = bool_word(state.prev_check_upper);
        region[PREV_CHECK_LOWER_WORD] = bool_word(state.prev_check_lower);
        region[PREV_WHEN_CONDITION_WORD] = bool_word(state.prev_when_condition);
        region[PREV_T_WORD] = ctx.numeric.state_bits(PREV_T_WORD, ctx.t());
    }
}

impl Block for IntegerStage {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Integers.Stage",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Integer],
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
        STATE_LEN
    }

    /// The state contract of `state_contract_stage.rs`: the eight words against one another and
    /// against `n`, `holdDuration` and `pre_y_start` ("Restored state" above).
    fn validate_state(&self, region: &[u64], _state_t: f64, prev_t: f64) -> Result<(), String> {
        crate::state_contract_stage::validate_integer_stage(region, prev_t, self)
    }

    fn init_state(&self, region: &mut [u64], _params: &ParamTable) {
        region[Y_WORD] = i64_word(self.pre_y_start);
        region[T_NEXT_WORD] = self.hold_duration.to_bits();
        region[UPPER_THRESHOLD_WORD] = 0.0f64.to_bits();
        region[LOWER_THRESHOLD_WORD] = 0.0f64.to_bits();
        region[PREV_CHECK_UPPER_WORD] = 0;
        region[PREV_CHECK_LOWER_WORD] = 1;
        region[PREV_WHEN_CONDITION_WORD] = 0;
        region[PREV_T_WORD] = PREV_T_UNSET;
    }

    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        // Only a possible rising `when` can change this output. Initial and settled
        // checks that solely determine the continuation belong to the update pass.
        let pre = self.stored_or_initial(ctx, region);
        let mut y = pre.y;
        if self.emission_deadline(ctx.numeric, region, pre, ctx.t()) == Some(true) {
            let u = ctx.real_input(inputs, 0);
            if stage_check(
                ctx.numeric,
                pre.prev_check_upper,
                u,
                pre.upper_threshold,
                self.h,
            ) || !stage_check(
                ctx.numeric,
                pre.prev_check_lower,
                u,
                pre.lower_threshold,
                self.h,
            ) {
                y = self.stage_for_u(u);
            }
        }
        emit(0, Value::Integer(y));
    }

    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let next = self.next_state(ctx, inputs, region);
        Self::write_state(next, ctx, region);
    }
}
