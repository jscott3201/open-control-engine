# One documentation site per release

**Draft for review · #1075 under #1073.** Move guides and engineering reference into
the approved blue Astro/Starlight presentation. Keep [product contracts](../product-contract.md)
and engineering Markdown authoritative. Link generated rustdoc for exact symbols.
One navigation, search and release review avoids maintaining two versions of the same
journey. Keep mdBook live through parity and owner sign-off; retire its renderer after
cutover. The site is in [open-control-docs](https://github.com/jscott3201/open-control-docs)
since #1376, and a pull request here
[builds the engine's section with it](../ci-and-the-gate.md#the-documentation-section); what this
note says of the site's files and tests applies there. Follow the [confirmed archive, facade and correction policies](https://github.com/jscott3201/open-control-engine/issues/1075#issuecomment-7721592593).

## Migration acceptance matrix

Compare production output at `/open-control-engine/` with a frozen inventory of the
last deployment. The live TOC has 50 entries: `index.html`, `quickstart.html` and
48 under `docs/`, with 610 heading IDs in those 48. Compare **paths and targets**,
not just counts. Before cutover, commit a versioned compatibility fixture combining
the review appendix’s path and heading snapshot with non-heading IDs, named anchors
and all transitive assets. Check it against the assembled site and extend it each release.

| Evidence and obstacle | Required proof before switching |
| --- | --- |
| `scripts/docs/stage.py` copies all docs, but its generated `SUMMARY.md` selects only 29 of 34 design notes at `ed0e3bfb`. | Replace the summary with a reviewed source → canonical route, aliases, title, section and status manifest. Require one canonical route per published source. Keep published historical designs browsable in a labelled archive. Review new notes before publication; drafts stay repository-only. Fail on missing, duplicate or unclassified sources. |
| The site's `src/content.config.ts` loads guide content. Engineering files have their own H1, tables, `rust,ignore` fences, SVGs and generated HTML entities. | Load canonical `.md` as Markdown, **not MDX**. Derive title metadata without duplicating the H1 or losing its ID. Keep MDX for authored guides. Compare rendered text, tables, fence language/ignore semantics, diagrams and alt text. Preserve staging ownership, path/symlink checks and `check_integrity.py`’s source-byte proof. |
| `test_authority_literals.py` exercises actual mdBook helper expansion. No active include directives were found in the corpus. | Don’t add a generic include transform. Port literal, entity, link and sentinel fixtures to the real Astro build: helper-like text must stay inert, with no file reads, markup or extra links. Keep positive controls that detect changed output. Retain authority projection checks and the README fence ↔ compiled Quickstart guard. |
| Staging rewrites `../` links to SHA blobs and unique source items to lines. `check_links.py` reads `book.toml` and skips absolute URLs. | Resolve parsed links relative to the source, never inside code. Map published Markdown and assets locally; preserve query/hash and use existing declaration resolution for repository links. Derive the prefix from one config. Crawl the assembled output including absolute same-site URLs; check fragments in the destination, with positive and negative controls. |
| Guide routes use trailing slashes; old bookmarks target files. | Preserve **every live `docs/*.html` and `docs/design/*.html` URL**, including `docs/index.html`. Emit real HTML aliases from the same source, including `quickstart.html#embed-the-engine` and `404.html#document-not-found-404`. Preserve root `oce-title`, `choose-path`, `evidence-not-adjectives` and renamed heading IDs on meaningful sections. Test direct entry, refresh and no-script links. |
| Old `toc.html`, `print.html`, hashed assets and `?search=` coexist with new navigation. | Generate contents and print views retaining anchors. Restore legacy assets at original paths from the frozen bundle. Astro owns root, `404.html`, `_astro/` and Pagefind; reserve `api/` for rustdoc. Reject unexpected collisions. Translate legacy queries to guide search. |
| Three audiences, two search engines. | Index current tasks, engineering chapters, the API gateway and a labelled design archive gateway in Pagefind. Exclude individual historical notes, aliases, print and `api/` from default results. Test “historical replay design” → archive gateway → `docs/design/replay.html`; verify archived notes never displace current tasks for “test an economizer”. Check architecture discovery and guide → API gateway → rustdoc search → `Engine::prepare_frame` → guide via an explicit return link. |

## Build identity and continuous review

Update tasks, examples and navigation **with each change**. Use PR previews for ongoing
editing and usability review. Build all surfaces from one clean, exact checkout. Replace
`guide.mjs`’s release constant and `Quickstart.astro`’s tag lookup with a shared build
manifest: commit, tree, version, tools, locks, features and output digests. Pin the
library revision and content ID and the upgrade-from version independently. Assert
rendered links, commands and migration labels against those pins. **Every PR preview
is unreleased**, even if the version already has a tag elsewhere. Use the tested merge
SHA for links, detached checkout and `rev` pins. Run its Quickstart; the consumer is
a step [before each release](#before-each-release);
validate proposed tag spelling without claiming an existing release.

Build fresh public, locked, default-feature rustdoc for the supported entry point
`oce-api` at `api/oce_api/index.html`. Review additional crates individually against
Cargo metadata (PC-002); resolve supporting workspace types locally without promising
support. Retain search and source assets.
Never ship CI’s private-item docs or assume crates.io or docs.rs availability.

`docs-pages.yml` can publish on a matching `main` push before tagging. The development gate checks
staged sources and builds the section, browser coverage included; [legacy rendering](../ci-and-the-gate.md) gates promotion and publication.
Keep classification, including Rust-consumed Markdown
exceptions. Require the read-only section build under `CI OK` for changes to either
content tree, examples or API, and under `Release OK` on every promotion in `release-gate.yml`.
Keep cheap content checks always on; measure cold/warm assembly cost, cache dependencies only, pin actions,
Node, browser and Rust, and review lockfile changes and advisories.

Run both renderers only during migration. Before retiring mdBook, port:

* `test_check_links.py` navigation/prefix fixtures, workflow guards and mutations,
  and `test-gate-modes.sh` stubs to equivalent Astro failure cases.
* `scripts/authority_claims/test_check.py`’s staging rewrite, both workflow path
  filter assertions and mdBook stub; prove real gate failure propagation still holds.
* `scripts/ci/test-classify-changes.sh`’s README reader → job → exact command table
  for staging and evidence checks; require always-on or README-lane jobs.

After live acceptance remove obsolete staging, installer, cache and gate steps.
Change PR gate first, then `.agents/gate.sh` with full proof; dispatch changed release
workflows on the branch and require green. Preserve package checks and frozen `ci.yml`.

## Before each release

Add this blocking audit to [Cutting a release](../ci-and-the-gate.md#cutting-a-release)
and `CONTRIBUTING.md`’s release checklist between changelog assembly and promotion:

1. Reconcile changes since the last tag with user tasks, supported versions, installation,
   CLI/API examples, migrations, library pins and limitations. Remove premature claims.
2. Regenerate all surfaces. Verify identity, links, CLI success/refusal/recovery and Quickstart
   output. The standalone consumer is a manual, blocking step of
   [Cutting a release](../ci-and-the-gate.md#cutting-a-release), with its commands there: a project
   outside the checkout builds against the candidate commit and gives the Quickstart's output. Run
   the matrix, keyboard, accessibility, mobile and desktop checks in both themes, including a genuine nested 404.
3. Attach manifest, run links, results, screenshots and independent technical and
   content/UX reviews to the release PR. Repeat on tree changes. Require owner approval.
   Restoring the archived book-only deployment has to be rehearsed before first cutover. The
   rehearsal is no longer in this repository; its replacement is tracked in a follow-up issue,
   which must be done before the site replaces the book.

## Publish and recover

Replace push deployment with serialized, protected `main` dispatch. Require the promotion
merge tree to match the reviewed tree, green release gate and tag verification, annotated
tag peeling to the expected merge SHA, matching changelog/version and existing GitHub
Release. Rebuild there, test tag install and links, review differences from preview and
recheck refs before deploying the single tested bundle. Only deployment gets Pages
write and identity permissions. Never deploy a preview or development build.

For the [legacy mdBook](https://github.com/jscott3201/open-control-engine/issues/1073#issuecomment-7757515111),
a verified local or branch copy and a restore rehearsal suffice. No such rehearsal exists
at present: see step 3 of [Before each release](#before-each-release).

Release maintainers retain every deployed Astro bundle, manifest and frozen legacy assets
indefinitely in write-once, digest-addressed project object storage independent of CI
expiry. Record SHA-256 digests in the protected release record. After download, verify manifest,
bundle and file digests against that record before deployment **or rollback**; fail closed.

Correct only while the deployed release is current on `main`. Review a PR into `main`;
at protected correction dispatch mechanically allowlist the **cumulative** diff from
the deployed tag. Permit only plain paragraph text nodes in existing guide `.md` or
`.mdx` files designated by the release manifest, and replacements of its designated
PNG or JPEG images at the same paths with verified matching formats. Compare parsed
trees: structure, front matter, headings, links, expressions, code, imports, exports
and components must be unchanged. Reject SVG and all other changes.
Build with released tools, examples, API
and behavior; rerun acceptance. Record release SHA, correction SHA and actual deployed
SHA, then carry the fix into development. Otherwise wait for the next release.

Record live guide → engineering → API → guide, bookmark and search smoke results on
the release PR. On failure use protected `main` rollback to restore only an archived
previous deployment by recorded digest. Repeat smoke checks and record the incident.
