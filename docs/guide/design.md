# Engine and host

Consider a stale outdoor temperature. It can be a finite number, in range
and in the right units, yet still be wrong for this minute. Only the host
knows when the sensor was read. That distinction shapes the entire loop.

## Build once

The loader resolves a supported CXF document into blocks and connections,
checks it and builds a schedule. Think of the schedule as an order of work,
not a timer. In the [economizer](sequence.md), subtraction
must produce a difference before the switch can use it.
The host sets the cadence. If a hold expires between calls, the next
frame is the first opportunity to observe it. Choose a grid that captures
the transitions you need. See the [execution profile](../execution-profile.md)
for one transition per tick and the limits of same-time evaluation.

Semantic metadata can help an application map points at load time. It doesn’t
participate in the tick: a Brick annotation on an enable signal neither finds
a device nor writes to it. Read the [architecture chapter](../architecture.md)
for the metadata boundary and core crate map.

## Advance one frame

1. **Host → observations.** Choose model time, align readings, convert units,
   check quality and bind names. Model time is in seconds and never goes back,
   except to a checkpoint that you restore. If a sample is stale, apply an
   explicit site policy before assembling the frame. The engine won’t read a
   database for it.
2. **Engine → result.** Prepare the complete set, then execute synchronously.
   A missing required value refuses preparation without advancing time.
   A successful tick can change state even at the same model time.
3. **Result → host.** Record diagnostics and the output together. Apply
   interlocks and authorization before acting. If delivery fails, distinguish
   retrying delivery from running the model a second time.

## Preserve the history that matters

Suppose the difference settles at 0.5 K. A switch previously on can still be
on; one previously off can still be off. Comparing the last reading alone
won’t reproduce that decision. For a repeatable comparison, keep the model,
engine version, execution mode, starting state and ordered, timed inputs.
For a restart, persist compatible state or deliberately initialize afresh.

Use a [replay record](../replay-record.md) to compare
accepted frames and a [snapshot](../state-compatibility.md)
to continue a run. Check whether the snapshot is portable or target-bound
before moving it. Replaying the same inputs tests repeatability;
it takes an independent expectation to test correctness.
The [bit comparisons](../strict-bit-evidence.md)
cover named signals and platforms.

The host owns storage, timing and fail-safe behavior. Consult
[host responsibilities](../host-responsibilities.md) for
fault handling and the [frame contract](../complete-frame-contract.md)
for refusal rules. Then [locate the corresponding Rust calls](api.md).
