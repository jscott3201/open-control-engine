# Choose a site point for each required input

`oce-bind` is a private std consumer of `oce-api`. It reads three byte slices:
an `oce/bind/v1` request, the exact emitted CXF subject and the reviewed
`oce/equipment/v1` index. It opens no files. Its wire form is frozen against the exchange linked
below, not against change in this repository before 1.0. For the wire tables, matching rules,
limits and worked example see the [frozen exchange](https://github.com/jscott3201/open-control-library/blob/a33e7a54343699719ef4fc425517bcbcb21e6900/docs/design/binding-exchange.md).
One table has changed since that freeze (issue #1237): a `sources` row is
`[id, path, digest]`, a repository path and the SHA-256 of the cited bytes in
64 lowercase hex digits. No commit identifies a source; a row that still
carries one, `[id, commit, path, digest]`, is `invalid-request/malformed`.
A path is opaque and checked only for being nonempty, so a commit left in
the path slot, `[id, commit, digest]`, is read as a path: drop the commit,
not the path.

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
consistent assignment. The producer never executes prose, computes a recipe,
selects arbitrary ties or converts values. The host supplies values in the
proven domain, including sample quality and the commissioned fallback policy.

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

Raw request, subject and index limits are 4, 8 and 4 MiB. Next the request and
index must decode as JSON with the prescribed table shapes. For example, a
non-array `uses` table, or a `sources` row of any length but three, yields
`invalid-request/malformed` even alongside 16,385 triples. Once decoded,
structural limits precede malformed values, duplicates, unknown fields,
dangling references and mismatches. For example, 16,385 triples exceed
`triples` even with an empty scenario or inverted Integer bounds. A Real
domain must include both `min` and `max`; use explicit `null` for an unbounded
endpoint. Decoded IRIs are at most 1,024 bytes, 65,536 distinct across request
and index. At most 16,384 triples and 32,768 index edges precede matching.
Upward FIFO walks charge 262,144 edge examinations at most, cached by asserted
type. Iterative depth-first search charges up to 1,048,576 extensions,
including local failures; blocked components test no tuples. Each depth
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
changing the request cannot authorize a new hierarchy. Only equipment qualifiers
use these edges. The CLI and embedded API both require independently supplied bytes.

The private test `cargo test --locked -p oce-bind --lib detached_native_enum_reports -- --nocapture`
prints three `BEGIN_BIND_RESULT … END_BIND_RESULT` lines for the detached `Mode`
controls. `Mode` is not a facade catalog class. The seam exists only under
`cfg(test)`; it adds no CXF spelling or public input mode. Independent comparison
of all Library baselines and controls belongs to the consumer pin change.
