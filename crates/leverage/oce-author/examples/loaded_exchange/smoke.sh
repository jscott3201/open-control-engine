#!/usr/bin/env bash
# Run from the workspace root after building the example.
set -euo pipefail
runner=${1:-target/debug/examples/loaded_exchange}
fixtures=crates/oce-cxf/tests/fixtures
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$runner" < "$fixtures/pass_through_miniature.jsonld" > "$work/first" 2> "$work/err"
test -s "$work/first" && test ! -s "$work/err" || exit 1
"$runner" < "$work/first" > "$work/second"
cmp "$work/first" "$work/second"

refusal() {
    if "$runner" > "$work/out" 2> "$work/err"; then exit 1; fi
    test ! -s "$work/out"
    printf 'loaded_exchange: %s\n' "$1" | cmp - "$work/err"
}
refusal EndpointLoss < "$fixtures/enum_deferral_miniature.jsonld"
refusal Load <<< '{'
head -c 8388609 /dev/zero | refusal Oversized
