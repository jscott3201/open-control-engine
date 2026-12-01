# Open Control Engine

**Open Control Engine runs building control sequences written in the
[Control Description Language (CDL)](https://obc.lbl.gov/specification/cdl.html) as a Rust library
you embed in your own application.**

[![License: Apache-2.0 OR MIT](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue.svg)](#license)
[![Rust 1.97.0 MSRV · edition 2024](https://img.shields.io/badge/rust-1.97.0%20MSRV%20%C2%B7%20edition%202024-orange.svg)](docs/architecture.md#embeddability-posture)
[![database-free](https://img.shields.io/badge/storage-database--free-success.svg)](docs/architecture.md)
[![documentation site](https://img.shields.io/badge/docs-jscott3201.github.io-informational.svg)](https://jscott3201.github.io/open-control-engine/)

CDL is the block-diagram language for HVAC control sequences defined by the OpenBuildingControl
(OBC) project and published as ANSI/ASHRAE Standard 231-2026; sequences travel between tools as
CXF, its JSON-LD exchange format. You hand the engine a CXF document. It validates the sequence,
compiles it into a fixed schedule, and computes the outputs one frame at a time from the inputs
your application supplies.

- **Deterministic.** The same document, parameters and inputs give bit-identical outputs, run to
  run and on x86_64 and arm64, checked against committed goldens on both architectures for every
  pull request that changes the engine.
- **A library and nothing else.** No `main`, daemon, network listener, async runtime or database.
  Points, trends, tags and persistence sit behind a storage port your application implements.
- **Small enough for a controller.** The execution core builds `#![no_std]` on `core` and `alloc`
  alone, and a loaded sequence compiles into a blob that a bare-metal or WebAssembly target runs
  with the same results as the host.

**Maturity:** pre-1.0 and not published to crates.io. It runs 46 sequence fixtures from ASHRAE
Guideline 36 (High-Performance Sequences of Operation for HVAC Systems) on a registry of 133 CDL
block classes, one of which, `TrueHoldWithReset`, takes a local interface
([CDL coverage](docs/cdl-coverage.md#the-elementary-block-registry)). The
[product contract](docs/product-contract.md) lists what the engine promises, the limits of each
promise and the evidence for it.

---

## Who this is for

- **BAS and OEM product teams** who need a sequence runtime inside a controller or supervisory
  product, without adopting a database or a runtime framework along with it.
- **Commissioning and FDD (fault detection and diagnostics) tool authors** who need a sequence to
  give the same numbers today that it gave last quarter, and to check recorded trends against it.
- **CDL researchers and toolchain authors** who want an independent executable implementation to
  compare against.

It is not a building-automation product, a Modelica simulator or a library of sequences: it is the
engine such a product is built on. Sequences and their test vectors live in the separate
[open-control-library](https://github.com/jscott3201/open-control-library).

---

## Quickstart

Nothing is on crates.io yet, so depend on the facade package, `oce-api`, through git, pinned to a
commit:

```toml
[dependencies]
oce-api = { git = "https://github.com/jscott3201/open-control-engine", rev = "<commit-sha>" }
```

This loads an economizer fixture from the repository's test corpus and runs five frames, naming
each point by its `@id` in the CXF document
([point identities](docs/host-responsibilities.md#cxf-point-identities-are-the-authored-ids)):

```rust
use oce_api::{Engine, Value};

const ECONOMIZER: &str = "http://example.org#g36.ahu_economizer";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut engine = Engine::new(); // A pure engine: no storage backend, no database.
    let cxf_bytes = std::fs::read("crates/oce-cxf/tests/fixtures/g36/ahu_economizer.jsonld")?;
    engine.load_cxf(&cxf_bytes)?;

    // The host owns cadence and supplies every required observation on each frame.
    for index in 0..=4 {
        let time = f64::from(index);
        let observations = [
            (format!("{ECONOMIZER}.return_air_temp"), Value::Real(24.0)),
            (
                format!("{ECONOMIZER}.outdoor_air_temp"),
                Value::Real(18.0 + time),
            ),
            (format!("{ECONOMIZER}.operating_mode"), Value::Integer(1)),
        ];
        let entries: Vec<_> = observations
            .iter()
            .map(|(p, v)| (p.as_str(), v.clone()))
            .collect();
        let prepared = engine.prepare_frame(time, &entries)?;
        let completed = engine.execute_frame(prepared)?;
        println!(
            "frame {} at {}: {:?}",
            completed.sequence(),
            completed.time(),
            completed.outputs()
        );
    }
    Ok(())
}
```

To run it and the tests from a clone (the tests use [cargo-nextest](https://nexte.st);
[CONTRIBUTING.md](CONTRIBUTING.md#local-setup) lists the tools):

```bash
git clone https://github.com/jscott3201/open-control-engine
cd open-control-engine
cargo run -p oce-api --example quickstart               # the Quickstart above
cargo nextest run -p oce-api -p oce-blocks -p oce-expr  # the state-determinism subset
bash .agents/gate.sh    # the gate script; its closing report names what it cannot run locally
```

---

## The `oce` command-line tool

`oce` puts the authoring and verification loop at a shell prompt: write a sequence in a short text
form instead of JSON-LD, check it, emit CXF and replay test vectors against it. Every command
prints a JSON report and exits 0 for yes, 1 for no and 2 when it could not answer, so scripts and
agents can branch on it.

```sh
cp crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce .  # a small sequence
cargo run -p oce-cli -- validate econ_enable.oce               # findings as JSON
cargo run -p oce-cli -- emit econ_enable.oce -o econ.cxf.json  # validate, then write flat CXF
cargo run -p oce-cli -- check econ.cxf.json                    # inputs, outputs, parameters, id
cargo run -p oce-cli -- catalog CDL.Reals.PID                  # what each port and parameter means
R=crates/oce-api/tests/fixtures/library_rules/AHU-0004         # a rule and its test vectors
cargo run -p oce-cli -- verify $R/vectors.json --subject $R/rule.cxf.jsonld  # prints a receipt
```

It also formats (`fmt`), imports flat CXF (`import`), lists the vocabulary (`vocab`), prints a
content id (`id`), compares two revisions (`diff`) and checks recorded trends
(`verify --commission`). The [`oce` README](crates/leverage/oce-cli/README.md) documents every verb
and the report contract.

---

## What works today

- CXF import, and export that re-imports bit for bit ([CXF round trip](docs/cxf-round-trip.md)).
- 133 CDL elementary block classes, listed at runtime with their ports and parameter rules ([CDL coverage](docs/cdl-coverage.md#introspecting-the-registry-at-runtime)).
- 46 Guideline 36 fixtures run end to end, each with a committed whole-sequence trace ([CDL coverage](docs/cdl-coverage.md#what-supported-means-for-a-g36-sequence)).
- Complete typed frames by point name, or by slot with no per-frame allocation beyond documented exceptions ([complete-frame contract](docs/complete-frame-contract.md#current-slot-indexed-execution-api)).
- A portable state snapshot, byte-identical on x86_64 and arm64 ([state compatibility](docs/state-compatibility.md)).
- An `OCEB` compiled-schedule blob that a `no_std` target decodes and runs bit for bit like the host ([compiled-schedule blob](docs/compiled-schedule-blob.md)).
- An execution core built for Cortex-M4F, RV32IMAC and wasm32 on every engine pull request ([the core four](docs/architecture.md#no_std--alloc-the-core-four)).
- Authoring in a text or strict-JSON form, validated before the engine sees it ([authoring layer](docs/design/authoring-layer.md)).
- Vector replay with receipts, and a score for how many deliberate defects the vectors catch ([vectors](docs/design/vectors.md)).
- Recorded trends checked against a sequence under a tolerance funnel, per OBC §12 ([commissioning](docs/design/commissioning.md)).
- A canonical content id per sequence, and a structural diff of two revisions ([content id](docs/design/content-id.md), [`oce-diff`](crates/leverage/oce-diff/README.md)).

## What it does not do

- **It does not parse or flatten Modelica `.mo` source.** It runs the block graph a CXF document gives it ([details](docs/cdl-coverage.md#the-engine-does-not-read-modelica)).
- **Deferred loader signatures have been removed.** `load_from_semantic` and `load_modelica`
  are no longer callable; prepare supported CXF externally and use `load_cxf`.
- **It does not execute CDL extension blocks**, which need a Functional Mockup Unit: such a document is refused at load ([details](docs/cdl-coverage.md#what-the-engine-does-not-execute)).
- **It is not general Guideline 36 support.** It runs specific pre-flattened CXF variants ([what "supported" means](docs/cdl-coverage.md#what-supported-means-for-a-g36-sequence)).
- **It does not reproduce Modelica event iteration.** `CDL.Logical.Pre` delays by one host tick ([execution profile](docs/execution-profile.md#conformance-boundary)).
- **It has no fail-safe, staleness or safe-state policy.** That is the host's job ([host responsibilities](docs/host-responsibilities.md)).
- **`halt()` does not stop execution.** It only opens the window for parameter edits ([lifecycle names](docs/host-responsibilities.md#lifecycle-names-are-not-equipment-controls)).
- **Assertion events and `AssertLevel` are Warning-only.** `AssertLevel::default()` is now
  `Warning`; the never-emitted `AssertLevel::Error` variant was removed. This adds no escalation
  or safety policy.
- **It has no Python or WebAssembly bindings yet**, and no daemon, scheduler or database ([roadmap](#status-and-roadmap)).
- **Its external validation is narrow.** The OpenModelica and Dymola comparisons cover a few named cases ([evidence](docs/verification-evidence.md)).

---

## Status and roadmap

The current release is **v0.5.0** (November 2026), which completed the authoring layer.
`development` carries 0.6.0, the next release ([CHANGELOG.md](CHANGELOG.md#unreleased)).

| Milestone | What it delivers | State |
| --- | --- | --- |
| M1a Pure engine | An engine with no storage dependency; native x86_64 and arm64 CI | Released, v0.3.0 |
| M1b Portable core | A `no_std` execution core and the compiled-schedule blob | Released, v0.4.0 |
| M2 Authoring layer | Write a sequence in a text form instead of JSON-LD; the `oce` tool | Released, v0.5.0 |
| M3 Verification | Replay vectors, commissioning against trends, content ids, diff | In progress |
| M3b Library integration | Fetch sequences from the library by index; check that ids agree | Planned |
| API pass | Settle the public API before the bindings are built on it | Planned |
| M4 WebAssembly | Bindings, a TypeScript package, vectors replayed in a browser | Planned |
| M5 Python | Python wheels; replay and receipts from a notebook | Planned |
| M6 Reference host | Cadence, staleness limits and safe-state outputs as tested host code | Planned |
| M7 Composite lowering | Composite blocks imported as such, so the library can ship routines | Planned |
| M8 Semantics | Brick, ASHRAE 223P, QUDT and Haystack metadata carried through import and export | Planned |
| M9 BACnet device image | One `no_std` image that is a BACnet device running a sequence | Planned |

[Status and roadmap](docs/status-and-roadmap.md) has what each release delivered, what M3 has
shipped so far and what each planned milestone covers.

---

## Before you drive equipment

The engine deliberately implements **no fail-safe policy of its own**, and that is a decision your
host layer has to answer for:

- **Every boundary input is required exactly once per frame.** A missing value refuses the frame
  before any state changes; there is no sparse staging, implicit zero or hold-last execution.
- **Typed values are not sensor-quality evidence.** Frame preparation checks types and declared
  ranges, not freshness, plausibility or permission to command. Stored samples are not consulted.

Staleness limits, fault reactions and safe-state fallback belong in the host above the engine.
**[Host responsibilities](docs/host-responsibilities.md)** is the checklist; read it before wiring
anything to a physical output.

---

## Architecture

The OBC specification's metadata section (§7.17; clause 5.13 in the table of contents of
ANSI/ASHRAE Standard 231-2026) says that none of CDL's metadata affects the computation of a
control signal. The engine is built along that seam: an execution core that sees only blocks,
typed connections and values, and a storage port for everything else (point lists, trends, display
units, tags, Brick, Haystack and 223P semantics), which the host reaches and the engine never does.

![The execution core sees only blocks, connections, and values and has no database; everything non-computational sits behind the oce-store port, which only the host reaches](docs/diagrams/architecture-seam.svg)

[Architecture](docs/architecture.md) has the layers, the crate map, and the platform and MSRV
policy.

---

## How it is verified

The 46 whole-sequence traces are the engine's own output: they catch drift, not wrongness.
Correctness is bounded by 422 provenance records from a reference generator held outside the
workspace, which a CI check forbids from depending on the block library. Of its 420 signal goldens,
398 check CDL and Buildings source semantics and 22 the engine's host-tick profile. All compare
exactly, except that 21 transcendental, psychrometric and solar Real goldens are exact on qualified
Linux x86_64 and aarch64 and keep a 1e-12 aligned band on unqualified targets
([strict-bit evidence](docs/strict-bit-evidence.md)).

Per-PR, an engine change runs the determinism subset natively on both architectures in debug and
release codegen, and the scoped strict-bit subset of the conformance suite; the remainder of that
suite runs in the nightly release gate. Outside the engine, a few named cases have run through
OpenModelica against the pinned Buildings library, and one composite, `Utilities.OptimalStart`, is
replayed in closed loop against the Dymola results the Buildings repository stores. No complete
Guideline 36 sequence has been run against an external Modelica tool, and the conformance report's
two global external-comparison tiers are still skipped.

**[Verification and evidence](docs/verification-evidence.md)** sets out what each layer proves,
what it cannot, and which checks are not running.

---

## Documentation

The `docs/` pages are also published at
**[jscott3201.github.io/open-control-engine](https://jscott3201.github.io/open-control-engine/)**,
built from `main`, so the site trails `development` by a release. `TESTING.md`, `SECURITY.md` and
the crate READMEs are in the repository only. The [documentation map](docs/README.md) indexes
every page.

| Page | For |
| --- | --- |
| [Status and roadmap](docs/status-and-roadmap.md) | What each release delivered and what is planned |
| [Architecture](docs/architecture.md) | Layers, the metadata seam, the crate map, platform and MSRV |
| [Product contract](docs/product-contract.md) | The versioned boundary, its limitations and evidence |
| [Host responsibilities](docs/host-responsibilities.md) | What you must implement before driving equipment |
| [Complete-frame contract](docs/complete-frame-contract.md) | How a frame is prepared, executed or refused |
| [Execution profile](docs/execution-profile.md) | HostTick semantics, and where they differ from Modelica |
| [CDL coverage](docs/cdl-coverage.md) | Which classes and sequences run, and what "supported" means |
| [CXF round trip](docs/cxf-round-trip.md) | Export guarantees, and where export drops things |
| [CXF composite subset](docs/cxf-composite-subset.md) | The contract for tools that emit CXF for this engine |
| [Versioned facade contracts](docs/facade-contracts.md) | Identities, the catalog and the descriptors a host can pin |
| [State compatibility](docs/state-compatibility.md) | Snapshot bytes: what is portable, what is target-bound |
| [Compiled-schedule blob](docs/compiled-schedule-blob.md) | What an `OCEB` blob carries, versioning and the trust model |
| [Canonical replay record](docs/replay-record.md) | The per-frame record a host keeps to replay a run |
| [Verification and evidence](docs/verification-evidence.md) | What has been proven, and what has not |
| [Strict-bit evidence](docs/strict-bit-evidence.md) | What the per-PR native matrix proves about exact Reals |
| [Authority claims](docs/authority-claims.md) | Which published facts a machine checks, and against what |
| [CI and the gate](docs/ci-and-the-gate.md) | What runs when, and what a green check proves |
| [Benchmarks](docs/benchmarks.md) | Measured allocation, latency and throughput, per run |
| [Design notes](docs/README.md#design-notes) | The one-page decision written before each thinly specified feature |
| [`oce` command-line tool](crates/leverage/oce-cli/README.md) | Every verb, the exit codes and the JSON report |
| [Testing standard](TESTING.md) | The bar every change is held to |
| [Security](SECURITY.md) | Reporting, threat model and known limits |
| [Changelog](CHANGELOG.md) | Every notable change, by release |

---

## Contributing

Bug reports, questions and pull requests are welcome; pull requests go to the `development`
branch. [CONTRIBUTING.md](CONTRIBUTING.md) explains how changes land, and [TESTING.md](TESTING.md)
sets the bar: this engine drives physical equipment, so a behaviour change comes with edge-case
tests, exact goldens and oracle checks. Outside contributions are reviewed like any other, and
AI-assisted work is welcome when the commit discloses it, as
[CONTRIBUTING.md](CONTRIBUTING.md#commits) describes. Every pull request runs the CI gate,
summarized by one required `CI OK` status; which jobs run depends on the paths it changes
([CI and the gate](docs/ci-and-the-gate.md#lanes-what-a-pr-runs)). Coding agents start from
[AGENTS.md](AGENTS.md).

---

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you shall be dual-licensed as above, without any additional terms or
conditions.

Some material here carries its own licence: the Modelica Buildings sources and modelica-json
translations vendored under `third_party/`, the port of LBNL funnel in `oce-verify` (the one crate
licensed `(MIT OR Apache-2.0) AND BSD-3-Clause-LBNL`), and a Unicode Character Database excerpt
kept as test data. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) records each, its licence and
where the licence text is kept.
