# Embed with Rust

## Run the Quickstart

From the [matching checkout root](install.md), run the
[complete, compiled Rust example]({{file: crates/oce-api/examples/quickstart.rs}}). No CLI build is required.

```sh
cargo run --locked -p oce-api --example quickstart
```

This uses a [larger economizer model]({{file: crates/oce-cxf/tests/fixtures/g36/ahu_economizer.jsonld}})
than the two-block CLI exercise. It reads a relative file path. If the program
reports a missing file, run from the workspace root, not `crates/oce-api`.

Look for `frame 1 at 0` through `frame 5 at 4`. Return air stays at 24,
outdoor air rises from 18 to 22. The host supplies `operating_mode` as
`Value::Integer(1)` on every frame. The printed `operating_mode_real`
is a separate output: `Real(1.0)`.
Find `oa_temperature_delta` in each output list: **6, 5, 4, 3, 2**.
The sequence number counts accepted frames; it isn’t the time.

## Read the loop

{{include: crates/oce-api/examples/quickstart.rs}}

## Bring the loop into your application

Add the release to your application’s `Cargo.toml` (reuse an existing
`[dependencies]` heading). It needs Rust 1.97.0 or newer. Keep the model file available to the
application; adding a dependency doesn’t put the fixture in your working directory.

```toml names
[dependencies]
oce-api = { git = "https://github.com/jscott3201/open-control-engine", tag = "{{tag}}" }
```

Follow the [Quickstart loop]({{file: crates/oce-api/examples/quickstart.rs}}) in order:

1. Create `Engine::new()` and call `load_cxf` once with the document bytes.
   The document is CXF (Control eXchange Format), the JSON-LD form of a
   sequence, which `oce emit` [writes](workflow.md#exchange-cxf).
   In a host, keep the load report and inspect its warnings:

   ```rust
   let (report, _model) = engine.load_cxf(&cxf_bytes)?;
   for warning in &report.warnings {
       eprintln!("{}: {}", warning.code, warning.message);
   }
   ```

2. Replace the example’s `observations` with one complete sample per time.
   Keep the full authored identifiers, including the prefix before `#`.
   `Value::Integer(1)` and `Value::Real(1.0)` are different kinds.
3. Call `prepare_frame` with the time and borrowed names. The time is model
   time in seconds: finite, never before the last accepted frame, and of a
   magnitude of at most `f64::MAX / 4`. If a required reading is missing,
   correct the set before executing.
4. Pass the prepared frame to `execute_frame` once. Inspect `diagnostics()`
   alongside `outputs()` before deciding whether to use any result:

   ```rust
   let completed = engine.execute_frame(prepared)?;
   for warning in completed.diagnostics() {
       eprintln!("{}: {}", warning.block, warning.message);
   }
   ```

To handle other models, [discover required inputs](api.md).
Before sending commands, [define the host’s response to faults](design.md).
