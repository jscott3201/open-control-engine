# Versioned facade contracts

The `oce-api` contracts describe metadata and evidence independently of a loaded engine.
Load entry points return a plain-data `LoadedModel` beside their report or receipt. Storage ports
belong to `oce-store` and are not facade exports. There is no enumerated surface baseline before 1.0;
the [product contract](product-contract.md) and pre-1.0 change control still apply.

For repeated independent runs, `Engine::into_run_seed` consumes a pristine load and
`RunSeed::fresh_engine` creates a new engine from it. A [run seed](host-responsibilities.md#start-independent-runs-from-one-load)
is process-local and has no wire contract.

## Crates a host may link

The leverage crates are outside the 1.0 API freeze (owner decision of 2026-12-18 on
[issue #1241](https://github.com/jscott3201/open-control-engine/issues/1241)), which is the `oce-api`
facade, with one exception: `oce-cadence`
([issue #1190](https://github.com/jscott3201/open-control-engine/issues/1190)) joins the freeze. It
has no dependencies and is the one leverage crate built to be embedded, in firmware too. Whether other supported entries join it, such as the `no_std` `oce-graph` frame and blob
entries and `oce_blocks::catalog()`, is the separate inventory in section O-04 of the design note
`docs/design/observation.md`; this section does not settle it. It covers `oce-api` and the
leverage crates only.

Nothing is published to crates.io, so a host depends on `oce-api` through git, pinned to a release
tag or an exact commit. The leverage crates under [`crates/leverage/`](../crates/leverage/README.md)
sit above the facade, and every one of them is `publish = false`. A host may depend on any of the
eight libraries among them the same way, at an exact commit and at its own risk: before 1.0 their
public types, wire formats and error codes may change without notice. Where a crate's README or
rustdoc calls a code stable, it means a fixed spelling to branch on in place of message text at one
commit, not a code that survives a move of the pin. A change to one of these crates can land with
no deprecation period. The changelog normally flags it (**Breaking (API):** names the crate;
**Breaking (format):** marks a changed format), so read it when you move the pin, but that is a
convention of this repository and not a notice you can rely on.

Pin every entry to the same commit (`rev`) or the same release tag: `oce-api` and every leverage
crate you use. They depend on each other and on `oce-api` (`oce-author` on `oce-vocab`, `oce-diff`
on `oce-author`, `oce-verify` on `oce-replay`, `oce-registry` on `oce-author` and `oce-verify`),
and they are built and tested together only at the same commit.

```toml
[dependencies]
oce-api = { git = "https://github.com/jscott3201/open-control-engine", rev = "<commit>" }
oce-verify = { git = "https://github.com/jscott3201/open-control-engine", rev = "<commit>" }
```

Spell every entry the same way: `rev` on all of them, or the same `tag` on all of them. Cargo
treats a tag and the commit it names as different sources and builds `oce-api` twice, so the types
of one copy do not match the other.

| Crate | May a host pin it by commit? | What may change without notice before 1.0 (not an exhaustive list: behaviour, limits and defaults may change too) | In the 1.0 API freeze? |
| --- | --- | --- | --- |
| `oce-api` | Yes, at a release tag or an exact commit | Its surface may still change until the freeze | Yes; what else the freeze covers is open (O-04 of `docs/design/observation.md`) |
| `oce-author` | Yes, at the host's own risk | Public types; the wire form and its JSON Schema, the text form and the CXF it emits; the finding, wire, parse and import codes | No |
| `oce-registry` | Yes, at the host's own risk | Public types; the `oce/registry/v1` index and its schema, the selector and the path grammar; the refusal codes | No |
| `oce-verify` | Yes, at the host's own risk | Public types; `oce/vectors/v1`, `oce/receipt/v1`, `oce/commissioning-spec/v1`, the `units/v1` table and the schemas; every error code | No |
| `oce-replay` | Yes, at the host's own risk | Public types; the `OCETRACE` trace bytes and the missing-sample policy; the error and refusal kinds | No |
| `oce-diff` | Yes, at the host's own risk | Public types; the `oce-diff/1` data and its text and Markdown renderings; the `DiffError` codes | No |
| `oce-bind` | Yes, at the host's own risk | Public types; the `oce/bind/v1` request and its JSON Schema, the `oce/equipment/v1` index and the report; the decision and refusal codes | No |
| `oce-vocab` | Yes, at the host's own risk | Public types; the generated and curated data files, the note kinds and the unit scale-factor table | No |
| `oce-cadence` | Yes, at the host's own risk | Public types, the refusals and their order. The instant rule, `t0 + k * period` with one rounding of the product and one of the sum, is held by a golden table. The frame-continuity rule, its checks and their order are held against a reference model and a golden table of verdicts | Yes: it joins the `cargo public-api` baseline planned for [1.0](status-and-roadmap.md#milestones) |
| `oce-cli` | Not as a library: it ships the `oce` binary, and its library target serves that binary and its tests only | Not covered by this statement; the CLI's own contract is in [its README](../crates/leverage/oce-cli/README.md), and a change to it is marked **CLI:** in the changelog | Not decided here |

This table is documentation, and nothing checks it. The
[package validator](ci-and-the-gate.md#the-package-validator) reads each crate's `publish` flag and
refuses a publishable crate that depends on a private one, but it does not require a leverage crate
to stay `publish = false`. A new leverage crate, or a change to one's flag, needs this table updated
by hand.

## Identity glossary

- **`DomainKey`** is a database-free semantic key DTO, defined in `oce_model::resolved_model` and
  re-exported as `oce_api::DomainKey`. In `LoadReport.model_id` and `LoadedModel::model_id` it
  carries the loaded model's authored top-composite identity when
  available, otherwise the documented deterministic projection key. **Model id** is the prose role;
  there is no separate Rust `ModelId` type.
- **`ConnectorId`** is a dense, zero-based connector/index identity within one loaded flattened
  model. It is not durable and has no cross-reload, cross-model, or host-control identity guarantee.
- **`PointHandle`** belongs to the `oce-store` port, not the facade. The engine neither mints,
  validates nor retains one: a host that binds points through a storage adapter does so from
  `LoadedModel::input_points()`, outside the engine.
- **Catalog content tag** identifies all canonical facade metadata bytes within catalog schema
  revision 1. It is distinct from the existing registry fingerprint and state compatibility key.
- **Contract descriptor revision** versions one facade domain's shapes/semantics. HostTick's
  descriptor remains descriptive; it is not a new state-wire or execution-profile selector.
- **Host build identity** remains consumer-owned and includes the host's source/build/features
  qualifications; catalog metadata alone cannot establish it. The compatibility descriptor's OCE
  package version is only a public build fact, not a unique build identity.
- **Engine version** is `oce_api::ENGINE_VERSION`, an `EngineVersion` holding the major, minor and
  patch of the workspace version; a pre-release or build suffix is dropped (issue #536). Every
  compiled-schedule blob and state snapshot this build writes carries it in its header. Each
  decoder accepts only this value, and `EngineVersionMismatch` names it as `expected`
  ([state contract](state-compatibility.md#wire-revision-and-integrity),
  [blob refusals](compiled-schedule-blob.md#which-refusal-wins)). Recorded beside stored bytes, it
  tells which of them this build will refuse by version. A match predicts only that check: the
  integrity and restore checks still apply. `EngineVersion` has no `Display`, `Hash`,
  `Ord` or serde, so a host keys by its three fields. It is a release version, not a host build
  identity. It is also not the
  descriptor's `oce-api-version`, which keeps the suffix. The facade-contract check compiles a
  host-side use of it from `oce-api` alone.
- **Canonical content identity** is `ContentId` (`oce:canon1:` and a SHA-256 digest), minted only
  by `Engine::content_id` over the loaded flat graph (GitHub #470, [design
  note](design/content-id.md)). It is distinct from `CatalogContentId`, authored `DomainKey`,
  executable compatibility, export bytes and build identity. It is independent of authored
  [order](cxf-composite-subset.md#ordering-and-identity-contract), JSON spelling and instance
  namespace, and moves with any parameter bit, name, wiring, class or boundary I/O definition.
  `ExportReport::complete` separately says whether an export is partial; the report carries no id.
  `Engine::canonical_content_bytes` returns the bytes the id hashes, for recomputing the SHA-256 or
  for diagnostics; no decoder is provided or promised.
  [Stored bytes are opaque](host-responsibilities.md#stored-bytes-are-opaque) has the rule for these
  bytes and for comparing ids. A minting failure is `OcError::ContentId` with a `ContentIdError`
  (`UnnamedBlock`, `UnregisteredClass`, `UnknownEnumClass`, `MalformedModel`, `TooLarge`), reachable
  only from a hand-built model. A load refuses a model with no id with that same error, and one no
  durable snapshot can be taken of with `OcError::State` (`IneligibleModel`) (issue #817), so every
  loaded model has an id and a snapshot; no public load path builds a hand-built model.
- **Compatibility descriptor** versions the closed public-fact receipt itself.
  An equal descriptor is not a generation fence. Equality does not establish executable identity,
  model-specific IO equality, state compatibility or trust.

Frame preparation and latest-state inspection resolve model-local connector identities in the IO
inventory, not storage handles. Load calls no storage port. Preparation admits only complete
executable boundary inputs with exact types
and declared domains. The private incarnation fence
is distinct from authored model identity and is neither portable nor serialized into state bytes.

## Catalog ownership and identity

`oce_api::catalog()` returns facade-owned `CatalogEntry` values with static metadata strings and
owned vectors. A caller can clone them without retaining an engine or depending directly on
`oce-blocks`. The [sole-facade consumer fixture](../crates/oce-api/tests/fixtures/catalog_consumer.rs)
adapts every rule payload and all Studio-shaped catalog fields under the default build; `oce-api`
declares no cargo features. The companion catalog is also supported.

Entries retain registry order; ports, rules, defaults and enum members retain declaration order.
The projection includes canonical class paths, ordered port kinds/names, named/positional/width-driven
regimes, every rule and default payload, structural-width flags, conservative statefulness and
reserved lowering identities. An exhaustive dispatch inside the registry owner requires a complete
adapter for each rule variant.

`oce_api::parameter_limits()` has the limits of single classes that a load and a parameter change enforce
beside the rules of the entries. Checks that a value is finite, given, worked out or used in place of a
given one, are in neither. It is a list of its own: the catalog JSON, its content tag, content ids and
class signatures do not cover it, so equal tags do not prove that two engines refuse the same values. A row
gives rules in the form of the catalog's, and the parameters whose worked-out value is held to the
rules where a model leaves them out, each with its operand and formula. The rule
`RealQuotientGreaterOrEqual` is only in this list, so `catalog.schema.json` has no form for it.

Default-parameter ports are a metadata view; resolved instance arity can differ. Conservative
statefulness is a class hint: for example, hysteresis-free comparators resolve algebraically.
Reserved entries describe engine lowering identities and cannot be authored in CXF. Units,
quantities, palette display policy and host ontology are not supplied by the catalog.

`catalog_to_json` serializes schema revision 1 as compact UTF-8 JSON with lexical object keys and
one trailing LF. Arrays preserve their input order. All fields are present, with absent port names
and optional rule names encoded as null. Integer payloads are JSON integers. Real bounds and
literals are sixteen lowercase hexadecimal digits of the exact binary64 bits; this preserves
signed zero, infinity and NaN payloads without introducing a general value codec. The function
serializes caller-supplied DTOs without validating them.

`CATALOG_JSON` contains the [packaged artifact](../crates/oce-api/contracts/catalog.json).
`CATALOG_SCHEMA_REVISION` and the [catalog schema](../crates/oce-api/contracts/catalog.schema.json)
identify its shape. `catalog_content_id` hashes ASCII `oce:catalog:1`, one NUL byte, and every
canonical JSON byte using FNV-1a-128, returning `catalog:1:fnv1a128:` plus 32 lowercase hex digits.
All fields, rule/default payloads, flags and array order affect the tag. It is a non-security
content identifier, with no authentication or engine-build compatibility guarantee. The existing
registry fingerprint, state format and execution ABI do not change.

The [catalog example](../crates/oce-api/examples/catalog_contract.rs) writes the live canonical
catalog, or writes every packaged descriptor when passed `schemas`. Schema artifacts are authored
contract descriptions; repeated export checks their exact bytes, not derivation from Rust source.
The catalog golden is a metadata regression artifact. A separate byte-arithmetic hash oracle and
[provenance note](../crates/oce-api/tests/fixtures/catalog.provenance.json) record its evidence limits.

## Immutable producer evidence

`Engine::load_cxf_with_receipt` and `Engine::export_cxf_with_receipt` use the same pipelines as
`load_cxf` and `export_cxf`. Their success receipts contain the report and an independently captured
`DiagnosticReceipt`. `into_parts` separates them, so caller edits to report warnings cannot change
the receipt's provenance. The report-only entry points avoid this additional allocation.

Failures return `OperationFailure`: terminal stage, completed-stage and terminal diagnostics, and
the original `OcError`/standard error source chain. JSON and projection errors can carry no
diagnostics; terminal stage and error context still explain failure. No engine code is invented.
An algebraic-loop refusal records one `Error` per member of one concrete cycle at stage `Schedule`
while the records fit the stage budget:
`algebraic-loop` for a connector-level feedthrough cycle (subjects are member connector identities)
and `block-algebraic-loop` for a block-granularity cycle that atomic firing cannot order (subjects
are member block identities). A `block-algebraic-loop` refusal does not mean the model breaks CDL's
model of computation (OBC §7.16). No connector-level
cycle exists, so the model may be CDL-legal, and the refusal is a
fail-closed engine coverage limit. The message says so and suggests splitting the block. The block
shapes that can trigger it and the remedies are listed under
[Atomic block firing refuses some CDL-legal feedback](cdl-coverage.md#atomic-block-firing-refuses-some-cdl-legal-feedback),
and scheduling such models is tracked in GitHub issue #347. A `continuous-loop` refusal (issue #1208)
is the third code: a feedback loop closed through the state of a `CDL.Reals.IntegratorWithReset` or
`CDL.Reals.MovingAverage` with no `CDL.Discrete` block on it. The model is CDL-legal, and the
refusal is a coverage limit of this engine
([Loops closed through a continuous block](cdl-coverage.md#loops-closed-through-a-continuous-block-are-refused)).
Its subjects are member connector identities in cycle order from the state edge's input, at most
`oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS` (32) of them; `<n>` in each message is the length of the
whole cycle, and the last listed member of a longer cycle names its next member as `not listed`.
CXF loads use authored IRIs. Exactly
one cycle is reported even when several exist: a depth-first search over the connectors (or blocks) left unscheduled, visiting roots
and successors in declaration order, reports the first cycle it closes. Like every receipt, the
records are in **subject order, not loop order**. Each message is bounded independently of the loop
length and has the form `<kind> member <k> of <n>; next member: <identity>. <cause and remedy>`,
where `<k>` is the member's 1-based loop position; ordering records by `<k>`, or following each
subject to its next member, reconstructs an untruncated loop. On overflow the records cover a
prefix in loop order before sorting; use the original error for the complete cycle.
The message is still display text, not a
machine field: the `DiagnosticKey` has no position field, so this is the only carrier. The
`OperationFailure::error` chain carries `OcError::Build`, or `OcError::LoadContext` after a
prior warning. Its display lists every member in loop order. `load_cxf` returns the error
without receipt records. An unloaded export reports `export-unsupported`. An imported export
that would lose a captured endpoint reports `io-identity-loss` without partial bytes.
Engineering profile diagnostics are `io-placement`, `io-duplicate`, `io-shape`,
`io-value`, `io-conflict` and `io-limit`. Only a repeated direct node member or a
duplicate setting uses `io-duplicate`; unrelated JSON repeats remain `malformed-document`.

Producer stages are explicit boundary labels, not inferred from codes. The ranks are:

| Rank | Stage |
| --- | --- |
| 0 | Import: serialized admission, parse/resolution, including the CXF resolver's internal passes |
| 1 | AttributeUnification |
| 2 | Validation |
| 3 | Instantiation |
| 4 | Schedule |
| 5 | Semantics |
| 6 | Projection: the plain-data resolved-model projection returned in `LoadedModel` |
| 7 | Export |

The diagnostics schema is revision 1, like every other contract descriptor here, and stays 1
until 1.0.0: a change to the stages or the ordering is made in place (issue #509).

The ordering is stage rank, subject category/presence and exact UTF-8 subject text, code string,
then severity rank (`Error=0`, `Warning=1`, `Info=2`). `Absent` sorts before `Opaque`; an empty
present string differs from absence. Subjects can identify authored or synthetic nodes, classes
or positional content. Current producers do not supply reliable subject provenance, so the facade
preserves opaque text without URI/Unicode normalization or guessing. Hosts own authored-target mapping.

A finding about a parameter value that the block does not run on carries two numbers:
`DiagnosticRecord::replaced()`, and `Diagnostic::replaced()` on a report's own finding, give the value
that the model gives and the value that is used ([an example](host-responsibilities.md#a-short-period-of-variablepulse)).
Every other finding has none. They are outside the key too.

`DiagnosticKey` equality/order excludes display messages. Equal machine records retain multiplicity
and producer-relative tie order, without a prose tie-breaker or uniqueness claim. Code strings are
extensible. There is no deduplication or stable human-message promise. The receipt itself
truncates nothing: it records every diagnostic each stage returns. Import, attribute unification,
validation, instantiation, schedule evidence, semantic resolution and export each have their own 8 MiB budget
for messages and subjects, counting repeated subjects per record. A longer list ends with one
`resource-limit-exceeded` error counting the omitted diagnostics. That record has no subject,
so it sorts before records with subjects at its stage
([a refusal list is a bounded answer](host-responsibilities.md#a-refusal-list-is-a-bounded-answer)).
Instantiation, schedule and semantic findings charge exact subjects; only the closing error
uses a bounded, escaped excerpt of the first omitted subject. Constructed-block (`Instantiation`)
and run-state (`Schedule`) refusals record the block and requested and maximum word counts
when the record fits. Otherwise the receipt holds only the omission error for that stage;
the typed build error still carries the block and both counts.
Receipt ordering does not reorder the report's `all_diagnostics` or warnings. The
[receipt schema](../crates/oce-api/contracts/diagnostics.schema.json) describes this separate revision.

## Other contract descriptors

`contract_descriptors()` returns all seven domain/revision/artifact descriptions. Catalog uses
JSON Schema 2020-12. Other artifacts describe actual Rust fields and semantic limits in JSON;
they do not promise new JSON wire codecs or schema-driven runtime validation.

| Domain | Actual contract and limits |
| --- | --- |
| [Values](../crates/oce-api/contracts/values.schema.json) | Existing `Value`, `ValueType` and `ConnectorId` aliases remain. Real values use bit-preserving binary64; enums retain class and ordinal. Constructor representability does not establish operation-specific validity. Connector IDs are model-local indices. |
| [IO](../crates/oce-api/contracts/io.schema.json) | Exact connector domains and key roles, declarations and opt-in requests. Enums retain class and ordinal range; strings are metadata. |
| [Parameters](../crates/oce-api/contracts/parameters.schema.json) | Existing tune-at-rest rows and available static bounds. Absent bounds do not establish freedom from cross-parameter rules. Unit/quantity provenance is currently absent. |
| [Assertions](../crates/oce-api/contracts/assertions.schema.json) | Each warning retains its class, executable-local `block_index`, `RuntimeWarningCode`, exact message, model time and level. Resolve the optional authored IRI with the emitting frame's `instance_path`. False Assert inputs emit `assert-condition-false` each evaluation with the authored message; true is silent. A `Line` with either limit on emits `line-support-points-not-increasing` each evaluation in which `x2 > x1` is false (#767). |
| [Execution profile](../crates/oce-api/contracts/execution-profile.schema.json) | Fixed HostTick v1: one advance per accepted complete frame, including equal timestamps; no Modelica same-time event iteration. Descriptive, not a runtime selector or snapshot revision. |

Every completed frame retains warnings. There is no public no-op-sink execution profile or engine
write-back route. Load has no external side effect and commit ordering is unchanged. These descriptors add no rollback,
escalation, scheduler, equipment policy or safety guarantee. Collection preserves duplicates;
MovingAverage, Derivative, SunRiseSet and SampleTrigger implement their own warn-once state. The separately documented
serialized [admission](host-responsibilities.md#treat-untrusted-cxf-as-untrusted-input) and
[replacement](host-responsibilities.md#load-replacement-leaves-no-external-effect) policy
uses `Import` for byte refusals without adding/reordering stages or changing descriptor bytes.

## Consumer responsibilities

Adapters can depend on `oce-api` alone for the typed catalog and receipts. Studio owns its
source/build/features identity, catalog policy, diagnostic truncation and authored-target mapping.
The facade catalog content tag identifies catalog bytes, not the consumer's build. The
[compiler controls](../scripts/facade_contract/check.py) check selected public and absent names;
cross-architecture checks and downstream qualification require separate evidence.

## Closed host compatibility descriptor

`CompatibilityDescriptor::current(None)` captures public facade facts without an engine. Passing
`Some(&content_id)` additionally records the canonical content id `Engine::content_id` minted. A
model whose export is refused still has an id, so export failure never withholds the line. No load
or export is performed implicitly. This additive artifact does not add an eighth `ContractDomain`
or change the seven existing artifacts.

`CatalogContentId` and `ContentId` are distinct read-only types. Hosts can borrow their tag strings
with `as_str()` or print them; `ContentId::parse` is a checked parser of the exact `oce:canon1:`
text, for a host comparing a stored id. Neither converts from an authored `DomainKey`, an arbitrary
string, or the other category. No speculative executable, generation or state-wire type is
exposed. The owned descriptor survives engine reload/drop; capture again for changed content.
Capture neither observes nor changes run state.

### Canonical bytes and comparison

`Display` / `to_string()` is the complete revision-1 artifact, not Debug output. UTF-8 lines occur
in exactly this order, with no spaces, BOM or CR, decimal revisions without leading zeros, and one
LF after every line, including the last:

| Label | Covered value |
| --- | --- |
| `oce-compatibility` | Descriptor revision, exactly `1`. |
| `catalog-schema` | Current public catalog schema revision. |
| `catalog` | Verbatim current facade catalog content tag. |
| `io-schema` | Public IO inventory contract revision, not a loaded input-definition digest. |
| `value-schema` | Public value contract revision, not a new value codec. |
| `parameter-schema` | Public parameter metadata contract revision, not instance parameter values. |
| `execution-profile` | Exactly `HostTick-v1`, the canonical label for fixed HostTick v1. |
| `execution-profile-schema` | Public execution-profile descriptor revision (1). |
| `oce-api-version` | Exact Cargo package version, including any pre-release/build suffix. |
| `content` | Verbatim `oce:canon1:` canonical content id, or exactly `none` if none was supplied. |

Every revision above stays 1 until 1.0.0 and a line changes in place (issue #509), so
`oce-api-version` is the line that tells a receipt of one layout from another: a receipt from
another package version never compares equal. The `export` line release 0.4.0 wrote in place of
`content` is outside the grammar and is refused where a persisted descriptor is parsed.
The [absent-content golden](../crates/oce-api/tests/fixtures/compatibility.txt) and
[content golden](../crates/oce-api/tests/fixtures/compatibility_export.txt) are hand-assembled
from those fields, public revisions/version and the independently checked tag goldens (the content
line is the minimal-loop id pinned in `export_cxf.rs`). No source normalization is claimed. Catalog
FNV-1a-128 covers ASCII `oce:catalog:1`, NUL, then all `catalog_to_json(catalog())` bytes including
LF; it starts at `0x6c62272e07bb014262b821756295c58d`, and each byte is XORed, then multiplied by
`0x0000000001000000000000000000013b` modulo 2^128. The content id is SHA-256 over the `OCECANON`
encoding of the loaded graph. The descriptor adds no hash of its own.

`check_compatible` requires exact field equality and returns the first `CompatibilityMismatch` in
canonical order: DescriptorRevision, CatalogSchema, CatalogContent, IoSchema, ValueSchema,
ParameterSchema, ExecutionProfile (label or descriptor revision), Build (package version),
ContentIdPresence, ContentIdMismatch. Either unsupported descriptor revision refuses, even if equal.
There is no SemVer range, wildcard, fallback or coercion. Two absent content ids agree only on absence;
hosts needing content identity separately require presence. Persisted receipts are canonical bytes,
not parsed OCE objects: compare exactly against a newly captured descriptor, refusing unknown
revisions, changed/missing/extra fields and all byte differences. OCE supplies no receipt parser.

### Limits and security

The only build fact is the public `oce-api` package version; `oce-api` declares no cargo features,
so there is no feature selection to record. Compiler, source commit, dependency lock, target, codegen and binary identity are not
captured. In particular, unpublished same-version builds can disagree while these facts agree.
Hosts retain full source/build qualification. Matching descriptors are necessary public-fact checks,
not sufficient execution equivalence, cross-platform numerical evidence, restore eligibility or
release-to-release compatibility. `io()` inventory is not `input_definitions()`; these revisions
do not identify either model's actual IO. LoadReport.model_id remains diagnostic authored/synthetic
identity, never a compatibility key.

The catalog's FNV is non-cryptographic. The content id's SHA-256 is collision resistant, but neither
supplies authenticity or authorization: an id is not a signature. Hosts may hash/sign canonical bytes themselves and own freshness, trust,
generation fencing and equipment policy. OCE is not a signing/PKI authority. State and manifest bytes,
program identities, generation tokens and native frame sequence are absent from these receipts. A
snapshot carries its program's identity (`EngineStateSnapshot::program_identity`), and an exported
program manifest says what it stands for; neither is a build token. Snapshots, restore, frames and admission limits retain their existing rules.

## Complete-frame preparation

`Engine::input_definitions` and `Engine::prepare_frame` implement the preparation part of the
[complete-frame contract](complete-frame-contract.md#current-preparation-api). Discover inputs from
the owned exact-type definitions, not `io().iter().filter(In)`: that point projection includes
internal driven points and omits strings. Supply every canonical definition
once with a real host observation. The definition's exact inclusive bounds are schema domains, not
input values or defaults. Missing values are refused rather than seeded or read from storage.

Pass one complete borrowed-key list to `prepare_frame(time, entries)`.
Preparation returns an owned opaque `PreparedInputFrame` without
staging the loop's valid prefix. The plan carries all fan-out targets and exact native values, but
no storage handles or public connector indices. There is no serializable plan or reusable schema/cache
object. Refresh discovery after successful load/reconfiguration; old plans are invalid after reload
or dirty resume, including same-byte reload and same-value edits. Clean resume and compatible restore
alone preserve the context, while an advanced clock can make the submitted time ineligible.

Preparation does not advance the engine. Pass the owned plan to `engine.execute_frame(plan)`
for one complete transition and an owned `CompletedFrame`. Hosts own quality, freshness,
scheduling, persistence and actuation. Missing observations and duplicate names are refused.

The [public tests](../crates/oce-api/tests/prepare_frame.rs),
[stateful preservation matrix](../crates/oce-api/tests/prepare_frame_preservation.rs), and
[private plan/lifecycle census](../crates/oce-api/src/frame_tests.rs) establish the bounded current
preparation evidence. Execution, shared-core and frame-only contraction evidence make PC-033 through
PC-035 current.

## Complete-frame execution

Collect host observations, call `prepare_frame`, then move the plan into `execute_frame`. The latter
rechecks readiness, incarnation, model time and sequence capacity before staging anything. Any
ordinary returned error preserves the full engine image and consumes no accepted position, although
the Rust plan is moved. On success, retain or clone the returned result rather than relying on
latest-state inspection. Read `time()`, `sequence()`, `outputs()` and `diagnostics()`; there is no serialization API.

The result contains lexical root boundary identities and native typed values, not every internal
output connector or durable column. Distinct declared outputs may share a driver; pass-throughs
occur once. Warning records retain emission order and producer source semantics. No pointer, storage
handle, schedule, deployment token or durable replay identity is exposed. Sequence starts at one,
counts successful native frames only and never resets during this Engine's lifetime, even on reload
or checkpoint rewind. Equal-time success is another transition, never an idempotent retry.

Hosts decide whether to execute and what to do with completed values; persistence/actuation follow outside
this API. See the
[execution contract and evidence](complete-frame-contract.md#current-execution-api).

The single frame path retains the private HostTick evaluation/refresh implementation. Host loops
submit complete frames and own cadence and trace capture. `get_output` and `watch` are latest-state,
non-receipt views, including internal points. There is no raw output view or storage write helper.
Parity evidence covers equivalent complete schedules.

## Slot-indexed execution

A host loop or replay that submits many frames resolves names once: `engine.frame_slots()?`
returns a `FrameSlots` map whose input slots follow `input_definitions()` and whose output slots
follow `CompletedFrame::outputs()`, both the compiled blob's I/O order. Build the host's own
column→slot table from `FrameSlots::input_slot` and `output_slot`, then call
`engine.execute_slots(&slots, t, &values)` per frame with one value per input slot. Both sides are
typed at load: an input slot by `FrameSlots::inputs()[i].value_type`, an output slot by
`FrameSlots::output_types()[j]` (parallel to `outputs()`, an Enum with its class identity), and
the `j`-th output of every frame accepted in the load the map was built from has that type, so
expected values and a second executable's boundary are checked before the first frame, not after
it (issue #460). The returned
`SlotFrame` borrows outputs in output-slot order and the frame's warnings; copy out what you keep.
Rebuild the map after every successful load or dirty resume: a superseded map is refused with
`StalePreparedFrame`, never rebound. Refusals, their order and their atomicity are the named
path's; a vector longer than the slot count is `FrameExtraInputs`. Once the map exists a slot frame
allocates nothing beyond reused warning records. See the
[slot-indexed execution contract](complete-frame-contract.md#current-slot-indexed-execution-api).
