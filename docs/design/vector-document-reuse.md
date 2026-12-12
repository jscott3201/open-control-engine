# Load each vector document once

**Proposed for owner review, issue #569.** Keep the [fresh engine per scenario](vectors.md#binding-and-running)
guarantee. Reuse the validated document, never the previous run's parameter table. An ordinary
checkpoint cannot do both jobs. This needs a separate `oce-api` PR before the verifier change.

## What a checkpoint rewinds (verified)

Source references are at `df80f1f7`, relative to `crates/oce-api/src/` here.

- `halt` opens the edit window. `set_param` stages a value and marks the table dirty. A dirty
  `resume` folds those values into the model, rebuilds blocks and state and clears `prev_t`;
  a failed rebuild leaves edits pending (`params.rs:222–224,312–315,352–417`). Both capture
  and restore refuse pending edits (`frame.rs:439–442`, `state.rs:400–405,459–475`).
- Checkpoint and durable snapshot share an image. Restore checks the executable **including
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

## Isolation (proposed)

Add a process-local, immutable **run seed** in the core PR. `Engine::into_run_seed` consumes
a pristine loaded engine; `RunSeed::fresh_engine` returns an independent running engine or a
typed error. Retain the original validated graph, schedule, I/O and load metadata. Share only
immutable data; use the load initializers for blocks, parameter table, state and checked workspace
(`engine.rs:204–219`), with a fresh frame generation, empty diagnostics and no previous tick.
Edits must detach the model before mutation (`params.rs:355–369`). This replaces the proposed
checkpoint/restore pair rather than weakening compatibility checks or adding a snapshot format.

References below are relative to `crates/leverage/oce-verify/`. Keep the subject's load report
and unedited id once. After the budget check, start each distinct non-empty edit trial from its
seed in first-use order. Validate and trial each mutant against its own seed before any frame
(`src/bind.rs:170–174,216–248,272–281`, `src/mutants.rs:136–171`). For every scenario, including
one without edits, start fresh, apply the same passes, read the edited id and build a new replay
with its own slots, source and trace (`src/run.rs:283–311,324–390`). Drop the child even on a
refusal. Preserve the shared pairing budget, subject-pass gate and first catch in file order
(`src/run.rs:252–266`, `src/mutants.rs:278–299,335–365`).

**Inference to prove:** identical initial bits and edits give identical frames and ordered
warnings, hence the same comparisons and receipt. Actual CXF loads fall from at most
`(1 + m) * (1 + e + s)` to `1 + m` on successful binding. Fewer loads need not mean less
memory: validation precedes scoring, so up to 256 mutant seeds coexist (`src/limits.rs:138–139`).
Measure peak retained bytes on small documents with large state and time the short-clock cases
from the [work-budget note](vector-work-budget.md#measured-costs). If retention cannot be bounded
acceptably, return for a ruling on reloading mutants once at scoring rather than deferring validation.

## Work charged (proposed)

Keep `max_total_load_bytes` at **`D * (1 + e + s)`**: subject plus all supplied mutant bytes
times one bind, `e` distinct non-empty edit lists and `s` scenarios (`src/budget.rs:93–104,121–128,257–265`,
`src/edit_lists.rs:88–98`). Describe it as equivalent fresh-load work. Charging only `D` admits
previously refused sets and ignores repeated initialization. Keep overflow, refusal order and
`too-many-load-bytes` even when scoring stops early. Test the exact limit and one byte below it.

## Evidence required in the implementation PR

1. Keep the current reload path as a test-only oracle. Run every case in
   `tests/receipt_goldens.rs:49–98` (now ten, including mutants, diagnostics and tolerance)
   through **both** paths at `chunk_frames = 1, 7, usize::MAX`, timings absent. Require all six
   `to_canonical_json()` byte strings per case to equal the same checked-in file, with blessing
   disabled. Retain the independent id check (`tests/receipt_goldens.rs:183–230`).
2. Compare trial and scenario parameter bits, canonical ids, every frame's time and values by
   bits, ordered diagnostics and exact refusals on subject and mutants before receipt truncation.
   Exercise edited → unedited → differently edited → repeated, two-pass thresholds, stateful
   clocks and a warning or refused frame followed by a clean run. Count actual loads at the
   facade boundary; require one per document, including unscored mutants.

**Owner decisions requested:** approve the seed contract and separate core PR, the stable
load charge, and whether a bounded second mutant load is acceptable if retention is too costly.
