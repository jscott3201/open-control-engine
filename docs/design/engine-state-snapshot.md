# Copying and storing an engine's state

**Design note for [#1278](https://github.com/jscott3201/open-control-engine/issues/1278) and
[#1261](https://github.com/jscott3201/open-control-engine/issues/1261).** A host that embeds the
engine copies a running engine's state in one short step, and turns the copy into bytes later, on
any thread. The bytes hold the state and a fixed-size program identity, not the authored names, so
their length follows the state.
[#1262](https://github.com/jscott3201/open-control-engine/issues/1262) (children of a seed share
more of the program) comes first.

The note tests the design answers of 2026-12-24 on both issues against the code at `8291f152`
(version 0.13.0). "Differences from the design answer" lists where the code asks for something else.
Nothing was built, run or measured. Figures come from the issues and from
[benchmarks](../benchmarks.md), as marked. This note changes no code, golden or published claim.

## Today

`Engine::state_snapshot` and `Engine::checkpoint` both assemble the whole execution manifest, clone
a key for every connector value, and sort. `state_snapshot` then encodes, and decodes its own output
into a second image, which the snapshot keeps beside the bytes. For the 213-block controller,
[benchmarks](../benchmarks.md#engine-child-and-snapshot-bytes) records a 381,079-byte snapshot, a
capture of 12,236 allocations and 4,388,320 bytes, and 1,091,455 bytes held. #1278 gives one-off
prototype times: about 3.2 to 4.3 ms for `state_snapshot`, about 0.8 ms for `checkpoint`, and about
1 to 3 µs for a copy of only what changes, for the longest of 296 engines.

Most of a snapshot is names. #1261 counts 71,664 state words and 120,124 connector values behind
89 MB of snapshots. At 8 and 9 bytes each, that is about 1.65 MB of state.

## The state copy (#1278)

**What it holds.** `EngineCheckpoint` stays the only type. It owns two buffers and a clock, and it
counts one reference:

| Part | Content |
| --- | --- |
| Values | Every connector value, in the engine's dense connector order |
| Words | The state words, as `RunState` holds them |
| Clock | Model time, optional previous time, skipped total |
| Program record | `Arc` to an object that is never edited: the identity, the model id, the placement (portable, or architecture and OS), the connector order (a permutation from manifest order to dense order), the two counts, the snapshot length and, from #1277 on, the declared frame period |

The program record holds neither the graph nor the blocks. So a checkpoint keeps no engine alive, a
host can drop the engine and still encode, and `resume` can still edit an unshared graph in place. A
load builds the record, the seed and its children share it, and a `resume` with edits replaces it.

**Building the record** makes every check of the manifest's content that today only decoding the
snapshot makes. `validate_manifest` alone is not enough: for connections it looks at direction and
presence, and `assemble_manifest` sorts but keeps a duplicate, which only the decoder refuses. So
the decoder's strict-order checks move to the front of `validate_manifest`, with today's messages:
the seven `push_strict` calls (enum classes, parameter names, block keys, connector keys,
connections, driver keys, state-slot keys), the same comparison of input definitions in
`read_inputs`, and the search for a repeated enum member name. They keep the order of the bytes, so
the first message stays the same. A refusal while the record is built names offset 0, because there
are no bytes yet. The decoder still calls `validate_manifest` at its end; until then its allocation
budget bounds what it reads, and it still claims the index of the member search. `resume`
builds the record inside its `rebuilt` closure, from the new blocks and state, because only an error
of that closure puts the old parameter values back.

**Capture into an existing checkpoint.** `checkpoint_into` runs today's refusals, then
`validate_payload` on the live state, and only then copies into the buffers it was given. A refusal
leaves the earlier capture as it was: it can be the host's only recovery point after `FrameTainted`.
The buffers grow when a program needs more room and never shrink, so one checkpoint can serve many
instances. While the engine has a previous time, a capture into large enough buffers allocates
nothing. Without one (before the first frame, after a reload or a `resume` with edits, or after
restoring a checkpoint taken before the first frame), `validate_payload` allocates an `init_state`
image to compare with. `Clone` copies the buffers; sharing them, as today, would make the next
capture allocate.

**Encoding.** `to_snapshot` reads only the checkpoint, so it runs without the engine and on any
thread. `EngineCheckpoint` and `EngineStateSnapshot` must both be `Send + Sync`. `guards.rs` pins
that for `Engine` and `RunSeed`, and #1278 adds these two. `state_snapshot` becomes the two steps in
one call. `checkpoint_into` takes `&mut`, so a host that is still encoding one checkpoint on another
thread captures into a second one. In #1278 the bytes do not change, and `to_snapshot` still decodes
what it wrote.

**Restoring a checkpoint.**

| Target | Program check | Then, always |
| --- | --- | --- |
| The same engine or another child of its seed, with no edited `resume` since | The same program record: accepted without comparing content | `validate_payload` against the target's blocks, the clock limit, and in Checked the finite-value check |
| Child of another seed, or another load, of the same program | Different records: the identities must be equal. Values map through both connector orders; words copy directly, because the slots are part of the identity | The same |
| Any engine whose parameters or graph differ | Refused with the program mismatch error | Not reached |

In #1278 there is no digest yet: two different records compare the manifests they hold with
`compare_manifests`, and today's errors stay. From #1277 on, `restore_checkpoint` compares the two
declared periods before the identity, for every program, and refuses with `FramePeriodMismatch`.

A process-local checkpoint has no version, placement or byte checks, as today. The execution mode
stays outside the identity: a Reference checkpoint restores into a Checked engine, and `oce-replay`
tests that. The model id stays outside it too, which a test in `oce-api` pins.

## The bytes (#1261)

All integers are little-endian. The format and ABI revisions stay at 1. The fixed fields add up to
132 bytes.

| Offset | Field | Bytes |
| --- | --- | --- |
| 0 | Header, as today: magic 8, format 4, ABI 4, engine version 6, body length 8 | 30 |
| 30 | Declared frame period ([#1277](https://github.com/jscott3201/open-control-engine/issues/1277)): the bits of the seconds. Eight zero bytes mean not declared | 8 |
| 38 | Program identity, SHA-256 | 32 |
| 70 | Placement tag: 0 portable, 1 target-bound. Target-bound adds the architecture and the OS, each a `u32` length (1 to 32) and UTF-8 | 1, or 9 and both texts |
| then | Model id: `u32` length and UTF-8, cut to at most 256 bytes at a character boundary. For messages only | 4 + n |
| | Model time | 8 |
| | Previous-time flag, 0 or 1, then the previous time. Always present; zero bits when the flag is 0 | 1 + 8 |
| | Value count, `u32` | 4 |
| | Each value: today's type tag, then the payload: Real 9 in all, Integer 9, Boolean 2, Enum 5 (the ordinal; the class is in the program) | sum |
| | State word count, `u64`, then the words | 8 + 8 each |
| | Skipped total, then the reserved flags, zero | 8 + 4 |
| | FNV-1a-128 of every byte before it | 16 |

**The period.** #1261 reserves the eight bytes, writes zero and refuses anything else. #1277 gives
them their meaning. It adds the period to the program record, where `to_snapshot` finds it without
the engine, and carries it through the seed and `resume`. Both restores compare it before the
identity. From then on `from_bytes` refuses bits that are neither zero nor a legal period (negative,
-0.0, infinite, NaN).

**Order.** Values follow the manifest's connector order: today's sort by encoded key bytes
(`state_key_order.rs`). The manifest lists the connectors in that order with their types, and the
identity covers the manifest, so an equal identity fixes which value is which. Words follow the
state slots, which the manifest also lists.

**Length.** Connector types, word count, placement and model id are fixed when the program loads,
and the previous time always takes its bytes. So the length cannot change while the program runs. It
can change only at a load or at a `resume` with edited parameters, because an editable parameter can
size a block's state. A host asks for the length again after either.

**The 64 MiB limit.** The load checks the export (below) and the snapshot separately, each against
the cap. A model whose manifest fits, but not together with its keyed values, now loads; the
fragment says so. After the load no capture can meet the limit. Each connector takes at least 31
bytes of the export and at most 9 of the snapshot, and the state words are held to 32 MiB
(`MAX_STATE_WORDS`), so a program whose export fits has a snapshot under 51 MiB (computed). That
holds after an edited `resume` too: the connectors are the same, and too many state words are
refused there as `StateTooLarge`, with a rollback. As today, that `resume` does not count the texts
again. A long String parameter can push only the export past the cap, and then only the export call
refuses.

A String value has no tag. No CXF port can be a String, so only a hand-built model can have one, and
it is refused as `IneligibleModel`.

## The identity

The digest is SHA-256 over the ABI revision (`u32`), the engine version (three `u16`) and the
canonical manifest bytes: exactly what today's `fingerprint` covers. The bytes go straight into the
hash and are never held, as in `content_id/encode.rs`, which already uses `sha2`. The content id
cannot serve: since #1236 it no longer covers the state layout. The model id, the execution mode and
the declared period are not covered.

**Every byte counts.** The hash has no size cap. `Writer::extend` (`state_wire.rs`) silently drops
what lies past 64 MiB, and a hashing sink that copied that condition would give two programs one
identity. A single text over 4 GiB has no `u32` length. Only an edited String parameter can reach
that, and `resume` then refuses with `SnapshotTooLarge` and rolls back.

**When it is computed.** With the program record: at load, where `check_durable_snapshot` assembles
the manifest already and drops it, and in a `resume` with edits. Never in a frame, a capture, an
encode or a restore.

**Does a parameter change cost scan time?** No frame, capture or encode pays for it. Parameters
change only through `halt`, `set_param` and `resume(&mut self)`. That `resume` runs on whichever
thread holds the engine, which may be the scan thread, but no frame can run during it, and it
already rebuilds every block, allocates new state and restarts the run. The record adds one manifest
assembly, its validation and one hash. The prototype's 0.8 ms for a whole `checkpoint` is the
nearest figure; the build measures the real one.

## Every refusal, and where it goes

"Mismatch" is one new variant, `ProgramMismatch`, with both identities and both model ids. The
detail that `IncompatibleExecution` gives today comes from the manifest export (below).

**Findings of `compare_manifests`.** Each is a difference in the manifest bytes. `write_manifest`
writes all twelve fields: every list after its count, every text after its length, every choice
after its tag, and numbers at a fixed width. The bytes can be read in only one way, so two different
manifests never have the same bytes.

Arithmetic portability stays `TargetDomainMismatch` on another platform, checked first as today;
otherwise it is a mismatch. Every other finding becomes a mismatch:

* enum classes: path, members, count;
* blocks: key, class, kind, count, state revision and length, input and output bindings and their
  counts, parameter names, values (by bits) and count;
* connectors: path, declaration order, type, unit, quantity, count; connections;
* block schedule, connector schedule, driver map, state slots;
* external inputs, boundary outputs; input definitions: path, type, minimum, maximum, count.

**Checks of `prepare_restore`, `validate_payload` and `validate_manifest`.**

| Check today | After #1261 |
| --- | --- |
| Architecture and OS of a target-bound snapshot | Stays first, read from the placement field |
| ABI revision | Stays `IncompatibleExecution`, before the period and the identity |
| (new, #1277) Declared frame period | `FramePeriodMismatch`, before the identity |
| Execution fingerprint | Becomes the identity comparison |
| (new) Placement field differs from the target's own although the identities are equal | `IncompatibleExecution`, arithmetic portability: only forged bytes reach it |
| Connector value count; value type | Stay `IncompatibleExecution`, against the target program |
| Connector key missing or duplicate | Cannot occur: the bytes hold no keys, and the count is checked |
| Enum ordinal, state word count | Stay `InvalidBlockState`, against the target |
| Time finite; previous time bit-equal to it; skipped total `+0.0`; time within `MAX_FRAME_TIME_MAGNITUDE` | Stay `InvalidBlockState` |
| Words before the first frame equal `init_state` | Stays |
| Each block's `validate_state` | Stays |
| Checked: every restored number finite | Stays `Numeric` |
| `validate_manifest` and the strict orders, on the engine's own manifest. Today every `state_snapshot` runs them, because it decodes its own output | From #1278 on they run when the program record is built: a load refuses with the same `MalformedSnapshot`, and an edited `resume` rolls back. The decode of its own output stays in `to_snapshot` until #1261, and from then on in `program_manifest` |

**Every `EngineStateError` variant.**

| Variant | After #1261 |
| --- | --- |
| `NoLoadedModel`, `PendingParameterEdits` | Unchanged for capture and restore; the length call and the export return them too |
| `FrameTainted` | Unchanged: refuses a capture, and a restore clears it. A checkpoint taken earlier still encodes |
| `DurableTargetAdvanced` | Unchanged, `restore_state` only |
| `NotPristine` | Unchanged, and not a restore check |
| `IneligibleModel` | Found when the record is built. A capture has nothing left to find, except the state contract check in `validate_payload` |
| `SnapshotTooLarge` | #1278: the record stores the counted length, and a capture past the cap refuses, as today. #1261: the load checks export and snapshot, as today with a `resource-limit-exceeded` error. After it, only `from_bytes`, the export call and a `resume` with a text over 4 GiB return this variant, and encoding keeps it as a guard |
| `UnsupportedFormat`, `EngineVersionMismatch`, `IntegrityMismatch` | Unchanged, in the same order |
| `MalformedSnapshot` | Stays for the new fields. Its checks of the embedded manifest move to the program record and the export's decoder |
| `TargetDomainMismatch` | Unchanged |
| `IncompatibleExecution` | Kept for the rows above and as the result of comparing two exports |
| `InvalidBlockState`, `Numeric` | Unchanged |
| `ProgramMismatch` (new) | Identities differ |
| `FramePeriodMismatch` (new, #1277) | Declared periods differ, in either restore |
| `BufferTooSmall` (new) | The caller's buffer is shorter than the snapshot |

**Would the digest alone accept something that restore refuses today?** No program difference: equal
digests mean equal manifest bytes, short of a SHA-256 collision. But the digest says nothing about
the payload, so every payload check above stays. Today `from_bytes` also compares the fingerprint,
the values and the words with the manifest beside them. Without a manifest it cannot. It accepts
some forged bytes that it refuses today, and `restore_state` refuses them before it changes
anything. Neither the digest nor the trailer authenticates; the host's sealed envelope does that.

## Hostile input

`from_bytes` walks the bytes without allocating. Only when every row has passed does it copy the
input, and for a target-bound snapshot also the two short placement texts, because `portability()`
keeps its signature and returns `&StatePortability`. A refusal allocates only its bounded message.
`Reader::new` needs a `DecodeBudget`, which allocates an `Rc`, so the walk uses a reader without a
budget; it reserves nothing that a budget would count. Every read goes through a checked `take`, and
every sum and product is checked, so no input can panic.

| Read | Bound | Checked |
| --- | --- | --- |
| Whole input | 64 MiB, and at least the header and the trailer | First |
| Magic, format, ABI, engine version | Fixed bytes; another version stops here | Before the body length is read |
| Body length | With header and trailer, exactly the input length | Before the trailer |
| Trailer | Must match | Before any body field |
| Period | Zero; from #1277 on, zero or a legal period | On reading |
| Placement tag; architecture and OS lengths | 0 or 1; 1 to 32 bytes, UTF-8 | Before the text is read |
| Model id length | 256 bytes, UTF-8 | Before the text is read |
| Time, previous-time flag, previous time | Finite; 0 or 1; the bits of the time, or zero | On reading |
| Value count | Remaining bytes divided by 2, the shortest value | Before the first value |
| Value tag and payload | A known tag; Boolean 0 or 1; ordinal not 0 | Each value |
| Word count | Eight times the count, plus 12, is exactly the rest of the body | Before the first word |
| Skipped total, reserved flags, end of body | Finite; zero; nothing left | Last |

`restore_state` compares both counts with the target before it reserves anything, and reserves the
target's sizes, not the input's.

## Calls

```rust
impl Engine {
    pub fn checkpoint(&self) -> Result<EngineCheckpoint, OcError>;                     // as today
    pub fn checkpoint_into(&self, into: &mut EngineCheckpoint) -> Result<(), OcError>; // #1278
    pub fn state_snapshot(&self) -> Result<EngineStateSnapshot, OcError>;              // both steps
    pub fn state_snapshot_len(&self) -> Result<usize, OcError>;                        // #1261
    pub fn program_manifest(&self) -> Result<ProgramManifest, OcError>;                // #1261
}

impl EngineCheckpoint {
    pub fn to_snapshot(&self) -> Result<EngineStateSnapshot, EngineStateError>;         // #1278
    pub fn snapshot_len(&self) -> usize;                                                // #1261
    pub fn write_snapshot(&self, buffer: &mut [u8]) -> Result<usize, EngineStateError>; // #1261
}
```

`state_snapshot_len` answers before any capture, from the program record, in constant time.
`write_snapshot` checks the buffer first. If it is too short, it returns
`BufferTooSmall { needed, given }` and writes nothing. If it is longer, it writes the first `needed`
bytes, returns that length and leaves the rest alone, so one buffer serves many instances. It then
walks its own output with the decoder above, as capture does today. It allocates nothing.

A whole capture therefore takes the checkpoint's two buffers and the output buffer, and nothing in
between, so a host can bound all of it.

**The manifest export.** `program_manifest` assembles the manifest on request, for a host that wants
to know what changed. A host stores it once for each program, not with each snapshot.
`ProgramManifest` is `Clone + Send + Sync` and has `identity()`, `model_id()`, `as_bytes()`,
`from_bytes()` and `compare(&other)`. `compare` checks the ABI revision first, because the manifest
does not hold it, and returns today's `IncompatibleExecution` with today's subjects. A snapshot
gains `program_identity()` and `model_id()`, so that a host can find the export that belongs to it.
The layout, little-endian and at most 64 MiB in all:

| Field | Bytes |
| --- | --- |
| Header as in a snapshot, with the magic `OCEPROG` and a zero byte: magic, format 1, ABI, engine version, body length | 30 |
| Model id, as in the snapshot: cut to at most 256 bytes, so that the two compare equal | 4 + n |
| Manifest: `u64` length, then today's canonical bytes | 8 + m |
| FNV-1a-128 of every byte before it | 16 |

The identity is not stored: `identity()` hashes the ABI revision, the engine version and the
manifest bytes, so it cannot disagree with them. Another engine version is refused. The decoder is
today's bounded manifest decoder with its allocation budget. `program_manifest` decodes what it
wrote before it returns it, as a capture does today. That covers the budget too, which building the
record does not check. So a program with very long names can load and capture while
`program_manifest` returns `MalformedSnapshot`, which names the budget. Today `state_snapshot`
refuses such a program.

## Who reads the names out of the bytes today

No leverage crate, command or benchmark in this repository does. `oce-replay` stores snapshots
whole, and the CLI's replay JSON prints the raw bytes, so a trace with snapshots gets shorter.

* `EngineStateSnapshot::portability()` reads the manifest, and then the placement field.
* The snapshot's `Debug` prints a block count, which goes. The connector count stays.
* Two evidence scripts did. No gate ran them, and #1438 removed them; the links show the last commit
  that has them. [`capture.rs`](https://github.com/jscott3201/open-control-engine/blob/454be052b364f12ba6b25a7fbc33c05adbbaf04b/scripts/quantity-evidence/capture.rs)
  of the quantity evidence hashes the snapshot under the key `manifest`, and
  [`check_post.py`](https://github.com/jscott3201/open-control-engine/blob/454be052b364f12ba6b25a7fbc33c05adbbaf04b/scripts/connector-evidence/check_post.py)
  of the connector evidence reads fixed offsets in outputs of engines 0.11.0 and 0.12.0.

## Order of pull requests

| Pull request | Works afterwards | Re-blessed or rewritten |
| --- | --- | --- |
| #1262 | Children share the schedule, the I/O inventory and the load metadata | Nothing |
| #1278 | Capture into a kept checkpoint, encoding on any thread, today's bytes | No format fixture. Capture peaks in `connection_endpoint_cost.rs`, and the in-crate tests below |
| #1261 | The new bytes, the length, the caller's buffer, the export | The files below |

The 46 G36 and 433 provenance goldens hold no snapshot, so none of the three moves them. The frozen
fixtures of older layouts stay as they are, and so does the reader for them. #1261 changes a format,
so it needs the workspace at 0.14.0; the first format change after v0.13.0 makes that step, and
[#1212](https://github.com/jscott3201/open-control-engine/issues/1212) is expected to be it. #1277
adds the period to the snapshot after #1261.

**Rewritten in #1278.** What all of these refuse stays the same.

* Three tests edit `engine.model` after the load and expect a capture to see it. They must build
  the record from the edited model.
  `capture_rejects_an_enum_parameter_outside_its_canonical_descriptor` and
  `capture_cannot_return_a_snapshot_rejected_by_the_canonical_decoder` then find their refusal
  there, the second with the same "connections are duplicate or out of order".
* The third, `only_local_checkpoints_can_key_an_unnamed_block_and_connector`, also restores a
  checkpoint with a `BlockKey::Dense`. No loaded engine can have one, because the load refuses an
  unnamed block. #1278 keeps that path: its record still holds a manifest, and the builder takes the
  `durable` flag of `assemble_manifest`, which only this test sets to false.
* Thirteen places build `EngineCheckpoint { image }` by hand and need a test constructor: in
  `state_compatibility_tests.rs`, `state_family_tests.rs`, `state_restore_validation_tests.rs`,
  `state_skipped_total_tests.rs` and `state_tests.rs`.
* Others read `checkpoint.image`, and use `to_snapshot` or the record: `frame_commit_tests.rs`,
  `frame_slots_tests.rs`, `state_resource_tests.rs`, `state_manifest_refusal_tests.rs` and
  `connection_vector_permutation_does_not_change_execution_identity` in `state_tests.rs`.
* `state_io_tests.rs` decodes a bare input list and expects the order refusal, which moves to
  `validate_manifest`.

**Re-blessed or rewritten in #1261.** This list comes from searches of `crates/` and `scripts/` at
`2a7a55d3`: for each variant and message that changes, `.image`, the helpers of
`snapshot_bytes.rs`, and snapshot lengths. Nothing was compiled, so the build may still find more.

* The layout: `state_format_golden_tests.rs` (its String connector value goes),
  `state_codec_tests.rs`, `state_engine_version.rs`, the empty-model bytes in `state_tests.rs`,
  `connection_endpoint_cost.rs`, and the readers in `tests/support/snapshot_bytes.rs`, which keep
  the old layout for the frozen fixtures.
* The length: `memory_observations.rs` and `snapshot_fit_tests.rs` expect 8 more bytes after the
  first frame, and now get none. The second also compares the counted length with the snapshot's,
  and pads its exact-cap model with the root `@id`. That is only the model id, which is now cut, so
  it pads the message of an `Assert` block. The exact-cap test in `state_resource_tests.rs` pads a
  String parameter, which now fills only the export. `load_budgets.rs` expects at least six copies
  of a block's name for each port in the length that a load refuses, and the export has five. It
  also quotes the load's message in three places, which then names the export.
* `IncompatibleExecution` becomes `ProgramMismatch`: `state_contract.rs` (two places),
  `composition_identity.rs`, `library_rule_state_continuation.rs`, `state_tests.rs`,
  `state_compatibility_tests.rs`, `state_manifest_refusal_tests.rs` and `state_resource_tests.rs`. A
  test that names the subject also compares two exports. `state_format_golden_tests.rs` keeps the
  error: it refuses another ABI revision.
* A decoded snapshot has no manifest: `state_compatibility_tests.rs`,
  `state_format_golden_tests.rs`, `state_manifest_refusal_tests.rs`, `state_resource_tests.rs`,
  `state_portability_tests.rs` and `state_lowering_tests.rs` use an export or the placement field.
  `state_skipped_total_tests.rs` and `state_restore_validation_tests.rs` edit a decoded image and
  encode it again; they edit the bytes.
* `from_bytes` no longer finds "execution fingerprint does not match its manifest":
  `state_old_layout.rs`, `engine_0_5_0_artefacts.rs`, `engine_0_6_0_artefacts.rs` and
  `state_codec_tests.rs` keep their fixtures and expect another refusal. In
  `state_engine_version.rs`, `version_field_patched_with_a_new_trailer_fails_the_fingerprint`
  becomes a `ProgramMismatch` at restore. PC-038 links it by name.
* Tests that stamp an old snapshot with this version, or compare its bytes or length with today's:
  `reals_previous_time_layout.rs`, `state_previous_time_layout.rs`, `content_id_state_layout.rs`,
  `engine_0_5_0_artefacts.rs` and `engine_0_6_0_artefacts.rs`.
* Dense keys go, with the `durable` and `allow_dense` flags, because the identity covers durable
  keys only. The dense-key test keeps its two refusals and loses its checkpoint.

**Tests for #1262.** Results, snapshots and seed behaviour are unchanged; the memory harness shows
the smaller child.

**Tests for #1278**

* For every fixture of the memory harness, bytes encoded from a checkpoint equal `state_snapshot`
  taken at the same moment: after more frames, on another thread, and after the engine is dropped.
* An allocation census, in both modes: a second capture into the same checkpoint makes no
  allocation. Nor does one into a checkpoint that last held a larger program, and its encoded bytes
  equal the smaller program's own `state_snapshot`.
* The record is never stale. It equals one assembled fresh from the live engine: after a load, in a
  child of a seed, after a `resume` with edits, and after a refused `resume` that is corrected and
  resumed.
* Two children of one seed with different parameters refuse each other's checkpoints. This fails if
  the shared schedule is used as proof.
* A child of another seed, an engine loaded separately, and a hand-built model of the same program
  with another dense order accept the checkpoint.
* Every strict-order check refuses at the build of the record and in the decoder, with one message.
* A refused capture (tainted frame, latched `Stage`, nonzero skipped total, a String parameter past
  the cap) leaves the given checkpoint unchanged, bit for bit. #1261 rewrites the last case, because
  that capture succeeds from then on.
* `docs/benchmarks.md` gains rows for the copy with and without validation.

**Tests for #1261**

* Every row of the refusal tables, each one a refusal that leaves the engine unchanged.
  `every_manifest_field_refuses_deterministically_without_mutating_the_engine` runs once on the
  digest and once on the export's `compare`.
* Two String parameters of one length that differ only past 64 MiB give two identities.
* An export over the cap is refused at load, with the engine unchanged. No model whose export fits
  reaches the snapshot's check, so a unit test runs that check with a smaller cap. After a `resume`
  with a String parameter past the cap, a capture works and only `program_manifest` refuses.
* Every truncation, every single-bit change, and every bound of the hostile input table with a
  trailer made to match. A census shows no allocation before a refusal except its message.
* The length is the same before the first frame, after it and after many, and equals both
  `state_snapshot_len` and the bytes written.
* For every fixture, the export decodes to the same bytes and the record's identity.
* A buffer one byte short, exact and longer. A census of capture plus `write_snapshot`: nothing.
* A frozen 0.13.0 snapshot is refused by its version. A snapshot in the old layout that carries this
  build's version is refused with a typed error.
* The foreign-platform refusal in `pr-gate.yml` still reports `TargetDomainMismatch`.
* Two new rows in the memory table: the controller, and a program the size of an air handler.

Each build updates [state compatibility](../state-compatibility.md) and
[host responsibilities](../host-responsibilities.md) with its change; #1278 adds the second
checkpoint for a host that encodes on another thread. #1261 also updates PC-038 of the
[product contract](../product-contract.md). Its fragments are Breaking (format), Breaking (API) and
migration notes.

## Not saved, and left out

#1261 names five library rules with long windows of real history. Their snapshots stay large until
#1277 sizes the windows from the frame period. Authentication, compression, snapshots of only what
changed, and reading another version's bytes are not part of this.

## Differences from the design answer

1. **A shared schedule does not prove the program.** The prototype in #1278 compared the schedule's
   pointer. `resume` (`params.rs`) changes parameters and keeps the schedule, so two children with
   different parameters share it, and restore must refuse that pair. #1262 as written shares three
   separate parts and does not solve this. #1278 adds the program record if #1262 has not.
2. **The placement must stay in the bytes.** The answer keeps only the model id as text. The refusal
   of another platform, which `pr-gate.yml` tests, and `portability()` read the architecture and OS
   from the manifest. Without the field, such a snapshot would only say that the program differs.
3. **Decoding its own output must not build an image.** The answer keeps that check and also asks
   for no allocation. From #1261 on the check becomes the borrowed walk. What only the manifest
   decoder finds today, its strict orders included, is checked when the program record is built. No
   allocation covers the copy in #1278, and encoding only from #1261 on.
4. **The encoder cannot check block state.** Capture refuses a state that restore would refuse, for
   example a latched `Stage`, and `validate_payload` needs the blocks for that. The check stays in
   the capture, on the engine's thread. The prototype's 1 to 3 µs did not include it.
5. **"No allocation" holds only while there is a previous time,** because of the `init_state`
   comparison.
6. **The skipped total stays after the words,** where it is today, and not with the clock.
7. **#1278 alone costs memory.** To write today's bytes without the engine, the program record must
   hold the whole assembled manifest. #1261 replaces it with the digest and the order.

## Decided

By the design answer of 2026-12-24 on the issues, which also accepts every difference above:

* The capture validates the live state. If #1278 measures a cost that matters for long windows, the
  figure comes back for a decision.
* The load checks the export and the snapshot separately against the 64 MiB cap.
* A `resume` with edits builds the record, and with it the digest, at once.
* The eight bytes of the period are reserved, and #1261 lands before the facade part of #1277.
* #1278 and #1261 ship together. If #1261 slips, #1278 waits with it.
