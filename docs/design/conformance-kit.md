# Conformance kit for external CXF emitters

**Design note for issue #669, written before any code, and ruled on 2026-11-28 (see
[Rulings](#rulings)).** It fixes what the conformance kit is: what `oce verify --conformance <DIR>`
reads, what it checks, what it prints, and what a green run lets the author of an external CXF
emitter claim. Nothing is built; the build issues are cut from the rulings, without the M3
milestone. The contract the kit runs is [the CXF composite subset](../cxf-composite-subset.md),
Rules 1 to 7, which this note does not change. The owner ruled on 2026-11-28 that v0.6.0 waits on
this note, not on its build (the "Scope ruling, 2026-11-28 (owner)" paragraph of tracking issue
#456, which lists "the #669 note" among what `v0.6.0` waits on), and then that the build moves out
of M3 (ruling 10).

The specification citations are sections of the OpenBuildingControl specification's
[CDL chapter](https://obc.lbl.gov/specification/cdl.html) (§7) and
[CXF chapter](https://obc.lbl.gov/specification/cxf.html) (§8), as numbered on 2026-11-28.

## What the kit is, and is not

It is **a fixed set of cases, compiled into `oce`, and one run that judges an emitter's output for
them**. Each case is a small reference sequence: its CDL source as text, the reference CXF this
engine loads, and an `oce/vectors/v1` set. The emitter's author translates each case's source with
their tool, lists the documents in a manifest, and runs the kit over that directory. A case passes
when the emitter's document loads in this engine **warning-free** (the contract's acceptance
precondition 4: "Accepted means warning-free") and passes the case's vectors.

It is not:

- **A CDL or S231 conformance test.** OBC §8.1 states the relation a translator must keep: "The
  logic described in a CDL implementation is identical to the logic described in its CXF
  representation." The kit can only observe that relation through this engine, on its cases'
  vectors, so it never says "CDL conformant" (decision 6). No published clause defines CXF
  conformance either: the CXF chapter has no conformance clause or test procedure, and the
  commissioning note records that the table of contents of ANSI/ASHRAE 231-2026 lists no
  verification or conformance clause.
- **The engine's own corpus.** `crates/oce-cxf/tests/fixtures/composite_contract/` (29 accepted,
  4 warned, 44 rejected documents) tests the importer; its "Testing your emitter" section asks an
  author to add fixtures and edit pin tables in this repository. The kit is the route that needs
  no fork and no cargo.
- **`oce-conformance`.** That harness "stays verification-only and is never a dependency" (#456,
  notes); the kit uses none of it.
- **A batch verifier.** `oce verify <VECTORS>` stays one set and one subject (vectors decision 34);
  `--conformance` is a separate mode with its own unit of claim (decision 5).

## The run

```text
oce verify --conformance <DIR> [--out <OUTDIR>] [--require-all]
```

1. Read `<DIR>/conformance.json`, the manifest, through the directory's handle
   (`contained::Root::read_document`, issue #771), bounded at 64 KiB.
2. Check the manifest: schema, its `kit_id` against the compiled kit's, each case id known and
   listed once, each path held to the one relative-path rule (`oce-verify`'s `relative_path.rs`:
   no backslash, no absolute path, no empty, `.` or `..` segment) and resolved inside `<DIR>`.
3. Read every listed document once (`Root::open`), each bounded at `oce_api::MAX_CXF_BYTES`
   (8 MiB) and all of them together at 64 MiB, before any engine loads.
4. For each kit case in kit order: `declined` or `missing` if the manifest says so or lists
   nothing; otherwise `run_vectors` with the case's set and the emitter's bytes as subject, under
   the default `VerifyLimits`, and the verdict below.
5. Print the report.

**A case's verdict.** The question each case asks is answered by the emitter's document, so what
`oce verify` reports as exit 2 is here a **`fail`** of the case, not a refusal of the run:

| Outcome of the case's run | Status | `reason` |
| --- | --- | --- |
| the receipt passed and `load_warnings_total` is 0 | `pass` | — |
| `subject-load-failed` | `fail` | `load-refused`, with the engine's `diagnostic_codes` and the `composite/<rule-id>` ids its messages start with |
| the receipt has `load_warnings_total > 0` | `fail` | `load-warned`, with the warning codes |
| a bind refusal caused by the subject: `unknown-input`, `ambiguous-input`, `unknown-output`, `ambiguous-output`, `param-path-unknown`, `param-path-ambiguous`, `param-refused`, `value-type-mismatch`, `unsupported-port-type`, `enum-port-unsupported`, or a budget the subject's bytes exceed (`too-many-load-bytes`, `too-many-frame-bytes`) | `fail` | `bind-refused`, with the verify code |
| the receipt failed or is `no_data` | `fail` | `vectors-failed`, with the receipt's `receipt_id` |

Every other verify code (a frame budget, `window-uncovered`, a run refusal) depends only on the
kit's own vector set, so the kit's self-test makes it unreachable for a document that loads; if it
happens anyway it is exit 2, a kit defect, never a verdict.

## The manifest, `oce/conformance-manifest/v1`

Strict JSON under the vector reader's profile (closed objects, no repeated key, no control
character):

| Key | Type | Meaning |
| --- | --- | --- |
| `schema` | `"oce/conformance-manifest/v1"` | |
| `kit_id` | string | the kit the documents were produced for, `kit:fnv1a128:<32 hex>`; must equal the compiled kit's |
| `emitter` | object | `{ "name", "version" }`, at most 256 bytes each, copied into the report (OBC §8.4 lets a CXF document name its generator; the manifest always does) |
| `cases` | array | one entry per case, at most the kit's case count: `{ "id", "document" }` (a relative path) or `{ "id", "declined": "<reason>" }` |

## The report

The product is the `oce-report/1` report (`command: "verify"`) with one more key, `conformance`,
as `diff` carries its `oce-diff/1` object in the report:

| Key | Meaning |
| --- | --- |
| `kit_id`, `engine_version` | the compiled kit and `oce_api::ENGINE_VERSION` |
| `rules_catalog` | the rule ids of `tools/reference-catalog/oce-cxf.composite-rules.json` the engine was built with, in catalog order |
| `emitter` | as the manifest gives it |
| `cases` | one entry per kit case, in kit order: `id`, `covers` (the contract rules it exercises), `status` (`pass`, `fail`, `declined`, `missing`), and by status `reason`, `receipt_id`, `content_id` and `reference_content_id` (informative: an emitter may name instances differently and still pass) |
| `totals` | counts per status |
| `claim` | the one sentence decision 6 fixes, filled in, only when the exit is `0` |

With `--out OUTDIR` each attempted case's vector receipt is written atomically to
`OUTDIR/cases/<id>/receipt.json`, under the guards `verify --commission --out` already has
(`commission_out.rs`, `atomic_write.rs`), and the report goes to stdout.

| Exit | When |
| --- | --- |
| 0 | every case is `pass` or `declined`, none `missing`; under `--require-all`, none `declined` |
| 1 | a case is `fail` or `missing`; under `--require-all`, one is `declined` |
| 2 | usage; an unreadable, over-size or refused manifest; `kit-mismatch`; a document that cannot be read or lies outside `<DIR>`; a kit defect; an I/O failure |

**New error codes**, each exit 2 with the report, listed by `oce vocab`: `manifest-refused` (with
the strict reader's cause), `kit-mismatch`, `case-unknown`, `case-duplicate`,
`too-many-case-bytes`. Path and read refusals reuse the codes `verify` already reports.

## Rust API sketch

```rust
// oce-verify, module `conformance`: opens no file, like the rest of the crate.
pub struct Kit { /* the compiled cases */ }
impl Kit {
    pub fn builtin() -> &'static Kit;
    pub fn kit_id(&self) -> &str;                 // kit:fnv1a128:<32 hex>
    pub fn cases(&self) -> &[KitCase];            // id, covers, source text, reference CXF, set
}
pub struct Manifest { /* … */ }
impl Manifest {
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Manifest, ConformanceError>;
}
pub fn run_conformance(
    kit: &Kit,
    manifest: &Manifest,
    documents: &[(&str, &[u8])],                  // path as listed, bytes read by the caller
) -> Result<ConformanceReport, ConformanceError>;
```

The CLI adds `VerifyMode::Conformance` beside `Vectors` and `Commission` (`oce-cli/src/lib.rs`).

## Fixtures

`crates/leverage/oce-verify/kit/<case-id>/` holds `case.json` (`id`, `title`, `covers`), the CDL
source `source.mo` (text for the author, never parsed, standing rule 1), `reference.cxf.jsonld`
and `vectors.json`. The kit's id is the FNV-1a-128 of the canonical concatenation of those files,
as `spec_id` is formed. The first cut, about a dozen cases, one shape each:

| Case | Covers |
| --- | --- |
| `flat-leaf-chain` | the flat subset, no composite |
| `nested-one-level`, `nested-two-levels` | Rules 1 to 3, flattening and order |
| `parameter-inheritance` | Rule 5: composite scope, forward references, shadowing |
| `boundary-pass-through` | Rule 6: boundary elision |
| `has-instance-interface` | Rule 7's `hasInstance` derivation |
| `conditional-removed` | active nodes (OBC §7.7.4 conditional removal) |
| `array-flattened` | Rule 7 and OBC §8.6: the source's arrays flattened as §8.6 spells them, `A[1]` as `A_1` and `B[1,2]` as `B_1_2`, row-major |
| `replaceable-resolved` | Rule 7 and OBC §7.14: the keywords "evaluated and removed" |
| `expression-preserved` | OBC §8.6: expressions preserved by default, grounded by the engine |
| `single-assignment` | OBC §7.10, the contract's double-driver section |

## Rulings

Ruled on 2026-11-28, on GitHub #820. The owner ruled decisions 2 and 10 explicitly. The others
were put to the owner as accepted as the note recommends unless the owner objected, and none was
raised. Each ruling keeps what it rejected and why.

1. **`<DIR>` is the emitter's output: a manifest and the documents it lists; the kit is compiled
   into `oce`.** *Accepted as recommended, 2026-11-28.* As the issue recommends, with the kit in the
   binary rather than read from a path, so a report's `kit_id` and `engine_version` name exactly
   what ran. Rejected: `<DIR>` as the kit (the emitter's output would then need a second argument
   and the kit could be edited between runs); reading the kit from the repository at run time (two
   binaries could disagree on one path).
2. **Every case is behavioural, and every case expects a clean load.** *Owner ruling, 2026-11-28.*
   The issue's recommendation is two kinds, the structural kind expecting "a refusal with a given
   `DiagCode`". The specification contradicts that kind: an emitter's job is a document that loads,
   and for the constructs the contract rejects the specification itself tells the translator what to
   do instead: OBC §7.14, "When translating CDL to CXF, the keywords" `replaceable`, `constrainedby`
   and `redeclare` are evaluated and removed; OBC §8.6, "array references shall either be preserved
   or flattened", the choice made by "the software tool that generates CXF". So a case whose source
   holds such a construct expects the emitter's resolved or flattened document to load and pass; a
   refusal is that case's `fail`, reported with the rule id the engine named. The rejecting rules
   stay covered where they are tested today, the `rejected/` corpus. Rejected: a structural kind
   that asks an emitter to write a document the engine refuses (no real emitter is built to do that,
   and a green case would prove only that the engine refuses, which the corpus already pins); a
   structural kind that checks load only (it proves a document loads, not that it means the source).
3. **Exact vectors by default; a `within` window where a case's parameters are expressions an
   emitter may evaluate.** *Accepted as recommended, 2026-11-28.* The issue made `within` wait on
   #656's build. That build has landed (#684, GitHub #741: `oce-verify` reads `within`, `of` and
   `when` today, `lib.rs`). The case for tolerance is in OBC §8.6: "By default, the expressions
   shall be preserved," but a tool may evaluate them, and an emitter that evaluates `2*k` in its own
   arithmetic may differ from the engine's grounding in the last bit. So only `expression-preserved`
   and any later case of its kind carry a `within` window on its Real outputs, with `rtoly` at
   `1e-12` and the reason in its `case.json`; every Boolean and Integer output, and every other
   case, is exact. Rejected: tolerance everywhere (it would hide an emitter that drops a parameter's
   last digits); exact everywhere (it fails an emitter for a choice §8.6 allows).
4. **The report is `oce-report/1` with a `conformance` object; each case's receipt is the citable
   artefact.** *Accepted as recommended, 2026-11-28.* The issue asked whether it is a third `kind`
   of `oce/receipt/v1`. The code argues against it: `ReceiptHeader` (`oce-verify/src/receipt.rs`)
   has one `content_id` (the subject's) and one `spec_id` (the set's), both meaningless for a run
   over a dozen subjects and sets, and `receipt_id` would hash a report whose inputs are the
   emitter's paths. The `diff` verb is the precedent for a product carried in the report. Exit
   statuses as the table above: 0 / 1 / 2 by the one `oce` rule. Two refinements of the issue's
   text: a document that does not load is a `fail` (exit 1), not exit 2, because it answers the
   question; and a case is `declined` (the emitter does not support it, said in the manifest) or
   `missing` (not listed), the first tolerated unless `--require-all`, as `--require-mutants-caught`
   tightens `verify`. Strongest alternative: a `conformance` receipt kind with a header of its own,
   so one id names the claim; rejected for now because a receipt kind changes `oce/receipt/v1`'s
   closed header for one consumer, and the per-case receipts already make every pass checkable.
5. **`--conformance` is the one batch entry, stated plainly.** *Accepted as recommended,
   2026-11-28.* The unit of the claim is the kit, so the run is over the kit, and the cases are the
   kit's, never the caller's: a manifest cannot add a case, so this is not the `oce verify --all`
   that vectors decision 34 declined. `oce verify <VECTORS>` and `--commission` stay single
   (commissioning decision 35). It is a mode of `verify`, as `--commission` is, so the `VerifyMode`
   split already in `oce-cli` takes it. Rejected: a new verb (`oce conform`), which would split
   verification across two verbs for no new capability; looping `oce verify` over the cases in a
   script (the claim would then be the script's, not the engine's).
6. **The claim is bounded, and printed.** *Accepted as recommended, 2026-11-28.* A green run's
   `claim` reads: "The documents of *emitter name version* pass *N* of the *M* cases of kit *kit_id*
   under Open Control Engine *version*: they load warning-free in its flat and composite CXF subset
   and pass each case's vectors; *K* cases were declined." Never "CDL conformance", "CXF
   conformance" or "S231 conformance": OBC §8.1's identity of logic is a property of all inputs, and
   the kit samples one vector set per case through one engine. The report carries `engine_version`,
   `kit_id` and the rule catalog's ids rather than the issue's "content hash of the contract
   document": the Markdown moves with every prose edit, while the catalog is what the drift guard
   (`crates/oce-cxf/tests/composite_contract_doc.rs`) already holds to the code. **What the kit
   cannot cover**, said in its README and in `docs/cxf-composite-subset.md`'s "Testing your emitter"
   when the build lands: preserved arrays of connectors or instances (spec-valid under §8.6, refused
   by Rule 7), vector-port instances (`composite/vector-port-instance`), cross-document class
   libraries (#369), extension blocks (§7.13, refused before 1.0), and anything the cases' vectors
   do not exercise. Rejected: a claim against the specification; a report with no claim sentence,
   which leaves every reader to compose their own.
7. **The code is a module of `oce-verify` and a mode of `oce-cli`'s `verify`.** *Accepted as
   recommended, 2026-11-28.* As the issue recommends, and confirmed: `oce-verify`'s Cargo manifest
   depends on `oce-api` and `oce-replay` only (`crates/leverage/oce-verify/Cargo.toml`),
   `run_vectors` takes bytes and opens no file, and the CLI's `contained::Root` already reads a
   document and the files it names inside one directory handle. Nothing from `oce-conformance`.
   Rejected: a new leverage crate (one module's worth of code, and the dependency rule is the same).
8. **The cases live in `crates/leverage/oce-verify/kit/`, are written for the kit, and are published
   by being tracked and listed in the book.** *Accepted as recommended, 2026-11-28.* Each
   `case.json` names the `composite_contract` fixture its shape comes from, but the kit does not
   read that corpus: it is `oce-cxf`'s test data, which a leverage crate cannot depend on, and its
   documents test the importer, not a translation of a source. About a dozen cases of a few blocks
   each keep standing rule 7 ("only the minimal conformance corpus"); a G36 sequence is never a
   case. The book lists the kit's README, whose case table a test pins to the compiled kit.
   Rejected: `tests/fixtures/` (the cases are compiled into the library, not test data); cases taken
   from the vendored modelica-json translations (seven of 45 load today, #633, and they are
   sequences); cases in `open-control-library` (the kit must ship with the engine that judges it).
9. **Bounds: a 64 KiB manifest, the kit's case count, 8 MiB a document, 64 MiB together, each a
   typed refusal; `VerifyLimits` unchanged per case.** *Accepted as recommended, 2026-11-28.* Files
   read are the manifest plus one per listed case, at most the kit's count. The work is the kit's:
   its vector sets fix the frames and instants, and the two budgets the emitter controls through its
   bytes (`max_total_load_bytes`, `max_total_frame_bytes`) bound the rest, a refusal of either being
   that case's `fail`. With a dozen small cases the worst admitted run is the sum of a dozen
   budget-bounded runs. Rejected: a separate whole-run work budget (the per-case budgets already
   bound each term, and the case count is fixed by the kit, not the caller).
10. **The build moves out of M3, ordered with #369 and landing before #369's first build PR.**
    *Owner ruling, 2026-11-28.* *For M3:* the contract is stable now and the kit is its published
    face; the build is small (one module, one mode) on code that exists; v0.6.0 could say an
    external emitter has a test. *For moving:* no external emitter exists yet; the one upstream
    emitter, modelica-json at the vendored pin, would mostly fail it (seven of 45 translations load,
    #633; the Building 33 translation is refused for `undefined` parameter values, #760); and #369
    (cross-document classes, vector ports and instances) changes Rule 7, which would change the
    kit's cases and its "cannot cover" list. The owner already ruled that v0.6.0 does not wait on
    the build. *Ruled:* the build is outside M3. M3 closes on this note, and the build issues are
    cut with no milestone and ordered to land before #369's first build PR, because the kit is the
    measure #369's build is judged by: "translations load" becomes "the pinned modelica-json output
    passes the kit". #369 carries no GitHub milestone today (the planning record places it in M7),
    so the ordering is stated on the build issues themselves. Rejected: building in M3 for a claim
    nobody can make yet; dropping the kit.

## Test plan

- **Edge cases.** Every manifest refusal at its bound and one past it (64 KiB, 8 MiB, 64 MiB, the
  case count); a case listed twice, an unknown case, a `kit_id` one digit off; paths with a
  backslash, `..`, an absolute path and a link out of `<DIR>`; a declined and a missing case with
  and without `--require-all`; a document that loads with one warning (`fail`, not `pass`); a
  document refused under each rule a case covers, with the rule id read from the message prefix;
  an empty manifest (every case `missing`, exit 1).
- **Goldens.** The report and each case's receipt for the reference documents, blessed and
  compared byte for byte; the kit's case table in the README pinned to `Kit::builtin()`; the
  `kit_id` pinned, so a case edit is a declared change.
- **Oracle.** The kit's self-test: every case's `reference.cxf.jsonld` passes its own vectors, and
  for each case a hand-made broken variant (a dropped parameter, a swapped connection, a preserved
  array) fails with the reason the table predicts. Where a pinned modelica-json run is available
  (Docker, by hand), its output for each case is recorded as evidence, not as a gate.
- **Determinism.** Two runs give a byte-identical report; the cases run in kit order whatever the
  manifest's order; a permuted manifest gives the same report.

## Out of scope

- Any change to `docs/cxf-composite-subset.md`'s rules, to `oce-api`, `oce-cxf` or
  `oce-conformance`.
- Cases that need a cross-document class library or vector ports (#369).
- A signed or hosted claim; an emitter registry; fetching an emitter's output.
- Running the emitter: the author runs it; the kit judges what it wrote.

## Build issues the rulings imply

Cut with no milestone, each ordered before #369's first build PR:

1. `oce-verify`: the kit, the manifest reader and `run_conformance`, with the first cases and the
   self-test.
2. `oce-cli`: `verify --conformance`, `--out` and `--require-all`, the codes in `oce vocab`, the
   README tables and transcripts.
3. Docs: "Testing your emitter" in `docs/cxf-composite-subset.md` points at the kit; the kit's
   README in the book.
