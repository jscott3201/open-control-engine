//! The state contract of `CDL.Integers.Stage` (`docs/design/stage-settled-state.md`, section 5):
//! which eight-word regions a restore accepts, judged word against word and against the
//! instance's own parameters (`n`, `holdDuration`, `pre_y_start`), and why every region the block
//! writes passes.
//!
//! The words are `y`, `tNext`, the upper and lower thresholds, `pre(checkUpper)`,
//! `pre(checkLower)`, the stored `when` condition and the previous time.

use alloc::string::String;

use crate::integers_stage::{IntegerStage, threshold, when_condition};
use crate::state_contract::{bool_word, expect_len, finite, prev_word};

/// Validate a `CDL.Integers.Stage` region after a completed frame at `prev_t` (a finite time)
/// against the instance `stage`. Never panics.
///
/// # What a region must satisfy
///
/// Write `N = max(n, 1)` (the stage count the block computes with) and `thr(k)` for
/// `(k - 1) as f64 / N as f64`, the block's `threshold(k, N)`.
///
/// 1. **Domains.** Eight words; `tNext` finite or `+inf`; both thresholds finite; Boolean check
///    and condition words; word 7 equal to the previous time.
/// 2. **The condition word is derived:** `word 6 == (word 7 >= word 1 and (word 4 or not word
///    5))`.
/// 3. **Word 6 is true only where the hold cannot move the clock:** if word 6 is true and
///    `holdDuration > 0`, then `tNext + holdDuration == tNext`.
/// 4. **`tNext` is at most one hold after the stored time:** `tNext <= word 7 + holdDuration`.
/// 5. **The stage and its thresholds are a triple the block assigns:** `(y, upper, lower)` is
///    `(pre_y_start, +0, +0)`; or `(y, thr(y + 1), thr(y))` for `y` in `1..N`, or
///    `(N, thr(N), thr(N))`; or `(0, +0, thr(k))` for some `k` in `1..=N`. Bit for bit.
///
/// # Why every region the block writes passes
///
/// By induction over frames: the region the first frame writes passes, and a frame at `t`
/// writes a passing region from any passing one. Frame times are finite and never go back (the
/// frame driver refuses a regression; a restore sets the previous time to word 7), and a
/// repeated time is a frame like any other. So every region the block writes passes, whether
/// it ran from its first frame or from a restored region this function accepted. Check 2 is
/// `docs/design/stage-settled-state.md` section 5's equality; checks 3 to 5 read the
/// parameters:
///
/// - **Check 3.** A frame stores word 6 true in three ways. The first frame stores
///   `t >= t + holdDuration and …` with `tNext = t + holdDuration`; a firing frame stores its
///   settled condition, `t >= t + holdDuration and …`, with the same `tNext`. For
///   `holdDuration > 0` rounding is monotone, so `t + holdDuration >= t`, and with
///   `t >= t + holdDuration` that makes `tNext == t`, so `tNext + holdDuration == t +
///   holdDuration == tNext`. A frame that does not fire stores a true condition only over a true
///   stored one (a true condition over a false one fires) and keeps `tNext`, so the region it
///   started from carries the property. At `holdDuration = 0`, or at one too small to move
///   `tNext` (`1e-300` at any `tNext` of ordinary size), the check asks nothing: there the block
///   can latch, as `Stage.mo` does. A negative hold, which only a blob or a direct construction
///   can carry, stores word 6 true with `tNext + holdDuration != tNext`; the check asks nothing
///   there either, so it holds for every hold.
/// - **Check 4.** The first frame and a firing frame at `t` write `tNext = t + holdDuration` and
///   word 7 `= t`: the bound, by the same expression. A frame that does not fire keeps `tNext`
///   and writes word 7 `= t` at or after the stored word 7; rounding is monotone, so the old
///   bound is at most the new one. That holds for every hold but NaN, where the block's `tNext`
///   is NaN and check 1 refuses it, so a NaN bound refuses. Near the largest times
///   `word 7 + holdDuration` can round to `+inf`; the check then accepts any `tNext`, and the
///   block stores `+inf` there itself. No sum panics.
/// - **Check 5.** The first frame writes `(pre_y_start, +0, +0)` and a frame that does not fire
///   changes none of the three words. A firing frame assigns `y` from the stage search, which
///   answers in `0..=N`, the upper threshold `thr(N)` at `y = N` and `thr(y + 1)` below it
///   (`thr(1) = +0` at `y = 0`), and the lower threshold `thr(y)`, or at `y = 0` the lower
///   threshold it found: by induction `+0 = thr(1)` or `thr(k)` of an earlier stage. Check 5
///   reads neither the hold nor `h`, so it holds for every parameter value.
///
/// # What a region that passes can still do
///
/// The input is not stored, and neither is the time of the last firing, so these cannot be told
/// from a region a run writes:
///
/// - `tNext` anywhere up to one hold after word 7, the past included: a run that started
///   earlier writes it. The next change can then come sooner than `holdDuration` after the last
///   one before the restore, once; the firing it takes sets `tNext` from its own time.
/// - Any stage in `0..=n` with the thresholds that stage is assigned, `pre_y_start` with both
///   thresholds 0, or stage 0 with any stage's lower threshold. It is emitted until the next
///   firing, which comes at the first frame at or after `tNext` at which `u` has left that
///   stage's hysteresis band.
/// - The check words in any pair word 6 agrees with: a wrong pair shifts the next firing by as
///   long as `u` stays inside a hysteresis band.
/// - Word 6 true at a hold that cannot move the clock: the block's own latch, entered where the
///   block might not have entered it.
pub(crate) fn validate_integer_stage(
    region: &[u64],
    prev_t: f64,
    stage: &IntegerStage,
) -> Result<(), String> {
    expect_len(region, 8)?;
    let t_next = f64::from_bits(region[1]);
    if t_next.is_nan() || t_next == f64::NEG_INFINITY {
        return Err("next-event time must be finite or positive infinity".into());
    }
    finite(region, 2, "upper threshold")?;
    finite(region, 3, "lower threshold")?;
    bool_word(region, 4)?;
    bool_word(region, 5)?;
    bool_word(region, 6)?;
    prev_word(region, 7, prev_t)?;
    // Every update stores the condition of its own time, `tNext` and checks (in a firing frame,
    // the settled evaluation's: docs/design/stage-settled-state.md), so word 6 is a function of
    // words 1, 4, 5 and 7.
    let condition = when_condition(prev_t, t_next, region[4] == 1, region[5] == 1);
    if (region[6] == 1) != condition {
        return Err("when-condition word differs from the condition of its time, next-event and check words".into());
    }
    let hold = stage.hold_duration;
    if region[6] == 1 && hold > 0.0 && t_next + hold != t_next {
        return Err("when-condition word is true where the hold moves the next-event time".into());
    }
    let latest = prev_t + hold;
    if latest.is_nan() || t_next > latest {
        return Err("next-event time is more than one hold after the previous time".into());
    }
    stage_and_thresholds(region, stage)
}

/// Check 5 of [`validate_integer_stage`]: words 0, 2 and 3 are a triple the block assigns.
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
