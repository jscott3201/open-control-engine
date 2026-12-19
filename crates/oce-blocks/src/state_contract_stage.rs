//! The state contract of `CDL.Integers.Stage` (`docs/design/stage-settled-state.md`, section 5):
//! which seven-word regions a restore accepts, judged word against word and against the
//! instance's own parameters (`n`, `holdDuration`, `pre_y_start`); why every region the block
//! writes passes but one class, which a ruling refuses; and what a region that passes can do.
//!
//! The words are `y`, `tNext`, the upper and lower thresholds, `pre(checkUpper)`,
//! `pre(checkLower)` and the stored `when` condition. The previous time is not a word: the
//! restore supplies the engine's own previous accepted time (issue #1164), written `prev_t` below.

use alloc::string::String;

use crate::integers_stage::{IntegerStage, threshold, when_condition};
use crate::state_contract::{bool_word, expect_len, finite};

/// Validate a `CDL.Integers.Stage` region after a completed frame at `prev_t` (a finite time)
/// against the instance `stage`. Never panics.
///
/// # What a region must satisfy
///
/// Write `N = max(n, 1)` (the stage count the block computes with), `thr(k)` for
/// `(k - 1) as f64 / N as f64` (the block's `threshold(k, N)`), `hold` for `holdDuration`, and
/// say the hold *moves* `x` when `x + hold != x` in `f64`.
///
/// 1. **Domains.** Seven words; `tNext` finite or `+inf`; both thresholds finite; Boolean check
///    and condition words.
/// 2. **The condition word is derived:** `word 6 == (reached(prev_t, word 1) and (word 4 or not
///    word 5))`, where `reached(t, tNext)` is the dwell-expiry rule for this hold,
///    `dwell_reached(t, tNext, hold, t)`: `t >= tNext`, or `tNext - t` within the tolerance
///    (issue #883, `docs/design/dwell-expiry-tolerance.md`; at most `hold / 4`, and none for a
///    hold that is not positive and finite).
/// 3. **Word 6 is true only where the hold cannot move `tNext`:** if word 6 is true and
///    `hold > 0`, then `tNext + hold == tNext`.
/// 4. **No positive-hold latch.** Refuse the remaining true conditions for positive holds,
///    even at their own deadline, of either sign (issue #1051). Unlike check 3 this can
///    refuse genuine states. See `docs/design/restored-clock.md`.
/// 5. **`tNext` is at most one hold after the previous time:** `tNext <= prev_t + hold`.
/// 6. **The stage and its thresholds are a triple the block assigns:** `(y, upper, lower)` is
///    `(pre_y_start, +0, +0)`; or `(y, thr(y + 1), thr(y))` for `y` in `1..N`, or
///    `(N, thr(N), thr(N))`; or `(0, +0, thr(k))` for some `k` in `1..=N`. Bit for bit.
///
/// # Which regions the block writes pass
///
/// By induction over frames: the region the first frame writes passes checks 1 to 3, 5 and 6,
/// and a frame at `t` writes a region that passes them from any region that passes them. Frame
/// times are finite and never go back (the frame driver refuses a regression; a restore sets
/// the previous time to `prev_t`), and a repeated time is a frame like any other. So every region
/// the block writes passes those five checks, whether it ran from its first frame or from a
/// restored region this function accepted, except at a NaN or `-inf` hold, which only a direct
/// construction holds (the loader and the blob decoder refuse a non-finite one), or a negative
/// hold whose sum with a frame time overflows to `-inf` (a blob's `-f64::MAX`, which it
/// executes as written, at a frame at `-1e300`). Both write a `tNext` that check 1 refuses.
/// Check 2 is `docs/design/stage-settled-state.md` section 5's equality; the others read the
/// parameters:
///
/// - **Check 3.** A frame stores word 6 true in three ways. The first frame stores
///   `reached(t, t + hold) and …` with `tNext = t + hold`; a firing frame stores its settled
///   condition, `reached(t, t + hold) and …`, with the same `tNext`. For `hold > 0` rounding is
///   monotone, so `tNext >= t`. If `tNext != t` then `tNext - t >= hold / 2`: `tNext` was chosen
///   over its upper neighbour, so `hold <= (tNext - t) + s / 2` with `s` the gap above `tNext`,
///   and `s <= 2 * (tNext - t)` (design note, section 2.3). That exceeds the tolerance, which is
///   at most `fl(hold / 4) < hold / 2` (subnormals included; the difference of two distinct `f64`
///   is never 0), so `reached` is false. Hence a true stored condition means `tNext == t`, so
///   `tNext + hold == t + hold == tNext`. The cap is `hold / 4` for this step: at `hold / 2` the
///   tie `t = 1 - 2^-53`, `hold = 2^-52` gave `tNext - t == hold / 2` and a true condition where
///   the hold moved `tNext`. A frame that does not fire stores a true condition only
///   over a true stored one (a true condition over a false one fires) and keeps `tNext`, so the
///   region it started from carries the property. At `hold = 0`, or at one too small to move
///   `tNext` (`1e-300` at any `tNext` of ordinary size), the check asks nothing: there the block
///   can latch, as `Stage.mo` does. A negative hold, which only a blob or a direct construction
///   can carry, stores word 6 true with `tNext + hold != tNext`; the check asks nothing there
///   either. The same argument gives the fact check 4 rests on. **(L)** In a region the block
///   writes with word 6 true and `hold > 0`, word 6 has been true at every frame since the one
///   that last wrote `tNext`, and `tNext` is that frame's time `s`, which the hold cannot move:
///   the first frame's time, or the last firing's.
/// - **Check 4.** By (L), this refuses exactly the block-written positive-hold states
///   still latched since initialization or a firing. No such latch can now be imported.
///   Raw calls bypassing frame admission can still create one. A middle stage can recover if its checks
///   reach upper false and lower true; equal thresholds at the top can keep it stuck.
/// - **Check 5.** The first frame and a firing frame at `t` write `tNext = t + hold`, and the
///   engine's previous time becomes `t`: the bound, by the same expression. A frame that does not
///   fire keeps `tNext`, and the previous time moves to its `t`, at or after the earlier one;
///   rounding is monotone, so the old bound is at most the new one. A NaN bound refuses. Near
///   the largest times `prev_t + hold` can round to `+inf`; the check then accepts any `tNext`,
///   `+inf` included, and the block stores `+inf` there itself. No sum panics.
/// - **Check 6.** The first frame writes `(pre_y_start, +0, +0)` and a frame that does not fire
///   changes none of the three words. A firing frame assigns `y` from the stage search, which
///   answers in `0..=N`, the upper threshold `thr(N)` at `y = N` and `thr(y + 1)` below it
///   (`thr(1) = +0` at `y = 0`), and the lower threshold `thr(y)`, or at `y = 0` the lower
///   threshold it found: by induction `+0 = thr(1)` or `thr(k)` of an earlier stage. Check 6
///   reads neither the hold nor `h`, so it holds for every parameter value.
///
/// At either sign, rounding returns the deadline when the hold is less than half the
/// spacing toward positive infinity, or exactly half with even significand. At a one-second
/// hold this includes `2^53` and `-(2^53 + 4)` but not `-2^53` or `-(2^53 + 2)`.
/// An infinite deadline cannot satisfy check 2 with word 6 true at a finite time.
///
/// # Liveness
///
/// Take `hold > 0` and `0 <= h <= 0.5`, the loader's domain, and a region that passes, whose
/// previous time the hold moves to an admissible `t1 = prev_t + hold`. Word 6 is false
/// by checks 3 and 4. The frame at `t1` fires: `t1 >= tNext` by check 5, and input 2
/// makes the upper check true (both thresholds are in `[0, 1]` by check 6), or at stage
/// `N` input -1 makes the lower check false. Either moves `y`. This is an existence
/// argument, not a guarantee for arbitrary inputs or clocks.
///
/// # What a region that passes can still do
///
/// The input is not stored, and neither is the time of the last firing, so these cannot be told
/// from a region a run writes:
///
/// - With word 6 false, `tNext` anywhere up to one hold after `prev_t`, the past included: a run
///   that started earlier writes it. The next change can then come sooner than `holdDuration`
///   after the last one before the restore, once; the firing it takes sets `tNext` from its own
///   time.
/// - Any stage in `0..=n` with the thresholds that stage is assigned, `pre_y_start` with both
///   thresholds 0, or stage 0 with any stage's lower threshold. It is emitted until the next
///   firing, which comes at the first frame at or after `tNext` at which `u` has left that
///   stage's hysteresis band.
/// - The check words in any pair word 6 agrees with: a wrong pair shifts the next firing by as
///   long as `u` stays inside a hysteresis band.
/// - A zero hold still permits the source's own latch.
pub(crate) fn validate_integer_stage(
    region: &[u64],
    prev_t: f64,
    stage: &IntegerStage,
) -> Result<(), String> {
    expect_len(region, 7)?;
    let t_next = f64::from_bits(region[1]);
    if t_next.is_nan() || t_next == f64::NEG_INFINITY {
        return Err("next-event time must be finite or positive infinity".into());
    }
    finite(region, 2, "upper threshold")?;
    finite(region, 3, "lower threshold")?;
    bool_word(region, 4)?;
    bool_word(region, 5)?;
    bool_word(region, 6)?;
    // Every update stores the condition of its own time, `tNext` and checks (in a firing frame,
    // the settled evaluation's: docs/design/stage-settled-state.md), so word 6 is a function of
    // words 1, 4 and 5 and the previous time.
    let hold = stage.hold_duration;
    let condition = when_condition(
        prev_t,
        t_next,
        region[4] == 1,
        region[5] == 1,
        hold,
        crate::numeric::Probe::default(),
    );
    if (region[6] == 1) != condition {
        return Err("when-condition word differs from the condition of its time, next-event and check words".into());
    }
    if region[6] == 1 && hold > 0.0 {
        if t_next + hold != t_next {
            return Err(
                "when-condition word is true where the hold moves the next-event time".into(),
            );
        }
        return Err("when-condition word is true where the positive hold cannot advance the next-event time".into());
    }
    let latest = prev_t + hold;
    if latest.is_nan() || t_next > latest {
        return Err("next-event time is more than one hold after the previous time".into());
    }
    stage_and_thresholds(region, stage)
}

/// Check 6 of [`validate_integer_stage`]: words 0, 2 and 3 are a triple the block assigns.
fn stage_and_thresholds(region: &[u64], stage: &IntegerStage) -> Result<(), String> {
    let n = stage.safe_n();
    let y = region[0].cast_signed();
    let (upper, lower) = (region[2], region[3]);
    let zero = 0.0_f64.to_bits();
    // Before the first firing, `pre_y_start` (in range or not) with the initial thresholds.
    if y == stage.pre_y_start && upper == zero && lower == zero {
        return Ok(());
    }
    if !(0..=n).contains(&y) {
        return Err("stage word is neither pre_y_start nor a stage in 0..=n".into());
    }
    let assigned = if y == 0 {
        // A firing to 0 assigns `thr(1)` above and keeps the lower threshold it found.
        upper == threshold(1, n).to_bits() && is_stage_threshold(lower, n)
    } else {
        // `y < n` here keeps `y + 1` in range.
        let above = if y == n { n } else { y + 1 };
        upper == threshold(above, n).to_bits() && lower == threshold(y, n).to_bits()
    };
    if assigned {
        Ok(())
    } else {
        Err("thresholds are not the ones the block assigns with the stage word".into())
    }
}

/// Whether `bits` is `thr(k)` for some `k` in `1..=n` (`n >= 1`), bit for bit.
///
/// `thr(k)` is non-decreasing in `k` (the integer-to-`f64` conversion and division by a
/// positive divisor are both monotone), so the smallest `k` with `thr(k) >= value` is the only
/// candidate: a `thr(j)` equal to `value` has `k <= j`, so `value <= thr(k) <= thr(j) = value`.
/// Equal `f64` values differ in bits only as `+0` and `-0`, and `thr` never answers `-0`, so the
/// bit comparison is exact. A binary search finds that `k` in at most 63 steps, with no
/// overflow (`lo + (hi - lo) / 2`).
fn is_stage_threshold(bits: u64, n: i64) -> bool {
    let value = f64::from_bits(bits);
    if value > threshold(n, n) {
        return false;
    }
    let (mut lo, mut hi) = (1_i64, n);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if threshold(mid, n) >= value {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    threshold(lo, n).to_bits() == bits
}
