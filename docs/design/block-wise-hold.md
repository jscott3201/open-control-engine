# Block-wise hold for continuous blocks

**Design note for [#1160](https://github.com/jscott3201/open-control-engine/issues/1160), slice 7
of the 0.13.0 core correctness pass.** It designs the `INPUT-HOLD` and `FT-EXTRA` rows of the
[CDL semantics audit](cdl-semantics-audit.md) and completes the
[PID note](pid-anti-windup-discretisation.md). It changes no code, golden or published claim.
Its build is slice 12,
[#1165](https://github.com/jscott3201/open-control-engine/issues/1165); slice 11,
[#1164](https://github.com/jscott3201/open-control-engine/issues/1164), is scoped from §7 below.
Code is cited at `development` `8e795e34` as `file:line` under `crates/oce-blocks/src/` unless a
crate is named, and Modelica sources by file name under
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/` (pin `a131864`). The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour.

Settled by the owner on 2026-12-17 and not argued here:

- Each continuous block treats its inputs as held between evaluation instants, at the settled
  value at the start of the interval, and computes its own exact response to that held input.
  Open chains stay block-wise with a first-order bound (`CT-CHAIN`).
- The PID integral takes the exact held-input step, built once in slice 12.
- Slice 12 lands before event iteration (slice 13). Until then a block can store only the
  frame's single-pass value.
- Until slice 15 every feedback loop through continuous blocks is refused at load. A loop closed
  only through an enabled `LimitSlewRate` stays refused.
- Time stays `f64` seconds. Formats stay at revision 1; the engine version separates layouts
  (AGENTS.md rules 9 and 10).

**What CDL says.** OBC §7.6 lets an implementation write the elementary blocks its own way, but
it must compute the same response for the same inputs and state. §7.16 gives the model of
computation: variables keep their values until changed, computation at an event instant takes
no time, and the graph from inputs to the outputs that directly depend on them is acyclic.
Section numbers are OBC's; the project has not read the text of ANSI/ASHRAE Standard 231-2026,
and nothing here is a claim about it.

**How the forms were checked.** Every closed form below was compared with a fine-step
fourth-order integration of the vendored equations by a throwaway Python script, kept out of the
tree. That is a check of the mathematics in binary64, not an engine run, and no OpenModelica run
was made for this note. §10 lists what is unverified.

## 1. The convention

Frames are at times `t(k)`; `h = t(k) − t(k−1)` is the step that ends at frame `k`. A continuous
block keeps its state `x` as of `t(k−1)`, after any event there, and one **held word** per input
it integrates: the value `v(k−1)` that input had at frame `k−1`.

| At frame `k` | What happens |
| --- | --- |
| **Advance** | `x⁻ = Φ(x, v(k−1), h)`: the block's exact response over `(t(k−1), t(k)]` to the held value. It reads no connector, only state words and `h`. |
| **Emit** | The outputs are computed from `x⁻` and, where the class feeds through, the inputs of frame `k`. |
| **Update** | A reset or other event at `t(k)` is applied to `x⁻`. The state and `v(k) = u(k)` are stored. |

Today each frame's input is credited to the interval *before* it: the update of frame `k`
computes `dt = t(k) − t(k−1)` from the block's own previous-time word (`dynamics.rs:24`) and steps
with `u(k)`. The two-pass evaluator emits every block from prior state and then updates every
stateful block (`oce-graph/src/tick.rs:489` and `:547`).

**An advance pass (decision of this note, for review).** The evaluator gains a third pass, run
first: one call per continuous block that advances its state words over the step the driver
supplies (slice 11). Emit then reads the advanced state, and update applies events and stores the
held words. The alternative keeps two passes and recomputes the advance in both emit and update,
as `MovingAverage` does today (`reals_moving_average.rs:261` is called from `:274` and `:356`);
that doubles every `expm1` and leaves slice 15 without the hook the audit's §3b asks for ("the
states advance jointly … at the start of frame `k + 1`"). The pass is skipped at the initial
frame, which ends no interval. Its cost is a `Block` method with an empty default and a fourth
value of the fault receipt's pass.

**Rules every class follows.**

| Case | Rule |
| --- | --- |
| First frame | No interval ends, so nothing advances. The block emits from its start value, then stores its state and `v(0)`. |
| `h = 0` (a repeated time) | The advance returns `x` bit for bit when `x` and `v` are finite. The frame's events are evaluated, and `v` is replaced by the new input: the last value supplied at an instant is the one held. |
| Reset at `t(k)` | The reset inputs keep the settled-value rule of issue #800 ([pulse-event inputs](pulse-event-inputs.md)) unchanged. The advance over the interval that ends at the event is computed and then replaced by the reset value, as upstream `reinit` does. The interval after the event starts from the reset value and `v(k)`. |
| NaN held value | Where the block advances, the state is NaN from the next frame on, at `h = 0` too. Every form below is written so the NaN propagates: no comparison is allowed to absorb it. |
| Infinite held value | The IEEE result of the stated form: an infinite state for `h > 0`, NaN at `h = 0` (`∞·0`), except the slew limiters, which move at their finite rate. |
| Checked execution | The state and held words are written through the state probe, so a non-finite held value is refused at the frame that supplies it: the frame at which the same value enters today's step (read from the code, not run). |
| Snapshot, blob, replay | The held words are state words. A snapshot taken between frames restores the pending interval exactly. |

The advance is computed before the frame's inputs are known, so a step whose result is
non-finite faults in Checked execution even when a reset at the same frame would discard it.
Today a reset frame computes no step (`reals_integrator.rs:145`, `pid.rs:396`). Under the
reference the state did reach that value before the event. This is owner question 6.

## 2. The classes

`g(a) = −expm1(−a)` is the fraction of a first-order decay completed after `a` time constants;
`g(0) = 0` and `g` rounds to 1 for `a` above about 37. **Saturation rule:** a decay step is
`x + (target − x)·g`, and when `g` rounds to exactly 1 the step returns `target` itself. Without
the rule a long step lands one unit in the last place from the target in about 6 % of random
cases (`72.0 + (21.3 − 72.0)` is `21.299999999999997`), and `Derivative` with its time constant
at the `1e-13` floor multiplies that by `k/T`: an output of `0.0355` where the exact response is
0. A zero step returns `x` without a branch.

| Class | Interval a sample is credited to today | Becomes | Feedthrough after |
| --- | --- | --- | --- |
| `IntegratorWithReset` | `u(k)` over `(t(k−1), t(k)]`, added after frame `k` emits (`reals_integrator.rs:148`): the output trails by one frame of input after the start and each reset. | `u(k−1)` over `(t(k−1), t(k)]`, visible at frame `k`. | `y_reset_in`, `trigger` (unchanged) |
| PID integral | `e(k)` and `S(k)` over the interval before `k`, explicit (`pid.rs:399`). | `e(k−1)` over `(t(k−1), t(k)]`, exact (§5). | `u_s`, `u_m`, and `trigger` in the modes with an integrator (unchanged) |
| PID derivative filter | `e(k)`, implicit, over the interval before `k` (`pid.rs:429`); frame `k` emits with the state as of `t(k−1)`. | `e(k−1)` over `(t(k−1), t(k)]`, exact decay. | as above |
| `Derivative` | `u(k)` and `T(k)`, implicit, over the interval before `k` (`reals_filters.rs:173`); frame `k` emits with the state as of `t(k−1)` (`:112`). | `u(k−1)` and `T(k−1)` over `(t(k−1), t(k)]`, exact decay. | `k`, `T`, `u` (unchanged) |
| `MovingAverage` | `u(k)` over the interval before `k`, inside the emitted value (`reals_moving_average.rs:264`): the window is shifted one frame. | `u(k−1)` over `(t(k−1), t(k)]`. | **none** (§6) |
| `LimitSlewRate` | An implicit step toward `u(k)` over the interval before `k`, then the increment clamped (`reals_filters.rs:226`, `dynamics.rs:53`). | The exact response to `u(k−1)`, with the one switch inside the step. | `u` (kept, §6) |
| `Ramp` | The same step toward `u(k)`, taken only when `active(k)` is true and not rising (`reals_ramp.rs:79`). | The exact response to `u(k−1)` while `active(k−1)` was true. | `u`, `active` (unchanged) |
| `TimerAccumulating` | An interval counts only when `u` is true at both ends (`logical_timing.rs:189`), so the last interval of each true run is dropped. | An interval counts when `u(k−1)` is true. | `u`, `reset` (unchanged) |

### `IntegratorWithReset`

Source: `der(y) = k·u`, `when trigger then reinit(y, y_reset_in)` (`IntegratorWithReset.mo:26`).

- Advance: `x⁻ = x + (k·v)·h`, the three operations and probe sites of today's step, so a frame
  pairs the same product with a different interval and nothing else moves.
- Emit: `y_reset_in(k)` at a reset, otherwise `x⁻`. Update: store the emitted value and `v = u(k)`.
- First frame: emits `y_start`; a trigger true there does not reset (unchanged).
- The lag `open_modelica_integrator_ramp.rs` documents (one frame of the input held at the start
  or the last reset) goes: with inputs held between frames the engine equals the continuous
  integral at every frame.

### The derivative filter: `Derivative` and the PID's D term

Source: `der(x) = (u − x)/T_nonZero`, `y = (k/T_nonZero)·(u − x)` (`Derivative.mo:33`).

- Held: `u` and the floored time constant `T_nonZero` (never NaN: the floor drops a NaN,
  `reals_filters.rs:25`). `k` enters the output only and is not held.
- Advance: `x⁻ = x + (u_v − x)·g(h/T_v)`, with the saturation rule.
- Emit: `y(k) = (k(k)/T_nonZero(k))·(u(k) − x⁻)`. A step of `Δ` in `u` gives `(k/T)·Δ` at its
  frame, as today, and then decays as `exp(−h/T)` per frame instead of `1/(1 + h/T)`.
- `T = +∞`: `h/T = 0`, the state is frozen, as today. First frame: the seed of the source's
  initial equation from the frame's own inputs (`reals_filters.rs:35`), unchanged.
- The PID's filter is the same step with `u = e` and `T = Td/Nd`, a parameter, so it holds only
  `e` (§5).

### `MovingAverage`

Source: `u = der(mu)`, `y = (mu − delay(mu, delta))/delta`, with the divisor
`time − tStart + 1e-3` until the first window is full (`MovingAverage.mo:35`).

- Advance: `mu⁻ = mu + v·h`; prune and store the checkpoint `(t(k), mu⁻)`.
- Emit: `(mu⁻ − mu(t(k) − delta))/divisor`. Between two checkpoints `mu` is exactly linear under a
  held input, so the linear interpolation (`reals_moving_average.rs:139`) is the exact delayed
  value, also when the step is longer than `delta`. The only approximation left is the
  resource bound `MA-COALESCE`. The divisor rule and its tolerance are unchanged.
- First frame: `y(0) = 0` exactly, for any `u(0)`. Today a non-finite `u(0)` makes it NaN
  (`∞·0` in the step the emit includes).
- The output no longer reads `u(k)`.

### `LimitSlewRate`

Source: `der(y) = clamp((u − y)/Td, fallingSlewRate, raisingSlewRate)` when `enable`, with the
initial equation `y = u` (`LimitSlewRate.mo:35`). Write `d = v − y`, `R` for the rising rate and
`F < 0` for the falling one.

- `F·Td ≤ d ≤ R·Td` (linear region): `y⁻ = y + d·g(h/Td)`, with the saturation rule.
- `d > R·Td`: the output rises at `R` until `t₁ = (d − R·Td)/R`. For `h ≤ t₁`, `y⁻ = y + R·h`.
  Otherwise it enters the linear region at distance exactly `R·Td` from `v`:
  `y⁻ = (v − R·Td) + (R·Td)·g((h − t₁)/Td)`.
- `d < F·Td`: the mirror image with `F`.
- **One switch at most, no iteration.** The linear region is absorbing under a held input: the
  distance to `v` only shrinks. The regime is carried across the switch, not re-classified from a
  rounded state.
- The comparisons are the source's chain, so a NaN `d` takes the last branch and `y⁻` is NaN.
  Today a NaN increment is dropped by `det_max` (`oce-model/src/determinism.rs:60`) and the
  output moves at the falling rate; that changes, in Reference execution only.
- An infinite `v` slews at the finite rate (`t₁` is infinite).
- First frame: `y(0) = u(0)`, the initial equation. Later frames of an enabled block do not read
  `u(k)` at emit. A disabled block is `y = u` at every frame and stores its words unprobed, as
  today (`reals_filters.rs:285`).

### `Ramp`

Source: the same limiter on `y_internal`, `when active then reinit(y_internal, u)`,
`y = if active then y_internal else u` (`Ramp.mo:43`). While `active` is false the source's
`thr` is 0, so `y_internal` is frozen.

- Advance: if the held `active` is true, the `LimitSlewRate` step toward the held `u`; otherwise
  nothing.
- Emit: on a rising `active(k)`, `u(k)`; while active, `y_internal⁻`; otherwise `u(k)`.
- The held `active` is the previous-active word the block already stores
  (`reals_ramp.rs:18`). An inactive block stores its words unprobed, as today (`:162`).

### `TimerAccumulating`

Source: `y = if u then yAcc + time − entryTime else yAcc`, and on `not u`, `yAcc = pre(y)`
(`TimerAccumulating.mo:56`), which keeps the time up to the falling instant.

- Advance: `acc⁻ = acc + h` when the held `u` is true; otherwise `acc`.
- Emit: `y = 0` at a reset, otherwise `acc⁻`.
- `passed`: at a reset `t ≤ 0`; at a rising `u`, the threshold comparison on the accumulated time
  before the new run; otherwise set when `acc⁻` reaches the threshold and `u` is true at either
  end of the interval; otherwise held. The new part is the falling frame: under a held `u` the
  threshold was crossed inside the last interval while `u` was true, and upstream's
  `elsewhen not u` keeps `pre(passed)`. All comparisons stay the
  [dwell-expiry rule](dwell-expiry-tolerance.md).
- The held `u` is the previous-`u` word the block already stores, so this class gains no word.
  Its feedthrough stays as declared: `passed` reads `u(k)`, and the source's `y` depends on `u`
  structurally.

## 3. A `FirstOrderHold` upstream

`Discrete.FirstOrderHold` emits `pre_uSample + pre(c)·(time − tSample)` (`FirstOrderHold.mo:67`):
linear in time between samples, where every other `Discrete.*` output is constant. Under the
ruling a block it feeds treats that signal like any other: it stores the value at each
evaluation instant and holds it. No class inspects its producer, so there is no special case in
code.

The error is the `CT-CHAIN` bound with `L = abs(c)`, the hold's slope
`abs(uSample − pre_uSample)/samplePeriod`:

| Downstream | Error from holding a signal of slope at most `L` over steps of `h` |
| --- | --- |
| `LimitSlewRate`, `Ramp` | at most `L·h` |
| `Derivative` | at most `2·abs(k)/T·L·h` |
| PID, proportional and derivative paths | at most `(k/r)·L·h` and `2·k·Nd/r·L·h` |
| An integrator of gain `k`, the PID integral with gain `k/(Ti·r)` | drift at most `k·L·h·τ/2` over a horizon `τ` |

The integrator figure is exact for a constant slope: the held sum is a left-rectangle rule, and
over `n` steps it is short of `∫c·t dt` by `c·h·τ/2` (checked by the script: `70.0` for
`c = 0.7`, `h = 2 s`, 50 steps). The error is first order in `h` and is removed only by
integrating the chain jointly, which is deferred past 1.0 with `CT-CHAIN`. One G36 fixture,
`multizone_vav_supply_fan`, feeds a `FirstOrderHold` into `PIDWithReset.u_s`; it is on no loop.

## 4. The stored value before event iteration

Until slice 13 the held word stores the value the update pass gathers at frame `k`: the frame's
single-pass value. After slice 13 it stores the settled value. The word and the layout are the
same; only the value written differs.

The two differ wherever a pulse, a sample or a `Pre` output reaches a continuous input: a
converted pulse is held true over the next step where the settled value is false, and a `Pre`
output holds the previous frame's input. They also differ in the fallback cones `EVT-ITERATE`
lists. The audit measured the exposure (its §6); the numbers are taken from there and were not
measured again:

| Corpus | Documents | See a different value in the interim than after slice 13 |
| --- | --- | --- |
| G36 fixtures | 47 | 0. One, `multizone_vav_supply_fan`, under the conservative variant: a `SampleTrigger` reaches `PIDWithReset.u_s` through a `Latch` and a `FirstOrderHold`, which store a level. |
| Vendored modelica-json | 46 | 0 |
| Other tracked CXF documents | 173 | 3: `library_rules/AHU-0004` and its two mutants |
| Library at `d660aa3` | 688 | 60: 11 routines (`AHU-0004`, `CHW-0009`, `FCU-0001`, `HP-0002`, `HW-0001`, `HW-0011`, `PMP-0004`, `RTU-0001`, `TOWER-0003`, `VAV-0005`, `VFD-0004`) and 49 of their mutants |

Every hit is a `Change` or `Edge` pulse, converted to Real and averaged by `MovingAverage`. In
those documents slice 12 moves each counted pulse one frame later: today a pulse at frame `k` is
credited to the interval before `k` and shows at frame `k`; in the interim it is held over
`(t(k), t(k+1)]` and shows at frame `k + 1`, with the same weight on a uniform frame period.
After slice 13 it has no weight, which is why those counters are replaced first
([open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260)) and
their goldens are not re-blessed by slice 13.

## 5. The PID

The [PID note](pid-anti-windup-discretisation.md) derives the step; this section adds what it
left open. Notation is that note's: `T = Ti·Ni`, `τ = Td/Nd`, `r = k·e/Ti`, `c = k·Ni·e`,
`P = k·e`, and `D₀ = k·Nd·(e − x_D)` is the derivative term at the start of the interval.

**State and output.** The block holds one word more: the error `e(k−1)`. Everything the step
needs follows from it and the two states. The advance moves the filter state and the integral
over `(t(k−1), t(k)]`; frame `k` emits `lim(P(k) + k·Nd·(e(k) − x_D⁻) + x_I⁻)`. No regime word
is stored: a new error re-classifies the regime at each frame by the limiter's own comparisons
(`pid.rs:162`). A reset sets `x_I = y_reset − (P(k) + D(k))` from the advanced filter state.

**At most four switches per interval (new; proven here, checked by script).** Let
`σ(t) = r − D(t)/τ`, the slope of the unlimited output `w` between the limits, and
`ε = w − L` the excess at a limit `L`. With `e` held:

- between the limits, `w′ = σ`;
- at a limit, `ε′ = σ − ε/T`.

`D(t) = D₀·exp(−t/τ)` is monotone and keeps its sign, so `σ` changes sign at most once, at
`t_σ = τ·ln(D₀/(r·τ))`, which exists only when `D₀` and `r` have the same sign and
`abs(D₀) > abs(r)·τ`. Take a phase on which `σ > 0` (the other sign mirrors it):

1. Limited at `yMin`, `ε ≤ 0`, so `ε′ > 0`: the excess rises monotonically and the block leaves
   the limit at most once.
2. Between the limits `w` rises monotonically, so it can only reach `yMax`.
3. Limited at `yMax`: at `ε = 0`, `ε′ = σ > 0`, so the output cannot come back. The limit `σ`
   points to is absorbing for the phase.

A phase therefore holds at most two switches, in a fixed order, and an interval at most two
phases: **four switches**. A PI has `D₀ = 0` and one phase, which is the PID note's two.
The script's fine-step integration alone, with no closed form, found at most four in 4000
random PID cases (216 reached four), and it agrees with the piecewise form to `2.1e-8`
relative, the fine step's own error. The PID note records four in 5 of 120 cases.

**The step, loop-free.** Split `[0, h]` at `t_σ` when it falls inside. In each phase, in order:
if limited at the limit `σ` points away from, evaluate the excess at the phase end and, if it
crossed zero, locate the instant; if between the limits, evaluate `w` at the phase end and, if
it passed the limit `σ` points to, locate the instant; then stay at that limit to the phase end.
Each located function is monotone on its bracket, which is the phase itself, so the PID note's
bracket at the extremum of the two-exponential form, and that extremum's own resonant case, are
not needed. At a located instant `t*` the state is set to `x_I = L − P − D(t*)` and the regime
is carried across, as the PID note says. With equal limits the two limited regimes share one
equation and the step is one piece.

- **PI:** the instants are closed forms, `T·log1p(w/(−c))` to leave a limit and `(L − w)/r` to
  reach one. No bisection.
- **With a derivative term:** both are transcendental. Bisect the bracket 64 times, stopping
  early when the midpoint equals an end. That is deterministic and has no tolerance; the instant
  is within `(b − a)·2⁻⁶⁴` of the root or adjacent to it. Worst case four bisections a frame; a
  frame with no switch evaluates one to three closed forms. No tracked or Library sequence has
  a derivative term.

**A correction to the limited-regime form.** The PID note's
`−D₀·(t/T)·exp(−t/T)·φ(t·δ)` fails when `T` is well below `τ` and the interval is long: once
`t/T` passes about 745, `exp(−t/T)` is 0, and once `t·abs(δ)` passes about 709, `φ` of that
negative argument is infinite, so the product is NaN. Factor the slower
exponential instead: `−D₀·(t/T)·exp(−t/max(T, τ))·φ(t·abs(δ))`, `δ = (T − τ)/(T·τ)`. The two
are the same function; the second has no overflow, and no singularity at `T = τ` either
(script: `4.13e-44` against the direct two-exponential value at `T = 1 ms`, `τ = 10 ms`,
`t = 1 s`, where the one-sided form overflows).

**The open questions of the PID note** are owner questions 1 to 5 in §9.

## 6. Feedthrough and the frame-0 schedule

| Class | Today | Change |
| --- | --- | --- |
| `MovingAverage` | `feeds_through(u, y)` is true (`reals_moving_average.rs:318`). | False: under §2 the output reads only state. Its feedback loops stop being `algebraic-loop` and become continuous loops, refused by §8 until slice 15. |
| `LimitSlewRate` | True for both values of `enable` (`reals_filters.rs:253`). | Kept in both, as ruled: the schedule never depends on `enable`, and a loop closed only through the block stays `algebraic-loop`. An enabled block reads `u` at emit at frame 0 only. |
| `Ramp`, `Derivative`, the PIDs, `TimerAccumulating`, `IntegratorWithReset` | As §2's table. | None. |

**Frame 0.** One frozen order serves every frame; frame 0 has no advance pass.

| Class | Emits at frame 0 | Needs before it |
| --- | --- | --- |
| `IntegratorWithReset` | `y_start` | `y_reset_in`, `trigger` (declared feedthrough) |
| PID family | `lim(P(0) + yd_start + xi_start)` | `u_s`, `u_m` |
| `Derivative` | `(k/T)·(u − seed)` | `k`, `T`, `u` |
| `MovingAverage` | 0 | nothing |
| `LimitSlewRate` | `u(0)` | `u`'s producer, which the kept edge orders first |
| `Ramp` | `u(0)` | `u`, `active` |
| `TimerAccumulating` | 0, and `passed` as today | `u`, `reset` |

Dropping `MovingAverage`'s edge can move the block earlier in the sorted order of a document
that declares it before its input's producer. No value changes, since any valid order computes
the same frame; the schedule bytes of such a blob move, inside a change that moves every blob.

## 7. State words

Slice 11 retires the previous-time words and lands first; slice 12 then adds the held words.

| Class | Words today | After slice 11 | After slice 12 |
| --- | --- | --- | --- |
| `IntegratorWithReset` | state, previous time, previous trigger (3) | 2 | 3: adds held `u` |
| `PID`, `PIDWithReset` (PI, PD, PID modes) | integral, previous time, filter state, previous trigger, as the mode needs | one fewer | adds held `e` |
| `Derivative` | state, previous time, warn latch (3) | 2 | 4: adds held `u` and held `T_nonZero` |
| `MovingAverage` | 6 and the ring | 5 and the ring | 6 and the ring: adds held `u` |
| `LimitSlewRate` | state, previous time (2) | 1 | 2: adds held `u` |
| `Ramp` | state, previous active, previous time (3) | 2 | 3: adds held `u`; previous active is the held `active` |
| `TimerAccumulating` | 5 | 4 | 4: previous `u` is the held `u` |

Slice 12 removes no word. P-mode PIDs stay stateless. Slice 5's stored clock scale for
`TimerAccumulating` is separate. Each class's `state_contract_revision` stays 1 (rule 9); the
validators in `state_contract.rs` follow the layouts.

**For slice 11 (#1164): the previous-time words in the code.** Fifteen classes store nineteen
of them (the issue says "about 12"):

| Class | Word index |
| --- | --- |
| `Logical.Timer`, `TimerAccumulating`, `TrueDelay` | 1 (`logical_timing.rs:27`, `:282`) |
| `Logical.TrueFalseHold`, `TrueHoldWithReset` | 2 (`logical_timing.rs:394`) |
| `Logical.VariablePulse` | 4 (`logical_variable_pulse.rs:21`) |
| `Logical.Proof` | 1, 5, 9, 13 and 17: four embedded delays and one timer (`state_contract.rs:173`) |
| `Integers.Stage` | 7 (`integers_stage.rs:23`) |
| `Reals.IntegratorWithReset`, `Derivative`, `LimitSlewRate` | 1 |
| `Reals.Ramp`, `MovingAverage` | 2 |
| `Reals.PID`, `PIDWithReset` | after the integral word, in the PI, PD and PID modes (`pid.rs:201`) |

Two things ride on the word besides the step, and slice 11 has to replace both:

- **The first-frame sentinel.** Every class tests its word against `PREV_T_UNSET`
  (`dynamics.rs:16`) to detect its first frame. The driver's initial flag (`Ctx::is_initial`,
  set when the driver has no previous accepted time, `oce-graph/src/frame.rs:464`) is the
  replacement. Slice 11 has to show the two agree on every path that seeds or installs state:
  build, restore, and `resume`. This note did not check `resume`.
- **The restore check.** `prev_word` (`state_contract.rs:309`) refuses a snapshot whose word
  differs from the engine's previous time, and `MovingAverage`'s validator ties its newest
  checkpoint to it. With the word gone the first check goes; the checkpoint check reads the
  driver's time.

The step the driver supplies must be the same subtraction as `tick_dt` (`dynamics.rs:24`), and 0
at the initial frame, for slice 11's outputs to stay bit-identical.

## 8. The load refusal for continuous loops

From slice 12 until slice 15, BUILD refuses every continuous loop. The audit's §3b binds the
class; this is its definition against the code.

**The graph.** Nodes are the Real connectors. Edges:

1. every connection between Real connectors;
2. every pair `(input, output)` of Real connectors of one block for which `feeds_through` is
   true, **except in the `CDL.Discrete.*` classes**;
3. the state edge `u → y` of `IntegratorWithReset` and of `MovingAverage`.

A strongly connected component that contains a state edge is a continuous loop. Boolean and
Integer connectors are not in the graph, so a loop that passes through a comparison or a `Pre`
is not one.

The exception in rule 2 is needed because the engine declares feedthrough for `Sampler`,
`ZeroOrderHold`, `FirstOrderHold` and the triggered classes
(`discrete_sampled.rs:190`, `:298`, `:410`), and §3b says a discrete delay contributes no edge:
an integrator fed back through a `ZeroOrderHold` is a sampled-data loop and still loads.
`UnitDelay` declares none. An enabled `LimitSlewRate` contributes its feedthrough edge and no
state edge, as ruled.

**Order of checks.** The existing sort runs first and refuses `algebraic-loop` as today. The
continuous-loop check runs on models that pass it, with an iterative Tarjan pass over the graph
above (bounded by connectors plus edges, and without recursion, since a model is hostile input
by default). The blob
decoder runs the same check and refuses a blob that holds one with a typed `BlobError`.

**The diagnostic.** `BuildError::ContinuousLoop { members, state_edges }` in `oce-graph`, with
the receipt code `continuous-loop` in `oce-api`, beside `algebraic-loop`. `members` are the
dotted connector paths of one cycle through a state edge, and `state_edges` the blocks whose
state edge it uses. The message says that the loop is CDL-legal, that the engine does not yet
solve loops closed through continuous blocks, and that a `CDL.Discrete.UnitDelay` or a sampler
in the loop makes it a sampled loop the engine runs. Names are proposals.

**Breaking.** Integrator feedback loops load today with the explicit step, so the refusal is a
**Breaking (API)** change for `oce-graph` and `oce-api` and needs a migration fragment. No
corpus document has such a loop (audit §3b). Programmatic test models were not searched for this
note; that search is the first step of §11.

## 9. Owner questions

Each has a recommendation and the cost of each option.

1. **Switch instants in PID mode: is the bound of §5 accepted, so that the step has no cap?**
   - **A (recommended).** Split at `t_σ`, monotone brackets, 64-step bisection, at most four
     switches by the proof. The code is a fixed sequence with no loop over switches, so there is
     no cap, no sub-stepping and no refusal for the PID; `SWITCH-CAP` stays for the nonlinear
     loop components of slice 9. Cost: the proof is this note's and is checked only by a script,
     so review has to re-derive it, and the build fuzzes the step against a fine-step reference.
     If the proof were wrong the fixed sequence would stay in the regime it reached for the rest
     of that frame.
   - **B.** Keep the audit's cap: halve the step to a fixed depth, then refuse. Cost: the
     sub-stepping, a refusal type and a host recovery path, for a mode no corpus sequence uses,
     and question 2 stays open.
   - **C.** Hold `S` at its interval-start value in that mode. Cost: approximate, against the
     ruling.
2. **What Reference execution does at the cap.** Under 1A the question does not arise.
   Under 1B, recommended: finish the interval in the regime reached (the PID note's proposal) and
   raise a once-per-instance runtime warning through the existing warning channel, which
   Reference execution has. Cost: a bounded error for one frame, reported. The alternative, a NaN
   state, is visible without a warning sink but poisons the integral until a reset.
3. **`expm1` and `log1p` in the pinned maths module.** Recommended: yes. `g(a)` is exact to
   rounding for small `a` only through `expm1`, the zero step and the saturation rule fall out of
   it, and `φ` and the PI leave time need them. Both exist in the pinned `libm` 0.2.16 and are
   not exported by `math.rs` today (checked in the crate source). Cost: two more functions in the
   set the strict-bit evidence observes, their lint and parity entries. With `exp` and `log`
   alone the cost is cancellation: `1 − exp(−a)` loses half its digits near `a = 1e-8`.
4. **Strict-bit corpus before the re-bless.** Recommended: yes, and wider than the PID note
   asked. `Derivative`, `LimitSlewRate` and `Ramp` now also carry a transcendental in state, so
   the corpus gains a limited and a leaving PI frame, a decay frame of `Derivative`, and a
   switch frame of `LimitSlewRate`. They land in the same PR as the step, and its four native
   cells are green on them before the re-blessed goldens are accepted. Standing rule 3 lets those
   tests change only when an issue says so, so #1165 has to say it. Cost: new observations to
   capture and review. Without them, the only cross-architecture evidence for state that carries
   a transcendental is whatever the determinism subset's fixtures happen to exercise.
5. **`Expression` identifiers that lose their site.** Recommended: remove every identifier with
   no live site after the build, and never reuse a number. That is at least 119 and 120
   (`anti-windup-correction`, `corrected-integral-error`) and, once the implicit filter helper
   (`dynamics.rs:39`) has no caller, its 27, 29 and 110 (`filter-numerator`, `filtered-value`,
   `weighted-filter-input`). 117 and 118 keep their meaning if the build computes the excess
   `y_u − y` and `k·Ni` at a site, which the forms of §5 do; the PID note expected them to go as
   well. Cost: a **Breaking (API)** removal of public
   enum variants in `oce-blocks`, and their labels leave fault receipts. Keeping dead identifiers
   costs an exemption list in the witness test, which requires a live site for each.
6. **A discarded step that is not finite.** Recommended: the advance always runs, so in Checked
   execution a non-finite step refuses the frame even when a reset at that frame would discard
   it (§1). Cost: a refusal on a frame that is accepted today, reachable only when the state
   overflows across one interval. The alternative computes the advance inside emit and update,
   where the reset is known: no advance pass, twice the transcendental calls, and slice 15 adds
   the pass anyway.

## 10. Validation

**What re-blesses** (the audit's slicing table, row 12):

| Evidence | Re-bless |
| --- | --- |
| Per-class goldens under `tools/golden-gen/goldens/CDL/` | `Reals/IntegratorWithReset`, `PID`, `PIDWithReset`, `Derivative`, `MovingAverage`, `LimitSlewRate`, `Ramp` and `Logical/TimerAccumulating`. The generator derives each response in its own arithmetic form, not the engine's. |
| G36 fixture goldens | The 14 fixtures that hold a continuous class; the golden of every other fixture stays byte-identical. |
| Library evidence | Its 13 routines that hold a continuous class, in `open-control-library`. |
| Blobs and snapshots | All, by layout. The workspace version is already 0.13.0 from slice 11. |

**Against OpenModelica 1.25.1**, on the `tools/openmodelica-event-reference` harness, every
input held between frames:

| Run | Expectation |
| --- | --- |
| `IntegratorWithResetRampPilot` (exists) | Equal at every frame; the documented one-frame lag and its test text go. |
| The PID note's runs: the default PI held at its limit and released, leave-cross-reach, at 0.25, 1 and 2 s frames; Building 33; the `Ti = 1e20 s` pilots | Agreement at every frame period. |
| New pilots: `MovingAverage` in warm-up and with a full window; `Derivative` after a step; `LimitSlewRate` with its switch inside a frame; `Ramp` with `active` toggling; `TimerAccumulating` with a falling edge after a crossing; a PID with a derivative term through four switches | Agreement at every frame. |

Tolerance: responses that are piecewise linear in time (the integrator, `MovingAverage`,
`TimerAccumulating`, the rate-limited branch) are compared as the existing integrator pilot
is. For the exponential responses the harness's solver tolerance of `1e-6` (cvode) is the
limit; the proposal is to run those pilots at `1e-10` and compare at `1e-8`, relative and
absolute. Whether cvode reaches that on these models is unverified.

**In the engine's own suites.** One interval against the same interval in parts, for every
class; a fuzz of each step against a fine-step reference, the PID with a derivative term
included, asserting the final regime; the edge rules of §1 one by one; the tests #1153 marked as
pinning a defect, flipped to the continuous values their rustdoc states;
`g36_freeze_protection_heating_coil_continuous_time.rs` tightened from an Euler bound to
rounding, and the `frame_rate_dependence` labels removed where the dependence is gone.

**The `AHU-0004` vectors and the Library routines pass unchanged.** The audit's model predicts
they do, with each counted pulse one frame later. The proof is an engine run: the tests that
drive `crates/oce-api/tests/fixtures/library_rules/AHU-0004/` (the document and its two
mutants) pass with `vectors.json` byte-identical, and the Library's vectors for the other ten
exposed routines pass on the engine at slice 12's head with no expectation edited. A failure
stops the slice and goes to open-control-library#260; it is not re-blessed. Three scenario
descriptions cite times that move, and updating them is the Library's.

**Checked for this note, by script and not by an engine run:**

| Check | Result |
| --- | --- |
| Decay step against RK4, 300 random cases | within `5.4e-14` |
| Slew step against RK4, 400 cases (70 with the switch); one step against two parts | within `1.4e-10`; parts within `1e-12` |
| PI step against RK4, 400 cases | within `3.8e-10` relative; at most 2 switches |
| PID step with a derivative term against RK4, 400 cases, a quarter near `T = τ` | within `2.6e-9` relative; one step against two parts within `1.8e-15` |
| Switch count by fine-step integration alone, 4000 cases | at most 4; one count differs from the piecewise form's |
| The limited-regime form at `T < τ` | the PID note's form overflows; the form of §5 does not |

**Unverified.** No engine code was run and no OpenModelica run was made. The proof of the
four-switch bound has had no independent review. The step kernels exist only as a Python
script; their operation order, probe sites and `libm` bits are the build's. The exposure and
corpus counts are the audit's. Statements about what the code does today come from reading it at
`8e795e34`; none was run. Whether the initial flag and the unset sentinel agree across
`resume` (§7), whether the determinism subset exercises a limited PI frame (question 4), the
OpenModelica tolerance above, and the search of programmatic test models for integrator loops
(§8) are all open.

## 11. Build plan for slice 12

Slice 11 has landed first. Each step is one pull request.

1. **The continuous-loop refusal.** Search the test models of every crate for integrator and
   `MovingAverage` feedback loops and rewrite or retire them; add the graph of §8, the build
   error, the receipt code, the decoder check and the **Breaking** fragment with migration
   steps. No arithmetic and no golden moves.
2. **The maths and the pass.** Export `expm1` and `log1p` from `math.rs` with their lint and
   parity entries. Add the advance pass to the `Block` trait and the evaluator with an empty
   default, so no behaviour changes. Add the step kernels (integral, decay with saturation,
   slew, the PI and PID integral) with their unit, splitting and fuzz tests; they are not called
   by a class yet, so the PR says how it satisfies the dead-code lint.
3. **The switch.** All eight classes move to the kernels in one change, so each golden is
   re-blessed once: the layouts and state contracts of §7, `MovingAverage`'s edge, the
   `Expression` changes of question 5, the generator's independent forms, the strict-bit entries
   of question 4, the per-class and 14 G36 goldens, the flipped #1153 tests, and the execution
   profile, CDL coverage, verification evidence and divergence register for `INPUT-HOLD` and
   `FT-EXTRA`. The `AHU-0004` vectors pass unchanged in this PR.
4. **The OpenModelica pilots** of §10: new models, their recorded references through the
   existing workflow, and the conformance tests.
5. **The Library.** In `open-control-library`: run the vectors of the eleven exposed routines
   unchanged, re-bless the evidence of the 13 routines with a continuous class, and update the
   three scenario descriptions.
