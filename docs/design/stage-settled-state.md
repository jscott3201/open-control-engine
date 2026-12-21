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
have the same shape, and the test plan. After the note's independent review the owner ruled on
its six open questions (2026-12-02, on issue #874); they are folded into the
[decisions](#decisions), and no question is left open. The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until
the build PR changes it.

**Superseded in part (2026-12-04, issue #883).** Decision 10, the words "exact, by
construction", section 2.3's last bullet, and "never closer", "never down" and "not faster than
authored" where section 2.3 and decision 12 say them without a tolerance, are superseded by
[One tolerant expiry rule for the dwell-time classes](dwell-expiry-tolerance.md). That note's
build resolved `DVG-000017`, which the paragraph below records as open.

**As landed (2026-12-02, issue #874).** The rule of section 2 is built as written
(`blocks/integers_stage.rs`, `next_state`), the validator holds word 6 to the equality of
section 5, and the execution profile carries decision 11's sentence, an "`Integers.Stage`"
section with the rule as a boundary table and the accepted limit, and the resolved entry.
`DVG-000015` is resolved with the engine's earlier table kept
(`stage.single_evaluation.engine.csv`), and the two off-grid engine tables are re-blessed: the
engine equals the equations settled at each frame on every run and clock of GitHub #888's two
pilots, asserted directly, and equals OpenModelica on 11 of their 34 runs (5 before). The 17 of
the other 23 that are on 1 s frames, each at a hold off the frame grid, are registered as
`DVG-000016`, the accepted limit of decision 12, in a change of their own after the build
(GitHub #893); the six on 0.1 s frames differ by clock arithmetic alone (decision 10, issue
#883) and are outside it, registered apart as `DVG-000017`, open and not accepted, which issue
#883 decides (GitHub #894). Two
departures from the note: **the provenance count rose from 424 to 429**, not from 422 to 427,
because issue #835's build added two goldens after the note was written; and **`AGENTS.md` was
edited by the landing session**, not by the build, whose brief kept that file out of its diff
(decision 7; the count it pins is 429). The tests of section 8 are in
`blocks/integers_stage_tests.rs`, `integers_stage_settled_tests.rs` (the literal event
iteration and the seeded sweep), `integers_stage_hold_tests.rs` and
`integers_stage_state_tests.rs`, `oce-api`'s `stage_settled_state.rs`, `state_family_tests.rs`
and `engine_0_6_0_artefacts.rs` (a snapshot of tag `v0.6.0` after a firing frame), and
`oce-conformance`'s Stage files.

Paths are repository-relative. `Stage.mo` is the vendored
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/Integers/Stage.mo`; `blocks/`
abbreviates `crates/oce-blocks/src/`. The evidence files (`open_modelica_stage.rs`,
`fixtures/open_modelica/integers_stage/stage.canonical.csv` and `stage.engine.csv` under
`crates/oce-conformance/tests/`, and `StagePilot.mo`) are those GitHub #878 merged, on
`development` at `1962c237`.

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
fire, whatever the checks are. Only a firing assigns the thresholds and `tNext`, so from the
second evaluation on they are fixed at their new values, and the lemma applies with `θ` the new
threshold and `p` the first evaluation's check: the second evaluation's checks are settled
against the new thresholds, and its condition is a function of those checks, `t` and the new
`tNext`.
A third evaluation would compute the same checks and the same condition, so it fires nothing
either: a firing would need the second condition false and the third true.

So at one instant the `when` fires **at most once**, and **at most two evaluations change
anything**. A tool's event iteration takes one more, which changes nothing and ends it. The rule
computes exactly those two, so what it stores is the fixed point of the equations, for every
model the validator admits (`h * n` in `[0.001, 0.5]`, so `h > 0`; `holdDuration >= 0`) and every
non-NaN `u`, infinities included. A consequence the tests pin: a repeated timestamp with the same
`u` leaves `Stage`'s state bit-identical, which is not so today. *As built:* the seeded sweep of
`blocks/integers_stage_settled_tests.rs` checks the block against a literal event iteration of
the equations with NaN, `+inf` and `-inf` among its samples, one draw in 64, which puts at least
one non-finite sample in 1,364 of its 4,000 traces. For NaN the iteration also settles at the
second evaluation, but what it stores is pinned, not claimed equal to a tool (section 3).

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

The proof takes `u` as one value for the whole instant, and a tool's `time` as the frame's.
Three things fall outside it.

- **The NaN run** (section 3).
- **A `u` that changes inside the instant.** If `u` carries a converted pulse or sample
  (`BooleanToReal` of a `Change`, the `DVG-000009` kind), or `y` comes back into `u` through a
  loop cut by a `Pre` (the `DVG-000003` kind), a tool's later iterations read another `u`. The
  block reads the frame value once. Those shapes keep their registered behaviour; this rule
  neither fixes nor worsens them.
- **A hold that ends between two frames.** Every hold in GitHub #878 is a whole number of 1 s
  frames. Otherwise two mechanisms separate the engine from the equations in continuous time,
  and they are the profile's frame sampling (`DVG-000005`'s kind of cause, registered apart as
  `DVG-000016`: [decision 12](#decisions)), not the single-evaluation cause; no block rule
  removes them, because the block is not told `u` between frames.
  1. *The expiry is seen late.* `time >= pre(tNext)` becomes true at `tNext`, where a tool fires
     with the input it holds. The engine fires at the first frame at or after `tNext`, with that
     frame's `u`, and counts the next hold from that frame. `n = 2`, `holdDuration = 2.5`,
     `u = 0.6, 0.6, 0.6, 0.2`: the equations give `y = 2` at frame 3 (fired at 2.5 s on 0.6,
     next hold to 5.0 s), the engine 1 (fires at 3 s on 0.2, next hold to 5.5 s).
  2. *The tool fires again between frames, and its phase drifts.* Whenever
     `checkUpper or not checkLower` stays true on the held `u` (always at the top stage, where
     both thresholds are `staThr[n]`), the condition falls at each firing and rises again one
     hold later, so the tool fires every `holdDuration`, each firing moves `tNext`, and the
     hold's phase walks across the frame grid. The reviewer's counterexample: `n = 2`,
     `h = 0.01`, `holdDuration = 0.3`, `u = 0, 0.6, 0.2, 0.6`. The rule gives `0 2 1 2`; the
     equations give `0 2 2 2`, firing at 1.3, 1.6, 1.9 and 2.2 s, so frame 2 falls inside a hold.

  **The scale** (a model of the equations with `u` held between frames, written by the note's
  author; **not a tool run**). It reproduces the counterexample exactly. On 3000 random 15-frame
  traces per hold the rule differs from it on 0 at holds of 1.0 and 2.0 s, 92 at 0.5 s, 2764 at
  0.3 s, 2655 at 1.5 s and 2548 at 2.5 s (the reviewer's own model and traces: 0, 0, 94, 2247,
  2204, 2189). For a hold that is not a multiple of the frame period, matching the tool is the
  exception.

  **Why the limit is acceptable.** Under the rule the engine fires only at a frame time `t` with
  `t >= tNext`, and `tNext` is the previous firing's time plus `holdDuration`. So **two changes
  of `y` are never closer than `holdDuration`**, and **the effective hold is the first frame
  time at or after the firing time plus `holdDuration`**: it is the authored hold rounded up to
  the frame grid, never down. Equipment is not staged faster than authored. What differs from
  the tool is which sample an event takes and when: the engine's event is less than one frame
  after the expiry, on a newer sample.

  **The tool run** (GitHub #888,
  [verification evidence](../verification-evidence.md#integersstage-with-a-hold-off-the-frame-grid-against-openmodelica)).
  OpenModelica confirms both mechanisms, the counterexample and the late expiry. The run's
  tests establish from the engine's own output that it never changes `y` sooner than
  `holdDuration` after its own last change. The run also shows that
  the engine is not always the later of the two: because each engine hold is rounded up and
  both fire again at the top stage, the two firing sequences have different periods, and of 142
  engine changes on the 1 s runs 87 meet the tool's, 17 trail it, 26 lead it and 12 cross it.
  *Owner ruling (2026-12-02), on that evidence:* the accepted limit reads
  "The engine never changes stage sooner than `holdDuration` after its own last change (exact, by construction). Against a Modelica tool, a hold that is not a multiple of the frame period gives a different firing sequence; no bound on how far apart the two are is claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames at a 2.5 s hold on 1 s frames) are observations. A hold that is a multiple of the frame period is the documented way to follow the tool."
  "Exact" is to within the clock's rounding, since the block compares `t >= tNext` in `f64`
  (the tightest elapsed gap minus the hold is about -1.05e-15 s, on accumulated time). The
  longest lead is where the tool follows the engine to a stage it had not moved from; after a
  crossing it took up to 2.0 s. The limit is registered as `DVG-000016`, an accepted and
  documented limit, in its own PR after the fix re-blessed the two off-grid engine tables
  (GitHub #893): the 17 runs on 1 s frames that differ, each at a hold off the frame grid.
- **A nominal whole-frame hold that is not one in `f64`** ([decision 10](#decisions)). When the
  frame period is not a power of two, `t + holdDuration` can land one ulp after the frame it
  names. At 0.1 s frames and `holdDuration = 0.3`, `t(k) + 0.3 > t(k + 3)` at 350 of 1997 frames
  with `t(k) = k * 0.1` and at 1478 of 1997 with accumulated time (the reviewer's figures,
  reproduced exactly; the largest overshoot is 2.8e-14 s). There the engine waits one more
  frame, where the tool fires inside the 1e-6 s window `canonicalize.py` treats as the frame.
  At 1 s, 0.5 s and 0.25 s frames it does not happen. **This is today's behaviour too**: the
  comparison `t >= tNext` and the assignment `tNext = t + holdDuration` are unchanged, and the
  single evaluation and the rule fire at the same frames on such a trace (the script).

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

**Where it differs from the pulse rule, plainly.** The pulse rule settles a block's *inputs*:
`w` is the upstream cone with every pulse and sample false, and the block's own equations are
still evaluated once. This rule evaluates a block's own equations a second time. A reader could
call that a same-time evaluation inside the block, and the profile's sentence does not say "of
the schedule". So the build does not widen the sentence with a general licence. It adds a
narrow, enumerated one after it, in the wording the owner ruled ([decision 11](#decisions)):

> A class listed here may store, in its one update, the values its own equations settle to at
> the instant, by a fixed number of evaluations proven in its design note, reading only its
> frame inputs and its own state; the schedule is still evaluated once. Classes:
> `Integers.Stage`.

The three conditions are the ones section 2 relies on: a fixed count with a proof (two, section
2.1), nothing read but the frame's inputs and the block's own state, and one evaluation of the
schedule. A class joins the list only through a design note that proves its count. The pulse
rule is not on the list and is cited apart, as input settling: it changes which value of an
event input a block compares, not how often a block evaluates.

The build also adds a section "`Integers.Stage`" to the execution profile with the rule of
section 2 as a boundary table, a paragraph in "Conformance boundary" for the OpenModelica check
and `DVG-000015`, and nothing in "Snapshots": HostTick v1 remains one profile, the execution-state
ABI revision stays 1, and no profile identity is added.

## 5. State contract and versioning

> Historical validation policy: [restored clock](restored-clock.md) supersedes the
> #892 latch exception and its liveness and test expectations. Capture and restore
> now refuse a positive-hold latch at either sign, including at its own deadline.

> Since issue #1231 the block stores seven words: the previous time (word 7 below) is the
> engine's previous accepted time, read from the frame driver and supplied to the validator.
> Words 0 to 6 are as this note describes them.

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
equality for a region whose previous time is set (owner ruling, [decision 5](#decisions)).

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
refuses such a build's snapshot only in the firing frame's state. It accepts the other two
shapes the previous meaning writes:

- **The condition left true after the hold has run.** The previous meaning never saw the
  condition fall after a firing, so once `tNext` had passed it stored word 6 true with word 7 at
  or after word 1. The equality holds there, but this build stores word 6 true only where
  `tNext + holdDuration == tNext`, that is, where the hold cannot move the clock (hold 0, or one
  as small as `1e-300`). The reasons:
  - the first frame stores `t0 >= t0 + holdDuration`;
  - a firing frame stores the settled condition, which reads `t >= t + holdDuration`;
  - a quiet frame cannot turn a false condition true without firing.

  The seeded sweep asserts this at every frame. Restored into this build, the block
  misses the firing owed at the end of that hold and fires next on a rising edge of the
  condition. Where the two thresholds differ the checks can make the condition fall and rise
  again (`alternate` after frame 2, words `1, 2.0, 0.5, 0.0, 1, 1, 1, 2.0`: `y` goes 1, 2, 2 on
  the next frames, one firing late). Where they coincide (the top stage) the condition cannot
  fall, so `y` keeps its stage for good. `alternate` at a 1 s hold, captured
  after frame 5 by the previous meaning (words `2, 5.0, 0.5, 0.5, 0, 0, 1, 5.0`), passes the
  validator and stays at 2 on every later frame, where this build run from the start gives
  `2 2 1 1 1 2 1 …` from frame 6.
- **Check words left against the old thresholds** (the only difference at hold 0). These
  cannot be told from settled ones without `u`.

The validator holds the words to one another, not to the instance's parameters, and it has
other blind spots, older than this build. A region that passes it can still do these things:

- word 0 can hold any `i64`, which is emitted as `y` until the next firing;
- `tNext` far in the future or `+inf`, with word 6 false, means the block never fires again,
  so `y` is frozen at whatever word 0 holds;
- `tNext` in the past lets the next change come sooner than `holdDuration` after the last
  one.

`integers_stage_state_tests.rs` pins each of these as accepted. Issue #892 adds checks that
read the parameters: word 6 true only where the hold cannot move the clock, `tNext` at most one
hold past the stored time, and word 0 in range.

*As built (issue #892).* The contract reads the instance's parameters through the block's own
`validate_state`, as `SampleTrigger`'s does, so no shared signature, blob byte or snapshot byte
moves; it is `blocks/state_contract_stage.rs`. Four checks follow the equality. Three are proven
against `next_state` by induction over frames: the first frame's region passes, and a frame at
or after word 7 writes a passing region from any passing one. The fourth was added after the
deep review of GitHub #896, by the owner's ruling of 2026-12-03 on issue #892, and refuses one
class of region the block writes; it is the only check that can make a later capture or restore
refuse what the block wrote.

- **Word 6 true only where the hold cannot move `tNext`**: if word 6 is true and
  `holdDuration > 0`, then `word 1 + holdDuration == word 1`. The three reasons given above for
  the condition left true are the proof. The first frame and a firing frame store
  `t >= t + holdDuration` with `tNext = t + holdDuration`, which for a positive hold makes
  `tNext == t`; a quiet frame keeps both words. The issue proposed the check without the guard
  `holdDuration > 0`. The two agree on every hold the loader admits; the guard keeps the check
  sound for a negative hold, which a blob executes as written and whose first frame can store
  word 6 true.
- **Word 6 not true behind a far-past `tNext` at a time the hold moves**: if word 6 is true and
  `holdDuration > 0`, then not all of `tNext < 0`, `tNext < word 7` and
  `word 7 + holdDuration != word 7`. The review found that the first check passes word 6 true
  at a `tNext` far in the past (`-1e300`, say) with word 7 at an ordinary time: the hold cannot
  move that `tNext`, the bound below has no lower side, and where no input can make the
  condition fall, which is wherever the upper threshold is not above the lower (for example at
  stage 0, at the top stage, before the first firing, and, for `n` above about `2^53`, at a
  middle stage whose two thresholds round to the same `f64`), `y` then stays for good at any
  hold. No sound check refuses it, because the block writes it: by the first check's argument,
  word 6 true means `tNext` is the time `s` of the first frame or the last firing, which the
  hold cannot move, and word 6 has been true since. So the block writes a
  refused region exactly when a run starts or fires at a negative `s` the hold cannot move,
  latches there and later stands at a time the hold moves, with nothing else refused (a run that
  starts at or after 0 never stores a negative `tNext`). The hold cannot move a negative `s`
  only if `|s| > holdDuration * 2^53`, and cannot move any time with
  `|t| >= holdDuration * 2^54`: at 1 s the latch times nearest 0 are `-(2^53 + 4)` s and every
  `-(2^53 + 4k)` (ties, rounded to the even significand), about 285 million years before time
  0; at 1 ns, every time before `-2^24` s, about 194 days. Such a run cannot be captured or
  restored once it stands at a time the hold moves; the engine runs on, and the block is latched
  in it as at every time the hold cannot move.
- **`tNext <= word 7 + holdDuration`**: equal after the first frame and after every firing
  frame, and the bound only grows on a quiet frame, since frame times never go back and
  rounding is monotone. Where the sum rounds to `+inf` it accepts any `tNext`, `+inf` included,
  and the block stores `+inf` there itself.
- **The stage and its thresholds are a triple the block assigns**, bit for bit:
  `(pre_y_start, +0, +0)` before the first firing; `(y, staThr[y + 1], staThr[y])` for `y`
  from 1 to `n - 1`, and `(n, staThr[n], staThr[n])`; `(0, +0, staThr[k])` for any `k` from 1
  to `n`, because a firing to 0 keeps the lower threshold it found. Whether a lower threshold
  is some `staThr[k]` is a binary search of at most 63 steps. This is the issue's "word 0 in
  range" with the thresholds added: an upper threshold far above and a lower one far below make
  the condition false for every finite `u`, which froze `y` as a `tNext` of `+inf` did.

The three sound checks pass every region the block writes, except at a NaN or `-inf` hold,
which only a direct construction holds, or a negative hold whose sum with a frame time overflows
to `-inf` (a blob's `-f64::MAX`, which it executes as written, at a frame at `-1e300`); each
writes a `tNext` the contract's domain refuses.

Two checks were considered and rejected. A lower bound on `tNext` with word 6 false: a run that
started earlier writes any `tNext` up to the bound, and the "hurried" words of the tests are such
a run's. A check of words 4 and 5: the input is not stored, and runs write every pair. The one
pair a band argument might refuse, `checkUpper` true with `checkLower` false, a run with
`h = 0.01` writes at stage 0, whose upper threshold is 0 and whose lower one is kept from an
earlier stage (`n = 2`: a firing from stage 2 to 0 at `u = -0.5`, then `u = 0.2` within the
hold), and a negative `h` (a direct construction, or a blob, which executes it as written)
writes it at the first frame. A wrong pair neither freezes `y` nor beats the hold; it moves the
next firing by as long as `u` stays in a band.

With the four checks, every region that passes and whose stored time the hold moves fires at the
frame one hold later, given an input past the thresholds (2, or -1 at the top stage), unless its
word 6 is true, and then it is the block's own tie latch: a positive `tNext` the hold cannot
move, at least `holdDuration * 2^53`, and a word 7 in its binade at which the hold is exactly
half an ulp of both, `tNext`'s significand even and word 7's odd (1 s at `2^53`, then a frame at
`2^53 + 2`, `2^53 + 6` or `2^53 + 1000002`); the hold moves word 7 to a time it cannot move. The
argument asks nothing at a hold of 0 (the block latches at every time, as `Stage.mo` does), at a
negative hold, at a stored time the hold cannot move, or where one hold later is past the frame
driver's bound on `|t|`. A latch is left only once the input brings the checks to upper false
and lower true, which no input does where the upper threshold is not above the lower.

A region that passes can still bring the next change sooner than `holdDuration` after the last
change before the restore, once, with word 6 false; hold a wrong stage in `0..=n` with its own
thresholds until the next firing; carry any check pair word 6 agrees with; and, at a stored
time the hold cannot move, enter the block's own latch. One freeze remains open to a host. A
snapshot whose own clock is a time the hold cannot move, with word 6 true, passes every check,
being the block's own latch at its own time (a run at `-1e300` s with `n = 2` and a 1 s hold
writes `[2, -1e300, 0.5, 0.5, 1, 1, 1, -1e300]`). The restore bounds only the clock's magnitude,
and the frame driver takes a later frame at an ordinary time; from then `y` stays latched, for
good where the upper threshold is not above the lower, and check 4 refuses every later capture.
It takes a host that restores a snapshot whose clock is that far from the present; the clock and
a snapshot's authenticity are the host's (`docs/host-responsibilities.md`).

The proof by test is the seeded sweep (every region of its 4,000 traces is accepted)
and 20,000 drawn regions at nine stage counts up to `i64::MAX`, starts at far-past times and
frames that jump to 0 s and 1000 s (`integers_stage_state_closure_tests.rs`): every one of the
3,489 accepted ticks up to three frames and is accepted again, but for 316 runs into the far-past
latch, each asserted to be exactly that class, and every accepted region whose stored time the
hold moves fires one hold later, but for 43 tie latches. `integers_stage_state_latch_tests.rs`
pins the class, its edge at each worked hold, the tie latches at `±2^53` and the stages no input
moves once latched. `oce-api`'s `stage_settled_state.rs` refuses each new case on the facade's
restore path, leaving the target at its load state, and on the decoded blob's; shows capture
refusing the far-past latch a run writes while the engine runs on; and pins the freeze above: a
snapshot captured at `-1e300` s restores, stays at the top stage from a frame at 1000 s on, and
cannot be captured.

**What moves, and what does not.**

- **Blob bytes do not move.** The class signature hash (`blocks/class_signature.rs`) covers
  the class path, the resolved kind, `state_len` and `state_contract_revision`, the ports and
  their names, the naming policy and flags, every parameter rule and every parameter default.
  This build changes none of them, and a blob records an instance's word count and
  initial-state CRC, not behaviour; `init_state` is unchanged. Content ids do not move.
  `class_signatures.tsv`'s `Stage` row stays. **A note for issue #879**: its `holdDuration = 0`
  warning, if built as a `ParamRule`, would move this hash and every blob and content id with a
  `Stage`; built as a validator diagnostic outside the rule list it would not.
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
  words) and
  `a_hold_up_to_the_frame_period_acts_as_a_zero_hold_once_an_event_has_fired`, whose trace at
  a 1 s hold becomes OpenModelica's `0 1 2 1 2 1 2 2 1 1 1 2 1 2 ...` and at hold 0
  OpenModelica's `0 1 2 2 ...`; at 0.5 s the script gives the 1 s trace (a hold that ends
  between frames, so section 2.3 applies and no tool run stands behind it). Its two neighbours
  (a start above `h`, a 2 s hold) keep their outputs. `stage.engine.csv` is rewritten with
  `OCE_BLESS_STAGE=1`. The block's rustdoc section
  "Known difference from a Modelica tool", the `pitfall` note on `holdDuration` in `oce-vocab`
  with its `engine_agreement` test, and the `open_modelica_stage.rs` paragraph of `TESTING.md`
  lose the single-evaluation difference. `integer_stage_future_deadline_continues_bit_exactly`
  in `oce-api` should keep passing (it asserts word 1 only).

## 6. What stays upstream's behaviour

- **The `holdDuration = 0` latches.** Where OpenModelica and the engine agree today they agree
  under the rule: at the top stage both thresholds are `staThr[n]`, so once the two checks are
  equal the condition is `c or not c`, true for good, and with no hold nothing makes it fall;
  likewise after an entry to `y = 0`, and when `u` starts above `h`. The rule does not touch
  that, and the tool shows it. **A fourth latch, which GitHub #878 did not run: a start below
  `-h`.** At frame 0 `checkLower` is false (`u >= 0 - h` fails), so at hold 0 the condition is
  true from initialisation and never rises: `n = 2`, `pre_y_start = 1`, `u = -0.1, 0.3, 0.6`
  gives `y = 1` throughout under the rule, under iteration to a fixed point and in today's
  single evaluation (the script; no tool run), and with a 2 s hold the same trace stages. It
  joins the test plan and follow-up A, and is noted on issue #879 for the warning's text. Issue
  #879 adds the load-time warning. What the rule changes at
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

No other class needs this rule. The follow-ups, none fixed here, and where each stands after
the rulings of 2026-12-02:

- **A, in progress under issue #874** as its own change, so that section 2.3 is tool-backed
  before the fix ships. Run `Stage` in the pinned OpenModelica where section 2.3 predicts a
  difference, and pin or register it: holds of 0.3, 0.5, 1.5 and 2.5 s at 1 s frames, one of
  them on a run that stays at the top stage; a nominal three-frame hold at 0.1 s frames; `h` at
  both bounds (`0.001 / n` and `0.5 / n`); `n = 8`; and a start below `-h` at hold 0
  (section 6).
- **B, issue #884.** `SunRiseSet`: decide from `computeSunRise` and `computeSunSet` whether the
  returned instant can be at or before `time` (a `timZon` far from `lon`), where upstream's
  `when` would never fire again and the engine recomputes at each frame.
- **C, issue #885.** No pilot under `tools/openmodelica-event-reference/events/` instantiates
  `TrueDelay` or `TrueFalseHold`, and the ones with a `TimerAccumulating` reset it with
  `t = 100`, so `passed` is never set before a reset. A delay or hold at or below the frame
  period, and a reset after `passed`, are where the source's shape would show. The reading above
  says the engine agrees; a pilot run would make that evidence.
- **D, issue #883.** Exact or tolerant expiry comparison for the dwell-time classes (`Stage`,
  `TrueDelay`, `TrueFalseHold`, `Timer`) together ([decision 10](#decisions)); not this build.

## 8. Test plan

By the four pillars of `TESTING.md`.

**1. Edge cases** (`blocks/integers_stage_tests.rs`, traces and state words):

- `holdDuration` equal to the frame period (the `alternate` trace) and twice it; a hold between 0
  and a frame (0.5 s at 1 s frames: every frame at or after the expiry re-arms); holds that are
  not a whole number of frames (0.3, 1.5 and 2.5 s, one at the top stage), pinned as the
  engine's own frame-sampled
  behaviour with section 2.3 stated in the test's comment; `holdDuration = 1e-300` behaving as 0.
- A frame period that is not a power of two with a nominal whole-frame hold (0.1 s frames,
  `holdDuration = 0.3`, times both as `k * 0.1` and accumulated): the frames where the expiry
  lands an ulp late are pinned, as decision 10 rules.
- No two changes of `y` closer than `holdDuration`, over a seeded sweep of holds, frame periods
  and inputs (the property of section 2.3).
- `n` above 4 (8 and 16, a ramp crossing one and several stages a frame); `n = 1`; a very large
  `n` (`i64::MAX`, and one near `2^53` where thresholds stop being distinct), with no panic and a
  bounded tick.
- The emitted `y` equals the stored word 0 after the update, at every frame of every trace
  above.
- `h` other than the default: the bounds `0.001 / n` and `0.5 / n`, and `u` exactly on, one ulp
  below and one ulp above `θ + h` and `θ - h` in the frame after a firing (the `band_two` shape).
- The zero-hold latches of section 6, unchanged, the start below `-h` among them;
  `pre_y_start` outside `0..=n`.
- A repeated timestamp with the same `u` leaves all eight words bit-identical, after a firing
  frame and after a quiet one; uneven steps.
- `u` NaN, `+inf` and `-inf` after a firing; a directly constructed `h < 0` and `h` NaN: the
  pinned outputs of section 3, no panic.
- The validator: the new equality accepts every state the block writes (a sweep) and refuses
  every state whose word 6 disagrees with words 1, 4, 5 and 7. It cannot see a changed `y` or
  threshold, or word 4 flipped while word 5 is false, and the tests say so; the corruption
  table's `Stage` row is extended with a word 6 case.

**2. Goldens.** `tools/golden-gen` gains scenarios for the four runs' shapes (`sampled_ramp` at
hold 0, `alternate` at hold 0 and at one frame, `band_two` at two frames) and one at `n = 8`,
compared bit-exactly by `per_block_integers.rs`; the five existing scenarios stay byte-identical.
The provenance count rises from 422 to 427, and the build PR updates every literal that pins it,
the one in `AGENTS.md` included (owner ruling, [decision 7](#decisions)).

**3. Oracle cross-checks.** `open_modelica_stage.rs`: the four runs flip from `Differs` to
`Equal`, so 29 runs are equal and `not_a_number` at hold 0 remains the one pinned difference;
`stage.engine.csv` is regenerated and its four columns equal OpenModelica's; the test's
`Evaluation::OnceAFrame` recurrence stays as the record of the engine before the change and the
assertion that it equals the engine is replaced by one that the iteration to a fixed point does,
on all 28 NaN-free runs. `DVG-000015` (the next free id: `DVG-000014` is registered, GitHub
#880), registered in its own PR before the build, is marked
resolved by the build with its earlier engine columns kept. A property test in `oce-blocks`
compares the block with a literal iterate-until-unchanged reference (test-only, bounded at three
evaluations, failing if the third changes anything) over a seeded sweep.

**4. Determinism.** The state-word trace test is re-pinned; a snapshot taken after a firing
frame restores and continues bit-exactly (`state_family_tests.rs`, with a hold of one frame);
the refusal test of section 5; the frame-digest and blob goldens are confirmed unmoved.

Docs in the build PR: the execution profile (section 4), `docs/verification-evidence.md`,
`TESTING.md`, the block's rustdoc, the vocabulary `pitfall` note on `holdDuration`, `CHANGELOG.md`, and this note's "As landed"
paragraph.

## Decisions

Where a decision is marked **Owner ruling (2026-12-02)** it is a ruling recorded on issue #874:
the two of that day on the evidence in GitHub #878 (fix to the tool's behaviour; design-note
first, as a block-level settled-value rule), and the six of that day on this note after its
independent review. The rest are this note's own. No question is left open.

1. **A block-level settled-value rule, no iteration.** *Owner ruling (2026-12-02):* "`Stage`
   stores the values its own equations settle to within its single evaluation, with no graph
   re-evaluation." `Stage` computes the checks and the condition a second time in a firing frame
   and stores those (section 2).
2. **It is a closed form, not a bounded loop.** The proof shows two evaluations suffice, so the
   code has no loop and no bound to reach.
3. **Outside the proof the same arithmetic runs and its output is pinned**: NaN `u`, and
   parameters only direct construction can hold (section 3).
4. **The frame's emitted `y` is the first evaluation's.** Only stored words 4, 5 and 6 change.
5. **The eight-word layout is kept, and the snapshot validator gains the equality on the stored
   condition.** *Owner ruling (2026-12-02):* "add the equality on the stored condition (word 6);
   the eight-word layout is kept." `state_contract_revision` stays 1 (standing rule 9); blob
   bytes, class signature hash and content ids do not move (section 5).
6. **No version bump here.** *Owner ruling (2026-12-02):* the fix lands "after #835's build
   bumps the workspace to 0.7.0". The build adds a refusal test of a `v0.6.0` `Stage` snapshot
   (standing rule 10).
7. **Five new goldens, and the count literals move.** *Owner ruling (2026-12-02):* "the build
   adds five scenarios that tell the old and new behaviour apart, and updates the literals that
   pin the provenance count of 422, the one in `AGENTS.md` included." The build PR makes that
   `AGENTS.md` edit. The note's own part: golden-gen's `stage_y` is rewritten in the same PR,
   from `Stage.mo` and this note, not from the block (sections 5 and 8).
8. **The NaN run and the zero-hold latches are unchanged.** *Owner rulings (2026-12-02), 3 and
   4 on the evidence:* the NaN run "stays pinned as it is and is out of the entry's scope", and
   `holdDuration = 0` "gets a load-time validation warning: its own issue" (#879, which now
   also carries the start below `-h`, section 6).
9. **No other class takes this rule** (section 7). *Owner ruling (2026-12-02):* the two
   follow-ups from that survey are filed, `SunRiseSet`'s next instant (issue #884) and
   OpenModelica pilots for `TrueDelay`, `TrueFalseHold` and a `TimerAccumulating` reset after
   `passed` (issue #885).
10. **The expiry comparison stays exact: `t >= tNext`, with `tNext = t + holdDuration` in
    `f64`.** *Owner ruling (2026-12-02):* "stays exact in this build. A tolerance policy for the
    dwell-time family (`Stage`, `TrueDelay`, `TrueFalseHold`, `Timer`) is its own issue" (issue
    #883). The options the ruling chose between:
    - *(a) Exact, as today* (ruled). Pre-existing behaviour, untouched by this fix. It is what
      the dwell-time classes do (`TrueDelay`, `TrueFalseHold` and `Timer` compare an elapsed
      time with `>=` and no tolerance). It keeps "no two changes of `y` closer than
      `holdDuration`" exactly, in `f64`. Its cost: at a frame period that is not a power of two,
      a nominal whole-frame hold lasts one frame longer on a share of events (section 2.3),
      where the tool fires at the named frame.
    - *(b) A relative tolerance*, `t >= tNext - 1e-9 * holdDuration`, after the ratio epsilon
      the periodic classes used at the time (now the relative term in the
      [periodic sample boundary rule](periodic-sample-index.md)). It fires at
      the named frame and matches the tool inside `canonicalize.py`'s window. It weakens the
      property to "never closer than `holdDuration * (1 - 1e-9)`", changes outputs of today's
      `Stage` that this issue did not ask to change, and leaves `Stage` unlike the other
      dwell-time classes unless they change too. Issue #883 decides it for the family.
11. **The execution profile gains the enumerated sentence.** *Owner ruling (2026-12-02):* add
    to `docs/execution-profile.md`: "A class listed here may store, in its one update, the
    values its own equations settle to at the instant, by a fixed number of evaluations proven
    in its design note, reading only its frame inputs and its own state; the schedule is still
    evaluated once. Classes: `Integers.Stage`." The build adds it after the HostTick v1 sentence
    on same-time evaluation (section 4); the pulse rule is not on the list.
12. **A hold that is not a multiple of the frame period is accepted as frame sampling.** *Owner
    ruling (2026-12-02):* "accepted as frame sampling (the `DVG-000005` kind), on the argument
    that the engine's effective hold is the authored one rounded up to the frame grid, so `y`
    never changes faster than authored. Pin the engine's behaviour, and say so in the execution
    profile and the `holdDuration` vocabulary note. The build is not held." The OpenModelica run
    of section 2.3's cases (follow-up A) "starts now as its own change, so the claim is
    tool-backed before the fix ships". It landed as GitHub #888, and the limit was revised on
    its evidence the same day (section 2.3, "The tool run"): no bound against the tool is
    claimed. Section 2.3's two counterexamples are tool-backed; its counts on random traces
    remain models. *Owner ruling (2026-12-02), on that evidence:* the limit is registered as an
    entry of its own, `DVG-000016`, "an accepted and documented limit", not the `DVG-000005`
    kind ("there the count of samples agrees; here firing counts differ widely"), after the fix
    re-blessed the two off-grid engine tables. Registered so in GitHub #893: open, scoped to the
    17 runs of the 1 s pilot that differ, its disposition quoting the revised limit. The six runs
    of the 0.1 s pilot that differ are outside it: their holds are whole numbers of frames, and
    they differ by clock arithmetic alone (decision 10).

**Order from here**, as the ruling gives it: this note merges; `DVG-000015` is registered in its
own PR; the off-grid tool run; then the fix, after issue #835's build bumps the workspace to
0.7.0.

## Not verified here

No engine code was built or run. The rule was checked by a script written from `Stage.mo` by the
note's author against GitHub #878's tables as merged (`1962c237`, byte-identical to the ones
checked first). The independent review of this note re-derived the rule with its own model and
reached the same counts; neither is a tool run beyond the tables. Every figure of section 2.3
(the counterexamples, the per-hold counts, the `f64` landing counts) and the start-below-`-h`
latch of section 6 came from models of the equations, not from OpenModelica, when this note
was written; the OpenModelica run of GitHub #888 has since confirmed the two counterexamples
and that latch, and measured the rest on its own traces (the per-hold counts on random traces
and the `f64` landing counts at 1997 frames remain models). Section 7 is a
reading of sources. That the five existing goldens, the frame digests and the blob goldens do
not move is inferred (the script for the goldens, a class-path search for the rest), and so is
the refusal sequence of section 5, which depends on what issue #835's build lands. The Modelica
semantics of `when` and `pre` at an event are paraphrased, not quoted from the specification.
