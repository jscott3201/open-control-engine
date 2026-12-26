# Restoring a latched Stage

**Owner ruling for #904, tracked by #1013 (2026-12-13).** Refuse capture and restore
when a positive-hold `Stage` has a true settled firing condition and adding the hold
cannot advance its deadline, **of either sign**. This supersedes the narrow #892 ruling.
On 2026-12-14 the owner approved [preflight on every live frame](stage-clock-policy.md)
in [#1050](https://github.com/jscott3201/open-control-engine/issues/1050).
Implemented in [#1057](https://github.com/jscott3201/open-control-engine/issues/1057),
the check refuses the whole frame if any positive `Stage` hold rounds away.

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
deadline (word 1) and clock (then word 7; since issue #1231 the snapshot's own previous
time) still agree. See [the prior decision](stage-settled-state.md).

## The same jump elsewhere

Consider each block separately, starting at `-1e300` seconds and resuming at 1000.
Where admitted, HostTick evaluates once with `dt` rounded to `1e300`. Assume ordinary
seconds-scale dwells unless specified.

| Block | First resumed evaluation |
| --- | --- |
| `TrueDelay` | Continuing true adds `dt` to a pending timer and expires it; held true stays true. False clears; a new rise starts at zero. |
| `TrueFalseHold` | Adds `dt` to the held side's age. An opposite request can switch immediately and resets the age. |
| `Timer` | Continuing true emits time since entry and can set `passed`; a new rise starts at zero, a fall clears. |
| `TimerAccumulating` | Adds `dt` only across true endpoints; reset wins. |
| `TrueHoldWithReset`, `Proof` | A held true ages unless cleared; Proof evaluates its delays and inner timer on this sample. |
| `IntegratorWithReset` | Emits prior state, stores one Euler step with current `k * u` over the gap; a reset event emits and stores the reset value instead. (Since issue #1212: advances over the gap with the held `k * u`, then emits.) |
| `PID`, `PIDWithReset` in PI/PID mode | One integral step with the anti-windup correction; a reset event replaces that step. (Since issue #1214: the exact response over the gap to the held error, bounded for any gap.) |

Other outcomes in `crates/oce-blocks/src/` are distinct from Stage's stored edge:

- **Finite precision loss, even in Checked mode.** `MovingAverage` (`reals_moving_average.rs`),
  constant 1, `delta = 300`: the integral reaches `1e300`. Interpolation at 700 uses
  `(700 + 1e300) / (1000 + 1e300) = 1` in binary64. The window difference is zero,
  so the mean is zero; subsequent unit increments are absorbed. `VariablePulse` at
  steady duty 0.5 and period 60 with default minimum hold retains its initial anchor.
  The finite cycle index exceeds `2^52`, so its fractional part vanishes and the cycle
  stays high on ordinary steps. A duty change exceeding `deltaU` reanchors it; the
  output still observes minimum hold. An overflowing index instead requests low and
  trips Checked validation (`logical_variable_pulse.rs`, `pulse_lattice.rs`).
- **Overflow.** `Derivative` and PD/PID derivative filters take an implicit step,
  even when `PIDWithReset` resets its integral. `dt / T` overflows for an effective
  `T = 1e-9` (above the Derivative floor; PID uses `Td / Nd`). Checked can refuse
  the step. Enabled `LimitSlewRate` filters first, then clamps the increment between
  falling and rising rates times `dt`; those bounds can themselves overflow. Disabled
  or on its first frame it passes input through (`pid.rs`, `reals_filters.rs`, `dynamics.rs`).
  (Issues #1213 and #1214 replaced these steps with exact responses to a held input. An overflowing
  `dt / T` is there a decay that is complete, and no finite operand overflows the step of
  `Derivative`, `LimitSlewRate` or the PID's filter.)
- **Preflight refusal.** With a one-second period and zero shift, `SampleTrigger`
  already fails at `-1e300`. Sampled `Discrete` blocks can start there with a local
  origin but cannot take the jump. The lattice index must be finite in `[-2^63, 2^63)`;
  otherwise the frame fails with `ModelTimeUnrepresentable` before evaluation
  (`state_contract_sample_clock.rs`, `oce-graph/src/frame.rs`).

[Cadence and restart policy](../host-responsibilities.md#time-is-host-supplied) remain the host's.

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
condition triggers this rule. Validated facade snapshots and checkpoints share this
rule on capture and restore.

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

The facade has no raw state view. On both embedded blob executables (including Checked),
`state_words()` is an infallible borrowed verification view. A caller can copy live words that subsequently
fail `restore_state_words` even at the same clock.

In `crates/leverage/oce-replay/src/replay.rs`, `finish_attempt` takes a scheduled
snapshot after the row attempt, before applying the frame refusal policy. A capture
failure aborts replay with `ReplayError::Engine` wrapping the state error, even under
`RecordAndContinue`. The row is not rolled back. The next `advance` returns
`ReplayError::Failed`.

As in #896, this narrows validation without changing word meanings, encoding, class
signature or tick results. Expect no golden movement or version bump. Under rules 9–10
all revisions stay 1; the engine version already separates 0.11.0 from 0.10.0.
Document lost continuations in the implementation fragment and host contract. In #1051
qualify `oce-api/src/snapshot_fit.rs`: load checks identity and size, not the validity
of every future state.

## Independent proof for the [implementation (#1051)](https://github.com/jscott3201/open-control-engine/issues/1051)

- First turn the genuine trace above into a failing capture expectation. Externally
  test durable restore with independently edited and resealed snapshot bytes. For
  `restore_checkpoint`, construct the invalid image inside `oce-api`: `EngineCheckpoint`
  is opaque to callers. Test copied live words in both blob modes and a second bad slot.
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
- Preserve live tick and raw-word expectations while revising self-validation in
  `integers_stage_settled_tests.rs`, `integers_stage_state_tests.rs` and
  `integers_stage_hold_tests.rs`. Update both signs in `integers_stage_state_latch_tests.rs`
  and rederive `integers_stage_state_closure_tests.rs` counts independently: accepted
  positive-hold tie latches must fall from 48 to zero.
- Compare uninterrupted and restored 28-day runs bit for bit across named, slot and
  blob paths, including repeated times, threshold crossings and hand-derived timer,
  integral and reset values. Pin numeric overflow separately. Repeat across native
  debug/release cells and the no-std blob suite; verify existing trace and golden bytes.
