# One tolerant expiry rule for the dwell-time classes

**Design note, written before any code (issue #883).** The owner ruled on 2026-12-04, on the
evidence posted on issue #883: the exact expiry comparison is retired for the dwell-time family,
which takes **one two-term tolerance**; the note covers nine classes, **case by case**, and each
adopts the rule unless its Modelica source shows its comparison is not a minimum-dwell
comparison; the note comes first as a draft PR and the build follows **before the 0.7.0 tag**,
with no version bump. This note designs within those rulings: the rule and the argument for each
of its parts, the one helper and its arithmetic, the nine classes, `Stage`'s state contract,
the golden generator, the build's change list and what stays unverified until the build. Its
first draft left three questions and a reworded limit; the owner ruled on all four the same day
([rulings on this note](#rulings-on-this-note)): **the cap is `d/4`**, not the `d/2` first
ruled, `MovingAverage` and `VariablePulse`'s cycle window stay out (issues #909 and #910), and
the reworded accepted limit is adopted. One narrower question, found in review, was settled as
this note recommended by the lead session, not by an owner ruling
([below](#settled-without-an-owner-ruling)). No question is open and the build waits on nothing.
The [execution profile](../execution-profile.md) is the authority for shipped behaviour.

**As landed (2026-12-04, issue #883).** The rule of section 2 is built as written: one helper
(`blocks/dwell.rs`, `dwell_reached`, cap `d/4`), taken by the eight classes that adopt it, at
the sites of section 4 (the ninth, `Reals.MovingAverage`, remained exact until
[issue #909](#422-the-first-full-moving-average-window-issue-909)), and by `Stage`'s check 2
(`blocks/state_contract_stage.rs`), with no state layout
changed. The golden generator carries its own copy (`tools/golden-gen/src/dwell.rs`) at 22 call
sites for section 6's 19 rows, each oracle keeping its arithmetic form, and the 46 fixture
goldens and 429 provenance goldens came out byte-identical. `stage_tenth_frame.engine.csv` is
re-blessed (195 of 200 rows), all nine runs of the 0.1 s pilot equal OpenModelica on the three
clocks, `DVG-000017` is resolved with the earlier table kept
(`stage_tenth_frame.exact_expiry.engine.csv`), and `DVG-000016` carries the reworded limit.
The execution profile has the family's section ("Dwell expiry"). No test of `Proof`,
`TimerAccumulating`, `TrueHoldWithReset` or `VariablePulse`, in `oce-blocks`,
`oce-conformance` or `oce-api`, pinned a late frame: the tests that moved are `Stage`'s, as
section 7 lists them. Beyond section 7's list, each by the note's own rule:
`integers_stage_state_closure_tests.rs` re-pins its tally of drawn states, because its
generator derives word 6 by the rule and gained a draw one unit before `tNext`;
`open_modelica_stage_hold_claim.rs`'s model takes the comparison as a parameter, so the same
equations under the exact comparison are held to the kept table on every run and clock; the
kept table and the two tests that read it are a module of their own
(`open_modelica_stage_exact_expiry.rs`), and the generator's timing references are too
(`logical_timing.rs`), both for the 700-line cap; three of the generator's oracles that
compared inline are functions now, so a test can drive them;
and the generator's per-row tests use the frame counts at which each arithmetic form is short
at 1.7e9 s (1, 3 and 6 frames for an elapsed time, 2, 4 and 9 for a stored expiry: ten frames
and 600 s are exact there), with the 600 s rows on 0.1 s added from 1e6 s. The residual
of section 2.2 is pinned too: on a clock that adds 0.1 s from 1.7e9 s, all 33 of a run's
600-frame dwells end a frame late (`dwell_frame_clock_tests.rs`).

**Amended (2026-12-06, issue #910).** `VariablePulse`'s cycle window and `Logical.Sources.Pulse`,
which section 4.2 keeps out of the dwell rule, take a rule of their own, ruled by the owner on
2026-12-06: the pulse lattice of [section 4.2.1](#421-the-pulse-lattice-issue-910), the periodic
family's index tolerance `1e-9` plus the dwell rule's four units of the clock, capped at a quarter
of the narrower stretch. One helper (`blocks/pulse_lattice.rs`, `pulse_high`) serves both
classes; the generator carries its own copy (`tools/golden-gen/src/pulse_lattice.rs`). One
golden row moved, two provenance records state the new rule, and two added goldens pin its
clock-unit term, each by owner ruling (section 4.2.1). That amendment left the periodic family’s
sample index unchanged.

**What this note supersedes.** In [`Stage` stores its settled state](stage-settled-state.md):
decision 10 ("the expiry comparison stays exact"); the words "(exact, by construction)" in the
accepted limit of decision 12 and section 2.3; section 2.3's last bullet (a nominal whole-frame
hold that is not one in `f64`); and four statements that now hold only to within the tolerance
of section 2: section 2.3's "two changes of `y` are never closer than `holdDuration`", "the
authored hold rounded up to the frame grid, never down" and "Equipment is not staged faster than
authored", and decision 12's "`y` never changes faster than authored". Each reads, from the
build on, "less the expiry tolerance". That note is not rewritten; it carries a pointer here.
Its rule, its proof and its other decisions stand.

Paths are repository-relative. `CDL/` abbreviates the vendored
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/`; `blocks/` abbreviates
`crates/oce-blocks/src/`. Line numbers are at `development` `8cda1047`.

## 1. The problem

The dwell-time classes decide that a duration `d` has run by comparing two `f64` values exactly:
`t >= tNext` with `tNext = t_fire + d` (`Stage`), or an elapsed time `>= d` (the others). A host
frame clock whose period is not a power of two (0.1 s) cannot hold its instants exactly, so the
frame a whole-frame duration names often sits one unit in the last place *before* the computed
expiry. The exact comparison is then false there and true one frame later.

Measured through the real blocks. A probe (`dwell_expiry_probe_landing_sweep`, on the local
evidence branch `blocks/dwell-expiry-evidence`) drove each class so that it fires at every
expiry, 20,000 frames a case and 150,000 at 600-frame durations, on three clocks: the nearest
`f64` to each instant ("nearest"), `t0 + k * p` rounded ("product"), and `p` added `k` times
("summed"). The evidence report on issue #883 carries the pooled figures; the per-start
percentages below and the per-clock unit counts of section 2.2 are aggregates of that probe's
output table (13,824 rows, with 864 more for the final rule), which is not committed. The build
re-creates the cases as tests.

| Class, exact comparison, pooled over periods 0.1, 0.2, 0.3, 1/3 s and durations of 1, 3, 10, 600 frames | Late, nearest clock, start 0 / 1e6 / 1.7e9 s | Late, summed clock, start 0 / 1e6 / 1.7e9 s |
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
target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)
```

or `value >= target`, where `t` is the frame time, `ulp(x)` is the distance from `|x|` to the
next larger `f64`, and `value` and `target` are the class's own pair: `t` and `tNext` for
`Stage`, an elapsed time and `d` for the others ([section 4](#4-the-nine-classes)). This is the
owner's formula of 2026-12-04, `value - target >= -min(1e-9·d + 4·ulp(max(|t|, |target|)), d/2)`,
with the cap the owner then ruled, on this note, to be `d/4`
([section 2.3](#23-the-cap) has the reason).

A duration that is not positive and finite takes no tolerance: the comparison is the exact one,
as today.

### 2.1 The term proportional to the duration

`1e-9 * d` uses the relative term of the periodic sample index (`RELATIVE` in
`blocks/sample_lattice.rs`). Here it covers a clock whose *rate*
is slightly off. A host that advances time by adding the period rounds once a frame, always the
same way inside a binade, so over `n` frames the clock is off by up to `n` half-units: an error
proportional to the duration, which no fixed number of units covers. Measured: with this term
alone, no firing was late at starts of 0 and 1e6 s on any clock, class or duration.

It also covers the rounding of a timer the block itself sums. `TrueDelay`, `TrueFalseHold`,
`TimerAccumulating`, `TrueHoldWithReset` and the holds inside `Proof` and `VariablePulse` add
one frame step a frame, so over `n = d / period` frames their own sum is off by up to about
`n * d * 2^-53`. That is inside `1e-9 * d` while `n` is under about 9e6 frames (`1e-9 * 2^53`).
A dwell of more frames than that can outrun the term, and then fails the way it does today: one
frame late, never early.

Alone it is not enough. `1e-9 * d` is below one unit in the last place of 1.7e9 (2.4e-7 s) for
every `d` under 238 s, and at a start of 1.7e9 s this term changed nothing: the late counts
were the exact comparison's. [Host responsibilities](../host-responsibilities.md) names UNIX
epoch seconds as supported model time.

### 2.2 The term in units of the clock, and why four

`4 * ulp(max(|t|, |target|))` covers the representation of the instants themselves, at any
magnitude. Measured, in the probe's table (section 1), with a tolerance of `k` units and no
other term: `k = 1` leaves no late firing on the nearest and the product clock at any of the
three starts; the summed clock needs `k = 4` up to ten-frame durations and `k = 256` at 600
frames (which is the rate error of section 2.1, not a rounding). Argued, not run: a frame instant that
is the nearest `f64` to its real value is within half a unit of it; `fl(t_fire + d)` adds half
a unit for the sum and up to half for `d`; so the named frame and the computed expiry are within
two units, or three where the instant is itself a rounded sum `t0 + k * p`, and a binade
boundary between them can double the unit. Four is the smallest power of two above three, and
`4 * ulp` is exact.

The two terms are added, not maximised: the sum bounds the shortening in one expression. With
both, the measurements leave one residue, a summed clock at 1.7e9 s at 600-frame durations
(2,982 late of the 2,987,562 firings at the four periods that are not dyadic; the two control
periods add 1,493,784 firings, none late). That clock runs fast or slow by up to 1.2e-6 of its rate: a
clock error, the host's ([host responsibilities](../host-responsibilities.md)), and outside any
rounding tolerance.

**What it costs.** A dwell can end up to the tolerance sooner than authored when the authored
duration ends within the tolerance *after* a frame: 3 ns on a 3 s dwell near time 0, and
8.6e-7 s measured at 1.7e9 s, where the clock itself resolves 2.4e-7 s. On durations that are
whole frames nothing fires early (0 early in every run). Against a Modelica tool, which fires
at or after `tNext`, the engine leads by at most the tolerance, which is inside the 1e-6 s
window of the committed comparisons while `d < 500 s` and both `|t|` and `|target|` are below
`2^30` s (there it is at most `5e-7 + 4 * 2^-23 = 9.8e-7` s). Beyond either bound it can exceed
the window: at `d = 1000 s` and `t = 1e9 s` it is 1.48e-6 s, and at UNIX epoch time (1.7e9 s,
which the engine supports) the unit term alone is 9.54e-7 s, so the lead can pass 1e-6 s for any
`d` above about 46 s.

### 2.3 The cap

Without a cap, a duration of a few units of the clock would lie inside its own tolerance: a
`Stage` whose hold is `3 * ulp(t)` would see `t >= tNext` as already true in the frame that
set `tNext`, and store a true condition where the hold moved `tNext`. Measured: the uncapped
rule fails three more tests than the capped one,
`integers_stage_state_closure_tests::every_accepted_region_ticks_to_an_accepted_one_or_into_the_far_past_latch_and_stays_live`
and both tests of `integers_stage_state_latch_tests`. The cap keeps the family's first property:
**a dwell that has just been armed has not expired**. For the elapsed forms `value` is 0 at
arming and `target - value = d > d / 4`. For `Stage` it needs a lemma.

**Lemma.** For finite `t` and `h > 0` with `x = fl(t + h)` finite and `x != t`:
`x - t >= h / 2`. *Argument.* Rounding is monotone, so `x > t`. Let `s` be the gap from `x` to
the next `f64` above it. `x` was chosen over that neighbour, so `t + h <= x + s / 2`, that is
`h <= (x - t) + s / 2`. And `s <= 2 * (x - t)`: `x - t` is at least the gap above `t`; the gap
above `x` equals it while `x` stays in `t`'s binade (or `t` is negative, where gaps shrink
upward), is twice it in the next binade, and beyond that `x > 2t`, so `s <= x * 2^-52` is far
below `x - t`. Hence `h <= 2 * (x - t)`. Equality needs `s = 2 * (x - t)` and a tie that rounds
to `x`.

Equality happens, and it is why the cap is `d/4` and not the `d/2` first ruled. `t = 1 - 2^-53`
(the `f64` below 1), `h = 2^-52`: `t + h` is the midpoint of 1 and `1 + 2^-52`, the tie goes to
the even significand, `tNext = 1`, and `tNext - t = 2^-53 = h / 2`. With a cap of `d/2` the
tolerance there was `min(1e-9 * h + 4 * 2^-52, h / 2) = h / 2`, the rule's `<=` was met, and the
frame that fired stored a true condition although the hold moved `tNext`
(`tNext + h != tNext`). Check 3 of the state contract refuses that region
([section 5](#5-the-stage-state-contract)): the block would have written a state it cannot
capture. Checked in `f64` arithmetic outside the engine: of 2,000,000 drawn `(t, h)` with
`fl(t + h) != t`, the smallest `(tNext - t) / h` was exactly 0.5, 5,010 were inside their own
tolerance at a cap of `d/2`, and none at `d/4`.

With `d/4` the lemma gives `tNext - t >= h / 2 > fl(h / 4) >= tolerance` for every `h > 0`. The
middle step is strict in `f64` too: `h / 4` is exact unless it underflows, a subnormal quotient
rounds to at most `h / 4 + 2^-1075`, which is below `h / 2` for every `h` above `2^-1073`, and
at `h = 2^-1073` and `2^-1074` the quotient rounds to 0. `tNext - t` itself is a difference of
two distinct `f64` and never rounds to 0. So **a firing frame's own `tNext` is never reached
unless the hold cannot move the clock at all**, which is today's latch and no new one. The cap
binds only for durations below about 16 units of the clock (4e-15 s near 1 s, 4e-6 s at
1.7e9 s); no measured case is near it.

*Rejected (owner ruling of 2026-12-04 on this note):* keeping `d/2` with a strict `<` where the
cap binds, which puts two comparison forms in one helper; and keeping `d/2` with check 3 widened
to accept the tie, which is a new latch to carry through checks 3 and 4 and the liveness
argument.

### 2.4 A clock running toward zero

The unit term follows `|t|`, and on a negative clock `|t|` shrinks as time advances, halving the
unit at each power of two. So for one dwell the helper's answer is not monotone in `t` there. An
example from the review of this note: a `Timer` entered at `-2^30 - 10 + 3 * 2^-22` s with
`d = 10 s` has passed at `t = -2^30`, has not at `t + 2^-23`, and has again at `t + 2^-22`
(reproduced in `f64` arithmetic outside the engine). On a clock at or above 0 the scale only
grows and the answer, once true, stays true as the value grows.

- **Where the answer latches, this is harmless.** `Stage` fires and re-arms; `Timer`'s and
  `TimerAccumulating`'s `passed`, `TrueDelay`'s output, a `TrueFalseHold` or `VariablePulse`
  switch and a `TrueHoldWithReset` release are each stored at the first true answer and the
  comparison is not asked again for that dwell.
- **`Proof`'s inner timer does not latch** (`blocks/logical_proof.rs:136` recomputes
  `passed` every frame). The tolerance drops by at most two units of the earlier frame time
  between two frames (crossing two powers of two means the step is at least half of `|t|`),
  while the value grows by the frame step. So the answer cannot go back to false if **every
  frame step is at least four units in the last place of the frame time** (two for the drop,
  two for the rounding of the two differences): 9.5e-7 s at 1.7e9 s, 8.9e-16 s at 1 s. Every
  host frame clock meets that by orders of magnitude; nothing enforces it, and the build states
  it in `docs/host-responsibilities.md`.
- **`TimerAccumulating`'s two sites ask at different frames**, any distance apart, so the step
  bound does not help. With an accumulated time short of the threshold by between the two
  tolerances, `passed` is set by the threshold comparison at one frame, cleared by the
  rising-edge comparison at a later frame nearer zero, and set again a frame after. It needs
  only that **the clock passes a power of two toward zero between the two frames**, however
  near they are. Reproduced in `f64` arithmetic outside the engine: threshold 10 s, shortfall
  7.05e-7 s, expired at `t = -(2^30 + 1)` (tolerance 9.64e-7 s) and not at `t = -(2^30 - 1)`
  (4.87e-7 s). The accumulated time must sit in the window between the two tolerances, whose
  width is `4 * (1 - 2^-k)` units of the earlier frame's unit when the clock passes `k` powers
  of two: two units for one, under four for any number. The rule as ruled is kept at both
  sites and the limit is documented ([settled below](#settled-without-an-owner-ruling)).

## 3. One helper

One function in a new module `blocks/dwell.rs`, used by every adopting class, `no_std`, with no
allocation and no state:

```rust
/// The cap of section 2.3 as a factor of the duration: `d / 4` (owner ruling of 2026-12-04).
const CAP: f64 = 0.25;

/// Whether a dwell of authored duration `duration` has expired: `value` has reached `target`,
/// or is short of it by no more than the tolerance at frame time `t`.
pub(crate) fn dwell_reached(value: f64, target: f64, duration: f64, t: f64) -> bool {
    if value >= target {
        return true;
    }
    if duration.is_nan() || duration <= 0.0 || duration == f64::INFINITY {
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
| `d = 0`, `d = -0` | Exact. | `d <= 0`. `Stage`'s `holdDuration = 0` latches exactly as today and as `Stage.mo` does; `stage-zero-hold` is unchanged. |
| `d < 0` | Exact. | Only a blob or a direct construction carries one for `Stage`; `TrueDelay`, `TrueFalseHold` and `TrueHoldWithReset` clamp to 0 first (`positive_duration`); a negative `Timer` threshold has always passed. |
| `d = NaN` | Exact. | Tested first, by `is_nan`, as `blocks/state_contract_stage.rs` writes its NaN tests; a negated comparison would trip `clippy::neg_cmp_op_on_partial_ord`. |
| `d = +inf` | Exact. | Both terms and the cap would be infinite and every finite gap would pass; a dwell that never ends must not end. |
| `value` or `target` NaN | Not expired. | `value >= target` is false and `gap` is NaN, as the exact `>=` answers. A site that today asks the negation, `value < target`, must keep that comparison beside the helper: [section 4.4](#44-nan-site-by-site). |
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
| `Logical.TrueHoldWithReset` | `timer < duration`, `blocks/logical_timing.rs:484` | None vendored: the pinned Buildings does not carry the class (the block's rustdoc). | Yes by its definition: `true` is held for at least `duration`. | **Yes**, as `timer < duration && !dwell_reached(timer, duration, duration, t)`: the exact `<` stays, so a NaN timer releases as today ([section 4.4](#44-nan-site-by-site)). No source can show otherwise; the two-input interface question in its rustdoc is untouched. |
| `Logical.VariablePulse` | `timer >= min_hold`, `blocks/logical_variable_pulse.rs:170`; cycle window `t >= t_start && t < t_end`, `:197` | The inner `TrueFalseHold`, `CDL/Logical/VariablePulse.mo:63` to `:66`; the inner `Cycle`, `:118` to `:123` | The hold: yes. The window: no. | **The hold adopts** (`d = minTruFalHol` as the block resolves it). **The window does not**: [section 4.2](#42-what-is-excluded-and-why); since issue #910 it takes the pulse lattice's rule ([section 4.2.1](#421-the-pulse-lattice-issue-910)). |
| `Reals.MovingAverage` | `first_window_full(t, t_start, delta)`, `blocks/reals_moving_average.rs` | `CDL/Reals/MovingAverage.mo:40`, `when time >= tStart+delta then mode=true` | No. | **The divisor switch does not adopt the dwell rule** ([section 4.2](#42-what-is-excluded-and-why)); since issue #909 it uses the start-anchored window comparison ([section 4.2.2](#422-the-first-full-moving-average-window-issue-909)). |

What stays exact inside an adopting class: `Timer` and `TimerAccumulating` compare the
parameter with zero (`t <= 0`, `blocks/logical_timing.rs:64`, `:105`, `:179`, `:222`;
`Timer.mo:28` and `:35`), which reads no time; `TrueDelay` and `Proof` test `delay <= 0.0`
likewise. `Timer.y` and `TimerAccumulating.y` are unchanged, so a model that compares `y` with
a `GreaterThreshold` of its own still compares exactly: the rule is the block's `passed`, not
the elapsed time a model reads.

### 4.1 `TimerAccumulating` at a rising edge

`passed = t <= yAcc` at a rising `u` asks whether the time accumulated over earlier intervals
already reaches the threshold: the same value against the same target as the threshold
comparison. In the engine (`blocks/logical_timing.rs:160` to `:187`) the accumulated time grows
only on a frame where `u` is true and was true, and on exactly those frames the threshold
branch compares the grown value. So whatever the accumulated time is at a rising edge, the
threshold comparison has already judged that same number, at the frame that produced it.

That is why both sites adopt, or neither can. If only the threshold site took the rule, a
`passed` set inside the tolerance would be cleared at the next rising edge by the exact
`t <= acc`, and set again one frame later by the threshold site: true, false, true, from a
value that never changed. With the rule at both sites, on a clock at or above 0, **true stays
true**: the edge is at a later time, its scale is no smaller, and a value the threshold site
found expired is expired at the edge. The other direction is not symmetric and is harmless: a
value the threshold site found short can be found expired at a later edge in a higher binade,
where the unit is larger. That is the tolerance applied at the later frame, moving `passed`
from false to true once, toward the expiry. (On a negative clock true can fail to stay true:
[section 2.4](#24-a-clock-running-toward-zero).) Read from the source and the engine, not run.
The build pins the sequence by the failure it prevents: accumulate to one unit short of the
threshold on a 0.1 s clock at or above 0, see `passed` true, drop `u`, raise it, and require
that `passed` is not false at the edge, so that the output never reads true, false, true.

### 4.2 What is excluded, and why

- **`VariablePulse`'s cycle window.** `y = (time>=t_sta) and (time<t_end)` with
  `t_sta = t0 + round(integer((time-t0)/period)*period, n=6)` is a pulse train on a lattice
  anchored at `t0`: a frame is inside a window or not, and nothing is held for a minimum time.
  It is the periodic family's question (which lattice cell is this instant in), and the engine
  floors the quotient there without the index tolerance the other periodic classes have.
  `Logical.Sources.Pulse` does the same (`blocks/source_pulse.rs:234` floors `t / period`).
  Both were issue #910, outside 0.7.0 (owner ruling of 2026-12-04 on this note). They now take
  the pulse lattice's rule ([section 4.2.1](#421-the-pulse-lattice-issue-910)), not this note's.
- **`MovingAverage`.** `when time >= tStart+delta then mode=true` is a one-shot switch of the
  divisor, from the elapsed time plus 1e-3 to `delta`, once the first window is full. It ends no
  dwell and promises no minimum time; the output is a Real that the switch changes by a factor
  of about `delta / (delta + 1e-3)`. It stays outside the dwell rule; its separate
  [start-anchored comparison](#422-the-first-full-moving-average-window-issue-909) resolves issue #909.

#### 4.2.1 The pulse lattice (issue #910)

*Owner ruling (2026-12-06), issue #910.* `Sources.Pulse` and `VariablePulse`'s cycle window are
a pulse train on a lattice: cells one `period` long starting at `anchor + k * period` for every
integer `k`, true for the first `width` of each, rising edge inclusive and falling edge
exclusive. Both ask one helper (`blocks/pulse_lattice.rs`, `pulse_high`):

```text
tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)
x   = (t - anchor) / period + tol
high when x - floor(x) < width
```

- **The anchor.** For `Sources.Pulse`, `round(mod(shift, period), 6)`: `Pulse.mo`'s first
  instant, `round(integer(time/period)*period + mod(shift,period), n=6)`, for a run that starts
  in `[0, period)`, after which its `sample(t0, period)` instants are `t0 + k * period`, not
  rounded one by one. For `VariablePulse`, the cycle anchor `t0`. The source writes that cycle's
  start as `t0 + round(integer((time-t0)/period)*period, n=6)`. This note's lattice did not
  round `k * period`, which moved a start by up to 5e-7 s where `k * period` is not a multiple of
  1e-6 (a period of 1/3 s); issue #1179 superseded that: `VariablePulse` now compares the
  frame's position in its cell `k = floor(x)` with the start moved by the rounding, true when
  `0 <= (x - k) - (round(k * period, 6) - k * period) / period < u`, which is the rule above
  wherever the rounding moves nothing ([execution profile](../execution-profile.md#pulse-lattice)).
  `Sources.Pulse` is true at width 1, false at a time that is not
  finite, and degrades invalid parameters as before. For a finite positive adjusted period and
  finite cycle index `(t - t0) / period`, `VariablePulse`
  is false at `u <= 0` (including `-inf`) and at NaN, and true at `u >= 1` (including `+inf`)
  from each cycle's rounded start: the source compares `time >= t_sta` and
  `time < t_sta + u * period` (issues #921, #1179). A non-finite `t`, `t0` or
  cycle index makes the cycle false for every duty ratio. The helper reads a `period` that is not finite, or not positive, as
  false: `VariablePulse`'s adjusted period `max(period, 2.02 * minTruFalHol)` is `+inf` for a
  minimum hold above about 8.9e307 s, where the source's `integer((time-t0)/period)*period` is
  `0 * inf`, NaN, and its cycle false. `Sources.Pulse` is false too where its anchor is not
  finite, by a fold that overflows or by a folded phase above about 1.8e302 s, whose rounding to
  six decimals overflows. `VariablePulse`'s minimum hold keeps the dwell rule, its state layout
  is unchanged, and there is no version bump.
- **`1e-9`** is the relative term of the periodic family's index tolerance.
  Alone it is not enough: one unit of the clock is 3.7e-9 s at 31,536,000 s, 1.2e-7 s at 1e9 s
  and 2.4e-7 s at 1.7e9 s, far more than `1e-9` of a sub-second period.
- **Four units of the clock**, the dwell rule's term with `ulp` from `blocks/dwell.rs`, cover the
  rounding of the frame instants and of the quotient at any magnitude.
- **The measurement.** A float-exact port of the rule ran 0.1, 0.2, 0.3 and 1/3 s frames over
  pulse trains whose edges fall on whole frames, from starts between -1.7e9 and 1.7e9 s (and
  -7.5 s), on clocks whose instants are the nearest `f64`, `t0 + k * dt` or `k * dt`, with
  `Sources.Pulse` shifts folded, negative and at the run's own magnitude: 957.2 million frames,
  none read wrong by the capped rule. The `1e-9` term alone read 33.9 million wrong, none near
  time zero; the predicates before this change, which compared the frame time raw against cell
  edges rounded to six decimals, read 11.6 million of `Sources.Pulse`'s 494.4 million frames
  from starts at or above zero wrong. On clocks that add their period (`t += dt`) about
  4.0 million frames were wrong under every rule, the capped one included: that is drift, which
  no rounding tolerance covers, and it is the host's (`docs/host-responsibilities.md`). Near
  time zero such a clock stays inside the tolerance for 6000 frames; at 0.1 s frames it first
  misreads at frame 15,355 (about 1535 s).
- **The cap**, a quarter of the narrower of the true and false stretches, keeps each stretch
  longer than its own tolerance, as `d/4` does for a dwell (section 2.3): a frame exactly on a
  start reads true and one exactly on a fall false, however narrow either stretch, down to a few
  units of the quotient `(t - anchor) / period`, below which the quotient's own rounding decides
  (a stretch of 2^-52 of the period, two cells from the anchor). A stretch a few units of the
  clock wide therefore takes a quarter of itself as tolerance and degrades toward the exact
  comparison; a width whose quarter underflows takes none.
- **The cost.** A frame up to `1e-9 * period + 4 * ulp(max(|t|, |anchor|))` before an edge
  counts as on it: 9.5e-7 s at 1.7e9 s for a period of a second or less.
- **The goldens that moved.** *Owner ruling (2026-12-06):* re-bless one row only.
  `tools/golden-gen/goldens/CDL/Logical/Sources/Pulse/y.csv` and `reference.csv` (width 0.2,
  period 2, shift 0.6) pin `y = 0` at `t = -1.0`. `-1.0` is the exclusive fall
  of the cell `[-1.4, -1.0)`; the old 1 came from `t1 = -1.4 + 0.4`, which is
  `-0.9999999999999999` in `f64`. The source's own arithmetic in `f64` gives that `t1`, and so
  1 at that instant (inferred from the arithmetic; no Modelica tool was run): the engine's fall
  leads it by 1.1e-16 s, inside the tolerance. The unit test
  `source_boundaries_are_rising_inclusive_and_falling_exclusive` moved with it; no other data
  row, fixture or test expectation moved.
- **The provenance and the added goldens.** *Owner rulings (2026-12-06), on the review of this
  change.* The two provenance records that stated the rule before it now state the lattice
  rule beside the Modelica source they name: the `reference_rule` of
  `CDL/Logical/Sources/Pulse/y.prov.json` and of `CDL/Logical/VariablePulse/y.prov.json`, their
  bytes only. The `Reals` and `Integers` pulse composites and the cooling-only controller name
  `Logical.Sources.Pulse` without restating its timing and are unchanged. Two goldens pin the
  clock-unit term: `CDL/Logical/Sources/Pulse/unix_time` (width 1/3, period 0.9 s, 30 frames of
  0.3 s from 1767225600 s) and `CDL/Logical/VariablePulse/unix_time` (period 4 s, `u = 0.2`,
  21 frames of 0.4 s from `t0` = 1767225600 s), each frame the nearest `f64` to its instant.
  The `1e-9` term alone reads 10 of the first's frames (two starts and eight falls) and the two
  falls of the second the other way; the generator's tests assert both, and `oce-conformance`
  replays both exactly. The Tier-A census is 431 provenance records, 296 of them CDL.
- **Bound and tested.** The generator's copy (`tools/golden-gen/src/pulse_lattice.rs`) is read by
  its three restatements (`source_pulse.rs`, `logical_variable_pulse.rs`,
  `sequences/cooling_only_controller.rs`); the two copies answer one table
  (`tools/golden-gen/pulse_lattice_cases.txt`). `blocks/pulse_lattice_tests.rs` holds the rule
  to the formula, the cost, the cap and the period guard, and holds the frame-clock sweeps with
  which `source_pulse_tests.rs` and `logical_variable_pulse_tests.rs` drive both classes over
  44 lattices of 0.1, 0.2, 0.3 and 1/3 s frames from 0, -7.5 s, ±31,536,000 s, ±(1e9 + 0.7) s
  and ±1.7e9 s against an integer oracle on the frame index, about 3 million frames, and
  require the plain floor (near zero) and `1e-9` alone (at large magnitudes) to misread at
  least a quarter of a percent of them.
- **The pulse change did not touch the periodic family.** `SampleTrigger` and the sampled `Discrete` classes
  kept their index rule (section 4.3); they had the same limit at large `|t|` (at 0.3 s frames,
  2,666 and 5,333 of 100,000 frames wrong from 31,536,000 s and 1.7e9 s), and that is
  the limit addressed by [issue #919](periodic-sample-index.md).

#### 4.2.2 The first full moving-average window (issue #909)

At start `0.2` s and `delta = 0.1` s, the intended boundary frame reads `0.3`, but
`t_start + delta` rounds to `0.30000000000000004`. With unit input the exact comparison emitted
`0.9900990099009901` instead of `0.9999999999999998`. The real-block measurement on issue #909
compared the switch with the integer frame index (not an OpenModelica trace): the exact rule was
a frame late for 1,740 of 16,768 starts. Both tolerant alternatives hit every intended frame,
but the dwell rule could switch back to warm-up as the clock passed `-2^30` s toward zero.

**Owner ruling (2026-12-08):** use `delta` as the divisor when
`(t - t_start) / delta + tol >= 1`, where
`tol = min(1e-9 + 4 * ulp(max(|t|, |t_start|)) / delta, 1/4)`.
Otherwise keep `t - t_start + 1e-3`. The tolerance is in window units; even on a coarse clock
it cannot admit a frame more than a quarter window early. With `t_start` fixed and `t` moving
forward, `max(|t|, |t_start|)` never decreases, even on a negative clock. Neither the elapsed
fraction nor its tolerance can decrease, so the source's one-way `mode=true` needs no latch:
restoring the existing start time suffices to recompute the divisor.
The rule does not cover an accumulating clock (`t += dt`), as the dwell rule does not: each
addition rounds the same way, so once the frame count times that per-add error exceeds
`tol * delta` the switch comes a frame late. A review port, starting at `1.7e9` and `2^30` s with
0.1, 0.3, 1/3 and 0.01 s frames, found windows of a few seconds or longer one frame late at every
frame step, windows of 1 s or shorter on time, and none early.

The integrator, `t - delta` lookup, interpolation and ring use the same times and state words as
before. The generator applies the same divisor rule to its independent integrals. This change
is standalone; it does not depend on the periodic classes' issue #919.

### 4.3 Why the periodic classes keep their own rule

**Superseded (2026-12-08, issue #919).** The fixed `1e-9` sample-index tolerance described
here was the rule at the time of #910. The [periodic sample boundary rule](periodic-sample-index.md)
keeps `1e-9` as its relative term and also accounts for the clock unit at the boundary and anchor.

`SampleTrigger` and the sampled `Discrete` classes are `sample(t0, period)`: an indexed lattice,
whose origin the source itself rounds to six decimals (`CDL/Logical/Sources/SampleTrigger.mo`,
`CDL/Discrete/Sampler.mo`). Their `1e-9` recovers an integer index and shortens nothing
authored. The dwell classes are chained relations, each expiry computed from the event before
it, and their sources promise a minimum. The OBC specification's CDL page has no text on a
tolerance for time comparisons (a tool-assisted read of the first 100,000 of its 107,789
characters, section 7.16 included; the standard's text was not read), so neither rule is
mandated; both answer "which frame is this instant", for two different constructions of the
instant. `Sources.Pulse` and `VariablePulse`'s cycle window ask the lattice's question too, and
since issue #910 answer it with the index tolerance and the clock-unit term together
([section 4.2.1](#421-the-pulse-lattice-issue-910)); the periodic family's own limit at large
time is addressed separately by the [periodic sample boundary rule](periodic-sample-index.md)
(issue #919). It evaluates the clock unit at a fixed boundary and anchor, not at the frame.

### 4.4 NaN, site by site

The helper answers false when `value` or `target` is NaN, as `value >= target` does. So a site
written `x >= d` keeps its NaN behaviour, and a site written as the negation does not unless
the exact comparison stays beside the helper. A NaN can only come from a restored region or a
NaN parameter; what was found for each class:

| Class | Site today | With the helper | NaN |
| --- | --- | --- | --- |
| `Stage` | `t >= tNext` | `dwell_reached(t, tNext, hold, t)` | Same: false for a NaN `tNext`; a NaN hold takes the exact branch. |
| `Timer` | `y >= t` | `dwell_reached(y, t, t, time)` | Same. The validator requires a finite entry time; a NaN threshold never passes, as today. |
| `TrueDelay` | `timer >= delay` | `dwell_reached(timer, delay, delay, time)` | Same: a NaN timer word (the validator does not check it) never reaches, as today. `positive_duration` has already made a NaN delay 0. |
| `TrueFalseHold` | `timer >= required` | the same shape | Same, by the same argument. |
| `Proof` | `timer >= delay`; `y >= threshold` | the same shapes | Same. |
| `TimerAccumulating` | `y >= t`; `t <= acc` | `dwell_reached(y, t, t, time)`; `dwell_reached(acc, t, t, time)` | Same: `t <= acc` is `acc >= t`, false for a NaN on either side. |
| `TrueHoldWithReset` | `timer < duration` | `timer < duration && !dwell_reached(..)` | **Would differ without the exact `<`.** `!dwell_reached(NaN, ..)` is true where `NaN < duration` is false, and the `TrueHold` validator (`blocks/state_contract.rs:71` to `:75`) does not require a finite timer word: a restored region with a NaN timer would hold the output true until `clr`, where today it releases. Keeping the exact `<` keeps today's release. |
| `VariablePulse` | `timer >= min_hold` | the same shape | Same. |
| `MovingAverage` | not changed | | |

## 5. The `Stage` state contract

`blocks/state_contract_stage.rs` holds the eight words to one another and to the parameters.
The layout and `state_contract_revision` do not change.

> Since issue #1231 the block stores seven words. Word 7 below, its previous time, is now the
> engine's previous accepted time, which the frame driver owns and a restore supplies to the
> validator. Words 0 to 6 and every argument here are unchanged.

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
  written. With the cap of `d/2` first ruled this step failed in the tie of section 2.3, which
  is the reason for the ruling of `d/4`.
- **Checks 4, 5 and 6 are unchanged.** They read `tNext`, word 7 and the hold with exact
  arithmetic of their own.
- **Liveness gains one step.** Its word-6-false case uses only that a frame at `word 7 + hold`
  reaches `tNext`, and the helper answers true wherever the exact comparison does. Its
  word-6-true case (`blocks/state_contract_stage.rs:123` to `:126`) says "check 2 puts `tNext`
  at or before word 7". Under the tolerant check 2 a true word 6 also allows
  `0 < tNext - word 7 <= tolerance <= hold / 4`, and the added step rules that out. Check 3
  gives `tNext + hold == tNext`, so `hold` is at most half the gap from `tNext` to its upper
  neighbour. Word 7, a different `f64` below `tNext`, is at least the gap to the lower
  neighbour away, and that gap is at least half the upper one. Hence
  `tNext - word 7 >= hold > hold / 4`, and `tNext` is at or before word 7 as the argument
  needs. (As in section 2.3, the difference of two distinct `f64` is never 0 and
  `fl(hold / 4)` is below `hold / 2`, subnormals included.) The reviewer of this note found no
  counterexample among all 638,272 regions of an exhaustive small-format model.
- **What was measured.** With the probe at a cap of `d/2`: the latch and closure tests pass;
  the one state test that fails is check 2's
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
carries its own copy of the helper (the same arithmetic in the same order, in a module of its
own; the text may differ where the two workspaces' lints do) and every oracle that
compares a dwell calls it. **Each oracle keeps its own arithmetic form.** Several are written
from an entry time where the engine sums a timer, and one moves the accumulated time to the
other side; that independence is the oracle's worth, and the helper is applied to the pair the
oracle already compares. The two forms' gaps are different `f64` numbers, within a few units of
each other; where the tolerance could answer differently for the two, the exact comparison can
too, today, and no golden has such a clock.

Every site, from a sweep of all of `tools/golden-gen/src/` at `8cda1047` for a comparison of a
timer, an elapsed time or a time against a duration, threshold or stored expiry (`d` is the
authored duration in each, `t` the frame time):

| Site (`tools/golden-gen/src/`) | Class restated | Comparison today | `value`, `target` |
| --- | --- | --- | --- |
| `integers_stage.rs:260`, `:357` | `Stage` | `t >= t_next` | `t`, `t_next`; the engine's form |
| `logical.rs:414` | `Timer` | `y >= threshold`, `y = t - entry` | `y`, `threshold`; the engine's form |
| `logical.rs:59` | `TimerAccumulating`, rising edge | `threshold <= y_acc` | `y_acc`, `threshold`; the engine's form |
| `logical.rs:60` | `TimerAccumulating`, threshold | `time >= threshold + entry_time - y_acc` | `time`, `threshold + entry_time - y_acc`: the source's form; the engine compares `acc + dt` with `threshold` |
| `logical.rs:659` | `TrueDelay` | `(t - entry) >= delay` | `t - entry`, `delay`: entry form; the engine sums a timer |
| `logical.rs:699` | `TrueFalseHold` | `(t - t_hold) >= dwell` | `t - t_hold`, `dwell`: entry form |
| `logical.rs:739` | `TrueHoldWithReset` | `(t - h) < duration` | `t - h`, `duration`, as `x < duration && !dwell_reached(..)`: entry form |
| `logical_proof.rs:260` | `Proof`'s four delays | `timer >= delay` | `timer`, `delay`; the engine's form |
| `logical_proof.rs:193` | `Proof`'s timer | `timer_elapsed(..) >= feedback_window` | the elapsed time, `feedback_window` |
| `logical_variable_pulse.rs:161` | `VariablePulse`'s hold | `timer >= params.min_hold` | `timer`, `min_hold`; the engine's form |
| `sequences/cdl_recurrences.rs:39` | `TrueDelay` | `t - entry >= delay_time` | `t - entry`, `delay_time`: entry form |
| `sequences/cdl_recurrences.rs:118` | `TrueDelay` | `next_timer >= delay` | `next_timer`, `delay`; the engine's form (`sequences/cooling_only_controller_timing.rs` calls it) |
| `sequences/economizer_controller.rs:145`, `sequences/economizer_enable.rs:101` | `TrueFalseHold` | `self.timer >= 600.0` | `timer`, `600.0`; `d = 600` |
| `sequences/economizer_controller.rs:181`, `sequences/economizer_enable.rs:137` | `TrueDelay` | `self.timer >= delay` | `timer`, `delay` |
| `sequences/relief_fan.rs:313` | `Timer` | `y >= self.threshold`, `y = t - entry` | `y`, `threshold` |
| `sequences/relief_fan_group.rs:467` | `Timer` | `t - self.entry_time >= self.threshold` | `t - entry_time`, `threshold` |
| `sequences/relief_fan_group.rs:537` | `TrueDelay` | `t - entry_time >= self.delay_time` | `t - entry_time`, `delay_time`: entry form |
| `sequences/freeze_protection.rs:437` | `Timer` | `y >= self.threshold` | `y`, `threshold` |
| `sequences/freeze_protection.rs:535` | `TrueFalseHold` | `timer >= required` | `timer`, `required` |

Found by the same sweep and left exact **in #883**: `logical_variable_pulse.rs:190` (the cycle window, issue
#910, which later took the pulse lattice's rule of section 4.2.1); `MovingAverage`'s switch, in `reals_moving_average.rs:32` and `:170` and restated as
`t >= t_start + Self::DELTA` in `sequences/return_fan_direct_pressure.rs:176`,
`sequences/relief_fan_group.rs:325` and `sequences/relief_fan.rs:166`, with the window lookups
beside each (`target <= first_t` and `target <= t_now`, at `:218` and `:235`, `:367` and `:384`,
`:208` and `:225`). Issue #909 changed only the divisor ([section 4.2.2](#422-the-first-full-moving-average-window-issue-909)).
Also left exact: `sequences/time_suppression.rs:151`
and `:168` and `sequences/cooling_only_controller_conditioning.rs:92`, which compare a `Timer`'s
`y` with a window through a `Greater` block of the model (decision 12); the parameter-only tests
(`threshold <= 0.0`, `delay <= 0.0`); and comparisons of time that end no dwell: the scenario
schedules (`sequences.rs:304`, `sequences/supply_fan.rs:36`,
`sequences/freeze_protection/fine_step.rs:97`) and the oracles of `Sources.Pulse` (the pulse
lattice's rule since issue #910), `Sources.TimeTable` and the sun-time utilities.

**How the build shows no site was missed.** The goldens cannot: on their clocks the tolerance
decides nothing, so an oracle left exact still matches. So the build does two things. Each
row above gets a unit test in the generator that drives that oracle's own recurrence on a
0.1 s clock from 1.7e9 s through one dwell and requires the expiry at the named frame; each
fails with the exact comparison, so a site listed and not converted is red. And the build
re-runs the sweep and puts its result in the PR: the list of every remaining raw comparison in
the generator whose left or right side is a timer, an elapsed time or a stored expiry, each
with the reason it stays exact. That second part is a review of a list, not a mechanical
proof; this note's first draft and its review each missed sites the other found
(`logical_proof.rs:193` was in neither list).

**Expected: every golden byte-identical** (46 fixture goldens, 429 provenance goldens). The
tolerance decides only where a value falls short of its target by a rounding, which the exact
comparison would have shown as a firing one frame after the nominal one; this note did not
read every golden's clock to rule that out. Measured for the engine side only: under the rule
(with the cap then at `d/2`) the engine passes all 629 tests of `oce-api`'s `facade`,
`blob_goldens` and `conformance` binaries, which compare it with the goldens through the
facade. Under each of the two terms alone, and before any re-bless, `oce-conformance`'s
`conformance` binary (337 tests) fails two tests, both in `open_modelica_stage_off_grid.rs`
and both on the 0.1 s table; after `stage_tenth_frame.engine.csv` is re-blessed the five tests
of `open_modelica_stage_hold_claim.rs` that pin the late firing fail as well, which makes the
seven of section 7. The generator itself was not run; the build runs it and confirms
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
   `TrueHoldWithReset` keeps its exact `<` beside the helper (section 4.4).
3. **`oce-blocks` tests re-pinned** (each fails under the rule today, measured):
   `integers_stage_hold_tests::a_nominal_three_frame_hold_at_tenth_second_frames_waits_a_frame_where_the_sum_lands_late`
   (renamed for what it now shows),
   `integers_stage_hold_tests::holds_one_ulp_either_side_of_the_frame_period`,
   `integers_stage_settled_tests::the_block_stores_what_a_literal_event_iteration_settles_to_on_a_seeded_sweep`
   (its reference iteration takes the helper), and
   `integers_stage_state_tests::the_condition_and_next_event_words_are_accepted_exactly_where_the_contract_allows`.
   Three more restate the exact `t >= tNext` and pass either way, so nothing would show them
   stale: `integers_stage_state_closure_tests.rs:43`, whose region generator computes word 6
   and takes the helper, so the regions it draws stay ones check 2 accepts when a draw lands
   inside the tolerance; `integers_stage_state_latch_tests.rs:121`, whose guard restates the
   block's condition for a latched region and takes the helper likewise (at its times, near
   `2^53` with a 1 s hold, every gap is at least a unit of 1 s against a tolerance capped at
   0.25 s, so its assertions do not move); and
   `crates/oce-conformance/tests/open_modelica_stage.rs:312`, which **stays exact**: that
   recurrence is the model of the tool's equations iterated to a fixed point, the tool applies
   no early tolerance (section 1), and its frames are whole seconds, where the helper and the
   exact comparison agree. The build adds a comment there saying so.
   New: each adopting class on the three clocks at 0.1 s frames at starts 0, 1e6 and 1.7e9 s,
   firing at the named frame; an authored duration just inside and just outside the tolerance
   after a frame; `TimerAccumulating`'s sequence of section 4.1 (`passed` true inside the
   tolerance, `u` dropped and raised, `passed` never false at the edge); `TrueHoldWithReset` restored
   with a NaN timer word, releasing as today; the closure test seeded with the tie of section
   2.3. The probe switched only `Stage`, `Timer`, `TrueDelay` and `TrueFalseHold`, so which
   existing tests of `Proof`, `TimerAccumulating`, `TrueHoldWithReset` and `VariablePulse` pin
   a late frame is not known: none of their unit-test files steps a time by one unit (a search
   for `next_up`, `next_down` and bit arithmetic finds only `Stage`'s), but a test on a clock
   that is not dyadic may, in `oce-blocks`, in `oce-conformance`'s per-block binaries or in
   `oce-api`. The build runs those suites and re-pins each such test by name in its PR.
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
   limit (below) and its summary loses "rounded up to the frame grid" for "the first frame at
   or after the expiry, less the tolerance".
6. **`tools/golden-gen`:** section 6, and a run that leaves the goldens byte-identical.
7. **Docs:** `docs/execution-profile.md` (the `Stage` table's Expiry and State rows; the
   accepted-limit paragraph, with lines 296 and 297, "its effective hold is the authored one
   rounded up to the frame grid, never down"; the "Twelve remain open" paragraph at lines 372
   to 377, where `DVG-000017` leaves the open entries; the conformance-boundary paragraph on
   `DVG-000017`; and one new section stating the rule for the family), `docs/verification-evidence.md` (the 0.1 s
   section), `TESTING.md` (the open-entry count and the passages that cite issue #883),
   `docs/host-responsibilities.md` (a dwell can end up to the tolerance early; a frame step of
   at least four units in the last place of the frame time, section 2.4),
   the comment in `crates/oce-validate/src/rules/stage_hold.rs`, the `holdDuration` vocabulary
   note if its wording says "exact", `CHANGELOG.md` (one entry per behaviour: the rule, the
   resolved entry), and this note's "As landed" paragraph.

**The reworded limit** (adopted by the owner on 2026-12-04 as this note proposed it, for
`DVG-000016`'s disposition, the execution profile and the block's rustdoc; it replaces the
words ruled on 2026-12-02): "The engine never changes stage sooner than `holdDuration`, less
the expiry tolerance, after its own last change (the tolerance is at most
`1e-9 * holdDuration` plus four units in the last place of the larger of the frame time and
`tNext`, beside the rounding of `tNext` itself; `docs/design/dwell-expiry-tolerance.md`).
Against a Modelica tool, a hold that is not a multiple of the frame period gives a different
firing sequence; no bound on how far apart the two are is claimed, and the measured maxima
(lead 1.5 s, trail 4.5 s, 8 differing frames at a 2.5 s hold on 1 s frames) are observations. A
hold that is a multiple of the frame period is the documented way to follow the tool, at any
frame period whose instants the host supplies to within a unit in the last place." One phrase
differs from the text the owner adopted: that said "of the frame time", and the helper's unit
is that of the larger of `|t|` and `|tNext|`, twice the frame time's just below a power of two.
The correction is this note's, made after the ruling, and is flagged to the owner on the PR.

## Decisions

Where a decision is marked *Owner ruling (2026-12-04)* it is one of the three recorded on
issue #883 that day, or one of the four on this note ([below](#rulings-on-this-note)). The
rest are this note's own, one of them accepted by the lead session (decision 16). None waits.

1. **One two-term tolerance for the family.** *Owner ruling (2026-12-04):* "A dwell expires when
   `value − target >= −min(1e-9·d + 4·ulp(max(|t|, |target|)), d/2)`, where `d` is the authored
   duration. The exact comparison is retired for the family. `DVG-000017` resolves." The cap
   is decision 2.
2. **The cap is `d/4`.** *Owner ruling (2026-12-04), on this note:* `d/4` in place of `d/2`,
   for the tie of section 2.3; a strict `<` at the cap and a widened check 3 are rejected.
3. **Nine classes, case by case.** *Owner ruling (2026-12-04):* "Each class adopts the one rule
   unless its Modelica source shows it is not a minimum-dwell comparison, and the note gives
   the reason for each class it excludes." Seven adopt in full; `VariablePulse` adopts for its
   hold and not for its cycle window; `MovingAverage` does not (section 4).
4. **`MovingAverage` stays outside the dwell rule.** *Owner ruling (2026-12-04), on this note:*
   defer its start-up switch until after 0.7.0. *Owner ruling (2026-12-08), issue #909:* the
   divisor takes the start-anchored window comparison of section 4.2.2.
5. **`VariablePulse`'s cycle window stays excluded.** *Owner ruling (2026-12-04), on this
   note:* it is issue #910, outside 0.7.0, with `Sources.Pulse`'s floor beside it. *Owner
   ruling (2026-12-06), issue #910:* both take the pulse lattice's rule of section 4.2.1, not
   this note's.
6. **The reworded accepted limit is adopted.** *Owner ruling (2026-12-04), on this note:* the
   text at the end of section 7, in which one phrase was corrected after the ruling and is
   flagged there.
7. **Before the 0.7.0 tag, no version bump.** *Owner ruling (2026-12-04).*
8. **A duration that is not positive and finite takes no tolerance** (section 3). `Stage`'s
   zero hold keeps upstream's latches bit for bit.
9. **One helper, one copy of the constants in the engine**, and a second copy in the golden
   generator, which may not depend on the engine (sections 3 and 6).
10. **`ulp` is read from the exponent field**, not computed with `next_up`, so it is finite at
    `f64::MAX` and is integer arithmetic on the bit pattern.
11. **`TimerAccumulating` adopts at both its sites**, for consistency between them (section
    4.1).
12. **`Timer.y` and `TimerAccumulating.y` are not rounded to the threshold.** The rule decides
    `passed`; the elapsed time is reported as computed, and a model's own comparison of it
    stays exact.
13. **A site written as a negation keeps its exact comparison beside the helper**, so NaN
    behaves as today: `TrueHoldWithReset` (section 4.4).
14. **The oracles of the golden generator keep their own arithmetic forms**, and the build
    shows each converted with a test that fails under the exact comparison (section 6).
15. **The scale is not changed for a clock running toward zero.** The rule stands as ruled; the
    frame-step precondition of section 2.4 is documented as the host's.
16. **`TimerAccumulating`'s rising edge does not keep a stored true.** The rule stands as
    ruled at both sites and the limit on a clock passing a power of two toward zero is
    documented (section 2.4). *Accepted as recommended (lead session, 2026-12-04); not an
    owner ruling.*
17. **The periodic classes are not touched** (section 4.3); their limit at large time is issue
    #919.
18. **`DVG-000017`'s engine table is kept** under another name when the entry resolves, as
    `DVG-000015`'s was.

## Rulings on this note

The first draft asked three questions and proposed one text. The owner ruled on 2026-12-04
(recorded on issue #883 and on the note's PR):

1. **The cap is `d/4`**, as recommended. Keeping `d/2` with a strict `<` where the cap binds,
   and keeping `d/2` with a widened check 3, are rejected.
2. **`MovingAverage` stays outside the dwell rule**; its start-up switch was deferred until
   after 0.7.0 and settled on 2026-12-08 (below).
3. **`VariablePulse`'s cycle window** is issue #910, outside 0.7.0.
4. **The reworded accepted limit is adopted** as proposed.

On 2026-12-06 the owner ruled on issue #910: `Sources.Pulse` and `VariablePulse`'s cycle window
take the capped clock-unit rule of section 4.2.1, the periodic family stays out (issue #919),
and the one generator golden row it moves (`CDL/Logical/Sources/Pulse`, `t = -1.0`) is
re-blessed, that row only. On the review of the change the owner ruled that the provenance text
still describing the old rule be corrected (provenance bytes only, no data row) and that two
goldens be added to pin the clock-unit term (section 4.2.1).

On 2026-12-08 the owner ruled on issue #909: `MovingAverage` uses the start-anchored comparison
of section 4.2.2 for its divisor only; history lookup and saved state keep their meanings.

## Settled without an owner ruling

One question was found in the review of this note, after those rulings.

- **Should `TimerAccumulating`'s rising edge keep a stored true?** When a negative clock
  passes a power of two toward zero between the frame that set `passed` and a later rising
  edge of `u`, the edge's tolerance can be smaller than the one under which `passed` was set,
  and `passed` goes true, false, true (section 2.4). Writing the edge as
  `pre(passed) or dwell_reached(yAcc, t, ..)` would remove that. It equals
  `TimerAccumulating.mo:50` in exact arithmetic for every state the block writes (a true
  `passed` there means the accumulated time has reached the threshold since the last reset, or
  `t <= 0`). It differs for a restored region whose `passed` word is true with an accumulated
  time short of the threshold, which the validator accepts and which today is cleared at the
  edge. This note recommended keeping the rule as ruled and documenting the limit: the case
  needs a negative model clock and an accumulated time in a window under four units wide, and
  the alternative changes what a restored region does.

  **Accepted as recommended (lead session, 2026-12-04); not an owner ruling.** The owner was
  told and can still overrule. The build implements the rule as ruled at both sites and
  states the limit in the block's rustdoc and the execution profile.

## Not verified here

No engine code is in this PR. The measurements of sections 1 and 2 are those of the evidence
report on issue #883, made on one architecture (aarch64 macOS) with a probe that switched the
comparison at run time, on a local branch that is not pushed; the build carries the same cases
as permanent tests. The probe's output table, from which the per-start percentages of section 1
and the unit counts of section 2.2 are aggregated, is not committed and is not in the report on
the issue. In that probe the cap was `d/2`; `d/4` was checked only in `f64` arithmetic outside
the engine (section 2.3), as were the helper's `ulp` and the two examples of section 2.4. The
frame-step bound of section 2.4 and the added liveness step of section 5 are arguments; the
reviewer's exhaustive small-format run of the latter is theirs, not repeated here. The five classes of section 4 that
were read (`Proof`, `TimerAccumulating`, `TrueHoldWithReset`, `VariablePulse`, `MovingAverage`)
were not run under the rule. The lemma and the two-to-three-unit bound of section 2.2 are
arguments. The rule was not run through `oce-conformance`'s `conformance` binary in its final
two-term form (its two terms were, separately and as a maximum), nor through `oce-graph`,
`oce-cxf`, `oce-validate`, the leverage crates, the `strict_bits` binary or the separate
`per_block_*` binaries. The golden generator was not run, and the completeness of section 6's
site list rests on a text sweep. A second architecture and the
strict-bit cells run in CI on the build PR; until then cross-architecture identity of the helper
rests on its using only correctly rounded basic operations. OpenModelica was not re-run: the
tool side is the committed 0.1 s tables.
