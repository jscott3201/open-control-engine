# The `oce check` load report

**Design note for issue #574, written before any code, ruled on 2026-11-28 and amended after
review the same day (see [Rulings](#rulings)).** The build depends on GitHub #823 (ruling 8). It
settles what `oce check <FILE>` prints: the facts a vector set or a commissioning spec needs from a
sequence before it can bind to it. The [authoring note](authoring-layer.md) ("CLI") listed `check`
in M2 and deferred it on 2026-11-09 (#489) until M3 defined the load report it would print. The
[vectors note](vectors.md), decision 36, kept it out of `oce verify`, because "the receipt defines
no load report. What binding needs (inputs with types and bounds, outputs, parameters) is what
`oce check` should print". This note is that load report. The verb and its tests are one later PR
in `crates/leverage/oce-cli`; that PR also adds the dated amendment to the authoring note's "CLI"
row that decision 36 asks for. Earlier verbs settled their own detail outside the authoring note
the same way: `id` in the [content-id note](content-id.md), `import` in the
[importer note](importer.md), "The `oce import` verb".

**As landed (2026-12-01, issue #574).** The verb is built as this note settles it, in
`crates/leverage/oce-cli/src/commands/check.rs`. The bound is exact on the bytes printed: the
report with every table empty is measured, then each row's pretty spelling at its nesting depth
and its separator, and a test holds the count to the printed length over every pinned document;
a report of exactly 32 MiB is printed and one byte more is refused. The largest report of any
tracked document is 52,511 bytes (the G36 cooling-only controller), about 1/639 of the bound.
Three findings of the build: the engine refuses a document whose two parameter rows would spell
one path (`array-flatten-collision`), so the stable sort is pinned by a unit test, not a document;
no document can declare an enumeration-typed boundary input, so the `Enum` row is covered through
parameters and the value spelling; and the engine already holds a document's scalar parameter
paths to 8 MiB, so the amplification the bound stops is reached through declared outputs sharing
one long driver port, each row spelling it as `driver_path`. What the bound holds exactly is the
bytes printed. The "bound plus one row" of ruling 8 is true of those bytes, not of memory: the
rows are held as JSON values until the report is written, so a run holds a small multiple of the
bound, measured and not pinned (in a debug build, 110 MB of peak resident memory for a 32 MiB
report, 54 MB for a run refused one byte past it).

## What it is, and is not

It **is** one read-only verb over the facade, in the shape of `oce id`: read one file in one of
three forms, emit and validate it if it is authored, load the CXF in a throwaway `Engine`, and
print one `oce-report/1` report whose command keys are the loaded model's boundary, parameters,
block count and content id.

It **is not**:

- **a new rule or a new type.** Every value comes from a facade accessor that exists today, and
  every spelling from one an `oce` report already prints (the tables below name each source);
- **a binder.** It reads no vector set or spec, and says nothing about whether one binds. That is
  `oce verify`'s question;
- **a receipt.** It carries no `receipt_id`, no `spec_id` and no timing;
- **a dump of the model.** No connections, no topology, no internal connectors and no state
  layout. `LoadedModel` and `Engine::topology` already serve a host that wants those.

## What the specification calls these facts

The report's keys follow the terms of the public OBC specification (CDL, chapter 7; verification,
chapter 12):

- **Inputs and outputs.** "Blocks expose their inputs and outputs through input and output
  connectors" (§7.8). A Real connector carries `quantity`, `unit`, `displayUnit`, `min` and `max`
  (§7.4.1.1), and "if the `quantity`, `unit`, `min` or `max` attributes are set to a non-default
  value for both connector variables, then they must be equal" (§7.10). The engine applies that
  unification at load; the report prints its result.
- **Parameters.** "A `parameter` is a value that does not change as time progresses" (§7.4.2), and
  its value "can be changed during run-time through a user interaction with the control program",
  unless it is structural (§7.7.1).
- **What a verification test reads.** §12.7.2, step 2: "extract all input and output variable
  declarations" of the sequence. Its point mapping (Listing 12.2): "The `cdl` part specifies the
  `name`, the `unit` and the `type` of the point in the CDL sequence", and "some points may not have
  a unit, but only have a type." The commissioning note reads that mapping unchanged ("Point
  mapping"). The report gives an author those three facts for every boundary point, plus the bounds
  a frame is held to.

## The verb

```text
oce check <FILE> [--from cxf|text|wire] [--namespace <IRI>] [--render auto|always|never]
```

Its input rule, its read bounds, its pipeline and its refusal codes are `oce id`'s, step for step
(`crates/leverage/oce-cli/src/commands/id.rs`, module header, steps 1 to 5):

1. **Form.** `--from` when given; stdin (`-`) without it is `missing-from`; otherwise the name, by
   `id::form_by_name`: CXF for a name ending in `.jsonld` or `.cxf.json` (tested first), text for
   `.oce`, wire for any other `.json`, else `unknown-form`.
2. **Namespace.** `--namespace` beside a CXF document is `namespace-needs-authored`.
3. **Read.** A CXF document at `oce_api::MAX_CXF_BYTES` (8 MiB), a text or wire file at its form's
   limit (4 MiB), the size from metadata before a byte is read.
4. **Authored files.** The parse, `oce_author::emit` under the `--namespace` rule, both validation
   stages.
5. **Load.** A fresh engine loads the CXF bytes. Then the report is collected (below), from one
   `Engine::topology()` call (the two boundary tables and `blocks.len()`), `Engine::params()` and
   `Engine::content_id()`.

Steps 1 to 5 are `id`'s own functions, shared, not copied (ruling 3). Two changes to
`crates/leverage/oce-cli/src/commands/id.rs` make that possible, neither of which changes a byte
`oce id` prints:

- `document` becomes `pub(crate)` and returns the authored file's findings instead of deciding the
  refusal: `Ok(cxf)`, `Err(Stop::Findings)` (the findings and `stages` already recorded, no error
  added) or `Err(Stop::Refused)` (an error recorded). `id` turns `Stop::Findings` into the
  `not-loadable` error it adds today, so its exit 2 and report are unchanged; `check` answers it
  with exit 1 and `validate`'s report (ruling 4). The emitter's `TooLarge` refusal, recorded today
  as the `document-too-large` finding plus `not-loadable`, is a `Stop::Findings` too.
- `content_id(cxf)` splits into `load(cxf) -> Result<Engine, Unnamed>` (the `not-loadable` refusal
  with the engine's diagnostic codes) and the id taken from that engine, so `check` keeps the loaded
  engine for the collection.

Stdout is the report on every exit, as for `validate`: there is no `--json`, because the report
is the answer. The human rendering goes to stderr under `--render`, as for every verb.

## The report

The common keys are the README's (`crates/leverage/oce-cli/README.md`, "The JSON report"):
`tool`, `schema` (`oce-report/1`), `command` (`check`), `input`, `ok`, `findings`, `errors`. The
report's writer is `crate::report::Report` (`src/report.rs`): keys sorted at every depth, two-space
indent, one final line feed. `check` adds these command keys:

| Key | Type | Present | Source |
| --- | --- | --- | --- |
| `form` | `cxf`, `text`, `wire` or `null` | always | `id::form_name`, as in `id`'s report |
| `stages` | array | once a validation stage of a text or wire file ran | `validate::record`, as in `id`'s report |
| `content_id` | string | exit 0 | `Engine::content_id`, the bytes `oce id` prints without its line feed |
| `block_count` | integer | exit 0 | `Topology::blocks.len()`: authored elementary blocks, excluding reserved lowering blocks |
| `inputs` | array | exit 0 | `Topology::boundary_inputs`, in its order: UTF-8 path order, the order of `Engine::input_definitions()` |
| `outputs` | array | exit 0 | `Topology::boundary_outputs`, sorted by `path` bytes (the topology's own order is document order, "key by path, never by index") |
| `parameters` | array | exit 0 | `Engine::params().iter()`, sorted by path bytes, stably (below) |
| `load_warnings` | array of string | exit 0 | the load's warning `DiagCode` spellings, in load order, at most 64 |
| `load_warnings_total` | integer | exit 0 | the count before the cap |

`load_warnings` and `load_warnings_total` are the vector receipt body's two keys of the same name,
with the same cap ([vectors note](vectors.md), "Body"). An authored file never has one: stage 2
reports every engine warning as an error finding (authoring note, ruling 14), so such a file is
exit 1 before a load report exists. *As amended (issue #879):* but one, `stage-zero-hold`, which
ruling 14 as amended keeps as a warning finding; a text or wire file whose only findings are such
warnings loads (exit 0), with `findings` and `stages` beside the load keys and the warning in
`load_warnings`.

**An input** is one object per `oce_api::DeclaredInput` of `Topology::boundary_inputs`
(`crates/oce-api/src/topology.rs`: `path`, `value_type`, `quantity`, `unit`, `display_unit`, `min`,
`max`). It is the same input, in the same order, as `Engine::input_definitions()`, with `min` and
`max` "exactly as `InputDefinition::min` reports it":

| Key | Type | Source |
| --- | --- | --- |
| `path` | string | `DeclaredInput::path`, the expanded canonical identity a frame is keyed by |
| `type` | `Real`, `Integer`, `Boolean`, `String`, `Enum` | `catalog_params::type_name`, the spelling `oce catalog` prints |
| `enumeration` | string or `null` | `catalog::enumeration_of`: an Enum input's class path, as `oce catalog` prints it |
| `min`, `max` | value or `null` | `DeclaredInput::min`, `max`: the inclusive effective domain `prepare_frame` holds a value to; `null` where absent |
| `unit`, `quantity`, `display_unit` | string or `null` | The signal's effective computation unit and quantity and the input's own display unit; `null` where unset or not a Real |

**An output** is `{ "path", "driver_path", "type", "enumeration", "unit", "quantity",
"display_unit" }`, one per `oce_api::DeclaredOutput` of `Topology::boundary_outputs`: the top
composite's declared outputs, each with its driving connector's path, the signal's effective
unit and quantity and the output's own display unit, including on direct wires.
The point inventory cannot give these: a declared boundary output's
IRI and the connector paths `Engine::point_list` is keyed by are disjoint by construction (CXF
ingest refuses a collision, `BoundaryOutputShadowsConnector`; the `output_alias_by_path` comment in
`crates/oce-api/src/io.rs`), so a join on the output's path would give `null` labels for every
elided root output. Outputs have no separate `min` or `max` fields. A directly connected output's
bounds can change the input's effective domain and thus the content ID. An undriven declared output is
absent, as it is from the topology; its `undriven-boundary-output` warning is in `load_warnings`.

**A parameter** is `{ "path", "type", "enumeration", "value", "min", "max" }`, from one row of
`ParamTable::iter()` (`crates/oce-api/src/params.rs`: path, value, `ParamAttrs`). `min` and `max`
are `ParamAttrs::min`, `max`: the static single-parameter bounds of the class's rules and of
the limits beside them (`oce_blocks::PARAM_LIMITS`), `null` where none; cross-parameter rules are not listed (`oce catalog`'s `range` already renders them per
class). It has no `unit` or `quantity`: `ParamAttrs` documents both as "`None` until
per-parameter attribute provenance is carried on `oce_model::ParamTable`", so the keys would always
be `null` (ruling 6). `ParamTable::iter` yields rows in entry order, and two rows can share a path
(a document can collide two parameter paths; GitHub #823 searches them): the rows are sorted by
path bytes with a stable sort, so rows with one path keep their entry order, and both are listed.

**A value** (`value`, `min`, `max`) is `{ "kind", "value" }`, `oce catalog`'s spelling of a
default: `kind` is `real`, `integer`, `boolean`, `string` or `member`,
the last with the member's name. A Real that is non-finite or negative zero is written as the
vector receipt writes it: the string `"0x"` and the 16 lowercase hex digits of its bits
([vectors note](vectors.md), "Values"), so no value is ever JSON `null`. `catalog::default_json`
is private and takes a `&CatalogDefault`, and `catalog::enumeration_of` is private, so the
implementing PR adds `value_json(&oce_api::Value) -> serde_json::Value` beside `default_json` in
`src/commands/catalog.rs`, with `default_json` and `value_json` sharing one spelling of each kind,
and makes `enumeration_of` `pub(super)` as `catalog_params::type_name` already is.

## Exit statuses

The `oce` rule: 0 yes, 1 no, 2 error (authoring note, "CLI"; README, "Exit codes").

| Exit | When | Stdout |
| --- | --- | --- |
| `0` | the document loads: a CXF document the engine accepts (load warnings included), or a text or wire file with no error finding whose emitted CXF loads (warning findings included, issue #879) | the report, with the load keys |
| `1` | a text or wire file with an error finding, either stage: `validate`'s answer to the same file | the report, with `findings` and `stages`, no load keys |
| `2` | the question cannot be answered: every refusal of steps 1 to 3, a parse refusal, `invalid-namespace`, a CXF document the engine refuses (`not-loadable`, with `at` `"input"` and the engine's `diagnostic_codes`, as `id`), `no-content-id`, or `report-too-large` (ruling 8) | the report, with `errors` |

## Rulings

Ruled on 2026-11-28, on GitHub #818. The owner ruled decisions 4 and 5 explicitly. The others were
put to the owner as accepted as the note recommends unless the owner objected, and none was
raised. Each ruling keeps what it rejected and its strongest alternative.

**1. Its own note, not an amendment to the authoring note.** *Accepted as recommended, 2026-11-28.*
The report is a keyed format with three tables, an exit table and a bound; the authoring note's
"CLI" amendments are one paragraph each and point to the note that holds the detail (`verify` to the
vectors note, `id` to the content-id note, `import` to the importer note). The implementing PR adds
that one dated paragraph. *Rejected:* a long amendment inside the authoring note, whose "CLI"
section is a command table; leaving the row undated, which decision 36 rules out.

**2. The input's form is `oce id`'s rule: `--from cxf|text|wire`, else `id::form_by_name`.**
*Accepted as recommended, 2026-11-28.* There are three implementations of the form rule today, with
two rules among them (issue #678): `id::form_by_name` (`src/commands/id.rs`), shared by `id`,
`diff`, and `emit -o` and `import -o` for an output's name; `verify_subject::form_of`
(`src/commands/verify_subject.rs`), the same rule written again under `--subject-form`; and
`input::form_of` (`src/input.rs`), which `emit`, `validate` and `fmt` use, with no CXF. `check`
calls `id::form_by_name` and reuses `IdForm` and the `--from` flag. That adds a caller, not a rule,
so #678 still has three copies to fold into one, and `check` moves with `id` when it lands.
*Rejected:* `--subject-form`, which is the `verify` subject's flag, named for a verb with two
inputs; `input::form_of`, under which a `.cxf.json` file is read as wire and refused, and a CXF
document, the form most worth checking, could not be named at all.

**3. One pipeline with `oce id`, so `content_id` is byte-equal to `oce id`'s.** *Accepted as
recommended, 2026-11-28.* `check` calls `id::document` and `id::load` (see "The verb" for the two
changes to `id.rs` that expose them without changing `oce id`'s output) and adds the collection
after the load. So for any arguments both take, `check` exits 0 exactly when `oce id` exits 0,
and its `content_id` is the line `oce id` prints without its line feed. The id leaves the instance
namespace out (`id.rs` module header; content-id note), so `--namespace` moves the paths in the
report and never the id. Without the flag the emitter's default namespace applies, which is what a
`verify` subject is emitted under (`EmitOptions::default()`, `src/commands/verify_subject.rs`), so
the default report shows the paths `verify` binds against. *Rejected:* a fourth copy of the
authored-to-CXF pipeline, which #678 exists to remove; dropping `--namespace` as `verify` does,
which would leave a caller who verifies `oce emit --namespace X` output unable to see that output's
paths. *(Amended 2026-11-28 after review: the first draft said `check` runs `id::document`
"unchanged", but that function is private and turns an authored file's error findings into
`not-loadable`, exit 2, which ruling 4 forbids for `check`.)*

**4. Exit 1 for an authored file's error findings, exit 2 for a CXF document the engine refuses.**
*Owner ruling, 2026-11-28.* The authoring note defines `check` as "`validate`, then the throwaway
load's report", so an authored file gets `validate`'s answer, findings and exit 1, and its report is
`validate`'s plus `form`. A CXF document has no validator in `oce` (`emit`, `validate` and `fmt`
refuse the form), and every verb that loads one calls its refusal exit 2: `id` and `diff`
(`not-loadable`) and a `verify` subject (`subject-load-failed`). *Strongest alternative:* exit 2 for both, as
`id` and a `verify` subject do (authoring note, "CLI": a stated exception "because the verb asks for
an id and such a file has none"). Its case: one exit rule with `id`, so a script that already reads
`oce id`'s status reads this one. Rejected because `check` asks a question with a "no": "does this
load, and what does it need?", and an author running it on a draft wants the findings as `validate`
gives them. *Also rejected:* an engine refusal of a CXF document as exit-1 findings, which would
need a CXF-to-finding mapping that no verb has.

**5. A CXF document's load warnings are listed, not refused.** *Owner ruling, 2026-11-28.*
`load_warnings` and `load_warnings_total`, the receipt's keys and cap, and exit 0, as `oce id` names
such a document and `verify` binds to it. An unused boundary input is the warning a binder most
needs: the facade leaves it out of `input_definitions()` and reports it as `unused-boundary-input`
instead (`crates/oce-api/src/frame.rs`, the doc of `input_definitions`). *Rejected:* warnings as
findings with exit 1, which would make `check` refuse what `id` names; a `--deny-warnings` flag,
which `verify` has and which can be added later without moving a byte of this report.

**6. Keys only where the facade has the fact.** *Accepted as recommended, 2026-11-28.* Inputs carry
`min` and `max`, the domain a frame is actually held to, and `unit`, `quantity` and `display_unit`
(§7.4.1.1, §12.7.2), all from `Topology::boundary_inputs`; outputs carry the labels and their
driver from `Topology::boundary_outputs`, and no bounds.
Parameters carry no `unit` or `quantity`, because `ParamAttrs` always holds `None` for both today.
When the facade carries them, the keys are added under `oce-report/1`, as issue #500 added keys to
`oce catalog`'s class without a schema bump. *Rejected:* parameter `unit` and `quantity` as
always-`null` keys, a promise the facade cannot keep; a change to `oce-api`, which #574 forbids.
*(Amended 2026-11-28 after review: the first draft read the labels from `Engine::point_list`,
joined by path. That join gives `null` labels for every elided root output, whose declared IRI is
never a point path, so both tables now come from the topology, which carries the labels the content
id encodes.)*

**7. `block_count` counts what the content id names.** *Accepted as recommended, 2026-11-28.*
`Topology::blocks`, the "authored elementary blocks, excluding reserved lowering blocks"
(`crates/oce-api/src/topology.rs`). `LoadReport::block_count` is `self.model.blocks.len()`
(`crates/oce-api/src/engine.rs`), which counts the reserved blocks a boundary pass-through lowers
to, so a pass-through would make the count disagree with the authored sequence. The implementing PR
pins the difference with a pass-through fixture. *Rejected:* `LoadReport::block_count` as it is.

**8. One byte bound on what one invocation prints: `report-too-large`, exit 2.** *Accepted as
recommended, 2026-11-28.* The report spells every parameter path, `<instance IRI>.<name>`, once per
row, and the facade holds a long IRI once however many rows share it (GitHub #812). A document can
spell a long IRI once under a `@context` prefix, so the report has the amplification the
host-responsibilities page records for a serialised `LoadedModel`: "no bound", about 100 GB at the
admission limits (issue #814). `check` reads fetched files, so it gets the bound `oce catalog` lacks
(#533): a named constant, `MAX_CHECK_REPORT_BYTES`, 32 MiB (four times `MAX_CXF_BYTES`).

**How it is enforced.** Today's facade spells a parameter's path to hand it over
(`ParamTable::iter` builds each `String`), so no accessor gives the lengths without the paths. The
bound is therefore enforced on the bytes as the report is built: each row is spelled and its JSON
length added to a running total before the next is read, and when the total passes the bound the
collection stops, everything built is dropped, and the report is written with no load keys and one
error, `report-too-large`, whose detail names the bound. Nothing reaches stdout before that
decision, since the report is written once, at the end. The most a refused run holds is the bound
plus one row, and one row is at most a path of one document's length (8 MiB) plus its values. The
rows are collected in entry order and sorted only once they are within the bound.

**It depends on GitHub #823.** `check` calls `topology()` once, for the two boundary tables and
`blocks.len()`. On today's `development` that call copies each long identity once per reference
before any bound can act (`docs/host-responsibilities.md`, issue #814), so its cost is the
amplification this bound exists to stop. GitHub #823 (open) makes the topology's strings shared
`Arc<str>`, so the call costs a pointer per reference; the `oce check` build waits for it to merge.

The largest sequence in the tree by document size is the G36 cooling-only controller (418,985
bytes, the work-budget note's figure). Its report size, and the margin under the bound, are to be
measured in the implementing PR. *Rejected:* a row cap, because a row's cost is its
path's length (the work-budget note, ruling 2, chose bytes over counts for the same reason); a
streaming writer, which bounds memory but not output, and which the sorted-key writer does not
support; deferring to #533, whose input is the tool's own arguments, not a fetched file.
*(Amended 2026-11-28 after review: the first draft said the bound is counted from the rows'
lengths before any path is spelled; no facade accessor gives those lengths, so it is enforced while
building, as above, and the build depends on GitHub #823.)*

**9. No `name` relative to the root.** *Accepted as recommended, 2026-11-28.* Paths are printed as
the facade gives them. A vector set and a point mapping name a port by a suffix, which
`oce_replay`'s name rule resolves (commissioning note, decision 27), so the full path is what a
binder resolves against. *Strongest alternative:* a `name` key, the path with the
`Topology::model_id` prefix and its `.` removed, `null` where the path does not start with it. Its
case: it is the string a Listing 12.2 mapping writes. Rejected for now because it is a new rule, and
`Topology::model_id` says the prefix is a convention the loader does not check. It can be added
later as a key.

## Test plan

In `TESTING.md`'s four pillars, all in `crates/leverage/oce-cli`:

1. **Edge cases.** Every refusal class through the binary (`tests/runs.rs` transcripts): stdin
   without `--from`, an unknown name, `--namespace` beside CXF, over-size input from metadata,
   binary junk, an authored file with a stage-1 and with a stage-2 finding (exit 1), a CXF document
   the engine refuses (exit 2, `diagnostic_codes`), a CXF document with warnings (exit 0,
   `load_warnings`), more than 64 warnings (the cap and the total), an Enum input, an elided root
   output with its declared unit (non-null, from the topology), an undriven declared output (absent,
   warned), two parameter rows with one path (both listed, in entry order), a non-finite and a
   negative-zero Real value (the `"0x"` spelling), a pass-through (ruling 7), a report at
   `MAX_CHECK_REPORT_BYTES` and one byte above it, built from a long IRI under a `@context` prefix,
   with nothing on stdout but the refusal report (ruling 8); an authored file with an error finding
   gives `oce id` the same report and exit 2 it gives today (the `id.rs` change).
2. **Golden tests.** One transcript per outcome class under `tests/fixtures/runs/`, and the report
   of each of the six authored sequences `tests/id_files.rs` lists (`EMITTED`), compared byte for
   byte. `tests/report_shape.rs` holds every `check` report to the tables above.
3. **Oracle cross-checks.** Over the tracked authored fixtures, extending
   `emit_and_id_agree_over_every_tracked_authored_fixture` (`tests/id_files.rs`): `check` and `id`
   agree on the exit, and `check`'s `content_id` equals `id`'s output byte for byte. For every
   in-repo CXF rule, each key equals the facade accessor it is read from in a fresh engine
   (`topology`, `input_definitions`, `params`, `content_id`); the `inputs` table's paths, types and
   bounds equal `input_definitions()`'s, and an elided root output carries the effective
   quantity and unit and its own display unit.
4. **Determinism.** Two runs, stdin and a file, and two `--namespace` values give identical bytes
   apart from paths; the arrays' order is the facade's lexical order or the stated sort, pinned by
   a fixture whose authored order is reversed.

No golden outside `crates/leverage/oce-cli` moves. The CLI's codes list and `oce vocab` gain
`report-too-large`; every other code is one `oce` already has.

## Out of scope

- Binding: whether a vector set or a spec binds to the sequence (`oce verify`).
- The connection graph, internal connectors, state layout and the schedule.
- Parameter `unit` and `quantity`, and structural or settable flags per row: a facade change
  (ruling 6).
- Unifying the form rule and the pipeline (#678). `check` reuses `id`'s and moves with it.
- `oce catalog`'s own output bound (#533).
- Making `Engine::params` hand over path lengths without spelling them: a facade change; ruling 8
  enforces the bound while building instead.
