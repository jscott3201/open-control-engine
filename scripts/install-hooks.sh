#!/usr/bin/env bash
# One-time local setup: point git at the tracked .githooks/ directory.
# Run once per clone:  bash scripts/install-hooks.sh
#
# .githooks/ is version-controlled (unlike .git/hooks/), so the team shares the same gates.
# Mirrors the CI split:
#   pre-commit -> cargo fmt --check + file-size + no-secret                     (fast)
#   pre-push   -> clippy for Rust changes or unknown ranges + default-no-db gate
#
# Escape hatches: `git commit/push --no-verify` (once) or
# `export OCE_SKIP_HOOKS=1` (whole shell session). Empty, `0`, and `false` do not skip.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit .githooks/pre-push 2>/dev/null || true
# truthiness.sh is sourced by the hooks and deliberately remains non-executable.
chmod +x .github/scripts/*.sh 2>/dev/null || true

echo "core.hooksPath -> .githooks"
echo "  pre-commit: cargo fmt --check + file-size cap + no-secret scan"
echo "  pre-push:   clippy for Rust changes or unknown ranges + default-no-db gate"
echo "Skip once: --no-verify   |   skip session: export OCE_SKIP_HOOKS=1"
echo "Skip truthiness: empty, 0, and false do not skip; every other value skips"
