# Relations between two ports of one composite

**Design note for issue #862, written before the code.** The owner ruled on 2026-12-01: refuse in
M3, before `v0.6.0`, the relation between two ports of one nested composite whose reading is
ambiguous, or whose interior reading leaves the wrong side undriven, with a typed error and a
documented limit; reading exterior feedback correctly waits for composite lowering (M7). This
note enumerates every such relation, says which ones flat CXF determines, and states the rule
the implementation builds. The [CXF composite subset](../cxf-composite-subset.md#rule-6--boundary-elision-rejects-generic-diagnostics)
and [host responsibilities](../host-responsibilities.md) carry the rule as shipped.

## The problem

A nested composite `sub` has boundary ports, its inputs `sub.u` and outputs `sub.y`. Rule 6 of
the composite subset erases them and re-anchors their connections on the connectors behind them,
so the importer has to know which way each connection runs. It reads that from the port's role
and the side of the composite the peer sits on: an input drives its composite's interior and is
driven from outside, and an output is the mirror. A connection between two ports **of the same
composite** has both ends on the composite itself, and the importer counts the composite as its
own interior. So it reads every such connection as **interior**, the pass-through
`connect(u, y)` written inside `sub`, with `sub.u` driving `sub.y`.

The same two IRIs also spell **exterior feedback**, `connect(sub.y, sub.u)` written in the
composite's parent, where `sub.y` drives `sub.u`. CXF writes both as one `S231:isConnectedTo`
between `…sub.u` and `…sub.y`. Read as interior, a feedback loop loses its driver. In probe F1
(the review of GitHub #860), every node is active:

- `sub.src.y → sub.yd` drives an output from inside;
- `sub.u → sub.y → y` passes the input to the root output;
- `sub.yd → sub.u` is the exterior feedback.

The document loads with `y` undriven and only the `undriven-boundary-output` warning. With
`sub.yd` disabled (probe Q14), the nested-input rule of issue #855 misses it for the same reason:
the disabled `sub.yd` is read as a port `sub.u` drives, not as the dropped driver of `sub.u`.

## What the specifications say

- **CDL** ([OBC specification](https://obc.lbl.gov/specification/cdl.html)), the informal text
  of ANSI/ASHRAE 231-2026:
  - §7.10: "Connections connect input to output connector". "The order of the connections and
    the order of the arguments in the `connect` statement does not matter." "Only connectors that
    carry the same data type … can be connected."
  - §7.2, §7.10 and §7.16 item 3: "Every input connector shall be connected to exactly one output
    connector."
  - §7.12: inside a composite block, connections are instantiated to connect the input and
    output connectors of the composite block.
  - §7.16: an algebraic loop is not allowed; a loop through a block whose output does not depend
    directly on its input is.
  - The text states no rule about where a connection to a composite's connector is written, and
    none about a composite's input connected to its own output.

  Both readings are therefore legal CDL in their own setting. The pass-through is allowed by §7.12,
  and the feedback by §7.10 as long as no algebraic loop forms. The argument order of `connect`
  carries no direction (§7.10).
- **CXF** §8 (OBC §8.2) lets either end of a connection carry `S231:isConnectedTo`. It does not
  say in which composite a connection sits. A flat CXF document has no scope for a connection
  other than the IRIs of its two ends.
- **modelica-json**, the upstream translator, writes `connect(a, b)` as `a isConnectedTo b`, in
  argument order. The two interior pass-throughs in the vendored sources show it:
  `connect(u1SupFan, y1RetFan)` in `ReturnFanAirflowTracking.mo` and
  `ReturnFanDirectPressure.mo` arrive as `…u1SupFan isConnectedTo …y1RetFan`. The 1,843 `connect`
  statements of the vendored `.mo` files hold no exterior feedback between two ports of one
  instance. The vendored translations are class-level, one class a document, so they show what
  a parent class's translation would hold for one: `sub.yd isConnectedTo sub.u` in the parent,
  next to `u isConnectedTo y` in `sub`'s own translation. Once the two are flattened into one
  instance document, both are a relation between `…sub.u` and `…sub.y`. We could not determine
  how an instance-level flattening of modelica-json output would mark the difference, because no
  such document is tracked. Since the argument order of `connect` is free, the authored direction
  could not decide it either.

## Every relation between two ports of one composite

Write `C` for an active nested composite (not the root), `u`, `u2` for its inputs and `y`, `y2` for
its outputs. "Other drivers" are the drivers of a port other than the relation itself:

- `I(y)`, the ends that drive `y` from inside `C`. It is **live** when they are active, and
  **dropped** when they are an inactive end or a pruned node listing `y` as its own output.
- `E(u)`, the active ends that drive `u` from outside `C`.

The authored direction (`u → y` or `y → u`) never changes the reading, so each row holds for both
spellings.

| Relation | Other drivers | Interior reading | Exterior reading | Flat CXF determines it? | Today | Rule |
| --- | --- | --- | --- | --- | --- | --- |
| `u` with itself | — | — | — | contradictory either way | refused: `direction-mismatch` (contradictory), or the boundary walk's cycle (`unresolved-reference`) when `u` is driven from outside | unchanged |
| `u`–`u2` | any | two inputs driving `C`'s interior: illegal | both fed by one outside driver: legal | no, only the exterior reading is legal | refused, `direction-mismatch` (contradictory) | unchanged; the exterior reading waits for M7 |
| `y`–`y2` | any | `y2` follows `y` inside `C`: legal | two outputs driving one net: illegal | no, only the interior reading is legal | refused, `direction-mismatch` (contradictory) | unchanged; the interior reading waits for M7 |
| `u`–`y`, `u` inactive | any | removed with `u` | removed with `u` | yes: both readings give the same model; today's findings are the safe set (a dropped interior driver of `y`) | as #849 | unchanged |
| `u`–`y`, both active | `I(y)` empty | `y ← u` | `y` undriven inside `C`, so `u ← y` gives `u` nothing | **yes, interior**: `y`'s only possible driver is `u` | interior | **loads as today** |
| `u`–`y`, both active | `I(y)` dropped only, `E(u)` live | `y ← u`, with complementary guards | `u` driven twice | **yes, interior** | interior | **loads as today** |
| `u`–`y`, both active | `I(y)` dropped only, `E(u)` empty | `y ← u ←` nothing | `y`'s drivers all dropped, so #849 refuses `y` | no: the readings differ in whether `y` is refused | loads, `undriven-boundary-output` on the root output it feeds | **refused** |
| `u`–`y`, both active | `I(y)` live, `E(u)` empty | `y` driven twice | feedback `u ← y`: legal (F1) | no, only the exterior reading is legal | loads, the root output undriven and only warned (F1); a block input `u` feeds is refused by single assignment | **refused** |
| `u`–`y`, both active | `I(y)` live, `E(u)` live | `y` driven twice | `u` driven twice | illegal either way | loads with no diagnostic, `y`'s inside driver silently lost, unless a reader of `y` is refused for two drivers | **refused** |
| `u`–`y`, `y` inactive | `I(y)` empty | removed with `y` | removed with `y` | yes: an output with no interior driver cannot have been the feedback's driver | as #855 | **loads as today** |
| `u`–`y`, `y` inactive | `I(y)` non-empty, `E(u)` live | removed | removed, `u` keeps its live driver | yes: both give the same model and findings | loads | **loads as today** |
| `u`–`y`, `y` inactive | `I(y)` non-empty (its inside drivers active, or disabled with it, or a pruned lister), `E(u)` empty | removed; `u` never had a driver | the dropped driver of `u`, so #855 refuses `u` (Q14) | no: the readings differ in whether `u` is refused | loads, the root output undriven and only warned (Q14) | **refused** |
| `u`–`y`, `y` inactive | a disabled driver, disabled reader or pruned lister of `y` whose side cannot be derived (listed by two composites, or past the walk's bound), or a disabled port related to `y` that two pruned nodes claim | — | — | no: whether it is in `I(y)` cannot be told | loads, with only the warnings the missing wiring leaves (issues #866 and #907) | **refused**, `malformed-document` on `y`, as any such `y` is, related to `u` or not |

The root has no exterior, so a relation between two of the root's own ports is always the
pass-through it reads today. It is outside this rule.

## The rule

A relation between an active input `u` and an output `y` of one active nested composite, active or
disabled, authored on either end, is accepted, read as the interior pass-through as today, when:

- **nothing else drives `y` from inside the composite**, live or dropped (a disabled end, active
  or disabled with `y`, that drives it from inside, or a pruned node inside listing `y` as its
  own output, counts as a dropped driver); or
- **`u` has a live driver outside the composite and nothing else drives `y` live from inside**
  (every other interior driver of `y` is dropped).

Otherwise it is refused. The refusal is `direction-mismatch`, with subject `u`, once per input:

> connection between an input and an output of one nested composite cannot be read: it is a
> pass-through inside the composite or feedback outside it, and the composite's other
> connections do not decide which

It is the code the importer already gives a boundary relation whose direction cannot be derived,
and it names the port whose driver is in question. Everything else the document holds is still
reported beside it. That includes issue #855's `inactive-conditional-node` on the same `u` when
`u`'s only outside driver is disabled: that refusal is true under the pass-through reading, the
reading in question, and the document is refused either way, so both are kept rather than one
suppressed by the other. A relation with an inactive input, a relation between two inputs or two
outputs, and a port related to itself keep today's outcome (the table's first three rows).

**A side the walk cannot derive** (issues #866 and #907; owner rulings of 2026-12-03 and
2026-12-04). Whether a **disabled** output's other ends count toward `I(y)` depends on which side
of `C` they sit. A disabled driver, or a pruned node listing `y` as its own output, whose side the
walk through pruned containers cannot derive (a node more than one composite lists, one past the
walk's bound of 65 hops, or a port two or more distinct pruned nodes claim, two of which do not
nest in one another, which has no one owner to start the walk from) can be counted neither way,
so the rule cannot read a relation of `y`. The owner ruled one rule, with no exception, for every
nested boundary port, active or disabled, input or output: issue #855's, under which an active
nested port related to, or listed by, an inactive node whose side cannot be derived is refused
whatever else drives it (probe Q18f), and so is one that only feeds such a node (probe P6). A
disabled boundary port of an active nested composite, output or input, is held to the same rule,
whatever it is related to and whatever else drives it: a disabled node related to it, driver or
reader, or a pruned node listing it as its own output, whose side cannot be derived refuses it as
`malformed-document`, the port as subject, in the words an active nested port gets in the same case:

> composite/nesting-too-deep: the side of an inactive conditional node connected to, or listing,
> this nested composite port cannot be derived: its containsBlock containment is a cycle or nests
> deeper than the supported depth (64)

> composite/shared-inactive-instance: the side of an inactive conditional node connected to, or
> listing, this nested composite port cannot be derived: more than one composite lists it, or a
> disabled composite it sits in, in containsBlock

> composite/shared-inactive-port: the side of an inactive conditional port connected to this
> nested composite port cannot be derived: more than one inactive node lists it in hasInput or
> hasOutput

The last tag is a sibling of `composite/shared-inactive-instance`, which names a node listed twice
in `containsBlock`; a port listed twice in `hasInput` or `hasOutput` is a different defect. Where
the shared port's claims also disagree on its direction and its relation's other end is active,
issue #849 refuses the port itself as `direction-mismatch`, and nothing is added. Claimants each
of which contains the next are no shared port: the innermost owns it (owner ruling of
2026-12-04). Siblings, two claimants that share a pruned parent but nest in neither direction,
stay shared even where that parent lists the port too. A port that has no side for more than one
reason refuses the nested port once for each, whatever the order of its claimants in `@graph`:
each claimant's walk is taken, none stopping at the first reason found. Only an end's side is read
here, so an end its one pruned owner declares both ways is walked from that owner. If it is inside
the composite and `y` is disabled, its missing direction refuses the interior end as
`malformed-document` only if at least one active input paired with `y` has no live outside
driver and `y` has no other known interior driver apart from that input (issue #912). Counting
the end as a dropped driver rather than a reader then changes the decision. Otherwise the pair
keeps its ordinary outcome, including `direction-mismatch` on an already refused input.
Independently, if two active nodes claim an inactive
port connected to a nested port, the claimed port is malformed. For an underivable side, `y` is
refused related to an active `u`, to a disabled input, or to no input of `C` at all, beside a live
driver of `u` outside `C`, and when it only feeds such a node. Issue #855's dropped-driver pass
refuses it, as it refuses an active nested port; this rule counts such an end neither way, and the
refusal stands beside whatever this rule finds. An active end related to `y` sits in active
containment, whose side is always derived, so only a relation whose ends are both disabled can meet
the case. Within the bound, and for a node one composite lists, nothing changes: a driver counts as
a dropped one, as in the table, and a reader is not counted. A disabled nested **input** is refused
the same way (issue #907): a relation with it is removed under either reading, so this rule does not
read it, but its neighbours' sides are held to the one rule as every other nested port's are.

The rule is the narrowest that removes every silent miswiring. It refuses exactly the rows where
the two readings give different models or different refusals, and where the interior reading is
not the only consistent one. Every row it accepts either has one consistent reading, the interior
one, or gives the same model and the same findings under both.

**Corpus.** The 265 tracked CXF documents hold 23 relations between two ports of one composite.
All 23 are on the root: pass-throughs, 2 of them in vendored modelica-json translations. No
tracked document holds one on a nested composite, and the 139 `open-control-library` documents
hold none at all. So no tracked or library document can change outcome, and every tracked
pass-through still loads. One test document moved: `resolve_pass_through.rs` pinned an unread
nested pass-through `sub.u → sub.y` that it built from the tracked `nested_composite.jsonld` while
keeping that fixture's `sub.gain.y → sub.y`. Read either way, that drives a port twice (`sub.y`
inside, or `sub.u` from outside), and the rule refuses it. The test now removes the second driver
and still pins what it was written for: both spellings load the same graph, with only the unread
root input reported. The refusal of a disabled output whose side cannot be derived needs no
relation, only a conditional output of a nested composite, and none of the 265 tracked or 139
library documents holds one (29 tracked documents nest a composite; no library document does), so
it changes no outcome either.

**Cost.** One pass over the authored relations, each distinct relation classified once (the
canonical orientation and the dropped-driver classification the importer already runs), and
only when an end is a nested boundary port, so a flat document builds no per-relation set. Each
nested port keeps at most two distinct live drivers, two distinct dropped ones and a flag for a
pruned lister, so a port driven by 65,535 relations, or by one long IRI authored 65,535 times,
costs one entry. One bounded walk for each pruned lister of a nested output. Then one check for
each relation between two ports of one composite, and one refusal for each input, whose subject
is one copy of its `@id`. The side of a disabled output's other ends is read in the dropped-driver
pass: one bounded walk for each distinct relation between two disabled ends, and for each pruned
lister of a disabled nested output, however many there are; one refusal for each disabled output
and kind of side that cannot be derived.

## The M7 path

The enumeration shows that flat CXF **can** tell one refused case apart: `I(y)` live and `E(u)`
empty (F1) has only one consistent reading, exterior feedback, as long as `y`'s inside driver
does not depend directly on `u`: if it does, the feedback closes an algebraic loop, which CDL
§7.16 forbids, and neither reading is legal. The importer could re-orient that
relation as `y → u` from the other drivers alone. That would be cheap here, but it changes the
canonical orientation, every check built on it, and the model a document loads. The owner ruled
to refuse in M3, so this note does not build it. Composite lowering (M7) gives a connection the
scope it was written in, and should read both readings correctly together with the input–input
and output–output shapes.

## Rejected alternatives

- **Refuse every relation between two ports of one nested composite.** It is simpler, but it
  refuses legitimate interior pass-throughs (rows "loads as today"), which every nested
  pass-through test exercises, and a document an emitter writes with a nested pass-through.
- **Read the authored direction** (`y → u` as feedback). `connect` has no argument order
  (§7.10), and modelica-json follows the author's order.
- **A structural rule that ignores which nodes are disabled** (refuse when `y` has any other
  interior driver). It refuses the complementary-guard pass-through
  `if have_u then y = u else y = src`, which both readings load the same way.
