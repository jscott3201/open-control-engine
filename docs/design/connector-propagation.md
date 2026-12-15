# One signal, one connector contract

**Draft for review · #829, #632, #743 · M8 #1066.** Apply public OBC §7.10 at load, before
flattening can erase evidence. The [December ruling](https://github.com/jscott3201/open-control-engine/issues/829#issuecomment-7719136484)
supersedes #632's separate PR, fixed counts and no-ID/no-bump guard. #631 landed; keep its
[unit rules](unit-spellings.md). Review before implementation or regeneration.

## Which declarations meet?

1. After specialization and orientation, union **active canonical edges** undirected for
   metadata only. Carry `oce-cxf`'s `nested_boundaries` identities and typed declarations
   through lowering. Join each root input to **all** `external_inputs` with its expanded IRI,
   each driver to every sink and root output alias, and each erased nested input/output to
   both sides transitively. Direct input → output joins both minted `PassThrough` ports despite
   the missing wire. Never cross authored blocks or join by name alone. Keep driver, type
   (#831) and assignment checks; no points for unused inputs, undriven outputs or erased ports.
2. In `oce-validate`, gather once per component, including ordinary flat graphs. For Real
   `unit`, `quantity`, `min`, `max` and Integer `min`, `max`: absent stays absent; one distinct
   declaration fills every gap in either direction. No role wins. Compare resolved text byte
   for byte, grounded Real bits (including signed zero), Integers exactly. Multiple values
   refuse once per field: `unit-quantity-mismatch` for labels, `bound-mismatch` for bounds
   (including nested bounds, replacing #822's generic code). Subject: expanded root input,
   else driving output, else least expanded endpoint IRI. Order by subject then field as above;
   cite conflicting sources and values within diagnostic budgets. Distinct `displayUnit`s
   warn once (`display-unit-divergence`); never spread display, `nominal` or `unbounded`.
3. Stage shared declarations; reject non-finite bounds. Check for crossed ends only after
   combining explicit bounds and applying missing-end defaults, never per member first.
   Commit **all** components and sidecars atomically or retain the prior graph and engine.
   Preserve resource limits; intern terms and sort declarations, never compare every pair.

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

Recognize `hasQuantityKind` under both #631 QUDT schema namespaces after context expansion.
Require an IRI node on Real connectors (including signature-resolved members); reject on
other connector types. Compare expanded IDs as for `S231:quantity`; literals stay literal.
Apply modeled-key near-miss checks; reject duplicate or dual properties even if equal
(`malformed-document`, node subject) before unification. Parameter kinds remain opaque;
no parameter, catalog default or annotation supplies a signal. Preserve key, token and
declaring endpoint separately; flattened export writes effective bare S231 strings once.
No local-name equivalence, unit conversion or inference: `K` conflicts with `degC`; `q:Pressure`
stays the supplied pressure IRI even beside `Pa` and conflicts with `PressureDifference`.

Commissioning (`oce-verify`, `bind_ports`, #662) reads topology. Test import and reload:
match `cdl.unit` including absence, then quantity by local name **only here**. For `K`,
`ThermodynamicTemperature` accepts `degC`/`degF`, `TemperatureDifference` their `_delta`
conversions (no offset);
reject crossed pairs as `unit-refused`. Both allow identity; other/missing quantities retain
any otherwise valid row.

## Evidence before regeneration

**Observed at 0.11.0 (`eb370d99`).** Of tracked `.jsonld` and `.cxf.json` files with an
`@graph` array, `Engine::load_cxf` accepted 156/254 non-vendor documents (334 executable
inputs), 7/44 G36 translations (18 inputs), neither CXF-Core nor CoolingCoilValve, and
640/640 library graphs (`c2bf331`, 1,737 inputs). [Library #250](https://github.com/jscott3201/open-control-library/pull/250)
establishes equivalent connector inputs at `ebeca1a8`: only `S231:translationSoftwareVersion`
changed in all 640 emits. G36's 160 kinds split 58 Real inputs, 32 Real outputs and 70 parameters.

**Prediction, not an implementation result.** On copies of loading documents, fill missing
fields on explicit `isConnectedTo` components touching root inputs (R) or nested ports (N);
substitute `S231:quantity` for connector kinds (Q). Reload with 0.11.0. Counts are changed
**paths**, including export twins. R and N select overlapping whole components, so either can
copy the other's declarations. This misses implicit ports, specialization and new conflicts.

| Probe | Changed point lists | Changed IDs | Changed input domains |
| --- | ---: | ---: | ---: |
| R / N / R+N | 53 / 5 / 53 | 5 / 0 / 5 | 2 / 0 / 2 |
| Q / R+N+Q | 1 / 54 | 4 / 9 | 0 / 2 |

R gives `pass_through.a` K, `declared_input_attrs.yPass` PressureDifference and
`declared_output_attrs.uPass` Pa, PressureDifference and bounds (last two fixtures also
as exports). Q adds Pressure to `ReliefFan` and thermodynamic temperatures to `SupplySignals`,
`TimeSuppression` and `ControlLoops`. N touches both #829 controllers and three `optimal_start`
fixtures; internal changes alone predict no ID move.

**Required:** on the real loader compare baseline, root unification only, nested propagation
only, both, kind recognition alone and with each combination. Enable only the named new
sources; retain baseline agreement checks. Include refused loads and conflicts visible only
jointly. Publish per-path before/after diagnostics, field gains and sources, points,
topology, domains, manifests, export bytes, IDs and blobs. Stop on unexplained changes or
unapproved domain/load changes. Test against a hand-built component oracle, reordered fan-out,
rollback, RT-2 byte fixpoint and deterministic replay. Regenerate affected pins and goldens
once together; separate semantic changes from version-only exports, blob headers and CRCs.
First qualifying change sets 0.12.0 unless already set; keep revisions 1 and `oce:canon1:`.
Prove 0.11.0 blobs and snapshots refuse with `EngineVersionMismatch`. No vendor edits.
