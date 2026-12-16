# Explicit quantity evidence on CXF connectors

**Draft for review · [#1111](https://github.com/jscott3201/open-control-engine/issues/1111)
under #1066.** Extend [connector propagation](connector-propagation.md) under the
[owner ruling](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719136484).
The [public OBC example](https://github.com/lbl-srg/obc/blob/e1d956b952174885ad2ad1f70357eb6ec8f7d92a/specification/source/cdl.rst#L1831-L1846)
distinguishes `PressureDifference` from `AbsolutePressure`. Neither `Pa`, a point name,
nor a catalog entry says which was intended.

## What the reader misses

At `834ef257` the [extractor](https://github.com/lbl-srg/modelica-json/blob/834ef257df05ea27316e9425e0e5a42b5f62b55d/lib/cxfExtractor.js#L826-L836)
writes either a QUDT kind (sometimes with a delta flag) or an S231 literal. The
[table](https://github.com/lbl-srg/modelica-json/blob/834ef257df05ea27316e9425e0e5a42b5f62b55d/lib/qudtVocab.js#L169-L185)
and [reader tests](https://github.com/lbl-srg/modelica-json/blob/834ef257df05ea27316e9425e0e5a42b5f62b55d/test/test_qudt.js#L272-L300)
give one delta inverse. `TemperatureDifference` has its own kind.

In #1111's `7be709bc` direct-wire probes (`pass_through.jsonld`, `b` in Pa), plain
slash Pressure, true, typed true and true against plain Pressure all loaded as the same
IRI on both ends (`oce:canon1:756c5e061…`). True against native `PressureDifference`
failed. Fallback `CustomQuantity` and absence shared `6890cdd40…`; native text gave
`302247f0e…`. At `ced20274`, `oce-cxf/src/quantity_kind.rs` still reads only the QUDT
kind from `Node::other`. In `expand.rs`, `Sources.kinds` can identify just one key per
node. Merely replacing the value would lose the marker's source.

## Proposed load contract

After document context, property, identity and type expansion, collect claims together
on `resolve::connector_ids` roles, before lowering. Match full IRIs and equivalent
prefix/term aliases, including split namespace/local expansions. S231 means
`http://data.ashrae.org/S231#` (also the engine's compact `S231:` convention);
QUDT schema means `http://qudt.org/schema/qudt/` or its `#` variant. Predicate
aliases do **not** make different object IRIs equivalent.

| One connector's evidence | Effective `RealAttrs.quantity` or refusal |
|---|---|
| No quantity, or only native `S231:quantity` | Keep existing absence and native term rules. |
| QUDT `hasQuantityKind`, exactly one `@id`, marker absent | Keep the expanded IRI verbatim, including unknown kinds. Slash and hash Pressure remain distinct. |
| That kind expands to exactly `http://qudt.org/vocab/quantitykind/Pressure` and QUDT `isDeltaQuantity` is true | Use the native string `PressureDifference`. Agree only with that exact effective text; never with unmarked Pressure or `AbsolutePressure`. |
| True with any other kind (including hash Pressure and either temperature kind), or explicit false with a kind | `non-subset-construct`. False asserts more than absence; the producer supplies no unique inverse. |
| `S231:hasQuantityKind` | Preserve a string, `{"@value":"Custom"}` or that object with exact XML Schema `string` type as literal text. Apply native term checks; never expand the text, even if it looks like a compact IRI. |

Accept JSON booleans or exactly `@value` plus `@type`: boolean value or lowercase
`"true"`/`"false"` with `http://www.w3.org/2001/XMLSchema#boolean`. Recognize bound
aliases and conventional unbound `xsd:boolean`/`xsd:string`; reject a rebound `xsd`
with the wrong expansion. No datatype matching by suffix. Reject bare boolean strings,
numbers, arrays (even singleton), null new claims, mixed objects, extra members, scoped
contexts, blank or invisible labels and wrong datatypes. A marker requires a QUDT kind
**on that node**. Reject repeated markers or kinds and any two quantity carriers,
even equal, including a native null beside another carrier. Preserve raw duplicate-key
parse refusals; catch alias collisions before selecting a winner, in either order.

Use `malformed-document` for malformed, orphan, duplicate and non-Real declarations;
keep `relative-iri` for relative kind IDs and existing unresolved-type errors. Reject
case, space, invisible, doubled-colon and unbound reserved predicate mistakes; use
`vocabulary-namespace-mismatch` for namespace near misses and QUDT vocabularies
used as schema. Leave genuinely unrelated namespaces opaque. Keep the new predicates
opaque on parameters, classes and shapes, even with malformed values; retain general
JSON/context guards and native parameter checks. Do not promote fallback globally in
`property_keys.rs` or treat `oce-author`'s separate flat importer as the engine loader.

Use the resolved Real type (including signature-derived `hasInstance` members), never
a recovery placeholder. Check root declarations even if unused, instance ports and
nested boundaries before erasure. `nested_boundaries` skips inactive nodes and
`signal_sources` depends on raw presence for isolated roots. Check claim syntax before
pruning; require Real on active roles only. Only active components propagate. Node-less
implicit ports can receive labels but supply none. Apply existing byte-exact agreement
across direct wires (both minted ports), fan-out, aliases and nested-only components,
never through a block. Distinct labels refuse once per component as
`unit-quantity-mismatch`; preserve ordered subjects, witnesses and rollback.

## Fidelity decision and proof

**Review decision:** approve semantic normalization for the one inverse and literals?
Keep original members through DTO parse/write, and retain each authored key and raw
value token once at its original signal endpoint (`quantity` and `isDeltaQuantity`
separately). Extend both raw presence and `Sources::collect` passes. No new runtime
field. [Graph export](../cxf-round-trip.md) emits one bare `S231:quantity` per
represented effective label, never a reconstructed marker. It cannot recover which
producer spelling supplied native text. If that distinction must survive graph export,
or the effective label cannot be preserved, refuse the unsupported case rather than
silently collapse it. Do not encode false as absence or invent an IRI.

- Compare baseline, delta only, fallback only and both on identical bytes. Independently
  derive component labels and conflicts; pin exact full IDs against native controls.
  [Identity](content-id.md) changes for changed executable boundary labels, not internal
  evidence alone. Require equal normalized IDs, domains, labels and RT-2 export byte
  fixpoints after complete reload; test hidden-state and incomplete exports separately.
  Check topology, inventory, `points`/`--all`, `doc`, manifests, blobs and replay bits.
- Commission before and after reload: pressure rows unchanged; for K, absolute temperature
  accepts offset °C/°F, difference accepts only delta conversions, both allow identity.
  Crossed rows give `unit-refused`. Local-name checks stay confined to commissioning.
- Bound key and datatype expansion, raw token retention, propagated label bytes
  (existing 8 MiB document gate) and diagnostic counts/excerpts. Count work under alias
  floods, long prefixes, repeated fan-out and many bad claims; no rescans per consumer,
  pairwise comparisons or tick reads.
- Recount tracked `.jsonld`/`.cxf.json` graphs: 300 Engine at `ced20274` including
  vendor and negative fixtures; 640 Library at `5ce3e70e` (139 subjects, 501 mutants).
  Record every path including refusals. Neither tree has the new literal key spellings;
  scan aliases too. The [newer core](https://github.com/lbl-srg/modelica-json/blob/0c0975ad4415590e688202c1cf1d65bb86302303/CXF-Core.jsonld)
  references the marker in shapes only; the same 52 compact kinds now use slash
  instead of hash. Keep producer drift separate. Stop on unexplained changes or
  unapproved load/domain drift. Keep 0.12.0, revision 1, pins and goldens. Implementation
  and proof require a linked issue after review.
