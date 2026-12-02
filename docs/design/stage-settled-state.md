# `Stage` stores its settled state

**Design note, written before any code (issue #874).** The owner ruled on 2026-12-02, on the
OpenModelica evidence in GitHub #878: `CDL.Integers.Stage` is fixed to equal the tool on the 28
NaN-free runs; the fix is a **block-level settled-value rule**, as for pulses (issue #800,
[Event inputs fed by one-frame pulses](pulse-event-inputs.md)): `Stage` stores the values its own
equations settle to within its single evaluation, with no graph re-evaluation and no new
execution profile; the NaN run is out of scope; the build lands after the 0.7.0 bump that issue
#835's build makes. This note designs within those rulings: the rule and why it needs no loop,
what it yields on input the proof does not cover, why the execution profile's sentence still
holds, the state words that change meaning, what stays upstream's behaviour, which other classes
have the same shape, and the test plan. [Five questions](#open-questions-for-the-owner) are left
for the owner. The [execution profile](../execution-profile.md) stays the authority for shipped
behaviour until the build PR changes it.

Paths are repository-relative. `Stage.mo` is the vendored
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/Integers/Stage.mo`; `blocks/`
abbreviates `crates/oce-blocks/src/`. The evidence files (`open_modelica_stage.rs`,
`fixtures/open_modelica/integers_stage/stage.canonical.csv` and `stage.engine.csv` under
`crates/oce-conformance/tests/`, and `StagePilot.mo`) are those of GitHub #878 at head `2dcfebac`,
not yet on `development`; its fix round left the tables and the pilot as they were at `67f18aee`.

## 1. The cause

`Stage.mo`'s equations, with `pre(checkUpper) = false`, `pre(checkLower) = true`, both thresholds
0 and `tNext = time + holdDuration` at initialisation:

```modelica
checkUpper = not pre(checkUpper) and (u > (pre(upperThreshold) + h)) or pre(checkUpper) and (u >= (pre(upperThreshold) - h));
checkLower = not pre(checkLower) and (u > (pre(lowerThreshold) + h)) or pre(checkLower) and (u >= (pre(lowerThreshold) - h));

when (time >= pre(tNext) and (checkUpper or not checkLower)) then
  tNext = time + holdDuration;
  y = ...;                       // the stage u falls in
  upperThreshold = if (y == n) then staThr[n] else staThr[y + 1];
  lowerThreshold = if (y == 0) then pre(lowerThreshold) else staThr[y];
end when;
```

The `when` condition reads `pre(tNext)` and, through the two checks, both thresholds: three
variables the same `when` assigns. A Modelica tool evaluates the equations again at the instant
until nothing changes, so after the `when` fires the checks are taken against the new thresholds
and the condition against the new `tNext`, and those are the `pre` values the next instant reads.

The engine (`blocks/integers_stage.rs`, `next_state`) evaluates the equations once a frame and
stores that evaluation's checks and condition. After a firing frame it therefore holds the checks
against the thresholds the frame *started* with and a condition computed from the `tNext` the
frame started with. `alternate`, `n = 2`, `holdDuration = 1`, 1 s frames, `h = 0.01`:

| Frame | `u` | Engine today | Settled |
| --- | --- | --- | --- |
| 1 | 0.2 | fires, `y = 1`, thresholds 0 and 0.5, `tNext = 2`; stores `checkUpper = true` (0.2 against the old threshold 0) and condition `true` | the same firing; `checkUpper = false` (0.2 against 0.5), condition `false` (1 < 2) |
| 2 | 0.6 | condition `true`, stored condition `true`: no rising edge, `y` stays 1 | condition `true`, stored `false`: fires, `y = 2` |

OpenModelica gives `y = 2` at frame 2. The four differing NaN-free runs of GitHub #878
(`sampled_ramp` at hold 0, `alternate` at hold 0 and 1 s, `band_two` at hold 2 s) all come from
those three stored words.

## 2. The rule

One frame of `Stage`, from its stored state and the frame's `t` and `u`:

1. **Evaluate once, as today.** `checkUpper` and `checkLower` from the stored checks and
   thresholds; the condition `t >= tNext and (checkUpper or not checkLower)`; the `when` fires
   iff the condition is true, the stored condition is false and this is not the block's first
   frame. The frame's output `y` is this evaluation's, as today.
2. **If it did not fire**, store the two checks and the condition. Nothing changes from today.
3. **If it fired**, assign `y`, `tNext = t + holdDuration` and the thresholds as today, then
   compute the three words once more from what was just assigned: each check from the step 1
   check as its `pre` value against the **new** threshold, and the condition as
   `t >= (t + holdDuration) and (checkUpper or not checkLower)` with those checks. Store these.
4. **The first frame is initialisation**, as today: no firing, and the step 1 values are stored.

That is a closed form: two evaluations of two comparisons and one conjunction in a firing frame,
one otherwise. There is no loop, no convergence test and no bound that can be reached. `y`,
`tNext` and the thresholds are assigned at most once a frame; the emitted `y` of every frame up
to and including the first firing frame is what the engine emits today. Only words 4, 5 and 6 of
the state after a firing frame differ, and through them the frames that follow.

### 2.1 Why the second evaluation is the settled one

Write `f(p, θ) = (not p and u > θ + h) or (p and u >= θ - h)` for one check with `pre` value `p`
and threshold `θ`, at a fixed `u`.

**Lemma.** For `h >= 0`, `f(f(p, θ), θ) = f(p, θ)`. If `f(p, θ)` is true from `p` false, then
`u > θ + h >= θ - h`, so the next evaluation, from `pre` true, is true. If it is false from `p`
true, then `u < θ - h <= θ + h` (or `u` is NaN), so the next evaluation, from `pre` false, is
false. The other two cases keep `p`. `θ + h >= θ - h` holds in `f64` for any finite `θ` and
`h >= 0`, because rounding is monotone.

**A frame that does not fire** leaves `tNext` and the thresholds alone, so a second evaluation
computes the same checks (the lemma) and the same condition, and cannot fire: a firing needs the
stored condition false and the new one true, and they are equal. The first evaluation is settled.

**A frame that fires** stores condition `true` in its first evaluation, so its second cannot
fire, whatever the checks are. The second evaluation's checks are settled against the new
thresholds (the lemma), and its condition is a function of those checks, `t` and the new `tNext`.
A third evaluation would compute the same checks and the same condition, so it fires nothing
either: a firing would need the second condition false and the third true.

So at one instant the `when` fires **at most once**, and **at most two evaluations change
anything**. A tool's event iteration takes one more, which changes nothing and ends it. The rule
computes exactly those two, so what it stores is the fixed point of the equations, for every
model the validator admits (`h * n` in `[0.001, 0.5]`, so `h > 0`; `holdDuration >= 0`) and every
non-NaN `u`, infinities included. A consequence the tests pin: a repeated timestamp with the same
`u` leaves `Stage`'s state bit-identical, which is not so today.

### 2.2 Checked against the evidence

A throwaway script (Python, not committed) carried the rule, the engine's single evaluation and
an iteration to a fixed point, each written from `Stage.mo`, over `stage.canonical.csv`:

- The rule equals OpenModelica at every frame of **57 of the 58 reference columns**: the 28
  NaN-free runs, each both sample-driven and table-driven (56 columns), and `not_a_number` at
  hold 3 s. The four runs the engine differs on today are among them.
- It differs on `not_a_number` at hold 0, frames 2 to 19, where it gives 0 at every frame, as
  the engine does today (section 3).
- The single evaluation equals `stage.engine.csv` on all 30 engine columns.
- On 200 000 random runs (`n` from 1 to 16, `h >= 0` including 0, holds including 0, `1e-300`,
  fractions of a frame and infinity, uneven steps, repeated timestamps, `u` on every threshold
  and band edge, one ulp either side of each threshold and just outside each band edge, `u`
  infinite) the rule equals the iteration at every frame; the iteration never took more than
  three evaluations and never fired twice at one instant. On a second sweep the stored
  condition equalled the expression of section 5 after every frame, and a repeated frame with
  the same `u` changed nothing.

The script is a second derivation by the note's author, not an independent oracle, and no engine
code was run.

### 2.3 What the rule does not reproduce

- **The NaN run** (section 3).
- **A hold that ends between two frames.** In continuous time `time >= pre(tNext)` becomes true
  at `tNext`, and a tool fires there with the input it holds; the engine sees the expiry at the
  next frame, with that frame's `u`, and counts the next hold from that frame. This is the
  profile's frame sampling ("an event between frames is shown at the next frame with that
  frame's values", `DVG-000005`), not the single-evaluation cause, and no block-level rule
  removes it: the block is not told `u` between frames. Every hold in GitHub #878 is a whole
  number of frames. By the equations, with `u` held between frames (a model, **not a tool
  run**): `n = 2`, `holdDuration = 2.5`, `u = 0.6, 0.6, 0.6, 0.2` gives `y = 2` at frame 3 (fired
  at 2.5 s on 0.6, next hold to 5.0 s) where the engine gives 1 (fires at 3 s on 0.2, next hold
  to 5.5 s). [Open question 4](#open-questions-for-the-owner).

## 3. Non-finite input, and parameters the validator refuses

The lemma needs `h >= 0`, and the claim of equality with a tool needs a non-NaN `u`: under IEEE
comparisons the argument of section 2.1 goes through for NaN too, but what a tool's relations
answer for NaN is the tool's own. Outside that the rule is still the same fixed arithmetic, so it
ends and is deterministic; what it yields is **pinned, not claimed equal to any tool**.

- **`u` NaN.** Every comparison is false, so both checks become false, the condition is
  `t >= tNext`, and a firing selects `y = 0` (`stage_for_u`, as today) with the lower threshold
  kept. On the `not_a_number` trace the rule gives the engine's present output at both holds: 0
  at every frame at hold 0, where OpenModelica goes on to 2. That run stays pinned as differing
  at frames 2 to 19 and stays outside `DVG-000015` (owner ruling 3 of 2026-12-02; the non-finite
  policy of issues #363 and #653 decides it). OpenModelica's own iteration does not end when a
  discrete variable is NaN, which is one reason the rule is not an iteration.
- **`h < 0` or NaN, `holdDuration` negative or NaN.** The validator refuses them
  (`RealTimesIntegerInclusiveRange` on `h` and `n`, `RealGreaterOrEqual` on `holdDuration`); a
  directly constructed block can hold them. With `h < 0` a check can alternate for ever under
  iteration (`u` strictly between `θ + h` and `θ - h`); the rule evaluates it twice and stops.
  Pinned by a direct-construction test.
- **`holdDuration` so small that `t + holdDuration == t`** in `f64` behaves as 0, as it does in
  the equations evaluated in `f64`.

## 4. Why this is not a profile change

[HostTick v1](../execution-profile.md#hosttick-v1) says: "The engine performs no hidden same-time
evaluation, event queue processing, rollback, or fixed-point search." Under the rule each of
those still holds:

- **The schedule is evaluated once.** Every block emits once and updates once. No input is read
  twice, no other block sees an intermediate value, and `Stage` emits one `y`.
- **No search.** Section 2.1 replaces the iteration with a proof: the stored values are computed
  by a fixed expression whose cost does not depend on the model or the input.
- **No event queue, no rollback**, and a repeated timestamp is still a new transition.

It is the same kind of thing as the pulse rule. That rule stores `w`, "the cone with every pulse
and sample false", which is what Modelica's event iteration leaves at the instant, computed in
closed form, where the engine before it stored the frame value. This rule stores the checks and
the condition the iteration leaves, computed in closed form, where the engine stores the first
evaluation's. Both change what one block writes in its one update. Option (d) of the pulse note,
event iteration inside the frame, was rejected because it re-evaluates the graph, changes what
`Pre` means and has a model-dependent cost and a bound; none of that is here.

**Where it differs from the pulse rule, plainly.** The pulse rule settles a block's *inputs*;
this one evaluates a block's own equations a second time. A reader could call that a same-time
evaluation inside the block. The note's position is that the profile's sentence is about the
engine's evaluation of the schedule, and that arithmetic inside one block's update, with a proven
fixed cost, is not what it forbids. Since the sentence does not say "of the schedule", the build
adds one sentence after it and the owner rules on the wording
([open question 1](#open-questions-for-the-owner)):

> A block may store, in its one update, the values its own equations settle to at the instant
> where a closed form gives them (the settled-value rule for pulses, and `Integers.Stage`); that
> is arithmetic inside one block, not a second evaluation of the schedule.

The build also adds a section "`Integers.Stage`" to the execution profile with the rule of
section 2 as a boundary table, a paragraph in "Conformance boundary" for the OpenModelica check
and `DVG-000015`, and nothing in "Snapshots": HostTick v1 remains one profile, the execution-state
ABI revision stays 1, and no profile identity is added.

## 5. State contract and versioning

**The layout stays.** Eight words, `state_len` 8, the same order: `y`, `tNext`, the two
thresholds, the two checks, the condition, the previous time.

| Word | Today | Under the rule |
| --- | --- | --- |
| 4, 5 `pre(checkUpper)`, `pre(checkLower)` | the frame's checks against the thresholds the frame started with | the checks against the thresholds stored in words 2 and 3 |
| 6 the `when` condition | computed from the `tNext` the frame started with | computed from the `tNext` stored in word 1 and the checks in words 4 and 5 |
| 0 to 3, 7 | unchanged | unchanged |

After a frame that did not fire the two columns hold the same values. Under the rule the state
after any frame satisfies `word 6 == (word 7 >= word 1 and (word 4 or not word 5))`, so the
condition word is derivable. It is kept (a seven-word layout would move the class signature
hash and every blob with a `Stage`, for no behaviour), and `validate_integer_stage` gains that
equality for a region whose previous time is set
([open question 2](#open-questions-for-the-owner)).

**Standing rule 9.** `state_contract_revision` stays 1; the meaning changes in place, with no
importer and no dual read.

**Standing rule 10.** This changes the meaning of a state snapshot, so it must sit behind a
version that separates it from `v0.6.0`. Issue #835's build bumps the workspace to 0.7.0 first
(tracking issue #877's order); this build lands after it and does not bump again. "An artefact
of the previous layout is refused" means here: a state snapshot of a document with a `Stage`,
captured on tag `v0.6.0` just after a firing frame with a hold above 0 (word 6 true while word 7
is before word 1, which only the previous meaning writes), is refused with
`EngineStateError::EngineVersionMismatch`; and, restamped to this build's version with the
existing helper, it is refused by the validator's new equality. The test joins the 0.6.0
artefact tests issue #835's build adds. A development build between the two merges carries
0.7.0 with the previous meaning; rule 10 accepts that for unreleased builds. The equality
catches such a build's snapshots only in that one state: check words left against the old
thresholds (the other way the previous meaning differs, the only way at hold 0) cannot be told
from settled ones without `u`.

**What moves, and what does not.**

- **Blob bytes do not move.** The class signature hash covers the resolved kind, ports,
  `state_len` and `state_contract_revision`, none of which change, and a blob records an
  instance's word count and initial-state CRC, not behaviour; `init_state` is unchanged. Content
  ids do not move. `class_signatures.tsv`'s `Stage` row stays.
- **Frame digests and fixture goldens do not move**: no tracked fixture document contains a
  `Stage` (searched by class path; the class appears only in catalogs, schemas and the
  signature table).
- **The five provenance goldens** under `tools/golden-gen/goldens/CDL/Integers/Stage` keep
  their outputs: the script gives the same `y` under the rule for all five scenarios (computed
  by the script, not by the generator). The build confirms with `git status`.
- **`tools/golden-gen/src/integers_stage.rs` changes in step.** Its `stage_y` is the same
  single evaluation as the block and would otherwise remain a reference for the old behaviour.
  It is rewritten to the rule, written from `Stage.mo` and this note and not from the block, and
  gains scenarios that tell the two apart (section 8), which raises the provenance count of 422
  and every literal that pins it.
- **Tests that pin the previous behaviour** and are rewritten: in
  `blocks/integers_stage_tests.rs`, `emitted_trace_and_state_words_are_deterministic` (the
  words) and GitHub #878's
  `a_hold_up_to_the_frame_period_acts_as_a_zero_hold_once_an_event_has_fired`, whose trace at
  a 1 s hold becomes OpenModelica's `0 1 2 1 2 1 2 2 1 1 1 2 1 2 ...` and at hold 0
  OpenModelica's `0 1 2 2 ...`; at 0.5 s the script gives the 1 s trace (a hold that ends
  between frames, so section 2.3 applies and no tool run stands behind it). Its two neighbours
  (a start above `h`, a 2 s hold) keep their outputs. `stage.engine.csv` is rewritten with `OCE_BLESS_STAGE=1`. The block's rustdoc section
  "Known difference from a Modelica tool", the `pitfall` note on `holdDuration` in `oce-vocab`
  with its `engine_agreement` test, and the `open_modelica_stage.rs` paragraph of `TESTING.md`
  lose the single-evaluation difference. `integer_stage_future_deadline_continues_bit_exactly`
  in `oce-api` should keep passing (it asserts word 1 only).

## 6. What stays upstream's behaviour

- **The `holdDuration = 0` latches.** Where OpenModelica and the engine agree today they agree
  under the rule: at the top stage both thresholds are `staThr[n]`, so once the two checks are
  equal the condition is `c or not c`, true for good, and with no hold nothing makes it fall;
  likewise after an entry to `y = 0`, and when `u` starts above `h`. The rule does not touch
  that, and the tool shows it. Issue #879 adds the load-time warning. What the rule changes at
  hold 0 is how far the output gets before it latches: `sampled_ramp` reaches the top stage, as
  in the tool, where the engine today stays at stage 2 through the whole ramp up.
- **"A hold up to the frame period acts like 0"**, as GitHub #878 first put it, is true of the
  engine today **only once an event has fired**: before the first firing the hold delays it as
  it should (`tNext` starts at the start time plus the hold), and it is the condition stored by
  a firing frame that never falls. Under the rule it is not true at all: the stored condition
  is false after a firing with any hold that `f64` can add to `t`, and the next frame at or
  after `tNext` re-arms.

## 7. Scope check: other classes with a `when`

Read from the vendored sources and the engine code, **not run**. The question for each: does a
`when` condition read a variable the same `when` assigns, and does the engine store that
condition from a single evaluation? Thirty-two files under the vendored `CDL/` mention `when`;
the ones with a `when` clause, or built from one, are below.

| Class | Verdict |
| --- | --- |
| `Integers.Stage` | **Shares the cause**: the subject of this note. The only block that stores a previous `when` condition its own body changes. |
| `Logical.TrueDelay` | Source has the shape (`elsewhen time >= pre(t_next)`, and every branch assigns `t_next`). Engine does not share it: it keeps a dwell timer and tests it as a level, with no stored condition. |
| `Logical.TrueFalseHold` | Source has the shape (the third condition reads `pre(entryTimeTrue)` and `pre(entryTimeFalse)`, which the body assigns). Engine does not share it: held value and dwell timer, a level test. |
| `Logical.TimerAccumulating` | Source has the shape (`elsewhen u and time >= t + pre(entryTime) - pre(yAcc)`; the `reset` branch assigns both while `u` can be true). Engine does not share it: `passed` is a level test on the accumulated time. |
| `Logical.Timer` | The threshold branch reads `pre(entryTime)`, which only `when u` changes, and before `u` rises that condition is false. Does not share; the engine tests a level. |
| `Utilities.SunRiseSet` | Source has the shape (`when time >= pre(nextSunRise)` assigns `nextSunRise`). Engine does not share it, and has the reverse: a level test each frame where upstream has an edge. They differ only if the computed next instant is not after `time`; not examined (follow-up B). |
| `Logical.Toggle` | Conditions read `pre(y)`, which the body assigns, but each also needs `change(u)`, false in any second evaluation, so nothing re-fires; the engine stores `y` and the previous inputs, not a condition. Does not share. Compared with OpenModelica under issue #810. |
| `Logical.Latch`, `Integers.OnCounter`, `Discrete.TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `Reals.IntegratorWithReset`, `Reals.Ramp` | The condition is a Boolean input. Does not share; feedback into it through the graph is the `algebraic-loop` refusal and the pulse rule. |
| `Discrete.Sampler`, `ZeroOrderHold`, `UnitDelay`, `FirstOrderHold`, `Integers.Sources.TimeTable`, `Logical.Sources.Pulse` | The condition is `sample(...)` on a start fixed at initialisation. Does not share. |
| `Reals.MovingAverage` | `when time >= tStart + delta` assigns `mode`, which the condition does not read. Does not share. |
| `Logical.VariablePulse` | Its inner `Cycle` has `when go then t0 = time`, with `go` computed outside it. Does not share. The composite's loop through `Pre` is the documented `Pre` boundary, a different cause. |
| `Logical.Proof`, `Reals.PIDWithReset` | No `when` of their own: built from `TrueDelay`, `Timer`, `Latch` and `Edge`, and from `IntegratorWithReset`; the engine's `Proof` reuses the timer and delay logic above. Do not share. |
| `Reals.Greater`, `Less`, `GreaterThreshold`, `LessThreshold`, `Hysteresis` | No `when`; an equation on `pre(y)` of the form of `f`. One evaluation is settled by the lemma, for `h >= 0`. |

No other class needs this rule. Proposed follow-up issues, none fixed here:

- **A.** Run `Stage` in the pinned OpenModelica with holds that are not a whole number of frames
  (0.5, 1.5 and 2.5 s at 1 s frames) and pin or register what section 2.3 predicts.
- **B.** `SunRiseSet`: decide from `computeSunRise` and `computeSunSet` whether the returned
  instant can be at or before `time` (a `timZon` far from `lon`), where upstream's `when` would
  never fire again and the engine recomputes at each frame.
- **C.** No pilot under `tools/openmodelica-event-reference/events/` instantiates `TrueDelay`
  or `TrueFalseHold`, and the ones with a `TimerAccumulating` reset it with `t = 100`, so
  `passed` is never set before a reset. A delay or hold at or below the frame period, and a
  reset after `passed`, are where the source's shape would show. The reading above says the
  engine agrees; a pilot run would make that evidence.

## 8. Test plan

By the four pillars of `TESTING.md`.

**1. Edge cases** (`blocks/integers_stage_tests.rs`, traces and state words):

- `holdDuration` equal to the frame period (the `alternate` trace) and twice it; a hold between 0
  and a frame (0.5 s at 1 s frames: every frame at or after the expiry re-arms); holds that are
  not a whole number of frames (1.5 and 2.5 s), pinned as the engine's own frame-sampled
  behaviour with section 2.3 stated in the test's comment; `holdDuration = 1e-300` behaving as 0.
- `n` above 4 (8 and 16, a ramp crossing one and several stages a frame); `n = 1`.
- `h` other than the default: the bounds `0.001 / n` and `0.5 / n`, and `u` exactly on, one ulp
  below and one ulp above `θ + h` and `θ - h` in the frame after a firing (the `band_two` shape).
- The zero-hold latches of section 6, unchanged; `pre_y_start` outside `0..=n`.
- A repeated timestamp with the same `u` leaves all eight words bit-identical, after a firing
  frame and after a quiet one; uneven steps.
- `u` NaN, `+inf` and `-inf` after a firing; a directly constructed `h < 0` and `h` NaN: the
  pinned outputs of section 3, no panic.
- The validator: the new equality accepts every state the block writes (a sweep) and refuses
  each single-word corruption of it; the corruption table's `Stage` row is extended.

**2. Goldens.** `tools/golden-gen` gains scenarios for the four runs' shapes (`sampled_ramp` at
hold 0, `alternate` at hold 0 and at one frame, `band_two` at two frames) and one at `n = 8`,
compared bit-exactly by `per_block_integers.rs`; the five existing scenarios stay byte-identical.

**3. Oracle cross-checks.** `open_modelica_stage.rs`: the four runs flip from `Differs` to
`Equal`, so 29 runs are equal and `not_a_number` at hold 0 remains the one pinned difference;
`stage.engine.csv` is regenerated and its four columns equal OpenModelica's; the test's
`Evaluation::OnceAFrame` recurrence stays as the record of the engine before the change and the
assertion that it equals the engine is replaced by one that the iteration to a fixed point does,
on all 28 NaN-free runs. `DVG-000015`, registered in its own PR before the build, is marked
resolved by the build with its earlier engine columns kept. A property test in `oce-blocks`
compares the block with a literal iterate-until-unchanged reference (test-only, bounded at three
evaluations, failing if the third changes anything) over a seeded sweep.

**4. Determinism.** The state-word trace test is re-pinned; a snapshot taken after a firing
frame restores and continues bit-exactly (`state_family_tests.rs`, with a hold of one frame);
the refusal test of section 5; the frame-digest and blob goldens are confirmed unmoved.

Docs in the build PR: the execution profile (section 4), `docs/verification-evidence.md`,
`TESTING.md`, the block's rustdoc, the vocabulary `pitfall` note on `holdDuration` (it no longer
says a hold up to the frame period stops following), `CHANGELOG.md`, and this note's "As landed"
paragraph.

## Decisions

Decisions 1, 6 and 8 restate the owner rulings of 2026-12-02 on issue #874; the rest are this
note's, for the owner's review.

1. **A block-level settled-value rule, no iteration** (ruling). `Stage` computes the checks and
   the condition a second time in a firing frame and stores those (section 2).
2. **It is a closed form, not a bounded loop.** The proof shows two evaluations suffice, so the
   code has no loop and no bound to reach.
3. **Outside the proof the same arithmetic runs and its output is pinned**: NaN `u`, and
   parameters only direct construction can hold (section 3).
4. **The frame's emitted `y` is the first evaluation's.** Only stored words 4, 5 and 6 change.
5. **The eight-word layout stays; `state_contract_revision` stays 1** (standing rule 9); blob
   bytes, class signature hash and content ids do not move.
6. **No version bump here**: the build lands after issue #835's 0.7.0 bump (ruling), with a
   refusal test of a `v0.6.0` `Stage` snapshot (standing rule 10).
7. **golden-gen's reference is rewritten in the same PR** and gains scenarios that separate the
   rule from the single evaluation.
8. **The NaN run and the zero-hold latches are unchanged** (rulings 3 and 4): one stays pinned
   as a difference, the other is upstream's and gets issue #879's warning.
9. **No other class takes this rule** (section 7).

## Open questions for the owner

1. **The profile wording.** Add the clarifying sentence of section 4 after "no hidden same-time
   evaluation ... or fixed-point search", or leave the sentence alone and let the new `Stage`
   section speak, or rule that a second evaluation inside a block is a same-time evaluation and
   needs another shape. *Recommendation: add the sentence.* It states the line the pulse rule
   already drew and keeps a later block from stretching it to a loop.
2. **The validator equality on word 6** (section 5). *Recommendation: add it.* It costs one
   comparison at restore, refuses a snapshot of the previous meaning taken just after a firing
   with a hold above 0, and keeps a hostile snapshot from arming or disarming the `when` against
   its own other words. The alternative, dropping the word, moves the class signature hash and
   every blob with a `Stage`.
3. **New goldens raise the provenance count** (422, pinned in `AGENTS.md` and elsewhere).
   *Recommendation: add the five scenarios of section 8 and update the literals in the build
   PR.* Without them the determinism goldens cannot tell the rule from today's behaviour.
4. **A hold that ends between frames** (section 2.3) is not reproduced and cannot be by a block
   rule. *Recommendation: accept it as frame sampling, pin the engine's behaviour in the build,
   and file follow-up A* to run the tool and register the difference beside `DVG-000005`; do
   not hold the build for it.
5. **Follow-ups B and C** (section 7). *Recommendation: file both at low priority;* neither
   blocks this build.

## Not verified here

No engine code was built or run. The rule was checked by a script written from `Stage.mo` by the
note's author against GitHub #878's tables at head `2dcfebac`, which is still open: the column
counts, run names and test names are that head's. Section 2.3's example and the three holds of
follow-up A come from a model of held input in continuous time, not from a tool. Section 7 is a
reading of sources. That the five existing goldens, the frame digests and the blob goldens do
not move is inferred (the script for the goldens, a class-path search for the rest), and so is
the refusal sequence of section 5, which depends on what issue #835's build lands. The Modelica
semantics of `when` and `pre` at an event are paraphrased, not quoted from the specification.
