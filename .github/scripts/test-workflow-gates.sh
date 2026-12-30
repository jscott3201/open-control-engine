#!/usr/bin/env bash
# Gate-behavior fixtures for check-workflow-gates.sh. The negative fixtures prove missing nextest,
# seeded advisory ignores, garbled workflow input, actions referenced by a movable tag, a per-PR
# gate that re-runs on pushes to development, a cell matrix that is no longer native on both
# architectures (or loses a cell, a fan-in or a comparison), and a lane filter that loses its CI OK
# result check, its `changes` outputs or its lane map, or lets a job skip on the wrong lane, a
# `continue-on-error` or a step-level `if:` that is not a static matrix selector, and a macOS or
# Windows platform cell that loses its runner, its lane, its comparison or its strict-bit exclusion,
# and a blob round trip that loses a leg, its recording, its comparison or its pinned wasmtime, and
# a README lane (issue #503) whose job loses its lane-map entry, its lane, its classifier output or
# its byte-pin step, fail closed, and so do a bare-metal cell that leaves the `cadence` output
# (issue #1270) or a job that joins it, and an oce-cadence bit golden that leaves a determinism
# cell, the macOS cell or the gate script's delegable steps, loses its codegen selector or its
# hard-fail-on-zero-tests, is masked, or runs after the subset. The determinism matrix is all four
# cells in pr-gate.yml and in release-gate.yml (issue #556; from issue #502 until then pr-gate.yml
# held the two debug cells only), and the fixtures follow it: both files must hold both codegen
# modes, the release steps and the cross-codegen as well as the cross-architecture comparisons, and
# must run the same steps as each other; only the debug cells of pr-gate.yml may save the shared
# rust-cache entry. Two workflows run outside a pull request (issue #545): merge-gate.yml, on every
# push to `development`, must hold exactly the Windows cell under an aggregate of its own name,
# with a pinned checkout ref and a concurrency group that never cancels a run in progress, and
# release-gate.yml, nightly, on dispatch, on release PRs and on pushes to `main`, must hold exactly
# the heavy job set. The controls fail when a release cell or a comparison leaves pr-gate.yml,
# when the Windows cell leaves the merge gate or any other job enters it, when a heavy job leaves
# the release gate (with or without its `needs:` entry), when either workflow's events or branches
# change, when the Windows job differs between the two files that run it, when the gate
# script loses a workspace-suite command the release gate now runs only through it, and when the
# no-secret scan's fixtures (issue #524) leave the fixtures job of either file. A job that
# runs the oce-cxf or the workspace suite without first prefetching the tool workspaces its tests
# build offline (issue #610), in any spelling of the command, the prefetch missing, late, masked,
# commented out or in another job, and a gate script without it, fail; a Windows job, an archived
# run, another workspace and doctests need no prefetch. Issue #566:
# - a step selector that picks no cell of its job's matrix fails, as do a selector on a job with
#   no matrix and a matrix with an `exclude`;
# - build or shell environment set below the workflow level fails: a job or step `env:` key, an
#   inline assignment, a write to `$GITHUB_ENV`, or a `$GITHUB_PATH` other than wasmtime's;
# - so do a workflow-level env other than the pinned one, and any key change to the nextest
#   config;
# - in a step script, a bare or zero `exit`, a `&&` before the last command and a background `&`
#   fail.
# Each has its positive twin. Issue #693: a gate script, CI script or workflow step that pipes into
# a quiet grep or `head` fails, on one line or over a continuation; a here-string, a `||` list, a
# reader that reads to the end and a comment pass. The verdict this file reaches on a case is
# checked first as well (verdict_self_check), on a planted checker whose output is far larger than
# a pipe holds with its OK or FAIL line first.
#
# The cases run concurrently (issue #627); run serially they made `gate behavior fixtures` the
# per-PR gate's longest job. Each case builds and edits a scratch tree of its own under
# "$tmp/<name>" (the names are unique), and the checker only reads, so no case can see another's
# files. `run_case` only registers a case. run_registered_cases runs them, at most
# `OCE_FIXTURE_JOBS` at a time, or as many as the machine has CPUs. Each case writes its output to
# a file of its own, so no two interleave. Then everything is printed in registration order, and
# the script exits 1 if any case failed, naming every failure, not only the first. A case that
# ends with status 0 without finishing (an `exit 0` in its body or its mutation) fails too, since
# the pool requires a sentinel after each run. `OCE_FIXTURE_JOBS` must be a positive number (`0`
# and `00` are refused), and the pool runs no more at once than there are cases. The pool is
# itself checked first, on synthetic cases that finish out of order with a failure planted at the
# first, the middle and the last position, and with an early `exit 0`.

set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

SCRIPT=".github/scripts/check-workflow-gates.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

write_positive() {
  dir="$1"
  deny="$2"
  root_cargo="$3"
  crates_dir="$4"
  mkdir -p "$dir"
  cat > "$dir/pr-gate.yml" <<'EOF'
permissions:
  contents: read
env:
  CARGO_TERM_COLOR: always
  RUST_BACKTRACE: short
  CARGO_NET_GIT_FETCH_WITH_CLI: "true"
  CARGO_INCREMENTAL: "0"
  CARGO_PROFILE_DEV_DEBUG: "0"
  CARGO_PROFILE_TEST_DEBUG: "0"
on:
  pull_request:
    branches: [development]
  workflow_dispatch:
jobs:
  changes:
    outputs:
      core: ${{ steps.classify.outputs.core }}
      leverage: ${{ steps.classify.outputs.leverage }}
      cadence: ${{ steps.classify.outputs.cadence }}
      readme: ${{ steps.classify.outputs.readme }}
      section: ${{ steps.classify.outputs.section }}
      gate_scripts: ${{ steps.classify.outputs.gate_scripts }}
      docs_only: ${{ steps.classify.outputs.docs_only }}
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          fetch-depth: 2
      - id: classify
        run: |
          if [ "$EVENT_NAME" = pull_request ]; then
            git diff --no-renames --name-only HEAD^1 HEAD > "$RUNNER_TEMP/changed-paths"
            bash scripts/ci/classify-changes.sh < "$RUNNER_TEMP/changed-paths" | tee -a "$GITHUB_OUTPUT"
          else
            bash scripts/ci/classify-changes.sh --all | tee -a "$GITHUB_OUTPUT"
          fi
  docs-section:
    name: documentation section
    needs: changes
    if: needs.changes.outputs.section == 'true'
    permissions:
      contents: read
    uses: jscott3201/open-control-docs/.github/workflows/section.yml@7efed4b289651f95f26b0351af1a3445038800c1
    with:
      section: engine
  fmt:
    steps:
      - run: cargo fmt --all --check
  file-size-cap:
    steps:
      - run: bash .github/scripts/check-file-size.sh
  no-secret-scan:
    steps:
      - run: bash .github/scripts/check-no-secrets.sh
  golden-gen-hygiene:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    defaults:
      run:
        working-directory: tools/golden-gen
    steps:
      - run: cargo test --locked
      - run: cargo run --release --locked
  build:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: cargo build --workspace --locked
  clippy:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: cargo clippy --workspace --all-targets --locked -- -D warnings
  rustdoc:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: cargo doc --no-deps --workspace --lib --document-private-items --locked
  deny:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: cargo deny check bans licenses sources
  facade-contract:
    needs: changes
    if: needs.changes.outputs.readme == 'true'
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - run: python3 scripts/facade_contract/check.py
      - run: python3 scripts/facade_contract/test_check.py
      - run: cargo nextest run -p oce-api --test readme_quickstart --locked --profile ci --no-tests=fail
      - run: test -s target/nextest/ci/junit.xml
      - run: bash .github/scripts/check-quickstart-runs.sh
  leverage-lane:
    needs: changes
    if: needs.changes.outputs.leverage == 'true'
    steps:
      - run: bash scripts/ci/leverage-members.sh lane
      - name: Verify refused replay state
        run: python3 scripts/ci/state_verification.py replay
  default-no-db:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: bash .github/scripts/check-default-no-db.sh
  unused-deps:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: cargo-machete
      - run: cargo machete
  gate-fixtures:
    steps:
      - run: bash .github/scripts/test-check-default-no-db.sh
      - run: bash .github/scripts/test-check-golden-gen-anti-tautology.sh
      - run: bash .github/scripts/test-check-no-secrets.sh
      - run: bash .github/scripts/test-check-stale-crate-status.sh
      - run: bash .github/scripts/check-stale-crate-status.sh
      - run: bash .github/scripts/check-workflow-gates.sh
      - run: bash scripts/ci/test-classify-changes.sh
      - run: bash scripts/ci/test-proof-row.sh
      - run: bash scripts/ci/test-gate-modes.sh
      - run: bash scripts/ci/test-install-wasmtime.sh
      - run: python3 scripts/ci/test_ci_ok.py
      - run: python3 scripts/ci/test_library_canary.py
      - run: python3 scripts/ci/test_release_ci_ok.py
      - run: python3 scripts/ci/test_workspace_slices.py
      - run: bash scripts/ci/test-leverage-members.sh
  golden-gen-firewall:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: bash .github/scripts/check-golden-gen-anti-tautology.sh
  package-publication-contract:
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          fetch-depth: 0
      - name: Check changelog fragments
        run: python3 scripts/changelog.py check
      - name: Changelog and commit pin tests
        run: python3 scripts/test_changelog.py
      - name: Release notes tests
        run: python3 scripts/release/test_changelog_notes.py
      - run: python3 scripts/package_policy/test_validate.py
      - run: python3 scripts/package_policy/validate.py
      - name: authority claim consistency
        run: python3 scripts/authority_claims/check.py --check
      - name: authority claim hostile controls
        run: python3 scripts/authority_claims/test_check.py
  strict-bit-matrix:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    runs-on: ${{ matrix.runner }}
    strategy:
      fail-fast: false
      matrix:
        runner: [ubuntu-latest, ubuntu-24.04-arm]
        codegen: [debug, release]
        include:
          - runner: ubuntu-latest
            arch: x86_64
          - runner: ubuntu-24.04-arm
            arch: aarch64
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - env:
          CELL_ARCH: ${{ matrix.arch }}
          CELL_CODEGEN: ${{ matrix.codegen }}
        run: bash scripts/ci/strict-bits-cell.sh "$CELL_ARCH" "$CELL_CODEGEN"
      - uses: actions/upload-artifact@0123456789abcdef0123456789abcdef01234567 # v7
        with:
          name: strict-bits-${{ matrix.arch }}-${{ matrix.codegen }}
          path: target/strict-bits/
          if-no-files-found: error
  strict-bit-compare:
    needs: [changes, strict-bit-matrix]
    if: needs.changes.outputs.core == 'true'
    steps:
      - env:
          OCE_STRICT_MATRIX_DIR: target/strict-bits
          OCE_STRICT_RUN_ID: ${{ github.run_id }}
        run: >-
          cargo nextest run --archive-file target/strict-bits/strict-bits-tests.tar.zst
          --workspace-remap . --profile ci --no-tests=fail --run-ignored only
          -E 'test(=matrix::native_linux_matrix_is_complete_and_exact)'
      - run: test -s target/strict-bits/receipt-candidate.json
      - if: ${{ !cancelled() }}
        uses: actions/upload-artifact@0123456789abcdef0123456789abcdef01234567 # v7
        with:
          name: strict-bit-matrix
  blob-round-trip-wasm:
    needs: [changes, determinism-matrix]
    if: needs.changes.outputs.core == 'true'
    runs-on: ubuntu-latest
    steps:
      - run: rustup target add wasm32-wasip1
      - uses: actions/cache@89abcdef0123456789abcdef0123456789abcdef # v6
        with:
          path: target/wasmtime-bin
          key: wasmtime-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('scripts/ci/install-wasmtime.sh') }}
      - run: bash scripts/ci/install-wasmtime.sh target/wasmtime-bin
      - uses: actions/download-artifact@0123456789abcdef0123456789abcdef01234567 # v7
        with:
          name: determinism-x86_64-debug
          path: target/round-trip-recorded
      - env:
          OCE_ROUND_TRIP_EXPECT: target/round-trip-recorded/round-trip
        run: |
          wasmtime --version
          test "$(ls target/round-trip-recorded/round-trip | wc -l | tr -d ' ')" = 94
          python3 scripts/ci/state_verification.py cargo nextest run -p oce-conformance --test blob_round_trip --target wasm32-wasip1 --locked --profile ci --no-tests=fail
      - run: test -s target/state-verification/nextest/ci/blob_round_trip-exact.xml
  portable-snapshot-macos:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    runs-on: macos-15
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - run: test "$(uname -s)-$(uname -m)" = Darwin-arm64
      - run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci --no-tests=fail
      - env:
          OCE_PORTABLE_STATE_OUT: target/portable-state-debug.bin
          OCE_TARGET_STATE_OUT: target/target-state-debug.bin
        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail
      - run: |
          test -s target/nextest/ci/junit.xml
          test -s target/portable-state-debug.bin
          test -s target/target-state-debug.bin
      - uses: actions/upload-artifact@0123456789abcdef0123456789abcdef01234567 # v7
        with:
          name: platform-snapshot-macos-arm64-debug
          path: target/platform-snapshot/
          if-no-files-found: error
  portable-snapshot-compare:
    needs: [changes, determinism-matrix, portable-snapshot-macos]
    if: needs.changes.outputs.core == 'true'
    steps:
      - run: |
          cmp linux-x86_64/portable-state-debug.bin macos-arm64/portable-state-debug.bin
          for linux in linux-x86_64 linux-aarch64; do
            if cmp -s "$linux/target-state-debug.bin" macos-arm64/target-state-debug.bin; then
              exit 1
            fi
          done
  crate-tests:
    needs: changes
    if: needs.changes.outputs.core == 'true'
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - run: rm -f target/nextest/ci/junit.xml
      - run: bash scripts/ci/prefetch-offline-tools.sh
      - run: >-
          cargo nextest run -p oce-graph -p oce-validate -p oce-model -p oce-cxf -p oce-store --locked --profile ci --no-tests=fail
      - run: test -s target/nextest/ci/junit.xml
  no-std-build:
    needs: changes
    if: needs.changes.outputs.cadence == 'true'
    steps:
      - run: rustup target add thumbv7em-none-eabihf riscv32imac-unknown-none-elf wasm32-unknown-unknown
      - run: bash scripts/ci/check-no-std.sh
      - run: bash scripts/ci/test-check-no-std.sh
      - run: >-
          cargo test -p oce-expr --no-default-features --features alloc --lib --locked -- --test-threads=1
      - run: bash scripts/ci/check-firmware-link.sh
      - run: python3 -I scripts/ci/test-firmware-size.py
      - run: cargo test -p oce-firmware-link --locked
  docs:
    steps:
      - run: python3 scripts/docs/test_check_links.py
      - run: python3 scripts/docs/test_authority_literals.py --staged
      - run: >-
          python3 scripts/docs/check_integrity.py
          --output target/docs-book
          --revision "$DOCS_REPOSITORY_REVISION"
      - run: python3 scripts/docs/check_staged.py target/docs-book
  ci-ok:
    name: CI OK
    if: always()
    needs:
      - changes
      - fmt
      - file-size-cap
      - no-secret-scan
      - golden-gen-hygiene
      - build
      - clippy
      - rustdoc
      - deny
      - facade-contract
      - leverage-lane
      - default-no-db
      - unused-deps
      - gate-fixtures
      - golden-gen-firewall
      - package-publication-contract
      - strict-bit-matrix
      - strict-bit-compare
      - determinism-matrix
      - determinism-compare
      - blob-round-trip-wasm
      - portable-snapshot-macos
      - portable-snapshot-compare
      - crate-tests
      - no-std-build
      - docs
      - docs-section
    steps:
      - env:
          NEEDS_JSON: ${{ toJSON(needs) }}
          JOB_LANES: >-
            golden-gen-hygiene=core build=core clippy=core rustdoc=core deny=core
            facade-contract=readme leverage-lane=leverage
            docs-section=section
            default-no-db=core unused-deps=core golden-gen-firewall=core
            strict-bit-matrix=core strict-bit-compare=core
            determinism-matrix=core determinism-compare=core crate-tests=core
            portable-snapshot-macos=core portable-snapshot-compare=core
            no-std-build=cadence
            blob-round-trip-wasm=core
        run: python3 scripts/ci/ci_ok.py
EOF
  cat > "$dir/docs-pages.yml" <<'EOF'
on:
  pull_request:
    branches: [development]
    paths:
      - ".github/workflows/docs-pages.yml"
      - "docs/**"
      - "README.md"
      - "scripts/docs/**"
      - "scripts/authority_claims/**"
      - "site/**"
  push:
    branches: [development, main]
    paths:
      - ".github/workflows/docs-pages.yml"
      - "docs/**"
      - "README.md"
      - "scripts/docs/**"
      - "scripts/authority_claims/**"
      - "site/**"
  workflow_dispatch:
jobs:
  source:
    steps:
      - run: python3 scripts/docs/test_check_links.py
      - run: python3 scripts/docs/test_authority_literals.py --staged
      - run: python3 scripts/docs/check_integrity.py --output target/docs-book
      - run: python3 scripts/docs/check_staged.py target/docs-book
  build:
    needs: source
    if: github.ref == 'refs/heads/main' && (github.event_name == 'push' || github.event_name == 'workflow_dispatch')
    steps:
      - uses: actions/cache@89abcdef0123456789abcdef0123456789abcdef # v6
        with:
          path: target/mdbook-bin
          key: mdbook-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('site/mdbook-checksums.txt', 'scripts/docs/install-mdbook.sh') }}
      - run: bash scripts/docs/release-book.sh pages
      - uses: actions/upload-pages-artifact@7b1f4a764d45c48632c6b24a0339c27f5614fb0b # v4.0.0
        with:
          path: target/docs-book/book
  deploy:
    if: github.ref == 'refs/heads/main' && (github.event_name == 'push' || github.event_name == 'workflow_dispatch')
    needs: build
    environment:
      name: github-pages
EOF
  cat > "$dir/release-gate.yml" <<'EOF'
on:
  pull_request:
    branches: [main]
  push:
    branches: [main]
  schedule:
    - cron: "17 8 * * *"
  workflow_dispatch:
permissions:
  contents: read
concurrency:
  group: ${{ github.workflow }}-${{ github.event_name }}-${{ github.ref }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
env:
  CHECKOUT_REF: ${{ github.event_name == 'schedule' && 'development' || (github.event_name == 'push' || github.event_name == 'workflow_dispatch') && github.sha || github.ref }}
  CARGO_TERM_COLOR: always
  RUST_BACKTRACE: short
  CARGO_NET_GIT_FETCH_WITH_CLI: "true"
  CARGO_INCREMENTAL: "0"
  CARGO_PROFILE_DEV_DEBUG: "0"
  CARGO_PROFILE_TEST_DEBUG: "0"
jobs:
  library-canary:
    if: contains(fromJSON('["schedule","workflow_dispatch"]'), github.event_name)
    permissions:
      contents: read
      issues: write
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          ref: ${{ env.CHECKOUT_REF }}
          persist-credentials: false
      - run: cargo build --locked -p oce-registry --release --example read_index
      - run: python3 scripts/ci/library_canary.py "$RUNNER_TEMP/library" target/release/oce > "$RUNNER_TEMP/report"
      - name: Reconcile the drift issue
        env:
          GH_TOKEN: ${{ github.token }}
        run: python3 scripts/ci/library_canary.py --publish "$RUNNER_TEMP/report" "$(git -C "$RUNNER_TEMP/library" rev-parse HEAD)"
  docs-section:
    name: documentation section
    uses: jscott3201/open-control-docs/.github/workflows/section.yml@7efed4b289651f95f26b0351af1a3445038800c1
    with:
      section: engine
      ref: ${{ github.event_name == 'schedule' && 'development' || (github.event_name == 'push' || github.event_name == 'workflow_dispatch') && github.sha || github.ref }}
  docs-book:
    name: published book renders
    runs-on: ubuntu-latest
    timeout-minutes: 20
    steps:
      - uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803 # v6.1.0
        with:
          ref: ${{ env.CHECKOUT_REF }}
          persist-credentials: false
      - run: bash scripts/docs/release-book.sh release
  test-suite:
    timeout-minutes: 60
    strategy:
      fail-fast: false
      matrix:
        slice: [1, 2, 3]
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          ref: ${{ env.CHECKOUT_REF }}
      - uses: Swatinem/rust-cache@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          shared-key: nextest
          save-if: ${{ matrix.slice == 1 }}
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - name: Clear the cached nextest report
        run: rm -f target/nextest/ci/junit.xml
      - name: Prefetch the tool workspaces the tests build offline
        run: bash scripts/ci/prefetch-offline-tools.sh
      - run: python3 scripts/ci/workspace_slices.py 3
      - name: cargo nextest run, this job's slice
        env:
          WORKSPACE_SLICE: ${{ matrix.slice }}
        run: cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition "slice:$WORKSPACE_SLICE/3"
      - run: test -s target/nextest/ci/junit.xml
  fmt:
    steps:
      - run: cargo fmt --all --check
  file-size-cap:
    steps:
      - run: bash .github/scripts/check-file-size.sh
  no-secret-scan:
    steps:
      - run: bash .github/scripts/check-no-secrets.sh
  clippy:
    steps:
      - run: cargo clippy --workspace --all-targets --locked -- -D warnings
  build:
    steps:
      - run: cargo build --workspace --locked
  rustdoc:
    steps:
      - run: cargo doc --no-deps --workspace --lib --document-private-items --locked
  deny:
    steps:
      - run: cargo deny check bans licenses sources advisories
  default-no-db:
    steps:
      - run: bash .github/scripts/check-default-no-db.sh
  unused-deps:
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: cargo-machete
      - run: cargo machete
  gate-fixtures:
    steps:
      - run: bash .github/scripts/test-check-default-no-db.sh
      - run: bash .github/scripts/test-check-golden-gen-anti-tautology.sh
      - run: bash .github/scripts/test-check-no-secrets.sh
      - run: bash .github/scripts/test-check-stale-crate-status.sh
      - run: bash .github/scripts/check-stale-crate-status.sh
  golden-gen-firewall:
    steps:
      - run: bash .github/scripts/check-golden-gen-anti-tautology.sh
  gate:
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          ref: ${{ env.CHECKOUT_REF }}
          persist-credentials: false
          fetch-depth: 0
      - run: rustup target add thumbv7em-none-eabihf riscv32imac-unknown-none-elf wasm32-unknown-unknown
      - run: |
          rustup target add wasm32-wasip1
          bash scripts/ci/install-wasmtime.sh
      - run: rm -f target/nextest/ci-release-workspace/junit.xml
      - name: Run the gate script in full mode
        env:
          OCE_GATE_DELEGATE_TO: release-gate.yml
        run: bash .agents/gate.sh full
      - run: test -s target/nextest/ci-release-workspace/junit.xml
  determinism-matrix:
    runs-on: ${{ matrix.runner }}
    strategy:
      fail-fast: false
      matrix:
        runner: [ubuntu-latest, ubuntu-24.04-arm]
        codegen: [debug, release]
        include:
          - runner: ubuntu-latest
            arch: x86_64
          - runner: ubuntu-24.04-arm
            arch: aarch64
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          ref: ${{ env.CHECKOUT_REF }}
      - uses: Swatinem/rust-cache@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          shared-key: nextest
          save-if: ${{ matrix.arch == 'aarch64' }}
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - env:
          CELL_ARCH: ${{ matrix.arch }}
        run: test "$(uname -m)" = "$CELL_ARCH"
      - name: Clear cached reports and state vectors
        run: >-
          rm -rf target/nextest/{ci,ci-release}/junit.xml
          target/{portable,target}-state-{debug,release}.bin
      - name: oce-cadence bit golden (debug codegen)
        if: matrix.codegen == 'debug'
        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci --no-tests=fail
      - name: oce-cadence bit golden (release codegen)
        if: matrix.codegen == 'release'
        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci-release --cargo-profile release --no-tests=fail
      - if: matrix.codegen == 'debug'
        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail
        env:
          OCE_PORTABLE_STATE_OUT: target/portable-state-debug.bin
          OCE_TARGET_STATE_OUT: target/target-state-debug.bin
      - if: matrix.codegen == 'release'
        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci-release --cargo-profile release --no-tests=fail
        env:
          OCE_PORTABLE_STATE_OUT: target/portable-state-release.bin
          OCE_TARGET_STATE_OUT: target/target-state-release.bin
      - if: matrix.codegen == 'debug'
        env:
          OCE_ROUND_TRIP_OUT: target/determinism/round-trip
        run: python3 scripts/ci/state_verification.py cargo nextest run -p oce-conformance --test blob_round_trip --locked --profile ci --no-tests=fail
      - name: Verify isolated reservation recovery
        if: matrix.codegen == 'debug'
        run: python3 scripts/ci/state_verification.py reservation
      - name: Verify isolated reservation recovery (release codegen)
        if: matrix.codegen == 'release'
        run: python3 scripts/ci/state_verification.py reservation --release
      - name: Verify replay refusal state (release codegen)
        if: matrix.codegen == 'release'
        run: python3 scripts/ci/state_verification.py replay --release
      - name: Exercise state verification inventory controls
        if: matrix.codegen == 'debug'
        run: python3 scripts/ci/test_state_verification.py
      - if: matrix.codegen == 'release'
        env:
          OCE_ROUND_TRIP_OUT: target/determinism/round-trip
        run: python3 scripts/ci/state_verification.py cargo nextest run -p oce-conformance --test blob_round_trip --locked --profile ci-release --cargo-profile release --no-tests=fail
      - run: |
          test -s "target/nextest/$profile/junit.xml"
          test -s "target/portable-state-$CELL_CODEGEN.bin"
          test "$(ls target/determinism/round-trip | wc -l | tr -d ' ')" = 94
      - if: matrix.codegen == 'debug'
        run: |
          python3 scripts/ci/state_verification.py cargo nextest archive -p oce-conformance --test blob_round_trip --locked --archive-file target/determinism/blob-round-trip.tar.zst
      - uses: actions/upload-artifact@0123456789abcdef0123456789abcdef01234567 # v7
        with:
          name: determinism-${{ matrix.arch }}-${{ matrix.codegen }}
          path: target/determinism/
          if-no-files-found: error
  determinism-compare:
    needs: determinism-matrix
    strategy:
      matrix:
        include:
          - runner: ubuntu-latest
            arch: x86_64
            foreign: aarch64
          - runner: ubuntu-24.04-arm
            arch: aarch64
            foreign: x86_64
    steps:
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - run: >-
          cmp determinism-x86_64-debug/portable-state-debug.bin determinism-x86_64-release/portable-state-release.bin &&
          cmp determinism-x86_64-debug/target-state-debug.bin determinism-x86_64-release/target-state-release.bin &&
          cmp determinism-aarch64-debug/portable-state-debug.bin determinism-aarch64-release/portable-state-release.bin &&
          cmp determinism-aarch64-debug/target-state-debug.bin determinism-aarch64-release/target-state-release.bin
      - run: >-
          cmp determinism-x86_64-debug/portable-state-debug.bin determinism-aarch64-debug/portable-state-debug.bin &&
          ! cmp -s determinism-x86_64-debug/target-state-debug.bin determinism-aarch64-debug/target-state-debug.bin
      - run: |
          for file in determinism-{x86_64,aarch64}-{debug,release}/blobs-*.bin; do
            size="$(wc -c < "$file" | tr -d ' ')"
            if [ "$size" != 123608 ]; then
              exit 1
            fi
          done
          test "$(ls determinism-*/blobs-*.bin | wc -l | tr -d ' ')" = 4
          cmp determinism-x86_64-debug/blobs-debug.bin determinism-x86_64-release/blobs-release.bin
          cmp determinism-aarch64-debug/blobs-debug.bin determinism-aarch64-release/blobs-release.bin
          cmp determinism-x86_64-debug/blobs-debug.bin determinism-aarch64-debug/blobs-debug.bin
      - run: |
          test "$CELL_ARCH" != "$FOREIGN_ARCH"
          export OCE_FOREIGN_TARGET_STATE_IN="$PWD/target/determinism/determinism-$FOREIGN_ARCH-debug/target-state-debug.bin"
          cargo nextest run --archive-file "target/determinism/determinism-$CELL_ARCH-debug/oce-api-lib.tar.zst" \
            --workspace-remap . --profile ci --no-tests=fail \
            -E 'test(=tests::state_portability_tests::foreign_matrix_target_snapshot_refuses_restore_when_supplied)'
      - run: |
          for cell in determinism-x86_64-debug determinism-x86_64-release determinism-aarch64-debug determinism-aarch64-release; do
            test "$(ls "$cell/round-trip" | wc -l | tr -d ' ')" = 94
          done
          diff -rq determinism-x86_64-debug/round-trip determinism-x86_64-release/round-trip
          diff -rq determinism-x86_64-debug/round-trip determinism-aarch64-debug/round-trip
          diff -rq determinism-x86_64-debug/round-trip determinism-aarch64-release/round-trip
      - run: |
          export OCE_ROUND_TRIP_EXPECT="$PWD/target/determinism/determinism-x86_64-debug/round-trip"
          python3 scripts/ci/state_verification.py cargo nextest run --archive-file "target/determinism/determinism-$CELL_ARCH-debug/blob-round-trip.tar.zst" \
            --workspace-remap . --profile ci --no-tests=fail
  std-build-windows:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
        with:
          ref: ${{ env.CHECKOUT_REF }}
      - uses: taiki-e/install-action@0123456789abcdef0123456789abcdef01234567 # v2
        with:
          tool: nextest@0.9.143
      - run: rm -f target/nextest/ci-windows/junit.xml
      - run: cargo build --workspace --locked
      - run: >-
          cargo nextest run --workspace --locked --profile ci-windows --no-tests=fail
          -E 'not (binary_id(oce-conformance::strict_bits) | binary_id(oce-conformance::per_block_reals_transcendental) | binary_id(oce-conformance::per_block_reals_sources_transcendental) | binary_id(oce-conformance::per_block_psychrometrics) | binary_id(oce-conformance::per_block_utilities))'
      - run: test -s target/nextest/ci-windows/junit.xml
  release-ok:
    name: Release OK
    if: always()
    needs: [test-suite, default-no-db, unused-deps, gate-fixtures, golden-gen-firewall, fmt, file-size-cap, no-secret-scan, clippy, build, rustdoc, deny, gate, library-canary, docs-section, docs-book, determinism-matrix, determinism-compare, std-build-windows]
    steps:
      - env:
          NEEDS_JSON: ${{ toJSON(needs) }}
        run: python3 scripts/ci/release_ci_ok.py
EOF
  # pr-gate.yml's determinism matrix and fan-in (issue #556) are the release fixture's, with the
  # per-PR differences the checker allows: the lane filter in place of the pinned checkout ref, and
  # only the debug cells saving the shared rust-cache entry. Derived from the fixture above, so the
  # two start with the same steps.
  awk '/^  determinism-matrix:$/ { copy = 1 } /^  std-build-windows:$/ { copy = 0 } copy' "$dir/release-gate.yml" \
    | sed -e '/^          ref: \${{ env.CHECKOUT_REF }}$/d' \
      -e "s/^  determinism-matrix:\$/&\n    needs: changes\n    if: needs.changes.outputs.core == 'true'/" \
      -e "s/^    needs: determinism-matrix\$/    needs: [changes, determinism-matrix]\n    if: needs.changes.outputs.core == 'true'/" \
      -e "s/^          save-if: .*\$/          save-if: \${{ matrix.codegen == 'debug' }}/" \
      > "$dir/determinism-jobs.yml"
  awk -v jobs="$dir/determinism-jobs.yml" '
    /^  blob-round-trip-wasm:$/ { while ((getline line < jobs) > 0) print line }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
  rm -f "$dir/determinism-jobs.yml"
  # merge-gate.yml (issues #545 and #556): its own triggers, checkout ref and aggregate around the
  # one job it shares with release-gate.yml, the Windows cell, copied from the fixture above so the
  # two start identical.
  {
    cat <<'EOF'
on:
  push:
    branches: [development]
  workflow_dispatch:
concurrency:
  group: ${{ github.workflow }}-${{ github.event_name }}-${{ github.ref }}
  cancel-in-progress: false
env:
  CHECKOUT_REF: ${{ github.sha }}
  CARGO_TERM_COLOR: always
  RUST_BACKTRACE: short
  CARGO_NET_GIT_FETCH_WITH_CLI: "true"
  CARGO_INCREMENTAL: "0"
  CARGO_PROFILE_DEV_DEBUG: "0"
  CARGO_PROFILE_TEST_DEBUG: "0"
jobs:
EOF
    awk '/^  std-build-windows:$/ { copy = 1 } /^  release-ok:$/ { copy = 0 } copy' "$dir/release-gate.yml"
    cat <<'EOF'
  merge-gate-ok:
    name: Merge gate OK
    if: always()
    needs: [std-build-windows]
    steps:
      - env:
          NEEDS_JSON: ${{ toJSON(needs) }}
        run: python3 check.py
EOF
  } > "$dir/merge-gate.yml"
  # The gate script (issue #545): the release gate's workspace suite under release codegen runs
  # only through it, so the checker reads the shape of its `full` block. The release subset step
  # above the block is the look-alike that writes the shared `ci-release` report. Its delegable
  # steps (issue #1147) are the ones release-gate.yml's gate job leaves to the job each names.
  cat > "$(dirname "$dir")/gate.sh" <<'EOF'
# Comment lines never count: cargo nextest run --workspace --locked --profile ci-release-workspace --cargo-profile release --no-tests=fail
# Nor here: delegable_step build 'build' cargo build --workspace --locked
delegable_step() {
  step "$2" "${@:3}"
}
step 'prefetch the offline tool workspaces' bash scripts/ci/prefetch-offline-tools.sh
step 'structural oracle (input hygiene)' \
  cargo nextest run -p oce-cxf --locked --profile ci \
  -E 'binary(fixture_structural_oracle)' --no-tests=fail
delegable_step determinism-matrix 'oce-cadence bit golden' \
  cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci --no-tests=fail
delegable_step determinism-matrix 'determinism subset' \
  cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail
if release_codegen; then
  step 'isolated reservation state (release codegen)' python3 scripts/ci/state_verification.py reservation --release
  step 'replay refusal state (release codegen)' python3 scripts/ci/state_verification.py replay --release
  delegable_step determinism-matrix 'oce-cadence bit golden (release codegen)' \
    cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci-release \
      --cargo-profile release --no-tests=fail
  delegable_step determinism-matrix 'determinism subset (release codegen)' \
    cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci-release \
      --cargo-profile release --no-tests=fail
fi
# Comments between the header and the steps are allowed.
if [ "$MODE" = full ]; then
  delegable_step test-suite 'workspace slices: every test in exactly one of three' \
    python3 scripts/ci/workspace_slices.py 3
  delegable_step test-suite 'nextest — workspace, slice 1 of 3' \
    cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition slice:1/3
  delegable_step test-suite 'nextest — workspace, slice 2 of 3' \
    cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition slice:2/3
  delegable_step test-suite 'nextest — workspace, slice 3 of 3' \
    cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition slice:3/3
  # So is a comment between two steps.
  step 'nextest — workspace (release codegen)' \
    cargo nextest run --workspace --locked --profile ci-release-workspace --cargo-profile release --no-tests=fail
  step 'doctests' cargo test --workspace --doc --locked
  step 'compiled-schedule blob matrix artifact' blob_matrix_artifact
fi
EOF
  # A script directory (issue #693): the checker reads every shell script under it for a pipe into
  # an early-exiting reader. This one tests text the way the scripts here do.
  mkdir -p "$(dirname "$dir")/scripts/ci"
  cat > "$(dirname "$dir")/scripts/ci/check-fixture.sh" <<'EOF'
# A comment never counts: printf '%s\n' "$text" | grep -q needle
text="$(printf 'one\ntwo\n')"
grep -q -- two <<< "$text"
head -n 1 <<< "$text" | sed 's/^/  /'
EOF
  cat > "$(dirname "$dir")/nextest.toml" <<'EOF'
# The real file's keys, which the checker pins line for line (issue #566); comments and blank
# lines may differ.
nextest-version = { required = "0.9.143", recommended = "0.9.143" }

[profile.default]
fail-fast = true
retries = 0
flaky-result = "fail"
slow-timeout = { period = "60s", terminate-after = 2, on-timeout = "fail" }
leak-timeout = { period = "2s", result = "fail" }
global-timeout = "15m"

[test-groups]
constructed-budget = { max-threads = 2 }

[[profile.default.overrides]]
filter = 'package(oce-api) & (test(/^blob_constructed_budget::/) | test(/^blob_peak_allocation::/) | test(/^blob_summary_allocations::/) | test(/^cxf_constructed_budget::/) | test(/^blob_hostile_parameter_models::/) | test(=blob_element_shapes::a_complete_matrix_past_the_port_width_is_outside_its_shape))'
test-group = 'constructed-budget'

[profile.ci]
fail-fast = false
failure-output = "immediate-final"
success-output = "never"
status-level = "fail"
final-status-level = "slow"

[profile.ci.junit]
path = "junit.xml"
report-name = "open-control-ci"
store-success-output = false
store-failure-output = true
report-skipped = "ignored"
flaky-fail-status = "failure"

[profile.ci-windows]
inherits = "ci"
global-timeout = "30m"

[profile.ci-release]
inherits = "ci"

[profile.ci-release.junit]
report-name = "open-control-ci-release"

[profile.ci-release-workspace]
inherits = "ci"

[profile.ci-release-workspace.junit]
report-name = "open-control-ci-release-workspace"
EOF
  cat > "$dir/qemu.yml" <<'EOF'
on:
  schedule:
    - cron: "17 4 * * *"
  workflow_dispatch:
jobs:
  emulate:
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
      - run: bash scripts/ci/emulate-firmware.sh
EOF
  # release.yml (issue #610): the tag verify runs the workspace suite with no cache at all, so it
  # prefetches the offline tool workspaces first. A doctest-only job and another package selection
  # need no prefetch; a step-level `if:` elsewhere in the job is the workflow's own tag check.
  cat > "$dir/release.yml" <<'EOF'
on:
  push:
    tags: ["v*"]
  workflow_dispatch:
jobs:
  verify:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@89abcdef0123456789abcdef0123456789abcdef # v4
      - name: tag matches workspace version
        if: github.event_name == 'push'
        run: test -n "$TAG"
      - name: prefetch the tool workspaces the tests build offline
        run: bash scripts/ci/prefetch-offline-tools.sh
      - name: tests
        run: cargo test --workspace --locked
  doctests:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test --workspace --doc --locked
  facade:
    runs-on: ubuntu-latest
    steps:
      - run: cargo nextest run -p oce-api --locked --profile ci --no-tests=fail
EOF
  cat > "$dir/advisories.yml" <<'EOF'
on:
  schedule:
    - cron: "43 8 * * *"
  workflow_dispatch:
jobs:
  advisories:
    steps:
      - run: cargo deny check advisories
EOF
  cat > "$deny" <<'EOF'
[advisories]
yanked = "deny"
ignore = []

[bans]
deny = [
  { name = "sqlx" },
  { name = "sled" },
]
EOF
  cat > "$root_cargo" <<'EOF'
[workspace.lints.rust]
unsafe_code = "forbid"
EOF
  mkdir -p "$crates_dir/oce-api/src" "$crates_dir/oce-store/src"
  cat > "$crates_dir/oce-api/Cargo.toml" <<'EOF'
[package]
name = "oce-api"

[lints]
workspace = true
EOF
  cat > "$crates_dir/oce-store/Cargo.toml" <<'EOF'
[package]
name = "oce-store"

[lints]
workspace = true
EOF
  cat > "$crates_dir/oce-api/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
//! Fixture crate.
EOF
  cat > "$crates_dir/oce-store/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
//! Fixture crate.
EOF
}

# Runs one case and exits non-zero, having said why, if it does not hold. It runs in a subshell of
# its own (run_pool), so its exit ends only that case.
run_one_case() {
  name="$1"
  expected="$2"
  mutate="$3"
  expected_message="${4:-}"
  dir="$tmp/$name/workflows"
  deny="$tmp/$name/deny.toml"
  root_cargo="$tmp/$name/Cargo.toml"
  crates_dir="$tmp/$name/crates"
  mkdir -p "$tmp/$name"
  write_positive "$dir" "$deny" "$root_cargo" "$crates_dir"
  "$mutate" "$dir" "$deny" "$root_cargo" "$crates_dir"

  set +e
  output="$(
    OCE_WORKFLOW_DIR="$dir" \
    OCE_DENY_TOML="$deny" \
    OCE_ROOT_CARGO_TOML="$root_cargo" \
    OCE_CRATES_DIR="$crates_dir" \
    OCE_FIRMWARE_DIR="$tmp/$name/firmware" \
    OCE_GATE_SCRIPT="$tmp/$name/gate.sh" \
    OCE_NEXTEST_CONFIG="$tmp/$name/nextest.toml" \
    OCE_SHELL_SCRIPT_DIRS="$tmp/$name/scripts" \
    bash "$SCRIPT" 2>&1
  )"
  status=$?
  set -e

  case "$expected" in
    pass)
      if [ "$status" -ne 0 ]; then
        echo "FAIL: workflow fixture '$name' should pass but exited $status"
        printf '%s\n' "$output"
        exit 1
      fi
      if ! grep -q '^OK:' <<< "$output"; then
        echo "FAIL: workflow fixture '$name' passed without the OK line"
        printf '%s\n' "$output"
        exit 1
      fi
      ;;
    fail)
      if [ "$status" -eq 0 ]; then
        echo "FAIL: workflow fixture '$name' should fail but exited 0"
        printf '%s\n' "$output"
        exit 1
      fi
      if ! grep -q '^FAIL:' <<< "$output"; then
        echo "FAIL: workflow fixture '$name' failed without a FAIL line"
        printf '%s\n' "$output"
        exit 1
      fi
      if [ -n "$expected_message" ] && ! grep -Fq -- "$expected_message" <<< "$output"; then
        echo "FAIL: workflow fixture '$name' failed without expected message substring: $expected_message"
        printf '%s\n' "$output"
        exit 1
      fi
      ;;
    *)
      echo "BUG: unknown expectation '$expected'"
      exit 1
      ;;
  esac
}

# `run_case NAME EXPECTED MUTATE [MESSAGE]` registers a case; run_registered_cases runs it.
cases=0
run_case() {
  cases=$((cases + 1))
  case_name[$cases]="$1"
  case_expected[$cases]="$2"
  case_mutate[$cases]="$3"
  case_message[$cases]="${4:-}"
}

# `run_pool RUNNER COUNT DIR JOBS` runs `RUNNER i` for i = 1..COUNT, at most JOBS at a time (and
# never more than COUNT), each in a subshell of its own with its stdout and stderr in DIR/i.out, and
# sets pool_status[i] to its exit status. It waits in the order it started the runs, so a slow run
# holds back the next start, never a result. Bash 3.2 has no `wait -n`; a background subshell does
# not run the EXIT trap. A run that returns normally gets a sentinel line after its output, which
# the pool then removes. A run that ends with status 0 but without the sentinel left through an
# `exit 0` somewhere in its body before its checks finished, and its status is set to 125, so it
# fails like any other.
pool_sentinel='-- workflow fixture run finished --'
run_pool() {
  local runner="$1" count="$2" jobs="$4" i=1 waited=0
  pool_out="$3"
  [ "$jobs" -le "$count" ] || jobs="$count"
  mkdir -p "$pool_out"
  pool_pid=()
  pool_status=()
  while [ "$i" -le "$count" ]; do
    ( "$runner" "$i"; printf '%s\n' "$pool_sentinel" ) > "$pool_out/$i.out" 2>&1 < /dev/null &
    pool_pid[$i]=$!
    if [ $((i - waited)) -ge "$jobs" ]; then
      waited=$((waited + 1))
      pool_wait "$waited"
    fi
    i=$((i + 1))
  done
  while [ "$waited" -lt "$count" ]; do
    waited=$((waited + 1))
    pool_wait "$waited"
  done
}
pool_wait() {
  local file="$pool_out/$1.out"
  if wait "${pool_pid[$1]}"; then pool_status[$1]=0; else pool_status[$1]=$?; fi
  if [ "$(tail -n 1 "$file")" = "$pool_sentinel" ]; then
    sed '$d' "$file" > "$file.tmp"
    mv "$file.tmp" "$file"
  elif [ "${pool_status[$1]}" = 0 ]; then
    pool_status[$1]=125
  fi
}

# The pool's own control: six synthetic runs, each finishing before the one started ahead of it,
# two at a time. With a failure planted at the first, the middle, the last or no position, or one
# run leaving through `exit 0` before it finishes, the statuses must be exactly that (7 for the
# failure, 125 for the early exit) and the outputs whole and in start order. Each run also counts
# the runs alive as it starts, which the bound keeps at two or fewer: the pool leaves at most two
# runs unwaited, and a run that is alive has not been waited for.
synthetic_run() {
  touch "$pool_marks/alive.$1"
  ls "$pool_marks" | grep -c '^alive\.' > "$pool_marks/seen.$1"
  sleep "0.0$((7 - $1))"
  rm -f "$pool_marks/alive.$1"
  echo "synthetic run $1 started"
  if [ "$1" = "$planted" ]; then
    echo "synthetic run $1 failed"
    exit 7
  fi
  if [ "$1" = "$early" ]; then
    exit 0
  fi
  echo "synthetic run $1 passed"
}
pool_self_check() {
  local scenario planted early want got statuses i most
  for scenario in failure-1 failure-3 failure-6 none early-4; do
    planted=none
    early=none
    case "$scenario" in
      failure-*) planted="${scenario#failure-}" ;;
      early-*) early="${scenario#early-}" ;;
    esac
    pool_marks="$tmp/pool-check-$scenario-marks"
    mkdir -p "$pool_marks"
    run_pool synthetic_run 6 "$tmp/pool-check-$scenario" 2
    most="$(cat "$pool_marks"/seen.* | sort -n | tail -n 1)"
    if [ "$most" -gt 2 ]; then
      echo "FAIL: the case runner ran $most synthetic runs at once with a bound of two"
      exit 1
    fi
    want=""
    got=""
    statuses=""
    for i in 1 2 3 4 5 6; do
      if [ "$i" = "$planted" ]; then
        want="$want|synthetic run $i started|synthetic run $i failed"
        statuses="$statuses 7"
      elif [ "$i" = "$early" ]; then
        want="$want|synthetic run $i started"
        statuses="$statuses 125"
      else
        want="$want|synthetic run $i started|synthetic run $i passed"
        statuses="$statuses 0"
      fi
      if [ -f "$tmp/pool-check-$scenario/$i.out" ]; then
        got="$got|$(tr '\n' '|' < "$tmp/pool-check-$scenario/$i.out" | sed 's/|$//')"
      else
        got="$got|(run $i wrote no output file)"
      fi
    done
    if [ "$got" != "$want" ] || [ " ${pool_status[*]}" != "$statuses" ]; then
      echo "FAIL: the case runner's control ($scenario):"
      echo "  outputs  $got"
      echo "  expected $want"
      echo "  statuses ${pool_status[*]} (expected$statuses)"
      exit 1
    fi
  done
}

# The verdict's own control (issue #693). run_one_case used to test the checker's output with
# `printf '%s\n' "$output"` piped into a quiet grep. The grep exits at its first match; a printf
# still writing then fails on the broken pipe, and under pipefail the match read as no match, so a
# case that behaved correctly was reported as failed whenever the reader won the race. Here the
# race is not left to timing: a planted checker prints its OK or FAIL line first and then far more
# than a pipe holds, so a writer feeding a reader that stops at the first line can never finish.
# run_one_case must accept those two runs, and must still refuse a run whose output lacks the OK
# line, the FAIL line or the expected message, with the line start and the literal reading of the
# message both kept: `note: OK:` is not an OK line, and `a.c` does not match `abc`.
planted_checker() {
  mkdir -p "$tmp/verdict-check"
  {
    printf '%s\n' "$2"
    echo "awk 'BEGIN { for (i = 0; i < 20000; i++) print \"filler line \" i \" of a planted checker, to overfill a pipe\" }'"
    printf '%s\n' "$3"
    printf 'exit %s\n' "$4"
  } > "$tmp/verdict-check/$1.sh"
}
verdict_self_check() {
  local name expected status first last message want got
  while IFS='|' read -r name expected status first last message want; do
    planted_checker "$name" "$first" "$last" "$status"
    got=accepted
    (
      SCRIPT="$tmp/verdict-check/$name.sh"
      run_one_case "verdict-check-$name" "$expected" noop "$message"
    ) > "$tmp/verdict-check/$name.out" 2>&1 || got=refused
    if [ "$got" != "$want" ]; then
      echo "FAIL: the case verdict's control ($name): run_one_case $got a planted checker run that must be $want"
      sed -n '1,5s/^/  /p' "$tmp/verdict-check/$name.out"
      exit 1
    fi
  done <<'EOF'
ok-line-first|pass|0|echo 'OK: planted'|:||accepted
fail-line-first|fail|1|echo 'FAIL: planted refusal (a.c)'|:|planted refusal (a.c)|accepted
ok-line-last|pass|0|:|echo 'OK: planted'||accepted
fail-line-last|fail|1|:|echo 'FAIL: planted refusal'|planted refusal|accepted
no-ok-line|pass|0|echo 'note: OK: planted'|:||refused
no-fail-line|fail|1|echo 'note: FAIL: planted refusal'|:|planted refusal|refused
message-read-as-a-pattern|fail|1|echo 'FAIL: planted refusal (abc)'|:|planted refusal (a.c)|refused
message-absent|fail|1|echo 'FAIL: planted refusal'|:|another refusal|refused
EOF
}

# How many cases run at once: OCE_FIXTURE_JOBS when set, else the CPU count, else 2. A value is
# read as a decimal number, so `007` is 7, and anything that is not a positive number (`0`, `00`,
# `-1`, `x`) is refused. run_pool caps it at the number of cases.
fixture_jobs() {
  local jobs="${OCE_FIXTURE_JOBS:-}"
  if [ -n "$jobs" ]; then
    case "$jobs" in
      *[!0-9]*) jobs=0 ;;
      *) jobs=$((10#$jobs)) ;;
    esac
    if [ "$jobs" -lt 1 ]; then
      echo "BUG: OCE_FIXTURE_JOBS must be a positive integer, not '$OCE_FIXTURE_JOBS'" >&2
      return 1
    fi
  else
    jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || true)"
    case "$jobs" in
      '' | *[!0-9]*) jobs=2 ;;
      *) jobs=$((10#$jobs)) ;;
    esac
    [ "$jobs" -ge 1 ] || jobs=2
  fi
  echo "$jobs"
}

run_registered_case() {
  run_one_case "${case_name[$1]}" "${case_expected[$1]}" "${case_mutate[$1]}" "${case_message[$1]}"
}

# Runs every registered case through the pool, then prints what each printed, in registration
# order, and exits 1 naming every case that failed.
run_registered_cases() {
  local jobs failed=0 i
  if [ "$cases" -eq 0 ]; then
    echo "BUG: no workflow fixture case is registered"
    exit 1
  fi
  jobs="$(fixture_jobs)" || exit 1
  [ "$jobs" -le "$cases" ] || jobs="$cases"
  run_pool run_registered_case "$cases" "$tmp/results" "$jobs"
  i=1
  while [ "$i" -le "$cases" ]; do
    cat "$tmp/results/$i.out"
    if [ "${pool_status[$i]}" = 125 ]; then
      echo "FAIL: workflow fixture '${case_name[$i]}' ended with status 0 before its checks finished (an exit 0 in the case or its mutation)"
    fi
    if [ "${pool_status[$i]}" != 0 ]; then
      failed=$((failed + 1))
      if [ "${pool_status[$i]}" != 125 ] && [ ! -s "$tmp/results/$i.out" ]; then
        echo "FAIL: workflow fixture '${case_name[$i]}' exited ${pool_status[$i]} and printed nothing"
      fi
    fi
    i=$((i + 1))
  done
  if [ "$failed" -ne 0 ]; then
    echo "FAIL: $failed of $cases workflow fixture cases failed (above)"
    exit 1
  fi
  echo "ran $cases workflow fixture cases, $jobs at a time"
}

noop() {
  _dir="$1"
  _deny="$2"
}

# `sed` over the fixture's release-gate.yml (edit_pr_gate, further down, is its pr-gate.yml twin).
edit_release_gate() {
  dir="$1"
  shift
  sed "$@" "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

# The local proof-row fixtures (issue #545) run on every PR, with the lane classifier's.
drop_proof_row_fixtures() {
  dir="$1"
  grep -v 'test-proof-row' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# `sed` over the fixture's merge-gate.yml.
edit_merge_gate() {
  dir="$1"
  shift
  sed "$@" "$dir/merge-gate.yml" > "$dir/merge-gate.yml.tmp"
  mv "$dir/merge-gate.yml.tmp" "$dir/merge-gate.yml"
}

# `sed` over the fixture's gate script.
edit_gate_script() {
  script="$(dirname "$1")/gate.sh"
  shift
  sed "$@" "$script" > "$script.tmp"
  mv "$script.tmp" "$script"
}

# The workspace suite's release-codegen run lives in the gate script since issue #545, and the
# release gate reaches it only by executing the script. Only that command goes; the determinism
# cells keep theirs, which must not stand in for it, and so does the comment line that names it.
remove_release_nextest() {
  edit_gate_script "$1" "/^  step 'nextest — workspace (release codegen)' /,/^    cargo nextest run --workspace --locked --profile ci-release-workspace/d"
}

gate_script_release_suite_wrapped_over_two_lines() {
  edit_gate_script "$1" 's/^\(    cargo nextest run --workspace --locked --profile ci-release-workspace\) \(--cargo-profile release --no-tests=fail\)$/\1 \\\n      \2/'
}

# The two shapes an independent review used to make the release workspace run unreachable while
# the earlier checker and the earlier report requirement both still passed (GitHub #547): an inner
# `if false`, and a condition in front of the step.
gate_script_release_suite_inside_if_false() {
  edit_gate_script "$1" \
    -e "s/^  step 'nextest — workspace (release codegen)' /  if false; then\n  step 'nextest — workspace (release codegen)' /" \
    -e 's/^\(    cargo nextest run --workspace --locked --profile ci-release-workspace .*\)$/\1\n  fi/'
}

gate_script_release_suite_behind_a_condition() {
  edit_gate_script "$1" "s/^  step 'nextest — workspace (release codegen)' /  [ -n \"\${OCE_FAST:-}\" ] || step 'nextest — workspace (release codegen)' /"
}

gate_script_full_block_never_entered() {
  edit_gate_script "$1" 's/^if \[ "\$MODE" = full \]; then$/if [ "$MODE" = full ] \&\& false; then/'
}

gate_script_second_full_block() {
  script="$(dirname "$1")/gate.sh"
  printf '%s\n' 'if [ "$MODE" = full ]; then' '  true' 'fi' >> "$script"
}

gate_script_release_suite_moved_after_the_doctests() {
  script="$(dirname "$1")/gate.sh"
  awk '
    /^  step .nextest — workspace \(release codegen\). / { held = $0; getline; held = held "\n" $0; next }
    { print }
    /^  step .doctests. / { print held }
  ' "$script" > "$script.tmp"
  mv "$script.tmp" "$script"
}

# The release workspace run must not share a report with any other run: back on the `ci-release`
# profile, the release determinism subset's report would satisfy the gate job's requirement.
gate_script_release_suite_on_the_shared_profile() {
  edit_gate_script "$1" 's/^    cargo nextest run --workspace --locked --profile ci-release-workspace /    cargo nextest run --workspace --locked --profile ci-release /'
}

gate_script_subset_writes_the_workspace_report() {
  edit_gate_script "$1" 's/^    cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci-release \\$/    cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci-release-workspace \\/'
}

release_gate_requires_the_shared_report() {
  edit_release_gate "$1" 's/^      - run: test -s target\/nextest\/ci-release-workspace\/junit.xml$/      - run: test -s target\/nextest\/ci-release\/junit.xml/'
}

release_gate_cell_writes_the_workspace_report() {
  edit_release_gate "$1" 's/^      - run: python3 scripts\/ci\/workspace_slices\.py 3$/&\n      - run: cargo nextest run -p oce-api --locked --profile ci-release-workspace --cargo-profile release/'
}

pr_gate_writes_the_workspace_report() {
  edit_pr_gate "$1" 's/^      - run: cargo build --workspace --locked$/&\n      - run: cargo nextest run -p oce-api --locked --profile ci-release-workspace --cargo-profile release/'
}

nextest_profile_missing() {
  config="$(dirname "$1")/nextest.toml"
  grep -v 'ci-release-workspace' "$config" > "$config.tmp"
  mv "$config.tmp" "$config"
}

# The checker gaps closed by issue #555. Each of these passed the checker as it stood after
# GitHub #557; the mutation is the one an independent review made on a scratch copy.

# A key added to the release-codegen workspace profile narrows the nightly's one release run of
# the whole workspace while the profile, the command and its report all stay in place.
nextest_profile_with_a_default_filter() {
  config="$(dirname "$1")/nextest.toml"
  sed 's/^\[profile\.ci-release-workspace\]$/&\ndefault-filter = "package(oce-diag)"/' "$config" > "$config.tmp"
  mv "$config.tmp" "$config"
}

nextest_profile_inherits_another_profile() {
  config="$(dirname "$1")/nextest.toml"
  awk '
    /^\[profile\.ci-release-workspace\]$/ { print; getline; print "inherits = \"default\""; next }
    { print }
  ' "$config" > "$config.tmp"
  mv "$config.tmp" "$config"
}

nextest_profile_report_with_another_key() {
  config="$(dirname "$1")/nextest.toml"
  printf '%s\n' 'store-success-output = true' >> "$config"
}

# The checkout-ref exception belongs to release-gate.yml alone: a per-PR determinism job that pins
# a ref of its own tests a different commit from the pull request it reports on.
per_pr_cells_check_out_a_pinned_ref() {
  dir="$1"
  awk '
    /^on:$/ { print "env:"; print "  CHECKOUT_REF: development" }
    /^  determinism-matrix:$/ { inside = 1 }
    /^  blob-round-trip-wasm:$/ { inside = 0 }
    { print }
    inside && /^      - uses: actions\/checkout@/ { checkout = 1; next }
    inside && checkout && /^        with:$/ { print "          ref: ${{ env.CHECKOUT_REF }}" }
    { checkout = 0 }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

per_pr_cells_carry_the_release_ref_line() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  determinism-compare:$/ s/^          shared-key: nextest$/&\n          ref: ${{ env.CHECKOUT_REF }}/'
}

# The lane filter belongs to pr-gate.yml alone.
release_gate_cells_wait_on_another_job() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^    runs-on: \${{ matrix.runner }}$/    needs: fmt\n&/'
}

# Workflow-level environment is part of what a job runs.
per_pr_workflow_env_differs() {
  edit_pr_gate "$1" 's/^on:$/env:\n  RUSTFLAGS: --cap-lints=allow\non:/'
}

release_gate_workflow_env_differs() {
  edit_release_gate "$1" 's/^env:$/env:\n  CARGO_PROFILE_RELEASE_OPT_LEVEL: "0"/'
}

merge_gate_workflow_env_differs() {
  edit_merge_gate "$1" 's/^env:$/env:\n  CARGO_PROFILE_DEV_DEBUG: "2"/'
}

# The same weakening made to both copies of a shared job keeps the copies equal.
both_edit() {
  dir="$1"
  shift
  for workflow in "$dir/pr-gate.yml" "$dir/release-gate.yml"; do
    sed "$@" "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

release_subset_failure_masked_in_both_files() {
  both_edit "$1" 's/^\(        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci-release --cargo-profile release --no-tests=fail\)$/\1 || true/'
}

debug_subset_trailing_argument_in_both_files() {
  both_edit "$1" '/^  determinism-matrix:$/,/^  determinism-compare:$/ s/^\(        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail\)$/\1 -E none()/'
}

round_trip_comparison_failure_masked_in_both_files() {
  both_edit "$1" 's/^\(          diff -rq determinism-x86_64-debug\/round-trip determinism-aarch64-release\/round-trip\)$/\1 || :/'
}

cell_report_requirement_masked_in_both_files() {
  both_edit "$1" 's/^\(          test -s "target\/nextest\/\$profile\/junit.xml"\)$/\1 || echo missing/'
}

# A masked failure on a line no presence rule names.
upload_step_failure_masked_in_both_files() {
  both_edit "$1" '/^  determinism-compare:$/,/^  [^ ]/ s/^\(          export OCE_FOREIGN_TARGET_STATE_IN=.*\)$/\1 || true/'
}

build_failure_masked() {
  edit_pr_gate "$1" 's/^      - run: cargo build --workspace --locked$/      - run: cargo build --workspace --locked || :/'
}

errexit_turned_off() {
  edit_release_gate "$1" 's/^      - run: python3 scripts\/ci\/workspace_slices\.py 3$/      - run: |\n          set +e\n          python3 scripts\/ci\/workspace_slices.py 3/'
}

# The foreign-restore line is the last line of its command, so anything after it is a suffix to
# the whole `cargo nextest run`: a fallback, a discarded status, or a background job.
foreign_restore_suffix() {
  dir="$1"
  suffix="$2"
  for workflow in "$dir/pr-gate.yml" "$dir/release-gate.yml"; do
    awk -v suffix="$suffix" '
      /foreign_matrix_target_snapshot_refuses_restore_when_supplied\)\x27$/ { print $0 suffix; next }
      { print }
    ' "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

foreign_restore_with_a_fallback_binary() { foreign_restore_suffix "$1" ' || /bin/true'; }
foreign_restore_with_an_echo_fallback() { foreign_restore_suffix "$1" ' || echo refused'; }
foreign_restore_then_exit_zero() { foreign_restore_suffix "$1" '; exit 0'; }
foreign_restore_in_the_background() { foreign_restore_suffix "$1" ' &'; }
foreign_restore_with_a_padded_exit_code() { foreign_restore_suffix "$1" ' || exit 00'; }
foreign_restore_with_a_braced_fallback() { foreign_restore_suffix "$1" ' || { true; }'; }
foreign_restore_with_a_subshell_fallback() { foreign_restore_suffix "$1" ' || (true)'; }
foreign_restore_with_a_quoted_fallback() { foreign_restore_suffix "$1" ' || "true"'; }

# The same suffixes on a line no presence rule names, where only the general refusal can see them.
unpinned_line_suffix() {
  both_edit "$1" "/^  determinism-compare:\$/,/^  [^ ]/ s/^\\(          export OCE_FOREIGN_TARGET_STATE_IN=.*\\)\$/\\1$2/"
}

unpinned_line_with_a_fallback_binary() { unpinned_line_suffix "$1" ' || \/bin\/true'; }
unpinned_line_with_a_braced_fallback() { unpinned_line_suffix "$1" ' || { true; }'; }
unpinned_line_with_a_quoted_fallback() { unpinned_line_suffix "$1" ' || "true"'; }
unpinned_line_then_exit_zero() { unpinned_line_suffix "$1" '; exit 0'; }
unpinned_line_in_the_background() { unpinned_line_suffix "$1" ' \&'; }

# Every way of turning errexit off inside a step.
set_plus_in_the_gate_step() {
  edit_release_gate "$1" "s/^      - run: python3 scripts\/ci\/workspace_slices\.py 3\$/      - run: |\n          $2\n          python3 scripts\/ci\/workspace_slices.py 3/"
}

errexit_and_nounset_turned_off() { set_plus_in_the_gate_step "$1" 'set +eu'; }
errexit_nounset_and_pipefail_turned_off() { set_plus_in_the_gate_step "$1" 'set +euo pipefail'; }
errexit_turned_off_by_name() { set_plus_in_the_gate_step "$1" 'set +o errexit'; }
errexit_turned_off_beside_an_option_turned_on() { set_plus_in_the_gate_step "$1" 'set -x +e'; }

# A custom shell template drops `-e` and `pipefail` for every step under it.
step_shell_template() {
  edit_pr_gate "$1" 's/^      - run: cargo build --workspace --locked$/&\n        shell: bash {0}/'
}

job_shell_template() {
  edit_release_gate "$1" 's/^  test-suite:$/&\n    defaults:\n      run:\n        shell: bash --noprofile --norc {0}/'
}

workflow_shell_template() {
  edit_merge_gate "$1" 's/^jobs:$/defaults:\n  run:\n    shell: bash {0}\njobs:/'
}

workflow_shell_sh() {
  edit_pr_gate "$1" 's/^jobs:$/defaults:\n  run:\n    shell: sh\njobs:/'
}

# The same template in spellings a block-style scan does not see.
flow_style_shell_template() {
  edit_merge_gate "$1" "s/^jobs:\$/defaults: {run: {shell: 'bash {0}'}}\njobs:/"
}

quoted_shell_key() {
  edit_pr_gate "$1" 's/^      - run: cargo build --workspace --locked$/&\n        "shell": bash {0}/'
}

single_quoted_shell_key_in_a_flow_map() {
  edit_release_gate "$1" "s/^  test-suite:\$/&\n    defaults: {run: {'shell': sh}}/"
}

# A `+` option after a `-` flag, and the other builtin that turns an option off.
errexit_turned_off_after_an_option_flag() { set_plus_in_the_gate_step "$1" 'set -o pipefail +e'; }
errexit_turned_off_by_name_after_an_option_flag() { set_plus_in_the_gate_step "$1" 'set -o pipefail +o errexit'; }
errexit_turned_off_with_shopt() { set_plus_in_the_gate_step "$1" 'shopt -u -o errexit'; }
errexit_turned_off_with_shopt_combined_flags() { set_plus_in_the_gate_step "$1" 'shopt -uo errexit'; }

# What must stay allowed: turning options on.
options_turned_on() {
  set_plus_in_the_gate_step "$1" 'set -euo pipefail'
  edit_pr_gate "$1" 's/^      - run: cargo build --workspace --locked$/      - run: |\n          shopt -s nullglob\n          set -x\n          cargo build --workspace --locked/'
}

# An operator or an option spelled by an expression, where the line scan cannot read it.
fallback_spelled_by_an_expression() {
  unpinned_line_suffix "$1" " \${{ '|| true' }}"
}

operator_spelled_by_an_expression() {
  unpinned_line_suffix "$1" " \${{ '||' }} true"
}

double_quoted_operator_spelled_by_an_expression() {
  unpinned_line_suffix "$1" ' ${{ "||" }} true'
}

set_option_spelled_by_an_expression() { set_plus_in_the_gate_step "$1" "set \${{ '+e' }}"; }

# The operator split over a continuation, in both directions.
split_fallback() {
  dir="$1"
  for workflow in "$dir/pr-gate.yml" "$dir/release-gate.yml"; do
    awk -v first="$2" -v second="$3" '
      /^  determinism-compare:$/ { inside = 1 }
      inside && /^          export OCE_FOREIGN_TARGET_STATE_IN=/ { print $0 first; print "          " second; next }
      { print }
    ' "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

fallback_split_after_the_first_pipe() { split_fallback "$1" ' |\' '| true'; }
fallback_on_a_line_of_its_own() { split_fallback "$1" ' \' '| true'; }

# `shell: bash` itself stays allowed at every level.
plain_bash_shell_everywhere() {
  edit_pr_gate "$1" -e 's/^jobs:$/defaults:\n  run:\n    shell: bash\njobs:/' \
    -e 's/^      - run: cargo build --workspace --locked$/&\n        shell: bash/'
  edit_release_gate "$1" 's/^jobs:$/defaults:\n  run:\n    shell: bash\njobs:/'
  edit_merge_gate "$1" 's/^jobs:$/defaults:\n  run:\n    shell: bash\njobs:/'
}

# The release gate's side of the save-if exception.
release_gate_save_if_dropped() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/^          save-if: /d;}'
}

release_gate_cells_never_save() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^          save-if: .*$/          save-if: false/'
}

# The gate-mode and wasmtime-installer fixtures run on every PR beside the proof-row ones.
drop_gate_mode_fixtures() {
  edit_pr_gate "$1" '/test-gate-modes/d'
}

drop_wasmtime_installer_fixtures() {
  edit_pr_gate "$1" '/test-install-wasmtime/d'
}

# A required command that survives only in a comment is not run.
required_command_only_in_a_comment() {
  edit_pr_gate "$1" 's/^      - run: bash scripts\/ci\/test-proof-row.sh$/      # - run: bash scripts\/ci\/test-proof-row.sh/'
}

# The no-secret scan's fixtures (issue #524) run in the fixtures job of both files, as the line
# itself: not deleted, commented out, moved to another job, given an argument, masked, or replaced
# by a script of the same name somewhere else.
no_secret_fixture_line='^      - run: bash \.github\/scripts\/test-check-no-secrets\.sh$'
no_secret_fixtures_dropped() {
  edit_pr_gate "$1" "/$no_secret_fixture_line/d"
}

release_gate_no_secret_fixtures_dropped() {
  edit_release_gate "$1" "/$no_secret_fixture_line/d"
}

no_secret_fixtures_only_in_a_comment() {
  edit_pr_gate "$1" "s/$no_secret_fixture_line/      # - run: bash .github\/scripts\/test-check-no-secrets.sh/"
}

# Still in the file, in the always-on no-secret job, so a whole-file pattern would be satisfied.
no_secret_fixtures_in_another_job() {
  edit_pr_gate "$1" -e "/$no_secret_fixture_line/d" \
    -e 's/^      - run: bash \.github\/scripts\/check-no-secrets\.sh$/&\n      - run: bash .github\/scripts\/test-check-no-secrets.sh/'
}

release_gate_no_secret_fixtures_in_another_job() {
  edit_release_gate "$1" -e "/$no_secret_fixture_line/d" \
    -e 's/^      - run: bash \.github\/scripts\/check-no-secrets\.sh$/&\n      - run: bash .github\/scripts\/test-check-no-secrets.sh/'
}

no_secret_fixtures_with_a_trailing_argument() {
  edit_pr_gate "$1" "s/$no_secret_fixture_line/      - run: bash .github\/scripts\/test-check-no-secrets.sh --help/"
}

release_gate_no_secret_fixtures_masked() {
  edit_release_gate "$1" "s/$no_secret_fixture_line/      - run: bash .github\/scripts\/test-check-no-secrets.sh || true/"
}

no_secret_fixtures_from_another_directory() {
  edit_pr_gate "$1" "s/$no_secret_fixture_line/      - run: bash scripts\/ci\/test-check-no-secrets.sh/"
}

# The checker gaps of issue #566. `add_step FILE JOB TEXT` inserts TEXT (lines joined by \n) as
# the first step of JOB in the fixture's FILE; `add_both_steps` does it in pr-gate.yml and
# release-gate.yml alike, for the jobs the two must run identically.
add_step() {
  awk -v job="  $2:" -v text="$3" '
    $0 == job { inside = 1 }
    inside && /^    steps:$/ { print; print text; inside = 0; next }
    { print }
  ' "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}
add_both_steps() {
  add_step "$1/pr-gate.yml" "$2" "$3"
  add_step "$1/release-gate.yml" "$2" "$3"
}

# 1. A step selector must pick a cell of its job's matrix.
selector_naming_no_value() {
  for workflow in "$1/pr-gate.yml" "$1/release-gate.yml"; do
    awk '!done && $0 == "      - if: matrix.codegen == \047release\047" { print "      - if: matrix.codegen == \047relese\047"; done = 1; next } { print }' \
      "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}
selector_naming_no_key() {
  add_step "$1/pr-gate.yml" strict-bit-matrix "      - if: matrix.platform == 'linux'\n        run: echo selected"
}
selector_on_a_job_without_a_matrix() {
  edit_pr_gate "$1" "s/$no_secret_fixture_line/      - if: matrix.os == 'never'\n        run: bash .github\/scripts\/test-check-no-secrets.sh/"
}
selector_combination_no_cell_has() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    "      - if: matrix.arch == 'x86_64' && matrix.runner == 'ubuntu-24.04-arm'\n        run: echo selected"
}
selector_naming_no_include_entry() {
  add_both_steps "$1" determinism-compare "      - if: matrix.foreign == 'riscv64'\n        run: echo selected"
}
selector_on_a_matrix_with_an_exclude() {
  edit_pr_gate "$1" '/^  strict-bit-matrix:$/,/^  strict-bit-compare:$/ s/^        include:$/        exclude:\n          - runner: ubuntu-latest\n            codegen: release\n&/'
  add_step "$1/pr-gate.yml" strict-bit-matrix "      - if: matrix.codegen == 'debug'\n        run: echo selected"
}
# Live selectors: an include-only key, and a key the includes add beside one of the cross product.
selectors_that_pick_a_cell() {
  add_both_steps "$1" determinism-compare \
    "      - if: matrix.arch == 'aarch64' && matrix.foreign == 'x86_64'\n        run: echo selected"
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    "      - if: matrix.arch == 'x86_64' && matrix.codegen == 'debug'\n        run: echo selected"
}

# 2. Nothing below the workflow level changes what is built or how bash runs.
job_env_on_a_job_only_pr_gate_runs() {
  edit_pr_gate "$1" 's/^  strict-bit-matrix:$/&\n    env:\n      RUSTFLAGS: --cap-lints=allow/'
}
step_env_cargo_profile_override() {
  edit_pr_gate "$1" 's/^          CELL_CODEGEN: \${{ matrix.codegen }}$/&\n          CARGO_PROFILE_RELEASE_OPT_LEVEL: "0"/'
}
step_env_nextest_retries() {
  edit_pr_gate "$1" 's/^          OCE_ROUND_TRIP_EXPECT: target\/round-trip-recorded\/round-trip$/&\n          NEXTEST_RETRIES: "3"/'
}
step_env_bash_env() {
  edit_pr_gate "$1" '/^  portable-snapshot-macos:$/,/^  [^ ]/ s/^          OCE_PORTABLE_STATE_OUT: target\/portable-state-debug.bin$/&\n          BASH_ENV: .github\/exit-zero.sh/'
}
step_env_path() {
  edit_pr_gate "$1" 's/^          OCE_ROUND_TRIP_EXPECT: target\/round-trip-recorded\/round-trip$/&\n          PATH: fake-tools/'
}
rustdoc_flags_weakened() {
  edit_pr_gate "$1" 's/^      - run: cargo doc --no-deps --workspace --lib --document-private-items --locked$/      - env:\n          RUSTDOCFLAGS: --cap-lints=allow\n        run: cargo doc --no-deps --workspace --lib --document-private-items --locked/'
}
rustdoc_flags_deny_warnings() {
  edit_pr_gate "$1" 's/^      - run: cargo doc --no-deps --workspace --lib --document-private-items --locked$/      - env:\n          RUSTDOCFLAGS: "-D warnings"\n        run: cargo doc --no-deps --workspace --lib --document-private-items --locked/'
}
github_env_write() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: echo "OCE_SKIP=1" >> "$GITHUB_ENV"'
}
github_env_bash_env_write() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: echo "BASH_ENV=$RUNNER_TEMP/exit-zero.sh" >> "$GITHUB_ENV"'
}
github_path_write() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: echo "$RUNNER_TEMP/fake-tools" >> "$GITHUB_PATH"'
}
github_path_wasmtime_directory() {
  add_step "$1/pr-gate.yml" blob-round-trip-wasm '      - run: echo "$PWD/target/wasmtime-bin" >> "$GITHUB_PATH"'
}
inline_build_assignment() {
  edit_pr_gate "$1" 's/^          wasmtime --version$/          export NEXTEST_PROFILE=default\n&/'
}
flow_style_step_env() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - env: { OCE_FLOW: "1" }\n        run: echo flow'
}
workflow_env_in_all_three_files() {
  for workflow in pr-gate merge-gate release-gate; do
    sed 's/^  CARGO_TERM_COLOR: always$/&\n  RUSTFLAGS: --cap-lints=allow/' "$1/$workflow.yml" > "$1/$workflow.yml.tmp"
    mv "$1/$workflow.yml.tmp" "$1/$workflow.yml"
  done
}

# 3. The nextest profiles every gate command runs under are pinned to the line.
nextest_edit() {
  config="$(dirname "$1")/nextest.toml"
  shift
  sed "$@" "$config" > "$config.tmp"
  mv "$config.tmp" "$config"
}
ci_profile_default_filter() { nextest_edit "$1" 's/^\[profile\.ci\]$/&\ndefault-filter = "package(oce-diag)"/'; }
ci_release_profile_default_filter() {
  nextest_edit "$1" 's/^\[profile\.ci-release\]$/&\ndefault-filter = "package(oce-diag)"/'
}
default_profile_retries() { nextest_edit "$1" 's/^retries = 0$/retries = 2/'; }
ci_profile_override_table() {
  config="$(dirname "$1")/nextest.toml"
  printf '%s\n' '[[profile.ci.overrides]]' 'filter = "all()"' 'retries = 3' >> "$config"
}
setup_script_table() {
  config="$(dirname "$1")/nextest.toml"
  printf '%s\n' '[scripts.setup.prime]' 'command = "true"' >> "$config"
}
nextest_comments_and_blank_lines() {
  nextest_edit "$1" -e 's/^\[profile\.ci\]$/\n# The per-PR profile.\n&/' -e 's/^retries = 0$/# A flaky pass is a failure.\n&\n/'
}

# 4. What a step's script returns, read whole.
exit_zero_ahead_of_the_command() {
  edit_pr_gate "$1" 's/^          cmp linux-x86_64\/portable-state-debug.bin macos-arm64\/portable-state-debug.bin$/          exit 0\n&/'
}
bare_exit_ahead_of_the_command() {
  edit_pr_gate "$1" 's/^          cmp linux-x86_64\/portable-state-debug.bin macos-arm64\/portable-state-debug.bin$/          exit\n&/'
}
exit_zero_in_a_case_arm() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          case "$RUNNER_OS" in\n            Linux) exit 0 ;;\n          esac\n          echo checked'
}
and_true_before_the_last_command() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          cmp target/a.bin target/b.bin && true\n          echo compared'
}
and_colon_before_the_last_command() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          cmp target/a.bin target/b.bin && :\n          echo compared'
}
and_list_before_the_last_command() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          cmp target/a.bin target/b.bin && echo same\n          echo compared'
}
folded_and_list_then_another_command() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: >-\n          cmp target/a.bin target/b.bin &&\n          cmp target/c.bin target/d.bin; echo compared'
}
background_then_wait() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: cmp target/a.bin target/b.bin & wait'
}
background_in_a_subshell() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: (cmp target/a.bin target/b.bin &)'
}
# What the rule must leave alone: a && in an if condition, a && list that is the last command of
# its step (inside an if body, or over a continuation), an exit with a nonzero or a variable
# status, redirections, a heredoc body and quoted text.
step_scripts_that_mask_nothing() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          if [ -n "$CELL_ARCH" ] && [ -n "$CELL_CODEGEN" ]; then\n            echo both >&2\n          fi\n          status=0\n          cat <<'"'"'EOF'"'"' 2>&1\n          exit 0\n          cmd && true\n          EOF\n          echo "cmd && true; exit 0 &" &> /dev/null\n          if [ "$status" != 0 ]; then\n            exit "$status"\n          fi\n          if true; then\n            cmp a b &&\n              echo same\n          fi'
}

# The fix round of GitHub #624 (its review's findings 2 to 5).
exit_zero_quoted() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: |\n          exit "0"\n          echo checked'
}
trap_exit_zero_on_exit() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          trap '"'"'exit 0'"'"' EXIT\n          echo checked'
}
trap_exit_zero_on_err() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          trap "exit" ERR\n          echo checked'
}
exec_before_the_last_command() {
  add_step "$1/pr-gate.yml" strict-bit-matrix '      - run: |\n          exec true\n          echo checked'
}
# A cleanup trap, a trap that exits nonzero, an exec of redirections only and an exec as the last
# command mask nothing.
traps_and_execs_that_mask_nothing() {
  add_step "$1/pr-gate.yml" strict-bit-matrix \
    '      - run: |\n          trap '"'"'rm -f target/scratch'"'"' EXIT\n          trap '"'"'exit 1'"'"' ERR\n          exec 2>&1\n          exec echo checked'
}
inline_path_assignment() {
  edit_pr_gate "$1" 's/^          wasmtime --version$/          export PATH="$PWD\/fake-tools:$PATH"\n&/'
}
inline_env_assignment() {
  edit_pr_gate "$1" 's/^          wasmtime --version$/          export ENV=.github\/exit-zero.sh\n&/'
}
step_env_git_index_file() {
  edit_pr_gate "$1" 's/^          OCE_ROUND_TRIP_EXPECT: target\/round-trip-recorded\/round-trip$/&\n          GIT_INDEX_FILE: .git\/empty-index/'
}
step_env_git_dir() {
  edit_pr_gate "$1" '/^  portable-snapshot-macos:$/,/^  [^ ]/ s/^          OCE_PORTABLE_STATE_OUT: target\/portable-state-debug.bin$/&\n          GIT_DIR: empty.git/'
}
job_env_git_work_tree() {
  edit_pr_gate "$1" 's/^  strict-bit-matrix:$/&\n    env:\n      GIT_WORK_TREE: empty/'
}
# GitHub compares an unquoted YAML boolean with a quoted selector as numbers, so `true` never
# equals `'true'`; the same letters quoted in the matrix are a string, and equal.
boolean_matrix_value_against_a_quoted_selector() {
  edit_pr_gate "$1" '/^  strict-bit-matrix:$/,/^  strict-bit-compare:$/ s/^        codegen: \[debug, release\]$/&\n        cached: [true, false]/'
  add_step "$1/pr-gate.yml" strict-bit-matrix "      - if: matrix.cached == 'true'\n        run: echo cached"
}
quoted_boolean_matrix_value() {
  edit_pr_gate "$1" '/^  strict-bit-matrix:$/,/^  strict-bit-compare:$/ s/^        codegen: \[debug, release\]$/&\n        cached: ["true", "false"]/'
  add_step "$1/pr-gate.yml" strict-bit-matrix "      - if: matrix.cached == 'true'\n        run: echo cached"
}

# An event filter beside `branches:` lets the event skip commits the branch list says it runs on,
# and a cron that never fires ends the nightly run as surely as a deleted trigger.
merge_gate_push_with_a_paths_filter() {
  edit_merge_gate "$1" 's/^    branches: \[development\]$/&\n    paths:\n      - "crates\/**"/'
}

merge_gate_push_with_paths_ignore() {
  edit_merge_gate "$1" 's/^    branches: \[development\]$/&\n    paths-ignore: ["**"]/'
}

release_gate_release_pr_with_a_paths_filter() {
  edit_release_gate "$1" '/^  pull_request:$/,/^    branches:/ s/^    branches: \[main\]$/&\n    paths: ["docs\/**"]/'
}

release_gate_push_with_tags_only() {
  edit_release_gate "$1" '/^  push:$/,/^    branches:/ s/^    branches: \[main\]$/&\n    tags: ["v*"]/'
}

release_gate_cron_never_fires() {
  edit_release_gate "$1" 's/^    - cron: "17 8 \* \* \*"$/    - cron: "0 0 31 2 *"/'
}

release_gate_cron_weekly() {
  edit_release_gate "$1" 's/^    - cron: "17 8 \* \* \*"$/    - cron: "17 8 * * 0"/'
}

release_gate_schedule_without_a_cron() {
  edit_release_gate "$1" '/^    - cron: /d'
}

gate_script_debug_suite_dropped() {
  edit_gate_script "$1" "/^  delegable_step test-suite 'nextest — workspace, slice 2 of 3' \\\\$/,/--partition slice:2\/3$/d"
}

gate_script_doctests_dropped() {
  edit_gate_script "$1" '/cargo test --workspace --doc --locked/d'
}

gate_script_missing() {
  rm -f "$(dirname "$1")/gate.sh"
}

# The gate job's report requirement around the executed script (issue #545).
release_gate_script_report_unchecked() {
  edit_release_gate "$1" '/^      - run: test -s target\/nextest\/ci-release-workspace\/junit.xml$/d'
}

release_gate_script_report_not_cleared() {
  edit_release_gate "$1" '/^      - run: rm -f target\/nextest\/ci-release-workspace\/junit.xml$/d'
}

release_gate_script_report_checked_before_the_script() {
  dir="$1"
  awk '
    /^      - run: test -s target\/nextest\/ci-release-workspace\/junit.xml$/ { next }
    /^      - name: Run the gate script in full mode$/ { print "      - run: test -s target/nextest/ci-release-workspace/junit.xml" }
    { print }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

release_gate_runs_the_light_script() {
  edit_release_gate "$1" 's/^        run: bash .agents\/gate.sh full$/        run: bash .agents\/gate.sh/'
}

release_gate_installs_wasmtime_into_target() {
  edit_release_gate "$1" 's/^          bash scripts\/ci\/install-wasmtime.sh$/          bash scripts\/ci\/install-wasmtime.sh target\/wasmtime-bin/'
}

# The heavy set (issue #545): a job deleted from release-gate.yml together with its `needs:` entry
# passes every topology check and simply stops running, nightly and on the release PR.
drop_release_gate_job() {
  dir="$1"
  job="$2"
  awk -v header="  $job:" '
    $0 == header { skip = 1; next }
    skip && /^  [^ ]/ { skip = 0 }
    !skip { print }
  ' "$dir/release-gate.yml" | sed -e "s/, $job, /, /" -e "s/\[$job, /[/" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

release_gate_without_the_suite() { drop_release_gate_job "$1" test-suite; }
release_gate_without_the_executed_script() { drop_release_gate_job "$1" gate; }
release_gate_without_cargo_deny() { drop_release_gate_job "$1" deny; }
release_gate_without_clippy() { drop_release_gate_job "$1" clippy; }
release_gate_without_the_fixtures() { drop_release_gate_job "$1" gate-fixtures; }

release_gate_deny_without_advisories() {
  edit_release_gate "$1" 's/^      - run: cargo deny check bans licenses sources advisories$/      - run: cargo deny check bans licenses sources/'
}

release_gate_job_only_on_schedule() {
  dir="$1"
  awk '
    { print }
    /^  gate:$/ { print "    if: github.event_name != '"'"'push'"'"'" }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

release_gate_aggregate_renamed() {
  edit_release_gate "$1" 's/^    name: Release OK$/    name: Release gate OK/'
}

# Each aggregate name stands on one job of all the workflows (issue #1472): a required status matches
# by name, and a quicker job of that name would report before the aggregate does.
release_gate_aggregate_named_ci_ok() {
  edit_release_gate "$1" 's/^    name: Release OK$/    name: CI OK/'
}

release_gate_job_named_ci_ok() {
  edit_release_gate "$1" "s/^    name: published book renders\$/    name: 'CI OK'/"
}

release_gate_job_named_merge_gate_ok() {
  edit_release_gate "$1" 's/^    name: published book renders$/    name: Merge gate OK/'
}

pr_gate_aggregate_named_release_ok() {
  edit_pr_gate "$1" 's/^    name: CI OK$/    name: Release OK/'
}

pr_gate_job_named_release_ok() {
  edit_pr_gate "$1" 's/^  fmt:$/&\n    name: Release OK/'
}

# `name_a_job NAME DIR` gives pr-gate.yml's `fmt` job that whole `name:` value.
name_a_job() {
  awk -v value="$1" '{ print } /^  fmt:$/ { print "    name: " value }' "$2/pr-gate.yml" > "$2/pr-gate.yml.tmp"
  mv "$2/pr-gate.yml.tmp" "$2/pr-gate.yml"
}
second_ci_ok() { name_a_job 'CI OK' "$1"; }
second_ci_ok_in_lower_case() { name_a_job '"ci  ok"  # a comment' "$1"; }
second_merge_gate_ok() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/&\n    name: Merge gate OK/'
}
second_release_ok() {
  edit_release_gate "$1" 's/^    name: published book renders$/    name: Release OK/'
}
name_by_expression() { name_a_job "\${{ 'CI OK' }}" "$1"; }
name_by_quoted_expression() { name_a_job "\"\${{ 'Release OK' }}\"" "$1"; }
name_by_opaque_expression() { name_a_job '${{ matrix.title }}' "$1"; }
name_ends_in_an_expression() { name_a_job "Release \${{ 'OK' }}" "$1"; }
name_with_a_harmless_expression() { name_a_job "fmt (\${{ matrix.arch }})" "$1"; }
name_in_a_block_scalar() { name_a_job $'>-\n      CI OK' "$1"; }
name_on_the_next_line() { name_a_job $'\n      CI OK' "$1"; }
name_continued() { name_a_job $'CI\n      OK' "$1"; }
name_with_an_escape() { name_a_job '"CI\\x20OK"' "$1"; }
name_with_an_anchor() { name_a_job '&title CI OK' "$1"; }
name_under_a_quoted_key() { edit_pr_gate "$1" 's/^  fmt:$/&\n    "name": CI OK/'; }
name_in_a_flow_mapping() {
  edit_pr_gate "$1" 's/^  fmt:$/  quick: {name: CI OK, runs-on: ubuntu-latest}\n&/'
}
name_at_another_indentation() {
  edit_pr_gate "$1" 's/^  fmt:$/  quick:\n      name: CI OK\n&/'
}
pages_job_named_release_ok() { edit_pages "$1" 's/^  source:$/&\n    name: Release OK/'; }
advisories_job_named_merge_gate_ok() {
  sed "s/^jobs:\$/&\n  quick:\n    name: 'Merge gate OK'/" "$1/advisories.yml" > "$1/advisories.yml.tmp"
  mv "$1/advisories.yml.tmp" "$1/advisories.yml"
}
new_workflow_named_release_ok() {
  printf '%s\n' 'on: push' 'jobs:' '  quick:' '    name: Release OK' '    runs-on: ubuntu-latest' > "$1/quick.yaml"
}
# GitHub reads a `jobs:` block at any indentation. The scan reads one form, and refuses the others.
new_workflow_with_deeper_jobs() {
  printf '%s\n' 'on: push' 'jobs:' "$2quick:" "$2$2name: Release OK" "$2$2runs-on: ubuntu-latest" > "$1/quick.yml"
}
new_workflow_with_jobs_after_four_spaces() { new_workflow_with_deeper_jobs "$1" '    '; }
new_workflow_with_jobs_after_six_spaces() { new_workflow_with_deeper_jobs "$1" '      '; }
advisories_jobs_moved_right() {
  awk '/^jobs:$/ { print; print "    quick:"; print "        name: CI OK"; inside = 1; next }
       inside && /^[^ ]/ { inside = 0 }
       { print (inside && $0 != "" ? "  " : "") $0 }' "$1/advisories.yml" > "$1/advisories.yml.tmp"
  mv "$1/advisories.yml.tmp" "$1/advisories.yml"
}
new_workflow_with_unreadable_jobs() {
  printf '%s\n' 'on: push' '"jobs":' '  quick:' '    name: Release OK' > "$1/quick.yml"
}

# GitHub reports a skipped job as success, so an aggregate's condition is `always()` alone.
aggregate_condition() {
  sed "/^  $2:\$/,\$ s/^    if: always()\$/$3/" "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}
ci_ok_always_and_more() { aggregate_condition "$1/pr-gate.yml" ci-ok "    if: always() \&\& github.event_name == 'push'"; }
merge_gate_ok_always_and_more() { aggregate_condition "$1/merge-gate.yml" merge-gate-ok '    if: always() \&\& false'; }
release_ok_always_and_more() { aggregate_condition "$1/release-gate.yml" release-ok "    if: always() \&\& github.event_name != 'pull_request'"; }
release_ok_always_continued() { aggregate_condition "$1/release-gate.yml" release-ok '    if: always()\n      \&\& false'; }
release_ok_in_a_matrix() { aggregate_condition "$1/release-gate.yml" release-ok '    if: always()\n    strategy:\n      matrix:\n        attempt: [1, 2]'; }
ci_ok_in_a_matrix() { aggregate_condition "$1/pr-gate.yml" ci-ok '    if: always()\n    strategy:\n      matrix:\n        attempt: [1, 2]'; }
release_ok_always_on_a_step() { aggregate_condition "$1/release-gate.yml" release-ok "    if: github.event_name == 'push'\n    env:\n      if: always()"; }

# The events and branches of the two workflows that run after a merge (issue #545).
release_gate_without_the_release_pr() {
  edit_release_gate "$1" '/^  pull_request:$/,/^    branches:/d'
}

release_gate_on_pull_requests_into_development() {
  edit_release_gate "$1" '/^  pull_request:$/,/^    branches:/ s/^    branches: \[main\]$/    branches: [main, development]/'
}

release_gate_without_the_schedule() {
  edit_release_gate "$1" '/^  schedule:$/,/^    - cron:/d'
}

release_gate_without_dispatch() {
  edit_release_gate "$1" '/^  workflow_dispatch:$/d'
}

release_gate_dispatch_checks_out_development() {
  edit_release_gate "$1" "s/^  CHECKOUT_REF: .*\$/  CHECKOUT_REF: \${{ (github.event_name == 'schedule' || github.event_name == 'workflow_dispatch') \&\& 'development' || github.event_name == 'push' \&\& github.sha || github.ref }}/"
}

# merge-gate.yml (issues #545 and #556): the post-merge set is the Windows cell alone; it must run
# on every push to `development`, on the commit the event names, and never pose as `CI OK` or `Release OK`.
merge_gate_missing() {
  rm -f "$1/merge-gate.yml"
}

merge_gate_without_development_push() {
  edit_merge_gate "$1" 's/^    branches: \[development\]$/    branches: [main]/'
}

merge_gate_without_push_trigger() {
  edit_merge_gate "$1" '/^  push:$/,/^    branches:/d'
}

merge_gate_on_pull_requests() {
  edit_merge_gate "$1" 's/^  workflow_dispatch:$/  workflow_dispatch:\n  pull_request:\n    branches: [main]/'
}

merge_gate_checks_out_the_moving_ref() {
  edit_merge_gate "$1" 's/^  CHECKOUT_REF: .*$/  CHECKOUT_REF: development/'
}

merge_gate_checkout_without_the_pinned_ref() {
  edit_merge_gate "$1" '/^  std-build-windows:$/,/^  [^ ]/ {/^          ref: \${{ env.CHECKOUT_REF }}$/d;}'
}

merge_gate_cancels_a_run_in_progress() {
  edit_merge_gate "$1" 's/^  cancel-in-progress: .*$/  cancel-in-progress: true/'
}

merge_gate_runs_share_no_concurrency_group() {
  edit_merge_gate "$1" 's/^  group: .*$/  group: ${{ github.workflow }}-${{ github.run_id }}/'
}

# The per-PR determinism matrix is all four cells again (issue #556): pr-gate.yml must keep the
# release-codegen cells, their steps and every debug-against-release comparison, run the same
# steps release-gate.yml runs, and never let a release cell write the shared rust-cache entry.
drop_per_pr_release_codegen() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^        codegen: \[debug, release\]$/        codegen: [debug]/'
}

drop_per_pr_release_subset() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/-p oce-expr --locked --profile ci-release --cargo-profile release/d;}'
}

drop_per_pr_release_round_trip() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/--test blob_round_trip --locked --profile ci-release/d;}'
}

drop_per_pr_release_state_vector() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/OCE_PORTABLE_STATE_OUT: target\/portable-state-release.bin/d;}'
}

drop_per_pr_cross_codegen_state_comparison() {
  edit_pr_gate "$1" '/cmp determinism-aarch64-debug\/target-state-debug.bin determinism-aarch64-release\/target-state-release.bin$/d'
}

drop_per_pr_cross_codegen_blob_comparison() {
  edit_pr_gate "$1" '/cmp determinism-x86_64-debug\/blobs-debug.bin determinism-x86_64-release\/blobs-release.bin$/d'
}

drop_per_pr_cross_codegen_round_trip_comparison() {
  edit_pr_gate "$1" '/diff -rq determinism-x86_64-debug\/round-trip determinism-aarch64-release\/round-trip$/d'
}

per_pr_fan_in_over_two_cells() {
  edit_pr_gate "$1" "s/^          test \"\$(ls determinism-\\*\/blobs-\\*.bin | wc -l | tr -d ' ')\" = 4$/          test \"\$(ls determinism-*\/blobs-*.bin | wc -l | tr -d ' ')\" = 2/"
}

per_pr_release_cell_saves_the_shared_cache() {
  edit_pr_gate "$1" "s/^          save-if: .*\$/          save-if: \${{ matrix.arch == 'aarch64' }}/"
}

per_pr_cells_all_save_the_shared_cache() {
  edit_pr_gate "$1" '/^          save-if: /d'
}

# Every pattern rule still passes here: the per-PR fan-in gains a step the nightly one does not
# have, and the per-PR cell loses a selector the nightly one keeps.
per_pr_fan_in_step_differs() {
  edit_pr_gate "$1" '/^  determinism-compare:$/,/^  [^ ]/ s/^    steps:$/    steps:\n      - run: rm -rf target\/determinism\/determinism-aarch64-release/'
}

per_pr_cell_archive_step_unselected() {
  dir="$1"
  awk '
    /^  determinism-matrix:$/ { inside = 1 }
    inside && /^  determinism-compare:$/ { inside = 0 }
    inside && /^      - if: matrix.codegen == .debug.$/ { held = $0; next }
    held != "" {
      if ($0 ~ /^        run: \|$/) { print "      - run: |"; held = ""; next }
      print held; held = ""
    }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# merge-gate.yml holds the Windows cell and nothing else (issue #556).
drop_merge_gate_windows_cell() {
  edit_merge_gate "$1" \
    -e '/^  std-build-windows:$/,/^  merge-gate-ok:$/ { /^  merge-gate-ok:$/!d; }' \
    -e 's/^    needs: \[std-build-windows\]$/    needs: []/'
}

merge_gate_windows_out_of_the_aggregate() {
  edit_merge_gate "$1" 's/^    needs: \[std-build-windows\]$/    needs: []/'
}

merge_gate_with_the_determinism_cells() {
  dir="$1"
  {
    awk '/^  merge-gate-ok:$/ { exit } { print }' "$dir/merge-gate.yml"
    awk '/^  determinism-matrix:$/ { copy = 1 } /^  std-build-windows:$/ { copy = 0 } copy' "$dir/release-gate.yml"
    awk '/^  merge-gate-ok:$/ { copy = 1 } copy' "$dir/merge-gate.yml" \
      | sed 's/^    needs: \[std-build-windows\]$/    needs: [std-build-windows, determinism-matrix, determinism-compare]/'
  } > "$dir/merge-gate.yml.tmp"
  mv "$dir/merge-gate.yml.tmp" "$dir/merge-gate.yml"
}

merge_gate_windows_on_linux_runner() {
  edit_merge_gate "$1" 's/^    runs-on: windows-latest$/    runs-on: ubuntu-latest/'
}

merge_gate_with_a_heavy_job() {
  edit_merge_gate "$1" \
    -e 's/^  merge-gate-ok:$/  test-suite:\n    steps:\n      - run: cargo nextest run --workspace --locked --profile ci --no-tests=fail\n  merge-gate-ok:/' \
    -e 's/^    needs: \[std-build-windows\]$/    needs: [std-build-windows, test-suite]/'
}

merge_gate_aggregate_named_ci_ok() {
  edit_merge_gate "$1" 's/^    name: Merge gate OK$/    name: CI OK/'
}

merge_gate_cell_named_ci_ok() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    name: "CI OK"/'
}

merge_gate_aggregate_named_release_ok() {
  edit_merge_gate "$1" 's/^    name: Merge gate OK$/    name: Release OK/'
}

merge_gate_cell_named_release_ok() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    name: "Release OK"/'
}

merge_gate_conditional_aggregate() {
  edit_merge_gate "$1" '/^  merge-gate-ok:$/,$ s/^    if: always()$/    if: success()/'
}

merge_gate_blind_aggregate() {
  dir="$1"
  awk '/^  merge-gate-ok:$/ { tail = 1 } !(tail && /toJSON\(needs\)/)' "$dir/merge-gate.yml" > "$dir/merge-gate.yml.tmp"
  mv "$dir/merge-gate.yml.tmp" "$dir/merge-gate.yml"
}

merge_gate_conditional_cell() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    if: github.event_name == '"'"'push'"'"'/'
}

merge_gate_job_continue_on_error() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    continue-on-error: true/'
}

merge_gate_step_condition_on_event() {
  edit_merge_gate "$1" \
    "/^  std-build-windows:\$/,/^  [^ ]/ s/^      - run: cargo build --workspace --locked\$/      - if: github.event_name != 'push'\n        run: cargo build --workspace --locked/"
}

merge_gate_unpinned_action() {
  edit_merge_gate "$1" 's#taiki-e/install-action@[0-9a-f]\{40\} \# v2#taiki-e/install-action@v2#'
}

merge_gate_cross_target() {
  edit_merge_gate "$1" 's/^  merge-gate-ok:$/  # cells once ran under qemu-user\n  merge-gate-ok:/'
}

# The three shared jobs must be one definition in both files: a weakening confined to a comment
# or a flag no other check reads still fails.
merge_gate_cell_timeout_differs() {
  edit_merge_gate "$1" 's/^    runs-on: windows-latest$/    runs-on: windows-latest\n    timeout-minutes: 5/'
}

release_gate_cell_step_differs() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^      - name: Clear cached reports and state vectors$/      - name: Keep cached reports and state vectors/'
}

merge_gate_cell_comment_differs() {
  edit_merge_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    # builds less here/'
}

seed_advisory_ignore() {
  _dir="$1"
  deny="$2"
  cat > "$deny" <<'EOF'
[advisories]
yanked = "deny"
ignore = ["RUSTSEC-2099-0001"]

[bans]
deny = [
  { name = "sqlx" },
  { name = "sled" },
]
EOF
}

empty_bans_deny() {
  _dir="$1"
  deny="$2"
  cat > "$deny" <<'EOF'
[advisories]
yanked = "deny"
ignore = []

[bans]
deny = []
EOF
}

garble_release_workflow() {
  dir="$1"
  _deny="$2"
  printf '%s\n' 'not: [a usable gate]' > "$dir/release-gate.yml"
}

remove_stale_status_gate() {
  dir="$1"
  _deny="$2"
  grep -v 'check-stale-crate-status' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

reinstall_gate_nightly() {
  dir="$1"
  _deny="$2"
  awk '
    { print }
    /tool: nextest@0\.9\.143/ {
      print "      - run: rustup toolchain install nightly-2026-05-01 --profile minimal"
    }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

remove_golden_gen_firewall() {
  dir="$1"
  _deny="$2"
  grep -v 'check-golden-gen-anti-tautology' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_package_publication_contract() {
  dir="$1"
  _deny="$2"
  grep -v 'scripts/package_policy' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

shallow_changelog() { edit_pr_gate "$1" 's/fetch-depth: 0/fetch-depth: 1/'; }
shallow_release_changelog() { edit_release_gate "$1" 's/fetch-depth: 0/fetch-depth: 1/'; }
preview_instead_of_check() { edit_pr_gate "$1" 's/changelog.py check/changelog.py preview/'; }
drop_changelog_tests() { edit_pr_gate "$1" '/test_changelog\.py/d'; }
drop_notes_tests() { edit_pr_gate "$1" '/test_changelog_notes\.py/d'; }

comment_authority_claim_check() {
  dir="$1"
  sed 's@run: python3 scripts/authority_claims/check.py --check@run: true # python3 scripts/authority_claims/check.py --check@' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_authority_claim_controls() {
  dir="$1"
  grep -v 'scripts/authority_claims/test_check.py' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_root_unsafe_forbid() {
  _dir="$1"
  _deny="$2"
  root_cargo="$3"
  cat > "$root_cargo" <<'EOF'
[workspace.lints.rust]
unsafe_code = "allow"
EOF
}

remove_crate_lints_workspace() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  cat > "$crates_dir/oce-api/Cargo.toml" <<'EOF'
[package]
name = "oce-api"
EOF
}

remove_crate_lib_forbid() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  cat > "$crates_dir/oce-api/src/lib.rs" <<'EOF'
//! Fixture crate.
EOF
}

remove_no_db_gate() {
  dir="$1"
  _deny="$2"
  grep -v 'check-default-no-db' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_determinism_matrix() {
  dir="$1"
  _deny="$2"
  grep -v 'oce-api -p oce-blocks -p oce-expr' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

comment_foreign_restore_command() {
  dir="$1"
  _deny="$2"
  grep -v 'foreign_matrix_target_snapshot_refuses_restore_when_supplied' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

allow_absent_foreign_restore_test() {
  dir="$1"
  _deny="$2"
  sed '/--workspace-remap \. --profile ci --no-tests=fail \\$/ s/ --no-tests=fail//' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_foreign_restore_nextest_install() {
  dir="$1"
  _deny="$2"
  awk '
    /^  determinism-compare:/ { in_job = 1 }
    /^  crate-tests:/ { in_job = 0 }
    in_job && /tool: nextest@0.9.143/ { next }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_aarch64_leg() {
  dir="$1"
  _deny="$2"
  sed 's/^        runner: \[ubuntu-latest, ubuntu-24\.04-arm\]$/        runner: [ubuntu-latest]/' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# aarch64 cells relabeled onto an x86_64 runner: the matrix still names both architectures, but
# no native arm64 host would ever run.
swap_aarch64_runner() {
  dir="$1"
  sed 's/^          - runner: ubuntu-24\.04-arm$/          - runner: ubuntu-latest/' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# The per-PR strict-bit matrix keeps its release cells (issue #502 moved only the determinism ones).
drop_strict_bit_release_codegen() {
  edit_pr_gate "$1" '/^  strict-bit-matrix:$/,/^  [^ ]/ s/^        codegen: \[debug, release\]$/        codegen: [debug]/'
}

drop_release_gate_release_codegen() {
  edit_release_gate "$1" 's/^        codegen: \[debug, release\]$/        codegen: [debug]/'
}

drop_release_gate_aarch64_runner() {
  edit_release_gate "$1" 's/^        runner: \[ubuntu-latest, ubuntu-24\.04-arm\]$/        runner: [ubuntu-latest]/'
}

release_gate_fail_fast() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^      fail-fast: false$/      fail-fast: true/'
}

drop_release_gate_determinism_matrix() {
  edit_release_gate "$1" \
    -e '/^  determinism-matrix:$/,/^  determinism-compare:$/ { /^  determinism-compare:$/!d; }' \
    -e 's/^    needs: determinism-matrix$/    needs: test-suite/' \
    -e 's/, determinism-matrix, determinism-compare, /, determinism-compare, /'
}

drop_release_gate_release_subset() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/-p oce-expr --locked --profile ci-release --cargo-profile release/d;}'
}

drop_release_gate_release_round_trip() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/--test blob_round_trip --locked --profile ci-release/d;}'
}

drop_release_gate_cell_report_requirement() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/test -s "target\/nextest\/\$profile\/junit.xml"/d;}'
}

detach_release_gate_fan_in() {
  edit_release_gate "$1" 's/^    needs: determinism-matrix$/    needs: test-suite/'
}

release_gate_fan_in_out_of_ci_ok() {
  edit_release_gate "$1" 's/, determinism-compare, std-build-windows\]$/, std-build-windows]/'
}

drop_cross_codegen_state_comparison() {
  edit_release_gate "$1" '/cmp determinism-aarch64-debug\/target-state-debug.bin determinism-aarch64-release\/target-state-release.bin$/d'
}

drop_cross_codegen_blob_comparison() {
  edit_release_gate "$1" '/cmp determinism-aarch64-debug\/blobs-debug.bin determinism-aarch64-release\/blobs-release.bin$/d'
}

drop_cross_codegen_round_trip_comparison() {
  edit_release_gate "$1" '/diff -rq determinism-x86_64-debug\/round-trip determinism-x86_64-release\/round-trip$/d'
}

release_gate_fan_in_over_two_cells() {
  edit_release_gate "$1" "s/^          test \"\$(ls determinism-\\*\/blobs-\\*.bin | wc -l | tr -d ' ')\" = 4$/          test \"\$(ls determinism-*\/blobs-*.bin | wc -l | tr -d ' ')\" = 2/"
}

drop_release_gate_cross_architecture_comparison() {
  edit_release_gate "$1" '/cmp -s determinism-x86_64-debug\/target-state-debug.bin/d'
}

drop_blob_architecture_comparison() {
  edit_pr_gate "$1" '/^          cmp determinism-x86_64-debug\/blobs-debug.bin determinism-aarch64-debug\/blobs-debug.bin$/d'
}

drop_blob_size_requirement() {
  edit_pr_gate "$1" '/if \[ "\$size" != 123608 \]; then/d'
}

# The release gate's own triggers (issue #545: a push to `development` is merge-gate.yml's), the
# commit a push or dispatched run tests, the pinned ref of every checkout, and a concurrency group
# that cancels only a superseded release-PR run.
release_gate_with_development_push() {
  edit_release_gate "$1" '/^  push:$/,/^    branches:/ s/^    branches: \[main\]$/    branches: [main, development]/'
}

release_gate_push_to_development_only() {
  edit_release_gate "$1" '/^  push:$/,/^    branches:/ s/^    branches: \[main\]$/    branches: [development]/'
}

release_gate_without_push_trigger() {
  edit_release_gate "$1" '/^  push:$/,/^    branches:/d'
}

release_push_checks_out_the_moving_ref() {
  edit_release_gate "$1" "s/ || (github.event_name == 'push' || github.event_name == 'workflow_dispatch') \&\& github.sha || github.ref }}\$/ || github.ref }}/"
}

release_checkout_without_the_pinned_ref() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/^          ref: \${{ env.CHECKOUT_REF }}$/d;}'
}

release_push_cancels_a_run_in_progress() {
  edit_release_gate "$1" 's/^  cancel-in-progress: .*$/  cancel-in-progress: true/'
}

release_runs_share_no_concurrency_group() {
  edit_release_gate "$1" 's/^  group: .*$/  group: ${{ github.workflow }}-${{ github.run_id }}/'
}

enable_fail_fast() {
  dir="$1"
  sed 's/^      fail-fast: false$/      fail-fast: true/' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# One emulation step, in a gating workflow or only in a comment.
reinstall_qemu() {
  dir="$1"
  awk '
    { print }
    /^  determinism-matrix:$/ { getline; print; print "    # aarch64 under qemu-user" }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

reinstall_release_cross_target() {
  dir="$1"
  awk '
    { print }
    /^      - run: python3 scripts\/ci\/workspace_slices\.py 3$/ {
      print "      - run: cargo nextest run --workspace --target aarch64-unknown-linux-gnu"
    }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

detach_fan_in() {
  dir="$1"
  sed 's/^    needs: \[changes, determinism-matrix\]$/    needs: [changes]/' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

omit_strict_fan_in_need() {
  dir="$1"
  grep -v '^      - strict-bit-compare$' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

stop_requiring_target_bound_difference() {
  dir="$1"
  grep -v 'cmp -s determinism-x86_64-debug/target-state-debug.bin' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

restore_own_architecture_snapshot() {
  dir="$1"
  grep -v 'test "$CELL_ARCH" != "$FOREIGN_ARCH"' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

skip_ignored_matrix_comparison() {
  dir="$1"
  sed 's/ --run-ignored only$//' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

drop_receipt_candidate_requirement() {
  dir="$1"
  grep -v 'receipt-candidate.json' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_release_state_vector() {
  edit_release_gate "$1" '/OCE_PORTABLE_STATE_OUT: target\/portable-state-release.bin/d'
}

conditional_ci_ok() {
  dir="$1"
  _deny="$2"
  sed 's/^    if: always()$/    if: success()/' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

blind_release_ci_ok() {
  dir="$1"
  _deny="$2"
  grep -v 'toJSON(needs)' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

omit_ci_ok_need() {
  dir="$1"
  _deny="$2"
  grep -v '^      - golden-gen-firewall$' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

omit_release_ci_ok_need() {
  edit_release_gate "$1" '/^  release-ok:$/,$ s/^    needs: \[test-suite, default-no-db, /    needs: [test-suite, /'
}

restore_development_push_trigger() {
  dir="$1"
  _deny="$2"
  awk '
    { print }
    /^    branches: \[development\]$/ && !done { print "  push:"; print "    branches: [development]"; done = 1 }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

unfiltered_push_trigger() {
  dir="$1"
  _deny="$2"
  awk '
    /^  workflow_dispatch:$/ { print "  push:" }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

flow_list_push_trigger() {
  dir="$1"
  _deny="$2"
  awk '
    /^on:$/ { print "on: [pull_request, push]"; skip = 1; next }
    skip && /^  / { next }
    { skip = 0; print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# Replace the fixture's whole top-level `on:` block (up to `jobs:`) with the given text.
replace_trigger_block() {
  dir="$1"
  block="$2"
  TRIGGER_BLOCK="$block" awk '
    /^on:/ { print ENVIRON["TRIGGER_BLOCK"]; skip = 1; next }
    skip && /^jobs:$/ { skip = 0 }
    !skip { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

four_space_push_trigger() {
  replace_trigger_block "$1" 'on:
    pull_request:
        branches: [development]
    "push":
        branches: [development]
    workflow_dispatch:'
}

four_space_pull_request_trigger() {
  replace_trigger_block "$1" 'on:
    pull_request:
        branches: [development]
    workflow_dispatch:'
}

block_list_push_trigger() {
  replace_trigger_block "$1" 'on:
  - pull_request
  - push'
}

flow_map_push_trigger() {
  replace_trigger_block "$1" "on: {pull_request: {branches: [development]}, 'push': {branches: [development]}}"
}

flow_map_pull_request_trigger() {
  replace_trigger_block "$1" 'on: {pull_request: {branches: [development]}, workflow_dispatch: null}'
}

remove_pull_request_trigger() {
  dir="$1"
  _deny="$2"
  awk '
    /^  pull_request:$/ { skip = 1; next }
    skip && /^    / { next }
    { skip = 0; print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

conditional_gating_job() {
  dir="$1"
  _deny="$2"
  awk '
    { print }
    /^  gate-fixtures:$/ { print "    if: github.event_name == '"'"'schedule'"'"'" }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

conditional_release_job() {
  dir="$1"
  awk '
    { print }
    /^  unused-deps:$/ { print "    if: github.event_name == '"'"'schedule'"'"'" }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

# Lane filter (issue #393): the controls the issue's acceptance names, and the ways a lane could
# quietly widen what a PR may skip.
edit_pr_gate() {
  dir="$1"
  shift
  sed "$@" "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

# gate_scripts stays a classifier output but is no longer a lane a job may be filtered on.
lane_filter_on_gate_scripts_output() {
  edit_pr_gate "$1" \
    -e '/^  facade-contract:$/,/^    if:/ s/outputs.readme/outputs.gate_scripts/' \
    -e 's/facade-contract=readme/facade-contract=gate_scripts/'
}

# The section lane (issue #1376). `docs-section` calls the workflow of open-control-docs.
section_wrong_lane() {
  edit_pr_gate "$1" -e 's/outputs.section ==/outputs.core ==/' -e 's/docs-section=section/docs-section=core/'
}
section_out_of_ci_ok() { edit_pr_gate "$1" '/^      - docs-section$/d'; }
section_out_of_lane_map() { edit_pr_gate "$1" '/^            docs-section=section$/d'; }
section_output_removed() { edit_pr_gate "$1" '/^      section: \${{/d'; }
section_removed() {
  edit_pr_gate "$1" -e '/^  docs-section:$/,/^      section: engine$/d' \
    -e '/^      - docs-section$/d' -e '/^            docs-section=section$/d'
}
section_at_a_branch() { edit_pr_gate "$1" 's/section.yml@[0-9a-f]*$/section.yml@main/'; }
section_at_a_short_commit() { edit_release_gate "$1" 's/section.yml@[0-9a-f]*$/section.yml@7efed4b/'; }
section_at_another_commit() { edit_release_gate "$1" 's/section.yml@7/section.yml@8/'; }
section_moved_in_both() {
  edit_pr_gate "$1" 's/section.yml@7/section.yml@8/'
  edit_release_gate "$1" 's/section.yml@7/section.yml@8/'
}
section_with_secrets() { edit_pr_gate "$1" 's/^      section: engine$/&\n    secrets: inherit/'; }
section_with_write() {
  edit_pr_gate "$1" '/^  docs-section:$/,/^    uses:/ s/contents: read/contents: write/'
}
section_at_the_pin() { edit_pr_gate "$1" 's/^      section: engine$/&\n      pinned: true/'; }
section_on_pull_request_target() { edit_pr_gate "$1" 's/^  pull_request:$/&\n  pull_request_target:/'; }
section_optional_nightly() {
  edit_release_gate "$1" "s/^    name: documentation section\$/&\n    if: github.event_name != 'schedule'/"
}
section_out_of_release_gate() {
  edit_release_gate "$1" -e '/^  docs-section:$/,/^      ref: /d' -e 's/ docs-section,//'
}
# The nightly section stays on `development` by name (issue #1439).
section_without_the_ref() {
  edit_release_gate "$1" '/^  docs-section:$/,/^      ref: / {/^      ref: /d;}'
}
section_at_the_default_branch() {
  edit_release_gate "$1" '/^  docs-section:$/,/^      ref: / s/^      ref: .*$/      ref: ${{ github.ref }}/'
}
section_ref_from_env() {
  edit_release_gate "$1" '/^  docs-section:$/,/^      ref: / s/^      ref: .*$/      ref: ${{ env.CHECKOUT_REF }}/'
}
section_with_a_ref_per_pull_request() {
  edit_pr_gate "$1" 's/^      section: engine$/&\n      ref: development/'
}
workflow_write() {
  edit_pr_gate "$1" 's/^  contents: read$/  contents: write/'
}
# The README lane (issue #503). `facade-contract` is the job filtered on `readme`.
readme_job_out_of_lane_map() {
  edit_pr_gate "$1" 's/facade-contract=readme leverage-lane=leverage$/leverage-lane=leverage/'
}

readme_job_on_core_lane() {
  edit_pr_gate "$1" \
    -e '/^  facade-contract:$/,/^    if:/ s/outputs.readme/outputs.core/' \
    -e 's/facade-contract=readme/facade-contract=core/'
}

readme_job_made_always_on() {
  edit_pr_gate "$1" \
    -e '/^  facade-contract:$/,/^    if:/ { /^    needs: changes$/d; /^    if:/d; }' \
    -e 's/facade-contract=readme leverage-lane=leverage$/leverage-lane=leverage/'
}

determinism_on_readme_lane() {
  edit_pr_gate "$1" \
    -e '/^  determinism-matrix:$/,/^    if:/ s/outputs.core/outputs.readme/' \
    -e 's/determinism-matrix=core/determinism-matrix=readme/'
}

drop_changes_readme_output() {
  edit_pr_gate "$1" '/readme: \${{ steps.classify.outputs.readme }}/d'
}

drop_readme_byte_pin() {
  edit_pr_gate "$1" '/cargo nextest run -p oce-api --test readme_quickstart /d'
}

readme_byte_pin_passes_on_zero_tests() {
  edit_pr_gate "$1" \
    's/--test readme_quickstart --locked --profile ci --no-tests=fail$/--test readme_quickstart --locked --profile ci/'
}

readme_job_without_nextest() {
  dir="$1"
  awk '
    /^  facade-contract:$/ { in_job = 1 }
    in_job && /^      - uses: taiki-e\/install-action@/ { skip = 3 }
    in_job && /^  [^ ]/ && !/^  facade-contract:$/ { in_job = 0 }
    skip > 0 { skip--; next }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

readme_job_without_report_check() {
  dir="$1"
  awk '
    /^  facade-contract:$/ { in_job = 1 }
    in_job && /^  [^ ]/ && !/^  facade-contract:$/ { in_job = 0 }
    in_job && /^      - run: test -s target\/nextest\/ci\/junit\.xml$/ { next }
    { print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

drop_quickstart_execution() {
  edit_pr_gate "$1" '/run: bash .github\/scripts\/check-quickstart-runs.sh/d'
}

delete_ci_ok_result_check() {
  edit_pr_gate "$1" '/run: python3 scripts\/ci\/ci_ok.py/d'
}

restore_success_only_result_check() {
  edit_pr_gate "$1" 's/run: python3 scripts\/ci\/ci_ok.py/run: python3 check.py/'
}

drop_changes_core_output() {
  edit_pr_gate "$1" '/core: \${{ steps.classify.outputs.core }}/d'
}

drop_changes_classifier() {
  edit_pr_gate "$1" '/classify-changes.sh < /d'
}

shallow_changes_checkout() {
  edit_pr_gate "$1" '/fetch-depth: 2/d'
}

rename_blind_diff() {
  edit_pr_gate "$1" 's/git diff --no-renames --name-only/git diff --name-only/'
}

unlisted_lane_job() {
  edit_pr_gate "$1" 's/ crate-tests=core$//'
}

lane_map_names_wrong_lane() {
  edit_pr_gate "$1" 's/deny=core$/deny=leverage/'
}

determinism_on_leverage_lane() {
  edit_pr_gate "$1" \
    -e '/^  determinism-matrix:$/,/^    if:/ s/outputs.core/outputs.leverage/' \
    -e 's/determinism-matrix=core/determinism-matrix=leverage/'
}

docs_made_optional() {
  edit_pr_gate "$1" \
    -e 's/^  docs:$/  docs:\n    needs: changes\n    if: needs.changes.outputs.core == '"'"'true'"'"'/' \
    -e 's/crate-tests=core$/crate-tests=core docs=core/'
}

lane_filter_without_changes_need() {
  edit_pr_gate "$1" '/^  clippy:$/,/^    if:/ { /^    needs: changes$/d; }'
}

lane_filter_on_docs_only_output() {
  edit_pr_gate "$1" \
    -e '/^  leverage-lane:$/,/^    if:/ s/outputs.leverage/outputs.docs_only/' \
    -e 's/leverage-lane=leverage/leverage-lane=docs_only/'
}

negated_lane_filter() {
  edit_pr_gate "$1" "/^  build:\$/,/^    if:/ s/== 'true'/!= 'false'/"
}

removed_lane_job() {
  dir="$1"
  awk '
    /^  leverage-lane:$/ { skip = 1; next }
    skip && /^  [^ ]/ { skip = 0 }
    skip { next }
    /^      - leverage-lane$/ { next }
    { sub(/ leverage-lane=leverage/, ""); print }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

leverage_crate_without_lints() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  mkdir -p "$crates_dir/leverage/oce-host/src"
  printf '[package]\nname = "oce-host"\n' > "$crates_dir/leverage/oce-host/Cargo.toml"
  printf '#![forbid(unsafe_code)]\n' > "$crates_dir/leverage/oce-host/src/lib.rs"
}

leverage_crate_without_forbid() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  mkdir -p "$crates_dir/leverage/oce-host/src"
  printf '[package]\nname = "oce-host"\n\n[lints]\nworkspace = true\n' > "$crates_dir/leverage/oce-host/Cargo.toml"
  printf '//! Fixture crate.\n' > "$crates_dir/leverage/oce-host/src/lib.rs"
}

compliant_leverage_crate() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  mkdir -p "$crates_dir/leverage/oce-host/src"
  printf '[package]\nname = "oce-host"\n\n[lints]\nworkspace = true\n' > "$crates_dir/leverage/oce-host/Cargo.toml"
  printf '#![forbid(unsafe_code)]\n' > "$crates_dir/leverage/oce-host/src/lib.rs"
}

hardcode_strict_cell_architecture() {
  dir="$1"
  _deny="$2"
  sed 's/strict-bits-cell.sh "$CELL_ARCH" "$CELL_CODEGEN"/strict-bits-cell.sh x86_64 "$CELL_CODEGEN"/' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_nextest_report_cleanup() {
  dir="$1"
  _deny="$2"
  for workflow in "$dir/pr-gate.yml" "$dir/release-gate.yml"; do
    grep -v 'target/nextest/{' "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

remove_nextest_report_requirements() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/test -s "target\/nextest\/\$profile\/junit.xml"/d;}'
}

remove_release_nextest_report_requirements() {
  edit_release_gate "$1" '/^  test-suite:$/,/^  [^ ]/ {/^      - run: test -s target\/nextest\/ci\/junit.xml$/d;}'
}

downgrade_nextest_pin() {
  dir="$1"
  _deny="$2"
  for workflow in "$dir/pr-gate.yml" "$dir/release-gate.yml"; do
    sed 's/nextest@0\.9\.143/nextest@0.9.142/g' "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

unpin_action() {
  dir="$1"
  _deny="$2"
  sed 's#taiki-e/install-action@[0-9a-f]\{40\} \# v2#taiki-e/install-action@v2#' \
    "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

remove_crate_suite() {
  dir="$1"
  _deny="$2"
  sed 's/ -p oce-cxf -p oce-store --locked/ -p oce-cxf --locked/' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

allow_zero_crate_suite_tests() {
  dir="$1"
  _deny="$2"
  sed 's/ -p oce-store --locked --profile ci --no-tests=fail$/ -p oce-store --locked --profile ci/' \
    "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_docs_link_check() {
  dir="$1"
  _deny="$2"
  grep -v 'scripts/docs/check_staged.py' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

remove_docs_checker_contracts() {
  dir="$1"
  _deny="$2"
  grep -v 'scripts/docs/test_check_links.py' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

mdbook_cache_restore_keys() {
  dir="$1"
  _deny="$2"
  sed 's|^\(          key: mdbook-.*\)$|\1\n          restore-keys: mdbook-|' "$dir/docs-pages.yml" > "$dir/docs-pages.yml.tmp"
  mv "$dir/docs-pages.yml.tmp" "$dir/docs-pages.yml"
}

mdbook_cache_after_install() {
  dir="$1"
  _deny="$2"
  awk '
    /^      - uses: actions\/cache@/ && !done { hold = 1 }
    hold { buf = buf $0 "\n"; if ($0 ~ /key: mdbook-/) { hold = 0; done = 1 } ; next }
    { print }
    /release-book\.sh pages/ && buf != "" { printf "%s", buf; buf = "" }
  ' "$dir/docs-pages.yml" > "$dir/docs-pages.yml.tmp"
  mv "$dir/docs-pages.yml.tmp" "$dir/docs-pages.yml"
}

remove_mdbook_cache() {
  dir="$1"
  _deny="$2"
  awk '/^  [^ ]/ { job = $0 } job == "  build:" && /^      - uses: actions\/cache@/ { skip = 4 }
    skip > 0 { skip--; next } { print }' \
    "$dir/docs-pages.yml" > "$dir/docs-pages.yml.tmp"
  mv "$dir/docs-pages.yml.tmp" "$dir/docs-pages.yml"
}

remove_book_render() { edit_release_gate "$1" '/release-book.sh release/d'; }
remove_docs_book() { edit_release_gate "$1" -e '/^  docs-book:$/,/release-book.sh release$/d' -e 's/ docs-book,//'; }
# The nightly run and a dispatch on a branch render the book too (issue #1472).
book_job_skipped_at_night() {
  edit_release_gate "$1" "s/^  docs-book:\$/&\n    if: github.event_name != 'schedule'/"
}
book_step_skipped_at_night() {
  edit_release_gate "$1" 's/^      - run: bash scripts\/docs\/release-book.sh release$/      - run: test "$GITHUB_EVENT_NAME" = schedule || bash scripts\/docs\/release-book.sh release/'
}
remove_staged_authority() { edit_pr_gate "$1" '/test_authority_literals.py --staged/d'; }
render_development() { edit_pr_gate "$1" 's/--staged/--staged\n      - run: bash scripts\/docs\/release-book.sh local/'; }
edit_pages() {
  sed "$2" "$1/docs-pages.yml" > "$1/docs-pages.yml.tmp"
  mv "$1/docs-pages.yml.tmp" "$1/docs-pages.yml"
}
remove_pages_guard() { edit_pages "$1" '/^    if: github.ref/d'; }
remove_pages_dispatch() { edit_pages "$1" '/^  workflow_dispatch:/d'; }
remove_pages_push() { edit_pages "$1" '/^  push:/,/^      - "site/d'; }
remove_pages_main() { edit_pages "$1" 's/\[development, main\]/[development]/'; }
retarget_pages_pr() { edit_pages "$1" 's/\[development\]/[main]/'; }
remove_pages_pr_path() { edit_pages "$1" '/^  pull_request:/,/^  push:/ { /"docs\//d; }'; }
remove_pages_push_path() { edit_pages "$1" '/^  push:/,/^  workflow_dispatch:/ { /"site\//d; }'; }

empty_crate_dir_only() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  rm -rf "$crates_dir"
  mkdir -p "$crates_dir/oce-empty"
}

remove_crate_lib_files() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  rm -f "$crates_dir"/*/src/lib.rs
}

# Platform cells (issue #394) and the #418-review hardening: no continue-on-error anywhere, and no
# step-level if: beyond a static matrix selector or !cancelled().
job_continue_on_error() {
  edit_pr_gate "$1" 's/^  portable-snapshot-macos:$/  portable-snapshot-macos:\n    continue-on-error: true/'
}

step_continue_on_error() {
  edit_pr_gate "$1" '/^  build:$/,/^  [^ ]/ s/^      - run: cargo build --workspace --locked$/&\n        continue-on-error: true/'
}

release_job_continue_on_error() {
  edit_release_gate "$1" 's/^  std-build-windows:$/  std-build-windows:\n    continue-on-error: true/'
}

release_step_continue_on_error() {
  edit_release_gate "$1" '/^  std-build-windows:$/,/^  [^ ]/ s/^      - run: cargo build --workspace --locked$/&\n        continue-on-error: true/'
}

missing_registry_reader() {
  edit_release_gate "$1" '/--example read_index/d'
}

missing_canary_controls() {
  edit_pr_gate "$1" '/test_library_canary\.py/d'
}

missing_release_result_check() {
  edit_release_gate "$1" '/release_ci_ok\.py/d'
}

release_write_access() {
  edit_release_gate "$1" 's/^  contents: read$/  contents: write/'
}

other_job_writes_issues() {
  edit_release_gate "$1" '/^  test-suite:$/a\
    permissions:\
      issues: write'
}

token_outside_publish() {
  edit_release_gate "$1" '/^  test-suite:$/a\
    env:\
      GH_TOKEN: ${{ github.token }}'
}

publish_before_replay() {
  edit_release_gate "$1" -e '/^      - run: python3 scripts\/ci\/library_canary.py /h' \
    -e '/^      - run: python3 scripts\/ci\/library_canary.py /d' -e '/--publish/G'
}

unpinned_canary_checkout() {
  edit_release_gate "$1" '/^  library-canary:$/,/^  test-suite:$/ { /^          ref:/d; }'
}

release_canary_on_push() {
  edit_release_gate "$1" '/^  library-canary:$/,/^  test-suite:$/ s/"schedule"/"push"/'
}

release_step_condition_on_event() {
  edit_release_gate "$1" \
    "s/^      - run: cargo machete$/      - if: github.event_name != 'push'\n        run: cargo machete/"
}

step_condition_on_lane_output() {
  edit_pr_gate "$1" \
    "s/^      - run: bash scripts\/ci\/test-classify-changes.sh$/      - if: needs.changes.outputs.core == 'true'\n        run: bash scripts\/ci\/test-classify-changes.sh/"
}

step_condition_false() {
  edit_pr_gate "$1" \
    '/^  build:$/,/^  [^ ]/ s/^      - run: cargo build --workspace --locked$/      - if: false\n        run: cargo build --workspace --locked/'
}

step_condition_on_event() {
  edit_pr_gate "$1" \
    "s/^      - run: cargo clippy --workspace/      - if: \${{ github.event_name != 'pull_request' }}\n        run: cargo clippy --workspace/"
}

step_condition_always() {
  edit_pr_gate "$1" \
    's/^      - run: test -s target\/strict-bits\/receipt-candidate.json$/      - if: always()\n        run: test -s target\/strict-bits\/receipt-candidate.json/'
}

matrix_selector_widened_by_or() {
  edit_release_gate "$1" \
    "s/^      - if: matrix.codegen == 'debug'$/      - if: matrix.codegen == 'debug' || github.event_name == 'schedule'/"
}

macos_on_intel_runner() {
  edit_pr_gate "$1" 's/^    runs-on: macos-15$/    runs-on: macos-13/'
}

macos_on_leverage_lane() {
  edit_pr_gate "$1" \
    -e '/^  portable-snapshot-macos:$/,/^    if:/ s/outputs.core/outputs.leverage/' \
    -e 's/portable-snapshot-macos=core/portable-snapshot-macos=leverage/'
}

macos_out_of_ci_ok() {
  edit_pr_gate "$1" '/^      - portable-snapshot-macos$/d'
}

compare_without_macos_cell() {
  edit_pr_gate "$1" 's/needs: \[changes, determinism-matrix, portable-snapshot-macos\]/needs: [changes, determinism-matrix]/'
}

macos_target_bound_difference_unchecked() {
  edit_pr_gate "$1" '/if cmp -s "\$linux\/target-state-debug.bin" macos-arm64\/target-state-debug.bin; then/d'
}

macos_portable_comparison_dropped() {
  edit_pr_gate "$1" '/^          cmp linux-x86_64\/portable-state-debug.bin macos-arm64\/portable-state-debug.bin$/d'
}

# The Windows cell lives in release-gate.yml (issue #502).
windows_strict_exclusion_dropped() {
  edit_release_gate "$1" "/^          -E 'not (binary_id(oce-conformance::strict_bits)/d"
}

windows_excludes_whole_conformance_crate() {
  edit_release_gate "$1" "s/^          -E 'not (binary_id(oce-conformance::strict_bits).*/          -E 'not package(oce-conformance)'/"
}

windows_on_linux_runner() {
  edit_release_gate "$1" 's/^    runs-on: windows-latest$/    runs-on: ubuntu-latest/'
}

windows_build_dropped() {
  edit_release_gate "$1" '/^  std-build-windows:$/,/^  [^ ]/ {/^      - run: cargo build --workspace --locked$/d;}'
}

windows_uses_shared_profile() {
  edit_release_gate "$1" 's/--profile ci-windows /--profile ci /'
}

windows_clears_shared_report() {
  edit_release_gate "$1" 's|rm -f target/nextest/ci-windows/|rm -f target/nextest/ci/|'
}

windows_report_cleared_after_suite() {
  edit_release_gate "$1" '
    /^  std-build-windows:$/,/^  [^ ]/ {
      /- run: rm -f target\/nextest\/ci-windows\/junit\.xml$/d
      /- run: test -s target\/nextest\/ci-windows\/junit\.xml$/i\
      - run: rm -f target/nextest/ci-windows/junit.xml
    }'
}

windows_report_checked_before_suite() {
  edit_release_gate "$1" '
    /^  std-build-windows:$/,/^  [^ ]/ {
      /- run: test -s target\/nextest\/ci-windows\/junit\.xml$/d
      /- run: rm -f target\/nextest\/ci-windows\/junit\.xml$/i\
      - run: test -s target/nextest/ci-windows/junit.xml
    }'
}

windows_clears_report_with_suffix() {
  edit_release_gate "$1" 's|rm -f target/nextest/ci-windows/junit\.xml$|&.old|'
}

windows_report_requirement_dropped() {
  edit_release_gate "$1" '/^  std-build-windows:$/,/^  [^ ]/ {/^      - run: test -s target\/nextest\/ci-windows\/junit.xml$/d;}'
}

windows_out_of_release_ci_ok() {
  edit_release_gate "$1" 's/, determinism-compare, std-build-windows\]$/, determinism-compare]/'
}

windows_cell_removed() {
  edit_release_gate "$1" \
    -e '/^  std-build-windows:$/,/^  release-ok:$/ { /^  release-ok:$/!d; }' \
    -e 's/, determinism-compare, std-build-windows\]$/, determinism-compare]/'
}

# The Windows cell's suite line must not vouch for the full suite's.
release_full_suite_debug_run_dropped() {
  edit_release_gate "$1" '/^  test-suite:$/,/^  [^ ]/ {/^        run: cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition /d;}'
}

# The debug workspace suite in three slices, one per test-suite cell (issue #1147). A slice runs
# only its own tests, and Release OK reads one result for the whole matrix, so each of these drops part
# of the suite while every remaining cell stays green.
release_gate_slice_dropped() {
  edit_release_gate "$1" 's/^        slice: \[1, 2, 3\]$/        slice: [1, 2]/'
}

release_gate_slice_cells_fail_fast() {
  edit_release_gate "$1" '/^  test-suite:$/,/^  [^ ]/ s/^      fail-fast: false$/      fail-fast: true/'
}

release_gate_slice_cell_added_by_include() {
  edit_release_gate "$1" 's/^        slice: \[1, 2, 3\]$/&\n        include:\n          - slice: 4/'
}

release_gate_slice_hardcoded() {
  edit_release_gate "$1" 's/^          WORKSPACE_SLICE: \${{ matrix\.slice }}$/          WORKSPACE_SLICE: 1/'
}

release_gate_slice_of_two() {
  edit_release_gate "$1" 's/--partition "slice:\$WORKSPACE_SLICE\/3"$/--partition "slice:$WORKSPACE_SLICE\/2"/'
}

release_gate_slice_env_with_another_key() {
  edit_release_gate "$1" 's/^          WORKSPACE_SLICE: \${{ matrix\.slice }}$/&\n          NEXTEST_PARTITION_OFFSET: 1/'
}

release_gate_slice_coverage_check_dropped() {
  edit_release_gate "$1" '/^      - run: python3 scripts\/ci\/workspace_slices\.py 3$/d'
}

release_gate_slice_coverage_check_after_the_slice() {
  dir="$1"
  awk '
    /^      - run: python3 scripts\/ci\/workspace_slices\.py 3$/ { held = $0; next }
    { print }
    /^        run: cargo nextest run --workspace --locked --profile ci --no-tests=fail --partition / { print held }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

release_gate_every_slice_saves_the_cache() {
  edit_release_gate "$1" 's/^          save-if: \${{ matrix\.slice == 1 }}$/          save-if: true/'
}

pr_gate_without_the_slice_controls() {
  edit_pr_gate "$1" '/^      - run: python3 scripts\/ci\/test_workspace_slices\.py$/d'
}

# A step condition in test-suite, even the static matrix selector require_static_step_conditions
# admits elsewhere, lets the other cells run only the coverage check and go green (the review of
# GitHub #1154 passed both of these through the checker as it then stood).
release_gate_slice_run_on_one_cell() {
  edit_release_gate "$1" "s/^      - name: cargo nextest run, this job's slice$/&\n        if: matrix.slice == '1'/"
}

release_gate_slice_report_on_one_cell() {
  edit_release_gate "$1" "/^  test-suite:\$/,/^  [^ ]/ s/^      - run: test -s target\/nextest\/ci\/junit\.xml\$/      - if: matrix.slice == '1'\n        run: test -s target\/nextest\/ci\/junit.xml/"
}

release_gate_slice_cell_without_a_timeout() {
  edit_release_gate "$1" '/^  test-suite:$/,/^  [^ ]/ {/^    timeout-minutes: 60$/d;}'
}

release_gate_slice_cell_timeout_raised() {
  edit_release_gate "$1" '/^  test-suite:$/,/^  [^ ]/ s/^    timeout-minutes: 60$/    timeout-minutes: 360/'
}

# The delegation variable counted in a workflow of either extension GitHub runs.
delegation_set_in_a_yaml_workflow() {
  printf '%s\n' 'on: workflow_dispatch' 'env:' '  OCE_GATE_DELEGATE_TO: release-gate.yml' \
    'jobs:' '  other:' '    runs-on: ubuntu-latest' > "$1/other.yaml"
}

# The steps the gate job leaves to the workflow's other jobs (issue #1147): the gate script names
# them, each command must be in the job it names, and the variable that turns delegation on is set
# once, on the gate job's script step.
gate_script_slice_left_to_another_job() {
  edit_gate_script "$1" "s/^  delegable_step test-suite 'nextest — workspace, slice 1 of 3' /  delegable_step determinism-matrix 'nextest — workspace, slice 1 of 3' /"
}

gate_script_another_step_left() {
  edit_gate_script "$1" "s/^step 'structural oracle (input hygiene)' /delegable_step determinism-matrix 'structural oracle (input hygiene)' /"
}

gate_script_delegable_step_behind_a_condition() {
  edit_gate_script "$1" "s/^delegable_step determinism-matrix 'determinism subset' /true \&\& delegable_step determinism-matrix 'determinism subset' /"
}

gate_script_left_subset_narrowed() {
  edit_gate_script "$1" 's/^  cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail$/  cargo nextest run -p oce-api --locked --profile ci --no-tests=fail/'
}

# The determinism-cell rules pin the same command and report first; the delegation's own
# requirement (each left command in the job it names) is the backstop if they ever narrow.
release_gate_cell_without_the_left_subset() {
  edit_release_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ s/^        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail$/        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail --no-capture/'
}

delegation_set_in_pr_gate() {
  edit_pr_gate "$1" 's/^      - run: python3 scripts\/ci\/test_workspace_slices\.py$/      - env:\n          OCE_GATE_DELEGATE_TO: release-gate.yml\n        run: python3 scripts\/ci\/test_workspace_slices.py/'
}

delegation_named_in_a_pr_gate_comment() {
  edit_pr_gate "$1" 's/^      - run: python3 scripts\/ci\/test_workspace_slices\.py$/      # OCE_GATE_DELEGATE_TO is release-gate.yml'"'"'s gate job'"'"'s alone.\n&/'
}

delegation_not_set() {
  edit_release_gate "$1" -e '/^        env:$/{N;/\n          OCE_GATE_DELEGATE_TO: release-gate\.yml$/d;}'
}

delegation_set_on_the_job() {
  edit_release_gate "$1" -e '/^        env:$/{N;/\n          OCE_GATE_DELEGATE_TO: release-gate\.yml$/d;}' \
    -e 's/^  gate:$/&\n    env:\n      OCE_GATE_DELEGATE_TO: release-gate.yml/'
}

# The bare-metal cell (issues #397, #402).
no_std_check_script_dropped() {
  edit_pr_gate "$1" '/^      - run: bash scripts\/ci\/check-no-std.sh$/d'
}

no_std_controls_dropped() {
  edit_pr_gate "$1" '/^      - run: bash scripts\/ci\/test-check-no-std.sh$/d'
}

no_std_riscv_target_dropped() {
  edit_pr_gate "$1" \
    '/^  no-std-build:$/,/^  [^ ]/ s/ riscv32imac-unknown-none-elf wasm32-unknown-unknown$/ wasm32-unknown-unknown/'
}

no_std_targets_after_the_check() {
  dir="$1"
  awk '
    /^  no-std-build:$/ { in_job = 1 }
    in_job && /^  [^ ]/ && !/^  no-std-build:$/ { in_job = 0 }
    in_job && /rustup target add/ { held = $0; next }
    { print }
    in_job && /run: bash scripts\/ci\/check-no-std.sh$/ && held != "" { print held; held = "" }
  ' "$dir/pr-gate.yml" > "$dir/pr-gate.yml.tmp"
  mv "$dir/pr-gate.yml.tmp" "$dir/pr-gate.yml"
}

firmware_link_check_dropped() {
  edit_pr_gate "$1" '/^      - run: bash scripts\/ci\/check-firmware-link.sh$/d'
}

firmware_size_controls_dropped() {
  edit_pr_gate "$1" '/^      - run: python3 -I scripts\/ci\/test-firmware-size.py$/d'
}

firmware_host_run_dropped() {
  edit_pr_gate "$1" '/^      - run: cargo test -p oce-firmware-link --locked$/d'
}

no_std_build_out_of_lane_map() {
  edit_pr_gate "$1" '/^            no-std-build=cadence$/d'
}

# The bare-metal cell's own filter (issue #1270): back on `core`, a leverage pull request that
# touches oce-cadence would skip it; on `leverage`, every leverage pull request would run it.
no_std_build_on_core_lane() {
  edit_pr_gate "$1" \
    -e '/^  no-std-build:$/,/^    if:/ s/outputs.cadence/outputs.core/' \
    -e 's/^            no-std-build=cadence$/            no-std-build=core/'
}

no_std_build_on_leverage_lane() {
  edit_pr_gate "$1" \
    -e '/^  no-std-build:$/,/^    if:/ s/outputs.cadence/outputs.leverage/' \
    -e 's/^            no-std-build=cadence$/            no-std-build=leverage/'
}

# Another job moved onto the bare-metal filter: the determinism cells would then run for every
# change to oce-cadence. The lane map pins each job to its own filter.
determinism_on_cadence_lane() {
  edit_pr_gate "$1" \
    -e '/^  determinism-matrix:$/,/^    if:/ s/outputs.core/outputs.cadence/' \
    -e 's/determinism-matrix=core/determinism-matrix=cadence/'
}

drop_changes_cadence_output() {
  edit_pr_gate "$1" '/cadence: \${{ steps.classify.outputs.cadence }}/d'
}

# oce-cadence's bit golden in the determinism cells and the macOS cell (issue #1270).
cadence_golden_dropped_from_both_files() {
  both_edit "$1" '/^        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci --no-tests=fail$/d'
}

cadence_release_golden_dropped_per_pr() {
  edit_pr_gate "$1" '/^        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci-release --cargo-profile release --no-tests=fail$/d'
}

cadence_release_golden_on_the_debug_selector_in_both_files() {
  both_edit "$1" "/^      - name: oce-cadence bit golden (release codegen)\$/,+1 s/'release'/'debug'/"
}

cadence_golden_on_zero_tests_in_both_files() {
  both_edit "$1" 's/^\(        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci\) --no-tests=fail$/\1/'
}

cadence_golden_failure_masked_in_both_files() {
  both_edit "$1" 's/^\(        run: cargo nextest run -p oce-cadence --test instant_golden --locked --profile ci-release --cargo-profile release --no-tests=fail\)$/\1 || true/'
}

cadence_golden_after_the_subset_in_both_files() {
  local workflow
  for workflow in "$1/pr-gate.yml" "$1/release-gate.yml"; do
    awk '
      /^  determinism-matrix:$/ { inside = 1 }
      inside && /^  [^ ]/ && !/^  determinism-matrix:$/ { inside = 0 }
      inside && $0 == "      - name: oce-cadence bit golden (debug codegen)" { held = 3 }
      held > 0 { step = step $0 "\n"; held--; next }
      inside && pending && /^      - / { printf "%s", step; step = ""; pending = 0 }
      { print }
      inside && $0 == "        run: cargo nextest run -p oce-api -p oce-blocks -p oce-expr --locked --profile ci --no-tests=fail" { pending = 1 }
    ' "$workflow" > "$workflow.tmp"
    mv "$workflow.tmp" "$workflow"
  done
}

cadence_golden_dropped_from_macos() {
  edit_pr_gate "$1" '/^  portable-snapshot-macos:$/,/^  [^ ]/ { /run: cargo nextest run -p oce-cadence --test instant_golden /d; }'
}

gate_script_without_the_cadence_golden() {
  edit_gate_script "$1" "/^delegable_step determinism-matrix 'oce-cadence bit golden' /,+1d"
}

gate_script_cadence_golden_as_a_plain_step() {
  edit_gate_script "$1" "s/^  delegable_step determinism-matrix 'oce-cadence bit golden (release codegen)' /  step 'oce-cadence bit golden (release codegen)' /"
}

release_gate_without_no_std_targets() {
  dir="$1"
  grep -v 'rustup target add thumbv7em-none-eabihf riscv32imac-unknown-none-elf wasm32-unknown-unknown' "$dir/release-gate.yml" \
    > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

release_gate_installs_targets_after_the_script() {
  dir="$1"
  awk '
    /rustup target add thumbv7em-none-eabihf riscv32imac-unknown-none-elf wasm32-unknown-unknown/ { held = $0; next }
    { print }
    /run: bash .agents\/gate.sh full/ && held != "" { print held; held = "" }
  ' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

no_std_build_out_of_ci_ok() {
  edit_pr_gate "$1" '/^      - no-std-build$/d'
}

# The blob round trip (issue #403): three legs from one recording, each of which can fail closed.
drop_reservation_witness() {
  edit_pr_gate "$1" '/state_verification.py reservation$/d'
}

drop_release_reservation() {
  edit_pr_gate "$1" '/state_verification.py reservation --release$/d'
}

misroute_release_replay() {
  edit_release_gate "$1" "/Verify replay refusal state (release codegen)/,+1s/'release'/'debug'/"
}

drop_inventory_controls() {
  edit_release_gate "$1" '/test_state_verification.py$/d'
}

drop_local_release_reservation() {
  edit_gate_script "$1" '/state_verification.py reservation --release$/d'
}

drop_local_release_replay() {
  edit_gate_script "$1" '/state_verification.py replay --release$/d'
}

drop_replay_witness() {
  edit_pr_gate "$1" '/state_verification.py replay$/d'
}

unflagged_blob_archive() {
  edit_release_gate "$1" 's|python3 scripts/ci/state_verification.py cargo nextest archive|cargo nextest archive|'
}

round_trip_recording_dropped() {
  edit_pr_gate "$1" '/^  determinism-matrix:$/,/^  [^ ]/ {/--test blob_round_trip --locked --profile ci --no-tests=fail$/d;}'
}

round_trip_recordings_not_compared() {
  edit_pr_gate "$1" '/diff -rq determinism-x86_64-debug\/round-trip determinism-aarch64-debug\/round-trip$/d'
}

fan_in_uses_old_recording_count() {
  edit_pr_gate "$1" '/ls "\$cell\/round-trip"/s/= 94$/= 92/'
}

wasm_replays_old_recording_count() {
  edit_pr_gate "$1" '/ls target\/round-trip-recorded\/round-trip/s/= 94$/= 92/'
}

arm64_replay_dropped() {
  edit_pr_gate "$1" '/export OCE_ROUND_TRIP_EXPECT=/d'
}

vacuous_arm64_replay() {
  edit_pr_gate "$1" 's/^            --workspace-remap \. --profile ci --no-tests=fail$/            --workspace-remap . --profile ci/'
}

wasm_leg_on_the_browser_target() {
  edit_pr_gate "$1" 's/--test blob_round_trip --target wasm32-wasip1 /--test blob_round_trip --target wasm32-unknown-unknown /'
}

wasm_leg_without_wasmtime() {
  edit_pr_gate "$1" '/^      - run: bash scripts\/ci\/install-wasmtime.sh target\/wasmtime-bin$/d'
}

wasm_leg_without_the_recording() {
  edit_pr_gate "$1" '/^  blob-round-trip-wasm:$/,/^  [^ ]/ {/name: determinism-x86_64-debug$/d;}'
}

wasm_leg_detached_from_the_matrix() {
  edit_pr_gate "$1" '/^  blob-round-trip-wasm:$/,/^  [^ ]/ s/^    needs: \[changes, determinism-matrix\]$/    needs: changes/'
}

wasm_leg_out_of_lane_map() {
  edit_pr_gate "$1" '/^            blob-round-trip-wasm=core$/d'
}

wasm_leg_out_of_ci_ok() {
  edit_pr_gate "$1" '/^      - blob-round-trip-wasm$/d'
}

release_gate_without_wasm_runtime() {
  dir="$1"
  grep -v 'rustup target add wasm32-wasip1' "$dir/release-gate.yml" > "$dir/release-gate.yml.tmp"
  mv "$dir/release-gate.yml.tmp" "$dir/release-gate.yml"
}

# The emulation check (issue #402) stays nightly, non-gating and pinned.
qemu_workflow_missing() {
  rm -f "$1/qemu.yml"
}

qemu_on_pull_request() {
  awk '{ print } /^  workflow_dispatch:$/ { print "  pull_request:" }' "$1/qemu.yml" > "$1/qemu.yml.tmp"
  mv "$1/qemu.yml.tmp" "$1/qemu.yml"
}

qemu_on_push_one_line() {
  # The block triggers stay, so only the one-line `on:` refusal can catch it.
  sed '1s/^on:$/on: [push]/' "$1/qemu.yml" > "$1/qemu.yml.tmp"
  mv "$1/qemu.yml.tmp" "$1/qemu.yml"
}

qemu_without_schedule() {
  sed '/^  schedule:$/d; /^    - cron:/d' "$1/qemu.yml" > "$1/qemu.yml.tmp"
  mv "$1/qemu.yml.tmp" "$1/qemu.yml"
}

qemu_unpinned_action() {
  sed 's/actions\/checkout@[0-9a-f]* # v4/actions\/checkout@v4/' "$1/qemu.yml" > "$1/qemu.yml.tmp"
  mv "$1/qemu.yml.tmp" "$1/qemu.yml"
}

qemu_without_the_script() {
  sed '/emulate-firmware.sh/d' "$1/qemu.yml" > "$1/qemu.yml.tmp"
  mv "$1/qemu.yml.tmp" "$1/qemu.yml"
}

# A firmware member (firmware/<name>) and the three ways its unsafe-code layer can lapse.
firmware_member() {
  local root="$1" manifest="$2" lib="$3" bin="$4"
  mkdir -p "$root/link/src/bin"
  printf '%b' "$manifest" > "$root/link/Cargo.toml"
  printf '%b' "$lib" > "$root/link/src/lib.rs"
  printf '%b' "$bin" > "$root/link/src/bin/image.rs"
}

compliant_firmware_member() {
  firmware_member "$(dirname "$1")/firmware" '[package]\nname = "oce-firmware-link"\n\n[lints]\nworkspace = true\n' \
    '#![forbid(unsafe_code)]\n#![no_std]\n' '//! Image.\n\n#![forbid(unsafe_code)]\n'
}

firmware_member_without_lints() {
  firmware_member "$(dirname "$1")/firmware" '[package]\nname = "oce-firmware-link"\n' \
    '#![forbid(unsafe_code)]\n' '#![forbid(unsafe_code)]\n'
}

firmware_lib_without_forbid() {
  firmware_member "$(dirname "$1")/firmware" '[package]\nname = "oce-firmware-link"\n\n[lints]\nworkspace = true\n' \
    '#![no_std]\n#![forbid(unsafe_code)]\n' '#![forbid(unsafe_code)]\n'
}

firmware_bin_without_forbid() {
  firmware_member "$(dirname "$1")/firmware" '[package]\nname = "oce-firmware-link"\n\n[lints]\nworkspace = true\n' \
    '#![forbid(unsafe_code)]\n' '//! Image.\n#![allow(unsafe_code)]\n'
}

remove_crates_dir() {
  _dir="$1"
  _deny="$2"
  _root_cargo="$3"
  crates_dir="$4"
  rm -rf "$crates_dir"
}

# The offline tool workspaces (issue #610). The tag verify of v0.5.0, with no cache, failed the
# oce-cxf tests that build tool workspaces with `cargo --offline`; every job that runs the oce-cxf
# or the workspace suite must run the prefetch script, as a whole unmasked step, before it.

# `sed` over the fixture's release.yml.
edit_release_yml() {
  dir="$1"
  shift
  sed "$@" "$dir/release.yml" > "$dir/release.yml.tmp"
  mv "$dir/release.yml.tmp" "$dir/release.yml"
}

# Append one job to the fixture's release.yml, `printf %b`-escaped. Its job set is pinned by no
# other rule, so it is where a job that dodges the prefetch rule can land.
release_yml_job() {
  printf '%b' "$2" >> "$1/release.yml"
}

# One release.yml job of a single `run:` step, on `runs-on: $2`.
release_yml_run_job() {
  release_yml_job "$1" "  dodge:\n    runs-on: $2\n    steps:\n      - run: $3\n"
}

crate_tests_without_prefetch() {
  edit_pr_gate "$1" '/^      - run: bash scripts\/ci\/prefetch-offline-tools\.sh$/d'
}

crate_tests_prefetch_after_the_suite() {
  awk '
    /^      - run: bash scripts\/ci\/prefetch-offline-tools\.sh$/ { next }
    { print }
    /-p oce-store --locked --profile ci --no-tests=fail$/ { print "      - run: bash scripts/ci/prefetch-offline-tools.sh" }
  ' "$1/pr-gate.yml" > "$1/pr-gate.yml.tmp"
  mv "$1/pr-gate.yml.tmp" "$1/pr-gate.yml"
}

test_suite_without_prefetch() {
  edit_release_gate "$1" -e '/^      - name: Prefetch the tool workspaces the tests build offline$/d' \
    -e '/^        run: bash scripts\/ci\/prefetch-offline-tools\.sh$/d'
}

release_verify_without_prefetch() {
  edit_release_yml "$1" -e '/^      - name: prefetch the tool workspaces the tests build offline$/d' \
    -e '/^        run: bash scripts\/ci\/prefetch-offline-tools\.sh$/d'
}

release_verify_prefetch_after_the_tests() {
  awk '
    /^      - name: prefetch the tool workspaces the tests build offline$/ { next }
    /^        run: bash scripts\/ci\/prefetch-offline-tools\.sh$/ { next }
    { print }
    /^        run: cargo test --workspace --locked$/ { print "      - run: bash scripts/ci/prefetch-offline-tools.sh" }
  ' "$1/release.yml" > "$1/release.yml.tmp"
  mv "$1/release.yml.tmp" "$1/release.yml"
}

# Insert `$2` as a key of the prefetch step of the fixture's release.yml.
release_verify_prefetch_step_key() {
  awk -v key="$2" '
    { print }
    /^      - name: prefetch the tool workspaces the tests build offline$/ { print "        " key }
  ' "$1/release.yml" > "$1/release.yml.tmp"
  mv "$1/release.yml.tmp" "$1/release.yml"
}

release_verify_prefetch_continues_on_error() {
  release_verify_prefetch_step_key "$1" 'continue-on-error: true'
}

release_verify_prefetch_behind_a_condition() {
  release_verify_prefetch_step_key "$1" "if: github.event_name == 'push'"
}

release_verify_prefetch_or_true() {
  edit_release_yml "$1" 's/^        run: bash scripts\/ci\/prefetch-offline-tools\.sh$/& || true/'
}

release_verify_prefetch_in_a_comment() {
  edit_release_yml "$1" 's/^        run: bash scripts\/ci\/prefetch-offline-tools\.sh$/        # run: bash scripts\/ci\/prefetch-offline-tools.sh/'
}

prefetch_in_another_job() {
  release_yml_job "$1" '  prefetcher:\n    runs-on: ubuntu-latest\n    steps:\n      - run: bash scripts/ci/prefetch-offline-tools.sh\n'
  release_yml_run_job "$1" ubuntu-latest 'cargo nextest run -p oce-cxf --locked --profile ci'
}

offline_suite_by_long_package() { release_yml_run_job "$1" ubuntu-latest 'cargo test --package oce-cxf --locked'; }
offline_suite_by_package_equals() { release_yml_run_job "$1" ubuntu-latest 'cargo nextest run --package=oce-cxf --locked'; }
offline_suite_by_joined_p() { release_yml_run_job "$1" ubuntu-latest 'cargo test -poce-cxf --locked'; }
offline_suite_under_a_toolchain() { release_yml_run_job "$1" ubuntu-latest 'cargo +1.97.1 test --workspace --locked'; }
offline_suite_bare_at_the_root() { release_yml_run_job "$1" ubuntu-latest 'cargo test --locked'; }
offline_suite_by_alias_t() { release_yml_run_job "$1" ubuntu-latest 'cargo t --workspace'; }
offline_suite_by_nextest_r() { release_yml_run_job "$1" ubuntu-latest 'cargo nextest r --workspace'; }
offline_suite_by_the_nextest_binary() { release_yml_run_job "$1" ubuntu-latest 'cargo-nextest nextest run --workspace'; }
offline_suite_by_all() { release_yml_run_job "$1" ubuntu-latest 'cargo test --all --locked'; }
offline_suite_quoted() { release_yml_run_job "$1" ubuntu-latest '"cargo test --workspace --locked"'; }
offline_suite_behind_an_env_prefix() { release_yml_run_job "$1" ubuntu-latest 'RUST_BACKTRACE=1 cargo test --workspace'; }
offline_suite_on_an_expression_runner() { release_yml_run_job "$1" '${{ matrix.os }}' 'cargo nextest run --workspace'; }

offline_suite_over_a_continuation() {
  release_yml_job "$1" '  dodge:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          cargo nextest run --locked \\\n            -p oce-cxf --profile ci\n'
}

offline_suite_in_a_folded_block() {
  release_yml_job "$1" '  dodge:\n    runs-on: ubuntu-latest\n    steps:\n      - run: >-\n          cargo nextest run --locked\n          -p oce-cxf --profile ci\n'
}

offline_suite_under_the_root_directory() {
  release_yml_job "$1" '  dodge:\n    runs-on: ubuntu-latest\n    defaults:\n      run:\n        working-directory: .\n    steps:\n      - run: cargo test --locked\n'
}

offline_suite_under_a_step_root_directory() {
  release_yml_job "$1" '  dodge:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test --locked\n        working-directory: ./\n'
}

windows_job_needs_no_prefetch() { release_yml_run_job "$1" windows-2022 'cargo nextest run --workspace --locked'; }
archive_run_needs_no_prefetch() {
  release_yml_run_job "$1" ubuntu-latest 'cargo nextest run --archive-file suite.tar.zst --workspace-remap . --profile ci'
}
manifest_path_needs_no_prefetch() {
  release_yml_run_job "$1" ubuntu-latest 'cargo test --manifest-path tools/golden-gen/Cargo.toml --locked'
}
step_directory_needs_no_prefetch() {
  release_yml_job "$1" '  other:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test --locked\n        working-directory: tools/golden-gen\n'
}
prefetch_earlier_in_the_same_block() {
  release_yml_job "$1" '  both:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          bash scripts/ci/prefetch-offline-tools.sh\n          cargo nextest run -p oce-cxf --locked\n'
}

gate_script_without_prefetch() {
  edit_gate_script "$1" "/^step 'prefetch the offline tool workspaces' bash scripts\/ci\/prefetch-offline-tools\.sh$/d"
}

gate_script_prefetch_after_the_oracle() {
  script="$(dirname "$1")/gate.sh"
  {
    grep -v "^step 'prefetch the offline tool workspaces'" "$script"
    echo "step 'prefetch the offline tool workspaces' bash scripts/ci/prefetch-offline-tools.sh"
  } > "$script.tmp"
  mv "$script.tmp" "$script"
}

gate_script_prefetch_or_true() {
  edit_gate_script "$1" "s/^step 'prefetch the offline tool workspaces' bash scripts\/ci\/prefetch-offline-tools\.sh$/& || true/"
}

gate_script_prefetch_in_a_comment() {
  edit_gate_script "$1" "s/^step 'prefetch the offline tool workspaces'/# &/"
}

run_case positive pass noop
run_case missing-release-nextest fail remove_release_nextest \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-release-suite-wrapped fail gate_script_release_suite_wrapped_over_two_lines \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-debug-suite-dropped fail gate_script_debug_suite_dropped \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-doctests-dropped fail gate_script_doctests_dropped \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-release-suite-inside-if-false fail gate_script_release_suite_inside_if_false \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-release-suite-behind-a-condition fail gate_script_release_suite_behind_a_condition \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-full-block-never-entered fail gate_script_full_block_never_entered \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-second-full-block fail gate_script_second_full_block \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-release-suite-moved-after-the-doctests fail gate_script_release_suite_moved_after_the_doctests \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-release-suite-on-the-shared-profile fail gate_script_release_suite_on_the_shared_profile \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-subset-writes-the-workspace-report fail gate_script_subset_writes_the_workspace_report \
  "names the nextest profile ci-release-workspace on other than exactly one line"
run_case release-gate-requires-the-shared-report fail release_gate_requires_the_shared_report \
  "the gate job requires the release-codegen workspace suite report after the script"
run_case release-gate-cell-writes-the-workspace-report fail release_gate_cell_writes_the_workspace_report \
  "release-gate.yml names ci-release-workspace outside the gate job's report clear and requirement"
run_case pr-gate-writes-the-workspace-report fail pr_gate_writes_the_workspace_report \
  "pr-gate.yml names the nextest profile ci-release-workspace"
run_case nextest-profile-with-a-default-filter fail nextest_profile_with_a_default_filter \
  "[profile.ci-release-workspace] is not exactly its pinned body: the release-codegen workspace profile only inherits ci"
run_case nextest-profile-inherits-another-profile fail nextest_profile_inherits_another_profile \
  "[profile.ci-release-workspace] is not exactly its pinned body: the release-codegen workspace profile only inherits ci"
run_case nextest-profile-report-with-another-key fail nextest_profile_report_with_another_key \
  "[profile.ci-release-workspace.junit] is not exactly its pinned body: the release-codegen workspace profile only names its report"
run_case per-pr-cells-check-out-a-pinned-ref fail per_pr_cells_check_out_a_pinned_ref \
  "job determinism-matrix does not run the same steps in"
run_case per-pr-cells-carry-the-release-ref-line fail per_pr_cells_carry_the_release_ref_line \
  "job determinism-matrix does not run the same steps in"
run_case release-gate-cells-wait-on-another-job fail release_gate_cells_wait_on_another_job \
  "job determinism-matrix does not run the same steps in"
run_case per-pr-workflow-env-differs fail per_pr_workflow_env_differs \
  "pr-gate.yml and"
run_case release-gate-workflow-env-differs fail release_gate_workflow_env_differs \
  "do not set the same workflow-level env"
run_case merge-gate-workflow-env-differs fail merge_gate_workflow_env_differs \
  "do not set the same workflow-level env"
run_case release-subset-failure-masked-in-both-files fail release_subset_failure_masked_in_both_files \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: release determinism subset with hard-fail-on-zero-tests"
run_case debug-subset-trailing-argument-in-both-files fail debug_subset_trailing_argument_in_both_files \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: debug determinism subset with hard-fail-on-zero-tests"
run_case round-trip-comparison-failure-masked-in-both-files fail round_trip_comparison_failure_masked_in_both_files \
  "pr-gate.yml job determinism-compare is missing required gate pattern: compare the determinism-x86_64-debug and determinism-aarch64-release round-trip recordings"
run_case cell-report-requirement-masked-in-both-files fail cell_report_requirement_masked_in_both_files \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: refuse an absent or empty nextest determinism report"
run_case upload-step-failure-masked-in-both-files fail upload_step_failure_masked_in_both_files \
  "pr-gate.yml contains a refused gate pattern: a masked failure"
run_case build-failure-masked fail build_failure_masked \
  "pr-gate.yml contains a refused gate pattern: a masked failure"
run_case errexit-turned-off fail errexit_turned_off \
  "release-gate.yml contains a refused gate pattern: a masked failure"
run_case foreign-restore-with-a-fallback-binary fail foreign_restore_with_a_fallback_binary \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-with-an-echo-fallback fail foreign_restore_with_an_echo_fallback \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-then-exit-zero fail foreign_restore_then_exit_zero \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-in-the-background fail foreign_restore_in_the_background \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-with-a-padded-exit-code fail foreign_restore_with_a_padded_exit_code \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-with-a-braced-fallback fail foreign_restore_with_a_braced_fallback \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-with-a-subshell-fallback fail foreign_restore_with_a_subshell_fallback \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case foreign-restore-with-a-quoted-fallback fail foreign_restore_with_a_quoted_fallback \
  "job determinism-compare is missing required gate pattern: restore and refuse the foreign target-bound snapshot"
run_case unpinned-line-with-a-fallback-binary fail unpinned_line_with_a_fallback_binary \
  "contains a refused gate pattern: a masked failure"
run_case unpinned-line-with-a-braced-fallback fail unpinned_line_with_a_braced_fallback \
  "contains a refused gate pattern: a masked failure"
run_case unpinned-line-with-a-quoted-fallback fail unpinned_line_with_a_quoted_fallback \
  "contains a refused gate pattern: a masked failure"
run_case unpinned-line-then-exit-zero fail unpinned_line_then_exit_zero \
  "contains a refused gate pattern: a masked failure"
run_case unpinned-line-in-the-background fail unpinned_line_in_the_background \
  "contains a refused gate pattern: a masked failure"
run_case errexit-and-nounset-turned-off fail errexit_and_nounset_turned_off \
  "contains a refused gate pattern: a masked failure"
run_case errexit-nounset-and-pipefail-turned-off fail errexit_nounset_and_pipefail_turned_off \
  "contains a refused gate pattern: a masked failure"
run_case errexit-turned-off-by-name fail errexit_turned_off_by_name \
  "contains a refused gate pattern: a masked failure"
run_case errexit-turned-off-beside-an-option-turned-on fail errexit_turned_off_beside_an_option_turned_on \
  "contains a refused gate pattern: a masked failure"
run_case step-shell-template fail step_shell_template \
  "sets a shell other than exactly"
run_case job-shell-template fail job_shell_template \
  "sets a shell other than exactly"
run_case workflow-shell-template fail workflow_shell_template \
  "sets a shell other than exactly"
run_case workflow-shell-sh fail workflow_shell_sh \
  "sets a shell other than exactly"
run_case flow-style-shell-template fail flow_style_shell_template \
  "sets a shell other than exactly"
run_case quoted-shell-key fail quoted_shell_key \
  "sets a shell other than exactly"
run_case single-quoted-shell-key-in-a-flow-map fail single_quoted_shell_key_in_a_flow_map \
  "sets a shell other than exactly"
run_case errexit-turned-off-after-an-option-flag fail errexit_turned_off_after_an_option_flag \
  "contains a refused gate pattern: a masked failure"
run_case errexit-turned-off-by-name-after-an-option-flag fail errexit_turned_off_by_name_after_an_option_flag \
  "contains a refused gate pattern: a masked failure"
run_case errexit-turned-off-with-shopt fail errexit_turned_off_with_shopt \
  "contains a refused gate pattern: a masked failure"
run_case errexit-turned-off-with-shopt-combined-flags fail errexit_turned_off_with_shopt_combined_flags \
  "contains a refused gate pattern: a masked failure"
run_case fallback-spelled-by-an-expression fail fallback_spelled_by_an_expression \
  "contains a refused gate pattern: a masked failure"
run_case operator-spelled-by-an-expression fail operator_spelled_by_an_expression \
  "contains a refused gate pattern: a masked failure"
run_case double-quoted-operator-spelled-by-an-expression fail double_quoted_operator_spelled_by_an_expression \
  "contains a refused gate pattern: a masked failure"
run_case set-option-spelled-by-an-expression fail set_option_spelled_by_an_expression \
  "contains a refused gate pattern: a masked failure"
run_case fallback-split-after-the-first-pipe fail fallback_split_after_the_first_pipe \
  "contains a refused gate pattern: a masked failure"
run_case fallback-on-a-line-of-its-own fail fallback_on_a_line_of_its_own \
  "contains a refused gate pattern: a masked failure"
run_case options-turned-on pass options_turned_on
run_case plain-bash-shell-everywhere pass plain_bash_shell_everywhere
run_case release-gate-save-if-dropped fail release_gate_save_if_dropped \
  "release-gate.yml job determinism-matrix is missing required gate pattern: only the aarch64 determinism cells of the release gate save the shared rust-cache entry"
run_case release-gate-cells-never-save fail release_gate_cells_never_save \
  "release-gate.yml job determinism-matrix is missing required gate pattern: only the aarch64 determinism cells of the release gate save the shared rust-cache entry"
run_case nextest-profile-missing fail nextest_profile_missing \
  "is missing required gate pattern: a nextest profile of its own for the release-codegen workspace run"
run_case gate-mode-fixtures-dropped fail drop_gate_mode_fixtures \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the gate-mode nesting fixtures on every PR"
run_case wasmtime-installer-fixtures-dropped fail drop_wasmtime_installer_fixtures \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the wasmtime installer destination fixtures on every PR"
run_case required-command-only-in-a-comment fail required_command_only_in_a_comment \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the local proof-row fixtures on every PR"
run_case no-secret-fixtures-dropped fail no_secret_fixtures_dropped \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the no-secret scan fixtures on every PR"
run_case no-secret-fixtures-only-in-a-comment fail no_secret_fixtures_only_in_a_comment \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the no-secret scan fixtures on every PR"
run_case no-secret-fixtures-in-another-job fail no_secret_fixtures_in_another_job \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the no-secret scan fixtures on every PR"
run_case no-secret-fixtures-with-a-trailing-argument fail no_secret_fixtures_with_a_trailing_argument \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the no-secret scan fixtures on every PR"
run_case no-secret-fixtures-from-another-directory fail no_secret_fixtures_from_another_directory \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the no-secret scan fixtures on every PR"
run_case release-gate-no-secret-fixtures-dropped fail release_gate_no_secret_fixtures_dropped \
  "release-gate.yml job gate-fixtures is missing required gate pattern: release gate runs the no-secret scan fixtures"
run_case release-gate-no-secret-fixtures-in-another-job fail release_gate_no_secret_fixtures_in_another_job \
  "release-gate.yml job gate-fixtures is missing required gate pattern: release gate runs the no-secret scan fixtures"
run_case release-gate-no-secret-fixtures-masked fail release_gate_no_secret_fixtures_masked \
  "release-gate.yml job gate-fixtures is missing required gate pattern: release gate runs the no-secret scan fixtures"
# Issue #566.
selector_message="has a step selector that picks no cell of its job's matrix, so the step never runs"
run_case selector-naming-no-value fail selector_naming_no_value "$selector_message"
run_case selector-naming-no-key fail selector_naming_no_key "$selector_message"
run_case selector-on-a-job-without-a-matrix fail selector_on_a_job_without_a_matrix "(the job has no matrix)"
run_case selector-combination-no-cell-has fail selector_combination_no_cell_has "(no cell of the job matrix has it)"
run_case selector-naming-no-include-entry fail selector_naming_no_include_entry "(no cell of the job matrix has it)"
run_case selector-on-a-matrix-with-an-exclude fail selector_on_a_matrix_with_an_exclude \
  "(the job matrix is not one this check can read)"
run_case selectors-that-pick-a-cell pass selectors_that_pick_a_cell
env_message="sets build or shell environment below the workflow level"
run_case job-env-on-a-job-only-pr-gate-runs fail job_env_on_a_job_only_pr_gate_runs "$env_message"
run_case step-env-cargo-profile-override fail step_env_cargo_profile_override "$env_message"
run_case step-env-nextest-retries fail step_env_nextest_retries "$env_message"
run_case step-env-bash-env fail step_env_bash_env "$env_message"
run_case step-env-path fail step_env_path "$env_message"
run_case rustdoc-flags-weakened fail rustdoc_flags_weakened "$env_message"
run_case rustdoc-flags-deny-warnings pass rustdoc_flags_deny_warnings
run_case github-env-write fail github_env_write "(a write to GITHUB_ENV)"
run_case github-env-bash-env-write fail github_env_bash_env_write "(a write to GITHUB_ENV)"
run_case github-path-write fail github_path_write "(a write to GITHUB_PATH other than the wasmtime directory)"
run_case github-path-wasmtime-directory pass github_path_wasmtime_directory
run_case inline-build-assignment fail inline_build_assignment "(an inline assignment that changes what is built or how bash runs)"
run_case flow-style-step-env fail flow_style_step_env "(a flow-style env this check cannot read)"
run_case workflow-env-in-all-three-files fail workflow_env_in_all_three_files \
  "pr-gate.yml workflow-level env is not exactly its pinned lines"
nextest_message="nextest.toml is not exactly its pinned lines"
run_case ci-profile-default-filter fail ci_profile_default_filter "$nextest_message"
run_case ci-release-profile-default-filter fail ci_release_profile_default_filter "$nextest_message"
run_case default-profile-retries fail default_profile_retries "$nextest_message"
run_case ci-profile-override-table fail ci_profile_override_table "$nextest_message"
run_case setup-script-table fail setup_script_table "$nextest_message"
run_case nextest-comments-and-blank-lines pass nextest_comments_and_blank_lines
mask_message="contains a refused gate pattern: a masked step status"
run_case exit-zero-ahead-of-the-command fail exit_zero_ahead_of_the_command "(exit with no status or a zero status)"
run_case bare-exit-ahead-of-the-command fail bare_exit_ahead_of_the_command "(exit with no status or a zero status)"
run_case exit-zero-in-a-case-arm fail exit_zero_in_a_case_arm "(exit with no status or a zero status)"
run_case and-true-before-the-last-command fail and_true_before_the_last_command "$mask_message"
run_case and-colon-before-the-last-command fail and_colon_before_the_last_command "$mask_message"
run_case and-list-before-the-last-command fail and_list_before_the_last_command "$mask_message"
run_case folded-and-list-then-another-command fail folded_and_list_then_another_command "$mask_message"
run_case background-then-wait fail background_then_wait "(a background &)"
run_case background-in-a-subshell fail background_in_a_subshell "(a background &)"
run_case step-scripts-that-mask-nothing pass step_scripts_that_mask_nothing
# The fix round of GitHub #624.
run_case exit-zero-quoted fail exit_zero_quoted "(exit with no status or a zero status)"
run_case trap-exit-zero-on-exit fail trap_exit_zero_on_exit "(a trap that exits with no status or a zero status)"
run_case trap-exit-zero-on-err fail trap_exit_zero_on_err "(a trap that exits with no status or a zero status)"
run_case exec-before-the-last-command fail exec_before_the_last_command "(an exec before the step last command"
run_case traps-and-execs-that-mask-nothing pass traps_and_execs_that_mask_nothing
run_case inline-path-assignment fail inline_path_assignment "(an inline assignment that changes what is built or how bash runs)"
run_case inline-env-assignment fail inline_env_assignment "(an inline assignment that changes what is built or how bash runs)"
run_case step-env-git-index-file fail step_env_git_index_file "$env_message"
run_case step-env-git-dir fail step_env_git_dir "$env_message"
run_case job-env-git-work-tree fail job_env_git_work_tree "$env_message"
run_case boolean-matrix-value-against-a-quoted-selector fail boolean_matrix_value_against_a_quoted_selector \
  "(the matrix value is a YAML boolean, which GitHub never finds equal to a quoted selector; quote it in the matrix)"
run_case quoted-boolean-matrix-value pass quoted_boolean_matrix_value
# Each message says which rule in which file holds the pin, and what edit resolves it.
run_case selector-message-names-its-rule fail selector_naming_no_value \
  "The rule is require_live_matrix_selectors in .github/scripts/check-workflow-gates.sh. Give the selector a key and value"
run_case env-message-names-its-rule fail step_env_cargo_profile_override \
  "The rule is require_build_env_untouched in .github/scripts/check-workflow-gates.sh. Set such a variable in the workflow-level env:"
run_case workflow-env-message-names-its-pin fail workflow_env_in_all_three_files \
  "(pinned_workflow_env in .github/scripts/check-workflow-gates.sh: change the pin and the env: of all three gating workflows together)"
run_case nextest-message-names-its-pin fail ci_profile_default_filter \
  "The pin is pinned_nextest_config in .github/scripts/check-workflow-gates.sh; change it in the same PR as the file."
run_case masked-status-message-names-its-rule fail and_true_before_the_last_command \
  "The rule is refuse_masked_step_status in .github/scripts/check-workflow-gates.sh. Make a && chain the step's last command"
run_case merge-gate-push-with-a-paths-filter fail merge_gate_push_with_a_paths_filter \
  "merge-gate.yml push trigger carries a filter other than branches: (got: branches paths )"
run_case merge-gate-push-with-paths-ignore fail merge_gate_push_with_paths_ignore \
  "merge-gate.yml push trigger carries a filter other than branches: (got: branches paths-ignore )"
run_case release-gate-release-pr-with-a-paths-filter fail release_gate_release_pr_with_a_paths_filter \
  "release-gate.yml pull_request trigger carries a filter other than branches: (got: branches paths )"
run_case release-gate-push-with-tags-only fail release_gate_push_with_tags_only \
  "release-gate.yml push trigger carries a filter other than branches: (got: branches tags )"
run_case release-gate-cron-never-fires fail release_gate_cron_never_fires \
  'release-gate.yml schedule is not exactly the one cron entry "17 8 * * *" (got: - cron: "0 0 31 2 *")'
run_case release-gate-cron-weekly fail release_gate_cron_weekly \
  'release-gate.yml schedule is not exactly the one cron entry "17 8 * * *"'
run_case release-gate-schedule-without-a-cron fail release_gate_schedule_without_a_cron \
  'release-gate.yml schedule is not exactly the one cron entry "17 8 * * *" (got: none)'
run_case gate-script-missing fail gate_script_missing \
  "required gate file is missing or empty"
run_case release-gate-script-report-unchecked fail release_gate_script_report_unchecked \
  "the gate job requires the release-codegen workspace suite report after the script"
run_case release-gate-script-report-not-cleared fail release_gate_script_report_not_cleared \
  "the release-codegen workspace report is cleared before the gate script runs"
run_case release-gate-script-report-checked-before-the-script fail release_gate_script_report_checked_before_the_script \
  "the gate job requires the release-codegen workspace suite report after the script"
run_case release-gate-runs-the-light-script fail release_gate_runs_the_light_script \
  "the release gate executes the gate script in full mode"
run_case release-gate-installs-wasmtime-into-target fail release_gate_installs_wasmtime_into_target \
  "the executed full gate script has the pinned wasmtime its round trip runs under"
run_case release-gate-without-the-suite fail release_gate_without_the_suite \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-without-the-executed-script fail release_gate_without_the_executed_script \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-without-cargo-deny fail release_gate_without_cargo_deny \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-without-clippy fail release_gate_without_clippy \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-without-the-fixtures fail release_gate_without_the_fixtures \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-deny-without-advisories fail release_gate_deny_without_advisories \
  "release gate sweeps advisories with bans, licenses and sources"
run_case release-gate-job-only-on-schedule fail release_gate_job_only_on_schedule \
  "release-gate.yml gating job has a job-level if: that Release OK would read as failure: gate"
run_case release-gate-aggregate-renamed fail release_gate_aggregate_renamed \
  "release-gate.yml job release-ok: the aggregate is not named Release OK"
run_case release-gate-aggregate-named-ci-ok fail release_gate_aggregate_named_ci_ok \
  "release-gate.yml job release-ok: the aggregate is not named Release OK"
run_case release-gate-job-named-ci-ok fail release_gate_job_named_ci_ok \
  "release-gate.yml job docs-book: a job named CI OK; only the aggregate of its workflow may have that name"
run_case release-gate-job-named-merge-gate-ok fail release_gate_job_named_merge_gate_ok \
  "release-gate.yml job docs-book: a job named Merge gate OK;"
run_case pr-gate-aggregate-named-release-ok fail pr_gate_aggregate_named_release_ok \
  "pr-gate.yml job ci-ok: the aggregate is not named CI OK"
run_case pr-gate-job-named-release-ok fail pr_gate_job_named_release_ok \
  "pr-gate.yml job fmt: a job named Release OK;"
run_case second-ci-ok fail second_ci_ok \
  "pr-gate.yml job fmt: a job named CI OK;"
run_case second-ci-ok-in-lower-case fail second_ci_ok_in_lower_case \
  "pr-gate.yml job fmt: a job named CI OK;"
run_case second-merge-gate-ok fail second_merge_gate_ok \
  "merge-gate.yml job std-build-windows: a job named Merge gate OK;"
run_case second-release-ok fail second_release_ok \
  "release-gate.yml job docs-book: a job named Release OK;"
run_case name-by-expression fail name_by_expression \
  "pr-gate.yml job fmt: a job named CI OK;"
run_case name-by-quoted-expression fail name_by_quoted_expression \
  "pr-gate.yml job fmt: a job named Release OK;"
run_case name-by-opaque-expression fail name_by_opaque_expression \
  "pr-gate.yml job fmt: an expression could name this job CI OK:"
run_case name-ends-in-an-expression fail name_ends_in_an_expression \
  "pr-gate.yml job fmt: an expression could name this job Release OK:"
run_case name-in-a-block-scalar fail name_in_a_block_scalar \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-on-the-next-line fail name_on_the_next_line \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-continued fail name_continued \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-with-an-escape fail name_with_an_escape \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-with-an-anchor fail name_with_an_anchor \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-under-a-quoted-key fail name_under_a_quoted_key \
  "pr-gate.yml job fmt: a job is written so that its name cannot be read"
run_case name-at-another-indentation fail name_at_another_indentation \
  "pr-gate.yml job quick: a job is written so that its name cannot be read"
run_case name-in-a-flow-mapping fail name_in_a_flow_mapping \
  "a job is written so that its name cannot be read:   quick: {name: CI OK"
run_case pages-job-named-release-ok fail pages_job_named_release_ok \
  "docs-pages.yml job source: a job named Release OK;"
run_case advisories-job-named-merge-gate-ok fail advisories_job_named_merge_gate_ok \
  "advisories.yml job quick: a job named Merge gate OK;"
run_case new-workflow-named-release-ok fail new_workflow_named_release_ok \
  "quick.yaml job quick: a job named Release OK;"
run_case new-workflow-with-unreadable-jobs fail new_workflow_with_unreadable_jobs \
  "quick.yml no readable jobs: block"
run_case new-workflow-with-jobs-after-four-spaces fail new_workflow_with_jobs_after_four_spaces \
  "quick.yml a job is written so that its name cannot be read:     quick:"
run_case new-workflow-with-jobs-after-six-spaces fail new_workflow_with_jobs_after_six_spaces \
  "quick.yml a job is written so that its name cannot be read:       quick:"
run_case advisories-jobs-moved-right fail advisories_jobs_moved_right \
  "advisories.yml a job is written so that its name cannot be read:     quick:"
run_case release-ok-in-a-matrix fail release_ok_in_a_matrix \
  "release-gate.yml Release OK aggregate has a strategy"
run_case ci-ok-in-a-matrix fail ci_ok_in_a_matrix \
  "pr-gate.yml CI OK aggregate has a strategy"
run_case ci-ok-always-and-more fail ci_ok_always_and_more \
  "pr-gate.yml CI OK aggregate must report on every run"
run_case merge-gate-ok-always-and-more fail merge_gate_ok_always_and_more \
  "merge-gate.yml Merge gate OK aggregate must report on every run"
run_case release-ok-always-and-more fail release_ok_always_and_more \
  "release-gate.yml Release OK aggregate must report on every run"
run_case release-ok-always-continued fail release_ok_always_continued \
  "release-gate.yml Release OK aggregate must report on every run"
run_case release-ok-always-on-a-step fail release_ok_always_on_a_step \
  "release-gate.yml Release OK aggregate must report on every run"
run_case name-with-a-harmless-expression pass name_with_a_harmless_expression
run_case release-gate-without-the-release-pr fail release_gate_without_the_release_pr \
  "release-gate.yml does not run on exactly the events: pull_request push schedule workflow_dispatch"
run_case release-gate-on-pull-requests-into-development fail release_gate_on_pull_requests_into_development \
  "release-gate.yml pull_request trigger does not name branches [main] (got: [main, development])"
run_case release-gate-without-the-schedule fail release_gate_without_the_schedule \
  "release-gate.yml does not run on exactly the events: pull_request push schedule workflow_dispatch"
run_case release-gate-without-dispatch fail release_gate_without_dispatch \
  "release-gate.yml does not run on exactly the events: pull_request push schedule workflow_dispatch"
run_case release-gate-dispatch-checks-out-development fail release_gate_dispatch_checks_out_development \
  "a scheduled run checks out development, a push or dispatched run the commit its event names, a release PR its merge ref"
run_case merge-gate-missing fail merge_gate_missing \
  "required gate file is missing or empty"
run_case merge-gate-without-development-push fail merge_gate_without_development_push \
  "merge-gate.yml push trigger does not name branches [development] (got: [main])"
run_case merge-gate-without-push-trigger fail merge_gate_without_push_trigger \
  "merge-gate.yml does not run on exactly the events: push workflow_dispatch"
run_case merge-gate-on-pull-requests fail merge_gate_on_pull_requests \
  "merge-gate.yml does not run on exactly the events: push workflow_dispatch"
run_case merge-gate-checks-out-the-moving-ref fail merge_gate_checks_out_the_moving_ref \
  "a merge-gate run checks out the commit its event names in every job"
run_case merge-gate-checkout-without-the-pinned-ref fail merge_gate_checkout_without_the_pinned_ref \
  "merge-gate.yml has a checkout that does not pin ref:"
run_case merge-gate-cancels-a-run-in-progress fail merge_gate_cancels_a_run_in_progress \
  "a merge-gate run in progress always finishes"
run_case merge-gate-runs-share-no-concurrency-group fail merge_gate_runs_share_no_concurrency_group \
  "merge-gate.yml is missing required gate pattern: one concurrency group per event and ref, so pushes to development queue behind each other"
run_case merge-gate-without-windows-cell fail drop_merge_gate_windows_cell \
  "merge-gate.yml does not hold exactly its pinned job set"
run_case merge-gate-windows-on-linux-runner fail merge_gate_windows_on_linux_runner \
  "merge-gate.yml job std-build-windows is missing required gate pattern: the Windows cell runs on windows-latest"
run_case merge-gate-with-a-heavy-job fail merge_gate_with_a_heavy_job \
  "merge-gate.yml does not hold exactly its pinned job set"
run_case merge-gate-aggregate-named-ci-ok fail merge_gate_aggregate_named_ci_ok \
  "merge-gate.yml job merge-gate-ok: the aggregate is not named Merge gate OK"
run_case merge-gate-aggregate-named-release-ok fail merge_gate_aggregate_named_release_ok \
  "merge-gate.yml job merge-gate-ok: the aggregate is not named Merge gate OK"
run_case merge-gate-cell-named-ci-ok fail merge_gate_cell_named_ci_ok \
  "merge-gate.yml job std-build-windows: a job named CI OK;"
run_case merge-gate-cell-named-release-ok fail merge_gate_cell_named_release_ok \
  "merge-gate.yml job std-build-windows: a job named Release OK;"
run_case merge-gate-conditional-aggregate fail merge_gate_conditional_aggregate \
  "merge-gate.yml Merge gate OK aggregate must report on every run"
run_case merge-gate-blind-aggregate fail merge_gate_blind_aggregate \
  "the merge-gate aggregate inspects every needed result"
run_case merge-gate-conditional-cell fail merge_gate_conditional_cell \
  "merge-gate.yml gating job has a job-level if: that Merge gate OK would read as failure: std-build-windows"
run_case merge-gate-job-continue-on-error fail merge_gate_job_continue_on_error \
  "merge-gate.yml contains a refused gate pattern: continue-on-error"
run_case merge-gate-step-condition-on-event fail merge_gate_step_condition_on_event \
  "merge-gate.yml has a step-level if: other than a matrix selector or !cancelled()"
run_case merge-gate-unpinned-action fail merge_gate_unpinned_action \
  "merge-gate.yml uses an action not pinned to a full commit SHA"
run_case merge-gate-cross-target fail merge_gate_cross_target \
  "merge-gate.yml mentions emulation or a cross-compiled aarch64 target"
run_case merge-gate-cell-timeout-differs fail merge_gate_cell_timeout_differs \
  "job std-build-windows is not defined identically in"
run_case release-gate-cell-step-differs fail release_gate_cell_step_differs \
  "job determinism-matrix does not run the same steps in"
run_case seeded-advisory-ignore fail seed_advisory_ignore \
  "empty advisory ignore list"
run_case garbled-workflow fail garble_release_workflow \
  "release-gate.yml no readable jobs: block"
run_case missing-stale-status-gate fail remove_stale_status_gate \
  "run stale crate-status fixture tests"
run_case empty-bans-deny fail empty_bans_deny \
  "cargo-deny bans include representative SQL/ORM crate sqlx"
run_case reinstalled-gate-nightly fail reinstall_gate_nightly \
  "release gate installs no nightly toolchain"
run_case missing-golden-gen-firewall fail remove_golden_gen_firewall \
  "run golden-gen firewall fixture tests"
run_case missing-package-publication-contract fail remove_package_publication_contract \
  "run package publication hostile controls"
run_case shallow-changelog fail shallow_changelog 'fetch full history for changelog pins'
run_case shallow-release-changelog fail shallow_release_changelog 'fetch full history for release changelog pins'
run_case preview-only fail preview_instead_of_check 'check changelog fragments'
run_case missing-changelog-tests fail drop_changelog_tests 'test changelog assembly and pinning'
run_case missing-notes-tests fail drop_notes_tests 'test changelog release notes'
run_case no-op-authority-claim-check fail comment_authority_claim_check \
  "run authority claim consistency check"
run_case missing-authority-claim-controls fail remove_authority_claim_controls \
  "run authority claim hostile controls"
run_case missing-root-unsafe-forbid fail remove_root_unsafe_forbid \
  "workspace.lints.rust unsafe_code = \"forbid\""
run_case missing-crate-lints-workspace fail remove_crate_lints_workspace \
  "missing [lints] workspace = true"
run_case missing-crate-lib-forbid fail remove_crate_lib_forbid \
  "line 1 must be #![forbid(unsafe_code)]"
run_case missing-no-db-gate fail remove_no_db_gate \
  "run default-no-db smoke"
run_case missing-determinism-matrix fail remove_determinism_matrix \
  "debug determinism subset with hard-fail-on-zero-tests"
run_case commented-foreign-restore fail comment_foreign_restore_command \
  "restore and refuse the foreign target-bound snapshot"
run_case vacuous-foreign-restore fail allow_absent_foreign_restore_test \
  "foreign target-bound restore hard-fails when its test is absent"
run_case missing-foreign-nextest-install fail remove_foreign_restore_nextest_install \
  "pinned cargo-nextest install for foreign restore"
run_case missing-aarch64-runner fail remove_aarch64_leg \
  "determinism-matrix runs native x86_64 and aarch64 runners"
run_case aarch64-on-x86-runner fail swap_aarch64_runner \
  "does not map x86_64 to ubuntu-latest and aarch64 to ubuntu-24.04-arm"
run_case strict-bit-release-codegen-dropped fail drop_strict_bit_release_codegen \
  "strict-bit-matrix runs debug and release codegen"
run_case per-pr-release-codegen-cells-dropped fail drop_per_pr_release_codegen \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: determinism-matrix runs debug and release codegen"
run_case per-pr-release-subset-dropped fail drop_per_pr_release_subset \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: release determinism subset with hard-fail-on-zero-tests"
run_case per-pr-release-round-trip-dropped fail drop_per_pr_release_round_trip \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: record the release blob round trip in every determinism cell"
run_case per-pr-release-state-vector-dropped fail drop_per_pr_release_state_vector \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: emit the release portable state vector in every determinism cell"
run_case per-pr-cross-codegen-state-comparison-dropped fail drop_per_pr_cross_codegen_state_comparison \
  "pr-gate.yml job determinism-compare is missing required gate pattern: compare aarch64 target-bound state bytes across codegen profiles"
run_case per-pr-cross-codegen-blob-comparison-dropped fail drop_per_pr_cross_codegen_blob_comparison \
  "pr-gate.yml job determinism-compare is missing required gate pattern: compare x86_64 compiled-schedule blob bytes across codegen profiles"
run_case per-pr-cross-codegen-round-trip-comparison-dropped fail drop_per_pr_cross_codegen_round_trip_comparison \
  "pr-gate.yml job determinism-compare is missing required gate pattern: compare the determinism-x86_64-debug and determinism-aarch64-release round-trip recordings"
run_case per-pr-fan-in-over-two-cells fail per_pr_fan_in_over_two_cells \
  "pr-gate.yml job determinism-compare is missing required gate pattern: the fan-in holds the compiled-schedule blobs of all four cells"
run_case per-pr-release-cell-saves-the-shared-cache fail per_pr_release_cell_saves_the_shared_cache \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: only the debug determinism cells save the shared rust-cache entry"
run_case per-pr-cells-all-save-the-shared-cache fail per_pr_cells_all_save_the_shared_cache \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: only the debug determinism cells save the shared rust-cache entry"
run_case per-pr-fan-in-step-differs fail per_pr_fan_in_step_differs \
  "job determinism-compare does not run the same steps in"
run_case per-pr-cell-archive-step-unselected fail per_pr_cell_archive_step_unselected \
  "job determinism-matrix does not run the same steps in"
run_case merge-gate-with-the-determinism-cells fail merge_gate_with_the_determinism_cells \
  "merge-gate.yml does not hold exactly its pinned job set"
run_case merge-gate-windows-out-of-the-aggregate fail merge_gate_windows_out_of_the_aggregate \
  "merge-gate.yml Merge gate OK needs does not match the workflow's jobs"
run_case merge-gate-cell-comment-differs fail merge_gate_cell_comment_differs \
  "job std-build-windows is not defined identically in"
run_case missing-release-codegen-cells fail drop_release_gate_release_codegen \
  "release-gate.yml job determinism-matrix is missing required gate pattern: determinism-matrix runs debug and release codegen"
run_case release-gate-missing-aarch64-runner fail drop_release_gate_aarch64_runner \
  "release-gate.yml job determinism-matrix is missing required gate pattern: determinism-matrix runs native x86_64 and aarch64 runners"
run_case release-gate-fail-fast-cells fail release_gate_fail_fast \
  "release-gate.yml job determinism-matrix is missing required gate pattern: determinism-matrix reports every failing cell (fail-fast: false)"
run_case release-gate-without-determinism-matrix fail drop_release_gate_determinism_matrix \
  "release-gate.yml does not hold exactly its pinned job set"
run_case release-gate-missing-release-subset fail drop_release_gate_release_subset \
  "release-gate.yml job determinism-matrix is missing required gate pattern: release determinism subset with hard-fail-on-zero-tests"
run_case release-gate-missing-release-round-trip fail drop_release_gate_release_round_trip \
  "release-gate.yml job determinism-matrix is missing required gate pattern: record the release blob round trip in every determinism cell"
run_case release-gate-cell-report-unchecked fail drop_release_gate_cell_report_requirement \
  "release-gate.yml job determinism-matrix is missing required gate pattern: refuse an absent or empty nextest determinism report"
run_case release-gate-detached-determinism-fan-in fail detach_release_gate_fan_in \
  "release-gate.yml job determinism-compare does not need determinism-matrix"
run_case release-gate-fan-in-out-of-ci-ok fail release_gate_fan_in_out_of_ci_ok \
  "release-gate.yml Release OK needs does not match the workflow's jobs"
run_case cross-codegen-state-comparison-dropped fail drop_cross_codegen_state_comparison \
  "release-gate.yml job determinism-compare is missing required gate pattern: compare aarch64 target-bound state bytes across codegen profiles"
run_case cross-codegen-blob-comparison-dropped fail drop_cross_codegen_blob_comparison \
  "release-gate.yml job determinism-compare is missing required gate pattern: compare aarch64 compiled-schedule blob bytes across codegen profiles"
run_case cross-codegen-round-trip-comparison-dropped fail drop_cross_codegen_round_trip_comparison \
  "release-gate.yml job determinism-compare is missing required gate pattern: compare the determinism-x86_64-debug and determinism-x86_64-release round-trip recordings"
run_case release-gate-fan-in-over-two-cells fail release_gate_fan_in_over_two_cells \
  "release-gate.yml job determinism-compare is missing required gate pattern: the fan-in holds the compiled-schedule blobs of all four cells"
run_case release-gate-cross-architecture-comparison-dropped fail drop_release_gate_cross_architecture_comparison \
  "release-gate.yml job determinism-compare is missing required gate pattern: require target-bound state bytes to differ across architectures"
run_case blob-architecture-comparison-dropped fail drop_blob_architecture_comparison \
  "pr-gate.yml job determinism-compare is missing required gate pattern: compare compiled-schedule blob bytes across architectures"
run_case blob-size-unchecked fail drop_blob_size_requirement \
  "refuse a compiled-schedule blob artifact that is not the 123608 bytes of the goldens"
run_case release-gate-with-development-push fail release_gate_with_development_push \
  "release-gate.yml push trigger does not name branches [main] (got: [main, development])"
run_case release-gate-push-to-development-only fail release_gate_push_to_development_only \
  "release-gate.yml push trigger does not name branches [main] (got: [development])"
run_case release-gate-without-push-trigger fail release_gate_without_push_trigger \
  "release-gate.yml does not run on exactly the events: pull_request push schedule workflow_dispatch"
run_case release-push-checks-out-the-moving-ref fail release_push_checks_out_the_moving_ref \
  "a scheduled run checks out development, a push or dispatched run the commit its event names, a release PR its merge ref"
run_case release-checkout-without-the-pinned-ref fail release_checkout_without_the_pinned_ref \
  "release-gate.yml has a checkout that does not pin ref:"
run_case release-push-cancels-a-run-in-progress fail release_push_cancels_a_run_in_progress \
  "only a superseded release-PR run is cancelled; any other run in progress always finishes"
run_case release-runs-share-no-concurrency-group fail release_runs_share_no_concurrency_group \
  "release-gate.yml is missing required gate pattern: one concurrency group per event and ref"
run_case fail-fast-cells fail enable_fail_fast \
  "determinism-matrix reports every failing cell (fail-fast: false)"
run_case reinstalled-qemu fail reinstall_qemu \
  "pr-gate.yml mentions emulation or a cross-compiled aarch64 target"
run_case release-cross-target fail reinstall_release_cross_target \
  "release-gate.yml mentions emulation or a cross-compiled aarch64 target"
run_case detached-determinism-fan-in fail detach_fan_in \
  "job determinism-compare does not need determinism-matrix"
run_case omitted-strict-fan-in-need fail omit_strict_fan_in_need \
  "pr-gate.yml CI OK needs does not match the workflow's jobs"
run_case target-bound-difference-unchecked fail stop_requiring_target_bound_difference \
  "require target-bound state bytes to differ across architectures"
run_case own-architecture-restore fail restore_own_architecture_snapshot \
  "the restoring architecture differs from the snapshot architecture"
run_case unrun-matrix-comparison fail skip_ignored_matrix_comparison \
  "the eight-capture comparison hard-fails when its test is absent"
run_case missing-receipt-candidate fail drop_receipt_candidate_requirement \
  "a green comparison writes the candidate receipt-log record"
run_case missing-release-state-vector fail remove_release_state_vector \
  "release-gate.yml job determinism-matrix is missing required gate pattern: emit the release portable state vector in every determinism cell"
run_case conditional-ci-ok fail conditional_ci_ok \
  "pr-gate.yml CI OK aggregate must report on every run"
run_case blind-release-ci-ok fail blind_release_ci_ok \
  "Release OK aggregate inspects every needed result"
run_case omitted-ci-ok-need fail omit_ci_ok_need \
  "pr-gate.yml CI OK needs does not match the workflow's jobs"
run_case omitted-release-ci-ok-need fail omit_release_ci_ok_need \
  "release-gate.yml Release OK needs does not match the workflow's jobs"
run_case conditional-gating-job fail conditional_gating_job \
  "pr-gate.yml job gate-fixtures has a job-level if: that is not a lane filter"
run_case conditional-release-job fail conditional_release_job \
  "release-gate.yml gating job has a job-level if: that Release OK would read as failure: unused-deps"
run_case deleted-ci-ok-result-check fail delete_ci_ok_result_check \
  "CI OK runs the lane-aware result check"
run_case success-only-result-check fail restore_success_only_result_check \
  "CI OK runs the lane-aware result check"
run_case missing-changes-core-output fail drop_changes_core_output \
  "changes job exports the core lane output"
run_case missing-changes-classifier fail drop_changes_classifier \
  "changes job classifies the changed paths into its outputs"
run_case shallow-changes-checkout fail shallow_changes_checkout \
  "changes job fetches the merge commit and its base parent"
run_case rename-blind-changes-diff fail rename_blind_diff \
  "renames as delete plus add"
run_case unlisted-lane-job fail unlisted_lane_job \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case lane-map-wrong-lane fail lane_map_names_wrong_lane \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case determinism-on-leverage-lane fail determinism_on_leverage_lane \
  "job determinism-matrix runs on lane leverage, not core"
run_case docs-made-optional fail docs_made_optional \
  "job docs runs on lane core, not always"
run_case lane-filter-without-changes-need fail lane_filter_without_changes_need \
  "job clippy does not need changes"
run_case lane-filter-on-docs-only-output fail lane_filter_on_docs_only_output \
  "job leverage-lane has a job-level if: that is not a lane filter"
run_case negated-lane-filter fail negated_lane_filter \
  "job build has a job-level if: that is not a lane filter"
run_case lane-filter-on-gate-scripts-output fail lane_filter_on_gate_scripts_output \
  "job facade-contract has a job-level if: that is not a lane filter: needs.changes.outputs.gate_scripts == 'true'"
run_case removed-leverage-lane fail removed_lane_job \
  "is missing the leverage-lane job"
run_case section-wrong-lane fail section_wrong_lane "job docs-section runs on lane core, not section"
run_case section-out-of-ci-ok fail section_out_of_ci_ok "CI OK needs does not match the workflow's jobs"
run_case section-out-of-lane-map fail section_out_of_lane_map \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case section-output-removed fail section_output_removed "changes job exports the section lane output"
run_case section-removed fail section_removed "is missing the docs-section job"
run_case section-at-a-branch fail section_at_a_branch "uses an action not pinned to a full commit SHA"
run_case section-at-a-short-commit fail section_at_a_short_commit "uses an action not pinned to a full commit SHA"
run_case section-at-another-commit fail section_at_another_commit "must run the pinned docs-section job"
run_case section-moved-in-both pass section_moved_in_both
run_case section-with-secrets fail section_with_secrets "must run the pinned docs-section job"
run_case section-with-write fail section_with_write "must run the pinned docs-section job"
run_case section-at-the-pin fail section_at_the_pin "must run the pinned docs-section job"
run_case section-on-pull-request-target fail section_on_pull_request_target \
  "runs on pull_request_target or workflow_run"
run_case section-optional-nightly fail section_optional_nightly \
  "gating job has a job-level if: that Release OK would read as failure: docs-section"
run_case section-out-of-release-gate fail section_out_of_release_gate "does not hold exactly its pinned job set"
run_case section-without-the-ref fail section_without_the_ref "must run the pinned docs-section job"
run_case section-at-the-default-branch fail section_at_the_default_branch "must run the pinned docs-section job"
run_case section-ref-from-env fail section_ref_from_env "must run the pinned docs-section job"
run_case section-with-a-ref-per-pull-request fail section_with_a_ref_per_pull_request \
  "must run the pinned docs-section job"
run_case workflow-write fail workflow_write "must grant only contents: read"
run_case readme-job-out-of-lane-map fail readme_job_out_of_lane_map \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case readme-job-on-core-lane fail readme_job_on_core_lane \
  "job facade-contract runs on lane core, not readme"
run_case readme-job-made-always-on fail readme_job_made_always_on \
  "job facade-contract runs on lane always, not readme"
run_case determinism-on-readme-lane fail determinism_on_readme_lane \
  "job determinism-matrix runs on lane readme, not core"
run_case missing-changes-readme-output fail drop_changes_readme_output \
  "changes job exports the readme lane output"
run_case readme-byte-pin-dropped fail drop_readme_byte_pin \
  "pr-gate.yml job facade-contract is missing required gate pattern: run the README Quickstart byte-pin on the README lane"
run_case readme-byte-pin-passes-on-zero-tests fail readme_byte_pin_passes_on_zero_tests \
  "pr-gate.yml job facade-contract is missing required gate pattern: run the README Quickstart byte-pin on the README lane"
run_case readme-job-without-nextest fail readme_job_without_nextest \
  "pr-gate.yml job facade-contract is missing required gate pattern: pinned cargo-nextest install for the README Quickstart byte-pin"
run_case readme-job-without-report-check fail readme_job_without_report_check \
  "pr-gate.yml job facade-contract is missing required gate pattern: the README lane refuses an absent or empty nextest report"
run_case quickstart-execution-dropped fail drop_quickstart_execution \
  "pr-gate.yml job facade-contract is missing required gate pattern: execute the Quickstart"
run_case leverage-crate-without-lints fail leverage_crate_without_lints \
  "leverage/oce-host/Cargo.toml is missing [lints] workspace = true"
run_case leverage-crate-without-forbid fail leverage_crate_without_forbid \
  "leverage/oce-host/src/lib.rs line 1 must be #![forbid(unsafe_code)]"
run_case compliant-leverage-crate pass compliant_leverage_crate
run_case restored-development-push-trigger fail restore_development_push_trigger \
  "pr-gate.yml has a push trigger; the per-PR gate must not re-run on merges into development"
run_case unfiltered-push-trigger fail unfiltered_push_trigger \
  "pr-gate.yml has a push trigger"
run_case flow-list-push-trigger fail flow_list_push_trigger \
  "pr-gate.yml has a push trigger"
run_case missing-pull-request-trigger fail remove_pull_request_trigger \
  "pr-gate.yml is missing its pull_request trigger"
run_case four-space-push-trigger fail four_space_push_trigger \
  "pr-gate.yml has a push trigger"
run_case four-space-pull-request-trigger pass four_space_pull_request_trigger
run_case block-list-push-trigger fail block_list_push_trigger \
  "pr-gate.yml has a push trigger"
run_case flow-map-push-trigger fail flow_map_push_trigger \
  "pr-gate.yml has a push trigger"
run_case flow-map-pull-request-trigger pass flow_map_pull_request_trigger
run_case hardcoded-strict-cell fail hardcode_strict_cell_architecture \
  "native strict-bit cell for the matrix architecture and codegen"
run_case missing-nextest-report-cleanup fail remove_nextest_report_cleanup \
  "clear cached nextest JUnit reports"
run_case missing-nextest-report-requirements fail remove_nextest_report_requirements \
  "pr-gate.yml job determinism-matrix is missing required gate pattern: refuse an absent or empty nextest determinism report"
run_case missing-release-nextest-report-requirements fail remove_release_nextest_report_requirements \
  "release-gate.yml job test-suite is missing required gate pattern: release gate refuses an absent or empty nextest report"
run_case release-full-suite-debug-run-dropped fail release_full_suite_debug_run_dropped \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell runs the script's slice command on its own slice"
run_case release-gate-slice-dropped fail release_gate_slice_dropped \
  "release-gate.yml job test-suite does not run exactly the three slices of the workspace suite"
run_case release-gate-slice-cells-fail-fast fail release_gate_slice_cells_fail_fast \
  "release-gate.yml job test-suite does not run exactly the three slices of the workspace suite"
run_case release-gate-slice-cell-added-by-include fail release_gate_slice_cell_added_by_include \
  "release-gate.yml job test-suite does not run exactly the three slices of the workspace suite"
run_case release-gate-slice-hardcoded fail release_gate_slice_hardcoded \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell runs the script's slice command on its own slice"
run_case release-gate-slice-of-two fail release_gate_slice_of_two \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell runs the script's slice command on its own slice"
run_case release-gate-slice-env-with-another-key fail release_gate_slice_env_with_another_key \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell runs the script's slice command on its own slice"
run_case release-gate-slice-coverage-check-dropped fail release_gate_slice_coverage_check_dropped \
  "release-gate.yml job test-suite is missing required gate pattern: every test of the workspace suite in exactly one slice"
run_case release-gate-slice-coverage-check-after-the-slice fail release_gate_slice_coverage_check_after_the_slice \
  "release-gate.yml job test-suite is missing required gate pattern: the slice coverage check runs before the slice"
run_case release-gate-every-slice-saves-the-cache fail release_gate_every_slice_saves_the_cache \
  "release-gate.yml job test-suite is missing required gate pattern: only the first slice saves the shared rust-cache entry"
run_case pr-gate-without-the-slice-controls fail pr_gate_without_the_slice_controls \
  "pr-gate.yml job gate-fixtures is missing required gate pattern: run the workspace slice coverage controls on every PR"
run_case release-gate-slice-run-on-one-cell fail release_gate_slice_run_on_one_cell \
  "release-gate.yml job test-suite has a step-level if:; every slice cell must run every step"
run_case release-gate-slice-report-on-one-cell fail release_gate_slice_report_on_one_cell \
  "release-gate.yml job test-suite has a step-level if:; every slice cell must run every step"
run_case release-gate-slice-cell-without-a-timeout fail release_gate_slice_cell_without_a_timeout \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell stops at 60 minutes"
run_case release-gate-slice-cell-timeout-raised fail release_gate_slice_cell_timeout_raised \
  "release-gate.yml job test-suite is missing required gate pattern: each slice cell stops at 60 minutes"
run_case delegation-set-in-a-yaml-workflow fail delegation_set_in_a_yaml_workflow \
  "the workflows set OCE_GATE_DELEGATE_TO on 2 lines; only release-gate.yml's gate job may, once, on its script step"
run_case gate-script-slice-left-to-another-job fail gate_script_slice_left_to_another_job \
  "gate.sh full block does not open with exactly the workspace suite"
run_case gate-script-another-step-left fail gate_script_another_step_left \
  "gate.sh does not leave exactly the pinned steps to release-gate.yml's jobs (delegable_step)"
run_case gate-script-delegable-step-behind-a-condition fail gate_script_delegable_step_behind_a_condition \
  "gate.sh does not leave exactly the pinned steps to release-gate.yml's jobs (delegable_step)"
run_case gate-script-left-subset-narrowed fail gate_script_left_subset_narrowed \
  "gate.sh does not leave exactly the pinned steps to release-gate.yml's jobs (delegable_step)"
run_case release-gate-cell-without-the-left-subset fail release_gate_cell_without_the_left_subset \
  "release-gate.yml job determinism-matrix is missing required gate pattern: debug determinism subset with hard-fail-on-zero-tests"
run_case delegation-set-in-pr-gate fail delegation_set_in_pr_gate \
  "the workflows set OCE_GATE_DELEGATE_TO on 2 lines; only release-gate.yml's gate job may, once, on its script step"
run_case delegation-named-in-a-pr-gate-comment pass delegation_named_in_a_pr_gate_comment
run_case delegation-not-set fail delegation_not_set \
  "the workflows set OCE_GATE_DELEGATE_TO on 0 lines; only release-gate.yml's gate job may, once, on its script step"
run_case delegation-set-on-the-job fail delegation_set_on_the_job \
  "release-gate.yml job gate is missing required gate pattern: the gate job alone leaves the delegable steps to this workflow's jobs"
run_case stale-nextest-pin fail downgrade_nextest_pin \
  "pinned cargo-nextest 0.9.143 install"
run_case tag-referenced-action fail unpin_action \
  "uses an action not pinned to a full commit SHA"
run_case missing-store-crate-suite fail remove_crate_suite \
  "run the oce-graph, oce-validate, oce-model, oce-cxf and oce-store suites per PR"
run_case crate-suite-allows-zero-tests fail allow_zero_crate_suite_tests \
  "run the oce-graph, oce-validate, oce-model, oce-cxf and oce-store suites per PR and hard-fail on zero tests"
run_case missing-docs-link-check fail remove_docs_link_check \
  "check staged internal links and anchors"
run_case missing-staged-authority fail remove_staged_authority "run the staged authority literal suite"
run_case development-render fail render_development "without legacy rendering"
run_case missing-pages-guard fail remove_pages_guard "restrict the legacy build to main publication"
run_case missing-pages-dispatch fail remove_pages_dispatch "does not run on exactly the events: pull_request push workflow_dispatch"
run_case missing-pages-push fail remove_pages_push "does not run on exactly the events: pull_request push workflow_dispatch"
run_case missing-pages-main fail remove_pages_main "push trigger does not name branches [development, main]"
run_case wrong-pages-pr fail retarget_pages_pr "pull_request trigger does not name branches [development]"
run_case missing-pages-pr-path fail remove_pages_pr_path "pull_request must retain the Pages paths"
run_case missing-pages-push-path fail remove_pages_push_path "push must retain the Pages paths"
run_case missing-book-render fail remove_book_render "must run the pinned docs-book job"
run_case book-job-skipped-at-night fail book_job_skipped_at_night \
  "release-gate.yml gating job has a job-level if: that Release OK would read as failure: docs-book"
run_case book-step-skipped-at-night fail book_step_skipped_at_night "must run the pinned docs-book job"
run_case removed-docs-book fail remove_docs_book "does not hold exactly its pinned job set"
run_case missing-docs-checker-contracts fail remove_docs_checker_contracts \
  "run the documentation checker contracts"
run_case mdbook-cache-restore-keys fail mdbook_cache_restore_keys \
  "sets restore-keys on the mdBook cache"
run_case mdbook-cache-after-install fail mdbook_cache_after_install \
  "must restore the mdBook cache before the install step"
run_case missing-mdbook-cache fail remove_mdbook_cache \
  "restores the verified mdBook binary through a SHA-pinned actions/cache"
run_case empty-crate-dir-only fail empty_crate_dir_only \
  "no crate Cargo.toml files found under"
run_case missing-crate-lib-files fail remove_crate_lib_files \
  "no crate src/lib.rs files found under"
run_case missing-crates-dir fail remove_crates_dir \
  "crates directory is missing"

run_case job-continue-on-error fail job_continue_on_error \
  "contains a refused gate pattern: continue-on-error"
run_case step-continue-on-error fail step_continue_on_error \
  "contains a refused gate pattern: continue-on-error"
run_case release-job-continue-on-error fail release_job_continue_on_error \
  "release-gate.yml contains a refused gate pattern: continue-on-error"
run_case release-step-continue-on-error fail release_step_continue_on_error \
  "release-gate.yml contains a refused gate pattern: continue-on-error"
run_case missing-registry-reader fail missing_registry_reader 'build the registry reader before replay'
run_case missing-canary-controls fail missing_canary_controls 'run offline library canary fixtures'
run_case missing-release-result-check fail missing_release_result_check 'run the release result check'
run_case release-write-access fail release_write_access 'must confine issue write'
run_case other-job-writes-issues fail other_job_writes_issues 'must confine issue write'
run_case token-outside-publish fail token_outside_publish 'must confine issue write'
run_case publish-before-replay fail publish_before_replay 'replay before publishing'
run_case unpinned-canary-checkout fail unpinned_canary_checkout 'has a checkout that does not pin ref:'
run_case release-canary-on-push fail release_canary_on_push \
  'library canary runs only on schedule and dispatch'
run_case release-step-condition-on-event fail release_step_condition_on_event \
  "unused-deps: github.event_name != 'push'"
run_case step-condition-on-lane-output fail step_condition_on_lane_output \
  "gate-fixtures: needs.changes.outputs.core == 'true'"
run_case step-condition-false fail step_condition_false \
  "has a step-level if: other than a matrix selector or !cancelled()"
run_case step-condition-on-event fail step_condition_on_event \
  "clippy: \${{ github.event_name != 'pull_request' }}"
run_case step-condition-always fail step_condition_always \
  "strict-bit-compare: always()"
run_case matrix-selector-widened-by-or fail matrix_selector_widened_by_or \
  "determinism-matrix: matrix.codegen == 'debug' || github.event_name == 'schedule'"
run_case macos-on-intel-runner fail macos_on_intel_runner \
  "the macOS portable-snapshot cell runs on macos-15"
run_case macos-on-leverage-lane fail macos_on_leverage_lane \
  "job portable-snapshot-macos runs on lane leverage, not core"
run_case macos-out-of-ci-ok fail macos_out_of_ci_ok \
  "pr-gate.yml CI OK needs does not match the workflow's jobs"
run_case compare-without-macos-cell fail compare_without_macos_cell \
  "job portable-snapshot-compare does not need portable-snapshot-macos"
run_case macos-target-bound-difference-unchecked fail macos_target_bound_difference_unchecked \
  "require the macOS target-bound state bytes to differ from Linux"
run_case macos-portable-comparison-dropped fail macos_portable_comparison_dropped \
  "compare the macOS portable state bytes with Linux x86_64"
run_case windows-strict-exclusion-dropped fail windows_strict_exclusion_dropped \
  "the Windows cell excludes exactly the strict-bit binaries"
run_case windows-excludes-whole-conformance-crate fail windows_excludes_whole_conformance_crate \
  "the Windows cell excludes exactly the strict-bit binaries"
run_case windows-on-linux-runner fail windows_on_linux_runner \
  "the Windows cell runs on windows-latest"
run_case windows-build-dropped fail windows_build_dropped \
  "the Windows cell builds the workspace"
run_case windows-uses-shared-profile fail windows_uses_shared_profile \
  "the Windows cell runs the workspace suite with ci-windows and hard-fail-on-zero-tests"
run_case windows-clears-shared-report fail windows_clears_shared_report \
  "the Windows cell clears its report before running the suite"
run_case windows-report-cleared-after-suite fail windows_report_cleared_after_suite \
  "the Windows cell clears its report before running the suite"
run_case windows-report-checked-before-suite fail windows_report_checked_before_suite \
  "the Windows cell requires its report after running the suite"
run_case windows-clears-report-with-suffix fail windows_clears_report_with_suffix \
  "the Windows cell clears its report before running the suite"
run_case windows-report-requirement-dropped fail windows_report_requirement_dropped \
  "the Windows cell refuses an absent or empty nextest report"
run_case windows-out-of-release-ci-ok fail windows_out_of_release_ci_ok \
  "release-gate.yml Release OK needs does not match the workflow's jobs"
run_case windows-cell-removed fail windows_cell_removed \
  "release-gate.yml does not hold exactly its pinned job set"
run_case no-std-check-script-dropped fail no_std_check_script_dropped \
  "build, lint and graph-scan the core four and oce-cadence without std on every target"
run_case no-std-controls-dropped fail no_std_controls_dropped \
  "prove the no_std check fails on std"
run_case no-std-riscv-target-dropped fail no_std_riscv_target_dropped \
  "install the no_std targets"
run_case no-std-targets-after-the-check fail no_std_targets_after_the_check \
  "the bare-metal cell installs its targets before building for them"
run_case firmware-link-check-dropped fail firmware_link_check_dropped \
  "build the firmware image for each bare-metal target within its size budget"
run_case firmware-size-controls-dropped fail firmware_size_controls_dropped \
  "run the firmware size-check controls"
run_case firmware-host-run-dropped fail firmware_host_run_dropped \
  "run the firmware image on the host against every golden"
run_case qemu-workflow-missing fail qemu_workflow_missing \
  "required gate file is missing or empty"
run_case qemu-on-pull-request fail qemu_on_pull_request \
  "the emulation run is nightly and non-gating"
run_case qemu-on-push-one-line fail qemu_on_push_one_line \
  "the emulation run is nightly and non-gating"
run_case qemu-without-schedule fail qemu_without_schedule \
  "scheduled emulation run"
run_case qemu-unpinned-action fail qemu_unpinned_action \
  "uses an action not pinned to a full commit SHA"
run_case qemu-without-the-script fail qemu_without_the_script \
  "the emulation run executes emulate-firmware.sh"
run_case compliant-firmware-member pass compliant_firmware_member
run_case firmware-member-without-lints fail firmware_member_without_lints \
  "is missing [lints] workspace = true"
run_case firmware-lib-without-forbid fail firmware_lib_without_forbid \
  "line 1 must be #![forbid(unsafe_code)]"
run_case firmware-bin-without-forbid fail firmware_bin_without_forbid \
  "must carry #![forbid(unsafe_code)]"
run_case no-std-build-on-core-lane fail no_std_build_on_core_lane \
  "job no-std-build runs on lane core, not cadence"
run_case no-std-build-on-leverage-lane fail no_std_build_on_leverage_lane \
  "job no-std-build runs on lane leverage, not cadence"
run_case determinism-on-cadence-lane fail determinism_on_cadence_lane \
  "job determinism-matrix runs on lane cadence, not core"
run_case missing-changes-cadence-output fail drop_changes_cadence_output \
  "changes job exports the cadence lane output"
run_case cadence-golden-dropped-from-both-files fail cadence_golden_dropped_from_both_files \
  "must run oce-cadence's bit golden once in the debug determinism cells"
run_case cadence-release-golden-dropped-per-pr fail cadence_release_golden_dropped_per_pr \
  "pr-gate.yml must run oce-cadence's bit golden once in the release determinism cells"
run_case cadence-release-golden-on-the-debug-selector-in-both-files fail \
  cadence_release_golden_on_the_debug_selector_in_both_files \
  "must run oce-cadence's bit golden once in the release determinism cells, under if: matrix.codegen == 'release'"
run_case cadence-golden-on-zero-tests-in-both-files fail cadence_golden_on_zero_tests_in_both_files \
  "must run oce-cadence's bit golden once in the debug determinism cells"
run_case cadence-golden-failure-masked-in-both-files fail cadence_golden_failure_masked_in_both_files \
  "must run oce-cadence's bit golden once in the release determinism cells"
run_case cadence-golden-after-the-subset-in-both-files fail cadence_golden_after_the_subset_in_both_files \
  "run oce-cadence's debug bit golden before the debug subset"
run_case cadence-golden-dropped-from-macos fail cadence_golden_dropped_from_macos \
  "the macOS cell runs oce-cadence's bit golden with hard-fail-on-zero-tests"
run_case gate-script-without-the-cadence-golden fail gate_script_without_the_cadence_golden \
  "does not leave exactly the pinned steps to release-gate.yml's jobs"
run_case gate-script-cadence-golden-as-a-plain-step fail gate_script_cadence_golden_as_a_plain_step \
  "does not leave exactly the pinned steps to release-gate.yml's jobs"
run_case no-std-build-out-of-lane-map fail no_std_build_out_of_lane_map \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case no-std-build-out-of-ci-ok fail no_std_build_out_of_ci_ok \
  "pr-gate.yml CI OK needs does not match the workflow's jobs"
run_case release-gate-without-no-std-targets fail release_gate_without_no_std_targets \
  "the executed full gate script has the no_std targets it builds for"
run_case release-gate-installs-targets-after-the-script fail release_gate_installs_targets_after_the_script \
  "the executed full gate script has the no_std targets it builds for"
run_case missing-reservation-witness fail drop_reservation_witness "require the isolated reservation witness"
run_case missing-release-reservation fail drop_release_reservation "must run reservation --release"
run_case misrouted-release-replay fail misroute_release_replay "must run replay --release"
run_case missing-inventory-controls fail drop_inventory_controls "require the inventory controls"
run_case missing-local-release-reservation fail drop_local_release_reservation "must run the release reservation witness"
run_case missing-local-release-replay fail drop_local_release_replay "must run the release replay witness"
run_case missing-replay-witness fail drop_replay_witness "require the replay witness"
run_case unflagged-blob-archive fail unflagged_blob_archive "debug blob round trip for the fan-in"
run_case round-trip-recording-dropped fail round_trip_recording_dropped \
  "record the debug blob round trip in every determinism cell"
run_case round-trip-recordings-not-compared fail round_trip_recordings_not_compared \
  "compare the determinism-x86_64-debug and determinism-aarch64-debug round-trip recordings"
run_case fan-in-old-recording-count fail fan_in_uses_old_recording_count \
  "require 47 blob/trace pairs in each recording before comparing cells"
run_case wasm-old-recording-count fail wasm_replays_old_recording_count \
  "require 47 blob/trace pairs in the recording before Wasm replay"
run_case arm64-replay-dropped fail arm64_replay_dropped \
  "replay the x86_64 debug round-trip recording on each architecture"
run_case vacuous-arm64-replay fail vacuous_arm64_replay \
  "the round-trip replay hard-fails when its suite is absent"
run_case wasm-leg-on-the-browser-target fail wasm_leg_on_the_browser_target \
  "the wasm32 leg runs the round trip on wasm32-wasip1 with hard-fail-on-zero-tests"
run_case wasm-leg-without-wasmtime fail wasm_leg_without_wasmtime \
  "the wasm32 leg installs the checksum-pinned wasmtime"
run_case wasm-leg-without-the-recording fail wasm_leg_without_the_recording \
  "the wasm32 leg downloads the x86_64 debug recording"
run_case wasm-leg-detached-from-the-matrix fail wasm_leg_detached_from_the_matrix \
  "job blob-round-trip-wasm does not need determinism-matrix"
run_case wasm-leg-out-of-lane-map fail wasm_leg_out_of_lane_map \
  "CI OK JOB_LANES does not match the lane-filtered jobs' if: lines"
run_case wasm-leg-out-of-ci-ok fail wasm_leg_out_of_ci_ok \
  "pr-gate.yml CI OK needs does not match the workflow's jobs"
run_case release-gate-without-wasm-runtime fail release_gate_without_wasm_runtime \
  "the executed full gate script has the wasm32-wasip1 target its round trip runs on"

OFFLINE_PREFETCH_MESSAGE='runs the oce-cxf or workspace suite, whose OpenModelica checks build tool workspaces offline'
OFFLINE_GATE_MESSAGE='the whole line, before its first oce-cxf or workspace test step'
run_case crate-tests-without-prefetch fail crate_tests_without_prefetch "$OFFLINE_PREFETCH_MESSAGE"
run_case crate-tests-prefetch-after-the-suite fail crate_tests_prefetch_after_the_suite "$OFFLINE_PREFETCH_MESSAGE"
run_case test-suite-without-prefetch fail test_suite_without_prefetch "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-without-prefetch fail release_verify_without_prefetch "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-prefetch-after-the-tests fail release_verify_prefetch_after_the_tests "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-prefetch-continues-on-error fail release_verify_prefetch_continues_on_error "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-prefetch-behind-a-condition fail release_verify_prefetch_behind_a_condition "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-prefetch-or-true fail release_verify_prefetch_or_true "$OFFLINE_PREFETCH_MESSAGE"
run_case release-verify-prefetch-in-a-comment fail release_verify_prefetch_in_a_comment "$OFFLINE_PREFETCH_MESSAGE"
run_case prefetch-in-another-job fail prefetch_in_another_job "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-long-package fail offline_suite_by_long_package "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-package-equals fail offline_suite_by_package_equals "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-joined-p fail offline_suite_by_joined_p "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-under-a-toolchain fail offline_suite_under_a_toolchain "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-bare-at-the-root fail offline_suite_bare_at_the_root "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-alias-t fail offline_suite_by_alias_t "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-nextest-r fail offline_suite_by_nextest_r "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-the-nextest-binary fail offline_suite_by_the_nextest_binary "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-by-all fail offline_suite_by_all "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-quoted fail offline_suite_quoted "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-behind-an-env-prefix fail offline_suite_behind_an_env_prefix "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-on-an-expression-runner fail offline_suite_on_an_expression_runner "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-over-a-continuation fail offline_suite_over_a_continuation "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-in-a-folded-block fail offline_suite_in_a_folded_block "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-under-the-root-directory fail offline_suite_under_the_root_directory "$OFFLINE_PREFETCH_MESSAGE"
run_case offline-suite-under-a-step-root-directory fail offline_suite_under_a_step_root_directory "$OFFLINE_PREFETCH_MESSAGE"
run_case windows-job-needs-no-prefetch pass windows_job_needs_no_prefetch
run_case archive-run-needs-no-prefetch pass archive_run_needs_no_prefetch
run_case manifest-path-needs-no-prefetch pass manifest_path_needs_no_prefetch
run_case step-directory-needs-no-prefetch pass step_directory_needs_no_prefetch
run_case prefetch-earlier-in-the-same-block pass prefetch_earlier_in_the_same_block
run_case gate-script-without-prefetch fail gate_script_without_prefetch "$OFFLINE_GATE_MESSAGE"
run_case gate-script-prefetch-after-the-oracle fail gate_script_prefetch_after_the_oracle "$OFFLINE_GATE_MESSAGE"
run_case gate-script-prefetch-or-true fail gate_script_prefetch_or_true "$OFFLINE_GATE_MESSAGE"
run_case gate-script-prefetch-in-a-comment fail gate_script_prefetch_in_a_comment "$OFFLINE_GATE_MESSAGE"


# Pipes into early-exiting readers (issue #693). The planted lines are put together here from two
# halves, so that this file, which the rule reads, holds no such pipe itself.
plant_in_fixture_script() {
  printf '%s %s\n' "$2" "$3" >> "$(dirname "$1")/scripts/ci/check-fixture.sh"
}
script_pipes_into_quiet_grep() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'grep -q two'
}
script_pipes_into_quiet_fixed_grep() {
  plant_in_fixture_script "$1" "if ! printf '%s\\n' \"\$text\" |" 'grep -Fq -- "$needle"; then exit 1; fi'
}
script_pipes_into_grep_with_quiet_apart() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'grep -F -q -- two'
}
script_pipes_into_grep_quiet_spelled_out() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'grep --quiet two'
}
script_pipes_into_quiet_egrep() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'egrep -q two'
}
script_pipes_into_head() {
  plant_in_fixture_script "$1" 'line="$(grep -n two <<< "$text" |' 'head -n 1)"'
}
script_pipes_both_streams_into_quiet_grep() {
  plant_in_fixture_script "$1" 'tool --version |&' 'grep -q two'
}
script_pipe_split_before_quiet_grep() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\"" '|'
  plant_in_fixture_script "$1" ' ' 'grep -q two'
}
script_pipe_continued_before_quiet_grep() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" '\'
  plant_in_fixture_script "$1" ' ' 'grep -q two'
}
script_pipe_leads_the_quiet_grep_line() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\"" '\'
  plant_in_fixture_script "$1" '  |' 'grep -q two'
}
nested_script_pipes_into_quiet_grep() {
  mkdir -p "$(dirname "$1")/scripts/docs/deeper"
  printf '%s %s\n' "printf '%s\\n' \"\$text\" |" 'grep -q two' > "$(dirname "$1")/scripts/docs/deeper/check.sh"
}
gate_script_pipes_into_quiet_grep() {
  printf '%s %s\n' 'if ! rustup target list --installed |' 'grep -qx wasm32-wasip1; then exit 1; fi' >> "$(dirname "$1")/gate.sh"
}
workflow_step_pipes_into_head() {
  printf '      - run: %s %s\n' 'qemu-system-arm --version |' 'head -n 1' >> "$1/qemu.yml"
}
script_directory_missing() {
  mv "$(dirname "$1")/scripts" "$(dirname "$1")/scripts-moved"
}
script_directory_without_a_script() {
  rm "$(dirname "$1")/scripts/ci/check-fixture.sh"
}
script_quiet_grep_after_an_or_list() {
  plant_in_fixture_script "$1" 'test -n "$text" ||' 'grep -q two "$0"'
}
script_pipes_into_readers_that_read_to_the_end() {
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'grep -c two'
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" "sed 's/^/  /'"
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'grep -v -- -q'
  plant_in_fixture_script "$1" "printf '%s\\n' \"\$text\" |" 'headline'
}
script_pipe_in_a_comment() {
  plant_in_fixture_script "$1" "  # printf '%s\\n' \"\$text\" |" 'grep -q two'
}
script_other_than_shell_pipes_into_quiet_grep() {
  printf '%s %s\n' "printf '%s\\n' \"\$text\" |" 'grep -q two' > "$(dirname "$1")/scripts/ci/notes.txt"
}
evidence_workflow_pipes_into_quiet_grep() {
  printf 'jobs:\n  evidence:\n    steps:\n      - run: %s %s\n' 'docker image inspect "$IMAGE" |' 'grep -Fq "$IMAGE"' \
    > "$1/openmodelica-line-evidence.yml"
  cp "$1/openmodelica-line-evidence.yml" "$1/openmodelica-reliefs-evidence.yml"
}

EARLY_READER_MESSAGE='pipes into a reader that stops before the end of its input'
run_case script-pipes-into-quiet-grep fail script_pipes_into_quiet_grep "$EARLY_READER_MESSAGE"
run_case script-pipes-into-quiet-grep-names-the-line fail script_pipes_into_quiet_grep \
  "  5: printf '%s\\n' \"\$text\" | grep"
run_case script-pipes-into-quiet-fixed-grep fail script_pipes_into_quiet_fixed_grep "$EARLY_READER_MESSAGE"
run_case script-pipes-into-grep-with-quiet-apart fail script_pipes_into_grep_with_quiet_apart "$EARLY_READER_MESSAGE"
run_case script-pipes-into-grep-quiet-spelled-out fail script_pipes_into_grep_quiet_spelled_out "$EARLY_READER_MESSAGE"
run_case script-pipes-into-quiet-egrep fail script_pipes_into_quiet_egrep "$EARLY_READER_MESSAGE"
run_case script-pipes-into-head fail script_pipes_into_head "$EARLY_READER_MESSAGE"
run_case script-pipes-both-streams-into-quiet-grep fail script_pipes_both_streams_into_quiet_grep "$EARLY_READER_MESSAGE"
run_case script-pipe-split-before-quiet-grep fail script_pipe_split_before_quiet_grep "$EARLY_READER_MESSAGE"
run_case script-pipe-continued-before-quiet-grep fail script_pipe_continued_before_quiet_grep "$EARLY_READER_MESSAGE"
run_case script-pipe-leads-the-quiet-grep-line fail script_pipe_leads_the_quiet_grep_line "$EARLY_READER_MESSAGE"
run_case nested-script-pipes-into-quiet-grep fail nested_script_pipes_into_quiet_grep \
  "scripts/docs/deeper/check.sh $EARLY_READER_MESSAGE"
run_case gate-script-pipes-into-quiet-grep fail gate_script_pipes_into_quiet_grep "gate.sh $EARLY_READER_MESSAGE"
run_case workflow-step-pipes-into-head fail workflow_step_pipes_into_head "qemu.yml $EARLY_READER_MESSAGE"
run_case script-directory-missing fail script_directory_missing \
  "read for pipes into early-exiting readers, is missing"
run_case script-directory-without-a-script fail script_directory_without_a_script \
  "to read for pipes into early-exiting readers"
run_case script-quiet-grep-after-an-or-list pass script_quiet_grep_after_an_or_list
run_case script-pipes-into-readers-that-read-to-the-end pass script_pipes_into_readers_that_read_to_the_end
run_case script-pipe-in-a-comment pass script_pipe_in_a_comment
run_case script-other-than-shell-pipes-into-quiet-grep pass script_other_than_shell_pipes_into_quiet_grep
run_case evidence-workflow-pipes-into-quiet-grep pass evidence_workflow_pipes_into_quiet_grep

pool_self_check
verdict_self_check
run_registered_cases
echo "OK: workflow gate fixtures passed."
