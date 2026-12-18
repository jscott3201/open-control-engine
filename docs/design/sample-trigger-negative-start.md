# `SampleTrigger` before `t = 0`

**Design note, written before any code (GitHub #835).** The owner ruled on 2026-12-01: fix it
after `v0.6.0`, with **two state words**, the last fired index (any sign) and the flags, the
pattern the sampled `Discrete` family uses; the one-word re-partition the first draft proposed in
GitHub #832 is not taken. The review of this note (GitHub #868) left two questions, which the
owner ruling of 2026-12-01 on issue #835 settled: a first frame just after an instant fires
([decision 5](#decisions)), and `DVG-000014` is registered in its own PR, the first after the
`v0.6.0` tag ([decision 13](#decisions)). This note designs within those rulings: the layout, the
firing rule on both sides of `t = 0`, the edge cases, what moves in the goldens, blobs, snapshots
and content ids, the test plan, and the [decisions](#decisions). No question is left open. The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until the
build PR changes it. **This note does not merge before the `v0.6.0` tag.** The build has landed
(issue #835): the execution profile now states this behaviour, `DVG-000014` is resolved, and the
Tier-A census is 424 provenance records, two more than the 422 this note counts.

**Superseded (2026-12-08, issue #919).** The `1e-9·period` first-frame window in the examples,
pilot discussion and decision 5 below describes the #835 implementation. The
[periodic sample boundary rule](periodic-sample-index.md) includes the clock unit at the boundary
and anchor and keeps the trigger’s trailing endpoint open. The two-word layout and span warning remain.

Paths are repository-relative. `CDL/` abbreviates the vendored
`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/`; `blocks/` abbreviates
`crates/oce-blocks/src/`. Line numbers are at `development` `abfe5907`.

## 1. What the pinned source does

`CDL/Logical/Sources/SampleTrigger.mo`, lines 17 to 30:

```modelica
protected
  parameter Real t0(
    final quantity="Time",
    final unit="s",
    fixed=false)
    "First sample time instant";

initial equation
  t0=Buildings.Utilities.Math.Functions.round(
    x=integer((time)/period)*period+mod(shift,period),
    n=6);

equation
  y=sample(t0, period);
```

`t0` is fixed once, at the start of the simulation, from the start time. Modelica's `integer(x)`
is the largest integer not greater than `x` (a floor, also for negative `x`), and `mod` is the
floored modulo, so `mod(shift, period)` is the phase in `[0, period)` and `t0` is the lattice point
`phase + k·period` with `k = floor(start/period)`, rounded to 1e-6 s. `sample(t0, period)` is true
at `t0 + i·period`, `i = 0, 1, …`, and at no other time. The instants the block fires are therefore
the points of the one lattice `phase + k·period`, **for every integer `k`**, from the anchor
`floor(start/period)·period + phase` on; a start at negative time fires the negative-`k` points
from there. The `period` declaration (line 7) is `final min=Constants.small`; `shift` (line 9) is
unbounded.

Evidence already in hand (not re-run for this note):

- **OpenModelica 1.27.2** (GitHub #832's draft, run by the contributor outside the pinned image):
  the two equations above, `period = 86400`, `shift = 0`, simulated from `-660000 s` to `0 s`. A
  `when y` counter fires 8 times, at `-604800`, `-518400`, …, `-86400` and `0`. The engine fires
  once, at `0`.
- **Dymola reference results** (`crates/oce-conformance/tests/fixtures/lbnl/`, GitHub #836):
  `Buildings.Controls.OBC.Utilities.OptimalStart` samples its history on a midnight
  `SampleTrigger`. The engine matches `tOpt` at 37 of 101 instants of
  `OptimalStartCoolingNegativeStartTime` (start `-660000 s`) and 67 of 101 of
  `OptimalStartHeating` (start `-172800 s`) at their true start times, and 101 of 101 on a frame
  clock moved forward by whole days (issue #835's finding, reproduced by its reviewer).

## 2. What the engine does

- **Instants.** `blocks/logical.rs:535-541` documents `phase + k·period` for `k ≥ 0` "at CDL
  start time `0`". `sample_index` (`:588-597`) is `floor((t - phase)/period + ε)` with
  `ε = 1e-9` (`SAMPLE_INDEX_EPS`, `:501`), any sign; `position` (`:600-603`) computes the phase.
- **State.** `state_len` is 1 (`:638-640`). `init_state` seeds the word to `-1`, "no sample fired
  yet" (`:641-643`). The word is the last index, with the span-warning mark folded in: an unwarned
  word is the index (`≥ -1`), a warned one stores `-(index + 2)` (`sample_trigger_word` and
  `sample_trigger_encode`, `:508-533`).
- **Firing.** When `ctx.is_initial()`, `emit_from_state` fires iff `on_grid(t)` (`:666-667`), and
  `on_grid` requires `sample_index(t) >= 0` (`:611`). Otherwise it fires iff
  `sample_index(t) > last` (`:669`); a call that is not marked initial on a freshly seeded word
  therefore fires iff `k ≥ 0`. `update_state` stores `k.max(last_k)` (`:681`), so a frame before
  the first non-negative instant leaves the word at `-1`.
- **Contract.** `validate_sample_trigger` (`blocks/state_contract.rs:166-185`) expects the model
  time's index **clamped to `-1`** (`:173-175`) and refuses a warned word whose index is below 1
  (`:178-182`). The class is registered at `blocks/state_contract_registry.rs:52-53`, so its
  `state_contract_revision` is 1 (`blocks/state_contract.rs:12-18`). Representability is the
  index of the time fitting an `i64` (`sample_trigger_index` and `checked_index`, `:285-302`),
  at the frame (`:255-257`) and over the horizon (`:259-267`).

So a run that starts at `t < phase - period` holds `-1`, fires nothing until `t = phase`, and a
frame on a negative instant is not "on the grid". The clamp is the whole divergence: `-1` is both
"nothing yet" and a real lattice index, and the one word has no room for negative indices beside
the warned ones (the ruling's reason for two words).

## 3. The two-word layout

| Word | Holds | Seed (`init_state`) |
| --- | --- | --- |
| 0, `INDEX` | the last reached lattice index `k`, an `i64` in two's complement, any sign | `0` (unused while `STARTED` is clear) |
| 1, `FLAGS` | bit 0 `STARTED`: word 0 holds an index; bit 1 `WARNED`: the span warning was emitted. Bits 2 to 63 are zero | `0` |

"Reached" rather than "fired": a first frame off the grid records the instant it passed without
firing it, as today. `STARTED` plays the part of the sampled family's initialisation word
(`blocks/discrete_sampled.rs`, `SAMPLED_INITIALIZED_WORD`); folding both marks into one word keeps
`state_len` at 2.

**Firing rule.** Let `k(t) = floor((t - phase)/period + ε)`, unchanged.

- **A call that finds `STARTED` clear**, whatever `ctx.is_initial()` says: emit `on_grid(t)`, now
  without the `k ≥ 0` term (the position's fractional part below `2ε`, as today); store
  `INDEX = k(t)` and `FLAGS = STARTED`. It never warns. Keying on `STARTED` rather than on the
  context matters because `oce_graph::eval_tick` and `EvalContext.initial` are public and the
  shared test drivers start non-initial: `oce-graph`'s `src/tests/common.rs` (`initial: false`,
  lines 247 and 266), `oce-blocks`' `src/tests/common.rs` `drive_bool` (`Ctx::new`, used by the
  `SampleTrigger` tests in `src/tests/sources_and_logical.rs`), and the `state_contract.rs`
  self-tests (`every_default_stateful_registry_instance_validates_after_one_tick` at `:596-620`,
  and the corruption table in `structural_state_roles_reject_noncanonical_words` at `:625-688`). Through the frame driver the first frame after seeding
  is marked initial anyway (`blocks/lib.rs:345-350`, `crates/oce-graph/src/tick.rs:334`), so the
  two keys agree there. The rustdoc sentence "A direct call outside the frame driver is never the
  initial frame" (`blocks/logical.rs:553-554`) is reversed for this block: a direct first call
  now is.
- **Every later call:** emit `k(t) > INDEX`; warn once, and set `WARNED`, when `k(t)` exceeds
  `INDEX + 1` (compared without overflow, section 4); store `INDEX = max(k(t), INDEX)`.

Both sides of `t = 0` follow the one rule: nothing in it names zero. The lattice does not depend
on the start time, so a run started at `-660000 s` and a run started at `0 s` fire the same
instants from `0` on.

**Validator** (`validate_state`, post-tick): exactly 2 words; `FLAGS` is `STARTED` or
`STARTED | WARNED` (any other bit, or `STARTED` clear, is refused); `INDEX` equals `k(state_t)`,
any sign, with "sample index is not representable" when `k(state_t)` is not an `i64` as today. A
warned word is accepted at any index: the check today's word makes ("a warned index is at least
1") assumes a first index of `-1`. A negative start invalidates that assumption, and the block
does not store its start time. The mark is a diagnostic latch; it changes no output
(`logical_tests.rs`, `the_warned_mark_does_not_change_what_the_block_emits`). A pre-first-tick
snapshot is checked by the facade against `init_state`'s words (`crates/oce-api/src/state.rs:620-633`,
`crates/oce-graph/src/blob/executable.rs:415-417`), so it must be `[0, 0]`.

## 4. Edge cases

- **`t` exactly 0, and `-0.0`.** `k = floor(-phase/period + ε)`. With `shift = 0` both fire on the
  first frame, as today (`(-0.0 - 0)/1 + ε = ε`).
- **A start on a negative instant** (`-1`, `-5`, `-604800` with `period = 86400`): the first
  frame fires; today it does not.
- **A start between negative instants** (`-0.5`, `-2.5` at 1 s frames, `period = 1`): the first
  frame is false and stores the floor index; each later frame fires on the instant it reaches:
  `-1.5`, `-0.5`, `0.5` all true where today only `0.5` is.
- **`shift` and `phase`.** Unchanged: `phase = shift - floor(shift/period)·period`, the floored
  Modelica `mod`. A negative `shift`, a `shift` above `period` and `shift = -period` give the same
  lattice as their phase. The phase interval is closed at `period` in floating point:
  `shift = -1e-17` with `period = 1` gives a phase of exactly `1.0`, so the lattice point `k = -1`
  is exactly `0`.
- **A first frame just after an instant** (owner ruling of 2026-12-01, [decision 5](#decisions)).
  The `ε` of the index is symmetric, so a first frame up to `ε·period` after a lattice point
  counts it as an instant and fires. Modelica does not fire there: its anchor
  `floor(start/period)·period + phase` is the first lattice point at or after
  `floor(start/period)·period`, never one before the start's own period, whatever the rounding.
  The window is `1e-9·period`: 1e-9 s at `period = 1`, `8.64e-5 s` at `period = 86400`, so it lies
  inside Modelica's 1e-6 s rounding only for a period up to about 500 s. Recomputed for this note:
  - `period = 86400`, `shift = -5e-5`: phase `86399.99995`; at `t = 0` the position's fraction is
    `1.58e-9 < 2ε`, `k = -1`. The new rule fires at `t = 0`; today's does not (`k ≥ 0` term);
    Modelica does not (`t0 = 86399.99995`).
  - `period = 1`, `shift = -1e-17`: phase `1.0`, the lattice point `k = -1` is exactly `0`. The new
    rule fires at `t = 0`; today's does not; Modelica does not (`t0 = round(0 + 1.0, 6) = 1`).
  - Not new in kind: today, `period = 1`, `shift = -5e-10` (phase `0.9999999995`), a start at
    `t = 1.0000000001` has fraction `1.6e-9`, `k = 0`, and fires; Modelica's
    `t0 = round(1 + 0.9999999995, 6) = 2` does not.

  Every other run whose first frame is at `t ≥ 0` emits the same outputs and warnings at every
  frame and stores the same index (today's word is `≥ -1` there).
- **The span warning at the extremes.** Under the frame driver's representability gate, today's
  `k - last_k` cannot overflow, because `last_k ≥ -1` and `k ≤ 2^63 - 1024`. With negative indices
  a run from `t = -2^63` (index `i64::MIN`, accepted today:
  `crates/oce-api/src/tests/state_time_boundary_tests.rs`, `LOWER_ACCEPTED`) to
  `t = 2^63 - 2048` (`UPPER_ACCEPTED`) would overflow the subtraction, a panic in debug codegen.
  The build compares `k > last.saturating_add(1)` (or `k.abs_diff(last) > 1` after `k > last`).
- **Non-finite and huge times.** Unchanged: a time whose index is not an `i64`, including any
  non-finite time, is refused before the block runs (`time_is_representable`,
  `simulation_time_is_representable`). The lower bound becomes reachable by the stored index, so
  `LOWER_ACCEPTED` stores `i64::MIN` where the test pins `-1` today, and `LOWER_REFUSED` stays
  refused. No horizon accepted today is refused (the corrected one-word form would have refused
  some, the ruling's second reason).
- **`period` at the limits.** Loaded models require a finite `period > 0`
  (`ParamRule::RealFiniteGreaterThan`, `blocks/param_rules_tests.rs:19`). A subnormal period makes
  the phase or the index non-finite and the horizon is refused, as today; a period of `1e300`
  gives indices `-1` and `0` around zero. The direct-construction branch for a non-positive or NaN
  period (`blocks/logical.rs:594-595`, `:613`) is unreachable from a loaded model and keeps its
  behaviour.
- **First step.** The first frame never warns, however far its time is from the lattice origin
  (`run(block, &[1000.0, 1001.0])` stays warning-free). A `resume` re-seeds both words, so it
  re-arms the warning and re-anchors the index at its first frame, as today.

## 5. Determinism and format

The build PR makes two kinds of change, and they go in **separate commits inside the one PR**:
the version bump with its mechanical re-bless first, then the layout change with its own re-bless.

### 5.1 The layout change

- **Class signature hash.** It covers `state_len` and `state_contract_revision`
  (`blocks/class_signature.rs:106-107`), so `CDL.Logical.Sources.SampleTrigger`'s
  `7e9a42cae1e2f6b9` moves: `crates/oce-api/tests/fixtures/blob/class_signatures.tsv` line 70.
- **Content ids.** The canonical id included each used class's signature hash when this was
  written (since issue #1234 it records the class identity hash, which no state layout moves)
  (`docs/design/content-id.md`, "It is not"), so the id of every document with a `SampleTrigger`
  moves. Pinned: the rows for `multizone_vav_supply_fan`, `multizone_vav_supply_temperature` and
  `trim_and_respond_have_hol_false` in `crates/oce-api/tests/fixtures/content_id/pin.tsv` (the
  three G36 fixtures that contain one). No other id of such a document is pinned.
- **Blob goldens.** The same three `.oceb` under `crates/oce-api/tests/fixtures/blob/` and their
  `blob_summary/*.json` (signature hash, content id, `state_words` 1 to 2, initial-state CRC). A
  blob records each instance's state word count and an initial-state CRC, not the words
  (`docs/compiled-schedule-blob.md`, line 47), so their lengths, and the 123098-byte sum of the 46
  goldens that `pr-gate.yml` and `release-gate.yml` pin, are expected not to move (inferred, not
  measured).
- **Frame digests.** `crates/oce-graph/tests/fixtures/blob_frame_digests.tsv` hashes every state
  word of 160 frames, so its three rows for the same fixtures (lines 38, 40 and 44) move; it is
  read by `oce-graph`'s `tests/blob_execution.rs`, `oce-api`'s `src/tests/blob_dual_path_tests.rs`
  and `oce-conformance`'s `tests/blob_round_trip.rs`. Its sibling
  `blob_frame_output_digests.tsv` hashes the boundary outputs alone (`oce-graph`'s
  `tests/support/frame_schedule.rs:147-155`) over frames that start at `t = 0` (`time_at`); it
  **must not move**, and is the bit-exact acceptance check that outputs at `t ≥ 0` are unchanged.
- **Tests that pin the one-word layout** and are rewritten, not extended: in
  `blocks/logical_tests.rs` the warned-mark and span tests built on `sample_trigger_word` and
  `sample_trigger_encode`, and `the_state_contract_accepts_exactly_the_word_s_domain`; in
  `blocks/state_contract.rs` the corruption table's `SampleTrigger` row (word 0, `i64::MAX`), to
  which a `FLAGS` row is added; `state_time_boundary_tests.rs`' `-1` at `LOWER_ACCEPTED`.
- **The 0.6.0 settled-rule snapshot.** `crates/oce-api/tests/fixtures/state_before_settled_rule.hex`
  is a 0.6.0 snapshot of `pulse_snapshot.jsonld`, whose `SampleTrigger` word is the one-word
  index 2; `settled_event_state.rs:87-101` restores it. After the bump it is refused, so that
  clause loses its restore-compatibility meaning **by intent** (rule 10): it becomes a refusal
  check, and the fixture can serve as the 0.6.0 snapshot artefact of section 5.3.
- **Not moving.** The 46 fixture goldens and 422 provenance goldens under
  `tools/golden-gen/goldens`, except for the scenarios [decision 9](#decisions) adds;
  the strict-bit fixtures; the ModelGraph goldens and `fixture_corpus_import.txt` (the importer's
  graph holds no state layout); `crates/oce-api/contracts/catalog.json` and the registry manifest
  (`tools/reference-catalog/oce-blocks.registry-manifest.json`), which list classes, not layouts.
  The build PR confirms each with `git status`.

### 5.2 The version bump

**Standing rule 9.** `state_contract_revision` stays 1 and the `oce:canon1:` tag stays; the layout
changes in place, with no importer, mapping table or dual-read of a one-word region.

**Standing rule 10.** The build is the first change after the `v0.6.0` tag that changes a format's
bytes for this class, so unless another post-tag PR has already bumped it, it bumps the workspace
version to **0.7.0** ([decision 11](#decisions)). The precedent, GitHub #720 (0.5.0 to 0.6.0),
touched 192 files; `git grep -l 0.6.0` lists 148 today, and the binary blobs are not among them.
What the bump moves:

- every blob: all 46 `.oceb` goldens (the header's version) and all 46 `blob_summary/*.json`;
- the header line of `content_id/pin.tsv`; the compatibility descriptors
  (`crates/oce-api/src/compatibility.rs` and its tests);
- `oce-verify`'s receipts (`src/receipt.rs`, `tests/fixtures/receipts/`, the commissioning
  receipts and change-of-value fixtures); `oce-cli`'s run transcripts
  (`tests/fixtures/runs/`, `tests/fixtures/commission/`), `tests/import_files.rs` and README;
  `oce-author`'s emit fixtures and `oce-cxf`'s export fixtures;
  `crates/oce-cxf/tests/fixtures/expectations/g36_boundary_input_allowed_delta.golden`;
- version literals in `oce-api`'s state tests (`state_tests.rs`,
  `state_restore_validation_tests.rs`), `blob_hostile_model.rs`, `replay_codec.rs`,
  `state_old_layout.rs`, `settled_event_state.rs` and `engine_0_5_0_artefacts.rs`;
- `Cargo.toml`, `Cargo.lock`, the root `README.md`, `.agents/project-facts.md`,
  `scripts/ci/test-check-no-std.sh`, `scripts/ci/test-leverage-members.sh`, `CHANGELOG.md`, and
  the docs that name the version (`docs/state-compatibility.md`, `docs/status-and-roadmap.md`,
  `docs/compiled-schedule-blob.md`, `docs/execution-profile.md`, and about fifteen design notes).

### 5.3 What refuses the previous layout

- **New `engine_0_6_0_artefacts.rs`**, following `engine_0_5_0_artefacts.rs` (issue #683): a blob
  and a snapshot captured on tag `v0.6.0`, never re-blessed. The blob is
  `trim_and_respond_have_hol_false` (it has a `SampleTrigger`), refused with
  `BlobError::EngineVersionMismatch`; restamped (version bytes and CRC) it is refused with
  `ClassSignatureMismatch`, which shows the layout, not only the version, separates it. The
  snapshot is of `pulse_snapshot.jsonld` (`state_before_settled_rule.hex` qualifies), refused with
  `EngineStateError::EngineVersionMismatch`. Rewriting only its version field and trailer is not
  enough: the header's execution fingerprint covers the version, so `from_bytes` would refuse it
  as `MalformedSnapshot` first. The test uses the existing `restamp` helper (version field,
  fingerprint and trailer; `crates/oce-api/tests/support/snapshot_bytes.rs`, declared by
  `state_old_layout.rs`) and then expects `IncompatibleExecution` at the manifest's state length
  (`docs/state-compatibility.md`, "Manifest comparison order").
- **`engine_0_5_0_artefacts.rs` is rewritten.** Its `SAME_DOCUMENT_NOW` is this build's
  `trim_and_respond_have_hol_false`, so after the layout change
  `release_0_5_0_blob_differs_from_this_builds_in_one_parameter_and_what_covers_it` (from about
  line 101) finds more than a parameter difference, and
  `release_0_5_0_blob_restamped_with_this_version_decodes_to_the_integer_this_build_never_writes`
  (from about line 137) gets `ClassSignatureMismatch`, because the 0.5.0 blob carries the old
  `SampleTrigger` hash. Both are restated as what they now show; the module header's "in this
  build's layout byte for byte" and `docs/compiled-schedule-blob.md` (lines 268 to 273 and the
  table row at 533) are corrected with them.
- **Frozen 0.6.0 blobs that test another refusal.** After the bump the version check refuses
  them first: `blob_trigger_scheduled_after_its_reader.oceb` and
  `blob_triggered_sampler_pre_trigger_false.oceb` (`tests/blob_event_input_schedule.rs`, whose
  header says the version does not separate them), and `blob_matrix_gain_with_counts.oceb`
  (`tests/blob_element_shapes.rs`, `ClassSignatureMismatch`). Each test restamps the version
  bytes and the CRC in memory, as `engine_0_5_0_artefacts.rs:141-146` does, asserts that the
  restamped bytes pass the version check, and then expects its own refusal, so the refusal
  observed is the one intended. The fixtures stay unblessed.

## 6. Test plan

By [TESTING.md](../../TESTING.md)'s four pillars, in the build PR.

1. **Edge cases** (`blocks/logical_tests.rs`, `sample_trigger_rule`): every case in section 4,
   on and off the grid on both sides of zero; `-0.0`; `±ε·period` around a negative instant; the
   first-frame edge at `period = 86400` (`shift = -5e-5`) and at `shift = -1e-17`, both firing
   (decision 5); the `LOWER_ACCEPTED` to `UPPER_ACCEPTED` span, warning once with no overflow, in
   debug codegen; the validator's domain for two words (lengths 1 and 3, every unknown flag bit,
   `STARTED` clear post-tick, indices ahead, behind and of the other sign, `i64::MIN` and
   `i64::MAX`, a warned word at a negative index accepted); a first call with
   `ctx.is_initial()` false on an unstarted word behaving as the first frame. The `drive_bool`
   tests in `src/tests/sources_and_logical.rs` all start at `t = 0` on the grid or before the
   phase and keep their traces. In `oce-api`: `state_time_boundary_tests.rs` pins `i64::MIN` at
   `LOWER_ACCEPTED`; `state_family_tests.rs` round-trips the family at a negative time; a capture
   at `t < 0` restored into a fresh engine continues bit for bit.
2. **Goldens.** The re-blessed goldens of section 5, each named in the PR with its reason, and
   [decision 9](#decisions)'s golden-gen scenarios.
3. **Oracle.** New pilots beside the issue #800 ones in `tools/openmodelica-event-reference/events/`,
   run by `regenerate.sh`'s `run_pulse_pilot` (which takes a start time) on the pinned image
   (OpenModelica 1.25.1) against the pinned Buildings classes, each into `OnCounter` and
   `TriggeredSampler`, ten 1 s frames crossing zero. `run_pulse_pilot` takes one start per run,
   so each run is chosen so that its triggers are on the grid at the start, or all off it:
   - from `-6 s`, on the grid: `period` 1, 1.5, 2 and 3 s, `shift = 0`;
   - from `-5.5 s`, on the grid: `period = 1`, `shift` 0.5 and -0.5; `period = 2`, `shift` 0.5
     and 2.5 (a shift above the period);
   - from `-4.25 s`, off the grid: the same eight triggers.

   OpenModelica at the pilots' cvode tolerance of 1e-6 cannot resolve the `1e-9·period`
   tolerance, so decision 5's edge is pinned by the engine's unit tests only. The plumbing, as
   for `sample_trigger_off_grid`: the `.mo` files, a `regenerate.sh` line per run, a
   projection entry in `canonicalize.py`, the engine documents in `pulse_event_documents.rs`'
   `Doc` builder, and the comparison in `open_modelica_pulse_events.rs`, every column bit for
   bit, where the evidence PR's `Registered("DVG-000014", …)` rows (decision 13) are removed. The
   existing pilots from `0`, `0.25` and `1.5` s must still match unchanged. Second oracle:
   `utilities_optimal_start_lbnl.rs` replays `OptimalStartHeating` and
   `OptimalStartCoolingNegativeStartTime` at their true start times against the Dymola
   references, 101 of 101, and the whole-day `clock_shift` goes.
4. **Determinism.** `blob_frame_output_digests.tsv` unchanged (section 5.1). The three G36
   fixtures with a `SampleTrigger` run in the blob round trip and the hash-order test, now with
   two words. Added: a negative-start run of `pulse_snapshot.jsonld` through the facade and
   through its decoded blob, comparing outputs, warnings and raw state words at every frame, and
   the same run twice, bit-equal.

The build PR also updates `docs/execution-profile.md`: the layout paragraph (lines 202 to 207),
decision 5's first-frame rule stated there, and the sentence at lines 198 to 200 that a 0.6.0
snapshot still restores, which the bump makes false. It updates `docs/state-compatibility.md`, the
root `README.md` and `docs/status-and-roadmap.md` for the version, the `OptimalStart` text in
`docs/verification-evidence.md` and the replay's module docs, and adds a `CHANGELOG.md` entry.

## Decisions

Decisions 5 and 13 are the owner ruling of 2026-12-01 on issue #835; 2 is the owner's earlier
ruling of the same day; 4 and 11 were decided by the coordinator on the review's evidence; the
rest are this note's.

1. **The instants are the lattice `phase + k·period` for every integer `k`**, as
   `SampleTrigger.mo` lines 24 to 30 define them. The `k ≥ 0` term of `on_grid` and the `-1` clamp
   go; nothing else in the index changes.
2. **Two words: `INDEX` (any sign) and `FLAGS` (`STARTED`, `WARNED`)**, per the ruling. `STARTED`
   replaces the `-1` sentinel, which is a real lattice index once negative indices exist.
3. **The first call anchors the index.** `init_state` writes `[0, 0]`; a call that finds
   `STARTED` clear stores `k(t)` and sets `STARTED`; a later call stores `max(k(t), INDEX)`.
4. **An unstarted word is the first frame whatever the context says** (section 3): `update_state`
   and `emit_from_state` key on `STARTED`, not on `ctx.is_initial()`. The rustdoc at
   `blocks/logical.rs:553-554` is reversed for this block.
5. **A first frame just after an instant fires.** One rule: an instant is any lattice point within
   the existing `1e-9·period` tolerance, so a run that starts within that window after an instant
   fires on its first frame (up to 8.64e-5 s at a daily period), where the pinned source does not
   (section 4). Pinned by tests at `period = 86400` and at `shift = -1e-17`, and stated in
   `docs/execution-profile.md`. Considered and not chosen: on the first frame only, fire iff
   `on_grid(t) && k(t) >= floor(t/period)`, which mirrors Modelica's anchor without naming zero.
   It would also change today's first-frame behaviour at `t ≥ period` (the `1.0000000001` example),
   and at large `t` the division can round onto the next period: `period = 86400`,
   `shift = -1e-9`, the lattice point `k = 19000` is `t = 1641686400.0` in floating point, where
   `floor(t/period) = 19001 > k`, so it would not fire on a start the engine's lattice puts on an
   instant (Modelica's own anchor, computed from that `t`, lands on the next day too).
6. **The span warning compares without overflow** and is never emitted on the first frame.
7. **The validator** requires `STARTED`, no unknown flag bits and `INDEX = k(state_t)`, and drops
   the "warned index at least 1" check, which the new layout cannot state.
8. **Representability is unchanged**: nothing accepted today is refused, and the lower bound's
   index is stored as it is.
9. **Golden-gen scenarios at negative start.** `tools/golden-gen/src/discrete_sources.rs`'
   `sample_trigger_y` seeds `last_k = -1`, the same clamp, and fires on the first tick iff
   `k ≥ 0` rather than on the grid, so the new scenarios get a reference of their own that seeds
   from the first tick under the section 3 rule; `sample_trigger_y` and the three existing
   scenarios stay byte-identical, and the anti-tautology firewall job stays green. Two scenarios:
   `negative_start` (`period = 1`, `shift = 0`, ticks `-2.5` to `1.5` by 1 s, off the grid) and
   `negative_start_coarse` (`period = 1`, `shift = 0`, ticks `-4, -1.5, 1, 3.5`: on the grid at
   the start, then a frame step above the period). The provenance golden count moves from 422 to
   424 (CDL 287 to 289), with every literal that pins it: CLAUDE.md, `TESTING.md:177`,
   `docs/verification-evidence.md:94` and `oce-conformance`'s `integer_reference_domain.rs:64`;
   each scenario is a `case(...)` and a `STATEFUL_LOGICAL_SLUGS` entry in `per_block_logical.rs`.
10. **Scope.** Only `SampleTrigger` and its state contract. The sampled `Discrete` family, the
    `Pulse` sources and the tables are already correct at negative time (issue #835, "Do not
    touch"), and Modelica's 1e-6 s rounding of `t0`, which the execution profile already
    documents (`docs/execution-profile.md:202-203`), is not modelled.
11. **The next version is 0.7.0**, bumped and re-blessed in its own commit inside the build PR,
    before the layout commit, unless a post-tag PR has already bumped it (section 5.2).
12. **Previous layouts are refused with typed errors** as section 5.3 lists, and the tests whose
    frozen 0.6.0 blobs test another refusal restamp in memory so that refusal stays observed.
13. **`DVG-000014` is registered in its own PR, the first after the `v0.6.0` tag**: not when this
    note lands and not before the tag. `v0.6.0`'s changelog and `docs/verification-evidence.md`
    already disclose the limitation and cite issue #835. That PR adds the section 6 pilot runs
    against the engine of the time as the entry's evidence; the build PR marks the entry resolved
    with the same pilots and moves the two `OptimalStart` replays to their true start times.

## Not verified here

No code was built or run for this note; the section 4 examples were recomputed in `f64` outside
the engine. The OpenModelica figures are the contributor's run of OpenModelica 1.27.2 outside the
pinned image (GitHub #832), and the `OptimalStart` counts are issue #835's; the pinned-image runs
belong to the evidence PR. Not checked: whether golden-gen's reference-table driver accepts a
negative first row; that the blob lengths and the 123098-byte sum do not move; the version-bump
file list beyond `git grep`. The wording of Modelica's `integer` and `sample` is paraphrased from
the Modelica Language Specification, not quoted from it.
