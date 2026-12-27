# Test an economizer

Should the economizer enable when it’s cooler outside? Test that decision
without a building connection. Start at the [matching checkout root with the CLI built](install.md).

## Inspect the wiring

```bash
target/debug/oce check crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
```

Look for `"ok": true` and `"block_count": 2`. The [authored sequence]({{file: crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce}})
connects **Subtract** to **Hysteresis**, a switch with separate on and off thresholds.
The `inputs` paths end in `TOutCut` (cutoff) and `TOut` (outdoor temperature).
Both are Real values in kelvin. The `degC` display hint doesn’t convert readings.

The graph computes `TOutCut − TOut`. Above 1 K the Boolean output `ecoEna`
turns on; below 0 K it turns off. At 0.5 K you need to know its prior state.
The `content_id` identifies the loaded model. A successful check alone tells
you nothing about which way the switch went.

## Exercise both decisions

Run the [two supplied scenarios]({{file: crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json}}). Each holds the
cutoff at 295 K and checks the output every minute from 0 through 600 seconds.

```bash
target/debug/oce verify \
  crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json \
  --subject crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
```

* **Warm:** 295 − 300 = −5 K. `warm_outside_air` expects `false`.
* **Cool:** 295 − 290 = 5 K. `cool_outside_air` expects `true`.

In the receipt, expect `body.status` to be `pass`. Each entry in `body.scenarios`
should have `frames.executed` and `instants.passed` equal to **11**.
These are independent cases. They don’t test the switch’s memory between thresholds.

## Recover from a missing file

Try the short name from the checkout root:

```sh
target/debug/oce check econ_enable.oce
```

Expect exit **2**, `"code": "not-found"` and `"ok": false`. Read `input` in the
report: the CLI takes a file path, not a catalog name. Repeat the first command
with the full relative path and confirm `ok` returns to `true`.

**Next:** [change the threshold and replay five samples](workflow.md)
or [run five Rust frames](rust.md).
