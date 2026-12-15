# Private state verification

**Proposal for review, [#1068](https://github.com/jscott3201/open-control-engine/issues/1068)
under #1066.** Inventory at `c05149e8`. [O-03](observation.md#o-03--keep-raw-state-words-private-at-the-facade)
settles removal before 1.0. The decision here is **where to compile the witnesses**.
No API change in this note.

## Put the comparison beside the owner

Delete the method and its rustdoc in `oce-api/src/blob.rs`. In `oce-api` unit tests use a
private `#[cfg(test)]` helper borrowing `engine.state.words` directly. Move word-dependent
scenarios and their support modules under the unit root (it already aliases itself as
`oce_api`); keep public-behaviour coverage against the ordinary library. Adjust grouped
test manifests, module paths, evidence links and the exactly-once file guards together.
Neither integration tests nor a dev-dependency see the library's test configuration.

| Current reader under `crates/oce-api` (`.rs`) | Evidence to retain |
| --- | --- |
| `src/frame_commit_tests` | Seed, accepted image, interrupted Reference write (`u64::MAX` at slot offset), Checked rollback and recovery; retain the separate embedded partial-write check. |
| `src/tests/blob_dual_path_tests` | Compare the actual arena to the entry after every tick, including refusal and perturbation controls. Only the public-view-to-backing-slice identity check retires with the view. |
| `src/tests/state_family_tests/offline_continuation`, `src/tests/state_restore_validation_tests` | Diverge, transfer live words to both blob modes, compare at restore and every continuation step against live and expected words; preserve latched image and indices 0 and 8. |
| `tests/checked_corpus`, `tests/checked_execution` | Reference vs Checked, cross-mode restores, eight words and deadline bits at 1, refusal leaves every word intact, retry parity. |
| `tests/content_id_behaviour` | Compare by block name across permutations, slicing each live arena by its own decoded slots. |
| `tests/latch_clear_state`, `tests/sample_trigger_negative_start`, `tests/settled_event_state` | Set-under-clear bit pair, negative-start runs, load/frame and final blob comparisons, initial and mid-run restore and suffix equality. |
| `tests/stage_clock`, `tests/stage_settled_state` | Zero holds (word 6 = 1), all eight words including output 0, deadline 1 and flag 6, hand-pinned firing, infinity/zero case, mutation and restore refusals, collected traces and offline named/slot and both blob continuations. |
| `tests/support/dual_entry` via `slot_frames` and `slot_frame_refusals` | Named vs slot whole arenas alongside receipts, latest reads and snapshots. Keep allocation measurements in their counting binary; share the scenario driver with the private assertion run. |
| `tests/slot_cost_observations` | Ignored measurement prints length only. Use the decoded compiled blob's arena length outside the timed/allocation region; pin equality privately. |

**Not facade reads:** `tests/support/blob_summary_facts` compares instance **counts** and
initial CRCs from summary/decoder and JSON. Keep those goldens, `blob_summary` fields and
snapshot/checkpoint debug counts. Leave `oce-graph`'s `Executable` and `CheckedExecutable`
reads and restores intact, including mixed tests above, `blob/stage_clock_tests`,
`checked_frames`, `numeric_corpus`, `blob_execution` and `blob_state_words`.
`oce-blocks` moving-average geometry computes a size.

## Three witnesses that need a different test process

Propose an **isolated verification build** for these cases. Generate a disposable workspace
from the current source tree, preserving relative paths, locked dependencies, package names,
version, profiles and target configuration. In that copy only, append a reviewed test module
to the facade crate root; fail on source drift outside an explicit overlay list. Never patch
the working checkout, publish the copy or select it through a feature. Run ordinary workspace
tests against the unmodified library too. The extra build buys the same `Engine` type across
crate boundaries without a production hook or a second implementation of execution.

* `oce-conformance/tests/blob_round_trip/trace.rs`: keep the standalone integration binary,
  its controls, fixture paths, blessing and artifact codec. Split the facade trace from the
  entry record. In the copy only, let the test module own an opaque list of copied arenas
  with fixed operations: capture at load, compare named vs slot and append after each frame,
  consume to check the entry's initial and successive slices (fail on missing or extra rows).
  Report first mismatch in the test log; no word getter. Keep receipt and recorded-trace
  comparisons in conformance. The ordinary target still checks receipts, embedded records
  and controls; the required verification run additionally checks the actual facade words.
  No reverse dependency on conformance, no facade unit suite or counting allocator on WASI.
* `leverage/oce-replay/tests/missing_policy_outcomes.rs`: keep both scheduled and unscheduled
  three-row refusals, continued progress and snapshot checks. Add pristine vs finished snapshot
  byte equality in the ordinary test. In the verification build call a fixed assertion on the
  actual `finish()` engine that word 6 is zero. A fresh simulation would not test replay.
  Replay still depends only on the facade among engine crates.
* `oce-api/tests/checked_load_reservation.rs`: keep the isolated `Cap<System>` binary and
  both modes. In the copy supply fixed checks for 131,072 live words and exact initial vs
  retry equality (save an opaque owned witness before consuming the seed, compare after the
  cap lifts). Never link the unit suite's counting allocator into this process.

Share each scenario body; substitute test adapters at the three caller roots in the copy.
Require a positive witness count per scenario before accepting its result or recording.
Only the disposable root may offer these fixed assertions; no caller-selected indices,
returned words, raw restore, snapshot decoding or supported verification switch. Keep overlay
sources outside shipped packages. Guard that the normal build rejects the method and all
witness names with downstream compiler probes and an API diff. Reject missing overlay cases
or empty selections. **Review decision:** accept the extra workspace/build and CI ownership
or require another isolation mechanism before removal. Prove staging, path remapping,
allocator isolation and WASI compilation first; this is not yet a tested build recipe.

## Proof and migration in the breaking change

Keep separate Reference named and slot loads, capture live initial words and compare every
frame's words, output bits, sequence, ordered diagnostics and path mapping. Independently
decode and drive the entry from its own checked input table. Compare counts and every word,
including at load; flip one initial and one later bit with identical outputs and require the
first differing index and bits. Record the **entry** only after parity, as today. Retain
golden blobs, digests, Stage trace, malformed-artifact controls and exact v1 recording bytes.

Wire the verification build into `pr-gate.yml` first, then release, local gate and workflow
guards. Preserve nextest archive/replay paths, runner mounts and both environment modes.
Compare all 94 files against the pre-change run and across x86_64/aarch64 debug/release
(46 × 160 frames plus nine Stage frames); replay x86_64 debug bytes on arm64 and pinned
Wasmtime `wasm32-wasip1`, retaining local facade vs entry checks there too. Require the
replay witness on leverage changes too. Run affected suites, doctests, facade checks and
full gate; update `TESTING.md`, project facts, CI and blessing instructions.

Remove live claims in `architecture.md`, `compiled-schedule-blob.md` (host view and round
trip), `design/restored-clock.md` and `host-responsibilities.md` (56: interrupted writes;
352: capture failure; 182 is embedded). Keep PC-041 parity and update product-contract
evidence and revision checks; preserve revision 22, historical changelog and O-03 baseline.
Reconcile complete-frame and state-compatibility evidence. Ship an `oce-api` breaking
fragment: use receipts for accepted outputs, checkpoints or validated snapshots for
continuation with host approval; no host replacement for offsets or partial writes.
No execution, layout, format, signature, hash or golden changes. Named state and probes wait.
