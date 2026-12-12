# The registry index and `oce fetch`

**Decided — scope.** [#515](https://github.com/jscott3201/open-control-engine/issues/515),
step 2 of [#984](https://github.com/jscott3201/open-control-engine/issues/984), feeds
[library #110](https://github.com/jscott3201/open-control-library/issues/110)
([L5](https://github.com/jscott3201/open-control-library/issues/105)). A clean machine with
`oce` and network access must be able to retrieve a fault or reference routine by exact
`<id>@<content-id>` and verify it. Fetching grants no deployment permission.

**Decided — pins (2026-12-12).** Consumers pin producers. The library's `ENGINE_PIN` selects
the engine. The engine never pins the library. [#516](https://github.com/jscott3201/open-control-engine/issues/516)
compares both development tips nightly (emit, id, verify); drift opens or updates one issue,
never fails the gate. Record the L5 tag run as milestone evidence. The two copied test
fixtures in #517 are neither a registry nor a fallback.

## What the library publishes

**Proposed — one generated `registry.json` at the repository root.** Closed UTF-8 JSON:
`schema: "oce/registry/v1"`, `engine_version` (exact tool version) and `bundles` (array
sorted by ASCII `id`, one unique id and directory per bundle). Each row has:

- **Proposed — identity.** `id`, `kind` (`fault` or `routine`), `name`, `status`, `equipment`,
  `g36` (string or null), `derived_from` (bundle id or null), repository-relative `path`;
  faults also carry `method` and nullable `legacy_id` for the book, never for lookup.
- **Proposed — evidence.** `content_id` (`oce:canon1:` plus 64 lowercase hex digits) and
  `verified`, exactly the card stamp `{content_id, engine_version, spec_id, mutants: {caught, total}}`.
  Both ids agree; the version equals the header. For a draft both fields are null: count it
  in the directory check, refuse it as a target or base.
- **Proposed — complete file list.** `files`, sorted by bundle-relative `path`, each with
  `path`, `bytes` (unsigned integer) and `sha256` (64 lowercase hex digits). Return `card.md`,
  `graph.oce`, `graph.cxf.jsonld`, `vectors.json`, `diagram.svg`, `receipt.json` and every
  `mutants/<name>.oce` and matching `.cxf.jsonld`. Routines add `class-manifest.json`,
  `interface.json`, `overview.svg`, `source.md`, `specialization.json` and
  `specialization.schema.json`. Drafts omit the receipt and may lack mutants.

**Proposed — library script over an `oce index` verb.** The library owns folder conventions,
card metadata and book aliases. Generate from those inputs; move legacy aliases to book data.
Validate against the engine's checked-in JSON Schema at `ENGINE_PIN`. Replace both source
registries, move their readers and the Fault Code Map to the index, keep
`routines/generated-registry.json` separate and empty. Both library workflows and the local
gate check directory bijection, stamps against pinned `oce`, and byte-identical regeneration.

**Decided — formats.** Until 1.0 change revision 1 in place. The first format-changing build
after a release bumps the workspace version if needed, re-blesses affected fixtures and tests
typed refusal of the previous layout. No compatibility reader.

## Where `oce fetch` gets the bytes

**Decided (owner, 2026-12-12) — the tagged tree alone for L5.**
Resolve the newest stable library version tag by numeric version once to a commit, or take
`--rev <full-commit>` for repeatability and small batches. Read `registry.json` and each file
from `raw.githubusercontent.com/jscott3201/open-control-library/<commit>/…`. Report the commit
and index SHA-256 for the caller to retain. No history search on a miss. GitHub Releases
remain optional. L5 skips release assets to avoid packaging and dual sources to avoid drift.
The [content id](content-id.md) pins the graph,
not the card or tests: those rely on the selected repository snapshot, not a publisher signature.

**Decided (owner, 2026-12-12) — HTTPS in `oce-cli` only.** Use blocking `ureq` with `rustls`,
never in `oce-api` or the core. Caller-only transport would require a separate downloader.
The implementation PR picks the crypto provider and must pass `cargo deny` for licences and advisories.
The verifier takes bytes, never URLs, so WASM and Python bindings can reuse it. The same commit selection and
digest checks could later serve `open-control-ontology` with its own schema and verifier;
no ontology format or command is proposed here.

**Decided — [engine boundary](../architecture.md).** No database, listener or async runtime
below `oce-api`; authoring and evaluation do no network I/O.

## What returns successfully

**Proposed — resolve first.** Validate the whole index, then require the exact pair before
downloading files. The `extends` of #515 and library #110 is now `derived_from`
([#529](https://github.com/jscott3201/open-control-engine/issues/529)). Resolve each non-null
id to its unique stamped row in this snapshot, recording the base pair. Lint and fetch reject
missing bases and cycles. Report the chain; return only the requested directory. A caller can
fetch a base at that commit for [diff](diff.md). [Authoring](authoring-layer.md) preserves the
id without merging, emitting or hashing it. CDL §7.15 `extends` awaits M7.

**Proposed — verify before publishing.** Stage privately. Check the exact file set, lengths
and hashes, card fields against the row, and graph provenance against the card. Re-emit graph
and mutants with namespace `urn:open-control-library:bundle:` and compare bytes. Require
`oce id` of the CXF to match the request. Match running, index, stamp and receipt versions
exactly. Bind every vector mutant to a listed file; rerun `oce verify` with
`--require-mutants-caught`. Require the [receipt](vectors.md) byte for byte, exact pass,
zero load warnings, all mutants caught (at least one), and the same stamp. Atomically publish
to a new `<id>/` only on success; never overwrite.

**Proposed — bounded work.** Stream at most 8 MiB of index, 4,096 rows, JSON depth 12,
1 KiB per string, 256 bytes per path, 64 files per row, 16 MiB per file and 64 MiB per
bundle. Check sums before allocation and enforce while reading. Walk bases iteratively with
memoization, at most 32 edges per chain. Keep existing parser and [replay limits](vector-work-budget.md).
Allow only safe ASCII path components under the kind's root; reject dot segments, links,
escapes, device names and case collisions. Fixed GitHub API and raw origins only, no redirects,
120 seconds total for downloads; bound tag discovery to 1 MiB and 1,024 tags, fail on truncation.

**Proposed — `oce-report/1` on stdout.** Exit 0 with path, pair, bases and snapshot; 1 for
`id-not-found`, `content-id-mismatch`, `unstamped`, `engine-version-mismatch`, `file-mismatch`,
`stamp-mismatch`, `emit-mismatch`, `verification-failed` or `receipt-mismatch`; 2 for
`invalid-selector`, `transport-error`, `invalid-index` (including duplicate keys, rows or
unknown fields), `unsafe-path`, `limit-exceeded`, `missing-base`, `base-cycle`, `invalid-bundle`
or `output-error`. Include the failing field or file and underlying verifier code when available.

## Proposed — issues after owner review

1. **Engine:** publish schema, bounded reader, provenance resolver and typed refusal fixtures.
2. **Engine:** implement snapshot transport and `oce fetch`; test tampering, limits, replay
   and interrupted writes offline with synthetic bundles.
3. **Library:** restate #110 for generation, inventory consumers, book and gates; demonstrate
   drift fails CI. Pin a fetch-capable engine commit without waiting for milestone close.
4. **Library:** tag L5; from a clean machine fetch and verify one fault and one routine,
   refuse a wrong id and record the snapshot for #984.
