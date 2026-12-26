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

The same run measures the look of the built pages (`tests/theme.mjs`). On six
pages it reads the contrast of every text and of the focus ring in the light
theme, the dark theme and high contrast, and of paper printed from the dark
theme, and prints the lowest value of each kind. For every page outside the Rust
reference it asks the browser which font drew each sign, and checks that no
request leaves the site. A sign that none of our fonts drew fails the run until
it is on the `fallback` list there, with a reason.

## Theme and fonts

`src/theme/` has the colours, the type and the fonts, and nothing in it depends on
the rest of the site. Its stylesheet is a copy: the header names the commit and
lists what differs, and a colour changes at the master first. `src/guide.css` has
only the layout of this site and takes every colour from the theme. Check a new
colour in all three looks, and in print from the dark theme.

The fonts are IBM's own split files from the folder `fonts/split/woff2/` of its
packages. Their `unicode-range` values come from the stylesheets in the same
folder, for example `IBMPlexSans-Regular.css`; those in the package's `css/`
folder do not match the files. To update a family, replace all its files from
one release of IBM's package, then `LICENSE.txt`, the ranges, `SHA256SUMS` and
the versions in
[the notices](../THIRD-PARTY-NOTICES.md#ibm-plex-in-the-documentation-website).
Copy the files: IBM's packages run a telemetry program when npm installs them.

## Dependency overrides

Three packages that others bring in are held at patched versions by `overrides`
in `package.json`, because no release of `cheerio`, `cheerio-select` or `svgo`
asks for one yet. They run only while the site is built and tested, and none is
part of the site.

| Package | Held at | Asked for by | Remove when |
| --- | --- | --- | --- |
| `css-what` | 8.1.0 | `svgo` and `css-select` 6 (`^7.0.0`), `cheerio-select` and `css-select` 5 (`^6.1.0`) | all of them ask for 8.1.0 or later |
| `domutils` | 4.1.2, through `domutils-compat/` | `cheerio`, `cheerio-select`, `htmlparser2` and both `css-select` versions (`^3`) | see below |
| `parse5` | 8.1.1 | `cheerio` and its two parse5 adapters (`^7`) | all of them ask for 8.1.1 or later |

`domutils` 4 no longer exports `isTag`, which the selectors of `cheerio` 1.2.0
still call, so holding `domutils` itself at 4 stops the build with
`adapter.isTag is not a function`
([cheeriojs/cheerio#5852](https://github.com/cheeriojs/cheerio/issues/5852)).
`domutils-compat/` is a local package that adds that one export back. The
override gives it to every package that asks for `domutils`, and gives
`domutils` 4.1.2 to `domutils-compat` alone. The real package keeps its own name
in the lock file, so that GitHub still reports a new advisory for it.

`tests/overrides.mjs` fails with "remove website/domutils-compat" once the
installed `cheerio`, `cheerio-select` and `css-select` no longer ask for
`domutils` 3. Then delete:

* the directory `domutils-compat/`;
* `tests/overrides.mjs` and its call in the `test` script;
* the `domutils` development dependency;
* the `domutils` override. If `svgo` still brings in `css-select` 6, replace it
  with the exact patched version instead: `svgo` does not use the missing export;
* what this section says about them.

After changing an override, run `npm install`, `npm audit` and `npm run verify`,
and compare the built site with the one from before the change.

## Refresh the guide

Update navigation in `src/guide.mjs`. Review `src/pins.mjs` against the
changelog: the 0.14.0 candidate uses the explicit 0.13.0 upgrade baseline.
Add a reviewed baseline for each new version. Independently verify its library pin, rule card and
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
package selection in a fresh temporary target. It finishes dependency pages
before rendering their consumers so rustdoc can resolve local links. Keep
dependent crates in later groups when updating the list. The manifest records
each crate's features from its own group's Cargo selection. Earlier groups
must cover the features their consumers use. The builder removes the target
afterward.
With dependencies cached here, allow about 7–8 seconds and 145 MiB of temporary
space for Cargo, plus the assembled 45 MiB preview (36 MiB of Rust reference).
Times vary by machine. The dev server does not generate rustdoc.

`npm test` (also in `verify`) challenges two fresh public builds by setting
`--document-private-items` in the inherited `RUSTDOCFLAGS` and
`CARGO_ENCODED_RUSTDOCFLAGS` separately. The builder overrides both variables
with `-Dwarnings` before invoking Cargo. Allow roughly another 14–16 seconds with a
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
renderer revision, proposed tag, checkout and dependency selectors, Library
tag, revision and content ID, upgrade baseline,
tools, normal workspace features for the host and documentation selections,
and separate SHA-256 digests of the sorted guide and API file paths and bytes
(excluding the manifest itself). `npm run preview` and `npm test` reject a
different checkout, tool identity or altered output. Rebuild from a clean
checkout to recover. The manifest checks consistency, not authenticity.

## Local release identity audit

**Block promotion until this audit passes.** Compare changes since the last tag
and the changelog with user tasks, supported versions, installation, examples,
CLI and public `oce-api` behavior, migrations and limitations. Correct premature
claims. Check the Library revision and content ID separately from the engine
upgrade baseline.

Use a clean full-history checkout with the existing annotated `v0.11.0`
tag and the verified two-file archive from [the rollback rehearsal](#local-rollback-rehearsal-1086).
Set `ARCHIVE` to its absolute directory. Allow space for two disposable
checkouts, Cargo builds and browser evidence. Start at the repository root:

```sh
bash .agents/gate.sh preview
cd website
node tests/release.mjs "$ARCHIVE"
```

Run both through the local build wrapper where installed. The preview primes
the npm cache and Chromium. The Rust consumer needs registry dependencies.
Keep the generated evidence under the printed `_proof/identity-…` directory
private. Inspect both manifests and the test output; capture both browser
journeys separately with `DOCS_SCREENSHOTS` as described above. The preview
uses the exact tested SHA even when its version already has a release.
The proposed tag is a spelling check, never evidence of a published release.

Check SHA pins, both renderers, links and frozen assets. Verify CLI success,
refusal and recovery, the Quickstart and the standalone consumer. Exercise
search, keyboard navigation, no-script use, nested 404s and accessibility on
mobile and desktop in both themes. Before the first site switch, rehearse
restoring the verified local or branch copy of the legacy mdBook. Keep mdBook
live until cutover is approved. The rehearsal does not authorize publication.

Attach the exact tree, manifests, commands, timings, run links, results,
screenshots and outstanding hosted checks to the promotion PR. Require
independent content/UX and technical reviews and owner acceptance. Repeat the
audit and reviews and obtain fresh acceptance if the tree changes.

The second command exercises a detached checkout and standalone Rust project
for each identity. It substitutes only a local Git URL for the rendered
dependency, checks the resolved lockfile commit, and compares all five frames.
For the historical tag the runner peels the existing ref in the original
repository and checks out its commit without creating a tag in either clone.
It checks the CLI version, both scenarios, the missing-file exit and recovery.

The local release fixture predates the guide. Its ignored `_renderer` directory
receives only tracked website inputs from the reviewed checkout, whose SHA is
recorded separately. Source chapters, examples, workspace version, Cargo lock
and public rustdoc come from the actual promotion merge. The historical draft
list is explicit. The runner stages the 32 frozen assets before repeating the
production browser, accessibility, compatibility and parity suites on that copy.
Its **Rehearsal** labels and tag selectors are confined to the historical
fixture. Compare `preview.json` under both `dist/` directories. Review any
differences; never upload either tree.

`tests/promotion-v0.11.0.json` records [promotion #1064](https://github.com/jscott3201/open-control-engine/pull/1064)
and the [existing GitHub Release](https://github.com/jscott3201/open-control-engine/releases/tag/v0.11.0).
To independently review the snapshot, compare `gh pr view 1064 --json
baseRefName,headRefOid,mergeCommit,state` and `gh release view v0.11.0 --json
databaseId,isDraft,isPrerelease,publishedAt,tagName,url` with the recorded
fields and the local annotated object and reviewed/merged trees. A protected
release cannot rely on the snapshot: Git proves neither the PR base nor
GitHub Release existence. The frozen Library pins and upgrade-from version
come from that tag's README and changelog, independent of `src/pins.mjs`.
The fixture digest pins those reviewed fields, not current hosted state. A protected
publisher must retrieve fresh authoritative records itself, verify main,
promotion, release gate, tag, changelog and publication again immediately
before deployment, and test remote install and live links. Local fixtures
cannot prove those checks, retention or deployment. Keep mdBook live.

## Engineering compatibility

For a new `docs/design/my-note.md`, add `"my-note"` once to the JSON array
in `src/drafts.json`. Use lowercase ASCII letters and digits separated by
single hyphens. Preview checks the exact source inventory and rejects published
draft pages. This registration alone (or with ordinary docs) runs the docs
checks and production preview. The promotion rehearsal uses its frozen list.

To publish a draft, remove its slug and classify it in `src/chapters.mjs`.
That edit runs the engine lane. Each published chapter gets its
title from its H1 and one file URL. Archive entries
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
`verify`). It compares the built pages against Markdown staged from the same
checkout under `target/website-parity`, including navigation order. The source
comparison uses the guide's Markdown parser. For the independent promotion
comparison, run `bash scripts/docs/release-book.sh local` at the repository
root after preview, then `npm --prefix website run parity -- --rendered`.
This requires the checksum-pinned renderer, exercises the rendered authority
controls, rejects warnings and checks the artifact and links before comparing
both HTML outputs. Neither command publishes.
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

### Local rollback rehearsal (#1086)

The [Pages build](https://github.com/jscott3201/open-control-engine/actions/runs/49428110801)
and peeled `v0.11.0` agree on `ae0c91e42f491fc08f2c685111229ed7243a09a3`.
Use the [preserved GET evidence](https://github.com/jscott3201/open-control-engine/issues/1086#issuecomment-7742759885)
read-only. Set `EVIDENCE` to its absolute directory: `SHA256SUMS`, project
`root.html`, `live/` containing every response body at its relative path and
`live-comparison.log` with one `200 identical PATH` per served file and
`404 different .nojekyll`. The latter body must equal `404.html`; retain the
marker in storage only. The snapshot proves those requests at capture time.
Before switching, reconfirm the deployed revision and repeat the GET comparison.
Stop on any unexplained difference, missing evidence or stale deployment.

Use the prerequisites above, a clean checkout with the tag, and a new private
scratch directory outside both inputs. From the repository root:

```sh
set -eu
scratch=$(mktemp -d)
git clone --local --branch v0.11.0 . "$scratch/release"
(
  cd "$scratch/release"
  rev=$(git rev-parse HEAD)
  test "$rev" = ae0c91e42f491fc08f2c685111229ed7243a09a3
  bash scripts/docs/install-mdbook.sh target/mdbook-bin
  python3 scripts/docs/check_integrity.py --output target/docs-book --revision "$rev"
  target/mdbook-bin/mdbook build target/docs-book
)
bash .agents/gate.sh preview
cd website
book="$scratch/release/target/docs-book/book"
node tests/book-rehearsal.mjs archive "$book" "$scratch/archive" "$EVIDENCE"
node tests/book-rehearsal.mjs stage "$scratch/archive" "$scratch/unified"
node tests/book-rehearsal.mjs controls "$scratch/archive" "$scratch/controls"
node tests/book-rehearsal.mjs restore "$scratch/archive" "$scratch/restored"
diff -qr "$book" "$scratch/restored"
```

`archive` verifies root, all 53 HTML paths and targets, 48 assets and the
marker against the release reconstruction, capture and compatibility fixture.
It emits the sorted 102-file `SHA256SUMS` (SHA-256
`b936d874d23eed0917625861452b12485efc0f72799a8bbc3269dd14138a30dc`)
and `book.json` (`86b2630e45e2d6ad8abbe26656aa9d04868ae30f282af82d391c8b44329fc211`),
a compact UTF-8 object of sorted relative paths to base64 bytes, no final newline.
Keep both outside Git. Run `restore` from `website/` in a reviewed Git checkout
with Git, the workspace `Cargo.toml`, guide modules, compatibility fixture,
Node 26, locked npm dependencies and matching Playwright Chromium installed.
It needs the two archived files but no release rebuild, HTTP capture or
preview. `controls` and `stage` also require the clean production preview
for that checkout and its pinned Rust toolchain. Restore verifies both pins before decoding,
then rechecks every file before exposing a new book-only directory by rename.
Use exclusive scratch space with no other writers. Supply real directories and
regular files; archive and preview links are refused. `controls` exercises
refusal, checks original bytes after linked-input attempts and tests recovery.
Never repair a bad input by changing the expected hashes.

`stage` verifies the clean preview and adds only 32 renderer files to a copy
at `unified/site/`. It checks current `docs/` bytes, refreshes the copy's guide
digest and preserves the public `oce-api` digest and Unreleased identity.
Both paths run Chromium offline with requests intercepted at the project prefix:
direct bookmark, search, transitive assets and marker 404. This models routing;
it cannot prove host configuration. Record digests, timings and failures.

Before cutover, require independent technical and editorial review and owner
acceptance. A [verified local or branch archive](https://github.com/jscott3201/open-control-engine/issues/1073#issuecomment-7757515111)
and restore rehearsal suffice for the legacy book. Future Astro deployments
follow the [retention policy](../docs/design/documentation-release.md#publish-and-recover).
On failure stop promotion, select the prior deployment by digest, restore
to an empty destination and verify
before a future protected `main` rollback. Repeat live bookmark, search, asset
and recovery checks and record the incident. Neither this rehearsal nor the
development preview publishes or corrects a release.
