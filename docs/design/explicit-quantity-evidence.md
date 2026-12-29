# Explicit quantity evidence on CXF connectors

**Draft for review · [#1111](https://github.com/jscott3201/open-control-engine/issues/1111)
under #1066.** The [owner chose engine round trip](https://github.com/jscott3201/open-control-engine/issues/1111#issuecomment-7783167278).
Extend [connector propagation](connector-propagation.md) under the
[quantity ruling](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719136484).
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

## Load contract

After document context, property, identity and type expansion, collect claims together
on `resolve::connector_ids` roles, before lowering. Match full IRIs and equivalent
prefix expansions. Whole-term aliases apply to predicates and datatypes only:
a bare term as the kind `@id` still gives `relative-iri`. S231 means
`http://data.ashrae.org/S231#` (also the engine's compact `S231:` convention);
QUDT schema means `http://qudt.org/schema/qudt/` or its `#` variant. Predicate
aliases do **not** make different object IRIs equivalent.

| One connector's evidence | Effective `RealAttrs.quantity` or refusal |
|---|---|
| No quantity, or only native `S231:quantity` | Keep existing absence and native term rules. |
| QUDT `hasQuantityKind`, exactly one `@id`, marker absent | Keep the expanded IRI verbatim, including unknown kinds. Slash and hash Pressure remain distinct. |
| That kind expands to exactly `http://qudt.org/vocab/quantitykind/Pressure` and QUDT `isDeltaQuantity` is true | Use the native string `PressureDifference`. Agree only with that exact effective text; never with unmarked Pressure or `AbsolutePressure`. |
| True with any other kind (including hash Pressure and `TemperatureDifference`), or explicit false with any kind | `non-subset-construct`. Never silently treat an explicit marker as absent. |
| `S231:hasQuantityKind` | Extract a string, `{"@value":"Custom"}` or that object with exact XML Schema `string` type into `TermAttr::Bare`. Apply native text checks; never expand or rewrite the literal. |

Read a JSON boolean or exactly `@value` plus `@type` with XML Schema `boolean`.
Typed values may be JSON booleans or the strings `"true"`/`"1"` (true) and
`"false"`/`"0"` (false). All false forms refuse. Only for these new predicates, accept
unbound lowercase `xsd:boolean`/`xsd:string` as shorthand for the respective full
`http://www.w3.org/2001/XMLSchema#` IRIs. Bound aliases must expand exactly; reject
spoofed bindings. Keep native term rules unchanged. Reject bare marker strings,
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

## Engine round trip and upstream controls

DTO parse/write preserves members, not token spelling. Extend raw presence and
`Sources::collect` to keep each authored key and exact raw value token once on its
original retained signal endpoint (`quantity` and `isDeltaQuantity` separately).
[Graph export](../cxf-round-trip.md) emits one bare `S231:quantity` per represented
effective label, never reconstructed source syntax. No runtime field.

Repeat the 11 direct [fromCxf](https://github.com/lbl-srg/modelica-json/blob/834ef257df05ea27316e9425e0e5a42b5f62b55d/lib/qudt.js#L151-L168)
probes at `834ef257`: Pressure with true, typed `"true"` or `"1"` returns
`PressureDifference`; absent, false, typed `"false"` or `"0"` returns `Pressure`.
For both `PressureDifference` and `CustomQuantity`, `S231:hasQuantityKind` returns
the literal; **`S231:quantity` alone returns null**. The [inverse](https://github.com/lbl-srg/modelica-json/blob/834ef257df05ea27316e9425e0e5a42b5f62b55d/lib/qudt.js#L109-L116)
can also return a known kind despite unsupported true (test `TemperatureDifference`).
Engine refusals are deliberately stricter. Upstream-readable export is a
[separate assessment](https://github.com/jscott3201/open-control-engine/issues/1112#issuecomment-7783175641).

## Implementation proof after review

- Replace the numeric fallback opacity assertion in `resolve_unit_spellings.rs:294–301`
  with `malformed-document` on connectors only. Preserve parameter and `S231:hasQuantity`
  controls. Compare baseline, delta only, fallback only and both on identical bytes.
  Independently derive component labels and conflicts; pin full IDs against native controls.
  [Identity](content-id.md) changes for changed executable boundary labels, not internal
  evidence alone. Require equal normalized IDs, domains, labels and RT-2 export byte
  fixpoints after complete reload; test hidden-state and incomplete exports separately.
  Check topology, inventory, `points`/`--all`, `doc`, manifests, blobs and replay bits.
- Commission before and after reload: pressure rows unchanged; for K, absolute temperature
  accepts offset °C/°F, difference accepts only delta conversions, both allow identity.
  Crossed rows give `unit-refused`. Local-name checks stay confined to commissioning.
- `oce-api/src/admission.rs` caps serialized input at 8 MiB or less. Direct `import_cxf`
  callers own the byte limit. Both enforce document counts and at most 8 MiB **added**
  by context expansion. Long absolute IRIs add zero. After unification `oce-validate`
  separately caps labels on connectors and declared boundary outputs at 8 MiB, not raw
  evidence or import alone. Test at/over each applicable limit on both paths. Prove
  source storage linear in input, independent of fan-out; bound diagnostics and work
  under alias floods and long prefixes. No new global cap, pairwise scans or tick reads.
- Compare every tracked `.jsonld`/`.cxf.json` graph: 300 Engine at `0462b0c5` including
  vendor and negative fixtures; 640 Library at `5ce3e70e` (139 subjects, 501 mutants).
  Include refusals and synthetic controls; catch missing paths and one-bit drift.
  A literal scan of those 940 graph files found neither `isDeltaQuantity` nor
  `S231:hasQuantityKind`; check aliases too. The connector evidence's
  [`capture.rs`](https://github.com/jscott3201/open-control-engine/blob/454be052b364f12ba6b25a7fbc33c05adbbaf04b/scripts/connector-evidence/capture.rs)
  is historical, not the oracle. The [newer core](https://github.com/lbl-srg/modelica-json/blob/0c0975ad4415590e688202c1cf1d65bb86302303/CXF-Core.jsonld)
  references the marker in shapes only; the same 52 compact kinds now use slash
  instead of hash. Keep producer drift separate. Stop on unexplained changes or
  unapproved load/domain drift. Keep 0.12.0, revision 1, pins and goldens. Implementation
  and proof require a linked issue after review.
