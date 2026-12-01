# `SampleTrigger` before `t = 0`

**Design note, written before any code.** It records a divergence between the engine's
`CDL.Logical.Sources.SampleTrigger` and the pinned `SampleTrigger.mo` when a model starts at
negative time, with the evidence, and asks for a decision on the fix. Nothing is built before the
note is reviewed. Paths are repository-relative; `blocks/` abbreviates `crates/oce-blocks/src/`;
line numbers are at `development` 21ef42eb.

## What the pinned source says

`third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/Logical/Sources/SampleTrigger.mo`
fixes its first instant at the start of the simulation:

```modelica
initial equation
  t0=Buildings.Utilities.Math.Functions.round(
    x=integer((time)/period)*period+mod(shift,period),
    n=6);
equation
  y=sample(t0, period);
```

`integer` rounds toward negative infinity, so the instants are `mod(shift, period) + k·period`
for every integer `k`, negative ones included; the first that fires is the first at or after the
start time. For a start time in `[0, period)` this is the engine's rule. For a negative start time
it is not.

## What the engine does

`blocks/logical.rs:535-541` documents the instants as `phase + k·period` with `k ≥ 0` "at CDL
start time `0`". The state word holds the last fired index, seeded to `-1`
(`init_state`, `blocks/logical.rs:642`), and `update_state` stores `k.max(last_k)`
(`blocks/logical.rs:681`). A frame at `t < phase` has `k < 0`, so the word stays `-1` and the
block fires nothing until `t = phase`. `on_grid` also requires `k ≥ 0`
(`blocks/logical.rs:611`), and `validate_sample_trigger` expects `index.max(-1)`
(`blocks/state_contract.rs:173-175`, pinned by `logical_tests.rs`'s
`the_state_contract_accepts_exactly_the_word_s_domain`, `ok(-1, -0.5)`).

## Evidence

- **OpenModelica 1.27.2**, the two equations above with `period = 86400`, `shift = 0`, simulated
  from `-660000 s` to `0 s`: a `when y` counter fires 8 times, at `-604800`,
  `-518400`, ..., `-86400` and `0`.
- **The engine**, the same block driven by the frame driver's initial flag at 60 s frames over the
  same span: one instant, at `0`.
- **Consequence in a library class.** `Buildings.Controls.OBC.Utilities.OptimalStart` samples its
  history on a midnight `SampleTrigger`. Against the Buildings Dymola reference results, the
  flattened fixtures under `crates/oce-cxf/tests/fixtures/utilities/` match `tOpt` at 37 of 101
  instants for `OptimalStartCoolingNegativeStartTime` (start `-660000 s`) and 67 of 101 for
  `OptimalStartHeating` (start `-172800 s`). Moved forward by whole days, as
  `crates/oce-conformance/tests/utilities_optimal_start_lbnl.rs` replays them, they match 101 of
  101, and so do the true start times on a local build that stores the start index (option (b)
  below, with the warned mark left out; 1 s frames never set it).

## Options

- **(a) Keep the rule and document it.** State that a `SampleTrigger` fires no instant before
  `t = 0`, and that hosts starting a model at negative time must move their clock. Smallest; leaves
  a real divergence from the pinned source.
- **(b) Store the start index, negative included, in the one word.** At the
  initial frame store `k` rather than `k.max(-1)` and drop the `k ≥ 0` term of `on_grid`. The
  word's encoding needs room for negative unwarned and warned indices: today `w ≥ -1` is unwarned
  and `w = -(k + 2) ≤ -3` is warned with `k ≥ 1`, which uses the whole negative half. One
  re-partition bounds `|k| < 2^62`, refusing through `time_is_representable` a time whose index
  falls outside, and maps negative indices into the space below `-(2^62 + 2)`. Every word a
  model starting at `t ≥ 0` can reach today keeps its value, so no state golden, snapshot or blob
  changes for those models. `validate_sample_trigger` then expects the model time's index exactly.
- **(c) Add a second state word holding the anchor**, as the sampled `Discrete` family does with
  `initial_sample_time` (`blocks/discrete_sampled.rs:58`). Cleanest encoding; changes
  `state_len`, so every content id and blob with a `SampleTrigger` changes.

## Recommendation

**(b)**: it follows the pinned source, it is local to `SampleTrigger` and its state contract,
and it leaves every model that starts at `t ≥ 0` bit-identical. The implementation PR would carry
the encoding with its boundary controls, the OpenModelica comparison above as a test, and the two
negative-start OptimalStart replays at their true start times.

## Decisions

1. Fix, or document (a)?
2. If fix: one word (b) or two (c)?

## Evidence that can be rerun

The OpenModelica model, simulated with
`simulate(SampleNeg, startTime=-660000, stopTime=0, numberOfIntervals=100, outputFormat="csv")`:

```modelica
model SampleNeg
  parameter Real period = 86400;
  parameter Real shift = 0;
  parameter Real t0(fixed=false);
  Boolean y;
  Integer n(start=0, fixed=true);
initial equation
  t0 = integer(time/period)*period + mod(shift, period);
equation
  y = sample(t0, period);
  when y then
    n = pre(n) + 1;
  end when;
end SampleNeg;
```

`n` steps at each of the 8 instants listed above. The engine side is the block's own test
harness in `blocks/logical_tests.rs` (`run`) with frames from `-660000` to `0` every 60 s.
