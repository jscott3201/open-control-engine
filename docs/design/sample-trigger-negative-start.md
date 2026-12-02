# `SampleTrigger` before `t = 0`

**Design note, written before any code (GitHub #835).** The owner ruled on 2026-12-01: fix it
after `v0.6.0`, with **two state words**, the last fired index (any sign) and the flags, the
pattern the sampled `Discrete` family uses; the one-word re-partition the first draft proposed in
GitHub #832 is not taken. This note designs within that ruling: the layout, the firing rule on both
sides of `t = 0`, the edge cases, what moves in the goldens, blobs, snapshots and content ids, the
test plan, the [decisions](#decisions) and the [open questions](#open-questions). The
[execution profile](../execution-profile.md) stays the authority for shipped behaviour until the
build PR changes it. **This note does not merge before the `v0.6.0` tag.**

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
the points of the one lattice `phase + k·period`, **for every integer `k`**, that lie at or after
the start time; a start at negative time fires the negative-`k` points from there on. The
`period` declaration (line 7) is `final min=Constants.small`; `shift` (line 9) is unbounded.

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
- **Firing.** On the initial frame `emit_from_state` fires iff `on_grid(t)` (`:666-667`), and
  `on_grid` requires `sample_index(t) >= 0` (`:611`). On every other frame it fires iff
  `sample_index(t) > last` (`:669`). `update_state` stores `k.max(last_k)` (`:681`), so a frame
  before the first non-negative instant leaves the word at `-1`.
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

"Reached" rather than "fired": an initial frame off the grid records the instant it passed without
firing it, as today. `STARTED` plays the part of the sampled family's initialisation word
(`blocks/discrete_sampled.rs`, `SAMPLED_INITIALIZED_WORD`); folding both marks into one word keeps
`state_len` at 2.

**Firing rule.** Let `k(t) = floor((t - phase)/period + ε)`, unchanged.

- **The initial frame**, or any call that finds `STARTED` clear: emit `on_grid(t)`, now without
  the `k ≥ 0` term (the position's fractional part below `2ε`, as today); store `INDEX = k(t)` and
  `FLAGS = STARTED`. Never warns.
- **Every later frame:** emit `k(t) > INDEX`; warn once, and set `WARNED`, when `k(t)` exceeds
  `INDEX + 1` (compared without overflow, section 4); store `INDEX = max(k(t), INDEX)`.

Both sides of `t = 0` follow the one rule: nothing in it names zero. The lattice does not depend
on the start time, so a run started at `-660000 s` and a run started at `0 s` fire the same
instants from `0` on.

**Validator** (`validate_state`, post-tick): exactly 2 words; `FLAGS` is `STARTED` or
`STARTED | WARNED` (any other bit, or `STARTED` clear, is refused); `INDEX` equals `k(state_t)`,
any sign, with "sample index is not representable" when `k(state_t)` is not an `i64` as today. A
warned word is accepted at any index: the check today's word makes ("a warned index is at least
1") rests on the first index being `-1`, which no longer holds, and the block does not store its
start time. The mark is a diagnostic latch; it changes no output
(`logical_tests.rs`, `the_warned_mark_does_not_change_what_the_block_emits`). A pre-first-tick
snapshot is checked by the facade against `init_state`'s words (`crates/oce-api/src/state.rs:620-633`,
`crates/oce-graph/src/blob/executable.rs:415-417`), so it must be `[0, 0]`.

## 4. Edge cases

- **`t` exactly 0, and `-0.0`.** `k = floor(-phase/period + ε)`. With `shift = 0` both fire on the
  initial frame, as today (`(-0.0 - 0)/1 + ε = ε`).
- **A start on a negative instant** (`-1`, `-5`, `-604800` with `period = 86400`): the initial
  frame fires; today it does not.
- **A start between negative instants** (`-0.5`, `-2.5` at 1 s frames, `period = 1`): the initial
  frame is false and stores the floor index; each later frame fires on the instant it reaches:
  `-1.5`, `-0.5`, `0.5` all true where today only `0.5` is.
- **`shift` and `phase`.** Unchanged: `phase = shift - floor(shift/period)·period`, the floored
  Modelica `mod`. A negative `shift`, a `shift` above `period` and `shift = -period` give the same
  lattice as their phase. The golden-gen scenarios `negative_shift` and `shift_after_period`
  (`tools/golden-gen/goldens/CDL/Logical/Sources/SampleTrigger/`) stay byte-identical.
- **The one change for a start at `t ≥ 0`.** With the `k ≥ 0` term gone, an initial frame at
  `t ∈ [0, ε·period)` now counts an instant `k = -1` that lies within `ε·period` before it, which
  needs `phase ∈ (period·(1 - ε), period)` (for example `period = 1`, `shift = -1e-10`). Today
  that frame is false. Every other run whose first frame is at `t ≥ 0` emits the same outputs and
  warnings at every frame and stores the same index (today's word is `≥ -1` there). Modelica's
  rounding of `t0` to 1e-6 s puts that first instant at `period` (for a `period` with at most six
  decimals), not before `t`, so on this edge the change moves away from the pinned source. See
  [open question 2](#open-questions).
- **The span warning at the extremes.** Today `k - last_k` cannot overflow because `last_k ≥ -1`
  and `k ≤ 2^63 - 1024`. With negative indices a run from `t = -2^63` (index `i64::MIN`, accepted
  today: `crates/oce-api/src/tests/state_time_boundary_tests.rs`, `LOWER_ACCEPTED`) to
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
  period (`:594-595`, `:613`) is unreachable from a loaded model and keeps its behaviour.
- **First step.** The initial frame never warns, however far its time is from the lattice origin
  (`run(block, &[1000.0, 1001.0])` stays warning-free). A `resume` re-seeds both words, so it
  re-arms the warning and re-anchors the index at its first frame, as today.

## 5. Determinism and format

The change is confined to one class's state words and its first-frame rule. Bytes that move:

- **Class signature hash.** It covers `state_len` and `state_contract_revision`
  (`blocks/class_signature.rs:12`, `:104-108`), so `CDL.Logical.Sources.SampleTrigger`'s
  `7e9a42cae1e2f6b9` moves: `crates/oce-api/tests/fixtures/blob/class_signatures.tsv` line 70.
- **Content ids.** The canonical id includes each used class's signature hash
  (`docs/design/content-id.md`, "It is not"), so the id of every document with a
  `SampleTrigger` moves: `crates/oce-api/tests/fixtures/content_id/pin.tsv` rows for
  `multizone_vav_supply_fan`, `multizone_vav_supply_temperature` and
  `trim_and_respond_have_hol_false` (the three G36 fixtures that contain one), and the
  `OptimalStart` utilities fixtures with a trigger (heating, cooling, heating-and-cooling) wherever
  their id is computed.
- **Blob goldens.** The same three `.oceb` files under `crates/oce-api/tests/fixtures/blob/` and
  their `blob_summary/*.json` (signature hash, content id, `state_words` 1 to 2, initial-state
  CRC). The version bump below moves every blob golden's header anyway.
- **Snapshots.** `crates/oce-api/tests/fixtures/state_before_settled_rule.hex` is a 0.6.0
  snapshot of `pulse_snapshot.jsonld`, whose `SampleTrigger` word is the one-word index 2;
  `settled_event_state.rs` restores it today. After the bump it is refused, so that clause of the
  test becomes a refusal (below).
- **Not moving.** The 46 fixture goldens and 422 provenance goldens under
  `tools/golden-gen/goldens` (golden-gen derives its references without `oce-blocks`, and the
  `SampleTrigger` scenarios start at `t ≥ 0`), unless [decision 8](#decisions) adds one; the
  ModelGraph goldens and `fixture_corpus_import.txt` (the importer's graph holds no state layout;
  the build PR confirms).

**Standing rule 9.** `state_contract_revision` stays 1 and the `oce:canon1:` tag stays; the layout
changes in place, the fixtures and goldens above are re-blessed, with no importer, mapping table or
dual-read of a one-word region.

**Standing rule 10.** The build is the first change after the `v0.6.0` tag that changes a format's
bytes for this class, so unless another post-tag PR has already bumped it, it bumps the workspace
version on `development` to the next milestone's version, re-blesses, and adds a test that the
previous layout is refused with a typed error. Following `crates/oce-api/tests/engine_0_5_0_artefacts.rs`
(issue #683), an `engine_0_6_0_artefacts.rs` holds two artefacts captured on tag `v0.6.0`, never
re-blessed: the `trim_and_respond_have_hol_false` blob, refused with
`BlobError::EngineVersionMismatch`, and a snapshot of `pulse_snapshot.jsonld` after a few frames,
refused with `EngineStateError::EngineVersionMismatch`. Because the snapshot's layout really
differs, the test also restamps its version field to this build's and reseals the trailer, and
requires the restore to be refused at the manifest's state length
(`IncompatibleExecution`, `docs/state-compatibility.md`, "Manifest comparison order"), so the
version is not the only thing standing between a one-word region and the new reader.

## 6. Test plan

By [TESTING.md](../../TESTING.md)'s four pillars, in the build PR.

1. **Edge cases** (`blocks/logical_tests.rs`, `sample_trigger_rule`): every case in section 4,
   on and off the grid on both sides of zero; `-0.0`; `±ε·period` around a negative instant; the
   `t ≥ 0` edge of section 4 pinned to whichever answer [open question 2](#open-questions) gets;
   the `LOWER_ACCEPTED` to `UPPER_ACCEPTED` span warning once with no overflow, in debug codegen;
   the validator's domain (`the_state_contract_accepts_exactly_the_word_s_domain` rewritten for two
   words: lengths 1 and 3, every unknown flag bit, `STARTED` clear post-tick, indices ahead,
   behind and of the other sign, `i64::MIN` and `i64::MAX`, a warned word at a negative index
   accepted); a first call outside the frame driver ([open question 1](#open-questions)). In
   `oce-api`: `state_time_boundary_tests.rs` pins `i64::MIN` at `LOWER_ACCEPTED`;
   `state_family_tests.rs` round-trips the family at a negative time; a capture at `t < 0`
   restored into a fresh engine continues bit for bit.
2. **Goldens.** The re-blessed blob goldens, summaries, `class_signatures.tsv` and content-id pins
   of section 5, each named in the PR with the reason; [decision 8](#decisions)'s golden-gen
   scenario.
3. **Oracle.** A new pilot beside the issue #800 ones in `tools/openmodelica-event-reference/events/`
   (`SampleTriggerNegativeStartPilot.mo`), run by `regenerate.sh`'s `run_pulse_pilot`, which
   already takes a start time, on the pinned image (OpenModelica 1.25.1) against the pinned
   Buildings classes: `SampleTrigger` at `period` 1, 1.5 and 2 s, `shift` 0.5, -0.5 and 3.5 s,
   into `OnCounter` and `TriggeredSampler`, once from `-5 s` (on the grid) and once from
   `-4.25 s` (off it), ten 1 s frames crossing zero. The canonical tables join
   `crates/oce-conformance/tests/fixtures/open_modelica/pulse_events/` and are compared in
   `open_modelica_pulse_events.rs`, every column bit for bit, as `sample_triggers` and
   `sample_trigger_off_grid` are. The existing pilots from `0`, `0.25` and `1.5` s must still
   match unchanged. Second oracle: `utilities_optimal_start_lbnl.rs` replays
   `OptimalStartHeating` and `OptimalStartCoolingNegativeStartTime` at their true start times
   against the Dymola references, 101 of 101, and the whole-day `clock_shift` goes.
4. **Determinism.** The three G36 fixtures with a `SampleTrigger` already run in the blob round
   trip and the hash-order test, now with two words. Added: a negative-start run of
   `pulse_snapshot.jsonld` through the facade and through its decoded blob, comparing outputs,
   warnings and raw state words at every frame, and the same run twice, bit-equal.

The build PR also updates `docs/execution-profile.md` (the word layout paragraph at lines 202 to
207), `docs/state-compatibility.md` and `docs/status-and-roadmap.md` for the version, the
`OptimalStart` text in `docs/verification-evidence.md` and the replay's module docs, and adds a
`CHANGELOG.md` entry.

## Decisions

1. **The instants are the lattice `phase + k·period` for every integer `k`**, fired from the start
   time on, as `SampleTrigger.mo` lines 24 to 30 define them. The `k ≥ 0` term of `on_grid` and the
   `-1` clamp go; nothing else in the index changes.
2. **Two words: `INDEX` (any sign) and `FLAGS` (`STARTED`, `WARNED`)**, per the ruling. `STARTED`
   replaces the `-1` sentinel, which is a real lattice index once negative indices exist.
3. **The first frame anchors the index.** `init_state` writes `[0, 0]`; the initial frame stores
   `k(t)` and sets `STARTED`; a later frame stores `max(k(t), INDEX)`.
4. **The span warning compares without overflow** and is never emitted on the first frame.
5. **The validator** requires `STARTED`, no unknown flag bits and `INDEX = k(state_t)`, and drops
   the "warned index at least 1" check, which the new layout cannot state.
6. **Representability is unchanged**: nothing accepted today is refused, and the lower bound's
   index is stored as it is.
7. **Revisions stay at 1; the version moves.** The class signature hash, the three G36 blobs and
   summaries and the content ids of documents with a `SampleTrigger` are re-blessed; the version
   bumps after `v0.6.0` if no earlier post-tag PR did; `engine_0_6_0_artefacts.rs` refuses a 0.6.0
   blob and snapshot, and the snapshot restamped to this version is refused at the manifest.
8. **A golden-gen scenario `negative_start`** (`period = 1`, `shift = 0`, ticks `-2.5` to `1.5`
   by 1 s, closed form, `depends_on_oce_blocks: false`), so the golden pillar covers the new
   behaviour independently of `oce-blocks`; the provenance golden count moves from 422 to 423 and
   the PR says so (CLAUDE.md's count with it).
9. **Scope.** Only `SampleTrigger` and its state contract. The sampled `Discrete` family, the
   `Pulse` sources and the tables are already correct at negative time (issue #835, "Do not
   touch"), and Modelica's 1e-6 s rounding of `t0`, which the execution profile already
   documents (`docs/execution-profile.md:202-203`), is not modelled here.
10. **Evidence.** The OpenModelica oracle of section 6 and the two `OptimalStart` replays at their
    true start times are the acceptance checks; the divergence is resolved in the build PR.

## Open questions

1. **A first call outside the frame driver on an unstarted word.** Recommendation: treat it as the
   initial frame (emit `on_grid`, store the index), the sampled family's pattern (`Sampler`
   samples on its first call when uninitialised, `blocks/discrete_sampled.rs`). Evidence: the
   frame driver marks the first frame after seeding as initial for every load, `resume` and
   pre-first-tick restore (`blocks/lib.rs:345-350`, `crates/oce-graph/src/tick.rs:334`), so only
   direct block construction reaches this path. The alternative, today's "fire iff `k ≥ 0`",
   is the `t = 0` anchoring the ruling removes. Effect: a direct first call off the grid at
   `t ≥ phase` no longer fires.
2. **The initial-frame edge at `t ∈ [0, ε·period)`** (section 4): accept that a start within
   `1e-9·period` after a lattice point fires, as it does at every other start, or keep it false?
   Recommendation: accept, and pin it in a test. Evidence: the symmetric `ε` is the existing,
   tested initial-frame rule (`the_initial_frame_fires_only_on_an_instant`, a start at `1e-10`
   fires); keeping the edge false would need a rule that names `t = 0` again; it needs a phase
   within `1e-9·period` of `period`; and it falls inside the `1e-6 s` rounding the profile
   already documents as a difference from Modelica.
3. **Registering the divergence.** The issue asks for an open `DVG-000014` when this note lands,
   but a register entry carries committed engine and OpenModelica evidence with digests
   (`crates/oce-conformance/tests/fixtures/known_divergence/register.json`), which a design-note
   PR does not add, and this note waits for the `v0.6.0` tag. Recommendation: a separate small PR
   before the tag that adds the section 6 pilot runs against today's engine and registers
   `DVG-000014` open, so `v0.6.0` ships with the divergence registered (ruling 1); the build PR
   resolves it with the same pilots.
4. **The next version.** Recommendation: 0.7.0, following 0.5.0 to 0.6.0 for issue #683, unless
   the milestone plan names another for the milestone after M3.

## Not verified here

No code was built or run for this note. The OpenModelica figures are the contributor's run of
OpenModelica 1.27.2 outside the pinned image (GitHub #832), and the `OptimalStart` counts are
issue #835's; the pinned-image runs belong to the build PR. The wording of Modelica's `integer`
and `sample` is paraphrased from the Modelica Language Specification, not quoted from it.
