# I/O inventory: count connectors, bind keys, list declarations

**Design only · #1070 under #1066.** The
[observation](observation.md), [semantic record](semantic-records.md) and
[propagation](connector-propagation.md) decisions are design inputs at `d3ee7a02`,
not released behavior. Replace the assumption that every connector is a listed software
point. A port can be mandatory for execution even when nobody requested a point list.

**[Approved policy: inventory, reporting and physical classification](https://github.com/jscott3201/open-control-engine/issues/1070#issuecomment-7721317555)**

1. Always expose the full inventory, list status and counts. The engineering list is off
   unless requested; opt-in selects executable scalar root declarations. Bind every required input.
2. Start with a root switch and per-port physical, requested wiring and trend declarations.
   Refuse nested overrides pending hierarchy review.
3. Physical kind is unknown without an explicit declaration. Signal type cannot supply it;
   installed wiring is a host fact.

**[Approved policy: engineering settings, trends and migration](https://github.com/jscott3201/open-control-engine/issues/1070#issuecomment-7721647229)**

4. Keep engineering settings in `urn:oce:io` (4 KiB per subject, 1 MiB total). Validate
   placement, reject duplicates and conflicts, preserve explicit false and classify
   enumerated signals separately.
5. Allow fractional seconds. Zero means on change; absence means unspecified. The host
   controls sampling.
6. Replace provisional inventory and store types before 1.0. Preserve exact typed bounds,
   distinguish required inputs from listed declarations and rebuild stored views from
   source. Both export paths must preserve original point identities or fail explicitly.

These approvals set policy, not shipped behavior. Implementation details below remain
proposals, including the inner encoding, numeric representation, additional limits,
diagnostic codes, API shapes and CLI spelling.

## Released evidence (v0.11.0)

Table paths are relative to `crates/`. Engine source is unchanged through `ed0e3bfb`.

| Load path | What a consumer gets today |
| --- | --- |
| `oce-api/src/{engine,io}.rs` | After validation, build `IoInventory` before canonical checks and instantiation. Walk non-String connectors in arena order, folding external fan-out by path. `PointInfo` takes the first target's attributes, casts Integer bounds to `f64`, collapses Enum to Int and calls Boolean digital, everything else analog by direction. Always `SoftwarePoint`, listed, not hardwired, no trend. `LoadReport.io` and `io_summary()` count these rows (zero Network); `point_list(None)` copies all; a device argument fails. `input_points()` includes internal inputs. |
| `oce-api/src/{frame_inputs,topology,io}.rs` | `input_definitions()` instead groups staging targets, intersects root and target domains (Integer defaults per member), retains enum class and sorts executable paths. Topology pairs these domains with boundary labels and shows driven output declarations, drivers and labels, not output bounds. Latest reads also resolve internal outputs. Named and slot receipts cover only executable root outputs, sorted by path, including elided aliases and lowered wires. |
| `oce-semantics/src/lib.rs`, `oce-api/src/projection.rs` | Separately resolve every non-String connector after instantiation; same direction/type rule, no Mode inferred. Default trend **disabled, OnChange** (`0`; positive `u32` seconds periodic). Projection folds compatible external duplicates, keeps first owner, joins structural type to semantic flags and labels in `PointDto`, no bounds. `LoadedModel` gets this resolved model and an inventory clone. Synthesized model keys hash projected data; they are not computation IDs. |
| `oce-store/src/{lib,memory}.rs`, `oce-api/src/catalog.rs` | Host store traversal uses equipment edges; `MemStore::point_list` returns `StoreError::Unsupported`. `PointListRow` carries interval but no enable bit. It cannot reconstruct absence or disablement. `catalog()` describes classes, not deployments (`leverage/oce-vocab/tests/vocabulary/coverage.rs` pins 136 entries, 133 authorable). |
| `oce-cxf/src/export.rs` | Loaded export substitutes `urn:open-control:cxf-export:root` and remints boundary-driven child port IRIs because their connectors carry the boundary IRI. Stable re-emission alone can hide both losses. |

**Hand count, not a run.** [AHU-0023 at library ebeca1a8](https://github.com/jscott3201/open-control-library/tree/ebeca1a8/faults/ahu/AHU-0023)
has root `urn:open-control-library:bundle:ahu_0023`. In `graph.cxf.jsonld` subtract three
inputs and two outputs from 49 input and 30 output nodes: 46 + 28 connector resolutions.
`graph.oce` fans the Real `Supply_Air_Temperature_Setpoint` to four inputs, Boolean
`SoftwareSignal__sample_ok` to three and Integer `SoftwareSignal__local_day` to one.
Folding removes five: expect **69** connector rows (30 AI, 11 DI, 18 AO, 10 DO),
69 in-memory list rows and 69 projected `PointDto`s, not a host store query result.
Expect **three** frame inputs and **two** receipt keys. `.yDayOk` aliases `.evaluable.y`
(also feeds `fault.u1`); `.yFault` aliases `.fault.y`. Neither alias adds a connector.
`points/ahu.points.json` confirms the setpoint's °C source claim, absent from the graph
input. The provisional local day is host calendar prose with no point inputs. Neither
supplies computation units, wiring or trend policy. Under the decision: 69 connector rows,
three required inputs, two executable output declarations and **zero** listed rows off,
**five** on. Both alias links remain discoverable either way.

## Evidence and proposed annotation profile

[Public OBC §7.7.5](https://obc.lbl.gov/specification/cdl.html#point-list) calls Real and
Integer analog, Boolean digital. Class `generatePointlist` defaults false; optional
`controlledDevice` is a printed label. Instantiation overrides class; higher propagation
overrides lower, targeting blocks for generation and connectors for connection/trend.
Declared but conditionally removed targets may be ignored. `connection(hardwired=…)`
defaults false; `trend` requires a Real interval in seconds (zero means change), `enable`
defaults true within it. These are CDL annotations. The vendored file
`third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld`
declares `S231:controlledDevice` and `S231:generatePointlist` as RDF properties
(11110, 11185); no corresponding usage in the vendored translations. `FreezeStat`'s
`Hardwired_to_BAS` is an enum literal. Neither this evidence nor the public
[CXF table](https://obc.lbl.gov/specification/cxf.html#classes-and-properties) establishes
a complete exchange encoding. No licensed-standard claim.

**Proposed encoding within `urn:oce:io`.** This project property is separate from
`OCE-Point`. On the root block and a declared port,
respectively, examples of the literal CXF member are:

```json
"urn:oce:io": "{\"generatePointlist\":true,\"controlledDevice\":\"AHU\"}"
```

```json
"urn:oce:io": "{\"physical\":\"sensor\",\"hardwired\":false,\"trend\":{\"interval\":0,\"enable\":false}}"
```

* Closed nonempty objects, no nulls. Root block keys: `generatePointlist`, `controlledDevice`;
  scalar root port keys: `physical`, `hardwired`, `trend`; trend keys: `interval`, `enable`.
  Write in that order. All keys optional except `interval` within a trend. Refuse known
  keys on the wrong subject with `io-placement`, unknown keys with `io-shape`.
  Flags are Boolean. Preserve `controlledDevice` (nonblank, control-free UTF-8 up to 256
  bytes) even alone: absent `generatePointlist` still means off.
* `physical` is exactly
  `sensor` (In), `actuator` (Out) or `software` (either); absent means unknown.
  Reject opposite direction and software with hardwired true. `hardwired` describes
  requested connection, not proof of installation. False, including default false, implies
  neither software nor Network. Derive **signal class** AI/AO/DI/DO by OBC direction and
  type; Enum is a separate enumerated In/Out bucket. Retire Network/Mode as inferred
  classes. Host deployment alone records actual equipment, medium and sampling.
* Absent trend = unspecified. Present requires `interval`: nonnegative finite JSON number
  in seconds through 4,294,967,295 inclusive, including fractions. Compare decimal range
  before nearest-even binary64 conversion; reject negative spellings, positive underflow
  to zero and tokens over 32 bytes. Zero → OnChange, positive → Periodic(seconds);
  emit shortest round-tripping decimal. Keep disabled interval and explicit false;
  omitted enable → enabled with default provenance. No implicit sample or frame cadence.
* One root switch selects **all executable scalar root declarations** or none; device
  labels never filter. No per-port list override. Resolve each field from its own subject,
  then the above default; retain presence, source IRI and field separately. No inheritance
  across wires, driver aliases, semantic records or host edits. Preserve #1072 record
  indices and confirmed/tentative conflicts alongside, never as overrides. Reject duplicate
  assignment even if equal. Defer nested/instance/`propagate` support to a reviewed
  hierarchy design; refuse unsupported profile placement or competing recognized S231
  list properties, never silently flatten them. Specialize before emission.
* Follow #1072 literal-key, context, escaping and origin rules. Cap the encoded string at
  4 KiB per subject, 1 MiB aggregate as written, object depth two; enforce outer budgets
  too, before allocation. Reject aliases, duplicate decoded keys, bad shape, invalid
  values, conflicts and excess with typed `io-placement`, `io-duplicate`, `io-shape`,
  `io-value`, `io-conflict` or `io-limit` diagnostics (bounded subject, field and reason;
  stable subject/field order). Never salvage a partial profile.

## One cold model, three views (proposal)

Before elision or connector IRI replacement, `oce-cxf` captures the expanded root,
each surviving declaration (direction and expanded IRI within an edition) and its stable
endpoint map: original expanded endpoint IRI, owner and port, direction and boundary link.
`oce-model` only holds this cold data. Keep execution indices local. Join #1071 effective components and #1072
evidence once at load. `oce-semantics` resolves policy once; `oce-api` joins the actual
binding and lookup tables. Keep declaration attributes distinct from effective values
and retain every target/driver link, not a representative owner. Reject ambiguous keys.

| Case | Connector rows (`IoSummary`) | Declaration and exact-key roles |
| --- | --- | --- |
| Input → N targets | One external In, N links | One declaration, one required frame key, no input aliases |
| Direct input → output | One In and one lowered Out | Two declarations. Out is both connector and boundary key, one receipt slot, no separate alias |
| One internal driver → two outputs | One Out for the driver | Two independent declarations and alias keys, two slots. Driver key stays diagnostic |
| Other internal ports | One per non-String connector | Internal sink is not a frame input; retained internal output is diagnostic only. No list entries or receipt slots |
| Unused input / undriven output | None | Keep each accepted declaration, evidence and warning; no executable key, alias, list row or slot. Undriven lookup stays unknown |

Keep existing load refusals. Sort rows by expanded IRI then direction, links by endpoint
identity, preserve record order and existing frame order. The key index contains each
spelling once with all roles, native type, driver and declaration references. List by
declaration, not driver; report separate declaration, required-input, receipt, alias and
listed counts beside connector totals by signal class. O-01 governs latest reads versus
accepted samples; no new observation guarantee. #967 owns executable-local warning maps.

Use one native domain throughout. Real has optional inclusive finite binary64 ends
(preserve `-0` bits; opposite signed explicit zeros conflict); Integer has exact `i64`
ends (`9007199254740993` must survive), applying i32 defaults per missing admission end
**after** sharing explicit bounds. Boolean has no bounds; Enum retains class and legal
ordinals `1..=N`; String is metadata only. Apply #1071 narrowing across direct wires,
widening, rollback and source-local display units. Output bounds describe signals, not
new runtime checks. Frame preparation uses compiled domains only.

## Migration and implementation follow-ups

1. **Exchange.** Add optional `io` objects to builder and wire, `@io("…")` compact JSON
   to author text at sequence and boundary scope; share the checked codec via `oce-api`.
   Update schema, validation, formatting and diff. Both CXF routes emit only explicit
   declarations. Check both emission plans against the captured root, declaration IRIs
   (including unused/undriven) and endpoint map. Preserve them exactly or fail atomically
   with typed `io-identity-loss` on missing, ambiguous, colliding or unrepresentable
   mappings; no synthetic replacement or positional remint. Never write defaults back.
   Keep catalog declarations class-local,
   empty without evidence; recount vocabulary, preserve signatures and catalog ID.
2. **Breaking facade and projection.** Replace `PointInfo` float bounds, `TrendCfg`,
   duplicate point enums and `PointDto` defaults with the typed views above. Move full
   list callers to connector iteration, binders from `input_points()` to required keys,
   schedule callers to declaration membership. Remove device argument; host filters.
   Persist all views, presence, links and ordered evidence by edition; rebuild from source,
   never infer missing flags from old rows. Migrate store queries and synthesized-key pins.
   Python/WASM expose owned tagged values, exact integers (decimal strings across JSON),
   Real bit spellings and typed errors. Update facade contracts and migration fragments
   before freeze; follow #1071's single 0.12.0 fence, revision 1 and regeneration controls.
3. **Consumers.** `points` exports listed declarations. Always show list status (off by
   default, explicitly off, or on), listed and total counts and how to inspect everything:
   `points --all` or `Engine::io()` for all three views. Distinguish enabled-but-empty
   from off; neither means the inventory is empty. `doc` shows all
   declarations, omissions, evidence and vocabulary. Binding uses every required input,
   even unlisted. Authenticate deployment separately: annotations and internal IRIs stay
   outside computation identity; boundary labels and input domains still count. Compare
   exact subject, role, type, domain, driver, policy and evidence on every load; refuse
   changed, missing, ambiguous or unverifiable intent even at equal ID. Rebind engine-local
   slots after successful reload or dirty resume, not clean resume or compatible restore alone.
   No metadata in blob or snapshot; receipts do not attest it.

**Proof required.** Hand-author expected rows, links, buckets and diagnostics for the table,
AHU-0023 and `actMin.y`'s two aliases with different trends. Compare both export/reload
routes to canonical bytes and store reconstruction; permute graph order and hash seeds.
Independently inspect each emitted graph and reload: assert the literal AHU-0023 root
above and its `.Supply_Air_Temperature_Setpoint` → `.withLow.u2` edge by full expanded
IRIs, owner and port. Mutate the root alone, then remint only that endpoint; each must
fail the identity oracle even at a byte fixpoint. Pin off/on counts and full discovery.
Exercise each cap at and over, malformed and conflicting declarations, fractional intervals,
signed zeros, i64 extremes, enum mismatch and both #1071 admission controls. Bound peak
allocation and counted work for long-path fan-out and shared drivers; intern once, avoid
pairwise scans. Failed loads must preserve prior state, inventory and slots. Test equal-ID
namespace and metadata substitutions, stale slots and wrong-driver controls. For absent,
changed and maximal descriptions on identical schedules compare IDs, blobs, snapshots,
bitwise named/slot/blob results, refusals and frame allocation counts/bytes. Trap cold
reads during ticks with a deliberately tripping control. Coordinate [library L6 #251](https://github.com/jscott3201/open-control-library/issues/251):
consumer pins producer; independently check both routes for all 650 subjects in 139 bundles.
Keep the Brick 1.5/OCO candidate and refusal oracle separate.
