#!/usr/bin/env bash
# Same read-only build on the tested PR merge, promotion, or local HEAD.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../../website"
expected="${1:?expected checkout SHA required}"
if [[ ! "$expected" =~ ^[0-9a-f]{40}$ ]] || [ "$(git rev-parse HEAD)" != "$expected" ]; then
  echo "Preview checkout does not match $expected" >&2
  exit 1
fi
changes="$(git status --porcelain=v1 --untracked-files=all)"
if [ -n "$changes" ]; then
  echo 'Production preview requires a clean checkout before installation.' >&2
  printf '%s\n' "$changes" >&2
  exit 1
fi
export PYTHONDONTWRITEBYTECODE=1 ASTRO_TELEMETRY_DISABLED=1 CARGO_TERM_COLOR=never
start=$SECONDS
node --version
npm --version
npm ci --no-fund --no-audit
# Use only the CLI and Chromium revision from the lock, never an npx fallback.
options=()
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  options+=(--with-deps)
fi
node_modules/.bin/playwright install ${options[@]+"${options[@]}"} chromium
installed=$SECONDS
npm run verify
node --input-type=module - "$expected" <<'JS'
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { verifyPreview } from './rustdoc.mjs';
verifyPreview('dist');
const { build, sha256 } = JSON.parse(readFileSync('dist/preview.json', 'utf8'));
assert.equal(build.revision, process.argv[2]);
assert.equal(build.release, 'Unreleased');
assert.equal(build.surface, 'public');
console.log(`${build.release} ${build.version} ${build.revision}`, sha256);
JS
du -sk dist/api
du -sk dist
echo "Preview: install $((installed - start))s, verification $((SECONDS - installed))s, total $((SECONDS - start))s"
