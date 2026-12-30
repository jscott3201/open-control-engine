# CXF round-trip: what export guarantees

For an integrator writing or consuming CXF documents against the Open Control Engine. It answers
one question: when `export` returns `Ok`, what is actually in those bytes — and what is quietly
not?

CXF is bidirectional here. `oce-cxf` imports through the resolver
(`crates/oce-cxf/src/resolve/mod.rs`, reached via `oce_cxf::import_cxf` in
`crates/oce-cxf/src/lib.rs`) and exports through a separate, deliberately smaller path
(`oce_cxf::export` in `crates/oce-cxf/src/lib.rs`). Import and export do **not** cover the same
ground, and the gap between them is where the surprises live.

## The RT-2 contract

Export is specified as a fixpoint, not as source recovery
(`crates/oce-cxf/src/export.rs`). For a graph `G1` that `import_cxf` produced, re-importing the
emitted bytes yields a graph that renders **bit-identically** to `G1` — Reals compared by their
IEEE-754 bit patterns, never by an epsilon
(`crates/oce-cxf/src/lib.rs`; the fixpoint test is
`crates/oce-cxf/tests/export_roundtrip.rs`, which compares through a hand-written renderer using
`f64::to_bits`). Emission order derives from the `ModelGraph` vectors alone, so repeated exports of
the same graph are byte-identical (`crates/oce-cxf/src/export.rs`).

Two things in every exported document are the exporter's own and not the graph's (GitHub #527).
Its `@context` binds `S231` to `http://data.ashrae.org/S231#`, the only namespace the importer
reads the vocabulary in ([host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids)).
Its root node ends with the translation-software label the OpenBuildingControl (OBC)
specification allows (OBC §8.4): `S231:translationSoftware`, the string `open-control-engine`,
and `S231:translationSoftwareVersion`, the workspace version. The importer reads neither label
property back, on any node and with any value, so a document carrying another tool's label, a
malformed one or none imports to the same graph and the same canonical content id, and
re-exporting it writes this engine's label. Because the version is in the bytes, the export of
one graph differs between engine versions; the fixpoint holds within a version.

The carve-out belongs right here rather than in a footnote: **bit-identity holds over the survivor
cone, not necessarily over the whole input graph.** When nothing is deferred the survivor cone *is*
the whole graph. When deferral fires, it is not, and no re-import can restore what was omitted. [The
deferral trap](#the-deferral-trap) is about exactly that.

That promise is for graphs produced by `import_cxf`. A hand-built legacy graph may carry
`external_inputs` with an empty `boundary_inputs` sidecar. Export keeps accepting that shape and
emits attribute-free root input declarations; re-import then materializes empty sidecars, so the
re-imported graph is not structurally identical to the hand-built input even when no warning was
reported (`crates/oce-cxf/src/lib.rs`).

What never round-trips at all: cosmetic source content. Labels, layout, and line numbers are not in
`ModelGraph`, so none of them come back. Imported graphs keep the expanded root, boundary
and child port IRIs, including input targets whose runtime path is the boundary name.
Only hand-built graphs without source provenance use `urn:open-control:cxf-export:root`.

## Project semantic records

On a scalar root input or output, set `urn:oce:semantic-records` to a JSON **string**
containing an ordered array. For example, the string decodes to:

```json
[{"language":"OCE-Point","version":"1","format":"application/json","payload":"{\"name\":\"fan\",\"provisional\":false}"}]
```

`Engine::semantic_interface()` preserves order and repeats. Only the exact language,
version and format above yield interpreted claims. Other payloads stay opaque.
Export refuses context rebinding, loss of annotated links or annotated output past reader limits.

Each record has exactly these four strings, none of them empty. `language`, `version` and `format`
are printable ASCII without a space at either end, and `format` is a `type/subtype` pair.

### The `OCE-Point` payload

The payload is a JSON object that makes at least one claim about its port. Every key is optional, so
leave out what you do not know. No string may be blank, inside a list or an object either: a `""`
refuses the document. `null` is accepted only inside `s223`, where it says that the value is not
known. A number is accepted nowhere.

| Key | Value |
| --- | --- |
| `name`, `label`, `sourceUnit` | A string: the dictionary's name of the point, a label for people, and the unit as its source spells it. |
| `class`, `equipment`, `unit` | An absolute IRI: the class of the point, the class of its equipment, and its unit. |
| `tags` | A list of one or more strings. |
| `component` with `relation` | The class of a component as an absolute IRI, and `part`, `own equipment` or `serving equipment`. Give both or neither. |
| `role` | `{"name": …, "binds": …}`, both required: a local role name and how to pair the point. |
| `belonging` | `site` or `space`. |
| `derivation` | How the host computes the value: `{"function": …, "inputs": […]}` with an absolute IRI and at least one input, or `{"computation": …, "inputs": […]}` with a text and a list that may be empty. The inputs are absolute IRIs of classes, without repeats. |
| `s223` | `pattern` and `property_class` (strings), `quantitykind`, `unit` and `medium` (a string or `null`), and `aspects` (a list, which may be empty). All six are required. `enumerationkind` (a string or `null`) is optional. |
| `provisional` | `false` confirms the claims of this record. `true`, or no key, leaves them tentative. It is not a claim. |

Of `component`, `role` and `belonging`, a payload has at most one. An unknown key is refused, also
inside `role`, `derivation` and `s223`. A decoded payload looks like this:

```json
{
  "name": "supply_fan_status",
  "class": "https://brickschema.org/schema/Brick#Fan_On_Off_Status",
  "component": "https://brickschema.org/schema/Brick#Supply_Fan",
  "relation": "part",
  "provisional": false
}
```

A claim changes no calculation, no unit of a connector and no content id. Several records can make
the same claim, and the projection keeps every source with its record index. A claim takes effect
only from a record with `"provisional": false`. When two such records disagree, none is in effect and
the claim is marked as a conflict. `component`, `role` and `belonging` count as one claim here: a
confirmed `role` in one record and a confirmed `belonging` in another are a conflict, and neither
takes effect. A tentative record never takes effect, and its disagreement is marked separately.

The limits are inclusive:

| What | Limit |
| --- | --- |
| Records | 16 on a port, 4,096 in a document |
| `language`, `version`, `format` | 128 bytes each |
| Payload | 4,096 bytes of decoded UTF-8 |
| All four strings of all records in a document | 1 MiB decoded |
| The array of one port, as written | 512 KiB |
| A string in an `OCE-Point` payload | 256 bytes, and 1,024 for `binds` and `computation` |
| A list in an `OCE-Point` payload | 16 entries |
| An `OCE-Point` payload as a whole | 8 levels of nesting, 256 values |

A record that breaks a rule refuses the whole document. An `OCE-Point` payload with a mistake is
refused too, and never kept as an opaque one.

| Code | Cause |
| --- | --- |
| `semantic-placement` | The property on a node other than a scalar root input or output, or under an alias. |
| `semantic-shape` | A value that is not such an array of records, a missing or extra field, or a bad `language`, `version` or `format`. |
| `semantic-encoding` | A string that does not decode, such as half of a surrogate pair. |
| `semantic-duplicate` | A repeated key, in a record or in an `OCE-Point` payload. |
| `semantic-projection` | An `OCE-Point` payload that breaks the table of keys above. |
| `resource-limit-exceeded` | More than a limit allows. |

### Repository proof for a loaded exchange

Library's pin `ae0c91e4` at `04a41c35` lacks this example. Library must advance
to a qualified engine revision containing it before running this proof from
its exact pin. From that engine checkout, run one graph per process:

```sh
cargo build --locked -p oce-author --example loaded_exchange
target/debug/examples/loaded_exchange < graph.cxf.jsonld > loaded.cxf.jsonld
```

Run `bash crates/leverage/oce-author/examples/loaded_exchange/smoke.sh` after
the build to check the executable's streams, status and repeatability.

Use a fresh destination and consume it only on exit zero. This unpublished example
reads at most `MAX_CXF_BYTES` (8 MiB) plus one detection byte. It stages the entire
product before writing stdout. A refused proof exits nonzero with a fixed reason
on stderr and no CXF. Discard the destination on I/O failure too.

Two fresh engines load the input and its `export_cxf()` result. Both exports must
pass `complete()`. The proof checks expanded root and declaration IRIs, direction,
scalar type (Real, Integer or Boolean), roles, domains, explicit engineering
settings and all four decoded strings at every record ordinal, including repeats.
It compares child IRIs with owner, direction and signature position, declaration
link multisets (including every fan-out target and both ends of direct wires),
alias drivers and resolved connection pairs. Local connector indices never serve
as identity. Execution content IDs must agree and the second export must equal
the first byte for byte. The input need not use the loaded writer's layout.

The initial run used engine candidate `c934d6f4` with Library `04a41c35` data.
All 139 tracked `graph.cxf.jsonld` subjects passed this route read-only:
137 faults (367 inputs, 266 outputs) and two reference routines
(9 inputs, 8 outputs), no refusals or partial results. Mutants were excluded.
All 650 declarations were **unannotated**. This baseline gives no evidence for
the planned 916 tuples. Library must repeat the run on fresh annotated graphs
and check both writers against its independent source table; projection and
execution scenarios are separate checks.

## The export subset

Export accepts the **flat, ground, single-root, scalar-parameter** subset — the shape the resolver
produces (`crates/oce-cxf/src/lib.rs`). Everything outside it is a typed
`CxfError::Validation` carrying `DiagCode::ExportUnsupported` error diagnostics whose `subject` is
the offending block, connector owner, or declared boundary node. Never a panic
(`crates/oce-cxf/src/export.rs`).
Single assignment is judged over the emitted survivor cone: an input driven by more than one
surviving output, and an `external_inputs` connector that a surviving output also drives, are
refused rather than emitted, because either document would fail re-import with `single-assignment`
(`crates/oce-cxf/src/export_single_assignment.rs`).

**A connector node has no `@type`**, neither the port of a block nor an input or output of the root.
Read its direction from the edge that names it, `S231:hasInput` or `S231:hasOutput` on its block or
on the root, and its type from its own `S231:isOfDataType`: `S231:Real`, `S231:Integer` or
`S231:Boolean`. A reader that looks for a class such as `S231:RealInput` finds no connector.

Of the §7.4.1 connector attributes, six survive, each emitted as a bare JSON scalar on child
ports and represented root boundary-input and boundary-output nodes. Imported unused inputs
and undriven outputs remain declarations. `Engine::load_cxf` validates each active signal as a whole, including
root inputs, fan-out, erased nested ports, direct wires and output aliases. Export writes
effective unit, quantity and bounds wherever represented, even on previously unset peers.
Display units stay local. Low-level callers must run `oce_validate::unify_and_validate`
between `oce_cxf::import_cxf` and `export` to obtain the same contract
(`crates/oce-cxf/src/export.rs`):

| Attribute | Emitted as | Applies to |
| --- | --- | --- |
| `unit`, `quantity`, `displayUnit` | bare string | Real connectors |
| `min`, `max` | bare number, **finite only** | Real (float) and Integer (int) connectors |
| `nominal` | bare number, **finite only** | Real connectors |

Attributes are emitted only when `Some`; an all-default connector emits zero attribute keys, which
is byte-identical to an attribute-free port node. Export always writes the compact `S231:` key. An
imported attribute keyed by its full IRI, another prefix bound to the S231 namespace, or a declared
`@context` term is read as that same attribute (issue #383), so it exports in the compact spelling
and a compact and an expanded source document export byte-identically. Its value is read from the
document's bytes as written, through the reader the compact key uses. A member written twice in
it (`{"@value":"K","@value":"degC"}`, `{"@id":"a","@id":"b"}`) is refused under either key: until
issue #890 the expanded key kept the last of the two, and since issues #898 and #899 the parse
refuses it, as it refuses a member written twice in any object of a document (below).

### The unit spellings read, and the one written

modelica-json and `CXF-Core.jsonld` do not write a unit under `S231:unit`. They write
`qudt:hasUnit` and `S231:hasDisplayUnit`, each an IRI node, and CXF-Core's connector shapes name
`S231:hasUnit`. The importer reads all of them (issue #631,
[unit spellings](design/unit-spellings.md)):

| Key, matched after `@context` expansion | Read as |
| --- | --- |
| `S231:unit`, `S231:hasUnit`, and `hasUnit` in either QUDT schema namespace (`http://qudt.org/schema/qudt#`, as the translations bind `qudt`; `http://qudt.org/schema/qudt/`, as QUDT and CXF-Core do) | `unit` |
| `S231:displayUnit`, `S231:hasDisplayUnit` | `displayUnit` |
| `S231:quantity` | `quantity` |
| `qudt:hasQuantityKind` | connector `quantity` in either QUDT schema namespace; exactly one `@id`, expanded without inference |
| `qudt:isDeltaQuantity` | on the same connector, true with exactly `http://qudt.org/vocab/quantitykind/Pressure` yields `PressureDifference`; false or another marked kind is `non-subset-construct` |
| `S231:hasQuantityKind` | connector `quantity` from bare text or `@value` text with optional XML Schema `string` `@type`, never expanded |
| `qudt:hasUnit` where the document binds no `qudt` prefix | refused, `malformed-document` (issue #675) |
| `hasUnit` in a near miss of a QUDT schema namespace (`https:`, the scheme or host in another case, a default port, a missing, repeated or wrong separator, an empty path segment, and the path in another case with any of those) or in the QUDT unit vocabulary, in any letter case there (`unit:HasUnit`) | refused, `vocabulary-namespace-mismatch` (issue #675; the path's and the unit vocabulary's letter case and the empty segment since issue #830) |
| A key one edit from any of these or from another modeled key: one carrying a CXF invisible character (`Cf`, `Cc`, default ignorables or non-ASCII separators), one in another letter case anywhere in its expansion (`S231:Unit`, `qudt:HasUnit`, `s231:unit` or `QUDT:hasUnit` under an unbound prefix, `http://data.ashrae.org/s231#unit`), a modeled name with no prefix that nothing reads (`unit`, `Unit`), a modeled term in a near miss of the S231 namespace (`HTTP://data.ashrae.org/S231#unit`, `http://data.ashrae.org:80/S231#hasUnit`, and since issue #830 the path in another case with another edit, `https://data.ashrae.org/s231#unit`, and an empty path segment, `http://data.ashrae.org//S231#unit`) | refused, `malformed-document` for the first three and `vocabulary-namespace-mismatch` for the fourth (issue #691) |
| A malformed key: any empty prefix (`:unit`, `:note`, `::unit`), a doubled colon after `S231`, `qudt` or a bound prefix (`S231::unit`, `qudt::hasUnit`), or whitespace inside a key that is, without it, a modeled key or a refused near miss (`S231: unit`, `S231 :unit`, `qudt: hasUnit`) | refused, `malformed-document` (issue #830) |

Issue #858 also refuses punctuation and keyword look-alikes (`S231:unit.`, `@unit`),
case variants before doubled colons (`QUDT::hasUnit`) and non-ASCII local names in S231
and the QUDT schema namespaces as `malformed-document`. Malformed authorities such as
`http:/data.ashrae.org/S231#unit` give `vocabulary-namespace-mismatch`.
See [host responsibilities](host-responsibilities.md) for the pass-through boundary.

Use only one quantity carrier per connector. A marker without a QUDT kind on that
connector is malformed, even alongside native or fallback text. Supply a JSON
boolean or exactly `@type` (XML Schema `boolean`) and `@value` (boolean or
`"true"`, `"1"`, `"false"`, `"0"`). Bare strings are malformed; all false forms
are unsupported. Neither the fallback nor the marker accepts extra members.

An exact `@context` term for a quantity predicate wins as written, including
internal spaces and outer padding. On a connector, if the whole key has no
exact binding, padding or a single angle-bracket or blank-node wrapper around
a non-modeled quantity alias (such as `<delta flag>` or `_:delta flag`) is
diagnosed, never repaired. `@delta flag` and `@value` are not aliases. These
quantity predicates remain opaque on parameters and other nonconnectors.
Existing safeguards for modeled names apply on every node: `@unit` is refused
even when `unit` alone is a valid quantity alias. On connectors, unbound Unicode
case look-alikes such as `ſ231:hasQuantityKind` are refused for recognized
reserved names only. Unrelated namespaces remain opaque.

For these explicit quantity predicates, the DTO
preserves members, while `import_cxf` retains source keys and exact value tokens once
on their original signal endpoint. The graph exporter writes only the effective bare
`S231:quantity` on each represented port. This targets engine reload: the
[upstream reader probes](https://github.com/jscott3201/open-control-engine/pull/1115#issuecomment-7784332532)
found that `fromCxf` ignores that native spelling. Parameters and unrelated classes
keep the extra predicates opaque.

For the native terms:

- **A string or a typed XML Schema string** is literal text, even if it looks like a compact IRI.
- **A quantity IRI node** contributes its expanded IRI to §7.10 and, on the executable boundary, the content ID. With
  `q` bound to `http://qudt.org/vocab/quantitykind#`, `{"@id":"q:Pressure"}` exports as the
  string `"http://qudt.org/vocab/quantitykind#Pressure"`, distinct from `"q:Pressure"`.
- **An IRI node** for a unit or a display unit, under any of those keys and the engine's own
  `S231:unit` included, is expanded against the document `@context` and looked up in a closed
  table of 25 QUDT units, in either unit namespace (`http://qudt.org/vocab/unit#` or
  `http://qudt.org/vocab/unit/`): `{"@id": "unit:K"}` reads `K`, `unit:PA` reads `Pa`,
  `unit:UNITLESS` reads `1`. An IRI in the S231 namespace reads as the text after it, the form
  modelica-json writes for a unit its table lacks (`http://data.ashrae.org/S231#s/K` reads `s/K`).
- **An absolute unit IRI the table does not map** is refused as `non-subset-construct`, subject
  the node. Relative term IDs are `relative-iri`; no whole-term alias supplies an identity.

**A round trip writes the `S231:` spelling.** The exporter writes a unit as a bare string under
`S231:unit` and `S231:displayUnit`. A document written with `"qudt:hasUnit": {"@id": "unit:K"}`
exports `"S231:unit": "K"`. Re-import reads the same string, so RT-2 holds and a document in the
upstream spellings and the same document in the engine's export byte-identically. The
[host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids) page
has the refusals: two spellings of one property on one node, the two QUDT entries left out of the
table, and a `unit:` prefix bound elsewhere.

Some attributes are rejected rather than dropped — and the distinction between *rejected* and
*dropped* is the point. On a **surviving** block, a connector carrying `unbounded` fails the export
(`crates/oce-cxf/src/export_attrs.rs`), because the importer hardcodes it to `None` and the value
would vanish silently. A non-finite Real `min`/`max` bound or `nominal` is rejected for the same
reason: `serde_json` writes it as JSON `null`, which re-imports as `None`
(`crates/oce-cxf/src/export_attrs.rs`).

`S231:nominal` is imported (issue #379). Before, the importer left it in the opaque pass-through
map: a document carrying it loaded with no diagnostic, the value never reached the model, and
export silently dropped it. It now grounds like a bound onto Real connectors and boundary
declarations, so the deep gate refuses a non-finite one (`non-finite-bound`) and a finite one
round-trips as a bare number. It is still excluded from §7.10 unification (R13.4) and is never read
while executing a frame; it does not bound input values. A `nominal` on an Integer, Boolean, String
or Enumeration connector is a `malformed-document` error, since only Real declares one.

On a **deferred ordinary** block of a provenance-free flat graph, none of that runs. The block is omitted from the document and
therefore contributes no error diagnostic of its own — not from its connector attributes, not from
its parameters, not from its boundary entries (`crates/oce-cxf/src/lib.rs`). A reserved
pass-through with hidden state is the exception: the resolver-produced lowering shape is the only
valid form in the reserved namespace, so it rejects even when an enum parameter also marks the
block deferred. A boundary-input sidecar follows its target owner into that omission; invalid attrs
on a declaration whose entire target set is deferred do not abort the partial export. Whole-graph
guards behave differently:
an empty (zero-block) graph, non-dense ids, and a connection that is not output→input reject either
way, because they are attributable to no single block's presence in the document.

## The deferral trap

Imported graphs preserve the expanded root, declarations and original child endpoints.
If deferral would omit a captured endpoint, `export`, `export_with_report` and
`Engine::export_cxf` refuse with `io-identity-loss`, even without annotations.
So an imported document is exported whole or refused.
The survivor-cone behavior below applies to flat graphs without a captured interface, such as one
built by hand.

Ordinary enum-carrying blocks — any `ValueType::Enum` connector or `Value::Enum` parameter — are
**deferred, not rejected**. The block *and its entire transitive downstream cone* are omitted from
the emitted document so that the enum-free remainder can still export. Reserved pass-through
blocks remain strict: an enum parameter violates the resolver-produced lowering shape, so it rejects
despite being selected for deferral. Each omission is reported as a `DiagCode::ExportDeferred`
**warning**, which is non-aborting (`crates/oce-cxf/src/export_defer.rs`). The cone is a least
fixpoint: a single enum connector near the front of a chain dooms everything downstream of it.

How large can that get? `export` refuses these two G36 graphs as imported. The test
`crates/oce-cxf/tests/export_g36_roundtrip.rs` takes their captured interface away and pins what is
deferred then:

| Fixture | Blocks in graph | Blocks deferred | Share |
| --- | --- | --- | --- |
| `cooling_only_controller` | 213 (`crates/oce-api/tests/g36_cooling_only_controller.rs`) | 83 | 39 % |
| `multizone_vav_relief_fan_group` | 226 (`crates/oce-api/tests/g36_relief_fan_group.rs`) | 63 | 28 % |

For such flat graphs, deferral itself rejects only on **total** deferral — a graph with no emitted runtime block left after
deferred and reserved lowering-only blocks are removed, which would be an unloadable root-only
shell (`crates/oce-cxf/src/export.rs`). In principle, then, all but one block can vanish
from an export that returns `Ok`.

And `export()` **discards the warnings** (`crates/oce-cxf/src/lib.rs` — it destructures them
into `_warnings`). For such a flat graph, a caller using `export()` alone cannot distinguish a
complete export from one that dropped 39 % of the graph. Both return `Ok(Vec<u8>)`.

**Use `export_with_report`** (`oce_cxf::export_with_report` in `crates/oce-cxf/src/lib.rs`). It returns an `ExportReport` with
`bytes` and `warnings` (`ExportReport` in `crates/oce-cxf/src/lib.rs`); the bytes are identical to what
`export()` returns for the same graph. An **empty `warnings` list is what certifies that the round
trip covered the whole resolver-produced input.** The legacy empty-sidecar exception above still
applies to hand-built graphs. Treat a non-empty list as "this document is a subset of the model I
asked you to write."

Through the facade, `Engine::export_cxf()` (`crates/oce-api/src/export.rs`) always goes through
`export_with_report` and keeps the warnings, so the facade route does not expose the trap. It is
`oce_cxf::export()` specifically that drops them.

## Pass-through elision is not deferral

CDL allows a boundary input wired straight to a boundary output. Import lowers each such connect to
a reserved internal identity block — `urn:oce:lowering#PassThrough.Real`, `.Integer`, or `.Boolean`
(`crates/oce-blocks/src/lowering.rs`) — and export elides those blocks back to the bare
boundary edge (in `crates/oce-cxf/src/export.rs`). Re-import re-synthesizes them,
so RT-2 holds by render identity.

The visible consequence: the emitted document lists **fewer `containsBlock` entries than the graph
holds blocks**, and a canonical imported pass-through produces **no warning at all**
(`crates/oce-cxf/src/lib.rs`). Reserved connectors have no emitted child-port node, so a
host-built boundary alias or connection involving a surviving reserved block is rejected rather
than silently omitted. If cascade deferral omits the reserved owner, well-directed relationships
follow the ordinary survivor-cone rule: they are omitted with `ExportDeferred` warnings. Structural
direction errors still reject before survivor filtering. An authored instance identity, parameter,
hidden attribute, or class/type mismatch on the reserved block rejects because elision has no
wire representation for that internal state. Propagated attributes can be elided only when the corresponding emitted boundary
represents them identically, including Real bits. Hidden or divergent state still refuses,
even on a deferred block. If cascade deferral omits the reserved block, those declarations
leave with it rather than appearing without a target. An empty warning list means nothing was
deferred; it does not mean the document explicitly lists every internal lowering block. If you are
reconciling counts between a `ModelGraph` and an emitted document, that is the difference to expect.

## Two ways an `Ok` export produces bytes that fail re-import

These cases concern hand-built or edited graphs **without semantic records**. With records,
the writer re-imports the flattened document before releasing bytes. An unknown surviving
class then fails export with `CxfError::Validation` (`ClassNotFound`); the facade wraps
the error in `OcError::Cxf`.

1. **Port arity contradicting the class.** Unannotated export skips the registry, so it does not check
   a block's declared port count against the class its `class_path` names. A hand-built block naming
   a registered class while declaring fewer ports than that class requires exports `Ok`; the bytes
   then fail re-import with `MalformedDocument` (`crates/oce-cxf/src/lib.rs`).
2. **An unregistered class path.** Same root cause, different symptom: the bytes export fine and
   fail re-import loudly with `ClassNotFound` — never silently (`crates/oce-cxf/src/lib.rs`).

Every graph the resolver produces is correct by construction on both axes.

## Export completeness and the canonical content id

`Engine::export_cxf()` refuses loss of a captured endpoint with `io-identity-loss` and returns
no bytes or report. On success, `ExportReport::complete()` returns `Ok(())` when nothing was
deferred, or `ExportIncomplete { warning_count, .. }` for a partial survivor cone from a flat
graph without provenance. The report carries no identity. The retired `content_id_complete()` and `content_id()`
methods, which tagged the emitted bytes with `cxf:fnv1a128:`, are gone (GitHub #470).

The identity of a loaded model is `Engine::content_id()`, `oce:canon1:` and the SHA-256 of a
canonical encoding of the loaded flat graph ([design note](design/content-id.md)). Four properties
worth internalizing:

- It names the **loaded graph, not the emitted document**. `@graph` and `containsBlock` order are
  still [order-bearing](cxf-composite-subset.md#ordering-and-identity-contract) for `ConnectorId`,
  `BlockId`, `decl_order` and so for the export bytes, but the id sorts by name and indexes ports,
  so two sources that differ only in authored order, JSON spelling or instance namespace share an
  id. Pinned by `content_id_is_independent_of_authored_graph_order` and the corpus-wide
  `content_id_permutations.rs`.
- It is **defined after export refusal too**: the 13 G36 fixtures whose export loses endpoints each have
  one. To require a completely exportable model, first require `engine.export_cxf()` to
  succeed, then check `report.complete()` before using `engine.content_id()`.
- **Load → export → load** of a complete export reproduces the canonical bytes exactly (the 34
  complete exports of the swept corpus, `a_complete_export_reloads_to_byte_identical_canonical_bytes`).
- It is **not** `LoadReport::model_id`, which keeps the authored root `@id` for diagnostics: the
  exporter preserves that expanded root, and resumed parameter edits move the content id
  without moving `model_id`. It is not a signature either; authenticity stays the host's.

## The import side

This page is about export. The normative contract for what nested-composite shapes **import**
accepts and rejects — how `S231:containsBlock` hierarchies flatten, which shapes reject, and the
machine-readable `composite/<rule-id>: ` message tags an emitter can match on — is
[`cxf-composite-subset.md`](cxf-composite-subset.md) in this directory. Read that one if you are
writing a CXF generator.

**A document with a repeated member is refused** (issues #898 and #899). An object, at any depth,
that writes one key twice has no single value an export could write back, so `parse_document`,
and through it `import_cxf` and both facade load entry points, refuses it as `malformed-document`
rather than keep one of the two values: a node's key, a key inside a value, a term bound twice in
one map of the `@context`, a key of the document itself. Keys are compared after JSON unescaping,
byte for byte, with no Unicode normalization; a key written twice with the same value is refused
too. A term bound in two maps of a `@context` list is not a repeat; `import_cxf` refuses one bound
to two different IRIs that way as `non-subset-construct` (issue #902), and accepts one bound again
to the same IRI. [Host responsibilities](host-responsibilities.md#a-member-written-twice) has the
messages, what "the same IRI" means and what is refused first.

Composite *nesting* is bounded at 64. Boundary lowering is iterative and separately rejects paths
beyond 64 non-top `isConnectedTo` hops or documents beyond 65,536 target examinations or 8 MiB of
aggregate target-IRI bytes within boundary walks. These are engine acceptance bounds, not CDL
semantics. Hosts must still bound input bytes before JSON deserialization when accepting untrusted
documents.

For which CDL classes and G36 sequences exist on the other end of that pipe, see
[`cdl-coverage.md`](cdl-coverage.md).
