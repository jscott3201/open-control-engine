# Explicit connector quantities (#1116)

Run from this candidate's repository root with Python 3.12+, Git, the workspace
toolchain and both repositories' history. Use a fresh output directory. The arguments
after the Library path are the local serialization wrapper, prepended to each build.

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
  python3 scripts/quantity-evidence/run.py _proof/1116/replay \
  ../../open-control-library bash ../../open-control-engine/.agents/time-heavy.sh
python3 scripts/quantity-evidence/compare.py _proof/1116/replay
```

`run.py` archives Engine `68bd425a7005e1e71d1821b4db8730830b1644f7`
and adds the capture example only there. Base uses that reader unchanged. The other
builds overlay all changed production sources under `crates/**/src/` relative to
that base (`overlay.txt`), including the shared spelling checks. The intervening
Logical vocabulary change at `a8f3de3d` changes no loader sources. Marker-only skips
literal claims, fallback-only skips marker claims, combined skips neither. Isolation
is at claim collection, after shared namespace checks. Inspect `<mode>.rs` for the
exact readers. No producer runs: namespace, unit and display spellings come from
the same bytes in every mode.

## Corpus and checks

`*-graph-blobs.tsv` lists Git blobs selected by suffix (`.jsonld`, `.cxf.json`)
and top-level `@graph` array, before loading, including vendor and invalid inputs.
Engine `0462b0c5aef9fb006d9a84e55ffc19e9b2033040` has 300, unchanged through
the implementation base. Library `5ce3e70ef562035edfbd274a1d06609708a92802`
has 139 subjects and 501 mutants. Only `routine-derivation-manifest.jsonld` and
`routine-semantic-profile.jsonld` under `tools/lint/tests/fixtures/routine_semantics/`
lack graph arrays. See the [independent expanded-key scan and 13 upstream probes](https://github.com/jscott3201/open-control-engine/pull/1115#issuecomment-7784332532)
for scan scope, module hashes and results at `834ef257`. The upstream reader
accepts false as plain pressure and ignores true on TemperatureDifference; the
engine refuses both. Upstream reads fallback text but ignores the engine's native
`S231:quantity` export.

`manifest.tsv` pins all 954 paths by SHA-256. Each `<mode>.jsonl` records one
path and result per line. A second process must reproduce the entire file
byte-for-byte in `<mode>-repeat.jsonl`. Reject duplicate rows and manifest paths.
Compare full path sets and input hashes, import and
validation diagnostics, signal evidence, declared and unified attributes, facade
errors or warnings, IDs, labels, point and interface data, topology, domains,
exports, blobs, snapshots and frame results. Structured debug digests are for
this same-toolchain comparison only. Probe time is zero; Real inputs use 1.25
clamped to bounds, others use minimum, maximum or zero in that order. Compare
Real output bits exactly. The comparator must catch an omitted path, a changed
quantity, one flipped output bit, substitution of a bare marker for its typed
source token, and substitution of the unlabeled export for the fallback export.

The initial four runs matched on every tracked row. Engine loaded and executed 163/300;
137 load refusals matched. Library loaded 640/640; 612 frames succeeded and
28 returned identical numeric faults.
Both blob lists and the nine original direct-wire inputs matched #1111 byte for byte.

## Direct-wire controls

These rows expose the sorted source tuples (original endpoint, field, key and
unmodified JSON token), the input declaration and output attributes, and both
minted ports after validation. `compare.py` specifies them independently, including
rollback for conflicts and the exact fields absent on refusal. It pins both output
bits, all four point labels and the IDs below. Successful point, topology, export,
blob and snapshot digests must match the unchanged base's corresponding plain,
hash, native, authored or missing reference. Input definitions, domains and the
interface must always match the base's missing case. The facade fan-out test
also repeats import and load with a padded marker and 128 peers.

Start with `oce-api/tests/fixtures/content_id/pass_through.jsonld`, Pa on
`ex.pass.b`. A success symbol means **both** `ex.pass.a` and `ex.pass.b` have
that quantity, no load warnings, and the following `oce:canon1:` suffix:

| Symbol | Quantity | Suffix |
|---|---|---|
| P | `http://qudt.org/vocab/quantitykind/Pressure` | `a9782b16d3f1b4bbbb410b3b180b186bd8211ac9a3650c0bcccc4263b2cdb77e` |
| H | `http://qudt.org/vocab/quantitykind#Pressure` | `4504908a541bf982d63ec0ddd21fb5268371531dcdc64e6cc36da304e5c1b7c5` |
| D | `PressureDifference` | `7cf09a3c146a11ea44e268f0492b0695657d01faab8bf5364782ee661a52762c` |
| C | `CustomQuantity` | `13c76108e1343b2b9e288ee005b558c5bfa19ce54632c3c98adcab6c2a517c07` |
| N | absent | `265b2f5246822d2fb66b3c7c214c5db22a7510ddf522713e9630f44576db407a` |

X = `unit-quantity-mismatch`, M = `malformed-document`, U = `non-subset-construct`;
each is a single error with no loaded ID or endpoints.

| Input | Base | Marker | Fallback | Combined |
|---|---|---|---|---|
| plain | P | P | P | P |
| hash | H | H | H | H |
| delta, typed_delta | P | D | P | D |
| different_end (marked vs plain) | P | X | P | X |
| explicit_conflict (marked vs native D) | X | D | X | D |
| missing | N | N | N | N |
| unmapped | N | N | C | C |
| authored | C | C | C | C |
| native | D | D | D | D |
| joint (marked vs literal P) | P | D | P | X |
| false | P | U | P | U |
| bad (numeric fallback) | N | N | M | M |
| orphan | N | M | N | M |
