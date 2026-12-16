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

## What the sources establish

Recount at [Library ebeca1a8](https://github.com/jscott3201/open-control-library/tree/ebeca1a8):
walk root `S231:hasInput` in each `graph.cxf.jsonld`, not connector fan-out or unique
names. Join faults to `points/<family>.points.json` and explicit imports only.

| Population | Input uses | Source evidence |
| --- | ---: | --- |
| 137 faults | 367 | 179 distinct dictionary rows; 182 confirmed, 162 provisional, 23 unspecified uses |
| 2 routines | 9 | Airflow setpoint 7, zone state 2; `interface.json` supplies types, not confirmed point mappings |

Fault selectors: 228 unqualified, 78 part, 5 own equipment, 7 serving equipment,
22 site, 8 space, 19 local role. Overlapping derivations: 33 named, 13 prose with
inputs, 4 prose without. These are usage counts, not successful matches.
[Ontology v0.1.0](https://github.com/jscott3201/open-control-ontology/tree/v0.1.0)
pins Brick 1.5.0 in `pins/upstream.json`; `dist/brick-extension.nt` and Library
`routines/ontology/brick-extension.nt` share SHA-256
`7a210a0df063cc3592bd677dbee8e8ba16a061a5fd23c2e2b182d798b8933ee7`.

## Proposed hand-authored fixture and expected rows

Use [AHU-0031](https://github.com/jscott3201/open-control-library/tree/ebeca1a8/faults/ahu/AHU-0031)
and `points/ahu.points.json`. Below, local IDs expand under `urn:example:`;
classes and predicates are Brick unless prefixed `oco:` (`https://w3id.org/open-control/brick#`).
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

Base case: **1 match, 3 insufficient, 0 ambiguous, 0 incompatible**;
all four inputs are required, so no executable plan.

**Routine controls at `ebeca1a8`:** nine rows, each keyed by bundle and expanded
subject, each `[]` → **insufficient: no confirmed point mapping**. Resolve types,
quantities, units and ordered enum members from each interface, retaining absence.
Reject guesses from names or types: `cooling_loop` in both bundles is `fraction`
(Real, dimensionless, `1`), and airflow `group_mode` is a six-member interface
enum carried as Integer in `graph.oce`.
Changing these expectations requires separately reviewed mappings.

## Proposed decision rules

1. Start from **every** [required frame input](io-inventory.md) (#1087), listed or
   not. Reconcile declarations separately; report non-executable uses explicitly.
   Apply [#1085 evidence](semantic-records.md) per required claim, retaining indices:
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

## Separate issues after review

* **Evidence — Library consumer.** Check in the model, scope and domain facts,
  source revisions/digests and expected rows keyed by (bundle, expanded input IRI)
  per scenario. Before running a binder, a second reviewer traces each hand-written
  decision, candidate set and reason to source rows and model edges. Independently
  enumerate keys; fail duplicates, missing, surplus, reassignment and changed results.
  Mutate edges, evidence and domains; permute triples and compare stable reports.
  Neither generator nor binder output nor [#251 annotation round trips](https://github.com/jscott3201/open-control-library/issues/251)
  supply expectations. Recount on pin changes; the consumer pins the producer.
* **Implementation — Engine.** `oce-bind` (std leverage, sole engine dependency
  `oce-api`) and `oce bind` operate offline, with hard byte, term, triple, traversal,
  assignment and report budgets; refuse excess atomically. Sort by key and candidate
  IRI. No Library dependency or tick-time annotation reads. The host owns deployment,
  conversions, derivations, sampling and quality. On every load, even at equal
  content ID, [revalidate](observation.md) exact subject and path, role, type,
  domain, targets, driver, policy, evidence and site facts. Expire engine-local
  handles on every successful reload or dirty resume, even a same-value edit.
  Clean resume and compatible restore alone preserve the incarnation.
  Replay checks supplied frames, not site selection.
