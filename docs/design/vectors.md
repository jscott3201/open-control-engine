# Vectors, the verify replayer and receipts

**Design note, written before any `oce-verify` code (M3 items 4 and 5, tracking issue #456; issue
#508).** It fixes the vector format, how a vector set is bound to a loaded sequence and replayed
through [`oce-replay`](replay.md), the vector receipt under the header it shares with the
[commissioning verifier](commissioning.md), mutant mode, the `oce verify` verb and the fixtures.
Every decision below was made while drafting, checked by an independent review and ruled on by
the owner on 2026-11-09 (see [Review rulings](#review-rulings)); the note is amended to match.
Decisions 1 to 19 answer the format half of the issue's outline in its order, decisions 20 to 37
the replayer half (outline item *n* is decision 19 + *n*). Nothing here is built. *(2026-11-09:
part 1 of 4, the format, landed in GitHub #541. 2026-11-10: part 2 of 4, binding, the run and the
receipt, landed in GitHub #558. 2026-11-11: part 3 of 4, mutant mode, landed in GitHub #565, and
the work budgets of the [work-budget note](vector-work-budget.md) (#561) in GitHub #570. Part 4 of
4, the `oce verify` verb and the in-repo replay gate, landed in GitHub #573; see
[Part 4's readings](#part-4s-readings). 2026-11-20, issue #656: decisions 38 to 50 add the
`within`, `of` and `when` keys of a window, the set-level `envelope` and the tolerance receipt.
The owner ruled on four of them, 38, 41, 49 and 50; the other nine stand as written; see
[Tolerance windows](#tolerance-windows). The build is #684. 2026-11-21: it landed in
GitHub #741; see [The tolerance build's readings](#the-tolerance-builds-readings). 2026-12-25,
issue #1279: every scenario also runs in Checked execution, the mode a host runs; see
[Both execution modes](#both-execution-modes).)*

**The version rule, in one sentence.** The format is `oce/vectors/v1` and stays `v1` until 1.0.0: a
change is made in place, in the PR that rewrites every in-repo fixture and golden, and nothing
reads an older shape (owner ruling, 2026-11-09; #456, #509).

## What this is, and is not

`oce-verify` is a leverage crate (`crates/leverage/oce-verify`) above the facade. Among `oce-*`
packages it depends on `oce-api` and `oce-replay` only, as the commissioning note states. This note
covers its **exact mode over vectors**: a vector set is a strict-JSON file of scenarios (inputs
over a clock, expectations over windows) checked against one loaded sequence, the **subject**.
*(2026-11-20: and the tolerance windows of a vector set, decisions 38 to 50.)*

- It **never changes the engine**. Parameters are set only through the facade's halt,
  `set_param`, resume path. The one facade addition M3 makes for it is #460's read-only
  `FrameSlots::output_types()`, a core PR of its own.
- It **opens no file and runs no clock**. The library takes bytes; the CLI resolves paths.
- A receipt is **evidence, not a gate**: it never decides whether a sequence may load or run
  (#456, "Notes for issue bodies").
- **Not here:** the registry index and `oce fetch` (#515), the release-gate replay of the library's
  corpus (#516), the library re-stamp and "ids agree", all milestone M3b; the envelope arithmetic
  (#655), commissioning (tracking item 7) and file-backed series (#685); the conversion of the
  library's corpus, which the library does once in its own repository
  (jscott3201/open-control-library#105; its bundle contract, #106 there, cites this note and does
  not restate it).

## What exists today, checked against the tree

**The old shape.** `crates/oce-api/tests/fixtures/library_rules/AHU-0016/vectors.json` and
`AHU-0004/vectors.json` carry `"schema": "cxf-library/vectors/v1"`: 2 files, 16 scenarios (7 and
9), 21 expectation windows (8 and 13), 8 step-list inputs, every `equals` a Boolean. Their one
reader is test-local, in `crates/oce-api/tests/library_rule_state_continuation.rs`.

**The library's corpus**, counted read-only on a fresh clone at commit `124427b` (the issue's own
counts came from a stale clone): 139 `vectors.json` files; 1,781 scenarios (1,760 fault, 21
routine); 4,563 expectation windows (4,463 and 100); 915 step-list inputs (906 and 9) holding
9,182 steps. No file writes a `tolerance` key. 45 windows carry a non-Boolean `equals`, all in one
routine (`airflow-setpoint`); no fault vector has one. Every step list starts at `t = 0`; 33 step
times are off the clock's grid, all in fault vectors; 5 are after the horizon (`HP-0002` and
`HW-0001`). No window ends after the horizon and none is empty of ticks. The largest file is 184
KB, with at most 28 scenarios, 12 expectations per scenario and 241 steps per list. By the
orchestrator's static check, not repeated here, every scenario supplies every boundary input of
its graph and names no other, so a complete frame can be built for all of them.

**The library's documents.** They use `urn:cxf-library:<id>#` as instance namespace and class
base, a root `@type` of `S231:Block` and untyped parameter nodes. 92 of the 137 rule documents
carry a retired root name (`ahu_fc_050` for AHU-0016), and so do the two copies vendored here. The
sequence name is inside the canonical content id, so those ids change when the library renames
them; #517 tracks re-vendoring the two rules after it converts them. The two routine graphs use
`S231:hasInstance`, which the importer refuses, and the library hand-writes those.

**`oce-replay` as built** (GitHub #462). `StepSource` rows are the union of step times and any
declared instants; `TimeBase::Grid { t0, step }` ticks at `t0 + k * step` and stops once a tick
passes the last source row; `Trace::check_coverage` counts executed rows only; a `DiagnosticRow` is
`frame`, `block` (class), `block_index`, `code`, `instance_path` (optional authored IRI),
`message`, `time`, `level`; an engine refusal is the closed `EngineRefusal` class.

**Warning identity at the time of this design.** The original `oce_api::AssertEvent` contained `block`, `message`, `t` and `level`
(`crates/oce-api/src/observations.rs`), and `AssertLevel` has one variant, `Warning`. Its rustdoc
calls `block` the "Producer-supplied diagnostic source, currently class-level rather than instance
identity": the class path (`CDL.Utilities.Assert`, `CDL.Reals.MovingAverage`), never the instance
that warned.
`message` is free text, the authored `message` parameter for `CDL.Utilities.Assert` and an
engine-written sentence otherwise. At that point only load-time diagnostics carried a code.
The [runtime warning contract](runtime-warnings.md) adds a cause and executable-local index
to emitted events, and the historical trace also retains the optional authored path. Vectors use that cause and can select an authored path when the host resolved it.

**The CLI** (GitHub #491). `Exit` is `Yes` 0, `No` 1, `Error` 2. Stdout carries one document, the
command's product or the `oce-report/1` report, and `Outcome::document` is built only with
`Exit::Yes`. `codes.rs` already spells the strict-JSON refusals (`duplicate-key`, `unknown-key`,
`non-finite-number` and the rest).

**The sketch.** The owner's Milestone Work Plan, kept out of the tree, carries an earlier sketch
of a "vector format v2". No clone has it; "the sketch" below means that draft as issue #508
describes it, and this note replaces it.

Where this contradicts the issue's outline, the code wins:
[Where the tree overrules the outline](#where-the-tree-overrules-the-outline) lists each case.

## The vector format

Strict JSON, one object, closed at every level. The worked file below shows every field of the
first cut. It is a shape built around the AHU-0016 rule, not a fixture: that rule has no `Assert`
block and no Real output, so the `diagnostic` line and the tolerance window show the form only.
*(2026-11-21, as landed in GitHub #741: the example gains the set's `envelope`, a tolerance
window and a `when`; `tests/fixtures/note/worked_example.json` is copied from it again.)*

```json
{
  "schema": "oce/vectors/v1",
  "envelope": "funnel",
  "clock": { "step_s": 60, "horizon_s": 1800 },
  "params": {},
  "mutants": [
    { "path": "mutants/threshold_inclusive.cxf.json",
      "description": "Both thresholds read >= 5 instead of > 5." }
  ],
  "scenarios": [
    {
      "name": "transient_overlap",
      "description": "Overlap shorter than the delay never alarms.",
      "inputs": {
        "htg_vlv_cmd": 20.0,
        "clg_vlv_cmd": [ { "t": 0, "value": 30.0 }, { "t": 600, "value": 0.0 } ]
      },
      "expect": [
        { "output": "yFault", "from_s": 0, "to_s": 1800, "equals": false }
      ]
    },
    {
      "name": "short_delay",
      "params": { "persist.delayTime": 300.0 },
      "inputs": { "htg_vlv_cmd": 20.0, "clg_vlv_cmd": 30.0 },
      "expect": [
        { "output": "yFault", "from_s": 0, "to_s": 240, "equals": false },
        { "output": "yFault", "from_s": 360, "to_s": 1800, "equals": true },
        { "diagnostic": { "block": "CDL.Utilities.Assert", "code": "assert-condition-false",
                          "instance_path": "urn:example#top.valveAssert", "message": "Both valves open." },
          "at_s": 360 }
      ]
    },
    {
      "name": "valve_follows_command",
      "inputs": {
        "htg_vlv_cmd": [ { "t": 0, "value": 0.0 }, { "t": 300, "value": 20.0 } ],
        "clg_vlv_cmd": 0.0
      },
      "expect": [
        { "output": "yFault", "from_s": 0, "to_s": 1800, "equals": false },
        { "output": "htg_vlv_pos", "from_s": 300, "to_s": 1800,
          "within": { "atoly": 0.5, "atolx": 60 },
          "of": [ { "t": 300, "value": 0.0 }, { "t": 360, "value": 20.0 } ],
          "when": [ "htg_enabled" ] }
      ]
    }
  ]
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `schema` | yes | exactly `oce/vectors/v1`; anything else is `unknown-schema` |
| `clock.step_s`, `clock.horizon_s` | yes | the set's grid: ticks `k * step_s` for `k = 0..=N`, where `N * step_s == horizon_s` |
| `params` | no | parameter path → value, applied to every scenario before its first frame |
| `mutants[]` | no | `path` (relative to this file) and an optional `description`; the key is added in place by part 3 and is `unknown-key` before it |
| `scenarios[]` | yes | `name` (not empty, unique in the set), optional `description`, optional `params`, `inputs`, `expect` |
| `inputs` | yes | input name → a constant, or a step list `[{ "t", "value" }]` starting at `t = 0` |
| `expect[]` | yes | either a window (`output`, `from_s`, `to_s`, `equals`) or an instant (`diagnostic`, `at_s`) |
| `envelope` | no | at set level, `funnel` or `aligned-grid`: the envelope every `within` window of the set is compared under; `funnel` when absent *(added 2026-11-20; this row and the three below are built by #684, and each key is `unknown-key` before it; as landed in GitHub #741)* |
| `within`, `of` (window) | together, in place of `equals` | the six tolerance names, and the expected signal over the window: a number, or a step list `[{ "t", "value" }]` from the window's `from_s` |
| `when` (window) | no | 1 to 16 names of Boolean inputs or outputs; the window's instants count only where every one is true |

**Clock.** `step_s` is finite and positive, `horizon_s` finite and not negative. A time `x` is
**on the cadence** when an integer `k >= 0` exists with `(k as f64) * step_s == x` under IEEE-754
double multiplication. `k` is found by rounding `x / step_s` to the nearest integer `q` and
testing `q - 1`, `q` and `q + 1`; inside the tick bound at most one of them can hold. A quotient
is never floored: `floor(4.3 / 0.1)` is 42, while `43 * 0.1 == 4.3` exactly. `horizon_s` must be
on the cadence and its `k` is `N`; tick `k` is `(k as f64) * step_s` for `k = 0..=N`, by multiply.
`N + 1` may not exceed 16,777,216 ticks, and a quotient past that bound is refused before any
candidate is tested. *(Amended 2026-11-10, with GitHub #541:)* a time is a binary64, so in every
time position (`step_s`, `horizon_s`, a step's `t`, `from_s`, `to_s`, `at_s`) an integer token
must lie within ±2^53, the range in which every integer is a binary64 exactly; one beyond it is
`integer-out-of-range` at load, so an integer token never names a time other than the one it
spells. A larger time is written as a real (`1e16`), which rounds to the nearest binary64 as
every real does.

**Inputs.** A constant is a one-step list at `t = 0`. In a step list, `t` is finite, strictly
increasing, starts at exactly `0` and never exceeds `horizon_s`; a step time need not be a tick,
and takes effect at the first tick at or after it (zero-order hold). Every engine input has
exactly one entry.

**Names.** *(Amended 2026-11-10, with GitHub #541:)* no name is empty: an empty scenario name,
input name, parameter path, output name or `diagnostic.block` is `empty-name` at load.
`diagnostic.instance_path` may be omitted; if present, it must be nonempty (`empty-name`).
A `description` and a diagnostic `message` may be empty.

**Windows.** `0 <= from_s <= to_s <= horizon_s`, inclusive at both ends. Tick `k` is in the window
when `from_s <= k * step_s <= to_s`, compared on the tick's value. Every tick in the window is
checked, and a window that contains no tick is refused.

**Diagnostic at an instant.** `at_s` must be on the cadence, by the rule above, and not after the
horizon. Require the producer class (`block`) and stable cause (`code`); an absent code is
`missing-key` and an unrecognized spelling is `unknown-warning-code`. Optional `instance_path`
and `message` match byte for byte. An unresolved IRI cannot satisfy a path selector, and
`block_index` is never an input selector. Pair one to one as in reading 7 below.

**Tolerance windows.** *(Added 2026-11-20, decisions 38 to 46; the build is #684, and until it
lands `envelope`, `within`, `of` and `when` are `unknown-key`. As landed in GitHub #741, with
the readings of [The tolerance build's readings](#the-tolerance-builds-readings): a boolean
anywhere in `of` is `wrong-type`, and an integer token past ±2^53 in a tolerance or an `of` value
is `integer-out-of-range`, as in a time.)* A window carries exactly one of
`equals` or the pair `within` and `of`; `when` goes with either. An instant expectation takes
none of the three. A scenario that uses them:

```json
{
  "name": "airflow_tracks_setpoint",
  "inputs": { "occupied": [ { "t": 0, "value": false }, { "t": 300, "value": true } ],
              "VDis_flow_set": 0.25 },
  "expect": [
    { "output": "yDam", "from_s": 0, "to_s": 240, "equals": 0.0 },
    { "output": "VDis_flow", "from_s": 300, "to_s": 1800,
      "within": { "atoly": 0.005, "atolx": 60 },
      "of": [ { "t": 300, "value": 0.0 }, { "t": 600, "value": 0.25 } ],
      "when": [ "occupied" ] }
  ]
}
```

- **`within`** is a closed object of the six tolerance names `atolx`, `atoly`, `ltolx`, `ltoly`,
  `rtolx`, `rtoly`: each optional, at least one present, each finite and not negative. An absent
  name is zero. `ltolx` is at most 1: above it funnel's loop removal has no defined result (the
  port's `loop-removal-undefined`), and a half-width larger than the time itself means nothing
  on a clock that starts at zero, so the file is refused at load under either envelope.
- **`of`** is the expected signal over the window. A number is that value at every tick of the
  window. In a step list, `t` is finite and strictly increasing, the first `t` equals `from_s`
  exactly, and none is after `to_s`; a step time need not be a tick, and a step takes effect at
  the first tick at or after it, as an input's does. Values are typed as an `equals` literal is
  (decision 7): the output is a Real, so each is a number.
- **The two series.** Both are sampled at the window's ticks and nowhere else. The **reference**
  is `of`, by zero-order hold; the **test** is the engine's output at each tick. Their `x`
  values are the tick times in seconds, so the envelope's endpoint precondition holds by
  construction, and a window of one tick is two one-point series. The envelope is built around
  the reference with the window's tolerances, by the arithmetic of the
  [commissioning note](commissioning.md#envelope) unmodified. Under either envelope an instant's
  exceedance is the error at that tick against the two bound curves,
  `max(0, y - y_up) - min(0, y - y_low)`: exactly zero passes the instant, anything above fails
  it. A vector's instants are its ticks, so the check `oce-conformance`'s `compare` also makes
  at the bounds' breakpoints between samples is no part of a vector verdict.
- **Self-enclosure.** Before a window is judged, its reference is compared against itself under
  the set's envelope, using the reference as both series on each eligible span.
  A result with any error above zero, or a bound past 2^1000 in
  magnitude, refuses the window as `compare-refused`, with the cause
  `reference-outside-envelope` or `non-finite-envelope`; so does a `CompareError` from that
  call, with its code. Each is an error with no receipt (exit 2), and none depends on the
  values of the output the window judges; with a `when`, the mask's signals decide which
  instants are eligible. So in every window that is judged, an output equal to `of` passes, whatever
  the tolerances. `aligned-grid` encloses its reference by construction. `funnel` does on a
  tick grid too, with one measured exception (decision 41): no `y` tolerance, an `x` tolerance
  of a whole number of ticks, and a step of about a million or more. An author who meets
  `reference-outside-envelope` gives the window any `y` tolerance above the rounding, or an `x`
  tolerance that is not a multiple of the step, or names `aligned-grid`.
- **The judgement** is a second call of the envelope, with the engine's output as the test. An
  instant's exceedance is the error the envelope reports at that tick; under `aligned-grid` the
  errors it also reports at breakpoints between ticks are not read.
- **An out-of-range output.** An output at an unmasked tick of a `within` window that is a NaN,
  an infinity, or above 2^1000 in magnitude fails that instant with the exceedance positive
  infinity. Its value does not enter the envelope: the test series carries the reference's
  value there, so every other tick is judged as it would be had that tick passed (decision 45).
  With the bounds and every test value inside 2^1000, each error is a difference of two such
  numbers and is finite, so no output can turn a run into an error.
- **`when`** is a list of 1 to 16 names. Each resolves by the one name rule (decision 6) against
  the inputs and outputs together and must be a Boolean port. At a tick the mask is the AND of
  the signals' values in that frame: an output's value, or the value submitted for an input.
  Where the mask is false the instant is **masked**: for an `equals` window it is skipped; for a
  `within` window it splits the geometry and contributes to neither range (decision 46).
  A masked instant is counted in
  `masked`, never in `checked` or `passed`.
- **`envelope`**, at set level, names the one envelope every `within` window of the set is
  compared under: `funnel` when absent, or `aligned-grid`. A set with the key and no `within`
  window loads, and its receipt says `exact`.

**Bounds.** Fixed by the strict profile: nesting 8, strings 4,096 bytes, lists 65,536 entries
(which bounds a step list). Set by `VerifyLimits`, each lowerable and never raisable: 4 MiB per
file, 16,777,216 ticks, 4,096 scenarios, 4,096 expectations per scenario, 256 parameters per map,
256 mutants. Each is a typed error at its boundary, at load. *(Added 2026-11-20:)* 16 names per
`when` (`max_when_signals`), and `compare`, the funnel port's `CompareLimits`: 1,048,576 points
for `funnel`, 32,768 for `aligned-grid`, and 2^28 units of loop-removal work. *(As ruled by the owner
on 2026-11-21 and landed in GitHub #741:)* and `max_total_aligned_grid_work`, 2^32 units of
`aligned-grid` work, each unit one tick squared of one window on one document (decision 48).

**Canonical form.** `to_canonical_json` sorts keys by their UTF-8 bytes at every depth and writes
two-space indentation, LF, one final line feed, and ASCII only: any other character is `\u` and
four lowercase hex digits, astral characters as surrogate pairs, as `oce-author`'s writer does.
The loaded set remembers whether each number was an integer token or a real.

- An integer token is written as a decimal integer. `-0` is the integer zero and is written `0`.
- A real is written with the shortest digits that read back to the same bits: in plain decimal
  with at least one fractional digit when it is zero or `1e-4 <= |x| < 1e16`, otherwise as
  `d[.ddd]e[-]N` with a lowercase `e`, no `+` and no leading zero in the exponent. `-0.0` is
  written `-0.0`. *(Amended 2026-11-10:)* "shortest" alone does not pick one string: `3e-324`
  through `7e-324` all read back to the smallest subnormal. Of the shortest strings that read
  back, the writer takes the one closest to the exact binary value, here `5e-324` (the value is
  4.94…e-324), and likewise `1e-323` and `1.5e-323` for the next two subnormals. So: `0.1`, `60.0`, `0.0001` (the lower threshold) and `9.999999999999999e-5`
  (the binary64 just below it), `9999999999999998.0` (the binary64 just below the upper
  threshold) and `1e16`, `1.2345678901234568e17`, `5e-324` (the smallest subnormal) and
  `1.7976931348623157e308`. The rule is normative as written: it was confirmed against the
  implementation in the format PR (part 1 of 4, GitHub #541), where the layout is decided by
  `oce-verify`'s own code from the decimal exponent of the shortest digits (plain decimal for an
  exponent from -4 to 15), so no formatter's threshold decides a hashed byte. Goldens derived
  outside the crate pin the bytes at both thresholds, at `-0`, `-0.0` and a subnormal, and a test
  compares the result with Rust's `{:?}` for an `f64`, which follows the same rule, so a
  toolchain change cannot move the spelling unseen.

*(Added 2026-11-20:)* `within` writes the names the file wrote, sorted; an absent name stays
absent, and so does an absent `envelope`. `of` and `when` keep their order.

`spec_id` is `spec:fnv1a128:<32 hex>` over those bytes. A file need not be canonical to load.

## Binding and running

The [document reuse note](vector-document-reuse.md) specifies how to preserve this isolation
with run seeds (issue #569, ruled 2026-12-12).

Binding happens once per set, against the engine loaded from the subject bytes, before any
scenario runs. Any failure is an error (exit 2, no receipt), never a failed scenario.

1. **Load.** `Engine::load_cxf(subject)`, then `Engine::frame_slots()`. A refusal is
   `subject-load-failed` carrying the engine's `DiagCode` spellings. Load warnings do not refuse:
   their codes are listed in the body under `load_warnings` (`oce validate` is where a warning is
   an error finding, all but `stage-zero-hold`, which is a warning finding there; issue #879).
2. **Names.** Input names resolve against `Engine::input_definitions()` by the replay rule: the
   exact canonical path, or a suffix matching exactly one path at a `.` boundary. Output names
   resolve the same way against `FrameSlots::outputs()`, and parameter paths against
   `Engine::params()`.
3. **Values.** Each JSON value is typed by the declared type of what it lands on (decision 7): an
   input by `InputDefinition::value_type`, a parameter by its declared type, an `equals` literal by
   `FrameSlots::output_types()`. That last accessor is #460; today `outputs()` is paths only and a
   type exists only after the first accepted frame, which is why #460 moves into M3. *(2026-11-09:
   the accessor landed in GitHub #525. Added 2026-11-20:)* an `of` value is typed as an `equals`
   literal is, `within` on a Boolean or Integer output is `tolerance-on-discrete-output`, and
   each `when` name must resolve to one Boolean input or output.
4. **Budgets.** *(Amended 2026-11-11, the [work-budget note](vector-work-budget.md), GitHub
   #570.)* Four products must fit their `VerifyLimits` fields, checked in this order: frames
   `(N + 1) * scenarios * (2 + mutants)` (`max_total_frames`; *amended 2026-12-25, issue #1279:*
   the subject counts once per execution mode, here and in the two byte budgets), compared instants
   (`max_total_instants`), equivalent fresh-load bytes (`max_total_load_bytes`) and byte-frames
   (`max_total_frame_bytes`). They are arithmetic on steps 1 to 3, so they come before every load
   but the subject's first, and before the parameter trial. *(Added 2026-11-20, decision 48:)*
   straight after the instant budget, a `within` window with more ticks than `CompareLimits`
   allows for the set's envelope is `too-many-points`. *(Added 2026-12-25, issue #1279:)* then the
   subject is loaded a second time, in Checked execution; a subject that only Checked refuses is
   `subject-load-failed`, and its detail names the mode.
5. **Parameters.** Each scenario's effective edits are resolved and ordered (decision 14).
   *(Amended 2026-11-10, owner ruling with GitHub #558:)* and tried, on a fresh engine,
   as decision 14 says, so `param-refused` is found here, before any frame of any
   scenario runs (reading 8). *(Amended 2026-11-11, work-budget ruling 7:)* each distinct effective
   edit list is tried once, in the order of the first scenario that has it, and a refusal names
   that scenario. *(Amended 2026-12-25, issue #1279:)* once in each execution mode. An edit that
   Reference admits and Checked cannot resume with is `replay-failed` with the cause
   `engine-setup`.
6. **Mutants.** Every listed mutant is loaded and validated ([Mutant mode](#mutant-mode)).

Each scenario then runs on a **fresh engine**: start from the pristine
[run seed](vector-document-reuse.md#binding-isolation-and-retention), apply its parameter edits, then one
`Replay` over a `StepSource` built with
`StepSource::with_instants(map, steps, vec![horizon_s], limits)` and
`ReplayOptions::new(TimeBase::Grid { t0: 0.0, step: step_s })`. The replay defaults stand:
`MissingPolicy::Refuse`, `OnRefusal::Stop`, `DuplicateTime::Refuse`,
`NonFiniteInputPolicy::Refuse`, outputs only in the trace. The `horizon_s` instant is what makes
the grid run to the horizon when no input changes late; the step-time bound above is what stops it
running past. *(Added 2026-11-20, decision 46:)* a scenario with a `when` that names an input
also sets `TraceOptions::inputs`, so its trace retains the inputs.

**After a scenario's run, in this order:**

1. `Progress::Stopped` with an `EngineRefusal::Run` cause is the error `run-refused` (exit 2).
2. `Progress::Stopped` with any other cause makes the scenario `fail`, with one `frame-refused`
   failure at the refused tick. Instants before that tick are compared and counted; instants at
   and after it are not counted. **Coverage is not checked for this scenario**: under
   `OnRefusal::Stop` the trace ends at the refused row, so `Trace::check_coverage` would turn
   every later window into an error when the verdict is a failure.
3. Otherwise every tick executed. `Trace::check_coverage` is run over the windows; load already
   proved each contains a tick, so a miss here is the error `window-uncovered`.
4. Every tick in every window, and every diagnostic instant, is compared. *(Added 2026-11-20:)*
   a `within` window is compared under the set's envelope, after masked ticks are excluded
   and its reference is checked against its own bounds; a reference outside them, or a
   `CompareError`, is the error `compare-refused` (decision 48).

Then the scenario runs once more, in Checked execution.

## Both execution modes

*(Added 2026-12-25, issue #1279. Decision (owner, 2026-12-20): verification replays every vector in
both modes, and a Checked refusal fails the vector unless the vector says that it expects one.)*

Reference execution keeps a NaN or an infinity and goes on, as CDL's equations do. Checked
execution, the default of `Engine::new()` and so what a host runs, refuses a frame at the first
non-finite value that a block takes in, emits or uses
([what each mode does](../host-responsibilities.md#refuse-non-finite-real-inputs)). A rule that divides by zero
and then compares the quotient gives a right output in Reference and stops a host. So each scenario
runs twice on the same inputs, parameter edits and grid. The first run, in Reference, is compared
with the expectations. The second, in Checked, says whether a host accepts the frames. The run goes
on to the next scenario whatever either one said.

**What a pass means.** Both modes accepted every frame of every scenario, and every instant
checked in the Reference run passed.

**A refusal is a verdict.** The scenario is `fail`, the receipt's `checked.refusal` names the tick,
the block and the site, and the exit is 1. `reference_status` beside it is the verdict of the
comparison alone, so a wrong result and a frame that a host refuses are never confused. Checked
stops at its first refusal, as Reference does under `OnRefusal::Stop`, so a scenario reports one:
what a later frame would do depends on what the host does with the refused one.

**A Switch after a Divide guards nothing.** Every value that a block emits counts, even on the input
that a later `CDL.Reals.Switch` does not select
([what counts as live](internal-nonfinite.md#options-and-recommendation)). A rule that divides by
zero and selects another value still stops a host, so the divisor has to be guarded before the
`Divide`. Only a value that stays inside one block, and that the block does not use, is spared.

**A mask hides nothing from Checked.** A `when` excludes a tick from the comparison. The frame
still runs, so a NaN at a masked tick fails no window and still fails the scenario.

**No vector can expect a refusal.** The format has no way to say that a frame is refused, and gains
none here: no rule in this repository or in the library needs one, and a rule that a host refuses is
a rule to mend. The exception the decision allows is therefore empty today. A vector that must
expect one is a change to `oce/vectors/v1`.

**A difference is a fault of the engine.** On every frame both modes accept they must agree on the
time, on every output bit and on every warning. The engine's own suites hold it to that over its
catalog and corpora
(`crates/oce-api/tests/support/catalog_modes.rs`, `crates/oce-graph/src/tests/numeric_corpus.rs`).
A run looks again at the subject in hand, since both traces are there and the pass costs little. A
difference is `replay-failed` with the cause `execution-modes-differ`: exit 2 and no receipt,
because a verdict on the rule would rest on an engine that contradicts itself.

**Mutants run in Reference alone.** A score says whether the expectations notice a defect, and that
is a comparison. A mutant that Checked would refuse, and whose outputs pass every expectation, is
`survived`, as before: counting the refusal would turn a gap in the vectors into a catch. A subject
that Checked refuses does not pass, so its mutants are `not_run`.

**What a run keeps in memory** is one more engine seed for the subject, and both traces of the
scenario at hand. The two share one replay's `max_trace_bytes`: Checked gets what the Reference
trace left.

**The receipt cannot claim a mode that did not run.** `execution_modes` is read off the traces, each
of which records the mode of the engine that made it, and holds the modes that every scenario ran
in. A Checked record is made only from a trace of that mode. A run whose second engine is not in
Checked execution is `replay-failed` with `engine-setup`.

## The receipt

The header is shared by both kinds of receipt, and the table below is its one definition: the
[commissioning note](commissioning.md#report-and-receipt) points here and adds no field. The
tables are normative; the examples after
them show shape, not a prediction: no engine was run for this note, ids are elided, and keys are
in reading order where the canonical bytes sort them. `to_canonical_json` on a receipt follows the
vector file's rules. Arrays keep the order each row states.

**Header.** Every field is always present.

| Field | Type | Content |
| --- | --- | --- |
| `schema` | string | `oce/receipt/v1` |
| `kind` | string | `vectors`, or `commissioning` for a commissioning receipt |
| `content_id` | string | the `oce:canon1:` id of the subject, or of a commissioning reference's CXF, as loaded, before any parameter edit |
| `engine_version` | string | the engine version, `major.minor.patch`, as every blob and state snapshot of the same build records it (decision 33) *(amended 2026-11-12, owner ruling with issue #593; it was the facade's Cargo version)* |
| `spec_id` | string | `spec:fnv1a128:<32 hex>` of the vector set, or of the commissioning spec |
| `execution_modes` | array of string | the execution modes that the subject ran every scenario in, `reference` first (the mutants run in Reference alone): `["reference", "checked"]` for a set with a scenario, `[]` for a set with none, `["reference"]` for a commissioning receipt, whose run is Reference alone *(added 2026-12-25, issue #1279)* |
| `comparison` | object | `{ "mode": "exact" }`, the envelope fields absent, when no window of the set uses `within`; else `{ "mode": "tolerance", "envelope", "envelope_version" }`, with `funnel` and `funnel@a12fa96` or `aligned-grid` and `aligned-grid@1`. A commissioning receipt always has the `tolerance` form *(amended 2026-11-20, decision 42)* |
| `passed` | boolean | `body.status == "pass"` |
| `receipt_id` | string | `receipt:fnv1a128:<32 hex>` over the canonical receipt with `timings` and `receipt_id` removed |
| `timings` | object | `load_ms`, `run_ms`, `compare_ms`: integers, zero unless the caller measured |
| `body` | object | by `kind`: the vector body below, or the commissioning note's body |

*(As landed, GitHub #744, issues #662 and #663:)* the receipt has two kinds now:
`ReceiptKind::Commissioning` and `ReceiptBody::Commissioning` carry the commissioning note's
body, on the header #741 gave the `tolerance` form (`Comparison::tolerance`). No vector receipt
byte moved.

**Body.**

| Field | Type | Present | Content, order and bound |
| --- | --- | --- | --- |
| `status` | string | always | `pass`, `fail` or `no_data` (decision 26) |
| `clock` | object | always | `step_s`, `horizon_s`, as the set writes them |
| `load_warnings` | array of string | always | `DiagCode` spellings in load order, at most 64 |
| `load_warnings_total` | integer | always | the count before the cap |
| `funnel_reference` | string | when `comparison.mode` is `tolerance` | always `expectation`: the envelope of a `within` window is built around `of`. A commissioning receipt records the role per output instead, as `engine` or `trend`, because there the spec chooses it *(added 2026-11-20, decision 38)* |
| `totals.scenarios` | object | always | `total`, `pass`, `fail`, `no_data` |
| `totals.frames` | object | always | `executed`, `substituted`, `refused` of the Reference runs, summed over scenarios |
| `totals.checked_frames` | object | always | the same three of the Checked runs *(added 2026-12-25, issue #1279)* |
| `totals.instants` | object | always | `checked`, `passed`, `failed`, `masked`, summed over scenarios |
| `totals.failures`, `totals.warnings` | integer | always | the sums of `failures_total` and `warnings_total` |
| `scenarios` | array | always | one object per scenario, in file order, at most 4,096 |
| `mutants` | object | when the set lists a mutant | below |

**Scenario.**

| Field | Type | Present | Content, order and bound |
| --- | --- | --- | --- |
| `name` | string | always | as written |
| `status` | string | always | `fail` when `checked.refusal` is present, else `reference_status` *(amended 2026-12-25, issue #1279)* |
| `reference_status` | string | always | the verdict of the Reference run and its comparison: `fail` when a frame was refused or `instants.failed > 0`; else `no_data` when `instants.checked == 0`; else `pass` *(this was `status` before 2026-12-25)* |
| `checked` | object | always | the Checked run, below |
| `params` | array | always | the effective edits as `{ "path", "value" }`, `path` the canonical parameter path, sorted by path bytes; `[]` when there are none; at most 256 |
| `content_id` | string | when `params` is not empty | `Engine::content_id` after the edits: the id of what ran |
| `frames` | object | always | `executed`, `substituted`, `refused` of the Reference run |
| `expectations` | integer | always | the number of `expect` entries |
| `instants` | object | always | `checked`, `passed`, `failed`, `masked`; `checked == passed + failed` |
| `failures` | array | always | by tick, then by expectation index; at most 16 (`MAX_RECORDED_FAILURES`, pinned: *amended 2026-12-01, owner ruling of 2026-11-28, issue #563*); when a frame was refused, the last slot is kept for its `frame-refused` record *(amended 2026-11-10, owner ruling with GitHub #558)* |
| `failures_total` | integer | always | the count before the cap |
| `warnings` | array | always | unmatched run-time warnings with `t`, `block`, `code`, `block_index`, optional `instance_path` and `message`, in row then emission order; at most 16 (`MAX_RECORDED_WARNINGS`, pinned, issue #563) |
| `warnings_total` | integer | always | the count before the cap |

**The Checked run**, `checked` *(added 2026-12-25, issue #1279)*. The last seven rows describe a
non-finite value and are present when `refusal` is `numeric`; for another class the engine names no
block. `index` and port numbers count from zero.

| Field | Type | Present | Content |
| --- | --- | --- | --- |
| `frames` | object | always | `executed`, `substituted`, `refused` of the Checked run; the ticks after a refused one are not tried and not counted |
| `refusal` | object | when a frame was refused | the rows below; also present for a frame that both modes refuse |
| `refusal.t`, `refusal.tick` | number, integer | always | the refused tick, as a time and as its number on the clock |
| `refusal.refusal` | string | always | the kebab-case `EngineRefusal` class (decision 25), `numeric` for a non-finite value |
| `refusal.value` | string | `numeric` | `nan`, `positive-infinity` or `negative-infinity` |
| `refusal.subject` | string | when the engine has one | the authored IRI of the block, or the path of a boundary input |
| `refusal.block`, `refusal.block_index` | string, integer | for a block | its class path, and its index in the executable |
| `refusal.pass` | string | for a block | `seed`, `state-entry`, `advance`, `emit`, `update` or `commit` |
| `refusal.site` | string | `numeric` | `input port N`, `output port N`, `expression <name>` or `internal word N` of the block, or `boundary input N` |

**The two record caps are pinned** *(owner ruling of 2026-11-28, issue #563; amended
2026-12-01)*. A vector receipt is always issued at 16 recorded failures and 16 recorded
warnings, so its bytes and its `receipt_id` depend on the subject and the vector set alone. A
caller that keeps fewer shortens its own copy, outside the receipt. Until then the two caps were
`VerifyLimits` fields a caller could lower, and a lowered cap shortened the lists inside the
receipt and changed its id with nothing in the receipt saying why. Every remaining `VerifyLimits`
field refuses a run past it or leaves the receipt as the defaults issue it. Rejected: recording
the caps in the body (it moves every receipt), and leaving the id to cover them implicitly. No
golden receipt moved: each was issued at 16.

**What counts as an instant.** One window tick is one instant, and so is one diagnostic
expectation at its `at_s`: a scenario with only diagnostic expectations is not `no_data`. A
refused frame is not an instant; it is counted in `frames.refused` and `failures_total`. `masked`
counts the window ticks a `when` excluded: a masked instant is in neither `checked` nor `passed`,
and the count is zero in a set with no `when` *(amended 2026-11-20, decision 46)*.

**Failure record**, by `code` (a failure makes exit 1, never exit 2):

| `code` | Fields |
| --- | --- |
| `value-mismatch` | `expectation` (index), `output` (canonical path), `t`, `expected`, `actual` |
| `tolerance-exceeded` | `expectation` (index), `output` (canonical path), `t`, `expected` (the value of `of` at that tick), `actual`, `exceedance` *(added 2026-11-20, decision 44)* |
| `diagnostic-missing` | `expectation` (index), `t`, `block`, `warning_code` and each requested `instance_path` or `message` |
| `frame-refused` | `t`, `refusal` (the kebab-case `EngineRefusal` class, decision 25) |

**Mutants.**

| Field | Type | Present | Content, order and bound |
| --- | --- | --- | --- |
| `status` | string | always | `scored`, or `not_run` when the subject did not pass, a frame that only Checked refuses included. Mutants run in Reference alone, whatever the header's `execution_modes` says of the subject |
| `total`, `caught`, `survived` | integer | always | `total` is the number listed; the other two are zero under `not_run` |
| `entries` | array | always | one object per listed mutant, in file order, at most 256 |
| `entries[].path` | string | always | as the set writes it |
| `entries[].digest` | string | always | `fnv1a128:<32 hex>` of the bytes supplied |
| `entries[].content_id` | string | always | the mutant's id (every listed mutant loaded, or there is no receipt) |
| `entries[].status` | string | always | `caught`, `survived` or `not_run` |
| `entries[].scenario`, `entries[].failure` | string, failure record | when `caught` | the first failing scenario in file order and its first failure |

There is no `invalid` status: an invalid mutant is an error and no receipt exists
([Mutant mode](#mutant-mode)).

**Values** (`expected`, `actual`, a `params` value). A Boolean is `true` or `false`, an Integer a
JSON integer, a finite Real other than negative zero a JSON number in the canonical real spelling.
Negative zero, NaN and the infinities are the string `"0x"` plus the 16 lowercase hex digits of
the bits. No trace column is a String, so a string in a value position is always bits. An
`exceedance` is a Real and is spelled the same way: a JSON number in the canonical real spelling,
and positive infinity, which decision 45 gives an out-of-range output, as
`"0x7ff0000000000000"`.

A pass over a one-scenario set:

```json
{
  "schema": "oce/receipt/v1",
  "kind": "vectors",
  "content_id": "oce:canon1:5d0c…",
  "engine_version": "0.5.0",
  "spec_id": "spec:fnv1a128:7b1e…",
  "comparison": { "mode": "exact" },
  "execution_modes": ["reference", "checked"],
  "passed": true,
  "receipt_id": "receipt:fnv1a128:c4a9…",
  "timings": { "load_ms": 0, "run_ms": 0, "compare_ms": 0 },
  "body": {
    "status": "pass",
    "clock": { "step_s": 60, "horizon_s": 1800 },
    "load_warnings": [], "load_warnings_total": 0,
    "totals": {
      "scenarios": { "total": 1, "pass": 1, "fail": 0, "no_data": 0 },
      "frames": { "executed": 31, "substituted": 0, "refused": 0 },
      "checked_frames": { "executed": 31, "substituted": 0, "refused": 0 },
      "instants": { "checked": 31, "passed": 31, "failed": 0, "masked": 0 },
      "failures": 0, "warnings": 0
    },
    "scenarios": [ {
      "name": "transient_overlap", "status": "pass", "reference_status": "pass", "params": [],
      "frames": { "executed": 31, "substituted": 0, "refused": 0 },
      "checked": { "frames": { "executed": 31, "substituted": 0, "refused": 0 } },
      "expectations": 1,
      "instants": { "checked": 31, "passed": 31, "failed": 0, "masked": 0 },
      "failures": [], "failures_total": 0, "warnings": [], "warnings_total": 0
    } ]
  }
}
```

A failing scenario (the first window of AHU-0016's `both_open` hand-edited to end at 900 s, where
the in-repo test asserts the delay fires):

```json
{
  "name": "both_open", "status": "fail", "reference_status": "fail", "params": [],
  "frames": { "executed": 31, "substituted": 0, "refused": 0 },
  "checked": { "frames": { "executed": 31, "substituted": 0, "refused": 0 } },
  "expectations": 2,
  "instants": { "checked": 31, "passed": 30, "failed": 1, "masked": 0 },
  "failures": [ {
    "expectation": 0, "output": "urn:cxf-library:ahu-fc-050#ahu_fc_050.yFault",
    "t": 900.0, "expected": false, "actual": true, "code": "value-mismatch"
  } ],
  "failures_total": 1, "warnings": [], "warnings_total": 0
}
```

A scenario whose outputs are right and whose fourth frame a host refuses (from
`tests/fixtures/receipts/checked_refused.receipt.json`):

```json
{
  "name": "refused_while_the_output_is_right", "status": "fail", "reference_status": "pass",
  "params": [],
  "frames": { "executed": 11, "substituted": 0, "refused": 0 },
  "checked": {
    "frames": { "executed": 3, "substituted": 0, "refused": 1 },
    "refusal": {
      "t": 180.0, "tick": 3, "refusal": "numeric", "value": "positive-infinity",
      "subject": "urn:verify:ratio#top.ratio", "block": "CDL.Reals.Divide", "block_index": 0,
      "pass": "emit", "site": "output port 0"
    }
  },
  "expectations": 1,
  "instants": { "checked": 11, "passed": 11, "failed": 0, "masked": 0 },
  "failures": [], "failures_total": 0, "warnings": [], "warnings_total": 0
}
```

A failing instant of a `within` window (the numbers show the shape; no engine was run for them):

```json
{
  "expectation": 1, "output": "urn:x#vav.VDis_flow", "t": 900.0,
  "expected": 0.25, "actual": 0.238, "exceedance": 0.007, "code": "tolerance-exceeded"
}
```

The `mutants` section:

```json
"mutants": {
  "status": "scored", "total": 3, "caught": 2, "survived": 1,
  "entries": [
    { "path": "mutants/threshold_inclusive.cxf.json", "digest": "fnv1a128:19f3…",
      "content_id": "oce:canon1:a2e7…", "status": "caught", "scenario": "threshold_edge",
      "failure": { "expectation": 0, "output": "urn:cxf-library:ahu-fc-050#ahu_fc_050.yFault",
                   "t": 900.0, "expected": false, "actual": true, "code": "value-mismatch" } },
    { "path": "mutants/late_alarm.cxf.json", "digest": "fnv1a128:60bd…",
      "content_id": "oce:canon1:0f48…", "status": "survived" }
  ]
}
```

## Mutant mode

A **mutant** is a CXF document that should fail the vectors: a deliberate defect in the subject.
The set names its mutants; the caller supplies each one's bytes.

- **Validated at bind**, every one, before any scenario of the subject runs. A mutant is valid
  when it loads, its input paths and types equal the subject's (`Engine::input_definitions()`),
  its output paths and types equal the subject's (`FrameSlots::outputs()` and `output_types()`,
  #460), and its content id differs from the subject's. Input bounds are not compared.
  *(Amended 2026-11-11, owner ruling with part 3:)* and it admits every parameter edit the
  subject admits: each distinct effective edit list is tried on a fresh engine of the mutant
  ([part 3's readings](#part-3s-readings)).
- **An invalid mutant is an error, in one place.** `run_vectors` returns `Err` naming the first
  invalid mutant in file order with `mutant-load-failed`, `mutant-boundary-differs`,
  `mutant-identical` or *(amended 2026-11-11)* `mutant-param-refused`. No receipt exists, so `--out`
  writes nothing; the CLI prints the report and exits 2, whatever the subject's verdict would have
  been.
- **Scored only when the subject passes.** Against a failing subject the section is
  `"status": "not_run"`: a mutant that fails the scenario the subject fails proves nothing.
- **Caught** when at least one scenario fails on it; a mutant's run stops at its first failing
  scenario, which the receipt names with its first failure. **Survived** otherwise. A frame-class
  refusal fails the scenario for a mutant as for the subject; a run-class refusal is an error.
  *(Added 2026-12-25, issue #1279:)* a mutant runs in Reference execution alone, so a frame that
  only Checked would refuse is no catch ([Both execution modes](#both-execution-modes)).
- The score is the integer pair `caught` and `total`, with `survived` beside them. There is no
  ratio and no float.

## Error codes

Every refusal is one `VectorErrorKind` (load) or `VerifyErrorKind` (bind and run), both
`#[non_exhaustive]`, each with a stable kebab-case `code()` and a list constant pinned by a test,
as `ImportErrorKind` is. A code is the contract; a message is not. Every row is exit 2 with no
receipt.

| Code | Stage | Refuses |
| --- | --- | --- |
| `not-utf8`, `byte-order-mark`, `json-syntax` | load | bytes that are not one strict JSON document |
| `input-too-large`, `nesting-too-deep`, `list-too-long`, `string-too-long` | load | a read bound (a step list past 65,536 steps is `list-too-long`) |
| `duplicate-key`, `unknown-key`, `missing-key`, `wrong-type` | load | a closed object's shape; before the tolerance build (#684, landed in GitHub #741), `envelope`, `within`, `of` and `when` were `unknown-key`; now each is `unknown-key` in any object but its own |
| `non-finite-number`, `integer-out-of-range`, `control-character` | load | a lexical refusal; `integer-out-of-range` is also an integer token beyond ±2^53 in a time position *(amended 2026-11-10)* |
| `unknown-schema` | load | a `schema` other than `oce/vectors/v1`, the two older tags included |
| `invalid-clock` | load | `step_s` not finite and positive, `horizon_s` not finite or negative |
| `horizon-off-cadence`, `too-many-ticks` | load | a horizon no integer `k` reaches; more than 16,777,216 ticks |
| `too-many-scenarios`, `too-many-expectations`, `too-many-mutants`, `too-many-parameters` | load | a set bound |
| `duplicate-scenario`, `empty-name` | load | scenario names; `empty-name` is also an empty input name, parameter path, output name, `diagnostic.block` or `diagnostic.instance_path` |
| `step-list-empty`, `step-list-not-from-zero`, `step-times-not-increasing`, `step-after-horizon` | load | a step list |
| `invalid-window`, `window-outside-clock`, `window-uncovered` | load | a window (the last also after a run with no refused frame) |
| `ambiguous-expectation` | load | an expectation that is not exactly one of the two forms: also a window with both `equals` and `within`, one of `within` and `of` without the other, and a `when` on an instant |
| `unknown-envelope` | load | an `envelope` other than `funnel` or `aligned-grid` *(added 2026-11-20 with the three rows below; built by #684, landed in GitHub #741)* |
| `invalid-tolerance` | load | a `within` with no name, a negative tolerance (a non-finite one is `non-finite-number`), or an `ltolx` above 1 |
| `of-not-from-window-start`, `of-step-after-window` | load | an `of` step list whose first `t` is not `from_s`, or with a `t` after `to_s`; an empty list and times that do not increase reuse `step-list-empty` and `step-times-not-increasing` |
| `when-empty`, `too-many-when-signals` | load | a `when` with no name, or with more than 16 |
| `unknown-warning-code` | load | an unrecognized runtime warning code |
| `instant-off-cadence` | load | a diagnostic `at_s` that is not a tick of the clock |
| `mutant-path-invalid`, `duplicate-mutant` | load | a mutant path that is absolute, has a `..`, `.` or empty segment or a backslash, or repeats |
| `subject-load-failed` | bind | a subject the engine refuses to load, in Reference execution or *(added 2026-12-25)* in Checked, which the detail then names |
| `unknown-input`, `ambiguous-input`, `duplicate-input`, `input-not-supplied` | bind | input names |
| `unknown-output`, `ambiguous-output` | bind | output names |
| `param-path-unknown`, `param-path-ambiguous`, `param-path-duplicate` | bind | a parameter key that matches nothing, matches several, or resolves to the parameter another key of the same map names |
| `param-refused` | bind | the engine refuses the edits, judged by the values that hold after all of them (decision 14), with the class of the first cause: `param-range`, `param-type` or `param-structural` *(amended 2026-11-10, reading 2, and 2026-12-26, issue #1370)* |
| `value-type-mismatch`, `value-not-representable` | bind | a JSON value its port or parameter type cannot take |
| `enum-port-unsupported`, `unsupported-port-type` | bind | an Enum boundary input or output (until #465), a String port |
| `too-many-frames` | bind | the total frame budget |
| `when-unknown`, `when-ambiguous`, `when-not-boolean` | bind | a `when` name that matches nothing, matches several, or names a port that is not a Boolean *(added 2026-11-20 with the two rows below)* |
| `tolerance-on-discrete-output` | bind | `within` on a Boolean or Integer output |
| `too-many-points` | bind | a `within` window with more ticks than `CompareLimits` allows for the set's envelope, checked straight after the instant budget |
| `too-many-instants`, `too-many-load-bytes`, `too-many-frame-bytes` | bind | the compared-instant, load-byte and byte-frame budgets, checked after the frame budget in that order, with `too-many-points` between the instant and the load-byte budgets *(added 2026-11-11, [work-budget note](vector-work-budget.md))* |
| `mutant-missing`, `mutant-unlisted`, `too-many-mutant-bytes` | bind | mutant bytes not supplied, supplied without a listing, or past the total byte bound |
| `mutant-load-failed`, `mutant-boundary-differs`, `mutant-identical` | bind | an invalid mutant |
| `mutant-param-refused` | bind | a mutant that refuses a parameter edit the subject admits, with the cause `param-range`, `param-type`, `param-structural` or `param-path-unknown` *(added 2026-11-11, owner ruling with part 3; amended 2026-11-22, issue #748: `param-structural` is unreachable here, since a block carries only the parameters its class declares and no parameter name is settable on one class and structural on another, so an edit the subject admits is never structural on a mutant)* |
| `run-refused` | run | an `EngineRefusal::Run` refusal: about the run, not a frame |
| `compare-refused` | run | exhausted diagnostic pairing work (`work-limit-exceeded`), or a window the envelope gave no result for, with a `cause` from a closed table `oce-verify` owns: the funnel port's ten `CompareError` codes (`invalid-tolerance`, `length-mismatch`, `empty-series`, `too-many-points`, `non-finite-sample`, `x-not-non-decreasing`, `mismatched-endpoints`, `work-limit-exceeded`, `loop-removal-undefined`, `non-finite-envelope`) and `reference-outside-envelope`. A loaded set can reach four of them: `work-limit-exceeded`, `loop-removal-undefined`, `non-finite-envelope` and `reference-outside-envelope`; load and bind refuse the others first *(added 2026-11-20)* |
| `replay-failed` | run | any other `ReplayError`, with `cause` from a closed kebab-case table `oce-verify` owns and pins (`trace-too-large`, `output-set-changed`, `grid-not-increasing`, `engine-setup`, `source`, `execution-modes-differ`), never a Rust variant name; `engine-setup` also covers every replay error the table does not name *(amended 2026-11-10, reading 1; `execution-modes-differ` added 2026-12-25, issue #1279)* |

The first four rows reuse the spellings `oce-cli` already prints for the wire form, so `oce vocab`
has one word per refusal. The parameter codes are spelled `param-path-…` because
`unknown-parameter` and `duplicate-parameter` are already stage-1 finding codes, and
`unknown-param` and `duplicate-param` already belong to `oce catalog --param`. The CLI adds only
what is its own: its existing `not-found`, `not-a-file`, `read-failed`, `write-failed`, and a new
`unknown-subject-form`. *(Amended 2026-11-11, owner ruling with part 4:)* and a new
`mutant-outside-directory`, for a mutant path that resolves outside the vector file's directory
([Part 4's readings](#part-4s-readings)).

## Rust API sketch

```rust
// crates/leverage/oce-verify: oce-api and oce-replay only among oce-* packages.
pub const VECTORS_SCHEMA: &str = "oce/vectors/v1";
pub const RECEIPT_SCHEMA: &str = "oce/receipt/v1";
pub const VECTORS_JSON_SCHEMA: &str = include_str!("../schema/vectors.schema.json");

pub struct VectorSet { /* clock, params, mutants, scenarios; numbers keep their lexical kind */ }
impl VectorSet {
    /// Strict, bounded; opens nothing.
    pub fn from_json_bytes(bytes: &[u8], limits: &VerifyLimits) -> Result<Self, VectorError>;
    pub fn to_canonical_json(&self) -> String;
    pub fn spec_id(&self) -> String;                 // "spec:fnv1a128:<32 hex>"
}

/// The bytes a run reads, supplied by the caller. `mutants` pairs each listed path with its CXF.
pub struct VectorInputs<'a> { pub subject: &'a [u8], pub mutants: &'a [(&'a str, &'a [u8])] }
pub struct VerifyOptions { pub limits: VerifyLimits, pub timings: Option<Timings>,
                           pub keep_traces: bool,
                           pub chunk_frames: usize }  // frames per `Replay::advance`; 4,096
/// Every bound the format states that is not fixed by the strict profile or by the receipt
/// (`MAX_LOAD_WARNINGS` 64, `MAX_RECORDED_FAILURES` and `MAX_RECORDED_WARNINGS` 16; #563).
/// Lower-only.
pub struct VerifyLimits { pub max_bytes: u64, pub max_ticks: u64, pub max_scenarios: u32,
                          pub max_expectations: u32, pub max_parameters: u32,
                          pub max_mutants: u32, pub max_mutant_bytes: u64,
                          pub max_total_frames: u64, pub max_total_instants: u64,
                          pub max_total_pairing_work: u64,
                          pub max_total_load_bytes: u64, pub max_total_frame_bytes: u64,
                          pub max_when_signals: u32,      // 16; with `compare`, added by #684
                          pub compare: CompareLimits,     // two point caps, one work bound
                          pub replay: oce_replay::ReplayLimits }

/// `Err` for every load, bind and run refusal, an invalid mutant included; then no receipt.
pub fn run_vectors(set: &VectorSet, inputs: &VectorInputs<'_>, options: &VerifyOptions)
    -> Result<VectorRun, VerifyError>;
pub struct VectorRun { pub receipt: Receipt, pub traces: Vec<(String, oce_replay::Trace)> }

pub struct Receipt { pub header: ReceiptHeader, pub body: ReceiptBody }
#[non_exhaustive]
pub enum ReceiptBody { Vectors(VectorBody) }         // the commissioning PR adds its variant
impl Receipt { pub fn to_canonical_json(&self) -> String; }
pub enum ScenarioStatus { Pass, Fail, NoData }
pub enum MutantStatus { Caught, Survived, NotRun }
```

`ReceiptHeader` is the commissioning sketch's. `run_vectors` blocks; inside, each scenario drives
`Replay::advance(chunk_frames)`, and a test proves chunk sizes 1, 7 and the whole run give one
`receipt_id`.

## CLI

```text
oce verify <VECTORS> --subject <FILE> [--subject-form cxf|text|wire] [--out <DIR>]
           [--require-mutants-caught] [--deny-warnings] [--timings]
```

One vector file and one subject per run; there is no batch mode.

**Forms.** The subject's form is, in order: `--subject-form` when given; CXF for a name ending in
`.jsonld` or `.cxf.json`; text for `.oce`; wire for any other `.json`; otherwise
`unknown-subject-form`. The `.cxf.json` test comes first because `oce-cli`'s `form_of` reads every
`.json` as the wire form, and `verify` does not use it. A text or wire subject goes through both
validation stages and `oce_author::emit` with `EmitOptions::default()`; there is no `--namespace`,
because the namespace is inside every path the receipt prints, and a caller who wants another runs
`oce emit` first. An error finding there is `subject-load-failed`, exit 2; a warning finding
(`stage-zero-hold`, issue #879) is not. A CXF subject goes to
the engine untouched and never through the importer (`oce import`, #514), so the library's two
hand-written routine graphs verify like any other. A mutant is always CXF, whatever its name.

**Reads.** The vector file is bounded at 4 MiB, the subject and each mutant at
`oce_api::MAX_CXF_BYTES` (8 MiB), and the mutants together at 64 MiB
(`VerifyLimits::max_mutant_bytes`), so 256 mutants are never 2 GiB in memory. Each size is checked
from metadata before a byte is read, as every `oce` command does. *(Amended 2026-11-11, owner
ruling with part 4: the subject's bound is its form's. A CXF subject is bounded at 8 MiB, and a
text or wire subject at its form's own 4 MiB, as `oce emit` reads it. Each mutant, always CXF, is
bounded at 8 MiB.)*

**Output.** Stdout carries one document: the receipt when a verdict exists (exit 0 or 1), the
`oce-report/1` report otherwise (exit 2, with the refusal in `errors[]`). With `--out`, the
receipt is written atomically to `<DIR>/receipt.json` and stdout is the report, with `passed`,
`status`, `receipt_id` and `output`, as `emit -o` does. On exit 2 nothing is written.

| Exit | When |
| --- | --- |
| 0 | every scenario passed; under `--require-mutants-caught`, the set lists a mutant and none survived; under `--deny-warnings`, no warning |
| 1 | a scenario failed, or the set is `no_data`; under their flags, a surviving mutant, a set that lists no mutant *(owner ruling, 2026-11-11)*, or a warning |
| 2 | usage, an unreadable or refused vector file, a subject that does not load, an unresolved name, an uncovered window, an invalid mutant, a run refusal, an I/O failure |

The two flags change the exit code only; no receipt byte depends on them. `--deny-warnings` counts
`load_warnings_total` and `totals.warnings`. `oce vocab` lists the new codes. Commissioning stays
`oce verify --commission <SPEC>`; #456 item 7's "`oce commission` subcommand" is reworded to
match. *(Amended 2026-11-20: the tolerance windows change no flag of this form; and by the
commissioning note's decision 35 that form takes one reference per run, as this one takes one
vector file, so neither has a batch mode.)*

## Fixtures

**What is rewritten, in the part 1 PR.** Not imported: there is no reader of the old shape.
*(Landed in GitHub #541.)*

- `crates/oce-api/tests/fixtures/library_rules/AHU-0016/vectors.json` and
  `AHU-0004/vectors.json`: the `schema` line only. Every other byte already satisfies the format
  above (`description` included), which is why `description` is a field.
- `crates/oce-api/tests/fixtures/library_rules/README.md`: the two `vectors.json` SHA-256 rows,
  and the sentence that the files are byte-for-byte library copies, which stays true of the two
  `rule.cxf.jsonld` files only.
- `crates/oce-api/tests/library_rule_state_continuation.rs`: the `schema` assertion, and the
  `#`-boundary arm of its name rule. An engine crate cannot depend on a leverage crate, so the
  test keeps its own small reader of the new shape.
- No file under `tools/golden-gen/goldens` and no `.trace` golden reads a vector file; none moves.
  `oce-conformance` has no vector format and is not touched.

**Reference runs.** The two in-repo rules, 16 scenarios: 217 frames and 216 checked instants for
AHU-0016, 441 frames for AHU-0004. Their pass receipts are goldens. That they pass is inferred from
`library_fixtures_meet_their_own_vectors_uninterrupted`, which checks every window today; it was
not run for this note.

**What moves a golden receipt.** `engine_version` is inside the hashed part, so every workspace
version bump of the major, minor or patch re-blesses every golden receipt, as it already does the
blob goldens; a change of the pre-release suffix alone moves none *(amended 2026-11-12, owner
ruling with issue #593: see decision 33)*. The owner ruled on 2026-11-09 that `development` moves
to 0.5.0 in #509 and bumps when a format changes; the examples here show 0.5.0. *(2026-11-20:
a receipt with a `tolerance` header is written by 0.6.0 or later (decision 50), which is the
version the commissioning note's example shows.)*

**Re-vendoring.** Both vendored rules carry a retired root name, which is inside every canonical
path and the content id. When #517 re-vendors them, the golden receipts (their `content_id`,
`spec_id` and output paths) and the mutants, which are hand edits of the rule's CXF, are re-made in
that PR. The paths in this note's examples are today's.

**Fail and `no_data` receipts.** Hand-edited copies kept beside the goldens: the 900 s edit shown
above, and a set whose one scenario has an empty `expect`.

**Mutants.** None exist as files anywhere. Three are written for AHU-0016, in
`crates/leverage/oce-verify/tests/fixtures/AHU-0016/mutants/`, each a hand edit of the rule's CXF
with a provenance line in its `description`:

| Mutant | Edit | Expected |
| --- | --- | --- |
| `threshold_inclusive` | `htgThr` and `clgThr` read `u >= 5` (a `Not` over `Reals.LessThreshold`) | caught by `threshold_edge` |
| `no_persistence` | `persist.delayTime` 900 → 0 | caught by `both_open` |
| `late_alarm` | `persist.delayTime` 900 → 930 | survives: no window asserts the tick at 900 s |

The expectations are read off the rule and its vectors, not run; part 3's goldens are the evidence.
*(2026-11-11: the engine agrees. Part 3's golden receipt records `threshold_inclusive` caught by
`threshold_edge` with the worked record above, `value-mismatch` at 900 s, `no_persistence` caught by
`both_open` at 0 s, and `late_alarm` surviving.)* `late_alarm` survives by design of the library's
own contract ("leave ≥ one step of margin around an `alarm_delay` edge"), so the fixture shows a
score reporting a real gap. Two constraints from the tree shape the layout. Mutant paths cannot
leave the vector file's directory (decision 28), so that directory holds its own `vectors.json`: the
AHU-0016 scenarios plus the `mutants` list, held equal to the `oce-api` copy's `clock` and
`scenarios` by a test, with the subject read in place. And the files are named `.cxf.json`, not
`.jsonld`: `oce-cxf`'s `parameter_grounding_corpus` test pins the count of every tracked `.jsonld`
file in the workspace.

## Decisions

**1. Schema tag `oce/vectors/v1`, one format, changed in place.** Beside `oce/receipt/v1` and
`oce/commissioning-spec/v1`. `cxf-library/vectors/v1` and every other tag are `unknown-schema`.
Rejected: `v2` and an importer or dual-read path (the ruling); no tag (a foreign file could not be
refused by name).

**2. One strict reader in `oce-verify`, shared with the commissioning spec loader.** The authoring
wire profile and bounds, with the same code spellings. Rejected: depending on `oce-author` for its
reader (the leverage rule would allow the edge, but the scan in `wire/scan.rs` and the writer in
`json.rs` are private, and the edge would pull the authoring model into the verifier); `serde_json`
alone (it keeps the last duplicate key and has no bounds); a shared strict-JSON leverage crate now
(the right end state, since `oce-author` already has two readers, but it is a refactor of that
crate and its own issue). Why: hostile input is the default assumption.

**3. One set-level clock on `TimeBase::Grid`, with cadence decided by multiplication.** As
[the format](#the-vector-format) states: a time is on the cadence when some integer `k` gives it
exactly under double multiplication, found by rounding the quotient and testing `k - 1`, `k` and
`k + 1`. The horizon is added through `StepSource::with_instants`. Rejected: `floor` of the
quotient (the first draft; it refuses `{ step 0.1, horizon 4.3 }`, which is on the cadence);
`Recorded` time (the 33 off-grid step times in the library would become frames the old runs never
had); a clock per scenario (no vector needs one); accumulating ticks (drift). Why: this is the old
verifier's schedule, and one rule answers "is a tick" for the horizon, a window and `at_s`.

**4. Step lists are closed `{ "t", "value" }` objects from `t = 0`, never past the horizon.**
Rejected: `[[t, v]]` pairs (positional, against the closed-object profile, and 9,182 library lines
to rewrite); a list starting later (a missing input and a refused frame); a step after the horizon
(under `Grid` it would extend the run past the horizon; the 5 such steps in the library, in
`HP-0002` and `HW-0001`, are edited there).

**5. Constants and step lists only; no series or CSV input in the first cut.** An object in an
input position is `wrong-type`. File-backed series arrive in place with the commissioning sources
(tracking item 7), which must build the union of times (commissioning decision 15). Rejected: mixed
sources now (a `Replay` takes one `FrameSource`, and nothing defines how they combine; no existing
vector uses one). *(Ruled 2026-11-20, decision 49: they are their own issue, #685, after #660.)*

**6. One name rule for inputs, outputs and parameters.** The exact canonical path, or a unique
`.`-boundary suffix; ambiguous, unknown, doubled and unsupplied names are typed errors. Part 2
makes the rule one public function in `oce-replay`, because `resolve_target` is private to
`InputMap::resolve` today and knows inputs only. Rejected: a copy of the rule in `oce-verify` (two
implementations of one contract); the old reader's `#` boundary (both in-repo rules resolve at a
`.` boundary, and the issue's static check says all 647 library point names do).

**7. Values are typed by the declared port or parameter type, at bind.** A Real takes a real
token or an integer token within ±2^53, even when a larger integer is exactly representable
(issue #719; otherwise `value-not-representable`). `-0` as an integer
token is the integer zero, so `+0.0`; negative zero is written `-0.0`. An Integer takes an integer
token only (`1.0` is refused). A Boolean takes `true` or `false`, never `0` or `1`. An Enum
boundary port, input or output, is `enum-port-unsupported` until #465. Output types come from
`FrameSlots::output_types()` (#460), not from the first accepted frame. Rejected: typing by the
JSON token (the corpus writes `0` and `1.0` for Real ports); coercing `1.0` to an Integer (a
silent conversion); typing `equals` after the run from the trace's columns (the first draft: a
type error would surface after frames ran, and a mutant's output types could not be compared at
all). *(Ruled 2026-11-09: #460 moves into M3.)*

**8. `equals` is exact for every type; a Real compares by bits.** The parsed number's bits against
the output's, so `0` on a Real output is `+0.0` and does not equal `-0.0`, and no finite literal
equals a NaN. The library contract's "optional `tolerance` (default 1e-9)" is dropped: no vector
writes the key, so the slack was never visible in a file. A window that needs slack is rewritten to
`within`. All 21 in-repo windows are Boolean and unaffected; the library has 45 windows with a
non-Boolean `equals`, all in one routine (`airflow-setpoint`), so that one file is where the
library decides window by window. Rejected: a default tolerance (a hidden band under a receipt
that says `exact`); a `tolerance` key beside `equals` (two tolerance spellings). *(Ruled
2026-11-09: accepted, with decision 7's `-0` rule.)*

**9. `within` uses the commissioning tolerance names, and is refused until it exists.** `atoly`,
`rtoly`, `ltoly`, `atolx`, `rtolx`, `ltolx`, one type shared with tolerance mode. Until the funnel
port (tracking item 6) the key is `unknown-key`, never ignored; that PR adds `within` and `of` in
place and amends this note with their window semantics. Rejected: the sketch's `atol`, `rtol`,
`ttol_s` (a second spelling of one type); accepting and ignoring the key (`oce-verify` may not ship
a `todo!` or a silent pass). *(Ruled 2026-11-09: accepted. 2026-11-20: decisions 38 to 45 give
the window semantics, and #684 builds them. 2026-11-21: landed in GitHub #741.)*

**10. `when` names Boolean signals, and waits with `within`.** A list of input or output names,
ANDed, masking instants that are counted as `masked` and never passed (commissioning decision 2).
`unknown-key` until item 6, when the trace also starts retaining inputs. Rejected: the sketch's
time-window indicator (time gating is already `from_s` and `to_s`; one meaning across both specs).
*(2026-11-20, decision 46: `when` goes on both window forms and holds at most 16 names.)*

**11. Windows are inclusive, inside the clock, and must contain a tick.** Refused at load from the
clock alone. `Trace::check_coverage` (replay decision 7) runs again after a scenario in which no
frame was refused; a scenario with a refused frame fails instead and is not coverage-checked
([Binding and running](#binding-and-running)). Rejected: a pass over a window no tick reached; a
window running past the horizon (it would check fewer ticks than it states); checking coverage
after a refused frame (it would turn decision 26's failure into an exit 2).

**12. Match warnings by class and cause.** The runtime-warning ruling supersedes the original
class/message rule. Prefer a stable `code` over matching engine wording; `message` is useful
for an authored Assert. Every unmatched warning is advisory; the 16-row cap preserves the
full total for `--deny-warnings`, an exit-only flag.

**13. Expected state is deferred.** No encoding exists: a snapshot is opaque bytes, and a digest of
them would move with every state-format change. The follow-up issue is "vectors: assert named
state", scoped to values a host can already read. Rejected: a snapshot digest in v1. *(Ruled
2026-11-09: deferred; tracking item 4 loses the words "expected state".)*

**14. `params` at set and scenario level, resolved, ordered and echoed.**

- **Resolution.** Every key resolves by the name rule to one canonical parameter path. Two keys of
  one map that resolve to the same parameter are `param-path-duplicate`.
- **Override.** A scenario's map overrides the set's by **resolved path**, whatever either
  spelling was. The effective edits of a scenario are the union, one value per path.
- **Only the final values are judged.** The edits are handed over as one list
  (`Engine::set_params`) inside one halt, then `resume`. Each block is judged once, with every edit
  in place, as a load of the subject with these values judges it, so `param-refused` means that such
  a load refuses the values, or that they need a reload. No edit is judged on its way, and no order
  counts.
- **A refusal** gives every cause that the engine can tell. The error carries the class of the
  first cause in canonical-path byte order, and as its path the first of the edits that cause is
  about; its detail gives the text of up to eight errors, and counts the others. The edits of a
  block are judged together, so the path of several is a place to start and the detail names the
  errors. Where one edit alone is at fault, the path is that edit.
- *(Amended 2026-12-26, issue #1370. Before, the note ruled an order and a limitation (2026-11-09):
  `set_param` checks class rules against the table as it stands (`Reals.Hysteresis` requires
  `uLow <= uHigh`), so the edits were applied in passes. Each pass tried the remaining edits in
  ascending canonical-path byte order; a refused edit waited for the next pass; a pass that
  applied nothing ended it, and the first edit still waiting was `param-refused`. The passes could
  refuse a table that only another order of edits reaches, and that was accepted and documented:
  such a vector split the edits across scenarios, or the subject was emitted with the values. Issue
  #1345 found tables that no order reaches, and #1354 that a long table took minutes. A list that
  the passes refused for that reason alone is now accepted; no other verdict moves.)*
- **Echo.** The receipt lists the effective edits by canonical path. `Engine::content_id` moves
  with any applied parameter bit, so such a scenario also records the `content_id` it ran under;
  the header's is the subject's as loaded.

At most 256 parameters per map *(ruled 2026-11-09, then to bound the passes; kept 2026-12-26)*.
Rejected: file order (the canonical form has none); one edit after the other in path order
(lowering both hysteresis thresholds would be refused: `uHigh` sorts first and would drop below the
old `uLow`); override by spelling (`persist.delayTime` and its full path would both apply); the
edited id in the header (a set can have several; the registry keys on the document); set-level
parameters only (a threshold-edge scenario wants its own).

**15. Each scenario runs on a fresh engine.** As of #569, each trial and scenario starts
from its document's validated seed, with independent parameters, state and clock. Release the
subject seed before scoring. Validate mutants one at a time, releasing each seed after its trials;
only on a subject pass reload each mutant once for scoring. Rejected: one engine for
the set (state leaks between scenarios); restoring a post-load snapshot (a later optimization that
would put the restore path under every verdict).

**16. Canonical JSON with sorted keys and one number spelling; `spec_id` over it.** As
[Canonical form](#the-vector-format): keys by UTF-8 bytes, lowercase `\u` escapes, integers as
integers with `-0` written `0`, reals shortest round-trip with the exponent form outside
`1e-4 <= |x| < 1e16`. FNV-1a-128 (commissioning decision 20) is implemented in `oce-verify` with
pinned test vectors, since the facade exposes no FNV function. The authoring wire writer keeps
built key order; this one sorts, as the `oce-report/1` report does, because a hash input needs one
order that no builder chooses. `spec_id` covers the mutant paths; the receipt adds each mutant's
digest. Rejected: "shortest round-trip" with no stated threshold (two correct writers could
disagree on `1e16`).

**17. A pinned JSON Schema.** `crates/leverage/oce-verify/schema/vectors.schema.json`, derived
with `schemars` from the reader's types and regenerated by a diff test, as
`sequence.schema.json` is. `schemars` is already in the lockfile. Rejected: a hand-written schema
(it drifts from the reader); none (agents write vectors).

**18. Closed error kinds with stable codes.** As [Error codes](#error-codes).

**19. The in-repo rules are M3's replay evidence, in the leverage lane.** An `oce-verify` test
reads the two rule directories in place and compares golden receipts, so every leverage and engine
PR runs it. The library's sets replay in the library's repository, and against this one in the
release gate under #516 (M3b). *(Ruled 2026-11-09: accepted. Amended 2026-11-11 with part 4,
GitHub #573, as issue #522 cut it: the gate is an `oce-cli` test that runs the built `oce verify`
binary over the two rule directories in place and requires stdout equal, byte for byte, to
`oce-verify`'s golden receipts. It is still in the leverage lane, and the receipt goldens stay
`oce-verify`'s.)*

**20. `oce-verify` takes bytes for the subject and every mutant.** It opens no file (commissioning
decision 25). The CLI, which already links `oce-author`, emits `.oce` and wire subjects first.

**21. One `Receipt` with a closed `ReceiptBody` enum, and `run_vectors`.** This replaces the
commissioning sketch's `body: CommissioningBody`. Rejected: two receipt types (two writers of one
header).

**22. The vector body is the field table.** [The receipt](#the-receipt) is normative: every field,
its type, when it is present, its order and its bound. Counts are of instants, because "zero
checked" must mean zero ticks compared, and a diagnostic expectation is one instant.

**23. A failure record is shaped by its code.** `value-mismatch` carries `expectation`, `output`,
`t`, `expected`, `actual`; `diagnostic-missing` carries `expectation`, `t`, `block`, `warning_code` and any
requested `instance_path` or `message`; `frame-refused` carries `t` and `refusal` and no `expectation`, since no
expectation was reached. In tick order, then expectation order; at most 16 per scenario with
`failures_total` kept. The outline's `scenario` field is the enclosing object. Rejected: one flat
shape with nulls; an unbounded list.

**24. Exact numbers in a receipt.** As [Values](#the-receipt). Rejected: plain JSON numbers
throughout (a parse can lose `-0.0` or a NaN payload, as the diff note warns).

**25. "Engine diagnostic codes" are three different things.** A load refusal or load warning
carries `DiagCode` spellings (a warning is reported, never a refusal). A refused frame carries the
`EngineRefusal` class, which has a numeric `tag()` and no name today, so `oce-verify` owns the
kebab-case table (`input-type`, `input-non-finite`, `input-domain`, `non-finite-time`,
`time-out-of-range`, `time-regression`, `non-finite-time-step`, `model-time-unrepresentable`,
`run`), held complete by an exhaustive match. A run-time warning carries a distinct `RuntimeWarningCode`, class, executable-local index, optional resolved IRI and exact message.

**26. Verdicts and exits.** A scenario is `fail` when a frame was refused or an instant failed,
else `no_data` when no instant was checked, else `pass`. The set is `fail` when any scenario
fails; otherwise `no_data` when it has no scenarios or any scenario is `no_data`; otherwise
`pass`. `fail` and `no_data` are exit 1. A frame-class refusal fails its scenario with one
`frame-refused` failure; instants before it count, later ones do not, and coverage is not checked
for that scenario. A `run`-class refusal, a subject that does not load, an unresolved name, an
uncovered window, an invalid mutant and an I/O failure are exit 2 with no receipt. Rejected: every
refusal as exit 2 (a mutant that narrows an input bound would then be an error, not a catch).
*(Ruled 2026-11-09: accepted for vectors. The commissioning note sends an engine refusal to exit
2; whether tolerance mode follows this rule is that work's to settle. Settled 2026-11-20,
decision 47: a vector set keeps this rule under tolerance; a commissioning run keeps its own,
an engine refusal being an error there, as that note's decision 28 states.)*

**27. A mutant has the subject's boundary and a different content id, or the run is an error.** As
[Mutant mode](#mutant-mode): validated at bind, output types through #460, and an invalid mutant
makes `run_vectors` return `Err`. Equal ids promise equal outputs for one build, so an identical
mutant proves nothing. Rejected: counting an unloadable mutant as caught (it never ran); an
`invalid` status inside a receipt (the first draft: the body would count what the exit code says
cannot be reported, and `--out` would have to write a receipt on exit 2); a first-frame probe for
output types.

**28. Mutants are listed in the vector file by relative path.** `{ "path", "description"? }`,
`/`-separated, inside the file's directory. Only the CLI resolves them; `oce-verify` sees CXF
bytes. The `mutants` key is added to the format in place by part 3; until then the reader refuses
it as `unknown-key`, so no set that lists mutants is ever replayed with them ignored. Rejected:
the sketch's `.ocs` extension (neither text nor CXF); a `..` segment (a fetched vector file must
not direct a read outside its own tree); mutants passed only on the command line (`spec_id` would
not cover which mutants a stamp refers to).

**29. The catch rate is two integers.** `caught` and `total`, with per-mutant status and first
failing scenario. Rejected: a float (not byte-stable); scoring against a failing subject.

**30. The score never gates `passed`.** `--require-mutants-caught` changes the exit code only.
*(Ruled 2026-11-09: accepted.)*

**31. `oce-verify` measures nothing.** `timings` is always present, and zero unless the caller
passes durations. Rejected: omitting it (a header whose shape depends on a flag); measuring in the
library (a clock in a crate that runs none). *(Ruled 2026-11-09: accepted.)*

**32. Exact mode is `{ "mode": "exact" }`.** No envelope fields. *(2026-11-20: decision 42 gives
the header of a set with a `within` window.)*

**33. `engine_version` is part of `receipt_id`.** It identifies the engine version, not a
particular build. The first PR after a release tag that changes a format's bytes or meaning
bumps the workspace version on `development` (#509). A change to `engine_version` therefore
requires fresh golden receipts: omitting it would let two engine versions issue one receipt id.
*Amended 2026-11-12 (owner ruling, issue #593):* take `oce_api::ENGINE_VERSION`, spelled
`major.minor.patch`, as in the compiled-schedule blob and state snapshot headers. For example, a
compatibility-descriptor spelling of `0.6.0-rc.1` is `0.6.0` in the receipt, the blob header and
the snapshot header; the descriptor itself keeps the suffix. A pre-release suffix alone cannot
change a receipt id. For 0.5.0 the two spellings agree.

**34. `oce verify <VECTORS> --subject <FILE>`.** As [CLI](#cli): one vector file and one subject
per run, the form rule that reads `.cxf.json` as CXF, default emit options for an authored
subject, bounded reads. The plan's `oce verify --all` is not designed and no batch mode is asked
for; the library loops over its bundles in its own gate script. One thing changes in `oce-cli`: an
`Outcome` must carry a document with exit 1, and the crate README's rule that every exit 1 prints
the report gains this exception. Rejected: the receipt always nested inside a report (the stored
artefact and the stdout bytes would differ); a separate `oce commission` verb; reusing `form_of`
(it reads `rule.cxf.json` as the wire form). *(Ruled 2026-11-09: accepted, with the `.cxf.json`
rule.)*

**35. `VerifyLimits` holds every bound that the strict profile does not fix.** As the sketch:
bytes, ticks, scenarios, expectations, parameters, mutants, mutant bytes, recorded failures and
warnings, and `max_total_frames` 16,777,216 across scenarios and mutants. Lower-only, each a typed
error pinned at its boundary; the tick bound is checked at load, before any engine exists.
*(Amended 2026-11-11, the [work-budget note](vector-work-budget.md):)* beside the frame budget,
`max_total_instants` 2^28, `max_total_load_bytes` 2^30 and `max_total_frame_bytes` 2^40, each
also lower-only. *(Amended 2026-12-01, owner ruling of 2026-11-28, issue #563:)* the recorded
failures and warnings left `VerifyLimits`; they are the receipt's constants
`MAX_RECORDED_FAILURES` and `MAX_RECORDED_WARNINGS`, 16 each ([The receipt](#the-receipt)).

**36. `oce check` does not return in part 4.** The receipt defines no load report. What binding
needs (inputs with types and bounds, outputs, parameters) is what `oce check` should print, so it
is cut as its own follow-up issue after part 4, and the authoring note's amendment is dated then.
The content id it was also to print has its own verb, `oce id` (#513). *(Amended 2026-12-01,
issue #843:)* that issue is #574: its load report is settled in the [check note](check.md)
(owner rulings of 2026-11-28, GitHub #818), and GitHub #842, which builds the verb, dates the
authoring note's amendment.

**37. `oce/receipt/v1` for both kinds.** Changed in place until 1.0.0, pinned by golden (#456,
"Receipts drive agents").

Decisions 38, 41, 49 and 50 were ruled by the owner on 2026-11-20. Decisions 39, 40, 42 to 48
follow from decisions 8, 9, 10 and 26, from the commissioning note or from the funnel port: the
owner was shown the list and raised nothing, so they stand as written
([Tolerance windows](#tolerance-windows)).

**38. The expectation is the funnel reference.** In a `within` window, `of` is the series the
envelope is built around and the engine output is the test; no key chooses. The envelope takes
`rtol` relative to the reference's range and measures the error at the test's times, so the
band of a window is a function of the file and the clock alone. The receipt's body records the
role as `funnel_reference: "expectation"`. Rejected: the engine output as the reference, the
commissioning default (a mutant whose output swings widely would widen its own tolerance; in
commissioning the CDL is the specification and the trend is under test, and here the
expectation is the specification); a key on the set or the window. *(Ruled by the owner,
2026-11-20.)*

**39. A tolerance window is `within` and `of`, in place of `equals`.** As
[the format](#the-vector-format) states. `equals` stays exact for every type (decision 8), so a
reader of a file never has to look for a second key to learn whether a comparison has slack.
Any other combination, `when` on an instant included, is `ambiguous-expectation`. An empty
`within`, or a negative tolerance, is `invalid-tolerance`. `of` takes a number or a step list
and nothing else: a string is `wrong-type`. Rejected: `within` beside an `equals` that holds
the expected value; a step list in `equals`; `of` naming another signal, such as an input the
output should track (no vector needs it, and it can be added in place).

**40. Both series are sampled at the window's ticks.** `of` by zero-order hold, the output as
the trace has it, and an instant's exceedance is the error at its tick under either envelope.
The engine's output exists at ticks only, and a vector's clock is the one grid of the set
(decision 3). Rejected: `of` at its own step times (the two series would have different
endpoints whenever a step time is off the grid, which the envelope refuses); linear
interpolation of `of` (it invents values no author wrote, the reason the commissioning note's
decision 14 gives).

**41. One envelope for the set, named by an optional set-level key, and a reference that must
sit inside its own envelope.** `envelope` is `funnel` when absent, or `aligned-grid`; any other
value is `unknown-envelope`. One envelope keeps the header true for the whole set, `funnel` is
the default in both specs, and the second envelope is one key away. The self-enclosure check of
[the format](#the-vector-format) turns the one way `funnel` could surprise a vector author,
failing an output that equals its expectation, into a typed refusal that names the window, so
no verdict and no mutant catch ever rests on it. Rejected: `funnel` only, with no key; the key
with `aligned-grid` when absent (it never refuses its own reference, at the cost of two
defaults across the two specs); a key on each window (the header has one `comparison` object).
*(Ruled by the owner, 2026-11-20.)*

*(Measured 2026-11-20 by the funnel port, GitHub #687,
`crates/leverage/oce-verify/tests/funnel_tick_grid.rs`.)* On a tick grid the construction does
not leak: a series is inside its own funnel for every `x` tolerance from none to ten ticks, on
1 s, 60 s and 0.1 s grids, with and without a `y` tolerance, and for every series of three to
six ticks over four levels. The one failure is rounding. With no `y` tolerance the band is only
funnel's `1e-10` floor high; with an `x` tolerance of a whole number of ticks a corner of a
bound sits on a sample; and a step of about a million or more then rounds by more than the
floor when the bound is interpolated. pyfunnel agrees: its hostile case
`identical_large_step_no_y_tolerance` is outside its own band by `2.3e-10`. The same test's
"one tick is a knife edge" is a different property, about a series shifted by one tick (inside
from an `x` tolerance of exactly one tick, outside at 0.999 of one): it says what a mutant
catch needs, not whether a reference encloses itself. The commissioning verifier has no
self-enclosure refusal, so there two identical series can fail by this rounding.

**42. The header says `tolerance` when any window uses `within`.** `{ "mode": "exact" }` when no
window of the set uses `within`, so the receipt of such a set keeps that object. Otherwise `{
"mode": "tolerance", "envelope": …, "envelope_version": … }`, the three keys the commissioning note
gives (its decision 32): `funnel` with `funnel@a12fa96`, or `aligned-grid` with `aligned-grid@1`.
Under `tolerance`, an `equals` window is still compared by bits; the mode says an envelope was used
somewhere, and each failure's code says which comparison failed. Rejected: a mode per scenario (the
header is the receipt's); `mixed` as a third mode (it would tell a reader nothing the failure codes
do not).

**43. `within` on a discrete output is refused at bind.** A `within` window whose output is a
Boolean or an Integer is `tolerance-on-discrete-output`, where the output's type is known
(`FrameSlots::output_types()`): the envelope is type-blind, so a value between two levels could
pass (commissioning decision 8). An Enum boundary port is already `enum-port-unsupported`.

**44. A tolerance miss is its own failure record.** `tolerance-exceeded`, beside
`value-mismatch`, carrying `expectation`, `output`, `t`, `expected` (the value of `of` at that
tick), `actual` and `exceedance`. Instants are counted per tick: a tick with an exceedance
above zero is one failed instant and one record, in tick order, then expectation order, under
the same cap. A mutant caught in a `within` window carries this record as its `failure`.

**45. An out-of-range output in a `within` window fails the instant.** A NaN, an infinity or a
value above 2^1000 in magnitude at an unmasked tick is a `tolerance-exceeded` failure whose
`actual` is spelled as a value is and whose `exceedance` is positive infinity. The third case
closes a gap the first two leave: the port refuses a comparison whose error overflows
(`non-finite-envelope`), and a finite output near the largest binary64 could cause that. The
build never hands the port such a value: it substitutes the reference's value at that tick, as
[the format](#the-vector-format) states, after the self-enclosure call has shown the bounds
are within 2^1000. Funnel's error at a tick is `lower - y` or `y - upper`, and `aligned-grid`'s
is `y - high` or `y - low` on a test interpolated between two such values, so with both sides
inside 2^1000 no error leaves the finite numbers. Rejected: an error with no receipt (a mutant
that produces a NaN, or a huge value, would be an error instead of a catch, the reason decision
26 gives for failing a scenario on a refused frame). The commissioning verifier treats a
non-finite engine sample differently, on purpose: there the engine series is the envelope's
reference by default, no band can be built around a NaN, and the report is per output, so the
output fails as a whole; here the output is always the test, and a vector counts instants.

**46. `when` masks either window form.** As [the format](#the-vector-format) states, so one
word means one thing in a vector set and in a commissioning spec (decision 10).

**Owner ruling, 2026-12-13 (#745), superseding the zero-fill ruling below.**
Build tolerance bands only on eligible ticks. Keep genuine zeros and original
times; compute both ranges and magnitude fallbacks once across all eligible
observations of the window. Build each contiguous span independently, even a
singleton: no interpolation or tolerance reach across a gap. An empty selection
contributes no checks or envelope. This deliberately departs from OBC §12.7.2
step 8: a synthetic zero could pass a real deviation, even with only an absolute
y tolerance near funnel's numerical floor. The commissioning note applies the
same rule. Unmasked comparisons and each envelope's numeric rules are unchanged.

- A name that matches nothing is `when-unknown`, several `when-ambiguous`, a port that is not a
  Boolean `when-not-boolean`; all at bind. An empty list is `when-empty` and more than 16 names
  `too-many-when-signals`, at load.
- The cap is a work bound: a mask costs its names times the window's ticks, and without it a
  4 MiB file could ask for that product without limit.
- A scenario whose every instant is masked has `instants.checked == 0` and is `no_data` by the
  rule the scenario table states.
- A scenario with a `when` that names an input runs with `TraceOptions::inputs` set; no other
  scenario's trace changes.

The superseded 2026-11-21 ruling (GitHub #741) let synthetic zeros shape the band.
Two regressions in `tests/tolerance_masks.rs` show why old passes need rechecking:

- **An `x` tolerance stretches the band.** `of` 100 with `within {"atolx": 60, "atoly": 1}`,
  the mask false only at t = 300 s. An output of 0 at t = 360 s now fails by 99:
  no rectangle from the gap reaches the restart.
- **A range-relative tolerance widens the band.** `of` 100, then 110 from t = 300 s, with
  `within {"rtoly": 0.1}`, only tick 0 masked. An output of 95 at t = 120 s now
  fails by 4: the eligible range is 10, not 110, so the half-height is 1.

A window whose every instant is masked adds nothing: no instant is checked, passed or failed,
whatever the output does. `when` remains valid with every tolerance kind.

**47. A refused frame under tolerance: unchanged for vector sets.** A frame-class refusal fails
its scenario (exit 1) with one `frame-refused` record, and a run-class refusal is `run-refused`
(exit 2), whatever the windows' forms (decision 26). A `within` window cut by the refusal is
compared over its ticks before the refused one; both series end at the same tick, so the
envelope's precondition still holds, and a window with no tick before it adds no instant.
Commissioning has its own rule, that note's decision 28: there an engine refusal is an error.

**48. Work: the instant budget, and each window inside `CompareLimits`.** A `within` window's
ticks count toward `max_total_instants` exactly as an `equals` window's do, mutants included. A
`within` window with more ticks than `CompareLimits` allows for the set's envelope (1,048,576
for `funnel`, 32,768 for `aligned-grid`) is `too-many-points`, at bind in the budget step,
straight after `too-many-instants`: arithmetic on the clock and the window, before any load but
the subject's first. Bind applies the port's own limit, so the comparison's `too-many-points`
is never reached. Three refusals can only be met while comparing, and all three come from the
self-enclosure call, which sees the reference and never the output: the port's 2^28-unit
loop-removal work bound (`work-limit-exceeded`), a reference funnel defines no result for
(`loop-removal-undefined`; an `ltolx` above 1 is the usual cause and is refused at load), and
a reference outside its own envelope or with bounds past 2^1000. Each is `compare-refused`: an
error with no receipt (exit 2). The second call, with the output, uses the same reference and
tolerances and a test decision 45 has kept in range, so it cannot refuse; if it did, that is
`compare-refused` too, a defence no loaded set reaches, like `window-uncovered`. Without a
`when` the reference depends on the file and the clock alone, so a refusal is a property of
the vector set. With a `when` it also depends on the mask's signals, and a mutant whose mask
differs can be refused where the subject is not: that is an error on the mutant's run, as a
run-class refusal is.

*(As ruled by the owner on 2026-11-21 and landed in GitHub #741.)* `aligned-grid` tests every
grid point against every rectangle, so a window's comparison costs its ticks squared, and the
instant budget alone admitted hours of it (two scenarios of 4,096 windows of 32,768 ticks are
2^28 instants and 2^43 units). A run is therefore also held to
`VerifyLimits::max_total_aligned_grid_work`: `(1 + mutants)` times the sum, over the tolerance
windows of an `aligned-grid` set, of each window's ticks squared, at most 2^32, lowerable only,
refused as `too-many-points` (place `scenarios`) at the same step, after every window's point
cap. 2^32 admits four windows at the 32,768-point cap, or fourteen days at 5 s. The worst case,
measured end to end in a release build on arm64 at exactly 2^32 units: any nonzero `x`
tolerance gives each rectangle three grid points, tripling the grid, so the cost is about
2.25 ns per unit, and the largest admitted run took about 10 s (4,096 windows of 1,024 ticks
with `atolx` 0.3: 9.7 s; four windows of 32,768 ticks: 7.2 s; 3.1 s and 2.4 s with a `y`
tolerance only). `funnel` needs no such bound: its cost at its cap is linear, a 1,048,576-tick
window running end to end in 0.16 s in a release build.

**49. File-backed series have their own issue.** An input and `of` take a constant or a step
list. A file-backed series is #685, after the commissioning sources (#660) and outside the M3
closeout: it needs the CLI to resolve and bound more files and changes the load-byte budget,
and no vector in this repository or the library has one. *(Ruled by the owner, 2026-11-20.)*

**50. The workspace version** *(ruled by the owner, 2026-11-20, on issues #656, #657, #663 and
#671).* The first PR that changes the bytes or meaning of `oce/vectors/v1` or `oce/receipt/v1`,
the tolerance build (#684) or the commissioning receipt in #663, whichever merges first, bumps
the workspace on `development` from 0.5.0 to 0.6.0 and re-blesses every version-bearing golden.
For an additive change, the "previous layout is refused" test of standing rule 10 is: an
artefact carrying engine version 0.5.0 is refused by 0.6.0 with `EngineVersionMismatch`. The
second of the two PRs, and the closeout (#671), bump nothing. Neither tag changes: the keys and
the mode arrive in place, and nothing reads an older shape. An 0.5.0 `oce verify` refuses a
file that uses the keys as `unknown-key`, and the receipt's `engine_version` tells the two
readings of the one tag apart. *(2026-11-21: the bump has landed, ahead of all of these, with
issue #683. An Integer bound to a Real parameter is held as a Real from 0.6.0 on, which moves
content ids and blob bytes; `crates/oce-api/tests/engine_0_5_0_artefacts.rs` is the test that a
0.5.0 blob and a 0.5.0 snapshot are refused. So none of the PRs named here bumps.)*

## Where the tree overrules the outline

- **`description`.** The outline's field list omits it; both in-repo files and the library
  contract carry it per scenario. It is an optional field.
- **Steps after the horizon.** The outline infers that `Grid` stops at the last sample time.
  Confirmed in `grid_step`, and the converse matters too: a step after the horizon extends the
  run. Hence `step-after-horizon`.
- **Output name resolution.** There is no replay rule for outputs to reuse: `resolve_target` is
  private and input-only (decision 6).
- **`block` is a class.** The outline's "matching `block` exactly" cannot pick an instance
  (decision 12).
- **`oce-author`'s reader.** Not only outside the stated dependency set: private, and one of two
  strict readers in that crate (decision 2).
- **Sorted keys.** The canonical writer the outline points at does not sort (decision 16).
- **Enum class paths.** `oce_api::enumeration_class_path` exists (GitHub #488), while
  `oce-replay`'s docs and canonical bytes still say the facade has no lookup. That is #465's
  remaining half.
- **A Real `>=`.** The catalog has `Reals.Greater`, `GreaterThreshold`, `Less` and
  `LessThreshold` only, so the outline's "`>` made `>=`" mutant is two blocks, not a class swap.
- **Mutant location.** The outline puts mutants under `oce-verify`'s fixtures and names them by a
  path relative to a vector file that lives under `oce-api`'s. Both cannot hold without `..`
  ([Fixtures](#fixtures)).
- **Stdout on exit 1.** `Outcome::document` implies exit 0 today (decision 34).
- **Output types.** The outline held that #460 was not needed because expectations could be typed
  "from the trace's columns or `Engine::point_list`". Nothing types an output before the first
  accepted frame, and binding and mutant validation both need it then (decisions 7 and 27).
- **`.cxf.json`.** `oce-cli`'s `form_of` reads every `.json` as the wire form (decision 34).
- **Parameter edits are order-dependent.** `set_param` checks class rules against the current
  table, which the outline's "applied through halt, `set_param`, resume" leaves open (decision
  14). *(Settled 2026-12-26, issue #1370: one call makes all edits, so no order counts.)*
- **Numeric `equals`.** The outline's "31 Real `equals` windows" came from a stale clone. At
  `124427b` 45 windows carry a non-Boolean `equals`, all in one routine; no fault vector has one.

## Dependencies and sequencing

1. **Format and engine versions (#509).** The receipt carries `oce/receipt/v1`, the
   `oce:canon1:` id and the engine version (decision 33); the trace uses `TRACE_VERSION = 1`.
   The verifier takes no state snapshot. Golden receipts pin the engine version in their hash.
2. **#460 moves into M3**, as a core PR before part 2: `FrameSlots::output_types()` in slot order.
   Part 2's binding and part 3's boundary comparison both read it. It was headed for M6 until the
   ruling of 2026-11-09.
3. **Part 1 of 4, the format.** The `oce-verify` scaffold, strict reader, canonical writer,
   `spec_id`, limits, error codes, pinned schema, and the in-repo rewrite. `mutants` is not yet a
   key. It touches `crates/oce-api/tests` and `Cargo.lock`, so it runs the determinism lane.
   *(Landed in GitHub #541.)*
4. **Part 2 of 4, replayer and receipts.** Binding, the public name rule in `oce-replay`,
   parameter edits, the run, exact comparison, the header and vector body, `receipt_id`, golden
   receipts for pass, fail and `no_data`, chunk-size independence.
   *(Landed in GitHub #558.)*
5. **Part 3 of 4, mutant mode.** The `mutants` key in place, validation, the score, the receipt
   section, the AHU-0016 fixtures. Between parts 2 and 3 a set that lists mutants is refused, not
   replayed without them.
   *(Landed in GitHub #565.)*
6. **Part 4 of 4, `oce verify`.** The verb, codes, `oce vocab`, golden transcripts, README and
   CHANGELOG.
7. **Follow-ups, cut with the four:** `oce check`; "vectors: assert named state"; a run-time
   warning code and instance path on `AssertEvent` (facade); a shared strict-JSON reader.
8. **#465** (replay's Enum columns) lands before an Enum boundary port can appear in a vector;
   until then the typed refusal stands, so it blocks nothing.
9. **Tracking items 6 and 7** add `within`, `of`, `when` and file-backed series in place.
   *(2026-11-20: the envelopes are #655, the tolerance windows #684, which depends on it, and
   file-backed series #685, after the commissioning sources of #660.)*
10. **Beside this work, not blocked by it:** `oce id` (#513) and `oce import` (#514); #517
    re-vendors the two rules after the library renames them, and re-makes the receipts and mutants
    with them. **After it, in M3b:** the registry index and `oce fetch` note (#515) and the
    release-gate replay of the library's corpus (#516); library side,
    jscott3201/open-control-library#105 to #108.

## Test plan

- **Reader.** Each bound accepted at the limit and refused one past; one refusal per code in the
  table, pinned by code; load, write, load is a fixed point; the two older schema tags refuse;
  canonical numbers at `1e-4`, `1e16`, `-0` and `-0.0`.
- **Clock and windows.** `{ step 0.1, horizon 4.3 }` accepted; a horizon one ulp off the cadence;
  a window touching a tick at each bound; a window between two ticks; a step time on, between and
  after ticks; `at_s` on and off the cadence; the tick bound.
- **Binding.** Exact path, unique suffix, ambiguous, unknown, doubled and unsupplied names for
  inputs, outputs and parameters; every value-typing rule, `-0`, `1.0` on an Integer port and an
  integer token past 2^53 on a Real port included; an `equals` of the wrong type refused before a
  frame runs.
- **Parameters.** Two spellings of one path; a scenario overriding the set by another spelling;
  raising and lowering both hysteresis thresholds; an edit no order admits; the receipt's order.
- **Verdicts.** Golden receipts for pass, fail and `no_data`; a diagnostic-only scenario; a
  refused frame mid-scenario giving exit 1 with later windows uncounted; `receipt_id` equal across
  runs and chunk sizes and unchanged by `timings`; `-0.0` and a NaN output in a failure.
- **Mutants.** Caught, survived and `not_run` with their goldens; an identical mutant, a boundary
  that differs by one path and by one output type, and an unloadable mutant each an error with no
  receipt; the byte bound.
- **CLI.** A transcript per exit class; `--out` atomic write and nothing written on exit 2;
  `rule.cxf.json` read as CXF; a mutant path with `..` refused; both exit-only flags leaving the
  receipt bytes unchanged.
- **Tolerance windows** *(added 2026-11-20)*. A window at each tolerance kind alone; a one-tick
  window; an `of` step on a tick and between two, and one after `to_s` refused; `within` on a
  Boolean and on an Integer output refused before a frame runs; a NaN and an infinity in a
  `within` window failing the instant with the other ticks judged; a mask true, false and
  changing inside a window, for both forms; a `when` naming an input and one naming an output;
  every code of the tolerance rows once, pinned by code; `receipt_id` equal across chunk sizes;
  a mutant caught by `tolerance-exceeded`; the port's tick-grid measurement re-pinned on the
  windows of the two in-repo rules, under each envelope; the rounding case refused as
  `reference-outside-envelope` and passing with a `y` tolerance, with an `x` tolerance off the
  step, and under `aligned-grid`; an output of 2^1000 judged and the next binary64 above it
  failing its instant, as a NaN and an infinity do, with no run ending in an error for any
  output; an `ltolx` above 1 refused at load; each of
  `CompareLimits`' point caps at its limit and one past; the hand-derived exceedance of one
  window against the note's formulas; and, in whichever PR bumps the version, the 0.5.0
  artefact refused with `EngineVersionMismatch`.
- **Isolation.** The 46 fixture goldens and 422 provenance goldens stay byte-identical.

## Out of scope

- The registry and `oce fetch` (#515), the release-gate replay of the library's corpus (#516), the
  library re-stamp and "ids agree" (M3b); a batch mode such as `oce verify --all`.
- The envelope arithmetic and the funnel port (#655), commissioning (item 7), and series and CSV
  inputs (#685).
- Expected state; a run-time warning code; any change to `oce-api` other than #460.
- Writing traces to disk (`Trace::canonical_bytes` is not a published format) and a resumable
  `run_vectors` for the browser (M4).
- The old-id column of the content-id pin (`restamp.tsv` then, `pin.tsv` now) and the "library
  bundle v2" wording in the authoring, importer and content-id notes: the issue lists them, and
  they belong to #509 and M3b.

## Review rulings

**Before the draft.** The owner ruled on 2026-11-09, and the note states these without reopening
them:

- Every format and schema stays at revision 1 until 1.0.0, with no backwards compatibility. The
  vector format is one format, `oce/vectors/v1`, defined in place: no importer, no dual-read path,
  no mapping table. The in-repo fixtures and their reader are rewritten; the library converts its
  own corpus once.
- The six formats numbered above 1 are reset by #509.
- M3 closes on evidence this repository controls; the registry, `oce fetch`, the library re-stamp
  and "ids agree" move to M3b.
- Reference mutants are written in this repository. The standard is cited as ANSI/ASHRAE
  231-2026.

**The independent review** of the draft (2026-11-09) found six gaps, closed in the
note as it stands: output types had no bind-time source; the receipt had examples but no field
table; coverage was checked after a refused frame, contradicting decision 26; an invalid mutant
was both a receipt count and an exit 2; the clock rule floored a quotient and refused valid
horizons; parameter edits had no order. It agreed with the draft's ten recommendations, amended
three and added an eleventh.

**The owner's rulings** (2026-11-09, "accept all"): the eleven questions the draft put, each
decided as recommended, the review's amendments included.

1. **Real `equals` is exact, by bits** (decision 8). The unwritten `1e-9` slack is dropped. `-0.0`
   is not `0`; an integer token `-0` is the integer zero, and negative zero is written `-0.0`
   (decision 7). The library's 45 non-Boolean windows need exact literals or wait for `within`.
2. **Tolerance names are the commissioning note's** (`atoly`, `rtoly`, `ltoly`, `atolx`, `rtolx`,
   `ltolx`); `within` and `when` are unknown keys until the funnel port (decisions 9 and 10).
3. **Expected state is deferred** to a named follow-up; tracking item 4 loses the words
   (decision 13).
4. **Unexpected warnings are reported, not failed**, at load and at run time, with a set-level
   total beside the capped rows and an exit-only `--deny-warnings` flag (decisions 12 and 25).
5. **A frame-class engine refusal fails its scenario** (exit 1) with the refusal class; a
   run-class refusal is exit 2 (decision 26).
6. **The mutant score never gates `passed`**; `--require-mutants-caught` changes the exit code
   only (decision 30).
7. **Three hand-written AHU-0016 mutants, one a deliberate survivor**, under
   `crates/leverage/oce-verify/tests/fixtures/`, within standing rule 7 ([Fixtures](#fixtures)).
8. **Timings are zero by default**; `oce-verify` measures nothing and the CLI measures only under
   `--timings` (decision 31).
9. **`oce verify <VECTORS> --subject <FILE> [--out <DIR>]`**, the receipt on stdout, refusals as
   the `oce-report/1` report; a subject named `*.jsonld` or `*.cxf.json` is CXF, tested before the
   `.json`-is-wire rule; commissioning stays `oce verify --commission <SPEC>` (decision 34).
10. **The in-repo replay gate is an `oce-verify` test in the leverage lane**, reading the two rule
    directories in place; the library's corpus is M3b's (decision 19).
11. **#460 moves into M3**: `FrameSlots::output_types()` in slot order, a core PR ahead of the
    first `oce-verify` code, so outputs are typed before any frame runs (decisions 7 and 27).

**Three points the draft flagged**, ruled by the orchestrator within what the owner accepted
(2026-11-09):

- Pass-ordered parameter edits may refuse a table that only another order reaches. Kept, as a
  documented limitation with the code `param-refused` (decision 14). *(Gone 2026-12-26, issue
  #1370: only the final values are judged.)*
- The canonical real spelling's thresholds were written from memory of Rust's formatter. The
  paragraph is marked to be confirmed against the implementation, and the code's behaviour is
  written back into this note in that PR (decision 16). *(Confirmed in GitHub #541: both
  thresholds and the exponent spelling stand as written; the paragraph now says so.)*
- 256 parameters per map stands.

### Part 2's readings

*(Added 2026-11-10, with GitHub #558, issue #520.)* Building the run (part 2) needed ten
readings where this note was silent. The owner ruled on readings 2, 7 and 8 and on the
refusal-slot question below; the independent review of GitHub #558 found the other seven
consistent with the note. They are normative from here, so parts 3 and 4 inherit them.

1. **`replay-failed` causes.** The table's five causes stand. `source` is `ReplayError::Source`.
   `engine-setup` is everything `Replay::new` refuses, every facade setup call that fails after a
   successful load (a scenario's fresh load, `content_id`, `input_definitions`, `frame_slots`, the
   parameter `halt` and `resume`, a refusal of `set_params` that is not about the edits), and
   every replay error the table does not name.
2. **`param-refused`'s class** *(confirmed by the owner).* The closed table `param-range`
   (`ParamRefusalCause::Range`: outside the declared bounds, or a class rule such as
   `uLow <= uHigh`), `param-type` (`ParamRefusalCause::Type`) and `param-structural`
   (`ParamRefusalCause::Structural`), carried as the refusal's cause. Any other refusal of
   `set_params` is `replay-failed` with `engine-setup`. *(Amended 2026-12-26, issue #1370: the
   causes of one list. Before, it named the `OcError` variants of `set_param`, which a list of one
   edit still gives.)*
3. **A frame replay refused for a missing input** (`RefusalCause::MissingInput`) has no
   `EngineRefusal` class for a `frame-refused` record. It cannot happen: every vector input is a
   step list from `t = 0`, which is always current. If it did, it is `replay-failed` with the cause
   `source`, never a verdict.
4. **One scenario's ticks past the replay limits.** A scenario whose `N + 1` ticks pass the replay
   limits' `max_frames` is `too-many-frames` at bind, beside the total budget, since
   `ReplayError::TooManyFrames` has no cause in the table.
5. **`window-uncovered` is also a bind-and-run code**: the one word the two code lists share, for
   one refusal whichever stage finds it.
6. **`VectorInputs` has no `mutants` field until mutant mode.** Supplying a mutant without a
   listing is `mutant-unlisted`, a part-3 code, so part 3 adds the field in place.
7. **Warnings match one to one** *(ruled by the owner).* A diagnostic expectation takes one
   warning, and a warning is taken by at most one expectation. Every warning no expectation took is
   unmatched: it is listed, counts in `warnings_total`, and `--deny-warnings` counts it. The
   pairing maximizes cardinality in each executed tick/class/code group. Among maxima it first
   prefers matching expectations in descending number of optional selectors, then declaration
   order. With that matched-bit vector fixed, minimize emission ordinals in the same order.
   Equally specific path-only and message-only expectations therefore tie by declaration order.
   `max_total_pairing_work` (default and ceiling 33,554,432) spans the subject and all scored
   mutants. Charge one unit per candidate row examined, per search enqueue (root included),
   per successful expectation visited to freeze its ordinal, and per assignment, including
   tie-break retries. At the limit the result stands; the next unit refuses the comparison
   (`compare-refused`, cause `work-limit-exceeded`) with no receipt. Generate candidates on
   demand; groups, assignments and the reusable search queue are linear in rows plus expectations.
8. **`param-refused` is found at bind** *(ruled by the owner).* Binding tries every scenario's
   effective edits, in file order, on a fresh engine as decision 14 says, before any
   frame of any scenario runs. *(Amended 2026-11-11, work-budget ruling 7: each distinct effective
   edit list is tried once, in the order of the first scenario that has it. That scenario is the
   one a refusal names either way, so no refusal or receipt byte changes.)* The run applies the
   same edits to the scenario's own fresh engine in the same way. For part 3: a mutant's run
   applies the same edits; a mutant whose class rules refuse an edit the subject admits is an
   invalid mutant, found at bind *(ruled 2026-11-11; [part 3's readings](#part-3s-readings))*.
9. **Bind order.** Load, then the boundary ports (an Enum or String port, judged before any name
   because it is a property of the subject alone), then the set's `params`, then each scenario in
   file order (its inputs, the inputs it does not supply, its expectations, its `params`), then
   the parameter trial (reading 8), then the frame budget. The first refusal wins. *(2026-11-11,
   owner ruling with part 3: the mutants are validated after the frame budget; see
   [part 3's readings](#part-3s-readings). Amended 2026-11-11, work-budget ruling 6: the four
   budgets, the frame budget first, come after the names and values and before the parameter
   trial, so an over-budget set is refused even when the subject would refuse its edits.)*
10. **API beyond the sketch.** `Receipt::computed_receipt_id`, the closed `ReceiptValue`
    (Real, Integer or Boolean) a receipt records, `ENGINE_REFUSAL_CLASSES` and
    `engine_refusal_class`, `MAX_LOAD_WARNINGS`, and `VerifyError`'s `path`, `candidates`, `cause`
    and `diagnostic_codes`. A `chunk_frames` of zero is read as one.

**The refusal's slot** *(ruled by the owner).* A `frame-refused` record is always kept. When a
frame was refused, the failure list keeps its last slot for that record, so earlier mismatches
never push it out; `failures_total` is unchanged. With a cap of zero no record is listed.

Two points the review raised are left as they are and tracked: the receipt does not record the
caps it was written under (#563), and nothing bounds the total work of a run, instants and subject
loads included (#561, which part 4 waits for). *(2026-11-11: the second is closed by the
[work-budget note](vector-work-budget.md), built in GitHub #570. 2026-12-01: the first is
closed by pinning the caps, owner ruling of 2026-11-28, issue #563; see [The
receipt](#the-receipt). A receipt cannot have the zero cap considered above.)*

### Part 3's readings

*(Added 2026-11-11, with GitHub #565, issue #521.)* Mutant mode needed owner rulings and some
readings where this note was silent. The rulings (each marked "ruled by the owner") are
normative. The readings are marked for the owner to confirm, and each says whether overruling it
would change behaviour.

**A mutant that refuses a parameter edit the subject admits** *(ruled by the owner, 2026-11-11).*
It is an **invalid mutant**, found **at bind**, before any frame runs: an error with no receipt,
`mutant-param-refused`. The error carries the mutant (its subject is `mutants[i]`), the
parameter's canonical path, and a cause: `param-range` (its class rules refuse the value),
`param-type` (it has the parameter with another type), `param-structural` (structural in the
mutant) or `param-path-unknown` (it lacks the parameter). Each distinct effective edit list is
tried once per mutant on a fresh engine of it, as decision 14 says. The order is fixed:
mutants in file order, after each one's load, boundary and content id; for each mutant, the
lists in the order of the first scenario that has each. Two lists are one when they name the
same paths in the same order with values of the same kind and bits. A set with no edit needs no
trial. *(Corrected with issue #748.)* A mutant can no longer give `param-structural` for an edit that
its subject admits. The engine refuses to load a block that carries a parameter its class does not
declare (`unknown-parameter`: `subject-load-failed` for the subject, `mutant-load-failed` for a
mutant), and no parameter name is settable on one class and structural on another.
`tests/mutant_validation.rs` pins the refusal of the subject, and the cause on the subject's own
edit, beside the other three causes. The spelling
`param-path-unknown` reuses the bind code for a key that names no parameter *(accepted by the
owner, 2026-11-11)*.

**The frame budget runs before the mutants** *(ruled by the owner, 2026-11-11).* The budget is
arithmetic on the listed count, `(N + 1) * scenarios * (1 + mutants)`, so it is checked before
any mutant's bytes are judged, loaded or given an edit: a set over the budget is
`too-many-frames` whatever its mutants hold, and loads none of them. Bind order (part 2's
reading 9) becomes: load, the boundary ports, the names and values, the parameter trial, the
frame budget, then the mutants (reading 1). *(Amended 2026-11-11, work-budget ruling 6: the four
budgets, the frame budget first, now come before the parameter trial, and the mutants after
both.)*

**Mutant paths that alias one file** *(ruled by the owner, 2026-11-11).* The format's path rule
stays as it is (decision 28: `/`-separated, no empty, `.` or `..` segment, no backslash). Part 4's
CLI, which resolves the paths, must resolve each one, require the resolved file to stay inside
the vector file's directory (which also catches a symbolic link out of it), and refuse two
listings that resolve to one file. A lexical rule in the format would not catch every alias:
drive prefixes, case twins, a trailing `.` or space, Unicode normalization twins and device names
all pass it. Issue #522 carries the requirement.

1. **Validation order** *(for confirmation; changes which code wins when a run has several
   defects).* After the subject's own checks, its `param-refused` included, and the frame budget
   (the ruling above). *(Amended 2026-11-11: after the four work budgets and then the subject's
   `param-refused`; [work-budget note](vector-work-budget.md), ruling 6.)*
   - The bytes given, in the order given: a path the set does not list is `mutant-unlisted`, a
     path given twice `duplicate-mutant` (reading 2). Of two such defects, the one given first
     wins.
   - The mutants listed, in file order: one with no bytes is `mutant-missing`.
   - The bytes together, against `max_mutant_bytes`, before any mutant loads.
   - Each mutant in file order: load, boundary (first differing port named), content id, then
     the edit lists, so mutant 0's edit lists are tried before mutant 1 loads.

   `tests/mutant_validation.rs` pins each of these orders.
2. **Bytes given twice under one path** are `duplicate-mutant`, the load code's word for the
   same refusal *(for confirmation; changes the code a misuse gets)*.
3. **A caught mutant's `failure`** is the catching scenario's first failure in record order,
   whatever `max_recorded_failures` is *(for confirmation; changes the receipt only under a
   lowered cap)*. It is computed with two slots, so a refused frame's reserved slot never hides
   an earlier mismatch. *(Since issue #563 the receipt's cap is pinned at 16, so no lowered
   cap remains.)*
4. **Error subjects.** `mutants[i]` names a listed mutant, `mutants` the bytes as a whole, and
   `mutants[i].scenarios[j]` a run refusal on a mutant *(naming only)*.
5. **The load codes' order.** `too-many-mutants` sits after `too-many-expectations`, the table's
   order, and the two path codes come last. That moves later codes in `VECTOR_ERROR_CODES`, which
   `oce vocab` (part 4) will list *(order only)*.
6. **Settled by this note, recorded for parts 4 and on:**
   - a `no_data` subject is not a pass, so its section is `not_run`;
   - a scenario that checks nothing on a mutant is not a failure;
   - `"mutants": []` writes no section;
   - a mutant's warnings and frames are not recorded;
   - the frame budget counts every mutant as if it ran every scenario *(2026-11-11: so do the
     instant, load-byte and byte-frame budgets, which also count every supplied mutant's bytes)*;
   - *(2026-11-11)* a mutant that differs from the subject only where the set's own edits
     overwrite it (the edited value baked into the mutant) is valid, since its content id
     differs, and survives, since every scenario runs it with the subject's values: the vectors
     override the defect, and the score reports it as a survivor.
7. **Left to part 4's CLI, which resolves the paths** *(not built here; `oce-verify` opens no
   file; ruled 2026-11-11, see "Mutant paths that alias one file" above)*.
   - A path segment holding `:` (a Windows drive prefix such as `C:`) passes the load rules.
   - Two paths that differ only in case are two mutants, and may name one file on a
     case-insensitive file system.
   - The CLI refuses both by resolving each path, not the format by a lexical rule.
8. **A caught mutant's record is an invariant** *(2026-11-11, review of GitHub #565)*. A scenario
   that fails on a mutant always leaves a record under the two slots of reading 3. One that
   failed and kept none would be refused, `replay-failed` with the table's catch-all cause
   `engine-setup`, never counted as a survivor: a defence no loaded set reaches, like
   `window-uncovered`.

### Part 4's readings

*(Added 2026-11-11, with GitHub #573, issue #522.)* The `oce verify` verb needed four owner
rulings where this note was silent, and some smaller readings. The rulings are normative.

**`--timings`** *(ruled by the owner, 2026-11-11).* `run_vectors` takes `VerifyOptions::timings`
as input and writes it into the header, so the CLI has one call to time and `oce-verify` measures
nothing (decision 31). The CLI sets the header's `timings` after the call:
- `load_ms` is reading every file, plus emitting a text or wire subject;
- `run_ms` is the whole `run_vectors` call: binding, every run and every comparison;
- `compare_ms` stays `0`, because comparing cannot be timed apart from running outside the
  library.

`receipt_id` never covers `timings`, so the id is the same with and without the flag. A hook that
times the phases inside `oce-verify` would be a later change to decision 31.

**A refusal in the report** *(ruled by the owner, 2026-11-11).* An `oce-report/1` error is
`{ "code", "detail", "span" }`. A `verify` refusal adds optional keys, each written only when it
has a value:
- `at`: the place it is about, such as `scenarios[0].inputs.u`, `mutants[2]`, `subject` or `line
  2 column 1`. *(Amended 2026-11-11, owner ruling on the review of GitHub #573: the key was first
  built as `subject`; it is `at`. In a `verify` report the top-level `subject` is the subject
  file's path, so one key means one thing.)*
- `path`: the canonical path it concerns;
- `candidates`: an ambiguous name's matches, in their order;
- `cause`: a value from one of `oce-verify`'s closed tables;
- `diagnostic_codes`: the engine's codes for a subject that did not load.

The schema is changed in place and stays `oce-report/1`. The key set is pinned by a test over
every golden report, and each key by a run that produces it.

**Mutant paths: the codes** *(ruled by the owner, 2026-11-11).*
- A path that resolves outside the vector file's directory, through a symbolic link or a Windows
  drive prefix, is a new CLI code: `mutant-outside-directory`.
- Two listings that resolve to one file reuse `duplicate-mutant`: one mutant listed twice is one
  refusal, whichever stage finds it.
- A mutant file that cannot be read gets the tool's existing codes (`not-found`, `not-a-file`,
  `read-failed`, and `input-too-large` from its metadata), with `subject` set to `mutants[i]` and
  the listed path in the detail.
- The mutants' bytes together over `max_mutant_bytes` (64 MiB) are checked from metadata before
  each is read, and reuse `too-many-mutant-bytes`.
- Resolution only: there is no lexical portability rule. On Unix `C:` is an ordinary directory
  name inside the vector file's directory, and on Windows it leaves that directory and is refused.

**Mutant paths: one file** *(ruled by the owner, 2026-11-11).* One file is one (device, inode) on
Unix and one canonical path on Windows.
- On Unix, case twins, Unicode normalization twins and hard links are caught wherever the file
  system folds them. On macOS, `canonicalize` keeps the spelling it is given, so only the inode
  shows that `Mutant` and `mutant`, or a composed and a decomposed `é`, are one file.
- On Windows, the final path folds case and a trailing dot or space. std has no stable file index
  there, so hard links are not caught on Windows, a limit the test states.
- No dependency is added.

*(Superseded on Unix by issue #758.)* The rule for users is
[Reading a file a document names](../../crates/leverage/oce-cli/README.md#reading-a-file-a-document-names):
on Unix the CLI opens the canonical path component by component from the directory's handle and
follows no link, so the first point under "What remains" no longer holds there. Windows still opens a
file by its path, as described here.

Each mutant is opened once:
- its canonical path is first checked against the canonical directory;
- its metadata is checked to be a regular file *before* the open, because opening a named pipe
  for reading blocks until a writer comes, and a socket or a device is no mutant *(amended
  2026-11-11, review of GitHub #573)*;
- after the open, the handle must be a regular file with the identity that was checked;
- its size and bytes then come from that one handle.

What remains:
- **A swap between the checks and the open.** Another writer in the directory can swap a path
  component for a link, which the open then follows, or the file for a named pipe, which the
  open then waits on. std offers no component-by-component open that refuses links. A
  non-blocking open does exist, `OpenOptionsExt::custom_flags` with `O_NONBLOCK`, but the
  constant differs by operating system and std does not export it without `libc`, so the open
  stays a plain one *(corrected 2026-11-11, second review of GitHub #573)*.
- **A hard link inside the directory to a file outside it** on the same file system is read. A
  hard link has no other path to resolve against the directory, so it is inside by every test
  the CLI can make *(added 2026-11-11, review of GitHub #573)*.
- **The vector file and the subject** are checked by metadata and then opened by path, the same
  window every `oce` command has. The same named-pipe swap applies there *(added 2026-11-11)*.
- **A file that grows** after its metadata is read is still bounded: the read stops one byte past
  the size allowed, and refuses.

**Smaller readings.** Each says whether overruling it would change behaviour.
1. **`--out DIR` must exist** and is never created. A missing directory is `write-failed`, and an
   existing `receipt.json` is replaced atomically. The report names the file `DIR/receipt.json`
   with a `/` on every platform *(changes behaviour)*.
2. **`-` is not stdin** for either path. A mutant path needs a directory to resolve against, so
   `verify` reads files only, and a file named `-` is just a file *(changes behaviour)*.
3. **A text or wire subject is bounded at its form's 4 MiB limit,** as `emit` reads it. A CXF
   subject is bounded at 8 MiB *(ruled by the owner, 2026-11-11: the per-form bound stands; see
   "Reads")*.
4. **`--require-mutants-caught` fails a set that lists no mutant** *(ruled by the owner,
   2026-11-11, on the review of GitHub #573)*. A set with no `mutants` key, or an empty list,
   exits `1` under the flag, so a gate that relies on the flag cannot pass because its mutants
   were deleted. A survivor still exits `1`. Without the flag, the same set exits as its
   verdict says, and no receipt byte changes either way. A `not_run` section cannot pass: the
   subject's own verdict is already exit `1`.
5. **Check order:** the vector file, then the subject, then each mutant in file order, then
   `run_vectors`. Within one mutant the order is *(amended 2026-11-11, review of GitHub #573)*:
   1. resolution;
   2. inside the directory;
   3. a regular file, from the path's metadata;
   4. the open;
   5. a regular file with the checked identity, from the handle;
   6. one file;
   7. size;
   8. the running total;
   9. the read.

   *(Changes which code wins.)*
6. **The report carries the subject's path as given** under the top-level `subject`, beside
   `input`, which is the vector file's. An error's place is `at`, never `subject` *(ruled by the
   owner, 2026-11-11)*.

### The receipt's engine version

*(Added 2026-11-12, with GitHub #621, issue #593.)* The review of GitHub #592 found that the
receipt's `engine_version` and the blob's engine version could differ on a pre-release build. Two
owner rulings settle it, and they are normative.

**`engine_version` is `oce_api::ENGINE_VERSION`** *(ruled by the owner, 2026-11-12).* Decision 33
is amended, not replaced: the field is the engine version spelled `major.minor.patch`, the one
every compiled-schedule blob and state snapshot header of the same build records, so one name has
one meaning. The descriptor's `oce-api-version` keeps a pre-release suffix and the blob drops it.
The issue's other option, renaming the field to say it holds the descriptor's version, is not
taken.

**No version bump for it** *(ruled by the owner, 2026-11-12).* The two sources spell the same
string at every version without a pre-release suffix, so nothing written by 0.5.0 changes bytes or
meaning: no golden receipt and no `verify_*` transcript moves, and standing rule 10 does not apply.

### Tolerance windows

*(Added 2026-11-20, issue #656.)* Decisions 9, 10 and 26 deferred the window semantics of
`within` and `of`, the `when` mask and the refusal rule under tolerance to the funnel work.
Decisions 38 to 50 settle them, in the order of the issue's thirteen questions (question *n* is
decision 37 + *n*). Decisions 1 to 37 are not reopened, and the envelope arithmetic is #655's.

**The owner's rulings** (2026-11-20). Three questions were put with their options, and each was
decided as recommended:

1. **The envelope's reference** (decision 38). The expectation, `of`, with no key; the receipt
   records `funnel_reference: "expectation"`.
2. **The envelope** (decision 41). An optional set-level `envelope` key, `funnel` when absent,
   with the self-enclosure check that refuses `reference-outside-envelope`.
3. **File-backed series** (decision 49). Their own issue, #685, after #660 and outside the M3
   closeout.

The same day the owner ruled on the workspace version (decision 50). Those four are the owner's
rulings. The other nine, decisions 39, 40 and 42 to 48, follow from decisions 8, 9, 10 and 26,
from the commissioning note or from #655. The owner was given the list and raised nothing, so
each stands as written; none is recorded as a ruling.

**Measured, not assumed.** Whether the faithful funnel port encloses its own reference on a
vector's grid was open when the owner ruled. `oce-conformance` records why its envelope is not
a corner construction: that one "can reject a bit-identical trace when `atolx` is large relative
to sample spacing" (`crates/oce-conformance/src/funnel.rs:112`). The port measured it for
funnel's construction (GitHub #687, `crates/leverage/oce-verify/tests/funnel_tick_grid.rs`),
and decision 41 states the result: no leak on a tick grid, and one rounding case with a known
trigger and three remedies. So `reference-outside-envelope` is a narrow refusal, and the
default envelope is not reopened. The build (#684) re-pins the measurement on the windows of
the two in-repo rules, citing the port's test, before it writes the reader; a window of those
rules refused under `funnel` with an ordinary tolerance would contradict the measurement, and
the build then stops and reports on its issue.

**Readings added in review** *(2026-11-21, the review of GitHub #682)*. None reopens a ruling.

- **No output can turn a run into an error** (decisions 45 and 48). The port refuses a
  comparison whose error overflows (`non-finite-envelope`,
  `crates/leverage/oce-verify/src/compare_error.rs` in GitHub #687). An output above 2^1000 in
  magnitude is treated as a non-finite one, and a reference whose bounds pass 2^1000 is
  refused by the self-enclosure call, so the port never sees a difference that overflows.
- **The self-enclosure check is one more call of the envelope,** the reference against itself,
  after masking; the judgement is a second call ("The vector format").
- **`ltolx` above 1 is `invalid-tolerance` at load,** where it is knowable, and
  `loop-removal-undefined` stays a cause of `compare-refused` for what load cannot see.
- **The header table here is the one definition** for both kinds of receipt, and
  `funnel_reference` is a body field here and a per-output field in commissioning.
- **Shared items.** `ComparisonMode::Tolerance`, the envelope fields of `Comparison`,
  `compare-refused` and `too-many-points` are also the commissioning receipt's (#663).
  Whichever of #684 and #663 merges first adds each, and the second finds it in place.
  `FUNNEL_VERSION` and `ALIGNED_GRID_VERSION` both come from the funnel port (#655).
- **Non-finite output.** Why a vector window and a commissioning output treat it differently
  (decision 45).

**What the decisions rest on,** checked on `development` at commit `71256f99`. A path that
starts `src/` or `tests/` is under `crates/leverage/oce-verify/`.

- **The reader.** An expectation is a closed object of six keys, and any other key is
  `unknown-key` (`src/decode.rs:359` to `372`). The error kind's own text names the three:
  "`within`, `of` and `when` are such keys: refused, never ignored" (`src/error.rs:61`), a test
  holds each refused in every object (`tests/closed_objects.rs:78`), and `oce vocab` says
  "(within, when: not yet)" (`crates/leverage/oce-cli/src/verify_codes.rs:33`).
- **The comparison** is exact for every type, a Real by its bits (`src/compare.rs:4`).
- **The receipt.** `ComparisonMode` has the one variant `Exact`, and `Comparison` holds the mode
  and no envelope (`src/receipt.rs:46`, `:65`). `InstantCounts::masked` is "zero until `when`
  exists" (`src/receipt.rs:201`). A failure is one of three records (`src/receipt.rs:249`).
- **The trace.** A scenario's replay is built from `ReplayOptions::new`, whose trace keeps
  outputs only (`src/run.rs:337`; `crates/leverage/oce-replay/src/replay.rs:58`).
  `TraceOptions::inputs` retains one column per input when set (`replay.rs:29`).
- **The budgets.** Compared instants are bounded as `(1 + m) * sum(I_j)` against
  `max_total_instants`, checked at bind (`src/budget.rs:12`).
- **The envelopes.** `oce-verify` has no tolerance code. Issue #655 adds it as a pure module:
  `funnel` and `aligned-grid` over `Series`, the one type `Tolerances` with the six names of
  decision 9, `CompareLimits`, `CompareError`, and `FUNNEL_VERSION = "funnel@a12fa96"`. It
  refuses a non-finite sample, an empty series and mismatched endpoints.
- **The corpus.** The library has 45 windows with a non-Boolean `equals`, all in one routine
  (`airflow-setpoint`), and no file-backed series
  ([What exists today](#what-exists-today-checked-against-the-tree)). All 21 windows of the two
  in-repo rules are Boolean.

**What the build changes** (#684, which depends on #655):

- the reader, its shapes in `src/dto.rs` and the regenerated `schema/vectors.schema.json`, with
  the rows of `tests/schema_conformance.rs`; the canonical writer; binding, the budget step and
  the comparison; `ComparisonMode::Tolerance`, `Comparison`'s envelope and the writer, unless
  #663 has added them; the two code lists and `oce vocab`'s meanings;
- nothing in the funnel port: the two calls per window, the 2^1000 range and the cause table
  are the verifier's, over the port's public surface;
- the worked example of [The vector format](#the-vector-format) gains a `within` window and a
  `when`, and `tests/fixtures/note/worked_example.json` is copied from it again;
- golden receipts for a tolerance pass, a tolerance failure, a masked window and an all-masked
  `no_data` scenario, each `receipt_id` recomputed outside the crate;
- the two in-repo `vectors.json` files do not change, so their `spec_id` values do not move.

### The tolerance build's readings

*(Added 2026-11-21, with GitHub #741, issue #684.)* The build of `within`, `of`, `when` and
`envelope` landed as decisions 38 to 50 state. Where the note was silent it read as follows; the
first two are the orchestrator's readings of recorded decisions, put on the issue and not new
owner rulings, and the rest are the build's, each saying whether overruling it would change
behaviour.

1. **A boolean in `of` is `wrong-type`**, at the top level and in a step's `value` (decision 39:
   "a number or a step list and nothing else"). `of` is read as numbers only, so
   `value-type-mismatch` cannot arise for it; the schema's `Of` and `OfStep` say `number`
   *(changes behaviour)*.
2. **An integer token past ±2^53 in a tolerance or an `of` value is `integer-out-of-range`** at
   load, the rule a time already has ("Clock"), so an integer token never names a binary64
   other than the one it spells. An `of` step's `t` is a time position already. So
   `value-not-representable` cannot arise for `of` either *(changes behaviour)*.
3. **Load order.** The set's `envelope` is judged straight after the clock. In a window, the
   output name, its bounds and its ticks come first, then `within` (an empty one, then each name
   in the order `atolx`, `atoly`, `ltolx`, `ltoly`, `rtolx`, `rtoly`: negative, then `ltolx`
   above 1), then `of`, then `when` (empty, then an empty name). `too-many-when-signals` is a
   count bound, refused as the 17th name is read, at its line and column, as the other count
   bounds are *(order only)*.
4. **Bind order in a window:** the output, then what it checks (`equals` typed, or the
   discrete-output refusal and then each `of` value typed), then each `when` name in file order
   *(order only)*. A `when` name resolves against the inputs and outputs together by the one
   name rule; an input and an output never share a path in a loaded subject, and if they did
   the input would be kept.
5. **`too-many-points` counts the window's ticks as written**, all of them, whatever a refused
   frame later cuts; the first window in file order past the cap of the set's envelope is
   named, `scenarios[i].expect[j]` *(changes nothing a loaded set can show)*.
6. **The self-enclosure call reads, in this order:** a `CompareError` (its code as the cause),
   then a bound past 2^1000 (`non-finite-envelope`), then an error above zero at any instant the
   envelope reports (`reference-outside-envelope`). "A bound" is a `y` value of either bound
   curve: the errors the judgement reads are differences of `y` values *(changes which cause
   wins when two apply)*.
7. **`x` is the trace's time of each tick**, the grid's `k * step_s`, and `of` holds at a tick the
   value of its last step at or before that time *(no behaviour)*.
8. **An out-of-range output** carries the reference's value into the test series. Under either
   envelope an instant's error depends on the test's value at that instant only, so the value
   substituted changes no other instant; it only keeps a NaN or an infinity from the port, which
   refuses it (`non-finite-sample`). The judgement reads the error at each tick by matching the
   tick's bits in the error curve; a tick it did not report would be `compare-refused` with the
   cause `length-mismatch`, a defence no loaded set reaches *(no behaviour)*.
9. **A masked tick is counted only where it was compared**: ticks at and after a refused frame
   are neither masked nor checked *(changes counts under a refused frame only)*.
10. **The API beyond the sketch:** `Window::equals` is an `Option` (`None` for a tolerance
    window), with `Window::within` (`Within`: `tolerances`, `names`, `of`, `of_is_constant`) and
    `Window::when`; `OfStep`; `VectorSet::envelope`, `written_envelope` and `uses_tolerance`;
    `Comparison`, whose fields are private, built only by `Comparison::exact` and
    `Comparison::tolerance` and read by `mode`, `envelope` and `envelope_version` (from
    `Envelope::version`), so the tolerance mode always has an envelope and the exact mode never
    does; `Receipt::funnel_reference` and `VECTOR_FUNNEL_REFERENCE`, the body's field read off
    the header's mode rather than stored, so the two cannot disagree; `Failure::ToleranceExceeded`;
    `COMPARE_REFUSAL_CAUSES`; and `VerifyLimits::max_when_signals`, `VerifyLimits::compare` and
    `VerifyLimits::max_total_aligned_grid_work`.

**What moved.** No receipt of a set without a tolerance window changes a byte: its header is
still `{ "mode": "exact" }`, `funnel_reference` is absent, and `masked` was already written (as
zero). No `spec_id` of a set that writes none of the four keys moves; the two in-repo files and
their canonical goldens are unchanged. The published schema gains `envelope`, `when` on a window,
the `ToleranceWindow`, `Within`, `Of` and `OfStep` definitions. `oce vocab` gains the twelve
codes. The version needs no bump: the workspace is at 0.6.0 since GitHub #720 (decision 50).

**Measured.** The port's tick-grid result holds on the two in-repo rules
(`tests/tolerance_in_repo_rules.rs`, citing `tests/funnel_tick_grid.rs`): each of their 21
windows, and each scenario's windows joined over the clock, is inside its own envelope under both
envelopes at an `x` tolerance of none, one and two steps, with and without a `y` tolerance. The
rounding case is refused as `reference-outside-envelope` and admitted by a `y` tolerance, an `x`
tolerance off the step, and `aligned-grid` (`tests/tolerance_windows.rs`).


### The time axis of a window

*(Added 2026-12-01, issue #827.)* A commissioning comparison now hands its envelope seconds since
the window's start (issue #795; [the window-time note](funnel-window-time.md), ruled by the owner
on 2026-11-28), because funnel's equality is `1e-10` relative to the largest time it is handed
and so grew with a window's distance from model time zero: 100 s at `1e12`, where a trend equal
to the engine failed. The owner ruled that a follow-up covers the `within` windows, which hand
the envelope each tick's own time (reading 7 above); that issue asks for the offset a set can
reach to be measured before choosing between a shift and a stated bound. It is a bound:

- **A vector clock cannot reach the defect.** Its ticks are `k * step_s` for `k <= N`, and
  `N + 1` is at most 16,777,216 (`max_ticks`), so a window's largest time is at most
  `(2^24 - 1) step_s`, and funnel's equality spans at most `1e-10 (2^24 - 1)`, `1.68e-3`, of a
  step, whatever `step_s` is. Two ticks are never one point; #795's case at `1e12` s in 10 s
  steps spanned ten.
- **Measured** (`crates/leverage/oce-verify/tests/tolerance_window_time.rs`): 5,184 windows of 48
  ticks starting at ticks `2^10`, `2^20` and the end of the longest clock, on steps of 1, 0.1 and
  60 s, three signals, three traces against each (one tick late, noisy, flat), eight `atolx` from
  0 to 2.5 steps and four `atoly` and `rtolx` settings, under both envelopes, each against the
  same window moved to start at zero, which is what a shift would hand the envelope. Every
  self-enclosure outcome agrees. A verdict differs only at a tie that rounding decides on either
  axis: 103 ticks of the 248,832 where the test lies exactly on the band's edge (the error under
  `1e-8` of the reference's largest change per tick, on both axes), and 203 under `aligned-grid`
  on the 0.1 s step with an `atolx` of exactly one step, whose rectangle ends on the next tick
  (the class "an `x` tolerance that is not a whole number of steps" already avoids, decision
  41). Any other error moves by under `5.1e-9` of that change. End to end, late in a clock of
  2^16 ticks at 1 s and at 1e9 s steps, a trace equal to `of` passes and a five-tick pulse that
  `of` lacks fails, under both envelopes.
- **So a window is not shifted.** A shift would move no tie to the right side, and it would
  change `ltolx`, which here is a tolerance on the time since the clock's zero, which every
  scenario of a set shares; in a commissioning spec that zero is the spec's `time.origin`, which
  OBC §12 leaves open, the reason the shift there changed its meaning on purpose. No receipt
  moves. A change that admits a longer clock, or a time off the clock, re-opens this.
