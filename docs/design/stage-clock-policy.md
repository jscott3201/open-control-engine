# When a live Stage hold disappears

**Draft for [#1050](https://github.com/jscott3201/open-control-engine/issues/1050).
Owner decision pending.** I propose refusing every frame where a positive Stage hold
rounds away, including quiet frames. Justin must decide whether preventing a persistent
latch warrants stopping the whole model on those frames, whether to pay for a narrower
transactional check instead, or whether to leave prevention to hosts. Record the reviewed
disposition on [#1013](https://github.com/jscott3201/open-control-engine/issues/1013)
before 0.11.0. Implementation and its proof are separate.

## What can happen today

At `ab558ba1`, `oce-blocks/src/integers_stage.rs` assigns `tNext = t + holdDuration`
in **two** places. `initial_state` seeds the deadline; `next_state` suppresses firing
on that first frame but stores the condition. Later, a rising condition fires and
the block settles again against the new deadline and thresholds. When binary64 gives
`t + holdDuration == t`, the deadline is already due. If `upper || !lower` is true,
word 6 stays high and another firing needs a fall first.

- With `n = 2`, `h = 0.01`, hold 1 s at repeated `-1e300` s, input 0 leaves the
  condition false; 0.8 fires to 2. Equal thresholds and equal checks keep the condition
  true even with negative inputs at 1000 s (`oce-api/tests/stage_settled_state.rs`).
  Starting with 0.8 instead can freeze `pre_y_start` **without a firing**.
- At repeated `2^60` s, `n = 3`, same hold and hysteresis, `0, 0.33, 0.1, 2`
  gives a true condition at stage 1, then a fall, then stage 3. A middle stage can
  recover; even a middle stage can have coincident thresholds at very large `n`.

**Implementation prerequisite: merge #1051 first.** At `ab558ba1` the
[stored-state ruling](restored-clock.md) (#904) is a design, not yet enforced.
`stage_settled_state.rs:529–558` captures and restores the top-stage latch at
`-1e300` s. A would admit 1000 s and leave it latched; B could refuse every retry
without a new firing. Neither repairs an inherited latch. The proposals assume
#1051 excludes both persistent and recoverable positive-hold latches on capture and
restore via `state_contract_stage.rs`. Fresh starts and valid false-condition
continuations can still create a new latch.

## Three proposals

**A. Preflight every frame (recommended).** Override `IntegerStage`'s
`Block::time_is_representable` to reject exactly `holdDuration > 0 && t + holdDuration == t`
within the admitted clock range. One addition and comparisons per positive-hold Stage
visited in the existing state-slot scan, twice for named prepare plus execute; no new
arena, allocation or evaluation. The first failing slot stops the scan. This prevents
both writes regardless of input wiring, including in Reference. It also rejects the
quiet 0 above, a running hold, a firing that would settle false and every other block's
work on that frame. One unused tiny hold can stop an epoch-clock deployment.

The separate `simulation_time_is_representable` horizon helper has no production
caller driving a simulation in this tree; it does not gate live frames. Override
it too for A: passing endpoints can straddle a failing even tie. A sufficient test for positive
holds is more than half the largest upward spacing over the interval (handle a singleton
exactly); never substitute an endpoint check for per-frame admission.

**B. Refuse only a latch-producing firing, extended to initialization.** A literal
firing-only check misses the first-frame freeze. Instead inspect proposed Stage words
after update for positive hold, true word 6 and word 1 unchanged by adding the hold.
From a #1051-valid start this catches initialization and the offending firing, including
recoverable cases, but admits quiet frames and false settlements. Preparation cannot
predict it: input may come from upstream and `emit_from_state` can already have driven
downstream blocks. Check the candidate before commit, after existing admission,
numeric and warning-storage failures, in state-slot order. Propose the same typed
time error as A at execution only. Checked already buffers writes and warnings
(`oce-graph/src/frame/candidate.rs`); add a bounded Stage scan. Reference stages and
evaluates in place and may deliver diagnostics immediately. It would need a reserved
second image and warning buffer for affected models, typed reservation failures and
copy work proportional to the arenas, including on embedded blobs. Preserve Reference
arithmetic and input policy; switching to Checked changes behavior. Rejecting after
live writes or calling the schedule twice is unacceptable.

**C. Host precision contract.** Require hosts to check every resolved positive hold
against every actual timestamp, including startup, repeats, edits and restart, or prove
a conservative horizon. No engine cost or new refusal; hosts need model parameters
alongside opaque blobs and must enforce the rule across deployments. A missed check
still permits a silent persistent latch in Checked as well as Reference. A later #1051
capture refusal is neither timely detection nor rollback. This preserves today's
execution at the cost of relying on every caller.

## Proposed refusal and recovery

In `oce-api/src/frame.rs`, named `prepare_frame` checks time before binding keys;
`execute_frame` rechecks. It and `frame_slots.rs::execute_slots` check readiness and
generation first. Both blob `execute_frame` paths (`blob/executable.rs`, `blob/checked.rs`)
share `oce-graph/src/frame.rs::FrameDriver` admission with the facade. For A, retain
candidate pairing where applicable, taint, finite time, magnitude, regression and
finite step ahead of model representability; inputs, sequence capacity and Checked
numeric evaluation follow. Return `FrameRefusal::ModelTimeUnrepresentable { now }`
(Checked blob: `CheckedFrameError::Admission`), `OcError::ModelTimeUnrepresentable`
on the facade. This reuses replay's time category but does not identify the Stage
or distinguish a sampled-clock failure. For A or B, update both variants' public
rustdoc (`oce-graph/src/frame.rs`, `oce-api/src/error.rs`) to cover Stage and sampled
clocks, and broaden any sampled-only `Display` text. Both messages are already
generic at `ab558ba1`. Raw `eval_tick` and direct block calls bypass
admission; their callers must preflight for A. B requires a transactional driver.

For either refusal, publish no outputs or warnings; preserve values, words, scratch,
time, sequence, taint and startup restore eligibility. Identical retries fail again;
changing inputs cannot help A, but can avoid B's latch on a corrected observation.
The host must apply its failure policy, not treat old outputs as a completed frame.
Resume only with a legitimate admissible sample relative to the last accepted time;
waiting need not help. If precision is persistently inadequate, recommission with a
suitable hold or a fresh, consistently relative time base after checking absolute-time
dependencies. Never rebase a live snapshot, clear an edge, clamp time or invent ticks.

## Compatibility and evidence required before implementation lands

A and B narrow HostTick admission even where the Buildings equations would produce
an output. This is a deliberate execution-domain departure, not a new Modelica
equivalence claim. Keep both zero holds and their upstream latch and warning, the
existing dwell tolerance and off-grid limits. Overflow (`4e307 + f64::MAX`) is distinct:
`+inf` is not equal to the frame time; preserve Checked numeric refusal and Reference's
unreachable deadline. No calendar or gap cutoff. Propose documenting the chosen
domain in the host contract, execution profile and migration fragment. No word, blob
or signature change proposed; keep revisions at 1 and the existing 0.11.0 version
separation from 0.10.0. Revisit public load errors if B needs new reservations.

- Reproduce both freezes first. Independently compare exact integer-scaled holds to
  half the spacing **toward positive infinity**, ties to even. At 1 s, `2^53` sticks,
  `2^53 + 2` moves, `2^53 + 4` sticks; `-2^53` and `-(2^53 + 2)` move,
  `-(2^53 + 4)` sticks. Test adjacent holds, subnormals, signed zeros, magnitude
  limits, overflow and 1 ns at `±1_700_000_000` (sticks) versus near zero (moves).
- Before claiming restored-engine protection, retain or independently reconstruct
  previously accepted latched snapshots of both clock signs, including the exact
  `-1e300` case above. For facade snapshots and checkpoints require
  `OcError::State(EngineStateError::InvalidBlockState { .. })`, not a version or
  checksum failure. For latched raw words matched to the blob's current clock,
  require `StateWordsRefusal::InvalidRegion { block }` in Reference and that refusal
  wrapped in `CheckedStateWordsError::Structural` in Checked. Verify unchanged
  state and successful retry with valid state before the first resumed frame.
- Compare uninterrupted runs with snapshot/checkpoint restores (`oce-api/src/state.rs`)
  and same-clock blob word imports in both modes, named and slot paths. Start from
  an admissible prefix, cross into a tie, retry, then use a moving timestamp. Pin
  quiet, initial, false-settling, persistent and recoverable cases separately; check
  competing errors, downstream effects, diagnostic silence and bitwise atomicity.
  Require identical successful continuations over 28 days from epoch 1,700,000,000
  with a 1 s hold, including equal-time transitions.
- Count allocations and work on Stage-heavy and Stage-free schedules. Preserve the
  OpenModelica aligned and off-grid evidence, `stage_holds` trace and digest, G36
  goldens and all 47 blob round trips across native debug/release and no-std replay.
  Keep independent invalid-state fixtures for #1051 where live construction now fails.
