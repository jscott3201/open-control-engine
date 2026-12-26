# The CXF composite-subset import contract

This is the canonical statement of which nested-composite CXF shapes the Open Control Engine
import accepts and rejects. It is written for the author of an external CXF-emitting tool who has
never read the engine source. The behavior described here is what `oce_cxf::import_cxf` — and
therefore `Engine::load_cxf` in the `oce-api` facade — enforces; every rule
is pinned by tests against the checked-in conformance corpus (see
[Testing your emitter](#testing-your-emitter)).

Scope: this contract covers the composite subset of CXF lowering — how `S231:containsBlock` hierarchies
flatten, which hierarchy shapes reject, and the document-wide rejection of active array-valued
connector and block-instance nodes. Other leaf-block semantics, connector typing, and
post-lowering validation (unit checks, single-assignment) have their own diagnostics and are out
of scope here.

Resource bounds are part of this engine's accepted subset, not CDL semantics. `containsBlock`
nesting is limited to 64. Boundary lowering is iterative and permits at most 64 non-top boundary
hops per path, 65,536 target examinations, and 8 MiB of aggregate target-IRI bytes across boundary
walks in the document. Exceeding a boundary limit returns `MalformedDocument` without constructing
a partial flat graph. Ordinary direct leaf wiring does not consume the boundary-work budgets.
Connection collection after lowering interns each distinct endpoint IRI once, so a long re-anchored
source shared by a whole fan-out (including a derivation-skipped synthesized source, whose bytes no
budget charges) costs time linear in the edge list rather than fan-out × IRI length (issue #479).
Lowering itself does the same: it interns each distinct endpoint IRI once per document and shares
one allocation per lowered IRI, so a long *authored* source wired to many targets also costs time
and memory linear in the document (under 0.1 s of release CPU at 1 MiB × 65,535, where it took more
than three minutes before; issue #480).
Every composite and leaf is lowered at most once (`shared-instance` refuses a second reach), each
composite's grounded declarations are shared by reference with its children rather than copied
per leaf, and all preserved array parameters of one document share a 1,048,576-element budget,
a 64 MiB budget of element paths, and a 65,536-element budget with 8 MiB of paths for the
elements the document mints rather than writes out (broadcasts, array expressions of any kind,
brace literals included, and further listings of an array node; `resource-limit-exceeded`), so
lowering work and inherited-scope memory grow linearly with the document (issues #365, #710 and
#756).

## How rejections are reported

Every rejection is a diagnostic with three parts:

- a **DiagCode** (a stable kebab-case code string, e.g. `malformed-document`),
- an optional **subject** (the `@id` of the offending node, where one exists),
- a **message**.

Before escaping, the reader limits subjects and identifiers (including class paths, qualified
enum references and instance or parameter names) to 512 bytes, and literals, labels, literal units and
unqualified member text to 64. It includes `…` within that limit only when it truncates, then
escapes CXF invisible characters. Use the displayed subject to locate candidates in the
source; different complete identities can have the same displayed subject.

The *rejecting* rules below — except Rule 6, whose rejections are generic diagnostics with no
tag — are contract rules: their messages begin with a
stable machine-readable tag of the form `composite/<rule-id>: ` (note the single trailing space
after the colon). Match rejections with `message.starts_with("composite/<rule-id>: ")`; the rest
of the message is human prose and may change. The tag-to-code mapping is published twice — in the
[rule catalog](#rule-catalog) table below and as the machine-readable artifact
`tools/reference-catalog/oce-cxf.composite-rules.json` — and a drift-guard test holds this
document, the artifact, and the emitting code to the same catalog identities.

Rules 1 and 3 are *non-rejecting* classification and ordering rules. They carry
**no DiagCode, no message tag, and no catalog entry** — there is nothing to match, because they
never fail. They are stated here because an emitter that misunderstands them produces a model
that imports cleanly but means something else.

JSON-LD fragments below are illustrative: they elide `@context`, connector nodes, and unrelated
keys. Complete importable documents live in the conformance corpus.

## Active nodes

Source profiles may mark components and connectors conditional
(`S231:isConditionalComponent: true` plus an `S231:conditionalExpression` guard). At load time
the guard is evaluated against the owning composite's own grounded parameters and constants; a
false guard makes the node — and, recursively, its inputs, outputs, parameters, constants, and
contained blocks — **inactive**. Everything else is active.

CDL §7.7.4 removes an instance with an `if` clause and leaves the form of its condition to
Modelica, a Boolean scalar parameter expression. CDL §7.7.1 limits parameter expressions: for
Booleans `and`, `or`, `not` and `fill(..)`; for Reals and Integers the basic arithmetic, the
relations `> >= < <= == <>` and the functions of Table 7.2, whose array functions take CDL's
arrays (`{…}`, ranges, iterators). The published text prints the arithmetic as `+, -, *, -`; the
specification's source lists `/` last, and the engine reads division as intended. A guard is
parsed and evaluated by the parameter evaluator every binding uses (issue #1156), so it may be any
such expression, and is decided when it evaluates to a Boolean.

That evaluator reads exactly two forms the §7.7.1 text does not list, so a guard does too:

- `==` and `<>` between two values of one enumeration type, written either way round, which the
  guards of the reference G36 library use;
- the bare names `pi`, `eps`, `small` and `inf`, which today hide a parameter of the same name
  (issue #1184).

`==` and `<>` otherwise compare two Integers and nothing else (issue #1186). Between values of
two different enumeration types they are refused, as Modelica types them (issue #1192; the
evaluator answered `false` there before, and only a guard refused it). With a Boolean, a
String or a Real on either side they are refused by the evaluator, in a parameter binding and in
a guard alike: §7.7.1 gives a Boolean parameter `and`, `or`, `not` and `fill(..)` only, and
Modelica, whose expressions CDL limits, forbids `==` and `<>` on Reals outside a function. The
rule reads the kind of each operand's value when it is evaluated, never its spelling: a mixed
Integer and Real pair is a Real comparison, and so is `n / 2 == 1`, because `/` yields a Real.
Every ordering (`> >= < <=`) is unchanged. Write a Boolean equality `a == b` as
`(a and b) or (not a and not b)`, and a Real equality `x == v` as two orderings
(`x >= v and x <= v`, which decides the same) or against a tolerance (`abs(x - v) <= tol`, which
is a different test). `div(n, 2) == 1` is no substitute for `n / 2 == 1`: it holds for `n = 3`;
write `n == 2`, or `n / 2 >= 1 and n / 2 <= 1`. A corpus check before the change found no fixture,
vendored translation or Library document using a refused form.

The evaluator's bounds hold: the source is charged to the document work budget per byte before it
is read, the parse refuses an expression nested past the parser's depth limit (31 levels of
parentheses) or of more than 4,096 nodes, and evaluation draws on the same budget. The C-style `!`
and `!=` are read as `not` and `<>` outside string literals. A guard is refused, never decided:

- as `conditional-guard-unsupported` when it does not parse (an `if` expression, a function
  outside Table 7.2), evaluates to anything but a Boolean scalar, or fails to evaluate, which
  includes `==` or `<>` on a Boolean, String or Real operand or between two enumeration types
  (the message names the operator and both operand kinds or types);
- as `conditional-guard-unknown-parameter` for each occurrence of a bare name the owner's scope
  does not ground: a connector, `time` or an undeclared name is an unknown parameter, and a
  parameter the owner declares but holds no scalar value for at load (an array, one with no
  value, one that did not ground) is named as that. A guard reads no class default: a member a
  leaf leaves to its class default, or a class parameter the document never lists, is an unknown
  parameter;
- for a dotted name, which is read as an enumeration literal: `unknown-enum-literal` or
  `unknown-enum-type` as for a parameter value, and `conditional-guard-unsupported`, naming it, for
  any other dotted name, such as another block's connector or parameter (`blk.y`, `blk.k`).

A refused guard leaves the node active, and the document is refused.

Rules 3, 4, 5, and 7 do not traverse inactive child components, so their whole subtree drops out
of the leaf order. During lowering, an active composite's own scope excludes parameter or constant
declarations marked inactive — an inactive array-valued declaration does **not** reject. Leaf
parameter binding is different: an active leaf grounds its ordinary `S231:hasParameter` and
`S231:hasConstant` declarations, and its node-bearing classified `S231:hasInstance` parameter
members, without filtering activity. Banned Modelica keys or `S231:isReplaceable` on an inactive
node are tolerated. Root classification (rule 2) does not consult activity.
Connections follow CDL §7.7.4 ("Removing these instances also removes their connections between
inputs and outputs"; MLS §4.4.5 says the same of a disabled conditional component): an
`S231:isConnectedTo` edge whose source or target is inactive is dropped at import, and the checks
Modelica still applies stay (owner ruling of 2026-12-01, issue #837, reversing the refusal
recorded with #299). modelica-json translations keep such edges on specialized-away children,
`TrimAndRespond`'s `uHol` under `if have_hol` among them.

- **The active end resolves** as an end of a surviving edge must: a connector, a declared root
  port, or a boundary port of a nested composite. Anything else is `unresolved-reference`, once
  per endpoint; inactivity never masks a dangling reference.
- **Direction and type agree** where both ends have them. An inactive port takes the direction the
  pruned node that lists it declares (`hasInput` is an input, `hasOutput` an output, a pruned
  `hasInstance` member its class's port), or the root's for one of the root's own conditional
  ports, and the type its own node declares. Two outputs or two inputs are `direction-mismatch`
  and two types `type-mismatch`, naming the active end, once per pair of ends. A port those
  declarations give two directions (one pruned node lists it as an input and another, or the
  same one, as an output) has none to compare, so a connection to it would load whatever it
  joins: it is refused as `direction-mismatch`, the port as subject, once, wherever a connection
  with one active end names it (issue #849). A relation at a nested composite's boundary, which
  Rule 6 erases or re-anchors, is oriented from the containment index, pruned nodes included,
  whichever end authors it: one whose inactive end drives the nested port (a disabled interior
  driver of a nested output, a disabled output outside a nested input) is anchored on that end,
  so the boundary walk never carries the port's live driver onto it, and is checked for its
  types as authored. One whose ends both drive or are both driven is refused the deferred way of
  [Rule 6](#rule-6--boundary-elision-rejects-generic-diagnostics), without a subject.
- **What the edge fed is decided without it.** An input it drove is held to single assignment
  like any other: an input driven by one active and one disabled source (complementary guards)
  loads with the active one, and one left with no driver is refused. A declared root output
  whose every connection was dropped is refused with `inactive-conditional-node`, the output as
  subject, because §7.7.4 assumes the block upstream of an output is present; one surviving
  driver is enough, and an output no connection names at all still only warns
  `undriven-boundary-output`. The same holds one level down, at any depth, on both sides of a
  nested composite's boundary, by Modelica's balanced-model rule, which holds a component's
  outputs to an equation inside it and its inputs to a connection outside it. An active output of
  a nested composite that had an interior driver, all of whose interior drivers were dropped
  (issue #849), and an active input of one that had a driver outside it, all of whose drivers
  there were dropped (issue #855), are refused with `inactive-conditional-node`, the nested port
  as subject, whether or not anything reads them: `sub.dis.y → sub.y → y` and
  `dis.y → sub.u → sub.y → y` with `dis` disabled, two levels deep, a disabled root input or a
  disabled output of another nested composite as the only driver, and a composite that lists a
  disabled node's port as its own (its child's as an output, its sibling's as an input). A driver
  counts only on the side the port is driven from: a disabled output inside `sub` wired to
  `sub.u` faces the side `sub.u` drives and is no driver of it, so it is refused for its
  directions instead. One live driver is enough, and a nested port that never had one is not
  refused: the root output it feeds warns as before, and a block input it feeds is refused by
  single assignment. A port that drives another counts as a live driver of it, so a chain (a
  nested output whose only driver was dropped, feeding `sub.u`) is refused once, where the driver
  was dropped. The outputs and inputs a refused port fed keep their own findings beside the
  refusal. A root input read only by inactive nodes counts as unread and warns
  `unused-boundary-input`.
- **A pruned node removes only what it owns.** A boundary port an active composite declares is
  inactive only through a false guard of its own, so a disabled block that lists the root's `y` in
  its own `hasOutput` does not make `y`, or the connection driving it, vanish.

The containment walk that tells a pruned node's side of a nested boundary takes at most 65 parent
hops, one more than the composite nesting depth of 64. An inactive end related to an active
nested port, or a pruned node listing one as its own output, whose side that walk cannot reach is
neither a driver to count nor an end whose direction can be checked: the port is refused as
`malformed-document` "composite/nesting-too-deep: the side of an inactive conditional node
connected to, or listing, this nested composite port cannot be derived: its containsBlock
containment is a cycle or nests deeper than the supported depth (64)", the port as subject,
whatever else drives it (issue #855). Only a connection across pruned composites, which the
nesting bound does not count, makes one: a disabled block at the bottom of 65 pruned composites
inside the port's composite, or of 64 under the root for a port it drives from outside (the walk
follows that one to the top), or inside pruned composites that list one another or themselves,
which the walk follows round until its bound. A deep pruned chain that no connection crosses, or
one wired only to flat ports, is dropped as before.

The walk cannot tell the side of a pruned node that more than one composite lists in
`containsBlock` either, nor of one inside a pruned composite listed so. An active node listed
twice is refused as `shared-instance` where the containment walk reaches it again, but that walk
does not enter pruned nodes. Such a node connected to an active nested port, or listing one as
its own output, is refused the same way at the nested boundary (owner ruling of 2026-12-01,
issue #855): `malformed-document` "composite/shared-inactive-instance: the side of an inactive
conditional node connected to, or listing, this nested composite port cannot be derived: more
than one composite lists it, or a disabled composite it sits in, in containsBlock", the port as
subject, whatever else drives it. A disabled composite's listing counts as an active one's does.
Only there: a pruned node listed twice that meets no nested port is dropped with its edges as
before (GitHub #194), so one wired to a block input leaves it to single assignment and one wired
to a root output leaves it to the root rule.

The walk starts from the one pruned node that claims an inactive port, so it cannot tell the side
of a port that two or more distinct pruned nodes list in `hasInput` or `hasOutput`, two of which
do not nest in one another, and no active node does. Claimants each of which contains the next (a
pruned composite listing its pruned child's port as its own output, as an active one may) sit on
one side of every active composite, so such a port is read from its innermost claimant, as one
claimant's port is (owner ruling of 2026-12-04). Siblings, two claimants that share a pruned
parent but nest in neither direction, stay shared even where that parent lists the port too.
Otherwise each claimant's walk is taken, whatever the claimants' order in `@graph`, and the nested
port is refused once for each reason found, under that reason's tag: two claimants that do not nest
(below), or a claimant whose walk passes its bound or meets a node two composites list (above). A
shared port connected to a nested port, active or disabled, refuses that
port the same way (owner ruling of 2026-12-04, issue #907): `malformed-document`
"composite/shared-inactive-port: the side of an inactive conditional port connected to this
nested composite port cannot be derived: more than one inactive node lists it in hasInput or
hasOutput", the nested port as subject, whatever else drives it. The tag is a sibling of
`composite/shared-inactive-instance`, which names a node listed twice in `containsBlock`, not a
port. Before, the port was skipped, and a document every reading refuses (`d1.y` of a disabled
`sub.d1`, also listed by a disabled `d2` at the root, driving `sub.yd`) loaded with only the
warnings its missing wiring left. Where the claims also disagree on the port's direction and the
relation's other end is active, the port itself is refused as `direction-mismatch` (issue #849)
and nothing is added for the nested port. A port shared by pruned nodes that meets no nested port
keeps its outcome. If distinct active nodes claim an inactive port connected to a nested boundary
port, the importer refuses the claimed port as `malformed-document`, "connector referenced by multiple
instance ports", as for an active connector. The same refusal applies when one active non-root
node lists the port as both input and output. If the inactive port is itself a nested boundary
port, a connection to a leaf also exposes either conflict, even when the root lists that same
port in the same direction. A root that lists an inactive port as both input and output gets
one `direction-mismatch` on the port if **any** peer is active, even if another node claims it
or another peer is disabled. If its only peer is a disabled nested port, the dual declaration
instead gets the `malformed-document` above. The importer reports a claim conflict once per
port, regardless of the number of claimants or connections. With one active claimant declaring
one direction the dropped-driver rule still applies.
If a disabled output is related to an active input of its own composite, an
interior port that its pruned owner declares both ways cannot be counted as a driver or a reader.
If counting it as a dropped driver would change the decision for that input, the importer
refuses the interior port as `malformed-document`, "inactive conditional port is
declared both an input and an output, so a connection to it has no direction" (issue #912).
A live outside driver of the input settles the reading either way. If another known interior
driver already requires refusal, the input keeps `direction-mismatch`. Both `malformed-document`
messages are untagged. The three containment tags are written into the message, as
the containment walk's own `composite/nesting-too-deep` is, and none is a rule of the catalog below.

These refusals reach a **disabled** boundary port of a nested composite too, input or output:
one rule holds for every nested boundary port, active or disabled, with no exception (owner
rulings of 2026-12-03 and 2026-12-04, issues #866 and #907). A disabled node connected to the
disabled port, driving it or reading it, or a pruned node listing it as its own output, whose
side the walk cannot tell refuses the port with the same code and words, the port as subject,
whatever it is related to and whatever else drives it. Only the side is read, so a neighbour
its one pruned owner declares both an input and an output is walked from that owner too. A
disabled output's drivers inside its
composite decide how a relation with an input of the same composite reads
([Rule 6](#rule-6--boundary-elision-rejects-generic-diagnostics)), and such a node can be counted
neither inside nor outside. Before, it was not counted, and the document loaded with only the
warnings its missing wiring left; a disabled input was not held to the rule until issue #907.

The [conditional wiring fixtures](../crates/oce-cxf/tests/fixtures/composite_contract/README.md)
exercise these rules with flat declarations. `conditional_leaf_target` and `conditional_root_target`
each have two unconditional drivers: the `accepted/` binding removes their target; changing only
the guard parameter to true (`rejected/`) produces `single-assignment` at that target.
`conditional_fan_out` retains one consumer; `conditional_alternatives` selects one of two drivers.
`conditional_input_lost_driver` refuses the active input; `conditional_output_lost_driver` refuses
the active root output with `inactive-conditional-node`. Removing the latter's authored edge
instead gives `undriven-boundary-output`. `conditional_root_slots` exposes only the surviving
ports; keeping the guarded root input active while its reader is removed gives `unused-boundary-input`.
`conditional_edge_direction`, `conditional_edge_type` and `conditional_edge_unresolved` pin the
checks that still apply to a dropped edge.

## Rule 1 — Composite discriminator (non-rejecting)

> A node is a runtime composite if and only if its `S231:containsBlock` list is non-empty AND its
> `@type` does not resolve to a registered leaf block class. A node whose `@type` resolves to a
> registered class is a leaf even when it carries `S231:containsBlock` — the carve-out that keeps
> protected implementation children out of composite classification. Classification never
> rejects; rule 1 has no DiagCode.

`@type` resolution operates on the `@context`-expanded form: the token is first expanded
against the document `@context` (a token that is a `@context` term, whole, becomes the IRI the
term binds, which wins over every other reading; a CURIE with a declared prefix becomes its
absolute IRI; and an absolute IRI stays as written; a token that is none of these, a bare class
path such as `CDL.Reals.Add` among them, is refused at expansion as `relative-iri`, issue #636),
then take the fragment after
the last `#` (the whole string when there is no `#`), strip a leading `Buildings.Controls.OBC.`,
and look the remainder up in the native block registry (published as
`tools/reference-catalog/oce-blocks.registry-manifest.json`). So
`http://example.org#Buildings.Controls.OBC.CDL.Reals.Add` — or the compact
`ex:Buildings.Controls.OBC.CDL.Reals.Add` under `"ex": "http://example.org#"` — resolves to the
registered class `CDL.Reals.Add` and is a leaf; `S231:Block` (expanded,
`http://data.ashrae.org/S231#Block`) or a vendor class path resolves to nothing and — with
children — is a composite. Note the contrast with rule 7: **identities and typing tokens
expand; property KEYS match by suffix** — the banned-key and array-marker matching below stays
on the term after the last `:`, `#`, or `/`, whatever the spelling.

```json
{ "@id": "…#M.sub", "@type": "http://…#Vendor.Sequences.ScaleAndForward",
  "S231:containsBlock": { "@id": "…#M.sub.gain" } }
```
is a runtime composite, while
```json
{ "@id": "…#M.con", "@type": "http://…#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
  "S231:containsBlock": { "@id": "…#M.con.protected" } }
```
stays a leaf: it imports as a normal `CDL.Reals.Sources.Constant` block and the protected child
is elided (corpus fixture `accepted/registered_leaf_carveout.jsonld`).

An extension block is never classified. A document with an active one is refused before this
rule runs, with `extension-block-unsupported` (see
[acceptance preconditions](#acceptance-preconditions)), so an `S231:ExtensionBlock` that lists
`S231:containsBlock` children is not lowered as a composite and its children never run in place
of its FMU. Only the S231 class is one: a vendor class that happens to be named `ExtensionBlock`
in another namespace (`http://example.org#ExtensionBlock`) is classified by this rule like any
other unregistered type. A spelling that only resembles the S231 namespace never reaches this
rule: a near miss of it (`HTTP://data.ashrae.org/S231#ExtensionBlock`,
`http://data.ashrae.org/s231#ExtensionBlock`, `http://data.ashrae.org//S231#ExtensionBlock`) or
a token that, as read, begins with `S231:` in another letter case (`s231:ExtensionBlock`, the
prefix unbound or bound and the token not expanded through it) is refused at expansion as
`vocabulary-namespace-mismatch`, whatever the term (issue #636). Before, such a composite loaded
and ran its children. A bare `ExtensionBlock` that no `@context` term expands is relative, and is
refused as `relative-iri`; one a term binds to another namespace is that namespace's class.

## Rule 2 — Single top root (rejects: `composite/root-count`)

> After classification, exactly one runtime composite must be unreferenced by any other runtime
> composite's `S231:containsBlock`. Zero candidates, or two or more, reject with
> `composite/root-count` (DiagCode `malformed-document`). With two or more candidates the message
> enumerates every candidate in `@graph` order and the first candidate is the subject. With zero
> candidates the diagnostic carries **no subject** — there is no candidate to name.

Normative consequence: a **pure** composite `containsBlock` cycle (every composite referenced,
no root at all) classifies as **zero** roots and is reported as `composite/root-count`, never as
`composite/contains-cycle` (corpus fixture `rejected/pure_cycle.jsonld`). The cycle detector of
rule 4 only runs below a valid single root.

```json
{ "@id": "…#M",  "@type": "S231:Block", "S231:containsBlock": [ … ] },
{ "@id": "…#M2", "@type": "S231:Block", "S231:containsBlock": [ … ] }
```
rejects with subject `…#M` and a message ending
`found 2 candidate roots: …#M, …#M2` (corpus fixture `rejected/multi_root.jsonld`).

## Rule 3 — Nesting traversal order (non-rejecting)

> Active composite children lower depth-first in `S231:containsBlock` **array order**; inactive
> children are skipped along with their entire subtrees. This flat leaf order assigns `BlockId`
> and block `decl_order`, **not authored connector IDs**. Authored connectors are numbered by
> their own `@graph` positions. Non-rejecting; no DiagCode.

```json
"S231:containsBlock": [ { "@id": "…#M.sub" }, { "@id": "…#M.post" } ]
```
lowers `…#M.sub`'s leaves (depth-first) before `…#M.post`.

### Ordering and identity contract

This table is the OCE executable profile, not a general JSON-LD ordering guarantee.
The [OpenBuildingControl (OBC) specification, OBC §8.2](https://obc.lbl.gov/specification/cxf.html#classes-and-properties), defines
`containsBlock` as a relation between blocks; it does not define the executable array-order
semantics below. The [OBC code-generation example (OBC §11.3)](https://obc.lbl.gov/specification/codeGeneration.html#translation-of-a-control-sequence-using-a-intermediate-cxf-json-ld-format)
shows authored arrays and describes modelica-json recursively flattening composites to elementary
blocks. Neither that example nor its displayed order establishes a general producer-order guarantee.

**Order-bearing** means a permutation can change the resolved vectors, port meaning, diagnostics,
export bytes or executable compatibility; it need not change numerical outputs. **Normalized**
means the stated permutation does not change the specified result. **Derived storage** is a dense
position inside one resolved executable, not a durable external identity. **Authored identity** is
an expanded IRI/name maintained by the producer and used by the host, not an array offset.

| Surface | Classification | Executable rule and identity consequence |
| --- | --- | --- |
| JSON objects and context spelling | Normalized | Object-key/map iteration order carries no executable meaning. Equivalent supported compact/expanded identity and typing tokens, singleton relation spellings, and equivalent context maps resolve alike. Context **redefinition order** and unsupported JSON-LD features are not covered by this equivalence. Structural property names must still use the supported spelling; this is not arbitrary JSON-LD canonicalization. |
| `@graph` node array | Order-bearing | Authored instance connector nodes receive `ConnectorId` and connector `decl_order` in surviving node order. Boundary definitions follow boundary node order; synthesized connector groups use owner node position. Moving only a leaf's node does not replace `containsBlock` as the source of block order. Root-count candidates also follow node order. |
| `containsBlock` | Order-bearing | Active leaves lower depth-first in child array order, assigning `BlockId` and block `decl_order`. Permuting siblings can change schedule tie-breaks, export, state compatibility and replay content. Authored connector node positions do not move merely because containment order changes, but their block owners can receive different IDs. |
| Named leaf `hasInput` / `hasOutput` | Normalized | When all ports on a side name the class's declared ports, they bind in **class-signature order**, regardless of member-array order. Dense connector IDs still follow `@graph`. Partial name matches refuse rather than guessing. |
| Exporter positional markers | Index-bearing | `in0`, `in1`, … and `out0`, `out1`, … are valid only on their own side at that zero-based index. A side can mix markers with declared names if every index binds exactly once. An unknown, duplicate, wrong-side or misplaced name is refused, even if no other names match. Named vector and matrix elements use the [§8.6 spelling](cdl-coverage.md#port-names-are-an-engine-contract). |
| Composite own `hasParameter` + `hasConstant` | Normalized for accepted scopes | One mutual dependency-ordered scope, including forward references across the two lists. Permutations preserve the accepted graph and guard decisions. Rejected cycles/duplicates retain rule IDs and participant sets, not necessarily subjects or message order; see Rule 5. |
| Leaf values and dimensions | Order-bearing where Rule 5 specifies | Leaf declaration chains are not composite mutual scopes. Values use enclosing-first lookup, earlier sibling fallback and no forward sibling grounding; dimensions use nearest-wins lookup. Do not generalize composite declaration-order independence to leaf chains. |
| `isConnectedTo` | Order-bearing, with orientation normalization | Authored connection sources follow `@graph`; targets follow each source's array. Re-anchored relations follow the orientation rules in Rule 6; node-less derived sources follow authored sources in derived connector order. Direct target permutations can alter export content while leaving executable compatibility unchanged because the state manifest canonicalizes the edge set. |
| Boundary lowering | Normalized fanout; order-bearing node positions | `external_inputs` re-key by `(boundary input node position, ConnectorId)`; fanout target-array permutation does not reorder them. Pass-through pairs re-key by `(input boundary node position, output boundary node position)`. Declared input/output definitions follow boundary `@graph` order. Boundary hops and composite nodes disappear, while declared boundary IRIs retain their public IO role. A root input read by no connection (including one whose only route ends at a nested input nothing reads) has no definition and warns `unused-boundary-input` with its IRI as subject; several such warnings follow the resolver-diagnostic sort. |
| `hasInstance` member array | Normalized | Array order is load-bearing for nothing: derived ports use names/class signature, classified parameters append in class-signature order, and synthesized connectors append after authored connectors ordered by `(owner @graph position, class-signature position)`. This does not make owner node order or authored connector node order inert. |
| Inactive conditionals | Pruned | Inactive children and entire subtrees contribute no leaf or connector positions. Moving an inactive child among active siblings does not move the active order. An `S231:isConnectedTo` edge with an inactive end is dropped with the node (CDL §7.7.4) after its active end is checked, and adds no connection, external input or read. See Active nodes for those checks and for declaration/guard exceptions. |
| Resolver diagnostics | Deterministically finalized | Sort by numeric connector dense ID first (including recognized `connector#N` subjects), then subject, code string and message. Non-connector subjects use the final ID bucket: no subject before named subjects, then lexical subject/code/message order. Early failures with no connector index use that non-connector handling. Severity is not a sort key. Export warnings retain their separate block/cascade order, not this resolver sort. |
| Export | Derived from `ModelGraph` vectors | Emit the expanded imported root, blocks and parameters, connectors, then boundary nodes. Loss of a captured endpoint refuses the export. Flat graphs without provenance can still emit a survivor cone. See the [round-trip contract](cxf-round-trip.md#the-deferral-trap). |
| Dense IDs versus authored identity | Derived storage versus stable authored identity | `BlockId`, `ConnectorId`, `decl_order`, schedule/vector positions and synthetic positional port names are **never stable external identities**. Hosts key by authored expanded IRI/name, preserving that identity across producer revisions deliberately. Authored identity does not imply executable compatibility: unchanged names can accompany incompatible storage/order. The [canonical content id](design/content-id.md) (`Engine::content_id`) names the loaded graph by authored names and port indices, so none of these orders reach it; it remains distinct from state compatibility and replay identity. |

#### Emitter guidance and qualification limits

Emit deterministic `@graph`, `containsBlock`, positional ports, leaf declaration chains and
connection arrays; preserve those orders across exports of the same source. Do not run a generic
RDF/set sort over them and assume it is executable-neutral. Use declared port names for authored
leaves; the zero-match positional fallback has been removed. Compare both authored-name inventories and the order-sensitive executable
contract; identical names alone do not qualify a state restore or replay. Boundary fanout and
named-port normalization are specific rules, not permission to reorder every array.

The executable oracle here is **OCE-only**. Studio producer order is **unqualified**: no Studio
source or producer run is accepted as evidence by these tests. The OCL routine compiler does not
emit CXF and is not a qualified producer for this contract. Downstream qualification must run the
actual producer against these cases; neither is a prerequisite for freezing the OCE contract.
For issue #249 accounting, this establishes ordering/identity evidence only. It introduces no
parameter-shadowing policy, option or diagnostic, and does not close that separate policy question.

## Rule 4 — Acyclicity (rejects: `composite/contains-cycle`)

> The `containsBlock` graph reachable from the root through active children must be acyclic. A
> cycle rejects with `composite/contains-cycle` (DiagCode `malformed-document`); the message
> names **all** participants in traversal path order, ending at the re-entered id, and the
> re-entered id is the subject.

Normative consequence: a cycle is reported from the **first** path that re-enters it. Every
composite and leaf is reached at most once (a CDL instance has exactly one parent; see
`shared-instance` under [Generic diagnostics](#generic-diagnostics)), so a cycle reachable via a
second path is not re-walked: that path's second reach of a cycle member is refused as
`shared-instance` instead (corpus fixture `rejected/diamond_cycle.jsonld`: one cycle, two paths,
one `contains-cycle` plus one `shared-instance`). The degenerate self-loop (`A` contains `A`) reports the two-entry list
`…#A -> …#A` (corpus fixture `rejected/self_loop.jsonld`).

```json
{ "@id": "…#R", "@type": "S231:Block", "S231:containsBlock": { "@id": "…#A" } },
{ "@id": "…#A", "@type": "S231:Block", "S231:containsBlock": { "@id": "…#B" } },
{ "@id": "…#B", "@type": "S231:Block", "S231:containsBlock": { "@id": "…#C" } },
{ "@id": "…#C", "@type": "S231:Block", "S231:containsBlock": { "@id": "…#A" } }
```
rejects with subject `…#A` and message tail `…#A -> …#B -> …#C -> …#A` (corpus fixture
`rejected/reachable_cycle.jsonld`).

## Rule 5 — Parameter-scope inheritance (rejects: `composite/array-parameter`, `composite/declaration-cycle`, `composite/duplicate-declaration`)

> A composite's active `S231:hasParameter` and `S231:hasConstant` bindings form **one mutual
> scope**: every binding's value may reference any sibling of either kind, declared earlier or
> later — declaration array order carries no meaning for the composite's own scope. A document
> that loads does so with a byte-identical imported model and an identical diagnostic vector
> under any permutation of the two arrays; a document these rules refuse refuses under every
> permutation with the same rule ids and the same participant sets — only a diagnostic's
> *subject* may relocate, because subjects follow the chained declaration order that
> permutation changes. Inside an own
> binding's value, an own local name always denotes the own sibling, shadowing a same-named
> binding of an enclosing composite; only names with **no** own binding fall through to the
> enclosing scope chain (innermost composite first). The grounded scope is inherited by every
> child composite and leaf. Identifier-shaped text inside an expression String literal is data,
> not a sibling reference: `S231:value: "\"b\""` creates no dependency on an own declaration
> named `b`. Three shapes reject:
>
> - A reference **cycle** among a composite's own bindings — including the length-1
>   self-reference `x = "x * 2"`, which is never an enclosing read — rejects with
>   `composite/declaration-cycle` (DiagCode `malformed-document`): **one diagnostic per
>   distinct cycle per chain evaluation**. Each composite's chain is evaluated at most once,
>   because a second `containsBlock` reach of a composite is refused as `shared-instance`. Subject = the participant earliest in the
>   params-then-constants chained declaration order; the message's arrow list is the
>   participant **ring** in chained declaration order closing on the first
>   (`…#M.a -> …#M.b -> …#M.a`) — not the discovered edge path. Bindings outside the cycle
>   still ground (maximal progress); cycle members keep their own binding's name — masking a
>   same-named enclosing binding — but are absent from the scope, so a reference to one fails
>   with a generic `grounding-failed`.
> - One local name declared **twice** in one composite's own chain rejects with
>   `composite/duplicate-declaration` (DiagCode `malformed-document`): one diagnostic per
>   occurrence beyond the first in chained order (three declarations of one name emit two),
>   subject = that later occurrence, message naming it and the first occurrence's `@id`. The
>   first occurrence stays a normal binding.
> - An array-valued (`S231:isArray: true`) active parameter or constant on a composite rejects
>   with `composite/array-parameter` (DiagCode `non-subset-construct`); the subject is the
>   parameter node.
>
> **Leaf members are a different level** and keep their order-sensitive contract: a leaf
> member's **value** reference resolves **enclosing-first** — when the name is bound both in
> the enclosing scope chain and by an *earlier* sibling member, the enclosing binding wins, and
> within each region the most recently grounded binding shadows earlier ones (issue #239) — so
> a leaf member's forward reference to a sibling member still fails grounding. A leaf
> **dimension** reference (`S231:sizeOfDimensions`) still resolves **nearest-wins** over the
> undivided scope, so there a sibling binding shadows a same-named enclosing one — when the
> sibling is grounded earlier; member array order still decides the dimension reading (for an
> enclosing-bound name, values are order-invariant under member order, dimensions are not).
> When the two readings of one
> name disagree on an array's shape, the element-count divergence refuses with
> `grounding-failed` (both counts in the message); a value divergence with a matching count is
> silent, exactly like the scalar path.

Conditional-guard specialization evaluates guards against the same own-scope semantics through
the same mechanism, so guard decisions are equally order-independent. The specialization pass
also grounds *leaf* declaration chains that carry conditional members; on that pass, generic
grounding machinery is non-emitting except for unpaid expression parses, and the two
tagged rules above apply to **composite**
chains only — a leaf chain's bindings are member modifications (the leaf level described
above), so a cycle or duplicate among them produces no tagged finding there: the participants
simply fail to ground in the guard scope. Each grounded declaration is held in its type before a
sibling or a guard reads it: a composite's in its declared `S231:isOfDataType` (issue #735), a
leaf's in the type its class's catalog gives the member (issue #759), as the parameter table holds
it, so a guard over a Real member written `2` and written `2.0` decides alike. A leaf chain is
evaluated over the leaf's own declarations only: a member bound to an enclosing parameter does
not ground in the guard scope, and a guard that reads it refuses (issue #784). A composite-chain defect visible to both passes is
reported once, from the lowering view; a composite chain only the specialization pass grounds
(for example one pruned by a false guard) still surfaces through the two tagged rules; and a
guard that genuinely cannot evaluate refuses through the guard's own diagnostics — never as a
bare `grounding-failed`. Each actual dependency parse and value parse draws one unit per
UTF-8 source byte from the [document work budget](host-responsibilities.md) before lexing
(issue #798). A dependency parse that cannot be paid for refuses the declaration with
`grounding-failed` in either pass. It never evaluates with missing edges. The same diagnostic
applies when the value parse cannot be paid for. Failure during evaluation itself still
leaves an unused declaration silent in a pruned guard scope, even at the per-evaluation
limit. A leaf with a legal array parameter plus a conditional member
therefore loads (corpus fixture `accepted/leaf_array_parameter_conditional_member.jsonld`),
and so does the leaf identity-modification idiom — a leaf parameter
`samplePeriod = "samplePeriod"` reading the same-named enclosing composite parameter, beside a
conditional member (corpus fixture `accepted/leaf_identity_parameter_modification.jsonld`, the
member value grounding enclosing-first per the leaf rules above); the specialization model
itself — what a guard means and how pruning propagates — is unchanged.

References use the local name — the segment after the last `.` of the binding's `@id` — so two
same-named bindings at *different* nesting levels shadow (own-scope-wins for the composite's
own bindings, enclosing-first for leaf member values, nearest-wins for dimensions), while two
same-named bindings in **one** composite's own chain reject under
`composite/duplicate-declaration`. Give bindings distinct local names unless shadowing is
intended; the corpus does. Element names minted by leaf array expansion (`k[2]` → `k_1`, `k_2`)
shadow like any sibling binding: a later member's value reference to `k_1` reads a same-named
enclosing binding when one exists, not the minted element, while a same-named sibling
*parameter* collides and refuses (`ArrayFlattenCollision`). Because grounded values feed block
construction, own-scope resolution can change what a document means, so a constructed document
that imported under the older order-sensitive reading can refuse under this rule (a cycle or a
duplicate) or ground differently (a forward or shadowed sibling reference). Measured against
the pre-change base (`43d8a13`, which held 147 checked-in CXF documents: 103 crate fixtures
plus 44 vendored modelica-json translations), all 103 crate documents are byte-identical in
import outcome under the rule; 12 vendored documents — every one still refusing on unrelated
grounds — shed 48 `grounding-failed` diagnostics in exactly the two ruled classes (forward
sibling references now grounding, and specialization-pass generic machinery going
non-emitting), with zero new diagnostics anywhere. The tree now holds 205 documents (161 crate
plus 44 vendored). The wider reach exists off-corpus.

```json
{ "@id": "…#M", "@type": "S231:Block",
  "S231:hasParameter": [ { "@id": "…#M.kBase" }, { "@id": "…#M.kTop" } ], … },
{ "@id": "…#M.kBase",      "S231:value": { "@value": "0.25", "@type": "…#double" } },
{ "@id": "…#M.kTop",       "S231:value": "kBase + 0.25" },
{ "@id": "…#M.sub.kInner", "S231:value": "kTop" }
```
grounds the sibling reference `kTop` to `0.5`; the child composite's constant `kInner`
(declared under `…#M.sub` via `S231:hasConstant`) inherits it through the parent scope, and the
leaf parameter `"S231:value": "kInner"` grounds the chain's end — the
`kBase → kTop → kInner → gain.k` chain of corpus fixture `accepted/minimal_nested.jsonld`.

## Rule 6 — Boundary elision (rejects: generic diagnostics)

> Composite boundary connectors are lowered away. A boundary **input** rewires to the child
> connectors it drives; the **top** composite's boundary inputs surface as the imported model's
> external inputs. A boundary **output** of a non-top composite is followed through to its final
> targets. A boundary output of the **top** composite is elided outright: its `@id` appears on
> no connector in the flat model, and a leaf output whose only target is a top boundary output
> ends with no connection at all — the driving leaf connector remains, carrying no source
> `@id`. The composite node itself never becomes a runtime block. Boundary elision rejects
> invalid direction (`DirectionMismatch`), mismatched value types (`TypeMismatch`), unresolved
> endpoints or missing boundary nodes (`UnresolvedReference`), and boundary datatype declarations
> that cannot be derived (`MalformedDocument`).

OBC §8.2 permits either endpoint of a connection to carry `S231:isConnectedTo`; subject position
does not encode signal direction. Before boundary elision, the importer therefore derives each
endpoint's source/sink role from its owning block, its port direction, and the peer's location
inside or outside that owning composite, then re-anchors reverse-spelled edges on their canonical
driver. This is an orientation rule over the existing connector and containment data, not a new
runtime model. Edges whose roles cannot be derived — a dangling or non-connector peer, a port
claimed by two owners, non-tree containment — as well as same-polarity (contradictory) pairs and
reverse spellings whose canonical driver has neither a node nor a synthesized connector identity,
are left exactly as authored and reject under the existing Rule 6 diagnostics when the relation
survives lowering. If boundary elision would erase an active relation that cannot be kept or
swapped, the importer defers a direction diagnostic until the bounded boundary walk succeeds. This
applies whether the boundary is the authored source or target. A relation between such a boundary
and an inactive node is dropped ([Active nodes](#active-nodes)); when its two ends both drive or
are both driven, the importer refuses it the same deferred way. A node-less output
listed by `hasInstance`, or padded from an omitted declared output, can be a canonical driver; its
lowered edges follow authored sources in derived connector order. Re-anchoring never invents or
silently removes a relation: an input driven twice still rejects. Authoring the same relation from
both endpoints collapses when either spelling required re-anchoring. In particular, both directions
between one composite's input and output denote one pass-through relation, not a boundary cycle.

**Two ports of one nested composite (issue #862; owner ruling of 2026-12-01).** A relation
between an input `u` and an output `y` of the same nested composite is read as that interior
pass-through, `u` driving `y`. But flat CXF writes exterior feedback, `connect(sub.y, sub.u)` in
the composite's parent, with the same two IRIs, and CDL §7.10 gives `connect` no argument order,
so the authored direction does not tell them apart. The relation is kept only where the
pass-through is the one consistent reading, or where both readings give the same model and the
same findings. That holds with `u` active when either:

- nothing else drives `y` from inside the composite (no other connection, no disabled driver, no
  pruned node listing `y` as its own output); or
- `u` has a live driver outside the composite and every other driver of `y` from inside is
  disabled (complementary guards).

Otherwise it is refused as `direction-mismatch`, "connection between an input and an output of
one nested composite cannot be read: it is a pass-through inside the composite or feedback outside
it, and the composite's other connections do not decide which", the input as subject, once per
input. That covers active feedback whose output is driven from inside (`sub.src.y → sub.yd`,
`sub.yd → sub.u`), the same from a disabled `sub.yd` (its inside driver active, disabled with it
under one guard, or a pruned block listing it), and a relation that drives a port twice either
way. A disabled `sub.yd` with a disabled driver, reader or pruned lister whose side of `sub`
cannot be derived, or a disabled neighbour port two pruned nodes claim, is refused itself, as
`malformed-document` with the subject `sub.yd`, related to `sub.u` or not
([Active nodes](#active-nodes); issues #866 and #907). Where the input's only outside
driver is disabled, issue #855's `inactive-conditional-node` of the same input stays beside the
refusal: it is true under the pass-through reading, the reading in question. A relation with a
disabled input is removed with it under either reading and keeps today's outcome. Two inputs
and two outputs stay refused as contradictory, and a port related to itself keeps its refusal:
contradictory when nothing drives it from outside, the boundary walk's cycle
(`unresolved-reference` on the port) when something does. The root has no outside, so a root
pass-through is outside the rule. Reading exterior feedback, and the input–input and
output–output shapes, waits for composite lowering (M7). The
[design note](design/same-composite-relations.md) enumerates every case.

The boundary walk preserves canonical target order and duplicate multiplicity below its resource
limits. It checks an active-path cycle or missing boundary node before the hop limit, so those
shapes retain their `UnresolvedReference` outcome at the boundary. The target-examination budget
counts inactive, terminal, dangling, and cycle-revisit targets before classification; it prevents a
shallow branching graph from expanding without bound even when every path is short. The aggregate
byte budget also charges an authored target that orientation turns into a synthesized canonical
driver, before the completed target lists are cloned. Resource-limit diagnostics omit the attempted
target subject to avoid an additional untrusted IRI copy at refusal. Deferred diagnostics,
including the direction refusal of a dropped relation at a nested boundary, also omit their
subject. If bounded expansion repeats one
missing endpoint through ordinary or boundary-specific orientation, the importer emits one
unresolved-reference diagnostic for that endpoint rather than copying its subject once per edge.

A non-top boundary port is erased, but what it declares is read first (issue #651). Its `unit`,
`quantity`, `displayUnit`, `min`, `max` and `nominal` are held to the shape every connector's are
held to, and a `unit`, a `quantity`, a `min` or a `max` it declares must agree with every
connector it is connected with, at any depth: OBC §7.12 connects a composite's "inputs connectors
and output connectors" like any block's, and OBC §7.10 requires that where the attributes "are
set to a non-default value for both connector variables, then they must be equal". A malformed
attribute is refused with a connector's code (`MalformedDocument`, `GroundingFailed` for a bound
that does not ground, `NonSubsetConstruct` for a unit IRI outside the closed table), and a
disagreement at validation is `UnitQuantityMismatch` for labels or `BoundMismatch` for
bounds, once per signal and field. The subject is the root input, then the driver, then
the least expanded endpoint IRI, in priority order. `nominal` is held to its shape and compared with nothing, as
§7.10 does not name it.

Agreement reuses the values validated on nested ports. An ordinary peer can be read
both for comparison and later to build its connector. Each actual expression parse
and evaluation draws from the document budget, including both reads in that case.
A comparison that runs out of fuel refuses the load even if the peer is never
materialized, for example when a root input's only target is pruned (#1044).

Before pruning, the reader checks S231 node kinds against the authored lists. A port on
only one side of an owner's interface cannot declare the opposite direction. Only listing
that port on both sides of **that same owner** leaves its direction to orientation; this
never cancels a separate owner's constraint or a derived port direction. A generic
`Connector` declares neither direction. A derived `hasInstance` role requires a direct
`<owner>.<oneSegment>` member that is neither a `containsBlock` target nor a carrier of
`containsBlock` or `hasInstance`. Other members contribute no role, so active derivation
retains `composite/unsupported-instance-member` and inactive lists cannot borrow a role
from a matching final segment. Where a type must be
inferred from `@type`, only exact expanded S231 connector names qualify (issue #638).

The port's data type is read the same way (issue #831; owner ruling of 2026-12-01: the type must
be declared). OBC §7.10 lets "only connectors that carry the same data type" be connected, and a
CDL connector is always an instance of a typed connector class, so a nested boundary port's type
is derived as a connector's is, with the same diagnostics: no recognised `@type` term or
`isOfDataType` is `MalformedDocument` naming the port, an `isOfDataType` that names no type
`UnresolvedReference` naming that IRI, and a String port `MalformedDocument` (§7.8). Such a port's
`unit`, `quantity` and `displayUnit` are still held to their shape and compared, and its `min`,
`max` and `nominal` must ground to a number of either type. A derived type must equal the type of
every active end the port is connected with: a block port (for a member the derivation types by
its class signature, that type), a root boundary port, or another nested port. Each disagreeing
relation is `TypeMismatch` with the message every type refusal has, the driving type first,
subject the nested end (the driven one where both are nested), once per subject and pair of
types. A relation with an inactive end is checked where it is dropped
([Active nodes](#active-nodes)).

**Propagation survives elision.** The resolver retains original endpoint roles, keys and
tokens in a load-only sidecar. Validation shares explicit unit, quantity and bound values
across each active component, including root inputs. `K` on `…#M.sub.u` alone reaches
both sides; `degC` behind it conflicts. Erased ports add no points. Divergent display
units warn without spreading. Export writes effective values on surviving nodes.
[Host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids) has
the rule in full.

What an emitter must NOT expect to survive import: composite nodes as blocks, boundary connector
hops, nesting depth, or the authored bytes. The import-parity boundary is flat by contract:
re-importing an exported document reproduces the flat `ModelGraph` — never the original
nested/authored bytes. Round-tripping a nested document through the engine and comparing bytes
will always "fail"; compare imported models instead.

```json
{ "@id": "…#M.u",     "@type": "S231:RealInput",
  "S231:isConnectedTo": { "@id": "…#M.sub.u" } },
{ "@id": "…#M.sub.u", "@type": "S231:RealInput",
  "S231:isConnectedTo": { "@id": "…#M.sub.gain.u" } }
```
imports as one external input feeding `…#M.sub.gain.u` directly; `…#M.sub.u` is gone.

## Rule 7 — Rejected constructs (rejects: `composite/banned-modelica-key`, `composite/replaceable`, `composite/array-connector`, `composite/array-instance`, `composite/vector-port-instance`, `composite/unsupported-instance-member`, `composite/colliding-member-identity`)

> Six Modelica construct keys are banned on any active node: `redeclare`, `constrainedby`,
> `extends`, `extendsFrom`, `moSource`, `modelicaSource`. Matching is on the term after the last
> `:`, `#`, or `/` in the key, so the bare (`extends`), prefixed (`S231:extends`), and
> absolute-IRI (`http://data.ashrae.org/S231#extends`) spellings all reject. A banned key
> rejects with `composite/banned-modelica-key` (DiagCode `non-subset-construct`); the subject is
> the owning node and the message names the key exactly as authored.
>
> `S231:isReplaceable: true` on any active node rejects with `composite/replaceable` (DiagCode
> `unresolved-polymorphism`). The subject is the replaceable node. Replaceable components must be
> resolved to concrete classes before export.
>
> An active connector — any node referenced by an active node's `S231:hasInput` or
> `S231:hasOutput` list, anywhere in the document, whether or not the referencing node is
> reachable from the top-level root, or any member of an active **derivation-shaped** node's
> `S231:hasInstance` list (a `containsBlock` referent that is not a runtime composite,
> declares neither port list, and carries a member list) — rejects when it carries an array
> marker. The member source matches the existing sources on reachability and is narrower only
> in shape: an orphan node's list and a runtime composite's list contribute nothing, where the
> existing sources take any active node's list at all; the scan stays reference-based and
> class-independent on both. The markers:
> `S231:isArray: true` or any `S231:sizeOfDimensions`. Marker keys match on the term after the
> last `:`, `#`, or `/`, like the banned-key matching above, so absolute-IRI spellings reject
> too. The rejection is `composite/array-connector` (DiagCode `non-subset-construct`) with the
> connector node as subject. Flatten connector arrays to one connector per element.
>
> An active block instance — any node referenced by an active node's `S231:containsBlock` —
> rejects under the same array markers as `composite/array-instance` (DiagCode
> `non-subset-construct`) with the instance node as subject. Flatten block arrays to one
> instance per element. A node referenced as both connector and instance receives both
> rejections, and a `S231:hasParameter` listing does not exempt it. Array-valued parameters
> **on a composite** are governed by Rule 5; an array-valued parameter on a leaf block is
> preserved and expanded, not rejected. Inactive conditional subtrees are invisible to these
> checks.
>
> Three rules govern the `hasInstance` interface derivation (an instance declaring neither
> `hasInput` nor `hasOutput` and carrying a `S231:hasInstance` list derives its interface from
> the list; a node declaring either port list keeps its own interface). Each refusal skips the
> instance's derivation whole — the tagged rejection **replaces** the generic arity mismatch
> rather than doubling it:
>
> - `composite/vector-port-instance` (DiagCode `non-subset-construct`, subject the instance
>   node, one per instance): the resolved class publishes no declared port names — its port
>   count is a function of a parameter, so one member stands for N scalar connectors and this
>   subset derives scalar interfaces only. A document declaring the same class's ports
>   explicitly through `hasInput`/`hasOutput` is untouched.
> - `composite/unsupported-instance-member` (DiagCode `non-subset-construct`, subject the
>   member IRI, one per offending member): a member outside its owner's namespace (not
>   `<owner>.<oneSegment>`), a member that is itself a block instance, or a member whose local
>   name is neither a declared port nor a declared parameter of the class.
> - `composite/colliding-member-identity` (DiagCode `non-subset-construct`, subject the
>   colliding IRI, one per collision): a synthesized connector identity that is already an
>   `@graph` node or is minted twice for one owner, or a parameter name declared twice for one
>   instance — across its classified members or against its own `hasParameter`/`hasConstant`
>   list.

```json
{ "@id": "…#M.c2", "@type": "…MultiplyByParameter",
  "S231:isReplaceable": true,
  "redeclare": "…#SomeBase", … }
```
rejects twice: once under `composite/banned-modelica-key` naming `` `redeclare` ``, once under
`composite/replaceable` (corpus fixtures `rejected/banned_key_*.jsonld`,
`rejected/replaceable.jsonld`).

## Rule catalog

The contract identities, mirroring
`tools/reference-catalog/oce-cxf.composite-rules.json` (catalog order). Rules 1 and 3 do not
appear here because they are non-rejecting. Rule 6 has no `composite/` rule identity; its
rejections are generic diagnostics.

| Rule | Rule id | DiagCode | Message prefix |
| --- | --- | --- | --- |
| 2 | `root-count` | `malformed-document` | `composite/root-count: ` |
| 4 | `contains-cycle` | `malformed-document` | `composite/contains-cycle: ` |
| 7 | `replaceable` | `unresolved-polymorphism` | `composite/replaceable: ` |
| 7 | `banned-modelica-key` | `non-subset-construct` | `composite/banned-modelica-key: ` |
| 5 | `array-parameter` | `non-subset-construct` | `composite/array-parameter: ` |
| 7 | `array-connector` | `non-subset-construct` | `composite/array-connector: ` |
| 7 | `array-instance` | `non-subset-construct` | `composite/array-instance: ` |
| 5 | `declaration-cycle` | `malformed-document` | `composite/declaration-cycle: ` |
| 5 | `duplicate-declaration` | `malformed-document` | `composite/duplicate-declaration: ` |
| 7 | `vector-port-instance` | `non-subset-construct` | `composite/vector-port-instance: ` |
| 7 | `unsupported-instance-member` | `non-subset-construct` | `composite/unsupported-instance-member: ` |
| 7 | `colliding-member-identity` | `non-subset-construct` | `composite/colliding-member-identity: ` |

Every message prefix is `composite/<rule-id>: ` — colon, then **one trailing space** (U+0020),
which markdown table cells cannot render unambiguously. Match with
`starts_with("composite/<rule-id>: ")`, trailing space included. The drift-guard test
(`crates/oce-cxf/tests/composite_contract_doc.rs`) checks the *Rule id* and *DiagCode* columns of
this table against the catalog artifact and derives the prefix from the rule id; the prefix
column above is display-only.

## Generic diagnostics

Four diagnostics that can accompany or replace a contract rejection are shared import
machinery, **deliberately untagged** (no `composite/` prefix, no catalog entry):

- `unresolved-reference` — a `containsBlock` child, parameter node, composite `@id`, or a
  connection/boundary reference naming a `hasInstance` member of an instance whose interface
  was not derived (an unregistered class, or a `composite/vector-port-instance` refusal),
  referenced but not resolvable. A classifiable member itself is never reported under this
  code: a node-less port member becomes a synthesized connector and a node-less parameter
  member refuses as `grounding-failed` at derivation.
- `grounding-failed` — a parameter value that cannot ground: a missing `S231:value` (values are
  required — Ground mode, on the `hasParameter`/`hasConstant` route and the `hasInstance`
  member route alike), an unknown identifier (including a reference to a cycle-refused
  sibling, or a leaf member's forward reference to a later sibling member), or an expression
  error.
- `conflicting-interface-declaration` — an instance declaring `hasInput`/`hasOutput` beside a
  `hasInstance` list whose class-declared names its own routes do not carry (a **warning**;
  compared one-directional, list minus own), or one parameter name valued differently on the
  two routes (an **error** — two values for one name state a contradiction).
- `shared-instance` — an active `containsBlock` child (composite or leaf) reached a second time:
  listed twice by one composite, or by two composites (subject = the child; the message names
  the composite whose listing reached it again). A CDL component instance has exactly one
  parent, so the document is malformed; the walk refuses the second reach instead of expanding
  the child again. Before this refusal a composite listing `[C, C]` at every level doubled the
  lowering work per level — a few kilobytes of document could exhaust memory (issue #365). It
  is a structural guard on the walk rather than a catalogued shape rule, which keeps the
  published rule-id set unchanged.

They are not contract rules because they do not describe a composite *shape*; they fire anywhere
in the import pipeline. Match them by DiagCode, not by message. The `inactive-conditional-node`
refusal of a declared root output whose every connection was dropped with an inactive node (see
[Active nodes](#active-nodes)) is generic machinery in the same sense — untagged, no catalog
entry.

### Single assignment: the double-driver shapes

OBC §7.10 gives every block input exactly one driver: a block output (a connection) or a root
boundary input (elided into the frame contract). A second driver of either kind refuses the
document with the untagged `single-assignment` code, subject the driven input's authored IRI,
one refusal per input:

| Drivers of one input | Message |
| --- | --- |
| Two or more block outputs | `input is multiply driven (in-degree N)` |
| Two or more distinct root boundary inputs | `input is driven by distinct boundary inputs` |
| At least one block output and at least one root boundary input | `input is driven by a block output and a boundary input` |

The mixed shape takes precedence and carries no count, so two block outputs plus a boundary input
read the same as one of each. It loaded warning-free before issue #472, when the wire won at run
time and the staged boundary value was discarded. Edge spelling does not matter: a reversed
`isConnectedTo`, or a route through a nested composite's pass-through, lowers to the same drivers.
The rejected corpus pins each shape (`rejected/double_driver_*.jsonld`).

### Point-list settings

A request for a point list, a device label, the kind of a port (`physical`), its hardwiring or a
trend has one spelling: the literal key `urn:oce:io`, with a JSON **string** as its value, on the
root block or on one of its scalar inputs and outputs.

```json
{ "@id": "…#M", "@type": "S231:Block",
  "urn:oce:io": "{\"generatePointlist\":true,\"controlledDevice\":\"AHU\"}", … }
```

[Engineering settings](../crates/leverage/oce-author/README.md#engineering-settings) lists the keys,
their values and the limits.

`S231:generatePointlist` and `S231:controlledDevice` are not read as a second spelling. A document
that has a member of either name anywhere, on any node or inside another value, is refused with the
untagged `io-placement` code. That holds for the compact name, the full
`http://data.ashrae.org/S231#…` IRI and any `@context` prefix or term bound to it. `urn:oce:io`
under an alias, inside another value or on any other node is refused with the same code.

A bare `generatePointlist` without a prefix is an unknown member. It is ignored and requests nothing.

## Acceptance preconditions

A document that satisfies rules 1–7 must also meet the general import preconditions before it
loads warning-free:

1. Exactly one top composite, and its `@type` must be **unregistered** (`S231:Block` works). A
   registered leaf standing alone — even one with `containsBlock` — classifies as zero composites
   and rejects under rule 2 with zero candidates.
2. Every parameter and constant carries a `S231:value` (missing values are `grounding-failed`).
   A parameter declared through a `S231:hasInstance` member is covered too: a valueless or
   node-less member named after a declared parameter refuses the same way.
3. Every leaf `@type` resolves to a registered block class (else `class-not-found`).
4. Accepted means **warning-free**: the corpus drivers assert an empty diagnostic report, not
   merely a non-error one.
5. The S231 vocabulary is spelled in `http://data.ashrae.org/S231#`. A document binds the `S231`
   prefix to exactly that IRI, or binds no `S231` at all; any other binding is refused with
   `vocabulary-namespace-mismatch` before a node is read (see
   [host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids)).
6. No active node is an extension block (OBC §7.13): one typed `S231:ExtensionBlock` (the class
   in the S231 namespace only, in any spelling that expands to it, or compact in a document that
   binds no `S231`), carrying `S231:hasFmuPath`, or whose `@type` names such a node of the same
   document, wherever it sits. Each is refused with `extension-block-unsupported`, subject the
   node, before rules 1–7 run, and the resolve ends there: nothing those rules or a later stage
   would find is reported for the document. FMI is out of scope before 1.0 (see
   [what the engine does not execute](cdl-coverage.md#what-the-engine-does-not-execute), which
   also lists the spellings that are not the class). An instance of an extension-block class the
   document does not define falls under precondition 3.

## Testing your emitter

The engine tests itself against a checked-in conformance corpus; point your emitter's output at
the same files and drivers.

- Corpus: `crates/oce-cxf/tests/fixtures/composite_contract/{accepted,warned,rejected}/*.jsonld`,
  one fixture per contract behavior, indexed in the corpus
  [`README.md`](../crates/oce-cxf/tests/fixtures/composite_contract/README.md). The `warned/`
  category holds documents that load successfully with a pinned advisory vector — untagged
  import machinery such as `undriven-boundary-output` and `unused-boundary-input`, not a
  composite-shape rule.
- Accepted-fixture goldens (byte-exact `ModelGraph` renders):
  `crates/oce-cxf/tests/fixtures/golden/composite_contract_*.modelgraph.txt`.
- Resolver-layer drivers:
  `cargo nextest run -p oce-cxf --test composite_contract_corpus`
- Full-pipeline (`Engine::load_cxf`) drivers:
  `cargo nextest run -p oce-api --test conformance composite_contract`
- Doc/catalog drift guard:
  `cargo nextest run -p oce-cxf --test composite_contract_doc`
- Ordering oracle: [`resolve_ordering.rs`](../crates/oce-cxf/tests/resolve_ordering.rs), with
  independently authored compact/expanded documents, hand-listed block/connector/edge and export
  survivor orders, object-key reversal, declaration/member permutations, and exact ordered
  diagnostic vectors. These are OCE profile expectations, not an external numerical oracle.
- Public identity: [`composition_identity.rs`](../crates/oce-api/tests/composition_identity.rs)
  checks the canonical content id and public state-restore compatibility. Normalized permutations,
  containment and `@graph` transpositions and direct fanout permutations keep the
  content id; the transpositions still move dense ids and so refuse a snapshot, while the fanout
  permutation preserves executable compatibility. It neither reads
  identity bytes nor changes format revisions.
- Complementary contract evidence: `resolve_external_input_order`, `resolve_declaration_scope`,
  `resolve_param_precedence`, and `resolve_composite_orientation` retain boundary, leaf-scope and
  orientation cases. `fixture_structural_oracle` independently checks the vendored corpus's
  structure, **not** these OCE array-order semantics; `fixture_port_order` and
  `vendored_corpus_delta` retain their input-hygiene and diagnostic-delta roles.

To check a document your tool produced:

- **Rejected**: drop it under `rejected/`, add a README index row, and add its expected
  `(DiagCode, subject, message)` triples to the pin tables in both drivers
  (`expected_rejections()` in `composite_contract_corpus.rs`, `COMPOSITE_REJECTIONS` in
  `crates/oce-api/tests/conformance.rs`).
- **Warned**: drop it under `warned/`, add a README index row, add its exact complete warning
  vector to `expected_warnings()` in `composite_contract_corpus.rs`, and add its ordered
  warning triples to the `composite_warnings()` table in
  `crates/oce-api/tests/conformance.rs` — the end-to-end warned driver is table-driven and its
  on-disk listing pin is taken over that table, so a warned fixture cannot land half-wired.
- **Accepted**: drop it under `accepted/`, add a README index row, add the pair to the
  `ACCEPTED` table in `composite_contract_corpus.rs` — the golden filename convention is
  `tests/fixtures/golden/composite_contract_<fixture-stem>.modelgraph.txt` — then bless the
  golden with
  `OCE_BLESS=1 cargo test -p oce-cxf --test composite_contract_corpus accepted_fixtures_match_their_blessed_modelgraph_goldens_byte_exactly`
  and review the blessed bytes before committing. The oce-api driver picks the new file up
  automatically and requires the warning-free load.

The corpus completeness tests fail on any unindexed or unpinned fixture, so a fixture cannot
land half-wired.

The 45 vendored modelica-json translations under `third_party/modelica-buildings-cdl/cxf/` (the
44 G36 documents and, from issue #661, the Building 33 sequence) are additionally held to a per-document characterization capture
(`crates/oce-cxf/tests/vendored_corpus_delta.rs`): per-`DiagCode` counts, severities, and
duplicate diagnostic triples, re-blessed only deliberately. The `hasInstance` interface
derivation moved that capture in both directions, every increase declared: 904 arity
mismatches and 2,579 unresolved references removed, 30 arity mismatches replaced by
`composite/vector-port-instance`, `single-assignment` arriving at 57 (31 undriven and 8
multiply-driven derived inputs, plus 18 multiply-driven declared boundary outputs assessed for
this dialect for the first time), `grounding-failed` rising 62 → 204 as member values and
member connector bounds ground for the first time on class-translation documents, and
`inactive-conditional-node` rising 11 → 44 because pruning now reaches a conditional instance's
listed members as well as its `@graph` nodes (32 members still carrying active connections, 12
connection targets).
The mixed double-driver refusal (issue #472) then raised `single-assignment` 57 → 68: eleven
inputs driven by both a block output and a root boundary input — one in
`Limits/SeparateWithDP`, one in `SetPoints/FreezeProtection`, nine in
`Generic/AirEconomizerHighLimits` — all in documents already refused for unresolvable
conditional guards, whose unpruned alternative branches carry both drivers. No document changed
outcome. Dropping a connection with an inactive end instead of refusing it (GitHub #833, issue
#837) then removed all 44 `inactive-conditional-node` errors, from four documents each still
refused for its other diagnostics, and moved no other count.
