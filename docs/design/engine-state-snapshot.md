# Copying and storing an engine's state

**Design note for [#1278](https://github.com/jscott3201/open-control-engine/issues/1278) and
[#1261](https://github.com/jscott3201/open-control-engine/issues/1261).** A host that embeds the
engine copies a running engine's state in one short step, and turns the copy into bytes later, on
any thread. The bytes hold the state and a fixed-size program identity, not the authored names, so
their length follows the state.
[#1262](https://github.com/jscott3201/open-control-engine/issues/1262) (children of a seed share
more of the program) comes first.

The note starts from the design answers of 2026-12-24 on both issues. "Differences from the design
answer" lists where the code asks for something else. It was written from the code at `8291f152`
(workspace version 0.13.0). Nothing was built, run or measured for it. Figures come from the issues
and from [benchmarks](../benchmarks.md), as marked. This note changes no code, golden or published
claim.

## Today

`Engine::state_snapshot` and `Engine::checkpoint` both assemble the whole execution manifest, clone
a key for every connector value, and sort. `state_snapshot` then encodes, and decodes its own output
into a second image, which the snapshot keeps beside the bytes. For the 213-block controller,
[benchmarks](../benchmarks.md#engine-child-and-snapshot-bytes) records a 381,055-byte snapshot, a
capture of 12,236 allocations and 4,388,176 bytes, and 1,091,407 bytes held. #1278 gives one-off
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
| Program record | `Arc` to an object that is never edited: the identity, the model id, the placement (portable, or architecture and OS), the connector order (a permutation from manifest order to dense order) and the two counts |

The program record holds neither the graph nor the blocks. So a checkpoint keeps no engine alive, a
host can drop the engine and still encode, and `resume` can still edit an unshared graph in place.
The seed holds the record and each child counts a reference to it.

**Capture into an existing checkpoint.** `checkpoint_into` runs today's refusals, then
`validate_payload` on the live state, and only then copies into the buffers it was given. A refusal
leaves the earlier capture as it was: it can be the host's only recovery point after `FrameTainted`.
The buffers grow when a program needs more room and never shrink, so one checkpoint can serve many
instances. From the first accepted frame on, a capture into large enough buffers allocates nothing.
Before that frame, `validate_payload` allocates a fresh `init_state` image to compare with. `Clone`
copies the buffers; today it shares an `Arc`, and a shared image would make the next capture
allocate.

**Encoding.** `to_snapshot` reads only the checkpoint, so it runs without the engine and on any
thread. `EngineCheckpoint` and `EngineStateSnapshot` must both be `Send + Sync`. `guards.rs` pins
that for `Engine` and `RunSeed`, and #1278 adds these two. `state_snapshot` becomes the two steps in
one call. In #1278 the bytes do not change.

**Restoring a checkpoint.**

| Target | Program check | Then, always |
| --- | --- | --- |
| The same engine or another child of its seed, with no edited `resume` since | The same program record: accepted without comparing content | `validate_payload` against the target's blocks, the clock limit, and in Checked the finite-value check |
| Child of another seed, or another load, of the same program | Different records: the identities must be equal. Values map through both connector orders; words copy directly, because the slots are part of the identity | The same |
| Any engine whose parameters or graph differ | Refused with the program mismatch error | Not reached |

In #1278 there is no digest yet: two different records compare the manifests they hold with
`compare_manifests`, and today's errors stay.

A process-local checkpoint has no version, placement or byte checks, as today. The execution mode
stays outside the identity: a Reference checkpoint restores into a Checked engine, and `oce-replay`
tests that. The model id stays outside it too, which a test in `oce-api` pins.

## The bytes (#1261)

All integers are little-endian. The format and ABI revisions stay at 1. The fixed fields add up to
132 bytes.

| Offset | Field | Bytes |
| --- | --- | --- |
| 0 | Header, as today: magic 8, format 4, ABI 4, engine version 6, body length 8 | 30 |
| 30 | Declared frame period: place reserved for [#1277](https://github.com/jscott3201/open-control-engine/issues/1277). Until then zero, and anything else is refused | 8 |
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

The period's encoding belongs to #1277's note. Here only its place and its rule are fixed: it is
checked before the identity, and a mismatch is its own typed error.

**Order.** Values follow the manifest's connector order: today's sort by encoded key bytes
(`state_key_order.rs`). The manifest lists the connectors in that order with their types, and the
identity covers the manifest, so an equal identity fixes which value is which. Words follow the
state slots, which the manifest also lists.

**Length.** Connector types, word count, placement and model id are fixed when the program loads,
and the previous time always takes its bytes. So the length cannot change while the program runs. It
can change only at a load or at a `resume` with edited parameters, because an editable parameter can
size a block's state. A host asks for the length again after either.

A String value has no tag. No CXF port can be a String, so only a hand-built model can have one, and
it is refused as `IneligibleModel`.

## The identity

The digest is SHA-256 over the ABI revision (`u32`), the engine version (three `u16`) and the
canonical manifest bytes: exactly what today's `fingerprint` covers. The bytes go straight into the
hash and are never held, as in `content_id/encode.rs`, which already uses `sha2`. The content id
cannot serve: since #1236 it no longer covers the state layout. The model id, the execution mode and
the declared period are not covered.

**When it is computed.** At load, where `check_durable_snapshot` assembles the manifest already and
drops it; the seed passes it on. Again in a `resume` with edited parameters. Never in a frame, a
capture, an encode or a restore.

**Does a parameter change cost scan time?** No frame, capture or encode pays for it. Parameters
change only through `halt`, `set_param` and `resume(&mut self)`. That `resume` runs on whichever
thread holds the engine, which may be the scan thread, but no frame can run during it, and it
already rebuilds every block, allocates new state and restarts the run. The digest adds one manifest
assembly and one hash. The prototype's 0.8 ms for a whole `checkpoint` is the nearest figure; the
build measures the real one. The digest is computed inside the rebuild, so an error takes the
existing rollback. A `resume` without edits computes nothing.

## Every refusal, and where it goes

"Mismatch" is one new variant, `ProgramMismatch`, with both identities and both model ids. The
detail that `IncompatibleExecution` gives today comes from the manifest export (below).

**Findings of `compare_manifests`.** Each is a difference in the manifest bytes. All twelve manifest
fields are written, every list and string has a length, and the decoder refuses any manifest that
does not encode back to the same bytes. So two different manifests never have the same bytes.

| Finding today | After #1261 |
| --- | --- |
| Arithmetic portability | `TargetDomainMismatch` on another platform, checked first as today; otherwise mismatch |
| Enum class path, members, count | Mismatch |
| Block key, class, kind, count | Mismatch |
| Block state revision, block state length | Mismatch |
| Parameter name, value (by bits), count | Mismatch |
| Block input and output bindings, and their counts | Mismatch |
| Connector path, declaration order, type, unit, quantity, count | Mismatch |
| Connections | Mismatch |
| Block schedule, connector schedule, driver map | Mismatch |
| State slots | Mismatch |
| External inputs, boundary outputs | Mismatch |
| Input definition path, type, minimum, maximum, count | Mismatch |

**Checks of `prepare_restore` and `validate_payload`.**

| Check today | After #1261 |
| --- | --- |
| Architecture and OS of a target-bound snapshot | Stays first, read from the placement field |
| ABI revision | Stays `IncompatibleExecution`, before the period and the identity |
| Execution fingerprint | Becomes the identity comparison |
| (new) Placement field differs from the target's own although the identities are equal | `IncompatibleExecution`, arithmetic portability: only forged bytes reach it |
| Connector value count; value type | Stay `IncompatibleExecution`, against the target program |
| Connector key missing or duplicate | Cannot occur: the bytes hold no keys, and the count is checked |
| Enum ordinal, state word count | Stay `InvalidBlockState`, against the target |
| Time finite; previous time bit-equal to it; skipped total `+0.0`; time within `MAX_FRAME_TIME_MAGNITUDE` | Stay `InvalidBlockState` |
| Words before the first frame equal `init_state` | Stays |
| Each block's `validate_state` | Stays |
| Checked: every restored number finite | Stays `Numeric` |

**Every `EngineStateError` variant.**

| Variant | After #1261 |
| --- | --- |
| `NoLoadedModel`, `PendingParameterEdits` | Unchanged for capture and restore; the length call and the export return them too |
| `FrameTainted` | Unchanged: refuses a capture, and a restore clears it. A checkpoint taken earlier still encodes |
| `DurableTargetAdvanced` | Unchanged, `restore_state` only |
| `NotPristine` | Unchanged, and not a restore check |
| `IneligibleModel` | Found when the identity is computed, at load. A capture has nothing left to find, except the state contract check in `validate_payload` |
| `SnapshotTooLarge` | Stays for the bytes `from_bytes` is given, as a guard on encoding, and for the export. A longer String parameter no longer blocks a snapshot |
| `UnsupportedFormat`, `EngineVersionMismatch`, `IntegrityMismatch` | Unchanged, in the same order |
| `MalformedSnapshot` | Stays for the new fields. Its checks of the embedded manifest move to the export's decoder |
| `TargetDomainMismatch` | Unchanged |
| `IncompatibleExecution` | Kept for the rows above and as the result of comparing two exports |
| `InvalidBlockState`, `Numeric` | Unchanged |
| `ProgramMismatch` (new) | Identities differ |
| `BufferTooSmall` (new) | The caller's buffer is shorter than the snapshot |

**Would the digest alone accept something that restore refuses today?** No program difference: equal
digests mean equal manifest bytes, short of a SHA-256 collision. But the digest says nothing about
the payload, so every payload check above stays. One check moves. Today `from_bytes` compares values
and words with the manifest beside them. Without a manifest it cannot, so it accepts some forged
bytes that it refuses today, and `restore_state` refuses them before it changes anything. Neither
the digest nor the trailer authenticates; the host's sealed envelope still does that.

## Hostile input

`from_bytes` walks the bytes without allocating. Only when every row has passed does it make its one
allocation, a copy of the input. A refusal allocates only its bounded message. Every read goes
through `Reader::take`, which checks the remaining length, and every sum and product is checked, so
no input can panic.

| Read | Bound | Checked |
| --- | --- | --- |
| Whole input | 64 MiB, and at least the header and the trailer | First |
| Magic, format, ABI, engine version | Fixed bytes; another version stops here | Before the body length is read |
| Body length | With header and trailer, exactly the input length | Before the trailer |
| Trailer | Must match | Before any body field |
| Period | Eight zero bytes until #1277 | On reading |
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
between. A host that sizes those three has bounded the whole capture, not only its output.

**The manifest export.** `program_manifest` assembles the manifest on request, for a host that wants
to know what changed. A host stores it once for each program, not with each snapshot.
`ProgramManifest` is `Clone + Send + Sync` and has `identity()`, `model_id()`, `as_bytes()`,
`from_bytes()` and `compare(&other)`. `compare` returns today's `IncompatibleExecution` with today's
subjects. The export has its own header with the engine version, and another version is refused. Its
decoder is today's bounded manifest decoder with its allocation budget. A snapshot gains
`program_identity()` and `model_id()`, so that a host can find the export that belongs to it.

## Who reads the names out of the bytes today

No leverage crate, command or benchmark in this repository does. `oce-replay` stores snapshots whole
in its canonical trace and counts their length against `max_trace_bytes`. The CLI's replay JSON
prints the raw bytes. A trace with snapshots therefore changes and gets shorter. `oce-bind`,
`oce-author` and `oce-cadence` only restore or compare, and `oce-verify` does not read them. Four
places are affected:

* `EngineStateSnapshot::portability()` reads the manifest. It reads the placement field instead.
* The snapshot's `Debug` prints a block count, which goes. The connector count stays.
* `scripts/quantity-evidence/capture.rs` hashes the snapshot under the key `manifest`. The hash
  still moves with the manifest, through the identity. It should hash the export instead.
* `scripts/connector-evidence/check_post.py` reads fixed offsets, but only in outputs of engines
  0.11.0 and 0.12.0. It stays.

## Order of pull requests

| Pull request | Works afterwards | Re-blessed |
| --- | --- | --- |
| #1262 | Children share the schedule, the I/O inventory and the load metadata | Nothing |
| #1278 | Capture into a kept checkpoint, encoding on any thread, today's bytes | No format fixture. Capture peaks in `connection_endpoint_cost.rs` |
| #1261 | The new bytes, the length, the caller's buffer, the export | `state_format_golden_tests.rs`, the empty-model bytes in `state_tests.rs`, the byte readers in `tests/support/snapshot_bytes.rs`, `connection_endpoint_cost.rs`. The format golden loses its String connector value |

The 46 G36 and 433 provenance goldens hold no snapshot, so none of the three moves them. The frozen
fixtures of older layouts stay as they are, and so does the reader for them. #1261 changes a format,
so it needs the workspace at 0.14.0; the first format change after v0.13.0 makes that step, and
[#1212](https://github.com/jscott3201/open-control-engine/issues/1212) is expected to be it.

**Tests for #1262.** A child's results, snapshots and seed behaviour are unchanged; the memory
harness shows the smaller child.

**Tests for #1278**

* For every fixture of the memory harness, bytes encoded from a checkpoint equal `state_snapshot`
  taken at the same moment: after more frames, on another thread, and after the engine is dropped.
* An allocation census: a second capture into the same checkpoint makes no allocation, in both
  modes; so does one into a checkpoint that last held a larger program.
* Two children of one seed with different parameters refuse each other's checkpoints. This fails if
  the shared schedule is used as proof.
* A child of another seed, and an engine loaded separately, accept the checkpoint. So does a
  hand-built model of the same program with another dense order.
* A refused capture (tainted frame, latched `Stage`, nonzero skipped total) leaves the given
  checkpoint unchanged, bit for bit.
* The existing refusal tests pass unchanged. `docs/benchmarks.md` gains rows for the copy with and
  without validation.

**Tests for #1261**

* Every row of the refusal tables, each one a refusal that leaves the engine unchanged.
  `every_manifest_field_refuses_deterministically_without_mutating_the_engine` runs once on the
  digest and once on the export's `compare`.
* Every truncation, every single-bit change, and every bound of the hostile input table with a
  trailer made to match. A census shows no allocation before a refusal except its message.
* The length is the same before the first frame, after it and after many, and equals both
  `state_snapshot_len` and the bytes written. The memory harness's relation "the first frame adds
  8 bytes" becomes "adds nothing".
* A buffer one byte short, exact and longer. A census of capture plus `write_snapshot`: nothing.
* A frozen 0.13.0 snapshot is refused by its version. A snapshot in the old layout that carries this
  build's version is refused with a typed error.
* The foreign-platform refusal in `pr-gate.yml` still reports `TargetDomainMismatch`.
* Two new rows in the memory table: the controller, and a program the size of an air handler.

Each build updates [state compatibility](../state-compatibility.md) and
[host responsibilities](../host-responsibilities.md) with its change, and #1261 also PC-038 of the
[product contract](../product-contract.md). The fragments for #1261 are Breaking (format), Breaking
(API) and migration notes.

## Not saved, and left out

* **Real history.** #1261 names five library rules with long windows. Their snapshots stay large
  until #1277 sizes the windows from the frame period.
* **The first capture.** It allocates its buffers, and before the first frame also the `init_state`
  image.
* **Authentication, compression, snapshots of only what changed, and reading another version's
  bytes** are not part of this.

## Differences from the design answer

1. **A shared schedule does not prove the program.** The prototype in #1278 compared the schedule's
   pointer. `resume` (`params.rs`) changes parameters and keeps the schedule, so two children with
   different parameters share it, and restore must refuse that pair. #1262 as written shares three
   separate parts and does not solve this. The proof is one program record, replaced by every
   successful `resume` with edits. #1278 adds it if #1262 has not.
2. **The placement must stay in the bytes.** The answer removes the manifest and keeps only the
   model id as text. `check_target_domain` and `portability()` (`state.rs`) read the architecture
   and OS from that manifest, and `pr-gate.yml` tests the refusal. The digest covers both, so
   without the field a snapshot from another platform would only say that the program differs.
3. **Decoding its own output must not build an image.** The answer keeps that check and also asks
   for no allocation. Today's check allocates a second image (`EngineStateSnapshot::from_bytes`). It
   becomes the borrowed walk above. So the promise of no allocation covers the copy in #1278, and
   encoding only from #1261 on.
4. **The encoder cannot check block state.** Capture refuses a state that restore would refuse, for
   example a latched `Stage`, and `validate_payload` needs the blocks for that. The check stays in
   the capture, on the engine's thread. The prototype's 1 to 3 µs did not include it.
5. **"No allocation" starts at the first accepted frame,** because of the `init_state` comparison.
6. **The skipped total stays after the words,** where it is today, and not with the clock. The tests
   that read the end of a snapshot then need no change.
7. **#1278 alone costs memory.** To write today's bytes without the engine, the program record must
   hold the whole assembled manifest. #1261 replaces it with the digest and the order.

## Open points

1. **Where the live state is validated.** Recommendation: in the capture, as in difference 4. If
   #1278 measures a cost that matters for long windows, bring that figure back before moving the
   check to the encoder, where a bad state would be found too late to refuse the capture.
2. **The 64 MiB count at load.** Today it covers names and state in one snapshot. Recommendation:
   check the export and the snapshot separately, each against the same cap. A model whose manifest
   fits, but not together with its keyed values, would then load. The fragment says so.
3. **The digest in `resume`: at once, or on first use.** Recommendation: at once, so that no later
   capture has a hidden cost. Measure it in #1261.
4. **The period field.** Recommendation: reserve the eight bytes here and let #1277's note define
   them, "not declared" included. If #1277 lands first, it adds the field to today's layout and
   #1261 moves it.
5. **Release.** Recommendation: no release with #1278 and without #1261, because of difference 7.
