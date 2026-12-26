# Changelog

Notable changes to the Open Control Engine. The format follows
[Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/). Before 1.0 the public API can change.
Releases are git tags; nothing is on crates.io yet. `v0.1.0` was a git pin cut for one external
consumer before this file tracked releases, so its changes are included in [0.2.0](#020).

Through 0.10.0, releases group changes by area and cite GitHub PRs and issues as
`(GitHub #PR, issue #N)`. Earlier bare PR numbers refer to the previous host, Forgejo.
Starting with 0.11.0, releases use Keep a Changelog sections, cite issues as `(#N)` and
link to the commits that landed the changes.

## [Unreleased]

Changes for the next release live in [`changelog.d/`](changelog.d/).
`python3 scripts/changelog.py check` validates structure, length, absolute inline links and
issue citations for numbered fragments. It checks commit pins with full history and rejects
entries under this heading. The PR checklist and review
determine whether a behaviour, surface or published claim changed and needs a fragment.

## [0.14.0] - 2026-12-26

### Release highlights

Engine 0.14.0 holds each input over its frame. Eight block classes now keep a frame's input until
the next one and solve their equations exactly for it: `MovingAverage`, `IntegratorWithReset`,
`TimerAccumulating`, `Derivative`, `LimitSlewRate`, `Ramp`, `PID` and `PIDWithReset`
([jscott3201/open-control-engine#1165](https://github.com/jscott3201/open-control-engine/issues/1165)).
**Their results differ from 0.13.0, and the upgrade is a cold start:** no stored snapshot is
accepted, so every average, timer and control loop begins again from its initial state.

#### What a host gains

| | 0.13.0 | 0.14.0 |
| --- | --- | --- |
| PID behind a limit | unstable when frames are longer than `2*Ti*Ni` (0.9 s with default tuning) | settles at any frame period |
| Snapshot of a 213-block controller | 381 KB | 4 KB |
| State of a half-hour average at a frame a minute | 7,214 words | 136 words, if the host [declares its frame period](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/host-responsibilities.md#time-is-host-supplied) |
| Checkpoint of the same controller | 0.7 ms | 3 µs; another thread can encode it |
| `oce verify` | Reference only | also Checked: a frame that a host would refuse fails the test |
| `oce bind`, input that the host computes | needs a point | declared in the table `provided` |

One thing got slower: for that controller, a resume with parameter edits takes 1 ms, not 0.02 ms.

#### What you will see in the results

In 0.13.0 a frame's input counted for the time **before** that frame. Now it counts until the next
one. So the change shrinks with the frame period:

| Block | What changes | How much |
| --- | --- | --- |
| Average | A new reading shows one frame later. | The step times frame period over window. A step of 6 in a 5-minute window at 60 s frames: 1.2. |
| Integrator | The input of the first frame after a start or a reset, lost before, now counts. | One frame of input ahead. |
| Ramp, slew limit | The output starts to move one frame later. | At most about rate times frame period. |
| Derivative | A step still shows at its frame, then fades exactly, as `exp(-t/T)`. | Small while frames are short against `T`. |
| PID inside its limits | `P` and `D` still react at once. The integral now counts the first error after a start or a reset. | One frame of integral action ahead, `k * error * frame period / Ti`. With `k` 0.1, `Ti` 900 s, error 20 K and 60 s frames: 0.13 of the output range. |
| PID at a limit | It leaves the limit at another time. At frames longer than `2*Ti*Ni`, an output that jumped between 0 and 1 now stays still. | Up to the whole range. |
| Accumulating timer | The last interval of each true run counts too. | One frame period per run. |

In short tests at 1 s frames, two Guideline 36 loops, single-zone cooling (signal 0 to 1) and
supply-air temperature (-1 to 1), differ from 0.13.0 by less than 0.003. At a limit a loop differs
more, also at 1 s: a return-fan speed (0 to 1) by 0.17.

**Why the new values are right.** Until the next frame, the engine knows no other value of an input.
OpenModelica 1.27.1, run on the same held inputs, agrees at every frame compared: at a
solver tolerance of 1e-12 within 7.3e-11 for the first six classes and 5.2e-10 for the two PID
classes ([evidence](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/verification-evidence.md#inputs-held-between-frames-against-openmodelica)).
If an input does not change between frames, a result no longer depends on the frame period, unless
one of these blocks feeds another.

**Look at start-up.** An average of the deviation from an average reads high after a start: for a
constant 50, 60 s frames and 5-minute windows, 50 after one minute and 10 after five. 0.13.0 read
0.001 or less. Give such a rule a start-up wait.

#### What a host must do, in this order

1. **Move to [library 0.4.1](https://github.com/jscott3201/open-control-library/releases/tag/v0.4.1)
   in the same step.** `oce fetch` refuses the bundles of every earlier release. A host that loads
   rule files itself gets no refusal, so replace them all: HW-0011, VAV-0005 and VFD-0004 of library
   0.3.1 can report a false fault from 6 minutes after a start. First read the library's
   [host duties](https://github.com/jscott3201/open-control-library/blob/v0.4.1/docs/releases/v0.4.1-host-duties.md):
   some rules give no verdict until the site has entered its own values. Coming from library 0.3.1 or
   older, also read its [highlights and migration notes of 0.4.0](https://github.com/jscott3201/open-control-library/blob/v0.4.1/CHANGELOG.md#040---2026-12-25).
2. **Plan the cold start, and decide on a frame period.** Declaring one is optional: with it, moving
   averages need less memory. A first declaration later, or another number, is another cold start.
   If you declare one, give the shortest normal time between two frames ([the exact rule](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/host-responsibilities.md#time-is-host-supplied)).
3. **Go through what you stored:**

   | From 0.13.0 | In 0.14.0 | What to do |
   | --- | --- | --- |
   | State snapshots | refused, `EngineVersionMismatch` | Discard them and start fresh. |
   | Compiled programs (blobs) | refused, `EngineVersionMismatch` | Compile again from CXF. If you declare a period, add it to their storage key. |
   | Replay records | refused, `Build` | Record again. |
   | Library bundles | refused, `receipt-mismatch`, cause `no-checked-run` | Fetch from library 0.4.1. Stamp your own again. |
   | Verification receipts | every `receipt_id` changes | Run `oce verify` again. |
   | Bind requests | refused, `malformed` | Add `"provided": []` to `host` and bind again. |
   | Raw state words of `blob::Executable` or `blob::CheckedExecutable` | carry no version | Discard them: nothing checks which version wrote them. |
   | Your own CXF documents, content IDs | load and keep their IDs | Nothing. Library rule files: replace them (step 1). |

4. **Change your code** at the places named below and in step 4 of the
   [upgrade checklist](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/status-and-roadmap.md#move-from-0130-to-0140).
5. **Check the expected results** of every model with one of the eight classes, above all an
   accumulating timer that a one-frame pulse feeds. Five library rules move: AHU-0022, HW-0011,
   SYS-0006, VAV-0005 and VFD-0004.

#### Breaking changes of the interfaces

The [migration notes](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/CHANGELOG.md#0140---2026-12-26)
and the checklist say what to do. Some changes break code **without a compile error**. The most
important:

- `oce-api`: the state of another program is refused with `ProgramMismatch`, no longer with
  `IncompatibleExecution` or `InvalidBlockState`, and `EngineStateSnapshot::from_bytes` checks less.
  Your match or check still compiles, but misses these cases.
- `oce-blocks`: code that runs a block itself must now call `advance_state` before any block emits,
  except at the first frame and at a step of zero, and `commit_state` after every update. Otherwise
  the state of the eight blocks does not advance.
- `oce-graph`: in a `Block` of your own, `feedthrough_inputs` must agree with `feeds_through`.
  `topo_sort` needs the model's own graph.
- `oce-verify`: a scenario's `status` and the budgets of `run_vectors` count the Checked run. A set
  that passed can fail, and one near a limit can be refused.

#### Known limits

The engine accepts these wrong parameter values. 0.15.0 is planned to refuse them. Until then,
[check them](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/host-responsibilities.md#parameter-values-the-engine-does-not-check-yet)
before each load and each parameter change. No graph of library 0.4.1 ships such a value. Check what
your site enters.

| Block | Wrong value | What happens |
| --- | --- | --- |
| `LimitSlewRate` | `raisingSlewRate` zero or negative, or `fallingSlewRate` zero or positive | Wrong rising rate: the output practically stands still when it should rise, and without a `fallingSlewRate` also when it should fall. Wrong falling rate: minus the rising rate is used. ([jscott3201/open-control-engine#1338](https://github.com/jscott3201/open-control-engine/issues/1338)) |
| `VariablePulse` | `period` zero or negative, with `minTruFalHol` left out | At an input of 0 or below the output stays off, and at every input above 0 it is on almost all the time. A check at 0 % therefore looks healthy. ([jscott3201/open-control-engine#1343](https://github.com/jscott3201/open-control-engine/issues/1343)) |
| `Greater`, `GreaterThreshold`, `Less`, `LessThreshold` | `h` negative | It acts like 0: the output switches at every crossing, without a dead band. ([jscott3201/open-control-engine#1344](https://github.com/jscott3201/open-control-engine/issues/1344)) |

**A short `period` beside a given `minTruFalHol` is not refused, in 0.15.0 either.** The Modelica
source defines it: at every `period` below `2 * minTruFalHol`, `VariablePulse` pulses with a period
of `2.02 * minTruFalHol`. With a `minTruFalHol` of 0.04 s that is a period of about 0.08 s, which
wears out a valve or a relay. Read the warning `parameter-out-of-range` in `LoadReport::warnings`
after each load. A parameter change gives no message, so check `period >= 2 * minTruFalHol`
yourself. Only an authored file (`.oce` or its JSON form) is refused.

### Migration notes

- Code that runs an `oce-blocks` block itself calls `advance_state` once per frame before any block
  emits, except at the first frame and at a step of zero, and `commit_state` last, after every
  block's `update_state`. Without them the state of the eight classes that hold an input does not
  advance. A `Block` of your own that overrides `feedthrough_inputs` must agree with its
  `feeds_through`. `Engine` and `Executable` need no change (#1210, #1222). ([f00c9b1](https://github.com/jscott3201/open-control-engine/commit/f00c9b1f28a7eac62dd61871075adfe10cdac61c))

- An average of the deviation from an average, such as `MovingAverage` of `|u - mean(u)|`, reads high
  after a start, because the first average's output of 0 stands for one whole frame. For a constant
  50 with 60 s frames and 300 s windows it reads 50 at 60 s and 10 at 300 s; 0.13.0 read 0.001 or
  less. Give a rule or sequence with that pattern a start-up wait (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- A pulse one frame wide into `TimerAccumulating.u`, for example from `Change` or `Edge`, now adds
  one frame period to `y`; 0.13.0 counted none of it. `passed` can become true from pulses alone.
  Check every timer that a pulse feeds, and its threshold (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- Moving to 0.14.0: recompile blobs from source, start fresh state instead of restoring a 0.13.0
  snapshot, recapture replay records and rerun verification. Receipt IDs change with the engine
  version. Discard stored state words of `blob::Executable` or `blob::CheckedExecutable` too:
  nothing checks which version wrote them (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- Revalidate expected outputs of a model with `IntegratorWithReset`, `MovingAverage` or
  `TimerAccumulating`. An average shows an input one frame later. An integral now counts the input of
  the first frame and of a reset frame, so at a constant frame period it runs one frame of input
  ahead of 0.13.0. A timer counts the last interval of each true run. Handle `continuous-loop` for a
  loop through `MovingAverage` (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- Checked execution refuses every later frame after an input so large that its integral overflows.
  Submit a frame at the last accepted time with a corrected input. That works only if the held value
  comes from host inputs alone. Otherwise reset the integrator, or load again and restore a snapshot
  from before the large value was held, or start fresh (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- Delete match arms for `NumericExpression::FallingStep`, `FilterIncrement` and `RisingStep`, and
  rules on their receipt labels. No receipt of `Derivative`, `LimitSlewRate` or `Ramp` carries
  `filter-numerator`, `filter-step-ratio`, `filtered-value` or `weighted-filter-input` now: match the
  faulting input, output or state word instead. Do not index `NumericExpression::ALL` by ID: the IDs
  have gaps (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- Revalidate expected outputs of a model with `Derivative`, `LimitSlewRate` or `Ramp`. A step of `u`
  still shows in `Derivative.y` at its frame, but in the other two only from the next frame on. With
  constant inputs the outputs at a given time no longer depend on the frame period. Recompile blobs
  and start with fresh state (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- In reference execution, one NaN `u` into `LimitSlewRate` now needs a restored snapshot or a new run
  to clear; `Ramp` clears when `active` next rises. Keep checked execution, which refuses the frame
  and leaves the state unchanged, or replace a NaN before the frame (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- Delete match arms and receipt rules for `derivative-scale`, `filter-numerator`, `filter-step-ratio`,
  `filtered-value`, `weighted-filter-input`, `integral-increment`, `-sum`, `-slope` and `-gain`,
  `corrected-integral-error` and `anti-windup-numerator`, `-denominator` and `-correction`. A PID now
  names `proportional-term`, `derivative-term`, `proportional-plus-derivative` or `unlimited-output`,
  at emit, and no longer `derivative-difference` (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- Revalidate expected outputs of a model with `PID` or `PIDWithReset`. `P` and `D` still show a
  frame's own error; the integral shows it from the next frame on, also after a reset. A frame rate
  raised only to keep the integral stable (`2*Ti*Ni`) can go back to what the process needs.
  Recompile blobs and start with fresh state (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- After an error large enough to overflow a PID, checked execution can refuse every later frame, with
  `derivative-term` or `unlimited-output`. A frame at the last accepted time with a corrected error
  helps, unless the huge error came with the first frame, or a further frame was accepted after it. A
  reset of `PIDWithReset` clears the integral, not the derivative filter. The sure way out is a new
  load. See [the ways out](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/docs/host-responsibilities.md#when-a-held-input-overflows)
  (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- A tuned `PID` or `PIDWithReset` loop that stays inside its limits keeps its tuning. With even frames
  its integral is one frame's action ahead of the old one after the start and after each reset. The
  derivative decays as `exp(-dt*Nd/Td)` and no longer as `1/(1 + dt*Nd/Td)`, so with frames that are
  long against `Td/Nd` a kick is gone after one frame. A loop leaves a limit at a different time
  (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- `EngineStateSnapshot::from_bytes` proves less than it did: bytes with a wrong value count, a wrong
  type or an ordinal outside its class decode, and only `restore_state` refuses them. If you screen
  stored snapshots with `from_bytes` alone, also restore them, or first compare the snapshot's
  `program_identity()` with the `identity()` of the engine's `program_manifest` (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- Discard stored snapshots. Where you match `IncompatibleExecution` or `InvalidBlockState` to notice
  another program, match `ProgramMismatch`. To learn what differs, store `Engine::program_manifest`
  once after each load and edited resume, keyed by `identity()`, and `compare` it with the target's.
  Size storage from `Engine::state_snapshot_len`, and match `BufferTooSmall` if you call
  `write_snapshot` (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- Run `oce verify` again on every vector set and replace its receipt. If a scenario is refused in
  Checked execution, guard the divisor before the block at `checked.refusal`: a Switch after it does
  not help, and no vector can expect a refusal. Read
  `reference_status` where you read `status` for the comparison alone. Stamp registry bundles again:
  `oce fetch` refuses one stamped by 0.13.0 or earlier. In Rust, add `..` or `numeric` to matches on
  `RefusalCause::Engine` (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- Check large vector sets, and `VerifyLimits` of your own. `run_vectors` now runs the subject once
  per execution mode, so a set counts `(N + 1) * scenarios * (2 + mutants)` frames, and the
  subject's bytes count twice. A scenario whose trace needs more than half of `max_trace_bytes` is
  `replay-failed` with the cause `trace-too-large`. Split a set that passes the default limits: they
  cannot be raised (#1279). ([f00c9b1](https://github.com/jscott3201/open-control-engine/commit/f00c9b1f28a7eac62dd61871075adfe10cdac61c))

- Add `"provided": []` to `host` in each stored `oce/bind/v1` request, and bind again: a report
  belongs to the exact bytes of its request. The decisions stay the same. If you read reports,
  accept the decision `provided`, whose `selected` holds the key `provided`, not `point` or
  `derivation`. To declare an input as your own, see the
  [guide](https://github.com/jscott3201/open-control-engine/blob/v0.14.0/crates/leverage/oce-bind/README.md#a-signal-that-the-host-computes)
  (#1300). ([196575e](https://github.com/jscott3201/open-control-engine/commit/196575ed6622a0c49916f087b7e4b8ac2af6339f))

- Set `frame_period: None` where you build an `oce_graph::blob::BlobSource`, or the period you gave
  `RegistryEntry::build` for its blocks. A reader of the blob format of your own has to accept
  section 6 or refuse the blob: a program that has one runs with other state sizes. If you cache
  blobs by content id, add the period to the key: the id does not cover it (#1313). ([62f5e4a](https://github.com/jscott3201/open-control-engine/commit/62f5e4a741c493eab657514bbdf83de8cd996eae))

- If you declare a frame period, do it in the upgrade to this release: it starts your programs cold
  anyway, and a later first declaration, or another period, does so again. Give the shortest normal time between
  two frames. Add the period to the key of stored blobs, because the content id does not cover it.
  Keep the number with each run: the window warning does not print it (#1314). ([2a0438f](https://github.com/jscott3201/open-control-engine/commit/2a0438f87ab1fb63086cb8014cb1335b2f8d884c))

- A CXF document of an older library still loads: `load_cxf` checks no engine version. Every graph
  of open-control-library v0.3.1 and v0.4.0 loads, in Checked and in Reference execution, and none
  is refused with `continuous-loop`. From 0.13.0 or earlier, 0.14.0 refuses blobs and snapshots, by
  version, and registry bundles, because their receipt records no Checked run. Fetch bundles again
  from open-control-library v0.4.1 (#1331). ([e2f7818](https://github.com/jscott3201/open-control-engine/commit/e2f7818528d6df05f14c447813df7c260c5a0004))

- A rule that loads can give another result. Move to 0.14.0 and to open-control-library v0.4.1 in one
  step, and replace rule files of v0.3.1 with it: HW-0011, VAV-0005 and VFD-0004 can report a false
  fault from 6 minutes after a start (VAV-0005: 16), and the move is a start, because no older
  snapshot is accepted. SYS-0006 moves some results by one frame, and v0.4.1 expects the new ones.
  AHU-0022 can move more in the hour after a start, where it gives no verdict (#1331). ([e2f7818](https://github.com/jscott3201/open-control-engine/commit/e2f7818528d6df05f14c447813df7c260c5a0004))

### Added

- **Breaking (API):** `oce-blocks`: `Block` gains `advance_state` and `commit_state`, no-ops by
  default. Code that runs a block itself calls the first before emit, the second after update. A block
  that overrides neither is unchanged. `NumericPass` in `oce-graph` gains `Advance` and `Commit`
  (#1210). ([8291f15](https://github.com/jscott3201/open-control-engine/commit/8291f152f20dcb2575f5af1bca55a3336bf1a988))

- The six classes that hold their inputs between frames, the PID classes aside, are checked against
  OpenModelica 1.27.1 at every frame of a pilot each. The difference shrinks with the solver's
  tolerance, to below 1e-10 at 1e-12 (#1215). ([b33da85](https://github.com/jscott3201/open-control-engine/commit/b33da85bc222da8a49181863e5a5712ae190a7be))

- `PID` and `PIDWithReset` are checked at every frame against OpenModelica 1.27.1 and an exact
  reference, at frame periods from 0.25 s to 900 s. The engine equals the reference to rounding, and
  OpenModelica comes within 5.2e-10 at a solver tolerance of 1e-12 (#1216). ([e0f3815](https://github.com/jscott3201/open-control-engine/commit/e0f3815f95ee906f6f620a2b81ce1c26c4fec915))

- `Engine::program_manifest` exports what a program consists of under the identity its snapshots
  carry. `ProgramManifest::compare` names the first difference between two programs (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- `Engine::state_snapshot_len` gives a snapshot's length before a capture; it changes only with a
  load or an edited resume. `EngineCheckpoint::write_snapshot` writes the bytes into the host's
  buffer without allocating (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- `Engine::checkpoint_into` captures state into a checkpoint the host keeps, without allocating once
  it is large enough. `EngineCheckpoint::to_snapshot` encodes it later, on any thread (#1278). ([a92c537](https://github.com/jscott3201/open-control-engine/commit/a92c537056502a478d938be9175a3fad082677cd))

- The `oce-bind` guide shows how a host supplies a number that belongs to one unit, such as the
  design airflow of a terminal box, with two request fixtures: one with the recipe, and one
  without it, which gives `missing-derivation` (#1299). ([196575e](https://github.com/jscott3201/open-control-engine/commit/196575ed6622a0c49916f087b7e4b8ac2af6339f))

- `oce-blocks`: `RegistryEntry::build` is new: it builds a block for an optional declared
  `FramePeriod`. A `MovingAverage` built with one keeps only the history that such frames need, so
  its state is smaller (#1312). ([2119889](https://github.com/jscott3201/open-control-engine/commit/21198894659794aa416ea772440889d0aa90c705))

- `from_blob_declared` on `Executable` and `CheckedExecutable` refuses a blob compiled for another
  frame period than the one asked for. Both executables, `oce_api::inspect_blob` and `oce-diff`'s
  blob comparison show the period a blob records (#1313). ([62f5e4a](https://github.com/jscott3201/open-control-engine/commit/62f5e4a741c493eab657514bbdf83de8cd996eae))

- A host can declare how often it runs frames: `EngineOptions::frame_period` and
  `Engine::with_options`. Moving windows then keep only the history that this period needs: 136 state
  words instead of 7,214 for half an hour at a frame a minute (#1314). ([2a0438f](https://github.com/jscott3201/open-control-engine/commit/2a0438f87ab1fb63086cb8014cb1335b2f8d884c))

- `restore_state` and `restore_checkpoint` refuse the state of an engine with another declared frame
  period, or with one on a single side, with `EngineStateError::FramePeriodMismatch`. This holds for
  every program, with a moving window or without (#1314). ([2a0438f](https://github.com/jscott3201/open-control-engine/commit/2a0438f87ab1fb63086cb8014cb1335b2f8d884c))

### Changed

- The comparisons with OpenModelica now run against 1.27.1 instead of 1.25.1, with every committed
  table taken again. No engine output changed (#1187). ([89dde0b](https://github.com/jscott3201/open-control-engine/commit/89dde0befab6947eb8c6b8cf4e9cd4ddbe3b03b8))

- A known difference is registered (`DVG-000018`): behind `Not(SampleTrigger)` a counter, sampler or
  reset fires at each instant in OpenModelica 1.27.1, as in the specification, and not in the
  engine, which gives what it gave before (#1187). ([89dde0b](https://github.com/jscott3201/open-control-engine/commit/89dde0befab6947eb8c6b8cf4e9cd4ddbe3b03b8))

- **Breaking (format):** The engine version is 0.14.0. Blobs and state snapshots written by 0.13.0
  are refused with `EngineVersionMismatch`, and verification receipt IDs move with the version
  (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- **Breaking (format):** The state of `IntegratorWithReset` and of `MovingAverage` grows by one word,
  the held input, in blobs and state snapshots. `MovingAverage.y` no longer depends directly on `u`,
  which moves the schedule in some blobs (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- **Breaking (API):** `oce-api`: `IntegratorWithReset`, `MovingAverage` and `TimerAccumulating`
  hold each frame's input until the next frame and integrate it exactly. Before, a frame's input
  counted for the interval before it, so their outputs change (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- **Breaking (API):** `oce-api`: a feedback loop through `MovingAverage` and no integrator is refused
  with `continuous-loop` instead of `algebraic-loop`. A loop that a `CDL.Discrete` block cuts still
  loads (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- **Breaking (format):** In blobs and state snapshots, the state of `Derivative` grows by two words,
  the held `u` and `T`, and that of `LimitSlewRate` and `Ramp` by one, the held `u` (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- **Breaking (API):** `oce-api`: `Derivative`, `LimitSlewRate` and `Ramp` respond exactly to the
  inputs of the frame before, held over the interval. Before, they took one implicit step toward the
  frame's own input, so their outputs change (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- **Breaking (API):** `oce-api`: in reference execution a NaN input to `LimitSlewRate` or to an active
  `Ramp` stays in the output, until `active` next rises for `Ramp`. Before, the next frame dropped it.
  Checked execution refuses the frame, as before (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- **Breaking (API):** `oce-api`: `PID` and `PIDWithReset` respond exactly to the error of the frame
  before, held over the interval, the derivative filter and the anti-windup term included. Before,
  the integral took one explicit step with the frame's own error, so outputs change (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- **Breaking (format):** In blobs and state snapshots, the state of `PID` and `PIDWithReset` with an
  integral or a derivative term grows by one word, the held error (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- **Breaking (API):** `oce-graph`, `oce-blocks`: `compile` reads an algebraic block's feedthrough
  from `Block::feedthrough_inputs`. A `Block` of your own that overrides it must name the inputs its
  `feeds_through` does. `topo_sort` orders blocks by the graph it is given: pass the model's own
  (#1222). ([f51cb6b](https://github.com/jscott3201/open-control-engine/commit/f51cb6b48f436b58134f4981853ee06c5d9acbf8))

- The engine's test copies of the Library rules AHU-0004 and AHU-0016 are those of Library v0.3.1.
  The replay gate holds each receipt `oce verify` issues for them to the Library's own receipt,
  content ids included again (#1235). ([b4c09fe](https://github.com/jscott3201/open-control-engine/commit/b4c09fe212a42ce91df9af7df4581bf06169c4bb))

- A load checks the 64 MiB cap for the program manifest and the snapshot separately, so a model
  loads that only the two together kept out. A resume that lengthens a String parameter past the cap
  no longer stops a capture (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- **Breaking (API):** In `oce-api`, `restore_state` and `restore_checkpoint` refuse the state of
  another program with `EngineStateError::ProgramMismatch`, which has both identities and model ids.
  Until now the error named the first difference (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- **Breaking (format):** A state snapshot holds the state and a SHA-256 of its program instead of the
  program's names. The 213-block controller's takes 4 KB, not 381 KB. A snapshot in the earlier
  layout is refused (#1261). ([f268071](https://github.com/jscott3201/open-control-engine/commit/f268071afc3a0f1dd97130e41de1be114b5c30cd))

- The engines that one `RunSeed` starts share its schedule, I/O inventory and load metadata as well
  as its graph. In Checked, each child of the 213-block controller adds 90 KB of heap, not 311 KB
  (Reference: 74 KB, not 295 KB). Outputs, snapshots and the API are unchanged (#1262). ([ba74fc1](https://github.com/jscott3201/open-control-engine/commit/ba74fc1a18366d0e1c8aa12fad57011ca2f269f8))

- A load and a resume with edits now build the execution manifest that each checkpoint built before.
  For the 213-block controller a checkpoint takes 3 µs, not 0.7 ms, but an edited resume takes 1 ms,
  not 0.02 ms, and a loaded engine keeps 2 KB more (#1278). ([a92c537](https://github.com/jscott3201/open-control-engine/commit/a92c537056502a478d938be9175a3fad082677cd))

- **CLI:** `oce verify` replays every scenario in Checked execution too. A frame that a host would
  refuse fails its scenario (exit 1), and the receipt, the `--out` report and the text for a person
  name the tick, the block and the site (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- **Breaking (format):** `oce/receipt/v1` records both runs: `execution_modes`, each scenario's
  `checked` and `reference_status`, and `checked_frames` in the totals. A scenario's `status` now
  includes the Checked run, and every `receipt_id` changes (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- **Breaking (API):** `oce-registry` and `oce fetch` refuse a rule that only Checked execution
  refuses (cause `checked-refused`) and a bundle whose receipt records no Checked run (cause
  `no-checked-run`), and say what to do: `VerificationError::explanation` (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- **Breaking (API):** `oce-replay`: `RefusalCause::Engine` has a `numeric` field with the authored
  subject and the `NumericFault` of a frame that Checked execution refused (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- **Breaking (API):** `oce-verify`: `run_vectors` also runs Checked execution, counts it in the
  frame, load-byte and byte-frame budgets, and shares one replay's `max_trace_bytes` between a
  scenario's two traces. The receipt structs gain fields (#1279). ([1d728f2](https://github.com/jscott3201/open-control-engine/commit/1d728f2fd8bb4fcdb60ba105b498752dffc09824))

- **CLI:** `oce bind` reports a new decision, `provided`, with the reason `host-declared` and the
  selection `{"provided": id}`. Such a row rests on the host's declaration, not on a point. It
  counts as resolved for `eligible` and is no `binding-refused` finding (#1300). ([196575e](https://github.com/jscott3201/open-control-engine/commit/196575ed6622a0c49916f087b7e4b8ac2af6339f))

- **Breaking (format):** An `oce/bind/v1` request has one more host table, `provided`, for an
  input that the host computes and no building point supplies. The table is required and can be
  empty. A request without it is refused as `malformed` (#1300). ([196575e](https://github.com/jscott3201/open-control-engine/commit/196575ed6622a0c49916f087b7e4b8ac2af6339f))

- **Breaking (format):** A compiled-schedule blob records the frame period its program was compiled
  for, in an optional sixth section. `Engine::compile_blob` writes the one its engine declared
  (#1313). ([62f5e4a](https://github.com/jscott3201/open-control-engine/commit/62f5e4a741c493eab657514bbdf83de8cd996eae))

- **Breaking (API):** `oce-graph`: `BlobSource` has a new field, `frame_period`. `encode` refuses a
  source with a stateful block whose state length differs from the one its parameters and that
  period give (`EncodeFault::StateLengthMismatch`) (#1313). ([62f5e4a](https://github.com/jscott3201/open-control-engine/commit/62f5e4a741c493eab657514bbdf83de8cd996eae))

- **Breaking (format):** A state snapshot records the declared frame period of its engine, in eight
  bytes (#1314). ([2a0438f](https://github.com/jscott3201/open-control-engine/commit/2a0438f87ab1fb63086cb8014cb1335b2f8d884c))

- The README walkthrough, the book and the guide fetch AHU-0016 from Library v0.4.1, stamped by
  Engine 0.14.0, and link the library's host duties. `oce fetch` refused the bundle of Library
  v0.3.1 with `no-checked-run`, because it records no Checked run (#1350). ([e1151d8](https://github.com/jscott3201/open-control-engine/commit/e1151d8a37a338e8d2d83334c25b73a425511f50))

### Removed

- **Breaking (API):** `oce-api` and `oce-blocks`: `FallingStep`, `FilterIncrement` and `RisingStep`
  leave `NumericExpression` (`numeric::Expression` in `oce-blocks`), and their labels leave fault
  receipts. Their numbers 25, 26 and 74 stay unused (#1213). ([90cf6dc](https://github.com/jscott3201/open-control-engine/commit/90cf6dcd6a48ad6058f6952b61b7d861cf35ec97))

- **Breaking (API):** `oce-api` and `oce-blocks`: thirteen variants leave `NumericExpression`
  (`numeric::Expression` in `oce-blocks`), and their labels leave fault receipts. They named steps of
  the old PID integral and filter. The migration note lists them (#1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

### Fixed

- `TimerAccumulating.passed` becomes true at the frame where `u` falls if the accumulated time
  crossed `t` before that frame. It stays false when the two coincide, as the source documents
  (#1212). ([f23349c](https://github.com/jscott3201/open-control-engine/commit/f23349c758bd93288e5780f431498b34d8948a8b))

- The integral of `PID` and `PIDWithReset` settles behind a limit at any frame period. With frames
  longer than `2*Ti*Ni`, 0.9 s with the default tuning, it swung or grew before: the output could
  leave its limit or alternate between the two (#1132, #1214). ([9826da0](https://github.com/jscott3201/open-control-engine/commit/9826da04522cabe1efc215652667ba47f093e536))

- Loading a model with a very wide block, such as a `CDL.Reals.Sort` or a `RealExtractSignal` of many
  thousand ports, takes time and memory in proportion to the document. The schedule grew with inputs
  times outputs before. Schedules, compiled programs and refusals are unchanged (#1222). ([f51cb6b](https://github.com/jscott3201/open-control-engine/commit/f51cb6b48f436b58134f4981853ee06c5d9acbf8))

## [0.13.0] - 2026-12-21

### Release highlights

Engine 0.13.0 carries helpers for an embedding host. `oce-cadence` gives the
nominal instant of each frame and computes the frame-continuity flag.
`Engine::last_frame_time` reads back the model time of the last accepted frame.
`oce-bind` ships a JSON Schema and fixtures for its request, so a request
written in any language can be checked before binding. The [host contract](https://github.com/jscott3201/open-control-engine/blob/v0.13.0/docs/host-responsibilities.md#frame-continuity-is-host-computed)
says what a host reports about missed frames.

- **Every content ID moves once.** An ID no longer covers how the engine
  stores a class's state, so a later layout change leaves IDs alone. Re-issue
  stored IDs and receipts with `oce id` and `oce verify`. The README fetches
  AHU-0016 from Library v0.3.1, stamped by Engine 0.13.0.
- **Recheck models and bind requests.** `==` and `<>` on Boolean, String or
  Real values no longer load, nor does a loop closed through an integrator or
  `MovingAverage` with no `CDL.Discrete` block on it. Each bind request source
  drops its commit. Follow the [upgrade checklist](https://github.com/jscott3201/open-control-engine/blob/v0.13.0/docs/status-and-roadmap.md#move-from-0120-to-0130).
- **Upgrading from 0.12.0:** recompile blobs from source, start with fresh
  state, recapture replay records and rerun verification. Old blobs and
  snapshots fail with `EngineVersionMismatch`. The profile label stays
  `HostTick-v1`.

### Migration notes

- If a host matches guard refusals by code, read `conditional-guard-unknown-parameter` where an
  unknown name sits in a relation, arithmetic, a function call or the right of `==`; it was
  `conditional-guard-unsupported`. Expect one finding per occurrence, so `undefined == undefined`
  gives two. A `!` is now a separate `not` wherever it is written, so `a and!b` loads. A name
  before it no longer joins it: `a!and b` read as `anot and b` when the class the guard is
  written in declared a Boolean parameter named `anot`, and is now refused; write the name in
  full. Guards CDL allows that were refused now load (#1156). ([21c94b9](https://github.com/jscott3201/open-control-engine/commit/21c94b9ee324bde98711f8bc831b83464d51abfe))

- A document that compares a Boolean, String or Real with `==` or `<>`, or two enumeration
  types, no longer loads (#1186, #1192). Write Boolean `a == b` as
  `(a and b) or (not a and not b)`; Real `x == v` as `x >= v and x <= v`, or a tolerance you
  choose; `n / 2 == 1` as `n == 2`, not `div(n, 2) == 1`, which holds for 3. Two enumeration
  types never compared equal: write `false` for `==` and `true` for `<>`, or compare one type. ([b9f5f44](https://github.com/jscott3201/open-control-engine/commit/b9f5f44b3045e4aec8a48c37b5208a889f18fb2f))

- Recompile blobs from source, start fresh state, recapture replay records and rerun verification
  on 0.13.0 (#1197). The execution profile keeps the label `HostTick-v1`, so a 0.12.0 descriptor
  or replay record fails `check_compatible` with `Build`. Match `ExecutionProfile`, not
  `MalformedDescriptor`, for a replay record that carries a label other than `HostTick-v1`. ([7d64fbd](https://github.com/jscott3201/open-control-engine/commit/7d64fbd2efe8bb17f111e1039d21c32591e7483f))

- A model whose integrator or `MovingAverage` output returns to its own input through Real
  blocks, with no `CDL.Discrete` block on the loop, no longer loads (#1208). Insert a
  `CDL.Discrete.UnitDelay` or a sampler (`Sampler`, `ZeroOrderHold`) at the period the loop
  should be sampled at and revalidate it, since its behaviour changes, or open the loop. Code
  matching `BuildError` or `BlobError` adds a `ContinuousLoop` arm, and receipt readers the
  `continuous-loop` code. ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- Code that builds `oce_graph::EvalContext` adds `step: oce_graph::frame::frame_step(prev, t)`,
  with `prev` the previous evaluated time (`None` before the first), and `skipped: 0.0`; code
  that builds `FrameDriver` adds `skipped: 0.0` (#1230). No class stores a previous time to
  check a supplied `initial` or `step` against, so a wrong one is not detected. `Engine` and
  `blob::Executable` callers change nothing. ([b2f02d1](https://github.com/jscott3201/open-control-engine/commit/b2f02d1ac5a7675a950f063d20a59f69910c38a5))

- Recompile blobs and discard snapshots of models that hold `Logical.Timer`,
  `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `TrueHoldWithReset`, `VariablePulse`,
  `Proof` or `Integers.Stage` (#1231): a development blob gets `ClassSignatureMismatch`, a
  development snapshot `MalformedSnapshot`. In stored fault receipts, `Proof`'s
  delay timers move from words 0, 4, 8, 12 to 0, 3, 6, 9 and its timer entry from 16 to 12. ([a6f44d6](https://github.com/jscott3201/open-control-engine/commit/a6f44d6f9e171766a6c04c95aa107ede1bb8dc50))

- Recompile blobs that hold one of the seven Reals classes that keep time, and recapture every
  development snapshot (#1232). In stored fault receipts, state words after the previous time move
  down by one. Code that calls an `oce-blocks` block itself builds its context with `with_initial`
  and `with_step`. A host that calls `restore_state_words` keeps the model time and a checksum
  beside the words, and checks both before it restores them. ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- Re-issue every stored content id and receipt once (#1234): run `oce id` on each document and
  `oce verify` on each vector set, recompile blobs, and re-stamp registry bundles. An earlier id
  has the same form and no longer matches: `ContentIdMismatch`, or `graph-id-mismatch` from
  `oce fetch` for a bundle stamped by an earlier engine. Outputs and state do not change. ([7697b63](https://github.com/jscott3201/open-control-engine/commit/7697b63227957a9aa707ffec66ff7d46cebfeb8a))

- Drop the second member, the commit, from every `sources` row of an `oce/bind/v1` request
  (#1237): `[id, commit, path, digest]` becomes `[id, path, digest]`. Keep the path: it is only
  checked for being nonempty, so a commit left in its place reads as a path. Rebuild stored
  requests once, then bind again before preparing a plan, since `prepare` needs the exact request
  bytes. Decisions and reports for the same sources do not change. ([9fc8564](https://github.com/jscott3201/open-control-engine/commit/9fc8564e634f20b11470c1562891c0c3b6b3eecf))

### Added

- A conditional guard may be any Boolean parameter expression of CDL §7.7.1 with the Table 7.2
  functions. It also reads `==`/`<>` on two values of one enumeration type, which that text does
  not list; on Booleans, Strings and Reals they are refused (#1186). `if` and other functions
  are refused (#1156). ([21c94b9](https://github.com/jscott3201/open-control-engine/commit/21c94b9ee324bde98711f8bc831b83464d51abfe))

- `oce-cadence`, a `no_std` crate with no dependencies, gives a host the nominal instants of its
  schedule: `Cadence::instant` for frame `k`, `Cadence::locate` for a late clock reading, and
  `seconds_from_nanos`. It joins the 1.0 API freeze (#1190). ([63613db](https://github.com/jscott3201/open-control-engine/commit/63613db004570c0e939caac9da2eab83708da45f))

- `oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS` (32) bounds the cycle members
  `BuildError::ContinuousLoop` lists, beside the cycle's full length, and
  `oce_diag::DiagCode::ContinuousLoop` is the code `continuous-loop` (#1208). ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- `oce_blocks::Block::feedthrough_inputs`, defaulted, and `FeedthroughInputs` describe the inputs
  an output feeds through from in constant space; every width-driven class answers one, so the
  continuous-loop check stays linear on a wide block (#1208). ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- `oce-blocks`' pinned maths module adds `expm1`, `log1p`, `frexp` and `scalbn` for the coming
  held-input steps; no block calls them yet. Every native Linux strict-bit cell now reproduces a
  pinned table of `expm1` and `log1p` bits, each within one unit of a decimal reference (#1209). ([3731bca](https://github.com/jscott3201/open-control-engine/commit/3731bca56a1bb5b91840674e422cc1cf9214c7ae))

- `oce_blocks::class_identity_hash` returns the hash a content id records for a block's class
  (`ClassIdentityHash`), and `oce_blocks::catalog()` publishes it as
  `CatalogEntry::identity_hash`, so an id can be rebuilt from the catalog and the document
  (#1234). ([7697b63](https://github.com/jscott3201/open-control-engine/commit/7697b63227957a9aa707ffec66ff7d46cebfeb8a))

- A host may pin `oce-author`, `oce-registry`, `oce-verify`, `oce-replay`, `oce-diff`,
  `oce-bind` and `oce-vocab` by commit at its own risk. They are outside the 1.0 API freeze, and
  their types, wire formats and error codes may change without notice before 1.0 (#1241). ([9310c02](https://github.com/jscott3201/open-control-engine/commit/9310c02d217a7aeca6158b08385c2a658f755142))

- The benchmarks page records, for five fixtures in each execution mode, the heap a loaded engine
  keeps, the heap one `RunSeed::fresh_engine` child adds, the state snapshot's length and the
  allocations of one capture. They are byte observations, not budgets or timings (#1243). ([707105d](https://github.com/jscott3201/open-control-engine/commit/707105d97a377f7f99a5bb253816fb2c4bc07d16))

- `oce-bind` ships a JSON Schema for an `oce/bind/v1` request, also as `oce_bind::REQUEST_SCHEMA`,
  and valid and invalid request fixtures with the refusal each one gets. Its README states the
  rows, limits and refusals for a writer in any language (#1245). ([191f08c](https://github.com/jscott3201/open-control-engine/commit/191f08c79240088d8874ecc8b9b2fbd60e689b99))

- `Engine::last_frame_time` in `oce-api` reads the model time of the last frame the engine
  accepted, bit for bit. It is `None` before the first frame and after a re-seed, so a host can
  check it against its own record of the run (#1269). ([f6b692d](https://github.com/jscott3201/open-control-engine/commit/f6b692d04dc03f059ae61bffd2ac7650edbebc5b))

- `oce-cadence` computes the frame-continuity flag: `FrameContinuity` reads false when a scheduled
  observation was missed, under a `Cadence` or a `MaxGap`, and `ClockCheck` finds a stamping clock
  that lost time. The
  [host contract](https://github.com/jscott3201/open-control-engine/blob/v0.13.0/docs/host-responsibilities.md#frame-continuity-is-host-computed)
  lists what a host reports (#1271). ([837b7a6](https://github.com/jscott3201/open-control-engine/commit/837b7a63298d55191a13851916e711e0a69da9a0))

### Changed

- The nightly release gate runs each suite once. The debug workspace suite runs
  in three nextest slices, one job each with its own 15-minute budget, after a
  check that every test is in exactly one slice. `bash .agents/gate.sh full`
  runs the same slices in turn (#1147). ([69132b3](https://github.com/jscott3201/open-control-engine/commit/69132b3b777057ae841bc26023be809eaafc4a1a))

- **Breaking (API):** `oce-cxf` and `oce-api` move some guard refusals to
  `conditional-guard-unknown-parameter`: an unknown name in a form outside the old subset
  (`x > 1`) or a bare literal right of `==` (`p == WaterBased`), once per occurrence (#1156). ([21c94b9](https://github.com/jscott3201/open-control-engine/commit/21c94b9ee324bde98711f8bc831b83464d51abfe))

- **Breaking (API):** in `oce-expr`, `==` or `<>` between unlike kinds, but Integer beside
  Real, is `ExprError::UnsupportedEquality`, not `TypeError`. A connector bound comparing
  two Booleans, Strings, numbers (one Real) or enumeration types is `grounding-failed`, not
  `malformed-document` (#1186). ([b9f5f44](https://github.com/jscott3201/open-control-engine/commit/b9f5f44b3045e4aec8a48c37b5208a889f18fb2f))

- **Breaking (API):** `oce-expr`, `oce-cxf` and `oce-api` refuse `==` and `<>` on a Boolean,
  String or Real operand: `grounding-failed` in a binding, `conditional-guard-unsupported` in a
  guard, `ExprError::UnsupportedEquality` in `oce-expr`. Integer and same-type enumeration
  equality stay (#1186). ([b9f5f44](https://github.com/jscott3201/open-control-engine/commit/b9f5f44b3045e4aec8a48c37b5208a889f18fb2f))

- **Breaking (API):** `oce-expr`, `oce-cxf` and `oce-api` refuse `==` and `<>` between values of
  two different enumeration types in a parameter binding (`grounding-failed`), where it grounded
  to `false`. A guard was already refused; its message now names both types (#1192). ([b9f5f44](https://github.com/jscott3201/open-control-engine/commit/b9f5f44b3045e4aec8a48c37b5208a889f18fb2f))

- **Breaking (format):** The engine version is 0.13.0. Blobs and state snapshots written by 0.12.0
  are refused with `EngineVersionMismatch`; the layouts of several classes and of every snapshot
  also changed (#1231, #1232). Verification receipt IDs move with the version (#1197). ([f25e540](https://github.com/jscott3201/open-control-engine/commit/f25e54094db9245243a94b93753560a0a10f5595))

- **Breaking (API):** `oce-api`: a replay record whose descriptor carries a well-formed profile
  label other than `HostTick-v1` decodes and fails `check_compatible` with `ExecutionProfile`;
  a label of another name was refused as `MalformedDescriptor` (#1197). ([f25e540](https://github.com/jscott3201/open-control-engine/commit/f25e54094db9245243a94b93753560a0a10f5595))

- The `algebraic-loop` error and receipt messages name a delay as the remedy and no longer
  suggest an integrator, since a loop closed through one is now refused as `continuous-loop`
  (#1208). ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- **Breaking (API):** `oce-graph`'s blob decoder refuses a blob holding such a loop with
  `BlobError::ContinuousLoop`, naming the block, and `oce_api::inspect_blob` reports it as the
  summary's `decode_refusal` (#1208). ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- **Breaking (API):** `oce-graph` and `oce-api` refuse at load a feedback loop closed through a
  `CDL.Reals.IntegratorWithReset` or `MovingAverage` with no `CDL.Discrete` block on it, which
  loaded before: `BuildError::ContinuousLoop`, receipt code `continuous-loop` (#1208). ([dfe29ff](https://github.com/jscott3201/open-control-engine/commit/dfe29ff17811e9e5d467869149f23ae756a3d391))

- **Breaking (API):** `oce-graph`'s `EvalContext` gains `step` and `skipped`, and `FrameDriver`
  gains `skipped`: the frame driver now computes each frame's time step once
  (`oce_graph::frame::frame_step`) and hands it to every block, which reads it as
  `oce_blocks::Ctx::step()` (#1230). ([b2f02d1](https://github.com/jscott3201/open-control-engine/commit/b2f02d1ac5a7675a950f063d20a59f69910c38a5))

- **Breaking (format):** the Logical timing classes and `Integers.Stage` store no previous
  time, so each state region is shorter (`Logical.Proof`'s by five words). A 0.13.0
  development blob or snapshot of one is refused. Outputs and content ids do not move (#1231). ([a6f44d6](https://github.com/jscott3201/open-control-engine/commit/a6f44d6f9e171766a6c04c95aa107ede1bb8dc50))

- **Breaking (API):** in `oce-blocks`, a directly evaluated class that keeps time takes its first
  frame and its step from the context alone. In a debug build `Ctx::step()` panics on a context
  that was not given one; a release build reads `0.0` (#1232). ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- **Breaking (API):** in `oce-graph`, `blob::Executable::restore_state_words` accepts some words
  it used to refuse: words taken at another model time, and in the reference mode corrupt words
  of a PI or PD `PID` or a `LimitSlewRate`. No previous time is stored to check them by (#1232). ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- **Breaking (format):** the Reals classes that integrate, filter, limit or average over time
  store no previous time, so each state region is one word shorter. A 0.13.0 development blob of
  one is refused. Outputs and content ids do not move (#1232). ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- **Breaking (format):** every engine state snapshot now ends with the frame driver's skipped
  total, eight bytes after the state words. It is always `+0.0` in this release: a restore refuses
  any other finite total with `InvalidBlockState` and the decoder a non-finite one (#1232). ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- A checked load refuses a hand-built model whose `Integers.Stage` has a non-finite
  `holdDuration`, as a numeric fault of the seeded next-event time. It used to load and be
  refused when it ran. CXF documents and blobs with one are refused as before (#1232). ([377524c](https://github.com/jscott3201/open-control-engine/commit/377524cf2e6ff792bed0d327b136b54a7cd5e866))

- **Breaking (format):** a content id (`oce:canon1:`) no longer covers how the engine stores a
  class's state. Every content id moves once, and with it every receipt id and the content id
  in each blob header; a later change to a state layout moves none (#1234). ([7697b63](https://github.com/jscott3201/open-control-engine/commit/7697b63227957a9aa707ffec66ff7d46cebfeb8a))

- **Breaking (format):** an `oce/bind/v1` request identifies each source by repository path and
  SHA-256 digest alone: a `sources` row is `[id, path, digest]`. `oce-bind` and `oce bind` refuse
  a row that still carries the 40-hex commit as `invalid-request`/`malformed` (#1237). ([9fc8564](https://github.com/jscott3201/open-control-engine/commit/9fc8564e634f20b11470c1562891c0c3b6b3eecf))

- `oce-cadence`'s golden table of instants is now checked bit for bit on x86_64 and aarch64 in
  debug and release codegen, and on macOS arm64, and the crate is built without `std` for
  `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` and `wasm32-unknown-unknown` (#1270). ([6f88b52](https://github.com/jscott3201/open-control-engine/commit/6f88b52658a4665f29e8a71efa509afa1f9fc527))

- The README walkthrough, the book and the guide fetch AHU-0016 from Library v0.3.1, stamped by
  Engine 0.13.0. Engine 0.13.0 computes a new content id for the Library v0.3.0 graph, so the
  earlier walkthrough failed with `graph-id-mismatch` (#1288). ([862ebbf](https://github.com/jscott3201/open-control-engine/commit/862ebbf0894ebce854a7a885ccd0e601ff3698b3))

### Fixed

- `CDL.Reals.Line` with a limit on now warns as upstream does: `line-support-points-not-increasing`
  on each evaluation where `x2 > x1` is false. Each such `Line` adds a record and 39 bytes to the
  checked warning reservation, so a tight arena can be refused with `CheckedLoadError::Reservation` (#767). ([00ee4dd](https://github.com/jscott3201/open-control-engine/commit/00ee4dddc2a5a134dfdea72c27b4d3cee0a43239))

- `CDL.Logical.VariablePulse` rounds each cycle start to six decimals as `VariablePulse.mo` does:
  at a period of 1/3 s from time 0, a frame on 2/3 s is false. A frame within `1e-9 * period`
  plus four clock units before a moved start still counts as on it, as at any edge (#1179). ([264faf6](https://github.com/jscott3201/open-control-engine/commit/264faf64fb30be0877f2deed57ff27dce4e39153))

## [0.12.0] - 2026-12-17

### Release highlights

Which point should supply a sequence input? Start with `oce points --all` to
find the required keys, then use `oce doc` to trace units and semantic records.
The [economizer walkthrough](https://github.com/jscott3201/open-control-engine/blob/v0.12.0/docs/README.md#inspect-the-interface)
shows why a sequence with an empty engineering point list still needs two readings.

- **Check a mapping before using it.** `oce bind` compares candidate points
  offline and explains refusals. A matching graph ID cannot tell a valve
  command from feedback at your site. Verify the evidence and convert values
  in the host.
- **Upgrading from 0.11.0:** reimport original CXF and check connector bounds,
  quantities and IDs. Recompile blobs from source, start with fresh state and
  rerun verification. Old blobs and snapshots fail with `EngineVersionMismatch`.
- **Update Rust hosts and authoring tools.** Replace `Engine::state_words()`
  with frame receipts for accepted outputs and compatible snapshots or
  checkpoints for continuation. Follow the [upgrade checklist](https://github.com/jscott3201/open-control-engine/blob/v0.12.0/docs/status-and-roadmap.md#move-from-0110-to-0120)
  for wire fields, inventory APIs and site bindings.

### Migration notes

- Set `signals: Vec::new()` on flat `oce-model` literals; keep imported evidence. Run
  `oce_validate::unify_and_validate` before export and handle agreement errors there.
  Resolve conflicting declarations and use one quantity key. Recheck input domains and
  absolute versus difference conversions. Re-export CXF, refresh IDs and receipts,
  recompile blobs from source and start with fresh state (#829) (#632) (#743). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- Read the expanded root and port IDs instead of assuming synthetic names. Re-export
  from original CXF to recover identities absent from old exports. Set `interface: None`
  on fresh `oce-model` graph literals with `std`, or use `..Default::default()` across
  host and firmware builds. Use the literal project key on scalar root ports,
  validate ordered tuples with `oce_api::semantic::RecordBudget`, and retain edition,
  subject, direction and ordinal separately from content IDs (#1085). ([e411628](https://github.com/jscott3201/open-control-engine/commit/e4116285b60d3768488a84ab1c2a0bdafa8a90cc))

- **Breaking (API):** In `oce-author`, omit `io` for unchanged wire documents.
  Use `SequenceBuilder::io` and `Boundary.io` for explicit requests. Match
  `io-settings` and use `IoFault::code()` for the cause. Write `@io("…")`
  in text or a string under `urn:oce:io` in CXF (#1087). ([2e57020](https://github.com/jscott3201/open-control-engine/commit/2e57020a9d5664aae12bcb47e0283f21ab9922dd))

- **Breaking (API):** In `oce-api`, use one `oce_api::engineering::IoBudget`
  per document; set `io: None` for absent requests. Handle `io-identity-loss`.
  Replace `point_list(None)` with `io().iter()` for connectors, `io().declarations()`
  for root declarations or `point_list()` for listed declarations.
  `LoadedModel::input_points()` now returns only required keys in frame order,
  not every input in inventory order. Match `IoClass` (the `oce-model` `PointType`)
  as `Ai`/`Ao`, `Di`/`Do` or `Ei`/`Eo` by direction and signal type. Drop `Network`,
  `IoSummary.network` and `PointType::Mode`; handle `PointValueType::Enum`
  and the new enumeration, declaration, role and listing counts.
  Read `PointInfo.domain` (`SignalDomain`) for bounds, `DeclarationView.listed`
  for membership and `DeclarationView.source.io` for optional `PortSettings`.
  Use `Physical`, `TrendRequest` and `TrendCadence` instead of `PhysicalKind`,
  `TrendCfg` and `TrendInterval`. Rebuild `ResolvedModel.inventory` from source;
  use `PointDto.domain` and join all `endpoints` instead of choosing one
  `owner_block`. Keep engineering requests on declarations. In `oce-store`, pass
  optional `PortSettings` to `PointListRow::new` and read `settings` instead
  of `hardwired` and `trend_interval_s` (#1087). ([2e57020](https://github.com/jscott3201/open-control-engine/commit/2e57020a9d5664aae12bcb47e0283f21ab9922dd))

- Move `semantic.unit` to `Boundary.unit` and wire `unit`. Replace old tags with reviewed
  tuples; use `records: []` if absent. For fresh wire set `originRoot` to `""` and both
  `originSubject` strings (`direction`, `iri`) to `""`. Reimport original CXF to recover
  identity. Handle wire errors, use `EmitOptions::with_namespace` for an explicit
  namespace, use `rebase` for intentional moves and renew bindings.
  Read `<boundary>.records[<ordinal>].<field>` in author diffs, for example
  `uTags.records[0].payload` (#1088). ([2fe104f](https://github.com/jscott3201/open-control-engine/commit/2fe104f3df114e08c797c8f412391a8eb7bb23b3))

- Reload CXF with one quantity declaration per connector. Replace orphan, false or
  unsupported delta markers with the intended native `S231:quantity`; never infer
  pressure differences from Pa. Recheck IDs, bindings, CLI expectations and temperature
  mappings, rebuild affected blobs and take fresh snapshots. Keep the source for
  upstream readers that ignore native quantity text (#1116). ([15458db](https://github.com/jscott3201/open-control-engine/commit/15458db7336ace4f1a39906c1112900d1b492992))

### Added

- The documentation map and local guide preview walk through authoring, CXF
  exchange, inventory, replay, offline binding decisions and migration from
  0.11.0. The preview also compares two economizer thresholds (#1073). ([4288f75](https://github.com/jscott3201/open-control-engine/commit/4288f75ec0925d34f976c048f628adccffd2acdb))

- The locally buildable guide in `website/` walks through checking an economizer,
  testing its outputs and embedding the engine in Rust from released source (#1074). ([ed0e3bf](https://github.com/jscott3201/open-control-engine/commit/ed0e3bfb41982967b9a2832899362973ba1b69fa))

- The local guide preview now includes searchable engineering chapters, a historical
  design archive and printable reference at the existing book URLs (#1079). ([1191569](https://github.com/jscott3201/open-control-engine/commit/1191569069efd3b0d0f68c4f09fe0b3388d72389))

- The local guide preview links host tasks to searchable public `oce-api`
  signatures and source from the same checkout (#1081). ([1b1c955](https://github.com/jscott3201/open-control-engine/commit/1b1c955e23aac6f3b2b16c0056e0cd8bdee3b0d2))

- `oce-api` exposes ordered CXF boundary records, expanded identities and indexed
  OCE-Point evidence through `Engine::semantic_interface()` and `LoadedModel.interface`.
  Other profiles remain opaque. Annotations do not affect execution identity (#1085). ([e411628](https://github.com/jscott3201/open-control-engine/commit/e4116285b60d3768488a84ab1c2a0bdafa8a90cc))

- Maintainers can verify the local v0.11.0 book archive, rehearse restoring it
  and test legacy assets in a disposable copy of the unreleased guide (#1086). ([05305d8](https://github.com/jscott3201/open-control-engine/commit/05305d85eb6e3bed14f57f7e9faa7076afb38908))

- **CLI:** `oce catalog` and `oce-vocab` now explain how `FirstOrderHold` behaves between
  samples and how `TriggeredMax`, `TriggeredMovingMean` and `TriggeredSampler` handle
  an initially high Boolean input and later rising edges (#1090). ([ced2027](https://github.com/jscott3201/open-control-engine/commit/ced202744fabb2dfdb08902cc4867be977124387))

- **CLI:** `oce catalog` and `oce-vocab` now explain 20 more Integer blocks and all
  four Conversions, including signed overflow, threshold equality, `OnCounter` reset
  priority and rounding near half-integers (#1090). ([554ad88](https://github.com/jscott3201/open-control-engine/commit/554ad880df4caf42e606ec7778300b9a2539fd8b))

- **CLI:** `oce catalog` and `oce-vocab` add 18 Logical notes covering
  empty Boolean vectors, first-frame edge detection, timer resets and when releasing
  `clr` on `TrueHoldWithReset` starts a new hold (#1090). ([a8f3de3](https://github.com/jscott3201/open-control-engine/commit/a8f3de3d3f3137800ee8676cad936e046ebc2af6))

- **CLI:** `oce catalog` and `oce-vocab` explain humidity fractions, atmospheric
  pressure and the limits of the dew-point, enthalpy and wet-bulb formulas (#1090). ([0eea6e3](https://github.com/jscott3201/open-control-engine/commit/0eea6e3029eb66bd5c39c06311efe98c381a6650))

- **CLI:** `oce catalog` and `oce-vocab` add 21 Real arithmetic and
  transcendental notes on operand order, radians, rounding and when checked
  execution refuses a result (#1090). ([69c801e](https://github.com/jscott3201/open-control-engine/commit/69c801e54c68618c52c83799c4b6ff54a99c3644))

- **CLI:** `oce catalog` and `oce-vocab` explain seven Real array blocks,
  including empty reductions, weight defaults, matrix axes and how to trace
  sorted values back to their inputs (#1090). ([69c801e](https://github.com/jscott3201/open-control-engine/commit/69c801e54c68618c52c83799c4b6ff54a99c3644))

- **CLI:** `oce catalog` and `oce-vocab` add 13 Real control notes covering
  threshold equality, input selection, filter timing and the difference
  between resetting an integral and targeting a controller output (#1090). ([69c801e](https://github.com/jscott3201/open-control-engine/commit/69c801e54c68618c52c83799c4b6ff54a99c3644))

- **CLI:** `oce catalog` and `oce-vocab` now explain all 15 Routing blocks,
  including when invalid selectors fail or clamp, which inputs a partial mask
  keeps and how a vector fills each output row (#1090). ([27dae19](https://github.com/jscott3201/open-control-engine/commit/27dae1919031b46710e01377895011521f66f489))

- **CLI:** `oce catalog` and `oce-vocab` explain all 14 Real, Integer and
  Logical sources, including how a missed sample is reported and when a
  table interpolates, holds or repeats (#1090). ([0eea6e3](https://github.com/jscott3201/open-control-engine/commit/0eea6e3029eb66bd5c39c06311efe98c381a6650))

- **CLI:** `oce catalog` and `oce-vocab` explain repeated `Assert` warnings
  and how observation times affect `SunRiseSet`. All 133 authorable classes
  now have curated notes (#1090). ([0eea6e3](https://github.com/jscott3201/open-control-engine/commit/0eea6e3029eb66bd5c39c06311efe98c381a6650))

- **CLI:** `oce points` lists requested executable declarations, `oce points --all`
  shows all three inventory views, and `oce doc` adds ordered evidence and endpoint
  vocabulary. Use `--json` for machine-readable success reports (#1091). ([7be709b](https://github.com/jscott3201/open-control-engine/commit/7be709bcf7049dc3c9b9870656b8c7c8a231f2af))

- The repository-only `oce-author` example `loaded_exchange` checks loaded CXF
  export, fresh reload, declaration evidence, wiring, execution identity and
  byte-stable complete re-export before returning CXF (#1106). ([5b3568c](https://github.com/jscott3201/open-control-engine/commit/5b3568ce29a40e1faf102b95c99310b92fe661a6))

- **CLI:** `oce bind` and the private `oce-bind` crate report offline selections,
  review leads, refusals and evidence for every required input. Eligible reports
  can prepare [live plans](https://github.com/jscott3201/open-control-engine/tree/2fc248710b028aa5656e33e05a996dbf603b7d40/crates/leverage/oce-bind)
  with revalidated site facts and engine-issued frame slots (#1113). ([2fc2487](https://github.com/jscott3201/open-control-engine/commit/2fc248710b028aa5656e33e05a996dbf603b7d40))

### Changed

- **Breaking (API):** `oce-api` shares bounds and labels across root inputs, targets and
  direct outputs. Conflicting bounds refuse instead of intersecting. Output bounds can
  narrow admission; applying Integer defaults after sharing explicit bounds can widen it
  (#632). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- **CLI:** Breaking change for `oce check` JSON consumers: accept effective input
  units, quantities and bounds where scripts previously expected `null`, including
  values shared with direct outputs. Refresh expected content IDs and any caches
  keyed by them (#632). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- **Breaking (API):** `oce-cxf` reads connector `qudt:hasQuantityKind` IRI nodes,
  preserving the supplied IRI. Dual quantity keys refuse. `oce-verify` can reject a
  temperature conversion that conflicts with the imported kind (#743). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- **Breaking (format):** Engine 0.12.0 rejects older blobs and snapshots with
  `EngineVersionMismatch`. Effective labels and bounds can change points, exports, state
  manifests and boundary content IDs. Revisions stay at 1 and IDs retain `oce:canon1:`
  (#829). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- **Breaking (API):** `oce-model` adds `ModelGraph::signals` for active declarations.
  `oce-validate` checks whole signals including erased nested ports. Conflicts cite their
  sources; disagreeing bounds report `bound-mismatch` (#829). ([b712d76](https://github.com/jscott3201/open-control-engine/commit/b712d76971bceb28a2afcbb5b7f369e1d1cbad87))

- **Breaking (API):** `oce-api` removes `Engine::state_words()`. Use frame
  receipts for accepted outputs and host-approved, compatible checkpoints or
  snapshots for continuation. No host API replaces offset or partial-write
  inspection. Embedded word APIs remain available (#1068). ([9947a0e](https://github.com/jscott3201/open-control-engine/commit/9947a0e5b2428c4161e09b514bb88ca59e4c4ab9))

- CI now verifies the production guide and public Rust reference together on
  documentation and code changes and before release promotion. Reproduce the
  read-only check with `bash .agents/gate.sh preview` on a clean commit (#1083). ([a89face](https://github.com/jscott3201/open-control-engine/commit/a89faceb1586995d43829f3396fb4e67a37da3da))

- **CLI:** `oce diff` can compare a conventionally named CXF model with its complete
  loaded export. Regenerate older fixed-root exports from source; a mismatched root
  still reports `outside-root`. `oce vocab` reflects this distinction (#1085). ([e411628](https://github.com/jscott3201/open-control-engine/commit/e4116285b60d3768488a84ab1c2a0bdafa8a90cc))

- `oce-diff` now sees the original root on loaded CXF exports, so an unchanged
  graph compares equal without a fallback for unrelated paths (#1085). ([e411628](https://github.com/jscott3201/open-control-engine/commit/e4116285b60d3768488a84ab1c2a0bdafa8a90cc))

- **Breaking (API):** `oce-api` and `oce-cxf` preserve imported root and child port IRIs
  and unlinked declarations on export. Invalid `urn:oce:semantic-records` or loss of an
  annotated subject or target now refuses the operation (#1085). ([e411628](https://github.com/jscott3201/open-control-engine/commit/e4116285b60d3768488a84ab1c2a0bdafa8a90cc))

- **Breaking (API):** `oce-author` carries optional `Sequence.io` and `Boundary.io`
  through the builder, text, wire and CXF. `oce-diff` compares each explicit field.
  **CLI:** `oce vocab` lists `@io` and `io-settings`; inspect the refusal's `io`
  object for the code, subject and field (#1087). ([2e57020](https://github.com/jscott3201/open-control-engine/commit/2e57020a9d5664aae12bcb47e0283f21ab9922dd))

- **Breaking (API):** `oce-cxf` checks `urn:oce:io` and refuses exports losing
  captured endpoints. `oce-api`, `oce-model`, `oce-semantics` and `oce-store`
  distinguish connector keys, frame inputs, receipts and opt-in declarations
  with exact domains and subject-local settings (#1087). ([2e57020](https://github.com/jscott3201/open-control-engine/commit/2e57020a9d5664aae12bcb47e0283f21ab9922dd))

- **CLI:** `oce import` preserves root and subject IRIs. `oce emit` refuses a conflicting
  namespace. Update `vocab` tag consumers and read descriptive `diff` changes by record
  ordinal and field. Codec errors carry `record` coordinates and wire paths (#1088). ([2fe104f](https://github.com/jscott3201/open-control-engine/commit/2fe104f3df114e08c797c8f412391a8eb7bb23b3))

- **Breaking (format):** Wire requires `originRoot`, `originSubject`, `unit` and
  `records`. Text adds `origin_root`, `@origin` and repeatable `@record`. CXF carries
  `urn:oce:semantic-records`; author import accepts scalar `isOfDataType` without
  connector `@type` (#1088). ([2fe104f](https://github.com/jscott3201/open-control-engine/commit/2fe104f3df114e08c797c8f412391a8eb7bb23b3))

- **Breaking (API):** `oce-author` replaces `SemanticPoint` with a connector unit,
  ordered records and imported identities. `to_wire_string` now returns a `Result`.
  Default emission keeps imported namespaces; `Sequence::rebase` requires payload
  acknowledgement (#1088). ([2fe104f](https://github.com/jscott3201/open-control-engine/commit/2fe104f3df114e08c797c8f412391a8eb7bb23b3))

- The documentation audit now checks checkout and installation pins, runnable
  examples and an isolated historical release build before promotion (#1094). ([b7a5d5f](https://github.com/jscott3201/open-control-engine/commit/b7a5d5f92d4c04500e73e106f3f4594feb1b160d))

- Development checks compare the production guide with staged sources. Legacy
  mdBook rendering gates promotion and publication. Its search omits the historical
  one-frame pulse design note, still available in navigation and print (#1100). ([049098d](https://github.com/jscott3201/open-control-engine/commit/049098d6cd2fe08a1fe547ab222170cea7247816))

- Register unpublished design notes in `website/src/drafts.json`. Draft-only
  documentation changes keep the production preview and always-on checks while
  skipping the Rust test lanes (#1101). ([74d93c5](https://github.com/jscott3201/open-control-engine/commit/74d93c596b9d6cc79f4f1c0b180cff530f806278))

- **Breaking (API):** `oce-cxf` and `oce-api` preserve connector `S231:hasQuantityKind`
  literal text and normalize only QUDT slash Pressure marked true to `PressureDifference`.
  Malformed, unsupported or conflicting claims can now prevent loading (#1116). ([15458db](https://github.com/jscott3201/open-control-engine/commit/15458db7336ace4f1a39906c1112900d1b492992))

- **CLI:** `oce check`, `points --all` and `doc` report effective explicit quantities
  on connector or boundary rows. `id` and `points` can report changed IDs; commissioning
  can reject crossed temperature conversions (#1116). ([15458db](https://github.com/jscott3201/open-control-engine/commit/15458db7336ace4f1a39906c1112900d1b492992))

- **Breaking (format):** Explicit connector quantities can change effective labels
  in CXF exports and state manifests, and executable boundary labels can change
  content IDs and compiled blobs. Exports use bare `S231:quantity` (#1116). ([15458db](https://github.com/jscott3201/open-control-engine/commit/15458db7336ace4f1a39906c1112900d1b492992))

### Fixed

- Opening guide search before the search field loads now puts keyboard focus
  in the field as soon as it appears (#1083). ([a89face](https://github.com/jscott3201/open-control-engine/commit/a89faceb1586995d43829f3396fb4e67a37da3da))

- The guide preview keeps links between public Rust definitions when Cargo
  renders supporting crates in parallel (#1099). ([b7a5d5f](https://github.com/jscott3201/open-control-engine/commit/b7a5d5f92d4c04500e73e106f3f4594feb1b160d))

## [0.11.0] - 2026-12-14

### Release highlights

The [correctness pass](https://github.com/jscott3201/open-control-engine/issues/1013)
closes gaps that could let a commissioning run pass or leave equipment stuck at one stage.

- **Upgrading from 0.10.0:** recompile blobs from source and start with fresh state.
  Both old blobs and snapshots fail with `EngineVersionMismatch` even though format
  revisions stay at 1. Recheck content IDs and regenerate affected receipts: bare `-0`
  on a Real now means positive zero, and quantity IRIs expand prefixes.
- **Recheck commissioning results.** Masked samples no longer widen tolerance bands.
  Unsampled `aligned-grid` comparisons cover entire holds. Set `maxGap` only for trends
  with a known refresh guarantee; without it the last value still holds to `stop`.
- **Check the clock before running `Stage`.** If a positive hold cannot advance frame
  time, the whole frame is refused. Capture and restore also reject affected latches.
  Follow host policy on refusal; never shift saved state or invent ticks.
- **Revalidate CXF with `oce check`.** Misspelled keys, ambiguous identities and invalid
  port roles can now fail loading. Tighter work budgets and lower
  [measured memory peaks](https://github.com/jscott3201/open-control-engine/blob/v0.11.0/docs/host-responsibilities.md)
  do not guarantee a maximum load size in memory.
- **Keep other writers out of `oce fmt --write`.** Even where file exchange is supported,
  formatted text can be visible on failure. Check the reported recovery paths before retrying.

### Migration notes

- Remove `unit`, `quantity` and `displayUnit` and their aliases from Integer and Boolean parameter nodes before loading or importing CXF. Check the block catalog as well as explicit `isOfDataType` declarations (#629). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- For CXF (#638), move primitive names to `isOfDataType`, list parameters under
  `hasParameter` and match each directed connector type to its port list. Replace
  suffix-based types with exact names such as `S231:BooleanInput`. If different
  owners intentionally claim opposite directions, use a generic `S231:Connector`
  with an explicit `isOfDataType`. Wiring rules still apply. Rerun `oce check`. ([59f3c21](https://github.com/jscott3201/open-control-engine/commit/59f3c2185b7a0071d6a4cd29667389328270bcb3))

- Trim CXF term strings, typed literals’ `@value` and IRI nodes’ `@id` before loading or importing. Preserve internal ASCII spaces. Handle padded `unit` and `displayUnit` IRI `@id` values as `malformed-document` in the engine (formerly `non-subset-construct`) (#647). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- **Breaking (format):** Engine 0.11.0 refuses 0.10.0 blobs and state snapshots with
  `EngineVersionMismatch`. Recompile from source and start with fresh state. Format
  revisions stay at 1. Revalidate CXF and vector inputs. Keep bare integers within `i64` and, for a Real,
  within ±2^53. Write a decimal or exponent only if binary64 rounding is intended.
  Use `-0.0` for negative zero; bare `-0` now gives positive zero on a Real. Recheck
  model IDs and regenerate affected verification receipts (#719). ([9955a7a](https://github.com/jscott3201/open-control-engine/commit/9955a7aa92cc74bb3cbcb07d5a530182afb92761))

- Re-run vector sets with masked tolerances and commissioning runs with masked or
  uncovered samples. Review new failures and replace stored receipts and curves.
  Split Real plots at `nan`, retaining any preceding left limit; do not interpolate
  across gaps or pass gapped files to pyfunnel as one series. Use `masked_intervals`
  for exclusions. Drop imports of `MAX_MASKED_EXCEEDANCE`; the list is always empty.
  No input syntax changes (#745). ([fa6a951](https://github.com/jscott3201/open-control-engine/commit/fa6a951c0e6827d964847dfec27477f209a9f264))

- Handle `resource-limit-exceeded` in `oce-author` and CLI stage-1 findings, including
  `EmitError::Invalid` where a size or engine refusal might previously have occurred.
  Reduce table or matrix sizes for excess words and vector widths for excess ports.
  Revalidate after fixing the reported block: the pass stops there (#785). ([8531c0e](https://github.com/jscott3201/open-control-engine/commit/8531c0e754bf504212bc083c505e5bc7564f3966))

- Remove `SamplingRequired` matches and update CLI code lists. For unsampled
  `aligned-grid` references supply the named files and handle a receipt and exit
  0 or 1 instead of expecting exit 2. Keep an explicit `sampling` for grid-point
  comparison. Read step bounds at repeated times in left, exact, right order (#792). ([636ba95](https://github.com/jscott3201/open-control-engine/commit/636ba954be61a13c519c1b42129b4de05492672c))

- Revalidate CXF documents with long expressions or many owners of one parameter.
  On an expression work-budget refusal, shorten the source or replace constant
  expressions with equivalent typed literals. Shared results save parse work,
  but each owner still pays evaluation work and name-dependent bindings are
  parsed under each owner's scope. The 64 MiB source ceiling is cumulative,
  reduced by evaluation work: discovery and grounding can each parse the same
  text again in different passes (#798). ([129075b](https://github.com/jscott3201/open-control-engine/commit/129075b9a535d35a8b985439120e72e08f9982b0))

- In `oce-author` and CLI JSON, use CXF and wire diagnostics for display only. Keep input identifiers for lookup. Match `wrong-shape` at `@context.<term>` for invisible bindings. For `oce validate --from wire`, branch on codes rather than parsing type names from details (#828). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- Check CXF keys, typing tokens, context bindings and terms with `is_cxf_invisible` rather than the narrower `is_format_or_control`. Correct the source spelling and reload. For `oce check` and `oce import`, handle exit 2 and match refusal codes rather than raw key or subject text: diagnostic excerpts are bounded and escape invisible characters as `\u{…}` (#828). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- Correct CXF keys and context bindings at the source, using exact ASCII spellings such as `S231:unit` or `qudt:hasUnit` with the proper namespace. Move custom non-ASCII properties to an extension vocabulary. Reload and verify previously ignored values. Match `malformed-document`, `vocabulary-namespace-mismatch` or the importer's `unknown-key` rather than parsing diagnostic excerpts (#858). ([8872f3b](https://github.com/jscott3201/open-control-engine/commit/8872f3b612d9e0b9966ee2c4457eb2fa3186154c))

- For CXF (#863), replace identity aliases with absolute IRIs or prefixed names. Use bare
  strings for literal unit or quantity text. Remove `@` entries from context maps, rename
  edge-colon terms and keep one instance type. Use S231 primitive names and full
  `http://www.w3.org/2001/XMLSchema#` IRIs: `string` for terms, `double`, `float`, `decimal`,
  `integer`, `int` or `long` for bounds. Rerun `oce check`, regenerate content IDs and rebuild
  blobs for changed quantities. ([9bb832d](https://github.com/jscott3201/open-control-engine/commit/9bb832dcd5620a52e57b01463ce58fe6bf441b75))

- If you call `oce-author`’s `emit` or `emit_validated`, or use `--namespace` with
  `oce emit`, `oce check` or `oce id`, review long custom namespaces and root prefixes.
  Shorten the namespace, prefix or names
  so each qualified identity fits in 512 bytes. Count the namespace, root prefix,
  sequence name, local name, any block member and separating dots (#1008). ([2bd8aae](https://github.com/jscott3201/open-control-engine/commit/2bd8aae74b4e64a4ada9193568e9ced8fdebfb2a))

- Revalidate nested CXF connections and reconcile unequal bounds on connected
  ports. If a comparison runs out of fuel, simplify bound expressions or use
  equivalent numeric literals. A peer's comparison and ordinary connector read
  can both charge the document budget (#1044). ([129075b](https://github.com/jscott3201/open-control-engine/commit/129075b9a535d35a8b985439120e72e08f9982b0))

- Revalidate saved `Stage` continuations, including recoverable middle-stage
  latches. Use a trusted valid same-version state with its matching input
  position or follow your host's fresh-start procedure. Do not edit state.
  Choose a clock that resolves the hold. Direct capture failure leaves the
  engine runnable; failed scheduled capture keeps the attempted row and
  requires a new replay (#1051). ([89cf85d](https://github.com/jscott3201/open-control-engine/commit/89cf85d8073a8a07b52f4e69203a3748fed47db8))

- Check that every positive `Stage` hold advances each frame time in binary64.
  On refusal apply host policy and resume only with an admissible
  observation. Input changes cannot help. If needed, recommission with
  a suitable hold or a fresh relative clock after checking absolute-time uses.
  Never shift saved state or invent ticks. Before raw `eval_tick` calls use
  `oce_graph::frame::check_time` before staging; direct `oce-blocks` callers
  must check `Block::time_is_representable` (#1057). ([2f3250c](https://github.com/jscott3201/open-control-engine/commit/2f3250cc1d28282dab1ce0f851b47ca4fe686156))

### Added

- `oce-api` adds `ClassPortsBudget::resolve` for callers probing a sequence of blocks.
  The one-off `class_ports` query retains its existing limits (#785). ([8531c0e](https://github.com/jscott3201/open-control-engine/commit/8531c0e754bf504212bc083c505e5bc7564f3966))

- **CLI:** `oce verify --commission` marks open trend gaps with `nan` after the
  inclusive expiry and exits 1 on incomplete coverage. `oce vocab` lists
  `invalid-max-gap` (#793). ([d8640da](https://github.com/jscott3201/open-control-engine/commit/d8640da8495f7b9f4d5e25f95d933f3bf7513775))

- `oce-verify` accepts an optional `maxGap` in seconds per unsampled commissioning
  reference. A log stays fresh through expiry. Unmasked staleness prevents a pass
  without hiding measured failures. Receipts include the limit, bounded interval
  evidence and full totals only when enabled (#793). ([d8640da](https://github.com/jscott3201/open-control-engine/commit/d8640da8495f7b9f4d5e25f95d933f3bf7513775))

- The host guide now reports a 109.1 MB reader peak for a CXF document
  with 1,048,576 materialized array elements: 983,040 written and 65,536
  broadcast. One more written element was refused at 65.0 MB (#804). ([c8b9d3e](https://github.com/jscott3201/open-control-engine/commit/c8b9d3ec625b6d52992908e26ad071e7fb40145c))

### Changed

- **CLI:** `oce check`, `id`, `diff` and `verify` apply the stricter integer limits to
  CXF loads. `oce import` keeps out-of-range Integer bounds for validation and
  `oce verify` applies the same widening limit to vector values (#719). ([9955a7a](https://github.com/jscott3201/open-control-engine/commit/9955a7aa92cc74bb3cbcb07d5a530182afb92761))

- **CLI:** `oce verify --commission` marks gaps with `nan` in Real error and `--bounds`
  CSVs. Gapped bounds stop at eligible span edges; a step's left limit can precede
  a gap marker at the same time (#745). ([fa6a951](https://github.com/jscott3201/open-control-engine/commit/fa6a951c0e6827d964847dfec27477f209a9f264))

- **Breaking (format):** Masked or uncovered comparisons can change verdicts, half-sizes,
  change-of-value counts and receipt IDs. `masked_exceedance` is empty because a gap
  has no band (#745). ([fa6a951](https://github.com/jscott3201/open-control-engine/commit/fa6a951c0e6827d964847dfec27477f209a9f264))

- **CLI:** Unix replacements copy only ordinary read/write/execute permissions. `oce fmt
  --write` leaves canonical files alone. If special bits are required, explicitly restore
  them after reviewing the new file (#781). ([2a2def1](https://github.com/jscott3201/open-control-engine/commit/2a2def117c087f0749ab2d3f5c742821af2679a7))

- **CLI:** For authored sequences over the stage-1 budget, `oce validate`, `oce emit`
  and `oce check` exit 1 with `resource-limit-exceeded`. `oce id` exits 2 with
  `not-loadable` and the finding. `oce vocab` lists the new stage-1 code (#785). ([8531c0e](https://github.com/jscott3201/open-control-engine/commit/8531c0e754bf504212bc083c505e5bc7564f3966))

- **Breaking (API):** `oce-author` stops stage 1 at the first block past 4,194,304
  constructed words or 65,536 scalar inputs and outputs combined. It reports
  `resource-limit-exceeded` before naming that block’s ports (#785). ([8531c0e](https://github.com/jscott3201/open-control-engine/commit/8531c0e754bf504212bc083c505e5bc7564f3966))

- **Breaking (API):** `oce-verify` compares unsampled `aligned-grid` commissioning
  references over whole holds, including between logged changes. Removed
  `VerifyErrorKind::SamplingRequired` (#792). ([636ba95](https://github.com/jscott3201/open-control-engine/commit/636ba954be61a13c519c1b42129b4de05492672c))

- **CLI:** `oce verify --commission` now reads and judges `aligned-grid` references
  without `sampling`. `oce vocab` drops `sampling-required` (#792). ([636ba95](https://github.com/jscott3201/open-control-engine/commit/636ba954be61a13c519c1b42129b4de05492672c))

- **Breaking (format):** A prefix-qualified `S231:quantity` `@id` now contributes its expanded
  IRI to the canonical content ID and §7.10 comparisons. Bare strings remain literal. Compact
  and full IRIs now agree; a compact-looking string and that IRI can conflict (#863). ([9bb832d](https://github.com/jscott3201/open-control-engine/commit/9bb832dcd5620a52e57b01463ce58fe6bf441b75))

- `oce-author` and `oce` now accept authored identifiers up to 128 bytes, up from 64,
  so longer Brick class names can include a qualifier (#1008). ([2bd8aae](https://github.com/jscott3201/open-control-engine/commit/2bd8aae74b4e64a4ada9193568e9ced8fdebfb2a))

- **CLI:** If a qualified identity exceeds 512 bytes including the namespace and root
  prefix, `oce emit --namespace` and `oce check --namespace` now exit 1 with `invalid-name`.
  `oce id --namespace` exits 2 with `not-loadable` and the `invalid-name` finding (#1008). ([2bd8aae](https://github.com/jscott3201/open-control-engine/commit/2bd8aae74b4e64a4ada9193568e9ced8fdebfb2a))

- **Breaking (API):** `oce-author` now reports `invalid-name` for authored qualified
  identities longer than 512 bytes, including the namespace and root prefix. Previously,
  only a long custom namespace combined with a root prefix could exceed this limit (#1008). ([2bd8aae](https://github.com/jscott3201/open-control-engine/commit/2bd8aae74b4e64a4ada9193568e9ced8fdebfb2a))

- Starting with 0.11.0, release notes group changes by kind, put migration
  steps first and link each change to its commit. Preview upcoming changes
  with `python3 scripts/changelog.py preview` (#1011). ([27db166](https://github.com/jscott3201/open-control-engine/commit/27db1667294593c6882089fdcb52c156471f5c06))

- Start from the README to inspect an economizer, run the Rust Quickstart or verify a library fault bundle, with guidance on host responsibilities and release pins (#1033). ([0105bd5](https://github.com/jscott3201/open-control-engine/commit/0105bd537a03f5ad16b7e1b5c1270f7696b0a748))

### Fixed

- **Breaking (API):** `oce-api`, `oce-cxf` and `oce-author` refuse `unit`, `quantity` and `displayUnit` on Integer and Boolean parameters, including block parameters typed by the catalog (#629). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- **Breaking (API):** `oce-cxf`, `oce-api` and **CLI:** `oce check` enforce S231 roles
  and exact connector inference. Directed ports must match each owner's single-direction
  listing, even for disabled or unreachable owners. Only listing both ways leaves that
  owner's direction undecided (#638). ([59f3c21](https://github.com/jscott3201/open-control-engine/commit/59f3c2185b7a0071d6a4cd29667389328270bcb3))

- **Breaking (API):** `oce-api`, `oce-cxf` and `oce-author` refuse surrounding whitespace on CXF `unit`, `quantity` and `displayUnit` terms (#647). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- `oce-conformance` now resolves opposite-zero ties to `-0.0` for lower bounds
  and `+0.0` for upper bounds, and reports zero error as `+0.0` across targets
  and build profiles. Comparison verdicts are unchanged (#686). ([b8e6e2f](https://github.com/jscott3201/open-control-engine/commit/b8e6e2f5ae57ef904fd5e95315445f9cd3594a87))

- Schedule and semantic diagnostics now each have an 8 MiB text budget (#708).
  A `resource-limit-exceeded` error counts omitted findings. For a truncated
  cycle receipt, use the original build error for the full member list. ([0e22a68](https://github.com/jscott3201/open-control-engine/commit/0e22a685b3986597e519633fef87253f349ac2c0))

- **Breaking (API):** `oce-author` preserves an oversized Integer on a Real boundary
  during CXF import so validation reports `invalid-bound` instead of accepting a rounded
  Real (#719). ([9955a7a](https://github.com/jscott3201/open-control-engine/commit/9955a7aa92cc74bb3cbcb07d5a530182afb92761))

- **Breaking (API):** `oce-cxf` and `oce-api` reject bare integer literals outside `i64`.
  Bare `-0` is Integer zero. Real connector `min`, `max` and `nominal` now reject Integers
  above 2^53 in magnitude, as Real parameters do (#719). ([9955a7a](https://github.com/jscott3201/open-control-engine/commit/9955a7aa92cc74bb3cbcb07d5a530182afb92761))

- **Breaking (API):** `oce-verify` refuses an integer token above 2^53 in magnitude
  on a Real port or parameter with `value-not-representable`, even when binary64
  can represent that particular integer exactly (#719). ([9955a7a](https://github.com/jscott3201/open-control-engine/commit/9955a7aa92cc74bb3cbcb07d5a530182afb92761))

- **Breaking (API):** `oce-verify` builds vector and commissioning bands from eligible
  observations only. Both envelopes share ranges across the window but stop at gaps.
  This departs from OBC §12.7.2 step 8. The obsolete `MAX_MASKED_EXCEEDANCE` is removed (#745). ([fa6a951](https://github.com/jscott3201/open-control-engine/commit/fa6a951c0e6827d964847dfec27477f209a9f264))

- The host guide corrects CXF load and content-hashing peaks: 24.1 MB for
  declared matrix paths totaling 64 MiB and 13.0 MB for messages filling
  the 4 MiB canonical encoding. The reader admits 8 MiB of messages, but
  that much cannot fit the canonical encoding (#776). ([c8b9d3e](https://github.com/jscott3201/open-control-engine/commit/c8b9d3ec625b6d52992908e26ad071e7fb40145c))

- **CLI:** On Linux and macOS with exchange support, `oce fmt --write` attempts one rollback
  on mismatch. Formatted text can be visible on failure. Uncertain writes name the destination
  and recovery sibling. Other Unix filesystems retain check then rename (#780). ([2a2def1](https://github.com/jscott3201/open-control-engine/commit/2a2def117c087f0749ab2d3f5c742821af2679a7))

- **CLI:** Caller-named Unix file inputs open nonblocking and check the opened regular file before
  reading, so a substituted named pipe does not wait for a writer (#781). ([2a2def1](https://github.com/jscott3201/open-control-engine/commit/2a2def117c087f0749ab2d3f5c742821af2679a7))

- **Breaking (API):** `oce-cxf` and `oce-api` now charge each expression parse
  one unit per UTF-8 source byte against the existing 2^26-unit document budget.
  Repeated parsing can now refuse a load before lexing (#798). ([129075b](https://github.com/jscott3201/open-control-engine/commit/129075b9a535d35a8b985439120e72e08f9982b0))

- **CLI:** `oce check` and `oce import` reject invisible spellings (#828), padded terms (#647) and terms on Integer or Boolean parameters (#629). CXF and wire JSON diagnostics use bounded, escaped excerpts. Terminal output also escapes default ignorables and non-ASCII separators. ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- **Breaking (API):** `oce-author` bounds and escapes CXF `ImportError.subject`, unknown and duplicate keys, namespace terms and IRIs, unresolved references and wire error keys, paths and details. Invisible values on known context bindings yield `WrongShape` instead of `UnknownKey` (#828). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- **Breaking (API):** `oce-api`, `oce-cxf` and `oce-author` reject default-ignorable characters and non-ASCII separators alongside format and control characters in CXF property keys, typing tokens and terms. `is_cxf_invisible` exposes the shared Unicode 17 policy (#828). ([26bd021](https://github.com/jscott3201/open-control-engine/commit/26bd0213b9b43e0d308366adeab00408e5bdd536))

- **Breaking (API):** `oce-api` and `oce-cxf` reject modeled CXF keys with stray punctuation, keyword markers or malformed authorities, and non-ASCII local names in S231 and QUDT schema namespaces. `oce-author` escapes those local names in unknown-key errors (#858). ([8872f3b](https://github.com/jscott3201/open-control-engine/commit/8872f3b612d9e0b9966ee2c4457eb2fa3186154c))

- **CLI:** `oce check` refuses misspelled CXF property keys that previously loaded without their values. `oce import` reports non-ASCII local names in those namespaces with escaped code points (#858). ([8872f3b](https://github.com/jscott3201/open-control-engine/commit/8872f3b612d9e0b9966ee2c4457eb2fa3186154c))

- **Breaking (API):** `oce-cxf` and `oce-api` no longer substitute whole terms for identities.
  Quantity IRIs expand prefixes. Context directives, keyword redefinitions, term names starting
  or ending in `:` and multiple instance types are refused (#863). ([9bb832d](https://github.com/jscott3201/open-control-engine/commit/9bb832dcd5620a52e57b01463ce58fe6bf441b75))

- **CLI:** `oce check` now refuses CXF with whole-term identities, malformed term IDs even
  on unused nodes, unsupported context entries, multiple instance types, foreign primitive
  names or literal tags inappropriate for their fields (#863). ([9bb832d](https://github.com/jscott3201/open-control-engine/commit/9bb832dcd5620a52e57b01463ce58fe6bf441b75))

- **Breaking (API):** `oce-cxf` and `oce-api` reject foreign primitive datatype names and
  check literal tags even on unevaluated fields. Typed terms require XML Schema `string`;
  typed bounds require a supported numeric datatype (#863). ([9bb832d](https://github.com/jscott3201/open-control-engine/commit/9bb832dcd5620a52e57b01463ce58fe6bf441b75))

- `oce-cxf` releases written arrays in pages and allocates sibling bindings on
  demand. In one measured case with an array listed again after a scalar,
  import and `Engine::load_cxf` each peaked at 175 MB instead of 429 MB, with the same
  refusal and limits (#886). ([85d4b12](https://github.com/jscott3201/open-control-engine/commit/85d4b129ee8f41468305e7442e5d2ae5b125b7e6))

- `oce-api` now documents that `RunSeed::fresh_engine` and `Engine::resume`
  can return `OcError::Build(BuildError::StateTooLarge { .. })` if state-word
  reservation fails within the size limit. Hosts can retry with the same seed (#1014). ([72214f5](https://github.com/jscott3201/open-control-engine/commit/72214f5eb5d691e994e3b6036dd71eed5a051362))

- **Breaking (API):** `oce-cxf` and `oce-api` now refuse loads that lost
  a nested §7.10 disagreement or endpoint budget failure. A tight
  expression budget can no longer hide a disagreement on an erased port or
  silently discard an endpoint budget refusal (#1044). ([129075b](https://github.com/jscott3201/open-control-engine/commit/129075b9a535d35a8b985439120e72e08f9982b0))

- **Breaking (API):** `oce-api` snapshot and checkpoint capture and restore and
  `oce-graph` word imports now refuse genuine `Stage` latches where a positive
  hold rounds away at either deadline sign. Scheduled capture aborts `oce-replay`
  even under `RecordAndContinue` (#1051). ([89cf85d](https://github.com/jscott3201/open-control-engine/commit/89cf85d8073a8a07b52f4e69203a3748fed47db8))

- **Breaking (API):** `oce-api` and `oce-graph` refuse the whole frame with
  `ModelTimeUnrepresentable` if any positive `Stage` hold rounds away, even
  on startup, idle or repeated frames. `oce-replay` records a time refusal
  before scheduled capture (#1057). ([2f3250c](https://github.com/jscott3201/open-control-engine/commit/2f3250cc1d28282dab1ce0f851b47ca4fe686156))

## 0.10.0

Prepared 2026-12-13 on `development`; the release date is the date the `v0.10.0` tag is cut from
`main`. Every workspace member is 0.10.0, since GitHub #1010 (issue #984). Nothing is published to
crates.io.

0.10.0 closes registry and library integration (M3b, tracking issue #984). `oce fetch` verifies
a library bundle by id, `oce replay` prints a trace from observations, and the nightly canary
checks the library against the engine. A host can start independent runs from one validated load.

**For a host upgrading from 0.9.0:**

- **Recompile blobs from source and start a fresh run.** The decoder refuses a 0.9.0 blob and
  restore refuses a 0.9.0 snapshot with `EngineVersionMismatch`. The [upgrade tests](crates/oce-api/tests/engine_0_9_0_artefacts.rs)
  pin both refusals and check that a failed restore leaves the target unchanged.

**Goldens since `v0.9.0`:** all 46 G36 whole-sequence traces and all 431 Tier-A provenance
records are byte-identical, as is the entire `tools/golden-gen/goldens` tree. Outside that tree,
the version bump re-blessed 167 existing fixtures. Only the engine version and values derived
from it changed in that step. All 47 compiled blobs kept their payloads, no canonical content
id changed in the bump and the `Stage` run digest remains `5cf734518e10e831`.

### Release

- **0.10.0 close-out** (GitHub #1016, issue #984). The changelog, README and roadmap name the
  release. Of the 16 first-parent merges since `v0.9.0`, ten already had entries. This close-out
  corrects the version bump's citation (GitHub #1010, issue #984) and adds the library corpus
  refresh under Verification (GitHub #994, issue #517). Of the remaining five, the sync-back
  had identical trees on both sides (GitHub #983, issue #935). Two design notes preceded the
  registry (GitHub #988, issue #515) and run reuse (GitHub #1001, issue #569). The CLI tests
  isolate directory races by process (GitHub #992, issue #981) and make the HTTPS probe fail
  at the handshake on Windows too (GitHub #1005, issue #1003).
- The workspace now carries 0.10.0 for library integration. Blobs and state snapshots from
  release 0.9.0 are refused with `EngineVersionMismatch`; format revisions stay at 1 and
  the bump changes neither execution behaviour nor layouts (GitHub #1010, issue #984).

### Facade

- `Engine::into_run_seed` turns a pristine load into a process-local `RunSeed`.
  `RunSeed::fresh_engine` starts independent runs with the original parameters,
  execution mode and host policies (GitHub #1004, issue #1002).

### Verification

- `oce-verify` starts each vector trial and scenario from a pristine run seed. It loads
  the subject once and each mutant once for validation and once more only for scoring.
  The load-byte limit still charges equivalent fresh-load work (GitHub #1007, issue #569).

- The conformance corpus takes fresh copies of AHU-0016 and AHU-0004 from the library.
  Restart coverage now spans 17 scenarios across the two rules (GitHub #994, issue #517).

### Registry

- `oce-registry` exposes `VerificationError` with the failing file, underlying
  cause and load diagnostics. Its reader and schema reject additional invisible
  characters in display strings (GitHub #998, issue #990).

- `oce-registry` reads bounded canonical library indexes, resolves stamped provenance
  and verifies downloaded bundles by re-emitting and replaying their graphs and mutants
  on the running engine (GitHub #991, issue #989).

### CLI

- `oce fetch` retrieves a library bundle at one commit, verifies its provenance,
  file digests and replay evidence, and publishes it without replacing an existing
  directory (GitHub #998, issue #990).

- `oce replay` runs CSV observations through a CXF, text or wire subject and prints a
  per-tick JSON trace or the canonical replay bytes, including diagnostics and refused
  frames (GitHub #987, issue #961).

### CI

- The nightly library canary validates the generated root `registry.json` with
  `oce-registry` and checks its stamps against engine ids and stored receipts
  without parsing cards (GitHub #997, issue #996).
- The nightly and manually dispatched release workflow replays the library's development
  tip. Development runs report drift in one issue for the library's next engine pin
  advance (GitHub #995, issue #516).

- The root MIT and Apache licence files now run the docs checks and carry Justin Scott's
  contact address. Pre-push skips clippy only for known ranges confined to root Markdown
  and licence files or the documentation and automation directories listed in `CONTRIBUTING.md`.
  The default-no-db check still runs (GitHub #986, issue #985).

- The Windows workspace suite in the merge and release gates now has 30 minutes to finish
  on slow hosted runners. A single hung test still terminates at 120 seconds, and other
  platforms keep their 15-minute suite limit (GitHub #982, issue #979).

## 0.9.0

Prepared 2026-12-10 on `development`; the release date is the date the `v0.9.0` tag is cut from
`main`. Every workspace member is 0.9.0, since GitHub #954 (issue #949). Nothing is published to
crates.io.

0.9.0 settles the public API before the WebAssembly and Python bindings and the reference host
wrap it (tracking issue #935). **For a host upgrading from 0.8.0:**

- **Recompile blobs from source and start a fresh run.** The decoder refuses a 0.8.0 blob and
  restore refuses a 0.8.0 snapshot with `EngineVersionMismatch`. The [upgrade tests](crates/oce-api/tests/engine_0_8_0_artefacts.rs)
  pin both refusals against artefacts from the tag. Format revisions stay at 1 (GitHub #954, issue #949).
- **Migrate stored port paths and CXF documents.** OBC §8.6 gives vector and matrix elements
  one-based names: `sum.u1` becomes `sum.u_1`, `rep.y1_2` becomes `rep.y_1_2`. A declared
  scalar like `add.u1` keeps its name. Misnamed ports no longer bind by position (GitHub #960, issue #528).
- **Handle a refused frame.** `Engine::new()` and `Engine::default()` use Checked execution:
  a live non-finite result refuses the attempted frame without committing its state or warnings.
  Correct the input and retry from the last accepted frame. To run the reference equations,
  construct `Engine::with_execution_mode(ExecutionMode::Reference)` (GitHub #968, issue #653).
  Non-finite boundary inputs are refused by default in either mode; propagating one through
  the equations requires both Reference and `NonFiniteInputPolicy::Admit` (GitHub #943, issue #363).
- **Match warnings by cause.** A runtime warning carries a stable code and an executable-local
  block index; a host with the source map can also resolve the instance IRI (GitHub #965, issue #523).
  In vectors, every diagnostic expectation must now state `code` beside the block class. Narrow
  the match with `instance_path` or `message` if needed; the index is evidence for this build,
  not a selector across builds (GitHub #969, issue #523).
- **Treat diagnostic text as display text.** The reader, validator and exporter truncate
  identifiers to 512 bytes and free text to 64, including the ellipsis, *before* escaping.
  Lookup uses the full identity. Replace `oce_diag::excerpt` with `identifier_excerpt` or
  `reader_text_excerpt` as appropriate (GitHub #950, issue #915; GitHub #966, issue #958).
- **Use constructors for caller-built records.** For example, use `InputDefinition::new` and
  `ValidationError::from_diagnostics`. Read engine-produced records through their fields; add
  `..` to non-exhaustive struct patterns and a wildcard when matching an open enum. The Facade,
  Storage port, Semantics, CXF import and Execution core entries below name the affected types
  (GitHub #972, #973, #974 and #976; issue #367).

The engine now refuses a wire into a frame-driven input and conflicting port claims at nested
boundaries. A frame interrupted by a panic taints the driver until recovery. In Reference
execution `VariablePulse` now follows the source cycle-end comparison for non-finite duty.
The [product contract](docs/product-contract.md) moved from document revision 31 to 35. The
divergence register is byte-identical to `v0.8.0`: 17 entries, 11 open and six resolved.

**Goldens since `v0.8.0`:** all 46 G36 whole-sequence traces and all 431 Tier-A provenance
records are byte-identical, as is the entire `tools/golden-gen/goldens` tree. Outside that
tree, the 46 G36 blobs changed only in their engine-version byte and checksum. The version
bump also re-blessed all 46 blob summaries and all 20 pre-existing receipts: each receipt's
`engine_version` and `receipt_id` changed (GitHub #954, issue #949).

The native determinism and blob round-trip checks cover the 46 G36 fixtures plus `stage_holds`.
The 47 content IDs in [`pin.tsv`](crates/oce-api/tests/fixtures/content_id/pin.tsv) cover the
46 G36 fixtures plus `member_list_interface`. Every ID stayed the same; the §8.6 rename changed
port inventories and exports. Replay traces gained an execution-mode byte. The later warning
changes re-blessed warning-bearing replay and receipt goldens to record the warning's identity.

### Release

- **0.9.0 close-out** (GitHub #978, issue #935). The changelog, README and roadmap name the
  release; this PR changes no version or golden. Of the 31 first-parent merges since `v0.8.0`,
  26 already had changelog entries. Four design notes preceded the entries for their
  implementations: port names (GitHub #939, issue #528), warning codes (GitHub #940, issue #523),
  Checked execution (GitHub #938, issue #653), and conditional declarations and port bounds
  (GitHub #941, issues #486 and #487). The v0.8.0 sync-back (GitHub #932, issue #928) had
  identical trees on both sides. Seven existing entries were reworded for this release:
  - **#954** moved here from below Semantics and now says the version bump itself left layout
    and execution unchanged, distinguishing it from the later API changes.
  - **#963** now describes how its measurements informed the Checked default, since #968
    shipped the switch the entry described as pending.
  - **#959** says hosts can select Checked, because “opt into” no longer describes the facade
    default after #968.
  - **#956, #951 and #946** now describe retryable frames, live-state checks and algebraic
    detection as steps toward Checked execution. Their interim descriptions of the mode as
    internal and execution as unchanged no longer apply after #968.
  - **#937** adds `issue #363` to its #943 citation and scopes the non-finite `VariablePulse`
    result to Reference, because Checked refuses the frame instead.
- The workspace bump changed no layout or execution behaviour. Blobs and state snapshots from
  release 0.8.0 are refused with `EngineVersionMismatch`; format revisions stay at 1
  (GitHub #954, issue #949).

### Storage port

- **Breaking:** Out-of-tree adapters must use named constructors instead of struct literals for
  `PointSample`, `PointWrite`, `EquipmentDto`, `RelationDto`, `SemanticPayloadDto`, `PointListRow`,
  `RetrievalHit` and `TemplatePointReq`; fields remain public and struct patterns need `..`.
  `PointListRow::new` requires the commissioned hardwired flag and trend interval; only the
  controlled device and description are optional. Exhaustive matches on `ElementKind`,
  `PointStatus`, `RelationKind` and `SemanticQuery` now
  require a wildcard. `Durability` remains exhaustive and adapters can still mint `PointHandle`s.
  The serialized forms are unchanged (GitHub #973, issue #367).

### Diagnostics

- Validator and CXF export findings now use the reader’s limits: 512 bytes for identifiers
  and 64 for free text, including `…` and before escaping. Each list charges the displayed
  message and subject; its closing error repeats the displayed subject. `oce_diag::excerpt`
  was removed; use `identifier_excerpt` for identifiers or `reader_text_excerpt` for free
  text (GitHub #966, issue #958).

### Authoring

- **Breaking:** Authoring text and wire endpoints, `class_ports` and `oce diff` now use the
  declared element spelling (`sum.u_1`); a literal scalar such as `add.u1` keeps its name
  (GitHub #960, issue #528).
- Leaf blocks and root inputs and outputs can carry an `@if` guard. Import, wire and text
  preserve inactive alternatives, their connections and the local root qualifier; the engine
  evaluates the guards at load. Authoring diffs report root renames using the same qualified
  names as loaded CXF diffs (GitHub #955, issue #487).
- `port block.port` carries numeric `min` and `max` on configured block inputs and outputs.
  **Breaking authoring change:** `port` is now reserved. A sequence, parameter, boundary or
  block previously named `port` must be renamed.
  With conditional declarations, 40 of 46 G36 documents now round-trip through both author
  forms with their original content IDs. The revision-1 wire shape requires `root_prefix`,
  `guard` and block `ports`; previous-shape documents are refused (GitHub #955, issue #486).

### Semantics

- **Breaking:** Match `PointKey` with a fallback. Obtain `EffectivePoint` and
  `ResolvedSemantics` from the resolver, and use the existing `TrendSpec` construction paths;
  exhaustive field patterns on these records now need `..` (GitHub #976, issue #367).

### Verification

- Match diagnostic instants one-to-one by class and stable warning code, with optional exact
  instance path and message. Pairing honors specificity, declaration order and emission order
  under a run-wide work limit. Vector and commissioning receipts retain warning identity;
  a code-less expectation must be migrated. An explicitly empty instance path is refused
  with `empty-name`. (GitHub #969, issue #523)

- The [checked-execution measurements](docs/benchmarks.md#checked-and-reference-execution)
  record the cost of retryable numeric refusal and informed the decision to make Checked the
  host-facade default (GitHub #963, issue #653).
- The composite contract now includes loader fixtures for conditional drivers, consumers and
  root ports, including both bindings of multiply driven targets (GitHub #952, issue #487).
- The native blob comparison and native/Wasm round trip now cover 47 fixtures: the 46 G36 catalog
  fixtures plus `stage_holds`, which exercises both on-grid and off-grid `CDL.Integers.Stage` holds.
  One recording contains 47 blobs and 47 traces (GitHub #944, issue #903).

### CXF import

- **Breaking:** `ValidationReport` is non-exhaustive. Read its public fields and use `..` in
  field patterns. The editable CXF wire tree still supports literals (GitHub #976, issue #367).
- **Breaking:** CXF import and export use OBC §8.6 names for vector and matrix elements:
  `sum.u_1` is the first vector input and `rep.y_1_2` is matrix row 1, column 2
  (GitHub #960, issue #528).
- **Breaking:** CXF import refuses misnamed ports on every class with `port-name-mismatch`.
  The positional fallback is gone; an `in{k}` or `out{k}` marker binds only on its own side
  at its own index (GitHub #960, issue #528).
- **Breaking:** CXF import refuses ports and parameters that share a local name in the
  flattened instance namespace with `array-flatten-collision`, even when their full `@id`s
  differ (GitHub #960, issue #528).
- Refuse conflicting active declarations on an inactive port at a nested boundary, including
  when the root and a nested composite list the same port in the same direction. Report one
  `malformed-document` on the port, except when the root declares it both ways and it has an
  active peer: that port keeps its single `direction-mismatch` (GitHub #957, issue #953).
- Refuse conflicting active owners of an inactive port connected to a nested boundary. Refuse
  a pruned interior port declared both ways only if counting it as a dropped driver of a disabled
  output changes the decision for a same-composite input. A live outside driver of the input
  preserves the pass-through. Both refusals name the conflicting port as `malformed-document`
  (GitHub #947, issue #912).
- Reader and resolver diagnostics escape authored text. Subjects and identifiers (node and
  connector IRIs, enum type IRIs, qualified enum references, class paths, instance and parameter
  names) fit 512 bytes before escaping; literals, labels, unqualified member text, literal units and
  other free text fit 64. Both limits include the ellipsis when text is cut. Lookup still uses
  the complete identity. A warning-only document previously refused solely because its diagnostic
  text exceeded 8 MiB now loads when all its bounded warnings fit. The budget charges the
  displayed (escaped) message and subject; escape growth on hostile text can close the
  list and refuse the load with `resource-limit-exceeded`. Full IRI property keys use the
  identifier limit. The public helpers are `oce_diag::{IDENTIFIER_BYTES, identifier_excerpt,
  reader_text_excerpt, quoted_identifier}`, `oce_diag::DiagnosticList::with_displayed_subjects`
  and `oce_expr::parse_with_excerpts` (GitHub #950, issue #915).

### Execution core

- **Breaking:** Block, graph and model inspection records are non-exhaustive; use `..` in
  field patterns and a fallback when matching open vocabularies. Use `BlockSignature::new`,
  `ResolvedBlockSignature::new` or `from_static`, `numeric::Fault::new`, `StateSlot::new` and
  `EnumDescriptor::new` for caller-built descriptors. Construct `DomainKey` with `new` and
  read it with `as_str`; its serialized form remains a string (GitHub #976, issue #367).
- Runtime warnings identify the emitting block by executable-local index and stable cause code.
  Named and slot frames resolve the optional authored IRI from the emitting model. Exact replay
  compares the index and code; historical traces retain both and the resolved path. Warning-bearing
  replay records have different bytes and therefore different content IDs; `Trace::canonical_bytes()`
  also changes for warning rows. The signatures of `Diagnostics::warn` and `Ctx::warn` and the public
  fields of `AssertEvent` and `DiagnosticRow` change. Authored Assert messages, warning order and
  blob bytes are unchanged (GitHub #965, issue #523).

- Hosts can select Checked with `Engine::with_execution_mode` or the blob `CheckedExecutable`.
  A numeric refusal identifies the first live non-finite value and
  preserves the last accepted frame for capture or retry. Checked loads and rebuilds reserve
  candidate state and per-model warning storage before installation. Replay traces record
  the loaded mode; inserting one mode byte changes the four canonical traces and their
  digests (GitHub #959, issue #653).

- Numeric refusal in the internal checked driver leaves the accepted frame intact and drops
  its buffered warnings, so the frame can be corrected and retried. The extra connector and
  word arrays are reserved by the internal checked loader. This preceded the public mode
  (GitHub #956, issue #653).
- Internal non-finite detection now covers seeded state, persisted connectors and occupied
  history at continuation entry and restore, and live state writes in the update pass. Tests
  pin the existing property that `PIDWithReset` retains its derivative history across reset
  (GitHub #951, issue #653).
- The evaluator can detect the first live non-finite Real in algebraic arithmetic,
  source seeding and scheduled outputs. This was the first part of Checked execution
  (GitHub #946, issue #653).
- `oce-validate` now reports `single-assignment` when a connection drives a declared external
  input in a host-built graph. Previously the wire silently displaced the frame's value
  (GitHub #936, issue #476).
- Under the default `Refuse` policy (GitHub #943, issue #363), an external non-finite duty ratio
  is refused before `CDL.Logical.VariablePulse` runs. In Reference, a non-finite `u` produced
  inside the graph or admitted by a host that selects `Admit` now reads as in `VariablePulse.mo`: `+inf` is
  true for a finite positive adjusted period and a finite cycle index; `-inf` and NaN are
  false. An overflowed period or index reads false for every duty. The minimum hold still
  applies (GitHub #937, issue #921).

### Facade

- **Breaking:** Construct `InputDefinition` with `new(path, value_type, min, max)`,
  `ValidationError` with `from_diagnostics`, and `Diagnostic` with its existing constructors.
  Out-of-tree struct literals no longer compile; fields remain readable, and exhaustive field
  patterns such as `ValidationError { diagnostics, .. }` need the `..`. Exhaustive matches on
  `ReplayError`, `CompatibilityMismatch`, `DiagnosticStage`, `DiagnosticSubject`, `ContractDomain`,
  `IoClass`, `PhysicalKind`, `RunMode`, `ReplayExactness` and `AssertLevel` now need a wildcard.
  `AssertLevel` encodes and decodes its existing `Warning` tag (`0`) and spelling (`"warning"`);
  replay and receipt bytes are unchanged (GitHub #974, issue #367).
- **Breaking:** The `oce-api` records `ClassPort`, `ClassPorts`, `AssertEvent`, `PointInfo`,
  `TrendCfg`, `ParamAttrs`, `IoSummary`, `CatalogEntry`, `CatalogPort`, `CatalogParamDefault`,
  `ClassMetadata`, `ClassParameter` and `ContractDescriptor`, the `CatalogPortNaming` enum,
  and the `oce-blocks` records `ResolvedPort` and `ResolvedPorts` are now `#[non_exhaustive]`.
  Out-of-tree struct literals no longer compile; exhaustive field patterns need `..` and
  exhaustive matches on `CatalogPortNaming` need a wildcard. All fields remain readable
  (GitHub #972, issue #367).
- **Breaking:** `Engine::new()` and `Engine::default()` use Checked execution. A plain host
  may now refuse frames, restores or loads that previously ran. Hosts that need the old
  equations must select `Engine::with_execution_mode(ExecutionMode::Reference)` before loading.
  Under Checked, `NonFiniteInputPolicy::Admit` moves the refusal of an otherwise admissible
  NaN or infinity from `InputNonFinite` to a `NumericFault` with origin `BoundaryInput { slot }`.
  To propagate it through the equations, select both `Admit` and Reference. Production
  firmware continues to use the Reference blob executable. The default engine reserves about
  twice the state arena plus warning storage and pays for an O(state) copy and numeric checks
  on each attempted frame ([benchmarks](docs/benchmarks.md#checked-and-reference-execution)).
  `oce id`, `check`, `diff`, authoring stage 2 (`validate` and `emit`), and `verify` use
  Reference; success there does not establish that a Checked host can load the document
  (GitHub #968, issue #653).
- **Breaking:** Facade point paths follow the migrated document's connector IRIs. Hosts
  storing a path such as `sum.u1` for a vector input must update it to `sum.u_1`
  (GitHub #960, issue #528).
- **Breaking for struct literals and exhaustive field patterns:** `ClassPort` and `ResolvedPort`
  now expose `connector` and `rank`. The API also adds `oce_blocks::ports_for_signature`,
  `ResolvedPortsError::NameCollision`, `ClassPortsError::NameCollision` and the
  `oce_api::quoted_identifier` re-export (GitHub #960, issue #528).
- After a frame unwinds during staging or evaluation, frames, `get_output`, `watch` and state
  capture refuse with `FrameTainted`. Reload or restore known-good state; blob targets require
  a fresh decode (GitHub #945, issue #371).

- Frame admission now refuses NaN and infinite Real inputs by default on the facade and on
  blob targets. The host chooses a finite replacement or holds the frame. Select `Admit`
  explicitly to pass non-finite values to unbounded inputs (GitHub #943, issue #363).

- `CompiledBlob::content_id` is now a `ContentId`. Every successful facade compilation returns
  the ID it writes in the blob header; callers inspecting arbitrary blob bytes still receive an
  `Option<ContentId>`. The blob and snapshot formats are unchanged (GitHub #948, issue #845).

## 0.8.0

Prepared 2026-12-08 on `development`; the release date is the date the `v0.8.0` tag is cut from
`main`. Every workspace member is 0.8.0, since GitHub #926 (issue #923). Nothing is published to
crates.io.

0.8.0 is the interim clock-tolerance release after 0.7.0 (tracking issue #928, owner decision of
2026-12-08). For a reader coming from 0.7.0: recompile a compiled-schedule blob from its source
and start a fresh run. The stored periodic sample index changes meaning;
a blob or a state snapshot written by 0.7.0 is refused with `EngineVersionMismatch`, which
`crates/oce-api/tests/engine_0_7_0_artefacts.rs` pins on one blob and one snapshot from tag
`v0.7.0` (GitHub #926, issue #923). Three timing decisions change: `Sources.Pulse` and
`VariablePulse` open and close their cycle window even when a frame rounds just short of an edge
(GitHub #920, issue #910); `Reals.MovingAverage` measures from the start of its first window
and switches to the full-window divisor on the frame that ends it (GitHub #927, issue #909);
and `SampleTrigger` and the sampled `Discrete` classes judge each sample against a tolerance
in clock units at its boundary, so a large model time does not by itself put the sample a frame
late. Restore checks the same index and accepts the start origin a `Discrete` class itself wrote
(GitHub #929, issue #919). These rules do not correct drift on a host clock that adds its step
(`t += dt`). The host must supply a clock that can resolve the sample boundaries; within the
arithmetic error band at a tolerance edge either decision is permitted, and outside the
[resolvable domain](docs/design/periodic-sample-index.md) the sampling frame is not guaranteed.
No divergence opened or closed: GitHub #929 updated only the first-frame note on the already
resolved `DVG-000014`; the register still holds seventeen entries, eleven open and six resolved.
The engine and `tools/golden-gen` raised their `serde_json` floor to 1.0.157 for RUSTSEC-2026-0649,
-0650 and -0659, including for hosts that resolve their own dependencies (GitHub #925, issue
#922). The product contract is at document revision 31 (GitHub #924, issues #538 and #707).
Since `v0.7.0` only GitHub #920 changed `tools/golden-gen/goldens`:
one existing `Logical.Sources.Pulse` row at `t = -1.0` fell from 1 to 0 in both `y.csv` and
`reference.csv`; the two pulse classes' `y.prov.json` records describe the new rule; and each
class gained a `unix_time` case (`reference.csv`, `y.csv` and `y.prov.json`), with the new CSVs
listed in `MANIFEST.txt`. The census is 431 Tier-A provenance records; none of the 46
whole-sequence fixture traces changed. Neither the moving-average fix (GitHub #927) nor the
periodic-index fix (GitHub #929) moved an existing golden. Outside `tools/golden-gen/goldens`,
GitHub #926 re-blessed the version-bearing fixtures, including the compiled blobs, their summaries
and the receipt ids; only the engine-version line of the content-id pin moved.

### Release

- **0.8.0 closeout** (GitHub #930, issue #928). No version moves in this change: `development`
  has carried 0.8.0 since GitHub #926 (issue #923), and nothing is re-blessed. The changelog's
  unreleased section becomes this one; the README and roadmap name the release, and
  [CI and the gate](docs/ci-and-the-gate.md#cutting-a-release) records how the tag gets its
  GitHub Release. The pulse-window entry cited the issue as `GitHub #910` and now names the
  pull request beside it (GitHub #920, issue #910). The v0.7.0 sync-back merge (GitHub #918)
  carried no change. No catalog, contract-schema, state-format, execution-ABI, blob-format,
  replay-format, vector-format or receipt-format revision changes; every one stays at 1.
- **The workspace is 0.8.0, and a blob or a snapshot release 0.7.0 wrote is refused** (GitHub
  #926, issue #923). Standing rule 10: the sample-index change of issue #919 changes what a
  sampled class's stored index means while every revision stays at 1, so the engine version is
  what separates the two, and it moves first, on its own. A compiled-schedule blob or a state
  snapshot whose header says 0.7.0 is refused with `EngineVersionMismatch`, on `BlobError` and
  on `EngineStateError` (the host's restore path leaves the target untouched).
  `tests/engine_0_7_0_artefacts.rs` keeps one of each from tag `v0.7.0`, never re-blessed. The
  version-bearing pins move for the version alone; no behaviour, layout, content id or
  numerical golden changes.

### Block library

- **`Reals.MovingAverage` divides by `delta` from the first full-window frame** (GitHub #927,
  issue #909; owner ruling of 2026-12-08; design note `docs/design/dwell-expiry-tolerance.md`
  §4.2.2). The switch from warm-up compared `t >= t_start + delta` exactly, so at a frame step
  that is not a power of two (0.1, 0.2, 0.3, 1/3 s) a frame the clock rounds a unit short of the
  window's end kept the warm-up divisor one frame too long: 1,719 late switches in a sweep of
  18,048 starts, up to about 1 % on that frame (0.990099… for 0.999… at `delta` = 0.1 s). It
  now switches when `(t - t_start)/delta + tol >= 1`, with
  `tol = min(1e-9 + 4 ulp(max(|t|, |t_start|))/delta, 1/4)`, which never shrinks as time moves
  forward, so the switch stays one-way like the source's `mode = true`. A host that accumulates
  its clock (`t += dt`) is not covered, as for the dwell rule: there a window of a few seconds or
  more can still switch a frame late. History interpolation, the checkpoint ring and saved state
  are unchanged; no golden moves.

- **`SampleTrigger` and the sampled `Discrete` classes fire on the frame they name at large
  model times** (GitHub #929, issue #919; owner rulings of 2026-12-08; design note
  `docs/design/periodic-sample-index.md`). Their sample index had a tolerance of `1e-9` of a
  period and no term in clock units, so from about 3e7 s (a year in UNIX seconds) at a frame step
  that is not a power of two a frame the clock rounds short of a sample instant sampled a frame
  late: up to 80,000 wrong firings in 100,000 frames (`Sampler`, 0.3 s frames, 0.6 s period).
  `SampleTrigger`, `Sampler`, `ZeroOrderHold`, `FirstOrderHold` and `UnitDelay` now share one
  decision: the early window of boundary `b_k = anchor + k * period` is
  `min(1e-9 + 4 ulp(max(|b_k|, |anchor|))/period, 1/4)` cells, evaluated at the boundary
  so the index never moves backward. The anchor is the folded phase or the `Discrete` classes'
  six-decimal origin, which stays. The index, both first-frame gates and snapshot validation use
  it. Before implementation, experimental copies of the five classes matched the reference on
  all 636.1 million regular frames across three host clocks. The committed tests check the
  production code against shared boundary cases, cadence sweeps, the arithmetic error bound
  and snapshot continuation. Within that bound at a tolerance edge either decision is allowed,
  deterministically. The resolvable domain is a host obligation
  ([host responsibilities](docs/host-responsibilities.md)); outside it the engine guarantees no
  panic, a monotone index, no self-refused state and restore equal to uninterrupted execution.
  Restore now accepts the origin a `Discrete` class wrote at `start = -2^50`,
  `samplePeriod = 0.3`, fixing a pre-existing self-refusal. The stored index changes meaning, which
  is why the workspace is 0.8.0 and a 0.7.0 snapshot is refused (GitHub #926). State layouts and
  every existing golden row are unchanged.

- **`Sources.Pulse` and `VariablePulse`'s cycle window open and close at the frame they name**
  (GitHub #920, issue #910; owner rulings of 2026-12-06; design note `docs/design/dwell-expiry-tolerance.md`,
  section 4.2.1). Both are a pulse train on a lattice of cells `anchor + k * period`, true for
  the first `width` (`u` for `VariablePulse`) of each, the anchor `round(mod(shift, period), 6)`
  for `Sources.Pulse` and the cycle anchor `t0` for `VariablePulse`. Their predicates compared
  the frame time raw against cell edges rounded to six decimals, so at a frame period that is
  not a power of two (0.1 s, 0.3 s, 1/3 s) a frame a rounding short of an edge read **a frame
  late**: frame 6 of a 0.3 s clock, `1.7999999999999998`, read false for a 0.6 s pulse whose
  fourth cell starts at 1.8 s, and in a float-exact port 11.6 million of 494.4 million
  `Sources.Pulse` frames from starts at or above zero read wrong. Both now ask one helper: with
  `tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)` and
  `x = (t - anchor) / period + tol`, true when `x - floor(x) < width`. The `1e-9` is the
  periodic family's index tolerance; alone it misread 33.9 million of the 957.2 million frames
  the same port measured at 0.1, 0.2, 0.3 and 1/3 s from starts between -1.7e9 and 1.7e9 s, all
  of them at large magnitudes, and with four units of the clock (the dwell rule's term) none is
  wrong on clocks whose instants are the nearest `f64`, `t0 + k * dt` or `k * dt`. The cap keeps a frame
  exactly on a start true and one exactly on a fall false however narrow either stretch, down to
  a few units of the quotient. **What changes for a model:** an edge a frame reaches a rounding
  short takes effect at that frame, and a frame up to `1e-9 * period + 4 * ulp(max(|t|, |anchor|))`
  before an edge counts as on it (9.5e-7 s at 1.7e9 s). **One golden row moved**, by owner
  ruling: `tools/golden-gen/goldens/CDL/Logical/Sources/Pulse/y.csv` and `reference.csv` (width
  0.2, period 2, shift 0.6) now read `y = 0` at `t = -1.0`, the exclusive fall of the cell
  `[-1.4, -1.0)`; they read 1 because the source's `t1 = -1.4 + 0.4` is `-0.9999999999999999`
  in `f64`, and the source's arithmetic in `f64` gives 1 at that instant (inferred from the
  arithmetic, not run in a Modelica tool; the engine's fall leads it by 1.1e-16 s, inside the
  tolerance). The unit test `source_boundaries_are_rising_inclusive_and_falling_exclusive` moved
  with it. By the owner's further rulings, **two provenance records** state the new rule beside
  the Modelica source they name (the `reference_rule` of `CDL/Logical/Sources/Pulse/y.prov.json`
  and `CDL/Logical/VariablePulse/y.prov.json`, no data row), and **two goldens are added** that
  pin the clock-unit term: `CDL/Logical/Sources/Pulse/unix_time` (0.3 s frames) and
  `CDL/Logical/VariablePulse/unix_time` (0.4 s frames), from 1767225600 s (2026-01-01 on a
  Unix-time clock), with 10 of 30 and 2 of 21 frames that the `1e-9` term alone reads wrong.
  The Tier-A census is 431 provenance records; every other data row and fixture is
  byte-identical. `VariablePulse` no longer rounds each cycle start
  `k * period` to six decimals as `VariablePulse.mo` does, so with a period that is not a whole
  number of microseconds (1/3 s) a cycle starts up to 5e-7 s from the source's start. The guards
  are unchanged (`Sources.Pulse` true at width 1; `VariablePulse` false at `u <= 0`, true at
  `u >= 1`; a time or parameter that is not finite as before, an adjusted period that a
  minimum hold above about 8.9e307 s overflows to `+inf` included), `VariablePulse`'s minimum hold
  keeps the dwell rule, no state layout changes and there is no version bump. A host clock that
  adds its period still drifts past the tolerance (at 0.1 s frames from zero, after about
  1535 s). The periodic family (`SampleTrigger`, the sampled `Discrete` classes) keeps its own
  rule; its limit at large `|t|` is issue #919. The golden generator's `Sources.Pulse`,
  `VariablePulse` and cooling-only controller oracles call its own copy of the rule, bound to the
  engine's by a shared case table (`tools/golden-gen/pulse_lattice_cases.txt`); the execution
  profile has a new section, "Pulse lattice", and `docs/host-responsibilities.md` a paragraph.

### Documentation

- **The guides describe the engine as it is** (GitHub #924, issues #538 and #707). The facade and
  frame guides describe complete-frame execution and revision-1 descriptors without migration
  voice; the content-id guide documents the two-column pin of current ids; the product contract
  is at document revision 31. The strict vector and authoring wire reader docs say that a line
  feed in a string must be escaped: a raw one is refused as `control-character`.

### Verification

- **The engine and `tools/golden-gen` now require `serde_json` 1.0.157 or later** (GitHub #925,
  issue #922). Both lockfiles move from 1.0.150 to 1.0.157 for RUSTSEC-2026-0649, -0650 and
  -0659. No in-repo build reached the affected paths. A downstream host that enabled `raw_value`
  through another dependency could abort when reading back or writing an unmodeled CXF value
  (`JsonText::to_value`, its `Serialize` and its `Debug` re-parse the held text); the manifest floor
  protects hosts that resolve their own dependencies. New tests hold RUSTSEC-2026-0650's own
  400-layer reproducer (1.7 MB; it aborts serde_json 1.0.150 built with `raw_value`, and 1.0.157
  refuses it) as inert node data that reads back, writes to a fixpoint and leaves the model
  export unchanged, and check that a private token map round-trips byte for byte and leaves the
  facade's content ID unchanged.

## 0.7.0

Prepared 2026-12-04 on `development`; the release date is the date the `v0.7.0` tag is cut from
`main`. Every workspace member is 0.7.0, since GitHub #889 (issue #835). Nothing is published to
crates.io.

0.7.0 is the interim release between milestone M3 and the next two, M3b and the pre-publish API pass
(tracking issue #877, owner decision of 2026-12-02): correctness fixes found by running classes
against OpenModelica, and hardening of the CXF reader. For a reader coming from 0.6.0: a
compiled-schedule blob or a state snapshot written by 0.6.0 is refused with `EngineVersionMismatch`
(GitHub #889, issue #835), which `crates/oce-api/tests/engine_0_6_0_artefacts.rs` pins on a blob and
two snapshots captured on tag `v0.6.0` and never re-blessed; there is no importer, so recompile the
blob from its source, and start the run again or `resume`. Three behaviours change: `SampleTrigger`
fires its instants before `t = 0` (GitHub #889, issue #835; `DVG-000014` resolved); `Integers.Stage`
stores the state its own equations settle to, so a hold of one frame follows its input (GitHub #891,
issue #874; `DVG-000015` resolved); and the eight dwell-time classes expire a dwell within a
rounding tolerance of its end, where on a frame clock whose period is not a power of two 28% of the
measured expiries came a frame late (GitHub #913, issue #883; `DVG-000017` resolved); 2,982 of
2,987,562 measured expiries are still a frame late, every one a 600-frame dwell on a clock that adds
0.1 s from 1.7e9 s, whose rate error the rule does not cover. `Stage` at a hold off the frame grid
is an accepted limit, `DVG-000016` (GitHub #893); a `Stage` with `holdDuration = 0` loads with a
warning, advice in the authoring layer (GitHub #895, issue #879); and a restore refuses a `Stage`
state the block cannot have written (GitHub #896, issue #892). The divergence register holds
seventeen entries: eleven open (ten accepted limits and `DVG-000013`) and six resolved. The
costliest CXF document a search found at the 8 MiB admission reads at about 186 MB, under the
owner's 200 MB target, where the costliest found at 0.6.0 read at about 413 MB (GitHub #873, #882;
issues #864, #875); these are the largest peaks found, not a proven bound (issue #886). A document
author meets these refusals, each new in 0.7.0: a member written twice in any object, at any depth
and under any spelling of its key (GitHub #897, #900; issues #890, #899) and a `@context` map that
binds one term twice (GitHub #900, issue #898), both refused by the parse; a term bound to a
different IRI in a later map of a `@context` list, refused by the import as `non-subset-construct`
while `parse_document` still reads it (GitHub #914, issue #902); a `unit`, `quantity` or
`displayUnit` that repeats `@value`, `@type` or `@id` on a node that also writes a key by its IRI
(GitHub #882, issue #875); a disabled output of a nested composite when a disabled node connected to
it has a side the importer cannot tell (GitHub #905, issue #866); and a nested composite port where
it meets a port two disabled blocks list, with a disabled nested input held to the same rule for
sides the importer cannot tell (GitHub #911, issue #907). A Rust embedder of `oce-cxf` meets three
breaking type changes: `CxfValue::Typed` holds a boxed `TypedLiteral` (GitHub #873), and a node's
four optional strings are boxed and every value no field models is held as `JsonText` and
`JsonMembers` (GitHub #882). The workspace keeps 19 members, 10 publishable and nine private. Since
`v0.6.0` no existing golden of the fixture and Tier-A provenance goldens
(`tools/golden-gen/goldens`) changed and none of the 46 whole-sequence Tier-2 traces moved: 21
golden files were added, two `SampleTrigger` negative-start cases (GitHub #889) and five `Stage`
cases (GitHub #891), and `MANIFEST.txt` lists them, so the census is 429 provenance records. The
bump re-blessed the version bytes of every version-bearing fixture, and the class signature hash of
`SampleTrigger` moved the content ids, blobs, blob summaries and frame-state digests of the three
G36 fixtures that hold one, whose outputs did not move (GitHub #889).

### Release

- **0.7.0 closeout** (GitHub #916, issue #877). No version moves in this change: `development`
  has carried 0.7.0 since GitHub #889 (issue #835), so every workspace member, the internal
  path+version table, `Cargo.lock`, the descriptor's `oce-api-version:0.7.0`, the content-id
  pin's engine-version line, the blob and snapshot headers and every version-bearing golden
  already name it, and nothing is re-blessed. The changelog's unreleased section becomes this
  one. Two references cited an issue as `GitHub #N` and now name the pull request beside it:
  the published evidence links' `(GitHub #871)` is `(GitHub #906, issue #871)`, and the
  compact-IRI refusal's `(GitHub #591)` in the `@context` list entry is `(GitHub #613, issue
  #591)`; a missing blank line before `### Verification` is restored. Four pull requests carried
  no entry of their own: GitHub #868, #881 and #908, the design notes for `SampleTrigger` before
  `t = 0` (issue #835), `Stage`'s settled state (issue #874) and the dwell-expiry tolerance
  (issue #883), whose builds have entries of their own, and the v0.6.0 sync-back merge GitHub
  #876, which carried no change. No catalog,
  contract-schema, state-format, execution-ABI, blob-format, replay-format, vector-format or
  receipt-format revision changes; every one stays at 1.
- **The workspace is 0.7.0, and a blob or a snapshot release 0.6.0 wrote is refused** (GitHub
  #889, issue #835). Standing rule 10: the `SampleTrigger` change below moves a class's state
  layout while every revision stays at 1, so the engine version is what separates the two. A
  compiled-schedule blob or a state snapshot whose header says 0.6.0 is refused with
  `EngineVersionMismatch`, on `BlobError` (`decode`, `Executable::from_blob`, `inspect_blob`)
  and on `EngineStateError` (`from_bytes` and the host's restore path, which leaves the target
  untouched). `tests/engine_0_6_0_artefacts.rs` keeps one of each, never re-blessed: the
  `trim_and_respond_have_hol_false` blob as tag `v0.6.0` holds it, and a snapshot of a model
  with a `SampleTrigger` captured on that tag. With only the version rewritten, the blob is
  refused one check later with `ClassSignatureMismatch` and the snapshot with
  `IncompatibleExecution`. There is no importer: recompile the blob from its source, and start
  the run again or `resume`. The version bytes of all 46 blob goldens, the receipts and every
  other fixture that records the engine version were re-blessed; the sum of the 46 blob lengths
  is unchanged at 123,098 bytes. No tag is cut by this change.

### Block library

- **A dwell expires within a rounding tolerance of its end, for the eight dwell-time classes**
  (GitHub #913, issue #883; design note `docs/design/dwell-expiry-tolerance.md`; owner rulings of
  2026-12-04). `Integers.Stage` (`holdDuration`), `Logical.Timer` and `TimerAccumulating` (the
  threshold `t`), `TrueDelay`, `TrueFalseHold`, `TrueHoldWithReset`, `Proof` (its four delays and
  its inner timer) and `VariablePulse` (the minimum hold) decided that a duration `d` had run
  with an exact `f64` comparison. On a frame clock whose period is not a power of two (0.1 s,
  0.3 s, 1/3 s) the frame a whole-frame duration names is often a rounding short of the computed
  end, and the class then answered **one frame late**: on 712,301 of 2,572,325 expiries (28%)
  measured for `Stage`, `Timer`, `TrueDelay` and `TrueFalseHold` at such periods from 0, 1e6 and
  1.7e9 s. All eight now decide it by one rule: expired when `value >= target`, or when
  `target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)`. Under it 2,982 of
  2,987,562 measured expiries are late, every one a 600-frame dwell on a clock that adds 0.1 s
  from 1.7e9 s, whose rate error the rule does not cover (`t0 + k * period` or the nearest `f64`
  to each instant has none late); none is early. **What changes for a model:** a dwell that
  ended a frame late on such a clock ends at the frame it names, and a duration authored to end
  up to the tolerance after a frame (1e-6 s for a 60 s dwell at UNIX epoch time) ends at that
  frame. On a clock whose instants are exact in `f64` (whole seconds, powers of two), with
  durations that are whole frames, nothing moves, and the 46 fixture goldens and 429 provenance
  goldens are byte-identical. No tolerance where `d` is zero, negative, NaN or infinite:
  `Stage` with `holdDuration = 0` latches as before. `Timer.y` and `TimerAccumulating.y` are
  emitted as computed. `TrueHoldWithReset` keeps `timer < duration` beside the rule, so a
  restored NaN timer still releases. No state layout changes and `state_contract_revision` stays
  1; `Stage`'s snapshot validator derives its stored condition by the rule, so a 0.7.0
  development snapshot taken inside the tolerance before `tNext` with the condition false is
  refused. No version bump: 0.7.0 is not tagged. Two documented limits on a clock below zero,
  where the unit shrinks toward zero: `Proof`'s inner timer needs frame steps of at least four
  units in the last place of the frame time, and `TimerAccumulating`'s `passed` can read true,
  false, true across a rising edge of `u` when the clock passes a power of two in between
  (accepted by the lead session, not an owner ruling). `Reals.MovingAverage` (issue #909) and
  `VariablePulse`'s cycle window and `Sources.Pulse` (issue #910) keep their exact comparisons.
  The golden generator's oracles take the same rule in their own arithmetic (22 call sites),
  each with a test on a 0.1 s clock that fails under the exact comparison. The accepted limit of
  `Stage` at a hold off the frame grid (`DVG-000016`) reads "never sooner than `holdDuration`,
  less the expiry tolerance", as does `oce-vocab`'s `holdDuration` pitfall note (shown by
  `oce catalog`), its last clause shortened to fit the note's 400 bytes; the execution profile
  has a new section, "Dwell expiry", and `docs/host-responsibilities.md` says what a host's
  clock owes.
- **`SampleTrigger` fires its instants before `t = 0`** (GitHub #889, issue #835; design note
  `docs/design/sample-trigger-negative-start.md`). The block's instants are the lattice
  `mod(shift, period) + k · period` for every integer `k`, as in the pinned `SampleTrigger.mo`.
  Before, its index was clamped at `-1`: a run that started at negative time fired nothing until
  `t = mod(shift, period)`, and a start on a negative instant did not fire at its first frame.
  **A run that starts at `t >= 0` emits what it emitted before**, at every frame, warnings
  included, with one exception the owner ruled on 2026-12-01: a first frame within
  `1e-9 · period` after an instant now fires (`period = 86400`, `shift = -5e-5` at `t = 0`;
  `shift = -1e-17`, whose phase equals the period), where the pinned source does not;
  `docs/execution-profile.md` states it. The block holds two state words in place of one: the
  last reached index, of any sign, and a flag word (`started`, `warned`). It keys its first
  frame on the `started` flag, not on the frame's initial mark, and the span warning compares
  without overflow across the whole `i64` range. A restored region must be exactly two words,
  carry no other flag bit, have `started` set and hold the index of the snapshot's time.
  What moved, and nothing else: the class signature hash of `SampleTrigger`; the content ids,
  blobs, blob summaries and frame-state digests of the three G36 fixtures that hold one
  (`multizone_vav_supply_fan`, `multizone_vav_supply_temperature`,
  `trim_and_respond_have_hol_false`), whose outputs at every frame did not move. Two Tier-A
  goldens are added (`CDL/Logical/Sources/SampleTrigger/negative_start` and
  `negative_start_coarse`, with `MANIFEST.txt`), so the census is 424 provenance records; no
  existing golden under `tools/golden-gen/goldens` changed a byte.
- **`Integers.Stage` stores its settled state, so a hold of one frame follows its input**
  (GitHub #891, issue #874; design note `docs/design/stage-settled-state.md`). In a frame where
  its `when` fires, the block now computes its two checks and its condition once more, against
  the thresholds and `tNext` it has just assigned, and stores those, as a Modelica tool's event
  iteration leaves them; the frame's emitted `y` is the first evaluation's, as before. There is
  no loop: two evaluations are the fixed point, and a third changes nothing. Before, it stored
  the firing evaluation's checks and condition, so once an event had fired a `holdDuration` up
  to the frame period behaved like 0. **Outputs change after an event**: a hold up to the frame
  period now follows `u` (`n = 2`, a 1 s hold on 1 s frames, `u` alternating across 0.5:
  0 1 2 1 2 1 2 2 1 1 1 2, where it gave 0 1 1 1 2 and then 2); a zero hold reaches the stage
  the tool reaches before it latches; and a sample in a hysteresis band right after an event is
  read from the side the checks settled on. A repeated timestamp with the same `u` now leaves
  all eight state words unchanged. The layout, `state_len` and `state_contract_revision` stay at
  what they were; words 4, 5 and 6 now hold the settled checks and condition, and a restore
  refuses with `InvalidBlockState` a region whose condition word is not
  `word 7 >= word 1 and (word 4 or not word 5)`. A snapshot release 0.6.0 wrote of a `Stage`
  after a firing frame is refused by its version, and stamped with this version by hand, by that
  equality (`tests/engine_0_6_0_artefacts.rs`, with a new fixture that is never re-blessed). The
  restore still accepts some regions the block never writes, and `integers_stage_state_tests.rs`
  pins them as accepted:
  - the condition word left true after the hold has run. A 0.7.0 development build before this
    change wrote that shape; restored here it misses the firing owed at the end of that hold,
    and at the top stage keeps its stage for good;
  - any `y`;
  - a `tNext` that freezes `y` or lets one change beat the hold.

  The entry for issue #892 below refuses the first, the stage out of range and the `tNext`
  that freezes `y`. The class signature hash, the blob goldens,
  the content ids and the frame digests do not move, since no fixture document holds a `Stage`
  and the hash covers a class's shape, not its tick. The engine never changes stage sooner than `holdDuration` after its own last change; at a hold
  that is not a multiple of the frame period it fires on another sequence than a Modelica tool,
  an accepted limit that `docs/execution-profile.md` quotes.
- **A `Stage` with `holdDuration = 0` loads with a warning** (GitHub #895, issue #879). CDL
  admits the value, so the load is not refused, but `y` can then latch for good, in the engine
  and in OpenModelica alike: at `pre_y_start` when `u` starts above `h` or below `-h`, at the top
  stage `n`, and at 0 after `u < 0`; at `n = 1` the first change is the last. The load gate's
  parameter pass raises the new advisory code `DiagCode::StageZeroHold` (`stage-zero-hold`) once
  for each such instance, its subject the instance's flattened `@id`, with the message
  "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for good and stop
  following `u`, as in the source `Stage.mo`: at `pre_y_start` if `u` starts outside [-h, h], at
  the top stage `n`, or at 0 after `u < 0`; set a hold longer than zero, such as one frame period,
  to re-arm the block after each change". It reads the hold as grounded at load: `0.0`, `-0.0`, an
  Integer `0` and a binding that evaluates to 0 warn, and any positive hold does not, even one too
  small to move the frame clock, since which holds those are depends on the clock (issue #883); a
  hold that does not ground is refused with its own code and no warning. `Engine::load_cxf`,
  `Engine::load_cxf_with_receipt` and `oce_validate::validate_block_parameters` all raise it
  (`oce_api::class_ports`, which reads only that check's errors, and so `oce catalog --param`,
  do not report it); the warning changes nothing the block does. Each warning takes 315 bytes
  plus its subject of the validator's 8 MiB diagnostic list, so 21,788 instances at 70-byte
  subjects fit and one more is refused as `resource-limit-exceeded`. It is raised beside the
  class rules, not as one, so no class signature hash, content id, blob or golden moves.
- **The authoring layer reports `stage-zero-hold` as advice** (GitHub #895, issue #879; owner
  ruling of 2026-12-03, authoring decision 14 as amended: "a warning about a CDL-legal
  configuration is advice"). Stage 2 of `oce_author::validate` makes it a `Severity::Warning`
  finding at the `holdDuration` assignment, origin `engine`; every other engine warning stays an
  error finding, and a warning the table in `validate/engine_severity.rs` does not list is an
  error. `oce_author::emit_validated` returns the bytes beside such a finding, and a sequence
  with it and an error finding is refused with both reported. A failed load always has an
  error finding: stage 2 adds `load-failed` to a failure whose records hold no coded error (none
  at all, only informational records, or only the advice). A hold-0 `Stage` raised no warning
  before, so the exit codes for a text or wire sequence whose only findings are
  `stage-zero-hold` are unchanged, and each verb now shows the finding. `oce check` exits 0, with
  the finding in `findings` and the warning in `load_warnings`. `oce validate` exits 0 ("no error
  finding; N warning finding(s)"). `oce emit` exits 0 and writes the CXF; the finding is in the
  report on stdout under `-o`, and otherwise only in the stderr rendering. `oce id` exits 0 with
  the id, and shows the finding under `--json`. `oce verify` runs such a subject as before, its
  receipt now counts the load warning, and so `--deny-warnings` now answers no (exit 1), as on
  `oce verify --commission` for a CXF reference. Beside an error finding, `check`, `validate` and
  `emit` exit 1 (nothing written) and `id` exits 2 (`not-loadable`). The authoring verbs take no
  `--deny-warnings`. The `Stage` vocabulary note's evidence cites the code (`warns:
  stage-zero-hold`), held to the engine by `oce-vocab`'s `engine_agreement.rs`.
- **A restore refuses a `Stage` state the block cannot have written** (GitHub #896, issue #892;
  `docs/design/stage-settled-state.md`, section 5). The state contract of `Integers.Stage` now
  reads the instance's `n`, `holdDuration` and `pre_y_start` beside its eight words, and refuses
  with `InvalidBlockState`, naming the rule broken, a region:
  - whose condition word is true where the hold moves `tNext`. A 0.7.0 development build before
    GitHub #891 left that shape once a firing's hold had run; restored, it kept the top stage
    for good;
  - whose condition word is true at a negative `tNext` the hold cannot move, behind a stored
    time the hold moves (`tNext = -f64::MAX` at 1000 s, say). Where no input can make the
    condition fall, `y` stayed for good at any hold;
  - whose `tNext` is more than one hold after its time, which froze `y`; `+inf` too, except
    where the stored time plus the hold itself rounds to `+inf`, where the block stores it;
  - whose stage is neither `pre_y_start` nor in `0..=n`, or whose thresholds are not the ones
    a firing assigns with that stage. Far apart, they froze `y` too.

  Capture validates the same way. Each check but the one on a far-past `tNext` is proven in
  `state_contract_stage.rs` to pass every region the block writes, except at a NaN or `-inf`
  hold, which only a direct construction holds, or a negative hold whose sum with a frame time
  overflows to `-inf` (a blob's `-f64::MAX` at a frame at `-1e300`). That one refuses, by the
  owner's ruling of 2026-12-03, one class of state the block writes: a run that starts or
  fires at a negative time the hold cannot move, always before `-holdDuration * 2^53` (at 1 s
  the nearest is `-(2^53 + 4)` s; at 1 ns any time before `-2^24` s, about 194 days), latches
  there and later stands at a time the hold moves. Such a state can no longer be captured or
  restored, and the engine runs on. Every region of the settled-state sweep's 4,000 seeded
  traces is still accepted; of 20,000 regions drawn near the boundaries, every one of the 3,489
  accepted ticks to an accepted region, but for 316 runs into that class, each asserted to be
  exactly it, and every accepted region whose stored time the hold moves fires one hold later,
  but for 43 of the block's own tie latch, which arises only at times past
  `holdDuration * 2^53` (a positive `tNext` the hold cannot move, and a stored time in its
  binade at which the hold is exactly half an ulp of both, `tNext`'s significand even and the
  stored time's odd). The facade's restore and capture paths and the decoded blob's restore
  refuse each new case. What a region that passes can still do, since neither the input nor
  the time of the last firing is stored: with its condition word false, bring the next change
  sooner than `holdDuration` after the last change before the restore, once; hold a wrong stage
  in `0..=n` with its own thresholds until the next firing; carry any pair of check words the
  condition word agrees with; and, at a stored time the hold cannot move, enter the block's own
  latch. One freeze remains open to a host: a snapshot whose own clock is a time the hold
  cannot move, with its condition word true, passes every check, being the block's own latch
  at its own time (a run at `-1e300` s with `n = 2` and a 1 s hold writes
  `[2, -1e300, 0.5, 0.5, 1, 1, 1, -1e300]`). The restore bounds only the clock's magnitude and
  the frame driver takes a later frame at an ordinary time; from then `y` stays latched, for
  good where the upper threshold is not above the lower, and every later capture is refused.
  It takes a host that restores a snapshot whose clock is that far from the present; the clock
  and a snapshot's authenticity are the host's (`docs/host-responsibilities.md`).
  `state_contract_revision` stays 1, and no class signature, blob, content id, frame digest or
  golden moves.

### Documentation

- **The execution profile lists the classes that store their settled state, and documents
  `Integers.Stage`** (GitHub #891, issue #874). After HostTick v1's sentence on same-time
  evaluation comes the owner's enumerated sentence of 2026-12-02: a class listed there may store,
  in its one update, the values its own equations settle to at the instant, by a fixed number of
  evaluations proven in its design note, reading only its frame inputs and its own state; the
  schedule is still evaluated once. `Integers.Stage` is the one class listed, and the pulse rule
  is not on the list. A new section gives `Stage`'s rule as a boundary table and quotes the
  accepted limit for a hold that is not a multiple of the frame period, and the conformance
  boundary marks `DVG-000015` resolved and says the off-grid runs are covered by no entry yet.
  The `holdDuration` pitfall note of `oce-vocab` (shown by `oce catalog`) no longer says that a
  hold up to the frame period stops following `u`. It lists the four zero-hold latches, a start
  below `-h` among them, and gives the ruled limit as far as the note's 400 bytes allow: `y`
  never changes stage sooner than `holdDuration` after its own last change, and a hold that is
  a multiple of the frame period is the documented way to follow a Modelica tool. Another hold
  gives a different firing sequence, no bound claimed on how far from it. Its engine-agreement
  test checks each claim against a
  loaded engine and OpenModelica's pinned outputs. `TESTING.md`, `docs/verification-evidence.md`,
  `docs/cdl-coverage.md`, `docs/state-compatibility.md`, `.agents/project-facts.md` and the
  design note's "As landed" paragraph follow.
- **The product contract cites its evidence by name, not by line number** (GitHub #870, issue
  #846). `docs/product-contract.md` pinned each test and source citation to a line range, so an
  edit anywhere above a cited test moved the pin and failed the contract check (GitHub #838 hit it
  three times). A source-file fragment is now the name of one item. A test link's fragment is the
  test's own name. A grounding link's fragment names a Rust fn, struct, enum, union, trait, mod,
  type, const, static or macro_rules macro; a Python def, class or module-level name; a shell
  function written `name()`, `function name` or `function name()`; or a column-0 shell variable.
  The checker (`scripts/product_contract/check.py`) blanks comments and string literals first
  (Rust macro_rules bodies and shell here-documents too), then resolves the name to exactly one
  declaration. An unterminated literal or comment, or a here-document word it does not parse,
  blanks to the end of the file, so it fails closed. It refuses, with the citation in the message, a name with no declaration or with
  more than one, a line-number fragment, and a fragment on a file type it cannot read
  declarations from. A cited test is located lexically. In Rust, a `test` attribute counts among
  any attributes, doc comments and comments above the fn, in either order. In Python, the test is
  an undecorated method taking only self in an undecorated module-level class, so a class-level
  skip or a method under `if False:` is refused. The hostile tests record these accepted gaps:
  an ignored, cfg-gated or body-skipped test is not told apart from one that runs (PC-037 cites
  an ignored test that the strict-bit fan-in runs); a Rust test fn nested in another fn passes; a
  Python test method of a class that is not a TestCase passes; and a double-quoted shell string
  nested in a command substitution within double quotes ends the outer string early. All 138 line-pinned links are converted: 124 test
  links, and 14 grounding links that become 21 named links. Two of those ranges had drifted off
  their items. PC-015's parameter-lifecycle and state-precondition ranges, and PC-004's and
  PC-030's admission range, become the items they meant. The no-DB pass-4 comment header is
  re-targeted to the `FACADE_STORAGE` pattern. No source file gains a marker. The contract moves
  to revision 30, traceability only.
- **Published product-contract evidence links open at the cited item** (GitHub #906, issue #871).
  The contract cites evidence as `path#item_name`, and GitHub ignores a fragment that is not a line
  number, so a published link opened at the top of the file. `scripts/docs/stage.py` now resolves a
  bare item name on a `.rs`, `.py` or `.sh` target with the product-contract checker's
  `item_declarations` and writes `#L<n>` into the revision-pinned blob URL; a name with no
  declaration or more than one, a line anchor and a non-code target stay as written. The source
  Markdown keeps its stable names.

### Verification

- **`DVG-000017` is resolved: `Integers.Stage` at 0.1 s frames equals OpenModelica on every run
  and clock** (GitHub #913, issue #883). The six runs of `StageTenthFramePilot` that differed at
  25, 81, 20, 56, 1 and 1 of 200 frames, where `tNext` landed one ulp past the frame the hold
  names, compare exactly since the dwell-expiry rule: `stage_tenth_frame.engine.csv` is
  re-blessed (195 of its 200 rows), all 27 of its columns (nine runs on `k / 10`, `k * 0.1` and
  0.1 added `k` times) equal OpenModelica's, and `open_modelica_stage_off_grid.rs` compares
  seventeen runs as equal where it compared eleven. The entry keeps the table it was registered
  with, byte for byte, as `stage_tenth_frame.exact_expiry.engine.csv`; a test holds it to the
  frames where it parted from the tool, and `open_modelica_stage_hold_claim.rs` holds the
  pinned equations under the exact comparison to it on every run and clock. `DVG-000016`'s
  disposition takes the reworded limit and its control evidence the new digest; its 1 s table
  did not move. The engine's firings on the two pilots rise from 2,570 to 2,760 and its changes
  of `y` from 1,823 to 2,023, and the earliest firing is one unit in the last place (3.6e-15 s)
  before its `tNext`. The register holds seventeen entries, eleven of them open.
- **`DVG-000017` registers, open and not accepted, `Integers.Stage`'s late firing at 0.1 s frames
  from `f64` clock arithmetic** (GitHub #894, issue #883). Six runs of `StageTenthFramePilot`, `cycle`,
  `alternate` and `top_stage` at holds of one and three 0.1 s frames, differ from OpenModelica at
  25, 81, 20, 56, 1 and 1 of 200 frames on the table's clock: at a firing the block sets
  `tNext = t + holdDuration` in `f64`, which at some frames lands one ulp past the frame the hold
  names (`0.2 + 0.1 = 0.30000000000000004`, `8.4 + 0.3 = 8.700000000000001`), so `t >= tNext`
  fails there and the block fires at a later frame, where OpenModelica fires at the named one.
  By the owner's ruling of 2026-12-02 on issue #883 they are registered as an open entry that is
  not an accepted limit (the `DVG-000013` kind), and that issue decides it: keep the exact
  comparison and accept it, or compare with a tolerance and resolve it. The entry binds the 0.1 s
  engine and OpenModelica tables by digest. The six rows of `open_modelica_stage_off_grid.rs`,
  pinned outside every entry until now, name it at the same frames, the four that pinned a count,
  a first and a last frame now at every frame; the file's `Expect` loses its two unregistered
  variants, so a run that differs can only be registered. The register check there holds each row
  to the entry of its hold, `DVG-000016` off the frame grid and `DVG-000017` on it at 0.1 s
  frames, and each entry to the tables it binds; eight mutations of the rows and the register
  each fail a test there or the build. `DVG-000016`'s disposition names the new entry where it
  said the six were outside it. The register holds seventeen entries, twelve of them open. No
  behaviour, version, table or golden changes.
- **`DVG-000016` registers, open, the accepted limit of `Integers.Stage` at a hold off the frame
  grid** (GitHub #893, issue #874). With a `holdDuration` that is not a multiple of the frame
  period the engine can act on an expired hold only at the next frame, where OpenModelica's
  `when` fires at the hold's end itself, between frames (and again every hold at the top stage),
  so after one such difference the two fire on different sequences. The owner ruled on
  2026-12-02 to register it as an entry of its own, not the `DVG-000005` kind, after the `Stage`
  fix (GitHub #891) re-blessed the off-grid engine tables; the entry's disposition quotes the
  ruled limit in full ("The engine never changes stage sooner than `holdDuration` after its own
  last change (exact, by construction)", no bound against the tool claimed, a hold that is a
  multiple of the frame period the documented way to follow it). Its scope is the 17 runs of
  `StageOffGridPilot` that differ, every one at a hold of 0.3, 1.5 or 2.5 s on 1 s frames, at
  the frames `open_modelica_stage_off_grid.rs` pinned; those rows now name it. The six runs of
  `StageTenthFramePilot` that differ are outside it: their holds are one and three 0.1 s frames,
  on the grid, and they differ by `f64` clock arithmetic alone (issue #883), so they stay pinned
  outside every entry. A new test in `open_modelica_stage_hold_claim.rs` shows the two causes
  never mix: settled at each frame on an exact clock, the pinned equations give OpenModelica's
  output on every run whose hold is a whole number of frames, and the engine's on every 1 s run.
  The entry binds both pilots' engine and OpenModelica tables by digest, and a test in
  `open_modelica_stage_off_grid.rs` holds the rows to the register both ways, a registered run
  to a hold off the grid and an unregistered difference to one on it, and the evidence to the
  committed tables. Nine mutations of the register, the rows and the exact clock each fail one
  of these tests. `known_divergence.rs` gains the read of an entry's evidence that
  `open_modelica_stage.rs` now uses too. `DVG-000015`'s resolved disposition names the new
  entry where it said no entry covered these runs. The register holds sixteen entries, eleven of
  them open. No behaviour, version, table or golden changes.
- **`DVG-000015` is resolved: `Integers.Stage` equals OpenModelica on every NaN-free run of
  `StagePilot`** (GitHub #891, issue #874). The entry's four runs now compare exactly in
  `open_modelica_stage.rs`, 29 of its 30 runs in all; the run with a NaN sample still differs at
  hold 0 and stays pinned, outside any entry (issues #363 and #653). `stage.engine.csv` is
  re-blessed (`OCE_BLESS_STAGE=1`); the engine table from before the change is kept byte for byte
  as `stage.single_evaluation.engine.csv`, which the entry's evidence now binds by digest, and a
  test checks that it still differs from OpenModelica at exactly the entry's frames. The test's
  recurrence asserts that the equations iterated to a fixed point equal OpenModelica and the
  engine. The register holds fifteen entries, ten of them open. The two off-grid engine tables of
  GitHub #888 are re-blessed (`OCE_BLESS_STAGE_OFF_GRID=1`): the engine equals the equations
  settled at each frame on every run and clock, which `open_modelica_stage_hold_claim.rs` now
  asserts directly, and equals OpenModelica on 11 of the 34 runs (5 before), every run at half a
  frame among them. It still never changes `y` sooner than `holdDuration` after its own last
  change (1,823 changes over every run and clock; the tightest elapsed time less the hold is
  -1.05e-15 s, clock rounding). On the 1 s runs 206 of its 289 changes meet OpenModelica's, 23
  trail, 48 lead and 12 cross; the measured maxima of the owner's ruling (lead 1.5 s, trail
  4.5 s, 8 differing frames at a 2.5 s hold) are unchanged. No register entry covers the off-grid
  runs; `DVG-000016` is to come in its own PR. Five Tier-A goldens are added under
  `tools/golden-gen/goldens/CDL/Integers/Stage/` (`sampled_ramp_zero_hold`,
  `alternate_zero_hold`, `alternate_frame_hold`, `band_two_two_frame_hold` and
  `eight_stages_frame_hold`, with `MANIFEST.txt`) by a generator whose `Stage` reference is
  rewritten as a literal event iteration of `Stage.mo`, apart from the block; each tells the
  settled state from the single evaluation, and the five existing `Stage` goldens did not change
  a byte. The census is 429 provenance records (294 CDL records, 292 of them signal goldens).
- **`Integers.Stage` ran in OpenModelica with holds off the frame grid: the engine keeps its
  own hold since its own last change, and it is not always the later of the two**
  (GitHub #888, issues #874 and #883). Evidence only: `Stage` is unchanged and this change
  registers nothing; `DVG-000015` covers the four on-grid runs of `StagePilot` (GitHub #878).
  Two pilots run the pinned `Stage.mo` in the digest-pinned OpenModelica 1.25.1
  container (`regenerate.sh ... stage-off-grid`): `StageOffGridPilot.mo`, thirty 1 s frames with
  holds of 0.3, 0.5, 1.5 and 2.5 s at `n` = 2, 4 and 8, `h` at both validated bounds, the
  counterexample and the late expiry of `docs/design/stage-settled-state.md` and a start below
  `-h`; and `StageTenthFramePilot.mo`, two hundred 0.1 s frames with holds of one, three and ten
  frames. `u` is constant between frames and drives every `Stage` twice (inside the frame's
  sample event and from a held table, which agree on all 34 runs); the runs keep the protected
  `tNext`, so every firing between frames is on file (`*.firings.csv`).
  `open_modelica_stage_off_grid.rs` drives the engine with the same parameters and inputs and
  keeps its outputs (`OCE_BLESS_STAGE_OFF_GRID=1` rewrites them).
  - **The tool confirms the design note's models.** OpenModelica fires at the hold's end on the
    sample it holds (2.5 s on `u = 0.6`, where the engine fires at frame 3 on 0.2); it fires
    again every hold while the condition stays true, 32 times in a row at the top stage at a
    0.3 s hold, its hold walking across the frames; the counterexample gives 0 2 2 2 with
    firings at 1, 1.3, 1.6, 1.9 and 2.2 s; and from a start below `-h` at `holdDuration = 0`
    neither tool ever stages.
  - **Frame for frame the engine equals OpenModelica on 5 of the 34 runs, on the table's
    clock** (the zero-hold latch, the on-grid control and the three ten-frame holds at 0.1 s
    frames; on `k * 0.1` one of those three differs, at 11 frames, and on accumulated time all
    three, at 173, 77 and 31) and differs at pinned frames on the rest.
    `open_modelica_stage_hold_claim.rs` shows why: the pinned equations in continuous time with
    the input held equal OpenModelica at every frame and every firing, and evaluated once a
    frame they equal the engine. Each engine hold is the authored one rounded up to the frame
    grid where the tool's is exact, and both fire again at the top stage, so the two firing
    sequences have different periods and their phases walk against each other; the expiry is
    seen late on a newer sample; the single evaluation of `DVG-000015` governs wherever the
    hold is at most the frame period; and at 0.1 s frames what is left is clock arithmetic
    (issue #883).
  - **The engine keeps its own hold, and may be ahead of the tool or behind it.** The engine
    never changes `y` sooner than `holdDuration` after its own last change, on every run and
    clock: 661 changes read from its own tables, exact to within the clock's rounding (and 931
    firings of the once-a-frame equations, by construction). Of its 142
    changes on the 1 s runs 87 reach a stage in the same frame interval as OpenModelica, 17
    trail it (OpenModelica had been there for up to 4.5 s at a 2.5 s hold), 26 lead it (in 23
    OpenModelica follows, up to 1.5 s later at a 2.5 s hold) and 12 come where OpenModelica
    moved to another stage. Pinned frame by frame; the times are observed, not bounds. The
    same checks run on a model of the engine after the fix (the equations settled at each
    frame; not engine evidence): at a hold of half a frame it equals OpenModelica at every
    frame, at 0.3 s it differs at single frames, and at 1.5 and 2.5 s it is today's engine but
    for one change.
  - **Owner ruling (2026-12-02, issue #874), revised on this evidence.** The accepted limit
    reads: "The engine never changes stage sooner than `holdDuration` after its own last
    change (exact, by construction). Against a Modelica tool, a hold that is not a multiple of
    the frame period gives a different firing sequence; no bound on how far apart the two are
    is claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames at a
    2.5 s hold on 1 s frames) are observations. A hold that is a multiple of the frame period
    is the documented way to follow the tool." The longest the tool took to follow after
    moving elsewhere first is 2.0 s; 4 of the 17 trails are longer than the hold. No register
    entry covers these runs yet:
    `DVG-000016` will be registered as an accepted limit in its own PR after the `Stage` fix
    re-blesses the two off-grid engine tables. `docs/design/stage-settled-state.md` section
    2.3 says so.
  - **For issue #883.** At 0.1 s frames OpenModelica fires at the frame a hold names every
    time; the engine's exact comparison waits one more frame on 12 of 61 holds of 0.3 s on the
    table's clock, 13 of 61 on `k * 0.1` and 32 of 54 on accumulated time, and on 0 of 18, 0
    of 18 and 11 of 17 holds of 1 s.
  - No block, golden or format changed. Both test files are in the `conformance` binary
    (nightly). `docs/ci-and-the-gate.md`, `.agents/project-facts.md` and `AGENTS.md` now list
    the nine modules of that binary that read vendored files (`open_modelica_pulse_events`
    was missing).
- **`DVG-000014` is resolved, and `OptimalStart` is replayed at its true start times** (GitHub
  #889, issue #835). The three OpenModelica runs that start before `t = 0`, registered open in
  GitHub #880, now equal the engine in all 32 columns at every frame, with no registered row;
  the register keeps the tables of the engine before the fix
  (`<stem>.clamped_index.engine.csv`), and a test holds each to the frames where it parted.
  The register has fifteen entries, eleven open. The two `Utilities.OptimalStart` replays whose
  Dymola references start at `-172800 s` and `-660000 s` run on the reference's own clock, not
  one moved by whole days, and match `tOpt`, `optOn` and `TZon` at 101 of 101 instants. Issue
  #835 measured `tOpt` at those start times on the engine before the fix: 67 and 37 of 101
  (not re-measured in this change).
- **`Integers.Stage` ran in OpenModelica: a zero hold that stops following its input is
  upstream's behaviour, and the engine differs from the tool where an event needs a second
  evaluation** (GitHub #878, issue #874). `StagePilot.mo` runs the pinned `Stage.mo` in the digest-pinned
  OpenModelica 1.25.1 container (`regenerate.sh ... stage`): fifteen traces at twenty 1 s frames,
  each at `holdDuration = 0` and at a hold above 0, at `n` = 1, 2 and 4, every NaN-free trace
  driven twice (inside the frame's sample event and from a held table, which agree).
  `open_modelica_stage.rs` drives the engine with the same parameters and inputs.
  - **Confirmed as upstream's, and now pinned and documented.** At `holdDuration = 0`
    OpenModelica and the engine agree frame for frame that the output never leaves the top stage
    `n`, never leaves 0 after a negative sample, and stays at `pre_y_start` when `u` starts
    above `h` (at `n` = 1, 2 and 4); on those same traces with a hold of 2 to 5 s both follow
    `u`. `oce-blocks` pins
    those traces, the block's rustdoc states them, and the vocabulary gains a `pitfall` note on
    `holdDuration` (14 notes over 12 classes), checked against a loaded engine.
  - **Different, open, not registered.** On 5 of the 30 runs the engine does not equal
    OpenModelica. Four have one cause: the tool iterates an event to a fixed point, so after the
    `when` fires the condition can fall and rise again later, and the engine, under the HostTick
    v1 profile (`docs/execution-profile.md`: "no hidden same-time evaluation, event queue
    processing, rollback, or fixed-point search"; `docs/architecture.md`, "The current runtime"),
    evaluates once a frame. The difference is a consequence of that profile. In the engine,
    once an event has fired, a `holdDuration` up to the frame period behaves like 0
    (`n = 2`, hold 1 s, `u` crossing 0.5 every frame: OpenModelica follows, the engine stops at
    the top stage); before any event a nonzero hold still breaks the start-above-`h` latch, at
    the first frame at or past the hold. A zero hold can stop at its first event where
    OpenModelica goes on to the top stage, and a sample in a hysteresis band right after an
    event is read from the other side (hold 2 s, two frames). `oce-blocks` pins the hold
    boundary per PR. The pinned equations iterated to a fixed point equal OpenModelica on all
    28 NaN-free runs; evaluated once they equal the engine. The fifth is a NaN sample, where a
    relation's answer is the tool's own. The test holds each run to exactly its differing frames
    and keeps the engine's outputs in `stage.engine.csv` (`OCE_BLESS_STAGE=1` rewrites it).
    **`Stage` is unchanged and no known-divergence entry is registered here**: by the owner's
    rulings of 2026-12-02 the divergence is registered as `DVG-000015` in a change of its own,
    the NaN run is outside it (issues #363, #653), a load-time warning for `holdDuration = 0`
    is issue #879, and `Stage` is to change, by a design note first (issue #874).
  - No block, golden or format changed. The test is in the `conformance` binary (nightly).

- **The declared-kind sweep adds strides of two and three, any two ports on adjacent edges and
  every Integer edge against every Real one, builds `Stage` at two and three stages, and pins
  every refusing rule kind of its probe filter** (GitHub #869, issue #844). The sweep of GitHub
  #834 offset each port by 0, 1, -1 or 5 edges per index, so `inf` against `-inf`, `0` against
  `-0` and NaN against `-NaN` met on consecutive ports only. An Integer edge met a Real edge only
  where the two lists lined up. A `Line` that broke its kind for `inf` and `-inf` on ports 0 and 2
  (or 1 and 3), for `0` and `-0` on the same pairs, or for NaN and `-NaN` on ports 0 and 4, and a
  `RealExtractor` that broke it for index `i64::MIN` selecting NaN, all passed.
  - **The program.** Each table now runs 874 frames, not 136. A ramp from zero to one comes
    first, then fifteen phases. Six put port `p` at `s * p` edges for `s` of 0, 1, -1, 2, 3 and
    5: the old four, kept, and two added. One holds every port of a kind on one edge through every
    pair of a Real and an Integer edge. Eight put the ports whose index has one bit set (then
    clear) one edge ahead, so any two of the first 16 ports meet on adjacent edges both ways
    round. The widest instance has 9 inputs, and the suite fails if one passes 16.
  - **No loss.** Every value pair the old program put on two of the first 16 ports, of any two
    kinds, it still puts there, and every four consecutive Boolean ports still meet all 16
    combinations. That was checked once, over 241,920 pairs and 1,456 quadruples, with none
    missing. A pin test now holds every ordered pair of the first 16 ports to each stride, to
    adjacent edges both ways round and to every Integer edge against every Real one.
  - **`Stage` and the probe filter.** A product rule's Real is probed at each bound over each
    Integer probe, so `Stage` is built at `n` of 2 and 3 with `h` at both bounds of
    `0.001 <= h * n <= 0.5`, and the ramp steps it through every stage. With
    `holdDuration = 0` the sweep cannot bring a `Stage` down from its top stage (issue #874), so
    the ramp comes first. The filter is pinned to refuse a probe under each of the 21 `ParamRule`
    kinds that can refuse one, and to admit anything under the other six: array members, table
    cells and the three warnings. A declared parameter with a literal default now counts as
    varied only when some table binds it off that default (two distinct members for an
    enumeration); every one still is.
  - **Measured.** The nine breaks above, an Integer `MultiSum` that broke its kind for 1 and 2
    on ports 0 and 2, the filter ignoring each of the 21 refusing kinds, and the filter refusing
    under each of the six admitting kinds all fail the suite; each was reverted. 2,418 tables, 7,155,438 frames, 13,157,196 emissions; no block changed.
    The sweep takes about 4.3 s in debug codegen, from 0.5 s.
- **`DVG-000014` registers, open, that `SampleTrigger` fires no instant before `t = 0`, against
  OpenModelica** (GitHub #880, issue #835). The pinned `SampleTrigger.mo` anchors its first instant at
  `integer(start/period)*period + mod(shift, period)`, so a run that starts at negative time fires
  the negative points of its lattice; the engine fires nothing until `t = mod(shift, period)`.
  Three pilots in the pinned image (OpenModelica 1.25.1, `tools/openmodelica-event-reference/`)
  run `SampleTrigger` into `OnCounter` and `TriggeredSampler` from -6 s and -5.5 s, an instant of
  every trigger (periods 1, 1.5, 2 and 3 s at shift 0; period 1 s shifted by 0.5 and -0.5, period
  2 s by 0.5 and 2.5), and from -4.25 s, an instant of none, with the held input moving an eighth
  of a frame after each frame so that frame snapping does not show. Every count is behind
  OpenModelica's by the instants before zero, and every sampler holds `y_start` until the
  engine's first instant and equals OpenModelica from there. `open_modelica_pulse_events.rs` (the
  `conformance` binary, nightly) holds the 32 differing columns to the committed engine tables as
  `DVG-000014` rows, and a new test there requires every id those rows name to be an open entry
  and every open entry that names the file as its comparison to have rows. The owner ruled on
  2026-12-01 to fix it after `v0.6.0` and to register it first, in a PR of its own; the build of
  `docs/design/sample-trigger-negative-start.md` will resolve the entry. The register holds
  fourteen entries, eleven of them open. Two regenerations of all thirteen pulse runs, the ten
  earlier ones included, were byte-identical. No behaviour, version or golden changes.
- **`DVG-000015` registers, open, that `Integers.Stage` evaluates its `when` once per frame where
  OpenModelica iterates the event to a fixed point** (GitHub #887, issue #874). On four of the 28
  NaN-free runs of GitHub #878 the engine differs from the pinned `Stage.mo` in OpenModelica
  1.25.1: after the `when` fires, the tool evaluates the checks again with the new thresholds and
  `tNext`, so the condition can fall inside the event and rise at a later frame, and in the
  engine, once an event has fired, a `holdDuration` up to the frame period behaves like 0. The
  entry's scope is those four runs at their exact frames: `sampled_ramp` at hold 0 (frames 3 to
  19), `alternate` at hold 0 (2 and 3) and at hold 1 s (2, 5, 8, 9, 10 and 12), and `band_two`
  at hold 2 s (5 and 7). It binds the committed `stage.engine.csv` and `stage.canonical.csv` by
  digest. The `not_a_number` run at hold 0 also differs; it stays pinned by the same test and is
  outside the entry by the owner's ruling (issues #363 and #653). `open_modelica_stage.rs` (the
  `conformance` binary, nightly) names `DVG-000015` on the four runs, and a new test there fails
  if the entry is marked resolved while they name it, or if they stop naming it while it is open;
  that check is now one helper in `known_divergence.rs`, which `open_modelica_pulse_events.rs`
  uses too. The owner ruled on 2026-12-02 to fix it, by a block-level settled-value rule whose
  design note comes first (GitHub #881), and to register it first, in a PR of its own; the fix
  will resolve the entry. The register holds fifteen entries, twelve of them open. No behaviour,
  version or golden changes.
### CXF import and export

- **Breaking: a nested composite port is refused where it meets a port two disabled blocks list,
  and a disabled nested input is held to the rule for sides the importer cannot tell** (GitHub
  #911, issue #907; owner rulings of 2026-12-04). The importer tells which side of a nested
  composite a disabled port sits on from the one disabled block that lists it in `hasInput` or
  `hasOutput`. Where two or more distinct disabled blocks list it the same way (`d1.y`, listed by
  a disabled `sub.d1` and by a disabled `d2` at the root), every pass skipped it, and a document
  every reading refuses loaded with only the warnings its missing wiring left: `d1.y` driving a
  disabled `sub.yd` related to `sub.u`, driving an active `sub.yd`, or driving `sub.u`. Unless
  each claimant contains the next, such a port has no side: where it is connected to a nested
  boundary port, active or disabled, input or output, that port is now refused as
  `malformed-document`, the nested port as subject, "composite/shared-inactive-port: the side of an
  inactive conditional port connected to this nested composite port cannot be derived: more than one
  inactive node lists it in hasInput or hasOutput". The tag is a sibling of
  `composite/shared-inactive-instance`, which names a node two composites list in `containsBlock`,
  not a port. Where the blocks also disagree on the port's direction and the connection's other end
  is active, the port itself is still refused as `direction-mismatch` (issue #849), with nothing
  added; where both ends are disabled, which that refusal does not reach, the nested port is refused
  as above. A shared port that meets no nested port keeps its outcome. Claimants each of which
  contains the next (a disabled composite `pc` listing its child's `pc.dis.y` as its own output) are
  no shared port (owner ruling of 2026-12-04): the port is read from its innermost claimant, as one
  claimant's port is, so `pc.dis.y → sub.ud` (disabled) still loads, and `pc.dis.y → sub.u`, which
  loaded with `y` warned, is now refused as `inactive-conditional-node` on `sub.u`, as it is with
  `pc.dis` the only claimant. Siblings, two claimants that share a disabled parent but nest in
  neither direction, stay shared even where that parent lists the port too. A port with no side for
  more than one reason (claimants that do not nest, a walk past its bound, a walk meeting a node two
  composites list) refuses the nested port once under each reason's tag, whatever the order of its
  claimants in `@graph`. Second, one rule now holds for every nested boundary port, active or
  disabled, input or output, with no exception: a disabled INPUT of a nested composite, like an
  active port and, since GitHub #905, a disabled output, is refused as `malformed-document` with the
  `composite/nesting-too-deep`, `composite/shared-inactive-instance` or
  `composite/shared-inactive-port` words when a disabled block driving it or reading it, or one
  listing it as its own output, has a side the importer cannot tell; it loaded with only the
  warnings its missing wiring left. Only the side is read, so a neighbour its one disabled owner
  declares both an input and an output, which every pass skipped, is walked from that owner too: a
  disabled input or output beside one listed by two composites, or past the walk's bound, is now
  refused as it is beside one declared one way. Left to issue #912 and loading as before: a port
  active blocks claim beside disabled ones, and the direction of a port its one disabled owner
  declares both ways where its side is derived. Disabled ports of a disabled composite, and of the
  root, stay outside the rule. No tracked or `open-control-library` document changes outcome: of the
  265 tracked CXF documents, the 2 that hold a conditional port of a nested composite (two G36
  fixtures) list no node in two composites, hold no `containsBlock` cycle and nest no deeper than 4,
  and the 2 that hold a port two nodes list nest no composite; none of the 139 library documents
  nests a composite, holds a conditional node or lists a port twice.
- **Breaking: a disabled output of a nested composite is refused when a disabled node connected
  to it, or listing it as its own output, has a side the importer cannot tell** (GitHub #905,
  issue #866; owner rulings of 2026-12-03 and 2026-12-04). An active nested port in that case is
  refused under the ruling on issue #855; now one rule covers active ports and disabled outputs. A
  disabled block driving a disabled `sub.yd` or reading it, or a disabled block listing it as its
  own output, whose side of `sub` the walk through pruned containers cannot tell, because more
  than one composite lists it (or a disabled composite it sits in) in `containsBlock` or it sits
  past the walk's bound of 65 hops, was skipped: the document loaded with only the warnings its
  missing wiring left (`undriven-boundary-output` on a root output that `sub.u` fed), or
  with none. How a relation between `sub.u` and a disabled `sub.yd` reads depends on whether
  anything drove `sub.yd` from inside `sub` (GitHub #865), and such a block can be counted
  neither way. Such a `sub.yd` is now refused as `malformed-document`, `sub.yd` as subject, with
  the code and words an active nested port gets in the same case
  ("composite/shared-inactive-instance: …" or "composite/nesting-too-deep: …"), whatever it is
  related to (an active input of `sub`, a disabled one, a port of another composite, or nothing)
  and whatever else drives it, including a live driver of `sub.u` outside `sub`; an active
  `sub.yd` was refused so already. Within the bound, and for a node one composite lists, nothing
  changes. Disabled nested inputs were held to the rule later, by issue #907 (the entry above). The
  index of the pruned blocks that list a disabled output, which this reads, already held only
  outputs of nested composites (GitHub #865), so it is unchanged. No tracked or `open-control-library` document changes
  outcome: none of the 265 tracked CXF documents or the 139 library documents holds a
  conditional output of a nested composite, which the rule needs (29 tracked documents nest a
  composite, 9 list a node in two composites, 8 hold a `containsBlock` cycle, and none nests
  deeper than 4; no library document nests a composite or holds a conditional node).
- **Breaking: a term bound to a different IRI in a later map of a `@context` list is refused;
  the later binding won** (GitHub #914, issue #902; owner ruling of 2026-12-04). JSON-LD 1.1
  merges a list of contexts in order and lets a later definition replace an earlier one, and the
  engine read it so: `[{"lo": "http://data.ashrae.org/S231#max"}, {"lo":
  "http://data.ashrae.org/S231#min"}]` loaded a port's `"lo": 5.0` as its `min`, the silent
  override GitHub #900 refused inside one map, and `[{"S231": "http://example.org/foreign#"},
  {"S231": "http://data.ashrae.org/S231#"}]` loaded as if `S231` were bound once. The import now
  refuses such a document as `non-subset-construct`, in either order, before any node is read:
  one diagnostic per term, in term order, subject the term, "@context term `lo` is bound in entry
  0 of the `@context` list and to a different IRI in entry 1; …", the term quoted in at most 64
  bytes with invisible characters escaped and no IRI quoted. A term bound again to the same IRI is
  accepted. The same IRI is the same text byte for byte after JSON unescaping, as JSON-LD compares
  IRI mappings; `null`, a compact IRI through a bound prefix and every other binding the reader
  never makes keep their own refusals and are not compared. A prefix rebound to a different IRI is
  refused beside the existing refusal of a term spelled as a compact IRI through it (GitHub #613,
  issue #591), each naming its own term, and a document whose `S231` is rebound is refused for
  that alone, no longer as `vocabulary-namespace-mismatch`. `parse_document` still reads such a
  document: two maps are two objects. No tracked or `open-control-library` document changes outcome: of 1,060
  JSON and JSON-LD files here one holds a `@context` list, a refused node-scoped fixture of one
  map, and none of the library's does.
- **A node's own key written twice is quoted as every other repeated key is** (GitHub #914,
  issue #901). The refusal "node `<id>` writes the key `<key>` 2 times; …" quoted the key whole
  and raw, as the resolver's refusal had (GitHub #897, #900): a node writing a 1 MiB key twice was
  refused with a message over 1 MiB, and a key holding U+202E reached the message unescaped. The
  key is now quoted in at most 64 bytes with invisible characters escaped; the words, code and
  subject are unchanged, and so is the message of a short key with no invisible character.
- **A parse that loses its record of repeated members is refused, never read as having none**
  (GitHub #914, issue #901). `parse_document` read a recorder it could not take back as one
  that had found no repeat, which would have returned the document. It now refuses it with one
  `malformed-document` error saying so. Nothing in the engine takes the recorder away, so no
  document changes outcome.
- **A `@context` map that binds one term twice is refused; the reader read the last binding**
  (GitHub #900, issue #898). With `"lo": "http://data.ashrae.org/S231#max", "lo":
  "http://data.ashrae.org/S231#min"` in the `@context`, a port's `"lo": 5.0` loaded as its `min`,
  and with the two bindings swapped as its `max`, with no diagnostic. The parse now refuses the
  document as `malformed-document`, subject the term: "a map of the `@context` binds the term
  `lo` 2 times; a map may bind a term once, and a repeat would silently keep only one of the
  bindings". So it does in either order, for one IRI written twice, for an escaped spelling of
  the term (`"\u006co"` is `lo`: keys are compared after JSON unescaping, byte for byte, with no
  Unicode normalization), and in one map of a `@context` list. **Unchanged, and now pinned by
  tests and stated in `docs/host-responsibilities.md`:** a term bound in two maps of a
  `@context` list is not a repeat, and the later binding wins, as JSON-LD 1.1 merges a list of
  contexts. `[{"lo": "…#max"}, {"lo": "…#min"}]` reads `lo` as `min`, and `[{"S231":
  "http://example.org/foreign#"}, {"S231": "http://data.ashrae.org/S231#"}]` loads as the
  single binding does (the other order is refused for binding `S231` to a foreign namespace).
  Issue #902 has since refused both (the entry above).
- **A member written twice in any object of a CXF document is refused by the parse, at any
  depth; the reader kept the last value** (GitHub #900, issue #899). Wherever no field models
  a key, an object that wrote it twice was read as its last value: in a pass-through value at any
  depth (`"documentation": {"info": 1, "info": 2}` loaded with `info` 2), in a list inside one,
  beside a reference's `@id` or a typed literal's `@value`, in a term's definition in the
  `@context`, and at the document's top level. `oce_cxf::parse_document`, and through it
  `import_cxf` and both facade load entry points, now refuses such a document with
  `CxfError::Validation`: one `malformed-document` error for each key of each object that writes
  it more than once, naming the key (at most 64 bytes of it, invisible characters escaped; a
  node's own key is the exception, named whole and as written, as that refusal already did), how
  many times and where, subject the node for a repeat on a node or in its values, sorted and held
  to the refusal list's budget. Nothing is loaded. Export, `write_document` and every golden are
  unchanged, and every CXF document the repository tracks still loads.
  - **Behaviour changes beside the refusal.** A node's own key written twice was refused by the
    resolver (GitHub #897); the parse refuses it now, with the same code, subject and message.
    A document refused for a repeat is refused for its repeats alone, so one that also has other
    defects now lists only the repeats. A modeled property written by its full IRI, another
    prefix or a second spelling, with a member written twice in its value, was refused after the
    parse with the compact key's message ("carries a modeled property written as `<key>` whose
    value does not fit the modeled field: …", or `S231:unit is not a string, typed literal, or
    IRI node — malformed term`); the parse now refuses it as "an object in the value of the
    node's key `<key>` writes the key `<member>` 2 times; …", and the compact key gives the same
    message naming `S231:<term>`, or the parse error it gave before. Two spellings of one repeat
    can so be refused in different words; both refuse. The parse errors a repeat met before
    come first and are unchanged: a modeled key written twice (`duplicate field`), a reference's
    `@id`, `@context` or `@graph` written twice, and a typed literal that writes `@value` or
    `@type` twice.
  - **Surface.** `oce_cxf::JsonMembers` no longer implements `FromIterator`: collecting members
    could only keep one of two values under one key. Its `Deserialize`, and `JsonText`'s, refuse
    an object that writes a key twice with a `serde` error when read outside `parse_document`.
    `JsonMembers::insert` still replaces a key's value: it is an update, not a read.
  - **How.** The reader sorts each object it holds as text or as members already, and a key
    written twice is two equal neighbours there: it is found with no allocation and no second
    pass. `parse_document` installs a recorder for the parse (thread-local, as
    `oce_expr::with_eval_budget` is; put back when the parse returns and when it unwinds, one per
    thread and per nested parse) that lists each repeat when its node, the `@context` or the
    document ends, under its subject. Without one, the reader refuses the first repeat, so no
    path keeps one of two values. Its list keeps no record past the refusal list's budget: a
    million repeats are refused with one closing count. `property_keys`'s own repeated-key check,
    which nothing reaches now, is gone. Measured before and after (debug,
    `allocation-counter`): every cost pin holds and every figure is equal or lower. A key
    written twice on a node, a route `cxf_diagnostic_list_cost.rs` pins, costs 418 bytes and 7.0
    allocations a further item (473 and 8.17 before), and 50,000 pass-through keys on one node
    peak at 6,843,687 bytes (9,094,086), the resolver's count of each node's keys being gone. The
    costliest document found at the admission reads at 185,977,995 bytes, as before, and the
    other eight rows of that search are unchanged to the byte.
- **A member written twice in the value of a modeled property is refused under every spelling of
  its key, as under the compact key; under the full IRI, another prefix or a second spelling the
  last of the two was kept and loaded** (GitHub #897, issue #890).
  `"http://data.ashrae.org/S231#unit": {"@value":"K","@value":"degC","@type":"…#string"}` loaded
  with unit `degC`. Under `S231:unit` the same value is refused, `S231:unit is not a string,
  typed literal, or IRI node — malformed term`, and it now is under every key that names `unit`
  (its full IRI, a prefix bound to the S231 namespace, a `@context` term, `S231:hasUnit`,
  `qudt:hasUnit`), with that diagnostic; so are `quantity` and `displayUnit`. A typed literal
  under `value`, `min`, `max` or `nominal` that repeats `@value` or `@type`, and a reference
  under an edge or `isOfDataType` that repeats `@id`, as the value or in a list at any depth,
  are a parse error under the compact key; under another spelling they are now refused as
  `malformed-document`, subject the node: "carries a modeled property written as `<key>` whose
  value does not fit the modeled field: <the parse's message>", as a value of the wrong shape
  already was. A document that relied on the last member winning must write each member once.
  - **How.** The value was read from its canonical text (`oce_cxf::JsonText`), which keeps the
    last of a repeated member. The normalization's one pass over the authored bytes now also
    writes down, token by token in the order written, the value of every key that names a
    modeled property in another spelling, and the rewrite reads those values as a node with
    the compact keys, through the reader the parse reads a node with. Before the fix 67 of 364
    pairs of a spelling and a value shape loaded under the other spelling where the compact key
    was refused; a differential over every modeled term and second spelling (29 keys × 19
    values) and the `import_cxf` pairs in `resolve_property_keys_repeated_member.rs` hold every
    pair to its compact twin now.
  - **Cost.** No `serde_json::Value` is built for the value any more: maps nested 100 deep
    under such a key cost the read 26 to 27 bytes a value (629 to 631), 1,833,637 bytes at the
    value budget (41,320,715). The costliest document found reads at 185,977,995 bytes, as
    before, and so does every other measured document with such a key.
  - **Not changed:** a member written twice inside a value no field models, or inside a typed
    literal's other keys, still keeps the last of the two under every key, as the canonical
    text always has.
- **Breaking: the DTO holds a value no field models as its canonical text
  (`oce_cxf::JsonText`) and such keys as `oce_cxf::JsonMembers`, where it held
  `serde_json::Value` maps; the costliest document found at the 8 MiB admission reads at about
  186 MB, where the costliest found before read at about 238 MB** (GitHub #882, issue #875). Those are the
  largest peaks a search found, not a proven maximum; issue #886 carries the remaining headroom
  work (freeing the parsed list after its last listing, the cell vector).
  `CxfDocument::other`, `Node::other`, `IriRef::other`,
  `TypedLiteral::extra` and the `extra` of `TermAttr::Typed` and `TermAttr::Iri` were
  `BTreeMap<String, serde_json::Value>` and are `JsonMembers`; `Context::Map` holds a
  `JsonMembers`, `Context::List` a `Vec<JsonText>`, and `TermAttr::Other` a `JsonText`. A
  downstream that built or matched these as maps no longer compiles.
  - **The types.** `JsonMembers` has `get`, `contains_key`, `keys`, `iter`, `len`, `insert`,
    `remove` and `to_object`, and collects from `(String, JsonText)`. `JsonText` has `as_str`,
    `to_value`, `as_string`, `members`, `string` and `from_value`.
  - **The text** is what `serde_json::to_string` writes for the `serde_json::Value` the same
    input parses as: no whitespace, an object's members sorted by key with the last of a repeated
    key kept, numbers and strings in `serde_json`'s spelling. The reader writes it token by
    token and never builds the parsed value. So `write_document`, the export and every content
    id are byte for byte what they were, `Debug` prints these fields as before, and the equality
    of two values is the equality of their texts.
  - **No check moved.** The three budgets are counted before the parse as before, a value nests
    as deep as `serde_json` reads (127 levels) and no deeper in every position, and the resolver
    reads a holder's keys unescaped as it read the map's.
  - **Why.** A non-empty object held as a `serde_json::Value` was a map node of 632 bytes
    whatever it wrote, 41.0 MB at the 65,536-value budget, and an empty map was 24 bytes on every
    node, reference, typed literal and term. Nested maps that fill the budget now cost the read
    836,159 bytes, 13 a value (626 before). A reference is 32 bytes (48), a term 56 (72), and a
    list of references 100 bytes an element on the read (148).
  - **`serde_json`'s `raw_value` feature is not used.** It makes `serde_json::Value` read an
    object whose first key is the feature's private token as the text in that key's value, in
    every crate of a build that turns it on.
  - **Measured** (debug, `allocation-counter`, once each, not in the suites): the costliest
    document found at the admission, a `MatrixGain` whose `K` is written out as 991 × 991
    zeros beside a 65,536-element broadcast, 12,000 blocks and nodes and values that fill their
    budgets, reads at 185,977,995 bytes (203,760,634 on the base); the costliest found on the
    base, the same with its plain-JSON values as maps nested 100 deep, at 184,573,559
    (238,430,833). The value budget spent on 65,535 `@context` prefix terms reads lower,
    181,940,570. The 200 MB target of issue #864 is met on every document tried with no limit
    changed. `docs/host-responsibilities.md` has the table and what the search varied.
    `cxf_value_content_cost.rs` and `cxf_node_cost.rs` pin each
    cost at 1x, 2x and 4x.
  - **A key written by its IRI.** A node that spells a modeled key by its full IRI or through
    another prefix has that key's value read into its field. The rewrite now parses the values
    of those keys alone: the node's modeled fields and its other keys no field models are
    neither written nor read again. The node it leaves and every refusal it raises are what
    the whole re-read gave, held by a differential test over every modeled term, with the one
    exception the next entry records.
    A re-read of the whole node held everything on it parsed twice over: 82,294,014 bytes for
    648 maps nested 100 deep beside one such key, where the read is 854,512, and 195,173,157
    for a `MatrixGain` whose `K` is 1022 × 1022 zeros with such a key on the parameter's node,
    where the read is 180,556,103. The value under such a key is still parsed once to be
    read, a map node of 632 bytes an object in it: 41,320,715 bytes for the same maps under
    the key (82,619,604). (Issue #890, the first entry of this section, reads it from its text
    as written instead: 1,833,637.)
- **A `unit`, `quantity` or `displayUnit` that repeats `@value`, `@type` or `@id` is refused on
  a node that also writes a key by its IRI, as it is on any other node** (GitHub #882, issue
  #875). `"S231:unit": {"@value":"K","@value":"K","@type":"…#string"}` is no typed literal and
  no IRI node, and the reader refuses it: `S231:unit is not a string, typed literal, or IRI
  node — malformed term`. On a node that also spelled any modeled key by its full IRI or
  through another prefix (`"http://data.ashrae.org/S231#label":"o"`), the same term loaded,
  with unit `K`: renaming that key re-read the whole node from what it writes, where each
  member is there once. The rename now reads the renamed key's value alone, so the term is
  refused with the same diagnostic either way. A document that relied on this must write each
  member once. Measured first-hand on `development` at `76f48e0d` (loads) and on this change
  (refused), for all three terms.
- **Breaking: `Node::access`, `Node::size_dims`, `Node::fmu_path` and `Node::cond_expr` are
  `Option<Box<str>>`, and a node is 496 bytes, where it was 672** (GitHub #882, issue #875). The four
  were `Option<String>`, 24 bytes each on every node though most nodes write none of them; a
  boxed string is 16. Read one with `as_deref()` as before; build one with `Some("…".into())`.
  With the pointer `JsonMembers` costs a node and each reference it holds (the entry above), the
  parse's node array costs a read at most 48,758,784 bytes while it grows to the 65,536-node
  budget (66,060,288), and a node 1,218 to 1,227 bytes at 10,000 to 40,000 nodes (1,651 to
  1,659). 65,536 `{}` nodes, each refused for its missing `@id`, now peak after the parse, at the
  nodes held and their refusals: 53,654,988 bytes (66,060,952).
- **The value budget's refusal says what the reader holds** (GitHub #882, issue #875). A document past
  `oce_cxf::MAX_DOCUMENT_JSON_VALUES` was refused with "the reader holds each in a map or list of
  its own, so it counts them before it builds any"; the message now reads "the reader keeps each
  as text to write it back, so it counts them before it reads any". The code
  (`resource-limit-exceeded`), the limit and what is counted are unchanged.
- **Breaking: `CxfValue::Typed` holds a boxed `oce_cxf::TypedLiteral`, and an array parameter
  written out costs the read about 121 bytes an element, where it cost 289; the reader's worst
  case at the 8 MiB admission is about 232 MB, where it was 413 MB** (GitHub #873, issue #864).
  `CxfValue::Typed` was a struct variant and is now `Typed(Box<TypedLiteral>)` (`value`,
  `datatype`, `extra`), so a downstream `CxfValue::Typed { .. }` pattern or literal no longer
  compiles: match `CxfValue::Typed(typed)` and read `typed.value`, and build one with the new
  `CxfValue::typed(value, datatype)`. `Debug` prints it as before. A `CxfValue` is 32 bytes where
  it was 72, so every list element and boxed value costs less (a value list of zeros 95 bytes an
  element on the read, where it was 215). The resolver held every row of a leaf's parameter table
  twice: once in the table and once as the sibling scope its later members read, an
  `(Arc<str>, EvalResult)` of 72 bytes and a `HashMap` entry whose old and new buckets were held
  at once while it grew. The sibling scope now reads the table itself, through a name index of
  4-byte slots at most half full and an 8-byte cell an element that holds its binding once an
  expression reads it, and the table makes room for a written array once. Measured (debug,
  `allocation-counter`): a written 1022 × 1022 `MatrixGain` `K` reads at 126,597,696 bytes
  (301,986,420 before); the same document beside nodes and plain-JSON values that fill their
  budgets, an 8,388,552-byte document, at 231,683,833 (412,984,877); the costliest parse at
  166,476,602 (256,652,642). No limit changed (the 1,048,576-element budget stays, owner ruling
  of 2026-12-01), so the 200 MB target is not reached: the model's own parameter table, 66 bytes
  an element, and the parse's other budgets, about 105 MB, remain; issue #875 tracks the path
  under 200 MB. `cxf_written_array_cost.rs` pins the per-element cost at 1x, 2x and 4x;
  `docs/host-responsibilities.md` restates the worst case term by term. Every diagnostic,
  refusal, content id and model is unchanged; the goldens are byte-identical.

## 0.6.0

Prepared 2026-12-01 on `development`; the release date is the date the `v0.6.0` tag is cut from
`main`. Every workspace member is 0.6.0, since GitHub #720 (issue #683). Nothing is published to
crates.io.

0.6.0 closes milestone M3: the verification product. One first-party way now says whether a sequence
does what its tests say. For a reader coming from 0.5.0: a compiled-schedule blob or a state
snapshot written by 0.5.0 is refused with `EngineVersionMismatch` (GitHub #720, issue #683). The
receipt names its engine as `oce_api::ENGINE_VERSION` (GitHub #621, issue #593). Tolerance mode adds
a port of LBNL funnel whose curves print as the pinned `pyfunnel==2.1.1`'s do, byte for byte, with
the `aligned-grid` envelope beside it (GitHub #687, issue #655), and the vector windows `within`,
`of`, `when` and the set's `envelope`, with the tolerance receipt (GitHub #682, #741; issues #656,
#684); commissioning windows compare on seconds since their start, and a vector receipt's record
caps are pinned (GitHub #840, issues #795, #827, #563, #843). The OBC §12 commissioning verifier
runs inside `oce-verify`: its note (GitHub #676, issue #657), the spec and point-mapping readers
(GitHub #704, issue #658), the closed `units/v1` table (GitHub #716, issue #659), the trend sources
(GitHub #729, issue #660), the vendored Building 33 trends (GitHub #761, issue #661), bind, run,
comparison and the commissioning receipt (GitHub #744, issues #662, #663), a reference sampled by
change of value (GitHub #790, issue #746), and `oce verify --commission` with the Building 33 worked
example (GitHub #757, #765; issues #664, #755). `oce-diff`, a new leverage crate, compares two
authoring models (GitHub #692, issue #665) or two loaded CXF documents (GitHub #715, issue #666) and
says whether two compiled blobs are the same (GitHub #723, issue #667), on the facade's
`inspect_blob` (GitHub #672, issue #448), with `oce diff` at the shell (GitHub #738, issue #668).
The `oce` tool also gains `id` (GitHub #673, issue #513), `import` (GitHub #688, issue #514) and
`check` (GitHub #842, issue #574), and `oce-author`'s `WireError` a stable code (GitHub #654, issue
#495). Event timing was checked against OpenModelica, with the divergences it found pinned (GitHub
#796, issues #670, #787), and changed where the owner ruled: a reset applies at the frame of its
event and none fires at frame 0 (GitHub #789, issue #768), an event input fires on every frame a
pulse upstream is true (GitHub #805, issue #800), and `Latch` and `Toggle` clear on `clr`'s rise
from its stored previous value (GitHub #821, issue #810). Every registered class is held to the
output kinds it declares at every frame (GitHub #834, issue #532). The CXF reader and the load were
hardened against hostile input across the milestone, among them the model-wide constructor budget
(GitHub #721, issue #700), the parameter kind and name rules (GitHub #754, #766; issues #734, #735,
#748), the reader's per-node cost (GitHub #848, issue #808) and a load that refuses a model with no
content id or no durable snapshot (GitHub #838, issue #817); each is an entry below. Against the
milestone's gate: every vector of the two in-repo library rules replays through the built `oce
verify` to its golden receipt (GitHub #573); the AHU-0016 reference mutants score as the vectors
note reads them (GitHub #565); the four OpenModelica exact-bit cases pass exact, a perturbed
synthetic trend fails at zero tolerance and passes within its stated band (GitHub #744), and the
funnel differential, the Building 33 day included, is byte-equal to pyfunnel as printed under
`%.16g` (GitHub #687, #765); and the receipt format is pinned by golden in place of the deferred
agent harness. The "ids agree" row moved to milestone M3b with the registry, `oce fetch` and the
library re-stamp (owner decision, 2026-11-09), and so did issues #517 and #569 (owner ruling of
2026-11-28). Issue #465, Enum columns in replay, left the milestone blocked (owner ruling of
2026-12-01): no loadable document carries an Enum boundary signal yet. The conformance kit's note is
in (GitHub #820, issue #669); its build moved out of M3 by the note's ruling. The workspace has 19
members, 10 publishable and nine private (`oce-diff` is the new one). 43 files of the fixture and
Tier-A provenance goldens (`tools/golden-gen/goldens`) and seven of the 46 whole-sequence Tier-2
traces moved since `v0.5.0`, in one pull request only, GitHub #789 (issue #768, owner ruling of
2026-11-22), which re-derived the references of the five reset- and trigger-timing classes and of
the seven G36 fixtures holding `PIDWithReset`.

### Release

- **0.6.0 closeout** (GitHub #867, issue #456). No version moves in this change: `development` has
  carried 0.6.0 since GitHub #720 (issue #683), so every workspace member, the internal path+version
  table, `Cargo.lock`, the descriptor's `oce-api-version:0.6.0`, the content-id pin's engine-version
  line, the blob and snapshot headers and every version-bearing golden already name it, and nothing
  is re-blessed. The changelog's unreleased section becomes this one. Eight references cited an
  issue as `GitHub #N` and now name the pull request beside it: `oce id`'s `(GitHub #513)` is
  `(GitHub #673, issue #513)`; the two `GitHub #700` are GitHub #721 with issue #700; "since GitHub
  #620" and "the vocabulary rule of GitHub #620" are GitHub #641 with issue #620; "the whitespace
  near miss of GitHub #587" is GitHub #619 with issue #587; and the two citations of the no-spelling
  message fix, `(GitHub #620)` and `(GitHub #602)`, are `(GitHub #623, issue #620)`, the pull
  request that made it. Five pull requests carried no entry of their own: GitHub #786, #801, #819
  and #820, the design notes for reset timing (issue #768), pulse event inputs (issue #800), the
  funnel on window-relative time (issue #795) and the conformance kit (issue #669), whose builds
  have entries of their own (the conformance kit's build moved out of M3), and the v0.5.0 sync-back
  merge GitHub #609, which carried no change. Stale statements the docs sweep corrected: the header
  table of `docs/design/compiled-schedule-blob.md` read the encoder version as `0, 5, 0` and now
  reads `0, 6, 0`; `docs/architecture.md`'s `oce-verify` row said no vector file or receipt reached
  the envelope arithmetic and omitted the commissioning verifier, its `oce-cli` row omitted `diff`,
  `verify --commission` and the `oce-diff` dependency, and its `oce-diff` row omitted the CXF
  adapter and `compare_blobs`, each now worded as `crates/leverage/README.md` has it; and
  `CONTRIBUTING.md` counted 12 publishable and five private members, now 10 and nine. No catalog,
  contract-schema, state-format, execution-ABI, blob-format, replay-format, vector-format or
  receipt-format revision changes; every one stays at 1.

### Facade

- **Breaking, in place: a load refuses a model with no content id or no durable snapshot**
  (GitHub #838, issue #817, owner ruling of 2026-11-28). The load's canonical and snapshot
  checks bounded size only, so a model could load whose `content_id` or `state_snapshot` was
  then refused.
  - **The refusal.** It is in the shared build tail, so every load path has it. A model with no
    canonical content id (an unnamed non-reserved block, an unregistered class, an enumeration
    with no descriptor, an inconsistent reference) is `OcError::ContentId`, carrying the
    `ContentIdError` `Engine::content_id` would return, at stage `Validation`, before any block
    is constructed. A model no durable snapshot can be taken of (a block or connector with no
    authored identity, two blocks under one IRI, a connector in none of its owner's ports, a
    stateful block with no registered state contract; no real load reaches the last, since no
    registry block is one, and a test-only block that reports no contract tests it) is
    `OcError::State`, carrying the
    `EngineStateError::IneligibleModel` `Engine::state_snapshot` would return, at stage
    `Projection`, the last refusal before the commit. `TooLarge` and `SnapshotTooLarge` stay the
    budgets' `resource-limit-exceeded`. The engine keeps its prior model.
  - **What it reaches.** Only a hand-built model, which no public load path builds. An
    unregistered class on one is now refused by the content id
    (`ContentIdError::UnregisteredClass`, stage `Validation`) rather than at instantiation
    (`OcError::Load`); a CXF document naming one is still refused at import (`ClassNotFound`).
  - **Measured.** Over 1,202 documents (every tracked `.json` and `.jsonld` file and the 164
    `open-control-library` CXF documents), loaded through both CXF entry points before and after
    the change: the same 145 load, each with a content id and a snapshot, no document reaches
    either refusal, and the recorded outcomes are byte-identical.
  - **So.** A model that loads has a content id and a durable snapshot, and `compile_blob`
    records the id of every loaded model.
  - **Tests.** An in-crate test that loads a hand-built graph to test something else names it
    through one helper, `tests::common::identified`, which gives each unnamed block `b<id>` and
    each unnamed connector `conn#<id>`: the synthetic names the facade already showed for them, so
    no parameter, point or topology path moves. The refusal has a case for each `ContentIdError`
    it can carry and for three causes of `IneligibleModel`, each with its receipt stage, the
    blocks built before it and the prior model kept; `anonymous_hand_built_model_is_not_durable`
    is now `anonymous_hand_built_model_is_refused_at_load`.
  - **Enum and String signals.** No load holds an Enum or String boundary signal: detached from
    every port it has no content id, and on a port the validator refuses its type. The facade's
    detached Enum/String frame probes are therefore gone, and the frame driver's Enum and String
    type and domain checks are tested in `oce-graph` on a hand-built executable, which needs no
    load. The facade keeps a test that such a boundary is refused, attached or not, and the
    output-slot order and `Debug` tests now run on loadable models.

- **Breaking, in place: `Topology` shares every identity instead of copying it** (GitHub #823,
  issue #814). `Engine::topology()` spelled a long endpoint identity once or twice for each
  reference on every call, and a wire's long source-port path was counted by no load budget: about
  100 GB at the admission limits (computed, not run).
  - **The types.** Every path, class, parameter name and label in `TopologyBlock`,
    `TopologyConnection`, `PassThroughPair`, `DeclaredInput`, `DeclaredOutput` and
    `Topology::external_inputs` is now an `Arc<str>` shared with the loaded model, where it was a
    `String`. A call costs a pointer for each reference. Only the synthetic `b<id>` and `conn#<id>`
    names of a hand-built model are spelled.
  - **Measured.** 0.00 copies of a long identity for each further reference, at the peak and in
    every byte requested, for all six shapes of `connection_endpoint_cost.rs`. Before: 1 for a
    fan-out, both ends long and boundary outputs, 2 for a boundary input fanned out and a
    pass-through (a fan-in's long block has short port IRIs, so it cost none).
  - **Unchanged.** The values, their order and their `Debug` text. `oce-diff`, `oce-verify`,
    `oce-author`, `oce-cli` and the tests that read these types change mechanically, and every
    golden they write is byte-identical.
  - **Not fixed by sharing.** A serialised `LoadedModel.model` still spells a fanned-out source
    point's key once for each wire through `ConnectionDto.from_point`: those are the format's
    bytes. It is measured (1.00 copy a wire) and documented in `docs/host-responsibilities.md`.

- **A parameter lookup among colliding hashes searches instead of scanning** (GitHub #823,
  issue #813). The facade's parameter path index is unkeyed, so a document can craft paths whose
  hashes collide, and a `get_param` or `set_param` compared its path with every colliding row.
  - **The change.** The rows of one hash are ordered by their paths' bytes, compared in parts and
    never spelled, with the row as the final tie-break, and a lookup halves them.
  - **Measured.** Under a hasher every path collides under, the most comparisons for a lookup at
    1,011, 2,021 and 4,041 rows are 12, 13 and 14. The old scan made one comparison for each row.
  - **Unchanged.** The first of two rows spelling one path is still the one found, and nothing
    depends on a per-process key.

- **`resume` re-checks the frozen schedule against the blocks it rebuilds** (GitHub #823,
  issue #791). `resume` keeps the load's schedule, which is sound only while no edit changes which
  inputs a block reads when it fires. `set_param` refuses every such edit it knows of, by a
  `Structural` rule or by the schedule-shape guard of GitHub #789. This is the second guard, for an
  edit neither knows about.
  - **The check.** It is the one the blob decoder makes of a blob's schedule: every connection
    into an input its consumer reads at emit must come from a block scheduled earlier. Otherwise
    `resume` returns `OcError::ParamStructural`. It names the block's first edited parameter in
    table order, which identifies the block rather than the edit that caused it: the host
    withdraws every pending edit to that block, or reloads.
  - **What it does not cover.** Block order only. The event plan (settled inputs, pulses into an
    event input's cone) is not re-checked; that is issue #824.
  - **What a refusal leaves.** The engine stays halted, with its pending edits, model, blocks, run
    state and schedule unchanged. A refused `resume` now also puts back the parameter values it
    had written into the model (before, a refused `resume` left them written there).
  - **Cost.** A pass over the blocks, connectors and connections, plus one `feeds_through` call for
    each input and output pair of every non-`[A]` block, no more than the load's own scheduling.
  - **Tests.** A test-only block whose feedthrough follows a non-`Structural` parameter, on a CXF
    and a hand-built load. Also the two scenarios the review of GitHub #789 found, with
    `set_param`'s guard bypassed.

- **Breaking, in place: a document's own defect is reported before the size of its labels**
  (GitHub #823, issue #817, owner ruling of 2026-11-28). The label budget of GitHub #816 ran
  inside attribute unification, so a document past it that also broke a validator rule (an
  unknown parameter, an inverted `Limiter`) reported `resource-limit-exceeded`.
  - **The order.** The budget is now its own pass, `oce_validate::check_label_budget`. It runs
    after the validator's rules and before the inventory and the canonical budget. So the order is
    unification's refusals, the validator's rules, labels, the canonical encoding, the build
    refusals, then the snapshot fit. Every refusal after the label check still loses to it, as
    before: the canonical budget, an unregistered class at instantiation, constructed blocks, an
    algebraic loop, run state, semantic resolution, projection errors and the snapshot fit.
  - **What moved.** `unify_attributes` no longer counts labels, so a caller of it alone must run
    `check_label_budget` to keep the bound. `unify_and_validate` runs the budget after `validate`
    and still rolls back on any refusal.
  - **Receipt stages.** A label refusal is now recorded at stage `Validation`, where it was
    `AttributeUnification`. No size refusal has a stage of its own: the docs name the stage each
    one runs in (`Validation` for labels and the canonical encoding, `Projection` for the snapshot
    fit).
  - **Measured.** Past the budget, nothing is copied for each connector before the check: 0.00
    copies of a label per further target, the same as before the move.

- **Breaking, in place: a model whose canonical encoding would pass 4 MiB is refused at load**
  (GitHub #816, issue #815, owner ruling of 2026-11-23). The canonical encoding, which every
  content id and blob id hashes and `canonical_content_bytes` returns, spells a block's relative
  name in every record that names it. So a long name a document writes once under a `@context`
  prefix made it about one copy per wire. 4,000 wires to a 256 KiB name took 1.84 s per content id,
  and the expansion budget admitted about 50 GB (computed, not run).
  - **The budget.** The load gate refuses a model whose encoding would take more than 4,194,304
    bytes, with `OcError::Validate` carrying one `resource-limit-exceeded` error that names the
    length. The check runs after the validator's rules and before any block is constructed.
  - **How it is counted.** From the records in the order the model lists them, with the encoder's
    counting pass. Nothing is encoded, sorted or hashed, and no name's bytes are read, so the check
    costs the records whatever the names' length.
  - **Where it applies.** Every CXF load. `Engine::resume` does not re-check: an edited string
    parameter is the host's own bytes, entered once.
  - **Corpus.** The largest tracked or `open-control-library` model encodes 64,458 bytes, and no
    model in the corpus is refused.
  - **Purpose.** It bounds what a content id, a blob's id and `canonical_content_bytes` hash or
    return, and the time they take. The snapshot has a check of its own (next entry).
  - **Lookups.** A record's block name is now found by the block's index, and a pass-through's
    boundary input by its shared allocation, rather than by comparing the name.

- **Breaking, in place: a model whose durable snapshot would pass 64 MiB is refused at load**
  (GitHub #816, issue #815, owner ruling of 2026-11-23). A snapshot spells a block's IRI in every
  connector key that names the block, and a boundary input's IRI in every input it drives. So a
  long identity a document writes once could make a loaded model's snapshot pass
  `MAX_SNAPSHOT_BYTES`, and every `Engine::state_snapshot` of it was refused (`SnapshotTooLarge`).
  The canonical encoding does not count all of these terms: a boundary input's targets and an
  unwired port cost it nothing.
  - **The check.** The load counts the snapshot the model would write, plus the 8 bytes the previous
    frame's time adds once a frame has run, with the codec's counting writer and against the
    existing cap. No new number. It refuses past the cap with `OcError::Validate` carrying one
    `resource-limit-exceeded` error that names the length. It is the last refusal before the engine
    commits.
  - **What it guarantees.** A model that loads can be snapshotted, at load and after any frame. The
    one exception: a host's later `set_param` and `resume` that lengthen a `String` parameter can
    still have their snapshot refused, because those are the host's own bytes.
  - **What it costs.** It counts, never writes. The manifest's keys share the model's allocations,
    and two keys naming one block now compare by pointer, never by reading its IRI; that also speeds
    every snapshot's sort. The check's cost is pinned flat in the path's length.
  - **Corpus.** The largest tracked or `open-control-library` snapshot is 543,073 bytes, and nothing
    is refused.

- **A load holds each long identity once, however many wires, ports or boundary targets name it**
  (GitHub #812, issue #811). A document can spell a long IRI once, under a `@context` prefix,
  and name its node from any number of short nodes. The facade then held a copy of that IRI for
  each reference: every `ConnectionDto` copied its source point's key, every `PointDto` its owner
  block's key, and the inventory and the projection built and hashed a boundary input's path again
  for each input it drives. One `Constant` with a 64 KiB IRI fanned out to 256 `Abs` blocks, a
  161 KB document, was held at 17.4 MB. An 8 MiB document projects to about 3 GB at that length,
  and to about 50 GB per copy at the longest IRI the expansion budget admits (1.3 MiB, 37,600
  edges); both figures are computed, not run.
  - **What changed.** A key is built once per point and once per block and shared by every
    record that names it. A walk over the connectors recognises a boundary input's further
    targets by the address of their one shared path allocation, so it never copies or hashes the
    path again. Equal address and length mean equal text; a separate allocation is still compared
    by its text.
  - **Measured** (debug, `allocation-counter`), as copies of the identity per further reference,
    for six shapes: fan-out, fan-in, both ends long, a boundary input fanned out, boundary outputs,
    and a boundary input passed through. The reader's peak and graph, the `LoadedModel`, the
    engine, the load's peak and every byte the load requests are 0.00. Before, the `LoadedModel`
    held 1 copy per reference (2 with both ends long), and the load requested 2 copies per
    boundary target.
  - **Breaking, in place:** `DomainKey`'s field is now `pub Arc<str>` (it was `pub Box<str>`).
    `DomainKey::new` takes `impl Into<Arc<str>>`, and `as_str` is unchanged. The key compares,
    hashes and serializes as its text, so every DTO's serialized bytes are unchanged. A host
    that read `key.0` as a `Box<str>` reads it as an `Arc<str>`. Sharing is the reason: a shared
    key is what lets a `ConnectionDto` and a `PointDto` name a point without copying its IRI.

- **A content id costs its records, whatever the names they repeat** (GitHub #812, issue #811).
  Every canonical record held its own copy of each block name it carried, and the id hashed a
  `Vec` of the whole encoding. That came to two copies of a long name for each wire that names
  its block, four with both ends long. The records now borrow the names from the model, and the
  encoding is written straight into SHA-256.
  - The canonical bytes, and therefore every id, are unchanged. A test keeps the old builder as
    its reference and compares bytes for every fixture that loads and for generated graphs.
  - Measured: `content_id` and `compile_blob` peak and request 0.00 copies per reference.
    `canonical_content_bytes` costs the bytes it returns and nothing more.
  - A wired port is found in a table built once, not by searching its owner's port list for
    every wire. That search was quadratic in the width of a block whose every port is wired.

- **A state snapshot or checkpoint shares each block's IRI across its manifest** (GitHub #812,
  issue #811). Every connector key in the execution manifest copied its block's IRI, and every
  connector entry copied its path and labels. A snapshot peaked at 6 to 82 copies of a long IRI
  per reference, and a checkpoint at 3 to 44. The keys and entries now share the graph's
  allocations, and the manifest is counted before it is written into a buffer of exactly its
  length.
  - What is left per reference is the format's own bytes, which spell the IRI in every key and are
    capped at `MAX_SNAPSHOT_BYTES`. Measured: a snapshot's peak is at most 4 times its bytes per
    reference and a checkpoint's at most 1 times. The bytes are unchanged.

- **The parameter table holds each block's IRI once** (GitHub #809, issue #807). The table
  `Engine::params` returns spelled each parameter's dotted path and kept it twice, as the row's
  path and as its index's key, three times the block's IRI a parameter once the first had grown:
  16 `PID` instances under 8 KiB IRIs left 5.6 MB held by the engine and its load report, 43
  times the IRI an instance, 33 of them the table's. Each row now holds its block's IRI shared
  with the model and its name, and the index the hash of each path beside its row, sorted. The
  hash is the crate's `StableHash` (FNV-1a over 128 bits) fed one byte at a time, so a row hashed
  in parts and a lookup hashed whole are the same fold whatever the toolchain, and the index is
  the same on every load; it only chooses which rows a lookup compares, nothing iterates it, and
  `ParamTable`'s `Debug` now prints the rows alone. A path is spelled when `ParamTable::iter`
  hands it out. Nothing a host sees changes: `iter` and `to_vec` give the same paths in the same
  order, `get_param` and `set_param` find the same row, the first of two that spell one path
  (`urn:a` with `b.c` and `urn:a.b` with `c`), and rows whose hashes collide are told apart by
  their parts. Measured, the same instances leave 1.3 MB, about 4.3 times the IRI an instance,
  for the block and its ports (`oce-api` `params/path_index_tests.rs`;
  `cxf_instance_path_cost.rs` pins the held bytes at 4, 8 and 16 KiB IRIs).

- **`BlobSummary` says whether this build accepts the blob: `decode_refusal`** (GitHub #699,
  issue #680). `oce_api::inspect_blob` returned a summary for some blobs the engine refuses to
  run (a wrong class signature hash, a wrong initial-state CRC), and the facade had no other
  function that reads blob bytes, so `inspect_blob(bytes).is_ok()` written as a gate admitted a
  blob the target refuses. The owner ruled for a field on the summary, over a separate
  `check_blob` function and over documentation alone.
  - **The field.** `BlobSummary::decode_refusal: Option<BlobError>`, and the same field on the
    core's `oce_graph::blob::Summary`. `None`: this build's full decoder
    (`oce_graph::blob::decode`, which `Executable::from_blob` runs) accepts the bytes. `Some`:
    this build refuses the blob, and the value is the decoder's own first refusal for those
    bytes. So `Ok` with no refusal is acceptance by this build, `Ok` with a refusal describes a
    blob this build refuses, and the acceptance check is
    `matches!(inspect_blob(bytes), Ok(s) if s.decode_refusal.is_none())`. `BlobError` is the
    facade's existing re-export, the type `OcError::Blob` wraps.
  - **Where it comes from.** The decoder, not a second set of checks: `decode` is now its
    framing and structural pass followed by one building function (its steps 7 to 10), and
    `inspect` calls that same function over the same framed bytes, keeps the refusal and drops
    what was built. It is computed in the core so that the checks, the building pass and the
    lists run in one fixed order over one framing: a refusal of the summary still allocates
    nothing, and the decoded executable is freed before the lists are allocated. The schedule
    never ticks. An unregistered class and a class index outside the class table stay refusals of
    the summary itself (`Err`), by the owner's ruling, and are never reported in the field.
  - **Cost, restated.** A summary used to cost its lists alone (at most 2 bytes held per blob
    byte in the core, 4 requested in the facade). It now costs the decoder's building pass
    first: exactly `decode`'s allocations for the same bytes, freed, then the lists. The peak is
    the larger of the two, not their sum. The building pass is not bounded by the blob length:
    it includes the state the blocks declare (at most `MAX_STATE_WORDS`, 32 MiB; a 287-byte blob
    whose one block owns the whole state budget holds it while it is checked) and what block
    constructors allocate from parameters, which is capped per block (up to about 8 MiB) but not
    across the model, so a 4,003-byte blob of 64 `TimeTable` blocks peaks at 536,903,536 bytes
    (GitHub #721, issue #700, adds a model-wide budget). Until then, do not run `inspect` or
    `inspect_blob` on untrusted bytes without your own memory limit. (That budget has since
    landed, and the
    building pass is bounded: see the constructed budget under Execution core.) Measured, as multiples of the blob length:
    1.55 to 21.59 for the 46 goldens (their lists are 0.17 to 0.41), 26.62 for the densest
    accepted shape measured, 3.33 for 500,000 empty-path outputs (lists 1.33), 5.12 for 100,000
    minimal instances (lists 0.80). The 2 and 4 bounds still hold for the result. A refusal
    (`Err`) still allocates nothing.
  - **Evidence.** The test support through which every summary test reads a summary now
    requires the core's and the facade's `decode_refusal` to equal what `decode` returns for the
    same bytes, so the bit-flip suites, the hostile-bytes suites and the 10,000 seeded mutations
    all hold the field to the decoder. All 46 goldens, fresh and checked in, have no refusal.
    `tests/blob_summary_acceptance.rs` requires the exact error for the nine refused blobs it
    had and for fifteen more that reach the remaining refusals of the decoder's later steps,
    reports the decoder's first refusal of a blob with four defects and then the next as each
    is repaired, and shows a summary refusal is never reported as a decode refusal.
    `tests/blob_summary_allocations.rs` requires, for every golden and seven other shapes, the
    summary's allocation count to equal `decode`'s plus one per non-empty list and its peak to
    equal the larger of `decode`'s peak and the lists' bytes. `oce-graph`'s
    `tests/blob_summary.rs` flips every bit after the engine version of two goldens through the
    core reader alone, and passes against the `no_std + alloc` build.
  - No blob byte, content id, refusal or refusal order changes, and no golden moves: the 46
    summary goldens spell what a blob records about itself, and the verdict, which is this
    build's and is `None` for every one of them, is asserted beside the comparison instead of
    being written into them. Documented in
    [inspecting a blob](docs/compiled-schedule-blob.md#whether-this-build-accepts-the-blob).

- **`Topology` carries the boundary facts the content id encodes, and the root id** (GitHub
  #702, issue #701). Two loaded documents that differed only in a boundary's unit, quantity,
  display unit, type or an input's bound had different canonical content ids and equal
  `Engine::topology()` snapshots, so nothing built on the view (`oce-diff`'s CXF adapter, issue
  #666) could report a changed interface. Owner ruling of 2026-11-21: the view gains exactly
  those facts, additively on its `#[non_exhaustive]` structs.
  - **`Topology::boundary_inputs`**, a list of the new `DeclaredInput`: one per executable
    boundary input, in UTF-8 path order, with `path`, `value_type`, `min` and `max` exactly as
    the `InputDefinition` of the same input has them (the exact type; the effective acceptance
    domain, not the declaration's bounds) and the declaration's `quantity`, `unit` and
    `display_unit`, named as on `PointInfo`. An input that feeds only a pass-through is listed;
    a declared input nothing reads is not, as in `Engine::input_definitions`.
  - **`DeclaredOutput`** gains `value_type` (the driving connector's exact type, the one
    `FrameSlots::output_types` reports) and `quantity`, `unit` and `display_unit` (the
    declaration's after §7.10 unification; for a pass-through, the declared node's own). An
    output's bounds are not carried: the engine enforces neither and the id leaves both out.
  - **`Topology::model_id`** is the root identity, equal to `LoadReport::model_id` and empty
    before a load. It cannot be derived from the block paths: in the 12 one-block documents of
    the corpus the longest prefix the blocks share is the block's own path. That every IRI is
    written under the root is the modelica-json convention, not something the loader checks:
    a document may name a block anywhere, an engine export carries the exporter's fixed root,
    and a model with no root `@id` has a synthetic key.
  - **Equality.** `Topology`'s `==` now reads `model_id` and `boundary_inputs` too, and a
    `DeclaredInput`'s bounds compare by bits like a block's Real parameters (`-0.0` is not
    `0.0`, as in the id). No derive changed and nothing is serialised: the view stays plain
    owned data with `Debug`, `Clone` and `PartialEq`. The view reads a boundary's labels
    through the id's own extraction (`content_id::graph::labels`), so the two cannot drift.
  - **What it proves.** Equal topologies now imply equal content ids, for the whole id. The
    converse does not hold: a topology also carries the instance namespace, the root id and the
    loader's order. `tests/topology_content_bytes.rs` holds the claim itself: a second
    implementation of the `OCECANON` encoding rebuilds the id's bytes from a `Topology` alone
    (names and collisions, fan-out, drivers, blocks, sorted parameters, class signature hashes,
    connections) and must equal `Engine::canonical_content_bytes` for every loadable CXF
    document under `crates/` (116 in the engine crates' fixtures, a pinned count beside the 74
    the loader refuses; 20 more in the leverage crates', held to a floor), for a constructed
    nested-composite fan-out and for two blocks whose names collide across namespaces.
    `src/content_id/topology_agreement_tests.rs` compares every boundary record of the id with
    the view, destructured exhaustively so a new id field does not compile until the view
    carries it, over the 47 corpus documents and the four content-id examples (188 inputs, 137
    outputs); `tests/topology_boundary.rs` moves the topology with each named boundary edit
    that moves the id, Real and Integer bounds alike; `tests/topology_boundary_corpus.rs` does
    it over the corpus (449 loading variants) and holds the root id to the load report's.
  - **Unchanged.** A read-only view: no content id, blob, golden, export byte or format moves,
    and the workspace version stays. One case no document reaches changed: a declared output
    whose driving connector is out of range, which the load gate refuses, is now absent from
    `boundary_outputs` (it has no type to report) where it was listed with a `conn#` path.

- **`oce_api::inspect_blob` reads what a compiled-schedule blob records about itself** (GitHub
  #672, issue #448). It is the accessor a blob comparison needs (`oce-diff`, design note
  decision 15): a leverage crate may not call `oce_graph::blob`, and the facade exposed only
  `Engine::compile_blob`.
  - **What it returns.** A `BlobSummary`, owned and `#[non_exhaustive]`: `format_version`,
    `engine_version` (an `EngineVersion`), `content_id` (the header's 32 digest bytes read back
    as an `Option<ContentId>`; `None` when they are all zero, which only a hand-built model
    records), `classes` (`BlobClass`: class path and the recorded signature hash, in blob order),
    `instances` (`BlobInstance` per block: `block`, `class` as an index into `classes`,
    `stateful`, `state_words` and `initial_state_crc`), the boundary `inputs` and `outputs` paths
    in slot order, and `target_bound`.
  - **A summary is not acceptance.** The reader is the decoder's own framing and structural pass
    (its refusal steps 1 to 6), by the same code, so those refusals are identical; a blob of
    another engine version is `EngineVersionMismatch`. After them it refuses only a class this
    build does not register (`UnknownClass`: `target_bound` is read from this build's registry)
    and a class index outside the class table (`InstanceMismatch` with `ClassIndex`). It compares
    no signature hash, constructs no block, allocates no state and executes nothing. So a blob
    whose class hash or initial-state CRC is not this build's has a summary that shows it, where
    `decode` refuses the blob. Refusals are the existing `BlobError`, wrapped as `OcError::Blob`.
  - **In the core.** `oce_graph::blob::inspect` returns a `Summary` (`SummaryClass`,
    `SummaryInstance`) whose paths borrow from the bytes and whose content id is the raw
    `Option<[u8; 32]>`; it builds `no_std + alloc`. Every check runs before anything is
    allocated, so a refusal allocates nothing; a summary costs the four lists it returns, at most
    2 bytes per blob byte. The facade's owned copy adds one `String` per non-empty path and
    requests at most 4 bytes per blob byte (requested bytes, not allocator overhead). The
    content-id and `target_bound` rules are one helper each, shared with `decode`.
  - **Evidence.** 46 new goldens, `crates/oce-api/tests/fixtures/blob_summary/*.json`, one summary
    per blob golden, compared byte for byte in every determinism and platform cell and re-blessed
    by `OCE_BLESS_BLOB=1`; they carry the engine version, so a version bump moves them with the
    blobs. `tests/blob_summary.rs` holds each summary to what the test-side writer derives from the
    decoded executable, to the engine's content id and to the content-id pin, and flips every bit
    of every class hash and initial-state CRC of one golden and requires exactly that field to move
    (the decoder refuses those blobs; it accepts a changed content id or I/O path, which the
    summary also shows). `tests/blob_summary_acceptance.rs` summarises nine blobs the decoder
    refuses after its structural pass and pins the two refusals the reader adds.
    `tests/blob_summary_hostile.rs` feeds the hostile-bytes defects, every pair of header defects
    and 10,000 seeded mutations through both readers and requires the decoder's identical error for
    every structural refusal. `tests/blob_summary_allocations.rs` pins zero allocations for every
    kind of refusal, the allocation count for every golden and the peak ratios. `oce-graph`'s
    `tests/blob_summary.rs` checks the core reader against `decode`, and passes against the
    `no_std + alloc` build. The facade-contract check's positive control compiles a host-side use.
  - No blob byte, existing golden, content id or refusal changes. Documented in
    [inspecting a blob](docs/compiled-schedule-blob.md#inspecting-a-blob).

### Execution core

- **Breaking, in place: `Latch` and `Toggle` clear on `clr`'s rise, and store `clr`'s previous
  value** (GitHub #821, issue #810). Both blocks read a `clr` that was true at a frame as
  rising, whatever it was before: their state held no previous `clr`. That is the same output
  for a level, and wrong where `clr` is true between sample instants and false at one (a
  negated `SampleTrigger`): a latch set at an instant was cleared at the next frame, where
  Modelica keeps it. `Latch.mo` is `when {clr, u} then y = not clr and u`, documented as "The
  output remains `true` until the clear input `clr` rises from `false` to `true`"; `Toggle.mo`
  ends with `elsewhen clr`. Now state word 1 of both is an event word, `u`'s settled-rule `w` at
  the last frame in bit 0 and `clr`'s in bit 1, and `when clr` fires on `clr`'s rise from it.
  `state_len` stays 2 and `state_contract_revision` 1 (in place; the workspace is already 0.6.0
  and `engine_0_5_0_artefacts.rs` refuses 0.5.0 artefacts). A restored event word above 3 is
  `InvalidBlockState`. A snapshot a 0.6.0 build wrote before this change restores with bit 1
  clear, so a `clr` true before it reads as rising once, at the first frame after the restore.
  No output of any G36 fixture, trace, golden or outputs-only digest changes, and no blob byte.
  Seven run digests in `blob_frame_digests.tsv` are re-blessed because they fold the state words
  and those fixtures hold a `Latch` whose `clr` is true at some frame: `ahu_economizer`,
  `cooling_only_controller`, `generic_time_suppression`, `multizone_vav_freeze_protection`,
  `multizone_vav_plant_requests`, `multizone_vav_relief_fan`, `multizone_vav_relief_fan_group`.
- **Breaking, in place: labels past 8 MiB after unification are refused at load** (GitHub #816,
  issue #815, owner ruling of 2026-11-23). §7.10 unification gives an output's `unit` and
  `quantity` to every input it drives. The inventory, the projection, the point list, the state
  manifest and the export then hold or write a copy per input. A long label spelled once on an
  output driving many inputs was therefore copied for each of them: about 94 GB of export and
  380 GB held at the admission limits (computed, not run).
  - **The budget.** `unify_attributes` now refuses a document whose connectors and declared boundary
    outputs carry more than 8,388,608 bytes of `unit`, `quantity` and `displayUnit` once propagation
    is done. Each connector counts for itself, so a propagated label counts exactly as the same
    label written on each connector.
  - **The refusal.** One `resource-limit-exceeded` error naming the total, with no subject, and the
    propagation is rolled back. It comes after the non-finite, crossed-bound, conflict and
    propagated-crossing refusals, any of which refuses the document alone.
  - **What is not counted.** No other attribute set carries text, and the semantic layer's
    `description` and `controlledDevice` are never set from a document.
  - **It pre-empts later refusals.** Because it runs during attribute unification, a document past the
    label budget that also has, for example, an unknown parameter or an algebraic loop now reports
    `resource-limit-exceeded` where it reported its own defect before. Moving the check after
    validation is issue #817.
  - **Corpus.** The largest tracked or `open-control-library` model carries 274 bytes of labels, and
    no model is refused.

- **The validator handles a boundary input's path once, not once for every input it drives**
  (GitHub #812, issue #811). Two `oce-validate` steps repeated work for every input a boundary
  input drives. The map that resolves a diagnostic's subject to its connector hashed every
  connector's path. The combined-domain check looked up its path group by text for every input,
  and searched `external_inputs` for each. A boundary's fan-out therefore cost its path's length
  for each input, or quadratic time for the search. Both steps now find a repeat of a path's
  shared allocation by its address, compare text only for a new allocation, and use a set for
  `external_inputs`. No diagnostic or order changes; the map still resolves a path to the last
  connector that carries it.

- **An event input fed by a pulse fires on every frame the pulse is true** (GitHub #805, issue
  #800; owner rulings of 2026-11-22 on design note
  [Event inputs fed by one-frame pulses](docs/design/pulse-event-inputs.md), option (g), the
  settled-value rule). **Breaking, in place:** the outputs of models that still load change
  wherever a pulse or a sample reaches an event input and is true on consecutive frames, or a
  pulse reaches one through `Not` or through logic with a level. A `Logical.Change`,
  `Integers.Change`, `Edge` or `FallingEdge` holds `true` for a frame where Modelica's pulse lasts
  an instant, so a `Change` true on two consecutive frames was one rising edge to the input and
  Modelica fires twice. Now load classifies the stateless Boolean logic upstream of each event
  input (its cone) down to samples (`SampleTrigger`), primitive pulses, levels and fallback leaves
  (any `Pre`, and anything a chain of blocks connects to a pulse, a sample or a `Pre`), and each
  frame evaluates the cone twice more: `w` with pulses and samples false, `s` with pulses false.
  The input fires on `(v and not w(k-1)) or (not v and s)` and the block stores `w` where it stored
  the previous trigger. A cone with a fallback leaf, every cone with no pulse or sample, every
  event input of a block with any event input on a fallback cone (a consumer with any fallback
  event input keeps today's rule on all of them, frame 0 included), and every event input of a
  block whose data inputs a pulse, sample or `Pre` reaches (data cones are not traced), keep the
  rising edge bit for bit (all 46 G36 traces, the goldens and the blob outputs
  are unchanged). The consumers are `OnCounter.trigger` and `.reset`, the `.trigger` of
  `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `IntegratorWithReset` and
  `PIDWithReset` (PI, PID), `Latch.u` and `.clr`, `Toggle.u` and `.clr`, and
  `TimerAccumulating.reset`; a block with two runs its `when` once per iteration that fires, with
  that iteration's values (`OnCounter`'s `reset`; `Latch` and `Toggle` clear in the first and set
  in the second when `clr` is a pulse, as Modelica does). `DVG-000001` and `DVG-000002` are
  resolved. The plan adds no scheduling edge and no algebraic loop; the blob decoder derives it
  from the wiring it validates, so no blob byte changes; `state_len` and every
  `state_contract_revision` stay as they are. A snapshot written by a 0.6.0 build before this
  change still loads: its stored words hold the frame value where `w` is now expected, so at
  most one event merges at the restore boundary, none is counted twice.
- **At the first frame an input fed by a pulse or a sample goes from initialisation to settled;
  `SampleTrigger` is `true` there only on an instant** (GitHub #805, issue #800, decision 3 as
  revised by the owner on 2026-11-22 after the pinned-class probes `InitNegatedPilot` and
  `InitMixturesPilot`). **Breaking, in place.** At frame 0 the event plan evaluates a fourth value,
  `i`, the cone with pulses at their frame value (the initialisation pulse) and samples false; the
  input goes `i -> w -> s` and `OnCounter`, `TriggeredSampler`, `TriggeredMax`,
  `IntegratorWithReset`, `PIDWithReset` and `TimerAccumulating.reset` fire on
  `(w and not i) or (s and not w)`: a sample instant at the start fires, as OpenModelica fires
  `when sample(...)` there, and so does `Not(Change(x))` with `x(0) = true`; a `Change` or `Edge`
  true at initialisation, a level and a fallback cone fire nothing, as before.
  `TriggeredMovingMean` samples for `initial()` and once more when its input fires there; `Latch`
  and `Toggle` run their initial equations on `i`, then their `when`. `SampleTrigger`'s own frame-0 output is
  `true` only when the start is an instant (within `1e-9 * period`); before, it was `true` at any
  start at or after its phase, so `Pre(SampleTrigger)` fired at frame 1 after an off-grid start.
- **`SampleTrigger` warns once when a frame spans more than one of its instants** (GitHub
  #805, issue #800, decision 2): the frame fires once for all of them, a host-cadence
  violation. The mark lives in the block's state word (an index, `-1` before the first instant,
  or `-(index + 2)` once warned), so a snapshot carries it; `validate_state` accepts exactly that
  domain. A load, or a `resume` after `set_param`, seeds the word again and re-arms the warning.
  Three blob run digests move with the stored words (`blob_frame_digests.tsv`:
  `multizone_vav_supply_fan`, `multizone_vav_supply_temperature`,
  `trim_and_respond_have_hol_false`); a new outputs-only table recorded before the change
  (`blob_frame_output_digests.tsv`) shows every output unchanged.
- **API for the rule** (GitHub #805, issue #800). **Breaking, in place:** `EvalContext` gains the
  public field `initial` and `RunState` the public fields `shadow_w`, `shadow_s`, `shadow_i` and
  `shadow_scratch`, so a struct literal of either no longer compiles; a direct `eval_tick` caller
  now sets `initial` (true on the first frame after the state was seeded). Added: `oce_blocks`'s
  `Block::settled_event_inputs`, `Block::event_signal` and `EventSignal`, `Ctx::with_initial` and
  `Ctx::is_initial`, which the frame driver sets on its first frame; `oce_graph`'s
  `Schedule::events`, `EventPlan`, `ShadowSource` (whose `Pulse` carries its connector),
  `needs_plan`, and `EventPlan::census` with `ConsumerCensus`, which report the path every event
  consumer of a model takes (settled, a fallback, the rising edge) for tests and documentation;
  `oce-api`'s `settled_rule_census.rs` pins it over the crates' documents. `set_param`'s schedule-shape guard also compares the
  settled inputs and the event signal; no parameter edit changes either.

- **A reset applies at the frame where its trigger rises** (GitHub #789, issue #768; owner
  ruling of 2026-11-22, "fix both to match Modelica"; design note
  [Reset timing at the event](docs/design/reset-timing.md)). **Breaking, in place:** the outputs
  of models that still load change at every reset frame. `Reals.PIDWithReset` (PI and PID
  modes), `Reals.IntegratorWithReset` and `Integers.OnCounter` applied a `when` event in their
  state update, so the frame where `trigger` (or `OnCounter`'s `reset`) rose emitted the value
  from before the event and the reset showed one frame late. Modelica's `when trigger then
  reinit(...)` applies it at the instant. Now that frame emits the value after the event,
  computed from its own inputs: `IntegratorWithReset` emits `y_reset_in`; `PIDWithReset`
  back-solves the integrator to `y_reset - (P + D)` from the frame's terms and emits through the
  normal path, `P + D + (y_reset - (P + D))` (which can differ from `y_reset` by an ulp); the
  integrators store the reset value with no Euler step, so their state from the next frame on is
  unchanged. `OnCounter` emits the new count at the frame of the event. Goldens re-blessed: 7 of
  the 46 G36 determinism traces (the fixtures holding `PIDWithReset`), the golden-gen references
  re-derived without the engine, 3 compiled-schedule blobs (byte total unchanged), 7 run digests,
  `oce-replay`'s two `cooling_only_controller` trace goldens, the authority-claims projection
  and the Building 33 derivation (`derive_valve.py`; 4 of its 74 frames move to 0, as the
  continuous model gives, and 4 frames are appended). No `state_len`, layout or revision
  changes; the workspace is already 0.6.0, so no version bump is owed (standing rule 10).

- **No event fires at frame 0** (GitHub #789, issue #768). **Breaking, in place:** the outputs of
  models whose trigger is true at frame 0 change, and a blob compiled before this change that
  holds `TriggeredSampler` is refused with `BlobError::InitialStateMismatch` (its initial
  previous-trigger word was `false`). Frame 0 is initialisation, where a
  `when` without `initial()` is inactive. `PIDWithReset` and `IntegratorWithReset` reset there
  when the trigger was already true, `Discrete.TriggeredSampler` sampled `u` instead of emitting
  `y_start`, and `Discrete.TriggeredMax` emitted `max(u, abs(u))` instead of `u` (so a negative
  `u` or `-0.0` lost its sign). Now a trigger true at frame 0 only becomes `pre(trigger)` for
  frame 1, and the first event is its next false-to-true transition. `TriggeredSampler` seeds
  its previous-trigger word `true` (its `state_len` is unchanged and the word stays a canonical
  Boolean; the initial-state CRC of the two blobs holding it moves). `Change`, `Edge` and
  `FallingEdge` keep their initialisation value at frame 0.

- **Event inputs feed through, and feedback into one is an `algebraic-loop` naming the delay**
  (GitHub #789, issue #768; owner ruling of 2026-11-22). **Breaking, in place:** to emit the
  value after the event, `PIDWithReset` reads `trigger` (PI, PID), `IntegratorWithReset` reads
  `trigger` and `y_reset_in`, and `OnCounter` reads `trigger` and `reset` at emission, so those
  inputs now feed through to `y`: the block waits for their producers, and a model whose output
  reaches one of them, such as `y -> GreaterThreshold -> trigger` on a reset PI or a counter that
  resets itself through `GreaterEqualThreshold`, is refused at load with `algebraic-loop` (it
  loaded before, with the event one frame late). The record of that input names the remedy:
  `CDL.Logical.Pre` on the path into a Boolean event input, or `CDL.Discrete.UnitDelay` on the
  path into `y_reset_in` (a one-frame delay only when its `samplePeriod` equals the host frame
  period and frames land on its grid). The delay makes the model load and delays that input's
  events by one frame; it does not reproduce the previous engine's output (the execution profile
  states exactly what it does reproduce). No tracked document, vendored translation or
  `open-control-library` document is refused. A blob compiled before this change whose schedule
  fires such a block before its event input's producer is refused with
  `InvalidSchedule { fault: EmitBefore }`. New surface: `oce_blocks::EventInputRole`,
  `Block::event_input_role` (default `None`), `oce_graph::event_input_remedy`, and the
  `event_inputs` field of `BuildError::AlgebraicLoop`. `PIDWithReset` in P mode is unchanged.

- **`set_param` refuses a value that changes the block's schedule shape** (GitHub #789, issue
  #768). **Breaking, in place:** `resume` re-instantiates the edited blocks but never recomputes
  the schedule, and `PIDWithReset.controllerType` now decides whether `trigger` feeds through to
  `y`: in PI and PID it does (the reset applies at the frame of the event); in P and PD it does
  not (decision 10 of the [design note](docs/design/reset-timing.md): no integrator, no reset),
  and P, holding no state, reads it when it fires while PD never reads it. A model loaded as PD
  with a trigger producer declared after the controller ran a one-frame-late reset after an edit
  to PI, and a feedback model a fresh PI load refuses ran. `Engine::set_param` now instantiates
  the edited block as `resume` would, with every pending edit of that block applied, and refuses
  with `OcError::ParamStructural` when its port counts, feedthrough, the inputs it reads when it
  fires or an input's event role differ from the scheduled instance (one constructor call and
  `O(inputs x outputs)` comparisons per edit). Refused now: `PIDWithReset.controllerType` between
  {P, PD} and {PI, PID}, and between P and PD (refused even on a model without feedback, where
  it would be harmless: P reads `trigger` when it fires and PD never does, and one rule judged on
  the block alone keeps a halted edit consistent with a fresh load). PI and PID stay
  interchangeable, every other
  parameter of every class is unaffected (a registry sweep of every class and settable scalar
  parameter over a value grid finds no other value-dependent shape), and `CDL.Reals.PID`'s
  `controllerType` stays settable in every direction. The engine stays halted with its pending
  edits unchanged. The `ParamStructural` message now also covers a value that changes the
  block's schedule shape (its feedthrough, or which inputs it reads when it fires). The earlier note that no edit a subject admits can meet `param-structural`
  on an `oce-verify` mutant no longer holds for a mutant that changes a reset PID's mode. A
  compiled-schedule blob has no parameter edit, so it was never affected.

- **The constructed budget lives in `oce-blocks`, beside what it counts** (GitHub #788, issue
  #722). `ConstructedBudget` and `MAX_CONSTRUCTED_WORDS` move from `oce-graph` to `oce-blocks`
  (beside `Block::constructed_words` and `MAX_CONSTRUCTION_PEAK_BYTES`), so the CXF resolver and
  the validator, which do not depend on `oce-graph`, charge with the one accumulator the blob
  decoder and the facade use. `oce-graph` re-exports both under their old paths. The method
  `ConstructedBudget::charge_instance`, which names a model's instance in a `BuildError`, is now
  the free function `oce_graph::charge_instance(&mut budget, model, id, block)`: a type cannot
  carry a method of a crate it does not depend on. The value (4,194,304 words) and every refusal
  of the blob decoder and the model build are unchanged; the code moved, so no `no_std` build,
  firmware image, blob byte or golden changes.

- **An enumeration is named by its canonical class path, and by nothing else** (GitHub #779,
  issues #762 and #637; the owner's ruling of 2026-11-22). **Breaking, in place:** a CDL
  enumeration was matched by the last segment of its path, so `controllerType` written
  `SimpleController.PD`, `Foo.SimpleController.PD`,
  `Buildings.Controls.OBC.ASHRAE.G36.Types.SimpleController.PD` (no such G36 type) or
  `Modelica.Blocks.Types.SimpleController.PD` (another library's enumeration) loaded as CDL `PD`
  with the canonical spelling's content id, and an `isOfDataType` such as
  `http://example.org#Buildings.Controls.OBC.CDL.Typos.ZeroTime` typed a parameter `ZeroTime`
  (issue #637), while one naming nothing typed nothing and the value loaded as written. Each is
  refused now, `unknown-enum-type`, once, on the parameter or the guard's node, naming the
  canonical path expected and quoting the written path by its excerpt, made visible:
  ``enumeration `Foo.SimpleController` is not written under its canonical class path; write
  `Buildings.Controls.OBC.CDL.Types.SimpleController.<member>` ``.
  - **One identity.** `oce_model::enumeration_class_by_path` (new; `enumeration_class_by_iri` for a
    typing IRI's fragment after its last `#` or `/`, `enumeration_member` for `<path>.<member>`)
    decides which enumeration or Integer constant package a document's text names, by exact
    equality with the row's full path. `enum_class_id`, `g36_enum_class_id`, the G36 constants,
    `SimpleController::from_qualified`, `ZeroTime::from_qualified`, the expression evaluator's
    enumeration references (`ExprError::NonCanonicalEnumeration`, new), the CXF reader's values,
    guards and typing IRIs, and the authoring importer (through `oce_api::enumeration_by_path` and
    `enumeration_by_iri`, new) all resolve through it. `oce_model::enumeration_spelling_hint`
    (new) names the canonical path in a refusal and is never an identity. The tune-at-rest rule
    check reads an enumeration value only (its last-segment reading of a string is gone; a typed
    `set_param` never reached it). A durable class path in a blob or snapshot is compared exactly,
    as before.
  - **Everywhere a value is read.** A block parameter's value, a sequence or composite parameter's
    value and declared type, a value handed down through nested composites, a conditional guard's
    literal and an expression's comparison all apply it. A G36 Integer constant
    (`…ASHRAE.G36.Types.OperationModes.occupied`, `ZoneStates`, `FreezeProtectionStages`,
    `DemandLimitLevels`) is named by the same rule: its package's full path, then the member
    (`OperationModes.occupied` alone, or an IRI-prefixed member, is refused). A parameter declared
    a CDL enumeration now holds a member of it or is refused on the declaration
    (`parameter-kind-mismatch`), as a G36-typed one already was; an unknown CDL `Types` class
    (`…CDL.Types.ZeroTim`) is `unknown-enum-type` listing the four. Whitespace around a canonical
    path keeps what it did before (measured at a765b37d): on a CDL-typed or untyped root parameter
    or a block parameter it is the expression's own and loads; on a G36-typed root parameter the
    profile check reads the text as written, so leading whitespace is `type-mismatch` and trailing
    whitespace `unknown-enum-literal`. Inside the path it is refused. A typing IRI with no `#` or
    `/` before the path (`urn:x:Buildings.Controls.OBC.CDL.Types.SimpleController`), which typed
    the parameter before, types nothing now and is refused.
  - **What moved.** Nothing that loads moved: measured over 540 documents (every tracked `@graph`
    document, the vendored translations, and the 139 `open-control-library` documents as written
    and with the retired `S231P#` namespace rewritten), every document that loads before and after
    has a byte-identical content id and blob, and none is newly refused for an enumeration
    spelling: no **loadable** document in the tracked, vendored or library corpora writes another
    form. Translations can: modelica-json (pinned 85721b82) copies a source's relative path as
    written, the vocabulary document `third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld`
    holds two (`CDL.Types.Extrapolation.Periodic`, line 8979, and
    `CDL.Types.Smoothness.LinearSegments`, line 8999, `TimeTable`'s defaults), and the `PID` and
    `PIDWithReset` sources' annotations use `CDL.Types.SimpleController.PI`. A translation of a
    sequence that writes `CDL.Types.<Enum>.<Member>` is refused, with a diagnostic naming
    `Buildings.Controls.OBC.CDL.Types.<Enum>.<Member>` (the owner's ruling of 2026-11-22: the engine
    stays canonical-only). No format byte changes and no version bump (no release has been tagged
    since 0.6.0).
- **The blob decoder applies each class's shape rules** (GitHub #779, issue #772; owner ruling
  of 2026-11-22). **Breaking, in place:** a blob carrying an array element past its vector's
  resolved length, an index too large for any width, a `TimeTable` offset past its table's
  outputs, or a table or matrix whose bound cells do not fill the rectangle their largest row and
  column span is refused with `BlobError::ElementOutsideShape { block, parameter }` (new
  variant), naming the first such element, once every parameter of the block is read and before
  the block is built. Before, the decoder judged only whether the class declares the name, so
  `table_3_2` on a 2-row `TimeTable` reshaped the table (its output went from `[2, 3, 2]` to
  `[9, 9, 9]`) and `k_3` on a `MultiSum` with `nin = 2` or `extract_2` on an `ExtractSignal` of
  one output was dropped. The predicate, `oce_blocks::element_outside_extent` (new, with
  `bound_cells` and `BoundCells`), is the load gate's shape rules, completeness as well as extent,
  `no_std`, allocation-free and linear in the block's parameters; a seeded test holds it to the
  load gate over 8,000 parameter tables both ways (a required length left out admits no element,
  and a matrix wider than the port width is outside its shape, as the load gate refuses both). A blob the engine writes never carries such an
  element, and every one over the corpus decodes; a 0.6.0 blob written before this change that
  carries one is refused rather than built. A lone corner cell no longer sizes a table from a
  blob, so issue #700's constructed-budget tests reach the budget with shape-valid `MultiSum`
  blocks built in the test, and the CXF path's with a hand-built graph: no valid CXF document
  reaches the budget (a dense matrix writes its cells, issue #773, and a document holds at most 2^20
  array elements, which bound what a document constructs below half the budget). The rebuilt
  budget tests hold up to about 0.85 GB each, so they run in a nextest test group of at most two
  at once (`constructed-budget`, `.config/nextest.toml`).
- **`MatrixGain`'s input and output counts are `K`'s shape; `nin` and `nout` are refused**
  (GitHub #779, issue #773; owner ruling of 2026-11-22). **Breaking, in place:** upstream
  declares `nin = size(K, 2)` and `nout = size(K, 1)` `protected`, but the catalog listed both as
  settable and nothing held them to `K`, so `nout = 7` on a 2×2 `K` loaded with seven outputs,
  five of them `0.0`. They are no parameters of the class now: `unknown-parameter` at load and
  `BlobError::UndeclaredParameter` in a blob. The counts are the rows and columns `K`'s cells span,
  and a `K` whose cells leave that rectangle unfilled is `parameter-out-of-range` (one finding
  naming the unbound cells); with no cell bound, `K` is upstream's default 2×2 identity
  (`Reals/MatrixGain.mo` line 4). `ParamRule::RealMatrixElements` (and `CatalogRule`'s) is now
  `{ base, default_rows, default_cols }`, changed in place: the catalog JSON, its content id
  (`catalog:1:fnv1a128:792b6a02de93b1fce53441d22c1aafab`), the registry manifest and
  `MatrixGain`'s class signature hash move, so every document holding a `MatrixGain` moves id,
  every compatibility descriptor and replay record names the new catalog, and a blob holding a
  `MatrixGain` written before this change is refused with `BlobError::ClassSignatureMismatch`
  (pinned with the relief fan group's earlier blob). The catalog-completeness test
  (`every_upstream_public_parameter_is_a_catalog_parameter_and_no_other`) has no exception left.
  Three tracked G36 test fixtures, transcribed by hand with `nin`/`nout`, and one authoring
  fixture now bind `K` alone; their outputs against the golden-gen references are unchanged. No
  format revision changes and no version bump.

- **A parameter name the block's class does not declare is refused, never dropped while the
  block runs on its default** (GitHub #766, issue #748; the remaining half of #467).
  **Breaking, in place:** a document or a blob that binds a block a parameter under a name its
  class does not declare loaded before, carried the name and its value into the model, the content
  id and the blob, and ran the block on its default; it is refused now. No format byte changes and
  no version bump (no release has been tagged since 0.6.0, so standing rule 10 owes none), and no
  content id of a document that still loads moves.
  - **What was wrong.** A block reads its parameters by name and falls back to a default for a
    name it does not find, and the load gate judged only the names a class rule or the catalog
    types, so `Integers.Sources.Pulse { period = 4, amplitud = 3 }` loaded clean and output the
    default amplitude 1, and the misspelt value still entered the content id: `holdSet = [2.0,
    3.0]` and `[2, 3]` on a `Constant` were two ids. Only the authoring layer's stage 1 refused
    such a name, so CXF from any other producer loaded with it. The engine's own test of the
    `TrueHoldWithReset` state contract bound `trueHoldDuration`, which that class does not
    declare (it declares `duration`), and so ran on the default; it binds `duration` now.
  - **The rule.** `oce_blocks::declares_parameter` (new, with `spells_array_element`,
    `nearest_declared_parameter`, `MAX_SUGGESTION_DISTANCE` and `MAX_COMPARED_NAME_BYTES`) says
    whether a registered class declares a bound name: a scalar parameter's own name, or an element
    of one of its arrays in the canonical flattened spelling (`k_2`, `table_1_2`). The load gate
    (`oce-validate`, new rule `params_declared`) refuses every other binding on a registered class
    as `unknown-parameter` (`DiagCode::UnknownParameter`, new; the authoring layer's stage-1 code,
    so the parity table's row is now an engine row), one finding per binding, subject the block,
    the message naming the parameter (as every message quotes document text: at most 64 bytes of
    it, each format or control character written `\u{…}`, so `amplitude\u{200B}` cannot read as
    the declared name refused) and, within a few edits, the declared one it probably meant (also
    tried with those characters removed):
    ``parameter `amplitud` on block `CDL.Integers.Sources.Pulse` is not a parameter of its class;
    did you mean `amplitude`?``. A case slip, a swap of two letters or one or two edits on a
    longer name are suggested; an array's bare base or a misspelt element suggests its template
    (`k` and `K_1` on `MultiSum` suggest `k_<i>`). Names other rules already refuse keep their
    one finding: a signed or zero-padded element index (`non-canonical-element-name`), an index of
    zero or past the extent, and a name under a matrix's or a `TimeTable` offset's prefix that is
    no cell of its shape (`parameter-out-of-range`). `oce_api::class_ports` and
    `validate_block_parameters` refuse the same names. A composite's or a sequence's own
    parameters are declarations, not block bindings, and are unaffected.
  - **The blob decoder** refuses a blob that carries a parameter its block's class does not
    declare with `BlobError::UndeclaredParameter { block, parameter }` (new variant), judged
    before the value, so a block is never built from a table holding a name it ignores. It is
    stricter than the load gate's spelling rules: a non-canonical element (`k_01`) is undeclared
    there too. It applies no extent rule, which the load gate does: a canonical element past its
    array's extent (`table_3_2` on a 2-row `TimeTable`, `k_3` on a `MultiSum` with `nin = 2`) is a
    declared name and still decodes, as before; the decoder applies the class's shape rules since
    issue #772 (GitHub #779, below). `no_std + alloc` builds.
  - **The catalog is complete.** Every public parameter the pinned upstream source declares for
    each of the 132 vendored classes is a catalog parameter and no other is (186 between them;
    `Reals.MatrixGain` listed its protected `nin` and `nout` as settable, and nothing held them
    to `K`'s shape: `nout = 7` on a 2x2 `K` loaded with seven outputs, five of them `0.0`; since
    issue #773 they are no catalog parameters and the counts are `K`'s, GitHub #779, below), held
    class by class by a new `fixture_port_order` test from the same scan of the vendored Modelica
    that checks port order. So no parameter CDL defines is refused as unknown.
  - **What moved.** No vendored translation that loads and no `open-control-library` rule (139,
    with the retired `S231P#` namespace rewritten) binds an undeclared name. Four tracked test
    fixtures did, and each was corrected to parameters its class declares: `composite_contract`'s
    `leaf_array_parameter_conditional_member` (a `Constant` with `holdSet[2]` and `have_hol`, now
    a `TimeTable` whose guard reads its own `extrapolation`) and
    `leaf_identity_parameter_modification` (a `UnitDelay` guard on `have_hol`, now a
    `LimitSlewRate` guarded by its `enable`), `nested_composite` (a G36 enumeration on a
    `Constant`'s `extra`; the propagation through two composite scopes is now proven by a
    comparison a Boolean constant decides) and `oce-verify`'s `gate` subject (`nin` on
    `Logical.Not`, now its refusal case). Their `oce-cxf` model-graph goldens and import-hash
    lines were re-blessed for that reason; no golden under `tools/golden-gen/goldens` moved. Seven
    tracked reader fixtures already refused for a missing `k` now also report their undeclared
    names. A mutant can no longer meet `param-structural` on an edit its subject admits, since no
    parameter name is settable on one class and structural on another.
  - **Bounded on hostile input.** The lookup allocates nothing; the suggestion rejects a name
    whose length is far from every declared name's by its length alone and otherwise compares two
    short strings in three rows on the stack; every finding is raised through the load gate's
    bounded diagnostic list. 100,000 names of 64 bytes are refused for about 117 bytes and half an
    allocation a further name, and 400 names of 64 KiB request what 200 do.

- **A parameter of the wrong kind is refused, never run on the block's default** (GitHub #754,
  issues #734, #735; owner rulings R1 and R2 of 2026-11-21). **Breaking, in place:** a document
  or a blob that binds a block parameter a value of another kind than its class's catalog type
  loaded and ran before, on the block's default or on a value it did not name, and is refused
  now. No format byte changes and no version bump (the workspace is at 0.6.0 since GitHub #720,
  and no release has been tagged since, so standing rule 10 owes none).
  - **What was wrong.** Every block reads its parameters through readers that fall back to a
    default when a parameter is absent, and they did the same for a present parameter of
    another kind. The load gate judged a parameter's kind only where a class rule named it, so
    243 of the 647 wrong-kind cells of the catalog (every parameter of every one of the 136
    classes, each given each wrong kind) loaded clean: `Integers.Sources.Pulse { period = 4,
    amplitude = 4.0 }` output the default amplitude 1, as did `amplitude` written `true`, a
    string or a JSON number past `i64`; the comparators' threshold `t`, the PID output limits
    (named only by a rule over both, which reads neither unless both are present and numeric),
    the logical blocks' `pre_u_start` and the rest went the same way. An enumeration value of
    another class passed the member rule (it read only the ordinal), so
    `smoothness = Extrapolation.LastTwoPoints` ran linear segments (the default). On
    `PID.controllerType`, which no rule judged, an Integer, a Real, a Boolean, a bare string or a
    dotted string naming no member ran the default PI; a dotted string ran its last segment's
    member whatever its path (`"Foo.Bar.PD"` ran PD); and another enumeration's member ran the
    controller its ordinal names (`Extrapolation.HoldLastPoint` ran P, `Extrapolation.Periodic`
    ran PD, an ordinal past 3 ran PID).
  - **The rulings.** R1: `2.0` on an Integer parameter is refused, not narrowed (no Integer
    binding in the vendored translations, the tracked documents or the library writes a Real).
    R2: an enumeration parameter takes a qualified member of its own enumeration, which the
    resolver grounds to an enumeration value of that class, and nothing else, everywhere. An
    Integer ordinal (`zerTim = 11`, `smoothness = 2`), a G36 integer constant
    (`controllerType = OperationModes.occupied`, the Integer 1, which ran the default PI), an
    Integer
    expression (`"1+2"`) or Integer parameter, a string (bare `"NY2017"` or qualified, whatever
    its path: `"Foo.Bar.PD"`, `".PD"`, `"…Types.Smoothness.PD"`; no tracked document, vendored
    translation or library rule carries an enumeration as a string, so strings are refused
    outright) and another enumeration's member are `parameter-kind-mismatch`. This removes
    ordinal and string readings that predate this change: the `TimeTable` smoothness and
    extrapolation readers and the `EnumMembers` rule took ordinals and strings (by the last
    dotted segment: `smoothness = "ConstantSegments"` ran ConstantSegments); the `zerTim` reader
    took ordinals and dotted strings (`zerTim = 11` ran NY2017; a bare `"NY2017"` passed the
    member rule and ran the default year); the `controllerType` reader took dotted strings and
    read any enumeration value by its ordinal.
  - **The rule, table-driven.** `oce_blocks::admits_parameter_value` (new, with
    `parameter_kind_fault`, `parameter_kind_is_ruled`, `ParameterKindFault`, `exact_real` and
    `MAX_EXACT_INTEGER_AS_REAL`) says what a catalog type admits: a Real parameter a Real or an
    Integer up to 2^53 in magnitude (widened exactly); an Integer parameter an Integer only; a
    Boolean or String parameter its own kind; an enumeration parameter an enumeration value of
    its class naming a member. The load gate (`oce-validate`, new rule `params_kinds`) applies it
    to every parameter `oce_blocks::parameter_value_type` types, so a class added to the registry
    is covered with no rule to write: a wrong kind is `parameter-kind-mismatch` (subject the
    block, the message naming the parameter, as every class-level parameter finding), an Integer
    past 2^53 on a Real parameter is `parameter-out-of-range`. Each wrong value is reported once:
    a `Required` rule keeps its own identical finding, a single-parameter bound or array rule
    keeps its own finding for another scalar kind, and the `EnumMembers` rule now judges
    members only, so `zerTim = Smoothness.ConstantSegments` or `smoothness = SimpleController.PD`
    is one `parameter-kind-mismatch` (it was a mismatch beside a member finding, or nothing).
  - **The blob decoder applies the same predicate** and refuses with
    `BlobError::ParameterKindMismatch { block, parameter }` (new variant), before the block is
    constructed: a hand-built blob carrying an Enum on `Constant.k` decoded and ran `k = 0`
    before. No encoder writes one now. A 0.6.0 blob written before this change and carrying such
    a value (an ordinal on `zerTim` or `smoothness`, a string on `controllerType`) is refused,
    not read with another meaning.
  - **What moves.** No content id, golden or blob fixture: a document that loads both before and
    after has the same parameter table and runs the same, since every reader decodes an
    enumeration value of its own class as it did. Measured over the tracked documents (258 at
    GitHub #752's head, 144 loading) and the 139 `open-control-library` rules: nothing moved and
    nothing is newly refused. Which documents load changes: one that wrote a value listed above
    is refused, with no id. A state snapshot restores only into an engine that loaded its
    document, so none is read with another meaning.
  - **Evidence.** `oce-validate`'s `params_kinds` sweep gives every parameter of every class
    each wrong kind beside a table the gate otherwise admits and requires a refusal naming the
    parameter, and every enumeration parameter each refused spelling with exactly one finding;
    `oce-blocks`' `param_kinds` tests hold the predicate cell by cell and the readers read only
    their own class; `oce-api`'s `parameter_kinds.rs` ticks each admitted value and observes an
    output that depends on it (a PID's controller included), round-trips a blob and resumes a
    snapshot; `blob_hostile_model.rs` holds the decoder; `oce-cli`'s
    `enumeration_parameter_agreement.rs` holds the engine and `oce import` / `oce emit` to one
    verdict on every refused spelling and on each qualified member. The conformance harness now
    writes its enumeration parameters as qualified members. The parameter typing
    (`class_metadata`, `param_templates`) is built `no_std + alloc` for the decoder, and
    `parameter_value_type` allocates nothing. A parameter name the class does not declare is
    still outside every rule (GitHub issue #748).

- **A model-wide budget on what block constructors allocate from parameters** (GitHub #721,
  issue #700). **Breaking, in place:** a blob or a CXF document whose blocks together hold more
  than 4,194,304 words (32 MiB) outside their state decoded or loaded before and is refused
  now. No format byte changes and no golden moves.
  - **What was wrong.** A constructor sizes its buffers from parameter names and values: a
    `CDL.Reals.Sources.TimeTable` from its largest `table_<row>_<col>` name, a
    `CDL.Reals.MatrixGain` from `nin x nout`. Each block was capped
    (`MAX_RESOLVED_PORT_WIDTH`, about 8 MiB of kept buffers) and nothing summed the blocks, so
    a 4,003-byte blob of 64 `TimeTable` blocks decoded into 536,903,536 bytes, and a larger one
    aborted on allocation failure with no typed error. `inspect` and `inspect_blob`, which run
    the decoder's building pass since GitHub #699, inherited it.
  - **The budget.** By the owner's ruling, a model-wide budget with a typed refusal, not a
    density requirement on tables. `Block::constructed_words` (default 0) reports the 64-bit
    words a constructed block holds outside its state region; 29 of the 136 registered classes
    own a buffer and report it. `oce_graph::ConstructedBudget` sums them as blocks are
    constructed against `oce_graph::MAX_CONSTRUCTED_WORDS` (4,194,304 words: a budget of its
    own, not a share of `MAX_STATE_WORDS`), and the first block past it is dropped and
    refused. The charge follows construction, so the peak is the budget plus one block under
    construction, which `oce_blocks::MAX_CONSTRUCTION_PEAK_BYTES` (32 MiB; 18 MiB is the
    largest measured) bounds and the fuzz holds every class to. The largest of the 46 G36
    fixtures holds 42 words, so the budget is about 100,000 times the largest real model
    measured; it admits one block at the widest the per-block bound allows (2,228,223 words)
    and three dense 1024 x 1024 gain matrices together.
  - **The refusals.** `BlobError::ConstructedTooLarge { block, requested }` from `decode`,
    `Executable::from_blob`, and as the `decode_refusal` of `inspect` and `inspect_blob`; it
    is raised in the instance pass the moment the crossing block is constructed, so it wins
    over that block's kind, state length, arity and connectors and over every later check
    (the state budget included), and loses to everything checked before. On the CXF path,
    `BuildError::ConstructedTooLarge { block, requested, limit }` as `OcError::Build`, at the
    `Instantiation` stage, recorded with the stable code `resource-limit-exceeded`: after
    validation, before the schedule and the state budget. `Engine::resume` re-instantiates
    under the same budget.
  - **The bound, restated.** `decode` (and so a summary's building pass) peaks within 64
    bytes per blob byte plus 96 MiB: the constructed budget, one block under construction and
    the state budget, 32 MiB each. The "do not run on untrusted bytes" warnings GitHub #699
    added are removed. The linear coefficient was restated with it: the costliest record is
    an output connector id (four encoded bytes for about 184 decoded), and a block of 200,000
    unread outputs holds 44.2x its blob, so the 200,000-input shape at 26.6x that earlier
    entries call the densest accepted is not the densest.
  - **Measured** (debug, macOS arm64, peak bytes before and after): one `TimeTable` sized by
    `table_524288_2`, 223 bytes, 8,389,181 and 8,389,181, accepted; 16 of them, 1,123 bytes,
    134,225,920 and 33,557,488, now refused at block 3 with 4,194,312 words requested; 64 of
    them, 4,003 bytes, 536,903,536 and 33,564,016, the same refusal; one dense 1024 x 1024
    `MatrixGain`, 12,528 bytes, 20,988,264 and 16,796,008, accepted (`MatrixGain` and the
    three `VectorFilter` classes now allocate their kept buffers at exact length).
  - **Evidence.** `oce-blocks` `tests/constructed_words.rs`: every registered class under the
    hostile parameter tables holds no more than it reports and, up to rounding, no less, the
    reporting classes are exactly the audited 29, and no construction peaks above the cap.
    `oce-graph`'s `constructed_budget` unit tests. `oce-api`: `blob_peak_allocation.rs` (the
    four shapes above pinned, exactly the budget accepted and one more block refused, both
    budgets spent in full), `blob_constructed_budget.rs` (refusal order in both directions,
    every reader agreeing), `blob_hostile_parameter_models.rs` (100 seeded models decode or
    refuse as predicted within the bound), `blob_summary_allocations.rs`, and
    `cxf_constructed_budget.rs` (the same boundary, receipt record and order through
    `Engine::load_cxf`), and a unit test that `Engine::resume` refuses the same way and stays
    halted.
  - Documented in the [trust model](docs/compiled-schedule-blob.md#trust-model) and the
    [ingest resource bounds](docs/host-responsibilities.md#ingest-resource-bounds).

- **The load gate refuses a vector parameter element past its resolved length** (GitHub #635,
  issue #626). **Breaking, in place:** a document with such an element loaded before and is
  refused now.
  - **What was wrong.** The four vector rules judged elements 1 to `n` only and never saw one
    past them. They cover `k` on both `MultiSum` classes, `extract` on the three
    `ExtractSignal` classes and `msk` on the three `VectorFilter` classes. So
    `MultiSum(nin = 2)` with gains `[1, 2, 3]` loaded warning-free and ran as `[1, 2]`, and a
    lone `k_3` was ignored. The matrix (`MatrixGain.K`) and `TimeTable` offset rules already
    refused a cell outside their shape.
  - **The new rule.** Each vector rule reads the block's elements in one pass over its
    parameters. It refuses an element whose index is 0, past `n`, or too large for `usize` as
    `parameter-out-of-range` ("outside resolved array length N").
  - **An omitted length.** It now takes the class's literal default where the rule used to skip
    the check. `MultiSum.nin` defaults to 0, so its gains then lie past it. `VectorFilter.nin`
    has no default, so leaving it out stays `missing-required-parameter` and no member is
    judged.
  - **Names this rule does not judge.** A signed or zero-padded index stays the spelling
    check's `non-canonical-element-name`. A name that is no element spelling at all (`k_x`,
    `k_1_2` on a vector) is not refused; that is the unknown-name half of #467, which stays
    open.
  - **The authoring validator** inherits the refusal through `oce_api::class_ports`, placed on
    the element (`parameter-out-of-range` at `m.k_3`). Stage 2 reports the same code at the
    same subject.
  - **Measured before the change.** No document changes its load outcome or diagnostic codes:
    - the 257 CXF documents the workspace tracks (the G36 fixtures, the vendored translations
      and CXF-Core among them);
    - the 142 of `open-control-library` at `fe7060a`, read as written and again with their
      earlier namespace rebound;
    - the 34 authoring and CLI inputs, of which no clean one is now refused. Four `fmt`
      fixtures that were already refused now show their gains: their `MultiSum` omits `nin`,
      and they had `unknown-port` or `class-not-found` before.
  - **Cost of the rules.** The four rules build no string per index any more. A refusal at the
    2^20 width takes 16 to 21 allocations where it took 1,097,169 to 2,097,170. Each rule is
    pinned there and at 4,096 and 65,536 elements in `array_extent_cost.rs`. This is true of
    the rules, not of a load end to end: the block constructors (`make_multi_sum`,
    `make_integer_multi_sum`, `extract_param_vector`, `vector_filter_params`) and the
    `VectorFilter` true-count rule still build a name and scan the parameters per index, so a
    hostile width stays quadratic at construction. That is tracked in #634.
  - **Compiled-schedule blobs** are not judged again. A blob decodes and runs without
    re-running the parameter rules, so a 0.5.0 blob compiled from a document with an
    out-of-extent element still decodes and runs with the element dropped. Compiling it again
    from the CXF now refuses the document.
  - **A gap inside the length** is still filled by the class default, as CDL has no spelling
    for a partial array: `MultiSum(nin = 3, k_1 = 10, k_3 = 30)` runs with `[10, 1, 30]`.
  - **No version bump.** A load refusal is not a format change (owner ruling of 2026-11-12). No
    golden, class signature or catalog byte moves.
- **Building a vector block reads its elements in one pass** (GitHub #644, issue #634).
  - **What was wrong.** The constructors of both `MultiSum` classes (`k`), the three
    `ExtractSignal` classes (`extract`) and the three `VectorFilter` classes (`msk`) built each
    element's name and scanned the whole parameter table for it, for every index up to the
    length. The load gate's `VectorFilter` true-count rule did the same. A block of `n`
    elements therefore cost `n` allocations and on the order of `n` squared comparisons. The
    1,024-byte CXF `MultiSum(nin = 65536, k = "fill(1, 65536)")` took 2.8 s in release to be
    refused (it declares no inputs); 2^20 elements, which the input limits allow, would take
    minutes.
  - **The fix.** Each reads the table once now, keeping the first binding of each element's
    canonical name, the binding the per-index lookup returned. The same document takes
    13 ms; at 2^14 elements, 3 ms instead of 122 ms.
  - **Pinned.** A differential test holds the one-pass reader to the per-index lookup, binding
    for binding by reference, over 4,096 tables of hostile spellings. Allocation pins hold
    building each class to at most 64 allocations at 4,096 and 65,536 elements, where the
    per-index readers made 4,101 to 8,096 at 4,096. The true-count rule is held to at most 64
    at 2^16 and 2^20, where it made 121,090 and 2,087,170. Each per-index version fails its pin.
  - **Nothing pinned moves.** No golden, provenance record, class signature, catalog, blob or
    content id changes, and no block computes anything different. `MatrixGain`'s `K` has the
    same per-cell shape and is #643.
- **Building a `MatrixGain` reads its gain matrix in one pass** (GitHub #650, issue #643).
  - **What was wrong.** The `CDL.Reals.MatrixGain` constructor built each cell's name
    `K_<row>_<col>` and scanned the whole parameter table for it, for every cell of `nout` ×
    `nin`. That is one allocation per cell, and on the order of the cell count squared in
    comparisons. A 1,041-byte CXF document with no ports declared took 2.7 s in release to be
    refused; its `K` broadcasts one value over 256 × 256 cells. At 128 × 128 it took 116 ms.
    1024 × 1024, which the input limits allow, extrapolates to about ten minutes.
  - **The fix.** The constructor reads the table once. For each cell it keeps the first binding
    of the canonical name, which is the binding the per-cell lookup returned. Defaults (the
    identity's 1 or 0), Integer-to-Real promotion and the shape guards are unchanged. The
    256 × 256 document now takes 27 ms, and 4 ms at 128 × 128. At 1024 × 1024 the load takes
    0.73 s, 14 ms of it in the constructor.
  - **Pinned.**
    - A differential test holds the matrix reader to the per-cell lookup, binding for binding
      by reference, over 21,953 tables of hostile spellings at 11 shapes.
    - A second builds 1,184 blocks from hostile shape and cell tables. It compares their
      outputs bit for bit, over four input vectors, with a reference written from the per-cell
      reading.
    - An allocation pin holds building the block to at most 64 allocations at 64 × 64 and
      256 × 256 cells (measured: 11 and 13). The per-cell reading made 7,138 and 129,392 and
      fails the pin.
  - **Nothing pinned moves.** No golden, provenance record, class signature, catalog, blob or
    content id changes, and no block computes anything different.
  - **Checked and left alone.** The `TimeTable` readers and the matrix and offset rules already
    make one pass. Two follow-ups are open: sharing one element reader between the
    constructors and the load gate (#648), and a `TimeTable` table of three bindings drawing a
    diagnostic for each missing cell, up to 2^20 (#649).

### CXF import and export

- **Breaking: a relation between an input and an output of one nested composite that flat CXF
  does not decide is refused** (GitHub #865, issue #862; owner ruling of 2026-12-01). The
  importer reads a relation between two ports of the same nested composite as the interior
  pass-through `u → y`, but flat CXF writes exterior feedback, `connect(sub.yd, sub.u)` in the
  composite's parent, with the same two IRIs, and CDL §7.10 gives `connect` no argument order.
  So feedback lost its driver: with `sub.src.y → sub.yd` and `sub.u → sub.y → y`, the document
  loaded with `y` undriven and only a warning, and the same with `sub.yd` disabled (whether its
  inside driver is active, disabled with it under one guard, or a pruned block listing it)
  escaped the nested-input refusal of issue #855. A relation that also drove `sub.u` from outside
  loaded with no diagnostic at all, `sub.yd`'s inside driver silently lost. Such a relation, with
  its input active, is now kept only where the pass-through is the one consistent reading or both
  readings give the same model and findings: nothing else drives the output from inside (no
  other connection, no disabled driver, no pruned lister), or the input has a live driver outside
  and every other inside driver of the output is disabled. Otherwise it is refused as
  `direction-mismatch` ("connection between an input and an output of one nested composite
  cannot be read: …"), the input as subject, once per input; an `inactive-conditional-node` of
  the same input (its only outside driver disabled) stays beside it. A relation with a disabled
  input, two inputs, two outputs and a port related to itself
  keep today's outcome, and a root pass-through is outside the rule. Reading exterior feedback
  correctly waits for composite lowering (M7). The design note
  `docs/design/same-composite-relations.md` enumerates every case. No tracked or library
  document changes outcome: the corpus holds 23 relations between two ports of one composite,
  all on the root. One test document in `resolve_pass_through.rs` drove a nested output twice
  beside its pass-through; the test now removes the second driver and still pins what it was
  written for.
- **Breaking: a nested composite's input whose every driver outside it is disabled is refused**
  (GitHub #860, issue #855; the input side of the owner ruling of 2026-12-01 on issue #849). A
  nested composite's input is erased by lowering, so a dropped driver of it was not traced:
  `dis.y → sub.u → sub.y → y` with `dis` disabled outside `sub` loaded, `y` absent from the
  boundary outputs with only an `undriven-boundary-output` warning, and where `sub.u` fed a block
  input only that input's single-assignment refusal named the fault. By Modelica's
  balanced-model rule, which holds a component's inputs to a connection outside it, an active
  nested input that had a driver outside its composite, all of whose drivers there were dropped,
  is now refused with `inactive-conditional-node`, the nested input as subject ("nested composite
  input is driven only by inactive conditional nodes"), whether or not anything reads it, from
  either end that authors the relation and at any depth: the only driver a disabled block, a
  disabled root input, a disabled output of another nested composite, a disabled `hasInstance`
  member, or a disabled sibling whose port the composite lists as its own input. What the input
  fed keeps its own findings beside the refusal, as on the output side. One live driver is
  enough, and a nested input that never had a driver is not refused. A disabled output inside
  the composite is no driver of its input (it faces the side the input drives, and is refused
  for its directions, as before), and a nested output whose own driver was dropped is a live
  driver of the input it feeds, so that chain is refused once, at the output. The output rule
  of GitHub #853 and this one are one pass (`composite_orientation/dropped_drivers.rs`), which
  now walks each distinct relation once rather than once per authored copy. No tracked document
  changes outcome (265 compared; the 25 that nest a composite hold 82 nested inputs), nor does
  any `open-control-library` document, raw or re-stamped to the current namespace (none nests a
  composite, so the library is no evidence about this rule).
- **Breaking: a disabled node whose side of a nested composite the importer cannot tell within
  its bound is refused** (GitHub #860, issue #855). The walk through pruned containers that
  tells which side of a nested composite a disabled node sits on stops at 65 parent hops, and the
  nesting-depth refusal counts only active composites, so a disabled driver at the bottom of 65
  or more pruned composites, wired across them to a nested output, was neither counted nor
  checked: the document loaded with only the warning its missing wiring left (depth 64 was
  refused, 65 and 70 loaded). The same held for a disabled node inside pruned composites that
  list one another or themselves, which the walk follows round until its bound. An active nested
  port related to such a disabled node, or listed as its own output by one, is now refused as
  `malformed-document` ("composite/nesting-too-deep: the side of an inactive conditional node
  connected to, or listing, this nested composite port cannot be derived: its containsBlock
  containment is a cycle or nests deeper than the supported depth (64)"), the port as subject,
  whatever else drives it. The walk stays
  bounded: a 1 MiB disabled driver 200 pruned levels down, fanned out to 65,535 copies of a
  nested output, is refused in about the time the same document takes at depth 64 (2.4 s in a
  debug build, where the base took 3.3 s to load it). No tracked or library document changes
  outcome.
- **Breaking: a disabled node listed by more than one composite is refused where it meets a
  nested composite's port** (GitHub #860, issue #855; owner ruling of 2026-12-01). An active node
  two composites list in `containsBlock` is refused as `shared-instance`, but the containment walk
  does not enter pruned nodes, so a disabled one listed twice was refused by nothing, and the walk
  that tells a disabled node's side of a nested composite could not tell its side: wired to a
  nested input or output it was neither counted as a dropped driver nor checked for direction,
  and the document loaded with only the warning its missing wiring left. A nested port
  connected to such a node, to a child of a disabled composite listed so, or listed as its own
  output by one, is now refused as `malformed-document`, the port as subject, whatever else
  drives it ("composite/shared-inactive-instance: the side of an inactive conditional node
  connected to, or listing, this nested composite port cannot be derived: more than one
  composite lists it, or a disabled composite it sits in, in containsBlock"). A disabled
  composite's listing counts as an active one's does. The tag is written into the message, as
  `composite/nesting-too-deep` is, and moves no catalog. Only at a nested
  boundary: a disabled node listed twice that meets no nested port is dropped with its edges as
  before (GitHub #194; the three `false_guard_*` totality fixtures still load cleanly), and one
  wired to a block input or a root output keeps that end's own refusal. An active node listed
  twice adds nothing beside its `shared-instance` refusal. No tracked or library document changes
  outcome.
- **Breaking: a document's lists and its values held as plain JSON are counted before the parse,
  and the reader builds each value once** (GitHub #861, issue #847; owner rulings of 2026-12-01
  on both budgets). The reader's derived serde impls buffered every list in
  `S231:value`, `min`, `max` and `nominal`, every reference list and every object in a key no field
  models as serde's `Content` before building it, and nothing counted any of it until the parse had
  built it: an 8 MiB document projected to at least about 1.5 GB.
  - **Two budgets**, counted by the pass that counts the `@graph`'s nodes (issue #808), before
    anything is built, each crossing one `resource-limit-exceeded` error with no subject: the
    elements of the lists the DTO models (`@type`, `S231:label`, the seven edges, `S231:value`,
    `min`, `max`, `nominal`, and every list nested in a value's) at most
    `oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS`, 1,048,576 in all, the number of the resolver's array
    element budget; and the values held as plain JSON (the `@context`'s members, the value of every
    key no field models, a term's extra keys and a term of no modeled shape, with every value inside
    each) at most `oce_cxf::MAX_DOCUMENT_JSON_VALUES`, 65,536. No tracked or `open-control-library`
    document writes more than 1,350 list elements or holds more than 2,198 such values.
  - **Breaking.** A document past either is refused where it read or loaded: lists that the resolver
    does not expand (on a `min`, on a node nothing lists) past 2^20 elements, an array written out
    whose elements and the document's reference lists together pass 2^20 (`import_cxf` read it; the
    facade refused it later at its own gates), and more than 65,536 plain-JSON values.
  - **The readers.** `CxfValue`, `TermAttr`, `OneOrMany`, `IriRef`, `Node`, `CxfDocument` and
    `Context` are read by hand-written `Deserialize` impls that build each value once and hold each
    list with no spare room; a term read as an IRI node or a typed literal holds no map for keys
    it does not write. Every input reads to the same value as before, or is refused as
    before; the tests keep the derived types as the oracle, the tracked corpus included. Two things
    differ, only for a document that is refused: a parse error's column can name a point inside the
    value instead of its end, and a malformed element of a reference, label or type list is refused
    with the element's own message (`missing field @id`, `expected a string`) instead of "data did
    not match any variant of untagged enum Helper".
  - **The node budget's order rule moved.** The pass now reads a value it looks inside (a value held
    as plain JSON, a value's list) as the parse does, so a number out of range, a string that is no
    UTF-8 or a lone surrogate, or nesting past 127 levels there ends the count exactly where it ends
    the parse, which refuses the document having built only what was counted. Where it skips a value
    (an `@id`, a modeled scalar, a reference's `@id`, a typed literal's `@value`) it still checks
    syntax alone and counts past them, as GitHub #848 pinned.
  - **Measured** (debug, `allocation-counter`, three sizes each; the read's peak, which the facade's
    load matches), pinned by `oce-api`'s `tests/cxf_value_content_cost.rs`:

    | Shape | Now | Before |
    | --- | --- | --- |
    | a value list of zeros | 215 bytes an element | 256 |
    | references on an edge | 148 bytes an element | 428 |
    | a pass-through list of zeros | 95 bytes a value | 160 |
    | `{"":0}` objects | 664 bytes an object | 994 |
    | maps nested 100 deep, in one node | 626 bytes a level | 177 a byte of document |
    | a value list at the list budget | 151,020,239 bytes | about 268 MB, computed |
    | nested maps at the value budget | 41,039,487 bytes | none counted them |

  - **The worst case at the 8 MiB admission is about 413 MB**, measured once with a document that
    fills every budget beside a `MatrixGain` whose `K` is written out, 1022 by 1022: most of it is
    the resolver's expansion of that array, about 290 bytes an element within the existing 2^20
    element budget, which this change does not touch. The parse alone peaks at 258.6 MB at most.
    The budget stays (owner ruling: a year of 15-minute multi-column `TimeTable` data is 140,000 to
    320,000 elements), so bringing the whole under 200 MB is a matter of what the resolver holds for
    each element (issue #864).
  - **Unchanged.** Every tracked and `open-control-library` document's import outcome, facade
    outcome and content id, raw and re-stamped; the fixture, provenance, blob and content-id
    goldens.
- **Breaking: an empty `@context` term and the term `_` are refused** (GitHub #859, issue #612,
  owner ruling of 2026-12-01). JSON-LD 1.1 refuses an empty term as an invalid term definition and
  reads a `_:` token as a blank node identifier, never through a term; the engine accepted both, so
  under `"": "http://example.org#"` an `@id` spelled `:R.con` loaded, under `""` bound to the S231
  namespace the key `:unit` was read as `S231:unit`, and under `"_": "http://example.org#"` the type
  `_:Buildings.Controls.OBC.CDL.Reals.Sources.Constant` loaded as that class. An empty term is now
  `malformed-document`, subject the empty term, and `_` is `non-subset-construct`, subject `_`, each
  raised where the context is read and before any token is. No tracked, vendored or library
  document binds either.
- **Breaking: a leaf whose `@type` names no class is refused at import** (GitHub #859, issue
  #612). A type whose fragment after the last `#` is empty once the `Buildings.Controls.OBC.`
  package is taken off (`http://example.org#`, `urn:x#`, `…#Buildings.Controls.OBC.`, `ex:` with
  `ex` bound) imported through `oce_cxf::import_cxf` with an empty class path, and only the facade
  refused it, later, at the content id (`UnregisteredClass`, with no diagnostic). It is now
  `class-not-found`, subject the block, the type quoted in at most 64 bytes.
- **Breaking: a typed literal whose datatype is no absolute IRI is refused as `relative-iri`**
  (GitHub #859, issue #612, owner ruling of 2026-12-01). A value's datatype was read by its last
  `#` or `/` segment, so `{"@value": "1.0", "@type": "double"}` loaded as a double with no IRI at
  all. A typed literal under `S231:value`, `S231:min`, `S231:max` or `S231:nominal` (each element of
  an array value among them) or under `S231:unit`, `S231:quantity` or `S231:displayUnit` is now held
  to the absolute form every typing token is, as written, never expanded: `relative-iri`, subject
  the node, the datatype quoted in at most 64 bytes. Measured first: none of the 1,452 typed
  literals in the tracked and vendored documents or the 737 in the library is relative.
- **Breaking: a typed literal's datatype is read only as an exact XML Schema IRI** (GitHub #859,
  issue #612, owner ruling of 2026-12-01). Grounding read the datatype by its fragment after the
  last `#` or `/`, so `http://example.org#double`, `urn:x/double`, `xsd:foo/double` and
  `urn:x:y/boolean` were read as XML Schema types, `7` under `http://evil.example/integer` loaded as
  the Real 7.0 on a Real parameter, and an XML Schema IRI with a bidi control inside it loaded. A
  value is now grounded only under `http://www.w3.org/2001/XMLSchema#` followed by `double`,
  `float`, `decimal`, `integer`, `int`, `long` or `boolean`, written in full, the set the authoring
  importer already reads; any other absolute datatype (`xsd:double`, bound or not, since a datatype
  is never expanded) is `grounding-failed`, subject the node carrying the value. Its
  message quoted the datatype whole, a megabyte and any bidi control as written; it now quotes it
  in at most 64 bytes with each format or control character written `\u{…}`. Of the 2,189
  typed literals surveyed, 2,188 used those types; the quantity in `connector_attrs.jsonld`
  used the XML Schema `string` datatype.
- **Breaking: a typing token whose expansion is no absolute IRI is refused as `relative-iri`**
  (GitHub #854, issue #636; owner rulings of 2026-11-28 and 2026-12-01). A `@type` value or an
  `isOfDataType` reference that did not expand was kept as written and never refused: a leaf typed
  with the bare class path `CDL.Reals.Add` was looked up by its whole text and loaded as that
  class, and a composite, never reading its `@type`, ran its children whatever the token said (a
  fullwidth `Ｓ` or a Hangul filler before `S231:` among them). Such a token is now refused as an
  identity token is: a bare class path or word (`NotAnIri`), a prefix that is no RFC 3986 scheme
  and that nothing binds (`2024:Block`, `:Block`), a first `:` followed by `//` under a prefix
  that is no scheme, which is never expanded, bound or not (`2024://Block`), an empty remainder
  (`ab:`), or whitespace anywhere in it, surrounding whitespace included. Subject the node, the token
  quoted in at most 64 bytes with its whitespace shown, built only while the diagnostic list has
  room. A more specific refusal of the same token wins (a format or control character, a
  whitespace near miss, a namespace mismatch, a term the vocabulary does not hold), so each token
  raises one diagnostic; an absolute token that names nothing keeps `class-not-found` or
  `unresolved-reference`. The `relative-iri` rustdoc no longer says typing tokens are never
  refused with it. The typing-slot checks moved out of `expand.rs` into `typing_tokens.rs`.
  - **Re-stamped first.** 27 typing tokens on 15 tracked fixtures were bare class paths (five
    `oce-api` fixtures, the eight `oce-verify` subjects, two `oce-cli` verify inputs). They are
    rewritten in place to `http://example.org#Buildings.Controls.OBC.<class path>`, the spelling
    the rest of the corpus and the emitter use, in a commit of their own before the refusal: every
    tracked document's import outcome, facade load (report, export bytes, topology) and content
    id hash the same before and after, and the `oce-verify` golden receipts are byte for byte the
    same. Two pins moved with the bytes, not the identity: a work-budget test now takes the
    hysteresis subject's length from the file, and `oce-cli`'s `import_corpus.tsv` has nine rows
    that the authoring importer refused as `class-outside-obc` and now reads (six round-trip to
    the same id).
  - **Pins moved.** Tests that pinned a relative typing token as kept or as `class-not-found`
    (`NotAnIri`, `2024:NotAnIri`, `2024://NotAnIri`, a bare `ExtensionBlock`, padded tokens that
    name no S231 term, a leaf class with a trailing space) pin `relative-iri` now, and test
    documents written in Rust with bare class paths or bare enumeration data types use absolute
    IRIs.
  - **Corpus.** No tracked document changes outcome (compared base against head by the hash of
    each complete outcome). `open-control-library` (139 documents at `d90f63b`) writes no relative
    typing token: none is newly refused, raw or re-stamped to the current namespace.
- **Breaking: a padded typing token is judged alike whichever side its whitespace is on** (GitHub
  #854, issue #636; the delta review of GitHub #839). With `s231` bound to another namespace,
  `" s231:Block"` and `" s231:Block\t"` loaded while `"s231:Block "` and `"s231:Block\u{a0}"`
  were refused as the S231 prefix in another letter case: a trailing pad kept the token from
  expanding through its binding, so the prefix-case rule read it as written. A token with
  surrounding whitespace that no S231 rule refuses once trimmed is no longer judged as written;
  all four are `relative-iri` now, and the unpadded token, read through its binding, loads.
- **Breaking: a property key with an empty prefix, a doubled colon after a known prefix, or
  whitespace inside it is refused** (GitHub #856, issue #830; owner rulings of 2026-12-01).
  `":unit"`, `"S231: unit"` and `"S231 :unit"` loaded without the unit they wrote, with no
  diagnostic: an empty prefix names nothing, and the whitespace rule trimmed only the ends. Each
  of these is `malformed-document` now, one per key, subject the node, saying what the key is:
  - **every key with an empty prefix**, whatever follows it (`:unit`, `:note`, `:x`, `:`,
    `::unit`, `:unit:`; the ruling "refuse every one"), judged before the key is expanded, so no
    `@context` term reads it;
  - **a doubled colon after `S231`, `qudt` or a prefix the `@context` binds** (`S231::unit`,
    `qudt::hasUnit`); after any other prefix it is an IRI of that scheme and passes through
    (`vendor::note`);
  - **whitespace inside a key** that is, with the whitespace removed, a modeled key or one of the
    refused near misses (`qudt: hasUnit`, `S231:Un it`, `S231 ::unit`). A foreign key with
    whitespace that is no modeled key without it passes through (`ex:my label`), and a
    `@context` term of exactly that spelling is read through its binding; where the key is such
    a term bound to something else, the message names the binding and does not advise the S231
    spelling.

  The spelling to write (`S231:<name>`) is offered only where what follows the colons, or the
  key without its whitespace, is a modeled name. The key is copied once without its whitespace,
  a copy no longer than the key, and read as every key is, through the expansion budget. With
  surrounding whitespace too it is the whitespace near miss, once. On a node with a `@context`
  of its own, which is refused for that, neither is judged. Two pass-through pins moved: `un it`
  and `qudt:has Unit`.
  - **Corpus.** No tracked document and no `open-control-library` document writes such a key.
- **Breaking: an empty path segment in a namespace is a near miss** (GitHub #856, issue #830;
  owner ruling of 2026-12-01). `http://data.ashrae.org//S231#unit` loaded without its unit, and a
  composite typed `http://data.ashrae.org//S231#ExtensionBlock` ran its children: more than one
  `/` before a segment of the namespace's path was no edit of the near-miss reading. It is one
  now, alone or with any other (`https://data.ashrae.org//s231#unit`,
  `http://qudt.org/schema//qudt#hasUnit`), on keys and typing tokens alike, through a prefix as
  written: `vocabulary-namespace-mismatch`, one diagnostic. Each `/` is read once. Dot segments
  are still read as written. The pass-through pins of the empty segment in `oce-cxf` and
  `oce-author` (GitHub #822, #839) moved to refused, deliberately. No tracked or library document
  writes one.
- **The refusal of an S231 look-alike with no term says so** (GitHub #856, issue #636; the delta
  review of GitHub #839). `HTTP://data.ashrae.org/S231#`, `s231:` and their padded forms were told
  to "write it as `S231:`", naming an empty term; each now says the namespace or prefix has no
  term after it and to write `S231:` followed by the term meant. A padded look-alike whose term
  holds whitespace says "so as written it names no term after `s231:`…", where "as written" stood
  after the place it qualified.
- **Breaking: a nested composite's output whose every interior driver is disabled is refused**
  (GitHub #853, issue #849; owner ruling of 2026-12-01). GitHub #833 refuses a declared root
  output whose every connection was dropped for an inactive end, but a nested composite's output
  is erased by lowering, so the dropped driver was not traced through it: `sub.dis.y → sub.y → y`
  with `dis` disabled loaded, `y` absent from the boundary outputs with only an
  `undriven-boundary-output` warning, and the same two levels deep and where `sub` lists its
  disabled child's port as its own output. By Modelica's balanced-model rule an active nested
  output that had an interior driver, all of whose interior drivers were dropped, is now refused
  with `inactive-conditional-node`, the nested output as subject, whether or not anything reads
  it; the root output's warning, or an input's single-assignment refusal, stands beside it. One
  live interior driver is enough, and a nested output that never had a driver is not refused.
  The rule is local to the nested boundary, one pass over the authored relations with at most
  64 parent hops each. No tracked document changes outcome (25 nest a composite), nor do the
  OptimalStart fixtures of GitHub #832. A nested input whose only driver is disabled, and a
  dropped driver more than 64 pruned levels deep, which still loaded with only the warning, are
  refused by the issue #855 entries above.
- **A legal relation with a disabled end loads whichever end authors it** (GitHub #853, issue
  #849). A relation authored on a nested boundary port toward the disabled end that drives it
  (`sub.y → [sub.dis.y, y]` with `sub.src.y → sub.y` live; `sub.u → [sub.g.u, dis.y]` with `dis`
  outside `sub`) was walked as if the port drove the disabled end, so Step 9 saw two outputs
  joined and refused it with `direction-mismatch`, though the same relation authored on the
  disabled end loaded. Such a relation is now anchored on its inactive end, from the pruned
  node's claim, so the walk no longer carries the port's live driver onto it, and it is held to
  its types as authored, as the other spelling is. Both documents load; the two tests GitHub #833
  pinned them with now pin the load.
- **Breaking: a port the inactive nodes declare both an input and an output is refused where a
  connection names it** (GitHub #853, issue #849). Step 9 compares the directions of a dropped
  edge only where its inactive end has one, so a second disabled node listing `dis.y` as an input
  let `src.y → dis.y`, two outputs, load. Such a port is refused as `direction-mismatch`, the port
  as subject, once, wherever a connection with one active end names it.
- **Breaking: a nested composite's boundary port must declare a type that agrees with the
  connectors it joins** (GitHub #853, issue #831; owner ruling of 2026-12-01: the type must be
  declared). Nothing read a nested port's type, so one with no `@type`, one whose `isOfDataType`
  names no type and a Real port between two Integer connectors loaded, and its `min`, `max` and
  `nominal` were not read at all when the type could not be derived. Its type is now derived as a
  connector's is, with the same diagnostics (`malformed-document` naming the port,
  `unresolved-reference` naming the unresolved IRI), its bounds and `nominal` must ground to a
  number when it has none, and its type must equal that of every active connector it is
  connected with (a block port, by its class where a derived member declares no type, a root
  boundary port or another nested port): each disagreeing relation is `type-mismatch`, subject
  the nested port. The model a document that loads holds is unchanged; one that loads with a
  nested port typed by an `Analog` term (`S231:AnalogInput`, `S231:AnalogOutput`) now carries
  the connector's `analog-coerced-to-real` warning naming that port, where it had none. No
  tracked document changes outcome (the 25 that nest a composite hold 128 nested ports, none
  untyped, none mistyped, none Analog), nor do the OptimalStart fixtures of GitHub #832; the two
  tests in `resolve_nested_boundary_bounds.rs` that pinned the old reading now pin the refusals.
- **A connection with an inactive conditional end is dropped, and the checks Modelica keeps
  still apply** (GitHub #833, issue #837; owner ruling of 2026-12-01, which reverses the refusal
  recorded with #299). CDL §7.7.4 removes a disabled conditional instance together with its
  connections (MLS §4.4.5 agrees), and modelica-json translations keep such edges on
  specialized-away children, so an `S231:isConnectedTo` edge whose source or target is inactive is
  no longer refused with `inactive-conditional-node`: it is dropped after its active end is held
  to what an end of a surviving edge is held to. A dangling active end is
  `unresolved-reference`; where both ends have a direction and a type, two outputs or two inputs
  are `direction-mismatch` and two types `type-mismatch`, at a nested composite's boundary too.
  An input the dropped edge drove is held to single assignment, so one driven by an active and a
  disabled source loads with the active one. A declared root output whose every connection was
  dropped is refused with `inactive-conditional-node` naming the output, a root input read only
  by inactive nodes warns `unused-boundary-input`, and a disabled node that lists a port an active
  composite declares no longer removes that port. Every new refusal falls on an edge with an
  inactive end, which was refused before. Two limits it left at a nested composite's boundary,
  deferred to issue #849 by owner ruling of 2026-12-01, are closed by the entries above. The
  vendored corpus expectations lose all 44
  `inactive-conditional-node` errors, from four documents that each stay refused for their other
  diagnostics, and nothing else moves.
- **Breaking: a typing token that only resembles the S231 namespace is refused** (GitHub #839,
  issue #636; owner ruling of 2026-11-28). A `@type` or `isOfDataType` token is read in the S231
  namespace only as written; anywhere else it is read by its trailing term, and on a composite
  not at all. So a nested composite typed `HTTP://data.ashrae.org/S231#ExtensionBlock` or
  `s231:ExtensionBlock` loaded and ran its children as a composite's, and a connector typed
  `http://data.ashrae.org/s231#RealOutput` loaded. Two spellings are now
  `vocabulary-namespace-mismatch`, after expansion, whatever the term, on any node, subject the
  node:
  - **a near miss of the namespace:** the scheme, the host or the path in another ASCII letter
    case, a default or empty port, `https:`, a missing, repeated or wrong separator, alone or
    together (`http://data.ashrae.org:80/S231/Block`), the rule the `https:` spelling has had
    since GitHub #641, issue #620;
  - **a token that, as read, begins with `S231:` in another letter case** (`s231:`, a long s for
    the `S`): the prefix unbound, or bound and the token not expanded through it (whitespace
    after the `:`, or `//`). A bound prefix that expands the token is read through its binding.
  - **Every case variant of an S231 term is refused, under two codes:** these look-alikes as
    `vocabulary-namespace-mismatch`, and a term in another case in the namespace itself
    (`S231:extensionblock`) as `malformed-document`, by the vocabulary rule of GitHub #641
    (issue #620), as before.
  - **With surrounding whitespace** (`" s231:ExtensionBlock"`, `" HTTP://…/S231#Block "`), such a
    token is the whitespace near miss of GitHub #619 (issue #587): one `malformed-document`,
    whose spelling is the trimmed token's. A trimmed token read through a binding is joined to be
    judged only where its first bytes may be a look-alike, through the 8 MiB expansion budget.
  - **The message** names the namespace or the prefix as written and the term to write, each
    quoted in at most 64 bytes, offers no spelling for a term that holds whitespace (GitHub
    #623, issue #620), and is built only while the diagnostic list has room for it. A token
    costs one near-miss check (counted) and a look for a `:` in its first 13 bytes; an unpadded one
    allocates nothing to be judged, and a padded one whose first bytes may be a look-alike is
    joined through the expansion budget to be judged.
  - **Not refused:** a type in any other namespace. The ruling sets no shape rule for a
    composite's own class, so `http://example.org#ExtensonBlock` still loads. The near-miss
    classes are a closed list (the ruling of 2026-11-20, issue #675, and its extensions since);
    past them a namespace is read as written, with no RFC 3986 normalisation, so these load too:
    a percent-encoded octet (`…/%53231#`) or `ſ231` in the path, dot segments (`…/./S231#`,
    `…/x/../S231#`), an empty segment (`…//S231#`), a query or a path parameter (`…/S231?#`,
    `…/S231;x#`), another host (`www.`, a trailing dot, `data.aſhrae.org`, a fullwidth `ｄ`),
    another port (`:8080`, `:080`), user information, a near miss of the retired `S231P#`
    namespace other than its exact `https:` spelling, and a prefix that is no case of `S231`
    (`S2310:`, a fullwidth `Ｓ`, a combining mark). (Since GitHub #854 a prefix that is no scheme,
    the fullwidth `Ｓ` and the combining mark among them, leaves the token relative, refused as
    `relative-iri`, and since GitHub #856 the empty segment is a near miss.)
  - **Not built: the ruling's second rule**, a typing token whose expansion is no absolute IRI.
    27 tokens on 15 tracked documents are bare class paths (`CDL.Reals.Add`), and 14 of those
    documents load today. The owner ruled on 2026-12-01 to re-stamp them and then refuse with
    `relative-iri`, in the change after this one, which also refuses the empty segment. (Built in
    GitHub #854.)
  - **Corpus.** No tracked document (261, 18,199 typing tokens) and no `open-control-library`
    document (139, also re-stamped to the current namespace) changes outcome.
- **Breaking: a modeled key in a near miss of a namespace whose path is also in another letter
  case is refused** (GitHub #839, issue #830). Each near-miss edit of the S231 or a QUDT
  namespace was refused alone and together, but for the path's letter case, the one part RFC
  3986 leaves case-sensitive: `https://data.ashrae.org/s231#unit`, `s:unit` under
  `"s": "https://data.ashrae.org/s231#"`, `http://data.ashrae.org:80/s231#unit` and
  `https://qudt.org/schema/QUDT#hasUnit` loaded without the unit they wrote. A path in another
  ASCII letter case is now one more edit of the near-miss class, `vocabulary-namespace-mismatch`
  as the others, one diagnostic; with no other edit it keeps the letter-case refusal of issue #691
  (`malformed-document`). The QUDT unit vocabulary's path in another case
  (`http://qudt.org/vocab/Unit#hasUnit`) is a near miss of it too.
  - **Still passing:** a longer path in any case (`…/s231x#unit`, `…/QUDTx#hasUnit`), a name that
    is no modeled one, dot segments (`http://data.ashrae.org/./S231#unit`), and an empty segment
    before the path (`http://data.ashrae.org//s231#unit`, which the issue listed as a combination
    of refused edits: the doubled slash alone loaded too). The owner ruled on 2026-12-01 that an
    empty segment is a near miss, with a key's empty prefix and inner whitespace (the issue's
    item 3); the change after this one builds them. (Built in GitHub #856: the empty segment
    alone and with the path in another case is refused now.)
  - **Pins moved.** GitHub #822 pinned `https://data.ashrae.org/s231#unit`,
    `http://qudt.org/vocab/unit#hasunit` and `http://qudt.org/vocab/Unit#hasUnit` as pass-through
    keys; they are refused now, deliberately. Every refusal #822 pinned is unchanged.
- **Breaking: `hasUnit` in another letter case in the QUDT unit vocabulary is refused** (GitHub
  #839, issue #830). `http://qudt.org/vocab/unit/hasUnit` was refused (issue #675) and
  `http://qudt.org/vocab/unit/HasUnit` and `unit:HasUnit` loaded without their unit. `hasUnit` in
  any letter case in the unit vocabulary, or in a near miss of it, is now the
  `vocabulary-namespace-mismatch` it is in a near miss of a schema namespace.
- **The refusal of a bare modeled name that a `@context` term binds elsewhere names the binding**
  (GitHub #839, issue #830). `label` bound to `rdfs:label` was told to write `S231:label`, the
  wrong fix for an author who meant `rdfs:label`. The message now quotes what the term binds and
  offers both spellings: `S231:label` for the modeled property, a prefix or the full IRI for the
  bound one. The code, the subject and the refusal itself (owner ruling of 2026-11-28) stand.
- **A key whose expansion does not fit the budget is refused for that alone** (GitHub #839,
  issue #830). A bare modeled name bound to an IRI longer than the 8 MiB expansion budget, under
  `data.ashrae.org` and ending in a modeled name, was refused as `resource-limit-exceeded` and
  again as a bare name. It is now the budget refusal alone.
- **The subject of the `@context` invisible-character refusal is quoted** (GitHub #839, issue
  #830). It was the term's name as written, of any length and with the character raw; it is now
  the excerpt the message quotes, at most 64 bytes with the character written `\u{…}`.
- **Breaking, in place: a document's `@graph` lists at most 65,536 nodes** (GitHub #848, issue
  #808; owner ruling of 2026-12-01). `oce_cxf::import_cxf`, and so both facade load entry points,
  counts the first top-level `@graph`'s elements before it parses the document, in a pass that
  builds no node (it holds one byte for each level of nesting it is inside). A document listing
  more than `MAX_DOCUMENT_NODES` is refused with one `resource-limit-exceeded` error with no
  subject.
  - **Why.** A node is held whole whatever it writes. `{}`, three bytes of document, cost the read
    3,287 bytes, and the 8 MiB admission let 2.8 million through: about 7.8 GB (computed, not
    run). With the reader's copies removed (next entry) that would still be about 4.2 GB.
  - **The value.** 2^16, about 60 times the corpus maximum: 1,082 nodes
    (`cooling_only_controller.jsonld`); the library's largest lists 114. Every tracked document of
    200 nodes or more spends 353 to 684 bytes of document a node. The 8 MiB admission therefore
    holds at most about 59,500 nodes at the densest corpus layout, so only nodes averaging under
    128 bytes reach the budget. A power of two, so the node array never holds more than
    (2^15 + 2^16) × 672 bytes, 66,060,288.
  - **Order.** The count runs before the parse and checks JSON syntax alone (serde_json's
    `ignore_value`). It reads past invalid UTF-8 in a string, a lone-surrogate `\u` escape, a
    number out of range, nesting deeper than the parse's 128 levels and an element of the wrong
    shape, all of which only the parse refuses. So a document past the budget is refused for it
    whatever its elements hold. A syntax error before the 65,537th node is the exception: the
    parse reports it, having built at most the nodes counted. A second `@graph` is the parse's
    duplicate key, refused before its elements, so only the first is counted.
  - **Measured.** A refusal costs 416 bytes, an 8 MiB document included. A document of exactly
    65,536 nodes loads, at a 66,381,360-byte peak. No tracked or library document comes near it.
- **The reader holds one copy of each node, and a node is 672 bytes** (GitHub #848, issue #808).
  The read held three copies until it returned: the parsed document, a clone for `@context`
  expansion, and a clone lowering made. Expansion and lowering now work on the parsed document in
  place, and lowering holds the root's leaves and the lowered edges beside it.
  - **Breaking, the types.** `oce_cxf::Node`'s `value`, `min`, `max` and `nominal` are now
    `Option<Box<CxfValue>>`, and its `unit`, `quantity` and `display_unit` are
    `Option<Box<TermAttr>>`. Each was 72 bytes inline, so a `Node` is now 672 bytes, down from
    1,120. Read them with `as_deref()`. The wire shape, `parse_document` and `write_document` are
    unchanged.
  - **Measured** (debug, `allocation-counter`, 10,000 to 40,000 nodes): the read's peak per node,
    which the facade's load matches:

    | Shape | Bytes a node | Before |
    | --- | --- | --- |
    | `{}` | 1,651 | 3,287 |
    | the issue's `{"@id":"n<i>"}` | 1,656 | 3,184 |
    | nodes that are only an `@id` | 1,659 | 4,252 |
    | `AddParameter` blocks of four nodes | 1,765 | 4,897 |

    The read now peaks where its parse does: the node array, while it grows by doubling. Pinned by
    `oce-api`'s `tests/cxf_node_cost.rs`.
  - **Unchanged.** Every import outcome. The outcome golden of the 227 tracked fixtures, the
    fixture and provenance goldens, and the content ids are byte-identical.
  - **Not done.** The rest of a document still costs the parse in proportion to its bytes before
    anything counts it (issue #847). The most costly content is objects in a node's pass-through
    keys: each non-empty map is a `BTreeMap` leaf of about 632 bytes, plus serde's buffered copy
    until its node is read whole. Measured per byte of document: 177 for nested maps, 142 for
    `{"":0}` objects, up to 128 for a value list of zeros. So the worst case at the 8 MiB
    admission is at least about 1.5 GB, from pass-through objects; that is computed by linear
    extrapolation, not run.
- **Breaking: a property key carrying a Unicode format or control character is refused**
  (GitHub #822, issue #691; owner ruling of 2026-11-28). Any key of a `@graph` node, in any
  namespace and a `@`-keyword among them, that carries a `Cf` or `Cc` character is
  `malformed-document`, subject the node: the rule a typing token (GitHub #641) and a term
  (GitHub #646) are already held to. Before, `"S231:unit\u{200B}"` and `"qudt:has\u{AD}Unit"`
  named no modeled property, stayed in the pass-through map, and the document loaded with no
  diagnostic and with the content id of the document that writes no unit.
  - **Whitespace.** A tab or a line break among a key's surrounding whitespace is the whitespace
    near miss it has been since issue #383 where the trimmed key names a modeled property, and
    this refusal on any other key (`"ex:note\t"`). Spaces alone around an unmodeled key still
    pass.
  - **The message** names the first such code point and quotes the key in at most 64 bytes with
    each such character written `\u{…}`. A megabyte key or node `@id` does not size it.
  - **Cost.** Each key is read once. No tracked or `open-control-library` document writes such a
    key (35,091 and 10,129 keys examined).
- **Breaking: a `@context` term whose name or IRI carries a Unicode format or control character
  is refused** (GitHub #822, issue #691; owner ruling of 2026-11-28). `"v":
  "http://example.org/v\u{200B}#"` and a term named `"S\u{200B}231"` are `malformed-document`,
  subject the term, once each and where the context is read, whether or not anything is
  written through the term. Every key, typing token and `@id` read through such a term would
  carry a character no reader can see and none of them writes; a key and a typing token were
  refused one by one, and an `@id` was not. An IRI that is refused for its form (a tab makes
  it no absolute IRI) keeps that refusal. The message quotes the term and the IRI in at most
  64 bytes each with the character written `\u{…}`. No tracked or library document binds one
  (580 and 278 terms examined).
- **Breaking: a key that is a modeled key in another letter case is refused** (GitHub #822,
  issue #691; owner ruling of 2026-11-28). JSON-LD terms are case-sensitive, so `S231:Unit`
  named no modeled property and the unit under it was dropped without a word. A key that is a
  modeled key once compared without case is now `malformed-document`, subject the node, the
  message naming the key to write.
  - **The local name**, in a namespace the property is read in: any of the 25 modeled terms and
    the two second spellings in the S231 namespace (`S231:Unit`, `S231:hasunit`,
    `http://data.ashrae.org/S231#MIN`, or through another prefix bound to it), and `hasUnit` in
    either QUDT schema namespace (`qudt:HasUnit`).
  - **The prefix**, where the `@context` does not bind it: `s231:unit`, `QUDT:hasUnit`,
    `Qudt:hasUnit` (RFC 3986 §3.1 compares a scheme without case). Under a prefix the document
    binds to another namespace, the key is that vocabulary's and passes.
  - **The whole expansion.** The namespace's path is the one part RFC 3986 leaves
    case-sensitive, so no namespace rule reads `http://data.ashrae.org/s231#unit` as S231's,
    and it loaded without its unit. A key whose expansion is a modeled key's once ASCII letter
    case is ignored anywhere in the namespace, with the name in any case, is refused:
    `http://data.ashrae.org/s231#unit`, `HTTP://data.ashrae.org/s231#Min`,
    `http://qudt.org/schema/QUDT#hasUnit`, as a full IRI, through a prefix bound to such a
    namespace, or as a `@context` term (`"myUnit": "http://data.ashrae.org/s231#unit"`). Only an
    expansion no longer than the namespace and 72 bytes is compared, in place.
  - **The prefix with a long s.** `ſ231:unit` under no such binding is refused as `s231:unit`
    is.
  - **Case** of a name is compared over Unicode's full lower and upper mappings
    (`char::to_lowercase`, `char::to_uppercase`), so a long s for `s`, a Kelvin sign for `k`
    and the ligature `ﬁ` for `fi` are case differences too, and `İ` for `i` is not. A namespace
    is compared over ASCII letter case.
  - **Not normalised:** the key is refused, never read as the property. No tracked or library
    document writes one.
- **Breaking: a modeled name with no prefix is refused** (GitHub #822, issue #691; owner ruling
  of 2026-11-28). `"unit": "K"` on a node named no property at all: this engine reads no
  `@vocab`, so a key with no `:` has no expansion unless the `@context` defines it as a term,
  and the unit under it was dropped without a word. A key with no prefix that is one of the 27
  modeled names in any letter case (`unit`, `Unit`, `MIN`, `hasUnit`) and that nothing reads is
  now `malformed-document`, subject the node, the message naming the key to write.
  - **What is read stays read.** A `@context` term bound to the modeled property
    (`"unit": "http://data.ashrae.org/S231#unit"`, whatever the term's name and case) is that
    property, as before.
  - **A term of a modeled name bound elsewhere is refused too**: `"label":
    "http://www.w3.org/2000/01/rdf-schema#label"` with the key `label`, and the key `unit`
    where the context binds `unit` as the QUDT unit prefix, as modelica-json's does. Write the
    property under a prefix (`rdfs:label`). A term bound to a near miss of the property keeps
    the namespace refusal.
  - **Still passing:** a name with no prefix that is no modeled name (`units`, `description`).
    No tracked or library document writes a modeled name without a prefix (3 keys with no
    prefix and no term among 35,091; none among 10,129).
- **Breaking: a modeled term in a scheme-case, host-case, default-port or separator variant of
  the S231 namespace is refused** (GitHub #822, issue #691; owner ruling of 2026-11-28).
  `HTTP://data.ashrae.org/S231#unit`, `http://DATA.ASHRAE.ORG/S231#unit`,
  `http://data.ashrae.org:80/S231#hasUnit`, `https:` with any of those, and a missing, repeated
  or wrong separator (`…/S231/min`) are `vocabulary-namespace-mismatch`, as the same term in
  the plain `https:` spelling has been since issue #383: RFC 3986 reads the first three as the
  same IRI (§3.1, §3.2.2, §3.2.3), and a string comparison read them as another vocabulary. By
  full IRI, through a prefix bound to the variant, or as a `@context` term.
  - **With the name in another letter case too** (`HTTP://data.ashrae.org/S231#Unit`, `s:Min`
    under `"s": "HTTP://data.ashrae.org/S231#"`) it is the same one refusal, which says both;
    and `hasUnit` in another case in a near miss of a QUDT schema namespace
    (`https://qudt.org/schema/qudt#HasUnit`) is the refusal `hasUnit` gets there.
  - **Left as pass-through keys**, pinned as loading: another host (`www.`), a port that
    is not the scheme's default (`http:` with `:443`, `https:` with `:80`, `:080`), user
    information, a percent-encoded octet (`uni%74`), a versioned path, an unmodeled term in a
    near-miss namespace, `https:` together with a path in another letter case, a path that is
    S231's only under a Unicode case mapping (`…/ſ231#unit`), and `hasUnit` in another letter
    case in the QUDT unit vocabulary. (The path's case with another edit and `hasUnit` in
    another case in the unit vocabulary are refused since GitHub #839, issue #830.)
  - **Cost.** A key is read whole only when its expansion is under `data.ashrae.org` and ends in
    a modeled name in some letter case, or ends in `hasUnit` in another case, judged on the
    first 24 bytes and the ending without joining it; such a key
    read through a prefix is joined through the 8 MiB expansion budget, as an unread `hasUnit`
    key is. 20,000 keys ending in `label` or `unit` in another vocabulary cost no near-miss
    check (counted).
  - **Both readers agree:** the authoring importer refuses every such key as `unknown-key`, by
    its closed `@context` and key set; a test puts each probe to both.
- **Breaking: a malformed `unit`, `quantity` or `displayUnit` on a nested composite's own
  boundary port is refused** (GitHub #822, issue #651; owner ruling of 2026-11-28). Rule 6
  erases such a port, and nothing read its node: `sub.u` loaded with a `unit` of `5`, a blank
  one, a typed literal with a key beside its value, and `"K\u{200B}"`. Each active boundary
  port of an active nested composite, at any depth and whether or not a connection names it,
  is now held to what a block port and a root boundary are: the three term shapes, the blank
  and the invisible-character rules, the closed unit table for an IRI node
  (`non-subset-construct`), and no term at all on an Integer, Boolean or enumeration port. The
  codes, the messages and the subject (the port) are a connector's.
  - **Corpus.** 108 nested boundary ports in the tracked corpus, 61 of them carrying a term, in
    two G36 fixtures; all Real, all strings; none is refused. `open-control-library` has no
    nested composite.
- **Breaking: a nested boundary port's `unit` and `quantity` must agree with the connectors it
  is connected with** (GitHub #822, issue #651; owner ruling of 2026-11-28). `"K"` on `sub.u`
  wired to an inner port declaring `"degC"` loaded, and the §7.10 gate saw `degC` alone. OBC
  §7.12 connects a composite's "inputs connectors and output connectors" like any block's, and
  OBC §7.10 requires that where `quantity`, `unit`, `min` or `max` "are set to a non-default
  value for both connector variables, then they must be equal".
  - **The rule.** The connectors one signal passes through are one group: the connected
    component of the document's connections over every active connector, root boundaries and
    ports at any depth included. A group in which a nested boundary port declares a `unit` (or
    a `quantity`) and the declaring members do not all declare the same text is refused as
    `unit-quantity-mismatch`, once per group and term, subject the first such nested port in
    `@graph` order. A unit written as a mapped IRI node is compared as its unit string.
  - **The message** lists at most four of the conflicting values, each in at most 64 bytes with
    every character outside printable ASCII escaped, so a Kelvin sign (U+212A) is printed
    `\u{212a}` beside the `K` it disagrees with, never as a second `K`.
  - **Nothing is propagated** (owner ruling of 2026-11-28). A nested port's term is compared
    and dropped with the port, so a document that loads is the model it was: no unit a host
    reads, no point row and no content id moves. §7.10's other half ("this value is applied to
    both connector variables") is not built for a nested port: it would give a unit to 88 block
    ports, a quantity to 46 and bounds to 35 in two tracked G36 fixtures and move their content
    ids (measured). It is deferred to issue #829, which decides it together with a root
    input's (issue #632) in one golden-regeneration change.
  - **Cost.** A union-find over the connections, one node lookup per distinct endpoint, and one
    sort of the declarations, which only a document with a declaring nested port pays: 2,048
    nested ports in one group are compared in under `2 d log d` comparisons (counted), where
    pairing each with each member would be 8.4 million.
  - **Corpus.** No tracked or library document is refused: the 61 declaring ports agree with
    their groups. The 46 fixture goldens, the 422 provenance goldens and every pinned content id
    are byte-identical.
- **Breaking: a nested boundary port's `min`, `max` and `nominal` are read, and its `min` and
  `max` must equal those of the connectors it is connected with** (GitHub #822, issue #651;
  owner ruling of 2026-11-28). `sub.u` loaded with a `min` of `"notANumber"`, and with `min 0`
  wired to an inner port declaring `min 5`. OBC §7.10 names `min` and `max` beside the unit:
  where they "are set to a non-default value for both connector variables, then they must be
  equal".
  - **Shape.** A nested boundary port of a derivable type is now read by the reading a block
    port gets, whole: a bound or a `nominal` that does not ground to a number
    (`grounding-failed`, or `malformed-document` for a value of another kind), a bound on an
    Integer port that is no integer, a `nominal` on an Integer or Boolean port, and any
    attribute on a Boolean or enumeration port are refused with a connector's codes and
    messages, subject the port.
  - **Agreement.** In the group of the entry above, a `min` (or a `max`) a nested port declares
    must equal the `min` (the `max`) of every member that declares one, or the document is
    `unit-quantity-mismatch`, once per group and attribute, subject the first such nested port
    in `@graph` order. Bounds are compared by their bits, as the §7.10 gate compares them
    (`0.0` is not `-0.0`); an Integer literal on a Real port is the Real it grounds to; a Real
    bound is held only against Real bounds and an Integer one against Integer ones.
  - **`nominal`** is held to its shape and compared with nothing: §7.10 does not name it, and
    the gate excludes it from unification.
  - **A port whose type cannot be derived** (no `@type`, an `isOfDataType` that names none) has
    its three terms held to their shape and compared, and its bounds are not read: a bound
    grounds to a number of the port's type. Nothing reads a nested port's type; such a port
    loaded before and loads now.
  - **Nothing is propagated**, as for the unit (issue #829).
  - **Corpus.** No tracked document is refused (35 nested ports declare a `min` and 35 a `max`,
    in 12 groups, each agreeing with its group); goldens and content ids are byte-identical.

- **The reader looks a boundary input's IRI up once, not once for every input it drives**
  (GitHub #816, issue #815). Three reader steps repeated work for every input a boundary input
  drives:
  - Step 9 sorted the boundary-driven inputs, and the pass-through pairs, with a key that hashed
    the IRI on every comparison.
  - The declarations hashed the IRI into two sets for every input.
  - The minted-alias check searched the owner's input list for every input.
  
  Each key is now computed once per element and each position looked up once per shared
  allocation. The sets read each allocation's text once, and the positions come from a table built
  in one pass. Order, diagnostics and outcomes are unchanged.
  - Measured (release): 16 boundary inputs with 64 KiB IRIs over 2,000 / 4,000 / 8,000 targets read
    in 44 / 56 / 96 ms and load in 51 / 69 / 115 ms. Before, they read in 140 / 261 / 506 ms
    with GitHub #812, and loaded in 340 / 639 / 1,288 ms on `c60c02ad`, before either change.

- **A boundary input passed through to many outputs is held once** (GitHub #812, issue #811).
  The reader copied the input's IRI twice for each pass-through pair it collected, and the
  lowered pass-through block's input connector kept one of those copies. One long input passed to
  `n` outputs read at 2 copies of its IRI per output and held 1. Each pair now carries the
  endpoint table's shared subject, and the output's distinct drivers are recorded by interned
  identity instead of formatted text. No outcome, diagnostic or graph field changes. Measured:
  0.00 copies per output, read and held.

- **The export and the reader find boundary-driven inputs by set, not by search** (GitHub #812,
  issue #811). The export plan searched `external_inputs` for every block input. It searched the
  boundary-driven inputs again, comparing IRIs, for every declared boundary input. And it searched
  its planned boundary nodes by IRI for every boundary-driven input. The reader's single-assignment
  check also searched `external_inputs` for every input. Each search was quadratic in a boundary's
  fan-out, and the IRI comparisons also scaled with the IRI's length. Each is now a set or a map
  built once, answering exactly what the search answered.
  - Measured (release): exporting a boundary input fanned out to 4,000 / 8,000 / 16,000 targets
    takes 6.4 / 13.1 / 27.6 ms (before, 7.6 / 19.6 / 55.7). Sixteen 64 KiB boundary IRIs over
    2,000 / 4,000 / 8,000 targets export in 5.4 / 8.2 / 14.9 ms (before, 45 / 88 / 182).

- **The identities a document holds under its blocks' instance IRIs are held to 8 MiB**
  (GitHub #809, issue #807; owner ruling of 2026-11-23). **Breaking, in place:** a document
  whose identities take more is refused. A scalar parameter is held under its block's IRI and
  exported as `<IRI>.<name>` whatever its node is called, a padded `hasInstance` output is the
  identity `<IRI>.<name>` the document never writes, and an input a boundary drives is exported
  as `<IRI>.in<position>`, so none of them costs the document the IRI's length: a node `urn:p.k`
  that 500 instances list costs each listing about 20 bytes, and each IRI can be 64 KiB written
  once under a `@context` prefix. No budget counted them: the export of a model the facade loads
  wrote up to about 296 MiB of them, and the graph `oce_cxf::import_cxf` returned alone, whose
  undeclared names the facade's load gate never sees, any amount.
  - **The rule.** `MAX_DOCUMENT_INSTANCE_PATH_BYTES` (8 MiB, `pub(crate)`, in
    `oce-cxf/src/instance_path_budget.rs`) counts the instance IRI as expanded, `.`, and the name
    or `in` and the position of every listing of a scalar parameter (declared by its class or
    not; a node many instances list counted for each listing), every padded output, and every
    boundary-driven input, with checked arithmetic, on `import_cxf` and so on both facade
    entry points.
  - **When.** The padded outputs of each active `hasInstance` instance together, in `@graph`
    order, before lowering builds any of them; each parameter listing as Step 7 reads it, before
    anything is built for it (an array listing goes to the array budgets, never here, and a
    scalar listing's string value to the string budget after this one); each boundary-driven
    input once Step 9 has found it. Whether a document is refused does not depend on that order;
    which identity is refused does, and both orders are pinned.
  - **The refusal.** `resource-limit-exceeded` on the listing, the instance or the boundary
    input, naming an excerpt of the IRI; it reserves nothing. An instance whose padded outputs do
    not fit ends the read before lowering.
  - **Not counted**, and what bounds each: authored port, member and boundary IRIs (the document
    spells them, so the 8 MiB admission and the 8 MiB expansion budget); array element paths (the
    array budgets); `<IRI>.out<k>`, which the export mints only for an output with no IRI, which
    the reader never makes.
  - **What loads today and is refused.** No tracked or `open-control-library` document holds
    more than 15,240 bytes of these identities (`cooling_only_controller.jsonld`: 167 parameters,
    43 boundary-driven inputs, 213 blocks), and none has an instance IRI over 128 bytes; the
    540-load corpus reads, loads and exports byte-identically.
  - **The export's worst case**, computed, not run: those identities, written at most three
    times each, at most 24 MiB; the blocks' `@id`s at most 16 MiB; the array elements about
    188 MiB, or 216 MiB with strings: about 256 MiB, where it was about 512 MiB. The rest of the
    document's text (type IRIs, keys, 36 bytes and the value a parameter, about 73 a minted input
    and 62 a padded output, authored IRIs as written) is in proportion to the document, measured
    with short IRIs at up to 2.65 times it, about 22 MiB at the 8 MiB admission, and 12 MiB more
    for authored IRIs written through the `@context` expansion: about 290 MiB in all. A graph
    `import_cxf` returned is now bounded by the same budgets, plus its blocks' IRIs and the rest
    of its document's text, which grow with its document. The facade's 8 MiB admission refuses
    any document large enough to approach the budget with realistic content (these identities
    are about 3.6% of the corpus's document bytes), so in practice it binds `import_cxf` callers
    with very large documents, which should split the model.
  - **Evidence.** `oce-cxf` `instance_path_budget_tests.rs` (the budget's edges at its real size,
    overflow, a refusal reserving nothing, the excerpt) and `resolve/instance_paths_tests.rs`:
    every kind at once read at exactly its bytes and refused a byte short, literal and prefixed
    alike; each kind refused where it is charged; a shared node charged for each listing, the
    refused listing following `containsBlock` order in both orders; an array listing not charged;
    eight listings under an IRI of 1 MiB less 2 bytes taking exactly 8 MiB, and refused a byte
    longer. `oce-api` `cxf_instance_path_cost.rs`: 256, 512 and 1,024 listings under a 64 KiB
    IRI (16 to 64 MiB of identities, documents of 81 to 126 KB) refused past the first 126 at
    peaks of 2.6, 3.9 and 6.3 MB, 4,834 bytes a listing.

- **The reader checks boundary inputs against the identities an export mints without spelling
  them** (GitHub #809, issue #807). Checking that no boundary input is named like a parameter's
  or a boundary-driven input's exported `@id`, the reader built every one of them into a set,
  about twice the block's IRI a parameter, whether the class declared the name or not, before
  the facade's load gate refused an undeclared one. One leaf under an 8 KiB IRI listing 500
  undeclared parameter nodes, a 63 KB document, read at 10.3 MB, about 5.1 KB + 2.0 × the IRI a
  parameter, and an 8 MiB document projected to about 80 GB. Both identities end in a suffix
  with no `.`, so each boundary input is now split once at its last `.` and its parts looked up
  (a block's instance IRI; one of its parameter names, or `in` and a position as the export
  writes it, no sign and no leading zero), and nothing is built. Measured, the same document
  reads at 2.2 MB, and a parameter costs the reader about 5 KB whatever its block's IRI, the
  reader's fixed cost for each node (issue #808): 256 parameters under 2, 4 and 8 KiB IRIs read
  at 1,395,107 / 1,425,827 / 1,487,267 bytes. The answers
  are unchanged: `oce-cxf` `export_declared_input_attrs` pins the spellings the split refuses
  (`in0`, `in1`, a parameter's name whatever its node) and the ones it leaves alone (`in00`,
  `in01`, `in2`, `in`, `in+1`, `IN0`, a nameless parameter, a prefix that is not the whole IRI).
  The cost is pinned at 1x/2x/4x by `oce-api` `cxf_instance_path_cost.rs`.

- **An export peaks at its bytes and a few percent more** (GitHub #806, issue #803). The exporter
  built every node of the document before serializing it: a 1,120-byte node for each array
  element, more while the node vector grew, and its plan held copies of every block's IRI and of
  each parameter's and minted port's `@id`. A `MatrixGain` whose `K` is 128 × 128 exported 1.67 MB
  at a peak of 58.7 MB, the 256 × 256 gain the minted budget admits was projected at about 235 MB,
  and documents of many instances, blocks or minted ports peaked at 2.9 to 4.1 times their bytes.
  It now writes one node at a time into a buffer of exactly the document's size, measured by a
  first pass that only counts the bytes; every node is written by a view that spells each `@id`
  (a block's IRI, a parameter's `<IRI>.<name>`, a port's own IRI or `<IRI>.in<k>`) and each
  string's CDL literal straight from the graph; the plan borrows every IRI, and its duplicate
  check holds a parameter's and a minted port's `@id` as parts, compared as the bytes they spell.
  No outcome, byte or diagnostic changes, and no limit is added. The export's deferral warnings
  borrow their block's IRI as well (issue #799).
  - **What it costs now** (debug, `allocation-counter`, peak over bytes): `CDL.Reals.PID`
    instances listing shared parameter nodes 1.001 (before, 2.93); 1,024 blocks 1.016 (3.56);
    1,024 minted ports 1.026 (4.08); a 128 × 128 gain 1.034, 1,723,336 bytes for 1,667,236
    (before, 58,704,353); 90 × 90 under a 921-byte root 15,869,468 for 15,828,568 (68,096,216);
    256 × 256 6,820,936 for 6,709,540; array elements whose paths are a dozen bytes about 1.16,
    where the duplicate check's fixed 40 bytes for each `@id` counts. A refused plan of 1,024
    parameters on a block whose IRI is 1, 4 or 16 KiB peaks at 76,624 / 82,768 / 107,344
    (before, 3,305,436 / 12,767,196 / 50,614,236). What an export requests in all is now 1.0 to
    2.2 times its bytes (before, 4.5 to 78): 1.003 for the `PID` instances, 1.04 for blocks, 1.06
    for minted ports, 1.8 for the gains and 2.2 for array elements with a dozen-byte path, where the
    duplicate check's entries, freed before anything is written, are most of it.
  - **The bound, stated, with no limit (owner decision of 2026-11-22).** The bytes, each `@id`
    written as it is spelled, `B` the bytes of a block's instance IRI: each parameter, scalar or
    array element, 2 × (B + 1 + name) + 36 + its value's text (a Real at most 24 bytes, a
    string's CDL literal at most 6 times its text plus 4); each input port with no IRI of its own,
    as every input a boundary drives is, 3 × (B + 3 + digits) + about 73; each such output port
    2 × (B + 4 + digits) + about 62; each block 2 × B + its type IRI + about 70; each authored
    port, boundary and boundary-output IRI two or three times, as the document spells it. A `PID`
    instance writes its IRI 32 times (1,049,504 bytes an instance under a 32 KiB IRI); 16 of them
    are a 45,826-byte document when the IRIs are written under a `@context` prefix, and export
    16.8 MB. For a model the facade loads, computed from those terms, not run: the array elements
    about 188 MiB (2^20 Real elements whose paths take the 64 MiB path budget) or 216 MiB (strings
    at the string budget); the scalar parameters and minted ports, which **no loader budget counts
    today (issue #807)**, at most 37 copies of each instance IRI (`CDL.Reals.PIDWithReset`: 12
    scalar parameters, 3 boundary-driven inputs, and its output, whose `@id` the `hasInstance`
    dialect pads as `<IRI>.<name>` when the document lists no output) over at most 8 MiB of
    instance IRIs (each spelled at least twice, against the 8 MiB document or the 8 MiB
    `@context` expansion budget), about 296 MiB; about 512 MiB with both, the peak a few
    percent more. A hand-built graph, or one from `oce_cxf::import_cxf` that never passed the
    facade's validation, is bounded only by these terms applied to the graph: an IRI shared by `N`
    parameters is written `2N` times, and bounding such a graph is the host's responsibility
    (`docs/host-responsibilities.md`, the `export` rustdoc).
  - **Evidence.** `oce-cxf`:
    - `export_write_tests.rs`: the bytes equal the document built in full of `Node`s and
      serialized with `write_document`, and the counting pass equals them with the buffer's
      capacity (also a debug assertion in the writer). Covered: every fixture the exporter
      accepts; identities, names and values that need escaping (U+2028, U+2029, U+007F, control
      and non-BMP characters among them); Reals of every written form; arrays of rank 1 to 3;
      strings; a partial export beside deferred blocks; an export whose list ends partway
      (nothing written); a parameter's `@id` held in parts colliding with the same `@id` spelled
      whole, in either order.
    - `export_write_generated_tests.rs`: 4,000 hand-built graphs drawn from a fixed seed (1,058
      accepted and compared, 62 of them with ports at two-digit positions; 2,942 refused).
      Minted port ids at two-digit positions (`.in10`, `.out11`) are also pinned by bytes stated
      by hand.
    - `export_emitted_ids_tests.rs`: an `@id` in parts, a parameter's or a minted port's,
      compares and dedupes as the `String` it spells.

    `oce-api` `cxf_export_element_cost.rs`: the peak within a stated share of the bytes at
    1x/2x/4x for gains under short and long roots, `PID` instances (bytes exactly linear, 32
    copies of the IRI an instance), many blocks, many minted ports, string arrays, a node listed
    by four leaves and a hand-built block sharing one IRI; the plan flat in the IRI's length.

    The 540-load corpus (tracked documents, `open-control-library` as written and rewritten)
    records identical load outcomes, content ids, blob bytes, diagnostics and export bytes
    against the base.

- **The G36 enumeration check builds a refusal only when the list keeps it** (GitHub #806, issue
  #799). A parameter typed by a G36 enumeration is judged once for each instance that lists it,
  and its refusals quote the value's text or the typing IRI; each was built and then pushed, so a
  node with a 64 KiB value listed by 1,024 instances built 64 MiB of messages after the read's
  list had ended at 8 MiB. Each refusal is now raised, built only while the list has room, and the
  non-canonical typing-IRI refusal is described first and built only when raised. Diagnostics are
  byte-identical; each refusal's code, subject and text is pinned by `oce-cxf`
  `enumeration_parameters_tests.rs`. Measured on that document (a string literal, which grounds once): 42,656,686 /
  49,200,742 / 62,289,774 bytes requested at 256 / 512 / 1,024 leaves, 25,563 a further leaf
  (before, 67,844,910 / 124,765,414 / 238,607,342, 222,346 a further leaf). Pinned by `oce-api`
  `cxf_g36_enumeration_check_cost.rs`.

- **The exporter borrows a connector's diagnostic subject** (GitHub #806, issue #799). Each
  connector's subject, a copy of its block's IRI, was built whether or not a finding used it; it
  is now borrowed from the graph and copied only by a finding that is raised. 1,024 outputs of a
  block whose IRI is 64 KiB export requesting 664,452 bytes in all, 519 a further output (before,
  72,837,190, 70,494 a further output). Diagnostics are byte-identical. Pinned by `oce-api`
  `cxf_export_element_cost.rs`.

- **The array elements a document mints are held to 65,536 and 8 MiB of paths** (GitHub #802,
  issue #756; owner rulings of 2026-11-22). **Breaking, in place:** a document whose broadcasts,
  array expressions (brace literals included) and further listings of an array node together
  mint more than 65,536 elements, or mint elements whose paths take more than 8 MiB, is refused,
  where it loaded (or was refused later, after the reader had built every element) while it fit
  the element and path budgets. No tracked or `open-control-library` model mints more than 12
  elements or about 1.1 KB of paths (the vendored `ReliefFanGroup` translation, refused for other
  reasons), none lists a written array twice, and none that loads mints one.
  - **What was wrong.** A broadcast (`q[n]` with the value `[v]`), an array expression
    (`fill(v, n)`) and a further listing of an array node make `n` elements from values the
    document writes once, at about 339 bytes an element at the reader's peak with a short
    instance IRI and about 1.9 bytes more for each byte of its path. The element budget let
    `q[1048576]` broadcasting `1.5`, a 5.6 KB document, read at a peak of about 355 MB (11.2 /
    22.3 / 44.4 MB measured at 32,768 / 65,536 / 131,072) and once load at 786 MB; a written
    `q[1024]` listed 1,024 times, about 26 KB, read at about 304 MB; and a broadcast of 65,536
    under a 1,005-byte IRI, 12 KB, at about 142 MB (projected).
  - **The budgets.** `oce_cxf`'s `MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS` (65,536) and
    `MAX_DOCUMENT_MINTED_ARRAY_PATH_BYTES` (8 MiB), beside `MAX_DOCUMENT_ARRAY_ELEMENTS` and
    `MAX_DOCUMENT_ARRAY_PATH_BYTES`, against which minted elements and their paths count too.
    Minted: every element of a broadcast on two or more elements, of an array expression of any
    kind, and of every listing of an array node after the first that reserved its elements, whatever
    the spelling; the first listing of a JSON list writes its elements and mints none. Each listing
    of a node is charged as a listing of a separate node would be, its grounding shared or not
    (issue #749), except that one node's first listing writes. "First" means first in
    `containsBlock` order, and a further listing's minted paths are spelled under the IRI of the
    instance that lists it, so a document's outcome can depend on that order when its owners' IRIs
    differ in length: a written `q[8322]` listed by `urn:c0` and then by an instance with a
    1,005-byte IRI is refused, and in the other order reads (deterministic, and no bound escapes:
    the long first listing is charged to the 64 MiB path budget). A document may hold at most 65,536
    elements written as array expressions, and one brace literal holds at most 4,095, so 17 brace
    literals of 4,000 elements are refused where the same values as JSON lists read: large arrays
    belong in JSON lists. Both are charged after the element and path budgets, before the value is
    read or any name or element is built; crossing either is `resource-limit-exceeded` on the
    parameter node, naming the limit, and reserves nothing. So a document refused before is still
    refused, though its diagnostics can differ: a parameter these budgets refuse no longer draws on
    the element budget, so a later one that used to be refused may fit (the 1.5 KB document of four
    `p[1048576]` broadcasts, issue #365, went from three element-budget refusals to four minted
    ones).
  - **What it costs now.** The issue's document and its `fill(1.5, 1048576)` spelling are refused at
    peaks of 126,587 and 126,425 bytes, the same at 262,144 and 524,288 elements; the long-IRI
    broadcasts at 16,384 to 65,536 at 151,779. At both budgets together a document reads at 25.9 MB
    as one broadcast (65,536 elements, 8,377,502 bytes of paths) and at 27.5 MB as a written
    `q[1024]` listed by 65 instances with 120-byte IRIs, and a `MatrixGain` whose 256 × 256 `K` is
    broadcast under a 116-byte root loads at 49.7 MB, 140.3 MB requested; under a 921-byte root a 90
    × 90 gain loads at 26.5 MB and a 128 × 128 one is refused at 5.2 MB. A leaf listing one array
    node twice is still refused as `duplicate-parameter` by the validator, after a reader peak of
    about 19.5 MB at the minted budget (25.7 MB for the facade load). Exporting such a model was not
    bounded then (issue #803, the first entry of this section).
  - **Where elements are made, swept.** Only the reader's expansion of a preserved array makes
    table elements. Array connectors, array instances and composite array declarations are
    refused before they are grounded; a class whose port count comes from a parameter is refused
    in the `hasInstance` derivation; authored vector ports are each written in the document; the
    buffers a width parameter or `MatrixGain`'s `K` sizes inside a block are the constructed
    budget's (GitHub #721, #788); and an evaluation that builds an array it does not keep (a
    symbolic `sizeOfDimensions`, a leaf's array member read in a guard scope, an expression longer
    than its declared shape) is held to `oce-expr`'s 2^20 elements an array and the evaluation
    budget, and dropped at once.
  - **Evidence.** `oce-api` `cxf_minted_array_cost.rs`: the issue's broadcast and its `fill`
    refused with the peak pinned and flat at 1x/2x/4x; exactly 65,536 read and 65,537 refused
    for a broadcast, two dimensions, an array expression, two arrays, brace literals (the same
    values as JSON lists read) and a written `q[1024]` listed 65 times by one leaf or 65 leaves;
    shared against separate nodes and the same refusal whatever order the owners come in; and
    the facade's duplicate refusal with its peak. `cxf_minted_array_path_cost.rs`: the minted
    paths at 8 MiB and one byte past, for one row and for 64 rows, under a 1,005-byte IRI and
    for a re-listed node; long-IRI broadcasts refused at a flat peak; shared against separate
    nodes; a broadcast's refusal the same in any owner order under IRIs of one length, and both
    orders of the short and long owners above; the worst cases at both budgets; and the
    921-byte-root gain. `oce-cxf` `arrays_tests.rs` pins each budget's edge, the order of the
    four checks, that a refusal reserves nothing from any budget, what counts as minted, and that
    a node's first listing writes and each later one mints. `resolve_load_bounds.rs` and
    `hostile_load_bounds.rs` pin the element budget's edge with arrays that reserve their
    elements and are refused for their length, building no 2^20-element table; no test reads a
    document of 2^20 elements any more (it would hold about 640 MB; issue #804). Documented in
    [host responsibilities](docs/host-responsibilities.md) and the composite subset.

- **A value many owners read is grounded once for the document, and each owner is charged what
  grounding it again would spend** (GitHub #797, issue #749). A parameter node that many leaves
  list was grounded again by each leaf in resolver Step 7, and a declaration many composites list
  again by each composite in lowering and in the guard scope of each composite with a conditional
  child, where it was also parsed again for the declarations' dependency order. Each grounding
  lexed the value's text and built its result anew, so a long string cost `owners × text` while
  each further owner cost the document a reference: 1,024 `Constant` leaves listing one 60 KB
  string, a 702 KB document, requested 1.31 GB before the string budget refused them (reproduced
  on the base, debug: 322,197,867 bytes at 256 leaves).
  - **The rule.** In each of the three passes, a value of a node that two owners or more list,
    written as an expression or a typed literal, is grounded once and every owner shares the
    result, when the grounding looked up no name and was not refused for the evaluation budget;
    so is the parse of a declaration's expression, and the evaluation of an array expression when
    it is an array of exactly the element count the element budget charged for its owner
    (`oce_cxf`'s `DocumentGroundings`). The grounding runs under a scope that forwards to the
    owner's and records whether a name was looked up. This is exact: the evaluator consults a
    scope only to look a name up, to resolve an enumeration (the same catalog tables under every
    scope of the resolver) and to ask whether non-finite values are refused.
  - **The evaluation budget is charged as before.** The fuel the one grounding spent is recorded
    (`oce_expr::eval_fuel_remaining`, new), and every later owner that takes the result is charged
    that much (`oce_expr::spend_eval_fuel`, new), which is what grounding it again would spend:
    an evaluation is deterministic. When the fuel left does not cover it, grounding again would
    refuse partway, at a point only grounding again finds, so that owner grounds the value itself,
    as before. A broadcast's one value is still charged once per instance (issue #736). So no
    outcome changes: 40 leaves of `sum(fill(1.0, 1000000))` are refused from the same leaf with the
    same diagnostics whether they share one node or each has its own, and so are the most leaves
    that fit the budget and one more.
  - **What the caches hold.** Only what the document paid for: a kept result or error is built
    from its value's own text (a string from its literal, shared with the tables), and an array
    evaluation is kept only at the element count the budget charged. An evaluation of another
    length is dropped once its owner has read it: before this was pinned, array nodes declared at
    one element whose value builds a million held each evaluation to the end of the pass (8 such
    nodes peaked at 192.3 MB); they now peak at 24.4 MB, as with a node for each leaf.
  - **What changes.** The 256-leaf document requests 10,483,283 bytes, and the issue's shape
    costs 26.5 KB a further leaf, what reading the leaf's own nodes costs, with the value
    grounded once; each listing is still charged to the string budget, so the same listings are
    refused. No outcome, content id, blob, warning, export or diagnostic changes: 540 loads of the
    tracked and `open-control-library` corpus are byte-identical before and after.
  - **What does not.** A value that reads a name (`k + 1`) is grounded under each owner's scope,
    since each may give it a different value; such a value with long text still costs its text
    once an owner, and so does every owner whose fuel left is below a shared value's cost. Issue
    #798 charges lexing to the evaluation budget.
  - **Evidence.** `oce-cxf` `document_groundings_tests.rs` counts groundings and parses: one for
    the shared value at 16, 32 and 64 leaves and at 8, 16 and 32 composites (before: one an
    owner and pass), each leaf's table equal entry by entry to the table of a node of its own, the
    two-owner edge, the exact set of shared nodes, and a shared array expression evaluated once.
    `document_groundings_parity_tests.rs` holds each leaf to its own value where the value reads
    the leaf's `k` (`fill(k, 2)`, `k + 1` listed twice, a broadcast `[k * 2]`), the evaluation
    budget shared against separate at the review's 40 leaves and at the edge, a shared broadcast,
    failing values, and what the caches retain. `oce-api` `cxf_shared_parameter_identity.rs`
    loads leaves of `Reals` and `Integers` `Constant` sharing `k`, and composites with and
    without a conditional child sharing a Real or Integer declaration, over fourteen values (an
    Integer on a Real, past 2^53, `1/0`, a string, a Boolean, typed literals, an enumeration, an
    undefined name, an array on a scalar, `1e308*10`, a parse error), and requires the outcome,
    content id, blob bytes, warnings and diagnostics of the separate form. `cxf_shared_parameter_cost.rs`
    holds the issue's 60 KB value at 256, 512 and 1,024 leaves to a fixed number of copies over
    the same documents with a one-letter value (measured 2.31, 2.52 and 2.91 MB more; 1.26 MB a
    leaf before), the leaves sharing one allocation, and the one-element arrays' peak flat at 1,
    4 and 8 nodes.

- **A boundary output's attributes are read once for all the pass-through pairs wired to it**
  (GitHub #797, issue #750). A root boundary output wired from many boundary inputs gets one
  pass-through block a pair, and each block's output connector read the output's §7.4.1
  attributes again, copying a long `quantity`, `unit` or `displayUnit` once a pair: 1,024 inputs
  onto a 64 KiB `quantity`, a 232 KB document, peaked at 74 MB before the output was refused as
  multiply driven (256 pairs: 18,624,899 bytes on the base). The output is now read once for each
  type a pair reads it as; every pair shares the reading (its terms are one `Arc<str>` each), and
  the reading's findings, recorded once, are raised again for each pair in the order a read of
  its own raised them, so the diagnostic list is the one a read per pair made. A reading made once
  the import's list has ended builds no finding and keeps only their count
  (`oce_diag::DiagnosticList::has_ended`, new), so the readings hold at most what the list holds
  and one reading's findings more. 256 pairs peak at 1,909,151 bytes, and a further
  pair costs 6,373 bytes whether the term is 64 KiB or one letter; 192 outputs with 16 KiB `@id`s
  and six malformed attributes each add 6,584,230 requested bytes for their findings, where
  holding every reading's findings added 39,321,550. Pinned by `oce-api`
  `cxf_pass_through_attribute_cost.rs` (256 to 1,024 pairs; the long term against a one-letter
  one; 40 pairs raising both findings of the output 40 times each; the 192 outputs) and `oce-cxf`
  `pass_through_tests.rs`: an output read as Integer and as Real gives each pair the attribute
  set of its own type, and fourteen pairs of three types onto two outputs list, count and order
  their 43 findings as a read per pair does, at ids of 8 bytes to 3 MB (43, 27, 11, 5 and 2
  listed).

- **A node's second spellings of a property are looked up in its keys sorted once** (GitHub
  #797, issue #751). Each alias of a node (a key `s<i>:min` through a `@context` term bound to
  the S231 namespace) asked whether the node was also written with its compact key by scanning
  every key the node authored, so `A` aliases on a node of `K` keys cost `A × K` comparisons, each
  alias costing the document about 55 bytes: 100,010,000 comparisons for 10,000 aliases. The keys
  are now sorted once per node, on the first lookup, and searched (`AuthoredKeySet`): 274,901
  comparisons for the same node, growing as `K log K` (59,048 / 127,418 / 274,901 at 2,500, 5,000
  and 10,000 aliases), and a node with no alias sorts nothing. Refusals are unchanged. Pinned by a
  count of comparisons in `oce-cxf` `property_keys_cost_tests.rs`, allocations being blind to it.

- **An export's diagnostic list is held to 8 MiB of text, its deferral warnings included**
  (GitHub #797, issue #753). **Breaking, in place** for a hand-built graph whose export findings
  or warnings pass 8 MiB of message and subject text: its list now ends with the closing
  `resource-limit-exceeded` error, and an export whose only overflow was warnings is refused
  where it returned `Ok` with every warning. No loaded model comes near it. The exporter raised
  one `export-unsupported` finding per parameter, connector or connection of a block it cannot
  emit, each copying the block's instance IRI, and one `export-deferred` warning per deferred
  block, which copies it twice, into a plain vector: 1,024 non-finite parameters on a block with a
  64 KiB IRI were a 64 MiB list (peak 67,848,091 bytes). Every export finding and warning is now
  raised into an `oce_diag::DiagnosticList`, the list the reader and the validator hold theirs
  to: the first that does not fit ends it, and the rest are counted, never built. The same graph
  peaks at 8,901,407 bytes, and 4,096 findings at 9,196,319. `CxfError::Validation`'s rustdoc no
  longer exempts an export. Pinned by `oce-api` `cxf_export_diagnostic_list_cost.rs` (256 to
  4,096 findings; 128 findings of exactly 65,536 bytes listed whole and a 129th counted; 256
  deferred blocks sharing one 64 KiB IRI refused after 63 warnings). Documented in
  [host responsibilities](docs/host-responsibilities.md#a-refusal-list-is-a-bounded-answer).

- **A load's signature probes are charged to the constructed budget, so a refused document
  costs work bounded by the budget, not by its block count** (GitHub #788, issue #722).
  **Breaking, in place** for documents already refused: which refusal they get, and at which
  stage. No document that loaded before is refused now, and none changes its content id or blob
  (the corpus below).
  - **What was wrong.** The CXF load constructs every block up to three times: the resolver
    constructs each leaf to read its resolved signature and drops it (Step 8, port binding), the
    validator does the same in its interface rule, and instantiation keeps what it builds. Only
    instantiation was charged to the model-wide budget (GitHub #721, issue #700). Each probe was
    dropped before the next, so the peak stayed one block, but the work did not: a
    `CDL.Reals.Sources.TimeTable` sized by one `table_524288_2` cell (about 500 bytes of CXF)
    zero-fills 8 MiB in each probe pass, and the document is refused only once both have run
    (the load gate refuses the unfilled table). Measured on the base (84db2d76, debug, macOS
    arm64): 16 such blocks requested 268,891,973 bytes, 64 requested 1,075,557,237, and 5,000
    (2.6 MB of CXF) requested 84,021,160,586 bytes in 19 s.
  - **The charge.** Each pass now charges its probes to an `oce_blocks::ConstructedBudget` of its
    own, as it constructs them: exactly the budget is accepted, and the first block that takes a
    pass past it is one `resource-limit-exceeded` error on that block, with the message the
    facade records at instantiation, and no later block of that pass is constructed. The passes
    construct the same blocks from the same parameters (the resolver's table is final once Step
    7 grounds it; unification changes attributes, not parameters), so their totals are equal or
    the resolver's is smaller, and a model that instantiates within the budget passes both
    probes. No valid document comes near the budget (under half of it,
    `cxf_constructed_budget.rs`).
  - **Where it is reported.** A CXF document whose probes cross the budget is refused by the
    resolver: `OcError::Cxf`, at the receipt's `Import` stage, subject the crossing block. It was
    refused by the validator before (`parameter-out-of-range` for the unfilled tables of the
    issue's shape) or at instantiation (`OcError::Build(BuildError::ConstructedTooLarge)`). A
    graph built directly meets the validator's probe first (`OcError::Validate`); instantiation's
    refusal is unchanged for paths that construct without probing (`Engine::resume`).
  - **Measured** (head, debug, macOS arm64): 16, 32 and 64 blocks of the shape above request
    33,967,593, 34,375,433 and 35,190,953 bytes (four probes and the document), and 5,000 blocks
    154,087,177 bytes in 0.37 s, all refused at the fourth table; the peak is unchanged.
  - **Evidence.** `oce-cxf` `resolve_probe_budget.rs` and `oce-validate`
    `tests/probe_budget.rs`: the edge on both sides in either order, the request saturated, no
    block after the crossing bound or compared, unregistered classes not charged, runs
    identical. `oce-api` `cxf_constructed_budget.rs`: the refusal and its `Import` stage, the edge
    through both passes, and `bytes_total` flat from 16 to 64 blocks; `validate_sparse_table_cost.rs`
    now holds the validator's one-finding-per-table claims on tables that stay inside the budget
    (the issue's own 4- and 50-block documents are refused by the resolver).
  - **Documented** in the [ingest resource bounds](docs/host-responsibilities.md#ingest-resource-bounds),
    which now also state what `Engine::resume` and `Engine::compile_blob` hold while they run (a
    second set of blocks and its state beside the engine's own, up to twice each budget), and the
    [trust model](docs/compiled-schedule-blob.md#trust-model). The authoring validator's per-block
    `class_ports` constructions are the same shape above the facade (GitHub issue #785).

- **A leaf's own conditional guard reads each member in the type its class gives it** (GitHub
  #788, issue #759). **Breaking, in place.** Since GitHub #754 every binding is held in its
  parameter's type before anything reads it, but the guard scope the specialization pass builds
  from a leaf's own declarations still read a leaf member as written. So `2` and `2.0` on a Real
  member could decide a guard two ways: a `CDL.Reals.PID` whose output is conditional on
  `reverseActing = "yMax + 1 > yMax"` loaded with `yMax` written `9007199254740992` (the Integer
  sum is greater) and was refused with it written `9007199254740992.0` (the Real sum rounds
  back, the output is pruned); and `k = "yMax * 4611686018427387904"` overflowed as an Integer,
  so the guard over `k` named an unknown parameter in the Integer spelling and loaded in the Real
  one. Every outcome was a load or a typed refusal: no block ran on a value the document did not
  write.
  - **The rule.** The specialization pass passes a leaf chain's bridged class path into
    `evaluate_declarations`, and each grounded member is held by the rule resolver Step 7 holds
    the parameter table by (`real_parameters::in_catalog_type`, now shared by both): an Integer
    on a member its class types Real is that Real; an Integer past 2^53 stays as grounded (Step 7
    refuses it on the binding); an Integer member keeps its Integer, and `2.0` on it is refused
    as before; Boolean, enumeration and string members, an unregistered class and an undeclared
    name are untouched. Composite chains keep their declared types (issue #735).
  - **What moves.** Both reproductions now decide alike in every spelling (bare, typed
    `xsd:integer` and `xsd:double`, an Integer expression): the first is refused in all of them,
    the second loads in all of them as one content id and blob. The same flag written on a
    composite over declared parameters decides the same way, over `==`, `<>`, `<`, `<=`, `/`,
    `div`, `*`, `+`, `-`, the 2^53 boundaries, signed zeros, `1e308`, `5e-324` and non-finite
    values. No tracked, vendored or library document has a leaf guard that reads a member written
    as an Integer: 540 loads, none moved.
  - **Not changed.** A leaf guard reads the leaf's own declarations only: a member left to its
    default is unknown to it, as on a composite, and a member bound to an enclosing parameter does
    not ground there, so a guard reading it is refused where the composite form is decided
    (GitHub issue #784, pinned as it is).
  - **Evidence.** `oce-api` `leaf_guard_types.rs` (every case above, leaf against composite, with
    what the base did), `oce-cxf` `declaration_scope_leaf_types_tests.rs` (the guard scope member
    by member), and `oce-cli` `parameter_scope_agreement.rs` (the engine, `oce id` and `oce import`
    each give one verdict for every spelling; the authoring layer has no conditional components
    and refuses all alike). Documented in [the composite subset](docs/cxf-composite-subset.md).

- **A value read more than once is grounded once, string parameter values are held to 8 MiB a
  document, the sibling names of a leaf are built once, and nine more refusal routes are raised**
  (GitHub #752, issues #736, #731 and #711).
  - **A broadcast value is grounded once** (issue #736). The one value of a broadcast array
    (`q[n]` with the value `[v]`) was grounded again for each element, each a value of its own,
    so a string was copied `n` times: `q[1024]` with a 60 KB string, a 67 KB document, loaded
    at a peak of 126,551,003 bytes after requesting 704,483,762, and `q[4096]` at 506,136,539.
    It is now grounded once, at the first element not refused for a collision, and every element
    shares the result: one allocation for a string, one error for a failure, raised once an
    element as before. So is every value of a parameter node an instance lists more than once.
  - **String parameter values are held to 8 MiB a document** (`MAX_DOCUMENT_STRING_PARAMETER_BYTES`,
    issue #736; owner ruling of 2026-11-21, recorded on GitHub #752). A value shared by many table
    entries is still written out once per entry by each consumer of the table (the content id's
    canonical bytes, the loaded model's projection, a compiled blob), so sharing alone left the
    issue's `q[4096]` at a peak of 254 MB. The string values of every parameter table of a document
    are now counted once per entry, shared or not, and the first that does not fit is refused as
    `resource-limit-exceeded`, subject the parameter and naming its instance: ``string parameter
    value of 61440 byte(s) on `http://example.org#MinLoop.con` does not fit: the parameter tables of
    the document already hold 8355840 of the 8388608 bytes of string values a document may hold,
    each table entry counted``. An array mints none of its later elements. The issue's documents are
    refused at their 137th element at a peak of 672,380 bytes; a document whose strings fill the
    budget to the byte loads at 8,593,382. The catalog's string parameters are `Utilities.Assert`
    messages, and no tracked or library model holds more than 176 bytes of them.
  - **Sibling names are built once per leaf** (issue #731). Each array parameter rebuilt the set
    of the leaf's parameter names its minted names are checked against, so `P` arrays cost `P²`:
    2,000 empty arrays on one leaf, a 415 KB document, took 1.6 s and requested 293,333,683
    bytes. The set is built once, on the first name minted, and holds the array's own local name
    too, which no element name can equal. The same document requests 14,797,731 bytes, and a
    further array costs 7.3 KB (216 KB before); a count of names inserted pins it at `P + 1`.
  - **Nine more refusal routes raise their findings** (issue #711): an element of a broadcast
    whose one value fails, a parameter listed again whose value fails, a non-finite parameter
    listed again, a minted name a sibling has, a guard operand naming no parameter or outside
    the guard profile, a back-reference closing a `containsBlock` cycle, and the six attribute
    findings of a pass-through pair. Past the diagnostic list's budget each costs a count: on a
    256 KiB `@id` a further item requests 0 to 582 bytes where it requested 524,904 to 1,311,378
    (7,544 with the sibling node a collision needs, where 531,985), and 512 pass-through pairs
    onto a 12 KiB output add 17,480,217 bytes where they added 76,830,733. A parameter node
    listed again no longer copies its `@id` to find it was checked. The `@context` route of the
    issue was raised by GitHub #730, and the validator's list by GitHub #732.
  - **A broadcast or repeated value is charged its evaluation once** (the coordinator's call in
    the review of GitHub #752). The per-document evaluation budget (`MAX_DOCUMENT_EVAL_FUEL`,
    2^26 work units) bounds the work evaluation does, and that work is now done once: so a
    document refused before for the cost of evaluating the same value again now loads.
    `minimal_loop.jsonld` with `q[40]` broadcasting `sum(1:1048576)` was refused with nine
    `grounding-failed` (expression too expensive) and now loads, each element
    `Integer(549756338176)`. The same values written out forty times are forty evaluations,
    charged each, and that document is still refused.
  - **What else grounding once changes:** nothing for a document that loads either way. A later
    read could only differ if a name the value reads were bound in between in the region the
    reads share; for a broadcast that is another array of the same instance minting the same
    element name, and a node listed twice is always refused (`duplicate-parameter`, or its failed
    grounding). In those refused documents the reader's diagnostics may differ from grounding
    each read again. The 257 tracked documents that hold an `@graph` and the 139 CXF documents of
    `open-control-library` (as written and with the retired namespace rewritten), 535 loads, give
    byte-identical outcomes, diagnostics, `Engine::params()`, resolved models and content ids
    before and after. A seeded comparison of 2,000 random leaves against a reader that shares
    nothing pins the same.
  - **Breaking, in place:** a document whose parameter tables hold more than 8 MiB of string
    values loaded before, memory permitting, and is now refused, among them a 4 MiB string node
    listed by two instances. Tightening accepted CXF input is not a format change (as for GitHub
    #713 and #724), so no format, content id, blob or golden moves and the workspace version is
    not bumped.

- **The parameter scope sees the Real a Real parameter holds** (GitHub #754, issues #735,
  #734; owner ruling of 2026-11-21). **Breaking, in place**, inside 0.6.0 with no further bump.
  GitHub #720 held an Integer bound to a Real parameter as a Real in the block's own table only:
  the sibling scope a later member reads and the composite scope its children inherit kept the
  Integer the document wrote, and a sequence parameter's declared `S231:isOfDataType` was not
  read. So `2` and `2.0` were still two models wherever another binding read the value:
  `Integers.Sources.Pulse { period = 4, amplitude = period }` loaded with amplitude 4 while the
  `4.0` spelling ran on the default 1; a root `p` declared `S231:Real` bound to
  `Integers.Sources.Constant.k` loaded written `4` and was refused written `4.0`, where the
  authoring layer refused both; and `Sin { amplitude = 134217728, offset = amplitude*amplitude }`
  was refused (2^54) in the Integer spelling and loaded in the Real one.
  - **The rule.** Each binding is held in its parameter's type as it is grounded, before it
    enters the table or any scope: a block member by the catalog type (scalars and preserved
    array elements alike; `resolve::real_parameters::hold_in_catalog_type`), a composite or root
    parameter by its declared type (`hold_in_declared_type`). The three counterexamples now
    behave identically in both spellings: the first two are refused with
    `parameter-kind-mismatch` on the Integer parameter (the engine and `oce import` / `oce emit`
    agree), the third loads with `offset` the exact Real 2^54 (and 2^64 for 4294967296). An
    explicit `integer(period)` is the author's conversion and runs as written.
  - **Newly refused.** A sequence parameter whose value is of another kind than its declared
    `S231:Real`, `S231:Integer` or `S231:Boolean` (`2.0` on a declared Integer, a Boolean on a
    declared Real): `parameter-kind-mismatch` on the declaration. An Integer past 2^53 on a
    declared Real: `parameter-out-of-range` on the declaration. A parameter with no declared type,
    or one declared an enumeration, keeps the kind the document wrote. An Integer block parameter
    bound to a Real one, through a reference or an Integer expression over it, is refused by the
    kind rule above.
  - **What moves.** A document that reads an Integer out of a Real parameter now loads to the
    Real reading or is refused; none does among the tracked documents and the 139
    `open-control-library` rules, so no golden, pin, blob fixture or content id moved. The
    specialize pass holds a composite's or the root's declarations the same way, so a guard over
    a declared-Real sum (`p + 1 > p` at 2^53) prunes alike in both spellings; a leaf's own chain
    there still read its members as written (refusals only, never a wrong value) until GitHub
    #788 (issue #759). A value a document lists more than once and GitHub #752 grounds once is held per
    listing, in the type of each parameter that lists it. The claim is a test now:
    `oce-api`'s `integer_respelling_identity.rs` respells every integral Real `S231:value`
    literal of every tracked document as a bare Integer and as a typed `xsd:integer` and requires
    the same content id, blob and parameter table, or the same refusal (one fixture, whose
    constant carries two parameters its class does not declare, is told apart: GitHub issue
    #748). `parameter_scope_kinds.rs` holds the counterexamples and a property test over random
    kinds, values and arrival paths (a literal, a root parameter untyped or declared, a reference
    or an expression) to the exact value or a typed refusal; `oce-cli`'s
    `parameter_scope_agreement.rs` holds the engine and the authoring layer to one verdict.

- **Breaking in place: a Real parameter written as an Integer loads as a Real, and the workspace
  moves to 0.6.0** (GitHub #720, issue #683). A CXF document may write a Real parameter's number
  as an Integer: a bare JSON integer, a typed `xsd:integer`, an Integer expression, or a reference
  to an Integer sequence parameter (G36 `TrimAndRespond` binds `numIgnReq` to a Real `Constant.k`).
  Grounding is literal-natural, so the resolved model held `Value::Integer` there. Every block
  constructor widened it, so the run was the same for both spellings, and everything else told
  them apart: the parameter table declared the parameter Integer (a host's Real `set_param` was
  `ParamType`, and `oce verify` with `params: {"hys.uLow": -0.5}` failed at bind), the
  compiled-schedule blob carried an Integer, and the canonical content id differed, so
  `oce import` then `oce emit` moved the id of such a document. The owner ruled "normalise at
  load" (2026-11-21).
  - **The rule.** Once an instance's parameters are grounded and before anything else reads
    them, the resolver holds an Integer bound to a parameter the block catalog types Real as the
    Real of the same value: scalars and flattened array elements (`k_2`, `table_1_2`) alike,
    whatever the literal's spelling and whatever a sequence parameter it came through is
    declared as. The catalog type is `oce_blocks::parameter_value_type(class_path, name)`, new,
    which reads the same evidence as `class_parameters` by the name a model binds. An Integer on
    an Integer, enumeration or undeclared parameter is untouched. A Real is untouched bit for
    bit, so `-0.0` and `0.0` stay two documents; a typed `xsd:integer` of `-0` is the Integer
    zero and so `+0.0`. The sibling scope a later binding of the same block reads keeps the
    grounded value, so an expression still evaluates over what the document wrote.
  - **Newly refused.** An Integer above 2^53 in magnitude bound to a Real parameter, which the
    engine loaded until now and rounded when a block read it: `parameter-out-of-range`, an error
    on the parameter node that bound it (the array's node for an element), naming the block, the
    parameter, the value and the class. The authoring layer's stage 1 already refused it under
    that code. The bound is the magnitude: 2^53 and -2^53 load, 2^53 + 1 does not, and
    `i64::MIN`, though a power of two, does not either. A bare JSON number with no fraction that
    does not fit an `i64` is not an Integer to the JSON reader and is read as a Real, as before
    (issue #719 asks whether it should be).
  - **What moves for a document that loaded before.** One whose Real parameters are all written
    as Reals: nothing. One that writes an Integer on a Real parameter: its parameter table (the
    value and `ParamAttrs::value_type` are Real, so a Real edit is accepted and an Integer edit
    is `ParamType`), its exported CXF (the value is written with a fractional part), its blob
    (that parameter's record) and its canonical content id, which becomes the id the same
    document written with a Real always had. Its outputs, state trajectory and run digests do
    not move. In this repository that is 4 of the 47 pinned corpus documents
    (`cooling_only_controller`, `multizone_vav_supply_fan`, `multizone_vav_supply_temperature`,
    `trim_and_respond_have_hol_false`), `minimal_loop.jsonld` with its compact twin,
    `pass_through_miniature.jsonld`, and 6 of the 7 vendored modelica-json translations that
    load; every document that loaded still loads.
  - **The version.** The `oce:canon1:` tag and every format revision stay at 1 (standing rule
    9), so this is the first change of a format's meaning after the `v0.5.0` tag and the
    workspace version moves to **0.6.0** with it (standing rule 10), with no release. A blob
    and a state snapshot written by 0.5.0 are refused with `EngineVersionMismatch`:
    `crates/oce-api/tests/engine_0_5_0_artefacts.rs` holds the `trim_and_respond_have_hol_false`
    blob from tag `v0.5.0` (it differs from 0.6.0's in exactly that one parameter record and
    the content id, and would decode if only its version bytes and CRC were rewritten) and a
    snapshot captured on that tag (equal to 0.6.0's capture restamped by hand), both unblessed.
    Nothing reads either: no importer, mapping table or dual-read path.
  - **Re-blessed.** For the meaning: the content-id pin (4 ids), the 4 blobs and blob summaries
    of those documents, 5 `modelgraph` goldens, `fixture_corpus_import.txt` (13 documents), the
    `minimal_loop` and `pass_through_miniature` export goldens, the `minimal_loop` resolved-model
    golden, the inline ids of `minimal_loop` and of 6 vendored translations, and
    `import_corpus.tsv`, where `pass_through_miniature` moves from `same-id-real-literals` to
    `same-id` and that class is retired. For the version alone: the other 42 blobs and
    summaries, the two compatibility descriptors, the pin's version line, the other 7 export
    goldens, the three inline state pins, the 6 `oce-author` emit goldens, the 5 `oce-verify`
    receipts and 14 `oce` transcripts. For both: the two 47-record export expectations and the
    three inline export digests (each is a digest of exported bytes, which carry the version
    label and, for a document above, the respelled value). The 46 fixture goldens and 422 provenance goldens under
    `tools/golden-gen/goldens`, the Tier-2 traces and `blob_frame_digests.tsv` are byte-identical.
  - **Checked, as the ruling asked.** By reading, an Integer edit skipped `set_param`'s inclusive
    bound check, which reads the value with `as_real`. It did, and it made no difference: the
    class rules that run next widen an Integer and refused the edit as `ParamRange` (confirmed
    on the `v0.5.0` tree). With the table declaring Real, an Integer edit of a Real parameter no
    longer reaches a bound at all (`crates/oce-api/tests/real_parameter_literals.rs`).

- **A `@context` term spelled as an IRI must bind its own expansion** (GitHub #613, issue #591).
  A whole-token term match wins over every other reading of a token, and the expansion pass took
  any term name, so a document could redirect a standard spelling wherever it appeared. With
  `{"S231": <the S231 namespace>, "S231:ExtensionBlock": "http://example.org#Foo"}`, a root typed
  `S231:ExtensionBlock` loaded and ran its child; a term named by the full IRI redirected a root
  typed by that IRI. The same held for an identity (`@id` and structural references), a data type
  (`isOfDataType`) and a full-IRI property key, each of which loaded without a word. A term name
  with a `:` anywhere but first or last, or a `/` anywhere, must now bind what its own spelling
  expands to, or the context is refused as `malformed-document`, subject the term: JSON-LD 1.1
  calls this an invalid IRI mapping (Create Term Definition, step 14.2.4). It must still do so
  once every map of a list context is merged, or it is refused as `non-subset-construct`.
  JSON-LD keeps a term's mapping when a later map rebinds its prefix, so
  `[{"S231": <hostile>, "S231:ExtensionBlock": <hostile>ExtensionBlock}, {"S231": <the S231
  namespace>}]` passed both the new rule and the namespace check and still read that root as a
  hostile class. A name with `@` is still a keyword, refused or skipped as before, never a term.
  The authoring importer (`oce_author::import_cxf`) already refused every `@context` term but
  `S231` and `base`. **Breaking, in place:** such a context loaded before. No tracked document
  defines one: a probe over the 257 tracked documents with a `@context` (the vendored translations
  and `CXF-Core.jsonld` included) and the library's 144 found no term name of this shape, and
  `fixture_corpus_import.txt` is byte-identical.
- **A reference object that carries a key beside its `@id` is refused** (GitHub #614, issue #588).
  The engine reads each value of a structural edge (`hasInput`, `hasOutput`, `hasParameter`,
  `hasConstant`, `containsBlock`, `hasInstance`, `isConnectedTo`) and of `isOfDataType` as its
  `@id` alone. Any other key was kept for round-trip and dropped without a word:
  `"S231:hasParameter": {"@id": k, "S231:value": 99}` loaded with `k` at its own 1.0, and a
  `containsBlock` entry carrying `"@type": "S231:ExtensionBlock"` and `S231:hasFmuPath` loaded its
  leaf as an ordinary block. The resolver now refuses such a reference as `non-subset-construct`,
  subject the node that holds it, at the `@id` index and before anything reads the graph. The
  message names up to four of the keys and counts the rest. In JSON-LD such an object is an
  embedded node object; flattened CXF states those keys on the node's own `@graph` entry. A
  `@context` in a reference is still refused first, by the expansion pass, as a scoped context.
  `parse_document` and `write_document` still round-trip the keys. The authoring importer
  (`oce_author::import_cxf`) already refused such a reference as `wrong-shape`, naming the
  property, and refuses `hasConstant` and `hasInstance` outright (`constant-member`,
  `instance-member`); new tests pin both. **Breaking, in place:** such a document loaded before.
  No tracked or library document carries one: a probe over the 25,873 references in 257 tracked
  documents and the 10,598 in the library's 140 found none, and `fixture_corpus_import.txt` is
  byte-identical.
- **A typing token that names an S231 term only once its whitespace is trimmed is refused**
  (GitHub #619, issue #587). No whitespace-bearing token expands, so a `@type` such as
  `"S231:ExtensionBlock "` was kept as written and read as no S231 type. A composite never reads
  its `@type`, so a root or nested composite typed that way loaded and ran its children; a
  connector typed `"S231:RealOutput "` loaded on its `isOfDataType`, and a parameter typed
  `"S231:Parameter "` loaded. A `@type` value or `isOfDataType` reference that names a term once
  its surrounding whitespace (`str::trim`) is removed is now refused as `malformed-document` in the
  expansion pass, subject the node, on every node: as a whitespace near-miss property key already
  is. The term is read as the resolver reads an S231 type: a literal `S231:` prefix, else the
  token's expansion, which may come through another prefix or a declared term. It is read in the
  S231 namespace or one of the foreign namespaces: the retired one and both `https:` spellings.
  The message names the term and the namespace and says to write it as `S231:<term>`. Inner
  whitespace (`"S231: Block"`) and tokens that name no such term once trimmed are untouched. Two
  inputs that were already refused now carry this code: an `isOfDataType` near miss, which was
  `unresolved-reference`, and a retired-namespace type with only trailing whitespace, which was
  `vocabulary-namespace-mismatch`. A leaf typed that way, which no class matched
  (`class-not-found`), is refused by this rule too. **Breaking, in place:** such a document loaded
  before. No tracked or library document carries whitespace around any typing token: a probe over
  the 10,979 `@type` values and 6,988 `isOfDataType` references in 257 tracked documents, and the
  4,657 and 3,372 in the library's 140, found none, and `fixture_corpus_import.txt` is
  byte-identical.
- **A malformed `unit`, `quantity` or `displayUnit` term is refused on every role, in both readers**
  (GitHub #623, issue #602; owner ruling of 2026-11-12). A term on a connector, a boundary or a
  parameter is a string, a typed literal holding exactly `@value` and `@type`, or an IRI node
  holding exactly `@id`, and is not empty or whitespace-only (`str::trim`).
  - **Before**, a connector or boundary took a blank term (`""`, `" "`, `{"@id": ""}`) as a
    declared unit. The §7.10 gate compares exactly, so a blank unit against a `K` peer was refused
    as `unit-quantity-mismatch`, where an absent one would have taken the `K`; alone, it propagated
    to every peer declaring none and reached the host's point list as a unit.
  - An object carrying both `@id` and `@value` was read as the `@value` when `@type` was present
    and as the `@id` when not.
  - Any other key on a term object (`@language`, `@index`, `qudt:symbol`) was dropped. The
    importer note said it was kept for lossless round-trip, but only `parse_document` and
    `write_document` keep it: export writes every term as a bare string.
  - A parameter already refused a blank term (#594) but took the rest.
  - **Now** the engine refuses each as `malformed-document`, subject the node, one refusal per
    term, where the node is read (a pruned block's or an orphan node's term is not checked, as a
    parameter's was not). An Integer connector's term is refused whatever its shape, as a Boolean
    connector's is (owner ruling of 2026-11-12: CDL §7.4.1.2 gives an Integer only `min` and
    `max`); before, a well-shaped one was dropped without a word. The authoring importer refuses a blank boundary term as
    `wrong-shape` naming the key, at import rather than only at `validate`; it already refused every
    other shape on both its roles.
  - Two message fixes ride along. The refusals that quote a key or a token (#614's reference keys,
    #619's near-miss types, and these) quote at most 64 bytes of it, cut on a character boundary
    and marked `…`; a canonical `@id` is never cut. #619's check still refuses a token whose
    trimmed form holds whitespace too (`" S231: ExtensionBlock"`), but no longer suggests a
    spelling for it, since every one it suggested was still broken (GitHub #623, issue #620).
  - **Breaking, in place:** such a document loaded before. No tracked or library document carries
    one. Of the 742 terms in 257 tracked documents (457 `unit`, 240 `quantity` and 41
    `displayUnit` strings, one typed literal, two IRI nodes and one integer in a refusal fixture),
    none is blank, carries both `@id` and `@value` or another key, and none of their 794
    Integer-typed nodes carries a term in any spelling. The library's 140 carry no term at
    all, and each is refused before any term is read. `fixture_corpus_import.txt` is byte-identical.
- **A typing token that names no term of the S231 vocabulary, or carries an invisible character,
  is refused** (GitHub #641, issue #620; owner rulings of 2026-11-12). It is checked on every node,
  for a `@type` value and an `isOfDataType` reference alike, in the expansion pass, and refused
  subject the node:
  - **an invisible character, in any namespace**: a token carrying a Unicode format (`Cf`) or
    control (`Cc`) character inside its surrounding whitespace, such as a zero-width space, a
    byte-order mark, U+2060, U+180E, a soft hyphen or a C0 or C1 control, is `malformed-document`.
    The message names the first such code point (`U+200B, a format character (Cf)`) and quotes the
    token excerpted with each such character written `\u{…}`. This check runs first; surrounding
    whitespace alone, a tab or line break included, is still #619's near miss. `Cc` is
    `char::is_control`; `Cf` is the 170 code points Unicode 17.0.0 assigns to it, held in a table
    with a test pinning its size and edges.
  - **an S231 term outside the vocabulary**: a token in the S231 namespace (the expanded IRI, or a
    literal `S231:` prefix in a document that binds no `S231`) whose term the vocabulary does not
    hold is `malformed-document`, the token and term excerpted. For an S231 `@type` naming a
    `Buildings.Controls.OBC.CDL.` block class the registry does not implement it is instead
    `class-not-found` (`no registered block class for …`), as the same class is in any other
    spelling.
  - **an `https:` spelling**: every S231 typing token in the `https:` spelling of either namespace
    is `vocabulary-namespace-mismatch`, whatever its term; before, only `ExtensionBlock` was.
  - **Before**, the resolver read a node's `@type` only where it looked up a leaf's class or a
    connector's data type, so a misspelt S231 type on a composite (`S231:ExtensonBlock`,
    `S231: ExtensionBlock`), a parameter, a connector declaring `isOfDataType` or any other node
    loaded without a word. A token carrying an invisible character before or inside the `S231:`
    prefix (`" \u{200B}S231:Block"`, `"S\u{200B}231:Block"`) never expanded, so it escaped every
    check: a nested composite typed that way as `ExtensionBlock` lowered its children as a
    composite. An S231 `isOfDataType` naming a CDL enumeration was matched by its last dotted
    segment, so `S231:ZeroTime` or a typo in the package loaded.
  - **The vocabulary** is one table in `crates/oce-cxf/src/vocabulary_terms.rs`, each of its 39
    terms with its provenance:
    - the 23 classes the vendored `CXF-Core.jsonld` declares;
    - the 8 terms it uses without declaring them (`BooleanInput`, `BooleanOutput`, `Datatype`,
      `EnumerationType`, `Real`, `Integer`, `Boolean`, `String`);
    - the 2 the engine writes that CXF-Core lacks (`StringInput`, `StringOutput`);
    - 6 spelling tolerances, the other `DataType`/`Datatype` ending of CXF-Core's data-type classes,
      which it spells both ways.

    The table is joined with the registry's 133 CDL block classes, written
    `Buildings.Controls.OBC.CDL.…` (its three internal `urn:oce:lowering#PassThrough.*` identities
    are never S231 terms), and the 18 CDL and G36 enumeration and constant-package types by their
    full path, into one set built once, with one lookup per token. Tests pin the table against the
    vendored CXF-Core (declared, used and tolerated terms, exactly), and tie CXF-Core's 132
    elementary blocks to the registry both ways. A term a newer CXF-Core adds is refused until the
    table holds it, and the tests say so.
  - **Messages quote at most 64 bytes** of a token or key on every remaining path: the #614
    property-key near miss and the retired-namespace refusal no longer echo a megabyte.
  - **One fixture token fixed (owner ruling: option A).**
    `g36/multizone_vav_relief_fan_group.jsonld` typed `conP.controllerType` as
    `S231:http://example.org#Buildings.Controls.OBC.CDL.Types.SimpleController`, a compact prefix
    glued to a full IRI that loaded only through the last-segment match. It is now
    `http://example.org#Buildings.Controls.OBC.CDL.Types.SimpleController`, the spelling of the
    corpus's other 27 uses and of the authoring emitter. CXF-Core's compact spelling was not used:
    the authoring importer reads a named type only as an IRI with a `#` fragment, so 19
    `oce-author` tests that import this fixture would fail (#639). Nothing pinned moves:
    golden-gen regenerates nothing, and the fixture's census line and its model-graph, content-id,
    blob and trace goldens are unchanged.
  - **Census:** two rejected fixtures move, as intended. `member_unrecognized_type` (`@type
    S231:Frobnicator`) was `connector lacks a recognized data type`, and
    `member_isofdatatype_unresolved` (`isOfDataType S231:Bogus`) was `unresolved-reference`,
    subject the IRI. Both are now the vocabulary refusal, subject the member node.
  - **Breaking, in place:** such a document loaded before. Apart from the fixed fixture, no
    tracked or library document names an S231 term outside the vocabulary, carries a format or
    control character in a typing token, or uses an `https:` spelling (measured over every `@type`
    and `isOfDataType` in 257 tracked and 140 library documents).
  - **Follow-ups:** composites typed in another namespace, including near-miss spellings of the
    S231 namespace IRI itself (#636); CDL enumeration IRIs in another namespace matched by last
    segment (#637, closed by GitHub #779: an enumeration is named by its canonical path only); role-aware checking (#638); the authoring importer's reading of the compact
    spelling (#639).
- **A `unit`, `quantity` or `displayUnit` term carrying an invisible character is refused, in both
  readers** (GitHub #646, issue #629; owner ruling of 2026-11-12). A term on a connector, a
  boundary or a parameter, at every place a parameter is read, that carries a Unicode format
  (`Cf`) or control (`Cc`) character anywhere in its string, a typed literal's `@value` or an IRI
  node's `@id` (a zero-width space, a byte-order mark, U+2060, U+180E, a soft hyphen, a
  bidirectional control, a C0 or C1 control) is refused as `malformed-document`, subject the node,
  once: the rule GitHub #641 applies to a typing token.
  - **Before**, none of these characters is blank to `str::trim`, so `"K\u{200B}"` loaded and
    reached the §7.10 gate and the host's point list as a unit that looks like `K` and equals no
    other.
  - The message names the first such code point (`U+200B, a format character (Cf)`) and quotes
    the term excerpted, with each such character written `\u{…}`, never as it is.
  - **Precedence:** the shape refusals come first, then the blank one, so a term of whitespace
    alone is blank even where that whitespace is a control character too (a tab, a line feed,
    U+0085). The same characters around or inside a visible term are this refusal: `"K\t"` loaded
    before as a unit that is not `K`, and a term, unlike a typing token, has no
    surrounding-whitespace rule that trims them. An Integer or Boolean connector's term is still
    refused once, for being there. A typed literal's `@type` is not judged, and characters outside
    `Cf` and `Cc` (a no-break space, a line separator, a variation selector) are not this rule's.
  - **One decision in both readers.** The authoring importer refuses the same characters as
    `wrong-shape` naming the key, on a boundary's term and on a sequence or block parameter's. It
    decides the class with the engine's own table, which the facade now re-exports as
    `oce_api::is_format_or_control`, since a leverage crate depends on `oce-api` only. A test holds
    the two readers to the same verdict on each character.
  - **The `Cf` table's content is pinned.** GitHub #641's tests held only its size and edges, so a
    range shifted by one passed them. A unit test now checks every Unicode scalar value against a
    verbatim excerpt of Unicode 17.0.0's `DerivedGeneralCategory.txt` (its header and its `Cc` and
    `Cf` sections), checked in under `crates/oce-cxf/tests/fixtures/unicode/` with how it was cut,
    both digests and, as `LICENSE`, the full text of the Unicode License v3 it is distributed
    under. No dependency is added.
  - **Breaking, in place:** such a document loaded before. None is tracked or in the library: no
    `Cf` or `Cc` character is in any of the 1,864 strings inside a `unit`, `quantity` or
    `displayUnit` value, in any key spelling, in the 833 tracked JSON documents (the 257 CXF
    documents, `CXF-Core.jsonld` and the vendored translations among them). The library's 140 CXF
    documents carry no term. `fixture_corpus_import.txt` is byte-identical. The workspace version
    is not bumped (owner ruling: tightening accepted CXF input is not a format change).
- **The unit spellings modelica-json and CXF-Core write are read, through a closed table, in both
  readers** (GitHub #674, issue #631; closes #622; design note
  [`docs/design/unit-spellings.md`](docs/design/unit-spellings.md), owner rulings of 2026-11-12).
  The OBC §7.10 unit gate read a connector's unit only under `S231:unit` and its display unit only
  under `S231:displayUnit`. modelica-json writes `qudt:hasUnit` and `S231:hasDisplayUnit`, 484 and
  75 times in the 44 vendored translations and CXF-Core, so the gate, the host's point list, the
  content id and the export all went without those units.
  - **Spellings.** `qudt:hasUnit` and `S231:hasUnit` are read as `unit`, and `S231:hasDisplayUnit`
    as `displayUnit`, each matched after `@context` expansion like every modeled key. The QUDT
    key is read in both schema namespaces, `http://qudt.org/schema/qudt#` (the translations) and
    `http://qudt.org/schema/qudt/` (QUDT and CXF-Core); a `qudt` prefix bound elsewhere, or not
    bound, does not name it. `qudt:hasQuantityKind` is not read and stays a pass-through key:
    modelica-json writes `PressureDifference` as the kind `Pressure`.
  - **The table.** A term's shape decides how it is read. A string or a typed literal is the unit
    string, as before. A `unit` or `displayUnit` written as an IRI node, under any key and the
    engine's own `S231:unit` included, is expanded against the document `@context` and read
    through a closed `const` table in `oce-cxf` (`QUDT_UNITS`, `unit_of_iri`): modelica-json's
    `getQudtUnit` inverted at the vendored pin, in `http://qudt.org/vocab/unit#` and
    `http://qudt.org/vocab/unit/`, plus the S231 fallback, read as the string after the namespace
    (`http://data.ashrae.org/S231#s/K` is `s/K`). It has 25 entries: `M3-PER-MIN` and
    `IN_H2O_60DEG_F`, which modelica-json writes for `cfm` and `inH2O` and which QUDT defines as
    other units, are left out. The host sees Modelica strings (`K`, `Pa`, `1`, `m3/s`). Nothing is
    dereferenced and nothing registers an entry at run time.
  - **Refusals, each pinned as the complete diagnostic list.** An IRI the table does not map is
    `non-subset-construct`, subject the node, the IRI quoted in at most 64 bytes. Two spellings of
    one property on one node are `malformed-document`, even when they agree. A key that names a
    spelling only after trimming whitespace is `malformed-document` (`"S231:hasUnit "`, and
    `"qudt:hasUnit "` where `qudt` is bound to a QUDT schema namespace; under an unbound `qudt`
    the trimmed key names nothing and the key passes through unread, issue #675). A scoped
    `@context` on the term object stays refused.
  - **One recorded rule is reversed.** An IRI node's `@id` was the term itself, never expanded, so
    `{"@id": "unit:K"}` was the unit `unit:K` and did not unify with `"K"`. For a unit and a
    display unit it is now read through the table. A `quantity` IRI node is still its `@id`.
  - **Export is unchanged.** It writes bare strings under `S231:unit` and `S231:displayUnit`, so a
    document written with `"qudt:hasUnit": {"@id": "unit:K"}` exports `"S231:unit": "K"` where it
    exported no unit before, and a round trip normalises the spelling.
  - **Both readers.** `oce-api` re-exports the table and its lookup (`QUDT_UNITS`,
    `QUDT_UNIT_NAMESPACES`, `QUDT_SCHEMA_NAMESPACES`, `unit_of_iri`). `oce-author`'s importer reads
    the same spellings through it: on a boundary into `SemanticPoint.unit` and `display_unit`, an
    IRI node included where it was `wrong-shape`; on a block port as `port-attribute`; on a
    parameter shape-checked, dropped and reported. Its `@context` admits `qudt` and `unit` bound
    to those namespaces. Two spellings on one node are a new `ImportErrorKind`, `TwoSpellings`
    (`two-spellings`, the 31st code); an unmapped IRI is `wrong-shape`; `qudt:hasQuantityKind`
    stays `unknown-key`. The emitter is unchanged. `oce-vocab`'s generator reads units through the
    same table in place of its own copy, and `generated.json` is byte-identical.
  - **Measured** on the 257 tracked documents that hold an `@graph`, through `Engine::load_cxf`,
    before and after. No document newly fails, loads or warns; the 37 translations that do not
    load keep their diagnostics code for code. **19 point rows change in 6 documents**: 18 in five
    translations gain unit `1` (11) and `Pa` (7), three of them display unit `Pa`
    (`ReliefDamper` 6, `ReliefFan` 3, `SupplySignals` 5, Reheat `Overrides` 2, `ControlLoops` 2),
    and `modelica_json_style.jsonld`'s `gai.y` reads `K` where it read `unit:K`.
  - **Breaking, in place:** a document whose unit or display unit is an IRI node the table does
    not map is refused where it loaded. One tracked document was one, the synthetic fixture
    `connector_attrs.jsonld`, whose display unit was `{"@id": "degC"}`; it now writes
    `{"@id": "unit:DEG_C"}` and binds `unit`, and its graph and export bytes are unchanged.
  - **Seven content ids move**, because those documents now carry units they always declared:
    the translations `AHUs/MultiZone/VAV/SetPoints/ReliefDamper.jsonld`, `…/ReliefFan.jsonld` and
    `…/SupplySignals.jsonld`, `Generic/TimeSuppression.jsonld` (its units sit on root inputs,
    which reach the id and no point row), `TerminalUnits/Reheat/Subsequences/Overrides.jsonld` and
    `ThermalZones/ControlLoops.jsonld`, all under
    `third_party/modelica-buildings-cdl/cxf/Buildings/Controls/OBC/ASHRAE/G36/`, and
    `crates/oce-cxf/tests/fixtures/modelica_json_style.jsonld`. The same seven lines of
    `fixture_corpus_import.txt` move. No id in `content_id/pin.tsv` does.
  - **No format this project defines changes, and the workspace version is not bumped** (ruling
    7): not the content-id encoding, the blob, the snapshot layout or the exporter's layout for a
    given graph. The 46 fixture goldens and 422 provenance goldens are byte-identical.
  - **Not in this change:** a root input's declared unit still does not meet the ports it drives
    (issue #632).
- **A `hasUnit` key the QUDT schema reading does not reach is refused, where it was left
  unread** (GitHub #696, issue #675; owner ruling of 2026-11-20). `qudt:hasUnit` is read as
  `unit` by its expanded IRI in the two QUDT schema namespaces. One edit from that, the key fell
  into the pass-through map and the load reported nothing: the §7.10 unit gate, the point list,
  the content id and the export went without the unit. With `qudt` unbound, `"S231:unit": "K"`
  beside `"qudt:hasUnit": {"@id": "unit:DEG_C"}` loaded as `K`, with the content id of `K` alone.
  - **Refused, matched on the expanded IRI,** on every `@graph` node, whether the document
    writes a compact key, a full IRI or a `@context` term:
    - `qudt:hasUnit` where the document binds no `qudt` prefix: `malformed-document`;
    - `hasUnit` in a near miss of either schema namespace: `vocabulary-namespace-mismatch`. The
      near misses are the `https:` spelling, the scheme or the host in another letter case, a
      default or empty port (`:80` under `http`, `:443` under `https`), and a missing, repeated
      or wrong separator (`https://qudt.org/schema/qudt#hasUnit`, `HTTP://qudt.org/…`,
      `http://QUDT.org/…`, `http://qudt.org:80/…`, `http://qudt.org/schema/qudthasUnit`,
      `http://qudt.org/schema/qudt/#hasUnit`);
    - `hasUnit` in the QUDT unit vocabulary (`http://qudt.org/vocab/unit#`, `…/unit/`) or a near
      miss of it, which is `qudt` bound to the `unit:` IRI or the key `unit:hasUnit`:
      `vocabulary-namespace-mismatch`;
    - any of those only once the key's surrounding whitespace is trimmed (`"qudt:hasUnit "` with
      no `qudt` binding, which passed through before): `malformed-document`.
  - **Which classes the owner named.** The ruling names the unbound prefix, `https`, scheme and
    host case, the default port, a missing separator and the unit vocabulary's namespace. An
    empty port, `:443` under `https`, a repeated or reversed separator (`#/`, `##`, `//`) and a
    near miss of the unit vocabulary's namespace are this change's reading of "near-miss QUDT
    namespace", each an RFC 3986 equivalence or a combination of named classes, accepted at
    review on 2026-11-21.
  - **Still a pass-through key:** `hasUnit` under a prefix bound to a namespace that is no QUDT
    one and no near miss of one, which is that vocabulary's property: `http://example.org/qudt#`,
    another host (`http://www.qudt.org/…`), a path in another letter case, a versioned IRI
    (`http://qudt.org/2.1/schema/qudt#`), a path that only begins like a QUDT one
    (`…/schema/qudt-extra#`). Also a key that differs in its prefix, its local name or its
    letter case (`QUDT:hasUnit` unbound, `qudt:HasUnit`, issue #691), and `qudt:hasQuantityKind`
    under any binding. A node that carries a `@context` of its own is refused for that scoped
    context alone.
  - **Codes and messages.** No new code. The description of `vocabulary-namespace-mismatch` in
    `oce-diag` now names this case. Each message quotes the key and the namespace as written in
    at most 64 bytes, with format and control characters written as escapes, names the two
    namespaces the property is read in, and holds no other text of the document's: the node is
    the subject and is not repeated in the message. Each refusal is pinned as the complete
    diagnostic list.
  - **One recogniser.** `namespace_near_miss(iri, namespace)`, internal to `oce-cxf`
    (`crates/oce-cxf/src/namespace_near_miss.rs`), decides whether an IRI is a near miss of a
    namespace and where its local name begins. It knows no vocabulary and refuses nothing; the
    caller holds the local name to its own closed list. With no separator, what follows the
    namespace's path must be one name, so a path that only begins like the namespace's
    (`…/S231P#unit` against `…/S231#`) is no near miss. It is the piece the same rule for every
    modeled key (#691), a typing token (#636) and a term (#647) attaches to. No public surface
    is added.
  - **Cost.** Every key of every `@graph` node passes the check. A key that does not end in
    `hasUnit` is ruled out by that one comparison: no near-miss check (counted in `oce-cxf`'s
    tests on a node of 50,000 keys) and no allocation (a load of that node is held to its
    measured allocation count in `oce-api`'s).
  - **Both readers.** `oce-author`'s importer already refused every one of these documents as
    `unknown-key`, since its `@context` is closed and it reads compact keys only; its source is
    unchanged, and each probe is now put to both readers.
  - **Breaking, in place:** such a document is refused where it loaded without the unit. No
    tracked or library document is one. Measured before building and after: the 257 tracked
    documents that hold an `@graph` write 484 `hasUnit` keys, all `qudt:hasUnit` under a read
    binding (36 documents bind `qudt`, each to a read namespace; the other 221 bind none and
    write no `qudt:` key), and the 140 CXF documents of `open-control-library` (`development` at
    `fe7060a`) bind no `qudt`. Loaded through `oce id` built before and after, all of them, and
    each library document with its retired namespace rewritten, give the same outcome, content
    id, warnings and refusal codes.
  - **Nothing a format defines changes, and the workspace version is not bumped:** tightening
    accepted input is not a format change (unit-spellings ruling 7; the ruling on #647). No
    content id moves, and the 46 fixture goldens and 422 provenance goldens are byte-identical.
- **The CXF reader's diagnostic list holds at most 8 MiB of text** (GitHub #713, issue #695;
  owner rulings of 2026-11-21).
  A diagnostic copies document text: its subject is a node's `@id`, and most messages name that
  `@id` again. Nothing tied the number of diagnostics to the length of what they copy, so a node
  with a long `@id` and many refused keys built a list of `keys × id bytes`. 400 padded keys on
  a 1 MB `@id`, a document of 2.09 MB, requested 1,206 MB at its peak; it now peaks at 17 MB.
  - **The bound.** The diagnostics of one read, a refusal list or the warnings of a load, hold
    at most 8,388,608 bytes of messages and subjects together. A subject is counted for every
    diagnostic that carries it, whether or not they share one allocation of it, so the bound is
    what a consumer that copies or prints each diagnostic pays: a receipt, a report, a log, a
    binding. Diagnostics are listed in the order raised; the first that does not fit ends the
    list, and it and every later one are counted, not kept.
  - **The closing error.** A list that ended closes with one `resource-limit-exceeded` error
    with no subject. Its message states the count and names the first diagnostic left out, by
    its code and at most 64 bytes of its subject, escaped: `385 more diagnostic(s) are not
    listed, the first of them `malformed-document` on `urn:long:xxx…`: a diagnostic list holds
    at most 8388608 bytes of message and subject text`. One diagnostic larger than the whole
    bound leaves that error alone (a literal of 1.5 million DEL characters, whose quoted form
    is 9 MB, is refused as `1 more … the first of them `grounding-failed` on
    `http://example.org#MinLoop.con.k``). It is last in `CxfError::Validation` and
    `OcError::diagnostics()`, and the first import-stage record of a receipt, which sorts a
    record with no subject first. No new code; `oce-diag`'s description of the code and
    `DiagnosticReceipt`'s rustdoc name this use.
  - **Breaking, in place: warnings alone can refuse a load.** The closing error is an error
    whatever was left out, so a document whose warnings pass the bound is refused where it
    loaded with all of them: a load never succeeds with warnings missing. At the edge, 127
    unused boundary inputs under a 64 KiB namespace load with 127 warnings and 128 are refused.
    No tracked or library document is within a factor of 280 of the bound.
  - **Two pinned lists are cut.** A diagnostic's subject counts for each diagnostic, so a list
    of many diagnostics on one long shared subject ends where it was whole: 65,535 verdicts on a
    1 MiB source list seven and count 65,530 or 65,531 (`lowering_cpu`, issue #480), and 128
    scoped-context refusals on a 64 KiB node list 127 (`resolve_context_scope`). Both documents
    are refused as before, within the same CPU bound, and the listed verdicts still share one
    subject allocation.
  - **A list within the bound is whole:** every diagnostic the reader raises is listed, with its
    message and subject as they are. Every diagnostic of the 257 tracked documents that hold an
    `@graph` and of the 139 CXF documents of `open-control-library` (`main` at `d90f63b`), as
    written and with the retired namespace rewritten, is byte-identical before and after:
    severity, code, message and subject, 535 loads. The largest list among them is 196
    diagnostics and 29,460 bytes.
  - **Work past the bound.** On eighteen routes, where one node raises a diagnostic per item of a
    list the document sets, a finding past the bound is counted and nothing is built for it: a
    key written twice, a modeled or `hasUnit` key in surrounding whitespace, a modeled term in a
    foreign namespace, `hasUnit` in a near miss of a QUDT namespace, a second spelling of one
    property, a relative reference, the four refusals of a typing token, a reference carrying a
    key beside its `@id`, a Modelica construct that survived lowering, a re-bound declaration
    (as lowering reads it, beside a conditional child, and as it is released for a composite
    its guard prunes), a child listed again, and a `hasInstance` member outside its owner. Each
    is measured through `Engine::load_cxf` on a 256 KiB `@id` at 400 and 1,600 items
    (`crates/oce-api/tests/cxf_diagnostic_list_cost.rs`): peaks of 6.1 to 11.5 MB where they
    were 106 to 316 MB at 400 items, and 142 to 1,966 requested bytes for a further item where
    it was 262,144 or more. Elsewhere a finding past the bound is built and dropped (issue
    #711): memory is bounded there, time is not, so a document that failed on allocation within
    seconds can instead run for as long as building its findings takes. (Nine more routes are
    raised since GitHub #752.)
  - **Withheld findings are references.** What the specialization pass withholds until lowering
    (a re-bound declaration, a declaration cycle) is kept as references into the document and
    built into a diagnostic only when it is released, so it holds three references a finding
    where it held a built diagnostic, and a chain lowering reads itself costs the released
    chains nothing.
  - **What a list holds in memory** is its text and one record a diagnostic; a listed message
    gives back the capacity formatting left it. Measured on a returned refusal: 1,073 bytes
    beside 7.9 MB of text in 16 diagnostics, and 64 bytes a diagnostic, 1.26 times the text, in
    33,421.
  - **The receipt.** `load_cxf_with_receipt` copies each record's subject, which the bound now
    covers for the import stage: the 149 KB document of issue #708 (1,024 refusals on one
    shared 64 KiB subject) peaks at 8.5 MB with a receipt where it peaked at 67.9 MB. The later
    stages' lists are not held to the bound, so #708 stays open for them.
  - **Not held to this bound:** the lists the later load stages return and an export's
    diagnostics. `@context` expansion amplified a document without a diagnostic, until the
    expansion bound below (issue #709), and an array parameter's element names did too, until
    the path budget below (issue #710).
  - **Both readers.** `oce-author`'s importer answers with one refusal and already refuses a
    name longer than 64 bytes as `invalid-name`; the same document is pinned there as one
    refusal that names the `@id` once. Its source is unchanged.
  - **No public type changes.** `Diagnostic`, `CxfError::Validation` and
    `ValidationReport::diagnostics` are the types they were; the list type is internal to
    `oce-cxf`. No format, content id, blob or golden moves, and the workspace version is not
    bumped.
- **A sparse flattened table is one validation finding, and each validator pass's diagnostics
  hold at most 8 MiB of text** (GitHub #732, issue #726).
  A `CDL.Reals.Sources.TimeTable` takes its shape from the largest `table_<row>_<col>` it
  carries, so one parameter `table_524288_2` declares 1,048,576 cells and binds one. The
  validator raised a `parameter-out-of-range` for every absent cell and walked the whole shape to
  find them: 3 such blocks, 1.6 KB of CXF, were 3,145,725 diagnostics, a 579 MB peak and
  3,147,126 allocations, and 50 blocks, 26 KB, held 9.5 GB for 198 s. The 3-block document is now
  refused with 3 diagnostics at an 8.5 MB peak (one constructor probe's 8.4 MB of it, issue #722)
  and 1,425 allocations; 50 blocks peak at 9.2 MB.
  - **One finding a table.** The absent cells of a table are one `parameter-out-of-range` error
    on the block, with their count, the table's shape and the first four in row order, then how
    many more. Was, one per cell: `table `table` on block `CDL.Reals.Sources.TimeTable` is
    missing required cell table_1_1`, and so on for each. Now:
    `table `table` on block `CDL.Reals.Sources.TimeTable` is missing 1048575 required cells of
    its 524288x2 shape: table_1_1, table_1_2, table_2_1, table_2_2 and 1048571 more`. A table
    short exactly one cell keeps the message it had, which names that cell. Every other finding
    is raised as before: each bound cell is still judged, and the time-column checks (finite,
    nondecreasing, periodic range, period) still run whenever every row has a numeric time, an
    output cell absent or not.
  - **Found, not walked.** The absent cells are counted from the cells the block binds and the
    first four found between them, so the rule's work is the block's parameters, not its shape.
    The same holds for an `ExtractSignal`'s omitted selectors, whose default is their index:
    `nin` 1 and `nout` 2^20 raised 1,048,575 findings, and two or more out of range are now one,
    `parameter `extract` on block `…` omits 5 elements whose default, the element's index, is
    outside range 1..=1: extract_2, extract_3, extract_4, extract_5 and 1 more` (one keeps its
    message); and for a `VectorFilter`'s omitted mask members, which are counted as `true`
    rather than walked (one finding at most, as before). The audit of every other rule over a
    parameter-declared shape (a matrix's `K_r_c`, a table's offsets, the vector element rules,
    the finiteness and spelling rules) found each one per bound parameter already.
  - **The validator's lists are held to the reader's budget.** `unify_attributes`, `validate` and
    `validate_block_parameters` each collect their diagnostics in the list the CXF reader holds
    (GitHub #713): at most 8,388,608 bytes of message and subject text, a subject counted for
    every diagnostic; the first diagnostic that does not fit ends the list and one
    `resource-limit-exceeded` error, after the pass's sorted diagnostics, counts it and every
    later one and names the first. A duplicate parameter past the budget is counted and not
    built. `unify_and_validate` returns its two passes' warnings together. The list type,
    `DiagnosticList`, moved from `oce-cxf` to `oce-diag` and is public there, with the quoting
    its closing error uses (`excerpt`, `visible`, `is_format_or_control` and the `Cf` table
    `FORMAT_RANGES`, the last and `is_format` hidden from the documentation: they are public only
    for `oce-cxf`'s Unicode-data test); `oce_cxf::is_format_or_control` and `oce_api::is_format_or_control` are
    re-exports of it, so no caller changes.
  - **Breaking, in place: warnings alone can refuse a model at validation,** as they can at the
    reader since GitHub #713 (the owner's ruling there, mirrored): a pass whose warnings pass the
    bound is refused, never passed with warnings missing. A document refused before is refused
    still, and nothing that loaded before is refused by the one-finding change.
  - **What is left on the issue's shape** is the constructor probes of the resolve and
    validation passes (issue #722): 5,000 such blocks, a 2.6 MB document, are refused by
    validation with 5,000 findings at a 75 MB peak but request 84 GB in total; the constructed
    budget of GitHub #721 is charged only at instantiation, which validation's refusal comes
    before.
  - **Only a sparse table's or a vector's defaulted findings change.** Every diagnostic of the
    257 tracked documents that hold an `@graph` and of the 139 CXF documents of
    `open-control-library` (`main` at `d90f63b`), as written and with the retired namespace
    rewritten, is byte-identical before and after (535 loads, 282 load and 253 are refused), and
    so is `oce id --json` over the same 535; none of them has a sparse table. No format, content
    id, blob or golden moves, and the workspace version is not bumped.
  - **Tests:** `crates/oce-api/tests/validate_sparse_table_cost.rs` (the issue's three
    documents: refusal, peak, allocations and requested bytes a block),
    `crates/oce-api/tests/validate_diagnostic_list_bound.rs` (a validator list past the budget
    through `Engine::load_cxf`, the closing error last), `crates/oce-validate/src/tests/`
    `diagnostic_budget.rs` (both edges of the budget, warnings, errors, sorted order, one finding
    larger than the budget, a block's parameters), `source_timetable_absent_cells.rs` and
    `routing_defaulted_selectors.rs`, `rules/params_absent_tests.rs` (counting against walking
    every range of a small shape) and one case in `rules/params_arrays_tests.rs` (a selector
    range that is empty).
- **An array parameter's element paths are held to 64 MiB a document, and its names are built
  one at a time** (GitHub #724, issue #710). Every element of `k[n]` on an instance `c` is minted
  under a name of its own, `k_1` to `k_n`, and `Engine::params()` keys each by its path, `c.k_1`
  to `c.k_n`, with `c` the instance's full IRI; the reader also spells each path once to check
  minted aliases. So an array's paths take `n` times the lengths of `c` and `k`, and the reader
  built every name before it read the value. The per-document element budget counts elements,
  not bytes, so a long name or a long instance IRI over a large declared size asked for
  `elements × (IRI + name)` bytes whatever the value was: the issue's document (a 64 KiB name over
  1,024 elements, 136,486 bytes) peaked at 202 MB, a 1 KiB name over 262,144 elements (7,464
  bytes) at 860 MB, and a constant renamed to 4 KiB with an array of 65,536 (38,356 bytes) loaded
  at 854 MB.
  - **The bound.** The element paths of all preserved array parameters of one document take at
    most 67,108,864 bytes together (`MAX_DOCUMENT_ARRAY_PATH_BYTES`, the element budget at 64
    bytes an element). A path is counted as `params()` spells it, the instance IRI, `.`, the
    element's name, exactly and without building a name. A parameter that crosses the budget is
    refused as `resource-limit-exceeded`, subject the parameter, where the element budget is
    checked and before its value is read: ``array parameter's 1024 element path(s) (instance
    IRI, `.`, element name) need 67144621 byte(s) but the element paths of the document's array
    parameters already use 0 of the 67108864-byte per-document budget``. The element budget is
    checked first, so a parameter over both is refused for its elements as before, and a refused
    parameter draws on neither. The three documents above are now refused with that one
    diagnostic, at peaks of 0.70 MB, 0.12 MB and 0.26 MB, and the declared size of a refused
    array costs nothing: the issue's name over 1,048,576 elements requests 15 bytes more than
    over 1,024.
  - **What it admits.** One array of the whole element budget, `k[1048576]`, only while the
    instance IRI and the base name take at most 56 bytes together; 933,610 elements under 64
    bytes of the two, and 494,264 under 128. Real instance IRIs are often longer than 56 bytes,
    so for a million-element array this budget, not the element budget, binds. No model that the
    257 tracked documents holding an `@graph` or the 139 CXF documents of
    `open-control-library` load holds more than 12,217 bytes of parameter paths in all, or a path
    longer than 137 bytes.
  - **Names are built one at a time,** into one buffer, where each element is minted and once
    the value's shape is known to fit. A list of the wrong length, a scalar or an expression of
    the wrong length builds none (a 32 KiB name over 1,024 elements refused for its value peaked
    at 67.5 MB and now at 0.41 MB), and nothing holds every name beside the minted entries. The
    names and their order are unchanged.
  - **What a load within the budget costs.** A load holds at most about four copies of the paths
    at its peak: a document whose paths fill the budget with long names loads at 269 MB, as
    before, and one whose paths a 4 KiB instance IRI fills, at 208 MB. The element budget
    already admits a 5.6 KB document of 1,048,576 one-letter names that peaks at 786 MB.
  - **Not bounded yet: an element's value.** The two budgets count elements and the bytes of
    their paths. A broadcast array whose one value is a string literal grounds the string again
    for each element, each a string of its own, and no budget counts those bytes: `q[1024]` with
    a 60 KB string, a 66 KB document, loads at 124 MB (issue #736). (Bounded since GitHub #752:
    the value is grounded once and string values are held to 8 MiB a document.)
  - **Breaking, in place:** a document whose array element paths total more than 64 MiB loaded
    before, memory permitting, and is now refused, among them the 38 KB document above and a
    65,000-byte name over 1,024 elements beside a one-element array named by 513,075 bytes,
    which loaded at 269 MB. No tracked or library document comes near it. Their 535 loads (the
    library's as written and again with the retired namespace rewritten) give byte-identical
    outcomes, diagnostics, resolved models and content ids before and after. Tightening accepted
    CXF input is not a format change (the unit-spellings ruling 7, the ruling on #647, and
    GitHub #713 before this), so no format, content id, blob or golden moves and the workspace
    version is not bumped.
  - **Tests.** `oce-cxf`'s `arrays_tests.rs` (the names against a Cartesian-product oracle, the
    counted path bytes against the paths built, what the budget admits, the budget at its exact
    byte and one past, a refusal reserving nothing), two cases in `resolve_load_bounds.rs` (the
    budget to the byte across two leaves, one under a multibyte 4 KB IRI with multibyte names,
    and a parameter refused for its paths drawing no element), and `oce-api`'s
    `cxf_array_element_names_cost.rs` (the three documents above and the 64 KiB instance,
    the declared size, the three refused values, and the budget's edge under long names and
    under a long IRI, measured with `allocation-counter`).
- **`@context` expansion adds at most 8 MiB to a document, and reading a token copies nothing**
  (GitHub #730, issue #709). A token read through a prefix is as long as the IRI the prefix
  binds. The document sets that length and the number of tokens and pays a few bytes for each,
  and nothing tied the two together: 1,024 `@type` tokens `p:T` under a 64 KiB binding, a
  document of 78,157 bytes, loaded and held 202 MB, and 16,384 tokens under a 16 KiB binding,
  136,525 bytes, loaded and held 807 MB.
  - **The bound.** Expanding a document's tokens adds at most 8,388,608 bytes to it. An
    expansion is counted as its length less the length of the token as written, over every
    node `@id`, reference, `@type`, `isOfDataType` and `unit` or `displayUnit` IRI node, and
    every property key that ends in `hasUnit` and is read through the `@context`, by a prefix
    or as a term. A token written as
    an absolute IRI is not expanded and adds nothing, so the identity and typing text the
    reader works on is at most the document's own plus 8 MiB. The bound is on what expansion
    adds, not on the length of a binding: one long namespace IRI read by a few tokens loads.
  - **The refusal.** The first expansion that does not fit is not made, and the document is
    refused with one `resource-limit-exceeded` error whose subject is the node the token is
    written on (the token as written for a node's own `@id`; for a key, the node's `@id` as
    written, or `@graph[i]` where it has none, as every refusal of a key names it). Its message quotes at most 64 bytes of the token, escaped, and states the
    sizes: ``@type `p:T` expands to 65547 bytes through the document's @context, 65544 more
    than it is written in; expansion had added 8324709 bytes, and may add at most 8388608 to
    one document``. Nothing after that token is read, so the list holds that error and
    whatever was raised before it, in the reader's usual sorted order. No new code;
    `oce-diag`'s description of the code names this use.
  - **Breaking, in place: a document whose expansion adds more than 8 MiB is refused.** Such a
    document loaded, where the host had the memory for it, and is now refused with the typed
    error above. Nothing else that loaded is refused. No tracked or library document is near
    it: over the 257 tracked documents that hold an `@graph` and the 139 CXF documents of
    `open-control-library` (`main` at `d90f63b`), the most expansion adds to one document is
    66,275 bytes (the vendored `CXF-Core.jsonld`, 682,615 bytes), 126 times under the bound;
    the longest IRI any of them binds is 51 bytes, and expansion adds at most 0.31 bytes for
    each byte of a document, so a document at the 8 MiB admission limit would have to more than
    double under expansion to be refused. A document that fills the bound exactly loads, and one
    byte more is refused.
  - **The bound is on what expansion adds, not on what a load holds.** A document within it
    costs no more than the same document with every token written out as an absolute IRI,
    which is a multiple of the bound because the loader keeps an identity in more than one
    place: typing tokens that fill the bound peak at 17.3 MB for 137 KB of document, and node
    `@id`s and references that fill it at 30.6 MB (71.9 MB requested) for 166 KB, 3.6 times
    the bound and the most measured.
  - **Nothing a format defines changes, and the workspace version is not bumped:** tightening
    accepted input is not a format change (unit-spellings ruling 7; the ruling on #647).
  - **One pinned document is such a document.** The edge GitHub #713 measured for "warnings
    alone can refuse a load", 127 unused boundary inputs under a 64 KiB namespace, wrote each
    input's `@id` twice through the prefix, so its expansion added 16 MiB: it loaded with 127
    warnings and is now refused for what expansion adds. The edge is pinned on the reader
    instead (`oce_cxf::import_cxf`, `@id`s written out, a 16.7 MB document: 127 warnings load,
    128 are refused, as before). Through the facade, 8 MiB of warnings about distinct nodes is
    no longer reachable this way: it takes 16 MiB of `@id`s, over the admission limit written
    out and over this bound through a prefix.
  - **Measured through `Engine::load_cxf`** (`crates/oce-api/tests/cxf_context_expansion_cost.rs`,
    requested bytes, debug build). The issue's document is refused holding 8.6 MB at its peak
    (8,649,348 bytes; 201,749,795 before) and the 807 MB one holding 9.4 MB. Fourteen routes
    are measured at a 64 KiB binding and 256 tokens, at four times the binding and at four
    times the tokens. The eight that keep what they expand (a node `@id`, a reference, a
    `@type`, each through a prefix and as a whole term, an `isOfDataType`, a unit IRI node, a
    `hasUnit` key) request 8.7 to 23.2 MB where they requested 34 to 411 MB.
  - **Reading a token copies nothing.** A token is classified, compared with a namespace or
    with a term's mapping, and found relative, in place, on the bound IRI and the token's
    suffix as the document holds them. Before, each of these joined the two for every token
    and dropped the result, so they cost `tokens × binding` in copying while holding nothing:
    a reference or a node `@id` whose suffix holds whitespace, a `@type` in surrounding
    whitespace, and every pass-through key through a prefix requested 51 to 208 MB at those
    sizes and now request 0.6 to 7.2 MB. A `@context` term spelled through a prefix that binds
    another IRI is compared in place too, and its refusal, which names the term's expansion
    whole, is built only while the diagnostic list has room: 59 MB at every size where it was
    160 to 614 MB. The same documents took 81 s to measure before and take under 6 s.
  - **Reading a token reads nothing of a long binding either.** Two readers allocated nothing
    and still read the bound IRI once for each token, which no allocation count shows: a
    typing token in surrounding whitespace had its whole expansion read for whitespace
    (100,000 tokens under a 1 MiB binding, a 1.75 MB document, took 107 s), and a key that is a
    `@context` term bound to an IRI ending in `hasUnit` had it read by four near-miss checks
    uncharged (20,000 spellings of one key under a 1 MiB binding, 1.4 MB, took 22.9 s and
    loaded). What the `@context` binds holds no whitespace, so only text the document wrote is
    read for it; and such a key is charged to the bound as a compact one is, so the second
    document is refused at its ninth key. Both are pinned by counts of the work, never time
    (`crates/oce-cxf/src/expansion_budget_tests.rs`).
  - **A document within the bound is read as it was.** Every load outcome, loaded model,
    content id and diagnostic (severity, code, message, subject, order) of the tracked and
    library documents, as written and with the retired namespace rewritten, is byte-identical
    before and after. No public type changes, and no format, content id, blob or golden moves.

### Leverage

- **`oce check` prints the load report a vector set or a commissioning spec binds to** (GitHub
  #842, issue #574; design note `docs/design/check.md`, owner rulings of 2026-11-28, GitHub #818).
  `oce check <FILE> [--from cxf|text|wire] [--namespace <IRI>]` runs `oce id`'s pipeline through
  `id`'s own functions (the form rule, the bounded read, an authored file's emission and both
  validation stages over the bytes emitted, a fresh engine's load) and prints the `oce-report/1`
  report. `crates/leverage/oce-cli` only; `oce-api` is unchanged.
  - **The keys**, present at exit 0: `content_id` (the line `oce id` prints), `block_count`
    (`Topology::blocks.len()`, the authored blocks without a pass-through's lowering block),
    `inputs` (`Topology::boundary_inputs` in its order: path, type, enumeration, the inclusive
    domain `min` and `max`, unit, quantity, display unit), `outputs` (`Topology::boundary_outputs`
    sorted by path bytes: path, driver path, type, enumeration and the unified labels), `parameters`
    (`Engine::params()` sorted by path bytes, stably: path, type, enumeration, value and the
    static bounds), `load_warnings` (at most 64 codes) and `load_warnings_total`. A value is
    `{kind, value}` in `oce catalog`'s spelling, a non-finite or negative-zero Real as `"0x"` and
    its 16 hex digits, never `null`.
  - **Exit** 0 when the document loads, warnings included; 1 for a text or wire file with an
    error finding, with `validate`'s report (`oce id` still answers 2 for the same file, with the
    same report as before); 2 for every refusal, a CXF document the engine refuses
    (`not-loadable`, with its codes) and `report-too-large`.
  - **The bound.** A report is held to `MAX_CHECK_REPORT_BYTES`, 32 MiB, exactly on the bytes
    printed and counted while it is built: a report of 32 MiB is printed, one byte more is
    refused with nothing else on stdout. The largest report of any tracked document is 52,511
    bytes. `oce vocab` lists the new code. The bound holds the bytes printed exactly; memory is
    a small multiple of them, measured and not pinned (in a debug build, 110 MB of peak resident
    memory for a 32 MiB report, 54 MB for a run refused one byte past it).
  - **`oce catalog`'s Real defaults share the spelling.** `default_json` and the new
    `value_json` spell a Real one way, so a non-finite or negative-zero default would now print
    as `"0x"` and its 16 hex digits where a NaN or an infinity printed `null`. No class has such a
    default, and `oce catalog --json` is byte-identical before and after.
  - **Identifiers are printed verbatim.** A report's paths are the model's identifiers as
    loaded, with only JSON's own escapes, so a consumer that shows them escapes format and
    bidirectional controls itself.
  - **Evidence.** Transcripts per outcome class and for the six authored sequences kept beside
    the emitter's goldens; every key held to its facade accessor over all 215 tracked CXF
    documents by a second spelling (138 load, 77 refused); `check` and `id` agreeing over every
    tracked authored fixture; the count held to the printed length for every pinned document;
    the 32 MiB edge through the binary. No golden outside `crates/leverage/oce-cli` moves; there
    `help_oce`, `usage_no_arguments`, `vocab_text` and `vocab_json` move, and
    `usage_unknown_subcommand` now names `simulate`, since `check` is a command.
- **Breaking, in place: an emitter namespace needs a scheme** (GitHub #841, issue #677).
  `oce_author::emit`, and so `oce emit --namespace` and `oce id --namespace`, accepted `#`, `/`,
  `:`, `_:`, `S231#` and `a#b/`, under which every IRI written is relative and the engine refuses
  the document as `relative-iri`. A namespace must now start with a scheme by the engine's
  absolute-IRI rule (a letter, then letters, digits, `+`, `-` or `.`, before its first `:`), and
  that scheme must not be `S231`, the prefix the emitted context binds (an `S231:` namespace made
  compact IRIs the engine expands into the vocabulary's namespace; `S231://…`, which the engine
  does not split, is refused with it, conservatively). Refused as `EmitError::InvalidNamespace`,
  `invalid-namespace` at the command line (exit 2), before anything is emitted; `urn:plant` keeps
  its old refusal. A sweep of every printable character in four namespace shapes holds the rule to
  the engine: every namespace it accepts loads without a warning, every one it refuses for its
  scheme is refused as `relative-iri` and nothing else. `help_emit`, `help_id`, `vocab_text` and
  `vocab_json` move.
- **`oce emit` loads the bytes it writes: `oce_author::emit_validated`** (GitHub #841, issue
  #677). Stage 2 of `oce emit` and `oce id` judged the document emitted under the default
  namespace, not the one written under `--namespace`, so `emit` exited 0 with a document the
  engine refused, and refused, as `document-too-large`, a document a shorter namespace brought
  under the engine's size limit. `emit_validated(sequence, options)` emits under the caller's
  options and runs both stages over exactly the bytes it returns, mapping each diagnostic back by
  the caller's namespace; it refuses as `emit` does, in its order. `oce emit` and `oce id` call it.
  `validate` is unchanged. Every `emit`, `id` and `validate` run transcript and every
  `oce-author` golden is byte-identical.
- **`oce-verify` builds a commissioning comparison on seconds since the window's start**
  (GitHub #840, issue #795; design note `docs/design/funnel-window-time.md`, ruled by the owner
  on 2026-11-28). Funnel's equality is `1e-10` relative to the largest time it is handed, so on
  recorded model seconds its time tolerance grew with the window's distance from model time
  zero: about 0.17 s at epoch seconds and 100 s at `1e12`. Measured on the code before this
  change: at `1e12` s a trend equal to the engine failed under the funnel (for 19 s by change of
  value, 25.5 s on a half-second grid), and at epoch seconds an unlogged pulse of 0.01 or 0.1 s
  passed. Both paths (`sampling` and change of
  value) and both envelopes now hand the envelope `x ⊖ start`, so funnel's equality is relative
  to the window's length wherever it lies; `funnel()` and `aligned_grid()` are unchanged.
  Every instant a receipt or `errors.csv` names is still the recorded one, read by index; a band
  corner that becomes an instant is reported as `start ⊕ c'`; `exceedance_time_s` is a
  difference on the shifted axis. `ltolx` is now a tolerance on the time since `start`. The
  corner snap radius of a shifted window is `4 ε (L' + w) + 2.5 ε m` (`9.4e-7 s` for a day at
  epoch seconds, from `1.5e-6 s`), which still snaps a step exactly one tolerance late in decimal
  epoch seconds. **A window that starts at zero is not shifted**, so every golden receipt,
  oracle line, bit golden and `oce` transcript is byte-identical; so are the two windows the
  tests run away from zero (`start: 5`, and `5..42` on a grid). Evidence: a trend equal to the
  engine passes, a step one second past `atolx` fails for the same time, and an unlogged pulse of
  0.01 to 0.5 s fails, at 0, 1, 1e6, 1.7e9 and 1e12 s on both paths and both envelopes; six new
  change-of-value cases and the grid oracle case at `2^40` equal `derive_run.py`'s independent
  derivation bit for bit, and each power-of-two case equals its case at zero figure for figure
  with its bound curves byte for byte; two new golden receipts; seven mutants, each caught. The
  commissioning note now also states a tie the review found, unchanged by the shift: under
  `aligned-grid` on a decimal grid (`sampling` 0.1 s, `atolx` 0.3, and `3 * 0.1` is
  `0.30000000000000004`) a step exactly at the time tolerance is decided by rounding and can
  fail, from zero as well; a false fail only.
- **A commissioning window whose length is not finite is refused as `invalid-window`** (GitHub
  #840, issue #795; the window-time note's ruling 9). The comparison is built on
  `stop - start`, which `-1.7e308` to `1.7e308` overflows; the spec reader now refuses such a
  window at the window, naming its length, so no replay starts. It is no limit on distance from
  zero: `-1.7e308` to `-1.6e308` and `1.0e16` windows are read as before.
- **`oce verify --commission --out --bounds` writes the bound files on seconds since the
  window's start** (GitHub #840, issue #795; the window-time note's ruling 7).
  `reference.csv`, `test.csv`, `lowerBound.csv` and `upperBound.csv` hold the envelope's own
  axis, so pyfunnel run on the first two still draws the other two; `errors.csv` and the
  receipt stay in model seconds, and a window at zero writes the same bytes as before.
- **A vector set's `within` windows keep each tick's own time: the vectors note states why**
  (GitHub #840, issue #827). The follow-up of #795 asked whether a tolerance window shares the
  commissioning comparison's time-magnitude defect. It cannot reach it: a clock holds at most
  2^24 ticks, so funnel's equality spans at most `1.68e-3` of a step, and two ticks are never
  one point. Measured over 5,184 windows at the end of the longest clock against the same
  windows moved to zero, on both envelopes, every self-enclosure outcome agrees and a verdict
  differs only at a tie rounding decides on either axis (a value exactly on the band's edge, or
  an `aligned-grid` `atolx` of exactly one decimal step). So no window is shifted, `ltolx` keeps
  meaning the time since the clock's zero, and no receipt moves (`docs/design/vectors.md`, "The
  time axis of a window"; `tests/tolerance_window_time.rs`).
- **Breaking, in place: a vector receipt is always issued at 16 recorded failures and 16
  recorded warnings** (GitHub #840, issue #563; owner ruling of 2026-11-28). A caller could lower
  `VerifyLimits::max_recorded_failures` and `max_recorded_warnings`, which shortened the lists
  inside the receipt and changed its `receipt_id` with nothing in the receipt saying why. The two
  fields are gone; the caps are the receipt's constants `MAX_RECORDED_FAILURES` and
  `MAX_RECORDED_WARNINGS`, 16 each, beside `MAX_LOAD_WARNINGS`, so a receipt's id depends on the
  subject and the set alone, and a caller that keeps fewer shortens its own copy. Every remaining
  `VerifyLimits` field refuses a run or leaves its receipt as the defaults issue it (a test
  lowers eight of them to a set's needs and gets the same bytes). No golden receipt moves.
- **`oce-verify` compares a commissioning reference with no `sampling` by change of value**
  (GitHub #790, issue #746; design note `docs/design/commissioning.md`, "As landed: the
  change-of-value comparison", ruled by the owner on 2026-11-22). Both series are step functions:
  the engine's output held from frame to frame, a trend's from sample to sample. An output's
  instants are the window's ends and every sample time in the window of the engine series, the
  trend series and its indicators, and every uncovered-stretch end. A Boolean or Integer output
  is compared exactly at each, which is exact in time, with no time tolerance (issue #794). A
  Real output's funnel is built around the reference's step series (the held value carried to
  each change, then the new value, so the funnel draws a step and not a ramp), the band's
  corners inside the window join the instants, and each instant's exceedance is the largest
  error over the stretch to the next. A corner within `4 ε (m + w)` of a series instant is read
  as lying on it, so a step exactly one `x` tolerance late is decided by the inputs, never by
  the funnel's normalisation (the review of GitHub #790 found 132 such false failures in 1,950
  cases before it). `exceedance_time_s` is exact for a staircase band and an upper bound
  otherwise; a step's vertical segment counts no time, and a value at exactly `stop` is judged
  and adds none. A masked run reads from its first instant to where its last stretch ends. The
  zero fill of masked instants is unchanged (#745). The band and the `--bounds` files are the
  funnel port's (pyfunnel 2.1.1 accepts repeated `x`; the hostile differential case
  `equal_times` is the evidence); the per-instant errors are not pyfunnel's. The two false
  passes the review of GitHub #744 reproduced now fail: a trend step 3 s late under a 1 s `x`
  tolerance (outside 0.95 K for 2.0 s from 11 s) and a Boolean toggling between two logged
  points (a mismatch for 10.0 s from 10 s); so does a pulse the trend never logged. Each
  output's points are bounded before the replay from the frames, trend samples and
  indicator-file samples in the window, under the existing caps, so the funnel's own
  `too-many-points` stays unreachable. Evidence: nineteen synthetic runs equal bit for bit to
  `derive_run.py`'s independent derivation, a seeded differential of 400 cases against a 1/64 s
  grid, three golden receipts, and mutants. A run with a `sampling` is unchanged, every golden and
  transcript byte-identical.
- **A commissioning receipt with no `sampling` says when each trend last logged:
  `last_sample_t`** (GitHub #790, issue #746; owner ruling of 2026-11-22). Under change of value
  a trend that stops logging is held to `stop`, so a dead logger reads as a value that did not
  change; each output now records the time of the trend's last sample at or before `stop` that
  the comparison held (earlier than `start` for a sample held from before it; absent for an
  output with no instant). Written only without a `sampling`, so no receipt with one moves. A
  limit on the gap is issue #793.
- **`sampling-required` now refuses only an `aligned-grid` reference with no `sampling`**
  (GitHub #790, issue #746; owner rulings of 2026-11-21 and 2026-11-22). A `funnel` reference
  with no `sampling` runs by change of value. Under `aligned-grid` the band is the extremes at
  its grid points joined by straight lines, which around a sparse step series covers a step's
  old level across the gap and passed a pulse the trend never logged; such a reference is
  refused before any file is read until a step-shaped grid band lands (issue #792).
  **Breaking, in place:** `TimeRecord::sampling` is an `Option<SpecNumber>` (a receipt with no
  `sampling` has no `time.sampling`), `OutputReport` gains `last_sample_t`, and
  `VerifyErrorKind::SamplingRequired` keeps its place and code in `VERIFY_ERROR_CODES` with its
  meaning narrowed to the `aligned-grid` case.
- **`oce verify --commission` runs a spec whose `funnel` reference gives no `sampling`** (GitHub
  #790, issue #746). The verb reads the reference's files and prints the library's receipt,
  where it printed the `sampling-required` report and exited 2; an `aligned-grid` reference with
  no `sampling` is still refused before any file is read, its transcript
  `verify_commission_sampling_required` now that case. `oce vocab` describes the narrowed code.
  Three new transcripts run references with no `sampling`, each stdout the library's golden
  receipt byte for byte.
- **`oce` reads and writes through directory handles everywhere** (GitHub #777, issue #771;
  Unix). Three places in `crates/leverage/oce-cli` still reached a directory or a file by path
  after their checks, so whoever could change the directories during a run could redirect them;
  each predates GitHub #764, and the review of that PR reproduced each on macOS.
  - **`verify --commission --out DIR`** wrote its curve files by path under `DIR/outputs/<k>/`:
    `outputs` exchanged for a link while the first curve was synced sent the curves outside
    `DIR`, exit 0, the report still listing them under `DIR`. The output checks now open `DIR`
    once; `outputs/` and each `outputs/<k>/` are made with `mkdirat` and opened with
    `openat(O_DIRECTORY | O_NOFOLLOW)` from their parent's handle, must be empty when opened and
    must be owned by the user who owns the temporary file created inside (a directory another
    user swapped in is refused; a process running as the same user is not stopped by that, and
    can rewrite the outputs anyway); each curve and `receipt.json` is written relative to the
    handle of its directory.
  - **The atomic writer is handle-relative for every verb** (`emit -o`, `import -o`, `fmt
    --write`, both forms of `verify --out`): the parent is opened once, following the caller's
    links (as ruled on issue #758), the temporary file is created with `openat(O_CREAT | O_EXCL
    | O_NOFOLLOW)`, renamed with `renameat` and, on a failure, removed with `unlinkat` from the
    same handle, so a parent swapped during the write no longer leaves a `.oce-tmp` behind.
  - **A document is read through its directory's handle** (a commissioning spec, a vector set):
    the directory is opened once, the document is read from that handle (a link at the
    document's own entry is still followed, so a spec that is a link reads the files beside the
    link, the documented rule, now pinned by a test; the orchestrator's call on issue #771), and
    every file it names is resolved against that same handle instead of reopening the directory
    by its canonical path. A folder exchanged during the run paired a spec with another folder's
    files; it cannot now. The canonicalization that honours a link inside the directory still
    reads the directory by path: a folder swapped in after the pin can change which file
    **inside** the pinned directory is read, never reach one outside it (an adversary test tries
    every schedule).
  - **`fmt --write` reads the file it rewrites from its directory's handle** (no link followed,
    the handle a regular file with the identity checked), takes the new file's mode from that
    handle rather than from whatever regular file is at the name when it writes, and renames
    only if the entry still has the device and inode it read (`write-failed`, "the file changed
    after it was read; nothing is written", otherwise). A file swapped in between that check and
    the rename is replaced, never written through, and under contention the window is hit often:
    the review exchanged the file flat out with another regular file in the same directory and
    destroyed that file's content in 402 of 3,000 runs, each exiting 0 "rewritten" (756 before);
    with a link swapped in, the link's entry was replaced in 195 runs and the file outside never
    written. The orchestrator's call: merge with the window documented; issue #780 closes it with
    an exchange-based compare-and-swap.
  - **Measured** (before → after, the reviewer's reproductions as a harness through the built
    binary): (i) `outputs` exchanged for a link while the first curve was
    written sent the curves outside `DIR` in 200 of 200 runs on macOS and 198 of 200 on Linux,
    and in none after; (ii) a document's folder exchanged flat out paired the document with the
    other folder's file in 676 (spec) and 97 (vector set) of 2,000 runs on macOS, 455 and 427 on
    Linux, and in none after; (iii) `fmt --write`'s file exchanged with a link wrote the outside
    file's canonical text into the directory in 117 of 3,000 runs on macOS and 362 on Linux, and
    in none after. Linux is the `rust:1.97.1-alpine` image on aarch64, by digest, with no
    network; the CLI README has the table.
  - **Breaking, in place:** a directory that can be searched but not listed (mode `--x` or
    `-wx`) is refused where a path-based call passed through it, since the handles are opened
    read-only (rustix offers no `O_SEARCH` on macOS; refused on every platform alike, the
    orchestrator's call): a document's directory is `read-failed` "the directory `D` cannot be
    listed (permission denied); oce reads a document only through its directory" (was a
    successful read of the document), a write's parent is `write-failed` "... cannot be listed
    (permission denied); oce writes a file only through its directory" (`fmt --write`'s parent
    the same with "rewrites"), and a `--commission --out DIR` is `write-failed` "the output
    directory cannot be read: permission denied" before the run. The orchestrator accepted this
    on issue #771. For the same reason, **a `--commission --out` run under a umask that leaves the
    directories it makes unreadable** (`umask 0477`; exit 0 before) is now `write-failed` at
    `outputs`: "it was made but could not be opened (permission denied), and is removed; nothing
    is written there". A directory made and not opened is removed again (it is empty), where the
    first round of GitHub #777 said "it could not be created" and left it. A descriptor limit is
    named "too many open files" in every refusal (it read "uncategorized error"). Also changed: a `--commission --out DIR` just under the
    platform's path limit now has its curves written (each name is relative to its directory's
    handle), where the longer names under it were `write-failed` (ENAMETOOLONG);
    `commission_out_guards.rs`'s path-limit sweep now pins that. No other code, message or exit
    status moves, and no transcript or golden is re-blessed.
  - **Evidence.** Adversary tests try every schedule of the swap between the code's own calls,
    each with the path-based code that came before as a control that some schedule must beat:
    the writer (`atomic_write_tests.rs`: the parent swapped for a link, the write succeeding and
    the rename failing), `--commission --out` (`commission_out_tests.rs`: `outputs` and `DIR`
    itself swapped), the document and a named file (`contained_tests.rs`: no schedule pairs the
    document with another folder's file, and the canonicalization limit above), and `fmt
    --write` (`fmt_tests.rs`: a link and a wider-mode file swapped in). Typed refusals with the
    tree left as it was: a read-only directory, every temporary name taken, a `DIR` removed
    during the run, a directory made then replaced by a non-empty one, a directory owned by
    another user, the entry changed after it was read. `tests/directory_handle_races.rs` races
    each of the three through the binary and swaps a named pipe in for a document and for `fmt
    --write`'s file under a hang guard. A test that needs an atomic exchange **fails** on a file
    system without one unless `OCE_TESTS_ALLOW_NO_EXCHANGE=1` is set, when it skips with a note,
    so a missing exchange never passes for a race that ran (CI's ext4 and APFS have it).
    `tests/trailing_slashes.rs` pins `SPEC/`, `VECTORS/`, `fmt --write FILE/` and `-o OUT/`
    (`not a directory`, nothing read through or written); `tests/commission_out_limits.rs` a
    umask and a descriptor-limit sweep. Of 24 mutants of the change (23 single, one pair), 21 are
    killed; the three that survive alone each have a stated cover: the last entry's
    `O_NOFOLLOW` and its identity check each cover the other (the pair is killed), and the
    temporary file's `O_NOFOLLOW` is covered by `O_EXCL` (it never follows a link at the name).
    Follow-ups: #780 (the `fmt --write` window), #781 (inputs still opened by path without
    `O_NONBLOCK`; setuid and sticky bits on a rewrite), #782 (unit-test scratch left on a
    failure). Windows keeps the path-based reads and writes and says so (the CLI
    README, "Writing a file" and "Reading a file a document names"); it type-checks
    (`--target x86_64-pc-windows-msvc --all-targets`) and is untested.

- **`oce import` names an enumeration through the engine's own lookup, and reads one typed in the
  S231 namespace** (GitHub #779, issue #762). The importer resolves a member path and an
  `isOfDataType` through `oce_api::enumeration_by_path` and `enumeration_by_iri`, so it accepts
  exactly the canonical paths the engine accepts: an enumeration declared
  `S231:Buildings.Controls.OBC.CDL.Types.ZeroTime` (CXF-Core's `EnumerationType`), refused as
  `unknown-datatype` before, now reads as the engine reads it. A test holds the two readers to one
  verdict over a generated set of contexts and spellings; the two differences left are general
  (an untyped root parameter, #778; an expression on a block parameter) and listed in
  `docs/design/importer.md`. `MatrixGain`'s `nin`/`nout` are `unknown-parameter` at stage 1, as in
  the engine, and what `oce emit` writes for a `MatrixGain` loads.
- **No `oce` verb writes through a symbolic link at its target, and a file a document names is
  opened component by component without following one** (GitHub #764, issue #758; ruled by the
  owner on 2026-11-22). **Breaking, in place**, for a symlinked output: `oce verify VECTORS --out
  DIR` followed a link at `DIR/receipt.json` and overwrote the file it named, wherever it was,
  and `emit -o`, `import -o` and `fmt --write` followed a link at their target by contract.
  - **One rule for the target of every verb that writes** (`emit -o`, `import -o`, `fmt
    --write`, both forms of `verify --out`): it must be absent or a regular file. A symbolic
    link, dangling or not, a directory, a named pipe, a socket or a device is the new
    `output-not-a-file`, exit 2, decided before anything is read, nothing written. The detail
    names the path as given and the way out: for a path the caller named, the path of the file a
    link names (`-o "$(realpath out)"`; `-o -` is stdout); for `DIR/receipt.json`, a name `oce`
    chooses, remove or replace that entry. `-o /dev/null` (a device) is refused, where until then
    the temporary file could not be created beside it.
  - **Codes that move** (each now `output-not-a-file` unless said): `emit -o` and `import -o`:
    a link to a file, inside or out (exit 0, written through), a link to the input
    (`output-is-input`), a dangling link and a directory (`write-failed`), a named pipe (exit 0,
    replaced by a regular file). `fmt --write`: a link (exit 0, its file rewritten), a dangling
    link (`not-found`), a directory or a named pipe (`not-a-file`). The vector `--out`'s
    `receipt.json`: a link, to an input or not (exit 0, written through), a dangling link and a
    directory (`write-failed`), a named pipe (exit 0, replaced); a hard link to an input or an
    input at that path (exit 0, the input replaced) is now `output-is-input`. `--commission
    --out`'s `receipt.json`: a link, dangling or not, a directory and a named pipe
    (`write-failed`), a link to an input (`output-is-input`). Unchanged: a regular
    `receipt.json` (replaced by the vector form, `write-failed` for `--commission`), an existing
    `outputs/` (`write-failed`), a hard link to an input for emit, import and `--commission`
    (`output-is-input`).
  - **One writer.** The link-following atomic writer is gone; every write renames a fresh
    temporary file over the target's own directory entry, so a link planted after the check is
    replaced, its target untouched. Only an existing regular file lends its permissions. On a
    failure the temporary file is removed by its path, so a parent directory swapped during the
    write can leave one `.oce-tmp` behind.
  - **The vector `--out` refuses to replace what it read** (`output-is-input`, owner ruling): a
    `DIR/receipt.json` that is the vector file, the subject or a mutant, by path, through a link
    the input is named by or (Unix) as a hard link, after the reads and before the run. Until now
    `oce verify out/receipt.json ... --out out` replaced the vector set with its receipt, exit 0.
    It still replaces a regular `receipt.json` (owner ruling). An empty `--out` is now refused as
    `--commission` refuses it (`write-failed`, a missing directory), before anything is read;
    the vector form wrote `./receipt.json`.
  - **Reads held inside the document's directory** (mutants, a spec's CXF, mapping and trend
    files): on Unix each component below the directory is opened with `openat` and
    `O_DIRECTORY | O_NOFOLLOW`, the last entry checked from its directory's handle and opened with
    `O_NOFOLLOW | O_NONBLOCK` (cleared on the handle returned), so an intermediate directory
    swapped for a link or a named pipe after the canonicalization is refused (`read-failed`), not
    followed or waited on. Issue #758's harness swapped one 1,000,000 times: GitHub #757's
    path-based checks read outside 135 times on macOS and 168,695 times on Linux, these opens
    never; 3,000 binary runs on macOS read outside 141 times before and never after. `oce-cli`
    gains the workspace's `rustix` as a Unix dependency beside `clap` and `serde_json` (owner
    ruling; already in the lock, so only `oce-cli`'s entry in `Cargo.lock` moves); the crate stays
    `forbid(unsafe_code)`. Windows has less, untested there: the entry is checked and the file
    opened by path, and nothing ties the handle to the entry checked (std has no stable file
    index).
  - **What stayed open (issue #771, since closed by GitHub #777):** the directories `verify
    --commission --out` creates under `DIR` (`outputs/`, `outputs/<k>/`) were reached by path, so
    whoever could change `DIR` during the run could redirect the curve files (the review
    reproduced it 50 times in 50); a document was read by path before its directory was resolved;
    `fmt --write` read its input by path after the target check. Each predates this change.
  - **Evidence.** `tests/output_targets.rs` holds all five writers to every kind of target with
    every entry unchanged after a refusal, the way out each names, and an empty `--out`;
    `src/commands/contained_tests.rs` tries every schedule of swaps between two of the reader's
    calls (the directory itself, a directory one and two levels down, the last entry) and
    requires the path-based control to be beaten and the walk never, swaps a named pipe in for a
    directory and for the last entry under a hang guard, and checks the handle returned blocks;
    `tests/read_containment_race.rs` races the swap through the binary (both skip with a note on
    a file system with no atomic exchange); `commission_reads.rs` and `verify_mutant_paths.rs`
    read through a document directory that is a link. Of 22 mutants of the change, 20 are killed;
    the last open's `O_NOFOLLOW` and its identity check each survive alone because each covers
    the other, and together they are killed. The path-limit sweep in
    `tests/commission_out_guards.rs` now removes its long directories (they kept `git worktree
    remove` from removing a worktree), and the test scratch clear fails loudly.
  - **Transcripts and vocabulary.** `oce vocab` lists `output-not-a-file` and widens
    `output-is-input` and `write-failed`; `help_emit`, `help_import`, `help_fmt`, `help_verify`,
    `vocab_text` and `vocab_json` move with the text. The CLI README has the rule ("Writing a
    file", "Reading a file a document names") and the measured table.

- **The OBC §12.6 Building 33 worked example runs, on a `CoolingCoilValve` authored from the
  vendored model, not vendored, and its verdict is `fail`** (GitHub #765, issue #755; design
  note `docs/design/commissioning.md`, "As landed: the worked example"). Upstream's translation
  does not load (#760), so by the owner's ruling the sequence is transcribed by hand from the
  vendored `.mo` into the oce text form and emitted with `oce emit`
  (`crates/leverage/oce-verify/tests/fixtures/commissioning/building33/`, with a line-by-line
  table of what was transcribed and dropped). Every verdict is about that transcription, not
  about upstream's translation.
  - **The verdict**, recorded on the first run and not tuned (`atolx` 1 s and `rtoly` 0.01 from
    §12.6's Fig. 12.12 caption; `atoly` 0, `rtolx` 0 and the 5 s grid the design note's): one day of
    the six vendored trends at 5 s, `yCooVal` `fail`, worst exceedance 0.0209 at 65,965 s,
    4,085 s outside the 1 s by 0.01 funnel between 61,770 and 67,755 s, inside it the rest of the
    day. The receipt is a golden, and `oce verify --commission spec.json --data trended` prints it
    byte for byte. OBC's Fig. 12.12 for the example, as we read the published SVG, shows its
    error in the same afternoon (about 62,000 to 68,000 s, up to about 0.02); its text says only
    "good agreement". The receipt's `frames` count the whole replay to 493,800 s, not the day
    (#769).
  - **The transcription, checked from outside it:** its parameters, connectors, blocks and 21
    connections against what `derive_declarations.py` reads from the `.mo`; its valve signal bit
    for bit against `derive_valve.py`, derived from the `.mo` and the CDL block sources, over 74
    frames that take every branch the valve signal can show, in the engine's discrete time (a
    reset shows at the next frame, #768), the PI's lower saturation and its anti-windup included;
    eleven mutants, all caught by that derivation (the day's receipt alone catches five; the
    line's upper clamp cannot show in the valve signal and only the structural check sees it);
    and OpenModelica 1.25.1 running upstream's own verification model over
    the day, which the engine stays within 0.0034 of, and which leaves the funnel over the same
    stretch (`openmodelica/run_openmodelica.sh`, its output checked in).
  - **The rulings it carries:** `uFanFee` mapped with no unit on either side (the raw percent
    reaches the port; a unit on one side is refused, pinned by a test); `TOutDelta` as upstream
    writes it (a 2 degF difference converted as an absolute temperature, so the cut-off never
    turns off; on this day a corrected one changes no figure).
  - **The funnel differential's Building 33 day** (decision 13): `funnel/recorded/building_33_day/`,
    the run's two series, captured by the pinned pyfunnel; the run's five curves print as its
    files byte for byte. `capture.py` reads the new `recorded/` set; the re-run rewrote the other
    66 cases unchanged.
  - **Docs:** `docs/verification-evidence.md` gains the day's verdict and what it does and does
    not show; the root `README.md` M3 row; `docs/cdl-coverage.md` now says 7 of the 44 G36
    translations load (#633, measured there), where it said none did; the entry of GitHub #761 below gives the
    trends' real span, where it said three days (the vendored README's wording waits for the
    next pin-path change, #763). Follow-ups filed from the review: #767 (`Line`'s `x2 > x1`
    warning), #768 (`PIDWithReset` reset timing), #769 (frame counts by window), #770 (reference
    outputs pinned to their inputs by digest).

- **`oce verify --commission <SPEC>` runs one reference of a commissioning spec from the command
  line** (GitHub #757, issue #664; design note `docs/design/commissioning.md`, "CLI",
  decisions 21 and 33 to 37, "As landed: the verb"). Flags: `--reference <N>` (needed when the
  spec has several references, else `reference-required`, listing each), `--out <DIR>`,
  `--bounds` (with `--out`), `--data trended|synthetic`, `--deny-warnings`, `--timings`; the
  vector flags are usage errors beside `--commission`, and the commissioning flags without it.
  - **Reads.** The spec, then the reference's CXF, mapping file and trend sources, each resolved
    inside the spec's directory (a link out is the new `file-outside-directory`) and bounded from
    its metadata before a byte is read, under the library's own limits: the spec and the mapping
    4 MiB, the CXF 8 MiB, a source 1 GiB (`input-too-large`), the mapping and the sources together
    1 GiB (`source-refused`, cause `too-many-total-bytes`). A reference with no `cxf`, `window` or
    `sampling` is refused by the library before any other file is read.
  - **Output.** Stdout is the library's receipt, byte for byte (exit 0 pass, 1 `fail` or
    `no_data`), or the report with the refusal under its own code (exit 2). With `--out`:
    `DIR/outputs/<k>/errors.csv` for every compared output (`x,y`, `%.16g`; `nan` at an uncovered
    instant, `inf` for a non-finite engine sample), under `--bounds` pyfunnel's four bound files
    where an envelope was built, then `DIR/receipt.json`, each atomically; the report lists every
    output's files under `curves`. `DIR` must exist, an existing `DIR/outputs` is `write-failed`,
    a `DIR/receipt.json` that is an input is `output-is-input` and any other entry there (a link
    included) is `write-failed`, all before the run; no file is written through a link, every file
    is created owner-only, and a write that fails part-way lists what it wrote under `curves`. A
    link swapped in at a file the reference names is refused (`read-failed`); the vector
    `--out`'s link-following and the intermediate-directory race are issue #758.
  - **Vocabulary.** `oce vocab` lists the spec reader's codes (`spec_codes`) and, as causes, the
    source reader's, the unit table's and the engine refusal classes (`source_codes`,
    `unit_codes`, `frame_refusal_codes`), each pinned to `oce-verify`'s list. `verify` prints two
    usage lines, one per form. `help_verify`, `help_oce`, `usage_no_arguments` and the two `vocab`
    transcripts move with the text; no vector run's transcript or receipt moves. The mutant reader's path rule is now shared
    (`commands/contained.rs`), its refusals unchanged.
  - **Evidence.** Transcripts per verdict and refusal class, the three verdicts' stdout equal to
    `oce-verify`'s golden receipts, every `errors.csv` equal to the library's golden columns and
    to `derive_run.py`'s derivation, seeded hostile bytes through the binary. The Building 33
    worked example moved to issue #755, which waits on #661.

- **`oce-verify` reads tolerance windows and issues the tolerance receipt** (GitHub #741, issue
  #684; design note `docs/design/vectors.md`, decisions 38 to 50, "The tolerance build's
  readings"). **Breaking, in place:** `oce/vectors/v1` gains four keys and `oce/receipt/v1` a
  mode, both at revision 1 (standing rule 9); the workspace is already at 0.6.0 (GitHub #720), so
  nothing is bumped. A 0.5.0 reader refuses a file using the keys as `unknown-key`.
  - **`oce/vectors/v1`.** A window carries exactly one of `equals` or the pair `within` (the six
    tolerance names, at least one, each finite and not negative, `ltolx` at most 1) and `of` (a
    number, or a step list from the window's `from_s` to no later than its `to_s`); `when`, 1 to
    16 names of Boolean inputs or outputs, goes with either; the set's optional `envelope` is
    `funnel` (the default) or `aligned-grid`. A boolean in `of` is `wrong-type` and an integer
    token past ±2^53 in a tolerance or an `of` value is `integer-out-of-range` (readings of
    decision 39 and of the time rule). The canonical form writes the names the file wrote,
    sorted; an absent name or envelope stays absent. The schema is regenerated with
    `ToleranceWindow`, `Within`, `Of` and `OfStep`.
  - **The run.** A tolerance window is judged on its ticks under the set's envelope, around its
    expectation: masked ticks zeroed in both series, an out-of-range output (NaN, infinity, past
    2^1000) failing its instant with the exceedance positive infinity, a self-enclosure call
    first (its expectation against itself: `compare-refused` with the cause
    `reference-outside-envelope`, `non-finite-envelope` or the port's code), then the judgement.
    A `when` masks either window form; masked ticks count as `masked`, never `checked`. A
    scenario whose `when` names an input keeps the inputs in its trace. The zero fill of a masked
    tick stays, by owner ruling (2026-11-21): it shapes the band beside it under an `x`
    tolerance or `rtoly`, as two pinned cases show; issue #745 revisits it.
  - **`oce/receipt/v1`.** `ComparisonMode::Tolerance`; `Comparison { mode, envelope }` writes
    `{ "mode": "tolerance", "envelope", "envelope_version" }` when a window of the set uses
    `within` (`funnel@a12fa96` or `aligned-grid@1`), and `{ "mode": "exact" }` otherwise; the body's
    `funnel_reference` (`expectation`) under the tolerance mode; the `tolerance-exceeded` failure
    record with `expected`, `actual` and `exceedance`, also as a caught mutant's `failure`.
  - **Codes.** Load: `unknown-envelope`, `invalid-tolerance`, `of-not-from-window-start`,
    `of-step-after-window`, `when-empty`, `too-many-when-signals`. Bind: `when-unknown`,
    `when-ambiguous`, `when-not-boolean`, `tolerance-on-discrete-output`, `too-many-points`
    (each window against the point cap of the set's envelope, after the instant budget, and, by
    owner ruling, an `aligned-grid` set's windows' ticks squared times one plus the mutants
    against the new `VerifyLimits::max_total_aligned_grid_work`, 2^32). Run:
    `compare-refused`, its cause from `COMPARE_REFUSAL_CAUSES`. `VerifyLimits` gains
    `max_when_signals` (16) and `compare` (`CompareLimits`), both lower-only. `oce vocab` lists the
    twelve; its `unknown-key` meaning no longer names `within` and `when`.
  - **API.** `Window::equals` is an `Option`; `Window::within` (`Within`, `OfStep`) and
    `Window::when`; `VectorSet::envelope`, `written_envelope`, `uses_tolerance`; `Comparison`
    with private fields, built by `exact` and `tolerance`, read by `mode`, `envelope` and
    `envelope_version`; `Receipt::funnel_reference`, read off the header.
  - **What moved.** No receipt of a set without a tolerance window, and no `spec_id` of a set
    without the keys, changes a byte; nothing is re-blessed but the schema and `oce vocab`'s two
    transcripts. New goldens: four tolerance receipts (pass, failure, masked under
    `aligned-grid`, all-masked `no_data`), each `receipt_id` also derived by
    `tests/fixtures/derive_canonical.py --receipt`, and the canonical form of a set with every new
    key. The port's tick-grid measurement holds on the 21 windows of the two in-repo rules
    (`tests/tolerance_in_repo_rules.rs`).

- **`oce-replay`'s `CsvSource` trims the spaces and tabs around a csv cell and a header name, so
  the commissioning trend reader reads OBC §12.7.3's padded files as printed** (GitHub #739,
  issue #733; replay note, "As built"; commissioning note, "As landed: the trend sources",
  ruling 5).
  - **The rule.** `CsvSource` trims ASCII spaces and tabs, and only those two bytes, around every
    cell and header name `csv-core` reads unquoted, before the missing-token comparison, the
    parse and the header match. A no-break space, a zero-width space, a byte-order mark, a
    vertical tab and a form feed stay part of the cell. A quoted cell is kept as `csv-core`
    unquotes it (`" a "` is ` a `); a byte outside the quotes is outside RFC 4180 and is kept as
    `csv-core` reads it (`"1" ` is `1 `, ` "1"` is `"1"`), so its parse refuses it.
    `max_cell_bytes` counts a cell before it is trimmed, padding included.
  - **Breaking in place, for padded input only.** Unpadded input reads bit for bit as before, and
    no golden moves. A padded unquoted cell, which was `BadCell` (a padded instant `BadInstant`),
    reads as its trimmed text; a cell of padding alone or a padded token (` NA `) is missing (a
    time `MissingTime`), where it was `BadCell`. A padded header name matches the name a caller
    asks for, and a caller name written with the padding (`" uHea"`), which matched, is now
    `MissingColumn`; two names equal once trimmed are `DuplicateColumn`; `ignored_columns`, and
    so a trace's ignored columns and canonical bytes, list trimmed names. A missing token whose
    first or last byte is a space or a tab, which matched its padded cell, is refused at
    construction as the new `SourceError::PaddedMissingToken`: compared with trimmed cells it
    could never match, and its sentinel (`-9999 ` on a Real, ` 1` on a Boolean, `0 ` on a time)
    would have read as a value. It is refused, not trimmed, so an unpadded `-9999` cell under the
    token `-9999 ` is not turned into a missing one.
  - **`oce-verify`.** OBC §12.7.3's `reference_input.csv`, added verbatim as a fixture, reads as
    an input source and as a `controllerOutput`, and its `indicator.csv` as an indicator source.
    A mapping device name written with the padding (`" uHea"`) is now `column-missing` or
    `unmapped-point`. A `controllerOutput`'s first header, which the reader takes from the bytes
    before replay confirms it, is trimmed as replay trims.
  - **Evidence.** Padded and unpadded twins of the §12.7.3 file; every edge of the rule (tabs,
    padding alone, quoted padding, padding outside quotes, the five whitespace bytes that are not
    padding, padded headers and duplicates, a tab-separated file); the cell cap one byte either
    side of its edge with padding, at a lowered cap and at 256; a corpus read whole and split into
    pieces of 1 to 9 bytes; 4,000 seeded arbitrary inputs that never panic and read the same split
    five ways; 500 seeded files whose cells an independent model writes, read back as the model
    says; hand mutants, every one caught.

- **`oce-replay`'s `CsvSource` hands a column over as text, so a commissioning `bool` cell reads
  `active` and `inactive`** (GitHub #739, issue #728; commissioning note, "Point mapping" and
  "As landed: the trend sources", ruling 1).
  - **Replay.** `CsvFormat::text_columns` (a new public field; `CsvFormat::seconds` leaves it
    empty) names header columns whose cells `CsvSource::text_cells()` hands over unparsed after
    each row, one `Option<&str>` per name in order, under the same caps, padding rule and missing
    rule. A text column is resolved once (`MissingColumn` after the time and the mapped columns),
    checked as UTF-8 after a row's time and mapped cells (`NotUtf8`), and is never an input
    slot, so it stays among the ignored columns and a replay trace is the same byte for byte with
    or without it. Replay gives no spelling a meaning; reading a row of text cells allocates
    nothing once the buffers have grown.
  - **`oce-verify`.** A `csv` file's `bool` device column is one of the text columns, read by
    `boolean_from_text`: `true`, `false`, `active`, `inactive`, `1` and `0` read (as 0 and 1 into
    a CDL `int`), and every other text (`0.5`, `True`, `yes`) is `cell-refused` caused by
    `not-boolean-text`, where it was `bad-cell` (breaking in place). With several faulty cells
    in one row the first refusal reported may now be another column, because replay parses the
    Real columns before this crate reads the `bool` text cells: a Real cell that does not parse
    after a bad `bool` cell is now `bad-cell` on the Real column, and a Real cell refused after
    the parse (an infinity) before a bad `bool` cell is now `non-finite-number` on the Real
    column, where both were `bad-cell` on the `bool` column; a bad `bool` cell before a Real
    cell refused after the parse is still the `bool` column, now `cell-refused`. The
    `expect(dead_code)` on `boolean_from_text` and `NotBooleanText` is gone. The merged-inputs and `controllerOutput`
    goldens and the independent oracle are unchanged.
  - **Evidence.** The six spellings, refusals with file, row and column, a `bool` column into a
    CDL `int`, the missing rule with and without tokens, the order of refusals, the cell cap, the
    state before the first row and after the last and after an error, an allocation count, a
    trace compared with and without a text column; hand mutants, every one caught.

- **A doubled byte-order mark reads one way whatever a reader returns per call** (GitHub #739).
  `CsvSource`'s first fill reads seven bytes, or all there are, so `csv-core`, which strips a
  second mark from its first input of three bytes or more, is handed the same first input from
  every reader. Before, a reader of one byte per call kept the second mark as a cell's bytes
  while a whole slice had it stripped; issue #733's split-independence test found it. Under a
  `max_source_bytes` below seven an over-cap input is now refused at construction. Which refusal
  an over-cap input gets first still depends on how far ahead the reader's calls buffered; it is
  refused either way. The formats `oce/vectors/v1` and `oce/receipt/v1` and replay's trace bytes
  are unchanged by all three entries.

- **`oce diff` prints the structural diff of two sequences or two CXF documents** (GitHub
  #738, issues #668, #725; design note `docs/design/diff.md`, "CLI", decisions 1, 10 and 16,
  part 4 of 4). `oce diff <base> <head> [--from cxf|text|wire] [--no-renames] [--format
  json|markdown]`, in `oce-cli` over `oce-diff` (a new leverage-to-leverage edge; `Cargo.lock`
  moves by that one line).
  - **Inputs.** Both sides are one form: `--from`, else each name by `oce id`'s rule (CXF for
    `.jsonld` and `.cxf.json`, text for `.oce`, wire for any other `.json`; owner ruling of
    2026-11-21). Two forms are the new tool code `mixed-forms`, `-` on both sides the new
    `stdin-twice`. Each side is read at its form's bound from its metadata (4 MiB authored, 8 MiB
    CXF). Authored sides are parsed and never validated, so an invalid draft is diffed; CXF sides
    are each loaded into a throwaway engine (`not-loadable` with the engine's codes) and compared
    with `diff_topology_with_ids`, whose refusals pass through under their own codes. Every
    refusal about one side carries `at`, `base` or `head`.
  - **Output and exit.** Exit 0 only when the diff is `equal`, 1 for any difference (a
    `reordered`-only or comment-only diff included; `summary.graph_equal` answers "same
    structure"), 2 for every refusal. Stdout is the `oce-report/1` report with the diff under
    `diff`, exactly `Diff::to_json`'s data, or with `--format markdown` the Markdown table, for exit
    0 and 1 alike; `render_text` goes to stderr under `--render`, each line escaped, and there is
    no `--format human` (owner ruling of 2026-11-21). The verb writes no file. The report gains the
    command keys `head`, `form` and `diff`; `oce vocab` gains `diff_codes`
    (`oce_diff::DiffError::CODES`) and the two tool codes; the human rendering places a refusal at
    its side's file.
  - **Evidence.** 31 transcripts (`tests/diff_runs.rs`): an equal pair, each worked example's
    envelope and table in the text form and its envelope as CXF, the stderr rendering, a
    `reordered`-only pair, `--no-renames`, an invalid draft, stdin, every refusal class and two
    usage errors, a refusal of each side rendered at that side's file among them. The oracle
    (`tests/diff_files.rs`) holds the diff each report carries, with the envelope removed, to
    `oce-diff`'s goldens byte for byte, and the table and stderr to its Markdown and text goldens,
    for the text and the CXF form of every worked example; the wire form to the library's diff;
    and each side's bound, `.cxf.json`, determinism, the base read, parsed, loaded and compared
    before the head with each refusal naming its side, and the vocabulary. Hostile bytes on either
    side, in each form and through stdin, are typed refusals about that side; a wire class's
    format and separator characters, which `render_text` leaves as they are, are escaped on
    stderr; and a failed stdout write renders the report, not the diff. Nineteen mutants of the
    verb's logic, all killed (the review's four survivors by the tests of its round). The
    review's four further items are issue #742. The transcripts `help_oce`, `usage_no_arguments`, `vocab_text` and `vocab_json`
    move for the new command and codes, and `id_files`'s pinned fixture count for the three new
    authored inputs.
- **The review follow-ups of the blob comparison** (GitHub #738, issue #725).
  `crates/leverage/README.md` names the CXF adapter and the blob comparison in `oce-diff`'s row.
  A new aligned blob pair whose class tables differ (one class no block uses, after the last; the
  facade's summary reads it and its decoder refuses it as `UnusedClass`) kills the mutant that
  reads a block's class one place off within its table, which every earlier pair, sharing one
  table, let survive. `DiffError::UnexpectedRefusal`'s rustdoc says it exists only because
  `OcError` is `#[non_exhaustive]` and no integration path reaches it. `BlobComparison` stays
  untagged: `oce diff` reads no blob, so whether it gains a `schema` key is left to whoever first
  embeds it. The two slow CXF tests stay whole: in the `ci` profile under the full suite's load
  they took 18.2 s (`cxf_cross_level`, every ordered pair) and 19.0 s (`cxf_corpus`, equal ids)
  locally, and CI's leverage lane ran `oce-diff`'s whole suite in 18.7 s, well under half of the
  120 s termination.
- **`oce-verify` runs a commissioning reference and issues its receipt** (GitHub #744, issues
  #662, #663; design note `docs/design/commissioning.md`, "As landed: the run, the comparison and
  the receipt", parts 5 and 6 of 7). `run_commissioning(spec, reference, inputs, options)` returns
  a `CommissionRun`: the receipt, the trace (inputs retained) and the exceedance columns
  (`OutputCurves`, with the bound curves under `CommissionOptions::bounds`).
  - **Bind**, every refusal before any frame. A reference needs a `sampling` (owner ruling of
    2026-11-21, `sampling-required`; narrowed to `aligned-grid` by #746). Names resolve by replay's rule with no
    prefix on mapping names. Each mapped point's CDL type, `cdl.unit` and unit row are held to
    its port (owner rulings of 2026-11-21): `cdl.unit` must be the port's unit; a quantity
    matches by its local name; a `ThermodynamicTemperature` port takes absolute rows and a
    `TemperatureDifference` port takes difference rows; a port with no quantity takes any (gap
    filed as #743). The compared outputs are those an `expected` source supplies, and the rest
    are listed as unverified. Keys, indicators (at most 64 distinct, `too-many-indicators`) and
    parameters follow; parameters are applied in passes, with the edited `content_id` in the
    body only.
  - **Bounds before the replay**: instants per output under the envelope's cap; the run's
    `instants × (1 + indicators)` at most 16,777,216; the grid envelope's `instants²` at most
    2^32 (`MAX_TOTAL_ALIGNED_GRID_WORK`); the trace's bytes at most `max_trace_bytes`; the
    instants strictly increasing (`replay-failed`, cause `grid-not-increasing`).
  - **Run**: one replay. A frame refused for a missing sample is recorded and its stretch
    uncovered, found in one linear walk. An engine refusal is `frame-refused` or `run-refused`,
    with no receipt.
  - **Compare**: zero-order hold at the grid `start + k * s`, then `stop` when the grid does not
    reach it. Masked and uncovered instants are zeroed in both series before the envelope. A
    Real goes through `funnel` or `aligned-grid` at the instants (`FunnelResult::errors_at_test`,
    `half_width` and `half_height` added); a Boolean or Integer is compared exactly. A
    non-finite or out-of-range engine sample fails its output with no envelope.
  - **The receipt**: `oce/receipt/v1` gains `kind: "commissioning"`
    (`ReceiptKind::Commissioning`, `ReceiptBody::Commissioning(CommissioningBody)`, the note's
    body and output tables) on the header's `tolerance` form GitHub #741 landed. No vector
    receipt byte moved. Record caps are constants (`MAX_*`).
  - **Codes**: `VERIFY_ERROR_CODES` gains `reference-out-of-range`, `reference-incomplete`, `spec-refused`, `unknown-indicator`,
    `indicator-not-boolean`, `duplicate-output`, `frame-refused`, `too-many-sources`,
    `too-many-outputs`, `source-refused`, `unit-refused`, `sampling-required` and
    `too-many-indicators`, and `too-many-points` and `compare-refused` now cover a commissioning
    run too. `UNIT_ERROR_CODES` gains
    `difference-for-absolute` and `port-unit-mismatch`. `oce vocab` lists each (`oce-cli`'s
    `verify_codes.rs` and its two `vocab_*` transcripts).
  - **Evidence**:
    - golden `pass`, `fail` and `no_data` receipts and their columns;
    - an independent `derive_run.py` over a four-output case under each envelope, with an
      off-grid stop and an uncovered stretch, and every golden's `receipt_id`;
    - the funnel's figures derived by hand, and the engine checked against a plain frame loop;
    - chunk-size, file-order and timings determinism, seeded hostile bytes, and a peak-allocation
      test;
    - the M3 gate row: a synthetic trend perturbed by 0.1 K fails with zero tolerances and
      passes within its band (`data: synthetic`).

- **`oce-diff` compares two compiled-schedule blobs as same or different** (GitHub #723, issue
  #667; design note `docs/design/diff.md`, decisions 3 and 15, part 3 of 4).
  `compare_blobs(base, head)` reads each side through `oce_api::inspect_blob`, base first, and
  returns a `BlobComparison`; this crate parses no blob byte and never diffs a blob structurally.
  - **Axes.** `same_bytes`; `content_id`, `same` or `different` when both headers record one and
    `unknown` when either records none; `classes`, the class-table entries that differ by class
    path (`added`, `removed`, `signature-changed`, sorted bytewise, a hash written as `0x` and
    16 hex digits); and `initial_state`, `unknown` unless the block lists align by class at each
    block id, then `same` or `different` by each position's state word count and initial-state
    CRC. New closed `#[non_exhaustive]` types `Equality`, `ClassChange`, `BlobSide`;
    `to_json()` writes the `Diff`'s spelling. Each axis is compared in full whatever the content
    ids say, since a header's id is never recomputed.
  - **Each side's verdict.** `BlobSide` carries the recorded content id and this build's
    `decode_refusal` (the facade's typed `BlobError`, issue #680), written as `accepted`: a blob
    this build refuses to run is still compared, and the comparison says so, so "same" is never
    "runs here". A blob with no summary (empty, truncated or corrupted bytes, another engine
    version's blob, an unregistered class) is the new `DiffError::UnreadableBlob`
    (`unreadable-blob`) with the side and the facade's refusal; `unexpected-refusal` keeps a facade
    error that is not a blob refusal, which `inspect_blob` documents it never returns.
  - **Cost.** Two summaries, each the decoder's building pass, which is not bounded by the blob
    length until GitHub #721 (issue #700); the crate README says to compare untrusted bytes only
    under your own memory limit. The comparison itself is linear, pinned in counted work.
  - **Evidence.** Every ordered pair of the facade's 46 blobs against a second implementation over
    the facade's checked-in summaries; every class hash of an 11-class blob flipped (exactly that
    class `signature-changed`, the side refused with `ClassSignatureMismatch`); a compiled
    authoring pair with a changed `y_start` (`initial_state` and the content id differ, nothing
    else); a cleared content id; empty, truncated, corrupted, unregistered and release-0.4.0 bytes
    on each side, and every truncation and bit flip of one blob, held to the facade's own
    refusal; three golden comparisons; the mirror over every pair. `oce-api` and the blob format
    are untouched, and no blob golden moves.
- **The commissioning verifier's trend sources: the `combiTimeTable` reader and frames at the
  union of times** (GitHub #729, issue #660; commissioning note, "Sources, sampling and time",
  decisions 15, 19, 25, 27, 28 and 42, and the owner's rulings of 2026-11-21). `oce-verify`
  gains `TrendSources::read(spec, reference, &SpecInputs, &TrendLimits)`, which turns the bytes
  of a reference's trend files into the merged inputs (`TrendInputs`, handed to replay as a
  `ColumnarSource` with the spec's origin, `TimeBase::Recorded`, `DuplicateTime::Allow`, the
  run-level `Refuse` and one `HoldLast { max_age }` override per column of a source with
  `hold.maxAge`), the expected and indicator series (`TrendSeries`, finite samples in CDL units
  and types, an indicator keeping its mapped name) and the receipt's `sources`, `mapping` and
  `units.columns` records. `csv` is read by replay's `CsvSource`; `combiTimeTable` by a new
  reader of OBC §12.5.1's `#1` text (C decimal numbers rounded correctly, `#` comments, several
  matrices with `table`), not a `.mo` parser. Input sources merge on the union of their times,
  the `i`-th row of a source at an instant filling the `i`-th frame there, independent of the
  order of files and declarations. A `controllerOutput` with no `expected` is read as OBC
  §12.7.3's csv. Every cell goes through its type rule and the unit table once; an infinity, a
  decreasing time, a `0.5` in a Boolean column, an unknown or one-sided unit pair (before any row
  is read) and two columns naming one device point in a role are typed `SourceError`s
  (`SOURCE_ERROR_CODES`, 39 codes) with file, row and column. Bounded by `TrendLimits`: 256
  sources, 1 GiB of a reference's files together (`too-many-total-bytes`, checked from the
  lengths before any parse), and replay's caps on each file and on the merge, whose columns
  cost frames times columns and are checked against the byte cap before they are allocated.
  OBC §12.7.3's padded example csv files are refused until replay trims cells (#733), and a
  `csv` Boolean reads `true`, `false`, `1` and `0` only until replay hands a text cell over
  (#728). Both were lifted before a release by GitHub #739, the entries above.

- **The commissioning verifier's unit table, `units/v1`, and the discrete type rules of point
  mapping** (GitHub #716, issue #659, closes #714; commissioning note, "Point mapping", decisions
  5, 19 and 24, and the owner's rulings of 2026-11-21). `oce-verify` gains
  `convert_unit(from, to, x)`, which converts a trended reading from its device unit to its CDL
  point's unit by a closed table of thirteen one-way pairs (`degF`, `degC` and `K` as readings;
  `degF_delta` and `degC_delta` to `K` as temperature differences; `kPa`, the conventional
  `inH2O` at 249.08891 Pa and `inH2O_60F` at 248.84 Pa to `Pa`; `cfm` and `L/s` to `m3/s`;
  `percent` and `%` to `1`), each in the note's operation order with one rounding per step,
  spellings compared byte for byte and identical spellings the identity with every bit kept.
  Everything else is a typed `UnitError` (`unknown-pair`, `one-sided`, `empty-unit`, `overflow`,
  `absolute-for-difference`; `UNIT_ERROR_CODES`), never a pass-through; `UNITS_TABLE` is
  `units/v1`. A NaN or an infinity keeps its bits through every pair. A temperature difference
  is its own unit: 2 `degF_delta` is 1.11 K where 2 `degF` is 256.48 K, so OBC Listing 12.2's
  `setAdj` and `heaSetAdj` need `degF_delta`, and the binder (#662) refuses an absolute pair on a
  `TemperatureDifference` port through the check this adds, and a `cdl.unit` other than the
  port's. The note's table is corrected in place: the cfm factor is the exact `0.3048³ / 60`,
  `0.0004719474432`, not the `0.00047194744832` it had written (#714), and `L/s` divides by
  `1000.0`. The type rules (a number is a Boolean only when exactly 0 or 1, a text Boolean in six
  exact spellings, an Integer only when integral and within `i32`, `false` and `true` as 0 and 1,
  `int` to `float` widened exactly, `bool` to `float` refused) are crate-internal until the trend
  sources (#660) call them. The goldens (`tests/fixtures/units/units_v1.txt`, 476 rows) come from
  `derive_units.py`, which shares nothing with the crate, checks each constant against NIST SP 811
  and SP 330's definitions in exact arithmetic and holds each pair to a bound against the exact
  conversion; they are never blessed. No format, receipt, schema or existing golden changes, and
  no run reads a trend yet.

- **`oce-diff` compares two loaded CXF documents** (GitHub #715, issue #666;
  design note `docs/design/diff.md`, part 2 of 4). `diff_topology(base, head, options)` takes the
  facade's `Topology` views of two documents the caller loaded and returns the same `Diff` data
  as the authoring diff, with `source: cxf`; it loads nothing and reads no CXF bytes.
  - **Identity.** A block or boundary is its path with the root prefix (`model_id` and a `.`)
    stripped, the name holding no `#`, `/` or `:`; a block is matched, renamed and rewired as at
    the authoring level, its ports named by index through `oce_api::class_ports`. A path not so
    named is refused with the new typed `DiffError` (`#[non_exhaustive]`, `code()`,
    `DiffError::CODES`): `outside-root`, which also refuses a document the engine exported
    (issue #717 is to make one diffable), and `unresolved-ports` for a block whose ports cannot
    be named. A block with no instance IRI (`b<id>`) is matched
    only by the rename pass and adds the new note `unnamed-blocks`.
  - **Sections.** A changed ground parameter is `reparameterized` on its leaf, so a
    sequence-parameter retune is one entry per leaf it reaches and `parameters_equal` is
    `null`; a one-sided value is `parameter-defaulted` against the
    catalog's literal default; an Integer against the equal Real is a change of value until
    issue #683 (GitHub #720, in this section: no entry since). The interface compares each boundary's type, labels and, for an input, its
    effective bounds. Order is never compared and nothing is `reordered`. A renamed root is a
    `sequence-renamed` metadata entry, the one metadata a topology holds, so `metadata_equal` is
    `false` beside it and `null` otherwise (owner ruling of 2026-11-21); the strict reader takes
    a CXF diff in exactly those shapes.
  - **Content ids.** `diff_topology_with_ids` takes the two documents' content ids beside the
    topologies and gives the same result whatever ids it is given. Equal content ids and equal
    sequence names never coexist with a graph or interface entry: the diff reads only facts
    the id encodes, plus the root. Held over the content-id pin's 47 documents, each with four
    re-spelled copies and a re-rooted copy (which keeps the id under another sequence name):
    every pair within each family of six, and every pair of two families' originals.
  - **Across the levels.** For two authoring models that emit and load, the CXF diff equals the
    authoring diff of the models as loaded, held over every ordered pair of the 42 tracked
    authoring fixtures that load and eleven edits of each; the note's worked examples have
    golden CXF diffs. The cost is pinned in counted work at 16 units per topology element and
    bit. The authoring diff and its goldens are unchanged; `oce-api` and the CLI are untouched.

- **`oce-verify` reads the commissioning test spec and the point mapping** (GitHub #704, issue
  #658). Part 1 of 7 of the commissioning verifier (OBC §12; design note
  `docs/design/commissioning.md`, "Test-spec file" and "Point mapping"): the two files a
  commissioning run reads, as typed values or typed refusals. No engine, no file access, no
  comparison; `oce-cli`, `oce-api` and the vector format are untouched, and no version moves.
  - **`CommissioningSpec`**, `oce/commissioning-spec/v1` (`COMMISSIONING_SPEC_SCHEMA`), a
    strict-JSON superset of OBC §12.7 Listing 12.1: `from_json_bytes` and `from_json_str`. A
    document with no `schema` is an LBL spec and is read as this format; any other tag is
    `unknown-schema`. `//` and `/* */` comments outside strings are removed first, in one pass
    that keeps every other byte in place, so a refusal's line and column are those of the text
    as written; an open `/*` is `unterminated-comment`. Listing 12.1 loads as published, and so
    does a copy with comments added.
  - **Fields.** The LBL fields load unchanged. `generateJson`, `modelJsonDirectory`,
    `runController` and `controller` take any strict JSON value, are never interpreted, and are
    reported by `findings()` and `findings_for(reference)` as `lbl-field-ignored` (`Finding`:
    `code`, `at`), top-level fields sorted by name and then each reference's, whatever the
    file's key order. A `controllerOutput` beside an `expected` is reported the same way.
    Added: `time.origin` (`oce_replay::TimeOrigin`), `ltolx` and `ltoly`, and per reference
    `cxf`, `parameters`, `inputs`, `expected` and `indicatorSources`
    (`TrendSource`: `path`, `format`, `table`, `timeColumn`, `columns`, `hold.maxAge`), `window`,
    `envelope` (read as `oce_verify::Envelope`, the comparison's own type) and
    `funnelReference` (`FunnelReference`, default `engine`). `window` and `cxf` are optional to
    load and required to run, which is bind's refusal (#662).
  - **Keys and precedence.** An `outputs` or `indicators` key is its reference's `sequence`, a
    `.`, and a glob (`*` any run, `?` one character, anchored at both ends, nothing else
    special, matched against the last `.`-segment of an output's canonical path) or an exact
    name (resolved by `oce_replay::resolve_path`). Which override applies never depends on the
    order of the file (owner's ruling, 2026-11-21): an exact key beats a glob field by field;
    two keys of one kind that give one output's field different values are refused,
    `conflicting-override`; the same value, or different fields, combine. Every indicator rule
    that selects an output applies, each name once. The selection (`unmatched-key`,
    `ambiguous-output`, `conflicting-override`, and a work bound checked before anything is
    allocated, `work-limit-exceeded`) is in the crate and private until bind calls it (#662);
    `PartialTolerances::overlaid` and `resolved` (the comparison's `Tolerances`) are public.
  - **The canonical form** (`to_canonical_json`) always carries `schema`, and `spec_id` is
    `spec:fnv1a128:` over it. Every object's keys are sorted, `outputs` and `indicators`
    included, so a tool that reorders a spec changes neither its meaning nor its id.
  - **`PointMapping`**: Listing 12.2's shape, from a file's bytes or inline, names kept as
    written with no sequence prefix, `float`, `int` and `bool`, `duplicate-point` for a name
    twice on one side, and no empty unit.
  - **Bounds and codes.** `SpecLimits` (lowerable, never raised): 4 MiB, 256 parameters per
    reference, 4,096 keys per `outputs`, `indicators` or `columns` map, 2^28 work units per key
    selection; with the strict profile's nesting 8, strings 4,096 bytes and lists 65,536, which
    the design note now records as landed. A load holds at most 32 bytes per document byte.
    `SpecError` and `SpecErrorKind` with 31 kebab-case codes (`SPEC_ERROR_CODES`), the
    strict-JSON ones spelled as the vector reader spells them and the last four found only at
    bind; every sentence is at most 512 bytes of printable ASCII.
  - **Inside the crate.** The strict cursor is generic over the kind it reports
    (`strict::StrictKind`), so the two readers share one profile and each keeps its own codes;
    no vector code, sentence or place moves. The path rule a mutant path is held to is one
    function both readers call.

- **`oce-verify` declares the funnel port's licence in its package metadata** (GitHub #706,
  issue #703). The crate's `license` field is now `(MIT OR Apache-2.0) AND BSD-3-Clause-LBNL`
  and no longer inherits the workspace's `MIT OR Apache-2.0`: `src/funnel/`, the port of LBNL
  funnel that GitHub #687 added, is a derived work under funnel's licence, whose text has shipped
  as `crates/leverage/oce-verify/LICENSE-funnel` since then. `BSD-3-Clause-LBNL` is that
  licence's SPDX identifier: from "Redistribution and use" to the end, `LICENSE-funnel` is the
  SPDX text word for word once case, line breaks and the section numbers are set aside; what
  precedes it is funnel's copyright notice with the U.S. Government rights notice LBNL attaches.
  `deny.toml` allows the identifier through a `[licenses]` exception for the crate `oce-verify`
  only, not in the allow-list, so any other crate that declares it is still refused. No source,
  fixture or licence file changes, `Cargo.lock` is unchanged, and `oce-cli`, which depends on
  `oce-verify`, keeps `MIT OR Apache-2.0` for its own sources; the package policy reads no
  licence and needed nothing. This supersedes the last sentence of the "Licence" item of the
  entry below.

- **Tolerance mode, part 1: the envelope arithmetic, a port of LBNL funnel proven against the
  pinned `pyfunnel`, and the `aligned-grid` envelope beside it** (GitHub #687, issue #655;
  commissioning note, "Envelope", decisions 1, 9, 12, 13 and 22). `oce-verify` gains the
  arithmetic a tolerance comparison is made with, as a library surface. **No format this project
  defines changes:** the vector format, its schema, the receipt and every golden receipt are
  byte-identical, comparison in a run is still exact, `within`, `of` and `when` are still
  `unknown-key`, and no CLI verb reaches the new functions (#656 and #663 do that).
  - **`funnel(reference, test, &Tolerances, &CompareLimits)`** is funnel's C library at commit
    `a12fa96` (`pyfunnel` 2.1.1; `FUNNEL_VERSION` is `"funnel@a12fa96"`), operation for
    operation: rectangle half-sizes by the **maximum** of the absolute, range-relative and local
    terms with the `rtol × magnitude` and `1e-10` fallbacks, `x` normalised by its magnitude
    above `1e-5`, corners chosen by slope signs, loops cut at the intersection of the segments
    around them, both bounds interpolated at the test's instants and held beyond their end, and
    funnel's `equ` (`|a - b| <= 1e-10 × max(1, |a|, |b|)`) wherever it says "equal".
  - **`aligned_grid(...)`** is `oce-conformance`'s `build_bounds` and `compare`, copied (that
    crate is verification-only and never a dependency): summed tolerance terms, a grid of every
    sample and rectangle edge, errors at the bounds' breakpoints as well.
    `ALIGNED_GRID_VERSION` is `"aligned-grid@1"`. `Envelope` names the two, spelled `funnel` and
    `aligned-grid`, and `Envelope::version` gives the matching version string, the one a receipt
    will carry as `envelope_version`.
  - **Types.** `Tolerances` (the six names vectors decision 9 fixes; no default), `Series<'a>`,
    `Curve` (with `to_csv`, pyfunnel's file form), `FunnelResult` (the five curves, `compared`,
    `max_error` and its `x`, `first_error_x`), `CompareLimits` (1,048,576 points for `funnel`,
    32,768 for `aligned-grid`, 2^28 work units of loop removal; lowerable, never raisable) and
    `CompareError` (`#[non_exhaustive]`, ten stable codes in `COMPARE_ERROR_CODES`).
  - **`format_g16`** is C's `printf("%.16g")` as glibc writes it, from the exact decimal
    expansion of the double and this crate's own rounding; no platform `printf` and no
    standard-library float formatting decides a digit.
  - **The proof is a differential fixture**, `crates/leverage/oce-verify/tests/fixtures/funnel/`:
    funnel's own 17 test directories with its licence files, a hostile set of 49, and what
    `pyfunnel==2.1.1` (wheel pinned by SHA-256, run once on x86_64 Linux by the committed capture
    script) made of each. The port's five curves, printed with `format_g16`, equal pyfunnel's
    five files **byte for byte** in all 60 cases pyfunnel writes curves for; the other six
    (upstream's `fail2` and `fail6`, which funnel itself refuses, and four hostile ones) are
    refused by the port at the same end. The claim is textual, because `%.16g` cannot round-trip
    a double, so the port's bits are pinned too (66 hex-bit goldens, `OCE_BLESS_VERIFY`).
    `format_g16` reproduces glibc's `snprintf` on 4,792 captured doubles. `aligned-grid` equals
    goldens taken from `oce-conformance` bit for bit on 59 shared cases. No CI job runs Python or
    reaches the network.
  - **Where the port differs from funnel, funnel defines no result or would hide one.** A
    non-finite sample, a decreasing `x` and a negative tolerance are refused with typed errors.
    A local `x` tolerance above one can make funnel's loop removal read outside its arrays;
    pyfunnel then writes curves computed from what it read, or crashes, and the port returns
    `loop-removal-undefined`. A bound or an error that overflows is `non-finite-envelope`, because
    a NaN bound compares as "inside". Loop removal runs under a work counter, never a clock: the
    C copies both arrays for every loop it removes, the port edits a gap buffer, and a reference
    whose searches are quadratic is refused with `work-limit-exceeded`.
  - **Licence.** `src/funnel/` is a port of funnel's C and a derived work of it; funnel's
    3-clause BSD licence with LBNL's enhancements clause and its copyright notice are reproduced
    verbatim in `crates/leverage/oce-verify/LICENSE-funnel`, named in the module header and in the
    root README's licence section. The crate's `license` field is unchanged (`publish = false`).
  - **What a caller should know.** The work of loop removal grows with the `x` tolerance's width
    in samples (9 units per point at one sample, 123 at 1,000 on a random walk), so a series near
    the point cap under a tolerance thousands of samples wide is refused. On a tick grid from
    `x = 0` a series is inside its own funnel for every `x` tolerance; funnel itself rejects an
    identical series when several samples share an instant and there is no `x` tolerance, and
    when `x` is more than about 1e10 times its step. pyfunnel's own output differs between its
    x86_64 Linux and arm64 macOS libraries in 38 of the fixture's 306 files; the port pins the
    x86_64 Linux result. The grid statements are tests.
  - **Not here:** the Building 33 day of the differential set, captured with the same script in
    #664 once the trends (#661) and an engine series (#663) exist.

- **`oce import` turns a flat CXF document into the authoring form** (GitHub #688, issue #514).
  `oce_author::import_cxf` had no command-line surface, and the library converts its corpus by
  importing each committed rule. `oce import <FILE> [-o <OUT>] [--wire]` prints the sequence as
  canonical text, or the canonical wire form with `--wire`, exit 0; with `-o` it writes the
  document atomically and prints the `oce-report/1` report. `crates/leverage/oce-cli` only;
  `oce-author` and the facade are unchanged. The prototype's v0 graph JSON is not exposed.
  - **One input form, no judgement.** The verb reads CXF only: no `--from`, stdin needs none
    and the file's name is not consulted. It validates nothing, so it never exits 1; a sequence
    it writes may still be one `oce validate` or `oce emit` refuses.
  - **The report** carries `output_form`, and, once the importer accepted the document, its
    `dropped` and `normalised` lists in reading order; with `-o`, `output` and `bytes` once the
    write succeeded. Never `stages`.
  - **Refusals are exit 2.** An `ImportError` is reported under its own code
    (`oce_author::IMPORT_ERROR_CODES`) with its subject as the error's `at`; the tool matches no
    kind. `oce vocab` lists all thirty-one with their meanings as `import_codes` (a new key and
    a new section of the text listing), and its meanings of exit 0 and exit 2 name the verb. An
    over-size input is `input-too-large` (read at 8 MiB, `oce_api::MAX_CXF_BYTES`, from
    metadata before a byte is read), and `unspellable` now also covers a sequence the output
    form cannot spell.
  - **A document is written only if `oce` reads it back.** The output form's reader runs over
    what its writer produced, and anything that does not read back equal to the imported
    sequence is `unspellable`, with nothing written. The wire writer is infallible and the CXF
    importer bounds a document only by its size, so without this a 5,000-byte class path would
    be written into a wire file the wire reader refuses.
  - **An `-o` name that reads as another form is refused** (owner ruling of 2026-11-21): new
    code `output-form-mismatch`, exit 2 before anything is read, nothing written. The form is
    still chosen by `--wire` alone. The name is read by the rule `id` reads a file's name by
    (`id::form_by_name`, now shared; no new copy of the rule, issue #678): `.oce` is text,
    `.json` wire, `.jsonld` and `.cxf.json` CXF. So `-o rule.json` needs `--wire`,
    `--wire -o rule.oce` is refused, a CXF name is refused for either form, and a name that
    gives no form is accepted. With it, a file `import` writes under a form's name is read by
    `validate`, `emit`, `fmt` and `id` by name in the form written.
  - **The round trip, over every CXF fixture tracked under `crates/`.**
    `tests/import_corpus.rs` runs `oce import`, then `oce emit` and `oce id`, over each
    `.jsonld` and `.cxf.json` file and writes one row per document to
    `tests/fixtures/import_corpus.tsv`, a blessed table: a new fixture is classified by one
    `OCE_BLESS_CLI=1` run (owner ruling of 2026-11-21; `third_party/` is not walked, so a pin
    advance does not touch the test). At this change, of 212 documents: 143 are refused under
    a stable code (19 codes occur), and 69 import. Of those, 17 emit to the original's id; 37
    to the id of the original with its root re-stamped (a name prefix such as `g36.source.`,
    the importer note's decision 14), all 31 importable G36 fixtures among them; 1 to the id
    of the original with its Integer literal on a Real parameter written as a Real (issue
    #683, found here; ruled "normalise at load", after which that class goes); 2 load with a
    warning, so `oce emit` answers no, and what the emitter alone writes has the original's
    id; and 12 do not load in an engine and have no id to keep. The importer dropped 397
    properties and normalised 1 over the 69. The test asserts one split by hand, the G36
    catalog's (31 import, 15 refused), and fails on an id difference neither known cause
    explains.
  - **Tests.** `tests/import_refusals.rs` earns each of the 27 importer codes a CXF document
    can earn, from a file and stdin and in both output forms, and names the 4 no run earns
    (the v0 reader's three, and `too-large`, which the bounded read pre-empts).
    `tests/import_files.rs` covers `-o`, the two forms against each other and against
    `import_cxf`, the read-back refusals, the size bound, a Real's bits (`-0.0`, a subnormal)
    through both forms and the Integer-literal case. `tests/output_guards.rs` holds the name
    rule and feeds each written file back through `validate`, `fmt --check`, `emit` and `id`
    by name. `tests/import_runs.rs` pins 21 transcripts (two in-repo fixtures and one refusal
    per construct outside the authoring subset) and `tests/output_guards.rs` 3. Five existing
    transcripts move: `help_oce` and `usage_no_arguments` list the command, `vocab_text` and
    `vocab_json` gain the codes, and `help_emit` names the new `-o` rule.
  - `input::read_named` is the one stdin-or-file bounded read, used by the authored loaders,
    `id` and `import` (it replaces two inline copies).
  - The CLI README has the verb's contract; the root README, the leverage README, the
    architecture page, the importer note ("The `oce import` verb") and the authoring note's
    CLI section name it, and `.agents/project-facts.md` says how a new fixture is classified.
- **`oce emit -o` and `oce import -o` refuse to write over their own input** (GitHub #688;
  owner ruling of 2026-11-21). `oce emit rule.oce -o rule.oce` replaced the authored sequence
  with its CXF, atomically and without a word. An `-o` that is the input file is now
  `output-is-input`, exit 2, decided before anything is read, with nothing written. One file
  is file identity, not spelling: another spelling of the path, a symbolic link to it and, on
  Unix, a hard link to it (one (device, inode), the rule the mutant reader already used, now
  `commands/file_identity.rs` for both). On Windows one file is one canonical path, so a hard
  link is not recognised there. An output that does not exist, a dangling link included, is no
  file. `tests/output_guards.rs` covers both verbs; `oce vocab` lists the code.
- **`oce emit -o` refuses a `.oce` or `.json` output name, and both `-o` guards check stdin**
  (GitHub #712, issue #697). `oce emit e.oce -o y.oce` exited 0 and wrote CXF into `y.oce`,
  which `oce validate y.oce` then failed to read. `emit -o` now refuses, before anything is
  read, a name `id::form_by_name` reads as text or wire, under the existing
  `output-form-mismatch` (exit 2, nothing written); `.jsonld`, `.cxf.json` and a name with no
  known extension are accepted. On Unix `oce import - -o doc < doc` and
  `oce emit - --from text -o doc < doc` are `output-is-input` too: file descriptor 0, when it is
  a regular file, is compared by (device, inode) with the output (safe std, no new
  dependency); on Windows stdin is not checked. A script that wrote `emit -o x.json` must name
  the output `x.cxf.json` (the READMEs' examples did). `oce vocab` and `help_emit` name the new
  rules.
- **The rendering on stderr no longer writes a document's format, control or separator
  characters to the terminal** (GitHub #688). `oce validate` and `oce emit` of a wire file
  quote the file's own strings in a finding (`class-not-found` names the block's `class`), and
  the wire reader refuses only control characters. So a class holding a right-to-left
  override (U+202E), a zero-width space (U+200B) or a line separator (U+2028) reached the
  terminal as it was under `--render`, where it can reorder, hide or split the line a person
  reads. Every Unicode format (`Cf`) or control (`Cc`) character, and U+2028 and U+2029, in a
  rendered line is now written as `\u{…}` with at least four upper-case hexadecimal digits
  (`\u{202E}`), the spelling the engine's messages use, for every command; `import`, which
  quotes a CXF node's `@id`, is covered by the same step. A backslash is written as it is, so
  the rendering does not tell U+202E from the characters `\u{202E}` spelled out: the JSON
  report is the exact form, and it is unchanged. No pinned rendering held such a character,
  so no transcript moves. `tests/rendering.rs` is the regression test over `validate` and
  `emit`; `tests/import_refusals.rs` covers a key and an `@id`.

- **`oce-diff`, a structural diff of two authoring models** (GitHub #692, issue #665). A new
  leverage crate, `crates/leverage/oce-diff` (design note `docs/design/diff.md`, part 1 of 4;
  the CXF adapter, the blob comparison and the `oce diff` verb are #666 to #668). It depends on
  `oce-api` and `oce-author` only, is `publish = false`, and is the workspace's 19th member and
  ninth private one. The facade, `oce-author` and the CLI are unchanged.
  - **`diff(base, head, options) -> Diff`.** Two `oce_author::Sequence` values in, plain serde
    data out, tagged `oce-diff/1`: a summary (`equal`, `graph_equal`, `interface_equal`,
    `parameters_equal`, `metadata_equal`, the block counts), closed-enum notes and four sections,
    each sorted by subject, then kind, then the rest of the entry. Infallible, and it never
    validates: a draft with a dangling connection or a repeated name is diffed as it stands.
    It reads the catalog only for a parameter's literal default and type and loads no engine.
  - **Identity.** The authored block name: the same name and class path is the same block, the
    same name with another class path is `removed` plus `added`, and the blocks left over go
    through the rename pass. `graph_equal` never depends on the pass.
  - **The rename pass.** A candidate pair has the same class and the same assignments bit for
    bit; a pair is accepted when its neighbourhood agrees through the current matching and each
    side has exactly one candidate; `exact` or `high` confidence; at most 8 rounds, 2,048
    unmatched blocks a side and 65,536 gated pairs (`MAX_RENAME_ROUNDS`,
    `MAX_RENAME_CANDIDATES`, `MAX_RENAME_PAIRS`), past which the pass does not run and the diff
    carries `rename-pass-skipped`. A round groups blocks by what they see, so its cost is the
    links at the unmatched blocks, never the number of pairs.
  - **Sections.** Graph: `added`, `removed`, `renamed`, `reparameterized`, `rewired`,
    `reordered`, `parameter-defaulted`, every connection change once, at its target. Parameters:
    `added`, `removed`, `changed`, `type-changed`, `reordered`, each with the assignments it
    `affects`. Interface: `added`, `removed`, `type-changed`, `unit-changed`,
    `quantity-changed`, `display-unit-changed`, `min-changed`, `max-changed`, `reordered`.
    Metadata: `sequence-renamed`, `derived-from-changed`, `semantic-changed`, `comment-changed`,
    `literal-respelled`.
  - **Exact values.** A Real is its shortest round-trip spelling and its bits
    (`{ "real": "0.6", "bits": "0x3fe3333333333333" }`), never a JSON number, so `-0.0` against
    `0.0` and one NaN payload against another are differences.
  - **Renderers.** `render_text` (one line per entry in the text form's syntax) and
    `render_markdown` (a `Change | Subject | Was | Now` table), pure functions of the data.
  - **The summary's flags.** A section flag (`graph_equal`, `parameters_equal`,
    `interface_equal`) is true when its section holds no entry other than `reordered`, as the
    note's decisions 5 and 16 have it: order is not semantic, and a script that wants "same
    structure" reads `graph_equal`. `equal` is true only when every section is empty, so it is
    not the four flags together.
  - **Reading one back is strict.** Closed objects, every key required (`null` for a value that
    may be absent), `schema` exactly `oce-diff/1`, a Real's spelling the spelling of its bits,
    and the summary's flags what the sections give.
  - **Where the note and the code met.** Six things followed from building it and are written
    back to the note under "As landed": a boundary's `min` and `max` have kinds of their own
    (the note predates them, and a bound on an input is inside the canonical content id);
    `renamed` carries the block's assignments and a parameter `changed` its type, because the
    text rendering the note shows needs both; a `reordered` graph entry names its list;
    `derived_from` is `null`, not the word `none`; a comment is carried as the model holds it;
    and the diff reads a parameter's type from the catalog as well as its literal default,
    because an Integer literal against the equal Real is one value (`literal-respelled`) only
    where a Real is expected.
  - **Evidence.** The note's three worked examples and the literal variant as checked-in pairs
    with golden JSON, text and Markdown; their expected entries typed by hand from the note; one
    pair per kind of every section; both caps at their boundaries; every permutation of the
    examples' blocks; a second implementation of the note's rename rules, pair by pair, agreeing
    with the crate's on 135,168 enumerated pairs of small models; a single-field edit of every
    field of the model reported in its section; and the cost at the text form's statement limits
    and at the pair cap held in counted work.

- **`oce id` prints the canonical content id of a CXF or authoring file** (GitHub #673, issue #513).
  The id `Engine::content_id` mints (`oce:canon1:`, GitHub #474) had no command-line surface, and
  the library stamps every card with it and compares the stamp with the tool's output.
  `oce id <FILE> [--from cxf|text|wire] [--namespace <NS>] [--json]` prints the id and one line
  feed on stdout and nothing else, exit 0. `crates/leverage/oce-cli` only; the facade is
  unchanged.
  - **Forms.** `--from` when given (required for stdin); else CXF for a name ending in `.jsonld`
    or `.cxf.json`, text for `.oce`, wire for any other `.json`, as `verify` reads a subject's
    name. A CXF document goes to a fresh engine untouched, read at 8 MiB
    (`oce_api::MAX_CXF_BYTES`). A text or wire file is read at its form's 4 MiB and emitted
    first exactly as `oce emit` would, both validation stages included, so `oce id FILE` is the
    id of what `oce emit FILE` writes.
  - **Refusals are exit 2 with the `oce-report/1` report; the verb never exits 1.** Three codes
    are added to the tool's own, and `oce vocab` lists them: `not-loadable` (the engine refused
    the document, with its codes under `diagnostic_codes`, or the authored file has an error
    finding, with the findings in the report), `namespace-needs-authored` (`--namespace` beside
    a CXF document, which is never rewritten) and `no-content-id` (the facade could not name a
    loaded model; never expected). A malformed `--namespace` is `invalid-namespace`, as for
    `emit`. A namespace never moves the id; one whose IRIs the engine refuses (`#` alone) leaves
    the document with none, `not-loadable`. An emitted document larger than an engine loads is
    `not-loadable` with the `document-too-large` finding `emit` reports. `oce vocab`'s meaning
    of exit 2 names an input with no content id.
  - **`--json`** prints the report in place of the id line, with `content_id` and `form`
    (`stages` too after an authored file's validation). The report schema is still
    `oce-report/1`: one more `command` value and its keys.
  - **Two meanings in `oce vocab` are reworded** to cover the third form: `missing-from` and
    `unknown-form`. Four transcripts move with the verb (`help_oce`, `usage_no_arguments`,
    `vocab_text`, `vocab_json`); 25 are new.
  - **Tests.** `tests/id_files.rs` holds every printed id to `Engine::content_id`: the 47
    documents of the tracked pin file, both in-repo library rules, and each of the six
    `oce-author` text fixtures against its committed CXF and the CXF `oce emit` writes, the two
    that have a wire form against it as well. Over all 38 tracked authored fixtures `oce emit`
    and `oce id` agree, with the counts pinned: 9 clean with equal ids, 14 where `emit` exits 1
    and `id` 2 with the same findings, 13 refused by both under one code, and 2 `.cxf.json`
    files the two verbs read in different forms by their name rules. It covers
    stdin against a file, the name rule, the namespace, both size bounds from metadata and on
    stdin, and hostile CXF. `tests/id_runs.rs` pins one transcript per input form and refusal.
  - The CLI README has the verb's contract; the root README, the leverage README, the
    architecture page and the content-id and authoring notes name it.
- **A wire refusal names itself: `WireError::code()` and `WireError::location()`** (GitHub #654,
  issue #495). `oce-author`'s wire reader was the one layer whose refusals a host had to name
  by hand. `oce-cli` held the sixteen codes in a table of its own and matched the variants of
  `WireError` to pick one, with a `wire-refused` fallback behind the wildcard arm that a
  `#[non_exhaustive]` enum forces on another crate. A variant added in `oce-author` would have
  compiled and been reported as `wire-refused`.
  - `WireError::code(&self) -> &'static str` returns one of the sixteen codes in the new
    `oce_author::WIRE_CODES`, one per variant in declaration order: `not-utf8`,
    `byte-order-mark`, `input-too-large`, `nesting-too-deep`, `list-too-long`,
    `string-too-long`, `duplicate-key`, `non-finite-number`, `integer-out-of-range`,
    `control-character`, `unknown-key`, `missing-key`, `wrong-type`, `json-syntax`,
    `bound-list-too-long`, `malformed-connection`. They are the strings the CLI already
    reported.
  - `WireError::location(&self) -> Option<Location>` returns the line and column a refusal
    carries. `not-utf8`, `byte-order-mark`, `input-too-large` and `malformed-connection` have
    none. The CLI derived this from the variants too, behind the same wildcard arm.
  - An in-crate test pins the list against a match with no wildcard arm, so a variant without
    a code does not compile and one without a row in the pinned list fails.
    `tests/wire_codes.rs` produces every code from a document.
  - `oce-cli` reports `code()` and `location()` and matches no variant. Its sixteen `WIRE_*`
    constants, `input::wire_code` and the `wire-refused` code are gone; the meanings `oce vocab`
    prints stay there, held to `WIRE_CODES` in order.
  - Two CLI transcripts move, `vocab_text` and `vocab_json`: each loses the `wire-refused` row.
    No run could produce that code, since every variant had its own. No other transcript
    moves. A new test in `hostile_inputs.rs` holds the code, detail and span the tool prints
    for one document per code to the literals it printed before this change, and passes
    against the previous source as well.
  - The `oce-author` README lists the codes; the CLI README points there.
- **The importer's refusal of a giant list is pinned in allocations, not in elapsed time** (GitHub
  #601, issue #578). `import_hostile.rs` asserted a 60 s ceiling over two refusals: 100,000
  references to nodes that do not exist (`unresolved-reference`) and a 1,000,000-element array
  value declared `(2)` (`array-shape`). `TESTING.md` rules out wall-clock assertions, and that
  ceiling would not have noticed the importer becoming a hundred times slower. Both refusals
  move to `tests/import_cost.rs`. It is a test binary of its own, because `allocation-counter`,
  now an `oce-author` dev-dependency at the version the workspace already locks, links a
  counting global allocator. Each refusal is measured at its size and at a sixteenth of it, with
  the exact refusal asserted.
  - **The reference list** costs at most three allocations per reference, which is what parsing
    each `{"@id": …}` object costs, plus a fixed 1,024. Its peak memory is at most 24 bytes per
    document byte and grows linearly between the sizes.
  - **The array** is refused within 512 allocations at either size, so it is refused on its
    length before any element becomes an assignment.

  Two mutations fail their tests: copying each reference before the refusal, and naming each
  element before the shape check. Not covered: work that allocates nothing, such as a scan of the
  node index for each lookup, or that allocates once, such as converting every array element into
  one buffer sized up front. A `serde_json` feature turned on anywhere in the workspace
  (`preserve_order`, `arbitrary_precision`) would also move the counts, and the test says so. No
  `oce-author` test reads the clock any more.
- **A finding is placed on the statement it is about, even when its subject names several**
  (GitHub #616, issue #585). `SourceMap::apply` resolved a finding's subject to every statement
  it names and took the first, with the fixed header subjects `sequence` and `derived_from` ahead
  of the declarations; only `duplicate-name` and `duplicate-parameter` were sent on to the
  repeat. So `in derived_from : Real @min 2 @max 1` on line 4 had its `invalid-name` and
  `crossed-bounds` placed at 2:14, the `none` operand, and `in sequence : Real` its
  `invalid-name` at the sequence name. With a repeated name, every other finding about a repeat
  was placed on the first declaration, and a repeat of a header word one declaration early.
  `oce validate`, `oce emit` and `oce verify --subject` place through the same map. Every
  `Finding` now carries, in a crate-private field, the position in the model the validator
  reported it at, and the map is keyed by subject and position. A finding whose subject a caller
  rewrote is placed on that subject's statement only when the subject names exactly one; when it
  names several it keeps `None` rather than a guess among them, and one the text does not name
  still keeps `None`. `Finding`'s `Debug` output shows the field, and two findings at different
  positions are no longer equal, though they print and serialise alike (its rustdoc says so).
  Three CLI transcripts move, one span each: the second `block lim` of `stage_one.oce` is the
  one whose class is not found, so `validate_text_findings`, `validate_render_always` and
  `emit_stage_one_refusal` now place that `class-not-found` at 9:7, not 8:7. Placing the
  findings costs n·log n comparisons for a name repeated n times, each
  repeat now its own key: 193,195 and 4,039,343 at 4,096 and 65,536 blocks, against 24,570 and
  393,210 before, and within the bound `counted_tests.rs` holds. Every other count there is
  unchanged. Two tests from the same review are tightened. `oce verify --subject` joins
  `validate`, `emit` and `fmt` in the earlier-spelling refusal loop of `hostile_inputs.rs`, and
  each command's text refusal is pinned at 2:1. The `extends` test in `wire_refusals.rs` now
  pins where each of its three refusals stops.
- **A receipt's `engine_version` is the engine version its build's blobs and snapshots record**
  (GitHub #621, issue #593). `oce-verify` filled the field from
  `CompatibilityDescriptor::oce_api_version()`, the facade's Cargo version, which keeps a
  pre-release suffix. A compiled-schedule blob and a state snapshot carry
  `oce_api::ENGINE_VERSION`, its major, minor and patch only. So a `0.6.0-rc.1` build would
  have issued receipts saying `0.6.0-rc.1` beside blobs saying `0.6.0`. The field is now
  `ENGINE_VERSION` spelled `major.minor.patch`: one meaning for one name. This follows the
  owner's ruling of 2026-11-12, which amends the vectors note's decision 33 and its
  receipt-table row. The two sources agree at every version without a suffix, so nothing
  written by 0.5.0 changes bytes or meaning. The ruling bumps no version, no golden receipt
  moves, and no `verify_*` CLI transcript moves; both bless switches leave the tree unchanged.
  From now on, a version change of the pre-release suffix alone moves no receipt id; the note,
  the README and the rustdoc say so where they said every bump does. The note's "Review
  rulings" section records both rulings.
  - A unit test in `src/bind_tests.rs` pins the spelling over constructed versions: `0.5.0`,
    `0.10.0`, `1.0.0`, `0.0.0` and `u16::MAX` in each field, exact, with no padding and no
    `v`.
  - `receipt_goldens.rs` now reads the encoder version from the header of a blob the same
    build writes for each golden's subject (offset 8, three little-endian `u16`), checks the
    format at offset 4, and requires the receipt to name that version. A receipt filled with
    `0.5.0-rc.1` fails it. At 0.5.0 the old source spells the same string, so this test tells
    the two apart only on a pre-release build.
  - The header test checks the Cargo version's major, minor and patch instead of the
    descriptor's string.
- **An engine finding about an array is placed on the array's first authored element** (GitHub
  #625, issue #617). The emitter writes an array's elements as one node named by the
  template's base (`m.k` for `k = [1.5, 2.5]`). Stage 2 maps an engine subject that names the
  node to the array's first authored element and keeps `m.k` as the subject. The text
  placement indexed only `m.k_1` and `m.k_2`, so such a finding kept no span.
  - The placement now indexes each array's base at that same element: a list's first value,
    or the first element assignment as written, whatever its index (`k_2 = …` before
    `k_1 = …`). A matrix's base is indexed too (`g.K` at `K_1_1`). When the block has an
    assignment named the base itself, stage 2 takes that one, and the base is not indexed at
    an element.
  - Stage 2 and the placement read the base through one helper, `element_base` in
    `validate::catalog`, which replaces the inline template match in `validate::engine`.
  - `SourceMap::locations("m.k")` now returns that element's location, where it returned
    nothing. No other subject's locations change, and no golden or CLI transcript moves.
  - No engine diagnostic reaches an array node after a clean stage 1 today, so the stage-2
    test drives stage 2's own subject mapping with the node's IRI as the emitter writes it.
    Both new tests fail against the previous index.
  - Placing the findings of one block of 65,535 array elements costs 10,559,655 counted
    comparisons, 1,048,571 more than before (one index lookup per element). The case is
    pinned in `counted_tests.rs` at two sizes, within the bound the other shapes keep. Every
    other count there is unchanged.

### Verification

- **`Utilities.OptimalStart` is replayed against the Buildings reference results** (GitHub #832,
  issue #836). Four specializations of `Buildings.Controls.OBC.Utilities.OptimalStart` (heating
  only, cooling only, both, neither), each `OptimalStartCalculation` instance a nested composite
  holding the class's two protected constants, import with checked-in ModelGraph snapshots
  (`oce-cxf`'s `resolve_utilities_optimal_start`, per PR); how they were made, the Buildings pin
  and every difference from the pinned sources are in
  `crates/oce-cxf/tests/fixtures/utilities/README.md`. `oce-conformance`'s
  `utilities_optimal_start_lbnl` (the `conformance` binary, nightly) closes the loop with the
  zone plant of three validation models (`OptimalStartCoolingPositiveStartTime`,
  `OptimalStartCoolingNegativeStartTime`, `OptimalStartHeating`) and compares three signals with
  their Dymola reference results at each model's 101 recorded instants: `optOn` exactly, the
  plant's `TZon` within 5 mK (largest measured difference 3.41 mK) and `tOpt` within 3 s (largest
  measured 2.37 s, from the engine's 1 s frames). `tOpt` updates once a day, at 04:00, and the test
  checks that the engine's moves at no other frame; at the one reference sample that falls on
  that instant (sample 76 of the negative-start trace, which holds the value before the update)
  the engine's value at the frame before or at the instant is accepted, within the same band.
  The two models that start at negative model time are replayed on a frame clock moved forward
  by whole days, because `SampleTrigger` fires no instant before `t = 0` where the pinned
  `SampleTrigger.mo` does (issue #835, to be fixed after `v0.6.0`); every time dependence of those
  models has a one-day period, so the shift leaves the reference trace unchanged. What these traces
  cannot see is listed in `docs/verification-evidence.md` ("OptimalStart against the Buildings
  Dymola reference results"): parameters whose margins they never reach, and `tOpt`'s one value a
  day, which makes each trace's 101 `tOpt` comparisons 8 to 10 independent values.

- **Every registered block class is held to the kind its signature declares, on every output at
  every frame** (GitHub #834, issue #532). `oce-graph` stores whatever variant a block emits and
  load validation checks only a connector's type, so `FrameSlots::output_types()` (GitHub #525)
  and `oce-verify`'s bind-time type check rested on a property nothing tested. `oce-blocks`'
  `src/tests/emitted_output_kinds.rs` builds all 136 classes from the registry's own list (each
  path listed once and resolving through `lookup` to its own entry) at the 2,407 tables
  `emitted_output_tables.rs` derives: their defaults, every point of the mixed-feedthrough grid,
  matrix and table shapes, array members, and the single and pair probes each class's rules admit.
  A pinned list of declared parameters no table binds is empty and fails the suite when one
  appears. It runs each table for 136 frames from three start times over each input kind's edges,
  with the ports on equal, adjacent and spread edges, and then held values. The settled-event `w`
  and `s` are included for the 311 tables whose block declares them. Every emission (2,042,856)
  must be of its port's resolved kind and every declared output written at every frame. Every
  class complies; no block changed. Four deliberate breaks each fail the suite, and each was
  reverted: a `RealToInteger` that emits a Real only for a NaN input; a `Timer` that emits an
  Integer on `passed` once it has passed; a `Divide` that emits an Integer when finite or infinite
  inputs give NaN (`0 / 0`, `inf / -inf`); and a probe filter that admits nothing (111 parameters
  listed). Two synthetic blocks are its standing positive controls. About 0.5 s in debug codegen.
- **`DVG-000008` is resolved against OpenModelica, and `DVG-000013` is registered open**
  (GitHub #821, issue #810). On the pinned Buildings classes, `Latch` and `Toggle`
  with `u = SampleTrigger(2 s)`, `clr = Not(SampleTrigger(2 s))` (`LatchClearPilot`) and with
  `u = Not(SampleTrigger(2 s, shift 0.5))`, `clr = Xor(SampleTrigger(2 s, shift 0.5), a)` (the
  new `ClearRisePilot`, `a` changing inside the sample's event) now equal OpenModelica 1.25.1 at
  every frame; the register keeps the earlier engine tables
  (`*.unstored_clear.engine.csv`). `settled_rule_differential.rs` asserts the acceptance bar
  with no exempt column, and `latch_clear_state.rs` runs both shapes per PR and follows the
  stored bit across snapshots and the blob entry. **Three columns are further from
  OpenModelica than before**, registered as `DVG-000013`, which stays open (owner ruling,
  2026-11-28: merged with it open, not accepted). Two are the order at the instant: the same
  blocks with `a` from a held table, which OpenModelica changes in a time event of its own
  just after the sample's (3.5e-10 s after the frame at 2.5 s, growing to 1.15e-9 s at
  10.5 s), so its sample sees the old level (1 0 0 ... against the engine's 1 throughout;
  frames 1 to 9, before frame 1). Under the host tick a level read at frame `k` is in effect
  in the same event iteration as the frame's sample; the engine receives identical inputs for
  both drivings, so no rule can match both. The third is frame snapping (`DVG-000005`'s
  family): `MixedFallbackPilot`'s `Toggle` behind `SampleTrigger(1.5 s)`, an instant between
  frames (frames 2 to 7, before 1 and 7); the earlier column matched only because a spurious
  clear at frame 1 offset the parity of the off-grid toggle at frame 2.
- **The settled-value rule against OpenModelica on the pinned Buildings classes** (GitHub
  #805, issue #800). Three pilots (`PulseConsumersPilot`, `SampleTriggerPilot`,
  `SampleTriggerOffGridPilot`; `regenerate.sh ... pulses`) run the Buildings classes, not
  transcriptions, and `open_modelica_pulse_events.rs` compares the engine at every frame: every
  consumer behind `Change` of a signal that changes on consecutive frames, `Not(Change)`,
  `Or(Change, level)`, `SampleTrigger` at 1, 1.4 and 2 s and shifted, from an instant at the start
  and from an off-grid start, `Not(SampleTrigger)`, `Latch` and `Toggle` reading the
  initialisation pulse, and `TriggeredMovingMean` sampling twice at the start, equal OpenModelica
  bit for bit (a timer within 1e-6, a mean within 1e-12). Four differences are registered,
  documented limits: a cone with a `Pre` (`DVG-000003`, `DVG-000006`), two instants a frame
  (`DVG-000004`) and an instant sampled at the next frame with that frame's value (`DVG-000005`).
  The review of GitHub #805 added five pilot runs on the same classes: `InitNegatedPilot` and
  `InitMixturesPilot`, each on and off the sample grid (every consumer at frame 0 behind
  `Not(Change(x))`, `Not(Edge(x))` and `Not(SampleTrigger)`, and mixed cones at frame 0), and
  `LatchClearPilot` (`Latch` and `Toggle` whose `clr` carries a pulse or a sample, and data
  inputs carrying a converted pulse); every column agrees but five more registered, documented
  shapes: a fallback cone at frame 0 (`DVG-000007`), a negated sample on `clr` (`DVG-000008`), a
  data input carrying a converted pulse (`DVG-000009`), OpenModelica's reinit of a continuous
  state when a negated sample falls (`DVG-000010`), a reset between frames on an off-grid run
  (`DVG-000011`) and, from the second review, a `Pre` on one input of a two-input consumer
  (`DVG-000012`, `MixedFallbackPilot`). In each the engine gives what it gave before this change
  or differs at fewer frames, but frames inside `DVG-000008`'s shape (`Latch` and `Toggle`,
  possibly several consecutive frames, never a whole column where the engine before this change
  was right; storing `clr`'s previous settled value is issue #810) and `DVG-000006`'s frame 1. The differential test now also asserts the acceptance bar against a
  model of Modelica's event iteration, and `settled_rule_census.rs` pins the path every consumer
  of every loadable document in the crates takes. A seeded differential test (`oce-api`'s `settled_rule_differential.rs`, 3,000 random
  graphs of every cone class over pulses, samples, levels and fallback leaves into `OnCounter`,
  `TriggeredSampler`, `Latch` and `Toggle`, frame 0 included, against an independent model of the
  rule) and a test per cone class through the facade (`settled_rule_classes.rs`: composite
  boundary, vector element, pass-through and a `Pre` on a feedback path included) run per PR.
  `DVG-000001` and `DVG-000002` move to `resolved` with their evidence kept. Building 33: the
  engine resets at all nine changes of the enable (`valve_oracle.txt` and `derive_valve.py`
  change at 387 and 392 s), and at the re-enable probe it reads 0, 0 and 0.015 against
  OpenModelica's 0, 0.015 and 0.030 (`building_33_openmodelica_reenable.rs`). The Building 33
  mutant that triggers the reset from the enable's level instead of its `Change` is now
  equivalent, as it is in Modelica (both reset at every re-enable and the valve is 0 while
  disabled), so it moves from the caught mutants to a test that says no behaviour can show it
  (`building_33_mutants.rs`; ten caught mutants, two equivalent).

- **OpenModelica agrees with the engine's trigger timing in all five event-triggered classes,
  except where a pulse is true on two consecutive frames** (GitHub #796, issue #670). A pilot per
  class under `tools/openmodelica-event-reference/events/` drives `CDL.Integers.OnCounter`,
  `CDL.Discrete.TriggeredSampler`, `CDL.Discrete.TriggeredMax`, `CDL.Reals.IntegratorWithReset`
  (with `u = 0`) and `CDL.Reals.PIDWithReset` (PI, with `Ti = 1e20` s so the integral is held) at
  1 s frames with held inputs, once with the trigger true from the initial instant and once with
  it rising at frame 1, in the pinned OpenModelica 1.25.1 image against the repository's
  Buildings and MSL commits; `regenerate.sh` repeats the runs. At every frame of the ten scenarios
  the engine equals OpenModelica exactly (`crates/oce-conformance/tests/open_modelica_event_triggers.rs`):
  no event at frame 0 for a trigger already true, each event at its own frame, taking that frame's
  inputs. Both readings the rule of GitHub #789 replaced, an event at frame 0 and an event shown
  one frame late, differ from OpenModelica in every class. A ramp pilot shows
  `IntegratorWithReset`, at a uniform frame step with held inputs, trailing OpenModelica by
  exactly one frame of the input held at the last reset or the start, the same after a reset as
  after the start, halving on finer frames (at uneven steps the difference is a sum over the
  frames' step changes)
  (`open_modelica_integrator_ramp.rs`); a reset frame that took its Euler step fails it. A
  `Change` -> `OnCounter` pilot whose input changes on consecutive frames counts every change in
  OpenModelica (to 9) and one per run of consecutive changes in the engine (to 6): `Change` holds
  `true` for a frame under HostTick v1, so two consecutive pulses are one rising edge. That is
  registered as known divergence `DVG-000002` and pinned (`open_modelica_event_pulses.rs`; that
  test runs nightly, not per PR); issue #800 waits on the owner. The same limit is widest for
  `CDL.Logical.Sources.SampleTrigger` at a period at or below the frame step: it is `true` on every
  frame, so a `TriggeredSampler` it feeds never samples after frame 0 (at a 2 s period on 1 s frames
  it samples each instant). An engine-only test pins that (`sample_trigger_event_inputs.rs`), and
  `docs/execution-profile.md` and `SampleTrigger`'s rustdoc state it; no tool run backs it, so it
  has no register entry. Each pilot ran once, on `linux/arm64`; these are not repeat-run or
  cross-architecture cases like the four scoped Tier-3 ones. No block behaviour changed; the
  classes' rustdoc says what OpenModelica gives.

- **Upstream's `CoolingCoilValve` in OpenModelica resets at all nine changes of the enable on
  the synthetic Building 33 frames, the engine at eight** (GitHub #796, issue #787). The pinned
  image ran upstream's sequence, unmodified, on the 78 frames of `valve_oracle.txt` with each
  frame's inputs held (`openmodelica/CoolingCoilValveFrames.mo`, `run_openmodelica_frames.sh`).
  At the engine's eight resets (25, 207, 237, 257, 272, 292, 307 and 377 s), and wherever no
  integral reaches the valve (31 of 78 frames), the engine equals OpenModelica to 1e-12; the
  engine before GitHub #789 is 0.09, 0.045, 0.018 and 0.018 away at the four re-enables. At
  382 s, a re-enable one frame after a disable, OpenModelica resets again and the engine does not
  (`Change` true on both frames is one rising edge). The 78 frames hide it, their inputs at the two
  frames being the same; rerun with the supply air at 290 K from 382 s
  (`CoolingCoilValveReenableProbe.mo`) the engine reads 0.036, 0.051 and 0.066 at 382, 387 and
  392 s against OpenModelica's 0, 0.015 and 0.030 (`building_33_openmodelica_reenable.rs`; known
  divergence `DVG-000001`, issue #800). After each re-enable OpenModelica leads by one frame of
  integral action (0.009), as after the start, which a reset frame taking its Euler step would
  erase. Elsewhere the difference reaches 0.0277 (187 s), above the day's 0.01 band, pinned and
  not bounded: at the frames' uneven 2 to 13 s steps no bound is claimed. On uniform 1/16, 1/32 and
  1/64 s frames it halves with the step, to 7.2e-5, always at 187 s, and every reset is exact
  (`building_33_openmodelica_frames.rs`). One scenario and its probe, one tool version, held
  inputs; the frame-0 case is the event-trigger evidence above.

- **The OBC §12.6 Building 33 commissioning material is vendored, verbatim and whole; its
  sequence's translation does not load** (GitHub #761, issue #661).
  `third_party/modelica-buildings-cdl/` gains the eight files of upstream's
  `Buildings/Resources/Data/Utilities/Plotters/Examples/ControlsVerification_CoolingCoilValve/`
  (six `CombiTimeTable` trends from LBNL Building 33, their `README.md` and `csv2mos.py`; the
  5 s rows run to 376,910 s, about 4.36 days, then 600 s steps to 485,400 s, the supply air to
  484,800 s and the fan feedback to 493,800 s, where upstream's README says "3 days"; corrected
  by GitHub #765, issue #755), the sequence
  `Buildings/Utilities/Plotters/Examples/BaseClasses/CoolingCoilValve.mo` and its modelica-json
  translation under `cxf/`: 11,678,397 bytes, taking the tree from about 4.15 MB to about 15.8 MB. Neither pin moved (Buildings `a131864`, modelica-json `85721b82`), and
  the library's license covers the trends as it covers the `.mo` sources.
  - **Fidelity:** every new upstream file's Git blob OID equals upstream's at the pin, and
    `.agents/revendor-upstream.sh` now reads the two new upstream cones (186 blob OIDs). The six
    trends end their lines with CRLF upstream, so the root `.gitattributes` exempts their
    directory from line-end normalisation, and a test fails on a normalised checkout. The new
    `scripts/vendored_cxf/regenerate.sh` regenerates all 45 translations byte for byte inside a
    digest-pinned `node:26.5.0-bookworm-slim` container.
  - **The load probe:** the translation is refused with ten `grounding-failed` errors, from one
    cause: modelica-json at the pin writes the string `undefined` as the value of every
    parameter whose binding has a parenthesised sub-expression (`TOutCooCut`, `TOutDelta`,
    `TSupHighLim`, `TSupHigLim`, `Ti`), and five bindings read those. The file is not edited;
    the refusal is pinned in `vendored_corpus_delta.rs`, and issue #760 tracks the cause. By
    the owner's ruling, the Building 33 worked example (#755) runs in its own pull request from
    an in-repo transcription of the sequence.
  - **Guards re-blessed:** the hash manifest and its tree-SHA constant; the manifest
    verifier's whitelist, which takes `.mos`, `csv2mos.py` and a nested `README.md` only
    directly inside the trend directory, with negative tests; the vendored-corpus delta (45
    documents, the 44 earlier lines unchanged), the unit-IRI census and the tracked-`.jsonld`
    count (226). No golden under `tools/golden-gen/goldens` moved.

- **A gate fixture no longer reports a correct result as a failure when `grep -q` finishes before
  `printf`** (GitHub #698, issue #693; #689 was the same defect).
  The fixture harnesses tested a checker's output with `printf '%s\n' "$output" | grep -q …` under
  `set -o pipefail`. `grep -q` exits at its first match. bash writes one line at a time, so a
  `printf` with lines still to write then got a broken pipe and failed, the pipeline's status was
  `printf`'s, and the match read as no match. It turned `CI OK` or a local gate red three times in
  two days (on GitHub #676, #682 and #692), each time green on a re-run.
  - **The fix:** every reader that can stop early now takes a here-string, which bash writes whole
    before the reader starts, so no writer is left to fail: `grep -q … <<< "$output"`, with a
    command's output captured into a variable first. The reader gets the same bytes, so `-F`, `-x`
    and every anchor read as before, and no check tests anything else than it did.
  - **The sites, 43:** 16 in five fixture harnesses (the verdict of `test-workflow-gates.sh`,
    `test-check-default-no-db.sh`, `test-check-stale-crate-status.sh` and
    `test-check-golden-gen-anti-tautology.sh`, and `has_line`, `has_text` and one `head` in
    `test-check-no-secrets.sh`); 22 in five checkers (`check-workflow-gates.sh`,
    `check-default-no-db.sh`, `check-golden-gen-anti-tautology.sh`,
    `check-gate-script-coverage.sh`, `scripts/ci/check-no-std-entry-closure.sh`); the
    `wasm32-wasip1` target test in `.agents/gate.sh`; and four `head -n 1` in `test-math-lint.sh`,
    `emulate-firmware.sh` and `qemu.yml`. In `check-workflow-gates.sh` a refusal that listed more
    than five lines could also lose the line naming its rule.
  - **So it cannot return:** `check-workflow-gates.sh` refuses a pipe into a quiet grep or `head`
    (`refuse_piped_early_exit_reader`) in every shell script under `.github/scripts/` and
    `scripts/`, in the gate script and in every workflow but the frozen `ci.yml` and the two
    OpenModelica evidence workflows, whose bytes are bound into recorded evidence and whose steps
    run without `pipefail`. 21 new cases in `test-workflow-gates.sh` (402 → 423) hold it.
    `test-workflow-gates.sh` and `test-check-no-secrets.sh` also check their own readers first,
    on a planted output with the match on its first line and more after it than a pipe holds:
    there the piped spelling fails on every run, not now and then.
  - **Not changed:** the same pipe in `tools/openmodelica-line-reference/line/regenerate.sh` and
    `tools/openmodelica-reliefs-reference/reliefs/regenerate.sh`, which are bound into that
    evidence too. Their writer prints one short line, so nothing is left to cut off.

- **Each run of the OpenModelica Line or Reliefs tool in the `oce-cxf` tests starts an executable
  of its own, so those tests no longer fail now and then with `could not execute process …
  (never executed)`** (GitHub #645, issues #642 and #640).
  The `fixture_structural_oracle` tests of the Line and Reliefs evidence run their tool with
  `cargo run`, about 40 times per run of the binary. Some call it directly; the rest go through
  the tool's `assemble.sh`, `candidate_assembly_test.sh` and `verify_evidence.py`. All of them used
  the tool's one `target/`. Every `cargo run` puts the executable it is about to start at
  `target/debug/<bin>` again, then releases its build lock and starts it. On macOS that means
  deleting the file and cloning it afresh from `deps/` on every run, even when nothing is rebuilt.
  So one test's run could delete the executable while another's was starting it. Linux CI never
  showed it: there a fresh build finds its hard link already in place and leaves it alone.
  - **The evidence:** on macOS arm64, looped runs of `development` failed 14 times in 412:
    - 7 of 312 under the machine's own load, under nextest and `cargo test`;
    - 7 of 100 under added CPU load;
    - on both tools and in 10 different tests. Each of the 13 failures whose output was kept
      shows that signature.

    A probe ran 300 `cargo build`s that compiled nothing while it started the executable in a
    loop: 17 of 2,108 starts failed with `ENOENT`, and the file's inode changed on every build.
  - **The fix:** each such run claims a `ToolArtifactDir`
    (`crates/oce-cxf/tests/open_modelica_tool_artifacts/`), which sets two variables:
    - `CARGO_TARGET_DIR`: a directory of the run's own, which holds the only executable it starts;
    - `CARGO_BUILD_BUILD_DIR`: the tool's `target/`, so the tool is still compiled once, under
      Cargo's lock.

    The scripts inherit both variables and keep their bytes, which the recorded evidence pins.
  - **After it:** the same loops failed 0 times in 900: 0 of 700 under the machine's own load and
    0 of 200 under the same added load.
  - **Its control:** `tool_runs_start_a_private_executable_and_leave_the_shared_one_in_place` runs
    each tool twice through it. It requires that Cargo starts the run's own executable, and that the
    one in the tool's `target/debug/` is still the same file afterwards. With the two variables
    removed, the first assertion fails; on macOS the second fails too.
  - **Its cost:** none measurable. Run back to back, the `oce-cxf` suite took 8.0–8.1 s against
    8.6–9.3 s before, and the structural-oracle binary 2.6–2.9 s against 2.9–3.0 s.

  `docs/ci-and-the-gate.md` and `.agents/project-facts.md` say which tests need it.

- **The workflow-gate fixture suite runs its cases concurrently, so `gate behavior fixtures` is no
  longer the per-PR gate's longest job** (GitHub #630, issue #627).
  `test-workflow-gates.sh` ran its 348 cases one after another: its step took 323–335 s of a
  379–393 s job on recent PRs, and 432 s with GitHub #624's 37 more, against 3.2–4.5 min for the
  next-longest job. `run_case` now registers a case, and a bounded pool runs them:
  - **Concurrency:** as many at once as the machine has CPUs (`getconf _NPROCESSORS_ONLN`; 2 when
    unknown; `OCE_FIXTURE_JOBS` overrides), each in a subshell with its output in a file of its
    own.
  - **Reporting:** every case's output is printed in registration order, and the script exits 1
    naming every failing case, not only the first.
  - **Portability:** it uses no `wait -n`, so it runs on bash 3.2.
  - **Isolation:** each case already built its own scratch tree and the checker only reads, so the
    cases share no state.
  - **The pool's own control:** six synthetic runs that finish out of order, with a failure planted
    at the first, the middle, the last or no position. It must report exactly that failure, keep
    each output whole and in order, and never run more than its bound. Copies of the runner that
    drop a status, merge the outputs or ignore the bound each fail it.
  - **Planted real failures:** flipping one real case at position 1, 174 or 348 exits 1 and names
    only that case.

  On the per-PR gate (runs 43167472832 and 43169110914, four CPUs) the step took 119 s and 178 s
  against 323–335 s, and the job 166 s and 240 s against 379–393 s; the x86_64 release determinism
  cell (265 s and 253 s) is the longest job again.
  The timing rows in `docs/ci-and-the-gate.md` are updated.

- **The workflow checker closes the four gaps GitHub #564 left open** (GitHub #624, issue #566).
  `check-workflow-gates.sh` now refuses these; each passed it before:
  - **(1) A dead step selector.** A selector that picks no cell of its job's matrix, so its step
    never runs: a misspelled value (`matrix.codegen == 'relese'`), a key the matrix lacks, a
    combination no cell has, any selector on a job with no matrix, or an unquoted YAML boolean in
    the matrix against a quoted selector (GitHub compares those as numbers, so `true` never equals
    `'true'`). The cells are expanded as GitHub expands them (cross product, then `include`
    merging); a matrix with an `exclude` or an expression fails closed.
  - **(2) Build or shell environment below the workflow level.** A `RUST*`, `CARGO_*`,
    `NEXTEST_*`, `BASH_ENV`, `ENV`, `SHELLOPTS`, `BASHOPTS`, `PATH`, `GIT_DIR`, `GIT_WORK_TREE` or
    `GIT_INDEX_FILE` key in a job or step `env:` (the rustdoc steps' `RUSTDOCFLAGS: "-D warnings"`
    excepted), an inline assignment of any of those names, any write to `$GITHUB_ENV`, and a
    `$GITHUB_PATH` write other than wasmtime's directory. The three `GIT_*` names would point the
    no-secret scan at an empty repository, tree or index (issue #596). This covers
    `strict-bit-matrix`, which no cross-file comparison reaches. The workflow-level `env:` is pinned
    too, so a `RUSTFLAGS` added to all three files at once fails. The file-and-flag forms
    (`cargo --config`, a written or the tracked `.cargo/config.toml`, the root `[profile.*]`
    tables) are not covered; they are recorded on #595.
  - **(3) A narrowed or softened nextest profile.** `.config/nextest.toml` is pinned line for line
    (comment lines and blank lines aside), so a `default-filter` on `ci` or `ci-release`, a
    `retries` above 0 in `default`, an override table or a setup script fails.
  - **(4) A masked step status.** Each `run:` script is read whole. The rule refuses:
    - an `exit` with no or a zero status, quoted or not;
    - a `trap` whose action exits so, on `EXIT`, `ERR` or any signal;
    - an `exec` of a command before the last command;
    - a `&&` in any command but the last (errexit ignores it there: `cmd && true`, `cmd && :`,
      `cmd && echo ok`);
    - a background `&` (`cmd & wait`, `(cmd &)`).

    Like the line-level rule it is a tripwire. What still passes is any context errexit does not
    reach: a condition, `!`, a command substitution, a heredoc into `bash` without `-e`, a
    shadowing function, a `&&` that ends a loop body, a called script.

  **Failure messages.** Each new failure names its rule or pin in `check-workflow-gates.sh` and the
  edit that resolves it. `docs/ci-and-the-gate.md` lists the legitimate edits that now need a
  checker edit: a job-level `CARGO_TERM_COLOR` or `RUST_BACKTRACE`, an `exclude` on a job with
  selectors, a second `$GITHUB_PATH` line, a mid-script `cd x && cmd`, and any key in the nextest
  config.

  **The fixture runner (GitHub #630) gains two guards:**
  - **Early exit.** A run that ends with status 0 without the sentinel the pool appends after a
    normal return (an `exit 0` in a case body or its mutation) fails with status 125. The pool's
    own control checks this with an early `exit 0` among its synthetic runs.
  - **Job count.** `OCE_FIXTURE_JOBS` is read as a decimal number, so `0`, `00` and any
    non-number are refused alike, and the pool runs no more at once than there are cases.

  No workflow or nextest setting changed. 54 new cases in `test-workflow-gates.sh` (348 → 402):
  - **42 hostile cases,** each of which the checker passed before;
  - **5 that pin the new message text;**
  - **7 positive cases:**
    - a live selector on an include-only matrix;
    - a quoted boolean matrix value;
    - `RUSTDOCFLAGS: "-D warnings"`;
    - the wasmtime `$GITHUB_PATH` line;
    - comment lines in the nextest config;
    - scripts with a `&&` in an `if` condition or at the end, a nonzero `exit`, redirections, a
      heredoc and quoted operators;
    - a cleanup trap, a nonzero trap and `exec` of redirections.

- **Every job that runs the oce-cxf or workspace suite prefetches the tool workspaces its tests
  build offline** (GitHub #611, issue #610). The `release.yml` verify of tag `v0.5.0` (run
  43129183575) failed 15 oce-cxf tests of the `fixture_structural_oracle` binary, all
  `open_modelica_line_reference::*` and `open_modelica_reliefs_reference::*`. Those tests build a
  tool workspace (`tools/openmodelica-line-reference`, `-reliefs-reference`, and the dependency-free
  `-toggle-reference`) with `cargo run --offline --locked`. Each tool has a `Cargo.lock` of its own,
  and two pin `rustix 1.1.4` while the root moved to 1.1.6 (GitHub #605), so a cargo home that has
  built only the root workspace lacks it. `release.yml` keeps no cache. pr-gate and release-gate
  stayed green only by restoring, through rust-cache's restore-key fallback, an entry saved before
  #605: their key hashes only the root lockfile and the members' manifests, and a save prunes the
  registry to the root's crates (pr-gate run 43132109525 of a PR that changed `Cargo.lock` then
  failed the same way). The new `scripts/ci/prefetch-offline-tools.sh` runs
  `cargo fetch --locked --manifest-path <tool>/Cargo.toml` for the three tools. pr-gate's
  `crate-tests`, release-gate's `test-suite`, `release.yml`'s verify and `.agents/gate.sh` (before
  its first oce-cxf step) run it before the tests. The Windows cells need none: the tests are
  `#[cfg(unix)]`. `check-workflow-gates.sh` now reads `release.yml` too, and refuses any job in any
  workflow but `ci.yml` that runs the oce-cxf suite, the workspace's or a bare `cargo test` from the
  root without the prefetch as an earlier, unmasked step of its own, in every spelling its fixtures
  try, and a gate script without the step before its first such test. Reproduced first: with a
  `CARGO_HOME` holding only the root workspace's crates, the same 15 tests fail with the same error,
  and after the prefetch all 94 tests of the three modules pass. No tool lockfile or evidence
  manifest moves: the tools' rustix bump and the evidence regeneration it needs stay issue #604
  (owner rulings of 2026-11-12: keep the `v0.5.0` tag and fix forward; prefetch now, bump later).

- **The no-secret scan's private-key pattern matches again, for an RSA, EC or OpenSSH
  private-key header, and a `git grep` that fails fails the scan** (GitHub #597, issue #524).
  `.github/scripts/check-no-secrets.sh` passed its private-key pattern to `git grep` without
  `-e`; the pattern begins with `-----`, so git read it as an option, printed its usage and
  exited 129, the scan's `if` took that for "no match", and `>/dev/null 2>&1` hid the message.
  The pattern matched nothing, in CI and in the pre-commit hook, and a run outside any repository
  passed too. Every pattern now follows `-e`; only exit 1 counts as no match, and any status
  above it fails the scan with exit 2, a line naming the pattern and git's status, and git's own
  error left on stderr. `grep.fallbackToNoIndex` is forced off, so a config file, `git -c` or
  `GIT_CONFIG_COUNT` that turns it on cannot make a run outside a repository search the
  directory and pass. The patterns themselves are unchanged, and a corrected scan of the tracked
  tree finds nothing. What the private-key pattern covers is unchanged too: a PKCS#8
  (`BEGIN PRIVATE KEY`), DSA or encrypted header still passes, and its `PGP` alternative cannot
  match an armored OpenPGP key, whose header ends in `PRIVATE KEY BLOCK`; issue #607 tracks that.
  The new `test-check-no-secrets.sh` runs in scratch repositories. A clean tree, holding copies
  of the scan and the fixture and 12 near misses (one character short of each quantifier of every
  pattern), passes. Each of 23 planted values (every alternative; every pattern at the shortest
  length it accepts; both ends of every range and every punctuation member of each class, where
  the pattern reads them; text after each value) is reported as the one match under its own
  label, naming the planted file, and passes once removed. The planted and near-miss labels must
  each equal the scan's. A run outside a repository, a git that exits 129 on the private-key
  pattern (a planted AWS key is still reported) and a run outside a repository with the fallback
  on in each of the three forms all fail. 37 copies of the scan with a defect put back must each
  fail a named check: `-e` removed, git's error sent to `/dev/null`, an error read as no match,
  the scan as shipped, the fallback no longer forced off, and every pattern with a class
  narrowed, an end anchor added, or a quantifier tightened or loosened. The fixture isolates
  itself from the caller's repository, locale and git config, in files and in the environment
  (`GIT_CONFIG_COUNT`, `GIT_CONFIG_PARAMETERS`), and checks that isolation against injected
  config. Its values are assembled at run time from fragments, so it holds no match. It runs in
  the `gate behavior fixtures` job of `pr-gate.yml` and `release-gate.yml` and in
  `.agents/gate.sh`, and `check-workflow-gates.sh` requires it in both jobs as a whole line, with
  eight hostile fixtures (deleted, commented out, moved to the no-secret job, given an argument,
  masked, or run from another directory).

- **The no-secret scan catches every PEM private-key header and the armored OpenPGP private
  key** (GitHub #615, issue #607). The private-key pattern is now
  `-----BEGIN ([A-Z0-9]+ )*PRIVATE KEY( BLOCK)?-----`. Before, it was
  `(RSA|EC|OPENSSH|PGP) PRIVATE KEY`. That passed PKCS#8's `PRIVATE KEY` (OpenSSL's default
  output), `ENCRYPTED PRIVATE KEY` and `DSA PRIVATE KEY`, and its `PGP` alternative could not
  match a real armored key, whose header ends in `PRIVATE KEY BLOCK`. Public-key and certificate
  headers still pass, and no tracked file matches the wider pattern. `test-check-no-secrets.sh`
  plants 80 values and keeps 26 near misses:
  - **Planted values.** Between them, each pattern's values hold every member of each character
    class where the pattern reads it, not only the ends of each range, so a hole anywhere in a
    class misses one. Each value is as short as its pattern accepts and has text after it. Every
    pattern also has one value at the start of its line and one after a word character.
  - **Near misses.** Every pattern in the wrong case, one character short of every quantifier,
    and the public-key, OpenPGP public-key and certificate headers.
  - **Batching.** A pattern's values are planted together and must come back as one FAIL block,
    each in its own file.
  - **Defect copies.** There are now 72, up from 37. The new ones are `-i`, a hole in the middle
    of a class, a start anchor, a required non-word character before the pattern, the `BLOCK`
    form dropped, and the private-key label words made required or limited to one. Each must
    fail a named check.

### Documentation

- **The README is written for users and open-source readers** (GitHub #852, issue #851). The root
  `README.md` goes from 573 lines to 271, and from an engineering log to a front page: what the
  engine is, how mature it is (pre-1.0: nothing frozen, no release schedule or support commitment)
  and that it implements no fail-safe policy, who it is for, the Quickstart (its Rust block
  unchanged, now after the clone-and-run commands, with a release tag to pin), the `oce` tool,
  one-line lists of what works and what does not, the safety section (now with the non-finite
  input default), a milestone table, the architecture diagram, a plain account of how it is
  verified, the eleven pages to read first and how to contribute. Each claim on the first screen
  carries its scope: exactness is qualified for Linux x86_64 and aarch64, the blob runs under
  wasmtime per change and in QEMU nightly, and export follows a documented round-trip contract. The release-by-release narrative moves to a new page,
  [`docs/status-and-roadmap.md`](docs/status-and-roadmap.md), listed in the documentation map and
  the book, and the three third-party licence paragraphs move verbatim to a new root
  [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). The verification counts the README used to
  carry, and every page its documentation table no longer lists, are on
  [Verification and evidence](docs/verification-evidence.md) and the
  [documentation map](docs/README.md), which now lists every page under `docs/`; the rest of the
  removed detail already lived in the docs, the crate READMEs or this file.
  - **Two checkers move with the text.** `scripts/product_contract/test_check.py` pinned the
    README's bullets on the removed loaders and on `AssertLevel` byte for byte; it now pins their
    replacements ("It loads CXF only…", "Assertions are warnings…"), and `check.py` still refuses
    the stale placeholder-loader and public-`Error` bullets. `scripts/docs/test_check_links.py`
    required the README's verification section to carry the strict-bit counts. It now requires
    that section to link the evidence page; an exactness or frequency claim there ("bit for bit",
    "exact", "every pull request", "every engine change", "strict-bit" and the like) to name Linux
    and say where the rest runs ("nightly" or "release gate"); and a numeric tolerance detail to
    carry the full qualified/unqualified and per-PR/release boundary. An exactness claim in the
    README's opening must name Linux and link its evidence. Controls show that the summaries an
    earlier draft used, and an unscoped determinism point, fail. The evidence page's summary is
    held to the full boundary as before.
  - **Claims corrected:** the CLI's verbs include `diff`; the external evidence includes the
    closed-loop `Utilities.OptimalStart` replay against Dymola results (GitHub #832);
    `docs/README.md` counted six evidence layers where the verification page counts eight; a
    compiled-schedule blob running on a `no_std` target shipped in 0.4.0 and is no longer
    described as work in progress; the per-PR determinism check is described as running for pull
    requests that change the engine; the commissioning verifier is described as complete (all
    seven parts); and the README no longer says that only the three-crate determinism subset and
    the strict-bit subset run per PR, which left out the crate-suite and leverage jobs. Pointers in
    `docs/cdl-coverage.md` and `docs/architecture.md` to the README's old verification section
    now point at the evidence page, `THIRD-PARTY-NOTICES.md` names the Modelica Buildings licence
    and where its text is, and `.agents/project-facts.md` lists the status page's version sentence
    among what a version bump moves.

- **The gate script's row is batched, and one PR may close several related issues** (owner
  decision of 2026-11-21; process text only, no behaviour, surface or published claim; GitHub #737).
  `AGENTS.md`, `CONTRIBUTING.md`, `.agents/project-facts.md`, `docs/ci-and-the-gate.md` and the PR
  template now say that the per-PR proof is fmt, clippy and rustdoc on the changed crates, their
  nextest suites and doctests and the evidence the issue asks for, with `CI OK` on the head as the
  gate. The `docs`, `leverage` and engine rows of `bash .agents/gate.sh` run first-hand on
  `development` after every few merges and before a release PR, and the result goes on the
  milestone's tracking issue. A pin advance or a change to `.agents/gate.sh`,
  `.config/nextest.toml` or `scripts/ci/install-wasmtime.sh` still runs `full` on its own PR, and a
  workflow change still dispatches `release-gate.yml`. A PR may name several issues with
  `Closes #A`, `Closes #B` when they share a feature or files.

- **Design note for the upstream unit spellings** (GitHub #628, issue #622), ruled by the owner on
  2026-11-12, with no code. `docs/design/unit-spellings.md` decides how the engine reads the unit
  spellings modelica-json writes. Today the OBC §7.10 unit gate reads only `S231:unit`,
  `S231:quantity` and `S231:displayUnit`, so the 484 `qudt:hasUnit` and 75 `S231:hasDisplayUnit`
  in the vendored translations and CXF-Core pass through unread.
  - **Spellings:** `qudt:hasUnit` and `S231:hasUnit` are read as `unit`, and
    `S231:hasDisplayUnit` as `displayUnit`. Two spellings on one node are refused, even when they
    agree.
  - **Mapping:** a unit IRI goes through a closed static table in `oce-cxf`: modelica-json's
    inverted, less the two entries that give `cfm` and `inH2O` another unit's IRI, plus the S231
    fallback. The host sees Modelica strings, and an unmapped IRI is refused as outside the
    subset.
  - **Quantity kinds are not read.** modelica-json writes `PressureDifference` as `q:Pressure`,
    and all 19 such uses in the translations mean it.
  - **Export is unchanged**, and there is no 0.6.0 bump.
  - **Measured** through the engine over 537 tracked and library documents: no real document
    changes load outcome. One synthetic fixture newly fails. 19 point rows and 7 content ids move,
    because those documents now carry units they always declared.
  - **The work:** #631 reads the spellings in both readers and closes #622. #632, blocked by it,
    unifies a root input's declared unit with the ports it drives: today 125 of 127 declared
    in-repo root-input units never reach the host's point list. Closing that limit fails no
    document, and gives 188 ports a unit across 40 documents. #633 corrects a stale test header
    found while measuring.
  - **Registration:** the note is listed in `docs/README.md` and the book.

## 0.5.0

Prepared 2026-11-11 on `development`; the release date is the date the `v0.5.0` tag is cut from
`main`. Every workspace member is 0.5.0. Nothing is published to crates.io.

0.5.0 closes milestone M2: the authoring layer. A person or an agent writes a sequence without
touching JSON-LD. `oce-author` holds one typed authoring model with a builder, a strict-JSON wire
form with a pinned JSON Schema and a stage-1 validator (GitHub #466, issue #463), a deterministic
emitter to flat CXF with an engine-side validation stage that loads the emitted bytes in a throwaway
engine and maps every diagnostic back onto the model (GitHub #473, issue #464), a terse text form
with one typed refusal per malformed construct and an idempotent `fmt` (GitHub #485, issue #482),
enumeration-typed sequence parameters, boundary bounds and member literals (GitHub #493, issue
#492), and an importer for the in-subset library CXF and the frozen prototype's v0 graph JSON
(GitHub #498, issue #496); the provenance statement is `derived_from` (GitHub #580, issue #529), and
time unit suffixes scale from the vocabulary's table and must fit the declared unit (GitHub #586,
issue #501); stage 1 is held to a near-linear count of key comparisons rather than to elapsed time
(GitHub #584, issue #478). The engine side it needed is in the facade: resolved port names, class
descriptions and the settable flag (GitHub #461, issue #440) and the enumeration table (GitHub #488,
issue #468). The `oce` command-line tool (`emit`, `validate`, `fmt`, `catalog`, `vocab`; GitHub
#491, issue #489) serves vocabulary v1, which `oce-vocab` projects from the vendored modelica-json
CXF-Core document (GitHub #511, #526; issues #499, #500). Against the milestone's gate: 31 of the 34
in-subset library fixtures import, emit and load to their committed content id (the other three
carry block-port bounds, refused by design), every bundle and every one of the 31 importable corpus
fixtures round-trips wire → text → wire byte for byte (GitHub #606, issue #603), and the parity test
pins every stage-1 code that has an engine counterpart to the engine's own code at the same subject;
the agent-usable row moves to the milestone that lands the benchmark harness (owner decision,
2026-11-09). 0.5.0 also carries M3's work so far: the slot-indexed execute entry and `oce-replay`
(GitHub #459, #462; issues #444, #445), the canonical content id (GitHub #474, issue #470),
`FrameSlots::output_types()` (GitHub #525), and `oce-verify` with the `oce/vectors/v1` format, the
replayer and its receipts, mutant mode, the four work budgets and the `oce verify` verb with the
in-repo replay gate (GitHub #541, #558, #565, #570, #572, #573). Import is stricter: CXF is read and
written in the one vocabulary namespace `http://data.ashrae.org/S231#` and every exported document
carries a translation-software label (GitHub #543, issue #527), a block input driven by both a block
output and a boundary input is refused (GitHub #477, issue #472), a CDL extension block is refused
with its own code (GitHub #582, issue #537), and a parameter's `min`, `max`, `unit`, `quantity` or
`displayUnit` of a malformed shape is refused on both readers (GitHub #594, issue #559). It is the
first release in which every format and schema stays at revision 1 until 1.0.0 and changes in place,
so the engine version is what separates one layout from another: the workspace moved to 0.5.0 on
`development` with that reset (GitHub #518, issue #509), and a compiled-schedule blob and a state
snapshot are each accepted only by the version that wrote them (GitHub #540, #579; issues #530,
#535), with `oce_api::ENGINE_VERSION` naming that version (GitHub #592, issue #536). `Cargo.lock`
moves `rustix` past RUSTSEC-2026-0486 (GitHub #605, issue #598). The workspace has 18 members, 10
publishable and eight private. The fixture and Tier-A provenance goldens
(`tools/golden-gen/goldens`) and the 46 whole-sequence Tier-2 traces are byte-identical to the
`v0.4.0` tag.

### Release

- **0.5.0 closeout** (GitHub #600, issue #455). No version moves in this change:
  `development` has carried 0.5.0 since GitHub #518, so every workspace member, the internal
  path+version table, `Cargo.lock`, the descriptor's `oce-api-version:0.5.0`, the blob and
  snapshot headers and every version-bearing golden already name it, and nothing is re-blessed.
  The changelog's unreleased section becomes this one. Four entries cited an issue as if it were
  the pull request, and now name the pull request beside it: `(GitHub #544)` is
  `(GitHub #562, issue #544)`, and the three test-binary entries' `(GitHub #548, issue #504)`,
  `(GitHub #549, …)` and `(GitHub #550, …)` are `(GitHub #551, issues #548 and #504)`,
  `(GitHub #553, issues #549 and #504)` and `(GitHub #554, issues #550 and #504)`. Three
  references to an issue read `GitHub #N` and now read `issue #N` or name the pull request: "as
  GitHub #392 did" is "as GitHub #413, issue #392, did", and "the facade gap GitHub #467" and
  "GitHub #566 tracks them" cite issues #467 and #566. The v0.4.0 sync-back merge
  (GitHub #454) carried no change of its own, and GitHub #599 (issue #581) corrected one rustdoc
  sentence of `Engine::content_id` that still named the provenance statement `extends`, with no
  entry of its own. No catalog, contract-schema, state-format, execution-ABI, blob-format or
  replay-format revision changes.

### Facade

- **`oce_api::ENGINE_VERSION` names the engine version this build stamps and accepts** (GitHub
  #592, issue #536). It re-exports `oce_graph::blob::ENGINE_VERSION`, an `EngineVersion` holding
  the major, minor and patch of the workspace version, with any pre-release or build suffix
  dropped. Every compiled-schedule blob and state snapshot this build writes carries it in its
  header, and either `EngineVersionMismatch` names it as `expected`. A host's storage envelope,
  an `oce-verify` receipt or an `oce-replay` envelope can now record "written by engine X" from a
  named facade item, without a direct `oce-graph` dependency and without parsing a header, an
  error or a version string. It is a release version, not a build identity. It is not the
  compatibility descriptor's `oce-api-version`, which keeps the suffix. Tests in
  `tests/state_engine_version.rs` hold it equal to `oce-api`'s own package version and to the
  bytes of a freshly written blob and snapshot, after frames and straight after load. They also
  check that both refusals name it as `expected`. The facade-contract check's positive control now
  compiles a host-side use of it, and fails with E0425 without the re-export. Documented in the
  [identity glossary](docs/facade-contracts.md#identity-glossary) and in
  [host responsibilities](docs/host-responsibilities.md#persist-engine-state-outside-the-engine).
  No behaviour, format or golden changes.
- **A state snapshot names the engine version that wrote it, and only that version restores it**
  (GitHub #540, issue #530; owner rulings of 2026-11-09). The fixed header gains six bytes after
  the execution-state ABI revision: major, minor and patch as little-endian `u16`, from the constant
  a compiled-schedule blob records (`oce_graph::blob::ENGINE_VERSION`; neither records a
  pre-release suffix). The header is now 30 bytes and every snapshot is six bytes longer.
  `EngineStateSnapshot::from_bytes` refuses any other version with the new
  `EngineStateError::EngineVersionMismatch { found, expected }`, checked after the magic and the
  format revision and before the body length, the trailer or the body is read, so
  `Engine::restore_state` never receives such a snapshot. The execution fingerprint now covers
  the version bytes, as the trailer already covered the header: a snapshot edited to claim this
  build's version fails its trailer, and with the trailer recomputed, its fingerprint.
  **Breaking, in place:** the format and ABI revisions stay 1 and there is no reader for a header
  without the field. `development` wrote that header between GitHub #518 and this change and no
  release did, so no version bump accompanies it; one such snapshot is kept as a refused fixture
  (`fixtures/state_unstamped.hex`, `tests/state_old_layout.rs`), and the older empty-model
  vector, and the release snapshot once its numbers are edited, are now refused at the version
  field as well. The three inline state pins are re-blessed and from here on move with a
  workspace version bump; blob goldens, canonical content ids and
  `tools/golden-gen/goldens` are unchanged. The engine version is not a build token: the host
  envelope still binds a snapshot to its model, build and deployment
  ([state continuation](docs/state-compatibility.md#wire-revision-and-integrity)).
- **Output types in slot order** (GitHub #525, issue #460). `FrameSlots::output_types()` returns
  one `ValueType` per output slot, parallel to `outputs()`: the declared type of the connector that
  drives each boundary output (for a pass-through declared output, the type of the input it
  copies), known at load. Until now `outputs()` gave paths only and an output's type existed only
  on the first accepted frame; `oce-verify` types every expected value and compares a mutant's
  boundary with the subject's before any frame runs (`docs/design/vectors.md`, decisions 7 and 27).
  It is the type alone, as `InputDefinition::value_type` is for an input, and an Enum output is
  `ValueType::Enum` with its exact class identity. For every frame accepted in the load the map
  was built from, through either entry, the `j`-th output value has the type of entry `j`. The slice is borrowed (no allocation
  on read), is empty for an executable with no boundary output, and belongs to the map's load
  incarnation like the paths: a superseded map keeps its types and is still refused with
  `StalePreparedFrame`. Additive only: no existing signature, refusal, error variant or behaviour
  changes, `execute_slots` and the frame driver are untouched, `oce-replay` still fixes its output
  columns from the first accepted frame, and every golden is byte-identical. The `is_current`
  staleness probe that shared this issue is split off to M6.
  Evidence (`tests/slot_output_types.rs`): over the 46 G36 fixtures and the two library rules, each
  of the 134 output slots (102 Real, 18 Integer, 14 Boolean) is typed before any frame exactly as
  its CXF document node declares it, by a `serde_json` walk that shares no engine helper, with a
  transposition control on the ten mixed-type boundaries; all 21,440 output values of the shared
  160-frame schedule and the named path's first `CompletedFrame` have their slot's type; an empty
  boundary, Real, Integer and Boolean pass-through outputs copied bit for bit, a reload of
  identical bytes (a new map, the same types, the old map refused), a dirty parameter resume, a
  reload of a different model, a failed load and an allocation-free read with a positive control.
  An Enum and a String boundary output, which no CXF can declare, are hand-built in
  `frame_slots_tests.rs`: seven declared outputs over every value kind and two enumeration
  classes, typed in lexical slot order with the exact class, on both entries. The signature guard
  (`guards.rs`) and the facade compiler contract's positive control name the accessor;
  `docs/complete-frame-contract.md`, `docs/facade-contracts.md` and the README are updated, and
  `docs/design/vectors.md` records that the accessor landed.

- **Enumeration and constant-package table** (GitHub #488, issue #468). `oce_api::enumerations()`
  lists, beside `class_metadata()`, every named type the engine knows as one `&'static` table of
  `EnumerationClass { class_path, qualified_path, kind, id, members, values }`: the four CDL
  enumerations, the ten G36 enumerations (`ASHRAEClimateZone`, `ControlEconomizer`, `CoolingCoil`,
  `EnergyStandard`, `FreezeStat`, `HeatingCoil`, `OutdoorAirSection`, `PressureControl`,
  `Title24ClimateZone`, `VentilationStandard`) with their members in source order, and the four G36
  Integer constant packages (`DemandLimitLevels`, `FreezeProtectionStages`, `OperationModes`,
  `ZoneStates`) with each constant's value. `class_path` has one form for every row, relative to
  `Buildings.Controls.OBC.` (`CDL.Types.SimpleController`, `ASHRAE.G36.Types.OperationModes`); each
  row is an `EnumerationKind::Enumeration` (a parameter and connector type, carrying its
  `EnumClassId`) or an `EnumerationKind::ConstantPackage` (named Integer constants, never a
  parameter type). `enumeration(class_path)`, `enumeration_by_id(id)`,
  `enumeration_class_path(id)`, `enumeration_member_value(class_path, member)` and
  `enumeration_types()` look rows up without allocating, and `EnumerationClass::member_value` gives
  a member's ordinal or Integer (`MemberValue`); `EnumClassId` is re-exported.
  `enumeration_class_path` is the relative authoring form; the durable spelling snapshots, blobs,
  the replay wire and class hashes record stays `EnumDescriptor::class_path` (fully qualified for
  G36), and the rustdoc on both says so. `CATALOG_JSON`,
  `catalog_content_id`, every class signature hash and the `class_ports` golden are unchanged. Tests
  (`crates/oce-api/tests/enumerations.rs`) hold the table to every `EnumMembers` rule, `Required`
  Enum kind, enum default and Enum-typed parameter the catalog publishes (members in order), and to
  every Enum parameter a load of the G36 corpus keeps. #465 (recording an Enum column's class in
  `oce-replay` traces) stays open; a trace must record the durable `enum_descriptor` spelling, not
  `enumeration_class_path`.

- **Canonical content id** (GitHub #474, issue #470; design note GitHub #471).
  `Engine::content_id()` mints one identity for a loaded sequence, `oce:canon1:` and the 64 hex
  digits of the SHA-256 (via `sha2` 0.10, `default-features = false`, on `oce-api` only) of the
  `OCECANON` version 1 encoding of the loaded flat graph, exactly as `docs/design/content-id.md`
  specifies: boundary inputs (name, type, `quantity`/`unit`/`displayUnit`, effective domain,
  fan-out), boundary outputs including pass-through outputs (driven by their input), non-reserved
  blocks (name, class path, class signature hash, bound parameters sorted by name) and connections
  by port index, every name stripped of its namespace with the whole-IRI fallback. It refuses
  before a load and while parameter edits are pending (`compile_blob`'s preconditions) and is a
  typed `OcError::ContentId` for a hand-built model with an unnamed block. `ContentId` has
  `Display`, a checked `parse`/`FromStr` of the exact text (refusing with `ContentIdParseError`)
  and `digest()`; it does not convert from
  a string, `CatalogContentId` or `DomainKey`. `Engine::canonical_content_bytes()` returns the
  encoded bytes, versioned with the id text (`canon1`), for recomputing the digest or diagnostics;
  no decoder is provided or promised. The order-bearing export tag is removed:
  `ExportReport::content_id_complete()`, the deprecated `ExportReport::content_id()`,
  `CompleteExportContentId` and `ContentIdError::Incomplete` are gone; `ExportReport::complete()
  -> Result<(), ExportIncomplete>` keeps the completeness check, and `ContentIdError` now names the
  minting refusals (`UnnamedBlock`, `UnregisteredClass`, `UnknownEnumClass`, `MalformedModel`,
  `TooLarge`, carried as the new `OcError::ContentId`). The compatibility descriptor is revision 2: its tenth line is `content:none` or
  the `oce:canon1:` id, `CompatibilityDescriptor::current` takes an `Option<&ContentId>` and is
  infallible, `export_content_id()` is `content_id()`, `check_compatible` requires revision 2, and
  `ExportPresence`/`ExportContent` are `ContentIdPresence`/`ContentIdMismatch`; the replay record's
  descriptor grammar follows (its wire size grows by one byte, `export:none` to `content:none`).
  Evidence: the note's two worked examples reproduced byte for byte from hand-assembled vectors
  (`offset_gain` 394 bytes `fbbea1ef…`, `TrueDelay` 216/233 bytes `aff7775c…`/`05b0f40f…`); 13
  same-id rewrites of all 47 corpus documents (`@graph` reversed and rotated, relation arrays
  reversed, keys reversed, pretty-printed, compact IRIs, two other namespaces) and a leaf
  port-list reversal that keeps the id exactly when the binding is unchanged; load → export →
  load canonical-byte equality for the 34 complete exports; every parameter's one-bit, ±1,
  flipped or other-member edit (837 edits, 120 of them `+0.0` to `-0.0`) and block, boundary and
  sequence renames, rewires, class swaps, boundary label changes, tightened bounds and removed
  bindings each moving the id with no two variants sharing one; the 160-frame schedule over every
  document and four permuted variants giving identical outputs, per-block state and refusals; the
  pass-through case, name collisions, refusals, the FIPS 180-4 vectors and the largest encoding
  (64,491 bytes) pinned. `tests/fixtures/content_id/restamp.tsv` maps all 47 documents' retired
  `cxf:fnv1a128:` tags (`-` for the 13 partial exports) to their new ids, in the format the
  library's re-stamp uses. Re-blessed: `compatibility.txt` and `compatibility_export.txt` (revision
  and `content` line); `oce-cxf`'s `fixture_corpus_import.txt` gains one line for each of the four
  new `tests/fixtures/content_id/*.jsonld` documents (the tracked corpus is 222 with #477's
  four), every existing line unchanged. `g36_export_content.txt`, the export bytes and every other golden are
  byte-identical. PC-018, PC-021 and PC-036 are reworded and PC-041 names a format-2 blob (product
  contract revision 23). `oce-author`'s `validate_cost` ratio test fails on `development` as well on
  a local arm64 debug build; it is tracked as #478, untouched here.
  `oce-author`'s test helpers (merged first in GitHub #473) move to the new id: `identity` is
  `Engine::content_id`, and `executable` zeroes header bytes 20..52 and the CRC. The order tests
  invert, because order no longer moves the id: `block_order_moves_the_bytes_but_not_the_identity`,
  `boundary_order_moves_the_bytes_but_not_the_identity`, the direct-target permutation, and
  `node_order_alone_moves_the_sumzone_export_but_not_its_identity`, which now pins the export-byte
  difference. The kelvin/celsius semantic-seam test is unchanged. `fixture_corpus_import.txt`'s
  corpus pin is 222: GitHub #477 added four fixtures, and this PR adds four more.

- **Slot-indexed execute entry** (GitHub #459, issue #444). `Engine::frame_slots()` resolves the
  executable boundary once into an owned `FrameSlots` map (input slots in `input_definitions()`
  order, output slots in `CompletedFrame::outputs()` order, both the compiled blob's I/O order),
  and `Engine::execute_slots(&slots, t, &values)` commits one complete frame from one value per
  input slot, returning a `SlotFrame` that borrows the outputs in slot order and the frame's
  warnings. It runs the same core driver (`oce_graph::frame::FrameDriver`) as `execute_frame`, with
  the same refusal order, error variants and atomicity: a shorter vector is `FrameMissingInput` for
  the first absent slot, and the one new variant, `OcError::FrameExtraInputs { expected, found }`,
  refuses a longer one before any value is read. The map carries the prepared-plan incarnation
  fence, so a reload or dirty resume makes it `StalePreparedFrame` instead of rebinding positions;
  that variant's rustdoc and `Display` text now name the slot map too ("prepared input frame or slot
  map is stale for this executable context").
  Once the map exists a slot frame allocates nothing; warning records are reused in place, so only
  a frame that emits more or longer warnings than any before it allocates (census: 0 allocations
  on 7,357 of the 7,360 corpus frames; the other three each grow a warning record). New evidence:
  dual-entry equivalence on all 46 G36 fixtures (`tests/slot_frames.rs`, and the slot entry as a
  fourth caller in `blob_dual_path_tests.rs`), refusal parity for every class on every fixture
  (`tests/slot_frame_refusals.rs`, String values in every slot included), Enum- and String-slot
  type and domain parity on detached probes plus private preflight and transition-count controls
  (`frame_slots_tests.rs`), a whitespace-tolerant, path-exact check that `frame.rs` and
  `frame_slots.rs` are the only `FrameDriver` constructors and that every excluded test source
  compiles only under `#[cfg(test)]` (`tests/frame_driver_ownership.rs`), and the slot path in the
  facade compiler contract's positive control.
  `docs/complete-frame-contract.md`, `docs/facade-contracts.md`, `docs/execution-profile.md`,
  `docs/host-responsibilities.md`, PC-035 in `docs/product-contract.md` and the README name the
  slot entry beside the named path. `oce-graph` and every golden are unchanged.

- **Resolved port names, class descriptions and parameter metadata** (GitHub #461, issue #440;
  authoring-layer design note decisions 15 and 18). `oce_api::class_ports(class_path, params)`
  names every port of a class as configured, in port index order: scalar connectors keep their CDL
  name, a vector connector `u[n]` is `u1`…`un` (the corpus's spelling, bound by position by the
  import), a matrix `y[r, c]` is `y1_1`…`yr_c` row-major; a `TimeTable` source has `y1`…`yn` for an
  `n`-value-column table. The parameters are first checked with the load gate's own rules through
  the new `oce_validate::validate_block_parameters`, so a table a load would refuse is
  `ClassPortsError::InvalidParameters` (carrying the load diagnostics) and an unregistered class is
  `ClassPortsError::UnknownClass`; nothing panics. `oce_api::DiagCode` is now re-exported (the type
  of `Diagnostic::code`), so a host matches those refusals without `oce-diag`; `as_str()` is the
  stable key. `oce_api::class_metadata()` gives every class in catalog order a one-sentence
  description (the vendored Modelica class description string, checked against `third_party/`, or
  an engine-written sentence for `TrueHoldWithReset` and the three reserved identities) and its
  parameters, each with `value_type`, `default` (the catalog's `CatalogDefault`: a literal,
  `Derived` with its formula, or `Required`) and `settable`; the `TimeTable` sources' rule-only
  `table_<row>_<col>` is listed as `Required`. Per the
  [#440 amendment](https://github.com/jscott3201/open-control-engine/issues/440#issuecomment-6730952664),
  `settable` means "an author may assign this parameter" and is false only for the reserved
  identities: the twelve derived defaults (`MatrixGain.K`, `PIDWithReset.y_reset`, …) are plain
  overridable CDL parameters, and the M2 design note's `parameter-not-settable` row is narrowed to
  the reserved classes. `oce_api::param_element_name` expands a catalog template (`k_<i>`,
  `K_<row>_<col>`) to the names the CXF import mints, and the placeholders are exported as
  `PARAM_INDEX_PLACEHOLDER`, `PARAM_ROW_PLACEHOLDER` and `PARAM_COL_PLACEHOLDER`. Underneath,
  `oce_blocks::resolved_ports` synthesizes the names over the registry constructor's
  `resolved_signature()` and refuses a layout that does not cover it exactly;
  `oce_blocks::class_description`, `class_parameters` and `ParamNameTemplate` carry the metadata.
  All four new `oce-blocks` modules compile only with the `std` feature, so the bare-metal firmware
  image is byte-for-byte the size it was on `development` (`thumbv7em` `.text` 144,428 B, flash
  206,264 B; `core::fmt` 21 and 22 functions). No constructor, tick behaviour or `ParamRule`
  changes, and the metadata stays outside the revision-1 catalog: `CATALOG_JSON`,
  `catalog_content_id`, `class_signatures.tsv` and every golden under `tools/golden-gen/goldens`
  are byte-identical. A new golden, `crates/oce-blocks/tests/fixtures/class_ports.golden.txt`
  (bless switch `OCE_BLESS_CLASS_PORTS`), pins the names of every class at its empty table and of
  every width-driven class at widths 1, 2 and the maximum, every description, and every
  parameter's type, default and settable flag. Cross-checks run against the CXF import: every G36
  document's bound connectors, and hand-written documents for the replicators, matrix reductions,
  `Sort`, the extractors, filters and extract signals, `Integers.MultiSum` and the three
  `TimeTable` sources, must equal `class_ports`; preserved arrays import under exactly the
  expanded template names. The naming seam's every refusal is reached with hand-built signatures,
  names are checked against the constructed blocks' feedthrough under every flag spelling, and
  `validate_block_parameters` is held equal to whole-model validation over the constructor fuzz's
  hostile tables for every class (the generator moved to
  `crates/oce-blocks/tests/support/hostile_tables.rs` so both crates share it). The fuzz also
  names every constructible table. PC-041's evidence line for
  `every_constructor_survives_hostile_parameter_tables` in `docs/product-contract.md` moves to
  where that test now starts. `docs/cdl-coverage.md` states the naming contract.

### Execution core

- **A compiled-schedule blob of another engine version is refused by its version, whatever else
  is wrong with it** (GitHub #579, issue #535). `oce_graph::blob::decode` now checks the size
  limit, that a header and a trailer fit, the magic, the format, then the engine version, and only
  then the total length, the CRC-32C trailer, the profile and the flags. It used to check the
  length before the format and the version after the CRC and the profile, so a blob another
  version wrote could report `LengthMismatch` or `IntegrityMismatch` ("corrupt") before its
  version was read. The state snapshot decoder has used the new order since issue #530, for the
  same reason: formats stay at revision 1 and change in place, so another version may lay out its
  length, trailer and body differently. **Behaviour change:** a blob wrong in two of these ways
  can report a different refusal than before. Another engine version with a wrong length, a wrong
  CRC or another profile now reports `EngineVersionMismatch`, where it reported
  `LengthMismatch`, `IntegrityMismatch` or `UnsupportedProfile`. So a flipped bit in the version
  field reports the version it now spells, not an integrity failure. A wrong format with a wrong
  length reports `UnsupportedFormat`, not `LengthMismatch`. A blob with one defect reports what
  it did before. `BlobError` lists `EngineVersionMismatch` straight after
  `UnsupportedFormat`, matching the order. No byte of the format changes: the 46 blob goldens,
  the frame digests and `tools/golden-gen/goldens` are unchanged. One rule now covers both
  artefacts ([which refusal wins](docs/compiled-schedule-blob.md#which-refusal-wins)). It is
  pinned by `tests/blob_refusal_precedence.rs` and two new tests in
  `src/tests/state_codec_tests.rs`, which put every pair of defects into each artefact and check
  that the earlier check wins, and by a test that the release-0.4.0 blob is still refused by its
  version when its length, trailer, profile or body is damaged.
- **Every format and schema revision is 1 until 1.0.0, and `development` carries version 0.5.0**
  (GitHub #518, issue #509; owner rulings of 2026-11-09). There is no backwards compatibility
  before 1.0.0: a format changes in place and its fixtures and goldens are re-blessed, with no
  importer, mapping table or dual-read path. Six numbers that had moved are reset to 1, with no
  layout change: the `OCEB` blob format (`oce_graph::blob::FORMAT_VERSION`, was 2), the state
  snapshot format and execution-state ABI revisions (were 2), the compatibility descriptor
  (`oce-compatibility:1`, was 2), and the diagnostics (`DIAGNOSTIC_SCHEMA_REVISION`, was 3),
  assertions and execution-profile contract revisions (were 2;
  `execution-profile-schema:1` in the descriptor). A wrong number is still refused with the same
  typed errors (`BlobError::UnsupportedFormat`, `EngineStateError::UnsupportedFormat`,
  `CompatibilityMismatch::DescriptorRevision`).
  **The workspace version moves to 0.5.0 in the same change, without a release or a tag.** With
  the numbers reset and the version still 0.4.0, every one of release 0.4.0's 46 blobs decoded and
  built an executable (same sections, class hashes and a valid CRC), and 33 of them presented the
  retired `cxf:fnv1a128:` export tag as a canonical content id. The engine version in the blob
  header and the descriptor's `oce-api-version` line now separate the layouts: a release-0.4.0
  blob is refused with `BlobError::EngineVersionMismatch` (`tests/blob_old_layout.rs`, one such
  blob kept unblessed as `fixtures/blob_legacy.oceb`). The rule that follows is in `AGENTS.md`:
  the first PR after a release tag that changes a format's bytes or meaning bumps the workspace
  version.
  A state snapshot header had no engine version at this change; the entry under Facade above
  (GitHub #540, issue #530) adds it. Releases 0.2.0 to 0.4.0 numbered their snapshots 2, so a
  populated snapshot from them is refused by number (`tests/state_old_layout.rs`,
  `fixtures/state_revision_two.hex`). The same snapshot with its numbers edited to 1, and the
  empty-model vector of the layout before those releases (`fixtures/state_legacy.hex`), which
  shares today's numbers, are refused for the version field they lack
  ([state continuation](docs/state-compatibility.md#wire-revision-and-integrity)).
  Re-blessed: the 46 blob goldens (format field, engine-version bytes and CRC only; 123,329 bytes
  in all, unchanged), `compatibility.txt` and `compatibility_export.txt`, the two pinned state
  vectors in `state_tests.rs` and `state_format_golden_tests.rs`, and `restamp.tsv`, which loses
  its retired-id column and becomes a plain pin of the 47 canonical content ids (all 47 unchanged).
  The catalog content id, every class signature hash, the run digests, the determinism state
  vectors' sizes and `tools/golden-gen/goldens` do not move. `DiagnosticStage::rank` and the
  three contract schema files change only their revision number; the product contract advances to
  revision 25.

- **One enumeration table in `oce-model`** (GitHub #488, issue #468). The enum facts that lived in
  hand-written `match` arms and member constants in `oce-model/src/types.rs` are now one static
  table, `oce_model::enumerations` (`no_std`, plain `&'static` data, linear lookups with no
  allocation and no hashing). `enum_class_id`, `enum_descriptor`, `enum_descriptor_by_path`,
  `enum_member_ordinal`, `g36_enum_class_id`, `g36_enum_literals`,
  `is_g36_integer_constant_package`, `g36_integer_constant` and `g36_integer_constant_in_package`
  read it, so the four G36 constant packages have a list a test can enumerate for the first time.
  No behaviour change and no golden moved: the descriptor keeps its frozen durable class paths
  (relative for CDL, fully qualified for G36), and `crates/oce-model/tests/enumeration_table.rs`
  checks every table-backed function against a verbatim copy of the old `match` arms on every class
  path and member, and on hostile spellings (wrong case, trailing dot, prefixes, the full
  `Buildings.Controls.OBC.` form, IRIs, empty), plus the table's invariants (unique ids, paths and
  last segments; one value per constant) and the G36 members against the vendored `.mo` sources in
  order. `tests/enumeration_corpus_references.rs` checks that every `CDL.Types` / `G36.Types` class,
  member and constant the CXF corpus names is a row or member, grounding to the row's value.
  Provenance: the 10 G36 enumerations are checked against the vendored `.mo` sources in order; the 4
  CDL enumerations are not vendored and are held to the registry's `EnumMembers` lists and the typed
  `SimpleController` / `ZeroTime` parsers; the 4 constant packages are not vendored either and carry
  exactly the members and values the resolver always used, pinned only by the differential test
  against the old `match` arms (the corpus test cannot catch a wrong value there).
  `DemandLimitLevels`' member order (`cooling0..3`, then `heating0..3`) is a choice, not an upstream
  order. A test pins that every row lies in `CDL.Types` or `ASHRAE.G36.Types`, the two packages
  whose durable class-path form is decided.

- **Blob format 2: the content-id field holds the canonical digest** (GitHub #474, issue #470).
  `oce_graph::blob::FORMAT_VERSION` is 2 and the decoder accepts only 2: the 32-byte header field
  now holds the SHA-256 digest of the canonical content id in output order, present for all 46
  fixtures including the 13 partial exports, and 32 zero bytes only for a hand-built model with an
  unnamed block. Any other failure to mint the id refuses `compile_blob` with `OcError::ContentId`,
  so a blob from CXF never ships without its id.
  `content_id_field` takes the digest bytes; `CompiledBlob::content_id` is `Option<ContentId>`.
  The decoder still carries the field verbatim, so `sha2` never enters the `no_std` core. The 46
  blob goldens are re-blessed and differ from format 1 in exactly three places: byte 4 (format
  version 1 → 2), bytes 20 to 51 (the content id) and the 4-byte CRC-32C trailer.
  `blob_frame_digests.tsv` and the firmware image's expected run digests are unchanged. Both blob
  docs say format 2; the design note's dump is regenerated from the golden with the real class
  hash, id and CRC.

- **The load gate refuses non-canonical array and matrix element names** (GitHub #474, issue
  #470). A bound parameter that spells an element of one of its class's array templates (`k_<i>`,
  `K_<row>_<col>`, `table_<row>_<col>`, `offset_<i>`) with a sign or a leading zero (`table_01_2`,
  `table_+1_2`, `offset_+1`, `k_01`) is refused with the new
  `DiagCode::NonCanonicalElementName` (`non-canonical-element-name`) before `make`. `TimeTable`
  parsed indices with `usize::parse`, so an aliased spelling silently replaced a cell and the later
  one in table order won; with one spelling per element, sorting parameters by name in the content
  id loses nothing. This is the spelling half of the facade gap issue #467 (names outside the
  declared extent), which stays open.

### CXF import and export

- **A parameter's `min`, `max`, `unit`, `quantity` and `displayUnit` are shape-checked on both
  readers** (GitHub #594, issue #559; owner rulings of 2026-11-11). Nothing read them on a
  parameter, so a malformed one loaded in the engine and imported through `oce-author` unjudged:
  `"S231:max": ["30", "…#double"]`, the list of a typed literal's values, among them. Their values
  are still not used for control. The engine (`oce-cxf`) now checks them where a parameter is read
  (a leaf's `hasParameter`, `hasConstant` and classified `hasInstance` parameter members, and every
  declaration of an active composite in the lowering pass), once per parameter node however often
  it is read. A bound is one number, typed literal or string, the last the expression form
  modelica-json writes for a bound over other parameters (`"yMin"`, `"100*1e-15"`); a term is a
  string, typed literal or IRI node, as on a connector; and no string among them (the attribute, a
  typed literal's `@value`, an IRI node's `@id`) may be empty or whitespace-only. A list, boolean
  or blank bound, a typed literal with a blank `@value`, and every malformed term are refused as
  `malformed-document`, subject the parameter; JSON `null` reads as absent, and a pruned or
  unreferenced parameter is not checked. A bound that is an object but no typed literal (`{}`,
  `{"@id": …}`, `{"@value": "30"}`, `{"@list": …}`), or a list holding one, gets no such
  diagnostic: it matches no shape the document reader knows, so the whole document fails to parse
  (`CxfError::Json`, no code or subject) wherever the parameter is, as it already did. The authoring
  importer (`oce_author::import_cxf`) checks the same shapes before it drops the attributes, in its
  own strict reading (a typed literal is exactly `@value` and `@type`, an IRI node exactly `@id`,
  and `null` is refused), with `wrong-shape` naming the key; the `DROPPED_ATTRIBUTES` exception of
  its closed-shapes sweep is gone, so a list at those positions is held like a list anywhere else.
  The importer note tabulates where the two readers differ. **Breaking, in place:** a document
  carrying such a shape loaded or imported before. No tracked document does: a probe over every
  tracked `.jsonld` (vendored translations and `CXF-Core.jsonld` included) and the current
  library's 142 CXF documents moved no outcome, none carries a blank value in these attributes on
  any node, and `fixture_corpus_import.txt` is byte-identical. A stricter rule that also refused a
  string bound would have added a refusal to three vendored translations that are already refused
  for other reasons (`Limits/Common`, `SetPoints/SupplyFan`, `Generic/TrimAndRespond`, whose bounds
  are written `"yMin"`, `"minSpe"` and `"100*1e-15"`), so the expression string is a legal shape.
- **A CDL extension block is refused at load with its own code, `extension-block-unsupported`,
  and the dead `missing-fmu-path` code is removed** (GitHub #582, issue #537). An extension
  block's behaviour is a Functional Mockup Unit (OBC §7.13 and §8.7), and FMI is out of scope
  before 1.0. Before composite lowering, the resolver now refuses every active node typed
  `S231:ExtensionBlock` (at any position of its `@type` list), carrying `S231:hasFmuPath` (whose
  domain is `ExtensionBlock`), or whose `@type` names such a node of the same document, wherever
  it sits: the root, a child at any depth, an extension block that lists children of its own, and
  a node no `containsBlock` edge reaches. The class is read the way a modeled key is (owner ruling
  on GitHub #582): its type must expand to `http://data.ashrae.org/S231#ExtensionBlock` (that IRI,
  `S231:ExtensionBlock` under the published binding or under none, another prefix bound to the
  namespace, or a `@context` term expanding to it); a class of that name in any other namespace,
  or a bare `ExtensionBlock` that no term expands, is an ordinary class, and the class in the
  `https:` spelling of either S231 namespace is refused as `vocabulary-namespace-mismatch`, as a
  modeled key there is. Each extension block gets one error under the new
  `DiagCode::ExtensionBlockUnsupported`, subject its `@id`, and the resolve ends there, so nothing
  lowering or a later stage would find is reported for the document; the declaration findings
  the specialize pass withheld still are. A node pruned by a false conditional guard is not
  refused; a class definition the document carries is, even when every instance of it is pruned.
  **Breaking, in place:**
  four shapes loaded before. An extension block that listed children, as the root or nested, was
  lowered as a composite and its children ran in place of its FMU; one that no `containsBlock`
  edge reached was ignored; `@type: [<registered class>, S231:ExtensionBlock]` ran the registered
  class; and `S231:hasFmuPath` on a registered class was never read. A leaf extension block was
  `class-not-found` and an extension-block root without children `composite/root-count`; the
  `https:` spellings of the class were read as an ordinary class, and are now refused. An
  instance of an extension-block class whose definition the document does not carry is still
  `class-not-found`. `DiagCode::MissingFmuPath` (`missing-fmu-path`), an advisory that nothing
  ever constructed, is removed (the workspace builds without the variant), the `ClassNotFound`
  rustdoc no longer describes an `ExtensionBlock` check that no code made, and `Node::fmu_path`
  gains its one reader. Two fixtures under `crates/oce-cxf/tests/fixtures/invalid/` and
  `tests/resolve_extension_blocks.rs` pin each position, and `oce-api`'s conformance harness drives
  both fixtures through `Engine::load_cxf`. Re-blessed: `fixture_corpus_import.txt` gains the two
  fixtures' lines and its pinned count goes from 223 to 225; none of its existing 223 lines moved.
  `tools/golden-gen/goldens`, the blob goldens and the content-id pin are unchanged.
- **CXF is read and written in one vocabulary namespace, `http://data.ashrae.org/S231#`, and
  every exported document names the software that wrote it** (GitHub #543, issue #527; owner
  rulings of 2026-11-09 and 2026-11-10). The evidence for the namespace is public: the
  OpenBuildingControl (OBC) specification lists it (OBC §11.3) and modelica-json's `CXF-Core.jsonld`
  binds it; this project has not read the CXF clause of ANSI/ASHRAE Standard 231-2026. The
  exporter (`oce-cxf`) and the authoring emitter (`oce-author`) bind `S231` to that IRI.
  **Breaking, in place:** the importer reads the vocabulary in no other namespace. `S231` bound to
  any other IRI (the `https:` spelling included), any prefix bound to
  `http://data.ashrae.org/S231P#` (the IRI the engine wrote through release 0.4.0), a modeled
  property keyed by its full IRI in that namespace or in the `https:` spelling of either, and a
  `@type` or `isOfDataType` value in that namespace are each refused with the new diagnostic code
  `vocabulary-namespace-mismatch` (`DiagCode::VocabularyNamespaceMismatch`), whose message names
  the IRI found and the IRI expected. A foreign-namespace key was `non-subset-construct` before;
  a document that bound `S231` anywhere else used to load. The authoring importer refuses the same
  bindings with the new kind `ImportErrorKind::NamespaceMismatch { term, found, expected }`
  (`namespace-mismatch`, the thirtieth code). A document with no `S231` binding still loads, its
  compact keys read in the published namespace; another prefix bound to the published IRI is still
  accepted by the engine importer; in a list of context maps only the binding in force is judged.
  There is no reader, alias or importer for the earlier spelling: two documents exactly as
  release 0.4.0 carried them are kept unblessed to prove the refusal
  (`crates/oce-cxf/tests/fixtures/previous_layout/`,
  `crates/leverage/oce-author/tests/fixtures/previous_layout/`). The workspace was already at
  0.5.0, so no version bump accompanies the change.
  **The label.** Both writers put `S231:translationSoftware` (`open-control-engine`) and
  `S231:translationSoftwareVersion` (the workspace version) on the root node, as two JSON
  strings; the spelling is `CXF-Core.jsonld`'s, the properties are OBC §8.2 Table 8.2, and OBC
  §8.4 makes them optional. No importer reads them back, in any spelling, on any node, with any
  value, so they are in no content id, blob or snapshot; the authoring importer admits the two
  keys on the root and on a block node and treats them as unknown keys elsewhere. Exported and
  emitted bytes therefore change with the workspace version (the pins are listed in
  `.agents/project-facts.md`).
  **What moved.** No canonical content id, no blob golden, no frame digest and nothing under
  `tools/golden-gen/goldens`. The `S231` context IRI was rebound mechanically in 175 input
  fixtures and in five copies of documents from other repositories, whose provenance records now
  give the source digest beside the new one (`tests/fixtures/v0/PROVENANCE.md`,
  `tests/fixtures/library_rules/README.md`). Regenerated by their own bless switches: the nine
  export goldens, the allowed-delta and export-content expectation files (47 records each), two
  of the 223 lines of `fixture_corpus_import.txt` (both rejected fixtures whose message quotes the
  IRI; every vendored translation's verdict is unchanged), the six emit goldens and two CLI
  transcripts; the three inline export digests in `tests/export_cxf.rs` were copied from the
  failing assertions and the first cross-checked against the regenerated golden. Each
  regenerated document differs from its predecessor in the IRI and the label and nothing else.
  **Strict-bit inventory.** The conformance harness builds each case's CXF with the binding in
  its `@context`, and the corpus pins each document's SHA-256, so the 21 `cxf_sha256` values of
  `corpus.json` were rewritten from a fresh capture; no other field changed. The retained native
  archives are byte-identical and their `cxf_sha256` values are no longer compared with the
  corpus (as GitHub #413, issue #392, did for their source maps), so both recorded matrix digests
  still reconstruct; a fresh collection and the per-PR captures keep the comparison.
  Rustdoc, `AGENTS.md` and the `Cargo.toml` header now name ANSI/ASHRAE Standard 231-2026 and
  cite the OBC specification's sections as `OBC §N`.

- **Composite lowering costs time and memory linear in the document, not fan-out × IRI length**
  (GitHub #490, issue #480). The lowering pass classified both ends of every authored
  `isConnectedTo` edge by string content and keyed its duplicate counts, crossed drivers and
  adjacency on IRI strings, so one long authored source shared by a whole fan-out cost fan-out ×
  IRI length: a leaf port with a 1 MiB `@id` wired 65,535 times to a top boundary port (a 10 MB
  document) took more than three minutes of release CPU before any diagnostic, and the swapped
  variant (a leaf input naming a top input) copied the IRI into the lowered list once per edge,
  about 64 GiB. Lowering now interns each distinct endpoint once
  (`resolve/composite_orientation/endpoints.rs`) and runs orientation, duplicate suppression, the
  boundary walk and the erased-relation check on dense ids, with expansion checks memoized per
  start; owners, composites and parents are `@graph` positions rather than copied IRIs; and the
  lowered edge list lives beside the lowered document with one shared allocation per distinct
  IRI. The passes after it keep the same cost: boundary-type derivation classifies a source once
  per node and skips a repeated shared target, Step 9 memoizes a run of one shared target as it
  already did a source, and the diagnostic sort keys each subject allocation once instead of
  hashing a long subject on every comparison. That document now imports to its ordinary
  diagnostics in under 0.1 s in release (about 1 s in debug). Every diagnostic, its order and its
  text are unchanged, and no bound changed; no golden moved. Regression tests pin the bound (1 MiB
  × 65,535 for a kept, a contradictory and a swapped fan-out, with a short-source control) and
  determinism (a repeated import, lowering one document twice, and shared versus separate
  allocations for lowered targets, boundary-type derivation and the diagnostic sort).
  `SECURITY.md` no longer lists the path as not yet bounded.

- **Resolve Step 9 costs time linear in the edge list, not fan-out × source-IRI length**
  (GitHub #481, issue #479). Connection collection classified both ends of every
  `isConnectedTo` edge by string content, hashing the source IRI about ten times per edge, so one
  long source shared by a whole fan-out cost fan-out × IRI length: a 10 MB document with a 1 MiB
  derivation-skipped re-anchored source and 65,535 targets took about 71 s of release CPU before it
  was refused, breaking the bound-CPU-at-load rule. Step 9 now interns each distinct endpoint once
  (`resolve/connection_endpoints.rs`, the loop moved to `resolve/connections.rs`), memoizes an edge
  group's shared source by slice identity, keys every report-once set, the pass-through pair set
  and the boundary-input assignment tracker on endpoint ids, and mints one shared subject
  allocation per endpoint, so a per-edge diagnostic no longer copies a long IRI. The unused-input
  warning reads the boundary inputs Step 9 interned instead of walking the edges again. That
  document is now refused in about 75 ms in release (0.9 s in debug), and the three
  `skipped_synthesized_*` tests drop from 55–86 s to about 1 s in debug, which closes #469 with
  no test-side change. Every diagnostic, its order and its text are unchanged; no golden moved.
  Regression tests pin the bound (1 MiB × 65,535 at and one past the target-examination limit for
  all three target roles, a short-source control) and determinism (a repeated import, and shared
  versus separate source allocations collecting identically). A long *authored* source fanned out
  in the lowering pass remains bilinear — more than 180 s of release CPU at 1 MiB × 65,535 — and
  is tracked in #480; `SECURITY.md` lists that path as not yet bounded.

- **A block input driven by both a block output and a root boundary input is refused**
  (GitHub #477, issue #472). CDL §7.10 gives every input exactly one driver, and the resolver
  refused two of the three double-driver shapes (two block outputs; two boundary inputs) but
  loaded the mixed one warning-free: boundary-driven assignments were counted by the
  boundary-input elision pass and wire in-degree by the later single-assignment check, and that
  check deliberately accepted an `external_inputs` connector with one wire. At run time the wire
  won (`build_driver_of` points the input at the driving output's slot) and the frame value the
  host staged for the boundary input was discarded without a trace. The boundary-input pass now
  counts both kinds of driver and refuses the mixed shape with `single-assignment` at the input's
  authored IRI, message `input is driven by a block output and a boundary input`; the wire-only
  check leaves every frame-driven input to it. A wire from an input connector is not counted (it
  is the existing direction refusal). The exporter refuses the same shape on a hand-built graph
  (`ExportUnsupported`, owning block named) instead of emitting bytes that no longer re-import.
  New rejected-corpus fixtures pin all three shapes and the authoring note's `econ_enable`
  example with `TOut -> hys.u` added, through `import_cxf`, `Engine::load_cxf` and
  `load_cxf_with_receipt`, with hostile spellings (reversed edges, a repeated boundary target,
  a nested pass-through composite on either driver, a parameter wired to the input) and a
  sweep proving every one of the 47 G36 fixture documents gives each input exactly one driver.
  No golden moved: the 46 fixture goldens, the 422 provenance goldens, the blob goldens and
  `class_signatures.tsv` are byte-identical. The vendored-corpus characterization moved
  deliberately: `single-assignment` 57 → 68, eleven mixed inputs in three documents
  (`Limits/SeparateWithDP`, `SetPoints/FreezeProtection`, `Generic/AirEconomizerHighLimits`)
  that were already refused for unresolvable conditional guards, so no document changed outcome
  (`fixture_corpus_import.txt` re-hashes those three error lines, and gains four new lines for
  the new fixtures, corpus 214 → 218). Three existing tests that
  had carried an unintended mixed driver were corrected, and the export-side test that pinned
  the mixed shape as round-trippable now pins its refusal.

### Leverage

- **M2 gate item 2 holds over every imported corpus fixture, not only the seven bundles**
  (GitHub #606, issue #603). `text_round_trip::wire_to_text_to_wire_is_byte_identical_for_every_imported_corpus_fixture`
  takes each of the 31 fixtures `library_round_trip` imports (`support::cxf::IMPORTED`, which that
  file's partition test holds to the 46 corpus files; the count is asserted here too) wire → text
  → wire, compared byte for byte, and requires `fmt` to leave the printed text as it is. A failure
  names every fixture that fails, the step it fails at, and the first differing line. It passes
  for all 31, as a probe on the M2 closeout (GitHub #600) found. Test only: no behaviour, golden or
  fixture moves.

- **Time unit suffixes scale from the vocabulary, and a suffix must fit its parameter**
  (GitHub #586, issue #501; vocabulary v1, part 3 of 3; [vocabulary note](docs/design/vocabulary.md),
  "Units", decision 14 and rulings 5 and 6; authoring decision 13 amended).
  - **Scaled suffixes.** A suffix that is exactly `min`, `h` or `d` (`oce_vocab::SCALE_FACTORS`)
    scales the number to seconds with one rounding: an Integer by its exact product, a Real from
    the binary64 it parses to, through its shortest round-trip decimal (the spelling `fmt`
    prints), not from the digits as typed. So `1.1 h` is `3960.0` (multiplying the parsed `f64`
    gives `3960.0000000000005`), and `fmt` never moves a value. Two consequences: a Real typed
    with more digits than binary64 holds can scale to about an ulp (more for a subnormal) from the
    exact product of its typed digits (`1.10000000000000009 h` is `3960.0`), and an Integer and a Real spelling past
    2^53 scale differently (`9007199254740993 min` is `540431955284459584.0` s,
    `9007199254740993.0 min` is `540431955284459520.0` s). A scaled Integer past 2^53 is
    accepted, though the same Integer unscaled on a Real parameter is `parameter-out-of-range`. The
    model's value is the base-unit Real, which is all the wire form, the emitter and the engine
    see; the new text-only `Assignment::scaled_from` and `SequenceParameter::scaled_from` keep
    the written number beside the suffix, so `fmt` prints `1 h` again and never moves a value. A
    scaled value past binary64 is `non-finite-number`.
  - **Still refused** (`unit-not-base`): `degC`/`degF`, `%`, prefixed SI units, any other symbol,
    and a scaled symbol inside a compound (`m3/h`, `1/h`, `h2`). `1h` stays `malformed-number`.
  - **`unit-suffix-mismatch`**, a new author-only stage-1 code (`STAGE_ONE_CODES` is
    twenty-six): a suffix that does not reduce to the block parameter's declared unit from
    `oce-vocab`, spelled alike (`delayTime = 5 K`, `delayTime = 1 Hz`), and a scaled suffix on a
    parameter that declares no unit or on a sequence parameter. A base-unit suffix where no unit
    is declared stays an annotation. The parity test pins it as silent in the engine.
  - **A disagreeing annotation is caught.** A model built in code whose suffix, written number
    and value disagree (a tool that set `delayTime` to `1.0` and left `1 h` in place), or whose
    suffix is longer than the 256-byte token bound, is `unit-suffix-mismatch` in stage 1, so
    `emit` refuses it, and the printer refuses it too (`PrintError::Unspellable`) through the same
    shared check: no suffix stops a model that validates clean from printing, and one that prints
    parses back equal.
  - **Dependencies:** `oce-author` now depends on the leverage crate `oce-vocab` (the table and
    the declared units), which moves `Cargo.lock`.
  - **Cost.** The declared-unit lookup is an index over the embedded vocabulary, bounded by the
    catalog, not the document; `src/counted.rs` lists it, with the scale-factor table and the
    agreement check, among stage 1's uncounted bounded lookups. The counted tests of GitHub #584
    gain three shapes, a chain of `n` blocks whose suffixes fit, do not fit, or disagree with
    their values, held to the same `24 * n * bits(n)`; a suffix adds no counted comparison (the
    fitting chain costs exactly what the plain chain does).
  - **`oce vocab`** says how the text form reads the table, in its heading ("it scales the number,
    rounding once") and in the meanings of `unit-not-base` and the new `unit-suffix-mismatch`.
    Re-blessed: `vocab_text` and `vocab_json` (those three lines and the new code's row). New golden: `tests/fixtures/text/fmt/scaled_suffixes.out.oce`
    beside its hand-written input. No emit golden, schema, wire fixture or other transcript moves.
  - **Docs.** The authoring note (decision 13 amended, the unit-literal paragraph and suffix
    production, the stage-1 list, the finding-code table, out of scope, a ruling), the vocabulary
    note (four implementation readings; step 4 landed), the `oce-author`, `oce-cli` and
    `oce-vocab` READMEs and the root README's status.

- **`oce-author`'s validation cost is pinned in key comparisons, not in elapsed time** (GitHub
  #584, issue #478).
  - **What was wrong.** `validate_cost`'s ratio test failed on `development` because it timed two
    document sizes and compared them. Stage 1 was never superlinear: run alone, 1,875 to 30,000
    blocks (sixteen times) costs 16.6 times at the commit the issue names (debug codegen) and, on
    `development` before this change, 16.7 times in debug and 17.9 times in release. Under sixteen
    concurrent copies of the issue commit's test binary the smallest run still took 8.7 ms and the
    largest 310 to 473 ms instead of 145 ms: the
    best of several short runs escapes a busy machine and a long run does not, so the ratio
    measured the host.
  - **What replaces it.** Every index stage 1 and the text placement (`SourceMap::apply`) build
    over the document is keyed by a crate-private `Counted` wrapper, which orders as the value
    it wraps and, in the library's own test build only, counts each comparison on the comparing
    thread; the sort of the findings counts through the same counter. The unit tests of
    `src/counted.rs` hold stage 1 (a clean chain, a chain whose every block is a finding, one
    block of `n` ports resolved, misnamed and with `n` assignments, and `n` referenced sequence
    parameters, at 1,875 and 30,000) and the text placement (a
    finding per block and one name repeated by every block, at 4,096 and 65,536) to
    `24 * n * bits(n)` comparisons [measured: at most 19.9], and a control counts the scan per
    lookup the indexes replaced: `n * (n + 1)`, seven times the bound at 1,875 blocks and eighty
    times at 30,000.
  - **Behaviour.** Unchanged: every finding, its order, its subject and its location. The port
    sets and the text subject index now borrow their names where they copied them. The two
    wall-clock ratio tests are removed from `tests/validate_cost.rs` and `tests/text_cost.rs`;
    the tests there that validate a document at the wire bound and at the statement cap stay.
  - **Not covered.** A lookup that compares names without `Counted` is invisible to the counter;
    the ones stage 1 has today (the class index, a class's parameters, the named types,
    `STAGE_ONE_CODES`, `class_ports`) are bounded by the catalog, not the document. The cost of
    parsing text is no longer pinned by any test: the removed ratio test timed it with the rest,
    and the parser compares no counted key (#589). Two more follow-ups are filed: stage 2 maps each engine diagnostic by scanning the model, a cost
    of diagnostics times blocks inside the 8 MiB emission bound (#577), and
    `import_hostile.rs` still asserts a 60 s ceiling on elapsed time (#578).

- **The authoring provenance statement is `derived_from`, no longer `extends`** (GitHub #580,
  issue #529; [authoring note](docs/design/authoring-layer.md), decision 5 as amended; owner
  ruling of 2026-11-09). CDL uses `extends` for inheritance of a composite block with
  modifications (OBC specification §7.15), which M7's composite instantiation needs, so the word
  is kept for that meaning.
  - **Renamed in place.** `Sequence::derived_from`, `SequenceBuilder::derived_from`,
    `ImportOptions::derived_from` and `ImportOptions::with_derived_from`; the text statement
    `derived_from none` or `derived_from <provenance id>`; the wire key `"derived_from"`; the
    subject `derived_from` of `invalid-provenance-id`; the parse code `missing-derived-from`
    (`MISSING_DERIVED_FROM`). The format stays at revision 1, with no reader, alias or hint for the
    earlier word.
  - **The earlier spelling is refused.** A text file that says `extends` is `missing-derived-from`
    in the header and `unknown-keyword` after it; a wire document with an `extends` key is
    `WireError::UnknownKey` (`unknown-key` from `oce`), in place of the new key, beside it or after
    every other key. Every text fixture rewritten to the earlier spelling is refused at that
    statement, and `oce validate`, `emit` and `fmt` refuse both forms.
  - **Names.** `derived_from` joins `TEXT_FORM_KEYWORDS`, so it is no longer a declared name
    (`invalid-name`). `extends` stays refused as a Modelica reserved word; it is no longer a
    statement word, so the printer now spells a connection whose source is named `extends` (a
    model only the wire form or the builder can hold, which reads back equal).
  - **No emitted byte moves.** The provenance id is never emitted: the six emit goldens, every
    content id and every blob golden are unchanged.
  - **Re-blessed:** the wire schema (`schema/sequence.schema.json`, the property and its
    `required` entry), the canonical text goldens (`tests/fixtures/text/*.oce` and the three `fmt`
    outputs), the three v0 `*.import.txt` goldens and `findings/defects.tsv`, and the `oce`
    transcripts `fmt_text`, `fmt_wire_to_text`, `validate_wire_findings`, `vocab_text` and
    `vocab_json`. Edited by hand: the four wire bundles, the three `fmt` inputs, the note's two
    copied blocks and the four `oce-cli` inputs.
  - **Docs.** The authoring note (decision 5's amendment, the grammar, the worked example, the wire
    block and a ruling), the diff note (`derived-from-changed`, `SequenceRef`), the importer and
    content-id notes, and the `oce-author` README.

- **Vectors, part 4 of 4: the `oce verify` verb and the in-repo replay gate** (GitHub #573, issue
  #522; [vectors note](docs/design/vectors.md), "CLI", decisions 19, 26, 30, 31, 34 and 36, the
  owner's rulings of 2026-11-11 in "Part 4's readings").
  - **The verb.**
    `oce verify <VECTORS> --subject <FILE> [--subject-form cxf|text|wire] [--out <DIR>]
    [--require-mutants-caught] [--deny-warnings] [--timings]` takes one vector set and one subject
    per run over `oce-verify`, which `oce-cli` now depends on.
  - **Forms.** A subject named `.jsonld` or `.cxf.json` is CXF, tested before `.json` is wire; `.oce`
    is text. A text or wire subject is validated and emitted with the default options first.
    Anything else is the new code `unknown-subject-form`.
  - **Reads.** Every size is checked from metadata before a byte is read: the vector file at 4 MiB,
    a CXF subject and each mutant at 8 MiB, a text or wire subject at its form's 4 MiB (owner
    ruling), and the mutants together at 64 MiB.
  - **Mutant paths, per the owner's ruling.** Each path is resolved against the vector file's
    directory, following links. A path that leaves it is the new `mutant-outside-directory`, and
    two listings that are one file are `duplicate-mutant`. One file is one (device, inode) on Unix
    and one canonical path on Windows. Each mutant must be a regular file by its metadata before
    it is opened, so a named pipe or a socket is `not-a-file` and never blocks the run (review of
    GitHub #573). It is then opened once, the handle must be the file checked, and its size and
    bytes come from that handle.
  - **Output.** The receipt is stdout for a verdict, exit 0 or 1: the CLI's one exception to "exit
    1 prints the report". Exit 2 prints the `oce-report/1` report. `--out DIR` writes
    `DIR/receipt.json` atomically and prints the report with `passed`, `status`, `receipt_id` and
    `output`; on exit 2 nothing is written.
  - **Report errors** gain the optional keys `at` (the place), `path`, `candidates`, `cause` and
    `diagnostic_codes`, written only with a value. The schema is changed in place and stays
    `oce-report/1`. The place was first built as `subject`; the owner ruled `at`, because a
    `verify` report's top-level `subject` is the subject file.
  - **Exit-only flags.** `--require-mutants-caught` and `--deny-warnings` flip the exit status over
    the same receipt bytes. By owner ruling, `--require-mutants-caught` also fails a set that
    lists no mutant (no `mutants` key, or an empty list).
  - **`--timings`** fills `load_ms` (reading and emitting) and `run_ms` (the whole `run_vectors`
    call). `compare_ms` stays 0, and `receipt_id` never moves.
  - **Vocabulary.** `oce vocab` lists `oce-verify`'s 35 load codes and 30 bind and run codes, pinned
    to its lists, and the two new CLI codes.
  - **The in-repo replay gate.** `crates/leverage/oce-cli/tests/replay_gate.rs` runs the built
    binary over both in-repo library rules in place and requires exit 0 and stdout byte-equal to
    `oce-verify`'s golden receipts. It runs in the leverage lane, and an edited expectation fails
    it.
  - **Transcripts.** New: 23 `verify_*` transcripts and `help_verify`. Re-blessed: `help_oce` and
    `usage_no_arguments` (the new subcommand line), `vocab_text` and `vocab_json` (the new tables,
    and the widened exit and `input-too-large` meanings). No `oce-verify` golden moves.
  - **Docs.**
    - `docs/design/vectors.md`: part 4's rulings and readings, decision 19's gate, the CLI codes.
    - `docs/design/authoring-layer.md`: `oce check` stays deferred, cut as #574.
    - `docs/ci-and-the-gate.md`: the gate as the M3 "In-repo rules replay" evidence.
    - The crate README, `docs/architecture.md`, `crates/leverage/README.md` and
      `.agents/project-facts.md`.
    - The root README's M3 status.
    - Tracking #456 item 7 now says `oce verify --commission`.
- **Binding resolves names through an index and holds set-level edits once** (GitHub #572, issue
  #571; [work-budget note](docs/design/vector-work-budget.md), "What the budgets leave bounded
  elsewhere"). The review of GitHub #570 found two costs at bind that come before the work budgets.
  Both are removed, and no resolved name, refusal or receipt byte changes.
  - **`oce_replay::PathIndex`** (new public type) answers the one name rule, `resolve_path`, for
    many names at once. It sorts a path list once by its bytes read backwards, so the paths ending
    with a name at a `.` boundary are found by one binary search; a shared last segment costs
    nothing extra. `resolve_path` stays as it was. `InputMap::resolve` resolves its column
    targets and policy overrides through the index, and finds columns by name in an ordered map;
    every `MapError` is unchanged. A generated corpus pins every answer against `resolve_path`,
    including exact, suffix, ambiguous (candidates in list order) and absent names, dots,
    brackets, `#`, multi-byte characters and an out-of-order list. A comparison count pins the
    cost: about 30 comparisons a key for 51,200 suffix keys against 8,000 paths, where the scan
    makes 409,600,000.
  - **`oce-verify` binds through it**: each of the input, output and parameter lists is indexed
    once. 204,800 suffix keys against 8,000 parameters bound in 15.7 s in `dev` before and 1.4 s
    now, measured once on the shape `tests/name_resolution.rs` binds; that test asserts that every
    key resolves, and no time.
  - **Set-level edits are held once.** An edit is a parameter-table row and its value. Each
    scenario keeps its own map, and the effective list is built for the trial, run or receipt
    that uses it. Distinct lists are found by sorting the scenarios by their merged lists rather
    than by copying a key for each. For 4,096 scenarios under 256 set-level edits, the most held
    before the budget step fell from 72,811,014 bytes in 1,221,928 allocations to 3,177,307 bytes
    in 67,105, the subject's load (`tests/bind_cost.rs`).
  - **Goldens.** The five golden receipts, the schema, the canonical goldens and `oce-replay`'s
    trace goldens are unchanged. The digest `tests/parameter_trials.rs` pinned before #570's
    deduplication still matches.
- **Vectors: four work budgets bound one run, checked at bind** (GitHub #570, issue #561;
  [work-budget note](docs/design/vector-work-budget.md), the owner's rulings of 2026-11-11).
  - **The budgets.** `VerifyLimits` gains three fields beside `max_total_frames` (2^24, kept):
    - `max_total_instants`, 2^28: `(1 + mutants)` times every window's ticks and every
      diagnostic;
    - `max_total_load_bytes`, 2^30: the subject's and every supplied mutant's bytes times
      `1 + e + s` (`e` distinct edit lists, `s` scenarios);
    - `max_total_frame_bytes`, 2^40: `(N + 1) * s` times the same bytes.

    Each refuses with its own bind code, `too-many-instants`, `too-many-load-bytes` and
    `too-many-frame-bytes`, placed after `too-many-frames`; the bind codes go from 27 to 30. Each
    is lower-only, like every limit (decision 35).
  - **One step, before every other load.** The four are checked in that order after the subject's
    first load and its names and values, before the parameter trials and every mutant check. So
    `too-many-frames` now wins over `param-refused`. Each product is an upper bound taken in `u128`
    with checked multiplication, so a hostile count refuses and never wraps or panics.
  - **The subject's parameter trials are deduplicated.** Each distinct effective edit list is
    tried once, in the order of the first scenario that has it, as the mutants' already were. A
    refusal still names the first scenario holding the refused list. A receipt pinned before the
    change is byte-identical after it (`tests/parameter_trials.rs`). The distinct lists are now
    found through an ordered set rather than by comparing every pair.
  - **Tests.** `tests/work_budgets.rs` pins each budget at its bound and one past it, on AHU-0016's
    set with and without its mutants (the receipt at the bound is byte-identical to the default's).
    It also pins the order of the budgets, their precedence over `param-refused` and the mutant
    codes, what the load bytes count, and that a host asking for `u64::MAX` gets the defaults.
    `src/budget_tests.rs` pins the products at the `u64` and `u128` extremes.
    `tests/parameter_trials.rs` pins the catalog's longest cross-parameter rule chain at two (14
    classes), the bound on the passes an edit list takes.
  - **Goldens.** The five golden receipts, the schema and the canonical goldens are unchanged; no
    receipt byte moves. Formats stay at revision 1.
  - **Docs.** `docs/design/vectors.md` is amended as the work-budget note lists: binding steps 4
    to 6, the error-code table, decision 35, the API sketch, part 2's readings 8 and 9, and part
    3's readings 1 and 6. The work-budget note records the build and two corrections: there are
    four cross-parameter rules, not three, and each finds its partner by a scan that is linear in
    the document. The crate README's bounds table, bind order, codes and costs are updated.
- **Vectors, part 3 of 4: mutant mode, the catch score and the in-repo AHU-0016 mutants**
  (GitHub #565, issue #521; [vectors note](docs/design/vectors.md) decisions 27 to 30, the
  owner's ruling of 2026-11-11 and "Part 3's readings").
  - **The format, in place.** `mutants` is a list of `{ "path", "description"? }`, at most 256
    (`too-many-mutants`). A path is `/`-separated with no empty, `.` or `..` segment and no
    backslash (`mutant-path-invalid`), and is unique (`duplicate-mutant`). The canonical writer and
    `spec_id` cover it, and the pinned schema gains the `Mutant` object (re-blessed). The load
    codes go from 32 to 35.
  - **The mutants' bytes.** `VectorInputs::with_mutants` hands them in under their listed paths;
    `oce-verify` still opens no file. `VerifyLimits` gains `max_mutants` (256) and
    `max_mutant_bytes` (64 MiB, all mutants together). By owner ruling, part 4's CLI resolves each
    path, keeps it inside the vector file's directory and refuses two listings that resolve to one
    file; the format's lexical rule stays as it is.
  - **Validation at bind**, before any frame runs and after the frame budget (which counts
    `(N + 1) * scenarios * (1 + mutants)` from the listing, so a set over it loads no mutant;
    owner ruling), the first refusal winning:
    - the bytes given are listed, and given once (`mutant-unlisted`, `duplicate-mutant`);
    - each listed mutant is given (`mutant-missing`);
    - the bytes fit their bound (`too-many-mutant-bytes`);
    - each mutant in file order loads (`mutant-load-failed`, with the engine's codes), has the
      subject's input and output paths and types, input bounds not compared
      (`mutant-boundary-differs`, naming the first port that differs), and has another content id
      than the subject (`mutant-identical`);
    - each mutant admits every distinct effective edit list, each tried once on a fresh engine of
      it in the order of the first scenario that has it (`mutant-param-refused` with the cause
      `param-range`, `param-type`, `param-structural` or `param-path-unknown`, owner ruling).
    - An invalid mutant is an error with no receipt.
  - **Scoring**, only when the subject passes. Each mutant runs the scenarios in file order, as
    the subject did, and stops at the first that fails on it. A frame-class refusal fails it, so a
    mutant that narrows an input bound is caught, not an error.
  - **The receipt** gains the body's `mutants` section, written when the set lists a mutant:
    - `status` (`scored` or `not_run`), `total`, `caught` and `survived`;
    - one entry per mutant with its `path`, its `digest` (`fnv1a128:` of the bytes given), its
      `content_id` and its `status`, plus, when caught, the `scenario` and its first `failure`;
    - the score never changes `passed`. The bind codes go from 19 to 27.
  - **Fixtures** under `crates/leverage/oce-verify/tests/fixtures/AHU-0016/`: AHU-0016's set plus
    the `mutants` list (its clock and scenarios held equal to the facade's copy, which lists none)
    and three hand edits of the rule, named `.cxf.json`. The run agrees with the note's table:
    - `threshold_inclusive` is caught by `threshold_edge`, `value-mismatch` at 900 s;
    - `no_persistence` is caught by `both_open` at 0 s;
    - `late_alarm` survives, as designed.
  - **Goldens:** the fifth golden receipt, `receipts/AHU-0016.mutants.receipt.json`, compared byte
    for byte. The four earlier receipts are byte-identical. `sets/every_field.json` gains a
    `mutants` list, so its canonical golden and `spec_id` are re-derived by the independent Python
    script.
  - **Docs:** the note records the owner's ruling, part 3's readings (for confirmation) and the
    mutant table confirmed by the run. Mutant mode multiplies the loads and frames #561 describes;
    the issue now counts them. The 46 fixture goldens and 422 provenance goldens are
    byte-identical.
- **Vectors, part 2 of 4: bind, replay and compare a vector set, and issue the receipt**
  (GitHub #558, issue #520; [vectors note](docs/design/vectors.md) decisions 3, 6 to 8, 11,
  12, 14, 15, 18 to 26, 31 to 33 and 37). `oce-verify` now depends on `oce-api` and `oce-replay`
  (the leverage rule holds as written) and runs a set: `run_vectors(&set,
  &VectorInputs::new(&cxf), &VerifyOptions)` returns a `VectorRun` with its `Receipt`, or a
  `VerifyError` and no receipt.
  - **Binding**, once per set against a throwaway engine, before any scenario runs: the subject
    loaded (`subject-load-failed` carries the engine's `DiagCode` spellings; load warnings go to
    the receipt, at most 64 with their total), an Enum boundary port refused
    (`enum-port-unsupported`, until #465) and a String one (`unsupported-port-type`), every input,
    output and parameter name resolved by one rule, every value typed by the declared type of what
    it lands on (`InputDefinition::value_type`, `FrameSlots::output_types()`, the parameter's
    declared type): a Real takes an integer token only when a binary64 holds it exactly (`-0` is
    `+0.0`; `9007199254740993` is `value-not-representable`), an Integer refuses `1.0`, a Boolean
    refuses `0` and `1`. A scenario's `params` override the set's by resolved path whatever either
    spelling, two keys of one map on one parameter are `param-path-duplicate`, and the frame
    budget, `(N + 1) * scenarios`, is held to `VerifyLimits::max_total_frames`. Every scenario's
    effective edits are also tried at bind on a freshly loaded engine, so an edit no pass admits is
    `param-refused` before any frame of any scenario runs (owner ruling).
  - **The run**: each scenario on a freshly loaded engine, its parameter edits applied inside one
    halt in passes in ascending path order (lowering both `Reals.Hysteresis` thresholds takes two
    passes; a pass that applies nothing is `param-refused` with the class `param-range`,
    `param-type` or `param-structural`), then one replay on `TimeBase::Grid` with the horizon added
    as an instant and replay's defaults, in chunks of `VerifyOptions::chunk_frames` frames. After
    it, in order: a run-class engine refusal is `run-refused`; any other refused frame fails the
    scenario with one `frame-refused` record (later ticks uncounted, coverage not checked);
    otherwise coverage, then the exact comparison: a Real by its bits, a diagnostic by its class
    path and optional message at its tick. Diagnostic expectations match warnings one to one
    (owner ruling): within a tick, the expectations that name a message pair first, then the
    block-only ones, each taking the earliest free warning it matches, so a second instance's
    equal warning stays unmatched. Unmatched warnings are listed (16, with the total) and never
    fail a scenario. A replay error is `replay-failed` with a cause from a closed table
    (`trace-too-large`, `output-set-changed`, `grid-not-increasing`, `engine-setup`, `source`).
  - **The receipt**: `Receipt { header, body: ReceiptBody }`, `ReceiptBody` closed and
    `#[non_exhaustive]` with its one `Vectors` variant; every field of the note's header, body,
    scenario and failure-record tables, written canonically by `Receipt::to_canonical_json`. A
    `frame-refused` record always keeps the list's last slot, so earlier mismatches cannot push it
    out (owner ruling).
    Values are exact (`-0.0`, a NaN and the infinities as `"0x"` and their 16 hex digits),
    `engine_version` is `CompatibilityDescriptor::oce_api_version`, `timings` are zeros unless the
    caller passes them, and `receipt_id` is `receipt:fnv1a128:` over the canonical receipt with
    `timings` and `receipt_id` removed (`Receipt::computed_receipt_id` recomputes it). A frame
    refusal's class is a kebab-case table held complete by an exhaustive match
    (`ENGINE_REFUSAL_CLASSES`, `engine_refusal_class`).
  - **Errors**: `VerifyError` with a closed `VerifyErrorKind`, a `code()` per kind and
    `VERIFY_ERROR_CODES` (19 codes: the note's bind and run rows without the six mutant rows, which
    arrive with mutant mode, plus `window-uncovered` for a window a run left uncovered), with the
    place, the canonical path, an ambiguous name's candidates and a cause where a kind has one.
    `VerifyLimits` gains `max_recorded_failures` and `max_recorded_warnings` (16 each),
    `max_total_frames` (16,777,216) and `replay` (`ReplayLimits`), lowered and never raised.
  - **`oce-replay`**: the private name rule is the public `resolve_path` over a sorted path list
    (exact path, else the one `.`-boundary suffix, the candidates on ambiguity), and
    `InputMap::resolve` calls it. No behaviour changes; the four canonical trace goldens are
    byte-identical.
  - **Goldens**: the pass receipts of both in-repo library rules (AHU-0016: 217 frames and 216
    instants; AHU-0004: 441 frames), read in place from `crates/oce-api/tests/fixtures/`, a fail
    receipt (`both_open` with its first window ending at 900 s, where the delay fires) and a
    `no_data` receipt, under `crates/leverage/oce-verify/tests/fixtures/receipts/`, compared byte
    for byte and blessed only by `OCE_BLESS_VERIFY`. Each `receipt_id` is checked against a second
    FNV-1a-128 over the golden's text, and is one across two runs, chunk sizes 1, 7 and the whole
    run, and with caller timings. They embed the engine version, so a workspace version bump
    re-blesses them (`.agents/project-facts.md`).
  - The commissioning note's API sketch is amended: `Receipt.body` is `ReceiptBody`. The vectors
    note records part 2's ten readings as ruled ("Part 2's readings"). Follow-ups: #561 (bound a
    run's total work, before part 4) and #563 (record the caps a receipt was written under). The
    46 fixture goldens and 422 provenance goldens are byte-identical.
- **The authoring wire reader refuses a list, or any other type, where an object belongs**
  (GitHub #562, issue #544). `oce-author`'s `from_wire_str` read a JSON list where the wire form
  defines an object: `serde_json` reads a `serde`-derived struct from a list as well as from an
  object, taking the list positionally as the struct's fields, and the strict scan in front of
  `serde` checks syntax, depth, repeated keys and sizes, not shapes. So `"semantic": ["", "", "K",
  "", "", "", [], false]` loaded as the slot it abbreviates and `oce validate` answered `"ok":
  true`; on `development`, 1,765 of the 1,948 objects the new sweep replaces loaded that way (every
  root, sequence parameter, boundary, semantic slot, block and assignment it reaches; the 183
  `{"ref": …}` and `{"member": …}` values were already refused), and a boundary's `type` read
  `{"Real": null}` as `"Real"`. The typed parse now runs through a closed-shape adapter that wraps
  `serde_json`'s deserializer at every depth (`src/wire/closed.rs`): a struct is read from an
  object only, an enum from a string only, and an option never reads `null` as absent, so a struct
  added to the form later is closed without a change to the reader. Each refusal is
  `WireError::WrongType` (`wrong-type` in `oce`), which gains a `path` field naming the offending
  value (`inputs[0].semantic`, `document` for the root) and prints it
  (`invalid type: sequence, expected a SemanticPoint object at inputs[0].semantic, line 19 column
  18`); a boundary `type` of `null`, a number, a boolean, a list or an object, refused as
  `json-syntax` before, is `wrong-type` too. `null` stays refused at every position, since the
  form has no nullable value; the [authoring note](docs/design/authoring-layer.md#wire-form) now
  says so. New sweeps over every wire fixture, the note's example and the 31 importable corpus
  fixtures in the wire form replace each object by the list of its values and each value by every
  JSON type its position does not take, read the allowed types from the published schema, and
  fail if a schema object appears in no fixture; a source scan allows only `deny_unknown_fields`
  and `rename` on the DTOs, because serde's buffered-content attributes (`untagged`, `tag`,
  `content`) would read a struct past the adapter. The importers (`import_cxf`,
  `import_graph_v0`) read a `serde_json::Value` and never fill a derived struct, so they never had
  the hole; sweeps now hold that, and `oce validate`, `emit` and `fmt` refuse each mutant at its
  path. Breaking for pre-1.0 code that builds `WireError::WrongType`, which gains `path`. The
  format stays at revision 1: no fixture, golden or schema byte moves.

- **Vectors, part 1 of 4: the `oce-verify` crate and the one vector format, `oce/vectors/v1`**
  (GitHub #541, issue #519; [vectors note](docs/design/vectors.md) decisions 1 to 5, 8 to 12,
  16 to 18 and 35). A new leverage crate, `crates/leverage/oce-verify` (`publish = false`;
  `schemars` and `serde_json`, with `oce-bless` and `allocation-counter` as dev-dependencies). It
  holds the format and nothing that runs: it loads no engine, replays nothing and writes no
  receipt, so it names neither `oce-api` nor `oce-replay` yet; binding, the run, receipts,
  mutants and the `oce verify` verb are parts 2 to 4.
  - **The reader**, `VectorSet::from_json_bytes(bytes, &VerifyLimits)`: strict JSON under the
    authoring wire profile (nesting 8, lists 65,536, strings 4,096 bytes, no repeated key, no
    control character, no non-finite number, integer tokens within `i64`), read by the crate's own
    cursor with a line and column on every refusal. Every object is closed: a key the format does
    not define is `unknown-key` and is never skipped, which covers `within`, `of`, `when` and
    `mutants` until the format gains them; `null` is never a value and a list is never read as an
    object's members. A root `schema` other than `oce/vectors/v1` is `unknown-schema` before the
    shape is judged, `cxf-library/vectors/v1` included: there is one format and no reader of
    another. A value is a number or a boolean and keeps the kind it was written as (`Literal`:
    `1` is not `1.0`, `-0` is the integer zero); typing waits for the binder.
  - **The rules a shape cannot say**, checked at load. The clock's cadence is decided by
    multiplication (`Clock`): a time is a tick when some integer `k` gives `k * step_s` exactly,
    found by rounding the quotient and testing its neighbours, never by flooring it, so
    `{ step_s: 0.1, horizon_s: 4.3 }` loads and a horizon one ulp away does not. Step lists start
    at exactly `t = 0`, increase strictly and never pass the horizon. Windows are inclusive, lie
    inside the clock and must hold a tick, decided from tick values (a loaded `Window` carries its
    first and last tick). A diagnostic `at_s` is a tick. An integer token in a time position must
    be within ±2^53 (`MAX_TIME_INTEGER`), where every integer is a binary64, or it is
    `integer-out-of-range`; a larger time is written as a real. No name is empty: `empty-name`
    covers a scenario name, an input name, a parameter path, an output name and a diagnostic's
    `block`. The note is amended with both rules, dated 2026-11-10 (review ruling).
  - **Bounds**: `VerifyLimits` (4 MiB, 16,777,216 ticks, 4,096 scenarios, 4,096 expectations per
    scenario, 256 parameters per map), each a typed refusal one past its value, lowerable to zero
    and never raisable (a value above the maximum is read as the maximum). Nothing is materialised
    per tick, and `tests/load_cost.rs` pins the memory a load holds with `allocation-counter`: at
    most 24 bytes per document byte for the densest shape, 4 for step lists and windows.
  - **The canonical form and `spec_id`**: `to_canonical_json` (keys sorted by UTF-8 bytes at every
    depth, two-space indentation, ASCII only, one final line feed) and
    `spec_id() = spec:fnv1a128:<32 hex>` over it, with FNV-1a-128 implemented in the crate.
    **The number-formatting rule is confirmed and written back into the note**, which had marked
    it as recalled from memory: an integer token as a decimal integer (`-0` as `0`); a real with
    the shortest round-trip digits, in plain decimal for zero and `1e-4 <= |x| < 1e16`, otherwise
    `d[.ddd]e[-]N` (`0.0001` and `9.999999999999999e-5`, `9999999999999998.0` and `1e16`, `-0.0`,
    `5e-324`). The thresholds and the exponent spelling stand as the note had them; the layout is
    the crate's own code, compared with Rust's `{:?}` over more than 23,000 values. The note and
    the rustdoc now also state the tiebreak: of the shortest strings that read back (`3e-324`
    through `7e-324` all read back to the smallest subnormal) the one closest to the exact value
    is written, pinned by goldens at the three smallest subnormals and by an exact-integer check
    over 6,000 values. The canonical goldens
    and the `spec_id` literals are derived by a second implementation in Python
    (`tests/fixtures/derive_canonical.py`), never blessed from the code they check.
  - **Errors**: `VectorError` with a closed, `#[non_exhaustive]` `VectorErrorKind`, a kebab-case
    `code()` per kind and `VECTOR_ERROR_CODES` (32 codes, checked against the kinds at compile
    time and pinned by a test that produces each one from a document). They are the note's load
    rows without the three mutant rows (`too-many-mutants`, `mutant-path-invalid`,
    `duplicate-mutant`), which arrive with the `mutants` key in part 3.
  - **The schema**: `schema/vectors.schema.json` (`VECTORS_JSON_SCHEMA`), derived with `schemars`
    from the reader's shapes, regenerated and compared byte for byte (`OCE_BLESS_VERIFY`), walked
    for keywords outside the strict profile, and held to the reader key by key.
  - **The two in-repo vector files are rewritten in place** to the format:
    `crates/oce-api/tests/fixtures/library_rules/AHU-0016/vectors.json` and
    `AHU-0004/vectors.json` change their `schema` line and nothing else, their two SHA-256 rows in
    that directory's README move, and `library_rule_state_continuation.rs` asserts the new tag and
    resolves names at a `.` boundary only. It runs the same scenarios, windows and restart sweep.
  - Tests: 155 in the crate, among them the strict cursor against `serde_json` as a syntax oracle
    over 20,000 mutated documents, the cadence rule against a search over every tick product, a
    10,000-document byte-mutation sweep through the whole load, and every bound at its limit and
    one past it. One of them reads `docs/design/vectors.md` and holds the note's worked example
    equal to its fixture byte for byte, so `scripts/ci/classify-changes.sh` now lists the note as
    a document a test reads: an edit to it runs the determinism and leverage lanes.
  - The workspace has 18 members (10 publishable, eight private); `release.yml`'s comment and step
    name, its digest and byte golden in `scripts/package_policy/` are re-pinned for the new
    private member. The 46 fixture goldens and 422 provenance goldens are byte-identical.
- **Vocabulary v1, part 2: `oce catalog` serves the block vocabulary and `oce vocab` the unit
  scale-factor table** (GitHub #526, issue #500; vocabulary note decisions 12 and 14). `oce-cli`
  now depends on `oce-vocab` (a leverage crate, so the `oce-api`-only rule holds as written).
  - **`oce catalog CLASS`** adds, to each parameter and each resolved port, the vocabulary's
    `description` and the `unit` and `quantity` the CDL source declares; to each parameter a
    `range`; and to the class its typed `notes` and its upstream `links` (the Modelica source at the
    pinned Buildings commit, and the latest-release help page, labelled as possibly drifting from
    the pin). A port reads its connector's text, so `u3` of a `MultiSum` carries the vector
    connector `u`'s. A note is printed as `kind`, `subject` and `text`: its `evidence` is for
    reviewers and is never printed, in text or JSON, which a test holds over every class. The text
    list of `oce catalog` is still one line per class; `oce catalog --json` gives every class the
    same shape as a single one. The report schema stays `oce-report/1`: the change adds keys
    (`description`, `unit`, `quantity` on ports and parameters, `range` on parameters, `notes` and
    `links` on the class) and removes none. A reserved lowering identity has no vocabulary: empty
    strings and `"links": null`.
  - **A range is rendered from the catalog's rules, never stored.** `oce_vocab::parameter_range`
    (and `ParameterVocab::range` in the joined view) turns `oce_api::CatalogEntry::param_rules`
    into one line of text per value rule: a bound (`Ti >= 1e-13`, `delta > 0.0`,
    `pAtm > 0.0 and finite`, `shift is finite`), a relation listed for both parameters
    (`uLow <= uHigh`, `nout * nin <= 1048576`, `0.001 <= h * n <= 0.5`), a relation that only warns
    (`uLow == uHigh warns`) and an element bound (`1 <= extract_<i> <= nin`). Rules about type,
    array shape and port structure render nothing. All 27 rule kinds the catalog uses are named in
    one total `match` and pinned by a test, and every kind of line is checked against what
    `oce_api::class_ports` and a loaded engine accept, refuse and warn about at the boundary value
    and the next `f64` past it. 101 of the 189 parameters have a range (176 lines).
  - **`oce vocab`** adds `scale_factors`, in text and JSON: `min` 60, `h` 3600 and `d` 86400, each
    an exact multiple of `s`. The table is `oce_vocab::SCALE_FACTORS` (with `scale_factor(symbol)`),
    time only; `degC`, `%` and prefixed SI units are not in it. It states the table: the text form
    still refuses `1 h` (`unit-not-base`) until part 3 (#501) reads it, and the output says so
    where an agent reads it: the text heading reads "not accepted as a unit suffix yet", and the
    meaning of `unit-not-base` under `parse_codes`, in text and JSON, names `min`, `h` and `d` as
    not accepted yet. A test fails when the text form starts accepting one.
  - **The text listing is held to the JSON line for line.** `tests/catalog_text.rs` writes the
    text it expects from each class's JSON report and requires the binary's text to be exactly
    that, for the 133 classes that resolve at a table of plain values, so a `unit:` line dropped
    under a port fails for every port that declares one (21 do).
  - **No output cap.** `oce catalog` builds the whole report in memory, for text as for JSON, and
    the catalog's width rules allow one class about 2^21 ports:
    `CDL.Routing.RealExtractSignal` at `nin=1048576` and `nout=1048576` wrote 416 MB and peaked at
    3.1 GB. The README states it; a cap is a separate change.
  - **Carried in from the review of GitHub #511, in `oce-vocab`:** the curated join no longer
    scans a class once per curated entry. Each curated class indexes its subjects once and every
    description and note is a binary search, so the reviewer's pair (one class with 24,000
    connectors, 32,000 notes naming the last) costs about 0.83 million name comparisons where the
    scan made 498 million; a test holds the join to `n log n` in name comparisons, not wall-clock
    time, and the resolved positions are kept so a view searches nothing. The reader's comment
    and test no longer say the list bound "cannot be reached": that holds for an accepted document only, and
    a compact 95,000-item document under the byte bound is read, checked and then refused
    `NotCanonical` (now pinned). A 1,000,000-deep nest is refused where the closed shape ends, in
    both readers, with a typed `VocabError::Json` (now pinned; an open shape would have scanned the
    whole document). The design note says 189 parameters and gives the regeneration command with
    `-p`.
  - Transcripts: nine new (`catalog_true_delay`, `catalog_true_hold_with_reset` and
    `catalog_dew_point`, each as text and `_json`; `catalog_pid`, `catalog_hysteresis_json`,
    `catalog_multisum`) and eleven re-blessed
    (`catalog_class`, `catalog_class_params_json`, `catalog_enum_param`, `catalog_rule_refusal`,
    `catalog_unresolved`, `vocab_text`, `vocab_json`, `help_oce`, `help_catalog`, `help_vocab`,
    `usage_no_arguments`). `oce-api`, the core four, `oce-cxf`, `oce-author` and both vocabulary
    data files are untouched.

- **Vocabulary v1, part 1: the vendored CXF-Core document and the `oce-vocab` crate** (GitHub
  #511, issue #499; design note GitHub #497).
  `third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld` is modelica-json's
  `-o cxf --elementary --cxfCore -p` output over the Buildings `CDL` package at the two recorded
  pins (682,615 bytes; the vendored README records the command, both pins, the date and the
  SHA-256, and says that byte-identity across operating systems and Node versions is unverified,
  so a pin advance re-vendors and re-blesses). The hash manifest gains a
  `generated-cxf-core` bucket of exactly that one file, the tree-SHA constant and the tracked
  `.jsonld` census (now 223; the document's import outcome is one new golden line, a refusal) move
  with it, and `.agents/revendor-upstream.sh` knows the bucket.
  `crates/leverage/oce-vocab` (`publish = false`; `oce-api`, `serde` and `serde_json`, with
  `oce-bless` and `sha2` as dev-dependencies) holds two strict-JSON files in one canonical spelling
  (closed objects, sorted keys, no `null`; a bounded reader that refuses anything else with a typed
  `VocabError`): `data/generated.json`, a description plus the declared Modelica unit and quantity
  for every connector and parameter of the 133 authorable classes, and `data/curated.json`, typed
  notes (`convention`, `pitfall`, `port-order`, `loop`, `units`) and descriptions only where the
  generated one is empty, every entry with `evidence`. `vocabulary()` merges and checks the pair
  against the catalog; `class_vocab(class_path)` joins one class with `class_metadata()` (the
  one-liner, each parameter's type, default and settable flag) and derives its pinned source link
  and its latest-release help link, labelled as possibly drifting from the pin; a resolved port
  name maps to its connector with `ClassVocab::connector_of_port` (`u3` is element 3 of `u`).
  Defaults and ranges are never copied into the data, and `oce-api` is untouched: `catalog()`,
  `class_metadata()` and `CATALOG_JSON` are byte-identical.
  - **The generator is a regenerate-and-diff test** (`OCE_BLESS=1` rewrites `generated.json`). It
    walks the catalog's own names, looks each up in CXF-Core by `@id`, and inverts modelica-json's
    QUDT unit table through a closed pinned table plus the S231 fallback (`1/s`). It refuses, naming
    the class and the subject, a missing node, a node for something pinned as absent
    (`TrueHoldWithReset`, and `MatrixGain`'s `protected` `nin` and `nout`), a malformed node, an
    unknown unit or quantity identifier, and a quantity kind with two inverses on a subject without
    a pinned resolution (`Pressure` also stands for `PressureDifference`; one parameter,
    `SpecificEnthalpy_TDryBulPhi.pAtm`, is resolved and checked against its `.mo` declaration).
  - **Coverage:** 133 classes (132 upstream, with links), 322 connectors (265 named ports and 57
    vector or positional connectors) and 189 parameters (the note's 186 plus the three `TimeTable`
    sources' rule-only `table`), every one described: 505 descriptions generated and six curated
    (`TrueHoldWithReset`'s `u`, `clr`, `y` and `duration`; `MatrixGain`'s `nout` and `nin`); 73
    declared units and 52 quantities. Curation seed: 13 notes over 11 classes (the prototype's port
    order, `delayOnInit` and loop-breaker rules, and a `Discrete.Sampler` pitfall).
  - **Tests:** the regeneration is byte-stable and fails on a renamed port or parameter, a
    removed or added class and an edited file; coverage against the catalog in both directions,
    with every width-driven and positional class resolved at widths 1, 2 and 1,048,576; every
    generated description, unit and quantity found in its vendored `.mo` declaration, and no
    declared unit dropped; each curation rule refused with its typed error; no string in either
    file with an absolute path, a UUID shape, a `modelica://` link or an HTML tag; and every seeded
    note the engine can decide held against a loaded engine (a self-loop through each class with a
    `loop` note, swapped inputs for each `port-order` note, both `delayOnInit` settings, runs of
    frames through `TrueHoldWithReset` and `Sampler`).
  Workspace 17 members (10 publishable, seven private); `release.yml`'s comment and step name, its
  byte pin and the package validator's golden name the new split. Parts 2 (`oce catalog`, #500)
  and 3 (time-unit suffixes, #501) follow.

- **The importer: the in-subset library CXF and the prototype's v0 graph JSON into the
  authoring model** (GitHub #498, issue #496; the [importer note](docs/design/importer.md); closes
  #475, M2 gate item 1). `oce-author`'s `import_cxf(bytes, &ImportOptions)` now returns
  `Imported { sequence, report }` and reads the full flat library dialect: enumeration-typed
  sequence parameters, boundary `min` / `max` converted exactly as the loader converts them (a
  test pins every corpus input bound to the engine's `InputDefinition` bound bit for bit),
  enumeration members and library constants as full member paths resolved through
  `oce_api::enumerations()`, and a constant-package-typed Integer boundary normalised to the
  Integer the engine reads. **Gate item 1 is met:** 31 of the 34 in-subset G36 fixtures import,
  emit, load warning-free and match the committed fixture's canonical content id (their exports
  byte for byte wherever block order agrees); the other 15 are refused with their kind (4
  `nested-composite`, 7 `conditional-component`, 1 `expression-value`, 3 `port-attribute`).
  `ImportError` becomes `{ source, subject, kind }` with a closed, `#[non_exhaustive]`
  `ImportErrorKind` of 29 kinds, each with a stable kebab-case `code()` (`IMPORT_ERROR_CODES`,
  pinned in-crate and each produced by a test), refused in a fixed precedence (nested composite,
  conditional component, expression value, port attribute, name) whatever the node order; the
  provisional `Unsupported { construct }` and `Malformed` variants are gone. `ImportReport` lists
  every dropped property (the root's `@type`, a differing `S231:label`, a parameter's `unit`,
  `quantity`, `displayUnit`, `min` and `max`), every normalisation and every truncated v0 comment
  line. The new `import_graph_v0` reads the frozen prototype's compact block graph under the wire
  form's bounds: `unit` and `description` become comment lines (split at line feeds, controls to
  spaces, truncated at a character boundary within `MAX_V0_COMMENT_LINE_BYTES`) and report
  entries, never a point unit, and the sequence carries `# imported from v0 graph JSON`; string,
  null, object and list values are refused. The prototype's three golden pairs are vendored
  verbatim under `crates/leverage/oce-author/tests/fixtures/v0/` with a `PROVENANCE.md`
  (repository URL, commit `f951346`, `MIT OR Apache-2.0`, the copyright line), and each graph
  loads to the canonical content id of the CXF the prototype wrote. The hostile suite grows: a
  mutation sweep over all 31 fixtures, every emitted golden and the three graphs; every bound,
  member, datatype and v0 refusal with its exact kind; each out-of-subset construct grafted onto an
  importable fixture. New goldens: `tests/fixtures/v0/*.import.txt`; no other golden moved, and the
  every-element emit golden now re-imports to the same bytes. `import_cxf`'s signature and
  `ImportError`'s shape are breaking for pre-1.0 consumers of `oce-author`; none outside the crate
  calls it. The importer note records the choices the note left open under "As landed".

- **Enumeration-typed sequence parameters, boundary bounds and member literals in the authoring
  model** (GitHub #493, issue #492; the [importer note](docs/design/importer.md)'s model changes).
  `oce-author`'s `SequenceParameter::value_type` is a `ParameterType` (`Real`, `Integer`, `Boolean`
  or `Enum(type_name)`, the enumeration's last segment): wire `"type": "SimpleController"`, text
  `param conTyp : SimpleController = SimpleController.PI`; the pinned schema lists a `type` enum of
  the three scalars and every `oce_api::enumeration_types()` row (17 values, never a constant
  package). `Literal::EnumMember` is renamed `Literal::Member(MemberRef)` and covers library
  constants (`OperationModes.occupied`) beside enumeration members, resolved through
  `oce_api::enumerations()`; a constant fits an Integer parameter and the emitter writes the package
  IRI as its `isOfDataType` (importer note, ruling 9), an enumeration parameter its class IRI and
  full member path, as the corpus does. `Boundary` gains `min` and `max` (`Option<Bound>`, an Integer
  or Real literal): wire `"min": []` or `[<number>]` (a second item is
  `WireError::BoundListTooLong`), text `@min` / `@max` after `@displayUnit`, emitted as `S231:min` /
  `S231:max` (a typed `xsd:double` on a Real boundary, a bare integer on an Integer one). Stage 1
  gains four codes (`STAGE_ONE_CODES` is twenty-five): `unknown-enum-type` (an unknown type name or a
  constant package as a type; the engine's code), `invalid-bound` (author-only: a bound on a Boolean
  boundary, a Real on an Integer boundary, an Integer above 2^53 on a Real one, and an Integer
  bound on an Integer boundary outside the engine's `i32` domain, which the engine would narrow
  without a warning: the importer note's decision 6 is amended, and a parity test pins the
  narrowing), `non-finite-bound`
  and `crossed-bounds` (the engine's codes), each pinned by the parity test; a reference to an
  enumeration parameter type-checks by class identity (`parameter-kind-mismatch` otherwise), and the
  builder refuses a non-finite bound (`BuildError::NonFiniteBound`). Tests generate every enumeration
  member and every constant of the facade table through both forms, the emitter and a warning-free
  load; pin each input's loaded domain to its declared bounds bit for bit (the text spelling
  converted as the loader converts it); show an input bound moves the canonical content id and an
  output bound does not; and extend the refusal matrix, the printer's totality cases, the enumerated
  round-trip models, the schema checker and the hostile sweeps (a new wire mutation sweep over the
  every-element bundle). Re-blessed: `schema/sequence.schema.json`, the every-element wire, text and
  emit goldens, `wire/econ_enable.json`, `wire/note_example.json`, `wire/defects.json` and its
  findings golden; the authoring note's wire example gained `"min": [], "max": []`. The minimal
  importer refuses the every-element golden until the importer PR, which unblocks 27 of #475's 36
  fixtures with these model changes; the authoring note carries the dated amendments. The renames
  (`EnumMember` to `MemberRef`, `Literal::EnumMember` to `Literal::Member`, `value_type:
  ParameterType`) are breaking for pre-1.0 consumers of `oce-author`; the `oce` CLI (GitHub #491)
  is the only one.

- **`oce-author` reads the facade's enumeration table** (GitHub #488, issue #468). The pinned
  four-row `ENUM_TYPES` table is deleted: the validator and emitter look an enum parameter's type up
  with `oce_api::enumeration_by_id`, and `tests/enum_member_oracle.rs` loads each member of the
  facade's `SimpleController` row through the engine. A test round-trips every row's class path
  through the emitter's class base (`http://example.org#Buildings.Controls.OBC.`). Findings and
  emitted bytes are unchanged.

- **`oce-replay`, the first leverage crate** (GitHub #462, issue #445). `crates/leverage/oce-replay`
  implements the historical replay note (`docs/design/replay.md`, decisions 1 to 23) above the
  facade, `publish = false`: an `InputMap` resolves source columns to engine input slots once (exact
  path or unique `.`-boundary suffix; ambiguous, unknown, unmapped, doubled, mistyped and stale maps
  are typed errors), and three sources lend rows by slot with `None` for a missing sample —
  `ColumnarSource` (owned typed columns, NaN and cleared validity missing, seconds or epoch
  nanoseconds), `CsvSource<R: Read>` (RFC 3339 instants with an explicit offset against a
  header-only origin) and `StepSource` (change lists as signals). `TimeBase::Recorded` passes times
  through bit for bit; `TimeBase::Grid { t0, step }` ticks at `t0 + k * step` by multiply with
  zero-order hold, a sample current only for its tick interval. `MissingPolicy` (`Refuse` by
  default, `HoldLast { max_age }` holding only observed samples, per-input `Fallback`, `SkipFrame`),
  `OnRefusal` (`Stop` by default, `RecordAndContinue`) and `DuplicateTime` (`Refuse` by default,
  `Allow`) are recorded frame by frame; `ReplayOptions::non_finite` defaults to `Refuse` and is set
  on the owned engine and recorded. `Replay::advance(max_frames)` is a resumable cursor over
  `Engine::execute_slots` (GitHub #459) and `finish` returns the engine. The `Trace` is columnar
  with raw bits: one row per attempted frame with a status byte, outputs fixed by the first accepted
  frame and checked every frame, a dense substitution mask, opt-in inputs and state snapshots,
  sparse diagnostic and refusal tables, and `Trace::canonical_bytes()`; every limit of decision 19
  is a typed error, accepted at the cap and refused one past.
  As built, against the note's sketch (its new "As built" section lists them): column specs carry a
  `ColumnKind` rather than a `ValueType`; `FrameSource` exposes `map_id`, `kind`, `origin` and
  `ignored_columns` rather than `columns()`, and `&mut S` and `Box<S>` are sources; `TimeOrigin` is
  a parsed struct; `StepSource::with_instants` adds evaluation instants with no input change;
  `Replay::reserve` preallocates rows; `Trace::check_coverage` counts only executed rows;
  `max_frames` with frames remaining is `ReplayError::TooManyFrames` and a grid whose ticks stop
  advancing is `ReplayError::GridNotIncreasing`; a missing input that cannot be substituted refuses
  the frame even when another is `SkipFrame`, and the mask records substitutions on skipped and
  refused rows; a refusal stores a closed `EngineRefusal` class in the canonical bytes (the facade's
  message stays in memory), and a `Run`-class refusal stops the run whatever `OnRefusal` says; Real
  NaN from any source, custom ones included, is missing. Decision 21 as built: the facade has no
  enum class-path lookup, so an Enum input records its source-declared class path as an unverified
  label and the canonical bytes carry an Enum output's ordinal with an empty class path. Decision 22
  as built: `CsvSource` tokenizes with `csv-core` (pinned `=0.1.13`, the allocation-free core of the
  `csv` crate) so the column, cell and byte caps bound memory as the bytes arrive; the `csv`
  crate's reader buffered a whole record first (a 100 MB header line of commas reached 3.2 GB in
  review). `allocation-counter` is a new dev-dependency, for the census.
  Evidence: all 46 G36 fixtures through the columnar and step sources equal the named facade path
  bit for bit, and the controller's minute day equals its conformance golden
  (`g36_traces/cooling_only_controller.csv`); four canonical-byte goldens; chunk sizes 1, 7 and N,
  and a mid-run `reserve`, byte-identical; every policy pair with exact status, mask and refusal
  rows; refusal atomicity against a run that never saw the frames; time, mapping, bounds, a custom
  source, and a hostile CSV corpus including 64 and 100 MB floods refused at small peak memory;
  trace bytes equal `rows × bytes_per_frame` for every fixture (the controller: 89 B a frame,
  1,538,009 B for a day at 5 s); and an allocation census: nothing on any quiet frame after the
  first, once the trace columns are reserved; the first frame allocates the output columns;
  warning, refusal and snapshot frames allocate as documented. The leverage rule now allows
  `oce-bless` as a dev-dependency only (authoring note decision 19): `scripts/ci/leverage-members.sh`
  reads normal and build edges and dev edges separately, with fixtures for each. The workspace has
  14 members (10 publishable, four private); `release.yml`'s comment and step name, its digest and
  the validator's controls are re-pinned.

- **`oce-author`: the authoring model, wire form, pinned schema and stage-1 validator** (GitHub
  #466, issue #463). `crates/leverage/oce-author` (`publish = false`, `oce-api` only) is M2's first
  crate, built to `docs/design/authoring-layer.md`. The model is one flat `Sequence` of sequence
  parameters, boundary inputs and outputs (with `quantity`, `display_unit` and a closed
  `SemanticPoint` slot), leaf blocks with ordered assignments (a tagged literal or a reference to a
  sequence parameter; array parameters one element at a time under `oce_api::param_element_name`)
  and typed connections, all in authored order; `Identifier` and `ProvenanceId` carry the note's
  grammars, and `SequenceBuilder` refuses what it can see without the catalog with a typed
  `BuildError`. The wire form (`from_wire_str`, `from_wire_bytes`, `to_wire_string`) is closed
  serde DTOs with every key required, the five value shapes and `"a.y -> b.u"` connections; a bounded
  lexical pass refuses an oversized document (4 MiB), nesting past 8, a list past 65,536 entries, a
  string past 4,096 bytes, duplicate keys, `NaN`/`Infinity`, integers outside `i64` and control
  characters as typed `WireError`s before the typed parse, and the canonical writer is byte-stable
  (fixed key order, integers bare, reals in the shortest round-trip spelling, ASCII only). The JSON
  Schema is derived with `schemars` 1.2.3 (the only new third-party dependency) with the `class`
  enum from the 133 authorable catalog classes, checked in as `schema/sequence.schema.json`,
  regenerated byte for byte in a test and walked for keywords outside the strict profile.
  `validate` (stage 1, `validate_author_side`; the engine stage arrives with the emitter) reports
  the twenty stage-1 codes with the note's exact strings, sorted by authored position, code and
  detail and deduplicated, using `oce_api::class_metadata` and `oce_api::class_ports` for class,
  parameter, kind, settability (reserved classes only), catalog-rule (the load gate's own checks,
  mapped by `DiagCode::as_str`), arity and port-name judgements. `SimpleController`'s members are
  not published by the facade, so the crate pins the four enumeration types and a test checks the
  table against everything `oce-api` does publish (noted on #455). Goldens: four canonical wire
  bundles (the worked example, an every-element sequence, the note's abridged example and a
  defects bundle) and their finding lists, bless switch `OCE_BLESS_AUTHOR`; a structural schema
  checker agrees with the parser shape by shape, the `SimpleController` table is loaded member by
  member through `Engine::load_cxf`, and a document near the 4 MiB bound validates in near-linear
  time (name indexes built once per run). Every statement carries text-form `Annotations`
  (comments, a blank line before it) and assignments and sequence parameters a unit `suffix`, so
  the text form needs no model change; the wire form and the emitter ignore them, and the model,
  `BuildError`, `Stage`, `Origin`, `Severity` and `Finding` are `#[non_exhaustive]`. Choices the
  note left open: a connection string without exactly one `->` is a `WireError`, a sequence
  parameter's value is a literal (no reference), `-0` reads as `Integer(0)` while `-0.0` keeps its
  sign, a non-finite Real (reachable only through the Rust model) is written `null`, a String value
  the wire cannot carry is `parameter-out-of-range`, and an array element past the configured width
  (`k_3` on `nin = 2`) is not refused until the facade reports unread names (#467). The crate
  relies on the leverage rule from GitHub #462 that allows `oce-bless` as a dev-dependency only.
  The workspace has 15 members (10 publishable, five private); `release.yml`'s comment and step
  name, its digest and the validator's controls are re-pinned.

- **`oce-author`: the emitter, engine-side validation and the library round trip** (GitHub #473,
  issue #464). `emit(&Sequence, &EmitOptions)` writes one flat, single-root CXF document in the
  authoring note's fixed layout and authored order, never sorted: instance IRIs
  `{namespace}{sequence}.{local}` under `urn:oce:author:` or an override that must end in `#`, `/`
  or `:` (the content-id note's last-delimiter rule, GitHub #471), block `@type` under the fixed
  class base `http://example.org#Buildings.Controls.OBC.`, only the assignments the author wrote,
  relation lists always arrays, array parameters in the CXF array form, boundary `unit`, `quantity`
  and `displayUnit` and no semantic record, from a canonical writer; it refuses a stage-1 error
  (`EmitError::Invalid`), a malformed namespace and a document above `MAX_CXF_BYTES` (one byte over
  is refused, the limit itself loads). `validate` now runs stage 2 when stage 1 is clean: it emits,
  loads in a throwaway `Engine::new()` through the receipt path and maps every engine diagnostic
  back through the IRI scheme, every warning an error finding with the engine's code (decision 14),
  `origin = engine`; `connector#N` and other subjects outside the scheme stay on `sequence` with
  the raw subject in `detail`. Two new codes: `document-too-large` and `load-failed`. Stage 1
  gains two rules: a target the connection list repeats is `single-assignment` (pre-empting the
  engine's own refusal, which covers a block output beside a boundary input since GitHub #477),
  and an Integer literal above 2^53 in magnitude on a Real parameter is `parameter-out-of-range`
  (`MAX_EXACT_INTEGER`). A minimal `import_cxf` reads the flat corpus dialect strictly (a key
  written twice or an integer outside `i64` is refused) and refuses everything outside the
  authoring subset with a typed `ImportError`. The parity test emits each stage-1 defect with
  stage 1 bypassed and amends four rows of the note's finding-code table: `duplicate-parameter`
  pre-empts `duplicate-id`, `unknown-enum-literal` pre-empts `grounding-failed`,
  `unknown-parameter` pre-empts nothing (#467) and `unknown-port` pre-empts
  `unresolved-reference`; decision 15 gains the partial array (written element by element under
  the flattened names, no default filled). **Gate item 1 is not yet met:** 4 of the 40 in-subset
  G36 fixtures (6 are nested or conditional, out of subset) import — `cooling_only_system_requests`,
  `generic_time_suppression`, `multizone_vav_relief_fan_group`, `reheat_overrides` — and each
  round-trips to the committed fixture's export identity (`multizone_vav_relief_fan_group` exports
  partially, so it is compared on export bytes plus deferral codes, not a content id); the 36
  others wait on model decisions (boundary or port `min`/`max`, enumeration-typed sequence
  parameters, library enumerations; #475). The comparison re-stamps the corpus namespace
  (`http://example.org#g36.source.`, which ends in `.` and so cannot be an emitter namespace) to
  `urn:oce:library:`; the re-stamp stays after the canonical content id lands, until library
  bundle v2. **#458:** the only flat fixture whose `@graph` order differs from the emitter's
  layout is `multizone_vav_outdoor_airflow_sumzone` (block nodes out of `containsBlock` order
  from the third block), and the four nested fixtures have no flat layout; all five are refused by
  the importer before order matters, so they are excluded with a documented list and a test that
  pins the sumzone mismatch, not compared on loaded models.
  Byte goldens under `tests/fixtures/emit/` (`.cxf.json`, so `oce-cxf`'s `.jsonld` census is
  unchanged; the worked example, the every-element sequence and the four imported fixtures) each
  load warning-free and load to the model's topology; values ground bit for bit through the
  engine (subnormals, `f64::MAX`, `-0.0`, `i64::MIN`/`MAX`, enumeration members, references); the
  permutation classes, the §7.17 seam (only `unit` lines move and the compiled blob is unit-blind
  apart from its content id) and hostile importer input (a bounded mutation sweep over every
  imported document) are tested. Found on the way, and fixed by GitHub #477: a block input driven by
  both a block output and a boundary input loaded without a `single-assignment` refusal (#472);
  the parity test now pins the engine's refusal of it.
- **`oce-author`: the text form, with an idempotent `fmt`** (GitHub #485, issue #482).

  **What it is.** The authoring note's terse line grammar (decisions 1, 3, 12, 13 and 15): a
  hand-written recursive-descent parser and a canonical printer.
  - `parse_text` / `parse_text_bytes` / `fmt_text` return `Result<_, ParseError>`; `print_text`
    returns `Result<String, PrintError>`.
  - `fmt_text` is parse then print, and it is idempotent. It keeps every comment: an end-of-line
    comment moves above its statement, and a comment after the last item of a list or block is
    refused.
  - Parsing is bounded: 4 MiB, 100,000 lines, 8,192-byte lines, 256-byte tokens, 4,096-byte
    strings, 8,189-byte comments, list depth 2, 65,536 statements of one kind.
  - Each malformed construct gets one typed `ParseError { code, location, detail }`, never a
    panic. The thirty-one codes of `PARSE_CODES` are pinned in order, as `STAGE_ONE_CODES` is.
  - Semantic defects stay the validator's.
  - Unit suffixes are base units only: `1 h` is refused as `unit-not-base`, naming vocabulary v1.
  - Lists lower to the catalog's element names.
  - Reals print in the shortest round-trip spelling, and an Integer never becomes a Real.
  - `validate_text` fills `Finding::span` for both stages. A `SourceMap` indexes the subjects once,
    so a document at the statement cap places its findings in linear time. A duplicate is placed
    on the later declaration in model section order; a subject the text does not name keeps
    `None`.

  **The one model change the text form required:** `Sequence::annotations` (header comments) and
  `Sequence::trailing_comments`. The wire form, the schema and the emitter ignore both. The note's
  worked example opens with a header comment, and statement annotations could not hold it.

  **Stage 1 additions** that make every clean model printable:
  - `nan`, `inf` and `infinity` (any case) are refused as declared names (`invalid-name`);
  - a boundary carries at most 16 `@haystack` tags (`MAX_HAYSTACK_TAGS`), so a clean boundary fits
    on one line;
  - strings, `@name` and `@label` with a bidirectional override or isolate are refused.

  **Gate item 2 holds:** wire → text → wire is byte-identical for the three wire bundles and the
  four imported corpus fixtures. The note's worked text example parses to its wire bundle.

  **Deviations from the note and the issue:**
  - The functions are named `parse_text` / `print_text` / `fmt_text`, not `parse` / `print` /
    `fmt`, after `from_wire_str` / `to_wire_string`.
  - The line bound is 8,192 bytes, not 4,096, so the longest string the wire form carries
    (4,096 bytes as written) fits on one line with its assignment.
  - `print_text` is total or refusing. A name, class path, atom, suffix, string, value or
    `extends` id the lexer could not read back, a statement whose printed line would pass 8,192
    bytes, and a document that would pass 4 MiB, 100,000 lines or 65,536 statements of one kind are
    `PrintError::Unspellable`, never text that `parse_text` refuses or reads
    to a different model.
  - `tests/fixtures/wire/defects.json` is excluded from wire → text → wire. It holds a `unit` atom
    with a space and a non-path class, which stage 1 refuses and which `print_text` refuses as
    unspellable.
  - Long arrays print one element or row per line, and a long row one cell per line.
  - Array elements regroup into `[..]` only when the run is every element of the template the block
    assigns: consecutive, from index 1, at least two, a matrix a whole rectangle. Anything else
    prints flattened.
  - `NaN`, `inf` and `Infinity` are refused as values (`non-finite-number`).
  - `-0` reads as the Integer `0`, and a leading `+` or zero is refused rather than normalized
    (stricter than decision 12).
  - `comment-before-close` refuses a comment after the last item of a `(...)` or `[...]`.
  - The empty list is refused (`malformed-list`).
  - The unit-suffix grammar is a Modelica subset: exponents other than zero, a single `/` whose
    right-hand side is the whole denominator (`kg/m.s2` is kg/(m·s²)), no parentheses.
  - Atoms are checked as printable ASCII at parse (`malformed-atom`).
  - Bidirectional overrides and isolates are refused anywhere.
  - A dotted name has no space around its dots.

  **Tests:**
  - canonical bundle texts and `fmt` comment goldens (`OCE_BLESS_AUTHOR`);
  - 48 enumerated models through print and parse;
  - every stage-1-clean fixture and a set of clean models at their field bounds printing within the
    line bound and reading back equal;
  - one test per unspellable value, statements and documents past a bound refused rather than
    printed, and a dirty-model sweep (39 string slots × 26 hostile strings) in which every model
    either refuses or prints text that reads back equal within the bounds;
  - one test per refusal code with its exact location, a mechanical check that every code in
    `PARSE_CODES` is produced by some input, and every bound at its boundary;
  - finding spans and a span-cost test at the statement cap;
  - a deterministic mutation sweep of more than 25,000 mutants, with `catch_unwind` naming each,
    that also requires every mutant that parses to print and parse back unchanged.

  The note's text-form section is amended (dated) with each of these.

- **The `oce` command-line tool** (GitHub #491, issue #489). `crates/leverage/oce-cli` (package
  `oce-cli`, binary `oce`, `publish = false`) is M2 item 4 and the first binary above the facade:
  `docs/architecture.md`'s no-binaries rule now covers the engine crates only (authoring note
  decision 9). `oce emit` validates both stages and writes flat CXF to stdout or atomically to `-o`
  (`--namespace` checked by the emitter), writing nothing on an error finding; `oce validate`
  reports both stages or `--author-side` alone, with spans for text input; `oce fmt` prints the
  canonical text (wire input converted), `--check` answers whether the input is canonical in its own
  form and `--write` rewrites a text file atomically and only on change (both file writes go
  through a uniquely named `create_new` temporary file that never follows a planted link and is
  never more permissive than the target, new files `0600` on Unix, keep the target's permissions, follow a symbolic-link target, and report `changed`, `output` and `bytes`
  only once the write succeeded); `oce catalog` lists the
  classes or describes one with its parameters (type, default, settable) and its ports resolved at
  the default table or at `--param NAME=VALUE`; `oce vocab` prints the keywords, tags, base units and
  every code the tool reports with one line of meaning, and the facade's enumeration and
  constant-package table (`oce_api::enumerations()`, GitHub #488) with each member's value. Arguments are parsed with `clap` (derive,
  pinned `=4.6.7`, no colour), the second of M2's two new dependencies. Input is `.oce` text or
  `.json` wire by extension, `--from text|wire` required for stdin; every read is bounded by the
  form's 4 MiB limit, a file's size checked from its metadata before a byte is read. Stdout carries
  one document per run — the product, or a JSON report (`schema: "oce-report/1"`: `tool`, `command`,
  `input` as given, `ok`, `findings`, `errors`, command keys; sorted keys, LF, no clock, no host
  path) documented in the crate README as the agent-facing contract; a human rendering goes to
  stderr only on a terminal or with `--render always`. Exit codes: `0` yes, `1` no (error findings,
  non-canonical, unresolved ports, unknown class), `2` error (usage, read, parse, size, write). A catalog
  parameter of an enumeration type names its type's class path, and its `--param` value is a member
  name (`PI` or `SimpleController.PI`). Evidence: 59 golden transcripts (exit, stdout, stderr) through the built binary
  for every subcommand × outcome class and every `--help`; a contract test over every report;
  `fmt --check` over every `oce-author` text fixture in place, `fmt` equal to its goldens and
  idempotent; every emitted bundle loads warning-free in a throwaway `Engine` under two namespaces;
  hostile inputs (binary junk, bad UTF-8, a 100 MB sparse file refused from its metadata, an
  over-size stdin, a directory, a missing path, an empty file). 16 workspace members (10
  publishable, 6 private); `release.yml`'s comment and step name re-pinned.
### Verification

- **`rustix` moves from 1.1.4 to 1.1.6 in `Cargo.lock`, clearing RUSTSEC-2026-0486** (GitHub
  #605, issue #598). The advisory (unsound: rustix's xattr functions mark unwritten bytes
  initialized for a zero-length buffer) made `cargo deny check advisories` fail in the daily
  `advisories.yml` run and in `release-gate.yml`'s `cargo-deny (full)` job. The path is a
  dev-dependency only (`rustix` is `oce-cxf`'s Unix dev-dependency), so no shipped build linked it,
  and the per-PR `cargo-deny` job, which checks bans, licenses and sources only, stayed green. Only
  the lockfile moves: rustix's own dependencies and the `Cargo.toml` requirement (`1.1.4`, which
  1.1.6 satisfies) are unchanged, rustix 1.1.6 needs Rust 1.65 against the workspace's 1.97, and no
  ignore entry was added. `cargo deny check bans licenses sources advisories` is clean, with the same
  warnings as before. Not moved: `tools/openmodelica-line-reference/Cargo.lock` and
  `tools/openmodelica-reliefs-reference/Cargo.lock` also pin rustix 1.1.4, but no workflow
  advisory-checks those workspaces, and each lockfile's SHA-256 is bound into recorded OpenModelica
  evidence that only the manual native-arm64 workflows can regenerate (GitHub issue #604).

- **The workflow checker closes five gaps, and the pin-advance row states its real reason**
  (GitHub #564, issue #555; follow-ups from the reviews of GitHub #547 and #557, and an owner
  rulings of 2026-11-10 and 2026-11-11). No workflow or gate command changed; the `full` proof
  row gains two files.
  **Checker.** `check-workflow-gates.sh` now (1) pins the body of `[profile.ci-release-workspace]`
  and of its `.junit` table in `.config/nextest.toml` to the line, so a `default-filter` or any
  other key added to the profile fails instead of narrowing the nightly's one release-codegen
  workspace run; (2) makes each exception in the per-PR/nightly determinism-job comparison
  one-sided: only `pr-gate.yml` may carry the lane filter and only `release-gate.yml` the pinned
  checkout ref, so a per-PR determinism job that pins a ref of its own fails; (3) compares the
  workflow-level `env:` of `pr-gate.yml`, `merge-gate.yml` and `release-gate.yml`, `CHECKOUT_REF`
  aside; (4) end-anchors the presence rules for the determinism cells, their fan-in and the
  Windows cell (new `require_job_line`), so `<command> || true` or a trailing argument added to
  both copies of a shared step fails; (5) pins the release gate's
  `save-if: matrix.arch == 'aarch64'`. It also gains a tripwire, `refuse_failure_masks`, on every
  non-comment line of the three gating workflows: `||` outside a `${{ }}` expression, a line
  ending in `|\` or starting with `|`, a trailing `; true`, `; exit 0` or `&`, `set` with a `+`
  option among its arguments, `shopt -u`, a quoted literal containing `|`, `&`, `;` or `+` inside
  an expression, and a `shell` key in block or flow style that is not the line `shell: bash` (a
  template such as `bash {0}` drops errexit and pipefail). The tripwire is not a proof that no
  step discards a failure: a bare `exit 0`, `cmd && true` on a non-final line, `cmd & wait` and
  `(cmd &)` still pass, and issue #566 tracks them. 52 hostile fixtures, each of which the
  checker let through before the rule that refuses it, and 2 positive ones (305 cases).
  **Pin advance.** The `full` row stays. Its stated reason is corrected in `AGENTS.md`,
  `.agents/project-facts.md`, `docs/ci-and-the-gate.md` and `scripts/ci/proof-row.sh`: the
  pin-guard tests already run per PR (`oce-cxf`'s `g36_catalog_tests` in `crate tests`,
  `oce-blocks`'s `registry::catalog_tests` in the determinism subset); what only `full` or the
  nightly gives a pin advance is `oce-conformance`'s `conformance` binary, three of whose modules
  read the vendored tree and the reference catalog, that crate's `clean_room` unit tests and
  `open_modelica_nand` binary, which pin the vendored `Nand.mo` by path, line and equation, and
  the doctests. "The two files that hold a pinned upstream commit" was false and is reworded:
  nine files write one, the row lists two pin-guard files, and `scripts/ci/test-proof-row.sh`
  now holds the full list and fails when it changes.
  **Proof row.** `.config/nextest.toml` (for its `ci-release-workspace` profile) and
  `scripts/ci/install-wasmtime.sh` (for its default destination) join the `full` row in
  `scripts/ci/proof-row.sh`: only the script's `full` block exercises them (owner ruling of
  2026-11-11). `qemu.yml` and `emulate-firmware.sh`, which have a nightly workflow of their own,
  are named in prose under the dispatch rule, and
  `crates/oce-conformance/Cargo.toml` no longer names `merge-gate.yml` as a runner of
  `--test blob_round_trip`.

- **The release-codegen determinism cells run per pull request again, the merge gate keeps the
  Windows cell alone, and no change owes a local release-codegen run** (GitHub #557,
  issue #556; owner decision of 2026-11-10, closing step 3 of #504). Issue #502 had moved the
  release cells out of `pr-gate.yml` when one took 11 to 18 minutes; with the integration tests
  of `oce-api`, `oce-author`, `oce-cxf` and `oce-conformance` built as a few binaries each
  (GitHub #546, #551, #553, #554) they took 174 s (x86_64) and 181 s (aarch64) in `merge-gate.yml`
  run 42948818576. The per-PR gate took 5 min 11 s on this change's own head (run 42953966045),
  against 2.5 to 4.9 minutes for the seven full-lane runs before it.
  **`pr-gate.yml`.** `determinism-matrix` is `codegen: [debug, release]` again, four native cells,
  and `determinism-compare` again compares portable and target-bound snapshot bytes, the 46
  compiled-schedule blobs and the round-trip recordings across debug and release codegen as well
  as across architectures. Both jobs keep the `core` lane filter, and `CI OK` already needs
  them, so a determinism-lane PR is gated on all four cells and every comparison. The steps are
  `release-gate.yml`'s; only the debug cells save the shared `nextest` rust-cache entry.
  **`merge-gate.yml`** runs one job, `std build and nextest (Windows x86_64, debug)`, under
  `Merge gate OK`; nothing else is merge-only. **`release-gate.yml`** keeps every job (comments
  only, one of them the false "the gate script installs nothing").
  **Local proof.** The `determinism` row is gone: the core four, `oce-cxf`, `oce-api`,
  `Cargo.lock`, the root `Cargo.toml`, `rust-toolchain.toml` and `.cargo/config.toml` owe the
  engine row, `bash .agents/gate.sh`. `scripts/ci/proof-row.sh` names only `docs`, `leverage`,
  `light` and `full`. `bash .agents/gate.sh determinism` stays as a mode, for reproducing a red
  release cell on one host. The `full` row (a pin advance, or `.agents/gate.sh`) and the rule to
  dispatch `release-gate.yml` for a change only the nightly executes are unchanged, and the
  documents now record the owner's confirmation of them (2026-11-10) in place of "to be
  confirmed".
  **Checker.** `check-workflow-gates.sh` requires `codegen: [debug, release]`, the release
  subset, round trip and state vectors and every cross-codegen comparison in `pr-gate.yml`;
  requires the determinism cells and fan-in to run the same steps in `pr-gate.yml` and
  `release-gate.yml` (every non-comment line equal apart from the lane filter, the pinned
  checkout ref and `save-if`); pins `save-if: matrix.codegen == 'debug'` per PR; and holds
  `merge-gate.yml` to exactly the Windows cell and its aggregate, byte-identical to the release
  gate's. Twelve per-PR hostile fixtures and three merge-gate ones replace the twelve merge-gate cell fixtures (251 cases, from 249).
  The product contract moves to revision 29, evidence delivery only (PC-041's limitation: both
  byte identities are compared per pull request). No crate source, test, fixture or golden
  changed.

- **The local proof before a merge is matched to the lane a pull request runs, and the heavy
  release gate runs nightly instead of after every merge** (GitHub #547, issue #545; owner
  decisions of 2026-11-10, which amend issue #502's "the release gate runs on every merge" and
  the standing "run `gate.sh full` before the PR"). Measured on `fdd70c0`: a cold
  `bash .agents/gate.sh full` took 30.1 minutes on an idle 10-core arm64 Mac, 21 of them building
  release-codegen test binaries, about three times per PR; the post-merge `release-gate.yml` run
  42767547196 started 43 minutes after its push and then took 1 h 29 min (`gate (full)` 88.7
  minutes, the full test suite 41.8), while its four determinism cells, both comparison legs and
  the Windows cell finished in under 13 minutes.
  **Local proof.** `.agents/gate.sh` has five proof modes, each running everything the one before
  it runs: `docs` (new; a docs-only PR: the always-on checks, no cargo build), `leverage`, the
  default `light` (the engine lane, now in debug codegen only), `determinism` (new; `light`
  plus the determinism subset and the strict-bit step under release codegen, the two steps
  `light` ran until now) and `full`. A PR owes the row its changed paths select: docs only;
  `crates/leverage/**`, docs and the root `README.md`; anything else; the core four (`oce-model`,
  `oce-expr`, `oce-blocks`, `oce-graph`), `oce-cxf`, `oce-api`, `Cargo.lock`, the root
  `Cargo.toml`, `rust-toolchain.toml` or `.cargo/config.toml`, which owe the release-codegen run;
  and a pin advance (`third_party/**`, `tools/reference-catalog/**`, the two files that hold a
  pinned upstream commit) or `.agents/gate.sh` itself, which owe `full`. The first three rows and
  the core four and `oce-cxf` are the owner's table; `oce-api`, the four build files and the
  fifth row are coordinator decisions of 2026-11-10 from the review of this change, which the
  owner confirmed the same day (GitHub #557 then removed the `determinism` row). A change to `release-gate.yml`, or to anything else only `full` or the
  nightly run executes, also dispatches that workflow on its branch and waits for it before
  merging. `scripts/ci/proof-row.sh` (new, with fixtures in the per-PR `gate behavior
  fixtures` job) names the row from changed paths through the lane classifier, fail-closed, and
  every gate run ends with a `LOCAL PROOF` block naming the row it covered and the row the
  checkout needs against `origin/development`; that block is advice and never changes the exit
  status. A rebase with no conflicts needs `CI OK` on the new head and no local re-run; a rebase
  with conflicts or a fix round re-runs the row. No row runs every crate's suite, so the author
  runs the suites of the crates the PR changes. `full` is also what CI executes nightly. A
  determinism-lane merge needs the latest nightly not red, or its failure already being fixed
  forward. `scripts/ci/test-gate-modes.sh` (new, per PR) executes the script in each mode with
  stubbed children and fails unless the modes nest. Every mode now runs the per-PR `docs` job's
  steps (mdBook install, checker contracts, staging, build, links), which were CI-only.
  **Workflows.** New `merge-gate.yml` runs on every push to `development` and on dispatch, on the
  commit the event names, never cancelled in progress: the determinism matrix in all four native
  cells, its fan-in with the debug-against-release and cross-architecture comparisons, and the
  Windows cell, under an aggregate named `Merge gate OK` (not `CI OK`, which is `main`'s required
  status and must not be satisfiable by this short run on a release PR's head commit).
  `release-gate.yml` no longer triggers on a push to `development`; it runs nightly on the
  `development` tip, on dispatch, on release PRs into `main` and on pushes to `main`, with every
  job it had. A dispatched run now checks out the dispatched ref's head (`github.sha`), as a push
  run does, instead of the `development` tip, so a branch can show the heavy set green before it
  merges; a scheduled run still checks out `development`. The release-codegen workspace suite is
  built once per run, not twice: `test-suite` runs the debug suite and the doctests, and
  `gate (full)` runs the release suite through the executed script under a nextest profile of
  its own, `ci-release-workspace` (new in `.config/nextest.toml`), clearing that profile's JUnit
  report before the script and requiring it after; the shared `ci-release` report would not do,
  because the release determinism subset and strict-bit step write it in the same mode. `CI OK` stays the one required status on both
  protected branches; branch-protection settings are unchanged.
  **Checker.** `check-workflow-gates.sh` pins each of the two workflows' events and branch
  filters exactly, their job ids exactly (a heavy job deleted from `release-gate.yml` with its
  `needs:` entry fails; so does a cell, a comparison or the Windows cell leaving `merge-gate.yml`,
  or a heavy job entering it), the three shared job definitions byte for byte between the files,
  the merge gate's aggregate name, checkout ref and concurrency lines, that `branches:` is each
  event's only filter, the nightly cron string, the `gate` job's clear-run-require order, the
  shape of the `full` block of `.agents/gate.sh` (so a workspace step that is dropped, wrapped
  in a condition or prefixed with one fails) and that nothing else names the
  `ci-release-workspace` profile. A required job command that survives only in a comment no
  longer satisfies `require_job_pattern`. Its fixtures gain 79 cases, every one a hostile
  control.
  **wasmtime.** `scripts/ci/install-wasmtime.sh` installs by default into a user cache directory
  (`$OCE_WASMTIME_DIR`, else `${XDG_CACHE_HOME:-$HOME/.cache}/open-control-engine/wasmtime-bin`)
  instead of `target/wasmtime-bin`, which the `cargo clean` at each merge boundary deleted, and
  prints that path for `.agents/gate.sh` (`--print-destination`); the pin and both SHA-256 checks
  are unchanged, and the per-PR wasm32 leg still passes `target/wasmtime-bin` explicitly. The
  script's blob round trip now runs the installer, which re-verifies an installed binary's
  digest, and executes that binary by path, never another `wasmtime` from PATH;
  `scripts/ci/test-install-wasmtime.sh` (new, per PR) holds the destination order.
  The product contract moves to revision 28, evidence delivery only (PC-041's limitation names
  the merge gate). No crate source, test, fixture or golden changed.

- **The root `README.md` has its own lane in the per-PR gate, so a pull request that updates it
  beside leverage or documentation paths no longer runs the determinism lane** (GitHub #507,
  issue #503; owner decision of 2026-11-09). `scripts/ci/classify-changes.sh` emits a fifth output,
  `readme`, true when the root `README.md` changed or `core` is true; the root `README.md` alone
  sets neither `core` nor `leverage` and is not `docs_only`. Nothing else is reclassified:
  `crates/*/README.md` and `third_party/**/README.md` stay `core`, `crates/leverage/**/README.md`
  stays `leverage`, `docs/cxf-composite-subset.md` stays `core`, an unmatched path is `core` and
  empty input runs every lane. The README lane is one job, the existing `facade-contract`
  (`facade contract and Quickstart`), now filtered on `readme` instead of `core` and so still run by
  every engine change. It gains a step that runs `readme_quickstart`, the byte-pin of the README's
  first Rust block against `crates/oce-api/examples/quickstart.rs`, beside the executed Quickstart
  it already ran; before this the byte-pin ran only inside the determinism cells' `oce-api` suite.
  The README's other readers were already in always-on jobs (`scripts/docs/stage.py` and
  `scripts/docs/test_check_links.py` in `docs`, `scripts/product_contract/check.py` and its controls
  in the package/authority/product contract job). `scripts/ci/test-classify-changes.sh` now holds
  that enumeration: it scans the crates, tools, firmware and script trees for sources that name the
  root `README.md` and fails when one is run neither by an always-on job nor by the README-lane job,
  when a recorded job is filtered on another lane or loses the command, and when a recorded
  exception no longer matches; eleven controls (a reader on the `core` lane, three dropped steps,
  an always-on job given a filter, a removed job, four unlisted-reader constructions and a
  non-root README that must not be reported) prove each failure. `ci_ok.py` accepts `readme` as a
  filter lane, requires the output, and refuses `core=true` without `readme=true` and
  `docs_only=true` with it; `check-workflow-gates.sh` accepts the lane name, pins
  `facade-contract=readme`, requires the `readme` output on the `changes` job and requires the
  byte-pin step, its pinned nextest, its report check and the Quickstart execution in that job.
  Their fixtures go from 160 to 170 cases and from 20 to 35 tests: a README-lane job missing from
  `JOB_LANES`, moved back to `core`, made always-on, or stripped of a step each fail. Eight of the
  new `test_ci_ok.py` tests compose the real classifier with `pr-gate.yml`'s own `needs:` and
  `JOB_LANES`, because a pull request that changes CI files runs every lane and so cannot show its
  own filter working: a README-only change runs `facade-contract` alone among the filtered jobs and
  passes `CI OK`, README with a leverage path adds only `leverage-lane`, an engine path runs every
  filtered job, and a failed or unstarted README job fails a README-only change.
  `bash .agents/gate.sh` runs the byte-pin and the executed Quickstart in every mode, `leverage`
  included, so the local mirror of a leverage PR that also edits the README covers what CI runs;
  the facade compiler contract stays in the engine lane there. Before this, GitHub #485 and #498
  (leverage, documentation and `README.md` only) ran the whole determinism lane, about 18 minutes a
  push at the time, where GitHub #493 (no README change) ran in 2. No crate source or golden
  changed.

- **The per-PR gate keeps the debug determinism cells and loses its three long jobs, which move to
  the release gate; the release gate now runs on every merge into `development`** (GitHub #505,
  issue #502; owner decision of 2026-11-09, which amends the plan's "debug and release on every PR"
  for the determinism matrix only). `pr-gate.yml`'s determinism matrix is two native cells, x86_64
  on `ubuntu-latest` and aarch64 on `ubuntu-24.04-arm`, in debug codegen, and its fan-in keeps every
  cross-architecture check: portable snapshot bytes equal, target-bound bytes different, the 46
  compiled-schedule blobs equal and 123329 bytes each, the round-trip recordings equal (92 files
  each), the replay of the x86_64 recording and the refusal of the foreign target-bound snapshot.
  `std-build-windows` and `gate` (`gate (light)`) leave `pr-gate.yml`, `CI OK`'s `needs:` and
  `JOB_LANES`. The strict-bit matrix (four cells) and its eight-capture fan-in, the wasm32 round-trip
  leg, the macOS cell and its comparison, `crate-tests`, the bare-metal cell, the leverage lane and
  every always-on job are unchanged. `gate_scripts` stays a classifier output, informational like
  `docs_only`: a gate-script path still implies `core`, and `ci_ok.py` and
  `check-workflow-gates.sh` now refuse a job filtered on it. `release-gate.yml` gains the
  determinism matrix in all four cells (both architectures, debug and release) with the full
  fan-in — the cross-architecture checks plus portable and target-bound bytes, blobs and round-trip
  recordings equal across debug and release — and the Windows cell, all in its `CI OK`;
  `gate (full)` already covers what `gate (light)` ran. It also triggers on push to `development`.
  Its concurrency group cancels only a superseded release-PR run, so for pushes the run in progress
  finishes and only the newest waiting run is kept, and a push run now checks out the pushed commit
  (`github.sha`) in every job, so the cells and their fan-in build one tree when another merge lands
  meanwhile (a push to `main` therefore tests the pushed commit too, not the branch tip at job
  start). The x86_64 determinism cells there restore the shared `nextest` rust-cache key without
  saving it, so `test-suite`'s superset entry stays the one PRs warm-start from; the arm64 cells
  save. `check-workflow-gates.sh` follows the jobs: `codegen: [debug]` exactly for the per-PR
  determinism matrix, `[debug, release]` for the release gate's and for the strict-bit matrix; the
  release-codegen cell rules, the cross-codegen comparisons and the Windows cell rules apply to
  `release-gate.yml`; the cross-architecture fan-in rules apply to both files and now include the
  blob comparison and its size check; new rules pin the release gate's push branches, the push
  checkout ref, `ref: ${{ env.CHECKOUT_REF }}` on every checkout, both concurrency lines, no
  `continue-on-error` and the two step-condition shapes; the full-suite rules are scoped to the
  `test-suite` job, because the copied cells carry look-alike lines; `pr-gate.yml` still refuses a
  `push` trigger. Its fixtures go from 129 to 160 cases, one or more failing control for each moved
  or new rule, and `test_ci_ok.py` from 18 to 20. Measured on 2026-11-09: the release-codegen cells
  took 809–1101 s (x86_64) and 653–671 s (aarch64), the Windows cell 251–450 s and `gate (light)`
  1540–1600 s, and 69 full-lane runs had a median of 18.3 minutes. What this costs, stated in
  `AGENTS.md`, `CONTRIBUTING.md` and [CI and the gate](docs/ci-and-the-gate.md#what-runs-after-the-merge):
  no per-PR job runs the determinism subset under release codegen, compares a debug artifact with
  a release one, builds on Windows or executes `.agents/gate.sh`. The author's
  `bash .agents/gate.sh` (commands unchanged; comments and closing report updated) runs the subset
  under release codegen on one host and is the pre-merge release-codegen evidence; after merging a
  change that runs the determinism lane, the release-gate run on the merge commit is watched, and a
  red run is fixed forward or reverted before the next determinism-lane merge. Product contract
  revision 24 records the evidence-delivery change in PC-041's limitation; PC-037 is unchanged.
  No crate source or golden changed.

- **`oce-api`'s integration tests build as eight binaries instead of 103, and the determinism
  subset's release-codegen build takes a sixth of the time** (GitHub #546, issue #504; the pilot of
  the owner decision of 2026-11-09). Cargo built every file under `crates/oce-api/tests/` as its own
  binary, and under the release profile (`lto = "thin"`, `codegen-units = 1`) each linked the
  dependency graph again. `crates/oce-api/Cargo.toml` now sets `autotests = false` and lists the
  targets: `facade` holds 86 files as modules and `facade_allocation_census` the 11 that call
  `allocation_counter::measure`, because naming that crate links its counting global allocator
  into a binary and so no test changes the allocator it runs under. `blob_goldens`,
  `readme_quickstart`, `conformance`, `content_id_pin`, `export_content_oracle` and
  `frame_observations` stay their own binaries: a gate step, a workflow or a documented command
  selects each by name. Module files keep their names; a helper several modules of one binary
  share is declared once in its root, and the two lines that declared it in each file became a
  comment and a `use`, so no line moved and the product contract's line anchors still hold. A test
  in a merged file is now `oce-api::facade <file>::<test>`; select one file with
  `-E 'test(/^<file>::/)'` where `--test <file>` was used. `tests/facade.rs` checks that every
  file under `tests/` is compiled into exactly one binary, with controls for a file in no binary,
  one in two and discovery left on. Measured on one 10-core arm64 Mac from a clean `target/`,
  `cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --no-run`: release 406 s to
  61 s wall (2,452 s to 391 s of CPU) and `target/` 391 MiB to 137 MiB; debug 11.8 s to 10.5 s and
  2.0 GiB to 819 MiB. The 718 tests listed before are all listed after under the same module paths,
  plus the two layout tests. No engine source, fixture or golden changed.

- **`oce-author`'s integration tests build as one binary instead of 40, and its release test build
  takes a quarter of the time** (GitHub #551, issues #548 and #504; the second crate after
  `oce-api`).
  `crates/leverage/oce-author/Cargo.toml` sets `autotests = false` and lists one target,
  `authoring`, of which every file under `tests/` is a module. No file needs a binary of its own:
  the crate's bless command names the package, and nothing in `.agents/`, `.github/`, `scripts/`,
  `docs/` or the tests selects a test binary of this crate by name. Of the 37 files that
  declared `mod support;`, 36 now say `use crate::support;` on the same line, with the helper
  declared once in `tests/authoring.rs`, and `import_graph_v0_refusals.rs`, which never used it,
  drops the line; no test body changed. A test in a merged file is now
  `oce-author::authoring <file>::<test>`; select one file with `-E 'test(/^<file>::/)'`.
  `tests/authoring.rs` checks that every file under `tests/` is compiled into exactly one binary,
  reading the root's declarations as the compiler does: `pub mod`, a comment after the semicolon,
  `mod` inside a block comment or a string, a `#[path]` module counted when it names a file under
  `tests/`, and a file named by two roots or by a root and a target, with controls for each, for a
  file in no binary and for discovery left on. No test sets a global allocator, an environment
  variable, a static, the working directory or a temporary file, so none changes meaning in a
  shared binary. Measured on one 10-core arm64 Mac from a clean `target/`, `cargo nextest run
  -p oce-author --locked --no-run`: release 166 s to 41.5 s wall (933 s to 132 s of CPU) and
  `target/` 219 MiB to 122 MiB; debug 15.0 s to 12.2 s and 1.0 GiB to 469 MiB. The 358 tests
  listed before are all listed after under the same file and test names, plus the six layout
  tests. No source, fixture or golden changed.

- **`oce-cxf`'s integration tests build as 12 binaries instead of 79, and its release test build
  takes about a third of the time** (GitHub #553, issues #549 and #504; the third crate after
  `oce-api` and `oce-author`). `crates/oce-cxf/Cargo.toml` sets `autotests = false` and lists the
  targets: `exchange` holds 68 files as modules, and `fixture_port_order`,
  `fixture_structural_oracle`, `export_golden`, `export_declared_input_attrs`,
  `composite_contract_corpus`, `composite_contract_doc`, `resolve_golden`, `resolve_array`,
  `resolve_array_expression`, `vendored_corpus_delta` and `parameter_grounding_corpus` stay their
  own binaries, because `.agents/gate.sh` (`binary(..)`), a document, a recorded command or the
  file's own bless command selects each by name. No selector changed. Of the 38 files that declared
  `mod bless;`, the 29 now in `exchange` say `use crate::bless;` on the same line, and the four that
  declared `mod render;` say `use crate::render;`, with both helpers declared once in
  `tests/exchange.rs`; no line moved, so the line anchors into this crate's tests still hold, and no
  test body changed. `open_modelica_reliefs_windows_boundary.rs` keeps its `#![cfg(windows)]`, which
  now gates the module: it compiles into `exchange` on Windows only, and the Windows cell in
  `release-gate.yml` runs that binary. A test in a merged file is now `oce-cxf::exchange
  <file>::<test>`; select one file with `-E 'test(/^<file>::/)'`. The layout check
  (`tests/binary_layout/`) is adapted from GitHub #551's and closes the gaps its review found: it
  follows the helper directories a declaration reaches, resolves a plain `mod` in a `#[path]` file
  as the compiler does, refuses a `cfg_attr` path and a declaration inside braces instead of
  guessing, counts a `cfg`-gated declaration as compiled on purpose, and accepts only `autotests =
  false` exactly. No test sets a global allocator, an environment variable, a static or the working
  directory; each golden a bless run writes is written by one file and read by no other, the one
  temporary directory is named for the process and used by one test, and the `git ls-files` call
  only reads, so none changes meaning in a shared binary or under plain `cargo test`, and an
  `OCE_BLESS=1` run of the merged binary rewrites every golden byte-identically. Measured on one
  10-core arm64 Mac from a removed `target/`, `cargo nextest run -p oce-cxf --locked --no-run`:
  release 191 s to 60 s wall (1,424 s to 298 s of CPU) and `target/` 276 MiB to 123 MiB; debug 15.8
  s to 8.3 s and 1.32 GiB to 642 MiB. The 1,001 tests listed before are all listed after under the
  same file and test names, plus the eight layout tests. No source, fixture or golden changed.

- **`oce-conformance`'s integration tests build as eight binaries instead of 90, and its release
  test build takes a sixth of the time** (GitHub #554, issues #550 and #504; the last of the four
  crates).
  `crates/oce-conformance/Cargo.toml` sets `autotests = false` and lists the targets: `conformance`
  holds 83 files as modules, and seven stay their own binaries because a workflow, a gate step or a
  recorded command selects each by name: the strict-bit evidence tests (`strict_bits`,
  `per_block_reals_transcendental`, `per_block_reals_sources_transcendental`,
  `per_block_psychrometrics` and `per_block_utilities`, run with `--test` by the strict-bit cells
  and left out of the Windows cell by `binary_id(..)`), `blob_round_trip` and `open_modelica_nand`.
  Neither those seven files nor anything under `tests/strict_bits/` changed, and no selector
  changed: each `--test`, `binary_id(..)` and `test(=..)` selector of this crate lists the same
  tests before and after. The helpers several modules share (`block_harness`, `support`,
  `funnel_band_policy`, `sequences`, `scoped_open_modelica_line`) are declared once in
  `tests/conformance.rs`, and each module says `use crate::<helper>;`, with a comment, on the lines
  that declared it; three modules that declared `block_harness` only for their scoped OpenModelica
  helper now carry a comment there, and `g36_determinism/sequence_inputs.rs` imports its parent's
  point identities with `use super::*;` instead of `use crate::*;`. No line moved and no test body
  changed. A test in a merged file is now `oce-conformance::conformance <file>::<test>`; select one
  file with `-E 'test(/^<file>::/)'`. The layout test reuses `oce-cxf`'s check
  (`crates/oce-cxf/tests/binary_layout/`) through `#[path]` instead of copying it, so its controls
  run here too, and a second test refuses a manifest that folds one of the seven name-selected
  binaries into `conformance`. No test sets a global allocator, an environment variable or the
  working directory; the three temporary paths are named for the process and used by one test
  each; the two statics are `OnceLock` caches of data parsed from an `include_str!`; and the G36
  bless writer (`OCE_BLESS_G36`) writes one golden per sequence, so three bless runs of the merged
  binary under plain `cargo test` rewrote every golden byte-identically. Measured on one 10-core
  arm64 Mac from a removed `target/`, `cargo nextest run -p oce-conformance --locked --no-run`:
  release 270 s to 45 s wall (2,185 s to 304 s of CPU) and `target/` 452 MiB to 156 MiB; debug
  12.7 s to 9.3 s and 2.1 GiB to 668 MiB. The 338 tests listed before are all listed after under
  the same file and test names, with the one ignored test still ignored, plus nine layout tests. No
  `src/` file, fixture or golden changed.

### Documentation

- **Design note for bounding a vector run's work** (GitHub #568, issue #561), ruled by the owner
  on 2026-11-11, with no code. `docs/design/vector-work-budget.md` bounds one `run_vectors` call
  with four budgets, each a simple product:
  - frames (`max_total_frames`, kept at 2^24);
  - compared instants (`max_total_instants`, 2^28);
  - bytes loaded at bind and while scoring mutants (`max_total_load_bytes`, 2^30);
  - frames weighted by document bytes (`max_total_frame_bytes`, 2^40).

  The budgets are checked in one step at bind, after the subject's first load and its name
  resolution and before every other load, so `too-many-frames` now wins over `param-refused`. Each
  refuses with its own code. They are lower-only, as decision 35 states for every limit, and the
  receipt records none of them. The subject's parameter trials are deduplicated by distinct edit
  list. Measured on 139 library and in-repo sets and on synthetic documents up to 8 MiB, today's
  worst case is over 5 hours in `release`. At these defaults it is about one minute, and the
  corpus sits 700x to 6,500x under them. The rejected alternatives are recorded with the ten
  rulings; engine reuse through checkpoints is the follow-up #569, after part 4. The note is
  registered in `docs/README.md` and the book. `docs/design/vectors.md` is amended by the
  implementing PR, which closes #561, because a test reads it.
- **The facade migration page is retired, with the other prose the format reset made false**
  (GitHub #542, issue #531). `docs/facade-migration.md` is deleted: nothing was published to migrate from, and
  its rows still stated diagnostics schema revisions 2 and 3, descriptor revisions advancing to 2
  and an execution-profile schema "revision 2" after every format and schema went back to 1
  (GitHub #518). Its links are repointed at the pages that own the current facts: the README's two
  bullets and its documentation table, `docs/README.md`, the book summary,
  `docs/facade-contracts.md` (serialized admission and load replacement now link to
  `docs/host-responsibilities.md`) and `docs/host-responsibilities.md`. The product contract moves
  to revision 27, traceability and editorial only: PC-003, PC-028 and PC-029 ground on the compiler
  controls, the package validator and the producer-evidence section in place of the retired page,
  and its fulfilled-contraction section now states the source inspection itself, corrected to the
  tree (the only `unreachable!` arms in engine source outside tests are three invariant arms in
  `oce-blocks`; the two the retired page listed in the CXF resolver no longer exist). The
  content-id pin is renamed for what it is: `tests/fixtures/content_id/restamp.tsv` becomes
  `pin.tsv` and its owner test `content_id_restamp.rs` becomes `content_id_pin.rs` (the file's
  `# Owner test:` line moves with the name; all 47 ids are unchanged), and decision 17 of
  `docs/design/content-id.md` is struck with the ruling. `docs/design/vectors.md` decision 33
  states the version rule in place of "`0.4.0` in the tree today", an `oce-author` test comment
  drops "format 2", and `.agents/project-facts.md` lists everything a workspace version bump
  moves (`Cargo.toml`'s workspace dependency versions, `Cargo.lock`, the README sentence and the
  blob note's header table were missing). No behaviour, signature, golden or content id changes.
- **Design note for the canonical content id** (GitHub #471, issue #470).
  `docs/design/content-id.md` fixes, before any code, the one content id that replaces the
  order-bearing `cxf:fnv1a128:` export tag: SHA-256 (via `sha2`) over an `OCECANON` version 1
  encoding of the loaded flat graph, written `oce:canon1:<64 hex>` and minted only by
  `Engine::content_id`. Names are inside the id (instance namespace stripped through the last `#`,
  `/` or `:`, the sequence name kept, whole-IRI fallback rather than refusal); blocks sort by name
  with class path, class signature hash and ground parameter bits, presence being the
  evaluated-or-not flag; connections sort by target then source port; boundary outputs include
  pass-through outputs; boundaries carry type, `quantity`, `unit`, `displayUnit` and an input's
  effective domain; `SemanticPoint` records, `extends`, comments and authored order never enter it.
  It states what equal ids promise (equal outputs and per-block state on every successful frame,
  resting on the two-pass tick and the feedthrough contract; not equal blobs, point inventories or
  snapshot interchange), the canonical element-name refusal that makes sorted parameters sound, the
  surface changes (`ExportReport` loses both id methods and keeps `complete()`, blob format version
  2, compatibility descriptor revision 2 with a `content` line, PC-018/PC-021, the call sites and
  docs), the TSV mapping table for the library re-stamp, and two worked examples with exact byte
  dumps and ids (the second shows that binding a default moves the id). The architect review's
  rulings are recorded in the note. It is registered in `docs/README.md` and the book.
- **Design note for the `oce-author` importer** (GitHub #484, issue #483).
  `docs/design/importer.md` fixes, before the implementation PRs, how flat library CXF and the frozen
  prototype's v0 graph JSON enter the authoring model, and the model changes gate item 1 waits on:
  sequence parameters of an enumeration type (`"type": "SimpleController"`, references checked by
  class identity, lowered as the corpus does; 17 in-subset fixtures), optional `min`/`max` on
  boundary declarations (`@min`/`@max`, `"min": []`; 9 in-subset fixtures; input bounds are the frame
  acceptance domain the engine refuses outside of, not a clamp), and library constants
  (`OperationModes.occupied`, G36 Integer constants rather than enumerations) as member values
  resolved through one facade data table (#468, widened to the G36 enumerations and constant
  packages). A full-construct scan of the 46 G36 fixtures puts 12 outside the M2 subset (4 nested, 7
  conditional, 1 expression), not 6, so the gate denominator is 34; 31 round-trip with the decisions
  and the widened #468, and three with block-port bounds stay refused (#486). It also fixes the
  normalisation of a constant-package-typed Integer boundary, a `#[non_exhaustive]` `ImportError`
  kind with pinned codes and a fixed refusal precedence, an `ImportReport` of dropped properties
  (root-parameter bounds and units), the v0 mapping with its comment rules and three vendored golden
  pairs, the naming and re-stamp rules, the test plan and the order #468, model PR, importer PR. The
  review's rulings on its ten questions are recorded in the note. It is registered in
  `docs/README.md` and the book.
- **Design note for vocabulary v1** (M2 item 6, tracking issue #455). `docs/design/vocabulary.md`
  fixes, before any code, where the block vocabulary comes from and how it is served. A scratch run
  of modelica-json at the recorded pins showed that `-o doc` (the plan's wording) is the G36
  sequence-document generator and yields nothing for elementary classes, while
  `-o cxf --elementary --cxfCore` gives a byte-stable `CXF-Core.jsonld` with a description on every
  connector and public parameter; the note proposes vendoring it at the existing pins and
  generating from it with a regenerate-and-diff test, walking the catalog's names. It describes 262 of 265 named ports,
  all 57 vector connectors and 183 of 186 parameters of the 133 classes, leaving six to curate. The
  data is two strict-JSON files (`generated.json`, `curated.json` with typed notes) in a new
  leverage crate `oce-vocab`; `oce-api`, its catalog JSON, the content id and class signature hashes
  are unchanged. `oce catalog` serves the block vocabulary and `oce vocab` gains a time-only
  scale-factor table, so `1 h` becomes legal with exact scaling and an author-only
  `unit-suffix-mismatch` check (amending authoring decision 13). Gate item 4 (agent-usable) is
  deferred to the milestone that lands the benchmark harness (owner-confirmed), and M2 closes on
  items 1 to 3. The review's rulings on its ten questions are recorded in the note. It is registered
  in `docs/README.md` and the book.
- **Design note for vectors, the verify replayer and receipts** (GitHub #512, issue #508).
  `docs/design/vectors.md` fixes, before any `oce-verify` code, the one vector format
  (`oce/vectors/v1`, changed in place until 1.0.0 by the owner's ruling of 2026-11-09: no importer
  from the old shape, no dual-read path), how a set is bound to a loaded sequence and replayed on
  `oce-replay`, the vector receipt body under the header shared with the commissioning verifier,
  mutant mode and its integer score, the complete error-code table, the `oce verify` verb and the
  in-repo fixtures to rewrite: 37 numbered decisions with their rejected alternatives and a
  normative receipt field table. The owner ruled on 2026-11-09, accepting all eleven questions the
  draft put as recommended, and the rulings are recorded in the note (Real `equals` by bits,
  tolerance names, expected state deferred, warnings
  reported and not failed, a refused frame failing its scenario, the mutant score not gating
  `passed`, the AHU-0016 mutants, zero timings by default, the argument shape, where the in-repo
  replay gate runs, and #460's `FrameSlots::output_types()` moving into M3 so outputs can be typed
  before any frame runs). Checked against the
  tree, it records where the code overrules the issue's outline: a run-time warning carries a class
  path and a message but no code and no instance, so a diagnostic expectation can match only those;
  `Grid` replay runs to the last source row, so a step after the horizon is refused; the replay
  name rule is private and input-only; the catalog has no Real `>=` class. The "vector format v2"
  wording in `docs/design/replay.md`, `docs/design/commissioning.md` and the README's M3 roadmap
  row becomes "the vector format". Nothing is implemented. It is registered in `docs/README.md`
  and the book.
- **The published standard is named, its clauses are cited beside the OBC sections, and the
  coverage claim says what the engine does not execute** (GitHub #539, issue #510; owner rulings
  of 2026-11-09). CDL is published as ANSI/ASHRAE Standard 231-2026, and the README, the
  architecture page and `docs/cdl-coverage.md` now say so. This project has read the standard's
  published table of contents, not its text, and claims no conformance to it: every clause number
  of the standard in the documentation comes from that table, and what the documentation says a
  section says is quoted from the public OpenBuildingControl (OBC) specification. Where a page
  cited "CDL §7.17" for the metadata seam it now cites OBC §7.17 beside clause 5.13 of the
  standard, and says the engine applies that section's rule (none of the metadata affects the
  computation of a control signal) to point lists, trends, tags and semantic records. The
  commissioning verifier follows OBC §12; the standard's table of contents lists no verification
  or conformance clause. The architecture page's seam heading and the diagram's label drop the
  bare section number (the heading's anchor changes; the three design notes that link to it
  follow). The README's "CDL §7.1 resolver" loses a number that was never CDL's, and "CDL §7.7.2"
  and "CDL §7.16" on the architecture and facade-contracts pages become OBC citations.
  `docs/cdl-coverage.md` gains two sections. The first records the clauses, that the standard's
  public page (`data.ashrae.org/standard231`, read 2026-11-09) bases its normative elementary
  blocks on Modelica Buildings Library v12.1.0, that the file list under
  `Buildings/Controls/OBC/CDL` is identical at tag `v12.1.0` and at the vendored pin `a131864`
  (checked 2026-11-09; contents not compared), and that the standard's CXF namespace is
  `http://data.ashrae.org/S231#` on the evidence of OBC §11.3 and modelica-json's
  `CXF-Core.jsonld`, while the `oce-cxf` exporter and the `oce-author` emitter still bind
  `http://data.ashrae.org/S231P#` until issue #527. The second states that the engine executes
  elementary and composite blocks only: an extension block is implemented by an FMU (OBC §7.13
  and §8.7; clauses 5.9 and 6.7 of the standard), FMI is out of scope before 1.0, and an instance
  of an unregistered class with no children is refused with `class-not-found` (read from the
  resolver; no fixture exercises an extension block, and a dedicated refusal code with fixtures
  is issue #537). Documentation only: no behaviour, signature, fixture or golden changes. Left
  for issue #527: `docs/cxf-composite-subset.md` (an engine test reads it), the bare §7.10,
  §7.4.1 and §8.2 citations on other pages, and the citations in crate rustdoc, `Cargo.toml` and
  `AGENTS.md`.

## 0.4.0

Prepared 2026-11-08 on `development`; the release date is the date the `v0.4.0` tag is cut from
`main`. Every workspace member is 0.4.0. Nothing is published to crates.io.

0.4.0 closes milestone M1b: the portable `no_std` core. The core four (`oce-model`, `oce-expr`,
`oce-blocks`, `oce-graph`) build `no_std + alloc` behind a default `std` feature, and their
workspace entries carry `default-features = false` (GitHub #428, issue #397); every `f64` operation
`core` lacks goes through one `libm`-backed `math` module per crate, and clippy refuses the `std`
float methods there (GitHub #431, issue #399); the core is hash-free, and no hash-collection order
reaches a golden, a receipt or snapshot bytes (GitHub #433, issue #398). A loaded executable encodes
on the host into the canonical `OCEB` compiled-schedule blob, and `oce_graph::blob::decode` decodes
it on a `no_std + alloc` target under the same engine version, refusing hostile bytes with typed
errors (GitHub #438, issue #400). The HostTick v1 frame driver moved into the core as
`oce_graph::frame`, and `oce_graph::blob::Executable` is the `no_std` blob execution entry that runs
a decoded blob through it with zero allocations per frame (GitHub #441, issue #401). The
`no-std-build` job became the bare-metal gate cell: the core builds, lints and passes a `cargo tree`
std scan on `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` and `wasm32-unknown-unknown`,
and the `oce-firmware-link` image links for the two bare-metal targets within a size budget per PR
and runs under QEMU nightly (GitHub #449, issue #402). The blob round trip records one host run of
the 46 G36 fixtures' blobs and replays it bit for bit on x86_64, arm64 and `wasm32-wasip1` per PR
(GitHub #451, issue #403). The workspace has 13 members, 10 publishable and three private. The
fixture and Tier-A provenance goldens (`tools/golden-gen/goldens`) are byte-identical to the
`v0.3.0` tag; the blob goldens move only by the engine-version bytes and their CRC (see Release).
The design notes for the M2 authoring layer and the three passes M3 waits on (historical replay,
the commissioning verifier, `oce-diff`) are written (GitHub #442, #443, #446, #447).

### Release

- **Workspace version 0.4.0** (GitHub #452, issue #404). All 13 members and the internal
  path+version table move from 0.3.0. `CompatibilityDescriptor` reports `oce-api-version:0.4.0`,
  so persisted descriptor receipts and replay records from 0.3.0-labelled builds refuse with a
  `Build` mismatch, as the fail-closed policy requires; the `compatibility.txt` and
  `compatibility_export.txt` fixtures, the `CompatibilityDescriptor` doctest and the descriptor
  refusal tests that name the current or a neighbouring version (`compatibility_tests.rs`,
  `replay_codec.rs`) move from 0.3.x to 0.4.x as GitHub #427 did for 0.3.0. New with this release:
  the `OCEB` header carries the encoder's engine version and a decoder accepts only its own, so the
  46 blob goldens under `crates/oce-api/tests/fixtures/blob` are re-blessed with
  `OCE_BLESS_BLOB=1`. In each, exactly two things change: the engine-minor byte at offset `0x0a`
  (3 → 4) and the 4-byte CRC-32C trailer; every other byte, every blob length, the class-signature
  table and the per-fixture run digests (`blob_frame_digests.tsv`) are unchanged.
  `the_worked_example_has_the_design_note_layout` pins version bytes `0, 0, 4, 0, 0, 0`, and the
  design note's worked example shows engine 0.4.0 with its CRC-32C recomputed. The
  `check-no-std.sh` scan fixtures name `v0.4.0`. `tools/golden-gen/goldens` and every numerical
  golden are byte-identical. No catalog, contract-schema, state-format, execution-ABI,
  blob-format or replay-format revision changes. The v0.3.0 sync-back merge (GitHub #430) carried
  no change of its own.

### Execution core

- **One HostTick v1 frame driver, in the core, and the `no_std` blob execution entry**
  (GitHub #441, issue #401; design note decision 11). The frame around `eval_tick` — time checks
  (finite, `|t| ≤ MAX_FRAME_TIME_MAGNITUDE`, nondecreasing, a finite step, representable by every
  stateful block), per-slot input checks (exact type, then the non-finite policy, then the declared
  domain), the accepted-frame sequence, staging into every fan-out target, the single evaluation
  and the previous-time update — moves from `oce-api` into `oce_graph::frame` as a slot-indexed,
  name-free `FrameDriver` with a typed `FrameRefusal`. `MAX_FRAME_TIME_MAGNITUDE` and
  `NonFiniteInputPolicy` move with it; `oce-api` re-exports both, so host code is unchanged. The
  facade keeps name resolution, the unknown/duplicate/missing refusals, the prepared plan and its
  incarnation token, the load and pending-edit preconditions, the durable-restore window, replay
  records and the owned `CompletedFrame`; its refusal order, goldens, replay records, snapshot
  bytes and per-frame allocation census are unchanged, and every existing facade test passes
  unmodified. New: `oce_graph::blob::Executable`, the `no_std + alloc` entry a bare-metal or WASM
  target links — `from_blob(&[u8])`, the I/O table with `input_slot`/`output_slot`,
  `execute_frame(time, &[Value], diagnostics)` by slot through the same driver (default policy
  `Admit`, as on the facade), borrowed outputs by slot, `target_bound`, and the state as raw words
  (`state_words`, `restore_state_words`, refused with a typed `StateWordsRefusal` on a wrong length,
  non-initial words before the first frame, or a region its block's state contract rejects). Its
  rustdoc example is a `no_implicit_prelude` firmware-shaped module over a blob golden,
  compile-tested. Evidence: the dual-path test now runs every G36 fixture's 160 frames through the
  facade, the core driver on a second load and the blob entry, plus the same bad frames (NaN time,
  time going backwards, a wrong type, a non-finite Real under `Refuse`, a value above a bound), and
  compares outputs, refusals, clock, sequence and the whole `RunState` bit for bit after every frame
  and refusal; the facade's run must reproduce a per-fixture digest table
  (`crates/oce-graph/tests/fixtures/blob_frame_digests.tsv`) that `oce-graph`'s new
  `blob_execution` test checks against the entry built `no_std + alloc`, in the same census binary
  that requires zero allocations over all 7,360 frames (decode counted, 6,013 allocations across
  the 46 goldens). `frame_driver_ownership.rs` refuses a facade source that re-implements a frame
  rule; `scripts/ci/check-no-std-entry-closure.sh` requires the `no_std` `oce-graph` closure to hold
  no `oce-cxf`, `oce-api`, `serde_json` or `std`, with controls; both new steps run in
  `no-std-build` and `bash .agents/gate.sh`. The [product contract](docs/product-contract.md)
  advances to revision 20 (grounding and evidence anchors only).
- **The `OCEB` compiled-schedule blob: `Engine::compile_blob` encodes the loaded executable and
  `oce_graph::blob::decode` decodes it on a `no_std + alloc` target** (GitHub #438, issue #400;
  format and decisions in `docs/design/compiled-schedule-blob.md`, contract in
  `docs/compiled-schedule-blob.md`). The blob carries every class with its signature hash, every
  instance with its ground parameters in table order, the frozen block order, the connections and
  the boundary I/O table (typed acceptance domains, fan-out targets, opaque `SemanticPoint` payloads
  that the decoder bounds and never reads), the facade content id (`None`, 32 zero bytes, for the 13
  partial exports) and the engine version, in one canonical little-endian byte order with a CRC-32C
  trailer; no run state and no architecture field. The decoder refuses with a typed `BlobError` —
  never a panic — in a documented order, bounds every count against the remaining bytes before
  allocating, re-instantiates each block from its own registry, checks arity, kind, state layout,
  connection types and directions, the I/O table (finite, uncrossed bounds), emit-before under its
  own `feeds_through`, `MAX_STATE_WORDS` and each block's initial-state CRC, and allocates exactly
  what its module documentation lists (pinned per fixture). A port list longer than any class
  resolves (the new `oce_blocks::MAX_RESOLVED_ARITY`, twice `MAX_RESOLVED_PORT_WIDTH`) is refused
  before anything is sized by it, and connector ownership costs 8 bytes per id until every arity is
  checked, so peak memory is linear in the blob: a hostile million-id port list is refused at 2.0×
  the blob length, and the densest accepted blob holds 26.6× (pinned with bounds). `oce-blocks` gains `class_signature_hash` (FNV-1a-64
  over a canonical class record; a derived default's formula text is excluded) and
  `class_is_target_bound`, both on `CatalogEntry`; the 15-class target-bound list moved there from
  `oce-api`, which now reads the flag (snapshot bytes unchanged). `OcError::Blob` and the blob error
  types are re-exported from `oce-api`. Evidence: 46 blob goldens and the per-class hash table under
  `crates/oce-api/tests/fixtures/blob/`, re-encode and decode→re-encode byte equality, an
  independent test-side writer, the determinism matrix comparing blob bytes across x86_64/aarch64
  and debug/release, a facade-versus-decoded dual-path test comparing every boundary output and the
  whole `RunState` after every tick for all 46 fixtures over about 3.3 hours of model time (with a
  negative control and per-fixture output-variation floors), one typed-refusal test per defect, a
  10,000-case byte-mutation property test, a §7.17 payload-mutation seam test, and a
  hostile-parameter fuzz over every registry constructor. The determinism fan-in also checks each
  blob artifact's size, and `bash .agents/gate.sh full` writes the artifact as the cells do. The
  [product contract](docs/product-contract.md) advances to revision 19 with requirement PC-041 for
  the blob.
- **`oce-model`, `oce-expr`, `oce-blocks` and `oce-graph` build `no_std + alloc` behind a default
  `std` feature** (GitHub #428, issue #397). Each has `default = ["std"]`, `std = ["alloc", …]` and
  `alloc = []`; `--no-default-features --features alloc` builds it `#![no_std]` on `core` and
  `alloc` alone, and a build with neither feature is refused by a `compile_error!`. The default
  build is unchanged: goldens, the cross-architecture portable snapshot and the allocation census
  are byte-identical — the portable snapshot digest stays `2d21ed57…` (SHA-256) and the frame
  allocation census is identical for all five fixtures (arithmetic, delay, feedback, controller,
  assertion). Errors derive `core::error::Error` through `thiserror` with its default
  features off. The workspace `serde` and `thiserror` entries drop their default features (each std
  crate names `std`, and `rc` for `serde`, itself), and the four crates' workspace entries carry
  `default-features = false`, so every std crate that depends on one names `features = ["std"]`.
  `f64::{floor, ceil, trunc, round, sqrt}` are not in `core` on Rust 1.97: every call in the four
  goes through `libm` in all builds — exact IEEE 754 operations, checked against the `std` methods
  bit for bit over boundary values, a 2^20 bit-pattern sweep and a 2^18-case half-integer sweep
  (`oce-blocks/tests/libm_std_parity.rs`) — and `f64::rem_euclid` through a helper that evaluates the standard library's own expression.
  `oce-expr` now depends on `libm`. Two differences without `std`: `oce_blocks::catalog()` is absent
  (its cache is a `OnceLock`), and `oce-expr`'s evaluation-fuel meter is one program-wide slot built
  from `core` atomics instead of a thread-local, so a `no_std` host evaluates from one execution
  context at a time. A `no-std-build` job in the determinism lane of `pr-gate.yml` builds the four
  for `thumbv7em-none-eabihf` and `wasm32-unknown-unknown`, runs clippy `-D warnings` on the first
  and the `oce-expr` unit suite without `std`; `.agents/gate.sh` runs the same commands and fails
  with the `rustup target add` command when a target is missing.
- **Every `f64` operation `core` lacks goes through one `math` module per crate, and clippy refuses
  the `std` float methods in the core four** (GitHub #431, issue #399). `oce-blocks` and `oce-expr`
  each gain a private `math` module re-exporting the pinned `libm` functions (and the
  `rem_euclid` helper, moved there from `source_timetable.rs`); every former `libm::` call in the
  four goes through it, calling the same function, so goldens and the strict-bit captures are
  unchanged. The root `clippy.toml` lists all 37 `std`-only `f64` methods (and their `f32` twins)
  under `disallowed-methods`, each found by a `no_std` probe of the 1.97.1 toolchain — `core` has
  only `abs`, `signum`, `copysign`, `min`, `max`, `clamp`, `recip`, `to_degrees`, `to_radians`,
  `total_cmp` and `midpoint`; `mul_add`, `powi`, `fract` and `div_euclid` are `std`. The
  workspace lint table allows the lint and the four crate roots deny it, so it binds each core
  crate's `src/` tree, unit tests included, while `std` crates and `tools/golden-gen` (whose
  manifest allows it) keep their `std` methods; files under `tests/` are separate crates outside
  the lint, deliberately, because that is where the `std` methods serve as the oracle
  (`libm_std_parity.rs`). Three test-only `std`
  calls move to `math` or an exact constant. `scripts/ci/test-math-lint.sh`, run by the
  `no-std-build` job and `.agents/gate.sh`, re-probes the table, checks the list is total and
  the lint scoped (a core `tests/` file naming `libm::` must be a declared `std` oracle), and
  requires an `x.sin()` mutation in oce-blocks and an `f.sqrt()` mutation in oce-expr to fail clippy.
  `sqrt` stays on `libm` in every build (currently its software routine): 2.3 ns per call slower than `f64::sqrt` on Apple M5, but
  no frame measurement separated it from noise ([benchmarks](docs/benchmarks.md)).

### Verification

- **The blob round trip: blobs encoded on x86_64 run bit-identically on arm64 and on
  `wasm32-wasip1`, per PR** (GitHub #451, issue #403). A new `oce-conformance` suite,
  `tests/blob_round_trip.rs`, loads each of the 46 G36 fixtures through the facade, encodes its
  blob, decodes it with `oce_graph::blob::Executable` and runs the shared 160-frame schedule through
  both, comparing every boundary output by raw bits, every warning in order (source, message, time
  bits) and the raw state words after load and after every frame; it also pins each blob to its
  golden and the entry's run to `blob_frame_digests.tsv`. `OCE_ROUND_TRIP_OUT` records the blobs
  and expected results as a documented, line-oriented artifact (format version 1);
  `OCE_ROUND_TRIP_EXPECT` decodes and runs a recording's blobs on another target and compares the
  run with the recorded one. The reader bounds every file and count and refuses malformed input
  with a typed error naming the file and line, never a panic. In `pr-gate.yml` every determinism
  cell records, `determinism-compare` requires the four recordings identical and replays the
  x86_64 debug recording natively on aarch64, and a new `blob round trip (wasm32-wasip1 under
  wasmtime)` job in the determinism lane replays it on `wasm32-wasip1` under wasmtime 50.0.1,
  installed by `scripts/ci/install-wasmtime.sh` against pinned archive and binary SHA-256 digests
  and run through a cargo target runner (`.cargo/config.toml`, `scripts/ci/wasmtime-runner.sh`).
  `CI OK` requires all three legs. The controls flip one bit of a recorded output, state word
  (after load or after a frame), warning time or blob, change or remove a recorded warning, and
  record `-0.0` or another NaN payload against the produced Real; each must be reported with the
  fixture, frame, slot or index and both bit patterns.
  `bash .agents/gate.sh roundtrip` (also part of `full`) records and replays on the local host and
  on `wasm32-wasip1`, failing with the install command when the target or wasmtime is missing;
  `release-gate.yml`'s `gate (full)` installs both. New facade accessor: `Engine::state_words`
  borrows the raw state words in the layout `Executable::state_words` returns — a verification
  view, not a continuation format. Product contract revision 22 (PC-041 cites the round trip).
  Goldens byte-identical; no core-four or `oce-cxf` source changed.

- **The bare-metal gate cell: the core builds per PR for two bare-metal targets and links into a
  firmware image held to a size budget, which runs under QEMU nightly** (GitHub #449, issue #402).
  `pr-gate.yml`'s `no-std-build` job becomes the bare-metal cell. `scripts/ci/check-no-std.sh`
  builds and lints `oce-model`, `oce-expr`, `oce-blocks` and `oce-graph` `no_std + alloc` on
  `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` (new) and `wasm32-unknown-unknown`, then
  scans each crate's `cargo tree` per target and fails on any `std` feature or host-only crate;
  `scripts/ci/test-check-no-std.sh` proves it fails on `extern crate std;` in `oce-graph` and on a
  `serde/std` that still compiles on wasm32. The new unpublished member `oce-firmware-link`
  (`firmware/link`) embeds the `multizone_vav_supply_fan` blob golden, decodes it with
  `oce_graph::blob::Executable` and runs the shared 160-frame schedule, printing a run digest per
  frame and the verdict against `blob_frame_digests.tsv`; it has no `unsafe` code.
  `scripts/ci/check-firmware-link.sh` builds its `blob-frames` image for both bare-metal targets
  with the new `firmware` profile and holds `.text`/`.rodata`/`.data`/`.bss`, flash and RAM to
  `firmware/link/size-budget.toml` through `scripts/ci/firmware_size.py` (copied with its tests from
  rusty-bacnet); its host tests require the image's schedule to equal `oce-graph`'s test schedule
  bit for bit and every golden to reach its table digest through the image's code. The new
  `qemu.yml` (nightly and dispatch, outside `CI OK`) runs the images on QEMU's `netduinoplus2` and
  riscv32 `virt` machines and requires every line to equal the host reference runner's; both
  targets reproduce the host digests. `bash .agents/gate.sh nostd` and `bash .agents/gate.sh qemu`
  run the cell and the emulation check alone. The [product contract](docs/product-contract.md)
  advances to revision 21: PC-041's limitation and evidence now cite the bare-metal image.
  Goldens are byte-identical.
- **No hash-collection iteration order reaches a golden, a receipt or snapshot bytes** (GitHub
  #433, issue #398). `oce-api/tests/hash_order_independence.rs` loads the 46 G36 fixtures and the
  resolver-contract document on 20 freshly spawned threads, each with independently seeded
  `RandomState` hashers, exports, runs four frames and snapshots. Export bytes, content id, load and
  export receipts, `input_definitions()`, point inventory, resolved model, schedule, topology,
  frame outputs and snapshot bytes must agree across all 20. Four refused documents pin the order of
  load errors and failure receipts the same way. A synthetic `HashMap`-order emitter run through
  the same harness must diverge, so the test cannot pass by reusing one seed; swapping the
  schedule's min-heap, the `input_definitions()` sort or the resolver's diagnostic sort for hash
  order each fails it. `clippy.toml` gains a `disallowed-types` list (`std`'s `HashMap`,
  `HashSet`, `RandomState`, `DefaultHasher`, `BuildHasherDefault`), allowed workspace-wide and
  denied in the roots of `oce-model`, `oce-expr`, `oce-blocks` and `oce-graph`, so it binds only
  those four; `oce-api/tests/core_crates_hash_free.rs` checks that wiring and also refuses
  `hashbrown`, `ahash`, `indexmap` and similar crates there. `clippy::iter_over_hash_type` is
  denied workspace-wide. The audit of `oce-api`, `oce-cxf`,
  `oce-validate` and `oce-store` found every output already canonical. Two resolver
  single-assignment refusals now also push in connector / IRI order (they were already sorted
  before leaving the resolver). `MemStore::list_models` now returns keys sorted rather than in
  `HashMap` order. Goldens are byte-identical. Method-call iteration as a clippy error follows in
  issue #432.

### Documentation

- **Design note for the structural diff (`oce-diff`)** (GitHub #447, issue #437).
  `docs/design/diff.md` fixes, before any code, how two revisions of an authoring model are
  compared: the authored block name is the identity, a class change is a removal plus an addition,
  and a bounded, deterministic rename pass (class and bit-exact parameters as hard gates,
  neighbourhood agreement, mutual-unique acceptance, `exact` or `high` confidence, caps of 2,048
  blocks per side and 65,536 pairs) reports renames without ever affecting `graph_equal`. It
  defines the closed change categories, a parameters section that keeps site retunes apart from
  graph edits, the schema-versioned serde `Diff` with its text and Markdown renderings, the thin
  CXF adapter over `Topology`, same-or-different blob comparison, and `oce diff` exit codes under
  the one `oce` CLI rule (0 yes, 1 no, 2 error). Three worked examples (a site retune; added,
  removed and rewired blocks with one rename; a wholesale rename the diff cannot fully match) show
  the JSON and text output. `docs/design/authoring-layer.md`'s CLI exit codes are aligned with the
  same rule (a parse refusal and an I/O failure exit 2, no exit 3), with a dated review ruling. The
  note is registered in `docs/README.md` and the book.
- **Design note for the commissioning verifier (CDL §12)** (GitHub #446, issue #436).
  `docs/design/commissioning.md` fixes, before any code, the tolerance mode of `oce-verify`: a
  strict-JSON superset of CDL §12.7 Listing 12.1 (LBL specs load unchanged, comments stripped),
  Listing 12.2 point mapping with a closed `units/v1` conversion table outside the engine, a
  faithful Rust port of LBNL funnel's tube construction proven by a differential test against
  `pyfunnel` 2.1.1, §12.7.2 indicator zeroing, zero-order-hold comparison sampling, per-output
  `pass` / `fail` / `no_data` reports, a receipt sharing its header with the M3 vector receipt, and
  `oce verify --commission`. Its worked example uses the Building 33 cooling-coil trends that the
  Modelica Buildings library ships. It states the owner's four decisions, six accepted
  recommendations and sixteen more settled in review, among them exact output names (a key with `*`
  or `?` is an anchored glob) and the `oce` exit-code convention (0 pass, 1 not passed, 2 error).
  The note is registered in `docs/README.md` and the book.
- **Design note for the historical replay API** (GitHub #443, issue #435). `docs/design/replay.md`
  fixes, before any code, the `oce-replay` leverage crate that every consumer (`oce-verify`,
  `oce-py`, `oce-wasm`, `oce-host`, the commissioning verifier) uses to drive the engine from
  recorded or scripted inputs: slot-indexed frame sources after a one-time name-to-slot mapping
  (columnar arrays, a bounded CSV with a column map, step lists), the `Recorded` and `Grid` time
  bases, a missing-sample policy that refuses and stops by default and records every substitution,
  a columnar bit-exact trace (89 B per frame for the G36 controller fixture's outputs) and a
  resumable `advance` cursor for the Python GIL and the browser worker. It states the owner's four
  decisions, six accepted recommendations and thirteen more settled in review, among them the
  `csv` crate inside the crate's own caps; #444 and #445 implement it. The note is registered in
  `docs/README.md` and the book.
- **Design note for the authoring layer (M2)** (GitHub #442). `docs/design/authoring-layer.md`
  fixes, before any code, what `oce-author` and the `oce` CLI are: leverage crates above the facade
  that never evaluate or schedule and reach the engine only as CXF through `Engine::load_cxf`. It
  covers the flat single-root authoring model, the terse text form (grammar, canonical printer,
  parse bounds), the strict-JSON wire form with a `schemars`-derived schema, a two-stage validator
  (author-side checks, then emit and load in a throwaway `Engine`) with a finding-code parity table,
  the fixed-layout deterministic emitter and the CLI's commands, exit codes and JSON output. It
  states the owner's nine decisions and twelve more settled in review, among them a wire `value`
  that is a number, boolean, string, `{"ref"}` or `{"member"}`, and `clap` for the CLI.
  `docs/architecture.md` now limits the no-binaries rule to the engine crates, so leverage crates
  may ship binaries above the facade; the note is registered in `docs/README.md` and the book.
- The contributor-facing docs no longer describe the retired previous host by name (GitHub #439).
  `AGENTS.md`, `CONTRIBUTING.md`, `.agents/project-facts.md` and `docs/ci-and-the-gate.md` keep
  the one fact that still matters, that pull-request numbers from before the October 2026 move
  share numbers with GitHub PRs so merged PRs are cited `(GitHub #N)`, and `CONTRIBUTING.md` now
  names the macOS and Windows observation cells beside the Linux runners.
- The README states where the project is and where it is going (GitHub #434): a status and
  roadmap section (v0.3.0 as M1a, M1b in progress toward v0.4.0, M2–M9 as planned), the
  `no_std + alloc` core and its math and collection discipline under "What it does today", the
  per-PR native strict-bit evidence in place of the retired retained receipt, and documentation
  table rows for the product contract, state compatibility, strict-bit evidence, facade migration
  and the design notes.

## 0.3.0

Prepared 2026-11-08 on `development`; the release date is the date the `v0.3.0` tag is cut from
`main`. Every workspace member is 0.3.0. Nothing is published to crates.io.

0.3.0 closes milestone M1a: cleanup and a pure `Engine`. What left: the compatibility ledgers and
the public-api surface gate (GitHub #412, issue #388); the reserved `oce-flatten`, `oce-extension`
and `oce-docs` crates (GitHub #414, issue #389); the `Store` type parameter on `Engine`, the three
load-time store calls and the verification-only `oce-reference-wal-adapter` (GitHub #415, issue
#390); the separate `oce-store-mem` crate, now `oce_store::MemStore` behind `oce-store`'s default
`mem` feature (GitHub #417, issue #391); and QEMU, with the digest-bound strict-bit receipt
(GitHub #413, issue #392). What became pure: `Engine::new()` builds a plain struct, `load_cxf`
returns `(LoadReport, LoadedModel)` as plain data and calls no storage, `oce-api` has no storage
dependency, and a host that persists does so itself through `oce_store::host::persist_loaded_model`.
The workspace has 12 members, 10 publishable and two private. What CI runs where: the per-PR gate
runs once per change, on the PR (GitHub #411, issue #408); the determinism and strict-bit matrices
run in four native cells each — x86_64 on `ubuntu-latest` and aarch64 on `ubuntu-24.04-arm`, debug
and release — so the slowest per-PR job dropped from 31m33s (run 42439645194) to 12m40s (the x86_64
release determinism cell in run 42482063762); a docs-only PR compiles nothing and finishes in 2m40s
(run 42476084422) and a leverage-only PR in 56s (run 42476081207) (GitHub #418, issue #393); a
macOS arm64 cell checks the portable state snapshot is byte-identical to both Linux architectures'
and a Windows cell builds the workspace and runs its 2,532-test suite (GitHub #425, issue #394); and
the docs jobs cache the verified mdBook binary (GitHub #426, issue #416). The release also carries
the load-time and frame-boundary hardening of GitHub #341 through #386. Fixture, Tier-A provenance,
projection and state-format goldens are byte-identical to the pre-M1a `development` head.

### Release

- **Workspace version 0.3.0** (GitHub #427, issue #395). All 12 members and the internal
  path+version table move from 0.2.0. `CompatibilityDescriptor` reports `oce-api-version:0.3.0`,
  so persisted descriptor receipts and replay records from 0.2.0-labelled builds refuse with a
  `Build` mismatch, as the fail-closed policy requires. The three places that pin that descriptor
  line move with it, one line each, as GitHub #333 did for 0.2.0: the `compatibility.txt` and
  `compatibility_export.txt` fixtures under `crates/oce-api/tests/fixtures` and the
  `CompatibilityDescriptor` doctest. The descriptor refusal tests that name the current or a
  neighbouring version (`compatibility_tests.rs`, `replay_codec.rs`) move from 0.2.x to 0.3.x
  likewise, keeping each case's relation to the current version. These are descriptor text, not
  numerical goldens: `tools/golden-gen/goldens` and every data golden are byte-identical. The
  compiled-schedule blob note's worked example shows engine 0.3.0, with its CRC-32C recomputed.
  No catalog, contract-schema, state-format, execution-ABI or replay-format revision changes.
- **The retained strict-bit receipt binding was retired, not re-captured** (GitHub #413, issue
  #392). The per-PR eight-cell native matrix is the standing strict-bit evidence; `receipts.json`
  is a log of the last green native run, not a gate. M1b (issue #406, closeout issue #404)
  follows: the `no_std` core and the compiled-schedule blob.

### Host facade

- **The engine is pure: `Engine` loses its `Store` type parameter and the three load-time store
  calls, and `load_cxf` returns the resolved model as plain data** (GitHub #415, issue #390). `Engine` is a
  plain struct built by `Engine::new()` (or `Default`); `Engine<S: Store = MemStore>`,
  `Engine::in_memory`, `Engine::with_store`, `Engine::store`, the `oce_api::oce_store` re-export,
  `OcError::Store` and `DiagnosticStage::{StoreRecovery, StoreSave, StoreInputs}` are removed.
  `oce-api` no longer depends on `oce-store` or `oce-store-mem`, and load no longer calls
  `recover`, `save_model` or `resolve_points`, so a refused load has no external effect to
  compensate. `load_cxf` returns `(LoadReport, LoadedModel)` and `load_cxf_with_receipt` returns
  `(LoadReceipt, LoadedModel)`: a `#[non_exhaustive]` plain-data value carrying `model_id`, the
  serde-serializable `ResolvedModel` projection, the `IoInventory`, the semantic warnings and every
  load diagnostic, plus `input_points()` as `(canonical path, value type)`. The resolved-model DTOs
  (`DomainKey`, `ResolvedModel`, `PointDto` and the rest) move verbatim from `oce-store` to
  `oce_model::resolved_model`; `oce-store` re-exports them unchanged and `oce-api` re-exports them
  as `oce_api::DomainKey`, `oce_api::ResolvedModel` and `oce_api::resolved_model`, so neither crate
  depends on the other and their serde bytes are identical. A resolved-model projection
  inconsistency, formerly `OcError::Store`, is now `OcError::Load` with detail prefixed
  `model projection failed:`. The diagnostics schema is revision 3: `Export` moves from rank 10 to
  rank 7 and every other stage keeps its rank. The snapshot restore window (`restore_state` only
  before the first mutation) is snapshot-codec state, not storage, and is unchanged. The
  verification-only `oce-reference-wal-adapter` crate, whose subject was the removed engine
  storage lifecycle, is deleted: the workspace has 13 members, 11 publishable and two private, and
  the release workflow's comment and approval digest are re-pinned. `check-default-no-db.sh` and
  the package validator now refuse any `oce-store*` crate in `oce-api`'s normal graph, the facade
  compiler contract proves each removed name no longer compiles, and `frame_purity.rs` checks the
  manifest, lockfile closure and sources. Load allocates less (the in-memory store's model copy is
  gone); frame and snapshot allocation is unchanged. Product contract revision 18 narrows the
  Store claims. Fixture, provenance, projection and state-format goldens are byte-identical.
- **The reserved `oce-flatten`, `oce-extension` and `oce-docs` crates are deleted, and `oce-api`
  no longer declares the no-op `mem` feature** (GitHub #414, issue #389). The workspace has 14 members, 11
  publishable and three private. `oce-flatten::flatten` returned its input unchanged — the `oce-cxf`
  resolver already lowers composites, grounds parameters and normalizes array parameters — so the
  load pipeline now goes straight from import to attribute unification rather than keeping a no-op
  stage. That removes `OcError::Flatten` and `DiagnosticStage::Flatten`; the diagnostics schema is
  revision 2, whose stage ranks are 0..10 with every remaining stage in the same relative order.
  `oce-extension` (an unconsumed FMI DTO) and `oce-docs` (an `unimplemented!` exporter) had no
  dependents. `oce-api` has no features section: `cargo build -p oce-api` and
  `--no-default-features` build the same thing, and a manifest naming `features = ["mem"]` must drop
  it. The facade compiler contract now checks the single default selection, the package validator
  expects no `oce-api` features and one selection, and the release workflow's comment and approval
  digest are re-pinned for the new 11/3 split. The architecture page, both diagrams, the
  crate lists and the CI notes are updated. Fixture and provenance goldens are byte-identical.
- **Frame times are bounded so elapsed time cannot overflow, and non-finite bounds are refused
  at load** (GitHub #382, issues #366, #372). Finite times whose difference overflowed (t = -1e308
  then +1e308) were accepted by a model without sampled blocks and gave an integrator an infinite
  `dt`, while a model with a sampled block refused them, so acceptance depended on model contents.
  Finite steps alone would not close it: -1e308 → 0 → 1e308 left a Timer reporting an infinite
  elapsed time. Preparation and execution now refuse any time whose magnitude exceeds the new
  `MAX_FRAME_TIME_MAGNITUDE` (`f64::MAX / 4`) with the new `OcError::TimeOutOfRange { now, limit }`,
  after `NonFiniteTime` and before `TimeRegression`, for every model. Any single difference of two
  accepted times is then at most `f64::MAX / 2`; the factor-of-two headroom absorbs upward rounding
  drift in accumulated elapsed time, which a `f64::MAX / 2` limit did not (a five-step schedule
  drove an integrator to `inf`). Checkpoint and durable restore refuse a clock beyond the limit
  (`InvalidBlockState`). The new `OcError::NonFiniteTimeStep { now, prev }`, after
  `TimeRegression`, is kept as a defensive check. Within the limit there is no maximum step.
  Replay records with `|t|` above the limit, which models without sampled blocks used to accept,
  now fail with `TimeOutOfRange` when replayed. Times that a sampled block used to refuse as
  `ModelTimeUnrepresentable` above the limit (for example `f64::MAX`) now report `TimeOutOfRange`.
  Five existing tests were adjusted: three moved their unrepresentable probe from `f64::MAX` to
  1e305, the period-`f64::MAX` clock test now advances to the limit, and the execution preflight
  matrix gained out-of-range, overflowing-step and unrepresentable causes. At load, a NaN or infinite
  `min`, `max` or `nominal` on a Real connector or a boundary input/output declaration — which
  loaded and then refused every frame, because no value compares with NaN — is refused with the new
  `DiagCode::NonFiniteBound` (`non-finite-bound`) error at the attribute-unification stage, before
  unification can compare or propagate it. Non-finite Real input values are unchanged (issue #363 stays open). The
  release-compatibility checker re-selects its current implementation baseline at the change's
  source commit.
- **Hosts can opt in to refusing non-finite Real inputs** (GitHub #382, issue #363). The engine
  had no policy for a NaN or infinite input sample on an unbounded Real input: it reached the
  blocks, where one NaN latched `PID`, `Derivative` and `MovingAverage` state until reload, and
  `Line` and `LimitSlewRate` turned it into a believable finite command. The new
  `Engine::set_non_finite_input_policy(NonFiniteInputPolicy::Refuse)` makes `prepare_frame` refuse
  every non-finite Real boundary input value — NaN of either sign and payload, and both
  infinities, bounded or not — with the new `OcError::InputNonFinite(path)`, naming the canonical
  input; per input it follows `InputType` and precedes `InputDomain`. `execute_frame` rechecks a
  plan against the policy in force, so a plan prepared under `Admit` cannot execute a non-finite
  value after a switch. Block maths is unchanged. `Engine::non_finite_input_policy` reads the
  setting. The default `NonFiniteInputPolicy::Admit` (non-exhaustive) keeps today's behaviour
  byte-for-byte, because the Tier-A goldens and the bound strict-bit conformance evidence feed NaN
  and ±∞ through the facade; the default becomes `Refuse` at the next native-evidence refresh.
  The policy is host configuration like `cxf_byte_limit`: it persists across loads, resumes and
  restores, and no snapshot, checkpoint or replay record carries it. Production hosts are
  recommended to select `Refuse` (see `docs/host-responsibilities.md`). The release-compatibility
  checker re-selects its current implementation baseline at the change's source commit.

### Storage port

- **`oce-store-mem` folds into `oce-store` behind a default `mem` feature, and `oce-store` gains
  the host-side post-load helper** (GitHub #417, issue #391). `oce_store_mem::MemStore` is now
  `oce_store::MemStore`, unchanged in behaviour and tests; `default-features = false` builds the
  ports, DTOs and helper with no `MemStore`. The new `oce_store::host` module puts back, on the
  host's side, the sequence load ran before the engine became pure (GitHub #415):
  `persist_loaded_model(&store, &loaded.model, loaded.input_points())` calls `Durable::recover`,
  then `ModelStore::save_model`, then `PointStore::resolve_points` for every input, refusing a
  handle-count mismatch with `StoreError::Validation`, and returns the input handles; the three
  steps are public on their own as `recover`, `save_model` and `validate_inputs`. It takes only
  the `oce_model::resolved_model` DTO and `(canonical path, value type)` pairs, so `oce-store`
  still never depends on `oce-api` (and `oce-api` still never depends on `oce-store`). It never
  commits and rolls nothing back. Tests pin the call order against a recording `Store` double,
  failure propagation at each step, the mismatch message, the `MemStore` happy path, and — against
  a minimal write-ahead-log fixture in `crates/oce-store/tests/recovery_ordering.rs` — that the
  order is load-bearing: a save made before `recover` is discarded with the uncommitted tail, and
  a handle resolved before `recover` indexes replaced state. The workspace has 12 members (10
  publishable); the `oce-store` suite now runs per PR in the `crate-tests` job;
  `check-default-no-db.sh`, the package validator and the release-workflow byte pin follow the
  new member set.

### CXF import and export

- **Modeled `S231:` properties are read in every JSON-LD key spelling** (GitHub #386, issue
  #383). The importer matched `S231:min`, `S231:max`, `S231:nominal`, `S231:unit` and the other
  21 modeled properties only under the compact key. The same property keyed by its full IRI
  (`"http://data.ashrae.org/S231P#min"`), by another prefix bound to the S231 namespace, or by a
  declared `@context` term fell into the opaque pass-through map, so a bound loaded with no
  diagnostic, was never validated or enforced on frames, and vanished from export. On the
  resolver's working clone, every pass-through key is now expanded against the document
  `@context` (the same expansion identity tokens use) and, when it names a modeled term in the
  document's own `S231` namespace (the S231P namespace when the document binds none), moves into
  the typed field before any other stage reads the node. All 25 modeled terms are covered, structural edges
  included. Compact and expanded spellings give the same model, diagnostics and export bytes;
  export always writes the compact key. A modeled term in any other known S231 namespace — S231P,
  the `…/S231#` namespace upstream modelica-json emits, or either `https:` spelling — is refused as
  `non-subset-construct` in both directions, naming the namespace the document reads modeled keys
  in. Writing one property twice on a node — compact (including an explicit `null` or `[]`) and
  expanded, or two expanded spellings — is refused as `malformed-document` naming both spellings
  rather than picking one, as is a key that names a modeled property only after trimming
  surrounding whitespace, any key written more than once on one `@graph` node (JSON parsing kept
  one value silently; no tracked fixture or vendored translation repeats a key), and an expanded
  value that does not fit the field (the resolver-side
  twin of the parse error the compact key raises). Unmodeled terms and other vocabularies still
  pass through, and the Layer-A DTO
  (`parse_document`/`write_document`) is unchanged and still lossless. New tests re-key every
  modeled property of every tracked fixture to its full IRI and require an identical import
  outcome and export, and check enforcement at the facade (`crossed-bounds`,
  `non-finite-bound`, `InputDomain`).

- **Out-of-range `integer()` bindings, crossed bounds and `S231:nominal` no longer load
  silently** (GitHub #384, issues #374, #378, #379). Three load-time values that were wrong but
  plausible are now refused or carried through:
  - `integer(x)` for a Real whose floor lies outside `[-2^63, 2^63)` — `NaN` and `±inf` included —
    refuses with `ExprError::DomainError` in every evaluation mode instead of saturating
    (`integer(1e300)` loaded as `i64::MAX`, `integer(NaN)` as `0`). At load that is
    `grounding-failed` on the binding's node, for parameters and connector bounds alike.
    `integer(-9223372036854775808.0)` is still exactly `i64::MIN`; `2^63` itself refuses. The
    runtime `CDL.Conversions.RealToInteger` block keeps its pinned saturating conversion on
    purpose: a tick must emit an output. No other float-to-Integer conversion in `oce-expr`
    saturates (`fill`, `size`, `cat` and subscripts take Integer operands only; range counts are
    capped before conversion). The `Modelica.Constants.inf` alias stays `f64::MAX`, now documented
    and pinned as ordinary finite arithmetic (`inf/inf` = 1, `inf-inf` = 0, `inf+1` = `f64::MAX`);
    overflowing it is still refused at load.
  - A bound pair with `min > max` on a connector, a boundary input or a boundary output
    declaration — which loaded and then refused every frame with `InputDomain` — is refused with
    the new `DiagCode::CrossedBounds` (`crossed-bounds`) error at the attribute-unification stage,
    beside `non-finite-bound`. So is a boundary input whose declaration and driven child inputs
    combine to an empty range, and a range that §7.10 propagation would cross (the propagation is
    rolled back) and is reported once per cluster, on its source output. This tightens acceptance:
    internal connectors whose one-sided bounds propagate into an empty range (one member's
    `min = 5`, another's `max = 3`) used to load and run, because the frame enforces bounds only on
    boundary inputs; they are now refused. `min == max` stays legal and admits exactly that value;
    IEEE-equal signed zeros are equal, not crossed; a non-finite pair reports only
    `non-finite-bound`. An undeclared
    Integer bound counts as the CDL Integer limit, so a declared Integer `min` above
    `2_147_483_647` alone is crossed.
  - `S231:nominal` is parsed onto `RealAttrs::nominal` (a modeled `oce_cxf::Node::nominal` field)
    instead of sitting unread in the pass-through map, so the deep gate refuses a non-finite one
    (`non-finite-bound`) and export emits a finite one as a bare number, round-tripping it; before,
    import ignored it with no diagnostic and export dropped it. It is still not unified (R13.4),
    never bounds input values, and is a `malformed-document` error on a non-Real connector.

  No tracked fixture carries crossed bounds, an `integer()` call or `S231:nominal`, and no
  fixture's Integer bound exceeds the i32 range, so no fixture changes acceptance; the import
  corpus is unchanged. The release-compatibility checker re-selects its current implementation
  baseline at the change's source commit.
- **Five hostile CXF load amplifications are now bounded with typed refusals, and an over-large
  state window refuses instead of panicking** (GitHub #381, issue #365). Bounded per load:
  `containsBlock` lowering work (each instance once), inherited-scope memory (linear), array
  parameter elements (2^20 per document), `[S]` state words (2^22 per model) and binding
  evaluation work (2^24 units per evaluation, 2^26 per document). Not bounded: the total memory
  and time of an arbitrary below-cap document — isolation stays a host obligation (PC-004).
  - **State budget.** `oce_graph::allocate_state` now returns `Result` and sizes the `[S]` state
    buffer with checked arithmetic and `try_reserve_exact` against the new
    `oce_graph::MAX_STATE_WORDS` (`1 << 22` words, 32 MiB). `CDL.Discrete.TriggeredMovingMean`
    with `n = 2^62` panicked the load with "capacity overflow"; it is now
    `BuildError::StateTooLarge` (`resource-limit-exceeded`, subject = the block, stage
    `Schedule`), refused before any allocation. The window conversion saturates rather than
    truncating on a narrow `usize`. `Engine::resume` returns the same error when edited windows
    cross the budget, leaving the engine halted with its edits pending.
  - **`CDL.Integers.Stage`** answers its stage search with an exact `O(log n)` binary search
    instead of the source's `O(n)` loop per stage event, so `n = i64::MAX` cannot stall a tick.
    Results are identical to the loop on every input; tests cross-check against the literal loop
    on every threshold, ±1 ulp, signed zeros, infinities and NaN.
  - **Shared children.** A `containsBlock` child reached twice — listed twice by one composite,
    or by two composites — is refused with the new `DiagCode::SharedInstance`
    (`shared-instance`, untagged, subject = the child): a CDL instance has exactly one parent.
    Composite `C_i` listing `[C_{i+1}, C_{i+1}]` previously quadrupled the load every two levels
    (depth 23: about 8.5 s and 3.1 GB). The `rejected/diamond_cycle.jsonld` corpus fixture now
    reports its cycle once, plus one `shared-instance` for the second path, instead of two
    `contains-cycle` diagnostics; `docs/cxf-composite-subset.md` is updated. The published
    composite rule catalog is unchanged.
  - **Array budget.** All preserved array parameters of one document share
    `MAX_DOCUMENT_ARRAY_ELEMENTS` (`1 << 20`, equal to the existing per-parameter cap, so every
    document whose arrays fit one maximal parameter still loads). Four broadcast `p[1048576]`
    parameters in a 1.5 KB document loaded at about 1 GB; the second now refuses with the new
    `DiagCode::ResourceLimitExceeded` (`resource-limit-exceeded`) before allocating.
  - **Scopes and expressions.** Each composite's grounded declarations are one `Arc`-shared,
    hash-indexed frame instead of a copy per leaf, so inherited-scope memory is linear in
    parameters plus leaves (a 1.5 MB document once peaked at 6.8 GB); own-declaration chains sort
    with a heap-driven Kahn order. `oce-expr` charges deterministic work units (one per AST node,
    one per array element built, read or reduced) against `oce_expr::MAX_EVAL_FUEL` (`1 << 24`)
    per evaluation, and the new `oce_expr::with_eval_budget` shares one budget across many
    evaluations; `oce_cxf::import_cxf` runs every binding of a document on
    `oce_cxf::MAX_DOCUMENT_EVAL_FUEL` (`1 << 26`). Exhaustion is the new
    `ExprError::ExpressionTooExpensive`, naming the budget that ran out and surfaced as
    `grounding-failed`. `sum({sum(1:1048576) for i in 1:1048576})`, once extrapolated to about
    23 minutes, refuses in tens of milliseconds; a leaf with 200 bindings of
    `sum({sum(1:2800) for i in 1:2800})` took about 10 s in a release build with only the
    per-evaluation cap (scaling with the binding count) and now refuses in about 50 ms at any count. The most expensive
    single evaluation in the tracked test suites costs 77 units, and the largest non-hostile
    per-document total 101,101.

  No class parameter rule, catalog entry or compatibility fact changes; every tracked fixture and
  golden loads byte-identically. The release-compatibility checker re-selects its current
  implementation baseline at the change's source commit.

- **A declared but unread root boundary input now warns at load** (GitHub #346, issue #339).
  A root `S231:hasInput` declaration whose node exists but that no connection reads was left out of
  `input_definitions()` with an empty load receipt, so a host driving frames from its own point
  list learned of it only from a later unknown-input refusal. Resolution now emits a
  `DiagCode::UnusedBoundaryInput` warning (`unused-boundary-input`, subject = the input's expanded
  `@id`); it reaches the successful load receipt and survives into the failure receipt when a later
  stage refuses. The frame contract is unchanged — the unread input is still not a frame input, and
  it does not re-export. Inputs read through a pass-through, a nested-composite boundary hop or a
  reverse-authored edge stay silent; a root input whose only route ends at a nested input nothing
  reads warns; nested composites' own interfaces, missing nodes, dual-listed input/output IRIs,
  role aliases (already refused as `malformed-document`) and inactive conditional inputs do not.
  Under `deny_warnings` the warning refuses the load. No checked-in G36, conformance,
  composite-contract or vendored fixture emits it; four synthetic test documents that had dropped
  an input's only connection now pin the warning. The release-compatibility checker re-selects
  its current implementation baseline at the change's source commit; policy and rows are
  unchanged.

### Binding expressions

- **Long operator chains are no longer refused as too deep, and `-9223372036854775808` is a
  literal** (GitHub #386, issue #371). The AST depth check counted the length of a
  left-associative chain as nesting, so `a+b+…` with more than 64 terms (and the same for `*`,
  `/`, `-`, `and`, `or`) failed with `NestingTooDeep`. `nesting_depth` now leaves the left operand
  of a `Binary` that is itself a `Binary` at its parent's level, so only real nesting (right
  operands, parentheses, signs, calls, arrays, ranges, subscripts, comprehensions) counts, and a
  chain is bounded by `MAX_EXPR_NODES` (2048 terms) at parse and by the fuel budget at evaluation.
  The evaluator walks a chain's left spine with an explicit stack in exactly the recursive order —
  same fuel charges, same strict-finite checks at every inner node, same first error — so stack
  use stays bounded by the depth limit: a hand-built 100,000-term chain evaluates on a 2 MiB
  thread. The CXF resolver's two expression walkers (declaration ordering and G36 guard
  validation) walk chains the same way. A 2000-operand guard chain that used to be refused at
  parse is now validated operand by operand. Separately, `9223372036854775808` (2^63) was refused
  by the lexer, so `i64::MIN` could not be written; a unary minus applied directly to that literal
  now folds to `i64::MIN`, and only that form — the literal anywhere else, including
  `-9223372036854775808[1]`, is still out of range.

### Block library

- **`CDL.Reals.MovingAverage` now averages over the whole of `delta` however many ticks fall inside
  it** (GitHub #373, issue #364). The block kept at most 64 checkpoints and dropped the oldest when
  more arrived. With more than 64 ticks per window it averaged over only about the last 64 samples
  and warned once. At 1 s ticks the G36 `ReliefFanGroup` and `ReturnFanDirectPressure` sequences,
  which use `delta = 300`, were therefore averaging over about 64 s. A 600 s window with a 0 → 100
  step at t = 640 reported 95.3125 at t = 700. It now reports 6100/600 = 10.1666…, because each
  tick's input covers the gap that ends at that tick. The checkpoint ring is now sized from `delta`
  at build time: `clamp(2·ceil(delta), 2048, 131072)` slots plus 4, which sets a history resolution
  `r = delta/slots`. That gives `r ≤ 0.5 s` for every window up to 65536 s. The full-window divisor
  is now exactly `delta`; it used to be `t - fl(t - delta)`, so other traces can move by a sub-ulp
  amount. The oldest checkpoint is never later than the window start. The output is
  bit-identical to an unbounded history as long as every pair of consecutive tick gaps sums to at
  least `2r`. For a nominal 1 s host with `delta ≤ 65536 s` that holds while each tick stays
  within ±0.5 s of its nominal time. Denser ticks are merged into the newest checkpoint: the
  window still spans `delta`, interpolation inside a merged gap moves `y` by at most
  `r·range/(2·delta)`, and the first merge warns once per instance. A window longer than 65536 s
  keeps its full span at resolution `delta/131072`. **State layout changes:** the region grows
  from 134 words to `6 + 2·(slots + 4)` words: 4110 (about 33 KB) for any `delta ≤ 1024 s`,
  14414 for `delta = 3600`, and at most 262158 (about 2.1 MB). Snapshots stay capped at 64 MiB,
  so a model with a few dozen maximum-size windows runs but cannot be captured; nothing checks
  this at load. The validator now checks the region against the instance's own `delta`. It
  refuses a ring that no longer covers the window start. A snapshot from an earlier build refuses
  at restore on the manifest's state-length comparison, consistent with
  current/current-only continuation. Three new standalone Tier-A goldens (`MovingAverage/*`, 200 to
  600 ticks per window, including the 600 s step) integrate the input piece by piece without
  interpolating `mu`. The engine matches them bit-exactly in `per_block_reals_dynamics.rs`. Per-block
  Tier-A coverage rises to 129 of 133 CDL classes. The release-compatibility checker re-selects its
  current implementation baseline at the change's source commit.

### Verification

- **The compatibility records and the API surface gate are retired until 1.0** (GitHub #412, issue #388). The
  engine is pre-1.0 with no backwards-compatibility promise, so the release-compatibility matrix
  and its checker, the compatibility manifest, the package-publication and public-surface ledgers,
  the dated stability baseline and its tool, and the `cargo public-api` snapshots for `oce-api` and
  `oce-store` are deleted with their tests, docs and dev-dependencies. `release-gate.yml` no longer
  installs a nightly toolchain, and a change to `Cargo.lock` or `crates/*/src` no longer needs a
  "select … as the current candidate" commit. The package validator now reads publication state
  from each crate's `Cargo.toml` and keeps its structural checks (private or registry-ready, one
  shared `oce-api` feature closure with no database or async runtime, approved `release.yml`
  bytes; its `test_validate.py` has 19 tests). The prose guard that scanned docs and rustdoc for
  seven historical false claims lived in the deleted public-surface contract test and is retired
  with the contract. Retired facade names stay refused by the facade compiler controls, which now also cover
  the two removed realtime `OcError` variants. The product contract advances to revision 17 and
  the authority index drops its two ledger rows; the identity glossary moves to the facade
  contracts and the host fallback checklist to the host responsibilities, and a new sweep in
  `export_content_oracle.rs` keeps the manifest test's one behavioural check (complete exports mint
  the FNV-1a-128 of their bytes, 13 partial ones refuse). A surface baseline returns at 1.0.

- **The retained native strict-bit receipt is marked `recapture-pending` for the M1 refactor
  window** (GitHub #409, issue #387). `receipts.json` gains an optional evidence `status` (absent or
  `admitted` keeps the previous behaviour) and a `pending` record naming the reason, the date, the
  closing issue and the superseded receipt's matrix digest. The window closes when GitHub #413
  retires the digest binding, with issue #404 as the milestone closeout. While pending,
  `retained_native_linux_evidence_is_complete_exact_and_source_bound` skips only the comparison of
  captured source digests with the checkout and prints `RECAPTURE_PENDING:` with every drifted
  bound path; the retained captures' numbers, topology, repeats, inventory, provenance and matrix
  digest are still checked, and the per-PR eight-capture comparison and hostile controls are
  unchanged. New controls prove a pending status cannot admit evidence even with exact digests,
  that it never masks a one-bit or repeat-capture drift, and that malformed status records are
  refused. The per-PR strict-bit cells rerun the retained test with its output shown. The
  release-compatibility evidence digests for `matrix.rs` and `receipts.json` are refreshed.
- **`CDL.Logical.Nor`, `CDL.Logical.Pre` and `CDL.Utilities.Assert` now have standalone Tier-A
  goldens** (GitHub #385, issue #371). Before this, the three relied on unit tests, facade contract
  tests and indirect G36-sequence evidence. `tools/golden-gen` now derives four new signal goldens
  from the vendored Buildings sources, citing the `.mo` file and pinned commit in each provenance
  record. `Nor` gets the exhaustive two-input truth table, with `(F,F)` revisited, from `Nor.mo`
  line 15. `Pre` gets two HostTick v1 traces: in the default one `pre_u_start` is `false` and `u` is
  already true on the first tick; in `pre_u_start_true` `u` is false on the first tick. Each first
  tick must emit `pre_u_start`, and later ticks emit the previous tick's input through holds and
  single-tick toggles. Both records carry `execution_profile: "HostTick v1"` and a
  `diverges_from_modelica_event_iteration` note, because a converged Modelica event iteration would
  report `y == u` instead. `Assert` has no output connector, so its golden is a `warning`
  observation column read from `Assert.mo` line 11. A `1.0` means exactly one Warning record per
  evaluation with `u` false, including the first tick; repeats are not suppressed. A new suite,
  `per_block_utilities_assert.rs`, compares that column with each completed frame's diagnostics:
  count, source, message and time bits. It is a separate file because `per_block_utilities.rs` is
  a bound strict-bit source. `per_block_logical.rs` compares `Nor` and both `Pre` traces exactly,
  and the engine matches all four goldens bit-exactly. Per-block Tier-A coverage rises to 132 of
  133 CDL classes; only `CDL.Logical.Sources.Constant` remains on indirect evidence. The CDL
  catalog moves the three classes from `legacy_evidence_exemption` to `golden_manifest`, which
  changes the catalog fingerprint. Tier-A totals rise to 422 provenance records and 420 signal
  goldens; 22 of those signals now check HostTick v1. The summary in
  `docs/verification-evidence.md` had trailed its body by two comparisons since GitHub #356 added two G36
  signals; recounted from the tree, both now say 398 source-semantics comparisons (377 existing
  exact plus 21 qualified-Linux exact).

- **The scheduler, validator, model, CXF and WAL adapter suites, and the docs checks, now gate
  every PR** (GitHub #380, issues #370, #377). Per-PR CI ran nextest only for `oce-api`,
  `oce-blocks` and `oce-expr`, so a regression in `oce-graph`, `oce-validate`, `oce-model`,
  `oce-cxf` or `oce-reference-wal-adapter` surfaced only in the daily release gate. A new
  `crate-tests` job in `pr-gate.yml` runs those five suites in x86_64 debug, beside the determinism
  matrix rather than inside its QEMU-emulated legs; their release-codegen runs stay in the release
  gate. The docs checks in `docs-pages.yml` are path-filtered and not required, and GitHub #373
  merged with them failing. A new `docs` job runs the same sequence on every PR: checker contracts,
  authority literals through mdBook, staging, the mdBook build and the link check.
  `docs-pages.yml` keeps the Pages publish from `main`. `CI OK` needs both jobs, and
  `check-workflow-gates.sh` and its fixtures now require their commands. `.agents/gate.sh` does not
  run them yet because it is a bound source of the retained native strict-bit evidence;
  `.agents/project-facts.md` gives the local commands.
- **golden-gen's own hygiene and its goldens' freshness now gate every PR** (GitHub #360, issue
  #350). `tools/golden-gen` is a standalone cargo workspace, so no workspace command linted or
  tested it, and nothing checked that the checked-in Tier-A goldens are what it emits. The new
  `golden-gen-hygiene` job in `pr-gate.yml`, which `CI OK` needs, runs its `cargo fmt --check`,
  `cargo clippy --all-targets -D warnings` and `cargo test`, then regenerates every golden in
  release and fails on any modified, deleted or untracked file under `tools/golden-gen/goldens`.
  The generator source is reformatted and its clippy findings fixed (a derived `Default`, a
  merged identical branch, iterator loops in place of index loops); two eight-argument golden
  builders carry a scoped `too_many_arguments` allow. Regeneration leaves every golden
  byte-identical. `.agents/gate.sh` does not run the job yet because it is a bound source of the
  retained native strict-bit evidence; `.agents/project-facts.md` gives the local commands.
- **The G36 FreezeProtection heating-coil command now has a continuous-time reference** (GitHub #357, issue
  #344). The 60 s column stays as it is. Its `Ti = 0.5 s` PI controllers run there at
  `k·dt/Ti = 120`, so it only checks the forward-Euler discretization the engine shares, and it
  keeps its `frame_rate_dependence` note, which now points at the new scenario.
  `multizone_vav_freeze_protection_fine_step` runs the same fixture at a 1/16 s frame
  (`k·dt/Ti = 0.125`) for 330 s. Over that window it latches stage 3, resets to stage 2, and
  steps the mixed-air and supply-air temperatures so both PI controllers ramp, saturate, leave
  saturation and hold. The independent golden-gen reference emits `freeze_protection_stage` and
  `heating_coil_command`, which the engine matches bit-exactly.
  A new conformance suite solves the `CDL/Reals/PID.mo` PI with anti-windup in closed form,
  event by event. That solution is exact for these grid-aligned piecewise-constant inputs. The
  suite holds every row within a per-row forward-Euler bound: one-frame truncation errors
  carried through the Euler map's Lipschitz constant. The largest bound is ≈ 0.0099 and the
  largest observed error ≈ 0.0049. The bound rejects the closed form with `Ti` off by 1%, with
  `Ni` off by 5%, and with `yMax = 0.95`. The fine-step stage column must match a schedule
  derived from the `.mo`. The suite also shows the same oracle departing from the 60 s column
  by 1.0, and forward Euler converging to the closed form at first order at `k = 1` and
  `k = 0.37`. At `k = 1` the anti-windup gain forms `1/(k·Ni)`, `k/Ni` and `1/Ni` coincide;
  the CDL PID Tier-A goldens (`k = 0.37`) pin the `k ≠ 1` form. The
  frame-rate guard now surveys every golden scenario, including scenarios that reuse another
  scenario's fixture, and documents the new ratio. Tier-A records go from 413 to 415, and G36
  signal goldens from 133 to 135.

- **The G36 SupplyFan golden now exercises its duct static pressure trim-and-respond**
  (GitHub #351, issue #343). The `multizone_vav_supply_fan` scenario ended at 900 s, but after
  the 360 s fan restart
  the source-default `delTim = 600 s` and `samplePeriod = 120 s` hold the reset until 1080 s, so
  the request steps never moved the setpoint and only the fan PI was covered. The scenario keeps
  the source defaults and its first 900 s unchanged, runs to 1920 s, and adds request and
  duct-pressure steps: the setpoint responds to 140 Pa (capped at `maxRes`) and 143 Pa, trims at
  exactly `numIgnReq` requests to 131 Pa, trims to 119 and 107 Pa, then responds to 125, 143 and
  161 Pa. The independent golden-gen reference adds a `duct_static_pressure_setpoint` column
  (`staPreSetRes.y`), which the engine matches bit-exactly with fan status and speed. A new
  check fails if the reference stops showing a respond, a trim after it, a respond after that,
  and two respond sizes. The oce-api sequence test pins every setpoint hold interval. The
  generator's reset chain now follows `TrimAndRespond.mo`: it publishes `iniSet` until the
  TrueDelay elapses and resets to `iniSet` rather than `maxSet` while the fan is off. Neither
  difference could show in the old scenario, and its first 900 s regenerate byte-identically.
  The engine determinism snapshot is re-blessed for the longer run.

- **The G36 trim-and-respond references now restart through both of the block's switches**
  (GitHub #355, issue #349). golden-gen had three private copies of `Generic/TrimAndRespond.mo`: the
  standalone, SupplyFan and SupplyTemperature oracles. They are now one shared chain modeling
  the TrueDelay, Sampler, UnitDelay and net reset, plus both switches: `swi` publishes `iniSet`
  until the TrueDelay elapses, and `swi2` feeds `iniSet` into the UnitDelay while the device is
  off. The standalone copy had no `swi`, and SupplyTemperature published the reset chain
  directly. Neither difference could show in the old scenarios, and every reference
  regenerated byte-identically before the scenarios changed. The `trim_and_respond_have_hol_false`
  scenario now runs to 2400 s. It responds and trims to 9.1, then turns the device off for
  1260..1379 s, a window holding one sample instant, and restarts between instants. The
  setpoint stays at `iniSet = 10` through the re-armed delay, although the UnitDelay still
  holds 9.1 at the restart. It then resumes from `iniSet`: 10.1, 9.5, 9.6, 9.7.
  `multizone_vav_supply_fan` runs to 3000 s and adds a fan stop at 1980..2099 s, spanning the
  2040 s instant while 161 Pa is held. The setpoint holds 120 Pa until the re-armed delay
  releases at 2820 s, then reads 138 Pa and trims to 126 Pa. The engine matches both references
  bit-exactly. The oce-api tests pin every hold interval. A new funnel check fails if either
  reference loses the restart shape. Removing `swi` or `swi2` from the chain changes both
  references and fails the engine comparison. Both engine determinism snapshots are re-blessed
  for the longer runs.

- **The G36 trim-and-respond references now pin the short-trip reseed boundary and label it**
  (GitHub #356, issue #354). `Generic/TrimAndRespond.mo` documents `iniSet` while the device is
  off, but its graph feeds `iniSet` to the reset only through `swi2` into a `UnitDelay` that
  captures at `samplePeriod` instants. A device-off window holding no instant therefore leaves
  the pre-trip value in the chain. The engine and the reference both follow the graph.
  `trim_and_respond_have_hol_false` now runs to 4920 s with two more trips. A short trip at
  2820..2879 s, strictly between the 2760 s and 2880 s instants, is released at 3600 s from the
  stale 8.8: it reads 8.9, where reseeding would give 10.1. A boundary trip, whose single off
  tick is the 3960 s instant, does reseed: it is released at 4740 s at 10.1, where the stale 7.9
  would give 8.0. The engine matches bit-exactly, the oce-api test pins every hold, and a new
  `g36_trim_and_respond_reseed` guard fails if the reference is changed to reseed on any off
  edge or to skip the reseed at an instant. The standalone, SupplyFan and SupplyTemperature
  references now carry a `diverges_from_g36_intent` note, checked against the vendored wiring,
  and `docs/cdl-coverage.md` states that OCE follows the `.mo` graph, not the prose. The engine
  determinism snapshot is re-blessed for the longer run.

- **G36 Tier-A references now say which ones are not G36 answer keys** (GitHub #353,
  issues #342, #345, #344). Every `tools/golden-gen/goldens/G36/**/*.prov.json` carries three new fields from the
  generator: `sequence_derivation`, `diverges_from_g36_intent` and `frame_rate_dependence`. The
  last two are a note or `null`.
  - `ahu_supply_air_temp_reset` claimed to be an independent re-derivation of
    `SupplyTemperature.mo`, but its inputs (`zone_temp`, `cooling_setpoint`) and its clamped-ramp
    rule are not in that file. It, and the other two fixture-only sequences (`ahu_economizer`,
    `vav_single_zone`), which had the same false claim, are now labelled
    `fixture-local-composition`. They cite only the CDL block `.mo` files whose semantics they
    apply.
  - `multizone_vav_economizer_enable` and the economizer controller reference faithfully
    reproduce pinned `Enable.mo`, which joins the high-limit hysteresis outputs with `Or` and so
    enables the economizer only *above* the cutoff. `multizone_vav_supply_temperature` reproduces
    `SupplyTemperature.mo`'s `cooDowMod k=3` and `0<m<3` mode mapping, which swaps cool-down and
    setup (`coolDown=2`, `setUp=3`). All three now carry `diverges_from_g36_intent` notes. The
    supply-temperature note also says that its golden drives mode 1 only, so the trace never
    exercises the swap. Separately from the `.mo`, its CXF fixture writes the nested
    trim-and-respond parameters as literals where the `.mo` binds them; the literals equal the
    outer values today.
  - `multizone_vav_freeze_protection/heating_coil_command` alternates between 1 and 0 on every
    frame. That comes from forward-Euler integration of a `Ti = 0.5 s` PI at the 60 s frame step,
    which is the same recurrence the engine uses. The column is now marked frame-rate dependent,
    and its `source` no longer claims an independent re-derivation. Seven more signals driven by a
    `Ti = 0.5 s` PI get the same label:
    - three signals of the economizer controller reference, which also flip between limits every
      60 s frame (`k·dt/Ti = 120`);
    - four return-fan signals, at a 1 s frame (`k·dt/Ti = 2`).

    The criterion is `k·dt/Ti ≥ 2`, where forward Euler stops tracking the integrator. PI
    references below it (largest ratio 0.2) are listed as frame-step-insensitive.

  No trace values, CSVs or engine code change. Two new `oce-conformance` suites guard the labels:
  - `g36_reference_provenance_labels` checks:
    - the fields are present and well formed;
    - the fixture-local set equals the catalog's fixture-only sequences;
    - the divergence set matches the reviewed list;
    - each note still holds against the vendored `.mo` or fixture it describes.
  - `g36_reference_frame_rate_labels` checks the frame-rate labels:
    - it recomputes `k·dt/Ti` from each fixture's resolved PI parameters and its golden's time
      grid;
    - it follows the fixture's connections to the outputs each PI reaches;
    - it requires the labels to be exactly the signals an at-threshold PI reaches;
    - it fails on any integrating-PI scenario that has not been reviewed.

### CI and infrastructure

- **The `docs` job and `docs-pages` cache the verified mdBook binary, so a release-CDN outage no
  longer fails them** (GitHub #426, issue #416). `actions/cache` restores `target/mdbook-bin` under
  an exact key (no `restore-keys`); `install-mdbook.sh` is now idempotent and self-verifying, trusting
  an existing binary only if its SHA-256 equals the digest of the extracted executable newly recorded
  in `site/mdbook-checksums.txt`, and otherwise downloading and verifying the archive and the binary.
  `check-workflow-gates.sh` pins the cache step and refuses `restore-keys`;
  `scripts/docs/test-install-mdbook.sh` covers the refuse-a-wrong-binary branch. No second download
  source was added.

- **macOS arm64 and Windows platform cells in the per-PR gate** (GitHub #425, issue #394).
  Three determinism-lane jobs join `pr-gate.yml`, each required by `CI OK` and pinned to the
  determinism lane: `portable snapshot (macOS arm64, debug)` runs the `oce-api`/`oce-blocks`/
  `oce-expr` subset on `macos-15` and uploads its portable and target-bound state vectors;
  `portable snapshot comparison` requires the macOS portable snapshot to equal the Linux x86_64
  and aarch64 debug portable snapshots byte for byte and its target-bound snapshot to differ
  from both; `std build and nextest (Windows x86_64, debug)` builds the workspace on
  `windows-latest` and runs its nextest suite without the five strict-bit binaries. Both are
  observations, not qualification: strict-bit transcendentals stay Linux-qualified and macOS and
  Windows keep the 1e-12 aligned band. They sit in `pr-gate.yml` rather than a separate workflow
  because `CI OK` is the only required status and cannot need a job in another workflow.
  `check-workflow-gates.sh` now also refuses `continue-on-error` anywhere in `pr-gate.yml` and
  any step-level `if:` other than a static matrix selector or `${{ !cancelled() }}`, and pins the
  new cells' runners, commands, comparison and strict-bit exclusion, each with a failing fixture;
  `ci_ok.py` refuses a non-object `NEEDS_JSON` with its own error instead of a traceback, and its
  controls cover `leverage lane` and `gate (light)` skipped while their lanes ran. Two `oce-cxf`
  OpenModelica reference test groups that cannot build on Windows are now `#[cfg(unix)]` like their
  siblings: the symlink-rejection test (it creates symlinks with `std::os::unix::fs::symlink`) and
  the line-reference `manifest_contract_tests` (its temporary repositories are claimed by unix
  device and inode); Linux and macOS run both unchanged. Two more fail-on-Windows causes are fixed in
  test code: the hook truthiness test sets `PATH` on its `bash` command, so Windows resolves Git Bash
  rather than the WSL launcher in `System32`, and passes the hook path without the verbatim `\\?\`
  prefix and with forward slashes; the Line evidence validator drops the verbatim prefix from its
  canonical root, which the digest-pinned canonicalizer's per-component check could not stat.
- **Two per-PR lanes under one `CI OK`, and `gate (light)` only when the gate changes** (GitHub
  #418, issue #393). A new first job in `pr-gate.yml`, `classify changed paths`, lists the PR's
  changes with plain git (the tested merge against its base parent, renames as a deletion plus an
  addition) and classifies them with `scripts/ci/classify-changes.sh`. The rules fail closed: any
  path that is not documentation or under `crates/leverage/` runs the **determinism lane** — every
  job that compiles the engine — and documentation a test reads (`README.md`,
  `docs/cxf-composite-subset.md`) is not documentation for this purpose, with a fixture that scans
  the crates for such reads. `crates/leverage/**` runs the new `leverage lane` job (layout and
  `oce-api`-only dependency rule via `cargo tree`, then fmt, clippy, rustdoc, nextest and
  cargo-machete per leverage crate; none exist yet, so it prints `no leverage crates yet`), and
  every engine change runs it too. A docs-only PR compiles nothing. `gate (light)`, which re-ran
  what the other jobs had run (17m28s), now runs only when `.agents/gate.sh`, a CI or repository
  script, a workflow or `.config/` changes, and such a change runs every job; its facade-contract
  and Quickstart steps move to a `facade contract and Quickstart` job in the determinism lane and
  the gate-script coverage checks to `gate behavior fixtures`. `CI OK` now runs
  `scripts/ci/ci_ok.py`, which accepts a `skipped` job only when the classifier's output for its
  lane was `false` and fails on any other skip, failure, cancellation or inconsistent
  classification, with hostile controls. `check-workflow-gates.sh` requires every `pr-gate.yml`
  job-level `if:` to be a lane filter that `CI OK`'s lane map lists, pins each named job to its
  lane, and fails when the result check or a classifier output is removed, with a fixture for each.
  `crates/leverage/` is created with its rule, the workspace members become `crates/oce-*` and
  `crates/leverage/*`, the unsafe-forbid layer check covers leverage crates, and
  `bash .agents/gate.sh leverage` mirrors a leverage-only PR.

- **The determinism and strict-bit matrices run on native arm64 runners, and the digest-bound
  strict-bit receipt is retired** (GitHub #413, issue #392). `determinism-matrix` and `strict-bit-matrix` in
  `pr-gate.yml` are now four native cells each — x86_64 on `ubuntu-latest`, aarch64 on
  `ubuntu-24.04-arm`, debug and release — with no cross-linker, QEMU or emulated nextest
  configuration (`scripts/ci/nextest-emulated.toml` is deleted), and the one test the emulated leg
  had to exclude runs again. Two fan-in jobs take over the cross-cell checks from uploaded
  artifacts: `determinism-compare` compares the state vectors across codegen and architecture and
  has each architecture refuse the other's target-bound snapshot through the public restore path,
  and `strict-bit-compare` runs the eight-capture comparison from a nextest archive of the x86_64
  debug cell's `strict_bits` binary and uploads `matrix.json` with a candidate receipt-log record.
  The slowest per-PR job drops from 31m33s (run 42439645194) to 13m24s, the x86_64 release determinism cell, almost all of it compiling the `oce-api` test binaries under the release profile. The per-PR native matrix is now the
  standing strict-bit evidence (owner decision in issue #405): `source_digests()`, its 35-file
  binding, the admission test, the `recapture-pending` status from GitHub #409 and
  `retained_native_linux_evidence_is_complete_exact_and_source_bound` are removed, new captures
  carry no source map, and `receipts.json` becomes a closed log of the last green native run (run
  id, head and merge SHAs, rustc, libm, per-cell capture digests, matrix digest) plus the two
  retained capture archives, which are still reconstructed byte for byte. PC-037 now describes
  per-PR native evidence. `.config/nextest.toml` loses the dead `public-api*` profiles and
  `.agents/gate.sh`'s closing report describes the native cells. `check-workflow-gates.sh` checks
  the cell matrices, both fan-ins and their `needs:`, and refuses any QEMU or cross-target string in
  the gating workflows, with a fixture for each. Jobs with the same build shape in `pr-gate.yml` and
  `release-gate.yml` share a rust-cache `shared-key`, so the daily release-gate run seeds the PR
  cache. Every `pr-gate.yml` job now has `timeout-minutes: 45`, and new controls refuse a capture
  from another revision (`mixed Git revisions`) and a matrix captured at a revision other than the
  comparing checkout's.

- **The per-PR gate runs once per change** (GitHub #411, issue #408). `pr-gate.yml` ran on the PR and again
  on the post-merge push to `development`, on the same tree: runs 42439645194 and 42441875338
  took about 31 minutes each for one change. The `push` trigger is gone; the PR run is the only
  one, and the daily `release-gate.yml` run on the `development` tip stays the safety net.
  `check-workflow-gates.sh` now refuses any `push` trigger in `pr-gate.yml` (block, flow-list or
  unfiltered form) and requires its `pull_request` trigger, with a fixture for each.
  `docs/ci-and-the-gate.md` gains a "What runs when" section, and the branch protection it
  describes — a required pull request, the required `CI OK` status, and a branch up to date with
  `development` — is applied as a repository setting.

### Documentation

- **Design note for the compiled-schedule blob (OCEB) format** (GitHub #410, issue #396).
  `docs/design/compiled-schedule-blob.md` fixes the byte format M1b encodes on a `std` host and
  decodes on a `no_std` target, before any code: a 52-byte header, five fixed-order sections
  (classes with per-class signature hashes, instances, schedule, connections, I/O) and a CRC-32C
  trailer. It reuses the state snapshot's value encodings without changing snapshot bytes, puts
  the decoder and the single HostTick v1 frame driver in `oce-graph`, states the trust model, and
  gives a size budget measured over the 46 G36 catalog fixtures (largest blob 17,001 bytes).
  `docs/README.md` gains a design-notes section and the book a design-notes chapter.
- **Agent guide rewritten around the issue-driven milestone workflow** (GitHub #407).
  `AGENTS.md` now opens with the reading order, then one section that says how a work item moves
  from a GitHub issue to a squash-merged PR: pick up only `agent-ready` issues in the current
  milestone, branch `<area>/<what-it-does>` from `development`, one PR per issue, paste the tail of
  `bash .agents/gate.sh full`, confirm goldens byte-identical, add the changelog entry in the same
  PR, confirm `CI OK` reported. Eight standing rules collect what every PR must respect, including
  the full list of strict-bit bound sources (`Cargo.toml`, `Cargo.lock` and
  `crates/oce-model/src/lib.rs` are bound too, not only the three files earlier text named) and
  the `crates/leverage/` dependency rule. The Forgejo, codex-handoff and divergent-gate-copy
  history is cut to one sentence each; the checkout-local `.agents/` notes are no longer described
  by name. A pull-request template and a work-item issue template carry the same contract.

- **Docs drift fixed, and two host-visible limits stated** (GitHub #375, issues #368, #369).
  - The runtime-introspection section of the CDL coverage page now describes `oce_api::catalog()`
    and its companions `catalog_to_json`, `catalog_content_id` and `CATALOG_JSON`. It no longer
    says `oce-api` lacks a catalog re-export, and the README points at `oce_api::catalog()`.
  - The CDL coverage page and the README now carry a note that `TrueHoldWithReset`, counted among
    the 133 CDL classes, has a local two-input interface, so a conforming single-input document is
    refused by the arity guard. The page links the authority claims index and PC-022.
  - The CDL coverage page states that the 44 vendored upstream modelica-json CXF translations do
    not load today, why (no cross-document class library; array connectors and instances refused
    by Rule 7 of the composite subset), and that a host must pre-flatten. The cross-document
    class library stays tracked in GitHub #369.
  - Stale line-number citations to `oce-store`, `oce-diag`, `oce-docs` and `oce-cxf` items in the
    architecture and CXF round-trip pages are now symbol citations.

- **Open Control Sim is no longer treated as a current or future consumer** (GitHub #361, issue
  #359). The project is discontinued. The stability-baseline tool no longer accepts or looks for a
  Sim checkout: `--source open-control-sim=PATH` is refused as an unsupported name, and its
  documented command drops that line. The dated `stability-baseline-2026-08-26.json` is unchanged
  and `--check` still reproduces it byte for byte, because the tool keeps that capture's Sim row as
  frozen historical evidence; the doc says a later capture should not carry it. The strict-bit
  evidence page, the strict-bits fixture README, the product contract, the complete-frame contract
  and the host-responsibilities page no longer promise a Sim consumer, Sim adoption under M05-PR07
  or a Sim downstream role; the product contract records this as editorial revision 16, and its
  traceability checker accepts that revision. Historical statements of what the Sim inventory
  showed are kept. None of the edited files is a bound strict-bit evidence source, so no native
  re-capture is needed.
- **Twelve classes, not nine, can trigger the atomic-firing refusal of CDL-legal feedback**
  (GitHub #358, issue #347). The coverage table from GitHub #352 listed only the nine
  `CDL.Routing` `*ExtractSignal`, `*VectorFilter` and `*VectorReplicator` classes. Three more have
  mixed feedthrough and are refused as a `block-algebraic-loop` in the same way:
  - `CDL.Reals.MatrixMax` and `CDL.Reals.MatrixMin` with two or more outputs (`nRow ≥ 2` when
    reducing rows, `nCol ≥ 2` when reducing columns), because each output depends only on its own
    row or column. For example, `MatrixMin` with `nRow = 2, nCol = 1, rowMin = true` and feedback
    `y[1] → u[2, 1]` is refused.
  - `CDL.Reals.PIDWithReset` with `controllerType = P`. With no integrator it holds no state, so it
    reads `trigger` when it fires, although `y` depends only on `u_s` and `u_m`. Feedback such as
    `y → GreaterThreshold → trigger` is refused. In the `PI`, `PD` and `PID` modes it loads.

  `docs/cdl-coverage.md` now lists all twelve classes, each with its feedthrough and trigger
  condition, and adds the routing condition `nout ≥ 1` and a remedy for the reset PID. The
  `DiagCode::BlockAlgebraicLoop` and `BuildError::BlockAlgebraicLoop` rustdoc, and the
  `oce-graph` sort's module doc, no longer give a stateful block's state-only output as the cause.
  Every registered class that triggers the refusal is stateless with mixed feedthrough under its
  trigger condition.

  A census test in `oce-blocks` builds every registered class with its defaults and at every point
  of a grid derived from the class's parameter rules and defaults. The grid covers structural
  widths `0..=3`, every value of each Boolean and enumeration parameter, and every valid selector
  or mask. Every other scalar parameter with a default is probed with a few sample values at every
  grid point. No probe may change the mixed pairs, and the parameters whose probes change whether
  a block is stateful are pinned (today only comparator hysteresis `h`). The test pins the set of
  mixed-feedthrough classes to the documented twelve and checks each class's trigger condition at
  every grid point. It is exhaustive over that grid and sampled beyond it. Mutation controls show
  that it catches an added mixed class and a kind-changing probe.

  New `oce-graph` tests refuse feedback through a real instance of each of the twelve classes, on
  both matrix axes. Feedback into an input the output does depend on is refused as a
  connector-level loop instead, each class without the feedback compiles, and the reset PID
  compiles in its stateful modes. New `oce-api` tests drive the `MatrixMin` row, `MatrixMax`
  column and P-mode reset PID refusals end to end from CXF, against new receipt goldens. No
  behaviour, error text or receipt message changes. The release-compatibility checker re-selects
  its implementation baseline at the change's source commit.

- **Atomic block firing's refusal of some CDL-legal feedback is documented as a coverage limit,
  and the refusal now says so** (GitHub #352, issue #347). The engine fires each block's outputs together, so
  a feedback path from one output back into an input that output does not depend on is refused
  as a `block-algebraic-loop`, even though CDL §7.16 is satisfied. The refusal fails closed and
  is never mis-ordered. `docs/cdl-coverage.md` now describes the trigger and lists the classes
  that can hit it. From a feedthrough check of every registered class, those are the nine
  `CDL.Routing` `*ExtractSignal`, `*VectorFilter` and `*VectorReplicator` classes with more than
  one element; no registered stateful class has mixed feedthrough. The page also gives the
  remedies: split the block, or insert a delay where that is acceptable. `execution-profile.md`
  and `facade-contracts.md` link to it. The `BuildError::BlockAlgebraicLoop` display and the
  bounded `block-algebraic-loop` receipt message no longer cite CDL §7.16. They now say that the
  model may be CDL-legal, that the cycle exists only because a block fires all its outputs at
  once, and that the block can be split. Codes, subjects, stages and record order are unchanged,
  and so is the connector-level `algebraic-loop` text. The receipt's per-record bound is restated
  as 290 fixed bytes plus two counts. A new golden pins the reproduction's receipt, and a
  500-block extract ring pins the bound for block-granularity records. No tracked G36, Library
  rule, composite-contract, conformance or vendored document uses an affected class. The
  reproduction fixture is the only tracked document refused this way. Scheduling such models
  remains open in issue #347.
  The release-compatibility checker re-selects its current implementation baseline at the
  change's source commit; policy and rows are unchanged.

- **The complete export content id is documented as order-bearing, not a model identity**
  (GitHub #341, issue #338). `content_id_complete()` hashes the emitted document, which follows the
  authored `@graph` node order and `containsBlock` order that the composite-subset ordering
  contract already declares order-bearing, so two sources differing only in that order can load
  cleanly and receive different ids. The round-trip contract, the identity glossary and PC-018
  now say so, and no order-independent model identity is provided. A new test pins the
  issue's two documents (`9308541e…` versus `8bb1a1f9…`) and that reloading identical bytes
  reproduces each id. No behaviour, export bytes, state or replay identity changes.

### Diagnostics

- **Algebraic-loop load refusals carry coded receipt records** (GitHub #348, issue #340).
  `load_cxf_with_receipt` now records one `Error` per member of the reported cycle at stage
  `Schedule`: `algebraic-loop` for a connector-level feedthrough cycle and `block-algebraic-loop`
  for a block-granularity cycle, with each member's identity as the subject. Hosts and repair tools can branch on the code instead of
  the message. Each message is bounded independently of the loop length (member position, member
  count and next member, then the cause and remedy), so receipt size grows linearly with the loop;
  records stay in subject order and the stated positions reconstruct loop order. Cycle members in
  the build error and its display are now the authored connector/instance IRIs for CXF loads (the
  positional `<class>#b<n>…` form remains only for hand-built graphs without one), and the
  block-granularity error text no longer claims the cause is always a stateful block's state-only
  output. New `DiagCode` variants `AlgebraicLoop` and `BlockAlgebraicLoop`. The `OcError` chain is
  unchanged, and the legacy `load_cxf` error still carries no records for this refusal.
  The release-compatibility checker re-selects its current implementation baseline at the
  change's source commit; policy and rows are unchanged. A CDL-legal model that atomic block
  firing still refuses as a block-granularity loop is tracked in GitHub issue #347.
- **Non-finite Real parameters are refused at load and at rest** (GitHub #376, issue #362).
  `NaN`, `+inf` and `-inf` were accepted silently for every class whose rules did not declare
  finiteness — `MultiplyByParameter.k`, `AddParameter.p`, `Timer.t`, `IntegratorWithReset.k` and
  `y_start` among them. CXF literals such as `"NaN"`/`"INF"` and expressions that evaluate to
  infinity (`1/0`, `1e400`) loaded with no warning. `set_param` accepted them because
  `v < lo || v > hi` is false for NaN, so the value reached actuator outputs as NaN; a `Timer`
  with `t = NaN` never completed. Composite-level parameters were worse, because a function could
  absorb the value: a NaN root `topK` read as `integer(topK)` grounded the gain to 0, and
  `max(topK, 2.0)` to 2.0.
  - **At load**, parameter grounding is now strict at every level: root, nested-composite and leaf
    declarations, and each array element. A non-finite literal or any non-finite expression
    intermediate is refused with a new `DiagCode::NonFiniteParameter` (`non-finite-parameter`)
    error. Its subject is the declaring instance and its message names the parameter.
  - **The strict evaluation lives in `oce-expr`**, as new `eval_finite`/`eval_str_finite` entry
    points, a new `ExprError::NonFinite` and a defaulted `Scope::requires_finite`. Every node is
    checked as it is produced, so `integer`, `sign`, `min`/`max`, `abs` and comparisons cannot
    hide one. `Modelica.Constants.inf` stays the finite `f64::MAX`; `inf * 2` refuses. Plain
    `eval`/`eval_str` keep their IEEE propagation, and `oce-expr` runs only at load, never per
    tick. Conditional-component guards use the strict evaluator too.
  - **On the flattened graph**, an `oce-validate` backstop applies the same code to every block
    parameter. For that block it suppresses all class-rule diagnostics, including
    `missing-required-parameter` and array-shape ones, which surface once the value is fixed.
  - **At rest**, `set_param` returns the existing `OcError::ParamRange`, using the new shared
    predicate `oce_validate::parameter_value_is_finite`.
  - **Existing tests:** NaN cases on classes that carried finiteness rules now report
    `non-finite-parameter` instead of `parameter-out-of-range`.
  - **No opt-out.** No registered class takes a non-finite parameter.
  - **State snapshots** were already safe: they compare parameters bit-exactly and never restore
    them.
  - **Tests:** a census over all 103 Real parameters of the 136 registered classes pins both the
    load and the edit refusal. A corpus golden, generated from the pre-change resolver, proves all
    213 tracked `.jsonld` fixtures import byte-identically. Non-finite input *signals* are
    unchanged.
  - The release-compatibility checker re-selects its current implementation baseline at the
    change's source commit; policy and rows are unchanged.

## 0.2.0

Prepared 2026-10-05 on `development`; the release date is the date the `v0.2.0` tag is cut from
`main`. Every workspace member is 0.2.0. Nothing is published to crates.io.

### Release

- **Workspace version 0.2.0** (GitHub #333). All 17 members and the internal path+version table move from 0.1.0;
  `CompatibilityDescriptor` reports `oce-api-version:0.2.0`, so persisted descriptor receipts and
  replay records from 0.1.0-labelled builds now refuse with a `Build` mismatch — which
  the fail-closed policy already required, since equal package strings were never build authority.
  No catalog, contract-schema, state-format, execution-ABI or replay-format revision changes.
- **A compatibility manifest is published with the release**
  ([`docs/compatibility-manifest.json`](docs/compatibility-manifest.json)): the canonical descriptor,
  each contract domain's schema revision and schema-bytes tag, the CXF import contract and vendored
  CDL source commits, the composite rule ids, the catalog content id, the content id of every
  complete export in the 47-document G36 CXF corpus (34; the other 13 carry their byte tag and
  deferral-warning count), and the state and replay format revisions. It is generated and held
  current by `crates/oce-api/tests/compatibility_manifest.rs`.
- **The release-compatibility candidate is re-selected at the version bump.** The retained matrix
  now names that commit as the current implementation baseline and 0.2.0 as the current package
  against the historical 0.1.0 pin; its 36 directed rows and the no-N-1 policy are unchanged.
- **The retained native strict-bit receipt is refreshed for 0.2.0.** The receipt binds
  `Cargo.toml` and `Cargo.lock` bytes, so the version bump took a new native Linux
  x86_64/aarch64 capture (run 37382761120, zero mismatches, byte-identical repeats) admitted
  data-only per [strict-bit evidence](docs/strict-bit-evidence.md); no bound source changed.

### Facade contraction

- **Frame-only execution, product-contract revision 9** (#325): preparation followed by consuming
  `execute_frame` is the sole public state-advancing execution path. Removed sparse staging,
  Store-backed ticks, built-in simulation/realtime profiles, epoch configuration, raw `Outputs`
  access and associated source/spec/trace/report types without aliases. `CompletedFrame` retains
  immutable boundary outputs and warnings; `get_output` and `watch` remain latest-state non-receipt
  inspections. Frame execution performs no Store reads or writes. First-party consumers and both
  conformance cadences now submit complete frames; omitted determinants refuse before comparison.
  HostTick v1, input domains, independent numerical references, catalog and state bytes are unchanged.
  Assertion/execution descriptors advance to revision 2; public-surface and product-contract hostile
  controls guard the contraction. Sibling migration and external delivery orchestration remain host work.
- **Earlier intentional pre-release source break** (#316): removed `Engine::load_modelica`,
  `Engine::load_from_semantic`, `TemplateRef`, the flat `oce_api::SemanticQuery` alias and
  `InputSource::Csv`, all tied to never-working facade paths. Conditional storage query types and
  working CXF/Constant/Closure behavior were retained at that revision; the frame-only contraction
  above supersedes those execution conveniences. Reference CSV/table replay stays host-side.
- **Warning-only assertions** (#316): removed the never-emitted `AssertLevel::Error` variant and changed
  `Default` from Error to Warning deliberately. Existing Warning collection, execution and state
  bytes are unchanged; this adds no escalation or safety policy. `point_list(None)` keeps its
  signature/behavior; device filtering remains outside support with the same `OcError::Load`
  refusal. See [migration notes](docs/facade-migration.md) and product-contract revision 2.

### CXF import and export

- **Export exists.** Flat, ground, scalar model graphs serialize back to CXF at the RT-2
  round-trip fixpoint (#175), and where the subset does not apply the former panic is now a
  typed `ExportUnsupported` rejection (#174). Connector §7.4.1 attributes export under the
  bare-scalar canonical subset (#176).
- **Arrays export flattened, and ordinary enum-carrying blocks defer with warnings rather
  than failing** (#177). Reserved pass-through blocks still reject enum parameters because
  omission would erase hidden state. `export_with_report` surfaces deferral warnings; plain
  `export` discards them — so an integrator who needs to know whether an export was *complete*
  must use the reporting form.
- **Ports bind by declared CDL name, not array position** (#185), with the port-order table
  derived from vendored upstream CDL source instead of a hand-maintained JSON file (#184).
  Fixture port order is gated against upstream declaration order (#183).
- **`isConnectedTo` is symmetric.** Either endpoint may be the subject, per CXF Table 8.2
  (#186), and `external_inputs` ordering no longer follows a boundary port's array spelling
  (#187).
- **Direct boundary input→output connections** lower to reserved native pass-through
  identities on import and elide exactly on export (#191, #188).
- **Nested composite boundaries canonicalize by role and containment** (#199). A fallback
  that fabricated an orientation when it could not determine one was deleted rather than
  repaired.
- **Array-valued connector and instance nodes are rejected with tagged rule ids** (#198),
  and composite-subset rejections carry stable rule ids naming every offender (#172). The
  normative composite-subset contract is published with its own conformance corpus (#173) —
  the document to read if you emit CXF for this engine.
- A multiply-driven input is rejected rather than exported as bytes that cannot re-import
  (#179).
- **Authored connector identities survive import and export** (#226). Ingest previously discarded
  every connector's authored `@id` and minted port identities positionally on the way out, so a
  port's name did not round-trip. A missing `@id` is now a load error and a duplicate is rejected
  naming both offenders. Host-visible point paths were deliberately left unchanged there; #229
  retires them.
- **Boundary outputs are represented in the model, so export stops dropping the authored output
  contract** (#227). Exporting `ahu_economizer` produced a root with no `S231:hasOutput` at all
  where the source declares four names, and the driving edge went with it — 130 authored boundary
  output names across the G36 corpus existed in no engine artifact. The RT-2 round trip could not
  see it: the fixpoint is asserted over `ModelGraph`, which had `external_inputs` and no output
  counterpart, so the loss was identical on both sides of the comparison and the test passed
  because of the defect. `ModelGraph` now carries `boundary_outputs`, and export restores both the
  nodes and the edges. `minimal_loop`'s content identity moved as a result — a migration event for
  anyone persisting one, not a golden refresh. Composite-level `hasParameter`/`hasConstant` remain
  absent from exports by design: flattening resolves them into child block values, which are
  emitted.
- **Identity tokens expand against `@context` at ingest** (#230), closing the gap #229 named.
  Compact and expanded spellings of the same subject IRI now name the same point, block, model,
  and datatype: expansion runs as one pre-resolve pass over the document's `@id`s, followed
  structural references, `@type`s, and `isOfDataType`, before any identity map is built — so a
  compact and an absolute spelling of one subject collide as `DuplicateId` instead of loading as
  two nodes, and a document re-serialized between spellings keeps its point paths. A relative
  `@id` no context can canonicalize is refused with the new `relative-iri` diagnostic. Safety
  consequence: a compact `isOfDataType` previously *disabled* G36 closed-world enum checking —
  a wrong-class enum literal loaded with zero diagnostics; expansion closes that hole for every
  expandable spelling. Diagnostics that name an expandable token as their subject now carry the
  canonical expanded IRI, not the authored compact spelling. Unit/quantity/displayUnit terms are
  deliberately untouched: lexical terms, not graph identities — permanently outside expansion.
  The supported `@context` form is an inline prefix map (a single map, or a list of maps merged
  in order, later bindings winning); a remote context reference, `@base`, `@vocab`, and prefix
  bindings that are not absolute IRIs are refused at load as non-subset constructs rather than
  silently ignored, so the same-identity guarantee holds for every document that loads at all.
- **JSON-LD `@import` fails closed** (#269). An `@import` entry inside an inline context map
  previously fell through the generic keyword skip, so the engine ignored identity bindings the
  document required. It now refuses as `non-subset-construct` before any identity slot is expanded,
  for every payload shape and for each occurrence in a context list.
- **Node-scoped JSON-LD contexts fail closed** (#282). A direct `@context` on an `@graph` node,
  followed identity/type reference, or modeled value/term object was retained while expansion
  applied only the document context, so an author and the engine could resolve the same spelling to
  different IRIs or datatypes. Ingest now refuses the scoped context before identity expansion and
  indexing; Layer-A parse/serialize remains lossless.
- **An identity token must be an absolute IRI on both verbatim arms** (#234, #238). `expand_token`
  had two arms returning a token unchanged without checking it was absolute, so a malformed `@id`
  like `2024:MinLoop.con.y`, `:x` or `1st://x` became a durable point key with zero diagnostics —
  while the identical spelling was refused as a `@context` prefix binding. Both arms now classify a
  non-absolute token as `Expansion::Relative` and refuse it through `DiagCode::RelativeIri`,
  symmetric with the binding check; `is_absolute_iri` additionally requires a nonempty,
  whitespace-free remainder after the scheme, because `ab:` and `ab:c d` are legal URI syntax that
  carry no name to key a durable identity on. Declared-prefix rescue of compact tokens is
  untouched — term names are legitimately not scheme-checked, per JSON-LD 1.1 compact IRIs — and a
  `'//'` token is never CURIE-split, so `2024://x` refuses rather than minting `<bound-iri>//x`.
  This is an acceptance change: what newly refuses is invalid JSON-LD no conforming emitter writes.
  Each arm was swept by execution before landing — 142 CXF-shaped documents for the first, 290 for
  the second, spanning the checked-in corpus and the research reference set — and neither sweep
  found a document that would newly refuse.
- **Member value references resolve enclosing-first** (#241). Step-7 leaf grounding was
  latest-wins, so a member expression naming an identifier bound *both* in the enclosing scope and
  by a sibling member took whichever the document happened to push later: member array order
  decided a Hysteresis threshold, the two orders diverging in sign with no diagnostic either way.
  Value lookups now search the enclosing region before the sibling region, and sibling-only names
  still resolve against earlier-declared siblings. Dimension references (`sizeOfDimensions`)
  deliberately keep the undivided latest-wins view, so a name bound in both regions is read twice —
  sibling drives shape, enclosing drives values. An element-count divergence between the two
  readings refuses with both counts in the message; a value divergence at a matching count stays
  silent, like the scalar path. Pinned by
  `hysteresis_thresholds_are_invariant_under_member_array_order`, and the split is stated in
  `docs/cxf-composite-subset.md` Rule 5.
- **A block's own declarations are one order-independent mutual scope** (#247). A block's
  `hasParameter`-then-`hasConstant` chain is evaluated as a single mutual scope by
  dependency-ordered topological evaluation rather than in array order. An own name masks a
  same-named enclosing binding whether or not it was declared first; a forward reference to a later
  sibling grounds; a declaration cycle — including a self-reference that previously ground silently
  against an enclosing binding — refuses as `composite/declaration-cycle` naming its participant
  ring; and duplicate local names in one scope refuse as `composite/duplicate-declaration`. For an
  emitter this means permuting a declaration array can no longer change a loading document's
  imported model, and a refusing document keeps its rule ids and participant sets under permutation
  though diagnostic subjects may relocate. Measured across the change: twelve of the 44 vendored
  modelica-json documents shed 48 `grounding-failed` diagnostics in the two ruled classes — forward
  sibling references that now ground, and specialization-pass generic machinery that went
  non-emitting — and no document among the 44 flipped between accepting and refusing. Most of the
  48 are the second class, so attributing them to sibling references alone reads the change
  backwards; `docs/cxf-composite-subset.md` states the same split.
- **String literal contents do not create declaration dependencies** (#268). The own-scope census
  previously scanned identifier-shaped text inside quotes as code, so `a = "a"` formed a false
  self-cycle and `a = "b"; b = a` formed a false mutual cycle. Quoted bodies and escaped quotes are
  now opaque to dependency analysis. Malformed literals refuse through the expression parser's
  `grounding-failed` diagnostic where grounding verdicts emit; a pruned chain reached only during
  specialization stays silent, matching the existing specialize-pass policy. This widens acceptance
  for malformed documents that previously refused only because of the fabricated tagged cycle.
- **Child-instance interfaces derive from `S231:hasInstance`** (#251). A child node declaring no
  `hasInput`/`hasOutput` of its own now takes its interface from the instance declaration —
  fallback-only, so a node that declares its own interface keeps it, and scalar-only for this
  slice, so a width-parameterized member list refuses by rule id on the derivation path instead of
  deriving a wrong width. Synthesised connectors mint into one total `ConnectorId` order; an output
  short of its declaration is padded and an input short of its declaration refuses; a node carrying
  both an own interface and a conflicting derived one raises the new
  `ConflictingInterfaceDeclaration`. The 44 vendored modelica-json translations gained a
  per-document characterization capture that asserts the corpus size before comparing anything, so
  a document appearing or disappearing fails the test rather than quietly moving the baseline.
- **Activity does not suppress active leaf parameter bindings** (#303). A false-guarded sibling can
  mark another leaf's parameter node inactive, but the active leaf still grounds it through either
  ordinary `S231:hasParameter` or a classified `S231:hasInstance` member. Twin accepted fixtures
  render byte-identically and pin `CDL.Reals.Sources.Constant.k` to the exact bits for `7.0`;
  applying the forbidden member filter removes that golden row and makes the public API reject the
  missing required parameter.
- **The unclassifiable-member refusal has a count-preserving control** (#304). The accepted and
  rejected documents are now six-member `CDL.Reals.Sources.Sin` twins whose bytes differ only in
  the final node-less member name: declared output `y` versus unsupported `zzz`. A relational test
  pins both member counts and the single member-IRI substitution, so a cardinality-based refusal
  can no longer masquerade as name classification.
- **Declared boundary outputs carry and export their authored §7.4.1 attributes** (#245). A root
  `S231:hasOutput` node's `{unit, quantity, displayUnit, min, max}` were dropped *symmetrically* —
  ingest never read them, because a root boundary node is never in `conn_nodes`, and export never
  emitted them — so every existing round-trip guard stayed green while the metadata vanished. This
  is the #227 failure shape repeating: a loss identical on both sides of a comparison is invisible
  to that comparison. A per-node authored-vs-exported comparator now runs key by key over the G36
  corpus, pinning the population from its own counters at 97 surviving declared outputs of which 61
  carry attributes (`export_declared_output_attrs.rs:283`). Boundary inputs were deferred to #243.
  Two consequences are worth knowing before you emit: reusing the connector-attr
  path makes six refusal shapes reachable from a declared output node that were previously
  reachable only from an instance port — each pinned with its own rejected fixture and exact
  message, none occurring in the G36 corpus.
- **Declared boundary inputs carry and export their own §7.4.1 attributes** (#284, fixes #243). The
  resolver previously back-filled only the boundary IRI onto each child target, so all five fields
  vanished before `ModelGraph` existed. One declaration may fan out, and child ports retain their
  own metadata; `ModelGraph.boundary_inputs` therefore stores declaration attrs separately from
  `external_inputs` and `Connector.attrs`. The current 47-document sweep measures 184 authored
  root inputs, 170 surviving exports, and 100 attr-bearing survivors; every scoped value now
  compares to the authored node key by key. A second oracle removes only those five fields from the
  new exports and recovers all 47 pre-change canonical byte streams. `@type`, undriven declarations,
  and boundary-input §7.10 unification remain out of scope. Two distinct boundary IRIs claiming one
  child input now refuse instead of silently overwriting the first identity, and a boundary input
  cannot reuse an instance connector's IRI. Adding the sidecar is source-breaking for exhaustive
  `oce-model::ModelGraph` literals; the frozen `oce-api` surface is unchanged.
- **Declared boundary-output attributes now unify with their source connector** (#274, fixes #273). The
  `BoundaryOutput.attrs` alias previously sat outside every §7.10 cluster, so a declared output
  claiming `unit: "Pa"` over a `unit: "K"` driver loaded and exported both contradictory contracts.
  Boundary aliases now join the existing deterministic gather-then-decide cluster rooted at their
  source. Conflicting unit, quantity, and bounds refuse; one-sided values propagate to unset
  connector and alias members; `displayUnit` divergence remains advisory. A conflict rolls back all
  propagation, permuted aliases produce identical diagnostics, and the full validator refuses
  malformed hand-built aliases without a panic. Across the 47 swept CXF documents — 46 G36 catalog
  fixtures plus one resolver contract — 33 exported byte streams change and none flips between
  accepting and refusing. The 27 complete exports among those changes receive new
  `content_id_complete` values; the other six remain incomplete before and after the change. A
  declared alias can now supply a previously unset driver connector's unit, quantity, or bounds, so
  `IoInventory` and `point_list(None)` metadata can change for an unchanged input document. Unit and
  quantity also reach the durable `PointDto`; `IoSummary` remains unchanged because it contains
  counts rather than point metadata.
- **Export refuses extra aliases, connections, and undeclared connectors involving reserved
  pass-through connectors** (#277). Reserved lowering connectors have no emitted child-port node;
  the exporter previously skipped those host-built graph entries. The affected hand-built graphs
  now fail with `export-unsupported` instead of losing graph state. Resolver-produced pass-through
  graphs remain representable and unchanged.
- **Export is total for malformed block ports and rejects hidden reserved-block state** (#280,
  fixes #278 and #279). Out-of-range connector IDs in a block's input or output list now return a
  structural `export-unsupported` diagnostic instead of panicking while reading an authored port
  IRI. Reserved pass-through blocks must have no authored instance identity, parameters, or input
  attributes and must carry the scalar type named by their class; violations now reject instead of
  dropping state or re-importing as another reserved class. Deferred reserved blocks also reject
  connector attributes, undeclared owned connectors, and duplicate or misdirected external-input
  membership instead of hiding those defects through cascade omission. Resolver-produced
  pass-through graphs and their exported bytes are unchanged.
- **Context bindings and declaration dependencies no longer admit false identities or cycles**
  (#281). A context term whose value is a compact IRI through another active prefix now refuses as
  non-subset; retaining that spelling made the term and its expanded twin key different points.
  Composite declaration dependencies now come from the parsed expression AST rather than a raw
  identifier scan, so comprehension iterators shadow their bodies and qualified enum references do
  not become sibling edges.

### Host facade

- **Complete input frames** (#321, #322, #323). `prepare_frame` builds an owned, generation-bound
  input frame and refuses unloaded, stale, unknown, wrong-direction, duplicate, missing, type,
  domain and time failures before any mutation; consuming `execute_frame` then runs one in-place
  HostTick transition and returns an immutable `CompletedFrame` with lexical boundary outputs,
  warnings and a lifetime-local sequence. Frame execution makes no Store or host callback. Native
  frames and the then-remaining legacy ticks shared one private HostTick evaluation core (#323)
  until #325 made frames the only execution surface.
- **Versioned catalog and diagnostic receipt contracts** (#317). The facade exposes a typed
  catalog projection with canonical JSON, a packaged JSON Schema and a deterministic
  `catalog:1:fnv1a128:` content id, plus immutable load/export diagnostic receipts with
  stage-aware machine keys; failures keep the original error and the diagnostics of completed
  stages. IO, value, parameter, assertion and execution-profile contracts are documented and
  packaged as versioned descriptors.
- **Bounded CXF admission** (#318). Serialized CXF above 8 MiB (`MAX_CXF_BYTES`) is refused before
  parsing or any Store call, with a per-engine tighten-only limit and typed count-only refusals. A
  failed reload preserves the complete in-memory run image; Store effects of a failed load are not
  rolled back and are documented as host compensation.
- **Closed host compatibility descriptor** (#326). `CompatibilityDescriptor` records public
  catalog, schema-revision, HostTick-profile, package-version and optional complete-export facts in
  ten canonical lines, with distinct `CatalogContentId` and `CompleteExportContentId` wrappers and
  an exact first-cause `CompatibilityMismatch`. It is not a build, executable or state identity.
- **State continuation and portability contracts** (#328). Same-loaded-executable continuation is
  the supported contract, under a mandatory host build/deployment envelope; snapshot portability
  (`Portable` or `TargetBound`) is readable. State format and execution ABI advance to revision 2 so
  effective input bounds and computation units participate in compatibility. **Revision-1
  snapshots refuse; there is no migration.**
- **Canonical exact replay records** (#329). A bounded revision-1 `ReplayRecord` captures one
  accepted complete-frame transition — descriptor, placement, inputs, outputs and diagnostics, with
  exact Real bits — without a second execution path. Ordering, authentication, storage and snapshot
  sidecars stay host-owned; hosted cross-architecture replay comparison remains pending.
- **HostTick v1 names and pins the engine's existing transition profile** (#301). Every successful
  `Engine::tick` call advances state exactly once, including repeated timestamps; the evaluator
  performs no hidden same-time event iteration or convergence search. `CDL.Logical.Pre` emits its
  call-entry memory and latches current input for the next successful call. Facade tests pin
  initialization, equal-time transitions, non-convergent feedback, host output views, and snapshot
  continuation. Verification accounting now separates 390 source-semantics signal references from
  20 exact HostTick-profile references across three `Pre`-dependent G36 fixtures. Neither those
  profile references nor the `Pre` tests claim Modelica/OpenModelica same-time event equivalence.
- **Engine state can be checkpointed, persisted, and restored**
  (#283, fixes [issue #143](https://github.com/jscott3201/open-control-engine/issues/143)).
  `EngineCheckpoint` is an
  opaque process-local image that may rewind a compatible running engine. `EngineStateSnapshot`
  carries canonical, integrity-checked bytes for durable continuation into a freshly loaded engine;
  its decoder is capped at 64 MiB and rejects malformed or non-canonical input with typed
  `EngineStateError` variants. Compatibility is derived from the executable manifest rather than
  the diagnostic model id, including stable block and connector identities, parameters, port
  bindings, schedule, state-slot revisions, and enum descriptors. Restore validates the complete
  image before mutating the target and never calls the `Store` port. Persistence, authentication,
  generation fencing, real-time epoch configuration, and actuator ownership remain host-owned.
  Sampled-time blocks now refuse finite model times that their integer clock state cannot represent,
  before any engine or store mutation; sampled periods and `SampleTrigger` shifts must also be
  finite at load.
- **A simulation preflight refusal preserves the prior run** (#266, fixes #260). `simulate` now
  resolves fixed inputs and the first list returned by an input closure before clearing the run
  clock or re-seeding state words. An unknown or wrong-typed preflight input therefore leaves model
  time, connector values, outputs, state words and the monotonic-time guard unchanged. The first
  closure result is cached and staged without invoking the closure twice. Later closure failures
  remain partial-run errors: completed ticks and valid pairs before the failing pair stay in effect.
  Store-backed input staging remains inside the tick and is not part of this guarantee. Simulation
  `wall_nanos` now includes input preflight and the state re-seed; recorded-column resolution remains
  outside that interval.
- **A refused load says why, through `oce-api` alone** (#263). `OcError::diagnostics()` returns the
  structured diagnostics behind a failure — stable code, severity, subject, message — where before
  a consumer depending only on this crate could read them off one of the two rejection seams and
  not the other. `OcError::Validate`'s payload is a struct field, which Rust reaches through a type
  the caller cannot name; `OcError::Cxf`'s sits in a tuple variant, which needs the variant path and
  so a dependency on `oce-cxf`. That asymmetry was an accident of how the two errors are shaped, and
  it fell on the wrong side: of the 198 checked-in CXF documents 97 are refused, and 90 of those
  take the resolver seam, including all 40 composite-contract rejection fixtures. Its `Display`
  renders a count, so an unresolved reference and a duplicate `@id` printed the same sentence.
  Nothing new is computed and no diagnostic changed — the data was always on the error.
  **The two seams filter differently.** `Validate` is errors-only; `Cxf` carries the whole finalized
  stream in its pinned order, so its first element can be a warning with the causing errors behind
  it. Filter on `is_error()` rather than indexing. An empty slice means the failure carried no
  diagnostics (malformed JSON, a build failure, host misuse), not that it passed; both
  diagnostic-bearing variants are built only from a non-empty vector. `DiagCode` is deliberately
  still not re-exported: `code.as_str()` already resolves without naming the type, and the enum is
  `#[non_exhaustive]`, so matching it exhaustively is impossible anyway. Two gaps found alongside it
  were filed separately rather than folded in — #261 (resolver warnings discarded when a later
  stage fails, fixed below) and #262 (a composite rejection's rule id is reachable only as a
  message-text prefix).
- **Failed loads retain diagnostics from completed stages** (#292, fixes #261). `Engine::load_cxf` now
  carries resolver, validation, and semantic diagnostics across a later validation, build, or store
  failure in an opaque `OcError::LoadContext`. The allocation-free `OcError::all_diagnostics()`
  iterator returns prior-stage diagnostics followed by the terminal stream without cloning the
  terminal payload; `diagnostics()` keeps its existing terminal-error semantics. `Display` remains
  the terminal message and `Error::source()` exposes the terminal `OcError`. Loads with no prior
  diagnostics retain their original top-level variant. `oce-conformance` keeps contextual
  diagnostics on the failed Tier 0 report without allowing warning-only context to downgrade a
  build or store failure to an advisory.
- **`simulate` is a run restart, and was not one** (#257, fixes #256). It cleared the run clock and
  nothing else, so a reused engine started a horizon from the state words the previous run left
  behind, falsifying the method's own rustdoc and R-SIM-2. Entry now re-seeds those words. The
  reset stops at `words`: connector values, including anything staged through `set_input`, are left
  alone. Two behaviour changes ride with it, both in `docs/host-responsibilities.md` — chunking one
  horizon across two calls no longer continues the trajectory, and a what-if interleaved into a
  live run now resets that engine's stateful blocks.

- **The durable point path is an authored `@id`** (#229). Every facade surface — `point_list`,
  topology block ports and edges, `external_inputs`, pass-through pairs, `Outputs::to_map` keys —
  and the durable `PointDto` projection now name a point by the authored `@id`, as written in the
  source CXF document, of its host-visible identity node: the declared boundary input's node for a
  composite-boundary-driven connector, the connector's own node otherwise. The `@id` was not
  `@context`-expanded when this landed, so a document re-serialized between compact and expanded
  spellings renamed its points; #230 below closed that gap. The positional `conn#<N>` form
  survives only as the fallback for hand-built, IRI-less models, which no public API can
  construct: JSON-LD `@graph` is an unordered set, so a semantically identical document could
  renumber every point, and a store keyed on `conn#4` could graft one point's samples onto a
  different point's history with no error. Migration note for hosts: histories persisted under
  `conn#<N>` keys are disposable, not migratable — an index is not traceable to an authored
  connector once the document changes.
- **`Engine::step_realtime` commits computed outputs through the `PointStore` port** (#212).
  It previously advanced a tick and then wrote a hardcoded *empty* batch, while its own
  rustdoc claimed it wrote point state through the store. Sample timestamps come from a
  host-supplied epoch: the seam never invents time, so the epoch is required, and an instant
  that is not exactly representable is a typed error rather than a silent clamp.
- **`Engine::watch`** — key-selected, stateless, deterministic reads of output connector
  values (#201, prose #202).
- **CXF export, a content id, and a read-only topology view** are public on the facade (#192):
  `Engine::export_cxf()`,
  `ExportReport::content_id()` (`cxf:fnv1a128:`), and `Engine::topology()`.
  Catalog introspection is available separately through `oce_blocks::catalog()` and is not
  re-exported by `oce-api`.
- `Engine::get_output` and `CollectSpec::Named` resolve **output** identities only — output
  connectors, and since #236 the declared boundary-output names that alias them; naming an input
  point returns `OcError::UnknownPoint` rather than reading the staged input value.
- **Declared boundary outputs are addressable facade point identities** (#236). A CXF root's
  `S231:hasOutput` declares the composite's output contract, but no facade surface exposed those
  names, so hosts addressed outputs by internal driver IRIs. `watch`, `get_output` and
  `simulate(CollectSpec::Named)` now accept a declared boundary-output IRI as a read alias for its
  driving connector's slot, and `Topology` gains
  `boundary_outputs: Vec<DeclaredOutput { path, driver_path }>` enumerating the declared interface
  in an order that is deterministic per document but is **not** the authored `hasOutput` array
  order — elided entries follow their declared nodes' `@graph` positions, then pass-throughs are
  appended after them — so key by name, never by index. `set_input` refuses declared names:
  the alias space is output-only. Two diagnostics arrive with it: `UndrivenBoundaryOutput`
  (Warning — a declared-but-undriven output previously imported silently and then vanished from
  re-export, the #227 class one level down) and `BoundaryOutputShadowsConnector` (Error — a
  document double-booking one IRI as both declared output and live connector previously loaded
  clean, carrying two conflicting truths about one name). The change is additive: `point_list`,
  `Outputs::to_map`, `CollectSpec::All`, `StepReport.written` and every pre-existing point key are
  bit-identical, and no durable key moves. It is one of two changes in this range that move the
  `oce-api` public-API baseline: this change adds 40 lines, of which the load-bearing lines are the
  `DeclaredOutput` type, its two `String` fields, and `Topology::boundary_outputs`; the remainder
  are derived and blanket impls the baseline enumerates in full. #263 later adds two lines for
  `OcError::diagnostics` and the type's inherent implementation row.
- **`Engine::step_realtime` resolves its durable batch once at load** (#246). It re-derived the
  batch's key identity on every step — one path-`String` clone per output point, plus two `Vec`
  collections — where `simulate` had always resolved its identity once before ticking. The batch is
  now minted at load and refreshed in place, taking a warm `step_realtime` down to the pre-existing
  snapshot-`Box` allocation floor (`warm_step_realtime_allocates_only_the_snapshot_box`, which
  asserts against the harness's own floor snapshot rather than a literal). No public API change.
  The guard matters more than the saving: a cache never invalidated on reload passed the entire
  workspace suite undetected, because no test had loaded a second model into one `Engine`.
  `reloading_a_second_model_swaps_the_committed_key_set` closes that, alongside a corpus-wide
  golden over captured `write_points` batches that records count, ordered key digest and ordered
  value digest as three separate fields — a combined digest cannot distinguish index drift from a
  key rename.
- **Input staging is all-or-nothing, and `InputSource::Constant` names resolve once per run**
  (#255). `simulate` resolves a `Constant` list into connector ids once before ticking instead of
  hashing the names every step; the write itself still happens every step, at the same cadence as
  before. `InputSource::Closure` is untouched — a closure may name different points at each `t`, so
  its names cannot be pre-resolved. The acceptance change rides along and is host-visible: a bad
  name or wrong-typed value now refuses without writing the pairs that precede it, where per-name
  staging wrote them first. That matches what the sibling collect path already documented for
  itself, and is characterized by test rather than left to a reader. Separately, `Outputs::get`
  binary-searches rather than scanning linearly; the in-tree caller count is one and it is a test,
  so no in-tree win is claimed — the point is that a `ConnectorId`-keyed read a host may call in a
  loop should not be O(n). The ascending-order dependency is pinned under both build profiles.
- **Connector IDs must equal their arena positions before a model reaches BUILD** (#281).
  `ConnectorId` is documented and consumed as a dense arena index, but the structural gate enforced
  that invariant only for blocks. An in-crate hand-built graph could therefore reach `Outputs::get`
  with an unsorted snapshot and miss an existing output under binary search; current public loaders
  already mint dense ids. The validated in-crate load tail now returns a typed `malformed-document`
  diagnostic before allocating state or building the snapshot, protecting future non-CXF loaders
  at the same seam.
- **Export completeness is enforceable** (#217). `ExportReport::content_id()` would mint a
  well-formed `cxf:fnv1a128:…` identity for a *partially* exported document. Its rustdoc already
  said hosts must require an empty warning list; nothing made them, and because deferral warnings
  are `Warning` severity by design a partial export returns `Ok`. The G36 corpus pins real deferral
  cones of 83/213 and 63/226, so an automated caller would have received a valid-looking identity
  naming a fragment. `content_id_complete()` refuses when warnings exist and reports the count;
  `content_id()` is deprecated in its favour.

### Binding expressions

- 1-D array literals and ranges (#166), array reductions and shape built-ins (#167), 1-D
  indexing (#169), and single-iterator comprehensions with sum-reduction sugar (#170).
- Array-expression parameter values are grounded through the `oce-expr` evaluator (#168).

### ASHRAE Guideline 36 sequences

Ten runtime sequences landed: TerminalUnits CoolingOnly ActiveAirFlow (#154), Reheat
Overrides (#155), CoolingOnly SystemRequests (#156), Dampers (#157) and Alarms (#158),
Generic TimeSuppression (#159), ThermalZones ZoneStates (#160) and ControlLoops (#161),
VentilationZones ASHRAE62_1 Setpoints (#162), and the CoolingOnly Controller (#163).

### Block library

- `CDL.Reals.Limiter` (and the PID-family output clamp, which upstream wires through a
  Limiter instance) follows the upstream comparison chain exactly: a NaN input passes
  through to `y` fail-visible (canonicalized) instead of being absorbed into `uMin`, and
  boundary-equal inputs return their own bits, including zero sign.
- Parameters that upstream declares with no default are required at load time (`Round.n`,
  `AddParameter.p`, `MultiplyByParameter.k`, `Sources.Constant.k` for Real, Integer and
  Logical, `Integers.AddParameter.p`, `Limiter.uMax`/`uMin`, `Hysteresis.uLow`/`uHigh`,
  `LimitSlewRate.raisingSlewRate`, `MovingAverage.delta`, `Logical.TrueDelay.delayTime`,
  `Logical.TrueFalseHold.trueHoldDuration`, `Utilities.Assert.message`). Omitting one
  previously fell through to a silent engine default.
- PID/PIDWithReset range validation matches the upstream `min=100*Constants.eps` annotations
  on `k`, `Ti`, `Td`, `r`, `Ni`, `Nd` (inclusive floor), and the `yMin`/`yMax` pair is
  validated like `Limiter` bounds — error on inversion, warning on equality. `Hysteresis`
  validates `uLow <= uHigh` the same way. The equal-bounds warning is block-agnostic: it
  reports that the bounded interval collapses to a single value rather than always naming
  `Limiter`.
- Unsafe block parameter values are rejected at load time: missing required
  `SampleTrigger.period`, non-positive timing/window parameters, and inverted
  `Reals.Limiter` bounds fail validation.
- Registry-derived static parameter bounds are surfaced through `ParamAttrs`, and
  out-of-range tune-at-rest edits are rejected through `Engine::set_param`.
- All three TimeTable classes publish their authored parameter defaults from single-source
  constants (#200).
- **A required parameter declares its kind, so a wrong-kind value cannot execute as a silent
  fallback** (#225). All 49 `ParamRule::Required` declarations named a parameter and not its type,
  so a model supplying (say) a Boolean where a Real was required loaded clean and ran the
  constructor's own default instead. `Required` now carries an `oce_model::ValueType` and
  validation rejects the mismatch. Integer values still satisfy a Real requirement, which is
  widening, not coercion.
- A machine-readable registry manifest is published with a regenerate-and-diff guard (#171).

### Verification

- **Strict-bit evidence for the 21 aligned-tolerance Real signals** (#327). Canonical raw-bit
  captures from native Linux x86_64/aarch64 × debug/release runs are retained under a 35-source
  receipt, and those cells now compare exactly; macOS and other targets keep the 1e-12 aligned
  band. Closes #250. See [strict-bit evidence](docs/strict-bit-evidence.md).
- **Fail-closed release-compatibility evidence** (#330). A machine-checked 36-row directed matrix
  covers the current candidate and the historical `v0.1.0` pin under the owner-selected policy:
  current/current only, no N-1 support or migration. Host-boundary cold-start and external-rollback
  fixtures and a migration/fallback guide accompany it. See
  [release compatibility](docs/release-compatibility.md).
- **CXF composition ordering identity is pinned** (#331). The existing executable ordering profile
  is frozen with hand-derived permutation, serialization, diagnostic and export-survivor evidence:
  `containsBlock` traversal stays depth-first array order, and dense ids remain internal storage,
  never durable host identity. No resolver behaviour changed.
- **CDL Integer conformance goldens stay in the portable 32-bit domain** (#324). Generator and
  corpus guards reject out-of-domain integer fixtures and unsafe integer-to-real serialization;
  wide-i64 stress coverage stays in `oce-blocks` unit tests.
- **Durable state continuation is proven over two published Library fault rules** (GitHub #332). A new
  `oce-api` test loads AHU-0016 (TrueDelay) and AHU-0004 (MovingAverage plus TrueDelay) from
  byte-copied Library fixtures, snapshots after every tick (single and chained restarts), restores
  into a freshly loaded engine through `EngineStateSnapshot::from_bytes` and `restore_state`, and
  shows boundary outputs, internal outputs and canonical state bytes identical to an uninterrupted
  run. Restore guards refuse an advanced target and a foreign execution. Restore continues model
  time, so the meaning of an outage gap is host policy, not engine state; this is documented in
  `docs/state-compatibility.md`. Test and docs only; no public surface changes.
- **Human-adjudicated conformance discrepancies have a bounded evidence register** (#285). The
  register is test-only and initially empty; a separate nonempty synthetic record exercises its
  closed schema, lifecycle, repository containment, and evidence digests on every PR. Register
  membership cannot alter discrepancies, tolerances, comparison results, tier status, goldens, or
  test outcomes, and the register adds no public or runtime surface.
- **One exhaustive OpenModelica differential now exists for `CDL.Logical.Nand`** (#286). Two sandboxed
  native-arm64 OMC 1.25.1 runs produced byte-identical raw CSV for all four Boolean input pairs; a
  strict keep-last projection feeds the existing facade-bound exact harness. The evidence set binds
  the image, source trees, raw and canonical bytes, logs, OCI metadata, and semantic/projection
  mutation controls. This is scoped Tier-3 evidence for one stateless Boolean class. The global
  Tier-3 report remains skipped, and the result says nothing about sequences, stateful behavior,
  numeric tolerances, or cross-architecture OMC identity.
- **One stateful OpenModelica differential now exists for `CDL.Logical.Toggle`** (#295).
  Two sandboxed native-arm64 OMC 1.25.1 runs produced byte-identical event traces for an initially
  true input, repeated rises, clear-only reset, simultaneous rise with clear priority, and clear
  release. The facade runs at the exact emitted timestamp bits and is checked against an independent
  recurrence. A one-token Latch substitution, a live keep-first projection mutation, and four
  independently accumulated wrong recurrences fail at pinned rows. Separate controls catch a missed
  clear-only reset and lost clear priority on a simultaneous input rise. This is scoped Tier-3
  evidence for one stateful Boolean schedule;
  global Tier 3 remains skipped, with no sequence-wide, numeric, or cross-architecture claim.
- **One finite Real OpenModelica differential now exists for `CDL.Reals.Line`** (#306).
  Four explicit limit modes run over below-range, endpoint, interior, and above-range inputs whose
  operations are exact in binary64. Two repeat-identical runs are retained from native arm64 and
  amd64 hosts, and their strict keep-last canonical outputs match exactly. The public facade runs
  four closed views at the emitted event instants with zero tolerances and no warnings; both
  implementations are checked against an independent expected-bit table. Native keep-first output
  and inspection metadata are retained for each architecture. The structural sentinel executes the
  explicit keep-first path from raw input, reproduces both artifacts exactly, and derives schedule
  mismatches at rows 2, 4, 6, and 8. This is not a facade-comparator control; consistent pre-event
  rows can remain green for this stateless block. External flag, output mapping, and arithmetic
  reference mutations fail through the facade comparator at pinned rows.
  Native records bind pinned Rust/Python artifact tools and distinguish committed source bytes from
  materialized `git archive` bytes, including the explicit Modelica package attribute override.
  Raw repeat identity is per architecture; only canonical output is compared across architectures.
  The result covers only this finite matrix: global Tier 3 stays skipped, with no arbitrary Real,
  sequence, solver, general tolerance, or cross-architecture raw-byte claim.
- **One composed G36 leaf now has scoped OpenModelica evidence** (#307, #308). The pinned Buildings
  `Reliefs` class runs one seven-state dyadic input schedule with source-default parameters on native
  arm64 and amd64 hosts. Repeat raw runs are identical within each architecture, and strict
  keep-last canonical bytes match across architectures. The public facade compares all 14
  `yOutDam` and `yRetDam` cells exactly at the emitted timestamp bits; topology checks preserve the
  declared root identities while binding them to the internal Min and Max drivers. Controls cover a
  parameter-only mutation, swapped and nonexistent roots, explicit keep-first projection, and both
  final overwrite paths. The retained manifest binds the source cone, OCI graph, host artifact
  toolchain, sandbox limits, cgroup peak measurement, and native logs. This remains one composed
  leaf at one parameterization and schedule: global Tier 3 stays skipped, with no broader class,
  solver, tolerance, or cross-architecture raw-byte claim.
  Follow-up hardening binds both architectures to a fixed execution-checkout observation, a complete
  generator-input digest map, and the exact retained input bytes without requiring Git ancestry.
  The manual workflow verifies both native artifacts, admits them through the documented assembler,
  and uploads the emitted candidate manifest and contract. Run logs are closed records with one
  exact `SimulationResult`, bounded timings, fixed metadata, and a terminal completion marker. Rust
  and Python reject the same provenance fields, and the final-clamp control fixes every raw and
  selected input tuple before accepting its outputs.
  Deadline polling refreshes before each Docker subprocess, Python entrypoints suppress bytecode,
  and Windows retained-evidence reads reject reparse points, hardlinks, and handle-identity changes.
- **Conformance driver failures preserve the load/runtime boundary** (#296, fixes #291).
  `DriverError::Load` identifies failure at `Engine::load_cxf`, and only that variant becomes a
  failed Tier 0 static-load report. Facade failures after a successful load remain driver errors
  instead of being recast as conformance verdicts. Tests pin both malformed CXF and an executed
  time-regression failure.
- **Nextest policy is versioned and shared across codegen modes** (#267). CI pins 0.9.143 and the
  repository config refuses older runners. Debug, release-codegen, and public-API profiles inherit
  zero retries, timeout and leak failures, and Jenkins-format JUnit reports; CI uploads the reports
  for 14 days after clearing any cached copies.
- **A registry-wide tick-allocation census runs per-PR**, with a permanent positive control
  (#195). The same change made `Log`/`Log10` warnings static strings and made `Sort`
  stack-backed through 64 inputs, so the tick allocates for fewer reasons than before —
  though not zero, and the census is what keeps that claim honest.
- **The local gate now runs CI's standalone Quickstart execution check** (#258).
  `check-quickstart-runs.sh` had run only as a separate required CI step, so
  `bash .agents/gate.sh` could pass locally while CI still ran more. A narrow coverage check now
  requires a textual path reference in the gate for each `*.sh` under `.github/scripts/`; it does
  not claim general parity with inline workflow steps or scripts elsewhere.
- **The registry-wide allocation census now measures the evaluator thread without probabilistic
  retries** (#271). The process-global meter could attribute unrelated thread traffic to whichever
  block was ticking (#231); its replacement counts only the measured thread. Each block now runs
  separate initial and post-warm-up eight-tick windows over signed zero, finite, NaN, and infinite
  inputs. Controls pin first-tick-only and periodic allocation detection, the known wide `Sort`
  allocation, and exclusion of off-thread traffic. Current catalog blocks do not delegate work to
  worker threads; a future block that does needs a companion worker-allocation guard.
- **Facade allocation guards now measure only the calling thread** (#275, fixes #272). The previous
  process-global allocator could charge libtest or worker-thread traffic to a tick or simulation
  region despite the integration test's mutex. The replacement preserves the manual-tick,
  snapshot-floor, realtime-step, and fixed-per-run simulation contracts; watch remains the positive
  meter control, and a synchronized worker allocation proves off-thread traffic is excluded. The
  guards cover the calling thread; future facade worker delegation needs its own allocation guard.
- **G36 provenance records are bound to their golden bytes by content digest** (#204). The
  previous `engine_rev` field was deleted as unverifiable: CI checks out at depth 1, so no
  history-based check can run there at all.
- **The CXF structural oracle is vendored and fixtures are gated against it** (#189), with
  Tier-A goldens added for Nand and LimitSlewRate and honest provenance recorded for the 26
  classes that share a kernel (#196).
- **A byte-level hash manifest gates the vendored third-party tree** (#197), anchored to a
  hand-edited subtree SHA, alongside a pinned modelica-json constant.
- A populated Tier 0–4 conformance report is assembled from a real G36 run (#152), and the
  G36 suites route through the L1 funnel band (#149, #150, #151).
- **One Tier-A oracle was audited clean-room** (#218). `Nand`'s provenance record asserted
  `"independent re-derivation"` in its own `source` field, and `Nand` was zero-oracle until
  shortly before that claim was written — so whether its expected values were derived or
  transcribed was an open question nothing could answer. This is **not** Tier 3: this repository
  defines Tier 3 as cross-implementation differential testing, and analytical re-derivation adds
  no independence. What it shows is that clean-room adjudication is executable here at all.
- **Eighteen public methods are pinned by a compile-time guard** (#255). The two `cargo public-api`
  baselines run in `release-gate.yml` only, never on a PR into `development`, so a signature drift
  in a method the frozen set does not otherwise reach could ride a fully green PR. `guards.rs` is a
  non-test module, so a drift there now fails the ordinary `cargo build` that per-PR CI does run.
  Two pins are narrower than the method they cover and say so rather than overclaim.
  `ExportReport::content_id` is deliberately excluded with the reason recorded beside the
  `content_id_complete` pin: it is `#[deprecated]`, so naming it in a non-test module is a hard
  error under `-D warnings`, and an `#[allow]` would be worse than the gap — the only change left
  to make to a deprecated method is deleting it, and a deletion is public-surface removal, which
  the release-gate baseline is the right review to adjudicate.

### Hardening

- **Composite boundary lowering is iterative and resource-bounded** (#290, #298, #299, #300). A
  path may enter at most 64 non-top `isConnectedTo` boundary nodes, and one document may cause at
  most 65,536 target
  examinations or 8 MiB of aggregate target-IRI bytes within boundary walks. Attempting the next
  hop, examination, or byte returns a deterministic `malformed-document` diagnostic before a
  partial graph is built; resource-limit diagnostics omit the attempted target subject to avoid an
  additional attacker-controlled IRI copy at refusal. Direct leaf wiring is unchanged. The walk
  remains path-local and preserves canonical order and duplicate multiplicity, so multiple drives
  remain visible to single-assignment validation. An active unorientable relation now rejects after
  the bounded walk when boundary elision would otherwise erase it, whether the boundary is its
  authored source or target. Active boundary-source relations to inactive targets remain loud.
  Listed node-less and omitted padded outputs can drive through a re-anchored boundary edge. These
  synthesized drivers remain charged as authored targets under the byte bound. Deferred diagnostics
  omit attacker-controlled subjects, and boundary resource errors retain precedence. Expanded edges
  that repeat one missing endpoint emit one unresolved-reference diagnostic across ordinary and
  boundary-specific orientation, preventing fanout from multiplying the same subject allocation.
  The composite-nesting refusal runs before orientation indexes are built and stops pre-lowering,
  so an over-depth graph cannot trigger the prior quadratic ancestor work.
  These limits are engine acceptance bounds, not CDL semantics.
- **Ingest recursion and AST growth are bounded with typed diagnostics** (#194). Expression
  nesting is capped at 64 and AST size at 4096 nodes, enforced at parser entry, again on the
  completed AST, and again in `eval()`. Composite nesting is capped at 64.
- **Environment-variable switches use truthiness, not presence** (#206, #210, #211, #213).
  `OCE_BLESS`, `UPDATE_EXPECT` and `OCE_SKIP_HOOKS` each treated `0` as "on", so setting one
  to zero armed golden regeneration or disabled the git hooks. Empty, `0` and `false` now
  disable; every other value enables. The policy has a single definition.
- **`.gitattributes` pins line endings repo-wide** (#213). Every checked-in golden is LF and
  every digest is LF-derived, so a contributor with `core.autocrlf` would previously have
  red the byte-level gates — for a reason CI, being ubuntu-only, can never observe.

### Toolchain

- Rust pinned to 1.97.1 with the MSRV raised to match (#208), then the MSRV lowered to
  1.97.0 (#209) when 1.97.1 broke both release-gate surface gates: the gate-only nightly is
  `1.97.0-nightly`, and all 15 per-PR checks stayed green while the release gate did not.

### Documentation and tooling

- **Executable-CXF/HostTick product contract** (#315), with a traceability checker over its 40
  requirements; the complete generation-atomic frame contract was ratified ahead of its
  implementation (#320). Later API PRs advanced the contract revision as they promoted
  requirements.
- **Public surface, package and authority policies are machine-checked.** A public-surface contract
  and exhaustive ledger classify `oce-api` and `oce-store` (#310, closes #254); a package,
  feature and publication policy fixes 12 publishable and 5 private members and pins the approved
  release workflow by raw-byte SHA-256 (#313); and a closed authority-claim index with a supersession
  map keeps cross-document claims consistent (#314).
- **A dated stability baseline and downstream pin ledger** (#309) records the 2026-08-26 branch
  topology and downstream pins as historical evidence, with a standard-library verifier.
- Agent workflow guidance now defers to the active client and treats historical handoffs as evidence,
  not current authority (#319).
- **CI moved back to GitHub Actions; Forgejo retired** (GitHub #334). GitHub is the primary host
  again for code, PRs, issues and CI. The per-PR gate is `.github/workflows/pr-gate.yml` (PRs into
  and pushes to `development`), alongside `release-gate.yml` (release PRs into and pushes to
  `main`, plus the daily `development`-tip run), `advisories.yml` and `docs-pages.yml`, which again
  validates docs PRs and publishes `main` to Pages. Each gating workflow keeps its single `CI OK`
  status and the emulated aarch64 legs; actions in those workflows are pinned to commit SHAs with
  read-only token permissions, and `check-workflow-gates.sh` now refuses a tag-referenced action.
  `.github/workflows/ci.yml` stays byte-frozen as a bound strict-bit source and is disabled in the
  Actions settings; `.forgejo/workflows/` is removed.
- **CI moved to Forgejo Actions** (Forgejo #332). Forgejo became the primary host and the GitHub
  repository a public push mirror with Actions disabled. The per-PR gate, release gate, advisories
  scan and docs-site PR validation run from `.forgejo/workflows/` on one Linux x86_64 runner, each gating
  workflow summarized by a single `CI OK` status. The aarch64 legs of the determinism and
  strict-bit matrices now run under QEMU user-mode emulation, which keeps the cross-architecture
  comparisons per PR but is not native aarch64 evidence; the retained native receipt is still
  verified. `.github/workflows/` keeps the crates.io release, a manual-only Pages publish, the
  native-arm64 OpenModelica evidence workflows and a byte-frozen `ci.yml` (a bound strict-bit
  source), all dormant on the mirror.
- **Release records and contributor gate prose were reconciled before promotion** (#287). State
  snapshot, known-divergence, and scoped OpenModelica entries now cite their implementing PRs, and
  the contributor guide and gate comment name the three test packages that run per PR.
- Measured tick throughput is recorded per run, with the commit, host and method that
  produced it (#205), with a later correction to the load figure, which was a cold-process
  artifact (#207). The file moved from `BENCHMARKS.md` to
  [`docs/benchmarks.md`](docs/benchmarks.md) in the documentation restructure.
- **Documentation restructured.** The README became a front door rather than the 366-line dossier
  it had grown into, with its deep material extracted into `docs/` behind an index; a new
  `SECURITY.md` states the threat model and names the one known hardening limit; and the
  README's Quickstart is now a compiled example (`crates/oce-api/examples/quickstart.rs`)
  with a drift guard, so it cannot rot silently.
- **The documentation is published as a site** at
  [jscott3201.github.io/open-control-engine](https://jscott3201.github.io/open-control-engine/)
  (#219). mdBook builds a staged copy whose paths and content bytes are hashed before and after
  staging, so the published pages cannot diverge from the tracked `docs/` corpus. Deployment runs
  on pushes to `main` only, which means the site trails `development` by a release — the README
  says so at the point where it links the site.
- **The README Quickstart is executed by CI, not merely compiled** (#221). It had been a compiled
  example with a byte-level drift guard since #216 — and it **errored on line one**, because
  nothing ever ran it. Compiling proves a snippet type-checks; it says nothing about whether the
  model loads. A new gate step runs it and fails on a non-zero exit. That step rides the existing
  required `gate (light)` job, so it adds no branch-protection context.
- **The README points at the published site and says where it lags** (#222). Merging is not
  publishing: the docs site deploys only on pushes to `main`, so the live Quickstart page was still
  serving the pre-#221 example — the exact version that errored — while `development` carried the
  fix. Found by fetching the page and diffing it, not by anything going red. `TESTING.md` and
  `SECURITY.md` are repository-only and the README now says so, because the site's page list is a
  hardcoded summary that does not include them.
- **A documentation currency pass corrected twelve measured drifts** (#244), the first under the
  standing currency directive. The substantive one: the README claimed all 410 signal goldens were
  compared bit-exactly, and 21 transcendental, psychrometric and solar Real goldens in fact run
  under the documented 1e-12 aligned-tolerance band. `docs/verification-evidence.md` — the page the
  README cites *for* the honest accounting — carried the same false claim in four more places.
  Both now state the measured split, and `TESTING.md`'s "never epsilon" rule names its one
  exception, scoped to those 21 goldens rather than left as a general license. Three tracked
  scripts were committed `100644` while `scripts/install-hooks.sh` chmods them to `755`, so the
  documented onboarding step left every contributor with three spurious mode diffs; the committed
  modes now match, verified blob-identical on both sides. Nine stale line citations across five
  `docs/` pages were refreshed — each was exact when written and shifted under #217–#241, which is
  the ordinary failure mode of citing a line number at all.
- A read-only revendor reporter sits behind the pin-advance policy (#203).
- The gate is single-sourced in `.agents/gate.sh` (#178), and CI runs that script as a
  coverage backstop rather than a parity check (#180).
- Ten false or stale claims across published documentation were corrected (#214) — including
  a README statement that untrusted expression input could exhaust the thread stack, a
  hazard closed back in #194, and a `CONTRIBUTING.md` statement that CI would not catch a
  new allocating block, which it does on every PR.
