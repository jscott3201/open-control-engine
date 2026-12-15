# Open Control Engine user guide

This static Astro/Starlight preview combines the task guide with the canonical
engineering Markdown. The public book still publishes independently. Build from
a clean checkout: the preview always says **Unreleased** and links to the exact
HEAD commit. Production builds reject staged, unstaged or untracked changes.
Use `npm run dev` while editing. Local commits have no remote source pages until pushed.

## Build and review

From a clean repository root, `bash .agents/gate.sh preview` runs the same
verification as `docs-preview` in both gates. CI uses Ubuntu 24.04, Node
26.14.0, Python 3.13.18, Rust 1.97.1 and the Chromium revision selected by
locked Playwright. On Linux install the browser's system dependencies too
(`node_modules/.bin/playwright install --with-deps chromium` after `npm ci`
in `website/`). Only npm's download cache is shared in CI. The job compares
the manifest with the tested commit, checks the public **Unreleased** build,
and prints installation and verification times and disk usage in KiB.
Schedules check the commit resolved for `development`; PRs, pushes and
dispatches check the event SHA. Dirty inputs, including untracked files,
stop verification before installation. The output stays on the runner;
the public book has its own workflow.

Use Git, Python 3, Node 26, npm and the Rust toolchain pinned in
`rust-toolchain.toml` (including Cargo and rustdoc). First builds need access
to the locked dependencies or a populated Cargo cache. Run from `website/`:

```sh
npm ci
npx playwright install chromium
npm run verify
npm run preview -- --host 127.0.0.1 --port 46374
```

Open <http://127.0.0.1:46374/open-control-engine/>. `npm run dev` serves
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
reads the guarded README fence, checked against the compiled example without
its Rust-only preamble. Keep runnable instructions
in the task pages and contracts in `docs/`. For a release, follow **Build
from source** in a clean directory and run **Test an economizer** (including
the intentional failure and recovery) and **Embed with Rust** there. Compare
each reported value, the tagged API and the scope page with the release.
The website build generates documentation, but does not run the Rust example.
Keep `dist/`, `.astro/`, browser
captures and dependencies out of Git. Building the guide does not publish it.

## Public Rust reference

`npm run build` (or `heavy npm run build`) creates `dist/` from scratch.
After Pagefind indexes the guide, `rustdoc.mjs` reserves `api/` and runs
`cargo doc --locked --lib --no-deps` with default features and explicit
package selection in a fresh temporary target. It removes the target afterward.
With dependencies cached here, allow about 5–6 seconds and 145 MiB of temporary
space for Cargo, plus the assembled 45 MiB preview (36 MiB of Rust reference).
Times vary by machine. The dev server does not generate rustdoc.

`npm test` (also in `verify`) adds two sequential fresh rustdoc builds with
`--document-private-items` inherited separately via `RUSTDOCFLAGS` and
`CARGO_ENCODED_RUSTDOCFLAGS`. Allow roughly another 10–12 seconds with a
warm dependency cache. The builds must reproduce the normal checkout's crate
HTML, including redirects and associated items, byte for byte. Assembly also
rejects rustdoc's restricted-visibility labels on crate pages.

From **Find an oce-api method**, open the Rust reference at
`/open-control-engine/api/oce_api/index.html`. Search for `prepare_frame`,
follow **Source**, then use **Back to the guide** above the reference.
Only `oce-api` is the host entry point. The eight other crates in its normal
workspace dependency tree resolve supporting definitions locally. Review
the explicit list when dependencies change. Rustdoc's own search covers
these definitions; Pagefind covers the task gateway. Standard library and
third-party references can still leave the site. Public docs include source
files (including internal code), not a private-item symbol index.

`dist/preview.json` records the unreleased commit, tree, version, lock hashes,
tools, normal workspace features for the host and documentation selections,
and separate SHA-256 digests of the sorted guide and API file paths and bytes
(excluding the manifest itself). `npm run preview` and `npm test` reject a
different checkout, tool identity or altered output. Rebuild from a clean
checkout to recover. The manifest checks consistency, not authenticity.

## Engineering compatibility

Classify every source in `src/chapters.mjs`. Each published chapter gets its
title from its H1 and one file URL. New notes start as drafts. Archive entries
are readable from the searchable gateway but have no Pagefind body. The build
reads Markdown directly, passes only parsed repository destinations to
`scripts/docs/stage.py`, checks the README example and copies listed assets.
`assemble.mjs` converts the temporary directory routes to files before indexing.
The compatibility test crawls the resulting site, including same-origin absolute
links, and checks fragments in the destination document. Generated repository
links must point to HEAD. `tests/links.mjs` scopes five existing citations to
the Markdown that authored them: two historical commit links in the documentation
map and three `development` links in archived design notes.

### Reproduce the migration comparison

After `npm run build`, run `npm run parity` from `website/` (also part of
`verify`). This temporary migration check verifies or downloads the pinned
mdBook binary, stages the same checkout under `target/website-parity`, and
compares the two HTML outputs. Production rendering does not run mdBook.
Changes to current engineering prose, code or diagrams are not compared to
frozen release bytes. The deployed destination checks still apply.

* Each chapter, the Quickstart and combined print view must agree on ordered
  heading levels, text and IDs, prose, table rows and cells, code, fence classes,
  image paths and alt text. Normalize block whitespace and smart punctuation,
  mdBook's checklist controls, duplicate zoom images, hidden Rust wrappers and
  a final fence newline. Chapter titles use plain text; printed headings nest
  one level beneath the Starlight title. Print includes the full `site/index.md`
  landing and the Quickstart introduction, host boundary and continuation links.
* The root deliberately opens with the task guide, economizer graphic and three
  paths instead of the old two-card introduction. Evidence links sit under
  “Evidence and reference”. The 404 says “Page not found” and offers direct
  recovery links instead of the old navigation prompt. The comparison checks
  legacy heading levels and IDs and separately pins the normalized replacement
  text. Review any guide copy change before updating its digest in `tests/parity.mjs`.
* The printed version of every page identifies the unreleased checkout at the
  top. Print and the individual chapters are tested with Chromium print media.

### Frozen public destinations

`tests/book-v0.11.0.json` freezes the #1078 appendix and deployed targets. `""`
is the project root; `other: ["chrome"]` expands to the shared legacy UI IDs,
which now land at the start of the document. No named anchors were present.
The asset list covers the full release output except the `.nojekyll` hosting
marker. Only canonical `docs/` assets ship here; archive and restore the old
renderer assets independently before cutover. The preview checks current source
bytes at the preserved paths. To check the separate frozen bundle against all
historical digests, run `node tests/assets.mjs "$RELEASE_BOOK_DIRECTORY"`.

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
