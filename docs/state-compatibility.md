# State continuation and portability contract

## Authority and scope

This is the execution-maintainer contract for **same-loaded-executable continuation** (PC-038 in
the [product contract](product-contract.md)). Support is bounded to a single qualified build. OCE is synchronous, in-process and database-free. It captures
bytes, not durable storage, a replay log or permission to command equipment.

The separate [canonical replay record](replay-record.md) describes one accepted frame. Optional
start/end snapshot bytes remain sidecars in the host's authenticated ordered envelope; they are not
embedded in a record. Replay reuses this placement policy without relabeling the program identity
as build authority. Neither snapshot format nor execution ABI changes for replay.

State is current/current only, with no N-1 support or conversion between builds (see the
[host fallback checklist](host-responsibilities.md#host-fallback-checklist)). The historical v0.1.0
source pin has no snapshot API.

**A snapshot restores only on the engine version that wrote it** (issue #530). Its header names
that version, and `EngineStateSnapshot::from_bytes` refuses any other with
`EngineVersionMismatch` before it reads anything further, so `restore_state` never sees such
bytes. This is the one comparison OCE makes about where bytes came from, and it is a release
version, not a build identity: two builds of one version, from different compilers, features,
targets or dependency locks, write and accept the same version bytes.

“Same-build” therefore remains a **mandatory host-envelope precondition**, not an OCE comparison.
Before calling `EngineStateSnapshot::from_bytes`, the host authenticates a sealed envelope binding
the exact snapshot bytes to its model, its approved compiled-build/deployment qualifier, freshness
and generation. That qualifier can cover source/dependency lock, compiler, features, target and
codegen qualification. OCE emits, accepts, stores and enforces **no build token**; the engine
version in the header is not one. Pass only the OCE snapshot bytes after approval. A differently
compiled implementation of the same version gives a program the same identity and passes OCE checks;
that is not build qualification. See the [restart checklist](host-responsibilities.md#persist-engine-state-outside-the-engine).

`CompatibilityDescriptor`, package version, catalog metadata tag, diagnostic model ID and canonical
content id are not substitutes for either the host envelope or the program identity. No universal
identity is introduced. Differences in unused catalog entries do not affect this executable;
changes to implementation code with unchanged descriptors belong to host build qualification.

## Capture, parse and restore

| Operation | Contract |
| --- | --- |
| `checkpoint` | Validate loaded state, then copy it into a new process-local checkpoint; compatible restore can rewind. No persistence format or external authority. |
| `checkpoint_into` | The same, into a checkpoint the host already has. Every refusal comes before the first write, so a refused capture leaves that checkpoint bit for bit as it was. A repeated capture allocates nothing ([details](#capture-between-two-frames-encode-elsewhere)). |
| `EngineCheckpoint::to_snapshot` | Encode a checkpoint as the bytes `state_snapshot` would have returned when it was taken, and check them with the decoder before returning. Needs no engine; runs on any thread. |
| `EngineCheckpoint::write_snapshot` | The same bytes, checked the same way, into a buffer the host keeps. Allocates nothing. A buffer that is too short is refused with `BufferTooSmall` and not written to; of a longer one only the first `snapshot_len()` bytes are written. |
| `state_snapshot` | `checkpoint` and `to_snapshot` in one call. Every success can be parsed by this build. No evaluation or storage calls. |
| `state_snapshot_len` | The length of every snapshot of the loaded program, before any capture. It changes only with a load or a resume with parameter edits. |
| `program_manifest` | Export what the program identity stands for, to store once for each program and compare with another program's. Not part of a capture ([details](#the-exported-program-manifest)). |
| `EngineStateSnapshot::from_bytes` | Refuse bytes another engine version wrote, then check every field against its own bound. The bytes hold no names, so whether they fit a program is the restore's question. An unknown execution ABI can parse but cannot restore. |
| `restore_state` | Check readiness, target domain, execution ABI, declared frame period, program identity and payload before one in-memory commit. No evaluation or storage calls. |
| `restore_checkpoint` | Same prepare/commit discipline, without the startup-window restriction. Not a durable-byte bypass. |

A successful load or `RunSeed::fresh_engine` opens the durable restore window.
[`Engine::into_run_seed`](host-responsibilities.md#start-independent-runs-from-one-load)
requires that window to be open, but also requires a pristine engine: a seed reuses the
validated load, not a captured continuation. Accepted frame execution, dirty-parameter
resume, or either successful restore closes it. Snapshot/checkpoint capture, read-only inspection,
frame preparation, refused operations, halt and clean resume do not close it. A successful reload
opens a new window; an ordinary failed reload preserves the prior one. Pending parameter edits
refuse capture and restore before any window check. Restore preserves the current parameter-edit
mode, model identity, IO metadata, admission policy, private frame incarnation and Engine-lifetime
accepted-frame sequence. It replaces connector values, state words, absolute model time, the
previous accepted time and the skipped total only. The previous accepted time is both the
decreasing-time guard and the time every block's next step is measured from: no block stores one
of its own. A preprepared frame still rechecks time at execution. Retained completed
frames remain immutable and are not restored or reissued.

### Capture between two frames, encode elsewhere

A checkpoint holds every connector value, the state words, the clock and a counted reference to the
**program record**: the program's identity and placement, the declared frame period it was built for,
its model id, the order of its connectors in the manifest, and the lengths of its manifest and its
snapshots. The record is built once and
never edited. A load builds it, the children of a run seed
and all their checkpoints share it, and a resume with parameter edits replaces it for its own engine
alone. It holds neither the model graph nor the blocks, and of the authored names only the model id,
so a checkpoint keeps no engine alive and still encodes after its engine is gone.

- **What a capture allocates.** Nothing, while the engine has a previous frame time and the
  checkpoint has held a program at least as large. A larger program grows the two buffers, which
  never shrink. Without a previous time (before the first frame, after a reload or a resume with
  edits, or after restoring state from before a first frame) the check compares the state words with
  freshly initialized ones, and allocates those for the length of the call.
- **What restoring one compares.** An engine that holds the checkpoint's own record takes it at once.
  That is the engine it came from, or another child of the same seed, with no edited resume since.
  Any other engine compares the two declared periods, and then the two identities. So a child of
  another seed, or an engine that loaded the same program alone for the same period, takes the
  checkpoint, with its values put in that engine's connector order. An engine with another declared
  period refuses it with `FramePeriodMismatch`, and one whose parameters or graph differ with
  `ProgramMismatch`. Every restore then makes the payload checks below.

The build of the record assembles the manifest, hashes it and drops it. It makes every check of the
manifest's content that the decoder of an exported manifest makes, with the same words, at offset 0.
A load, and a resume with edits, therefore refuses with `State` a program whose own export would be
malformed. No tracked document reaches that refusal.

**The skipped total** is the model time no block has integrated
([execution profile](execution-profile.md)). A checkpoint and a snapshot carry it beside the
previous time because a run would not continue without it. No call moves it yet, so it is `+0.0`
in every engine, and capture and restore refuse any other bits, `-0.0` included, with
`InvalidBlockState` naming `<engine>`. That stands until the call that skips an interval exists
(decision on issue #1164), so an engine never installs a total it cannot honour.

All **returned** restore errors precede mutation and preserve engine state; the engine has no storage
state to preserve.
Panic, allocation failure, process termination and external host effects are outside this guarantee.
Capture/restore do not create a storage transaction. A later delivery failure cannot undo a frame.
At restored time, another accepted frame is another frame transition, not event iteration.

`SampleTrigger` and the four sampled `Discrete` classes validate **one exact stored index**:
the [periodic sample decision](design/periodic-sample-index.md) at the restored clock.
Even within the bounded tolerance edge, the adjacent index is refused. A six-decimal
`Discrete` origin must be producible by initialization at some start no later than that
clock. This fixes a pre-existing self-refusal at `start = -2^50`, `samplePeriod = 0.3`,
without adding a state word or refusal variant.

## Compatibility and deterministic refusal

A snapshot names its program by a SHA-256 over the whole canonical manifest, so two programs that
differ in any structural catalog, profile, executable, IO, state or target fact have two identities.
A restore compares the declared frame periods, then the identities, then checks the payload against
the loaded program:

| Check / first-cause order | Typed evidence |
| --- | --- |
| Supplied bytes above 64 MiB, before header inspection | `SnapshotTooLarge` with actual and maximum counts |
| Input shorter than a header and trailer; invalid magic; unsupported format | `MalformedSnapshot` / `UnsupportedFormat` |
| Header naming another engine version, before the length, trailer or body is read | `EngineVersionMismatch` with the found and expected versions |
| Inconsistent total length | `MalformedSnapshot` at the body-length field (offset 22) |
| Corrupted header, body or trailer after a valid version and length | `IntegrityMismatch` with computed and carried checksums |
| A body field outside its bound: a declared frame period that is negative, `-0.0`, infinite or NaN, a reserved field that is not zero, a tag, a length, a count, UTF-8, a time, an ordinal of 0, bytes left over | `MalformedSnapshot` with deterministic offset/detail |
| In an exported manifest also duplicate or unordered sections and inconsistent references | `MalformedSnapshot`. An order or a repeated name names the manifest's end; a load, and a resume with edits, make the same checks of their own manifest at offset 0 |
| Restore without a successful load; pending edits; advanced durable target | `NoLoadedModel`, `PendingParameterEdits`, `DurableTargetAdvanced`, in that order |
| Foreign target-bound architecture or OS | `TargetDomainMismatch` before execution compatibility |
| Different execution-state ABI, including a different transition profile | `IncompatibleExecution`, subject `execution-state ABI revision` |
| Another declared frame period, compared bit for bit, or one on a single side; for every program, with a moving window or without | `FramePeriodMismatch` with both periods, `None` where none was declared |
| Another program: any difference in the manifest | `ProgramMismatch` with both identities and both model ids |
| A placement field that contradicts an equal identity, which only forged bytes hold | `IncompatibleExecution`, subject `arithmetic portability` |
| Another number of connector values, or a value of another type than its connector's | `IncompatibleExecution`, subject `connector value count` or the connector |
| Another number of state words, or an ordinal outside its connector's enumeration | `InvalidBlockState`, block `<engine>` |
| A non-finite skipped total | `MalformedSnapshot` at the total |
| A finite skipped total other than `+0.0` | `InvalidBlockState`, block `<engine>` |
| Invalid initialized/pre-first-tick words, clock relationship or class-specific state | `InvalidBlockState` |
| Missing stable authored identities, a String connector or a missing registered state contract when the program record is built | `IneligibleModel` from the load (issue #817), or from a resume with edits, which rolls back; so a loaded model is eligible |

**The declared frame period.** A host can tell an engine how often it runs frames
(`EngineOptions::frame_period`), and every `CDL.Reals.MovingAverage` then keeps only the history
that this period needs (design note `docs/design/declared-frame-period.md`). The period changes how a run
behaves when frames come closer than planned, so a run goes on only in an engine with the same one.
The identity does not cover the period, only the state lengths it gives moving windows. So the period
is compared on its own, before the identity: the refusal then names the cause, and there is one rule
for every program. A checkpoint has the period in its program record, and writes it into the snapshots
it encodes. A host that declares a period for the first time, or changes it, starts its programs cold.

### The exported program manifest

`Engine::program_manifest` returns a `ProgramManifest`: the canonical manifest of the loaded program,
assembled for the call. A host stores one for each program, not one for each snapshot, and finds it
again by `identity()`, which equals the `program_identity()` of the program's snapshots. When a
restore refuses with `ProgramMismatch`, `compare` of the two programs' manifests names the first
difference as `IncompatibleExecution`, with both sides' values.

`ProgramManifest::from_bytes` accepts only the engine version that wrote the bytes, as a snapshot's
decoder does. `compare` looks at the execution-state ABI revision first, which the manifest itself
does not hold. Its order is then portability; referenced enum paths and ordered members; blocks by
canonical key (key, canonical class, algebraic/stateful kind, state revision/length, raw parameter
names and bit-exact typed values, ordered input/output bindings); connectors (key, path, declaration
order, native type, computation unit and quantity); connections; block schedule; connector schedule;
driver map; state-slot offsets/lengths; external input keys; boundary output identities/bindings;
then canonical complete-frame input definitions (path, native type and effective min/max).

These are the facts the identity covers, with the ABI revision and the engine version. The declared
frame period is not one of them, and an export does not hold it.
The input definitions include effective bounds with exact Integer/enum values and Real bits.
Explicit bounds on each end of a signal, including direct outputs, must agree or loading fails.
Only an Integer end still missing after agreement takes its i32 default.
These definitions describe the actual acceptance domain, not lossy
projected-point bounds. Unit/quantity changes affect host interpretation and refuse. Display units and
other non-executing presentation metadata are not compatibility determinants. Model ID is diagnostic
only; changing it alone does not refuse. Parameter edits need a compatible newly loaded target.

Typed variants and structured fields are the host action seam; human-readable subject/detail text
is deterministic diagnostic evidence, not a second versioned machine protocol. Hostile text in
restore incompatibility/state diagnostics is bounded. Do not match error prose to authorize a build.

## Wire revision and integrity

Snapshots and exported manifests follow
[the rule for all stored bytes](host-responsibilities.md#stored-bytes-are-opaque): the layout below
shows what the decoder checks and refuses, and it is not an interface.

The wire is **format revision 1 / execution-state ABI revision 1**, on fixed **HostTick v1**. Both
numbers stay 1 until 1.0.0 (issue #509): a change to the layout is made in place and the vectors
are re-blessed, with no fallback, conversion or decoder that reads two layouts. Any
other format revision returns `UnsupportedFormat`, and any other execution-state ABI revision
refuses at restore. Rollback uses the prior qualified build and its own authenticated state, or a
host-approved cold start—not a header edit.

**The revision numbers do not tell one layout from another; the engine version does.** The header
carries the major, minor and patch of the engine that wrote the snapshot, each a little-endian
`u16`, from the same constant a [compiled-schedule blob](compiled-schedule-blob.md) records
(`oce_graph::blob::ENGINE_VERSION`). A pre-release or build suffix is not recorded, for blobs and
snapshots alike: `0.5.0-rc.1` and `0.5.0` write and accept the same bytes. The decoder accepts
exactly its own version and returns `EngineVersionMismatch { found, expected }` for any other.
It makes that check straight after the two revision fields and before the body length, the
trailer or any body byte, because another version may lay all of those out differently; a
corrupted version field therefore reports the version it now spells, not an integrity failure.
The compiled-schedule blob decoder checks its version at the same point, straight after its
format (issue #535): [which refusal wins](compiled-schedule-blob.md#which-refusal-wins) is one
rule for both artefacts. Nothing relaxes the rule before 1.0.0: there is no range of accepted versions, no optional form of
the field and no reader for a header without it. A version is not a build token, and the host
envelope above still binds bytes to a model, a build and a deployment.

Two values cover the field. The trailer covers every header byte, and the program
identity is taken over the version bytes as well as the ABI revision and the manifest. A
snapshot another version wrote in this layout, with only its version bytes rewritten to this build's,
fails its trailer (`IntegrityMismatch`). With the trailer recomputed too it parses, and a restore
refuses it as another program (`ProgramMismatch`). Neither value has a key: rewriting all three
yields well-formed bytes, which is what the host envelope is for.

**Until 0.14.0 a snapshot carried its program's whole manifest** and a key with every connector
value, behind a fingerprint of the manifest at offset 30 (issue #1261). This build has the declared
frame period there and the program identity behind it, so it refuses such a snapshot as
`MalformedSnapshot` even when the bytes carry this build's version, a fingerprint that covers it and
a matching trailer: at offset 30 when the fingerprint starts with bits that are no period, as about
half of all fingerprints do, and otherwise at the first later field that is outside its bound.

Snapshots of earlier layouts, kept unblessed (`tests/state_old_layout.rs`). None of the three has
a version field: its body length sits at bytes 16..24, so this build reads the low six bytes of
that length as a version and refuses it. A fourth fixture has this build's header and names
another version: `state_engine_0_5_0.hex`, captured on tag `v0.5.0`
(`tests/engine_0_5_0_artefacts.rs`). It is refused with `EngineVersionMismatch` (found 0.5.0).
It holds the same state and the same manifest as this build's capture and export: written by hand in
this layout, each is the other byte for byte. The workspace
moved to 0.6.0 for a change of meaning with no change of snapshot layout (issue #683: a Real
parameter written as an Integer is held as a Real), and the version field is what keeps the two
apart. A fifth is `state_engine_0_6_0.hex`, the snapshot
of `pulse_snapshot.jsonld` captured on tag `v0.6.0` (`tests/engine_0_6_0_artefacts.rs`), refused
with `EngineVersionMismatch` (found 0.6.0). The workspace moved to 0.7.0 so that `SampleTrigger`
can hold an index of any sign in a second state word (issue #835). A sixth is
`state_engine_0_6_0_stage.hex`, the snapshot of one `CDL.Integers.Stage` captured on the same tag
after a firing frame, refused the same way. In 0.7.0 that block's layout and
`state_contract_revision` are unchanged and its words 4, 5 and 6 mean the settled state of a firing
frame (issue #874), so the version field is again what keeps the two apart. (The block's eighth
word, its previous time, went in 0.13.0, issue #1231.)
`state_engine_0_7_0.hex` is the same three-frame `pulse_snapshot.jsonld` recipe captured on
tag `v0.7.0`. The bump to 0.8.0 changes no layout; `tests/engine_0_7_0_artefacts.rs` checks
that decode and host restore both report `EngineVersionMismatch` (found 0.7.0).
`state_engine_0_8_0.hex` repeats that capture on tag `v0.8.0`: `tests/engine_0_8_0_artefacts.rs`
checks the same typed refusal on 0.9.0 and that the target state is unchanged.
`tests/engine_0_9_0_artefacts.rs` checks both properties on 0.10.0 with the same capture
from tag `v0.9.0` (`state_engine_0_9_0.hex`).
`tests/engine_0_10_0_artefacts.rs` repeats the check on 0.11.0 with the capture from tag
`v0.10.0` (`state_engine_0_10_0.hex`). Start fresh state after recompiling (issue #719).
On 0.12.0, `tests/engine_0_11_0_artefacts.rs` checks a frozen release blob and snapshot
for `EngineVersionMismatch` before execution or state replacement.
On 0.13.0, `tests/engine_0_12_0_artefacts.rs` repeats both checks with the capture from tag
`v0.12.0` (`state_engine_0_12_0.hex`) and that tag's blob (`blob_engine_0_12_0.oceb`).
On 0.14.0, `tests/engine_0_13_0_artefacts.rs` repeats them with the capture and the blob of tag
`v0.13.0` (`state_engine_0_13_0.hex`, `blob_engine_0_13_0.oceb`).

**Within 0.13.0 the layout changed twice on `development`**, and no release carries either earlier
form. The Logical timing classes and `Stage` lost their previous-time word (issue #1231); then
the seven Reals classes lost theirs and the snapshot gained the skipped total (issue #1232). All
of them carry a manifest, so this layout refuses them too under this build's version. Four fixtures
under `tests/fixtures/previous_time_layout/` pin it (`tests/state_previous_time_layout.rs`,
`tests/reals_previous_time_layout.rs`).

- `state_unstamped.hex`: revision 1 without the version field, as `development` wrote it between
  the format reset and issue #530; no release did. Refused with `EngineVersionMismatch` (found
  1462.0.0, its body length). Given the six version bytes by hand it fails its trailer, and with
  a recomputed trailer its layout.
- `state_revision_two.hex`: the same state as releases 0.2.0 to 0.4.0 wrote it, numbered format 2
  and ABI 2. Refused with `UnsupportedFormat`; with its format field, or both numbers, edited to 1
  and the trailer recomputed, it is an unstamped header and refuses the same way.
- `state_legacy.hex`: an empty-model vector of the layout before those releases, carrying
  today's two numbers. Refused with `EngineVersionMismatch` (found 114.0.0).

One unstamped header passes the version check: a body whose length, in its low six bytes, spells
this build's version (917,504 bytes for 0.14.0, and none under the byte cap once the patch is above
zero). The body-length field then reads bytes that cannot be the true length, and the decoder
refuses it there (`MalformedSnapshot` at offset 22).

The byte cap is 67,108,864 inclusive, for a snapshot and for an exported manifest alike. Most classes hold a few words, but `CDL.Reals.MovingAverage`
sizes its checkpoint ring from `delta`: 4110 words (about 33 KB) for `delta ≤ 1024 s`, about
`4·delta` words up to 65536 s, and at most 262158 words (about 2.1 MB). A declared frame period `p`
makes it smaller, about `4·delta/p` words and at least 30: half an hour takes 7214 words without one
and 136 at a frame a minute. A model can hold 15
maximum-size windows: a load refuses more than 4,194,304 state words (`StateTooLarge`). The load
also counts the export and the snapshot, each against the byte cap. After it no capture can meet the
cap: a connector takes at most 9 bytes of a snapshot and at least 31 of an export, and the state words
at most 32 MiB. A `String` parameter that a resume lengthens is in the export alone, and only
`program_manifest` can refuse it. Integers and Real/state words are little-endian; Real payloads
preserve all bits, including signed zero and NaN payloads. Strings are length-prefixed UTF-8.
Compound keys sort by complete encoded key bytes (including little-endian lengths/indices), not
Rust numeric or natural string ordering. Named parameter and input-definition paths use UTF-8
lexical order. Schedules and state-slot layout retain execution order/offsets; they are not freely
permutable. Connection vector order is canonicalized; duplicate connections are noncanonical.

Both formats have one frame, a header of 30 bytes, a body and a trailer:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 8 | Magic: `OCESTAT\0` for a snapshot, `OCEPROG\0` for an exported manifest |
| 8 | 4 | `u32` format revision, 1 |
| 12 | 4 | `u32` execution-state ABI revision, 1 |
| 16 | 6 | Engine version: major, minor, patch, each a `u16` |
| 22 | 8 | `u64` body length |

The trailer is the FNV-1a-128 of every byte before it.

A snapshot's body:

| Field | Bytes |
| --- | --- |
| Declared frame period: the bits of the seconds, finite and greater than zero, or eight zero bytes for none | 8 |
| Program identity | 32 |
| Placement: tag 0 for `Portable`; tag 1 and the architecture and OS for `TargetBound`, each a `u32` length of 1 to 32 and the text | 1, or 9 + a + o |
| Model id: `u32` length and text, cut to at most 256 bytes at a character boundary. Only for messages | 4 + n |
| Model time | 8 |
| Previous time: a flag, 0 or 1, and the time, zero without one and otherwise the bits of the model time | 9 |
| Number of connector values, `u32` | 4 |
| Each value: a tag and its payload. Real 0 and Integer 1 with 8 bytes, Boolean 2 with 1, enumeration 4 with a `u32` ordinal | 9, 9, 2, 5 |
| Number of state words, `u64`, and the words | 8 + 8w |
| Skipped total | 8 |
| Reserved flags: zero | 4 |

The values have no keys. They follow the manifest's connector order, which the identity covers, and
the words follow the state slots. Everything that a run changes has a fixed width, so **the length of
a program's snapshots is one number**: the same before the first frame, after it and after any
other. A host can ask for it before a capture (`state_snapshot_len`), and asks again after a load
or a resume with edits, because a parameter can size a block's state.

An exported manifest's body is the model id as in the snapshot, then a `u64` length and the canonical
manifest. Its identity is not in the bytes but computed from them. In the manifest,
connector records end with optional unit and quantity (0 = absent; 1 plus string = present).
After boundary outputs it has a u32 input-definition count; each entry is path,
native type, optional typed min and optional typed max (0 = absent; 1 plus value = present).

**The program identity** is a SHA-256 over the little-endian execution ABI revision, the six
engine-version bytes as the header writes them, then the canonical manifest bytes. Every list there
stands behind its count, every text behind its length and every choice behind its tag, so two manifests
never have the same bytes. The model id, the execution mode, the content id and the declared frame
period are not covered.

FNV-1a-128 starts at offset `0x6c62272e07bb014262b821756295c58d`, XORs each
byte and multiplies by `0x0000000001000000000000000000013b` modulo 2^128. The trailer is an
**accidental-corruption check, not cryptographic authenticity, freshness
or adversarial collision protection**, and the identity says which program, not who wrote the bytes.
Recomputing both can produce well-formed forged bytes.
Host authentication binds exact bytes, not these values.

The decoder of a snapshot walks the bytes once and allocates nothing until every field has passed.
Then it copies the input, and for a target-bound snapshot the two short texts. A refusal allocates
only its message, which is bounded. The decoder of an exported manifest builds the manifest: it bounds
counts, lengths and charged allocation workspace, so a program with very long names can load and
capture while `program_manifest` refuses it with `MalformedSnapshot`. The byte cap is not a
process peak-memory or CPU deadline guarantee. `program_manifest` costs what the program's names and
wires take: do not call it on a hot path. The capture between frames
is `checkpoint_into` a kept checkpoint. OCE owns no filesystem. Truncation tests
model partial durable bytes, not device power-loss resilience or atomic file publication.

## Portability domains and evidence limits

`EngineStateSnapshot::portability()` returns a borrowed, cloneable `StatePortability`:

| Policy | Placement check | Evidence boundary |
| --- | --- | --- |
| `Portable` | No architecture/OS restriction in the current class policy; all other checks still apply. | Native Linux x86_64/aarch64 CI compares a populated portable state vector: across architectures and across debug/release codegen, per PR. This is bounded execution evidence, not every input/program/target. |
| `TargetBound { arch, os }` | Exact capture architecture and OS labels required. | Per PR, CI requires cross-architecture bytes to differ, exercises foreign-target public restore refusal, and compares same-target debug/release bytes. Same target does not mean same build. |

Inspection is not admission: an unknown execution ABI may expose a parsed placement tag but still
refuses restore. Hosts keep encoded bytes intact and never rewrite the tag to move state.

The conservative target-bound set remains exactly 15 classes: `CDL.Reals.Acos`, `Asin`, `Atan`,
`Atan2`, `Cos`, `Exp`, `Log`, `Log10`, `Sin`, `Tan` (each under `CDL.Reals`);
`CDL.Reals.Sources.Sin`; `CDL.Psychrometrics.DewPoint_TDryBulPhi`,
`SpecificEnthalpy_TDryBulPhi`, `WetBulb_TDryBulPhi` (each under `CDL.Psychrometrics`);
and `CDL.Utilities.SunRiseSet`. Any participating target-bound class binds the executable. The
list is the per-class `target_bound` flag in `oce-blocks` (`oce_blocks::class_is_target_bound`,
`CatalogEntry::target_bound`), part of each class's signature in a
[compiled-schedule blob](compiled-schedule-blob.md); the facade reads that flag, so there is one
list.

The [per-PR native strict-bit matrix](strict-bit-evidence.md) covers only 21 Linux signal cases on
pinned rustc/libm in four native architecture/codegen cells. It is not an arbitrary-input
guarantee, mathematical oracle or macOS qualification. It therefore does **not** relax this state-placement policy. Local macOS
passing tests do not supply the hosted Linux evidence or broaden either variant's claim.

No hash-collection iteration order reaches the snapshot bytes, or any other output a host or a
golden observes. `std`'s `HashMap` and `HashSet` iterate in an order seeded per thread from the OS,
so an order that leaked would differ between two runs on the same build and target. The state image
is built from the schedule, block and connector arrays of the `no_std` core crates, which contain no
hash collections at all (clippy's `disallowed-types` and `tests/core_crates_hash_free.rs` refuse
one). The `std` crates keep hash
maps for lookup, and every place one is iterated either sorts first or cannot affect what is emitted;
`clippy::iter_over_hash_type` is denied workspace-wide, so a new `for` loop over one needs a stated
reason. `tests/hash_order_independence.rs` loads all 46 G36 fixtures and the resolver-contract
document on 20 fresh threads, each with independently seeded hashers, and requires identical
export bytes, content id, load and export diagnostics, input definitions, schedule, frame outputs
and snapshot bytes after four frames. A harness control proves a seeded `HashMap` order differs
between those threads, so the comparison cannot pass by reusing one seed.

## Continuation of published Library rules

`tests/library_rule_state_continuation.rs` runs two fault rules from open-control-library through
the durable path exactly as a host would: `state_snapshot`, a host-envelope approval stand-in,
`EngineStateSnapshot::from_bytes`, a freshly loaded engine and `restore_state` inside the startup
window. The CXF graphs are unedited copies and the vectors are the Library's scenarios in the
`oce/vectors/v1` format (`tests/fixtures/library_rules/`):

- **AHU-0016** (simultaneous heating and cooling): a `Logical.TrueDelay` persistence timer of 900 s.
- **AHU-0004** (excessive operating-state changes): `Integers.Change` into an `Integers.OnCounter`,
  read every 300 s by a `Discrete.Sampler` and compared with its value an hour earlier, held by
  twelve `Discrete.UnitDelay` stages; a 3600 s `Logical.TrueDelay`; and a second output,
  `yWindowValid`, that is true only while the count covers a full hour with no sample skipped.

For all 20 scenarios, a restart after load and after every tick, and a chained restart after every
tick, reproduce the uninterrupted run bit for bit: every boundary and internal output, and the full
canonical state bytes. Named restarts land mid-dwell (AHU-0016 at 480 s, half way through the
delay) and inside partly filled or draining windows (AHU-0004 at 900, 3000, 7800 and 11400 s); a
cold start at the same point diverges in every case, so the restored state is load-bearing. On a
60 s cadence, restarts also land between two sample instants, where the counter holds a change that
the sampler has not read. The uninterrupted run also meets every Library expectation window. No
block in either rule loses state across a restart. Neither rule holds a `Reals.MovingAverage` any
more, so the same restarts also run over an engine-owned counter that does
(`tests/fixtures/moving_window_count.jsonld`).

The restarts are also held to notice a lost state word. The `state_words` module sets each state word
of each stateful class in these programs (`Integers.Change`, `Integers.OnCounter`,
`Discrete.Sampler`, `Discrete.UnitDelay`, `Logical.TrueDelay` and `Reals.MovingAverage`) to 0 in a
capture, one at a time, and a restart has to refuse the capture or give another output or warning.
In the Library's schedules some words are 0 from start to end, or tell only what another word tells
too, so further runs join them: a clock that starts at 86,400 s, a counter of held levels, a counter
whose reset is high except at a sample instant (`Logical.Sources.SampleTrigger`, walked as well), a
delay that expires within its tolerance, a ring that a declared frame period makes small enough to
wrap, and frames close enough to coalesce checkpoints. While a window still
needs its start time or the time of a checkpoint, the state contract refuses a capture that lost it.
Only the slots that no checkpoint has reached in the larger ring are left out; the smaller ring is
walked slot by slot.

Restore continues **model time**; it does not decide what a gap in that time means. If the first
frame after a restart arrives later than one tick after the snapshot, the restored blocks treat the
gap as elapsed time: a satisfied `TrueDelay` counts the outage toward its delay, and
`MovingAverage` holds the last input before the snapshot over the whole gap (with that counter, one
state change seen at the last frame before a one-hour gap reads as twelve, and one seen at the first
frame after it counts once). `IntegratorWithReset`, `TimerAccumulating`, `Derivative`,
`LimitSlewRate` and an active `Ramp` likewise respond to that last input over the whole gap, and
`PID` and `PIDWithReset` to that last error: a long gap ends with the output at a limit unless the
error was near zero, and with the integral settled behind it.
AHU-0004 watches its own sample instants: a gap that skips one clears
`yWindowValid` and the alarm. The same frames would do the same in an
engine that never restarted. What an outage means is the host's choice, and
[host responsibilities](host-responsibilities.md#keep-the-time-base-of-a-continued-engine-contiguous)
lists the three ways to go on.

## Evidence map

- `tests/state_contract.rs`: public inspection, changed bounds/units/quantities and
  signed-zero/equal-time continuation against a hand-derived Boolean recurrence.
- `tests/state_engine_version.rs`: the header's version field against the package version and
  the blob header; byte-identical capture and restore on the same version; refusal of a
  consistent snapshot that differs by patch, minor or major only; a patched version field failing
  the trailer and then, resealed, the restore as another program; every bit of the field, every
  truncation and the precedence against magic, format, length, trailer and body; no allocation on
  that refusal; the host's decode-then-restore path stopping at decode, with a restoring control.
- `src/tests/state_skipped_total_tests.rs`: every skipped total but `+0.0` refused by both
  restores and by capture, in both execution modes, on a running and a fresh engine, with the
  target's bytes and restore window unchanged; non-finite totals refused by the decoder
  (`src/tests/state_body_refusal_tests.rs`).
- `tests/state_previous_time_layout.rs`, `tests/reals_previous_time_layout.rs`: blobs and
  snapshots of the two earlier 0.13.0 layouts. The blobs are refused by `ClassSignatureMismatch`
  under an unchanged content id; the snapshots by `MalformedSnapshot`, with and without the total;
  then, their state written by hand in this layout, by `ProgramMismatch`, with the block's state
  length named by the comparison of the two manifests, the target unchanged. The state of a model
  that lost no word is this build's capture byte for byte.
- `tests/state_old_layout.rs`: three snapshots earlier layouts wrote, none with a version field,
  refused at that field or by format revision; the repeatable capture recipe of the two
  populated ones, and the connector values and state words it leaves, read out of both.
- `tests/engine_0_5_0_artefacts.rs`: the snapshot release 0.5.0 wrote of the same recipe state,
  sound in every respect and refused by its version field, from `from_bytes` and on the host's
  restore path; written by hand in this layout, equal to this build's capture and its manifest to
  this build's export; and refused by its trailer, then its layout, when only the version bytes are
  edited or everything that covers them is recomputed.
- `tests/engine_0_6_0_artefacts.rs`: the snapshot release 0.6.0 wrote of a model with a
  `SampleTrigger` (issue #835), sound in every respect and refused by its version field, from
  `from_bytes` and on the host's restore path, and by its trailer, then its layout, when only
  the version bytes are edited. Unlike the 0.5.0 file it is not this build's capture in another
  layout: written by hand in this one it is refused with `ProgramMismatch`, the manifests differ
  at the trigger's state length, one word then and two now, and this build's capture of the same
  state is eight bytes longer. Its second snapshot, of a `Stage` after a firing frame (issue #874),
  is sound and refused by its version field too; treated the same way it is another program whose
  block has another state length, eight words then and seven now (issue #1231: the block no longer
  stores its previous time).
  Its first seven words, written into this build's capture, differ from it in words 4 and 6
  alone, and the block's state contract refuses them with `InvalidBlockState`, because the
  condition word (the firing frame's own, 1) is not the condition of the other words.
- `tests/engine_0_13_0_artefacts.rs`: the snapshot release 0.13.0 wrote, refused by its version, and,
  with everything that covers the version recomputed for this build's, refused by its layout, with
  and without the skipped total, the target unchanged.
- `tests/sample_trigger_negative_start.rs` and `src/tests/word_checks/sample_trigger_negative_start.rs`: a capture before `t = 0` restores and continues bit
  for bit, and a resealed snapshot whose `SampleTrigger` region holds another index, no
  `started` flag or an unknown flag bit is refused with `InvalidBlockState`.
- `tests/stage_settled_state.rs` and `src/tests/word_checks/stage_images.rs` share
  `tests/support/stage_histories.rs`: resealed `Stage` snapshots must satisfy settled equality,
  deadline and stage/threshold checks. Among previously accepted regions, exactly those with
  a positive hold and true settled condition now fail capture and restore (`InvalidBlockState`,
  #1051). This includes genuine latches at either sign, even recoverable ones. Both signed-zero
  holds and false conditions retain their prior checks. A refused restore leaves the target
  available for a valid retry. After 28 days offline, the `Stage` fixture here and the
  `Timer` and `IntegratorWithReset` cases (accumulation and rising-edge reset) in
  `src/tests/state_family_tests/offline_continuation.rs` match uninterrupted execution
  bit for bit on the named, Checked slot, Reference blob and Checked blob paths.
  See [host recovery](host-responsibilities.md#persist-engine-state-outside-the-engine) and the
  [validation order](design/restored-clock.md).
- `tests/checkpoint_observations.rs`: for the frame harness's five fixtures in both modes, a
  checkpoint's bytes equal `state_snapshot` at its moment after more frames, on another thread and
  without its engine; a repeated capture, and one into a checkpoint that held a larger program,
  makes no allocation.
- `tests/snapshot_length.rs`, `tests/snapshot_buffer_allocations.rs`: one length before the first
  frame, after it and after many, equal to `state_snapshot_len` and to the bytes written; a buffer
  that is too short, exact and longer; no allocation in a capture and its writing into kept memory;
  and no allocation in a refusal of `from_bytes` but its message.
- `src/state_checkpoint_tests.rs`: every refused capture leaves the given checkpoint unchanged bit
  for bit; restores into a sibling, a child of another seed, a separate load and the same program
  under another dense connector order, both ways; refusals between children with different
  parameters and one shared schedule; and nothing of an engine kept alive.
- `src/tests/state_frame_period_tests.rs`: a snapshot and a checkpoint of another declared period
  refused in every direction, none declared and one unit in the last place included, with and
  without a moving window, before the identity and after the platform and the ABI, the target
  unchanged; the children of a seed and a resume with another window keep the period and have a fresh
  load's layout; a run restored in the middle of its window, and one whose window has warned, go on
  bit for bit, the second without a second warning.
- `src/state_program_tests.rs`: the record equals one built from the live engine after a load, in
  a child, after an edited resume and after a refused one that is corrected; every strict order of
  the manifest refuses at the record and in the decoder with one message, the first in the bytes
  first.
- `src/tests/state_manifest_refusal_tests.rs`: a change of every manifest field, refused by the
  identity at a restore and named by the comparison of exports or refused by their decoder; repeat
  typed diagnostics, full snapshot/checkpoint before/after images and retained lifecycle fences; the
  program record refuses a deliberately injected noncanonical producer image.
- `src/tests/state_restore_shape_tests.rs`: an equal identity over another number of values or
  words, a value of another type and an ordinal outside its class, each refused with the target
  unchanged.
- `src/program_manifest_tests.rs`: every truncation and every bit of an export, with and without a
  matching trailer; the bounds of its lengths and counts; the lifecycle refusals of the call.
- `src/tests/state_format_golden_tests.rs`, `state_tests.rs`, `state_io.rs`: independent full
  codec construction, checked byte/identity goldens and hand-assembled domain encoding.
- `src/tests/state_codec_tests.rs`, `state_body_refusal_tests.rs`, `state_resource_tests.rs`,
  `state_restore_validation_tests.rs`: every truncation boundary, every single-bit change, every
  bound of the body under a matching trailer, exact cap and one-past, block-state
  refusals and decode/capture resource checks.
- `src/tests/state_portability_tests.rs`: all 15 actual target-bound class captures, independent
  arch/OS refusals, and artifacts consumed by the unchanged hosted state matrix.
- `tests/hash_order_independence.rs`, `tests/core_crates_hash_free.rs`: snapshot bytes and every
  load, export and frame output identical across independently seeded hashers, with a harness
  control; no hash collection in the four `no_std` crates.
- `tests/library_rule_state_continuation.rs`: durable restart of two unedited Library fault rules
  (persistence timer, sampled change counter) at every tick, chained and mid-dwell, against an
  uninterrupted run, with cold-start divergence controls and typed refusals on advanced or foreign
  targets. The `MovingAverage` restart evidence is its `moving_average_window` module, over the
  engine-owned counter `tests/fixtures/moving_window_count.jsonld`.
- Existing continuation, family, lifecycle and Pre suites retain complete-frame continuation and
  current warning/state semantics. These tests qualify OCE boundaries, never host compliance.
