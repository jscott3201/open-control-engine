# Edit and replay a sequence

The [warm and cool tests](sequence.md) pass.
Would raising the enable threshold from 1 K to 3 K change either result?
Try a smaller temperature difference to find out what those tests miss.

## Author a variant

At the checkout root with [the CLI built](install.md),
make a fresh working directory. Keep this shell open throughout.

```bash
sequence=crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
work=$(mktemp -d)
sed 's/^param dTHys : Real = 1$/param dTHys : Real = 3/' "$sequence" > "$work/wide.oce"
target/debug/oce validate "$work/wide.oce"
target/debug/oce check "$work/wide.oce"
```

Open both files. Only the parameter should change. Follow `dTHys` into
`Hysteresis.uHigh` and trace `sub.y` into `hys.u`. Expect successful
validation and two loaded blocks. Check warnings and compare `content_id`
with the original. A valid wire can still be the wrong wire.

Before wiring a host, [compare points, points \-\-all and doc](../README.md#inspect-the-interface).
The original requests no point list, yet needs two inputs in kelvin.

## Exchange CXF

CXF (Control eXchange Format) is the JSON-LD form of a sequence, and the
form that the engine loads.

```sh
target/debug/oce emit "$work/wide.oce" -o "$work/wide.jsonld"
target/debug/oce import "$work/wide.jsonld" -o "$work/back.oce"
target/debug/oce validate "$work/back.oce"
target/debug/oce check "$work/back.oce"
```

Compare the final ID with the variant’s. They should agree for this flat
graph. Read the import report and keep the original source. If an existing
CXF file loads but import fails, check the
[authoring subset]({{file: crates/leverage/oce-cli/README.md}}#oce-import)
before trying to edit it.

## Replay the same readings

```sh
for model in "$sequence" "$work/back.oce"; do
  target/debug/oce replay "$model" - --retain-inputs <<'CSV'
time,TOut,TOutCut
0,300,295
60,294.5,295
120,293,295
180,294.5,295
240,296,295
CSV
done
```

Check `trace.status` for five zeros in each report. Read the Boolean
`values` in `trace.outputs` alongside `trace.times` in seconds.
ΔT is the cutoff temperature minus the outdoor temperature. The last two
columns show the output at the original threshold (1 K) and the variant’s
threshold (3 K).

| Time | ΔT | 1 K | 3 K |
| --- | --- | --- | --- |
| 0 | −5 K | off | off |
| 60 | 0.5 K | off | off |
| 120 | 2 K | on | off |
| 180 | 0.5 K | on | off |
| 240 | −1 K | off | off |

At 120 seconds only the original turns on. At 180 seconds both see the
same difference as at 60 seconds, but the original remembers being on.
The earlier warm and cool differences of −5 K and 5 K still cross both
versions’ thresholds. Add the 2 K case to your expectations to distinguish them.

Missing samples? Check the [CSV column and time rules]({{file: crates/leverage/oce-cli/README.md}}#oce-replay)
and inspect refusals before interpreting zeros. Next, [trace the host loop](design.md)
or [verify a Library rule](library.md).
