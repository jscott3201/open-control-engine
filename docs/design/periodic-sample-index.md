# Periodic sample boundaries

`SampleTrigger`, `Sampler`, `ZeroOrderHold`, `FirstOrderHold` and `UnitDelay` use the same
index for execution, time admission and snapshot validation (issue #919). A relative tolerance
alone loses boundaries: `31536000 + 8*0.3` rounds about 1.49 ns below the intended boundary
at `31536002.4`. A 0.6 s sampler with the old 0.6 ns allowance takes that input one frame late.

## Decision

Use the supplied binary64 frame time `t`, period `P > 0` and block anchor `a`. The anchor is
the computed folded phase for a trigger and the six-decimal Buildings start origin for the
four sampled blocks. Define the real boundary `b = a + kP`, its clock unit
`U = ulp(max(|b|, |a|))`, and `tol = min(1e-9 + 4U/P, 1/4)` in cells. `ulp` is the spacing
of the positive binade, including at a power of two; for zero and subnormals it is `2^-1074`.

Compute `q = (t-a)/P`, `c = floor(q)`, `f = q-c` with separately rounded operations.
An integral position is on-grid. Otherwise compare `1-f` with the tolerance of **boundary
c+1**; if within it, advance to `c+1`. Otherwise keep `c`. The first-frame gate also tests
`f` against the tolerance of **boundary c**. Its trailing endpoint is open for `SampleTrigger`,
closed for `UnitDelay`; the leading endpoint is closed for both. The other three classes
always take the first input. The tolerance is never added to a large quotient.

## Arithmetic error and the host domain

For each boundary being compared, use the following bound `E` in **cells**. Evaluate the
bound in real arithmetic (or round it outwards); `fl` denotes binary64 round-to-nearest,
ties-to-even, without FMA:

```text
d = fl(t-a)                q = fl(d/P)
B = fl(a + fl(k*P))        V = ulp(max(|B|, |a|))
E = ulp(|d|)/P + ulp(|q|) + 2*ulp(1) + 4*|V-U|/P
domain: 1e-9 + 4U/P + E < 1/4
```

Non-finite intermediates have no resolution guarantee. The host can use worst-case spacings
over its clock interval. This condition concerns the **supplied** time: repeatedly accumulating
a rounded `dt` can drift from the intended clock.

1. The rounded subtraction and division differ from the real cell position by at most
   `ulp(|d|)/(2P) + ulp(|q|)/2`. Bounding by the displayed full ulps works on either side of
   a binade transition. The domain implies `ulp(|q|) < 1/4`, so adjacent integer candidates
   are exactly representable.
2. Forming `f` and `1-f` costs at most one `ulp(1)` together: both differences before
   rounding lie in `[0,1]`. Reconstructing the boundary affects **only the selected clock
   unit**. Charge `4*|V-U|/P`, including when `B` rounds onto a power of two. In-domain
   even `1e-9 + 4V/P` is below `1/4`; the other `ulp(1)` covers the rounded decimal
   constant, division and addition. Scaling the unit by four is exact. Capping cannot
   increase the discrepancy.
3. In the resolvable domain, a frame within `tol-E` cells before the boundary reaches it; one more than `tol+E`
   cells before it does not. Within the `2E` band either decision is permitted, deterministically.
   The bound also applies to the first-frame gate's trailing edge.
4. In the resolvable domain, **at or after** `b` the index has reached `k`, even if `E` exceeds
   `tol`. Let `w = fl(kP)`.
   Monotonicity of rounding gives `d >= w` and `q >= fl(w/P)`. For nonzero `k`, rounding
   the product can lose at most `ulp(|w|)/(2P)` cells. Rounding `w/P` can lose at most
   `ulp(|w|)/P` more: its magnitude is about `|k|` (normal), and its binade spacing is at
   most twice `ulp(|w|)/P` by binary scaling. A subnormal product is exact because `k` is
   integral and `P` is a multiple of the smallest subnormal. Also `ulp(|w|) <= 2V`: if
   `M = max(|a|,|B|)`, a representable `|w| > 2M` exceeds `2M` by at least the spacing
   above `2M`; adding `a` then cannot round back to magnitude `<= M`. Hence any deficit
   is at most `3V/P`. The four-unit window covers it; `1e-9` covers the rounding of the
   fractional comparison. At `k=0`, subtraction cannot change sides. The cap is inactive
   in-domain.

**Outside the domain**, firing-frame accuracy is unspecified. For admitted frames the rounded
position is monotone in `t`. Within a floor cell the threshold for its successor is constant
and `1-f` is nonincreasing. The next cell starts at least at that successor. Where adjacent
indices are no longer distinguishable, positions are already integral. This proof includes
negative clocks passing a power of two toward zero. A validator asks for exactly the index
execution writes; the band does not admit a second index on restore.

## Rounded-origin restore

Shipped code tried to recover the origin's multiplier with `round(t0/P)`. At `start = -2^50`,
`P = 0.3`, it reconstructed `-1125899906842624.50`; initialization actually wrote
`-1125899906842624.25`. To test a stored origin, try the initializer at the current time
and at the origin itself when eligible. If neither is a witness, binary-search the ordered
finite start times up to the current time for the first one whose initialized origin is at
least the stored one. The initializer is monotone; bit equality there is necessary and
sufficient. This fallback takes at most 64 bisections, only during validation. It needs
neither a saved start time nor a new snapshot layout.
This tests what the initializer can produce; at extreme magnitudes (around `2^114 * P`)
it can accept an origin whose witness start would fail the separate `i64` sample-index admission check.
