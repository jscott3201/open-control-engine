# Private state verification

**Proposal for review, [#1068](https://github.com/jscott3201/open-control-engine/issues/1068)
under #1066.** Inventory at `c05149e8`. [O-03](observation.md#o-03--keep-raw-state-words-private-at-the-facade)
settles removal before 1.0. The [owner decision](https://github.com/jscott3201/open-control-engine/issues/1068#issuecomment-7720123586)
selects repository-only verification. This note proposes the wiring; it changes no API.

## Put the comparison beside the owner

Delete the method and its rustdoc in `oce-api/src/blob.rs`. In `oce-api` unit tests use a
private `#[cfg(test)]` helper borrowing `engine.state.words` directly. Move only word-dependent
checks under the unit root (it already aliases itself as `oce_api`). Keep public scenarios
in the grouped targets with their exactly-once file guards. `engine_0_*_artefacts` imports
`loaded` and `frame` from `settled_event_state` and `stage_settled_state`: leave those
helpers available to the old fixtures, negative-start and Stage clock tests. Extract shared
drivers and their transitive helpers to `tests/support`, not whole test modules. Mount them
via `#[path]` in each consuming root and update imports. Preserve `parameter_documents`,
`warning_document`, `settled_rule_documents`, `settled_rule_graphs`, `content_id_corpus`,
`blob_corpus`, `frame_schedule`, `state_old_layout::snapshot_bytes` and `blob_image`
(including the legacy restamp).

| Current reader under `crates/oce-api` (`.rs`) | Evidence to retain |
| --- | --- |
| `src/frame_commit_tests` | Seed, accepted image, interrupted Reference write (`u64::MAX` at slot offset), Checked rollback and recovery; retain the separate embedded partial-write check. |
| `src/tests/blob_dual_path_tests` | Compare the actual arena to the entry after every tick, including refusal and perturbation controls. Only the public-view-to-backing-slice identity check retires with the view. |
| `src/tests/state_family_tests/offline_continuation`, `src/tests/state_restore_validation_tests` | Diverge, transfer live words to both blob modes, compare at restore and every continuation step against live and expected words; preserve latched image and indices 0 and 8. |
| `tests/checked_corpus`, `tests/checked_execution` | Reference vs Checked, cross-mode restores, eight words and deadline bits at 1, refusal leaves every word intact, retry parity. |
| `tests/content_id_behaviour` | Compare by block name across permutations, slicing each live arena by its own decoded slots. |
| `tests/latch_clear_state`, `tests/sample_trigger_negative_start`, `tests/settled_event_state` | Set-under-clear bit pair, negative-start runs, load/frame and final blob comparisons, initial and mid-run restore and suffix equality. |
| `tests/stage_clock`, `tests/stage_settled_state` | Zero holds (word 6 = 1), all eight words including output 0, deadline 1 and flag 6, hand-pinned firing, infinity/zero case, mutation and restore refusals, collected traces and offline named/slot and both blob continuations. |
| `tests/support/dual_entry` via `slot_frames` and `slot_frame_refusals` | Give the shared public-API driver a callback at every word comparison. The isolated counting binary checks receipts, latest reads, snapshots and allocation; the unit wrapper injects whole-arena equality on the same histories, including direct oversized slot refusals outside `step` (lines 339–386). |
| `tests/slot_cost_observations` | Ignored measurement prints length only. Use the decoded compiled blob's arena length outside the timed/allocation region; pin equality privately. |

**Not facade reads:** `tests/support/blob_summary_facts` compares instance **counts** and
initial CRCs from summary/decoder and JSON. Keep those goldens, `blob_summary` fields and
snapshot/checkpoint debug counts. Leave `oce-graph`'s `Executable` and `CheckedExecutable`
reads and restores intact, including mixed tests above, `blob/stage_clock_tests`,
`checked_frames`, `numeric_corpus`, `blob_execution` and `blob_state_words`.
`oce-blocks` moving-average geometry computes a size.

## Three witnesses in the locked workspace

Register `cfg(oce_state_verification)` with `unexpected_cfgs` check-cfg in the inherited
workspace Rust lints. Only under this explicit compiler cfg, mount a separate module from
outside the `oce-api` package tree by path at the crate root. Its fixed operations must be
**public in the instrumented dependency**: integration targets do not see the library's
`cfg(test)` helper. Permit only fixed assertions and opaque comparisons.
No Cargo feature, raw getter, caller-selected index or expected words, raw restore, snapshot
parsing, debug dump or serialization. Source users can set the flag too: the restriction is
what the module can do, not secrecy of the flag. Compared with patching a disposable workspace
this avoids source drift, extra manifests and a second matrix; different flags and an
isolated target can still recompile dependencies.

* `oce-conformance/tests/blob_round_trip/trace.rs`: keep the standalone integration binary,
  its controls, fixture paths, blessing and artifact codec. Split the facade trace from the
  entry record. In verification builds an opaque witness compares independent Reference named
  and slot engines and copies the named arena at load and after each frame. During `run_entry`
  consume these rows in order against the live `Executable` via its existing public view.
  Compare length and every word; reject missing or extra rows. No reverse dependency on
  conformance: `oce-api` already uses `oce-graph`. No unit suite or counting allocator on WASI.
* `leverage/oce-replay/tests/missing_policy_outcomes.rs`: keep both scheduled and unscheduled
  three-row refusals, continued progress and snapshot checks. Add pristine vs finished snapshot
  byte equality in the ordinary test. In the verification build call a fixed assertion on the
  actual `finish()` engine that word 6 is zero. A fresh simulation would not test replay.
  Replay still depends only on the facade among engine crates.
* `oce-api/tests/checked_load_reservation.rs`: keep the isolated `Cap<System>` binary and
  both modes. Supply fixed checks for 131,072 live words and exact initial vs
  retry equality (save an opaque owned witness before consuming the seed, compare after the
  cap lifts). Never link the unit suite's counting allocator into this process.

Keep ordinary downstream receipt, refusal, allocation and artifact tests. Extend the facade
compiler contract with a working consumer and separate negative probes for the deleted method
and witness names, check the zero-feature policy, and inspect the package
file list and unpacked normal build. Require absence of the witness source; enabling the cfg
on the package alone must not recover it.

## Proof and migration in the breaking change

Keep output bits, sequence, ordered diagnostics and path mapping comparisons. Independently
decode and drive the entry from its own checked input table. `controls.rs::run` currently
returns the complete facade trace. Use the independently executed **entry** trace for artifact
controls, including mutations of `frames[frame].words` and `initial_words` (lines 75 and 523).
Separately run fixed comparator controls: first prove clean parity, then privately flip one
captured bit at load and one in a later frame in separate runs with identical outputs. Assert
the first differing row, index and both patterns inside the module. Apply the same parity
gate to `schedule.rs` Stage blessing. Write only the entry record after parity; preserve
golden blobs, digests, Stage trace, malformed-artifact controls and v1 bytes.

Wire the verification build into `pr-gate.yml` first, then release, local gate and workflow
guards. Scope `RUSTFLAGS="--cfg oce_state_verification"` and
`CARGO_TARGET_DIR=target/state-verification` to locked witness builds, including native
debug/release recording and the debug blob nextest archive, reservation, replay (including
leverage changes) and `--target wasm32-wasip1`. Preserve required flags; reject conflicting
encoded flags. Keep ordinary builds and the facade unit archive unflagged. Adjust JUnit
checks/uploads for the isolated `nextest` directory. Keep the workspace root unchanged for
`CARGO_MANIFEST_DIR`, archive replay and WASI. Keep `OCE_ROUND_TRIP_OUT` and the blob
archive under `target/determinism/` in CI, outside the build cache. Compare all 94 files to baseline
and across all four cells. Replay x86_64 debug bytes via `OCE_ROUND_TRIP_EXPECT` using each
architecture's flagged debug archive with workspace remapping (no rebuild) and pinned
Wasmtime with the existing workspace mount and recorded-directory forwarding.

Require the cfg for recording, expect and blessing. Give each integration binary a distinct
`#[cfg(oce_state_verification)] #[test]` function sharing its ordinary test's scenario
driver. Count only completed comparisons inside the witness and assert exact counts in
the test, never by scraping successful output (nextest can suppress it):

* `blob_round_trip::blob_paths_match_live_state`: for each of named/slot and named/entry,
  require load plus every frame per fixture (46 × 161 and one × 10), including on WASI.
* `missing_policy_outcomes::refused_replay_preserves_stage_state`: one finished-engine
  check per schedule (unscheduled and scheduled).
* `checked_load_reservation::reservation_retries_preserve_state`: one Reference candidate
  length check and one retry comparison per mode. Gate the ordinary wrapper with the inverse
  cfg so only one test owns the process-wide cap in either build; run all four scenarios.

Select each binary and exact function name separately, including archive replay and WASI.
Require the expected list and a completed pass for each; empty, filtered, ignored or missing
results fail. Prove failure with an absent cfg, an uninstrumented archive and a driver
that performs zero comparisons despite successful public checks.

Run affected suites, doctests, facade checks and full gate; update `TESTING.md`, project
facts, [The blob round trip](../ci-and-the-gate.md#the-blob-round-trip), workflow fixtures
and blessing instructions.

Remove live claims in `architecture.md`, `compiled-schedule-blob.md` (host view and round
trip), `design/restored-clock.md` and `host-responsibilities.md` (56: interrupted writes;
352: capture failure; 182 is embedded). Keep PC-041 parity, update evidence links, append
a product-contract revision and advance `scripts/product_contract/check.py` with it. Update
`scripts/product_contract/test_check.py`'s revision-36 golden and hostile mutations together
(zero, missing change record, duplicate metadata and stale frame-only revision).
Preserve archival revision 22, historical changelog, design alternatives and O-03 baseline.
Reconcile complete-frame and state-compatibility evidence. Ship an `oce-api` breaking
fragment: use receipts for accepted outputs, checkpoints or validated snapshots for
continuation with host approval; no host replacement for offsets or partial writes.
No execution, layout, format, signature, hash or golden changes. Named state and probes wait.
