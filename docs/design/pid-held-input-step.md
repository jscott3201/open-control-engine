# The exact held-input PID step

**Design note for [#1207](https://github.com/jscott3201/open-control-engine/issues/1207).** It
states, as a normative algorithm, the step that the [hold note](block-wise-hold.md) (§5) left
out: how `Reals.PID` and `Reals.PIDWithReset` move their integrator and filter states across one
interval in which the error is held. The build step is B7 of the hold note, in two parts:
[#1229](https://github.com/jscott3201/open-control-engine/issues/1229) transcribes the listing
into `crates/oce-blocks/src/held_input/pid_step.rs`, and
[#1214](https://github.com/jscott3201/open-control-engine/issues/1214) makes the two classes call
it. Both are built. This note itself changed no engine code, golden or published claim. It adds a reference under
`tools/pid-held-input-step/`: the listing transcribed line for line, an independent oracle, and a
fuzz driver.

**The listing in §3 governs.** The prose around it explains and argues; where prose and listing
disagree, the listing is right and the prose has a defect. A kernel is a transcription of the
listing, step for step, and nothing else in this note is to be transcribed.

Every question it raised is decided (§10). The listing was reviewed once after it was written:
an independent transcription from this text agreed with `listing.py` bit for bit, and the
review's text changes are in this version; the listing's arithmetic has not changed since.

## 1. The problem and its exact solution

The notation is the hold note's. `T = Ti·Ni`, `τ = Td/Nd`, `ρ = T/τ`, `r = k·e/Ti` (the integral
rate, not the block's parameter `r`), `P = k·e`, `c = r·T = k·Ni·e`, and
`D₀ = k·Nd·(e − x_D)`, the derivative term at the start of the interval. These name mathematical
quantities. None of them is an instruction to form the value that way: `T`, `τ` and `ρ` overflow
and underflow on legal parameters, and the listing never forms `T` or `τ` at all.

With the error `e` held over an interval of length `h`:

- the filter state obeys `x_D′ = (e − x_D)/τ`, so `x_D(t) = e + (x_D(0) − e)·exp(−t/τ)` and the
  derivative term is `D(t) = D₀·exp(−t/τ)`;
- the unlimited output is `w = P + D + x_I`, and the excess over a limit `L` is `ε = w − L`;
- between the limits `x_I′ = r`, so `w′ = σ` with `σ(t) = r − D(t)/τ`, and

  `x_I(t) = x_I(0) + r·t`, `w(t) = w(0) + r·t − D₀·(1 − exp(−t/τ))`;

- at a limit the anti-windup term acts, `x_I′ = r − ε/T`, so `ε′ = σ − ε/T`, and for `T ≠ τ`

  `ε(t) = c + (ε(0) − c + A)·exp(−t/T) − A·exp(−t/τ)`, `A = D₀·T/(τ − T)`,

  for `T = τ`: `ε(t) = c + (ε(0) − c − D₀·t/T)·exp(−t/T)`, and in both
  `x_I(t) = L + ε(t) − P − D(t)`.

The step is these solutions joined at the instants where the regime changes (a **switch**). The
output leaves a limit when `ε` reaches zero from outside, and enters one when `w` passes it. The
hold note proves there are at most four switches: `σ` changes sign at most once, at
`t_σ = τ·ln(D₀/(r·τ))`, which exists only when `D₀` and `r` have the same non-zero sign and
`abs(D₀)/τ > abs(r)`; a **phase** is a stretch on which `σ` keeps its sign, and a phase holds at
most one leave followed by at most one entry.

Nothing above is hard. What four review rounds found hard is evaluating it in binary64 over
the whole legal parameter range without a decision being made by rounding, and writing it so
that two people produce the same bits. The rest of this note is about that.

## 2. The formulation

Five choices carry the listing. Each answers a finding of the reviews.

**Products carry their exponent separately.** Every product or quotient of parameters, the
error, a state and an instant (`h/(Ti·Ni)`, `k·e·s/Ti`, `Ti·Ni·Nd/Td`, `k·Nd·(e − x_D)` and the
rest) is formed by one helper that keeps a mantissa in `[0.5, 1)` and an integer exponent, and
renormalises after every factor (H1). The value overflows or underflows only when the true
product does, whatever the partial products do. `Ti = 1e308` with `Ni = 10` needs no special
case, and neither does a `Td/Nd` that is subnormal or infinite. The logarithm of such a product
is the exponent times `ln 2` plus the logarithm of the mantissa (H3), so it exists where the
product itself is out of range.

**The step numbers are `a = s/(Ti·Ni)` and `b = s·Nd/Td`,** each one such product. The two decay
rates differ by `z = a·(1 − ρ)` when `ρ ≤ 1` and `z = b·(1 − 1/ρ)` when `ρ > 1`, with the bracket
computed once (I6) and used for both the difference and the division, so the two can never
disagree. Where `ρ` rounds to exactly 1 the bracket is zero, `z` is zero, and H5 returns the
resonant form with no division.

**The sign of the excess is taken from a scaled sum.** The leave test needs the sign of
`ε(s)`. The listing computes `ε(s)·exp(slow)`, where `slow` is the smaller of `a` and `b`: the
sign is the same, no term underflows, and the constant term enters as `exp(slow + ln(c·g))`
from logarithms, so it is correct where `c` or `exp(slow)` alone is out of range (L2 to L5).

**A leave before `t_σ` is decided by the extremum, not by the sum.** This is the one decision
whose error does not heal (§6, M1 in §4). Before `t_σ` the output at the limit heads inward
while `σ` shrinks to zero; at `t_σ` the direction reverses, and an output that has not left by
then stays limited. Near `t_σ` the excess is `T·σ` to first order, and when `T/τ` is below
rounding the scaled sum cancels to nothing. But on this stretch `ε′ = σ − ε/T` with `σ`
pointing inward, so **the excess can stop falling only after it has crossed zero**. The listing
therefore tests "the derivative of the excess has changed sign" in a form with no
cancellation (V5, V6, L4, L5), and reports the output as gone when it has.

**An instant is found by bisection on bit patterns.** A switch instant is the smallest double
at which a predicate is true, found by halving the interval of unsigned 64-bit patterns between
`+0` and the piece's end (H4): at most 63 halvings after one test at the end, no tolerance, no
bracket to choose, and subnormal instants and instants an ulp from either end are ordinary.

Two smaller choices: the derivative term is carried as a value and re-derived from the state
only at a located instant (M3 in §4), and inputs beyond `2^900` are scaled by `2^−250` on entry
and the result scaled back (I4), so that no sum of finite operands inside the step overflows.

## 3. The listing

### Conventions

- **C1. Arithmetic.** IEEE 754 binary64, round to nearest, ties to even. Every `+`, `−`, `·`,
  `/` written below is one rounded operation. No fused multiply-add, no reassociation.
  Parentheses fix the order; `·` and `/` bind before `+` and `−`; operations of equal rank are
  evaluated left to right. A unary minus is applied to the value it stands before.
- **C2. Comparisons** are IEEE: every ordered comparison with a NaN is false, `≠` with a NaN is
  true, and `−0 = +0`. Where a NaN must take a branch the listing writes `not (x ≤ y)`; it is
  not to be rewritten as `x > y`.
- **C3. Exact operations.** `abs`, unary minus, `max` of values that are not NaN, and
  `finite(x)` (neither NaN nor an infinity). `sign3(x)` is `+1` if `x > 0`, `−1` if `x < 0`,
  otherwise `0`. `signbit(x)` is the sign bit, set for `−0`. `frexp(x)` for finite non-zero `x`
  is the pair `(f, p)` with `x = f·2^p` exactly and `0.5 ≤ abs(f) < 1`, subnormals included.
  `scalbn(m, E)` is `m·2^E`, exact unless the result is subnormal, where it is rounded once.
  `frexp` of an infinity or a NaN returns that value with the exponent 0, as the pinned `libm`
  does (`src/math/frexp.rs`); no case is known to reach it (C9).
- **C4. Maths functions.** `exp`, `expm1` and `log` are the engine's pinned maths module. The
  listing relies on `exp(−∞) = 0`, `exp(+∞) = +∞`, `expm1(−∞) = −1`, `expm1(−0) = −0`,
  `log(+0) = −∞`, a NaN for a NaN, and overflow to `+∞`. `log` of a negative argument, `−∞`
  included, is NaN. It calls no other function.
  **The listing also requires `expm1(x) = x` exactly for `abs(x) < 2^−54`, subnormals
  included.** H4 probes instants at which `a(s)` is subnormal; G2 and L2 then form `ga / a`,
  which is exactly 1 under this requirement. An `expm1` whose result there is a neighbour of
  `x` can change the sign of a subnormal `ga`, hand `log` a negative argument and turn the step
  into NaN through L6. The pinned `libm` 0.2.16 meets the requirement: `src/math/expm1.rs`
  returns `x` in the branch its comment marks `|x| < 2**-54, return x`. A kernel built on
  another `expm1` has to show the same before it transcribes the listing.
- **C5. Constants.** `LN2 = 0.6931471805599453` (bit pattern `3FE62E42FEFA39EF`),
  `BIG = 2^900`, `DOWN = 2^−250`, `UP = 2^250`, `CUT = 746`.
- **C6. Bits.** `bits(x)` is the 64-bit pattern of `x` as an unsigned integer and `from_bits`
  its inverse. For positive doubles the order of the patterns is the order of the values.
- **C7. Integers.** Exponents are signed integers of at least 32 bits. No exponent in the
  listing exceeds `2^15` in magnitude: a product has at most nine factors, each moving the
  exponent by at most 1075. An exponent converts to a double exactly.
- **C8. Inputs.** The parameters `k`, `Ti`, `Td`, `Ni`, `Nd` are finite and at least `1e-13`,
  and `yMin ≤ yMax` are finite: the load refuses anything else today. `with_i` and `with_d` say
  whether the class has the integral and the derivative part (`P`: neither; `PI`; `PD`; `PID`).
  The step is given the held error `e`, the states `x_I` and `x_D` (a class without a part has
  no such state, and the listing passes it through untouched) and the step length `h`.
- **C9. Factor lists.** `[x₁, x₂, … ; y₁, …]` is an ordered list of numerators, then after the
  semicolon an ordered list of denominators. The order is part of the listing. Every
  denominator is finite and positive. Every numerator is finite in every case run for this
  note; §5 argues it for a step whose result does not overflow and proves no more, and C3
  defines what `frexp` returns if a non-finite factor arrives.

### H. Helpers

**H1. `XPROD[nums ; dens]`** returns `(neg, m, E)`: the product is `±m·2^E`.

```text
H1.1  neg ← false; zero ← false.
      For each x in nums, in order: if signbit(x), neg ← not neg; if x = 0, zero ← true.
H1.2  If zero: return (neg, 0, 0).
H1.3  m ← 0.5; E ← 1.
H1.4  For each x in nums, in order:
        (f, p) ← frexp(abs(x)); (m, q) ← frexp(m · f); E ← E + p + q.
H1.5  For each y in dens, in order:
        (f, p) ← frexp(y); (m, q) ← frexp(m / f); E ← E + q − p.
H1.6  Return (neg, m, E).
```

**H2. `Q[nums ; dens]`** is the value of the product.

```text
H2.1  (neg, m, E) ← XPROD[nums ; dens].
H2.2  If m = 0: v ← +0. Else if E > 1024: v ← +∞. Else if E < −1074: v ← +0.
      Else: v ← scalbn(m, E).
H2.3  Return −v if neg, else v.
```

**H3. `LNQ[nums ; dens]`** is the natural logarithm of the magnitude of a non-zero product.

```text
H3.1  (neg, m, E) ← XPROD[nums ; dens].
H3.2  Return (E as a double) · LN2 + log(m).
```

**H4. `LOCATE(pred, S)`** is called only after `pred(S)` was evaluated and was true.

```text
H4.1  lo ← 0 (the pattern of +0); hi ← bits(S).
H4.2  While hi − lo > 1: mid ← floor((lo + hi) / 2), in unsigned integers;
        if pred(from_bits(mid)): hi ← mid; else: lo ← mid.
H4.3  Return from_bits(hi).
```

`pred` is never evaluated at `+0`. The loop runs at most 63 times.

**H5. `SHAPE(v, z, dq)`** is `v·(1 − exp(−z))/z`, which equals `(1 − exp(−z))/dq` when
`z = v·dq`.

```text
H5.1  If z = 0: return v.
H5.2  If z ≤ 1: return v · ((−expm1(−z)) / z).
H5.3  Return (−expm1(−z)) / dq.
```

### S. The step

```text
S1  If not (h ≥ 0 and h < +∞): return NaN for each state the class has.
S2  If h = 0: return x_I and x_D as given.
S3  If with_d: x_D⁻ ← F(e, x_D, h).
S4  If with_i: x_I⁻ ← I(e, x_I, x_D, h), with the x_D given to the step, not x_D⁻.
S5  Return x_I⁻ and x_D⁻.
```

### F. The filter state

```text
F1  If not (finite(e) and finite(x_D)): return e + x_D.
F2  b_h ← Q[h, Nd ; Td]; G ← −expm1(−b_h).
F3  If G = 1: return e.
F4  d ← e − x_D. If not finite(d): return x_D · exp(−b_h) + e · G.
F5  Return x_D + d · G.
```

### I. The integrator state

```text
I1   If not (finite(e) and finite(x_I) and (finite(x_D) or not with_d)): return NaN.
I2   κ ← 1; x ← x_I; lo ← yMin; hi ← yMax; dx ← +0; f ← 1.
     If with_d: dx ← e − x_D; if not finite(dx): dx ← 0.5 · e − 0.5 · x_D and f ← 2.
     P ← Q[κ, k, e]; D₀ ← Q[κ, f, k, Nd, dx].
I3   If not (finite(P) and finite(D₀)): return NaN.
I4   scaled ← max(abs(x_I), abs(yMin), abs(yMax), abs(P), abs(D₀)) > BIG.
     If scaled: κ ← DOWN; x ← x_I · DOWN; lo ← yMin · DOWN; hi ← yMax · DOWN;
       P ← Q[κ, k, e]; D₀ ← Q[κ, f, k, Nd, dx].
I5   se ← sign3(e); ae ← abs(e); dterm ← with_d and D₀ ≠ 0.
     c ← Q[κ, k, Ni, e]. If se ≠ 0: lnc ← LNQ[κ, k, Ni, ae].
I6   ρ ← 0; dq ← 1.
     If dterm: ρ ← Q[Ti, Ni, Nd ; Td];
       if ρ ≤ 1: dq ← 1 − ρ; else: dq ← 1 − 1 / ρ.
I7   L(+1) ← hi; L(−1) ← lo; LP(+1) ← hi − P; LP(−1) ← lo − P.
     The running state is x (set in I2 or I4) and D ← D₀ if dterm, else +0.
I8   If lo = hi: x ← x + G(h, EXCESS(+1)); go to I13.
I9   w ← (P + D) + x.
     If w > hi: reg ← +1. Else if w < lo: reg ← −1. Else: reg ← 0.
I10  sd ← sign3(D₀); first ← se; t_σ ← +0; two ← false.
     If dterm and se = 0: first ← −sd.
I11  Else if dterm and se = sd:
       (neg, m, E) ← XPROD[abs(D₀), Ti, Nd ; κ, k, ae, Td].
       If E > 1 or (E = 1 and m > 0.5):
         b_σ ← (E as a double) · LN2 + log(m).
         If b_σ > 0:
           t_σ ← Q[b_σ, Td ; Nd].
           If t_σ > 0: first ← −se; two ← (t_σ < h).
I12  If two: reg ← PHASE(first, t_σ, reg); then reg ← PHASE(se, h − t_σ, reg).
     Else: reg ← PHASE(first, h, reg).
I13  If poison was set (L6, K4): return NaN.
I14  If scaled: return x · UP. Else: return x.
```

`reg` is `+1` at `yMax`, `−1` at `yMin` and `0` between; a direction is `+1` for a rising
output, `−1` for a falling one and `0` for none. `reg`, the directions, `m`, `se` and `sd` are
doubles, so a product such as `m · ε₀` is an ordinary exact multiplication. `x`, `D` and
`poison` (false at the start) are the state the procedures below read and write. `a` and `b`
are never NaN, so the two tests against `CUT` in G5 and in G6 are complementary.

Three things the computation does not use, stated so that two transcriptions report the same:

- **NaN bits.** Where the listing writes `return NaN` (S1, I1, I3, I13) the value is the
  canonical quiet NaN of the hold note (§1 there, pattern `7FF8000000000000`). A NaN that comes
  out of arithmetic (the sum of F1, or a NaN `x` returned by I14) has the payload the operation
  gives; the canonicalising store of the hold note fixes the stored word.
- **The switch count** of a step is the number of times P2 runs with `gone` true plus the
  number of times P5 runs with `over` true. So a leave at `t = +0` (V2) counts, and a start
  exactly on a limit that heads outward counts its immediate entry.
- **The end regime** is the value I12 last assigned to `reg`. With equal limits (I8) there is
  none. It is not stored: the next advance classifies afresh in I9.

### A. Small forms

```text
A1  a(s) = Q[s ; Ti, Ni].
A2  b(s) = Q[s, Nd ; Td].
A3  RAMP(s) = +0 if se = 0, else Q[κ, k, e, s ; Ti].
A4  EXCESS(m) = ((P + D) + x) − L(m).
A5  DECAY(s): if D ≠ 0: D ← D · exp(−b(s)).
```

### G. The change of the integrator state over `s` seconds at a limit

`G(s, ε₀)` reads `D` and does not change it.

```text
G1  a ← a(s); ga ← −expm1(−a).
G2  If se = 0: cg ← +0.
    Else if a ≥ 1: cg ← c · ga.
    Else if a = 0: cg ← RAMP(s).
    Else: cg ← RAMP(s) · (ga / a).
G3  base ← cg − (ε₀ − D) · ga.
G4  If D = 0: return base.
G5  b ← b(s).
    If ρ ≤ 1 and b > CUT: dk ← +0.
    If ρ ≤ 1 and b ≤ CUT:
      if dq = 0: z ← +0; else: z ← a · dq.
      dk ← D · (exp(−b) · SHAPE(a, z, dq)).
G6  If ρ > 1 and a > CUT: dk ← +0.
    If ρ > 1 and a ≤ CUT:
      dk ← Q[D, Td ; Ti, Ni, Nd] · (exp(−a) · SHAPE(b, b · dq, dq)).
G7  Return base − dk.
```

### V. A piece that starts at limit `m` with the output heading inward

`LEAVE(m, rem)` returns `(t, gone, ε₀)`.

```text
V1  ε₀ ← EXCESS(m); u₀ ← m · ε₀.
V2  If u₀ ≤ 0: return (+0, true, ε₀).
V3  dd ← (D ≠ 0); ext ← dd and se = m and m · D > 0; ad ← abs(D).
V4  If dd and ρ ≤ 1: ρD ← Q[D, Ti, Ni, Nd ; Td].
V5  If ext and ρ > 1:
      Θ ← (1 − Q[κ, k, ae, Td ; ad, Ti, Nd]) + Q[u₀, Td ; ad, Ti, Ni, Nd].
V6  If ext and ρ ≤ 1:
      W ← u₀ + (abs(ρD) − abs(c)).
      If W > 0: lnW ← log(W); λ ← LNQ[ad, Ti, Ni, Nd, Ti, Ni, Nd ; Td, Td].
V7  If LEFT(rem): return (LOCATE(LEFT, rem), true, ε₀).
V8  Return (rem, false, ε₀).
```

**L. `LEFT(s)`**, with `m`, `u₀`, `dd`, `ext`, `ad`, `ρD`, `Θ`, `W`, `lnW`, `λ` of the piece:

```text
L1  a ← a(s). If dd: b ← b(s).
    If dd and ρ ≤ 1: slow ← b; else: slow ← a.
L2  If se = 0: cm ← +0.
    Else: ga ← −expm1(−a).
      If a ≥ 1: lncg ← lnc + log(ga).
      Else if a = 0: lncg ← LNQ[κ, k, ae, s ; Ti].
      Else: lncg ← LNQ[κ, k, ae, s ; Ti] + log(ga / a).
      cm ← (m · se) · exp(slow + lncg).
L3  If not dd: u ← u₀ + cm.
L4  Else if ρ > 1:
      Y ← SHAPE(b, b · dq, dq).
      If ext and Y > Θ: return true.
      If abs(cm) = +∞: u ← cm; else: u ← (u₀ + cm) − (m · D) · Y.
L5  Else (dd and ρ ≤ 1):
      If dq = 0: z ← +0; else: z ← a · dq.
      X ← SHAPE(a, z, dq).
      If ext and W ≤ 0: return true.
      If ext and W > 0 and (λ + log(X)) + z > lnW: return true.
      If abs(cm) = +∞: u ← cm; else: u ← (u₀ · exp(−z) + cm) − (m · ρD) · X.
L6  If u ≠ u: poison ← true; return false.
L7  Return u ≤ 0.
```

### X. A piece between the limits with the output heading towards one

`CROSS(dir, rem, w₀)` returns `(t, over)`; `D` is the value at the start of the piece.

```text
X1  If CROSSED(rem): return (LOCATE(CROSSED, rem), true).
X2  Return (rem, false).
```

**K. `CROSSED(s)`:**

```text
K1  Δ ← RAMP(s).
K2  If D ≠ 0: Δ ← Δ − D · (−expm1(−b(s))).
K3  w ← w₀ + Δ.
K4  If w ≠ w: poison ← true; return false.
K5  If dir > 0: return w > hi. Else: return w < lo.
```

### P. A phase

`PHASE(dir, length, reg)` returns the regime at the end of the phase.

```text
P1  rem ← length; entered ← false; w₀ is unset.
    If reg ≠ 0 and dir = −reg: m ← reg; (t, gone, ε₀) ← LEAVE(m, rem).
P2    If gone:
        if t > 0: x ← x + G(t, ε₀).
        If dterm: D ← LP(m) − x.
        reg ← 0; w₀ ← L(m); rem ← rem − t.
P3    Else: x ← x + G(rem, ε₀); DECAY(rem); return reg.
P4  If reg = 0 and rem > 0 and dir ≠ 0:
      if w₀ is unset: w₀ ← (P + D) + x.
      (t, over) ← CROSS(dir, rem, w₀).
P5    If over:
        x ← x + RAMP(t).
        If dterm: D ← LP(dir) − x.
        reg ← dir; entered ← true; rem ← rem − t.
P6    Else: x ← x + RAMP(rem); DECAY(rem); return reg.
P7  If reg ≠ 0 and rem > 0:
      if entered: ε₀ ← +0; else: ε₀ ← EXCESS(reg).
      x ← x + G(rem, ε₀); DECAY(rem).
P8  Return reg.
```

In P2 and P3 the argument `ε₀` of `G` is the one `LEAVE` returned. In P2, `G` is evaluated with
the `D` of the piece's start, before `D` is replaced. P2 and P3 belong to the `If` of P1, and P5
and P6 to the `If` of P4.

### Special cases, by where the listing settles them

| Case | Where | What happens |
| --- | --- | --- |
| `P` class | S3, S4 | Nothing to advance. |
| `PD` class | S3 | The filter state only. |
| `PI` class, or `D₀ = 0` | I5: `dterm` false | `D` is `+0` for the whole step and is never recomputed; G4, K2 and `dd` skip every derivative form; one phase, direction `sign3(e)`. |
| `e = 0` of either sign | A3, G2, L2 | The constant terms are `+0` and no logarithm of them is taken. With a derivative term the one phase has direction `−sign3(D₀)` (I10); without one the direction is 0 and only a limited piece (P7) moves the state. |
| Start exactly on a limit | I9 | The comparisons are strict, as the block's limiter's are, so the start is between the limits. If the output heads outward, `CROSSED` is true from the first instant at which the output's move is not below rounding, usually the smallest positive double, and H4 returns that instant. |
| Equal limits | I8 | One limited piece over the whole step; no regime, no phase. |
| Zero step | S2 | Both states as given, whatever they are. |
| `t_σ` not above 0, or not below `h` | I11 | One phase: direction `−se` when `t_σ ≥ h`, `se` when there is no `t_σ > 0`. |
| A switch at the very end of a piece | H4, P2, P5 | `t = rem`, the remainder is `+0`, and P4 or P7 is skipped by `rem > 0`. |
| A leave at the very start | V2 | `t = +0`, no gain, and the piece between the limits starts from the limit. |
| `ρ` rounds to exactly 1 | I6, G5, L5 | `dq = 0`, `z = +0`, `SHAPE` returns its first argument: the resonant form. |

## 4. The findings of round 4, each settled

**M1, the leave decided by rounding.** The round-4 input (`k = 1`, `Ti = 1`, `Ni = 1e-12`,
`Td = 1e4`, `Nd = 10`, limits 0 and 1, `e = 0.001`, `x_I = 0`, `x_D = −1`, `h = 2500`) has
`T/τ = 1e-15`; its exact end state is `x_I = −0.8045845933271292` after three switches. The
removed text decided the leave on the sign of a sum that cancels to `T/τ` of its terms at the
end of the first phase, so rounding decided it. The listing keeps the scaled sum for its sign
wherever a wrong sign heals (§6), and adds the extremum test where it does not: a piece with
`ext` true is one where the output at limit `m` heads inward and `σ` shrinks (V3). There
`ε′ = σ − ε/T` with `m·σ < 0`, so `m·ε′ ≥ 0` forces `m·ε < 0`: the excess has crossed zero.
The test `m·ε′(s) ≥ 0`, multiplied through by positive factors, is

- for `ρ > 1`: `Y(s) > Θ`, with `Y = (1 − exp(−z))/(1 − 1/ρ)` and
  `Θ = (1 − abs(r)·τ/abs(D)) + u₀/(ρ·abs(D))`;
- for `ρ ≤ 1`: `abs(D)·ρ²·X(s) > W·exp(−z)`, with `X = (1 − exp(−z))/(1 − ρ)` and
  `W = u₀ + (ρ·abs(D) − abs(c))`, compared through logarithms.

On such a piece `abs(r)·τ < abs(D)` and `abs(c) < ρ·abs(D)`, so the bracket in `Θ` lies in
`(0, 1)` and `W` is a sum of two positive terms: neither form cancels. The listing uses `>`
where the derivation has `≥`; at equality the sum decides. The quasi-steady strata of §8 run
`T/τ` from below `1e-17` to `1e-2` with no wrong decision.

**M2, `ρ` rounding to exactly 1, and a huge step.** One form of the removed text divided by a
bracket that is zero when `T/τ` rounds to exactly 1. The listing computes the bracket `dq` once
(I6) and every use reads it; `dq = 0` gives `z = +0` and the resonant form by H5.1, with no
division. For a huge step the decaying factor is not evaluated beyond `CUT` (G5, G6):
`exp(−746)` is zero in binary64 and the factor beside it can be infinite, so the term is `+0`
by rule and never an `∞·0`. Both round-4 inputs are named regression cases.

**M3, the two result-changing open choices.** (1) *Are the derivative forms evaluated when the
derivative term is zero?* No. `dterm` is decided once from `D₀ ≠ 0` (I5); a carried `D` that
has become zero skips them by `D = 0` (G4), `D ≠ 0` (K2, A5) and `dd` (V3). (2) *Is the
derivative term at a switch the decayed value or the value the state implies?* At a located
switch the output is on the limit, so `D ← (L − P) − x` (P2, P5): the state `x` and the term
`D` then agree exactly with `w = L`, and the next piece starts from `ε₀ = +0` or `w₀ = L`
exactly. Across a piece that ends without a switch, `D ← D·exp(−b)` (A5). When `dterm` is false
`D` is `+0` throughout and neither rule runs.

**M4, the domain.** The claim "never NaN" is withdrawn. §5 states the domain: two rules return
NaN, for stated inputs; every overflow of a difference of finite operands has a rule (`e − x_D`
in F4 and I2, `w − L` and every other sum in I4); and one backstop (L6, K4) turns a NaN that
reaches a decision into a NaN result instead of a wrong one. No fuzz case reached the backstop,
and this note does not claim to have proved it unreachable.

**The under-determined places.** The round-4 review counted thirteen places where a
transcription had to guess. The listing is written to leave none, and §9 records the check:
a second transcription from this text alone, compared bit for bit with the first.

**The cost bound.** The removed text said 756 maths-library calls and the review counted about
880 for it. §7 counts 980 from this listing.

## 5. The domain

**Parameters and limits:** as C8, which is what the load accepts today. No legal parameter
value is refused, at load or in a frame.

**The step length:** `0 ≤ h < +∞`. The driver's bound is `f64::MAX/2`. A NaN, negative or
infinite `h` gives NaN states (S1); the driver cannot produce one.

**Signals and states:** any binary64 value. The rules for those outside the ordinary range:

| Input | Rule | Where |
| --- | --- | --- |
| A NaN or infinite `e` or `x_D`, for the filter state | `x_D⁻ = e + x_D`: a NaN stays a NaN, an infinite error or state stays infinite, opposite infinities give NaN. | F1 |
| A NaN or infinite `e`, `x_I`, or (with a derivative part) `x_D`, for the integrator state | `x_I⁻ = NaN`. This is what the integral holds after an infinite held error, the question the hold note left to this one. | I1 |
| **Rule R: `P = k·e` or `D₀ = k·Nd·(e − x_D)` is not representable** (its magnitude rounds to an infinity) | `x_I⁻ = NaN`. | I3 |
| `e − x_D` overflows with both finite | The filter state uses `x_D·exp(−b_h) + e·G`; the integrator forms `D₀` from the halved difference, which is exact. | F4, I2 |
| `x_I`, a limit, `P` or `D₀` above `2^900` in magnitude | The integrator state, the limits, `P`, `D₀` and every product of `e` are scaled by `2^−250`, and the result by `2^250`. Inside the step those quantities are then at most `2^900`, so a sum of a few of them cannot overflow; a sum that includes the constant term `c`, which is not bounded, overflows only where the exact result does. The scaling is exact except for an operand that becomes subnormal, which is more than `2^1150` times smaller than the largest. | I4, I14 |
| The exact `x_I⁻` is beyond the double range | `±∞` of the right sign, by ordinary overflow in I14 or in a sum. `c = k·Ni·e` may be infinite while `P` is finite; the limited piece then relaxes towards an infinite excess and the result is infinite where the exact one is. | G2, I14 |

**Rule R and the non-finite rule are frame-level domain restrictions, both decided (§10).**
What they refuse, exactly: a frame whose held error makes the block's own proportional or
derivative term unrepresentable, or whose held error or state is not finite. For rule R that
needs `abs(k·e) ≥ 2^1024`, or the same of `k·Nd·(e − x_D)`; with `k ≤ 1e100` and
`k·Nd ≤ 1e100` it needs an error or a filter state above `1e208`: the reading of a failed
sensor or a units error, not of a plant. Nothing is refused at load. The advance raises no
fault (hold note D6) and returns a NaN integrator state. In Checked execution the state probe
at commit refuses the frame and names the stored word. In Reference execution the NaN is stored
and the output is NaN until a reset of `PIDWithReset` reloads the integral, a snapshot restore,
or a rebuild.

**Erratum (2026-12-25, [#1214](https://github.com/jscott3201/open-control-engine/issues/1214)):
where Checked execution refuses, and what a reset clears.**

- Checked execution refuses such a frame at emit, not at commit, and one frame earlier than the
  text above has it: the emit of the frame that *supplies* the error forms the same `P` and `D`
  and observes each (`proportional-term`, `derivative-term`, `proportional-plus-derivative`).
  Nothing of the frame is stored, so in Checked execution rule R meets no held error.
- A reset loads `y_reset − (P + D)`, so it clears a NaN integral only where `P` and `D` of its own
  frame are finite. In the PI mode that is any frame with an ordinary error. In the PID mode a NaN
  or infinite error also reaches the filter state (F1), which a reset does not write, and the
  output then stays NaN until a restore or a rebuild. After a finite error that rule R turned into
  a NaN integral, the filter state is finite, and a reset works as soon as `D` is representable
  again. The PD mode has no reset.
- The emit forms `D` as I2 does (R5), but no rule stands before it as I1 stands before I2, so in
  Reference execution it meets an `e` or `x_D` that is not finite. It returns such a halved
  difference itself and does not call `Q`: H2.2 tests the exponent before anything looks at the
  mantissa, and with `2·k·Nd ≥ 2^1024` a NaN would come out as an infinity, which the limiter shows
  as an ordinary output. The step is unchanged.

**What rule R gives up.**

- *Answers that exist.* The exact integrator state is an ordinary double in a good part of the
  frames rule R turns into NaN. Measured on the 2267 rule-R cases of the run of §8, by running
  `oracle.py` on each and asking whether the magnitude of its `x_I⁻` is at most the largest
  double: 497, or 22 %. The review of this note counted 642 of the same 2267, 28 %, with its
  own oracle, and that is the figure the decision records. The two counts were not reconciled
  (§12); on either, the rule discards a representable state in roughly a quarter of the frames
  it applies to. They are mostly short steps, where the integral has barely moved from a start
  that was in range.
- *The NaN arrives one frame late.* In the overflowing frame the block's output is usually
  finite: the unlimited output is infinite and the limiter maps it to a limit. Formed as
  today's emit forms it, the output is finite in 2264 of those 2267 cases. The first NaN a
  host in Reference execution sees is the next frame's.
- *A bound at load cannot stand in for it.* An error can be any finite double, so `k·e` stays
  in range for every error only if `k ≤ 1`, and `k·Nd·(e − x_D)` only if `k·Nd ≤ 0.5`. That
  refuses ordinary tunings.
- *The alternative considered: a prescale chosen from the products' exponents.* Scaling by a
  power of two taken from the exponents of `P` and `D₀`, in place of the fixed `2^−250`, would
  carry a step through whatever the size of its terms, at the cost of a variable `scalbn` and
  more cases to test. An earlier draft of this listing went part of the way, with the fixed
  prescale and the refusal at `2^1150`. What it returned in the band above the double range was
  accurate relative to the unrepresentable term and to nothing smaller: a state far below the
  term came back as that term's rounding, in one fuzzed case as `0` against an exact `−4.8e285`,
  and as an infinity when a maths result moved by one unit in the last place. Keeping the
  representable answers needs more than a wider scale, and the decision is not to pay for it.

**Why the factor lists are finite (C9), as far as it is shown.** After I1 the error and states are finite, and after I3
so are `P` and `D₀`. `dx` is finite by the halving in I2. After I4 the state, the limits,
`P` and `D₀` are at most `2^900`, so `x`, `D`, `u₀`, `ε₀` stay finite unless the result itself
overflows. What follows an overflow inside a step is not analysed here: a NaN in `x` stays a NaN
to the result, the backstop covers a NaN that reaches a decision, and every case of §8 whose
exact state is beyond the double range returned the right infinity. `b_σ` is a finite positive
double. An instant `s` is a positive finite double. Denominators are parameters, `κ`, or `ad`,
which is non-zero where it is used (V5, V6 need `ext`, which needs `D ≠ 0`). This is an
argument for the ordinary step and an observation beyond it: over the 110,039 steps of §8,
`frexp` was called 67.7 million times and never with an infinity or a NaN, and the review
hooked 22,200 cases of its own with the same result.

## 6. Proof obligations

**At most four switches.** The hold note, §5, proves it from the equations; the proof does not
depend on how a kernel evaluates them. The listing cannot exceed it by construction: at most
two calls of `PHASE` (I12), each with at most one `LEAVE` and one `CROSS`. §8 counts no step
with more than four.

**Termination and cost.** There is no loop over switches, no cap and no sub-stepping. The only
loops are H4, at most 63 iterations, and the factor lists of H1, which are fixed.

**No decision read from rounding noise.** This is an argument and the evidence of §8, not a
proof. The decisions are the start regime (I9), the phase plan (I10, I11), each leave (L) and
each entry (K).

1. *Every decision compares a quantity that is continuous in the instant and the state, and
   the two branches agree on the boundary.* On the switching surface `ε = 0` the two right-hand
   sides `r` and `r − ε/T` are equal, and `w` is continuous. So a decision taken wrongly because
   the compared quantity is within rounding of its threshold moves the result by the rounding
   of the terms compared, times a factor that vanishes at the surface. A start within rounding
   of a limit (I9), a `t_σ` within rounding of 0 or of `h` (I11, where the mis-assigned phase
   has a length at rounding level), an entry located an ulp early or late (K) are all of this
   kind. The scaled sum of L3 to L5 is of this kind wherever the piece's direction does not
   reverse: if the output has not left by the end of the piece, it is truly still at the limit
   to within rounding, and the next piece or the next frame continues from the same state.
2. *The one decision that does not heal is a leave before `t_σ`,* because the direction
   reverses at `t_σ` and a missed leave is locked in for the rest of the step. Those are exactly
   the pieces with `ext` true, and there the extremum test decides without cancellation (M1).
3. *A last-bit difference in a maths function is a perturbation of the same size as a
   rounding,* so 1 and 2 cover it. The reference checks it directly: every case is run a second
   time with every result of `exp`, `expm1` and `log` moved up or down one unit in the last
   place at random, and judged against the oracle with the same tolerance (§8).

What "rounding of the terms" means for the result: the error of `x_I⁻` is measured relative to
the size of the block's own terms for the step, not relative to `x_I⁻` itself. `x_I = L + ε −
P − D` at a limit, so a state far smaller than `P` or `D` carries their rounding. §8 measures
against the largest of `abs(x_I)` at the start and end, `abs(P)`, `abs(D₀)`, the two limits,
and the smaller of `abs(c)` and `abs(r·h)`.

**The split identity.** One step of `h` and the same step as `h₁` then `h − h₁` agree to the
same bound, with one more term that no algorithm can remove: the block stores `x_D`, and the
derivative term is `k·Nd·(e − x_D)`, so rounding the stored filter state in its last place
moves `D` by `k·Nd·ulp(x_D)`. The bound is `1e-11` of the scale plus eight of those. §8
measures the difference against the plain tolerance and counts the cases that need the extra
term.

**Not proven:** that the backstop of L6 and K4 is unreachable inside the domain; a bound on the
error as a closed expression in the parameters (the bound is measured, per stratum); and that
the pinned module's functions meet the one-ulp assumption of item 3 (that is the strict-bit
corpus's to observe).

## 7. Cost

Counted from the listing, in calls of `exp`, `expm1` and `log`:

| Part | Calls | From |
| --- | ---: | --- |
| `LEFT`, with `ext`, `ρ ≤ 1`, `0 < a < 1` | 7 | L2: `expm1`, `log` (H3), `log`, `exp`; L5: `expm1` (H5), `log`, `exp` |
| `LEFT`, without `ext` | at most 6 | as above less the `log` of L5 |
| `CROSSED` | 1 | K2 |
| `G` | 3 | G1; G5 or G6: `exp`, `expm1` (H5) |
| A piece with a located leave, `ext` | 2 + 64·7 + 3 = 453 | V6; one test at the end and 63 in H4; P2 |
| The same without `ext` | 64·6 + 3 = 387 | |
| A piece with a located entry | 64 | X1, H4 |
| A limited piece to the end of a phase | 4 | P7: `G` and A5 |
| First phase, worst case | 453 + 64 + 4 = 521 | |
| Second phase, worst case (`ext` is false there: `m = −se`) | 387 + 64 + 4 = 455 | |
| Filter state, `lnc`, `b_σ` | 2 + 1 + 1 | F2, F4; I5; I11 |
| **One step, worst case** | **980** | |

The most any case of §8 used is in the results. `XPROD` calls no maths function; it is a fixed
run of `frexp`, one multiplication or division per factor, and integer additions. Counted the
same way, a step makes **at most 674 `XPROD` calls**: `LEFT` 3 (A1, A2, the `LNQ` of L2),
`CROSSED` 2 (A3, A2), `G` 4 (A1, A3, A2, the `Q` of G6), A5 one, the set-up of a leave piece 2
(V4 with V6, or V5); so a located leave is `2 + 64·3 + 4 = 198`, a located entry `64·2 + 1 =
129`, a limited piece 5, a phase 332, two phases 664, and the set-up of the step 10 (F2; I2 and
I4, two each; `c` and `lnc`; I6; the two of I11). The most any case used is in §8. There is no allocation: the state of a
step is a fixed set of scalars.

## 8. The reference and its results

`tools/pid-held-input-step/` holds three standard-library Python files and a README.

- `listing.py` is §3 transcribed line for line, each line under a comment naming its step.
- `oracle.py` shares no code and no reformulation with it. Every constant is an exact rational;
  the exponentials are decimal; the closed forms are those of §1 in the original variables; the
  run follows one regime piece after another with no phase plan and no bound on events. A sign
  is accepted only when the value exceeds the rounding of its own largest term, on a ladder of
  60 to 7680 digits. Its event cap of 24 is an error if reached, and was not. It is not the
  round-4 review's oracle, which is not in the tree. The lead reports from the review of this
  note that the round-4 oracle is wrong for a start exactly on a limit with `σ(0) = 0`; that
  was not checked here, and nobody should reuse that script without checking it.
- `fuzz.py` runs the named regression cases and the strata below with fixed seeds, and for
  every case the perturbed run and the two identities of §6.

**`math.exp`, `math.expm1` and `math.log` are the platform's functions, not the engine's pinned
module.** The bits `listing.py` produces are therefore the platform's and are not the bits a
kernel will produce. What carries over is the listing, the oracle's values, and the argument
of §6 that no decision depends on a last bit, which the perturbed run tests.

**The run this note records:** `python3 tools/pid-held-input-step/fuzz.py --cases 5000`, seed
1207, on macOS arm64 with Python 3.15: 39 named regression cases and 110,000 random cases in 22
strata, exit status 0, **nothing failed**. The table is the reviewed run's, reproduced
character for character after seven named cases were added; `listing.py` has not changed. The strata are those the round-4 review
ran, with three added: `ρ` rounding to exactly 1, amplitudes beyond `2^900` beside extreme
gains, and the block's own terms near and beyond the double range.

| Stratum | Cases | Compared | Result beyond the double range | Own term beyond the double range | Worst error | Worst filter error | NaN or non-finite | Final regime differs | Switch count differs | Of those, at a tie | Worst error, perturbed | Worst split difference | Failed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| round-1 distribution | 5000 | 5000 | 0 | 0 | 4.9e-16 | 1.6e-16 | 0 | 0 | 185 | 185 | 5.1e-16 | 5.9e-15 | 0 |
| log-uniform parameters | 5000 | 4896 | 104 | 0 | 4.0e-16 | 9.9e-17 | 0 | 0 | 488 | 488 | 4.8e-16 | 4.4e-16 | 0 |
| Ti·Ni overflows | 5000 | 5000 | 0 | 0 | 3.4e-16 | 1.8e-16 | 0 | 0 | 209 | 209 | 4.2e-16 | 4.0e-16 | 0 |
| Td/Nd subnormal | 5000 | 5000 | 0 | 0 | 1.9e-16 | 1.6e-16 | 0 | 0 | 119 | 119 | 2.9e-16 | 2.2e-16 | 0 |
| Td/Nd overflows | 5000 | 5000 | 0 | 0 | 5.4e-16 | 9.6e-17 | 0 | 0 | 206 | 206 | 9.2e-16 | 5.3e-16 | 0 |
| ρ overflows | 5000 | 5000 | 0 | 0 | 4.4e-16 | 4.9e-160 | 0 | 0 | 179 | 179 | 5.1e-16 | 4.4e-16 | 0 |
| ρ underflows | 5000 | 5000 | 0 | 0 | 5.1e-16 | 1.1e-16 | 0 | 0 | 215 | 215 | 7.4e-16 | 5.6e-16 | 0 |
| ρ rounds to exactly 1 | 5000 | 5000 | 0 | 0 | 4.4e-16 | 1.5e-16 | 0 | 0 | 227 | 227 | 4.5e-16 | 4.5e-16 | 0 |
| a, b at 0, subnormal, huge, infinite | 5000 | 5000 | 0 | 0 | 4.5e-16 | 3.2e-160 | 0 | 0 | 159 | 159 | 5.3e-16 | 4.4e-16 | 0 |
| near resonance down to 1e-16, and exact | 5000 | 5000 | 0 | 0 | 4.4e-16 | 2.0e-16 | 0 | 0 | 205 | 205 | 4.7e-16 | 2.8e-15 | 0 |
| exact resonance with huge h | 5000 | 5000 | 0 | 0 | 4.3e-16 | 4.8e-160 | 0 | 0 | 237 | 237 | 5.7e-16 | 5.3e-16 | 0 |
| e zero, subnormal, huge | 5000 | 5000 | 0 | 0 | 3.4e-16 | 1.6e-16 | 0 | 0 | 1004 | 1004 | 6.0e-16 | 3.5e-16 | 0 |
| start on a limit | 5000 | 5000 | 0 | 0 | 4.2e-16 | 1.9e-16 | 0 | 0 | 2265 | 2265 | 6.3e-16 | 2.5e-15 | 0 |
| equal limits | 5000 | 5000 | 0 | 0 | 3.8e-16 | 2.3e-16 | 0 | 0 | 0 | 0 | 7.1e-16 | 5.0e-15 | 0 |
| subnormal switch instants | 5000 | 5000 | 0 | 0 | 2.7e-46 | 1.3e-16 | 0 | 0 | 1344 | 1344 | 2.7e-46 | 0.0e+00 | 0 |
| instants within a few ulp of 0 and h | 5000 | 5000 | 0 | 0 | 5.0e-16 | 1.1e-16 | 0 | 0 | 318 | 318 | 5.7e-16 | 6.5e-15 | 0 |
| h at the driver's bound | 5000 | 5000 | 0 | 0 | 4.4e-16 | 4.6e-160 | 0 | 0 | 209 | 209 | 4.8e-16 | 4.4e-16 | 0 |
| quasi-steady, T/τ 1e-17 to 1e-13 | 5000 | 5000 | 0 | 0 | 4.2e-16 | 2.5e-16 | 0 | 0 | 0 | 0 | 6.8e-16 | 5.0e-16 | 0 |
| quasi-steady, T/τ wider | 5000 | 5000 | 0 | 0 | 5.1e-16 | 2.4e-16 | 0 | 0 | 0 | 0 | 8.2e-16 | 4.0e-16 | 0 |
| overflowing differences | 5000 | 4999 | 1 | 0 | 2.6e-15 | 2.8e-16 | 0 | 0 | 233 | 233 | 2.5e-15 | 3.9e-15 | 0 |
| amplitudes beyond 2^900 with extreme gains | 5000 | 4156 | 323 | 521 | 2.6e-14 | 2.2e-16 | 0 | 0 | 118 | 118 | 2.6e-14 | 9.2e-14 | 0 |
| own terms near and beyond the double range | 5000 | 3245 | 9 | 1746 | 2.9e-14 | 2.6e-16 | 0 | 0 | 17 | 17 | 3.0e-14 | 1.7e-14 | 0 |
| **All** | 110000 | 107296 | 437 | 2267 | 2.9e-14 | 2.8e-16 | 0 | 0 | 7937 | 7937 | 3.0e-14 | 9.2e-14 | 0 |

How to read it:

- **Worst error** is the largest error of `x_I⁻` over the compared cases, relative to the scale
  of §6. The tolerance a case must meet is `1e-11`. **Worst filter error** is that of `x_D⁻`
  relative to the largest of `abs(e)` and the filter state at the start and end; its tolerance
  is `1e-13`, and a state within one subnormal spacing of the exact one counts as exact.
- **Compared** leaves out two kinds of case, and each is still checked. Where the exact
  integrator state is beyond the double range (437 cases) the listing must return the infinity
  of the right sign, and did. Where the block's own `P` or `D₀` is beyond the double range
  (2267 cases) rule R must return NaN, and did; within `1e-12` of that boundary either answer
  is accepted. Nothing else is excluded.
- **NaN or non-finite** counts a NaN or an infinity returned where the exact state is an
  ordinary number: none.
- **Final regime differs** counts cases whose regime at the end of the step differs from the
  oracle's while the exact output is further than `1e-12` of the scale from both limits: none.
  In the strata with amplitudes near `1e300` this zero says nothing: where the scale is that
  large and the limits are 0 and 1, every output is within `1e-12` of the scale of both limits
  and the test cannot fail. There the evidence is the error column alone.
- **Switch count differs** counts cases where the listing and the oracle count a different
  number of switches: 7937, **all of them at a tie**: the exact output starts or ends within
  `1e-12` of the scale of a limit, or the two limits are that close to each other. At a tie the
  count is a convention, and the difference goes both ways: the listing counts more in 4886
  cases and fewer in 3051. It counts more where it treats a start exactly on a limit as
  between the limits and counts the immediate entry (I9, K5) while the oracle starts at the
  limit, and where it counts a leave at `t = +0` (V2). In the cases examined it counts fewer
  where the oracle, on
  exact values, sees the output a rounding beyond a limit at the start or the end and counts
  the leave or the entry that the listing's rounded start or end does not have.
- **Worst error, perturbed** is the same measurement with every result of `exp`, `expm1` and
  `log` moved one unit in the last place up, down or not at all, at random. No perturbed case
  failed. The switch count of the perturbed run differs from the unperturbed one in 230 cases,
  which is what a tie is.
- **Worst split difference** compares one step with the same step in two parts, the first a
  fraction of `h` drawn uniformly, or within `1e-16` to `1e-1` of either end. 106,353
  comparisons, all within the plain `1e-11`; none needed the conditioning term of §6.

The largest errors, `3e-15` to `3e-14`, are in the three strata with amplitudes near `1e300`.
Their source is the constant term of the leave test, `exp(slow + ln(c·g))` (L2): the error of
an exponential of a sum is the absolute error of the sum, which grows with the size of the
logarithm, to a few hundred units in the last place at the ends of the double range. The worst
case of the first of those strata was re-run with that term as a plain product and agreed with
the exact value to sixteen digits. For magnitudes a controller meets, the form costs a few
units, and the other nineteen strata stay below `6e-16`. This is a known price of taking the
sign from logarithms, paid for the range; the tolerance of `1e-11` is three hundred times
above it.

The most maths-library calls in one step was **959**, under the 980 of §7. The most `XPROD`
calls was 665, under the 674 of §7. No step had more than four switches. 12,485 steps took the prescale of I4.

**Named regression cases.** All 39 pass; the worst error is `1.4e-16`. They are the M1 input at
two step lengths; the two M2 inputs and the two neighbours of the second; the round-4 fuzz
failure with `a` and `b` extreme; the round-1 zero-error leave at each of the seven step
lengths the reviews used, and its mirror; `e` of `±5e-324` and `±1e-17`; `Ti = 1e308` with
`Ni = 10`; `Ti = Ni = 1e-13` with `Td = 1e300`; the defaults at `h = 1e307` and at the driver's
bound; a subnormal instant with `Td = 1e-13` and `Nd` at the largest double; the two M4
overflowing differences; three cases at the edge of rule R; a tiny error beside a huge limit
and huge gains; two PI cases; two cases that are near `T = τ` and have a tiny error at once;
and five that each hit one exact equality of the listing's thresholds (§11, item 3). On the M1
input the listing returns
`x_I = −0.8045845933271278` against the exact `−0.8045845933271292`, three switches.

## 9. The transcription check

After the listing was written it was transcribed a second time, from §3 of this text alone,
into a file of a different shape (an object with fields, where `listing.py` uses closures), and
the two were run on the same inputs: the named cases and 3000 cases of every stratum, each as
drawn, as its `PD` part alone and as a `PI`, at `h`, at a zero step and at `0.37·h`; and 20,000
draws of NaN, infinite, signed-zero and extreme inputs and steps. **774,288 steps; no state
differed in any bit.**

A comparison that finds nothing has to be shown able to find something. Forty plausible
alternative readings of the listing were applied to the second transcription, one at a time: a
strict comparison for a non-strict one, factors in another order, a sum regrouped, the midpoint
rounded up, a plain product in place of `Q`, the derivative term decayed at a switch where the
listing re-derives it, the derivative forms evaluated at `D₀ = 0`, the bracket of I6
recomputed, the extremum test dropped, and the like. Over the named cases, 250 cases per
stratum and 400 draws of odd inputs, **28 change at least one bit.** The twelve that do not:

- two are identities in binary64 (H1 started from the first factor's mantissa; the sum of H3
  commuted);
- two equal the listing unless a partial product overflows or is subnormal (`P` and `t_σ` as
  plain products), which that sample did not produce for those two;
- five differ only at an exact equality the sample does not hit: `u₀ = 0` in V2, `a = 1` in G2
  and in L2, `z = 1` in H5, `t_σ = h` in I11;
- three are readings the result is robust to on that sample: the grouping of the sum in I9,
  where a start within rounding of a limit reaches the same state by either branch; `ext`
  without its sign test on `D`; and G6 without `CUT`.

For those twelve the text alone fixes the reading. The five equalities now each have a named
regression case that hits them (§11, item 3).

**Under-determined places found: five, all fixed in the text.** C1 did not say that `·` and `/`
bind before `+` and `−`; nothing said that `m`, `se`, `sd`, `reg` and the directions are
doubles; and three steps (G5 with G6, L5, I11) nested their conditions by indentation alone,
where a reader could attach a line to the wrong `if`. None was found by the comparison, because
the same author read each the same way twice; the first two were found by writing the second
file and the other three by reading the listing again afterwards. The second transcription and the two
comparison scripts are not in the tree. This check is the author's and is weaker than a
transcription by a reader who has never seen the first (§12).

## 10. Decisions

Every question this note raised is decided, all on 2026-12-17, and recorded on
[#1207](https://github.com/jscott3201/open-control-engine/issues/1207). The first is the
owner's; the others are the lead's.

| # | Decision | By | Reason, and what it costs |
| --- | --- | --- | --- |
| R1 | **Rule R: when the block's own `P` or `D₀` is not representable, the integrator state becomes NaN** (I3). In Reference execution it sticks until a reset of `PIDWithReset`, a snapshot restore or a rebuild (§5 has an erratum on the reset); Checked execution refuses the frame. | Owner | As the vendored source does: its own equations form the same infinite term in binary64. And it is visible. Holding `x_I` for the frame would be silently wrong once the error returns to range; a bound on `k` and `Nd` at load would refuse ordinary tunings. Cost: a representable state is discarded in roughly a quarter of the frames the rule applies to (§5). |
| R2 | **A non-finite held error or state gives a NaN integrator state** (I1), **and the filter state follows `e + x_D`** (F1). | Lead | At a limit `x_I = L + ε − P − D` is an `∞ − ∞`; an infinite integrator state of the error's sign is no more use to a host. This answers what the hold note left open about an infinite held error. |
| R3 | **The reference stays under `tools/pid-held-input-step/`.** | Lead | It is a tool, not a page. Cost accepted: the path is outside the documentation paths of `scripts/ci/classify-changes.sh`, so a change to it runs the determinism lane and `scripts/ci/proof-row.sh` names the engine row, though no crate changes. |
| R4 | **`frexp` and `scalbn` are exported from the maths module for the PID step.** | Lead | The listing needs the two exact operations of C3; the pinned `libm` has both. #1209 exported them from `math.rs` with a test against the bit-level definition, and the kernel of #1229 is their first caller. They are exact, so they add no strict-bit observation. |
| R5 | **The emit forms `P` and `D` as I2 does,** moved in #1214. | Lead | The regime is re-derived at each advance from `(P + D) + x_I` with `P = Q[k, e]` and `D = Q[k, Nd, e − x_D]`, which equal the plain products wherever no partial product overflows or is subnormal. Today's emit forms the derivative gain as `(k·Td)/(Td/Nd)`. A difference is a tie in the sense of §6 and harmless, but one form in both places is simpler to reason about. |

**Rejected, with the reason:** for R1, holding `x_I` and a load bound, as above, and the
exponent-chosen prescale of §5; for R2, an infinite integrator state; for R3, adding the path
to the classifier's documentation list, and moving the scripts under `docs/design/`, where no
other script lives.

## 11. The test plan the build step owes

[#1229](https://github.com/jscott3201/open-control-engine/issues/1229) transcribes §3 and
proves the transcription with items 1 to 7. Items 8 and 9 are
[#1214](https://github.com/jscott3201/open-control-engine/issues/1214)'s, which makes the classes
call the kernel:

1. **The helpers, exactly.** `XPROD`, `Q` and `LNQ` against exact rational arithmetic on
   factor lists that overflow, underflow and pass through subnormals in their partial products;
   `LOCATE` on predicates with a known threshold at a subnormal, at the smallest double, one ulp
   below the end and at the end; `frexp` and `scalbn` against their bit-level definition,
   `frexp` at `±∞` and NaN included (C3). **`expm1(x) = x` bit for bit** (C4) at the smallest
   subnormal, the largest subnormal, the smallest normal, the double below `2^−54`, and their
   negatives; and `log` of a negative argument and of `−∞` is NaN.
2. **Every named regression case of `fuzz.py`,** one test each under its name, against the
   oracle's value to `1e-11` of the scale of §6. The names include the M1, M2 and M4 inputs of
   round 4, the zero-error leaves of round 1 at every step length the reviews used, and the
   two rule-R cases.
3. **The five exact equalities of the listing's thresholds,** each hit on purpose by a named
   case, with a test that asserts the equality is reached and not only the result:

   | Equality | Where | Named case | Depends on the maths library |
   | --- | --- | --- | --- |
   | `a = 1` | G2 | `equality: a = 1 in G2` (`Ti·Ni = h = 1`, a PI held at a limit) | no |
   | `a = 1` | L2 | `equality: a = 1 in L2` (the same, leaving; the first test of `LEFT` is at `a = 1`) | no |
   | `z = 1` | H5 | `equality: z = 1 in H5` (`ρ = 0.5`, `a = 2`) | no |
   | `t_σ = h` | I11 | `equality: t_σ = h in I11` (`h` set to the `t_σ` the listing computes) | yes |
   | `u₀ = 0` | V2 | `equality: u₀ = 0 in V2` (a quasi-steady case whose second phase starts with an excess of exactly zero) | yes |

   The last two reach their equality with this platform's `log` and `exp`. With the pinned
   module the test of #1229 sets `h` to its own kernel's `t_σ` for the fourth. The fifth needed
   no input of its own: the named case reaches `u₀ = 0` with the pinned module too. (In the
   search made for this note roughly one quasi-steady case in ten reached it.)
4. **The strata,** from a fixture file written by `fuzz.py --fixtures`: each input as the
   sixteen hex digits of its bit pattern (`to_bits`), which no parser can round, and the
   oracle's states as decimal strings. The kernel's states meet the same tolerance in every
   stratum, return NaN exactly where rule R or I1 says, and an infinity exactly where the exact
   state is beyond the double range. **The fixture to commit is `--cases 100`:** the named
   cases and 100 per stratum, 2239 lines, about 1.1 MB. The larger runs stay out of the tree
   and are reproduced from the seed.
5. **The identities:** a zero step returns both states bit for bit, including NaN states and
   `−0`; one step against two parts to the bound of §6.
6. **The rules of §5,** each by a test that names it: F1, I1, rule R, the two overflowing
   differences, the prescale on each of its five triggers, and `h` NaN, negative and infinite.
7. **The cost:** a test build that counts calls asserts no step of the fixtures exceeds 980
   maths-library calls or 674 `XPROD` calls, and that `LOCATE` never exceeds 63 iterations.
8. **The strict-bit corpus** (hold note D4), observed in the four native cells before the
   re-blessed goldens are accepted. Each entry is a named regression case of `fuzz.py`, with
   the state bits of the pinned module recorded by that pull request:

   | Entry | Named case |
   | --- | --- |
   | a limited PI frame | `PI, held at a limit` |
   | a leaving PI frame | `PI, leave and cross` |
   | a long zero-error leave | `zero error leave, h = 4.5e5` |
   | near `T = τ` with a tiny error | `ρ rounds to 1 with e = -1e-17, h = 60` and `T/τ = 1 − 1e-9 with e = -1e-17, h = 60` |
   | `ρ` rounding to 1 over a huge step | `M2 ρ rounds to 1, h = 1e16` |
   | `expm1` at subnormal arguments | not a PID frame: `expm1` observed at the arguments of item 1, with the functions #1209 adds |
   | a `T < τ` case decided by the extremum | `M1 quasi-steady leave, h = 2500` |
   | exact resonance | `M2 exact resonance, h = 5e307, D0 < 0` |
   | a prescaled frame | `M4 w − L overflows` |

   (Done in [#1214](https://github.com/jscott3201/open-control-engine/issues/1214), in the table
   beside the corpus, `held_inputs.tsv`, as the hold note's erratum to D4 says. The entries drive
   the classes, not the kernel, so each named case is two or three frames: the start state is
   loaded with `xi_start` and `yd_start`, which holds it to what a first frame can show.)

9. **The characterisation tests of the anti-windup defect (#1132) flip,** and the PID goldens
   that move are listed in that pull request. (Done in #1214.)

## 12. Not verified

- Every number in §8 is from the platform's maths library on one machine (macOS, arm64). #1229
  repeated the run on the same machine with `exp`, `expm1` and `log` of the pinned `libm` 0.2.16
  in `listing.py`: the 39 named and 110,000 random cases, nothing failed, worst error `2.9e-14`.
  The kernel returned that listing's bits on 1,860,234 steps. The scripts for both are not in
  the tree. On other machines the evidence is the fixture alone: the kernel's tests hold its
  2,239 rows to the listing's bits, as digests, in every cell that runs them.
- The oracle is the only source of exact values. It was written for this note by the same
  author as the listing; its independence is of code and formulation, not of person. It agrees
  with the round-4 review's quoted values on the inputs that review named.
- The transcription check of §9 was made by the author of the listing, from the text. The
  review's independent transcription, written from this note before `listing.py` was opened,
  agreed bit for bit on 670,032 steps; that is the review's report and its script is not in
  the tree.
- The two counts of rule-R cases with a representable exact state, 497 here and 642 in the
  review, were not reconciled (§5).
- That the vendored class breaks down where rule R applies was not re-derived here beyond the
  plain fact that it forms the same product `k·e`.
- The standard's text for `Reals.PID` has not been read; the equations are the Modelica
  Buildings Library class's, as the PID note records.
