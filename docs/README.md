# Documentation

Reference documentation for Open Control Engine. The [project README](../README.md) is the
front door; these pages are the detail behind it.

## Start here

| Page | Read it when you want to know |
| --- | --- |
| [Status and roadmap](status-and-roadmap.md) | What each release delivered, what `development` carries, the follow-ups each milestone left open and what each planned milestone covers |
| [Product contract](product-contract.md) | Versioned executable-CXF/HostTick requirements, domain-owner delegations, limitations, evidence and explicitly future outcomes |
| [Complete-frame contract](complete-frame-contract.md) | How a complete typed frame is prepared, executed or refused, the slot-indexed entry included, and what each refusal leaves unchanged |
| [Versioned facade contracts](facade-contracts.md) | The identity glossary, catalog identity and the contract descriptors a host can pin |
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
| [Compiled-schedule blob (OCEB)](design/compiled-schedule-blob.md) | The byte format a `std` host emits after load and a `no_std` target decodes and executes: layout, class signature hash, integrity, versioning and size budget |
| [Authoring layer (M2)](design/authoring-layer.md) | How a person or an agent writes a sequence without JSON-LD: the typed model, its text and wire forms, the validator and its finding codes, the deterministic CXF emitter and the `oce` CLI |
| [The `oce check` load report](design/check.md) | Issue #574, ruled on 2026-11-28 (two owner rulings, the rest accepted as recommended): what `oce check <FILE>` prints for a binder, as an `oce-report/1` report (each boundary input's path, type, bounds, unit, quantity and display unit; each output; each parameter's value and static bounds; the authored block count; the load warnings; the content id byte-equal to `oce id`'s), read by `oce id`'s form rule and pipeline so it adds no fourth rule (#678), exit 0/1/2 with an authored file's findings as `validate`'s 1, and a 32 MiB `report-too-large` bound on one invocation's output |
| [Historical replay API](design/replay.md) | How recorded or scripted inputs drive the engine frame by frame: slot-indexed frame sources, the missing-sample policy, the columnar trace and its size per frame, and the resumable cursor behind Python and the browser worker |
| [Commissioning verifier (OBC §12)](design/commissioning.md) | How `oce-verify`'s tolerance mode checks a real controller's trends against the engine per OBC §12 (Verification; the table of contents of ANSI/ASHRAE 231-2026 lists no verification clause): the test-spec and point-mapping files and how their names reach engine paths, unit conversion, the funnel envelope port, indicators, refused frames, the report and the normative receipt body, and the `oce verify --commission` verb, with a worked Building 33 example and the owner's rulings of 2026-11-20 on the run's readings (issue #657) |
| [The funnel on window-relative time](design/funnel-window-time.md) | Issue #795, ruled on 2026-11-28 (five owner rulings, the rest accepted as recommended): why the commissioning funnel's time tolerance grew with the window's distance from model time zero, the fix (each comparison built on seconds since the window's `start` in the commissioning callers, `funnel()` unchanged, windows at zero byte-identical), the floating-point cost of the shift, the corner snap radius `4 ε (L' + w) + 2.5 ε m` (ruling 5, after review), what the `--bounds` files then hold and how the pyfunnel evidence is kept. As landed (2026-12-01): built as ruled, every figure of a window at zero unchanged; the vectors' `within` windows (issue #827) keep each tick's time, a bound the vectors note states |
| [Structural diff (`oce-diff`)](design/diff.md) | How two revisions of a sequence are compared: authored names as block identity with a bounded rename pass, the closed change categories, site parameters apart from the graph, the serde `Diff` and its text and Markdown renderings, and the CXF and blob adapters, with three worked examples |
| [Canonical content id](design/content-id.md) | What one canonical content id covers: the loaded flat graph with names inside and namespaces stripped, its `OCECANON` byte encoding, SHA-256 and the `oce:canon1:` format, the surfaces it replaces on `ExportReport`, the blob header and the compatibility descriptor, and the mapping table for the library re-stamp, with a worked byte dump |
| [Importer (`oce-author`)](design/importer.md) | How library CXF and the frozen prototype's v0 graph JSON enter the authoring model: sequence parameters of an enumeration type, bounds on boundary declarations, library constants as member values, what stays refused with a closed `ImportError`, names and the library re-stamp, and the corrected gate-item-1 coverage |
| [Vectors, the verify replayer and receipts](design/vectors.md) | The one vector format (`oce/vectors/v1`, changed in place until 1.0.0): the set clock, constant and step inputs, exact `equals` windows, tolerance windows (`within`, `of`, `when` and the set-level `envelope`, ruled on 2026-11-20 for issue #656 and built by #684) and diagnostics at an instant; how `oce-verify` binds a set to a loaded sequence and replays it on `oce-replay`; the vector receipt under the shared header; mutant mode and its score; the error-code table; the `oce verify` verb; and the in-repo fixtures that are rewritten, with the owner's rulings recorded |
| [Conformance kit for external CXF emitters](design/conformance-kit.md) | Issue #669, ruled on 2026-11-28 (two owner rulings, the rest accepted as recommended): what `oce verify --conformance <DIR>` reads (a manifest and an emitter's CXF documents for a kit compiled into `oce`), what it checks (a warning-free load and each case's vectors), what it prints (the `oce-report/1` report with a `conformance` object and a receipt per case) and what a green run may claim, grounded in OBC §7 and §8; ten rulings, the last moving the build out of M3, to land before #369's first build PR |
| [Bounding a vector run's work](design/vector-work-budget.md) | Issue #561, ruled by the owner on 2026-11-11: four budgets on one `run_vectors` call (frames, compared instants, bytes loaded, and frames weighted by document bytes), each checked at bind before any load but the subject's first, with the measured costs, the worst cases today and at the defaults, the corpus arithmetic behind the defaults, the rejected alternatives and the ten rulings |
| [Vocabulary v1](design/vocabulary.md) | Where the block vocabulary comes from (modelica-json's `CXF-Core.jsonld`, vendored at the recorded pins, not `-o doc`), the generated and curated data files in the `oce-vocab` leverage crate, how `oce catalog` and `oce vocab` serve it, declared units and the time-only scale-factor table for unit suffixes, coverage of the 133 classes, and how the agent-usable gate row is measured |
| [Unit spellings](design/unit-spellings.md) | Issue #622, ruled by the owner on 2026-11-12: which keys carry a connector's unit and display unit (the engine's and CXF-Core's `S231:unit`, CXF-Core's `S231:hasUnit`, modelica-json's `qudt:hasUnit` and `S231:hasDisplayUnit`), the closed table that turns a QUDT unit IRI into the Modelica string the §7.10 gate compares and the host sees, why quantity kinds are not read, the measured effect of each reading on every tracked and library document, and why a root input's declared unit joins the ports it drives in a follow-up (#632). Issue #631 built the spellings and the table in both readers; the note's "As landed" paragraph records what the build settled |
| [Reset timing at the event](design/reset-timing.md) | Issue #768, ruled by the owner on 2026-11-22 ("fix both to match Modelica"): which registered classes emit an event one frame late or fire one at frame 0, measured against the vendored sources and a probe; the HostTick rule (the outputs of the event's frame are post-event, frame 0 is initialisation, event inputs feed through); the references outside the engine; the goldens, blobs and tests that move; and the decisions of 2026-11-22 on what the ruling left open (three owner rulings, seven orchestrator's calls) |
| [Event inputs fed by one-frame pulses](design/pulse-event-inputs.md) | Issue #800, revised after its first review and ruled by the owner on 2026-11-22 (all six decisions, each as recommended: build the corrected rule (g)): what Modelica and the engine do with a pulse (`Change`, `Edge`, `SampleTrigger`, pulses combined through logic) on an input a `when` reads, measured against OpenModelica probes and a brute-force simulator committed beside the note; the options, among them the reviewer's pulse/level labels, the first draft's rule (shown unsound) and the chosen corrected rule with the shapes it leaves to today's behaviour; the blast radius across the tracked and library documents; the six owner rulings and the note's own calls; and the implementation's acceptance list |
| [Relations between two ports of one composite](design/same-composite-relations.md) | Issue #862, ruled by the owner on 2026-12-01 (refuse in M3, read correctly in M7): why flat CXF spells an interior pass-through inside a nested composite and exterior feedback in its parent with the same two IRIs; every relation between two ports of one composite by kind, what else drives each port and whether a port is disabled, against CDL §7.10, §7.12 and §7.16 and what modelica-json writes; the rule (a relation between an active input and an output is kept where the pass-through is the only consistent reading or both readings agree, and refused as `direction-mismatch` naming the input otherwise); the corpus measurement (23 such relations, all on the root); and the M7 path |
| [`SampleTrigger` before `t = 0`](design/sample-trigger-negative-start.md) | Issue #835, ruled by the owner on 2026-12-01 (fix after `v0.6.0`, two state words; after the note's review, a first frame just after an instant fires, and `DVG-000014` is registered in the first PR after the tag): what the pinned `SampleTrigger.mo` fires before `t = 0` and why the engine fires nothing there; the two-word layout (the last reached index of any sign, and the started and warned flags), its firing rule and validator on both sides of zero and its edge cases; the class signature hash, content ids, blobs, frame digests and snapshots that move, revisions held at 1, the 0.7.0 bump in its own commit and the refusal tests of standing rule 10; the test plan against OpenModelica pilots at negative start and the `OptimalStart` replays at their true start times; thirteen decisions |
| [`Stage` stores its settled state](design/stage-settled-state.md) | Issue #874, within the owner's rulings of 2026-12-02 (equal OpenModelica on the 28 NaN-free runs by a block-level settled-value rule, no iteration and no new profile; after the note's review, six more rulings of the same day: the enumerated profile sentence, a hold off the frame grid accepted as frame sampling, an exact expiry comparison, the validator equality, five new goldens, and the follow-ups filed): why `Integers.Stage` differs from OpenModelica where its `when` fires (it stores the checks and the condition of a single evaluation); the rule (in a firing frame the two checks and the condition are computed once more from the values just assigned, and those are stored), the proof that two evaluations settle the equations and one firing an instant is the most there can be, and the check against GitHub #878's tables; what it yields on NaN and on parameters the validator refuses; why the execution profile's "no fixed-point search" still holds and the enumerated sentence the build adds; what it cannot reproduce (a hold that is not a multiple of the frame period, where the effective hold is the authored one rounded up to the frame grid); the three state words that change meaning in an unchanged eight-word layout under the 0.7.0 bump; what stays upstream's (the zero-hold latches); a read of every other class with a `when`; the test plan; twelve decisions, no open question |

## Elsewhere in the repository

| Document | Purpose |
| --- | --- |
| [`README.md`](../README.md) | Project front door: what this is, who it is for, and how to try it |
| [`TESTING.md`](../TESTING.md) | The testing standard every change is held to. Read before writing a test |
| [`CONTRIBUTING.md`](../CONTRIBUTING.md) | How to work on the repository |
| [`SECURITY.md`](../SECURITY.md) | Reporting, threat model, and the known hardening limit |
| [`oce` CLI](../crates/leverage/oce-cli/README.md) | The `oce` command-line tool: its commands, the exit codes and the JSON report contract an agent can branch on |
| [`oce-vocab`](../crates/leverage/oce-vocab/README.md) | The block vocabulary: the generated and curated data files, the note kinds, the joined view and how to regenerate and curate |
| [`oce-verify`](../crates/leverage/oce-verify/README.md) | The vector format `oce/vectors/v1` and the run as built: what a load checks and in what order, the bounds, the canonical form and `spec_id`, how a set is bound to a subject and each scenario replayed and compared, mutant mode and its score, the receipt and its `receipt_id`, the error codes and the pinned JSON Schema |
| [`oce-diff`](../crates/leverage/oce-diff/README.md) | The structural diff as built: block identity and the bounded rename pass, the `oce-diff/1` data with its four sections and their kinds, what an invalid model means to it, the two renderers, how its cost is pinned and how the goldens regenerate |
| [`CHANGELOG.md`](../CHANGELOG.md) | Notable changes |
| [`THIRD-PARTY-NOTICES.md`](../THIRD-PARTY-NOTICES.md) | The third-party material in the repository, its licences and where each licence text is kept |

## Two pages worth reading even if you are only evaluating

**[Verification and evidence](verification-evidence.md)** is the honest accounting. Eight evidence
layers in this repository are called "tests" and they prove different things — one of
them proves nothing about correctness at all. That page says which is which, names the two global
report tiers that are not wired, and bounds the separate OpenModelica and Dymola comparisons.

**[Host responsibilities](host-responsibilities.md)** is the one to read before anything
touches a physical output. The engine implements no fail-safe policy of its own, by design,
and that page is the checklist of what your host layer therefore has to do.

## A note on these documents

Claims here cite `file:line` wherever they are checkable, so you can verify rather than
trust. Where something is unverified, these pages say so rather than rounding up — several
of them were written specifically to correct claims that had drifted out of date.

Current source links resolve in a clone. Explicit historical locators in the
[supersession map](authority-claims.md#representative-supersession-map--non-exhaustive) are inert
text, not clone prerequisites or current authority.
