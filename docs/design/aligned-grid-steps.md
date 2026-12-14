# A step band for commissioning without `sampling`

**Draft — #792, tracked by #1013.** Justin approved the three owner decisions below,
subject to draft review. Until a reviewed implementation lands, the
[commissioning note](commissioning.md) still governs: change-of-value rule 7 refuses
`aligned-grid` without effective sampling (`sampling-required`).

**Prerequisite:** #745 must land on `development` before #792 implementation, differential
testing or byte comparison. Record the exact post-#745, pre-#792 `development` commit SHA
in the implementation evidence and use that checkout for both comparisons, never the
zero-fill tree. Keep `aligned_grid()` and every sampled path byte-identical to that baseline,
including receipts, bounds and CLI output. Use `aligned-grid@1` with absent `time.sampling`
to identify this new case. Keep Boolean and Integer comparisons exact and logger freshness
separate (#793).

## Which levels can reach a time?

**Owner decision 1: sweep whole holds with summed local tolerances and allow intermediate
levels.** Keep the commissioning union of
frame, trend, indicator, coverage and window times, last row winning ties. Either series
can be the reference. On [window seconds](funnel-window-time.md), let `X,Y` be the time
and value ranges of eligible reference observations across the window. Per the #745
owner ruling, keep true zeros and original coordinates; never restart the clock at a
gap. Build independently in each eligible span. Justin confirmed that the held signal's
left limit at a gap opening counts toward both the time range `X` and the local width.
If the last eligible sample is at 25 s and the gap starts at 30 s on the window axis,
use its held value at `30⁻`, with endpoint `b = 30` and width `w(30)`, not `w(25)`.
The sample at 30 is excluded; no hold or tolerance reaches across the gap. Judge
isolated eligible points; none means `no_data`.

For each maximal reference hold `v` from `a` to `b`, take its closure for geometry. At every
source time `s` there, allow the summed aligned-grid half-sizes
`w(s) = atolx + rtolx·X + ltolx·|s|` and `h(v) = atoly + rtoly·Y + ltoly·|v|`.
Height stays constant, even at a jump: use each side's own level. Width varies with
source time, never the test time. In real arithmetic the swept intervals connect through their centres,
so their union has no holes. Since `s ≥ 0`, both edges are affine; the support is
`[min(a−w(a), b−w(b)), max(a+w(a), b+w(b))]` clipped to the span. Both ends matter:
at `ltolx = 2` the **later** end reaches farther left. At each time take the smallest
`v−h(v)` and largest `v+h(v)` among active holds. This preserves the aligned hull
(intermediate values allowed), with no ramps or dependence on extra test samples.

**Owner decision 2: close both edges and judge `stop` separately.** Split at support edges and union
times. At `t` include starts and ends; just left exclude starts, just right exclude ends.
Compare the right-continuous test at `t` and on the following open piece, using its old
value up to the next left limit. Attribute the larger of point and open-piece errors
to the piece start; sum only failing open lengths. Export jumps in left/exact/right order.
A step at 10 with width 1 accepts a change at 9 or 11; one representable instant farther
fails. Judge eligible `stop` alone, adding zero duration. Include a new reference level
there as a singleton with its own tolerances. At a terminal jump within one eligible
span, allow both reference levels, as in rule 10. If eligibility resumes only at `stop`
after a gap, the isolated point has no eligible predecessor: only the new level contributes.
A test-only change against a flat exact band fails.

**Owner decision 3: compare rounded binary64 edges exactly, without snapping.** Preserve
one-ulp gaps; decimal equality can fail as on the sampled grid. Use aligned sum order
and signed-zero extrema. Evaluate the endpoint formula above with each operation rounded
to binary64 (nearest, ties to even); do not search rounded interior source times for extrema.

## Proof required before lifting the refusal

- **Hand check:** reference 0, then 1 K on `[10,20)`, then 0; test always 0. With only
  `atolx = d`, neither low hold reaches `(10+d,20−d)`. For `d = 0,1,4` fail by 1 K
  for 10, 8, 2 s respectively; at 5 the low supports meet and pass. The straight chords
  in `aligned_grid.rs::bounds_over` lost all three failures in the #790 review.
- **Independent oracle:** claim ideal equivalence only where every intermediate operation
  and cut is exactly representable in binary64. Intersect `−w(s) ≤ t−s ≤ w(s)` with each
  hold in rational arithmetic. Probe cuts and rational interiors, even between adjacent
  floats. Dyadic inputs alone do not suffice. Pin both roles,
  local terms below/at/above one, gaps, ties, durations and repeat-run receipt/curve bits.
- **Rounded witnesses:** independently round exact rational results after each operation
  by choosing the nearest binary64 neighbour, breaking ties by even significand. Pin edge
  bits and open-piece errors. For a 0→1 jump at 1 with only `atolx = 2⁻⁵³`, the old hold's
  upper time edge `1 + 2⁻⁵³` rounds to 1. At the rational midpoint `1 + 2⁻⁵⁴` a test still
  at 0 passes the ideal band but fails the rounded band. A test changing at `1 + 2⁻⁵²`
  therefore fails for the full `2⁻⁵²` seconds, despite no interior binary64 time.
- **Differential:** compare unsampled #792 against the recorded baseline on the same
  seeded cases with `sampling = 1/64` s, all events
  aligned, then halve the period. Require identical output statuses except individually
  pinned witnesses: `terminal_jump` above, `missed_piece` (no tick in a failing interval),
  `missing_source` (a reaching left limit or interior source absent on the grid), or
  `range_shift` (different eligible extrema). Show the decisive tick or interval and
  ranges for each. Classify on rounded cuts: a rounded failing piece without a tick is
  `missed_piece`. Ideal disagreement alone excuses no status mismatch; reject any other
  difference pending review. A fine grid is not the oracle.
- **Limits:** refuse collapsed distinct shifted instants and non-finite geometry or errors
  with typed errors. Keep the existing non-finite engine failure. Before replay retain
  `run_bounds.rs` charges: `N = in-window sample count + 2`, `P = 2N−1` step points
  (32,768 cap), run-wide `ΣP² ≤ 2³²` for aligned Reals and the indicator-weighted run
  cap, respecting lowered limits. At most `N` holds add `2N` cuts; sort and sweep active
  extrema in `O(N log N)` time and linear space. Pin counts at each cap and refusal one over.
