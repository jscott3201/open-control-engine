#!/usr/bin/env bash
# Name the local proof a change needs before its pull request merges (issue #545).
#
#   git diff --no-renames --name-only BASE HEAD | bash scripts/ci/proof-row.sh
#
# Reads one repository-relative path per line on stdin and prints `row=<name>`, where the name is
# the `.agents/gate.sh` mode whose tail the author pastes into the pull request, and, only when the
# row leaves out a job pr-gate.yml runs for the change, a second line `also=<mode>` naming the mode
# that runs it, whose tail the author pastes as well:
#
#   docs         documentation outside Rust test lanes: `bash .agents/gate.sh docs`
#                The build of the documentation section runs separately from all rows.
#   leverage     only crates/leverage/**, documentation and the root README.md:
#                `bash .agents/gate.sh leverage`
#   light        any other change (the engine lane): `bash .agents/gate.sh`
#   full         the change is one only the workspace suite or `full` mode itself can check
#                before the merge: the vendored tree and the pin records its guards read (a pin
#                advance; oce-conformance's `conformance` binary, `clean_room` unit tests and
#                `open_modelica_nand` binary read or pin the vendored files and run in no per-PR
#                job, and neither do the doctests; the pin-guard tests themselves do run per PR),
#                or .agents/gate.sh (whose `full`-only steps no other mode executes), or one of
#                the two files only those steps exercise: .config/nextest.toml and
#                scripts/ci/install-wasmtime.sh.
#                `bash .agents/gate.sh full`.
#
#   also=nostd   with `row=leverage` alone, when a path is under crates/leverage/oce-cadence/
#                (classify-changes.sh's `cadence` output, issue #1270): pr-gate.yml runs the
#                bare-metal cell for that crate beside the leverage lane, and `leverage` mode does
#                not run it. `bash .agents/gate.sh nostd`. Every heavier row runs the cell, so it
#                is never printed beside one, and a lighter row cannot hold such a path.
#
# `determinism` is not a row (issue #556). From issue #545 it was owed by a change to what the
# release-codegen determinism subset builds, because no per-PR CI job ran that subset under
# release codegen; pr-gate.yml runs it in all four cells again, so those changes are engine-lane
# changes like any other. `bash .agents/gate.sh determinism` stays a mode, for reproducing a red
# release cell on one host, and this script never names it.
#
# The rows are ordered, and each mode runs everything the modes before it run, so a heavier run
# satisfies a lighter row. The lane boundaries are scripts/ci/classify-changes.sh's, read from its
# output and never restated here: documentation a test reads is an engine change, as is every gate
# script, workflow and tool config. Thus changelog.d/ is docs, while scripts/changelog*.py
# and scripts/release/ need light; the always-on checks exercise them even in docs mode.
#
# Not a row, because no local run can stand in for it: a change to release-gate.yml, or to
# anything else only the nightly heavy set executes, is shown green by dispatching that workflow
# on the branch and waiting for it (docs/ci-and-the-gate.md, "The local proof"). qemu.yml and
# emulate-firmware.sh are not a row either: they have a nightly workflow of their own, and
# `bash .agents/gate.sh qemu` runs it locally.
#
# FAIL-CLOSED. Empty input (a diff that could not be computed) and a path git had to quote
# (unusual bytes; no prefix can be read from it) both name the heaviest row. A classifier that
# fails, or prints anything this script does not expect, fails this script.

set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if [ "$#" -ne 0 ]; then
  echo "usage: bash scripts/ci/proof-row.sh < changed-paths" >&2
  exit 2
fi

# What only `full` checks before a merge. The first four are a pin advance: the vendored tree, the
# hash manifest and G36 provenance record beside the reference catalog, and two pin-guard source
# files. Other files write a pinned upstream commit too (test-proof-row.sh lists them all); they
# are not here because a pin advance always moves the vendored tree, which is. The last three are
# the gate script, whose `full` block runs in no lighter mode, and two files that block alone
# exercises (owner ruling of 2026-11-11, issue #555): the nextest config, for its
# `ci-release-workspace` profile, and the wasmtime installer, for its default destination.
FULL_PREFIXES=(third_party/ tools/reference-catalog/ crates/oce-cxf/tests/third_party_manifest/)
FULL_FILES=(crates/oce-blocks/src/registry/catalog_guard_support.rs .agents/gate.sh .config/nextest.toml scripts/ci/install-wasmtime.sh)

needs_full() {
  local path="$1" entry
  case "$path" in
    '"'*) return 0 ;;
  esac
  for entry in "${FULL_PREFIXES[@]}"; do
    case "$path" in
      "$entry"*) return 0 ;;
    esac
  done
  for entry in "${FULL_FILES[@]}"; do
    [ "$path" = "$entry" ] && return 0
  done
  return 1
}

paths="$(cat)"
count=0
full=false
while IFS= read -r path || [ -n "$path" ]; do
  [ -n "$path" ] || continue
  count=$((count + 1))
  if needs_full "$path"; then
    full=true
  fi
done <<< "$paths"

if [ "$count" -eq 0 ]; then
  echo "proof-row: no changed paths; naming the heaviest row" >&2
  echo 'row=full'
  exit 0
fi

lanes="$(printf '%s\n' "$paths" | bash scripts/ci/classify-changes.sh)"
lane() {
  local value
  value="$(printf '%s\n' "$lanes" | sed -n "s/^$1=//p")"
  case "$value" in
    true | false) printf '%s' "$value" ;;
    *)
      echo "proof-row: classify-changes.sh printed no true/false value for $1" >&2
      exit 1
      ;;
  esac
}
core="$(lane core)"
docs_only="$(lane docs_only)"
cadence="$(lane cadence)"

if [ "$full" = true ]; then
  echo 'row=full'
elif [ "$docs_only" = true ] && [ "$core" = false ]; then
  echo 'row=docs'
elif [ "$core" = false ]; then
  echo 'row=leverage'
  if [ "$cadence" = true ]; then
    echo 'also=nostd'
  fi
else
  echo 'row=light'
fi
