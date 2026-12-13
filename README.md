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
  run and across Linux x86_64 and aarch64, checked against committed goldens on both for every
  pull request that changes the engine. Exactness is qualified for those two targets with the
  pinned toolchain; elsewhere, macOS arm64 included, 21 transcendental Real results keep a
  documented 1e-12 band ([strict-bit evidence](docs/strict-bit-evidence.md)).
- **A library and nothing else.** The engine has no `main`, daemon, network listener, async runtime
  or database. Points, trends, tags and persistence sit behind a storage port your application
  implements.
- **Small enough for a controller.** The execution core builds `#![no_std]` on `core` and `alloc`
  alone, for Cortex-M4F, RV32IMAC and wasm32 on every engine change. A loaded sequence compiles
  into a blob that reproduces the host's results under wasmtime (`wasm32-wasip1`) on every engine
  change and, for one fixture, in a bare-metal firmware image in emulation (QEMU, nightly).

**Maturity:** pre-1.0 and not published to crates.io. Until 1.0 the APIs and formats are not
frozen and breaking changes are expected; there is no release schedule or support commitment. It
runs 46 fixture configurations of ASHRAE Guideline 36 (High-Performance Sequences of Operation for
HVAC Systems), covering 31 of its class paths, on a registry of 133 CDL block classes
([coverage, and one known interface difference](docs/cdl-coverage.md#the-elementary-block-registry)).
The [product contract](docs/product-contract.md) lists what it promises and the evidence. **It
implements no fail-safe policy:** read [Before you drive equipment](#before-you-drive-equipment)
before connecting it to anything physical.

## Who this is for

- **BAS (building automation system) and OEM product teams** who need a sequence runtime inside a
  controller or supervisory product, without adopting a database or a runtime framework with it.
- **Commissioning and FDD (fault detection and diagnostics) tool authors** who need a sequence to
  give the same numbers today that it gave last quarter, and to check recorded trends against it.
- **CDL researchers and toolchain authors** who want an independent executable implementation to
  compare against.

It is not a building-automation product, a Modelica simulator or a library of sequences: it is the
engine such a product is built on. Sequences and their test vectors live in the separate
[open-control-library](https://github.com/jscott3201/open-control-library).

## Quickstart

Start with the [`oce` tool](#the-oce-command-line-tool) if you write or verify sequences; embed
`oce-api` if your product runs them. To try the engine, clone the repository and run the Quickstart
below and the tests (the tests use [cargo-nextest](https://nexte.st);
[CONTRIBUTING.md](CONTRIBUTING.md#local-setup) lists the tools and the full gate):

```bash
git clone https://github.com/jscott3201/open-control-engine
cd open-control-engine
cargo run -p oce-api --example quickstart               # the Quickstart below
cargo nextest run -p oce-api -p oce-blocks -p oce-expr  # the state-determinism subset
```

The Quickstart reads an economizer fixture from the clone by a relative path and runs five frames,
naming each point by its `@id` in the CXF document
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

To embed the engine, depend on the facade package, `oce-api`, through git, pinned to a release tag
(or to a `development` commit with `rev = "…"` for unreleased work):

```toml
[dependencies]
oce-api = { git = "https://github.com/jscott3201/open-control-engine", tag = "v0.10.0" }
```

## The `oce` command-line tool

`oce` puts the authoring and verification loop at a shell prompt: write a sequence in a short text
form instead of JSON-LD, check it, emit CXF and replay test vectors against it. Most commands
print a JSON report, and every command exits 0 for yes, 1 for no and 2 when it could not answer,
so scripts and agents can branch on it.

```sh
cp crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce .  # a small sequence
cargo run -p oce-cli -- validate econ_enable.oce               # findings as JSON
cargo run -p oce-cli -- emit econ_enable.oce -o econ.cxf.json  # validate, then write flat CXF
cargo run -p oce-cli -- check econ.cxf.json                    # inputs, outputs, parameters, id
cargo run -p oce-cli -- catalog CDL.Reals.PID                  # what each port and parameter means
R=crates/oce-api/tests/fixtures/library_rules/AHU-0004         # a rule and its test vectors
cargo run -p oce-cli -- verify $R/vectors.json --subject $R/graph.cxf.jsonld  # the run's receipt
```

It also formats (`fmt`), imports flat CXF (`import`), lists the vocabulary (`vocab`), prints a
content id (`id`), compares two revisions (`diff`), checks recorded trends (`verify --commission`),
replays CSV observations (`replay`) and retrieves and verifies a library bundle by id (`fetch`).
The [`oce` README](crates/leverage/oce-cli/README.md) documents every verb and the report contract.

## What works today

- CXF import, and export under a documented round-trip contract ([CXF round trip](docs/cxf-round-trip.md)).
- 133 CDL elementary block classes, listed at runtime with their ports and parameter rules ([CDL coverage](docs/cdl-coverage.md#introspecting-the-registry-at-runtime)).
- 46 Guideline 36 fixture configurations run end to end, each with a committed whole-sequence trace ([CDL coverage](docs/cdl-coverage.md#what-supported-means-for-a-g36-sequence)).
- Complete typed frames, addressed by point name or by slot (an index resolved once), with no per-frame allocation on the slot path beyond documented exceptions ([complete-frame contract](docs/complete-frame-contract.md#current-slot-indexed-execution-api)).
- A portable state snapshot, byte-identical on x86_64 and arm64 ([state compatibility](docs/state-compatibility.md)).
- An `OCEB` compiled-schedule blob (the frozen schedule in a compact binary form) that a `no_std` target runs without the CXF importer, checked under wasmtime on every engine change and, for one fixture, in QEMU nightly ([compiled-schedule blob](docs/compiled-schedule-blob.md)).
- Authoring in a text or strict-JSON form, validated before the engine sees it ([authoring layer](docs/design/authoring-layer.md)).
- Test-vector replay with receipts (a record of each run with a stable id), and recorded trends checked against a sequence within a tolerance funnel (an envelope in time and value, per OBC §12) ([vectors](docs/design/vectors.md), [commissioning](docs/design/commissioning.md)).
- A canonical content id per sequence, and a structural diff of two revisions ([content id](docs/design/content-id.md), [`oce-diff`](crates/leverage/oce-diff/README.md)).

## What it does not do

- **It loads CXF only.** It does not parse or flatten Modelica `.mo` source, and it has no Modelica or semantic-model loader ([details](docs/cdl-coverage.md#the-engine-does-not-read-modelica)).
- **It does not execute CDL extension blocks**, which need a Functional Mockup Unit: such a document is refused at load ([details](docs/cdl-coverage.md#what-the-engine-does-not-execute)).
- **It is not general Guideline 36 support.** It runs specific pre-flattened CXF variants ([what "supported" means](docs/cdl-coverage.md#what-supported-means-for-a-g36-sequence)).
- **It does not reproduce Modelica event iteration.** `CDL.Logical.Pre` delays by one host tick ([execution profile](docs/execution-profile.md#conformance-boundary)).
- **`halt()` does not stop execution.** It only opens the window for parameter edits ([lifecycle names](docs/host-responsibilities.md#lifecycle-names-are-not-equipment-controls)).
- **Assertions are warnings.** A failed CDL assertion is reported on the frame and never stops or escalates execution ([product contract](docs/product-contract.md#requirements)).
- **It has no Python or JavaScript bindings yet**, and no daemon, scheduler or database; a blob runs under wasmtime today, and browser bindings are planned ([roadmap](#status-and-roadmap)).

## Before you drive equipment

The engine deliberately implements **no fail-safe policy of its own**, and that is a decision your
host layer has to answer for:

- **Every boundary input is required exactly once per frame.** A missing value refuses the frame
  before any state changes; there is no sparse staging, implicit zero or hold-last execution.
- **Typed values are not sensor-quality evidence.** Frame preparation checks types and declared
  ranges, not freshness, plausibility or permission to command. Stored samples are not consulted.
- **Non-finite Real inputs are refused by default.** `InputNonFinite` names the input; the host
  substitutes a finite observation or holds the frame
  ([details](docs/host-responsibilities.md#refuse-non-finite-real-inputs)).
- **Frames use Checked arithmetic by default.** A live NaN or infinity produced inside the
  model refuses the attempted frame and leaves the last accepted frame intact. To run the
  reference equations, construct `Engine::with_execution_mode(ExecutionMode::Reference)`.

Staleness limits, fault reactions and safe-state fallback belong in the host above the engine.
**[Host responsibilities](docs/host-responsibilities.md)** is the checklist; read it before wiring
anything to a physical output.

## Status and roadmap

The current release is **v0.10.0** (December 2026), registry and library integration.
`oce fetch` retrieves and verifies a library bundle by id, `oce replay` prints a trace from
observations, and hosts can start independent runs from one load. Hosts upgrading from 0.9.0
must [recompile blobs and start with fresh state](CHANGELOG.md#0100).
`development` carries **0.11.0** for the [integer literal change](docs/design/content-id.md).
[Status and roadmap](docs/status-and-roadmap.md) has the detail behind each row, and
[CHANGELOG.md](CHANGELOG.md) every change.

| Milestone | What it delivers | State |
| --- | --- | --- |
| Pure engine (M1a) | An engine with no storage dependency; native x86_64 and arm64 CI | Released, v0.3.0 |
| Portable core (M1b) | A `no_std` execution core and the compiled-schedule blob | Released, v0.4.0 |
| Authoring layer (M2) | Write a sequence in a text form instead of JSON-LD; the `oce` tool | Released, v0.5.0 |
| Verification (M3) | Replay vectors with receipts and mutant scores, tolerance funnels, commissioning against trends, content ids, diff | Released, v0.6.0 |
| 0.7.0 Correctness and reader hardening | `SampleTrigger` before `t = 0`, `Stage` that follows its input, dwell expiry within a rounding tolerance, a CXF reader that refuses repeated members and holds the worst case found under 200 MB | Released, v0.7.0 |
| 0.8.0 Clock tolerance | Pulse edges tolerate clock rounding, `MovingAverage` switches divisors on the first full-window frame, and periodic samples use the clock spacing at each boundary | Released, v0.8.0 |
| 0.9.0 API stabilization | Checked host execution, canonical port names, coded warnings and constructors for caller-built records | Released, v0.9.0 |
| Registry and library integration (M3b) | Fetch and verify bundles by id, replay observations, check the library nightly and reuse validated loads | Released, v0.10.0 |
| 0.11.0 Correctness pass | CXF input checks and resource bounds, commissioning false passes and the `Stage` latch on restore | Planned |
| 0.12.0 Semantics (M8) | Semantic records carried through import and export, physical and trend metadata on I/O, unit and quantity-kind propagation, and Brick binding | Planned |
| Python (M5) | Python wheels; replay and receipts from a notebook | Planned |
| WebAssembly (M4) | JavaScript bindings, a TypeScript package, vectors replayed in a browser | Planned |
| [1.0 gate](https://github.com/jscott3201/open-control-engine/issues/1012) | M1–M5, M8's facade changes, the library at L5 and a `cargo public-api` baseline | Planned |
| Composite lowering (M7) | Composite blocks imported as such, so the library can ship routines | After 1.0 |
| Reference host (M6) | Cadence, staleness limits and safe-state outputs as tested host code | After 1.0 |
| BACnet device image (M9) | One `no_std` image that is a BACnet device running a sequence | After 1.0 |

## Architecture

The OBC specification's metadata section (§7.17; clause 5.13 in the table of contents of
ANSI/ASHRAE Standard 231-2026) says that none of CDL's metadata affects the computation of a
control signal. The engine is built along that seam: an execution core that sees only blocks,
typed connections and values, and a storage port for everything else (point lists, trends, display
units, tags, Brick, Haystack and 223P semantics), which the host reaches and the engine never does.
[Architecture](docs/architecture.md) has the layers, the crate map, and the platform and MSRV
policy.

![The execution core sees only blocks, connections, and values and has no database; everything non-computational sits behind the oce-store port, which only the host reaches](docs/diagrams/architecture-seam.svg)

## How it is verified

The 46 committed whole-sequence traces are the engine's own output: they catch drift, not
wrongness. Correctness is checked against reference results from an independent generator kept
outside the workspace, which CI forbids from depending on the engine's block library. On every
engine change, CI runs the determinism subset in four native Linux cells (x86_64 and aarch64,
debug and release), the strict-bit cases and the blob round trip; the full reference comparison
runs nightly and on release pull requests. A few named cases have also been compared with
OpenModelica runs of the Modelica Buildings Library, and one composite is replayed in closed loop
against the Dymola results the Buildings repository stores. No complete Guideline 36 sequence has
been run against an external Modelica tool yet. **[Verification and evidence](docs/verification-evidence.md)**
says what each layer proves, what it cannot, and which checks are not running.

## Documentation

The `docs/` pages are also published at
**[jscott3201.github.io/open-control-engine](https://jscott3201.github.io/open-control-engine/)**,
built from `main`, so the site trails `development` by a release. Start with the pages below; the
[documentation map](docs/README.md) lists every page.

| Page | For |
| --- | --- |
| [Status and roadmap](docs/status-and-roadmap.md) | What each release delivered and what is planned |
| [Architecture](docs/architecture.md) | Layers, the metadata seam, the crate map, platform and MSRV |
| [Host responsibilities](docs/host-responsibilities.md) | What you must implement before driving equipment |
| [Product contract](docs/product-contract.md) | The versioned boundary, its limitations and evidence |
| [CDL coverage](docs/cdl-coverage.md) | Which classes and sequences run, and what "supported" means |
| [CXF composite subset](docs/cxf-composite-subset.md) | The contract for tools that emit CXF for this engine |
| [Verification and evidence](docs/verification-evidence.md) | What has been proven, and what has not |
| [`oce` command-line tool](crates/leverage/oce-cli/README.md) | Every verb, the exit codes and the JSON report |
| [Testing standard](TESTING.md) | The bar every change is held to |
| [Security](SECURITY.md) | Reporting, threat model and known limits |
| [Changelog](CHANGELOG.md) | Every notable change, by release |

## Contributing

Bug reports, questions and pull requests are welcome; pull requests go to the `development`
branch, and a vulnerability goes to a private advisory as [SECURITY.md](SECURITY.md) describes, not
to a public issue. [CONTRIBUTING.md](CONTRIBUTING.md) explains how changes land, and
[TESTING.md](TESTING.md) sets the bar: this engine drives physical equipment, so a behaviour change
comes with edge-case tests, exact goldens and oracle checks. Outside contributions are reviewed
like any other, and AI-assisted work is welcome when the commit discloses it
([how](CONTRIBUTING.md#commits)). Every pull request runs the CI gate, summarized by one required
`CI OK` status, but a green check does not by itself mean a change's own tests ran
([CI and the gate](docs/ci-and-the-gate.md#dev-light-release-heavy)). Coding agents start from
[AGENTS.md](AGENTS.md).

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you shall be dual-licensed as above, without any additional terms or
conditions.

The Modelica Buildings sources and translations vendored under `third_party/`, the LBNL funnel
port in `oce-verify` and a Unicode data excerpt kept as test data carry licences of their own;
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) records each one and where its licence text is.
