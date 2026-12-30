# Complete generation-atomic input and output frames

## Status and authority

This is the normative detail of PC-031 in the [product contract](product-contract.md).
**Preparation (PC-032), complete-frame execution (PC-033), shared evaluation core (PC-034), and
frame-only facade contraction (PC-035) are implemented**, and so is the
[slot-indexed execute entry](#current-slot-indexed-execution-api) (issue #444) that submits the
same complete frames by slot through the same core driver. The APIs below supply no
profile selector or stable-product guarantee. The separate [replay record](replay-record.md) defines
the canonical per-accepted-frame encoding. Execution maintainers own
these semantics; host policy remains with the host integrator.

The requirements below describe the sole public execution path of the `oce-api` facade, which has
two entries: named preparation followed by consuming execution, and its slot-indexed twin. Both run
one core driver under the same requirements. “Atomic” means an engine-owned transition under
the ordinary returned-refusal boundary below, not a distributed, persistent or actuator transaction.
The fixed [HostTick v1 profile](execution-profile.md#hosttick-v1) remains unchanged.

## Determinants and executable boundary

A transition is determined by the loaded executable (including effective parameters, schedule and
value domains), compatible entry execution state, the fixed execution profile, model time, and the
complete input values. Completeness closes the external-input determinant set; it does not make a
stateful transition independent of its prior state or imply unrestricted cross-build determinism.

- Every executable boundary input MUST be supplied exactly once unless the executable schema
  explicitly declares an engine-level default or optionality with a deterministic omission meaning.
  An absent declaration means required. An optional input, when supplied, is still subject to
  uniqueness and type validation. An executable with no boundary inputs admits an empty value set
  only after the other acceptance checks pass.
- Completeness is over canonical executable input identities, not every row marked input in today's
  point inventory, and not the union of all internal connector slots. One boundary identity may fan
  out to several consumers; the host supplies it once and the engine resolves all its targets.
  Internal driven connectors and read-only output aliases are not extra host determinants.
- Values MUST match the executable schema's types and declared domains, including enum identity
  and legal enum values where applicable, without lossy coercion through a projection carrier. Point
  rows include internal points and omit strings. Use `io().required_inputs()` for the
  exact executable input set, including enum classes and legal ordinals.
- Type seeds, previously staged values, held stored samples, absent quality metadata and host
  substitutions MUST NOT become implicit defaults. Engine-level optionality is executable schema
  semantics, not permission for OCE to invent sensor quality, freshness or fallback policy.
  Real frame inputs must be finite by default; finite **time** is required under either policy.
- Native preparation and transition MUST use only the supplied values and engine execution
  context, with no storage reads, writes or host callbacks that add hidden input determinants.
  A host or convenience adapter can obtain observations before submission; it owns their coherence
  and quality. “Complete” does not prove simultaneous sampling or physical validity.

## Compatibility and generation roles

These are semantic roles, not proposed public field or type names:

| Role | Meaning and limit |
| --- | --- |
| Loaded-executable context | The engine-local successful load incarnation and the executable it installed. Successful reload invalidates prior prepared frames and resolved references, even when reloading identical bytes or reusing the same point names. |
| Executable IO compatibility | Canonical boundary identities, direction, types/domains, fan-out and explicit omission rules for interpreting inputs and outputs. Equality of authored model names or point counts is insufficient. |
| Accepted-transition correlation | An unambiguous association among an accepted input, its one transition, and its completed output/diagnostics within the compatible run. Equal timestamps identify different transitions; refused submissions consume no accepted-transition position. |
| Replay compatibility and position | The canonical per-frame record carries exact public facts and placement; the host authenticates executable/build/prior-state context and ordered sequence position. Ephemeral load tokens and Engine-lifetime sequence are not serialized. |

A frame or resolved reference MUST be checked against the current loaded-executable and IO context
before mutation; a stale context refuses rather than silently rebinding names. Preparation alone
does not grant permission to commit after reload or after the time guard has advanced beyond the
submitted time. Ordinary failed load retains the prior engine-local context under the existing
in-memory replacement guarantee, and load has no external effect to compensate (it calls no
storage port). Compatibility-changing reconfiguration cannot silently reuse old preparation.

This fence is **not** a deployment generation, lease, authentication token, sensor freshness test,
command authorization or restored actuator ownership. A host deployment identifier cannot replace
the engine check, and a passing engine check cannot replace host admission. Authored/source model,
exported-document and catalog identities retain their distinct roles. Current snapshot executable
compatibility is not proof that a reference belongs to the current successful load incarnation.

Preparation supplies the concrete reference representation and typed refusal surface;
native execution supplies accepted-result correlation. [State continuation](state-compatibility.md)
defines the state bytes, and with them continuation and rewind; the [replay
record](replay-record.md) defines the replay bytes. Future representation choices cannot weaken
these reload and correlation semantics. No snapshot fields, catalog identities or state revisions
change here, and hosts are not asked to parse private snapshot bytes or build another replay format
to fill this gap.

## Prevalidation and refusal matrix

All ordinary refusal conditions MUST be validated before any execution/replay mutation. The whole
candidate is resolved and checked before any input prefix is staged. There is no evaluation to
discover an ordinary input error. Typed error names and deterministic precedence for preparation
are specified below; execution retains this prevalidation boundary.

| Condition | Required outcome before mutation |
| --- | --- |
| No successfully loaded executable | Refuse; an empty engine is not an executable with zero inputs. |
| Pending parameter edits | Refuse until resume; halted alone does not prohibit execution. |
| Unknown or non-input identity | Refuse; do not ignore extra values or treat output aliases/internal driven points as boundary inputs. |
| Duplicate boundary input | Refuse even if both values are bit-identical; do not use first-wins or last-wins. Fan-out is not a duplicate. |
| Missing required input | Refuse; no hold-last, zero/false seed or stored-sample fill-in. Apply only explicit executable omission semantics. |
| Wrong type or declared domain | Refuse the complete candidate, including any otherwise valid prefix. |
| NaN or either infinite Real input value, bounded or not | By default, refuse with `InputNonFinite { path, .. }`; the host substitutes a finite value or holds the frame. Under explicit `Admit`, unbounded inputs accept it and declared bounds must still hold. |
| NaN or either infinite model time | Refuse. |
| Finite model time whose magnitude exceeds `MAX_FRAME_TIME_MAGNITUDE` (`f64::MAX / 4`) | Refuse, whatever blocks the model contains. |
| Finite time below the preceding accepted model time | Refuse. |
| Finite times whose difference from the preceding accepted time overflows (unreachable while restore also enforces the magnitude limit; kept as a defensive check) | Refuse. |
| A sampled clock cannot represent the time, or any positive `Stage` hold satisfies `time + holdDuration == time` | `ModelTimeUnrepresentable` before input binding or writes, even on initial, idle or repeated frames. See [host recovery](host-responsibilities.md#persist-engine-state-outside-the-engine). |
| Stale loaded-executable or IO compatibility context | Refuse frames and references from a superseded successful load; no implicit rebinding. |
| Accepted-frame sequence exhausted | Refuse before staging; never wrap or reset the sequence. |
| Checked execution observes a non-finite Real after admission | Refuse with the first numeric fault; preserve the accepted frame and its clock. |
| All checks pass, including equal finite time | Accept exactly one HostTick v1 transition. |

For **every ordinary refused frame**, the entire observable engine execution/replay image MUST
remain unchanged: model time and monotonic guard; state words; connector image (including staged
inputs); visible outputs and output generation; completed-frame diagnostics; replay identity and
accepted-transition position. Refusal also preserves existing mutation/readiness boundaries, rather
than closing a fresh durable-restore window by staging a prefix. The refusal report describes the
attempt; it does not replace the last completed outcome or masquerade as a completed diagnostic frame.

This guarantee excludes panic, process death, allocation failure, cancellation and concurrency
outside current guarantees. It is not persistence, storage rollback, delivery acknowledgment or an
actuator guarantee. The engine calls no storage port, so it cannot undo earlier host/adapter
operations either. No scheduler, deadline guarantee or universal panic freedom is introduced.

If staging or evaluation unwinds and the host retains the engine, subsequent frames,
`get_output`, `watch` and state capture refuse with `State { source: FrameTainted }` until successful
reload or compatible restore.
The interrupted transition is not rolled back. See [host responsibilities](host-responsibilities.md#native-complete-frames-and-the-host-delivery-boundary)
for recovery, including on a blob target.

## Accepted transition and immutable outcome

One successful complete frame MUST perform exactly one HostTick v1 transition: stage the validated
values, emit the frozen schedule once from entry state/current inputs, then update stateful blocks
once and expose the completed boundary outputs. Model time is finite nondecreasing seconds. An equal
finite timestamp is valid and advances again; it is neither a read nor an idempotent retry. There is
no hidden event iteration, convergence test or repeated evaluation to reach a fixed point.

The accepted output frame MUST be immutable and bound to that accepted input/transition and its
loaded-executable/IO compatibility context. It contains all completed executable boundary outputs
with their identities and types, plus the execution diagnostics belonging to that transition.
Later execution or reload cannot change a previously retained outcome. It is not merely an alias
to a mutable latest-output view, a subset of convenient point rows, or a storage write receipt.

Output and diagnostic ordering and compatibility/sequence semantics MUST support deterministic host
correlation, including two successes at the same time and an intervening refused attempt. Runtime
assertion diagnostics follow the existing **Warning-only** law: warnings do not reject or roll back
a transition, escalate to an Error level, or implement an interlock. Collection covers execution
diagnostics, not load/export receipt history, host quality assessments or persistence/write errors.
Each warning retains its class, executable-local block index, stable cause code, exact message,
model-time bits and level. Both `CompletedFrame::instance_path` and `SlotFrame::instance_path`
resolve the index through that frame's immutable generation of the model's authored IRIs.
An absent IRI stays absent. A reload cannot relabel a retained result; a recompile may renumber
blocks, so compare authored paths across compilations. Wall-clock latency is not replay identity.

Producing or retaining an output frame means computation completed, not that an adapter persisted it
or equipment received it. Execution performs no storage write and has no post-write error path.
External delivery failure remains the host's responsibility and does not relabel a completed frame.
Equal-time resubmission is another transition, not a retry of external delivery.

## Host frame loop

Collect every required observation, call `prepare_frame`, then consume the plan with `execute_frame`.
Missing and duplicate inputs refuse; there is no sparse, last-wins, hold-last or storage-backed
fallback. A host simulation loop supplies each complete frame and owns trace capture. Repeated
loops continue the current engine. Use a fresh load or `RunSeed::fresh_engine` to restart,
or restore a compatible checkpoint to rewind. A loop is not a whole-horizon transaction.

`get_output` and `watch` are explicitly latest-state, non-receipt inspection. They can read internal
points, and load/restore/resume may replace their state without a frame. Read refusal precedence:

1. `State { source: FrameTainted }` before any key lookup, including for `watch(&[])`.
2. `UnknownPoint` for the first unresolved key in caller order.

Only `CompletedFrame` retains committed boundary results and diagnostics. There is no engine
storage-write helper.

The core frame driver, `oce_graph::frame::FrameDriver`, is the sole HostTick v1 implementation:
after its checks it stages, evaluates once and advances the clock and sequence, and the facade (both
its named and its slot entry) and the `no_std` blob entry call it (GitHub #401, issue #444). The
[instrumented core test](../crates/oce-api/src/shared_transition_tests.rs) detects bypass, double
emit/update and entry on refusal. The conformance driver uses complete frames in both
uniform and event-aligned modes; equivalent complete schedules retain bit-exact traces. This does
not claim Modelica event iteration, whole-horizon rollback, durability or host qualification.

## Host and downstream boundaries

Quality, freshness, plausibility, missing-data reaction, NO_EVAL, safe-state selection, scheduling,
wall-clock mapping, persistence, authentication/authorization, deployment fencing, equipment
interlocks and actuation remain [host responsibilities](host-responsibilities.md). NO_EVAL means
not executing, not submitting a fabricated zero frame or calling `halt` as an equipment stop.

Library keeps artifact verification; Studio keeps authoring/translation and simulation integration;
Edge keeps deployment, observation admission, NO_EVAL and command boundaries. Runtime is only an
**additive future M05-PR03 consumer/host qualification candidate**. BOPTEST results would be Runtime
host evidence, not OCE equivalence. No downstream qualification is claimed here.

Tokio, Axum, SQL, HTTP/MCP, drivers, quality/staleness policy, leases, commands and fallback services
stay outside OCE. Consumers use the engine-owned evaluator, snapshot and canonical per-frame replay
contracts; this work does not create a second evaluator, snapshot or replay stack.

## Evidence and remaining acceptance work

The [frame refusal controls](../crates/oce-api/tests/frame_refusals.rs) replace historical gap tests:
omission, duplicates and wrong types preserve the prior image without staging a prefix. The
[purity suite](../crates/oce-api/tests/frame_purity.rs) proves corpus frames are a function of the
loaded bytes and the supplied frames alone, that a missing determinant never reuses a prior value,
and that `oce-api` declares, locks and names no storage crate. The
[Pre profile tests](../crates/oce-api/src/tests/pre_execution_profile_tests.rs) retain the fixed
HostTick recurrence and snapshot continuation evidence. Compiler absence controls cover the default
build (`oce-api` declares no features); they do not qualify downstream consumers. The product checker is still a bounded
traceability/claim-sentinel tool, not proof of semantic compliance.

Preparation evidence below fulfills PC-032; the execution evidence below fulfills PC-033 with
equal-time correlation, retained immutable results and unchanged images on ordinary refusal.
Explicit omission semantics would require a future executable
schema change; none is invented here. The existing HostTick conformance limits and later
cross-platform/replay qualification still apply.

## Current preparation API

`Engine::input_definitions()` returns an owned `Vec<InputDefinition>` in lexical UTF-8 canonical
path order. Each row has `path`, exact native `value_type`, and inclusive `min`/`max` as optional
native `Value`s. This is the represented executable boundary (`external_inputs`), not the point
inventory or discarded source declarations with no executable consumer. A root `hasInput`
declaration that no connection reads is such a discarded declaration: it has no row, a frame naming
it is refused as an unknown input, and the load receipt carries an `unused-boundary-input` warning
whose subject is its expanded `@id`, so a host can detect the omission before preparing a frame.
Every row is required; the current schema has no optionality/default declaration. Fan-out yields
one row. For each end, explicit bounds across the signal, including directly connected
outputs, must agree or loading fails. The agreed bound fills missing values. Integer bounds
remain exact i64 values; only an end still absent after agreement takes its i32 default.
Enum bounds carry the class and legal ordinal endpoints.
No storage carrier, handle or public connector index is involved.

Keys are the expanded identities retained by ingest. The current resolver admits **no input
aliases**: compact names are expanded at ingest, not at submission, and elided child names are not
alternate setters. Output aliases are read-only. An injected-resolver-alias control checks that two
spellings mapped to one logical input cannot defeat duplicate detection. It does not establish a
public alias namespace. String/enum schema handling is total, but no current registry block offers
those signal ports, and no load holds an Enum or String boundary signal (issue #817): the frame
driver's checks for those types are pinned on a hand-built executable in `oce-graph`'s frame-driver
tests, which claim no broader CXF support.

`Engine::prepare_frame(time, &[(&str, Value)])` returns `PreparedInputFrame`. The plan owns exact
values and every resolved target; keys are borrowed only during the call. It is opaque and has no
serialization or public constructor. `Engine::execute_frame` consumes it. Editing a copied definition
does not alter validation. Neither preparation success nor preparation refusal stages a value,
evaluates, calls a storage port, replaces diagnostics,
changes watches/outputs/time, or closes durable-restore readiness. There is no new replay image.

First-cause refusal precedence is:

1. `State { source: FrameTainted }`, then `State { source: NoLoadedModel }`, then `State { source: PendingParameterEdits }`.
2. `NonFiniteTime`, `TimeOutOfRange`, `TimeRegression`, `NonFiniteTimeStep`, then
   `ModelTimeUnrepresentable`, in that order.
3. The lexically first invalid submitted key: `FrameUnknownInput` or `FrameNotInput` (outputs and
   internally driven input points). These errors keep at most 64 UTF-8 bytes, cut at a character
   boundary, and the original key byte count. They do not clone an arbitrary-size submitted key.
4. `FrameDuplicateInput`, then `FrameMissingInput`, each naming the lowest canonical input path.
5. The first canonical input with a bad value: `InputType`, then `InputNonFinite` (only under
   `NonFiniteInputPolicy::Refuse`), then `InputDomain` for that input.

This precedence is independent of entry order. Refusals do not accumulate a report. In
Reference mode with `NonFiniteInputPolicy::Admit`, unbounded Real inputs retain NaN payloads
and infinities. In either mode a declared comparison bound has to hold, so any bound rejects
NaN and finite bounds reject the respective infinity. In the default Checked mode, `Admit`
moves an otherwise admissible non-finite input's refusal from `InputNonFinite` to `OcError::Numeric` with a `NumericFault`
of origin `BoundaryInput { slot }`. To run that input through the equations, select both
`Admit` and Reference. Under the default `NonFiniteInputPolicy::Refuse`, every
non-finite Real value, bounded or not, is refused with `InputNonFinite`, so none reaches a block
through a frame input. The policy covers frame inputs only; non-finite Real parameters are
refused separately, whatever the policy: at load (`non-finite-parameter`) and by `set_param`
(`ParamRange`). A non-finite value a block computes propagates under explicit Reference
execution; the default Checked mode refuses the frame. The policy is host configuration outside run state: it is in no snapshot,
checkpoint or replay record, and it never changes how an accepted frame evolves state. No
equipment policy is introduced for input values. A NaN or infinite `min`, `max` or `nominal` is
refused at load (`non-finite-bound`), so a NaN bound cannot silently empty a domain. So is a
crossed range, `min > max` (`crossed-bounds`, issue #378), whether declared on one node or formed by
a boundary input's declaration together with the child inputs it drives, or by §7.10 propagation;
`min == max` stays legal and admits exactly that value (IEEE-equal signed zeros included). An
undeclared Integer bound counts as the CDL Integer limit, which the frame also applies. Finite
equal time is valid. Time magnitude is bounded by `MAX_FRAME_TIME_MAGNITUDE`: any single
difference of two accepted times is at most `f64::MAX / 2`, and a running sum of rounded steps (an
elapsed-time accumulator or unit-slope integrator) stays finite for fewer than about 3e15
accumulated steps, the remaining factor of two absorbing upward rounding drift. Model maths
applied to time (gains, slopes other than one) is not bounded. Within the range there is no
maximum step. Restore refuses a clock beyond the limit.

The internal `check_prepared_frame` seam checks readiness, incarnation, and current time eligibility
before execution can use resolved targets. It returns `StalePreparedFrame` for a
different engine or superseded load/rebuild, without rebinding names. Successful identical-byte
reload also invalidates. Failed load preserves the previous incarnation. Dirty resume fences before
effective model mutation, even for same-value edits; clean resume and compatible checkpoint/durable
restore alone retain the incarnation. Advancing the clock can still make a retained plan's time
ineligible. A [slot map](#current-slot-indexed-execution-api) carries the same fence and is refused
with the same `StalePreparedFrame` under the same rules. The fence is a retained process-local allocation identity, not a serialized counter,
model name, storage handle, deployment generation or authentication token.

### Preparation costs and evidence limits

For N logical inputs and T total fan-out targets, successful preparation allocates N+2 buffers for
nonempty N: one temporary N-slot reference array, one N-entry plan, and one target array per input.
Values clone without copying String bytes. Retained capacity is N plan entries plus T targets;
zero-input preparation allocates no buffers. Input lookup scans submitted key bytes; value checks
and target copies are proportional to N+T. The load-time schema sorts canonical keys once.
The cooling-only-controller census repeats preparation 128 times, checks exact allocation/byte
formulas and capacities, requires no retained allocation after drop, and has a counter positive
control. This is a synchronous allocation census, not a latency, throughput or general peak-memory
claim. Definition snapshots separately allocate owned metadata.

The [public refusal matrix](../crates/oce-api/tests/prepare_frame_preservation.rs) compares fresh and
advanced stateful snapshots, output/watch values and restore readiness. The
[public ordering tests](../crates/oce-api/tests/prepare_frame.rs) and
[private plan/lifecycle/domain/census tests](../crates/oce-api/src/frame_tests.rs) pin independently
authored expected values and checked-in bit/diagnostic goldens. The nonserialization compile-fail
rustdoc pins opacity and single-use preparation. Removing duplicate detection, dropping a fan-out
tail, coercing integers via f64, changing signed-zero bits or omitting invalidation is detected by
the corresponding assertions. No external Modelica oracle exists for this OCE-specific policy.

## Current execution API

`Engine::execute_frame(PreparedInputFrame) -> Result<CompletedFrame, OcError>` consumes one plan
by value, even on refusal. The plan cannot be cloned, serialized or submitted twice. Preflight
precedence is tainted, unloaded, pending edits, stale incarnation, nonfinite time, time out of range,
regression, nonfinite time step, block-time representability, then `InputNonFinite` for the first
canonical non-finite Real input when the policy in force is `Refuse` (so a plan prepared under
`Admit` cannot execute a non-finite value after a switch), then `FrameSequenceExhausted`.
Preparation has already resolved and validated every input and fan-out target. Execution rechecks
the mutable conditions, without name rebinding: the core frame driver (`oce_graph::frame`) runs the
time checks, then every input's type, non-finite policy and domain against the plan's own targets
(the incarnation token binds the plan to the definitions, so only the policy check can newly
refuse), then sequence capacity.

After preflight, `Engine::with_execution_mode(ExecutionMode::Reference)` stages the entire
plan and evaluates once in place. The host default (`Engine::new()` and `Engine::default()`)
uses Checked execution with the same admission checks and equations. It checks admitted
Real inputs, stages and evaluates in a reserved copy, and
buffers warnings until commit. A numeric refusal identifies the first observation and
leaves the accepted state, sequence, clock and restore window unchanged. A successful
commit advances `prev_t` and sequence, closes durable restore, and exposes the result.
Allocation failure during result capture remains excluded.

`CompletedFrame` is owned, Clone + Debug + Send + Sync, with private fields and read-only
`time()`, `sequence()`, `inputs()`, `outputs()` and `diagnostics()` accessors. Inputs and outputs are `(String, Value)`
pairs; cloning a result gives an independent owned result. Real bits are copied, not normalized by
capture (individual block arithmetic retains its existing numerical policy). No public connector
indices, storage handles, mutable latest-view, schedule or serialized identity are returned.

The output set is the same disjoint union as `Topology.boundary_outputs`: represented elided
root declarations plus lowered pass-through outputs. It is sorted by canonical lexical UTF-8
identity, not source order. Distinct declarations sharing a driver stay distinct; internal driver
paths and the pass-through listing are not appended as duplicate aliases. Undriven source-only
declarations are absent under the existing ingest warning contract. Zero boundary outputs is valid,
including an Assert-only boundary with internal outputs. Inventory and host-selected trace columns are
not the authority for this set.

Sequence starts at one and advances only on a successful native complete-frame commit. It never
decreases or resets in one Engine lifetime, including successful reload, dirty/clean resume,
checkpoint rewind and durable restore. Refusals consume no position. Thus equal-time commits remain
distinct. The private retained `Arc<()>`
incarnation binds each result to its loaded executable/IO and fixed build/profile context without
exposing pointer identity. Sequence is correlation only: not replay position, snapshot generation,
durability, cross-process identity, deployment authority, lease, authentication or freshness.
Neither it nor the result is serialized into existing state/checkpoint bytes. No last-result cache
is added to Engine; the caller owns retained outcomes, which remain unchanged by later operations.

The receipt also retains every accepted canonical boundary input, moving the exact prepared value
and copying the canonical schema path. `replay_record()` captures a separate bounded canonical
record, not a second transition; oversized record capture can refuse after successful execution.
Its [v1 contract](replay-record.md) leaves authenticated order and snapshot sidecars with the host.

### Execution evidence and cost boundary

- [Public success goldens](../crates/oce-api/tests/execute_frame.rs): hand-derived Add, sampled
  delay and equal-time Pre feedback; fan-out, native pass-through bits, lexical/many-to-one
  boundaries and ordered Warning diagnostics. These OCE-specific scenarios are not a Modelica
  event-iteration oracle.
- [Public preservation matrix](../crates/oce-api/tests/execute_frame_preservation.rs) and
  [private preflight controls](../crates/oce-api/src/frame_commit_tests.rs): fresh/advanced
  connector/word/time/output/scratch images, snapshot and checkpoint bytes, watches, restore
  readiness and sequence. Private injection exercises nonfinite/unrepresentable
  time and sequence exhaustion; opaque public plans cannot be forged. The instrumented block
  boundary detects even idempotent double updates. No postcommit ordinary failure is invented.
- [G36 controller](../crates/oce-api/tests/g36_cooling_only_controller.rs): two complete 1,441-row,
  ten-boundary-output runs against the existing independent Tier-A HostTick reference, not
  engine self-output or unrestricted Modelica equivalence.
- [Allocation and latency harness](../crates/oce-api/tests/frame_observations.rs): exact counters
  and positive control, 128 repetitions each of five fixtures. For B nonempty boundary outputs,
  output capture allocates B path buffers plus one pair vector; empty B allocates none. Accepted-input
  retention adds N path buffers plus one N-pair vector for nonempty N, and moves prepared Values.
  Placement capture scans the loaded class set with the state portability predicate. Warnings
  add their owned source/message buffers and a geometrically growing event vector. Staging clones
  only the prepared fan-out values; preparation's separate N/T formula remains above. Existing
   evaluator allocation exceptions remain, and latest-state inspection refreshes after each commit.
  No whole-engine/state copy is charged as result capture. See [measured observations](benchmarks.md#complete-frame-observations)
  for debug/release timing scope; no universal speed or latency-ratio guarantee follows.

## Current slot-indexed execution API

`Engine::frame_slots()` resolves the executable boundary once into an owned `FrameSlots` map, and
`Engine::execute_slots(&slots, time, &[Value]) -> Result<SlotFrame<'_>, OcError>` then commits one
complete frame from one value per input slot (issue #444; the
[replay design note](design/replay.md#decisions), decisions 4 and 14). It is the named path by
position instead of by key: the same core driver checks and commits the frame, so a slot frame
whose `values[i]` is the named frame's value for `slots.inputs()[i].path` refuses with the same
error or commits the same state, outputs, warnings and sequence.

**Slot order.** Input slot `i` is row `i` of `input_definitions()` (lexical UTF-8 canonical path
order); output slot `j` is the `j`-th entry of `CompletedFrame::outputs()` (the same lexical
boundary-output order). Both are the [compiled-schedule blob](compiled-schedule-blob.md)'s I/O
order, so one host-side name→slot table drives the facade and a `no_std` target alike.
`FrameSlots::inputs()` returns the definitions in slot order, `outputs()` the output identities,
and `input_slot(path)` / `output_slot(path)` resolve a canonical identity (exact bytes, no aliases).

**Output types.** `FrameSlots::output_types() -> &[ValueType]` is parallel to `outputs()`: entry
`j` is the exact native type of output slot `j`, the declared type of the connector that drives it
(for a pass-through declared output, the type of the boundary input it copies), fixed at load
(issue #460). It is the type alone, as `InputDefinition::value_type` is for an input: no unit or
bound, and an Enum output is `ValueType::Enum` with its class identity, as in the connector
inventory. For every frame accepted in the load the map was built from, through either
entry, the `j`-th output value has exactly that type, so a host types a comparison, a trace column
or a second executable's boundary before the first frame runs instead of probing one. An executable with no boundary output gives an
empty slice. Reading it does not allocate.

**Incarnation.** The map carries the same process-local load/rebuild fence as a prepared plan:
every successful reload (identical bytes included) and every dirty resume supersedes it, and
`execute_slots` then refuses with `StalePreparedFrame` rather than binding old positions to a new
schema. A map from another engine is stale too. Clean resume, compatible restore and a failed load
keep it. Building a map requires a loaded engine without pending edits, like `input_definitions()`.
The output types belong to the same incarnation as the paths: a superseded map still returns the
types it was built with and is still refused, so a boundary is compared between maps built from
the loads being compared.

**Refusal order.** First cause, every one before any mutation:

1. `State { source: FrameTainted }`, then `State { source: NoLoadedModel }`, `State { source: PendingParameterEdits }`, then `StalePreparedFrame`.
2. `NonFiniteTime`, `TimeOutOfRange`, `TimeRegression`, `NonFiniteTimeStep`, then
   `ModelTimeUnrepresentable`.
3. The value count. A shorter vector is `FrameMissingInput` naming the first absent slot's
   canonical path, which is what the named path returns for the same omission. A longer one is
   `FrameExtraInputs { expected, found }`, the one variant the slot entry adds: the named path has
   no spelling for a value beyond the last slot. The count is checked before any value is read, so
   an oversized vector costs one comparison and no allocation.
4. Per slot in slot order: `InputType`, `InputNonFinite` (only under
   `NonFiniteInputPolicy::Refuse`), then `InputDomain`, each naming the slot's canonical path.
5. `FrameSequenceExhausted`.

The named path refuses unknown, non-input and duplicate keys between steps 2 and 3; positions
cannot express them. A refused slot frame leaves the entire execution image unchanged exactly as a
refused named frame does: model time and guard, state words, connector image (no staged prefix),
latest-state views, sequence and restore readiness.

**Result.** `SlotFrame` borrows the engine: `time()`, `sequence()`, `output_count()`,
`output(slot)`, `outputs()` (an iterator in output-slot order, exact native values) and
`diagnostics()` (the transition's warnings in emission order). It owns nothing, so the next frame,
reload or restore cannot run while it lives, and a host that keeps values copies them out. It is not
a receipt or replay record; a host that needs `CompletedFrame` or `replay_record()` uses the named
path. Sequence, equal-time and restore-window semantics are the named path's.

**Allocation.** Building the map allocates in proportion to the boundary. Once it exists an
accepted slot frame allocates nothing itself: values are cloned into their fan-out targets (a
`Value::String` shares its storage) and the result borrows the engine. The evaluator's documented
exceptions remain (a `CDL.Reals.Sort` wider than 64 inputs). Warning records are reused in place, so
only a frame that emits more warnings, or a longer source or message, than any earlier slot frame
of the engine allocates.

### Slot-indexed execution evidence

- [Dual-entry equivalence](../crates/oce-api/tests/slot_frames.rs): the 46 G36 fixtures' 160-frame
  schedule through both entries, with the same sequence, time bits, output identities and bits,
  warnings and latest outputs after every frame. The [private unit driver](../crates/oce-api/src/tests/word_checks/mod.rs)
  compares the live words on the same histories, including refusals. Both compare snapshot bytes
  every sixteenth frame; the map's order equals the compiled blob's I/O tables. The
  [four-caller dual-path test](../crates/oce-api/src/tests/blob_dual_path_tests.rs) adds the slot
  entry beside the named path, the bare core driver and the blob entry and compares the whole
  `RunState` after every frame and every bad frame.
- [Refusal parity](../crates/oce-api/tests/support/slot_refusals.rs) and [lifecycle cases](../crates/oce-api/tests/slot_frame_refusals.rs): on every fixture, every
  shorter arity, every wrong type in every slot, NaN and both infinities in every Real slot under
  each policy, and every bad time refuse both entries with the same independently derived error and
  leave snapshot bytes unchanged; precedence across classes, lifecycle refusals (no load, pending
  edits, foreign, superseded and dirty-resumed maps) and a quarter-million-cell hostile vector
  refused without allocating. [Private controls](../crates/oce-api/src/frame_slots_tests.rs) inject
  every preflight cause the named path's fault controls use (sequence exhaustion included) and
  require the named path's error and an unchanged image, count one core transition per accepted
  slot frame and none per refusal, and pin warning-record parity and reuse.
- [Census](../crates/oce-api/tests/slot_frames.rs): every frame of the 46 fixtures measured on its
  own with a positive control. On the 64-bit host the six frames that grow warning records total
  20 allocations (2,335 bytes); the other 7,354 frames allocate nothing. Alternating two warning
  sources with 2,052- and 4,100-byte authored IRIs costs no allocations after the first frame,
  including the path lookup.
- [Output types](../crates/oce-api/tests/slot_output_types.rs): for the 46 fixtures and the two
  library rules, each of the 135 output slots is typed before any frame as its document node
  declares it (a `serde_json` walk that shares no engine helper, with a transposition control on the
  ten mixed-type boundaries), and all 21,600 output values of the 160-frame schedule, and the named
  path's first frame, have their slot's type. An empty boundary, pass-through outputs of each
  CXF-reachable type, a reload of identical bytes, a dirty parameter resume, a failed load and an
  allocation-free read are covered there. An Enum or String output cannot be declared at all: no
  load holds an Enum or String boundary signal, detached or attached (issue #817; the
  [private controls](../crates/oce-api/src/frame_slots_tests.rs) pin the refusal and the lexical
  slot order of a boundary declared out of order), so the frame driver's Enum and String checks
  are pinned in `oce-graph` (`crates/oce-graph/src/tests/frame_driver.rs`).

Compile-fail rustdoc pins nonserialization and single-use preparation. The
[compiler controls](../scripts/facade_contract/check.py) check selected facade signatures and
refuse retired entry points. PC-035 covers the frame-only API. Hosted architecture evidence,
downstream qualification, stable release, persistence and equipment claims are separate.
