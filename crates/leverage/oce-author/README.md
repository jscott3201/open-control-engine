# oce-author

The authoring layer's library (M2; design note [`docs/design/authoring-layer.md`](../../../docs/design/authoring-layer.md),
issues #463, #464, #482, #492, #496 and #501). A leverage crate: among the `oce-*` packages it depends on `oce-api` and the leverage crate `oce-vocab` (for unit suffixes) only, never evaluates an expression,
and loads only throwaway engines of its own (validation stage 2), never one a host runs.
`publish = false`.

| Surface | What it is |
| --- | --- |
| `Sequence` and its statements | The typed model: one flat sequence of parameters (typed `ParameterType`: `Real`, `Integer`, `Boolean` or an enumeration type name), boundary inputs and outputs (with `quantity`, `display_unit`, optional `min` and `max` bounds (`Bound`) and `unit`, `origin_subject` and ordered `records`), leaf blocks with ordered assignments and typed connections, in authored order. Each statement carries text-form `Annotations` (comments, a blank line before it), the sequence its header comments (`annotations`) and `trailing_comments`, and assignments and parameters a text-only unit suffix; the wire form and the emitter ignore them. The model types are `#[non_exhaustive]`: build through the constructors or `SequenceBuilder`. |
| `SequenceBuilder` | A checked builder; refuses with a typed `BuildError` what it can see without the catalog. |
| `from_wire_str`, `from_wire_bytes`, `to_wire_string` | The strict-JSON wire form: closed objects, optional `io` settings, all other top-level and boundary keys required, absent ordinary values `""`/`[]`/`false` (never `null`), an object read from a JSON object only (never from the list of its values; any other type is `WireError::WrongType` with the path of the value, GitHub #544), connections as `"a.y -> b.u"`, boundary bounds as a list of at most one number (`"min": []` or `[0]`; a second item is `WireError::BoundListTooLong`). Reads are bounded (4 MiB, depth 8, 65,536 entries per list, 4,096-byte strings) and refuse hostile input with a typed `WireError`, which names itself with a stable `code()` (`WIRE_CODES`, pinned in order) and gives its `location()`; see [below](#wire-refusal-codes). Writes are canonical and byte-stable. |
| `WIRE_SCHEMA`, `wire_schema()` | The JSON Schema (draft 2020-12) derived from the wire DTOs with `schemars`, published at [`schema/sequence.schema.json`](schema/sequence.schema.json) and pinned byte for byte; the `class` enum is the catalog's authorable class paths and a sequence parameter's `type` enum is `parameter_type_names()` (`Real`, `Integer`, `Boolean` and every enumeration of `oce_api::enumeration_types()`, never a constant package). Strict profile: closed objects, all required, `anyOf` only over the value shapes. |
| `validate`, `validate_author_side`, `Finding` | Stage 1 checks the model and catalog (`STAGE_ONE_CODES`, 29 codes), including the [sequence budget](#sequence-budget), guard syntax and declared types (`invalid-guard`), repeated unconditional drivers of an unconditional target (`single-assignment`), unit suffixes, exact integers, enumeration members and numeric bounds on root and instance ports. Stage 2 emits and loads a clean model in a throwaway engine, then maps diagnostics to authored subjects. Every engine warning becomes an error finding except `stage-zero-hold`, which remains advisory (decision 14, issue #879). A subject outside the IRI scheme maps to `sequence` with the raw subject in `detail`. Findings are sorted by authored position, code and detail. |
| `emit_validated`, `Validated` | Emit under the caller's `EmitOptions` and run both validation stages over exactly the bytes returned: stage 2 loads those bytes and maps each diagnostic back by the caller's namespace (issue #677; `validate` judges the emission under the default namespace, so a namespace whose IRIs the engine refuses, or one that moves the document past `oce_api::MAX_CXF_BYTES`, went unseen). Refuses as `emit` does, in its order; an error finding in `Validated::findings` is stage 2's and the bytes must not be used. `oce emit`, `oce id` and `oce check` use it. |
| `emit`, `EmitOptions`, `EmitError` | The emitter to flat CXF: authored order, never sorted; member IRIs `{root}.{local}`, where `root` includes the namespace, any local qualifier, and the sequence name. Imported roots retain their namespace. For fresh models the default namespace is `urn:oce:author:`; an override must start with a scheme other than `S231` before its first `:` (a letter, then letters, digits, `+`, `-` or `.`, issue #677) and end in `#`, `/` or `:`. Block `@type` uses the fixed class base `http://example.org#Buildings.Controls.OBC.`. The emitter writes only authored assignments; arrays use the CXF array form (element by element under the flattened names when the author left a gap). An enumeration-typed sequence parameter uses its class IRI as `isOfDataType` and the full member path as value; a library constant uses its package IRI as `isOfDataType`. The emitter writes boundary `unit`, `quantity`, `displayUnit`, `min` and `max`, instance-port bounds, and declaration guards. It emits nonempty record arrays as a string under `urn:oce:semantic-records`. The canonical writer uses fixed key order, two-space indentation, ASCII and shortest round-trip reals. It binds `S231` to `http://data.ashrae.org/S231#` and writes `S231:translationSoftware` (`open-control-engine`) and `S231:translationSoftwareVersion` (the workspace version; OBC §8.4) on the root; these labels change with the workspace version and are not read back. Refuses stage-1 errors (`EmitError::Invalid`), a malformed namespace (`EmitError::InvalidNamespace`) and documents above `oce_api::MAX_CXF_BYTES` (`EmitError::TooLarge`). |
| `import_cxf`, `import_graph_v0`, `ImportOptions`, `Imported`, `ImportReport`, `ImportError` | The importer (importer note [`docs/design/importer.md`](../../../docs/design/importer.md), issue #496): the in-subset library CXF and the frozen prototype's v0 graph JSON into the model, a report of what was read and not carried, and a closed `ImportErrorKind` with a stable `code()` for every refusal; see below. |
| `parse_text`, `parse_text_bytes`, `print_text`, `fmt_text`, `ParseError`, `PrintError` | The text form (issue #482): a hand-written recursive-descent parser over `&str` or raw bytes, bounded at parse, refusing each malformed construct with one typed `ParseError { code, location, detail, record, io }` (`PARSE_CODES`, pinned in order); a canonical printer that is total or refusing (`PrintError::Unspellable`, `PrintError::Record` or `PrintError::Io`); `fmt_text` = parse then print, idempotent. See below. |
| `validate_text`, `ValidateTextReport`, `parse_text_with_spans`, `SourceMap` | Validation of a text document: both stages, with every finding's `span` set to its subject's line and column. The report is `Ok` also when it holds an error: read its `findings`, or ask `has_errors()`. |

## The importer

Two pure functions, one per source form, each returning `Imported { sequence, report }`: the
sequence in the source's own order and an `ImportReport` of what was read and not carried. Import
checks whether the source can be represented. It never specializes a guard or runs the sequence.

- **`import_cxf(bytes, &ImportOptions)`** reads one flat, single-root CXF document (the library
  dialect): leaf blocks; boundaries with `unit`, `quantity`, `displayUnit`, `min` and `max` (a bound
  read from a number or an untrimmed typed literal; on a Real boundary an Integer token converts
  to Real as in the loader, while on an instance port an inexact Integer stays an Integer for
  stage 1 to diagnose; a `unit` read under `S231:unit`, `S231:hasUnit` or
  `qudt:hasUnit` and a `displayUnit` under `S231:displayUnit` or `S231:hasDisplayUnit`, the
  spellings the loader reads, each a string or an IRI node read through the loader's closed unit
  table, `oce_api::unit_of_iri`, so `{"@id": "unit:K"}` is `K`); sequence parameters of a scalar or enumeration type;
  block parameters, arrays row-major under the catalog's template names; enumeration members and
  library constants as full member paths resolved through `oce_api::enumerations()`; connections.
- **`import_graph_v0(bytes, &ImportOptions)`** reads the prototype's compact block graph under the
  wire form's bounds: `bool`/`real`/`int` boundaries, blocks under `CDL.`, parameters by token kind.
  `unit` and `description` become comment lines on the boundary (split at line feeds, every other
  control character a space, each line truncated at a character boundary so `# ` plus the line
  stays within `MAX_V0_COMMENT_LINE_BYTES` = 4,096, the truncation reported), never
  `Boundary.unit`; the sequence gets `# imported from v0 graph JSON`
  (`V0_PROVENANCE_COMMENT`). Nothing about provenance reaches the wire form or the emitter.
- **`ImportOptions`** sets `derived_from` (none by default; the importer never derives one).
- **`ImportReport`** lists, in reading order, every `Dropped { subject, property, value }` (closed
  `DroppedProperty`: the CXF root's `@type` when it is not `S231:Block`, an `S231:label` that
  differs from the local name, a parameter's descriptive `unit`, `quantity`, `displayUnit`, `min`
  and `max` (both readers refuse a malformed shape, issue #559), an explicit false conditional
  flag on an unconditional declaration, and a v0 `unit` or `description`), every
  `Normalised` connector (one typed by a constant package, `S231:IntegerInput` with
  `isOfDataType …G36.Types.OperationModes`, read as the Integer the engine reads; importer note,
  decision 21) and every `Truncated` v0 comment line. An emitted document re-imports with an empty
  report.

Every refusal is an `ImportError { form, subject, kind }`, never a panic. `ImportErrorKind` is
`#[non_exhaustive]`; branch on `code()`, one of the stable kebab-case codes in
`IMPORT_ERROR_CODES` (pinned by an in-crate test, and each produced by `tests/import_codes.rs`):
`too-large`, `not-strict-json` (a key written twice, an integer outside `i64` at any depth, broken
syntax, non-UTF-8), `limit-exceeded` (v0 bounds), `unknown-key`, `namespace-mismatch` (a
`@context` that binds `S231` to any IRI but `http://data.ashrae.org/S231#`, or any term to the
namespace written through release 0.4.0), `missing-key`, `wrong-shape`,
`no-root`, `duplicate-id`, `unresolved-reference`, `stray-node`, `invalid-name`, the out-of-subset
kinds `nested-composite`, `instance-member`, `constant-member`, `conditional-component`,
`array-connector`, `array-sequence-parameter`, `expression-value`, `port-attribute` and
`connector-attribute` (`nominal`, `unbounded`), then `two-spellings` (one property under two keys
on one node, `S231:unit` beside `qudt:hasUnit`), `driving-sink`, `class-outside-obc`,
`datatype-mismatch`, `unknown-datatype`, `unknown-member-type`, `malformed-literal`,
`array-shape`, `string-value`, `malformed-connection`, `semantic-record`, `semantic-placement` and `io-settings`. A document with several out-of-subset
constructs is refused for the first of nested composite, conditional component, expression value,
port attribute and name, whatever its node order.

Of the 46 G36 catalog fixtures, 40 import and load warning-free through both author forms
(`tests/library_round_trip.rs`). Both emissions and the unedited original match the committed
content ID. The six refusals are:

| Kind | Fixtures |
| --- | --- |
| `nested-composite` (out of subset) | 4 |
| `expression-value` (trim's delay sum and relief-fan's parameter expression) | 2 |

A root such as `g36.source.reheat_overrides` carries `g36.source` as `root_prefix`.
Both serializations retain guarded blocks, guarded root ports and every authored connection.

Use the names `oce_api::class_ports` returns when writing a block endpoint in either form.
For example, `sum.u_1` names the first `MultiSum.u` element; `add.u1` names a literal scalar.
A matrix element takes an underscore before each one-based index (`rep.y_1_2`).
Stage 1 checks names and declared types in guards; the engine evaluates them at load.
Use Boolean parameters (`have`, `!have`), `and`, `or`, parentheses, and enum comparisons
such as `mode != OutdoorAirSection.SingleDamper`. Emitter and importer translate between
`Type.Member` and the catalog's full CXF member path.

`port abs.u @min -2 @max 2` sets bounds on this configured instance port. Inputs and outputs
use the boundary bound rules. An input bound can tighten the domain of a connected root input;
an output bound is checked at load and does not clamp the tick. Other instance-port attributes
are refused. Wire sequences require `root_prefix`, blocks and root ports require `guard`, and
blocks require `ports` (respectively `""`, `""`, `[]` when unused).

The three v0 golden pairs vendored from the prototype (`tests/fixtures/v0/`, provenance in its
`PROVENANCE.md`) each import and load to the content id of the CXF the prototype wrote.

The stage-1 / engine parity table, the library round-trip table and the permutation classes are
in the tests (`src/validate/engine_tests.rs`, `tests/library_round_trip.rs`,
`tests/emit_permutations.rs`); emitted byte goldens are under `tests/fixtures/emit/`.

A block parameter `value` takes one of five shapes on the wire:

| Shape | Example | Model |
| --- | --- | --- |
| number | `1`, `0.5`, `1e-7` | `Literal::Integer` with no fraction or exponent, else `Literal::Real` |
| boolean | `true` | `Literal::Boolean` |
| string | `"text"` | `Literal::Text`; always text, never a reference |
| reference | `{"ref": "dTHys"}` | `ParamValue::Ref` to a sequence parameter |
| member | `{"member": "SimpleController.PI"}`, `{"member": "OperationModes.occupied"}` | `Literal::Member` (`MemberRef`): an enumeration member or a library constant |

A sequence parameter's value takes the same shapes except the reference.

## Sequence budget

Stage 1 allows 4,194,304 constructed 64-bit words and 65,536 scalar block ports
(inputs plus outputs) per sequence, including direct Rust models. For example,
`MultiSum(nin = 32768)` costs 32,769 ports, so the second such block crosses the limit.
Parameter rules run first. A valid probe counts even if another assignment was withheld
and its ports are discarded. The first excess reports `resource-limit-exceeded` on that
block before naming its ports. Findings already collected, including the initial name
checks, stay sorted. Later probes, port indexes, dependent checks and stage 2 are skipped.
`emit` and `emit_validated` return `EmitError::Invalid` with these findings.

## Wire refusal codes

Every refusal of the wire reader is a `WireError`, never a panic. The enum is `#[non_exhaustive]`,
so a match on its variants outside this crate needs a wildcard arm; branch on `code()` instead
(issue #495). `WireError::code(&self) -> &'static str` is one of the stable kebab-case
codes in `WIRE_CODES`, one per variant in declaration order. The code depends on the variant
alone, and a code is not renamed or reused within one commit; before 1.0 it may still change (see
[Crates a host may link](../../../docs/facade-contracts.md#crates-a-host-may-link)); a new variant
brings a new code. An in-crate test
(`src/wire/codes_tests.rs`) pins the list against a match with no wildcard arm, so a variant
cannot be added without a code, and `tests/wire_codes.rs` produces each code from a document.

| Code | Variant | Refused |
| --- | --- | --- |
| `not-utf8` | `NotUtf8` | bytes that are not UTF-8 (`from_wire_bytes` only) |
| `byte-order-mark` | `ByteOrderMark` | a document that starts with a byte-order mark |
| `input-too-large` | `TooLarge` | a document larger than `MAX_WIRE_BYTES` (4 MiB) |
| `nesting-too-deep` | `TooDeep` | objects and arrays nested deeper than `MAX_WIRE_DEPTH` (8) |
| `list-too-long` | `ListTooLong` | a list longer than `MAX_WIRE_LIST_LEN` (65,536) |
| `string-too-long` | `StringTooLong` | a string longer than `MAX_WIRE_STRING_BYTES` (4,096) in the source or canonical spelling |
| `duplicate-key` | `DuplicateKey` | an object that repeats a key |
| `non-finite-number` | `NonFiniteNumber` | `NaN` or `Infinity` as a number, or a real that overflows binary64 |
| `integer-out-of-range` | `IntegerOutOfRange` | an integer token outside the `i64` range |
| `control-character` | `ControlCharacter` | a control character in a string, raw or escaped |
| `unknown-key` | `UnknownKey` | a key the object's schema does not define |
| `missing-key` | `MissingKey` | an object without a required key |
| `wrong-type` | `WrongType` | a value of the wrong JSON type, or an unknown enumerator |
| `json-syntax` | `Syntax` | a document that is not JSON |
| `bound-list-too-long` | `BoundListTooLong` | a boundary's `min` or `max` list with a second item |
| `malformed-connection` | `MalformedConnection` | a connection string without exactly one `->` |
| `semantic-record` | `Record` | a shared codec failure with expanded subject, fault kind, zero-based ordinal and field |
| `io-settings` | `Io` | a checked engineering fault with subject, field, codec code and wire path |

`WireError::location(&self) -> Option<Location>` is the 1-based line and byte column the refusal
carries. Four read refusals have none: `not-utf8` (it carries a byte offset), `byte-order-mark` and
`input-too-large` (the whole document) and `malformed-connection` (connection index).
`semantic-record` includes an indexed path and, when reading, the original value's opening quote.
`StringTooLong.at` also points to the original opening quote, even if only the canonical
ASCII spelling exceeds the limit. It is `None` when writing a model without source text.

The list is a contract of its own, beside `PARSE_CODES`, `STAGE_ONE_CODES` and
`IMPORT_ERROR_CODES`: a code is unique within its list, not across them. Ten wire codes are
spelled as the text form's code for the same defect (`not-utf8`, `byte-order-mark`,
`input-too-large`, `nesting-too-deep`, `string-too-long`, `non-finite-number`,
`integer-out-of-range`, `control-character`, `semantic-record`, `io-settings`). Stage 1 shares
`malformed-connection` and `io-settings`. Import shares `unknown-key`, `missing-key`,
`malformed-connection`, `semantic-record` and `io-settings`.

## Enumeration types, members and bounds (issue #492)

The three model changes of the importer note (`docs/design/importer.md`, decisions 1 to 6 and 10),
which the importer reads:

- **Enumeration-typed sequence parameters.** `ParameterType::Enum(type_name)`, spelled by the
  enumeration's last segment in both forms: wire `"type": "SimpleController"`, text
  `param conTyp : SimpleController = SimpleController.PI`. The value is a member of that type. The
  reader and the parser accept any type string (the schema's `type` enum lists the known ones);
  the validator resolves it through `oce_api::enumeration_types()` and refuses an unknown name or a
  constant package (`unknown-enum-type`). A block parameter of `ValueType::Enum(c)` may reference
  it only when the type resolves to class `c`; any other pairing is `parameter-kind-mismatch`. The
  emitter writes `isOfDataType` the class IRI and the full member path, as the corpus does.
- **Members.** `Literal::Member(MemberRef)` covers an enumeration member (`SimpleController.PI`)
  and an Integer constant of a library constant package (`OperationModes.occupied`), one wire tag
  and one text spelling; the type name decides which, through `oce_api::enumerations()`. A constant
  fits an Integer parameter (sequence or block) and grounds to its Integer; on any other parameter
  it is `parameter-kind-mismatch` (`unknown-enum-literal` on an enumeration parameter). The emitter
  writes the package IRI as the node's `isOfDataType` (importer note, ruling 9).
- **Boundary bounds.** `Boundary::min` / `max`, each an optional `Bound` (an Integer or Real number
  literal, never a reference): wire `"min": []` or `[<number>]`, text `@min <number>` / `@max
  <number>` beside `@displayUnit` (no unit suffix). A Real boundary takes either kind (an Integer
  widened, exactly up to 2^53), an Integer boundary an Integer inside the engine's `i32` Integer
  domain (a bound outside `i32::MIN..=i32::MAX` is refused by stage 1, because the engine would
  narrow it silently), a Boolean boundary none (`invalid-bound`); a non-finite bound is `non-finite-bound` (the builder refuses it too,
  `BuildError::NonFiniteBound`) and `min > max` is `crossed-bounds`. The emitter writes `S231:min` /
  `S231:max` after `S231:displayUnit`: a typed `xsd:double` on a Real boundary, a bare JSON integer
  on an Integer one. On an input they are the effective acceptance domain and inside the canonical
  content id; on an output they are load-checked and outside it. `nominal` and `unbounded` are not
  carried.

Goldens regenerate only with `OCE_BLESS_AUTHOR=1 cargo nextest run -p oce-author` (see
`.agents/project-facts.md`).

## The text form

A terse line grammar (authoring note, "Text form"; decisions 1, 3, 12, 13 and 15). The worked
example:

```text
# Economizer enable on outdoor-air temperature with a deadband.
sequence econ_enable
derived_from none

param dTHys : Real = 1 K

in TOut : Real @unit K @quantity ThermodynamicTemperature @displayUnit degC
in TOutCut : Real @unit K
out ecoEna : Boolean

block sub = CDL.Reals.Subtract
block hys = CDL.Reals.Hysteresis(uLow = 0.0 K, uHigh = dTHys)

TOutCut -> sub.u1
TOut -> sub.u2
sub.y -> hys.u
hys.y -> ecoEna
```

### Grammar

```text
file        = sequence-stmt derived-from-stmt [ "origin_root" string ] { statement }
sequence-stmt = "sequence" name [ "@rootPrefix" path ] [ "@io(" payload ")" ]
derived-from-stmt = "derived_from" ( "none" | provenance-id )
statement   = param-stmt | in-stmt | out-stmt | block-stmt | port-stmt | connection
param-stmt  = "param" name ":" ( type | name ) "=" scalar   (a name: an enumeration type)
in-stmt     = "in" name ":" type { tag }        (out-stmt alike, with "out")
block-stmt  = "block" name "=" path [ "(" [ assign { "," assign } ] ")" ] [ "@if" string ]
port-stmt   = "port" name "." name { "@min" number | "@max" number }
assign      = name "=" ( scalar | list )
connection  = path "->" path                    (an endpoint: name or block.port)
scalar      = number [ suffix ] | "true" | "false" | string | path
list        = "[" item { "," item } "]"         (items scalars, or rows of scalars)
tag         = "@unit" atom | "@quantity" atom | "@displayUnit" atom | "@min" number
            | "@max" number | "@io(" payload ")" | "@origin(" string "," string ")"
            | "@record(" string "," string "," string "," payload ")" | "@if" string
payload     = JSON string
type        = "Real" | "Integer" | "Boolean"
path        = name { "." name }
number      = [ "-" ] ( "0" | [1-9][0-9]* ) [ "." [0-9]+ ] [ ( "e" | "E" ) [ "+" | "-" ] [0-9]+ ]
suffix      = ( "1" "/" factors ) | factors [ "/" factors ]      (at most one "/")
factors     = factor { "." factor }, factor = symbol [ [ "-" ] digits ]   (exponent not zero)
atom        = 1 to 256 bytes of printable ASCII ("!" to "~") without "#"
provenance-id = [a-z][a-z0-9]* ":" body         (at most 256 bytes in all)
body        = 1 or more bytes of printable ASCII ("!" to "~", "#" included)
string      = '"' { character | '\"' | '\\' | '\n' } '"'
comment     = "#" to the end of the line, anywhere
```

- One statement per line, except a block's `(...)` list and the lists inside it, which may span
  lines. Spaces separate tokens; tabs, carriage returns and other control characters are refused,
  and so are bidirectional overrides and isolates (U+202A to U+202E, U+2066 to U+2069) anywhere,
  comments and strings included (`control-character`).
- A `name` is any word `[A-Za-z_][A-Za-z0-9_]*`; whether it is a valid declared name (not a keyword
  or reserved word, at most 128 bytes, unique) is the validator's judgement, never the parser's.
  Stage 1 also refuses `invalid-name` when a qualified identity exceeds 512 bytes, so engine
  diagnostics retain the full subject. Count the namespace (`urn:oce:author:` by default), root
  prefix, sequence, declaration and any assignment or resolved port, including separating dots.
  A dotted name (`CDL.Reals.Abs`, `hys.y`, `SimpleController.PI`) has no space on either side of a
  dot (`stray-token`).
- An `atom` runs to the next space or `#` and must be printable ASCII (`malformed-atom`). A
  provenance id runs to the next space and may contain `#`. It too must be printable ASCII
  (`malformed-atom`), and it starts with a lowercase format name and a colon, as in
  `cxf:fnv1a128:0123abcd`. The parser reads one without them, and stage 1 reports it as
  `invalid-provenance-id`.
- The provenance statement is `derived_from` (issue #529). `extends` is kept for its CDL meaning,
  composite inheritance (OBC specification §7.15): it starts no statement, so a file in the
  earlier spelling is refused (`missing-derived-from` in the header, `unknown-keyword` after it),
  and a wire document with an `extends` key is refused (`WireError::UnknownKey`, `unknown-key` in
  an `oce` report). `derived_from` is a text-form keyword (`TEXT_FORM_KEYWORDS`) and `extends` a
  Modelica reserved word, so neither is a declared name.
- On the right of `=` in a block, a bare `name` is a reference to a sequence parameter and a
  dotted `Type.Member` a member of an enumeration or a library constant package. A sequence parameter takes a literal or a member,
  never a reference or a list (`misplaced-value`). `NaN`, `inf` and `Infinity` in any case are
  refused as values (`non-finite-number`), and stage 1 refuses them as declared names
  (`invalid-name`, `NON_FINITE_WORDS`), so every reference a clean model holds is spellable.
- A sequence parameter's type is `Real`, `Integer`, `Boolean` or any other word, read as an
  enumeration type name the validator resolves; a boundary's type is one of the three
  (`unknown-type`). `@min` and `@max` take one number token and nothing after it but another tag,
  a comment or the end of the line (a unit suffix is `stray-token`). A `port` statement with
  neither bound parses, then stage 1 reports `invalid-bound`.
- An integer token is a `Literal::Integer` and never becomes a Real; a token with a fraction or an
  exponent is a `Literal::Real`. A leading `+` or a leading zero is **refused**
  (`malformed-number`), not normalized; `-0` reads as the Integer `0`, as on the wire.
- **Unit suffixes are base units, or one scaled time unit alone** (decision 13 as amended by the
  vocabulary note's decision 14; issue #501). A base-unit suffix is built from coherent,
  unprefixed SI symbols (`BASE_UNIT_SYMBOLS`: `m kg s A K mol cd rad sr Hz N Pa J W C V F Ohm S Wb
  T H lm lx Bq Gy Sv kat`), so `86400 s`, `1 m3/s` and `4180 J.kg-1.K-1` are accepted, and the
  number is the value as written. A suffix that is exactly `min`, `h` or `d`
  (`oce_vocab::SCALE_FACTORS`) **scales**: the value is the base-unit Real, rounded once, and
  `Assignment::scaled_from` keeps the written number, so **`fmt` prints `1 h` again**; the wire
  form and the emitter see `3600.0`. An Integer is scaled by its exact product. A Real is scaled
  from the binary64 it parses to, through that value's shortest round-trip decimal (the spelling
  `fmt` prints), not from the digits as typed (`1.1 h` is `3960.0`). That is why `fmt` never moves
  a value, and it has two consequences: a Real typed with more digits than binary64 holds can
  scale to about an ulp (more for a subnormal) from the exact product of its typed digits
  (`1.10000000000000009 h` is `3960.0`), and an Integer and a Real spelling past 2^53 scale
  differently (`9007199254740993 min` is `540431955284459584.0` s, `9007199254740993.0 min` is
  `540431955284459520.0` s). A scaled
  Integer past 2^53 is accepted, though the same Integer unscaled on a Real parameter is
  `parameter-out-of-range`. A scaled value past binary64 is `non-finite-number`. `20 degC`, `3 kPa`, `1 m3/h` (a scaled symbol in a
  compound) and `1 hr` are refused (`unit-not-base`). Whether the suffix fits its parameter is
  stage 1's `unit-suffix-mismatch`: it must reduce to the block parameter's declared unit
  (`oce-vocab`), spelled alike (`delayTime = 5 K` is refused, `3600 s` and `1 h` are not), and a
  scaled suffix on a parameter that declares no unit, or on a sequence parameter, is refused; a
  base-unit suffix where no unit is declared stays an annotation. The grammar is a subset of
  Modelica's unit syntax: a symbol with an optional non-zero integer exponent (`m2`, `s-1`; `K0` and
  `m-0` are refused), `.` for products, at most one `/` whose right-hand side is the whole
  denominator, and no parentheses. So `kg/m.s2` reads as kg/(m·s²), a deliberate deviation from
  Modelica's left-to-right reading. The suffix is kept on the model as a text-only annotation;
  whatever follows a number on its line, up to `,`, `)`, `]` or `#`, is read as its suffix.
- A list lowers to one assignment per element under the catalog's element names
  (`oce_api::param_element_name`: `k = [1, 2]` is `k_1`, `k_2`; `K = [[1, 0], [0, 1]]` is
  `K_1_1` … `K_2_2`, row-major). For an unknown class or parameter the same shape is used, so the
  validator names the elements. A list nests at most two deep and is never empty or ragged
  (`malformed-list`; the note's `list` production allowed an empty one). Inside a list, an
  end-of-line comment belongs to the element before it, as a statement's does.

### The canonical printer and `fmt`

`fmt_text` is `parse_text` then `print_text`, and `fmt_text(fmt_text(t)) == fmt_text(t)`.

- **Section order**: header comments, `sequence`, `derived_from`, then parameters, inputs,
  outputs, blocks and connections, each section in authored order (decision 12). Nothing is sorted.
- **Spelling**: one space around `=`, `->` and `:`; Reals (bounds included) in Rust's shortest round-trip spelling
  (`1.50` → `1.5`, `1E5` → `100000.0`, `0.000001` → `1e-6`); Integers bare; suffixes re-emitted
  after one space; tags in the grammar's order; two-space indentation; one final line feed.
- **Blocks** print on one line when they have at most two items, none annotated, and the line fits
  in 100 columns (`MAX_ONE_LINE_COLUMNS`); otherwise one item per indented line. An empty `()`
  is dropped.
- **Comments and blank lines** come from the annotations. A blank line before a statement (or its
  comments) is kept as one; a run collapses to one. Own-line comments stay above the statement
  that follows them. **An end-of-line comment moves to its own line above its statement** (inside
  a block's list, above its assignment; after `(` or `)`, above the block). Comments before
  `sequence` or between `sequence` and `derived_from` print above `sequence`; comments after the
  last statement print last, after one blank line. A comment after the last item of a `(...)`
  or `[...]` is refused (`comment-before-close`). Trailing spaces in a comment are dropped. A
  comment is at most `MAX_COMMENT_BYTES` (8,189) bytes after its `#`, the line bound less the `#`
  and the two-space indent the printer may give it (`comment-too-long`).
- **Arrays regroup through the catalog** only when the run is exactly what the block assigns of
  that array: every element of the template the block holds, consecutive, starting at index 1, in
  row-major order, at least two elements, a matrix a whole rectangle, and no comment or blank line
  before any element but the first. It prints as `name = [..]`, one element or row per line when it
  does not fit in 100 columns, and one cell per line for a row that does not. Anything else prints
  flattened: a gap (`k_1 = 1, k_3 = 3`), another order (`k_2 = 2, k_1 = 1`), an element elsewhere
  in the block (`k_1 = 1, nin = 2, k_2 = 2`), a partial matrix, a lone first element, a commented
  element or an unknown class.

**Total or refusing.** `print_text` returns `Result<String, PrintError>` and never emits text that
parses to a different model. A name, class path, atom, suffix, string, value or `derived_from` id
the lexer would not read back as the same value — a space or line feed in a name, `#` in an atom,
a non-path class, a suffix that is neither a base unit nor a scaled time unit alone, a suffix
after a value that is not a number, a scaled suffix whose written number (`scaled_from`) is
missing or does not scale to the value bit for bit, a written number with no scaled suffix or
with a base-unit one, `none` as a `derived_from` id, a reference named `true` or `inf`, a member
with no `Type.`, an enumeration type spelled as a scalar type or not as one word, a non-finite
Real or bound, a control character or bidirectional override in a string — is refused with
`PrintError::Unspellable { subject, detail }`, and so is a statement whose printed line would
pass 8,192 bytes (a dotted name or a tag list too long for one line) and a document that would
pass 4 MiB, 100,000 lines or 65,536 statements of one kind. Stage 1 runs the same suffix check
(the agreement and the 256-byte token bound) and reports a failure as `unit-suffix-mismatch`, so
no suffix stops a model that validates clean from printing. The only
normalizations are the parser's own: a comment with a line feed prints as several comment lines,
trailing spaces in a comment are dropped, and the header's `blank_line_before` is not printed.

**The round-trip property.** For every model `m`, `print_text(m)` either refuses or returns text
within every parse bound that `parse_text` reads back as `m` (up to the three normalizations).
Canonical expansion can refuse a record string or a whole declaration even when the
model passes stage 1. A successful `fmt_text` is idempotent.

### Engineering settings

Use `SequenceBuilder::io(RootSettings { … })` once and set `Boundary.io` before adding
that boundary. Omit `io` in wire JSON for no request. Otherwise supply a nonempty object:
`generatePointlist` and/or `controlledDevice` on the sequence; `physical`, `hardwired`
and/or `trend` on a boundary. A trend requires `interval` in seconds and permits `enable`.
Text carries the same compact object inside a quoted string:

```text
sequence fan @io("{\"generatePointlist\":true,\"controlledDevice\":\"AHU\"}")
derived_from none
in reading : Real @io("{\"physical\":\"sensor\",\"hardwired\":false,\"trend\":{\"interval\":0.125,\"enable\":false}}")
out result : Real
reading -> result
```

The object is closed. These are all its keys and values:

| Key | Value |
| --- | --- |
| `generatePointlist` | `true` or `false`. Absent means that no list is requested. |
| `controlledDevice` | A label of 1 to 256 bytes of UTF-8, not blank and without control characters. It is allowed alone, and the list then stays off. |
| `physical` | `sensor` (inputs only), `actuator` (outputs only) or `software` (either). Absent means unknown. |
| `hardwired` | `true` or `false`. `true` is refused beside `software`. |
| `trend` | An object with `interval` and, if you like, `enable`. |
| `interval`, in `trend` | A JSON number of seconds from 0 to 4,294,967,295, fractions allowed, at most 32 bytes as written. 0 asks for a sample on each change, a positive number for one per period. A minus sign is refused, also in `-0`, and so is a positive number that would round to 0. |
| `enable`, in `trend` | `true` or `false`. Absent means `true`. |

Anything else refuses the whole document, with one of these codes:

| Code | Cause |
| --- | --- |
| `io-shape` | An empty object, `null`, an unknown key, a value of the wrong JSON type, or a `trend` without `interval`. |
| `io-placement` | A known key on the wrong subject, such as `physical` on the sequence. In CXF also settings on another node or under [another name](../../../docs/cxf-composite-subset.md#point-list-settings). |
| `io-duplicate` | A key written twice, compared after JSON escapes are decoded. |
| `io-value` | A value that the table does not allow, such as another word for `physical`, a blank label or an interval out of range. |
| `io-conflict` | `physical` contradicts the direction of the port or `hardwired`. |
| `io-limit` | More than 4 KiB as written for one subject or 1 MiB for the document, a label over 256 bytes, or an interval over 32 bytes. |

The CXF property is literally `urn:oce:io`. The CLI's `io-settings` refusal carries `io.code`,
`io.subject` and `io.field`; `IoFault::code()` names the engine category. The text location
points at the opening quote and wire at the object, or the offending key for a duplicate.
`oce-diff` compares explicit fields: omission differs from false. Only an explicit true list
switch selects executable declarations. Keep disabled intervals; the host owns sampling.
Background: the [I/O inventory design note](../../../docs/design/io-inventory.md).

### Semantic records and migration

Move `semantic.unit` to `Boundary.unit` (wire `unit`, text `@unit`). Remove the old
`semantic` object. Replace descriptive tags with reviewed tuples; do not infer
languages or versions. The wire writer now returns `Result<String, WireError>`.
Every boundary requires `records` (empty `[]`) and `originSubject` (fresh:
`{"direction":"","iri":""}`); the sequence requires `originRoot` (fresh: `""`).
Each record has four required strings: `language`, `version`, `format`, `payload`.

```text
sequence fan
derived_from none
origin_root "urn:plant:fan"
in enabled : Boolean @origin("in","urn:plant:fan.enabled") @record("Vendor","1","text/plain","A\u000d\nB")
```

Record payloads and `@io` arguments accept JSON escapes for arbitrary Unicode. Preserve decoded bytes,
including controls and repeated tuples, independently of the connector unit. Keep
4,096 bytes per written string in each form and 8,192 per text line. Wire is ASCII;
text escapes controls and bidi formatting characters. Check each target independently.
Default emission preserves the imported root. Use `Sequence::rebase` to change its
namespace, acknowledge every payload and discard any prior bindings. Use the returned
old-to-new IRI map to update external references. `oce-diff` compares each tuple by
ordinal; computation IDs alone cannot compare this evidence. The
[record contract](../../../docs/cxf-round-trip.md#project-semantic-records) gives the keys of an
`OCE-Point` payload, every limit and the refusals.

### Bounds

Each refused one past its limit with its own code, and accepted at it: 4 MiB (`input-too-large`),
100,000 lines (`too-many-lines`), 8,192 bytes per line (`line-too-long`; the note's 4,096 amended
so the longest wire string fits on one line), 256 bytes per name, number, suffix, atom or
provenance id (`token-too-long`), 4,096 bytes per string as written (`string-too-long`), list
nesting 2 (`nesting-too-deep`), and 65,536 statements of one kind or assignments in one block
(`too-many-statements`), and 8,189 bytes per comment (`comment-too-long`). Non-UTF-8
(`parse_text_bytes`), a byte-order mark, control characters and bidirectional overrides are
refused before a token is read. Nothing in the parser panics or recurses past the list depth.

### Spans

`validate_text` (and `validate_text_author_side`) fills `Finding::span` from a `SourceMap` built
while parsing: `sequence` is the sequence name, `derived_from` its operand, a declared name its
declaration's name, `block.param` the assignment's name (an array element's value), an array's
base (`m.k`, the one node the emitter writes for the array) its first authored element, where
stage 2 places an engine finding about the array (issue #617), and `connection[N]` the
connection's source. A subject can name several statements, so a finding is
placed on the one the validator reported it on, not on the first its subject names: a
declaration named like a header word (`in sequence : Real`, `param derived_from : …`, refused
as `invalid-name`) keeps its findings on its own line, the header's stay on the header, and a
`duplicate-name` or `duplicate-parameter` finding is placed on the repeat it reports (issue
#585). A finding whose subject a caller rewrote is placed on the subject's statement only when
the subject names exactly one; when it names several, the finding keeps `None` rather than a guess
among them. A subject no statement names (an engine `connector#N` stage 2 could not map) keeps
`None`, as do wire-form findings. The index is built once per document, so placing the findings
of a document at the statement cap costs about what validating it does.

The bundle texts (`tests/fixtures/text/*.oce`) and the `fmt` goldens
(`tests/fixtures/text/fmt/*.out.oce`) regenerate with `OCE_BLESS_AUTHOR=1`, like the other goldens.
