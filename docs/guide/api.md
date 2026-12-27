# Find an oce-api method

Open the [oce-api Rust reference]({{api: oce_api/index.html}}) and choose
**Search** to find a symbol. Choose **Source** beside a signature to see its
implementation in this checkout. Only `oce-api` is the host entry point;
other crates provide supporting definitions. From a symbol, press <kbd>S</kbd>
to open search, then <kbd>Shift</kbd> + <kbd>Tab</kbd> to reach **Back to the guide**.
Start
with the [executable Quickstart](rust.md) for imports
and error propagation.

## What did I load?

[`Engine::load_cxf`]({{api: oce_api/struct.Engine.html#method.load_cxf}}) returns a pair. Read [`LoadReport`]({{api: oce_api/struct.LoadReport.html}})
for warnings, model ID and block counts. Keep [`LoadedModel`]({{api: oce_api/struct.LoadedModel.html}}) if you need an
owned projection outside the engine. To trace which block drives a connector,
inspect [`Engine::topology`]({{api: oce_api/struct.Engine.html#method.topology}}) for blocks and connections.

## Which inputs must I supply?

For frame construction, use [`Engine::input_definitions`]({{api: oce_api/struct.Engine.html#method.input_definitions}})
after loading. Refresh after reconfiguration. Use the expanded paths as keys.
A declared but unused input can cause an `unused-boundary-input` warning
without becoming a required observation.

For a point browser, iterate [`Engine::io()`]({{api: oce_api/struct.Engine.html#method.io}}) or use
`io().to_vec()` for owned connector rows. The host filters by controlled device.

[point_list()]({{api: oce_api/struct.Engine.html#method.point_list}}) returns executable
root declarations only when the model requests a list. Inspect
[semantic_interface()]({{api: oce_api/struct.Engine.html#method.semantic_interface}}) for ordered evidence and
[compare the CLI views](../README.md#inspect-the-interface).

## Did the frame run?

[`Engine::prepare_frame`]({{api: oce_api/struct.Engine.html#method.prepare_frame}}) checks the observations without ticking. After successful
[`execute_frame`]({{api: oce_api/struct.Engine.html#method.execute_frame}}), read [`CompletedFrame`]({{api: oce_api/struct.CompletedFrame.html}}) for time,
sequence, outputs and assertion diagnostics. Keep that result for the sample;
don’t execute again to retrieve it. For a refusal, handle the typed
[`OcError`]({{api: oce_api/enum.OcError.html}}) in the host.

## What should I save?

* **Interchange:** call [`export_cxf`]({{api: oce_api/struct.Engine.html#method.export_cxf}}). On success, check
  [`ExportReport::complete()`]({{api: oce_api/struct.ExportReport.html#method.complete}}).
  Losing a captured endpoint returns io-identity-loss with no bytes or report.
* **Startup:** [`compile_blob`]({{api: oce_api/struct.Engine.html#method.compile_blob}}) captures a compiled
  schedule. Keep the original model so you can rebuild it after an upgrade.
* **Continuation:** pair [`state_snapshot`]({{api: oce_api/struct.Engine.html#method.state_snapshot}}) and [`restore_state`]({{api: oce_api/struct.Engine.html#method.restore_state}})
  for compatible state. A compiled schedule alone won’t resume the last frame.
  A snapshot names its program by an identity. Save
  [`program_manifest`]({{api: oce_api/struct.Engine.html#method.program_manifest}}) once for each program if
  you want to know what changed when a restore is refused.

See the engineering book’s [versioned facade contracts](../facade-contracts.md)
for guarantees and the [host boundary](design.md) for recovery decisions.
