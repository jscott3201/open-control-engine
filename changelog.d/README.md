# Changelog fragments

For each change to behaviour, surface or a published claim, add
`<issue>-<slug>.md` here in the same PR instead of editing `[Unreleased]`.
Use lowercase letters, digits and hyphens. Write for hosts and consumers:
say what changes for them, leaving milestone and test bookkeeping out.
`check` requires `#N` in the prose for a filename starting with `N-`.
Use inline Markdown links starting with `https://` or `http://` only.
`check` rejects relative paths, anchors and reference-style links because
GitHub Release notes preserve link targets. Inline code examples are exempt.

```markdown
---
section: Added
---
- **CLI:** `oce` can print the engine version without loading a model (#123).
```

Choose one section, in release order: `Migration notes`, `Security`,
`Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`. Within a section,
entries sort by issue number then slug, with issue-less entries last.

Write one Markdown bullet starting with `- `, indent continuation lines
two spaces and end with one newline. Cite the issue as `(#N)`. Keep the
entry to 300 characters (500 for migration notes). A wrapped line break
and its indentation count as one space; links count by visible text.

## Markers

Start the bullet with the marker that tells readers what to check:

- **Breaking (API):** name the crate whose public surface breaks a host or
  adapter. This includes `oce-api`, `oce-store` (GitHub #973), `oce-graph`'s
  `no_std` blob entry and leverage crates such as `oce-registry` (GitHub #998),
  `oce-verify` and `oce-author`. Include behavioural breaks even when code
  still compiles, such as a new default refusal (`ExecutionMode::Checked`,
  GitHub #968) or a changed error.
- **Breaking (format):** follow standing rules 9 and 10 in [AGENTS.md](../AGENTS.md).
  Flag changes to blob, snapshot, receipt or content-id bytes or meaning
  while revisions stay at 1. Include a workspace version bump that rejects
  older blobs and snapshots with `EngineVersionMismatch`, even with identical
  payloads (GitHub #1010), and breaking changes to persisted authoring, vector
  or registry schemas (GitHub #955, GitHub #969).
- **CLI:** changes to `oce` behaviour. A removed flag or a change to output
  that scripts parse is a breaking change and needs migration notes too.

Leave general entries unmarked. Write one fragment per distinct impact.
Every breaking impact requires a `<issue>-<slug>-migration.md` fragment under
`Migration notes` explaining who is affected and what to replace or revalidate.
One migration fragment can cover all the steps for a change: for example,
GitHub #965 needs separate API and format bullets but a single upgrade guide.
Describe changed outputs directly;
regenerating goldens is evidence, not a separate kind of user impact.

## Check and preview

The commands use `python3` and only the standard library. Run
`python3 scripts/changelog.py check` and `python3 scripts/changelog.py preview`.
Review citations, markers and migration steps alongside the preview.
The [release procedure](../docs/ci-and-the-gate.md#cutting-a-release) assembles the fragments.

Normally omit `commit:`. Assembly links to the first-parent commit that
introduced the fragment on `development`. For backfills, add `commit:`
after `section:` with the original merge SHA (7–40 lowercase hex digits;
prefer all 40). Pins take precedence and are checked against mainline
history in a full clone. On a branch cut from `development`, run
`python3 scripts/changelog_pin_commits.py --dry-run` to find unambiguous
issue matches; omit `--dry-run` to write them. Pin unmatched or ambiguous cases by hand.

## Upstream notice

The changelog scripts, tests and conventions are adapted from
[rusty-bacnet](https://github.com/jscott3201/rusty-bacnet/tree/dev) under the
[MIT licence](../LICENSE-MIT). Copyright (c) 2026 Justin Scott <jscott3201@gmail.com>.
