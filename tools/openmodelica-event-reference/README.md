# OpenModelica event reference

OpenModelica runs of small pilot models over the pinned Buildings CDL classes, used as evidence
for how the engine handles events. Two folders:

- `events/`: the pilots behind the committed event tables under
  `crates/oce-conformance/tests/fixtures/open_modelica/` (event triggers, pulse events, `Stage`).
  `events/regenerate.sh` runs them in the pinned image and writes those tables with a provenance
  record each; its header says how, and the `oce-conformance` tests that read the tables name the
  pilots they rest on. It also holds the pins every run here uses: the OpenModelica image and the
  Buildings and Modelica Standard Library commits.
- `iteration/`: the pilots of the event-iteration design note
  ([`docs/design/event-iteration.md`](../../docs/design/event-iteration.md), section 13), added by
  issue #1193 (step E1 of the note's build plan). **No table from them is committed yet**, and no
  test reads them. Step E2 (issue #1194) takes their tables in the image pinned here and commits
  them with provenance.

## The pinned image

The pin is OpenModelica 1.27.1 since issue #1187; it was 1.25.1 before. Two changes between the two
move tables:

- **The fall of a sample** ([OpenModelica pull request
  15026](https://github.com/OpenModelica/OpenModelica/pull/15026), in 1.27.0). `sample()` is true in
  the first event iteration of its instant only, as the Modelica specification has it since 3.5, so
  a `when` behind `Not(SampleTrigger)` fires. 1.25.1 kept the sample true through the whole event
  iteration and let it fall without an event (section 2 of the note, "When a sample falls").
- **The order at one instant** ([OpenModelica pull request
  15610](https://github.com/OpenModelica/OpenModelica/pull/15610), in 1.27.0). A change of a held
  table that is due at a sample's instant is taken inside the sample's event, so the sample reads
  the new value. 1.25.1 took it in an event of its own, 1e-10 to 1e-8 s later. The specification
  leaves the order open (section 8.5: there is no guarantee that two different events occur at the
  same time instant). 1.27.1's order is now the engine's convention as well.

Six 1.25.1 tables are kept beside the new ones as `<stem>.omc-1.25.1.canonical.csv`, for the
entries of the known-divergence register that rest on them. No script writes them.

On 2026-12-25, 1.27.2 and 1.28.0 were released but had no Docker image. 1.28.0 schedules relations
on `time` as time events and computes sample instants without drift, so the advance to it will move
tables again.

## The event-iteration pilots

Each model is self-contained, begins with a comment that says what it shows and which sections of
the note cite it, and is run from 0 to 9.3 s. The note's own names, where it used another, are in
the last column.

| Model | Shows | Note | Named in the note |
| --- | --- | --- | --- |
| `SampleFallPilot` | The direct readers of a `SampleTrigger`, and nothing else: `Timer(t = 0)`, `TrueDelay(delayTime = 0)`, `Latch`, `Toggle`, and counters through `Not`, `FallingEdge` and `Change` | §2, §10, §13 row A | `MinDirectPilot` (without the `Toggle`) |
| `PreSampleFallPilot` | The same readers behind `Pre(SampleTrigger)`, and nothing else | §2, §10, §13 row C | `MinPrePilot` |
| `LatchSampleFallPilot` | `Latch(u = s, clr = Not(s))` with a counter on its output | §2, §14 | not run for the note |
| `EventIterationPilot` | Rows A to D and F to I in one model, beside unrelated events midway between the whole seconds | §2 to §5, §13 | the same |
| `SampledBehindPrePilot` | A sampled block reads its input in the iteration that fires it (`Sampler`, `ZeroOrderHold` and `TriggeredSampler` on `Toggle(s)` and on `Pre(Toggle(s))`), and readers behind `Pre(s)`; unrelated time events | §4, §10, §13 rows C and E | the same |
| `SampledBehindPreTimerPilot` | As above, with a `Timer(t = 0)` behind `Pre(s)` | §13 rows C and E | `SampledBehindPrePilot` with a `Timer` |
| `SampledBehindPreCrossingPilot` | As `SampledBehindPrePilot`, the unrelated events from a zero crossing instead | §13 rows C and E | the variant "with a continuous state" |
| `SampledBehindPreCrossingTimerPilot` | Both changes | §13 rows C and E | the same, with a `Timer` |
| `FirstInstantPilot` | The first instant alone: `Integers.Change`, `Pre` and `Change` whose inputs start off `pre_u_start`, each into a counter | §2, §5 (D3), §10, §13 row F | row F of the composite |
| `ResetPassPilot` | Which iteration a reset shows in: `IntegratorWithReset` reset by `Change(x)`, sampled by a `TriggeredSampler` on the same trigger | §3, D5, §10, §13 row G | row G of the composite |
| `PassVisibilityPilot` | A firing seen in its own iteration, and a counter that moves twice in one instant | §2, §10, §13 rows H and I | rows H and I of the composite |
| `PreNotLoopPilot` | `Pre -> Not -> Pre`, an event loop that cannot settle: OpenModelica stops at its limit of event iterations | §3, §10, §13 row J | the same |

Five of these were not run for the note in this form: `LatchSampleFallPilot` is new,
`SampleFallPilot` gained the `Toggle` the note's section 10 lists, and `FirstInstantPilot`,
`ResetPassPilot` and `PassVisibilityPilot` are rows of the composite on their own, without the
other rows' events. The other seven are the note's models, renamed, with an instance renamed where
its name was numbered or ambiguous; their wiring is unchanged.

## Running them

```sh
docker pull "$IMAGE"    # once, by digest, with network; IMAGE as events/regenerate.sh pins it
sh tools/openmodelica-event-reference/iteration/run_pilots.sh \
  <buildings checkout> <msl checkout> <output directory> [PILOT...]
```

The two library checkouts are fetched as the header of `events/regenerate.sh` says, at the commits
it pins; the script checks each by its git tree hash and refuses one with local changes. Each
pilot runs under cvode, dassl and euler, each run in its own container with no network, the libraries
and the pilots read-only, from 0 to 9.3 s at tolerance `1e-6` with a row every 0.1 s
(`iteration/simulate.mos`). The stop time is on no sample instant, no half second and no change
of any pilot's inputs.

`iteration/canonicalize.py` projects each result onto the frames 0 to 9 s: a frame's row is the
last within `1e-6` s of it, the values after any event iteration at the instant, as
`events/canonicalize.py` takes the pulse-event pilots. The 2 s samples fall on the even frames and
the odd frames are midway between them. The run's last row is never read, and the projection stops
if a run ends on or before the last frame. It stops too on a result it cannot trust: a first
column other than `time`, a column name twice, a missing column, a row of the wrong length, a time
that is not a finite number or goes backwards, a frame without a row, or a value read at a frame
that is not a finite number. A row more than `1e-6` s but at most `1e-3` s after a frame is not
read; the projection says so on standard error and goes on, so an event located late shows. For
each pilot the output directory receives, per solver, the log, the raw result and the projected
table, then a table that says for each column whether the three solvers agree (a column that
differs depends on the tool and is compared with nothing, the note's section 10), and a
provenance record binding the image, `omc`'s version, the library commits and the digest of every
source and file. No table is written for a pilot unless all three of its results project.
`PreNotLoopPilot` has no result: the projection checks that each of its three logs reports the
stop at initialization at the limit of 20 event iterations, in OpenModelica's words.

`iteration/test_projection_refusals.py` checks those refusals on small doctored results in a
temporary directory, with no OpenModelica run, using Python's standard library only:

```sh
python3 -I tools/openmodelica-event-reference/iteration/test_projection_refusals.py
```

No gate runs it yet; step E2 (issue #1194) decides where it runs.

To run the pilots in an image the repository does not pin, as the note's section 13 did with
OpenModelica 1.27.1 before that was the pin, name it by digest; it must be present already, since
no run pulls, and the records say it is not the pin:

```sh
sh tools/openmodelica-event-reference/iteration/run_pilots.sh \
  --image 'openmodelica/openmodelica@sha256:<digest>' <buildings> <msl> <output directory>
```

The image and the library commits are read from `events/regenerate.sh`, so the pin advance of
issue #1187 moves these runs with the committed event evidence.
