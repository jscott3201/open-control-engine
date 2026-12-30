# Status and roadmap

The [README](../README.md) shows how to try and embed the engine. This page
summarizes each version, [how to upgrade from 0.13.0](#move-from-0130-to-0140)
and what each planned milestone is for.
[`CHANGELOG.md`](../CHANGELOG.md) lists released changes with PR or commit references, and the
design notes and crate READMEs linked below hold the detail.

## How work is planned

Work is planned in Linear and cut into issues, and
[GitHub Issues](https://github.com/jscott3201/open-control-engine/issues) is the public mirror of
them. In Linear, a milestone gathers the issues of one release. A release is a `v0.x` git tag
cut from `main`. Larger releases and milestone close-outs get a GitHub Release, with the tagged
changelog as the notes. The v0.3.0 to v0.7.0 pages were backfilled with a summary and a link to
the section ([cutting a release](ci-and-the-gate.md#cutting-a-release)).

Nothing is published to crates.io. The facade package is `oce-api`, which a host depends on
through git, pinned to a tag or exact commit. `open-control-engine` is a name reserved for a future umbrella
release, not a current alias. A host may also pin the eight leverage libraries at an exact commit,
at its own risk. They are outside the 1.0 API freeze, except `oce-cadence`, and
[crates a host may link](facade-contracts.md#crates-a-host-may-link) says what may change in each.

## Milestones

| Milestone | Goal | State |
| --- | --- | --- |
| **M1a** Portable core: cleanup | Pure `Engine`, dead crates and ledgers removed, two CI lanes, native determinism and strict-bit matrices | Released as v0.3.0 |
| **M1b** Portable core: `no_std` | Core four build `no_std + alloc`; math through `libm`; hash-free core; the **OCEB** compiled-schedule blob (encoder in `oce-api`, decoder in `oce-graph`, byte-stable across architectures); a `no_std` execution entry that never links `oce-cxf` or `oce-api`; a bare-metal gate cell with a size budget over `thumbv7em`, `riscv32imac` and `wasm32`; QEMU execution nightly | Released as v0.4.0 |
| **M2** Authoring layer | `oce-author`: one typed authoring model with strict-JSON and text forms, a validator that runs before the engine sees anything, and a deterministic emitter to CXF | Released as v0.5.0 |
| **M3** Verification product | Canonical content id, the vector format, an `oce-verify` replayer with receipts and a mutant score, a funnel-style tolerance mode, on the `oce-replay` historical replay crate | Released as v0.6.0 ([below](#v060-the-verification-product-m3-december-2026)) |
| **0.7.0** Correctness and reader hardening | An interim milestone between M3 and the next two (owner decision of 2026-12-02): one staging hazard, one start-time divergence, a dwell expiry that came a frame late on some clocks, and the CXF reader hardening left open when M3 closed | Released as v0.7.0 ([below](#v070-correctness-and-reader-hardening-december-2026)) |
| **0.8.0** Post-0.7.0 clock tolerance | Pulse edges, the first full moving-average window and periodic sample instants on clocks that round a frame short of a boundary | Released as v0.8.0 ([below](#v080-clock-tolerance-december-2026)) |
| **0.9.0** API pass | Settle execution defaults, port and warning identities, and construction of public types before the bindings wrap them | Released as v0.9.0 ([below](#v090-the-api-pass-december-2026)) |
| **M3b** Registry and library integration | Fetch and verify bundles by id, replay observations, check the library nightly and reuse validated loads | Released as v0.10.0 ([below](#v0100-registry-and-library-integration-m3b-december-2026)) |
| **0.11.0** Correctness pass | CXF input checks, memory and CPU bounds, commissioning false passes, `Stage` clock and state checks, conformance bounds and CLI file safety | Released as v0.11.0 ([below](#v0110-correctness-pass-december-2026)) |
| **M8** Semantics | Semantic records, physical and trend metadata, connector agreement and offline Brick binding | Released as v0.12.0 ([below](#v0120-semantics-and-site-binding-m8)) |
| **0.13.0** Host helpers | The frame driver's step, content IDs that leave out state layout, frame cadence and continuity helpers, the time of the last accepted frame and the bind request contract | Released as v0.13.0 ([below](#v0130-host-helpers-december-2026)) |
| **0.14.0** Held inputs | Continuous blocks answer the input that a frame holds exactly, at any frame period; smaller snapshots, a declared frame period, verification in Checked execution and bind inputs that the host provides | Released as v0.14.0 ([below](#v0140-held-inputs-december-2026)) |
| **M5** Python | `oce-py` wheels over `oce-api`; replay and receipts from a notebook | Paused until after the 0.20.0 facade pass |
| **M4** WebAssembly | `oce-wasm` over `oce-api`, a TypeScript package and browser demo | Paused until after the 0.20.0 facade pass |
| **1.0** API freeze | Settle the facade including semantic records and inventory; establish a `cargo public-api` baseline. The baseline includes `oce-cadence`; the other leverage crates stay outside the freeze ([crates a host may link](facade-contracts.md#crates-a-host-may-link)) | Planned |
| **M7** Composite lowering | Composites first-class on import, with canonical lowering order and leaf names chosen so a composite has the canonical content id of its flattened form (the id already ignores order), so the library ships reusable routines | After 1.0 |
| **M6** Reference host | `oce-host`: cadence, staleness limits, the non-finite policy, degraded mode and safe-state outputs as tested code; BOPTEST client and a Docker runtime | After 1.0 |
| **M9** BACnet device image | One `no_std` image that is a BACnet device: compiled sequence inside, boundary points as objects, MS/TP or B/IP outside, over rusty-bacnet | After 1.0 |

After 0.14.0 the planned order is one declaration per block class, with refusals for
parameter values outside the limits that the source classes declare (0.15.0,
[#1140](https://github.com/jscott3201/open-control-engine/issues/1140)), event iteration (0.16.0,
[#1200](https://github.com/jscott3201/open-control-engine/issues/1200)), time events and feedback
loops (0.17.0), language coverage (0.18.0), loading a sequence that is split across several
files (0.19.0, [#1301](https://github.com/jscott3201/open-control-engine/issues/1301)) and a facade
pass before the API freeze (0.20.0). The Python and WebAssembly
bindings follow the facade pass. 1.0 has no date.

Mechanical Muse is a deprecated prototype. Its historical fixtures retain their provenance.
A [separate successor application](https://github.com/jscott3201/open-control-engine/issues/1012#issuecomment-7781551965)
follows Engine 1.0. Pre-1.0 interfaces stay independent of any one application.

Sequences, routines and their test vectors live in the separate
[open-control-library](https://github.com/jscott3201/open-control-library); this repository keeps
only the minimal conformance corpus.

## Released

### v0.14.0: held inputs (December 2026)

A continuous block carries its state over the time between frames, where the engine has no
value of its input. Since Engine 0.14.0 eight classes take the input of a frame to hold until the next
one and solve their equations exactly for it: `IntegratorWithReset`, `MovingAverage`,
`TimerAccumulating`, `Derivative`, `LimitSlewRate`, `Ramp`, `PID` and `PIDWithReset`
([inputs held between frames](execution-profile.md#inputs-held-between-frames)). Their outputs
differ from 0.13.0. OpenModelica 1.27.1 agrees with them at every frame compared, within
5.2e-10 at a solver tolerance of 1e-12
([evidence](verification-evidence.md#inputs-held-between-frames-against-openmodelica)). The
integral of a PID settles behind a limit at any frame period
([#1132](https://github.com/jscott3201/open-control-engine/issues/1132)).

A state snapshot holds the state and an identity of its program instead of the program's names,
so its length follows the state and is known before a capture. A capture and its bytes can go into
memory that the host keeps, and `Engine::program_manifest` exports the names
([state compatibility](state-compatibility.md)). A host can declare how often it runs frames, and
a moving window then keeps only the history that this period needs
([what to declare](host-responsibilities.md#time-is-host-supplied)). `oce verify` replays every
scenario in Checked execution too, and `oce fetch` asks for a receipt that records it. A bind
request has a table, `host.provided`, for an input that the host computes
([inputs with no building point](../crates/leverage/oce-bind/README.md#an-input-with-no-building-point)).

Content IDs and the profile label `HostTick-v1` did not move. Version 0.14 still accepts some wrong
parameter values: for the rates of `LimitSlewRate`, the period of `VariablePulse` and the
hysteresis of the comparison blocks
([known limits](host-responsibilities.md#parameter-values-that-are-checked-from-0150)).

See the [0.14.0 changes](../CHANGELOG.md#0140---2026-12-26) and the
[upgrade checklist](#move-from-0130-to-0140).

The [README walkthrough](../README.md#verify-a-library-bundle) fetches AHU-0016 from Library
v0.4.1, stamped by Engine 0.14.0.

### v0.13.0: host helpers (December 2026)

Engine 0.13.0 carries the helpers an embedding host needs first.
[`oce-cadence`](../crates/leverage/oce-cadence/README.md), a `no_std` crate with no
dependencies, gives the nominal instant of each frame and places a late clock reading.
`FrameContinuity` computes the flag that reads false when a scheduled observation was
missed, and `ClockCheck` finds a stamping clock that lost time
([frame continuity](host-responsibilities.md#frame-continuity-is-host-computed)).
Its golden instants are checked bit for bit on x86_64, aarch64 and macOS arm64, and the
crate joins the 1.0 API freeze. `Engine::last_frame_time` reads the model time of the last
accepted frame. `oce-bind` ships a [request schema and fixtures](../crates/leverage/oce-bind/README.md#write-a-request),
and a request now names each source by path and digest alone.

The frame driver computes each frame's time step once and hands it to every block, so
the classes that keep time store no previous time. A content ID no longer covers how a class
stores its state: every ID moved once, and a later layout change moves none. Conditional
guards accept the Boolean parameter expressions of CDL §7.7.1. Equality on Boolean,
String and Real values, and a feedback loop through a continuous block with no discrete
block on it, are refused at load.

See the [0.13.0 changes](../CHANGELOG.md#0130---2026-12-21) and the
[upgrade checklist](#move-from-0120-to-0130).

At this release the engine's own test copies of two Library rules, AHU-0004 and AHU-0016,
dated from the Engine 0.9.0 era, so the `oce-cli` replay gate compared the receipt it issues
for each rule with the Library's own receipt by spec ID, pass result and body, and left out
every content ID. Engine 0.14.0 replaced them
([#1235](https://github.com/jscott3201/open-control-engine/issues/1235)). The README walkthrough of
this release fetched AHU-0016 from Library v0.3.1, stamped by Engine 0.13.0.

### v0.12.0: semantics and site binding (M8)

Use [`oce points --all` and `oce doc`](README.md#inspect-the-interface) to
trace a required input to its connectors, units and supporting records. A
requested point list describes what to install or trend. It can be empty
even when the engine needs readings on every frame.

[`oce bind`](README.md#choose-a-site-point) checks candidate points offline.
For example, a valve command and position feedback may both use percent.
Their units alone cannot tell you which signal the rule needs. A content ID
identifies the executable graph, not the site, the evidence behind a mapping
or permission to drive equipment. Recheck those separately.

See the [0.12.0 changes](../CHANGELOG.md#0120---2026-12-17) and the
[upgrade checklist](#move-from-0110-to-0120).

#### Library binding qualification

At Library commit `d660aa337ed784a5001d821b86db4b6e6847fa55`, the
[independent consumer check](https://github.com/jscott3201/open-control-library/blob/d660aa337ed784a5001d821b86db4b6e6847fa55/docs/design/binding-exchange.md#qualification-against-engine-2fc24871)
used Engine commit `2fc248710b028aa5656e33e05a996dbf603b7d40`.
The Library froze expected answers before running the producer and kept them
out of its inputs. All 565 input decisions and 249 plan verdicts matched,
including refusals. Of those 249 cases, 246 used the CLI and three used the
native declaration interface for `Mode`, which the wire catalog lacks.

These were synthetic sites at two development commits. The comparison does
not qualify a building or another revision. The request layout has changed
since: a source no longer carries a commit (issue #1237), so Engine 0.13.0
refuses that corpus's requests as `invalid-request/malformed`. Library v0.3.1
pins Engine `00ee4ddd` (0.13.0) and [ran its 161 requests again](https://github.com/jscott3201/open-control-library/blob/v0.3.1/docs/design/binding-exchange.md#qualification-against-the-pinned-engine)
with the new rows: every request moved and every answer body stayed
byte-identical. At v0.12.0 the [AHU-0016 walkthrough](../README.md#verify-a-library-bundle)
instead replayed a released Library v0.3.0 bundle with a receipt stamped by
Engine 0.9.0; it now uses Library v0.4.1.

### v0.11.0: correctness pass (December 2026)

The [correctness pass](https://github.com/jscott3201/open-control-engine/issues/1013)
rejects malformed CXF keys, identities and port roles and bounds more of the work of
parsing expressions, constructing blocks and reporting diagnostics. The
[CXF memory measurements](host-responsibilities.md) cover repeated array listings
and table growth through import and facade load. They are not a proven maximum.

Commissioning excludes gaps from tolerance bands and checks unsampled `aligned-grid`
steps over full holds. A host with a known trend refresh interval can set `maxGap`;
otherwise the last value still holds to `stop`. `Stage` refuses frames where a positive
hold rounds away and rejects affected latches on capture and restore. On Unix,
`oce fmt --write` still needs exclusive access: exchange and rollback are not guaranteed.

[Upgrading from 0.10.0](../CHANGELOG.md#0110---2026-12-14) requires recompiling blobs
from source and starting with fresh state. Recheck canonical IDs and affected receipts:
bare `-0` on a Real now gives positive zero and prefix-qualified quantity IRIs expand.

### v0.10.0: registry and library integration (M3b, December 2026)

[M3b](https://github.com/jscott3201/open-control-engine/issues/984) connects the engine to the
library's generated index. The library reached L5 at v0.2.0. `oce fetch` resolves a bundle by
id at one commit, checks its provenance and file digests, and replays its graphs and mutants
before writing a new directory. `oce replay` takes CSV observations and prints a per-tick JSON
trace or the canonical replay bytes.

The [library canary](ci-and-the-gate.md#library-canary) checks the library's `development` tip
nightly and on dispatch. Its first live run replayed 139 bundles, 1,885 scenarios and 501
mutants without drift. The library pins the engine; the engine does not pin the library.

`Engine::into_run_seed` lets a host start independent runs from a pristine load with
`RunSeed::fresh_engine`. The verifier now loads the subject once per vector document. Hosts
[upgrading from 0.9.0](../CHANGELOG.md#0100) must rebuild compiled blobs from source and start
with fresh state: a 0.9.0 blob or snapshot is refused with `EngineVersionMismatch`.

### v0.9.0: the API pass (December 2026)

The [API pass](https://github.com/jscott3201/open-control-engine/issues/935) settles the surface
that bindings and the reference host will wrap. A host now starts in Checked mode: a live
non-finite result refuses the attempted frame and preserves the last accepted state for retry.
Reference execution remains available explicitly. Rebuild compiled blobs from source and start
a fresh run rather than restoring a 0.8.0 snapshot. The [upgrade notes](../CHANGELOG.md#090)
cover the canonical OBC §8.6 port names, coded warnings and required vector `code`, diagnostic
excerpts and constructor changes.

The authoring layer now preserves conditional declarations and connections, and `port`
statements can set per-instance numeric `min` and `max`. Of the 46 G36 documents, 40 now
round-trip through both authoring forms with their committed content IDs. The engine also
rejects conflicting port claims at nested boundaries, detects a wire driving a frame input,
and refuses reads, frames and state capture after an interrupted evaluation until recovery.
The native comparison and blob round trip now exercise `Stage` holds alongside the G36 corpus.

### v0.8.0: clock tolerance (December 2026)

This interim release covers the three timing decisions the dwell-expiry change left open
(tracking issue #928). No CXF reader-hardening issue landed in the milestone.

- **Pulse windows.** `Sources.Pulse` and `VariablePulse`'s cycle window count a frame just short
  of a rising or falling edge as on that edge. The rising edge is included and the fall is
  excluded; the tolerance is capped by both the high and low portions of the cycle (GitHub #920,
  issue #910; [pulse lattice](execution-profile.md#pulse-lattice)).
- **The first full moving-average window.** `Reals.MovingAverage` measures elapsed time from
  the start of its first window and switches divisors on the frame that completes it. Once it
  divides by the full window, it stays there, including on a negative clock moving toward zero
  (GitHub #927, issue #909; [design note](design/dwell-expiry-tolerance.md#422-the-first-full-moving-average-window-issue-909)).
- **Periodic samples.** `SampleTrigger`, `Sampler`, `ZeroOrderHold`, `FirstOrderHold` and
  `UnitDelay` use the clock spacing at the sample boundary for the index and first-frame tests.
  Restore validates the same index and accepts the rounded start origin a sampled `Discrete`
  class wrote. The stored index changes meaning, so the workspace moved to 0.8.0 first: a
  compiled blob or snapshot from `v0.7.0` is refused with `EngineVersionMismatch` (GitHub
  #926, issue #923; GitHub #929, issue #919; [periodic sample boundaries](design/periodic-sample-index.md)).

A host that adds its frame step (`t += dt`) can accumulate more error than the timing rules
cover. For periodic samples the host must supply a clock in the
[resolvable domain](host-responsibilities.md#time-is-host-supplied): in the error band at a tolerance edge
either decision is permitted; outside the domain an admitted run keeps a monotone index and
resumes bit-identically from its own snapshot, but the sampling frame is unspecified.

The register still holds seventeen divergences (eleven open, six resolved); only the first-frame
note on the already resolved `DVG-000014` changed. One existing `Logical.Sources.Pulse` output
changed at its falling edge and two Unix-time pulse cases were added. There are now 431 Tier-A
provenance records; all 46 whole-sequence fixture traces are byte-identical to v0.7.0. The engine
and the golden generator also raised their `serde_json` floor to 1.0.157 for RUSTSEC-2026-0649,
-0650 and -0659 (GitHub #925, issue #922). [`CHANGELOG.md`](../CHANGELOG.md#080) names the
re-blessed files and the frozen upgrade fixtures.

### v0.7.0: correctness and reader hardening (December 2026)

An interim release between M3 and the next two milestones, M3b and the API pass (tracking
issue #877). Running classes against OpenModelica found three places where the engine answered
differently from the pinned Modelica source; each was fixed under an owner ruling, and the CXF
reader was hardened where M3 had left it open.

- **`SampleTrigger` before `t = 0`.** The block fires its instants on the whole lattice
  `mod(shift, period) + k · period`, negative `k` included, as the pinned `SampleTrigger.mo`
  does; it holds a second state word, which moved the workspace to 0.7.0 (standing rule 10) and
  resolved `DVG-000014` ([design note](design/sample-trigger-negative-start.md)).
- **`Integers.Stage` stores its settled state.** In a frame where its `when` fires, the block
  stores what its own equations settle to, so a hold of one frame follows its input as
  OpenModelica's does on every NaN-free run of its pilot (`DVG-000015` resolved). A hold off the
  frame grid is an accepted limit, `DVG-000016`; `holdDuration = 0` loads with a warning, advice
  in the authoring layer; and a restore refuses a `Stage` state the block cannot have written
  ([design note](design/stage-settled-state.md)).
- **One tolerant expiry rule for the dwell-time classes.** `Stage`, `Timer`,
  `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `TrueHoldWithReset`, `Proof` and
  `VariablePulse` decide that a duration has run within a rounding tolerance of its end, so a
  whole-frame dwell on a clock whose period is not a power of two ends on its intended frame
  despite rounding; a clock that adds its period from a large start time keeps a rate error the rule
  does not cover (`DVG-000017` resolved; [design note](design/dwell-expiry-tolerance.md)).
- **The CXF reader.** In the v0.7.0 search at the 8 MiB admission, the highest observed
  read peak was about 186 MB, compared with about 413 MB in the v0.6.0 search. Neither
  search established an upper bound. A member written twice anywhere in a document and a
  `@context` map that binds a term twice are refused at parse; a term rebound to a different IRI
  across the maps of a `@context` list is refused by the import, though `parse_document` still
  reads it; and a nested composite port is refused where a disabled port that meets it has a
  side the importer cannot tell, or where two disabled blocks claim the port it meets
  ([host responsibilities](host-responsibilities.md),
  [CXF composite subset](cxf-composite-subset.md)).

The divergence register holds seventeen entries: eleven open (ten accepted limits and
`DVG-000013`) and six resolved ([execution profile](execution-profile.md),
[`TESTING.md`](../TESTING.md)). Every batched engine gate row ran green first-hand on
`development` across the release, the last at its tip. No existing golden of the fixture and
provenance goldens changed and none of the 46 whole-sequence traces moved: the new goldens are
added cases, which `MANIFEST.txt` lists. The bump re-blessed the
version bytes of the blob and receipt fixtures, and moved the content ids and blobs of the three
G36 fixtures that hold a `SampleTrigger`, whose outputs did not move.
[`CHANGELOG.md`](../CHANGELOG.md#070) lists the refusals a document author meets and the
breaking type changes of `oce-cxf`.

### v0.6.0: the verification product (M3, December 2026)

M3 gives one first-party way to say whether a sequence does what its tests say. It ran in
parallel with M2 from v0.4.0 on, and v0.5.0 shipped its first part; v0.6.0 completes it.

- **Historical replay.** `oce-replay` drives the engine frame by frame from recorded or scripted
  inputs (columnar arrays, a bounded CSV reader, step lists) under an explicit missing-sample policy
  and records a columnar, bit-exact trace, on the facade's slot-indexed execute entry
  ([replay note](design/replay.md)).
- **Canonical content id.** `Engine::content_id` names a loaded sequence by the SHA-256 of a
  canonical encoding of its flat graph, the same whatever its authored order, JSON spelling or
  instance namespace, and the blob header carries it ([content-id note](design/content-id.md)).
- **Vectors, receipts and mutant scores.** `oce-verify` reads a vector set (`oce/vectors/v1`: one
  clock, constant and step inputs, expectations over windows of ticks or a diagnostic at one tick),
  binds it to a CXF subject, replays each scenario on a fresh engine, compares exactly (a Real by its
  bits) and issues a receipt whose id is the same for every run of the same inputs. Mutant mode
  scores how many deliberately broken copies of the subject a set's vectors catch. Every run is held
  to four work budgets, checked when the set is bound. `oce verify` runs it all from the command
  line, and the in-repo replay gate runs that binary over both library rules on every leverage and
  engine pull request ([vectors note](design/vectors.md), [work budgets](design/vector-work-budget.md),
  [`oce-verify` README](../crates/leverage/oce-verify/README.md)).
- **Tolerance mode.** `oce_verify::funnel` is a port of LBNL funnel whose curves print as the
  pinned `pyfunnel==2.1.1`'s do, byte for byte, on funnel's own test set and a hostile set, with the
  `aligned-grid` envelope beside it. Vector windows can ask for a tolerance (`within`, `of`, a `when`
  mask and the set's `envelope`), judged under either envelope.
- **Commissioning verifier (OBC §12).** All seven parts are in: the test-spec and point-mapping
  readers, the closed unit table `units/v1`, the trend sources, the vendored Building 33 trends, the
  bind and run, the comparison and the commissioning receipt, and the `oce verify --commission` verb
  ([commissioning note](design/commissioning.md)). On a synthetic trend perturbed by 0.1 K, zero
  tolerances fail and the stated band passes: the M3 gate row "Tolerance mode checked". Its worked
  example runs one day of LBNL Building 33's trends; the verdict is `fail`, about a transcription
  of the vendored sequence, and
  [Verification and evidence](verification-evidence.md#commissioning-on-recorded-data-the-building-33-day)
  sets out what that does and does not show.
- **Structural diff.** `oce-diff` compares two authoring models or two loaded CXF documents and
  returns what changed as sorted data (`oce-diff/1`), with a bounded rename pass and text and
  Markdown renderings, and says whether two compiled blobs are the same; `oce diff` puts it at the
  shell
  ([diff note](design/diff.md), [`oce-diff` README](../crates/leverage/oce-diff/README.md)).
- **`oce id`, `oce check` and `oce import`.** `id` prints a file's canonical content id, `check` the
  load report a vector set or a commissioning spec binds to, and `import` turns a flat CXF document
  into the authoring form ([`oce` README](../crates/leverage/oce-cli/README.md),
  [check note](design/check.md)).

Each bullet links the design note that decided its part. Two more M3 notes settle a narrower
question: [the funnel on window-relative time](design/funnel-window-time.md), and the
[conformance kit for external CXF emitters](design/conformance-kit.md), whose build its last
ruling moved out of M3.

Against the milestone's gate (tracking issue #456): every vector of the two in-repo library
rules replays through the built `oce verify` to its golden receipt; the in-repo reference
mutants of AHU-0016 score as the vectors note reads them; the four OpenModelica exact-bit cases
pass exact, a perturbed synthetic trend fails at zero tolerance and passes within its stated
band, and the funnel differential (funnel's own cases, a hostile set and the Building 33 day)
is byte-equal to pyfunnel as printed under `%.16g`. The receipt format is pinned by golden, in
place of the agent harness the last row deferred. The "ids agree" row moved to M3b with the
registry (owner decision of 2026-11-09).

Event timing was checked against OpenModelica along the way and changed where the owner ruled
([reset timing](design/reset-timing.md), [pulse event inputs](design/pulse-event-inputs.md)),
and the CXF reader and the load were hardened against hostile input throughout: bounded memory
and work at load, and a typed refusal for each malformed construct found.

### v0.5.0: the authoring layer (M2, November 2026)

A person or an agent writes a sequence without touching JSON-LD. `oce-author` holds one typed
authoring model and builder with two forms that carry exactly it: a strict-JSON wire form with a
pinned JSON Schema, and a terse text form with a hand-written parser that gives one typed refusal
per malformed construct, a canonical printer and an idempotent `fmt` that keeps every comment. A
two-stage validator reports every catalog-level defect before an engine sees the sequence, then
loads the emitted bytes in a throwaway engine and maps every diagnostic back onto the model; the
deterministic emitter writes flat CXF; and the importer reads the in-subset library CXF (31 of the
34 in-subset library fixtures round-trip to their committed content id) and the frozen prototype's
v0 graph JSON. See the [authoring layer](design/authoring-layer.md) and
[importer](design/importer.md) notes and the
[`oce-author` README](../crates/leverage/oce-author/README.md).

The engine side it needed is in the facade: `oce_api::class_ports` names every port of a configured
block, `oce_api::class_metadata` gives each class a description and each parameter a settable flag,
and `oce_api::enumerations` lists every CDL and G36 enumeration and G36 Integer constant package
([port names](cdl-coverage.md#port-names-are-an-engine-contract),
[enumerations](cdl-coverage.md#enumerations-and-constant-packages)).

The `oce` command-line tool (`crates/leverage/oce-cli`, the first binary above the facade) put the
authoring loop at a shell prompt with `emit`, `validate`, `fmt`, `catalog` and `vocab`. Vocabulary
v1 (`oce-vocab`) is the reference text behind `oce catalog`: for each of the 133 authorable classes,
the meaning, unit and quantity of every connector and parameter, generated from modelica-json's
vendored CXF-Core output, plus hand-written notes the catalog cannot say. The text form reads its
time-unit scale factors, so `delayTime = 1 h` is exactly 3600 s
([vocabulary note](design/vocabulary.md),
[`oce-vocab` README](../crates/leverage/oce-vocab/README.md)).

The milestone's last gate row, agent usability measured by a benchmark, moved to the milestone that
lands the benchmark harness (owner decision, 2026-11-09). v0.5.0 also shipped M3's first work: the
slot-indexed execute entry, `oce-replay`, the canonical content id, the vector format and its
replayer with receipts, mutant mode, the four work budgets and the `oce verify` verb.

It is the first release in which every format and schema stays at revision 1 until 1.0.0 and
changes in place. The engine version is what separates one layout from another: a compiled blob
and a state snapshot each carry it and are accepted only by the version that wrote them
([versioning](compiled-schedule-blob.md#versioning), [state compatibility](state-compatibility.md)).

### v0.4.0: the portable `no_std` core (M1b)

The execution core builds `no_std + alloc` with its math through `libm` and no hash collections. A
loaded executable compiles to an `OCEB` blob that runs on a bare-metal target (in QEMU, nightly)
through the facade's own frame driver, and one recorded run of all 47 determinism blobs (46 G36 plus `stage_holds`) replays bit for bit on x86_64,
arm64 and `wasm32-wasip1` on every engine pull request
([compiled-schedule blob](compiled-schedule-blob.md),
[the core four](architecture.md#no_std--alloc-the-core-four)).

### v0.3.0: cleanup and a pure engine (M1a)

The engine became pure, with no storage dependency, and the per-PR gate moved to native x86_64 and
arm64 cells under one required `CI OK` status ([CI and the gate](ci-and-the-gate.md)).

## What `development` carries

The changes since 0.14.0 stand in
[`changelog.d/`](https://github.com/jscott3201/open-control-engine/tree/development/changelog.d),
one file for each. A file whose name ends in `-migration` says what to do about a breaking change.

Use the exact commit shown in a development preview. Different commits can
print the same version. For a release build, use the matching tag. The
[published book](https://jscott3201.github.io/open-control-engine/) follows
`main`; a [local build of the section](ci-and-the-gate.md#the-documentation-section) pairs the guide
and Rust reference with one checkout.

Until the next release, `development` prints 0.14.0. The first change to a format's
bytes or meaning moves it to 0.15.0, and from then on it refuses 0.14.0 blobs and
snapshots ([state compatibility](state-compatibility.md)).

## Move from 0.13.0 to 0.14.0

Use this checklist for **0.13.0 → 0.14.0**, whether building a preview or
using the tag. Coming from 0.12.0, follow the [0.13.0 checklist](#move-from-0120-to-0130)
first. The [migration notes](../CHANGELOG.md#0140---2026-12-26) list the affected crates
and error variants. A CXF document that 0.13.0 loads still loads, and its content ID stays.

1. **Move to Library v0.4.1 in the same step.** `oce fetch` and `oce-registry` refuse a
   bundle stamped by 0.13.0 or earlier with `receipt-mismatch`, cause `no-checked-run`,
   because its receipt records no run in Checked execution. That is every library release
   before v0.4.1. Rule documents that you keep as files still load, so replace them all
   yourself: HW-0011, VAV-0005 and VFD-0004 of Library v0.3.1 can report a false fault from
   6 minutes after a start (VAV-0005: 16). Read the library's
   [host duties](https://github.com/jscott3201/open-control-library/blob/v0.4.1/docs/releases/v0.4.1-host-duties.md)
   before you load its rules. Only one content ID changed since Library v0.4.0, so a
   comparison of IDs does not show these duties, and some rules give no verdict until the
   site has entered its own values. That page lists only what changed since v0.4.0: from an
   older library, also read the
   [highlights and migration notes of v0.4.0](https://github.com/jscott3201/open-control-library/blob/v0.4.1/CHANGELOG.md#040---2026-12-25).
2. **Decide on a frame period.** Declaring one is optional. `EngineOptions::frame_period` with
   `Engine::with_options` tells the engine how often you run frames, and moving windows then
   keep less history. Give the shortest normal time between two frames
   ([the exact rule](host-responsibilities.md#time-is-host-supplied)). If you declare one, do
   it in this upgrade: a first declaration later, or another number, is another cold start,
   because state from an engine with another period, or with none, is refused with
   `FramePeriodMismatch`.
3. **Rebuild compiled schedules and start with fresh state.** 0.13.0 blobs and snapshots
   fail with `EngineVersionMismatch`, on `BlobError` and on `EngineStateError`. Discard the
   snapshots. If you declare a period, add it to the key of stored blobs, because the
   content ID does not cover it. Size snapshot storage from `Engine::state_snapshot_len`.
   Discard raw state words that you stored from `blob::Executable` or
   `blob::CheckedExecutable` as well: nothing checks which version wrote them.
4. **Update your code.** A host that runs frames through `Engine` or `blob::Executable`
   needs no change for the held inputs. The rows marked **silent** break code without a
   compile error. The others show as a compile error, a refusal or a failed check.

   | Where | Change | What to do |
   | --- | --- | --- |
   | `oce-api`, **silent** | State of another program is refused with `ProgramMismatch`, not with the first difference. | Match it where you matched `IncompatibleExecution` or `InvalidBlockState` to notice another program. To learn what differs, store `Engine::program_manifest` after each load and edited resume, and `compare` two of them. |
   | `oce-api`, **silent** | `EngineStateSnapshot::from_bytes` checks less; `restore_state` makes the remaining checks. | If you screen stored bytes with it alone, also restore them. |
   | `oce-api`, **silent** | A loop through `MovingAverage` and no integrator is refused with `continuous-loop`, no longer with `algebraic-loop`. | Match the new code. |
   | `oce-api`, **silent** | In Reference execution, a NaN into `LimitSlewRate` or an active `Ramp` stays in the output. | Keep Checked execution, which refuses the frame. |
   | `oce-api`, `oce-blocks`, **silent** for labels and IDs | 16 variants leave `NumericExpression`, and their labels leave fault receipts. The IDs have gaps now. | Delete match arms on `Expression` in `oce_blocks::numeric`: they no longer compile. Through `oce-api` you see only labels and IDs, and nothing fails to compile. Delete rules on the labels, and do not index `NumericExpression::ALL` by ID. |
   | `oce-api`, `oce-graph`, **silent** | `NumericPass` gains `Advance` and `Commit`. | Your wildcard arm takes them: add them where you act on the pass of a fault. |
   | `oce-blocks`, **silent** | Code that runs a block itself has two more calls to make at each frame. | Call `advance_state` before any block emits, except at the first frame and at a step of zero, and `commit_state` last, after every block's `update_state`. Without them the state of the eight classes does not advance. |
   | `oce-graph`, **silent** | `compile` reads an algebraic block's feedthrough from `Block::feedthrough_inputs`, and `topo_sort` orders blocks by the graph it is given. | A `Block` of your own that overrides it must agree with its `feeds_through`. Pass `topo_sort` the model's own graph. |
   | `oce-graph` | `BlobSource` has a new field, `frame_period`. `encode` refuses a stateful block of another state length with `EncodeFault::StateLengthMismatch`. | Set it to the period that the blocks were built with, or to `None`. A reader of the blob format of your own accepts section 6 or refuses the blob. |
   | `oce-replay` | `RefusalCause::Engine` has a new field, `numeric`. | Add `numeric` or `..` to your matches. |
   | `oce-verify`, **silent** | `run_vectors` also runs Checked, counts it in the budgets and shares `max_trace_bytes` between a scenario's two traces. | Check large sets, and `VerifyLimits` of your own. |
   | `oce-verify`, **silent** | The `status` of a scenario now includes the Checked run. The receipt structs have new fields. | Read `reference_status` where you read `status` for the comparison alone. |
   | `oce-registry`, `oce fetch` | New refusals: `no-checked-run` and `checked-refused`. | Take the bundles of step 1, and stamp your own again (step 8). |
   | `oce verify` | A frame that Checked refuses fails its scenario, with exit code 1. | See step 8. |
   | `oce bind` | New decision, `provided`. | Accept it where you read reports (step 5). |
   | Formats | Blobs, snapshots, receipts (`oce/receipt/v1`) and bind requests (`oce/bind/v1`) change in place. | See steps 3, 5 and 8. |

5. **Update bind requests.** Add `"provided": []` to `host` in each stored `oce/bind/v1`
   request and bind again: a report belongs to the exact bytes of its request. Without the
   table a request is refused as `malformed`. Where you read reports, accept the decision
   `provided`.
6. **Check the expected results.** Revalidate every model with one of the eight classes.

   - Averages, `LimitSlewRate` and `Ramp` show an input one frame later.
   - `Derivative` and the `D` part of a PID still show a step at its frame. After it the part
     decays as `exp(-t/T)` (in a PID, `T` is `Td/Nd`), so with frames that are long against `T`
     it is gone after one frame.
   - A PID that reaches a limit leaves it at another time, and its output can then differ by up
     to its whole range.
   - `IntegratorWithReset` and the integral of a PID now count the input of the first frame
     after a start or a reset, so at a constant frame period they run one frame ahead of
     0.13.0.
   - A timer that a one-frame pulse feeds (`TimerAccumulating.u`) now counts one frame period
     for each pulse. Check its threshold.
   - An average of the deviation from an average reads high after a start. Give such a rule a
     start-up wait.
   - In Reference execution a NaN into `LimitSlewRate` stays to the end of the run. Keep
     Checked execution, which refuses the frame.
   - Check the rates of `LimitSlewRate`, the period of `VariablePulse` and the hysteresis `h` of
     the comparison blocks yourself
     ([known limits](host-responsibilities.md#parameter-values-that-are-checked-from-0150)).
7. **Recapture replay records.** A 0.13.0 compatibility descriptor or replay record differs
   first in its version, so `check_compatible` reports `Build`. The label stays `HostTick-v1`.
8. **Rerun verification.** Run `oce verify` on each vector set, replace the receipts and stamp
   your own bundles again. Every `receipt_id` changes. Where a scenario is now refused in
   Checked execution, guard the divisor before the block that the receipt names: a `Switch`
   behind it does not help. Read `reference_status` where you read `status` for the
   comparison alone.

## Move from 0.12.0 to 0.13.0

Use this checklist for **0.12.0 → 0.13.0**, whether building a preview or
using the tag. Coming from 0.11.0, follow the [0.12.0 checklist](#move-from-0110-to-0120)
first. The [migration notes](../CHANGELOG.md#0130---2026-12-21) list the affected crates
and error variants. Steps 1 to 4 make models load and code build, add the new
warning code and make bind requests parse. Steps 5 to 8 rebuild and recheck what
0.12.0 produced.

1. **Fix models that no longer load.**

   - **Equality.** `==` and `<>` on a Boolean, String or Real operand, or
     between two enumeration types, are refused: `grounding-failed` in a
     parameter binding, `conditional-guard-unsupported` in a guard and
     `ExprError::UnsupportedEquality` in `oce-expr`. Write Boolean `a == b` as
     `(a and b) or (not a and not b)` and Real `x == v` as `x >= v and x <= v`
     or with a tolerance you choose. `/` gives a Real, so write `n / 2 == 1` as
     `n == 2`, not `div(n, 2) == 1`, which also holds for 3. Two enumeration
     types never compared equal: write `false` for `==` and `true` for `<>`.
     Integer equality and equality within one enumeration type stay.
   - **Continuous feedback loops.** A loop closed through
     `CDL.Reals.IntegratorWithReset` or `MovingAverage` with no `CDL.Discrete`
     block on it is refused with `BuildError::ContinuousLoop` (`continuous-loop`),
     and a blob holding one with `BlobError::ContinuousLoop`. Insert a
     `CDL.Discrete.UnitDelay` or a sampler at the period the loop should run
     at, or open the loop. Revalidate the result: its behaviour changes.
   - **Guards.** Guards that CDL allows and the engine refused now load. Where an
     unknown name sits in a relation, arithmetic, a function call or the right
     of `==`, the refusal is `conditional-guard-unknown-parameter`, once per
     occurrence. A `!` now reads as a separate `not` wherever it is written:
     `a and!b` loads as `a and not b`, where it used to run into `andnot` and was
     refused. No action is needed unless a guard relied on the old reading, which
     joined a name before the `!`: `a!and b` read as `anot and b`, and loaded when
     the class the guard is written in declared a Boolean parameter named `anot`.
     That spelling no longer parses; write the name in full.
   - **`Stage` hold.** A hand-built model whose `Integers.Stage` has a non-finite
     `holdDuration` is refused at a checked load instead of when it runs.

2. **Update Rust code, stored receipts and diagnostic matching.** Hosts that run
   frames through `Engine` or `blob::Executable` need no change for the driver's
   step.

   - Code that builds `oce_graph::EvalContext` adds
     `step: oce_graph::frame::frame_step(prev, t)`, with `prev` the previous
     evaluated time (`None` before the first), and `skipped: 0.0`. Code that
     builds `FrameDriver` adds `skipped: 0.0`. No class checks a supplied step.
   - Code that calls an `oce-blocks` block directly builds its context with
     `with_initial` and `with_step`. In a debug build `Ctx::step()` panics on a
     context without a step; a release build reads `0.0`.
   - A host that calls `restore_state_words` keeps the model time and a checksum
     beside the words and checks both before restoring. The engine no longer
     refuses words taken at another model time, nor, in the reference mode,
     corrupt words of a PI or PD `PID` or of a `LimitSlewRate`: no previous time
     is stored to check them by.
   - Match `BuildError::ContinuousLoop`, `BlobError::ContinuousLoop` and
     `DiagCode::ContinuousLoop`. In `oce-expr`, equality between unlike kinds,
     other than Integer beside Real, is `ExprError::UnsupportedEquality`, not
     `TypeError`. A connector bound that compares two Booleans, Strings,
     numbers with a Real among them or enumeration types is `grounding-failed`,
     not `malformed-document`.
   - In stored fault receipts, `Logical.Proof`'s delay timers move from words 0,
     4, 8 and 12 to 0, 3, 6 and 9 and its timer entry from 16 to 12. In the Reals
     classes that keep time, the words after the previous time move down by one.

3. **Expect a new warning code.** `CDL.Reals.Line` with a limit now warns
   `line-support-points-not-increasing` on each evaluation where `x2 > x1` is
   false. Each such `Line` adds a record and 39 bytes to the checked warning
   reservation, so a tight arena can be refused with
   `CheckedLoadError::Reservation`. Add the code wherever you match warnings.
4. **Update bind requests.** Delete the second member, the commit, from each
   `sources` row of an `oce/bind/v1` request: `[id, commit, path, digest]`
   becomes `[id, path, digest]`. Delete the commit, not the path: a row that
   keeps four members is refused as `invalid-request`, and a row that keeps the
   commit where the path was is accepted, with the commit read as the path.
   Check requests against the
   [request schema](../crates/leverage/oce-bind/README.md#write-a-request),
   rebuild stored requests once and bind again before preparing a plan, which
   needs the exact request bytes. Decisions for the same sources do not change.
5. **Rebuild compiled schedules and start with fresh state.** 0.12.0 blobs and
   snapshots fail with `EngineVersionMismatch`, on `BlobError` and on
   `EngineStateError`. The layouts changed too. The Logical timing classes,
   `Integers.Stage` and the Reals classes that integrate, filter, limit or
   average over time store no previous time. Every snapshot ends with the frame
   driver's skipped total, eight bytes after the state words. A blob or snapshot
   from an earlier 0.13.0 development build is refused as well, with
   `ClassSignatureMismatch` or `MalformedSnapshot`.
6. **Re-issue content IDs and receipts once.** A content ID no longer covers how
   the engine stores a class's state. Every `oce:canon1:` ID moves and keeps its
   form, and with it every receipt ID and the content ID in each blob header.
   This change alone moves no output or state. Run `oce id` on each document and
   `oce verify` on each vector set, and re-stamp registry bundles. A 0.12.0 ID
   is refused where it is checked:

   - `check_compatible` reports `Build` for a 0.12.0 compatibility descriptor or
     replay record, because it compares the version before the content ID
     (step 7).
   - `oce fetch` refuses a selector that names a 0.12.0 ID with
     `content-id-mismatch` (exit 1), because the Library now stamps the new ID,
     and a bundle stamped by an earlier engine with `graph-id-mismatch` (exit 2).
     Fetch every bundle again from
     [Library v0.3.1](https://github.com/jscott3201/open-control-library/tree/v0.3.1), stamped by Engine
     0.13.0.

   To rebuild an ID from the catalog and the document, read
   `CatalogEntry::identity_hash` or `oce_blocks::class_identity_hash`.
7. **Recapture replay records.** The execution profile keeps the label
   `HostTick-v1`. A 0.12.0 compatibility descriptor or replay record differs
   first in its version, so `check_compatible` reports `Build`. A record whose
   descriptor carries another well-formed label now decodes and fails with
   `ExecutionProfile`; match that instead of `MalformedDescriptor`. The label
   becomes `EventSettled-v1` in the release that lands event iteration's driver
   switch ([#1200](https://github.com/jscott3201/open-control-engine/issues/1200)),
   planned for 0.16.0 ([execution profile](execution-profile.md)).
8. **Rerun verification.** `CDL.Logical.VariablePulse` now rounds each cycle
   start to six decimals as the source class does, so a frame near a cycle
   start can change. The `algebraic-loop` message names a delay as the remedy.
   Rerun vectors and mutant checks and refresh receipts.

## Move from 0.11.0 to 0.12.0

Use this checklist for **0.11.0 → 0.12.0**, whether building a preview or
using the tag. The [migration notes](../CHANGELOG.md#0120---2026-12-17)
list the affected crates and field changes.

1. **Recover identities from original CXF.** Reimport and re-export from source.
   Read expanded root and port IRIs rather than reconstructing names. Keep
   edition, subject, direction and record order alongside the execution ID.
   Check `urn:oce:semantic-records` on scalar root ports with
   `oce_api::semantic::RecordBudget`. Resolve invalid records or lost subjects
   and targets before exporting.
2. **Update authoring documents.** Replace `SemanticPoint` with `Boundary.unit`
   and reviewed ordered records. Handle the `Result` from `to_wire_string`.
   For fresh wire documents set `originRoot` to `""`, both `originSubject`
   fields (`direction`, `iri`) to `""`, and include `unit` and `records`.
   Use `records: []` for no records. In author diffs, look for
   `<boundary>.records[<ordinal>].<field>`, for example `uTags.records[0].payload`.
   `EmitOptions.namespace` changed from `String` to `Option<String>`. The default
   `None` preserves an imported namespace and uses `DEFAULT_NAMESPACE` for a
   fresh model. Use `with_namespace` to set an explicit value. To move an import,
   acknowledge the payload in `Sequence::rebase`, revalidate and renew bindings.
3. **Check signal agreement before export.** For fresh flat `oce-model` graphs
   set `signals: Vec::new()` and, with `std`, `interface: None` (or use
   `..Default::default()`). Preserve imported evidence. Run
   `oce_validate::unify_and_validate`. Agreement across connected signals includes
   root inputs and nested boundaries. Review effective bounds, units and quantities,
   including QUDT claims. Resolve `bound-mismatch` at source: conflicting
   bounds no longer intersect. Output bounds can narrow input ranges and
   Integer defaults can allow more values than before.
4. **Review conversions.** Give one quantity per connector;
   do not infer a pressure difference from Pa. Replace orphan, false or unsupported
   delta markers with the intended `S231:quantity`, for example
   `PressureDifference` for differential pressure. Keep the original
   source for upstream tools: the [pinned modelica-json `fromCxf` reader](cxf-round-trip.md#the-unit-spellings-read-and-the-one-written)
   ignores `S231:quantity` alone. The exported spelling targets engine reload.
   Review absolute versus difference conversions in commissioning maps.
5. **Make I/O requests explicit.** Omit unrequested `io` on the wire and use
   `io: None` in Rust. For requests use `SequenceBuilder::io` and `Boundary.io`,
   `@io("…")` in text or a string under `urn:oce:io` in CXF. Use one
   `oce_api::engineering::IoBudget` per document. Inspect `io-settings` with
   `IoFault::code()` and correct missing endpoints on `io-identity-loss`.
6. **Update inventory consumers.** Choose the view that answers your question:

   - **Frame inputs.** `input_points()` on `LoadedModel` now returns only required
     keys in frame order, not every input in inventory order.
   - **Connectors and declarations.** Replace `point_list(None)` with
     `io().iter()` for non-String connectors or `io().declarations()` for all
     root declarations, including unused inputs and undriven outputs.
     `point_list()` returns only executable declarations when the root requests
     a list. Filter by controlled device in the host.
   - **Signal types.** `IoClass` now re-exports `oce-model`’s `PointType`.
     Retire `Network` and `PointType::Mode`. Classify by native type and
     direction, not the old label. Real and Integer inputs and outputs use
     `Ai` and `Ao` (formerly `AnalogInput` and `AnalogOutput`); Boolean uses
     `Di` and `Do` (formerly `DigitalInput` and `DigitalOutput`). Only a native
     `PointValueType::Enum` with its `EnumClassId` uses `Ei` and `Eo`.
     Signal type does not imply wiring or transport.
   - **Bounds.** Replace `PointInfo.min` and `.max` with `PointInfo.domain`
     (`SignalDomain`). Decode present Real endpoints with `f64::from_bits`;
     Integer endpoints are exact integers.
   - **Engineering requests.** Replace `in_pointlist` with `DeclarationView.listed`.
     Read `physical`, `hardwired` and `trend` from `DeclarationView.source.io`
     (`Option<PortSettings>`). Replace `PhysicalKind`, `TrendCfg` and `TrendInterval`
     with `Physical`, `TrendRequest` and `TrendCadence` from `oce_api::engineering`.
     `SoftwarePoint` becomes `Physical::Software`; an omitted kind is unknown.
     Requests do not establish actual wiring or sampling.
   - **Counts.** Drop `IoSummary.network`. Read `list_request` separately from
     `listed` to distinguish an omitted request, an explicit opt-out and an
     enabled but empty list. Account for `declarations`, `required_inputs`,
     `receipts`, `aliases`, `enumerated_inputs` and `enumerated_outputs`.
   - **Storage.** Rebuild `ResolvedModel.inventory` from source and persist it
     per edition. Read `PointDto.domain` and join all `PointDto.endpoints`
     instead of choosing one `owner_block`. For the removed `PointDto` fields
     `hardwired`, `trend_interval_s` and `trend_enable`, read requests from
     optional `DeclarationDto.settings`. Keep each declaration’s requests
     independent, even for aliases of one driver. Replace `in_pointlist` with
     `DeclarationDto.listed`. Read the `controlled_device` label from the
     optional root settings in `InventoryDto.settings`. Pass `Option<PortSettings>`
     to `PointListRow::new` and read `PointListRow.settings` instead of
     `hardwired` and `trend_interval_s`.
   - **CLI and bindings.** In `oce check` JSON, accept effective input units,
     quantities and bounds where you expected `null`, including values shared
     with direct outputs. Check explicit quantities in `oce points --all` and
     `oce doc`. Refresh expected IDs from `oce id` and `oce points`. On every
     load, refresh inventory, check ID-keyed caches and revalidate site bindings
     even when the execution ID is unchanged.

7. **Remove `Engine::state_words()` calls.** Read accepted outputs from frame
   receipts. Use compatible checkpoints or snapshots for continuation. The host
   API has no replacement for inspecting offsets or partial writes.
8. **Rebuild and verify.** Recompute content IDs, compile new blobs from source,
   start with fresh state and rerun vectors and mutant checks to refresh receipts.
   0.11.0 blobs and snapshots fail with `EngineVersionMismatch`; revision 1 and
   the `oce:canon1:` prefix do not establish [state compatibility](state-compatibility.md).

## Open follow-ups

From M2: check a sequence parameter's unit suffix against the block parameter it feeds (#590).

From M3: Enum columns in replay (#465), blocked until a registry block has an Enum boundary
port; file-backed series for a vector's inputs and its `of` (#685); the conformance kit's build
(#825, #826).

From 0.7.0: `SunRiseSet`'s next instant at or before `time` (#884). Evidence:
OpenModelica pilots for `TrueDelay`, `TrueFalseHold` and a `TimerAccumulating` reset (#885),
the `OptimalStart` fixtures' fidelity re-checkable in the tree (#850). A general bound
on peak memory for CXF import and facade load remains
open; #886 measures selected inputs only.

From the 0.9.0 API pass:

- **Execution and diagnostics:** remove the numeric-probe cost from Reference execution (#964);
  give blob hosts a block-index-to-instance-IRI map (#967); report Checked-load refusals with
  a code in load receipts and `oce check` (#971; `oce verify` runs every vector in Checked
  execution too since #1279); and harden diagnostic list closure, validator
  identity copies and the reader's source map (#970).
- **Authoring and verification:** decide which parameter expressions to preserve, including
  trim's delay sum (#942); share the OBC §8.6 element-name formatter and parser (#962); and
  correct the commissioning and diagnostic-selector prose left by the warning change (#977).
- **CI and maintenance:** run sealing doctests and `oce-store` without default features on PRs
  (#975); address facade per-frame allocation (#933) and split the source files near the line
  cap (#934).

From M3b:

- **Run seeds:** count moved seeds and live trial engines in the verifier's retention tests (#1009).
- **CLI and releases:** isolate every CLI scratch directory by process (#993), harden fetch
  error tests and staging guards (#1000), and ship generated third-party notices with binaries
  (#999).
