# Frame cadence: nominal instants and frame continuity for a host

**Design note for [#1239](https://github.com/jscott3201/open-control-engine/issues/1239) and
[#1190](https://github.com/jscott3201/open-control-engine/issues/1190).** Both serve a host that
runs frames on a schedule. #1190 asks for the nominal instant `t0 + k·period` of a frame; #1239
asks for a Boolean that tells a rule whether an observation was lost since the previous frame.
This note changes no code, golden or published claim. Its build is the eight steps of §7.2. §8 lists
what the owner settled, what the lead decided, and the three questions still open.

**What a host must do, in one sentence: poll within a quarter period of the declared instant.**
§1.4 lists what else only the host can see.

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
  the table of §5 accepts the named subclasses of `oco:SoftwareSignal`, except
  `oco:DerivedSignal` and the classes below it.
- **`oce-bind` takes a `provided` table** (owner, 2026-12-23 and 2026-12-25, on
  [#1273](https://github.com/jscott3201/open-control-engine/issues/1273)): question 1 of §8,
  option (a). A number that belongs to one unit keeps the recipe path.

**What CDL says.** OBC §7.16 gives the model of computation: a variable keeps its value until it
is changed, and computation at an instant takes no time. A sequence therefore cannot tell a fresh
sample from a held one, and the language has no notion of a missed sample. Knowledge of a lost
observation has to arrive from outside the graph, as a value on an input. Section numbers are the
public OBC specification's; the project has not read the text of ANSI/ASHRAE Standard 231-2026,
and nothing here is a claim about it.

**What stands behind the rules.** Four reviews, whose records are on the pull request, and a
reference model with a brute-force oracle (§7.1). The model ran every rule of §1 and §3.2 over
1,350 million generated histories. For a host that keeps the duties of §1.4, no flag read true
after a loss. For a host that polls on time, the flag read false only after one, apart from some
frames in `reported` mode. §9 lists what is not verified.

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
| **Horizon** | It bounds the instants: the last one is the largest `s_k` at or before it. The last window is whole, so it can end after the horizon, and no later time is in the cadence. It is checked once, at construction (§3.1). |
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
never make a frame read false. The other side of this is that **one extra frame can stand in for one
dropped frame less than a period away**: the inputs were read that close to the instant, so the
note does not count it as a loss. It stands in for no second one; a maximum gap cannot tell (§1.7).

### 1.3 Unknowns read false

These are the owner's third decision. A row costs the consumer false readings, never a wrong true
one. What the tracker cannot see is in §1.4.

| Case | What the tracker does |
| --- | --- |
| A tracker's first frame lies outside `W_0` | It reads false. |
| A frame comes before the start, including a `t0` given in the wrong unit, or after the last window | `verdict` refuses it (`BeforeStart`, `PastHorizon`) and the total `flag` returns false. With no token, `accept` records nothing. If the host runs the frame anyway, the next verdict sees the engine's newer time and pends `Restore`. |
| Any other error: a non-finite time, a stale or used token | Refused: false. The host loop calls the total `flag`, so no error stops it (§3.4). |
| The clock steps backwards and a time shows it: a frame before the last accepted one, or a frame or a sighting before the last sighting | The tracker pends `ClockStep` and drops its last sighting. A frame before the last accepted one is also refused (`Regression`). This check comes before the range check, so a time before the start counts as well. The engine refuses every frame until the clock has caught up. |
| The frame is unplaced | It reads false, with the reason `Unplaced`. |
| A new tracker starts on an engine that holds a frame, or the engine is restored or re-seeded under its tracker | The engine's last frame time differs from the tracker's. The tracker pends `Restore` and adopts the engine's time. |
| The host ran a frame without a verdict, never called `accept`, called it after the engine refused a frame at a new time, or executed at a time that differs from the verdict's | The same check: `Restore`. **A host that never calls `accept` reads false for ever.** |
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
| **Re-anchor**: the host called the re-anchor of #1167; no block evaluated the interval | From #1167 on, the engine's re-anchor count (§3.3). |
| **Clock step backwards** | A time before one the tracker holds. A step that no such time shows is duty 1. |
| **Restart or restore** | The host makes a new tracker, and the engine's last frame time differs from that of a tracker that has seen no frame. Under a tracker that lives on: duty 3. |

**A tracker belongs to one process and one declaration.** After a restart, a re-seed or a new
declaration the host makes a new one, and nothing of the old one is kept:

- If the engine holds a frame, its first frame reads false. **The cost is one false frame per
  restart.**
- If the engine holds none, nothing was lost from it. The first frame reads true only in `W_0` of
  the declared cadence.

A saved tracker would be wrong. Frames run at 0 and 60 and the state is saved. The power is out for
three hours, and the machine has no battery-backed clock, so it boots at its saved time. The frame
at 120 passes every check, and no host can know. Causes the old process learned after the save are
gone as well.

**The host's duties.** Each is something the tracker cannot see. The third column is a short
sequence that reads true without the duty, on a 60 s cadence at the quarter unless it says
otherwise. The reference model shows each one (§7.1).

| | The host | Without it |
| --- | --- | --- |
| 1 | Reports `ClockStep` whenever its clock loses time while it runs: a step back, a stop, or a wrong reading ahead that is later corrected. It checks **the very reading that stamps the frame**, against a second clock (§3.5). Comparing it with the previous reading is not enough. | Frame at 60. The frame due at 120 is lost while the clock loses a minute. The next one reads 120: true. 120 is later than 60, so the host's own readings show nothing. It reads true as well if the host checked just before the loss, or kept a reading from just before it: the frame with the old reading uses up the cause. |
| 2 | Runs its timer **on the clock that stamps the frames** when its jitter is not below `T/2 − J` (§1.5). **At the half every host must.** A free-running timer changes phase with each clock step, with each restart, and by drift: at 100 ppm by half of 60 s in three and a half days. At any tolerance, a host that starts a **free-running** timer again declares the cadence again. A timer on the stamping clock keeps its phase over a restart, so its declaration stays. | At the half: frames at 0 and 60, a restart, frames at 151 (false) and 211 (true). The one due at 271 is dropped, and the next, at 329, reads true. The quarter hides none of these. |
| 3 | Reports `Restore` whenever it restores the engine under a tracker that keeps running, also when it puts back state words alone (§3.3). | Frames at 0 and 60, saved. The clock loses 120 s, and the frame due at 180 reads 60 again: false. The saved state comes back, whose last time is also 60. The next frame reads 120: true. |
| 4 | Reports `MissedPoll` or `LapsedSubscription` before **every** frame that runs on a held or stale value, not once. An input that arrives by change of value is held by design: it gets a `reported` tracker instead (§1.7). | The poll fails at 60 and at 120, reported at 60 only: 120 reads true. |
| 5 | Keeps the order of a frame (§3.2): nothing else touches the engine from the marks to the `accept`. | A restore or a re-seed between the marks and the execution **is never detected, at that frame or at any later one**: after the execution the engine holds the time the tracker expects. |
| 6 | After a re-anchor inside a frame, takes the marks and the verdict again before it submits the frame again. | The frame submitted again unchanged carries the first verdict's true across the interval nobody evaluated (§6). |
| 7 | Calls `accept` only for a frame the engine accepted. | At a new time the marks show the mistake. At a time equal to the last one nothing does, and the pending causes are gone. |
| 8 | Stamps with a clock that runs through a suspend, or reports `ClockStep` on every wake-up. | Frames at 0 and 60. The machine sleeps for an hour, and so does its clock. The next frame reads 120: true. |

**"Monotonic" does not mean that a clock runs through a suspend.** Linux's `CLOCK_MONOTONIC` "does
not count time that the system is suspended"; `CLOCK_BOOTTIME` does
([clock_gettime(2)](https://man7.org/linux/man-pages/man2/clock_gettime.2.html)). Rust's
[`Instant`](https://doc.rust-lang.org/std/time/struct.Instant.html) leaves it open, and today reads
clocks that stop: `CLOCK_MONOTONIC` on Linux, `CLOCK_UPTIME_RAW` on macOS. A paused virtual machine
can do the same and give its guest no wake-up to see: QEMU's
[KVM clock](https://github.com/qemu/qemu/commit/00f4d64ee76e873be881a82d893a591487aa7950) counts
only while the machine runs. Step 5 added this to the
[host responsibilities](../host-responsibilities.md#which-clocks-keep-time).

**A forward step needs no report.** One that takes a frame out of its window shows as an unplaced
frame or an empty window. One that does not, so any step within the tolerance of a frame on its
instant, reads true: no observation was lost, but the engine's elapsed time is too long by the size
of the step.

The duties of `reported` mode are in §1.7.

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
are sharp: with a sixteenth of a period more, the search finds a hidden drop. So on the
quarter default, jitter below a quarter period is enough to be safe, whatever the phase. The
sentence at the top of this note asks for more, a poll within a quarter period of the declared
instant, because that is what keeps the flag true. A host on the half needs phase and jitter together below half a
period, so it needs a timer that runs on the stamping clock (duty 2).

Each verdict reports the frame's margin, so a host or a test can watch how close the declaration
runs to `J`. A margin that shrinks toward zero is phase drift. For a host that stamps nominal
instants, `e`, `j` and the margin to watch are those of the reading that `locate` classifies
(§3.1).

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
of `jitter_half_tick` true, where they say it reads a skip. Nobody has read the guard's code.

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
  input on every frame, **and submits no frame beside its scheduled ones**. A host that does
  declares a cadence. The gap is one and a half periods. `frames_with_gap` takes another gap, of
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
| The tracker's first sighting | Compared with `start`: later than `start + gap` pends `LapsedSubscription`. |
| A sighting at most `gap` after the last | It becomes the last sighting. |
| A sighting more than `gap` after the last | Pends `LapsedSubscription` and becomes the last sighting. |
| A sighting before the last | Pends `ClockStep` and becomes the last sighting. |
| A frame before the last sighting | Pends `ClockStep`; the last sighting is dropped. |
| A non-finite sighting | Refused, pends `LapsedSubscription`; the last sighting is dropped. |
| The host reports `ClockStep` or `LapsedSubscription` | The last sighting is dropped. |
| A `Restore`, reported or detected, before the first sighting | Counts as a drop: the engine has run, and nobody knows what the clock did since `start`. |
| The first sighting after a drop | Pends `LapsedSubscription`, because there is nothing to measure the silence from, and becomes the last sighting. |

So after a drop, and in a new process, the flag stays false until a sighting arrives. The first
frame after that sighting reads false as well, and the one after it can read true.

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

- In `frames` mode, for a host that submits only its scheduled frames, within jitter `j` of the
  period `T`, no drop is hidden while `j < (2T − gap) / 2`, and nothing reads false without a loss
  while `j <= (gap − T) / 2`. At the default gap both bounds are a quarter period, to match the
  default tolerance, with no phase to declare. A wider gap hides more: `gap = 110` on 60 s hides a
  drop at 5 s of jitter (frames at 0, 65 and 175). A gap of exactly one period reads false whenever
  the subtraction rounds up. **One extra frame can hide two drops**: at 0 and 60, with 120 and 180
  dropped, and then at 150 and 240, every frame reads true, and the tracker cannot tell.
- **In `reported` mode, true means only "no silence longer than `gap`".** It says nothing about an
  observation the host meant to make inside the gap, and nothing about dropped frames. A host that
  needs either supplies the conjunction with a cadence or a `frames` tracker.

**Detection delay:** a lapse is seen at the first frame more than `gap` after the last sighting. An
input that changes rarely and is not re-read reads false after `gap` even though nothing was lost;
a periodic re-read avoids that and shortens the delay, since each one is a sighting.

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
  cells, and a leverage pull request that touches the crate gets a bare-metal check, through the
  classifier's `cadence` output and without the determinism lane (§7.2).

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
  the same bits. Step 4 (#1270) checks it where CI can run it. The bit golden
  (`tests/instant_golden.rs`) compares the instants the crate stamps, and those exact integer
  arithmetic gives, with `tests/fixtures/instants.txt` byte for byte. It runs in the four native
  determinism cells, x86_64 and aarch64 each in debug and release codegen, on every
  determinism-lane pull request and nightly, and in the macOS arm64 platform cell; the leverage
  lane runs it with the crate's suite, on x86_64 in debug codegen, on every leverage or engine pull
  request. The bare-metal cell builds and lints the crate, with no `std` and no `alloc`, for
  `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` and `wasm32-unknown-unknown`, on every
  engine pull request and every pull request that touches the crate. Nothing executes the golden
  on those three targets, so for them the claim still rests on the argument above.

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
pub struct Cadence { /* t0, period, tolerance, horizon, last index */ }

impl Cadence {
    /// `t0 + k * period` with the quarter tolerance and the instants up to `horizon`.
    pub fn new(t0: f64, period: f64, horizon: f64) -> Result<Cadence, CadenceError>;
    pub fn with_tolerance(self, tolerance: Tolerance) -> Result<Cadence, CadenceError>;
    /// Instant `k`: one rounding of the product, one of the sum.
    pub fn instant(&self, k: u64) -> Result<f64, CadenceError>;
    /// Where a time falls.
    pub fn locate(&self, time: f64) -> Result<Slot, CadenceError>;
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

#[non_exhaustive]
pub enum CadenceError {
    Start, Period, Tolerance, Horizon, Resolution,  // at construction
    Gap,                                            // a maximum gap (§3.2)
    NotFinite, BeforeStart, PastHorizon,            // a time, or an index after the last instant
}
```

**Errors are found at construction.** `new` and `with_tolerance` refuse, each atomically, with the
first of these that does not hold. `M` is `MAX_FRAME_TIME_MAGNITUDE`:

| Error | Must hold |
| --- | --- |
| `Start` | `abs(t0) <= M` |
| `Period` | `period > 0 && period <= M` |
| `Tolerance` | For an explicit `J`: `0 <= J && J < period / 2` |
| `Horizon` | `t0 <= horizon && horizon <= M` |
| `Resolution` | `period` and, for closed windows, `period - 2 * J` are at least four units in the last place of the largest of `abs(lo_0)`, `abs(horizon)` and the magnitude of the last window's end, because the clock cannot tell nearer instants or windows apart. |

After construction, no time from the start of the first window to the end of the last can raise an
error.

**The horizon bounds instants, not readings.** The last instant is the largest `s_k` at or before
the horizon, and `instant` refuses every later index. `locate` accepts times up to the end of that
instant's window, also when the window ends after the horizon. Every later time is `PastHorizon`,
also when it lies before the horizon. At the half the shared end of the last window belongs to the
next one, which is not in the cadence, so it is `PastHorizon` too. Three things follow:

- Every index that `locate` gives works in `instant`, and no stamp is past the horizon.
- A late reading of the last instant is still on time.
- A `PastHorizon` reading is never before the last stamp. So a host whose readings move forward can
  run its frames on them from there on, and the engine's clock never steps back.

A horizon that bounded readings broke all three. With `t0 = 0`, `T = 60` and a horizon of 110, the
reading 110 was stamped 120, and the engine refused the raw readings from 110.5 to 119 that came
after it.

The end of the last window can lie in the next binade, so `Resolution` covers it. It can also lie
beyond `M`, by at most half a period, as `lo_0` can lie below `-M`. That needs no check: a reading
there is only compared, its sum is finite, and the stamp is within `M`.

Two things follow from `Resolution`:

- **Every index is exact as an `f64`.** The span is below 2^54 units and the period at least four,
  so no index passes 2^52. An earlier form of the table also asked for `(horizon - t0) / period <=
  2^53`. It could never fail alone, so the crate has no such check.
- **A period needs eight units, not four.** `new` checks the quarter's windows, half a period
  apart, before `with_tolerance` can widen them. With a horizon of 100 years that refuses a period
  below 4e-6 s when `t0` is zero, and below 8e-6 s when `t0` is in UNIX epoch seconds. The largest
  index a cadence can reach is then 2^51 - 1.

This is all that a far horizon costs. No stamp depends on it, so a host chooses it far beyond the
run. An error from `locate` then means that the declaration is wrong, a `t0` on another time base
for example, that the clock is, or that the horizon has passed after all. The host runs the frame
at its own reading and raises an alarm.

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
| Before the first window or after the last | Refused | Its reading: run it, and raise an alarm. | False: refused. |
| Past one or more empty windows, on time for the instant its tick serves | `OnTime` of the window it lies in | That window's instant. | False: missed. |
| Late for the instant its tick serves, inside a later instant's window | `OnTime` of that later window, whose `index` is not the tick's | Its reading: stamped with the later instant, it would take that instant's frame (§3.4). | False: missed. |
| On a shared end at the half | The later window | That instant. | By the rule. |

**The search.** `locate` and the tracker estimate the window from `(t - lo_0) / T` with one
float-to-integer conversion. They then walk over computed window ends until those bracket the
time, so a verdict never depends on the estimate's rounding. Its cost does not grow with the
length of a gap.

**The walk is at most one step, up or down.** A wider tolerance can double the unit, so a period is
at least four units of the largest time, and the quotient is below 2^51. In periods, the estimate
is then within 1/8 (the rounded `lo_0`) + 1/4 (the difference) + 1/8 (the division) = 1/2 of the
exact quotient, and a computed `lo_k` within 1/4 (the product) + 1/8 + 1/8 (two sums) = 1/2 of the
exact one. Together that is at most one period, so the whole parts differ by at most one. A test
measures the walk where rounding is at its worst: both directions occur, and never two steps. The
estimate starts from `lo_0` because the same argument from `t0` allows two. Both the estimate and
the walk stop at the last window, so a time after it costs no more, however late.

`new` finds the last instant with the same search, for the horizon, once `Resolution` holds up to
there. The window that begins last at or before the horizon is the last one, or the one after it
when the horizon lies in the first half of a window.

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

/// Why a verdict reads as it does, in this order of precedence after `Continuous`. Under a
/// maximum gap, `Missed` is a silence above the gap, a late first frame, or no sighting.
pub enum Reason { Continuous, Pending, Missed, Unplaced }

pub struct Verdict {
    pub continuous: bool,
    pub reason: Reason,
    /// Windows wholly between the previous accepted frame and this one; for a first frame,
    /// those wholly before it. Zero under a maximum gap.
    pub missed: u64,
    /// The margin (§1.1, and §1.7 under a maximum gap).
    pub margin: f64,
    /// Every cause this verdict consumed, whether reported or detected.
    pub breaks: Breaks,
    pub token: Token,
}

pub enum ContinuityError {
    NotFinite,                                         // the time of a verdict or a sighting
    EngineTime, BeforeStart, PastHorizon, Regression,  // `verdict` only
    StaleToken,                                        // `accept`
    NotReported,                                       // `sighted`, on any other schedule
}

impl FrameContinuity {
    /// For an engine this process has just loaded, restored or seeded, or a new declaration.
    /// Nothing of a tracker can be saved (§1.4).
    pub fn new(schedule: Schedule) -> FrameContinuity;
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

**The maximum-gap constructors refuse at construction**, and each condition must succeed, so that a
NaN is refused too:

| Error | Must hold | Otherwise |
| --- | --- | --- |
| `Start` | `abs(start) <= M` | A start that no frame can reach. |
| `Period` (`frames`) | `period > 0 && period <= M` | |
| `Gap` (`frames_with_gap`) | `period <= gap && gap < 2 * period` | Below a period every frame reads false; from two periods on, no single drop shows. |
| `Gap` (`reported`) | `gap > 0 && gap <= M` | An infinite gap never lapses. |

A maximum gap has no horizon of its own: a frame time above `M` is `PastHorizon`. It has no
`Resolution` check either, because its future times are not known. **Too coarse a clock therefore
fails open**: at a start of 2^62 s, four dropped frames of a 60 s period read true. The steps of at
least four units that the host responsibilities ask for exclude it, and are the host's to keep.

**What a verdict checks, in order.** Each check costs constant time.

| | Check | When it fails |
| --- | --- | --- |
| 1 | The time is finite. | Refused (`NotFinite`), and nothing moves. |
| 2 | The engine's last frame time is finite, or there is none. | Refused (`EngineTime`); pends `Restore`. |
| 3 | The engine's last frame time has the same bits as the tracker's. | Pends `Restore` and adopts the engine's. |
| 4 | From #1167 on: the engine's re-anchor count is the tracker's. | Pends `Reanchor` and adopts the engine's. |
| 5 | In `reported` mode, the last sighting is at or before the time. | Pends `ClockStep` and drops the last sighting. |
| 6 | The last accepted frame is at or before the time. | Refused (`Regression`); pends `ClockStep`. |
| 7 | The time lies between the start and the end of the last window (§3.1), or under a maximum gap between the start and `M`. | Refused (`BeforeStart`, `PastHorizon`). |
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

### 3.3 The engine marks

**The marks must come from the engine** the frame executes on, read just before the verdict. A host
must not form them from its own bookkeeping: the check exists to catch that bookkeeping going wrong.

- **The last frame time on the facade: `Engine::last_frame_time(&self) -> Option<f64>`** (step 2).
  It is the model time of the last frame the engine accepted: `None` before the first frame and
  after a re-seed. A re-anchor accepts no frame, so it leaves this time as it was; #1167 keeps it
  so, whatever time the engine steps from. This is the facade's existing run state (`prev_t`). Both
  the in-process state image and the durable snapshot codec already carry it bit for bit, so the
  read moves no bytes.
- **The last frame time on the blob entry: `Executable::time()`**, which `oce_graph::blob` already
  exposes. Step 5 documents it, in the crate's README and the host contract, as a firmware host's
  mark; `oce-graph` does not change. `Executable::restore_state_words` leaves that time unchanged,
  so a firmware host that restores state words reports `Restore` itself. Before the first accepted
  frame it refuses all words but the initial ones, so an engine with no last frame time holds
  nothing here either.
- **The re-anchor count**, the owner's second read, lands with the re-anchor call, on both entries
  (#1167). Until that call exists there is nothing to count. Today a snapshot carries the driver's
  skipped total, which is always zero, and no count (#1266). #1167 adds the count beside it, under
  rules 9 and 10. A count is preferred to the skipped total because it is exact: a float sum can
  absorb a short re-anchor into a long total, and the tracker only needs to know that something
  changed.

These are reads. The engine still injects nothing into a rule.

### 3.4 A host loop

The host's own I/O and timer are elided. A frame that is not on time still runs, with the flag
false, so a misconfigured start time never stops control.

```rust,ignore
let cadence = Cadence::new(0.0, 60.0, 3.2e9)?;            // 60 s polls, about a century
let mut continuity = FrameContinuity::new(Schedule::Cadence(cadence));  // in every new process
loop {
    let due = wait_for_tick();                            // on the clock read below (duty 2)
    let (now, lost_time) = clock.read();                  // one checked reading (§3.5)
    if lost_time { continuity.report(Break::ClockStep); } // duties 1 and 8
    let reading = seconds_from_nanos(now - origin_nanos);
    // On time for the instant this tick serves: stamp it. Otherwise run at the reading.
    let time = match cadence.locate(reading) {
        Ok(Slot::OnTime { index, instant, .. }) if index == due => instant,
        Ok(_) => reading,                                 // late or early: the flag reads false
        Err(error) => { alarm(error); reading }           // the declaration or the clock is wrong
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

**`locate` gives the nearest window, not the instant a late frame was due for.** A frame due at 120
that runs at 170 is `OnTime` for 180. Stamped 180, it would leave the real instant 180 without a
frame, because the guard on `last_frame_time` skips it. So the loop compares `index` with the
instant its tick serves, and runs the frame at its reading when they differ.

**One late frame gives one false verdict.** Frames at 0, 60, 140 and 180 read true, true, false,
true, and so do 0, 60, 170 and 180: the late frame was accepted, so the next one has lost nothing
more.

The loop asks the engine, not a variable of its own, whether an instant has already run: after a
restart a variable is empty, and the same instant would run twice.

### 3.5 How a host finds that its clock lost time

A host that stamps with a clock nobody sets, and that runs through a suspend, has nothing to
check: `lost_time` is always false. **This is the simplest host, and the one to build.** On Linux
that clock is `CLOCK_BOOTTIME`.

A host that stamps with a clock that can be set needs such a clock beside it, and does this for
every frame:

1. Read both clocks as one pair, the stamping clock first. The difference is the stamping clock
   less the second one.
2. Keep the largest difference seen since the last report.
3. If this pair's difference is below the largest by more than an allowance, the clock lost time:
   report `ClockStep`, and start again from this pair's difference.
4. Stamp the frame from **this pair's** reading, not from another one.

**The allowance** lies above the noise of a pair, or a good clock is reported for ever. At the
quarter it stays below `T/2 − 2j`: 20 s for a 60 s cadence with 5 s of jitter. At the half it counts
as part of the error `e` of §1.5.

Other ways to look fail. A throwaway simulation of the quarter counted the frames that read true
over a silence longer than `T + 2J`. Its clocks step back or forth up to four times in seven
periods, at any point of a turn, and some steps are undone soon after. Up to half of the frames are
dropped.

| The host reports a loss when | Wrongly true |
| --- | --- |
| Never | 97,564 of 16.5 million |
| The reading is earlier than the previous one | 72,314 of 16.6 million |
| The pair's difference fell from the one **last reported** | 112,039 of 127 million |
| A second pair, read after the reading, fell from the largest | 1,463 of 16.5 million |
| **The reading's own pair fell from the largest (the rule above)** | 0 of 255 million |

The third misses a clock that gains and later loses the same amount. The fourth misses a loss that
is corrected between the reading and the look. With no fault of the clock, none of the five read a
frame false. The simulation covers a cadence at the quarter, stamped by reading and by nominal
instant; it does not cover the half or a maximum gap. Step 5 takes the rule and these cases into
the reference model and the crate's tests, and settles whether the crate ships the check as a
helper.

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

**Built** by [#1300](https://github.com/jscott3201/open-control-engine/issues/1300). The rules are
in the Library's [exchange](https://github.com/jscott3201/open-control-library/blob/54af169592b7832ad8a3e0c49d8aee63e15fc2eb/docs/design/binding-exchange.md#inputs-that-the-host-provides),
which this section follows, and the [`oce-bind` README](../../crates/leverage/oce-bind/README.md#an-input-with-no-building-point)
is the guide for a host.

**The gap it closes.** A Library input whose value the host computes carries a derivation claim,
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

**The table is narrow.** A `provided` row is for an input of a class that passes (below) that meets
all three conditions:

- its derivation claim is a computation with no input classes;
- no record of it names a role, confirmed or not;
- no pair, role or distinct constraint names it.

`local_day` fails the second condition and keeps the recipe path, and so does every input with a
role. So does a number that belongs to one unit, such as a design airflow, because the recipe's
scope says which unit. Rows are fixed-position like the other tables.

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

A provided row does not report `determinate`: that would hide that it rests on the host's
declaration alone. It has a decision of its own, `provided`, which plan eligibility counts as
resolved. The binder decides in this order. It reports every reason of a step and stops at the first
step that gives one.

| Step | Condition | Reason | Decision |
| --- | --- | --- | --- |
| 1 | A claim gap: class absent, conflicting or provisional, or a required field missing. `derivation` is required, whether or not the use lists it. | As for any input | `insufficient` |
| 2 | A Real without a cited quantity or scale, or contradictory requirements | As for any input | `insufficient` |
| 3 | The confirmed class does not pass | `wrong-class` | `incompatible` |
| 4 | The derivation is a function, has input classes, or has another text than the row | `wrong-derivation` | `incompatible` |
| 4 | Any record of the input names a role, even a tentative one | `has-role` | `incompatible` |
| 5 | Otherwise | `host-declared` | `provided`, selected `{"provided": "pc"}` |

An equipment claim is cited in the report and not tested: continuity inputs carry one, and it is
about a point or its owner.

**Which classes pass.** The owner decided on 2026-12-19 that a value a host computes gets a named
`oco:` class. `oco:SoftwareSignal` passes, and so does a class from which a chain of pairs in the
reviewed index leads to it, unless the class is `oco:DerivedSignal` or stands below it. A derived
signal applies a function to input values, so it keeps the recipe path. The reader pins the digest of
the index. The index holds no pair below `oco:SoftwareSignal` today, because the pinned ontology
release has no named subclass outside `oco:DerivedSignal`, so only `oco:SoftwareSignal` itself
passes. A class that is not in the index reads `wrong-class`, which fails safe. With a class of its
own, such an input needs no role to say what it is, so it meets the second condition above.

The reader refuses these at read time, as `invalid-request`:

- an empty operation text or an uncited row (`malformed`);
- a constraint that names a provided input (`malformed`);
- two `provided` rows for one input, or an input that also has a proposal, method or recipe
  (`duplicate`);
- an operation whose tag is not `computation` (`unknown`);
- a `provided` row whose input has no `use` (`dangling`).

`Plan::inputs()` yields `{"provided": "pc"}` for the slot, which tells the host to wire its
tracker there. The binder still computes nothing and proves nothing about how the host computes
the value.

**What it changed.** `oce/bind/v1` changed in place (rule 9), after the Library's exchange. Every
request has the table, possibly empty, and one without it is `malformed`. `oce bind` output has one
more decision value.

## 6. The hold note

[Block-wise hold](block-wise-hold.md) §7 states the re-anchor's effect on elapsed time. The
paragraph below is added after "The step is simulated time" in the pull request of #1167 that adds
the re-anchor call and its count, because that is the change that makes it true. It states engine
facts only. How a rule should react is the rule's design and stays in the Library. It does not
present the gap rule as settled, since question 4 of §8 is open.

> **A re-anchor breaks frame continuity.** The engine's re-anchor count changes with each re-anchor.
> The frame-continuity helper compares it from frame to frame, so a host's [frame-continuity
> input](../host-responsibilities.md#frame-continuity-is-host-computed) reads false at the first frame after a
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
  that it says which observations are missing from the engine's state, where one extra frame stands
  in for one observation, and how long each silence was.
- **A simulated host** that keeps the duties of §1.4 and §1.7. Each can be neglected on its own.
  What the clock did while the process was down it never learns.
- **A seeded generator**, and a shrinker that reduces a wrong reading to a few lines.

Sixteen ticks make a period. The histories mix jitter and phase error up to the bounds of §1.5,
drops, held values, refused, retried and repeated frames, NaN, infinite and wildly wrong clock
readings, clock steps both ways and inside the host's loop, suspends in which the clock and the
timer run on or stop, drifting and restarted timers, lost, repeated and stale accepts, extra
frames, restores of snapshots and of state words, re-seeds, crashes after which the clock ran on,
stood still or came back at its saved time, re-anchors, notifications, lost messages, keep-alives
and dead subscriptions. Frames are stamped with readings or with nominal instants, at four tick
lengths and three origins up to 1.7e9 s.

The property: a flag never reads true when the oracle says that something was lost. Seeds 7, 8 and 9
had not been used before. Each ran once, after the last change to the model, with 15 million
histories for each of thirty combinations: the six declarations below, with jitter alone and with
drops for both kinds of host, and with everything for hosts in bounds.

| Declaration | Frames judged | Wrongly true | Needlessly false: in bounds | Needlessly false: on time |
| --- | --- | --- | --- | --- |
| Cadence, quarter (default) | 1,923 million | 0 | 55.8 % | 0 |
| Cadence, half | 1,960 million | 0 | 7.5 % | 0 |
| Cadence, `J` from 0 to `7T/16` | 1,916 million | 0 | 59.7 % | 0 |
| `frames`, default gap | 1,932 million | 0 | 12.8 % | 0 |
| `frames`, gap from `T` to below `2T` | 1,916 million | 0 | 12.0 % | 0 |
| `reported`, gap from `0.6T` to `3.75T` | 1,938 million | 0 | 14.2 % | 0 |

"In bounds" hosts have any phase and jitter that §1.5 allows, so most false readings there are
unplaced frames. "On time" hosts have the right phase, jitter within the tolerance and a re-read
at every frame. Both columns are for jitter alone. With drops as well, an "on time" flag is false
exactly after a loss, except in `reported` mode. There another 1.3 % of frames read false: a
nominal stamp moves a time by up to `J`, a keep-alive without numbering does not count even when the
copy was current, and a silence of exactly the gap can be lost to rounding.

**What else the tests show.**

- Every rule carries its weight: a test fails when it is taken away. For all but two, the search or
  a named sequence then reads true wrongly. The two, check 2 of §3.2 and the in-order condition of
  §1.2, are second lines: another check still catches the frame, as in 60 million histories without
  each, and a direct test shows what changes.
- Every duty of §1.4 and §1.7 carries its weight in the same way, and the sequences of §1.4 are
  named tests. A tracker saved with its engine reads true wrongly in all six declarations.
- The bounds of §1.5 and §1.7 are sharp: one tick beyond them, the search finds a hidden drop.
- The exact sequences of the four reviews are named tests.

**The model had an earlier horizon** when the figures above were taken: it bounded times, not
instants (§3.1). Its histories last at most 14 periods and its horizon is a million periods out, so
no figure depends on it. Step 5 gave the model the horizon of §3.1 when it adopted it
(`crates/leverage/oce-cadence/tests/continuity`), and runs the crate's tracker beside the reference
one there.

**A replaced engine and the seed of its tracker** came into the model with step 5 (#1271). In the
running process the host puts a new engine in the place of the old one, with a new tracker, and
may declare a schedule whose time counts from the new engine's first tick. It gives a tracker with
reported sightings the time of the input's last sample, moved to the new engine's time, where it
usually lies before the start. For this the oracle's meaning of a silence was made exact in one
place: the silence that still lasts at a frame began when the host's copy was last really current,
also when that was before the engine's state began. Before, every silence counted from the state's
beginning at the earliest, so no seed could be wrong. The search then needed one more duty: the
only source of a seed is the last sighting the old tracker still holds, `last_sighting()`, read
after the host has reported every loss of time it knows of. When the tracker has dropped its
sighting the host gives nothing. A sample time the host keeps for itself is not a seed, because
the tracker finds steps that the host never reported. Named tests hold the sequences that read
true without the duty.

**The model does not cover** the precision of §3.1 beyond those tick lengths and origins, a new
declaration with another period or tolerance (the fourth review's own host did), a clock that is
set while the machine is suspended, a real engine, two threads, the latency of a message, replay
(§4) or the binder (§5). Its histories last at most 14 periods, so the horizon of §3.1, the whole
last window and the precision of a long run are held by named tests only, not by the search.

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
- **Construction.** Every `CadenceError` at its boundary, including the largest index a cadence can
  reach (2^51 - 1) accepted and the next refused at the horizon, the four-unit period and
  window-gap checks at 1.7e9 s and at 2^52 s, and an instant at and past
  `MAX_FRAME_TIME_MAGNITUDE`. After construction, no time up to the end of the last window errors.
- **The horizon.** On an instant, before one, and in either half of a window; the end of the last
  window to the last place, in the next binade too; one instant only. Every index located has an
  instant. Frame times made from readings that move forward never step back, on an engine too.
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
  `oco:SoftwareSignal` accepted over an index made for the test, and a role-bearing input refused. A
  positive plan's `inputs()` yields `{"provided": …}`, and `local_day` binds as before.

### 7.2 Build steps, in order

Each step is one pull request, small enough to verify alone, and a sub-issue of the issue it
serves. Each owes, first-hand on its final head, fmt, clippy and rustdoc for the crates it changes,
those crates' nextest suites and doctests, and its gate row. Host-contract text lands with the step
that makes it true.

| Step | Serves | What lands | Owes beyond the crate's own suites | Gate row |
| --- | --- | --- | --- | --- |
| 1 | #1239 | This note. Its entry stays under `unpublished` in `docs/site.json` while questions are open, as for the other notes. Nothing else. | None: docs only. | `docs` |
| 2 | #1239 | `Engine::last_frame_time`, the one mark that does not exist yet (§3.3), with its tests and a fragment (Added). | `oce-api`'s suite and doctests; the engine row's workspace build covers its dependents, since the change only adds a read. Goldens byte-identical: no bytes move. | The engine row |
| 3 | #1190 | `crates/leverage/oce-cadence` with `Cadence`, `Tolerance`, `Slot`, `CadenceError` and `seconds_from_nanos`. Its README. The freeze exception in the three places §2 names. The "never embedded" amendments. The host-responsibilities text for nominal instants, under "Time is host-supplied". A fragment (Added). No "same bits" sentence yet. Closes #1190. | None. | The engine row: a new crate moves `Cargo.lock` |
| 4 | #1190 | The crate's bit golden in the determinism subset, and a bare-metal check for a leverage pull request that touches the crate (§2). The files change in this order (AGENTS.md rule 4): `.github/workflows/pr-gate.yml` (every cell that runs the subset, and the bare-metal job's condition), `.github/workflows/release-gate.yml` (its subset and bare-metal cell), `scripts/ci/classify-changes.sh` (an output for the crate's paths, with no lane change), `scripts/ci/check-no-std.sh` (per-crate flags, since the crate has no `alloc` feature), then `.agents/gate.sh` (its subset line). Then the "same bits" sentence of §2, and a fragment. | `release-gate.yml` dispatched on the branch and green before merging. | `full`, since `.agents/gate.sh` changes |
| 5 | #1239 | `FrameContinuity`, `Schedule`, `MaxGap`, `EngineMarks`, `Break`, `Breaks`, `Reason`, `Verdict`, the token, `ContinuityError` and `flag`. The host contract for continuity in the host responsibilities: the rule, the unknowns, the causes, tolerance and the guarantee, maximum gap and what a sighting is, the host's duties, which clocks run through a suspend, the order of a frame, the marks on both entries, and the one silent failure. The reference model as the crate's test oracle (§7.1). A fragment (Added). Needs steps 2 and 3. | The committed-witness fixtures with their Library commit. The long search of the model, in release code, on the crate's tracker. | `leverage` |
| 6 | #1239 | `oce-replay`'s after-run projection: `continuity_column`, the marks from the trace, the refusal under recorded time without a schedule, and the grid default. A fragment (Added). Needs question 2. | Dependent suites: `oce-verify`, `oce-cli`. Trace goldens byte-identical. | The engine row: the new dependency edge moves `Cargo.lock` |
| 7 | #1239 | The live input `ReplayOptions::continuity`, with the trace encoding as question 3 decides. Fragments, with migration steps if bytes move. Needs question 3. | Dependent suites: `oce-verify`, `oce-cli`. Under 3(a): the four trace fixtures re-blessed in place (rule 9); the workspace version bumped if this is the first format change after a release tag (rule 10); a `**CLI:**` marker, since `oce replay` canonical output changes. | `leverage` |
| 8 | #1239 | Built by #1300. `oce-bind`'s `provided` table and decision (§5), and the request schema and its fixtures (#1265). The reviewed index gains software-signal pairs when an ontology release has them. A format fragment with migration steps and a `**CLI:**` marker. | Hard prerequisite: the Library's exchange change, merged. The dependent suite `oce-cli` (`tests/bind.rs`). `oce/bind/v1` in place (rule 9); the version bump and a test that a request of the previous layout is refused with a typed error (rule 10), if this is the first format change after a tag. | `leverage` |

Outside these steps, the pull request of #1167 that adds the re-anchor call does three more things:

- it adds the re-anchor count on both entries, carries it in the snapshot beside the skipped total,
  and leaves `last_frame_time` as it was (§3.3);
- it gives the tracker and `EngineMarks` the count, with the `Reanchor` check;
- it adds the hold note's paragraph, and says where it documents the call that a frame submitted
  again takes its flag again (§6).

The refusal test of rule 10 applies to the binding request only (step 8), since nothing decodes a
trace's canonical bytes (step 7).

Steps 3 and 4 can share a pull request if review is light. Steps 6 and 7 wait for their questions.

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
| One extra frame less than a period from one dropped frame can stand in for it, and that is not a loss. In `frames` mode the host submits no extra frames, because there one can hide two drops. | §1.2, §1.7 |
| What a sighting is, what time it carries, and that a keep-alive counts only on a numbered transport and for a value the host holds. | §1.7 |
| A frame before the last sighting is a clock step. Every clock step and lapse drops the last sighting, and so does a restore before the first; the next one pends a lapse. | §1.7 |
| The default gap of one and a half periods, the explicit wider one, and the refusal of two periods or more. | §1.7 |
| The clock is checked before the range. | §3.2 |
| An engine that holds no frame has lost nothing, so its first frame may read true. **This rests on [#1135](https://github.com/jscott3201/open-control-engine/issues/1135)**: a parameter edit that carried block state across and cleared the last frame time would hide what was lost. Wherever it keeps state it must keep the time. | §1.4 |
| What the tracker cannot see is a host duty, not a new mode or a new input. Among them: the host checks each frame's own reading for a loss of time, its clock runs through a suspend or it reports each wake-up, at the half its timer runs on the stamping clock, and a host with a free-running timer declares the cadence again when it starts that timer again. | §1.4, §3.5 |
| A maximum gap has no resolution check: steps of at least four units are the host's to keep. | §3.2 |
| An input on a slower schedule uses maximum gap with reported sightings; one tracker per engine, per schedule and per subscription. | §1.4, §1.7 |
| `last_frame_time` does not move with a re-anchor. The re-anchor mark is a count, not the skipped total the owner also allowed. It lands with #1167 on both entries. The facade gains only the last frame time now, and the blob entry's existing `time()` is the firmware host's mark. | §3.3 |
| The fresh and consumed sets with single-use tokens. | §3.2 |
| A tracker has no saved state: no `resume`, no state type, no schedule bits. After a restart the host cannot know what its clock did while it was down, so a resumed tracker read true after a loss that nobody could report. A new one costs one false frame per restart. This replaces the opaque saved state of the earlier rounds. | §1.4 |
| How a replay row's status maps to the tracker, apart from question 2, and the refusal of recorded time without a schedule. | §4 |
| The names: the crate `oce-cadence`, and `Cadence`, `Tolerance`, `Slot`, `FrameContinuity`, `Schedule`, `MaxGap`, `Break`, `Reason`, `Verdict` and the error variants. | §3 |
| The crate stays in the leverage lane. Its bit golden joins the determinism subset, and a leverage pull request that touches it gets a bare-metal check. | §2, step 4 |
| Host-contract text lands with the step that makes it true. | §7.2 |
| Whether `oce-replay` re-exports `seconds_from_nanos`. | §4 |

**Open,** apart from question 1, which is settled and keeps its number. Each is asked when its build
step comes up.

1. **How does `oce-bind` treat a host-provided input?** (step 8) Settled by the owner on 2026-12-23
   and 2026-12-25 ([#1273](https://github.com/jscott3201/open-control-engine/issues/1273)): the
   narrow `provided` table of §5, with its own decision. The other option was no format change, with
   a recipe with `points: []` and a site node, as `local_day` has it.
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
     the schedule's declared values, for which the opaque types gain a read. Every trace's canonical bytes change, with the consequences listed for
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

- Built so far: `oce-cadence` with §3.1, `Engine::last_frame_time` of §3.3 (#1269), and the tracker
  of §3.2 with the clock check of §3.5 as `ClockCheck` (#1271), and the binder's table of §5
  (#1300). The replay part is a proposal. No Library harness has run the rules.
- A search is evidence, not a proof. The bounds of §1.5 have the short argument given there; the
  rest of §1.3, §1.7 and §3.2 rests on the histories the generator can make. What it does not cover
  is listed in §7.1.
- The oracle's meaning was corrected while the search ran, and most red runs were faults of the
  simulated host or the oracle, not of the rules. One fault of the simulated host hid a fault of the
  rules until the fourth review: it remembered over a restart what its clock had lost. A reviewer
  should check what the host and the oracle are allowed to know.
- The table of §3.5 comes from a separate throwaway simulation with one author and no second
  review, and it is not in the tree. Step 5 wrote a smaller one into the crate's tests
  (`tests/clock_check.rs`): it agrees on which ways to look fail and that the reading's own pair
  never does, and its counts are its own. The reference model still has the host report every loss
  at the right moment; it does not simulate a second clock.
- Rare faults need fresh seeds, so step 5 runs the long search on seeds not used here.
- The duties of §1.4 and §1.7 are the ones the simulated host needed. A real host can fail in ways
  the simulated one does not have.
- §1.6 used the committed witness files' frame times, read from a read-only checkout, but neither
  the Library's harness nor its rules' outputs. The guard comparison there rests on the second
  review's reading of the witness texts and on an earlier throwaway model of §1.2 alone.
- The precision bound of §3.1 rests on a standard argument and on cases: the random ones named
  there, and those the exact integer oracle of `oce-cadence` checks.
- One thing is still to come: the re-anchor call with its count (#1167). Step 4 (#1270) runs the
  bit golden on aarch64 as well as x86_64 and builds the crate for the three bare-metal targets,
  but does not run it on them (§2).
- The named classes of the owner's decision of 2026-12-19 are in no ontology release yet. So no
  reviewed index holds a chain that passes, and the tests of §5 use pairs made for them.
