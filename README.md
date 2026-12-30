# Open Control Engine

Run a building control sequence inside a Rust application, or test it from the
command line. Your application supplies the time and a complete set of readings.
The engine returns calculated outputs and diagnostics. Your application decides
what to do with them. **The engine has no fail-safe policy.**

| I want to… | Start here |
| --- | --- |
| Inspect a sequence without writing Rust | [Try the `oce` CLI](#try-the-oce-cli) on the included economizer example. |
| Run a sequence in my application | [Run the five-frame Quickstart](#quickstart), then embed `oce-api`. |
| Check an existing HVAC fault rule | [Verify a library bundle](#verify-a-library-bundle) and compare its evidence with your building signals. |
| Connect physical equipment | Read [Before you drive equipment](#before-you-drive-equipment) before using any output. |

**[Engine 0.14.0](CHANGELOG.md#0140---2026-12-26).** Averages, integrators, accumulating
timers, ramps and PID loops now
[hold each input until the next frame](docs/execution-profile.md#inputs-held-between-frames).
State snapshots are smaller, a host can
[declare its frame period](docs/host-responsibilities.md#time-is-host-supplied), and
[`oce verify`](crates/leverage/oce-cli/README.md) also replays in Checked execution.

**[Upgrading from 0.13.0](docs/status-and-roadmap.md#move-from-0130-to-0140)?**
Models still load and content IDs stay, but the results of eight block classes
change. Move to Library v0.4.1 in the same step, and read its
[host duties](https://github.com/jscott3201/open-control-library/blob/v0.4.1/docs/releases/v0.4.1-host-duties.md)
first. Rebuild compiled schedules from source, start with fresh state, recapture
replay records, rerun verification and add `"provided": []` to bind requests.
Version 0.14 still accepts
[some wrong parameter values](docs/host-responsibilities.md#parameter-values-that-are-checked-from-0150).
APIs and formats can change before 1.0. Nothing is published to crates.io, and
there is no release schedule or support commitment.

## Try the `oce` CLI

With Git and [the Rust toolchain](CONTRIBUTING.md#local-setup), clone the tag
for a release build. For a preview, use the exact commit named by the guide
and run the Cargo command from its root. No building connection or database is needed.

```sh
git clone --branch v0.14.0 https://github.com/jscott3201/open-control-engine
cd open-control-engine
cargo run --locked -p oce-cli -- check crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
```

Find `TOut` and `TOutCut` in the report. Both are Real inputs in kelvin.
The [authored sequence](crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce)
subtracts outdoor temperature from the cutoff and uses hysteresis to produce
`ecoEna`, a Boolean enable signal. `check` describes the loaded graph and its
content ID. It hasn't run a time series. To evaluate readings, use
[`oce replay`](crates/leverage/oce-cli/README.md#oce-replay) or the Rust example below.

## Verify a library bundle

The [Open Control Library](https://github.com/jscott3201/open-control-library)
provides rules, scenarios and point dictionaries. For example,
[AHU-0016](https://github.com/jscott3201/open-control-library/blob/v0.4.1/faults/ahu/AHU-0016/card.md)
asks whether heating and cooling valve **commands** overlap. From the engine
root, with network access and no existing `AHU-0016` directory, run:

```sh
cargo run --locked -p oce-cli -- fetch \
  AHU-0016@oce:canon1:6178acd87dbc5ff9e5df103dc8b20f95f96630020c857c31c65a3ae3713fd9dc \
  --rev 73c955e0d97e0356cc7c1797f11ff3068599fbd5
```

The revision selects [library v0.4.1](https://github.com/jscott3201/open-control-library/tree/v0.4.1);
the content ID selects the graph. [`oce fetch`](crates/leverage/oce-cli/README.md#oce-fetch)
checks the files and runs the scenarios and deliberately broken variants
(mutants) **on the engine you run**. Look for `"ok": true` and, under `fetch`,
`"differing_catches": []`: the two runs agree on the first expectation
that caught each mutant. The downloaded `AHU-0016/receipt.json` records the library's
stamped engine (0.14.0). The commands here run Engine 0.14.0.

To see the current run's totals, verify the downloaded files locally:

```sh
cargo run --locked -p oce-cli -- verify AHU-0016/vectors.json \
  --subject AHU-0016/graph.cxf.jsonld --require-mutants-caught
```

In the printed receipt, `body.totals.scenarios.pass` is 7 and
`body.mutants.caught` is 3. To reproduce the original receipt, follow the library's
[verification procedure](https://github.com/jscott3201/open-control-library/blob/v0.4.1/SCHEMA.md#verification)
with its own `ENGINE_PIN`: Engine 0.14.0, commit `e0f3815f`, for Library v0.4.1.

For a building, match each command to the correct valve on the same air handler
and convert to percent. The card asks for more before you may show a verdict: the
supply fan is proven running, and no freeze protection, valve exercise,
commissioning test or cooling with reheat to dry the air is active. While one is
active, or the site cannot tell as the card asks, the result is "not judged",
never "healthy". The library's [host duties](https://github.com/jscott3201/open-control-library/blob/v0.4.1/docs/releases/v0.4.1-host-duties.md)
say what each rule needs. Test inputs cannot establish site eligibility or prove
a valve moved. The
[Open Control Ontology](https://github.com/jscott3201/open-control-ontology)
explains extensions to Brick used in the dictionaries. The host resolves
bindings; the engine needs values, not a running ontology service.

## Quickstart

From the engine checkout root, run the compiled example:

```sh
cargo run --locked -p oce-api --example quickstart
```

This larger economizer fixture runs five frames at times 0 through 4. The
return temperature stays at 24 while outdoor temperature rises from 18 to 22.
Look for `oa_temperature_delta` falling from 6 to 2 in the output. The host
loads CXF once and names each input by its [authored point ID](docs/host-responsibilities.md#cxf-point-identities-are-the-authored-ids).

```rust
use oce_api::{Engine, Value};

const ECONOMIZER: &str = "http://example.org#g36.ahu_economizer";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut engine = Engine::new(); // A pure engine: no storage backend, no database.
    let cxf_bytes = std::fs::read("crates/oce-cxf/tests/fixtures/g36/ahu_economizer.jsonld")?;
    let (report, _model) = engine.load_cxf(&cxf_bytes)?;
    for warning in &report.warnings {
        println!("warning {}: {}", warning.code, warning.message);
    }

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
        // The frame alone holds its warnings: no later call gives them.
        for warning in completed.diagnostics() {
            println!("warning from {}: {}", warning.block, warning.message);
        }
    }
    Ok(())
}
```

To embed the engine, depend on the facade package, `oce-api`, through git, pinned to a release tag
(or to a `development` commit with `rev = "…"` for unreleased work):

```toml
[dependencies]
oce-api = { git = "https://github.com/jscott3201/open-control-engine", tag = "v0.14.0" }
```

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
- **Assertions are warnings.** A failed CDL assertion is reported on the frame and never stops or escalates execution ([product contract](docs/product-contract.md#requirements)).

Staleness limits, fault reactions and safe-state fallback belong in the host above the engine.
**[Host responsibilities](docs/host-responsibilities.md)** is the checklist; read it before wiring
anything to a physical output.

[`halt()` opens the parameter edit window](docs/host-responsibilities.md#lifecycle-names-are-not-equipment-controls);
it does not stop execution. The host owns scheduling, persistence and equipment commands.

## What runs here

The [Control Description Language](https://obc.lbl.gov/specification/cdl.html)
(CDL) describes control logic as connected blocks. The engine validates its
JSON-LD exchange format (CXF) and compiles a fixed schedule.

- **It loads CXF only.** It does not parse or flatten Modelica `.mo` source, and it has no Modelica or semantic-model loader ([details](docs/cdl-coverage.md#the-engine-does-not-read-modelica)).
- The engine refuses extension blocks requiring a Functional Mockup Unit.
  `CDL.Logical.Pre` delays by one host tick, not a Modelica event iteration.
- [Coverage](docs/cdl-coverage.md): 133 elementary block classes and 46 specific
  Guideline 36 fixture configurations across 31 class paths. These examples
  do not establish general Guideline 36 support or standards conformance.
- [Execution profile](docs/execution-profile.md) and [complete frames](docs/complete-frame-contract.md):
  timing, supported semantics and the slot-indexed path.
- [Compiled schedules](docs/compiled-schedule-blob.md) and [state compatibility](docs/state-compatibility.md):
  run the `no_std` core with `alloc` or restore a compatible snapshot.
  Engine 0.14.0 refuses 0.13.0 blobs and snapshots with `EngineVersionMismatch`. It keeps
  the execution profile's label `HostTick-v1` until event iteration lands.
- [CLI reference](crates/leverage/oce-cli/README.md): author and emit CXF,
  compare revisions, verify scenarios or check recorded trends. Exit 0 means
  yes, 1 means no and 2 means the tool could not answer.

## Architecture

The engine has no database, listener or background runtime. The host can use
`oce-store` for metadata and trends independently of computation.
[Architecture](docs/architecture.md) explains the layers, platforms and Rust versions.

![The execution core sees only blocks, connections, and values and has no database; everything non-computational sits behind the oce-store port, which only the host reaches](docs/diagrams/architecture-seam.svg)

## How it is verified

With the pinned toolchain, the same document, parameters and inputs give
bit-identical outputs on the qualified Linux x86_64 and aarch64 targets.
For other platforms, including macOS arm64, see the
[strict-bit evidence and limits on transcendental results](docs/strict-bit-evidence.md).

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

The [published book](https://jscott3201.github.io/open-control-engine/) follows
`main`. For this checkout, see the [documentation map](docs/README.md),
[product contract](docs/product-contract.md), [status and roadmap](docs/status-and-roadmap.md)
and [changelog](CHANGELOG.md).

## Contributing

Bug reports, questions and pull requests are welcome; pull requests go to the `development`
branch, and a vulnerability goes to a private advisory as [SECURITY.md](SECURITY.md) describes, not
to a public issue. [CONTRIBUTING.md](CONTRIBUTING.md) explains how changes land, and
[TESTING.md](TESTING.md) sets the bar: this engine drives physical equipment, so a behaviour change
comes with edge-case tests, exact goldens and oracle checks. Outside contributions are reviewed
like any other, and AI-assisted work is welcome when the commit discloses it
([how](CONTRIBUTING.md#commits)). Every pull request runs a CI gate, summarized by one required
status (`CI OK` into `development`, `Release OK` into `main`), but a green check does not by
itself mean a change's own tests ran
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
