# Choose a site point for each required input

`oce-bind` is a private std consumer of `oce-api`. It reads three byte slices:
an `oce/bind/v1` request, the exact emitted CXF subject and the reviewed
`oce/equipment/v1` index. It opens no files. To write a request, start at
[Write a request](#write-a-request). For the matching rules, the report and a
worked example see the Library's [exchange](https://github.com/jscott3201/open-control-library/blob/54af169592b7832ad8a3e0c49d8aee63e15fc2eb/docs/design/binding-exchange.md).
A `sources` row is `[id, path, digest]`. A path is opaque and only has to be
nonempty.

From this directory, try the synthetic stroke example:

```sh
cargo run --locked -p oce-cli --bin oce -- bind tests/request.json --subject tests/gain.cxf.json --index tests/equipment.json --json
cargo run --locked -p oce-bind --example decide -- tests/request.json tests/gain.cxf.json tests/equipment.json
```

The example prints just the result; the CLI wraps it in `oce-report/1`.
The unlisted `urn:gain.u` accepts `urn:x` because its exact class, domain,
independent quantity and percent scale, ownership and equipment all agree.
`index:414` witnesses `Zone_Damper` → `Damper`. Remove the domain row:
`missing-kind` leaves the choice unresolved. Propose an explicitly mistyped
point: `wrong-class` rejects it. Discovery by exact class instead sees no hit.
The two sources in this synthetic example are the files beside the request,
cited by path and digest. The host verifies external provenance (including
card, dictionary and commissioning support) and supplies commissioned facts;
no path in the request is resolved. Uses,
constraints, methods and recipes need nonempty, resolved source lists. Each
use must cite the exact subject digest. Empty Real quantity or scale references
remain decision gaps.

A serving-equipment selector can establish where the output serves without
an anchor. A scalar recipe with source points still needs a use anchor:
the anchor or its explicit parts must own those points. A source-free
calendar computation has no source ownership to prove.

Read `rows` in input IRI order. `candidates` are pre-filter choices, `leads` are
for review only. `claims` preserve source and record indices independently.
`facts` and `sources` include rejected evidence and witnesses shared across a
constraint component. An eligible result needs every row determinate in a
consistent assignment, or `provided` where the host declares the input as its
own. The producer never executes prose, computes a recipe, selects arbitrary
ties or converts values. The host supplies values in the proven domain,
including sample quality and the commissioned fallback policy.

## An input with no building point

Some inputs have no sensor or command behind them. There are two ways to bind
one, and the kind of value decides between them:

| The input is | Bind it with | The report says |
| --- | --- | --- |
| A number that belongs to one unit, such as a design airflow | A [recipe](#a-number-that-belongs-to-one-unit) | `determinate`, and which unit |
| A signal the host computes, such as "no frame was missed" | A [`provided` row](#a-signal-that-the-host-computes) | `provided`: it rests on the host's declaration |

The binder never holds the value in either case. The host submits it with every
frame, as it does for a point. The examples are rows of
[`terminal-box.json`](tests/requests/terminal-box.json), which binds one input
of each kind, and of its report.

```sh
cargo run --locked -p oce-cli --bin oce -- bind tests/requests/terminal-box.json --subject tests/requests/terminal-box.cxf.json --index tests/equipment.json --json
```

### Copy the text of the claim

A recipe's method and a `provided` row both repeat the text of the input's
derivation claim, and the binder compares the two exactly. One different
character, or a space at the end, gives `wrong-derivation`. So do not type the
text. Bind once without the row, and copy it from the `claims` of the report:

```sh
work=$(mktemp -d)
jq '.host.provided = []' tests/requests/terminal-box.json > "$work/unbound.json"
cargo run --locked -p oce-cli --bin oce -- bind "$work/unbound.json" --subject tests/requests/terminal-box.cxf.json --index tests/equipment.json --json |
  jq '.result.rows[] | select(.input == "urn:box.frame_continuity") | .claims[] | select(.[0] == "derivation") | .[3][.[1]][3].computation'
```

It prints `"True when the host missed no scheduled frame since the previous one"`,
a JSON string that you can paste into the row. The request without the row is not
eligible, but it is valid, so the report is whole. The second entry of a `claims`
row is the position of the confirmed record in the list that ends it, and `null`
if no record is confirmed. To find the text for a method, leave out the method
and its recipe instead.

### A number that belongs to one unit

A design airflow in `m3/s` comes from the design schedule of one terminal box.
Its claim is a computation with no input classes. Give the number a node of its
own, typed with the input's class, and let a recipe tie that node to the box:

```json
{
  "triples": [
    ["box-type", "urn:site:box", "http://www.w3.org/1999/02/22-rdf-syntax-ns#type", "https://brickschema.org/schema/Brick#Variable_Air_Volume_Box"],
    ["airflow-type", "urn:site:box-design-airflow", "http://www.w3.org/1999/02/22-rdf-syntax-ns#type", "urn:example:Design_Airflow"]
  ],
  "scope": [
    ["Box", "unit", "urn:site:box"]
  ],
  "uses": [
    ["use-airflow", "urn:box.design_airflow", "Box", "Box", null, ["class", "equipment", "sourceUnit", "derivation"], ["VolumeFlowRate", "m3/s", null, null], ["cxf", "design-schedule"], ["cxf"], ["cxf"]]
  ],
  "domains": [
    ["airflow-domain", "urn:site:box-design-airflow", {"kind": "Real", "min": null, "max": null}, ["VolumeFlowRate", "m3/s", null, null]]
  ],
  "methods": [
    ["airflow-method", "urn:box.design_airflow", ["computation", "Design airflow of this terminal box, as its design schedule states it"], false, [["schedule", "none", []]], ["design-schedule"]]
  ],
  "derivations": [
    ["airflow", "urn:site:box-design-airflow", "Box", "airflow-method", null, [[null, "schedule", "none", []]], ["design-schedule"]]
  ]
}
```

The recipe's scope is the use's anchor, so the number belongs to that box and no
other. A recipe for another box is `wrong-scope`. The method repeats
[the claim's text](#copy-the-text-of-the-claim) exactly, and its one branch takes
no points. The method and the recipe cite the design schedule, because that is
where it says so. The report's row is:

```json
{
  "input": "urn:box.design_airflow",
  "decision": "determinate",
  "selected": {"derivation": "airflow"},
  "reasons": [["unique", "urn:site:box-design-airflow"]],
  "candidates": ["urn:site:box-design-airflow"],
  "leads": [],
  "claims": [
    ["class", 0, 0, [[0, 0, false, {"kind": "text", "value": "urn:example:Design_Airflow"}]]],
    ["equipment", 0, 0, [[0, 0, false, {"kind": "text", "value": "https://brickschema.org/schema/Brick#Terminal_Unit"}]]],
    ["selector", null, null, []],
    ["sourceUnit", 0, 0, [[0, 0, false, {"kind": "text", "value": "m3/s"}]]],
    ["unit", null, null, []],
    ["derivation", 0, 0, [[0, 0, false, {"computation": "Design airflow of this terminal box, as its design schedule states it", "inputs": [], "kind": "computation"}]]]
  ],
  "facts": ["Box", "airflow", "airflow-domain", "airflow-method", "airflow-type", "box-type", "index:391", "use-airflow"],
  "sources": ["cxf", "design-schedule"]
}
```

* `selected` names a derivation and not a point. No sensor stands behind it.
* `claims` holds the text of the computation, with an empty list of inputs.
* `facts` cites the recipe, its method, and the box and its type.
* **The number itself is not in the report, and not in the request.** A report
  proves which box the input belongs to and that the units agree. It says
  nothing about the value. In this example the number is only in the design
  schedule, [`terminal-box-schedule.txt`](tests/requests/terminal-box-schedule.txt),
  which the request cites by path and digest. Record the value with the frames.

Leave the `derivations` row out and the input is `insufficient` with
`missing-derivation`:
[`terminal-box-no-recipe.json`](tests/requests/terminal-box-no-recipe.json). Do
not use a `provided` row for such a number. The report could not say which unit
it belongs to, and the class of a design value does not pass there.

### A signal that the host computes

Whether the last frame followed without a gap is known only to the host. Keep
the input's `uses` row, and declare the input in `provided` with
[the claim's text](#copy-the-text-of-the-claim). Cite what says that the host
computes it, here a [list of the host's signals](tests/requests/terminal-box-signals.txt):

```json
{
  "uses": [
    ["use-continuity", "urn:box.frame_continuity", null, null, null, ["class", "derivation"], [null, null, null, null], ["cxf"], [], []]
  ],
  "provided": [
    ["continuity", "urn:box.frame_continuity", ["computation", "True when the host missed no scheduled frame since the previous one"], ["host-signals"]]
  ]
}
```

```json
{
  "input": "urn:box.frame_continuity",
  "decision": "provided",
  "selected": {"provided": "continuity"},
  "reasons": [["host-declared", null]],
  "candidates": [],
  "leads": [],
  "claims": [
    ["class", 0, 0, [[0, 0, false, {"kind": "text", "value": "https://w3id.org/open-control/brick#SoftwareSignal"}]]],
    ["equipment", null, null, []],
    ["selector", null, null, []],
    ["sourceUnit", null, null, []],
    ["unit", null, null, []],
    ["derivation", 0, 0, [[0, 0, false, {"computation": "True when the host missed no scheduled frame since the previous one", "inputs": [], "kind": "computation"}]]]
  ],
  "facts": ["continuity", "use-continuity"],
  "sources": ["cxf", "host-signals"]
}
```

`Plan::inputs` yields `{"provided": "continuity"}` for the slot, which tells the
host to fill it from its own computation. The row proves nothing about how the
host computes the value, so the decision is never `determinate`. It does not
make the request ineligible.

The table is narrow. A row passes only if all of this holds:

* the input's confirmed class is `oco:SoftwareSignal`, or a class from which a
  chain of index pairs leads to it. A class at or below `oco:DerivedSignal` does
  not pass. The index has no named class below `oco:SoftwareSignal` yet, so
  today only that class itself passes;
* its derivation claim is a computation with no input classes, whose text is
  exactly the row's;
* no record of the input names a role, not even a tentative one;
* no constraint names the input, and it has no proposal and no method.

The first row that applies is the answer, with every reason that holds in it:

| What is wrong | Reason | Decision |
| --- | --- | --- |
| The claims have a gap. `derivation` is required even if the use does not list it | `no-confirmed-mapping`, `claim-conflict`, `provisional`, `unspecified`, `missing-claim` | `insufficient` |
| A Real has no cited quantity or scale, or two requirements disagree | `missing-quantity-requirement`, `missing-scale-requirement`, `fact-conflict` | `insufficient` |
| The class does not pass | `wrong-class` | `incompatible` |
| The derivation is not the row's, or a record names a role, or both | `wrong-derivation`, `has-role` | `incompatible` |
| Nothing | `host-declared` | `provided` |

Nothing of the site is searched or tested for such an input: `candidates` and
`leads` are empty even where a point of the class exists. An equipment claim is
cited in `claims` and not tested. Tests:
[`tests/host_provided.rs`](tests/host_provided.rs).

### When `tentative-dissent` stands beside the reason

An accepted row can have a second reason, `tentative-dissent`, beside
`host-declared` or `unique`. Another record of the same input, one marked
provisional or not marked at all, says something else about a field than the
confirmed record does. The decision rests on the confirmed record alone, so the
row is as good as without the remark, and the host may use it. Look in `claims`
for the field with more than one record, and ask the author of the input's
annotations to confirm, correct or remove the open one. That changes the bytes
of the subject, so bind again afterwards. One such record does stop a `provided`
row: a role gives `has-role`, whether it is confirmed or not.

## Write a request

The JSON form is the contract, for a writer in any language:

* [`schema/request.schema.json`](schema/request.schema.json) is a JSON Schema
  (draft 2020-12). It accepts every request the reader accepts, refuses the
  mistakes a schema can see, and names every position of every row. In Rust it
  is `oce_bind::REQUEST_SCHEMA`.
* [`tests/requests/cases.json`](tests/requests/cases.json) lists the fixtures:
  five valid requests, and one invalid request for each kind of refusal with
  the `code` and `detail` it gets. `caught_by` says what finds the mistake
  first: any `json` parser, the `schema`, or only the `reader`. Paths are
  relative to the list. Refusals that need a very large document have no
  fixture, only a row in [the limits](#refusals-and-limits).

The Rust types behind the reader are private, and there is no API that builds
a request. Like the rest of this crate, the format may
[change before 1.0](../../../docs/facade-contracts.md#crates-a-host-may-link).
The schema and the fixtures change with it.

Validate what you write against the schema, then run `oce bind` on it. The
schema cannot follow a reference or compute a digest, so a request that
conforms can still be refused.

[`tests/request_contract.rs`](tests/request_contract.rs) runs every fixture
through both the schema and the reader, and compares the two on about 6,400
single edits of two requests and on one large request. Each rule that
only the reader holds has a fixture or a test that fails without it.

### Tables

Every table is required. Write `[]` for one you do not use: an absent or
`null` table is `malformed`.

| Table | Row | Empty when |
| --- | --- | --- |
| `sources` | `[id, path, digest]` | The subject has no required input |
| `triples` | `[id, subject, predicate, object]` | Nothing is known about the site |
| `proposals` | `[input, [point, …]]` | Every input finds its points by class |
| `host.scope` | `[id, kind, node]` | No other row names a scope |
| `host.uses` | `[id, input, context, anchor, served, [field, …], engineering, [source, …], [quantity source, …], [scale source, …]]` | The subject has no required input |
| `host.domains` | `[id, point, domain, engineering]` | No delivered value is known |
| `host.constraints` | `[id, relation, scope, [input, …], [source, …]]` | No inputs are related, and no input's selector is a role: a role needs a `role` constraint even when it is the only input |
| `host.pairings` | `[id, constraint, [point, …], holds]` | There is no `pair` or `role` constraint, so no input's selector is a role |
| `host.service` | `[id, server, scope, serves]` | No use has a served scope, or `feeds` triples cover it |
| `host.populations` | `[id, scope, [member, …]]` | No method is an aggregate |
| `host.feedback` | `[id, population, member, installed]` | No member falls back on a command |
| `host.methods` | `[id, input, operation, aggregate, [[branch, fallback, [class, …]], …], [source, …]]` | No input is derived |
| `host.derivations` | `[id, output, scope, method, population, [[member, branch, fallback, [point, …]], …], [source, …]]` | No input is derived |
| `host.provided` | `[id, input, ["computation", text], [source, …]]` | The host computes [no input as its own](#a-signal-that-the-host-computes) |

So a rule with no derivations, pairings, populations or roles has a point
selected with rows in `sources`, `triples`, `scope`, `uses` and `domains`
alone: [`tests/request.json`](tests/request.json) is that request.
[`uses-only.json`](tests/requests/uses-only.json) has rows in `sources` and
`uses` alone. It is read, and its input is refused as insufficient.
[`cooling.json`](tests/requests/cooling.json) has rows in every table but
`provided`, and [`terminal-box.json`](tests/requests/terminal-box.json) has one
there. Tests:
`unused_tables_are_empty_and_never_absent`,
`a_subject_without_required_inputs_takes_an_empty_uses_table` and
`a_role_needs_a_constraint_and_a_pairing_even_for_one_input`.

### What the schema cannot check

* An id is unique across `sources`, `triples` and all host tables together.
  A reference resolves to a row of the right table, and a point or node to a
  triple, a scope or a derivation's output. A feedback row names a member of
  its population.
* One use for each required input of the subject and for no other, at most one
  proposal and one method for each input, one derivation for each output, and
  one row for each triple. The input in a proposal, a constraint, a method or a
  `provided` row has a use. An input has one `provided` row at most, and then no
  proposal and no method, and no constraint names it. A branch is named once in
  its method, and a code, an id and a symbol once in an enumeration.
* `cxf_sha256` is the digest of the subject's bytes, and every use cites a
  source with that digest. A use's quantity and scale sources are among its
  own sources. `index_sha256` and `root` match the index and the subject.
* A Real endpoint's `bits` are those of its `value`, and `min` is not above
  `max`. Enum bounds and codes are written in digits alone, with a minus sign
  below zero: `1.0`, `1e0`, `1E2` and `-0` pass the schema and are refused.
* A pairing has one point for each input of its constraint, in that order,
  and never names a `distinct` constraint.
* An IRI has at most 1,024 bytes of UTF-8; a schema counts characters. The
  schema also passes a bad address in brackets and the few non-ASCII
  characters RFC 3987 leaves out.
* No object repeats a member. The document has no byte order mark, and no
  escaped surrogate without its other half, such as `"\ud83d"`: some parsers
  let that through to the schema.
* In some languages, Python's `re` among them, `$` in a pattern also matches
  before a final newline. A digest, IRI or decimal that ends in one passes a
  validator built on those and is refused.

### Order and whitespace

Member order, whitespace, string escapes and the order of rows in a table
change nothing in the report, which is the same to the byte. They do change
the request's bytes, and a report is bound to the digest of those:
`Report::prepare` with any other spelling is `mismatch`. Keep the exact bytes
you bound. Whitespace counts towards the request's size.

Order inside a row can carry meaning. A pairing's points follow the
constraint's inputs, and an enumeration is in declared order. Tests:
`member_order_and_whitespace_reach_nothing_but_the_request_digest` and
`row_order_never_matters_and_order_inside_a_row_can`.

### Refusals and limits

A refused request gets an `Error` with a `code` and a `detail`, and no report.
`oce bind` exits 2 with the same two strings and no `result`. This is not a
refused input: a valid request whose inputs cannot all be decided gets a whole
report that is not eligible.

| `invalid-request` detail | Meaning |
| --- | --- |
| `malformed` | Not JSON, not the shape, or a value spelled wrong. Also a constraint that names a `provided` input, a subject that does not load, or an index that is not its own shape |
| `duplicate` | A repeated member, id, triple, key or list entry, or a `provided` input that also has a proposal or a method |
| `unknown` | A member, tag, predicate, kind, relation, field, operation or fallback the format does not define, or an id that starts with `index:` |
| `dangling` | A reference that resolves to nothing, a required input without a use, or a use of any other input |
| `mismatch` | A digest or root that is not the subject's or the index's, or a use that does not cite the subject |

With several mistakes, the first row of this table that applies is the answer.
[Bounds](#bounds-and-provenance) says where the limits fall in that order.

| Limit | Code and detail past it |
| --- | --- |
| 4 MiB of request, 8 MiB of subject, 4 MiB of index | `binding-limit`: `request-bytes`, `subject-bytes`, `index-bytes` |
| 1,024 bytes in an IRI | `binding-limit`: `term-bytes` |
| 65,536 distinct IRIs in the request and the index together | `binding-limit`: `terms` |
| 16,384 triples | `binding-limit`: `triples` |
| 1,048,576 search attempts | `binding-limit`: `assignments` |
| 32 MiB of report | `report-too-large`: `report-bytes` |

Search attempts multiply over inputs that constraints link: two such inputs
with 1,024 points each are past the limit. A proposal narrows an input's
points. Tests: `one_past_each_limit_names_it`,
`the_other_documents_have_limits_of_their_own`, and for the report and the
exit codes [`oce-cli/tests/bind.rs`](../oce-cli/tests/bind.rs).

## Host lifecycle

1. Call `oce_bind::bind(request, subject, index)` and retain the immutable report.
   A refusal is a complete result. An error has no partial result.
2. Revalidate deployment policy and independently refresh site facts. On an
   eligible report call `report.prepare(&engine, current_request, subject, index)`.
   Exact request bytes, subject hash, pins, execution identity, inventory, records,
   roles and the default nonfinite refusal policy must agree. Reordering facts
   leaves decisions unchanged but requires a fresh report for new request bytes.
3. Read `plan.inputs()` in original slot order. Submit a complete slice with
   `plan.execute(&mut engine, time_seconds, &values)`. Only `execute_slots` tests
   incarnation, at submission after readiness checks. No metadata is read on tick.
4. Suspend use on policy or site changes; repeat the decision and preparation.
   Discard plans after reload or dirty resume, even for identical bytes or a
   same-value edit. A clean resume or compatible restore alone preserves slots.
   A stale plan cannot renew itself. Neither a content ID nor slots attest site facts.

## Bounds and provenance

Raw sizes are checked first. Next the request and
index must decode as JSON with the prescribed table shapes. For example, a
non-array `uses` table, or a `sources` row of any length but three, yields
`invalid-request/malformed` even alongside 16,385 triples. Once decoded,
structural limits precede malformed values, duplicates, unknown fields,
dangling references and mismatches. For example, 16,385 triples exceed
`triples` even with an empty scenario or inverted Integer bounds. A Real
domain must include both `min` and `max`; use explicit `null` for an unbounded
endpoint. The limits on IRIs and triples, and 32,768 index edges, precede matching.
Upward FIFO walks charge 262,144 edge examinations at most, cached by class and
shared by both uses of the index. Iterative depth-first search charges up to
1,048,576 extensions, including local failures; blocked components and
`provided` inputs test no tuples. Each depth
charges its surviving prefix count times its candidate count. Sparse votes
supply witnesses and reasons once; fixed-size bit masks evaluate the full
leaves in batches without storing the product. The encoded report cap is
32 MiB including LF. If a lower bound already exceeds it, discard report data
and finish counting extensions: an assignment limit takes precedence. Repeated
JSON members are rejected after checking every occurrence for malformed
values, regardless of order or key escaping.

`tests/equipment.json` is the exact [reviewed equipment index](https://github.com/jscott3201/open-control-library/blob/a33e7a54343699719ef4fc425517bcbcb21e6900/tools/lint/tests/fixtures/binding/README.md#reproduce-the-freeze),
442 explicit subclass facts from [Brick 1.5.0](https://github.com/BrickSchema/Brick/releases/tag/v1.5.0)
and [Open Control Ontology](https://github.com/jscott3201/open-control-ontology/tree/3fcde558).
SHA-256 `4c862d90558179af2cd6eb06cd6d9bb59ea7885bc4aab7301ca918e74c1ab7b4`
includes LF. Both source hashes and the index digest are pinned in the reader;
changing the request cannot authorize a new hierarchy. Equipment qualifiers and
the class of a `provided` input use these edges, and nothing else does. The CLI and embedded API both require independently supplied bytes.
A host may copy `tests/equipment.json` at the engine commit that it pins: it is the only index that the
binder accepts today. So the engine commit fixes the Brick and Open Control Ontology versions of the index,
until the index is an input ([#1145](https://github.com/jscott3201/open-control-engine/issues/1145)).

The private test `cargo test --locked -p oce-bind --lib detached_native_enum_reports -- --nocapture`
prints three `BEGIN_BIND_RESULT … END_BIND_RESULT` lines for the detached `Mode`
controls. `Mode` is not a facade catalog class. The seam exists only under
`cfg(test)`; it adds no CXF spelling or public input mode. Independent comparison
of all Library baselines and controls belongs to the consumer pin change.
