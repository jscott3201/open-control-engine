# Read a point list and audit a declaration

Save this example as `gain.jsonld`. A gain takes one input and drives a named output.
The input requests a quarter-second trend. The root requests a list.

```json
{
  "@context": {"S231":"http://data.ashrae.org/S231#"},
  "@graph": [
    {"@id":"urn:gain","@type":"S231:Block","S231:hasInput":[{"@id":"urn:gain.u"}],"S231:hasOutput":[{"@id":"urn:gain.y"}],"S231:containsBlock":[{"@id":"urn:gain.g"}],"urn:oce:io":"{\"generatePointlist\":true}"},
    {"@id":"urn:gain.g","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter","S231:hasParameter":[{"@id":"urn:gain.g.k"}],"S231:hasInput":[{"@id":"urn:gain.g.u"}],"S231:hasOutput":[{"@id":"urn:gain.g.y"}]},
    {"@id":"urn:gain.g.k","@type":"S231:Parameter","S231:isOfDataType":{"@id":"S231:Real"},"S231:value":{"@value":"2.0","@type":"http://www.w3.org/2001/XMLSchema#double"}},
    {"@id":"urn:gain.g.u","@type":"S231:RealInput","S231:isOfDataType":{"@id":"S231:Real"}},
    {"@id":"urn:gain.g.y","@type":"S231:RealOutput","S231:isOfDataType":{"@id":"S231:Real"},"S231:isConnectedTo":[{"@id":"urn:gain.y"}]},
    {"@id":"urn:gain.u","@type":"S231:RealInput","S231:isOfDataType":{"@id":"S231:Real"},"S231:isConnectedTo":[{"@id":"urn:gain.g.u"}],"urn:oce:io":"{\"physical\":\"sensor\",\"hardwired\":false,\"trend\":{\"interval\":0.25}}","urn:oce:semantic-records":"[{\"language\":\"V\",\"version\":\"1\",\"format\":\"a/b\",\"payload\":\"keep\"},{\"language\":\"OCE-Point\",\"version\":\"1\",\"format\":\"application/json\",\"payload\":\"{\\\"label\\\":\\\"Fan\\\",\\\"provisional\\\":false}\"},{\"language\":\"OCE-Point\",\"version\":\"1\",\"format\":\"application/json\",\"payload\":\"{\\\"label\\\":\\\"Other\\\"}\"}]"},
    {"@id":"urn:gain.y","@type":"S231:RealOutput","S231:isOfDataType":{"@id":"S231:Real"}}
  ]
}
```

```sh
oce id gain.jsonld
oce points gain.jsonld
oce points --json gain.jsonld
oce points --all gain.jsonld
oce points --all --json gain.jsonld
oce doc gain.jsonld
oce doc --json gain.jsonld
oce doc --from cxf - < gain.jsonld
```

Expected ID: `oce:canon1:13a7b373b4ef274693e191ab7b063af241d8fe95712e2b052e8dca08b142aeee`.
The first line of `points` reads:

```text
List: on · 2 of 2 declarations listed · 2 connectors · 1 required input · 1 receipt · 1 alias
```

Remove the root `urn:oce:io` member and run `oce points gain.jsonld` again. The ID
stays the same, the list is off by default and zero declarations are listed. Inspect
`oce points --all gain.jsonld` or `Engine::io()` before deciding which inputs are needed.
The key `urn:gain.u` is still required. A computation ID does not authenticate metadata.

## Reading the reports

Use `--json` for the sorted `oce-report/1` document. Complete example outputs are pinned
in the [points](tests/fixtures/runs/points_gain_json.txt),
[all views](tests/fixtures/runs/points_all_gain_json.txt) and
[documentation](tests/fixtures/runs/doc_gain_json.txt) transcripts.

* Every success shows `root`, nullable `controlled_device` (a label, never a filter),
  `content_id`, `discovery`, `counts` and `list_request` (`off-by-default`, `explicit-off`,
  `on`). `enabled_empty` means on but no executable declarations. Only the six signal
  classes add up to connectors: analog (Real or Integer), digital (Boolean), enumerated,
  each In or Out. Counts of listed declarations, receipts, aliases and required inputs overlap.
* `points` contains only listed executable root declarations. `--all` replaces that array
  with `declarations`, `connectors` and `keys` in expanded path order. Read `required`,
  `receipt`, `diagnostic_output` and `connector` independently. The receipt `urn:gain.y`
  names driver `urn:gain.g.y`; the driver itself is diagnostic. A direct wire instead
  links reciprocal peers, with no separate alias. Unused inputs, undriven outputs and
  metadata-only declarations keep `execution_omission` even when `list_omission` names
  an off switch. When on, an omitted declaration is `not-executable`.
* Effective domains have inclusive bounds: Integer decimal strings, Real nullable ends
  with finite `value` and exact 16-digit binary64 `bits`, Boolean no bounds, Enum class
  and ordinals 1 through `max`. A metadata-only String has `domain: null` (`String domain=null`
  in text). Output bounds describe signals. `settings` belongs to
  that declaration alone. Null physical means unknown; `hardwired` is a request (null
  defaults false), not installation evidence. A null trend is unspecified. Zero seconds
  requests on-change, positive seconds periodic. Missing `enable` is null with `enabled`
  true; disabled requests retain their interval. The host controls sampling.
* `doc` adds ordered, unmodified record tuples and per-field evidence. Only OCE-Point
  version 1 in `application/json` contributes claims. Record 0 here is opaque; confirmed
  label `Fan` is at `effective_ordinal` 1 despite tentative disagreement from record 2.
  Only explicit `provisional:false` confirms. Conflicting confirmed claims are disputed
  with no effective ordinal; tentative-only fields have none either. `missing` lists
  absent fields. A source unit does not override computation units.
* Child links retain original IRI, owner and zero-based side index. `doc` adds configured
  port names, one-based element indices, connector description origin and scoped notes.
  `missing-class` or `missing-connector` means no vocabulary or no unique connector
  match. Parameter notes are not class notes. Neither vocabulary nor a claim proves wiring.

## Automation and limits

Like `check`, `--from` overrides extension detection (`.oce` text, `.jsonld` or `.cxf.json`
CXF, other `.json` wire); stdin requires it. `--namespace` is for authored inputs only.
Warnings still load (exit 0); `load_warnings` shows the first 64 codes beside the total.
Authored error findings exit 1; refusals exit 2. Both write JSON even in human mode.
Usage errors go to stderr only. Global `--render auto|always|never` controls separate
stderr diagnostics, not the product. Untrusted controls are escaped within each field.

Selected stdout including escapes and final LF is limited to 32 MiB. `report-too-large`
replaces the entire document; `inventory-inconsistent` refuses an impossible join.
`doc` resolves each exact class and typed flattened parameter table once per run,
sharing a budget of 4,194,304 constructed 64-bit words and 65,536 scalar ports.
`class-ports-refused` includes a `cause` such as `scalar-ports-exceeded` or
`constructed-words-exceeded`. Use `oce points --all` to inspect the inventory without
that vocabulary probe.
