# The funnel on window-relative time

**Scope after #745 (2026-12-13).** The axis still applies to every span. Claims
about reproducing bounds with pyfunnel apply only to ungapped series. See the
[commissioning note](commissioning.md) for clipped bounds and gap markers.

**Design note for issue #795, written before any code, ruled on 2026-11-28 and amended after
review the same day (see [Rulings](#rulings)).** A commissioning comparison builds LBNL funnel's
tube on the times it is handed, and funnel's equality is relative to the largest of them, so the verifier's time
tolerance grows with how far the window lies from model time zero. This note builds the
commissioning comparison on times relative to the window's `start`, on both paths, and says
what the `--bounds` files then hold, how the pyfunnel evidence is kept, what the arithmetic costs,
and what the corner snap radius becomes. The [commissioning note](commissioning.md) stays the
authority for shipped behaviour; its amendment ships with the implementing PR, as the
[vector work budget note](vector-work-budget.md) did for the vectors note. Paths are
repository-relative; `verify/` abbreviates `crates/leverage/oce-verify/src/`.

**As landed** *(2026-12-01, issue #795)*: built as ruled, in `verify/commissioning/window_time.rs`
(the axis, the read-back by index and `start ⊕ c'`), `compare_output.rs`, `compare_change.rs`,
`change_of_value.rs` (`snap_radius`, ruling 5) and `decode_sources.rs` (ruling 9); the
commissioning note is amended in place, dated. Every receipt, oracle line, bit golden and `oce`
transcript of a window at zero is byte-identical, and so are the two windows the tests run that
do not start at zero (`start: 5` and the grid case `5..42`): no figure moved. `derive_run.py`
gained the shift, the radius and offset cases (five change-of-value cases at `2^30` and `2^40`, one
step in decimal epoch seconds, and the grid oracle case at `2^40` on both envelopes), each equal
to the crate bit for bit and, at a power-of-two offset, to the case at zero figure for figure,
its `--bounds` files byte for byte. The `ltolx > 3` gap is stated in the commissioning note
("The corner snap"). The vectors' `within` windows (issue #827, built in the same PR) are not
shifted: a vector clock holds at most 2^24 ticks, so funnel's equality spans under two
thousandths of a step there, and a measured sweep found no verdict the distance from zero moves
but a tie rounding decides either way; the vectors note states the bound ("The time axis of a
window").

## The defect

Funnel normalises `x` by its magnitude and then compares with `equ`, `|a - b| <= 1e-10 ·
max(1, |a|, |b|)` (`verify/funnel/equality.rs`):

- `Extent::of` takes `magnitude_x = max(max_x, |min_x|)` and `normalised` divides every `x` and
  every half-width by it when it exceeds `1e-5` (`verify/funnel/tube_size.rs`). Normalised `x`
  then lies in `[-1, 1]`, where `equ` is an absolute `1e-10`. In seconds that is `1e-10 · m`,
  `m` the window's largest time magnitude.
- That one equality decides whether two reference points are one point and whether a slope has
  changed (`verify/funnel/corners.rs`), and every intersection and vertical in loop removal
  (`verify/funnel/loop_removal.rs`), all on normalised `x`.
- Both commissioning paths hand the funnel recorded model seconds: the grid path its instants
  `start + k · s` (`verify/commissioning/prepare.rs`, `compare_output.rs`), the change-of-value
  path its step series (`compare_change.rs`).

| Window's largest time `m` | `equ` in seconds, `1e-10 · m` | Snap radius today, `4 ε (m + w)`, `w = 1` |
| --- | --- | --- |
| 86,400 (a day from 0) | `8.6e-6` | `7.7e-11` |
| 1.7e9 (epoch seconds) | 0.17 | `1.5e-6` |
| 1e12 | 100 | `8.9e-4` |
| 2^53 | `9.0e5` (ten days) | 8 |

The delta review of GitHub #790 measured, at window times around 1e12 s, a trend exactly equal to
the engine failing with 24 s outside: a false fail, not a false pass. It predates GitHub #790.

**How a spec reaches such times.** Trend times are model seconds from `time.origin`
(commissioning note, "Sources, sampling and time"), so a spec whose origin is the trend's own day,
as the Building 33 spec's `2018-06-07T00:00:00-07:00` is, compares near zero. A spec whose trends
carry epoch seconds and whose window is written in them does not. OBC §12 does not fix the origin:
§12.6 says only that "the data used in the example begins at midnight on June 7 2018", §12.5.1 and
§12.7.3 give "time in seconds" in the first column, and §12.7.3's simulation runs
`startTime=0, stopTime=3600` ([OBC Verification](https://obc.lbl.gov/specification/verification.html)).
Nothing in §12 makes a window's distance from zero part of the verdict, and §12.7.2 defines `atolx`
and `rtolx` as tolerances "in the independent variable, e.g., in time", not in its magnitude.

**Correcting the issue text.** "The largest time a spec accepts, 2^53" is the bound on an
**integer** token (`MAX_TIME_INTEGER`, `verify/limits.rs`; `fields::real` refuses a larger integer
as `integer-out-of-range` with "write it as a real"). A window end written as a real is any finite
number (`decode_sources::window` checks only `start <= stop`), and
`tests/commissioning/run_bounds.rs` runs a window at `1.0e16` with a 2 s sampling. The engine's
own frame bound is `f64::MAX / 4` (`MAX_FRAME_TIME_MAGNITUDE`, `crates/oce-graph/src/frame.rs`).

## The design

**The comparison's `x` is seconds since the window's start.** For each output, before the
envelope, every time handed to it is `x' = x ⊖ start` (`⊖` the rounded binary64 subtraction),
computed once from the recorded time; the envelope is built and read on `x'`. Nothing else moves:

- **`funnel()` and `aligned_grid()` are unchanged.** The translation is the commissioning caller's
  (`compare_output.rs`, `compare_change.rs`), which knows the window. The library functions stay
  funnel's and `oce-conformance`'s arithmetic on whatever they are given.
- **Reported times stay recorded times.** A series instant is never recomputed from `x'`: every
  instant, `first_exceedance_t`, `worst.t`, a masked interval's ends and `last_sample_t` are read
  from the original array by index. Only a band corner that becomes an instant (the
  change-of-value path's `with_corners`) is new, and it is reported as `start ⊕ c'`.
- **Durations are differences of `x'`**: `exceedance_time_s` and the stretches.
- **The shift is skipped when `start == 0.0`** (either sign). Every window that starts at zero then
  runs the code it runs today, with no argument about signed zeros (`x ⊖ 0.0` is `x` but for
  `-0.0 ⊖ -0.0`, which is `+0.0`, and a fixture writes `"start": -0.0`).

**What it amends in the commissioning note.** The implementing PR amends, dated:
- "Envelope", item 1 (the rectangle half-width `max(atolx, rtolx · range_x, ltolx · |x_i|)`): `x_i`
  is time since `start` for a window not at zero;
- decision 12 ("funnel's tolerance arithmetic, unmodified"): still unmodified, applied to `x'`;
- decision 16 ("an explicit `window` in model seconds"): the window and every reported time stay
  model seconds, and only the envelope's axis is relative;
- "CLI" (the `--bounds` list) and decision 37: the four bound files are on the relative axis;
- "As landed: the change-of-value comparison", readings 6 ("What is pyfunnel's": pyfunnel run on the
  relative files reproduces the bounds) and 8 ("The corner snap": the radius of ruling 5).

**What the funnel sees then.** `m` becomes `L' = max(|stop'|, |start'|) = stop ⊖ start`, the
window's length. `equ` is `1e-10 · L'` seconds: `3.6e-7 s` for an hour, `8.6e-6 s` for a day,
`3.2e-3 s` for a year, wherever the window lies. The tolerance terms read:

| Term | Before | After |
| --- | --- | --- |
| `atolx` | seconds | unchanged |
| `rtolx · range_x` | `range_x = stop - start` | the same value: the range of `x'` is `stop' - 0` |
| `ltolx · \|x_i\|` | proportional to time since model zero | proportional to time since `start` |
| zero half-size fallback, `rtolx · magnitude_x` | `m` | `L'` (a window of one instant then falls to the `1e-10` floor) |
| `1e-10` floor, `bound_at`'s `equ((x1 - x0)(x - x0), 0)` | seconds, seconds² | unchanged |

`ltolx` is the one tolerance whose meaning changes, for a window that does not start at zero: a
local `x` tolerance on a time axis measured from model zero depends on `time.origin`, which §12
leaves open; measured from `start` it depends only on the spec's window.

## The arithmetic of the shift

Let `u = ε / 2 = 2^-53` and `L = stop - start`.

- **Exact in the common case.** By Sterbenz's lemma `x - start` is exact when `x` and `start` have
  one sign and lie within a factor of two (`start / 2 <= x <= 2 start` for `start > 0`). A window
  far from zero (`start >= L`) is therefore shifted exactly at every instant: epoch seconds up to
  54 years past `start`, and every case in the issue. The difference is also exact whenever it is
  representable, as for integer times below 2^53.
- **Otherwise one rounding at the window's own scale.** When `start < L` (a window close to zero,
  or one crossing it), `x - start` may round, by at most `u |x - start| <= u L`: an error at the
  scale of the relative times, the scale the funnel then works at. It is not the error the issue
  is about, which is `1e-10 · m`, at the scale of the recorded times.
- **Durations.** When both shifts are exact, `x1' ⊖ x0'` and `x1 ⊖ x0` round the same real number,
  so every duration is bit-equal to today's. When one rounded, a duration differs by at most
  `u L` per end.
- **Back to recorded time.** `start ⊕ c'` rounds by at most `u |start + c'| <= u m`: half a unit
  in the last place of the recorded times, their own resolution. It touches only corners and only
  where they are reported; the verdict is decided on `x'`.

So the shift removes the `1e-10 · m` equality without adding any error larger than the recorded
times' own half ulp, and adds none at all for a window far from zero.

## The corner snap radius

GitHub #790's reading 8 snaps a corner within `4 ε (m + w)` of a series instant onto it
(`snap_radius`, `verify/commissioning/change_of_value.rs`). It derives the radius by counting the
roundings between a corner the inputs put on an instant and that instant: four in the funnel at
scale `m`, the decimal parse of the sample time and of the instant, `u m` each, and the
half-width's. The rule it serves: a verdict is never decided by rounding.

**After the shift (owner ruling 5).** For a window that is shifted, the snap is done on `x'`
against the shifted instants, with radius

> `r = 4 ε (L' + w) + 2.5 ε m`,

`L' = stop ⊖ start` the window's length, `w` the largest half-width applied, `m` the window's
largest recorded time magnitude. The terms, with `X` a sample time and `Y` an instant as written in
decimal:

| Source | Bound |
| --- | --- |
| the decimal parse of `X` and of `Y`, at the recorded scale | `2 u m = ε m` |
| the two shifts, `X ⊖ start` and `Y ⊖ start` (zero far from zero) | `2 u L' = ε L'` |
| the funnel's four roundings, now at scale `L'` | `u (3 L' + w)` |
| `atolx`: its parse | `u w` |
| `ltolx`: its parse and the product, plus `ltolx` times the error of `x'`, `u (m + L')` | `2 u w + ltolx · u (m + L')` |
| `rtolx`: its parse and the product, plus `rtolx` times the range's error (the two ends' parses, `2 u m`, and the shift, `u L'`) | `2 u w + rtolx · u (2 m + L')` |

So the corner as computed and the instant are within:

- `ε m + 2.5 ε L' + ε w` under `atolx`;
- `(1 + 0.5 ltolx) ε m + (2.5 + 0.5 ltolx) ε L' + 1.5 ε w` under `ltolx`;
- `(1 + rtolx) ε m + (2.5 + 0.5 rtolx) ε L' + 1.5 ε w` under `rtolx`.

**Validity.** Each is inside `r` while `rtolx <= 1.5` and `ltolx <= 3`: the `m` term binds
(`1 + rtolx <= 2.5`, `1 + 0.5 ltolx <= 2.5`). `rtolx <= 1.5` is today's range, and a larger
`rtolx` makes the half-width more than one and a half ranges, which puts every corner outside the
window, where none is snapped. A commissioning spec does not refuse `ltolx > 3` (the vector reader
refuses `ltolx > 1`, where "funnel's loop removal defines no result"). Above 3, `r` is not proved
for a corner near `start` far from zero. The implementing PR either shows funnel refuses such a
comparison (`compare-refused`) or states the gap in the commissioning note.

**At zero the shift is skipped (ruling 4), and so is the new radius:** a window with
`start == 0.0` runs today's code, `4 ε (m + w)`, whose derivation already charges the parse at
`m = L'`, so every snap there is today's.

| Window | `m` | `L'` | Radius today, `4 ε (m + w)` | Radius after, `w = 1` |
| --- | --- | --- | --- | --- |
| a day from 0 | 86,400 | 86,400 | `7.7e-11` | `7.7e-11` (today's: no shift) |
| a day at epoch seconds | 1.7e9 | 86,400 | `1.5e-6` | `9.4e-7` |
| a day at 1e12 | 1e12 | 86,400 | `8.9e-4` | `5.6e-4` |
| a day at 2^53 | 2^53 | 86,400 | 8 | 5 |

The radius still grows with `m`. What grows is only the parse of decimal times, which the recorded
times carry at their own resolution: at epoch seconds about four units in the last place
(`2.4e-7 s`). The tolerance defect of issue #795 is `funnel`'s equality, which now works on `L'`.

## What the files hold

`oce verify --commission --out DIR` writes `errors.csv` per output and, under `--bounds`,
`reference.csv`, `test.csv`, `lowerBound.csv` and `upperBound.csv`, each pyfunnel's two-column
shape through `format_g16` (`crates/leverage/oce-cli/src/commands/commission_out.rs`).

| File | After this change |
| --- | --- |
| `errors.csv` | unchanged: the comparison's instants in recorded model seconds and their exceedances |
| the four `--bounds` files | the envelope's own input and output: `x` in seconds since the window's `start`, which the receipt records as `time.window.start` |
| `receipt.json` | no new key; its times are recorded model seconds as before |

For a window at zero the files are byte-identical. For any other, pyfunnel run on `reference.csv`
and `test.csv` draws `lowerBound.csv` and `upperBound.csv`: the property the change-of-value
section's rule 6 states, kept.

## The pyfunnel evidence

- **The differential is untouched.** `tests/funnel_differential.rs` holds `funnel()` to what
  pinned `pyfunnel==2.1.1` wrote for funnel's 17 cases and 49 hostile ones
  (`tests/fixtures/funnel/`), and `funnel()` does not change. Its fixture is captured, regenerated
  only by an issue that says so, and this is not one; the bit goldens under `funnel/golden/` do not
  move. The hostile cases `huge_x_magnitude`, `identical_epoch_seconds_tenth_steps` and
  `x_beyond_exact_integers` keep pinning that pyfunnel, given recorded epoch times, reads
  neighbouring instants as one: that remains true of `funnel()`, and stops being true of the
  verifier.
- **What is fed to pyfunnel** is what `--bounds` writes: the window-relative series. Those are
  ordinary series starting at `x = 0`, the class the differential already covers, so no new
  capture is needed (ruling 6).
- **Receipts and transcripts of windows at zero stay byte-identical**, by the skip: the Building 33
  day (`0` to `86400`), every run fixture under `tests/fixtures/commissioning/run/` but one, and
  every `oce` transcript under `crates/leverage/oce-cli/tests/fixtures/`. The windows the tests
  **run** that do not start at zero:
  - `start: 5` in the fixture `run/change_of_value/one_sample_before_start`, read by
    `run_change_edges.rs` and `run_change_readings.rs`. Its times are integers, so every shift is
    exact, but the funnel's normalisation magnitude changes (from 30 to 25), so its figures are
    expected equal and the implementing PR names any figure that moves;
  - `start: 5, stop: 42, sampling: 10` on the grid path, in
    `tests/commissioning/run_comparison.rs`
    (`window_ends_between_and_outside_samples_hold_the_sample_before`), which pins the instants
    `[5, 15, 25, 35, 42]` and a pass: expected equal, named if it moves;
  - `1.0e16` in `run_bounds.rs`, which tests a refusal and a run, not figures.

  The `"start": -0.0` and `1e-7` windows are not runs: they are parse and canonical-form fixtures
  (`tests/fixtures/commissioning/every_field.json` and its canonical copy, read by the
  canonical-form, listing, schema and hostile-bytes tests, and
  `src/commissioning/canonical_tests.rs`), which read a window and never compare over it.

## Rulings

Ruled on 2026-11-28, on GitHub #819. The owner ruled decisions 1, 2, 4, 7 and 8 explicitly, and
that a follow-up issue covers the same defect in the vectors' `within` windows (see
[Out of scope](#out-of-scope)). After review the owner ruled decision 5 too, reversing it to the
first draft's alternative. Decisions 3 and 6 were put to the owner as accepted as the note
recommends unless the owner objected, and none was raised. Decision 9, added after review, is
accepted as recommended under the project's rule that hostile input is refused with a typed error.
Each ruling keeps what it rejected.

1. **Shift, do not refuse.** *Owner ruling, 2026-11-28.* Build the comparison on `x - start`, and
   add no bound on the window's magnitude. Rejected: a typed refusal alone (`window-too-far`): a
   bound low enough to keep `equ` under a tenth of a second is about `1e9`, which refuses
   epoch-second trends, legitimate §12 data; and it would refuse the `1.0e16` window `run_bounds.rs`
   runs. Rejected: both: after the shift a window's distance from zero costs only the recorded
   times' own resolution, which the grid path already refuses where it repeats an instant
   (`grid-not-increasing`).
2. **The shift is the commissioning caller's; `funnel()` and `aligned_grid()` stay as they are.**
   *Owner ruling, 2026-11-28.* Rejected: shifting inside `funnel()`, which breaks the port's parity
   with pyfunnel on every hostile case whose `x` does not start at zero and changes the vectors'
   `within` windows, which share it (`verify/tolerance.rs`).
3. **Both envelopes, both paths.** *Accepted as recommended, 2026-11-28.* The grid path and the
   change-of-value path shift, under `funnel` and under `aligned-grid`, so `ltolx` and the
   `--bounds` axis have one meaning per run. Rejected: `funnel` only: `aligned-grid` has no relative
   equality and is unaffected by the defect, but `ltolx` would mean time since zero under one
   envelope and since `start` under the other, and the `--bounds` axis would depend on the envelope.
4. **Skip the shift when `start == 0.0`, so windows at zero run today's code.** *Owner ruling,
   2026-11-28.* Rejected: shifting always and arguing byte identity, which is true but for `-0.0`
   samples under a `-0.0` start.
5. **Snap radius `4 ε (L' + w) + 2.5 ε m` for a shifted window, keeping the decimal parse of the
   inputs; today's `4 ε (m + w)` for a window at zero.** *Owner ruling, 2026-11-28 (after review),
   reversing the first draft's recommendation.* A step lying exactly at the time tolerance and
   logged in decimal epoch seconds is still snapped, so a verdict is never decided by rounding (the
   rule of GitHub #790's reading 8). Valid while `rtolx <= 1.5` and `ltolx <= 3` ([The corner snap
   radius](#the-corner-snap-radius)). At zero the shift and the new radius are both skipped, as
   ruling 4 requires. Rejected: the relative-only radius `4 ε (L' + w)`, the first draft's
   recommendation and the issue's formula. It does not charge the parse of decimal times, so an
   exactly-at-tolerance step in decimal epoch seconds, whose computed corner misses its instant by
   one rounding unit (up to `ε m`, about `3.8e-7 s`, against a radius of `7.7e-11 s` for a day),
   would fail on rounding alone.
6. **No new pyfunnel capture.** *Accepted as recommended, 2026-11-28.* The relative series are in
   the class the differential covers. Rejected: capturing GitHub #790's 1e12 case, relative, as a
   hostile case: it proves nothing `funnel()`'s existing cases do not, and moves three pinned counts
   and the fixture README.
7. **`--bounds` files on the relative axis; `errors.csv` and the receipt on recorded time.** *Owner
   ruling, 2026-11-28.* Rejected: adding `start` back to the bound files (one axis for all five
   files and the receipt, the strongest alternative): pyfunnel run on those files rebuilds the
   large-magnitude tube, so those files would not reproduce the verdict, and `%.16g` of epoch seconds keeps only
   microseconds, so the relative series cannot be recovered from them exactly.
8. **No receipt key.** *Owner ruling, 2026-11-28.* The receipt names the envelope (`funnel@a12fa96`)
   and the engine version, which fixes the axis; the workspace is already at 0.6.0 since the v0.5.0
   tag, so standing rule 10 needs no bump. Rejected: a `time_axis` key, which moves every receipt,
   windows at zero included.
9. **A window whose length is not finite is refused, as `invalid-window`.** *Accepted as
   recommended, 2026-11-28.* The window reader checks that each end is a finite real and that
   `start <= stop` (`decode_sources::window`), so `start = -1.7e308, stop = 1.7e308` is read, and
   `stop - start` is infinite. Every term the shift builds on `L'` would then be infinite or NaN:
   the funnel's normalisation, `rtolx · range_x` and the radius. The funnel refuses a non-finite
   sample (`NonFiniteSample`) or envelope (`NonFiniteEnvelope`) only once it has the series, and
   nothing refuses an infinite range before it. So the spec reader refuses a window whose
   `stop - start` is not finite, with the existing code `SpecErrorKind::InvalidWindow`
   (`invalid-window`, "the vector reader's words for the same defects",
   `verify/commissioning/error.rs`) and a detail naming the length. This is **not a limit on the
   window's distance from zero** (ruling 1 stands): every window whose length is a finite binary64
   is read, wherever it lies, `1.0e16` and `-1.7e308 .. -1.6e308` included. Rejected: a new code
   (`window-too-long`), when the defect is a window the format cannot hold, which `invalid-window`
   already names; refusing at the comparison (`compare-refused`), after the replay has run.

## Test plan

- **Edge cases.** The acceptance's trend equal to the engine at offsets 0, 1, 1e6, 1.7e9 and 1e12 s,
  passing on both paths and both envelopes, and a step one second past `atolx` failing; an unlogged pulse
  of 0.01 to 0.5 s still failing at each offset; a window crossing zero, one ending at zero, one of
  one instant, `start = -0.0`; a window with `start < L` whose shifts round; `ltolx` at an offset,
  its band equal to the same case at zero. A step exactly at the time tolerance, logged in decimal
  epoch seconds (a sample at `1700000000.1` with `atolx` `0.3` meeting an instant at
  `1700000000.4`), passes on the change-of-value path (ruling 5); the relative-only radius fails it,
  as a mutant. `rtolx` at 1.5 and `ltolx` at 3, the edges of the radius's validity. A window
  `-1.7e308` to `1.7e308` is refused as `invalid-window` with no replay, while `1.0e16` to
  `1.0e16 + 86400` and `-1.7e308` to `-1.6e308` are read (ruling 9).
- **Goldens.** Every receipt, run fixture, bit golden and `oce` transcript byte-identical; the
  snap radius tests (`change_of_value_tests.rs`) restated as ruling 5's radius for a shifted
  window and today's at zero, with the case one representable time past the radius failing.
- **Oracle.** `derive_run.py` gains the shift and recomputes the offset cases independently; a
  case at offset `o` equals the case at zero, figure for figure with times plus `o`, wherever the
  shifts are exact (dyadic times, `o` a power of two); its `--bounds` files equal the zero case's
  byte for byte.
- **Determinism.** The offset cases' receipts as goldens, one id for two runs and every chunking,
  as the change-of-value evidence does today. Mutants: no shift; shift without adding `start`
  back to a corner instant; instants recomputed from `x'`; the radius without its `2.5 ε m` term;
  the radius on `m` alone.

## Out of scope

- **#792** ([aligned-grid steps](https://github.com/jscott3201/open-control-engine/blob/development/docs/design/aligned-grid-steps.md)). Decision 3 also shifts the
  unsampled step band's input; its rounded edges have no funnel snap.
- **#793** (a gap limit for a trend that stops logging) and **#794** (a time tolerance for Boolean
  and Integer outputs): neither depends on the time axis; both read `x'` durations if built after.
- **The vectors' `within` windows** (`verify/tolerance.rs`) hand the funnel trace times too, and
  share the defect for a vector clock far from zero. The owner ruled that a follow-up issue covers
  them; it is cut from this note's rulings and is not part of this build.
- `funnel()`, `aligned_grid()`, the pyfunnel fixture and its capture.
