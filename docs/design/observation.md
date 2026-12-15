# Observation before the inventory freeze

**Draft for review · 0.11.0 source baseline `85036ffb`.** [M8 (#1066)](https://github.com/jscott3201/open-control-engine/issues/1066)
needs these decisions before settling the I/O inventory. This is a proposal, not a change to the
[product contract](../product-contract.md). Wait for review before contract or API work.
The [owner's rulings](https://github.com/jscott3201/open-control-engine/issues/1040) set the two
tiers, rebinding, private state semantics and explicit freeze scope. The inventory and table
designs below are recommendations, not existing APIs. Prefer replacing a misleading pre-1.0
contract to carrying a compatibility shim. Explanation, history, first divergence, shadow
comparison and lockstep belong to hosts and tools.

## O-01 — Promise by lookup key, not by storage slot

For a loaded model, guarantee latest reads of executable boundary outputs and their supported
aliases. Treat other output keys as diagnostic: readable where retained. Keep today's reads.
The M8 inventory owner should map each exact key to its role(s), native type, driver and boundary
identities at load, independently of the `PointInfo` projection. Settle the representation with
semantic records and connector propagation (#829, #632, #743); no annotation lookup on tick.

| Example from `oce-api/tests/boundary_output_enumeration.rs` | Consequence |
| --- | --- |
| `cooling_only_active_air_flow`: `actMin.y` drives `VActMin_flow` and `VActHeaMax_flow` (suffixes). | Two distinct declared keys and receipt slots, even though both read one connector bit for bit. The elided declarations are lookup aliases without their own point rows. The internal driver key adds no slot and inherits no boundary guarantee merely by driving them. |
| Return-fan `y1RetFan` passes an input through. | The lowered connector carries the declared path: one key, one boundary slot. |
| Undriven `http://example.org#M.y` | Load warning only; no executable output or alias. Lookup remains `UnknownPoint`. |

`get_output` and `watch` inspect **latest state**. Load, restore or parameter resume can replace
it without a frame. Preserve taint refusal before lookup, `watch` order, duplicates and first
error. Unknown paths stay `OcError::UnknownPoint`. When the first known output is not retained,
introduce a distinct typed unavailable error and pin both cases on both methods. A refusal
supplies no new sample. For accepted boundary values and warnings use
the owned `CompletedFrame` or copy from the borrowed `SlotFrame`; correlate by engine and accepted
sequence, since time can repeat. A topology edge shows a possible dependency. Even a current
upstream value cannot establish which branch ran.

## O-02 — Save intent; bind again on load

PC-018 hashes each canonical boundary name and its driver relationship, not every
lookup spelling. Internal connector IRIs are excluded. `content_id_permutations.rs` moves
`http://example.org#` to `urn:oce:author:` without moving the ID: even the full path to
`g36.source.cooling_only_active_air_flow.VActMin_flow` changes. Neither a digest nor the PC-036
descriptor authenticates a deployment. Keep the content ID as context only.

* Hosts should retain the exact path, intended declaration or instance and port, driver binding,
  role and native type in the host's authenticated deployment record. Resolve against the
  loaded inventory and map; reject absent, ambiguous,
  changed or unverifiable bindings, even if the path still resolves and the bits agree. Never
  substitute a sibling alias, infer a namespace rewrite or persist a dense ID as authority.
* Bind any future live handle like `FrameSlots`: engine-local, stale after every successful
  reload or dirty resume (even a same-value edit). Clean resume and compatible restore alone
  preserve the incarnation. In `slot_output_types.rs`, reloading identical freeze-protection
  bytes leaves the old names and types readable but execution returns `StalePreparedFrame`.
* Resolve warning indices through that frame's `instance_path`. `Topology.blocks` skips
  lowerings and synthesizes unnamed labels. [#967](https://github.com/jscott3201/open-control-engine/issues/967)
  owns export of the executable-ordered optional IRIs. Blob hosts should check both blob and
  map digests against the approved pair; report only the index if unpaired, mismatched or unnamed.

## O-03 — Keep raw state words private at the facade

In 0.11.0, `Engine::state_words()` publicly exposes a borrowed slice for verification against
the blob entry (`oce-api/src/blob.rs`); interrupted writes may be partial. **Before the 1.0
baseline, facade and verification owners must remove unrestricted public access to these raw
words through `Engine::state_words()`** and preserve word-for-word parity evidence in
`blob_dual_path_tests.rs` and the blob round trip.

Inventory and migrate **all** facade raw-word consumers and claims together. Include external
`oce-api/tests` (e.g. `checked_corpus.rs` and `stage_settled_state.rs` indices 0, 1 and 6),
`oce-replay/tests/missing_policy_outcomes.rs` (word 6), and `oce-conformance/tests/blob_round_trip/trace.rs`
(initial words, named/slot parity and per-frame recordings). Update [architecture](../architecture.md)
and [blob documentation](../compiled-schedule-blob.md), distinguishing the embedded entry.
Recommend moving exact-index checks in-crate with independent expected words and running
cross-crate comparisons in a test-only harness with no supported raw accessor. Preserve the
same scenarios, comparisons and recording bytes; review the mechanism before implementation.

No facade raw restore, stable offsets or tool-side snapshot decoding. Use checkpoints or the
[snapshot contract](../state-compatibility.md) for continuation, including manifest checks
and host approval; equal content IDs never prove compatibility.

If pursued after 1.0, block maintainers should own a descriptive table in `oce-blocks` beside
the layouts, keyed only by class path and `state_contract_revision`. `oce-api` qualifies these
descriptors with `oce_graph::blob::ENGINE_VERSION` while revisions stay at 1; `oce-blocks`
must not depend on `oce-graph`. Account for every word, including parameter-sized opaque segments
such as a moving-average ring. Project typed facts through `oce-api`; no `Block` change or
names in `class_signature_hash`.

The [owner's AHU-0001 example](https://github.com/jscott3201/open-control-engine/issues/1040#issuecomment-7685055048)
is source reasoning, not a run or demand measurement. After an initial false sample, 1 s and
1,799 s of continuous true at the same observation time both give `both.y=true`, `persist.y=false`
for a 1,800 s `TrueDelay` (`logical_timing.rs`). Compare uninterrupted, late-attached and
restored histories before offering elapsed dwell. Clearing resets progress; neither a guaranteed
trip time nor past near misses follow from current state.

## O-04 — Make the freeze explicit

Under [#1012](https://github.com/jscott3201/open-control-engine/issues/1012), release and facade
maintainers own the 1.0 `cargo public-api` baseline for `oce-api` and reachable types after the M8
surface, Python and WASM work. Inventory supported embedded entries (`oce-graph` frame and blob
paths), companion `oce_blocks::catalog()` and independently publishable surfaces separately
from dependency closure. Decide `Block` and `oce-replay` (`publish = false`) explicitly.
Core `frame::output_value` takes an executable-local connector ID and run state; no new
embedded lookup surface is needed before device-image work.

Replay maintainers should audit construction and matches before any `#[non_exhaustive]`
proposal (#367, #388). `Trace` has crate-private fields, but `TraceMeta`, `TraceInput`,
`TraceOutput` and `DiagnosticRow` allow external literals. `oce-verify` constructs diagnostic
rows in `pairing_tests.rs`; both verify and CLI match `TraceColumn` exhaustively. Check related
types and downstream users; compare constructors, accessors or separate probe records with
breaking literals and requiring fallback arms. Preserve `OCETRACE` v1 bytes; revisit versioning
only if a later probe format requires it. Binding tooling may follow 1.0; the inventory cannot.

## Acceptance after review

* Facade maintainers: align both read methods, [facade contracts](../facade-contracts.md) and
  [execution profile](../execution-profile.md). Extend `watch_tests.rs`: after acceptance,
  `get_output("conn#2")` must equal Real `2 × 3 = 6` bit-exactly while the chain's receipt
  stays empty. `watch` already pins this; `library_rule_state_continuation.rs` compares latest
  reads across restarts. Neither substitutes for the explicit single-key assertion.
* Reuse `boundary_alias_tests.rs`'s document-derived connector oracle and `declared_output_lookup.rs`
  membership checks. Test wrong-driver substitution even at equal values, signed-zero bits,
  both receipt paths, refusals, equal-ID rebinding and stale handles. #967 owns map parity on
  all 46 G36 fixtures including lowered and unnamed entries.
* Apply [TESTING.md](../../TESTING.md) to approved changes: independent expectations, edge cases,
  byte and determinism checks, unchanged goldens and applicable changelog/migration fragments.
  Only after 1.0 consider bounded frame probes (including pulses and refusal gaps), budgeted
  trace columns or named state. Measure actual cadence before any comparison digest. Hosts own
  build qualification and failover: reject mixed architecture/OS for target-bound runs;
  portability alone cannot prove cross-build equivalence.
