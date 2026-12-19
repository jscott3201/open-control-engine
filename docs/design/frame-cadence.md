# Frame cadence: nominal instants and frame continuity for a host

**Design note for [#1239](https://github.com/jscott3201/open-control-engine/issues/1239) and
[#1190](https://github.com/jscott3201/open-control-engine/issues/1190).** Both serve a host that
runs frames on a schedule. #1190 asks for the nominal instant `t0 + k·period` of a frame; #1239
asks for a Boolean that tells a rule whether an observation was lost since the previous frame.
This note changes no code, golden or published claim. Its build is the eight steps of §7.2. §8 lists
what the owner settled, what the lead decided, and the four questions still open.

This is the fourth round. Three hand reviews each found new sequences in which the flag read true
after a loss. The owner therefore decided on 2026-12-19 that, before the last review, the rules
get a small reference implementation with property tests against a brute-force oracle. This round
fixes what the third review found and what that model found (§7.1). The review records are on the
pull request.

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
  model time of the last accepted frame and a read of the re-anchor count, or of the skipped-time
  total. The tracker uses them to detect a stale restore and a re-anchor itself (§3.3). The engine
  still injects nothing into a rule. The helper also has a maximum-gap mode for hosts with no
  fixed phase and for change-of-value inputs (§1.7).
- **Host-computed values get named `oco:` classes** (owner, 2026-12-19, recorded on
  [open-control-ontology#36](https://github.com/jscott3201/open-control-ontology/issues/36)), so
  the table of §5 accepts the named subclasses of `oco:SoftwareSignal`.

**What CDL says.** OBC §7.16 gives the model of computation: a variable keeps its value until it
is changed, and computation at an instant takes no time. A sequence therefore cannot tell a fresh
sample from a held one, and the language has no notion of a missed sample. Knowledge of a lost
observation has to arrive from outside the graph, as a value on an input. Section numbers are the
public OBC specification's; the project has not read the text of ANSI/ASHRAE Standard 231-2026,
and nothing here is a claim about it.

**What stands behind the rules.** The reference model ran every rule of §1 and §3.2 over 1,350
million generated histories. For a host that keeps the duties of §1.4, no flag read true after a
loss. For a host that polls on time, the flag read false only after one, apart from some frames in
`reported` mode (§7.1). No engine or Library harness has run the rules. §9 lists the rest.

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
for the first frame). Each condition below must hold for the frame to read true. Each is a
comparison that must succeed, so one that cannot be made, such as with a NaN, reads false. At the
half, read `t_n < lo_(k+1)` for `t_n <= hi_k`.

| Condition | Must hold |
| --- | --- |
| **Nothing pending** | No break was reported or detected since the previous frame was accepted (§1.3, §3.2). |
| **In order** | There is no previous frame, or `t_(n-1) <= t_n`. Without this condition, a previous time that is a NaN or lies later can pass the window condition below. |
| **Placed** | For some `k`, `lo_k <= t_n && t_n <= hi_k`. |
| **No empty window** | For every `k`, `lo_k <= t_(n-1) \|\| t_n <= hi_k`: no window lies wholly inside the open interval `(t_(n-1), t_n)`. |
| **First frame** | With no previous frame, `lo_0 <= t_n && t_n <= hi_0`. |

All comparisons are exact comparisons of `f64` values.

**The first frame.** The owner's decision says the first frame is continuous only at the start
instant. The lead reads that as "in the first window": a frame within tolerance of the start
instant is that instant's observation, just as a later frame within tolerance of its instant is.
Requiring the exact instant would make the first frame of every host that does not stamp nominal
instants read false, even when it polled on time.

**Placed is about attribution, not soundness** (a lead's decision, §8). A frame in no window
cannot hide a drop: masking needs a frame inside a neighbouring instant's window (§1.5). It reads
false because the tracker cannot say which instant it observes. **At the default, a frame more
than a quarter period from its instant reads false.** A host that stamps nominal instants always
has a verdict margin of exactly `J`, so it watches the reading's margin from `locate` instead
(§3.1).

**Why the half is a partition.** Closed windows at `J = T/2` share their ends, so one frame can
count for two instants. With `t0 = 0`, `T = 60`, frames at 30 and 150 and the instant at 90
missed, both frames would read true. With the partition, `W_2 = [90, 150)` lies wholly between
them, so 150 reads false.

The rule compares frames with windows, not with each other, so it never asks which instant a
frame "was meant for". Two frames in one window, an extra placed frame or an equal-time frame
never make a frame read false. The other side of this is that **an extra frame less than a period
from a dropped one can stand in for it**: the inputs were read that close to the instant, so the
note does not count it as a loss.

### 1.3 Unknowns read false

These are the owner's third decision. A row costs the consumer false readings, never a wrong true
one. What the tracker cannot see is in §1.4.

| Case | What the tracker does |
| --- | --- |
| A tracker's first frame lies outside `W_0` | It reads false. |
| A frame comes before the start, including a `t0` given in the wrong unit, or past the horizon | `verdict` refuses it (`BeforeStart`, `PastHorizon`) and the total `flag` returns false. With no token, `accept` records nothing. If the host runs the frame anyway, the next verdict sees the engine's newer time and pends `Restore`. |
| Any other error: a non-finite time, a stale or used token | Refused: false. The host loop calls the total `flag`, so no error stops it (§3.4). |
| The clock steps backwards and a time shows it: a frame before the last accepted one, or a frame or a sighting before the last sighting | The tracker pends `ClockStep` and drops its last sighting. A frame before the last accepted one is also refused (`Regression`). This check comes before the range check, so a time before the start counts as well. |
| The frame is unplaced | It reads false, with the reason `Unplaced`. |
| A new tracker starts on an engine that has already accepted frames; the tracker's saved state is older or newer than the engine snapshot; the engine was re-seeded | The engine's last frame time differs from the tracker's. The tracker pends `Restore` and adopts the engine's time. |
| The host ran a frame without a verdict, never called `accept`, called it after the engine refused a frame at a new time, or executed at a time that differs from the verdict's | The same check: `Restore`. **A host that never calls `accept` reads false for ever.** |
| On resume, the schedule differs from the saved one, a saved time is not finite or lies outside the start and the horizon, or a cause bit is unknown | `resume` pends `Restore` and drops the invalid values. |
| A re-anchor happens that the host did not report | From #1167 on, the engine's re-anchor count differs from the one the tracker last saw, so the tracker pends `Reanchor`. Before #1167 no re-anchor call exists. |
| A report is raised, or `sighted` finds a lapse, while a frame runs: after its verdict and before `accept` | It stays pending. `accept` clears exactly the set its verdict consumed (§3.2). |
| The engine refuses the frame | The host does not call `accept`. Everything the verdict consumed stays pending, so a retry reads the same or false. |
| No sighting was made yet, or none since the last one was dropped (`reported` mode, §1.7) | It reads false. The start time is not a sighting. |

### 1.4 The causes, and what only the host can see

The issue names four causes. The tracker detects some of them from the frame times or the engine
marks. Only the host knows the others, so it **reports** them, and the next frame then reads false
whatever the times say.

| Cause | How it shows |
| --- | --- |
| **Missed poll, no frame**: the poll failed, the process stalled, or the frame was refused and not retried | An empty window between two accepted frames. Under a maximum gap, only if the gap is exceeded; the host can report `Refused` to read false without waiting. |
| **Missed poll, frame on held values**: the frame ran at its instant on a held or default value | Not in the times: duty 4 below. |
| **Lapsed subscription**: an input arrives by change of value and its subscription lapsed | Not in the times under a cadence: duty 4. Under a maximum gap with reported sightings, as a silence longer than the gap (§1.7). |
| **Restore after a gap** | If the tracker's state was restored beside the engine's, every window of the downtime is empty. If not, the engine's last frame time differs from the tracker's. |
| **Re-anchor**: the host called the re-anchor of #1167; no block evaluated the interval | From #1167 on, the engine's re-anchor count (§3.3). |
| **Clock step backwards** | A time before one the tracker holds. A step that no such time shows is duty 1. |
| **Restart without a snapshot** | A new or re-seeded engine, so a new run if the host declares the cadence again. Its first frame reads true only in `W_0` of that cadence. What the old run missed is not counted, because nothing of it is left in the engine. On the old cadence the same run goes on, and the first frame reads false past `W_0`. |

**The host's duties.** Each is something the tracker cannot see. The third column is a short
sequence that reads true without the duty, on a 60 s cadence at the quarter unless it says
otherwise. The reference model shows each one (§7.1).

| | The host | Without it |
| --- | --- | --- |
| 1 | Reports `ClockStep` whenever its clock loses time: a step back, a stop, or a wrong reading ahead that is later corrected. After a restart or a re-seed this reaches back to the last frame that the **engine now holds**, or to the start of the run if it holds none. | Frame at 60. The frame due at 120 is lost while the clock loses a minute. The next one reads 120: true. |
| 2 | Declares the cadence again after a clock step in **either** direction, when its timer does not run on that clock and its jitter is not below `T/2 − J` (§1.5). At the half this is every such host. To declare again is `resume` with the new schedule and the tracker's own state. | At the half, a step of 30 s puts every later frame half a period off its instant, and later drops are hidden. |
| 3 | Reports `Restore` whenever it restores the engine under a tracker that keeps running. | Frames at 0 and 60, saved. The clock loses 120 s, and the frame due at 180 reads 60 again: false. The saved state comes back, whose last time is also 60. The next frame reads 120: true. |
| 4 | Reports `MissedPoll` or `LapsedSubscription` before **every** frame that runs on a held or stale value, not once. | The poll fails at 60 and at 120, reported at 60 only: 120 reads true. |
| 5 | Keeps the order of a frame (§3.2): nothing else touches the engine from the marks to the `accept`. | A restore or a re-seed between the marks and the execution **is never detected, at that frame or at any later one**: after the execution the engine holds the time the tracker expects. |
| 6 | After a re-anchor inside a frame, takes the marks and the verdict again before it submits the frame again. | The frame submitted again unchanged carries the first verdict's true across the interval nobody evaluated (§6). |
| 7 | Calls `accept` only for a frame the engine accepted. | At a new time the marks show the mistake. At a time equal to the last one nothing does, and the pending causes are gone. |
| 8 | Stores the tracker's state with the same protection as the engine's snapshot. | A saved cause that is cleared is not seen. The other fields are checked against the engine and the schedule. |

Duty 1 does not arise for a host that takes frame times from a monotonic clock, which is what the
[host responsibilities](../host-responsibilities.md#time-is-host-supplied) already ask for. The
duties of `reported` mode are in §1.7.

A host keeps one tracker per engine and one per schedule, and supplies the conjunction of their
flags. **An input on a slower schedule than the frames uses the maximum-gap mode with reported
sightings** (§1.7), with a sighting at each successful read of that input. A cadence tracker at
the slower period, fed every frame, would read the frames between its windows false for ever.

### 1.5 Tolerance, phase and the guarantee

The tracker cannot know which instant a host meant a frame for, so it cannot check its own
premise. Call a frame's **error** `e` its distance from that instant: the phase error of the
declaration plus the frame's jitter `j`.

| What holds for every frame | What the flag does | At the quarter | At the half |
| --- | --- | --- | --- |
| `e <= J` | It is exact: the frame after a dropped instant reads false, and no other frame does. | `e <= T/4` | `-T/2 <= e < T/2` |
| `e < T − J`, or `j < T/2 − J` whatever the phase | No drop is hidden. A frame with an error above `J` is unplaced and reads false, which is safe. | `e < 3T/4`, or `j < T/4` | As above; the second never holds |
| Neither | A frame can land in a neighbouring instant's window and hide a drop there. This is the one silent failure. | | |

The second bound holds because two frames around a dropped one are at least `2T − 2j` apart, which
is then more than `T + 2J`, and every open interval that long contains a whole window. Both bounds
are sharp: with a sixteenth of a period more, the search finds a hidden drop. So a host on the
quarter default needs no right phase to be safe, only jitter below a quarter period. A host on the
half needs phase and jitter together below half a period.

A clock step moves the phase of a host whose timer does not run on that clock, which is why duty 2
exists. Each verdict reports the frame's margin, so a host or a test can watch how close the
declaration runs to `J`. A margin that shrinks toward zero is phase drift.

For a host that stamps nominal instants, `e`, `j` and the margin to watch are those of the reading
that `locate` classifies (§3.1).

### 1.6 The Library's committed witnesses

This records what bears on the Library's question 6, the helper's jitter tolerance. An earlier
throwaway Python model of §1.2, kept out of the tree, read the frame-time column of all 64 replay
witness files committed under `evidence/<card>/witnesses/replay-*.json` in the Library at
`acf734e2`, the tip of its `development` branch on 2026-12-19. The periods come from the cards:
300 s for AHU-0004, HP-0002 and HW-0001, 180 s for FCU-0001, and 60 s for CHW-0009, PMP-0004,
RTU-0001 and TOWER-0003.

The first two columns of counts declare each file at the phase of the host its text describes: the
half tick for `jitter_half_tick`, the restart time for `restart` (a new run), and 0 for the rest.
The third declares the half with the phase half a period off the grid, the declaration the second
review found the Library's present guard to match, frame for frame.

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
the other files in turn masked no drop at the quarter. At the half, with the phase half a period
off, it masked 4 of 1,176 in `float_noise` and 4 of 1,176 in `jitter_across_grid`.

The third declaration differs from the witness texts in two places: it reads every other frame of
`float_noise` false, where they say the guard's tolerance absorbs the noise, and it reads the start
of `jitter_half_tick` true, where they say it reads a skip. Neither the reviews nor this note read
the guard's code.

**What this means for the Library.** It is choosing between two meanings of the flag, not opting
files in:

- **The host's schedule:** false when an observation the host scheduled was missed. This is the
  helper at the host's declared cadence, the first two columns.
- **The rule's grid:** false when a frame interval spans two of the rule's sample instants. This
  is the present guard, the third column, which is also the declaration under which the half can
  hide a drop (§1.5).

The classes `jitter_half_tick`, `jitter_across_grid` and `restart` are for the Library to
re-decide under whichever meaning it chooses. The question is posted on
[open-control-library#285](https://github.com/jscott3201/open-control-library/issues/285). This
note recommends nothing for the Library beyond that.

### 1.7 Maximum-gap mode

Use it for a host with no fixed phase, such as a loop that sleeps a period after each frame, and
for an input that arrives by change of value or at a slower rate than the frames. It has two
forms:

- **`MaxGap::frames(start, period)`.** Each accepted frame is a sighting: the host polls every
  input on every frame. The gap is one and a half periods. `frames_with_gap` takes another gap, of
  at least one period and below two, as an explicit choice.
- **`MaxGap::reported(start, gap)`.** Each `sighted(t)` call is a sighting, and frames are not.
  Use one tracker per subscription: a tracker shared by two stays true while one of them is
  silent.

The frame at `t_n` reads true only when nothing is pending, `start <= t_n`, and the row for its
form holds. Each condition must succeed, as in §1.2.

| Form | Must hold | Margin |
| --- | --- | --- |
| `frames`, first frame | `t_n − start <= period / 4` | `period / 4 − (t_n − start)` |
| `frames`, later | `t_(n-1) <= t_n` and `t_n − t_(n-1) <= gap` | `gap − (t_n − t_(n-1))` |
| `reported`, with a last sighting `p` | `p <= t_n` and `t_n − p <= gap` | `gap − (t_n − p)` |
| `reported`, with none | Never | Minus infinity |

**What happens to the last sighting.** It is all that vouches for the host's copy of the input, so
the tracker drops it whenever it no longer can:

| Event | Effect |
| --- | --- |
| The run's first sighting | Compared with `start`: later than `start + gap` pends `LapsedSubscription`. |
| A sighting at most `gap` after the last | It becomes the last sighting. |
| A sighting more than `gap` after the last | Pends `LapsedSubscription` and becomes the last sighting. |
| A sighting before the last | Pends `ClockStep` and becomes the last sighting. |
| A frame before the last sighting | Pends `ClockStep`; the last sighting is dropped. |
| A non-finite sighting | Refused, pends `LapsedSubscription`; the last sighting is dropped. |
| The host reports `ClockStep` or `LapsedSubscription` | The last sighting is dropped. |
| `resume` | The last sighting is dropped, because the new process holds no copy of the input. |
| The marks pend `Restore` before the run's first sighting | Counts as a drop: a new tracker on an engine that has run cannot measure from `start`, because it does not know what the clock did since. |
| The first sighting after a drop | Pends `LapsedSubscription`, because there is nothing to measure the silence from, and becomes the last sighting. |

So after a drop or a resume, the flag stays false until a sighting arrives. The first frame after
that sighting reads false as well, and the one after it can read true.

**What a sighting is.** Evidence that the host's copy of the input's value is current at that
time: a notification that carries the value, or a successful re-read. A keep-alive that carries no
value counts only when both of these hold:

- the transport numbers its messages, and the host reports any gap in the numbering as
  `LapsedSubscription`. Without numbering, a keep-alive shows that the channel is open, not that
  the host's copy is current;
- the host holds a value for it to vouch for. There is none before the first value arrives, and
  none after a gap in the numbering until a value arrives again.

**What time a sighting carries.** The time that a frame taken at the same moment would carry: for
a host that stamps nominal instants, the stamp of §3.4, not the reading. A value polled for a
frame therefore carries the frame's own time. With the raw reading, a late poll would come out
later than its frame, and every such frame would read false. Stamps keep the order of the
readings, so a sighting never comes out later than the next frame. In doubt an earlier time is
safe. The gap then holds to within `2J` of real time.

**What true means.**

- In `frames` mode, for a host whose frames lie within jitter `j` of the period `T`, no drop is
  hidden while `j < (2T − gap) / 2`, and nothing reads false without a loss while
  `j <= (gap − T) / 2`. At the default gap both bounds are a quarter period, to match the default
  tolerance, with no phase to declare. A wider gap hides more: `gap = 110` on 60 s hides a drop at
  5 s of jitter (frames at 0, 65 and 175). A gap of exactly one period reads false whenever the
  subtraction rounds up.
- **In `reported` mode, true means only "no silence longer than `gap`".** It says nothing about an
  observation the host meant to make inside the gap, and nothing about dropped frames. A host that
  needs either supplies the conjunction with a cadence or a `frames` tracker.

A slow frame that reads false is a false reading, which is safe. **Detection delay:** a lapse is
seen at the first frame more than `gap` after the last sighting. An input that changes rarely and
is not re-read reads false after `gap` even though nothing was lost; a periodic re-read avoids
that and shortens the delay, since each one is a sighting.

**What other systems do.** Protocols with keep-alives number their messages so that silence can be
told from loss: OPC UA subscriptions, IEC 61850 GOOSE and MQTT Sparkplug all do. A BACnet COV
notification carries the value, which makes each one a sighting, but no sequence number.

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
- **Lane.** It stays in the leverage lane, and AGENTS.md rule 5 is unchanged. Step 4 adds two
  things: its bit golden joins the determinism subset, which runs in the native x86_64 and aarch64
  cells, and a leverage pull request that touches the crate gets a bare-metal check (§7.2).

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
- **The same bits everywhere is a claim to earn, not to assume.** The crate uses only correctly
  rounded binary64 operations and float-to-integer conversion, and Rust never fuses a multiply and
  an add on its own. The last bit can still differ where a compiler fuses `t0 + k * T`, as some C
  compilers do by default, and on x87, which rounds twice. So the note claims only this: Rust on
  binary64 targets without x87, and other implementations that neither fuse nor double-round, stamp
  the same bits. Even that waits until step 4 builds the crate for the three bare-metal targets
  (`thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf`, `wasm32-unknown-unknown`) and runs its
  bit golden in the native aarch64 cells beside x86_64.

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

**Errors are found at construction.** `new` and `with_tolerance` refuse, each atomically:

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
refusal. Meanwhile the model's test against every window counted checks it (§7.1).

**Precision on a large clock.**

- The stamp is recomputed from the integer `k` every time, never accumulated. For `t0 >= 0` it is
  within one unit in the last place of the exact `t0 + k·T` of the two `f64` values. The author
  checked this against exact rationals: the worst case was 0.95 units over 140,000 random cases,
  with `t0` from 0 to 1.7e9 s, periods from 1 ms to 300 s and `k` below 2^40. For a negative
  `t0` the bound is one unit of the larger of `|k·T|` and `|s_k|`. Adding the period instead
  (`t += 0.1`) is 5.7e-5 s off after 600 frames from 1.7e9 s.
- A run origin near the start keeps the unit small: 2.4e-7 s at UNIX epoch seconds (1.7e9),
  3.7e-9 s a year into a run, and 1.5e-11 s within a day. The minimum step at 1.7e9 s is 9.5e-7 s.

### 3.2 `FrameContinuity`: the flag (#1239)

```rust,ignore
pub enum Schedule { Cadence(Cadence), MaxGap(MaxGap) }

pub struct MaxGap { /* start, gap, and the period in frames mode */ }
impl MaxGap {
    /// Frames are the sightings, at most one and a half periods apart.
    pub fn frames(start: f64, period: f64) -> Result<MaxGap, CadenceError>;
    /// Frames are the sightings, at a gap from one period to below two. An explicit opt-in.
    pub fn frames_with_gap(start: f64, period: f64, gap: f64) -> Result<MaxGap, CadenceError>;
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
    /// The margin (§1.1, and §1.7 under a maximum gap).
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
                      pending: Breaks) -> ContinuityState;
    pub fn schedule(&self) -> ScheduleBits;
    pub fn last_frame(&self) -> Option<f64>;
    pub fn pending(&self) -> Breaks;
}

impl FrameContinuity {
    pub fn new(schedule: Schedule) -> FrameContinuity;
    /// Never fails: an invalid field or a different schedule pends `Restore` (§1.3). With the
    /// tracker's own state, this is also how a host declares its cadence again.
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

**Both maximum-gap constructors refuse at construction**, and each condition must succeed, so that
a NaN is refused too. With `M` for `MAX_FRAME_TIME_MAGNITUDE`:

| Value | Must hold | Otherwise |
| --- | --- | --- |
| `start` | `abs(start) <= M` | A start that no frame can reach. |
| `period` (`frames`) | `period > 0 && period <= M` | |
| `gap` (`frames_with_gap`) | `period <= gap && gap < 2 * period` | Below a period every frame reads false; from two periods on, no single drop shows. |
| `gap` (`reported`) | `gap > 0 && gap <= M` | An infinite gap never lapses. |

**What a verdict checks, in order.** Each check costs constant time.

| | Check | When it fails |
| --- | --- | --- |
| 1 | The time is finite. | Refused, and nothing moves. |
| 2 | The engine's last frame time is finite, or there is none. | Refused; pends `Restore`. |
| 3 | The engine's last frame time has the same bits as the tracker's. | Pends `Restore` and adopts the engine's. |
| 4 | From #1167 on: the engine's re-anchor count is the tracker's. | Pends `Reanchor` and adopts the engine's. |
| 5 | In `reported` mode, the last sighting is at or before the time. | Pends `ClockStep` and drops the last sighting. |
| 6 | The last accepted frame is at or before the time. | Refused (`Regression`); pends `ClockStep`. |
| 7 | The time lies between the start and the horizon. | Refused (`BeforeStart`, `PastHorizon`). |
| 8 | The rule of §1.2 or §1.7, with nothing pending. | False, with the reason. |

Checks 5 and 6 come before 7 because a clock that steps back far enough gives times before the
start. Refused without a cause, they would leave no trace once the clock caught up.

**Reports, detections and tokens.** The tracker keeps two sets of causes:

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

**The order of a frame.** Six steps run in this order:

1. Poll the inputs and report what the poll revealed.
2. Read the marks.
3. Take the verdict.
4. Write the flag into the frame's inputs.
5. Execute at the verdict's time, the same `f64` bit for bit.
6. Call `accept` if the engine accepted the frame.

Nothing else touches the engine from step 2 to step 6: no restore, no re-seed, no re-anchor, no
other frame. If the engine refuses the frame and the host re-anchors, it goes back to step 2
(duty 6). A report raised after the verdict goes to fresh, for the next frame. A restore or a
re-seed between steps 2 and 5 leaves no trace (duty 5). A different execution time, or a frame run
without a verdict, shows as `Restore` at the next verdict.

**State between frames.** `ContinuityState` holds the schedule's bits, the last accepted time and
the union of the two sets of causes; from #1167 on, also the re-anchor count the tracker last saw.
It holds no sighting, because `resume` would drop it (§1.7).

It does not belong in the engine's snapshot. The snapshot is the engine's own revision-1 bytes,
and the owner kept the engine injecting nothing. The host keeps the state in the envelope it
already owes beside each snapshot
([persist engine state](../host-responsibilities.md#persist-engine-state-outside-the-engine)).
The two writes need no ordering: any mismatch between tracker and engine reads false at the next
verdict (§1.3). The crate defines no byte encoding, so the type adds no format under rules 9 and
10. Its accessors and constructor are frozen API from 1.0; its fields are not public.

### 3.3 The engine marks

**The marks must come from the engine** the frame executes on, read just before the verdict. A host
must not form them from its own bookkeeping: the check exists to catch that bookkeeping going wrong.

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
false, so a misconfigured start time never stops control.

```rust,ignore
let cadence = Cadence::new(0.0, 60.0, 3.2e9)?;            // 60 s polls, about a century
let mut continuity = FrameContinuity::resume(Schedule::Cadence(cadence), saved);
if clock_lost_time_since(last_frame_of(&engine)) {        // duty 1, across the restart
    continuity.report(Break::ClockStep);
}
loop {
    wait_for_tick();
    if clock_lost_time() { continuity.report(Break::ClockStep); }  // never, on a monotonic clock
    let reading = seconds_from_nanos(now_nanos() - origin_nanos);
    // On time: stamp the instant. Otherwise run at the reading; the flag reads false.
    let time = match cadence.locate(reading) {
        Ok(Slot::OnTime { instant, .. }) => instant,
        _ => reading,
    };
    if engine.last_frame_time() == Some(time) { continue; }  // a second frame for one instant
    let polled = poll_inputs(&mut values);
    if !polled { continuity.report(Break::MissedPoll); }  // at every frame on a held value
    // Marks, verdict, execute, accept: nothing else touches the engine in between.
    let marks = EngineMarks::new(engine.last_frame_time());
    let (continuous, token) = continuity.flag(time, marks);   // total: never stops the loop
    values[continuity_slot] = Value::Boolean(continuous);
    if engine.execute_slots(&slots, time, &values).is_ok() {  // the verdict's time, bit for bit
        if let Some(token) = token { let _ = continuity.accept(token); }
    }
}
```

The loop asks the engine, not a variable of its own, whether an instant has already run: after a
restart a variable is empty, and the same instant would run twice.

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

**Where the marks come from.**

- During a run, replay drives the facade, so it reads the marks from the engine before each row.
- After a run there is no engine. The trace is the engine's record of which frames it accepted, so
  the projection forms the marks from it: the last frame time is the time of the latest row the
  engine accepted. A replay run makes no restore, re-seed or re-anchor, so the record is complete.
  From #1167 on, the count is the one the trace records, or zero while replay issues no re-anchor.

**Recorded time needs a schedule.** A trace under `TimeBase::Recorded` holds only the rows that were
attempted. A recorded hour with no rows shows in no status, so a status-only projection would read
every row true. Both surfaces therefore refuse recorded time without a declared cadence or maximum
gap: the after-run projection, and the live option at options validation (`ContinuityNeedsSchedule`,
name illustrative).

Under `TimeBase::Grid { t0, step }` the schedule defaults to the cadence `(t0, step)` at the
quarter, and the rows sit on its instants.

**No new refusal in existing runs.** `TimeBase::tick` stays as it is, and a test holds it equal, bit
for bit, to `Cadence::instant`. The projection builds its `Cadence` only when continuity is asked
for, so a run without the option gains no refusal.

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
`Computation(text, input classes)`. It binds through the request's `methods` and `derivations`: a
recipe whose scope node stands in for `owner hasPoint output`, with the selection `{"derivation":
id}`. A computation with no inputs uses the same path with `points: []`, which is how `local_day`
binds. For a continuity input that path needs three things that are not in the building: a site node
typed with the input's class, a scope, and a recipe. Without them the row is `missing-derivation` or
`no-candidate`, and the plan is ineligible. Nothing in the report says that the host, not a building
point, supplies the value.

**`local_day` stays where it is.** It carries a role claim, and the Library's committed exchange
pairs it with `sample_ok` for AHU-0023. A table that refuses any constraint naming a provided input
cannot hold it.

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
declaration alone. It gets a decision of its own, `provided`, which plan eligibility counts as
resolved.

| Condition | Reason | Decision |
| --- | --- | --- |
| A claim gap: class absent, conflicting or provisional, or a required field missing | As today | `insufficient` |
| The confirmed class is neither `oco:SoftwareSignal` nor a named subclass of it in the reviewed index | `wrong-class` | `incompatible` |
| The derivation is a function, or a computation with input classes | `wrong-derivation` | `incompatible` |
| The row's text differs from the claim's computation text | `wrong-derivation` | `incompatible` |
| The input carries a role claim | `has-role` | `incompatible` |
| Otherwise | `host-declared` | `provided`, selected `{"provided": "pc"}` |

**Named subclasses.** The owner decided on 2026-12-19 that a value a host computes gets a named
`oco:` class. The binder tells such a class from any other by the subclass facts of the reviewed
index, whose digest the reader pins. That index holds only equipment classes today, and only
equipment qualifiers use its edges, so step 8 also adds the subclass facts of `oco:SoftwareSignal`
from the ontology release the Library pins. A class that is not in the index yet reads
`wrong-class`, which fails safe. With a class of its own, such an input needs no role to say what
it is, so it meets the second condition above.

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
the re-anchor call and its count, because that is the change that makes it true. It states engine
facts only. How a rule should react is the rule's design and stays in the Library. It does not
present the gap rule as settled, since question 4 of §8 is open.

> **A re-anchor breaks frame continuity.** The engine's re-anchor count changes with each re-anchor.
> The frame-continuity helper compares it from frame to frame, so a host's [frame-continuity
> input](../host-responsibilities.md#time-is-host-supplied) reads false at the first frame after a
> re-anchor, whether or not the host reported it. A host that re-anchors inside a frame and submits
> it again takes the flag again first. Under the semantics audit's gap rule, elapsed-time blocks
> pause across the re-anchored interval: a delay or a hold resumes where it stopped, and a block
> that measures a window of `W` seconds of simulated time spans `W` plus the gap in real time.
> Whether the engine should also offer real elapsed time across a re-anchor is an open question of
> the frame-cadence note.

The audit's pattern for `EventBudgetExceeded` is to re-anchor at `t(k)` and "resubmit that frame
unchanged" ([semantics audit](cdl-semantics-audit.md) §4). The model showed that this holds for
every input but the flag: the frame would carry a true taken before the re-anchor. The pull request
of #1167 says so where it documents the call.

Question 4 is asked together with the Library's own question 3 (reset or keep), on the Library's
evidence once reviewed.

## 7. Tests and build steps

### 7.1 The reference model, and the tests the build ships

**The model.** Branch `leverage/cadence-oracle` holds the rules as a small reference implementation,
written to be read beside this note, and tests only: the directory
`crates/leverage/oce-cadence/tests/continuity`. Step 5 adopts it as the crate's test oracle and runs
the crate's tracker beside the reference one. It has four parts:

- **The rules** of §1.2, §1.3, §1.7 and §3.2. Each can be switched off on its own.
- **An oracle** that shares no helper with the rules. It reads a log of what really happened, in
  whole ticks of true time: which observations were due, which frames ran on which inputs, saves,
  restores, re-seeds, re-anchors, and when the host's copy of an input equalled its source. From
  that it says whether an observation is missing from the engine's state and how long each silence
  was.
- **A simulated host** that keeps the duties of §1.4 and §1.7. Each can be neglected on its own.
- **A seeded generator**, and a shrinker that reduces a wrong reading to a few lines.

Sixteen ticks make a period. The histories mix jitter and phase error up to the bounds of §1.5,
drops, held values, refused, retried and repeated frames, NaN, infinite and wildly wrong clock
readings, clock steps both ways, lost, repeated and stale accepts, extra frames, restores and
re-seeds with old and new state, crashes with every saved field damaged in turn, re-anchors,
notifications, lost messages, keep-alives and dead subscriptions. Frames are stamped with readings
or with nominal instants, at four tick lengths and three origins up to 1.7e9 s.

The property: a flag never reads true when the oracle says that something was lost. The last runs
used seeds 2 and 3, against which the rules and the model were corrected, and seed 4, which ran
once, on the final model. Each took 15 million histories for each of thirty combinations: the six
declarations below, with jitter alone and with drops for both kinds of host, and with everything for
hosts in bounds.

| Declaration | Frames judged | Wrongly true | Needlessly false: in bounds | Needlessly false: on time |
| --- | --- | --- | --- | --- |
| Cadence, quarter (default) | 1,929 million | 0 | 55.7 % | 0.0 % |
| Cadence, half | 1,966 million | 0 | 7.5 % | 0.0 % |
| Cadence, `J` from 0 to `7T/16` | 1,923 million | 0 | 59.6 % | 0.0 % |
| `frames`, default gap | 1,938 million | 0 | 12.8 % | 0.0 % |
| `frames`, gap from `T` to below `2T` | 1,922 million | 0 | 12.1 % | 0.0 % |
| `reported`, gap from `0.6T` to `3.75T` | 1,938 million | 0 | 14.2 % | 0.0 % |

"In bounds" hosts have any phase and jitter that §1.5 allows, so most false readings there are
unplaced frames. "On time" hosts have the right phase, jitter within the tolerance and a re-read
at every frame. Both columns are for jitter alone. With drops as well, an "on time" flag is false
exactly after a loss, except in `reported` mode. There another 1.35 % of frames read false: a
nominal stamp moves a time by up to `J`, a keep-alive without numbering does not count even when the
copy was current, and a silence of exactly the gap can be lost to rounding.

**What else the tests show.**

- Every rule carries its weight: without it, the search or a named sequence reads true wrongly.
  Three rules are a second line that the search has not needed, in 60 million histories without
  each: the checks of the schedule and of the fields on resume, and the in-order condition of §1.2.
  Each has a direct test.
- Every duty of §1.4 and §1.7 carries its weight in the same way, and the sequences of §1.4 are
  named tests.
- The bounds of §1.5 and §1.7 are sharp: one tick beyond them, the search finds a hidden drop.
- The exact sequences of the three reviews are named tests. Those of the third review run against
  the rules as it read them, where they read true, and against these, where they read false.

**What the search found beyond the reviews**, now in the rules or the duties:

| Found | Answer |
| --- | --- |
| A clock step back to before the start was refused without a cause, for frames and for sightings | Checks 5 and 6 before 7 (§3.2) |
| `resume` kept a sighting, though the new process holds no copy of the input | Dropped (§1.7) |
| The first sighting after a drop measured no silence | Pends a lapse (§1.7) |
| A new tracker on a restored engine measured its first sighting from a start that a clock step had made stale | Counts as a drop (§1.7) |
| A reported lapse left the last sighting in place, so the flag read true again on a copy known to be stale | Dropped (§1.7) |
| A clock step inside an outage, before a restart, or before a restart and a re-seed leaves no trace | Duty 1 |
| A clock step moves the phase of a free-running timer | Duty 2 |
| A restore to a state with the same last time leaves no trace | Duty 3 |
| A held value reported once | Duty 4 |
| A frame submitted again after a re-anchor kept its flag | Duty 6 |
| An `accept` after a refused frame at an equal time | Duty 7 |
| A keep-alive vouched for a value the host did not hold | §1.7 |

**The model does not cover** the precision of §3.1 beyond those tick lengths and origins, a host
that changes its period or tolerance during a run (one named sequence does), a real engine, two
threads, the latency of a message, replay (§4) or the binder (§5).

**The tests the build adds.** These follow the four pillars of `TESTING.md`; thin coverage is a
blocking defect. Everything above runs against the crate's tracker. Beyond it:

- **Verdict detail.** `reason`, `missed`, `margin` and `breaks` of every verdict equal the
  reference tracker's.
- **The committed witnesses.** The frame-time columns of the 64 Library files are fixtures that
  name their Library commit, each declared as in §1.6. The counts per column are as in §1.6:
  1,252, 64 and 1,248 false.
- **Long gaps.** A gap of a year at a 1 s period and one of 2^40 instants give the same verdict at
  constant cost.
- **The host loop.** A start time set after the first readings: the frames before it run, with the
  flag false.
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
- **The engine marks.** `Engine::last_frame_time` after an accepted frame, a refused frame, a
  restore from each codec and a re-seed. The blob entry's `time()` after an accepted frame and
  after `restore_state_words`, which leaves it unchanged.
- **Replay.** Each row status of §4. Recorded time without a schedule is refused on both surfaces.
  The after-run marks equal the live run's. The grid default holds, and `tick` equals `instant`
  bit for bit. The live column equals `continuity_column` of the same trace, and chunk sizes change
  nothing. The trace goldens follow question 3.
- **`oce-bind`.** One control for each row and each read refusal of §5, a named subclass of
  `oco:SoftwareSignal` accepted, and a role-bearing input refused. A positive plan's `inputs()`
  yields `{"provided": …}`, and `local_day` binds as today.

### 7.2 Build steps, in order

Each step is one pull request, small enough to verify alone, and a sub-issue of the issue it
serves. Each owes, first-hand on its final head, fmt, clippy and rustdoc for the crates it changes,
those crates' nextest suites and doctests, and its gate row. Host-contract text lands with the step
that makes it true.

| Step | Serves | What lands | Owes beyond the crate's own suites | Gate row |
| --- | --- | --- | --- | --- |
| 1 | #1239 | This note marked final, with its entry removed from `website/src/drafts.json`. Nothing else. | None: docs only. | `docs` |
| 2 | #1239 | `Engine::last_frame_time`, the one mark that does not exist yet (§3.3), with its tests and a fragment (Added). | `oce-api`'s suite and doctests; the engine row's workspace build covers its dependents, since the change only adds a read. Goldens byte-identical: no bytes move. | The engine row |
| 3 | #1190 | `crates/leverage/oce-cadence` with `Cadence`, `Tolerance`, `Slot`, `CadenceError` and `seconds_from_nanos`. Its README. The freeze exception in the three places §2 names. The "never embedded" amendments. The host-responsibilities text for nominal instants, under "Time is host-supplied". A fragment (Added). No "same bits" sentence yet. Closes #1190. | None. | The engine row: a new crate moves `Cargo.lock` |
| 4 | #1190 | The crate's bit golden in the determinism subset, and a bare-metal check for a leverage pull request that touches the crate (§2). The files change in this order (AGENTS.md rule 4): `.github/workflows/pr-gate.yml` (every cell that runs the subset, and the bare-metal job's condition), `.github/workflows/release-gate.yml` (its subset and bare-metal cell), `scripts/ci/classify-changes.sh` (an output for the crate's paths, with no lane change), `scripts/ci/check-no-std.sh` (per-crate flags, since the crate has no `alloc` feature), then `.agents/gate.sh` (its subset line). Then the "same bits" sentence of §2, and a fragment. | `release-gate.yml` dispatched on the branch and green before merging. | `full`, since `.agents/gate.sh` changes |
| 5 | #1239 | `FrameContinuity`, `Schedule`, `MaxGap`, `EngineMarks`, `Break`, `Breaks`, `Reason`, `Verdict`, the token, `ContinuityState` and `flag`. The host contract for continuity in the host responsibilities: the rule, the unknowns, the causes, tolerance and the guarantee, maximum gap and what a sighting is, the host's duties, the order of a frame, the marks on both entries, and the one silent failure. The reference model as the crate's test oracle (§7.1). A fragment (Added). Needs steps 2 and 3. | The committed-witness fixtures with their Library commit. The long search of the model, in release code, on the crate's tracker. | `leverage` |
| 6 | #1239 | `oce-replay`'s after-run projection: `continuity_column`, the marks from the trace, the refusal under recorded time without a schedule, and the grid default. A fragment (Added). Needs question 2. | Dependent suites: `oce-verify`, `oce-cli`. Trace goldens byte-identical. | The engine row: the new dependency edge moves `Cargo.lock` |
| 7 | #1239 | The live input `ReplayOptions::continuity`, with the trace encoding as question 3 decides. Fragments, with migration steps if bytes move. Needs question 3. | Dependent suites: `oce-verify`, `oce-cli`. Under 3(a): the four trace fixtures re-blessed in place (rule 9); the workspace version bumped if this is the first format change after a release tag (rule 10); a `**CLI:**` marker, since `oce replay` canonical output changes. | `leverage` |
| 8 | #1239 | `oce-bind`'s `provided` table and decision, as question 1 decides, with the software-signal subclass facts in the reviewed index (§5). A format fragment with migration steps and a `**CLI:**` marker. Closes #1239. | Hard prerequisite: the Library's exchange change, merged (#1254 has merged). The dependent suite `oce-cli` (`tests/bind.rs`). `oce/bind/v1` in place (rule 9); the version bump and a test that a request of the previous layout is refused with a typed error (rule 10), if this is the first format change after a tag. | `leverage` |

Outside these steps, the pull request of #1167 that adds the re-anchor call does three more things:

- it adds the re-anchor count on both entries and carries it in the snapshot with the skipped
  total;
- it gives the tracker and `EngineMarks` the count, with the `Reanchor` check;
- it adds the hold note's paragraph, and says where it documents the call that a frame submitted
  again takes its flag again (§6).

The refusal test of rule 10 applies to the binding request only (step 8), since nothing decodes a
trace's canonical bytes (step 7).

Steps 3 and 4 can share a pull request if review is light. Steps 6 and 7 wait for their questions,
and step 8 waits for question 1 and the Library.

## 8. Decisions

**Settled by the owner** (2026-12-18 and 2026-12-19, #1239): the list at the top of this note, and
a reference model with an oracle before the last review, which becomes the crate's test oracle
(§7.1).

**Decided by the lead,** recorded here and open to review. Where the model forced a choice, the
fail-safe one was taken.

| Decision | Where |
| --- | --- |
| An unplaced frame reads false. This is about attribution, not soundness. | §1.2 |
| The first frame is continuous in the whole first window, as the reading of the owner's "at the start instant". With frames as sightings it is within a quarter period after the start. | §1.2, §1.7 |
| An extra frame less than a period from a dropped one can stand in for it, and that is not a loss. | §1.2 |
| What a sighting is, what time it carries, and that a keep-alive counts only on a numbered transport and for a value the host holds. | §1.7 |
| A frame before the last sighting is a clock step. Every clock step, reported lapse and resume drops the last sighting, and the next one pends a lapse. | §1.7 |
| The default gap of one and a half periods, the explicit wider one, and the refusal of two periods or more. | §1.7 |
| The clock is checked before the range. | §3.2 |
| An engine that holds no frame stands at the start of the cadence as last declared, so what was missed before that is not a loss. | §1.4 |
| What the tracker cannot see is a host duty, not a new mode or a new input. | §1.4 |
| An input on a slower schedule uses maximum gap with reported sightings; one tracker per engine, per schedule and per subscription. | §1.4, §1.7 |
| The re-anchor mark is a count, not the skipped total the owner also allowed. It lands with #1167 on both entries. The facade gains only the last frame time now, and the blob entry's existing `time()` is the firmware host's mark. | §3.3 |
| The fresh and consumed sets with single-use tokens. | §3.2 |
| The saved state is opaque, with accessors and a constructor, holds no sighting, and lives in the host's envelope, not in the engine snapshot. | §3.2 |
| How a replay row's status maps to the tracker, apart from question 2, and the refusal of recorded time without a schedule. | §4 |
| The names: the crate `oce-cadence`, and `Cadence`, `Tolerance`, `Slot`, `FrameContinuity`, `Schedule`, `MaxGap`, `Break`, `Reason` and `Verdict`. | §3 |
| The crate stays in the leverage lane. Its bit golden joins the determinism subset, and a leverage pull request that touches it gets a bare-metal check. | §2, step 4 |
| Host-contract text lands with the step that makes it true. | §7.2 |
| Whether `oce-replay` re-exports `seconds_from_nanos`. | §4 |

**Open.** Each is asked when its build step comes up.

1. **How does `oce-bind` treat a host-provided input?** (step 8)
   - (a) The narrowed `provided` table of §5, with its own decision, for `oco:SoftwareSignal` and
     its named subclasses.
   - (b) No format change: such inputs bind through a recipe with `points: []` and a site node, as
     `local_day` does.

   **Recommended: (a).** An input with no building point binds explicitly, the report says it
   rests on the host's declaration alone, and every role-bearing input keeps its path.
2. **What does a replay substitution do to the flag?** (step 6)
   - (a) Every `Substituted` row reports `MissedPoll`. Change-of-value and multi-rate traces
     then always read false.
   - (b) A per-input exclusion: an input declared held by design, because it arrives by change of
     value or at a slower rate, does not count, and every other substitution does.
   - (c) A per-input schedule: each input has its own cadence or maximum gap, and the flag is the
     conjunction.

   **Recommended: (b)**: an input that is not excluded counts, which fails
   safe. (c) can wait for a need.
3. **Does the trace record the continuity option?** (step 7)
   - (a) Yes: every trace's options gain a presence byte and, when the option is set, the input and
     the schedule's bits. Every trace's canonical bytes change, with the consequences listed for
     step 7.
   - (b) No live option: the column is computed after the run only, and nothing in a trace changes.

   **Recommended: (a)**: a trace says how its column was made.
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

- No helper exists; every API above is a proposal. The reference model is test code, and no engine
  or Library harness has run the rules.
- A search is evidence, not a proof. The bounds of §1.5 have the short argument given there; the
  rest of §1.3, §1.7 and §3.2 rests on the histories the generator can make. What it does not cover
  is listed in §7.1.
- The oracle's meaning was corrected while the search ran. Several red runs were judged faults of
  the simulated host or of the oracle, not of the rules. The late ones concerned when a new run
  starts, now as §1.4 states it. A reviewer should check that meaning, since a wrong one would hide
  a fault.
- Rare faults need fresh seeds. A model that was clean on 450 million histories of seed 2 failed on
  the first run of seed 3, which found that duty 1 must reach across a re-seed. Step 5 runs the
  long search on seeds not used here.
- The duties of §1.4 and §1.7 are the ones the simulated host needed. A real host can fail in ways
  the simulated one does not have.
- §1.6 used the committed witness files' frame times, read from a read-only checkout, but neither
  the Library's harness nor its rules' outputs. The guard comparison there rests on the second
  review's reading of the witness texts and on an earlier throwaway model of §1.2 alone.
- The precision bound of §3.1 is a standard rounding argument that the author checked on 140,000
  random cases against exact rationals. Step 3's oracle is what proves it.
- Three things are still to come: the bound on the search's walk (§3.1), the "same bits" on aarch64
  and the bare-metal targets (step 4), and the re-anchor call with its count (#1167).
- The protocol facts in §1.7 come from the author's knowledge of those protocols. No standard's
  text was read for this note.
- The binder option of §5 was read against `oce-bind`'s current reader, the source rows of #1254
  (merged) and the Library's committed exchange. The Library's exchange document has not been
  changed, and the named classes of the owner's decision of 2026-12-19 are in no ontology release
  yet.
