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
| Slice 12 (block-wise hold, [#1160](https://github.com/jscott3201/open-control-engine/issues/1160) is its note) lands before slice 13. Slice 13 waits for [open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260) and does not re-bless the 63 affected documents. | §8, §10 and §11. |
| Internal time events between frames are slice 10's note and slice 14's build ([#1167](https://github.com/jscott3201/open-control-engine/issues/1167)). | §8 says what this note fixes for them. |
| Time stays `f64` seconds. | Nothing here compares times. |

Ten questions are left for the owner, each with a recommendation (§12).

## 1. What was read and run

| Source | What |
| --- | --- |
| Public specification | OBC CDL §7.2 and §7.16 as published at obc.lbl.gov on 2026-12-17. §7.16 says computation and communication at an event instant take no time, variables keep their values until explicitly changed, and the graph from inputs to the outputs that directly depend on them is acyclic. §7.6 makes the CDL library the definition of each elementary block. The public text does not mention `pre` or event iteration: those come from the block sources. Quotations are paraphrased. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026, and the Modelica Language Specification. Nothing here is a claim about either. |
| Block sources | The vendored Buildings sources (pin `a131864`), equation sections: `Pre`, `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change`, `Latch`, `Toggle`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `UnitDelay`, `Sampler`, `ZeroOrderHold`, `FirstOrderHold`, `Timer`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Hysteresis`, `Integers.Stage`, `SampleTrigger`, `IntegratorWithReset`, and the wiring of the composites `Proof` and `VariablePulse`. |
| Engine code | `oce-graph`: `tick.rs`, `events.rs`, `topo.rs`, `frame.rs`, `frame/candidate.rs`, `RunState` in `lib.rs`, the blob header constants. `oce-blocks`: the `Block` trait, `settled.rs`, `Pre`, `Edge` and `SampleTrigger` in `logical.rs`, `logical_latch.rs`, `integers_edge.rs`, `Sampler` and `ZeroOrderHold` in `discrete_sampled.rs`, the feedthrough declarations of the event consumers. `oce-api`: `get_output`, `watch`, `CompletedFrame`, the snapshot codec's fields, the replay record's accessors, the compatibility descriptor. |
| Block-wise hold | The slice 12 note as it stands on its draft branch (GitHub #1172). It is in review and may change; §8 lists where the two notes meet. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/`, by a throwaway script, and the 46 committed blob summaries under `crates/oce-api/tests/fixtures/blob_summary/` for state sizes (§7). |
| Pass simulator | A throwaway Python model of the pass of §2 over literal ports of the vendored equations, with time abstracted to "hold expired or not". It gave the depths of §3, the counterexample that the first draft of this note refused, and the loop cases of §3. Not committed. |
| OpenModelica | Six pilot runs, made for this note in the image the repository's evidence pins (§13). The tables are not committed evidence; step 1 of §11 commits them with provenance. |

No engine run was made. A statement about what a Modelica tool does rests on the block sources, on
the committed OpenModelica tables this repository already holds, or on §13, and says which.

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
| Event memory | The state words a pass may write: a `pre(...)` value, a variable a `when` assigns (a latch's output, a count, a sample, an entry time), the previous value of a `when` condition, and a continuous state at the moment a reset replaces it. |
| Interval state | State that describes what happened over the time since the previous instant: an integral, a filter state, an averaging window, an accumulated time. The advance writes it, once. A pass writes it only to apply a reset, and that write counts as event memory. |
| Held value | A connector's value when the instant is over, which holds until the next instant. It is what the audit calls the settled value, with one refinement for samples (below). |

### The phases of an instant, and the frame around them

A frame call works on the run state with a way back (§3): every phase below writes that working
state, and nothing is delivered to the host until the frame commits.

| Phase | Runs | What happens |
| --- | --- | --- |
| A. Advance | once per instant | Each block with interval state advances it over `(t_prev, t]` from the held words it stored when the previous instant closed. This is slice 12's advance pass, unchanged: it reads no connector, and it is skipped at the first instant. |
| B. Initial | first instant only | One initialisation pass with `Ctx::is_initial` set and every sample false, then event passes with samples still false until settled. |
| C. Event | until settled | Passes with the time events of this instant active. |
| D. Release | only when a sample was true in C; until settled | Passes with every sample false, in which no `when` fires and every edge detector emits false; event memory follows its inputs. |
| E. Close | once per instant | Each block with interval state stores the held values of its inputs for the next advance; sample indices and the instant's time are written. The working state is now at rest at `t`. |
| Frame commit | once per frame call | After the last instant: the report of §5 is taken, warnings are delivered, the accepted sequence advances, and the way back is dropped. |

Before slice 14 a frame call has one instant. From slice 14 it runs A to E at each internal
instant and then at the frame time, so the advance after an internal instant starts from that
instant's held words and a sample it reached does not fire again (§8).

A **pass** is:

1. *Emit.* Every scheduled firing in the frozen order. A block computes every variable its source
   defines from this pass's inputs and from event memory as the previous pass left it: its `when`
   conditions, the body of a `when` whose condition is true now and was false in memory, and its
   outputs. **A firing is visible in the pass that fires it** on every output the assigned
   variable reaches. `And(Latch(u = Change(x)).y, Change(x))` is true in the first pass after `x`
   changes, as it is in OpenModelica (§13, row H). The feedthrough declarations already say so for
   the consumers read (`Latch`, `Toggle`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`,
   `TriggeredMovingMean`).
2. *Update.* Every block with event memory, in the same order, stores this pass's values as the
   next pass's `pre`: its inputs, its conditions and the variables it assigned. An input that does
   not feed through (`Pre.u`; the `u` of a sampled block) is read here. Where a `when` body reads
   such an input, the assignment happens in this update and shows through `pre` one pass later
   (`ZeroOrderHold`), or never in the same instant (`UnitDelay`).

The instant is **settled** when an update leaves every event-memory word bit-for-bit as it found
it. The driver makes that comparison itself, around each block's update, over the word ranges the
class declares as event memory, so no block decides convergence and no tolerance is involved.
Integer and Boolean words compare as integers, Real words by their bit pattern: `+0.0` and `-0.0`
are different values here and in the report of §5, and so are two NaNs with different payloads.

Why that is a fixed point: the values `V(p)` a pass emits are a function of the host inputs, the
time, the advanced interval state and the event memory `M(p-1)`, and `M(p) = G(M(p-1), V(p))`.
The first three are not written by any pass; a reset writes a word that belongs to `M`. So
`M(p) = M(p-1)` gives `V(p+1) = V(p)` and `M(p+1) = M(p)`: one more pass would reproduce every
bit. This is the condition `Pre.mo` states, iteration until `u = pre(u)`, applied to every `pre`
at once.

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
differ unless a block's branch reads a payload. The determinism matrix runs the synthetic models
of §10 in all four cells and compares pass counts as well as outputs.

**Checked execution gains a refusal surface.** It probes every pass, so it refuses a frame for a
non-finite value that exists only in an intermediate pass and would not be in the held values. The
numeric fault receipt names the phase and the pass.

### Equivalence with the settled-value rule where that rule applies today

For an event input whose cone is stateless logic over levels, primitive pulses and samples:

| Settled-value rule | Iteration |
| --- | --- |
| `w(k-1)`: pulses and samples false, previous levels | The consumer's stored previous trigger, as the release phase (or the event phase) of the previous instant left it |
| `v(k)`: the frame value | Pass 1: edge detectors compare the new input with their memory and are true; samples are true |
| `s(k)`: pulses false, samples true | Pass 2: every edge detector's memory now equals its input, so it is false; samples are still true |
| `w(k)` | The release phase |
| Fires on `(v and not w(k-1)) or (not v and s)`, the body reading that step's values | Fires in pass 1 on a rise from memory, in pass 2 on a rise from pass 1, the body reading that pass's inputs |

The two agree, firing for firing. So the thirteen pilot runs of
`crates/oce-conformance/tests/open_modelica_pulse_events.rs` and the tables under
`crates/oce-conformance/tests/fixtures/open_modelica/` stay the oracle for slice 13, and a
difference on them is a defect in the build. What changes is everything the rule sent to the rising
edge: cones with a `Pre`, pulses of pulses, and consumers whose data input a pulse reaches.

### Samples and the release phase

`SampleTrigger.mo` is `y = sample(t0, period)`. The committed pilots fix three facts: a sample is
true through every iteration of its instant; `Not` of a sample never fires a `when`; and a
consumer's previous trigger for the next instant has the sample false
([Pulses on an event input](../execution-profile.md#pulses-on-an-event-input)). So a sample falls
after its instant without an event.

The release phase models that. Once phase C has settled with the sample true, sample sources emit
false and passes continue in which no `when` fires and every edge detector emits false. Event
memory follows its inputs, so a consumer's previous trigger ends false and a `Pre` behind a sample
falls one release pass later. A block that samples itself (`Sampler`, `UnitDelay`,
`ZeroOrderHold`, `FirstOrderHold`) holds one event-memory word for this, the previous value of its
own sample condition: true after the pass that fired, false again after release. Without it the
block would sample again in every pass, because its sample index is written only at close.

**What follows a sample directly** (pilots A of §13, and the committed tables): the reader acts on
the rise and nothing acts on the fall.

| Reader of `SampleTrigger.y` | After the instant | OpenModelica (§13) |
| --- | --- | --- |
| `Latch.u`, `Toggle.u`, `OnCounter.trigger` | Set, toggled, counted once | The same |
| `Not`, then `TriggeredSampler.trigger` | Never samples | The same |
| `TrueDelay(delayTime = 0)` | `y` goes true at the first sample and **stays true**: no `when not u` ever fires | The same |
| `Timer(t = 0)` | `passed` **stays true**; `y` is 0 | The same |
| `TrueFalseHold` | Goes true if its false hold has expired, and falls when the true hold expires, reading `u` false | The same |

Today the engine clears the `TrueDelay` and the `Timer` at the next frame, because it sees the
sample as a level that fell. Under this note they latch, as upstream does. That is the visible
cost of the proposal and it is question 6.

**What follows a stage behind a sample** (`Pre`, `Change`, `Edge` or `FallingEdge` of a sample) is
where OpenModelica gives no single answer (§13, rows C): the stage's output stays at its event
value for a time that depends on unrelated events elsewhere in the model, and whether its fall
fires a `when` differed between runs of the same wiring. The release phase gives one answer that
does not depend on anything outside the instant: the stage is at rest when the instant closes,
and its fall fired nothing. Every counter and delay observed behind a stage agrees with that; one
of three runs of a `Timer` behind the `Pre` does not.

**Refinement of the audit.** The audit's reference holds each block's inputs "at their settled
values, the values after event iteration at the instant". For a sample that would be true, and a
continuous block behind `BooleanToReal(SampleTrigger)` would integrate a signal that lasts no time.
This note defines the **held value** as the value after release and uses it wherever the audit
says settled: for the next advance (slice 12), for the level the host is told (§5) and for the next
instant's previous values. For every connector no sample reaches, the two are the same value.

### The first frame

The settled-value rule's initial frame takes each event input through `i -> w -> s`: the cone at
initialisation, then with pulses and samples false, then with samples true, firing at most once
(owner decision 3 as revised, after two OpenModelica probes). In the terms of this note that is an
initialisation pass, then the initial event iterated to rest with samples inactive, then the time
events of the start instant. Phase B is the first two and phase C the third. Each class's initial
equations stay where they are today, behind `Ctx::is_initial`, which is true in the initialisation
pass only. Pilot rows F of §13 agree: a counter behind `Pre(true)` with `pre_u_start = false`
counts once at the start, and no counter reacts to the initialisation pulse of a `Change`.

## 3. Depth, the bound and the refusal

### Depth of a class

Every class declares one integer, its **depth** `s`, with this meaning, which is the lemma the
bound rests on:

> If a block's inputs are bit-identical in every pass from pass `q` on, then its outputs are
> bit-identical in every pass from `q + s` on, and no update after the one of pass `q + s`
> changes its event memory.

Depth 0 is update idempotence: with inputs unchanged, the next pass emits the same outputs and
changes no event memory. A stateless class has depth 0. The depths below are those of the
**literal port**: every `pre(...)` and every `when` condition of the source stored as written.
The simulator computed each by trying every memory valuation against every constant input; the
composites were handled apart: `Proof` is the sum along its longest internal path, and
`VariablePulse`, which holds a loop, was enumerated as a whole.

| Depth | Classes | Why |
| --- | --- | --- |
| 0 | Stateless classes; `Latch`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`; `Hysteresis` and the four comparators with `h > 0`; `Sampler`, `UnitDelay`, `FirstOrderHold`; `Timer` with `t <= 0`; the continuous classes without a reset | A firing is in the outputs of its own pass, and the next pass finds every stored value equal |
| 1 | `Pre`; `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change` | The output follows the input one pass later, or falls one pass after it rose |
| 1 | `ZeroOrderHold` | `y = pre(ySample)` shows the sample one pass after it is taken |
| 1 | `Timer` with `t > 0`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Toggle` | The output is final in the first pass, but a stored `when` condition changes once more: `u and time >= t + pre(entryTime)` is recomputed from the entry time the pass just wrote. `TrueFalseHold` stores `edge(u)` itself as a condition (`TrueFalseHold.mo:52`) |
| 1 | `IntegratorWithReset`, `PIDWithReset` | The reset value shows one pass after the trigger (below) |
| 2 | `Proof` | A `TrueDelay` into the `Timer` into a `Latch`, or a `TrueDelay` into the `Edge` that clears it |
| 2 | `VariablePulse` | Its internal `Pre` loop (`triSam`, `greThr`, `preBre`) closes in two passes, because the sample it takes makes the difference zero |
| 0 | `Integers.Stage` | By the lemma of its [design note](stage-settled-state.md): it stores its own settled state in one update |
| 1 | `TrueHoldWithReset` | The engine's own two-input class; no source at the pin. Taken as `TrueFalseHold`'s until its port is written |

A port may store less than the source writes and declare a smaller depth, when it emits the same
values in every pass: `Toggle` and `TrueFalseHold` can drop the stored edge conditions, since a
condition that contains `edge(u)` cannot be true in two passes running. That lowers the pass count
of a frame and is slice 13's to prove per class, as `Integers.Stage`'s note did. `TrueFalseHold`
stays at depth 1 either way, for its expiry condition.

**The registry property test checks exactly the lemma.** For every class and its declared `s`:
from memory reached by an arbitrary sequence of earlier passes, hold the inputs for `s + 3` passes
and require identical outputs from pass `s + 1` on and no event-memory change after the update of
pass `s + 1`. A class that fails is given its true depth or is fixed. The first draft of this note
asked only that a third pass change nothing, which a `TrueFalseHold` passes while still changing
memory in its second pass.

**A reset shows one pass after its trigger.** In pilot row G a `TriggeredSampler` fired by the
trigger that resets an `IntegratorWithReset` captures the value from before the reset, and the
integrator's output is the reset value after the instant. So a reinitialisation is applied at the
end of the iteration that fires it. The engine today emits the reset value in the frame's single
pass and declares `y_reset_in` and `trigger` as feeding through
(`crates/oce-blocks/src/reals_integrator.rs:99-101`). Under iteration the update of the firing pass
writes the state and the next pass emits it; the two inputs stop feeding through. The held value
is unchanged. This is question 10, and §8 says how it meets slice 12.

### The bound

Build a graph of blocks with an edge for every input a block reads in a pass. Two kinds of input
are **cut** and have no edge: one read only at close for the next advance (`IntegratorWithReset.u`,
`MovingAverage.u` after slice 12), and one read only in the update of the pass in which the
block's own sample fires and which cannot reach its output in the same instant (`UnitDelay.u`,
`FirstOrderHold.u`).

In a graph without a cycle, the lemma composes along every path: if the blocks before `b` on its
worst path have depths summing to `P`, then `b`'s inputs are final from pass `1 + P` and its
memory is at rest after the update of pass `1 + P + s(b)`. With `R` the largest sum of depths on
any path, every word is at rest after pass `R + 1` and pass `R + 2` confirms it:

```text
B = R + 2      passes per phase
```

A document with no event memory and no sample takes one pass and compares nothing.

A cycle in that graph is an **event loop**. Loops are found as the strongly connected components
of the graph, by the iterative Tarjan pass slice 12 adds for continuous loops, in time linear in
blocks and connections. Enumerating simple cycles is never needed and would be exponential in a
hostile document. An event loop contains at least one block of depth 1 or more, since a cycle of
feedthrough alone is an algebraic loop and is refused at load. No pass count can be derived for
one, so it is given a budget: the component counts as `L` times the sum of its members' depths,
and `R` is the longest path over the acyclic graph of components.

| Input | Proposed | Where it lives |
| --- | --- | --- |
| `L`, traversals of an event loop | 8 | An engine constant. BUILD and the blob decoder derive `B` from the same wiring with the same constant, so no blob or snapshot byte carries it, and a restore cannot meet a different `L` under the same engine version. |
| Work cap | `B` times the size of the iterating set (§7) at most `2^20` block evaluations per phase | An engine constant. A document over it is **refused at load** with a typed error naming the bound, the set and the component that dominates. |

The cap is what bounds a hostile document. The reader admits 65536 nodes; a ring of that many
`Pre` blocks would otherwise be entitled to `8 x 65536` passes over 65536 blocks before its
refusal. With the cap, the work of a frame is at most three phases of `2^20` evaluations at the
first frame and two after it, times the instants slice 14's event budget allows. The largest G36
document needs 3456 (§7). Both constants are proposals for slice 13's benchmark to confirm;
question 1 is whether the bound is derived at all, and question 8 where `L` lives.

**A document without an event loop can never be refused for iteration**, provided every class
meets its declared depth. That proviso is the property test above; the refusal below is what
happens if it fails anyway.

### The refusal

A phase that has not settled after `B` passes refuses the frame with a typed error. Names are
illustrative:

```text
EventIterationUnsettled { time, phase, passes, bound, block, event_loop }
```

`block` is the lowest block, in declaration order, whose event memory the last update changed;
the facade maps it to the instance path. `event_loop` says whether that block is in or behind an
event loop. If it is not, the bound was a proof and the refusal is an engine defect, reported with
the same error and the same guarantee. In `oce-graph` it is a new `FrameRefusal` variant, the
first one found during evaluation and not before it (`crates/oce-graph/src/frame.rs:14-15` says
every refusal today precedes any mutation); the facade gets an `OcError` of the same content.

**The frame did not happen**, in both executions and for every cause. After the refusal the run
state, the previous time, the accepted sequence, the retained diagnostics, the last report and the
replay record are what they were before the call. No warning of the refused frame is delivered.
Repeating the frame refuses again; a frame with other inputs may settle. The host holds its
outputs or takes its fail-safe, as for any refusal
([host responsibilities](../host-responsibilities.md)).

| Execution | Mechanism |
| --- | --- |
| Checked | The existing candidate. The attempt runs on a copy and a refusal discards it, as a numeric fault does (`crates/oce-graph/src/frame/candidate.rs:364-374`). |
| Reference | A rollback image of the connector values and state words, reserved at build or decode for every document that has event memory or a sample. The frame copies the state into it before phase A and copies it back on a refusal. Today the reference driver evaluates in place (`frame.rs:447-471`) and reserves nothing. The tainted flag stays for an unwind only. |

The cost is a second copy of the state and one copy per frame. From the committed blob summaries,
the 46 summarised G36 documents hold 12827 state words in all: three hold a `MovingAverage` ring
and about 4100 words each (33 kB), and the other 43 hold 118 words or fewer. Connector values add
16 bytes each; the largest document has 256 block output connectors by the script's count. So the
image is about 37 kB for `multizone_vav_relief_fan_group` and under 5 kB for 43 of the 46. The 25
documents with no event memory and no sample need no image, because they cannot be refused.

**Recommendation (question 3):** atomic always, with no opt-out. The first draft reserved the
image only for documents with an event loop and left a loop-free document's refusal to taint the
driver; that made one error carry two guarantees, and the case it called unreachable was reachable
(a single `TrueFalseHold`). If a target cannot afford the second copy of a large averaging ring,
the remedy that keeps the guarantee is an undo journal of the words a frame writes, not an
in-place mode. An in-place mode, if the owner wants one, is a load option whose refusal is a
different error (`EventIterationAbandoned`: the frame was partly applied and the driver is tainted
until a restore).

### A loop that cannot settle

A `Pre -> Not -> Pre` loop loads and refuses every frame, as ruled. OpenModelica stops on it at
initialisation after 20 iterations, its default (§13). The load report lists every event loop with
its members, its depth sum and its share of `B`.

Whether a loop settles depends on the values that enter it and on the memory it starts from, so
the existence of a fixed point proves nothing. A set-reset pair built from two `Nor` and two `Pre`
has fixed points for `s = r = 0`, and from the memory `(0, 0)`, which it reaches after
`s = r = 1`, it alternates for ever (simulator). A sound analysis follows the pass map itself:
start from the initial memory, apply every valuation of the loop's entries to every memory at
rest reached so far, and run the passes until the memory repeats. A repeat that is not a fixed
point is a witness.

**Recommendation (question 2):** a finding on the load report, never a load refusal, and built
only if it earns its place. It applies to a loop whose members are event delays and stateless
Boolean logic and whose entries are Boolean and at rest during the instant, with at most 16 bits
in all. **It covers none of the four event loops in the G36 corpus**, which pass through a `Latch`
or a `Timer` and through Real comparisons. The codes are `event-loop-never-settles` (no entry
valuation settles from the initial memory) and `event-loop-may-not-settle` (a reachable memory
and valuation that do not, with the witness). Reasons for a finding:

- The ruling says the model loads. One refusal path, at the frame, stays the contract.
- A load refusal has to be agreed by the blob decoder, which would then run the analysis on the
  target. A finding lives in the validator and costs the target nothing.

The other choice is to refuse at load when no valuation settles: earlier and louder, and part of
load acceptance on every target.

## 4. Which state changes when

Read from the vendored sources and the engine's doc comments. Slice 12 adds the advance method to
the `Block` trait; slice 13 splits today's single `update_state`
(`crates/oce-blocks/src/lib.rs:671`) into the per-pass update and the close.

| Family | Classes | Every pass (event memory) | Advance and close |
| --- | --- | --- | --- |
| Stateless | Every algebraic class | Re-evaluated; no state | Nothing |
| Event delay | `Logical.Pre` | The stored input. Emits it, then stores this pass's input | Nothing |
| Edge detectors | `Logical.Edge`, `Logical.FallingEdge`, `Logical.Change`, `Integers.Change` | The previous input. Emit false in release | Nothing |
| Sample source | `Logical.Sources.SampleTrigger` | None. True in every pass of phase C at one of its instants, false in B and D | The reached index and the flag word, at close |
| `when` consumers | `Logical.Latch`, `Logical.Toggle`, `Integers.OnCounter`, `Discrete.TriggeredSampler`, `Discrete.TriggeredMax`, `Discrete.TriggeredMovingMean` | The previous value of each condition, and the variable the `when` assigns (output, count, sample, maximum, the mean's buffer), in the pass that fires | Nothing |
| Continuous with a reset | `Reals.IntegratorWithReset`, `Reals.PIDWithReset` | The previous trigger. The reinitialised state, written by the update of the pass in which the trigger rises, from that pass's `y_reset_in` or terms | The integral, the filter state: advance. The held inputs: close |
| Continuous | `Reals.PID`, `Reals.Derivative`, `Reals.LimitSlewRate`, `Reals.Ramp`, `Reals.MovingAverage` | Nothing | All state: advance and close. Never integrated twice at one instant |
| Timers and holds | `Logical.Timer`, `Logical.TrueDelay`, `Logical.TrueFalseHold`, `Logical.TrueHoldWithReset`, `Logical.Proof`, `Logical.VariablePulse` | The previous input and conditions, the entry or expiry time a `when u` assigns, the `passed` or output latch | Nothing accumulates: elapsed time is `time` less a stored instant |
| Accumulating timer | `Logical.TimerAccumulating` | The previous `u` and `reset`, `passed`, and the accumulated total a `when` assigns | The time accumulated over the interval while the held `u` was true: advance. The previous `u` at rest is the held `u`, as slice 12 has it |
| Sampled | `Discrete.Sampler`, `Discrete.UnitDelay`, `Discrete.FirstOrderHold` | The previous value of the block's own sample condition. The `when` fires in the first pass of a sample instant and reads that pass's input; the output does not change in later passes | The sample index: close |
| Sampled with a delay | `Discrete.ZeroOrderHold` | The same word; samples in the first pass, and `y = pre(ySample)` shows the sample in the second | The sample index: close |
| Hysteresis | `Reals.Hysteresis`, and `Greater`, `Less`, `GreaterThreshold`, `LessThreshold` with `h > 0` | The previous output | Nothing |
| Stage | `Integers.Stage` | Keeps storing its own settled state in one update | Nothing |
| Time sources | `Sources.Pulse`, `Sources.TimeTable`, `CalendarTime`, `SunRiseSet` | None: functions of time | Whatever they latch today: close |

Consequences a reader may not expect, all upstream's:

- A sampled block reads its input in the first pass. Behind a `Pre` it samples the value from
  before the instant (pilot row E).
- `ZeroOrderHold` shows a new sample at the sample instant. Today the engine shows it a frame late
  (`crates/oce-blocks/src/discrete_sampled.rs:340`); pilot row D has it at the instant.
- A converted pulse into a continuous block adds nothing: the held value is false.
- A `Timer` or `TrueDelay` fed a pulse from a `Change` or an `Edge` starts and stops inside the
  instant and reports no time; a `Latch` behind it still catches the moment (pilot row B). Fed a
  **sample** directly, the same blocks start and never stop (§2).

The registry carries three facts per class that the driver uses: its signal kind (today's
`EventSignal`, `crates/oce-blocks/src/settled.rs:32-49`, with `ZeroOrderHold` joining `Pre` as a
delay), its depth, and its event-memory word ranges.

Warnings: a block evaluated in several passes may meet its warning condition in any of them, as
a Modelica `assert` would. The frame delivers at most one warning per block and code, from the
first pass that raises it, so the reservation of one record per warning-capable block
(`candidate.rs:176-197`) still holds.

## 5. The pulse report

For a connector `c`, let `h(k)` be its held value after frame `k`. During the frame call the
driver keeps, for each connector that has a slot, a **transient**: the latest value `c` took in a
pass of some instant in `(t(k-1), t(k)]` that it first took in that instant and no longer had when
that instant closed.

```text
report(k) = h(k)         if h(k) differs from h(k-1)      (levels win)
          = transient    if there is one and it differs from h(k)
          = h(k)         otherwise
```

Comparisons are bitwise, with the consequence §2 names for signed zeros and NaN payloads. A value
that held from one instant to the next is a level, not a transient, even if it is gone by the
frame; the host samples levels at frames (`PULSE-FRAME`).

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
needs a pulse, a sample or a delay upstream, through any chain of blocks and uncut inputs: the set
the event plan already computes as tainted (`events.rs:410-466`), with `ZeroOrderHold` added to the
delays. Every output connector of a tainted block gets a slot, because `get_output` and `watch` can
read any output connector (`crates/oce-api/src/observations.rs:175-182`,
`crates/oce-api/src/watch.rs:125-146`), not only boundary outputs.

**Cost.**

| Where | Cost |
| --- | --- |
| State, carried by a snapshot | Per slot one word (the last report) and one flag bit: `slots + ceil(slots / 64)` words |
| Run workspace, not state | Per slot two more words and two bits: the value entered in this instant, the transient so far |
| Settle comparison | A scratch region as long as the largest event-memory region of any block; the driver copies a block's event memory before its update and compares after. No copy of the whole memory |
| Per pass | Per slot one compare and at most two stores; per event-memory word one copy and one compare |

On the G36 corpus 143 of 1238 output connectors need a slot, in 8 of 47 documents; the largest,
`multizone_vav_relief_fan_group`, needs 57, which is 58 state words (§7).

**First frame (question 5).** There is no `h(-1)`. Recommendation: the values of the
initialisation pass stand in for it. Then a `Pre` whose input is true from the start reports true
at frame 0, not its `pre_u_start`; a sample instant at the start reports true; a negated
initialisation pulse reports its new level; and the initialisation pulse of a `Change` whose input
starts different from `pre_u_start` is **not** shown to the host at frame 0, where today it is.
That last point pulls against the pulse ruling read literally, since the pulse did exist at the
initial instant. The case for hiding it: it is the level the block was initialised to, not an
event; no `when` reacts to it today or upstream
([Events on a Boolean input](../execution-profile.md#events-on-a-boolean-input)); and
OpenModelica's result at the start time shows `Integers.Change.y` and `up` false for a constant
input of 3 with `pre_u_start = 0`, and `Pre.y` true (pilot rows F). The alternative shows the
initialisation pulse: the report at frame 0 is then the initialisation value wherever the held
value differs from it, which keeps today's `Change` goldens and reports a `Pre` as its
`pre_u_start` at frame 0 while its held value is already its input. §10 lists the goldens that
move under each.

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

**Layout.** The snapshot gains the report section and the sampled blocks' previous-sample word;
the event words of `Latch`, `Toggle` and the other consumers keep their place and change meaning
from `w` to the previous value at rest. Neither the blob nor the snapshot carries `B` or `L`
(§3). Format and ABI revisions stay 1. The engine version, 0.13.0 by then, is what refuses a 0.12
snapshot or blob (`EngineVersionMismatch`), and the slice that first moves a byte in 0.13.0 owns
the test of that refusal (rule 10).

**The profile's revision and its label (question 7)** are two things. The blob header's
`EXECUTION_PROFILE` is `1` (`crates/oce-graph/src/blob/mod.rs:180`) and stays 1: rule 9 keeps
every revision number at 1 until 1.0. The **label** is the compatibility descriptor's
`HostTick-v1` (`crates/oce-api/src/compatibility.rs:129`) and the `execution_profile:
"HostTick v1"` that 22 goldens carry. Rule 9 does not decide it.

| Option | Effect |
| --- | --- |
| Keep `HostTick-v1` | No descriptor byte or golden label moves. Two hazards. A 0.12 descriptor against a 0.13 one is reported as a `Build` mismatch, not `ExecutionProfile`: the check compares labels first and they are equal (`compatibility.rs:221-229`), so the one comparison meant to say "different semantics" stays silent. And any record outside the engine stamped "HostTick v1" (a receipt archive, a commissioning report, a Library fixture) then names two semantics, with only an engine version beside it, if that, to tell them apart. |
| Rename, revision still 1 (for example `EventSettled-v1`) | The descriptor mismatch reads `ExecutionProfile`, and an old stamp can never be mistaken for the new semantics. Cost: the descriptor bytes, the 22 golden labels and the files that name the profile (about 85 under `crates/` and `tools/` by a text search), inside a release that re-blesses them anyway. The name says the new thing: a frame is settled, not ticked once. |

**Recommendation:** rename. It is a new name at revision 1, not a second revision, so rule 9 is
kept. The name itself is the owner's to choose.

## 7. Cost on the G36 corpus

**From a script, not an engine run.** A throwaway script, not committed, read the 47 fixture
documents, joined connections into nets, took each elementary block's class from its type IRI and
followed every connection through every block except the cut inputs of §3. It over-approximates:
it treats every other input as reaching every output, counts the four comparators as having
hysteresis whatever `h` is, uses the literal-port depths of §3, and ignores conditional removal.

| Documents | Count | Passes per frame |
| --- | --- | --- |
| No event memory and no sample | 25 | Always 1 |
| Event memory, but no pulse, sample or delay | 14 | 1 on a quiet frame; up to `B`, which is 2 to 4 here, on a frame where a stored value changes |
| A pulse, a sample or a delay | 8 | Below |

| Document | Blocks | Iterating set | `R` without loops | Event loops (members, depth sum) | `B` | `B` x set |
| --- | --- | --- | --- | --- | --- | --- |
| `multizone_vav_freeze_protection` | 61 | 43 | 4 | 0 | 6 | 258 |
| `multizone_vav_supply_fan` | 67 | 32 | 1 | 0 | 3 | 96 |
| `multizone_vav_supply_temperature` | 63 | 33 | 1 | 0 | 3 | 99 |
| `trim_and_respond_have_hol_false` | 45 | 28 | 1 | 0 | 3 | 84 |
| `generic_time_suppression` | 24 | 20 | 1 | 1 (11 blocks, 3) | 27 | 540 |
| `cooling_only_controller` | 213 | 128 | 4 | 1, the same loop | 27 | 3456 |
| `multizone_vav_relief_fan_group` | 226 | 159 | 1 | 2 (4 blocks each, 2) | 18 | 2862 |
| `member_list_interface` | 2 | 1 | 1 | 0 | 3 | 3 |

The **iterating set** is every block downstream of a block with event memory, of a sample source
or of a block that samples itself: the blocks that can emit a different value in a later pass or
in the release phase. In `trim_and_respond_have_hol_false` the `SampleTrigger` reaches a latch's
`clr` through an `And`; leaving the `And` out of the release phase would leave that latch's stored
`clr` true and the latch would never clear again. The first pass of an instant runs the whole
schedule and later passes run the set: 640 of the corpus's 1208 blocks. Four documents hold a
`Pre` (five instances), three hold an edge detector, three a `SampleTrigger`; none holds a
`ZeroOrderHold`.

Across all 47 documents `R` without loops is 0 in 28, 1 in 13, 2 in 4 and 4 in 2. There are four
event loops, in three documents. The three trim-and-respond documents also hold a ring through a
`UnitDelay`; its `u` is a cut input, so it is not an event loop and needs no budget.

**Pass counts actually taken** are below the bound. The first draft traced the four loops by hand
at four passes on their worst frame: the expiry travels round and clears its own cause, then the
cleared value travels round and changes nothing. Those traces did not store `when` conditions as
the literal ports do, so the literal count may be one higher. They were not repeated.

Against today: a frame costs one schedule pass plus, where the event plan is active, two more
evaluations of each marked logic block on every frame (`tick.rs:397`). Under iteration the 39
documents without a pulse, sample or delay pay one pass on a quiet frame and a few passes over
the iterating set on a frame where an input crosses a stored value. No frame rate was measured;
slice 13 owes a benchmark on the three largest documents before and after, and it settles the two
constants of §3.

## 8. How this composes with the other slices

**Per-output firing groups (#347, slice 1; open, not landed).** A pass walks the schedule's
firings, so a split block fires once per group in each pass and its event memory, if it has any,
is updated once per pass after every firing, as #347 keeps the update pass. The order argument of
§2 covers any order that respects the read graph, which is what the firing order is. #347's
adaptation of the shadow step to firings has nothing left to adapt once slice 13 retires the event
plan: if #347 lands first, slice 13 deletes the per-firing shadow step with the rest; if slice 13
lands first, #347 has no event plan to touch. Depths, loops and slots are properties of blocks and
connectors, which splitting does not change.

**What retires.** `EventPlan`, `ShadowSource`, `ConsumerCensus`, `needs_plan`, the shadow buffers
of `RunState` (`crates/oce-graph/src/lib.rs:195-206`), `Block::settled_event_inputs` and the
appended `w` and `s` inputs, and `settled.rs`'s `Settled` and `fire`. `EventSignal` stays as the
registry's signal kind, without `Logic`. These are public items of `oce-graph` and `oce-blocks`:
a **Breaking (API)** change with migration notes.

**Block-wise hold (slice 12).** Read from its draft, which may still change.

| Point | Slice 12's note | This note |
| --- | --- | --- |
| The advance | A third pass, run first, one call per continuous block, reading only state words and the step; skipped at the first frame | Phase A, the same pass, once per instant. Agreed |
| Which input value is held | "Until slice 13 the held word stores … the frame's single-pass value. After slice 13 it stores the settled value" | The held value of §2: after release. It is the settled value on every connector no sample reaches, and false where the settled value of a sample is true. The two notes should use the one term |
| When the held word is stored | In the update pass | At close, once per instant. Before slice 13 the two are the same moment |
| A repeated time, `h = 0` | The advance returns the state bit for bit; the last value supplied at an instant is the one held | The same: a second frame at one time is a second instant whose advance is empty and whose close replaces the held words |
| `TimerAccumulating` | Its previous-`u` word is the held `u` | The word is event memory, and at rest it is the held `u`. Agreed |
| A reset's value | "Emit: `y_reset_in(k)` at a reset", and `y_reset_in`, `trigger` keep feeding through | **Not agreed.** Pilot row G shows the reset one iteration after the trigger. Slice 12 can keep today's behaviour, since a single pass cannot show the difference; slice 13 then moves the reset to the firing pass's update and drops the two feedthrough edges (question 10). Slice 12's note should not describe its emit rule as final |
| A discarded advance that is not finite | Its question 6 | Unaffected: the advance runs before any pass either way |

**Internal time events (slices 10 and 14).** The iteration at one instant is the unit slice 14
calls at each internal instant. This note fixes for it:

- Phases A to E take the working state, the instant's time and the inputs, and leave the working
  state at rest at that time, or return the refusal. E is per instant: it writes the held words,
  the sample indices and the instant's time into the working state, which is what the next
  instant's advance reads. Only the frame commit touches what the host sees.
- A refusal at any instant refuses the frame: the way back of §3 restores the state from before
  the first instant.
- `B` bounds the passes of one phase of one instant. The event budget of audit §4 bounds the
  instants of one frame. The two multiply into the frame's worst-case work.
- The transients of §5 accumulate across the instants of one frame call, and a level that lasts
  from one instant to the next is not one.
- Between instants every connector holds its held value, samples false.
- At an internal instant the first pass may run less than the whole schedule only if the subset
  reads nothing it does not evaluate except held values, and the iterating set then includes
  everything downstream of the time-event source. That is the condition slice 10's "the event's
  cone only" option has to meet.

**Continuous loops (slices 9 and 15).** A loop solve advances interval state, so it belongs to
phase A and runs once per instant. A reinitialisation inside a component is written by a pass,
after the advance, and is the state the next advance starts from.

## 9. Published passages slice 13 rewrites

| File | Heading | Change |
| --- | --- | --- |
| `docs/execution-profile.md` | opening paragraphs | Lines 6-8 ("A future profile with different state-transition semantics would require a separate compatibility and snapshot contract") give way to: replaced in place at 0.13.0, the engine version is the identity |
| | One frame driver, two callers | "evaluates the frozen schedule once" becomes the phases of §2; the refusal list gains the one found during evaluation; the reference driver's rollback image |
| | HostTick v1 | Steps 2 and 3; "no hidden same-time evaluation, event queue processing, rollback, or fixed-point search"; the list of classes that settle their own equations; the sentence that every refusal precedes mutation; the heading if question 7 renames |
| | `CDL.Logical.Pre` | The whole table; the `Pre -> Not -> Pre` paragraph becomes the refusal |
| | Events on a Boolean input | The remedy paragraph: a `Pre` on the path into an event input no longer moves the event a frame later |
| | Pulses on an event input | Replaced by the iteration; the cone, three-value, fallback and frame-0 rows retire; the cost paragraph |
| | `Integers.Stage` | "the schedule is still evaluated once"; the table's column title |
| | Host observation | "There are no intermediate event-iteration rows"; the advice against repeating a timestamp |
| | Snapshots | Both paragraphs, including "A future same-time event-iteration profile must carry profile identity in the manifest and codec. It must not consume HostTick v1 snapshots as semantically equivalent state": identity is the engine version, and a 0.12 snapshot is refused by it |
| | Conformance boundary | `DVG-000003`, `006`, `007`, `009`, `012` move to resolved; the "Not compared" paragraph on pulses read for their duration; the closing paragraphs on `Pre` and the Tier-A references |
| `docs/cdl-coverage.md` | `CDL.Logical.Pre` uses HostTick v1 | Rewritten; the heading changes, so links to it move |
| | Atomic block firing refuses some CDL-legal feedback | The delay remedy's wording; a loop through `y_reset_in` if question 10 is answered yes |
| | What the coverage is evidence *of* | The exclusion of `Pre` from OpenModelica differentials |
| `docs/host-responsibilities.md` | One call is one HostTick transition | Rewritten: one call is one frame, settled; the new refusal and what to do on it |
| | Persist engine state outside the engine | The `Pre` paragraph |
| `docs/complete-frame-contract.md` | Accepted transition and immutable outcome | "no hidden event iteration, convergence test or repeated evaluation to reach a fixed point" |
| | Prevalidation and refusal matrix; Host frame loop | The new refusal; "does not claim Modelica event iteration" |
| `docs/architecture.md` | The pipeline: build once, tick many | The sentence that the runtime does not iterate for `Pre` |
| `docs/state-compatibility.md` | Capture, parse and restore; Wire revision and integrity | "another HostTick transition, not event iteration"; the report section |
| `docs/replay-record.md` | Wire grammar; Bounds and deterministic first cause | The transient list in the wire order, if question 4 is answered yes |
| `docs/facade-contracts.md` | Other contract descriptors; Canonical bytes and comparison; Complete-frame execution | The execution-profile descriptor's summary line; the label row, by question 7 |
| `docs/product-contract.md` | Requirements PC-006, PC-033, PC-034; Evidence context; Change record | "one emit pass followed by one stateful update", "evaluating once per accepted frame"; a new revision |
| `docs/verification-evidence.md` | opening; Tier-A references — 431 records behind a code-dependency firewall; Pulses on event inputs against OpenModelica; Coverage, stated as a fraction rather than a claim; What this adds up to | The 22 signals stop being profile checks (§10) |
| `docs/compiled-schedule-blob.md` | Versioning | The label, by question 7; checked either way |
| `README.md` | What runs here | "`CDL.Logical.Pre` delays by one host tick, not a Modelica event iteration" |
| `crates/oce-api/contracts/execution-profile.schema.json` | the descriptor | Its description text, and the label by question 7 |

`docs/authority-claims.md` and `.json` are generated and follow. The design notes
[pulse-event-inputs](pulse-event-inputs.md) and [stage-settled-state](stage-settled-state.md) are
history and get a superseded line, not a rewrite.

## 10. Validation plan

**What OpenModelica can show.** Its result file holds a row before and a row after an event, not
each iteration (seen in §13). So held values are compared directly, and iterates through blocks
that record them: an `OnCounter` counts rises, a `TriggeredSampler` captures a value in the pass
it fires, a `Latch` remembers one. The existing pilots work this way.

**Goldens that move.**

| Golden | Rows | Why |
| --- | --- | --- |
| `CDL/Logical/Pre/y.csv` and `pre_u_start_true/y.csv` | Every row where `u` differs from the frame before, or from `pre_u_start` at frame 0 | `Pre` is one iteration: the report is the level, which is `u` |
| `CDL/Discrete/ZeroOrderHold/y.csv` | The two sample-instant rows: `t = 0` from 10 to 20, `t = 1.0` from 20 to 40 | The sample shows at its instant (pilot row D) |
| `CDL/Integers/Change/y.csv` and `up.csv` | Frame 0, from 1 to 0. `down.csv` does not move | Only under question 5's recommendation |
| `generic_time_suppression`, `cooling_only_controller`, `multizone_vav_relief_fan_group` (20 signals) | To be found by the run | The three fixtures with a `Pre` loop |

Each moves with its `reference.csv` and provenance record. The standalone goldens of `Edge`,
`FallingEdge`, `Logical.Change`, `Latch`, `Toggle`, `OnCounter`, the triggered samplers, the
timers, `UnitDelay`, `Sampler`, `FirstOrderHold` and the two reset classes are expected to stay
byte-identical, because the report at a frame equals today's single-pass value for each; that is
an expectation from reading, not a run.

**Tests that move**, found by a text search and not by running: the `ZeroOrderHold` unit test
(`crates/oce-blocks/src/discrete_tests.rs:80`), its feedthrough test
(`crates/oce-graph/src/tests/feedthrough_stateful.rs`), `pre_emits_prior_then_latches_current`
(`crates/oce-blocks/src/tests/sources_and_logical.rs:105`), the vocabulary agreement cases for
`ZeroOrderHold`, `Pre` and, under question 5, `Integers.Change`
(`crates/leverage/oce-vocab/tests/vocabulary/engine_agreement/`), `per_block_discrete.rs` in
`oce-conformance`, and every test of the event plan, the shadow step and `settled.rs`, which are
deleted with them. `crates/oce-api/tests/settled_event_state.rs` is rewritten for the new meaning
of the stored words. The list is a starting point for slice 13, not a census.

| Other evidence | Source | Slice 13 |
| --- | --- | --- |
| The thirteen pulse-event pilot runs and their tables | Committed | Must stay equal, with no re-bless (§2) |
| `DVG-000003`, `006`, `007`, `009`, `012` | Their OpenModelica tables are already committed with the register | The engine must now equal them; the entries resolve and keep the earlier engine tables |
| `DVG-000004`, `005`, `011`, `016` | Committed | Unchanged: they are `EVT-SNAP`, slice 14 |
| `DVG-000013`, `DVG-000010` | Committed | Unchanged: a convention, and Tier 3 |
| The three G36 fixtures above | Tier-A goldens labelled HostTick v1 profile checks | Each is checked against a new OpenModelica run of the pinned `Generic.TimeSuppression`, `CoolingOnly.Controller` and `ReliefFanGroup` with the fixture's inputs held at the frame instants. No such run exists today. After it, the 22 signals (with the two of `Pre`) are source-semantics checks |
| `member_list_interface` | No golden | Loads and runs; nothing to re-bless |
| The other 43 G36 fixtures | Goldens | Expected to stay byte-identical, by the script of §7 and not by a run: none holds a `Pre` or a `ZeroOrderHold`, and none lets a pulse or sample reach an input that reads it for its duration, a consumer's data input or another edge detector. Two to watch: `multizone_vav_supply_fan`, where a `SampleTrigger` reaches `PIDWithReset.u_s` through a `Latch` and a `FirstOrderHold`; and frame 0 of `multizone_vav_freeze_protection`, whose edge detectors would report differently under question 5 if one starts off its `pre_u_start`. Any difference is checked against an OpenModelica run before a golden moves |
| The 3 `AHU-0004` fixtures of this repository and 60 Library documents | Pulse-averaging counters | **Not re-blessed.** Replaced from the migrated Library after open-control-library#260 |

**Synthetic models the corpus lacks.** Each is a Modelica pilot over the pinned Buildings classes
with a committed OpenModelica table, a CXF document, and an engine test; each runs in the
determinism matrix. The five pilots of §13 are the first drafts of the rows marked §13.

| Model | Shows |
| --- | --- |
| A set-reset pair from two `Nor` and two `Pre` | A loop that settles for three input pairs and alternates for `s = r = 0` after `s = r = 1`: the refusal is per frame, and the frame after it with other inputs equals a run that never saw the refused frame |
| `Pre -> Not -> Pre` (§13) | OpenModelica stops after 20 iterations; the engine loads, lists the loop, and refuses every frame with state untouched (compared word for word before and after) |
| `Change(x)` to a boundary output, with `Not`, `BooleanToReal` and `BooleanToInteger` of it | A pulse that fires and clears inside one frame, in each type; the report table of §5 |
| `OnCounter(trigger = Or(Change(a), Pre(Pre(Change(a)))))` (§13) | A count that moves twice in one instant, and a loop-free chain that takes exactly `R + 2 = 5` passes (simulator) |
| `And(Latch(u = Change(x)).y, Change(x))` into an `OnCounter` (§13) | A firing is visible in its own pass |
| A single `TrueFalseHold`, a single `Toggle`, a single `Timer`, each fed by a host input | Documents of `R = 1` that settle in three passes: the case the first draft refused |
| A `SampleTrigger` directly into `Timer(t = 0)`, `TrueDelay(delayTime = 0)`, `TrueFalseHold`, `Latch`, `Toggle` (§13) | What latches after a sample (question 6) |
| `Pre`, `Change`, `Edge`, `FallingEdge` of a `SampleTrigger`, each into an `OnCounter`; `Timer`, `TrueDelay` and `FallingEdge` behind the `Pre` (§13) | The release phase behind a stage (question 6). The OpenModelica table needs an unrelated event of each kind after the sample, since the outcome depends on it |
| `ZeroOrderHold`, `Sampler`, `UnitDelay` on a ramp (§13) | Which sample each shows at its instant |
| `Sampler` and `TriggeredSampler` behind `Pre(Toggle(SampleTrigger))` (§13) | A sampled block reads the first pass's input |
| `Integers.Change` on a constant off its `pre_u_start`, with counters on `y` and `up`; `Pre(true)` and `Change(true)` with `pre_u_start = false`, each into a counter (§13) | The first frame (question 5) |
| `IntegratorWithReset` and `PIDWithReset` with a `TriggeredSampler` on the output fired by the same trigger (§13); the same with `y_reset_in` behind a `Pre` of a signal the trigger changes | Which pass a reset shows in and which pass's `y_reset_in` it reads (question 10) |
| `Timer`, `TrueDelay(delayTime = 0)` and `MovingAverage(BooleanToReal(...))` behind `Change(x)` (§13 for the first two) | A pulse read for its duration lasts no time |
| A split routing block (#347) with `Pre` feedback into its other element | Composition with firing groups, once both have landed |

**Engine properties, no oracle needed.**

- Order: the synthetic models run under a second valid schedule (declaration order reversed where
  the graph allows) and give the same bits.
- One more pass: after a settled instant a forced extra pass changes no value and no word.
- Atomic refusal: state, clock, sequence, report and retained diagnostics are bit-identical before
  and after a refused frame, in Reference and Checked, through the facade and the blob, for a loop
  refusal and for a defect refusal forced by a test class that misdeclares its depth.
- Restore: capture after a frame that reported a pulse; the restored engine's `get_output` equals
  the original's; the next frame with unchanged inputs takes one pass and reports the level.
- The registry property of §3, for every stateful class.
- The bound: for every synthetic loop-free document, the passes taken never exceed `R + 2`.
- A snapshot and a blob written by 0.12 are refused by version.
- Hostile input: a ring of the largest admitted number of `Pre` blocks is refused at load by the
  work cap, in time linear in its size; a ring just under the cap loads and refuses its frame
  within the cap.

## 11. Build plan for slice 13

In order; each step is one PR. Steps 2 and 3 are meant to change no frame result. Step 5 waits for
open-control-library#260.

1. **Pilots.** The synthetic Modelica models of §10 and the three G36 sequences, run in the pinned
   OpenModelica image, tables committed with their provenance. No engine change. Questions 5, 6
   and 10 are confirmed or reopened on these tables before step 5.
2. **Trait phases.** `Block` gains the per-pass update and the close beside slice 12's advance;
   `Ctx` carries the phase; each class declares its event-memory words and its depth, and the
   registry property test of §3 runs. The driver still calls the methods once, in today's order.
   Every golden byte-identical.
3. **Load analysis.** Depths, the iterating set, components, `R`, `B`, the work cap and the slot
   set, derived at BUILD and in the blob decoder from one function. The load report lists the
   loops and the bound. The only observable change is the cap's load refusal, which no corpus
   document meets.
4. **State and surfaces.** The report slots, the sampled blocks' new word and the rollback image
   in `RunState`; the report section in the snapshot; the transient accessor and the replay field
   if question 4 says so; the label if question 7 says so. Every report still equals the held
   value, because nothing iterates yet. **This step moves snapshot and replay bytes**, so it
   carries the rule 10 version bump and the refusal test of a previous-layout artefact unless an
   earlier 0.13.0 slice has made them. Snapshot and replay fixtures re-blessed for the layout.
5. **The switch.** The driver iterates; every class moves to per-pass `when` semantics; the event
   plan, the shadow pass and `settled.rs` are deleted; the typed refusal; warnings once per block.
   Re-bless the goldens of §10 against step 1's tables; resolve the five register entries; rewrite
   the passages of §9 that would otherwise be false, with the **Breaking (API)** and
   **Breaking (format)** fragments and their migration notes. Benchmark before and after, and fix
   the two constants.
6. **Evidence pages.** `docs/verification-evidence.md`, `docs/cdl-coverage.md` and the product
   contract revision, where step 5 left them true but thin.
7. **Library fixtures.** Replace the three `AHU-0004` fixtures from the migrated Library.

Step 5 is the large one and cannot be split by class: a model that mixes a converted class with
an unconverted one would run under a rule nobody defined, and there is no compatibility mode to
hide a half-converted engine behind.

## 12. Owner questions

| # | Question | Recommendation |
| --- | --- | --- |
| 1 | The iteration bound: derived from the document (`R + 2` over the strongly connected components, an event loop counted `L` times its depth sum, with a work cap refused at load), or one flat number as OpenModelica has (20)? | Derived (§3). A loop-free document can then never be refused, and the work of a frame is known and capped at load. |
| 2 | A loop that provably cannot settle: a finding on the load report, or a load refusal? The analysis must follow the pass map from reachable memory, and it covers none of the four corpus loops. | A finding, if built at all; the frame refusal stays the one refusal (§3). |
| 3 | Reference execution is atomic for every refusal, at the price of a second copy of the state (about 37 kB for the largest G36 document, under 5 kB for 43 of 46). Always, or with an in-place option for small targets? | Always, no option. If an option is wanted, its refusal is a distinct error that says the frame was partly applied (§3). |
| 4 | Does the receipt (and so the replay record) list which outputs reported a transient, with their held values, beside the report? | Yes (§6). |
| 5 | First frame: do the initialisation values stand in for the previous frame's level? That hides a `Change` block's initialisation pulse from the host at frame 0, against a literal reading of the pulse ruling, and moves the `Integers.Change` `y` and `up` goldens at frame 0. The alternative shows the pulse and reports a `Pre` as its `pre_u_start` at frame 0. | Yes (§5). OpenModelica's result at the start shows the pulse false and the `Pre` at its input (§13). |
| 6 | The release phase: after a sample's instant, is the sample false, is every stage behind it at rest, and did nothing fire as they fell? Then `TrueDelay(delayTime = 0)` and `Timer(t = 0).passed` fed directly by a `SampleTrigger` **latch true for good**, as in OpenModelica, where today the engine clears them a frame later. The alternative keeps today's reading for blocks that read a duration: the sample is a level that falls at the next frame. Behind a stage OpenModelica is not consistent, so there the engine sets the rule. | Yes (§2). Blocked on nothing for direct readers, where every pilot agrees. For stages behind a sample, step 1's tables are recorded as a convention, not an oracle. |
| 7 | The profile label, apart from its revision number, which stays 1: keep `HostTick-v1`, or rename it at revision 1? | Rename (§6). Kept, a 0.12 against 0.13 mismatch reads `Build`, and an old stamp names two semantics. |
| 8 | Where the loop budget `L` lives: an engine constant, or a build option carried in the blob (and so in the content id)? | A constant, 8, with the work cap (§3). No blob or snapshot byte, and no restore under a different `L`. A blob field can be added when a real document needs a larger one. |
| 9 | A refusal in a document with no event loop is an engine defect. Same typed error and guarantee as a loop's refusal, or its own? | The same error and the same guarantee (the frame did not happen), with a field that says no event loop is involved (§3). |
| 10 | A reset's new value shows one pass after the trigger, as OpenModelica shows it (§13, row G), so `y_reset_in` and `trigger` stop feeding through `IntegratorWithReset` and `PIDWithReset`. Held values do not change; a `when` that reads the output on the same trigger sees the value before the reset, and a loop through `y_reset_in` becomes legal. | Yes, in slice 13 (§3 and §8), subject to step 1's `PIDWithReset` table. |

## 13. OpenModelica pilots run for this note

Run on 2026-12-17 in the image the repository's evidence scripts pin
(`openmodelica/openmodelica@sha256:79ddca5f56265f2b5811140589eccd809f7522ec5c553ae631ef606eeb8f9864`,
`omc` 1.25.1), with Buildings at `a131864e` and the Standard Library at `7a4bf7de`, both checked
by tree hash, with the container flags of `tools/openmodelica-event-reference/events/regenerate.sh`
(no network, libraries read-only). Settings: cvode, tolerance `1e-6`, 0 to 10 s, 40 intervals,
CSV, `-emit_protected -lv=LOG_EVENTS_V`. The models are in the pull request's description, not in
the tree. `s2` is a `SampleTrigger` of period 2 s; `x` is a Boolean pulse that changes at 0.75,
2.25, 3.75 s and so on.

| Row | Wiring | Observed |
| --- | --- | --- |
| A | `s2` into `Timer(t = 0)`, `TrueDelay(delayTime = 0)`, `TrueFalseHold(0.25, 0.25)`, `Latch.u`, `Toggle.u`; `Not(s2)` into a `TriggeredSampler` | `Timer.passed` true throughout and `y` 0; `TrueDelay.y` true from the first sample on, never cleared, including across unrelated events at every half second; `TrueFalseHold.y` true at 2 s and false at 2.25 s; latch set; toggle alternates per sample; the sampler never samples |
| B | `Change(x)` into `Timer(t = 0)` and `TrueDelay(delayTime = 0)`, a `Latch` on each output | After each change `passed` and `y` are false; the latch on the `TrueDelay` is set at the first change, so the output was true inside the instant. (`passed` starts true by its initial equation, so its latch shows nothing) |
| C | `Pre(s2)`, `Change(s2)`, `Edge(s2)`, `FallingEdge(s2)`, each into an `OnCounter`; `Timer(t = 0)`, `TrueDelay(delayTime = 0)`, and `FallingEdge` with a counter, behind `Pre(s2)`; five runs, with the next unrelated event a hold expiry, a sample or a zero crossing | Counters: one per sample behind `Pre`, `Change` and `Edge`; none behind `FallingEdge(s2)`; none behind `FallingEdge(Pre(s2))` in the four runs that had one. `Pre(s2).y` stays true after the sample until a later result row, from a nanosecond to half a second later depending on the run, and `Change(s2).y` and `FallingEdge(s2).y` read true in the row before one such event. `TrueDelay` behind the `Pre`: latched true in all four runs that had one. `Timer.passed` behind the `Pre`: cleared in one run of three (at a `TrueFalseHold` expiry 0.25 s after the sample), not cleared in the other two |
| D | `ZeroOrderHold`, `Sampler`, `UnitDelay`, period 2 s, on `10 + 10 t` | At 2 s after the event: hold 30, sampler 30, unit delay 10. At 4 s: 50, 50, 30 |
| E | `Toggle(s2)` into `Pre`, both converted to Real; `Sampler` on each; `ZeroOrderHold` on the toggle; `TriggeredSampler(u = Pre(toggle), trigger = s2)` | At each sample the sampler on the toggle holds the new value, the two samplers behind the `Pre` hold the value from before the instant, and the hold shows the new value |
| F | `Integers.Change` on a constant 3, `pre_u_start = 0`, counters on `y` and `up`; `Pre` and `Change` of constant true, `pre_u_start = false`, a counter on each | The log shows `ich.y`, `ich.up` and the `Change` going from true to false during initialisation; every result row at 0 s has them false and both `Change` counters at 0. `Pre.y` is true in every row at 0 s and its counter is 1 |
| G | `IntegratorWithReset(u = 0, y_start = 5)`, `y_reset_in = 1`, `trigger = Change(x)`; a `TriggeredSampler` on its output with the same trigger | After the first change the integrator is 1 and the sampler holds 5. After the second, both are 1 |
| H | `And(Latch(u = Change(x)).y, Change(x))` into a counter | Counts 1 at the first change and 1 more at each later one |
| I | `Or(Change(x), Pre(Pre(Change(x))))` into a counter | Counts 2 per change |
| J | `Pre -> Not -> Pre` | "Simulation terminated due to too many, i.e. 20, event iterations", at initialisation; the message names the runtime flag `-mei` |

Row C is why question 6 calls the rule behind a stage a convention. Under the release phase of §2
the engine gives: counters as observed; `Pre(s2)` false when the instant closes; `TrueDelay` and
`Timer.passed` behind it latched; nothing behind `FallingEdge(Pre(s2))`. That matches every
observation of row C except the one run in which the `Timer` cleared, and except that upstream
keeps the stage's output at its event value for a while first. The simulator also ran the
alternative in which only the first release pass is silent and later falls fire normally: it
clears both the `Timer` and the `TrueDelay` and counts the falling edge, which no run showed for
the last two.

## 14. Not verified

- No engine run was made. The corpus figures are a script's and the state sizes are read from
  committed blob summaries (46 of the 47 fixtures have one); the connector count per document is
  the script's count of block outputs, not the engine's arena length.
- The pilots of §13 are single runs on one OpenModelica version and one architecture, read by
  eye from the result files, and are not committed. Why row C differs between runs was not
  established.
- That OpenModelica applies a reinitialisation at the end of the iteration (row G) is one
  observation. `PIDWithReset` was not run. The Modelica specification's wording on `reinit` was
  not read.
- The depths of §3 are those of the simulator's literal ports under a three-valued abstraction of
  time, not of engine code. `Proof` is a sum along its wiring, not enumerated;
  `VariablePulse` was enumerated with its cycle output reduced to a Boolean; `TimerAccumulating`
  is by analogy with `Timer`. The engine's present `Proof`,
  `VariablePulse` and `Toggle` were not read for how they would be re-expressed per pass.
- The pass counts of the four corpus event loops are the first draft's hand traces and were not
  repeated with literal ports.
- The standalone goldens expected not to move, and the 43 G36 fixtures, are expectations from
  reading. The list of tests that move is a text search.
- The two constants (`L = 8`, the cap `2^20`) are proposals without a benchmark.
- The convergence analysis of question 2 was run only on the set-reset pair.
- Slice 12's note was read on its draft branch and may change.
- The count of about 85 files that name HostTick is a text search, not a review of each.
