# Restoring a latched Stage

**Proposal for #904, tracked by #1013. Owner review required before implementation.**
Recommend refusing a positive-hold `Stage` already latched on a negative deadline at
capture and restore. Keep the existing clock range and allow arbitrary forward gaps.
This prevents importing the latch in #904; it does not guarantee progress on every live clock.

## What crosses the boundary

At `fa6a951c`, `crates/oce-api/tests/stage_settled_state.rs` pins a genuine snapshot:
two frames at `-1e300` seconds, inputs 0 then 0.8, two stages and a one-second hold.
The words are `[2, -1e300, 0.5, 0.5, 1, 1, 1, -1e300]` (Reals shown decoded).
Restore succeeds. At 1000 through 1007 seconds, even inputs below zero leave `y = 2`;
every snapshot now fails. No tampering or non-finite arithmetic is needed.

In `oce-blocks/src/integers_stage.rs`, `next_state` fires on a **rise**. At the firing
time `s`, binary64 rounds `s + hold` back to `s`. The settled condition (word 6) is
already true. Here the thresholds and previous checks are equal, so both checks keep
agreeing: `upper || !lower` stays true and the expired deadline cannot re-arm the edge.
The [dwell tolerance](dwell-expiry-tolerance.md) cannot separate identical times.

The [#892 ruling](https://github.com/jscott3201/open-control-engine/issues/892#issuecomment-7368901213)
implemented in GitHub #896 deliberately refused some reachable states. In
`state_contract_stage.rs`, check 3 requires `deadline + hold == deadline` for a true
condition and positive hold. Check 4 refuses a negative deadline only **after** the
stored time has advanced past it and adding the hold moves that time. At capture above,
deadline (word 1) and clock (word 7) still agree. See [the prior decision](stage-settled-state.md).

## The same jump elsewhere

HostTick evaluates once. For an ordinary seconds-scale dwell and a jump from `-1e300`
to 1000, `dt` rounds to `1e300`; no missing edges or samples are reconstructed.

| Block | First resumed evaluation |
| --- | --- |
| `TrueDelay` | Continuing true adds `dt` to a pending timer and expires it; held true stays true. False clears; a new rise starts at zero. |
| `TrueFalseHold` | Adds `dt` to the held side's age. An opposite request can switch immediately and resets the age. |
| `Timer` | Continuing true emits time since entry and can set `passed`; a new rise starts at zero, a fall clears. |
| `TimerAccumulating` | Adds `dt` only across true endpoints; reset wins. |
| `TrueHoldWithReset`, `Proof`, `VariablePulse` | A held true ages unless cleared; Proof evaluates its delays and inner timer on this sample; the pulse evaluates its cycle and ages its minimum hold. |
| `IntegratorWithReset` | Emits prior state, stores one Euler step with current `k * u` over the gap; a reset event emits and stores the reset value instead. |
| `PID`, `PIDWithReset` in PI/PID mode | One integral step with the anti-windup correction; a reset event replaces that step. |

Sources in `crates/oce-blocks/src/`: `logical_timing.rs`, `logical_proof.rs`,
`logical_variable_pulse.rs`, `reals_integrator.rs`, `pid.rs` and `dynamics.rs`.
These are not Stage's stored rising edge. A finite difference need not give a finite
product: Checked execution can refuse a numeric fault; a large finite result can still
be inappropriate. [Cadence and restart policy](../host-responsibilities.md#time-is-host-supplied)
remain the host's.

## Owner choices

1. **Which states?** Recommend extending check 4 to refuse `hold > 0 && word6 == 1 &&
   deadline < 0` after check 3. The exact additional refusals among otherwise valid
   states are those matching this predicate where the old check 4 did not fire
   (`deadline >= clock` or `clock + hold == clock`). This includes genuine runs even
   without a jump, and middle stages whose condition could later fall. It leaves false
   conditions, signed-zero holds, and positive tie latches (`2^53` then `2^53 + 2`
   seconds at a one-second hold) alone. Rejecting **all** positive-hold true conditions
   would also exclude those positive latches, including tiny holds on epoch clocks.
   Restricting refusal to equal thresholds misses other stuck states, including stage zero.
2. **Which operations?** Recommend the shared block validator, including capture, as
   in #896. A host loses checkpointing for these runs but cannot mint a continuation
   it cannot restore. Restore-only preserves forensic capture at that cost. Keep
   `MAX_FRAME_TIME_MAGNITUDE = f64::MAX / 4` and finite nondecreasing frames. Neither
   a smaller global magnitude nor a gap cap tracks precision: at a 1 ns hold even a
   negative start just beyond `-2^24` seconds can latch. Conversely, 28 days from
   `1_700_000_000` seconds with a one-second hold is unexceptional. No wall clock,
   clamping, synthetic ticks or silent clearing of the edge.
3. **Imported latch or live prevention too?** Recommend the former for #904. A false
   condition can still fire at an unresolvable time after restore, just as in a fresh
   run. A first-frame-only guard misses a repeated timestamp followed by the jump.
   For live prevention, separately consider refusing every frame where a Stage's
   positive hold cannot advance its proposed time, plus rejecting imported latches.
   This rejects even quiet frames and changes uninterrupted execution. It would need
   shared `oce_graph::frame` preflight before staging, a typed `FrameRefusal` mapped
   to `OcError` for named and slot callers, and matching blob behavior.

## Failure and compatibility if approved

Keep existing validation order and first failing state slot. In `oce-api/src/state.rs`,
`validate_payload` serves snapshot and checkpoint capture and both restores before
`commit_restore`: return `OcError::State(EngineStateError::InvalidBlockState { block,
detail })` with a stable rule description. In `oce-graph/src/blob/executable.rs`, raw
words are checked at the executable's **current** time before copy; return
`StateWordsRefusal::InvalidRegion { block }` (Checked: `CheckedStateWordsError::Structural`).
Pre-first-frame words still require exact initialization. Refusal leaves words, values,
clock, sequence, taint and durable restore eligibility unchanged. Capture failure does
not stop a live run; the host must decide recovery.

As in #896, this narrows validation without changing word meanings, encoding, class
signature or tick results. Expect no golden movement or version bump. Under rules 9–10
all revisions stay 1; if a different choice changes format meaning, use the engine
version (already 0.11.0 after 0.10.0), prove typed previous-release refusal and
re-bless affected artifacts explicitly. Document lost continuations in the implementation
fragment and host contract.

## Independent proof before landing a fix

- First turn the genuine trace above into a failing capture expectation. Preserve
  independently constructed, integrity-valid incoming bytes to test restore even when
  capture refuses. Exercise checkpoints, both blob modes and a second bad slot.
  Compare all observable state before/after refusal and retry a valid restore.
- Derive rounding from integer significands and half the spacing toward positive
  infinity, ties to even, independently of the validator. Pin `-2^53`, `-(2^53 + 2)`
  (both move) and `-(2^53 + 4)` (sticks) at one second, the 1 ns boundary, subnormals,
  both signs, zero hold, false condition, recoverable middle stage and positive ties.
  Partition the seeded closure sweep by old/new refusal and prove the exact delta.
- Compare uninterrupted and restored 28-day runs bit for bit across named, slot and
  blob paths, including repeated times, threshold crossings and hand-derived timer,
  integral and reset values. Pin numeric overflow separately. Repeat across native
  debug/release cells and the no-std blob suite; verify existing trace and golden bytes.
