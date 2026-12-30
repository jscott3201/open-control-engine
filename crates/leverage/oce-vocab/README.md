# oce-vocab

The block vocabulary: reference text and unit facts about the 133 authorable block classes,
served beside the engine's catalog. For each class it has the upstream links; for each connector
and parameter a meaning and the unit and quantity the CDL source declares; and curated notes
written for agents. Design note: [`docs/design/vocabulary.md`](../../../docs/design/vocabulary.md)
(issue #499 is part 1 of 3: the data and this crate; issue #500, part 2, serves it through
[`oce catalog`](../oce-cli/README.md) and adds the rendered ranges and the scale-factor table).

It is a leverage crate: it depends on `oce-api` only, loads no engine and is not published. It is
**not engine behaviour**. Nothing on the load path, the emitter, the compiled-schedule blob, the
content id or a class signature hash reads it, and `oce-api`'s catalog is unchanged by it. It never
copies what the engine owns: port names and kinds, parameter types, defaults and ranges come from
`oce_api::catalog()`, `parameter_limits()`, `class_metadata()` and `class_ports()` when a view is built.

```rust
let delay = oce_vocab::class_vocab("CDL.Logical.TrueDelay").expect("an authorable class");
let delay_time = &delay.parameters[0];
assert_eq!((delay_time.name, delay_time.unit, delay_time.quantity), ("delayTime", "s", "Time"));
assert_eq!(delay_time.description, "Delay time");
for note in delay.notes_about("delayOnInit") {
    println!("{}: {}", note.kind.as_str(), note.text);
}
```

## The two files

Both live in [`data/`](data/), are embedded with `include_str!` and are parsed once
(`vocabulary()`). Both are strict JSON under the authoring wire profile: closed objects, every key
present, absent is `""` or `[]`, no `null`, keys sorted, two-space indentation, LF, one trailing
newline, ASCII only. A read is bounded like a wire document (4 MiB, 4,096-byte strings) and
refuses anything that is not the canonical spelling of what it says, with a typed `VocabError`.

Hostile input is bounded in work as well as in bytes (`tests/vocabulary/reader_bounds.rs`,
`src/vocabulary_tests.rs`):

- the **byte bound** is checked before anything is parsed, and it is the reader's only size bound.
  There is no separate list bound: an accepted document cannot hold the wire reader's 65,536 list
  items (the smallest item is 96 bytes in the canonical spelling), but a compact one fits about
  95,000 under the byte bound, and it is parsed and checked in full before it is refused as
  `NotCanonical`;
- the **closed shape** stops nesting: it is five levels deep, and a document nested a million
  deep is refused at the first level the shape does not have, never scanned to its end;
- the **join** of the two files is `n log n` in their entries: each curated class indexes its
  class's connectors and parameters once, and each curated description and note is one binary
  search. One class with 24,000 connectors and 32,000 notes naming the last one costs about 0.83
  million name comparisons; a scan per note is 498 million. The test asserts the count, not time.

### `generated.json`: never edited by hand

One entry per authorable catalog class, in catalog order:

```json
{
  "class": "CDL.Logical.TrueDelay",
  "connectors": [
    {"description": "Input signal to be delayed when it switches to true", "dims": 0, "name": "u", "quantity": "", "side": "input", "unit": ""}
  ],
  "parameters": [
    {"description": "Delay time", "name": "delayTime", "quantity": "Time", "unit": "s"}
  ],
  "upstream": true
}
```

(shown compact; the file writes one key per line.)

- **`connectors`** are declared CDL connectors, not resolved ports: a vector connector `u[nin]` is
  one entry with `dims` 1, and the engine's ports `u_1` … `u_n` are its elements
  (`ClassVocab::connector_of_port`, `port_element`). `dims` 2 is a matrix connector, whose ports
  are `y_1_1` … `y_r_c`. Inputs come first, each side in declaration order.
- **`parameters`** are in the catalog's order. An array parameter the catalog spells as a template
  (`k_<i>`, `K_<row>_<col>`) is listed once under its CDL name (`k`, `K`; `parameter_base_name`).
- **`unit`** and **`quantity`** are what the CDL source declares, in Modelica spelling (`s`, `K`,
  `1`, `1/s`; `Time`, `ThermodynamicTemperature`). Most CDL connectors declare none. Defaults and
  ranges are deliberately absent.
- **`upstream`** is false only for `CDL.Logical.TrueHoldWithReset`. The pinned Buildings
  sources have no matching `.mo` file, so it has no links and its descriptions are curated.
- **`source`** records the vendored document, its SHA-256 and the two upstream pins.

It is a projection of
[`third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld`](../../../third_party/modelica-buildings-cdl/README.md)
(modelica-json's `-o cxf --elementary --cxfCore` output at the recorded pins) through the
catalog's own names: the generator walks every class, connector and parameter `oce-api` names,
looks each up by `@id`, and reads the description and the QUDT unit and quantity identifiers back
into Modelica strings through a closed inverse of modelica-json's tables. The unit inverse is the
engine's own table, `oce_api::QUDT_UNITS`, which the loader reads a unit IRI through (issue #631).
`oce-cxf` reads explicit connector quantity kinds but does not reconstruct CDL declarations
from lossy modelica-json mappings. The generator owns the quantity inverse: both `Pressure`
and `PressureDifference` map to `q:Pressure`, so it uses the pinned `.mo` declaration to
identify `pAtm` as `Pressure`. The catalog drives the walk; the document only supplies text.

### `curated.json`: written by people

```json
{
  "class": "CDL.Logical.TrueHoldWithReset",
  "descriptions": [
    {"evidence": "…", "subject": "clr", "text": "Clear input: while true the output is false and the hold is cancelled"}
  ],
  "notes": [
    {"evidence": "…", "kind": "pitfall", "subject": "clr", "text": "Clear cancels the hold. Releasing clr with u false does not resume it; releasing clr with u still true starts a fresh hold without a new rise on u."}
  ]
}
```

Curation is **additive** in v1:

- a **description** may exist only where the generated one is `""` (four today, those of
  `TrueHoldWithReset`; `MatrixGain`'s `nout` and `nin`, which upstream declares `protected`, were
  the other two until issue #773 removed them from the catalog).
  A curated description for a subject that already has generated text is refused
  (`VocabError::CuratedReplacesGenerated`); an override with a required reason is v2;
- a **note** names its class (`subject` `""`), a connector or a parameter, and has a `kind`;
- every description and note carries **`evidence`**: where the claim comes from. It is for
  reviewers and is not shown to agents. The data types carry it (`Note::evidence`,
  `Vocabulary::curated()`), so a surface that serves agents prints a note's `kind`, `subject`
  and `text` only; `oce catalog` does, and its tests hold that over every class;
- classes are in catalog order, and a class with nothing curated is absent.

## Note kinds

| `kind` | What it says | Seeded example |
| --- | --- | --- |
| `convention` | A library convention that differs from the class default | `Logical.TrueDelay.delayOnInit = true` |
| `pitfall` | Something that looks right and is not | `Discrete.Sampler` is not a delay; `Integers.Stage` with `holdDuration = 0` can stop following its input |
| `port-order` | Which input goes where, including matrix orientation and output source indices | `Reals.Subtract` gives `u1 - u2`; `Reals.Sort.yIdx` identifies the original slot |
| `loop` | Whether a feedback loop through the class alone is an algebraic loop | `Logical.Pre` and `Discrete.UnitDelay` break one; `Latch`, `TrueDelay`, `TrueFalseHold`, `Sampler` and `ZeroOrderHold` do not |
| `units` | A unit convention the declarations do not carry | `WetBulb_TDryBulPhi` converts the input fraction to percent internally |

The kind lets a tool pick the notes that matter: a repair message for an `algebraic-loop` finding
can append the `loop` notes of the classes in the cycle.

The central assertions in `tests/vocabulary/engine_agreement.rs` count notes
by kind and list the classes with `port-order` notes. The behavioral cases
there and in the family modules check self-loops, both `delayOnInit` settings,
`TrueHoldWithReset`'s descriptions and pitfalls through loaded frames or
parameter resolution. Port-order cases distinguish inputs with swapped
operands, selector changes, asymmetric matrices or source indices. Add a
behavioral case with each new claim the engine can decide.

For example, `oce catalog CDL.Discrete.TriggeredMax` explains why an initial `u = -8`
can produce `y = -8`, then `y = 2` when the first rising edge samples `-2`. The trigger
notes describe a Boolean boundary input. A high initial level is not a rising edge;
an upstream pulse can fire during initialization. The
[Discrete traces](tests/vocabulary/engine_agreement/discrete.rs) also contrast the two
holds at and between sample instants, distinguish `TriggeredSampler`'s `y_start` from
its first sample, and check when `TriggeredMovingMean` evicts its initial sample.

The [Logical traces](tests/vocabulary/engine_agreement/logical.rs) use Boolean boundary
levels for the edge detectors. A first `u = true` with `pre_u_start = false` makes
`Edge.y` true on that frame. This describes a visible output, not whether a downstream
trigger fires. See [HostTick v1](../../../docs/execution-profile.md) for event inputs.

**Source comparison.** Between the [engine pin](https://github.com/lbl-srg/modelica-buildings/tree/a131864e4c4df22ebcd52bb8da439de0087ac365/Buildings/Controls/OBC/CDL/Logical)
and [Buildings v14](https://github.com/lbl-srg/modelica-buildings/tree/ad48324b74e9751e2e49dac5fe3c4dcb546755a2/Buildings/Controls/OBC/CDL/Logical),
`Edge` and `Pre` replace `pre(u) = pre_u_start` with `fixed=true, start=pre_u_start`
on `u`. `FallingEdge` makes that change on `not_u` alone, with the inverted seed.
`TrueFalseHold` moves both seeds to fixed starts, retaining its protected seed and
the initial `y = u` branch. The loaded cases check both initial levels, both public
seed values where available, subsequent transitions and hold expiry. `Pre` emits the
seed first, then the previous frame's input. These are engine observations, not a
v14 simulation or a claim about Modelica event iteration.

For `TrueHoldWithReset`, adding `clr` alongside `u` is a local extension. The
loaded cases establish the engine's two-input behavior. Whether an upstream
equivalent exists and where it originated remain unresolved
([PC-022](../../../docs/product-contract.md)).

The [Integer and conversion traces](tests/vocabulary/engine_agreement/integers.rs)
use exact Integer inputs with explicit bounds for wide values. For example, `Equal`
distinguishes `2^53` from `2^53 + 1`, but `IntegerToReal` maps both to the same
binary64 value. In the other direction, `RealToInteger` adds `0.5` before taking
the floor of a positive input. That addition rounds to `1.0` even for the binary64
value immediately below `0.5`. These wide and rounding cases describe the engine;
the four [portable conversion inputs](../../../tools/golden-gen/goldens/CDL/Conversions/IntegerToReal/reference.csv)
are exact. For `OnCounter`, compare the initial high boundary level (no count)
with the [sample trigger cases](../../oce-conformance/tests/open_modelica_pulse_events.rs)
where an initial sample instant can increment the count.

The [Real arithmetic cases](tests/vocabulary/engine_agreement/reals_arithmetic.rs)
compare finite results bit for bit, including signed zero and radian angles.
Checked execution refuses a nonfinite intermediate or output. For example,
`Average` can overflow at the sum before halving, while `Sqrt` of -1 fails at
the output. The cases separately check the IEEE values and domain warnings
that explicit reference execution publishes.

The [Real array cases](tests/vocabulary/engine_agreement/reals_arrays.rs)
use a two-by-three matrix so a row/column swap changes the output count.
They check each named output, including `Sort`'s one-based source indices.
An empty `MultiSum` returns zero; empty `MultiMin` and `MultiMax` resolve
but fail at checked load because their identities are infinite.

The [Real control traces](tests/vocabulary/engine_agreement/reals_control.rs)
use nonzero start times and uneven frame gaps. The first `MovingAverage`
window starts with the first frame. The divisor can switch to `delta` just
before the window fills; the history lookup still uses time minus the
effective window. `MovingAverage` and `IntegratorWithReset` hold the input of
each frame until the next one, so a frame's own input does not show in its
output. The integral of `PID` and `PIDWithReset` holds the error in the same
way; the proportional and derivative terms show the frame's own error.
The pin declares a minimum `delta` of `1e-5` s, and the engine refuses a
smaller one. `LimitSlewRate` and `Ramp` take the pin's limits as they are: a
`raisingSlewRate` below `1e-37`, a `fallingSlewRate` above `-1e-37` or a
`Td` below `1e-15` s, given or worked out, is refused, and every value inside
them runs as given. While enabled, the output of `LimitSlewRate` moves toward
the input held since the frame before, so a change shows from the next frame
on.
Disabling the limiter bypasses both filtering and limiting.

For a boundary level, an initially high
`trigger` does not reset either integrator. A later rise sets the state of
`IntegratorWithReset` directly, whereas `PIDWithReset` in PI mode subtracts
the proportional term from the requested total to find its integral state.
These are engine frame observations, not continuous-time simulations.

The pinned `GreaterThreshold` and `LessThreshold` declare a minimum of 0
for `h` and enable hysteresis at `h >= 1e-10`, and so does the engine: at
`1e-10`, returning to the threshold after a true frame keeps the output
true, and at `5e-11` or zero, of either sign, it turns off there. A load
refuses a negative `h`, which breaks the declared `final min=0`.

The [Routing cases](tests/vocabulary/engine_agreement/routing.rs) distinguish
configuration errors from runtime warnings for Boolean, Integer and Real signals.
`ExtractSignal` fixes the source of each output when the ports resolve: with three
inputs, a fourth output needs an explicit `extract_4` pointing back into the vector.
`Extractor` instead reads `index` each frame. On the same three inputs an index
of 4 selects the third input and raises `extractor-index-clamped`. A `VectorFilter`
keeps inputs in source order and requires exactly `nout` true mask entries.
For replication, `nout` counts scalar copies or whole rows: `nin = 3, nout = 2`
on a `VectorReplicator` gives six ports, with `y_2_1` starting the second row.

The [source traces](tests/vocabulary/engine_agreement/sources.rs) distinguish
model time from time since the first frame. They check a leap day, both
edges of a shifted pulse and two long steps that each cross three sample
instants. `SampleTrigger` fires once per step but raises `sample-trigger-span`
only on the first step that crosses multiple instants after initialization.
For a `TimeTable`, the first column is time. The default Real table
interpolates; Integer and Logical tables hold values and require a period.
The shared CLI fixture leaves those three tables unresolved. A separate
test supplies full matrices and compares every text line with JSON.

The [psychrometric cases](tests/vocabulary/engine_agreement/psychrometrics.rs)
distinguish formula evaluation from accuracy. At zero humidity dry air has
finite enthalpy but checked execution refuses the dew point. The wet-bulb
correlation can produce finite results outside its documented range. The
`pAtm` declaration names atmospheric pressure; the pressure quantity alone
cannot distinguish it from a pressure difference.

The [Utilities traces](tests/vocabulary/engine_agreement/utilities.rs) check
the warning message on each false `Assert` frame, including consecutive
false samples. `SunRiseSet` takes radians and a zone offset in seconds.
It updates crossed events at the observing frame. Two schedules can agree
on `sunUp` at midnight but report different next sunsets.

## The view

`vocabulary()` is the merged pair, checked against the catalog; `class_vocab(class_path)` is one
class joined with it (`ClassVocab`):

| Field | From |
| --- | --- |
| `class_path`, `upstream` | `generated.json` |
| `description` (the class one-liner) | `oce_api::class_metadata()` |
| `links` | derived from the class path and the pinned Buildings commit |
| `connectors`: name, side, dims, description, unit, quantity | the two files; `origin` says which supplied the description |
| `parameters`: the same, plus `catalog` (type, default, settable) | the two files and `class_metadata()` |
| `parameters[].range` | rendered from the rules of `oce_api::catalog()` and of `oce_api::parameter_limits()`, never stored (below) |
| `notes` | `curated.json` |

`links.pinned_source` is the class's Modelica source on GitHub at the pinned commit.
`links.latest_help` is its page in the **latest** Buildings release documentation: it follows
upstream releases and **may drift from the pin**, so label it that way wherever it is shown.

`Vocabulary::from_parts` holds the pair to the rules above and to the catalog: the classes, each
class's parameters and each named class's connectors must be exactly the catalog's, in its order,
and every connector and parameter must have a description after the merge. A build whose embedded
files break a rule panics on the first `vocabulary()` call; the tests prove they do not.

## Ranges

A parameter's range is **rendered from the engine's rules every time a view is built**
(`parameter_range(class_path, name)`, `ParameterVocab::range`); neither data file holds a bound. It is
one line of plain text per rule that constrains the parameter's *value*. The rules of
`oce_api::catalog()` come first, then those of `oce_api::parameter_limits()`, each in its own order:

| Rule kind | Line | Listed for |
| --- | --- | --- |
| `RealGreaterOrEqual`, `RealLessOrEqualConstant` | `Ti >= 1e-13`, `width <= 1.0` | the parameter |
| `RealGreaterThan`, `RealFiniteGreaterThan`, `RealFinite` | `delta > 0.0`, `pAtm > 0.0 and finite`, `shift is finite` | the parameter |
| `IntegerGreaterOrEqual`, `IntegerLessOrEqualConstant` | `nin >= 0`, `nin <= 1048576` | the parameter |
| `RealLessOrEqual` | `uLow <= uHigh` | both |
| `RealTimesIntegerInclusiveRange`, `IntegerProductLessOrEqualConstant` | `0.001 <= h * n <= 0.5`, `nout * nin <= 1048576` | both |
| `RealEqualWarning`, `RealLessOrEqualWarning`, `RealGreaterOrEqualScaledWarning` | `uLow == uHigh warns`, `debounce > feedbackDelay warns`, `period < 2.0 * minTruFalHol warns` | both |
| `IntegerArrayElementsInRange` | `1 <= extract_<i> <= nin` | the array |
| `BooleanArrayTrueCountEquals` | `the number of true msk_<i> == nout` | the array and the count |
| `RealQuotientGreaterOrEqual` | `Td / Nd >= 1e-13 if controllerType is PD or PID` | both and the mode |
| a worked-out value of `parameter_limits()` | `Td left out is checked as raisingSlewRate * 10.0` | the parameter and the one that its value comes from |

A load enforces both lists alike, but the catalog tag covers only the first. Each line of the second
therefore ends in `(not part of the catalog tag)`, the constant `NOT_IN_CATALOG_TAG`.

The engine judges `h` of `Stage` as the source writes it, `0.001/n <= h <= 0.5/n`. For some `n` the
double just outside such a limit gives a product with `n` that rounds to 0.001 or 0.5. The line shows
the product, and the engine refuses that `h`. For some `n` from 16767 on the product of the lower limit
itself rounds to below 0.001, and the engine accepts that `h`. The line about `Td / Nd` of the two PID
controllers shows the division that the engine does. No entry of the catalog has a rule of that kind.

A `warns` line names the case the engine warns about and still loads; the authoring validator
reports every such warning as an error (only `stage-zero-hold`, which no rule raises, stays advice
there; issue #879). A Real bound is spelled as Rust prints the `f64`, which
reads back to the same bits. The twelve rule kinds about a value's type (`Required`, `Boolean`,
`Real`, `EnumMembers`), an array's shape (`IntegerArrayElements`, `RealArrayElements`,
`BooleanArrayElements`, `RealMatrixElements`, `TimeTableMatrix`, `TimeTableOffset`) and port
structure (`Structural`, `StructuralArrayElements`) render nothing. The type, the default, the
template name (`k_<i>`) and the resolved ports show most of what they ask for. Ports have no range:
the catalog has no rule about a port's value.

**So no line does not mean that a load accepts every value.** These checks refuse a value and give no
line:

- its type: a value that cannot be read or is of another type, an unknown enumeration member, an Integer
  above 2^53 in magnitude on a Real parameter;
- a value that is not finite, given or worked out (`RealFinite` and `RealFiniteGreaterThan` do give a
  line);
- the shape of an array or a matrix: an element outside its length, a cell left out, too many
  cells, or a time table of one column;
- the cells of a time table: times that decrease or do not fit `timeScale`, `period` or
  `extrapolation`; in an Integer or Boolean table also a first time other than 0, and an output cell
  that is no Integer up to 2^53 in magnitude, or no 0 or 1;
- the start in Checked execution, which is the default: a `MultiMax` or `MultiMin` with `nin` 0, and
  values from which a block works out a start state that is not finite;
- the size of the whole model, which a large array or table can exceed.

The warning `stage-zero-hold`, about a `holdDuration` of 0, gives no line either.

Every `CatalogRule` is named in one total `match`, so a new rule kind does not compile until it
is rendered or listed with the twelve. `tests/vocabulary/ranges.rs` pins one example per
kind and checks every kind of line against the engine at its boundary: `class_ports` accepts the
bound and refuses the next `f64` past it, and a load warns exactly where a `warns` line says.
It also pins refusals that give no line, a time table with decreasing times among them.
107 of the 187 parameters have a range. `oce-cli`'s `tests/enforced_limits.rs` holds every row of
`parameter_limits()` to a load.

## Unit scale factors

`SCALE_FACTORS` is the closed table of unit symbols that are an exact positive integer multiple
of a base unit, with no offset (design note decision 14); `scale_factor(symbol)` looks one up.
v1 is time only:

| Symbol | Base | Factor |
| --- | --- | --- |
| `min` | `s` | 60 |
| `h` | `s` | 3600 |
| `d` | `s` | 86400 |

`degC` and `degF` (affine), `%` and prefixed SI units (`kPa`) are not in it, by ruling. The crate
states the table; scaling a written literal and checking a suffix against a declared unit belong
to the text form that reads the suffix: `oce-author` does both (issue #501), reading this table
and each parameter's declared `unit`. `oce vocab` prints it.

## Regenerating `generated.json`

The generator is a test, so it runs in the leverage lane on every leverage and engine change:

```bash
cargo nextest run -p oce-vocab                # regenerates and compares byte for byte
OCE_BLESS=1 cargo nextest run -p oce-vocab    # rewrites data/generated.json
cargo nextest run -p oce-vocab                # run it again without the switch
```

It fails, naming the class and the subject, when a catalog port or parameter is renamed, added or
removed; when the vendored document loses a node, gains one that is pinned as absent, or carries a
unit or quantity identifier outside the pinned tables; and when `generated.json` is edited. A
quantity kind with more than one inverse (`Pressure`, which modelica-json also writes for
`PressureDifference`) refuses unless the subject has a pinned resolution
(`tests/vocabulary/generator/units.rs`), which the units test then checks against the
`quantity="…"` of the vendored `.mo` declaration.

After a bless, review the diff of `data/generated.json`, say in the PR which entries moved and
why, and re-run without the switch. A pin advance re-vendors `CXF-Core.jsonld` first
([pin-advance policy](../../../third_party/modelica-buildings-cdl/README.md#pin-advance-policy)).
A class whose ports the catalog does not name (width-driven or positional) also needs a row in
`tests/vocabulary/widths.rs`.

## Curating

Edit `data/curated.json` by hand, keep it in the canonical spelling (the reader names the first
line that is not), give every entry `evidence`, and run the suite. The tests also hold every
string in both files to plain agent-facing text: no absolute path, no UUID-shaped string, no
`modelica://` link, no HTML tag, no line break, inside a length bound.

## Coverage

| | Entries | Described | Units | Quantities |
| --- | --- | --- | --- | --- |
| Classes | 133 (132 upstream, with links) | | | |
| Connectors | 322 (265 named ports, 57 vector or positional connectors) | 319 generated, 3 curated | 21 | 11 |
| Parameters | 187 | 186 generated, 1 curated | 52 | 41 |

Units in use: `s`, `rad`, `1`, `K`, `1/s`, `Hz`, `J/kg`, `Pa`. Every generated description, unit
and quantity is found in its vendored `.mo` declaration, and every unit and quantity a public
declaration carries is generated (`tests/vocabulary/declared_units.rs`). Curated: 137 notes over
all 133 authorable classes: 45 direct Reals, seven Discrete, 22 direct Logical, 21 direct Integers,
four Conversions, 15 Routing, 14 Sources, three Psychrometrics and two Utilities.
`TrueHoldWithReset` also has four curated descriptions.
The standard CLI text cases cover 134 notes; explicit matrices expose the
three remaining `TimeTable` notes in both text and JSON. See the
[curation plan](../../../docs/design/vocabulary-curation.md).
