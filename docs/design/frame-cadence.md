# Frame cadence: nominal instants and frame continuity for a host

**Design note for [#1239](https://github.com/jscott3201/open-control-engine/issues/1239) and
[#1190](https://github.com/jscott3201/open-control-engine/issues/1190).** Both serve a host that
runs frames on a schedule. #1190 asks for the nominal instant `t0 + k·period` of a frame; #1239
asks for a Boolean that tells a rule whether an observation was lost since the previous frame.
Both were pulled forward on 2026-12-18 as priority work for hosts that embed the engine, outside
the release themes. This note changes no code, golden or published claim. Its build is the eight
steps of §7.2. §8 lists what the owner settled, what the lead decided, and the four questions
still open.

This is the third round. The first review found seven blocking defects, among them several
unknowns that read true; the owner then settled placement, tolerance, fail-safe behaviour and the
facade reads. The second found three more ways to read true wrongly: a cause cleared by the wrong
token, a saved state trusted without checking, and a sighting that proves less than it seems. The
review records are on the pull request.

**Settled by the owner and not argued here:**

- **Frame continuity is an ordinary Boolean input** (decision on #1239, from
  [open-control-library#285](https://github.com/jscott3201/open-control-library/issues/285)):
  true when no scheduled observation was missed since the previous frame. The engine does not
  inject it. A host supplies it, and the engine ships a helper so the logic is tested in one
  place.
- **A host can stamp frames with nominal instants** without writing the arithmetic itself
  (decision on #1190).
- **Time is host-supplied `f64` seconds**, and the engine never reads a clock
  ([host responsibilities](../host-responsibilities.md#time-is-host-supplied)). Formats stay at
  revision 1 until 1.0.0 (AGENTS.md rules 9 and 10).
- **Placement** (owner, 2026-12-18): one new dependency-free `no_std` crate under
  `crates/leverage` holds both helpers. Firmware and hosts may link it. It joins the 1.0 API
  freeze beside `oce-api`, a named exception to the leverage rule on stability, because a host's
  safety logic rests on it (§2).
- **Tolerance** (owner, 2026-12-18): a quarter of the period by default; half a period only as an
  explicit opt-in; every verdict reports its margin to the window edge (§1.5).
- **Every unknown fails safe** (owner, 2026-12-18): it reads false or is refused (§1.3).
- **Engine reads and a maximum-gap mode** (owner, 2026-12-18): the facade gains a read of the
  model time of the last accepted frame and a read of the re-anchor count. The tracker uses them
  to detect a stale restore and a re-anchor itself (§3.3). The engine still injects nothing into a
  rule. The helper also has a maximum-gap mode for hosts with no fixed phase and for
  change-of-value inputs (§1.7). The lead has sequenced the count to land with the re-anchor call
  itself, [#1167](https://github.com/jscott3201/open-control-engine/issues/1167): until that call
  exists there is nothing to count.

**What CDL says.** OBC §7.16 gives the model of computation: a variable keeps its value until it
is changed, and computation at an instant takes no time. A sequence therefore cannot tell a fresh
sample from a held one, and the language has no notion of a missed sample. Knowledge of a lost
observation has to arrive from outside the graph, as a value on an input. Section numbers are the
public OBC specification's; the project has not read the text of ANSI/ASHRAE Standard 231-2026,
and nothing here is a claim about it.

**What is unproven.** No engine or Library harness has run the rule. Every figure in §1.5 and §1.6
comes from a throwaway Python model of the cadence rule of §1.2, kept out of the tree. §1.6 ran
that model on the frame times of the Library's committed witness files, but not through the
Library's harness or its rules. The token scheme, the checks on resume and the maximum-gap rules
have not been run in any model. §9 lists the rest.

**The consumer.** The Library's event counters v2
([open-control-library#286](https://github.com/jscott3201/open-control-library/pull/286), a
draft not yet independently reviewed) read the flag as `SoftwareSignal__frame_continuity`. For
that design, false when nothing was missed costs availability and is never unsound; true after a
miss is the one silent failure. This note relies on nothing the draft measured.

## 1. Definitions

### 1.1 Terms

| Term | Meaning |
| --- | --- |
| **Schedule** | What a host declares about when it observes: a cadence, or a maximum gap (§1.7). |
| **Cadence** | An origin `t0`, a period `T`, a tolerance and a horizon, all in model seconds. |
| **Instant** `s_k` | `t0 + (k as f64) * T` for `k = 0, 1, …`, with one rounding of the product and one of the sum (§3.1). This is the formula in the [host responsibilities](../host-responsibilities.md#time-is-host-supplied) and in `oce-replay`'s `TimeBase::Grid`. |
| **Tolerance** `J` | How far from its instant a frame may lie and still count as that instant's observation. **Quarter**, `J = T/4`, is the default. **Half**, `J = T/2`, is an explicit opt-in. An explicit `J` must satisfy `0 <= J < T/2`. |
| **Window** `W_k` | For `J < T/2`, the closed interval `[lo_k, hi_k]`, with `lo_k = s_k - J` and `hi_k = s_k + J`, each rounded once. At the half the windows are a partition: `W_k = [lo_k, lo_(k+1))`. A time on a shared end therefore belongs to the later window, the same tie rule as `locate` (§3.1). |
| **Start** | `lo_0`, the lower end of the first window. |
| **Horizon** | The latest model time the host will submit under this cadence. It is checked once, at construction (§3.1). |
| **Placed** | A frame time is placed when it lies in a window as computed. |
| **Margin** | For a placed frame, its distance in seconds to the nearer end of its window. For an unplaced frame, minus its distance to the nearest window end. |
| **Reason** | Why a verdict reads as it does: continuous, a pending break, a missed window, or unplaced (§3.2). |
| **Phase** | `t0` modulo `T`, where in the period a host's frames land. A host that polls on the minute and one that polls at half past have the same period and different phases. |
| **Frame time** | The model time of a frame, as the host submitted it. The verdict and the execution use the same `f64`, bit for bit. |
| **Engine marks** | What the tracker reads from the engine the frame executes on, just before the verdict: the time of the last frame it accepted, and from #1167 on its re-anchor count (§3.3). |

### 1.2 The rule

> A frame is **continuous** when no break is pending, the frame lies in a window, and every window
> that begins after the previous accepted frame ends at or after this one. A tracker's first frame
> is continuous only when it lies in the first window. Anything the tracker cannot decide reads
> false.

Formally, take frame `n` at `t_n`, with the previous accepted frame at `t_(n-1)` (there is none
for the first frame). Each condition below must hold for the frame to read true. Each is written
as a comparison that must succeed, so a NaN, or any comparison that cannot be made, makes the
frame read false (review finding N2).

- **Nothing pending:** no break was reported or detected since the previous frame was accepted
  (§1.3, §3.2).
- **Placed:** for some `k`, `lo_k <= t_n && t_n <= hi_k`. At the half the condition is
  `lo_k <= t_n && t_n < lo_(k+1)`.
- **No empty window:** for every `k`, `lo_k <= t_(n-1) || t_n <= hi_k`. At the half the condition
  is `lo_k <= t_(n-1) || t_n < lo_(k+1)`. Either way it says that no window lies wholly inside the
  open interval `(t_(n-1), t_n)`.
- **First frame:** `lo_0 <= t_n && t_n <= hi_0`. At the half the condition is
  `lo_0 <= t_n && t_n < lo_1`.

All comparisons are exact comparisons of `f64` values. A test can check the rule by enumerating
every `k` over the interval by brute force, independently of the helper's search (§7.1).

**The first frame.** The owner's decision says the first frame is continuous only at the start
instant. The lead reads that as "in the first window": a frame within tolerance of the start
instant is that instant's observation, just as a later frame within tolerance of its instant is.
Requiring the exact instant would make the first frame of every host that does not stamp nominal
instants read false, even when it polled on time.

**Placed is about attribution, not soundness** (review should-fix S1; a lead's decision, §8). A
frame in no window cannot hide a drop: masking needs a frame inside a neighbouring instant's
window (§1.5). It reads false because the tracker cannot say which instant it observes. **At the
default, a frame more than a quarter period from its instant reads false.** A host that stamps
nominal instants always has a verdict margin of exactly `J`, so it watches the reading's margin
from `locate` instead (§3.1).

**Why the half is a partition** (round-1 finding B3). Closed windows at `J = T/2` share their
ends, so one frame can count for two instants. Take `t0 = 0` and `T = 60`, with frames at 30 and
150 and the instant at 90 missed. With closed windows, 30 lies in the windows of 0 and 60, and 150
lies in those of 120 and 180. No window lies wholly between them, so both frames read true. For a
host that stamps whole-second half-minute times at phase 0, that masks every single drop. With
the partition, 30 lies only in `W_1 = [30, 90)` and 150 only in `W_3 = [150, 210)`.
`W_2 = [90, 150)` lies wholly between them, so 150 reads false.

The rule compares frames with windows, not with each other, so it never asks which instant a
frame "was meant for". Two frames in one window, an extra placed frame or an equal-time frame
never make a frame read false. Three things do: a pending break, an empty window, or an unplaced
frame.

### 1.3 Unknowns read false

These are the owner's decision 3, round-1 findings B1, B2 and B7, and round-2 findings N1 and N2.
Each row costs the consumer one validity window, and none is unsound. The last row is the one
case the tracker cannot see, so it is a host duty.

| Case | What the tracker does |
| --- | --- |
| A tracker's first frame lies outside `W_0` | It reads false. |
| A frame comes before the start, including a `t0` given in the wrong unit | `verdict` refuses it (`BeforeStart`) and the total `flag` returns false. With no token, `accept` records nothing. If the host runs the frame anyway, the next verdict sees the engine's newer time and pends `Restore`. |
| A frame comes past the horizon | Refused (`PastHorizon`): false. |
| Any other error: a non-finite time, a stale or used token | Refused: false. The host loop calls the total `flag`, so no error stops it (§3.4). |
| The clock steps backwards | A time before the last accepted one is refused (`Regression`), and the tracker pends `ClockStep`. The first frame after the clock passes the last accepted time again reads false. |
| The frame is unplaced | It reads false, with the reason `Unplaced`. |
| A new tracker starts on an engine that has already accepted frames | The engine's last frame time differs from the tracker's, which is none. The tracker pends `Restore` and adopts the engine's time. |
| The tracker's saved state is older or newer than the engine snapshot, for example after a crash between the two writes | The same check pends `Restore`. |
| The schedule differs from the one saved in the state | `resume` pends `Restore`. |
| A saved field is invalid: a time that is not finite or lies outside the start and the horizon, or unknown cause bits | `resume` pends `Restore` and drops the invalid values. |
| A re-anchor happens that the host did not report | From #1167 on, the engine's re-anchor count differs from the one the tracker last saw, so the tracker pends `Reanchor`. Before #1167 no re-anchor call exists. |
| A report is raised, or `sighted` finds a lapse, while a frame runs: after its verdict and before `accept` | It stays pending. Only a successful verdict consumes causes, and `accept` clears exactly the set its verdict consumed (§3.2). |
| A sighting is not finite | `sighted` refuses it and pends `LapsedSubscription`. |
| The last sighting is later than the frame | The verdict pends `ClockStep` and reads false. A sighting later than the frame is not counted for it. |
| The engine refuses the frame | The host does not call `accept`. Everything the verdict consumed stays pending, so a retry reads the same or false. |
| The host ran a frame without a verdict, called `accept` after the engine refused, or executed at a time that differs from the verdict's | At the next verdict the engine's last frame time differs from the tracker's: `Restore`. |
| The engine was re-seeded, which resets the facade's last frame time | The same check: `Restore`. |
| Something touches the engine between the marks and the execute: a restore, a re-seed, a re-anchor or another frame | Not detectable at that frame (review should-fix S6). The host contract forbids it: marks, verdict, execute and `accept` run in that order with nothing else touching the engine in between (§3.2). |

### 1.4 The causes

The issue names four causes. The tracker detects some of them from the frame times or the engine
marks. Only the host knows the others, so it **reports** them, and the next frame then reads false
whatever the times say.

| Cause | How it shows | What the host does |
| --- | --- | --- |
| **Missed poll, no frame**: the poll failed, the process stalled, or the frame was refused and not retried | An empty window between two accepted frames. | Nothing. |
| **Missed poll, frame on held values**: the frame ran at its instant on a held or default value | Not in the times. | Reports `MissedPoll` before the verdict. |
| **Lapsed subscription**: an input arrives by change of value and its subscription lapsed | Not in the times under a cadence. Under a maximum gap with reported sightings, as a silence longer than the gap (§1.7). | Keeps one reported-sightings tracker per subscription, or reports `LapsedSubscription`. |
| **Restore after a gap**: the engine's state was restored after downtime | If the tracker's state was restored with it, every window of the downtime is empty. If not, the engine's last frame time differs from the tracker's. | Restores the tracker's state beside the engine's (§3.2). A firmware host that restores state words reports `Restore`: the blob entry's restore leaves its time unchanged (§3.3). |
| **Re-anchor**: the host called the re-anchor of #1167; no block evaluated the interval | From #1167 on, the engine's re-anchor count (§3.3). | Nothing once the count exists. Reporting `Reanchor` as well is harmless. |
| **Clock step backwards** | A refused regression, or a sighting later than the frame. | Nothing. |
| **Restart without a snapshot** | A new engine and a new tracker, so a new run. Its first frame reads true only in `W_0` of the cadence the host declares for the new run. | Declares the new run's cadence. |
| **A frame given up on** | An empty window at the next accepted frame. Under a maximum gap, only if the gap is exceeded. | Reports `Refused` to read false without waiting. |

A host keeps one tracker per engine and one per schedule, and supplies the conjunction of their
flags. **An input on a slower schedule than the frames uses the maximum-gap mode with reported
sightings** (§1.7), with a sighting at each successful read of that input (review should-fix S7).
A cadence tracker at the slower period, fed every frame, would read the frames between its
windows false for ever.

### 1.5 Tolerance, phase and the guarantee

The tracker cannot know which instant a host meant a frame for, so it cannot check its own
premise (round-1 finding B4). Call a frame's **error** `e` its distance from that instant: the
phase error of the declaration plus the frame's jitter. For `J < T/2`:

| Error of the frames | What the flag does |
| --- | --- |
| `e <= J` for every frame | It is exact: the frame after a dropped instant reads false, and no other frame does. |
| `J < e < T - J` for some frames | Those frames are unplaced and read false. No drop is masked: these are false readings only, which are safe. |
| `e >= T - J` for some frame | That frame can land in a neighbouring instant's window and hide a drop there. This is a masked drop, the one silent failure. |

At the half the middle band is empty: an error below `T/2` is exact, and an error of `T/2` or
more can mask. The quarter default makes the safe band `[T/4, 3T/4)`. With it, a phase declared
up to half a period wrong, with jitter below a quarter, costs false readings and never masks.

**The guarantee.** If phase error plus jitter is below `J` for every frame, a frame reads false
exactly when an instant before it went unobserved or a break is pending. Each verdict reports the
frame's margin, so a host or a test can watch how close the declaration runs to `J`. A margin that
shrinks toward zero is phase drift.

The throwaway model measured this on a 60 s period with uniform jitter: 4,000 frames per row,
with every seventh interior frame dropped in turn, 572 single drops per row.

| Declared phase error | Jitter up to | Quarter: drops masked | Quarter: frames false with no drop | Half: drops masked | Half: frames false with no drop |
| --- | --- | --- | --- | --- | --- |
| 0 | 14.4 s | 0 | 0 | 0 | 0 |
| 0 | 27 s | 0 | 57.5 % | 0 | 0 |
| 15 s | 14.4 s | 0 | 76.1 % | 0 | 0 |
| 15 s | 27 s | 0 | 74.4 % | 17.3 % | 17.9 % |
| 30 s (`T/2`) | 6 to 14.4 s | 0 | 100 % | 22.9 to 25.7 % | 24.4 to 24.8 % |
| 30 s (`T/2`) | 27 s | 6.1 % | 72.2 % | 24.7 % | 25.3 % |

This is in line with the first review's figure: 23 to 27 % of single drops are masked at the half
with the phase half a period off. A host that stamps nominal instants (§3.1) has frame errors of a
few units in the last place, and any `J >= 0` serves it; its reading's error is what the margin
from `locate` shows.

### 1.6 The Library's committed witnesses

This answers round-1 should-fix 9 and records what bears on the Library's question 6, the helper's
jitter tolerance.

**What was run.** The throwaway model of §1.2 read all 64 replay witness files committed under
`evidence/<card>/witnesses/replay-*.json` in the Library at `acf734e2`, the tip of its
`development` branch on 2026-12-19. The files were read with `git show` from a read-only checkout,
using only their frame-time column. The periods come from the cards:

- 300 s for AHU-0004, HP-0002 and HW-0001;
- 180 s for FCU-0001;
- 60 s for CHW-0009, PMP-0004, RTU-0001 and TOWER-0003.

The first two columns declare each file at the phase of the host its text describes: the half
tick for `jitter_half_tick`, the restart time for `restart` (a new run), and 0 for the rest. The
third declares the half with the phase half a period off the grid, the declaration the second
review found the Library's present guard to match.

| Class (8 files each) | Frames | False at the quarter (default), host's phase | False at the half, host's phase | False at the half, phase half off the grid |
| --- | --- | --- | --- | --- |
| `dropped_frame` | 2,200 | 24 | 24 | 24 |
| `two_dropped_frames` | 2,176 | 24 | 24 | 24 |
| `event_lost_in_dropped_frame` | 1,372 | 8 | 8 | 8 |
| `long_gap` | 1,359 | 8 | 8 | 8 |
| `float_noise` | 1,192 | 0 | 0 | 588 |
| `jitter_across_grid` | 1,192 | 0 | 0 | 588 |
| `restart` | 712 | 0 | 0 | 8 |
| `jitter_half_tick` | 1,188 | 1,188 | 0 | 0 |
| All 64 files | 11,391 | 1,252 | 64 | 1,248 |

In the four classes whose texts name dropped frames or a gap, all three declarations read false on
the same frames: the frame after each drop or gap the texts name. Dropping each interior frame of
the `float_noise`, `jitter_across_grid` and `jitter_half_tick` files in turn masked no drop at the
quarter, whether the phase was declared at the host's phase or half a period off. At the half,
with the phase half a period off, 4 of 1,176 drops were masked in `float_noise` and 4 of 1,176 in
`jitter_across_grid`.

**What this means for the Library.** The second review found that the Library's present guard is,
frame for frame, this helper at the half with the phase half a period off the grid: the note's own
worst row in §1.5. The model of that declaration agrees with the witness texts on the drop
classes, on `jitter_across_grid` (every other frame) and on `restart` (its first frame). It
differs in two places. It reads every other frame of `float_noise` false, where the texts say the
guard's lattice tolerance absorbs the noise. And it reads the start of `jitter_half_tick` true,
where the texts say the first frame after a sample instant reads a skip. Neither the review nor
this note read the guard's code.

The Library is therefore choosing between two meanings of the flag, not opting files in:

- **The host's schedule:** false when an observation the host scheduled was missed. This is the
  helper at the host's declared cadence, the first two columns.
- **The rule's grid:** false when a frame interval spans two of the rule's sample instants. This
  is the present guard, the third column.

The classes `jitter_half_tick`, `jitter_across_grid` and `restart` are for the Library to
re-decide under whichever meaning it chooses. The question is posted on
[open-control-library#285](https://github.com/jscott3201/open-control-library/issues/285). This
note recommends nothing for the Library beyond that.

### 1.7 Maximum-gap mode

Use it for a host with no fixed phase, such as a loop that sleeps a period after each frame, and
for an input that arrives by change of value or at a slower rate than the frames. It has two
forms:

- **`MaxGap::frames(start, period, gap)`.** Each accepted frame is a sighting: the host polls
  every input on every frame. It takes the nominal `period` and refuses a `gap` of two periods or
  more (review should-fix S5), so a single dropped frame can still show.
- **`MaxGap::reported(start, gap)`.** Each `sighted(t)` call is a sighting, and frames are not.
  Use one tracker per subscription (review finding N3): a tracker shared by two subscriptions
  stays true while one of them is silent.

The rule, with each condition written so that it must succeed (§1.2), is as follows. Take frame
`n` at `t_n`, and let `p` be the last sighting at or before `t_n`, or `start` if there is none. In
`frames` mode the sightings are the previous accepted frames, so `p` is `t_(n-1)`, or `start`
before the first frame. The frame reads true only when all of these hold:

- nothing is pending;
- `start <= t_n`;
- `t_n - p <= gap`;
- in `reported` mode, every two consecutive sightings, counting from `start`, lie at most `gap`
  apart. `sighted` checks this as each sighting arrives and pends `LapsedSubscription` when it
  fails.

A sighting later than the frame is not counted. If the last sighting is later than `t_n`, the
verdict pends `ClockStep` and reads false (§1.3). The margin is `gap - (t_n - p)`.

**What a sighting is** (review finding N3). A sighting is evidence that the host's copy of the
input's value is current at that time. Two things qualify:

- a notification that carries the value;
- a successful re-read of the value.

A keep-alive that carries no value is a sighting only where the transport numbers its messages,
and only when the host reports any gap in that numbering as `LapsedSubscription`. Without
numbering, a keep-alive shows that the channel is open, not that the host's copy is current.

**What true means.**

- In `frames` mode, for a host whose frames lie within jitter `j` of the nominal period `T`, an
  undisturbed host needs `gap >= T + 2j`, and a single dropped frame shows only when
  `gap < 2T - 2j`. Both hold only for `j < T/4`, the default's bound, with no phase to declare.
- **In `reported` mode, true means only "no silence longer than `gap`".** This is weaker than the
  scheduled meaning: it says nothing about an observation the host meant to make inside the gap.
  A host that needs the scheduled meaning declares a cadence.

**A correction to round one.** The first round rejected a maximum-interval rule because under
jitter "it cannot tell a dropped frame from a slow one". That was the wrong test (round-1
should-fix 2). A slow frame that reads false is a false reading, which is safe. What matters is
that true is never wrong, and here it never is with respect to `gap`.

**Detection delay.** A lapse is seen at the first frame more than `gap` after the last sighting,
so between `gap` and `gap` plus one frame interval after it. An input that changes rarely and is
not re-read reads false after `gap` even though nothing was lost: a false reading. The host
shortens the delay, and avoids the false reading, with a periodic re-read, since each one is a
sighting.

**What other systems do.** Event-driven sources are commonly watched for silence, and the
protocols that offer keep-alives number their messages so that silence can be told from loss:

- An OPC UA subscription numbers its notification messages and sends a keep-alive when it has
  nothing to publish.
- An IEC 61850 GOOSE message carries sequence numbers and a time allowed to live, after which a
  subscriber treats the publisher as lost.
- MQTT Sparkplug numbers its messages so that a gap shows.
- A BACnet COV subscription has a lifetime the subscriber must renew. Its notifications carry the
  value, which makes each one a sighting, but no sequence number.

Cadence mode is the fixed-slot answer, maximum gap is the watchdog, and reports carry what the
host itself knows.

### 1.8 What the flag does not say

It is not data quality: a continuous frame can carry a stale or implausible value, and the
[fail-safe duties](../host-responsibilities.md#the-engine-implements-no-fail-safe-policy-of-its-own)
are unchanged. It does not reveal an event that starts and ends between two frames; that is
inherent to sampled data. It does not change how the engine evaluates anything: the engine sees
one more Boolean input.

## 2. Where the helpers live

Settled (owner, 2026-12-18): one crate, `crates/leverage/oce-cadence`, holds both helpers.

- **Build posture.** `#![no_std]` and `#![forbid(unsafe_code)]`, with no `alloc` and no
  dependencies. It obeys the leverage rule trivially, since it depends on no `oce-*` crate. Its
  tests take `oce-api` as a dev-dependency to hold its copy of `MAX_FRAME_TIME_MAGNITUDE` equal to
  the facade's.
- **Fit.** It is host policy above the facade, beside `oce-replay`. The
  [host responsibilities](../host-responsibilities.md#native-complete-frames-and-the-host-delivery-boundary)
  keep scheduling and the wall-clock mapping host-owned, and the engine never reads a clock.
- **Lane.** It stays in the leverage lane, and AGENTS.md rule 5 is unchanged (review should-fix
  S9). Step 4 adds two things: its bit golden joins the determinism subset, which runs in the
  native x86_64 and aarch64 cells, and a leverage pull request that touches the crate gets a
  bare-metal check (§7.2).

What the decision carries into the build:

- **The freeze.** [Crates a host may link](../facade-contracts.md#crates-a-host-may-link) says the
  leverage crates are outside the 1.0 API freeze. The leverage README's stability paragraph and
  the 1.0 row of the [status and roadmap](../status-and-roadmap.md) say the same. Step 3 names
  `oce-cadence` as the exception in all three and gives it a row in that section's table: in the
  freeze, and joining the `cargo public-api` baseline the 1.0 row plans. Before 1.0 nothing is
  frozen, and a host pins an engine commit. The rule itself is held by golden tests (§7.1).
- **Embedding.** `oce-replay`'s manifest comment and the replay note's decision 22 say "a leverage
  crate is never embedded". Step 3 amends both: no leverage crate is embedded except
  `oce-cadence`, which has no dependencies and is built for it.
- **The same bits everywhere is a claim to earn, not to assume.** The crate uses only `f64`
  addition, subtraction, multiplication, division, comparison and float-to-integer conversion.
  These are correctly rounded IEEE binary64 operations on hardware and in the soft-float routines
  of targets without a double-precision unit. Rust never fuses a multiply and an add on its own.
  Two kinds of arithmetic still differ in the last bit in some cases (round-1 should-fix 11 and a
  nit):
  - a compiler that fuses `t0 + k * T` into one fused multiply-add, which some C compilers do by
    default;
  - x87 arithmetic, which rounds twice.

  So the note claims no more than this: Rust on binary64 targets without x87, and other
  implementations that neither fuse nor double-round, stamp the same bits. Even that claim is made
  only after step 4 builds the crate for the three bare-metal targets (`thumbv7em-none-eabihf`,
  `riscv32imac-unknown-none-elf`, `wasm32-unknown-unknown`) and its bit golden runs in the
  native aarch64 cells beside x86_64.

## 3. The API

Names are the lead's to settle in the build; the shape is what this note proposes.

### 3.1 `Cadence`: nominal instants (#1190)

```rust,ignore
pub enum Tolerance {
    /// `period / 4`: the default.
    Quarter,
    /// `period / 2`: the windows become a partition (§1.2). An explicit opt-in.
    Half,
    /// `J` seconds, with `0 <= J < period / 2`.
    Seconds(f64),
}

#[derive(Clone, Copy)]
pub struct Cadence { /* t0, period, tolerance, horizon */ }

impl Cadence {
    /// `t0 + k * period` with the quarter tolerance, for times up to `horizon`.
    pub fn new(t0: f64, period: f64, horizon: f64) -> Result<Cadence, CadenceError>;
    pub fn with_tolerance(self, tolerance: Tolerance) -> Result<Cadence, CadenceError>;
    /// Instant `k`: one rounding of the product, one of the sum.
    pub fn instant(&self, k: u64) -> Result<f64, CadenceError>;
    /// Where a time falls.
    pub fn locate(&self, time: f64) -> Result<Slot, CadenceError>;
    /// The defining values as bits, for the persisted state (§3.2).
    pub fn bits(&self) -> CadenceBits;
}

pub enum Slot {
    /// In instant `index`'s window as computed: stamp the frame with `instant`. `margin` is
    /// the reading's: for a host that stamps nominal instants, the margin to watch.
    OnTime { index: u64, instant: f64, margin: f64 },
    /// In no window as computed (possible only below half a period): after window `after`'s
    /// upper end and before the next window's lower end. `margin` is negative.
    Between { after: u64, margin: f64 },
}

/// Model seconds of a signed nanosecond offset from a run origin: whole seconds plus the
/// fraction over 1e9, each converted once and summed once (the formula `oce-replay` uses).
pub fn seconds_from_nanos(offset: i128) -> f64;
```

**Errors are found at construction** (round-1 should-fix 8). `new` and `with_tolerance` refuse,
each atomically:

- a `t0` that is not finite or lies beyond `MAX_FRAME_TIME_MAGNITUDE`;
- a period that is not finite or not above zero;
- a tolerance that is not finite or negative, or an explicit `J` that is not below `period / 2`;
- a horizon that is not finite, lies below `t0` or lies beyond `MAX_FRAME_TIME_MAGNITUDE`.

At the horizon they also refuse three conditions:

- an index past 2^53, where `k as f64` stops being exact;
- instants less than four units in the last place apart. The clock cannot resolve the period
  there, and the host responsibilities already ask for steps of at least four units.
- closed windows less than four units apart, which keeps them disjoint as computed.

After construction, no time from the start to the horizon can raise an error. `locate` refuses
only a non-finite time, a time before the start (`BeforeStart`) and a time past the horizon
(`PastHorizon`). `instant` refuses an index past the horizon's.

**From a frame count.** `instant(k)` counts instants since `t0`, not frames executed: a host that
skips a frame still advances `k`. Use it where the scheduler guarantees the instant, as in a
simulation, a replay or a hard real-time loop. A host whose frames can be late uses `locate`,
which sees a skip.

**From a wall time and a period.** The host converts its clock reading to model seconds on the
same time base, its run origin. For UNIX nanoseconds it subtracts the origin in integers and calls
`seconds_from_nanos`, then calls `locate`. The reading only classifies the frame: an on-time frame
is stamped with `instant(index)`, so the reading's rounding and jitter never reach the engine.

| Reading | `locate` | Time of the frame | Continuity at that frame |
| --- | --- | --- | --- |
| In window `k`, first frame there | `OnTime { k }` | `s_k` | By the rule. |
| In window `k` again (a second frame for one instant) | `OnTime { k }` | None: do not run it. An equal-time frame advances state again ([one call is one transition](../host-responsibilities.md#one-call-is-one-hosttick-transition)). | Not asked. |
| Late past `hi_k`, before `lo_(k+1)` (below the half only) | `Between { after: k }` | Its reading: run it, so control never stops (§3.4). | False: unplaced. |
| Before the start or past the horizon | Refused | Its reading: run it. | False: refused. |
| Past one or more empty windows | `OnTime` of the window it lies in | That window's instant. | False: missed. |
| On a shared end at the half | The later window | That instant. | By the rule. |

**The search.** `locate` and the tracker estimate the window from `(t - t0) / T` with one
float-to-integer conversion. They then walk over computed window ends until those bracket the
time, so a verdict never depends on the estimate's rounding. Its cost does not grow with the
length of a gap. The bound on the walk is not proven yet: step 3 owes the proof, or a cap with a
refusal, and meanwhile the brute-force oracle checks it.

**Precision on a large clock.**

- The stamp is recomputed from the integer `k` every time, never accumulated. For `t0 >= 0` it is
  within one unit in the last place of the exact `t0 + k·T` of the two `f64` values. The author
  checked this against exact rationals: the worst case was 0.95 units over 140,000 random cases,
  with `t0` from 0 to 1.7e9 s, periods from 1 ms to 300 s and `k` below 2^40. For a negative
  `t0` the bound is one unit of the larger of `|k·T|` and `|s_k|`. Adding the period instead
  (`t += 0.1`) is 5.7e-5 s off after 600 frames from 1.7e9 s.
- A run origin near the start keeps the unit small: 2.4e-7 s at UNIX epoch seconds (1.7e9),
  3.7e-9 s a year into a run, and 1.5e-11 s within a day. The minimum step at 1.7e9 s is 9.5e-7 s.
- `k` is exact to 2^53, which is 28 million years at a 0.1 s period.

### 3.2 `FrameContinuity`: the flag (#1239)

```rust,ignore
pub enum Schedule { Cadence(Cadence), MaxGap(MaxGap) }

pub struct MaxGap { /* start, gap, and the period in frames mode */ }
impl MaxGap {
    /// Frames are the sightings. Refuses a `gap` of two periods or more.
    pub fn frames(start: f64, period: f64, gap: f64) -> Result<MaxGap, CadenceError>;
    /// `sighted` calls are the sightings. One tracker per subscription.
    pub fn reported(start: f64, gap: f64) -> Result<MaxGap, CadenceError>;
}

/// Read from the engine the frame executes on, just before the verdict (§3.3).
pub struct EngineMarks { /* the last frame time; the re-anchor count from #1167 */ }
impl EngineMarks {
    pub fn new(last_frame_time: Option<f64>) -> EngineMarks;
}

pub enum Break { MissedPoll, LapsedSubscription, Restore, Reanchor, ClockStep, Refused, Other }
/// A set of causes, so no cause is lost when several arrive before one frame.
pub struct Breaks { /* bits */ }

/// Why a verdict reads as it does, in this order of precedence after `Continuous`.
pub enum Reason { Continuous, Pending, Missed, Unplaced }

pub struct Verdict {
    pub continuous: bool,
    pub reason: Reason,
    /// Windows wholly between the previous accepted frame and this one (cadence only).
    pub missed: u64,
    /// The margin (§1.1). Under a maximum gap, `gap - (t_n - p)` (§1.7).
    pub margin: f64,
    /// Every cause this verdict consumed, whether reported or detected.
    pub breaks: Breaks,
    pub token: Token,
}

/// What a host persists beside each engine snapshot. Opaque, with accessors and a
/// constructor, so that its contents can grow (the re-anchor count arrives with #1167).
pub struct ContinuityState { /* … */ }
impl ContinuityState {
    /// Stores the parts as given; `resume` checks them.
    pub fn from_parts(schedule: ScheduleBits, last_frame: Option<f64>,
                      last_sighting: Option<f64>, pending: Breaks) -> ContinuityState;
    pub fn schedule(&self) -> ScheduleBits;
    pub fn last_frame(&self) -> Option<f64>;
    pub fn last_sighting(&self) -> Option<f64>;
    pub fn pending(&self) -> Breaks;
}

impl FrameContinuity {
    pub fn new(schedule: Schedule) -> FrameContinuity;
    /// Never fails: an invalid field or a different schedule pends `Restore` (§1.3).
    pub fn resume(schedule: Schedule, state: ContinuityState) -> FrameContinuity;
    pub fn state(&self) -> ContinuityState;
    pub fn report(&mut self, cause: Break);
    /// A sighting (`MaxGap::reported` only): evidence the host's copy of the input is current.
    pub fn sighted(&mut self, time: f64) -> Result<(), ContinuityError>;
    /// The verdict for a frame at `time`, taken before the frame runs.
    pub fn verdict(&mut self, time: f64, engine: EngineMarks) -> Result<Verdict, ContinuityError>;
    /// The total form: false and no token on any error.
    pub fn flag(&mut self, time: f64, engine: EngineMarks) -> (bool, Option<Token>);
    /// The engine accepted the frame of `token`'s verdict. Single use.
    pub fn accept(&mut self, token: Token) -> Result<(), ContinuityError>;
}
```

**What a verdict checks, in order:**

1. A non-finite time: refused, and nothing moves.
2. The engine marks:
   - a last frame time that is not finite is refused, and the tracker pends `Restore`;
   - a last frame time whose bits differ from the tracker's pends `Restore`, and the tracker
     adopts the engine's time;
   - from #1167 on, a re-anchor count that differs pends `Reanchor`, and the tracker adopts it.
3. A time before the start: `BeforeStart`, refused.
4. A time past the horizon: `PastHorizon`, refused.
5. A time before the last accepted one: `Regression`, refused, and the tracker pends `ClockStep`.
6. In `reported` mode, a last sighting later than the time: the tracker pends `ClockStep`, and the
   verdict goes on and reads false.
7. The rule of §1.2 or §1.7, with the reason.

Each check costs constant time.

**Reports, detections and tokens** (round-1 finding B2, round-2 finding N1). The tracker keeps two
sets of causes:

- **fresh**: everything not yet consumed. Every report, every cause a check detects, every lapse
  `sighted` finds and every cause a refused verdict finds is written here, and only here.
- **consumed**: the causes the outstanding verdict read.

Four rules govern the sets:

- Only a successful verdict moves causes: it adds fresh to consumed, empties fresh and reads
  consumed. A refused verdict moves nothing.
- A token belongs to one successful verdict and can be used once. `accept` takes only the token of
  the latest successful verdict. It clears exactly the consumed set and records the frame's time.
- Any other token is refused (`StaleToken`), and nothing changes.
- A frame never accepted leaves its consumed set in place. The next successful verdict adds fresh
  to it and reads false.

`state` saves the union of the two sets.

So in the review's sequence (`reported` mode, gap 100), the lapse is never lost:

1. A sighting comes at 0.
2. A verdict at 99 reads true.
3. `sighted(101)` finds a 101 s silence and writes `LapsedSubscription` to fresh.
4. `accept` clears only the empty consumed set.
5. The verdict at 150 reads false.

In the other order, the sighting at 101 comes before the verdict at 99. The verdict then pends
`ClockStep` (check 6) and reads false.

**Resume checks every field** (round-2 finding N2). `resume` pends `Restore` when any of these
holds:

- the schedule's bits differ from the saved ones;
- a saved time is not finite, or lies before the start or past the horizon;
- the cause bits hold a bit the crate does not define.

It drops each invalid value rather than use it. Every comparison in the tracker is written in the
form that must succeed (§1.2), so a NaN that reached it anyway would read false.

**The order of a frame** (review should-fix S6 and a nit). Six steps run in this order:

1. Poll the inputs and report what the poll revealed.
2. Read the marks.
3. Take the verdict.
4. Write the flag into the frame's inputs.
5. Execute at the verdict's time, the same `f64` bit for bit.
6. Call `accept` if the engine accepted the frame.

Nothing else touches the engine from step 2 to step 6: no restore, no re-seed, no re-anchor, no
other frame. A report raised after the verdict goes to fresh, for the next frame. A breach of the
order before execution is not detectable at that frame. A different execution
time, or a frame run without a verdict, shows as `Restore` at the next verdict (§1.3).

**State between frames** (round-1 finding B1). `ContinuityState` holds:

- the schedule's bits;
- the last accepted time;
- the last sighting;
- the pending causes.

From #1167 on it also holds the re-anchor count the tracker last saw.

It does not belong in the engine's snapshot. The snapshot is the engine's own revision-1 bytes,
and the owner kept the engine injecting nothing. The host keeps the state in the envelope it
already owes beside each snapshot
([persist engine state](../host-responsibilities.md#persist-engine-state-outside-the-engine)).
The two writes need no ordering: any mismatch between tracker and engine reads false at the next
verdict (§1.3). The crate defines no byte encoding, so the type adds no format under rules 9 and
10. Its accessors and constructor are frozen API from 1.0; its fields are not public (a nit of the
second review).

### 3.3 The engine marks

**The marks must come from the engine** the frame executes on, read just before the verdict (review
should-fix S8). A host must not form them from its own bookkeeping: the check exists to catch that
bookkeeping going wrong.

- **The last frame time on the facade: `Engine::last_frame_time(&self) -> Option<f64>`** (step 2).
  It is the model time of the last frame the engine accepted: `None` before the first frame and
  after a re-seed. This is the facade's existing run state (`prev_t`). Both the in-process state
  image and the durable snapshot codec already carry it bit for bit, so the read moves no bytes.
- **The last frame time on the blob entry: `Executable::time()`**, which `oce_graph::blob` already
  exposes. Step 5 documents it, in the crate's README and the host contract, as a firmware host's
  mark; `oce-graph` does not change. `Executable::restore_state_words` leaves that time unchanged,
  so a firmware host that restores state words reports `Restore` itself.
- **The re-anchor count**, the owner's second read, lands with the re-anchor call, on both entries
  (#1167). Until that call exists there is nothing to count. Today no artefact carries the skipped
  total either, and a restore resets it to zero
  ([#1164](https://github.com/jscott3201/open-control-engine/issues/1164)). The snapshot change
  #1167 owes for the skipped total carries the count too, under rules 9 and 10. A count is
  preferred to the skipped total because it is exact: a float sum can absorb a short re-anchor
  into a long total, and the tracker only needs to know that something changed.

These are reads. The engine still injects nothing into a rule.

### 3.4 A host loop

The host's own I/O and timer are elided. A frame that is not on time still runs, with the flag
false, so a misconfigured start time never stops control (review should-fix S3).

```rust,ignore
let cadence = Cadence::new(0.0, 60.0, 3.2e9)?;            // 60 s polls, about a century
let mut continuity = FrameContinuity::resume(Schedule::Cadence(cadence), saved);
let mut last_time = None;
loop {
    wait_for_tick();
    let reading = seconds_from_nanos(now_nanos() - origin_nanos);
    // On time: stamp the instant. Otherwise run at the reading; the flag reads false.
    let time = match cadence.locate(reading) {
        Ok(Slot::OnTime { instant, .. }) => instant,
        _ => reading,
    };
    if last_time == Some(time) { continue; }               // a second frame for one instant
    let polled = poll_inputs(&mut values);
    if !polled { continuity.report(Break::MissedPoll); }
    // Marks, verdict, execute, accept: nothing else touches the engine in between.
    let marks = EngineMarks::new(engine.last_frame_time());
    let (continuous, token) = continuity.flag(time, marks);   // total: never stops the loop
    values[continuity_slot] = Value::Boolean(continuous);
    if engine.execute_slots(&slots, time, &values).is_ok() {  // the verdict's time, bit for bit
        if let Some(token) = token { let _ = continuity.accept(token); }
        last_time = Some(time);
    }
}
```

## 4. `oce-replay`'s skip records

A replay trace has one row per attempted frame, with a status byte (replay note decision 18).
Rows project into the tracker in order.

| Row status | Engine accepted it | Tracker | Flag on the row |
| --- | --- | --- | --- |
| `Executed` | Yes | `verdict(t)`, then `accept` | The rule's verdict. |
| `Substituted` (an input held or defaulted) | Yes | Open: question 2 of §8 | Open. |
| `Skipped` (`SkipFrame`) | No | `report(MissedPoll)` | None: no frame. |
| `RefusedMissing` | No | `report(MissedPoll)` | None. |
| `RefusedEngine` | No | `report(Refused)` | None. |

**Where the marks come from** (review should-fix S4).

- During a run, replay drives the facade, so it reads the marks from the engine before each row.
- After a run there is no engine. The trace is the engine's record of which frames it accepted, so
  the projection forms the marks from it: the last frame time is the time of the latest row the
  engine accepted. A replay run makes no restore, re-seed or re-anchor, so the record is complete.
  From #1167 on, the count is the one the trace records, or zero while replay issues no re-anchor.

**Recorded time needs a schedule** (round-1 finding B5). A trace under `TimeBase::Recorded` holds
only the rows that were attempted. A recorded hour with no rows shows in no status, so a
status-only projection would read every row true. Both surfaces therefore refuse recorded time
without a declared cadence or maximum gap: the after-run projection, and the live option at
options validation (`ContinuityNeedsSchedule`, name illustrative).

Under `TimeBase::Grid { t0, step }` the schedule defaults to the cadence `(t0, step)` at the
quarter, and the rows sit on its instants.

**No new refusal in existing runs** (round-1 should-fix 5). `TimeBase::tick` stays as it is, and a
test holds it equal, bit for bit, to `Cadence::instant`. The projection builds its `Cadence` only
when continuity is asked for, so a run without the option gains no refusal.

There are two surfaces for one rule:

- **After a run:** `continuity_column(&trace, schedule) -> Vec<Option<bool>>`, with one entry per
  row and `None` where no frame was accepted. This is how a Library witness gets its continuity
  column.
- **During a run:** `ReplayOptions::continuity` names a required Boolean input. Replay fills it on
  every row from the tracker before submission and calls `accept` after an accepted frame. The map
  resolves that input as supplied by replay and refuses a source column for it.

What the live option does to the trace encoding is open: question 3 of §8.

`oce-replay` takes `oce-cadence` as a dependency; leverage-to-leverage dependencies are allowed.
Its `seconds_from_nanos` is the same formula as the one in `oce-cadence`. Whether it re-exports
`oce-cadence`'s or keeps its own under an equality test is the lead's call.

## 5. `oce-bind` and a host-provided input

**Today.** A Library input whose value the host computes carries a derivation claim,
`Computation(text, input classes)`. It binds through the request's `methods` and `derivations`:
a recipe whose scope node stands in for `owner hasPoint output`, with the selection
`{"derivation": id}`. A computation with no inputs uses the same path with `points: []`, which is
how `local_day` binds. For a continuity input that path needs three things that are not in the
building: a site node typed with the input's class, a scope, and a recipe. Without them the row is
`missing-derivation` or `no-candidate`, and the plan is ineligible. Nothing in the report says
that the host, not a building point, supplies the value.

**A correction to round one** (round-1 finding B6). The first round proposed moving `local_day` to
a new table. It cannot move:

- It carries a role claim (`local_day`).
- The Library's committed exchange pairs it with `sample_ok` for AHU-0023.
- The first round's table refused any constraint naming a provided input, so moving `local_day`
  would have invalidated that request.

**The narrowed option** (recommended for question 1 of §8, which is open). A `provided` host table
covers an input that meets all three conditions:

- its derivation claim is a computation with no input classes;
- it carries no role claim;
- no pair, role or distinct constraint names it.

`local_day` fails the second condition and keeps the recipe path, and so does every input with a
role. Rows are fixed-position like the other tables. Sources take the form `[id, path, digest]`
that [#1237](https://github.com/jscott3201/open-control-engine/issues/1237) introduced; its pull
request, #1254, has merged.

```json
"sources": [["g", "<repository path of the subject>", "<digest of the subject>"],
            ["d", "<repository path of the dictionary>", "<digest of the dictionary>"]],
"host": {
  "uses": [["uc", "urn:hp.frameContinuity", null, null, null, ["class", "derivation"],
            [null, null, null, null], ["g", "d"], [], []]],
  "provided": [["pc", "urn:hp.frameContinuity", ["computation", "<the claim's exact text>"],
                ["g", "d"]]]
}
```

The `use` row stays, so the input's claims are read and cited as for any other input. The
`provided` row replaces discovery for that input.

A provided row must not report `determinate`: that would hide that it rests on the host's
declaration alone (round-1 should-fix 12). It gets a decision of its own, `provided`, which plan
eligibility counts as resolved.

| Condition | Reason | Decision |
| --- | --- | --- |
| A claim gap: class absent, conflicting or provisional, or a required field missing | As today | `insufficient` |
| The confirmed class is not exactly `oco:SoftwareSignal` (the reviewed index holds no software-signal classes) | `wrong-class` | `incompatible` |
| The derivation is a function, or a computation with input classes | `wrong-derivation` | `incompatible` |
| The row's text differs from the claim's computation text | `wrong-derivation` | `incompatible` |
| The input carries a role claim | `has-role` | `incompatible` |
| Otherwise | `host-declared` | `provided`, selected `{"provided": "pc"}` |

The reader refuses these at read time, as `invalid-request`:

- a `provided` row whose input has no `use` (`dangling`);
- an input with both a `provided` row and a proposal, method or recipe (`duplicate`);
- an empty operation text or an uncited row (`malformed`);
- a constraint that names a provided input (`malformed`).

`Plan::inputs()` yields `{"provided": "pc"}` for the slot, which tells the host to wire its
tracker there. The binder still computes nothing and proves nothing about how the host computes
the value.

**What it changes.** The exchange is the Library's document, so the Library's exchange change
lands first, as a hard prerequisite. Then `oce/bind/v1` changes in place (rule 9), and every
request gains the table, possibly empty. A request without the table is refused with a typed
error, which is rule 10's test when the change is the first one after a release tag. `oce bind`
output gains a decision value, so the change carries a `**CLI:**` marker and migration steps.

## 6. The hold note

[Block-wise hold](block-wise-hold.md) §7 states the re-anchor's effect on elapsed time. The
paragraph below is added after "The step is simulated time" in the pull request of #1167 that adds
the re-anchor call and its count, because that is the change that makes it true (review
should-fix S10). It states engine facts only. How a rule should react is the rule's design and
stays in the Library (round-1 should-fix 7). It does not present the gap rule as settled, since
question 4 of §8 is open (a nit of the second review).

> **A re-anchor breaks frame continuity.** The engine's re-anchor count changes with each
> re-anchor. The frame-continuity helper compares it from frame to frame, so a host's
> [frame-continuity input](../host-responsibilities.md#time-is-host-supplied) reads false at the
> first frame after a re-anchor, whether or not the host reported it. Under the semantics audit's
> gap rule, elapsed-time blocks pause across the re-anchored interval: a delay or a hold resumes
> where it stopped, and a block that measures a window of `W` seconds of simulated time spans `W`
> plus the gap in real time. Whether the engine should also offer real elapsed time across a
> re-anchor is an open question of the frame-cadence note.

Question 4 is asked together with the Library's own question 3 (reset or keep), on the Library's
evidence once reviewed.

## 7. Tests and build steps

### 7.1 The tests the build ships

These follow the four pillars of `TESTING.md`; thin coverage is a blocking defect.

- **The rule against an oracle.** A brute-force enumeration of every window in each interval
  checks the rule on seeded random frame lists with drops, extra frames, duplicates, unplaced
  frames and reports. It covers the quarter, the half and explicit tolerances, and checks every
  verdict's `reason`, `missed` and `margin`.
- **The fail-safe form** (N2). A NaN injected in place of each time the rule compares reads false,
  in both modes.
- **The partition at the half** (B3). The 30 s and 150 s case of §1.2 reads false. A frame exactly
  on a shared end belongs to the later window, and `locate` and the rule agree on every tie.
- **Jitter below `J`.** Phases 0 and `T/2`, on periods of 0.1 s, 1/3 s, 60 s and 300 s: every
  frame is continuous.
- **Masking** (B4). Declare the phase `T/4` and `T/2` off, with jitter up to and past `T/4`. At
  the quarter, no drop is masked while phase error plus jitter stays below `3T/4`, and every
  unplaced frame reads false with the reason `Unplaced`. At the half, a drop can be masked once
  the error reaches `T/2`; the test asserts that the case exists rather than pinning a rate.
  These are the boundary cases of the table in §1.5.
- **The committed witnesses.** The frame-time columns of the 64 Library files are fixtures that
  name their Library commit, each declared as in §1.6. The counts per column are as in §1.6:
  1,252, 64 and 1,248 false.
- **First frame.** True in `W_0`; false outside it; false after a report. Before the start it is
  refused, and `flag` returns false.
- **Gaps.** One dropped instant: the next frame is false, the one after true, and `missed = 1`.
  Several dropped in a row: one false frame, with `missed` equal to the count. A gap of a year at a
  1 s period and one of 2^40 instants give the same verdict at constant cost. Window ends are
  inclusive below the half.
- **Unknowns** (B1, B2, B7, N1, N2). Each row of §1.3 that the tracker sees is its own test, among
  them:
  - a new tracker on a used engine;
  - tracker state newer, and older, than the engine;
  - a changed schedule on resume;
  - each invalid saved field on resume;
  - a re-seed;
  - a regression, then recovery;
  - an execution time that differs from the verdict's;
  - a report raised between verdict and `accept` that survives;
  - both orderings of N1: a lapse found by `sighted` after the verdict and before `accept`, and a
    sighting later than the next frame;
  - a lapse found while a refused verdict is outstanding;
  - a stale token, and a token used twice;
  - a refused frame that keeps everything pending;
  - several causes, all listed.
- **Maximum gap.** `frames` and `reported`; a `gap` of two periods refused in `frames` mode; the
  first frame against `start`; the gap boundary; a lapse between frames; the detection delay; a
  non-finite sighting; a sighting later than the frame, which is not counted; a regression in
  `sighted`. Two subscriptions with two trackers: one lapses, and the conjunction reads false.
- **The total function.** Every error path returns false and no token.
- **The host loop** (S3). A start time set after the first readings: the frames before it run,
  with the flag false.
- **Construction.** Every `CadenceError` at its boundary, including index 2^53 accepted and
  2^53 + 1 refused at the horizon, the four-unit period and window-gap checks at 1.7e9 s and at
  2^52 s, and an instant at and past `MAX_FRAME_TIME_MAGNITUDE`. After construction, no time up to
  the horizon errors.
- **Large clock.** `t0` of 1.7e9 s and 2^40 s with periods of 0.1 s, 1/3 s and 60 s. Nominal stamps
  at `J = 0` stay continuous over a million frames, and drops are found exactly.
- **Oracles and goldens.** Instants are checked against exact dyadic arithmetic in integers (the
  bound of §3.1). A table of instants as hex bits and a frames-to-verdicts table for the examples
  of §1.2 and §1.6 are compared byte for byte. `MAX_FRAME_TIME_MAGNITUDE` equals `oce_api`'s.
- **The same bits.** The instant golden runs in the determinism subset's x86_64 and aarch64 cells,
  and the crate builds on the three bare-metal targets (step 4).
- **The engine marks.**
  - `Engine::last_frame_time` after an accepted frame, a refused frame, a restore from each codec,
    and a re-seed.
  - The blob entry's `time()` after an accepted frame and after `restore_state_words`, which leaves
    it unchanged.
- **Replay.**
  - Each row status of §4.
  - Recorded time without a schedule is refused on both surfaces.
  - The after-run marks equal the live run's.
  - The grid default holds, and `tick` equals `instant` bit for bit.
  - The live column equals `continuity_column` of the same trace, and chunk sizes change nothing.
  - The trace goldens follow question 3.
- **`oce-bind`.** One control for each row and each read refusal of §5, and a role-bearing input
  refused. A positive plan's `inputs()` yields `{"provided": …}`, and `local_day` binds as today.

### 7.2 Build steps, in order

Each step is one pull request, small enough to verify alone, and a sub-issue of the issue it
serves. Each owes, first-hand on its final head, fmt, clippy and rustdoc for the crates it changes,
those crates' nextest suites and doctests, and its gate row. Host-contract text lands with the step
that makes it true (review should-fix S10).

| Step | Serves | What lands | Owes beyond the crate's own suites | Gate row |
| --- | --- | --- | --- | --- |
| 1 | #1239 | This note marked final, with its entry removed from `website/src/drafts.json`. Nothing else. | None: docs only. | `docs` |
| 2 | #1239 | `Engine::last_frame_time`, the one mark that does not exist yet (§3.3), with its tests and a fragment (Added). | `oce-api`'s suite and doctests; the engine row's workspace build covers its dependents, since the change only adds a read. Goldens byte-identical: no bytes move. | The engine row |
| 3 | #1190 | `crates/leverage/oce-cadence` with `Cadence`, `Tolerance`, `Slot`, `CadenceError` and `seconds_from_nanos`. Its README. The freeze exception in the three places §2 names. The "never embedded" amendments. The host-responsibilities text for nominal instants, under "Time is host-supplied". A fragment (Added). No "same bits" sentence yet. Closes #1190. | None. | The engine row: a new crate moves `Cargo.lock` |
| 4 | #1190 | The crate's bit golden in the determinism subset, and a bare-metal check for a leverage pull request that touches the crate (§2). The files change in this order (AGENTS.md rule 4): `.github/workflows/pr-gate.yml` (every cell that runs the subset, and the bare-metal job's condition), `.github/workflows/release-gate.yml` (its subset and bare-metal cell), `scripts/ci/classify-changes.sh` (an output for the crate's paths, with no lane change), `scripts/ci/check-no-std.sh` (per-crate flags, since the crate has no `alloc` feature), then `.agents/gate.sh` (its subset line). Then the "same bits" sentence of §2, and a fragment. | `release-gate.yml` dispatched on the branch and green before merging. | `full`, since `.agents/gate.sh` changes |
| 5 | #1239 | `FrameContinuity`, `Schedule`, `MaxGap`, `EngineMarks`, `Break`, `Breaks`, `Reason`, `Verdict`, the token, `ContinuityState` and `flag`. The host contract for continuity in the host responsibilities: the rule, the unknowns, the causes, tolerance and the guarantee, maximum gap and what a sighting is, the order of a frame, the marks on both entries, and the one silent failure. A fragment (Added). Needs steps 2 and 3. | The committed-witness fixtures with their Library commit. | `leverage` |
| 6 | #1239 | `oce-replay`'s after-run projection: `continuity_column`, the marks from the trace, the refusal under recorded time without a schedule, and the grid default. A fragment (Added). Needs question 2. | Dependent suites: `oce-verify`, `oce-cli`. Trace goldens byte-identical. | The engine row: the new dependency edge moves `Cargo.lock` |
| 7 | #1239 | The live input `ReplayOptions::continuity`, with the trace encoding as question 3 decides. Fragments, with migration steps if bytes move. Needs question 3. | Dependent suites: `oce-verify`, `oce-cli`. Under 3(a): the four trace fixtures re-blessed in place (rule 9); the workspace version bumped if this is the first format change after a release tag (rule 10); a `**CLI:**` marker, since `oce replay` canonical output changes. | `leverage` |
| 8 | #1239 | `oce-bind`'s `provided` table and decision, as question 1 decides. A format fragment with migration steps and a `**CLI:**` marker. Closes #1239. | Hard prerequisite: the Library's exchange change, merged (#1254 has merged). The dependent suite `oce-cli` (`tests/bind.rs`). `oce/bind/v1` in place (rule 9); the version bump and a test that a request of the previous layout is refused with a typed error (rule 10), if this is the first format change after a tag. | `leverage` |

Outside these steps, the pull request of #1167 that adds the re-anchor call does three more things:

- it adds the re-anchor count on both entries and carries it in the snapshot with the skipped
  total;
- it gives the tracker and `EngineMarks` the count, with the `Reanchor` check;
- it adds the hold note's paragraph (§6).

Rules 9 and 10 in one place:

- `oce-cadence` defines no byte format, and the facade read moves no bytes.
- A trace's canonical bytes (step 7, under question 3) and the binding request (step 8) are
  formats this project defines. Each stays at revision 1 and changes in place, with its fixtures
  re-blessed.
- The first such pull request after a release tag bumps the workspace version.
- Rule 10's refusal test applies to the binding request, which the binder reads. Nothing decodes
  canonical trace bytes, so that test has nothing to refuse there.

Steps 3 and 4 can share a pull request if review is light. Steps 6 and 7 wait for their questions,
and step 8 waits for question 1 and the Library.

## 8. Decisions

**Settled by the owner on 2026-12-18 (#1239):**

- the placement and the freeze exception (§2);
- the quarter default, the half opt-in and the margin (§1.5);
- every unknown fails safe (§1.3);
- the two engine reads and maximum-gap mode (§3.3, §1.7).

**Decided by the lead,** recorded here and open to review:

- **An unplaced frame reads false** (§1.2). This is about attribution, not soundness, and the
  verdict gives it as a reason. It is not an owner decision.
- **The first frame is continuous only in the first window**, as the reading of the owner's "at
  the start instant" (§1.2).
- The re-anchor count lands with #1167 on both entries. The facade gains only the last frame time
  now, and the blob entry's existing `time()` is documented as the firmware host's mark (§3.3).
- `oce-cadence` stays in the leverage lane. Its bit golden joins the determinism subset, and a
  leverage pull request that touches it gets a bare-metal check (§2, step 4).
- Host-contract text lands with the step that makes it true (§7.2).
- An input on a slower schedule uses maximum gap with reported sightings, with one tracker per
  subscription (§1.4, §1.7).
- The saved state is opaque, with accessors and a constructor (§3.2).
- The names (`oce-cadence`, `Cadence`, `Tolerance`, `Slot`, `FrameContinuity`, `Schedule`,
  `Break`, `Reason`, `Verdict`).
- The fresh and consumed sets with single-use tokens (§3.2).
- The tracker's state in the host's envelope, not the engine snapshot.
- One tracker per engine and per schedule.
- Whether `oce-replay` re-exports `seconds_from_nanos`.

**Open.** Each is asked when its build step comes up.

1. **How does `oce-bind` treat a host-provided input?** (step 8)
   - (a) The narrowed `provided` table of §5, with its own decision.
   - (b) No format change: such inputs bind through a recipe with `points: []` and a site node, as
     `local_day` does.
   - The first round's broader table, which would also have moved `local_day`, is withdrawn (B6).

   **Recommended: (a).** An input with no building point binds explicitly, the report says it
   rests on the host's declaration alone, and every role-bearing input keeps its path.
2. **What does a replay substitution do to the flag?** (step 6)
   - (a) Every `Substituted` row reports `MissedPoll`, as the first round proposed. Change-of-value
     and multi-rate traces then always read false.
   - (b) A per-input exclusion: an input declared held by design, because it arrives by change of
     value or at a slower rate, does not count, and every other substitution does.
   - (c) A per-input schedule: each input has its own cadence or maximum gap, and the flag is the
     conjunction.

   **Recommended: (b)**, the first reviewer's: an input that is not excluded counts, which fails
   safe. (c) can wait for a need.
3. **Does the trace record the continuity option?** (step 7)
   - (a) Yes: every trace's options gain a presence byte and, when the option is set, the input and
     the schedule's bits. Every trace's canonical bytes change, with the consequences listed for
     step 7.
   - (b) No live option: the column is computed after the run only, and nothing in a trace changes.

   **Recommended: (a)**, the first reviewer's: a trace says how its column was made.
4. **Should the engine keep real elapsed time across a re-anchor?** (when #1167 builds the
   re-anchor call; asked together with the Library's question 3, reset or keep)
   - (a) No: keep the audit's gap rule. Elapsed-time blocks pause, and a rule that wants real time
     resets on the continuity input.
   - (b) A per-load option under which elapsed-time classes read `t` instead of `t − g`.
   - (c) A second host input carrying the gap's real length.

   **Recommended: (a).** A reset does not depend on how time crosses a gap, and (b) or (c) would
   reopen a ruling for one consumer. The Library answers its own question on its own evidence once
   reviewed.

## 9. Not verified

- No helper exists; every API above is a proposal.
- No engine or Library harness has run the rule. §1.5 and §1.6 come from a throwaway Python model
  of the cadence rule of §1.2, kept out of the tree. §1.6 used the committed witness files' frame
  times, read from a read-only checkout, but neither the Library's harness nor its rules' outputs.
- The token scheme, the checks on resume and the maximum-gap rules (§3.2, §1.7) were not run in
  any model. They rest on the argument in the text and on the tests of §7.1.
- The guard comparison in §1.6 rests on the second review's reading of the witness texts and on
  the model. Neither read the Library guard's code, and the model differs from the texts on
  `float_noise` and at the start of `jitter_half_tick`.
- The precision bound of §3.1 is a standard rounding argument that the author checked on 140,000
  random cases against exact rationals. No reviewer has checked it, and step 3's oracle is what
  proves it.
- The bound on the search's walk is not proven (§3.1).
- The "same bits" claim is not yet shown on aarch64 or the bare-metal targets (step 4).
- The re-anchor call and its count do not exist yet (#1167).
- Nobody checked whether a facade restore changes the frame sequence number. The tracker does not
  rely on it.
- The protocol facts in §1.7 come from the author's knowledge of those protocols. No standard's
  text was read for this note.
- The binder option of §5 was read against `oce-bind`'s current reader, the source rows of #1254
  (merged) and the Library's committed exchange. The Library's exchange document has not been
  changed.
- The Library draft's measured figures are unreviewed. This note quotes none of them and relies on
  none.
