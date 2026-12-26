# Discretising the PID anti-windup term

**Design note for [#1132](https://github.com/jscott3201/open-control-engine/issues/1132), measured
on `development` at 0.12.0.** The pull request that adds it changes no behaviour and no golden:
it adds the tests that record what the block does today. The owner ruled on 2026-12-17, after
the note's review: continuous blocks are held to the **block-wise hold** reference (each block
treats its inputs as held between frames and computes its own exact response to them); the PID
integral takes the **exact held-input step**, option (d) below, not backward Euler; and that step
is built **once, in the same change as the input-hold convention** for all integrating blocks,
so each golden is re-blessed one time. This note is the PID part of that design. The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour.

> **Built on 2026-12-25 in [#1214](https://github.com/jscott3201/open-control-engine/issues/1214).**
> The step is the one of the [step note](pid-held-input-step.md), not the forms below, and the
> convention is the [hold note](block-wise-hold.md)'s. "Today" in this note is 0.12.0, and the
> present tense of the next two sections with it: at any frame period the state now decays to its
> fixed point by `exp(−dt/(Ti·Ni))`, so none of the rows below repeats. The tests this note added
> are flipped, and five of the eight labels are gone. The three of the return-fan direct-pressure
> sequence remain for another reason: the error of that PI comes from a `MovingAverage`, which
> moves between frames.

## What the block does today

`CDL.Reals.PID` and `PIDWithReset` (`crates/oce-blocks/src/pid.rs`) advance the integral state
`xI` once per frame by a forward-Euler step whose slope contains the back-calculation term:
`xI' = xI + dt·(k/Ti)·(e − (y_u − y)/(k·Ni))`, with `y_u = P + D + xI` and `y` its limited value.
Frame `n` uses its own error `e(n)`, its own `S(n) = P + D` and `dt = t(n) − t(n−1)`: each error
is credited to the interval before its frame. While the output is limited the step is an affine
map about a fixed point (`yMax − S + k·Ni·e` at the high limit) with the factor
**`1 − dt/(Ti·Ni)`**. The vendored `PID.mo` states the same equations in continuous time and
documents `Ni·Ti` as the time constant of the anti-windup compensation; there the state decays
to the fixed point for any step a solver takes. The frame map contracts only for
`dt < 2·Ti·Ni`.

The issue's reading of the code is **confirmed** in the engine, through the block and through
`oce-api` frames (`pid_anti_windup_tests.rs`, `pid_anti_windup_frame_period.rs`). Constant error
`e = 2`, limits `[0, 1]`, `k = 1`, `Ni = 0.9`, so the continuous model holds `y = 1` with
`xI → 0.8`:

| `dt/(Ti·Ni)` | Case run | Integral state | Output |
| --- | --- | --- | --- |
| 0.5, 0.56, 1.1 | `Ti = 10 s` at 4.5 s; defaults at 0.25 and 0.5 s | settles at 0.8 (monotonically up to 1, alternating above) | 1 |
| 1 | `Ti = 10 s` at 9 s | 0.8 after one step | 1 |
| 1.9 | `Ti = 10 s` at 17.1 s, `k` = 0.1, 1, 10 | factor −0.9 measured; settles | 1 |
| 2 | `Ti = 10 s` at 18 s | alternates 0, 1.6 indefinitely | 1 |
| 2.1 | same, 18.9 s | factor −1.1 measured | 1 while limited |
| 2.2 | defaults (`Ti = 0.5 s`) at **1 s** | bounded in `[−2, 3]`, never settles | dips: 0.13 at frame 7, then about one frame in three |
| 4.4 | defaults at **2 s** | grows ×3.44 a frame | flips 1, 0, 1, 0 from frame 3 |
| 10 | `Ti = 10 s` at 90 s | grows ×9 a frame | flips 1, 0 from frame 3 |

The bound is `dt = 2·Ti·Ni`, independent of `k`, `e` and the limits. Beyond the issue:

- **Just past the bound the state can stay bounded**, caught by the band between the limits,
  while the output chatters. Where growth without bound starts depends on the error: in a
  Python model of the default case, near 2.4 for `e = 2`, 2.2 for `e = 5` and close to 2 for
  large errors.
- **A grown state does not recover.** With the error back at zero the state alone keeps the
  output limited, so the expanding map keeps acting and the output keeps flipping. At 1 s frames
  the released output holds wherever the swing left it (0.445 after ten frames of error; the
  continuous model gives 0.8).
- **Overflow is the only signal.** At 2 s frames the state passes `f64::MAX` after about 574
  frames (19 minutes): reference execution then emits NaN, and checked execution, the host
  default, refuses that frame and every later one with a numeric fault in the controller's
  update. No load warning or frame diagnostic exists.
- **Uneven frames multiply their factors.** Frames alternating 0.25 s and 1.5 s (mean 0.875 s,
  inside the bound) expand by `(1 − 5/9)·(1 − 10/3) = −1.04` a cycle; 0.5 s and 1 s contract.
- `PIDWithReset` behaves the same (a reset re-seats the state for one frame); equal limits hide
  the growth behind a constant output; a derivative kick does not stop it. The derivative filter
  is implicit (`x' = (x + a·e)/(1 + a)`, `a = dt·Nd/Td`), measured monotone for `a` from 0.5 to
  1e9: it has no bound.

**The corpus already shows it.** `docs/verification-evidence.md` labels eight golden signals
`frame_rate_dependence`, by the criterion `k·dt/Ti ≥ 2`. The criterion measured here is
`dt/(Ti·Ni) ≥ 2`, which names the same eight today because they all have `k = 1`. One of them,
`multizone_vav_freeze_protection/heating_coil_command`, is checked in as `1, 0, 1, 0, …` at 60 s
frames: the flipping output above, pinned as a golden.

## Exposure

| Corpus | PID instances | With an integrator | `2·Ti·Ni` < 1 s | < 5 s | < 60 s |
| --- | --- | --- | --- | --- | --- |
| G36 fixtures (`crates/oce-cxf/tests/fixtures/g36`, 14 documents hold one) | 18 | 15 (all PI; 3 are P) | 5 | 5 | 6 |
| Vendored `.mo` classes and their modelica-json translations, at declared defaults | 16 | 13 | 6 | 6 | 7 |
| Building 33 valve (`oce-verify`), `Ti = 30 s`, its OpenModelica frames 5 s apart | 1 | 1 | 0 | 0 | 1 |
| Four other tracked CXF documents (authoring, import and export fixtures, `Ti` 20 to 300 s) | 4 | 3 | 0 | 0 | 1 |
| `open-control-library` at `d660aa3` (640 CXF documents) | 0 | 0 | — | — | — |

Every `Ni` is the default 0.9 and no instance is PD or PID. The bounds below 1 s are all
`Ti = 0.5 s`, the class default that upstream G36 classes pass through: 0.9 s. The others are
36 s (`vav_single_zone`), 54 s (Building 33) and 108 to 1620 s. All five sub-second fixture
instances run past their bound in the goldens: three at 60 s frames (`dt/(Ti·Ni)` = 133) and two
at 1 s (2.2). The remaining fixture goldens run at `dt/(Ti·Ni)` of 2/9 or less. So the defect is
reachable from upstream defaults at any frame of 1 s or slower, and no library sequence is
exposed today.

## The step to build: the exact held-input response (d)

Over one interval of length `h` the block's inputs are held, so `e`, `P = k·e` and the limits
are constants. Write `T = Ti·Ni`, `r = k·e/Ti`, `c = k·Ni·e`, and `w = y_u − L` for the signed
excess over the limit `L` in force.

**P and PI modes (`S = P`, constant): exact, closed form.**

- Between the limits: `xI(t) = xI + r·t`. It reaches the limit `r` points at after
  `t_b = (L − y_u)/r`; with `r = 0` it never does.
- Limited at `L`: `xI(t) = F + (xI − F)·exp(−t/T)` with `F = L − S + c`, the continuous fixed
  point; equivalently `w(t) = c + (w − c)·exp(−t/T)`. The output leaves the limit only when the
  error pushes back (`c` and `w` of opposite sign), after `t_s = T·ln(1 + w/(−c))`. With `c = 0`
  the excess decays toward the limit and never reaches it.
- **At most two switches in an interval.** Under a held error `y_u` is monotone in each regime,
  it crosses the band only in the direction of `e`, and the limit the error pushes toward is
  absorbing because its fixed point lies beyond it. The longest history is: limited, leaving;
  across the band; limited at the other side. No iteration. With equal limits the two limited
  regimes share one equation and the interval is a single exponential.
- Evaluated as `xI + (F − xI)·(−expm1(−h/T))`, a zero interval returns `xI` and a long one
  lands on `F`. Verified against a fine-step integration of the equations on 300 random cases
  (agreement to the fine step's own error; never more than two switches).

**PID mode: exact within a regime, not at the switch.** With `e` held the derivative
filter is `x(t) = e + (x − e)·exp(−t/τ)`, `τ = Td/Nd`, so `S(t) = P + D₀·exp(−t/τ)` decays
inside the interval. Between the limits `xI` is unaffected. Limited, the state is still closed
form, written so that it has no singularity where the two time constants meet:

`xI(t) = F∞ + (xI − F∞)·exp(−t/T) − D₀·(t/T)·exp(−t/T)·φ(t·δ)`, with `F∞ = L − P + c`,
`δ = (T − τ)/(T·τ)`, `φ(z) = expm1(−z)/(−z)` and `φ(0) = 1`.

This is the textbook two-exponential form `F∞ + B·exp(−t/τ) + (xI − F∞ − B)·exp(−t/T)`,
`B = D₀·τ/(T − τ)`, rearranged. That form must not be evaluated: its two `B` terms cancel as
`T → τ`, and a test for exact equality misses a nominally resonant tuning because `Ti·Ni` and
`Td/Nd` round separately (`Ti = Ni = Td = 0.1`, `Nd = 10` gives `T = 0.010000000000000002`
against `τ = 0.01`, where it returns −0.5 for a true −0.7358 at `D₀ = 2`, `t = 0.01`, `xI = F∞ = 0`). At
resonance, `Nd/Td = 1/(Ti·Ni)`, `φ = 1`: the coefficient of `exp(−t/T)` is `(xI − F∞)` and the
derivative contributes `−D₀·(t/T)·exp(−t/T)`. One formula, no branch on equality; re-derived
here and checked against a fourth-order fine-step integration at, near and far from resonance.

But `y_u` is then a sum of exponentials, or of an exponential and a line, and it is not
monotone: **the switch instant has no elementary closed form**, and the two-switch argument
fails. What is established (re-derived here, and verified independently in the review of
`docs/design/cdl-semantics-audit.md`, PR #1152): within one regime piece the unlimited output
has at most one extremum, whose instant is closed form (one `ln`), so at most two crossings per
piece, each bracketed by the piece's ends and that extremum. No bound on the number of pieces in
one interval is proven; that review's piecewise model reached four switches in 5 of 120 random
cases. So the step carries a switch cap. At the cap, checked execution refuses the frame with a
typed numeric fault; reference execution has no fault channel, so there the remainder of the
interval is taken in the regime reached (open question 1). At each switch the regime is carried
across, not re-classified from the rounded state: enter the limited regime with `w := 0` (and
the band at the limit exactly), as `ContinuousPi::advance` in the freeze-protection
continuous-time conformance oracle already does, so a state that rounds back past a limit cannot
re-enter the regime it just left.

**Edges.** The reset frame is unchanged: the step over the interval ending at the event is
discarded and the state is set to `y_reset − S`. The first frame ends no interval and stores the
start value. The facade refuses time that runs backwards, and the step requires `h ≥ 0`.
Non-finite values follow one rule, which is today's observable one: **a NaN in `xI`, `e` or `S`
makes the stored state NaN on every frame, an equal-time frame (`h = 0`) and the first frame
included** (today `slope·0` is NaN for a NaN slope, in `forward_euler_accumulate`); the regime
test is written so that a NaN excess propagates, where option (a) would keep a finite state
under a NaN `S`. Only with all three finite does `h = 0` leave the value of `xI` unchanged. An
infinite state stays non-finite and checked execution refuses it, as today. Uneven frames need
nothing special: each interval is solved for its own `h`, and two intervals under one held input
equal one interval of their sum up to rounding, which removes the product-of-factors effect
above and is a property the build tests.

**`libm` and strict-bit determinism.** The step needs `exp` (or `expm1`) on every limited frame
and `ln` (or `log1p`) on a frame that leaves a limit. `crates/oce-blocks/src/math.rs` is the one
place the crate gets such functions: it re-exports `exp` and `log` from the pinned pure-Rust
`libm` 0.2.16 (workspace dependency with `default-features = false`, so no architecture
intrinsics), and they are used today by `Reals.Exp`, `Reals.Log` and the psychrometric blocks
only. `expm1` and `log1p` exist in that `libm` but are not exported or observed yet.
`docs/strict-bit-evidence.md` is explicit that cross-architecture identity of these functions is
a pinned observation over a corpus, re-established by the per-PR native matrix, not a guarantee
for arbitrary inputs. So (d) is admissible on the existing path, but it is the first use of a
transcendental inside controller *state*, where a one-unit difference would be carried forward
instead of appearing in one output. The evidence has to be extended to cover it (question 3).

**Cost per frame.** Between the limits and staying there: today's multiply and add, plus one
multiply and two comparisons to rule out a crossing. Limited and staying: one `expm1`. Worst
case (leave one limit, cross, reach the other): one `log1p`, one division, one `expm1`. About a
dozen new `Expression` identifiers; 117 to 120 lose their only site.

**Which frames keep their bits.** For the same incoming state, held error and interval, a frame
that stays between the limits stores the same bits as today (`xI + ((k/Ti)·e)·h`, the same four
operations). That is a statement about one frame. A trajectory is unchanged only if it never
reaches a limit and the input-hold convention pairs each error with the same interval as today,
which holds for a constant error only. The prediction, not yet measured, is that every golden
that holds a PI moves.

**What this step needs from the input-hold decision**, and does not decide: which interval a
sample is credited to (the `INPUT-HOLD` row of `docs/design/cdl-semantics-audit.md`, PR #1152,
proposes `e(k)` over `[t(k), t(k+1)]`, which means storing the held error: a state word, and
the version bump of standing rule 10); whether the stored value is the input before or after event iteration at `t(k)` (the plan, provisional,
lands this step before event iteration, so until then it is the frame's single-pass input);
that the output of frame `k` is `lim(P(k) + D(k) + xI(t(k)))` with `xI` already advanced to
`t(k)`; where the held value restarts at a reset and at the first frame; and the derivative
filter's own exact step, shared with `Reals.Derivative`.

## Alternatives considered

| | Stable at any `dt` | Against the block-wise hold reference | Why not |
| --- | --- | --- | --- |
| (a) Backward Euler on the anti-windup term | yes; contracts by `1/(1 + dt/T)` while limited | first order; right fixed point at every `dt` | not the exact response the ruling asks for |
| Sub-stepped forward Euler | yes with enough sub-steps | first order per sub-step | work grows with `dt/T` (134 sub-steps at 60 s and `Ti = 0.5 s`), so a long host gap needs a cap and a fallback |
| Trapezoid | yes, but the factor tends to −1 | second order while smooth | rings for many frames at large `dt/T` (−0.97 at 60 s); implicit through the limiter |
| (b) Conditional integration | yes | a different model: `Ni` stops meaning anything | disagrees with a Modelica tool on every release from a limit |
| (c) Diagnostic only | no | unchanged | leaves the output wrong; the engine learns the frame period only frame by frame, so it could not be a load-time check |

**(a) as reviewed.** `xI* = xI + ((k/Ti)·e)·dt`; `w = S + xI*`; inside the limits store `xI*`,
otherwise `(xI* + a·(L − S))/(1 + a)` with `a = dt/T`, which is the existing implicit
first-order helper applied to `xI*` (about seven probe sites in all). The review re-derived it
and confirmed, by hand and on 200,000 fuzz cases: the implicit equation has one solution and `w`
selects its branch (also on a limit exactly, and with equal limits); the map is continuous and
never expands; it is first order as `dt → 0`. Its reading: the step of frame `k` uses `e(k)` and
`S(k)` with `a` from the interval that ended at `k`, and assumes `dt ≥ 0`. Per frame, and for the
same incoming state, a frame inside the limits before and after the step is bit-identical to
today; a trajectory is identical only if it never reaches a limit. It stays the fallback if (d)
cannot be qualified.

**Blast radius, measured for (a)** with a throwaway prototype (not committed) against six
crates' suites; it is a floor for (d), which also moves unlimited frames once the input-hold
convention changes. Moved: 7 of the 11 G36 references that hold a PI (`cooling_only_controller`,
`cooling_only_dampers`, the single-damper economizer controller, freeze protection and its
fine-step golden, both return-fan references, `thermal_zones_control_loops`; unmoved because
never limited: supply fan, supply signals, economizer limits, `vav_single_zone`); the unit golden
`CDL/Reals/PID/pi_recurrence`; tests in `oce-conformance` (23), `oce-api` (9), `oce-verify` (7,
Building 33), `oce-graph` (3), `oce-replay` (2) and three hand-derived traces in `oce-blocks`.
Building 33 kept its agreement with OpenModelica at each reset. Not run: the golden generator's
workspace, `oce-cli`, `oce-author`.

## Validation of (d)

1. `g36_freeze_protection_heating_coil_continuous_time.rs` already solves the upstream PI in
   closed form on held inputs, and bounds today's golden by a forward-Euler error. Under (d) the
   engine is that solution: the comparison should tighten from an Euler bound to rounding, at 60 s
   as at 1/16 s, and the `frame_rate_dependence` label should go.
2. OpenModelica 1.25.1 on the existing `tools/openmodelica-event-reference` harness: the default
   PI held at its limit and released, and a leave-cross-reach case, sampled at 0.25, 1 and 2 s.
   With inputs held between frames the engine must agree to the solver's tolerance at every
   frame period. Building 33 and the `Ti = 1e20 s` pilots are re-run.
   (Done on 2026-12-25 with OpenModelica 1.27.1, issue #1216:
   [evidence](../verification-evidence.md#the-pid-classes-against-openmodelica-and-the-reference).)
3. A step-splitting property test (one interval against the same interval in parts), a fuzz
   against a fine-step reference for PID mode, and the strict-bit corpus of question 3.
4. The golden generator derives the same response in its own arithmetic form (the
   anti-tautology firewall), and the tests this pull request marks as pinning a defect are
   flipped to the continuous values their rustdoc states.

## Other state steps in `oce-blocks`

| Class | Step today | Condition against the frame period |
| --- | --- | --- |
| `Reals.PID`, `PIDWithReset`: integral | explicit, anti-windup inside the slope | **unstable for `dt > 2·Ti·Ni` while limited**; overshoots its fixed point for `dt > Ti·Ni` |
| `Reals.PID`, `PIDWithReset`: derivative filter; `Reals.Derivative` | implicit one-pole | none. Accuracy: an input step of `Δ` gives one frame of `k·Nd·Δ` (`(k/T)·Δ`), whatever `dt` |
| `Reals.IntegratorWithReset` | explicit sum `y + k·u·dt` | none in the block (no state in the slope); first-order accurate |
| `Reals.MovingAverage` | the same sum, then a windowed difference | none; first-order accurate, the window resolved by the frames inside it |
| `Reals.LimitSlewRate`, `Reals.Ramp` | implicit one-pole, then the increment clamped | none |
| `Logical.Timer`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Proof`, `VariablePulse` | elapsed-time sums | none; frame-grid expiry is the [dwell note](dwell-expiry-tolerance.md)'s subject |
| `Discrete.*`, `Reals.Sources.*`, `Logical.Sources.*` | sample index or closed form in `t` | none |

(Issues #1212, #1213 and #1214 have since replaced every step of the first five rows, and that of
`TimerAccumulating`, with the exact response to a held input. None has a stability bound.)

The integral of the two PID classes is the only block-level step with a stability bound. A loop
the sequence itself closes through an `IntegratorWithReset` or a `UnitDelay` has a bound set by
the loop's own gain; that is a property of the sequence and its frame period, outside the
block-wise reference, and no block can see it.

## Decided, and open when this was written

**Decided (owner, 2026-12-17):** block-wise hold is the reference; (d) is built; it lands in one
change with the input-hold convention; this pull request lands first as tests and this note.

Open, each with a recommendation:

1. **Switch instants in PID mode.** Recommended: keep the per-regime closed forms; bracket each
   crossing at the closed-form extremum and bisect with a fixed iteration count (deterministic,
   no tolerance); keep the switch cap until a bound on switches per interval is proven, with a
   typed refusal in checked execution and the regime-reached fallback in reference execution;
   state the bisection residual and the cap in the execution profile. Alternative: hold `S` at
   its interval-start value in that mode and document it as approximate. No tracked or library
   sequence uses the mode (PD has no integral to switch).
2. **`expm1` and `log1p`, or `exp` and `log`?** Recommended: `expm1` and `log1p`, added to
   `math.rs`. They keep precision when `h/T` or `w/c` is small, a zero interval then returns
   the state and a long one lands on the fixed point to rounding without a branch for either,
   and the PID-mode form above needs `expm1` for `φ`.
3. **Strict-bit evidence for a transcendental in state.** Recommended: the build adds limited
   and leaving PI frames to the strict-bit corpus and its four native cells before the goldens
   are re-blessed. The standing rule lets those tests change only when an issue says so, so the
   build issue has to say it.
4. **`Expression` identifiers 117 to 120** lose their site. Recommended: remove them, since the
   witness test in `oce-graph` requires a live site for every identifier.

All four are settled since: 1 by the four-switch bound of the hold note (its D1), which needs no
cap; 2 by its D3; 3 by its D4; 4 by its D5, whose errata list the thirteen identifiers that went.
