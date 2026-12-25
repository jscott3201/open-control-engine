# Event iteration at an instant, and what the host sees of a pulse

**Design note for [#1161](https://github.com/jscott3201/open-control-engine/issues/1161), slice 8
of the core correctness pass begun for 0.13.0; the build ships in a later release, with its
switch (E8).** It designs rows `EVT-ITERATE`, `ITERATION-BOUND` and
`PULSE-FRAME` of the [CDL semantics audit](cdl-semantics-audit.md); the build is slice 13
([#1166](https://github.com/jscott3201/open-control-engine/issues/1166)). Read at `development`
`8e795e34`. This note changes no code, golden or published claim; the
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until
slice 13 lands. It is the decided design: the build plan is §11.

## Decisions

Every question this note raised is decided. The records are two comments on
[#1161](https://github.com/jscott3201/open-control-engine/issues/1161), both dated 2026-12-17:
[the sample ruling](https://github.com/jscott3201/open-control-engine/issues/1161#issuecomment-7824499513)
and
[the four owner decisions with the five lead settlements](https://github.com/jscott3201/open-control-engine/issues/1161#issuecomment-7825372256).
§12 keeps each alternative not chosen, with what decided it.

| # | Decision | By | Where |
| --- | --- | --- | --- |
| D1 | **A sample is true in the first event iteration only**, as the Modelica specification has it, so its fall is an ordinary change inside the instant. The pinned OpenModelica image advances from 1.25.1 to a release with that behaviour (1.27.1) and the event tables are taken again, under [#1187](https://github.com/jscott3201/open-control-engine/issues/1187); every moved row is reported before a re-bless. | Owner | §2, §10, §11 |
| D2 | **Transients.** The frame receipt lists each boundary output that reported a transient, with the level it holds, and the replay record gains that field per frame. The report rule covers Integer and Real outputs as well as Boolean. | Owner | §5, §6 |
| D3 | **First frame.** The initialisation values stand in for the previous level: a `Change` whose input starts off its initial value reads false at frame 0, and a `Pre` whose input starts true reads true. This qualifies the pulse ruling at frame 0 only. | Owner | §2, §5 |
| D4 | **Profile label.** `HostTick-v1` is renamed `EventSettled-v1`. The revision stays 1. The rename lands with the switch (step E8), so no release carries the new label with single-pass semantics ([#1264](https://github.com/jscott3201/open-control-engine/issues/1264)). | Owner | §6, §11 |
| D5 | **Resets** (`IntegratorWithReset`, `PIDWithReset`, `Ramp`). The reset takes effect at the end of the pass that fires it, as the specification has it. The host is told the held value however the trigger is wired: a reset is not a transient. Checked execution probes every pass, so recovery from a non-finite state is a snapshot restore or a reload, not a reset, and the documentation says so. | Owner | §3, §5, §8 |
| D6 | **The pass bound is derived** from the document (`R + 2`, an event loop budgeted `L` times its depth sum, a work cap refused at load), not a flat number. | Lead | §3 |
| D7 | **No analysis of loops that cannot settle** is built in slice 13. The frame refusal is the one refusal; the finding is a possible follow-up. | Lead | §3 |
| D8 | **Reference execution is always atomic**, as Checked is: a refused frame did not happen. Built as a whole-state copy first; an undo journal if the benchmark says the copy costs too much. No in-place option. | Lead | §3 |
| D9 | **`L = 8` is an engine constant**, carried in no blob or snapshot byte. | Lead | §3 |
| D10 | **A refusal in a document with no event loop** (an engine defect) is the same typed error with the same guarantee, and a field that says no event loop is involved. | Lead | §3 |

Settled before this note, by the owner, and not argued here:

| Ruling | Consequence in this note |
| --- | --- |
| HostTick v1 is replaced in place in the release that lands the switch (E8; first planned for the 0.13.0 bump, moved by [#1264](https://github.com/jscott3201/open-control-engine/issues/1264)). No second profile, no compatibility mode. Formats stay at revision 1 and the engine version separates layouts (AGENTS.md rules 9 and 10). | One evaluator. A snapshot or blob of an earlier release is refused with `EngineVersionMismatch`. |
| `Pre` is one event iteration, not one frame. | §2. |
| A pulse output reads true at frame `k` if it fired at any instant since the previous frame. Blocks inside the sequence see the exact instant. | §5 and §6. |
| A budget exceeded is a typed refusal, never a silent truncation. | §3. |
| Slice 12 (block-wise hold, [#1160](https://github.com/jscott3201/open-control-engine/issues/1160) is its note) lands before slice 13. Slice 13 waits for [open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260) and does not re-bless the 63 affected documents. | §8, §10 and §11. |
| Internal time events between frames are slice 10's note and slice 14's build ([#1167](https://github.com/jscott3201/open-control-engine/issues/1167)). | §8 says what this note fixes for them. |
| Time stays `f64` seconds. | Nothing here compares times. |

## 1. What was read and run

| Source | What |
| --- | --- |
| Public specification | OBC CDL §7.2 and §7.16 as published at obc.lbl.gov on 2026-12-17. §7.16 says computation and communication at an event instant take no time, variables keep their values until explicitly changed, and the graph from inputs to the outputs that directly depend on them is acyclic. §7.6 makes the CDL library the definition of each elementary block. The page says its syntax conforms to a subset of the Modelica Language Specification and its model of computation is consistent with it, cites it as `[Mod23]`, and names "Modelica 3.6" where it refers to a chapter. It does not mention `pre` or event iteration: those come from the block sources and from the language they are written in. Quotations are paraphrased. |
| Modelica Language Specification | Read on 2026-12-17 at specification.modelica.org, version 3.6 (and 3.4, 3.5 and 3.7 for the one operator whose wording changed): §3.7.5, the operators `sample`, `pre`, `edge`, `change` and `reinit`; §8.3.5 and §8.3.5.1, `when`-equations; §8.3.6, `reinit`. Also the specification's issue 2118, "Clarification regarding sample", closed for version 3.5. Nothing else of it was read: not the chapter on events as a whole, and not the clocked operators. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026. Nothing here is a claim about it. |
| Block sources | The vendored Buildings sources (pin `a131864`), equation sections: `Pre`, `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change`, `Latch`, `Toggle`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `UnitDelay`, `Sampler`, `ZeroOrderHold`, `FirstOrderHold`, `Timer`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Hysteresis`, `Integers.Stage`, `SampleTrigger`, `IntegratorWithReset`, and the wiring of the composites `Proof` and `VariablePulse`. |
| Engine code | `oce-graph`: `tick.rs`, `events.rs`, `topo.rs`, `frame.rs`, `frame/candidate.rs`, `RunState` and `MAX_STATE_WORDS` in `lib.rs`, the blob header constants. `oce-blocks`: the `Block` trait, `settled.rs`, `Pre`, `Edge` and `SampleTrigger` in `logical.rs`, `logical_latch.rs`, `integers_edge.rs`, `Sampler` and `ZeroOrderHold` in `discrete_sampled.rs`, the feedthrough declarations of the event consumers. `oce-api`: `get_output`, `watch`, `CompletedFrame`, the snapshot codec's fields, the replay record's accessors, the compatibility descriptor. |
| Block-wise hold | The slice 12 note at `dee648f2`, the head of its branch (GitHub #1172). Its §1 is the shared contract this note adopts (§2); §8 lists the one point still open between the two notes. |
| Committed evidence | The OpenModelica tables under `crates/oce-conformance/tests/fixtures/open_modelica/`, among them the two reset pilots of `tools/openmodelica-event-reference/events/` (`IntegratorWithResetPilot`, `PIDWithResetPilot`), and the divergence rows of [verification evidence](../verification-evidence.md) that concern a sample. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/`, by a throwaway script, and the 46 committed blob summaries under `crates/oce-api/tests/fixtures/blob_summary/` for state sizes (§7). |
| Pass simulator | A throwaway Python model of the pass of §2 over literal ports of the vendored equations, with time abstracted to "hold expired or not". It gave the depths of §3, two loop-free documents that need more passes than a simpler bound allows, the loop cases of §3, and a sample's fall under the specification and under the 1.25.1 behaviour (§2). Not committed. |
| OpenModelica | Runs made for this note in two images (§13): 26 in the image the repository's evidence pins (`omc` 1.25.1), eight models under cvode, dassl and euler and two traced runs; and 21 in a 1.27.1 image pinned by digest for this note only, seven models under the three solvers. The tables are not committed evidence; #1187 and step 1 of §11 commit them with provenance. |
| Upstream records | OpenModelica issues 14472 and 12742 and pull request 15026, read through the GitHub API on 2026-12-17, with the position of the fix's merge commit against three release tags; the Modelica specification's issue 3847 by title only. |

No engine run was made. A statement about what a Modelica tool does rests on the block sources, on
the specification text named above, on the committed OpenModelica tables, or on §13, and says
which.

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

### The contract shared with the block-wise hold note

§1 of the block-wise hold note (`docs/design/block-wise-hold.md` on the branch of GitHub #1172,
not yet on `development`) is the one definition, for both notes, of
five terms (instant, interval state, event memory, held value, held word), of the four operations
of a block at an instant (advance, emit, update, commit) and of three rules (interval state is
advanced once per instant; a reinitialisation replaces the advanced state in the pass where it
fires; commit stores held values). This note uses them as defined there and does not restate
them. It adds three terms of its own:

| Term | Meaning |
| --- | --- |
| Pass | One emit of the schedule at the instant followed by one update. Time does not advance between passes. |
| Settled | An update changed no settle word of any block, in a pass in which no sample was active. Settle words are a subset of event memory chosen so that no event-memory word changes without one of them changing (§3), so this is the same condition as every event-memory word being unchanged. |
| Transient | A value a connector took in a pass of an instant and no longer had when the instant was committed (§5). |

**Commit** is per instant, and the frame is **delivered** once.

### The phases of an instant, and the frame around them

A frame call works on the run state with a way back (§3): every phase below writes that working
state, and nothing reaches the host until the frame is delivered.

| Phase | Runs | What happens |
| --- | --- | --- |
| A. Advance | once per instant | Each block with interval state advances it over `(t_prev, t]` from its held words. Slice 12's advance, unchanged: it reads no connector, and it is skipped at the first instant. |
| B. Initial | first instant only | One initialisation pass with `Ctx::is_initial` set and no sample active, then passes until settled. |
| C. Event | until settled | Passes at this instant. A sample that falls on the instant is active **in the first pass only** (below). |
| D. Commit | once per instant | Each block with interval state stores the held values of its inputs for the next advance; sample indices and the instant's time are written. The working state is now at rest at `t`. |
| Deliver | once per frame call | After the last instant: the report of §5 is taken, warnings are delivered, the accepted sequence advances, and the way back is dropped. |

Before slice 14 a frame call has one instant. From slice 14 it runs A to D at each internal
instant and then at the frame time, so the advance after an internal instant starts from that
instant's held words and a sample it reached does not fire again (§8).

A **pass** is:

1. *Emit.* Every scheduled firing in the frozen order. A block computes every variable its source
   defines from this pass's inputs and from event memory as the previous pass left it: its `when`
   conditions, the body of a `when` whose condition is true now and was false in memory, and its
   outputs. **A firing is visible in the pass that fires it** on every output the assigned
   variable reaches. `And(Latch(u = Change(x)).y, Change(x))` is true in the first pass after `x`
   changes, as it is in OpenModelica under every solver tried (§13, row H). The feedthrough
   declarations already say so for the consumers read (`Latch`, `Toggle`, `OnCounter`,
   `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`).
2. *Update.* Every block with event memory, in the same order, stores this pass's values as the
   next pass's `pre`: its inputs, its conditions and the variables it assigned. A reinitialisation
   is written here (the shared contract's rule 2). An input whose value does not reach the output
   in the same pass is read here: `Pre.u` always, and the `u` of `ZeroOrderHold` and
   `FirstOrderHold` at every instant after the first (§3 has the first instant).

This is the specification's event iteration (§3.7.5, under `pre`): after the equations are
evaluated at an event instant, a new event follows while some `pre(v)` differs from `v`, and
integration restarts when they are all equal. A `when` body runs when its condition is true and
its `pre` is false (§8.3.5.1 writes it as `edge(b)`).

The instant is **settled** when an update leaves every event-memory word bit-for-bit as it found
it, in a pass with no sample active. The driver makes that comparison itself, around each block's
update, over the words the class declares for it (§3), so no block decides convergence and no
tolerance is involved. Integer and Boolean words compare as integers, Real words by their bit
pattern: `+0.0` and `-0.0` are different values here and in the report of §5, and so are two NaNs
with different payloads.

Why that is a fixed point: the values `V(p)` a pass emits are a function of the host inputs, the
time, the sample flag, the interval state and the event memory `M(p-1)`, and
`M(p) = G(M(p-1), V(p))`. A pass writes interval state only to apply a reinitialisation, and a
pass in which one fires also changes the block's previous-trigger word, so it is never the
settled pass (the hold note says the same). So `M(p) = M(p-1)` with no sample active gives
`V(p+1) = V(p)` and `M(p+1) = M(p)`: one more pass would reproduce every bit.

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

**Checked execution probes each pass.** The shared contract probes the outputs at emit, as
today, and the stored words at commit. With several passes the emit probe runs in each, so
Checked execution refuses a frame for a non-finite value that exists only in an intermediate
pass. That is decided (D5), and it decides what a reset can recover from: the pass that fires a
reset still emits the value from before it, so a non-finite state is refused there and firing
the reset does not clear it. Recovery is a snapshot restore or a reload (§8). The numeric fault
receipt names the phase and the pass.

### When a sample falls

`SampleTrigger.mo` is `y = sample(t0, period)`, and `Sampler`, `UnitDelay`, `ZeroOrderHold`,
`FirstOrderHold`, `Sources.Pulse` and `Integers.Sources.TimeTable` use `sample(...)` as a `when`
condition.

**Owner ruling (2026-12-17, recorded on #1161): the engine is to follow the specification.** Slice
13 ([#1166](https://github.com/jscott3201/open-control-engine/issues/1166)) builds that; until its
switch (E8) the engine keeps a sample true through the instant. As ruled, a sample is true in the
first event iteration of its instant only. From the second pass it is false, and that fall is an
ordinary change inside the instant: a `when not u` fires, a `FallingEdge` pulses,
a `Pre` behind the sample rises in pass 2 and falls in pass 3. There is no release phase and no
silent mode; a sample source is a block of depth 1 (§3). The pinned OpenModelica image advances
to a release that has the fix named below, and the event tables are taken again; that is
[#1187](https://github.com/jscott3201/open-control-engine/issues/1187), not this note's build.

The basis of the ruling:

| Source | What it says |
| --- | --- |
| Specification 3.5, 3.6 and 3.7, §3.7.5 | `sample` is true only during the first event iteration at its instants, and false at later iterations of the same event and during continuous integration. Version 3.4 said only that it is false during continuous integration; the specification's issue 2118 settled the first-iteration wording for 3.5. `pre(y)` is the left limit, and a new iteration follows while some `pre(v)` differs from `v`. In 3.7, §8.3.5.1 adds that the start value of `sample` as a `when` condition is false. |
| OpenModelica | Version 1.25.1, which every committed table was taken with until #1187, keeps the sample true through the whole event iteration and lets it fall without an event. That is a defect: OpenModelica issue 14472, "The sample() operator is not implemented correctly by the OMC runtime", filed against 1.25.1 and closed; fixed by its pull request 15026, "Deactivate sample after first event iteration", merged 2026-02-13. The merge commit is an ancestor of the tags `v1.27.0` and `v1.27.2` and not of `v1.26.9` (checked through the GitHub compare API) |
| Dymola, which produced the Buildings reference results | Issue 14472 gives a model with `when not clock`, `clock = sample(0, 0.1)`, and reports that Dymola fires it at 0.1, 0.2 and 0.3 s, at each sample after the start; the expected output there has no firing at the start time (see "The first frame"). OpenModelica issue 12742 is a Buildings validation model that failed against its Dymola reference for this reason. Read in those threads, not run |
| Wolfram System Modeler | Specification issue 3847 reports its output for models of this kind. Read in that thread, not run |
| The CDL class contracts | `Timer`'s documentation defines `passed` as true when `y` exceeds the threshold and false otherwise, and `y` is 0 whenever `u` is false; `TrueDelay` is documented as "Delay a rising edge of the input, but do not delay a falling edge". Fed a `SampleTrigger`, both hold only if the fall acts: under the 1.25.1 behaviour `Timer(t = 0).passed` and `TrueDelay(delayTime = 0).y` stay true for the rest of the run while `u` is false |
| Measured for this note (§13) | The minimal pilots in OpenModelica 1.27.1 give the specification's column below on every row, under cvode, dassl and euler; in 1.25.1 they give the defect's |

What a `SampleTrigger` `s` gives after three sample instants. The first column is the pass
simulator's; the other two are §13, identical at every sample instant and midway between them
and under all three solvers:

| Reader | The specification (simulator) | OpenModelica 1.27.1 | OpenModelica 1.25.1 |
| --- | --- | --- | --- |
| `Latch.u`, `Toggle.u`, `OnCounter.trigger` | set, toggled, counted once per instant | the same | the same |
| `OnCounter(trigger = Not(s))` | counts once per instant, in pass 2 | counts once per instant | never counts |
| `OnCounter(trigger = FallingEdge(s))` | counts once per instant | counts once per instant | never counts |
| `OnCounter(trigger = Change(s))` | counts once per instant (`Change` is true in passes 1 and 2) | counts once per instant | counts once per instant |
| `TriggeredSampler(trigger = Not(s))` | samples at every instant | samples at every instant | never samples |
| `Timer(t = 0).passed` | false after the instant: it rose in pass 1 and `not u` cleared it in pass 2 | false | true for good from the first sample |
| `TrueDelay(delayTime = 0).y` | false after the instant, true inside it | false | true for good |
| `Latch(u = s, clr = Not(s))` | false: set in pass 1, cleared in pass 2 | not run | true (committed table) |
| `Pre(s)` into a counter | counts once per instant | the same | the same |
| `Timer(t = 0).passed` and `TrueDelay(delayTime = 0).y` behind `Pre(s)` | false after the instant | false | true for good |
| `FallingEdge(Pre(s))` into a counter | counts once per instant | counts once per instant | never counts |

**The classes that use `sample(...)` inside a `when` do not depend on the fall.** `Sampler`,
`UnitDelay`, `ZeroOrderHold`, `FirstOrderHold`, `Sources.Pulse` and `Integers.Sources.TimeTable`
each act on the rise of their own sample condition and on nothing else, so each gives the same
result under the defect and under the specification, and pilot rows D and E are the same in both
tool versions. Only `SampleTrigger.y` puts the sample itself on a connector, where a reader can
react to its fall.

**The 1.25.1 results were not a consistent rule either.** In the composite pilot of §13 the
`Timer` behind `Pre(s)` is cleared 0.1 s after every sample under cvode and dassl and never under
euler, where the minimal models never clear it under any solver; `DVG-000010` is the same kind of
symptom. In 1.27.1 the composite model gives one answer under all three solvers.

**What the ruling changes in committed evidence.** No G36 fixture: in the three documents that
hold a `SampleTrigger` the sample reaches only a `Latch.u` and, through an `And`, a `Latch.clr`,
and neither reacts to a fall (the script of §7, and an independent trace recorded on the pull
request). The
committed OpenModelica tables that depend on the fall are expected to change when #1187 takes
them again, and the engine is compared with the new tables, not the present ones:

| Pilot | Columns |
| --- | --- |
| `SampleTriggerPilot` | `tNot` |
| `ClearRisePilot` | the run |
| `LatchClearPilot` | `latD`, `togD` |
| `MixedFallbackPilot` | `togC` (which is `DVG-000012`) and `togD` |
| `InitNegatedPilot` and its off-grid copy | the runs; `DVG-000010` rests on them |
| `InitMixturesPilot` and its off-grid copy | the runs |

The list comes from an independent reading of the committed pilots, recorded on the pull
request, and was not re-derived column by column for this note. `DVG-000010` and
`DVG-000012` are expected to resolve: the first because the tool no longer treats a
reinitialisation and a `when`-only class differently at a sample's fall, the second when the
engine iterates.

*Added 2026-12-25, from #1187's tables:* every column the list names moved but one,
`MixedFallbackPilot`'s `togC`. It did change between two frames: the sample's fall at 0.5 s now turns
the toggle off, where 1.25.1 left it on until `Pre(b)` cleared it at 1 s. Both give 0 from the frame
at 1 s on. So `DVG-000012` waits for the engine and not for a table, and on the new table the fall is
a cause of it beside the `Pre`. A pass model written from this note and the class sources gives the
new tables at every frame, in 160 output columns of the eight runs of the list. With one
instant per frame it differs in five, all by `EVT-SNAP`: `c05`, `t14`, and `timC1`, `timC0` and
`timS` off the grid. So step E8 is expected to close `DVG-000010`'s successor `DVG-000018` but for
that `timS`, and `DVG-000013`'s `togD` as well. The three statements the published profile takes
from the 1.25.1 tables ([Pulses on an event
input](../execution-profile.md#pulses-on-an-event-input): a sample is true through every
iteration, `Not` of a sample never fires, the next instant's previous trigger has the sample
false) are to be replaced by one with E8: a sample is true in the first iteration.

**One difference between the tool versions is not a sample's fall.** In the composite pilot a
`Sampler` of period 2 s reads `BooleanToReal(time >= 4)`. At 4 s OpenModelica 1.25.1 handles two
events, the sample and then the relation, so the sampler takes 0 and shows 1 from 6 s; 1.27.1
handles one, and the sampler takes 1 at 4 s, under all three solvers in both versions. The
specification does not decide between them: §8.5 says there is no guarantee that two different
events occur at the same time instant, and that a model must program its own synchronisation.
The engine has no such choice to make. A frame is one instant, a value the host supplies at a
frame and a sample that falls on it are in the same first pass, and the sampler reads the new
value: that is what the published profile says today (the convention behind `DVG-000013`), it is
what 1.27.1 gives here, and this note does not change it. For #1187 it means a retaken table
can differ from the present one in a column with no fall in it, wherever a table-driven level
and a sample meet at one instant.

**The held value** is the shared contract's: the connector's value once the instant is over, in
which a sample is false. The samples have fallen inside the iteration, so it is simply the
settled value, and the audit's wording ("the values after event iteration at the instant") needs
no refinement. A continuous block behind `BooleanToReal(SampleTrigger)` integrates nothing.

### Equivalence with the settled-value rule where that rule applies today

For an event input whose cone is stateless logic over levels and primitive pulses, **with no
sample in it**:

| Settled-value rule | Iteration |
| --- | --- |
| `w(k-1)`: pulses false, previous levels | The consumer's stored previous trigger, as the previous instant left it |
| `v(k)`: the frame value | Pass 1: edge detectors compare the new input with their memory and are true |
| `s(k)`: pulses false | Pass 2: every edge detector's memory now equals its input, so it is false |
| Fires on `(v and not w(k-1)) or (not v and s)`, the body reading that step's values | Fires in pass 1 on a rise from memory, in pass 2 on a rise from pass 1, the body reading that pass's inputs |

The two agree, firing for firing; that is an argument from the two definitions, not a run (§14).
So the rows of the thirteen pilot runs of
`crates/oce-conformance/tests/open_modelica_pulse_events.rs` that hold no sample stay the oracle
for slice 13, and a difference on them is a defect in the build. For the rows with a sample the
oracle is #1187's new tables: the rule's `s(k)` keeps samples true, which is the 1.25.1
behaviour. What changes besides is everything the rule sent to the rising edge: cones with a
`Pre`, pulses of pulses, and consumers whose data input a pulse reaches.

### The first frame

The settled-value rule's initial frame takes each event input through `i -> w -> s`: the cone at
initialisation, then with pulses and samples false, then with samples true, firing at most once
(owner decision 3 as revised, after two OpenModelica probes). In the terms of this note that is an
initialisation pass, then the initial event iterated to rest with no sample active, then the time
events of the start instant: phase B, then phase C. Specification 3.7 states it for `sample`: the
operator is false during initialisation, and the first event iteration follows initialisation
even when the first sample is at the start time (3.6 has no such sentence). So a sample at the
start instant rises in the first pass of phase C and falls in the second, and a `when not s`
fires at the start as at every later sample. OpenModelica 1.27.1 does that: in §13 the counter on
`Not(s2)` reads 1 after the instant at 0 s. **That one point is contested upstream.** The Dymola
output quoted in OpenModelica issue 14472 has no firing at the start time, and specification
issues 3843 and 3847 argue it. This note's first frame assumes the 3.7 wording and the 1.27.1
behaviour; if upstream settles the other way, the change is confined to whether phase C's first
pass at the first instant counts the sample as rising. Each class's initial
equations stay where they are today, behind `Ctx::is_initial`, which is true in the initialisation
pass only. Pilot rows F of §13 agree under all three solvers: a counter behind `Pre(true)` with
`pre_u_start = false` counts once at the start, and no counter reacts to the initialisation pulse
of a `Change`.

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
| 0 | Stateless classes; `Latch`, `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`; `Hysteresis` and the four comparators with `h > 0`; `Sampler`, `UnitDelay`; `Timer` with `t <= 0`; the continuous classes without a reset | A firing is in the outputs of its own pass, and the next pass finds every stored value equal |
| 1 | `SampleTrigger` | True in pass 1 of its instant and false from pass 2 |
| 1 | `Pre`; `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change` | The output follows the input one pass later, or falls one pass after it rose |
| 1 | `ZeroOrderHold` | `y = pre(ySample)` shows the sample one pass after it is taken |
| 1 | `FirstOrderHold` | `y = pre_uSample + pre(c) * (time - tSample)`: at the sample instant the second pass multiplies the new slope by zero (below) |
| 1 | `Timer` with `t > 0`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `Toggle` | The output is final in the first pass, but a stored `when` condition changes once more: `u and time >= t + pre(entryTime)` is recomputed from the entry time the pass just wrote. `TrueFalseHold` stores `edge(u)` itself as a condition (`TrueFalseHold.mo:52`) |
| 1 | `IntegratorWithReset`, `PIDWithReset`, `Reals.Ramp` | The reset value shows one pass after the trigger, or after `active` rises (below) |
| 2 | `Proof` | A `TrueDelay` into the `Timer` into a `Latch`, or a `TrueDelay` into the `Edge` that clears it |
| 2 | `VariablePulse` | Its internal `Pre` loop (`triSam`, `greThr`, `preBre`) closes in two passes, because the sample it takes makes the difference zero |
| 0 | `Integers.Stage` | By the lemma of its [design note](stage-settled-state.md): it stores its own settled state in one update. That is the engine's port, not a literal one, and step E8 of §11 keeps it |
| 1 | `TrueHoldWithReset` | The engine's own two-input class; no source at the pin. Taken as `TrueFalseHold`'s until its port is written |

A port may store less than the source writes and declare a smaller depth, when it emits the same
values in every pass: `Toggle` and `TrueFalseHold` can drop the stored edge conditions, since a
condition that contains `edge(u)` cannot be true in two passes running. That lowers the pass count
of a frame and is slice 13's to prove per class, as `Integers.Stage`'s note did. `TrueFalseHold`
stays at depth 1 either way, for its expiry condition.

**`FirstOrderHold` has depth 1, and its input is not cut.** That `c * 0` adds nothing holds for a
finite slope only. With `u = +inf` at a sample the new slope is infinite and the second pass
emits `pre_uSample + inf * 0`, a NaN; with a slope of the other sign the product is `-0.0`, which
changes the bits of a zero output. In the simulator
`FirstOrderHold -> GreaterThreshold -> Not -> Pre -> Timer(t > 0)` with `u = +inf` at a sample
settles at pass 5, the hold emitting `1.0` in pass 1 and NaN from pass 2: `R = 3`, `B = 5`. With
the hold at depth 0 and `u` cut it would be `R = 2`, `B = 4`, and a loop-free document would be
refused. The literal port has depth 1 over every combination of `-inf`, `-1`, `-0.0`, `0.0`, `1`,
`inf` and NaN in its memory and its input (9604 cases, compared bitwise). A port that emits the
stored sample itself at a sample instant would keep depth 0 by departing from the source exactly
where the source gives a NaN; this note takes the literal port.

**The sampled holds keep their feedthrough edge, for the first instant.** `Sampler` is `y = u`
in the pass that samples and feeds through at every sample. `ZeroOrderHold` and `FirstOrderHold`
show a new sample only through a `pre`, one pass later, and their sources say that is to break
algebraic loops. But at the first instant both feed the input straight to the output:
`ZeroOrderHold.mo` documents it, `FirstOrderHold.mo` has `pre(pre_uSample) = u` as an initial
equation, and the engine's emit returns the input until the block is initialised
(`crates/oce-blocks/src/discrete_sampled.rs:376-377`). The audit's ruling under `FT-EXTRA` reads
§7.16's acyclic graph of direct dependences to cover the first instant, and keeps such an edge at
every instant so that the schedule does not depend on the frame. This note follows it:

- `ZeroOrderHold.u` and `FirstOrderHold.u` stay declared as feeding through, as they are today
  (`:410`). A loop closed only through one of them, or through a `Sampler`, is refused at load
  as `algebraic-loop`, and `periodic_sampled_feedback_requires_an_explicit_cut_for_initial_feedthrough`
  keeps passing unchanged. That refusal is the feedthrough check's, made before slice 12's
  refusal of continuous loops looks at the graph, so slice 12 never classifies such a loop.
- In the pass model the edge is used in one pass only: the initialisation pass of phase B emits
  `y = u`, with `u`'s producer scheduled first. In every later pass, at the first instant and
  after, the emit reads stored words only and `u` is read in the update of the pass that samples.
- The bound is unaffected. The edge is in the graph of §3 either way, the depth stays 1 (in the
  initialisation pass the output is final at once, which the lemma allows), and since no cycle
  can pass through a hold there is never an event loop through one to budget.

**The registry property test checks exactly the lemma.** For every class and its declared `s`:
from memory reached by an arbitrary sequence of earlier passes, hold the inputs for `s + 3` passes,
once with no sample active and once with the block's sample active in the first of them and in
no other, as the driver presents it, and require identical outputs from pass `s + 1` on and no event-memory change after the update of
pass `s + 1`. Real inputs and Real memory are drawn from a set that includes both infinities, NaN
and both zeros, and every comparison is bitwise. A class that fails is given its true depth or is
fixed.

**A reset shows one pass after its trigger.** Specification §8.3.6: `reinit(x, expr)` evaluates
`expr` and assigns it to `x` at the end of the current event iteration step, after all other
evaluations of the model and before `x` is copied to `pre(x)`. OpenModelica does that: in the
code it generates for the pilot the `reinit` is the last but one of the 145 equations its
`functionDAE` calls and sets the flag that asks for another iteration, and in pilot row G a
`TriggeredSampler` fired by the trigger that resets an `IntegratorWithReset` captures the value
from before the reset, under all three solvers. The committed tables of `IntegratorWithResetPilot`
and `PIDWithResetPilot` show the other half: the row kept at a reset frame has `y` at the reset
value. The engine today emits the reset value in the frame's single pass and declares
`y_reset_in` and `trigger` as feeding through (`crates/oce-blocks/src/reals_integrator.rs:99-101`).
Under iteration the update of the firing pass writes the state and the next pass emits it; the two
inputs stop feeding through. The held value is unchanged. `PIDWithReset` has no `y_reset_in`: its
reset value is the parameter `y_reset`, and only `trigger` is concerned.

`Reals.Ramp` is the other class with a `reinit` at the pin; `PIDWithReset` resets through the
`IntegratorWithReset` it contains. Its source is `when active then reinit(y_internal, u)` and
`y = if active then y_internal else u`. On a rising `active` the firing pass emits the frozen
`y_internal` and the next pass emits `u`, where the engine today emits `u` at once. `active` and
`u` keep feeding through, as the output equation reads both. This timing is decided for all
three classes (D5); §5 says what the host is told and §8 how it meets slice 12.

### The bound

Build a graph of blocks with an edge for every input a block reads in a pass. A **cut** input has
no edge. There are two kinds: one read only at commit for the next advance
(`IntegratorWithReset.u`, `MovingAverage.u` after slice 12), and `UnitDelay.u`, whose `when` body
is `u_internal = u; y = pre(u_internal)`: it stores this sample for the next one and emits the
one before, in the pass that fires, so its input reaches neither its output at this instant nor
any memory after the first update.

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

| Input | Value | Where it lives |
| --- | --- | --- |
| `L`, traversals of an event loop | 8 | An engine constant. BUILD and the blob decoder derive `B` from the same wiring with the same constant, so no blob or snapshot byte carries it, and a restore cannot meet a different `L` under the same engine version. |
| Settle words of a class | At most 16 | Declared per class and checked by the registry: the words the driver copies and compares around the class's update. |
| Work cap | `B x (blocks + settle words)` over the iterating set (§7), at most `2^20` per phase | An engine constant. A document over it is **refused at load** with a typed error naming the bound, the set and the component that dominates. |

**What a pass costs is counted in words as well as evaluations.** A cap on evaluations alone is
not enough if the settle comparison copies and compares every event-memory word. A
`TriggeredMovingMean` keeps its window as event memory, bounded only by `MAX_STATE_WORDS`
(`2^22`, `crates/oce-graph/src/lib.rs:360`): a window of `2^21` behind 500 `Pre` blocks passed
such a cap and cost about `10^9` word operations a phase. So a class declares **settle words**, at
most 16, with this property: no update changes any event-memory word without changing a settle
word. For every class read here the event memory is a few words and they are the settle words.
`TriggeredMovingMean` adds one: a counter its `when` increments, declared with its index and
count words in place of the window. The registry test checks the property against a comparison
of the whole memory. The cap then counts what a pass does.

**What the cap refuses.** A ring of 65536 `Pre` blocks, the most the reader admits, which would
otherwise be entitled to `8 x 65536` passes over 65536 blocks. And **some documents with no
event loop**: a chain of 724 `Pre` blocks, a shift register,
has `R = 724` and `2 x 724 x 726` word-and-block steps a phase, just over the cap, and is refused
at load although every frame of it would settle. With the cap, the work of a frame is at most
two phases of `2^20` steps at the first frame and one after it, times the instants slice 14's
event budget allows. The largest G36 document needs 3456 evaluations (§7), and at most 17 times
that with its settle words. Both constants are for slice 13's benchmark (step E9) to confirm.

**A document without an event loop is never refused at a frame**, provided every class meets its
declared depth. It can be refused at load, by the cap alone. That proviso is the property test
above; the refusal below is what happens if it fails anyway.

**The flat alternative, not chosen (D6),** is one number of passes for every document, as OpenModelica
has (20, its `-mei` flag). It needs no depth table, no component analysis in BUILD or in the blob
decoder, and no load refusal: the reader's node limit already bounds a phase at `20 x 65536`
evaluations. It would run the whole G36 corpus, whose largest loop-free `B` is 6. Its costs: a
loop-free document can be refused at a frame, and only on the frames where a change travels far
enough. The smallest is a host input into 19 `Pre` blocks in a row into an `OnCounter`: the
change reaches the counter in pass 20, its stored trigger moves in that update, and pass 21
would confirm. Into a boundary output instead, with no memory after the chain, it takes 20
`Pre` blocks. Also, such a refusal cannot be told from an engine
defect; and the 724-stage shift register above is not refused at
load but at its first busy frame.

### The refusal

A phase that has not settled after `B` passes refuses the frame with a typed error. Names are
illustrative:

```text
EventIterationUnsettled { time, phase, passes, bound, block, event_loop }
```

`block` is the lowest block, in declaration order, whose settle words the last update changed;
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

The cost is a second copy of the state and one copy per frame. On the corpus, from the committed
blob summaries: the 46 summarised G36 documents hold 12827 state words in all; three hold a
`MovingAverage` ring and about 4100 words each (33 kB), and the other 43 hold 118 words or fewer.
Connector values add 16 bytes each; the largest document has 256 block output connectors by the
script's count. So the image is about 37 kB for `multizone_vav_relief_fan_group` and under 5 kB
for 43 of the 46. **The legal worst case is far larger:** a document may hold `MAX_STATE_WORDS`,
`2^22` words, so the image is up to 32 MB and Reference execution copies 32 MB every frame,
refused or not. That is linear in a state the load already admitted, but it is every frame. The
25 corpus documents with no event memory and no sample need no image, because they cannot be
refused.

**Decided (D8):** atomic always, with no opt-out, built first as the whole-state copy and
measured in slice 13's benchmark. If the copy costs too much on a large state, the remedy that
keeps the guarantee is an undo journal of the words a frame writes, which for an averaging ring
is a few words a frame. There is no in-place mode.

### A loop that cannot settle

A `Pre -> Not -> Pre` loop loads and refuses every frame, as ruled. OpenModelica stops on it at
initialisation after 20 iterations, its default, under each of the three solvers (§13). The load
report lists every event loop with its members, its depth sum and its share of `B`.

Whether a loop settles depends on the values that enter it and on the memory it starts from, so
the existence of a fixed point proves nothing. A set-reset pair built from two `Nor` and two `Pre`
has fixed points for `s = r = 0`, and from the memory `(0, 0)`, which it reaches after
`s = r = 1`, it alternates for ever (simulator). A sound analysis follows the pass map itself:
start from the initial memory, apply every valuation of the loop's entries to every memory at
rest reached so far, and run the passes until the memory repeats. A repeat that is not a fixed
point is a witness.

Some loops settle and are still refused by any budget: an oscillator gated by a counter that
stops it after `n` turns settles after about `n` traversals, and `n` is a parameter. No `L`
admits them all; OpenModelica's limit of 20 refuses them too. `L` is a constant, 8 (D9).

**No analysis is built in slice 13 (D7).** The frame refusal is the one refusal. What a
follow-up would be, if it earns its place: a finding on the load report, never a load refusal,
for a loop whose members are event delays and stateless Boolean logic and whose entries are
Boolean and at rest during the instant, with at most 16 bits in all. It would cover none of the
four event loops in the G36 corpus, which pass through a `Latch` or a `Timer` and through Real
comparisons. Its codes would be `event-loop-never-settles` (no entry valuation settles from the
initial memory) and `event-loop-may-not-settle` (a reachable memory and valuation that do not,
with the witness). A finding lives in the validator and costs the target nothing; a load refusal
would have to be agreed by the blob decoder, which would then run the analysis on the target.

## 4. Which state changes when

Read from the vendored sources and the engine's doc comments. Slice 12 adds advance and commit to
the `Block` trait and keeps today's `update_state` (`crates/oce-blocks/src/lib.rs:671`) as the
per-pass update; slice 13 adds the loop over emit and update, as the shared contract has it.

| Family | Classes | Every pass (event memory) | Advance and commit |
| --- | --- | --- | --- |
| Stateless | Every algebraic class | Re-evaluated; no state | Nothing |
| Event delay | `Logical.Pre` | The stored input. Emits it, then stores this pass's input | Nothing |
| Edge detectors | `Logical.Edge`, `Logical.FallingEdge`, `Logical.Change`, `Integers.Change` | The previous input | Nothing |
| Sample source | `Logical.Sources.SampleTrigger` | None. True in pass 1 of phase C at one of its instants | The reached index and the flag word, at commit |
| `when` consumers | `Logical.Latch`, `Logical.Toggle`, `Integers.OnCounter`, `Discrete.TriggeredSampler`, `Discrete.TriggeredMax`, `Discrete.TriggeredMovingMean` | The previous value of each condition, and the variable the `when` assigns (output, count, sample, maximum, the mean's window), in the pass that fires | Nothing |
| Continuous with a reset | `Reals.IntegratorWithReset`, `Reals.PIDWithReset`, `Reals.Ramp` | The previous trigger or `active`. The update of the pass in which it rises writes the reinitialised interval state: from that pass's `y_reset_in` (`IntegratorWithReset`), from the parameter `y_reset` (`PIDWithReset`), from that pass's `u` (`Ramp`) | The integral, the filter state: advance. The held words: commit |
| Continuous | `Reals.PID`, `Reals.Derivative`, `Reals.LimitSlewRate`, `Reals.MovingAverage` | Nothing | All state: advance and commit. Never integrated twice at one instant |
| Timers and holds | `Logical.Timer`, `Logical.TrueDelay`, `Logical.TrueFalseHold`, `Logical.TrueHoldWithReset`, `Logical.Proof`, `Logical.VariablePulse` | The previous input and conditions, the entry or expiry time a `when u` assigns, the `passed` or output latch | Nothing accumulates: elapsed time is `time` less a stored instant |
| Accumulating timer | `Logical.TimerAccumulating` | The previous `u` and `reset`, `passed`, and the accumulated total a `when` assigns (`yAcc`; the source has no `reinit`) | The time accumulated over the interval while the held `u` was true: advance. The previous `u` at rest is the held `u`, as slice 12 has it |
| Sampled | `Discrete.Sampler`, `Discrete.UnitDelay` | The `when` fires in pass 1 of a sample instant and reads that pass's input. `Sampler` emits it; `UnitDelay` stores it and emits the one stored at the previous sample. The output does not change in later passes | The sample index: commit |
| Sampled with a delay | `Discrete.ZeroOrderHold`, `Discrete.FirstOrderHold` | Sample in pass 1; the output is a `pre` of what was sampled and shows it in pass 2. `u` is read in the update of the pass that samples; the declared feedthrough edge serves the initialisation pass only (§3) | The sample index: commit |
| Hysteresis | `Reals.Hysteresis`, and `Greater`, `Less`, `GreaterThreshold`, `LessThreshold` with `h > 0` | The previous output | Nothing |
| Stage | `Integers.Stage` | Keeps storing its own settled state in one update | Nothing |
| Time sources | `Sources.Pulse`, `Sources.TimeTable`, `CalendarTime`, `SunRiseSet` | None: functions of time | Whatever they latch today: commit |

Consequences a reader may not expect, all upstream's:

- A sampled block reads its input in the first pass. Behind a `Pre` it samples the value from
  before the instant (pilot row E, every solver).
- `ZeroOrderHold` shows a new sample at the sample instant. Today the engine shows it a frame late
  (`crates/oce-blocks/src/discrete_sampled.rs:340`); pilot row D has it at the instant.
- A converted pulse into a continuous block adds nothing: the held value is false.
- A `Timer` or `TrueDelay` fed a pulse from a `Change` or an `Edge` starts and stops inside the
  instant and reports no time; a `Latch` behind it still catches the moment (pilot row B). Fed a
  sample directly it does the same (§2).

The registry carries four facts per class that the driver uses: its signal kind (today's
`EventSignal`, `crates/oce-blocks/src/settled.rs:32-49`, with `ZeroOrderHold` joining `Pre` as a
delay), its depth, its event-memory word ranges, and its settle words.

Warnings: a block evaluated in several passes may meet its warning condition in any of them, as
a Modelica `assert` would. The frame delivers at most one warning per block and code, from the
first pass that raises it, so the reservation of one record per warning-capable block
(`candidate.rs:176-197`) still holds.

## 5. The pulse report

For a connector `c`, let `h(k)` be its held value after frame `k`. During the frame call the
driver keeps, for each connector that has a slot, a **transient**: the latest value `c` took in a
pass of some instant in `(t(k-1), t(k)]` that it first took in that instant and no longer had when
that instant was committed.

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
| `SampleTrigger` at its instant | false | true, false | false | true |
| `Pre(SampleTrigger)` at the sample's instant | false | false, true, false | false | true |
| A count `1`, then `2`, then `3` in one instant | 1 | 2, 3 | 3 | 3 (level) |
| `And(x, Not(Pre(x)))`, `x` rises | false | true, false | false | true |

**The same rule for Boolean, Integer and Real.** The ruling speaks of a pulse output. Nothing in
the rule is specific to a type, and a conversion of a pulse has to report as the pulse does, so
it applies to all three (D2). The last row shows the cost: an output can report a value that existed only
between two passes because one input arrived a pass before another. That value is what a `when`
downstream would have seen. It is reported only when the level did not move.

**Which connectors need a slot.** One that a pulse, a sample or a delay reaches through any chain
of blocks and uncut inputs: the set the event plan already computes as tainted
(`events.rs:410-466`), with `ZeroOrderHold` added to the delays. Every output connector of a
tainted block gets a slot, because `get_output` and `watch` can read any output connector
(`crates/oce-api/src/observations.rs:175-182`, `crates/oce-api/src/watch.rs:125-146`), not only
boundary outputs.

**A reset is not a transient (D5).** Once a
reset shows one pass after its trigger, an `IntegratorWithReset`, a `PIDWithReset` or a `Ramp`
emits its advanced value in the pass that fires and the reset value from the next. The advanced value is
the left limit of a continuous state, the value from before the event, not a value the iteration
produced. So the `trigger` inputs of `IntegratorWithReset` and `PIDWithReset` and the
`y_reset_in` of `IntegratorWithReset` do not carry the taint, and a reset class is not a source
of it: with nothing else upstream, the output has no slot and the report is the held value,
which after a reset is the reset value. `Ramp.active` is exempt in the same way, although it
feeds through. What a change of `active` puts on the output is `u` or the slew-limited state,
two levels of the same Real signal, and never a pulse; the value that shows for one pass when
`active` rises is the frozen state from before the `reinit`, the same kind of left limit. So
with `active` exempt the host is told the value the output holds: `u` when `active` ends false,
the state, which the `reinit` has just set to `u`, when it ends true. `Ramp.u` carries a taint
like any input.

The case that decides it, from the simulator: the state frozen at 3, `u` a constant 5, the held
output 5. With `active = Pre(a)` and `a` rising, the passes emit 5, 3, 5; with `active` a host
input they emit 3, 5. Were `active` to carry the taint, the first would have a slot and report 3
while the second reported 5. With the exemption both report 5.

The requirement this meets: **the report must not depend on how the trigger was wired.** Take
`IntegratorWithReset(trigger = T, y_reset_in = 0)` reset at every frame. If `trigger` carried the
taint, `T` a `SampleTrigger` would give the output a slot and a report of the integral from
before the reset at every frame, while `T` a host input would give no slot and a report of 0.
With the exemption both report 0. The alternative gives every reset output a slot, so both report the
integral from before the reset whenever the held value did not move; that tells the host a value
the output never holds, on a Real that may drive an actuator, and by the script it raises the
corpus's slots from 147 to 257.

Two things the choice leaves. A connector that has a slot for
another reason and also depends on a reset output (`Add(integrator.y, BooleanToReal(Change(x)))`)
records as its transient whatever the pass showed, the value from before the reset included. And
an integrator reset twice in one instant to two different values does not report the first.

**Cost.**

| Where | Cost |
| --- | --- |
| State, carried by a snapshot | Per slot one word (the last report) and one flag bit: `slots + ceil(slots / 64)` words |
| Run workspace, not state | Per slot two more words and two bits: the value entered in this instant, the transient so far |
| Settle comparison | A scratch region of 16 words, the largest settle-word set (§3); the driver copies a block's settle words before its update and compares after |
| Per pass | Per slot one compare and at most two stores; per settle word one copy and one compare |

On the G36 corpus 147 of 1238 output connectors need a slot, in 7 of 47 documents; the largest,
`multizone_vav_relief_fan_group`, needs 57, which is 58 state words (§7).

**First frame (D3).** There is no `h(-1)`: the values of the initialisation pass stand in for
it. Then a `Pre` whose input is true from the start reports true at frame 0, not its
`pre_u_start`; a sample instant at the start reports true; a negated initialisation pulse reports
its new level; and the initialisation pulse of a `Change` whose input starts different from
`pre_u_start` is **not** shown to the host at frame 0, where today it is. That qualifies the
pulse ruling at frame 0 only, since the pulse did exist at the initial instant. What decided it:
it is the level the block was initialised to, not an event; no `when` reacts to it today or
upstream ([Events on a Boolean input](../execution-profile.md#events-on-a-boolean-input)); and
OpenModelica's result at the start time shows `Integers.Change.y` and `up` false for a constant
input of 3 with `pre_u_start = 0`, and `Pre.y` true (pilot rows F, every solver). §10 lists the
goldens that move.

## 6. What the host surfaces carry

Today `get_output`, `watch` and the receipt's outputs all read the connector arena
(`observations.rs:181`, `watch.rs:142`, `crates/oce-api/src/frame.rs:288`), a snapshot carries
that arena and the state words (`crates/oce-api/src/state_codec.rs:120-134`), and the replay
record carries the receipt's outputs (`crates/oce-api/src/replay.rs:338`).

| Surface | Carries | Notes |
| --- | --- | --- |
| Connector arena (`RunState.values`) | Held values | What the next advance and the next instant read |
| `CompletedFrame::outputs`, `SlotFrame` | The report | One value per boundary output, as ruled |
| `CompletedFrame`, new accessor | The boundary outputs whose report is a transient, each with its held value | D2. A reset is never one (§5) |
| `get_output`, `watch` | The report of the last accepted frame | Latest-state inspection, as today; load, restore and resume can replace it |
| Blob `Executable` outputs | The report, by slot | Same driver |
| State snapshot | Held values, state words, and the last report where it is a transient | Event memory is always at rest in a snapshot |
| Replay record | The report, and the transient list with held values | It captures the receipt; exact replay compares both |

**The receipt and the replay record carry both (D2).** A host that latches a level into a BACnet
present value needs to tell a one-frame report from a level, and without the list that is lost
at the boundary.

**Restore never re-fires.** A pulse is not state. A snapshot is taken between frames, when every
edge detector's memory equals its input and no transient is pending; it carries the last report so
that `get_output` answers after a restore as it did before the capture. The first frame after the
restore starts from memory at rest: with unchanged inputs pass 1 changes nothing, the frame takes
one pass, and its report is the held value. The same holds for a repeated timestamp
(`REPEAT-TIME`): a sample instant already reached does not fire again, because its index is state.

**Layout.** The snapshot gains the report section and `TriggeredMovingMean`'s counter word (§3);
no block that samples itself needs a new word. The event words of `Latch`, `Toggle` and the other consumers keep their place and change meaning
from `w` to the previous value at rest. Neither the blob nor the snapshot carries `B` or `L`
(§3). Format and ABI revisions stay 1. The engine version of the release that lands these changes
is what refuses a snapshot or blob of the release before it (`EngineVersionMismatch`), and the
first slice after a release tag that moves a byte owns the version bump and the test of that
refusal (rule 10).

**The profile's revision and its label** are two things. The blob header's
`EXECUTION_PROFILE` is `1` (`crates/oce-graph/src/blob/mod.rs:180`) and stays 1: rule 9 keeps
every revision number at 1 until 1.0. The **label** is the compatibility descriptor's
`HostTick-v1` (`crates/oce-api/src/compatibility.rs:129`) and the `execution_profile:
"HostTick v1"` that 22 goldens carry. Rule 9 does not decide it; the owner did (D4): the label
becomes `EventSettled-v1`, in the step that switches the driver (E8), never before it.

| Option | Effect |
| --- | --- |
| Keep `HostTick-v1` (not chosen) | No descriptor byte or golden label moves. Two hazards. A 0.12 descriptor against a 0.13 one is reported as a `Build` mismatch, not `ExecutionProfile`: the check compares labels first and they are equal (`compatibility.rs:221-229`), so the one comparison meant to say "different semantics" stays silent. And any record outside the engine stamped "HostTick v1" (a receipt archive, a commissioning report, a Library fixture) then names two semantics, with only an engine version beside it, if that, to tell them apart. Until E8 the engine keeps `HostTick-v1`, and this hazard is accepted for the releases before the switch, whose profile semantics do not change (owner, 2026-12-19, issue [#1264](https://github.com/jscott3201/open-control-engine/issues/1264)). |
| Rename to `EventSettled-v1`, revision still 1 (decided) | The descriptor mismatch reads `ExecutionProfile`, and an old stamp can never be mistaken for the new semantics. Cost: the descriptor bytes, the 22 golden labels and the files that name the profile (about 85 under `crates/` and `tools/` by a text search), inside a release that re-blesses them anyway. The name says the new thing: a frame is settled, not ticked once. |

It is a new name at revision 1, not a second revision, so rule 9 is kept.

## 7. Cost on the G36 corpus

**From a script, not an engine run.** A throwaway script, not committed, read the 47 fixture
documents, joined connections into nets, took each elementary block's class from its type IRI and
followed every connection through every block except the cut inputs of §3. It over-approximates:
it treats every other input as reaching every output, counts the four comparators as having
hysteresis whatever `h` is, uses the literal-port depths of §3 with `SampleTrigger` at depth 1
and ignores conditional removal. No corpus document holds a `Reals.Ramp` by a text search.

| Documents | Count | Passes per frame |
| --- | --- | --- |
| No event memory and no sample | 25 | Always 1 |
| Event memory, but no pulse, sample or delay | 14 | 1 on a quiet frame; up to `B`, which is 2 to 4 here, on a frame where a stored value changes |
| A pulse, a sample or a delay | 8 | Below |

| Document | Blocks | Iterating set | `R` without loops | Event loops (members, depth sum) | `B` | `B` x set |
| --- | --- | --- | --- | --- | --- | --- |
| `multizone_vav_freeze_protection` | 61 | 43 | 4 | 0 | 6 | 258 |
| `multizone_vav_supply_fan` | 67 | 32 | 3 | 0 | 5 | 160 |
| `multizone_vav_supply_temperature` | 63 | 33 | 1 | 0 | 3 | 99 |
| `trim_and_respond_have_hol_false` | 45 | 28 | 1 | 0 | 3 | 84 |
| `generic_time_suppression` | 24 | 20 | 1 | 1 (11 blocks, 3) | 27 | 540 |
| `cooling_only_controller` | 213 | 128 | 4 | 1, the same loop | 27 | 3456 |
| `multizone_vav_relief_fan_group` | 226 | 159 | 1 | 2 (4 blocks each, 2) | 18 | 2862 |
| `member_list_interface` | 2 | 1 | 1 | 0 | 3 | 3 |

`multizone_vav_supply_fan` has `B = 5` because its `FirstOrderHold`, at depth 1, feeds a
`PIDWithReset`.

The **iterating set** is every block downstream of a block with event memory, of a sample source
or of a block that samples itself: the blocks that can emit a different value in a later pass.
The first pass of an instant runs the whole schedule and later passes run the set: 640 of the
corpus's 1208 blocks. Four documents hold a `Pre` (five instances), three hold an edge
detector, three a `SampleTrigger`; none holds a `ZeroOrderHold`.

**What a sample reaches.** In each of the three documents with a `SampleTrigger`
(`multizone_vav_supply_fan`, `multizone_vav_supply_temperature`,
`trim_and_respond_have_hol_false`) the sample feeds a `Latch.u` directly and a `Latch.clr`
through an `And`, and nothing else before a stateful block. Both inputs act on a rise only, so
by this script the ruling of §2 changes no result in these documents.

Across all 47 documents `R` without loops is 0 in 28, 1 in 12, 2 in 4, 3 in 1 and 4 in 2. There
are four event loops, in three documents. The three trim-and-respond documents also hold a ring
through a `UnitDelay`; its `u` is a cut input, so it is not an event loop and needs no budget.

**Pass counts actually taken** are below the bound. A hand trace of the four loops gives four
passes on their worst frame: the expiry travels round and clears its own cause, then the
cleared value travels round and changes nothing. The traces did not store `when` conditions as
the literal ports do, so the literal count may be one higher. They were not repeated.

Against today: a frame costs one schedule pass plus, where the event plan is active, two more
evaluations of each marked logic block on every frame (`tick.rs:397`). Under iteration the 39
documents without a pulse, sample or delay pay one pass on a quiet frame and a few passes over
the iterating set on a frame where an input crosses a stored value. No frame rate was measured;
slice 13 owes a benchmark on the three largest documents before and after, and it settles the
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

**Block-wise hold (slice 12).** Read at `dee648f2`, the head of its branch (GitHub #1172). Its §1 is
adopted by reference (§2 above): the five terms, the four operations and their order, the three
rules, the advance skipped at the first frame and at a zero step (`h = 0`, a repeated time: no
state word changes, the frame's events are evaluated and the commit replaces the held words), the
held value as the value once the instant is over, with a sample false in it, defined without
reference to when the sample falls, `TimerAccumulating`'s previous-`u` word, and the split of the
work (slice 12 adds advance and commit; slice 13 adds the loop over emit and update). That note
carries the same table from its side. Nothing is open between the two; what changes at slice 13:

| Point | Slice 12's note | This note | Status |
| --- | --- | --- | --- |
| Which pass shows a reset's value | The frame's one pass emits the reset value, and `y_reset_in` and `trigger` feed through, as today; `Ramp` emits `u(k)` on a rising `active` in the same way. It labels each of those emit rules the single-pass rule of slice 12 | The update of the firing pass writes the reset value, as the shared rule 2 says, and the next pass emits it; `trigger` and `y_reset_in` stop feeding through; `Ramp` emits its frozen state in the pass where `active` rises (§3) | Decided (D5). The single-pass rule is slice 12's, where a frame has one pass; this note's rule replaces it in slice 13. Held values are the same under both |
| The fall of a sample | Not decided there; its held value does not depend on it | Ruled: the sample falls in the second pass, and there is no release phase (§2) | Closed by the ruling |
| What Checked execution probes | The outputs at emit, as today, and the stored words at commit. With one pass a reset frame emits the reset value and replaces the state, so a non-finite advance is discarded unseen and a host can recover by firing the reset (its question 6, option A) | The same probes, in every pass (D5). The firing pass emits the value from before the reset, so a non-finite advance refuses the frame, and every later one | Decided (D5). Recovery by reset holds in slice 12 and ends with slice 13: from then a non-finite state is cleared by a snapshot restore or a reload, and the published profile says so (§9) |

**Internal time events (slices 10 and 14).** The iteration at one instant is the unit slice 14
calls at each internal instant. This note fixes for it:

- Phases A to D take the working state, the instant's time and the inputs, and leave the working
  state at rest at that time, or return the refusal. The commit is per instant: it writes the
  held words, the sample indices and the instant's time into the working state, which is what the
  next instant's advance reads. Only the delivery touches what the host sees.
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
| `docs/execution-profile.md` | opening paragraphs | Lines 6-8 ("A future profile with different state-transition semantics would require a separate compatibility and snapshot contract") give way to: replaced in place in the release that lands E8, the engine version is the identity |
| | One frame driver, two callers | "evaluates the frozen schedule once" becomes the phases of §2; the refusal list gains the one found during evaluation; the reference driver's rollback image |
| | HostTick v1 | Steps 2 and 3; "no hidden same-time evaluation, event queue processing, rollback, or fixed-point search"; the list of classes that settle their own equations; the sentence that every refusal precedes mutation; the heading and every use of the label, renamed `EventSettled-v1` (D4); a new sentence that a non-finite state is cleared by a restore or a reload, not by a reset (D5) |
| | `CDL.Logical.Pre` | The whole table; the `Pre -> Not -> Pre` paragraph becomes the refusal |
| | Events on a Boolean input | The remedy paragraph: a `Pre` on the path into an event input no longer moves the event a frame later |
| | Pulses on an event input | Replaced by the iteration; the cone, three-value, fallback and frame-0 rows retire; the cost paragraph; the three statements about a sample, by the ruling (§2) |
| | `Integers.Stage` | "the schedule is still evaluated once"; the table's column title |
| | Host observation | "There are no intermediate event-iteration rows"; the advice against repeating a timestamp |
| | Snapshots | Both paragraphs, including "A future same-time event-iteration profile must carry profile identity in the manifest and codec. It must not consume HostTick v1 snapshots as semantically equivalent state": identity is the engine version, and a snapshot of an earlier release is refused by it |
| | Conformance boundary | `DVG-000003`, `006`, `007`, `009`, `012` move to resolved; `DVG-000010`, expected to resolve with the tables of #1187; the "Not compared" paragraph on pulses read for their duration; the closing paragraphs on `Pre` and the Tier-A references |
| `docs/cdl-coverage.md` | `CDL.Logical.Pre` uses HostTick v1 | Rewritten; the heading changes, so links to it move |
| | Atomic block firing refuses some CDL-legal feedback | The delay remedy's wording; a loop through `y_reset_in`, which becomes legal (D5) |
| | What the coverage is evidence *of* | The exclusion of `Pre` from OpenModelica differentials |
| `docs/host-responsibilities.md` | One call is one HostTick transition | Rewritten: one call is one frame, settled; the new refusal and what to do on it |
| | Persist engine state outside the engine | The `Pre` paragraph |
| `docs/complete-frame-contract.md` | Accepted transition and immutable outcome | "no hidden event iteration, convergence test or repeated evaluation to reach a fixed point" |
| | Prevalidation and refusal matrix; Host frame loop | The new refusal; "does not claim Modelica event iteration" |
| `docs/architecture.md` | The pipeline: build once, tick many | The sentence that the runtime does not iterate for `Pre` |
| `docs/state-compatibility.md` | Capture, parse and restore; Wire revision and integrity | "another HostTick transition, not event iteration"; the report section |
| `docs/replay-record.md` | Wire grammar; Bounds and deterministic first cause | The transient list in the wire order (D2); the profile label in the descriptor grammar (D4) |
| `docs/facade-contracts.md` | Other contract descriptors; Canonical bytes and comparison; Complete-frame execution | The execution-profile descriptor's summary line; the label row (D4) |
| `docs/product-contract.md` | Requirements PC-006, PC-033, PC-034; Evidence context; Change record | "one emit pass followed by one stateful update", "evaluating once per accepted frame"; a new revision |
| `docs/verification-evidence.md` | opening; Tier-A references — 431 records behind a code-dependency firewall; Pulses on event inputs against OpenModelica; Coverage, stated as a fraction rather than a claim; What this adds up to | The 22 signals stop being profile checks (§10) |
| `docs/compiled-schedule-blob.md` | Versioning | The label (D4) |
| `README.md` | What runs here | "`CDL.Logical.Pre` delays by one host tick, not a Modelica event iteration" |
| `crates/oce-api/contracts/execution-profile.schema.json` | the descriptor | Its description text, and the label (D4) |

`docs/authority-claims.md` and `.json` are generated and follow. The design notes
[pulse-event-inputs](pulse-event-inputs.md) and [stage-settled-state](stage-settled-state.md) are
history and get a superseded line, not a rewrite.

## 10. Validation plan

**What OpenModelica can show.** Its result file holds a row before and a row after an event, not
each iteration (seen in §13). So held values are compared directly, and iterates through blocks
that record them: an `OnCounter` counts rises, a `TriggeredSampler` captures a value in the pass
it fires, a `Latch` remembers one. The existing pilots work this way. Two disciplines the
pilot step keeps: the run ends off every sample instant, one frame
past the last frame compared, and a frame's row is the last within `1e-6` s of the frame, as
`tools/openmodelica-event-reference/events/canonicalize.py` takes it; and every table is taken
under cvode, dassl and euler, a column that differs between them being recorded as dependent on
the tool and compared with nothing.

**Goldens that move.**

| Golden | Rows | Why |
| --- | --- | --- |
| `CDL/Logical/Pre/y.csv` and `pre_u_start_true/y.csv` | Every row where `u` differs from the frame before, or from `pre_u_start` at frame 0 | `Pre` is one iteration: the report is the level, which is `u` |
| `CDL/Discrete/ZeroOrderHold/y.csv` | The two sample-instant rows: `t = 0` from 10 to 20, `t = 1.0` from 20 to 40 | The sample shows at its instant (pilot row D) |
| `CDL/Integers/Change/y.csv` and `up.csv` | Frame 0, from 1 to 0. `down.csv` does not move | The first frame (D3) |
| `generic_time_suppression`, `cooling_only_controller`, `multizone_vav_relief_fan_group` (20 signals) | To be found by the run | The three fixtures with a `Pre` loop |

Each moves with its `reference.csv` and provenance record.

**Standalone goldens expected to stay byte-identical.** Every one of these is driven by host
levels alone, and its reference is a closed form of the block's source at the frame instants
(`"depends_on_oce_blocks": false` in the provenance records read). The report at a frame is the
held value unless a transient exists, and with level inputs the held value after iteration is
what the source gives at the instant. So a difference found by the build means either that the
port is wrong or that the closed form encoded the single pass, and it is investigated before
anything is re-blessed. These are expectations from reading, not runs.

| Goldens | Expectation | What could falsify it |
| --- | --- | --- |
| `Edge`, `FallingEdge`, `Logical.Change`, `Integers.Change` after frame 0 | Unchanged: the report is the pulse | Nothing known |
| `Latch`, `Toggle`, `OnCounter`, the triggered samplers | Unchanged | Two inputs changing at one frame are both in pass 1, as they are in today's single pass |
| `Timer` (9 files), `TrueDelay` | Unchanged | Nothing known |
| `TimerAccumulating` (6 files, with `latch_reset`) | Unchanged | `reset` and `u` rising at one frame: the source's `when reset` branch has priority over `elsewhen u`, which a literal port keeps |
| `TrueFalseHold`, `TrueHoldWithReset` (2 files each) | Unchanged | `TrueHoldWithReset` has no source at the pin; its port is written in step E8 and its golden is the only statement of what it must do |
| `Proof` (15 files, five scenarios) | Unchanged | The engine's present class was not read; a literal port of the composite iterates its internal `TrueDelay`, `Timer`, `Edge` and `Latch`, and the scenarios with both inputs changing at one frame are where a single pass and the iteration could part |
| `VariablePulse` (12 files) | Unchanged | Its internal loop and its period sampling; the port was not read |
| `Integers.Stage` (20 files) | Unchanged | Step E8 keeps the engine's port, which already stores its settled state |
| `Hysteresis`, and `Greater`, `Less`, `GreaterThreshold`, `LessThreshold` with `h > 0` | Unchanged: depth 0, the first pass's output is final | Nothing known |
| `UnitDelay`, `Sampler`, `FirstOrderHold` | Unchanged for finite inputs | `FirstOrderHold` with a non-finite sample emits NaN at the sample instant under the literal port (§3) |
| `SampleTrigger` | Unchanged: the report at an instant is true | Nothing known |
| `IntegratorWithReset`, `PIDWithReset`, `Ramp` | Unchanged: the held value at a reset frame is the reset value, and a reset is not a transient (§5) | D5: a reset output has no slot of its own |

**Tests that move**, found by a text search and not by running: the `ZeroOrderHold` unit test
(`crates/oce-blocks/src/discrete_tests.rs:80`), its feedthrough test
(`crates/oce-graph/src/tests/feedthrough_stateful.rs`; the sampled-feedback test of that file at
`:223` does not move, §3), `pre_emits_prior_then_latches_current`
(`crates/oce-blocks/src/tests/sources_and_logical.rs:105`), the vocabulary agreement cases for
`ZeroOrderHold`, `Pre` and `Integers.Change`
(`crates/leverage/oce-vocab/tests/vocabulary/engine_agreement/`), `per_block_discrete.rs` in
`oce-conformance`, and every test of the event plan, the shadow step and `settled.rs`, which are
deleted with them. `crates/oce-api/tests/settled_event_state.rs` is rewritten for the new meaning
of the stored words. The list is a starting point for slice 13, not a census.

| Other evidence | Source | Slice 13 |
| --- | --- | --- |
| The thirteen pulse-event pilot runs and their tables, rows without a sample | Committed | Must stay equal, with no re-bless (§2) |
| The same, rows with a `SampleTrigger` | Committed, from OpenModelica 1.25.1 | Taken again by #1187 in an image with the fix. The engine must equal the new tables. The pilots expected to change are listed in §2; the rest are expected to come out as they are |
| `DVG-000003`, `006`, `007`, `009`, `012` | Their OpenModelica tables are already committed with the register | The engine must now equal them, `012` against its new table; the entries resolve and keep the earlier engine tables. `DVG-000006` (`Pre(SampleTrigger)` into a counter) counts once per instant in both tool versions |
| `DVG-000004`, `005`, `011`, `016` | Committed | Unchanged: they are `EVT-SNAP`, slice 14 |
| `DVG-000013` | Committed | Its convention at the instant is the tool's own since 1.27.0, and those two columns are in `DVG-000018` (#1187). Open for `togD` alone, which is expected to come out equal: every instant ends cleared, a snapped one too |
| `DVG-000018` | Committed by #1187, from OpenModelica 1.27.1 | The engine must now equal 30 of its 31 columns. The last, `timS` of `InitNegatedOffGridPilot`, has `EVT-SNAP` as a second cause and waits for slice 14 |
| `DVG-000010` | Committed, from OpenModelica 1.25.1 | Expected to resolve: with the fix the tool fires a `when`-only class and a reinitialisation alike when a negated sample falls, and so does the engine. Confirmed or reopened on #1187's tables. The tool part is confirmed there and the entry is superseded by `DVG-000018` |
| The three G36 fixtures above | Tier-A goldens labelled HostTick v1 profile checks | Each is checked against a new OpenModelica run of the pinned `Generic.TimeSuppression`, `CoolingOnly.Controller` and `ReliefFanGroup` with the fixture's inputs held at the frame instants. No such run exists today. After it, the 22 signals (with the two of `Pre`) are source-semantics checks |
| `member_list_interface` | No golden | Loads and runs; nothing to re-bless |
| The other 43 G36 fixtures | Goldens | Expected to stay byte-identical, by the script of §7 and not by a run: none holds a `Pre` or a `ZeroOrderHold`, and none lets a pulse or sample reach an input that reads it for its duration, a consumer's data input or another edge detector. Two to watch: `multizone_vav_supply_fan`, where a `SampleTrigger` reaches `PIDWithReset.u_s` through a `Latch` and a `FirstOrderHold`; and frame 0 of `multizone_vav_freeze_protection`, whose edge detectors would report differently under question 5 if one starts off its `pre_u_start`. Any difference is checked against an OpenModelica run before a golden moves |
| The 3 `AHU-0004` fixtures of this repository and 60 Library documents | Pulse-averaging counters | **Not re-blessed.** Replaced from the migrated Library after open-control-library#260. Done for this repository by [#1235](https://github.com/jscott3201/open-control-engine/issues/1235), from Library v0.3.1 |

**Synthetic models the corpus lacks.** Each is a Modelica pilot over the pinned Buildings classes
with a committed OpenModelica table, a CXF document, and an engine test; each runs in the
determinism matrix. The eight pilots of §13 are starting points for the rows marked §13.

| Model | Shows |
| --- | --- |
| A set-reset pair from two `Nor` and two `Pre` | A loop that settles for three input pairs and alternates for `s = r = 0` after `s = r = 1`: the refusal is per frame, and the frame after it with other inputs equals a run that never saw the refused frame |
| `Pre -> Not -> Pre` (§13) | OpenModelica stops after 20 iterations; the engine loads, lists the loop, and refuses every frame with state untouched (compared word for word before and after) |
| `Change(x)` to a boundary output, with `Not`, `BooleanToReal` and `BooleanToInteger` of it | A pulse that fires and clears inside one frame, in each type; the report table of §5 |
| `OnCounter(trigger = Or(Change(a), Pre(Pre(Change(a)))))` (§13) | A count that moves twice in one instant, and a loop-free chain that takes exactly `R + 2 = 5` passes (simulator) |
| `And(Latch(u = Change(x)).y, Change(x))` into an `OnCounter` (§13) | A firing is visible in its own pass |
| A single `TrueFalseHold`, a single `Toggle`, a single `Timer`, each fed by a host input | Documents of `R = 1` that settle in three passes, which a bound of two passes would refuse |
| `FirstOrderHold -> GreaterThreshold -> Not -> Pre -> Timer(t > 0)` with a host `u` of `+inf` at a sample, in Reference execution | A loop-free document that takes exactly its five passes, `B = 5`, and emits a NaN in the second |
| A `SampleTrigger` into `Timer(t = 0)`, `TrueDelay(delayTime = 0)`, `Latch`, `Toggle`, and through `Not`, `FallingEdge` and `Change` into counters, with nothing else in the model (§13) | The fall of a sample: the engine against #1187's table |
| `Pre(SampleTrigger)` into a counter, `Timer(t = 0)`, `TrueDelay(delayTime = 0)` and a `FallingEdge` with a counter, with nothing else in the model (§13) | The same behind a `Pre`. `SampleTrigger -> Pre -> FallingEdge -> OnCounter` is the worked bound: depths 1, 1, 1 and 0, so `R = 3` and `B = 5`, and the simulator takes exactly five passes at each sample |
| A `Sampler` on a host level that changes at the frame of a sample | The sampler reads the new value (§2); against #1187's table |
| `Ramp` with `active = Pre(a)` and with `active` a host input, the state frozen off `u` | The report is the held value under both wirings (§5) |
| `ZeroOrderHold`, `Sampler`, `UnitDelay` on a ramp (§13) | Which sample each shows at its instant |
| `Sampler` and `TriggeredSampler` behind `Pre(Toggle(SampleTrigger))` (§13) | A sampled block reads the first pass's input |
| `Integers.Change` on a constant off its `pre_u_start`, with counters on `y` and `up`; `Pre(true)` and `Change(true)` with `pre_u_start = false`, each into a counter (§13) | The first frame (D3) |
| `IntegratorWithReset` and `PIDWithReset` with a `TriggeredSampler` on the output fired by the same trigger (§13 for the first); `Ramp` with a sampler on its output fired by `active`; `IntegratorWithReset` with `y_reset_in` behind a `Pre` of a signal the trigger changes; each with the trigger from a `SampleTrigger` and from a host input, reset at every frame | Which pass a reset shows in, which pass's `y_reset_in` it reads, and that the report is the same however the trigger is wired (D5) |
| `Timer`, `TrueDelay(delayTime = 0)` and `MovingAverage(BooleanToReal(...))` behind `Change(x)` (§13 for the first two) | A pulse read for its duration lasts no time |
| A `TriggeredMovingMean` with a window of one and with a long window, triggered twice in an instant | The settle words: the window is not compared, and no firing is missed |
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
- The registry property of §3, for every stateful class, over non-finite values and both zeros;
  and the settle-word property, against a comparison of the whole event memory.
- The bound: for every synthetic loop-free document, the passes taken never exceed `R + 2`.
- A snapshot and a blob written by the release before the switch are refused by version, and a
  replay record of that release by its descriptor.
- Checked execution with a non-finite integrator state: the frame that fires the reset is
  refused, state bit-identical, and a restore of an earlier snapshot recovers (D5).
- Hostile input: a ring of the largest admitted number of `Pre` blocks, and a loop-free chain of
  724, are refused at load by the work cap, in time linear in their size; a chain of 723 loads
  and settles; a ring just under the cap loads and refuses its frame within the cap; a
  `TriggeredMovingMean` with the largest admitted window behind 500 `Pre` blocks loads and a
  frame of it costs what the cap says.

## 11. Build plan for slice 13

Slice 13 is [#1166](https://github.com/jscott3201/open-control-engine/issues/1166). The steps
below are PR-sized and meant to be cut into sub-issues of it. Steps E3 to E7 change no frame
result. E8 is the switch.

### What it waits for

| Dependency | What it is | Which steps wait |
| --- | --- | --- |
| [#1187](https://github.com/jscott3201/open-control-engine/issues/1187) | The pinned OpenModelica image advances to 1.27.1 and the committed event tables are taken again (D1). A pin advance, owing the `full` proof row; not part of slice 13 | E2 (a pilot table taken in 1.25.1 would record the defect), and through it E8 |
| [#1165](https://github.com/jscott3201/open-control-engine/issues/1165) | The block-wise hold build (slice 12): it adds advance and commit to the block trait and the driver | E3 and everything after it |
| [open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260) | The Library redesigns its eleven pulse-averaging counters. Its design note, then the migration of the routines, cards, vectors and mutants, must be merged and released | E8 (which would otherwise zero those counters) and E10 |

**The interim after the pin advance.** `open_modelica_pulse_events.rs` requires the engine to
equal the committed tables apart from registered differences, and today's engine was made to
equal the 1.25.1 tables (`DVG-000008` was resolved that way). Once #1187 retakes them, the
columns that depend on a sample's fall (§2) disagree with the engine until E8 lands. #1187
therefore either registers those columns as interim differences, each naming E8 as its
resolution, or lands together with E8. Which one is decided on #1187 when the number of columns
is known; the tables are not retaken silently. Decided on 2026-12-25: #1187 registers them as
`DVG-000018`, which names #1166.

**Rules 9 and 10.** Every format stays at revision 1. The first PR after the `v0.12.0` tag that
changed a format's bytes or meaning bumped the workspace to 0.13.0, re-blessed, and added a test
that an artefact of the 0.12 layout is refused with `EngineVersionMismatch`; E5 did it
([#1197](https://github.com/jscott3201/open-control-engine/issues/1197)). 0.13.0 is tagged
without E6, E7 and E8, so the first of them to land after the `v0.13.0` tag bumps the workspace
to the next milestone's version (unless another PR has already bumped it), re-blesses, and adds
a test that an artefact of the 0.13 layout is refused with `EngineVersionMismatch`. Within that
unreleased version, the later layout changes of E6, E7 and E8 change bytes in place and re-bless,
with no further bump: unreleased artefacts have no previous layout to refuse.

### Steps

| Step | What | Crates and files | What proves it | Depends on | Can start |
| --- | --- | --- | --- | --- | --- |
| E1 | **Pilot sources.** The synthetic Modelica models of §10 and the three G36 sequence runs, with their run scripts and the projection, added to the evidence tool. No tables yet | `tools/openmodelica-event-reference/` | The scripts run in the 1.25.1 image and in a 1.27.1 image by digest without a tracked pin change; §13's eight models are the starting point. Docs-or-tools proof row as `proof-row.sh` names it | none | now |
| E2 | **Pilot tables.** The tables of E1 taken in the image #1187 pins, under cvode, dassl and euler, committed with provenance. A column that differs between solvers is recorded as tool-dependent and compared with nothing. D3 and D5 are confirmed on these tables, or reported to the owner before E8 | `tools/openmodelica-event-reference/`, the vendored-evidence paths #1187 names | Tables reproduce from the scripts; three solvers agree per compared column; the rows §13 measured (A, C, E, F, G and `Pre(SampleTrigger)`) reappear | #1187, E1 | after #1187 |
| E3 | **Class declarations.** Each stateful class declares its event-memory words, its settle words (at most 16) and its depth; `Ctx` gains the phase and the sample flag. The driver still calls each method once, in today's order | `oce-blocks` (`lib.rs` and each family module), `oce-graph` (`frame/`) | The two registry property tests of §3 (depth, over non-finite values and both zeros, with and without the sample active; settle words against a whole-memory comparison). Every golden byte-identical | #1165 | after #1165 |
| E4 | **Load analysis.** Depths, the iterating set, components, `R`, `B`, the work cap and the slot set, from one function used by BUILD and by the blob decoder. The load report lists the event loops and the bound | `oce-graph` (`build.rs`, `topo.rs`, `blob/`), `oce-validate`, `oce-diag` (the cap's code) | Unit tests on the synthetic graphs of §3 and §10 (`B` per document, the 723 and 724 chains, the ring at the cap); the corpus figures of §7 as a test over the 47 documents; hostile-input tests linear in size. Goldens byte-identical: the only observable change is the cap's load refusal, which no corpus document meets | E3 | after E3 |
| E5 | **Version bump (rule 10).** The workspace moves to 0.13.0, with the `EngineVersionMismatch` refusal test of a 0.12 blob and snapshot, and the replay record's descriptor grammar accepts any well-formed profile label, so a record of another label reads as a profile mismatch. Done by [#1197](https://github.com/jscott3201/open-control-engine/issues/1197). The profile rename first planned here moved to E8 ([#1264](https://github.com/jscott3201/open-control-engine/issues/1264)): a release before the switch keeps `HostTick-v1` | `Cargo.toml`, `oce-api` (`replay_descriptor.rs`, `tests/engine_0_12_0_artefacts.rs`) | The refusal test of a 0.12 blob and snapshot; a 0.12 descriptor against a 0.13 one reads as a `Build` mismatch | none in this plan | done |
| E6 | **Replay wire change and the receipt (D2).** `CompletedFrame` gains the accessor for the outputs that reported a transient, each with its held level; the replay record gains the per-frame field; exact replay compares it. The list is empty at every frame, since nothing iterates yet. **Breaking (format)** (replay wire) and **Breaking (API)** fragments with migration notes | `oce-api` (`frame.rs`, `frame_slots.rs`, `replay.rs`), `crates/leverage/oce-replay`, `docs/replay-record.md`, `docs/facade-contracts.md` | Replay round-trip and exact-replay tests with a non-empty list injected by a test driver; replay fixtures re-blessed for the layout (the PR says which); a replay record written by the release before it is refused with `CompatibilityMismatch` through the descriptor it carries (its `oce-api-version`, and after E8 its profile label), and the test pins that; workspace version as in "Rules 9 and 10" | E5 (done) | now |
| E7 | **State.** The report slots and `TriggeredMovingMean`'s firing counter in `RunState`; the report section in the snapshot; the rollback image for Reference execution (D8). Every report still equals the held value | `oce-graph` (`lib.rs`, `frame/`, `blob/`), `oce-api` (`state_codec.rs`, `execution_mode.rs`), `oce-blocks` (`TriggeredMovingMean`) | Snapshot round trip, restore and `get_output` after restore; snapshot fixtures re-blessed for the layout (the PR says which); frame goldens byte-identical; the rollback image exercised by an existing refusal (a numeric fault in Reference leaves state bit-identical) | E4, E6 | after E4 |
| E8 | **The switch.** The driver iterates emit and update to rest per instant; every class moves to per-pass `when` semantics, with the reset at the end of the firing pass (D5) and the sample true in the first pass only (D1); the first frame per D3; Checked probes every pass; `EventIterationUnsettled` with the no-loop field (D10); the event plan, the shadow pass and `settled.rs` are deleted; the profile rename (D4): `HostTick-v1` becomes `EventSettled-v1` in the compatibility descriptor, its schema, the replay record's descriptor, the 22 golden labels and the files that name the profile. **Breaking (API)** and **Breaking (format)** fragments with migration notes, including that a non-finite state is cleared by a restore or reload and that a descriptor of an earlier release reads as a profile mismatch | `oce-graph` (`frame/`, `tick.rs`, `events.rs` removed), `oce-blocks` (every stateful family, `settled.rs` removed), `oce-api` (`error.rs`, `engine.rs`, `compatibility.rs`, `contracts/execution-profile.schema.json`), `oce-conformance`, `tools/golden-gen/`, `docs/execution-profile.md`, `docs/replay-record.md` and the rest of §9 | The descriptor test reports `ExecutionProfile` for the old label against the new; the golden labels moved, listed in the PR; the goldens of §10 that move, re-blessed against E2's tables and listed row by row in the PR; the 43 G36 fixtures expected to stay byte-identical, checked; the five register entries resolved or kept as §10 says; the engine-property tests of §10 (order, one more pass, atomic refusal, the bound, restore); the tests §10 names as moving; the engine-owned counter `moving_window_count.jsonld` ([#1235](https://github.com/jscott3201/open-control-engine/issues/1235)) averages pulses, so this step makes its counts 0, and the checks `raised > 0` and `count > 0` in `moving_average_window.rs` have to change with it; `gate.sh` engine row plus the changed crates' suites | E2, E7, #1187, #1165, library#260 merged and released | last |
| E9 | **Benchmark and evidence pages.** Passes per frame and the rollback copy measured on the corpus and on a large state; the constants (`L = 8`, the cap `2^20`, 16 settle words) confirmed or changed; the undo journal built only if the copy costs too much (D8). `docs/verification-evidence.md`, `docs/cdl-coverage.md` and the product contract revision | `oce-graph` benches, `docs/` | The benchmark numbers in the PR; a constant that changes re-runs E4's tests | E8 | after E8 |
| E10 | **Library fixtures.** Replace the three `AHU-0004` fixtures of this repository from the migrated Library | `tools/golden-gen/`, the fixture paths | The three fixtures' goldens regenerated (the PR exists to regenerate them); no other golden moves. Done ahead of E8 by [#1235](https://github.com/jscott3201/open-control-engine/issues/1235): Library v0.3.1 has the migrated rule, with four mutants, and it averages no pulse. The rule is copied again when open-control-library#285 changes its counter | E8, library#260 | done; again after library#285 |

**Not split further.** E8 is the large one and cannot be split by class: a model that mixes a
converted class with an unconverted one would run under a rule nobody defined, and there is no
compatibility mode to hide a half-converted engine behind. `Integers.Stage` keeps its present
port through E8.

**Possible follow-up, not in this slice (D7).** A finding on the load report for an event loop
that provably cannot settle (§3).

## 12. Alternatives not chosen

Each was a question of this note's review and is closed by the decision named (see "Decisions"
at the top).

| Decision | Alternative | What decided against it |
| --- | --- | --- |
| D1 | A sample true through the whole event iteration, falling in a release phase after it: what OpenModelica 1.25.1 does and what the committed tables record | It is a defect of that tool version (OpenModelica issue 14472, fixed in 1.27.0). The specification, Dymola and the CDL class contracts of `Timer` and `TrueDelay` agree on the other reading (§2) |
| D2 | The report alone, with no transient list | A host that latches a level into a present value could not tell a one-frame pulse from a level without knowing the model |
| D2 | The report rule for Boolean outputs only | A pulse converted to a number would report 0 beside a Boolean pulse reporting true, and a count that moved and moved back would not be seen. The price accepted: a Real or Integer output can report a value that existed only between two passes, flagged by the list (§5) |
| D3 | Show the initialisation pulse at frame 0 | The host would read a level the output does not hold on every `Pre` whose input starts true, and OpenModelica's result at the start time shows the other (§13, rows F). The price accepted: the `Integers.Change` `y` and `up` goldens move at frame 0, and the pulse ruling is qualified there |
| D4 | Keep `HostTick-v1` | A 0.12 descriptor against a 0.13 one would be reported as a build mismatch, not a profile mismatch, and a record stamped with the old label would name two semantics (§6). Until E8 the engine keeps `HostTick-v1`, and this hazard is accepted for the releases before the switch (owner, 2026-12-19, issue [#1264](https://github.com/jscott3201/open-control-engine/issues/1264)). Other names considered: `EventIteration-v1`, `SettledFrame-v1` |
| D5 | Keep today's reset timing, the reset value emitted in the pass that fires | A sampler on the same trigger would capture a value upstream does not (§13, row G), and a loop through `y_reset_in` would stay refused |
| D5 | Treat a reset output like a pulse, with a report slot | An integrator reset to 0 at every frame would report the value from before the reset, which it never holds, on a Real that may drive an actuator; 257 slots on the corpus against 147 (§5) |
| D5 | Exempt a reset class's emit in the firing pass from the Checked probe | It recovers a non-finite state only when nothing downstream computes a Real from that output in the same pass |
| D5 | Probe only the settled values, the state at commit and the report | A non-finite value in an intermediate pass could pass through a comparison and steer Boolean logic with no refusal. The price accepted: firing the reset no longer clears a non-finite state (§8) |
| D6 | One flat number of passes for every document, as OpenModelica has (20) | A loop-free document could be refused at a frame, only on its busy frames, and that refusal could not be told from an engine defect (§3) |
| D7 | A finding on the load report, or a load refusal, for a loop that provably cannot settle | The analysis covers none of the four corpus loops, and a load refusal would have to run in the blob decoder on the target. Left as a possible follow-up; §3 keeps the sketch |
| D8 | An in-place mode for Reference execution, whose refusal leaves the frame partly applied | Two guarantees for one error. The copy is under 5 kB a frame for 43 of 46 G36 documents; the undo journal is the remedy that keeps the guarantee (§3) |
| D9 | `L` as a build option carried in the blob, and so in the content id | No document needs it; it would add a blob byte and a restore under a different `L`. A blob field can be added when a real document needs a larger budget |
| D10 | A separate error for a defect refusal | One refusal path and one guarantee for the host; the field distinguishes the cause |

## 13. OpenModelica pilots run for this note

Run on 2026-12-17 in the image the repository's evidence scripts pin
(`openmodelica/openmodelica@sha256:79ddca5f56265f2b5811140589eccd809f7522ec5c553ae631ef606eeb8f9864`,
`omc` 1.25.1), with Buildings at `a131864e` and the Standard Library at `7a4bf7de`, both checked
by tree hash, with the container flags of `tools/openmodelica-event-reference/events/regenerate.sh`
(no network, libraries read-only). Settings: tolerance `1e-6`, 0 to **9.3 s**, 93 intervals, CSV,
`-emit_protected`, each model under `cvode`, `dassl` and `euler`. The stop time is on no sample
instant and no half second. Values are projected as the repository's scripts do: at an instant,
the last result row within `1e-6` s of it. "After" is at the sample instants 0, 2, 4, 6 and 8 s;
"midway" is at 1, 3, 5, 7 and 9 s. The models, with the run script and the projection, are
committed under `tools/openmodelica-event-reference/iteration/`
([#1193](https://github.com/jscott3201/open-control-engine/issues/1193)), whose README gives
each model's name there beside the name used below; their tables are not committed.
`s2` is a `SampleTrigger` of period 2 s; `x` is a Boolean pulse that changes at 0.75, 2.25,
3.75 s and so on.

The stop time matters. A run that ends on a sample instant has a last row in which the falls
have fired, which reads as the opposite of the rows before it; these tables are projected at
instants inside the run and never read its last row.

Eight models: `MinDirectPilot` (the direct readers of `s2`, and nothing else), `MinPrePilot` (the
readers behind `Pre(s2)`, and nothing else), `EventIterationPilot` (every row below in one model,
with unrelated events at every half second), four variants of `SampledBehindPrePilot` (row E
with and without a `Timer` behind the `Pre` and with and without a continuous state), and
`PreNotLoopPilot`.

**The same under all three solvers:**

| Row | Wiring | After each sample | Midway |
| --- | --- | --- | --- |
| A | `s2` into `Timer(t = 0)`: `passed` | 1 1 1 1 1 | 1 1 1 1 1 |
| A | `s2` into `TrueDelay(delayTime = 0)`: `y` | 1 1 1 1 1 | 1 1 1 1 1 |
| A | `OnCounter(trigger = Not(s2))`; `OnCounter(trigger = FallingEdge(s2))` | 0 0 0 0 0 | 0 0 0 0 0 |
| A | `OnCounter` on `Change(s2)`, on `Edge(s2)`, on `Pre(s2)` | 1 2 3 4 5 | 1 2 3 4 5 |
| A | `Latch(u = s2)`; `Toggle(u = s2)` | 1 1 1 1 1; 1 0 1 0 1 | the same |
| A | `TriggeredSampler(trigger = Not(s2))` | never samples | never samples |
| A | `TrueFalseHold(0.25, 0.25)` on `s2` | 0 1 1 1 1 | 0 0 0 0 0 |
| B | `Change(x)` into `Timer(t = 0)`: `passed`; into `TrueDelay(delayTime = 0)`: `y`; a `Latch` on the delay | 1 0 0 0 0; 0 throughout; 0 1 1 1 1 | 0; 0; 1 |
| C | In `MinPrePilot` and the four `SampledBehindPre` variants: `Pre(s2).y` | 1 1 1 1 1 | 0 0 0 0 0 |
| C | In the same five models: `TrueDelay(delayTime = 0)` behind `Pre(s2)`; a counter on `FallingEdge(Pre(s2))` | 1 1 1 1 1; 0 | 1 1 1 1 1; 0 |
| C | In the three of them that hold one: `Timer(t = 0).passed` behind `Pre(s2)` | 1 1 1 1 1 | 1 1 1 1 1 |
| D | `ZeroOrderHold`, `Sampler`, `UnitDelay`, period 2 s, on `10 + 10 t` | 10 30 50 70 90; the same; -1 10 30 50 70 | the same |
| E | `Sampler` and `ZeroOrderHold` on `Toggle(s2)`; `Sampler` and `TriggeredSampler(trigger = s2)` on `Pre` of it | 1 0 1 0 1; 0 1 0 1 0 | the same |
| F | `Integers.Change` on a constant 3, `pre_u_start = 0`: `y`, `up`, a counter on each; `Change` of constant true with a counter | all 0 | all 0 |
| F | `Pre` of constant true, `pre_u_start = false`: `y`; its counter | 1; 1 | 1; 1 |
| G | `IntegratorWithReset(u = 0, y_start = 5)`, `y_reset_in = 1`, `trigger = Change(x)`: `y`; a `TriggeredSampler` on it with the same trigger | 5 1 1 1 1; -1 5 1 1 1 | 1 1 1 1 1; 5 1 1 1 1 |
| H | `And(Latch(u = Change(x)).y, Change(x))` into a counter | 0 1 3 4 5 | 1 2 3 5 6: one per change |
| I | `Or(Change(x), Pre(Pre(Change(x))))` into a counter | 0 2 6 8 10 | 2 4 6 10 12: two per change |
| J | `Pre -> Not -> Pre` | "Simulation terminated due to too many, i.e. 20, event iterations", at initialisation, in all three runs; the message names the runtime flag `-mei` | |

**Different between solvers** (all three in `EventIterationPilot` only):

| Column | cvode and dassl | euler |
| --- | --- | --- |
| `s2.y` after each sample | 1 1 0 1 1 | 0 0 0 0 0 |
| `s2.y` midway | 0 0 0 0 0 | 0 0 0 0 0 |
| `Pre(s2).y` after each sample | 1 1 0 1 1 | 0 0 0 0 0 |
| `Pre(s2).y` midway | 0 0 0 0 0 | 0 0 0 0 0 |
| `Timer(t = 0).passed` behind `Pre(s2)`, after each sample | 1 1 0 1 1 | 1 1 1 1 1 |
| The same, midway | **0 0 0 0 0** | **1 1 1 1 1** |

So in the composite model the `Timer` behind the `Pre` is cleared after every sample under cvode
and dassl and after none under euler, and in the three smaller models that hold the same two
blocks it is never cleared under any solver. Two more runs of the composite model with
`-lv=LOG_SOLVER,LOG_EVENTS_V` show the difference at the first sample. Both solvers handle the
time event at 0 and then call the integrator from 0 to 0.1. Under cvode the log then has "state
event at time=0.1", and in that event `preS.y` goes from 1 to 0 and `timPreS.passed` from 1 to 0.
Under euler it has "state event at time=7.27595761418e-13", no discrete variable is listed as
changed in it, and `passed` stays 1; that event is inside the `1e-6` s window, which is why the
projection reads `s2.y` and `Pre(s2).y` as 0 after each sample under euler. The 0 at 4 s under
cvode and dassl is the same effect at one instant. Why one solver places the event at the end of
the step and the other at its start was not established: the runtime's event code is not in the
image.
A reading of the runtime source that is in the image, recorded on the pull request, puts the
cause one level down: the stored `pre` values are refreshed after every accepted continuous
step, and the `Timer`'s `when` condition is also evaluated as a zero crossing.

**What the 1.25.1 pilots support.** Rows B and D to J are the same under three solvers and, but
for the one column named below, in both tool versions, and are used in §2 to §5 as observations
of the tool. Rows A and C record the
defect of §2 and are evidence of nothing else.

### The same pilots in OpenModelica 1.27.1

Run once on 2026-12-17, as evidence for this note only and with no tracked pin changed, in
`openmodelica/openmodelica@sha256:ac9a0223e69b8055d444b42f58ccb9680342b56848c68b81385bf83d7c0ba824`
(the tag `v1.27.1-minimal`, `omc` 1.27.1, arm64; Docker Hub listed no 1.27.2 image on that day),
with the same libraries, flags, settings and projection: `MinDirectPilot`, `MinPrePilot`,
`EventIterationPilot` and the four `SampledBehindPre` variants under cvode, dassl and euler, 21
runs. **No column differs between the three
solvers, in any of the seven models.**

| Row | Wiring | 1.27.1, after each sample | 1.27.1, midway | 1.25.1 (above) |
| --- | --- | --- | --- | --- |
| A | `s2` into `Timer(t = 0)`: `passed` | 0 0 0 0 0 | 0 0 0 0 0 | 1 throughout |
| A | `s2` into `TrueDelay(delayTime = 0)`: `y` | 0 0 0 0 0 | 0 0 0 0 0 | 1 throughout |
| A | `OnCounter(trigger = Not(s2))`; `OnCounter(trigger = FallingEdge(s2))` | 1 2 3 4 5 | 1 2 3 4 5 | 0 throughout |
| A | `OnCounter` on `Change(s2)`, on `Edge(s2)`, on `Pre(s2)` | 1 2 3 4 5 | 1 2 3 4 5 | the same |
| A | `Latch(u = s2)`; `Toggle(u = s2)` | 1 1 1 1 1; 1 0 1 0 1 | the same | the same |
| A | `TriggeredSampler(u = 10 + 10 t, trigger = Not(s2))` | 10 30 50 70 90 | the same | never samples |
| A | `TrueFalseHold(0.25, 0.25)` on `s2` | 0 1 1 1 1 | 0 0 0 0 0 | the same |
| C | `Pre(s2).y`, in both models that hold one | 0 0 0 0 0 | 0 0 0 0 0 | 1 after each sample in the minimal model; dependent on the solver in the composite |
| C | `Timer(t = 0).passed` behind `Pre(s2)`, in both models | 0 0 0 0 0 | 0 0 0 0 0 | 1 throughout in the minimal model; dependent on the solver in the composite |
| C | `TrueDelay(delayTime = 0)` behind `Pre(s2)` | 0 0 0 0 0 | 0 0 0 0 0 | 1 throughout |
| C | Counter on `FallingEdge(Pre(s2))` | 1 2 3 4 5 | 1 2 3 4 5 | 0 throughout |
| E | `Sampler` and `ZeroOrderHold` on `Toggle(s2)`; `Sampler` and `TriggeredSampler(trigger = s2)` on `Pre` of it (the four `SampledBehindPre` variants) | 1 0 1 0 1; 0 1 0 1 0 | the same | the same |
| — | `Sampler(period 2 s)` on `BooleanToReal(time >= 4)`, in the composite pilot | 0 0 **1** 1 1 | the same | 0 0 **0** 1 1: at 4 s the sample and the relation are two events in 1.25.1 and one in 1.27.1 (§2) |
| B, D, F to I | As in the first table | identical to 1.25.1 | identical | |

Every row of A and C equals the pass simulator's column of §2. Every column of the composite
pilot's result was compared between the two versions at every half second: apart from the rows
above, the sample signals themselves and the variables inside those blocks, none differs. `Pre(s2).y` reads 0 after each sample because
it has risen and fallen inside the instant; its counter shows that it rose.

## 14. Not verified

- No engine run was made. The corpus figures are a script's and the state sizes are read from
  committed blob summaries (46 of the 47 fixtures have one); the connector count per document is
  the script's count of block outputs, not the engine's arena length.
- The specification's reading of a sample's fall was run on one tool version, OpenModelica
  1.27.1, on one architecture, for seven models; `Latch(u = s, clr = Not(s))` was not among them.
  Dymola and Wolfram System Modeler were not run: what they do is taken from the upstream
  threads named in §1, and the Buildings reference-result files were not read.
- The fall of a sample at the start instant is disputed upstream (§2, "The first frame"). This
  note assumes it fires, as the 3.7 text reads and 1.27.1 does; the Dymola output quoted in
  OpenModelica issue 14472 does not.
- That a host level and a sample at one frame are one instant (§2) agrees with 1.27.1 for the
  one pilot column that shows it. The specification text read does not require it, and the
  committed tables that show the 1.25.1 order (`DVG-000013`) were not examined for what #1187
  will find. (It found that every one of them now shows the change inside the sample's event.)
- The specification was read for five operators and three sections of the chapter on equations,
  in versions 3.4 to 3.7 for `sample` and 3.6 for the rest. A 3.7 rewording of `when`
  conditions as implicit variables wrapped in `pre` is reported on the pull request; it was not
  found in §8.3.5.1 of the 3.7 page as fetched and nothing here rests on it. That the CDL page's
  `[Mod23]` is version 3.6 is inferred from its naming "Modelica 3.6" elsewhere.
- The list of committed pilot tables that depend on a sample's fall (§2) was not re-derived for
  this note. That the ruling changes no G36 fixture is the script's reading and one independent
  trace, not a run.
- That the sampled holds keep their feedthrough edge without cost to the bound (§3) is argued.
  Which pass of the first instant each hold's source makes `y = u` in was read from the initial
  equations and the documentation, not run.
- The pilots of §13 are projected by a script. The models, the run script and the projection are
  committed under `tools/openmodelica-event-reference/iteration/`
  ([#1193](https://github.com/jscott3201/open-control-engine/issues/1193)); the tables are not,
  until step E2. Why cvode and dassl place the event after a sample differently from euler in
  1.25.1 was not established, and no longer matters to the design.
- "The two agree, firing for firing" (§2, the settled-value rule against the iteration on cones
  without a sample) is an argument from the two definitions. No run compared them, and §10's
  claim that those pilot rows need no re-bless depends on it.
- That a reinitialisation is applied at the end of the iteration step is the specification's
  §8.3.6, the generated code of one pilot, and row G under three solvers. `PIDWithReset` and `Ramp`
  were not run with a sampler on the output; `PIDWithReset`'s committed table shows only the
  held value.
- The depths of §3 are those of the simulator's literal ports under a three-valued abstraction of
  time, not of engine code. `FirstOrderHold` was enumerated over seven Real values, non-finite
  ones included; the other Real-valued classes were not. `Proof` is a sum along its wiring, not
  enumerated; `VariablePulse` was enumerated with its cycle output reduced to a Boolean;
  `TimerAccumulating` is by analogy with `Timer`. The engine's present `Proof`, `VariablePulse`
  and `Toggle` were not read for how they would be re-expressed per pass.
- The settle words are a design. No class was checked for the property except by reading, and
  `TriggeredMovingMean`'s counter does not exist.
- The pass counts of the four corpus event loops are hand traces and were not repeated with
  literal ports.
- The standalone goldens expected not to move, and the 43 G36 fixtures, are expectations from
  reading. The list of tests that move is a text search.
- The constants (`L = 8`, the cap `2^20`, 16 settle words) are decided or designed without a
  benchmark; step E9 measures them. The
  cost of the rollback copy was not measured.
- The convergence analysis sketched in §3 was run only on the set-reset pair; it is not built.
- Slice 12's note was read at `dee648f2` and may change.
- The count of about 85 files that name HostTick is a text search, not a review of each.
- The build plan's crate and file lists (§11) are from reading the tree at the head this note was
  written on, before #1165 has landed; each step's sub-issue should re-derive its entry points.
  Whether #1165 or step E5 carries the 0.13.0 version bump is not settled here. (E5 carried
  it, issue #1197; the rename it also carried was withdrawn and moved to E8, issue #1264.)
- D3 and D5 were decided on the pilot rows of §13 (F and G), which are uncommitted runs; step E2
  commits them, and a table that disagrees goes back to the owner before E8.
- That a 0.12 replay record is refused through its descriptor is read from
  `docs/replay-record.md`, not run.
- The Library's migration (open-control-library#260) has no design note yet; this plan names the
  issue, not its steps.
