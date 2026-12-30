# CDL coverage: what "supported" means

For anyone asking "does this run *my* sequence?" This page states which CDL classes the engine
implements, what the 46 conformance fixtures actually are, and — the part that matters most —
what the word "supported" is doing in each of those sentences.

## The standard this page measures against

CDL is published as **ANSI/ASHRAE Standard 231-2026**, *A Control Description Language for
Building Environmental Control Sequences*. This project claims no conformance to the standard.
This page measures coverage of two public things: the
[OpenBuildingControl (OBC) specification](https://obc.lbl.gov/specification/index.html), which is
the informal text of the same language, and the CDL classes of the Modelica Buildings Library
vendored under `third_party/modelica-buildings-cdl/`.

This project has read the standard's published table of contents, not its text. A clause number
of the standard cited in this documentation comes from that table: metadata is §5.13, the Control
Exchange Format (CXF) is §6 and the elementary blocks are §7. The OBC specification numbers its
sections differently: metadata is OBC §7.17 and CXF is OBC §8. An OBC section number cited here is
the public specification's as it was numbered on 2026-11-09. A page that cites the metadata rule
names both (OBC §7.17; ANSI/ASHRAE 231-2026 §5.13).

The standard's table of contents lists no verification, conformance or code-generation clause.
Checking a real controller against a sequence is OBC §12 (Verification), and the
[commissioning verifier](design/commissioning.md) follows that section.

**Elementary blocks.** The standard's public page says: "The normative definitions of elementary
blocks in Standard 231 are based on the LBNL Modelica Buildings Library version 12.1.0"
([data.ashrae.org/standard231](https://data.ashrae.org/standard231/), read 2026-11-09). The
registry and the vendored sources are pinned at Buildings commit `a131864`
(`third_party/modelica-buildings-cdl/README.md`). No CDL block is added or removed between the two:
the file list under `Buildings/Controls/OBC/CDL` is the same at tag `v12.1.0` and at the pin, 343
files of which 318 are `.mo` (checked 2026-11-09). The two trees are not byte-identical, and the
contents of the files were not compared.

**CXF namespace.** On the public evidence the namespace of the standard's CXF vocabulary is
`http://data.ashrae.org/S231#`: OBC §11.3 and modelica-json's `CXF-Core.jsonld` (vendored at
`third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld`) both bind it. This project has not
read the standard's CXF clause (§6), so that rests on those two sources and not on the standard's
text. The engine's exporter (`oce-cxf`) and the authoring emitter (`oce-author`) both bind that
namespace, and both importers read the vocabulary in no other (GitHub #527). The spellings the
importer accepts and refuses are listed under
[host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids).

**CXF vocabulary.** A typing token in that namespace (a `@type` value or an `isOfDataType`
reference, on any node) must name a term of the vocabulary the engine reads, or the document is
refused as `malformed-document` (GitHub #620). The vocabulary is one set, built from these sources
and held in one table with each term's provenance (`crates/oce-cxf/src/vocabulary_terms.rs`):

- **Declared by `CXF-Core.jsonld`** (23 classes): `AnalogDataType`, `AnalogInput`, `AnalogOutput`,
  `Block`, `BooleanDataType`, `CompositeBlock`, `Connector`, `Constant`, `DataType`,
  `ElementaryBlock`, `EnumerationDatatype`, `ExtensionBlock`, `InputConnector`, `IntegerDataType`,
  `IntegerInput`, `IntegerOutput`, `OutputConnector`, `Package`, `Parameter`, `RealDatatype`,
  `RealInput`, `RealOutput`, `StringDatatype`.
- **Used by `CXF-Core.jsonld` without being declared there** (8): `BooleanInput`,
  `BooleanOutput`, `Datatype`, `EnumerationType`, and the data types `Real`, `Integer`, `Boolean`,
  `String`. CXF-Core types its enumerations `EnumerationType` and its Boolean connectors
  `BooleanInput` and `BooleanOutput`, though it declares neither.
- **Written by the engine, absent from CXF-Core** (2): `StringInput`, `StringOutput`.
- **Spelling tolerances** (6): `AnalogDatatype`, `BooleanDatatype`, `EnumerationDataType`,
  `IntegerDatatype`, `RealDataType`, `StringDataType`. CXF-Core spells its data-type classes both
  ways (`IntegerDataType` but `RealDatatype`, and an undeclared `IntegerDatatype` in a shape), so
  both endings of each are accepted (owner ruling of 2026-11-12).
- **The registry's 133 CDL block classes**, each written `Buildings.Controls.OBC.CDL.…` (the
  registry's three internal `urn:oce:lowering#PassThrough.*` identities are never an S231 term).
  They are CXF-Core's 132 elementary blocks and `CDL.Logical.TrueHoldWithReset`, which CXF-Core
  does not declare.
- **The 18 CDL and G36 enumeration and constant-package types**, each by its full path
  (`Buildings.Controls.OBC.CDL.Types.ZeroTime`), never by its last segment.

A term a newer CXF-Core declares or uses is refused until the table holds it. A test pins the
table against the vendored `CXF-Core.jsonld`, so a pin advance that adds a class fails it and
says to update the table. Another ties CXF-Core's elementary blocks to the registry, both ways,
so a CXF-Core block the engine does not implement fails it. An S231-spelled
`Buildings.Controls.OBC.CDL.` block class the registry does not implement is refused as
`class-not-found` (`no registered block class for …`), as the same class is in any other
spelling; it was `class-not-found` on a leaf before, and a composite typed with it loaded.

**Look-alikes of the namespace.** A typing token that only resembles that namespace is refused
as `vocabulary-namespace-mismatch`, whatever its term (issue #636): one in a near miss of it (the
scheme, the host or the path in another letter case, a default port, `https:`, a missing,
repeated or wrong separator, an empty path segment) or one that, as read, begins with `S231:` in
another letter case (`s231:ExtensionBlock`): the prefix unbound, or bound and the token not
expanded through it (whitespace after the `:`, or `//`). A prefix in another case that the
`@context` binds and that expands the token is read through its binding. It was read by its
trailing term, and on a composite not at all. With surrounding whitespace it is the whitespace
near miss (`malformed-document`). So every case variant of an S231 term is refused, under two
codes: these
look-alikes as `vocabulary-namespace-mismatch`, and a term in another case in the namespace itself
(`S231:extensionblock`) as `malformed-document`, by the vocabulary rule above. A type in any
other namespace is not judged by these rules; the namespace is read as written past the closed
list of near-miss classes ([host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids)
lists what still loads).

**Relative types.** A typing token whose expansion is no absolute IRI is refused as
`relative-iri`, as a relative `@id` is (issue #636, owner rulings of 2026-11-28 and 2026-12-01):
a bare class path (`CDL.Reals.Add`), a word, a prefix that is no scheme and that nothing binds
(`2024:Block`, `:Block`, a fullwidth `Ｓ` before `231:`), or whitespace anywhere in it. It names
no class: a leaf typed `CDL.Reals.Add` was looked up by its whole text and loaded as that class,
and a composite typed with any such token ran its children. A more specific refusal of the same
token wins (an invisible character, a whitespace near miss, a look-alike of the namespace, a term
the vocabulary does not hold), so each token raises one diagnostic.

**Invisible characters.** A typing token in any namespace carrying a Unicode format (`Cf`),
control (`Cc`), default-ignorable character or non-ASCII separator inside its surrounding
whitespace is refused as `malformed-document` (GitHub #641, issue #828). No reader can
see such a character, and before the check a token carrying one before or inside the `S231:`
prefix was read as no S231 type at all. A `unit`, `quantity` or `displayUnit` term that carries
one is refused the same way, in both readers (GitHub #646, issue #629;
[host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids) has
the precedence), and so is any key of a `@graph` node that carries one (issue #691).
A test checks the Unicode 17.0.0 union in `crates/oce-diag/src/quoting.rs` against
`DerivedGeneralCategory.txt` and `DerivedCoreProperties.txt` excerpts under
`crates/oce-cxf/tests/fixtures/unicode/`, scalar by scalar.

## What the engine does not execute

CDL has three kinds of block. The engine executes two: **elementary blocks**, the registered
classes in the next section, and **composite blocks**, which the CXF resolver lowers to elementary
blocks at load ([CXF composite subset](cxf-composite-subset.md)). It does not execute an
**extension block**. An extension block is implemented by a Functional Mockup Unit (OBC §7.13;
ANSI/ASHRAE 231-2026 §5.9) that its CXF form names with `S231:hasFmuPath` (OBC §8.7; ANSI/ASHRAE
231-2026 §6.7), and the engine has no FMI import: FMI is out of scope before 1.0 (owner ruling,
2026-11-09, GitHub issue #510). Every count on this page, and every use of "supported", is a claim
about elementary and composite blocks. Extension blocks are outside it.

A document that contains an extension block is refused at load with its own code,
`extension-block-unsupported` (GitHub #582, issue #537). A node is an extension block when one
of its `@type` values, at any position of the list, is the S231 class `ExtensionBlock`, when it
carries `S231:hasFmuPath`, whose domain is `ExtensionBlock` (OBC §8.7), or when its `@type`
names such a node of the same document. The class is read the way a modeled property key is
read ([host responsibilities](host-responsibilities.md#cxf-point-identities-are-the-authored-ids)):
its `@type` must expand to `http://data.ashrae.org/S231#ExtensionBlock`, written as that IRI, as
`S231:ExtensionBlock` (under the published binding or, in a document that binds no `S231`, under
none), through another prefix bound to that namespace, or as a `@context` term that expands to
it. A bare `ExtensionBlock` is the S231 class only when a `@context` term expands it there. A class
named `ExtensionBlock` in any other namespace (`http://example.org#ExtensionBlock`, `x:ExtensionBlock`
with `x` bound elsewhere, an unexpanded bare `ExtensionBlock`) is an ordinary class and behaves as a
class of any other name does: unknown as a leaf (`class-not-found`), lowered as a composite when it
lists children, and ignored after a registered class in a type list. The class written in the
`https:` spelling of either S231 namespace is refused as `vocabulary-namespace-mismatch`, as a
modeled key in them is, and since GitHub #620 so is any type in them; the namespace the engine
wrote through release 0.4.0 is refused that way for any type, and both refusals come first.

The refusal covers every active node wherever it sits: the root, a child at any depth, an
extension block that lists children of its own, and a node no `containsBlock` edge reaches. One
error per extension block, subject the block's `@id`. It comes before composite lowering and ends
the resolve, so nothing else that lowering or a later stage would find is reported for the
document, about that block or any other node; findings of the earlier `@context` and
specialization passes still are. A node pruned by a false conditional guard is not part of the
schedule and is not refused ([active nodes](cxf-composite-subset.md#active-nodes)). Only a node's
own activity counts: when the document carries an extension-block class's definition, the
document is refused at that definition even if every instance of the class is pruned. An instance
of an extension-block class whose definition the document does not carry cannot be told from any
other unknown class and is still refused with `class-not-found`
([acceptance preconditions](cxf-composite-subset.md#acceptance-preconditions)).

Before the code, a leaf extension block was refused as `class-not-found` and an extension-block
root with no children as `composite/root-count`, and four shapes loaded. An extension block that
listed children, as the root or nested, was lowered as a composite, so those children ran in place
of its FMU; an extension block that no `containsBlock` edge reached was ignored; a node typed
`[<registered class>, S231:ExtensionBlock]` ran the registered class; and `S231:hasFmuPath` on a
registered class was never read. The two fixtures are
`crates/oce-cxf/tests/fixtures/invalid/extension_block_with_fmu_path.jsonld` and
`extension_block_without_fmu_path.jsonld` beside it, and
`crates/oce-cxf/tests/resolve_extension_blocks.rs` pins each position. The advisory code
`missing-fmu-path`, which nothing ever emitted, is removed.

## The elementary-block registry

The engine registers **136 block classes**: 133 CDL elementary classes plus 3 reserved internal
lowering identities.

| Family | Classes |
| --- | --- |
| `CDL.Reals` | 52 |
| `CDL.Logical` | 26 |
| `CDL.Integers` | 24 |
| `CDL.Routing` | 15 |
| `CDL.Discrete` | 7 |
| `CDL.Conversions` | 4 |
| `CDL.Psychrometrics` | 3 |
| `CDL.Utilities` | 2 |
| **CDL total** | **133** |
| Reserved lowering identities | 3 |
| **Registry total** | **136** |

Note on `TrueHoldWithReset`: it counts in the `CDL.Logical` row above, but its interface is not the CDL catalog's.
The catalog declares a single `BooleanInput u`. The engine registers a deliberate local two-input
interface (`u` and `clr`; see the class docs in `crates/oce-blocks/src/logical_timing.rs` and the
`port_names.rs` entry). A conforming single-input document is therefore refused by the arity guard.
Whether to keep, alias, or drop the extension is an open owner decision, tracked in
[authority claims](authority-claims.md) (`true-hold-extension`) and product contract PC-022.

Note on equal limits: `Hysteresis` with `uLow = uHigh`, `Limiter` with `uMin = uMax`, and `PID` and
`PIDWithReset` with `yMin = yMax` load with a warning, `parameter-out-of-range`. The Modelica sources
refuse them: `Hysteresis.mo` asserts `uHigh > uLow` and `Limiter.mo` asserts `uMin < uMax`, and the two
controllers contain a `Limiter`. The engine differs on purpose, because a site may set equal limits to
hold an output at one value. Limits in the wrong order are refused. An authored `.oce` file with equal
limits is refused too, since authoring treats that warning as an error.

Note on a limit that is left out: `PID` and `PIDWithReset` have defaults of 0 for `yMin` and 1 for
`yMax`, and the engine compares the limits that the block runs on
([#1369](https://github.com/jscott3201/open-control-engine/issues/1369)). So `yMin = 5` without `yMax` is
refused, and `yMin = 1` without `yMax` is two equal limits. The finding names the parameter that is left
out and its default. `Hysteresis` and `Limiter` have no defaults: a load needs both limits.

Note on the period of `VariablePulse` ([#1343](https://github.com/jscott3201/open-control-engine/issues/1343)):
`VariablePulse.mo` declares a minimum of `1e-37` s for `minTruFalHol` and gives it `0.01 * period` where a
model leaves it out. The engine refuses a value below that minimum with `parameter-out-of-range`, so it
refuses a `period` of zero or below there. Where a valid `minTruFalHol` is given, the engine follows the
source, whose `assert` on the period only warns: a `period` below `2 * minTruFalHol`, also one of zero or
below, loads with a warning and the block pulses with `2.02 * minTruFalHol`. The warning holds both periods. An authored file, `.oce` or its JSON form, with
such values is refused, since authoring treats that warning as an error too. Where `2.02 * minTruFalHol`
overflows, no period is left to pulse with, and the engine refuses the hold time with `non-finite-parameter`
([#1428](https://github.com/jscott3201/open-control-engine/issues/1428)).

Note on the smallest values of `MovingAverage`, `Ramp` and `SampleTrigger`: the engine refuses a
value that breaks the minimum that the source declares ([#1346](https://github.com/jscott3201/open-control-engine/issues/1346)). `delta` of
`MovingAverage` is at least `1e-5` s, `Td` of `Ramp` at least `1e-15` s, also where it is left out and
works out to a thousandth of `raisingSlewRate`, and `period` of `SampleTrigger` at least `1e-37` s, the
`small` that `tools/reference-catalog/Buildings.Controls.OBC.CDL.catalog.json` records from `Constants.mo`.

Note on the derivative time of `PID` and `PIDWithReset`: in PD and PID mode the sources give `Td/Nd` to the
input `T` of a `Derivative`, which declares a minimum of `100*eps`, `1e-13` s, and divides by the larger of
the two. The sources so go on with a smaller quotient, and the engine is stricter: it refuses it
([#1401](https://github.com/jscott3201/open-control-engine/issues/1401)). In P and PI mode the sources have no
`Derivative`, and there is no such limit.

Every number in that table is checkable against the checked-in
`tools/reference-catalog/oce-blocks.registry-manifest.json`, a 136-entry ordered JSON array
generated from the registry itself and held byte-identical to it by
`registry::manifest_tests::checked_in_manifest_matches_regenerated_bytes` in `oce-blocks`. The total
is separately pinned in `crates/oce-blocks/src/catalog_tests.rs`.

The three reserved identities are `urn:oce:lowering#PassThrough.Real`, `.Integer`, and `.Boolean`
(`crates/oce-blocks/src/lowering.rs:66-78`). They are what CXF import synthesizes for CDL's direct
boundary input→output connect. They are **not authorable CDL** — a hand-written CXF document cannot
spell them — and each carries `reserved: true` in the catalog so a palette-building host can filter
them out (the `reserved` field of `CatalogEntry`).

## Introspecting the registry at runtime

`oce_api::catalog()` returns the registered classes as `&'static [CatalogEntry]` in deterministic
registry order. A host that depends only on `oce-api` can enumerate every class without adding
`oce-blocks`. Each `CatalogEntry` carries the canonical `class_path`, resolved input and output
ports (`CatalogPort`) in declaration order for default parameters, the port-naming policy
(`CatalogPortNaming`), the complete parameter rules (`CatalogRule`), the authored parameter
defaults (`CatalogParamDefault`), a `width_driven` flag, a conservative `stateful` hint, and the
`reserved` flag. The catalog is metadata only. It carries no units or quantities, and the resolved
instance stays authoritative. Its relationship to the primary facade is classified in the
[product contract](product-contract.md), and its contracts are described in
[facade contracts](facade-contracts.md).

`oce_api::parameter_limits()` returns the limits of single classes that a load and a parameter change
enforce beside those rules, such as `h >= 0` of `CDL.Reals.Greater`: one `ParameterLimits` for each
class that has any, in the same `CatalogRule` form. One case of `CatalogRule` occurs only here:
`RealQuotientGreaterOrEqual`, for the derivative time of the two PID controllers. The limits are in no
catalog entry, so they are not in the JSON or the content tag below. `oce catalog` shows both lists.

The catalog module exports the serialization and identity helpers:

- `catalog_to_json` writes any catalog projection as canonical compact JSON (schema revision
  `CATALOG_SCHEMA_REVISION`).
- `catalog_content_id` returns a non-security content tag over those canonical bytes.
- `CATALOG_JSON` is the packaged canonical JSON. A test holds the live registry projection to
  these bytes.

The defaults are **honest**. `CatalogDefault` has seven variants: `Real`, `Integer`, `Boolean`,
`String`, `EnumMember`, `Derived`, and `Required`. A parameter the caller must supply reports
`Required`, not an internal fallback value dressed up as a default. Real literals keep all
binary64 bits, including signed zero.

`oce_blocks::catalog()` remains a supported companion API with its own `CatalogEntry` and
`DefaultSource` types. A host that wants the facade metadata, the JSON form, or the content tag
should use the `oce-api` catalog.

## Port names are an engine contract

`oce_api::class_ports(class_path, params)` names every port of a class as the author configured it,
in port index order (GitHub #440). The catalog above names ports for the 108 fixed-arity classes at
default parameters only; the 25 width-driven classes and the three `TimeTable` sources expose their
ports only once their parameters are bound, so an authoring tool must ask the engine rather than
derive the names itself. The names are part of the engine's contract:

- A scalar connector keeps its declared CDL name, including digits (`add.u1`).
- Following OBC §8.6, vector elements use an underscore before each one-based index:
  `mulSum.u_1`, `mulSum.u_2`, … . This includes a vector of length one.
- A matrix connector `y[r, c]` is `y_1_1`, `y_1_2`, …, `y_r_c`, row-major with the last index
  fastest — the order every matrix block lowers its ports in (`CDL.Reals.MatrixMax` inputs,
  `CDL.Routing.*VectorReplicator` outputs).
- `CDL.Routing.*Extractor` lists `index` before `u_1`…`u_n`, and `CDL.Reals.Sort` lists `y_1`…`y_n`
  before `yIdx_1`…`yIdx_n`, as upstream declares them. A `TimeTable` source has one output per value
  column of its table: a `rows x (n + 1)` table gives `y_1`…`y_n`.

The names are synthesized over the block the registry constructor builds from the parameters
(`oce_blocks::resolved_ports`), so they cannot disagree with the ports a load of the same block
would have. `class_ports` first checks the parameters with the load gate's own parameter rules
(`oce_validate::validate_block_parameters`) and refuses a table a load would refuse with
`ClassPortsError::InvalidParameters`, so a width past the cap is refused rather than named at the
clamped width; an unknown class is `ClassPortsError::UnknownClass`. Neither panics.

For sequence authoring, start `oce_api::ClassPortsBudget::default()` once and call
`resolve(class_path, params)` on it for each block in order. The same parameter checks
run first. Before naming, this query charges constructed buffers (4,194,304 64-bit words)
and scalar inputs plus outputs (65,536) cumulatively. Stop on
`ClassPortsError::ConstructedWordsExceeded` or `ClassPortsError::ScalarPortsExceeded`;
both carry the attempted total and limit. A word refusal changes neither total. A port
refusal keeps the word charge but not the attempted ports. Both are terminal: do not retry.
Naming errors and discarded results retain both charges.
These sequence limits do not apply to one-off `class_ports` calls.

For path-based hosts, resolve each configured block with `class_ports`, then update stored point
paths, connection endpoints and subscriptions by side and index. A blanket substitution of digit
suffixes would also change genuine scalars such as `add.u1`. The CXF loader no longer has a
zero-match positional fallback. Only the exporter's `in{k}` and `out{k}` markers can identify a
port by position, on their own side at their own zero-based index.

Array **parameters** keep the older import spelling, with an underscore before every index: the
catalog lists `k_<i>` and `K_<row>_<col>` once, and `oce_api::param_element_name` expands them to the
`k_1`, `K_2_1` names the CXF import mints for a preserved array.

An array element must lie inside its array's resolved extent, or the load is refused with
`parameter-out-of-range`. So no value is dropped for lying outside its extent. A matrix whose cells
set its shape (`MatrixGain.K`, a `TimeTable`'s `table`) must fill the rectangle its largest row and
column span, every index from 1, and a `TimeTable` offset must lie inside the table's outputs. The
compiled-schedule blob decoder applies the same shape rules (`ElementOutsideShape`, issue #772).

`MatrixGain` declares `K` alone (issue #773, owner ruling of 2026-11-22): upstream's
`nout = size(K, 1)` and `nin = size(K, 2)` are `protected`, so the input and output counts are
`K`'s shape, and `nin` or `nout` on a `MatrixGain` is `unknown-parameter` (before, both were
settable and nothing held them to `K`: `nout = 7` on a 2×2 `K` loaded with seven outputs, five of
them `0.0`). With no cell bound, `K` is upstream's default, the 2×2 identity
(`parameter Real K[:,:]=[1, 0; 0, 1]`, `Reals/MatrixGain.mo` line 4). A `K` whose cells leave its
rectangle unfilled is `parameter-out-of-range`, one finding naming the unbound cells.
Since GitHub #626, a vector element must lie inside its length too, its index from 1 to `n`:

- `k` on both `MultiSum` classes, against `nin`;
- `extract` on the three `ExtractSignal` classes, against `nout`;
- `msk` on the three `VectorFilter` classes, against `nin`.

The length comes from one of three places:
- the block's parameter;
- a reference to a sequence parameter, folded to its value;
- when the block omits it, the class's literal default. `MultiSum.nin` defaults to 0, so its gains
  then lie past the length. `VectorFilter.nin` has no default, so leaving it out is
  `missing-required-parameter` and no member is judged.

Before #626, `MultiSum(nin = 2)` with gains `[1, 2, 3]` loaded warning-free and ran as `[1, 2]`.

An element inside the length that the document leaves out takes the class's default for it.
CDL has no spelling for a partial array, so this is an engine extension. For example,
`MultiSum(nin = 3, k_1 = 10, k_3 = 30)` runs with the gains `[10, 1, 30]`, and an
`ExtractSignal(nout = 2)` that sets only `extract_2` selects input 1 for its first output.

A name that is not a canonical element spelling of a declared array, or that the class does not
declare at all, is refused at load as `unknown-parameter` (issue #748; before, it loaded with no
warning and its value was never read, so a misspelt `amplitud` ran the block on its default
amplitude). The finding names the block, the parameter and, when one is a few edits away, the
declared parameter it probably meant (`did you mean `amplitude`?`). It covers:
- a misspelt or invented name (`amplitud`, `bogus`), and a name another class declares (`nin` on
  `Logical.Not`);
- a wrong case (`K_1` on `MultiSum`, which suggests `k_<i>`);
- a scalar `k` where the class declares the vector `k_<i>`;
- a non-decimal or non-ASCII index (`k_x`, `k_1e0`, `k_1.0`, the full-width `k_１`);
- a matrix spelling on a vector (`k_1_2`);
- a malformed separator (`k_`, `k__1`, `k_1_`);
- an element on a class with no such array (`k_1` on `Reals.Add`, `k_3` on `MultiMax`).

Three element-shaped names keep the refusal they had, so each is reported once: a signed or
zero-padded index (`k_01`, `k_+1`) is `non-canonical-element-name` (GitHub #470), an index of zero
or past the extent is `parameter-out-of-range` (GitHub #635), and any name under a matrix's or a
`TimeTable` offset's prefix that is no cell of its shape (`K_1`, `table_1_2_3`, `offset_x`) is the
matrix or offset rule's `parameter-out-of-range`. The authoring validator refuses all of them at
stage 1 as `unknown-parameter`; the compiled-schedule blob decoder refuses a blob carrying a
parameter its class does not declare (`UndeclaredParameter`) or an element outside its class's
shape (`ElementOutsideShape`, issue #772). The catalog lists exactly the public parameters the
pinned upstream source declares for each class, with no exception since issue #773 removed
`MatrixGain`'s protected `nin`/`nout`, which `oce-cxf`'s `fixture_port_order` test holds class by
class, so a parameter CDL defines is never refused as unknown and none it keeps protected is
settable.

`oce_api::class_metadata()` adds, for every class in catalog order, a one-sentence `description`
(the upstream Modelica class description string where a vendored source exists, held to it by a
test; engine-written for `CDL.Logical.TrueHoldWithReset` and the three reserved identities) and the
class's parameters, each with its `value_type` (the element type for an array template), its
`default` (a literal, `Derived` with its formula, or `Required`) and a `settable` flag. `settable`
means "an author may assign this parameter": it is false only for the parameters of the three
reserved identities. A derived default such as `MatrixGain.K` or `PIDWithReset.y_reset` is
settable — upstream CDL declares every one as a plain, overridable `parameter`, and the G36 corpus
assigns three of them ([#440 amendment](https://github.com/jscott3201/open-control-engine/issues/440#issuecomment-6730952664)).
None of this enters the revision-1 catalog: `CATALOG_JSON`, `catalog_content_id` and every class
signature hash are unchanged. The names at widths 1, 2 and the maximum, every description, and
every parameter's type, default and settable flag are pinned by
`crates/oce-blocks/tests/fixtures/class_ports.golden.txt`. The metadata is host-side: in
`oce-blocks` it is compiled only with the `std` feature, so no bare-metal image carries it.

## Enumerations and constant packages

`oce_api::enumerations()` lists every named type the engine knows, from the one table every enum
lookup in the engine reads (issue #468): the four CDL enumerations (`CDL.Types.SimpleController`,
`Smoothness`, `Extrapolation`, `ZeroTime`), the ten source-pinned G36 enumerations
(`ASHRAE.G36.Types.ASHRAEClimateZone`, `ControlEconomizer`, `CoolingCoil`, `EnergyStandard`,
`FreezeStat`, `HeatingCoil`, `OutdoorAirSection`, `PressureControl`, `Title24ClimateZone`,
`VentilationStandard`) and the four G36 Integer constant packages (`DemandLimitLevels`,
`FreezeProtectionStages`, `OperationModes`, `ZoneStates`).

- Every row's `class_path` is relative to `Buildings.Controls.OBC.`, the form the catalog uses for
  block classes; `qualified_path` is the full Modelica name.
- An **enumeration** row is a parameter and connector type: it carries the `EnumClassId` a
  `ValueType::Enum` names, and its members, in source order, are one-based ordinals.
- A **constant package** row is never a parameter type. Its members are named Integer constants
  (`OperationModes.occupied` is `1`, `DemandLimitLevels.heating2` is `2`); the CXF import grounds a
  full constant path to its Integer before any expression is evaluated, and a connector typed by
  the package is an Integer connector.
- Last segments are unique across the table, so an authored `Type.Member` names one row.

The table has 18 rows, and their provenance differs. The ten G36 enumerations are checked against
the vendored `.mo` sources, member by member and in order. The four CDL enumerations are not
vendored (`CDL/Types` is outside the vendored subset); they are held to the registry's own
`EnumMembers` rule lists and the typed `SimpleController` / `ZeroTime` parsers. The four constant
packages are not vendored either: they carry exactly the members and values the resolver always
used, pinned by a differential test against the hand-written `match` arms the table replaced, and
nothing upstream checks them. `DemandLimitLevels` lists `cooling0`…`cooling3` then
`heating0`…`heating3`; that order is a choice, not an upstream order — only the name-to-value map of
a constant package carries meaning.

`enumeration(class_path)`, `enumeration_by_id(id)`, `enumeration_class_path(id)`,
`enumeration_member_value(class_path, member)` and `enumeration_types()` (the enumeration rows only)
look rows up without allocating. `enumeration_class_path` returns the **authoring** form above; it
is not the durable spelling. None of it enters the revision-1 catalog: `CATALOG_JSON`, `catalog_content_id` and the
class signature hashes are unchanged. The durable class identity recorded in state snapshots,
compiled-schedule blobs, the replay wire and class signature hashes is
`oce_model::EnumDescriptor::class_path` (from `oce_model::enum_descriptor`), which predates the
table and stays frozen: relative for CDL, **fully qualified** for G36
(`Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil`). A record that must agree with those
writes the durable form, never `enumeration_class_path`.

## Conditional instances

A conditional instance or connector (CDL §7.7.4) is decided at load from its guard, over its
owner's own grounded parameters, and a false guard makes it inactive with what it contains. A
guard reads no class default. It may be any Boolean parameter expression of CDL §7.7.1, with the
functions of Table 7.2 (issue #1156). Beyond the §7.7.1 text the engine reads exactly two forms:
`==` and `<>` between values of one enumeration type, which the guards of the reference G36
library are written with, and the bare constants `pi`, `eps`, `small` and `inf` (issue #1184).
`==` and `<>` otherwise compare two Integers only: with a Boolean, a String or a Real operand (a
mixed Integer and Real pair, or an Integer made Real by `/` or a function, included) they are
refused, in parameter bindings as `grounding-failed` and in guards as
`conditional-guard-unsupported`, naming the operator and both operand kinds (issue #1186), and so
are they between values of two different enumeration types (issue #1192). The orderings are
unchanged. A leaf block's guard does not yet see a member bound to a parameter of the
enclosing composite (issue #784). The guard language, its bounds and its refusals are listed under
[active nodes](cxf-composite-subset.md#active-nodes).

## What "supported" means for a G36 sequence

The repo's own catalog is explicit, and it under-claims on purpose. The `support_policy` block in
`tools/reference-catalog/Buildings.Controls.OBC.ASHRAE.G36.catalog.json` records
`runtime_sequence_status: "selected-explicit-cxf-variants-supported"` and states that supported rows
"are limited to the listed checked-in explicit-CXF variants and do not imply arbitrary ASHRAE G36
composite support."

Concretely, what exists today is:

- **43 pre-specialized runtime variants** (`runtime_sequences`, all status
  `supported-runtime-sequence`) over **31 distinct canonical class paths**.
- **3 hand-authored fixture-only fragments** (`fixture_only_sequences`, status
  `supported-fixture-only`): `ahu_supply_air_temp_reset`, `ahu_economizer`, and `vav_single_zone`.
  Each carries `canonical_g36_class_path_status:
  "fragment-of-canonical-source-not-runtime-sequence"` — they are pre-flattened CXF graphs built
  from supported CDL elementary blocks, with `source-reviewed-fragment` evidence, and they make no
  canonical runtime-sequence claim. Their Tier-A goldens are labelled
  `sequence_derivation: "fixture-local-composition"`, because they use fixture-local inputs in
  place of the G36 sequence's own inputs. They are not answer keys for the G36 sequences they
  borrow from.

Where a pinned `.mo` graph and its own documentation disagree, OCE executes the graph, and the
Tier-A references follow it too; such references carry a `diverges_from_g36_intent` note. One case
reaches every sequence built on `Generic.TrimAndRespond`: its documentation says the setpoint is
`iniSet` while the device is off, but `iniSet` reaches the reset only through a sampled
`UnitDelay`, so a device-off window that holds no `samplePeriod` instant does not reseed it. After
the re-armed delay the reset resumes from the stale pre-trip value, not from `iniSet`. OCE follows
the `.mo` graph, not the prose (GitHub issue #354).

All of them are **pre-flattened CXF at specific parameterizations**. A variant is a fixture at a
fixed set of parameter values, not a general instantiation of the class.

The support vocabulary itself is defined at `tools/reference-catalog/README.md:77-86`. Note that one
of its three terms, `supported-import-fixture`, currently labels **zero rows** — grepping the G36
catalog for that string returns no hits. It is defined vocabulary, not present state.

## The promotion bar

A canonical class path is promoted to `supported-runtime-sequence` only once **all six** of these
exist (`tools/reference-catalog/README.md:77-80`), and each runtime row carries the corresponding
field:

| Requirement | Field on the catalog row |
| --- | --- |
| Canonical `Buildings.Controls.OBC.ASHRAE.G36.*` class path | `class_path` |
| Source provenance | `source` |
| Supported parameter variants | `supported_variant` |
| Fixture | `fixture` |
| Deterministic golden trace | `golden_trace`, `determinism_provenance` |
| Independent oracle evidence | `oracle_reference`, `oracle_test` |

A missing element is a missing promotion. That is the bar, and it is why the supported set is small.

## The engine does not read Modelica

The engine executes the block graph that CXF hands it. It does **not** parse or flatten Modelica
`.mo` sources. CXF arrives already flattened and monomorphic, the `oce-cxf` resolver owns all
lowering, and nothing elaborates the graph after it. Full Modelica elaboration — parameter
propagation, expression folding, conditional-instance removal, `replaceable`/`redeclare`/`extends`
— is not implemented. If your sequence exists only as `.mo`, something
upstream has to produce CXF first.

**Most upstream modelica-json output does not load today.** Of the 44 G36 modelica-json CXF
translations vendored under `third_party/modelica-buildings-cdl/cxf/`, 37 fail to load and 7 load
with no error (issue #633): `ReliefDamper`, `ReliefFan` and `SupplySignals` under
`AHUs/MultiZone/VAV/SetPoints/`, `Generic/TimeSuppression`,
`TerminalUnits/Reheat/Subsequences/Overrides`, and `ControlLoops` and `ZoneStates` under
`ThermalZones/`. The 45th, the Building 33 sequence
`CoolingCoilValve` (issue #661), fails for a cause of its own: the translator writes the string
`undefined` for every parameter binding with a parenthesised sub-expression (issue #760), so the
Building 33 worked example runs from a transcription authored from the vendored `.mo` instead
(issue #755). The 37 depend on a
cross-document class library the engine does not have, or use array connectors and array
instances, which Rule 7 of the [CXF composite subset](cxf-composite-subset.md) refuses. The test
header in `crates/oce-cxf/tests/vendored_corpus_delta.rs` states the same limit, and that test pins
the diagnostic counts per document, not a successful load. One more translator dialect gap: the
translator copies a source's relative enumeration path as written (`CDL.Types.Smoothness.LinearSegments`,
`CDL.Types.SimpleController.PI`), and the engine names an enumeration by its full path only
(`Buildings.Controls.OBC.CDL.Types.…`, issue #762, the owner's ruling of 2026-11-22). No loadable
document in the tracked, vendored or library corpora writes the relative form today (the
vocabulary document `cxf-core/CXF-Core.jsonld` holds two, as `TimeTable`'s defaults, and is not a
model); a translation of a sequence that does is refused with `unknown-enum-type` naming the full
canonical member to write. A host must pre-flatten each sequence
into a monomorphic, scalar-connector CXF document before import, as every supported sequence in
the catalog below already is. Support for the cross-document library and vector ports and
instances is tracked in GitHub #369.

## `CDL.Logical.Pre` uses HostTick v1

Registry support for `CDL.Logical.Pre` means the engine accepts its interface and executes the fixed
[HostTick v1 profile](execution-profile.md). It does not mean exact Modelica event-iteration
equivalence. `Pre` emits `pre_u_start` on its first successful host tick, then emits the input from
the preceding successful tick. Repeated calls at one timestamp are separate state transitions.

The scheduler treats `Pre` as a feedthrough cut and accepts a feedback loop without proving that the
corresponding Modelica event iteration converges. This semantic projection applies to any fixture
containing `Pre`; fixture support and deterministic output do not broaden the conformance claim.
The Tier-A references for `Generic.TimeSuppression`, `CoolingOnly.Controller`, and
`ReliefFanGroup` therefore classify their 20 output signals as HostTick v1 profile checks, not
Modelica source-semantics oracles.

## Atomic block firing refuses some CDL-legal feedback

This is a coverage limit: the engine refuses some models that CDL allows. It is tracked as
GitHub issue #347.

**What triggers it.** The engine fires each block atomically: one call produces all of the block's
outputs (`crates/oce-graph/src/topo.rs`). Blocks are then ordered so that a block fires after
every block that drives an input it reads at that call. An algebraic block reads all of its inputs
when it fires. A stateful block reads every input that feeds through to any of its outputs. The
refusal happens when a path leaves one output of a block and comes back into an input that the
block reads when it fires, but that the output does not depend on under CDL. The connector graph
then has no cycle, so CDL's model of computation (OBC §7.16; ANSI/ASHRAE 231-2026 §5.12) is
satisfied, but there is no single point at which the block can fire all its outputs.

The reproduction is `CDL.Routing.RealExtractSignal` with `nin = nout = 2`, so `y_1 = u_1` and
`y_2 = u_2`, where `y_1` reaches the block's own `u_2` through a gain:

```text
u -> sel.u_1;  sel.y_1 -> gai.u;  gai.y -> sel.u_2;  sel.y_2 -> y
```

The load fails at stage `Schedule` with `BuildError::BlockAlgebraicLoop`. The load receipt holds one
`block-algebraic-loop` error for each block in the cycle (`sel` and `gai`); see the
[facade contract](facade-contracts.md). The error text and every receipt message say that the
model may be CDL-legal, and they name the remedy.

**It fails closed.** The model is refused at load. It is never scheduled in an order that would read
a value from the wrong tick. A refused reload leaves the previously loaded model serving unchanged.

**Which block classes can trigger it.** A block can trigger the refusal only if some input it reads
when it fires does not feed through to at least one of its outputs. Today twelve registered classes
qualify, each only under the parameters given below: nine `CDL.Routing` classes, the two
`CDL.Reals` matrix reductions, and `CDL.Reals.PIDWithReset` in proportional-only mode. Every one of
them is stateless under those parameters, with mixed feedthrough: some output depends on only some
of the inputs the block reads.

| Classes | Feedthrough | Shape that can trigger it |
| --- | --- | --- |
| `CDL.Routing.RealExtractSignal`, `IntegerExtractSignal`, `BooleanExtractSignal` | `y[i]` depends only on `u[extract[i]]` | `nin ≥ 2` and `nout ≥ 1`. This includes a single-output extract (`nout = 1`), because an input it does not select is still read when the block fires. |
| `CDL.Routing.RealVectorFilter`, `IntegerVectorFilter`, `BooleanVectorFilter` | each output depends only on the one input that `msk` selects for it | `nin ≥ 2` and `nout ≥ 1` (at least one `msk` element true) |
| `CDL.Routing.RealVectorReplicator`, `IntegerVectorReplicator`, `BooleanVectorReplicator` | `y[i, j]` depends only on `u[j]` | `nin ≥ 2` and `nout ≥ 1` |
| `CDL.Reals.MatrixMax`, `CDL.Reals.MatrixMin` | with `rowMax` / `rowMin = true` (the default), `y[i]` depends only on row `i`, `u[i, 1..nCol]`; with `false`, `y[j]` depends only on column `j`, `u[1..nRow, j]` | two or more outputs: `nRow ≥ 2` when reducing rows, `nCol ≥ 2` when reducing columns. For example, `MatrixMin` with `nRow = 2, nCol = 1, rowMin = true` and feedback `y[1] → u[2, 1]` is refused. |
| `CDL.Reals.PIDWithReset` | in P mode `y` depends only on `u_s` and `u_m`, never on `trigger` | `controllerType = P`. With no integrator the controller holds no state, so it reads `trigger` when it fires even though `trigger` affects nothing. For example, `y → GreaterThreshold → trigger` is refused. In `PD` mode the controller is stateful with no integrator, `trigger` is read by nothing, and the same feedback loads. In the `PI` and `PID` modes the reset applies at the frame where `trigger` rises, so `trigger` feeds through to `y` and the same feedback is a connector-level `algebraic-loop` ([events on a Boolean input](execution-profile.md#events-on-a-boolean-input)), not this refusal. |

The list is pinned by a census test in `oce-blocks` (`src/tests/mixed_feedthrough_census.rs`,
with its grid in `mixed_feedthrough_grid.rs`). It builds every registered class with its registry
defaults and at every point of a grid derived from the class's parameter rules and defaults. The
grid sweeps each structural width over `0..=3`, each Boolean and enumeration parameter over every
value, and each selector or mask array over every valid value for those widths. Every other
scalar parameter with a default is probed: at each grid point it is set alone to a few sample
values, and the census checks that no probe changes the mixed pairs. The parameters whose probes
change whether a block is stateful are a pinned, reviewed list; today that is only comparator
hysteresis `h`. The test then checks that the set of classes with mixed feedthrough is exactly
these twelve, and that the shape condition in the table matches every grid point. String
parameters, non-structural arrays and widths above 3 are not varied, so the census is exhaustive
over its grid and sampled beyond it, not a proof. A class added later with mixed feedthrough
over that grid fails the test until this table names it. `oce-graph` and `oce-api` tests show
each listed class refusing feedback of this shape.

Every other registered class, and every listed class outside its trigger condition, has outputs
that all depend on every input it reads when it fires. That set includes `MatrixGain`, `Sort`, the
scalar replicators, `Extractor`, a single-output `MatrixMax` or `MatrixMin`, `CDL.Reals.PID` in
every mode, `PIDWithReset` in its stateful modes, `IntegratorWithReset` and `OnCounter` (whose
event inputs feed through, issue #768), and the multi-output stateful blocks
`Logical.Timer`, `Logical.TimerAccumulating`, `Logical.Proof` and `Integers.Change`. Feedback
through any of them is either a genuine connector-level loop (`algebraic-loop`) or is cut by a
state-holding block; a loop cut only by the state of `IntegratorWithReset` or `MovingAverage`
is refused as a `continuous-loop` ([below](#loops-closed-through-a-continuous-block-are-refused)). The scheduler also handles a stateful block that has a state-only output next
to a feedthrough output, but no registered class has that shape today. The scheduler's own tests
cover that case with synthetic blocks.

**Remedies.** Restructure the model so that the output on the loop and the input fed back to it are
not on the same block:

- **Split the routing block or matrix reduction.** Replace it with separate blocks whose input
  vectors hold only the elements each output uses. For a matrix reduction, that means one
  single-output reduction per row or column on the loop. In the reproduction, a
  `RealExtractSignal` with `nin = 1` would read the first source at `u_1` and produce `y_1`;
  a second single-input block could do the same for the second source. When the selection is fixed, you can also connect the selected element
  directly.
- **Drop the reset input of a proportional-only reset PID.** In P mode `trigger` has no effect,
  so `CDL.Reals.PID` with `controllerType = P` computes the same output without it.
- **Insert a delay,** for example `CDL.Discrete.UnitDelay` or `CDL.Logical.Pre`, on the feedback
  path, but only where a one-step delay is acceptable for the sequence. This changes the model's
  behaviour, so it is not equivalent to the original.

**Feedback into an event input is a connector-level loop.** `PIDWithReset` (PI, PID: `trigger`),
`IntegratorWithReset` (`trigger`, `y_reset_in`) and `OnCounter` (`trigger`, `reset`) apply their
events at the frame of the event (issue #768), so these inputs feed through, and a model whose
output reaches one of them (`y → GreaterThreshold → trigger` on a reset PI, a counter that resets
itself through `GreaterEqualThreshold`, an integrator feeding its own `y_reset_in`) is refused
with `algebraic-loop`. The record of that input names the remedy: `Logical.Pre` on the path into a
Boolean event input, or `Discrete.UnitDelay` on the path into `y_reset_in` (a one-frame delay only
when its `samplePeriod` equals the host frame period and frames land on its grid). It makes the
model load and delays that input's events by one frame; it does not reproduce the engine's
output before issue #768 (see the
[execution profile](execution-profile.md#events-on-a-boolean-input) for exactly what it does
reproduce). No tracked document has such feedback.

Firing a block's outputs separately, using the per-output feedthrough map, would schedule these
models without restructuring. That change to scheduling semantics is tracked in GitHub issue #347.
It would have to leave the determinism goldens and strict-bit evidence unchanged for every model
accepted today.

**Corpus status.** No checked-in G36 fixture, Library rule fixture, composite-contract fixture,
conformance fixture or vendored modelica-json translation uses an affected routing class, or a
multi-output `MatrixMax` or `MatrixMin` in feedback. The same is true of the vendored `.mo` sources,
apart from the class definitions themselves. Every tracked CXF document that instantiates
`PIDWithReset` sets `controllerType = PI` or leaves the `PI` default. Some vendored `.mo` sequences
pass `controllerType` through from their own parameters, and those were not checked for feedback
into `trigger`. The only tracked document refused with `block-algebraic-loop` is the reproduction
fixture, `crates/oce-api/src/tests/fixtures/extract_signal_block_loop.jsonld`.

## Loops closed through a continuous block are refused

A feedback loop whose only cut is the state of a continuous block is CDL-legal: OBC §7.16 forbids
algebraic loops and suggests breaking one with a delay or an integrator. This engine does not yet
solve such a loop. It advances each block on its own, so the loop's trajectory would depend on the
frame period and could diverge where the continuous system does not
([execution profile](execution-profile.md#hosttick-v1)). Until it solves them jointly, it refuses
them at load (issue #1208; the graph is the one of `docs/design/block-wise-hold.md` §8).

**What counts.** The graph's vertices are the connectors, and only Real connectors carry edges:
every connection between two of them; every input-output pair of a block whose output feeds
through from that input, except in the `CDL.Discrete` classes, whose declared feedthrough is a
sample; and the **state edge** `u → y` of `CDL.Reals.IntegratorWithReset` and
`CDL.Reals.MovingAverage`. A cycle through a state edge is a continuous loop. So:

- an integrator whose `y` returns to its own `u`, directly or through Real blocks that feed
  through (a gain, an `Add`, a `PID`, a `LimitSlewRate`, a `Derivative`, a `Ramp`, another
  integrator), is refused with `continuous-loop`;
- the same loop through a `CDL.Discrete.UnitDelay`, `ZeroOrderHold`, `Sampler`,
  `FirstOrderHold`, `TriggeredSampler`, `TriggeredMax` or `TriggeredMovingMean` is a sampled
  loop and loads, including through the ones that declare `u → y` as feedthrough;
- a loop that leaves the Real connectors, through a comparison into a Boolean input such as
  `TimerAccumulating.u` or through `Logical.Pre`, is not a continuous loop, nor is one that
  leaves and comes back, through a comparison and `BooleanToReal` or through `RealToInteger` and
  `IntegerToReal`;
- a loop through `MovingAverage` alone is refused with `continuous-loop` too: its `u` reaches `y`
  only through its state (issue #1212);
- a loop through `PID`, `LimitSlewRate`, `Derivative` or `Ramp` alone, with no state edge, closes
  through feedthrough only and stays an `algebraic-loop`.

The algebraic-loop checks run first: a model with both kinds of loop is refused as
`algebraic-loop`. Feedback from an integrator's own `y` into its own `trigger` or `y_reset_in`
is an `algebraic-loop`, as [above](#atomic-block-firing-refuses-some-cdl-legal-feedback). A loop
that enters a second integrator at its `y_reset_in` and closes through the first one's state is a
`continuous-loop`, although `y_reset_in` is read only when the trigger fires: the graph counts
the declared feedthrough `y_reset_in → y`, not when it is read.

**What the refusal names.** `BuildError::ContinuousLoop` carries one shortest cycle through the
state edge of the loop's block first in declaration order, listed from that block's `u`, then its
`y`: at most `MAX_CONTINUOUS_LOOP_MEMBERS` (32) members, the cycle's full length, and the
state-edge blocks the listed members pass through. The receipt holds one `continuous-loop` error
per listed member ([facade contract](facade-contracts.md)). A compiled-schedule blob holding such
a loop is refused by the decoder with `BlobError::ContinuousLoop`, naming the block. The check is
one pass of Tarjan's algorithm. It reads each block's own description of the inputs each output
feeds through from (`Block::feedthrough_inputs`) instead of asking every input-output pair, so a
wide routing block such as a `RealExtractSignal` of 200,000 inputs and outputs costs its 200,000
edges, not 4 × 10¹⁰ pairs, and a wide block whose outputs each read every input, such as a
`Sort`, passes through one shared vertex. For a model of the engine's own classes, which is every
model a blob can carry, the check is linear in connectors and blocks.

**Remedy.** Insert a `CDL.Discrete.UnitDelay` or a sampler into the loop. This makes it a sampled
loop at the sampler's period, which changes the model's behaviour, so it is not equivalent to the
original.

**Corpus status.** No checked-in G36 fixture, Library rule fixture, composite-contract fixture,
conformance fixture or vendored modelica-json translation has such a loop: every one loads as
before, and every golden is unchanged. One `oce-graph` test model had one, an integrator fed back
through an `Add`; it now closes through a `Sampler` firing every frame, with the same trace.

## 47 fixture documents is not 47 sequences

`crates/oce-conformance/tests/fixtures/golden/g36_traces/` holds 46 `.csv` traces and 46 matching
`.prov.json` provenance records — 92 files. `EXPECTED_G36_FIXTURES` at
`crates/oce-cxf/tests/export_g36_roundtrip.rs:46` pins 47 CXF documents: those 46 catalog fixtures
plus `member_list_interface.jsonld`, a resolver contract fixture with no conformance trace or G36
catalog claim.

**The 46 catalog fixtures are configurations, not 46 distinct G36 sequences.** Across the 43 runtime
variants, the 31 distinct canonical class paths distribute like this:

- 29 class paths appear **once**;
- `…Economizers.Subsequences.Modulations.ReturnFan` appears **twice**;
- `Buildings.Controls.OBC.ASHRAE.G36.Generic.AirEconomizerHighLimits` appears **12 times**.

Those 12 are the air-economizer high-limit family: 4 ASHRAE 90.1 variants (`differential`, and fixed
dry-bulb at 18 / 21 / 24) and 8 Title 24 variants (4 differential offsets and fixed dry-bulb at 21 /
22 / 23 / 24). Twelve fixtures, one class, twelve parameterizations.

So the honest reading is: **47 checked-in CXF documents comprise 46 catalog configurations covering
31 canonical G36 class paths plus 3 non-canonical fragments, and one resolver contract fixture.**
Any count of distinct sequences is smaller, and a public-facing number must say which set it means.

## What the coverage is evidence *of*

Breadth of fixtures is not the same as correctness against the standard, and this repo separates the
two deliberately. The evidence layers — engine-self-output determinism goldens, the per-PR structural
diff against vendored `modelica-json` translations, and the oracle layer generated behind a
code-dependency firewall — are described in
[Verification and evidence](verification-evidence.md) and [`../TESTING.md`](../TESTING.md).

The load-bearing limitation, stated plainly: **no complete G36 sequence here has been executed
against an external Modelica / Buildings toolchain.** Scoped OpenModelica evidence covers one
exhaustive `CDL.Logical.Nand` Boolean case, one stateful `CDL.Logical.Toggle` event schedule, one
finite `CDL.Reals.Line` matrix with exact binary64 operations, and one seven-state exact-bit case
for the composed G36 `Reliefs` leaf. Beside them, one OpenModelica run per pilot checks the event
timing of `OnCounter`, `TriggeredSampler`, `TriggeredMax`, `IntegratorWithReset` and `PIDWithReset`
(PI) exactly over two ten-frame scenarios each, and `IntegratorWithReset`'s integration on a ramp,
which it equals at every frame (issues #670 and #1212); runs of
upstream's `CoolingCoilValve` check `PIDWithReset`'s resets and its integral, through both limits,
on the 78 synthetic Building 33 frames, to the solver's tolerance (issues #787 and #1214). Two of them showed the engine and OpenModelica apart where a pulse such as
`Change` is true on two consecutive frames; the settled-value rule of issue #800 resolved both, and
eight pilots against the pinned Buildings classes check it, with ten registered differences: eight
are limits of a frame-sampled engine, and two that involve the fall of a sample (`DVG-000013` and
`DVG-000018`) are open until the engine iterates events (issue #1166) ([execution
profile](execution-profile.md#pulses-on-an-event-input)). Three more runs, from negative start
times, equal the tool at every frame: `SampleTrigger` fires its instants before `t = 0` as the
pinned source does (issue #835, which resolved `DVG-000014`). Runs of the pinned `Stage.mo` (issue
#874) found that `Integers.Stage` evaluated its `when` once per frame where the tool iterates the
event to a fixed point (`DVG-000015`, resolved by that issue: the block stores its settled state,
and every NaN-free run equals the tool); at a hold that is not a multiple of the frame period the
engine keeps its own hold and the tool fires on another sequence, an accepted limit registered as
`DVG-000016`. The Line and Reliefs results do not cover arbitrary Real inputs, general tolerances,
solver behavior, or broader G36 behavior. `CDL.Logical.Pre` is explicitly excluded from an
expected-green OpenModelica differential under HostTick v1. The global Tier-3 report remains
skipped, and no number on this page stands in for that deferred coverage.

For what happens when you export a loaded sequence back out to CXF, see
[`cxf-round-trip.md`](cxf-round-trip.md).
