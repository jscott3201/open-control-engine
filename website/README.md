# Open Control Engine user guide

This static Astro/Starlight preview combines the task guide with the canonical
engineering Markdown. The public book still publishes independently. Build from
a clean checkout: the preview always says **Unreleased** and links to the exact
HEAD commit. Local commits have no remote source pages until pushed.

## Build and review

Use Git, Python 3, Node 26 and npm. Run from `website/`:

```sh
npm ci
npx playwright install chromium
npm run verify
npm run preview -- --host 127.0.0.1 --port 46373
```

Open <http://127.0.0.1:46373/open-control-engine/>. `npm run dev` serves
guide edits. Use the production build for the file routes, search and recovery.
Use `heavy npm run verify` on hosts with the shared build wrapper.

`verify` runs `astro check`, `tsc --noEmit`, ESLint, the production build
and `npm test`. The test starts and stops its own local preview (port
46371), checks local destinations (including fragments in the destination
document), headings, theme selection and page width
at 320, 390, 768, 1024 and 1440 CSS pixels, and runs axe at both extremes.
It exercises search, keyboard navigation, mobile navigation, nested reload,
404 recovery and a no-script reading path. Automated checks do not replace
reading screenshots or testing with assistive technology.

To include live external HTTP checks and save screenshots outside the site,
run after building:

```sh
CHECK_EXTERNAL=1 DOCS_SCREENSHOTS=../_proof/guide heavy npm test
```

Omit `heavy` where unavailable. External checks need network access; they
check HTTP responses, not remote fragment IDs. Inspect the linked sections
when changing references.

## Refresh the guide

Update navigation in `src/guide.mjs`. Review its historical upgrade baseline
against the changelog. Independently verify its library pin, rule card and
verification procedure against the engine README's bundle revision and content ID.
These pins do not track the current engine version. `Quickstart.astro`
reads the checkout's example at build time. Keep runnable instructions
in the task pages and contracts in `docs/`. For a release, follow **Build
from source** in a clean directory and run **Test an economizer** (including
the intentional failure and recovery) and **Embed with Rust** there. Compare
each reported value, the tagged API and the scope page with the release.
The website checks do not execute Cargo. Keep `dist/`, `.astro/`, browser
captures and dependencies out of Git. Building the guide does not publish it.

## Engineering compatibility

Classify every source in `src/chapters.mjs`. Each published chapter gets its
title from its H1 and one file URL. New notes start as drafts. Archive entries
are readable from the searchable gateway but have no Pagefind body. The build
reads Markdown directly, passes only parsed repository destinations to
`scripts/docs/stage.py`, checks the README example and copies listed assets.
`assemble.mjs` converts the temporary directory routes to files before indexing.
The compatibility test crawls the resulting site, including same-origin absolute
links, and checks fragments in the destination document.

`tests/book-v0.11.0.json` freezes the #1078 appendix and deployed targets. `""`
is the project root; `other: ["chrome"]` expands to the shared legacy UI IDs,
which now land at the start of the document. No named anchors were present.
The asset list covers the full release output except the `.nojekyll` hosting
marker. Only canonical `docs/` assets ship here; archive and restore the old
renderer assets independently before cutover.

To reproduce while that book is live, stage and build its recorded release SHA
in a separate checkout with the pinned mdBook, then run from `website/`:

```sh
node tests/capture.mjs "$RELEASE_BOOK_DIRECTORY" "$APPENDIX_JSONL" > candidate.json
diff -u tests/book-v0.11.0.json candidate.json
```

The directory is the generated book root without a trailing slash. The JSONL
has one `{ "path": ..., "ids": [...] }` record per appendix URL. Capture checks
the deployed HTML targets against both inputs and compares all asset bytes.
Investigate differences and extend coverage at release review; don't overwrite
the baseline to make a regression pass.
