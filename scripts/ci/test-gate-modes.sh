#!/usr/bin/env bash
# The five gate modes of .agents/gate.sh nest (issues #545 and #556): docs, leverage, light, determinism,
# full, each running every step of the one before it and at least one more. The local proof rests
# on that: a row is satisfied by any heavier mode, and scripts/ci/proof-row.sh only ever names the
# lightest sufficient one.
#
# The real script is executed in each mode, in an empty directory, with every expensive child
# replaced by a stub that succeeds or fails at once (cargo, bash, python3, env, git, rustup).
# Only `step` labels are read, so this proves which
# steps a mode REACHES, not that they pass. Four mutated copies prove the check can fail: a
# `light` that runs the release-codegen steps, a `docs` that runs the compiled lanes, and a `full`
# whose workspace suite is unreachable (the whole block, and the release-codegen step alone).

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

# labels <gate script> <mode>: the step labels that mode reaches, one per line, sorted.
labels() {
  local script="$1" mode="$2" root="$tmp/run"
  rm -rf "$root"
  mkdir -p "$root/.agents"
  cp "$script" "$root/.agents/gate.sh"
  (cd "$root" && BASH_ENV="$tmp/stubs.sh" command bash .agents/gate.sh "$mode" 2>&1 || true) \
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
  has "$determinism" 'strict-bit corpus and controls (release codegen)' || echo 'determinism does not run the release-codegen strict-bit step'
  ! has "$determinism" 'nextest — workspace' || echo 'determinism runs the workspace suite'
  ! has "$determinism" 'nextest — workspace (release codegen)' || echo 'determinism runs the release-codegen workspace suite'
  has "$full" 'nextest — workspace' || echo 'full does not run the workspace suite'
  has "$full" 'nextest — workspace (release codegen)' || echo 'full does not run the release-codegen workspace suite'
  has "$full" 'doctests' || echo 'full does not run the doctests'
  has "$full" 'blob round trip, the recording replayed on wasm32-wasip1 under wasmtime' || echo 'full does not run the blob round trip'
}

defects="$(chain_defects "$GATE")"
if [ -n "$defects" ]; then
  while IFS= read -r defect; do
    echo "FAIL: $GATE: $defect"
    failures=$((failures + 1))
  done <<< "$defects"
fi

# mutant <name> <expected defect> <sed expression>: the mutated script must show that defect.
mutant() {
  local name="$1" expected="$2" expression="$3" found
  sed "$expression" "$GATE" > "$tmp/mutant.sh"
  if cmp -s "$GATE" "$tmp/mutant.sh"; then
    echo "FAIL: mutant '$name' did not change the gate script; its pattern is stale"
    failures=$((failures + 1))
    return
  fi
  found="$(chain_defects "$tmp/mutant.sh")"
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

if [ "$failures" -ne 0 ]; then
  echo "FAIL: $failures gate-mode fixture(s) failed"
  exit 1
fi
echo "OK: preview propagates failures; gate modes nest (docs, leverage, light, determinism, full), and four mutants are caught."
