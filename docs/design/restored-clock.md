# Restoring a latched Stage

**Owner ruling for #904, tracked by #1013 (2026-12-13).** Refuse capture and restore
when a positive-hold `Stage` has a true settled firing condition and adding the hold
cannot advance its deadline, **of either sign**. This supersedes the narrow #892 ruling.
Review the design before building. The [live-frame decision (#1050)](https://github.com/jscott3201/open-control-engine/issues/1050)
requires separate owner disposition before the 0.11.0 release.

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

## Decision and cost

Replace check 4 in the shared Stage validator, after shape, time, settled-condition
equality and check 3, before the deadline bound and stage/threshold checks. Refuse:

```text
hold > 0 && word6 == 1 && deadline + hold == deadline
```

Use the actual binary64 addition, not the gap, sign or current clock. Check 3 still
diagnoses a true condition where the deadline **moves**. Together the checks exclude
every positive-hold true condition. The exact loss among previously accepted states
is those with positive hold and word 6 true. Neither signed-zero hold nor a false
condition triggers this rule. Capture shares the cost so it cannot issue a continuation
that restore rejects for this reason.

**Genuine refusals, even without a jump.** At a one-second hold, a latch at `2^53`
is refused there and at `2^53 + 2` even though the latter clock moves on addition. A latch
can also recover: take `n = 3`, `h = 0.01`, hold 1, repeated time `2^60` and inputs
`0, 0.33, 0.1, 2`. The second frame fires to stage 1; the upper check stays true
because `0.33 >= 1/3 - h`. Capture must refuse there. At 0.1 the checks become
false/true, capture is possible again and the next input fires to stage 3. This is a
deliberate false refusal, not a claim that every latch is permanent.

**Overflow is different.** `integers_stage_state_tests.rs` shows `4e307 + f64::MAX`
writing `+inf` within the frame clock limit. Although `+inf + hold == +inf`, finite
time never reaches it: `dwell.rs` gives no tolerance for a non-finite gap. Thus word 6
must be false; a forged true fails settled equality first. False still needs the upper
bound itself to overflow and remains subject to Checked numeric validation. Such an
unreachable deadline can prevent firing independently. NaN and `-inf` fail shape checks.

Keep `MAX_FRAME_TIME_MAGNITUDE = f64::MAX / 4` and finite nondecreasing frames. A
1 ns hold can vanish just below `-2^24` seconds or at a positive epoch even with no
gap; 28 days offline from `1_700_000_000` seconds with a one-second hold is ordinary.
A first-frame guard misses a repeated timestamp followed by a jump. A false condition
can still fire at an unresolvable time after restore or in a fresh run. No live guard,
synthetic tick, clock adjustment or edge reset is part of #904.

## Failure and compatibility

Keep existing validation order and first failing state slot, before Checked numeric
continuation checks. In `oce-api/src/state.rs`,
`validate_payload` serves snapshot and checkpoint capture and both restores before
`commit_restore`: return `OcError::State(EngineStateError::InvalidBlockState { block,
detail })` with a stable rule description. In `oce-graph/src/blob/executable.rs`, raw
words are checked at the executable's **current** time before copy; return
`StateWordsRefusal::InvalidRegion { block }` (Checked: `CheckedStateWordsError::Structural`).
Pre-first-frame words still require exact initialization. Refusal leaves words, values,
clock, sequence, taint and durable restore eligibility unchanged. A live engine can
keep running after capture fails; the host decides recovery.

In `crates/leverage/oce-replay/src/replay.rs`, `finish_attempt` takes a scheduled
snapshot after the row attempt, before applying the frame refusal policy. A capture
failure aborts replay with `ReplayError::Engine` wrapping the state error, even under
`RecordAndContinue`. The row is not rolled back. The next `advance` returns
`ReplayError::Failed`.

As in #896, this narrows validation without changing word meanings, encoding, class
signature or tick results. Expect no golden movement or version bump. Under rules 9–10
all revisions stay 1; the engine version already separates 0.11.0 from 0.10.0.
Document lost continuations in the implementation fragment and host contract.

## Independent proof for the [implementation (#1051)](https://github.com/jscott3201/open-control-engine/issues/1051)

- First turn the genuine trace above into a failing capture expectation. Preserve
  independently constructed, integrity-valid incoming bytes to test restore even when
  capture refuses. Exercise checkpoints, both blob modes and a second bad slot.
  Compare all observable state before/after refusal and retry a valid restore.
- Replay the same Stage inputs under `RecordAndContinue` with and without a snapshot
  scheduled on the latched row. Require the unscheduled run to finish and the scheduled
  run to return the wrapped capture error there, then `ReplayError::Failed` on retry.
- Derive rounding from integer significands and half the spacing toward positive
  infinity, ties to even, independently of the validator. Pin `-2^53`, `-(2^53 + 2)`
  (both move) and `-(2^53 + 4)` (sticks) at one second, the 1 ns boundary, subnormals,
  both signs, signed-zero holds, false condition, the recoverable trace and positive ties.
  Pin `+inf` with both condition bits, finite and overflowing bounds, and error precedence.
  Partition the seeded closure sweep by old/new refusal and prove the exact delta.
- Compare uninterrupted and restored 28-day runs bit for bit across named, slot and
  blob paths, including repeated times, threshold crossings and hand-derived timer,
  integral and reset values. Pin numeric overflow separately. Repeat across native
  debug/release cells and the no-std blob suite; verify existing trace and golden bytes.
