# Load each vector document once

**Status: ruled, 2026-12-12.** [Issue #569](https://github.com/jscott3201/open-control-engine/issues/569).
Land the `oce-api` seed in its own core PR first, then adopt it in `oce-verify` to close #569.
Keep the [fresh engine per scenario](vectors.md#binding-and-running) guarantee by reusing the
validated document, never the previous run's parameter table.

## What a checkpoint rewinds (verified)

Source references are at `df80f1f7`, relative to `crates/oce-api/src/` here.

- `halt` opens the edit window. `set_param` stages a value and marks the table dirty. A dirty
  `resume` folds those values into the model, rebuilds blocks and state and clears `prev_t`;
  a failed rebuild leaves edits pending (`params.rs:222–224,312–315,352–417`). Both capture
  and restore refuse pending edits (`frame.rs:439–442`, `state.rs:459–468,469–475`).
- Checkpoint and durable snapshot share an image (`state.rs:400–438`). Restore checks the executable **including
  parameter values** before installing connector values, state words and both clock fields.
  It does not install the parameter table, blocks or run mode (`state.rs:381–390,418–455,523–531,609–616`,
  `state_manifest.rs:167–187,448–469`). A changed parameter gives `IncompatibleExecution`
  (`tests/state_tests.rs:552–569`); compatible stateful replay works (`tests/state_tests.rs:70–86`).
  Durable restore also requires a fresh target.
- The image's `model_id` is not the canonical content id. `content_id()` hashes the current
  model and I/O after resume (`content_id/mod.rs:73–90`). Neither load warnings nor a history
  of frame diagnostics is in the image. The accepted-frame sequence does **not** rewind
  (`warning_delivery_tests.rs:65–85`); replay records warnings by trace row, not that sequence
  (`crates/leverage/oce-replay/src/frame.rs:175–194`).

**Consequence.** After a value-changing trial, even before the first tick, restoring the load
checkpoint fails. `Engine::load_cxf` restores the original parameters (`engine.rs:244–266,290–302`)
but repeats the load. Writing the old values back one by one is not a general inverse: each
intermediate table must pass cross-parameter checks (`crates/leverage/oce-verify/src/parameters.rs:5–19`).

`Engine` is not `Clone` (`engine.rs:46`); snapshot restore still needs a loaded target.
`compile_blob` has no facade path back to an engine and would couple reuse to a versioned
format (`blob.rs:46`); `export_cxf` followed by import still pays for a load (`export.rs:62`).

## Seed contract

`Engine::into_run_seed(self)` consumes a **pristine** engine: loaded, `Running`, `params_dirty = false`, untainted,
`prev_t = None`, no accepted frame in its lifetime (sequence zero), no dirty resume or successful
restore since load (`durable_restore_ready = true`) and no outstanding prepared frame. Require
sole ownership of the current `FrameGeneration`: drop slot maps too, since both hold its `Arc`
(`frame.rs:356–363`, `frame_slots.rs:292–304`). Dropped plans are harmless. A halted engine
is refused. A halt and resume without edits passes only because it returns to `Running`
with the other conditions intact.
Return `Result<RunSeed, (Box<Engine>, OcError)>`: on refusal return the original engine and
`OcError::State(EngineStateError::NotPristine)` so no run is silently discarded.

The immutable, process-local seed retains the validated `Arc<ModelGraph>`, schedule, I/O,
model id, semantic warnings, execution mode, CXF byte limit and non-finite input policy.
`RunSeed::fresh_engine(&self) -> Result<Engine, OcError>` shares the graph, schedule, I/O and
metadata (until [#1262](https://github.com/jscott3201/open-control-engine/issues/1262) it cloned
all but the graph), and copies **both policies and the source mode**. The verifier loads in
`Reference` (`crates/leverage/oce-verify/src/bind.rs:138`, `mutants.rs:156,170`); `Engine::new()`
would select `Checked` (`engine.rs:46–129`).

Each child uses the load initializers for blocks, parameter table, connector values, state words,
clock and checked workspace (`engine.rs:204–219,251–276`). It is loaded and `Running`, with a
new `FrameGeneration`, `accepted_frame_sequence = 0`, no `prev_t`, empty slot warnings,
`params_dirty = frame_tainted = false` and `durable_restore_ready = true`. `Arc::make_mut`
must detach before resume writes (`params.rs:355–369`). Child construction propagates `OcError::Load`
(registry), `Build` (construction or state limits) or `CheckedLoad` (checked initialization)
(`engine.rs:440–465`, `execution_mode.rs:24–47`).

## Binding, isolation and retention

Paths below are in `crates/leverage/oce-verify/`. Keep the subject report and original id.
After binding names and checking budgets, turn the engine from `src/bind.rs:170` into the
subject seed in `Bound`. In `validate_one`, after boundary and identity checks, form a mutant
seed for its trials only. Keeping it in `BoundMutant` until scoring was the retention alternative
rejected by the census below. Map `NotPristine` and all three child
errors through `bind::setup_failed` (`src/bind.rs:151–158`): `replay-failed` / `engine-setup`
at the document or trial/scenario path. Initial load and edit refusals keep their own codes;
a fallback reload failure is also `engine-setup` at `mutants[i]`.

Use one fresh child per distinct non-empty edit trial in first-use order, subject then mutants,
before any frame (`src/bind.rs:216–248`, `src/mutants.rs:136–161`). Start another per scenario,
apply the same passes, read `content_id()` only for non-empty edits and build new slots, source,
replay and trace (`src/run.rs:283–311,324–390`). Drop each child on completion or refusal.
Release each validation seed before validating the next mutant and the subject seed before
scoring. Release each reloaded seed after scoring that mutant and all seeds on error.
Keep the shared pairing budget, subject-pass gate and first catch in file
order (`src/run.rs:252–266`, `src/mutants.rs:278–299,335–365`).

On a completed run, CXF loads fall from at most `(1 + m) * (1 + e + s)` to `1 + m` when
seeds are retained. Under the fallback a completed run makes at most `1 + 2m` loads.
Under the rejected alternative up to 256 mutant seeds would coexist (`src/limits.rs:138–139`). **No state template:** the words
alone can cost 32 MiB per seed (`crates/oce-graph/src/lib.rs:360`). Budget retained engine
heap as `S(subject) + sum S(mutant) + max C(document)`, where `S` counts the seed's owned
allocations including its graph once, and `C` is one live child's incremental peak, including
any detached graph and overlapping resume rebuild. Measure load scratch separately.

The core PR proves `S` and `C` per document with `allocation_counter::measure` in
`crates/oce-api/tests/facade_allocation_census.rs:1–8`: record `bytes_current` with the seed
held and `bytes_max` through child creation, edits and frames.

**Retention decision (#569): use the fallback for every set.** The Reference-mode census
in `crates/leverage/oce-verify/tests/seed_retention.rs` uses the core method in `oce-api/src/run_seed_allocations.rs`.
After warmup, it measures sequential load and drop, then repeats with the seeds held in
preallocated slots. Bytes below are allocation requests, not RSS; `S` excludes the slots,
input bytes and transient load scratch. The last column includes overlapping load scratch.

| Documents | Input bytes | Sequential reload peak | Retained ΣS | Retain-all peak |
| --- | ---: | ---: | ---: | ---: |
| Eight library and alternate mutants | 66,023 | 153,876 | 85,756 | 195,538 |
| One moving mean, window 8 | 1,894 | 10,832 | 3,098 | 10,832 |
| One moving mean, window 4,194,300 | 1,900 | 33,564,104 | 3,098 | 33,564,104 |
| 256 of the near-limit windows | 486,400 | 33,564,104 | 793,088 | 34,354,094 |
| 512 leaves, window 512 | 634,240 | 4,884,450 | 818,406 | 4,884,450 |
| 180 leaves, window 8 | 222,200 | 1,250,042 | 299,782 | 1,250,042 |
| 256 of the 180-leaf graphs | 56,883,200 | 1,250,042 | 76,744,192 | 77,694,452 |

The last set fits the 67,108,864-byte input allowance but exceeds it by 9,635,328
retained bytes even before allocator rounding. Different paths may supply identical
mutant bytes; only identity with the subject is refused. Large state stays out of `S`,
as in the core census, but graph storage alone rules out retaining the set. Drop each
validation seed after its trials. Only if the subject passes, reload each scored mutant
once to seed all its scenarios. No runtime heap estimate or input-dependent policy.

*(Added 2026-12-25, issue #1279.)* The subject now has two seeds, one per execution mode, since a
seed carries the mode of the engine it came from: `into_run_seed` copies it, so one loaded document
cannot serve both. A completed run makes `2 + 2m` loads at most, and holds one more subject seed until
scoring. Mutants keep one seed, in Reference.

## Work charged

Keep `max_total_load_bytes` at **`D * (1 + e + s)`**. `D` is the subject's bytes, twice since issue
#1279, plus every supplied mutant's bytes, `e` counts distinct non-empty edit lists and `s` counts scenarios
(`src/budget.rs:93–104,121–128,257–265`, `src/edit_lists.rs:88–98`). The refusal detail
calls this equivalent fresh-load work. Charging only `D` admits
previously refused sets and ignores repeated initialization. Keep overflow, refusal order and
`too-many-load-bytes` even when scoring stops early. Test the exact limit and one byte below it.

## Evidence required before claiming bit identity

**Core PR.** Refuse each non-pristine case with the exact error and engine intact. In both
modes with non-default policies, compare children to independent loads. Edit and run A, then
create and run B: assert A detached, the seed still points to its unmodified graph, and B's
parameters, initial snapshot, id, frame bits, sequence and warnings match a fresh load. A plan
prepared on A must give `StalePreparedFrame` on B (`frame.rs:445–450`).

**Verifier PR.**

1. Keep the current reload path as a test-only oracle. Run every case in
   `tests/receipt_goldens.rs:49–98` (ten; none has `params`) through **both** paths at
   `chunk_frames = 0, 1, 7, usize::MAX`, timings absent. Require all eight
   `to_canonical_json()` byte strings per case to equal the same checked-in file, with blessing
   disabled. Retain the independent id check (`tests/receipt_goldens.rs:183–230`).
2. Run edited → unedited → differently edited → repeated **in one `run_vectors` call per
   path**. Compare reload against reuse: trial and scenario parameter bits, edited ids, frame
   times and values by bits, ordered warnings before truncation, exact refusals and receipt
   bytes. Cover two-pass thresholds, stateful clocks, a warning-producing subject and a refused
   frame followed by a clean scenario. Include first catches, survivors and `not_run`; use
   separate refusing sets for `mutant-param-refused`, `mutant-load-failed`,
   `mutant-boundary-differs` and `mutant-identical`. Count loads per document under the chosen
   retention rule and time the [short-clock cases](vector-work-budget.md#measured-costs).

## Rulings

1. **[Make the run seed a general host API in `oce-api`.][ruling]** `Engine::into_run_seed` and `RunSeed::fresh_engine` are process-local and introduce no stored format.
2. **[Land the seed in a separate core PR first.][ruling]** Prove engine-level equivalence there before `oce-verify` adopts it.
3. **[Keep `max_total_load_bytes` at `D × (1 + e + s)`.][ruling]** Relabel the charge as equivalent fresh-load work in the refusal detail at `budget.rs:263`. Receipts stay byte-identical.
4. **[Apply a 64 MiB design-time gate to retained mutant seeds.][ruling]** The verifier PR measures and decides. If the seeds cannot be kept within that bound, validate before any frame and reload each scored mutant once after the subject passes.

[ruling]: https://github.com/jscott3201/open-control-engine/pull/1001#issuecomment-7660442646
