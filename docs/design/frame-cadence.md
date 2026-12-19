# Frame cadence: nominal instants and frame continuity for a host

**Design note for [#1239](https://github.com/jscott3201/open-control-engine/issues/1239) and
[#1190](https://github.com/jscott3201/open-control-engine/issues/1190).** Both serve a host that
runs frames on a fixed period. #1190 asks for the nominal instant `t0 + k·period` of a frame;
#1239 asks for a Boolean that tells a rule whether an observation was lost since the previous
frame. Both were pulled forward on 2026-12-18 as priority work for hosts that embed the engine,
outside the release themes. This note changes no code, golden or published claim. Its build is
the five steps of §7, and §8 lists what the owner has to decide first.

Settled by the owner and not argued here:

- **Frame continuity is an ordinary Boolean input** (decision on #1239, from
  [open-control-library#285](https://github.com/jscott3201/open-control-library/issues/285)):
  true when no scheduled observation was missed since the previous frame. The engine does not
  inject it. A host supplies it, and the engine ships a helper so the logic is tested in one
  place.
- **A host should be able to stamp frames with nominal instants** without writing the arithmetic
  itself (decision on #1190).
- **Time is host-supplied `f64` seconds**, and the engine never reads a clock
  ([host responsibilities](../host-responsibilities.md#time-is-host-supplied)). Formats stay at
  revision 1 until 1.0.0 (AGENTS.md rules 9 and 10).
- **Leverage crates are outside the 1.0 API freeze; `oce-api` is inside it.**

**What CDL says.** OBC §7.16 gives the model of computation: a variable keeps its value until it
is changed, and computation at an instant takes no time. A sequence therefore cannot tell a fresh
sample from a held one, and the language has no notion of a missed sample. Knowledge of a lost
observation has to arrive from outside the graph, as a value on an input. Section numbers are the
public OBC specification's; the project has not read the text of ANSI/ASHRAE Standard 231-2026,
and nothing here is a claim about it.

**How this was checked.** The rule of §1 was run by a throwaway Python model, kept out of the
tree, against the frame shapes of the Library's two disputed witness classes and against random
drops under jitter (§1.4). The precision bound of §3.1 was checked against exact rational
arithmetic. Neither is an engine run. §9 lists what is argued and not verified.

**The consumer.** The Library's event counters v2
([open-control-library#286](https://github.com/jscott3201/open-control-library/pull/286), a
draft not yet independently reviewed) read the flag as `SoftwareSignal__frame_continuity`. False
resets a ring of age timers and gates persistence. Saying false when nothing was missed costs
NO_EVAL and is never unsound; saying true after a miss is the one silent failure. Its sixth
question for the owner, the helper's jitter tolerance, is answered in §1.4.

## 1. Definitions

### 1.1 Cadence, instant, window

| Term | Meaning |
| --- | --- |
| **Cadence** | What a host declares about its own observation schedule: an origin `t0` and a period `T`, both model seconds, and a tolerance `J`. |
| **Instant** `s_k` | `t0 + (k as f64) * T` for `k = 0, 1, …`, computed with one rounding of the product and one of the sum (§3.1). The formula of the [host responsibilities](../host-responsibilities.md#time-is-host-supplied) and of `oce-replay`'s `TimeBase::Grid`. |
| **Tolerance** `J` | How far from its instant a frame may lie and still count as that instant's observation. `0 <= J <= T/2`. The default is `T/2` (§1.4). |
| **Window** `W_k` | The closed interval `[lo_k, hi_k]`, with `lo_k = s_k - J` and `hi_k = s_k + J`, each rounded once. |
| **Frame time** | The model time of a frame the engine accepted, as the host submitted it. |
| **Phase** | Where in the period a host's frames land: `t0` modulo `T`. A host that polls on the minute and one that polls at half past the minute have the same period and different phases. |

### 1.2 The rule

> A frame is **continuous** when no window lies wholly between it and the previous accepted
> frame, and the host has reported no break since that frame. The first frame a tracker sees is
> continuous unless a break was reported before it.

Formally, for accepted frame times `t_(n-1) <= t_n` and computed window ends, frame `n` is
continuous if and only if no break was reported after frame `n-1` was accepted, and there is no
`k >= 0` with

```text
t_(n-1) < lo_k   and   hi_k < t_n
```

Both comparisons are exact comparisons of `f64` values. A frame exactly on a window end is inside
the window. A test can check the rule with a brute-force enumeration of `k` over the interval,
independently of the helper's search (§7.1).

Frames are compared with windows, not with each other, so the rule never asks which instant a
frame "was meant for". Two frames in one window, an extra frame between windows and an equal-time
frame never make a frame read false; only an empty window between two accepted frames, or a
report, does.

### 1.3 The causes

The issue names four causes. Two show in the frame times; the others only the host knows, so it
**reports** them, and the next frame reads false whatever the times say.

| Cause | What happened | Seen in the times? | What the host does |
| --- | --- | --- | --- |
| **Missed poll, no frame** | The host ran no frame for an instant (the poll failed, the process stalled, the frame was refused and not retried). | Yes: that instant's window lies between two accepted frames. | Nothing. |
| **Missed poll, frame on held values** | The host ran the frame at the instant, but on a held or default value for at least one input. | No: the window holds a frame. | Reports `MissedPoll` before the frame. |
| **Lapsed subscription** | An input arrives by subscription (change of value) and the subscription lapsed; frames kept running on the last value. | No. | Reports `LapsedSubscription` at the first frame after it knows. |
| **Restore after a gap** | The engine's state was restored from a snapshot after downtime. | Yes, if the tracker's state was restored with it (§3.2): every window in the downtime lies between the restored last frame and the first new one. | Restores the tracker's state, or reports `Restore` if it did not keep it. |
| **Re-anchor** | The host called the re-anchor of [#1167](https://github.com/jscott3201/open-control-engine/issues/1167) (`reanchor(t_a)` in the [audit's §4](cdl-semantics-audit.md), name illustrative): no block evaluated the interval. | No: the host's frame times run on, and the interval may hold no missed instant at all. | Reports `Reanchor`. A re-anchor always breaks continuity (§6). |

A host whose inputs arrive on several schedules keeps one tracker per schedule and supplies the
conjunction. A host running several engines keeps one tracker per engine, because each engine
accepts and refuses its own frames.

### 1.4 Jitter tolerance and phase

`J` decides whether a frame counts as its instant's observation. The guarantee is:

> If every frame lies within `J` of its own instant and farther than `J` from every other
> instant, every frame after a dropped instant reads false, and no other frame does.

With `J = T/2` the condition is jitter below half a period, the weakest a fixed cadence allows, so
the default is `T/2`: every frame counts for its nearest instant. A smaller `J` trades
availability for robustness. A frame later than `J` then counts for no instant and itself reads
false, since its own instant's window lies wholly before it (never unsound), and a frame would
have to stray past `T - J`, not `T/2`, to land in another instant's window and mask a drop there.
A host that stamps nominal instants (§3.1) can use any `J >= 0`, because its frames sit on the
instants exactly.

**Phase is part of the declaration.** The windows are centred on the host's own instants, not on
the sample grid of a rule. This is what settles the Library's question 6. Its draft measured two
scratch helpers. One took each frame to the nearest instant of the sample grid; the other took one
frame per period cell. Each lost one class of committed witnesses:

| Witness class (SCHEMA) | Its host | Declared with the grid's phase, `J = T/2` | Declared with the half-tick phase, `J = T/2` |
| --- | --- | --- | --- |
| `float_noise`: frames 1e-8 s around each sample instant | phase 0 | 0 of 1,999 frames false | 499 false |
| `jitter_half_tick`: frames within 29 s of each half tick, 60 s period | phase `T/2` | 511 of 2,000 false | 0 false |

(The throwaway model, 2,000 frames of each shape.) The nearest-instant helper is this rule with
`t0` on the grid; the one-frame-per-cell helper is this rule with `t0` half a period off it. Each
witness keeps its verdict when it declares the phase its host actually has, so no tolerance has to
choose between them: a witness file carries its host's cadence beside the continuity column. The
same model dropped 5 % of frames at random under jitter of 25 s (phase 0) and 29 s (phase `T/2`)
on a 60 s period: every frame after a drop read false and no other frame did, over 3,791 frames.

**A worked example.** `T = 300 s` and frames at 299, 301, 899, 901, 1499 and 1501 s, the Library's
"2 s and 598 s apart". Declared with `t0 = 150 s` (the host's phase), every frame lies within 149 s
of its own instant (150, 450, 750, …) and all six are continuous: nothing was dropped, the host's
clock simply has long and short intervals. Declared with `t0 = 0`, the windows of 600 and 1200 s
lie wholly between 301 and 899 and between 901 and 1499, so 899 and 1499 read false.

**A host without a fixed phase.** A loop that sleeps a period after each frame drifts against any
`t0 + k·T`, and the rule then reads one spurious gap each time the drift passes a window. Such a
host, and a host driven only by change-of-value notifications, uses the tracker without a cadence
(§3.2): continuity is then exactly "no break reported", and the host reports each lost
observation. A maximum-interval rule is not proposed: under jitter it cannot tell a dropped frame
from a slow one.

### 1.5 What the flag does not say

It is not data quality: a continuous frame can carry a stale or implausible value, and the
[fail-safe duties](../host-responsibilities.md#the-engine-implements-no-fail-safe-policy-of-its-own)
are unchanged. It does not reveal an event that starts and ends between two frames; that is
inherent to sampled data. It does not change how the engine evaluates anything: the engine sees
one more Boolean input.

## 2. Where the helpers live

Constraints: no async runtime below `oce-api`; no clock read inside the engine; deterministic; a
`no_std` posture where the facade has one (`oce-api` has none; the `no_std` entry is the blob
`Executable` in `oce-graph`); and the freeze line above. A host wants these from its first
release.

| Option | Who can link it | Stability | Fit |
| --- | --- | --- | --- |
| **(a) A new leverage crate, `oce-cadence`** (recommended) | Any host, facade or blob: `#![no_std]`, no allocator, no dependencies. A future `oce-py` or `oce-wasm` wraps it as it wraps the facade. | Outside the 1.0 freeze. Before 1.0 the same as the facade: nothing is frozen and a host pins an engine commit. After 1.0 it can follow what hosts and the Library learn, each break with a changelog entry and migration steps. The rule itself is held by golden tests in any placement. | Host policy stays above the facade, beside `oce-replay`: the [host responsibilities](../host-responsibilities.md#native-complete-frames-and-the-host-delivery-boundary) keep scheduling and the wall-clock mapping host-owned. #1239 already says "a helper above the facade". |
| (b) A module of `oce-api` | Facade hosts only (`oce-api` is `std`). | Inside the freeze: a `cargo public-api` baseline at 1.0, so any later change is a facade break. | Puts a host's schedule declaration and tolerance into the engine's surface. #1190 says "a small facade helper"; the two issues name different layers. |
| (c) Instants in `oce-api`, continuity in a leverage crate | Facade hosts only for either. | Split. | One concept in two places; the tracker depends on the cadence. |
| (d) Start `oce-host` now | Any host that accepts `oce-host`'s dependencies. | Outside the freeze. | `oce-host` is the M6 reference host (status and roadmap), planned to carry a BOPTEST client and a runtime; an embedded host should not link those for two small types. If M6 comes, it depends on `oce-cadence`. |
| (e) A core crate (`oce-graph`) | Any host. | Inside the engine's own rules. | The core four are the engine; a host's cadence is not engine semantics. |

**Recommendation: (a).** One crate, `crates/leverage/oce-cadence`, holding both helpers. It obeys
the leverage rule trivially (it depends on no `oce-*` crate; its tests take `oce-api` as a
dev-dependency to hold its copy of `MAX_FRAME_TIME_MAGNITUDE` equal to the facade's). It is
`#![no_std]` and `#![forbid(unsafe_code)]` with no `alloc`: the compiler then refuses any `std`
path on every build, so the posture needs no extra CI cell. It uses only `f64` addition,
subtraction, multiplication, division, comparison and float-to-integer conversion, which are
correctly rounded on every target, and Rust never fuses a multiply and an add on its own, so its
results are the same bits everywhere.

It is the first leverage crate built to be linked into a running host. `oce-replay`'s manifest and
the replay note's decision 22 say "a leverage crate is never embedded"; that remains true of the
others, and this crate keeps embedding cheap by having no dependencies.

## 3. The API

Names are the lead's to settle in the build; the shape is what this note proposes.

### 3.1 `Cadence`: nominal instants (#1190)

```rust,ignore
pub struct Cadence { /* t0, period, tolerance */ }

impl Cadence {
    /// The cadence `t0 + k * period`, tolerance `period / 2`.
    pub fn new(t0: f64, period: f64) -> Result<Cadence, CadenceError>;
    /// The same cadence with tolerance `J`, `0 <= J <= period / 2`.
    pub fn with_tolerance(self, tolerance: f64) -> Result<Cadence, CadenceError>;
    /// Instant `k`: `t0 + (k as f64) * period`, one rounding of each operation.
    pub fn instant(&self, k: u64) -> Result<f64, CadenceError>;
    /// Where a reading in model seconds falls.
    pub fn locate(&self, time: f64) -> Result<Slot, CadenceError>;
}

pub enum Slot {
    /// `time` lies in instant `index`'s window: stamp the frame with `instant`.
    OnTime { index: u64, instant: f64 },
    /// `time` lies in no window: before the first instant's window, or between two windows
    /// (possible only when the tolerance is below half a period). `before` is the last
    /// instant whose window ended before it, if any.
    OffTime { before: Option<u64> },
}

/// Model seconds of a signed nanosecond offset from a run origin: whole seconds plus the
/// fraction over 1e9, each converted once and summed once (moved from `oce-replay`, §4).
pub fn seconds_from_nanos(offset: i128) -> f64;
```

**Errors** (`CadenceError`), each atomic: `t0` not finite or beyond `MAX_FRAME_TIME_MAGNITUDE`;
`period` not finite or not above zero; tolerance not finite, negative or above `period / 2`; an
index above 2^53 (where `k as f64` stops being exact); an instant beyond
`MAX_FRAME_TIME_MAGNITUDE`; an instant less than four units in the last place after the one before
it (the clock cannot resolve the period there; the host responsibilities already ask for steps of
at least four units); a non-finite reading.

**From a frame count.** `instant(k)`. `k` counts instants since `t0`, not frames executed: a host
that skips a frame still advances `k`. Use it where the scheduler guarantees the instant (a
simulation, a replay, a hard real-time loop). A host whose frames can be late uses `locate`, which
sees a skip.

**From a wall time and a period.** The host converts its clock reading to model seconds on the
same time base (its run origin), for UNIX nanoseconds by subtracting the origin in integers and
calling `seconds_from_nanos`, then calls `locate`. The reading only classifies the frame; the stamp
always comes from `instant(index)`, so the reading's rounding and jitter never reach the engine.

| Reading | `locate` | Stamp | Continuity at that frame |
| --- | --- | --- | --- |
| In window `k`, first frame there | `OnTime { k }` | `s_k` | By the rule (true unless a window was skipped or a break reported) |
| In window `k` again (a second frame for one instant) | `OnTime { k }` | None: do not run it. An equal-time frame advances state again ([one call is one transition](../host-responsibilities.md#one-call-is-one-hosttick-transition)). | Not asked |
| Late past `hi_k`, before `lo_(k+1)` (only with `J < T/2`) | `OffTime { before: k }` | Its own reading, or none until the next instant; never an instant whose window does not hold it | False if run: window `k` lay wholly before it |
| Past one or more empty windows | `OnTime` of the window it lies in | That window's instant | False |
| In two windows at once (a shared end at `J = T/2`, or rounding) | The nearer instant; an exact tie goes to the later | That instant | By the rule |

**Precision on a large clock.**

- The stamp is recomputed from the integer `k` every time, never accumulated. For `t0 >= 0` it is
  within one unit in the last place of the exact `t0 + k·T` of the two `f64` values (checked against
  exact rationals: worst 0.95 units over 140,000 cases from `t0` of 0 to 1.7e9 s, periods from 1 ms
  to 300 s and `k` below 2^40); for a negative `t0`, within one unit of the larger of `|k·T|` and
  `|s_k|`. Adding the period instead (`t += 0.1`) is 5.7e-5 s off after 600 frames from 1.7e9 s.
- The same formula is what `oce-replay`'s grid and any other language compute from the same two
  `f64` values, so a live host, a replay and a Python notebook stamp the same bits.
- A run origin near the start keeps the unit small: 2.4e-7 s at UNIX epoch seconds (1.7e9),
  3.7e-9 s a year into a run, 1.5e-11 s within a day. The minimum step at 1.7e9 s is 9.5e-7 s.
- `k` is exact to 2^53, which is 28 million years at a 0.1 s period.

### 3.2 `FrameContinuity`: the flag (#1239)

```rust,ignore
pub struct FrameContinuity { /* cadence, last accepted time, pending report */ }

pub enum Break { MissedPoll, LapsedSubscription, Restore, Reanchor, Refused, Other }

pub struct Verdict {
    pub continuous: bool,
    /// Windows that lay wholly between the previous accepted frame and this one.
    pub missed: u64,
    /// The report pending at this frame, if any.
    pub reported: Option<Break>,
}

pub struct ContinuityState { pub last: Option<f64>, pub pending: Option<Break> }

impl FrameContinuity {
    pub fn new(cadence: Cadence) -> FrameContinuity;
    /// No cadence: continuous exactly when no break was reported.
    pub fn without_cadence() -> FrameContinuity;
    pub fn resume(cadence: Option<Cadence>, state: ContinuityState)
        -> Result<FrameContinuity, ContinuityError>;
    pub fn state(&self) -> ContinuityState;
    /// The next frame reads false. A later report replaces the cause, never the effect.
    pub fn report(&mut self, cause: Break);
    /// The verdict for a frame at `time`. Pure: it changes nothing.
    pub fn verdict(&self, time: f64) -> Result<Verdict, ContinuityError>;
    /// The engine accepted the frame at `time`: record it and clear the report.
    pub fn accept(&mut self, time: f64) -> Result<(), ContinuityError>;
}
```

**Two phases.** `verdict` comes before execution, because the flag is one of the frame's inputs;
`accept` comes after the engine accepted the frame. A refused frame leaves the tracker as it was,
so a corrected retry at the same time gets the same verdict, and a frame given up on shows as an
empty window at the next accepted frame (or, without a cadence, needs `report(Refused)`).

**Errors** (`ContinuityError`), each leaving the tracker unchanged: a non-finite time; a time
before the last accepted one (`Regression`, as the engine's `TimeRegression`); a cadence error
from the window search (an index past 2^53).

**State between frames.** Two values: the last accepted frame time and the pending report. The
cadence is configuration. Neither value belongs in the engine's state snapshot: the snapshot is the
engine's own revision-1 bytes, and this tracker is host code above the facade. The host keeps the
two values in the envelope it already owes beside each snapshot
([persist engine state](../host-responsibilities.md#persist-engine-state-outside-the-engine)) and
resumes from them after a restore; the restored last time then makes every window of the downtime
an empty window, which is the "restore after a gap" cause. A host that did not keep them starts a
new tracker and reports `Restore`, which costs the rule one validity window and is never unsound.
Changing the declared cadence is itself a break.

**The search.** The first window after the previous frame is estimated from `(t - t0) / T` by a
float-to-integer conversion and then fixed by exact comparisons of computed window ends with its
neighbours, so the verdict never depends on the estimate's rounding. Its cost is constant in the
length of the gap.

**A host loop**, with the host's own I/O elided:

```rust,ignore
let cadence = Cadence::new(0.0, 60.0)?;           // polls every 60 s from the run origin
let mut continuity = FrameContinuity::new(cadence);
let mut last_stamp = None;
loop {
    let reading = seconds_from_nanos(now_nanos() - origin_nanos);
    let Slot::OnTime { instant, .. } = cadence.locate(reading)? else { continue };
    if last_stamp == Some(instant) { continue; }   // one frame per instant
    if !poll_inputs(&mut values) { continuity.report(Break::MissedPoll); }
    values[continuity_slot] = Value::Boolean(continuity.verdict(instant)?.continuous);
    if engine.execute_slots(&slots, instant, &values).is_ok() {
        continuity.accept(instant)?;
        last_stamp = Some(instant);
    }
}
```

## 4. `oce-replay`'s skip records

A replay trace has one row per attempted frame with a status byte (replay note decision 18).
Rows project into the tracker in order:

| Row status | Engine accepted it | Tracker | Flag on the row |
| --- | --- | --- | --- |
| `Executed` | Yes | `verdict(t)`, then `accept(t)` | The rule's verdict |
| `Substituted` (an input held or defaulted) | Yes | `report(MissedPoll)`, `verdict(t)`, `accept(t)` | False |
| `Skipped` (`SkipFrame`) | No | `report(MissedPoll)` | None: no frame |
| `RefusedMissing` | No | `report(MissedPoll)` | None |
| `RefusedEngine` | No | `report(Refused)` | None |

A `Substituted` row counts as a missed poll because under the grid a sample is current only for
the tick interval it arrived in, so a hold is exactly an observation the interval did not get
(replay note decision 11; a step-list source never holds). Under `TimeBase::Grid { t0, step }` the
cadence is the grid's, `(t0, step)` with `J = step / 2`, and the rows sit on the instants. Under
`TimeBase::Recorded` the caller declares a cadence, or the projection uses statuses alone.

Two surfaces, one rule:

- **After a run:** `continuity_column(&trace, cadence) -> Vec<Option<bool>>`, one entry per row,
  `None` where no frame was accepted. This is how a Library witness gets its continuity column.
- **During a run:** `ReplayOptions::continuity` names a required Boolean input; replay fills it on
  every row from the tracker before submission (the row's substitution is known by then) and calls
  `accept` after an accepted frame. The map resolves that input as supplied by replay and refuses
  a source column for it. With input columns kept, the trace records each value, and the column
  equals what `continuity_column` computes from the same trace.

`oce-replay` takes `oce-cadence` as a dependency (leverage to leverage is allowed), computes
`TimeBase::tick` with `Cadence::instant`, and re-exports `seconds_from_nanos` from it. Both are the
formulas it documents today, so no trace golden moves.

## 5. `oce-bind` and a host-provided input

**Today.** A Library input whose value the host computes carries a derivation claim,
`Computation(text, input classes)`. It binds through the request's `methods` and `derivations`: a
recipe whose scope node stands in for `owner hasPoint output`, and whose selection is
`{"derivation": id}`. A computation with no inputs uses the same path with `points: []` (the
Library's `local_day` precedent). For a continuity input that means a site node typed with the
input's class, a scope and a recipe for something that is not in the building. Without them the
row is `missing-derivation` or `no-candidate`, and the plan is ineligible. Nothing in the report
says the host, not a building point, supplies the value.

**Proposal (owner decision §8 Q4).** A new host table, `provided`, for an input whose derivation is
a host computation with **no** input classes, that is, one with no building point behind it. Rows
are fixed-position like the other tables, written against the request after
[#1237](https://github.com/jscott3201/open-control-engine/issues/1237) (a source is
`[id, path, sha256]`):

```json
"sources": [["g", "<repository path of the subject>", "<sha256 of the subject>"],
            ["d", "<repository path of the dictionary>", "<sha256 of the dictionary>"]],
"host": {
  "uses": [["uc", "urn:hp.frameContinuity", null, null, null, ["class", "derivation"],
            [null, null, null, null], ["g", "d"], [], []]],
  "provided": [["pc", "urn:hp.frameContinuity", ["computation", "<the claim's exact text>"],
                ["g", "d"]]]
}
```

The `use` row stays, so the input's claims are read and cited as for any other input. The
`provided` row replaces discovery for that input.

| Condition | Reason | Decision |
| --- | --- | --- |
| A claim gap (class absent, conflicting, provisional, a required field missing) | As today | `insufficient` |
| The confirmed class is not `oco:SoftwareSignal` (the exact IRI: the reviewed index holds no software-signal classes) | `wrong-class` | `incompatible` |
| The derivation claim is a function, or a computation with input classes | `wrong-derivation` | `incompatible` |
| The row's text differs from the claim's computation text | `wrong-derivation` | `incompatible` |
| Otherwise | `provided` | `determinate`, selected `{"provided": "pc"}` |

Refused at read, as `invalid-request`: a `provided` row whose input has no `use` (`dangling`); an
input with both a `provided` row and a proposal, method or recipe (`duplicate`); an empty
operation text or an uncited row (`malformed`); a constraint naming a provided input
(`malformed`, since nothing is there to pair). `Plan::inputs()` yields `{"provided": "pc"}` for the
slot, which tells the host to wire its tracker there. The binder still computes nothing and
proves nothing about how the host computes the value; the report says only that the host declared
it supplies it, under the claim's exact text.

The exchange is the Library's document (the
[frozen exchange](https://github.com/jscott3201/open-control-library/blob/a33e7a54343699719ef4fc425517bcbcb21e6900/docs/design/binding-exchange.md)
the crate README links), so the change lands there first, then here, in `oce/bind/v1` in place
(rule 9) with fixtures re-blessed. It is a format change for request producers: every request gains
the table, possibly empty. An input whose computation has input classes, such as `sample_ok`,
stays on the recipe path: its points are in the building and the binder checks them. (The
Library's draft cites `sample_ok` as the precedent for a host-provided input. It is the precedent
for a host computation; `local_day` is the precedent for one with no point behind it.)

## 6. The hold note

[Block-wise hold](block-wise-hold.md) §7 states the re-anchor's effect on elapsed time: blocks
that measure it read `t − g` and pause across the re-anchored interval (the audit's gap rule).
Build step 1 adds, after "The step is simulated time":

> **A re-anchor breaks frame continuity.** The host reports it, so its
> [frame-continuity input](../host-responsibilities.md) reads false at the first frame after the
> re-anchor. Pausing is the gap rule for control: a delay or a hold resumes where it stopped. It
> is not what a monitoring window wants. A window of `W` seconds of simulated time then spans `W`
> plus the gap in real time, so a rule that counts events in it counts over a longer real window
> than it states. A monitoring rule therefore resets on the continuity input and does not rely on
> paused time; the Library's counters v2 draft measured 1,277 and 1,836 false-alarm frames for a
> design that kept its history across paused re-anchors, and none for one that reset.

The host responsibilities gain the matching line in the same step (§7.2).

## 7. Tests and build steps

### 7.1 The tests the build ships

Under the four pillars of `TESTING.md`; thin coverage is a blocking defect.

- **Jitter.** Seeded random jitter up to `J` around each instant for `J` of 0, 1e-8 s, `T/4` and
  `T/2`, at phases 0 and `T/2`, on periods 0.1 s, 1/3 s, 60 s and 300 s: every frame continuous.
  The two Library witness shapes as fixtures, each with its own phase: continuous; each with the
  other's phase: the false frames the model of §1.4 counts. Jitter past `J` with `J < T/2`: the
  late frame reads false and the next reads true.
- **First frame.** A new tracker's first frame is continuous; after a report, it is not; an
  equal-time frame after it is continuous; a first frame before `t0`, or off time, is continuous.
- **Gap.** One dropped instant: the next frame false, the one after true, `missed = 1`. Several
  in a row: one false frame, `missed` equal to the count. A gap of a year at a 1 s period, and of
  2^40 instants: same verdict, constant cost. Window ends: a frame exactly on `lo_k` or `hi_k`
  counts as inside.
- **Reports.** Each `Break` makes the next frame false and only that one; a report followed by a
  refused frame stays pending; `accept` clears it.
- **Re-anchor.** A report of `Reanchor` with no missed window still reads false.
- **Restore.** `resume` with the last time before a downtime that holds windows: false; with no
  window in between: true; with a pending report: false. `state` then `resume` round-trips.
- **Refusals.** A time before the last accepted: `Regression`, tracker unchanged. Every
  `CadenceError` at its boundary, including `k = 2^53` accepted and `2^53 + 1` refused, an instant
  at and past `MAX_FRAME_TIME_MAGNITUDE`, and the four-unit step at `t0` of 1.7e9 s (a 1e-6 s period
  accepted, 5e-7 s refused) and at 2^52 s (a period below 4 s refused).
- **Large clock.** `t0` of 1.7e9 s and 2^40 s with periods of 0.1 s, 1/3 s and 60 s: nominal stamps
  with `J = 0` continuous over a million frames; drops found exactly.
- **Oracles.** Instants against exact dyadic arithmetic in integers (the bound of §3.1). The
  tracker against a brute-force enumeration of every window in each interval, on seeded random
  frame lists with drops, extra frames, duplicates and reports. `MAX_FRAME_TIME_MAGNITUDE` equal to
  `oce_api`'s.
- **Goldens.** A table of instants as hex bits for a fixed set of cadences and indices, and a
  frames-to-verdicts table for the worked examples of §1.4, both compared byte for byte.
- **Replay projection.** Each row status of §4 in a hand-built run; a grid run with skipped,
  substituted and refused rows against the expected column; the live column equal to
  `continuity_column` of the same trace; chunk sizes that change nothing; a declared cadence under
  `Recorded`; every existing trace golden byte-identical.
- **`oce-bind`.** One control per row of the table in §5 and per read refusal; a positive plan
  whose `inputs()` yields `{"provided": …}`; the existing controls unchanged apart from the empty
  table.

### 7.2 Build steps, in order

Each is one pull request, small enough to verify alone, and a sub-issue of the issue it serves.

| Step | Serves | What lands | Proves | Gate row |
| --- | --- | --- | --- | --- |
| 1 | #1239 | The definition of frame continuity in the host responsibilities (§1: the rule, the causes, first frame, tolerance and phase, restore, the host's duties, the one silent failure), and the hold note's paragraph (§6). Docs only. | The contract a host and the Library code against is written down before any code. | `docs` |
| 2 | #1190 | `crates/leverage/oce-cadence` with `Cadence`, `Slot`, `CadenceError` and `seconds_from_nanos`, its README, the leverage README row, a host-responsibilities pointer from "Time is host-supplied", a fragment (Added). Closes #1190. | The instants are the documented formula, bit for bit, within the stated bound, refused where the clock cannot resolve them. | The engine row: a new crate moves `Cargo.lock`. |
| 3 | #1239 | `FrameContinuity`, `Break`, `Verdict`, `ContinuityState`, the host loop in the host responsibilities, a fragment (Added). | The rule of §1, against the brute-force oracle and the witness shapes. | `leverage` |
| 4 | #1239 | `oce-replay` on `oce-cadence`: the shared formulas, `continuity_column` and `ReplayOptions::continuity`, a fragment (Added). Split in two (projection, then the live input) if review asks. | Skip records project by the table of §4; no trace golden moves. | The engine row: the new dependency edge moves `Cargo.lock`. |
| 5 | #1239 | `oce-bind`'s `provided` table, after #1237 and the Library's exchange change, a format fragment with migration steps. Closes #1239. | A host-provided input binds explicitly and cannot stand in for a building point. | `leverage`, unless the row names another |

Steps 2 and 3 can share a pull request if the review is light; step 5 waits for question 4.

## 8. Decisions needed

**The owner's:**

1. **Where do the helpers live?** (a) A new leverage crate, `oce-cadence`, `no_std` and without
   dependencies, outside the 1.0 freeze; (b) a module of `oce-api`, inside it; (c) instants in
   `oce-api` and continuity in a leverage crate; (d) the start of `oce-host`. **Recommended: (a)**
   (§2): host policy stays above the facade, a blob host can use it too, and a host pinning an
   engine commit gets the same stability before 1.0 under every option.
2. **What is the default tolerance?** (a) Half a period around the host's declared phase, so
   every frame counts for its nearest instant; (b) no default, the host must declare `J`; (c) zero,
   for hosts that stamp nominal instants. **Recommended: (a)** (§1.4): it is sound for any jitter
   below half a period, and with the phase declared it keeps both the `float_noise` and the
   `jitter_half_tick` witnesses, which answers the Library's question 6. The Library's witnesses
   then carry their host's cadence.
3. **Should the engine keep real elapsed time across a re-anchor?** (a) No: keep the audit's gap
   rule (elapsed-time blocks pause), and monitoring rules reset on the continuity input, as the
   hold note will say; (b) a per-load option under which elapsed-time classes read `t` instead of
   `t − g`; (c) a second host input carrying the real length of the gap. **Recommended: (a)**
   (§6): reset does not depend on how time crosses a gap, the Library measured it sound, and (b)
   or (c) would reopen a ruling for one consumer. The Library's question 3 (reset or keep) then has
   no engine option behind "keep".
4. **How does `oce-bind` treat a host-provided input?** (a) A `provided` table for inputs whose
   derivation is a computation without input classes, replacing the `points: []` recipe for them
   (the `local_day` case moves too); (b) the same table beside the recipe path, both accepted;
   (c) no format change: such inputs bind through a recipe with `points: []` and a site node.
   **Recommended: (a)** (§5): one explicit way to bind an input with no building point, and a
   report that says the host supplies it. It changes the Library's exchange document first.

**The lead's,** recorded here and open to review: the names (`oce-cadence`, `Cadence`, `Slot`,
`FrameContinuity`, `Break`, `Verdict`); the two-phase `verdict` and `accept`; the tracker's state in
the host's envelope, not the engine snapshot; a replay substitution counting as a missed poll; the
live replay input; one tracker per engine and per schedule; no maximum-interval rule.

## 9. Not verified

- No helper exists; every API above is a proposal.
- The rule was run in a throwaway Python model on the two witness shapes and on random drops
  (§1.4), not through the engine or the Library's harnesses. The witness shapes were rebuilt from
  their description in the Library's SCHEMA, not read from the witness files.
- The precision bound of §3.1 is a standard rounding argument, checked on 140,000 random cases
  against exact rationals; step 2's oracle is what proves it for the build.
- The re-anchor call does not exist yet (#1167). §6 relies on the audit's gap rule as written.
- The binder proposal of §5 was read against `oce-bind`'s current reader and the Library's frozen
  exchange; #1237 has not landed, and the Library's exchange document has not been changed.
- The Library's measured counts quoted here (false alarms, NO_EVAL shares) are its draft's,
  unreviewed.
