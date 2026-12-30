# Host responsibilities

For anyone about to wire this engine to real equipment. It answers one question: what safety
behavior must **you** implement, because the engine deliberately does not?

This engine executes a control sequence. It does not supervise the equipment that sequence drives,
and it does not judge the quality of the data it is fed. Those are your job, and the engine will not
warn you if you skip them. In short, the host:

- [supplies the time](#time-is-host-supplied) and every input of
  [every frame](#native-complete-frames-and-the-host-delivery-boundary);
- [judges the quality of the readings](#complete-values-are-not-sensor-quality-evidence);
- [says whether two frames follow each other without a gap](#frame-continuity-is-host-computed);
- [keeps the state](#persist-engine-state-outside-the-engine) and everything else that has to
  outlive the process;
- [reads the reports and errors](#reports-and-errors);
- [decides what happens to the equipment](#the-engine-implements-no-fail-safe-policy-of-its-own)
  when a reading, a frame or the engine fails.

See the [product contract](product-contract.md) for numbered host obligations and the bounded
requirement-to-evidence map; engine boundary tests are not host-compliance evidence.

> **A NaN or infinite Real input refuses the frame by default.** `InputNonFinite` names the
> input. The host supplies a finite replacement or holds the frame; the engine never chooses
> a fallback. See
> [Refuse non-finite Real inputs](#refuse-non-finite-real-inputs).

## Native complete frames and the host delivery boundary

The [complete-frame contract](complete-frame-contract.md) supplies current typed, read-only
preparation and an engine-local load/rebuild fence. `execute_frame` consumes a prepared
submission and returns one immutable `CompletedFrame` after one atomic transition of the
[HostTick v1 profile](execution-profile.md), the fixed rules of one frame. In the `oce-api` facade,
preparation followed by consuming execution, and its slot-indexed twin over the same core driver
(`execute_slots`, issue #444), are the only public state-advancing execution surfaces. A
[`no_std` target](#on-a-no_std-target) runs a compiled schedule, the *blob*, through `oce_graph`.

Completeness means every executable boundary input exactly once, except omission explicitly
defined by the executable schema. It does not establish sensor coherence, quality, freshness or
plausibility. Preparation neither fills gaps from stored samples nor infers host defaults.
Its reload fence does not authorize deployments or commands. Persistence, authentication,
authorization, deployment fencing, scheduling/wall-clock mapping, NO_EVAL, safe states, equipment
interlocks and actuation stay host-owned. NO_EVAL means not executing.

Native execution calls no storage port or host callback. Persisting or delivering a retained result
is a separate host operation; a later delivery failure does not turn the accepted frame into a refusal.
Do not blindly resubmit at the same time: that produces another state transition and sequence.
The accepted-frame sequence correlates only within one Engine lifetime; reload, resume and restore
do not reset it. It is deliberately absent from snapshot bytes and supplies no durable replay position,
lease, authentication or equipment authority. Retained results remain unchanged across those operations.
The result owns Warning-only diagnostics; it adds no escalation, interlock or safe-state decision.

Execution has no write-back or post-write error path. Hosts retain the completed receipt and own
any subsequent persistence or actuation attempt. Do not repeat execution merely to retry delivery:
even equal model time advances state again. `get_output` and `watch` inspect latest state, not a
retained receipt; load, restore and resume can replace that state without executing a frame.

If a host catches an unwind during staging or evaluation, the interrupted frame has no receipt.
Inputs, outputs and block state may already have changed. Do not deliver those values or attempt to recover partial writes. `prepare_frame`, `execute_frame`, `execute_slots`, `get_output`, `watch`,
`checkpoint`, `checkpoint_into` and `state_snapshot` return
`OcError::State { source: EngineStateError::FrameTainted }`. A checkpoint captured earlier keeps what it holds.
Reload successfully or restore a trusted, compatible checkpoint. A trusted durable snapshot
also works while the usual startup restore
window is open. Failed recovery and halt/resume do not clear taint. The flag is process-local:
refusing capture keeps partial state out of both recovery formats. On a blob target, decode a
fresh `Executable`; restoring only state words cannot repair connector values and model time.
Only the embedded blob's `output`, `output_values`, `decoded` and `state_words` remain
available for inspection only. Never pass words from a tainted executable to `restore_state_words`.

`Engine::new()`, `Engine::default()` and the blob's opt-in `CheckedExecutable`
use *Checked* execution: they
evaluate on a copy of every connector and state word. A numeric
refusal discards that copy and its warnings: the last accepted time and sequence still identify
the same frame, and a corrected attempt can retry. Successful evaluation installs both arrays
before delivering warnings in order. An unwind, including one in the warning sink, leaves the
driver tainted. `Engine::with_execution_mode(ExecutionMode::Reference)` and the blob's
`Executable` use *Reference* execution, which evaluates in place and refuses no numeric fault.

On the engine that compiled the blob, a completed or slot frame's `instance_path(block_index)`
resolves an emitted warning's index to its authored IRI, if present. The block supplies a stable
cause code and its exact display message; the index is local to that executable. There is no
public API to export the full index-to-IRI map; a supported exporter is tracked in
[#967](https://github.com/jscott3201/open-control-engine/issues/967). A blob host reports the
warning without a path unless it has independently qualified the map and the blob together.
Compare authored IRIs, rather than indices, across recompilations.

The Library ([open-control-library](https://github.com/jscott3201/open-control-library), the rules and
test cases that run on this engine), Studio and Edge retain their roles; Runtime is only an additive
future M05-PR03 consumer/host qualification candidate. BOPTEST is Runtime host evidence, not OCE
equivalence.
No host services or second evaluator/snapshot/replay stack move into OCE.

## Canonical per-frame replay

`CompletedFrame::replay_record()` captures accepted inputs, exact completed outputs/warnings,
model-time bits, public compatibility facts and placement without a second execution. The
[v1 record contract](replay-record.md) defines independent decoding and read-only eligibility and
comparison. Capture can refuse its 64 MiB bound after successful execution; that does not undo the
frame or permit blind resubmission. No bytes are persisted by OCE.

Authenticate exact bytes and qualify the same build/deployment, executable/parameters and prior
state outside OCE **before decoding**. Then check `ReplayRecord::check_compatible`, prepare its
canonical inputs, execute once on an isolated compatible engine and verify the completed result.
A post-execution mismatch is not rollback or an equipment interlock. The content tag and public
descriptor are non-authoritative; no OCE build token is created or enforced.

The host owns the ordered sequence envelope, missing/duplicate policy and optional start/end
`EngineStateSnapshot` sidecars. The engine-lifetime sequence is not durable position and is absent
from records. Drop/process one record at a time for bounded retention. State continuation and
placement still obey the existing manifest/restore-window rules; portable does not mean universally
qualified mathematics, and conformance tolerances are not replay acceptance policy.

## Complete values are not sensor-quality evidence

Every executable boundary input is required exactly once. A missing determinant returns
`FrameMissingInput` before mutation, even if the connector had a prior value or your store holds a
sample. There is no implicit hold-last, type seed, sparse write or stored-sample fill-in.

Frames carry typed values, not `PointStatus` or wall-clock freshness. A host that deliberately
resubmits stale or faulted observations can still obtain a valid computational result. Validate
quality and observation coherence before preparation. The engine neither invents missing data nor
qualifies a host's substitution policy.

## Refuse non-finite Real inputs

A NaN or infinite input sample is a hazard that no block masks reliably. One NaN can latch `PID`,
`Derivative`, `LimitSlewRate` or `MovingAverage` state until reload, and `Line` can turn it into
a finite, believable command. An infinite `u` moves `LimitSlewRate` or an active `Ramp` at its
finite rate, which looks like any other ramp. Reference block maths deliberately propagates
non-finite values, as CDL does, so the protection belongs at the boundary.

`Engine::set_non_finite_input_policy` selects what preparation does with a NaN (either sign, any
payload) or infinite value on a Real boundary input:

| Policy | Unbounded Real input | Bounded Real input | Default |
| --- | --- | --- | --- |
| `NonFiniteInputPolicy::Refuse` | `InputNonFinite { path, .. }` | `InputNonFinite { path, .. }` | **Yes** |
| `NonFiniteInputPolicy::Admit` | Accepted at preparation; passed to blocks unchanged in Reference, refused at execution in Checked | `InputDomain` if a bound fails (any bound excludes NaN; a finite bound excludes the infinity beyond it) | No |

The conformance driver explicitly selects `Admit` to feed NaN and ±∞ through blocks and compare
their outputs with the reference corpus. A host that needs the same behaviour must call
`engine.set_non_finite_input_policy(NonFiniteInputPolicy::Admit)` in reference execution mode.

`Engine::new()` and `Engine::default()` use Checked execution. For an otherwise admissible
non-finite input, `Admit` only moves the refusal from the input gate (`InputNonFinite`) to
the numeric check (`OcError::Numeric`, with a `NumericFault` of origin `BoundaryInput { slot }`).
A checked frame inspects **every**
submitted Real (even an unselected input under `Admit`) and checks active block equations and
state writes. `OcError::Numeric` names the boundary path or authored instance and its site.
A returned fault preserves the previous frame, including its time, sequence and capturable
state. A corrected frame may retry at the same time, except
[when a held input overflows](#when-a-held-input-overflows). An unwind during warning delivery
taints the engine, because delivery starts after commit.

The mode is fixed for the engine's lifetime. To change modes, restore a checkpoint or snapshot
into an engine constructed for the target mode. Checked restore validates occupied numeric
state before installing it; a reference continuation containing a live non-finite value refuses.
`oce verify` runs every vector of a rule in both modes, so a passing
[receipt](design/vectors.md#both-execution-modes) says that Checked accepted every frame of those
vectors, and a frame it refuses fails the vector. That is evidence for the vectors' inputs, not for
yours: another divisor can still be zero. A commissioning receipt says `reference` alone.
The blob counterparts are `Executable` (reference) and `CheckedExecutable` (checked).

Under `Refuse`, `InputNonFinite` names the canonical input. Per input it is checked after
`InputType` and before `InputDomain`, so a NaN on a bounded input reports `InputNonFinite`. Nothing
is staged, model time does not advance and no sequence number is consumed: the engine is exactly
as it was before the attempt. Integer, Boolean and enum inputs are unaffected. Execution rechecks
the plan against the policy in force, so a plan prepared under `Admit` cannot carry a non-finite
value past a later switch to `Refuse`. Changing the policy changes nothing else: not the run
state, the time, the sequence, the snapshot bytes or an outstanding plan's validity.

The policy is host configuration, like `cxf_byte_limit`. It persists across loads, parameter
resumes and restores, and no snapshot, checkpoint or replay record carries it. It decides only
which frames are accepted; an accepted frame evolves state identically under either policy, so
replay and restore stay deterministic without it. A replay record captured under `Admit` can
carry a non-finite input; replaying it on a `Refuse` engine is refused at preparation, so replay
such a record with `Admit` and Reference execution. Restored state is inspected by Checked
execution independently of the input policy, which only governs host inputs.

Producing the replacement value is the host's obligation, and the engine does not choose one:

1. **Substitute a finite value** that your fault policy defines for that point — a last good
   sample within its staleness limit, a configured fallback, or a value that drives the sequence
   toward its safe state — and record that you did.
2. **Or do not execute the frame** and drive the equipment's safe state yourself.

Do not substitute a bound or a type seed merely to get a frame accepted; a plausible value that
the sensor never reported is the masking this refusal exists to prevent.

### When a held input overflows

`IntegratorWithReset` and `MovingAverage` integrate the input of the last accepted frame
([Inputs held between frames](execution-profile.md#inputs-held-between-frames)). If that input is
finite but so large that the integral overflows, Checked execution refuses the frame that ends the
interval. The frame's own inputs have no part in the overflow, so a corrected frame at that time,
or at any later one, is refused again, whatever its inputs, unless it resets the block.
The ways out, in order of cost:

1. **Submit a frame at the last accepted time** with a corrected input. No interval ends there, so
   the frame is accepted and its input replaces the held one. This helps only where the held value
   comes from host inputs alone. A value that another block computes from its state comes out the
   same, and the next frame is refused again.
2. **Reset the block.** A frame at which the `trigger` of `IntegratorWithReset` rises discards the
   interval. `MovingAverage` has no reset.
3. **Load the model again**, then restore a snapshot taken before the large value was held, or
   start without one. With inputs and parameters that do not overflow, this always works. A
   snapshot taken after the frame that brought the large value holds that value too, and the
   refusal returns with it.

   This loses everything since the snapshot. Counts, edges and timers stand where they stood then,
   and the input held then covers the whole gap to the next frame. An `Engine` that loads again
   keeps its frame sequence and its input policy; one from `Engine::new()`, or a blob decoded
   again, starts the sequence at zero and the policy at `Refuse`.

   Raw state words of the `no_std` entry carry no clock. Decode the blob again, run one frame at
   the model time of the older words, then restore them. Do not deliver the outputs of that frame:
   blocks with state give their start values there, and the restore changes no output, so they stay
   until the next frame. Do not restore in place at the later time. `MovingAverage` refuses the
   words there (`InvalidRegion`), and a sampled class may; a model without such a block accepts them
   and loses the time between, with no error.

`Derivative`, `LimitSlewRate` and `Ramp` hold their inputs too. After the first frame their state
stays between its last value and the held input, so it does not overflow. The output of
`Derivative`, `(k/T)*(u - x)`, can: its state `x` moves toward a huge held `u`, and a frame with an
ordinary `u` is then refused. So is the same frame at any later time, because the refused one
replaced nothing. The ways out, in order of cost:

1. **Submit a frame at the last accepted time** with a corrected `u`. There `x` is what it was at
   that frame, so the frame is accepted unless `x` was already huge then, for example after a huge
   first `u`. As above, this needs a `u` that comes from host inputs alone.
2. **If that frame is refused too, submit frames with `k = 0`** and the corrected `u`, where `k` is
   a host input, until `x` has decayed to that `u`.
3. **Load the model again**, as above.

`PID` and `PIDWithReset` hold the error, and with ordinary parameters refuse in four ways. The
receipt names the block and the term. Extreme parameters or inputs also give
`setpoint-minus-measurement`, `normalized-error`, `derivative-gain`, `derivative-time`,
`derivative-seed-product`, `derivative-seed-offset`, `derivative-seed` or `reset-integral-term`, each
at the frame that overflows it, of which nothing is kept.

| The receipt names | What happened | Ways out, in order of cost |
| --- | --- | --- |
| `proportional-term`, `derivative-term` or `proportional-plus-derivative`, at the frame that brings a huge error | The error's own term overflows. Nothing of the frame is kept. | Submit the frame again, or a later one, with a corrected error. |
| `derivative-term`, at a frame with an ordinary error | The filter state moved to a huge error held before it. Every later frame with an ordinary error is refused too, **and a reset does not help**: it needs the same term. | 1. Submit a frame at the last accepted time with a corrected error. There the filter state is what it was at that frame. This does not help if the huge error came with the **first** frame, or **a further frame was accepted after it**: the filter state is then already at the huge error. 2. Load the model again, as above. This is the sure way out. |
| `unlimited-output`, at a frame with a huge error | The sum of `P`, `D` and what an earlier huge error left in the integral overflows. | Submit the frame again, or a later one, with a corrected error. |
| `unlimited-output`, at a frame with an ordinary error | The integral overflowed over the interval. This needs `Ni` far above 1: behind a limit the output settles at `k*Ni` times the error past it. Or `D` is just inside the range, and overflows together with what the huge error left in the integral. Every later frame is refused too. | 1. Submit a frame at the last accepted time with a corrected error. 2. Submit a frame at which the `trigger` of `PIDWithReset` rises. `PID` has no reset. 3. Load the model again. |

As above, a frame at the last accepted time needs an error that comes from host inputs alone. After a
huge error the integral can still be far from an ordinary value, with the output at a limit. It
returns with the time constant `Ti*Ni` while the output is limited, and at once with a reset.

Reference execution refuses none of this. A NaN or infinite error, let in by `Admit` or computed by
another block, reaches the integral and the filter state over the next interval, and stays there. A
reset of `PIDWithReset` clears the integral, **not the filter state**: a controller without a
derivative term works again, and one with it gives a NaN until the model is loaded again. A PD
controller has no reset. After an infinite error it gives a limit instead of a NaN, which looks like
an ordinary output.

### On a `no_std` target

A target that runs a [compiled-schedule blob](compiled-schedule-blob.md#executing-a-blob) through
`oce_graph::blob::Executable` gets the same frame driver and the same policy, with the same
default, `Refuse`. `FrameRefusal::InputNonFinite` names the input slot rather than the path.
Three duties that the facade's names carry fall to the host there:

- **Map names to slots once.** Resolve each point's path with `input_slot` / `output_slot` at
  startup and keep the slot; a slot is only meaningful for the blob it came from.
- **Supply every slot every frame.** The entry takes one value per input slot and keeps none from
  the previous frame; reusing a stale value in your own buffer is the hold-last substitution the
  engine refuses to make for you.
- **Keep state words with their context.** `state_words` are raw, with no portability tag,
  manifest or checksum; store them with the blob and model time they came from, and authenticate
  them like any other state. At an engine upgrade, discard the raw state words of
  `blob::Executable` or `blob::CheckedExecutable`: nothing checks which version wrote them.

## The engine implements no fail-safe policy of its own

Completeness and type/domain checks do not implement degraded-operation or equipment protection.
If your plant needs to fail safe, that policy lives in the host or equipment. At minimum:

1. **Per-point staleness limits.** `PointSample` carries `at_unix_nanos`
   in the storage port; frame execution does not read it. Track sample age
   yourself and define, per point, how old is too old.
2. **A status reaction policy.** Decide what `Fault`, `Stale`, `Uninitialized` and `Override` mean
   for each input, and act on them before or instead of executing. The engine will not.
3. **A defined safe state, and a path to it.** Know what output set is safe for the equipment, and
   drive it from the host when the input contract is violated — do not expect the sequence to
   produce it.
4. **Plausibility checks on inputs.** Range, rate-of-change and cross-sensor consistency, applied
    before frame preparation.
5. **Equipment protection below the engine.** Any interlock you are relying on to prevent physical
   damage — freeze protection, high-limit cutouts, minimum off-times enforced in hardware — must
   exist in the host layer or in the equipment itself. The engine executes the sequence you gave it
   and nothing else; a sequence that omits an interlock has no interlock.
6. **Delivery-failure handling.** Persisting or delivering a `CompletedFrame` is your operation.
   Its success, rollback, retry policy and actuator acknowledgment are not engine guarantees.

## Time is host-supplied

The engine never reads a wall clock. Model time is host-supplied finite nondecreasing `f64` seconds;
a decrease returns `OcError::TimeRegression`. Its magnitude must not exceed
`MAX_FRAME_TIME_MAGNITUDE` (`f64::MAX / 4`, about 4.49e307), or the frame is refused with
`OcError::TimeOutOfRange` for every model, and restore refuses a snapshot or checkpoint whose clock
is beyond it. Any single difference of two accepted times (a step, or the span since a timer
started) is then at most `f64::MAX / 2`. Accumulated elapsed time (a sum of rounded steps) can round
upward past the exact span; the remaining factor of two keeps it finite for fewer than about 3e15
accumulated steps. Gains and other model maths applied to time are not bounded. UNIX epoch
seconds, milliseconds and nanoseconds are all far inside the limit. A
large finite step (a clock jump from -1e9 to 1e18) is still accepted, and integrators take it in
one step: keep time contiguous yourself. Loaded blocks also enforce representability. The
host owns cadence and any mapping between model seconds and external UNIX timestamps. Realtime
epoch configuration and realtime/storage orchestration are not facade capabilities.

Supply time from a source you trust to be monotonic. The engine cannot detect a clock that jumped.
[Frame continuity](#frame-continuity-is-host-computed) says which clocks keep time, how a host
finds that its clock lost some, and where the origin of a continued engine belongs.

**Stamp a scheduled frame with the instant it was due, not with the moment the loop woke.**
[`oce-cadence`](../crates/leverage/oce-cadence/README.md) holds that arithmetic, with no
dependencies and no `std`. A `Cadence` is the instants `t0 + k * period` up to a horizon, with a
tolerance around each: a quarter of the period unless the host sets another. Choose the horizon far
beyond the run, such as 100 years: no stamp depends on it.

- A host whose frames can be late calls `locate` with its clock reading. On time, it gets the
  instant to stamp the frame with, so the jitter of the loop never reaches the engine. Two readings
  in one window are one instant: do not run a second frame for it, because
  [an equal time still advances state](#one-call-is-one-hosttick-transition).
- A reading between two windows is a late or an early frame: run it at its own time.
- `locate` gives the nearest window, not the instant a late frame was due for. On a 60 s cadence
  at the quarter, a frame due at 120 that runs at 170 is on time for 180. A host that stamps it
  180 has no frame left for the real instant 180. So a host that serves late ticks compares
  `index` with the instant it is serving, and runs the frame at its reading when they differ.
- An error from `locate` means that the declaration is wrong (a `t0` on another time base than the
  readings, for example), that the clock is, or that the horizon has passed. Run the frame at its
  own time, because control must not stop, and raise an alarm: frames are not stamped until the
  cause is fixed. The engine refuses only a time that is not finite or is beyond its limit.
- A host whose scheduler guarantees the instant, such as a simulation, a replay or a hard real-time
  loop, calls `instant(k)`. `k` counts instants since `t0`, so a skipped frame still advances it.
- A clock that counts nanoseconds is converted by subtracting the run's origin in integers and then
  calling `seconds_from_nanos`. An origin near the start of the run keeps the clock fine: one unit
  in the last place is 3.7e-9 s a year into a run and 2.4e-7 s at UNIX epoch seconds.

**Declare the period your frames really have.** A moving window (`CDL.Reals.MovingAverage`) must keep
the history of its whole length. Without a declared period the engine makes room for about two frames
a second, which a host with a frame a minute never fills. A host that knows its period says so when
it constructs the engine:

```rust,ignore
let mut options = EngineOptions::default();
options.frame_period = Some(FramePeriod::from_seconds(60.0)?);
let mut engine = Engine::with_options(options);
```

Every load, resume and seed child of that engine then has windows of the size this period needs, so
state, checkpoints and snapshots are smaller
([measured](benchmarks.md#engine-child-and-snapshot-bytes)). Nothing else about a program changes.
`Engine::declared_frame_period()` returns what was declared, also before a load.

The declaration is a promise that the engine does not check: **every two consecutive gaps between
frames together last at least one period.** In other words, a frame and the second one after it are
stamped at least one period apart. A run that keeps it gives the outputs of an engine without a
period, bit for bit, as long as the clock is fine enough. At UNIX epoch seconds it is, for every
period of 1 ms or more. Near a frame time of 1e12 it is not, for a period of 10 ms: two different
stamps are then at least 1.2e-4 s apart, so frames that are due a whole period apart can be stamped a
little less than a period apart, and a window then joins history points. The warning below reports it.
An origin near the start of the run avoids it.

What a host may do depends on whether it runs frames beside its planned ones:

- **Planned frames only.** Every stamp may be off its due time by less than half a period, early or
  late. A frame may also be skipped.
- **Extra frames too, with the planned ones stamped at their due time.** This is what
  `Cadence::locate` gives a frame that is on time. An extra frame may then lie anywhere between two
  planned ones, as close to either as you like. Any two extra frames must be at least one period
  apart, so one just before a planned frame and one just after it break the promise. A late frame
  that runs at its own reading counts as an extra one.
- **Extra frames too, with stamps read from a clock.** The two planned frames around an extra one can
  then be a little less than a period `p` apart, and a long window forgives very little of that:
  about `p² / (2d + p)` seconds for a window of `d` seconds, which is 0.02 s for a day at a frame a
  minute. Declare less than your period, by the most that one stamp can be early plus the most that
  another can be late: 59.9 s for a frame a minute whose stamps are up to 0.05 s off. Keep any two
  extra frames at least that far apart. That costs a one-day window five more history points.

What follows from the promise:

- **A period too short costs memory only.** Once two real gaps together are shorter than the declared
  period, outputs can change: a window then joins history points, still spans its whole length, and
  its output can be off by up to 6.25 % of the input's range when it has the fewest points there
  are, 8, and by less with more.
- **With uneven frames, declare the shortest normal gap.** The gap of a `MaxGap` schedule is the
  longest one, so it is the wrong number here.
- **With `oce-cadence`, give the same number to `Cadence::new` and to `FramePeriod`.** The engine
  cannot read it from the helper, which sits above the facade.
- **Do not run a backlog of frames with stamps close together.** After a pause, run one frame with
  the actual observation.
- **Act on the warning.** `RuntimeWarningCode::MovingAverageCoalesced` says that frames came closer
  than the period allows. It does not give the declared number; `declared_frame_period()` does. It
  comes once in every run for each window block, at that block's first join. From then on treat that
  block's window as inexact until a fresh start; its later joins are not reported.
- **Keep each warning with the run, beside its snapshots, and show it again after a restore.** The
  restored window remembers that it has warned and does not warn a second time.
- **Keep the period with what you store.** A snapshot and a checkpoint carry it, and a restore into
  an engine with another period, or with none, is refused with
  `EngineStateError::FramePeriodMismatch`. A compiled blob records it, and `from_blob` runs the
  program with the recorded period, whatever it is: a target that needs a certain one asks for it with
  `from_blob_declared`, which refuses any other. Key stored blobs by content id and period, because
  the id does not cover the period. Keep the period beside a replay capture, which does not record it.
- **Plan a change of period as a cold start** of every program of that engine, also the first
  declaration. An engine upgrade starts programs cold anyway, so declare the period in the upgrade
  that first offers it.

**A dwell can end up to its tolerance early, and needs a clock that is right to a unit.** The eight
classes that wait a duration (`Stage`, `Timer`, `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`,
`TrueHoldWithReset`, `Proof` and `VariablePulse`'s minimum hold) decide that it has run by the
[expiry rule](execution-profile.md#dwell-expiry): at the duration, or up to a tolerance before
it, `1e-9 * duration` plus four units in the last place of the larger of the frame time and the
expiry time (the duration itself, for a class that compares an elapsed time), and never more
than a quarter of the duration. That is what lets a delay of thirty 0.1 s frames end at the
thirtieth frame although `f64` cannot hold those instants. Three things follow for a host:

- Supply each frame instant to within a unit in the last place: the nearest `f64` to the real
  instant, or `t0 + k * period` as `oce-cadence` computes it. A clock made by adding the period
  (`t += period`) drifts, and at a large start time (UNIX epoch seconds) its rate is off by more
  than the tolerance covers: a long dwell then ends a frame late, as every dwell could before the
  rule.
- Do not author a duration to end a hair after a frame and expect the next frame: within the
  tolerance it ends at that frame.
- Keep frame steps at or above four units in the last place of the frame time (about 1e-6 s at
  UNIX epoch seconds; under 6e-11 s at run times below a day). On a
  negative clock a smaller step can make `Proof`'s inner timer read expired at one frame and not
  at the next, because the unit shrinks as the clock runs toward zero; and a negative clock that
  passes a power of two toward zero can clear `TimerAccumulating`'s `passed` for a few frames
  across a rising edge of `u`. A clock at or above 0 does neither.

**Pulses need the same clock.** `Sources.Pulse` and `VariablePulse`'s cycle window decide which
cell of their lattice a frame lies in within a tolerance of the same shape (the
[pulse lattice](execution-profile.md#pulse-lattice), issue #910): a frame up to `1e-9 * period`
plus four units in the last place before an edge counts as on it. The first two points above
hold for them too. A clock made by adding the period drifts past that tolerance even from time
zero (at 0.1 s frames, after about 1535 s), and the pulse then opens or closes a frame late.

**Periodic samples need a resolvable clock.** For `SampleTrigger` and the sampled `Discrete`
classes, keep `1e-9 + 4U/P + E < 1/4` in cells at each compared boundary `b = a+kP`.
`U = ulp(max(|b|,|a|))`; `a` is the folded trigger phase or the six-decimal start origin.
For rounded difference `d = t-a`, quotient `q = d/P` and separately rounded boundary
`B = a + (k*P)`, `E = ulp(|d|)/P + ulp(|q|) + 2*ulp(1) + 4*|ulp(max(|B|,|a|))-U|/P`.
See the [derivation and edge contract](design/periodic-sample-index.md). A frame within
the `2E` band around the early edge may count on either side, deterministically. The same
uncertainty applies at the trailing edge of a first-frame gate. Outside
the domain, admitted clocks still have monotone indices and bit-identical restore
continuations, but the host cannot rely on which frame samples.

## Frame continuity is host-computed

OBC §7.16 lets a variable keep its value until it is changed, so a sequence cannot tell a fresh
sample from a held one. A rule that needs to know that an observation was lost reads it from an
ordinary Boolean input, **frame continuity**: true when no scheduled observation was missed since
the previous frame. The engine does not compute or inject it. The host supplies it, and
[`oce-cadence`](../crates/leverage/oce-cadence/README.md) ships the tracker, `FrameContinuity`, so
that the logic is tested in one place. The design note `docs/design/frame-cadence.md` has the
reasons; this section is the contract.

**What a host must do, in one sentence: poll within a quarter period of the declared instant, and
report what the tracker cannot see.**

### The rule

A host declares a schedule: a `Cadence` (the instants `t0 + k * period`, each with a window of
arrival times around it), or a maximum gap (below). Under a cadence:

> A frame is continuous when no break is pending, the frame lies in a window, and every window
> that begins after the previous accepted frame ends at or after this one. A tracker's first frame
> is continuous only when it lies in the first window. Anything the tracker cannot decide reads
> false.

The rule compares frames with windows, never with each other. Two frames in one window, or a frame
at an equal time, never make a frame read false. One extra frame less than a period from one
dropped frame stands in for it: the inputs were read that close to the instant.

A verdict carries the flag, a reason (`Continuous`, `Pending`, `Missed`, `Unplaced`), the number of
empty windows, the causes it consumed, and a **margin**: the frame's distance in seconds to the
nearer end of its window, negative for a frame in no window. A margin that shrinks toward zero is
drift between the host's timer and its declaration.

### Tolerance, and what the flag guarantees

The tracker cannot know which instant a host meant a frame for. Call a frame's error `e` its
distance from that instant: the phase error of the declaration plus the frame's jitter `j`. `T` is
the period and `J` the tolerance, a quarter of the period unless the host chooses another.

| What holds for every frame | What the flag does |
| --- | --- |
| `e <= J` | It is exact: the frame after a dropped instant reads false, and no other frame does. |
| `e < T - J`, or `j < T/2 - J` whatever the phase | No drop is hidden. A frame with an error above `J` is in no window and reads false, which is safe. |
| Neither | **A frame can land in a neighbouring instant's window and hide a drop there. This is the one silent failure of the flag**, and only the host's timing prevents it. |

On the default quarter, jitter below a quarter period is therefore enough to be safe, whatever the
phase; the phase has to be right as well for the flag to read true. `Tolerance::Half` never meets
the second bound: a host that opts into it needs phase and jitter together below half a period,
so its timer must run on the clock that stamps the frames (duty 2).

False when nothing was lost costs a rule availability. True after a loss is what must not happen.

### Unknowns read false

| Case | What the tracker does |
| --- | --- |
| A tracker's first frame lies outside the first window | False. |
| A frame before the start (a `t0` in the wrong unit, for example) or after the last window | `verdict` refuses it (`BeforeStart`, `PastHorizon`), and the total `flag` returns false with no token. If the host runs the frame anyway, the next verdict sees the engine's newer time and pends `Restore`. |
| A time that is not finite, a stale or used token | Refused. `flag` reads false. |
| A frame before the last accepted one, or a frame or sighting before the last sighting | The tracker pends `ClockStep`. A frame before the last accepted one is also refused (`Regression`); the engine refuses it too. The clock is looked at before the range, so a time before the start counts. |
| A frame in no window | False, with the reason `Unplaced`, or `Missed` when a window was left empty as well. |
| A new tracker over an engine that holds a frame; an engine restored or re-seeded under its tracker | The engine's last frame time differs from the tracker's. The tracker pends `Restore` and adopts the engine's time. |
| The host ran a frame without a verdict, never called `accept`, or executed at another time than the verdict's | The same check: `Restore`. **A host that never calls `accept` reads false for ever.** |
| A report made, or a lapse found by `sighted`, while a frame runs | It stays for the next frame: `accept` clears exactly what its verdict consumed. |
| The engine refuses the frame | The host does not call `accept`. Everything the verdict consumed stays pending, so a retry reads the same or false. |
| No sighting yet, or none since the last was dropped (reported sightings) | False. The start time is not a sighting. |

### The causes, and the host's duties

The tracker finds some causes from the frame times and the engine marks. Only the host knows the
others, so it **reports** them with `report(Break::…)`, and the next frame then reads false
whatever the times say.

| Cause | How it shows |
| --- | --- |
| Missed poll, no frame ran | An empty window between two accepted frames. Under a maximum gap, only if the gap is exceeded; report `Refused` to read false without waiting. |
| Missed poll, the frame ran on a held or default value | Not in the times: duty 4. For a frame on the held value, under a rule that states [the longest gap it accepts](#a-rule-that-states-the-longest-gap-it-accepts), a silence longer than that gap. |
| Lapsed subscription | Not in the times under a cadence: duty 4. Under reported sightings, a silence longer than the gap. |
| Clock step backwards | A time before one the tracker holds. A step that no such time shows: duty 1. |
| Restart or restore | A new tracker over an engine that holds a frame. Under a tracker that lives on: duty 3. |
| Re-anchor | Not in the times, and not in the engine marks: **the tracker cannot detect a re-anchor.** The engine has no re-anchor call yet; issue #1167 adds it, with the skipped model time in the marks. Until then a host that skips model time by any means reports `Reanchor`. |

Each duty below is something the tracker cannot see. The third column is a sequence that reads
true without the duty, on a 60 s cadence at the quarter unless it says otherwise.

| | The host | Without it |
| --- | --- | --- |
| 1 | Reports `ClockStep` whenever its clock loses time while it runs: a step back, a stop, or a wrong reading ahead that is corrected later. It checks **the very reading that stamps the frame** against a second clock ([below](#which-clocks-keep-time)). Comparing a reading with the previous one is not enough. | Frame at 60. The frame due at 120 is lost while the clock loses a minute. The next one reads 120: true. |
| 2 | Runs its timer on the clock that stamps the frames when its jitter is not below `T/2 - J`; at `Tolerance::Half` every host must. A host that starts a free-running timer again declares its cadence again, with a new tracker. | At the half: frames at 0 and 60, a restart, frames at 151 (false) and 211 (true). The one due at 271 is dropped, and the next, at 329, reads true. |
| 3 | Reports `Restore` whenever it restores the engine under a tracker that keeps running, also when it puts back state words alone. | Frames at 0 and 60, saved. The clock loses 120 s, and the frame due at 180 reads 60 again: false. The saved state comes back, whose last time is also 60. The next frame reads 120: true. |
| 4 | Reports `MissedPoll` or `LapsedSubscription` before **every** frame that runs on a held or stale value, not once. An input that arrives by change of value is held by design: it gets its own tracker with reported sightings. **One exception:** for a rule that states [the longest gap it accepts](#a-rule-that-states-the-longest-gap-it-accepts), a lost poll whose frame runs on the last value is not reported as `MissedPoll`. | The poll fails at 60 and at 120, reported at 60 only: 120 reads true. |
| 5 | Keeps the order of a frame (below): nothing else touches the engine from the marks to the `accept`. | A restore or a re-seed between the marks and the execution is never detected, at that frame or at any later one. |
| 6 | After a re-anchor inside a frame, takes the marks and the verdict again before it submits the frame again. The re-anchor call does not exist yet (issue #1167). | The frame submitted again unchanged carries the first verdict's true across the interval nobody evaluated. |
| 7 | Calls `accept` only for a frame the engine accepted, and for every such frame. | At a new time the marks show the mistake. At a time equal to the last one nothing does, and the pending causes are gone. |
| 8 | Stamps with a clock that runs through a suspend, or reports `ClockStep` on every wake-up. | Frames at 0 and 60. The machine sleeps for an hour, and so does its clock. The next frame reads 120: true. |

**A tracker belongs to one process and one declaration, and has no saved form.** The host makes a
new one in every new process, for every engine it loads, restores or seeds, and for every new
declaration. A saved tracker would be wrong: frames run at 0 and 60 and the state is saved with
the tracker; the power is out for three hours, and the machine boots at its saved time. The frame
at 120 passes every check, and no host can know.

A new tracker costs one false frame on an engine that holds a frame, and none on an engine that
holds none: nothing was lost from it. Under reported sightings a new tracker also reads false
until a sighting has come and one more frame has passed, unless the host seeds it from the
tracker it replaces ([below](#maximum-gap-and-what-a-sighting-is)). A forward step of the clock needs
no report: it shows as an unplaced frame or an empty window, or it stays within the tolerance and
no observation was lost.

A host keeps one tracker per engine and per schedule, and supplies the conjunction of their flags.

**The flag says that a reading was lost, not what a rule does about it.** A rule that judges a
whole day must still be fed every slot of that day, with its own sample flag false for a lost one.
A host that answers a false flag by starting an instance afresh changes what such a rule sees: a
fresh start in the evening makes the day close on a few hours of data.

### One late frame gives one false verdict

Frames at 0, 60, 140 and 180 read true, true, false, true, and so do 0, 60, 170 and 180. The late
frame reads false, because the window of 120 is empty. The frame after it reads true: the late
frame was accepted, and no window lies between the two. A host that wants the frame after a late
one to read false as well reports `Break::Other` before that frame's verdict. It still calls
`accept` for the late frame, which the engine accepted (duty 7). Leaving the `accept` out instead
would break that duty, give the misleading cause `Restore`, and not show in a replay of the
trace.

### The order of a frame

1. Poll the inputs, and report what the poll revealed.
2. Read the engine marks.
3. Take the verdict (`verdict`, or the total `flag`, which never returns an error).
4. Write the flag into the frame's inputs.
5. Execute at the verdict's time, the same `f64` bit for bit.
6. Call `accept` with the verdict's token if the engine accepted the frame.

Nothing else touches the engine from step 2 to step 6: no restore, no re-seed, no re-anchor, no
other frame. A report raised after the verdict waits for the next frame. A different execution time, or a frame
run without a verdict, shows as `Restore` at the next verdict.

**The marks come from the engine**, read just before the verdict, never from the host's own
bookkeeping: the comparison exists to catch that bookkeeping going wrong.

- On the facade the mark is `Engine::last_frame_time()`: the model time of the last accepted frame,
  `None` before the first frame and after a re-seed.
- On the `no_std` blob entry it is `Executable::time()`. `restore_state_words` leaves that time
  unchanged, so a firmware host that puts state words back reports `Restore` itself (duty 3).

### Maximum gap, and what a sighting is

A maximum gap is a schedule without instants. Use it for a host with no fixed phase, such as a
loop that sleeps a period after each frame, and for an input that arrives by change of value or
more slowly than the frames.

- **`MaxGap::frames(start, period)`**: each accepted frame is a sighting, at most one and a half
  periods after the one before, and the first within a quarter period after `start`. The host
  polls every input on every frame and **submits no frame beside its scheduled ones**: here one
  extra frame can hide two dropped ones (frames at 0, 60, 150 and 240 all read true).
  `frames_with_gap` takes a gap from one period to below two as an explicit choice; a wider gap
  hides more.
- **`MaxGap::reported(start, gap)`**: each `sighted(time)` call is a sighting, and frames are not.
  A frame reads true when the last sighting is at most `gap` before it. **True then means only "no
  silence longer than `gap`"**: it says nothing about dropped frames. Use one tracker per
  subscription, because a tracker shared by two stays true while one of them is silent, and supply
  the conjunction with the frames' own tracker. A rule that states the longest gap it accepts needs
  [less than that](#a-rule-that-states-the-longest-gap-it-accepts).

A maximum gap has no check of the clock's resolution, so too coarse a clock fails open. Frame steps
of at least four units in the last place ([above](#time-is-host-supplied)) are the host's to keep.

**A sighting is evidence that the host's copy of the input's value is current at that time**: a
notification that carries the value, or a successful re-read. A keep-alive that carries no value
counts only when the transport numbers its messages and the host reports every gap in the
numbering as `LapsedSubscription`, and only while the host holds a value for it to vouch for.

**A sighting carries the time a frame taken at the same moment would carry.** A value polled for a
frame carries the frame's own time, the stamp and not the raw reading. A sighting later than the
next frame counts as a clock step. In doubt an earlier time is safe.

The tracker drops the last sighting whenever it can no longer vouch for the copy: on a clock step
it finds or is told of, on a reported lapse, on a sighting that is not finite, and on a restore
before the first sighting. After a drop the flag stays false until a sighting arrives, and for the
first frame after that sighting too, since there was nothing to measure the silence from.
`last_sighting()` reads what the tracker still holds, and `None` after a drop.

**Give a new tracker what the process knows, and nothing more.**

- **The same process** (it released a hold, or replaced an engine): the only source of a seed is
  the tracker being replaced. Report every loss of time you know of, read
  `last_sighting()` from the old tracker, and give each new reported tracker that time, moved to
  the new engine's time, with `sighted`. It may lie before the schedule's start. Without a seed
  the flag stays false until the input's next sample, and a host with two change-of-value inputs
  that starts afresh on every false verdict never recovers, because their samples never arrive
  at the same frame.
- **When `last_sighting()` is `None`, give nothing.** The tracker has dropped its sighting: on a
  clock step or a lapse, reported or found by the tracker itself. The new tracker then waits for
  a real sighting. A sample time the host keeps for itself is not a seed, because the host does
  not know of every step the tracker found. Without this: a sample at 100, then the clock loses
  30 s and the next frame reads 80, which the tracker takes for a clock step. The host reported
  nothing, gives a new tracker the sample at 100, and its frame at 150 by the clock, 80 s after
  the sample in truth, reads true under a gap of a minute.
- **A new process**, on the same boot or not: the subscription was dead, and a change may have been
  lost. Subscribe or read every input again before the first frame, and count that reading as the
  sighting. A saved read time would let the flag read true over a value nobody checked.
- **Order:** give the sighting before the first verdict. A restore that the tracker sees before
  any sighting counts as a drop, and the second frame then reads false too.
- **Time:** a seed later than the first frame counts as a clock step and is dropped, so use the
  frame's own time when the reading is later.

**Declare the gap smaller by the allowance of the clock check.** A host whose clock can be set uses a
[`ClockCheck`](#which-clocks-keep-time), which does not find a loss up to its allowance. The tracker
then counts that much less silence than there was. With a gap of 60 s and an allowance of 15 s, a
frame can read true after a true silence of 75 s, on a running tracker and on a seeded one. So choose
an allowance above the noise of a pair and small against the gap, and declare a gap that is smaller by
the allowance than the one the rule needs: 45 s here, for a rule that needs 60 s. A seeded tracker also has one check
less: a new engine that has run no frame has no last frame time, so until its first accepted frame a
step back does not show as a `Regression`. A frame before the seeded sighting still shows as a clock
step.

### A rule that states the longest gap it accepts

The card of a rule can state the longest gap between two readings that the rule accepts. For such a
rule the frames' own tracker, on a `Cadence` or on `MaxGap::frames`, is stricter than it has to be: one
dropped frame breaks the flag, although no reading was missed for longer than the gap. Use the recipe
below. The advice above to take the frames' own tracker into the flag stays only for a rule that needs
every scheduled frame; the clock-check allowance and the seeding of a new tracker apply here too. The
library's design note says
[which rules state a gap and how it is worked out](https://github.com/jscott3201/open-control-library/blob/development/docs/design/event-counters-v2.md#the-longest-gap).

For every input, polled or not:

- **One `FrameContinuity` on `MaxGap::reported(start, gap)` for each input**, with the longest gap of
  the rule, less the allowance of the [clock check](#which-clocks-keep-time) where the host has one.
  This is the declared gap below. The flag is true when all the trackers read true.
- **Report a refused frame that you do not run again as `Refused`, to every tracker.** A tracker may
  have been given a reading for that frame, and no accepted frame used it.
- **The other [duties](#the-causes-and-the-hosts-duties) stay**, with the one exception for a lost poll
  that comes next.

For an input that the host polls:

- **Before the verdict of a frame, give `sighted` the time of the reading that this frame uses, and
  only when the reading is new.** A value polled for the frame carries the frame's own time.
- **Do not report a lost poll as `MissedPoll`.** Run the frame on the last value, never on a default:
  the gap measures the loss. A report makes the next frame read false, which can reset the rule at
  every lost poll. This is the exception to [duty 4](#the-causes-and-the-hosts-duties).
- **No tracker of the frames, where every input of the rule is polled.** While the frames stall no
  frame uses a reading, so there is no sighting, and the next one shows the gap.
- **Choose both periods from the declared gap, with some margin.** Where polls and frames run on
  separate timers, one lost poll gives a gap of up to one frame period plus two poll periods, and
  jitter adds to that. Fast polls alone do not help: with polls every 30 s and frames every 300 s, the
  readings that frames use are still about 300 s apart.

For a value that arrives only on a change, give `sighted` the time of each notification and of each
re-read that was answered with the value. Read the value again at least once in each declared gap. A
re-read that differs from the held value counts as well, and its value replaces the held one. A
re-read without an answer, or answered with an error, and a reading that arrived too late to be used,
give no sighting. Never give the time of a frame for a value that is only held. Where the frames run
behind the clock, give each sighting after the verdicts of the frames before its time and before that
of the first frame at or after it, in the order of their times: a sighting later than the next frame
counts as a clock step.

**Where an input of the rule arrives only on a change, the host must also track the frames.**
Notifications and re-reads can go on while the frames stall, and then they do not show the stall: a
value that changed and changed back in that time reached no frame.

- **Keep one more `FrameContinuity` on `MaxGap::reported(start, gap)`**, with the same declared gap, and
  take its verdict into the flag. Each time the engine has accepted a frame, give this tracker the
  time of that frame with `sighted`. It is a tracker of the frames, not of a value, so this does not
  touch the rule that a held value never gets the time of a frame.
- **What it does.** One dropped frame within the gap keeps the flag true. After a stall longer than the
  gap, the next frame reads false, and so does the one after it. The first frame of a new tracker
  reads false too, unless the host seeds it from the tracker that it replaces.
- **When a polled input stands in for it.** If another input of the rule is polled for each frame, so
  that its reading carries the frame's own time, the tracker of that input shows the stall already.
  If its polls run on a timer of their own, it can miss a stall that is longer than the gap by no
  more than the age of the reading. Then keep the tracker of the frames.

### Which clocks keep time

A host that stamps with a clock nobody sets, and that runs through a suspend, has nothing to
check. **This is the simplest host, and the one to build.** On Linux that clock is
`CLOCK_BOOTTIME`.

"Monotonic" does not mean that a clock runs through a suspend. Linux's `CLOCK_MONOTONIC` does not
count the time the system is suspended
([clock_gettime(2)](https://man7.org/linux/man-pages/man2/clock_gettime.2.html)). Rust's
[`Instant`](https://doc.rust-lang.org/std/time/struct.Instant.html) leaves it open, and today reads
clocks that stop: `CLOCK_MONOTONIC` on Linux, `CLOCK_UPTIME_RAW` on macOS. **A paused virtual
machine can stop the clock too**, and give its guest no wake-up to see. A host with a second time
reference can see such a pause as wall time that ran on alone, and reports `ClockStep`.

A host whose stamping clock can be set reads it together with a second clock that keeps time, as
one pair, for every frame. `oce_cadence::ClockCheck` holds the rule: it keeps the largest
difference between the two since its last finding, and finds a loss when a pair's difference lies
below that by more than an allowance. The host then reports `ClockStep`, and **stamps the frame
from that very pair's reading**. The allowance lies above the noise of a pair; at the quarter it
stays below `T/2 - 2j`, which is 20 s for a 60 s cadence with 5 s of jitter.

Other ways to look fail. Comparing with the difference at the last report misses a clock that
gains and later loses the same amount. A second pair read after the frame's reading misses a loss
that is corrected in between. The crate's tests hold both sequences.

### Keep the time base of a continued engine contiguous

**Fix the origin of the stamping clock once per process, for each engine, and do not move it on a
running engine.** A clock that counts from boot restarts at zero, so the origin is what ties its
readings to model time.

- The origin of a fresh or restored engine is the **planned instant**, not the reading of a first
  frame that woke late. Blocks that sample on multiples of a period miss their sample when a frame
  is stamped slightly early, and an origin taken from a late first frame gives early stamps from
  then on.
- After a restore, the engine leaves it to the host what the outage means. There are three choices:

  1. Model time goes on by one period, and the outage is not counted: choose the origin so that the
     first frame follows the restored last frame time by one period.
  2. Model time includes the outage. Integrators, `MovingAverage` and `TimerAccumulating` count it
     with the last input before the snapshot, and a reset at the first frame discards it. A `Timer`
     or a `TrueDelay` counts it only if its input was true at the snapshot and is true at the first
     frame; a false reading there resets it. A delay that would have run out during the outage ends
     at that frame at the earliest, so nothing behind it saw it sooner ([restore continues model
     time](state-compatibility.md#continuation-of-published-library-rules)).
  3. A fresh start: load the model again and restore nothing.

  A Library rule takes the first only under the conditions its schema names, one of which is that no
  frame was missed, and otherwise the third ([what "restart" means for a
  rule](https://github.com/jscott3201/open-control-library/blob/v0.4.1/SCHEMA.md#rules)).
- With model time kept contiguous, a rule that looks for a gap in model time does not see the
  outage. The frame-continuity flag is what tells it: the first frame after a restore reads false.
  The Library's eight counter rules look for a gap in model time until
  [open-control-library#285](https://github.com/jscott3201/open-control-library/issues/285)
  replaces them, so a host starts those cold after an outage.

## One call is one HostTick transition

The engine uses the fixed [HostTick v1 execution profile](execution-profile.md). Every successful
`execute_frame` call advances state once, even when its model time equals the previous timestamp. Equal time
means zero elapsed time to timers and integrators; it does not make the call observational. In
particular, `CDL.Logical.Pre` emits its stored Boolean and latches current input once per call.

Do not execute repeatedly at one timestamp to imitate Modelica event iteration. The engine does
not search for a fixed point, and every stateful block updates on each call. A `Pre`-cut Boolean loop
that cannot converge under Modelica may continue changing on every tick call without a diagnostic.
The completed result retains that transition's boundary outputs and diagnostics; latest-state
inspection can subsequently change. A host simulation loop is a sequence of complete submissions,
not an implicit restart. Split schedules continue the existing state. Earlier successful frames
remain committed if a later frame refuses, but that refusal stages no prefix. Use a fresh load or
a run seed for a fresh run, or a compatible process-local checkpoint for branching/rewind. There is no
whole-horizon transaction.

## Start independent runs from one load

Call `Engine::into_run_seed` after loading, before running or restoring. The engine must be
running, with no pending edits, taint or previous time, and still eligible for durable restore.
Even a reload cannot reset the lifetime accepted-frame count to zero. Drop prepared frames and
slot maps for the current generation first. A clean halt/resume is fine. On refusal the error
pair contains the original boxed engine and `OcError::State { source: EngineStateError::NotPristine }`.

Each `RunSeed::fresh_engine` starts at sequence zero with the original parameters, execution
mode, declared frame period, CXF byte limit and non-finite input policy. Prepare frames and slots
on that child.
The seed holds no state template and has no stored form. Child construction can return `Load`,
`Build` or `CheckedLoad`.

Children share the program the seed loaded: the validated graph, the schedule, the I/O inventory,
the load metadata and the program record their checkpoints refer to. A host that runs one program on
many units therefore pays for the program once. Each unit adds its own blocks, state, parameter
table and, in Checked, candidate workspace ([measured
figures](benchmarks.md#engine-child-and-snapshot-bytes)).

A resume with parameter edits gives that child a private graph and a private program record, which it
keeps; the rest of the program stays shared. The graph is copied for any staged edit, even one that
sets the value the parameter had or that the resume then refuses. Budget for one more graph for each
tuned unit, and for old and new state side by side during the rebuild. The record is small beside it:
it holds an identity, the order of the connectors and no name but the model id. A reload gives the
child a whole program of its own.

Dropping the seed frees nothing that a child still shares, and the last holder of each part frees
it. So nothing is freed while one child has neither been tuned nor reloaded. Once every child has
been tuned, the seed's graph and record go with the seed; once every child has reloaded, all of it
does. A checkpoint shares the record alone.

## Durability is the host's

The engine is pure: it owns no storage backend, `oce-api` does not depend on `oce-store`, and no
load, frame, snapshot or restore calls a storage port. Persisting anything is a separate host
operation. A load hands you the persistable model as plain data:

```rust,ignore
use oce_store::host::persist_loaded_model;

let (report, loaded) = engine.load_cxf(&cxf_bytes)?; // engine state is committed here
// `your_store` is your adapter behind the port, or `oce_store::MemStore`.
let input_handles = persist_loaded_model(&your_store, &loaded.model, loaded.input_points())?;
your_store.commit()?;                                 // the commit boundary is yours too
```

`persist_loaded_model` calls the storage ports in this order, stopping at
the first error: `Durable::recover` (so the save lands after recovered state, never under it),
`ModelStore::save_model`, then `PointStore::resolve_points` for every input point, refusing a
backend that returns a different number of handles with `StoreError::Validation`. The three steps
are also public on their own (`oce_store::host::{recover, save_model, validate_inputs}`) for a host
that interleaves its own work. The returned handles are in `input_points()` order; they are yours to
bind to your point layer or to drop, and the engine never reads them. The helper takes plain data only — `loaded.model` is the
`ResolvedModel` the port takes unchanged (both crates share the `oce_model::resolved_model` DTOs)
and `loaded.input_points()` yields `(canonical path, value type)` pairs — so `oce-store` never
depends on `oce-api`.

What it does not do is yours: it never calls `commit`, and it rolls nothing back. The engine has
already committed the load when you persist, so a failure here leaves the engine loaded and
running with the store partly written; whether to retry, delete the model or refuse to start is
your policy. Nothing you persist is read back by a frame.

## Stored bytes are opaque

One rule holds for a compiled schedule, a state snapshot, an exported program manifest and the bytes
that `Engine::canonical_content_bytes` returns: store them, pass them on, compare them for equality,
hash them or sign them. Never read a field out of them, change them or build them. Before 1.0 the
layout can change with any version, and the format revision in the bytes stays 1 when it does. A
[replay record](replay-record.md) is not covered: its own page gives its layout and its rules.

- **A compiled schedule, a snapshot and a manifest** are read only by the engine version that wrote
  them. Every other version, older or newer, refuses them with `EngineVersionMismatch`. The version
  is major, minor and patch. Two builds can share it and still differ, so
  [the host's own envelope](#persist-engine-state-outside-the-engine) names the build.
- **A content id** is text: `oce:canon1:` and 64 lowercase hexadecimal digits. Compare the whole text,
  for equality, and only ids from one engine build. Another build can give the same document another
  id that also starts with `oce:canon1:`, and `ContentId::parse` accepts both. So store beside an id
  which build gave it. The engine version alone does not name a build.

**After an engine update**, load the CXF again and apply your parameter edits again (`halt`,
`set_param`, `resume`). Then compile the schedule, export the manifest and ask for the content id.
The old ones include the edits that a `resume` applied, and the CXF that you loaded does not. No
snapshot carries over: [start the state afresh](#persist-engine-state-outside-the-engine).

Equal bytes of two schedules mean the same program. Different bytes do not prove another one, because
connector order, the namespace of the names and the
[declared frame period](compiled-schedule-blob.md#the-declared-frame-period) are in the bytes and not
in the content id. Compare content ids for that question.

To learn what an artefact holds, ask the engine:

| Question | Call |
| --- | --- |
| What is in this schedule, and does this build accept it? | [`oce_api::inspect_blob`](compiled-schedule-blob.md#inspecting-a-blob) |
| Do two schedules differ in content id, block classes or initial state? | [`oce_diff::compare_blobs`](../crates/leverage/oce-diff/README.md#the-blob-comparison) |
| `restore_state` refused with `ProgramMismatch`: what differs first from the program whose manifest you stored? | [`ProgramManifest::compare`](state-compatibility.md#the-exported-program-manifest) |

## Persist engine state outside the engine

**Stage clock and recovery (#1057, #1051).** Choose a clock origin and resolution at
which positive holds advance time. For example, a nanosecond can disappear at a
Unix epoch in seconds. A 28-day gap at a one-second hold is ordinary: supply the
next actual observation on the [time base that the host
chose](#keep-the-time-base-of-a-continued-engine-contiguous). Do not insert catch-up frames.

In Reference and Checked, **any** scheduled Stage with `holdDuration > 0` and
`t + holdDuration == t` in binary64 stops the whole frame before input writes,
including startup, repeats and idle periods. `ModelTimeUnrepresentable` also
covers sampled clocks; it does not identify a block. No new output, warning or
accepted sequence position is produced. Apply your failure policy, not the
previous output as a new command. Changing inputs alone cannot help, and
waiting may not help. Resume only on a real, admissible observation at or
after the last accepted time. For persistent failures, recommission with
a suitable hold or a fresh, consistent relative time base after checking
absolute-time dependencies. Never rebase live state, clamp time or clear an edge.
Raw `eval_tick` callers must run `oce_graph::frame::check_time` before staging;
direct block callers must check `Block::time_is_representable` on each frame.

If an older run lost a positive hold at either sign of `Stage`'s deadline and the
settled firing condition stays true, snapshot and checkpoint capture and restore
return `InvalidBlockState`, even at that instant. This includes genuine states:
a middle stage may clear on a later input while a top stage can stay latched.
Direct capture failure leaves the engine runnable, but gives the host no continuation
image. Both embedded blob modes reject those same latched words on import. In `oce-replay`,
the live refusal follows the frame refusal policy; a scheduled snapshot on
that row captures the unchanged state. A separate capture error still ends replay.

Revalidate stored continuations before relying on them. On refusal, use a trusted,
compatible same-version state and its matching input position, or follow your
equipment's fresh-start recovery procedure. Never edit the latch or shift the
saved clock to force acceptance. See the [decision and examples](design/restored-clock.md).

**Know the length first.** `Engine::state_snapshot_len` gives the exact length of a snapshot before
any capture. A snapshot holds the state and the identity of its program, not the program's names, so
the length follows the number of connectors and state words. It is one number for a loaded program,
before its first frame and after any other. Ask again only after a load or a `resume` with edits. A
host can size its storage from it, and one buffer as long as the largest answer serves every unit.

**Capture on the frame thread, encode on another.** `Engine::state_snapshot` copies the state and
encodes it, and the encoding is most of its time. A host that must not spend that between two frames
splits the call. Take one `Engine::checkpoint` before the run, which allocates the buffers. After a
frame, `Engine::checkpoint_into` copies the state into them. `EngineCheckpoint::write_snapshot`
writes the same bytes later, on any thread, without the engine:

```rust,ignore
let mut ready = engine.checkpoint()?;      // once: allocates the buffers
let mut encoding = engine.checkpoint()?;   // the second set, for the encoder
let mut bytes = vec![0; engine.state_snapshot_len()?]; // once, and after a load or an edited resume

engine.checkpoint_into(&mut ready)?;       // between two frames: a copy, no allocation
std::mem::swap(&mut ready, &mut encoding); // `encoding` and `bytes` go to the encoder's thread
let written = encoding.write_snapshot(&mut bytes)?; // there: no allocation either
store(&bytes[..written])?;
```

Neither step allocates, so the two checkpoints and the buffer are the whole cost of a capture.
`write_snapshot` refuses a buffer that is too short with `BufferTooSmall`, which says how long it
has to be, and writes nothing into it. It leaves the rest of a longer one alone. The bytes are ready
to store: they have passed the decoder. `EngineCheckpoint::to_snapshot` returns them in memory of
their own instead.

**Keep two checkpoints for this.** A capture needs its checkpoint for itself, so while one is being
encoded the next capture goes into the other. If the encoder still has one when a capture is due,
capture into the one you have again, or skip the capture: never wait for the encoder on the frame
thread. Checkpoints hold no engine. A pool of them can serve many units of one or several programs;
each grows to the largest program it has held.

A refused capture leaves the checkpoint it was given bit for bit as it was. So after `FrameTainted`
the last accepted capture is still there, to restore or to encode. Do not store a checkpoint's
snapshot under the time of the frame whose capture was refused: the bytes carry the time of the
capture that succeeded.

A checkpoint costs its buffers
([measured figures](benchmarks.md#engine-child-and-snapshot-bytes)). The record it shares with the
engine is part of what a loaded program keeps, and holds an identity, the order of the connectors and
the model id. A checkpoint of a program that nothing else holds any more keeps that record until its
next capture or its end, and then frees three small allocations.

**Store the program's manifest once, beside its snapshots.** A snapshot names its program by an
identity and a model id, and by nothing else. When a stored snapshot meets another program,
`restore_state` refuses it with `ProgramMismatch` and both of these, but cannot say what differs. A
host that wants to know exports `Engine::program_manifest` once for each program, after a load and
after a `resume` with edits, and stores the bytes under their `identity()`:

```rust,ignore
let manifest = engine.program_manifest()?;
store_program(manifest.identity(), manifest.as_bytes())?; // once for each program

// After a refusal: what changed since the snapshot was taken?
let was = ProgramManifest::from_bytes(&stored_program(snapshot.program_identity())?)?;
if let Err(difference) = was.compare(&engine.program_manifest()?) {
    report(&difference); // for example: block urn:site:fan.con state length
}
```

The export spells every name of the program and costs as much, so it does not belong between two
frames. A host that has no use for the reason needs no export: capture and restore never read one.
It is readable by the engine version that wrote it, like a snapshot, and its bytes carry authored
names, so protect them as you protect the model.

A declared frame period is not part of the identity and not in the export. A snapshot of an engine
with another period, or with none, is refused with `FramePeriodMismatch`, which holds both. The check
comes before the identities are compared and holds for every program, also for one without a moving
window ([what to declare](#time-is-host-supplied)).

`Engine::state_snapshot` returns the engine-owned canonical bytes needed to continue a run. It does
not write them anywhere. `Engine::checkpoint`, `checkpoint_into`, `state_snapshot`,
`program_manifest`, `restore_checkpoint`, and `restore_state` call no storage port. The [state
contract](state-compatibility.md) defines the same-loaded-executable guarantee, typed refusals and
portability limits. The host owns durable storage and an authenticated sealed envelope binding
**exact snapshot bytes** to its model, its approved compiled-build/deployment qualifier, freshness
and generation. Verify that envelope **before** `EngineStateSnapshot::from_bytes`, then pass only
the OCE bytes. The engine refuses a snapshot another engine version wrote
(`EngineStateError::EngineVersionMismatch`, at `from_bytes`); that is all it checks about the bytes'
origin. OCE emits, accepts, stores and enforces no build token: an equal engine version, ABI,
program identity, package or catalog fact does not authenticate a build.

Capture only after a model has loaded successfully and while no parameter edits are pending. A
durable capture also requires authored stable identities and registered state contracts for every
stateful block; a load refuses a model without them. The decoder enforces a 64 MiB limit, checks
every field against its bound, and checks an integrity trailer. Capture runs this same decoder
before returning a successful artifact. Format and execution ABI are revision 1 and stay 1 until
1.0.0; the header also names the engine version that wrote the snapshot, and only that version
restores it, so plan a version upgrade as a cold start or a restart on the prior qualified build. To
key stored snapshots and compiled-schedule blobs by that version, record the `major`, `minor` and
`patch` fields of `oce_api::ENGINE_VERSION` in the envelope beside each one. `EngineVersion` has no
`Display`, `Hash`, `Ord` or serde implementation, so the host spells out the three numbers itself.
They are the value both headers carry and the `expected` of an `EngineVersionMismatch`, so before
decoding the host can tell which stored bytes this build will refuse by version. A matching version
predicts only that check: the trailer and the restore checks, the program identity first among them,
can still refuse the bytes. Two builds of one version are not told apart: the sealed envelope is
still what binds bytes to the model, the build and the deployment that wrote them ([wire
revision](state-compatibility.md#wire-revision-and-integrity)).
Whether the values and words fit a program, and class-specific block-state invariants, are checked
during restore, when a target engine is available.
The trailer detects accidental corruption; it is not an authenticity or freshness proof. Protect
snapshot bytes according to the trust boundary of the host that consumes them.

Durable continuation has a narrow restore window:

1. Stop command delivery and fence the old process/actuator owner. An OCE halt is not this fence.
2. Read bounded host-envelope bytes using the host's durable-publication/recovery policy. Reject
   partial writes; authenticate the exact payload and build/deployment qualifier, freshness,
   rollback/replay policy and deployment generation before decoding. Package version or an FNV tag
   is insufficient. Refuse a mismatched build/deployment here, outside OCE.
3. Parse only approved OCE bytes with `EngineStateSnapshot::from_bytes`. `EngineVersionMismatch`
   means another engine version wrote them: do not edit the header; restore on that version or
   cold start. Inspect `portability()` for placement, without treating it as build or numerical
   qualification.
4. Load the exact compatible executable/parameters into a fresh target. Load has no external
   effects; anything your host persisted around a load is yours to reconcile.
5. Call `restore_state` before any accepted frame, dirty-parameter resume or either earlier restore.
   On refusal do not patch bytes, retry on an advanced target or bypass admission. Select a
   qualified target, approved cold start or rollback under host policy.
6. Reconcile external point values, quality, timestamps, histories and backend transaction state.
   Re-establish model-time/wall-clock mapping and choose the first complete, quality-approved
   observation set. An equal-time retry executes again; OCE has no durable delivery acknowledgment
   or engine-owned replay sequence position.
7. Acquire the new generation's exclusive actuator authority/lease and verify fencing at the
   delivery boundary before resuming writes. Record snapshot/command acknowledgments externally;
   successful restore alone authorizes nothing.

The target engine must have been constructed with the declared frame period of the engine that took
the snapshot, or without one if that engine had none.
The target model must have the same program identity, so the same executable manifest: block classes
and parameters, port bindings, connector types, schedule, state-slot layout, enum descriptors,
external inputs, and boundary outputs, computation units/quantities and effective complete-frame
acceptance bounds. The diagnostic model id may differ; executable compatibility may not. A refusal
is atomic and leaves engine state unchanged. Durable restore also refuses after the target crosses a
mutation boundary, even if that mutation was otherwise harmless as defined by the state contract.

Snapshots for models that use the unchanged 15-class libm-dependent set are target-bound. They restore
only on the same architecture and operating system; `restore_state` returns
`EngineStateError::TargetDomainMismatch` before commit on another target. Other models carry
`StatePortability::Portable`, meaning no target restriction in that policy, not universal exactness.
The finite 21-signal Linux receipt does not widen it to arbitrary inputs, full closure or macOS.
Treat a target-domain refusal as a placement failure, not corrupt state; bind placement metadata
to the authenticated envelope rather than rewriting the OCE bytes.

Snapshots restore absolute model time and the previous accepted time, which guards against a
decreasing time and is what every block's next step is measured from. They also carry the
[skipped total](state-compatibility.md#capture-parse-and-restore), `+0.0` today. They do not carry the
real-time UNIX epoch, backend point history, point status or timestamps, backend transaction state,
or host safety policy. The current connector image, including staged input values, is part of the
snapshot. Restore the other state outside the engine. Use `EngineCheckpoint` instead when branching
or rewinding within one process; it is opaque and has no persistence format.

For `CDL.Logical.Pre`, a snapshot preserves both the currently visible output connector and the
Boolean memory that will be emitted on the next frame. Restore does not evaluate the block.
A call at the restored timestamp advances it again.

### Host fallback checklist

When the engine build changes, work through this checklist:

- [ ] Preserve exact original bytes and refusal cause; do not migrate or rewrite them.
- [ ] Fence external actuator ownership/commands and select NO_EVAL while deciding.
- [ ] Authenticate exact bytes, full build qualifier, freshness, generation and replay order before
  decoding. Same Cargo version, descriptor equality and integrity checks are insufficient.
- [ ] Choose explicitly approved cold requalification or separately qualified external rollback;
  never auto-fallback or cross-build restore.
- [ ] For cold start, qualify CXF, parameters, complete IO domains, cadence and seeded behavior;
  reconcile anything your host persisted around the load and external state separately.
- [ ] For rollback, bind the prior binary to its own authenticated state and configuration; reject
  any mismatch before dispatch. No current decoder participates.
- [ ] Verify field fencing, quality policy, model-time mapping and exclusive command authority before
  delivery. Successful load, restore, replay or local tests alone authorize no field effect.

Current/current is the only supported pairing; equal package strings are not build authority.
The engine does not convert state or replay records from the previous version. Cold requalification
starts fresh; external rollback uses the prior qualified binary with its own authenticated state.

## Reports and errors

### Read each report

A call that succeeds can still have something to say, and it says it only in its report. The engine
prints and logs nothing, so nobody sees a warning in a report that the host drops:

| Call | Report | What to read |
| --- | --- | --- |
| `load_cxf` | `LoadReport` | `warnings` |
| `load_cxf_with_receipt` | `LoadReceipt` | `report().warnings`, and `diagnostics()` with the stage of each |
| `set_params` | `SetParamsReport` | `findings`: warnings, or [one error](#several-changes-in-one-call) when there are too many to list |
| `resume` | `ResumeReport` | `warnings` |
| `export_cxf` | `ExportReport` | `warnings` |
| `export_cxf_with_receipt` | `ExportReceipt` | `report().warnings`, and `diagnostics()` with the stage of each |
| `inspect_blob` | `BlobSummary` | `decode_refusal`: `Some` when this build does not accept the blob |
| `oce_validate::validate`, and the six other calls of that crate that can warn | `ValidateReport` | `warnings` |
| `oce_author::validate_text`, `validate_text_author_side` | `ValidateTextReport` | `findings`: errors and warnings. `has_errors()` says whether one is an error |

In these reports, a list named `warnings` holds only warnings, and a list named `findings` can hold an
error. **`Ok` with an error in `findings` is not a success**, so read the severity of each finding there.

The compiler warns about a report that is not used (issue #1379). Take it and read it:

```rust,ignore
let (report, loaded) = engine.load_cxf(&cxf_bytes)?;
for warning in &report.warnings {
    log(&format!("{}: {}", warning.code, warning.message)); // your log
}
```

A host that ignores a report on purpose says so with `_`, and the compiler is silent:

```rust,ignore
let (_, loaded) = engine.load_cxf(&cxf_bytes)?;
let _ = engine.resume()?; // `param_findings()` gives the same list later
```

**`let _` without `?` drops the error too.** The value is then the whole `Result`, so a call that
failed looks like one that did not, and the compiler is silent:

```rust,ignore
let _ = engine.load_cxf(&cxf_bytes);  // wrong: a refused load is not seen
let _ = engine.load_cxf(&cxf_bytes)?; // the report is ignored, the error is not
```

**The warnings of a frame are in the frame alone.** `CompletedFrame::diagnostics` and
`SlotFrame::diagnostics` give them, and no later call does. The compiler does not ask for these,
because a frame is the result of the call and not a report beside it. Read them after each frame,
beside its outputs:

```rust,ignore
let frame = engine.execute_frame(prepared)?;
for (id, value) in frame.outputs() {
    write_output(id, value); // your points
}
for warning in frame.diagnostics() {
    log(&format!("t = {} s, {}: {}", warning.t, warning.block, warning.message)); // your log
}
```

### Errors can grow

A later version can add a case to an error, or a field to a case (issue #1379). So the compiler asks
for two things in a `match`: a last arm, and `..` after the fields.

Every field has a name. The fields that got theirs in 0.15 (issue #1387) have the same name for the
same meaning in each crate: `path` is a path in the model, and `source` is the error that a case only
wraps. Older fields keep the name they had, until issue #1134: a path can also be `subject` or
`block`, and a wrapped error `fault` or `record`.

```rust,ignore
match engine.load_cxf(&cxf_bytes) {
    Ok((report, loaded)) => run(report, loaded),
    Err(OcError::CxfTooLarge { actual_bytes, limit_bytes, .. }) => too_large(actual_bytes, limit_bytes),
    Err(OcError::Validate { source, .. }) => refuse(&source.to_string()),
    Err(other) => refuse(&other.to_string()), // also each case that a later version adds
}
```

The last arm takes each new case and the compiler says nothing then, so let it show the error's text.
Every field can be read. `OcError::all_diagnostics()` gives the findings that an error carries, also
for a case that you do not name; it is empty for an error that is only a text.

**A test cannot write out a case with fields.** It takes a real error, from an engine that refuses:

```rust,ignore
engine.halt()?;
let error = engine.set_param("urn:site#no-such-parameter", Value::Real(1.0)).unwrap_err();
assert!(matches!(error, OcError::UnknownPoint { .. }));
```

The fields of an error that a test holds as `mut` can be changed, for a value that is hard to reach.
Two errors are made by the host's own code, so their cases can be written out:
`oce_store::StoreError`, which a storage adapter returns, and `oce_replay::SourceError`, which a frame
source returns.

### Log an error

Log the message, and after it the findings:

```rust,ignore
log(&error.to_string()); // holds the text of each cause
for finding in error.all_diagnostics() {
    log(&format!("{}: {}", finding.code, finding.message));
}
```

**Do not add the causes from `source()`.** The message already holds the text of each one, in every
error of these crates, so the log would say the same thing two or three times. What the message of an
`OcError` can leave out is in the error itself: the findings (`Validate` gives only their number)
and, for `ParamsRefused`, the causes after the first, which `refusals()` lists; `omitted()` counts
those that no longer fitted. `oce_verify::VerifyError` keeps only the codes of the findings that
refused a load.

`load_cxf_with_receipt` returns an `OperationFailure`. There, log `error.diagnostics().records()`, each
with its `key().code()` and `message()`. Do not use `error.error().all_diagnostics()` for this: it
leaves out the findings about a loop of blocks, such as `algebraic-loop`.

### From 0.14 to 0.15

Version 0.15.0 changes how a host writes errors and reports (issues #1379, #1387, #1392 and
#1427). Codes and causes (`source()`) are the same. Messages are the same, except for four:

- `OcError::ParamRange` says what a load would refuse, with the text of the first finding: `a load would
  refuse this value of '...': ...`. In 0.14 it named the declared range for every cause.
- `oce_verify::VerifyError`, where the engine refuses the parameter edits of a scenario or of a mutant,
  speaks of all the edits and gives up to eight errors. In 0.14 it named one edit.
- The warning about a `VariablePulse` with a [short period](#a-short-period-of-variablepulse) (issue #1343)
  ends with the period that is used: ``...; the block would run on `period` = 0.0808 instead``. In 0.14 it
  gave only the period that was entered. An authored file is refused with the same text.
- The finding about an `h` of `CDL.Integers.Stage` outside its limits (issue #1346) gives them divided by
  `n`: ``must satisfy 0.001/n <= h <= 0.5/n, which is 0.0002 <= h <= 0.1; got 0.2``. In 0.14 it gave
  `h*n`.

One wrong value has one finding where some had two or three in 0.14 (issue #1346):

- A parameter of the wrong kind.
- An Integer above 2^53 in magnitude on a Real parameter, in a model built in code. The finding is that it
  is not exact, and a limit that it is outside too shows once it is corrected.
- An `n` of `CDL.Integers.Stage` of 0 or below. The limits of `h` divide by it, so `h` has no finding then,
  and `set_params` does not name `h`.

It also refuses more: `LimitSlewRate` with a rate of zero, of the wrong sign or too small
([limits](#parameter-values-that-are-checked-from-0150), issue #1338), and `PID` or `PIDWithReset`
with one output limit on the wrong side of the default of the other
([below](#what-a-parameter-change-is-checked-against), issue #1369), and `VariablePulse` with a `period`
of zero or below, or below about `1e-35` s, where `minTruFalHol` is left out
([below](#a-short-period-of-variablepulse), issue #1343), or with a `minTruFalHol` so large that the period
it leaves is infinite ([limits](#parameter-values-that-are-checked-from-0150), issue #1428), and `Greater`, `GreaterThreshold`, `Less` and
`LessThreshold` with a hysteresis `h` below 0 ([limits](#parameter-values-that-are-checked-from-0150),
issue #1344), and `MovingAverage`, `Ramp` and `SampleTrigger` with a value below the minimum that their
source declares, and an `h` of `Stage` one rounding step outside its limits
([limits](#parameter-values-that-are-checked-from-0150), issue #1346), and `PID` and `PIDWithReset` in PD
or PID mode with a derivative time `Td/Nd` below `1e-13` s
([limits](#parameter-values-that-are-checked-from-0150), issue #1401). A document that loaded in 0.14 can
fail here with `parameter-out-of-range` or `non-finite-parameter`. One value that 0.14 refused loads now:
an `h` of `Stage` equal to its lower limit, for some `n` from 16767 on.

One accepted value runs in another way: with a positive `h` below `1e-10`, `Greater`, `GreaterThreshold`,
`Less` and `LessThreshold` compare without memory
([limits](#parameter-values-that-are-checked-from-0150), issue #1429).

The text of `{:?}` differs for these four, and for each error that has another field now or another name
for one: the cases of the second table, `ImportError` and `ImportReport`. The `Diagnostic` of the
`VariablePulse` warning shows `replaced` there, with both periods, that of the `Stage` finding has the new
message, and every other `Diagnostic` reads as in 0.14. A `DiagnosticRecord` always shows `replaced`, which is `None` for every other finding.

| In 0.14 | In 0.15 |
| --- | --- |
| a `match` with every case and no last arm, over `FrameRefusal`, `RefusalCause`, `EngineRefusal`, `EvidenceError`, `IdentifierError`, `ProvenanceIdError`, `ParameterKindFault`, `oce_registry::Refusal`, `oce_api::engineering::Fault` or `oce_api::semantic::Fault` | the same, and a last arm: `other => ...`. The other errors needed one before |
| a `match` with every case and no last arm, over `CatalogRule` | the same, and an arm for `CatalogRule::RealQuotientGreaterOrEqual { .. }`. Only `parameter_limits()` has this rule, not `catalog()` (issue #1401) |
| an implementation of `oce_blocks::ParamRuleProjection` | the same, and the method `real_quotient_greater_or_equal` (issue #1401) |
| `OcError::ParamRange { path }` | `OcError::ParamRange { path, .. }`, and `..` in each case with fields. Its field `findings` is new |
| `OcError::UnknownPoint(path)` | `OcError::UnknownPoint { path, .. }`, and a name in each case of the next table |
| `oce_api::engineering::IoError { kind, field }` | `IoError { kind, field, .. }`, and `..` in `RecordError`, `IoFault`, `RecordFault`, `NumericRefusal` and `oce_bind::Error` |
| `IoError { kind, field }`, built by the host's code | `IoError::new(kind, field)`, and `oce_api::semantic::RecordError::new` in the same way |
| `engine.resume()?;` | `let _ = engine.resume()?;`, or better, [read the report](#read-each-report) |
| `for warning in oce_validate::validate(&model)?`, and the same for `validate_block_parameters`, `unify_attributes` and `unify_and_validate` | `for warning in oce_validate::validate(&model)?.warnings` (issue #1392) |
| `for finding in oce_author::validate_text(text)?`, and the same for `validate_text_author_side` | `for finding in oce_author::validate_text(text)?.findings`. The list can hold errors: ask `has_errors()` of the report (issue #1427) |
| `OcError::UnknownPoint("a".into())` in a test | a real error, from an engine that refuses |
| `StoreError::Backend(text)` in a storage adapter | `StoreError::Backend { detail: text }` |
| `source` in `oce_author::ImportError` and `ImportReport` | `form`: it is the form of the document, not a cause |

These cases had a field without a name. `Cxf` with `(error)` was `OcError::Cxf(error)`, and with
`{ source, .. }` it is `OcError::Cxf { source, .. }`. `OcError::ParamsRefused { source, .. }` is new in
0.15.

| Error | Cases | In 0.14 | In 0.15 |
| --- | --- | --- | --- |
| `oce_api::OcError` | `Cxf`, `Validate`, `Build`, `LoadContext`, `State`, `Blob`, `ContentId`, `CheckedFrame` | `(error)` | `{ source, .. }` |
| `oce_api::OcError` | `UnknownPoint`, `InputType`, `InputNonFinite`, `InputDomain`, `FrameDuplicateInput`, `FrameMissingInput` | `(path)` | `{ path, .. }` |
| `oce_api::ReplayError` | `DescriptorMismatch` | `(error)` | `{ source, .. }` |
| `oce_cxf::CxfError` | `Json` | `(error)` | `{ source, .. }` |
| `oce_cxf::CxfError` | `Validation` | `(diagnostics)` | `{ diagnostics, .. }` |
| `oce_store::StoreError` | `NotFound`, `ModelNotLoaded` | `(key)` | `{ key, .. }` |
| `oce_store::StoreError` | `Durability`, `Validation`, `Backend`, `Unsupported`, `RetrievalUnsupported` | `(text)` | `{ detail, .. }` |
| `oce_replay::ReplayError` | `Limit`, `Source`, `Engine` | `(error)` | `{ source, .. }` |
| `oce_replay::SourceError` | `Limit` | `(error)` | `{ source, .. }` |
| `oce_expr::ExprError` | `Parse`, `DomainError`, `ShapeMismatch` | `(text)` | `{ detail, .. }` |
| `oce_expr::ExprError` | `UnsupportedFunction`, `UnknownIdent` | `(name)` | `{ name, .. }` |
| `oce_semantics::SemanticsError` | `Annotation` | `(text)` | `{ detail, .. }` |
| `oce_graph::blob::CheckedBlobError` | `Decode`, `Checked` | `(error)` | `{ source, .. }` |
| `oce_graph::blob::CheckedStateWordsError` | `Structural`, `Numeric` | `(error)` | `{ source, .. }` |
| `oce_graph::frame::CheckedFrameError` | `Admission`, `Numeric` | `(error)` | `{ source, .. }` |
| `oce_graph::frame::CheckedLoadError` | `Numeric` | `(error)` | `{ source, .. }` |
| `oce_author::BuildError` | `Record`, `Io` | `(error)` | `{ source, .. }` |
| `oce_author::EvidenceError` | `Record`, `Io` | `(error)` | `{ source, .. }` |
| `oce_author::EvidenceError` | `Invalid` | `(text)` | `{ detail, .. }` |
| `oce_author::PrintError` | `Record`, `Io` | `(error)` | `{ source, .. }` |
| `oce_author::EmitError` | `Invalid` | `(findings)` | `{ findings, .. }` |
| `oce_author::IdentifierError` | `TooLong` | `(length)` | `{ bytes, .. }` |
| `oce_author::IdentifierError` | `BadCharacter` | `(offset)` | `{ offset, .. }` |
| `oce_author::ProvenanceIdError` | `TooLong` | `(length)` | `{ bytes, .. }` |
| `oce_author::ProvenanceIdError` | `BadCharacter` | `(offset)` | `{ offset, .. }` |
| `oce_author::ImportErrorKind` | `NotStrictJson`, `LimitExceeded`, `Record`, `Io` | `(error)` | `{ source, .. }` |

## Lifecycle names are not equipment controls

`Engine::halt()` does not stop complete-frame execution or host-owned output writes. It changes
only the parameter-edit permission mode: `set_param` and `set_params` are accepted while halted.
The host must stop calling execution methods if it intends execution to stop.

A `halt` / `set_params` / `resume` cycle is also a run restart, not live tuning. When parameters are
dirty, `resume` rebuilds blocks, allocates all state again, refreshes outputs, and clears the prior
model time. Every stateful block—including integrators, latches, timers, and filters—is re-seeded,
and monotonic-time history is lost. Plan parameter edits as a new run.

`resume` keeps the schedule the load built, so it checks that schedule against the blocks it has
just rebuilt (issue #791): every block must still run after the producer of each input it reads
when it fires. `set_param` (`ParamStructural`) and `set_params` (the cause `Structural`) already
refuse every edit known to change that; the check is a second guard, and if it ever fails, `resume`
returns `ParamStructural` and the engine stays halted with the model, blocks, run state and pending
edits it had before the call. The parameter it names is the block's first edited parameter in table order: it identifies the
block, not which of its edits is the cause, so withdraw every pending edit to that block (set each
back) before resuming, or reload the document. The check covers block order only, not the event
plan (which inputs take settled values, which pulses reach an event input), which `resume` does not
re-check (issue #824). It costs a pass over the blocks, connectors and connections, no more than
the load's own scheduling.

### What a parameter change is checked against

`set_param` makes the check of a load (issue #1354). It judges the block with the new value and with
every change still pending on it. A value that a load would refuse is refused with
`OcError::ParamRange`: its `findings`, which `OcError::diagnostics()` returns too, are the errors
that the load would report, with the same code, subject and text. The parameter, the model and the
state stay as they were. (`ParamStructural` is another matter: that change needs a reload.)

A rule can compare the new value with a parameter that the document leaves out, and then it reads that
one's default, as the block does. A `PID` that gives only `yMin` refuses `yMin = 5`, because `yMax` has
its default of 1. Such a default has no path to change it by. To move `yMin` above it, write `yMax` in
the document too and load it again.

A load can also give a warning, and so can a change. `set_param` does not return it, because the
next change may settle it. Read it in one of these places:

- `Engine::param_findings()` gives the warnings about the values that hold now, for the whole model,
  or one error when they are [too many to list](#several-changes-in-one-call). It counts the changes that are still pending, and may be called in any state of the engine.
- `Engine::set_params` returns the same list in its report ([below](#several-changes-in-one-call)).
- `Engine::resume` returns a `ResumeReport` whose `warnings` are the same list for the values the
  engine now runs on. It never holds an error, because `resume` refuses those values. The engine runs whether or not you read it, but the compiler warns when you
  do not use it.

Ask after a change, not at each frame: each call checks every parameter of the model.

### Several changes in one call

Make them with `Engine::set_params` (issue #1370). It takes a list of paths and values and makes all
of the changes or none. It judges only the values that hold at the end, together with the changes
already pending, so no order counts and nothing in between is judged. This is the way to give a
`TimeTable` a new table, to move both thresholds of a hysteresis, or to change `n` and `h` of a
`CDL.Integers.Stage`, where `0.001/n <= h <= 0.5/n` must hold:

```rust
let report = engine.set_params(&[
    ("urn:site#ahu1.stage.n", Value::Integer(1000)),
    ("urn:site#ahu1.stage.h", Value::Real(0.0005)),
])?;
for finding in &report.findings {
    eprintln!("{} {}: {}", finding.severity, finding.code, finding.message);
}
let _ = engine.resume()?; // the same warnings again
```

- An accepted list and `resume` give the engine that a load of the model with the final values
  gives.
- The `SetParamsReport` has the warnings about the values that now hold, for the whole model. The
  compiler warns when the report is not used, and `let _ =` [ignores it on
  purpose](#read-each-report); `param_findings()` still gives the same list later.
- **The report can hold one error.** When the findings of the whole model take more than 8 MiB of text,
  which needs thousands of blocks with a warning each, `findings` is one `resource-limit-exceeded`
  error that says how many are left out, and no warning. The call is still `Ok` and the new values are
  pending, but `resume` refuses them with `OcError::Validate`, as a load would. Take changes back until
  the findings fit (issue #1426).
- A list that is refused changes nothing, also not the changes that were pending before it. The
  error is `OcError::ParamsRefused`. Its `refusals()` give every cause that can be told, each with
  its parameters: a path that names no parameter, a value of another type, a change that needs a
  reload, a parameter that the list names twice, and values that a load would refuse, with the
  findings of the load. Past 8 MiB of text the rest is counted (`omitted()`).
- The values of one block are judged together. Where a cause names several parameters, they are a
  place to start and not always the ones to correct; the findings say what is wrong.
- A change that no cause names is not always in order. These show only once the named causes are
  corrected:
  - the values of a block of which the list names a parameter twice, with another type, or one that
    needs a reload whatever its value, such as `nin`. No value of such a block is judged;
  - what the value given for an unknown path would have done;
  - what a load does not report at once. For example, it applies no class rule to a block while one
    of its values is not finite, and it names only the first falling time of a table.
- For a block whose values are judged, a needed reload is always told, also beside values that a
  load would refuse. It is needed whatever those are corrected to.
- A list of one change behaves as `set_param`, with the same errors. An empty list changes nothing.

A single `set_param` is judged against the values that hold at that moment. With several calls, a
change can therefore be refused on the way to values that a load accepts, and for some values of a
`Stage` or a `TimeTable` no order of single changes leads there.

Nothing runs with a pending change: the engine refuses every frame (`PendingParameterEdits`) until
`resume`.

## Real parameters are always finite

The engine refuses every non-finite Real parameter value (`NaN`, `+inf`, `-inf`) at every level of a
CXF document — root and nested composite declarations as well as leaf block parameters, and each
element of a Real array parameter — for every block class (issue #362). Load-time grounding is also
strict about expression intermediates: no expression node may produce a non-finite Real, so a
function cannot absorb one into a finite result. `integer(1/0)`, `sign(0/0)`, `min(1/0, 3.0)`,
`max(p, 2.0)` or `p > 0` with a non-finite `p`, and `Modelica.Constants.inf * 2` are all refused.
Connector attribute bounds are not parameters and keep their existing handling.

At load, `load_cxf` fails with `OcError::Cxf` carrying one `non-finite-parameter` error per offending
declaration, whose subject is the declaring instance and whose message names the parameter. That
applies whether the value came from a typed literal such as `"NaN"` or `"INF"` or from an
expression. Dependents that read the refused declaration add the existing `grounding-failed`
unknown-identifier cascade. Behind the resolver, the `oce-validate` load gate is a backstop: it
re-checks every block parameter on the flattened graph and would refuse a non-finite value under the
same code (`OcError::Validate`, subject = the block instance). No public load path reaches it with
one today, because grounding refuses first. When it does fire, *all* of that block's class-level
parameter rules are suppressed, not just range rules: its
`missing-required-parameter`, `parameter-kind-mismatch` and array/matrix/time-table shape
diagnostics surface only once the value is fixed. The load fails either way.

A value that a block works out for a parameter left out is held to the same rule from 0.15.0 on (issue
#1338). `LimitSlewRate` with a `raisingSlewRate` of `1e308` and no `Td` would run on a `Td` of ten times
that, which is infinite, so the gate refuses it. The finding names both parameters.
`Modelica.Constants.inf` is the largest finite Real here, so it is refused in the same way as that rate.

A value that a block runs on in place of a given one is held to it as well (issue #1428). Only `VariablePulse`
has one: it runs on a `period` of at least `2.02 * minTruFalHol`. A `minTruFalHol` above
`8.899470964664929e307` makes that infinite and is refused, whatever `period` is.

At rest, `set_param` returns `OcError::ParamRange` with the same finding and leaves the parameter
unchanged. `set_params` refuses the whole list, with the same finding under the cause `Range` of
`OcError::ParamsRefused`. The class rules of the block wait here as well: errors that they would
find in its other values show once every value is finite. A crafted state snapshot cannot reintroduce a non-finite value: snapshots are compared bit-exactly against the
loaded, already-checked parameters and never restore parameter values.

No registered class takes a non-finite parameter, so there is no opt-out. The retained
`Modelica.Constants.inf` alias is `f64::MAX`, which is finite and accepted. Arithmetic on it is
ordinary finite arithmetic, not Modelica's IEEE infinity (issue #374): `inf/inf` is `1`, `inf-inf`
is `0`, `inf+1` is `f64::MAX`, and only an overflow such as `inf*2` produces a non-finite value that
the load refuses. Use the alias for comparison or pass-through, not as an arithmetic operand.

`integer(x)` refuses a Real whose floor lies outside the Integer range `[-2^63, 2^63)` (issue #374)
instead of saturating. For example, `integer(1e300)` fails with `grounding-failed` on the
binding's node, for parameters and connector bounds alike;
`integer(-9223372036854775808.0)` is still exactly `i64::MIN`. The runtime
`CDL.Conversions.RealToInteger` block deliberately keeps its saturating conversion (NaN → 0, ±inf →
`i64::MAX`/`i64::MIN`): a running control loop must emit an output every tick, whereas a load can
refuse. A host that cannot tolerate saturation at run time keeps the block's Real input in range.
Finite extremes, signed zero and subnormals are accepted unless a class rule bounds them.

This gate covers parameters only. [Frame admission](#refuse-non-finite-real-inputs) refuses
non-finite Real input signals by default. They can reach blocks only when the host selects `Admit`,
and declared input bounds still apply.

Executable ingest uses CXF. Hosts translate Modelica or semantic models to supported CXF
outside the engine. Likewise, hosts decode CSV/table input outside the
facade and provide complete `prepare_frame` observations. `AssertLevel` contains only `Warning`,
which is also its default; assertion reports neither escalate nor stop equipment. The collector
preserves the Assert class path as the diagnostic source. The frame also resolves the emitting
block's index to its authored instance IRI, when present, through `instance_path`.

Use `engine.io().iter()` for every non-String connector key, `io().declarations()` for
all root declarations (including unused and undriven ports), and `io().roles(key)` for
exact-key binding, diagnostic and receipt roles. `loaded.input_points()` returns only
required keys in complete-frame order. `engine.point_list()` selects executable root
declarations only when the root explicitly requests `generatePointlist: true`. Check
`io_summary().list_request` to distinguish omitted, explicitly off and enabled-but-empty.
The host owns equipment filtering, installation and sampling. An omitted physical kind
means unknown. A trend interval of zero requests on-change sampling; a positive number
is seconds, including fractions. An omitted enable means true only within a present trend.

Persist `LoadedModel.model.inventory` with its edition and connector rows. Join original
target IRIs to `PointDto.endpoints`; direct wires link the opposite declaration.
Preserve ordered evidence and explicit settings per subject, including independent
requests on aliases of one driver. Rebuild old rows from source on migration and refresh
them on every load, even at equal computation IDs. An imported graph whose export would
lose a captured endpoint fails with `io-identity-loss` and supplies no partial document.

## Parameter values that are checked from 0.15.0

Up to 0.14 the engine accepted the wrong values below without a message. They break limits that
the Modelica classes behind these blocks declare. From 0.15.0 it refuses them with `parameter-out-of-range`, at a load and at
a parameter change; a refused change leaves the engine as it was. With an engine before 0.15.0, check them
yourself before you load a model and before each parameter change, also where a site enters the value.
`oce catalog` lists these limits. `oce_api::parameter_limits()` does too, except for those of `Stage`, which
are a rule of the class in `oce_api::catalog()`.

Two of these cases also break an `assert` that stops the source: a `raisingSlewRate` of zero or below, and
a `fallingSlewRate` of zero or above. The source only declares the other limits, as a `min` or a `max`.
There the engine can be stricter than a Modelica tool: OpenModelica 1.27.1 only warns about a PID with a
`Td/Nd` below its minimum, and the model runs on.

The hysteresis `h` of `CDL.Reals.Greater`, `GreaterThreshold`, `Less` and `LessThreshold` must be at least
0 ([#1344](https://github.com/jscott3201/open-control-engine/issues/1344)). Up to 0.14 a negative `h` ran
as 0, so the output switched at every crossing, without a dead band. Where that is what you want, write
`h = 0`: the output is the same. `-0.0` is allowed and runs as 0. The sources declare this limit as
`final min=0`. They also have an `assert(h >= 0)`, but in an inner block that is there only from
`h = 1e-10` on, so a negative `h` does not reach it.

A positive `h` below `1e-10` is accepted, and from 0.15.0 on the block then compares without memory, as
with `h = 0` ([#1429](https://github.com/jscott3201/open-control-engine/issues/1429)). The sources have
their hysteresis only from `h = 1e-10` on. Up to 0.14 every positive `h` had a dead band, so the output
stayed on when the input returned to the limit. For a dead band, give an `h` of `1e-10` or more; in
practice that is the width of the band that you want.

The rates and the time constant of `CDL.Reals.LimitSlewRate` have limits
([#1338](https://github.com/jscott3201/open-control-engine/issues/1338)):
`raisingSlewRate` is at least `1e-37`, `fallingSlewRate` at most `-1e-37` and `Td` at least `1e-15` s.
A `Td` that is left out is ten times `raisingSlewRate` and must be inside its limit too. Up to 0.14 a
rising rate of zero or below ran as `1e-13`, so the output practically stood still when it should rise.

The engine also checks the hold time of `CDL.Logical.VariablePulse` where the model leaves
`minTruFalHol` out ([#1343](https://github.com/jscott3201/open-control-engine/issues/1343)). The value is
then `0.01 * period` and must be at least `1e-37` s, so a `period` of zero or below is refused at a load
and at a parameter change. Up to 0.14 such a block stayed off while `u` was 0 or below and was on almost
all the time at every `u` above 0, so a check at `u` = 0 looked healthy.

A `minTruFalHol` above `8.899470964664929e307` is refused too, but with `non-finite-parameter`, because the
block would run on an infinite period ([#1428](https://github.com/jscott3201/open-control-engine/issues/1428)).
Neither `oce catalog` nor `oce_api::parameter_limits()` lists this one, as they list no check that a value is
finite. Up to 0.14 such a file loaded, Checked execution refused its first frame, and in Reference execution
the output stayed off.

Three more classes have a smallest value
([#1346](https://github.com/jscott3201/open-control-engine/issues/1346)):

- `delta` of `CDL.Reals.MovingAverage` is at least `1e-5` s. Up to 0.14 a shorter one ran as `1e-5` s
  without a message, so `delta = 1e-5` gives the same output.
- `Td` of `CDL.Reals.Ramp` is at least `1e-15` s. A given one was held to that before 0.15.0 too. One that
  is left out is a thousandth of `raisingSlewRate` and is held to it now, so a rate below `1e-12` needs a
  `Td` of its own. Up to 0.14 such a block ran with a `Td` of `1e-15` s. A parameter change cannot add a
  `Td` that the file leaves out (`OcError::UnknownPoint`, or `ParamRefusalCause::UnknownPath` in a list), so
  a site with a rate below `1e-12` needs a new file.
- `period` of `CDL.Logical.Sources.SampleTrigger` is at least `1e-37` s, the `Constants.small` of the
  source. A longer period can still be too
  short for the times of your frames: the engine then refuses the frame, not the load, as it did before.

`CDL.Reals.PID` and `PIDWithReset` have a limit on their derivative time where `controllerType` is PD or
PID ([#1401](https://github.com/jscott3201/open-control-engine/issues/1401)): `Td/Nd`, as the
engine divides them, is at least `1e-13` s, the minimum that `Derivative.mo` declares for its input
`T`. The source goes on with that minimum in place of a smaller time; the engine refuses the values. It is
not a limit of one parameter:

- `Nd` has its default of 10 where it is left out, so a `Td` below `1e-12` is refused there, although a `Td`
  from `1e-13` on is inside its own limit.
- An `Nd` above about `Td * 1e13` is refused. For the default `Td` of 0.1 that is above `1e12`.
- The quotient is rounded. `Td = 1e-11` with `Nd = 100` gives 9.999999999999999e-14 and is refused.
- A change of `Td`, `Nd` or `controllerType` can break it, and each is refused then. Send changes that are
  right only together in one list (`set_params`).

Up to 0.14 the block divided by the smaller time. On a step of the control error its derivative part
moved by `k*Nd/r` times the step, where that of the source moves by the smaller `k*Td/(r*1e-13)` times:
with `k = 1`, `r = 1`, `Td = 5e-13` and the default `Nd`, 10 times and not 5. Raise `Td`, lower `Nd`, or
choose P or PI if no derivative is wanted: these two modes have no such limit. On a stopped engine a `PID`
takes the change from PD or PID to P or PI, but a `PIDWithReset` takes only the one from PID to PI, and any
other of these needs a reload
([why](execution-profile.md#events-on-a-boolean-input)).

The hysteresis `h` of `CDL.Integers.Stage` had its limits before. The engine now compares `h` with
`0.001/n` and `0.5/n`, as the source writes them, and not `h * n` with 0.001 and 0.5. The product rounds,
so the old check was wrong in two ways. For some `n` it accepted the closest Real outside a limit, which
is refused now. For some `n` from 16767 on it refused the lower limit `0.001/n` itself, which is accepted
now.

### A short period of `VariablePulse`

A short `period` beside a given `minTruFalHol` is not refused, because the Modelica source defines it: at
every `period` below `2 * minTruFalHol`, also at zero and below, `VariablePulse` pulses with a period of
`2.02 * minTruFalHol`. With a small `minTruFalHol` that is far faster than intended. For 0.04 s the period
is about 0.08 s, which wears out a valve or a relay.

The engine warns with a finding, code `parameter-out-of-range`, that names the block. From 0.15.0 it also
holds both periods as numbers, the one that was entered and the one that the block uses:

```rust
for finding in &report.warnings {
    if let Some(period) = finding.replaced() {
        eprintln!("{}: {} was entered, {} is used", finding.code, period.given(), period.used());
    }
}
```

- **At a load** it is in `LoadReport::warnings`. Read them after each load. `load_cxf_with_receipt` has the
  same two numbers in `DiagnosticRecord::replaced()`.
- **At a parameter change** the engine accepts the value. The same finding is then in the report of
  `set_params`, in `Engine::param_findings()` and in the report that `resume` returns
  ([see above](#what-a-parameter-change-is-checked-against)). A change of either parameter is judged with
  the value of the other one that then holds. No frame reports it.
- **What to do with it.** Compare the used period with what the equipment behind the output can take, and
  hold the change back or keep the output off if it is too short. To settle the finding, raise `period` or
  lower `minTruFalHol`.
- **The used period is always finite.** Where 2.02 times `minTruFalHol` is above the largest Real, a load
  and a parameter change refuse the hold time with `non-finite-parameter`
  ([see above](#parameter-values-that-are-checked-from-0150)).
- **From `2 * minTruFalHol` to `2.02 * minTruFalHol`** the block uses `2.02 * minTruFalHol` as well, and
  there is no finding, as in the source. The difference is at most one hundredth of the period.
- **An authored file** (`.oce` or its JSON form) with such values is refused with
  `parameter-out-of-range`. So a CXF document that loads can be refused as an authored file.

In 0.15 `period` of `VariablePulse` is the only parameter for which a finding gives a replaced value:
`replaced()` has both numbers, `subject` names the block, and `replaced()` is `None` for every other
finding. Do not read the parameter from the message, whose text can change. A field that names it follows
([#1410](https://github.com/jscott3201/open-control-engine/issues/1410)).

## CXF point identities are the authored `@id`s

Every point path — on the host-visible `IoInventory` and in the plain-data `PointDto` projection a
load returns in `LoadedModel::model` — is an authored `@id` from the source CXF document, expanded against
the document's `@context` to canonical absolute form at ingest: for a connector driven by a
composite boundary input it is the declared boundary input's `@id` (one host point fans out to
every internal consumer, which is why the G36 corpus's 3020 connectors surface as 2895 points),
and for every other connector it is the connector's own node's `@id`. CXF ingest rejects a
connector node without an `@id`, so a document-loaded point can never receive a positional
identity. Use absolute IRIs or prefix-qualified names for identities: a whole-term alias never
substitutes for a node, graph reference, unit, display unit or quantity `@id` (#863). Aliases
remain valid for property keys and vocabulary types (`@type` and `isOfDataType`). An instance
may have at most one type; a singleton list is equivalent to a scalar. This does not require a
type where optional, or restrict vocabulary declarations read as data. Because keys are canonical,
a document re-serialized between compact and expanded spellings keeps its point paths; a relative `@id` is refused
at load with a typed `relative-iri` diagnostic rather than admitted under a spelling-dependent
key, and so is a relative `@type` or `isOfDataType` token (issue #636, below). The supported `@context` form is an inline prefix map — a single map, or a list of maps
merged in order (one map binds a term once: a term bound twice in one map is refused, and so is a
term a later map of a list binds to a different IRI, [below](#a-member-written-twice)); a remote
context reference, any `@` directive or keyword redefinition (including `@version`, `@protected`
and `@id`), prefix bindings that are not absolute IRIs, and
term definitions that use another active prefix are refused at load as non-subset constructs rather
than silently ignored. The last case is a nested compact IRI; it includes an absolute-looking value
such as `urn:oce:names#` when the same context also declares `urn` as a term. Recursive context-term
expansion is outside the supported subset. A term whose name is itself spelled as an IRI or a
compact IRI (a `:` anywhere but first or last, or a `/` anywhere) must bind its own expansion (issue
#591). A term starting or ending with a colon is refused as `malformed-document` (#863).
An empty term is refused as `malformed-document`, subject the empty term, the error JSON-LD
1.1 calls an invalid term definition, and the term `_` as a non-subset construct, subject `_`, since
JSON-LD 1.1 reads a `_:` token as a blank node identifier and never through a term (issue #612):
through them a token with an empty prefix (`:R.con`) or a blank node token (`_:…Constant`) would
load. A term matches a vocabulary token before any other reading, so `"S231:ExtensionBlock":
"http://example.org#Foo"` would let the document redirect a standard spelling; it is refused as
`malformed-document`, the error JSON-LD 1.1 calls an invalid IRI mapping. Such a term must still
bind its own expansion once every map of a list is merged, because a later map may bind the prefix
it was read through for the first time; that shape, which JSON-LD accepts, is refused as a
non-subset construct (a later map that binds the prefix to a different IRI is refused for the prefix
too). A direct `@context` on an `@graph` node, one of its identity/type reference objects, or a
modeled value/term object is also refused: context bindings are document-level only, and the engine
never applies a scoped context to one semantic value. The canonical-key guarantee therefore holds
for every document that loads at all.

A reference object (each value of a structural edge, `hasInput`, `hasOutput`, `hasParameter`,
`hasConstant`, `containsBlock`, `hasInstance` or `isConnectedTo`, and of `isOfDataType`) is read as
its `@id` alone (issue #588). One that carries any other key, such as `@type`, `@index` or a
property like `S231:value`, is refused as a non-subset construct, subject the node that holds it.
In JSON-LD such an object is an embedded node object that states more about the node it names;
flattened CXF states that on the node's own `@graph` entry, and the engine would otherwise drop it
without a word.

Property keys are expanded against the same `@context` (issue #383). A modeled property — `min`,
`max`, `nominal`, `unit`, `quantity`, `displayUnit`, `value`, the structural edges, and the rest
of the `S231:` terms the importer reads — is the same property whether it is keyed compactly
(`S231:min`), by its full IRI in the S231 namespace, by another prefix bound to that namespace, or
by a declared term. Its value is read the same way under every spelling, from the document's bytes
as written, so whatever the compact key refuses is refused under the others (issue #890). A member
written twice anywhere in the value is refused under every spelling, by the parse, before any key
is read ([below](#a-member-written-twice)). Under any spelling but the compact one the value is
held as written, and the refusal names the key: `malformed-document`, subject the node, "an object
in the value of the node's key `<key>` writes the key `<member>` 2 times; …". Under the compact key
the field's own reader gives it: the same diagnostic naming `S231:<term>` (a `unit`, `quantity` or
`displayUnit`, or a key beside a reference's `@id` or a typed literal's `@value`), or the parse
error the compact key always gave (a typed literal that repeats `@value` or `@type`, a reference
that repeats `@id`). Two spellings of one repeat can so be refused in different words; both
refuse. Until issue #890 the other spellings kept the last of the two and loaded it, and until
issues #898 and #899 they were refused with the compact key's message after the parse. Write each
member once.

A unit and a display unit have further spellings, the ones modelica-json and `CXF-Core.jsonld`
write (issue #631, [unit spellings](design/unit-spellings.md)). Each
is matched after the same expansion, on every node that carries one:

- **`unit`** is also `S231:hasUnit`, and `hasUnit` in either QUDT schema namespace:
  `http://qudt.org/schema/qudt#`, as the modelica-json translations bind `qudt`, and
  `http://qudt.org/schema/qudt/`, as QUDT and CXF-Core do. The compact key `qudt:hasUnit` is that
  property only through a `qudt` prefix bound to one of the two.
  **A `hasUnit` key that reading does not reach is refused, never left unread** (issue #675).
  It is matched on the expanded IRI, on every `@graph` node, whether the
  document writes a compact key, a full IRI or a `@context` term:
  - `qudt:hasUnit` in a document that binds no `qudt` prefix is `malformed-document`;
  - `hasUnit` in a near miss of either schema namespace is `vocabulary-namespace-mismatch`: the
    `https:` spelling, the scheme or the host in another letter case, a default or empty port,
    and a missing, repeated or wrong separator (`https://qudt.org/schema/qudt#hasUnit`,
    `http://QUDT.org/…`, `http://qudt.org:80/…`, `http://qudt.org/schema/qudthasUnit`,
    `http://qudt.org/schema/qudt/#hasUnit`), and the path in another letter case together with
    any of those (`https://qudt.org/schema/QUDT#hasUnit`; issue #830);
  - `hasUnit` in the QUDT unit vocabulary (`http://qudt.org/vocab/unit#` or `…/unit/`), or a near
    miss of it, its path in another letter case among the edits, is
    `vocabulary-namespace-mismatch` too: `qudt` bound to the `unit:` IRI, or the key written
    `unit:hasUnit`. So is `hasUnit` in another letter case there (`unit:HasUnit`,
    `http://qudt.org/vocab/unit/HasUnit`; issue #830), and in a near miss of a schema namespace
    (`https://qudt.org/schema/qudt#HasUnit`).

  The message names the key (512 bytes for a full IRI, 64 otherwise) and the namespace IRI (up to 512 bytes), with
  CXF invisible characters escaped, and the two namespaces the property is read in. Bind `qudt` to
  one of them, as every modelica-json translation does, or write `S231:unit`. Under a prefix
  bound to a namespace that is no QUDT one and no near miss of one, `hasUnit` is that
  vocabulary's property and passes through unread, as any other vocabulary's key does:
  `http://example.org/qudt#`, and also another host (`http://www.qudt.org/schema/qudt#`), a
  longer path (`http://qudt.org/schema/qudt-extra#`) and a versioned IRI
  (`http://qudt.org/2.1/schema/qudt#`), none of which RFC 3986 reads as the same namespace. A key
  that differs from the read one in its letter case alone (`qudt:HasUnit`, `QUDT:hasUnit` with no
  such binding, the path `http://qudt.org/schema/QUDT#hasUnit`) is refused with the other keys
  one edit from a modeled property (issue #691, below); one that differs in its local name
  (`qudt:hasUnits`) passes through.
- **`displayUnit`** is also `S231:hasDisplayUnit`.
- **`quantity`** also accepts `hasQuantityKind` in either QUDT schema namespace on
  connectors, including signature-resolved members. Supply one `@id` node, never both
  spellings. Unmarked IRIs stay distinct, even beside `Pa`. Only a true QUDT
  `isDeltaQuantity` on the same node as exactly `http://qudt.org/vocab/quantitykind/Pressure`
  means `PressureDifference`. A marker is a JSON boolean or an XML Schema boolean
  object (`@type` and `@value`, boolean or `"true"`, `"1"`, `"false"`, `"0"`).
  Explicit false and other marked kinds are unsupported. A marker without a QUDT
  kind on that connector is malformed, even beside a native or literal quantity.
  Alternatively supply
  `S231:hasQuantityKind` as text or `@value` text with optional XML Schema string
  `@type`. For these two new predicates only, unbound lowercase `xsd:` works too;
  a binding must expand exactly. Recheck IDs, point labels and snapshot compatibility
  after loading older inputs. Kinds and markers on parameters and unrelated classes
  stay opaque. See [round trips](cxf-round-trip.md).

A unit read under any of these keys reaches the §7.10 unit gate, the connector inventory, the content id
and the export exactly as one read under `S231:unit` does.

A unit's shape decides how it is read, not its key. A string or a typed literal is the unit
string, verbatim. **An IRI node** for a unit or a display unit, under any key that names it and
the engine's own `S231:unit` included, is expanded against the document `@context` and read
through a closed table:

- a QUDT unit IRI, in `http://qudt.org/vocab/unit#` (modelica-json) or
  `http://qudt.org/vocab/unit/` (QUDT), reads as the Modelica unit string of one of 25 entries:
  `K` as `K`, `PA` as `Pa`, `DEG_C` as `degC`, `UNITLESS` as `1`, `M3-PER-SEC` as `m3/s`. The
  table is modelica-json's own, inverted, and is in the engine: nothing is dereferenced, and
  nothing registers an entry at run time (`oce_api::QUDT_UNITS`, `oce_api::unit_of_iri`);
- an IRI in the S231 namespace reads as the text after the namespace, the form modelica-json
  writes for a unit its table lacks (`http://data.ashrae.org/S231#s/K` is `s/K`). The text is not
  empty and holds no whitespace and no CXF invisible character;
- **A blank `@id`, one containing a CXF invisible character, or one with leading or trailing
  whitespace** (for example, `{"@id": "unit:K "}`) is refused as `malformed-document`.
  These term checks take precedence over the unmapped-unit refusal.
- A relative reference (`{"@id": "degC"}`) or internal space (`{"@id": "unit:K Pa"}`) is
  `relative-iri`. Write `"degC"` as a string or use a mapped IRI.
- **An absolute `@id` that passes the term checks but has no mapping** is refused as `non-subset-construct`,
  subject the node, with the IRI quoted in at most 512 bytes before escaping. Examples include
  a `unit:` prefix bound to another vocabulary or not bound at all, a name the table lacks,
  and the two entries left out of it. Those two
  are `unit:M3-PER-MIN`, which modelica-json writes for `cfm` and which is cubic metres a minute,
  and `unit:IN_H2O_60DEG_F`, which it writes for `inH2O` and which is the inch of water at 60 °F.
  Write such a unit as a string.

So `{"@id": "unit:K"}` and `"K"` are one unit to the gate and to the host, under any key.
Native `S231:quantity` uses no table: its IRI node is its prefix-expanded `@id`. A
parameter's unit goes through the same reading where the parameter is read, though it is used
for nothing.
Export writes every unit back as a bare string under `S231:unit` or `S231:displayUnit`
([the unit spellings read](cxf-round-trip.md#the-unit-spellings-read-and-the-one-written)), so a
round trip normalises the spelling.

A parameter's `min`, `max`, `unit`, `quantity` and `displayUnit` are never used for control, but
their shape is checked where the parameter is read (GitHub #594, issue #559): a bound is one
number, typed literal or expression string (modelica-json writes a bound over other parameters as
an expression, `"yMin"`), and a term has the shape every term has (below). No string among the
bounds may be empty or whitespace-only. JSON `null` reads as absent. A malformed attribute is
refused in one of two ways:

- **`malformed-document`, subject the parameter**, once per malformed attribute however often the
  parameter is read: a bound that is a list, a boolean or a blank string, or a typed literal with
  a blank `@value`; and every malformed term. Only a parameter that is read gets it; one pruned by
  a false conditional guard, or listed by no node, is not checked for these attributes except
  for explicit term identities and datatype tags, which must be valid even on unused nodes.
- **A parse failure of the whole document** (`CxfError::Json`; no code and no subject): a bound
  that is an object but no typed literal with a string `@value` and `@type` (`{}`, `{"@id": …}`,
  `{"@value": "30"}`, `{"@value": [1], …}`, `{"@list": …}`), or a list holding one. Such a bound
  matches no shape the document reader knows, so the document fails to parse wherever the
  parameter is, read, pruned or listed by no node, as a malformed `S231:value` does.

The value of a well-shaped attribute is still not read.

A term (`unit`, `quantity`, `displayUnit`) on any node that carries one, a connector, a boundary, a
nested composite's own boundary port or a parameter, is a string, a typed literal holding exactly `@value` and `@type`, or an IRI node
holding exactly `@id`, and it is not empty or whitespace-only: not the string, the `@value` or the
`@id` (GitHub #602). Anything else is refused as `malformed-document`,
subject the node: another JSON shape, an object carrying both `@id` and `@value` (with or without
`@type`), an object carrying any other key (`@language`, `@index`, `qudt:symbol`), and a blank term.
On a connector a blank term would otherwise be a declared unit to the §7.10 gate: unequal to any
other, so a cluster an absent unit lets load is refused as a mismatch, and alone, propagated to
the peers that declare none and reported in the connector inventory as a unit. An Integer or Boolean
connector permits no term, whatever its shape, and is refused for carrying one: CDL §7.4.1.2 gives
an Integer only `min` and `max` (before, a well-shaped term on an
Integer connector was dropped without a word). The check runs where the node is read, as a
parameter's does: a connector or parameter of a block pruned by a false conditional guard, or a
node no other node lists, is not checked for role-specific restrictions. An explicit `@id` in
any of the three terms must still be well formed, even there. A malformed identity object is
refused before load succeeds; a valid but unmapped unit IRI requires a mapping only when read.

Nor may a term carry a CXF invisible character (Unicode 17.0.0 `Cf`, `Cc`,
`Default_Ignorable_Code_Point`, `Zs` except U+0020, `Zl` or `Zp`, the same class
as keys and typing tokens) anywhere in the string, the `@value` or
the `@id` (GitHub #646, issue #629).
Such a term is refused as `malformed-document`, subject the node, once. The message
names the first such code point (`U+200B, a format character (Cf)`) and quotes the term excerpted,
with each such character written `\u{…}`, never as it is. No reader can see such a character:
before, `"K\u{200B}"` loaded and reached the §7.10 gate and the connector inventory as a unit that looks
like `K` and equals no other. The shape refusals above come first, then the blank one, so a term of
whitespace alone is blank even where that whitespace is a control character too (a tab, a line
feed, a carriage return, U+0085). The same characters around or inside a visible term are this
refusal (`"K\t"`). Leading or trailing ASCII spaces also yield `malformed-document`. Internal ASCII
spaces are significant in strings and typed literals, but prevent a `unit` or `displayUnit`
IRI from mapping. Integer and Boolean connectors and parameters
permit none of the three terms, including when the block catalog types the parameter.
A typed literal's `@type` is the
datatype, not the term, and is checked separately against the exact XML Schema string IRI.
The rule includes no-break spaces, variation selectors and Hangul fillers. Private-use
characters still load. The authoring importer refuses the same characters, decided by
the same table (`oce_api::is_cxf_invisible`), as `wrong-shape` naming the key.

A nested composite's own boundary ports (`sub.u`, `sub.y`) are read for their terms too (issue
#651). Lowering erases such a port (Rule 6 of the
[composite subset](cxf-composite-subset.md#rule-6--boundary-elision-rejects-generic-diagnostics)),
so the resolver checks the port before elision. OBC §7.12 makes these ports connectors
("connections are instantiated to connect inputs connectors and output connectors of the
composite block" with the blocks inside it), and OBC §7.10 holds each connection to one rule:
where `quantity`, `unit`, `min` or `max` "are set to a non-default value for both connector
variables, then they must be equal". Two things are now checked on every active boundary port of
an active nested composite the root reaches, at any depth:

- **Shape.** Its `unit`, `quantity`, `displayUnit`, `min`, `max` and `nominal` are read as a
  block port's are, with the same codes and messages and the port as subject: the three term
  shapes, the blank and the invisible character rules, the closed unit table for an IRI node, a
  bound or a `nominal` that grounds to a number of the port's type, no term and no `nominal` on
  an Integer port, and no attribute at all on a Boolean or enumeration port.
- **Agreement.** Validation joins active root inputs, fan-out targets, output aliases,
  direct wires and erased nested ports on each signal. One explicit unit, quantity or
  bound fills every gap in either direction. Compare resolved text, exact Integers and
  Real bits (including signed zero). Conflicts refuse once per field as
  `unit-quantity-mismatch` or `bound-mismatch`, citing sources. The subject is the root
  input, otherwise the driver, otherwise the least expanded endpoint IRI. Divergent
  `displayUnit` values warn once; display units do not spread.

`nominal` is held to its shape and compared with nothing: §7.10 does not name it, and the gate
excludes it from unification.

The type of a nested boundary port must be declared (issue #831;
OBC §7.10 lets "only connectors that carry the same data type" be connected). It is derived as a
connector's is: a port with no recognised `@type` or `isOfDataType` is refused as
`malformed-document`, one whose `isOfDataType` names no type as `unresolved-reference` naming that
IRI, and a String port as `malformed-document`. Such a port still has its three terms held to
their shape and compared, and its `min`, `max` and `nominal` must ground to a number. A port's
type must equal that of every active connector it is connected with (a block port, typed by its
class where a derived member declares none, a root boundary port or another nested port), or each
disagreeing relation is refused as `type-mismatch`, subject the nested port. Before, nothing read
a nested port's type: an untyped port, and a Real port between two Integer connectors, loaded.

**Admission.** Share explicit bounds before applying i32 defaults to missing Integer
ends. A wider explicit end can therefore widen admission. A direct output's bounds can
narrow it: `declared_output_attrs` now accepts exactly the inclusive −50 to +50 Pa range
on `uPass`. Check input definitions again before resuming control. A failed load retains
the previous engine. See the [complete-frame contract](complete-frame-contract.md).

The importer reads the S231 vocabulary in one namespace, `http://data.ashrae.org/S231#`: the one
the exporter binds, the OpenBuildingControl (OBC) specification lists (OBC §11.3) and
modelica-json emits (GitHub #527; the evidence is on the
[CDL coverage page](cdl-coverage.md#the-standard-this-page-measures-against)). A document either
binds `S231` to exactly that IRI or binds no `S231` at all, in which case its compact keys are
read in the same namespace. Every other spelling is refused with `vocabulary-namespace-mismatch`,
and the message names the IRI found and the IRI expected:

- `S231` bound to any other IRI. An IRI is compared as a string, so the `https:` spelling of the
  same host and path is another IRI and is refused too.
- Any prefix bound to `http://data.ashrae.org/S231P#`. The engine wrote that IRI through release
  0.4.0. No importer, alias or second spelling reads a document of that layout: export it again
  with a current engine or tool.
- A modeled term keyed by its full IRI in that namespace or in the `https:` spelling of either
  namespace, and a `@type` or `isOfDataType` value in the retired namespace.
- A `@type` or `isOfDataType` value in the `https:` spelling of either namespace, whatever the
  term (GitHub #620; the class `ExtensionBlock` since GitHub #582). The vocabulary is read only in
  the published namespace, so such a spelling would otherwise be read by its trailing term, or for
  `ExtensionBlock` as an ordinary class (see
  [what the engine does not execute](cdl-coverage.md#what-the-engine-does-not-execute)).
- A `@type` or `isOfDataType` value that only resembles the published namespace, whatever the
  term (issue #636), after expansion: one in a near miss of it, which
  is the scheme, the host or the path in another letter case, a default or empty port, `https:`,
  a missing, repeated or wrong separator, or an empty path segment (issue #830),
  alone or together (`HTTP://data.ashrae.org/S231#ExtensionBlock`,
  `http://data.ashrae.org/s231#RealOutput`, `http://data.ashrae.org:80/S231/Block`,
  `http://data.ashrae.org//S231#Block`); and one that, as read, begins with `S231:` in another
  letter case (`s231:ExtensionBlock`, a long s for the `S`): the prefix unbound, or bound and the
  token not expanded through it (whitespace after the `:`, or `//`). Such a token was read by
  its trailing term, and a composite's not at all, so a nested composite typed that way loaded
  and ran its children as a composite's, and a connector typed
  `http://data.ashrae.org/s231#RealOutput` loaded. The message names the namespace or the prefix
  as written and the term to write, using the reader's identifier limit, and offers no spelling for
  a term that holds whitespace. A prefix in another case that the document binds and that
  expands the token is read through its binding. With surrounding whitespace such a token is the
  whitespace near miss below, one `malformed-document` whose spelling is the trimmed token's
  (`" s231:ExtensionBlock"`, `"HTTP://data.ashrae.org/S231#Block "`).

  Every case variant of an S231 term is refused, under two codes: these look-alikes as
  `vocabulary-namespace-mismatch`, and a term in another case in the published namespace itself
  (`S231:extensionblock`) as `malformed-document`, by the vocabulary rule below (GitHub #620).

  The near-miss classes are a closed list (issues #675, #691, #830 and #636).
  Past them a namespace is read as written, with no
  RFC 3986 normalisation. A foreign class can still name a leaf by its class path, but a
  matching trailing term never supplies an S231 primitive in `isOfDataType` or an inferred
  connector type in `@type`. No rule holds a composite's foreign class to a shape or to a node of its
  document, so `http://example.org#ExtensonBlock` on a composite still loads, and so do these:
  - a percent-encoded octet (`http://data.ashrae.org/%53231#Block`), and a letter that is a case
    of an ASCII one only under Unicode's mappings (`…/ſ231#Block`);
  - dot segments (`http://data.ashrae.org/./S231#Block`, `…/x/../S231#Block`);
  - a query or a path parameter after the path (`…/S231?#Block`, `…/S231;x#Block`);
  - another host: `www.`, a trailing dot (`data.ashrae.org.`), and a host only an IDNA mapping
    would equate (`data.aſhrae.org`, a fullwidth `ｄ`);
  - another port (`:8080`, `:080`), and user information (`http://@data.ashrae.org/…`);
  - a near miss of the retired namespace other than its exact `https:` spelling
    (`HTTP://data.ashrae.org/S231P#Block`, `…/s231p#Block`);
  - a token whose prefix is no case of `S231` but is an RFC 3986 scheme (`S2310:Block`). One
    whose prefix is no scheme (a fullwidth `Ｓ`, a Cyrillic `Ѕ` or a visible combining mark)
    and that no binding expands is relative, and is refused as such (below).

- A typed literal whose datatype is no absolute IRI as written (issue #612):
  `relative-iri`, subject the node, the datatype quoted as an identifier, in a
  value or bound (`S231:value`, `S231:min`, `S231:max`, `S231:nominal`, each element of an array
  value among them) and in a term (`S231:unit`, `S231:quantity`, `S231:displayUnit`). A value's
  datatype was read by its last `#` or `/` segment, so `{"@value": "1.0", "@type": "double"}`
  loaded as a double with no IRI at all. The datatype is never expanded against the `@context`.
  No tracked, vendored or library document wrote one: every typed literal there is under
  `http://www.w3.org/2001/XMLSchema#`.

- A value's absolute datatype is read only as an exact XML Schema IRI (issue #612):
  `http://www.w3.org/2001/XMLSchema#` followed by `double`, `float` or `decimal` (a
  Real), `integer`, `int` or `long` (an Integer), or `boolean`, written in full, the names the
  authoring importer reads. Any other is `grounding-failed`, subject the node carrying the value
  (the connector for a connector bound), the datatype quoted as an identifier with each CXF invisible character written
  `\u{…}`: `http://example.org#double`, `urn:x/double` and `http://evil.example/integer` were read
  by their last segment, and `xsd:double` is refused whether or not `xsd` is bound. Typed `min`,
  `max` and `nominal` permit only the six numeric types above. Typed `unit`, `quantity` and
  `displayUnit` require `http://www.w3.org/2001/XMLSchema#string`. These tag checks run even
  where the field is never evaluated. Failed lexical forms are quoted within 64 bytes before escaping.

- `isOfDataType` primitives require the exact S231 vocabulary term after expansion (including
  the reserved compact `S231:` spelling without a binding). An unrelated `#Real` or `/Real`
  is `unresolved-reference`, even on a parameter. Recognized dotted enumeration paths still work.

- A `@type` or `isOfDataType` value whose expansion is no absolute IRI (issue #636):
  `relative-iri`, as a relative `@id` is, subject the node. An
  absolute IRI here is what an identity and a `@context` binding are held to: an RFC 3986 scheme,
  a `:`, and a nonempty remainder with no whitespace. So a bare class path (`CDL.Reals.Add`), a
  word, a prefix that is no scheme and that nothing binds (`2024:Block`, `:Block`), a first `:`
  followed by `//` under a prefix that is no scheme, which is never expanded, bound or not
  (`2024://Block`), an empty remainder (`ab:`) and whitespace anywhere in the token, surrounding
  whitespace included, are refused; the document declares no `@base` to resolve such a token
  against. Before, it was kept as written: a leaf typed `CDL.Reals.Add` was looked up by its whole
  text and loaded as that class, and a composite, never reading its type, ran its children
  whatever the token said. A more specific refusal of the same token wins (a CXF invisible
  character, a whitespace near miss of an S231 term or look-alike, a namespace mismatch, a term
  the vocabulary does not hold), so each token raises one diagnostic. A token with surrounding
  whitespace that no S231 rule reads trimmed is relative whichever side the whitespace is on:
  `" s231:Block"` and `"s231:Block "` with `s231` bound to another namespace are refused alike,
  and `"s231:Block"`, read through that binding, loads. A `@context` term of exactly the token's
  spelling still expands it, whitespace and all. The message quotes the token in at most 512
  bytes, with its whitespace shown. Fifteen tracked fixtures typed blocks with bare class paths;
  they were re-stamped to `http://example.org#Buildings.Controls.OBC.<class path>` first, with
  their content ids, import outcomes and receipts unchanged.

In a list of context maps each term the check reads has one IRI: a term a later map binds to a
different IRI is refused first, as a non-subset construct ([A member written
twice](#a-member-written-twice)), and the namespace is not judged. Another prefix bound to the
published IRI is the same namespace under another name and is accepted. A node that writes one
property in two spellings (an explicit `null` or `[]` compact key counts; `S231:unit` beside
`qudt:hasUnit` is two spellings of `unit`, and is refused even when the two values agree) and a key
that names a modeled property only after trimming surrounding whitespace (`"S231:hasUnit "`,
`"qudt:hasUnit "`), or is a refused `hasUnit` key only then (`"qudt:hasUnit "` with no `qudt`
binding), are refused as `malformed-document`, as is any key — modeled or
not — written more than once on one `@graph` node, since JSON parsing would silently keep only one
of the values. None of these is silently
dropped.

**A key one edit from a modeled property is refused too** (issue #691).
Such a key named no modeled property, so it stayed in the pass-through map and the
document loaded without the unit or the bound it wrote, with no diagnostic and with the content
id of the document that writes none. The following classes are refused on every `@graph` node, and
nothing is normalised (one key keeps one spelling):

- **An invisible character.** Any key, in any namespace, a `@`-keyword among them, that carries
  a CXF invisible character, the class a typing token and a term are
  held to: `"S231:unit\u{200B}"`, `"qudt:has\u{AD}Unit"`. `malformed-document`. A tab or a
  line break among a key's surrounding whitespace is the whitespace near miss above where the
  trimmed key names a modeled property, and this refusal on any other key; spaces alone around
  an unmodeled key still pass.
- **Non-ASCII local names** (issue #858). In S231 and the two QUDT schema namespaces
  (where the reader recognizes `hasUnit`), use ASCII local names. The check covers compact
  keys, full IRIs and names supplied partly or wholly by `@context`, including a spelling
  revealed by removing whitespace (`s:ｕ nit` with `s` bound to S231). It refuses `S231:ｕnit`,
  `S231:u\u{0301}nit`, `qudt:hasＵnit` and even unmodeled names such as
  `qudt:hasQuantityKindπ` as
  `malformed-document`, quoting the offending scalar as `\u{…}` even beyond the excerpt.
  There is no confusables table. The closed `oce-author` importer still reports `unknown-key`
  for these spellings, also escaping the scalar. An unbound `S231` or `qudt` prefix in
  any ASCII case (`s231:ｕnit`, `QUDT:hasＵnit`) and wrappers (`@S231:ｕnit`,
  `<S231:ｕnit>`) do not bypass the check. A prefix explicitly bound to another
  vocabulary stays in that vocabulary.
- **Punctuation and keyword look-alikes** (issue #858). A modeled name with leading or
  trailing runs of `.`, `_`, `;` or `:` (`S231:unit.`, `S231:_unit`), angle brackets around a
  property (`<S231:unit>`), or a keyword or blank-node marker on it (`@unit`, `@hasInput`,
  `@S231:unit`, `_:unit`) is `malformed-document`. A whole-key `@context` term wins:
  `<alias>` bound to `http://data.ashrae.org/S231#ｕnit` fails the local-name check,
  while a wrapped spelling bound to a foreign property stays foreign. Otherwise the
  reader checks the contents of one wrapper for near misses too (`@S231:unit.`,
  `@S231: unit`). JSON-LD keywords such as `@value` are not misspellings.
- **Letter case.** A key that is a modeled key once compared without case: the local name in a
  namespace the property is read in (`S231:Unit`, `S231:hasunit`, `qudt:HasUnit` under a bound
  `qudt`, `http://data.ashrae.org/S231#MIN`); a compact key under a prefix the `@context`
  does not bind that is `S231` or `qudt` in another case (`s231:unit`, `QUDT:hasUnit`; RFC 3986
  §3.1 compares a scheme without case); or the whole expansion, wherever the case differs, the
  namespace's path among it (`http://data.ashrae.org/s231#unit`,
  `http://qudt.org/schema/QUDT#hasUnit`), written as a full IRI, through a prefix or as a
  `@context` term. JSON-LD terms are case-sensitive, so this is engine policy, as the
  whitespace rule is. `malformed-document`. A name's case is compared over Unicode's full
  lower and upper mappings (a long s for `s`, a Kelvin sign for `k` and the ligature `ﬁ` for
  `fi` are case differences; `İ` for `i` is not), a namespace's over ASCII letters.
- **The namespace.** A modeled term, or `hasUnit` or `hasDisplayUnit`, in a spelling of the
  S231 namespace that RFC 3986 reads as the same IRI or that is one character away: the scheme
  or the host in another letter case (§3.1, §3.2.2), a default or empty port (§3.2.3), `https:`
  with any of those, a missing, repeated or wrong separator, and an empty path segment (issue #830)
  (`HTTP://data.ashrae.org/S231#unit`,
  `http://data.ashrae.org:80/S231#hasUnit`, `http://data.ashrae.org/S231/min`,
  `http://data.ashrae.org//S231#unit`), with the name as written or in another letter case
  (`HTTP://data.ashrae.org/S231#Unit`: one refusal, which says both). The path in another
  letter case is one more such edit where another comes with it
  (`https://data.ashrae.org/s231#unit`, `http://data.ashrae.org:80/s231#unit`; issue #830);
  with none, it is the letter-case refusal above. `vocabulary-namespace-mismatch`, as the same
  term in the `https:` spelling already was. The QUDT schema namespace's variants are refused
  the same way for `hasUnit` (issue #675, above), in any letter case, and so is `hasUnit` in
  another letter case in the QUDT unit vocabulary (issue #830).
  A missing or extra authority slash, missing scheme, or backslashes in place of slashes
  also give `vocabulary-namespace-mismatch` for modeled keys (issue #858), including
  `http:/data.ashrae.org/S231#unit`, `//data.ashrae.org/S231#unit` and
  `data.ashrae.org/S231#unit`. The same applies to `qudt.org/schema/qudt#hasUnit`
  and `http:\\qudt.org\schema\qudt\hasUnit`.
- **No prefix.** A key with no `:` that is a modeled name in any letter case (`unit`, `Unit`,
  `MIN`, `hasUnit`) and that nothing reads. The engine reads no `@vocab`, so such a key has no
  expansion unless the `@context` defines it as a term. A term bound to the modeled property
  (`"unit": "http://data.ashrae.org/S231#unit"`) is that property and is read as before; a
  term of a modeled name bound to anything else (`"label"` bound to `rdfs:label`, `unit` bound
  as the QUDT unit prefix) leaves the key unread, and it is refused. `malformed-document`. Where
  a term binds it elsewhere, the message names what it binds and offers both spellings,
  `S231:label` for the modeled property and a prefix or the full IRI for the bound one (issue
  #830).
- **A malformed spelling** (issue #830). Every key with an empty
  prefix, whatever follows it (`:unit`, `:note`, `:x`, `:`, `::unit`, `:unit:`; "refuse every
  one"), judged before the key is expanded, so no `@context` term reads it; a key with a doubled
  colon after `S231` or `qudt` in any ASCII case, or a prefix the `@context` binds
  (`S231::unit`, `QUDT::hasUnit`);
  and a key that holds whitespace inside it once its surrounding whitespace is trimmed and that,
  with all of its whitespace removed, is a modeled key or one of the refusals above
  (`S231: unit`, `S231 :unit`, `qudt: hasUnit`, `S231:Un it`). An empty prefix names no
  vocabulary, a doubled colon leaves no term, and no IRI or compact IRI holds whitespace, so each
  was read as another vocabulary's key. `malformed-document`; the message says what the key is,
  and offers `S231:<name>` only where what follows the colons, or the key without its
  whitespace, is a modeled name. For another bound prefix (`ex::unit`) it advises a single
  colon instead. A doubled colon after any other prefix is an IRI of that scheme
  (`vendor::note`), and a foreign key with whitespace that is no modeled key without it
  (`ex:my label`), still pass through; a `@context` term of exactly a whitespace key's spelling is
  read through its binding, and where it binds something else the refusal names the binding.

A `@context` term whose name, or whose IRI, carries a CXF invisible character is refused where the
context is read (`malformed-document`, subject the term), once and whether or not anything is
written through it: every key, typing token and `@id` read through it would carry the character.
The message and subject both display the term under the 512-byte identifier limit, with
control and format characters written as `\u{…}`.

A key whose expansion is read whole to be judged (one under `data.ashrae.org` that ends in a
modeled name, or one that ends in `hasUnit`) and does not fit the document's 8 MiB expansion
budget is refused as `resource-limit-exceeded` and nothing else: since issue #830 it is not also
refused as a modeled name with no prefix.

Each message quotes the key (512 bytes for a full IRI, 64 otherwise) and the namespace IRI in at most 512 bytes, with
CXF invisible characters escaped; the node is the subject and is not repeated. A key that is one of
these classes only once its surrounding whitespace is trimmed is one
`malformed-document` refusal. On a node that carries a `@context` of its own, which is refused
for that, only the invisible-character refusal is raised beside it.

What still passes through unread, because it is another vocabulary's or two edits away in a way
no rule above reads (the near-miss classes are a closed list, and past them a namespace is read
as written, with no RFC 3986 normalisation): another host (`www.`, a trailing dot, one only an
IDNA mapping would equate), a port that is not the scheme's default (`http:` with `:443`,
`https:` with `:80`, `:080`), user information, a percent-encoded octet (`uni%74`, `%53231`),
dot segments (`http://data.ashrae.org/./S231#unit`), a versioned path, a case-different key
under a prefix the document binds to another namespace (`ex:Unit`,
`http://example.org/S231#Unit`), an unmodeled term in a near-miss namespace, a path that is
S231's only under a Unicode case mapping (`…/ſ231#unit`), prefix look-alikes (`Ｓ231:unit`,
`S231：unit`), another vocabulary's local name (`ex:ｕnit`) and unmodeled ASCII terms
(`S231:description`, `S231:graphics`, `S231:icon`, `S231:documentation`).
Private-use characters remain allowed in term values. (An empty path
segment before the namespace's path, a key's empty prefix and whitespace inside a key are
refused since issue #830, above.) Keys that name no modeled property pass through unchanged. A
`@type` value or an `isOfDataType` reference that names an S231 term only after trimming surrounding
whitespace (`"S231:ExtensionBlock "`) is refused the same way (issue #587): it would be kept as
written and read as no S231 type, and a composite never reads its type, so a root typed that way
loaded its children.

A `@type` value or an `isOfDataType` reference in the published namespace must name a term of the
S231 vocabulary the engine reads, on any node (GitHub #620); anything
else is refused as `malformed-document`, subject the node, the token and term quoted as
excerpts. The one exception is an S231-spelled `Buildings.Controls.OBC.CDL.` block class the
registry does not implement, which is refused as `class-not-found` (`no registered block class
for …`), as the same class is in any other spelling. The vocabulary is one set: the classes the
vendored `CXF-Core.jsonld` declares, the terms it uses without declaring them, the terms the
engine writes, both endings of CXF-Core's `DataType`/`Datatype` classes, the registry's 133 CDL
block classes written `Buildings.Controls.OBC.CDL.…`, and the 18 CDL and G36 enumeration and
constant package types by their full path (the
[CDL coverage page](cdl-coverage.md#the-standard-this-page-measures-against) lists them). An S231 enumeration reference is matched by its full path, so
`S231:Buildings.Controls.OBC.CDL.Types.ZeroTime` is read and `S231:ZeroTime` is refused. A term a
newer CXF-Core adds is refused until the engine's table holds it. A class in another namespace (a
leaf's `http://example.org#Buildings.Controls.OBC.CDL.Reals.Add`, a composite's own class) is not
judged by this rule: a leaf's must still be a registered class (`class-not-found`). A leaf type
whose fragment after the last `#` is empty once the `Buildings.Controls.OBC.` package is taken off
(`http://example.org#`, `urn:x#`, `…#Buildings.Controls.OBC.`, `ex:` with `ex` bound) names no
class and is refused at import as `class-not-found` too (issue #612); before, it imported with an
empty class path, and only the facade refused it, at the content id. An enumeration
type is matched by its full path in every namespace (issues #637, #762): `…#ZeroTime`,
`…#Buildings.Controls.OBC.CDL.Typos.ZeroTime` or `…#Modelica.Blocks.Types.ZeroTime` is
`unknown-enum-type` naming `Buildings.Controls.OBC.CDL.Types.ZeroTime`, and so is an enumeration
value or guard literal written under any path but the canonical one (`SimpleController.PD`,
`Foo.SimpleController.PD`).

The S231 term must also fit its role (`malformed-document`, issue #638):

- `isOfDataType` takes a primitive (`Real`, `Integer`, `Boolean`, `String`) or a full
  enumeration or constant-package path. A primitive is not a node `@type`. Enumeration
  members may carry their enumeration as `@type`; vocabulary declarations such as
  `ElementaryBlock`, `EnumerationType` and the `DataType` classes remain node types.
- Block listings belong to blocks. `containsBlock` names blocks, `hasParameter` and
  `hasConstant` name parameters or constants, and `hasInput` and `hasOutput` name connectors.
  A directed type must agree with each owner's single-direction listing, including disabled
  and unreachable owners. Only a port on **both lists of the same owner** leaves that owner's
  direction undecided. Other owners' constraints still apply. Generic `Connector` leaves
  orientation to the composite rules. These checks
  neither require optional types nor impose a single owner. `hasInstance` mixes member kinds;
  only where a class signature derives the interface does it assign port and parameter roles,
  and only to direct, non-block members. A borrowed name cannot contribute a direction.
- Without `isOfDataType`, connector inference recognizes only exact S231 input and output
  names after expansion (for example `BooleanInput`, not `urn:other#BooleanInput`).
  An explicit datatype still takes precedence. A generic connector needs a datatype where
  its type must be resolved; a member with neither declaration can still use its signature.

A `@type` value or an `isOfDataType` reference in any namespace that carries a CXF invisible
character (including default ignorables and non-ASCII separators) inside its surrounding whitespace is refused as
`malformed-document`, subject the node (GitHub #641). The message names
the first such code point (`U+200B, a format character (Cf)`) and quotes the token with each such
character written `\u{…}`, never as it is. The check comes before every other on the token:
surrounding whitespace alone, a tab or line break included, is still the whitespace near miss
above, and a token with both is this refusal, once.

The document's declared boundary-output names (root `S231:hasOutput`) are a second read-only
identity space: each resolves on `get_output` and `watch` as an alias for
its driving internal connector's slot, and `Topology.boundary_outputs` enumerates the
`(path, driver_path)` pairs, each with the output's exact type and its `quantity`, `unit` and
`displayUnit` after that unification. `Topology.boundary_inputs` lists the executable boundary
inputs in the order and with the type and effective bounds of `Engine::input_definitions`, each
with its declaration's three labels, and `Topology.model_id` is the root identity
`LoadReport::model_id` reports. Together these are the boundary facts the
[canonical content id](design/content-id.md) encodes, so two loaded models with equal topologies
have equal ids (the converse does not hold: a topology also carries the namespace and the
loader's order). Output aliases count separately from connector totals; committed
frames enumerate only the executable boundary. Their unit, quantity, and bounds are one §7.10 contract:
conflicts refuse at load and one-sided values propagate to the unset peer. Frame preparation never accepts
a declared output name. Because the driver's connector supplies host point metadata, a declared
alias can supply a missing driver unit, quantity or bound. The driver's `IoInventory` and
`io().to_vec()` row carry those effective attributes; propagated unit and quantity also reach
the durable `PointDto`. `IoSummary` counts points independently of their metadata. If your host
caches point metadata, refresh it after load. An undriven declared output resolves nowhere; its load-time
`undriven-boundary-output` warning accompanies its non-executable declaration. A declared output whose every
connection was dropped because its other end is an inactive conditional node is refused instead,
with `inactive-conditional-node` naming the output (CDL §7.7.4; issue #837). The same refusal
applies one level down ([Active nodes](cxf-composite-subset.md#active-nodes); issue #849):
an active output of a nested composite whose every interior driver was
disabled is refused with `inactive-conditional-node` naming that nested output, so a root output
fed through it gets the `undriven-boundary-output` warning alongside the refusal. The same
refusal applies to an active input of a nested composite whose every driver
outside it was disabled (issue #855: `dis.y → sub.u → sub.y → y`, `dis` outside `sub`, or a
disabled root input as the only driver of `sub.u`), naming that nested input. A nested port that
never had a driver is not refused, and the root output it feeds warns as any undriven output
does. A disabled node too deep for the importer to tell which side of a nested composite it sits
on (beneath a chain of about 64 pruned composites, wired across it; the exact bound is in
[Active nodes](cxf-composite-subset.md#active-nodes)) is refused too, as `malformed-document`
with the `composite/nesting-too-deep` tag naming the nested port (issue #855), and so is one
whose side cannot be told because more than one composite lists it in `containsBlock`,
as `malformed-document` with the `composite/shared-inactive-instance` tag
naming the nested port. A disabled port that two or more disabled blocks list in `hasInput` or
`hasOutput`, two of which do not contain one another, has no one owner to tell its side from:
connected to a nested port, it refuses that port as `malformed-document` with the
`composite/shared-inactive-port` tag (issue #907). One rule covers every
nested boundary port, active or disabled, input or output: a disabled port of a nested composite is
refused with any of these tags too, naming that port, when a disabled block connected to it, driving
it or reading it, or one listing it as its own output, sits where the importer cannot tell which
side of the composite it is on, whatever the port is connected to (issues #866 and #907).
Where an inactive port has multiple active owners, or
its pruned owner gives it two directions and a disabled output's interior drivers must be
classified, `malformed-document` names the conflicting port (issue #912; see
[Active nodes](cxf-composite-subset.md#active-nodes)). A
connection between an input and an output of one nested composite is read as a pass-through inside
it. Exterior feedback from such a composite's output to its own input, written in its parent, has
the same two IRIs in flat CXF. Where the composite's other connections do not settle which reading
is meant, the connection is refused as `direction-mismatch` naming the input (issue #862;
see [Rule
6](cxf-composite-subset.md#rule-6--boundary-elision-rejects-generic-diagnostics)). Before, such
feedback loaded with the output it fed undriven. A model that needs that feedback cannot be loaded
until composite lowering (M7). An emitter can route it through a block at the parent level instead.
The input side mirrors the warning: a root `hasInput` declaration that no connection reads is absent
from `input_definitions()` (every listed input must be supplied, and nothing would read this one),
resolves nowhere, and is reported only by an `unused-boundary-input` load warning whose subject is
the declared IRI. A connection dropped for an inactive end reads nothing, so an input read only by
disabled blocks warns the same way. A host that drives frames from its own point list should check
the load receipt for that code and reject or reconcile the model before preparing frames. The check
covers the root interface only; an unread input of a nested composite's own interface is internal
wiring and does not warn.

A related contract for emitters and durable stores: array order is load-bearing wherever the
resolver reads an array — `@graph` node position, `containsBlock` order, each instance's port and
parameter lists, `isConnectedTo` order. The one carve-out is the boundary-input elision vector
(`external_inputs`) and the pass-through pair list: both are re-keyed on the boundary port's own
`@graph` node position instead of inheriting the order of that port's `isConnectedTo` array
(`crates/oce-cxf/src/resolve/mod.rs`, Step 9). Neither array order nor node position is a stable
identity: key by authored name, never by position.

If your host stores point histories under positional `conn#<N>` keys, discard those histories
when the document changes. An index alone cannot identify the same authored connector across loads.

### Matching a CXF reader diagnostic to authored text

Before escaping, a CXF subject or identifier fits **512 bytes**: an `@id`, IRI, class path,
full IRI property key, context term, typing token, qualified enum reference, instance name or
parameter name. Literals, labels, literal units and free expression text fit **64 bytes**.
In a list of unrecognised or repeated JSON keys with no prefix lookup, a `scheme:name` spelling
is shown as authored key text because it cannot be distinguished from a declared compact name;
`scheme://…` is unambiguous and uses the IRI limit. A field within its limit stays whole. Otherwise
the reader keeps the longest UTF-8 prefix of at most 509 or 61 bytes respectively and appends `…`.
It then escapes CXF invisible characters (for example, U+202E as `\u{202E}`).
Short, visible IDs compare exactly. Two different IDs can share a displayed subject;
use the diagnostic code for branching and the subject to narrow a search in the source.
Expansion, reference lookup and reader ordering still use the complete identities.

Validator and CXF export findings use the same limits. A validator finding can name a
parameter in its message and a block in its subject; each gets its own 512-byte limit.
Conflicting `unit`, `quantity` and `displayUnit` labels get 64 bytes each. The validator
compares the complete declarations even when two labels display alike, and export writes
the original identifiers and values.

A warning-only document previously refused solely because its diagnostic text overflowed
may now load: the reader charges the bounded, displayed warnings. If they all fit, the host
receives every warning. If they still exceed 8 MiB, a subjectless `resource-limit-exceeded`
error closes the list and the load is refused. The charge is the displayed message plus
the displayed subject after escaping. For example, 14,900 unused-input warnings with 512-byte
ASCII subjects fit. Replacing three ASCII bytes in each subject with one U+202E leaves the
source length unchanged, but its eight-byte `\u{202E}` spelling adds five displayed bytes
per warning. The reader lists 14,847 warnings and the closing error counts the remaining 53.

The following distinctions matter to a host:

- Missing IDs can be reported by graph position; a document-wide error can have no subject.
  Fixed slot names, supported vocabulary terms, positions and counts are not authored fields.
- Whitespace diagnostics use quoted debug spelling to show tabs and line breaks. A malformed
  context object or list entry can quote an excerpt of its canonical JSON text; the wrong-shape
  detail for a re-read property quotes the decoder's already-escaped string, keeping its
  expected type. Neither is a source span. A `CxfError::Json` is the decoder's error, outside
  the typed diagnostic list.
- A resolver message listing surplus keys on a reference or term shows up to four visible
  excerpts and counts the rest.

### A member written twice

A document that writes one key twice in one JSON object, at any depth, is refused at load
(issues #898 and #899): a node's key, a key of any object inside a value, a key beside a
reference's `@id` or a typed literal's `@value`, a term bound twice in one map of the `@context`
(the map, or one map of a list), a key inside a term's definition, and a key of the document
itself. JSON leaves such an object's meaning to each reader (RFC 8259 §4), and the engine read the
last value: `{"lo": "http://data.ashrae.org/S231#max", "lo": "http://data.ashrae.org/S231#min"}`
in the `@context` made `"lo": 5.0` a port's `min`, and with the two bindings swapped its `max`.
The engine never picks one of two values the author wrote. Keys are compared after JSON
unescaping, byte for byte, with no Unicode normalization: `"\u006co"` is `lo`, while a precomposed
`ö` and an `o` with a combining diaeresis are two keys. A key written twice with the same value is
refused too.

The refusal is `oce_cxf::parse_document`'s, so `import_cxf` and both facade load entry points give
it, and nothing is loaded: `malformed-document`, one diagnostic for each key of each object that
writes it more than once, naming the key (512 bytes for a `scheme://` IRI or context term, 64 otherwise; invisible characters escaped,
a node's own key included since issue #901), how many times it is written, and where, sorted as
every refusal list is and held to the list's budget ([A refusal list is a bounded
answer](#a-refusal-list-is-a-bounded-answer)). The subject is the node for a repeat on a node or in
one of its values (the displayed excerpt of its `@id`, or `@graph[<i>]` when it wrote none);
the term for a term bound twice in a `@context` map or for a repeat inside its definition;
none for a repeat inside an entry of a `@context` list or at the document's top level. A node's
own key written twice keeps the wording and code it had when the resolver refused it ("node `<id>` writes the
key `<key>` 3 times; a key may appear once per node, and a repeat would silently keep only one of
the values"), with the key quoted as every other key is: until issue #901 it was quoted whole and
raw, so a node writing a 1 MiB key twice was refused with a message over 1 MiB, and a key holding
U+202E reached the message unescaped. A parse that cannot read back what it recorded, which nothing
in the engine causes, is refused with one `malformed-document` error saying so, never read as a
document that writes no member twice.

Two things change for such a document. First, the parse errors a repeat met before are returned
first and unchanged (`CxfError::Json`, no code and no subject): a modeled key written twice on a
node (`duplicate field`), a reference's `@id`, `@context` or `@graph` written twice, and a typed
literal that writes `@value` or `@type` twice. Second, a document refused for a repeat is refused
for its repeats alone: no node is resolved, so a document that also has other defects lists only
the repeats, where it listed every defect when the resolver refused a node's own repeated key.

A term bound in two maps of a `@context` list is not a repeat of one object, and the parse reads
it. JSON-LD 1.1 merges the maps in order and lets the later binding win, and so did the engine:
`[{"lo": "…#max"}, {"lo": "…#min"}]` read `lo` as `min`, and `[{"S231":
"http://example.org/foreign#"}, {"S231": "http://data.ashrae.org/S231#"}]` loaded as if `S231`
were bound once. Since issue #902 the import refuses a term a later
map binds to a different IRI, in either order, as `non-subset-construct`: one diagnostic per term,
subject the term, naming it (512 bytes before escaping, marker included) and the positions of
the map that first bound it and of the first map that bound it otherwise, and quoting no IRI. It is
the same silent override as a term bound twice in one map, and the engine refuses other legal
JSON-LD outside its subset (`@base`, `@vocab`, remote and scoped contexts) too. The refusal comes
with the other `@context` refusals, before any node is read.

A term bound again to the same IRI is accepted and loads as if bound once. The same IRI is the same
text, compared byte for byte after JSON unescaping, as JSON-LD compares IRI mappings: `"\u0053231"`
is `S231`, while a scheme or host in another letter case, a trailing slash, a percent-encoded
letter or a decomposed accent makes another IRI. Bindings the engine never makes are never
compared, and keep their own refusals: `null` (JSON-LD's way to remove a term) and any value that
is no string (`malformed-document`), a compact IRI through a prefix the context binds, even one
that expands to the IRI in force (a nested compact IRI, `non-subset-construct`), a relative value, a
term or IRI holding an invisible character, the empty term and `_`, an IRI-shaped term that does
not bind its own expansion, keywords and keys of keyword form (skipped, or refused in each map for
`@base`, `@import` and `@vocab`), and a list inside the list (no inline map). A compact form whose
prefix the context binds nowhere is an absolute IRI of that scheme, and compares as written.

## Ingest resource bounds

| Bound | Limit | Defined at | Behavior when exceeded |
| --- | --- | --- | --- |
| Serialized CXF at both facade load entry points | 8 MiB (8,388,608 bytes) by default; hosts may configure a smaller limit | `crates/oce-api/src/admission.rs` | `OcError::CxfTooLarge { actual_bytes, limit_bytes }` before JSON deserialization or engine mutation |
| Nodes of one document's `@graph` (`oce_cxf::import_cxf`, so both facade load entry points) | 65,536 (`oce_cxf::MAX_DOCUMENT_NODES`, issue #808). Counted before the document is parsed, by the pass that counts the two budgets below too and builds nothing the reader holds; only the first top-level `@graph` counts, since the parse refuses a second one as a duplicate key before reading it. A node is held whole whatever it writes, 496 bytes (672 until issue #875 made the keys no field models a pointer on a node and on each reference and boxed four strings most nodes do not write; 1,120 until issue #808 boxed its seven value and term members), and the parse's node array grows by doubling, so a read's nodes cost it at most (2^15 + 2^16) × 496 bytes, 48,758,784, while it grows. What whole documents cost at named node counts, and what a refusal costs, is in [What the nodes of a document cost](#what-the-nodes-of-a-document-cost). The read holds that one copy: `@context` expansion and lowering work on it in place, where each made a clone of the whole document before issue #808. No tracked or `open-control-library` document lists more than 1,082 nodes (`cooling_only_controller.jsonld`; the library's largest lists 114). Every tracked document of 200 nodes or more spends 353 to 684 bytes of document a node, and every other one but a six-node fixture at least 140, so an 8 MiB document as dense as any of them lists at most about 59,500 nodes: the budget binds only a document whose nodes average under 128 bytes. Without it, 8 MiB of `{}`, 2.8 million nodes, would peak at about 3.1 GB, and at about 7.8 GB before issue #808 (computed, not run) | `crates/oce-cxf/src/document_budget.rs` | `resource-limit-exceeded` error with no subject, before the document is parsed (`CxfError::Validation`; `OcError::Cxf` from the facade, at the `Import` stage), for the first of the three budgets the document crosses. A refused document costs the pass and the one diagnostic, and more where the document holds a long escaped text, a long number or deep nesting ([the figures](#what-the-nodes-of-a-document-cost)). **The order with the parse's refusals** (issue #847): where the pass skips a value (an `@id`, a modeled scalar, a reference's `@id`, a typed literal's `@value` and `@type`, an element of a `@type` or `label` list) it checks JSON syntax alone (serde_json's `ignore_value`), reading past invalid UTF-8 in a string, a lone-surrogate `\u` escape, a number out of range and nesting deeper than the parse's 127 levels, all of which only the parse refuses; where it looks inside a value (a value held as plain JSON, a value's list, a node, the `@context`), it reads it as the parse does, so such a token ends the count exactly where it ends the parse, which refuses the document having built only what was counted. A document is refused for a budget when it crosses one before any of those and before any syntax error, whatever comes after. Until issue #847 the count skipped every element by syntax alone |
| Elements of the lists one document writes in modeled properties: `@type`, `S231:label`, the seven edges, `S231:value`, `min`, `max` and `nominal`, and every list nested in a value's (`oce_cxf::import_cxf`, so both facade load entry points) | 1,048,576 in all (`oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS`, issue #847), the number of the resolver's array element budget (the array rows below), counted by the node budget's pass before the parse. A year of 15-minute multi-column `TimeTable` data is 140,000 to 320,000 elements. Each element is held in a slot of its own (32 bytes for a value, 72 before issue #864 boxed the typed literal; 32 for a reference, 48 before issue #875; 24 for a string), and a list grows by doubling and is then shrunk to its length, which holds the old room and the new at once, so lists that are not nested cost a read at most room for 2 × 2^20 slots of 32 bytes, 67,108,864, and lists nested in a value's, which each keep the room they grew to while the next is read, room for 2.5 × 2^20, 83,886,080 (measured: 67,127,732 to read a list of zeros at the budget, which loads; 151,020,239 with 72-byte values). Per element, measured at 16,385 to 65,537 elements, where a list of 2^k + 1 costs the most: 95 bytes for a value list of zeros (215 with 72-byte values, and 256 before issue #847, when the parse buffered the list as serde's `Content` and rebuilt it, so 2^20 zeros alone, a 2 MiB document, read at about 268 MB), 63 for lists nested in a value's list (143), 100 for references (148 with a 48-byte reference, 428 before issue #847) and 72 for `@type` strings on the parse; for each of these shapes the facade's load peaks no more than 64 KiB above the reader's (asserted beside each in `cxf_value_content_cost.rs`). One count covers every list, so a document's reference lists leave an array written out less room. No tracked or `open-control-library` document writes more than 1,350 such elements (the library's largest 168), nor a value list longer than 8 | `crates/oce-cxf/src/document_budget.rs` | as for the node budget, with its own message; a refusal costs at most 1 KiB through `oce_cxf::import_cxf` or `Engine::load_cxf` and at most 2 KiB through `Engine::load_cxf_with_receipt`, and more where the document holds a long escaped text, a long number or deep nesting ([the figures](#what-the-nodes-of-a-document-cost)) |
| Values one document holds as plain JSON (as canonical text, `oce_cxf::JsonText`, since issue #875; as `serde_json::Value` before): each member of its `@context`, the value of each key no field models (on the document, a node, a reference or a typed literal), a term's extra keys and a term of no modeled shape, each with every value inside it (`oce_cxf::import_cxf`) | 65,536 (`oce_cxf::MAX_DOCUMENT_JSON_VALUES`, issue #847), counted by the same pass. Each is held as the text `serde_json` writes for it, built token by token with no parsed value, and the keys no field models as a list of members, 32 bytes each, a pointer away from their holder (issue #875; a non-empty object was a `BTreeMap` leaf of 632 bytes whatever it held, and an empty map 24 bytes on every holder). The text is the same bytes the parsed value wrote, so a document round-trips and exports as before. Measured per value, with what the same shape cost before issue #875: 9 to 14 bytes for maps nested 100 deep, in one node or one a node (626 to 643); 4 to 6 for `{"":0}` objects (332); 3 to 6 for lists inside objects (134); 2 to 5 for a list of zeros (92 to 95); 48 to 50 for a reference with an extra key (656 to 658); 55 to 71 for the members of one object and 132 to 137 for keys on one node, each while its key list grows by doubling during the parse; a node with one such key costs 58 bytes more than one without; and 836,159 bytes for nested maps that fill the budget, a 331 KB document, which loads (41.0 MB). Before issue #847, such an object was also held as serde's buffered copy until its node ended, and nothing counted them: nested maps cost 177 bytes a byte of document. No tracked or `open-control-library` model holds more than 332 such values, and no document more than 2,198 (the vendored `CXF-Core.jsonld` vocabulary) | `crates/oce-cxf/src/document_budget.rs` | as for the node budget, with its own message; a refusal costs at most 1 KiB through `oce_cxf::import_cxf` or `Engine::load_cxf` and at most 2 KiB through `Engine::load_cxf_with_receipt`, and more where the document holds a long escaped text, a long number or deep nesting ([the figures](#what-the-nodes-of-a-document-cost)) |
| Expression parse and AST nesting | 64 | `crates/oce-expr/src/lib.rs` | typed `NestingTooDeep` error |
| Expression size | 4096 nodes | `crates/oce-expr/src/lib.rs` | typed `ExpressionTooLarge` error |
| Composite **nesting** (`containsBlock` lowering) | 64 | `crates/oce-cxf/src/resolve/composite.rs` | `MalformedDocument` diagnostic |
| Side of a disabled node at a nested composite's boundary (the walk through pruned containers, which the nesting bound does not cover) | 65 parent hops a connection, one more than the nesting depth (issue #855) | `crates/oce-cxf/src/resolve/composite_orientation/inactive.rs` | `MalformedDocument` diagnostic (`composite/nesting-too-deep`) naming the nested port (active or disabled, input or output, issues #866 and #907), for a disabled node connected to it or listing it as an output whose side the walk cannot reach, past depth 64 or round a cycle among pruned composites; every walk stops at the bound, however deep the chain |
| Composite boundary path | 64 non-top `isConnectedTo` hops | `crates/oce-cxf/src/resolve/composite.rs` | `MalformedDocument` diagnostic |
| Composite boundary work | 65,536 target examinations and 8 MiB of aggregate target-IRI bytes per document | `crates/oce-cxf/src/resolve/composite.rs` | `MalformedDocument` diagnostic |
| Diagnostic text of one CXF read | 8 MiB (8,388,608 bytes) of displayed messages and subjects together, a subject counted for each diagnostic | `crates/oce-diag/src/diagnostic_list.rs` | the list ends; one closing `resource-limit-exceeded` error counts what is not listed |
| Diagnostic text of one validator pass (unification, validation, a block's parameters) | the same 8 MiB, the same count | `crates/oce-diag/src/diagnostic_list.rs`, `crates/oce-validate/src/lib.rs` | the same: the pass ends with the closing error after its sorted diagnostics |
| Instantiation and schedule receipt evidence, and semantic findings | 8 MiB per stage, charging each exact subject and message per record | `crates/oce-api/src/diagnostics.rs` | the same closing error; the original build refusal retains the full cycle or resource counts, and semantic overflow refuses the load |
| Diagnostic text of one CXF export, its deferral warnings included | the same 8 MiB, the same count | `crates/oce-diag/src/diagnostic_list.rs`, `crates/oce-cxf/src/export.rs` | the same: the list ends with the closing error, and the export is refused (`CxfError::Validation`) even when everything left out was a warning |
| Absent elements of a parameter-declared shape (a `TimeTable`'s cells, an `ExtractSignal`'s defaulted selectors) | one finding a shape, naming the count and the first four | `crates/oce-validate/src/rules/params_absent.rs` | `parameter-out-of-range`, found from the elements bound, never by walking the shape |
| Preserved array parameters of one document | 1,048,576 elements, and 64 MiB (67,108,864 bytes) of element paths together, each path the instance IRI, `.` and the element's name | `crates/oce-cxf/src/arrays.rs` | `resource-limit-exceeded` diagnostic on the parameter that crosses either, before its value is read or any of its names is built; it draws on neither |
| Array elements one document mints: every element of a broadcast (`k[n]` with the value `[v]`, `n` of 2 or more) and of an array expression of any kind (`fill(v, n)`, `1:n`, brace literals `{a, b}`), and every element of a further listing of an array node already listed, whatever its spelling; the first listing of a JSON list mints none | 65,536 elements (`MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS`, issue #756), counted against the element budget too | `crates/oce-cxf/src/arrays.rs` | `resource-limit-exceeded` diagnostic on the parameter that crosses it, after the element and path budgets and before its value is read or any element is built; it reserves nothing from any budget |
| Paths of the array elements one document mints (instance IRI, `.`, element name) | 8 MiB (8,388,608 bytes; `MAX_DOCUMENT_MINTED_ARRAY_PATH_BYTES`, issue #756), counted against the path budget too. At both minted budgets together a document reads at a peak of 10.5 MB as one broadcast (65,536 elements, 8,377,502 bytes of paths) and of 4.7 MB as a written `q[1024]` listed by 65 instances with 120-byte IRIs, and a `MatrixGain` whose 256 × 256 `K` is broadcast under a 116-byte root loads at 31.8 MB, 65.2 MB requested (measured after issue #864; on its base 22.2 MB, 7.6 MB, and 31.8 MB with 79.1 MB requested). Exporting it peaks at 6.8 MB for the 6.7 MB it writes (the export row below; issue #803) | `crates/oce-cxf/src/arrays.rs` | `resource-limit-exceeded` diagnostic on the parameter that crosses it, after every other array budget and before any name or element is built; it reserves nothing |
| Identities held under instance IRIs, one document: every listing of a scalar parameter (declared by its class or not; a node many instances list counted for each listing), every padded output of a `hasInstance` instance, and every input a boundary drives, each counted as the instance IRI as expanded, `.`, and the name or `in` and the position | 8 MiB (8,388,608 bytes; `MAX_DOCUMENT_INSTANCE_PATH_BYTES`, issue #807). Charged in this order: the padded outputs of each active `hasInstance` instance together, in `@graph` order, before lowering builds any; each parameter listing as Step 7 reads it, in `containsBlock` and listing order, before anything is built for it (an array listing goes to the array budgets instead, and a scalar listing's string value to the string budget after it); each boundary-driven input once Step 9 has found it. Whether a document is refused does not depend on that order (it is refused exactly when the identities take more than 8 MiB together); which identity is refused does. Not counted: authored port, member and boundary IRIs, which the document spells and the 8 MiB document and expansion budgets bound; array element paths, which the array budgets count; and `<IRI>.out<k>`, which the export mints only for an output with no IRI, which the reader never makes. No tracked or `open-control-library` document holds more than 15,240 bytes of these identities (`cooling_only_controller.jsonld`), and none has an instance IRI over 128 bytes. The facade's 8 MiB admission refuses any document large enough to approach this budget with realistic content (across the corpus these identities are about 3.6% of document bytes, by the review's measurement, and at most 13% of any one document, a 1 KB test fixture), so in practice it binds only `oce_cxf::import_cxf` callers with very large documents, which should split the model. Before, the reader spelled each parameter's and each boundary-driven input's identity in full to check the boundary inputs against them, about twice the IRI's length each, whether the class declared the name or not: one leaf under an 8 KiB IRI listing 500 undeclared parameter nodes, a 63 KB document, read at 10.3 MB, and an 8 MiB document projected to about 80 GB; the check now splits each boundary input at its last `.` and builds nothing (measured, the same document read at 2.2 MB, a parameter costing about 4 KB whatever the IRI: the reader's fixed cost for each node; since issue #808 cut that cost, the document reads at 0.69 MB). The facade shares instance IRIs. The input charge remains conservative: imported child ports now keep their original IRIs, already covered by document and expansion limits. | `crates/oce-cxf/src/instance_path_budget.rs` | `resource-limit-exceeded` diagnostic on the listing, the instance (its padded outputs, and then nothing after it is read) or the boundary input that does not fit; a refusal reserves nothing |
| Memory of one CXF export (`oce_cxf::export`, `oce_cxf::export_with_report`, `Engine::export_cxf`) | 8 MiB with semantic records; otherwise no separate limit (issue #803). The document is written one node at a time into a buffer sized exactly by a first pass that only counts its bytes, and the plan holds every `@id` borrowed from the graph or in parts, so the peak is the bytes and a small share more: measured, 1.001 times for `CDL.Reals.PID` instances listing shared parameter nodes, 1.016 for 1,024 blocks, 1.026 for 1,024 minted ports, 1.034 for a 128 × 128 `MatrixGain` (1.72 MB for 1.67 MB; before, 58.7 MB) and up to about 1.16 for array elements whose paths are a dozen bytes, where the duplicate check's fixed size for each `@id` counts (before, 2.9 to 35 times). **The bytes**, each `@id` written as it is spelled, `B` the bytes of a block's instance IRI: each parameter, scalar or array element, 2 × (B + 1 + name) + 36 + its value's text (a Real at most 24 bytes, a string's CDL literal at most 6 times its text plus 4); each input port without an original IRI, 3 × (B + 3 + digits) + about 73; each output port with no IRI of its own, 2 × (B + 4 + digits) + about 62; each block, 2 × B + its type IRI + about 70; each authored port, boundary and boundary-output IRI two or three times, as the document spells it. **And each input port's `unit` and `quantity`, as §7.10 unification left them** (issue #811): a label one output spells reaches every input it drives, so it is written once more for each of them. Measured: an output with a `unit` and a `quantity` of `L` bytes each, driving `n` inputs, exports `2 × L` more bytes for each input (the `displayUnit` is not propagated). Before component agreement: no tracked or `open-control-library` model holds more than 201 bytes of labels on its points, or a label over 24 bytes. Every connector's labels after unification are held to 8 MiB together (the label row below, issue #815), so this term is at most 8 MiB; before that budget, labels of about 4 MiB on one output driving about 22,500 inputs would have exported about 94 GB (computed, not run). Measured: a `PID` instance with 11 parameters, two boundary-driven inputs and an output spelled under its IRI writes the IRI 32 times (1,049,504 bytes an instance under a 32 KiB IRI, exactly linear), from a document that spells it 10 times, or once under a `@context` prefix (16 instances: a 45,826-byte document, 16.8 MB exported). **The worst case for a model the facade loads, computed from those terms, not run:** the identities the instance path budget counts (row below, issue #807), each written at most three times, take at most 3 × 8 MiB = 24 MiB (parameter `@id`s twice, boundary-driven input `@id`s three times, padded output `@id`s twice, all within the one 8 MiB); the blocks' own `@id`s, twice each, at most 2 × 8 MiB = 16 MiB (a document's instance IRIs take at most 8 MiB: each is spelled at least twice, its node and its `containsBlock` reference, against the 8 MiB document or the 8 MiB `@context` expansion budget); the array elements' term at most about 188 MiB (2^20 Real elements whose paths take the 64 MiB path budget) or 216 MiB (string elements at the string budget). So about 40 MiB of identities spelled under instance IRIs, where it was about 296 MiB, and about 256 MiB with the array term, where it was about 512 MiB. **The rest of the document's text** comes on top, as before, and is proportional to the document's own bytes: each block's type IRI and keys, each parameter's 36 bytes and value text, about 73 bytes a minted input and 62 a padded output, and authored port, boundary and boundary-output IRIs as the document spells them. Measured with short IRIs, where the terms above are small: `Constant` instances with a `hasInstance` `k` and a padded `y` export 2.65 times the document (119 bytes of document an instance, 313 exported; the review's measurement), `AddParameter` instances sharing one parameter node with their input driven by one boundary input 2.59 times (164 and 425), and with the type IRI written out 2.08 times; so at most about 22 MiB at the 8 MiB admission, and 12 MiB more if authored IRIs come through the 8 MiB `@context` expansion (written at most 1.5 times each). **In all, about 290 MiB** for a model the facade loads (24 + 16 + 216 + 22 + 12), the peak a few percent more. A graph `oce_cxf::import_cxf` returned is held to the same instance path and array budgets, so its export is bounded too: the same 24 MiB and 216 MiB, plus its blocks' IRIs and the rest of its document's text, which grow with its document since `import_cxf` admits one of any size (about 2.65 times the document, and its blocks' IRIs twice). A hand-built graph is bounded only by the terms above applied to the graph the host built (an IRI shared by `Arc` among `N` parameters is written `2N` times): bounding it is the host's responsibility | `crates/oce-cxf/src/export_write.rs` | annotated exports must pass reader admission; a host exporting a graph it did not load through the facade bounds the graph first |
| Copies of one identity for each reference to it, from the read to what a load holds: a fanned-out output in every wire it drives, a block in every port it owns, a boundary input in every input or output it drives (issue #811) | None needed: every such reference holds a shared handle (`DomainKey` and the graph's `Arc<str>`), a borrow or an index, never a copy, and a walk over the connectors recognises a boundary's further targets by their one shared allocation without copying or hashing the path again. Measured (debug, `allocation-counter`), copies of the identity per further reference, for a fan-out, a fan-in, both ends long, a boundary input fanned out, boundary outputs and a boundary input passed through: 0.00 for the reader's peak and graph, the `LoadedModel`, the engine, the load's peak and every byte the load requests. Before: the `LoadedModel` held 1 (2 with both ends long), the reader held 1 and peaked at 2 for a pass-through, and the load requested 2 for each boundary target; one `Constant` with a 64 KiB IRI fanned out to 256 `Abs` blocks, a 161 KB document, was held at 17.4 MB. **What is shared is held, not written:** a `LoadedModel.model` serialized by a host spells every key again (one copy of a fanned-out output's point key per wire, through each `ConnectionDto.from_point`), and one deserialized gets an allocation per key, so a host that persists the projection and reads it back holds a copy per reference again; nothing it reads changes | `crates/oce-model/src/resolved_model.rs`, `crates/oce-api/src/projection.rs`, `crates/oce-api/src/io.rs`, `crates/oce-api/src/frame_inputs.rs`, `crates/oce-cxf/src/resolve/connections.rs` | — |
| Labels §7.10 unification gives every input an output drives, held at load (issue #811) | The label budget below (8 MiB of labels after unification, issue #815) bounds it: at most about 3 × 8 MiB held, 8 MiB for each `io().to_vec()` call and 8 MiB of an exported manifest's bytes. The graph shares one allocation of each label, but each driven input's point holds its own `unit` and `quantity` three times: in the engine's and the `LoadedModel`'s inventories (`PointInfo`) and in the projection (`PointDto`), owned strings by design. Measured, an output whose `unit` and `quantity` are `L` bytes each driving `n` inputs costs per driven input: **6 L held** after the load, a load peak of about 5.4 to 5.7 L, **2 L for each `io().to_vec()` call**, and 2 L in an exported manifest's bytes with an 8 L peak for the call (the CXF export row above writes them 2 L again); a snapshot holds no label. Before component agreement: the largest tracked or `open-control-library` model carries 274 bytes of labels as the label budget counts them (`cooling_only_controller.jsonld`; 201 on its inventory points), its longest 24. Before that budget, labels of about 2 MiB each on one output driving about 22,500 inputs, which an 8 MiB document admits, would have held about 283 GB and cost about 94 GB per `io().to_vec()` call (computed, not run) | `crates/oce-api/src/io.rs`, `crates/oce-api/src/projection.rs`, `crates/oce-validate/src/rules/unify.rs` | none |
| Canonical encoding of a loaded model: the bytes its content id hashes, spelling a block's relative name in every record that names it (issue #815) | 4 MiB (4,194,304 bytes; `MAX_CANONICAL_ENCODING_BYTES`). It bounds what a content id, a blob's id and `canonical_content_bytes` hash or return, and the time they take; the program manifest has a check of its own (next rows). Counted from the model's records as it lists them, never encoded, sorted or hashed: the count adds each field's length and reads no name's bytes, so the check costs the records and a walk of each name where the model spells it (measured: past the budget, 192 further wires from a 256 KiB name add to the refusal what they add under a 128 KiB name, within 1 KiB a wire). The largest tracked or `open-control-library` model encodes 64,458 bytes. **Checked** by both CXF entry points, `Engine::load_cxf` and `load_cxf_with_receipt`, and by every other load through the shared build tail. **Not re-checked** by `Engine::resume`: an edited string parameter enters the encoding as the host's own bytes, once (`set_param` is the host's input, not a document's). No public API builds an engine from a hand-built graph, from blob bytes or from a snapshot: a blob is decoded by `inspect_blob` into a summary, and a snapshot restores state into a model already loaded | `crates/oce-api/src/content_id/mod.rs` | `OcError::Validate` carrying one `resource-limit-exceeded` error naming the length, at the `Validation` stage: after the validator's rules, before any block is constructed and after the label budget (so before the constructed-block, schedule and run-state refusals, which it pre-empts: an algebraic loop past the budget reports the budget); the engine keeps its prior model. A receipt records the refusal at stage `Validation`, the stage the load is in. **A model with no content id is refused in the same pass** (issue #817): any error other than too-large while counting (an unnamed non-reserved block, an unregistered class, an enumeration with no descriptor, an inconsistent reference) is `OcError::ContentId` carrying the `ContentIdError` `Engine::content_id` would return, at stage `Validation` and before any block is constructed, so it pre-empts the same refusals the budget does, and an unregistered class is refused here rather than at instantiation. The engine keeps its prior model. Only a hand-built model reaches it: measured over 1,202 documents (every tracked `.json` and `.jsonld` file and the 164 `open-control-library` CXF documents), the 145 that load have an id and a snapshot, and no outcome moved |
| Connector labels after §7.10 unification: the `unit`, `quantity` and `displayUnit` every connector and declared boundary output carries once unification has propagated them (issue #815) | 8 MiB (8,388,608 bytes; `oce-validate`'s `MAX_DOCUMENT_LABEL_BYTES`) over every connector and declared output, each counted for itself: a label one output spells and unification gives to `n` inputs counts `n + 1` times, exactly as the same label written on each. No other text is propagated: `Integer`, `Boolean`, `String` and enumeration attribute sets carry none, `displayUnit` is never propagated (it counts where it is written), root input labels count through their targets, and the semantic layer's `description` and `controlledDevice` are never set from a document. The sum does not depend on order. Before component agreement: the largest tracked or `open-control-library` model carries 274 bytes (`cooling_only_controller.jsonld`), its longest label 24 | `crates/oce-validate/src/rules/label_budget.rs` | `OcError::Validate` carrying one `resource-limit-exceeded` error naming the total, with no subject. It runs **after the validator's rules** (issue #817): unification's own refusals (non-finite and crossed bounds, unit, quantity and bound conflicts, crossings propagation creates) and every rule of the validator, such as an unknown parameter or an inverted `Limiter`, are reported instead when the document has one, and the labels are not counted beside them. It still runs before the inventory, the first thing that copies a label for each connector, and so it **pre-empts every later refusal**: the canonical budget and a missing content id, the constructed-block, algebraic-loop and run-state refusals, semantic resolution, projection errors, the snapshot fit and a missing durable snapshot. A document past the label budget that also has one of those reports the budget. Measured: past the budget, nothing is copied for each connector before the check (0.00 copies of the label per further target, `load_budgets.rs`). The engine keeps its prior model. A receipt records the refusal at stage `Validation`, the stage the load is in |
| Program manifest and state snapshot of a loaded model, counted at load (issue #815: no new number; two checks since issue #1261) | `MAX_SNAPSHOT_BYTES`, 64 MiB, the cap of both formats: the load counts the manifest `Engine::program_manifest` would export and the snapshot `Engine::state_snapshot` would write, and refuses the model when either passes the cap. This proves size and identity eligibility; capture still validates the current state, including `Stage` latches (#1051). The manifest spells the names: a block's IRI in every connector key, a boundary input's IRI in every input it drives. The snapshot holds the identity, at most 256 bytes of the model id, 2 to 9 bytes for each connector and 8 for each state word, so its check cannot fail for a model whose manifest fits (at most 51 MiB, computed). Fixed at load: everything but the parameter values. Can grow afterwards: a `String` parameter's value, which a host lengthens with `Engine::set_param` and `Engine::resume` (the host's own bytes). That grows the manifest alone: an export after such an edit can be refused (`SnapshotTooLarge`), a capture cannot. Both counts equal the written lengths for every fixture that loads and for generated shapes. The load assembles the manifest and validates it (keys sharing the model's allocations; two keys naming one block compare by pointer, never by reading its IRI), and counts its encoding without holding it or reading a name; it hashes the encoding only once both lengths fit, and keeps that identity and the order of the connectors in the program record: measured, past the cap, 80 further inputs of a boundary fan-out cost the refusal the same under a 1 MiB and a 2 MiB path (within 1 KiB an input). The longest among the tracked fixtures and `open-control-library` are an export of 398,030 bytes and a snapshot of 346,935 bytes, of another program, most of it the state of long windows. **Checked** by both CXF entry points through the shared build tail; **not re-checked** by `Engine::resume`, which builds the record again without this limit | `crates/oce-api/src/snapshot_fit.rs` | `OcError::Validate` carrying one `resource-limit-exceeded` error naming the length, the last refusal before the engine commits: after the label and canonical budgets, the validator's rules, the constructed-block, schedule and run-state refusals, semantic resolution and the projection. A receipt records the refusal at stage `Projection`, the stage the load is in: size refusals have no stage of their own (issue #817). **A model no durable snapshot can be taken of is refused in the same pass** (issue #817): any error other than too-large while counting (a block or connector with no authored identity, two blocks under one IRI, a connector in none of its owner's ports, a String connector, a stateful block with no registered state contract; no real load reaches the last, because a load builds only registry blocks and `oce-blocks` holds every registered stateful class to a contract, and it is tested through a test-only block that reports none) is `OcError::State` carrying `EngineStateError::IneligibleModel`, at stage `Projection`, the last refusal before the commit. The engine keeps its prior model. Only a hand-built model reaches it (measured, as in the canonical row) |
| String parameter values of one document | 8 MiB (8,388,608 bytes) over every parameter table, each entry counted whether or not entries share one allocation | `crates/oce-cxf/src/parameter_reads.rs` | `resource-limit-exceeded` diagnostic on the parameter whose value does not fit, before the value enters the table; an array mints none of its later elements |
| Constructed blocks, model-wide | 4,194,304 words (32 MiB) held by the blocks outside their state: tables, gain matrices, resolved port kinds; charged by every pass that constructs blocks, each to a budget of its own | `crates/oce-blocks/src/constructed.rs` | on a CXF load, the resolver's signature probes first: a `resource-limit-exceeded` diagnostic on the block that crosses, at the `Import` stage (`OcError::Cxf`), and no later block is constructed; on a graph that passes them, the validator's probes the same way at the `Validation` stage (`OcError::Validate`); then `OcError::Build { source: BuildError::ConstructedTooLarge { block, requested, limit } }` at instantiation, recorded as `resource-limit-exceeded`; `BlobError::ConstructedTooLarge` from the blob decoder |
| Run state, model-wide | 4,194,304 words (32 MiB) | `crates/oce-graph/src/lib.rs` | `OcError::Build { source: BuildError::StateTooLarge { block, requested, limit } }`, recorded as `resource-limit-exceeded`; `BlobError::StateTooLarge` from the blob decoder |
| Checked execution (host facade default; opt-in `CheckedExecutable` for blobs) | **About 2× the reference execution arenas**, plus warning storage: a second word arena (up to 64 MiB of words **together**), one extra `Value` per connector (24 B on the measured host, 16 B on firmware), and private gather and event-shadow buffers. At load and rebuild, sum one record per warning-capable instance plus UTF-8 source and message bytes, including the actual `Assert.message`; a `Line` with either limit on counts one record and 39 bytes. Over the 46 G36 goldens the maxima are 8 records and 412 text bytes, both set by `cooling_only_controller` (four `Assert` and four `Line` instances with a limit on; 668 B host / 604 B firmware), pinned by `crates/oce-api/tests/blob_goldens.rs`; the supply-fan blob needs 3 records and 368 bytes (464 B host / 440 B firmware: 32 B and 24 B per record, respectively). Issue #767 added a record for every `Line` with a limit on, in 13 of the goldens (the maxima were 4 records and 368 bytes before it), so a host whose arena only just fit an earlier build can now be refused at load with `CheckedLoadError::Reservation` (`OcError::CheckedLoad` through the facade). During a transactional checked reload the peak includes **old live + old candidate + new live + new candidate**, with both warning reservations alive until installation. | `crates/oce-graph/src/frame/candidate.rs`, `crates/oce-blocks/src/warning_budget.rs` | Typed reservation refusal before installation. Neither transaction buffer grows during a frame. Only a custom non-registry emitter can exceed the bound; `WarningStorage` then refuses without commit, with numeric faults taking precedence. |
| What `@context` expansion adds to one document | 8 MiB (8,388,608 bytes) over every expanded token, an expansion counted as its length less the token's | `crates/oce-cxf/src/expansion_budget.rs` | `resource-limit-exceeded` on the node the first token that does not fit is written on; nothing after it is read |

The default engine reserves about twice the state arena plus warning storage and pays for an
O(state) copy and numeric checks on each attempted frame
([benchmarks](benchmarks.md#checked-and-reference-execution)). The checked loader copies the live arrays into the reserved buffers, touching their
pages at load. The typed refusal reports an **allocator** failure. On an overcommitting host,
allocator success does not guarantee resident memory or prevent the OS from killing the process.

What each output of a facade-loaded model costs at most, given the budgets above (issues #811 and
#815). "Measured" figures come from the cost tests named; "computed" ones from the terms, not
run. The reader's own peak comes on top of every load figure (issues #808 and #847). The read
holds one copy of the document and builds each value once, with no buffered copy; three budgets
counted before the parse (the bounds rows above) hold what the parse builds, and what the
resolver builds is held to its own budgets. The terms, measured (debug, `allocation-counter`;
`cxf_node_cost.rs`, `cxf_value_content_cost.rs` and `cxf_written_array_cost.rs`):

| Term | At most | How it is known |
| --- | --- | --- |
| Nodes | 48,758,784 bytes while the node array grows to the node budget, 32,505,856 once read (66,060,288 and 44,040,192 before issue #875) | measured at the budget |
| Lists the DTO models | 83,886,080 bytes (room for 2.5 × 2^20 slots of 32 bytes, a value since issue #864 and a reference since issue #875): the largest while it is shrunk to its length, and the lists it is nested in with the room they grew to; 67,108,864 where no list is nested in a value's; 33,554,432 held once read | measured at the budget: 83,869,821 for nested value lists (`load_memory_bound.rs`), 67,127,732 for one value list (151,020,239 with 72-byte values) |
| Values held as plain JSON | their text, and 32 bytes a key no field models: 836,159 bytes for nested maps at the budget (41.0 MB before issue #875), about 2.6 MB held for 65,536 keys on one node and 9.0 MB while their list grows (computed from the per-key figures) | measured at the budget for nested maps; per value for the other shapes (`cxf_value_content_cost.rs`) |
| The rest of what a node writes (its boxed values and terms, its strings) | about 4 bytes a byte of document at most: a boxed term is 56 bytes for at least the 15 bytes of `"S231:unit":"",` (3.7 a byte; 72 bytes, 4.8 a byte, before issue #875), a boxed value 32 bytes for at least the 13 bytes of `"S231:min":0,` (2.5 a byte; 72 bytes, 5.5 a byte, before issue #864), a string its own bytes. A term written as an IRI node or a typed literal holds no map for keys it does not write, so it costs what a bare string of equal total text length does; it kept an empty map node of 632 bytes for each until the review of GitHub #861 | computed; measured before #863 with equal 28-byte payloads for the three term shapes, 1,737 to 1,747 bytes a node each (2,311 to 2,322 before issue #875; 4,200 to 4,216 with the map node kept) |
| Written array parameters (at most 2^20 elements) | Each parameter row holds 40 bytes plus its name (`Arc<str>`: 16 bytes and the text). Resolution indexes names in 4-byte slots, at most half full. Binding cells are allocated in pages of 64 on first access. The 32-byte list slots are released in pages of 1,024 as the last read proceeds. | `cxf_written_array_cost.rs` measures 1×/2×/4× growth including a scalar after a full table and repeated listings; full-size probes below. |

**Observed reader and facade peaks for selected inputs up to 8 MiB (issue #886).** The
owner's target for a peak is 200,000,000 bytes (issue #864). It stands, and it is not met: later
searches saw [higher peaks](#the-most-a-read-and-a-load-may-cost). The cases measured here now
stay under it. Each probe measured one `import_cxf` and one `Engine::load_cxf` separately in debug on macOS arm64, counting peak
live requested heap bytes on the calling thread, excluding input creation and `Engine::new`.
The load column includes the read. A refusal still costs the host its peak. The large probes
are measured separately from the regression suite. The table shows selected cases from
91 paired measurements. They are no upper bound for other documents; [the section below](#the-most-a-read-and-a-load-may-cost) has one.
The before column is the reader on `9bb832dc`, using the same inputs. Before this change,
load peaked at the same value as import for every row below except the plain 1022 × 1022
gain, whose load already peaked at 160,816,898 bytes.

| Document (`MatrixGain.K` written as zeros) | Before: read | Read | Load |
| --- | ---: | ---: | ---: |
| 991 × 991, 12,000 `Constant` blocks, an extra block broadcasting 65,536 elements under a 115-byte IRI, 65,535 extra keys on one node, filler to 8 MiB (60,390 nodes) | 185,540,196 | 151,492,408 | 170,987,419 |
| Same mix, maps nested 100 deep instead of keys | 184,208,544 | 150,160,756 | 170,987,419 |
| Same mix, 65,535 `@context` prefixes instead of keys | 181,540,880 | 147,493,092 | 170,987,419 |
| First mix with one scalar following `K`, then `K` listed again | 428,718,245 | 175,102,163 | 175,102,163 |
| 1012 × 1012, 12,000 blocks, keys and filler, no broadcast | 183,543,735 | 150,771,331 | 165,072,570 |
| Same, one scalar following `K` | 265,473,525 | 175,390,153 | 175,390,153 |
| 1022 × 1022 alone (1,044,484 elements) | 126,066,825 | 92,643,541 | 160,816,898 |
| Same, `K` listed twice | 301,140,373 | 92,643,945 | 92,643,945 |
| 1022 × 1022, keys and filler | 180,074,418 | 146,651,134 | 160,816,898 |
| Same, 65,535 prefixes instead of keys | 179,468,045 | 146,044,761 | 160,816,898 |

All rows except the repeats pass import. The repeated listings cross the element budget on
their second reservation. The other rows fail later in the facade (for example, the plain
1022 × 1022 gain crosses the 4 MiB canonical encoding limit). Filler nodes carry three terms
and up to four values as space permits. The prefix table lives only through expansion: beside
a 128 × 128 gain, 65,535 prefixes read at 13,440,168 bytes versus 6,397,671 for identical keys
and strings on one node. In the large mixed documents the table has dropped by the peak and
the longer prefix definitions leave less space for filler. An IRI-spelled label on the plain
1022 × 1022 array adds one byte to its read peak. The rewrite reads only the aliased value
(issues #875 and #890). Spelling `S231:value` itself by IRI on that array instead crosses the
plain-JSON budget before parsing, because admission counts the key as written.

The earlier search missed a scalar following a full array table and an array listed again
after that scalar. Previously the scalar could double the live table allocation while the
old buffer was still held. Now the resolver appends overflow rows in pages and drops each
leaf's sibling index and binding cells when that leaf finishes. It assembles paged tables
into contiguous storage after all leaves finish, so the copy does not overlap positional
caches held for later owners. Repeated expressions are cached by position, with each owner
charged its own fuel. After a positional reservation, if the remaining element or minted
budget cannot cover a repeat, the reader releases the pages as it goes and drops any unread
tail on a string-budget refusal. It keeps the length for later diagnostics.

**Repeated lists of expressions.** Six additional probes split numeric zeros or `"0"`
expressions across 4, 8 or 15 lists of 65,536. Fifteen more probes varied the owners and
filler. In the two-owner cases, one leaf listed every array before the next leaf listed
them in the same order. The single-owner controls listed the same sequence twice.
Mixed cases added 9,500 `Constant` blocks for 15 lists or 9,000 for 16, 65,000 extra keys
and filler up to 8 MiB. Where indicated, another leaf first broadcast 65,536 elements.
The following peaks were identical for import and facade load, both refused during import.

| Lists of `"0"` expressions | Two owners, no filler | Two owners, mixed | Two owners, mixed + broadcast | One owner, mixed | One owner, mixed + broadcast |
| --- | ---: | ---: | ---: | ---: | ---: |
| 15 × 65,536 | 153,408,825 | 189,298,976 | 144,624,668 | 189,364,604 | 144,624,581 |
| 16 × 64,000 | 154,378,085 | 189,779,681 | 141,581,479 | 189,780,149 | 141,581,392 |

With 16 × 65,536 values, the references alone pushed the combined list count past 2^20.
All five such probes stopped before parsing (576 bytes), so they did not exercise table
assembly. Reducing the lists to 64,000 values let the resolver reach the element budget.
Across the 112 cases measured, the highest observed peak on either path was 189,780,149
bytes. The input limits do not guarantee a 200 MB heap bound: they guarantee [the bounds below](#the-most-a-read-and-a-load-may-cost).

| Output | Worst case for a model that loads | How it is known |
| --- | --- | --- |
| Load peak | The larger of the import peak and the subsequent work on the returned model; no reference to an identity costs a copy of it | At most 2,003,279,124 bytes for every document, argued from the budgets; `load_memory_bound.rs` holds the terms and the heaviest documents found to it ([the bound and its terms](#the-most-a-read-and-a-load-may-cost)). [What the nodes of a document cost](#what-the-nodes-of-a-document-cost) has more examples with a tested ceiling; the paired probes above are lower. The facade can exceed the read even on success: a 128 × 128 gain loaded at 8,002,557 bytes. A load into an engine that holds a program comes on top of what that program holds, until it replaces it: at most 2,572,655,892 bytes in all. `cxf_node_cost.rs`, `cxf_value_content_cost.rs`, `cxf_written_array_cost.rs` and `connection_endpoint_cost.rs` hold the individual costs. |
| Held model (`LoadedModel` and the engine) | each identity once per allocation; labels at most 3 × 8 MiB (the projection's points and both inventories); constructed blocks 32 MiB; run state 32 MiB, and 32 MiB more for the second arena of checked execution, the default; parameters as the parameter rows above bound them; and a record for each block, connector and connection. The reader's nodes are not held: the read drops its document before it returns | computed from the budgets: the engine holds at most 569,376,768 bytes without the `LoadedModel` ([its terms](#the-most-a-read-and-a-load-may-cost)); the two arenas (`run_state_cost.rs`) and 0.00 copies per reference measured |
| Content id and blob id: memory | the records, a fixed size each; no encoding is held | 0.00 copies per reference measured |
| Content id: time | hashing at most 4 MiB, about 8 ms (from the measured 1.84 s per GB), and sorting the records | computed |
| Canonical bytes (`canonical_content_bytes`) | 4 MiB, plus the records | the budget |
| Blob (`compile_blob`) | the id above; bytes holding each boundary path once, each block's parameters and each connection as two indices; the decode check is held to the constructed and run-state budgets (a second set and its state beside the engine's, for the call: the table of calls below) | computed; flat per reference, measured |
| State snapshot | the length `Engine::state_snapshot_len` gives, at most 64 MiB by construction at load (the row above on both lengths) and after any frame or edit. No copy of an identity: 0.00 per reference, in the bytes and at the peak. `write_snapshot` into a kept buffer allocates nothing. The call holds the state words twice, and a restore once or twice: the table of calls below | the check, and its equality with the written bytes, measured (`snapshot_fit_tests.rs`); copies measured (`connection_endpoint_cost.rs`), allocations measured (`memory_observations.rs`) |
| Checkpoint | the connector values (24 bytes each on a 64-bit target) and the state words, up to 32 MiB; the program record is the engine's. A restore holds them once or twice more: the table of calls below. No copy of an identity: 0.00 per reference | measured (`connection_endpoint_cost.rs`, `memory_observations.rs`) |
| Program record | an identity, 4 bytes for each connector and one name, the model id; once for each load and once more for each engine resumed with edits: 0.00 copies of an identity per reference | measured (`connection_endpoint_cost.rs`: the load's peak and what the engine holds) |
| Program manifest (`Engine::program_manifest`) | at most 64 MiB; only a host's later edit that lengthens a `String` parameter can push it past, and that export is refused (`SnapshotTooLarge`). It spells a block's identity in every connector key that names the block. Peak at most 4 times the bytes per reference, 3 measured; the host's `ProgramManifest` keeps the bytes and what was decoded from them | ratio measured (`connection_endpoint_cost.rs`) |
| Topology (`Engine::topology`) | **a pointer for each reference.** Every identity and label in a `Topology` is the model's shared `Arc<str>` (issue #814), so a call costs a fixed size for each block, port, wire, boundary target and parameter whatever the identities' length: 0.00 copies of a long identity per further reference at the peak and in every byte requested, for a fan-out, a fan-in, both ends long, a boundary input fanned out, boundary outputs and a boundary input passed through. Before, the call copied the identity once per reference (a fan-out, both ends long, boundary outputs) or twice (a boundary input fanned out, a pass-through), and a wire's long source-port path was counted by no budget (about 100 GB at the admission limits, computed). The synthetic `b<id>` and `conn#<id>` names, spelled per entry, are for a block or connector with no identity, which a load refuses (issue #817), so no loaded model shows one | measured per reference (`connection_endpoint_cost.rs`) |
| `LoadedModel` serialised (a host's serde_json of `LoadedModel.model`) | **no bound.** The JSON spells every key where it is written: the same long source-port IRI costs 1.00 copy per wire through each `ConnectionDto.from_point` (2.00 with both ends long; 0.00 for a boundary input's targets and boundary outputs), counted by neither the canonical budget nor the snapshot-fit check, and a deserialised copy gets an allocation per key. Sharing cannot remove it: the copies are the format's bytes, which stay as they are. **Computed, not run:** about 100 GB at the admission limits, from a short-named `Constant` whose long-IRI output drives many blocks. The held model shares the key (0.00 copies per wire). A host that serialises the projection should bound what it writes, or not serialise a model from an untrusted document | measured per reference (`connection_endpoint_cost.rs`); worst case computed |
| Owned connector inventory (`Engine::io().to_vec()`) | each inventory point's path once (a boundary input's targets share one point), so at most the document's spelled paths (8 MiB written, 8 MiB more through `@context`), plus labels at most 8 MiB | computed |
| Export | the export row above, plus labels at most 8 MiB written once more | computed |

Still unbounded for a model that loads: a serialised `LoadedModel`, for a long source-port IRI
referenced by many wires (its format spells the key once per wire; issue #814 shares everything
held, which removes the `Engine::topology()` term). What the reader's parse holds is held to
the node, list and plain-JSON value budgets, counted before it (issues #808 and #847).

The constructed and run-state budgets each bound one set of blocks and one arena of state words, 32 MiB
each. Checked execution, the default, holds a second arena beside the live one, and Reference execution
does not. So a loaded program holds up to 32 MiB of constructed words and 64 MiB of state words, or 32 MiB
of state words in Reference execution.

Many calls need arenas of their own while the program keeps the ones it holds. For a model that fills the
run-state budget, "adds" is the most state words a call holds above what the engine held before it, and
"in all" is that with the arenas of the program:

| Call | Checked: adds | in all | Reference: adds | in all |
| --- | ---: | ---: | ---: | ---: |
| a load into an engine that holds no program | 64 MiB | 64 MiB | 32 MiB | 32 MiB |
| a load over a program | 64 MiB | 128 MiB | 32 MiB | 64 MiB |
| `compile_blob` | 32 MiB | 96 MiB | 32 MiB | 64 MiB |
| `resume` without an edit | 0 MiB | 64 MiB | 0 MiB | 32 MiB |
| `resume` with an edit | 64 MiB | 128 MiB | 32 MiB | 64 MiB |
| `restore_state` of a state from before the first frame | 64 MiB | 128 MiB | 64 MiB | 96 MiB |
| `restore_checkpoint` of a state from before the first frame | 64 MiB | 128 MiB | 64 MiB | 96 MiB |
| a frame | 0 MiB | 64 MiB | 0 MiB | 32 MiB |
| `checkpoint` | 32 MiB | 96 MiB | 32 MiB | 64 MiB |
| `restore_checkpoint` of a later state | 32 MiB | 96 MiB | 32 MiB | 64 MiB |
| `state_snapshot` | 64 MiB | 128 MiB | 64 MiB | 96 MiB |
| `restore_state` of a later state | 32 MiB | 96 MiB | 32 MiB | 64 MiB |

`run_state_cost.rs` holds each line, to within 256 KiB. A captured checkpoint or snapshot keeps its state
words, up to 32 MiB, for as long as the host has it. So a host that restores a state from before the first
frame and still has the snapshot in hand reaches 160 MiB of state words in checked execution.

Three of these calls also build a second set of blocks while the engine's own is alive: a load over a
program, `Engine::resume` with an edit, and `Engine::compile_blob`, which decodes the bytes it has just
encoded to check them. Count 64 MiB of constructed words for them, and 32 MiB more for one block under
construction (`oce_blocks::MAX_CONSTRUCTION_PEAK_BYTES`), as [the decoder's bound](compiled-schedule-blob.md#trust-model)
does. These are bounds from the budgets, not measurements of the calls (issue #722).

A load into an empty engine holds one set: its resolver and validator probes each construct one block
at a time and drop it, and only instantiation keeps what it builds.

Composite nesting and boundary traversal are different walks and have separate limits. Boundary
traversal is iterative, so an accepted path does not consume one call-stack frame per hop. Its work
budgets also bound shallow fan-out and repeated long IRIs that a depth limit alone would miss.
Direct leaf wiring is outside those budgets. Below the limits the walk keeps target order and
duplicate paths intact for single-assignment validation.

The elements a document mints, rather than writes out, have a budget of their own (issue #756):
65,536 a document. A broadcast (`k[n]` with the value `[v]`) and an array expression (`fill(v, n)`)
make `n` elements from one value written once, and a further listing of an array node makes all its
elements again, so the element budget alone admitted `q[1048576]` broadcasting `1.5`, a 5.6 KB
document the reader expanded at about 339 bytes an element (a 355 MB peak), and a written `q[1024]`
listed a thousand times. Every element of a broadcast, of an array expression of any kind and of a
further listing of a node is counted, before the value is read: the reader refuses the issue's document
at a peak of 127 KB. A document may therefore hold at most 65,536 elements written as array
expressions, brace literals included, or made by listing an array node
again: one brace literal holds at most 4,095 elements, and 17 brace literals of 4,000 elements are
refused, where the same values written as JSON lists read. Large arrays belong in JSON lists, whose
first listing writes each element out and keeps the element budget alone. The paths of minted
elements have a budget too, 8 MiB, so the cost at both budgets does not grow with the instance IRI:
a broadcast of 65,536 under a 1,005-byte IRI, a 12 KB document whose paths take 66 MB, is refused at
a peak of 152 KB, where it would have read at about 142 MB. A parameter either minted budget refuses
reserves nothing, so a later parameter may still fit the remaining element budget.
The document is refused even if that later parameter fits; its diagnostics can differ.

Which listing of a written array node is its first, the one that writes, follows `containsBlock`
order, and each further listing's minted paths are spelled under the IRI of the instance that lists
it. So when a node's owners have IRIs of different lengths, a document's outcome can depend on that
order: a written `q[8322]` listed by `urn:c0` and then by an instance with a 1,005-byte IRI is
refused (8,420,757 bytes of minted paths, at a peak of 4.7 MB), and listed in the other order reads
(107,079 bytes, at 21.7 MB). The outcome is deterministic, and no bound escapes it: the long first
listing is charged to the 64 MiB path budget, as a separate node's would be. A leaf listing one
array node twice is still refused as `duplicate-parameter` by the validator, after the reader has
read it, and no other error about the values of that array is listed. At the minted budget the refusal
comes after a reader peak of about 19.5 MB (25.7 MB for the facade load). No tracked or `open-control-library` model mints more than 12 elements or about 1.1 KB
of paths (the vendored `ReliefFanGroup` translation, refused for other reasons), none lists a
written array twice, and none that loads mints one.

The per-PR reader test (`oce-api` `cxf_written_array_cost.rs`, issue #804) counts 1,048,576
array elements in the resolved parameter table: 983,040 written out and 65,536 from a broadcast.
The mix leaves room for references under the separate parsed-list limit. The read peaked at
109.1 MB; one more written element was refused at 65.0 MB. These are reader measurements,
not successful facade loads. The earlier 640 MB estimate was for an older reader and an
all-written payload. Separate tests still check reservation before a list-length refusal
(`oce-cxf` `resolve_load_bounds.rs`, `oce-api` `hostile_load_bounds.rs`).

An array parameter `k[n]` of an instance `c` is minted as `n` scalar parameters named `k_1` to
`k_n`, and `Engine::params()` keys each by its path, `c.k_1` to `c.k_n`, with `c` the instance's
full IRI. So an array's paths take `n` times the lengths of `c` and `k` while the document writes
them a few times (issue #710). The paths of one document are counted, as `params()` spells them,
before any name is built, and held to 64 MiB. What that admits for one array: the whole element
budget, `k[1048576]`, only while the instance IRI and the base name take at most 56 bytes
together; 933,610 elements under 64 bytes of the two, and 494,264 under 128. Real instance IRIs
are often longer than 56 bytes (the corpus's parameter paths run to 137 bytes), so for a
million-element array this budget, not the element budget, is the one that binds. No tracked or
`open-control-library` model holds more than 12,217 bytes of parameter paths in all.

The budget counts the bytes of the full paths, not the storage allocated for them. The facade
shares the instance IRI and spells out paths on iteration. The earlier 138.7 and 147.7 MB peaks
were for fixtures with undeclared parameters that the facade now refuses. With two declared
`MatrixGain.K` arrays, a written 196 × 196 matrix under a 1,738-byte instance IRI and one
more element under a shorter IRI, the paths total exactly 64 MiB. `Engine::load_cxf` and
`Engine::content_id` with the returned projection still live peaked at 24.1 MB; lengthening
the second IRI by one byte triggered an import refusal at 6.4 MB (`oce-api` `cxf_load_edges.rs`,
issue #776). These peaks exclude fixture construction and the separate iteration that counts
the paths. A broadcast filling 64 MiB would cross the smaller minted-path budget.

The two budgets bound how many elements an array mints and the bytes of their names and paths.
Their values are bounded by two rules of their own (issue #736). The one value of a broadcast array
(`q[n]` with the value `[v]`) is grounded once and every element shares it, and so is every value
of a parameter node an instance lists more than once; before, each element and each listing
grounded it again, a string value a copy of its own each time, so `q[4096]` with a 60 KB string, a
67 KB document, loaded at 506 MB. Grounding once is also evaluating once: a broadcast or repeated
value is charged against the document's evaluation budget (2^26 work units) once, where it was
charged once per read, so a document refused before for the cost of evaluating the same value
again can now load; the same values written out once per element are charged each, as before.
And the string values of every parameter table of a document are held to 8 MiB, each entry
counted, shared or not: a value shared by many entries is still
written out once per entry by every consumer of the table, the content id's canonical bytes, the
loaded model's projection and a compiled blob among them. So `q[4096]` with a 60 KB string is
refused at its 137th element. No tracked or `open-control-library` model holds more than
176 bytes of string parameters.

The 8 MiB limit is the reader's. The facade also caps the **whole canonical encoding** at
4 MiB, so a model with 8 MiB of declared messages cannot load. In `cxf_load_edges.rs`, 256
`Utilities.Assert.message` entries of 32 KiB each pass the reader but require 8,407,376
canonical bytes. The facade refused them at a peak of 1.2 MB. One more message byte was
refused by the reader instead, also at 1.2 MB. With 127 messages totaling 4,185,082 bytes
and 9,222 other encoded bytes, the model loaded at exactly 4,194,304 canonical bytes.
Load and content hashing with the projection live peaked at 13.0 MB; one more byte triggered
the canonical refusal at 0.92 MB (issue #776).

A value that many owners read is grounded once for the document (issue #749). A parameter node
that many leaves list was grounded again by each, and so was a declaration many composites list,
in lowering and again in the guard scope of each composite with a conditional child: each
grounding lexed the value's text and built its result anew, so 1,024 leaves listing one 60 KB
string, a 702 KB document, requested 1.31 GB before the string budget refused them. Now the value
of a node two owners or more list, written as an expression or a typed literal, is grounded once in
each pass when its grounding looks up no name, and every owner shares the result (and the parse
that orders a composite's declarations); 1,024 such leaves request what reading their own nodes
costs, 26.5 KB a leaf, and the value a fixed number of times. This is exact: a grounding that
looks no name up gives the same value under every scope. Each owner taking a shared result
pays its evaluation cost. If that no longer fits, the owner tries a fresh grounding.
What the document keeps for its owners is
built from the values' own text, and an array evaluation is kept only at the element count the
element budget charged. A value that reads a name (`k + 1`) is still grounded under each owner's
scope, since each may give it a different value.

Since issue #798 every actual expression parse first draws one unit per UTF-8 source byte
from the same 2^26-unit document budget (`oce_cxf::MAX_DOCUMENT_EVAL_FUEL`). This includes
failed parses, fresh groundings after a failed replay, declaration dependency discovery,
guards before normalization, symbolic dimension terms and attribute bounds. A cache hit
pays no parse cost, so separate copies can be refused where one shared node fits. A
source charge that does not fit refuses before lexing and spends nothing. This bounds
expression source admitted for parsing to **64 MiB cumulative per import**, less any
evaluation work. This is not a limit on distinct text: dependency discovery and
grounding can parse the same bytes separately, and specialization, composite
lowering and leaf grounding each have their own caches.

The set of sibling names an array's minted names are checked against is built once per leaf
(issue #731); it was built again for each array parameter, so 2,000 empty arrays on one leaf, a
415 KB document, took 1.6 s and requested 293 MB, where every further array now costs what reading
its node costs (7.3 KB).

### The most a read and a load may cost

This is the most that any document of at most 8 MiB may cost, in heap bytes requested during the call, on a
64-bit target:

| Call | Checked execution, bytes | Reference execution, bytes |
| --- | ---: | ---: |
| a read, `oce_cxf::import_cxf` | 2,003,279,124 | 2,003,279,124 |
| a load into an engine that holds no program, with its read | 2,003,279,124 | 2,003,279,124 |
| what the engine holds once a load has returned | 569,376,768 | 535,822,336 |
| a load over a program, with what that program holds | 2,572,655,892 | 2,539,101,460 |

`Engine::load_cxf` refuses a longer document before it reads it. `oce_cxf::import_cxf` has no limit on the
length. A host that calls it directly must check the length first (`oce_api::MAX_CXF_BYTES`), or these
bounds do not hold: a document of 60 MiB cost 3.5 GB.

**These bounds are argued, not measured.** Each is a sum of terms, and each term is a budget times the
most that one unit of it can cost, from the size of the records the code keeps and from how they grow.
`load_memory_bound.rs` computes the terms from the budgets, so it fails when a budget moves. It also fails
when one of the documents below costs more than the terms that the document fills. That does not prove the
argument: a change that costs more only in a document that nobody has built can pass. The heaviest documents
found reach 75% of the bound of a read and 73% of the bound of a load over a program.

The owner's target of 200 MB for a peak (issue #864) is not met. A document of less than 1 KiB that loads
costs more than twice that.

| Term of a read | Bytes | What it counts |
| --- | ---: | --- |
| expression | 855,736,320 | the arrays of the one expression under evaluation, 24 bytes a value: twice its fuel of 2^24 elements, because a comprehension takes room for its results before it is charged for them; 2 × 2^20 more for an array allocated before its charge and one copied; and 4,096 single values |
| records | 813,694,976 | 97 bytes for each byte of an 8 MiB document. The costliest record a byte is a connection of 14 bytes from a root input to a root output, which can cost 1,353 |
| findings | 94,248,212 | 8 MiB of diagnostic text, and 348 bytes for each of at most 246,723 diagnostics |
| boundary fan-out | 88,670,208 | 1,353 bytes for each of the 65,536 pairs that a nested boundary may make |
| element names | 75,431,936 | 64 MiB for the elements that a document writes, and 127 bytes for each of the 65,536 that it may have made |
| identifiers under a prefix | 41,943,040 | five copies of the 8 MiB that a `@context` may add |
| instance paths | 25,165,824 | three copies of 8 MiB |
| string parameters | 8,388,608 | one copy of 8 MiB |

A load evaluates no expression after its read. What it then holds, with the model, the warnings and the
receipt of `Engine::load_cxf_with_receipt`, is at most 1,975,310,661 bytes until it has checked the length of
the model's canonical encoding, and at most 1,907,228,165 from there on, in either execution mode. Both are
less than the read may cost. So the bound of a read is also the bound of a load.

| Term of a loaded program | Bytes | What it counts |
| --- | ---: | --- |
| records | 352,321,536 | 64 bytes for each byte of the canonical encoding, at most 4 MiB, and 1,280 for each of 65,536 nodes |
| names, labels and string parameters | 100,663,296 | twelve copies of 8 MiB |
| state words | 67,108,864, or 33,554,432 in Reference execution | 2^22 words of 8 bytes, twice in Checked execution |
| constructed words | 33,554,432 | 2^22 words of 8 bytes |
| declared attributes | 15,728,640 | 240 bytes for each of 65,536 |

**What the bounds leave out.** What the allocator adds to each request, and the thread's stack. What the host
holds itself: the document's bytes, the `LoadedModel` of an earlier load, and a snapshot of at most 64 MiB.
Nothing was measured on a 32-bit target.

**The heaviest documents found.** Each is built in `load_memory_bound/documents.rs`, but for the list of
diagnostics, and a test holds it to the ceiling in its line. Another search may find heavier ones, within the bound.

| Document | Outcome | Cost | At most, bytes | Measured, bytes |
| --- | --- | --- | ---: | ---: |
| one parameter that nests 16 arrays of 2^20 elements as subscripts, less than 1 KiB | loads | the read | 404,000,000 | 402,660,033 |
| one parameter that nests 16 comprehensions, less than 1 KiB | refused | the read | 834,000,000 | 830,458,198 |
| 535,000 references to identifiers without a node, on one typed input of a nested composite | refused | the read | 516,000,000 | 511,938,968 |
| 245 root inputs, each connected to 2,400 root outputs | refused | the read | 645,000,000 | 640,864,309 |
| an array of 140,000 elements whose parameter has a name of 455 characters | refused | the read | 75,000,000 | 74,000,884 |
| 120 references under a prefix of 65,500 characters | refused | the read | 24,000,000 | 23,741,652 |
| 254 root inputs that drive one nested input, which drives as many root outputs | refused | the read | 46,000,000 | 45,644,981 |
| 34 `CalendarTime` blocks under a prefix of 40,000 characters | loads | the read | 44,000,000 | 43,656,095 |
| the same | loads | the load | 52,500,000 | 51,976,754 |
| the same | loads | held by the engine | 26,300,000 | 25,998,008 |
| 1,024 lists of 1,021 `"0"`, which one block lists twice, beside nodes with boxed terms, 8 MiB in all | refused | the read | 240,500,000 | 238,773,513 |
| the same with 50 characters more in the name of each list | refused | the read | 291,000,000 | 288,986,793 |
| 246,723 diagnostics of 34 bytes of text, without a document | listed | the list | 29,500,000 | 29,229,111 |
| lists nested in each other, each just past a doubling | parsed | the parse | 83,886,080 | 83,869,821 |
| the comprehensions, the array, the prefix and the nested input above, and 231 root inputs connected to 2,400 root outputs, each with a `min` that is no number | refused | the read | 1,504,000,000 | 1,497,377,970 |
| 44,500 `CalendarTime` blocks, a `TriggeredMovingMean` with a window of 4,194,300, 195 inputs with a label of 42,000 bytes, a `RealScalarReplicator` of 20,434 `AnalogOutput`s under a prefix of 130 characters, and a root input passed through to a root output | loads | the load | 678,000,000 | 675,342,400 |
| the same | loads | the load in Reference execution | 631,000,000 | 628,560,904 |
| the same | loads | held by the engine | 381,000,000 | 378,918,152 |
| the same | loads | held by the engine in Reference execution | 334,000,000 | 332,136,656 |
| the same | loads | held by the returned `LoadedModel` | 207,500,000 | 205,842,093 |
| the heaviest read above, over the program of the heaviest load above | refused | the load, with what the engine holds | 1,885,000,000 | 1,876,296,122 |

CI holds the ceilings on x86_64 and arm64 Linux for each pull request that changes the engine. The measured
figures are from arm64 Linux on 2026-12-30, the same in debug and release codegen.

**What to plan by.** Give the process that loads documents a memory limit of its own. Accept no
larger documents than your models need: `Engine::set_cxf_byte_limit` lowers the records term in proportion.
It does not lower the expression term, nor the run state, which one number sizes.

**Loading over a program.** The engine keeps its program until the next one is ready, so the two add up, also
when the load is refused. Set the memory limit of the process for both. Where memory is short, drop the engine
and load into a new one: the peak is then that of the load alone, and of a snapshot if the host holds one.
The host then has no program if the load is refused. To keep the state it must take a snapshot first and hold
it through the load: at most 64 MiB more.

### What the nodes of a document cost

A document lists at most 65,536 nodes, and what it costs depends on what else it holds. Each line of
the table is an example: a named document, what it costs, and the ceiling that a test in
`cxf_node_cost.rs` holds for that cost. These lines are examples and no maximum. The bound for every
document is in [the section above](#the-most-a-read-and-a-load-may-cost). A line says where its document is
refused; the others load. A refused document costs its peak all the same.

| Document | Nodes | Cost | At most, bytes | Measured, bytes |
| --- | --- | --- | ---: | ---: |
| `{}`, refused for its missing `@id` | 10,000, 20,000 and 40,000 | the read, for each node | 1,260 | 1,219 |
| only a relative `@id`, refused | 10,000, 20,000 and 40,000 | the read, for each node | 1,260 | 1,224 |
| a small model, and nodes with only an `@id` | 10,000, 20,000 and 40,000 | the read, for each node | 1,260 | 1,227 |
| `AddParameter` blocks of four nodes, in a chain | 5,003, 10,003 and 20,003 | the read, for each node | 1,520 | 1,486 |
| the same with a `unit`, `quantity`, `min` and `max` on each port | 5,003, 10,003 and 20,003 | the read, for each node | 1,690 | 1,653 |
| `{}`, refused for its missing `@id` | 16,385 and 32,769 | the read, for each node | 1,530 | 1,488 |
| only a relative `@id`, refused | 16,385 and 32,769 | the read, for each node | 1,530 | 1,494 |
| a small model, and nodes with only an `@id` | 16,385 and 32,769 | the read, for each node | 1,530 | 1,498 |
| `AddParameter` blocks of four nodes, in a chain | 8,195 and 32,771 | the read, for each node | 1,750 | 1,715 |
| the same with a `unit`, `quantity`, `min` and `max` on each port | 8,195 and 32,771 | the read, for each node | 1,910 | 1,879 |
| a small model, and nodes with only an `@id`, or with only a relative one, refused | 40,000 | the read, above its parse | 16,384 | 0 |
| a small model, and nodes with only an `@id` | 65,536 | the read | 49,807,360 | 49,078,541 |
| `{}`, refused for its missing `@id` | 65,536 | the read | 55,574,528 | 54,769,586 |
| each per-node line above, and the small model at the node budget | as in each line | the load, above its read | 65,536 | 0 |
| a small model, three empty terms, a `max` and a key no field models on each other node, and one `min` of 1,048,476 zeros | 65,536 | the read, and the load | 118,500,000 | 116,899,073 |
| 16 lists of 64,000 `"0"`, which one block lists twice, refused in the resolver | 65,536 | the read | 204,000,000 | 201,059,411 |
| a `TriggeredMovingMean` that fills the run state, a written 4 × 29,900 `MatrixGain` and 11,850 `AddParameter` blocks, their inputs driven by one output with long labels | 65,536 | the load | 276,000,000 | 273,078,282 |
| past the budget by one node with only an `@id`, or 8 MiB of `{}` | more than 65,536 | the refusal | 1,024 | 424 |
| 8 MiB of `{}` after one key that fills the rest, or one text under a key no field models, with an escape at each end | more than 65,536 | the refusal | 25,166,848 | 24,575,757 |
| 8 MiB of one key with an escape at each end, then a list of 1,048,577 in a `min` | 1 | the refusal | 19,500,000 | 18,874,080 |
| 8 MiB of one key with an escape at each end, then a list of 65,537 under a key no field models | 1 | the refusal | 25,166,848 | 24,772,341 |
| 8 MiB of `{}` after one number that fills the rest, under a key no field models | more than 65,536 | the refusal | 16,000,000 | 15,728,640 |
| 2,097,200 lists nested in each other as an `@id`, then `{}` | more than 65,536 | the refusal | 6,500,000 | 6,291,456 |

A cost is the peak of the heap bytes requested during the call, on a 64-bit target. A read is
`oce_cxf::import_cxf` and a load is `Engine::load_cxf`, which includes the read, into an engine that
holds no program. CI holds the ceilings on x86_64 and arm64 Linux for each pull request that changes
the engine. The measured figures are from arm64 Linux on 2026-12-30, the same in debug and release
codegen. Nothing was measured on a 32-bit target.

The cost of a node depends on where the count stands between two doublings of the reader's node array.
Just past a doubling the array has the most room for each node, so the table has counts of both kinds.

**What a refusal costs.** Three budgets are counted before the parse: the nodes, the elements of the
lists in modeled properties, and the values held as plain JSON. A document past one of these three is
refused before a node is built. That refusal costs one diagnostic, and the buffer that the count reads
with. The count fills that buffer in three cases: a key or a text with an escape (such as `\u0041`), a
number too long for 64 bits, and the nesting of a value it skips. The buffer grows by doubling, so such a
refusal can cost up to about three times the longest text, number or nesting run. Any later refusal costs
what the read or the load reached before it: the table has a document that the resolver refuses for its
own element budget, after a read of 201,059,411 bytes.

### A refusal list is a bounded answer

A diagnostic can name the same node in its
[displayed subject and message](#matching-a-cxf-reader-diagnostic-to-authored-text).
The CXF reader holds the refusal list or warnings of one load to 8 MiB of displayed text
(issue #695). What you can rely on:

- **The bound.** The messages and subjects of the listed diagnostics are at most 8,388,608
  bytes together. A subject is counted for every diagnostic that carries it, whether or not the
  diagnostics share one allocation of it, so the bound is what you pay when you copy, print,
  log or bind each diagnostic with its subject. `load_cxf_with_receipt`, which copies every
  record's subject, holds no more than the bound again for the import stage.
- **What that is in memory.** A returned list holds its text and one record for each
  diagnostic, with no spare capacity in a message. Record and allocation overhead do not
  count against the text budget. Where diagnostics share a subject, the list holds fewer
  text bytes than it charges.
- **Past the bound.** Diagnostics are listed in the order the reader raises them. The first one
  that does not fit ends the list: it and every later one are counted, never listed, even where
  a later one would have fit. The list then ends with one `resource-limit-exceeded` error with
  no subject. Its message starts with the count and names the first diagnostic left out, by its
  code and displayed subject (already bounded and escaped):
  ``385 more diagnostic(s) are not listed, the first of them `malformed-document` on
  `urn:long:xxx…`: a diagnostic list holds at most 8388608 bytes of message and subject text``.
  One diagnostic larger than the whole bound therefore leaves that error alone, and it still
  says what was refused and where. The diagnostics before it are in the reader's usual order.
- **Where the closing error is.** Last in `CxfError::Validation` and in
  `OcError::diagnostics()`. A receipt sorts its records by stage, subject, code and severity,
  and a record with no subject sorts before every record with one, so in
  `load_cxf_with_receipt` it is the first `Import` record.
- **It is always a refusal, for warnings too.** The closing error is an error whatever was
  left out, so a document that raises nothing but warnings is refused once they pass the
  bound: the bound is the one reason a document with no error of its own does not load. A load
  never succeeds with warnings missing. For example, a 512-byte ID and a 48-byte warning
  cost 560 bytes per unused input: 14,979 warnings fit, and the next one refuses the load.
- **A list within the bound is whole.** Every diagnostic the reader raises is listed. Authored
  fields are shortened only under the display rules above; the list drops or merges no finding.
  Every tracked document and every document of `open-control-library` is far inside the bound:
  the largest list among them is 196 diagnostics and 29,460 bytes, from a document of 201,721 bytes.
- **Work.** Where one node can raise a diagnostic per item of a list the document sets (its
  keys, its `@type` tokens, its references, its `hasInstance` members, its repeated children, a
  composite's repeated declarations, the elements of a broadcast array, a parameter it lists
  again, the operands of a conditional guard, the back-references that close a `containsBlock`
  cycle, the pass-through pairs onto one boundary output), a finding past the bound is counted
  and nothing is built for it (issue #711). A failed grounding the elements of one broadcast or
  the listings of one parameter share is one error, made once. The pass-through pairs onto one
  boundary output share one reading of its attributes, so a long `quantity` is held once
  however many pairs read it, and the reading's findings are raised again for each pair
  (issue #750). Other findings past the bound are
  built and dropped, so they cost their copying but hold nothing.

Each list charges the displayed message plus the displayed subject, after escaping. The charge
excludes diagnostic records, allocation overhead and the validator's temporary maps for sorting by
full identity. The maps retain handles to the original subjects rather than copying their text. The closing
error copies the first unlisted subject exactly as it would have been displayed, without a
second cut or escape. The bound covers what `oce-cxf` raises while it reads and, as a separate
list, what each validator pass raises (issue #726): attribute unification, validation, and a block's parameter checks
behind `class_ports`. A validator pass sorts the diagnostics it listed and puts the closing error
after them, so the error is last in `OcError::diagnostics()` there too; which diagnostics are
listed follows the order the rules raise them in, which is fixed. Warnings alone can refuse at
these stages as at the reader: a model whose unification warnings pass 8 MiB is refused. Each
list is held on its own, so the warnings of a load that succeeds are at most the reader's 8 MiB
and each validator pass's plus the semantic stage's. The semantic resolver currently raises
no findings. Its load boundary applies the same budget before copying warnings, and refuses
even a warning-only overflow on both load paths (issue #708).

Instantiation and schedule evidence is built only for a receipt. A constructed-block refusal
at instantiation or run-state refusal at scheduling records the block identity and requested
and maximum word counts while they fit. Otherwise the receipt reports one omission for that
stage; the typed build error retains the block and both counts.

Cycle evidence charges the full member identity and the
message (including the next identity) in cycle order. The first record that does not fit and
every later one count toward the subjectless closing error. Receipt sorting puts that error
before the retained members. The original build error still has the entire cycle on both paths;
the text budget covers the additional records, not the typed error. For instantiation,
schedule and semantic findings only the closing error uses a bounded, escaped excerpt of
the first omitted subject. An export's list is
held to the same bound (issue #753): each finding charges the displayed IRI, even when many
parameters, connectors or connections share a block with a long IRI. The deferral warnings
are in that list, so an export whose warnings pass the bound is refused, never returned with
warnings missing.

A rule that judges the elements of a shape one parameter sets does not raise a finding an
element. A `TimeTable` takes its shape from its largest `table_<row>_<col>`, so one parameter
`table_524288_2` declares 1,048,576 cells and binds one; the validator raised one
`parameter-out-of-range` a cell absent, 52 million diagnostics and 9.5 GB for 50 such blocks in
26 KB of CXF. It now raises one finding for the table, ``table `table` on block `…` is missing
1048575 required cells of its 524288x2 shape: table_1_1, table_1_2, table_2_1, table_2_2 and
1048571 more``, and finds the absent cells from the bound ones, so its work is the block's
parameters, not its shape. A table short one cell keeps its message, which names that cell. An
`ExtractSignal`'s omitted selectors out of range are one finding the same way, and a
`VectorFilter`'s omitted mask members are counted, not walked.

### Expansion adds a bounded amount to a document

A token read through a `@context` prefix is as long as the IRI the prefix binds: `p:T` under a
64 KiB binding is 64 KiB once expanded. The document sets that length and the number of tokens,
and pays three bytes for each, so nothing ties what the reader holds to the document's size
unless the reader counts it: 1,024 such tokens, a document of 78,157 bytes, loaded and held
202 MB (issue #709). What you can rely on:

- **The bound.** Expanding a document's tokens adds at most 8,388,608 bytes to it. An
  expansion is counted as its length less the length of the token as written, over every node
  `@id`, every reference (`hasInput`, `hasOutput`, `hasParameter`, `hasConstant`,
  `containsBlock`, `hasInstance`, `isConnectedTo`), every `@type` and `isOfDataType`, every
  `unit` and `displayUnit` IRI node, and every property key that ends in `hasUnit` and is read
  through the `@context`, by a prefix or as a term. So the identity and typing text the reader
  works on is at most the document's own plus 8 MiB.
- **What adds nothing.** A token written as an absolute IRI is not expanded. A token that
  expands to no more bytes than it is written in adds nothing. Reading a token (to classify it,
  to compare it with a namespace, to find it relative) copies nothing, reads none of the IRI the
  `@context` binds past a fixed number of bytes, and is not counted, so a property key, a
  relative reference or a token refused for its whitespace costs what the token costs through a
  binding of any length, never the binding again. The one reading that takes a whole expansion
  is the check of a `hasUnit` key above, which is why that key is counted.
- **Past the bound.** The first expansion that does not fit is not made. The document is
  refused with one `resource-limit-exceeded` error. Its subject is the displayed node ID, or the
  displayed token for a node's own `@id`. For a key, the reader displays the node ID as written,
  or `@graph[i]` where it has none: keys are read before any `@id` is expanded.
  Its message quotes the token under the 512-byte identifier limit, escapes it, and states the
  sizes: ``@type `p:T` expands to 65547 bytes through the document's @context, 65544 more than
  it is written in; expansion had added 8324709 bytes, and may add at most 8388608 to one
  document``. Nothing after that token is read, so the list holds that error and whatever was
  raised before it, in the reader's usual sorted order.
- **What that is in memory.** A refused document costs what it added before the refusal: the
  issue's document now peaks at 8.6 MB. A document within the bound costs no more than the same
  document with every token written out as an absolute IRI, which the reader always accepted:
  expansion makes the first into the second. That is a multiple of the bound, not the bound,
  because the loader keeps an identity in more than one place. Typing tokens that fill the
  bound exactly peak at 17.3 MB for 137 KB of document; node `@id`s and references that fill it
  peak at 30.6 MB (71.9 MB requested over the load) for 166 KB, 3.6 times the bound and the
  most measured. The bound removes the product of tokens and binding; it is not a memory limit
  for a load, which stays yours to set.
- **No real document is near it.** Over the 257 tracked documents that hold an `@graph` and the
  139 CXF documents of `open-control-library`, the most expansion adds to one document is
  66,275 bytes (the vendored `CXF-Core.jsonld`, 682,615 bytes), 126 times under the bound; the
  longest IRI any of them binds is 51 bytes, and expansion never adds more than 0.31 bytes for
  each byte of a document. A document at the 8 MiB admission limit would have to more than
  double under expansion to be refused.

The bound is on what expansion adds, not on the length of a binding: one long namespace IRI
read by a few tokens loads, as it did.

## Treat untrusted CXF as untrusted input

A CXF document is a program. Loading one from a source you do not control is running code you did
not write. If you must:

- Bound transport/buffering before handing bytes to the loader. Both `load_cxf` and
  `load_cxf_with_receipt` enforce `Engine::cxf_byte_limit()` before deserialization, defaulting to
  `MAX_CXF_BYTES` (8 MiB). `set_cxf_byte_limit` accepts `0..=MAX_CXF_BYTES`; a larger request
  returns `CxfByteLimitTooLarge` without changing configuration. Zero refuses nonempty input;
  empty input still fails normal JSON parsing. Policy persists across reload and is not snapshot state.
- Load in a process or thread whose loss you can absorb when your threat model requires isolation.
- Never load an untrusted document in the same process that is actively commanding equipment.

The byte cap does not bound peak memory, CPU time, expansion, or total graph complexity. It is not
a sandbox, cancellation/deadline guarantee, or evidence that every below-cap document is safe.
Below the cap the pipeline refuses the known amplification shapes with typed diagnostics (issue
#365): a `containsBlock` child reached twice (`shared-instance`), array parameters past a
1,048,576-element per-document budget or past 64 MiB of element paths (issue #710), array
elements minted (broadcasts, array expressions and further listings of an array node) past 65,536
a document or past 8 MiB of their paths (issue #756), string
parameter values past 8 MiB, each table entry counted (issue #736), run state past 4,194,304
words, since issue #700
what the constructed blocks hold outside their state (tables, gain matrices, resolved port kinds)
past 4,194,304 words (since issue #722 the resolver's and the validator's signature probes are
charged too, so a refused document costs work bounded by the budget, not by its block count), and
since issue #709 `@context` expansion that adds more than 8 MiB to a
document, since issue #808 a `@graph` of more than 65,536 nodes and since issue #847 lists of
more than 1,048,576 elements in modeled properties or more than 65,536 values held as plain JSON,
all three counted before the document is parsed (each `resource-limit-exceeded`), and binding
evaluation past 2^24 deterministic work units per expression or parsing and evaluation
past 2^26 per document (`grounding-failed`, or the guard or dimension diagnostic at those
sites). Those limits bound growth, not absolute footprint — a maximal admissible
document can still require substantial memory even when refused. The observed peaks above
do not establish a maximum (issue #886), so isolation stays your obligation.
Receipt admission refusals use the `Import` stage. The `OcError` carries byte counts, with no
input content, source error or structured diagnostics. `OperationFailure` exposes that error
through its normal source chain.

## Load replacement leaves no external effect

Ordinary returned load failures preserve the prior **in-memory executable/run image**: model and
identity, blocks/schedule, state words and connector/output values, IO/parameters,
mode/dirty flags, prior time, semantic warnings, loaded state and
durable-restore readiness. Successful reload replaces model-bound caches and state, resets time and
parameter lifecycle, and opens the fresh durable-restore window. Refresh all model-local/ephemeral
references after success; admission policy persists and accepted-frame sequence does not reset.

Load calls no storage port, so a refused load has no external effect to compensate: the engine
either commits the new model and returns a `LoadedModel`, or returns an error and keeps the prior
image. If your host persists the `LoadedModel`, it does so after the engine has committed, and the
ordering, transaction and compensation of that write are yours. Panic, process death, allocation
failure, and concurrent host effects are outside the ordinary returned-error guarantee.

`reload_tests` compares the complete owned image for fresh, advanced and halted/dirty runs across
real import, unification, validation and schedule refusals; the private build tail covers
instantiation and projection. Semantics currently returns metadata without a refusal path; no
injected failures are claimed for that stage.

The structural ingest paths above are bounded and return typed diagnostics rather than panicking.
`../TESTING.md` requires new ingest code to assert the specific `DiagCode` or error variant rather
than "an error occurred."

The `oce-api` tests cited on this page run per PR on x86_64 and arm64 in debug and
release codegen (`bash .agents/gate.sh determinism` reproduces both on one host), and those of
`oce-cxf` on x86_64 in debug codegen. The full workspace and doctests still wait for the
nightly release gate. See
[`ci-and-the-gate.md`](ci-and-the-gate.md) for the exact split.
