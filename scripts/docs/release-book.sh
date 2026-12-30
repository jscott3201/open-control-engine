#!/usr/bin/env bash
# Validate the legacy artifact in place. No upload or deployment from this script.
set -euo pipefail
case "${1:?expected release, pages or local}" in
  release)
    case "${GITHUB_EVENT_NAME:?}" in
      pull_request | push | workflow_dispatch | schedule) ;;
      *) exit 1 ;;
    esac ;;
  pages)
    [[ ${GITHUB_REF:?} == refs/heads/main ]]
    [[ ${GITHUB_EVENT_NAME:?} == push || $GITHUB_EVENT_NAME == workflow_dispatch ]] ;;
  local) ;;
  *) exit 2 ;;
esac
revision=$(git rev-parse HEAD)
# A scheduled run checks out `development` by name, which can be past the commit it was started for.
if [[ $1 != local && ${GITHUB_EVENT_NAME:?} != schedule ]]; then
  [[ $revision == "${GITHUB_SHA:?}" ]]
fi
export PYTHONDONTWRITEBYTECODE=1
bash scripts/docs/install-mdbook.sh target/mdbook-bin
python3 scripts/authority_claims/check.py --check
python3 scripts/docs/test_authority_literals.py --mdbook target/mdbook-bin/mdbook
python3 scripts/docs/check_integrity.py --output target/docs-book --revision "$revision"
target/mdbook-bin/mdbook build target/docs-book 2>&1 | tee target/docs-book/render.log
if grep -E 'WARN|ERROR' target/docs-book/render.log; then
  exit 1
fi
python3 scripts/docs/check_staged.py target/docs-book --rendered
python3 scripts/docs/check_links.py target/docs-book/book --site-prefix /open-control-engine/
