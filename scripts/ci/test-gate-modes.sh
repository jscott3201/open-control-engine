#!/usr/bin/env bash
# The five gate modes of .agents/gate.sh nest (issues #545 and #556): docs, leverage, light, determinism,
# full, each running every step of the one before it and at least one more. The local proof rests
# on that: a row is satisfied by any heavier mode, and scripts/ci/proof-row.sh only ever names the
# lightest sufficient one.
#
# The real script is executed in each mode, in an empty directory, with every expensive child
# replaced by a stub that succeeds or fails at once (cargo, bash, python3, env, git, rustup).
# Only `step` labels are read, so this proves which
# steps a mode REACHES, not that they pass. Five mutated copies prove the check can fail: a
# `light` that runs the release-codegen steps, a `docs` that runs the compiled lanes, a `full`
# whose workspace suite is unreachable (the whole block, and the release-codegen step alone), and a
# `light` without oce-cadence's bit golden.
#
# The script is also run as release-gate.yml's gate job runs it (issue #1147), with
# OCE_GATE_DELEGATE_TO set: it must reach every step of `full` but the eight delegable ones, leave
# exactly those, and refuse the variable in any other mode, value, job or workflow, or outside
# GitHub Actions. Five more mutants prove those checks can fail.

set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

GATE=".agents/gate.sh"
MODES=(docs leverage light determinism full)
failures=0

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

python3 -B scripts/docs/test_release_book.py

cat > "$tmp/stubs.sh" <<'STUBS'
cargo() { return 0; }
bash() { return 0; }
python3() { return 0; }
env() { return 0; }
git() { return 0; }
rustup() { return 0; }
STUBS

# Exercise the real step and exit path; a printed label alone cannot prove
# the verifier received HEAD or that a failed verification blocks the gate.
mkdir -p "$tmp/preview/.agents"
cp "$GATE" "$tmp/preview/.agents/gate.sh"
cat > "$tmp/preview.sh" <<'STUBS'
git() { [ "$*" = 'rev-parse HEAD' ] && echo tested-head; }
bash() {
  [ "$*" = 'scripts/ci/verify-preview.sh tested-head' ] || return 2
  echo invoked
  return "$VERIFY_STATUS"
}
STUBS
for status in 0 1; do
  actual=0
  VERIFY_STATUS="$status" BASH_ENV="$tmp/preview.sh" command bash "$tmp/preview/.agents/gate.sh" preview \
    > "$tmp/result" 2>&1 || actual=$?
  if [ "$actual" != "$status" ] || ! grep -qx invoked "$tmp/result"; then
    echo "FAIL: preview must propagate verifier status $status"
    exit 1
  fi
done
if bash scripts/ci/verify-preview.sh 0000000000000000000000000000000000000000 > "$tmp/result" 2>&1 ||
   ! grep -q 'Preview checkout does not match' "$tmp/result"; then
  echo 'FAIL: preview must reject a different checkout before installing dependencies'
  exit 1
fi

# Reach the real verifier without network, a browser or Node. A stale dist
# must never turn a failed install, browser setup or verification into success.
mkdir -p "$tmp/preview/scripts/ci" "$tmp/preview/website/node_modules/.bin"
cp scripts/ci/verify-preview.sh "$tmp/preview/scripts/ci/"
cat > "$tmp/preview/website/node_modules/.bin/playwright" <<'STUB'
#!/bin/sh
echo "$*"
test "$FAIL_AT" != browser
STUB
chmod +x "$tmp/preview/website/node_modules/.bin/playwright"
git -C "$tmp/preview" init -q
git -C "$tmp/preview" add -f .agents/gate.sh scripts/ci/verify-preview.sh website/node_modules/.bin/playwright
git -C "$tmp/preview" -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm clean
head_sha="$(git -C "$tmp/preview" rev-parse HEAD)"
cat > "$tmp/tools.sh" <<'STUBS'
node() {
  if [ "$1" != --version ]; then
    echo "identity $3"
    [ "$FAIL_AT" != identity ]
  fi
}
npm() {
  [ "$CARGO_TERM_COLOR" = never ] || return 2
  echo "$*"
  [ "$FAIL_AT" != "$1" ]
}
du() { :; }
STUBS
for failure in none ci browser run identity; do
  actual=0
  CARGO_TERM_COLOR=always GITHUB_ACTIONS=true FAIL_AT="$failure" BASH_ENV="$tmp/tools.sh" \
    command bash "$tmp/preview/scripts/ci/verify-preview.sh" "$head_sha" > "$tmp/result" 2>&1 || actual=$?
  if [ "$failure" = none ]; then
    [ "$actual" = 0 ]
    grep -qx 'ci --no-fund --no-audit' "$tmp/result"
    grep -qx 'install --with-deps chromium' "$tmp/result"
    grep -qx 'run verify' "$tmp/result"
    grep -qx "identity $head_sha" "$tmp/result"
  elif [ "$actual" = 0 ]; then
    echo "FAIL: preview ignored $failure failure"
    exit 1
  fi
done

for state in untracked unstaged staged; do
  case "$state" in
    untracked) echo new > "$tmp/preview/new-input" ;;
    unstaged)
      rm "$tmp/preview/new-input"
      echo edit >> "$tmp/preview/.agents/gate.sh" ;;
    staged) git -C "$tmp/preview" add -u ;;
  esac
  if FAIL_AT=none BASH_ENV="$tmp/tools.sh" command bash "$tmp/preview/scripts/ci/verify-preview.sh" \
      "$head_sha" > "$tmp/result" 2>&1 ||
      ! grep -q 'requires a clean checkout' "$tmp/result" ||
      grep -Eq '^(ci |install |run verify)' "$tmp/result"; then
    echo "FAIL: $state inputs must stop preview before npm or browser installation"
    exit 1
  fi
done

# The steps release-gate.yml's gate job leaves to the workflow's other jobs (issue #1147): the
# coverage check and three slices of the debug workspace suite, and the determinism subset and
# oce-cadence's bit golden (issue #1270) in both codegens. Every other run reaches them as plain
# steps.
SLICE_LABELS=(
  'workspace slices: every test in exactly one of three'
  'nextest — workspace, slice 1 of 3'
  'nextest — workspace, slice 2 of 3'
  'nextest — workspace, slice 3 of 3'
)
DELEGABLE_LABELS=("${SLICE_LABELS[@]}" 'determinism subset' 'determinism subset (release codegen)'
  'oce-cadence bit golden' 'oce-cadence bit golden (release codegen)')

# labels <gate script> <mode>: the step labels that mode reaches, one per line, sorted. The run
# never delegates, whatever the caller's environment: release-gate.yml's gate job runs this file
# through the gate script, and a variable set there must not reach the runs here (the script unsets
# it once read; the empty value here holds even when it does not).
labels() {
  local script="$1" mode="$2" root="$tmp/run"
  rm -rf "$root"
  mkdir -p "$root/.agents"
  cp "$script" "$root/.agents/gate.sh"
  (cd "$root" && OCE_GATE_DELEGATE_TO='' BASH_ENV="$tmp/stubs.sh" command bash .agents/gate.sh "$mode" 2>&1 || true) \
    | sed -e $'s/\033\\[[0-9;]*m//g' -n -e 's/^── //p' | sort -u
}

has() { grep -qxF -- "$2" <<< "$1"; }

# chain_defects <gate script>: one line per way the modes fail to nest.
chain_defects() {
  local script="$1" mode previous="" previous_labels="" current missing
  local docs leverage light determinism full
  for mode in "${MODES[@]}"; do
    current="$(labels "$script" "$mode")"
    [ -n "$current" ] || echo "mode $mode reached no step"
    printf -v "$mode" '%s' "$current"
    if [ -n "$previous" ]; then
      missing="$(comm -23 <(printf '%s\n' "$previous_labels") <(printf '%s\n' "$current"))"
      [ -z "$missing" ] || echo "mode $mode does not run a step of $previous: $(tr '\n' ';' <<< "$missing")"
      [ "$current" != "$previous_labels" ] || echo "mode $mode runs nothing that $previous does not"
    fi
    previous="$mode"
    previous_labels="$current"
  done
  # Each boundary, by the step that defines it.
  for label in 'staged internal links and anchors' 'authority literals through staging' 'documentation staging without source writes'; do
    has "$docs" "$label" || echo "docs does not run $label"
  done
  ! has "$full" 'mdBook build' || echo 'routine gate renders the legacy book'
  has "$docs" 'workflow gate fixtures' || echo 'docs does not run the gate fixtures'
  for label in 'changelog fragments' 'changelog and commit pin tests' 'release notes tests'; do
    has "$docs" "$label" || echo "docs does not run $label"
  done
  ! has "$docs" 'leverage lane' || echo 'docs runs the leverage lane'
  ! has "$docs" 'README Quickstart byte-pin' || echo 'docs runs the README lane'
  has "$leverage" 'leverage lane' || echo 'leverage does not run the leverage lane'
  has "$leverage" 'replay refusal state' || echo 'leverage misses replay state'
  has "$leverage" 'state verification inventory controls' || echo 'leverage misses inventory controls'
  has "$light" 'isolated reservation state' || echo 'light misses reservation state'
  for label in 'isolated reservation state (release codegen)' 'replay refusal state (release codegen)'; do
    ! has "$light" "$label" || echo "light runs $label"
    has "$determinism" "$label" || echo "determinism misses $label"
    has "$full" "$label" || echo "full misses $label"
  done
  has "$leverage" 'README Quickstart byte-pin' || echo 'leverage does not run the README lane'
  ! has "$leverage" 'determinism subset' || echo 'leverage runs the engine lane'
  ! has "$leverage" 'clippy (default — no DB)' || echo 'leverage runs the engine lane'
  has "$light" 'determinism subset' || echo 'light does not run the determinism subset'
  has "$light" 'clippy (default — no DB)' || echo 'light does not run clippy'
  ! has "$light" 'determinism subset (release codegen)' || echo 'light runs the release-codegen determinism subset'
  ! has "$light" 'strict-bit corpus and controls (release codegen)' || echo 'light runs the release-codegen strict-bit step'
  has "$determinism" 'determinism subset (release codegen)' || echo 'determinism does not run the release-codegen determinism subset'
  # oce-cadence's bit golden goes where the subset goes (issue #1270).
  ! has "$leverage" 'oce-cadence bit golden' || echo 'leverage runs the bit golden outside the engine lane'
  has "$light" 'oce-cadence bit golden' || echo 'light does not run the oce-cadence bit golden'
  ! has "$light" 'oce-cadence bit golden (release codegen)' || echo 'light runs the release-codegen oce-cadence bit golden'
  has "$determinism" 'oce-cadence bit golden (release codegen)' || echo 'determinism does not run the release-codegen oce-cadence bit golden'
  has "$determinism" 'strict-bit corpus and controls (release codegen)' || echo 'determinism does not run the release-codegen strict-bit step'
  for label in "${SLICE_LABELS[@]}"; do
    ! has "$determinism" "$label" || echo "determinism runs $label"
    has "$full" "$label" || echo "full does not run the workspace slices: $label"
  done
  ! has "$determinism" 'nextest — workspace (release codegen)' || echo 'determinism runs the release-codegen workspace suite'
  has "$full" 'nextest — workspace (release codegen)' || echo 'full does not run the release-codegen workspace suite'
  has "$full" 'doctests' || echo 'full does not run the doctests'
  has "$full" 'blob round trip, the recording replayed on wasm32-wasip1 under wasmtime' || echo 'full does not run the blob round trip'
}

# The delegating run (issue #1147). release-gate.yml's gate job sets OCE_GATE_DELEGATE_TO on its
# script step, inside GitHub Actions, in a job named `gate` of that workflow.
GATE_JOB_ENV=(
  OCE_GATE_DELEGATE_TO=release-gate.yml
  GITHUB_ACTIONS=true
  GITHUB_JOB=gate
  GITHUB_WORKFLOW_REF=owner/repo/.github/workflows/release-gate.yml@refs/heads/branch
)

# Stubs as above, but python3 also prints what a step would see of the variable: the gate script
# unsets it once read, so no step, and no nested run of the script, inherits it.
cat "$tmp/stubs.sh" > "$tmp/delegation-stubs.sh"
cat >> "$tmp/delegation-stubs.sh" <<'STUBS'
python3() { echo "a step sees OCE_GATE_DELEGATE_TO=${OCE_GATE_DELEGATE_TO-unset}"; return 0; }
STUBS

# delegated_run <gate script> <mode> [NAME=value...]: runs the script in that mode with exactly the
# CI variables given (the caller's own dropped) and every child stubbed. Prints the exit status on
# the first line, then the output with its colour codes removed.
delegated_run() {
  local script="$1" mode="$2" root="$tmp/delegated" status=0
  shift 2
  rm -rf "$root"
  mkdir -p "$root/.agents"
  cp "$script" "$root/.agents/gate.sh"
  (cd "$root" && command env -u OCE_GATE_DELEGATE_TO -u GITHUB_ACTIONS -u GITHUB_JOB -u GITHUB_WORKFLOW_REF \
    "$@" BASH_ENV="$tmp/delegation-stubs.sh" bash .agents/gate.sh "$mode" > "$root/out" 2>&1 < /dev/null) ||
    status=$?
  echo "$status"
  sed $'s/\033\\[[0-9;]*m//g' "$root/out"
}

# delegation_defects <gate script>: one line per way a delegating run, or a refusal, is wrong. In
# the gate job the script reaches every step of `full` but the delegable ones, leaves exactly those
# to the jobs they name, lists them in its closing report, ends as a run that delegates nothing
# ends, and passes the variable to no step; an empty value delegates nothing; set anywhere else,
# the variable stops the run, with status 2, before any step. With every child stubbed, the steps
# that are shell functions here (the blob matrix and round trip) fail in both runs alike.
delegation_defects() {
  local script="$1" full plain out status reached left expected_left name mode assignments
  local -a assigned
  full="$(labels "$script" full)"
  expected_left="$(printf '%s\n' "${DELEGABLE_LABELS[@]}" | sort -u)"
  plain="$(delegated_run "$script" full)"
  out="$(delegated_run "$script" full "${GATE_JOB_ENV[@]}")"
  status="$(head -n 1 <<< "$out")"
  [ "$status" = "$(head -n 1 <<< "$plain")" ] ||
    echo "the delegating run exited $status, a run that delegates nothing $(head -n 1 <<< "$plain")"
  [ "$(grep -A 99 '^GATE FAILED' <<< "$out")" = "$(grep -A 99 '^GATE FAILED' <<< "$plain")" ] ||
    echo 'the delegating run does not fail the steps a run that delegates nothing fails'
  reached="$(sed -n 's/^── //p' <<< "$out" | sort -u)"
  left="$(sed -n 's/^⇢ \(.*\) — left to release-gate\.yml job [a-z-]*$/\1/p' <<< "$out" | sort -u)"
  [ "$left" = "$expected_left" ] ||
    echo "the delegating run does not leave exactly the delegable steps: $(tr '\n' ';' <<< "$left")"
  [ "$reached" = "$(comm -23 <(printf '%s\n' "$full") <(printf '%s\n' "$expected_left"))" ] ||
    echo "the delegating run does not reach every other step of full: $(comm -3 <(printf '%s\n' "$full") <(printf '%s\n' "$reached") | tr '\n\t' '; ')"
  grep -qxF "  · this run: \`full\` in release-gate.yml's gate job, which left ${#DELEGABLE_LABELS[@]} step(s) to" <<< "$out" ||
    echo 'the delegating run does not count the steps it left in its closing report'
  [ "$(grep -c '^      .*: job \(test-suite\|determinism-matrix\)$' <<< "$out")" = "${#DELEGABLE_LABELS[@]}" ] ||
    echo 'the delegating run does not list the steps it left in its closing report'
  grep -q 'a step sees OCE_GATE_DELEGATE_TO=unset' <<< "$out" || echo 'the delegating run reached no python3 step'
  ! grep -q 'a step sees OCE_GATE_DELEGATE_TO=release-gate\.yml' <<< "$out" ||
    echo 'the delegating run passes OCE_GATE_DELEGATE_TO to its steps'
  out="$(delegated_run "$script" full OCE_GATE_DELEGATE_TO= "${GATE_JOB_ENV[@]:1}")"
  [ "$(sed -n 's/^── //p' <<< "$out" | sort -u)" = "$full" ] || echo 'an empty OCE_GATE_DELEGATE_TO delegates'
  while IFS='|' read -r name mode assignments; do
    read -r -a assigned <<< "$assignments"
    out="$(delegated_run "$script" "$mode" "${assigned[@]}")"
    status="$(head -n 1 <<< "$out")"
    if [ "$status" != 2 ] || grep -q '^── ' <<< "$out" || ! grep -q '^refused: OCE_GATE_DELEGATE_TO=' <<< "$out"; then
      echo "delegation is not refused ($name): status $status"
    fi
  done <<'EOF'
another mode|light|OCE_GATE_DELEGATE_TO=release-gate.yml GITHUB_ACTIONS=true GITHUB_JOB=gate GITHUB_WORKFLOW_REF=o/r/.github/workflows/release-gate.yml@refs/heads/b
another value|full|OCE_GATE_DELEGATE_TO=pr-gate.yml GITHUB_ACTIONS=true GITHUB_JOB=gate GITHUB_WORKFLOW_REF=o/r/.github/workflows/release-gate.yml@refs/heads/b
outside GitHub Actions|full|OCE_GATE_DELEGATE_TO=release-gate.yml GITHUB_JOB=gate GITHUB_WORKFLOW_REF=o/r/.github/workflows/release-gate.yml@refs/heads/b
another job|full|OCE_GATE_DELEGATE_TO=release-gate.yml GITHUB_ACTIONS=true GITHUB_JOB=test-suite GITHUB_WORKFLOW_REF=o/r/.github/workflows/release-gate.yml@refs/heads/b
another workflow|full|OCE_GATE_DELEGATE_TO=release-gate.yml GITHUB_ACTIONS=true GITHUB_JOB=gate GITHUB_WORKFLOW_REF=o/r/.github/workflows/pr-gate.yml@refs/heads/b
EOF
}

defects="$(chain_defects "$GATE"; delegation_defects "$GATE")"
if [ -n "$defects" ]; then
  while IFS= read -r defect; do
    echo "FAIL: $GATE: $defect"
    failures=$((failures + 1))
  done <<< "$defects"
fi

# mutant <name> <expected defect> <sed expression> [defect function]: the mutated script must show
# that defect, by chain_defects unless another function is named.
mutant() {
  local name="$1" expected="$2" expression="$3" checker="${4:-chain_defects}" found
  sed "$expression" "$GATE" > "$tmp/mutant.sh"
  if cmp -s "$GATE" "$tmp/mutant.sh"; then
    echo "FAIL: mutant '$name' did not change the gate script; its pattern is stale"
    failures=$((failures + 1))
    return
  fi
  found="$("$checker" "$tmp/mutant.sh")"
  if ! grep -qF -- "$expected" <<< "$found"; then
    echo "FAIL: mutant '$name' was not caught (expected: $expected)"
    printf '%s\n' "$found" | sed 's/^/  /'
    failures=$((failures + 1))
  fi
}

mutant light-runs-release-codegen 'light runs the release-codegen determinism subset' \
  's/^release_codegen() { .*$/release_codegen() { engine_lane; }/'
mutant docs-runs-compiled-lanes 'docs runs the leverage lane' \
  's/^compiled_lanes() { .*$/compiled_lanes() { true; }/'
mutant full-workspace-suite-unreachable 'full does not run the release-codegen workspace suite' \
  's/^if \[ "\$MODE" = full \]; then$/if [ "$MODE" = full ] \&\& false; then/'

mutant full-release-suite-short-circuited 'full does not run the release-codegen workspace suite' \
  "s/^  step 'nextest — workspace (release codegen)' /  false \&\& step 'nextest — workspace (release codegen)' /"

# The delegation (issue #1147): a delegable step that is always left, a slice that is never run,
# the variable passed on to the steps, and two refusals dropped.
mutant delegable-step-always-left 'full does not run the workspace slices' \
  's/^  if \[ -n "\$DELEGATE_TO" \]; then$/  if true; then/'
mutant slice-short-circuited 'full does not run the workspace slices: nextest — workspace, slice 2 of 3' \
  "s/^  delegable_step test-suite 'nextest — workspace, slice 2 of 3' /  false \&\& delegable_step test-suite 'nextest — workspace, slice 2 of 3' /"
# The bit golden (issue #1270) dropped from the engine lane.
mutant cadence-bit-golden-short-circuited 'light does not run the oce-cadence bit golden' \
  "s/^delegable_step determinism-matrix 'oce-cadence bit golden' /false \&\& delegable_step determinism-matrix 'oce-cadence bit golden' /"
mutant delegation-variable-inherited 'the delegating run passes OCE_GATE_DELEGATE_TO to its steps' \
  '/^unset OCE_GATE_DELEGATE_TO$/d' delegation_defects
mutant delegation-in-another-mode 'delegation is not refused (another mode)' \
  's/^  if \[ "\$MODE" != full \] || /  if /' delegation_defects
mutant delegation-in-another-job 'delegation is not refused (another job)' \
  's/ || \[ "\${GITHUB_JOB:-}" != gate \]//' delegation_defects

if [ "$failures" -ne 0 ]; then
  echo "FAIL: $failures gate-mode fixture(s) failed"
  exit 1
fi
echo "OK: preview propagates failures; gate modes nest (docs, leverage, light, determinism, full); release-gate.yml's gate job alone leaves the delegable steps; and ten mutants are caught."
