# Documentation

**Using the engine?** [Run a sequence](#run-a-sequence), [inspect its interface](#inspect-the-interface),
[replay readings](#replay-a-change-of-state) or [choose a site point](#choose-a-site-point).
For implementation contracts and contributor material, skip to the [reference map](#start-here).

## Run a sequence

This walkthrough uses **Engine 0.14.0**. Use the [tagged checkout](../README.md#try-the-oce-cli)
for a release build or the exact commit shown in your preview. Coming from
0.13.0? [Check the migration steps](status-and-roadmap.md#move-from-0130-to-0140)
before you run existing models. Releases before 0.12.0 lack `points`, `doc` and `bind`.

With Git, rustup and a native linker, start a POSIX shell at the checkout root.
Use the default Cargo target directory:

```sh
cargo build --locked -p oce-cli
oce=target/debug/oce
"$oce" --version
sequence=crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
"$oce" validate "$sequence"
"$oce" check "$sequence"
```

Expect `oce 0.14.0`, successful validation and a load report with `ok: true`
and `block_count: 2`. The first build may download dependencies. Keep this shell
open for the remaining commands. If you see `not-found`, check the working
directory and the report's `input` path. If a command is unrecognized, rebuild
from the matching commit and check the binary path: earlier development builds
can print the same version.

Open the [economizer source](../crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce).
Read it as a recipe for authoring your own `.oce` file: declare parameters,
typed inputs and outputs, instantiate blocks, then connect ports with `->`.
Here `TOutCut -> sub.u1` and `TOut -> sub.u2` compute cutoff minus outdoor
temperature. `hys` switches `ecoEna` on above `dTHys` (1 K), off below 0 K
and otherwise keeps its state. Swapping the two wires can still validate.
Test behavior before relying on it.

### Exchange the model

Use a fresh output directory. Keep the original: the authoring importer accepts
a [subset of CXF](../crates/leverage/oce-cli/README.md#oce-import), not every
model the execution loader can run.

```sh
work=$(mktemp -d)
"$oce" emit "$sequence" -o "$work/econ.jsonld"
"$oce" import "$work/econ.jsonld" -o "$work/recovered.oce"
"$oce" import "$work/econ.jsonld" --wire -o "$work/wire.json"
"$oce" validate "$work/recovered.oce"
for model in "$work/econ.jsonld" "$work/recovered.oce" "$work/wire.json"; do
  "$oce" check "$model"
done
```

Compare `content_id` with the original check: all four agree here. Read the
import reports and inspect `origin_root` and three `@origin` entries in the
recovered text. They preserve imported identities; matching execution IDs
do not imply identical source or annotations. For a loaded Rust model, check
[`ExportReport::complete()`](cxf-round-trip.md) before reloading an export.
`io-identity-loss` means a captured endpoint would be lost: there are no
bytes to reuse. Go back to the original graph and check the endpoint wiring.

## Inspect the interface

```sh
"$oce" points "$sequence"
"$oce" points --all "$sequence"
"$oce" doc "$sequence"
```

* **What should appear on a point list?** Zero of three declarations here.
  The root did not request a list. `list_request` in `points --json` distinguishes
  that from explicit off. A physical type or trend request describes intent;
  the host installs and samples points. A zero trend interval means on change,
  a positive interval is in seconds.
* **What must I send?** `--all` shows five connectors, two required input keys,
  one receipt and one alias. These counts overlap. Use `Engine::input_definitions()`
  for a complete frame; neither every internal connector nor every declared port
  belongs in it. A fan-out still needs just one value for its boundary key.
* **What do the values mean?** Trace each endpoint with `doc`. Both Real inputs
  take kelvin. Only `TOut` asserts `ThermodynamicTemperature`; its `degC` display
  hint does not convert samples. Convert 20 °C outdoors to 293.15 K before
  submission. A difference of 1 °C is 1 K, with no offset.

For a [worked point-list request](../crates/leverage/oce-cli/engineering.md),
compare the `urn:oce:io` settings with `urn:oce:semantic-records`. The latter
stores ordered language, version, format and payload tuples. Keep the source
edition, subject IRI, direction and ordinal with each claim. `Engine::semantic_interface()`
exposes the records; supported OCE-Point fields are projections, other profiles
remain opaque. Review competing claims rather than taking the first label.
These project conventions do not select devices or change tick behavior.

## Replay a change of state

Feed five complete samples in model seconds. The cutoff stays fixed:

```sh
"$oce" replay "$sequence" - --retain-inputs <<'CSV'
time,TOut,TOutCut
0,300,295
60,294.5,295
120,293,295
180,294.5,295
240,296,295
CSV
```

Check `trace.times` and `trace.status` first. Expect five zeros (executed)
and Boolean values **false, false, true, true, false** in `trace.outputs`.
At 60 and 180 seconds the same 0.5 K difference holds opposite states.
On exit 1 inspect coverage and `refusals`; zero-filled skipped or refused
cells are not readings. On exit 2 correct the source or mapping before retrying.
See [CSV rules and status codes](../crates/leverage/oce-cli/README.md#oce-replay).

Now test independent warm and cool starts against written expectations:

```sh
"$oce" verify crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json \
  --subject "$sequence"
```

Expect `body.status` of `pass` with 11 executed frames and 11 passing instants
in each scenario. On failure check the subject ID, input units, first differing
instant and diagnostics. A replay shows what happened; a vector states what
should happen. For measured controller trends use the separate
[commissioning comparison](../crates/leverage/oce-cli/README.md#oce-verify---commission)
with explicit mappings, tolerance and coverage.

### Take the loop into a host

Run `cargo run --locked -p oce-api --example quickstart` for a larger example.
Expect five frames with `oa_temperature_delta` falling from 6 to 2. Loading
orders the blocks; the host sets cadence. Each accepted frame advances
once, even at repeated time. There is no continuous solver between samples.
Choose a grid that can observe the events you care about.

Prepare complete, typed observations after checking freshness and quality.
Correct a preparation refusal before execution. Save each completed frame's
outputs and diagnostics together; retry delivery from that receipt rather
than executing again. The [host](host-responsibilities.md) owns interlocks,
storage and safe fallback. For reproducibility keep the exact model, engine
version, mode, starting state and ordered times and inputs. A compiled schedule
does not save switch memory. Check [restore compatibility](state-compatibility.md)
including target restrictions; [bit-level evidence](strict-bit-evidence.md)
covers specific signals and platforms, not every environment.

## Choose a site point

First [fetch and verify AHU-0016](../README.md#verify-a-library-bundle) with
network access. Library v0.4.1 supplies the graph, card and vectors. Expect
seven scenarios passing and three mutants caught. Compare the stamped 0.14.0
receipt with the new run by outcome, not receipt ID. A passing command-overlap
test cannot establish that a particular valve moved. Open the separate
[AHU point dictionary](https://github.com/jscott3201/open-control-library/blob/v0.4.1/points/ahu.points.json)
from the same tag; `fetch` does not include it in the bundle. Check equipment
ownership, command versus feedback, units and site evidence. The library's
[host duties](https://github.com/jscott3201/open-control-library/blob/v0.4.1/docs/releases/v0.4.1-host-duties.md)
say when a host may show a rule's verdict and which values the site has to enter first.

For a separate **offline** exercise use the synthetic gain fixture. From the
checkout root with the CLI built, use the following function in a POSIX shell.
It needs no Library checkout. The request supplies site triples and host facts; the
reviewed equipment index supplies subclass relationships from Brick 1.5 and
[Open Control Ontology](https://github.com/jscott3201/open-control-ontology).
The binder does not retrieve linked sources or infer a sensor from its name.

```sh
fixtures=crates/leverage/oce-bind/tests
bind_gain() {
  target/debug/oce bind "$1" --subject "$fixtures/gain.cxf.json" \
    --index "$fixtures/equipment.json" --json
}
bind_gain "$fixtures/request.json"
```

Expect **exit 0** and `result.eligible: true`. `urn:gain.u` selects `urn:x`:
the damper owns this position sensor, its Real domain and percent scale agree,
and `index:414` witnesses Zone Damper as a Damper. Inspect `rows`, `claims`,
`facts` and `sources`, including rejected alternatives. Candidates precede
filtering; leads are for review only.

Try two failures with `jq` and a fresh directory. The shell prints
the exit status after each expected failure:

```sh
work=$(mktemp -d)
jq '.host.domains = []' "$fixtures/request.json" > "$work/gap.json"
bind_gain "$work/gap.json" || echo "exit $?"
jq '.unexpected = true' "$fixtures/request.json" > "$work/invalid.json"
bind_gain "$work/invalid.json" || echo "exit $?"
```

* **Exit 1:** a completed decision with `binding-refused`. The row is
  `insufficient` with `missing-kind`. Obtain the commissioned domain. For
  ambiguous candidates resolve ownership or constraints; never pick by order.
* **Exit 2:** `invalid-request`, no result. Correct the unknown field or,
  for a digest mismatch, recover the exact subject bytes. Do not reuse an
  earlier selection.

Some inputs have no point to choose: a number that belongs to one unit, or a
signal that the host computes. The binder's guide shows
[how to bind each](../crates/leverage/oce-bind/README.md#an-input-with-no-building-point).

The fixture demonstrates decisions, not site qualification. Before preparing
a [live plan](../crates/leverage/oce-bind/README.md#host-lifecycle), verify source
provenance and refresh site facts independently. Suspend use on policy or
equipment changes; discard plans after reload or dirty resume. The host still
supplies converted values and decides whether outputs may drive equipment.

For a larger independent check, see the [Library binding qualification](status-and-roadmap.md#library-binding-qualification).
It uses frozen development commits and synthetic sites, separate from the
Library v0.4.1 walkthrough above.

## Start here

| Page | Read it when you want to know |
| --- | --- |
| [Status and roadmap](status-and-roadmap.md) | What each release delivered, what `development` carries, the follow-ups each milestone left open and what each planned milestone covers |
| [Product contract](product-contract.md) | Versioned executable-CXF/HostTick requirements, domain-owner delegations, limitations, evidence and explicitly future outcomes |
| [Complete-frame contract](complete-frame-contract.md) | How a complete typed frame is prepared, executed or refused, the slot-indexed entry included, and what each refusal leaves unchanged |
| [Versioned facade contracts](facade-contracts.md) | Which crates a host may link and what the 1.0 freeze covers, the identity glossary, catalog identity and the contract descriptors a host can pin |
| [Authority claims and supersession](authority-claims.md) | The generated cross-domain summary, checked versus review-only boundaries, source-owner update procedure, and non-exhaustive supersession map, from the [index](authority-claims.json) |
| [Architecture](architecture.md) | How the engine is layered, where the metadata seam (§7.17 of the OpenBuildingControl (OBC) specification; ANSI/ASHRAE 231-2026 §5.13) sits, what each of the 12 engine crates, the firmware image and the leverage crates (the `oce` CLI, the block vocabulary, the vector format and the structural diff included) owns, and the platform and MSRV policy |
| [Compiled-schedule blob](compiled-schedule-blob.md) | What an `OCEB` blob carries from a `std` host to a `no_std` target, what it leaves behind, how it is versioned, and what the decoder trusts and refuses |
| [State continuation and portability](state-compatibility.md) | Snapshot bytes: what is portable across architectures, what is target-bound, and what a restore refuses |
| [Execution profile](execution-profile.md) | Why each host tick is one state transition, and where `CDL.Logical.Pre` differs from Modelica same-time event iteration |
| [Canonical replay record](replay-record.md) | Bounded per-accepted-frame exact bytes, typed refusals and host-owned ordered replay with separate snapshot sidecars |
| [Verification and evidence](verification-evidence.md) | What has actually been proven about this engine, what has not, and which checks are deliberately not running |
| [Pinned strict-bit signal evidence](strict-bit-evidence.md) | What the per-PR native matrix proves about exact Real results on qualified Linux targets, and what it does not |
| [CDL coverage](cdl-coverage.md) | Whether *your* sequence runs — which classes and G36 sequences are supported, and what "supported" is defined to mean |
| [CXF round trip](cxf-round-trip.md) | What export guarantees, and the conditions under which it silently drops part of your model |
| [CXF composite subset](cxf-composite-subset.md) | The normative contract, if you are writing a tool that emits CXF for this engine |
| [Host responsibilities](host-responsibilities.md) | What safety behavior you must implement yourself, before wiring the engine to equipment |
| [CI and the gate](ci-and-the-gate.md) | What runs when, and what a green check does and does not prove |
| [Benchmarks](benchmarks.md) | Current complete-frame allocation/latency harness and historical throughput, qualified by the commit and host that produced it |

## Design notes

`docs/design/` holds one-page design notes, written and reviewed as a draft PR before a thinly
specified work item is built. A note records the decisions, the rejected alternatives and the
questions its reviewer ruled on; the contracts above remain the authority for shipped behavior.

| Note | Decides |
| --- | --- |
| [The registry index and `oce fetch`](design/registry-index.md) | Decided for #515: how the library publishes bundles and how a caller retrieves and verifies an exact graph. |
| [Names of vector and matrix port elements](design/port-names.md) | Decided for #528: which element names authors and CXF producers use, what collides, and which fixtures and identities change. |
| [Compiled-schedule blob (OCEB)](design/compiled-schedule-blob.md) | The byte format a `std` host emits after load and a `no_std` target decodes and executes: layout, class signature hash, integrity, versioning and size budget |
| [Authoring layer (M2)](design/authoring-layer.md) | How a person or an agent writes a sequence without JSON-LD: the typed model, its text and wire forms, the validator and its finding codes, the deterministic CXF emitter and the `oce` CLI |
| [The `oce check` load report](design/check.md) | Issue #574, ruled on 2026-11-28 (two owner rulings, the rest accepted as recommended): what `oce check <FILE>` prints for a binder, as an `oce-report/1` report (each boundary input's path, type, bounds, unit, quantity and display unit; each output; each parameter's value and static bounds; the authored block count; the load warnings; the content id byte-equal to `oce id`'s), read by `oce id`'s form rule and pipeline so it adds no fourth rule (#678), exit 0/1/2 with an authored file's findings as `validate`'s 1, and a 32 MiB `report-too-large` bound on one invocation's output |
| [Historical replay API](design/replay.md) | How recorded or scripted inputs drive the engine frame by frame: slot-indexed frame sources, the missing-sample policy, the columnar trace and its size per frame, and the resumable cursor that later Python and browser bindings would use |
| [Aligned-grid steps](https://github.com/jscott3201/open-control-engine/blob/2a2def117c087f0749ab2d3f5c742821af2679a7/docs/design/aligned-grid-steps.md) | How unsampled commissioning comparisons check whole holds between logged changes (#792) |
| [Trend gaps](https://github.com/jscott3201/open-control-engine/blob/2a2def117c087f0749ab2d3f5c742821af2679a7/docs/design/trend-gaps.md) | When `maxGap` makes a silent trend stale and how that affects coverage (#793) |
| [Commissioning verifier (OBC §12)](design/commissioning.md) | How `oce-verify`'s tolerance mode checks a real controller's trends against the engine per OBC §12 (Verification; the table of contents of ANSI/ASHRAE 231-2026 lists no verification clause): the test-spec and point-mapping files and how their names reach engine paths, unit conversion, the funnel envelope port, indicators, refused frames, the report and the normative receipt body, and the `oce verify --commission` verb, with a worked Building 33 example and the owner's rulings of 2026-11-20 on the run's readings (issue #657) |
| [The funnel on window-relative time](design/funnel-window-time.md) | Issue #795, ruled on 2026-11-28 (five owner rulings, the rest accepted as recommended): why the commissioning funnel's time tolerance grew with the window's distance from model time zero, the fix (each comparison built on seconds since the window's `start` in the commissioning callers, `funnel()` unchanged, windows at zero byte-identical), the floating-point cost of the shift, the corner snap radius `4 ε (L' + w) + 2.5 ε m` (ruling 5, after review), what the `--bounds` files then hold and how the pyfunnel evidence is kept. As landed (2026-12-01): built as ruled, every figure of a window at zero unchanged; the vectors' `within` windows (issue #827) keep each tick's time, a bound the vectors note states |
| [Structural diff (`oce-diff`)](design/diff.md) | How two revisions of a sequence are compared: authored names as block identity with a bounded rename pass, the closed change categories, site parameters apart from the graph, the serde `Diff` and its text and Markdown renderings, and the CXF and blob adapters, with three worked examples |
| [Canonical content id](design/content-id.md) | What one canonical content id covers: the loaded flat graph with names inside and namespaces stripped, its `OCECANON` byte encoding, SHA-256 and the `oce:canon1:` format, the blob header and compatibility descriptor that carry it, and the two-column pin of current corpus ids, with a worked byte dump |
| [Importer (`oce-author`)](design/importer.md) | How library CXF and frozen v0 graph JSON enter the authoring model, which constructs return a typed `ImportError`, and how preserving local root qualifiers keeps the original content IDs for 40 of 46 G36 fixtures |
| [Authoring conditional instances and block-port bounds](design/conditional-instances.md) | Issues #486 and #487: representing guards and port bounds in both forms, preserving the source through specialization, and proving G36 identity |
| [Vectors, the verify replayer and receipts](design/vectors.md) | The one vector format (`oce/vectors/v1`, changed in place until 1.0.0): the set clock, constant and step inputs, exact `equals` windows, tolerance windows (`within`, `of`, `when` and the set-level `envelope`, ruled on 2026-11-20 for issue #656 and built by #684) and diagnostics at an instant; how `oce-verify` binds a set to a loaded sequence and replays it on `oce-replay`, in Reference and in Checked execution; the vector receipt under the shared header; mutant mode and its score; the error-code table; the `oce verify` verb; and the in-repo fixtures that are rewritten, with the owner's rulings recorded |
| [Conformance kit for external CXF emitters](design/conformance-kit.md) | Issue #669, ruled on 2026-11-28 (two owner rulings, the rest accepted as recommended): what `oce verify --conformance <DIR>` reads (a manifest and an emitter's CXF documents for a kit compiled into `oce`), what it checks (a warning-free load and each case's vectors), what it prints (the `oce-report/1` report with a `conformance` object and a receipt per case) and what a green run may claim, grounded in OBC §7 and §8; ten rulings, the last moving the build out of M3, to land before #369's first build PR |
| [Bounding a vector run's work](design/vector-work-budget.md) | Issue #561, ruled by the owner on 2026-11-11: four budgets on one `run_vectors` call (frames, compared instants, bytes loaded, and frames weighted by document bytes), each checked at bind before any load but the subject's first, with the measured costs, the worst cases today and at the defaults, the corpus arithmetic behind the defaults, the rejected alternatives and the ten rulings |
| [Load each vector document once](design/vector-document-reuse.md) | Issue #569, ruled 2026-12-12: fresh runs from a validated document, parameter isolation, the load-byte charge and the receipt comparison |
| [Vocabulary v1](design/vocabulary.md) | Where the block vocabulary comes from (modelica-json's `CXF-Core.jsonld`, vendored at the recorded pins, not `-o doc`), the generated and curated data files in the `oce-vocab` leverage crate, how `oce catalog` and `oce vocab` serve it, declared units and the time-only scale-factor table for unit suffixes, coverage of the 133 classes, and how the agent-usable gate row is measured |
| [Unit spellings](design/unit-spellings.md) | Historical decisions and measurements for connector unit keys and the closed QUDT unit table (#622, #631). Since 0.12.0 the engine also reads connector `hasQuantityKind` IRIs and includes root inputs and nested boundaries in signal agreement (#632, #829, #743). |
| [Reset timing at the event](design/reset-timing.md) | Issue #768, ruled by the owner on 2026-11-22 ("fix both to match Modelica"): which registered classes emit an event one frame late or fire one at frame 0, measured against the vendored sources and a probe; the HostTick rule (the outputs of the event's frame are post-event, frame 0 is initialisation, event inputs feed through); the references outside the engine; the goldens, blobs and tests that move; and the decisions of 2026-11-22 on what the ruling left open (three owner rulings, seven orchestrator's calls) |
| [Event inputs fed by one-frame pulses](design/pulse-event-inputs.md) | Issue #800, revised after its first review and ruled by the owner on 2026-11-22 (all six decisions, each as recommended: build the corrected rule (g)): what Modelica and the engine do with a pulse (`Change`, `Edge`, `SampleTrigger`, pulses combined through logic) on an input a `when` reads, measured against OpenModelica probes and a brute-force simulator committed beside the note; the options, among them the reviewer's pulse/level labels, the first draft's rule (shown unsound) and the chosen corrected rule with the shapes it leaves to today's behaviour; the blast radius across the tracked and library documents; the six owner rulings and the note's own calls; and the implementation's acceptance list |
| [Relations between two ports of one composite](design/same-composite-relations.md) | Issue #862, ruled by the owner on 2026-12-01 (refuse in M3, read correctly in M7): why flat CXF spells an interior pass-through inside a nested composite and exterior feedback in its parent with the same two IRIs; every relation between two ports of one composite by kind, what else drives each port and whether a port is disabled, against CDL §7.10, §7.12 and §7.16 and what modelica-json writes; the rule (a relation between an active input and an output is kept where the pass-through is the only consistent reading or both readings agree, and refused as `direction-mismatch` naming the input otherwise); the corpus measurement (23 such relations, all on the root); and the M7 path |
| [`SampleTrigger` before `t = 0`](design/sample-trigger-negative-start.md) | Issue #835, ruled by the owner on 2026-12-01 (fix after `v0.6.0`, two state words; after the note's review, a first frame just after an instant fires, and `DVG-000014` is registered in the first PR after the tag): what the pinned `SampleTrigger.mo` fires before `t = 0` and why the engine fires nothing there; the two-word layout (the last reached index of any sign, and the started and warned flags), its firing rule and validator on both sides of zero and its edge cases; the class signature hash, content ids, blobs, frame digests and snapshots that move, revisions held at 1, the 0.7.0 bump in its own commit and the refusal tests of standing rule 10; the test plan against OpenModelica pilots at negative start and the `OptimalStart` replays at their true start times; thirteen decisions |
| [`Stage` stores its settled state](design/stage-settled-state.md) | Issue #874, within the owner's rulings of 2026-12-02 (equal OpenModelica on the 28 NaN-free runs by a block-level settled-value rule, no iteration and no new profile; after the note's review, six more rulings of the same day: the enumerated profile sentence, a hold off the frame grid accepted as frame sampling, an exact expiry comparison, the validator equality, five new goldens, and the follow-ups filed): why `Integers.Stage` differs from OpenModelica where its `when` fires (it stores the checks and the condition of a single evaluation); the rule (in a firing frame the two checks and the condition are computed once more from the values just assigned, and those are stored), the proof that two evaluations settle the equations and one firing an instant is the most there can be, and the check against GitHub #878's tables; what it yields on NaN and on parameters the validator refuses; why the execution profile's "no fixed-point search" still holds and the enumerated sentence the build adds; what it cannot reproduce (a hold that is not a multiple of the frame period, where the effective hold is the authored one rounded up to the frame grid); the three state words that change meaning in an unchanged eight-word layout under the 0.7.0 bump; what stays upstream's (the zero-hold latches); a read of every other class with a `when`; the test plan; twelve decisions, no open question |
| [One tolerant expiry rule for the dwell-time classes](design/dwell-expiry-tolerance.md) | Issue #883, within the owner's rulings of 2026-12-04 (the exact expiry comparison is retired for the dwell-time family; one two-term tolerance; nine classes case by case; built before the 0.7.0 tag with no version bump; after the note's first draft, four more rulings of the same day: the cap is `d/4`, `MovingAverage` and `VariablePulse`'s cycle window were deferred to issues #909 and #910, and the reworded accepted limit): why a whole-frame duration lands a frame late at a frame period that is not a power of two, with the measured rates for `Stage`, `TrueDelay`, `TrueFalseHold` and `Timer` on three clocks; the rule `target - value <= min(1e-9 * d + 4 * ulp, d / 4)` and the argument for each part (the term in `d` for a clock whose rate is off and a summed timer's own rounding, four units of the clock for the instants' rounding, the cap so a dwell just armed has not expired, and the tie that made it `d/4`); what a clock running toward zero does to it; the one helper and its bit-exact arithmetic on zero, negative, infinite, NaN and subnormal input; which comparison each of the nine classes adopts, NaN site by site; `Stage`'s check 2 and the added steps in check 3's proof and in liveness; every comparison the golden generator restates and how the build shows none was missed; the build's change list; eighteen decisions, one of them accepted by the lead session without an owner ruling, and no open question. Built as written; the note's "As landed" paragraph says what the build added. Amended for issue #910 (owner rulings of 2026-12-06): section 4.2.1 gives `Sources.Pulse` and `VariablePulse`'s cycle window the pulse lattice's rule, the index tolerance plus four units of the clock capped at a quarter of the narrower stretch, with its measurement, its cost and the one golden row it moved. For issue #909 (owner ruling of 2026-12-08), section 4.2.2 gives `MovingAverage` its start-anchored divisor switch; history lookup and saved state are unchanged. |
| [Periodic sample boundaries](design/periodic-sample-index.md) | Issue #919: the shared sample index and first-frame gates of `SampleTrigger` and the four sampled `Discrete` classes; the host clock domain, error bound at each boundary, monotonicity, and validation of the six-decimal origin on restore |
| [Restoring a latched `Stage`](design/restored-clock.md) | Which positive-hold latches prevent state capture and restore (#904, #1051) |
| [Live `Stage` clock checks](design/stage-clock-policy.md) | Why a positive hold that rounds away refuses the whole frame, even on an idle tick (#1050, #1057) |
| [Run-time warning codes and instance paths](design/runtime-warnings.md) | Ruled for #523: warnings carry a code and executable-scoped block index. Hosts resolve authored paths for display and vector matching. |
| [When a block produces a non-finite Real](design/internal-nonfinite.md) | Issue #653: finite-input producers, hidden state and masked results; checked frame refusal, reset and reference evidence |

## Elsewhere in the repository

| Document | Purpose |
| --- | --- |
| [`README.md`](../README.md) | Project front door: what this is, who it is for, and how to try it |
| [`TESTING.md`](../TESTING.md) | The testing standard every change is held to. Read before writing a test |
| [`CONTRIBUTING.md`](../CONTRIBUTING.md) | How to work on the repository |
| [`SECURITY.md`](../SECURITY.md) | Reporting, threat model, and the known hardening limit |
| [`oce` CLI](../crates/leverage/oce-cli/README.md) | The `oce` command-line tool: its commands, the exit codes and the JSON report contract an agent can branch on |
| [`oce-vocab`](../crates/leverage/oce-vocab/README.md) | The block vocabulary: the generated and curated data files, the note kinds, the joined view and how to regenerate and curate |
| [`oce-verify`](../crates/leverage/oce-verify/README.md) | The vector format `oce/vectors/v1` and the run as built: what a load checks and in what order, the bounds, the canonical form and `spec_id`, how a set is bound to a subject and each scenario replayed in both execution modes and compared, mutant mode and its score, the receipt and its `receipt_id`, the error codes and the pinned JSON Schema |
| [`oce-diff`](../crates/leverage/oce-diff/README.md) | The structural diff as built: block identity and the bounded rename pass, the `oce-diff/1` data with its four sections and their kinds, what an invalid model means to it, the two renderers, how its cost is pinned and how the goldens regenerate |
| [`oce-registry`](../crates/leverage/oce-registry/README.md) | Registry schema, path grammar and offline bundle verification |
| [`oce-bind`](../crates/leverage/oce-bind/README.md) | Offline site binding for required inputs, decision evidence and revalidated live frame plans; the JSON Schema and fixtures for an `oce/bind/v1` request |
| [`oce-cadence`](../crates/leverage/oce-cadence/README.md) | Nominal frame instants for a host on a schedule: how to stamp a frame, what is on time, and what a cadence refuses when it is built; the frame-continuity flag and the order of a frame around it |
| [`CHANGELOG.md`](../CHANGELOG.md) | Notable changes |
| [`THIRD-PARTY-NOTICES.md`](../THIRD-PARTY-NOTICES.md) | The third-party material in the repository, its licences and where each licence text is kept |

## Two pages worth reading even if you are only evaluating

**[Verification and evidence](verification-evidence.md)** is the honest accounting. The evidence
layers in this repository are all called "tests" and they prove different things — one of them
proves nothing about correctness at all. That page says which is which, names the two global report
tiers that are not wired, and bounds the separate OpenModelica and Dymola comparisons.

**[Host responsibilities](host-responsibilities.md)** is the one to read before anything
touches a physical output. The engine implements no fail-safe policy of its own, by design,
and that page is the checklist of what your host layer therefore has to do.

## A note on these documents

Claims here cite the file, and often the item in it, wherever they are checkable, so you can verify
rather than trust. Where something is unverified, these pages say so rather than rounding up —
several of them were written specifically to correct claims that had drifted out of date.

Current source links resolve in a clone. Explicit historical locators in the
[supersession map](authority-claims.md#representative-supersession-map--non-exhaustive) are inert
text, not clone prerequisites or current authority.
