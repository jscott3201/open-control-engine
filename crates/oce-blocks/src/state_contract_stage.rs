//! The state contract of `CDL.Integers.Stage` (`docs/design/stage-settled-state.md`, section 5):
//! which eight-word regions a restore accepts, judged word against word and against the
//! instance's own parameters (`n`, `holdDuration`, `pre_y_start`); why every region the block
//! writes passes but one class, which a ruling refuses; and what a region that passes can do.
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
/// Write `N = max(n, 1)` (the stage count the block computes with), `thr(k)` for
/// `(k - 1) as f64 / N as f64` (the block's `threshold(k, N)`), `hold` for `holdDuration`, and
/// say the hold *moves* `x` when `x + hold != x` in `f64`.
///
/// 1. **Domains.** Eight words; `tNext` finite or `+inf`; both thresholds finite; Boolean check
///    and condition words; word 7 equal to the previous time.
/// 2. **The condition word is derived:** `word 6 == (reached(word 7, word 1) and (word 4 or not
///    word 5))`, where `reached(t, tNext)` is the dwell-expiry rule for this hold,
///    `dwell_reached(t, tNext, hold, t)`: `t >= tNext`, or `tNext - t` within the tolerance
///    (issue #883, `docs/design/dwell-expiry-tolerance.md`; at most `hold / 4`, and none for a
///    hold that is not positive and finite).
/// 3. **Word 6 is true only where the hold cannot move `tNext`:** if word 6 is true and
///    `hold > 0`, then `tNext + hold == tNext`.
/// 4. **Word 6 is not true behind a far-past `tNext` at a time the hold moves:** if word 6 is
///    true and `hold > 0`, then not all three of `tNext < 0`, `tNext < word 7` and
///    `word 7 + hold != word 7`. This is the one check that is not sound: it refuses one class
///    of region the block writes, by the owner's ruling of 2026-12-03 on issue #892 (below).
/// 5. **`tNext` is at most one hold after the stored time:** `tNext <= word 7 + hold`.
/// 6. **The stage and its thresholds are a triple the block assigns:** `(y, upper, lower)` is
///    `(pre_y_start, +0, +0)`; or `(y, thr(y + 1), thr(y))` for `y` in `1..N`, or
///    `(N, thr(N), thr(N))`; or `(0, +0, thr(k))` for some `k` in `1..=N`. Bit for bit.
///
/// # Which regions the block writes pass
///
/// By induction over frames: the region the first frame writes passes checks 1 to 3, 5 and 6,
/// and a frame at `t` writes a region that passes them from any region that passes them. Frame
/// times are finite and never go back (the frame driver refuses a regression; a restore sets
/// the previous time to word 7), and a repeated time is a frame like any other. So every region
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
///   the first frame's time, or the last firing's. In a run from a restored region that has not
///   fired since, `tNext` and the true word 6 are the restored region's.
/// - **Check 4.** By (L), a region the block writes is refused by check 4 exactly when word 6 is
///   true, `hold > 0`, `s = tNext < 0`, and the hold moves the stored time (`tNext < word 7`
///   then follows: word 7 is at or after `s`, and the hold does not move `s`). That is a run
///   that started or fired at a negative time `s` the hold cannot move, latched there, and
///   later stood at a time the hold moves, with its condition true throughout. From a restored
///   region, check 4 accepted the region, so its stored time was one the hold cannot move: the
///   same latch, restored. Nothing else the block writes is refused: a run whose first frame is
///   at or after 0 writes only `tNext = t + hold > 0`, and a run that never stood at a negative
///   time the hold cannot move never stores word 6 true at a negative `tNext` (check 3's
///   argument). The class and its bound are the next section.
/// - **Check 5.** The first frame and a firing frame at `t` write `tNext = t + hold` and
///   word 7 `= t`: the bound, by the same expression. A frame that does not fire keeps `tNext`
///   and writes word 7 `= t` at or after the stored word 7; rounding is monotone, so the old
///   bound is at most the new one. A NaN bound refuses. Near the largest times `word 7 + hold`
///   can round to `+inf`; the check then accepts any `tNext`, `+inf` included, and the block
///   stores `+inf` there itself. No sum panics.
/// - **Check 6.** The first frame writes `(pre_y_start, +0, +0)` and a frame that does not fire
///   changes none of the three words. A firing frame assigns `y` from the stage search, which
///   answers in `0..=N`, the upper threshold `thr(N)` at `y = N` and `thr(y + 1)` below it
///   (`thr(1) = +0` at `y = 0`), and the lower threshold `thr(y)`, or at `y = 0` the lower
///   threshold it found: by induction `+0 = thr(1)` or `thr(k)` of an earlier stage. Check 6
///   reads neither the hold nor `h`, so it holds for every parameter value.
///
/// # The class check 4 refuses, and its bound
///
/// The latch time `s` is negative and the hold cannot move it. The exact sum `s + hold` lies
/// `hold` toward zero from `s`, and rounds back to `s` only if `hold` is at most half the gap
/// from `|s|` to the next smaller `f64` (exactly half with an even significand). With `|s|` in
/// `[2^e, 2^(e+1))` that gap is `2^(e-52)`, or `2^(e-53)` at `|s| = 2^e` (at the smallest
/// normal and below it is `2^-1074`, which every positive hold crosses, so no such `s` stays
/// in place). So `hold <= 2^(e-53)`, with `hold <= 2^(e-54)` at `|s| = 2^e`, and in both cases
/// **`|s| > hold * 2^53`**. Conversely
/// the hold cannot move any `x`, of either sign, with `|x| >= hold * 2^54`, so it moves the
/// stored time only if `|word 7| < hold * 2^54`. Worked examples:
///
/// - **`hold = 1 s`.** The hold cannot move `-(2^53 + 4k)` s for `k >= 1` (the sum is a tie,
///   rounded to the even significand) nor any time at or before `-2^54` s; it moves `-2^53` and
///   `-(2^53 + 2)` s, and every time of magnitude below `2^53` s. So a run must start or fire at
///   or before about `-9.007e15` s, some 285 million years before time 0, latch there, and later
///   stand at an ordinary time.
/// - **`hold = 1e-9 s`.** Not a power of two, so there are no ties: the hold cannot move a
///   negative `s` exactly when `|s| > 2^24` s, and moves every time of magnitude below `2^24` s.
///   A run that starts or fires more than 16,777,216 s (about 194 days) before time 0, latches,
///   and later stands within about 194 days of time 0 is refused there. For `2^-30` s the edge
///   is `-(2^23 + 2^-28)` s, about 97 days.
///
/// The block itself is latched in such a run, as at every time the hold cannot move: it fires
/// again only if the input brings the checks to upper false and lower true, which never
/// happens where the upper threshold is not above the lower (Liveness, below).
///
/// # Liveness
///
/// Take `hold > 0` and `0 <= h <= 0.5`, the loader's domain, and a region that passes, whose
/// stored time the hold moves to a finite time `t1 = word 7 + hold`. If word 6 is false, the
/// frame at `t1` fires: `t1 >= tNext` by check 5, and the input 2 makes the upper check true
/// (both thresholds are in `[0, 1]` by check 6), or at stage `N` the input -1 makes the lower
/// check false, and either moves `y`. If word 6 is true, checks 3 and 4 leave one case. Check 3
/// leaves `tNext` in place, which rules out `tNext == word 7` (the hold moves word 7) and
/// either zero; check 2 puts `tNext` at or before word 7, so before it (under the expiry rule a
/// true word 6 also allows `0 < tNext - word 7 <= hold / 4`, which check 3 excludes: the hold
/// is then at most half the gap from `tNext` to its upper neighbour, while word 7, a different
/// `f64` below `tNext`, is at least the gap to the lower neighbour away, itself at least half
/// the upper one, so `tNext - word 7 >= hold`); and check 4 rules out a negative `tNext`. Of two positive times the hold cannot move the smaller and moves the
/// larger only if they share a binade and the hold is exactly half an ulp of both, with
/// `tNext`'s significand even and word 7's odd. That is the block's own tie latch (hold 1 s at
/// `2^53`, then a frame at `2^53 + 2`): its `tNext` is at least `hold * 2^53`, a time the
/// block reaches latched on its own, and `t1` rounds to an even significand, which the hold
/// cannot move. Like every latch, it fires again only once the input brings the checks to
/// upper false and lower true, and from a latched state (whose stored checks are not that
/// pair) only an upper threshold above the lower admits such an input: never at stage 0, at
/// the top stage or before the first firing, nor, for `n` above about `2^53`, at a middle
/// stage whose two thresholds round to the same `f64` (`n = 2^60`, `y = 2^55`).
///
/// The argument asks nothing of the other regions, each for its reason: a hold of 0 (the block
/// latches at every time, as `Stage.mo` does), a negative hold (only a blob or a direct
/// construction carries one), a stored time the hold cannot move (of magnitude at least
/// `hold * 2^53`, where `t1` is word 7 itself and the block, once it fires, latches on its
/// own; a latch there that the host carries to a time the hold moves is the freeze the last
/// section discloses), and a `t1` past the frame driver's bound on `|t|` (`f64::MAX / 4`, so
/// no later frame exists). `integers_stage_state_closure_tests.rs` probes every accepted
/// region it draws or writes.
///
/// # What a region that passes can still do
///
/// The input is not stored, and neither is the time of the last firing, so these cannot be told
/// from a region a run writes:
///
/// - With word 6 false, `tNext` anywhere up to one hold after word 7, the past included: a run
///   that started earlier writes it. The next change can then come sooner than `holdDuration`
///   after the last one before the restore, once; the firing it takes sets `tNext` from its own
///   time.
/// - Any stage in `0..=n` with the thresholds that stage is assigned, `pre_y_start` with both
///   thresholds 0, or stage 0 with any stage's lower threshold. It is emitted until the next
///   firing, which comes at the first frame at or after `tNext` at which `u` has left that
///   stage's hysteresis band.
/// - The check words in any pair word 6 agrees with: a wrong pair shifts the next firing by as
///   long as `u` stays inside a hysteresis band.
/// - Word 6 true at a stored time the hold cannot move (at a hold of 0, at every time), or at a
///   positive `tNext` the hold cannot move and a stored time in its binade at which the hold is
///   exactly half an ulp of both, `tNext`'s significand even and word 7's odd (Liveness, above):
///   the block's own latch, entered where the block might not have entered it.
/// - That latch carried by the host to a time the hold moves. A snapshot whose own clock (word
///   7) is a time the hold cannot move, with word 6 true, passes every check, as the block's own
///   latch at its own time must: a run at `-1e300` s with `n = 2` and a 1 s hold writes
///   `[2, -1e300, 0.5, 0.5, 1, 1, 1, -1e300]`. The restore bounds only the clock's magnitude,
///   and the frame driver takes a later frame at an ordinary time. From then the block stays
///   latched, for good wherever the upper threshold is not above the lower (at the top stage
///   here), and check 4 refuses every later capture. It takes a host that restores a snapshot
///   whose clock is that far from the present; the clock and a snapshot's authenticity are the
///   host's (`docs/host-responsibilities.md`). `oce-api`'s `stage_settled_state.rs` pins it.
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
    if region[6] == 1 && hold > 0.0 && t_next + hold != t_next {
        return Err("when-condition word is true where the hold moves the next-event time".into());
    }
    // Check 4: the latch a run enters at a negative time the hold cannot move, carried to a
    // time the hold moves. Refused by ruling, though the block writes it (the rustdoc above).
    if region[6] == 1 && hold > 0.0 && t_next < 0.0 && t_next < prev_t && prev_t + hold != prev_t {
        return Err(
            "when-condition word is true at a negative next-event time behind a previous time the hold moves"
                .into(),
        );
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
