# Event iteration at an instant, and what the host sees of a pulse

**Design note for [#1161](https://github.com/jscott3201/open-control-engine/issues/1161), slice 8
of the 0.13.0 core correctness pass.** It designs rows `EVT-ITERATE`, `ITERATION-BOUND` and
`PULSE-FRAME` of the [CDL semantics audit](cdl-semantics-audit.md); the build is slice 13
([#1166](https://github.com/jscott3201/open-control-engine/issues/1166)). Read at `development`
`8e795e34`. This note changes no code, golden or published claim; the
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until
slice 13 lands.

Settled by the owner on 2026-12-17 and not argued here:

| Ruling | Consequence in this note |
| --- | --- |
| HostTick v1 is replaced in place at the 0.13.0 bump. No second profile, no compatibility mode. Formats stay at revision 1 and the engine version separates layouts (AGENTS.md rules 9 and 10). | One evaluator. A snapshot or blob of 0.12 or earlier is refused with `EngineVersionMismatch`. |
| `Pre` is one event iteration, not one frame. | §2. |
| A pulse output reads true at frame `k` if it fired at any instant since the previous frame. Blocks inside the sequence see the exact instant. | §5 and §6. |
| A budget exceeded is a typed refusal, never a silent truncation. | §3. |
| Slice 12 (block-wise hold, [#1160](https://github.com/jscott3201/open-control-engine/issues/1160) is its note) lands before slice 13. Slice 13 waits for [open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260) and does not re-bless the 63 affected documents. | §10 and §11. |
| Internal time events between frames are slice 10's note and slice 14's build ([#1167](https://github.com/jscott3201/open-control-engine/issues/1167)). | §8 says what this note fixes for them. |
| Time stays `f64` seconds. | Nothing here compares times. |

Seven questions are left for the owner, each with a recommendation (§12).

## 1. What was read

| Read | What |
| --- | --- |
| Public specification | OBC CDL §7.2 and §7.16 as published at obc.lbl.gov on 2026-12-17. §7.16 says computation and communication at an event instant take no time, variables keep their values until explicitly changed, and the graph from inputs to the outputs that directly depend on them is acyclic. §7.6 makes the CDL library the definition of each elementary block. The public text does not mention `pre` or event iteration: those come from the block sources. Quotations are paraphrased. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026. Nothing here is a claim about the Standard. |
| Block sources | The vendored Buildings sources (pin `a131864`) of `Pre`, `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change`, `Latch`, `Toggle`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `UnitDelay`, `Sampler`, `ZeroOrderHold`, `Timer`, `TimerAccumulating`, `TrueDelay`, `Hysteresis`, `SampleTrigger` and `IntegratorWithReset`: the equation sections. |
| Engine code | `oce-graph`: `tick.rs`, `events.rs`, `topo.rs`, `frame.rs`, `frame/candidate.rs`, `RunState` in `lib.rs`, the blob header constants. `oce-blocks`: the `Block` trait, `settled.rs`, `Pre`, `Edge` and `SampleTrigger` in `logical.rs`, `logical_latch.rs`, the heads of `OnCounter`, `UnitDelay`, `ZeroOrderHold` and `Timer`. `oce-api`: `get_output`, `watch`, `CompletedFrame`, the snapshot codec's fields, the replay record's accessors, the compatibility descriptor. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/`, by a throwaway script (§7). |

Not done: any run of the engine or of OpenModelica. Every statement about what a Modelica tool does
rests on the block sources, on the committed OpenModelica tables this repository already holds, or
is marked as owed to a pilot (§10).

## 2. The iteration at one instant

### What the engine does today

`eval_frame` evaluates the frozen schedule once: an emit pass in schedule order, then one update
of every stateful block (`crates/oce-graph/src/tick.rs:489-572`). `Pre` emits its stored word and
stores its input in that update (`crates/oce-blocks/src/logical.rs:422-433`), so it delays by a
frame. The settled-value rule approximates two iterations for stateless Boolean cones only: BUILD
classifies each event input's cone (`crates/oce-graph/src/events.rs:161-393`), the emit pass
evaluates marked logic blocks twice more into shadow arrays (`tick.rs:386-423`), and a consumer
reads the appended `w` and `s` values and fires on `(v and not w(k-1)) or (not v and s)`
(`crates/oce-blocks/src/settled.rs:102-114`). A cone with a `Pre`, a pulse of a pulse, or a block
whose data input a pulse reaches keeps the rising edge (`events.rs:315-339`).

### Terms

| Term | Meaning |
| --- | --- |
| Instant | One model time at which the sequence is evaluated: a frame time, and from slice 14 an internal event time. |
| Pass | One evaluation of the schedule at the instant, followed by one update of event memory. Time does not advance between passes. |
| Event memory | The state words that hold a `pre(...)` value or a variable a `when` assigns: `Pre`'s input, an edge detector's previous input, a latch's output, a counter's count, a consumer's previous trigger. It changes between passes. |
| Interval state | State that describes what happened over the time since the previous instant: an integral, a filter state, an averaging window, an accumulated time. It never changes between passes. |
| Held value | A connector's value after the instant, which holds until the next instant. It is what the audit calls the settled value, with one refinement for samples (below). |

### The phases of an instant

| Phase | Runs | What happens |
| --- | --- | --- |
| A. Advance | once | Each block with interval state advances it over `(t_prev, t]` from the inputs it stored at the previous instant. This is slice 12's content; this note fixes only that it runs once, before any pass. A zero-length step changes nothing. |
| B. Initial | first frame only | One initialisation pass with `Ctx::is_initial` set and every sample false, then event passes with samples still false until settled. |
| C. Event | until settled | Passes with the time events of this instant active. |
| D. Release | only when a sample was true in C; until settled | Passes in which every sample source and every edge detector emits false and no `when` fires; event memory follows its inputs. |
| E. Commit | once | Each block with interval state stores the held values of its inputs for the next advance; sample indices and once-only warning latches are written; the previous time is set; the report of §5 is taken. |

A **pass** is:

1. *Emit.* Every scheduled firing in the frozen order. A stateless block computes from its inputs.
   A stateful block emits from its state and the inputs it feeds through, reading event memory as
   the previous pass left it.
2. *Update.* Every block with event memory, in the same order, writes its event memory from this
   pass's values. A `when` in the block's source fires in the pass where its condition is true
   and its stored previous value is false, and its body reads this pass's inputs.

The instant is **settled** when an update leaves every event-memory word bit-for-bit as it found
it. The driver makes that comparison itself, over the word ranges each class declares as event
memory, so no block decides convergence and no tolerance is involved. Integer and Boolean words
compare as integers, Real words by their bit pattern.

Why that is a fixed point: the values `V(p)` a pass emits are a function of the host inputs, the
time, the interval state and the event memory `M(p-1)`, and `M(p) = G(M(p-1), V(p))`. The first
three do not change inside an instant. So `M(p) = M(p-1)` gives `V(p+1) = V(p)` and
`M(p+1) = M(p)`: one more pass would reproduce every bit. This is the condition `Pre.mo` states,
iteration until `u = pre(u)`, applied to every `pre` at once.

### The result does not depend on the order inside a pass

**Emit.** Within one emit pass, event memory and interval state are read-only, and a block's
emission reads only the inputs that feed through to an output. The graph of those reads is acyclic:
load refuses any cycle (`crates/oce-graph/src/topo.rs:151-195`, and the connector-level sort above
it). An acyclic system of assignments has one solution, so every order that respects the graph
writes the same `V(p)`. A stateful block gathers its cut inputs too, but its emission does not read
them (`topo.rs:216-227`), so a stale value there cannot reach an output.

**Update.** Each block writes only its own region and reads only `V(p)`, which is complete, and
its own region. No update reads what another update wrote. So `M(p)` is the same in any order.

Together a pass is a function `M(p-1) -> (V(p), M(p))`. All `pre` values advance together, which is
Modelica's rule. The engine still runs one frozen order, the schedule's, on every target.

**Across architectures.** A pass calls the same block functions as today's single pass, on the
same inputs, so each iterate has the bits today's cross-architecture evidence covers. The pass
count depends on values only through bitwise equality of words. One caveat is inherited, not new:
where a platform's arithmetic produces a NaN with a different payload, a Real event-memory word
(a `TriggeredSampler` output) holds different bits on the two platforms today already. The
comparison is of a word with its own previous value on the same platform, so the count does not
differ unless a block's branch reads a payload. Checked execution refuses non-finite values
before that matters. The determinism matrix runs the synthetic models of §10 in all four cells and
compares pass counts as well as outputs.

### Equivalence with the settled-value rule where that rule applies today

For an event input whose cone is stateless logic over levels, primitive pulses and samples:

| Settled-value rule | Iteration |
| --- | --- |
| `w(k-1)`: pulses and samples false, previous levels | The consumer's stored previous trigger, written by the last release pass (or the last event pass) of the previous instant |
| `v(k)`: the frame value | Pass 1: edge detectors compare the new input with their memory and are true; samples are true |
| `s(k)`: pulses false, samples true | Pass 2: every edge detector's memory now equals its input, so it is false; samples are still true |
| `w(k)` | The release pass |
| Fires on `(v and not w(k-1)) or (not v and s)`, the body reading that step's values | Fires in pass 1 on a rise from memory, in pass 2 on a rise from pass 1, the body reading that pass's inputs |

The two agree, firing for firing. So the thirteen pilot runs of
`crates/oce-conformance/tests/open_modelica_pulse_events.rs` and the tables under
`crates/oce-conformance/tests/fixtures/open_modelica/` stay the oracle for slice 13 without a new
OpenModelica run, and a difference on them is a defect in the build. What changes is everything
the rule sent to the rising edge: cones with a `Pre`, pulses of pulses, and consumers whose data
input a pulse reaches.

### Samples and the release phase

`SampleTrigger.mo` is `y = sample(t0, period)`. The committed pilots fix three facts: a sample is
true through every iteration of its instant; `Not` of a sample never fires a `when`; and a
consumer's previous trigger for the next instant has the sample false
([Pulses on an event input](../execution-profile.md#pulses-on-an-event-input)). So a sample falls
after its instant without an event.

The release phase models that. Once phase C has settled with the sample true, sample sources emit
false and the passes continue with two differences: an edge detector emits false, and no `when`
fires. Event memory follows its inputs, so a `Pre` behind a sample falls one release pass later and
a consumer's previous trigger ends false.

**Refinement of the audit.** The audit's reference holds each block's inputs "at their settled
values, the values after event iteration at the instant". For a sample that would be true, and a
continuous block behind `BooleanToReal(SampleTrigger)` would integrate a signal that lasts no time.
The audit's own pulse report lists samples among the pulses it covers. This note therefore defines
the **held value** as the value after release, and uses it wherever the audit says settled: for
the next advance (slice 12), for the level the host is told (§5) and for the next instant's
previous values. For every connector no sample reaches, the two are the same value.

What release does behind an edge detector or a `Pre` of a sample is this note's proposal, not
pilot evidence (§12, question 6). `DVG-000006` gives one check that it passes: `OnCounter` behind
`Pre(SampleTrigger(1 s))` counts once per instant in OpenModelica, and here the `Pre` output is
false in pass 1, true in pass 2 (a rise, one count), and false again after release.

### The first frame

The settled-value rule's initial frame takes each event input through `i -> w -> s`: the cone at
initialisation, then with pulses and samples false, then with samples true, firing at most once
(owner decision 3 as revised, after two OpenModelica probes). In the terms of this note that is an
initialisation pass, then the initial event iterated to rest with samples inactive, then the time
events of the start instant. Phase B is the first two and phase C the third. Each class's initial
equations stay where they are today, behind `Ctx::is_initial`, which is true in the initialisation
pass only.

## 3. The bound and the refusal

### Value

A pass can change what a later pass emits only through a **stage**: a block whose output can
change again after its inputs stopped changing. The stages are the edge detectors (their pulse
falls one pass after it rose) and the event delays (`Pre`; `ZeroOrderHold`, whose source is
`y = pre(ySample)`). Every other class is assumed to emit, from pass 2 on, what it emitted in pass
1 when its inputs are unchanged; §4 lists that as a per-class registry fact the build must test,
with `Integers.Stage` already proven by its own design note.

Under that assumption, a document in which no stage lies on a cycle settles in at most `R + 2`
passes per phase, where `R` is the largest number of stages on any path: one pass to evaluate, one
per stage for its change to arrive, one to see that nothing changed. `R` is computed at BUILD over
all connections, feedthrough or not, and re-derived by the blob decoder from the same wiring, as
the event plan is today. No blob byte carries it.

A cycle through a stage is an **event loop**. A `Pre` loop is the common case. No count can be
derived for one. The bound is then

```text
B = R + 2,   with each event loop counted as  L * (stages in the loop)
```

in the longest path, where `L` is the number of times the loop may be traversed: a load option
with an engine default of 8, recorded in the state manifest as the event budget of audit §4 is.
The four event loops of the G36 corpus settle in two traversals by a hand trace of their wiring
(§7).

**Recommendation (question 1):** this derived bound. A document without an event loop can then
never be refused, and its worst-case work per frame is known at load. The alternative is one flat
number for every document (OpenModelica's is 20 by this author's memory of its `-mei` flag, not
checked): simpler, but it either refuses a deep loop-free document on its worst frame or is so
large that it bounds nothing useful.

### The refusal

A phase that has not settled after `B` passes refuses the frame with a typed error. Names are
illustrative:

```text
EventIterationUnsettled { time, phase, passes, bound, block }
```

`block` is the lowest block, in declaration order, whose event memory the last update changed;
the facade maps it to the instance path. In `oce-graph` it is a new `FrameRefusal` variant, the
first one found during evaluation and not before it (`crates/oce-graph/src/frame.rs:14-15`
says every refusal today precedes any mutation); the facade gets an `OcError` of the same content.

**The frame did not happen.** After the refusal the run state, the previous time, the accepted
sequence, the retained diagnostics, the last report and the replay record are what they were
before the call. No warning of the refused frame is delivered. Repeating the frame refuses again;
a frame with other inputs may settle. The host holds its outputs or takes its fail-safe, as for
any refusal ([host responsibilities](../host-responsibilities.md)).

How that is kept:

| Execution | Mechanism |
| --- | --- |
| Checked | The existing candidate. The attempt runs on a copy and a refusal discards it, as a numeric fault does (`crates/oce-graph/src/frame/candidate.rs:364-374`). |
| Reference, document with an event loop | A rollback image of the connector values and state words, reserved at build or decode. Today the reference driver evaluates in place (`frame.rs:447-471`) and reserves nothing. |
| Reference, document without an event loop | No image. The bound cannot be reached. The driver still counts; reaching it is an engine defect, reported with the same typed error and with the driver left tainted, as an unwind leaves it today (`frame.rs:430-433`). |

**Recommendation (question 3):** reserve the image only where the refusal is reachable. Reserving
it for every document doubles the state memory of every firmware image to make an unreachable
case atomic.

### A loop that cannot settle

A `Pre -> Not -> Pre` loop loads and refuses every frame, as ruled. The load report lists every
event loop with its members, its stage count and its share of `B`.

Whether a loop settles depends on the values that enter it, so it cannot be decided at load in
general. It can be for a loop of event delays and stateless Boolean logic with few Boolean entries:
enumerate the entries and the delay bits and look for a fixed point. **Recommendation (question
2):** do that in the validator for loops of at most 16 such bits, and report the outcome as a
finding on the load report (`event-loop-never-settles` when no valuation has a fixed point,
`event-loop-may-not-settle` when some has none), without refusing the load. Reasons:

- The ruling says the model loads. One refusal path, at the frame, stays the contract.
- A load refusal has to be agreed by the blob decoder, which would then run the enumeration on
  the target. A finding lives in the validator and costs the target nothing.
- The author still learns at `oce check`, before any frame.

The other choice is to refuse at load when no valuation settles. It is earlier and louder, and it
makes the analysis part of load acceptance on every target.

## 4. Which state changes when

Read from the vendored sources and the engine's doc comments. The split of today's single
`update_state` (`crates/oce-blocks/src/lib.rs:671`) into advance, per-pass update and commit is a
trait change; slice 12 introduces the first and last if its note chooses to, and slice 13 the
middle one either way.

| Family | Classes | Every pass (event memory) | Once per instant |
| --- | --- | --- | --- |
| Stateless | Every algebraic class | Re-evaluated; no state | Nothing |
| Event delay | `Logical.Pre` | The stored input. Emits it, then stores this pass's input | Nothing |
| Edge detectors | `Logical.Edge`, `Logical.FallingEdge`, `Logical.Change`, `Integers.Change` | The previous input. Emit false in release | Nothing |
| Sample source | `Logical.Sources.SampleTrigger` | None. True in every pass of phase C at one of its instants, false in B and D | The reached index and the flag word, at commit |
| `when` consumers | `Logical.Latch`, `Logical.Toggle`, `Integers.OnCounter`, `Discrete.TriggeredSampler`, `Discrete.TriggeredMax`, `Discrete.TriggeredMovingMean` | The previous value of each condition, and the variable the `when` assigns (output, count, sample, maximum, the mean's buffer), in the pass that fires | Nothing |
| Continuous with a reset | `Reals.IntegratorWithReset`, `Reals.PIDWithReset` | The previous trigger. The reinitialisation, in the pass where the trigger rises, from that pass's `y_reset_in` or terms | The integral, the filter state: advance. The held inputs: commit |
| Continuous | `Reals.PID`, `Reals.Derivative`, `Reals.LimitSlewRate`, `Reals.Ramp`, `Reals.MovingAverage` | Nothing | All state: advance and commit. Never integrated twice at one instant |
| Timers and holds | `Logical.Timer`, `Logical.TrueDelay`, `Logical.TrueFalseHold`, `Logical.TrueHoldWithReset`, `Logical.Proof`, `Logical.VariablePulse` | The previous input, the entry or expiry time a `when u` assigns, the `passed` or output latch | Nothing accumulates: elapsed time is `time` less a stored instant |
| Accumulating timer | `Logical.TimerAccumulating` | The previous `u` and `reset`, `passed`, and the accumulated total a `when` assigns | The time accumulated over the interval while `u` held: advance |
| Sampled | `Discrete.UnitDelay`, `Discrete.Sampler`, `Discrete.FirstOrderHold` | Their `when sample` fires in pass 1 of a sample instant and reads pass 1's input. The output does not change in later passes | The sample index: commit |
| Sampled with a delay | `Discrete.ZeroOrderHold` | Samples in pass 1; `y = pre(ySample)` shows the sample one pass later | The sample index: commit |
| Hysteresis | `Reals.Hysteresis`, and `Greater`, `Less`, `GreaterThreshold`, `LessThreshold` with `h > 0` | The previous output | Nothing |
| Stage | `Integers.Stage` | Keeps storing its own settled state in one update ([design note](stage-settled-state.md)); a second pass changes nothing by that note's lemma | Nothing |
| Time sources | `Sources.Pulse`, `Sources.TimeTable`, `CalendarTime`, `SunRiseSet` | None: functions of time | Whatever they latch today: commit |

Three consequences a reader may not expect, all Modelica's:

- A sampled block reads its input in pass 1. Behind a `Pre` it samples the value from before the
  instant.
- A converted pulse into a continuous block adds nothing: the held value is false.
- A `Timer` or `TrueDelay` fed a pulse starts and stops inside the instant and reports no time.

The registry carries two facts per class that the driver uses: its signal kind (today's
`EventSignal`, `crates/oce-blocks/src/settled.rs:32-49`, with `ZeroOrderHold` joining `Pre` as a
delay), and whether it is a stage. A registry-wide property test owes the proof for every
non-stage class: with inputs unchanged, pass 2 emits what pass 1 emitted and pass 3 leaves event
memory unchanged. A class that fails it is a stage, or is fixed.

Warnings: a block evaluated in several passes may meet its warning condition in any of them, as
a Modelica `assert` would. The frame delivers at most one warning per block and code, from the
first pass that raises it, so the reservation of one record per warning-capable block
(`candidate.rs:176-197`) still holds. Checked execution refuses on a non-finite value in any pass.

## 5. The pulse report

For a connector `c`, let `h(k)` be its held value after frame `k`. During the frame call the
driver keeps, for each connector that has a slot, a **transient**: the latest value `c` took in a
pass of some instant in `(t(k-1), t(k)]` that it first took in that instant and no longer had when
that instant ended.

```text
report(k) = h(k)         if h(k) differs from h(k-1)      (levels win)
          = transient    if there is one and it differs from h(k)
          = h(k)         otherwise
```

Comparisons are bitwise. A value that held from one instant to the next is a level, not a
transient, even if it is gone by the frame; the host samples levels at frames (`PULSE-FRAME`).

| Signal at frame `k` | `h(k-1)` | Passes | `h(k)` | Report |
| --- | --- | --- | --- | --- |
| `Change(x)`, `x` changes | false | true, false | false | true |
| `Not(Change(x))` | true | false, true | true | false |
| `BooleanToReal(Change(x))` | 0.0 | 1.0, 0.0 | 0.0 | 1.0 |
| `Pre(x)`, `x` rises | false | false, true | true | true (level) |
| `SampleTrigger` at its instant | false | true, true; release false | false | true |
| A count `1`, then `2`, then `3` in one instant | 1 | 2, 3 | 3 | 3 (level) |
| `And(x, Not(Pre(x)))`, `x` rises | false | true, false | false | true |

**The same rule for Boolean, Integer and Real.** Nothing in it is specific to a type, and a
conversion of a pulse has to report as the pulse does. The last row shows the cost: an output can
report a value that existed only between two passes because one input arrived a pass before
another. That value is what a `when` downstream would have seen. It is reported only when the
level did not move.

**Which connectors need a slot.** One that can take a value and leave it within an instant. That
needs a pulse, a sample or a delay upstream, through any chain of blocks: the set the event plan
already computes as tainted (`events.rs:410-466`), with `ZeroOrderHold` added to the delays. Every
output connector of a tainted block gets a slot, because `get_output` and `watch` can read any
output connector (`crates/oce-api/src/observations.rs:175-182`,
`crates/oce-api/src/watch.rs:125-146`), not only boundary outputs.

**Cost.**

| Where | Per slot |
| --- | --- |
| State, carried by a snapshot | One word (the last report) and one flag bit: `slots + ceil(slots / 64)` words |
| Run workspace, not state | Two more words and two bits: the value entered in this instant, the transient so far |
| Per pass | One compare and at most two stores |

On the G36 corpus 150 of 1238 output connectors need a slot, in 8 of 47 documents; the largest,
`multizone_vav_relief_fan_group`, needs 57, which is 58 state words (§7).

**First frame (question 5).** There is no `h(-1)`. Recommendation: the initialisation pass plays
its part. Then a `Pre` whose input is true from the start reports true at frame 0, not its
`pre_u_start`; a sample instant at the start reports true; a negated initialisation pulse reports
its new level. The initialisation pulse of a `Change` whose input starts different from
`pre_u_start` is no longer shown to the host at frame 0, where today it is. No `when` reacts to
that pulse today or in Modelica
([Events on a Boolean input](../execution-profile.md#events-on-a-boolean-input)).

## 6. What the host surfaces carry

Today `get_output`, `watch` and the receipt's outputs all read the connector arena
(`observations.rs:181`, `watch.rs:142`, `crates/oce-api/src/frame.rs:288`), a snapshot carries
that arena and the state words (`crates/oce-api/src/state_codec.rs:120-134`), and the replay
record carries the receipt's outputs (`crates/oce-api/src/replay.rs:338`).

| Surface | Carries | Notes |
| --- | --- | --- |
| Connector arena (`RunState.values`) | Held values | What the next advance and the next instant read |
| `CompletedFrame::outputs`, `SlotFrame` | The report | One value per boundary output, as ruled |
| `CompletedFrame`, new accessor | The boundary outputs whose report is a transient, each with its held value | Question 4 |
| `get_output`, `watch` | The report of the last accepted frame | Latest-state inspection, as today; load, restore and resume can replace it |
| Blob `Executable` outputs | The report, by slot | Same driver |
| State snapshot | Held values, state words, and the last report where it is a transient | Event memory is always at rest in a snapshot |
| Replay record | The report, and the transient list with held values | It captures the receipt; exact replay compares both |

**Recommendation (question 4):** carry both on the receipt and in the replay record. A host that
latches a level into a BACnet present value needs to tell a one-frame report from a level, and
without the list that is lost at the boundary. The alternative is the report alone, which keeps
the receipt's shape and leaves such a host to infer pulses from the model.

**Restore never re-fires.** A pulse is not state. A snapshot is taken between frames, when every
edge detector's memory equals its input and no transient is pending; it carries the last report so
that `get_output` answers after a restore as it did before the capture. The first frame after the
restore starts from memory at rest: with unchanged inputs pass 1 changes nothing, the frame takes
one pass, and its report is the held value. The same holds for a repeated timestamp
(`REPEAT-TIME`): a sample instant already reached does not fire again, because its index is state.

**Layout.** The snapshot gains the report section and the loop option `L` in its manifest; the
event words of `Latch`, `Toggle` and the other consumers keep their place and change meaning from
`w` to the previous value at rest. Format and ABI revisions stay 1. The engine version, 0.13.0 by
then, is what refuses a 0.12 snapshot or blob (`EngineVersionMismatch`), and the slice that first
moves a byte in 0.13.0 owns the test of that refusal (rule 10). The blob gains no byte for
iteration.

**The profile's name (question 7).** The blob header's `EXECUTION_PROFILE` is `1`
(`crates/oce-graph/src/blob/mod.rs:180`), the compatibility descriptor's label is `HostTick-v1`
(`crates/oce-api/src/compatibility.rs:129`), and 22 goldens carry
`execution_profile: "HostTick v1"`. Recommendation: keep all three. The profile is replaced in
place, nothing becomes a second revision before 1.0 (rule 9), and the engine version is the
identity. The published pages then describe HostTick v1 as it is from 0.13.0. The alternative, a
new name, touches the descriptor bytes, the goldens and about 85 files under `crates/` and `tools/`
for no change in meaning.

## 7. Cost on the G36 corpus

**From a script, not an engine run.** A throwaway script, not committed, read the 47 fixture
documents, joined connections into nets, took each elementary block's class from its type IRI and
followed every connection through every block. It over-approximates: it treats every input as
reaching every output, counts the four comparators as having hysteresis whatever `h` is, and
ignores conditional removal. Pass counts for the event loops are hand traces of the wiring.

| Documents | Count | Passes per frame |
| --- | --- | --- |
| No event memory at all | 25 | Always 1 |
| Event memory, but no pulse, sample or delay | 14 | 1 on a quiet frame; 2 on a frame where a stored value changes (the second confirms) |
| A pulse, a sample or a delay | 8 | Below |

| Document | Blocks | Iterating set | Stages on the longest path | Event loops | Worst frame |
| --- | --- | --- | --- | --- | --- |
| `multizone_vav_freeze_protection` | 61 | 43 | 1 (two edge detectors, never in series) | 0 | 3 passes |
| `multizone_vav_supply_fan` | 67 | 27 | 0, one `SampleTrigger` | 0 | 2 event and 2 release passes at a sample instant |
| `multizone_vav_supply_temperature` | 63 | 28 | 0, one `SampleTrigger` | 0 | the same |
| `trim_and_respond_have_hol_false` | 45 | 23 | 0, one `SampleTrigger` | 0 | the same |
| `generic_time_suppression` | 24 | 17 | 2 (`Pre`, `Edge`) | 1 | 4 passes, when the suppression ends (hand trace) |
| `cooling_only_controller` | 213 | 124 | 2 | 1, the same loop | 4 passes (hand trace) |
| `multizone_vav_relief_fan_group` | 226 | 159 | 1 | 2, each a `Timer`, `Not`, `Pre`, `And` ring | 4 passes, when a timer expires (hand trace) |
| `member_list_interface` | 2 | 1 | 1 (`Pre`) | 0 | 3 passes |

The **iterating set** is every block downstream of a block with event memory. Only those blocks
can emit a different value in a later pass, so pass 1 runs the whole schedule and later passes run
that set: 612 of the corpus's 1208 blocks. Four documents hold a `Pre` (five instances), three
hold an edge detector, three a `SampleTrigger`; none holds a `ZeroOrderHold`.

The four loops each traverse twice: the expiry travels round and clears its own cause, then the
cleared value travels round and changes nothing. With `L = 8` their bound is far above the four
passes traced.

Against today: a frame costs one schedule pass plus, where the event plan is active, two more
evaluations of each marked logic block on every frame (`tick.rs:397`). Under iteration the 39
documents without a pulse, sample or delay pay one pass on a quiet frame and at most a second,
over the iterating set, on a frame where an input crosses a stored value. The worst structural
case in the corpus is `generic_time_suppression` at about 3.1 schedule-equivalents on its worst
frame. No frame rate was measured; slice 13 owes a benchmark on the three largest documents before
and after.

## 8. How this composes with the other slices

**Per-output firing groups (#347, slice 1; open, not landed).** A pass walks the schedule's
firings, so a split block fires once per group in each pass and its event memory, if it has any,
is updated once per pass after every firing, as #347 keeps the update pass. The order argument of
§2 covers any order that respects the read graph, which is what the firing order is. #347's
adaptation of the shadow step to firings has nothing left to adapt once slice 13 retires the event
plan: if #347 lands first, slice 13 deletes the per-firing shadow step with the rest; if slice 13
lands first, #347 has no event plan to touch. Stages, loops and slots are properties of blocks and
connectors, which splitting does not change.

**What retires.** `EventPlan`, `ShadowSource`, `ConsumerCensus`, `needs_plan`, the shadow buffers
of `RunState` (`crates/oce-graph/src/lib.rs:195-206`), `Block::settled_event_inputs` and the
appended `w` and `s` inputs, and `settled.rs`'s `Settled` and `fire`. `EventSignal` stays as the
registry's signal kind, without `Logic`. These are public items of `oce-graph` and `oce-blocks`:
a **Breaking (API)** change with migration notes.

**Block-wise hold (slice 12).** Slice 12 lands first and stores, as each input's held value, the
single-pass value. Slice 13 changes what is stored to the held value of this note and moves the
store to the commit phase. Phase A is slice 12's advance, unchanged. Slice 12's note
([#1160](https://github.com/jscott3201/open-control-engine/issues/1160)) was not available to read
for this note; if it does not split advance from commit, slice 13 does.

**Internal time events (slices 10 and 14).** The iteration at one instant is the unit slice 14
calls at each internal instant. This note fixes for it:

- Phases A to D take the instant's time and inputs and return settled, or the refusal. Commit and
  the report happen once, at the frame.
- `B` bounds the passes of one phase of one instant. The event budget of audit §4 bounds the
  instants of one frame. The two multiply into the frame's worst-case work.
- The transients of §5 accumulate across the instants of one frame call, and a level that lasts
  from one instant to the next is not one.
- A refusal at any instant refuses the frame: nothing of the earlier instants is kept.
- Between instants every connector holds its held value, samples false.
- The order argument holds for any subset of the schedule in schedule order, provided the subset
  reads nothing it does not evaluate except held values. That is the condition slice 10's
  "the event's cone only" option has to meet.

**Continuous loops (slices 9 and 15).** A loop solve advances interval state, so it belongs to
phase A and runs once per instant. A reinitialisation inside a component happens in a pass, after
the advance, and changes the state the next advance starts from.

## 9. Published passages slice 13 rewrites

| File | Heading | Change |
| --- | --- | --- |
| `docs/execution-profile.md` | opening paragraphs | Lines 6-8 ("A future profile with different state-transition semantics would require a separate compatibility and snapshot contract") give way to: replaced in place at 0.13.0, the engine version is the identity |
| | One frame driver, two callers | "evaluates the frozen schedule once" becomes the phases of §2; the refusal list gains the one found during evaluation |
| | HostTick v1 | Steps 2 and 3; "no hidden same-time evaluation, event queue processing, rollback, or fixed-point search"; the list of classes that settle their own equations; the sentence that every refusal precedes mutation |
| | `CDL.Logical.Pre` | The whole table; the `Pre -> Not -> Pre` paragraph becomes the refusal |
| | Events on a Boolean input | The remedy paragraph: a `Pre` on the path into an event input no longer moves the event a frame later |
| | Pulses on an event input | Replaced by the iteration; the cone, three-value, fallback and frame-0 rows retire; the cost paragraph |
| | `Integers.Stage` | "the schedule is still evaluated once"; the table's column title |
| | Host observation | "There are no intermediate event-iteration rows"; the advice against repeating a timestamp |
| | Snapshots | Both paragraphs, including "A future same-time event-iteration profile must carry profile identity in the manifest and codec. It must not consume HostTick v1 snapshots as semantically equivalent state": identity is the engine version, and a 0.12 snapshot is refused by it |
| | Conformance boundary | `DVG-000003`, `006`, `007`, `009`, `012` move to resolved; the "Not compared" paragraph on pulses read for their duration; the closing paragraphs on `Pre` and the Tier-A references |
| `docs/cdl-coverage.md` | `CDL.Logical.Pre` uses HostTick v1 | Rewritten; the heading changes, so links to it move |
| | Atomic block firing refuses some CDL-legal feedback | The delay remedy's wording |
| | What the coverage is evidence *of* | The exclusion of `Pre` from OpenModelica differentials |
| `docs/host-responsibilities.md` | One call is one HostTick transition | Rewritten: one call is one frame, settled; the new refusal and what to do on it |
| | Persist engine state outside the engine | The `Pre` paragraph |
| `docs/complete-frame-contract.md` | Accepted transition and immutable outcome | "no hidden event iteration, convergence test or repeated evaluation to reach a fixed point" |
| | Prevalidation and refusal matrix; Host frame loop | The new refusal; "does not claim Modelica event iteration" |
| `docs/architecture.md` | The pipeline: build once, tick many | The sentence that the runtime does not iterate for `Pre` |
| `docs/state-compatibility.md` | Capture, parse and restore; Wire revision and integrity | "another HostTick transition, not event iteration"; the report section |
| `docs/replay-record.md` | Wire grammar; Bounds and deterministic first cause | The transient list in the wire order, if question 4 is answered yes |
| `docs/facade-contracts.md` | Other contract descriptors; Canonical bytes and comparison; Complete-frame execution | The execution-profile descriptor's summary line; the label row stays if question 7 keeps it |
| `docs/product-contract.md` | Requirements PC-006, PC-033, PC-034; Evidence context; Change record | "one emit pass followed by one stateful update", "evaluating once per accepted frame"; a new revision |
| `docs/verification-evidence.md` | opening; Tier-A references — 431 records behind a code-dependency firewall; Pulses on event inputs against OpenModelica; Coverage, stated as a fraction rather than a claim; What this adds up to | The 22 signals stop being profile checks (§10) |
| `docs/compiled-schedule-blob.md` | Versioning | Unchanged if question 7 keeps the label; checked either way |
| `README.md` | What runs here | "`CDL.Logical.Pre` delays by one host tick, not a Modelica event iteration" |
| `crates/oce-api/contracts/execution-profile.schema.json` | the descriptor | Its description text |

`docs/authority-claims.md` and `.json` are generated and follow. The design notes
[pulse-event-inputs](pulse-event-inputs.md) and [stage-settled-state](stage-settled-state.md) are
history and get a superseded line, not a rewrite.

## 10. Validation plan

**What OpenModelica can show.** Its result file holds values before and after an event, not each
iteration (to confirm in the first pilot). So held values are compared directly, and iterates
through blocks that record them: an `OnCounter` counts rises, a `TriggeredSampler` captures a
value in the pass it fires, a `Latch` remembers one. The existing pilots work this way.

| Evidence | Source | Slice 13 |
| --- | --- | --- |
| The thirteen pulse-event pilot runs and their tables | Committed | Must stay equal, with no re-bless (§2) |
| `DVG-000003`, `006`, `007`, `009`, `012` | Their OpenModelica tables are already committed with the register | The engine must now equal them; the entries resolve and keep the earlier engine tables |
| `DVG-000004`, `005`, `011`, `016` | Committed | Unchanged: they are `EVT-SNAP`, slice 14 |
| `DVG-000013`, `DVG-000010` | Committed | Unchanged: a convention, and Tier 3 |
| The two standalone `Pre` goldens | `tools/golden-gen/goldens/CDL/Logical/Pre/` | Regenerated by the independent generator, which gains its own iteration; checked against a new OpenModelica run of `Pre.mo` alone |
| `generic_time_suppression`, `cooling_only_controller`, `multizone_vav_relief_fan_group` (20 signals) | Tier-A goldens labelled HostTick v1 profile checks | Regenerated the same way. Each is checked against a new OpenModelica run of the pinned `Generic.TimeSuppression`, `CoolingOnly.Controller` and `ReliefFanGroup` with the fixture's inputs held at the frame instants. No such run exists today. After it, the 22 signals are source-semantics checks |
| `member_list_interface` | No golden | Loads and runs; nothing to re-bless |
| The other 43 G36 fixtures | Goldens | Expected to stay byte-identical, by the script of §7 and not by a run: none holds a `Pre`, and none lets a pulse or sample reach an input that reads it for its duration, a consumer's data input or another edge detector. One case to watch: `multizone_vav_supply_fan`, where a `SampleTrigger` reaches `PIDWithReset.u_s` through a `Latch` and a `FirstOrderHold` (the audit's conservative variant). The script does not see a sampled block that reads, in pass 1, a latch a later pass changes. Any difference is checked against an OpenModelica run before a golden moves |
| The 3 `AHU-0004` fixtures of this repository and 60 Library documents | Pulse-averaging counters | **Not re-blessed.** Replaced from the migrated Library after open-control-library#260 |

**Synthetic models the corpus lacks.** Each is a Modelica pilot over the pinned Buildings classes
with a committed OpenModelica table, a CXF document, and an engine test; each runs in the
determinism matrix.

| Model | Shows |
| --- | --- |
| Two `Pre` in one loop that settles (a set-reset pair built from two `Nor` and two `Pre`) | A loop longer than one stage; pass count equal on all four cells |
| `Pre -> Not -> Pre` | OpenModelica stops with its iteration error; the engine loads, lists the loop, and refuses every frame with state untouched (compared word for word before and after) |
| A loop that settles for one input value and not for the other | The refusal is per frame; the frame after a refusal with the other value is accepted and equals a run that never saw the refused frame |
| `Change(x)` to a boundary output, with `Not`, `BooleanToReal` and `BooleanToInteger` of it | A pulse that fires and clears inside one frame, in each type; the report table of §5 |
| `OnCounter(trigger = Or(Change(a), Pre(Pre(Change(a)))))` | A count that moves twice in one instant (the trigger rises in pass 1 and again in pass 3): levels win |
| `Pre(SampleTrigger)`, `Change(SampleTrigger)`, `FallingEdge(SampleTrigger)`, each into an `OnCounter` and a `Timer` | The release phase (question 6) |
| `Pre(x)` with `x` true from the start, for both values of `pre_u_start`; `Change` likewise | The first frame (question 5) |
| `Timer`, `TrueDelay` at `delayTime = 0`, and `MovingAverage(BooleanToReal(...))` behind `Change(x)` | A pulse read for its duration lasts no time |
| `TriggeredSampler(u = BooleanToReal(Pre(b)), trigger = Change(b))`, `UnitDelay` behind a `Pre` | Which pass a `when` reads |
| A split routing block (#347) with `Pre` feedback into its other element | Composition with firing groups, once both have landed |

**Engine properties, no oracle needed.**

- Order: the synthetic models run under a second valid schedule (declaration order reversed where
  the graph allows) and give the same bits.
- One more pass: after a settled instant a forced extra pass changes no value and no word.
- Atomic refusal: state, clock, sequence, report and retained diagnostics are bit-identical before
  and after a refused frame, in Reference and Checked, through the facade and the blob.
- Restore: capture after a frame that reported a pulse; the restored engine's `get_output` equals
  the original's; the next frame with unchanged inputs takes one pass and reports the level.
- The registry property of §4, for every stateful class.
- A snapshot and a blob written by 0.12 are refused by version.
- Hostile input: a document that is one ring of the largest admitted number of `Pre` blocks loads
  within the existing budgets and refuses in bounded time.

## 11. Build plan for slice 13

In order; each step is one PR. Steps 1 to 4 change no frame result and do not wait for
open-control-library#260. Step 5 does.

1. **Pilots.** The synthetic Modelica models of §10 and the three G36 sequences, run in the pinned
   OpenModelica image, tables committed with their provenance. No engine change. Questions 5 and 6
   are confirmed or reopened on these tables before step 5.
2. **Trait phases.** `Block` gains the per-pass update and, if slice 12 did not add them, advance
   and commit; `Ctx` carries the phase; each class declares its event-memory words. The driver
   still calls them once, in today's order. Every golden byte-identical.
3. **Load analysis.** Stages, the iterating set, event loops, `R`, `B` and the slot set, derived
   at BUILD and in the blob decoder from one function. The load report lists the loops and the
   bound; the validator's finding of question 2. No frame result changes.
4. **State and surfaces.** The report slots and the rollback image in `RunState`; the report
   section and `L` in the snapshot; the transient accessor and the replay field if question 4 says
   so. Every report still equals the held value, because nothing iterates yet. Snapshot and replay
   fixtures re-blessed for the layout.
5. **The switch.** The driver iterates; every class moves to per-pass `when` semantics; the event
   plan, the shadow pass and `settled.rs` are deleted; the typed refusal; warnings once per block.
   Re-bless the `Pre` goldens and the three G36 fixtures against step 1's tables; resolve the five
   register entries; rewrite the passages of §9 that would otherwise be false, with the
   **Breaking (API)** and **Breaking (format)** fragments and their migration notes. Benchmark
   before and after.
6. **Evidence pages.** `docs/verification-evidence.md`, `docs/cdl-coverage.md` and the product
   contract revision, where step 5 left them true but thin.
7. **Library fixtures.** Replace the three `AHU-0004` fixtures from the migrated Library.

Step 5 is the large one and cannot be split by class: a model that mixes a converted class with
an unconverted one would run under a rule nobody defined, and there is no compatibility mode to
hide a half-converted engine behind.

## 12. Owner questions

| # | Question | Recommendation |
| --- | --- | --- |
| 1 | The iteration bound: derived from the document (`R + 2`, with `L` traversals per event loop, `L` a load option defaulting to 8), or one flat number? | Derived (§3). A loop-free document can then never be refused. |
| 2 | A loop that provably never settles: a finding on the load report, or a load refusal? | A finding, from a bounded analysis in the validator; the frame refusal stays the one refusal (§3). |
| 3 | Reference execution: reserve a rollback image for every document, or only for documents with an event loop? | Only with an event loop; elsewhere the bound cannot be reached and a defect taints the driver (§3). |
| 4 | Does the receipt (and so the replay record) list which outputs reported a transient, with their held values, beside the report? | Yes (§6). |
| 5 | First frame: do the initialisation values stand in for the previous frame's level? That stops showing the host a `Change` block's initialisation pulse at frame 0. | Yes (§5), subject to the pilot of step 1. |
| 6 | The release phase: is the held value of a sample false, with `Pre` following it, edge detectors silent and no `when` firing as it falls? This refines the audit's word "settled". | Yes (§2), subject to the pilot of step 1; a table that disagrees reopens it before step 5. |
| 7 | Does the profile keep the name HostTick v1, the label `HostTick-v1` and the blob field `1`? | Yes (§6). |

## 13. Not verified

- No engine run and no OpenModelica run was made for this note. The corpus figures are a script's;
  the pass counts of the four event loops are hand traces.
- The per-class column "every pass" of §4 is read from the vendored sources. That every non-stage
  class is single-settling is an assumption until the registry property test of §4 runs; the bound
  of §3 depends on it.
- What OpenModelica does behind `Pre`, `Change` or `FallingEdge` of a sample, and at the first
  frame behind a `Pre`, is not in any committed table.
- OpenModelica's default cap on event iterations, and that its result file holds only the values
  before and after an event, are from memory.
- Whether the engine's `ZeroOrderHold` shows its sample at the sampling frame today was not read.
- Slice 12's design note (#1160) is not on `development` and was not read.
- The count of about 85 files that name HostTick is a text search, not a review of each.
