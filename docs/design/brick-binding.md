# Brick binding: one decision per input use

**Draft for review · #1092 under #1066.** [Owner ruling #1012](https://github.com/jscott3201/open-control-engine/issues/1012)
replaces the earlier host demonstration with an independent Library binding table.
The semantic and inventory facade changes gate 1.0; the binder may follow it.
Report any outstanding binding evidence explicitly at M8 exit.

## What the sources establish

Recount at [Library ebeca1a8](https://github.com/jscott3201/open-control-library/tree/ebeca1a8):
walk root `S231:hasInput` in each `graph.cxf.jsonld`, not connector fan-out or unique
names. Join faults to `points/<family>.points.json` and explicit imports only.

| Population | Input uses | Source evidence |
| --- | ---: | --- |
| 137 faults | 367 | 179 distinct dictionary rows; 182 confirmed, 162 provisional, 23 unspecified uses |
| 2 routines | 9 | Airflow setpoint 7, zone state 2. Resolve `interface.json` types separately: e.g. `heating_loop` is Real, unit `1`, not a verified point class. |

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
the exact suffix. Candidate IDs remain visible even when selection is refused.

| Input suffix | Candidate | Expected decision and reason |
| --- | --- | --- |
| `Fan_On_Off_Status__Supply_Fan` | `s` | Determinate: sole Boolean status on the selected unit's confirmed fan part |
| `Supply_Air_Static_Pressure_Sensor` | `p` | Insufficient: sensor mapping provisional |
| `Supply_Air_Static_Pressure_Setpoint` | `t` | Insufficient: setpoint mapping provisional |
| `Max_Zone_Damper_Position` | `m` | Insufficient: provisional; no evidence of `oco:MaximumValue` over measured `Damper_Position_Sensor` points across **all** served zones |

Independent fan-row variants: add another Boolean status `s2` to `f` → **ambiguous**
`[s,s2]`; change only `s` to Real → **incompatible** (Boolean required); remove
the part edge → **insufficient** (ownership unproved). A second AHU's fan never
breaks a tie. The base case yields no complete plan.

## Proposed decision rules

1. Start from **every** [required frame input](io-inventory.md) (#1087), listed or
   not. Reconcile declarations separately; report non-executable uses explicitly.
   Apply [#1085 evidence](semantic-records.md) per required claim, retaining indices:
   conflicting confirmations block selection (insufficient, conflict); tentative-only,
   missing or opaque evidence leaves a gap. Report tentative dissent without overriding
   confirmation. Source confirmation alone proves no site fact.
2. Require exact expanded classes and explicit links initially. For direct points
   require the selected unit itself (including own equipment), a linked part, or
   equipment explicitly feeding the subject as specified. Require explicit site or
   space membership instead for scoped points. Missing links are unknown. Never infer
   from labels, `__`, physical kind or list order. Require reviewed instance pairings
   for local `role.binds` prose: AHU-0020 shares an actuator; VFD-0002 needs the
   same loop and units, not just the same owner.
3. Require host evidence for function, ordered inputs and population or for the
   stated prose computation. AHU-0023 pairs `SoftwareSignal__sample_ok` (quality
   and fan gate) with `SoftwareSignal__local_day` (civil calendar, `inputs: []`).
   Neither prose nor a class authorizes execution. Check native kind, bounds, enum
   identity, quantity and scale; distinguish absolute temperature from differences
   (no offset for differences). No implicit conversion. Unknown required facts
   block selection; proven domain mismatches reject candidates. With complete
   evidence, all candidates rejected means incompatible, multiple valid assignments
   ambiguous, exactly one determinate. Retain all reasons; never pick first.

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
  conversions, derivations, sampling and quality. [Revalidate](observation.md) paths,
  targets, domains, records and site facts even at equal content ID; expire local
  handles on successful reload. Replay checks supplied frames, not site selection.

**Owner review:** accept reasoned refusals as coverage, reported separately from
matches? Approve explicit facts only initially, and require separate review before
site attestations can resolve tentative mappings or inferred class/relationship paths?
