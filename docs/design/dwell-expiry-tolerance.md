# One tolerant expiry rule for the dwell-time classes

**Design note, written before any code (issue #883).** The owner ruled on 2026-12-04, on the
evidence posted on issue #883: the exact expiry comparison is retired for the dwell-time family,
which takes **one two-term tolerance**; the note covers nine classes, **case by case**, and each
adopts the rule unless its Modelica source shows its comparison is not a minimum-dwell
comparison; the note comes first as a draft PR and the build follows **before the 0.7.0 tag**,
with no version bump. This note designs within those rulings: the rule and the argument for each
of its parts, the one helper and its arithmetic, the nine classes, `Stage`'s state contract,
the golden generator, the build's change list and what stays unverified until the build. It
leaves **three questions open** for the owner ([questions](#questions-for-the-owner)); the first
is a defect this note found in the cap of the rule as ruled, and the build waits on it. The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until the
build PR changes it.

**What this note supersedes.** In [`Stage` stores its settled state](stage-settled-state.md):
decision 10 ("the expiry comparison stays exact"), the words "(exact, by construction)" in the
accepted limit of decision 12 and section 2.3, and section 2.3's last bullet (a nominal
whole-frame hold that is not one in `f64`). That note is not rewritten; it carries a pointer
here. Its rule, its proof and its other decisions stand.

Paths are repository-relative. `CDL/` abbreviates the vendored
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/`; `blocks/` abbreviates
`crates/oce-blocks/src/`. Line numbers are at `development` `8cda1047`.

## 1. The problem

The dwell-time classes decide that a duration `d` has run by comparing two `f64` values exactly:
`t >= tNext` with `tNext = t_fire + d` (`Stage`), or an elapsed time `>= d` (the others). A host
frame clock whose period is not a power of two (0.1 s) cannot hold its instants exactly, so the
frame a whole-frame duration names often sits one unit in the last place *before* the computed
expiry. The exact comparison is then false there and true one frame later.

Measured through the real blocks (the evidence report on issue #883; a probe drove each class so
that it fires at every expiry, 20,000 frames a case and 150,000 at 600-frame durations, on three
clocks: the nearest `f64` to each instant, `t0 + k * p`, and `p` added `k` times):

| Class, exact comparison, pooled over periods 0.1, 0.2, 0.3, 1/3 s and durations of 1, 3, 10, 600 frames | Late, single-rounded clock, start 0 / 1e6 / 1.7e9 s | Late, summed clock, start 0 / 1e6 / 1.7e9 s |
| --- | --- | --- |
| `Integers.Stage` | 13.3% / 19.7% / 5.4% | 12.8% / 12.6% / 19.3% |
| `Logical.TrueDelay` | 14.0% / 16.8% / 16.8% | 45.4% / 44.6% / 70.7% |
| `Logical.TrueFalseHold` | 44.7% / 48.2% / 44.0% | 38.0% / 37.1% / 63.9% |
| `Logical.Timer` (`passed`) | 14.0% / 16.8% / 16.8% | 45.4% / 44.6% / 70.7% |

- Late is always exactly one frame; nothing fired early, and at 1 s and 0.5 s frames nothing was
  late (0 of 1,493,784 firings).
- At a large time lateness is all or nothing for a case: on a summed 0.1 s clock at 1e6 s,
  `TrueDelay`, `TrueFalseHold` and `Timer` were late at every expiry of every duration.
- The same nine runs of `StageTenthFramePilot` differ from OpenModelica at 184, 315 and 534 of
  1800 frames on the three clocks: three outputs for three ways of writing one 0.1 s clock. The
  184 are `DVG-000017`.
- OpenModelica applies no early tolerance: each of its 790 firings in
  `stage_tenth_frame.firings.csv` comes 1.2e-10 to 2.1e-9 s *after* the `tNext` it answers. It
  is "at the frame" because `canonicalize.py` takes a row within 1e-6 s of a frame as the
  frame's.
- The exact comparison's own guarantee is `t_fire >= fl(t_arm + d)`, which is already up to half
  a unit in the last place of the clock short of the real sum: 9.5e-8 s was measured at 1.7e9 s.

## 2. The rule

A dwell of authored duration `d` has **expired** at a frame when

```text
target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), c * d)
```

or `value >= target`, where `t` is the frame time, `ulp(x)` is the distance from `|x|` to the
next larger `f64`, and `value` and `target` are the class's own pair: `t` and `tNext` for
`Stage`, an elapsed time and `d` for the others ([section 4](#4-the-nine-classes)). This is the
owner's formula of 2026-12-04, `value - target >= -min(1e-9·d + 4·ulp(max(|t|, |target|)), d/2)`,
with the cap written `c * d`. **The ruling has `c = 1/2`; this note finds that value unsound
for `Stage`'s state contract in one tie and asks for `c = 1/4`** ([section
2.3](#23-the-cap), [question 1](#questions-for-the-owner)). Everything else in this note holds
for either value.

A duration that is not positive and finite takes no tolerance: the comparison is the exact one,
as today.

### 2.1 The term proportional to the duration

`1e-9 * d` is the constant the periodic classes use for their sample index (`SAMPLE_INDEX_EPS`
in `blocks/logical.rs` and `blocks/discrete_sampled.rs`). Here it covers a clock whose *rate*
is slightly off. A host that advances time by adding the period rounds once a frame, always the
same way inside a binade, so over `n` frames the clock is off by up to `n` half-units: an error
proportional to the duration, which no fixed number of units covers. Measured: with this term
alone, no firing was late at starts of 0 and 1e6 s on any clock, class or duration.

Alone it is not enough. `1e-9 * d` is below one unit in the last place of 1.7e9 (2.4e-7 s) for
every `d` under 238 s, and at a start of 1.7e9 s this term changed nothing: the late counts
were the exact comparison's. [Host responsibilities](../host-responsibilities.md) names UNIX
epoch seconds as supported model time.

### 2.2 The term in units of the clock, and why four

`4 * ulp(max(|t|, |target|))` covers the representation of the instants themselves, at any
magnitude. Measured: one unit removes every late firing on both single-rounded clocks at all
three starts; a summed clock needs four units up to ten-frame durations and 256 at 600 frames
(which is the rate error of section 2.1, not a rounding). Argued, not run: a frame instant that
is the nearest `f64` to its real value is within half a unit of it; `fl(t_fire + d)` adds half
a unit for the sum and up to half for `d`; so the named frame and the computed expiry are within
two units, or three where the instant is itself a rounded sum `t0 + k * p`, and a binade
boundary between them can double the unit. Four is the smallest power of two above three, and
`4 * ulp` is exact.

The two terms are added, not maximised: the sum bounds the shortening in one expression. With
both, the measurements leave one residue, a summed clock at 1.7e9 s at 600-frame durations
(2,982 late of 4,481,346 firings). That clock runs fast or slow by up to 1.2e-6 of its rate: a
clock error, the host's ([host responsibilities](../host-responsibilities.md)), and outside any
rounding tolerance.

**What it costs.** A dwell can end up to the tolerance sooner than authored when the authored
duration ends within the tolerance *after* a frame: 3 ns on a 3 s dwell near time 0, and
8.6e-7 s measured at 1.7e9 s, where the clock itself resolves 2.4e-7 s. On durations that are
whole frames nothing fires early (0 early in every run). Against a Modelica tool, which fires
at or after `tNext`, the engine leads by at most the tolerance, inside the 1e-6 s window of the
committed comparisons while `d` is under 1000 s and the clock under about 1e9 s.

### 2.3 The cap

Without a cap, a duration of a few units of the clock would lie inside its own tolerance: a
`Stage` whose hold is `3 * ulp(t)` would see `t >= tNext` as already true in the frame that
set `tNext`, and store a true condition where the hold moved `tNext`. Measured: the uncapped
rule fails three more tests than the capped one,
`integers_stage_state_closure_tests::every_accepted_region_ticks_to_an_accepted_one_or_into_the_far_past_latch_and_stays_live`
and both tests of `integers_stage_state_latch_tests`. The cap keeps the family's first property:
**a dwell that has just been armed has not expired**. For the elapsed forms `value` is 0 at
arming and `target - value = d > c * d`. For `Stage` it needs a lemma.

**Lemma.** For finite `t` and `h > 0` with `x = fl(t + h)` finite and `x != t`:
`x - t >= h / 2`. *Argument.* Rounding is monotone, so `x > t`. Let `s` be the gap from `x` to
the next `f64` above it. `x` was chosen over that neighbour, so `t + h <= x + s / 2`, that is
`h <= (x - t) + s / 2`. And `s <= 2 * (x - t)`: `x - t` is at least the gap above `t`; the gap
above `x` equals it while `x` stays in `t`'s binade (or `t` is negative, where gaps shrink
upward), is twice it in the next binade, and beyond that `x > 2t`, so `s <= x * 2^-52` is far
below `x - t`. Hence `h <= 2 * (x - t)`. Equality needs `s = 2 * (x - t)` and a tie that rounds
to `x`.

Equality happens. `t = 1 - 2^-53` (the `f64` below 1), `h = 2^-52`: `t + h` is the midpoint of
1 and `1 + 2^-52`, the tie goes to the even significand, `tNext = 1`, and
`tNext - t = 2^-53 = h / 2`. With `c = 1/2` the tolerance there is
`min(1e-9 * h + 4 * 2^-52, h / 2) = h / 2`, the rule's `<=` is met, and the frame that fired
stores a true condition although the hold moved `tNext` (`tNext + h != tNext`). Check 3 of the
state contract refuses that region ([section 5](#5-the-stage-state-contract)): the block would
write a state it cannot capture. Checked in `f64` arithmetic outside the engine: of 2,000,000
drawn `(t, h)` with `fl(t + h) != t`, the smallest `(tNext - t) / h` was exactly 0.5, 5,010
were inside their own tolerance at `c = 1/2`, and none at `c = 1/4`.

With `c = 1/4` the lemma gives `tNext - t >= h / 2 > h / 4 >= tolerance` for every `h > 0`
(`h / 4` is exact or underflows toward 0, which only tightens it), so **a firing frame's own
`tNext` is never reached unless the hold cannot move the clock at all**, which is today's
latch and no new one. The cap binds only for durations below about 16 units of the clock (4e-15
s near 1 s, 4e-6 s at 1.7e9 s); no measured case is near it. The alternatives, a strict `<` at
the cap or an amended check 3, are in [question 1](#questions-for-the-owner).

## 3. One helper

One function in a new module `blocks/dwell.rs`, used by every adopting class, `no_std`, with no
allocation and no state:

```rust
/// The cap's factor `c` of section 2.3: 1/4 as this note recommends (question 1; ruled 1/2).
const CAP: f64 = 0.25;

/// Whether a dwell of authored duration `duration` has expired: `value` has reached `target`,
/// or is short of it by no more than the tolerance at frame time `t`.
pub(crate) fn dwell_reached(value: f64, target: f64, duration: f64, t: f64) -> bool {
    if value >= target {
        return true;
    }
    if !(duration > 0.0) || duration == f64::INFINITY {
        return false;
    }
    let gap = target - value;
    let scale = if t.abs() > target.abs() { t.abs() } else { target.abs() };
    if !gap.is_finite() || !scale.is_finite() {
        return false;
    }
    let relative = 1e-9 * duration;
    let units = 4.0 * ulp(scale);
    let sum = relative + units;
    let cap = CAP * duration;
    gap <= if sum < cap { sum } else { cap }
}

/// The distance from `|x|` to the next larger `f64`, for finite `x`.
fn ulp(x: f64) -> f64 {
    let exponent = (x.to_bits() >> 52) & 0x7ff;
    if exponent <= 52 {
        f64::from_bits(1 << exponent.saturating_sub(1))
    } else {
        f64::from_bits((exponent - 52) << 52)
    }
}
```

**Arithmetic.** Every operation is an IEEE-754 binary64 comparison, subtraction, addition or
multiplication, each correctly rounded on every target, plus integer shifts on the bit pattern.
There is no division, no library function and no `mul_add`; Rust does not contract `a * b + c`
into a fused operation, and the helper writes the product and the sum as separate statements so
a reader sees that. `4.0 * ulp` and `CAP * duration` multiply by a power of two and are exact
unless they underflow; `1e-9 * duration` rounds once, the sum once, and `gap` once (it is exact
when the two values are within a factor of two of each other). `ulp` reads the exponent field:
for a normal `x` with field `E` the unit is `2^(E - 1075)`, a normal number with field `E - 52`
when `E >= 53` and the subnormal `2^(E - 1) * 2^-1074` when `E <= 52`; for zero and subnormals
(`E = 0`) it is `2^-1074`. Checked outside the engine against `next_up(|x|) - |x|` on 999,495
random bit patterns and the edge values, with no mismatch; it differs from that expression only
at `f64::MAX`, where it stays finite (`2^971`).

| Input | Behaviour | Why |
| --- | --- | --- |
| `value >= target` | Expired. | The exact comparison; the tolerance only ever adds firings. |
| `d = 0`, `d = -0` | Exact. | `!(d > 0)`. `Stage`'s `holdDuration = 0` latches exactly as today and as `Stage.mo` does; `stage-zero-hold` is unchanged. |
| `d < 0` | Exact. | Only a blob or a direct construction carries one for `Stage`; `TrueDelay`, `TrueFalseHold` and `TrueHoldWithReset` clamp to 0 first (`positive_duration`); a negative `Timer` threshold has always passed. |
| `d = NaN` | Exact. | `!(NaN > 0)` is true. |
| `d = +inf` | Exact. | Both terms and the cap would be infinite and every finite gap would pass; a dwell that never ends must not end. |
| `value` or `target` NaN | Not expired. | `value >= target` is false and `gap` is NaN, as the exact comparison answers. |
| `target = +inf` (a `tNext` that overflowed) or `value = -inf` | Not expired. | `gap` is infinite. |
| `t < 0`, `target < 0` | By magnitude. | `ulp` and `scale` use absolute values; the unit is the same on both sides of 0. |
| Subnormal `t`, `target` | Unit `2^-1074`. | `ulp` of a subnormal or of 0. |
| Subnormal `d` | Tolerance `min(4 * ulp, CAP * d)`, 0 at the smallest. | `1e-9 * d` underflows to 0 or a subnormal, correctly rounded; `CAP * d` underflows to 0 for the smallest subnormals, which makes the comparison exact. |
| `scale` at `f64::MAX` | Finite. | `4 * 2^971` is finite. The frame driver refuses times above `f64::MAX / 4`. |

The helper is the only place the constants live. The periodic classes keep their own index
tolerance: they answer a different question ([section 4.3](#43-why-the-periodic-classes-keep-their-own-rule)).

## 4. The nine classes

For each: the engine's comparison, the source's, whether the source's comparison is a
minimum-dwell comparison (does it end a time the class promises to wait at least), and what the
build does. The first four were measured ([section 1](#1-the-problem)); the other five were
read, not run.

| Class | Engine comparison | Source | Minimum dwell? | Adopts |
| --- | --- | --- | --- | --- |
| `Integers.Stage` | `t >= t_next`, `blocks/integers_stage.rs:61`; `tNext = t + holdDuration` | `CDL/Integers/Stage.mo:60`, `when (time >= pre(tNext) and ...)`; `:61` | Yes. `:126`: "it cannot change for at least `holdDuration` seconds". | **Yes.** `value = t`, `target = tNext`, `d = holdDuration`. |
| `Logical.Timer` | `live_y >= self.t` with `y = t - entryTime`, `blocks/logical_timing.rs:65` | `CDL/Logical/Timer.mo:37`, `elsewhen (u and time >= t+pre(entryTime))` | Yes: `passed` says `u` has been true for `t`. | **Yes**, for `passed`. `value = y`, `target = d = t`. |
| `Logical.TrueDelay` | `timer >= delay`, timer a sum of frame steps, `blocks/logical_timing.rs:285` | `CDL/Logical/TrueDelay.mo:43`, `elsewhen time >= pre(t_next)`; `:38`, `t_next=time+delayTime` | Yes: the rising edge is delayed by `delayTime`. | **Yes.** `value = timer`, `target = d = max(delayTime, 0)`. |
| `Logical.TrueFalseHold` | `timer >= required`, `blocks/logical_timing.rs:383` | `CDL/Logical/TrueFalseHold.mo:54` to `:57`, `time >= pre(entryTimeFalse) + falseHoldDuration and time >= pre(entryTimeTrue) + trueHoldDuration` | Yes. `:118`: "holds a `true` or `false` signal for at least a defined time period". | **Yes.** `d` is the hold of the state being left. |
| `Logical.Proof` | `timer >= delay`, `blocks/logical_proof.rs:112` (four delays); `timer_y_now(..) >= threshold`, `:136` | A composite: four `TrueDelay` (`CDL/Logical/Proof.mo:48`, `:57`, `:71`, `:97`) and one `Timer` whose `passed` it reads (`:114`, `:245`) | Yes: it is built from the two classes above. | **Yes**, at both sites, with `d` the `debounce` or the `feedbackDelay + debounce` the block already computes. |
| `Logical.TimerAccumulating` | `live_y >= self.t`, `blocks/logical_timing.rs:182`; at a rising `u`, `self.t <= acc`, `:181` | `CDL/Logical/TimerAccumulating.mo:52`, `elsewhen u and time >= t+pre(entryTime)-pre(yAcc)`; `:50`, `passed=t <= yAcc` | Yes: `:41`, "identical to the ones in ... Timer", on accumulated time. | **Yes, at both.** `value` is the accumulated time, `target = d = t`. [Section 4.1](#41-timeraccumulating-at-a-rising-edge). |
| `Logical.TrueHoldWithReset` | `timer < duration`, `blocks/logical_timing.rs:484` | None vendored: the pinned Buildings does not carry the class (the block's rustdoc). | Yes by its definition: `true` is held for at least `duration`. | **Yes**, as `!dwell_reached(timer, duration, duration, t)`. No source can show otherwise; the two-input interface question in its rustdoc is untouched. |
| `Logical.VariablePulse` | `timer >= min_hold`, `blocks/logical_variable_pulse.rs:170`; cycle window `t >= t_start && t < t_end`, `:197` | The inner `TrueFalseHold`, `CDL/Logical/VariablePulse.mo:63` to `:66`; the inner `Cycle`, `:118` to `:123` | The hold: yes. The window: no. | **The hold adopts** (`d = minTruFalHol` as the block resolves it). **The window does not**: [section 4.2](#42-what-is-excluded-and-why). |
| `Reals.MovingAverage` | `t >= t_start + delta`, `blocks/reals_moving_average.rs:251` | `CDL/Reals/MovingAverage.mo:40`, `when time >= tStart+delta then mode=true` | No. | **No**: [section 4.2](#42-what-is-excluded-and-why), [question 2](#questions-for-the-owner). |

What stays exact inside an adopting class: `Timer` and `TimerAccumulating` compare the
parameter with zero (`t <= 0`, `blocks/logical_timing.rs:64`, `:105`, `:179`, `:222`;
`Timer.mo:28` and `:35`), which reads no time; `TrueDelay` and `Proof` test `delay <= 0.0`
likewise. `Timer.y` and `TimerAccumulating.y` are unchanged, so a model that compares `y` with
a `GreaterThreshold` of its own still compares exactly: the rule is the block's `passed`, not
the elapsed time a model reads.

### 4.1 `TimerAccumulating` at a rising edge

`passed = t <= yAcc` at a rising `u` asks whether the time accumulated over earlier intervals
already reaches the threshold. If `u` was true for exactly the threshold and fell at the frame
that completes it, the source's threshold branch does not fire there (`u` is false), `yAcc`
equals `t` in real numbers, and the next rising edge reports `passed`. The engine's accumulated
sum can sit one unit below `t`, report false at the edge and true one frame later: the same
late landing, at the edge. Both comparisons are the one question, so both adopt. Read from the
source, not run; the build's tests pin it.

### 4.2 What is excluded, and why

- **`VariablePulse`'s cycle window.** `y = (time>=t_sta) and (time<t_end)` with
  `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)` is a pulse train on a lattice
  anchored at `t0`: a frame is inside a window or not, and nothing is held for a minimum time.
  It is the periodic family's question (which lattice cell is this instant in), and the engine
  floors the quotient there without the index tolerance the other periodic classes have. That
  is recorded for a follow-up issue, not changed here ([question 3](#questions-for-the-owner)).
- **`MovingAverage`.** `when time >= tStart+delta then mode=true` is a one-shot switch of the
  divisor, from the elapsed time plus 1e-3 to `delta`, once the first window is full. It ends no
  dwell and promises no minimum time; the output is a Real that the switch changes by a factor
  of about `delta / (delta + 1e-3)`. By the ruling's test it does not adopt. The same late
  landing exists: at a frame period that is not a power of two the switch can come one frame
  after the window fills, and that frame's average is divided by about `delta + 1e-3`. Not
  measured.

### 4.3 Why the periodic classes keep their own rule

`SampleTrigger` and the sampled `Discrete` classes are `sample(t0, period)`: an indexed lattice,
whose origin the source itself rounds to six decimals (`CDL/Logical/Sources/SampleTrigger.mo`,
`CDL/Discrete/Sampler.mo`). Their `1e-9` recovers an integer index and shortens nothing
authored. The dwell classes are chained relations, each expiry computed from the event before
it, and their sources promise a minimum. The OBC specification's CDL page has no text on a
tolerance for time comparisons (a tool-assisted read of the first 100,000 of its 107,789
characters, section 7.16 included; the standard's text was not read), so neither rule is
mandated; both answer "which frame is this instant", for two different constructions of the
instant.

## 5. The `Stage` state contract

`blocks/state_contract_stage.rs` holds the eight words to one another and to the parameters.
The layout and `state_contract_revision` do not change.

- **Check 2, the derived condition, changes.** Today
  `word 6 == (word 7 >= word 1 and (word 4 or not word 5))`. After the build
  `word 6 == (dwell_reached(word 7, word 1, holdDuration, word 7) and (word 4 or not word 5))`:
  `when_condition` takes the hold and calls the helper, in the block and in the validator
  alike, so the equality stays an identity of what every update stores. Measured with the probe:
  a region with word 6 false and `tNext = next_up(1.0)` at `t = 1`, hold 1 s, is refused
  ("when-condition word differs from the condition of its time, next-event and check words").
  So a snapshot of a 0.7.0 development build taken inside the tolerance before an expiry is
  refused after the build; no release wrote one.
- **Check 3 keeps its code; its proof gains one step.** The check: word 6 true and `hold > 0`
  imply `tNext + hold == tNext`. Its proof says a first frame or a firing frame stores
  `t >= t + hold and ...`, and that `t >= fl(t + hold)` with monotone rounding gives
  `tNext == t`. With the helper the stored condition is `dwell_reached(t, tNext, hold, t)`, and
  the step is: *if `tNext != t` then `tNext - t >= hold / 2` (the lemma of section 2.3), which
  exceeds the tolerance `<= hold / 4`, so the helper answers false; hence a true stored
  condition still means `tNext == t`.* The rest of the argument, lemma (L) included, reads as
  written. **At `c = 1/2` this step fails in the tie of section 2.3**, which is question 1.
- **Checks 4, 5 and 6 and the liveness argument are unchanged.** They read `tNext`, word 7 and
  the hold with exact arithmetic of their own, and liveness uses only that a frame at
  `word 7 + hold` reaches `tNext`: the helper answers true wherever the exact comparison does.
  Measured with the probe at `c = 1/2`: the latch and closure tests pass; the one state test
  that fails is check 2's
  (`integers_stage_state_tests::the_condition_and_next_event_words_are_accepted_exactly_where_the_contract_allows`).
  None of them draws the tie; the build adds it.
- **The other eight classes** store result words (`passed`, the held output), but their
  validators take no threshold or duration and recompute no comparison
  (`blocks/state_contract.rs`): no contract change.

**Formats and version.** Nothing changes layout, and every revision stays at 1 (rule 9). The
meaning of `Stage`'s word 6 changes; the workspace is 0.7.0 and untagged, so by rule 10 and the
ruling there is no bump, and a 0.6.0 artefact is already refused by its version. No blob,
content id or parameter changes.

## 6. The golden generator

`tools/golden-gen` restates each class's recurrence without an `oce-blocks` dependency, so it
carries its own copy of the helper (the same text, in its own module) and each oracle calls it
where it compares a dwell today: `integers_stage.rs:260` and `:357`; `logical.rs:60`
(`TimerAccumulating`), `:414` (`Timer`), `:659` (`TrueDelay`), `:699` (`TrueFalseHold`), `:739`
(`TrueHoldWithReset`); `logical_proof.rs:260`; `logical_variable_pulse.rs:161`;
`sequences/cdl_recurrences.rs:39` and `:118`. `reals_moving_average.rs` is left as it is.

**Expected: every golden byte-identical** (46 fixture goldens, 429 provenance goldens). The
tolerance decides only where a value falls short of its target by a rounding, which the exact
comparison would have shown as a firing one frame after the nominal one; this note did not
read every golden's clock to rule that out. Measured for the engine side only: under the rule
the engine passes all 629 tests of `oce-api`'s `facade`, `blob_goldens` and `conformance`
binaries, which compare it with the goldens through the facade; under each of the two terms
alone, `oce-conformance`'s `conformance` binary (337 tests) fails only the two 0.1 s `Stage`
tests of section 7. The generator itself was not run; the build runs it and confirms
`git status --porcelain -- tools/golden-gen/goldens` prints nothing. A golden that moves is a
finding to report on the build PR, not to re-bless silently.

## 7. The build PR's change list

One PR, `Closes #883`, determinism lane.

1. **`blocks/dwell.rs`** (new): the helper, with unit tests for every row of section 3's table,
   the tie of section 2.3, and one unit either side of the tolerance.
2. **The adopting classes:** `blocks/integers_stage.rs` (`when_condition` and its rustdoc: the
   "hold that is not a multiple" and "Restored state" sections), `blocks/state_contract_stage.rs`
   (check 2's text and call, check 3's proof step), `blocks/logical_timing.rs` (`Timer`,
   `TimerAccumulating` at both sites, `TrueDelay`, `TrueFalseHold`, `TrueHoldWithReset`),
   `blocks/logical_proof.rs` (both sites), `blocks/logical_variable_pulse.rs` (the hold only).
3. **`oce-blocks` tests re-pinned** (each fails under the rule today, measured):
   `integers_stage_hold_tests::a_nominal_three_frame_hold_at_tenth_second_frames_waits_a_frame_where_the_sum_lands_late`
   (renamed for what it now shows),
   `integers_stage_hold_tests::holds_one_ulp_either_side_of_the_frame_period`,
   `integers_stage_settled_tests::the_block_stores_what_a_literal_event_iteration_settles_to_on_a_seeded_sweep`
   (its reference iteration takes the helper), and
   `integers_stage_state_tests::the_condition_and_next_event_words_are_accepted_exactly_where_the_contract_allows`.
   New: each adopting class on the three clocks at 0.1 s frames at starts 0, 1e6 and 1.7e9 s,
   firing at the named frame; an authored duration just inside and just outside the tolerance
   after a frame; `TimerAccumulating`'s rising edge; the closure test seeded with the tie.
4. **`oce-conformance`:** `stage_tenth_frame.engine.csv` re-blessed (measured: 195 of its 200
   rows change; `stage_off_grid.engine.csv` keeps digest `150db1ac...`);
   `open_modelica_stage_off_grid.rs` (the six `DVG-000017` rows become `Equal`, the list of
   equal runs grows from 11 to 17,
   `the_engine_equals_openmodelica_or_differs_at_exactly_the_pinned_frames` and
   `registered_runs_name_exactly_the_open_entries_this_file_compares` follow);
   `open_modelica_stage_hold_claim.rs` (its `equations` model takes the helper; re-pinned:
   `an_engine_change_meets_trails_or_leads_openmodelica_at_the_pinned_frames`,
   `at_a_tenth_of_a_second_the_engine_waits_a_frame_where_openmodelica_fires_at_the_named_one`
   (renamed), `every_difference_is_a_hold_off_the_grid_or_the_clock_alone`,
   `the_engine_never_fires_sooner_than_the_hold_after_its_own_last_firing` (the claim becomes
   "never sooner than the hold less the tolerance"), and
   `the_pinned_equations_are_openmodelica_in_continuous_time_and_the_engine_settled_at_each_frame`).
5. **`register.json`:** `DVG-000017` resolved, its engine table kept under another name as
   `DVG-000015`'s was (`stage_tenth_frame.exact_expiry.engine.csv`); `DVG-000016`'s second
   engine evidence takes the new digest and summary, and its disposition takes the reworded
   limit ([question 1](#questions-for-the-owner) does not touch it; the wording is below).
6. **`tools/golden-gen`:** section 6, and a run that leaves the goldens byte-identical.
7. **Docs:** `docs/execution-profile.md` (the `Stage` table's Expiry and State rows, the
   accepted-limit paragraph, the conformance-boundary paragraph on `DVG-000017`, and one new
   section stating the rule for the family), `docs/verification-evidence.md` (the 0.1 s
   section), `TESTING.md` (the open-entry count and the passages that cite issue #883),
   `docs/host-responsibilities.md` (one sentence: a dwell can end up to the tolerance early),
   the comment in `crates/oce-validate/src/rules/stage_hold.rs`, the `holdDuration` vocabulary
   note if its wording says "exact", `CHANGELOG.md` (one entry per behaviour: the rule, the
   resolved entry), and this note's "As landed" paragraph.

**The reworded limit** (ruling 1 says it is rewritten to match; this is the proposed text,
which replaces words the owner ruled on 2026-12-02 and so is the owner's to confirm in review, for
`DVG-000016`'s disposition, the execution profile and the block's rustdoc): "The engine never
changes stage sooner than `holdDuration`, less the expiry tolerance, after its own last change
(the tolerance is at most `1e-9 * holdDuration` plus four units in the last place of the frame
time, beside the rounding of `tNext` itself; `docs/design/dwell-expiry-tolerance.md`). Against a Modelica tool, a hold that is not a
multiple of the frame period gives a different firing sequence; no bound on how far apart the
two are is claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames at a
2.5 s hold on 1 s frames) are observations. A hold that is a multiple of the frame period is the
documented way to follow the tool, at any frame period whose instants the host supplies to
within a unit in the last place."

## Decisions

Where a decision is marked **Owner ruling (2026-12-04)** it is one of the three recorded on
issue #883 that day. The rest are this note's own, and three wait on the
[questions](#questions-for-the-owner).

1. **One two-term tolerance for the family.** *Owner ruling (2026-12-04):* "A dwell expires when
   `value − target >= −min(1e-9·d + 4·ulp(max(|t|, |target|)), d/2)`, where `d` is the authored
   duration. The exact comparison is retired for the family. `DVG-000017` resolves." The cap's
   factor is question 1.
2. **Nine classes, case by case.** *Owner ruling (2026-12-04):* "Each class adopts the one rule
   unless its Modelica source shows it is not a minimum-dwell comparison, and the note gives
   the reason for each class it excludes." Seven adopt in full; `VariablePulse` adopts for its
   hold and not for its cycle window; `MovingAverage` does not (section 4).
3. **Before the 0.7.0 tag, no version bump.** *Owner ruling (2026-12-04).*
4. **A duration that is not positive and finite takes no tolerance** (section 3). `Stage`'s
   zero hold keeps upstream's latches bit for bit.
5. **One helper, one copy of the constants in the engine**, and a second copy in the golden
   generator, which may not depend on the engine (sections 3 and 6).
6. **`ulp` is read from the exponent field**, not computed with `next_up`, so it is finite at
   `f64::MAX` and is integer arithmetic on the bit pattern.
7. **`TimerAccumulating` adopts at its rising edge too** (section 4.1).
8. **`Timer.y` and `TimerAccumulating.y` are not rounded to the threshold.** The rule decides
   `passed`; the elapsed time is reported as computed.
9. **The periodic classes are not touched** (section 4.3).
10. **`DVG-000017`'s engine table is kept** under another name when the entry resolves, as
    `DVG-000015`'s was.

## Questions for the owner

1. **The cap: `d/4` in place of `d/2`.** With the ruled `d/2`, a `Stage` whose hold is exactly
   two units of the clock, firing at the `f64` just below a power of two, stores a true
   condition where the hold moved `tNext` (section 2.3), a state check 3 refuses. *Recommended:*
   `c = 1/4`, which the lemma covers with a strict margin, changes no measured case and keeps
   check 3 as it is. *Alternatives:* keep `d/2` and make the comparison strict where the cap
   binds (two comparison forms in one helper); or keep `d/2` and widen check 3 to accept the
   tie (a new latch, at holds of two units of the clock, to carry through checks 3 and 4 and
   the liveness argument). The build does not start before this is answered.
2. **`MovingAverage`.** Excluded by the ruling's test, since its comparison ends no dwell.
   The late landing exists there too and changes a Real output for one frame by about
   `1e-3 / delta` of its value. *Recommended:* leave it excluded here and file an issue for
   its start-up switch, to be decided with a measurement. *Alternative:* adopt the rule there
   with `d = delta`, in this build.
3. **`VariablePulse`'s cycle window** floors its lattice quotient without the periodic
   classes' index tolerance. Outside this issue's family. *Recommended:* file it as its own
   issue.

## Not verified here

No engine code is in this PR. The measurements of sections 1 and 2 are those of the evidence
report on issue #883, made on one architecture (aarch64 macOS) with a probe that switched the
comparison at run time, on a local branch that is not pushed; the build carries the same cases
as permanent tests. In that probe the cap was `d/2`; `d/4` was checked only in `f64` arithmetic
outside the engine (section 2.3), as was the helper's `ulp`. The five classes of section 4 that
were read (`Proof`, `TimerAccumulating`, `TrueHoldWithReset`, `VariablePulse`, `MovingAverage`)
were not run under the rule. The lemma and the two-to-three-unit bound of section 2.2 are
arguments. The rule was not run through `oce-conformance`'s `conformance` binary in its final
two-term form (its two terms were, separately and as a maximum), nor through `oce-graph`,
`oce-cxf`, `oce-validate`, the leverage crates, the `strict_bits` binary or the separate
`per_block_*` binaries. The golden generator was not run. A second architecture and the
strict-bit cells run in CI on the build PR; until then cross-architecture identity of the helper
rests on its using only correctly rounded basic operations. OpenModelica was not re-run: the
tool side is the committed 0.1 s tables.
