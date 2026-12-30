# Project facts

Things worth knowing before you change this repo that the code does not tell you.

## The gate

```bash
bash .agents/gate.sh docs         # a docs-only PR: the always-on checks, no cargo build
bash .agents/gate.sh leverage     # crates/leverage/**, docs, the root README.md; with
                                  # `nostd` as well for crates/leverage/oce-cadence/**
bash .agents/gate.sh              # any other change: the engine lane, debug codegen
bash .agents/gate.sh full         # a pin advance, .agents/gate.sh, .config/nextest.toml or
                                  # scripts/ci/install-wasmtime.sh: adds the release-codegen
                                  # subset, the workspace suite (debug in three slices)
                                  # and doctests; also what CI executes nightly

bash .agents/gate.sh determinism  # not a row: the engine lane plus the release-codegen subset, to
                                  # reproduce a red release determinism cell on one host
```

That script is the single source of truth for gate commands. Every other document
points at it. Run it in the form above and read the real output — a summary of a
gate is a claim about a gate, and this engine controls physical equipment.

**The row your PR's paths select is batched** (owner decision of 2026-11-21): the per-PR proof is
fmt, clippy and rustdoc on the changed crates, their nextest suites and doctests, and the evidence
the issue asks for, run first-hand on the final head with the real tails pasted, and `CI OK` on the
head is the gate. Whoever is landing runs the row first-hand on `development` after every few
merges and before a release PR, and records the result in a Linear status update on the project the batch belongs to; a red
batch run is fixed forward or reverted before the next merge. A pin advance or a change to
`.agents/gate.sh`, `.config/nextest.toml` or `scripts/ci/install-wasmtime.sh` still runs `full` on
its own PR. The rows themselves come from issue #545, owner decision of 2026-11-10 (before it every
PR owed `full`, 30 minutes cold). The first four lines
above are the four rows, lightest first, and each runs everything the one before it runs.
`scripts/ci/proof-row.sh` maps changed paths to a row using the lane classifier and holds the
exact path lists, and every gate run ends by printing the row the checkout needs beside the row
it covered, so a tail that is too light says so. For a leverage change under
`crates/leverage/oce-cadence/` it also prints `also=nostd`, since pr-gate.yml runs the bare-metal
cell for it and `leverage` mode does not (issue #1270). The `full` row is a pin advance (`third_party/**`,
`tools/reference-catalog/**`, and two pin-guard files, `crates/oce-cxf/tests/third_party_manifest/**`
and `crates/oce-blocks/src/registry/catalog_guard_support.rs`), `.agents/gate.sh`, whose
`full`-only steps no lighter mode executes, and the two files only those steps exercise,
`.config/nextest.toml` and `scripts/ci/install-wasmtime.sh` (owner ruling of 2026-11-11). Those two are not the only files that write a pinned
upstream commit: `crates/oce-cxf/src/g36_catalog_guard_data.rs`, five files under
`tools/golden-gen/src/` and the `oce-vocab` generator do too (`scripts/ci/test-proof-row.sh`
holds the full list and fails when it changes). The row does not need them, because a pin advance
always moves `third_party/**`. The
owner confirmed it, and the dispatch rule below, on 2026-11-10 (comment on #545).

There is no `determinism` row any more (issue #556, owner decision of 2026-11-10). Issue #545
had one, for the core four, `oce-cxf`, `oce-api` and the four build files, because no per-PR job
ran the determinism subset under release codegen. `pr-gate.yml` runs it in all four cells again,
so those changes are ordinary engine-lane changes and owe `bash .agents/gate.sh`. The mode stays
for reproducing a red release cell locally. Four rules go with the table:

- A rebase onto `development` with no conflicts needs `CI OK` reported on the new head, not a
  local re-run. A rebase with conflicts, or a fix round, re-runs the changed crates' suites.
- No row runs every crate's suite. Run the tests of each crate the PR changes:
  `cargo nextest run -p <crate> --locked --profile ci --no-tests=fail`, and
  `cargo test -p <crate> --doc --locked` for its doctests.
- `full` is owed only by the last row. It is also what CI executes nightly.
- A change to `release-gate.yml`, or to anything else only `full` or the nightly run executes,
  also dispatches the workflow on its branch (`gh workflow run release-gate.yml --ref <branch>`)
  and waits for a green run before merging. The pull request does not list the
  checks of a dispatched run, so read its `Release OK` in the run; the merge still needs `CI OK`, from
  the `pr-gate` run of the pull request (`gh pr checks <N>`). Named, so that "anything else" is not left to the reader:
  `qemu.yml` and `scripts/ci/emulate-firmware.sh` run only nightly, in a workflow of their own,
  so a change to them runs `bash .agents/gate.sh qemu` or dispatches `qemu.yml`. `merge-gate.yml`
  can be dispatched but need not run before the merge: its one job is byte-identical to the
  Windows cell a dispatched `release-gate.yml` runs, and the checker holds that. Two files that
  only `full` exercises are in the `full` row instead (owner ruling of 2026-11-11): the
  `ci-release-workspace` profile lives in `.config/nextest.toml`, and the default destination of
  `scripts/ci/install-wasmtime.sh` is used only by `full` and `roundtrip`.

Change a command by changing [`.github/workflows/pr-gate.yml`](../.github/workflows/pr-gate.yml)
first, then the script.

## Hosting and CI

GitHub is the primary host: `origin` is `github.com/jscott3201/open-control-engine`, and branches,
PRs, reviews, issues and CI live there. CI is GitHub Actions in `.github/workflows/` on GitHub-hosted Linux
runners (plus the macOS platform cell in `pr-gate.yml` and the Windows one in `merge-gate.yml` and `release-gate.yml`): `pr-gate.yml` (per-PR, light), `merge-gate.yml` (every merge into `development`: the Windows cell, the one job no pull request runs), `release-gate.yml` (nightly against
`development`, release PRs into `main`, pushes to `main`, dispatch; heavy), `advisories.yml` (daily), `docs-pages.yml` (docs validation and the Pages
publish from `main`), `release.yml` (tag verify / manual crates.io publish) and the two manual
native-arm64 OpenModelica evidence workflows. `ci.yml` there is byte-frozen and disabled in the
repository's Actions settings — it is not the CI.

The per-PR gate runs once per change, on the PR: `pr-gate.yml` has no `push` trigger, and
`check-workflow-gates.sh` refuses one. A merge into `development` runs `merge-gate.yml` on the
merge commit instead (issues #502, #545 and #556), beside the path-filtered `docs-pages.yml`. That
run holds the one job no pull request runs and a merge should not wait a night for: the Windows
cell. (From issue #545 to issue #556 it also ran the four determinism cells and their fan-in;
those are per-PR jobs again.) Its aggregate is `Merge gate OK`, deliberately neither `CI OK` nor `Release OK`,
and it is not a required status — the commit has landed — so after merging a change that runs the
determinism lane, watch it: a red run is fixed forward or reverted before the next
determinism-lane merge. Pushes queue: a run in progress finishes and only the newest waiting run
is kept, so an older waiting run shows as cancelled.

On schedule and dispatch, `release-gate.yml` also runs the [library canary](../docs/ci-and-the-gate.md#library-canary)
against the library's development tip. Only scheduled runs and dispatches on `development`
update the `library-drift` issue; other dispatches log the result. A broken check
fails `Release OK`. Only release PRs and pushes skip that job.

The heavy set runs nightly, not per merge (issue #545): `release-gate.yml` runs the workspace
suite in debug codegen (three nextest slices, one `test-suite` job each) and in release codegen,
the doctests, the executed gate script (`gate (full)`),
cargo-deny with advisories, the light gates again, the determinism matrix and the Windows cell, against the
`development` tip every night, on manual dispatch, on every `development` → `main` release PR and
on pushes to `main`. It took about two hours per merge when it ran on each one. Before a
determinism-lane merge, check the latest nightly with
`gh run list --workflow release-gate.yml --branch development --event schedule --limit 1`:
the merge needs it not red, or its failure already being fixed forward; otherwise the red nightly
is fixed forward or reverted first. `check-workflow-gates.sh` pins each
workflow's events, branches and exact job set, and requires the three shared jobs to be identical
in both files. Each test suite runs once a night (issue #1147): `gate (full)` sets
`OCE_GATE_DELEGATE_TO=release-gate.yml`, and the script leaves its `delegable_step`s (the slices,
their coverage check, the determinism subset and `oce-cadence`'s bit golden) to the job each names. The script refuses that
variable anywhere else, so a local `full` runs every step. See
[CI and the gate](../docs/ci-and-the-gate.md#what-runs-when).

The per-PR gate has four lanes under the one `CI OK` (issues #393, #503 and #1083). Its first job classifies the
PR's changed paths with plain git and `scripts/ci/classify-changes.sh`, fail-closed: any path that
is not documentation or under `crates/leverage/` runs the determinism lane — every job that
compiles the engine — and so does any change to a gate script, workflow or tool config. No per-PR
job executes `.agents/gate.sh` any more (`gate (light)` did; `gate (full)` in `release-gate.yml`
runs it nightly). A `crates/leverage/**` change runs the leverage and section jobs beside the
always-on checks (fmt, file-size, no-secret, docs, gate fixtures, the package/authority/product
contract and changelog checks); an engine change runs it too. A change under
`crates/leverage/oce-cadence/` also runs the bare-metal cell (the classifier's `cadence` output,
issue #1270) and stays in the leverage lane. `changelog.d/**` is docs-only.
A docs-only PR skips Rust test lanes. Documentation a
test reads (`docs/cxf-composite-subset.md`, and `docs/design/vectors.md` since issue #519) is not
docs-only: it is an engine change.

The root `README.md` is its own lane (issue #503), so updating it in a landing PR no longer costs
the determinism lane. It runs one job, `facade contract and Quickstart`, which holds the two README
checks that are in no always-on job: the `readme_quickstart` byte-pin of the Quickstart against
`crates/oce-api/examples/quickstart.rs`, and the executed example. An engine change runs that job
too. Only the root file: `crates/*/README.md` is still an engine path. If you add a test or script
that reads the root README, `scripts/ci/test-classify-changes.sh` fails until its `README_CHECKS`
table names an always-on or README job that runs it.

The documentation site is `open-control-docs`, a repository of its own (issue #1376); this one keeps
the texts and `docs/site.json`. The job `docs-section` calls its workflow at a full commit and builds
the engine's section from the pull request, read-only: on every release gate, and on PRs touching
`docs/`, `site/`, `scripts/docs/` or selecting any Rust lane or the README lane. No gate mode builds
it. [The documentation section](../docs/ci-and-the-gate.md#the-documentation-section) has the local
command, who moves the commit, and the scripts of this repository that the site runs.

`CI OK` accepts a skip only when the job's lane output was `false`. Locally,
`bash .agents/gate.sh leverage` mirrors a PR confined to `crates/leverage/`, the docs and the root
README (it always runs the two README checks), and `bash .agents/gate.sh docs` a docs-only one; see
[lanes](../docs/ci-and-the-gate.md#lanes-what-a-pr-runs).

Two platform cells observe other operating systems (issue #394): macOS arm64, per PR with the
determinism lane, checks that the portable state snapshot equals Linux byte for byte; Windows, in
`merge-gate.yml` after each merge (issue #502) and nightly in `release-gate.yml`, builds the workspace and runs its suite without
the strict-bit binaries — observations, not qualification; see
[platform cells](../docs/ci-and-the-gate.md#platform-cells-macos-and-windows).

Pull requests merged on the previous host before the October 2026 move to GitHub share numbers
with GitHub PRs (#332 names two different changes). Cite GitHub PRs as `(GitHub #N)` in docs.
From 0.11.0, changes to behaviour, surface or published claims need one
[fragment](../changelog.d/README.md) per distinct impact in the same PR, citing the issue `(#N)`.
Use `**Breaking (API):**` (name the crate), `**Breaking (format):**` or `**CLI:**` as applicable.
One migration fragment can cover all breaks in a change, including CLI breaks.
Assembly links the commit instead of citing the PR.

Native strict-bit evidence is re-established on every PR: the strict-bit matrix in `pr-gate.yml`
recaptures the pinned corpus in four native Linux cells and compares them from scratch, so no
source file is bound to a stored receipt (the 35-file source-digest binding and its
`recapture-pending` status were retired with GitHub #392). `.github/workflows/ci.yml` stays
byte-frozen and disabled as the history of the retained capture archives. See
[`docs/strict-bit-evidence.md`](../docs/strict-bit-evidence.md).

## A green PR does not mean the tests passed

CI is dev-light and release-heavy, and the split is easy to misread in the
dangerous direction.

The per-PR gate into `development` runs fmt, clippy, build, rustdoc, the file-size
cap, the no-secret scan, the database-free check, the golden-gen firewall and
[hygiene job](#golden-gen-hygiene-is-ci-only-for-now), the docs job, the
[crate-suite job](#the-crate-suite-job-is-ci-only-for-now), the closed
package/feature/publication contract and its hostile controls, the gate fixtures,
the [authority index/projection and its hostile controls](../docs/authority-claims.md),
`cargo machete` — and the state-determinism tests for **`oce-api`, `oce-blocks`, and `oce-expr`**, via the
determinism matrix: four native cells per PR, x86_64 on `ubuntu-latest` and aarch64 on
`ubuntu-24.04-arm`, each in debug and release codegen.
Its fan-in job compares a populated portable engine-state snapshot byte-for-byte across
architectures and requires target-bound bytes to differ across architectures. Each architecture
then parses and refuses the other's target-bound bytes through the public restore path, natively.
The same fan-in requires the 47 compiled-schedule blobs (46 G36 and `stage_holds`) each cell encodes (`OCE_BLOB_OUT`) to be
byte-identical in all four cells (GitHub #400), and portable and target-bound bytes and the
round-trip recordings to match across debug/release codegen.
The release-codegen cells ran only after the merge from issue #502 until issue #556: a release
cell then took 11 to 18 minutes, and about three once the integration tests of four crates were
built as a few binaries each. `bash .agents/gate.sh determinism` runs the subset under release
codegen on your machine, to reproduce a red release cell; no PR owes it.
Raw facade words stay private. `scripts/ci/state_verification.py` uses an isolated
compiler cfg and target for the repository witnesses; do not export that cfg globally.
Preserve the full binaries and the exact checks, including the isolated allocator test.
Check changes to `scripts/ci/state_verification_inventory.json` against ordinary nextest
listings. Release determinism cells and the local release modes run reservation and
replay with `--release` independently of the ordinary workspace suite.
The blob round trip (issue #403) rides on the same cells: each records
`crates/oce-conformance/tests/blob_round_trip.rs` (facade against the `no_std` entry, every output,
warning and raw state word after every frame of the 47 determinism fixtures) into `OCE_ROUND_TRIP_OUT`, the
fan-in requires the four cells' recordings identical and replays the x86_64 debug recording on aarch64
through the aarch64 debug cell's archived suite, and `blob round trip (wasm32-wasip1 under wasmtime)` replays it on
`wasm32-wasip1` under the wasmtime pinned in `scripts/ci/install-wasmtime.sh`. Locally,
`bash .agents/gate.sh roundtrip` (also in `full`) records and replays on the host and on
`wasm32-wasip1`; it needs `rustup target add wasm32-wasip1` and `bash scripts/ci/install-wasmtime.sh`
and fails, not skips, without the target; it runs the installer itself, which keeps a binary
already installed only if its SHA-256 is the pinned one, and never uses another `wasmtime` from
PATH. The installer puts wasmtime in a user cache directory
(`$OCE_WASMTIME_DIR`, else `${XDG_CACHE_HOME:-$HOME/.cache}/open-control-engine/wasmtime-bin`), not
under `target/`, so the `cargo clean` at a merge boundary no longer deletes it and every worktree
shares one copy (issue #545). A behaviour change that moves a run digest moves the recording
with it. CI generates all 94 recording files on each run. The Stage fixture also has a checked-in
trace and run digest; see [the blessing commands](../docs/compiled-schedule-blob.md#the-blob-round-trip).
The standalone `cargo-deny` CI job runs `cargo deny check bans licenses sources` on every PR, and
`.agents/gate.sh` runs it too.
`advisories` is excluded from the script deliberately: it needs network and a writable
advisory-db, neither of which a sandboxed lane has, so it runs in `advisories.yml`.

The scoped `oce-conformance` strict-bit subset and four affected per-block suites also run per PR
in four native Linux architecture/codegen cells (both architectures, debug and release; this
matrix did not move), with repeat captures and an eight-capture
cross-cell comparison ([bounded evidence](../docs/strict-bit-evidence.md)). The
`oce-graph`, `oce-validate`, `oce-model`, `oce-cxf` and `oce-store` suites run per
PR too, x86_64 debug only. The remainder — and the release-codegen runs of those five — runs in
the nightly release gate. A change confined to `oce-diag` or `oce-semantics` can show a fully
green PR having executed none of its own tests, and its local proof row does not run them either.
Before claiming your tests pass, run the suites of the crates you changed
(`cargo nextest run -p <crate> --locked --profile ci --no-tests=fail`) and read the tail.

Pin-advance PRs — any change under `third_party/**` or to the pin constants — still run
`bash .agents/gate.sh full` first-hand; see the vendored README's
`## Pin-advance policy` section. It is the `full` row of the local proof (owner ruling of
2026-11-10, issue #555). The reason is not the one that README gives: the pin-guard tests already
run per PR, `oce-cxf`'s `g36_catalog_tests` in the `crate tests` job and `oce-blocks`'s
`registry::catalog_tests` in the determinism subset. What a pin advance gets only from `full`, or
from the nightly after it has landed, is
`oce-conformance`'s `conformance` binary, ten of whose modules read vendored files
(`g36_freeze_protection_heating_coil_continuous_time`, `g36_reference_frame_rate_labels` and
`g36_reference_provenance_labels`, which also reads the reference catalog;
`open_modelica_event_triggers`, `open_modelica_pulse_events`, and `open_modelica_event_pulses`,
`open_modelica_held_inputs`, `open_modelica_integrator_ramp`, `open_modelica_stage` and `open_modelica_stage_off_grid` through
`open_modelica_event_triggers`'s `vendored_source`), that crate's `clean_room` unit tests and `open_modelica_nand`
binary, which pin the vendored `Nand.mo` by path, line and equation, and the doctests.

**Confirm the checks ran.** GitHub Actions runs the whole per-PR gate on every PR, drafts
included, and `CI OK` is the one status that summarizes it. A PR with no checks is easy to
mistake for a PR with no failing checks; confirm `CI OK` actually reported, not merely that
nothing is red.

## The core four build `no_std + alloc`

`oce-model`, `oce-expr`, `oce-blocks` and `oce-graph` have `default = ["std"]` and build
`#![no_std]` with `--no-default-features --features alloc` (issue #397). In those four, write
`core::`/`alloc::` paths and import `Vec`, `String`, `Box`, `format!` and `vec!` from `alloc`; call
the crate's `math` module (which re-exports `libm`) for any `f64` method that is not in `core`
(`floor`, `ceil`, `trunc`, `round`, `sqrt`, `powi`, `mul_add`, the transcendentals — the full table is
in `TESTING.md` "Conventions"), because clippy refuses the `std` method in each core crate's `src/` tree, unit tests included
(issue #399; `tests/` files are separate crates outside the lint, where `std` serves as the oracle); use no
hash collections; and give every new dependency `default-features = false`.
A crate that depends on one of the four names `features = ["std"]` on that edge, because their
workspace entries carry `default-features = false`. The bare-metal cell (the `no-std-build` job in
`pr-gate.yml`; `bash .agents/gate.sh nostd` runs it alone, and the light gate runs it too) builds,
lints and `cargo tree`-scans them for `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` and
`wasm32-unknown-unknown` (`scripts/ci/check-no-std.sh`; a dependency that turns `std` on fails the
scan even where it compiles); the scripts install nothing, so add the three targets once with
`rustup target add`. The same job checks the `no_std` `oce-graph` closure
(`scripts/ci/check-no-std-entry-closure.sh`), runs `oce-graph`'s `blob_execution` and
`blob_state_words` suites against the `no_std + alloc` build, and builds the firmware image (next
section). See [the architecture](../docs/architecture.md#no_std--alloc-the-core-four).

`oce-cadence` is the one leverage crate built for a bare-metal host: `#![no_std]` with no
dependencies and no features, so it needs neither `std` nor `alloc`. `check-no-std.sh` holds each
crate's cargo flags in one table and builds, lints and scans `oce-cadence` with none (issue #1270).
Its bit golden (`tests/instant_golden.rs`) runs in every determinism cell, debug and release, and
in the macOS cell.

## The firmware image has a size budget, and runs only nightly

The firmware's 64 KiB allocator is sized for the embedded 5,299-byte
`multizone_vav_supply_fan` blob only. Larger corpus blobs can exhaust it in reference decode
before a checked-frame candidate is even requested.

`firmware/link` (package `oce-firmware-link`, `publish = false`, a workspace member through the
`firmware/*` glob) links the core four into a bare-metal image that runs the
`multizone_vav_supply_fan` blob golden for 160 frames (issue #402). Per PR,
`scripts/ci/check-firmware-link.sh` builds it for `thumbv7em-none-eabihf` and
`riscv32imac-unknown-none-elf` with the root `firmware` profile and holds each ELF to
`firmware/link/size-budget.toml`; a change that grows the core can fail that budget. Raise a budget
only deliberately: `bash scripts/ci/check-firmware-link.sh --suggest` prints measured + 12 %, and
the PR says what grew. The image is executed only by `qemu.yml`, nightly and outside `CI OK`
(`bash .agents/gate.sh qemu` locally; needs `qemu-system-arm` and `qemu-system-riscv32`), which
diffs its per-frame run digests against the host reference runner
(`cargo run -p oce-firmware-link --bin blob-frames`). A change to a fixture's run digest in
`blob_frame_digests.tsv` moves the image's expected output with it: nothing else to bless. The
firmware lib and bin roots carry `#![forbid(unsafe_code)]` (`check-workflow-gates.sh` checks it).
A workspace copy (`test-math-lint.sh`, `test-check-no-std.sh`) must copy `firmware/` too, or
`--locked` fails on the lockfile's `oce-firmware-link` entry.

The core four use no hash collections at all: use `BTreeMap`, `BTreeSet`, `BinaryHeap` or a sorted
`Vec` (issue #398). Two things enforce this. The `clippy.toml` `disallowed-types` block refuses
`std`'s hash types; it is allowed workspace-wide and denied in each core crate root, so the `std`
crates keep their lookup maps. `crates/oce-api/tests/core_crates_hash_free.rs` also refuses
`hashbrown`, `ahash`, `indexmap` and similar crates, and checks that the lint wiring is still in
place. Outside the core, `clippy::iter_over_hash_type` is denied workspace-wide, so a `for` loop
over a `HashMap`/`HashSet` needs an `#[expect]` with a reason. The order-leak test is
`crates/oce-api/tests/hash_order_independence.rs`: it runs the G36 corpus on 20 independently
seeded threads and byte-compares every output.

## Compiled-schedule blob goldens move with the engine version

`crates/oce-api/tests/fixtures/blob/` holds one `OCEB` blob per G36 catalog fixture (46) and
`class_signatures.tsv`, the per-class signature hash of every registered class (GitHub #400).
`tests/blob_goldens.rs` re-encodes and compares them byte for byte. Beside it,
`tests/fixtures/blob_summary/` holds one `.json` per blob: what `oce_api::inspect_blob` reports
for it (issue #448), compared byte for byte by the same binary. A summary moves when its blob's
engine version, content id, class table, a class hash, a block's state length or initial-state
CRC, or an I/O path does, and the same switch re-blesses both. One more blob,
`tests/fixtures/blob_declared_period.oceb`, records a declared frame period (issue #1313); it is
outside the 46 and the determinism matrix, and the same test binary and switch own it. Four kinds of
change move them, deliberately:

- **A workspace version bump.** The header carries the encoder's engine version and the decoder
  accepts only its own, so every blob changes (header and CRC only) when `workspace.package.version`
  does. Regenerate them in the version-bump PR.
- **A class signature change.** A port, a parameter rule, a literal default, the state layout or a
  flag of any class changes `class_signatures.tsv`, and every blob that uses the class. A derived
  default's formula text does not.
- **A format change.** `FORMAT_VERSION` in `oce_graph::blob` stays 1 until 1.0.0 (issue #509): the
  layout changes in place, and the first such change after a release tag bumps the workspace
  version in the same PR, because the engine version in the header is what refuses a blob of the
  earlier layout. `tests/blob_old_layout.rs` keeps one release-0.4.0 blob unblessed to prove it.
- **A canonical content id change.** The header carries the loaded model's `oce:canon1:` digest
  (GitHub #470), so a change to the id's encoding or meaning (a new graph record, say) or to
  anything it covers moves every affected blob header and the content-id pin together. The tag stays
  `oce:canon1:` before 1.0.0: an encoding change re-stamps the ids in place, and the engine version
  tells the layouts apart.

Regenerate with `OCE_BLESS_BLOB=1 cargo test -p oce-api --test blob_goldens --locked`, run it again
without the switch, and say in the PR which files moved and why. The blob decoder lives in
`oce-graph` (`no_std`), so a decoder change also has to pass the `no-std-build` mirror.

## The content-id pin moves with the canonical ids

`crates/oce-api/tests/fixtures/content_id/pin.tsv` pins the canonical content id of each of the 47
corpus documents (GitHub #470), one `<content id> TAB <source path>` line each. It holds current ids
only: the retired-id column went with issue #509, and nothing in this repo maps one id scheme to
another. Its owner test, `crates/oce-api/tests/content_id_pin.rs`, regenerates the whole file
and compares it; regenerate with
`OCE_BLESS=1 cargo nextest run -p oce-api --test content_id_pin`, run it again without the
switch, and say in the PR which ids moved and why. Its `# Engine version:` line moves with a
workspace version bump.

`class_identities.tsv` beside it pins every catalog class's identity hash
(`oce_blocks::class_identity_hash`, issue #1234), the hash a content id records for a block's
class; the same test file and switch own it. A content id does not cover a class's state layout,
so a change to a state layout moves neither file (the blobs and `class_signatures.tsv` move
instead); a change to a class's ports, parameter rules or defaults moves that class's row here and
the id of every document that holds the class, in the pin and wherever else an id is recorded
(receipts under `oce-verify`, CLI transcripts, `oce-diff` comparisons, blob headers and
summaries, hand-pinned ids in tests).

## Formats stay at revision 1, and the workspace version separates layouts

Every format and schema the project defines stays at revision 1 until 1.0.0 (owner ruling,
2026-11-09, issue #509): the OCEB blob format, the state snapshot format and execution-state ABI,
the compatibility descriptor, every contract descriptor under `crates/oce-api/contracts/`, the
replay record and trace, `OCECANON` and its id tag `oce:canon1:`, and each stateful class's
`state_contract_revision`. A format changes in place and its goldens are re-blessed.

That makes the engine version the only field that tells two layouts apart. The blob header, the
state snapshot header and the descriptor's `oce-api-version` line carry it. A blob and a snapshot
are each accepted only by the engine version that wrote them (issue #530): both headers hold the
major, minor and patch of one constant, `oce_graph::blob::ENGINE_VERSION` (a pre-release suffix
is not recorded, so `0.5.0-rc.1` and `0.5.0` write and accept the same bytes), and a decoder
refuses any other with `EngineVersionMismatch`, on `BlobError` and on `EngineStateError`. Both
decoders make that check straight after the format revision (the blob reads its profile, and the
snapshot its execution-state ABI revision, on the way without checking it) and check nothing
further in another version's bytes, so a foreign artefact reports its version before any length
or integrity fault (issue #535;
[which refusal wins](../docs/compiled-schedule-blob.md#which-refusal-wins)). The snapshot's
program identity and trailer both cover the field, as the blob's CRC does. `state_contract_revision`
and the `oce:canon1:` tag stay at 1 like every other revision, so the engine version separates
their meanings too. So the first PR after a
release tag that changes a format's bytes or meaning does three things: it bumps
`workspace.package.version` on `development` to the next milestone's version, if it is not bumped
already; it re-blesses; and it includes a test that an artefact of the previous layout is refused
with a typed error (`tests/blob_old_layout.rs` and `tests/state_old_layout.rs` are the pattern;
`tests/engine_0_5_0_artefacts.rs` is the one for a change of meaning with no change of layout,
issue #683, with a 0.5.0 blob and a 0.5.0 snapshot; `tests/engine_0_6_0_artefacts.rs` is the one
for a state layout that grew a word, issue #835, with a 0.6.0 blob and a 0.6.0 snapshot, and keeps
a second 0.6.0 snapshot, of a `Stage` whose state words changed meaning in the same version, issue
#874; `tests/engine_0_7_0_artefacts.rs` keeps the release-0.7.0 blob and snapshot for the
version-only bump ahead of issue #919; `tests/engine_0_8_0_artefacts.rs` does the same for
release 0.8.0 ahead of the API pass, issue #949; `tests/engine_0_9_0_artefacts.rs` covers
release 0.9.0 for library integration, issue #984; `tests/engine_0_10_0_artefacts.rs`
covers release 0.10.0 for the bare `-0` change of meaning, issue #719;
`tests/engine_0_11_0_artefacts.rs` covers release 0.11.0 for connector agreement, issue #829;
`tests/engine_0_12_0_artefacts.rs` covers release 0.12.0 for the 0.13.0 bump, issue #1197;
`tests/engine_0_13_0_artefacts.rs` covers release 0.13.0 for the held inputs, issue #1212, and for
the snapshot without names, issue #1261, whose layout alone refuses the old one when both carry this
version).
A version bump is not a release: it cuts no tag
and leaves the unreleased fragments in `changelog.d/`. It moves `Cargo.toml`
(`workspace.package.version` and the `version` of each of the 11 workspace crates under
`[workspace.dependencies]`) and `Cargo.lock`, the 47 determinism blob goldens and
`blob_declared_period.oceb` (version bytes and CRC), the Stage trace header (the new blob hash), and the 46 G36 summaries under `blob_summary/`
(the `engine_version` line). After the blob bless, regenerate the Stage trace and digest with
`CARGO_TARGET_DIR=target/state-verification RUSTFLAGS="--cfg oce_state_verification" OCE_BLESS_FRAME_DIGESTS=1 cargo test -p oce-conformance --locked --test blob_round_trip
the_recorded_firings_cover_both_sides_of_the_summed_clock_boundary`; do not run this unfiltered.
The version bump also moves `compatibility.txt` and `compatibility_export.txt`, the content-id pin's
`# Engine version:` line (`content_id/pin.tsv`), the header table's engine-version row and the
worked hex in `docs/design/compiled-schedule-blob.md`, the sentences in the root `README.md` and in
`docs/status-and-roadmap.md` that name the version `development` carries (also check the untested
version examples in `docs/state-compatibility.md` and `docs/design/vectors.md`), and the version literals in
`blob_goldens.rs`, `compatibility.rs`, `compatibility_tests.rs`, `replay_codec.rs`,
`scripts/ci/test-check-no-std.sh` and `scripts/ci/test-leverage-members.sh`. If the version
gains a digit, or the execution-profile label changes length, update the hand-counted descriptor
and record lengths in `tests/replay.rs`.
It also moves the
inline state pins in `crates/oce-api/src/tests/`, because a snapshot's header, program identity
and trailer carry the version: the empty-model bytes and identity in `state_tests.rs` and the
portable-vector checksums and identity in `state_format_golden_tests.rs`. Each failing assertion prints the new
value; the vectors beside the checksums are built there without the codec, so copy the values in
and run the tests again. The snapshot fixtures under `crates/oce-api/tests/fixtures/`
(`state_unstamped.hex`, `state_revision_two.hex`, `state_legacy.hex`, `state_engine_0_5_0.hex`,
`state_engine_0_6_0.hex`, `state_engine_0_6_0_stage.hex`, `state_engine_0_7_0.hex`,
`state_engine_0_8_0.hex`, `state_engine_0_9_0.hex`, `state_engine_0_10_0.hex`,
`state_engine_0_11_0.hex`, `state_engine_0_12_0.hex`, `state_engine_0_13_0.hex`,
`state_before_settled_rule.hex`) and the blobs beside them
(`blob_legacy.oceb`, `blob_engine_0_5_0.oceb`, `blob_engine_0_6_0.oceb`, `blob_engine_0_7_0.oceb`,
`blob_engine_0_8_0.oceb`, `blob_engine_0_9_0.oceb`, `blob_engine_0_10_0.oceb`,
`blob_engine_0_11_0.oceb`, `blob_engine_0_12_0.oceb`, `blob_engine_0_13_0.oceb`, and the three
0.6.0 development blobs kept for another refusal,
`blob_trigger_scheduled_after_its_reader.oceb`,
`blob_triggered_sampler_pre_trigger_false.oceb` and `blob_matrix_gain_with_counts.oceb`) are
artefacts of earlier layouts or versions and never move. A test that keeps a frozen blob to
show a refusal other than its version restamps it in memory after the bump
(`support/blob_image.rs`, `restamped`), so the refusal it observes stays the one it is about. A bump also moves the "another version" literals so
they stay different from the current one (`compatibility_tests.rs` names the next minor), and
the version-field arithmetic in `state_old_layout.rs` and `docs/state-compatibility.md` (the body
length whose low six bytes spell the version: 917,504 for 0.14.0). It also moves the golden receipts under
`crates/leverage/oce-verify/tests/fixtures/receipts/`, whose `engine_version` is inside the hashed
part of every `receipt_id` (vectors note decision 33):
`OCE_BLESS_VERIFY=1 cargo nextest run -p oce-verify`, then again without the switch. The same
switch moves the commissioning receipts under
`tests/fixtures/commissioning/`. Their ids are also pinned from outside the crate, and no switch
writes those pins: after the bless, run `python3 -I commissioning/run/derive_run.py
commissioning/run > commissioning/run/oracle.txt` and the same with `change-of-value` into
`change_of_value/oracle.txt` (from `crates/leverage/oce-verify/tests/fixtures/`), and copy
what `python3 -I derive_canonical.py --receipt <golden>` prints for the four
`tolerance_*.receipt.json` into `tests/receipt_goldens.rs` and for
`commissioning/building33/receipts/day.receipt.json` into `tests/commissioning/building_33_day.rs`.
`tests/commissioning/run_freshness.rs` pins `freshness.receipt.json`'s id inline before it blesses
the file, so set the new id there first (the failing assertion prints it), bless again, and check
it with `derive_canonical.py`.
`commissioning/building33/cooling_coil_valve.cxf.json` is `oce emit`'s output for the authored
text beside it, so its `S231:translationSoftwareVersion` moves by hand
(`oce-cli`'s `building_33_commission.rs` compares it), and `run_receipts.rs` names the version.

Every exported and emitted CXF document carries the workspace version too, in the
translation-software label on its root node (`S231:translationSoftwareVersion`, GitHub #527), so
a version bump also moves every pin of exported or emitted bytes:

- the nine export goldens under `crates/oce-cxf/tests/fixtures/export/`
  (`OCE_BLESS=1 cargo nextest run -p oce-cxf --test export_golden`);
- `crates/oce-cxf/tests/fixtures/expectations/g36_boundary_input_allowed_delta.golden`
  (`OCE_BLESS=1 cargo nextest run -p oce-cxf --test export_declared_input_attrs`) and
  `g36_export_content.txt` beside it
  (`OCE_BLESS=1 cargo nextest run -p oce-api --test export_content_oracle`), all 47 records each;
- the three inline export digests in `crates/oce-api/tests/export_cxf.rs` (each failing assertion
  prints the new value);
- the six emit goldens under `crates/leverage/oce-author/tests/fixtures/emit/`
  (`OCE_BLESS_AUTHOR=1 cargo nextest run -p oce-author`);
- the CLI emit, verify and fetch transcripts (`OCE_BLESS_CLI=1 cargo nextest run -p oce-cli`).
  A longer version changes emitted byte counts and boundary-input record lengths, too.
  The successful fetch pins the SHA-256 of a synthetic index whose manifest covers the emitted
  documents and receipt.

Run each again without the switch. Only the version and values derived from it move. No content id and no
blob golden moves for this reason: nothing reads the label back. The two unblessed documents
under `crates/oce-cxf/tests/fixtures/previous_layout/` and
`crates/leverage/oce-author/tests/fixtures/previous_layout/` are release-0.4.0 artefacts bound to
the namespace the engine wrote then, kept to prove they are refused; they never move.

## The class-ports golden moves with port names, descriptions and parameters

`crates/oce-blocks/tests/fixtures/class_ports.golden.txt` pins the contract port names of every
registered class (GitHub #440): at the empty parameter table, for every width-driven class at widths
1, 2 and the maximum, and for the three `TimeTable` shapes, plus every class description and every
parameter's type, default and settable flag. A new class, a port, a parameter default or a
description moves it.
Regenerate with `OCE_BLESS_CLASS_PORTS=1 cargo nextest run -p oce-blocks --test class_ports`, run
it again without the switch, and say in the PR which lines moved and why. It is separate from the
revision-1 catalog, whose bytes (`crates/oce-api/contracts/catalog.json`) and content id do not
move with it.

## The previous-time class recordings move only with a class's response

`crates/oce-api/tests/fixtures/previous_time_class_bits/*.tsv` are 22 recordings, one per case,
of the 15 classes that stored a previous-time word when they were recorded (issue #1164): every
input and output of 55
frames as hex bits, with the class's other state words after each frame, through the facade,
across a snapshot restore, a checkpoint rewind and a `resume`. They were recorded against the sources before the frame driver computed any step
(issue #1230; three branches of the Reals classes were added at the base of issue #1232, with
those classes still unchanged), and the steps that retired the words (issues #1231 and #1232)
left them byte-identical. Their owner test is `crates/oce-api/tests/previous_time_class_bits.rs`, a module
of the `facade` binary; its module doc gives the recording procedure. Regenerate with
`OCE_BLESS_PREVIOUS_TIME_CLASS_BITS=1 cargo nextest run -p oce-api --test facade -E 'test(previous_time_class_bits)'`
only when a change is meant to move a class's response, run it again without the switch, and say
in the PR which files moved and why.

## The `oce-author` goldens and schema move with the authoring surface

`crates/leverage/oce-author/schema/sequence.schema.json` is the published wire-form JSON Schema
(derived with `schemars` from the wire DTOs, the `class` enum from the catalog's non-reserved class
paths, issue #463; a sequence parameter's `type` enum from `oce_api::enumeration_types()`, issue
#492, so a new enumeration row in the facade table moves it). `tests/schema_pinned.rs`
regenerates it and compares byte for byte, and walks it for keywords outside the strict profile. `tests/fixtures/wire/*.json` are canonical wire bundles
(each must round-trip byte for byte) and `tests/fixtures/findings/*.tsv` the stage-1 finding list of
each. A DTO doc comment, a catalog class, a finding message or the canonical writer moves them.
Regenerate with `OCE_BLESS_AUTHOR=1 cargo nextest run -p oce-author`, run it again without the
switch, and say in the PR which files moved and why. Nothing else rewrites them.
`tests/fixtures/emit/*.cxf.json` are the emitter's byte goldens (issue #464): the worked example,
the every-element sequence and four of the 40 corpus fixtures the importer reads, each emitted under the
default namespace. They are named `.cxf.json`, not `.jsonld`, because `oce-cxf`'s
`parameter_grounding_corpus` test pins the count of every tracked `.jsonld` file in the workspace and
pins each one's import; a leverage golden must not move an engine census. The emitter's layout or
writer, a catalog change (port names, parameter types, enumeration members) or the fixed class base
moves them; the same bless switch regenerates them, and every one must still load warning-free.
`tests/fixtures/text/*.oce` are the canonical text of every wire bundle and of the same four
imported corpus fixtures, and `tests/fixtures/text/fmt/*.out.oce` the `fmt` output of the hand-written
`*.in.oce` inputs beside them (comment and blank-line preservation; issue #482); the printer's
spelling, a catalog change to an array template or a bundle moves them, and the same
`OCE_BLESS_AUTHOR` switch regenerates them (the `*.in.oce` inputs are hand-written, never blessed).
`tests/fixtures/v0/` holds the frozen prototype's three v0 golden pairs (`*.graph.json`,
`*.cxf.json`), copied verbatim from its repository at a pinned commit (`PROVENANCE.md` there):
never blessed and never edited, with one recorded exception: the `S231` context IRI of the three
CXF files was rebound when the engine stopped reading the earlier namespace (GitHub #527;
`PROVENANCE.md` has the source digest beside the new one). The prototype's `.cxf.jsonld` files are renamed `.cxf.json` for the
same census reason as the emit goldens; re-copy them only with the provenance record. The `*.import.txt`
beside them are this crate's goldens of what `import_graph_v0` makes of each graph (the report and
the canonical text) and regenerate with the same switch.
`tests/fixtures/note/text_example.oce` is the note's worked text example, copied by hand like the
wire example below.
`tests/fixtures/note/wire_example.json` is the JSON block of the authoring note's "Wire form"
section copied verbatim (a test that read `docs/design/` would put the note on the classifier's
test-read list); when that block changes, copy it again by hand.

## The `oce` CLI transcripts move with every message they print

`crates/leverage/oce-cli/tests/fixtures/runs/*.txt` pin each golden run of the `oce` binary
(issue #489): its exit status, stdout (the JSON report or the command's document: CXF, canonical
text, a catalog or vocabulary listing) and stderr (clap's message, or the `--render always`
rendering), one transcript per subcommand and outcome class, plus `--help` of every command. They
read the `oce-author` fixtures in place, so anything that moves an `oce-author` golden, a finding or
parse message, a catalog description, parameter or port name (`catalog_list`, `catalog_class*`), a
`clap` upgrade or a flag's doc comment (the `help_*` transcripts) moves them too. Since issue #500
`oce catalog CLASS` also prints the block vocabulary, so the `catalog_*` transcripts of a described
class move with `oce-vocab`'s two data files (a description, a unit, a note), with a catalog
parameter rule (the `range` lines are rendered from `param_rules`) and with the pinned Buildings
commit (the links); `vocab_text` and `vocab_json` move with `oce_vocab::SCALE_FACTORS`. Regenerate with
`OCE_BLESS_CLI=1 cargo nextest run -p oce-cli`, run it again without the switch, and say in the PR
which transcripts moved and why. `tests/report_shape.rs` holds every report transcript to the
README's contract (sorted keys, `ok` iff exit 0, `errors` iff exit 2, no absolute path), so a
blessed transcript that breaks the contract still fails. Since issue #522 the `verify_*`
transcripts embed `oce-verify` receipts, which carry the engine version: a workspace version bump,
or anything that moves an `oce-verify` golden receipt, moves them too. `tests/replay_gate.rs`
compares the binary's stdout with `oce-verify`'s golden receipts in place, so it fails until those
are re-blessed in `oce-verify`. The `verify_out_*` and `verify_commission_out_fail` transcripts
carry the receipt id alone; `tests/fixtures/commission/fail_bounds_files.txt` embeds the receipt
beside the bounds files. Since issue #664 the `verify_commission_*` transcripts run over a
scratch copy of `oce-verify`'s commissioning run fixture (`tests/fixtures/commissioning/run/`),
and `tests/commission_runs.rs` and `tests/commission_files.rs` hold the binary's receipts and
`errors.csv` files to that fixture's golden receipts and exceedance columns: anything that moves
one of those goldens moves these transcripts and fails those tests until both are re-blessed.

Since issue #514 a new CXF fixture in any crate moves this crate too. `tests/import_corpus.rs`
runs `oce import`, then `oce emit` and `oce id`, over every `.jsonld` and `.cxf.json` file git
tracks under `crates/` and writes one row per document (its class, the class's detail, the
importer's dropped and normalised counts, the path) to `tests/fixtures/import_corpus.tsv` or
the separate `nested_boundary_import.tsv` and `conditional_driver_import.tsv` ledgers. So
adding, removing or renaming a tracked CXF fixture in a crate fails that test until the table is
re-blessed: `git add` the fixture (the corpus is `git ls-files`), run
`OCE_BLESS_CLI=1 cargo nextest run -p oce-cli --test import_corpus`, run it again without the
switch, read the new row and say in the PR what class the fixture landed in. Nothing else is
edited by hand: the test counts the G36 catalog's split (40 import, 6 refused), which moves
only when the importer's subset does. `third_party/` is not walked, so a pin advance does not
touch this test. The run fails, and a bless does not help, when a round trip's content id
differs from the original: both authoring forms preserve the local root qualifier. The separate
47th document, `member_list_interface`, is refused as `instance-member`. A change to what the importer accepts, to the emitter or to the
content id moves rows the same way. (Until issue #683 an Integer literal on a Real parameter was
a second known reason, with a class of its own; the engine holds such a literal as a Real since
0.6.0, so both spellings have one id.) The `import_*` transcripts read G36
corpus fixtures and `oce-cxf` contract fixtures in place, so an edit to one of those moves its
transcript. So do the `check_*` transcripts (issue #574), which also read `oce-api`'s
`pass_through.jsonld` and AHU-0016 rule and print every key of the load report, so a change to a
port's labels, a parameter's value or a load warning of those documents moves them too;
`tests/check_files.rs` holds `oce check` to the facade over every tracked CXF document, so a new
fixture is checked there without an edit.

## The `oce-vocab` data files move with catalog names and the vendored CXF-Core

`crates/leverage/oce-vocab/data/generated.json` is regenerated and compared byte for byte by the
crate's own test (issue #499): it is the vendored
`third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld` projected through the catalog's
names. A new, renamed or removed class, port or parameter moves it (and fails the generator by
name until upstream has text for it or `curated.json` does), and so does a pin advance that
changes an upstream description or unit. Regenerate with
`OCE_BLESS=1 cargo nextest run -p oce-vocab`, run it again without the switch, and say in the PR
which entries moved and why. `data/curated.json` is written by hand and never blessed; the reader
refuses it unless it is in the canonical spelling. A new width-driven or positional class needs a
row in `tests/vocabulary/widths.rs`, and a new `loop`, `port-order`, `convention` or `pitfall`
note needs its case in `tests/vocabulary/engine_agreement.rs`. A new `CatalogRule` kind does not
compile in `oce-vocab` until `src/range.rs` renders it or lists it as type, shape or structure,
and it needs its row in `tests/vocabulary/ranges.rs` (which also pins how many parameters have a
range, so a new bound on any class moves that count). Vendoring a new `CXF-Core.jsonld`
is a pin advance: it also moves the vendored README's digest row, the hash manifest and its
tree-SHA constant, and `oce-cxf`'s `fixture_corpus_import.txt` line for the file.

## The `oce-verify` schema is blessed; its canonical goldens are derived by hand

`crates/leverage/oce-verify/schema/vectors.schema.json` is the published JSON Schema of the vector
format `oce/vectors/v1` (issue #519), derived with `schemars` from the reader's shapes in
`src/dto.rs`. `tests/schema_pinned.rs` regenerates it and compares byte for byte, and walks it for
keywords outside the strict profile; `tests/schema_conformance.rs` holds each closed object's keys
to the keys the reader knows, so a key added to a shape needs its arm in `src/decode.rs` and its
row in that test's `OBJECTS` table. A shape or a doc comment in `src/dto.rs` moves the schema.
Regenerate with `OCE_BLESS_VERIFY=1 cargo nextest run -p oce-verify`, run it again without the
switch, and say in the PR what moved and why. That switch rewrites the schema, the golden
receipts, the funnel port's bit goldens and the two trend-source goldens under
`tests/fixtures/commissioning/trends/` (`merged.golden.txt`, `controller_output.golden.txt`;
issue #660), and nothing else. That directory's `trends_oracle.txt` is written by hand-run
`derive_trends.py` and never blessed.

`tests/fixtures/receipts/*.receipt.json` are the golden receipts (issue #520): the pass receipts of
the two in-repo library rules (vectors, mutants and `graph.cxf.jsonld` subjects read in place from
`crates/oce-api/tests/fixtures/library_rules/`), a fail receipt and a `no_data` receipt from the
hand-edited sets beside them, and AHU-0016's receipt with its three mutants (issue #521).
`tests/receipt_goldens.rs` compares them byte for byte and checks each `receipt_id` against a
second FNV-1a-128 over the golden's own text. A receipt embeds the engine version and its
subject's content id, and the mutant receipt each mutant's digest and content id, so the same
switch re-blesses all five in these cases:
- a workspace version bump;
- a change to either rule's CXF or vectors;
- a change to the receipt's writer or fields;
- any engine change that moves either rule's outputs or a mutant's.

`tests/fixtures/AHU-0016/` (an alternate mutant list, two hand edits and the library's
`no_persistence` copied as `.cxf.json`) is never blessed. `tests/mutant_mode.rs`
holds the set's clock and scenarios equal to the facade's copy, so a change to that copy fails
the suite until the fixture follows. It also checks the shared mutant byte for byte.

`tests/fixtures/canonical/*.json` (the canonical forms of the two in-repo library rules' vector
files and of `tests/fixtures/sets/every_field.json`) and the `spec_id` literals in
`tests/canonical_form.rs` are **never blessed**: they come from
`tests/fixtures/derive_canonical.py`, a second implementation of the canonical form and of
FNV-1a-128 that shares no code with the crate, run by hand (the fixtures README has the three
commands). The canonical writer or number spelling, or either `vectors.json` under
`crates/oce-api/tests/fixtures/library_rules/`, moves them. The format stays `v1` until 1.0.0, so
a change to it rewrites those two `vectors.json` files, their SHA-256 rows in that directory's
README and these goldens in the same PR; `crates/oce-api/tests/library_rule_state_continuation.rs`
keeps its own small reader of the shape, because an engine crate cannot depend on a leverage crate.
`tests/fixtures/note/worked_example.json` is the JSON block of the vectors note's "The vector
format" section, and `tests/closed_objects.rs` reads the note and holds the two equal byte for
byte, which is why `scripts/ci/classify-changes.sh` lists `docs/design/vectors.md` as a document a
test reads (an edit to the note runs the determinism lane); copy the block again when it changes. A new `VectorErrorKind`
does not build until `VECTOR_ERROR_CODES` lists its code in order, and needs its case in
`tests/error_codes.rs`.

`tests/fixtures/commissioning/` holds the commissioning readers' fixtures (issue #658), and none
of them is blessed either. `listing_12_1.json` and `listing_12_2.json` are OBC §12.7 Listings
12.1 and 12.2 verbatim (the directory's README records the page and the day it was read), and
`tests/commissioning/listings.rs` pins their bytes: never edit them. `building_33.json` is the
JSON block of the commissioning note's worked spec, copied by hand, as `oce-author`'s
`wire_example.json` is: no test reads that note, so it is not on the classifier's test-read list,
and when the block changes the fixture is copied again. `canonical/*.json` and the `spec_id`
literals in `tests/commissioning/canonical_form.rs` come from
`tests/fixtures/commissioning/derive_canonical.py`, a second implementation run by hand; the
canonical writer, the number spelling, the comment rule or a fixture moves them. A new
`SpecErrorKind` does not build until `SPEC_ERROR_CODES` lists its code in order, and needs its
case in `tests/commissioning/error_codes.rs`. `tests/commissioning/` is one test binary: a new
file there is a `mod` line in its `main.rs`, in name order, and a test fails on a file that is
not declared.

## The funnel port carries funnel's licence

`crates/leverage/oce-verify/src/funnel/` is a statement-by-statement port of LBNL funnel's C, so
it is a derived work under funnel's licence (3-clause BSD with LBNL's enhancements clause), not
only under this repository's. `crates/leverage/oce-verify/LICENSE-funnel` is that licence and
copyright notice, verbatim; the module header and the funnel entry of the root
`THIRD-PARTY-NOTICES.md` (which the root README's licence section points to) point to it.
Keep the three together when the module moves, and the fourth with them: `oce-verify`'s `license`
field is `(MIT OR Apache-2.0) AND BSD-3-Clause-LBNL`, stated in the manifest rather than inherited
from the workspace (issue #703), with no `license-file` beside it, since the expression is
standard SPDX and Cargo wants one of the two. `BSD-3-Clause-LBNL` is the SPDX identifier of
funnel's licence: `LICENSE-funnel` from "Redistribution and use" to its end is the SPDX text, with
the sections numbered. `deny.toml` allows the identifier through `[licenses] exceptions` for the
crate `oce-verify` alone, never in `allow`, so `cargo deny check licenses` (the `cargo-deny` job)
fails if another crate, a registry dependency included, declares it, and fails if the exception
is dropped while the field stays. That check reads each crate's own field and nothing transitive:
`oce-cli`, which depends on `oce-verify`, keeps the workspace's `MIT OR Apache-2.0`. Nothing checks
that the field matches the sources: the package policy has no licence rule, so a module that moves
to another crate takes the field and the exception's crate name with it by hand.

## The funnel fixture is captured, not blessed; only its bit goldens are

`crates/leverage/oce-verify/tests/fixtures/funnel/` is the differential fixture of the funnel port
(issue #655): funnel's own 17 test directories and a hostile set, with what the pinned
`pyfunnel==2.1.1` wrote for each under `expected/`, and glibc's `%.16g` of 4,792 doubles under
`printf/`. Those come from `capture/capture.sh`, run by hand on x86_64 Linux (the wheel's library
there has no fused multiply-add), and are regenerated **only by an issue that says so**; no CI job
runs Python or installs pyfunnel, and no switch rewrites them. The comparison is `%.16g` text
equality, byte for byte, with no numeric tolerance: if the port stops matching, the port is wrong.

`funnel/golden/*.txt` are different: the port's own five curves per case as hex bits, written by
`OCE_BLESS_VERIFY` like the receipts. A change to the port's arithmetic moves them; bless them
only after the differential test passes, and say in the PR which cases moved and why.

`tests/fixtures/aligned_grid/conformance/*.txt` are the bounds `oce-conformance` builds for the
smaller cases, as bits, taken once with `aligned_grid/capture/conformance_bounds.rs` (run as an
example of that crate, by hand). `oce-verify` copies that envelope and may not depend on the
crate, so these goldens are what holds the copy to the original; they are never blessed. Adding
a hostile case moves three pinned counts (`tests/support/funnel_cases.rs`,
`tests/funnel_differential.rs`, `tests/aligned_grid.rs`) and the fixture README's tables. Four of
upstream's input files end their lines with CRLF, so the fixture has a `.gitattributes` that
marks `upstream/` and `expected/` as bytes.

## The `oce-diff` goldens move with the catalog and the diff's own surface

`crates/leverage/oce-diff/tests/fixtures/examples/` holds five pairs of authoring text
(`*.base.oce`, `*.head.oce`: the diff note's three worked examples, the literal variant of the
first, and `every_kind`, whose diff holds every kind of every section) and three goldens for each:
the diff as JSON, as text and as a Markdown table (`*.diff.json`, `*.diff.txt`, `*.diff.md`; issue
#665). `tests/example_goldens.rs` compares them byte for byte. The pairs are written by hand and
never blessed. The goldens move in three cases:

- a catalog change of any kind: every diff records `oce_api::catalog_content_id`, so the
  `catalog` line of all five JSON goldens moves, and nothing else does unless a literal default
  or a parameter type the pairs rest on moved too;
- a change to the diff's data (a field, a kind, the sort) or to what it reports;
- a change to a renderer's template.

Regenerate with `OCE_BLESS_DIFF=1 cargo nextest run -p oce-diff`, run it again without the switch,
and say in the PR which files moved and why. The switch never touches the two oracles.
`tests/note_examples.rs` holds the worked examples' expected JSON, text and table rows typed by
hand from `docs/design/diff.md`. When the note's examples change, copy them there by hand; when
that test fails, the note or the code is wrong, not the test. `tests/rename_oracle.rs` holds a
second implementation of the note's rename rules, pair by pair, and pinned counts over its
enumerated families; a change to the rules changes both implementations, and the counts are
re-derived from the reference, never from the crate. No test reads the note, so editing
it is a docs-only change. The format stays `oce-diff/1` until 1.0.0 (issue #509): it changes in
place and the goldens are re-blessed.

What a diff costs is pinned in counted work by the unit tests of `src/work.rs` (key comparisons
and elements visited, compiled into the crate's own test build), as `oce-author` pins validation.
A new index, group or sort over the models is keyed by `Counted`, or the bound cannot see it.

The blob comparison's three goldens, `tests/fixtures/blobs/*.comparison.json` (issue #667), are
rewritten by the same switch. They record content ids and class signature hashes, so an engine
change moves them: the content id's encoding, a class signature of `ahu_economizer` or of
`CDL.Reals.AddParameter`, or what the authoring pair beside them compiles to. No engine version
is written in them, so a workspace version bump does not. Its tests read the facade's blob
goldens, blob summaries and `blob_legacy.oceb` in place under `crates/oce-api/tests/fixtures/`
and pin three counts over them: the aligned and the class-changing ordered pairs of the 46 blobs
(`tests/blob_axes.rs`), which a new G36 fixture or a change to a blob's class table moves, and
the resealed bit flips of one blob that still have a summary (`tests/blob_refusals.rs`).

## The frame driver lives in `oce-graph`, and its run digests move with behaviour

The HostTick v1 frame driver (time checks, per-slot input checks, the non-finite policy, the
accepted-frame sequence, staging and the single evaluation) is `oce_graph::frame` (GitHub #401).
`oce-api`'s `prepare_frame`/`execute_frame` resolve names and call it; `oce_graph::blob::Executable`
calls it by slot on a `no_std` target. Change a frame rule there, never in the facade:
`crates/oce-api/tests/frame_driver_ownership.rs` refuses a facade source that re-implements one.

`crates/oce-graph/tests/fixtures/blob_frame_digests.tsv` holds one run digest per G36 fixture over
the shared frame schedule (`crates/oce-graph/tests/support/frame_schedule.rs`). The facade's
dual-path test and `oce-graph`'s `blob_execution` test (run against the `no_std + alloc` build in
`no-std-build`) both check it, so it moves with any change to a fixture's outputs or state
trajectory, like the Tier-2 traces. Bless deliberately with
`OCE_BLESS_FRAME_DIGESTS=1 cargo nextest run -p oce-api --lib -E 'test(/blob_dual_path/)'`, rerun
both tests without the switch, and say in the PR which fixtures moved and why. Beside it
`blob_frame_output_digests.tsv` holds one digest per fixture of the boundary outputs alone, checked
by `blob_execution`: it has no bless switch, and a change of state layout must leave it
byte-identical.

`tests/fixtures/determinism/stage_holds.trace.tsv` and `stage_holds.digest.tsv` use a different
schedule and writer. Bless them together with `CARGO_TARGET_DIR=target/state-verification RUSTFLAGS="--cfg oce_state_verification" OCE_BLESS_FRAME_DIGESTS=1 cargo test -p
oce-conformance --locked --test blob_round_trip the_recorded_firings_cover_both_sides_of_the_summed_clock_boundary`.
Do not run this unfiltered: the full round trip reads the files that the filtered test writes.
Rerun `blob_round_trip` with the switch unset to verify them.

## golden-gen hygiene is CI-only for now

`tools/golden-gen` is its own cargo workspace, so the workspace fmt, clippy and test commands
never reach it. The `golden-gen-hygiene` job in `pr-gate.yml` covers it: fmt, clippy
`-D warnings`, its tests, and a release regeneration that must leave `tools/golden-gen/goldens`
byte-identical with no untracked files. `.agents/gate.sh` does not run these yet; wiring them in is
a separate change to the script. Until then, run them by hand after touching the generator or its
goldens:

```bash
cd tools/golden-gen
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo run --release --locked
git status --porcelain -- goldens    # must print nothing
```

## The crate-suite job is CI-only for now

One `pr-gate.yml` job that `CI OK` needs runs a command `.agents/gate.sh` does not, like the
golden-gen hygiene job: wiring it into the script is a separate change. `crate-tests` runs the
`oce-graph`, `oce-validate`, `oce-model`, `oce-cxf` and `oce-store` suites in x86_64 debug. It is
a separate job, not a determinism-matrix cell, so it runs beside the cells instead of lengthening
them. Run it by hand after touching those crates:

```bash
cargo nextest run -p oce-graph -p oce-validate -p oce-model -p oce-cxf -p oce-store \
  --locked --profile ci --no-tests=fail
```

The nested gate modes mirror the `docs` job's source, staging, authority and link checks.
The section compares the chapters with their Markdown. Until the site replaces the mdBook, every
run of `release-gate.yml` also renders and checks the book under `Release OK` (`docs-book`). The
path-filtered `docs-pages.yml` independently verifies the book before publishing from `main`.
See [CI and the gate](../docs/ci-and-the-gate.md#what-runs-when).

## Tests that build a tool workspace offline need the prefetch

Some oce-cxf tests (the OpenModelica evidence checks of `fixture_structural_oracle`) build
`tools/openmodelica-line-reference`, `tools/openmodelica-reliefs-reference` and
`tools/openmodelica-toggle-reference` with `cargo run --offline --locked`. Each tool has a
`Cargo.lock` of its own, which no build of the root workspace fetches. A rust-cache entry is keyed
on the root lockfile and pruned to the root's crates, so it need not hold the tools' crates either.
After GitHub #605 moved the root to rustix 1.1.6, the tag verify of `v0.5.0` (no cache) failed 15 of
these tests on the tools' rustix 1.1.4 (issue #610).

`bash scripts/ci/prefetch-offline-tools.sh` fetches the tools' crates. pr-gate's `crate-tests`,
release-gate's `test-suite` (each slice), `release.yml`'s verify and `.agents/gate.sh` run it before the tests.
`check-workflow-gates.sh` refuses a non-Windows job that runs the oce-cxf or workspace suite
without it, and a gate script without it. To run these suites by hand on a fresh cargo home, run
the script first.

A new test that builds another tool workspace offline adds the tool to the script's list. Changing
either tool lockfile is issue #604: their digests are bound into recorded OpenModelica evidence.
`release.yml` is byte-pinned by `scripts/package_policy/release_workflow.py` (digest) and
`test_validate.py` (golden), so a change to it updates both in the same PR.

A test that runs the Line or Reliefs tool, directly or through its `assemble.sh`,
`candidate_assembly_test.sh` or `verify_evidence.py`, claims a `ToolArtifactDir`
(`crates/oce-cxf/tests/open_modelica_tool_artifacts/`) and runs the command through its `isolate`.
Every `cargo run` re-places the executable it starts, and on macOS deletes and clones it even when
nothing is rebuilt. So parallel tests sharing the tool's `target/` failed now and then with
`could not execute process … (never executed)` (issues #640 and #642). The run gets a
`CARGO_TARGET_DIR` of its own over the tool's shared `target/` as `CARGO_BUILD_BUILD_DIR`. The
scripts keep their `cargo run`, because the evidence pins their bytes.

## Clippy lints the default feature set

`cargo clippy --workspace --all-targets --locked -- -D warnings`, matching CI.

Do not add `--all-features`. `oce-api` declares no features today, but the promise
this repo gates on is that the *default* build links no database and no async
runtime. Linting all features would check a configuration that never ships, and let a
default-build regression through once any crate grows an optional feature.

**Release latency measurements:** `oce-graph`'s dev-dependency enables `oce-blocks/test-probes`
for fault injection. The hook enlarges `Probe` and can skew timings. Build only the release
`oce-api` `frame_observations` test binary for paired measurements; `--workspace` and
`--all-targets` can select that dev-dependency. The normal Clippy and test gates still apply.

## The no-secret gate rejects more than secrets

`.github/scripts/check-no-secrets.sh` runs in CI and in the pre-commit hook. Besides
the usual credential shapes it fails on any UUID-shaped string and any absolute
`/Users/...` or `/home/...` path in tracked content. Both patterns are there because
a developer path or an identifier pasted into a committed file is a leak that has to
be scrubbed from history rather than simply deleted.

Keep absolute paths out of committed files, including scripts and doc examples.

Until issue #524 the private-key pattern matched nothing: it begins with `-----`, so `git grep`
read it as an option, exited 129, and the scan took that for a clean tree. Each pattern now goes
after `-e`, and only `git grep`'s "no match" (exit 1) counts as clean: an error fails the scan
with exit 2, naming the pattern and git's status, with git's own message left on stderr (so the
scan also fails outside a repository, where `grep.fallbackToNoIndex`, forced off, would otherwise
let git search the directory). Since issue #607 the private-key pattern matches every PEM
private-key header (`PRIVATE KEY`, `ENCRYPTED PRIVATE KEY`, `RSA`, `DSA`, `EC`, `OPENSSH` and any
other label of upper-case words before `PRIVATE KEY`) and the armored OpenPGP key's
`PRIVATE KEY BLOCK`, and no public-key or certificate header. `.github/scripts/test-check-no-secrets.sh`
plants matches for every pattern in a scratch repository and requires each to be reported under
its own label. Between them a pattern's values hold every member of each character class where
the pattern reads it, each value as short as the pattern accepts and with text after it, one at
the start of its line and one after a word character. It keeps near misses in the clean tree (one
character short of every quantifier, each pattern in the wrong case, the public-key and
certificate headers), holds both lists of labels equal to the scan's, and puts a defect back in
72 copies of the scan, each of which must fail a named check: among them `-i`, and every pattern
with a class narrowed at an end and with a hole in the middle, a start anchor, a required
non-word character before it, an end anchor, and a quantifier tightened or loosened. Its values
are assembled at run time from fragments, so the fixture file itself holds no match; build any
new one the same way, and keep `sk-` out of case names (a name such as `…-sk-after-a-word-…` is
itself a match). A new pattern needs planted values and near misses there, or the fixture fails,
and a change to a pattern's meaning moves the values, near misses and weakened copies that pin it.

## Test text with a here-string, never a pipe into `grep -q`

In a gate script, a CI script or a workflow step, write `grep -q -- "$needle" <<< "$text"`, and
capture a command's output into a variable first. Do not write
`printf '%s\n' "$text" | grep -q …` or `some-command | head -n 1`. `grep -q` and `head` stop
reading early, the writer then fails on the broken pipe, and under `pipefail` a match reads as no
match: issue #693, three false reds in two days. `check-workflow-gates.sh` refuses the piped
spelling (`refuse_piped_early_exit_reader`) in `.github/scripts/`, `scripts/`, `.agents/gate.sh`
and the workflows; [CI and the gate](../docs/ci-and-the-gate.md#every-pull-request-runs-the-gate) has what it reads
and what it does not.

## Working directories are gitignored

`.gitignore` excludes every top-level `_*/` directory, so `_spec/`, `_research/`,
`_review/` and `_tracker/` are entirely absent from a clone. (Four
`_spec/oce_g36_gap_specs_v1/reference/` files were force-added exceptions until
2026-07-28; the two conformance fixtures among them now live at
`crates/oce-cxf/tests/fixtures/profile/`.) Two consequences bite in practice:

- **`git add -A` silently stages nothing** for a new file under those paths, and
  exits 0. Tracking a file there anyway needs a deliberate `git add -f <exact path>`
  — and a written reason.
- A reference to `_spec/...` points at a file no clone has. Quote the excerpt you
  depend on rather than citing the path alone.

## Run `cargo clean` between PRs

At every merge boundary, before the next branch is cut, clean the tree you just
worked in. This workspace builds large: a single review worktree has reached 4.9 GB
of `target/` against 1.2 GB in the main checkout, and artifacts otherwise drag
forward from one PR into the next indefinitely.

Two things make this safe to do and easy to get wrong:

- **Never clean a tree while a build is running in it.** A build mid-gate in that
  tree fails in a way that looks like a code defect.
- **Worktrees have independent `target/` directories** — `.cargo/config.toml` sets no
  shared `[build] target-dir`. Cleaning the main checkout cannot disturb work in a
  worktree, and vice versa. Clean each tree on its own schedule.

## Branches

Base branch is `development`. Branch protection on GitHub blocks direct pushes to it, requires
a pull request, requires the `CI OK` status from `pr-gate.yml` (`main` requires `Release OK` from
`release-gate.yml`), and requires the branch to be up to
date with `development` before merging; everything lands by squash-merge through a GitHub PR. A PR
that falls behind is updated and its gate re-runs, because that run is the only one the change
gets. An update that merges or rebases cleanly needs that CI run and no local one; one with
conflicts, or a fix round, re-runs the changed crates' suites. A fix round pushes to the **same** branch — never a second PR for the same
work.
