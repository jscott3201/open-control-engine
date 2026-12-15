# Connector agreement evidence

Run from this change's engine checkout with a local library clone containing
`ebeca1a8c693a6ed525a7ae1832e41829f19a72c`. Supply a **new** output directory.
Use the project's shared wrapper where installed. The script archives both
repositories, never writes into the library, and only instruments the disposable
engine archive. Keep the output outside tracked sources.

```sh
bash scripts/connector-evidence/replay.sh "$LIBRARY" _connector-proof
```

The source inputs are the 300 tracked `.jsonld` and `.cxf.json` files from
`ae0c91e42f491fc08f2c685111229ed7243a09a3` plus library `.jsonld` files. Two
library manifests lack a graph. `capture.rs` runs the real facade, including
refused documents. All results below are relative to `_connector-proof/_proof/829`.

* `paths` maps zero-based row numbers to inputs. `release-B.json` compares
  release to baseline over 940 graphs. The five original synthetic graphs
  and eleven additional controls are separate. `RNQ-final.json` compares all
  956 graphs with the unconditional engine after removing instrumentation.
* `B` retains release agreement. R joins roots and direct wires, N shares erased
  declarations, Q reads connector quantity kinds. For partial modes `nested.patch`
  adapts the release nested checker to retain sources while keeping its refusals.
  Each mode has `N.json` (diagnostics, raw and effective attributes, points,
  topology, domains and ID), plus successful `N.export`, `N.state` (including
  manifest) and `N.blob` bytes. Artifact failures are in the JSON.
* `<mode>.changes.json` gives every differing before/after value or artifact
  SHA-256 relative to B. `<mode>.sources.json` associates each gain with active
  declarations, exact keys, source tokens and expanded values. Real comparisons
  use binary64 bits. `source-gaps` must be empty. `summary` includes controls.
* [expected.tsv](expected.tsv) lists every changed corpus path. `-` means unchanged.
  W warnings, E refusal, R raw attributes, A effective attributes, P points,
  T topology, D input definitions, S snapshot, X export, I ID, B blob; the number
  after `:` counts effective field gains. All omitted corpus paths are unchanged.
* `index.py` separately checks all 16 controls in each of eight modes against
  explicit load/refusal, ordered diagnostic severity, code and subject expectations.
  `mutation.py` substitutes the clean B capture for `joint_conflict` in a temporary
  RQ view and requires that exact oracle failure.
* `sidecars.rs` writes `signals.txt` in input order for every successful raw import,
  including later validation refusals. The replay checks the count and SHA-256
  against the 827 records captured before deferring source copies (`5e86355a`).
  This covers endpoint order, roles, associations, erased attributes and every
  source field, original key and exact JSON token. It complements the historical
  model projection in `parameter_grounding_corpus.rs`.
* `final` and `post` hold the same unmodified inputs before and after the version
  fence. `check_post.py` rejects differences outside the export version, blob
  version and CRC, or snapshot version, fingerprint and checksum. `goldens.txt`
  classifies the tracked pins independently, including each facade export digest.

## Interpretation

All modes load 156/254 repository, 7/46 vendor (7/44 G36) and 640/640 library
graphs. RNQ changes 52/5/4 point lists, 50/4/4 exports, 49/5/4 snapshots and
5/4/0 IDs and blobs. The two controllers gain only internal fields. Deferral
hides gains in the economizer limits and SupplySignals exports. Bounds alone on
signals, finite_frame and frame_delay do not change snapshots.

* `declared_input_attrs` and its export gain the pass-through output quantity
  and a display warning. `content_id/pass_through` gains K on `a`.
* `declared_output_attrs` and its export gain Pa, PressureDifference and
  inclusive ±50 on `uPass`. These alone change domains (+18 compiled bytes).
* ReliefFan retains `http://qudt.org/vocab/quantitykind#Pressure` on dpBui/yDpBui.
  SupplySignals, TimeSuppression and ControlLoops gain ThermodynamicTemperature
  IRIs; Q alone changes their IDs without changing points. Overrides changes
  points without changing identity. Apart from the two domain edits above, the
  semantic blob differences are confined to content ID and CRC.
* Three existing refusals gain source witnesses. `joint_conflict` refuses only
  in RQ and RNQ; `joint_kind` also refuses with Q alone. Six malformed unused
  boundary controls refuse with Q; the two valid Real roots add no points.
  The two display controls warn with N, and root priority beats lexical order.

## Import allocation peaks

The `oce-api` `facade_allocation_census` tests measured peak requested bytes
per node at 1×, 2× and 4× before (`5e86355a`) and after deferring source copies.
The attributed AddParameter chain (2,500 blocks at 1×) went from
1,882/1,883/1,883 to 1,651/1,652/1,653 (slope 1,884 → 1,653; ceiling 1,660).
Bare terms (4,096 nodes at 1×) went from 1,900/1,904/1,906 to
1,739/1,744/1,747 (slope 1,908 → 1,749; ceiling 1,800). IRI and typed terms
also pass at slopes 1,749 and 1,785. The original ceilings apply throughout.

## Regeneration

The 47 tracked blobs differ only in version and CRC. All 46 summaries change only
`engine_version`; only the Stage trace's blob hash changes, not its frames or run
digest. All 47 canonical IDs in `pin.tsv` hold. Of the 47 facade export hashes,
30 cover changed effective attributes and the new version; 17 cover the version
alone. Completeness and deferral counts hold. The low-level exporter operates on
unvalidated declarations: its nine exports and 47 stripped records change only
in the translation version, as do the six author emits. All 23 receipt changes
are confined to engine version and the resulting receipt ID.

Two CLI transcripts change semantically: `check_declared_outputs` gains Pa,
PressureDifference, ±50 and a new ID; `check_pass_through` gains K and a new ID.
The other 28 changes are version-derived. Emit reports the new translation
version; verification and commissioning report the engine version and/or receipt
ID. Fetch reports the running version, and the current synthetic index also
changes its stamped version and SHA-256. The older index keeps its original stamp.
