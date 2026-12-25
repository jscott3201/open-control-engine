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

**Proposed — generate `registry.json` at the library root.** Closed JSON objects, UTF-8,
sorted keys, two-space indent, LF and a final newline. Root: `schema: "oce/registry/v1"`,
`engine_version` (`oce_api::ENGINE_VERSION` as `major.minor.patch`) and `bundles` sorted by
ASCII `id`, one unique id and directory per bundle. Closed row variants:

- **Proposed — identity.** Both carry `id`, `name`, `equipment`, `g36` (string, nullable
  for faults), `derived_from`, `kind`, `status` and `path`. A `fault` (`draft` or `verified`)
  lives at `faults/<equipment>/<id>` and adds `method` (`rule`, `statistical`, `ml` or `meta`).
  A `routine` (`reference`) lives under `routines/g36/` (one unique safe path below it,
  per the library's `SCHEMA.md`).
- **Proposed — evidence.** `content_id` (`oce:canon1:` plus 64 lowercase hex digits) and
  `verified`, exactly the card stamp `{content_id, engine_version, spec_id, mutants: {caught, total}}`.
  Both ids agree; the version equals the header. For a draft both fields are null: count it
  in the directory check, refuse it as a target or base.
- **Proposed — complete file list.** `files`, sorted by bundle-relative `path`, each with
  `path`, `bytes` (unsigned integer) and `sha256` (64 lowercase hex digits). List (and fetch) `card.md`,
  `graph.oce`, `graph.cxf.jsonld`, `vectors.json`, `diagram.svg`, `receipt.json` and every
  `mutants/<name>.oce` and matching `.cxf.jsonld`. Routines add `class-manifest.json`,
  `interface.json`, `overview.svg`, `source.md`, `specialization.json` and
  `specialization.schema.json`. Drafts omit the receipt and may lack mutants.

**Proposed — library script over an `oce index` verb.** Validate against
`crates/leverage/oce-registry/schema/registry.schema.json` at `ENGINE_PIN`. Replace both source
registries; keep `routines/generated-registry.json` separate and empty. Both library workflows
and the local gate check directory bijection, `oce fmt --check`, pinned stamps and byte-identical
regeneration from cards and files.

**Decided — metadata ownership.** The row is the machine-readable source. Library CI guarantees
card agreement by regeneration; fetch checks `card.md` by digest only, never parses it.
`legacy_id` stays out of the index: the 93 aliases from `faults/registry.json` and two from
`tools/book/generate.py` move to book-only data.

**Decided — formats.** Change revision 1 in place until 1.0. Under standing rule 10 the M3b
build PR bumps the workspace version if first to change a format after v0.9.0, re-blesses
affected fixtures and tests typed refusal of the previous layout. No compatibility reader.

## Where `oce fetch` gets the bytes

**Decided (owner, 2026-12-12) — the tagged tree alone for L5.**
Resolve the newest stable library version tag by numeric version once to a commit, or take
`--rev` with a full commit. Read `registry.json` and all files at that commit in
`jscott3201/open-control-library`. No history search or release assets; GitHub Releases remain
optional. The [content id](content-id.md) pins the graph; cards and tests rely on the snapshot.

**Decided (owner, 2026-12-12) — HTTPS in `oce-cli` only.** Use blocking `ureq` with `rustls`,
never in `oce-api` or the core. Caller-only transport would require a separate downloader.
The implementation PR picks the crypto provider and must pass `cargo deny` for licences and advisories.
The verifier takes bytes, never URLs, so WASM and Python bindings can reuse it. The same commit selection and
digest checks could later serve `open-control-ontology` with its own schema and verifier;
no ontology format or command is proposed here.

**Decided — [engine boundary](../architecture.md).** No database, listener or async runtime
below `oce-api`; authoring and evaluation do no network I/O.

## Resolve, verify, publish

**Proposed — `oce fetch <ID>@<CONTENT-ID> [--rev <COMMIT>] [--out <DIR>]`.** Before downloading
bundle files, validate the entire index including stamp/header versions and row/stamp ids,
then require an exact stamped pair and resolve its base chain.

**Decided — provenance, not inheritance.** The `extends` of #515 became `derived_from` in
[#529](https://github.com/jscott3201/open-control-engine/issues/529). Use `ocl:<bundle-id>`
in `graph.oce`, `card.md` and `registry.json` (absent base: `none` in text, null elsewhere).
`ocl:AHU-0016` passes [check_provenance_id](../../crates/leverage/oce-author/src/identifier.rs):
lowercase prefix, colon, printable non-space body, within 256 bytes. `oce-author` stays
unchanged. Strip `ocl:` only for same-index lookup. Report base pairs nearest first for
[diff](diff.md); never merge or emit provenance. CDL §7.15 `extends` awaits M7.

**Proposed — scope.** Check missing, draft and cyclic bases on the requested chain only;
library lint checks every chain. Fetch only the target. Check the file set, lengths and
digests and authored graph provenance against the row. Even across versions, strictly parse
the stored [receipt](vectors.md) as `oce/receipt/v1`, recompute and check `receipt_id`, and
require stamp agreement, an exact pass, zero load warnings and every mutant caught. A fresh
pass cannot excuse a corrupt stored receipt. Re-emit graph and mutants under
`urn:open-control-library:bundle:` and compare
bytes, accounting only for `S231:translationSoftwareVersion` changing from stamped to running
version. Formatting stays in library lint.

**Decided (owner, 2026-12-12) — re-verify on the running engine.** Require the downloaded
CXF's recomputed id to match the request. Replay vectors and mutants: every scenario passes
in exact mode, zero load warnings, every mutant caught (at least one). At equal versions
require byte-identical receipt reproduction. At different versions require the same id and
all those checks, not identical receipt bytes. Report both versions.

**Added 2026-12-25 (issue #1279).** The replay runs every vector in Reference and in Checked
execution ([vectors note](vectors.md#both-execution-modes)), so a rule that a host would refuse is
`verification-failed` with the cause `checked-refused`. A stored receipt that does not record the
Checked run, which is every receipt of engine 0.13.0 and earlier, is `receipt-mismatch` with the
cause `no-checked-run`: its pass attests less than a pass does now, so the library stamps the bundle
again. A file that is no receipt is `receipt-mismatch` with `malformed-receipt`, so damage is not
taken for age. A run in which the two modes disagree is `verification-failed` with
`execution-modes-differ`: the engine contradicts itself, and the bundle is not to blame.

**Proposed — enforce the library bar.** Refuse any `params` key in `vectors.json` (T-3).
Require a bijection between `vectors.mutants`, `mutants/*.oce` and `mutants/*.cxf.jsonld`
(T-5). Only `value-mismatch` or `diagnostic-missing` counts as a catch, never `frame-refused` (M-6).

**Proposed — bounds.** Count decompressed bytes before allocation and while streaming:
8 MiB index, 4,096 rows, JSON depth 12, 1 KiB strings, 256-byte paths, 64 files per row,
16 MiB per file, 64 MiB per bundle. Walk at most 32 base edges iteratively. Keep parser and
[replay limits](vector-work-budget.md). One 120-second end-to-end deadline. Fixed GitHub API
and raw origins, no redirects; bound discovery to 1 MiB and 1,024 tags, refuse truncation.
Allow only safe ASCII path components under each kind root; reject dot segments, escapes,
device names even with extensions, case collisions and file/directory prefix conflicts index-wide.

**Proposed — local output.** `--out` names the destination, default `./<ID>/`. Guard against
symlinks and path swaps; stage privately in its parent. Publish only after verification by
atomic no-replace rename. Fail closed where unavailable.

## Decided — `oce-report/1`: a clean lookup miss exits 1; corrupt input or operational failure exits 2

**Decided — report on stdout.** `command: "fetch"`, `input` the selector, `ok` only on 0.
`findings` and `errors` are empty except as below. Add fetch codes to `oce vocab`.

| Exit | Proposed report fields and codes |
| --- | --- |
| 0 | `fetch` holds `path`, `pair` (`id`, `content_id`), `bases` (pairs), `snapshot` (`commit`, `index_sha256`), `stamped_engine_version`, `running_engine_version` and `differing_catches` (mutant paths whose first catch differs across versions). |
| 1 | One `findings[]` entry: `code` is `id-not-found`, `unstamped` or `content-id-mismatch` (selector vs row); `origin: "engine"`, `severity: "error"`, `subject` the requested id, `detail` explaining the miss, `span: null`. |
| 2 | Nonempty `errors[]`: `code`, `detail`, `span`, optional `at` for field/file, optional `cause` for the underlying code and `diagnostic_codes` when surfacing engine load codes, within `report_shape.rs`'s closed keys. Input: `invalid-selector`, `invalid-index` (including duplicate keys or rows), `unsafe-path`, `fetch-limit-exceeded`, `missing-base`, `unstamped-base`, `base-cycle`. I/O: `transport-error`, `output-not-a-file`, `write-failed`. Corruption: `invalid-bundle`, `file-mismatch`, `stamp-mismatch`, `emit-mismatch`, `graph-id-mismatch`, `receipt-mismatch`, `verification-failed` (failed or refused run). |

## Proposed — issues after owner review

1. **Engine:** new leverage crate `oce-registry`: schema, bounded reader, resolver and
   byte-taking verifier. Specify path and id grammars; test tampering and both version paths.
2. **Engine:** `oce fetch`, reports and vocabulary. Specify tag and revision grammars, endpoints,
   pagination caps, next-link checks and platform publication primitives. Test offline through
   a transport trait, including deadlines and interrupted writes.
3. **Library:** #110 generation, book, gates and Cargo data package
   (`Cargo.toml`, `src/lib.rs`'s `FAULT_REGISTRY`, `tools/lint/package.py`, `SCHEMA.md` K-1).
   Pin a fetch-capable engine commit; demonstrate drift fails CI.
4. **Library:** tag L5; clean-machine fetch and verify a fault and routine, refuse a wrong
   content id and record the snapshot for #984.
5. **Library:** unify `cxf-library/fault-card/v1` and `ocl/card/v1`.
