# Brick binding: one decision per input use

**Draft for review · #1092 under #1066.** [Owner ruling #1012](https://github.com/jscott3201/open-control-engine/issues/1012)
replaces the earlier host demonstration with an independent Library binding table.
The semantic and inventory facade changes gate 1.0; the binder may follow it.
Report any outstanding binding evidence explicitly at M8 exit.

**[Approved evidence and matching policy](https://github.com/jscott3201/open-control-engine/issues/1092#issuecomment-7755709262).**
Count independently verified decisions. For faults and routines separately, report
matches plus refusals by reason (ambiguous, incompatible, insufficient evidence);
totals must reconcile to **367 + 9 = 376** baseline uses. Require positive controls
for each supported case and exact refusal reasons. Blanket refusal fails. **Any
refused required input blocks an executable plan.**

Require confirmed mappings and exact expanded point classes. The
[N-B7 clarification](https://github.com/jscott3201/open-control-engine/issues/1092#issuecomment-7755755676)
allows **equipment qualifiers only** to match exactly or by bounded traversal of
explicit `rdfs:subClassOf` edges in the pinned ontology: `Zone_Damper` satisfies
`Damper`; `Supply_Fan` does not. Require explicit ownership, service, scope and
pairing. Host facts can establish relationships and derivations, never upgrade
tentative Library claims. Further relaxation requires separate review.

One was reviewed since. The class of an input that the host provides also matches
by a chain of those edges, up to `oco:SoftwareSignal` and not through
`oco:DerivedSignal` ([#1273](https://github.com/jscott3201/open-control-engine/issues/1273),
[#1300](https://github.com/jscott3201/open-control-engine/issues/1300)). A site
point's own class still matches exactly.

## What the sources establish

[Library 5ce3e70e](https://github.com/jscott3201/open-control-library/tree/5ce3e70e)
pins Engine `7be709bc` (0.12.0). The [annotation exchange](https://github.com/jscott3201/open-control-library/blob/5ce3e70e/docs/design/semantic-source-mapping.md)
covers 916 records on 650 root subjects: one `OCE-Point/1` per subject plus
266 opaque fault output descriptions. It preserves the input population at
`ebeca1a8`. It proves neither site relationships nor a single binding.

For each bundle, enumerate the root `S231:hasInput` references in `graph.cxf.jsonld`
once each, excluding mutants and child ports. Compare expanded IRIs to the `keys`
with `required: true` in `oce doc --json` for that file. The sets agree in all
139 bundles. **All 376 required inputs are unlisted** (`off-by-default` throughout).
Resolve each fault name in `points/<family>.points.json` and its direct imports
only; take namespaces and equipment from the defining dictionary.

| Population | Input uses | Source evidence |
| --- | ---: | --- |
| 137 faults | 367 | 179 distinct dictionary rows; 182 confirmed, 162 provisional, 23 unspecified uses |
| 2 routines | 9 | Airflow setpoint 7, zone state 2; `interface.json` supplies types, not confirmed point mappings |

Each fault input has one typed record. Only explicit `provisional:false` confirms
its claims. The 162 true and 23 omitted flags both project as tentative (185);
retain the distinction in the source evidence. Fault selectors: 228 unqualified,
78 part, 5 own equipment, 7 serving equipment,
22 site, 8 space, 19 local role. Overlapping derivations: 33 named, 13 prose with
inputs, 4 prose without. These are usage counts, not successful matches.

Use the [Library ontology pins](https://github.com/jscott3201/open-control-library/blob/5ce3e70e/routines/ontology/ontology-pins.json).
[Ontology v0.1.0](https://github.com/jscott3201/open-control-ontology/tree/3fcde558)
pins Brick 1.5.0 in `pins/upstream.json` (`third_party/Brick.ttl` SHA-256
`f665c93e5426a66257a8f34173ceb87a4674b9b15286e0390a5a61cfb905f8a9`);
`dist/brick-extension.nt` and Library
`routines/ontology/brick-extension.nt` share SHA-256
`7a210a0df063cc3592bd677dbee8e8ba16a061a5fd23c2e2b182d798b8933ee7`.

## Proposed hand-authored fixture and expected rows

Use [AHU-0031](https://github.com/jscott3201/open-control-library/tree/5ce3e70e/faults/ahu/AHU-0031)
and [its dictionary](https://github.com/jscott3201/open-control-library/blob/5ce3e70e/points/ahu.points.json).
In the shipped graph the Boolean fan input's `class`, `equipment`, `selector`
(`part`, `Supply_Fan`) and `sourceUnit` (`bool`) all have effective ordinal 0.
The other three inputs are Real; their claims have no effective ordinal. Pa and %
are provisional source units, not execution limits or conversions.

Below, local IDs expand under `urn:example:`; classes and predicates are Brick
(`https://brickschema.org/schema/Brick#`) unless prefixed `oco:` (`https://w3id.org/open-control/brick#`).
These are synthetic assertions, not installed wiring. Select `a` only.

* `a` (Air_Handling_Unit) hasPart `f` (Supply_Fan); `f` hasPoint `s`
  (Fan_On_Off_Status, Boolean).
* `a` hasPoint `p` (Supply_Air_Static_Pressure_Sensor, Real Pa), `t`
  (Supply_Air_Static_Pressure_Setpoint, Real Pa) and `m`
  (oco:Max_Zone_Damper_Position, Real %). Types and scales are fixture side data.

Each subject below expands as `urn:open-control-library:bundle:ahu_0031.` plus
the exact suffix. Show provisional leads `p`, `t` and `m` for review only;
they cannot establish a confirmed mapping.

| Input suffix | Candidate | Expected decision and reason |
| --- | --- | --- |
| `Fan_On_Off_Status__Supply_Fan` | `s` | Determinate: sole Boolean status on the selected unit's confirmed fan part |
| `Supply_Air_Static_Pressure_Sensor` | `p` | Insufficient: sensor mapping provisional |
| `Supply_Air_Static_Pressure_Setpoint` | `t` | Insufficient: setpoint mapping provisional |
| `Max_Zone_Damper_Position` | `m` | Insufficient: provisional; no evidence of `oco:MaximumValue` over measured `Damper_Position_Sensor` points across **all** served zones |

Independent fan-row variants: add `f` hasPoint `s2` (Fan_On_Off_Status, Boolean)
→ **ambiguous** `[s,s2]`; change only `s` to Real → **incompatible** (wrong kind); remove
the part edge → **insufficient** (ownership unproved); omit `s` entirely →
**insufficient** (no candidate). A second AHU's fan never breaks a tie.

Retype `s` as Boolean `Start_Stop_Command`, the only point on `f`. An explicit
proposal retains `[s]` for evaluation → **incompatible** (wrong point class).
Discovery by exact `Fan_On_Off_Status` class returns `[]` → **insufficient**
(no candidate). Neither accepts the command as status.

Synthetic control only: give Boolean `s` only a strict subclass of
`Fan_On_Off_Status`, with no other candidates. An explicit proposal of `s` is
**incompatible** (wrong point class); exact discovery returns `[]` →
**insufficient** (no candidate). N-B7 applies only to equipment.

Base case: **1 match, 3 insufficient, 0 ambiguous, 0 incompatible**;
all four inputs are required, so no executable plan.

**Routine controls at `5ce3e70e`:** nine rows, each keyed by bundle and expanded
subject, each `[]` → **insufficient: no confirmed point mapping**. Resolve types,
quantities, units and ordered enum members from each interface, retaining absence.
Seven Real inputs carry `name` and `sourceUnit`; `cooling` and `group_mode` carry
only `name`. None declares a point class or `provisional`.
Reject guesses from names or types: `cooling_loop` in both bundles is `fraction`
(Real, dimensionless, `1`), and airflow `group_mode` is a six-member interface
enum carried as Integer in `graph.oce`.
Changing these expectations requires separately reviewed mappings.

## Landed inputs to the proposed binder

After load, enumerate `engine.io().required_inputs()` by exact `InputDefinition.path`.
Join `roles(path)` and `declarations()` by expanded input IRI, never by position.
Use the frame admission domain, not an arbitrary fan-out target. Account separately
for non-executable declarations; a required path without matching declaration
evidence still needs a decision. `input_points()` also enumerates required keys
but omits their bounds. In the [CLI reports](../../crates/leverage/oce-cli/engineering.md),
`oce points` lists only selected declarations; `oce points --all --json` gives
declarations, connectors and keys. `oce doc --json` adds records and evidence.
None chooses a site point.

Read the loaded `Engine::semantic_interface()` and the declaration's `records`
and `projection` through `oce-api`. For each required field, `Evidence.effective`
indexes `sources`; that source's `ordinal` indexes the ordered records, including
opaque ones. Keep both indices and the expanded root, direction and subject.
Only `OCE-Point` version `1` in `application/json` contributes claims. Evaluate
`selector` and `derivation` as whole claims, not fragments to combine across records.

## Proposed decision rules

1. Apply [semantic evidence](semantic-records.md) per required claim:
   conflicting confirmations block selection (insufficient, conflict); tentative-only,
   missing or opaque evidence leaves a gap. Report tentative dissent without overriding
   confirmation. Source confirmation alone proves no site fact.
2. Check whole scenario assignments against card constraints even without `role`.
   Record each direct point's anchor (same unit, part, serving equipment, site or
   space). In HW-0003 the `Hot_Water_Pump` serves the commissioned plant loop;
   it need not serve a single boiler or be a boiler part. In SYS-0008 the exhaust status
   belongs to the exhaust fan itself; the supply fan is part of a separately
   paired AHU pressurizing the space exhausted.
   Bind the schedule to that space. Reject another AHU serving a different space;
   even the correct pairing leaves all three mappings unspecified. For local `role.binds`
   require reviewed instance pairings: AHU-0020 shares an actuator; VFD-0002 needs
   the same loop and units. Never infer from labels, `__`, physical kind or order.
3. Preserve source order, but [OCO `inputClass`](https://github.com/jscott3201/open-control-ontology/blob/v0.1.0/extensions/brick_extension_oco.ttl)
   covers the union of possible inputs, not an ordered checklist. Require host
   evidence of method, selected sources, complete population and fallback policy:
   * HP-0004 (all four provisional): for evaporation select refrigerant-specific
     suction-pressure lookup or commissioned coil-temperature proxy. Reject mixing
     or switching on missing data.
   * CHW-0003: maximum over every modulating two-way coil valve on the setpoint's
     loop. Prefer feedback; document command use where feedback is absent. Reject
     partial populations or silent substitution. Only the maximum is provisional;
     the differential pressure setpoint mapping is confirmed.
   * Verify prose obligations too: AHU-0023 pairs `SoftwareSignal__sample_ok`
     (quality and fan gate) with `SoftwareSignal__local_day` (civil calendar,
     `inputs: []`). No sensor required for the date; prose never executes.
4. Check native kind, bounds, enum identity, quantity and scale; distinguish absolute
   temperature from differences (no offset for differences). No implicit conversion.
   Empty candidate sets or unresolved required facts mean insufficient evidence.
   Incompatible requires a nonempty set with every candidate proven unsuitable.
   With complete evidence, multiple valid choices for a use across assignments are
   ambiguous, one determinate. Retain all reasons; never pick first.

## From an offline report to a live plan

An offline report records decisions, not permission to execute. Before binding,
the host [revalidates](observation.md) the current subject and path, role, type,
domain, targets, driver, policy, evidence and site facts, even at equal content ID.
The host owns deployment, conversions, derivations, sampling and quality. Replay
checks supplied frames, not site selection.

Under the [owner decision](https://github.com/jscott3201/open-control-engine/issues/1092#issuecomment-7781706676),
each live plan retains its original [FrameSlots](../complete-frame-contract.md#current-slot-indexed-execution-api)
from `Engine::frame_slots()`. Submit values in that order only through
`Engine::execute_slots`. Never refresh slots under an old plan. At submission,
`frame_preconditions` errors take precedence; on an otherwise ready engine,
foreign or superseded slots return `OcError::StalePreparedFrame` before execution.
This does not check freshness before input collection. No new facade API is needed.

Require these lifecycle controls:

* After successful reload (even identical bytes) or dirty resume (even a same-value
  edit), discard the plan, revalidate and bind anew. Test old slots and cross-engine
  use for stale refusal without execution or state advance, and test readiness
  errors first. Clean resume and compatible restore alone preserve the incarnation.
* Change evidence at equal content ID and require a fresh decision. Change site
  facts without reloading: slots cannot detect that change. The host must suspend
  use, revalidate the changed facts and rebind before resuming.

## Separate issues after review

Proposed exchange contract for the two issues: one baseline scenario per bundle
contributes to the 376-use total; keep variants and synthetic controls separate.
For each scenario supply the selected scope, explicit graph and host facts,
constraints, and any explicit proposals separately from expected results.
Compare by `(bundle, expanded input IRI)` within that scenario: require the same
candidate IRIs (distinguish review-only leads), decision, selected IRI or host
derivation if determinate, and exact reasons with supporting claim ordinals,
source references and fact identifiers. Compare plan eligibility separately.
The binder receives no expected answers.

* **Evidence — Library consumer.** Check in the model, scope and domain facts,
  source paths and content digests and expected rows keyed by (bundle, expanded
  input IRI) per scenario. A request identifies a source by path and digest
  alone, with no commit ([#1237](https://github.com/jscott3201/open-control-engine/issues/1237)).
  The [request contract](../../crates/leverage/oce-bind/README.md#write-a-request)
  has the form a host writes: the schema, the fixtures and the refusals.
  A Library author independent of the binder implementer and the
  annotation generator writes the expectations by hand. An independent reviewer
  traces each decision, candidate set and reason to source rows and model edges.
  Review and freeze the table **before binder implementation or comparison**.
  Enumerate keys independently; fail duplicates, missing or surplus rows,
  reassignment and changed results.
  Mutate edges, evidence and domains; permute triples and compare stable reports.
  Neither generator nor binder output nor [#251 annotation round trips](https://github.com/jscott3201/open-control-library/issues/251)
  supply expectations. Library pins the producer and runs the comparison;
  recount on pin changes.
* **Implementation — Engine.** `oce-bind` (std leverage, sole engine dependency
  `oce-api`) and `oce bind` operate offline, with hard byte, term, triple, traversal,
  assignment and report budgets; refuse excess atomically. Sort by key and candidate
  IRI. Prove API and CLI agreement on independent synthetic controls, including
  conflicting confirmations, tentative dissent, missing evidence and budget
  exhaustion. For a `Damper` equipment qualifier accept `Zone_Damper`, reject
  `Supply_Fan` and bound traversal of a synthetic subclass cycle with a visited
  set; a cycle alone proves no match. Distinguish a completed report with
  refusals from invalid input or exhausted limits; neither yields a plan.
  Exercise the live-plan controls above. No Library dependency or tick-time
  annotation reads.
