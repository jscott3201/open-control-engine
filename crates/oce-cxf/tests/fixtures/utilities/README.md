# `Utilities.OptimalStart` fixtures

Four specializations of `Buildings.Controls.OBC.Utilities.OptimalStart`, one per setting of its
two configuration parameters. `tests/resolve_utilities_optimal_start.rs` imports each and pins
its ModelGraph snapshot under `fixtures/golden/utilities_*.modelgraph.txt`; `oce-conformance`'s
`utilities_optimal_start_lbnl` replays the heating and cooling ones against the Buildings
library's Dymola reference results.

| File | `computeHeating` | `computeCooling` | Calculation instances | Leaves | Upstream validation models |
| --- | --- | --- | --- | --- | --- |
| `optimal_start_heating.jsonld` | true | false | `optHea` | 40 | `OptimalStartHeating` |
| `optimal_start_cooling.jsonld` | false | true | `optCoo` | 40 | `OptimalStartCoolingPositiveStartTime`, `OptimalStartCoolingNegativeStartTime` |
| `optimal_start_heating_cooling.jsonld` | true | true | `optCoo`, `optHea` | 71 | `OptimalStartHeatingCooling` |
| `optimal_start_none.jsonld` | false | false | none | 9 | `OptimalStartNoHeatingNoCooling` |

Every other parameter has its upstream default, which is also what the five validation models
use: they set only `computeHeating` and `computeCooling`.

## Source and pin

The sources are `Buildings/Controls/OBC/Utilities/OptimalStart.mo` (git blob `ce136c0f`) and
`Buildings/Controls/OBC/Utilities/BaseClasses/OptimalStartCalculation.mo` (git blob `7bc16fc8`)
of [lbl-srg/modelica-buildings](https://github.com/lbl-srg/modelica-buildings) at the
repository's Buildings pin, commit `a131864e4c4df22ebcd52bb8da439de0087ac365`
(`third_party/modelica-buildings-cdl/README.md`). They are not vendored. Both blobs are the same
at `bdc6ba43168f05e0c0f1c524a303791ddc0515bc`, the commit the reference results were first
copied from.

## How they were made

The four files were written by a one-off flattening outside this repository, by the contributor
of GitHub #832; the tool is not in this repository. In the review of that pull request, and
again in its fix round (issue #836), each was checked here against the pinned sources by a
comparison script that is also not in the repository, on:

- the block set: every leaf's instance path and class;
- the connection nets: the connected components of the connections, with each calculation
  instance's five ports left out and, since the fix round, kept;
- the parameter values: every leaf's modifier and each constant;
- the conditional components: which remain, and with which guard;
- the root interface: each parameter's type and value, the inputs and the outputs;
- since the fix round, the declared `quantity`, `unit`, `displayUnit`, `min` and `max`.

The fix round changed the files with a script: the types of the members item 6 below lists, the
nesting of each calculation instance with its two constants, and the declared attributes. Before and
after the nesting and the type changes, each file's canonical content id and the three replays,
every output and plant state of every frame, were the same; the attributes then moved the content
ids (they enter the root's boundary labels and the inputs' bounds) and nothing in the replays.

## Differences from upstream

1. **One file per specialization, by choice.** Upstream drives `or2.u1` from `con.y` and
   `optHea.optOn`, `or2.u2` from `con3.y` and `optCoo.optOn`, and `max.u1` and `max.u2` likewise,
   one of each pair active. Each file keeps only the conditional components its two parameters
   switch on, with their connections, so that each specialization is pinned as its own snapshot
   and replayed on its own. Those components keep `S231:isConditionalComponent` and their upstream
   guard, which the importer evaluates again at load. The subset does not force the split: since
   GitHub #833 an edge with an inactive end is dropped at import, so one file holding every
   conditional component would load too (`docs/cxf-composite-subset.md`, "Active nodes"); none is
   checked in.
2. **The calculation instances declare no parameters.** Upstream binds each of
   `OptimalStartCalculation`'s five parameters to the root's of the same name
   (`final tOptMax=tOptMax`, …). In the subset a composite's own binding that names its own
   declaration is a self-reference (rule 5, `composite/declaration-cycle`), so `optHea` and
   `optCoo` declare none, and the leaves inside read the root's through the enclosing scope: the
   same values.
3. **The protected constants are the calculation's.** `tReaMin` (120 s) and `temSloDef`
   (1/3600 K/s) are `S231:Constant` nodes of each calculation instance (`S231:hasConstant`), not
   parameters of the root, so a host sees `OptimalStart`'s seven public parameters and nothing
   else. Before the fix round they were root parameters, and `tReaMin` an Integer.
4. **No access specifier or `final`.** No node carries `S231:accessSpecifier` or `S231:isFinal`;
   the engine reads neither. Which components are protected and which modifiers are final is not
   written down here.
5. **Declared attributes.** The root's parameters and ports, and each calculation instance's ports
   and constants, carry the `quantity`, `unit`, `displayUnit`, `min` and `max` upstream declares
   (`TZon(min=200, unit="K")`, `tOptMax(min=0, max=21600)`, `nDay(min=1)`, …), as the corpus
   writes them (`S231:unit`, `S231:quantity`, a typed-literal bound). The calculation's own
   parameters (item 2) carry none, and no leaf port carries any: the elementary classes declare
   none. What the engine does with them: `min=200` is the declared domain of `TZon`,
   `TSetZonHea` and `TSetZonCoo`, so frame preparation refuses a lower value; the root ports'
   unit, quantity and display unit enter the content id; a parameter's are only held to their
   shape; and a nested port's are compared with the connectors it is connected with and dropped
   (issue #829). Before the fix round no node carried any.
6. **Types.** Each parameter carries the type its class declares. Before the fix round
   `con.k`, `con3.k` and `hysOpt.pre_y_start` (Boolean upstream) and `samTemSloAve.n` (Integer)
   were typed `S231:Real`; the engine already read each in its class's type, so neither the
   content ids nor the replays moved.
7. **Spelling.** Numeric modifiers are written as decimals (`60.0` for `60`), and expressions as
   upstream writes them (`-tOptMax`, `tOptMax +11*3600`, `1/3600`). Each node's `@id` is its
   upstream instance path under the root `http://example.org#utilities.source.<file name>`. The
   root keeps upstream's icon and diagram annotations as strings; nothing else carries graphics.
