# oce-verify

Verification over vectors: a vector set is a strict-JSON file of scenarios (a schedule of inputs
over one clock, and expectations over windows of it) to check against one loaded control sequence,
the **subject**. The reasoning behind the format is in the
[design note](../../../docs/design/vectors.md).

A vector run replays every scenario in both execution modes: a `pass` says that Reference gave the
expected outputs and that Checked, the mode a host runs by default, accepted every frame
([Both execution modes](#both-execution-modes)). A commissioning run is Reference alone, and its
receipt says so.

Three of four parts are in. **The format** (issue #519): the crate reads a vector set, checks
every rule that needs no engine, writes its canonical form and names it with a `spec_id`. **The
run** (issue #520): it binds a set to a subject, replays each scenario through `oce-replay`,
compares exactly and issues the receipt. **Mutant mode** (issue #521): it validates the
deliberately broken copies of the subject a set lists and scores which ones the vectors catch. The
`oce verify` verb builds on it.

The fourth part, tolerance mode, is in too. Its **envelope arithmetic** (issue #655) is a port of
LBNL funnel and the conformance harness's grid envelope, as a library surface
([Envelopes](#envelopes-funnel-and-aligned-grid) below). **Tolerance windows** (issue #684) ask
for it from a vector file: a window's `within` and `of` in place of `equals`, a `when` mask on
either window form, and the set's `envelope`; such a set's receipt says `tolerance`
([Tolerance windows](#tolerance-windows) below).

The commissioning verifier (OBC §12) is beside it.
[The readers of its two files](#the-commissioning-spec-and-the-point-mapping) take the test spec
`oce/commissioning-spec/v1` and the point mapping. `convert_unit`, over the closed unit table
`units/v1`, turns a trended reading into its CDL point's unit, and the discrete rules turn a cell
into its CDL point's type ([Unit conversion](#unit-conversion-unitsv1) below).
[The trend sources](#trend-sources) read a reference's `csv` and `combiTimeTable` files, convert
every cell, and merge the inputs on the union of their times into a `ColumnarSource`.
[A run](#running-a-reference) binds them to a sequence, replays it and compares its outputs.

It is a leverage crate: among `oce-*` packages it depends on `oce-api` and `oce-replay` only. It
opens no file, runs no clock, measures nothing and is not published.

```rust
use oce_verify::{VectorInputs, VectorSet, VerifyLimits, VerifyOptions, run_vectors};

let set = VectorSet::from_json_bytes(&vectors, &VerifyLimits::default())?;
let mutants = [("mutants/late_alarm.cxf.json", late_alarm.as_slice())];
let inputs = VectorInputs::new(&cxf).with_mutants(&mutants);
let run = run_vectors(&set, &inputs, &VerifyOptions::default())?;
println!("{}", run.receipt.to_canonical_json()); // `passed`, the body, `receipt_id`
```

## The format: `oce/vectors/v1`

```json
{
  "schema": "oce/vectors/v1",
  "envelope": "funnel",
  "clock": { "step_s": 60, "horizon_s": 1800 },
  "params": {},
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
        { "output": "yFault", "from_s": 360, "to_s": 1800, "equals": true },
        { "diagnostic": { "block": "CDL.Utilities.Assert", "code": "assert-condition-false", "message": "Both valves open." },
          "at_s": 360 }
      ]
    },
    {
      "name": "valve_follows_command",
      "inputs": { "htg_vlv_cmd": [ { "t": 0, "value": 0.0 }, { "t": 300, "value": 20.0 } ],
                  "clg_vlv_cmd": 0.0 },
      "expect": [
        { "output": "htg_vlv_pos", "from_s": 300, "to_s": 1800,
          "within": { "atoly": 0.5, "atolx": 60 },
          "of": [ { "t": 300, "value": 0.0 }, { "t": 360, "value": 20.0 } ],
          "when": [ "htg_enabled" ] }
      ]
    }
  ]
}
```

| Key | Required | Meaning |
| --- | --- | --- |
| `schema` | yes | exactly `oce/vectors/v1`; any other tag is `unknown-schema` |
| `clock.step_s`, `clock.horizon_s` | yes | ticks at `k * step_s` for `k = 0..=N`, where `N * step_s == horizon_s` exactly |
| `params` | no | parameter path to value, for every scenario; at most 256 entries |
| `mutants[]` | no | `path` (relative to this file: `/`-separated, no empty, `.` or `..` segment, no backslash, unique) and an optional `description`; at most 256 |
| `scenarios[]` | yes | `name` (not empty, unique), optional `description`, optional `params`, `inputs`, `expect` |
| `inputs` | yes | input name to a constant, or to a step list `[{ "t", "value" }]` from `t = 0` |
| `expect[]` | yes | a window (`output`, `from_s`, `to_s`, `equals`), a tolerance window (`output`, `from_s`, `to_s`, `within`, `of`), either with an optional `when`, or an instant (`diagnostic { block, code, instance_path?, message? }`, `at_s`) |
| `envelope` | no | `funnel` (the default when absent) or `aligned-grid`: the envelope every tolerance window of the set is compared under |
| `within` | with `of` | the six tolerance names `atolx`, `atoly`, `ltolx`, `ltoly`, `rtolx`, `rtoly`: each optional, at least one, finite and not negative, `ltolx` at most 1; an absent name is zero |
| `of` | with `within` | the expected signal: a number, or a step list `[{ "t", "value" }]` of numbers whose first `t` is `from_s`, strictly increasing, none after `to_s` |
| `when` | no | 1 to 16 names of Boolean inputs or outputs; a tick counts only where every one is true |

The format stays `v1` until 1.0.0 and changes in place. A key it does not define, or one of its
keys in any object but its own, is `unknown-key`: refused, never ignored, so no set is ever
checked with part of it skipped. `mutants` arrived in place with mutant mode, and `envelope`,
`within`, `of` and `when` with tolerance windows (issue #684).

**A value** is a number or a boolean, and keeps the kind it was written as: `1` is an integer
token, `1.0` and `1e0` are reals, `-0` is the integer zero and `-0.0` keeps its sign
([`Literal`](src/number.rs)). Nothing is typed here; which kind a port or parameter takes is
decided when the set is bound to a sequence. A string, `null`, a list or an object is never a
value, and an object is never an input (no series or file source in this format).

**Names** (inputs, outputs, parameter paths, a diagnostic's `block`) are kept as written and are
never empty; resolving them is the binder's work.

## What a load checks

`VectorSet::from_json_bytes` runs five stages and returns the first refusal:

1. **Bytes**: the length against `VerifyLimits::max_bytes` before a byte is examined, then UTF-8,
   then no byte-order mark.
2. **Strict JSON**, the whole text in one pass: syntax, the three profile bounds, repeated keys
   (compared after unescaping), control characters, non-finite numbers and integer tokens outside
   `i64`, at the first such place in document order.
3. **The tag**: a root `schema` string other than `oce/vectors/v1` is `unknown-schema` whatever
   else the document holds, so a foreign document is refused by name before its shape is judged.
4. **Shape**, in document order: every object is closed (`unknown-key`, `missing-key`), every
   value has the JSON type of its position (`wrong-type`; a list is never read as an object's
   members, and `null` is never a value), an expectation is exactly one of its two forms
   (`ambiguous-expectation`), the count bounds, and the integer range of a time.
5. **Rules**, in a fixed order (the clock, the set's `params`, then each scenario: its name, its
   `params`, its inputs in file order, its expectations in file order):
   - **the clock**: `step_s` positive, `horizon_s` not negative and **on the cadence**: some
     integer `k` gives `(k as f64) * step_s == horizon_s` under binary64 multiplication. `k` is
     found by rounding the quotient and testing `k - 1`, `k` and `k + 1`; a quotient is never
     floored (`floor(4.3 / 0.1)` is 42, while `43 * 0.1 == 4.3`). A quotient past the tick bound is
     `too-many-ticks` before any candidate is tested;
   - **step lists**: at least one step, the first at exactly `t = 0`, strictly increasing, none
     after the horizon. A step time need not be a tick;
   - **windows**: `0 <= from_s <= to_s <= horizon_s`, both ends included, holding at least one
     tick. Tick `k` is in the window when `from_s <= (k as f64) * step_s <= to_s`, decided from the
     tick's value: on a 0.1 s clock tick 3 is `0.30000000000000004`, so a window ending at `0.3`
     does not reach it. A loaded `Window` carries its first and last tick;
   - **instants**: `at_s` is a tick, by the cadence rule.

A time (`step_s`, `horizon_s`, `t`, `from_s`, `to_s`, `at_s`) is a binary64. An integer token
there must be within ±2^53 (`MAX_TIME_INTEGER`), the range in which every integer is a binary64,
so an integer token never names a time other than the one it spells; past it the refusal is
`integer-out-of-range`, and a larger time is written as a real. Negative zero reads as zero.

## Bounds

The values are the design note's ("Bounds", decision 35); the last column says what each is
measured against.

| Bound | Value | Refusal | Why this value |
| --- | --- | --- | --- |
| `MAX_DEPTH` | 8 levels | `nesting-too-deep` | the strict profile's: the format nests six levels, and two more let a misplaced value be reported as a wrong type, not as depth |
| `MAX_LIST_LEN` | 65,536 entries | `list-too-long` | the strict profile's; it is the bound on one input's steps (the library's longest list has 241) |
| `MAX_STRING_BYTES` | 4,096 bytes as written | `string-too-long` | the strict profile's |
| `VerifyLimits::max_bytes` | 4 MiB | `input-too-large` | the authoring forms' document bound; the library's largest vector file is 184 KB |
| `VerifyLimits::max_ticks` | 16,777,216 | `too-many-ticks` | `oce-replay`'s frame bound (`ReplayLimits::MAX.max_frames`), since one scenario is one replay; it is 2^24, far inside the range where a tick index is an exact binary64 |
| `VerifyLimits::max_scenarios` | 4,096 | `too-many-scenarios` | the bound on the receipt's scenario list; the library's largest set has 28 |
| `VerifyLimits::max_expectations` | 4,096 per scenario | `too-many-expectations` | the library's largest scenario has 12 |
| `VerifyLimits::max_parameters` | 256 per map | `too-many-parameters` | the longest list of edits, the set's and a scenario's together, is then 512 (note decision 14) |
| `VerifyLimits::max_mutants` | 256 | `too-many-mutants` | the bound on the receipt's mutant entries |
| `VerifyLimits::max_mutant_bytes` | 64 MiB, all mutants together | `too-many-mutant-bytes`, at bind, before any mutant loads | 256 mutants are never 2 GiB in memory; each one is also held to the engine's own `MAX_CXF_BYTES` |
| `VerifyLimits::max_total_frames` | 2^24 = 16,777,216 | `too-many-frames` | `(N + 1) * scenarios * (2 + mutants)` for the whole run, the subject once per execution mode, at bind's budget step; library v0.3.1's largest, `CHW-0002` with 7 mutants, counts 280,044 |
| `VerifyLimits::max_total_instants` | 2^28 = 268,435,456 | `too-many-instants` | `(1 + mutants)` times every window's ticks and every diagnostic, at the budget step; the library's largest set compares 41,488 (the work-budget note) |
| `VerifyLimits::max_total_pairing_work` | 2^25 = 33,554,432 | `compare-refused` with `work-limit-exceeded` | across the subject and all scored mutants: one unit per candidate examined, expectation enqueued, matched expectation visited to freeze its ordinal, and assignment; retries count in full |
| `VerifyLimits::max_total_load_bytes` | 2^30 = 1,073,741,824 | `too-many-load-bytes` | twice the subject's bytes, once per execution mode, and the supplied mutants', times `1 + e + s` (`e` distinct edit lists, `s` scenarios), at the budget step; library v0.3.1's largest, `HW-0011` with 12 mutants, counts 15,216,578 |
| `VerifyLimits::max_total_frame_bytes` | 2^40 = 1,099,511,627,776 | `too-many-frame-bytes` | `(N + 1) * s` times the same bytes, a frame weighted by the document that runs it, at the budget step; library v0.3.1's largest, `AHU-0023` with 9 mutants, counts 6,336,646,368 |
| `VerifyLimits::max_when_signals` | 16 names per `when` | `too-many-when-signals`, at load | a mask costs its names times its window's ticks; the note's work bound |
| `VerifyLimits::max_total_aligned_grid_work` | 2^32 = 4,294,967,296 | `too-many-points`, at the budget step | `(1 + mutants)` times every `aligned-grid` tolerance window's ticks squared: that envelope is quadratic in a window's ticks. Four windows at the 32,768-point cap fit. Worst case, measured in a release build on arm64 at exactly 2^32 units: an `x` tolerance triples the grid, about 2.25 ns per unit, and the largest admitted run took about 10 s (4,096 windows of 1,024 ticks with `atolx` 0.3: 9.7 s; four of 32,768: 7.2 s), where funnel at its 1,048,576-point cap takes 0.16 s, linearly (owner ruling of 2026-11-21) |
| `VerifyLimits::compare` | `CompareLimits::MAX` | `too-many-points` (a tolerance window past the cap of the set's envelope, at the budget step), else `compare-refused` with `work-limit-exceeded` | the limits each envelope comparison runs under: 1,048,576 points for `funnel`, 32,768 for `aligned-grid`, 2^28 units of loop-removal work |
| `VerifyLimits::replay` | `ReplayLimits::MAX` | `too-many-frames` (its `max_frames` against one scenario's `N + 1`, at bind), else `replay-failed` | the limits each scenario's replay runs under; the scenario's two traces share `max_trace_bytes`, and Checked gets what the Reference trace left |
| `MAX_RECORDED_FAILURES` | 16 per scenario | none: the list stops, `failures_total` keeps the count | the note's failure-record cap, pinned (owner ruling of 2026-11-28, issue #563) |
| `MAX_RECORDED_WARNINGS` | 16 per scenario | none: the list stops, `warnings_total` keeps the count | the note's warning-row cap, pinned (issue #563) |
| `MAX_LOAD_WARNINGS` | 64 | none: the list stops, `load_warnings_total` keeps the count | the note's load-warning cap |

Each is inclusive: at the bound a set loads or runs, one unit past it is refused with its own
code, never truncated; the three record caps stop a list and keep its total. The three profile
bounds and the three record caps are fixed: every vector receipt is issued at 16 recorded
failures and 16 recorded warnings, so its `receipt_id` depends on the subject and the set alone,
and a caller that keeps fewer shortens its own copy, outside the receipt (until issue #563 the
two were `VerifyLimits` fields a caller could lower, which changed the receipt's bytes and id). A
`VerifyLimits` field can be lowered, to zero included, and never raised: a value above its
maximum is read as the maximum (`VerifyLimits::effective`); each one either refuses a run or
leaves its receipt as the defaults issue it. The load bounds apply when a set is read;
`run_vectors` applies the run's, from `VerifyOptions::limits`.

**Loading** a set costs memory and work linear in the document: nothing is materialised per
tick (a clock at the tick bound costs what a clock of two ticks costs), a refusal stops where it
is found, and `tests/load_cost.rs` pins the factor with `allocation-counter`: at most 24 bytes
held per document byte for the densest shape the format has (a map of one-byte constants), 4 for
step lists and windows.

**Running** a set is not linear in the document. Its work grows with the frames it executes,
weighted by the bytes of the document that runs them, with the instants it compares and with the
loads it makes: one at bind, one per distinct edit list to try it, one per scenario to run it, on
the subject, once per execution mode, and on each mutant. The four budgets bound each of these as an upper bound, checked in
one step at bind before any load but the subject's first (the
[work-budget note](../../../docs/design/vector-work-budget.md)), and the sets of library v0.3.1 sit
59x or more under every default. **The budgets do not bound the time**, because none counts the
state that a frame touches, and Checked copies the state of every block on each frame. A 1.7 KB
subject with one `TriggeredMovingMean(n = 4000000)` took 2.2 s for 4,000 ticks in `release` on arm64
(0.01 s before the Checked run), and with a trigger that toggles, 2.4 s for 1,000 ticks in Reference
alone. A set of one scenario with 8,388,608 ticks of it is admitted: over an
hour at that rate, which is extrapolated and was not run. Issue
[#1329](https://github.com/jscott3201/open-control-engine/issues/1329) is to bound it. A run's
memory is bounded: it holds one
scenario's two traces at a time (unless `keep_traces` asks for all of them), and each expectation keeps
at most the cap of its own earliest failure records, so the receipt's size is bounded by the caps,
not by the number of ticks checked.

## The canonical form and `spec_id`

`to_canonical_json` writes one spelling per set: keys sorted by their UTF-8 bytes at every depth,
two-space indentation, one entry per line, `{}` and `[]` for empty ones, line feeds, one final
line feed, ASCII only (`\"`, `\\`, `\n`, and `\u` with four lowercase hex digits for anything
else, an astral character as its surrogate pair). Lists keep file order. An absent optional key
stays absent, and an empty `params` stays `{}`.

Numbers:

- an integer token is written as a decimal integer; `-0` is the integer zero and is written `0`;
- a real is written with the shortest digits that read back to the same binary64: in plain
  decimal with at least one fractional digit when it is zero or `1e-4 <= |x| < 1e16`, otherwise as
  `d[.ddd]e[-]N` with a lowercase `e`, no `+` and no leading zero in the exponent. So `0.0001`,
  `9.999999999999999e-5`, `9999999999999998.0`, `1e16`, `-0.0`, `5e-324`,
  `1.7976931348623157e308`. "Shortest" alone does not pick one string (`3e-324` through `7e-324`
  all read back to the smallest subnormal): of the shortest strings that read back, the one
  written is the closest to the exact binary value, `5e-324`. The layout is decided in this crate
  from the decimal exponent of those digits; goldens pin the bytes at both thresholds and at the
  subnormals, a test compares the result with Rust's own `{:?}` spelling, which follows the same
  layout rule, and another checks with exact integers that the digits are the shortest that read
  back and the closest of those.

`spec_id` is `spec:fnv1a128:` and the 32 lowercase hex digits of FNV-1a-128 over those bytes. Two
documents that differ only in spelling have one id; two that differ in the kind of a number (`60`
and `60.0`) do not. It is an identity, not a cryptographic digest.

A document need not be canonical to load. Loading the canonical form and writing it again gives
the same bytes. The canonical form itself loads again provided it is within the bounds: a
character outside ASCII is six bytes per UTF-16 unit when written, so a string near 4,096 bytes of
such characters canonicalises past the string bound, and a compact document near 4 MiB gains its
indentation.

## Error codes

Every refusal of a load is one `VectorErrorKind` with a stable kebab-case `code()`;
`VECTOR_ERROR_CODES` lists them, a build fails unless the list and the kinds agree, and
`tests/error_codes.rs` pins the list and produces each code from a document. A `VectorError` also
says where: a line and column for a refusal found in the text, a path such as
`scenarios[2].inputs.clg_vlv_cmd[1].t` for a rule. The code is the contract; the sentence is not.

| Code | Refuses |
| --- | --- |
| `not-utf8`, `byte-order-mark`, `json-syntax` | bytes that are not one strict JSON document |
| `input-too-large`, `nesting-too-deep`, `list-too-long`, `string-too-long` | a read bound |
| `duplicate-key`, `unknown-key`, `missing-key`, `wrong-type` | a closed object's shape |
| `non-finite-number`, `integer-out-of-range`, `control-character` | a lexical refusal; the second also an integer time, tolerance or `of` value beyond ±2^53 |
| `unknown-schema` | a `schema` other than `oce/vectors/v1` |
| `invalid-clock`, `horizon-off-cadence`, `too-many-ticks` | the clock |
| `too-many-scenarios`, `too-many-expectations`, `too-many-mutants`, `too-many-parameters` | a set bound |
| `duplicate-scenario`, `empty-name` | scenario names; an empty name in any name position |
| `step-list-empty`, `step-list-not-from-zero`, `step-times-not-increasing`, `step-after-horizon` | a step list |
| `invalid-window`, `window-outside-clock`, `window-uncovered` | a window |
| `ambiguous-expectation` | an expectation that is not exactly one of its forms: `equals` with `within`, `within` or `of` alone, a `when` on an instant |
| `unknown-envelope` | an `envelope` other than `funnel` or `aligned-grid` |
| `invalid-tolerance` | a `within` with no name, a negative tolerance, or `ltolx` above 1 |
| `of-not-from-window-start`, `of-step-after-window` | an `of` step list whose first `t` is not `from_s`, or with a `t` after `to_s` (an empty list and times that do not increase reuse the step-list codes) |
| `when-empty`, `too-many-when-signals` | a `when` with no name, or more than 16 |
| `unknown-warning-code` | a diagnostic cause outside the runtime warning registry; omitting `code` is `missing-key` |
| `instant-off-cadence` | a diagnostic `at_s` that is not a tick |
| `mutant-path-invalid`, `duplicate-mutant` | a mutant path that is absolute, has an empty, `.` or `..` segment or a backslash; a path listed twice |

The first fourteen are spelled as the authoring wire form's refusals are, so one word names one
refusal across the tools.

## Binding a set to a subject

`run_vectors(&set, &VectorInputs::new(&cxf), &options)` binds once, against the subject load,
before any scenario runs, and every refusal is an `Err` with no receipt, never a failed scenario.
In order, the first refusal winning:

1. **Load** the subject (`Engine::load_cxf`). A refusal is `subject-load-failed`, carrying the
   engine's `DiagCode` spellings (`VerifyError::diagnostic_codes`). Load warnings never refuse;
   their codes go to the receipt.
2. **The boundary**: an Enum input or output is `enum-port-unsupported` (until #465), a String one
   `unsupported-port-type`. No CXF document the engine loads has either today; unit tests pin both.
3. **Names and values**: the set's `params`, then each scenario in file order (its inputs, the
   inputs it does not supply, its expectations, its `params`). A name resolves by replay's one
   rule, `oce_replay::resolve_path`: the exact canonical path, or the one path that ends with the
   name at a `.` boundary (`#` is not a boundary). Inputs resolve against
   `Engine::input_definitions()`, outputs against `FrameSlots::outputs()`, parameter keys against
   `Engine::params()` sorted by path, each list indexed once (`oce_replay::PathIndex`), so a name
   costs a binary search rather than a scan of the list (issue #571). Every value is typed by what
   it lands on, never by its token: a Real takes a real token or an integer token within ±2^53
   (`-0` as `+0.0`, `-0.0` with its sign), an Integer an integer token only
   (`1.0` is refused), a Boolean `true` or `false`, a String or Enum parameter nothing. A
   scenario's `params` override the set's by resolved path, whatever either spelling was. The
   set's `params` are held once; each scenario keeps only its own map.
4. **The work budgets** (the [work-budget note](../../../docs/design/vector-work-budget.md)), in
   this order, the first exceeded winning; each counts every mutant as if it ran every scenario:
   - frames, `(N + 1) * scenarios * (2 + mutants)`, against `max_total_frames`, after one
     scenario's `N + 1` against the replay limits' `max_frames`;
   - compared instants, `(1 + mutants)` times every window's ticks and every diagnostic, against
     `max_total_instants`;
   - equivalent fresh-load bytes, `D * (1 + e + s)`, against `max_total_load_bytes`, with `D` twice the subject's
     bytes and every supplied mutant's, `e` the distinct non-empty edit lists and `s` the scenarios;
   - byte-frames, `(N + 1) * s * D`, against `max_total_frame_bytes`.

   Each product is taken in `u128` with checked multiplication, so a hostile count refuses and
   never wraps. The step is arithmetic on steps 1 to 3, so it runs before every other load: an
   over-budget set is refused even when the subject would refuse its edits, and it loads no
   mutant.
5. **The Checked load**: the subject again, in Checked execution. A subject that only Checked
   refuses is `subject-load-failed`, and the detail names the mode.
6. **The parameter edits**: each distinct effective edit list is tried once in each execution mode,
   in the order of the first scenario that has it, on a fresh child of that mode's seed as the run
   applies it (below), so a list that the engine refuses is `param-refused` here, at the first
   scenario holding it, before any frame of any scenario runs. The load bytes bound this work: a
   list stays within twice the load it is charged as, whatever its length. An edit that Reference
   admits and Checked cannot resume with is `replay-failed` with `engine-setup`.
7. **The mutants** ([below](#mutant-mode)): each one supplied, within the byte bound, loaded,
   held to the subject's boundary and content id, and given every edit list.

## The run

Each scenario starts a fresh engine from the pristine seed. Its parameter edits are applied in one
step (`Engine::set_params`) and judged only by the values that hold after all of them, as a load of
the subject with these values would judge them. So both thresholds of a `Reals.Hysteresis` move in
either direction, and a `TimeTable` takes any table that a load accepts. A refusal is
`param-refused`: the class (`param-range`, `param-type`, `param-structural`) and the path are those
of the first cause in path order. Edits of one block are judged together, so where several of them
are at fault, the path is only a place to start: it is the first of them, and the detail names the
errors. The detail gives the text of up to eight errors and then the number of the others, which
show once those are corrected. Some errors are not known before others are corrected
([the engine's guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#several-changes-in-one-call)
lists them), so a corrected set can be refused again. Binding has already tried the same edits in
the same way, so a run never meets that refusal.

Then one replay: a `StepSource` with the horizon as an instant, on `TimeBase::Grid { t0: 0, step:
step_s }`, with replay's defaults (refuse a missing sample, stop at a refused frame, refuse a
repeated time, refuse a non-finite input), in chunks of `VerifyOptions::chunk_frames` frames.
Every scenario runs exactly the clock's `N + 1` ticks unless a frame is refused, and chunk sizes
never change a receipt byte. After the run, in order:

1. a refusal about the run rather than the frame (`EngineRefusal::Run`) is the error
   `run-refused`;
2. any other refused frame fails the scenario with one `frame-refused` record at its tick, with
   the refusal's kebab-case class (for example, `input-domain`, from
   `REFERENCE_ENGINE_REFUSAL_CLASSES`).
   Instants before it are compared and counted; instants at and after it are not, and coverage is
   not checked;
3. otherwise every window must hold an executed tick (`window-uncovered` if one does not, which
   load already rules out);
4. every tick of every window and every diagnostic instant is compared. `equals` is exact for every
   type, a Real by its bits (`0` on a Real output is `+0.0` and does not equal `-0.0`; nothing
   equals a NaN). A diagnostic instant requires the class and stable warning code and may narrow
   them by exact `instance_path` and/or `message`. An empty `instance_path` is `empty-name` at
   load; omit the key to accept any path. An unresolved path never satisfies a path
   selector. In each executed tick/class/code group maximize one-to-one matches. Among maxima,
   prefer matching more-specific expectations (more optional selectors), then earlier declarations.
   With those matches fixed, choose the earliest emission ordinals in that order. Unmatched
   warnings stay advisory, in emission order (at most 16, with the full `warnings_total`).

A replay that ends in an error is `replay-failed` with a cause from a closed table
(`REPLAY_FAILURE_CAUSES`: `trace-too-large`, `output-set-changed`, `grid-not-increasing`,
`engine-setup`, `source`, `execution-modes-differ`), never a Rust variant name.

### Both execution modes

Reference execution keeps a NaN or an infinity and goes on. Checked execution, the default of
`Engine::new()`, refuses the frame at the first non-finite value that a block takes in, emits or
uses. A rule that divides by zero and compares the quotient can give the right output in Reference and stop a
host. So after its Reference run each scenario runs once more in Checked, on the same inputs, edits
and grid (issue #1279):

- **A frame that Checked refuses fails the scenario**, whatever the comparison said. The receipt
  names the tick, the block's authored IRI and class, and the site of the value. The comparison's
  own verdict stays beside it as `reference_status`. Checked stops at its first refusal, and the
  run goes on with the next scenario.
- **On the frames both modes accept, every time, output bit and warning must agree.** The engine's
  own suites prove that over its catalog and corpora; the run looks again at the subject in hand.
  A difference is a fault of the engine, not of the rule: `replay-failed` with
  `execution-modes-differ`, and no receipt.
- **No vector can expect a refusal.** The format has no key for it, and no rule needs one. A `when`
  mask excludes a tick from the comparison, not from the run, so a NaN at a masked tick still fails
  the scenario.
- **Mutants run in Reference alone**: a score is about what the expectations notice. A mutant that
  only Checked would refuse is `survived` when its outputs pass.

**A `CDL.Reals.Switch` after a `Divide` guards nothing.** Checked tests every value that a block
emits, whether or not a later block uses it. So `num / den` on the input that the Switch does not
select is refused when `den` is 0, although the output is right. Guard the divisor before the
`Divide`: let the Switch choose a divisor that is not zero, and divide by its output. Only a value
that stays inside one block, and that the block does not use, is spared: the release threshold of a
`LessThreshold` whose output is false, for example.

| Code | Refuses |
| --- | --- |
| `subject-load-failed` | a subject the engine refuses to load, in Reference execution or in Checked, which the detail then names |
| `unknown-input`, `ambiguous-input`, `duplicate-input`, `input-not-supplied` | input names (`VerifyError::candidates` lists an ambiguous name's matches) |
| `unknown-output`, `ambiguous-output` | output names |
| `param-path-unknown`, `param-path-ambiguous`, `param-path-duplicate` | parameter keys |
| `param-refused` | edits the engine refuses, judged by the values that hold after all of them, with the class of the first cause in `VerifyError::cause` |
| `value-type-mismatch`, `value-not-representable` | a value its port or parameter type cannot take |
| `enum-port-unsupported`, `unsupported-port-type` | an Enum or a String boundary port |
| `too-many-frames` | the frame budget, or one scenario's `N + 1` past the replay limits |
| `when-unknown`, `when-ambiguous`, `when-not-boolean` | a `when` name that matches no input or output, matches several, or names a port that is not a Boolean |
| `tolerance-on-discrete-output` | a tolerance window on a Boolean or Integer output |
| `too-many-points` | a tolerance window with more ticks than `CompareLimits` allows the set's envelope (1,048,576 for `funnel`, 32,768 for `aligned-grid`), or an `aligned-grid` set whose windows' ticks squared pass `max_total_aligned_grid_work`, checked straight after the instant budget |
| `too-many-instants`, `too-many-load-bytes`, `too-many-frame-bytes` | the compared-instant, load-byte and byte-frame budgets |
| `mutant-missing`, `mutant-unlisted`, `duplicate-mutant` | mutant bytes not given, given for a path the set does not list, or given twice |
| `too-many-mutant-bytes` | the mutants' bytes together |
| `mutant-load-failed`, `mutant-boundary-differs`, `mutant-identical` | an invalid mutant: refused by the engine, another boundary, or the subject's content id |
| `mutant-param-refused` | a mutant that refuses an edit the subject admits, with its cause (`MUTANT_PARAM_REFUSAL_CAUSES`) |
| `run-refused` | a run-class engine refusal |
| `compare-refused` | exhausted diagnostic pairing work (`work-limit-exceeded`), or a tolerance window the envelope gave no result for, with its cause (`COMPARE_REFUSAL_CAUSES`: the port's ten codes and `reference-outside-envelope`) |
| `replay-failed` | any other replay error, with its cause |
| `window-uncovered` | a window with no executed tick after a run that refused no frame |

`VERIFY_ERROR_CODES` lists them and a build fails unless the list and the kinds agree;
`tests/run_error_codes.rs` pins the list and produces each code from a run, except the four no
run reaches today (the two port codes, `run-refused` and `window-uncovered`), which unit tests in
`src/bind_tests.rs` and `src/run_tests.rs` produce from the cause replay would hand back.

## Mutant mode

A **mutant** is a CXF document that should fail the vectors: a deliberate defect in the subject.
The set lists each by a path relative to the vector file; the caller resolves the paths and hands
the bytes in (`VectorInputs::with_mutants`), so `oce-verify` still opens no file. A caller that
reads files resolves each path, keeps it inside the vector file's directory and refuses two
listings that resolve to one file (owner ruling of 2026-11-11, for part 4's CLI): the format's
lexical path rule cannot see every alias.

**Validation**, at bind, after the work budgets and the subject's parameter trials and before any
frame runs. An invalid mutant is an error with no receipt; there is no `invalid` status. In this
order:

1. every path given is listed, and given once (`mutant-unlisted`, `duplicate-mutant`);
2. every listed mutant is given (`mutant-missing`);
3. the bytes together fit `max_mutant_bytes` (`too-many-mutant-bytes`);
4. each listed mutant in file order:
   - it loads (`mutant-load-failed`, with the engine's codes);
   - its input paths and types and its output paths and types are the subject's
     (`mutant-boundary-differs`, naming the first port that differs; input bounds are not
     compared);
   - its content id is not the subject's (`mutant-identical`);
   - it admits every distinct edit list of the scenarios, each tried once on a fresh engine of it,
     in the order of the first scenario that has it (`mutant-param-refused`, owner ruling of
     2026-11-11).

**Scoring**, after the subject's scenarios, and only when the subject passed:
- each mutant runs the scenarios in file order, on fresh engines with the scenarios' edits, as the
  subject did, and stops at the first that fails on it;
- that mutant is `caught`, and the receipt names the scenario and its first failure;
- a frame refused on a mutant fails the scenario as it would for the subject, so a mutant that
  narrows an input bound is caught, not an error;
- a mutant no scenario fails on `survived`;
- against a subject that failed, was refused by Checked or checked nothing, the section is
  `not_run`.

The score is `caught` and `total`, with `survived`, never a ratio, and it never changes `passed`.

**Cost.** Mutant mode multiplies a run's work, and the four budgets count it all:
- validation loads each mutant once, tries each distinct edit list on a fresh child and drops the seed;
- scoring reloads each mutant once after a subject pass, starting a fresh child per scenario.
  The budgets still charge one load per validation, trial and scenario, and up to
  `(N + 1) * scenarios * mutants` more frames, weighted by each mutant's bytes.

## The receipt

`Receipt { header, body: ReceiptBody::Vectors(VectorBody) }`, written by `to_canonical_json` under
the vector file's canonical rules. The header is the one the commissioning verifier shares:
`schema` (`oce/receipt/v1`), `kind` (`vectors`), the subject's `content_id` as loaded, the
`engine_version` (`oce_api::ENGINE_VERSION` as `major.minor.patch`, the version every blob and
state snapshot of the same build records, without the Cargo version's pre-release suffix; issue
#593), the set's `spec_id`, `comparison`, `execution_modes`, `passed`, `receipt_id` and `timings`.
`execution_modes` is the modes that the subject ran every scenario in, read off the traces:
`["reference", "checked"]`, `[]` for a set with no scenario, and `["reference"]` on a commissioning
receipt. The mutants run in Reference alone.
`comparison` is
`{ "mode": "exact" }` when no window of the set is a tolerance window, else `{ "mode":
"tolerance", "envelope", "envelope_version" }` with `funnel` and `funnel@a12fa96` or
`aligned-grid` and `aligned-grid@1`. The body holds the set's `status` (`pass`, `fail` or
`no_data`), its `clock` as written, the load-warning codes (at most 64, `load_warnings_total`
beside them), `funnel_reference` (always `expectation`, read off the header's mode by
`Receipt::funnel_reference`) under the tolerance mode, the totals, and
one object per scenario: its verdict, the comparison's own as `reference_status`, its Checked run
(`checked`: its frame counts and, when a frame was refused, the `refusal` with `t`, `tick`, its
class, the `value`, the `subject`, the `block` with its `block_index`, the `pass` and the `site`),
its effective parameter edits by canonical path with the
`content_id` of what ran when it has any, frame and instant counts (`masked` counts the ticks a
`when` excluded), failure records (`value-mismatch`, `tolerance-exceeded` with its `expected`,
`actual` and `exceedance`, `diagnostic-missing`, `frame-refused`, each shaped by its code, by tick
then by
expectation, at most 16 with `failures_total`; when a frame was refused the last slot is kept for
its `frame-refused` record, so earlier mismatches never push it out) and unmatched warnings (at
most 16 with `warnings_total`): each records class, code, executable-local `block_index`, optional
resolved `instance_path`, time and message. `diagnostic-missing` records `warning_code` beside its
own failure code and echoes any requested path and message. When the set lists a mutant, the body has a `mutants` section:
- its `status` (`scored`, or `not_run` when the subject did not pass);
- `total`, `caught` and `survived`;
- one entry per listed mutant in file order, each with its `path`, its `digest`
  (`fnv1a128:<32 hex>` of the bytes given, since `spec_id` covers only the path), its
  `content_id` and its `status`, plus, when caught, the `scenario` and its first `failure`.

Values are exact: a Boolean is `true` or `false`, an Integer a JSON integer, a finite Real other
than negative zero a number in the canonical real spelling, and negative zero, a NaN or an
infinity the string `"0x"` and the 16 lowercase hex digits of its bits (`"0x8000000000000000"`,
`"0x7ff8000000000000"`).

`receipt_id` is `receipt:fnv1a128:<32 hex>` over the canonical receipt with `timings` and
`receipt_id` removed, so two runs give one id whatever they measured; `engine_version` is inside
the hashed part, so a workspace version bump of the major, minor or patch moves every receipt id;
a change of the pre-release suffix alone moves none (issue #593). `oce-verify` measures nothing:
`timings` are zeros unless the caller passes `VerifyOptions::timings`.

A commissioning run issues the same `Receipt` with `kind: "commissioning"`,
`comparison: { "mode": "tolerance", "envelope", "envelope_version" }` and
`ReceiptBody::Commissioning` (see [Running a reference](#running-a-reference)); under `exact` the
`comparison` object is still `{ "mode": "exact" }` alone, so no vector receipt byte changed.

**Older receipts.** A receipt written by engine 0.13.0 or earlier has no `execution_modes`,
`checked`, `reference_status` or `checked_frames`: it says nothing about Checked execution, and its
`status` is what `reference_status` is now. Every `receipt_id` differs from its older one.

## The schema

[`schema/vectors.schema.json`](schema/vectors.schema.json) (`VECTORS_JSON_SCHEMA`) is derived with
`schemars` from the reader's own shapes (`src/dto.rs`) and written canonically.
`tests/schema_pinned.rs` regenerates it and compares byte for byte, and walks it for keywords
outside the strict profile (`SCHEMA_PROFILE_KEYWORDS`): closed objects, two map shapes (`inputs`
and `params`), `anyOf` only over a value's shapes, an input's, an `of`'s and an expectation's
three forms, and
no `oneOf`, `const`, `format`, `default` or `null`. `tests/schema_conformance.rs` holds the schema
and the reader together: every document the reader loads conforms, and for every closed object the
schema's properties and required keys are exactly the keys the reader knows and requires.

A JSON Schema cannot say the cadence, step order, a window's ticks, the bounds or repeated keys,
so a document that satisfies the schema can still be refused. A document the reader loads always
satisfies the schema.

Regenerate with `OCE_BLESS_VERIFY=1 cargo nextest run -p oce-verify`, run it again without the
switch, and say in the pull request why it moved (a shape, or a doc comment in `src/dto.rs`). The
same switch rewrites the golden receipts and the funnel's bit goldens.

## Tolerance windows

A tolerance window (vectors note, "Tolerance windows", decisions 38 to 50) compares a Real output
with an expected signal under the set's envelope, on the window's ticks only:

- the **reference** is `of` by zero-order hold, the **test** the engine's output, `x` each
  tick's time in seconds; the envelope is built around the expectation, never the output;
- a **masked** tick (a `when` signal false there) breaks the band and is counted as
  `masked`, never `checked`; in an exact window a masked tick is skipped;
- an **out-of-range output** (a NaN, an infinity, or above 2^1000 in magnitude) fails its
  instant with the exceedance positive infinity, and carries the reference's value into the test
  so the other ticks are judged as they would have been;
- **self-enclosure**: the reference is first compared against itself. A port refusal, a bound
  past 2^1000 (`non-finite-envelope`) or any error above zero (`reference-outside-envelope`) is
  `compare-refused`, an error with no receipt that never depends on the output. Funnel's one
  known case is no `y` tolerance, an `x` tolerance of a whole number of steps and a step of about
  a million: give such a window any `y` tolerance, an `x` tolerance off the step, or
  `"envelope": "aligned-grid"`;
- **the judgement** is a second call, with the output: an instant's exceedance is the error at
  its tick, `max(0, y - y_up) - min(0, y - y_low)`; exactly zero passes, anything above is a
  `tolerance-exceeded` record. `aligned-grid`'s errors between ticks are not read.

**Eligible-only bands** (#745, owner ruling of 2026-12-13). Vectors and commissioning
deliberately depart from OBC §12.7.2 step 8. Both envelopes use the ranges of all
eligible reference observations in the window, including genuine zeros, on the
original time axis. Each contiguous span, even a single point, has its own geometry.
No interpolation, step or tolerance reaches across a gap. A fully masked window
adds nothing. Recheck masked passes: zero fill could hide a restart error or
inflate a range-relative tolerance (`tests/tolerance_masks.rs`).

No output can turn a run into an error: with every bound and test value inside 2^1000, every
error is finite. A refused frame cuts a tolerance window as it cuts an exact one. A scenario whose
`when` names an input keeps the inputs in its trace (`TraceOptions::inputs`); no other trace
changes.

## Envelopes: `funnel` and `aligned-grid`

The arithmetic of tolerance mode (design note
[`docs/design/commissioning.md`](../../../docs/design/commissioning.md), "Envelope"; issue #655):
is a **test** series inside a band built around a **reference** series? It is a pure library
surface. [Tolerance windows](#tolerance-windows) call it twice per window, and
[a commissioning run](#running-a-reference) calls it for each Real output.

```rust
use oce_verify::{CompareLimits, Envelope, Series, Tolerances, funnel};

let reference = Series::new(&trend_seconds, &trend_values);
let test = Series::new(&engine_seconds, &engine_values);
let tolerances = Tolerances { atolx: 1.0, rtoly: 0.01, ..Tolerances::ZERO };
let result = funnel(reference, test, &tolerances, &CompareLimits::default())?;
// or: Envelope::AlignedGrid.compare(reference, test, &tolerances, &limits)?
println!("{} of {} instants compared, worst error {}", result.envelope, result.compared, result.max_error);
std::fs::write("lowerBound.csv", result.lower_bound.to_csv())?; // pyfunnel's file, in `%.16g`
```

| Item | What it is |
| --- | --- |
| `Tolerances` | `atolx`, `atoly`, `rtolx`, `rtoly`, `ltolx`, `ltoly`: absolute, relative to the reference's range, relative to each point's own value. Finite and at least zero. No default; `Tolerances::ZERO` is all zeros. |
| `Series<'a>` | Borrowed `x` and `y` of one length, at least one point, every sample finite, `x` non-decreasing (equal values mark a step). |
| `Envelope` | `Funnel` and `AlignedGrid`, spelled `funnel` and `aligned-grid` (`as_str`, `from_name`, `Display`); `version` is the matching version string, the one a receipt carries as `envelope_version`; `compare` calls the matching function. |
| `funnel(reference, test, &tolerances, &limits)` | LBNL funnel's comparison, `FUNNEL_VERSION = "funnel@a12fa96"`. |
| `aligned_grid(reference, test, &tolerances, &limits)` | The conformance harness's grid envelope, `ALIGNED_GRID_VERSION = "aligned-grid@1"`. |
| `FunnelResult` | `envelope`; the curves `reference`, `test`, `lower_bound`, `upper_bound`, `errors` (pyfunnel's five files); `compared`; `max_error` and `max_error_x`; `first_error_x`; `within_envelope()`. |
| `Curve` | Owned points: `x()`, `y()`, `points()`, `as_series()`, and `to_csv()`, the text pyfunnel writes. |
| `CompareLimits` | `max_funnel_points` 1,048,576, `max_aligned_grid_points` 32,768, `max_loop_removal_work` 2^28. Lowerable, never raisable, as `VerifyLimits` is. |
| `CompareError` | `#[non_exhaustive]`, with `code()`; the codes are in `COMPARE_ERROR_CODES`. |
| `format_g16(value)` | C's `printf("%.16g")` as glibc writes it, decided by this crate's own exact arithmetic. |

**`funnel`** is funnel's C library at commit `a12fa96` (`pyfunnel` 2.1.1), operation for operation
(`src/funnel/`, one file per step):

1. A rectangle around each reference point. Its half-width is
   `max(atolx, rtolx × range_x, ltolx × |x_i|)`, the **maximum** of the three terms, and its
   half-height the same in `y`. A half-size of zero (at most `1e-10`) becomes `rtol × magnitude`
   when `rtol` is not zero, where the magnitude is the larger of the largest value and the
   absolute smallest, and then at least `1e-10`.
2. `x` and the half-widths are divided by the magnitude of `x` when it exceeds `1e-5`.
3. The outline of each bound is picked from the rectangles' corners by the reference's slope signs
   before and after each point; leading points equal to the next are skipped, a vertical step has
   the slope `±1e15`, and corners that would continue a flat run are dropped.
4. Where an outline runs backwards in `x`, the loop is cut at the intersection of the segments
   around it.
5. Both bounds are interpolated at each of the test's instants, held beyond their last corner,
   and the error is how far the test lies outside the band there.

"Equal" in every step is funnel's `equ`, `|a - b| <= 1e-10 × max(1, |a|, |b|)`. The two series must
start and end at the same `x` by that equality, which is funnel's own precondition.

**`aligned-grid`** is `oce-conformance`'s `build_bounds` and `compare`, copied, because that crate
is verification-only and never a dependency. The tolerance terms of an axis **add**; the band is
the minimum and the maximum over every rectangle covering each point of a grid of every reference
`x` and every rectangle edge; and the error is taken at the test's instants and at every breakpoint
of the two bounds. It is wider than the funnel, has no `1e-10` floor and no precondition on the
ends, and its work is quadratic in the reference's points, hence its lower cap. The two are kept
apart on purpose: a receipt names the one it used.

**Under `aligned-grid`, choose a half-width between two whole numbers of samples.** The half-width in
time is `atolx + rtolx × range_x + ltolx × |x|`, so with a relative tolerance `atolx` alone does not
decide it. With `ltolx` it grows with `x` and can equal a whole number of samples at some instants. A
step that is off by exactly the half-width lies on the edge of the band, and rounding decides whether
it is inside. With samples every 0.1 s and a half-width of 0.3 s, a step three samples late passes at
some instants and fails at others, because `3 * 0.1` is `0.30000000000000004` in binary. With 0.35 s,
three samples late always passes and four always fails.

Do this for whole seconds too. In a commissioning run `x` is the time since the window's `start`.
Samples every 60 s with a half-width of 180 s have no such edge when `start` is a whole number, and
have it when `start` is 1000.1.

**The port differs from funnel only where funnel defines no result or would hide one.** Input the C
reads without checking is refused (a non-finite sample, a decreasing `x`, a negative tolerance).
So are the references on which its loop removal reads outside its arrays, which a local `x`
tolerance above one can cause (`loop-removal-undefined`; pyfunnel then writes curves computed from
whatever it read, or crashes), and a bound or an error that overflows (`non-finite-envelope`: a NaN
bound compares as "inside").

**Loop removal is counted, never timed, and its cost grows with the width of the `x` tolerance in
samples.** Every loop's search walks the corners a rectangle reaches back over, so a wider
rectangle costs more per point. Measured with the port's counter on a random walk sampled once per
unit of `x`:

| `x` tolerance, in samples | 1 | 10 | 35 | 100 | 300 | 1,000 | 3,000 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Work units per reference point | 9 | 18 | 28 | 43 | 70 | 123 | 205 |

White noise costs 11 to 43 units per point over the same widths, a regular sawtooth 3 to 4. The
bound is one budget of 2^28 units for the comparison, whatever its length. A day at 5 s (17,281
points) uses under 1 % of it at any of these widths. A series at the point cap has 256 units per
point: the random walk of 1,048,576 points uses 27 % of the bound at 300 samples, 48 % at 1,000 and
92 % at 4,000, and is refused `work-limit-exceeded` at 5,000. Other signals get there sooner (the
review of GitHub #687 measured 133 to 177 units per point at 1,000 samples on its own, and refusal
from about 1,500). So a very long trend under a very wide `x` tolerance is refused, not ground
through: resample it or split it. Apart from width, the searches can be quadratic in the points
themselves: a rising sawtooth under a local `x` tolerance costs about 0.7 units per point squared,
and the default bound refuses it from about 19,400 points.

Three refusals in the loop removal's code are defensive, and no input reaches them: the forward
search for the segment before a loop stops at the corner before the segment after it (on a
segment that is not vertical the line's value there is exactly that corner's `y`), so it cannot
leave the list, the range it deletes is never negative, and a bound keeps at least two corners.
The one place funnel's C does read outside its arrays is the backward search, before the first
corner.

**pyfunnel's own output depends on the platform it was built for.** The wheel's macOS library,
on arm64, contracts `a * b + c` into a fused multiply-add: run on the fixture's 66 cases it prints
38 of the 306 expected files differently in the last digits (in 29 of the cases). The port never contracts
and pins the x86_64 Linux result, on every target.

**On a fixed tick grid from `x = 0` with one sample per instant** (`tests/funnel_tick_grid.rs`),
which is what a vector set's clock gives: a series is inside its own funnel for every `x`
tolerance tried, from none to ten ticks, with no `y` tolerance at all, so on such a grid the
construction itself does not reject an identical trace. A series
shifted by exactly one tick is inside from an `x` tolerance of exactly one tick, and at that
tolerance a corner of the bound sits on the sample, so the verdict is a knife edge. With no `y`
tolerance the band is only funnel's `1e-10` floor high, and interpolating along a step of a
million or more rounds by more than that: an identical series can then leave its own band by a
few parts in 10^16 of the step, as pyfunnel also reports (the hostile case
`identical_large_step_no_y_tolerance`: error `2.328306436538696e-10`). Any `y` tolerance above
the rounding removes it. A caller that compares large values gives one.

**Outside that scope funnel itself rejects an identical series**, by whole units of `y` and with a
`y` tolerance, and the port follows it byte for byte (three hostile cases, each also a test):

- **Several samples at one instant with no `x` tolerance.** The rectangles are then the `1e-10`
  floor wide, which funnel's equality cannot tell from zero once `x` is a few units large, and
  their corners collapse. Three samples at one instant that do not rise or fall in order leak
  from an `x` of about 4 (`identical_spike_at_one_instant`: 0.9 outside). A step written as two
  samples at one instant, as OBC §12.2 allows, is inside while `x` is in the hundreds of
  thousands and leaks once it is in the millions (`identical_pulse_by_equal_times_at_large_x`: 0.9 outside). Any
  `x` tolerance, a microsecond included, removes both.
- **`x` more than about 1e10 times its step**, such as epoch seconds in steps under 0.17 s.
  funnel's equality is `1e-10` relative, so it reads neighbouring instants as one
  (`identical_epoch_seconds_tenth_steps`: up to 1.1 outside). At a ratio of 1.7e10 an `x`
  tolerance of a tick and a half is inside again; at 1.7e11 three ticks are not. A caller keeps
  `x` relative to the start of the comparison, as a vector clock does.

| Code | Refused when |
| --- | --- |
| `invalid-tolerance` | a tolerance is negative, infinite or NaN |
| `length-mismatch` | a series' `x` and `y` differ in length |
| `empty-series` | a series has no point |
| `too-many-points` | a series has more points than the envelope's cap, decided from its length |
| `non-finite-sample` | a sample is infinite or NaN |
| `x-not-non-decreasing` | a series' `x` decreases |
| `mismatched-endpoints` | `funnel`: the two series do not start, or do not end, at the same `x` |
| `work-limit-exceeded` | `funnel`: loop removal needs more than `max_loop_removal_work` units |
| `loop-removal-undefined` | `funnel`: funnel's loop removal defines no result for this reference |
| `non-finite-envelope` | a bound or an error is not finite |

One input has one refusal: the tolerances first, then each series' shape (reference, then test),
then each series' samples, then the envelope's own.

**Evidence.** The port is held to the pinned `pyfunnel` by a differential test
(`tests/funnel_differential.rs`, fixture and capture script under
[`tests/fixtures/funnel/`](tests/fixtures/funnel/README.md)): for funnel's own 17 test directories
and a hostile set of 49, its five curves printed with `format_g16` equal pyfunnel's five files
**byte for byte**, and where pyfunnel refuses a case (`fail2` and `fail6` among them) the port
refuses it at the same end. The claim is textual, because `%.16g` cannot round-trip a double, so
the port's own bits are pinned as well (`tests/funnel_goldens.rs`, hex bits under
`tests/fixtures/funnel/golden/`, written only by `OCE_BLESS_VERIFY`). `format_g16` is held to
glibc's own `snprintf` over 4,792 doubles. `aligned-grid` is held bit for bit to goldens taken
from `oce-conformance` once (`tests/aligned_grid.rs`, `tests/fixtures/aligned_grid/`). The
Building 33 day of the differential set is captured in #664. No test runs Python or reaches the
network.

**Licence of the port.** `src/funnel/` is a port of funnel's C sources and so a derived work of
funnel, which LBNL distributes under a 3-clause BSD licence with an added clause on enhancements.
Its licence and copyright notice are reproduced verbatim in [`LICENSE-funnel`](LICENSE-funnel) at
this crate's root, and the module's header points there. Everything else in the crate is under
the repository's `MIT OR Apache-2.0`. The crate's `license` field is therefore
`(MIT OR Apache-2.0) AND BSD-3-Clause-LBNL`, `BSD-3-Clause-LBNL` being the SPDX identifier of that
licence: whichever of MIT and Apache-2.0 a recipient takes, funnel's terms come with the crate as
well. A crate that depends on this one keeps its own field, which describes its own sources.

## The commissioning spec and the point mapping

The two files a commissioning run reads (design note
[`docs/design/commissioning.md`](../../../docs/design/commissioning.md), "Test-spec file" and
"Point mapping"; issue #658). Bytes in, typed values or typed refusals out: nothing here opens a
file, loads an engine, converts a unit, reads a trend or compares a series.

```rust
use oce_verify::{CommissioningSpec, PointMapping, SpecLimits};

let spec = CommissioningSpec::from_json_bytes(&spec_bytes, &SpecLimits::default())?;
let mapping = PointMapping::from_json_bytes(&mapping_bytes, &SpecLimits::default())?;
for finding in spec.findings() {
    eprintln!("{} at {}", finding.code(), finding.at()); // lbl-field-ignored at controller
}
println!("{}", spec.spec_id()); // spec:fnv1a128:<32 hex>, over spec.to_canonical_json()
```

**The spec** is a strict-JSON superset of OBC §12.7 Listing 12.1. A document with no `schema`
key is an LBL spec and is read as `oce/commissioning-spec/v1`; any other tag is `unknown-schema`.

- **Comments.** `//` to the end of its line and `/* */` are removed outside strings before the
  strict read, and nothing else is tolerated: a trailing comma, `NaN`, a repeated key and an
  unknown key are refused as in a vector set. A block comment that is never closed is
  `unterminated-comment`. Every refusal's line and column are those of the text as written,
  comments included.
- **The LBL fields** load unchanged: `references[]` with `model`, `sequence`,
  `pointNameMapping` (a path, or the mapping inline), `outputs`, `indicators`, `sampling` and
  `controllerOutput`; top-level `tolerances` and `sampling`. `generateJson`,
  `modelJsonDirectory`, `runController` and `controller` take any strict JSON value, are never
  interpreted, and are each reported by `CommissioningSpec::findings` as `lbl-field-ignored`,
  in an order that does not depend on the file's key order. A `controllerOutput` beside an
  `expected` is reported the same way: `expected` is then the source, and the path is not
  read.
- **The added fields:** `schema`; `time.origin` (an RFC 3339 instant with an explicit offset,
  held as `oce_replay::TimeOrigin`); `ltolx` and `ltoly` in any tolerance object; per reference
  `cxf`, `parameters` (at most 256), `inputs`, `expected` and `indicatorSources` (trend
  sources: `path`, `format` of `csv` or `combiTimeTable`, `table`, `timeColumn`, `columns`,
  `hold.maxAge`), `window` (`start`, `stop`), `envelope` (`funnel` or `aligned-grid`) and
  `funnelReference` (`engine` or `trend`).
- **Rules checked at load:** every path relative and inside the spec's directory
  (`path-invalid`); a tolerance not negative; a sampling above zero; a hold not negative; a
  window with both ends and `start <= stop`; every name non-empty, a `model` and a point's
  unit among them; each closed choice spelled
  exactly (`unknown-value`). `window` and `cxf` are optional to load, because an LBL spec has
  neither, and required to run: that refusal is bind's.
- **Keys.** An `outputs` or `indicators` key starts with its reference's `sequence` and a `.`.
  The rest is a glob when it holds `*` (any run of characters) or `?` (one character), matched
  whole against the last `.`-segment of an output's canonical path, and otherwise an exact name,
  resolved by the replay name rule: `u` never selects `uFan`.
- **Which override applies never depends on the order of the file** (owner's ruling,
  2026-11-21). For one output: the top-level `tolerances`; over them, every glob that selects
  the output; over those, every exact key that selects it. An exact key beats a glob, field by
  field. Two keys of one kind that give one field different values are refused,
  `conflicting-override`; if they give the same value, or different fields, they combine.
  Every indicator rule that selects an output applies, ANDed, each name once.
- **The keys are matched when a run binds**, because a load cannot know a sequence's outputs. The
  match takes the outputs' canonical paths, refuses a key that selects nothing (`unmatched-key`), an
  exact name that names several outputs (`ambiguous-output`) and a conflict, and is held to a work
  bound that is checked before anything is allocated (`work-limit-exceeded`).
- **The canonical form** (`to_canonical_json`) always carries `schema` and no comment, and is
  written by the writer a vector set uses: every object's keys sorted, `outputs` and
  `indicators` included, so reordering a spec changes neither what it means nor its `spec_id`,
  which is `spec:fnv1a128:` over those bytes.

**The point mapping** is Listing 12.2's shape, unchanged: a list of
`{ "cdl": { name, unit?, type }, "device": { name, unit?, type } }` with the types `float`, `int`
and `bool`, from a file of its own (`PointMapping::from_json_bytes`, comments removed the same
way) or inline in a spec. A name is kept exactly as written and carries no sequence prefix; a
name twice on one side is `duplicate-point`, and a unit that is written is not empty. Whether a name exists in a sequence is bind's check,
and whether a pair of units converts is the unit table's.

**Bounds** (`SpecLimits`, lowerable, never raised): 4 MiB per document, 256 parameters per
reference, 4,096 keys per `outputs`, `indicators` or `columns` map, 2^28 work units per key
selection; and the strict profile's nesting of 8, strings of 4,096 bytes and lists of 65,536
entries, shared with the vector reader. A load holds at most 32 bytes per byte of its document
(a test pins it on the densest shape, a long list of numbers in an ignored field), so about
134 MB at the 4 MiB maximum. **Codes:** `SPEC_ERROR_CODES` lists the commissioning spec
refusals, including the strict-JSON codes above and the key selection errors found only at
bind. `invalid-max-gap` is a load error for a nonpositive limit or effective sampling,
and a `spec-refused` cause if a log's expiry overflows or fails to advance at run time.
A refusal's sentence is at most 512 bytes of printable ASCII.

## Unit conversion: `units/v1`

OBC §12.7 puts unit conversion in "the tool that reads the CSV files", never in the engine. A
commissioning run converts each trended value, device unit to CDL unit, before any comparison, so
every tolerance is a quantity in the CDL unit ([commissioning note](../../../docs/design/commissioning.md),
"Point mapping", decisions 5, 19 and 24). A parameter is never converted.

```rust
use oce_verify::{UNITS_TABLE, convert_unit};

assert_eq!(UNITS_TABLE, "units/v1"); // what a commissioning receipt's `units.table` names
assert_eq!(convert_unit("degF", "K", 32.0)?, 273.15);
assert_eq!(convert_unit("K", "degF", 273.15).unwrap_err().code(), "unknown-pair");
```

The table is **closed** and each row runs one way, device to CDL. Spellings are compared byte for
byte: no trimming, no case folding, no alias beyond `percent` and `%`. Two identical spellings
are the identity, every bit kept.

| Device → CDL | Operation, in this order, in `f64` | Constant and its source |
| --- | --- | --- |
| `degF` → `K` | `(x - 32.0) * (5.0 / 9.0) + 273.15` | NIST SP 811 B.9 (`T/K = (t/°F + 459.67) / 1.8`); 273.15 K exactly, NIST SP 330 §2.3.1 |
| `degC` → `K` | `x + 273.15` | NIST SP 330 §2.3.1 |
| `degF` → `degC` | `(x - 32.0) * (5.0 / 9.0)` | NIST SP 811 B.9 |
| `K` → `degC` | `x - 273.15` | NIST SP 330 §2.3.1 |
| `degF_delta` → `K` | `x * (5.0 / 9.0)` | a temperature difference: a degree Fahrenheit is 1/1.8 K (NIST SP 811 B.9) |
| `degC_delta` → `K` | the reading as it is | a temperature difference: a degree Celsius is a kelvin (NIST SP 330 §2.3.1) |
| `kPa` → `Pa` | `x * 1000.0` | NIST SP 330, table 7 |
| `inH2O` → `Pa` | `x * 249.08891` | the conventional inch of water, 0.0254 m × 1000 kg/m³ × 9.80665 m/s² exactly: ISO 80000-3's conventional value, as NIST SP 811 footnote 12 gives it (SP 811 B.8 prints 2.490 889 E+02) |
| `inH2O_60F` → `Pa` | `x * 248.84` | the inch of water at 60 °F, tabulated (NIST SP 811 B.8, 2.4884 E+02) |
| `cfm` → `m3/s` | `x * 0.0004719474432` | 0.3048³ m³ / 60 s exactly (NIST SP 811 B.8, printed 4.719 474 E-04) |
| `L/s` → `m3/s` | `x / 1000.0` | NIST SP 811 B.8 |
| `percent`, `%` → `1` | `x / 100.0` | NIST SP 811 §7.10.2 |

- **Readings and differences.** A temperature reading (`degF`, `degC`) and a temperature
  difference (`degF_delta`, `degC_delta`: an adjustment, a deadband) are different units: 2
  `degF` is 256.48 K, 2 `degF_delta` is 1.11 K. OBC Listing 12.2 maps its setpoint adjustments
  `setAdj` and `heaSetAdj` from `degF`; they need `degF_delta`. At bind (#662), a port whose
  quantity is `TemperatureDifference` refuses the four absolute pairs as
  `absolute-for-difference`, and a `cdl.unit` other than the port's declared unit is refused as
  `unit-refused`: the identity rule is only safe with that check.
- **What is refused** ([`UnitError`], codes in `UNIT_ERROR_CODES`): a pair the table does not
  list, the reverse of a row included unless it is a row of its own (`degC` → `K` and `K` →
  `degC` are both rows), as `unknown-pair`; a unit on one side of a point only, as `one-sided`;
  an empty spelling, as `empty-unit`; a finite reading whose conversion overflows `f64` (a factor
  above one, beyond about ±1e305), as `overflow`; an absolute temperature pair on a
  temperature-difference port, as `absolute-for-difference`. No unit on either side means no
  conversion. A refusal quotes a spelling as the spec reader quotes what it reads, escaped and
  cut at 64 bytes.
- **Determinism.** The operations above and nothing else: no library call, no fused multiply-add,
  one rounding per operation; `L/s` and `%` divide by an exact `1000.0` and `100.0`, so they
  round the exact quotient once. A NaN (replay's missing Real cell) or an infinity is returned with
  its bits unchanged, so no platform's NaN propagation shows. `-459.67 degF` reads as -2⁻⁴⁴ K,
  not zero: -459.67 has no exact binary form, and the note's order is the contract.
- **One spelling per unit.** `K`, `degC`, `degF`, `Pa`, `m3/s` and `1` are the strings the
  engine's own unit reading gives (`oce_api::QUDT_UNITS`); a test holds the two together.

**The type rules** read one cell as its CDL point's type. They are crate-internal; the trend
sources call them and add the file, row and column to a refusal:

| Device type → CDL type | Rule |
| --- | --- |
| `float` → `float` | the number as read, then the unit table |
| `float` or `int` → `int` | integral and within `i32`, both ends included; else `not-integral` (a fraction, a NaN, an infinity) or `outside-int32` |
| `float`, `int` or `bool` → `bool` | a number exactly `0` (`-0.0` included) is false and exactly `1` true; a text cell `true`/`false`, `active`/`inactive` or `1`/`0`, byte for byte; else `not-boolean` or `not-boolean-text`. No threshold: `0.5` is refused (decision 19). A `csv` file's `bool` device column reaches the rules as text, through replay's reader with its padding trimmed (issues #728 and #733) |
| `bool` → `int` | the Boolean, then `false` 0 and `true` 1 |
| `int` → `float` | a whole number within `i32`, widened exactly; else `not-integral` or `outside-int32` |
| `bool` → `float` | not in the note's table: `type-pair-refused` |

**Evidence.** `tests/unit_table.rs` holds every pair to bit goldens at the zeros, the extremes,
the subnormals, the infinities, five NaN payloads, a spread of magnitudes, the overflow edge and
the note's known points (`tests/fixtures/units/units_v1.txt`). Those goldens are written by
`tests/fixtures/units/derive_units.py`, which shares nothing with the crate: it checks every
constant against its base definitions in exact rational arithmetic and evaluates each pair in the
note's order in Python's binary64, and holds each pair to a bound against the exact conversion
(a scaled pair within 1 ulp; a division or `degC_delta` exact; the two Celsius–kelvin rows
within 1 ulp of the largest magnitude in the sum, which is proven, half an ulp for rounding
273.15 and half for the add; the two Fahrenheit rows within 2, which is measured on the golden
rows and 140,000 seeded readings per pair, not proven). The test also derives each factor again
from the inch, the foot, standard gravity and the litre as an integer ratio divided once, and
checks closure over every ordered pair of the table's spellings, near-miss spellings,
monotonicity over 40,000 readings and that a fused multiply-add would move golden bits.

## Trend sources

`TrendSources::read` reads the trend files of one reference of a commissioning spec, from bytes
the caller hands in (`SpecInputs`: the library opens no file), into what a replay and a
comparison need ([commissioning note](../../../docs/design/commissioning.md), "Sources, sampling
and time" and its "As landed: the trend sources"; issue #660). No engine is loaded.

```rust
use oce_verify::{SpecInputs, TrendLimits, TrendSources};

let inputs = SpecInputs { cxf, files: vec![("points.json".into(), mapping), ("data/OA_Temp.mos".into(), trend)] };
let read = TrendSources::read(&spec, 0, &inputs, &TrendLimits::default())?;
let map = oce_replay::InputMap::resolve(&engine.input_definitions()?, &read.inputs.column_specs(),
    &read.inputs.column_map(), &read.inputs.missing_policy(), &read.inputs.overrides())?;
let source = read.inputs.into_source(&map, &oce_replay::ReplayLimits::default())?;
```

- **Formats.** `csv` goes through replay's `CsvSource` (a header row, replay's caps), never a
  second CSV reader; `combiTimeTable` through this crate's reader of OBC §12.5.1's `#1` text
  (`double <name>(<rows>,<cols>)`, C decimal numbers, `#` comments, several matrices with `table`
  choosing one). A UTF-8 byte-order mark before `#1` is skipped; a matrix header must start its
  line, so an indented one is refused, a deliberate narrowing not yet tested against real
  Modelica exports (none is vendored); after a matrix's last value a number is `size-mismatch`
  and other text `table-syntax`. A `combiTimeTable` addresses columns by position from 1, a `csv` by header name.
  A `controllerOutput` with no `expected` is read as OBC §12.7.3's csv: the first header is the
  time in seconds, every other a mapped device point. Replay's reader trims the spaces and tabs
  around each unquoted cell and header name (issue #733), so OBC §12.7.3's printed examples,
  padded with spaces (`time, uHea`), read as printed.
- **Time.** Model seconds from `time.origin`: a column of seconds, or of RFC 3339 instants in
  `csv`, fixed by the first row; never decreasing within a file; equal times kept; `-0` read as
  `0`.
- **Cells.** Each converted exactly once: an infinity refused, then the point's type rule, then
  for a Real the unit table. A missing `csv` cell (empty once its padding is trimmed, `NA`,
  `NaN`) is missing: NaN or a
  cleared validity flag in the merged inputs, no sample in a series.
- **The merge.** The input sources on the union of their times; at an instant where a source has
  `k` rows its `i`-th row fills the `i`-th frame there, and the frames there are as many as the
  deepest source's. `hold.maxAge` becomes a `HoldLast` override for that source's columns; with
  none, the run-level `Refuse` stands. Independent of the order of the files and of the sources'
  declarations.
- **Records.** `sources` (role, path, table, `fnv1a128` digest, rows, in receipt order),
  `mapping` (path and digest of a mapping file) and `unit_columns` (sorted by device name).
- **Refusals.** `SourceError`, with the file, row and column and the lower layer's code as its
  cause; codes in `SOURCE_ERROR_CODES`. A unit, type, address or mapping refusal is found before
  any file is parsed.
- **Bounds** (`TrendLimits`): 256 sources (decision 42), 1 GiB of a reference's files together
  (`too-many-total-bytes`, from the lengths before any parse, and so what one file of 1 GiB and
  a byte gets under the defaults), and replay's caps on each file and on
  the merge: 1 GiB of bytes read and of values held, 16,777,216 rows and frames, 4,096 columns,
  256 bytes a cell, a number or a matrix name.
- **Cost.** Reading a file holds at most about 25 bytes per byte of it. The merged inputs hold
  `frames × (8 + Σ column widths)` bytes, which is quadratic in the number of input sources whose
  times differ (64 sources of 100 rows, 44 KB of files, merge into 3.3 MB); that product is
  checked against the 1 GiB cap before anything is allocated. A source that writes a switch as
  two rows at one instant needs a `hold` (at least `maxAge: 0`) on the other input sources, or
  the second frame there is refused for a missing sample.

**Evidence.** `tests/commissioning/trend_*.rs` and the unit tests beside each module: the
three-file fixture `tests/fixtures/commissioning/trends/` (a `combiTimeTable` with a decoy
matrix, a CRLF `csv` of seconds, a `csv` of instants against a `-07:00` origin) merged to a
golden, checked against `derive_trends.py`'s independent derivation and against a replay of the
`signals` subject; a hold at exactly `maxAge` and one ulp past; every bound at its limit and one
past; a Building 33-shaped source of 75,578 rows inside a pinned allocation bound; hostile bytes
in every file kind within a stated memory bound; and every order of files and sources.

## Running a reference

`run_commissioning(spec, reference, inputs, options)` (issues #662 and #663; design note
`docs/design/commissioning.md`, "As landed: the run, the comparison and the receipt") runs one
reference of a commissioning spec against the bytes in `SpecInputs` and returns a
`CommissionRun`: the receipt, the trace (inputs retained) and one `OutputCurves` per compared
output (the exceedance at each test instant and, under `CommissionOptions::bounds`, the
reference, test and bound curves). Every refusal is a `VerifyError`, with no receipt.

- **Bind.** The reference has a `cxf` and a `window` (`reference-incomplete`); a `sampling`, its
  own or the spec's, chooses the grid, and without one the outputs are compared by change of
  value under either envelope (#746, #792); the CXF loads (`subject-load-failed` at `references[i].cxf`). The trend sources are read (`source-refused`
  with the reader's code as its cause, `too-many-sources`). Every point an `inputs` source reads
  lands on a boundary input, and every point an `expected` source reads on a boundary output, by
  replay's name rule (`unknown-*`, `ambiguous-*`, `duplicate-input`, `duplicate-output`); its CDL
  type is the port's (`value-type-mismatch`); on a Real port its `cdl.unit` is the port's unit and
  its unit row fits the port's quantity, matched by local name (`unit-refused`, cause
  `port-unit-mismatch`, `absolute-for-difference` or `difference-for-absolute`); every input is
  supplied (`input-not-supplied`). The compared outputs are those an `expected` source supplies
  (at most 4,096, `too-many-outputs`); the rest are `unverified_outputs`. The `outputs` and
  `indicators` keys are matched against the outputs (`spec-refused` with the spec reader's code),
  every indicator name resolves (`unknown-indicator`, at most 64 distinct,
  `too-many-indicators`), and the parameters resolve and type (`param-*`, `value-*`). The bounds
  come next, before the replay: each output's points at most the envelope's limit, the run's
  `instants × (1 + indicators)` together at most 16,777,216, the grid envelope's `points²`
  at most 2^32 (each `too-many-points`; without a `sampling` each count is an upper bound from
  the frames, trend samples and indicator-file samples in the window), and the trace's bytes at most `max_trace_bytes`
  (`replay-failed`, cause `trace-too-large`). The parameter edits are applied in one step before
  any frame (`param-refused`).
- **Run.** One replay over the merged inputs: recorded times, equal times allowed, the sources'
  holds, `OnRefusal::RecordAndContinue`. A frame refused for a missing sample is counted in
  `frames.refused` and opens an uncovered stretch up to the next executed frame (or to `stop`);
  the first engine refusal ends the run as `frame-refused` (its class as the cause, with
  `frame_index`, `frame_time` and the engine's message cut to 256 bytes) or `run-refused`.
- **Compare.** Both series of every output are held by zero-order hold at one set of instants:
  the grid `start + k * s <= stop`, then `stop` when the grid does not reach it. Each instant
  is masked (an indicator is false), uncovered, or compared; masked and uncovered instants are
  gaps in the band. **An indicator is false before its first sample**, so everything before that is
  masked, and a run can pass although the start of its window was never compared. Only the `masked`
  count and the masked intervals show it. An output whose engine or trend series has no sample at
  or before `start` is `no_data`, whatever follows. A Real goes through the reference's
  envelope (`funnel` or `aligned-grid`, the engine series the reference unless
  `funnelReference: "trend"`), read at the instants and never at a breakpoint between them
  (`compare-refused` when the envelope gives no result); an engine sample that is non-finite or above 2^1000 at an instant
  neither masked nor uncovered fails the output with no envelope. A Boolean or Integer is
  compared exactly, a mismatch an exceedance of 1. An indicator sample that is not Boolean or
  exactly 0 or 1 is `indicator-not-boolean`.
- **Compare by change of value** (no `sampling`, issue #746, ruled by
  the owner on 2026-11-22). Both series are step functions, the engine's held from frame to
  frame and the trend's from sample to sample. An output's instants are `start`, `stop` and every
  sample time in the window of the engine series, the trend series and its indicators, and every
  uncovered-stretch end. A step ends at a gap with its eligible left limit. A Boolean or Integer is compared
  exactly at each, which is exact in time; it has no time tolerance (#794). Under `aligned-grid`
  the [step band](../../../docs/design/aligned-grid-steps.md) sweeps each whole hold with
  summed tolerances. Each closed edge and following open stretch is judged without snapping;
  duration counts only failing stretches. Distinct times collapsing on the window axis refuse
  (`replay-failed`, cause `grid-not-increasing`). Under `funnel`, a Real's funnel is
  built around the reference's step series (the held value carried to each change, then the new
  value, so the funnel sees a step and not a ramp), the band's corners inside the window join
  the instants, a corner within the snap radius of a series instant is read as lying on it, and each
  instant's exceedance is the largest error over the stretch to the next. The snap radius is
  `4 ε (m + w)` for a window that starts at 0 and `4 ε (L + w) + 2.5 ε m` for any other. `L` is the
  window's length, `m` the larger of `|start|` and `stop`, `w` the largest half-width applied, and
  `ε` is `2^-52`. For a day at UNIX epoch seconds that is about 1e-6 s. `exceedance_time_s` is
  then exact for a staircase band and an upper bound otherwise. An eligible `stop` is
  judged and adds no time. Within a continuous span, a reference step there does not
  require the new level. If eligibility resumes only at `stop`, the new reference
  level alone sets the band: there is no carry across the gap. A masked run reads
  from its first instant to where its last stretch ends. The
  band is the funnel port's, reproducible with pyfunnel on ungapped `--bounds` files, which hold its own
  corners, while the verdict reads them snapped within that radius; the per-instant errors are
  not pyfunnel's. The receipt has no `time.sampling`, and each output's `last_sample_t` is when
  the trend last logged at or before `stop` (omitted if either series lacks a seed).
- **Optional freshness (#793).** On an unsampled reference, set e.g. `"maxGap": 60`
  only with a known refresh guarantee. Each actual output row, even an unchanged
  value, refreshes that point for 60 model seconds inclusive. A deadband alone
  guarantees no heartbeat. A mismatch still fails; otherwise any unmasked staleness,
  even during an input outage, yields `no_data`. The receipt hashes `time.max_gap`,
  the first 64 unmasked `stale_intervals` with endpoint flags, `stale_intervals_total`
  and `stale_time_s` (full totals). See `OutputReport::freshness` and the
  [boundary examples](../../../docs/design/trend-gaps.md). Without the key the last
  value is held to `stop` and the additional fields are absent.
- **Report.** Per output: `status`, `compared`, `masked`, `uncovered`, the role and tolerances
  of a Real, the half-sizes applied, `worst`, `first_exceedance_t`, `exceedance_time_s`, the
  masked intervals (at most 64) and an empty `masked_exceedance`. Real error and bound
  curves mark gaps with `nan`; split plots there, preserving any preceding left limit.
  Gapped bounds are clipped to each span. For steps these use the snapped corners
  and the judged right and left limits at the span's start and end. The body
  records the reference, `data` (`CommissionOptions::data`, `trended` by default), the edits as
  written and the edited `content_id`, the time window and sampling, the mapping's and every
  source's digest, the unit rows (at most 256), the frames, the warnings (at most 16) and the
  findings (at most 64). Every cap is a constant (`MAX_*`), never an option.

**Bounds.** A run holds the merged trends (up to 1 GiB, `TrendLimits`), the expected and
indicator series for the whole run (each sample its time and value, about four times the bytes
of short `csv` cells), the trace (up to 1 GiB, `max_trace_bytes`, checked before the replay)
and one output's held series and curves at a time (about 50 MB at 2^20 instants). The peak is
therefore a multiple of the trend files' bytes plus the trace and the series. The review of
GitHub #744 measured 3.2 GiB beyond 636 MB of expected `csv`, and 2.13 GiB beyond the `csv` of
a 16M-frame run. The allocation test (`tests/commissioning/run_cost.rs`) pins the per-frame term
only: 365 bytes a frame at 20,000 frames. Instants that round to one value are refused
(`replay-failed`, cause `grid-not-increasing`). The
receipt's complete lists are bounded at bind and the others capped by constants.

**Evidence.** `tests/commissioning/run_*.rs` and the unit tests beside each module: goldens of a
`pass`, a `fail` and a `no_data` receipt and their exceedance columns
(`tests/fixtures/commissioning/run/receipts/`, blessed with `OCE_BLESS_VERIFY=1`); the
independent `derive_run.py` (run with `python3 -I`) over a four-output case under each envelope
(a 5 s grid, an off-grid stop, an uncovered stretch) and every golden's `receipt_id`; the funnel's figures derived by hand; the engine series against
a plain frame loop; every refusal by its code and place; each bound at its limit and one past;
one receipt for chunk sizes 1, 7 and the whole run; seeded byte edits and hostile numbers that
never panic; and the M3 gate row, a perturbed synthetic trend failing with zero tolerances and
passing within its band, both golden receipts labelled `data: synthetic`.

## Fixtures and goldens

- `tests/fixtures/units/units_v1.txt` holds the bit goldens of the unit table, written by
  `tests/fixtures/units/derive_units.py` by hand and **never blessed**: when the table changes,
  run `python3 -I derive_units.py units_v1.txt` in that directory, review the diff and say in the
  pull request which rows moved and why.
- `tests/fixtures/funnel/` is the funnel differential fixture and `tests/fixtures/aligned_grid/`
  the `aligned-grid` parity goldens; [`tests/fixtures/funnel/README.md`](tests/fixtures/funnel/README.md)
  and [`tests/fixtures/README.md`](tests/fixtures/README.md) say what each file is and what
  writes it. Only `funnel/golden/` is blessed.

- The two in-repo library rules are read in place from
  `crates/oce-api/tests/fixtures/library_rules/`: their `vectors.json` files
  (`tests/in_repo_rules.rs`), `graph.cxf.jsonld` subjects and seven listed mutants.
- `tests/fixtures/receipts/*.receipt.json` are the golden receipts: the pass receipts of both
  rules, a fail receipt (`both_open_900.vectors.json`, AHU-0016's set with `both_open`'s first
  window ending at 900 s, where the delay fires) and a `no_data` receipt
  (`empty_expect.vectors.json`, one scenario expecting nothing). `tests/receipt_goldens.rs`
  compares them byte for byte and checks each `receipt_id` against a derivation of its own. They
  embed the engine version and the two rules' content ids, so a bump of the workspace version's
  major, minor or patch re-blesses them, as does a change to either bundle.
  Regenerate with `OCE_BLESS_VERIFY=1 cargo nextest run -p oce-verify`, run it again without the
  switch, and say in the pull request which receipts moved and why.
- `tests/fixtures/receipts/AHU-0016.mutants.receipt.json` is the golden receipt of AHU-0016 with
  the engine's alternate mutant set.
- `tests/fixtures/AHU-0016/` holds the alternate set:
  - `vectors.json` replaces AHU-0016's `mutants` list; `tests/mutant_mode.rs` holds its
    clock and scenarios equal to the facade's copy;
  - `mutants/` holds two hand edits and the library's `no_persistence`, each with provenance in its
    listing's `description`. `threshold_inclusive` (both thresholds read `u >= 5`, a `Not` over
    `Reals.LessThreshold`) is caught by `threshold_edge`. `no_persistence` (`persist.delayTime`
    900 to 0) is caught by `both_open`. `late_alarm` (900 to 930) survives by design: no window
    asserts the tick at 900 s;
  - the directory holds its own `vectors.json` because a mutant path cannot leave the vector
    file's directory; the subject is read in place.
- `tests/fixtures/subjects/*.cxf.json` are small subjects written for the run's tests:
  - `signals`: inputs of every type, two pairs of names that share a last segment, a bounded
    input, an assertion, a divider and pass-through outputs;
  - `hysteresis`: one `Reals.Hysteresis`;
  - `twin_asserts`: two assertions on one input;
  - `threshold` and `threshold_integer`: a Real threshold, and a mutant of it through an Integer
    threshold.
- Every subject and mutant is named `.cxf.json`, not `.jsonld`, because `oce-cxf`'s
  `parameter_grounding_corpus` test pins the count of every tracked `.jsonld` file.
- `tests/fixtures/canonical/*.json` are the canonical forms of the two rules' vector files and of
  `tests/fixtures/sets/every_field.json`, and the `spec_id` literals in `tests/canonical_form.rs`
  are their FNV-1a-128 hashes. They were derived outside this crate and **are never blessed**:
  [`tests/fixtures/README.md`](tests/fixtures/README.md) says how to derive them again.
- `tests/fixtures/note/worked_example.json` is the JSON block of the design note's "The vector
  format" section. `tests/closed_objects.rs` reads the note and requires the two to be equal byte
  for byte, so the note is on the classifier's test-read list (`scripts/ci/classify-changes.sh`)
  and an edit to it runs this suite; when that block changes, copy it again.
- `tests/fixtures/commissioning/` holds the commissioning readers' fixtures: OBC §12.7
  Listings 12.1 and 12.2 verbatim, a copy of Listing 12.1 with comments added (written for the
  tests, and labelled so), the design note's Building 33 worked spec, a hand-written spec that
  uses every key, and the canonical form of each. Its
  [README](tests/fixtures/commissioning/README.md) records where the listings come from and the
  day they were read. The canonical goldens and the `spec_id` literals in
  `tests/commissioning/canonical_form.rs` are derived by `derive_canonical.py` there, outside
  this crate, and **are never blessed**.
- `tests/fixtures/commissioning/trends/` is the trend sources' fixture: a spec, its mapping and
  three trend files, the merged golden `merged.golden.txt` and the `controllerOutput` golden
  `controller_output.golden.txt` (both **blessed** with `OCE_BLESS_VERIFY=1`), and
  `trends_oracle.txt`, written by hand-run `derive_trends.py`, which shares no code with the
  crate and is **never blessed**. `status.csv` keeps its CRLF line ends (`.gitattributes` there).
- `tests/commissioning/` is one test binary: each file is a module of `main.rs`, and a test
  there fails on a file that is not declared.
