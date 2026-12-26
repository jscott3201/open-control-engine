#!/usr/bin/env python3
"""Derive the inputs and correctly rounded references of the pinned maths-function table.

    python3 -I derive_functions.py > functions.tsv

This is the independent side of `tests/strict_bits/functions.rs` (issue #1209). It shares no code
with the engine or with `libm`: it chooses the inputs, mimicking only the branch conditions of the
pinned `libm` 0.2.16 sources (`src/math/expm1.rs`, `src/math/log1p.rs`) to put an input on each
side of every branch threshold, and computes each reference with Python's `decimal` module, whose
`exp` and `ln` are correctly rounded at the context precision.

The method, per finite input `x` that is not a special case:

1. Work at `wp = 60 + m + 10` significant digits, where `m` is the number of leading decimal
   zeros of `|x|` when `|x| < 1` (up to 324 for a subnormal) and 0 otherwise, so the absolute
   error of the step below stays far below `|x|` when the result is about `x`.
2. `expm1(x)` is `Decimal(x).exp() - 1`; `log1p(x)` is `(Decimal(1) + Decimal(x)).ln()`.
   `Decimal(x)` is the double's exact value. The relative error of either result is below
   `10^-55` (the bound is derived in the comments of `reference`).
3. The double nearest that value is `float(str(v))`, which CPython rounds correctly. The script
   then proves the rounding is the exact function's: every rounding boundary (the midpoints
   between the result and its two neighbours, and `2^1024 - 2^970` for overflow) must lie more
   than the error bound away from `v`, or it stops. It repeats the whole computation with 80
   digits and stops unless both give the same double.

The special values are the IEEE 754-2019 section 9.2 definitions of `expm1` and `lnp1`, not
computed: `expm1(+-0) = +-0`, `expm1(+inf) = +inf`, `expm1(-inf) = -1`, `lnp1(+-0) = +-0`,
`lnp1(-1) = -inf`, `lnp1(x < -1) = NaN`, `lnp1(+inf) = +inf`, and NaN for a NaN.

It writes the table with its `observed` column equal to `reference`. The pinned bits replace that
column by a capture (`OCE_STRICT_FUNCTIONS_OUT`, see the fixture README); a row where `libm` is
not correctly rounded then differs from its reference by one unit in the last place. No test runs
this script and nothing blesses its output.
"""

import math
import struct
from decimal import Decimal, localcontext
from fractions import Fraction

# ---- doubles ---------------------------------------------------------------------------------


def bits(x):
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def double(b):
    return struct.unpack("<d", struct.pack("<Q", b))[0]


def word(x):
    """The strict-bit word: a label and the 16 lowercase hex digits of the bit pattern."""
    b = bits(x)
    if math.isnan(x):
        label = "nan"
    elif x == math.inf:
        label = "+inf"
    elif x == -math.inf:
        label = "-inf"
    elif b == 0:
        label = "+zero"
    elif b == 1 << 63:
        label = "-zero"
    else:
        label = "finite"
    return f"{label}:{b:016x}"


def high(x):
    """The high 32-bit word of a double, as the libm sources read it."""
    return bits(x) >> 32


def smallest(predicate, lo, hi):
    """The smallest positive double in (lo, hi] for which `predicate` holds, by bisection on the
    bit patterns; `predicate` must be false at `lo`, true at `hi`, and monotone between."""
    a, b = bits(lo), bits(hi)
    assert not predicate(lo) and predicate(hi)
    while b - a > 1:
        m = (a + b) // 2
        if predicate(double(m)):
            b = m
        else:
            a = m
    return double(b)


def below(x):
    return math.nextafter(x, -math.inf)


# ---- references ------------------------------------------------------------------------------

TWO_1024 = Fraction(2) ** 1024
OVERFLOW = TWO_1024 - Fraction(2) ** 970  # DBL_MAX plus half its unit: rounds to infinity


def leading_zeros(x):
    return max(0, -math.floor(math.log10(abs(x)))) if abs(x) < 1 else 0


def correctly_rounded(v, rel):
    """The double nearest the exact value `t`, given `|t - v| <= rel * |v|`. Stops unless no
    rounding boundary lies within that distance of `v`, so `t` and `v` round alike."""
    d = float(str(v))
    fv = Fraction(v)
    err = abs(fv) * rel
    if math.isinf(d):
        assert abs(abs(fv) - OVERFLOW) > err, f"overflow boundary too close to {v}"
        return d
    for n in (math.nextafter(d, math.inf), math.nextafter(d, -math.inf)):
        far = (TWO_1024 if n > 0 else -TWO_1024) if math.isinf(n) else Fraction(n)
        mid = (Fraction(d) + far) / 2
        assert abs(fv - mid) > err, f"midpoint too close to {v}"
    return d


def reference(function, x, digits):
    if math.isnan(x):
        return math.nan
    if x == 0:
        return x
    if function == "expm1":
        if x == math.inf:
            return math.inf
        if x == -math.inf:
            return -1.0
        if x > 710:
            # e^x - 1 is increasing and already rounds to +inf at 710 (proved by the call below),
            # and decimal cannot hold e^x for the largest doubles.
            assert reference(function, 710.0, digits) == math.inf
            return math.inf
    else:
        if x == -1:
            return -math.inf
        if x < -1:
            return math.nan
        if x == math.inf:
            return math.inf
    wp = digits + leading_zeros(x) + 10
    with localcontext() as ctx:
        ctx.prec = wp
        ctx.Emax = 10**6
        ctx.Emin = -(10**6)
        if function == "expm1":
            # exp is correctly rounded at wp digits and the subtraction rounds once more: an
            # absolute error below 10^(1-wp) * (e^x + |v|), which against |e^x - 1| >= |x| / e
            # (|x| < 1) or >= (1 - 1/e) * min(1, e^x) (|x| >= 1) is a relative error far below
            # 10^-(digits - 5).
            v = Decimal(x).exp() - 1
        else:
            # 1 + x rounds once at wp digits (a relative error below 10^(1-wp) in the argument,
            # so an absolute error below 2 * 10^(1-wp) in the logarithm) and ln rounds once
            # more; against |ln(1 + x)| >= min(|x| / 2, ln 2) that is far below 10^-(digits - 5).
            v = (Decimal(1) + Decimal(x)).ln()
    return correctly_rounded(v, Fraction(1, 10 ** (digits - 5)))


def checked_reference(function, x):
    first = reference(function, x, 60)
    second = reference(function, x, 80)
    assert word(first) == word(second), f"{function}({x!r}): {first!r} != {second!r}"
    return first


# ---- inputs ----------------------------------------------------------------------------------

LN2_HI = double(0x3FE62E42FEE00000)
LN2_LO = double(0x3DEA39EF35793C76)
INVLN2 = double(0x3FF71547652B82FE)
O_THRESHOLD = double(0x40862E42FEFA39EF)


def expm1_k(x):
    """The `k` of expm1's argument reduction past 1.5 ln 2: `(INVLN2 * x +- 0.5) as i32`."""
    return int(INVLN2 * x + (-0.5 if x < 0 else 0.5))


def expm1_k1_reduced(x):
    """The reduced argument of expm1's k = 1 branch, `(x - LN2_HI) - LN2_LO`."""
    return (x - LN2_HI) - LN2_LO


def log1p_k(x):
    """The `k` of log1p's reduction of u = 1 + x."""
    hu = high(1.0 + x) + 0x3FF00000 - 0x3FE6A09E
    return (hu >> 20) - 0x3FF


SPECIALS = [
    ("zero", 0.0),
    ("zero", -0.0),
    ("infinity", math.inf),
    ("infinity", -math.inf),
    ("nan", double(0x7FF8000000000000)),
    ("nan", double(0xFFF8000000000000)),
    ("subnormal-smallest", double(1)),
    ("subnormal-smallest", -double(1)),
    ("subnormal-mid", double(0x0008000000000000)),
    ("subnormal-mid", -double(0x0008000000000000)),
    ("subnormal-largest", double(0x000FFFFFFFFFFFFF)),
    ("subnormal-largest", -double(0x000FFFFFFFFFFFFF)),
    ("normal-smallest", double(0x0010000000000000)),
    ("normal-smallest", -double(0x0010000000000000)),
    ("tiny", 1e-300),
    ("tiny", -1e-300),
    ("tiny", 1e-100),
    ("tiny", -1e-100),
    ("tiny", 1e-20),
    ("tiny", -1e-20),
    ("small", 1e-16),
    ("small", -1e-16),
    ("small", 1e-10),
    ("small", -1e-10),
    ("small", 1e-8),
    ("small", -1e-8),
    ("small", 1e-5),
    ("small", -1e-5),
    ("small", 1e-3),
    ("small", -1e-3),
]


def both_signs(case, x):
    return [(case, x), (case, -x)]


def expm1_inputs():
    rows = list(SPECIALS)
    # |x| < 2^-54 returns x; 2^-54 itself takes the polynomial (high word 0x3c900000).
    rows += both_signs("below-2^-54-returns-x", double(0x3C8FFFFFFFFFFFFF))
    rows += both_signs("at-2^-54-polynomial", double(0x3C90000000000000))
    # |x| > 0.5 ln 2 starts the argument reduction (high word 0x3fd62e42).
    rows += both_signs("half-ln2-unreduced", double(0x3FD62E42FFFFFFFF))
    rows += both_signs("half-ln2-reduced", double(0x3FD62E4300000000))
    # In the k = 1 branch, a reduced argument below -0.25 takes `-2 (e - (x + 0.5))`.
    edge = smallest(lambda x: not expm1_k1_reduced(x) < -0.25, 0.40, 0.50)
    rows.append(("k1-reduced-below-quarter", below(edge)))
    rows.append(("k1-reduced-at-quarter", edge))
    # |x| < 1.5 ln 2 fixes k = +-1; past it k is rounded from x / ln 2 (high word 0x3ff0a2b2).
    rows += both_signs("one-and-half-ln2-fixed-k", double(0x3FF0A2B1FFFFFFFF))
    rows += both_signs("one-and-half-ln2-rounded-k", double(0x3FF0A2B200000000))
    # k < 20 and k >= 20 form the result differently.
    edge = smallest(lambda x: expm1_k(x) >= 20, 13.0, 14.0)
    rows.append(("k-19", below(edge)))
    rows.append(("k-20", edge))
    # |x| >= 56 ln 2 (high word 0x4043687a): a negative x returns -1 without the polynomial.
    rows += both_signs("below-56-ln2", double(0x40436879FFFFFFFF))
    rows += both_signs("at-56-ln2", double(0x4043687A00000000))
    # k > 56 leaves the range where `1 - 2^-k` is formed exactly.
    edge = smallest(lambda x: expm1_k(x) >= 57, 39.0, 40.0)
    rows.append(("k-56", below(edge)))
    rows.append(("k-57", edge))
    # k = 1024 scales by 2 * 2^1023 instead of 2^k.
    edge = smallest(lambda x: expm1_k(x) >= 1024, 709.0, 709.7)
    rows.append(("k-1023", below(edge)))
    rows.append(("k-1024", edge))
    # Overflow: x > O_THRESHOLD returns +inf; at it the result is finite.
    rows.append(("overflow-threshold", O_THRESHOLD))
    rows.append(("overflow-above-threshold", math.nextafter(O_THRESHOLD, math.inf)))
    rows += [
        ("overflow", 710.0),
        ("overflow", 1e300),
        ("overflow", double(0x7FEFFFFFFFFFFFFF)),
        ("saturated-negative", -40.0),
        ("saturated-negative", -745.2),
        ("saturated-negative", -1e300),
        ("saturated-negative", -double(0x7FEFFFFFFFFFFFFF)),
        ("near-minus-one", -36.0),
        ("near-minus-one", -37.0),
        ("near-minus-one", -38.0),
        ("ln-2", double(0x3FE62E42FEFA39EF)),
        ("ln-half", -double(0x3FE62E42FEFA39EF)),
    ]
    rows += ordinary(range(-30, 10, 3), negative=True)
    return rows


def log1p_inputs():
    rows = list(SPECIALS)
    # x <= -1 (high word 0xbff00000 or more, negative): -1 gives -inf, anything below it NaN.
    rows += [
        ("minus-one", -1.0),
        ("below-minus-one", double(0xBFF0000000000001)),
        ("below-minus-one", -2.0),
        ("below-minus-one", -double(0x7FEFFFFFFFFFFFFF)),
        ("above-minus-one", double(0xBFEFFFFFFFFFFFFF)),
        ("above-minus-one", -0.999999),
        ("above-minus-one", -0.99),
        ("above-minus-one", -0.9),
        ("above-minus-one", -0.75),
    ]
    # |x| < 2^-53 returns x; 2^-53 itself takes the polynomial (high word 0x3ca00000).
    rows += both_signs("below-2^-53-returns-x", double(0x3C9FFFFFFFFFFFFF))
    rows += both_signs("at-2^-53-polynomial", double(0x3CA0000000000000))
    # Below sqrt(2) - 1 (high word 0x3fda827a) f = x exactly; above it 1 + x is formed and reduced.
    rows.append(("sqrt2-minus-1-exact-f", double(0x3FDA8279FFFFFFFF)))
    rows.append(("sqrt2-minus-1-reduced", double(0x3FDA827A00000000)))
    # Above 1 - sqrt(2)/2 in magnitude (high word 0xbfd2bec4) a negative x is reduced as well.
    rows.append(("negative-exact-f", double(0xBFD2BEC4FFFFFFFF)))
    rows.append(("negative-reduced", double(0xBFD2BEC500000000)))
    # k >= 2 forms the correction term as 1 - (u - x) instead of x - (u - 1).
    edge = smallest(lambda x: log1p_k(x) >= 2, 1.0, 3.0)
    rows.append(("k-1", below(edge)))
    rows.append(("k-2", edge))
    # k >= 54 drops the correction term.
    edge = smallest(lambda x: log1p_k(x) >= 54, 1e15, 1e17)
    rows.append(("k-53", below(edge)))
    rows.append(("k-54", edge))
    rows += [
        ("large", 2.0**53),
        ("large", 1e20),
        ("large", 1e100),
        ("large", 1e300),
        ("large", double(0x7FEFFFFFFFFFFFFF)),
        ("e-minus-1", double(0x3FFB7E151628AED3)),
    ]
    rows += ordinary(range(-30, 34, 3), negative=False)
    rows += [("ordinary", -x) for x in (0.1, 0.25, 0.5)]
    return rows


def ordinary(exponents, negative):
    """A spread of ordinary arguments, 1.3 * 2^k: away from every branch threshold above."""
    rows = []
    for k in exponents:
        x = 1.3 * 2.0**k
        rows.append(("ordinary", x))
        if negative:
            rows.append(("ordinary", -x))
    return rows


def unique(rows):
    """Keeps the first case of an input that two cases name, by bit pattern."""
    seen, out = set(), []
    for case, x in rows:
        if bits(x) not in seen:
            seen.add(bits(x))
            out.append((case, x))
    return out


HEADER = """\
# The pinned maths functions `expm1` and `log1p` (issue #1209), observed in every strict-bit cell.
# Inputs and `reference` (the correctly rounded value) come from derive_functions.py beside this
# file, which computes with Python's decimal module and shares no code with the engine or libm.
# `observed` is what the pinned libm 0.2.16 returned when the table was captured (README.md here
# says how and where); every strict-bit cell must return it bit for bit, a NaN as any NaN, and it
# may differ from `reference` by one unit in the last place at most.
function\tcase\tinput\treference\tobserved
"""


def main():
    out = [HEADER]
    for function, inputs in (("expm1", expm1_inputs()), ("log1p", log1p_inputs())):
        for case, x in unique(inputs):
            r = word(checked_reference(function, x))
            out.append(f"{function}\t{case}\t{word(x)}\t{r}\t{r}\n")
    print("".join(out), end="")


if __name__ == "__main__":
    main()
