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
tree, and the PID step also with an independent event-driven solution in 60-digit decimal
arithmetic. Those are checks of the mathematics in binary64, not engine runs, and no OpenModelica
run was made for this note. §10 lists what was measured and §12 what is argued or not verified.

## 1. The convention

Frames are at times `t(k)`; `h` is the simulated step that ends at frame `k`: `t(k) − t(k−1)`
less any interval the host re-anchored over (§7). A continuous block keeps its state `x` as of
`t(k−1)`, after any event there, and one **held word** per input it integrates: the held value
`v(k−1)` of that input after frame `k−1`.

**Terms.** The event-iteration note
([#1161](https://github.com/jscott3201/open-control-engine/issues/1161), read at its branch head
`ae18973c`) adopts this table, the four operations and the three rules below by reference, and
adds three terms of its own: pass, settled and transient. It calls the per-instant store
**commit**, as here, and says a frame is **delivered** once, after its last instant. What is
left between the two notes is listed at the end of this section.

| Term | Meaning |
| --- | --- |
| Instant | One model time at which the sequence is evaluated: a frame time, and from slice 14 an internal event time. |
| Interval state | State that describes what happened since the previous instant: an integral, a filter state, an averaging window, an accumulated time, a slew-limited output. |
| Event memory | A stored previous value, or a variable a `when` assigns: the previous trigger, the previous `u`, `passed`. |
| Held value | A connector's value once the instant is over. It is the value the connector has over the open interval up to the next instant. By the owner's ruling of 2026-12-17 on #1161 a sample is true in the first event iteration only, as the Modelica specification has it, so a sample has fallen before the iteration settles and the held value is the settled value of the ruling above, with every sample false. Until slice 13 it is the frame's single-pass value (§4). |
| Held word | The state word in which a block keeps the held value of an input it integrates. |

**The four operations of a block at an instant.** This is the trait split, designed once for
slices 12 and 13.

| Operation | Runs | Reads | Writes |
| --- | --- | --- | --- |
| **Advance** | Once, before any pass. Skipped at the first frame and at `h = 0`. | State words and `h`. No connector. | The interval state: `x⁻ = Φ(x, v(k−1), h)`, the block's exact response over the interval to the held value. It raises no fault. |
| **Emit** | In every pass. | `x⁻`, event memory, and the inputs that feed through. Under option D of owner question 7, `LimitSlewRate` and `Ramp` also read their held `u`. | The outputs, each through the canonicalising emit (below). In Checked execution each Real output is probed here, as today (`oce-graph/src/tick.rs:282`). |
| **Update** | In every pass, after the emit. | The pass's inputs. | Event memory. A reinitialisation is written here: in the pass where its trigger fires, the reset value computed from that pass's inputs replaces the interval state. |
| **Commit** | Once, after the last pass. | The held values of the inputs. | The held words, `v(k) = u(k)`. In Checked execution the interval state and the held words are probed here. |

**One word for event memory and a held value.** `TimerAccumulating`'s previous `u` and `Ramp`'s
previous `active` are event memory, and this note also uses each as the held word of that input.
That is sound because a sample falls inside the iteration: when the instant has settled, the
event memory of an input equals that input's held value, so one word serves both.

**NaN bits.** Every NaN this note emits or stores is the canonical quiet NaN. Today every Real
output goes through the canonicalising emit (`lib.rs:992`, `oce-model/src/determinism.rs:12`),
and the discrete classes canonicalise the words they store (`discrete_sampled.rs:157`,
`discrete.rs:94`), but the continuous classes store raw bits (`reals_filters.rs:288`). NaN
payloads differ between x86_64 and aarch64, so from slice 12 every state word and held word of a
continuous class is written through `canonicalize_real`, and a snapshot taken in Reference
execution then has the same bits on both.

Three rules hold for every class:

1. Interval state is advanced once per instant and is never integrated a second time at that
   instant, however many passes run.
2. A reinitialisation replaces the advanced state in the pass where it fires. No later pass of
   the instant restores the advanced value, and the next advance starts from the reset value.
3. Commit stores held values, never a value from an earlier pass.

Slice 12 runs one pass per instant, so update and commit run back to back and commit stores the
single-pass value. Slice 13 repeats emit and update until the event memory is unchanged, and
changes neither advance nor commit. A pass in which a reinitialisation fires changes the
previous-trigger word, so it is never the settled pass.

Today each frame's input is credited to the interval *before* it: the update of frame `k`
computes `dt = t(k) − t(k−1)` from the block's own previous-time word (`dynamics.rs:24`) and steps
with `u(k)`. The two-pass evaluator emits every block from prior state and then updates every
stateful block (`oce-graph/src/tick.rs:489` and `:547`).

**An advance pass and a commit pass (decision of this note, for review).** The evaluator gains
two passes: the advance, run first with the step the driver supplies (slice 11), and the commit,
run last. Today's `update_state` stays as the per-pass update. The alternative keeps two passes
and recomputes the advance in both emit and update, as `MovingAverage` does today
(`reals_moving_average.rs:261` is called from `:274` and `:356`); that doubles every `expm1` and
leaves slice 15 without the hook the audit's §3b asks for ("the states advance jointly … at the
start of frame `k + 1`"), and slice 13 would then have to split the update itself. The cost is
two `Block` methods with empty defaults and two more values of the fault receipt's pass.

**Rules every class follows.**

| Case | Rule |
| --- | --- |
| First frame | No interval ends, so nothing advances. The block emits from its start value, then stores its state and `v(0)`. |
| `h = 0` (a repeated time) | The advance is skipped, as at the first frame: the advance changes no word, whatever the state and the held word are. The test is `h == 0.0` by value; the driver admits a time of `−0.0` after `+0.0`. The frame's events are evaluated, and `v` is replaced by the new input: the last value supplied at an instant is the one held. The kernels themselves, called with a zero step, return a state equal to `x` for finite operands in the claimed range (each is `x` plus an increment that is exactly 0), except that a `−0.0` state becomes `+0.0`, as with today's `x + increment`. The rule does not rest on that: `∞·0` is NaN, and the round-2 review found a finite pair, `x = −1e308` with `v = 1e308`, whose difference overflows. |
| Reset at `t(k)` | The reset inputs keep the settled-value rule of issue #800 ([pulse-event inputs](pulse-event-inputs.md)) unchanged. The advance over the interval that ends at the event is computed and then replaced by the reset value, as upstream `reinit` does. The interval after the event starts from the reset value and `v(k)`. |
| NaN held value | Where the block advances, the state is NaN from the next frame with `h > 0` on. Every form below is written so the NaN propagates: no comparison is allowed to absorb it. Only a reinitialisation removes it; `LimitSlewRate` has none (owner question 7). |
| Infinite held value | The IEEE result of the stated form over a step `h > 0`: an infinite state. Two exceptions: the slew limiters move at their finite rate, and in the PID the filter state `x_D` is infinite while the integral `x_I` is NaN, because the integral's forms subtract infinities. |
| Checked execution | Commit writes the interval state and the held words through the state probe. A non-finite held value is refused at the frame that supplies it, the frame at which the same value enters today's step. A non-finite advanced state is refused at the frame that ends the interval: at emit, by the output probe, when the block's output shows it, and otherwise at commit. In slice 12 a reinitialisation at that frame replaces it first (see below). All of this is read from the code, not run. |
| Snapshot, blob, replay | The held words are state words. A snapshot taken between frames restores the pending interval exactly. |

**Where a non-finite advance is refused.** The advance runs before the frame's inputs are known,
so it cannot itself know whether a reset will discard its result. It therefore raises no fault.
Two probes can then see a non-finite advanced state:

- **The output probe at emit** (`oce-graph/src/tick.rs:282-297`, reported at `:508-533`). It
  fires first for every class whose output is the advanced state: `IntegratorWithReset`,
  `MovingAverage`, `LimitSlewRate`, `Ramp`, `TimerAccumulating`, and `Derivative` through its
  difference. The receipt then names the emit pass and the output, as it does today for any
  non-finite output.
- **The state probe at commit.** It is what catches a state the output hides: a PID whose
  integral is infinite emits a finite, limited output.

So the receipt of such a refusal will usually name emit, and only for the PID family commit. The
probe covers the stored words, not the intermediate products: a slew step whose `v − y`
overflows still has a finite, correct result.

In slice 12, with one pass, a reset frame emits the reset value and its update replaces the
state, so neither probe sees the discarded advance and the frame is accepted, as it is today,
when a reset frame computes no step (`reals_integrator.rs:145`, `pid.rs:396`). **That holds in
slice 12 only.** If slice 13 moves the reset's value to the pass after its trigger, as the
event-iteration note proposes (its question 9), the firing pass emits the advanced value and
every pass is probed, so a non-finite advance is refused at emit even though the reset would
discard it. This is owner question 6.

**A refusal that repeats, and what the host does.** A refused frame commits nothing, so the
state and the held word stay, and the next frame advances from them over a longer step. A finite
held value whose response overflows across the interval therefore refuses every later frame,
whatever its inputs; today the next frame brings a new input. It needs a state within one step
of the largest `f64`. The host's ways out, in order of cost:

- submit a frame at the last accepted time. The driver accepts a repeated time
  (`oce-graph/src/frame.rs:275`); the advance is skipped, and commit replaces the held words
  with the values that frame's pass gathers. **This helps only where the host controls the held
  value**: an input of the block that is a host input, or a function of host inputs alone. A
  held value produced inside the graph from other state comes out the same, and the next frame
  is refused again;
- in slice 12, submit a frame at which the block's reset fires (`IntegratorWithReset`,
  `PIDWithReset`), which discards the advanced state. Under slice 13 this may stop working, as
  said above. `Ramp` is not in this list: it advances only while the held `active` is true, so
  a rising `active` follows an interval with no advance and has nothing to discard. Its way out
  is a frame with `active` false: the block then emits `u`, stores its words unprobed, and
  advances nothing after it;
- restore a snapshot, or start again from the initial state. This always works.

One overflow is removed in the form itself rather than left to recovery. A decay step tests
saturation first (`g = 1` returns the target). Otherwise, when
`finite(x) ∧ finite(v) ∧ ¬finite(v − x)`, it is computed as `x·exp(−a) + v·g(a)`, which is
always finite there (script: `−2.13e307` for `x = −1e308`, `v = 1e308`, `a = 0.5`, where the
increment form gives `∞`); in every other case it is the increment form `x + (v − x)·g(a)`. The
test is exact, and the round-3 review measured the two forms within `3.9e-16` of each other
across the switch. The fallback is never reached at `x = v`, where it would not hold a steady
state (15,777 of 100,000 script cases moved, against none for the increment form).

This recovery is argued from the rules above and from reading `tick.rs`; no engine exists to run
it on.

**What is left between the two notes.** The event-iteration note's §8, at `ae18973c`, carries
the same table from its side.

| Point | Here | There | Status |
| --- | --- | --- | --- |
| Which pass shows a reset's value | The frame's one pass emits the reset value, and `y_reset_in` and `trigger` feed through, as today. `Ramp` emits `u(k)` on a rising `active` in the same way. | The update of the firing pass writes the reset value and the *next* pass emits it, as Modelica's `reinit` does; `trigger` and `y_reset_in` stop feeding through, and `Ramp` emits its frozen state in the pass where `active` rises. | No conflict in slice 12, which has one pass. Every such emit rule in §2, §5 and §6 is **the single-pass rule of slice 12, provisional until slice 13**. Open until that note's question 9 is answered. |
| What Checked execution probes | The outputs at emit and the stored words at commit. | The same. With several passes the emit probe runs in each, so a non-finite value that exists only in an intermediate pass refuses the frame. | Agreed. The consequence is slice 13's, and its cost to this note is the one stated above for a reset. |

The fall of a sample, the third point in earlier versions of both notes, is closed by the ruling
quoted in the terms table: there is no release phase.

## 2. The classes

`g(a) = −expm1(−a)` is the fraction of a first-order decay completed after `a` time constants;
`g(0) = 0` and `g` rounds to 1 for `a` above about 37. **Saturation rule:** a decay step is
`x + (target − x)·g`, and when `g` rounds to exactly 1 the step returns `target` itself. Without
the rule a long step lands one unit in the last place from the target in about 6 % of random
cases (`72.0 + (21.3 − 72.0)` is `21.299999999999997`), and `Derivative` with its time constant
at the `1e-13` floor multiplies that by `k/T`: an output of `0.0355` where the exact response is
0. A zero step is skipped (§1), and the form would add an exact zero. When `target − x`
overflows for finite operands the step takes the fallback form of §1.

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

- Advance: `x⁻ = x + (k·v)·h`, the three operations of today's step, so a frame pairs the same
  product with a different interval and nothing else moves.
- Emit: `y_reset_in(k)` at a reset, otherwise `x⁻`. Update: at a reset, `y_reset_in(k)` replaces
  the state. Commit: store `v = u(k)`. The emit at a reset, and with it the feedthrough of
  `y_reset_in` and `trigger`, is the single-pass rule of slice 12, provisional until slice 13
  (§1): the source is `when trigger then reinit(y, y_reset_in)`, and a `reinit` shows after the
  iteration that fires it.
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
- First frame: no advance runs, so commit stores the first checkpoint `(t(0), 0)` and the start
  time with the held `u`. `y(0) = 0` exactly, for any `u(0)`. Today a non-finite `u(0)` makes it NaN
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
  output moves at the falling rate. The class has no reinitialisation after its first frame, so
  under this form one NaN input makes the output NaN for the rest of the run, in Reference
  execution; Checked execution refuses the input at its frame. Whether that is wanted is owner
  question 7.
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
- Emit: on a rising `active(k)`, `u(k)`; while active, `y_internal⁻`; otherwise `u(k)`. The
  first of the three is the source's `reinit` again, so it is the single-pass rule of slice 12
  and provisional in the same way. Neither note had marked `Ramp`; the round-2 review did.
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

The error is the `CT-CHAIN` bound with `L = abs(pre(c))`: the slope the output moves with over
the step. The hold extrapolates with the difference of the two samples *before* the interval,
over `samplePeriod`, so a bound on the input's own slope is not a bound on `L`. In this table
`r_p` is the PID's parameter `r` and `H` a horizon; §5 uses `r` and `τ` for other quantities.

| Downstream | Error from holding a signal of slope at most `L` over steps of `h` |
| --- | --- |
| `LimitSlewRate`, `Ramp` | at most `L·h` |
| `Derivative` | at most `2·abs(k)/T·L·h` |
| PID, proportional and derivative paths | at most `(k/r_p)·L·h` and `2·k·Nd/r_p·L·h` |
| An integrator of gain `k`, the PID integral with gain `k/(Ti·r_p)` | drift at most `k·L·h·H/2` over the horizon `H` |

The integrator figure is exact for a constant slope: the held sum is a left-rectangle rule, and
over `n` steps it is short of `∫c·t dt` by `c·h·H/2` (checked by the script: `70.0` for
`c = 0.7`, `h = 2 s`, 50 steps). The error is first order in `h` and is removed only by
integrating the chain jointly, which is deferred past 1.0 with `CT-CHAIN`. One G36 fixture,
`multizone_vav_supply_fan`, feeds a `FirstOrderHold` into `PIDWithReset.u_s`; it is on no loop.

## 4. The stored value before event iteration

Until slice 13 the held word stores the value commit gathers after the frame's one pass: the
single-pass value. After slice 13 it stores the held value of §1. The word, the layout and the
commit operation are the same; only the value written differs.

The two differ wherever a pulse, a sample or a `Pre` output reaches a continuous input: a
converted pulse or sample is held true over the next step where the held value is false, and a
`Pre` output holds the previous frame's input. They also differ in the fallback cones `EVT-ITERATE`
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
`P = k·e`, and `D₀ = k·Nd·(e − x_D)` is the derivative term at the start of the interval. Here
`r` is that note's integral rate, not the block's parameter `r`.

**State and output.** The block holds one word more: the error `e(k−1)`. Everything the step
needs follows from it and the two states. The advance moves the filter state and the integral
over `(t(k−1), t(k)]`; frame `k` emits `lim(P(k) + k·Nd·(e(k) − x_D⁻) + x_I⁻)`. No regime word
is stored: a new error re-classifies the regime at each frame by the limiter's own comparisons
(`pid.rs:162`). A reset sets `x_I = y_reset − (P(k) + D(k))` from the advanced filter state;
that the frame's one pass emits the reset output is the single-pass rule of slice 12,
provisional until slice 13 (§1; `PIDWithReset.mo` reinitialises only the integral). An infinite
held error over a step `h > 0` leaves `x_D` infinite and makes `x_I` NaN: the integral's forms
subtract infinities.

**At most four switches per interval (new; proven here, checked by script).** Let
`σ(t) = r − D(t)/τ`, the slope of the unlimited output `w` between the limits, and
`ε = w − L` the excess at a limit `L`. With `e` held:

- between the limits, `w′ = σ`;
- at a limit, `ε′ = σ − ε/T`.

`D(t) = D₀·exp(−t/τ)` is monotone and keeps its sign, so `σ` changes sign at most once, at
`t_σ = τ·ln(D₀/(r·τ))`, which exists only when `D₀` and `r` have the same non-zero sign and
`abs(D₀)/τ > abs(r)`; that one test is the test the step uses, computed as given below. "Sign" has three
values throughout, and a zero of either sign counts as 0. Take a phase on which `σ > 0` (the other sign mirrors it):

1. Limited at `yMin`, `ε ≤ 0`, so `ε′ > 0`: the excess rises monotonically and the block leaves
   the limit at most once.
2. Between the limits `w` rises monotonically, so it can only reach `yMax`.
3. Limited at `yMax`: at `ε = 0`, `ε′ = σ > 0`, so the output cannot come back. The limit `σ`
   points to is absorbing for the phase.

A phase therefore holds at most two switches, in a fixed order, and an interval at most two
phases: **four switches**. A PI has `D₀ = 0` and one phase, which is the PID note's two.
The script's fine-step integration alone, with no closed form, found at most four in 4000
random PID cases (216 reached four), and it agrees with the piecewise form to `2.1e-8`
relative, the fine step's own error. The 60-digit solution of §10, which follows the regimes
event by event with no bound built in, found at most four in 80,000 cases. The PID note records
four in 5 of 120 cases. The round-1 review re-derived the bound independently.

**The step, loop-free.** Split `[0, h]` at `t_σ` when it falls inside. Classify the start by
the limiter's comparisons and carry two numbers from there on, never recomputing either from
`x_I`: between the limits the unlimited output `w`, at a limit the excess `ε`. In each phase, in
order:

- **A. Leave.** If limited at the limit `σ` points away from, decide whether the block has left
  it by the phase end and, if so, locate the instant.
- **B. Cross.** If between the limits, evaluate `w` at the phase end and, if it passed the limit
  `σ` points to, locate the instant.
- **C. Stay** at that limit to the phase end.

A piece of zero length is not evaluated: it adds nothing. Over a piece of length `s > 0` that
starts with excess `ε₀` and derivative term `D_s`, the mathematics is:

- between the limits, `x_I` gains `r·s` and `w` gains `r·s − D_s·g(s/τ)`;
- at a limit, `x_I` gains `c·g(s/T) + (D_s − ε₀)·g(s/T) − D_s·K(s)`, and the excess becomes
  `ε₀·exp(−s/T) + c·g(s/T) − D_s·M(s)`, with
  `K(s) = (s/T)·exp(−s/max(T, τ))·φ(s·abs(δ))`, `M(s) = (s/τ)·exp(−s/max(T, τ))·φ(s·abs(δ))`,
  `δ = 1/τ − 1/T` and `φ(z) = expm1(−z)/(−z)`, `φ(0) = 1`.

**The forms as computed: total over the legal parameters.** Evaluated literally, those forms
fail on legal values, as the round-3 review showed: `T = Ti·Ni` overflows (`Ti = 1e308`,
`Ni = 10`) and `δ` is then `∞/∞`; `τ = Td/Nd` goes subnormal or overflows; `T·τ` underflows; and
a huge `s/T` times an exponential that underflowed is `∞·0`. So the kernel does not form `T`,
`τ`, `δ`, `r` or `c·g` directly. It works with two step numbers and one ratio, all without a
unit, and five amplitudes:

```text
a = s/(Ti·Ni)        b = s·Nd/Td        ρ = Ti·Ni·Nd/Td     (s/T, s/τ, T/τ)
P = k·e    D₀ = k·Nd·(e − x_D)    c = k·Ni·e    r·s = k·e·s/Ti    D(s) = D₀·exp(−b)
```

Each is a **range-keeping product**: the factors are multiplied and divided in an order that
keeps the running value near 1 (while its magnitude is at least 1, apply a factor that lowers
it if one is left, otherwise one that raises it; a zero factor in the numerator gives 0 at
once). The result then overflows or underflows only when the exact value does.

| Quantity | Computed as |
| --- | --- |
| `c·g(s/T)` | `c·g(a)` when `a ≥ 1`, and `(r·s)·φ(a)` otherwise. `c` can overflow while the gain is small, and `r·s` while the gain is bounded by `c`; each branch is used where its own factor is the smaller. |
| `K(s)`, `M(s)` | Both 0 when `min(a, b) > 745.2`: the exponential has underflowed, and the product is taken as 0 and never formed as `∞·0`. Otherwise, with `z = abs(b − a)`: for `z ≤ 1`, `K = a·exp(−min(a, b))·φ(z)` and `M = b·exp(−min(a, b))·φ(z)`; for `z > 1`, with `d = exp(−min(a, b)) − exp(−max(a, b))`, `K = d/abs(ρ − 1)` and `M = d/abs(1 − 1/ρ)`, and `M = 0` when `ρ = 0`. |
| `t_σ` | It exists when `D₀` and `e` have the same non-zero sign and `X > R`, with `X = abs(D₀)·Nd/Td` and `R = k·abs(e)/Ti`. Then `b_σ = log1p((X − R)/R)` when `X/R < 2`, and `(ln abs(D₀) + ln Nd − ln Td) − (ln k + ln abs(e) − ln Ti)` otherwise, and `t_σ = b_σ·Td/Nd`. A quotient that overflows takes the second form. |

Near `T = τ` the difference `b − a` loses relative accuracy, and the review measured a relative
error of 1 in `1/τ − 1/T` there. `K` and `M` do not need it: an absolute error of about
`a·1e-16` in `z` moves `φ(z)` by at most half of that, and it multiplies `a·exp(−a)`, which is
at most 0.37. No branch on `T/τ` is needed. The round-3 review's branched `δ` is right for `δ`
itself; this form does without `δ`.

**The claimed domain.** The parameters as `registry/pid.rs:73-96` bounds them: `k`, `Ti`, `Td`,
`Ni` and `Nd` each at least `1e-13` (`MIN_PARAM`, `pid.rs:60`), finite, with no upper bound
(the sixth, `r`, scales the error before the kernel sees it); `yMin ≤ yMax`, finite; a step
`0 < h ≤ f64::MAX/2`, the largest difference of two times the driver accepts
(`MAX_FRAME_TIME_MAGNITUDE`, `oce-graph/src/frame.rs:77`); finite states and a finite held error
for which the block's own unlimited output `P + D₀ + x_I` is finite. On that domain the kernel
returns the exact state to rounding whenever the exact state is representable, and an infinity
where it is not; it does not return NaN and it refuses no legal parameter value. Where
`P + D₀ + x_I` overflows, the block's output equation has already overflowed at emit, and the
kernel's result is whatever IEEE arithmetic gives. No load-time range is proposed, and totality
did not fail anywhere the fuzz below looked; what it did not look at is in §12.

**Fuzz over the whole domain (script, not an engine run).** The kernel as computed above,
against the event-driven solution run at a precision that grows with the span of the
parameters (90 digits and upward; 60 digits are not enough when `c` is `1e238`). 11,000 cases
in eight strata:

| Stratum | Cases | In the domain and representable | Differ by more than `1e-6` of scale | NaN or raised | Worst of the rest |
| --- | --- | --- | --- | --- | --- |
| The round-1 distribution (ordinary parameters; zero and subnormal errors; `h/T` to `1e6`) | 4,000 | 4,000 | 0 | 0 | `6.2e-16` |
| Parameters from `1e-3` to `1e3`; `h` from subnormal to `f64::MAX/2` | 1,000 | 1,000 | 0 | 0 | `4.4e-16` |
| Each parameter log-uniform from `1e-13` to `1e307`, or ordinary | 1,000 | 974 | 0 | 0 | `8.5e-15` |
| Each parameter at `1e-13`, at `f64::MAX`, above `1e140`, below `1e-8`, or ordinary | 1,000 | 883 | 0 | 0 | `1.2e-15` |
| `Ti·Ni` overflows | 1,000 | 1,000 | 0 | 0 | `3.4e-16` |
| `Td/Nd` subnormal | 1,000 | 1,000 | 0 | 0 | `3.9e-16` |
| `Td/Nd` overflows | 1,000 | 1,000 | 0 | 0 | `4.0e-16` |
| `h` at `f64::MAX/2` or within a factor of 100 below it | 1,000 | 948 | 0 | 0 | `1.1e-14` |

Of the 195 cases not compared, 134 had a block output `P + D₀ + x_I` beyond `1e300` and 61 an
exact state beyond `1e290`. The scale is the largest of 1, the state, the limit range, `P`, `D₀`
and the smaller of `c` and `r·h`. The review's cases were reproduced first: its script gives
NaN for the literal forms at `Ti·Ni = ∞`, at `τ/T` beyond `1.8e308` with a zero piece, at the
defaults with `s ≥ 1e307` and at a subnormal `τ`; the round-2 step of this note returned NaN at
`Ti = 1e308` with `Ni = 10` and at the defaults with `h = f64::MAX/2`, where the kernel above
returns `2.0` and `0.9700000000000009` against exact values of `2.0` and `0.97`. An earlier run
of the same 11,000 cases, before the derivative term was carried from the state, had one
difference, the `1.7e-3` case above.

The form
`F∞ + (x_I − F∞)·exp(−t/T) − …` of the PID note is the same function but does not return `x_I`
at `t = 0`; the round-1 review counted 5,938 of 100,000 cases. At a leave the band starts from
`w = L` exactly, and at a crossing the limited piece starts from `ε = 0` exactly. The derivative
term is carried the same way: after a piece with no switch it is `D_s·exp(−b)`, and at a located
instant it is taken from the state, `D = L − P − x_I`, and not from the exponential at the
located time. The two agree to rounding wherever the instant is resolved. They differ when
`τ` is so small that the instant is a subnormal number with only a few bits: the domain fuzz
found one such case (`Td = 1e-13`, `Nd = f64::MAX`, an instant near `1e-321` s) where the
exponential at the rounded instant was off by a hundredth and the state by `1.7e-3`. With equal
limits the step is one limited piece from `ε₀ = w − L` of either sign, zero included: the
limiter's strict comparisons would call `w = L` unlimited, and the one-piece path must not.

**The leave test (corrected in round 1).** The excess at a limit tends to `c`. When the held
error is zero, `c` is zero: the excess can cross zero early in the phase and then decay toward
zero *from the other side*. Evaluated at the end of a long phase it is then zero or rounding
noise, and a test on its sign there misses the crossing. The block is reported as still limited
when it left long ago, and the output is wrong by up to the whole output range. The first
version of this note had that defect. At the upstream defaults (`k = 1`, `Ti = 0.5`,
`Ni = 0.9`, `Td = 0.1`, `Nd = 10`, limits 0 and 1) with `e = 0`, `x_D = −0.1` and `x_I = 0.5`,
the output leaves `yMax` after about 7 ms and `x_I` ends at `0.49662612677152704`; the first
version returned that for steps of 0.25 s and 5 s, and an output of `1.0` for 20 s and longer.

The test is therefore made on the excess scaled by the slower exponential, which has the sign
of the excess at every `s` and does not decay:

```text
B(s)   = ε₀·E(s) − D_s·Ms(s) + sign(e)·exp(min(a, b) + ln_cg(s))
E(s)   = exp(−(a − b)) when ρ < 1 (T < τ), otherwise 1
Ms(s)  = b·φ(z) when z ≤ 1, otherwise (1 − exp(−z))/abs(1 − 1/ρ)
ln_cg  = ln k + ln abs(e) + ln Ni + ln g(a)             when a ≥ 1
         ln k + ln abs(e) + ln s − ln Ti + ln φ(a)      otherwise
```

The last term of `B` is absent when `e = 0`. `B(s) = ε(s)·exp(s/max(T, τ))`. The block has left
the upper limit by `s` when `B(s) ≤ 0`, and the lower when `B(s) ≥ 0`. No decision of the step
reads `P + D + x_I − L`, or the unscaled excess, at a phase end. The `c` term is built from
logarithms of the factors, so that an underflow of `c·g` cannot remove a term the exponential
would have restored. When `a` and `b` are both infinite, `a − b` and `z` are NaN: `E` is then 0
for `ρ < 1`, and `Ms` takes its second form with the exponential as 0. An overflow of the last
exponential is `+∞` with the sign of `e`, the sign the excess tends to.

**Every decision of the step, checked for the same weakness.**

| Decision | Reads | Can it decay to rounding noise? |
| --- | --- | --- |
| The regime at the start | `w` against the limits | No. A tie is a continuous case: either answer gives the same result to rounding. |
| Whether `t_σ` exists | The signs of `D₀` and `e`, and `X > R` (the one test above) | No; they are start values. But `D₀/(r·τ)` divides by zero once `r·τ` underflows: the first version's script raised on `e = 5e-324`. The computed form above never forms `r·τ`. |
| Leave, at either limit, for `T < τ` and `T > τ` | The excess at the phase end | **Yes**: for `c = 0`, and for a `c` smaller than the rounding of `ε₀`. Fixed by `B`. |
| The bisection that locates a leave | The same excess at trial instants | Yes. It uses `B` too. |
| Cross | `(w − L) + r·s − D_s·g(s/τ)` at the phase end | No. `w` is monotone in a phase and does not return, so an answer wrong by rounding means a crossing within rounding of the phase end, and both answers give the same state to rounding. |
| The regime at the second phase's start | The carried `w` or `ε` | No: carried, not recomputed. An excess that rounded to zero leaves at once, which is the continuous limit of leaving a little later. |
| `exp(−s/max(T, τ))` and `g(s/T)` in the increments | — | They underflow to 0 and round to 1; both are the correct limits. |
| `E(s)` underflows (`T < τ`) | — | `B` is then the `Ms` term plus the `c` term; `Ms` tends to `1/abs(1 − 1/ρ)`, finite. |
| The exponential in `B` overflows | — | `+∞` times the sign of `e`, which is the sign the excess tends to. |
| `r·s` and `c` underflow separately for a subnormal error | — | Covered by the fuzzes; no case differed. |

**Single crossing, not monotone.** The first version said each located function is monotone on
its bracket. That is true of `w` in a phase and false of the excess. The excess does move
monotonically toward zero while the block is limited (`ε′ = σ − ε/T`, and both terms have the
sign of `σ` there). But the bracket is the whole phase, and past the crossing the formula turns
back toward `c`; with a derivative term and `c = 0` it returns to zero from the far side, which
is the case of the defect above. What holds is that it crosses zero at most once in a phase: at
`ε = 0`, `ε′ = σ`, and `σ` keeps the sign that points away from this limit, so the excess
cannot come back. "The block has left by `s`" is therefore false up to one instant and true
after it, and a bisection on that predicate finds the instant whatever the shape of the
function. The PID note's bracket at the extremum of the two-exponential form, and that
extremum's own resonant case, are not needed.

**Locating an instant.** Bisect the predicate over the phase, taking the midpoint on the bit
patterns. The lower end starts at `+0.0` (bit pattern 0), where the predicate is false, and the
upper end at the phase length, where it is true. The midpoint is the `f64` whose bits are the
floor of the mean of the two ends' bits, as `u64`. The loop ends when the patterns are adjacent
and returns the **upper** end: the first double at which the block has left or crossed.
Non-negative doubles order as their bit patterns do, so this takes at most 63 steps for any
bracket, with no tolerance, identically on every target. The round-1 review asked
for the arithmetic midpoint `a + (b − a)·0.5` with 64 steps. That is not enough when the phase
is much longer than the instant sought: locating 0.1 ms inside a step of `1e7` s spends 37
halvings reaching the scale and leaves 27 bits. Measured on the same 80,000 cases, the
arithmetic midpoint is off by up to `5.6e-8` of the output scale and the bit-pattern midpoint by
at most `1.0e-13`. The round-2 review confirmed both on its own implementation (`3.3e-8`
against `1.4e-15`).

A located instant is not itself accurate to adjacent doubles of the true instant, and nothing
needs it to be. The bisection finds the double at which the *computed* predicate turns, and
where the function is flat at its crossing the true root is many units away: the review
measured 39 of 163 PI instants more than one unit in the last place from its oracle's, the
worst 453, with the states agreeing to `1e-15` all the same. The state is what is specified and
what is tested.

- **PI:** one phase and at most two instants. They have closed forms, `T·log1p(ε₀/(−c))` to leave
  a limit and `(L − w)/r` to reach one, but the decision to leave still comes from `B`, which for
  a PI is `ε₀ + sign(e)·exp(a + ln_cg)`. The script of this round ran the PI through
  the bisection; the closed forms were checked in the first round on ordinary magnitudes only.
  The build takes one path for both unless its fuzz passes the closed forms on the cases of §11.
- **Cost.** A frame with no switch evaluates one to three closed forms. The worst case is four
  located instants of 63 predicate evaluations each, with at most three transcendental calls an
  evaluation (one for a crossing): at most 756 `libm` calls in one block's advance, a fixed bound
  with no allocation, for `no_std` targets too. No tracked or Library sequence has a derivative
  term.

**Fuzz of the corrected step (script, not an engine run).** 80,000 cases against the 60-digit
solution: 60,000 PID and 20,000 PI; `e = 0` exactly in 27,896; `abs(e)` subnormal in 1,586 and
between the smallest normal number and `1e-10` in a further 30,448; `h/T` log-uniform from
`1e-2` to `1e6`, above `1e3` in 30,080; `T/τ` log-uniform from `1e-6` to `1e6`, with `T < τ` in
30,162 of the PID cases and 5,862 of them within `1e-9` of `T = τ`; equal limits in 4,008.

| Step | Differ by more than `1e-6` of the output scale | Worst of the rest |
| --- | --- | --- |
| This note's, corrected | 0 | `1.0e-13` |
| The first version's | 2,408, and 33 more raised an arithmetic error | — |
| Corrected, with the arithmetic midpoint | 0 | `5.6e-8` |

One step against the same step in two parts: within `9.9e-14` in all 80,000. The corrected step
took four switches in 96 cases and never more. Its switch count differs from the 60-digit
solution's in 42 cases whose values agree within the figure above. The round-2 review examined
them: they are ties, a start exactly on a limit or a leave and return within rounding, and no
regime word is stored. Its own implementation, written from this text against its own 60-digit
solution, was correct in 40,000 cases, worst `1.4e-15`.

**A correction to the limited-regime form.** The PID note's
`−D₀·(t/T)·exp(−t/T)·φ(t·δ)` fails when `T` is well below `τ` and the interval is long: once
`t/T` passes about 745, `exp(−t/T)` is 0, and once `t·abs(δ)` passes about 709, `φ` of that
negative argument is infinite, so the product is NaN. Factor the slower
exponential instead: `−D₀·(t/T)·exp(−t/max(T, τ))·φ(t·abs(δ))`, `δ = 1/τ − 1/T`. The two
are the same function; the second has no overflow, and no singularity at `T = τ` either
(script: `4.13e-44` against the direct two-exponential value at `T = 1 ms`, `τ = 10 ms`,
`t = 1 s`, where the one-sided form overflows). The round-1 review compared the corrected form
with an 80-digit evaluation in 20,000 cases: worst `5.9e-16·abs(D₀)`, where the PID note's form
was NaN in 3,255.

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
| `IntegratorWithReset` | `y_start` | `y_reset_in`, `trigger` (declared feedthrough; provisional, see below) |
| PID family | `lim(P(0) + yd_start + xi_start)` | `u_s`, `u_m` |
| `Derivative` | `(k/T)·(u − seed)` | `k`, `T`, `u` |
| `MovingAverage` | 0 | nothing |
| `LimitSlewRate` | `u(0)` | `u`'s producer, which the kept edge orders first |
| `Ramp` | `u(0)` | `u`, `active` |
| `TimerAccumulating` | 0, and `passed` as today | `u`, `reset` |

The feedthrough of the reset inputs (`y_reset_in` and `trigger` of `IntegratorWithReset`,
`trigger` of `PIDWithReset`) belongs to the single-pass rule of slice 12 and is provisional
until slice 13 (§1). If slice 13 moves a reset's value to the next pass, those edges go and the
schedule moves again. `Ramp` keeps its edges either way, because its output equation reads `u`
and `active`; only what it emits on a rising `active` is provisional.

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
| `Reals.PID`, `PIDWithReset` | word 1, after the integral, in the PI and PID modes; word 0 in the PD mode (`pid.rs:201`) |

Two things ride on the word besides the step, and slice 11 has to replace both:

- **The first-frame sentinel.** Every class tests its word against `PREV_T_UNSET`
  (`dynamics.rs:16`) to detect its first frame. The driver's initial flag (`Ctx::is_initial`,
  set when the driver has no previous accepted time, `oce-graph/src/frame.rs:464`) is the
  replacement. Slice 11 has to show the two agree on every path that seeds or installs state:
  build, restore, and `resume`. This note did not check `resume`; the round-1 review read all
  three paths and reports that they agree.
- **The restore check.** `prev_word` (`state_contract.rs:309`) refuses a snapshot whose word
  differs from the engine's previous time, and `MovingAverage`'s validator ties its newest
  checkpoint to it. With the word gone the first check goes; the checkpoint check reads the
  driver's time.

The step the driver supplies must be the same subtraction as `tick_dt` (`dynamics.rs:24`), and 0
at the initial frame, for slice 11's outputs to stay bit-identical.

**The step is simulated time.** The audit's §4 gives the host a call that re-anchors time after
an exceeded event budget: it evaluates nothing, changes no block state, and adds the interval to
a skipped total `g` that the driver owns. The frame resubmitted after it is "an instant … with a
zero step". For the classes of this note that fixes three things:

- The `h` the advance receives never includes a re-anchored interval. No block integrates,
  averages, slews or accumulates across the gap; the resubmitted frame advances nothing and its
  commit replaces the held words, as at any `h = 0` frame.
- `MovingAverage`'s checkpoints are stamped in simulated time `t − g`, so its window spans
  `delta` of simulated time across a gap, which is the audit's gap rule.
- A value held before the gap is not applied after it.

For #1164 that scopes the skipped total as follows. `g` is a run-level word of the driver, zero
until slice 14 adds the call, carried by snapshots from slice 11 on so that the layout moves
once. The driver supplies the step and, to the classes that measure elapsed time against a
stored instant, the simulated time `t − g`; classes CDL defines on absolute time read `t`. With
`g = 0` both are today's values bit for bit. How `h` is formed from `t` and `g` when `g` is not
zero, and its rounding against the dwell tolerance, is slice 10's to state; this note needs only
that it is 0 for the resubmitted frame and excludes the gap.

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
`ZeroOrderHold` and `FirstOrderHold` (`discrete_sampled.rs:190`, `:298`, `:410`) and for the
three triggered classes (`discrete.rs:252`, `:348`, `:488`), and §3b says a discrete delay
contributes no edge:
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

Each has a recommendation and the cost of each option. **Question 7 is the one question for the
owner.** Questions 1 to 6 and 8 are proposed decisions: after three review rounds the reviews
found the costs stated for every option, and the lead can settle each on its recommendation.

1. **Switch instants in PID mode: is the bound of §5 accepted, so that the step has no cap?**
   - **A (recommended, on two conditions).** Split at `t_σ`, single-crossing predicates, the
     63-step bisection, at most four switches by the proof. The code is a fixed sequence with no
     loop over switches, so there is no cap, no sub-stepping and no refusal for the PID;
     `SWITCH-CAP` stays for the nonlinear loop components of slice 9. The conditions: the leave
     test is §5's scaled excess, and the build's fuzz holds the required cases of §11. Cost: the
     proof is this note's; the round-1 review re-derived it and a script checks it, and nothing
     else does. The first version of the step had a defect that neither the proof nor its fuzz
     caught: the fuzz held `e = 0` in about a twentieth of 400 derivative cases, on steps of at
     most 32 s, and none of them failed. If the proof were wrong the fixed sequence would stay in
     the regime it reached for the rest of that frame.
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
   switch frame of `LimitSlewRate`, the long zero-error leave of §5, whose decision hangs on
   the sign of a sum of transcendentals, and, as the round-2 review asks, a case near `T = τ`
   with a tiny error and a `T < τ` case in which `E` underflows. They land in the same PR as the step, and its four native
   cells are green on them before the re-blessed goldens are accepted. Standing rule 3 lets those
   tests change only when an issue says so, so #1165 has to say it. Cost: new observations to
   capture and review. Without them, the only cross-architecture evidence for state that carries
   a transcendental is whatever the determinism subset's fixtures happen to exercise.
5. **`Expression` identifiers that lose their site.** Recommended: remove every identifier with
   no live site after the build, and never reuse a number. That is at least 119 and 120
   (`anti-windup-correction`, `corrected-integral-error`) and, once the implicit filter helper
   (`dynamics.rs:39`) and the clamp of its increment (`dynamics.rs:53`) have no caller, 27, 29
   and 110 (`filter-numerator`, `filtered-value`, `weighted-filter-input`), 26
   (`filter-increment`) and, unless a kernel still forms `dt/T` at a site, 28
   (`filter-step-ratio`). Under question 6 the probes of an advance sit on the stored words, so
   the identifiers of other intermediate products may lose their site as well; the build lists
   them. 117 and 118 keep their meaning if the build computes the excess
   `y_u − y` and `k·Ni` at a site, which the forms of §5 do; the PID note expected them to go as
   well. Cost: a **Breaking (API)** removal of public
   enum variants in `oce-blocks`, and their labels leave fault receipts. Keeping dead identifiers
   costs an exemption list in the witness test, which requires a live site for each.
6. **Where a non-finite advance is refused.**
   - **A (recommended, for slice 12).** The advance raises no fault; the output probe at emit
     and the state probe at commit see its result (§1). A reset at the frame discards a
     non-finite advance, as today. A frame with no reset is refused, and keeps being refused
     until the host takes one of the steps of §1. Costs: the receipt names the output or the
     stored word, usually at emit, not the product that overflowed; some intermediate
     `Expression` sites go (question 5); the zero-step recovery works only for held values the
     host controls; and the reset recovery is a property of slice 12's single pass. If slice 13
     moves a reset's value to the pass after its trigger and probes every pass, the firing pass
     emits the advanced value and is refused, so a reset no longer discards a non-finite
     advance, and the way out is a restore. That would be decided with the event-iteration
     note's question 9, not here.
   - **B (the first version's recommendation).** The advance probes its own arithmetic and
     refuses at once. Cost: a reset cannot recover the block in slice 12 either, so a frame that
     is accepted today is refused.
   - **C.** No advance pass: the step is computed inside emit and update, where the reset is
     known. Cost: twice the transcendental calls, and slices 13 and 15 add the pass anyway.
7. **For the owner: what `LimitSlewRate` does after a NaN input, in Reference execution.**

   `LimitSlewRate` limits how fast its output may move and usually sits just before an actuator
   command. The question is what that command does when the block's input is NaN for a moment,
   for example one bad sensor sample that reaches it through the sequence. It arises only in
   Reference execution. In Checked execution, the host default
   (`oce-api/src/execution_mode.rs:19`), the choice changes nothing: the frame that carries the
   NaN is refused and commits nothing, the host is told which value was not finite, and the
   block's state is what it was.

   What the source says. The vendored `LimitSlewRate.mo` is
   `der(y) = clamp((u − y)/Td, fallingSlewRate, raisingSlewRate)` with `y = u` initially and no
   reset. A NaN `u` makes the derivative NaN and so the state NaN, and nothing in the source
   brings it back: option A is the literal consequence of the equation. The round-3 review ran
   it: OpenModelica aborts the simulation when the input turns NaN (one inline model, on 1.25.1
   with dassl and cvode and on 1.27.1 with dassl). Upstream therefore defines no behaviour
   *after* a NaN; every option below, A included, is the engine's choice of how to carry on
   where the reference stops. The engine today does C.

   | Option | Reference: one NaN sample, then good input | Reference: NaN at the first frame | Checked, both cases |
   | --- | --- | --- | --- |
   | **A. Propagate and stick** | The command is NaN from the next frame, for the rest of the run. Only a snapshot restore or a rebuild clears it. | NaN from the first frame, for the rest of the run. | The frame with the NaN is refused; nothing changes. |
   | **B. Propagate, then restart** | NaN for one frame; then the command **jumps** to the input in one frame, unlimited. | NaN until the input is finite; then the command starts at the input, as at a first frame. | The same. |
   | **C. Keep today's drop** | Never NaN. The command **falls at the full falling rate** for one frame interval, with nothing to show the input was bad, then slews back. | NaN for the rest of the run: the initial `y = u` stores it, and today's step cannot remove it. | The same. |
   | **D. Emit NaN, keep the state** | NaN for exactly one frame; then the command resumes from its last good value and moves at the limited rate. | NaN until the input is finite; then the command starts at the input, as at a first frame. | The same. |

   In every option a NaN command is something the host must already map to a safe actuator
   position, because other blocks can produce one.

   Costs.
   - **A** is the rule of §1 and what the other continuous classes without a reset (`PID`,
     `Derivative`, `MovingAverage`) do under this note. One bad sample takes the command out
     until someone restores or rebuilds.
   - **B** is loud and clears itself, but the jump is the one thing a rate limiter exists to
     prevent, and the source has no such equation.
   - **C** is silent: the actuator is driven on bad data with nothing downstream to show it. It
     keeps a comparison that absorbs a NaN, against §1, and is not the source's equation either.
   - **D** is loud for as long as the fault lasts, clears without a restore and never jumps. It
     departs from the source's equation: the output is for once not the state, the emit reads
     the held word, the state is stale by the length of the fault, and it would be registered
     as a divergence. `Ramp` shares the kernel and would follow the same choice.

   **Recommendation: A.** The owner's standing rule is alignment with the CDL source, with
   divergences removed and not documented. A is the source's literal consequence and adds no
   class-specific rule; B, C and D are each a behaviour the source does not have. A host that
   wants protection from a NaN input has it in Checked execution, the default, under every
   option. D is the option to take if the owner decides that Reference execution on an actuator
   path must recover by itself and accepts a registered divergence for it: it is the only one
   of B, C and D that neither jumps nor hides the fault. The earlier versions of this note
   recommended A, then D; the recommendation is A again because the standing rule, not the
   comparison of behaviours, decides it.

   **Option D, exactly, so that it can be built and tested if chosen.**

   | Case | Rule |
   | --- | --- |
   | Advance | Not run when the held `u` is NaN or the state is NaN. The state word keeps its bits. |
   | Emit, enabled block with a finite state | NaN (canonical) when the held `u` is NaN; otherwise the state. The held word read here is the one stored at the previous instant, so a NaN input at frame `j` shows at frame `j + 1`. |
   | Emit at a zero-step frame | The same rule. The held word is still the previous instant's until this frame commits, so a zero-step frame emits NaN while that word is NaN, and its commit replaces the word. |
   | No finite state yet | The state is NaN only after a NaN first sample (`y(0) = u(0)`), or in `Ramp` after `active` rose with a NaN `u`. While it is NaN the block behaves as at its first frame at every frame: it emits `u(k)` and commit stores `u(k)` as the state. The first finite input therefore seeds the state, and nothing is slewed from a NaN. |
   | `Ramp`, rising `active` with a NaN `u` | The reinitialisation loads NaN, which is the case above: the block emits `u(k)` until a finite `u` seeds it, then slews. |
   | Disabled `LimitSlewRate`, inactive `Ramp` | Unchanged: `y = u`. |
   | Stored and emitted NaN | Canonical bits (§1). |
   | Checked execution | Unchanged: the NaN is refused at the frame that carries it. |

   Tests D would owe: the one-sample case (finite, NaN for one frame, then a slew from the last
   good value at no more than the limited rate); a fault of several frames; NaN at the first
   frame and then a finite input; a zero-step frame during the fault; `Ramp` with `active`
   rising on a NaN `u`; and bit-identical state on both architectures through the fault.
8. **The contract shared with the event-iteration note.** Both parts are stated in §1, and that
   note, at `ae18973c`, adopts §1 by reference. The held-value definition is no longer a
   question: the owner ruled on 2026-12-17 that a sample falls inside the iteration.
   - **Slice 12 introduces advance and commit; slice 13 adds only the loop over emit and
     update.** Agreed by both texts. Recommended: confirm. Cost: slice 12 carries a commit pass
     that, with one pass per instant, does nothing a combined update could not.
   - **Still open between the notes:** which pass shows a reset's value. It is that note's
     question 9 and does not block slice 12 (§1).

## 10. Validation

**What re-blesses** (the audit's slicing table, row 12):

| Evidence | Re-bless |
| --- | --- |
| Per-class goldens under `tools/golden-gen/goldens/CDL/` | `Reals/IntegratorWithReset`, `PID`, `PIDWithReset`, `Derivative`, `MovingAverage`, `LimitSlewRate`, `Ramp` and `Logical/TimerAccumulating`. The generator derives each response in its own arithmetic form, not the engine's. |
| G36 fixture goldens | The 14 fixtures that hold a continuous class; the golden of every other fixture stays byte-identical. |
| Library evidence | Its 13 routines that hold a continuous class, in `open-control-library`. |
| Blobs and snapshots | All, by layout. The workspace version is already 0.13.0 from slice 11. |

**Against OpenModelica**, on the `tools/openmodelica-event-reference` harness, at the release
the pin advances to under
[#1187](https://github.com/jscott3201/open-control-engine/issues/1187) and not at 1.25.1, whose
`sample()` stays true through the event iteration. Every input held between frames:

| Run | Expectation |
| --- | --- |
| `IntegratorWithResetRampPilot` (exists) | Equal at every frame; the documented one-frame lag and its test text go. |
| The PID note's runs: the default PI held at its limit and released, leave-cross-reach, at 0.25, 1 and 2 s frames; Building 33; the `Ti = 1e20 s` pilots | Agreement at every frame period. |
| New pilots: `MovingAverage` in warm-up and with a full window; `Derivative` after a step; `LimitSlewRate` with its switch inside a frame; `Ramp` with `active` toggling; `TimerAccumulating` with a falling edge after a crossing; a PID with a derivative term through four switches | Agreement at every frame. |
| The zero-error leave of §5: the default PID with `e = 0` after a derivative kick, at frames of 0.25, 5, 20, 60 and 900 s, and its mirror | The output leaves the limit and ends at the value §5 gives, at every frame period. |
| `BooleanToReal(SampleTrigger)` into `IntegratorWithReset` | The integral stays 0. This run shows on the tool that a sample is not integrated; it is a slice 13 expectation, and in the interim the engine integrates the sample for one frame. |

**Tolerance, and why one solver setting proves nothing here.** Responses that are piecewise
linear in time (the integrator, `MovingAverage`, `TimerAccumulating`, the rate-limited branch)
are compared as the existing integrator pilot is. The others are not that simple. `Limiter.mo`,
`LimitSlewRate.mo` and `Ramp.mo` write their switches as `smooth(…, noEvent(…))`, so cvode
integrates through each kink without locating it, and the harness's solver tolerance is `1e-6`.
An agreement of `1e-8` at a kink is not something one run can show. Two instruments replace the
single tolerance:

1. **A solver-tolerance sweep.** Each pilot with an exponential response or a switch is run at
   solver tolerances of `1e-6`, `1e-8`, `1e-10` and `1e-12`, and the largest difference from
   the engine over all frames is tabulated per tolerance. The pilot passes when the difference
   shrinks as the tolerance does and is within the stated bound at the tightest setting. A
   difference that stops shrinking above the bound is a finding about the engine or the model
   and is investigated; the bound is not widened to absorb it. The bound itself is set from the
   first sweep and recorded with it.
2. **A high-precision oracle.** For the closed forms and the switch instants the reference is
   not a solver at all: an event-driven solution of the vendored equations in at least 50-digit
   arithmetic, written independently of the engine's forms (the naive two-exponential
   expressions, with each exit bracketed at the regime function's own extremum). Its results
   are recorded as fixtures with the generator beside them, in the way the golden generator
   keeps its own forms. The engine's state is compared with it at every frame to a bound in
   units in the last place. Located instants are compared through that state and not directly: an
   instant at a flat crossing is ill-conditioned (§5), and a bound on it would fail correct code. This is the kind of
   reference that found the defect of §5; a solver at `1e-6` would have agreed with the wrong
   answer only where the answer was right.

**In the engine's own suites.** One interval against the same interval in parts, for every
class; a fuzz of each step against a fine-step reference, and of the PID step against the
high-precision oracle on the required cases of §11, asserting the state always and the final
regime only away from a tie (§11); the edge rules
of §1 one by one; the tests #1153 marked as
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
| Round 1: the defaults case of §5 and its mirror, `e` of 0, `±1e-17` and `±5e-324`, seven steps from 0.25 s to `4.5e5` s | the first version returns the limit for `e = 0` at 20 s and longer, and divides by zero at `e = 5e-324`; the corrected step is within `7.1e-17` of the 60-digit solution in all 49 |
| Round 1: the corrected PID and PI step against the 60-digit solution, 80,000 cases (§5) | none differs by more than `1e-6` of the output scale; worst `1.0e-13`; the first version differs in 2,408 and raises an arithmetic error in 33 |
| Round 1: a zero step, 80,000 cases | returns both states bit for bit in all |
| Round 1: one step against two parts, 80,000 cases | within `9.9e-14` |
| Round 1: switch count, 80,000 cases | at most 4, reached in 96 |
| Round 1: bit-pattern against arithmetic midpoint | worst `1.0e-13` against `5.6e-8`; at most 63 steps |
| Round 3: the kernel as computed in §5, over the whole claimed domain, 11,000 cases in eight strata | 10,805 compared: none differs by more than `1e-6` of scale, none is NaN, none raises; worst `1.1e-14` |
| Round 2 (superseded by the row above): `δ` as `((T − τ)/T)/τ`, 15,000 of the fuzz cases, and `T = 1e-170` with `τ = 3e-170`, which is below what the parameter floor allows | none differs by more than `1e-6` of scale, worst `3.9e-14`; at the extreme the product form divides by zero and the sequential form is within one unit in the last place of the 60-digit solution at three step lengths |
| Round 2: the decay fallback `x·exp(−a) + v·g(a)` | finite where the increment form overflows; moves a steady state in 15,777 of 100,000 cases, the increment form in none |

The first six rows are the first version's and were not run again. Its PI and PID rows used the
first version's step, which is wrong for `e = 0` with a derivative term on a long step; none of
those 800 cases, on steps of at most 32 s, hit the defect, so the rows stand for what they
covered and no more.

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
   by a class yet, so the PR says how it satisfies the dead-code lint. Add the commit pass with
   the advance. **Required tests of the PID kernel**, each against the high-precision oracle of
   §10, which this PR also adds:
   - the defaults case of §5 and its mirror at steps of 0.25, 5, 20, 60, 900, `1e5` and `4.5e5`
     s: the output leaves the limit and `x_I` ends within 4 units in the last place of the
     60-digit value `0.49662612677152703802` (mirror `0.50337387322847296197`), at every step.
     The script returns the doubles `0.49662612677152707` and `0.5033738732284729`; the
     kernel's own bits are its `libm`'s, so the test states a tolerance and not a bit pattern;
   - the same parameters and states with `e` of `−1e-17`, `1e-17`, `5e-324` and `−5e-324`, each
     against the oracle's own value for that case and step, since `x_I` then also moves by
     `r·h`;
   - a fuzz that holds, as separate strata so none can be sampled away: `e = 0` exactly;
     `abs(e)` log-uniform down to the smallest subnormal; `h/T` up to `1e6`; `T/τ` from `1e-6`
     to `1e6` in both orders, and within `1e-9` of 1; both limits as the start regime; equal
     limits; PI and PID. It asserts the state and at most four switches. It asserts the final
     regime only when the oracle's final unlimited output is further than a stated bound from
     both limits: no regime word is stored, and at a tie either answer is correct (the round-2
     review saw the regime differ from its oracle's in 398 of 40,000 correct results, almost
     all starts exactly on a limit);
   - the whole claimed domain of §5, against the oracle run at a precision that grows with the
     span of the parameters, as separate strata: every parameter log-uniform from `1e-13` to
     `1e307`; each parameter at `1e-13` and at `f64::MAX`; `Ti·Ni` overflowing; `Td/Nd`
     subnormal; `Td/Nd` overflowing; `h` at `f64::MAX/2` and log-uniform down to the smallest
     subnormal; `a` and `b` both infinite; the review's cases (`Ti = 1e308` with `Ni = 10`;
     `Ti = Ni = 1e-13` with `Td = 1e300`; the defaults at `h = 1e307`). It asserts a finite
     state within tolerance wherever the exact state is representable, and never a NaN. No
     parameter value is refused at load;
   - the decay step's overflow fallback (`x = −1e308`, `v = 1e308`) and a steady state `x = v`
     held bit for bit;
   - each exponential at its edge: `h/T` above 745, `h·abs(δ)` above 709, the exponential in `B`
     overflowing, `E` underflowing with `T < τ`, and `g` rounding to 1;
   - `t_σ` with `r` subnormal, with `(D₀/τ)/r` overflowing, and with that quotient within one
     part in `1e12` of 1;
   - the kernel called with a zero step returns both states bit for bit (the evaluator skips
     the advance at `h = 0`, and the kernel must not depend on that), and one step equals the
     same step in parts to a stated bound;
   - a located instant much smaller than its bracket (0.1 ms in `1e7` s), where the arithmetic
     midpoint loses eight digits.
3. **The switch.** All eight classes move to the kernels in one change, so each golden is
   re-blessed once: the layouts and state contracts of §7, `MovingAverage`'s edge, the
   `Expression` changes of question 5, the generator's independent forms, the strict-bit entries
   of question 4, the per-class and 14 G36 goldens, the flipped #1153 tests, and the execution
   profile, CDL coverage, verification evidence and divergence register for `INPUT-HOLD` and
   `FT-EXTRA`. The `AHU-0004` vectors pass unchanged in this PR.
4. **The OpenModelica pilots** of §10, after #1187 has advanced the pin, so that no table of
   this slice is taken with 1.25.1: new models, their recorded references through the
   existing workflow, and the conformance tests.
5. **The Library.** In `open-control-library`: run the vectors of the eleven exposed routines
   unchanged, re-bless the evidence of the 13 routines with a continuous class, and update the
   three scenario descriptions.

## 12. Not verified

**Measured, by script.** The rows of §10's table, and the script figures quoted where they are
used: the saturation example and its 6 % in §2, the left-rectangle check in §3, the overflow
fallback and its steady-state count in §1, and in §5 the fuzz tables, the form of `δ` and the
overflow of the PID note's form. Nothing else. A script is binary64 Python
and 60-digit decimal arithmetic on this note's formulas; it is not the engine, not `libm`, and
not OpenModelica.

**Argued, not measured.**

- The four-switch bound (§5). The round-1 review re-derived it, and the oracle, which has no
  bound built in, never exceeded four; neither is a proof check by a tool.
- That the excess crosses zero at most once in a phase, so that bisecting the predicate is
  sound (§5).
- That every decision other than the leave is safe against rounding because a wrong answer
  there is a continuous case (§5's table). The fuzz found no counter-example; the argument is
  per row and was not reviewed.
- That `B` has the sign of the excess when its terms nearly cancel at a phase end. In that case
  the crossing is at a time when every term of the state is as small as the cancellation, so
  either answer gives the same state to rounding. No case in the fuzz contradicts it.
- The recovery from a repeated refusal (§1): the zero-step frame, the reset, the restore.
- Where Checked execution refuses (§1), including that a non-finite output is refused at emit.
  Read from `oce-graph/src/tick.rs`; not run.
- The shared contract of §1 and the trait split. No code exists for either note.
- That no block integrates across a re-anchored gap (§7). It follows from the audit's contract
  for the call; slice 10 has not stated how the step is formed.
- That cvode steps through the kinks of `smooth(noEvent(…))` without locating them (§10). The
  sources were read; no run was made.
- The cost bound of 756 calls (§5): counted from the formulas.

**Not verified at all.**

- No engine code was run and no OpenModelica run was made.
- The step kernels exist only as Python. Their operation order, probe sites and `libm` bits
  are the build's, and so is their agreement across the four native cells.
- The exposure and corpus counts are the audit's.
- Statements about what the code does today come from reading it at `8e795e34`; none was run.
  The branch has since merged `69132b3b`, which changes no crate.
- That a sample into a continuous block integrates nothing on OpenModelica: no run was made for
  this note.
- Whether the determinism subset exercises a limited PI frame (question 4).
- The bound of the tolerance sweep, and whether cvode converges toward the engine on each pilot.
- The search of programmatic test models for integrator loops (§8).
- The PI closed forms for the instants on extreme magnitudes (§5).
- In the PID kernel's domain (§5): states between `1e290` and `f64::MAX`, which the fuzz did
  not compare; that a range-keeping product overflows only when the exact value does, which is
  argued and fuzzed, not proven; and the round-1 strata at their full 80,000, which were run on
  the round-1 forms and on 4,000 cases of the forms as now computed.
- The whole-domain fuzz drew 1,000 cases a stratum. One defect it found appeared once in 883
  cases of one stratum, so a rarer one of the same kind would have been missed; the build's
  fuzz has to be larger.
- Option D of question 7: it was not scripted. The OpenModelica NaN runs quoted there are the
  round-3 review's, not this note's.
- The event-iteration note was read at `ae18973c` and may change.
- That the continuous classes store raw NaN bits today was read at one site
  (`reals_filters.rs:288`), not surveyed.
- Whether the initial flag and the unset sentinel agree across `resume`: reported by the review
  from reading, not checked here (§7).
