# Block-wise hold for continuous blocks

**Design note for [#1160](https://github.com/jscott3201/open-control-engine/issues/1160), slice 7
of the 0.13.0 core correctness pass.** It designs the `INPUT-HOLD` and `FT-EXTRA` rows of the
[CDL semantics audit](cdl-semantics-audit.md) and takes up what the
[PID note](pid-anti-windup-discretisation.md) left open, except the PID step as computed, which
is a note of its own under
[#1207](https://github.com/jscott3201/open-control-engine/issues/1207) (§5). It changes no code,
golden or published claim. Every question it raised is decided (§9). Its build is slice 12,
[#1165](https://github.com/jscott3201/open-control-engine/issues/1165), in the steps of §11;
slice 11, [#1164](https://github.com/jscott3201/open-control-engine/issues/1164), is scoped from
§7 below.
Code is cited at `development` `8e795e34` as `file:line` under `crates/oce-blocks/src/` unless a
crate is named, and Modelica sources by file name under
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/` (pin `a131864`). The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour.

Settled by the owner on 2026-12-17 and not argued here:

- Each continuous block treats its inputs as held between evaluation instants, at the settled
  value at the start of the interval, and computes its own exact response to that held input.
  Open chains stay block-wise with a first-order bound (`CT-CHAIN`).
- The PID integral takes the exact held-input step, built once in slice 12. Its build step
  waits for #1207 (§5, §11).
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
tree. Those are checks of the mathematics in binary64, not engine runs, and no OpenModelica run
was made for this note. §10 lists what was measured and §12 what is argued or not verified. The
PID step as computed was checked more heavily, failed its fourth review, and is not in this
note (§5).

## 1. The convention

Frames are at times `t(k)`; `h` is the simulated step that ends at frame `k`: `t(k) − t(k−1)`
less any interval the host re-anchored over (§7). A continuous block keeps its state `x` as of
`t(k−1)`, after any event there, and one **held word** per input it integrates: the held value
`v(k−1)` of that input after frame `k−1`.

**Terms.** The [event-iteration note](event-iteration.md)
([#1161](https://github.com/jscott3201/open-control-engine/issues/1161), merged to `development`
as `a529da5b` while this note was in review) adopts this table, the four operations and the three rules below by reference, and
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
| **Emit** | In every pass. | `x⁻`, event memory, and the inputs that feed through. | The outputs, each through the canonicalising emit (below). In Checked execution each Real output is probed here, as today (`oce-graph/src/tick.rs:282`). |
| **Update** | In every pass, after the emit. | The pass's inputs. | Event memory. A reinitialisation is written here: in the pass where its trigger fires, the reset value computed from that pass's inputs replaces the interval state. |
| **Commit** | Once, after the last pass. | The held values of the inputs. | The held words, `v(k) = u(k)`. In Checked execution the interval state and the held words are probed here. |

**One word for event memory and a held value.** `TimerAccumulating`'s previous `u` and `Ramp`'s
previous `active` are event memory, and this note also uses each as the held word of that input.
That is sound because a sample falls inside the iteration: when the instant has settled, the
event memory of an input equals that input's held value, so one word serves both.

**NaN bits.** Every NaN this note emits or stores is the canonical quiet NaN
(`CANONICAL_NAN_BITS`, `oce-model/src/determinism.rs:12`). Today every Real output goes through
`emit_real` (`lib.rs:993`), which calls `canonicalize_real` (`oce-model/src/determinism.rs:21`),
and the discrete classes canonicalise the words they store (`discrete_sampled.rs:157`,
`discrete.rs:94`). The continuous classes differ among themselves. The PID family and `Ramp`
already canonicalise a state before storing it (`pid.rs:420`, `pid.rs:431`,
`reals_ramp.rs:158`). `IntegratorWithReset` (`reals_integrator.rs:154`), `Derivative`
(`reals_filters.rs:174`), `LimitSlewRate` (`reals_filters.rs:286` and `:288`) and
`MovingAverage` (`reals_moving_average.rs:363`) store the bits the arithmetic produced. NaN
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

Today each frame's input is credited to the interval *before* it: the update of frame `k` computes
`dt = t(k) − t(k−1)` from the block's own previous-time word (since slice 11, reads the driver's
`Ctx::step()`, the same subtraction) and steps with `u(k)`. The two-pass evaluator emits every
block from prior state and then updates every stateful block (`oce-graph/src/tick.rs:489` and
`:547`).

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
| `h = 0` (a repeated time) | The advance is skipped, as at the first frame: the advance changes no word, whatever the state and the held word are. The test is `h == 0.0` by value; the driver admits a time of `−0.0` after `+0.0`. The frame's events are evaluated, and `v` is replaced by the new input: the last value supplied at an instant is the one held. **So at a zero-step frame every interval-state word keeps its bits, a `−0.0` included, and that is what a block's tests assert.** A kernel is never called with a zero step by the evaluator. Called directly with one, it is required to return a state equal to `x` by value only: each kernel is `x` plus an increment that is exactly 0 for finite operands, and that sum turns a `−0.0` state into `+0.0`, as today's `x + increment` does. The skip does not rest on the kernels: `∞·0` is NaN, and the round-2 review found a finite pair, `x = −1e308` with `v = 1e308`, whose difference overflows. |
| Reset at `t(k)` | The reset inputs keep the settled-value rule of issue #800 ([pulse-event inputs](pulse-event-inputs.md)) unchanged. The advance over the interval that ends at the event is computed and then replaced by the reset value, as upstream `reinit` does. The interval after the event starts from the reset value and `v(k)`. |
| NaN held value | Where the block advances, the state is NaN from the next frame with `h > 0` on. Every form below is written so the NaN propagates: no comparison is allowed to absorb it. Only a reinitialisation removes it; `LimitSlewRate` has none, so its output then stays NaN (the owner's decision D7, §9). |
| Infinite held value | The IEEE result of the stated form over a step `h > 0`: an infinite state. Two exceptions: the slew limiters move at their finite rate, and in the PID the filter state `x_D` is infinite while what the integral holds is #1207's to state (§5). "An infinite state" holds for that one step: the next step toward the same infinity, if shorter than saturation, is `∞ + (∞ − ∞)·g`, a NaN, as the source's equation gives (noted 2026-12-18, [#1211](https://github.com/jscott3201/open-control-engine/issues/1211)). |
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

**Erratum (2026-12-25, [#1214](https://github.com/jscott3201/open-control-engine/issues/1214)).** For the PID
family the receipt names emit too. Its emit observes the terms it adds, and `P + D + x_I` before
the limiter, each with an expression of its own, so a non-finite integral is refused there as
`unlimited-output`, and an error whose `P` or `D` is not representable at the frame that supplies
it, as `proportional-term`, `derivative-term` or `proportional-plus-derivative`. A non-finite
error is refused earlier still, at the output of the block that makes it or as a host input. What
commit alone catches is the start value of the filter state at the first frame
(`derivative-seed-product` and `derivative-seed-offset`).

**Erratum (2026-12-18, [#1211](https://github.com/jscott3201/open-control-engine/issues/1211)): how the slew step keeps that promise.** The forms of §2 as
written do not: with `v − y` infinite the switch time is infinite, so the whole step stays at
the rate, overshoots past the true switch, and is infinite once `rate·h` overflows
(`y = −1e308`, `v = 1e308`, `R = 1e307`, `Td = 10`: `5e307` at `h = 15`, where the response is
`3.93e307`, and `+∞` at `h = 100`). Lead decision, recorded on the issue: the slew step returns
the finite, correct response whenever it is representable, which for finite `y` and `v` is
always. Two rules do it, and neither changes a bit of a step whose distance and result were
already finite:

- **The distance in halves.** When `v − y` is infinite with `y` and `v` finite, the step works
  on `ds = v/2 − y/2` and the half bands `bs = (rate·Td)/2`, formed as `(rate/2)·Td` when the
  product overflows. `ds` is tested against the two half bands in the source's chain order; if
  it is outside neither (a half band can still be infinite), the step is the decay step with
  its fallback. Otherwise `t₁ = ((ds − bs)/rate)·2`; for `h ≤ t₁` the result is
  `(y/2 + rate·(h/2))·2`; after it, `((v/2 − bs) + bs·g((h − t₁)/Td))·2`, and `v` itself when
  that `g` rounds to exactly 1.
- **The end of the rate phase.** Where `y + rate·h` is not finite although `y` is and
  `h ≤ t₁`, the result is the state at the switch, `v − rate·Td` (in halves,
  `(v/2 − bs)·2`). The travel can round past the largest `f64` there; the response cannot.
- **An infinite state at the rate stays infinite.** In a rate region an infinite `y` is
  returned as it is, whether or not `rate·h` overflows against it: the source's `der(y)` is
  the finite rate there, which never brings an infinite state back (lead decision, recorded on
  the issue; the sum `y + rate·h` as written is `∞ − ∞`, a NaN). A NaN operand still gives a
  NaN.

The promise is for finite `y` and `v`, and the result lies between them to within three units
in the last place of the larger. An infinite held `v` and an infinite step are outside it: the
kernel's rustdoc says what each returns.

In slice 12, with one pass, a reset frame emits the reset value and its update replaces the
state, so neither probe sees the discarded advance and the frame is accepted, as it is today,
when a reset frame computes no step (`reals_integrator.rs:145`, `pid.rs:396`). **That holds in
slice 12 only.** The event-iteration note records the owner's decision (its D5) that from
slice 13 a reset takes effect at the end of the pass that fires it and every pass is probed. The
firing pass then emits the advanced value, so a non-finite advance is refused at emit even
though the reset would discard it. This is decision D6 (§9).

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
  `PIDWithReset`), which discards the advanced state. From slice 13 this no longer works, as
  said above. `Ramp` is not in this list: it advances only while the held `active` is true, so
  a rising `active` follows an interval with no advance and has nothing to discard. Its way out
  is a frame with `active` false: the block then emits `u`, stores its words unprobed, and
  advances nothing after it. A reset of `PIDWithReset` clears the integral only, not the filter
  state (added on 2026-12-25 with
  [#1214](https://github.com/jscott3201/open-control-engine/issues/1214)). A large error moves the
  filter state too, and where that alone makes `D` overflow for an ordinary error, every later
  frame is refused, a reset frame included. What helps there is a restore, or the repeated time of
  the first item, but the latter only if the large error did not come with the first frame and no
  further frame was accepted after it;
- restore a snapshot taken before the large value was held, or start again from the initial
  state. With inputs and parameters that do not overflow, this always works. (Corrected on
  2026-12-24 with [#1212](https://github.com/jscott3201/open-control-engine/issues/1212): the note
  said "a snapshot". One taken after that frame holds the value too, and the refusal returns.)

One overflow is removed in the form itself rather than left to recovery. A decay step tests
saturation first (`g = 1` returns the target). Otherwise, when
`finite(x) ∧ finite(v) ∧ ¬finite(v − x)`, it is computed as `x·exp(−a) + v·g(a)`, which is
always finite there (script: `−2.13e307` for `x = −1e308`, `v = 1e308`, `a = 0.5`, where the
increment form gives `∞`); in every other case it is the increment form `x + (v − x)·g(a)`. The
test is exact, and the round-3 review measured the two forms within `3.9e-16` of each other
across the switch. The fallback is never reached at `x = v`, where it would not hold a steady
state (15,777 of 100,000 script cases moved, against none for the increment form).

**Erratum (2026-12-18, [#1211](https://github.com/jscott3201/open-control-engine/issues/1211)): saturation does not absorb a NaN state.** Read literally,
"`g = 1` returns the target" replaces a NaN state by the target on any long step, against the
NaN rule of the table above and decision D7. The NaN rule governs: a decay step whose state is
NaN returns NaN even when `g` rounds to 1, and the saturation test returns the target only when
the state is not NaN. An infinite state with a finite target and `g = 1` returns the target, as
written. Lead decision, recorded on the issue.

This recovery is argued from the rules above and from reading `tick.rs`; no engine exists to run
it on.

**Where the two notes meet.** The event-iteration note's §8 carries the same table from its
side. Both points are decided there (its D5), and neither changes slice 12.

| Point | Here | There | Status |
| --- | --- | --- | --- |
| Which pass shows a reset's value | The frame's one pass emits the reset value, and `y_reset_in` and `trigger` feed through, as today. `Ramp` emits `u(k)` on a rising `active` in the same way. | The update of the firing pass writes the reset value and the *next* pass emits it, as Modelica's `reinit` does; `trigger` and `y_reset_in` stop feeding through, and `Ramp` emits its frozen state in the pass where `active` rises. | Decided. Every such emit rule in §2, §5 and §6 is **the single-pass rule of slice 12**, where a frame has one pass; slice 13 replaces it. Held values are the same under both. |
| What Checked execution probes | The outputs at emit and the stored words at commit. | The same probes, in every pass. The firing pass emits the value from before the reset, so a non-finite advance refuses the frame. | Decided. Recovery by reset holds in slice 12 and ends with slice 13; from then a non-finite state is cleared by a snapshot restore or a reload. |

The event-iteration note's table has a third row, the fall of a sample, which says this note
does not decide it. That was so when the row was written. This note now takes the ruling quoted
in the terms table: a sample falls inside the iteration, there is no release phase, and the
held value is the settled value with every sample false.

## 2. The classes

`g(a) = −expm1(−a)` is the fraction of a first-order decay completed after `a` time constants;
`g(0) = 0` and `g` rounds to 1 for `a` above about 37. **Saturation rule:** a decay step is
`x + (target − x)·g`, and when `g` rounds to exactly 1 the step returns `target` itself. Without
the rule a long step lands one unit in the last place from the target in about 6 % of random
cases (`72.0 + (21.3 − 72.0)` is `21.299999999999997`), and `Derivative` with its time constant
at the `1e-13` floor multiplies that by `k/T`: an output of `0.0355` where the exact response is
0. A zero step is skipped (§1), and the form would add an exact zero. When `target − x`
overflows for finite operands the step takes the fallback form of §1.

**Errata (2026-12-18, [#1211](https://github.com/jscott3201/open-control-engine/issues/1211)).** Two sentences of this section allowed two readings that give
different bits. Both are decided (lead decision, recorded on the issue), and the kernels and
every later transcription follow these:

1. **A NaN state is not saturated away.** When `g` rounds to exactly 1 the step returns
   `target` only if the state is not NaN; a NaN state gives NaN at every step length (§1). In
   `LimitSlewRate` a NaN `d` lands in the linear region, where this applies.
2. **The slew step saturates after its switch too.** The form after the switch,
   `(v − R·Td) + (R·Td)·g((h − t₁)/Td)`, is a decay step toward `v`: when that `g` rounds to
   exactly 1 the step returns `v` itself, and the written formula applies for `g < 1`. Without
   it `(v − R·Td) + (R·Td)·1.0` differs from `v` in 31,668 of 200,000 random script cases
   (`v = 0.1`, `R = 0.3`, `Td = 3` gives `0.09999999999999998`), and a limiter would not be at
   its input after one long frame.

| Class | Interval a sample is credited to today | Becomes | Feedthrough after |
| --- | --- | --- | --- |
| `IntegratorWithReset` | `u(k)` over `(t(k−1), t(k)]`, added after frame `k` emits (`reals_integrator.rs:148`): the output trails by one frame of input after the start and each reset. | `u(k−1)` over `(t(k−1), t(k)]`, visible at frame `k`. | `y_reset_in`, `trigger` (unchanged) |
| PID integral | `e(k)` and `S(k)` over the interval before `k`, explicit (`pid.rs:399`). | `e(k−1)` over `(t(k−1), t(k)]`, exact; the step is #1207's (§5). | `u_s`, `u_m`, and `trigger` in the modes with an integrator (unchanged) |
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
  `y_reset_in` and `trigger`, is the single-pass rule of slice 12, replaced in slice 13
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
- The PID's filter is the same response with `u = e` and `T = Td/Nd`, a parameter, so it holds
  only `e`. It moves with the PID step, and how its step number is formed over the legal
  parameter range is #1207's (§5).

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
  `y⁻ = (v − R·Td) + (R·Td)·g((h − t₁)/Td)`. When that `g` rounds to exactly 1, `y⁻ = v` itself
  (erratum 2 above).
- `d < F·Td`: the mirror image with `F`.
- **One switch at most, no iteration.** The linear region is absorbing under a held input: the
  distance to `v` only shrinks. The regime is carried across the switch, not re-classified from a
  rounded state.
- The comparisons are the source's chain, so a NaN `d` takes the last branch and `y⁻` is NaN.
  That branch is the linear region, and its saturation rule does not apply to a NaN state
  (erratum 1 above), so `y⁻` is NaN at every step length.
  Today a NaN increment is dropped by `det_max` (`oce-model/src/determinism.rs:60`) and the
  output moves at the falling rate. The class has no reinitialisation after its first frame, so
  under this form one NaN input makes the output NaN for the rest of the run, in Reference
  execution; Checked execution refuses the input at its frame. The owner decided on 2026-12-17
  that this is the behaviour (D7, §9): it is the source's literal consequence, no divergence is
  registered, and today's drop goes.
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
  and replaced in slice 13 in the same way.
- The held `active` is the previous-active word the block already stores
  (`reals_ramp.rs:18`). An inactive block stores its words unprobed, as today (`:162`).
- A NaN held `u` while the held `active` is true makes `y_internal` NaN, by the same kernel and
  the same decision (D7). It stays NaN until `active` next rises, where the source's `reinit`
  loads `u`; while `active` is false the block emits `u`.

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

**Erratum (2026-12-24, [#1212](https://github.com/jscott3201/open-control-engine/issues/1212)).** The rule for `passed` above is wrong at one point: a
threshold reached exactly at the frame where `u` falls. The source keeps `passed` false there.
Its documentation says so (`TimerAccumulating.mo:158`), and its equations agree: `not u` fires at
that instant, and the `when` that sets `passed` needs `u`. So the falling frame sets `passed` only if
`acc⁻` is past the threshold, not when it has just reached it. The comparison takes the dwell
tolerance on both sides: an `acc⁻` within it, short or past, is a crossing at the frame. The next
rising `u` then compares the accumulated time with the threshold and sets `passed`, as the source's
`when u then passed = t <= yAcc` does.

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
| Other tracked CXF documents | 173 | 3: `library_rules/AHU-0004` and its two mutants, as they were before #1235 |
| Library at `d660aa3` | 688 | 60: 11 routines (`AHU-0004`, `CHW-0009`, `FCU-0001`, `HP-0002`, `HW-0001`, `HW-0011`, `PMP-0004`, `RTU-0001`, `TOWER-0003`, `VAV-0005`, `VFD-0004`) and 49 of their mutants |

Every hit is a `Change` or `Edge` pulse, converted to Real and averaged by `MovingAverage`. In
those documents slice 12 moves each counted pulse one frame later: today a pulse at frame `k` is
credited to the interval before `k` and shows at frame `k`; in the interim it is held over
`(t(k), t(k+1)]` and shows at frame `k + 1`, with the same weight on a uniform frame period.
After slice 13 it has no weight, which is why those counters are replaced first
([open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260)) and
their goldens are not re-blessed by slice 13.

`MovingAverage` is the only class those documents expose, not the only one a pulse reaches. (Added
on 2026-12-24 with [#1212](https://github.com/jscott3201/open-control-engine/issues/1212). The
audit's scan followed pulses to all three inputs below and found no document with the last two.)
What a pulse one frame wide adds:

| Input | Before B5 | From B5 until slice 13 | After slice 13 |
| --- | --- | --- | --- |
| `MovingAverage.u`, a converted pulse | the interval before the pulse | one frame period, one frame later | nothing |
| `IntegratorWithReset.u`, a converted pulse | the interval before the pulse | one frame period, one frame later | nothing |
| `TimerAccumulating.u` | nothing: an interval counted only with `u` true at both its ends | one frame period, one frame later, so `passed` can become true from pulses alone | nothing |

With `Change(a)` into `TimerAccumulating(t = 120).u`, frames of 60 s and `a` changing at 120, 300
and 480 s, `y` stayed 0 before B5. It now reaches 180 s, and `passed` turns true at 480 s.

## 5. The PID

**What is in this note and what is not.** The owner's ruling stands: the PID integral takes the
exact response to the held error, built once. This section keeps what the hold design needs
from the PID: the state it carries, its regimes, the bound on limiter switches and its place in
the build. **The step as computed is not here.** Earlier versions of this note carried it: the
forms in binary64, the leave test, the bisection that locates a switch, the claimed parameter
domain and the fuzz tables. They were reviewed four times. Every round found the hold design
sound and found defects in those forms. The fourth found that the decision to leave a limit can
be made by rounding noise when `T/τ` is below rounding, that one form divides by zero when `T/τ`
rounds to exactly 1, that the claim of a NaN-free domain was false where a difference of finite
operands overflows, and thirteen places where a transcription has to guess. **The computed forms
are not yet fit to transcribe.** The step is now a note of its own, a normative algorithm with
a committed reference script, under
[#1207](https://github.com/jscott3201/open-control-engine/issues/1207), and the PID build step
of §11 waits for it. The removed text is §5 of this file at commit `01e8f6be` (GitHub #1172), kept for whoever writes that note; nothing in it, and no formula below, is to be
transcribed into a kernel.

**Notation**, from the [PID note](pid-anti-windup-discretisation.md): `T = Ti·Ni`, `τ = Td/Nd`,
`r = k·e/Ti`, `P = k·e`, and `D₀ = k·Nd·(e − x_D)`, the derivative term at the start of the
interval. Here `r` is that note's integral rate, not the block's parameter `r`. These name
mathematical quantities and are not instructions for forming them: `T` and `τ` overflow and
underflow on legal parameters (`Ti = 1e308` with `Ni = 10`, round 3).

**State and output.** The block holds one word more: the error `e(k−1)`. Everything the step
needs follows from it and the two states. The advance moves the filter state and the integral
over `(t(k−1), t(k)]`; frame `k` emits `lim(P(k) + k·Nd·(e(k) − x_D⁻) + x_I⁻)`. No regime word
is stored: a new error re-classifies the regime at each frame by the limiter's own comparisons
(`pid.rs:162`). A reset sets `x_I = y_reset − (P(k) + D(k))` from the advanced filter state;
that the frame's one pass emits the reset output is the single-pass rule of slice 12,
replaced in slice 13 (§1; `PIDWithReset.mo` reinitialises only the integral). What the integral
holds after an infinite held error is #1207's to state.

**The regimes.** With `e` held, write `D(t) = D₀·exp(−t/τ)` for the derivative term, `w` for the
unlimited output `P + D + x_I`, and `ε = w − L` for the excess at a limit `L`. At every time in
the interval the block is in one of three regimes:

- between the limits: `x_I′ = r`, so `w′ = σ` with `σ(t) = r − D(t)/τ`;
- at `yMax` or at `yMin`: the anti-windup term acts, `x_I′ = r − ε/T`, so `ε′ = σ − ε/T`.

Each regime is a linear equation with a closed-form solution, and the step is those solutions
joined at the instants where the regime changes (a **switch**). A PI has `D₀ = 0` and a
constant `σ`.

**At most four switches per interval (proven here, checked by script).** `D(t)` is monotone and
keeps its sign, so `σ` changes sign at most once, at `t_σ = τ·ln(D₀/(r·τ))`, which exists only
when `D₀` and `r` have the same non-zero sign and `abs(D₀)/τ > abs(r)`. "Sign" has three values
throughout, and a zero of either sign counts as 0. Take a phase on which `σ > 0` (the other
sign mirrors it):

1. Limited at `yMin`, `ε ≤ 0`, so `ε′ > 0`: the excess rises monotonically and the block leaves
   the limit at most once.
2. Between the limits `w` rises monotonically, so it can only reach `yMax`.
3. Limited at `yMax`: at `ε = 0`, `ε′ = σ > 0`, so the output cannot come back. The limit `σ`
   points to is absorbing for the phase.

A phase therefore holds at most two switches, in a fixed order, and an interval at most two
phases: **four switches**. A PI has one phase, which is the PID note's two. The evidence beside
the proof: a fine-step integration alone, with no closed form, found at most four in 4000
random PID cases (216 reached four); the event-driven high-precision solutions of the review
rounds, which follow the regimes event by event with no bound built in, found at most four in
80,000 cases (round 1) and in the round-4 review's own 17,000; the PID note records four in 5
of 120 cases; and the round-1 review re-derived the bound independently. The bound is a
statement about the equations. It does not depend on how a kernel evaluates them, and the
defects of the removed forms do not touch it.

**What the hold design requires of the step.** #1207's algorithm is the advance of the PID
family, so it has to fit §1:

| Requirement | Why |
| --- | --- |
| It maps `(x_I, x_D, e(k−1), h)` and the parameters to `(x_I⁻, x_D⁻)`, reads no connector and raises no fault. | The advance of §1; refusal is the probes' (D6). |
| It is a fixed sequence over at most two phases and four switches, with no loop over switches, no cap, no sub-stepping and no refusal (D1), and a fixed bound on maths-library calls with no allocation. | `no_std` targets, and a frame's cost that does not depend on its data. The bound's number is #1207's: the removed text said 756 calls, and the round-4 review counted about 880 for the same text. |
| It is defined for `h > 0` only. Called with a zero step it returns both states equal by value. | The evaluator skips the advance at `h == 0.0` (§1). |
| One step equals the same step taken in parts, to a stated bound. | A host that adds a frame must not move the result. |
| A NaN in the held error or a state propagates, and every stored word is canonical. | §1. |
| Its domain is stated honestly: the parameters as `registry/pid.rs:73-96` bounds them (each of `k`, `Ti`, `Td`, `Ni`, `Nd` at least `1e-13`, finite, no upper bound), `yMin ≤ yMax` finite, and a step up to `f64::MAX/2`, the largest difference of two times the driver accepts (`oce-graph/src/frame.rs:77`), with a rule for each place a finite operand pair overflows. No legal parameter value is refused at load. | Rounds 3 and 4. |
| The filter state moves by the exact decay of §2 with `u = e` and `T = Td/Nd`, and the note says how that step number is formed when `Td/Nd` itself is not representable. | The PID's D term and `Derivative` are the same response. |

**The open questions of the PID note** are decisions D1 to D5 in §9.

## 6. Feedthrough and the frame-0 schedule

| Class | Today | Change |
| --- | --- | --- |
| `MovingAverage` | `feeds_through(u, y)` is true (`reals_moving_average.rs:318`). | False: under §2 the output reads only state. Its feedback loops stop being `algebraic-loop` and become continuous loops, refused by §8 until slice 15. |
| `LimitSlewRate` | True for both values of `enable` (`reals_filters.rs:253`). | Kept in both, as ruled: the schedule never depends on `enable`, and a loop closed only through the block stays `algebraic-loop`. An enabled block reads `u` at emit at frame 0 only. |
| `Ramp`, `Derivative`, the PIDs, `TimerAccumulating`, `IntegratorWithReset` | As §2's table. | None. |

**Frame 0.** One frozen order serves every frame; frame 0 has no advance pass.

| Class | Emits at frame 0 | Needs before it |
| --- | --- | --- |
| `IntegratorWithReset` | `y_start` | `y_reset_in`, `trigger` (declared feedthrough; until slice 13, see below) |
| PID family | `lim(P(0) + yd_start + xi_start)` | `u_s`, `u_m` |
| `Derivative` | `(k/T)·(u − seed)` | `k`, `T`, `u` |
| `MovingAverage` | 0 | nothing |
| `LimitSlewRate` | `u(0)` | `u`'s producer, which the kept edge orders first |
| `Ramp` | `u(0)` | `u`, `active` |
| `TimerAccumulating` | 0, and `passed` as today | `u`, `reset` |

The feedthrough of the reset inputs (`y_reset_in` and `trigger` of `IntegratorWithReset`,
`trigger` of `PIDWithReset`) belongs to the single-pass rule of slice 12 and lasts until
slice 13 (§1), which moves a reset's value to the next pass: those edges then go and the
schedule moves again. `Ramp` keeps its edges either way, because its output equation reads `u`
and `active`; only what it emits on a rising `active` changes.

Dropping `MovingAverage`'s edge can move the block earlier in the sorted order of a document
that declares it before its input's producer. No value changes, since any valid order computes
the same frame; the schedule bytes of such a blob move, inside a change that moves every blob.

## 7. State words

Slice 11 retires the previous-time words and lands first; slice 12 then adds the held words.

> Slice 11 is built (#1231, #1232). Every class stores the words of the column "After slice 11";
> the file and line references in this section are to the sources before it.
> The held words are built for every class of this table (#1212, #1213, #1214).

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
validators in `state_contract.rs` follow the layouts. The engine version separates them: slice 11
shipped in 0.13.0, and the first switch, B5, moves the workspace to 0.14.0 (§11).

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

## 9. Decisions

Every question this note raised is decided, all on 2026-12-17. The owner's decision, D7, is
recorded on [#1160](https://github.com/jscott3201/open-control-engine/issues/1160). The lead
settled the other seven on this note's recommendations, after four review rounds had found the
costs stated for every option. The alternatives not chosen follow the table.

| # | Decision | By | Reason | Where |
| --- | --- | --- | --- | --- |
| D1 | **The PID step has no switch cap.** A held error gives at most four limiter switches in an interval, so the step is a fixed sequence with no sub-stepping and no refusal. `SWITCH-CAP` stays for the nonlinear loop components of slice 9. The sequence itself is #1207's algorithm, and the decision rests on that algorithm meeting its own done-when. | Lead | The bound is proven in §5, was re-derived in review, and no oracle exceeded it. A cap would add a refusal type and a host recovery path for a mode no corpus sequence uses. | §5 |
| D2 | **What Reference execution does at the cap** does not arise: there is no cap (D1). | Lead | Follows from D1. | §5 |
| D3 | **`expm1` and `log1p` join the pinned maths module.** Both exist in the pinned `libm` 0.2.16 and are not exported by `math.rs` today (checked in the crate source). | Lead | `g(a)` is exact to rounding for small `a` only through `expm1`: `1 − exp(−a)` loses half its digits near `a = 1e-8`. The decay kernels of `Derivative`, `LimitSlewRate` and `Ramp` need it whatever the PID step uses. The cost is two more functions in the set the strict-bit evidence observes. | §2, §11 |
| D4 | **The strict-bit corpus widens in the PR that puts a transcendental into state**, and that PR's four native cells are green on the new entries before its re-blessed goldens are accepted: a decay frame of `Derivative` and a switch frame of `LimitSlewRate` with those classes; with the PID step, a limited and a leaving PI frame, a long zero-error leave, a case near `T = τ` with a tiny error and a `T < τ` case, as #1207 names them. Standing rule 3 lets those tests change only when an issue says so, so the sub-issues of #1165 say it. | Lead | Without them the only cross-architecture evidence for such state is whatever the determinism subset's fixtures happen to exercise. | §10, §11 |
| D5 | **An `Expression` identifier with no live site is removed, and its number is never reused.** Each step removes the identifiers whose last site it removes. The implicit filter helper (`dynamics.rs:39`) and the clamp of its increment (`dynamics.rs:53`) keep a caller until the PID step, so 27, 29 and 110 (`filter-numerator`, `filtered-value`, `weighted-filter-input`), 26 (`filter-increment`), 28 (`filter-step-ratio`, unless a kernel still forms `dt/T` at a site) and 119 and 120 (`anti-windup-correction`, `corrected-integral-error`) are expected to go there. 117 and 118 stay if #1207's algorithm computes the excess and `k·Ni` at a site. Under D6 the probes of an advance sit on the stored words, so identifiers of other intermediate products may lose their site as well; each PR lists what it removes. **Breaking (API)** for `oce-blocks`, and the labels leave fault receipts. | Lead | Keeping a dead identifier costs an exemption in the witness test, which requires a live site for each. | §11 |
| D6 | **The advance raises no fault.** The output probe at emit and the state probe at commit see its result. In slice 12 a reset at the frame discards a non-finite advance, as today; a frame with no reset is refused, and keeps being refused until the host takes one of the steps of §1. | Lead | The advance runs before the frame's inputs are known, so it cannot know whether a reset will discard its result. Costs accepted: the receipt names the output or the stored word, usually at emit, not the product that overflowed; the zero-step recovery works only for held values the host controls; and recovery by reset ends with slice 13 (the event-iteration note's D5), after which the way out is a restore. | §1 |
| D7 | **A NaN input to `LimitSlewRate` in Reference execution propagates and sticks.** The output is NaN from the next frame until a snapshot restore or a rebuild. `Ramp` shares the kernel and the rule: its `y_internal` is NaN until `active` next rises, where the source's own `reinit` loads `u`. No divergence is registered, and today's drop of the NaN increment (`oce-model/src/determinism.rs:60`) is removed. Checked execution, the host default (`oce-api/src/execution_mode.rs:19`), refuses the frame that carries the NaN and leaves the state untouched. | Owner | It is the literal consequence of the vendored `LimitSlewRate.mo`, which has no reset, and the standing rule is alignment with the CDL source with divergences removed, not documented. It is also the rule of §1 that every other continuous class follows. | §1, §2 |
| D8 | **Slice 12 introduces advance and commit; slice 13 adds only the loop over emit and update.** The held value is defined by the owner's ruling on a sample's fall (#1161), and which pass shows a reset's value is the event-iteration note's D5; neither changes slice 12. | Lead | Both notes state the same contract. The cost is a commit pass that, with one pass per instant, does nothing a combined update could not. | §1 |

**Errata (2026-12-24, [#1213](https://github.com/jscott3201/open-control-engine/issues/1213)).**

- **D5, the clamp of the filter increment.** Only `LimitSlewRate` and `Ramp` called it, so
  `filter-increment` (26) lost its last site with B6 and not with the PID step. The two bounds of the
  clamp went with it: `falling-step` (25) and `rising-step` (74), which D5 does not name. The six
  others D5 expects to go with the PID step still have their site there.
- **D4, where the entries live.** The strict-bit corpus cannot widen. It is one capture at one Git
  revision, the retained archives must match its inventory of 21 signals, and its oracle column is
  the goldens, which D4 wants accepted after it. The entries are a table beside it, `held_inputs.tsv`,
  as `expm1` and `log1p` have: exact answers from a script, and the engine's bits, which every native
  cell must return. The entries of the PID step can join it.

**Errata (2026-12-25, [#1214](https://github.com/jscott3201/open-control-engine/issues/1214)).**

- **D5, what went with the PID step.** Thirteen identifiers lost their last site, not six: 12
  (`derivative-scale`), 27 (`filter-numerator`), 28 (`filter-step-ratio`), 29 (`filtered-value`),
  44 (`integral-increment`), 45 (`integral-sum`), 110 (`weighted-filter-input`), 116
  (`integral-slope`), 117 (`anti-windup-numerator`), 118 (`anti-windup-denominator`), 119
  (`anti-windup-correction`), 120 (`corrected-integral-error`) and 121 (`integral-gain`). 117 and
  118 did not stay: no site forms an excess over a limit or `k·Ni`. 12, 44, 45, 116 and 121, which
  D5 does not name, were products of the explicit integral step and of the old derivative gain
  (decision R5 of the [step note](pid-held-input-step.md)).
- **D4.** The entries of the PID step joined `held_inputs.tsv`.

**Considered and not chosen.**

- **D1.** Keeping the audit's cap (halve the step to a fixed depth, then refuse) costs the
  sub-stepping, a refusal type and a recovery path, and leaves D2 open. Holding the anti-windup
  term at its interval-start value in PID mode is approximate, against the ruling.
- **D6.** An advance that probes its own arithmetic and refuses at once would refuse a reset
  frame that is accepted today. Computing the step inside emit and update, where the reset is
  known, doubles the transcendental calls, and slices 13 and 15 add the pass anyway.
- **D7.** Three other behaviours were put to the owner. Restarting from the input once it is
  finite is loud and clears itself, but the command jumps, which is the one thing a rate limiter
  exists to prevent. Keeping today's drop is silent: the command falls at the full falling rate
  for a frame with nothing to show the input was bad. Emitting NaN while keeping the last good
  state recovers without a jump, but the output is then not the state and it would be a
  registered divergence. None is the source's equation. Upstream defines nothing after the NaN:
  the round-3 review ran one inline model and OpenModelica aborted the simulation when the input
  turned NaN (1.25.1 with dassl and cvode, 1.27.1 with dassl). In every case a host must already
  map a NaN command to a safe actuator position, and Checked execution protects it under any
  choice.

## 10. Validation

**What re-blesses** (the audit's slicing table, row 12):

| Evidence | Re-bless |
| --- | --- |
| Per-class goldens under `tools/golden-gen/goldens/CDL/` | `Reals/IntegratorWithReset`, `PID`, `PIDWithReset`, `Derivative`, `MovingAverage`, `LimitSlewRate`, `Ramp` and `Logical/TimerAccumulating`. The generator derives each response in its own arithmetic form, not the engine's. (Corrected on 2026-12-24 with [#1213](https://github.com/jscott3201/open-control-engine/issues/1213): for the decays the goldens are bit-exact and another form differs in the last place, so the generator transcribes the forms of §2, with its own pinned `libm`. Its tests hold them against the textbook exponential, a fine-step integration and answers in exact arithmetic. The same holds for the PI of [#1214](https://github.com/jscott3201/open-control-engine/issues/1214), whose listing it transcribes for the case without a derivative term.) |
| G36 fixture goldens | The 14 fixtures that hold a continuous class; the golden of every other fixture stays byte-identical. |
| Library evidence | Its 13 routines that hold a continuous class, in `open-control-library`. |
| Blobs and snapshots | Those that hold a converted class, by layout, at each of the switches B5, B6 and B7 (§11). All blobs and snapshots move once more, by version, in B5, which bumps the workspace to 0.14.0. |

**Against OpenModelica**, on the `tools/openmodelica-event-reference` harness, at the release
the pin advances to under
[#1187](https://github.com/jscott3201/open-control-engine/issues/1187) and not at 1.25.1, whose
`sample()` stays true through the event iteration. Every input held between frames:

| Run | Expectation |
| --- | --- |
| `IntegratorWithResetRampPilot` (exists) | Equal at every frame; the documented one-frame lag and its test text go. |
| The PID note's runs: the default PI held at its limit and released, leave-cross-reach, at 0.25, 1 and 2 s frames; Building 33; the `Ti = 1e20 s` pilots | Agreement at every frame period. Taken with the PID step (B9 in §11). |
| New pilots: `MovingAverage` in warm-up and with a full window; `Derivative` after a step; `LimitSlewRate` with its switch inside a frame; `Ramp` with `active` toggling; `TimerAccumulating` with a falling edge after a crossing | Agreement at every frame. |
| A PID with a derivative term through four switches | Agreement at every frame. Taken with the PID step (B9). |
| The zero-error leave: the default PID (`k = 1`, `Ti = 0.5`, `Td = 0.1`, limits 0 and 1) with `e = 0` after a derivative kick, at frames of 0.25, 5, 20, 60 and 900 s, and its mirror. The first version of this note's step missed this leave on steps of 20 s and longer | The output leaves the limit and ends at the value #1207's reference gives, at every frame period. Taken with the PID step (B9). |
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
   **Done for the six classes (2026-12-25, [#1215](https://github.com/jscott3201/open-control-engine/issues/1215)).**
   The largest difference falls from about `1e-5` at `1e-6` to `7.3e-11` at `1e-12` for the classes
   with an exponential response, and from `4.8e-10` to `9.1e-13` for the three linear ones. The first
   go on falling at tighter tolerances; the linear ones have reached a floor. The tool sees each step
   of the input table late, by the hysteresis of its relations, `1e-4 * tolerance * (t + 1)` s, and by up
   to about `1e-12` s more over these ten seconds, which no tolerance lowers. That part grows with the
   time, to `1.0e-10` s at 9000 s in the pilots of #1216, and its cause is not known. The raw results
   show no event at a switch, as said above
   ([evidence](../verification-evidence.md#inputs-held-between-frames-against-openmodelica)).
   **Done for the PID (2026-12-25, [#1216](https://github.com/jscott3201/open-control-engine/issues/1216)).**
   Every run of the table above agrees at every frame and frame period, the zero-error leave at 900 s
   included. With the parameters of the table, the largest difference falls from `4.0e-5` at `1e-6` to
   `3.6e-11` at `1e-12`. Beside a controller with no parameter at its default it falls from `1.7e-4`
   to `5.2e-10`. No floor is reached. The engine and #1207's reference agree to rounding, so the
   difference is the solver's error
   ([evidence](../verification-evidence.md#the-pid-classes-against-openmodelica-and-the-reference)).
2. **A high-precision oracle.** For the closed forms and the switch instants the reference is
   not a solver at all. For the PID step it is #1207's committed reference script; for the decay
   and slew kernels it is written with B4. In each case it is an event-driven solution of the vendored equations in at least 50-digit
   arithmetic, written independently of the engine's forms (the naive two-exponential
   expressions, with each exit bracketed at the regime function's own extremum). Its results
   are recorded as fixtures with the generator beside them, in the way the golden generator
   keeps its own forms. The engine's state is compared with it at every frame to a bound in
   units in the last place. Located instants are compared through that state and not directly: an
   instant at a flat crossing is ill-conditioned (the round-2 review measured instants 453
   units in the last place from its oracle's with the states agreeing to `1e-15`), and a bound
   on it would fail correct code. This is the kind of reference that found every defect of the
   PID step in review; a solver at `1e-6` would have agreed with the wrong answer only where
   the answer was right.

**In the engine's own suites.** One interval against the same interval in parts, for every
class; a fuzz of each step against a fine-step reference, and of the PID step against the
high-precision oracle on the cases #1207 requires; the edge rules of §1 one by one; the tests
#1153 marked as pinning a defect, flipped to the continuous values their rustdoc states;
`g36_freeze_protection_heating_coil_continuous_time.rs` tightened from an Euler bound to
rounding, and the `frame_rate_dependence` labels removed where the dependence is gone. (It is not
gone everywhere, 2026-12-25, [#1214](https://github.com/jscott3201/open-control-engine/issues/1214). The three
labels of the return fan's direct-pressure sequence stay: its PI has an error that moves between
frames, from a `MovingAverage`, and holds it over each frame. That is `CT-CHAIN`, not the PI's own
step. The other five labels went.)

**The Library's vectors do not all pass unchanged.** (Corrected on 2026-12-24 with
[#1212](https://github.com/jscott3201/open-control-engine/issues/1212). The note predicted that
they would, from the audit's model, in which each counted pulse shows one frame later.) The
prediction holds for the copy of `AHU-0004` that this repository then had: its scenarios kept their
verdicts and both mutants were still caught, one of them a frame later and the other in an earlier
scenario.
Library `development` at `f2190f4` on B5 passes 1896 of 1922 scenarios. All 1922 pass on the engine
before it. The 26 that change are in four rules: 9 in `HW-0011`, 6 in `VFD-0004`, 6 in `VAV-0005`
and 5 in `SYS-0006`. The model looked at pulses only, and there are three causes:

- **One frame later, and right.** In `SYS-0006` a step of 2.5 at 3600 s brings the mean over 3600 s
  to its strict limit of 1.5 at 5760 s, so the first frame above it is the one at 5820 s. The old
  convention counted the step one frame early, and the vectors hold those times.
- **The first frame.** `MovingAverage` gives 0 at its start, as the source does. There the 0 lasts
  about a millisecond; here the next block holds what it computed from it for a whole frame. In
  `|u − mean(u)|` that is all of `u`: a constant speed of 50 % gives a mean deviation of 50 % after
  the first 60 s.
- **An average of the deviation from an average** (`CT-CHAIN`). Held at the start of each interval
  it reads high, where the old convention read low by a similar amount. In
  `speed_mad_just_below_threshold` of `VFD-0004` it is 5.23 at the frames from 1800 s on, against
  4.83 to 4.92 before and 5.05 to 5.07 in continuous time (by script, exact arithmetic). The limit is
  5, so the scenario expects "clear" for a signal above it.

**Decision (planning project, 2026-12-24, on #1212): the engine stays as designed.** The first
frame gets no rule of its own and stays with the source. The Library adapts before its engine pin
moves
([open-control-library#346](https://github.com/jscott3201/open-control-library/issues/346)).
`HW-0011`, `VFD-0004` and `VAV-0005` get a start-up wait
([open-control-library#268](https://github.com/jscott3201/open-control-library/issues/268)). An
expectation of the four rules may be corrected, each worked out from the continuous signal and
never copied from the engine. 0.14.0 is not tagged until every Library rule passes on it.

**Since then (2026-12-24, [#1235](https://github.com/jscott3201/open-control-engine/issues/1235)).** This
repository's copy of `AHU-0004` is the one of Library v0.3.1. It counts with a sampled counter and
holds no `MovingAverage`, so its vectors no longer say anything about this slice. In that release
`HW-0011`, `VAV-0005` and `VFD-0004` still average a pulse, and they are the Library's evidence.

**Checked for this note, by script and not by an engine run:**

| Check | Result |
| --- | --- |
| Decay step against RK4, 300 random cases | within `5.4e-14` |
| Slew step against RK4, 400 cases (70 with the switch); one step against two parts | within `1.4e-10`; parts within `1e-12` |
| Switch count of a PID with a derivative term, by fine-step integration alone, 4000 cases | at most 4, reached in 216 |
| Round 2: the decay fallback `x·exp(−a) + v·g(a)` | finite where the increment form overflows; moves a steady state in 15,777 of 100,000 cases, the increment form in none |

The first three rows are the first version's and were not run again. The script checks of the
PID step (its fuzzes against high-precision solutions in rounds 1 and 3) were removed from this
note with the step (§5); the round-4 review found failures inside the strata those fuzzes excluded or sampled
thinly, so they are evidence for #1207 to redo, not results.

## 11. Build plan for slice 12

Slice 12 is [#1165](https://github.com/jscott3201/open-control-engine/issues/1165). The steps
below are PR-sized, in dependency order, and meant to be cut into sub-issues of it. B1 to B4
change no frame result. B5, B6 and B7 are the switches, by class group.

### What it waits for

| Dependency | What it is | Which steps wait |
| --- | --- | --- |
| [#1164](https://github.com/jscott3201/open-control-engine/issues/1164) | Slice 11: the driver supplies the step and the previous-time words go (§7). Released in 0.13.0 | B3 and everything after it |
| [#1207](https://github.com/jscott3201/open-control-engine/issues/1207) | The PID step as a normative algorithm, with its reference script (§5) | **B7 is blocked by it**, and through B7 so are B9 and B10 |
| [#1187](https://github.com/jscott3201/open-control-engine/issues/1187) | The pinned OpenModelica image advances to a release in which a sample is true in the first event iteration only | B8 and B9: no table of this slice is taken with 1.25.1 |

**Rules 9 and 10.** Every format stays at revision 1. `v0.13.0` was tagged after slice 11 and
before any switch, so B5, the first change of a layout after that tag, bumps the workspace to
0.14.0 and tests that a 0.13.0 blob and a 0.13.0 snapshot are refused with
`EngineVersionMismatch`. B6 and B7 change their layouts in place and re-bless, with no further
bump: unreleased artefacts have no previous layout to refuse. (Corrected on 2026-12-24 with
[#1212](https://github.com/jscott3201/open-control-engine/issues/1212). The note was written when
the workspace was at an untagged 0.13.0, and said that no switch needed a bump.)

### Steps

| Step | What | Done when | Depends on |
| --- | --- | --- | --- |
| B1 | **The continuous-loop refusal.** The graph of §8, `BuildError::ContinuousLoop`, the receipt code `continuous-loop` and the same check in the blob decoder. The test models of every crate are searched for integrator feedback loops, and each is rewritten or retired. **Breaking (API)** fragment with migration steps | BUILD and the decoder refuse an integrator fed back through continuous blocks, naming the cycle and its state edge; the same loop through a `ZeroOrderHold` or a `UnitDelay` loads; a hostile-input test shows the check is linear in connectors plus edges; the PR lists every test model it changed; every golden is byte-identical | none |
| B2 | **`expm1` and `log1p`** exported from `math.rs` with their lint and parity entries and their strict-bit observations (D3). The sub-issue says the strict-bit tests may change (rule 3) | The two functions are exported and observed; the PR's four native cells are green on the new observations; every golden is byte-identical | none |
| B3 | **The advance and commit passes.** `Block` gains the two methods with empty defaults; the evaluator runs the advance first with the driver's step, skips it at the first frame and when `h == 0.0`, and runs the commit last; the fault receipt's pass gains two values | A test block shows the order advance, emit, update, commit; the two skips; and that a refused frame commits nothing. Every golden, blob and snapshot is byte-identical | #1164 |
| B4 | **The decay and slew kernels.** `g`, the decay step with the saturation rule and the overflow fallback of §1, and the slew step with its one switch (§2). No class calls them yet, so the PR says how it satisfies the dead-code lint | Each kernel agrees with a fine-step reference over a fuzz; one step equals the same step in parts to a stated bound; saturation returns the target bit for bit; the fallback is finite at `x = −1e308`, `v = 1e308`, and a steady state `x = v` is held bit for bit; a zero step returns a state equal by value (§1); a NaN operand gives NaN through every branch; an infinite target slews at the finite rate. Every golden is byte-identical | B2 |
| B5 | **The linear classes switch:** `IntegratorWithReset`, `MovingAverage`, `TimerAccumulating`. Their advance, held words and layouts (§7), the canonical store, `MovingAverage`'s edge (§6), the falling-frame rule for `passed`, the generator's independent forms, the flipped #1153 tests of these classes, and the execution profile, CDL coverage, verification evidence and divergence register for what moved (`FT-EXTRA`, and `INPUT-HOLD` for these classes) | The three per-class goldens equal the generator's forms; the G36 goldens that move are re-blessed and listed in the PR, and every other golden is byte-identical; the `AHU-0004` tests pass with no expectation edited (§10); `open_modelica_integrator_ramp` equals its committed table at every frame, with the documented lag gone; the rules of §1 are tested for each class (first frame, a zero step leaving every word bit-identical, a reset, a NaN and an infinite held value, where Checked refuses, a snapshot taken mid-interval) | B1, B3 |
| B6 | **The decay classes switch:** `Derivative`, `LimitSlewRate`, `Ramp`, on the kernels of B4. Their held words and layouts, the canonical store, the NaN rule of D7 with today's drop removed, the generator's forms, the strict-bit entries of D4 for these classes, the flipped #1153 tests, the `Expression` identifiers that lose their last site (D5, **Breaking (API)**), and the same published pages | The four native cells are green on the new strict-bit entries before the re-blessed goldens are accepted; the three per-class goldens equal the generator's forms and the moved G36 goldens are listed; in Reference execution one NaN sample into `LimitSlewRate` gives a NaN output from the next frame to the end of the run, and into an active `Ramp` until `active` next rises; in Checked execution that frame is refused and the state is bit-identical; a stored NaN has the canonical bits; the rules of §1 are tested for each class | B3, B4 |
| B7 | **The PID step. Blocked by #1207.** `PID` and `PIDWithReset` move to the exact held-input step: the held error word, the kernel transcribed from #1207's note, its reference fixtures, the strict-bit entries of D4, the `Expression` removals of D5, the generator's forms, and the published passages of the PID note and the profile. `g36_freeze_protection_heating_coil_continuous_time.rs` is tightened from an Euler bound to rounding, and the `frame_rate_dependence` labels go where the dependence is gone | The kernel passes every test #1207 requires, as a transcription; the four native cells are green before the re-blessed goldens are accepted; the two per-class goldens and the G36 goldens that hold a PID are re-blessed and listed; `INPUT-HOLD` is closed in the divergence register for all eight classes | #1207, B2, B3 |
| B8 | **OpenModelica pilots, the six classes** of B5 and B6 (§10): new models, their references recorded through the existing workflow at the release #1187 pins, the solver-tolerance sweep, and the conformance tests. The `SampleTrigger` run is recorded as a reference only; the test that compares the engine with it belongs to slice 13 | Each pilot's sweep is committed with its bound, the difference shrinks with the solver tolerance, and the conformance tests pass; the proof row is the one `proof-row.sh` names for the paths | #1187, B5, B6 |
| B9 | **OpenModelica pilots, the PID** (§10): the PID note's runs at three frame periods, the zero-error leave, and a PID with a derivative term through four switches | As B8, with the expected values taken from #1207's reference | #1187, B7 |
| B10 | **The Library**, in `open-control-library`, before its engine pin moves: the start-up wait of `HW-0011`, `VFD-0004` and `VAV-0005`, the expectations of those three and `SYS-0006` that hold the old convention's times or readings (§10), and the evidence of every routine that holds a continuous class. (Corrected on 2026-12-24; the row said that the vectors pass with no expectation edited) | Every Library vector passes on the engine at B7's head; each corrected expectation is worked out from the continuous signal, not copied from the engine; the re-blessed evidence is listed. 0.14.0 is not tagged before this | B5, B6, B7 |

**The interim between B5 and B7.** B5 and B6 do not wait for #1207. While they are in and B7
is not, the converted classes hold their inputs and the PID family keeps today's step, with the
driver's step from slice 11: a sequence that holds both runs under two conventions. That state
is consistent and tested, but it is a development state. This note's requirement is that 0.14.0
is not tagged in it, from B5 until B7 is in, because the ruling is one input-hold change with the
exact PID step in it.
The price of not waiting is that a G36 fixture holding both a PID and another continuous class
is re-blessed twice; the PID's own goldens move once, in B7. (B7 is in since 2026-12-25,
[#1214](https://github.com/jscott3201/open-control-engine/issues/1214), and the interim is over.)

**Not split further.** A class cannot be half converted: its advance, its held word, its
layout and its golden move together. B5 and B6 could be cut per class at the price of
re-blessing shared fixtures once more for each cut.

## 12. Not verified

**Measured, by script.** The rows of §10's table, and the script figures quoted where they are
used: the saturation example and its 6 % in §2, the left-rectangle check in §3, the overflow
fallback and its steady-state count in §1, and the switch counts in §5. Nothing else. A script
is binary64 Python on this note's formulas; it is not the engine, not `libm`, and not
OpenModelica.

**Argued, not measured.**

- The four-switch bound (§5). The round-1 review re-derived it, and the event-driven solutions
  of the review rounds, which have no bound built in, never exceeded four; neither is a proof
  check by a tool.
- The recovery from a repeated refusal (§1): the zero-step frame, the reset, the restore.
- Where Checked execution refuses (§1), including that a non-finite output is refused at emit.
  Read from `oce-graph/src/tick.rs`; not run.
- The shared contract of §1 and the trait split. No code exists for either note.
- That no block integrates across a re-anchored gap (§7). It follows from the audit's contract
  for the call; slice 10 has not stated how the step is formed.
- That cvode steps through the kinks of `smooth(noEvent(…))` without locating them (§10). The
  sources were read; no run was made.

**Not verified at all.**

- No engine code was run and no OpenModelica run was made.
- **The PID step as computed.** It is not in this note (§5). The forms earlier versions carried
  agreed with independent high-precision solutions away from two failure classes and were wrong
  inside them; they are #1207's starting material and nothing more.
- The decay and slew kernels exist only as Python. Their operation order, probe sites and
  `libm` bits are the build's, and so is their agreement across the four native cells.
- The exposure and corpus counts are the audit's.
- Statements about what the code does today come from reading it at `8e795e34`; none was run.
  The branch has since merged later `development` heads; the cited lines were not re-read at
  each.
- That a sample into a continuous block integrates nothing on OpenModelica: no run was made for
  this note.
  (Run since with `IntegratorWithReset`, 2026-12-25, #1215: the integral stays 0. The
  comparison with the engine belongs to #1166.)
- The bound of the tolerance sweep, and whether cvode converges toward the engine on each pilot.
  (Measured since for the six classes of B8 and for the PID, B9, 2026-12-25: §10.)
- The search of programmatic test models for integrator loops (§8).
- The NaN behaviour of D7 was not scripted. The OpenModelica NaN runs quoted in §9 are the
  round-3 review's, not this note's.
- The event-iteration note was read as merged to `development` (`a529da5b`).
- Which continuous classes canonicalise a NaN before storing it (§1) was read at the cited
  lines, after the round-4 review's survey; it was not run.
- Whether the initial flag and the unset sentinel agree across `resume`: reported by the review
  from reading, not checked here (§7).
- The mixed interim of §11 (converted classes beside an unconverted PID) is argued to be
  consistent; no fixture was examined for it.
