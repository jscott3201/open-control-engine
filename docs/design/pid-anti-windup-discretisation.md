# Discretising the PID anti-windup term

**Proposal for review, [#1132](https://github.com/jscott3201/open-control-engine/issues/1132).**
Measured on `development` at 0.12.0. The pull request that adds this note changes no behaviour and no
golden: it adds the tests that record what the block does today and asks the owner to choose
among the options below. The [execution profile](../execution-profile.md) stays the authority
for shipped behaviour.

## What the block does today

`CDL.Reals.PID` and `PIDWithReset` (`crates/oce-blocks/src/pid.rs`) advance the integral state
`xI` once per frame by a forward-Euler step whose slope contains the back-calculation term:
`xI' = xI + dt·(k/Ti)·(e − (y_u − y)/(k·Ni))`, with `y_u = P + D + xI` and `y` its limited value.
While the output is limited this is an affine map about a fixed point (`yMax − (P + D) + k·Ni·e`
at the high limit) with the factor **`1 − dt/(Ti·Ni)`**. The vendored `PID.mo` states the same
equations in continuous time and documents `Ni·Ti` as the time constant of the anti-windup
compensation; there the state decays to the fixed point for any step a solver takes. The frame
map contracts only for `dt < 2·Ti·Ni`.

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
| 2.2 | defaults (`Ti = 0.5 s`) at **1 s** | bounded in `[−2, 3]`, never settles | dips: 0.13 at frame 7, then about one frame in four |
| 4.4 | defaults at **2 s** | grows ×3.44 a frame | flips 1, 0, 1, 0 from frame 3 |
| 10 | `Ti = 10 s` at 90 s | grows ×9 a frame | flips 1, 0 from frame 3 |

The bound is `dt = 2·Ti·Ni`, independent of `k`, `e` and the limits. Three things the issue did
not say. (1) Just past the bound the state is caught by the band between the limits and stays
bounded while the output chatters; in a Python model of the default case growth without bound
starts between `dt/(Ti·Ni)` = 2.2 and 2.4. (2) A grown state does not recover: with the error
back at zero the state alone keeps the output limited, so the expanding map keeps acting, and
the output keeps flipping. At 1 s frames the released output holds wherever the swing left it
(0.445 after ten frames of error; the continuous model gives 0.8). (3) At 2 s frames the state
passes `f64::MAX` after about 574 frames (19 minutes): reference execution then emits NaN, and
checked execution, the host default, refuses that frame and every later one with a numeric fault
in the controller's update. That refusal is the only signal a host gets. No load warning or
frame diagnostic exists, and `PIDWithReset` behaves the same (a reset re-seats the state for one
frame). The derivative filter is implicit (`x' = (x + a·e)/(1 + a)`, `a = dt·Nd/Td`) and was
measured monotone for `a` from 0.5 to 1e9: it has no bound.

**The corpus already shows it.** `docs/verification-evidence.md` labels eight golden signals
`frame_rate_dependence`, by the criterion `k·dt/Ti ≥ 2`. The criterion this note measures is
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
`Ti = 0.5 s`, the class default that upstream G36 classes pass through (`FreezeProtection` twice,
both return-fan controllers, the two separated minimum-outdoor-air limits, and the economizer
controller's damper limit as the fixture sets it): 0.9 s. The others are 36 s (`vav_single_zone`),
54 s (Building 33) and 108 to 1620 s. All five sub-second fixture instances run past their bound
in the goldens: three at 60 s frames (`dt/(Ti·Ni)` = 133) and two at 1 s (2.2). The remaining
fixture goldens run at 1 or 60 s with `dt/(Ti·Ni)` of 0.22 or less, and the fine-step freeze
protection golden at 1/16 s (0.14). So the defect is reachable from upstream defaults at any
frame of 1 s or slower, and no sequence in the library is exposed today.

## Options

| | (a) implicit step of the anti-windup term | (b) conditional integration | (c) diagnostic only |
| --- | --- | --- | --- |
| Stable at any `dt` | yes: the frame map never expands, and contracts by `1/(1 + dt/(Ti·Ni))` while limited | yes | no |
| Continuous CDL model as `dt → 0` | converges to it, first order, as today | converges to a different model: `Ni` stops meaning anything | as today |
| Fixed point while limited | the continuous one, at every `dt` | none (state frozen) | the continuous one, inside the bound only |
| Frames inside the limits | bit-identical to today | bit-identical | identical |
| Goldens | the limited frames move (below) | the limited frames move | none |
| State layout, formats | unchanged | unchanged | a once-per-instance warning needs a state word |
| Strict-bit determinism | one more division and product, no `libm` | comparisons only | unchanged |

**(a), exactly.** With this frame's `e`, `S = P + D`, state `xI`, and `a = dt/(Ti·Ni)`:

1. `xI* = xI + ((k/Ti)·e)·dt`: today's operations with the correction at zero, through the same
   four `Expression` sites (`IntegralGain`, `IntegralSlope`, `IntegralIncrement`, `IntegralSum`).
2. `w = S + xI*`. If `w > yMax` take `L = yMax`; else if `w < yMin` take `L = yMin`; otherwise
   store `xI*`.
3. In a limited case store `(xI* + a·(L − S)) / (1 + a)`.

This is the backward-Euler solution of the back-calculation term with `e` and `S` held at the
frame's values. The equation `x + a·(S + x − lim(S + x)) = xI*` has a strictly increasing left
side, so it has one solution, and comparing `w` with the limits selects its branch exactly; no
iteration is needed. The map from `xI` to the stored value is continuous and never expands a
difference; for large `dt` it lands on the continuous fixed point `L − S + k·Ni·e`. A frame
whose unlimited output is inside the limits before and after the step stores the same bits as
today (the correction today is `e − 0/(k·Ni) = e`). **It is not achievable to keep every
currently unlimited frame identical and keep the map continuous:** a frame that enters or leaves
a limit differs. A variant that branches on this frame's limiter instead of `w` keeps entering
frames identical, but its map jumps by up to `k·e·dt/Ti` at the limit, so it is not proposed. The
reset frame is unchanged: it stores `y_reset − S` without a step. The first frame has `dt = 0`,
so `a = 0` and it stores `xI` (the build pins the sign of a zero). A NaN `w` compares false twice
and stores `xI*`, which is NaN whenever `e` is.

**Numeric probe hooks.** Steps 2 and 3 need about five new `Expression` identifiers (the
predicted output, `Ti·Ni`, the step ratio, the headroom `L − S`, the implicit quotient), appended
after 123. `AntiWindupNumerator`, `AntiWindupDenominator`, `AntiWindupCorrection` and
`CorrectedIntegralError` (117 to 120) lose their only site; `oce-graph`'s witness test requires a
faulting witness for every identifier, so they are removed or the build keeps a site for them.

**What moves under (a)**, measured by running a throwaway prototype of the three steps (not
committed) against six crates' suites. Every failure is a pinned value on a limited frame:

- **G36 references, 7 of the 11 that hold a PI:** `cooling_only_controller`,
  `cooling_only_dampers`, the single-damper economizer controller, `multizone_vav_freeze_protection`
  (and its fine-step golden), both return-fan references and `thermal_zones_control_loops`.
  Unmoved, because their PI is never limited in the golden: `multizone_vav_supply_fan`,
  `multizone_vav_supply_signals`, `multizone_vav_economizer_limits_common`, `vav_single_zone`.
- **Unit goldens:** `CDL/Reals/PID/pi_recurrence` from its fifth row (`PIDWithReset`'s scenario
  shares the test and was not reached). The golden generator's own PI oracle
  (`tools/golden-gen/src/reals_pid.rs` and the sequence references) takes the same step.
- **Tests:** `oce-conformance` 23 of 401 (the fixtures above through their determinism, funnel
  and oracle tests, and the blob round trip); `oce-api` 9 (the same fixtures and the blob
  dual-path run); `oce-graph` 3 (the expression witnesses, one state-write scenario, the blob
  goldens' frame run); `oce-replay` 2 (the controller day); `oce-blocks` 3 hand-derived traces
  (`pid_anti_windup_leaves_saturation_promptly`, `reset_outside_the_limits_is_clamped_at_the_event`,
  the non-finite reset parameter path), besides this pull request's own.
- **Building 33 (`oce-verify`), 7 tests:** the day receipt and curves, the transcription, and the
  OpenModelica comparisons, which pin where the integration difference peaks (0.0277 at 187 s
  today; under the prototype the peak is at 202 s). Its size against OpenModelica under (a) was
  not measured here.

Not run against the prototype: the golden generator's workspace, `oce-cli` and `oce-author`.

**Validation.** (1) `g36_freeze_protection_heating_coil_continuous_time.rs` already solves the
upstream PI in closed form and bounds the golden by a per-row forward-Euler error; the build
re-derives the bound for the implicit map (Lipschitz constant at most 1) and is expected to hold
the 60 s column to the closed form as well, which today departs from it by a full 1.0. (2) The
OpenModelica 1.25.1 evidence stays: under the prototype the `Ti = 1e20 s` pilots still pass and
the Building 33 valve still agrees with OpenModelica at each reset and on every frame no integral
reaches. (3) A new pilot on the existing
`tools/openmodelica-event-reference` harness: the default PI held at its limit and released,
sampled at 0.25, 1 and 2 s. Its released output is 0.8; the engine under (a) must settle there at
all three, where today it gives 0.8, 0.445 and a flipping limit. (4) The tests this pull request adds
are flipped: each one marked as pinning a defect asserts the continuous behaviour instead.

**(b)** freezes the integral while the output is limited and the error pushes further out. It is
the common PLC remedy and is stable, but it replaces the model CDL specifies with another one,
so an engine and a Modelica tool would disagree on every release from a limit at any step size.
**(c)** cannot be a load-time check as the facade stands: the engine learns the frame period
from the times the host passes, frame by frame. It would be a run-time warning the first time
`dt > 2·Ti·Ni` (a state word and a new warning code), or the bound reported per controller in
the load report for the host to compare. Either leaves the output wrong.

## Other state steps in `oce-blocks`

| Class | Step | Condition against the frame period |
| --- | --- | --- |
| `Reals.PID`, `PIDWithReset`: integral | explicit, anti-windup inside the slope | **unstable for `dt > 2·Ti·Ni` while limited**; overshoots its fixed point for `dt > Ti·Ni` |
| `Reals.PID`, `PIDWithReset`: derivative filter; `Reals.Derivative` | implicit one-pole | none. Accuracy: an input step of `Δ` gives one frame of `k·Nd·Δ` (`(k/T)·Δ`), whatever `dt` |
| `Reals.IntegratorWithReset` | explicit sum `y + k·u·dt` | none in the block (no state in the slope); first-order accurate |
| `Reals.MovingAverage` | the same sum, then a windowed difference | none; first-order accurate, the window resolved by the frames inside it |
| `Reals.LimitSlewRate`, `Reals.Ramp` | implicit one-pole, then the increment clamped | none |
| `Logical.Timer`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Proof`, `VariablePulse` | elapsed-time sums | none; frame-grid expiry is the [dwell note](dwell-expiry-tolerance.md)'s subject |
| `Discrete.*`, `Reals.Sources.*`, `Logical.Sources.*` | sample index or closed form in `t` | none |

So the integral of the two PID classes is the only block-level explicit step with a stability
bound. A loop the sequence itself closes through an `IntegratorWithReset` or a `UnitDelay` is
forward Euler of that loop, with a bound set by the loop's own gain; that is a property of the
sequence and its frame period, and no block can see it.

## Recommendation

Build **(a)**. It is the only option that keeps the continuous model's meaning (the same fixed
point, `Ni` still the anti-windup time constant) at every frame period, it needs no solver, no
`libm` call and no state word, and it leaves every frame inside the limits bit-identical. After
(a) no block-level bounded explicit step remains, so a load-time diagnostic paired with it would
have nothing to report; the follow-up it does justify is one sentence in the execution
profile that a frame period above `Ti·Ni` resolves the anti-windup transient in a single frame.

Questions for the owner:

1. Build (a) as specified above, with the predictor `w` selecting the branch?
2. The goldens listed under (a) are regenerated and the `frame_rate_dependence` label is re-derived
   (the 60 s freeze-protection column would then follow the closed form). Agreed?
3. No format changes its bytes, but stored integral words mean a different trajectory. Does the
   change take the 0.13.0 version bump of standing rule 10, or ride the next format change?
4. The retired `Expression` identifiers 117 to 120: remove, or keep reserved?
