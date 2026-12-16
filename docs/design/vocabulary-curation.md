# Vocabulary curation: which classes still need evidence?

**Draft for review · #1090 under #1066.** [Decision 15](vocabulary.md) counts a class
when `curated.json` names it. For current counts see the
[`oce-vocab` coverage table](../../crates/leverage/oce-vocab/README.md#coverage)
or run the recount below on your checkout.

## Historical baseline at `7be709bc`

Before the first curation batch, **120 of 133 authorable classes were generated-only**.
The other three of 136 catalog entries were reserved lowering identities
`urn:oce:lowering#PassThrough.{Real,Integer,Boolean}`; exclude them from both files.
After #1087 and #1091, all three inputs below still matched `9947a0e5` byte for byte.

The baseline table groups work by exact `CDL.` namespace. Generated covers every authorable
class in catalog order. C/P counts connector declarations and base parameters, not
expanded slots. Start with Discrete; split Reals by arithmetic, arrays, then control.
Evidence leads are test topics in `crates/oce-blocks/src/`, not claims of coverage.

| Family | Generated | Named | Missing | C/P | Check before writing |
|---|---:|---:|---:|---:|---|
| Discrete | 7 | 3 | 4 | 17/7 | `discrete_tests.rs`: first sample vs hold |
| Logical | 22 | 5 | 17 | 59/18 | edge, latch and timing tests: initial state |
| Integers | 21 | 1 | 20 | 57/13 | integer edge tests: thresholds and limits |
| Conversions | 4 | 0 | 4 | 8/4 | conversion tests: rounding ties |
| Routing | 15 | 0 | 15 | 33/30 | routing tests: index order and shape |
| Reals | 45 | 4 | 41 | 116/69 | arithmetic, matrix and filter tests: domains, axes, reset |
| Reals.Sources | 7 | 0 | 7 | 12/23 | source tests: time origin |
| Logical.Sources | 4 | 0 | 4 | 4/9 | pulse tests: transition instant |
| Integers.Sources | 3 | 0 | 3 | 3/9 | timetable tests: knot selection |
| Psychrometrics | 3 | 0 | 3 | 9/1 | psychrometrics tests: declared units and domain |
| Utilities | 2 | 0 | 2 | 4/4 | utilities tests: assertion and solar-time behavior |
| **Total** | **133** | **13** | **120** | **322/187** | |

Run at the repository root on `7be709bc` to reproduce the baseline, or on a later
checkout to enumerate its missing paths in catalog order:

```sh
python3 - <<'PY'
import json
def rows(name):
    path = f"crates/leverage/oce-vocab/data/{name}.json"
    return [r["class"] for r in json.load(open(path))["classes"]]
entries = json.load(open("crates/oce-api/contracts/catalog.json"))["entries"]
a = [r["class_path"] for r in entries if not r["reserved"]]
c = rows("curated")
assert rows("generated") == a and len(a) == len(set(a))
assert c == [k for k in a if k in c]
for k in a:
    if k not in c:
        print(k)
PY
```

**Baseline subjects.** 265 named ports plus 57 connectors on 28 shaped classes gave 177
inputs and 145 outputs. Strip index templates from 184 `param_defaults` names and add
the three rule-only `TimeTableMatrix.base` entries (`table`). Of 509 descriptions,
505 come from vendored `cxf-core/CXF-Core.jsonld` across 132 classes. Only
`Logical.TrueHoldWithReset` lacks upstream text: `logical_timing_tests.rs` and loaded
engine checks support `u`, `clr`, `y`, `duration`. The old count of six predates removal
of `MatrixGain.nin` and `.nout` (#773). The 14 notes covered 12 other classes:
12 class-wide, two on parameters (`TrueDelay.delayOnInit`, `Stage.holdDuration`).
The baseline kind counts were seven loop, four port-order, two pitfall and one convention.

**Baseline CLI counts.** Both assertions in `oce-cli/tests/` counted 14 notes at
`7be709bc`. `vocabulary.rs` checked `oce catalog --json` across all 136 entries
(133 authorable, 132 linked, 187 parameters, 99 ranged). `catalog_text.rs` compared
133 resolved classes **including the three reserved identities** (94 ranged parameters).
Its parameter fixture could not resolve the three `TimeTable` sources.

## Evidence boundary and exit

`oce-vocab/tests/vocabulary/` pairs `generator/units.rs` with `declared_units.rs` to check
declarations (at baseline: units on 21 connectors/52 parameters, quantities on 11/41). Use only
`oce_api::QUDT_UNITS` for unit correspondences; a fallback like `1/s` is source text.
`q:Pressure` loses the pressure/difference distinction; only the pinned
`SpecificEnthalpy_TDryBulPhi.pAtm` declaration resolves it here.

`oce-cxf/src/quantity_kind.rs` reads `qudt:hasQuantityKind` on connectors only.
Keep that separate from the generator's inversion of source quantities. Neither
propagated labels nor loaded [semantic records](semantic-records.md) supply missing
class declarations. The [inventory](io-inventory.md) describes a loaded model:
`Engine::io().declarations()` includes non-executable root declarations, while
`Engine::point_list()` selects executable declarations only on explicit opt-in.
Use `oce points`, `oce points --all` and `oce doc` for instance evidence, not
class coverage. Names, direction and units cannot establish Brick
class, equipment, wiring, trend or binding. Require explicit producer evidence and a
separate Brick/OCO binding oracle; mark unsupported claims as gaps.

**Proposed stronger exit:** Require a sourced, class-specific typed note on every
authorable class. At baseline, Decision 15 counted `Logical.TrueHoldWithReset` for
its descriptions alone, so the stronger rule added it to the 120 missing classes
(**121 initial note targets**). Cite a pinned declaration or named test and show a
distinguishing input/result or refusal. If evidence is missing,
block that class and escalate on #1090; boilerplate or guesses cannot close the gap.

After draft PR review, for each batch:

- Extend `coverage.rs` and `curation.rs` with independently reviewed expected class,
  subject and kind sets. Delete a required note, substitute a stale subject or reserved
  class, duplicate or reorder entries: each must fail. Check canonical rewrite equality.
- Exercise behavioral notes in `engine_agreement.rs` against hand-derived cases on
  both sides of the boundary. Reconcile its kind counts with the live notes.
  Keep `widths.rs` mappings, `.mo` checks and `freshness.rs`
  double regeneration byte-stable. Hand-edit `curated.json` only for text; never replace
  generated descriptions or copy catalog defaults/ranges.
- Preserve engine signatures, catalog ID and fixture/provenance goldens. Review affected
  CLI catalog transcripts and recount the two assertions independently. While the text
  fixture omits the `TimeTable` sources, their notes count only in the JSON total.
  Run the `oce-cli` suite every batch alongside changed-crate proof. Update docs and add a
  changelog fragment. CLI rendering (#534) and resource limits (#533) stay separate.

Recount at each batch. At exit require both files to match the live authorable class set
exactly, with no generated-only or note-free classes.
