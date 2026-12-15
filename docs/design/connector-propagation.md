# One signal, one connector contract

**Draft for review · #829, #632, #743 · M8 #1066.** Apply public OBC §7.10 at load, before
flattening can erase evidence. The [December ruling](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719136484)
supersedes #632's separate PR, fixed counts and no-ID/no-bump guard. #631 landed; keep its
[unit rules](unit-spellings.md). Review before implementation or regeneration.

## Which declarations meet?

1. After specialization and orientation, `oce-cxf` unions **active canonical edges**
   undirected for metadata only. Keep #822 shape/grounding and #831 type checks. Before
   erasure, `nested_boundaries` builds a load-only sidecar owned by `oce-model::ModelGraph`
   (empty for flat authors): component key = least expanded endpoint IRI, members = original
   endpoint IRIs mapped to surviving connector IDs or boundary indices, plus erased typed
   declarations. Retain source IRI, key and token separately from effective values.
   Join each root input to **all** `external_inputs` with its expanded IRI,
   each driver to every sink and root output alias, and each erased nested input/output to
   both sides transitively. Direct input → output joins both minted `PassThrough` ports despite
   the missing wire. Never cross authored blocks or join by name alone. Keep assignment
   checks; no points for unused inputs, undriven outputs or erased ports.
2. Replace #822's importer agreement pass with one `oce-validate` gather over the sidecar
   and flat connections, even for nested-only components with no survivor. Move agreement
   tests to validation; retain import shape, type and budget tests. For Real
   `unit`, `quantity`, `min`, `max` and Integer `min`, `max`: absent stays absent; one distinct
   declaration fills every gap in either direction. No role wins. Compare resolved text byte
   for byte, grounded Real bits (including signed zero), Integers exactly. Multiple values
   refuse once per field: `unit-quantity-mismatch` for labels, `bound-mismatch` for bounds
   (including nested bounds, replacing #822's generic code). Subject: expanded root input,
   else driving output, else least expanded endpoint IRI. Order by subject then field as above;
   cite conflicting sources and values within diagnostic budgets. Distinct `displayUnit`s
   warn once (`display-unit-divergence`); never spread display, `nominal` or `unbounded`.
3. Stage declarations; reject `non-finite-bound` at source and `crossed-bounds` on the
   component only after combining explicit bounds and applying missing-end defaults.
   At both `unify_attributes` and `unify_and_validate`, a later conflict or validation error
   rolls back connectors, `boundary_inputs`, `boundary_outputs` and sidecar together.
   Keep the prior engine on failure. Intern terms and sort declarations, never compare every pair.

## Admission and export

Point rows and manifests use effective values. Read-only output aliases use their driver's
slot, not extra rows. Topology and [identity](content-id.md) use boundary labels and exact
input domains, not internal attributes or output bounds themselves. No metadata reads on tick.

- **Narrowing** ([shared pass-through bounds](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719518229)):
  in `declared_output_attrs` and its export, `yPass` constrains formerly unbounded `uPass`.
  Admit −50 and +50 Pa; reject 51 and the adjacent floats outside both ends.
- **Widening** ([Integer defaults last](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719569698)):
  replace `frame_inputs`' per-member default intersection. Use the i32 limit for each end
  only if absent component-wide. Imported root max 2,147,483,648 plus an unset target admits
  that value, rejects its successor; mirror with min −2,147,483,649 and its predecessor.
  An explicit target max 2,147,483,647 instead conflicts, never clips. These are derived
  cases, not observed deltas. Compare exact `i64` values; no authoring syntax change.

Prove both rulings in input definitions, host and compiled admission, and after reload.
`oce-cxf`'s `export_pass_through.rs` currently treats populated minted input attributes as
`HiddenState`. Elide propagated fields only when the corresponding exported boundary
represents each identically (including Real bits). Still refuse hidden or divergent state,
including omitted attributes on deferred blocks. Pin RT-2 byte fixpoints and domain/ID
agreement for both `declared_input_attrs` and `declared_output_attrs`, with negative controls.

## Quantity and unit

On root, nested and instance connectors (including signature-resolved members), recognize
`hasQuantityKind` under `http://qudt.org/schema/qudt` + `#` or `/` after context expansion.
Require exactly `{"@id":…}`; compare expanded IDs as for `S231:quantity`, which also accepts
literal strings and typed literals verbatim. Relative IDs: `relative-iri`. Wrong shape,
non-Real usage, duplicate/dual keys even if equal, unbound `qudt:` or case/space/invisible
key errors: `malformed-document`. Near-miss schema or QUDT vocabulary used as schema:
`vocabulary-namespace-mismatch`. Subject the node; enforce document, expansion and excerpt
budgets before propagation. Unrelated namespaces and kinds on parameters or nonconnectors
stay opaque; CXF-Core remains catalog evidence, never a default. Export effective bare
S231 strings once.
No local-name equivalence, unit conversion or inference: `K` conflicts with `degC`; `q:Pressure`
stays the supplied pressure IRI even beside `Pa` and conflicts with `PressureDifference`.

Commissioning (`oce-verify`, `bind_ports`, #662) reads topology. Test import and reload:
match `cdl.unit` including absence, then quantity by local name **only here**. For `K`,
`ThermodynamicTemperature` accepts `degC`/`degF`, `TemperatureDifference` their `_delta`
conversions (no offset). Reject crossed pairs as `unit-refused`. Both allow identity;
other/missing quantities retain any otherwise valid row.

## Evidence before regeneration

**Observed at 0.11.0 (`eb370d99`).** Of tracked `.jsonld` and `.cxf.json` files with an
`@graph` array, `Engine::load_cxf` accepted 156/254 non-vendor documents (334 executable
inputs), 7/44 G36 translations (18 inputs), neither CXF-Core nor CoolingCoilValve, and
640/640 library graphs (`c2bf331`, 1,737 inputs). [Library #250](https://github.com/jscott3201/open-control-library/pull/250)
establishes equivalent connector inputs at `ebeca1a8`: only `S231:translationSoftwareVersion`
changed in all 640 emits. G36's 160 kinds split 58 Real inputs, 32 Real outputs and 70 parameters.

After `import_cxf` and `unify_and_validate`, roots declare fields absent from targets:
unit/quantity/min/max on **208/148/49/42** non-vendor child targets, **3/2/4/4** minted
pass-through inputs, **16/0/2/0** G36 targets (including implicit ports) and **14/0/14/6**
library targets (`ebeca1a8`). These are one-way gaps, not point counts or a conflict oracle.

**Predictions only.** The 0.11.0 copy probe fills gaps from the first value on overlapping
explicit root (R) or nested (N) components. R/N/RN drop absent-target edges and exercise
none of seven loading G36 translations. Q substitutes only compact `qudt:hasQuantityKind`
(`ReliefFan`: Pressure); RNQ inherits both limits. No mode fills minted inputs, models
specialization or simulates conflicts. Do not set regeneration scope from these counts.

| Issue | Replace historical expectations with |
| --- | --- |
| #632 | Bidirectional fan-out, direct wires and both domain rulings above; recount, not 40 documents or unchanged IDs. |
| #829 | Test nested-only disagreements, aliases and root overlap. Recheck both controllers: internal gains alone cannot move IDs under the unchanged encoding. |
| #743 | Pin key/role refusals, pressure conflict versus source fidelity and both commissioning directions; count connectors separately from parameters. |

**Required:** on the real loader compare baseline, root unification only, nested propagation
only, both, kind recognition alone and with each combination. Enable only the named new
sources; retain baseline agreement checks. Include refused loads and conflicts visible only
jointly. Publish per-path before/after diagnostics, field gains and sources, points,
topology, domains, manifests, export bytes, IDs and blobs. Stop on unexplained changes or
unapproved domain/load changes. Test against a hand-built component oracle, reordered fan-out,
rollback, RT-2 byte fixpoint and deterministic replay. Regenerate affected pins and goldens
once together; separate semantic changes from version-only exports, blob headers and CRCs.
First qualifying change sets 0.12.0 unless already set; keep revisions 1 and `oce:canon1:`.
Prove 0.11.0 blobs and snapshots refuse with `EngineVersionMismatch`. Update round-trip,
host, unit-spellings and commissioning docs; ship impact and migration fragments covering
graph construction, diagnostics, re-export and recompilation. No vendor edits.
