# Semantic records on CXF boundaries

**Reviewed design · #1067 under #1066.** The [engine contract](../cxf-round-trip.md#project-semantic-records)
implements the CXF, model and facade portions (#1085). Author text, wire and rebasing
belong to #1088. Replace the provisional author slot with an ordered
list of declarations. Keep their text, derive claims once and never turn a claim into a frame
constraint. This proposes a project exchange profile, not an implementation or a conformance
claim. It supersedes the planned emission of the existing struct in
[authoring decision 2](authoring-layer.md) under the
[greenfield direction](https://github.com/jscott3201/open-control-engine/issues/1066#issuecomment-7719144369).

[Owner decision](https://github.com/jscott3201/open-control-engine/issues/1067#issuecomment-7719673989):
ordered records replace the slot on scalar root inputs and outputs. Use a project CXF string,
preserve decoded bytes **and subject identity**, support both library derivation forms and
keep records out of execution IDs, blobs and snapshots. The evidence rule below is settled.
The exact property, codecs, limits and author API are proposals for review.

## Engine contract

On a scalar root input or output, use the literal key `urn:oce:semantic-records`.
Its value is a JSON **string** containing an ordered array, for example:

```json
{"@id":"urn:plant:ahu.fan","@type":"S231:BooleanInput","urn:oce:semantic-records":"[{\"language\":\"OCE-Point\",\"version\":\"1\",\"format\":\"application/json\",\"payload\":\"{\\\"name\\\":\\\"fan\\\",\\\"provisional\\\":false}\"}]"}
```

Missing means empty. Both `write_document` and loaded export omit empty lists, preserve
repetitions and decoded UTF-8, and escape C0, DEL and C1 as lowercase Unicode escapes in the
inner array. A DTO carrying records must pass model import before emission. Aliases, scoped
contexts, nested subjects, arrays, duplicate keys and malformed known records fail. Losing
an annotated subject or one of its targets to deferral fails the export before bytes return.
Other languages and versions stay opaque, including apparent remote references.

The [projection table](#what-a-projection-means) defines the closed claims. `Engine::semantic_interface()` borrows the loaded edition; `LoadedModel.interface`
retains it across reloads. For persistence use edition, expanded root, direction, expanded
declaration IRI and zero-based record ordinal. A declaration's `links` are local connector
indices; `endpoints` names original child ports, not synthetic pass-through wires. Fan-out
shares one list; output aliases have separate lists. Empty links add no execution slot.

For each claim, `effective` indexes `sources`, whose `ordinal` indexes `records` including
opaque entries. Only explicit `provisional:false` confirms a value. Conflicting confirmed
values leave no effective value; tentative disagreement never overrides confirmation.
No claim establishes a site binding, changes a calculation unit or enters an execution ID,
blob or snapshot. Store evidence separately even for equal content IDs.

Use one `oce_api::semantic::RecordBudget` per document and conversion. Limits are inclusive:
16 records per subject, 4,096 per document, 128 bytes per header, 4,096 per payload, 1 MiB
decoded tuples total, 512 KiB per written array. Typed JSON allows depth 8, 256 values,
16 list entries and 256 bytes per projected string (1,024 for `binds` and `computation`).
Annotated CXF output must fit 8 MiB. For `write_document` the compact DTO source spelling
before record normalization must also fit 8 MiB, even if canonicalization shrinks it.
A failed conversion consumes no codec budget.

Export checks the actual `S231` output binding, including absolute `S231:` schemes.
The reader reserves neither the former synthetic root nor positional input names on
imported graphs. Real node collisions and synthesized parameter collisions still fail.
The #807 per-document instance-path charge remains an admission rule, independent of
whether the writer needs a minted name. Annotated export checks the reader's node and
other admission limits after flattening; crossing any limit returns no bytes.

## What survives at v0.11.0

The release and `eb370d99` have identical trees. Paths in this table are relative to `crates/`.

| Path | Result |
| --- | --- |
| `leverage/oce-author/src/model.rs:321–343`, `builder.rs`, `validate/semantic.rs` | Both directions of `Boundary` carry one `SemanticPoint`. Builder and stage 1 check syntax, not ontology membership (256 bytes per field, 16 Haystack tags). |
| `text/parser/statements.rs`, `text/spell.rs`, `text/printer.rs`; `wire/dto.rs`, `wire/closed.rs`, `wire/mod.rs` in that crate | Text and closed wire preserve name, label, unit, Brick, s223, QUDT, ordered Haystack tags and provisional status. Printing fixes field order; wire writes absent strings as `""`, tags as `[]` when absent and the flag as a Boolean. `leverage/oce-diff/src/authoring/interface.rs` already compares unit separately from descriptive changes. |
| Author `emit/writer.rs:326–328`, `import/cxf.rs:395–430`, `import/v0.rs` | Only `semantic.unit` becomes `S231:unit`, alongside separate quantity and display unit. The other seven fields silently disappear. Closed CXF import reads supported boundary attributes (including bounds), normalizes recognized unit IRIs and rejects unknown keys; it cannot recover the lost fields. Legacy v0 input unit and descriptions become comments with `Dropped` entries, not semantic declarations. |
| `oce-cxf/src/{lib,dto,expand}.rs` versus `resolve/`, `export_write.rs` | `parse_document` → `write_document` can retain unknown `other` values without expanding their interiors. This is JSON value passthrough, not source bytes (even number precision has limits). An accepted extra descriptive property has no general carrier through `import_cxf` → `ModelGraph` → `export`; the writer reconstructs nodes from the export plan and port attributes. Raw DTO re-emission is not a loaded round trip. |
| `oce-semantics/src/lib.rs:212–246`, `oce-api/src/{engine,projection,io}.rs` | Load resolves non-String connectors by IRI or id, copies Real attributes, infers point type and supplies defaults for store projection. `PointInfo` separately reads attributes and bounds, defaults to `SoftwarePoint`, listed, not hardwired, no trend. Neither path decodes a record. |

[Public OBC §7.17.2](https://obc.lbl.gov/specification/cdl.html#semantic-information)
shows `annotation (__cdl(semantic(metadataLanguage="<name> <version> <format>" "<metadata>")))`
for control sequences. Format is a MIME type. Class language definitions and `naturalLanguage`
are distinct forms. The work plan's “language, version, format, payload” follows that metadata
pair. It does **not** specify four CXF keys. [OBC §8.2, table 8.2](https://obc.lbl.gov/specification/cxf.html#classes-and-properties)
lists no such property; the repo-relative `third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld`
has only a documentation hit for `semantic` (line 8950), no tuple declaration. That evidence
does not establish an `S231:semantic` spelling. No licensed 231 clause is inferred from its contents
page. Seek a published mapping or producer fixture before claiming interoperability.

## One declaration, two views

Extending the slot would keep short tags but leave two writable truths (atoms versus payload),
no place for repeated languages and a misleading unit. Instead move `unit` to `Boundary` beside
`quantity` and `display_unit`. Keep `@unit` and existing attribute semantics. Replace the rest
with `records`, initially only on declared scalar root inputs and outputs. No legacy dual reader.
Move old wire units explicitly; rewrite descriptive tags into reviewed records, never guess a
namespace or version from an atom. A removed conditional boundary has no emitted subject;
compare against the specialized sequence, retaining the declaration in the author source.

1. `oce-model` owns a data-only four-string record and a cold declaration table on the model,
   keyed by direction and expanded boundary IRI, not a sink slot, label or dense connector id.
   One input feeding three sinks still has one list; two outputs sharing a source stay distinct.
   No parser or RDF dependency in the core.
2. `oce-cxf` reads and writes the envelope, attaching it before lowering can erase identity.
   Require one unambiguous surviving declaration per annotated subject. Reject unsupported
   placement (including nested, array and unowned nodes), orphaning, collisions or export
   deferral of an annotated subject rather than guessing, copying to sinks or dropping it.
3. `oce-semantics` validates known payloads and projects claims once on load. `oce-api` exposes
   immutable declarations, projections with record indices, diagnostics and the shared checked
   codec to `oce-author`. Author builder, validator, both import/export paths and wire/text
   codecs use that facade; leverage never imports a core crate. Raw records are the only write
   surface. Editing a projection means replacing its source record.
4. Host bindings (site IRIs, BACnet objects, selected equipment, conversions, derived samples)
   are separate, deployment-specific results. Neither these nor effective defaults get written
   back as declarations. The engine takes no library, ontology, storage or network dependency.

### Preserve the subject, not just the local path

Today `import/nodes.rs::root_parts` discards everything through the last `#`, `/` or `:`;
`import/cxf.rs::read` keeps the local qualifier and name. It reports differing `S231:label`
in `Dropped`, not as a record label. `emit/{mod,iri}.rs` defaults `EmitOptions` to
`urn:oce:author:`. Thus even an unchanged import can rename
`urn:open-control-library:bundle:ahu_0023.SoftwareSignal__local_day`. Neither equal payloads
nor equal content IDs would catch that.

Propose first-class **identity provenance**, independent of `derived_from` and comments.
Capture the absolute expanded root and each boundary's original direction and expanded `@id`
before localizing. Persist `originRoot` on the sequence and `originSubject` (direction and IRI)
on each imported boundary in builder, wire and text (quoted `origin_root` header and
`@origin("in","…")` / `@origin("out","…")` clauses). No origin on fresh declarations.
Preserve through formatting, cloning and specialization. Require original root to split into
an admissible namespace (existing 256-byte rule) and qualified sequence name; verify each
expanded subject equals `{root}.{local}` byte for byte. Refuse unsupported expansion,
unrepresentable names, inconsistent or partial origin pairs and duplicate identities.

Default emission means **preserve**: derive namespace from origin, use the author default only
on a new sequence. A new boundary on an imported root inherits that root. Refuse a conflicting
namespace option, stale origin after rename/direction change or any planned ID mismatch before
writing. An explicit rebase is a separate author edit: validate the new namespace and names,
return a collision-checked old→new subject map, replace provenance atomically and invalidate
prior binding evidence. Never rewrite opaque payload references; require explicit replacement
or acknowledgement of each affected record. This edit is outside the identity round trip.
Loaded export likewise checks the final planned subjects, not merely the lookup keys.

## Proposed exchange profile

Wire `records` is a required array of closed objects with exactly four required strings in
writer order `language`, `version`, `format`, `payload`. Text repeats
`@record("Brick","1.5.0","text/turtle","…")` in list order.
In CXF use **one project property** on the connector, a string containing the same compact
JSON array. This keeps order even through a consumer treating JSON-LD property arrays as sets
and isolates the payload from the document context. Example member, not released syntax:

```json
"urn:oce:semantic-records": "[{\"language\":\"Vendor\",\"version\":\"2\",\"format\":\"text/plain\",\"payload\":\"A\\r\\nB\"}]"
```

Accept only that literal absolute key; reject aliases, remapping (including `urn`), duplicate
keys after unescaping and scoped contexts. Apply existing outer context checks; never resolve
payload prefixes against CXF. Missing property means `[]`; omit empty lists on CXF write.
Reject nulls, blank headers, empty payloads, malformed UTF-8, lone surrogates and extra fields.
Require printable ASCII headers, no surrounding spaces, a MIME `type/subtype` token pair
without parameters. Preserve case, version spelling and **every decoded UTF-8 payload byte**,
including whitespace, CRLF, escapes belonging to the inner language and Unicode composition.
Retain repeated and identical records in order. No preservation of outer JSON escapes, object
order, CXF layout, context spelling or original CDL syntax. No binary payloads. Never
reserialize a payload from its projection. Compare each target's canonical bytes after first write.

| Target | Proposed encoding and admission |
| --- | --- |
| CXF | Compact UTF-8 array inside one JSON string. Escape quotes and backslashes at both layers, C0/DEL/C1 as lowercase `\u00xx` (so the example's CRLF canonicalizes to `A\\u000d\\u000aB` in the outer source). Use this member spelling in both CXF writers. |
| Author wire | Keep the ASCII-only pretty writer (`json.rs`): `\"`, `\\`, `\n`, otherwise lowercase `\u` escapes per non-printable or non-ASCII UTF-16 unit. `wire/scan.rs` currently bans C0, DEL and C1 even escaped except escaped LF. Allow escaped controls only in the exact boundary record payload position, never by matching a key anywhere. Keep `MAX_WIRE_STRING_BYTES` = 4,096 as written excluding quotes, including all escape bytes. |
| Author text | `text/lexer.rs` accepts only `\"`, `\\` and `\n` today. Add JSON string decoding only for the payload argument. Print UTF-8 with `\"`, `\\` and canonical `\n` for LF. Write every other control refused by the prescan (C0, DEL, C1 and bidi U+202A–U+202E and U+2066–U+2069) as `\u` followed by four lowercase hex digits. Retain ordinary string rules elsewhere. Keep 4,096 written bytes per string and 8,192 per line (`text/codes.rs`). |

Reject raw controls in these author tokens. For each target check both input spelling and
canonical output budgets before committing a conversion. For example, 1,024 copies of `é`
fit a UTF-8 text payload but require 6,144 ASCII wire bytes. Refuse that wire conversion
atomically with target and limit; no partial output, truncation or mutation. Test escaped
CRLF, TAB, NUL, DEL, C1 and surrogate pairs, plus the same controls outside the exception.
For both bidi ranges, round-trip escaped payloads (including `\u202a` and `\u2069`),
reject raw bidi in author text and reject those escapes in non-payload strings.

Proposed ceilings pending measured resource validation: 16 records per subject, 4,096 per
document, 128 bytes per header,
4 KiB decoded per payload, 1 MiB total decoded tuple bytes. Also bound the embedded array
to 512 KiB as written per subject, typed JSON to depth 8 and 256 values per record, each
projected string to 256 bytes (1,024 for `binds` and `computation`) and each list to 16 items.
Enforce existing source, depth and output limits too. Check counts and sums before allocating
or unescaping, stream duplicate
checks before map construction, charge repeated records and cap diagnostics. Report typed
shape, placement, duplicate, encoding, projection or limit errors with subject, ordinal and
field, never a truncated success. No dereference, imports, context processing inside strings
or recursive decoding of opaque records.

### What a projection means

Only the exact project triple `OCE-Point`, `1`, `application/json` gets a typed view initially.
All other well-formed envelopes, including Brick Turtle, future versions and JSON-LD with
remote context text, stay **opaque**, not verified or eligible as typed evidence. Malformed
known payloads fail rather than falling back to opaque. Use a closed JSON object with at least
one claim, optional Boolean `provisional` and these optional fields:

| Claim | Source and interpretation |
| --- | --- |
| `name`, `label` | Nonblank strings: dictionary canonical name and human label. `name` must agree with the boundary local name for library coverage; neither changes executable identity or grants an alias. |
| `class`, `equipment`, `unit`, `sourceUnit` | Absolute point and equipment class IRIs and QUDT unit IRI expanded by the producer from pinned namespaces, plus the source unit string. No replacement of connector quantity, computation/display units or min/max. |
| `s223` | Closed source pattern: required `pattern`, `property_class`, `quantitykind`, `unit`, `medium`, ordered `aspects` (possibly empty), optional `enumerationkind`. Preserve source strings and allow explicit null only for unavailable quantity kind, unit, medium or enumeration kind here. These are source terms, not verified IRIs: even `derived` occurs as an aspect. Expose separately from point class and QUDT unit; require pinned producer evidence for any equivalence. |
| `tags` | Ordered nonempty array of nonblank tag strings; retain repetitions. No inference from a class label. |
| `component` + `relation`, `role`, `belonging` | At most one selector: component class IRI with `part`, `own equipment` or `serving equipment`; closed `{name, binds}` with local role name and nonblank pairing instructions; or `site`/`space` scope. Never split `__` to infer a binding. |
| `derivation` | Closed union: `{function, inputs}` with absolute function IRI and nonempty ordered class IRI array, or `{computation, inputs}` with nonblank host prose and ordered class IRIs, including `[]` for no point inputs. Require the array, reject repeated inputs, both branches or neither. A host obligation, not executable code. |

Omit unavailable top-level claims; reject other nulls, blank strings, duplicate or unknown
fields, relative IRIs and `@context`. Compare decoded typed values exactly, including list
order. Treat selector, derivation and 223 pattern each as a unit. Retain every record index.

| Evidence for one claim (independent test cases) | Effective claim and diagnostic |
| --- | --- |
| `false:A` and `false:A` | A, with both indices. |
| `false:A` and `true:B` or absent flag on B | A remains confirmed; expose tentative disagreement with both sources. |
| `false:A` and `false:B`, even with `true:A` | Unresolved; confirmed conflict, no tie-break. |
| Only `true:A` and/or unspecified A or B | Unresolved even on agreement; expose disagreements. No gap filling across fields. |

`false` means explicitly confirmed by the source, not verified at a site. Mark contradictory
names as conflicts. Initially mark comparability with connector units and quantities **unchecked**:
exact claim equality is not a conversion table. Defer cross-vocabulary rules to joint review.
Do not silently prefer a record, convert a value or reject an otherwise valid frame. A consumer
requiring a contested or unverified fact must surface that status.

## Cross-check: one library rule

At [library ebeca1a8](https://github.com/jscott3201/open-control-library/tree/ebeca1a8)
the 137 `faults/*/*/graph.oce` files contain 367 `in` lines, none with `@`. Round-tripping
those alone would prove nothing. `faults/ahu/AHU-0031/graph.oce` declares
`Max_Zone_Damper_Position : Real` without a unit. `points/ahu.points.json:389–418` gives
label `zone_dmpr_pos_max`, `%`, QUDT `PERCENT`, `provisional: true`, no 223 pattern.
The library's `routines/ontology/brick-extension.nt` and ontology v0.1.0 `dist/brick-extension.nt`
both hash to SHA-256 `7a210a0df063cc3592bd677dbee8e8ba16a061a5fd23c2e2b182d798b8933ee7`.
The [extension source](https://github.com/jscott3201/open-control-ontology/blob/v0.1.0/extensions/brick_extension_oco.ttl)
confirms `DerivedAggregate`, `MaximumValue` and measured `Damper_Position_Sensor` inputs.
Example decoded project payload:

```json
{
  "name": "Max_Zone_Damper_Position",
  "label": "zone_dmpr_pos_max",
  "class": "https://w3id.org/open-control/brick#Max_Zone_Damper_Position",
  "equipment": "https://brickschema.org/schema/Brick#Air_Handling_Unit",
  "sourceUnit": "%",
  "unit": "http://qudt.org/vocab/unit/PERCENT",
  "derivation": {
    "function": "https://w3id.org/open-control/brick#MaximumValue",
    "inputs": ["https://brickschema.org/schema/Brick#Damper_Position_Sensor"]
  },
  "provisional": true
}
```

Keep the claim provisional even with a verified class. The host supplies the maximum over
served zones; no `%` attribute is injected. On the same rule `Fan_On_Off_Status__Supply_Fan`
is confirmed: Brick `Fan_On_Off_Status`, component Brick `Supply_Fan`, relation `part` from
the dictionary, not a new class named after the whole input.

`AHU-0023` and `AHU-0024` each take `SoftwareSignal__local_day` (Integer). Preserve the
`oco:SoftwareSignal` class, label `local_day`, provisional true and the following fields from
`points/ahu.points.json:519–542` (excerpt). The host chooses the calendar, time zone and paired
sample gate; there is no sensor to invent or function IRI to synthesize.

```json
{
  "role": {
    "name": "local_day",
    "binds": "AHU-0023, AHU-0024: Pair the site's civil day with the sample gate for this instance's supply temperature or static pressure setpoint respectively."
  },
  "derivation": {
    "inputs": [],
    "computation": "Host calendar input for daily AHU reset diagnostics. Use consecutive local dates in one configured time zone; a 23 or 25 hour day advances the ordinal once. Do not use elapsed UTC days, a day-of-month, or an hourly pulse."
  }
}
```

**Producer mapping and measured fit.** Across 15 dictionaries, project the fields above from
each entry, expanding `{ontology,name}` references, `equipment_class` and `qudt_unit` with
dictionary namespaces. Map `unit` to `sourceUnit`, retain the whole non-null `s223` object,
drop the inactive null derivation branch and omit absent/null top-level fields. Preserve
explicit false. `kind` is checked against the graph type, not copied. Descriptions, notes,
namespace/version manifests and dictionary schema stay in the pinned source, not in this
projection. Losslessness starts at the resulting tuple, not the entire dictionary.

Of 185 entries, 12 have roles, seven have site scope and four have space scope;
28 use named functions, eight prose with inputs and three
prose without. Flags: 72 false, 95 true, 18 missing. With compact UTF-8 JSON the largest
projected payload was 1,400 bytes (1,480 ASCII wire bytes excluding quotes); maxima were 393 bytes for
computation, 166 for binds, 202 for pattern, 64 for name, 11 inputs and two aspects. Hence
the prose exception to 256 bytes. These are dictionary measurements, not binding coverage.

## Impact and decision boundaries

| Surface | Proposed effect of changing only records |
| --- | --- |
| Author text, builder, wire, diff | Breaking replacement above; update schema, spelling checks, metadata diff and fixtures together. Keep ordinary unit diffs separate. |
| CXF import/export | Preserve the canonical member on the shared subset. The [identity ruling](https://github.com/jscott3201/open-control-engine/issues/1070#issuecomment-7721647229) supersedes the original byte-stability proposal: loaded export restores reminted roots and child names and unlinked declarations even without records. No promise that either reader accepts the other's entire graph dialect. |
| Inventory | Join by declaration, expose raw and effective facts separately. #1040/#967 own observation and executable-local mapping; later inventory work owns aliases, physical, trend and point-list policy. No new slots. |
| Catalog | `oce-api/src/catalog.rs` describes classes, not models. Expose class/port declarations through a `catalog()` entry accessor (empty without explicit class evidence), never instance data. Keep canonical catalog JSON, signatures and `catalog_content_id` unchanged. Recount live vocabulary separately. |
| Store | Project subject and ordered records alongside resolved points. `oce-store::SemanticPayloadDto` has language, optional version, mime and payload but no ordinal. Host writes version separately and preserves ordinal and model edition; do not promise ordering from today's port or persistence from deferred `MemStore` methods. |
| Content ID | Keep `oce-api/src/content_id/mod.rs` exclusions. Same computation with different descriptions can share `oce:canon1:`; compare subject-keyed canonical record bytes separately for deployment, never cache bindings by content ID alone. Boundary attributes and input acceptance still count. |
| Receipts | No new hash input. Same build, spec, results and recorded diagnostics give the same receipt ID; changed load warnings or engine version can move it (`oce-verify/src/receipt.rs`). A receipt does not attest annotations. |
| Blob and snapshot | Keep `oce-api/src/blob.rs` writing empty opaque `semantic_point` slots despite `oce-graph` supporting borrowed bytes. Neither artifact is a record source. No snapshot layout or restore policy change. |
| Fence | No bump here. First approved post-release format change uses 0.12.0 if not already bumped, revision 1 throughout, frozen 0.11.0 blob/snapshot typed `EngineVersionMismatch` tests and coordinated regeneration. Attribute propagation and quantity kinds belong to joint #829/#632/#743: preserve labels, measure separately and jointly against 0.11.0, explain every delta and stop on unexplained drift. Isolate record-only controls within one build. |

## Review gates and proposed child issues

**Review before code:** confirm the exact IRI, payload keys, provenance/rebase API, limits and
producer mapping, including how to document the remaining non-dictionary subjects. Revisit the
spelling if authoritative CXF evidence appears.

1. **Codec and declaration table** after review and fence coordination. Hand-write paired
   text, wire, CXF and expected decoded byte fixtures independently of the writers. Include
   duplicated records, escaped JSON, combining marks, CRLF, opaque remote-context text,
   fan-out, shared sources and conflicts. Pin exact errors for aliases, duplicate keys,
   unsupported sites and malformed known profiles; test each cap at and one over, including
   expansion on print. Measure peak allocations and counted work under hostile inputs.
2. **Author and loaded carry-through** after the codec. Compare both routes to those bytes,
   repeat parse/write twice, permute graph order and hash seeds, and pin diagnostic order.
   Exercise both AHU examples, `SoftwareSignal__sample_ok` (prose with inputs), both scopes,
   and every mixed-status row in both orders with hand-derived outcomes. Compare direction,
   expanded subject and ordered bytes after CXF → author → formatted text → wire → CXF and
   loaded export. Use equal locals under distinct namespaces, qualified roots, supported
   compact versus absolute IDs, fresh defaults, explicit rebase and stale/colliding origins.
   Instrument cold access to fail during frame execution, verify the guard trips on an explicit
   read, and compare absent, changed and maximum annotations on identical schedules. Require
   equal frame allocation counts/bytes, bitwise traces, refusals, state, canonical IDs, blobs
   and snapshots for the controlled pair; exercise named, slot and decoded-blob execution.
3. **Facade, catalog and host projection** after carry-through and reviewed #1040 and joint
   propagation notes. Prove no cross-model contamination, no implicit physical classification,
   ordered store reconstruction and conflict visibility. Audit curated coverage against the
   live class list, not the historical 133.
4. **Library L6** pins the producer after carry-through. Start from #250's 139 bundles
   (137 faults plus two routines). Check in an independent table keyed by bundle, direction and
   expanded IRI. Comparing root `hasInput`/`hasOutput` references to `graph.oce` and routine
   `interface.json` gives **650 subjects**: 367 fault inputs (179 distinct dictionary entries,
   eight uses via explicit `sys`/`vav` imports of `zone`, never a global name search),
   266 fault outputs and 9 routine
   inputs / 8 outputs. Exclude mutants, internal ports and six unused dictionary rows. Expect
   dictionary projections on all 367 (182 false, 162 true, 23 unspecified). For the other 283
   require separately reviewed expectations from card outputs and routine interfaces; propose
   name-only, unspecified records where only identity is known. Never invent classes or count
   absence as a round trip. Fail missing, extra, reassigned or reordered evidence; report
   omitted source fields and provisional/unsupported cases separately. Compare
   ordered annotation bytes through both routes, content/spec IDs and replay results against
   baseline, isolating version and propagation deltas. Separately #1012 binding needs a
   checked-in independent expected table for every rule input against Brick 1.5 plus OCO,
   including ambiguities and incompatibilities with reasons. Round trips cannot prove matches.
