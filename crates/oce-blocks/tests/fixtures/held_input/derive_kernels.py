#!/usr/bin/env python3
"""Derive the inputs and correctly rounded references of the held-input kernel table.

    python3 -I derive_kernels.py > kernels.tsv

This is the independent side of `src/held_input_oracle_tests.rs` (issue #1211). It shares no code
with the engine or with `libm`, and it does not use the engine's forms: where the kernels compute
`x + (target - x) * g` with `g = -expm1(-a)`, switch to a fallback on overflow and return the
target at saturation, this script evaluates the solution of the vendored equations directly, in
exact rational arithmetic (`fractions`) around one exponential from `decimal`:

    fraction  1 - e^-a
    decay     target - (target - x) e^-a              der(x) = (target - x) / T,  a = h / T
    slew      der(y) = clamp((v - y) / td, falling, rising), v held, solved event by event:
              inside  falling td <= v - y <= rising td:   v - (v - y) e^(-h / td)
              above   it, with t1 = (v - y - rising td) / rising:
                      h <= t1:  y + rising h      else:  v - rising td e^(-(h - t1) / td)
              below   it: the mirror image with `falling`

Every operand is a double read as its exact rational value; products, differences and the switch
time `t1` are exact. Only the exponential is rounded: `decimal` computes it correctly rounded at
the working precision, a relative error below `10^-digits` in `e^-a` for `a >= 1` and in
`1 - e^-a` for `a < 1` (the exponent is converted with 30 guard digits and is at most 4000 here,
so its conversion error is far below that; `completed` says how small `a` are held). For `a > 4000` the
exponential is below `10^-1737`, so the term it multiplies is below `10^-1400` for any doubles
and the response rounds to its limit (the target, or 1), which the script returns directly.

The double nearest each value comes from CPython's integer division, which rounds correctly.
The script then proves that rounding is the exact response's: every rounding boundary (the
midpoints to the two neighbours) must lie further from the computed value than its error bound,
or it stops; and it repeats each row at 60 and at 90 digits and stops unless both give the same
double. A zero reference carries no sign: the test compares values.

Inputs are fixed lists and a seeded integer generator (splitmix64) that builds doubles from bits,
so the table is the same bytes on every platform. Operands are finite: what the kernels return for
a NaN, an infinity or a zero step is a rule of the design note, tested in Rust, not a value of the
equations. A `v - y` that overflows a double is no obstacle here (the rationals are exact, and the
response lies between `y` and `v`, so it is always representable): the rows added after the first
review hold such steps, and those added after the second sit on the edges of that path. No test
runs this script and nothing blesses its output.
"""

import math
import struct
from decimal import Decimal, localcontext
from fractions import Fraction

MAX = struct.unpack("<d", struct.pack("<Q", 0x7FEFFFFFFFFFFFFF))[0]
TWO_1024 = Fraction(2) ** 1024
LONG = 4000  # time constants past which the response rounds to its limit (see above)


def bits(x):
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def double(b):
    return struct.unpack("<d", struct.pack("<Q", b))[0]


def word(x):
    """A label and the 16 lowercase hex digits of the bit pattern, as `functions.tsv` writes it."""
    b = bits(x)
    if b & ~(1 << 63) == 0:
        label = "+zero" if b == 0 else "-zero"
    else:
        label = "finite"
    assert math.isfinite(x)
    return f"{label}:{b:016x}"


def above(x):
    return math.nextafter(x, math.inf)


def below(x):
    return math.nextafter(x, -math.inf)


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


# ---- the exact responses -----------------------------------------------------------------------


def exp_neg(a, digits):
    """`e^-a` for a rational `1 <= a <= LONG`, with a relative error below `10^-digits`."""
    with localcontext() as ctx:
        ctx.prec = digits + 30
        return Fraction((-(Decimal(a.numerator) / Decimal(a.denominator))).exp())


def completed(a, digits):
    """`1 - e^-a` for a rational `0 < a < 1`, with a relative error below `10^-digits`: the
    working precision grows by the leading decimal zeros of `a` (up to 324 for a subnormal), so
    the subtraction's absolute error stays that far below the result, which is at least `a / 2`."""
    zeros = len(str(a.denominator // a.numerator))
    with localcontext() as ctx:
        ctx.prec = digits + 30 + zeros
        return Fraction(1 - (-(Decimal(a.numerator) / Decimal(a.denominator))).exp())


def decayed(limit, distance, a, digits):
    """`limit - distance * e^-a` and a bound on its absolute error, or `None` in place of the
    value when it rounds to `limit` (a double) outright. Below one time constant it is formed
    as `(limit - distance) + distance * (1 - e^-a)`, so that neither form subtracts two nearly
    equal rounded terms because of the exponential itself."""
    if distance == 0:
        return limit, 0
    if a == 0:
        return limit - distance, 0
    if a > LONG:
        return None, 0
    if a < 1:
        term = distance * completed(a, digits)
        return (limit - distance) + term, abs(term) / 10**digits
    term = distance * exp_neg(a, digits)
    return limit - term, abs(term) / 10**digits


def nearest(value, err):
    """The double nearest the exact value `t`, given `|t - value| <= err`."""
    d = value.numerator / value.denominator
    if err:
        for n in (above(d), below(d)):
            far = (TWO_1024 if n > 0 else -TWO_1024) if math.isinf(n) else Fraction(n)
            mid = (Fraction(d) + far) / 2
            assert abs(value - mid) > err, f"midpoint too close to {float(value)!r}"
    return d


def fraction_reference(a, digits):
    value, err = decayed(Fraction(1), Fraction(1), Fraction(a), digits)
    return 1.0 if value is None else nearest(value, err)


def decay_reference(x, target, a, digits):
    value, err = decayed(Fraction(target), Fraction(target) - Fraction(x), Fraction(a), digits)
    return target if value is None else nearest(value, err)


def slew_reference(y, v, td, h, falling, rising, digits):
    fy, fv, ftd, fh = Fraction(y), Fraction(v), Fraction(td), Fraction(h)
    d = fv - fy
    for rate in (Fraction(falling), Fraction(rising)):
        band = rate * ftd
        if (d < band) if rate < 0 else (d > band):
            switch = (d - band) / rate
            if fh <= switch:
                return nearest(fy + rate * fh, 0)
            value, err = decayed(fv, band, (fh - switch) / ftd, digits)
            return v if value is None else nearest(value, err)
    value, err = decayed(fv, d, fh / ftd, digits)
    return v if value is None else nearest(value, err)


def checked(reference, *operands):
    first, second = reference(*operands, 60), reference(*operands, 90)
    assert bits(first) == bits(second), f"{operands!r}: {first!r} != {second!r}"
    return first


# ---- inputs ------------------------------------------------------------------------------------


class Generator:
    """splitmix64: integers only, so every platform draws the same doubles."""

    def __init__(self, seed):
        self.state = seed

    def next(self):
        self.state = (self.state + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def below(self, n):
        return self.next() % n

    def magnitude(self, lo, hi):
        """A double spread evenly over the binades of `[2^lo, 2^hi)`."""
        exponent = lo + self.below(hi - lo)
        return double(((exponent + 1023) << 52) | (self.next() >> 12))

    def signed(self, lo, hi):
        x = self.magnitude(lo, hi)
        return -x if self.below(2) else x


# The step number at which `1 - e^-a` first rounds to 1: just past 54 ln 2.
SATURATION = smallest(lambda a: checked(fraction_reference, a) == 1.0, 37.0, 38.0)

STEP_NUMBERS = [
    ("zero", 0.0),
    ("subnormal-smallest", double(1)),
    ("subnormal-largest", double(0x000FFFFFFFFFFFFF)),
    ("normal-smallest", double(0x0010000000000000)),
    ("tiny", 1e-300),
    ("ratio-1e-18", 1e-18),
    ("below-2^-54", double(0x3C8FFFFFFFFFFFFF)),
    ("at-2^-54", double(0x3C90000000000000)),
    ("ratio-1e-15", 1e-15),
    ("ratio-1e-12", 1e-12),
    ("ratio-1e-9", 1e-9),
    ("ratio-1e-8", 1e-8),
    ("ratio-1e-6", 1e-6),
    ("ratio-1e-3", 1e-3),
    ("half-ln2-unreduced", double(0x3FD62E42FFFFFFFF)),
    ("half-ln2-reduced", double(0x3FD62E4300000000)),
    ("half", 0.5),
    ("ln-2", double(0x3FE62E42FEFA39EF)),
    ("one", 1.0),
    ("one-and-half-ln2-fixed-k", double(0x3FF0A2B1FFFFFFFF)),
    ("one-and-half-ln2-rounded-k", double(0x3FF0A2B200000000)),
    ("ratio-1e1", 10.0),
    ("thirty", 30.0),
    ("thirty-six", 36.0),
    ("thirty-seven", 37.0),
    ("below-saturation", below(SATURATION)),
    ("at-saturation", SATURATION),
    ("above-saturation", above(SATURATION)),
    ("thirty-eight", 38.0),
    ("below-56-ln2", double(0x40436879FFFFFFFF)),
    ("at-56-ln2", double(0x4043687A00000000)),
    ("forty", 40.0),
    ("ratio-1e3", 1e3),
    ("ratio-1e6", 1e6),
    ("ratio-1e9", 1e9),
    ("ratio-1e12", 1e12),
    ("ratio-1e15", 1e15),
    ("ratio-1e18", 1e18),
    ("huge", 1e300),
    ("largest", MAX),
]

DECAY_PAIRS = [
    ("note-example", 72.0, 21.3),
    ("rise-from-zero", 0.0, 1.0),
    ("fall-to-zero", 1.0, 0.0),
    ("negative-zero-state", -0.0, 1.0),
    ("to-negative-zero", 1.0, -0.0),
    ("through-zero", -1.0, 1.0),
    ("through-zero", 3.5, -2.25),
    ("steady", 21.3, 21.3),
    ("steady", -1e300, -1e300),
    ("steady-zero", 0.0, 0.0),
    ("one-unit-apart", 1.0, above(1.0)),
    ("one-unit-apart", above(1.0), 1.0),
    ("small-against-large", 1e-20, 1e20),
    ("large-against-small", 1e20, 1e-20),
    ("subnormal-state", double(1), 1.0),
    ("subnormal-pair", double(3), -double(0x000FFFFFFFFFFFFF)),
    ("subnormal-target", 1.0, double(0x0008000000000000)),
    ("huge-same-sign", 1e308, 1e300),
    ("huge-opposite", -1e300, 1e300),
    ("difference-overflows", -1e308, 1e308),
    ("difference-overflows", 1e308, -1e308),
    ("difference-overflows", MAX, -MAX),
    ("difference-overflows", -MAX, MAX),
    # `target - x` rounds to infinity from 2^1024 - 2^970 on: one pair on each side.
    ("difference-just-overflows", -MAX, double(0x7C90000000000000)),
    ("difference-just-finite", -MAX, below(double(0x7C90000000000000))),
    ("difference-just-overflows", double(0x7FE0000000000000), -double(0x7FE0000000000000)),
    ("difference-just-finite", below(double(0x7FE0000000000000)), -double(0x7FE0000000000000)),
]

# (rising, falling, td): the class defaults, the note's examples and the ends of the range.
SLEW_PARAMETERS = [
    ("limit-slew-rate-default", 1.0, -1.0, 10.0),
    ("unequal-rates", 0.7, -0.3, 10.0),
    ("erratum-example", 0.3, -0.3, 3.0),
    ("ramp-default", 2.0, -2.0, 0.002),
    ("floors", 1e-37, -1e-37, 1e-15),
    ("fast-and-short", 1e300, -1e300, 1e-300),
    ("slow-and-long", 1e-300, -1e-300, 1e300),
    ("subnormal-time-constant", 1.0, -1.0, double(0x0000000000004000)),
    ("subnormal-band", 1e-160, -1e-160, 1e-160),
    ("huge-time-constant", 1e-3, -1e-3, 1e305),
    ("band-overflows", 1e200, -1e200, 1e200),
]
SLEW_TARGETS = [0.1, -72.0, 0.0]
AFTER_SWITCH = [1e-18, 1e-9, 0.5, 30.0, 37.4, 37.45, 100.0, 1e18]
IN_LINEAR = [1e-18, 1e-9, 1e-3, 1.0, 37.4, 37.45, 1e3, 1e18]


def finite_step(h):
    """A step is positive and at most half the largest double, as the frame driver bounds it."""
    return min(max(h, double(1)), MAX / 2)


def slew_cases():
    rows = []
    for name, rising, falling, td in SLEW_PARAMETERS:
        for v in SLEW_TARGETS:
            for side, rate in (("rising", rising), ("falling", falling)):
                band = rate * td
                if math.isinf(band):
                    # Every finite distance is inside the linear region.
                    for k in IN_LINEAR:
                        rows.append((f"{name}-{side}-linear", v - rate, v, finite_step(td * k)))
                    continue
                # Inside the linear region, at half the band and at its edge, both sides of it.
                for k in IN_LINEAR:
                    rows.append((f"{name}-{side}-linear", v - band / 2, v, finite_step(td * k)))
                edge = v - band
                for label, y in (("edge", edge), ("edge-inside", edge + (v - edge) / 4)):
                    rows.append((f"{name}-{side}-{label}", y, v, finite_step(td)))
                # Outside it: five bands away, so four bands are covered at the rate.
                y = v - 5 * band
                d = Fraction(v) - Fraction(y)
                if (d < Fraction(rate) * Fraction(td)) if rate < 0 else (d > Fraction(rate) * Fraction(td)):
                    switch = (d - Fraction(rate) * Fraction(td)) / Fraction(rate)
                    at = switch.numerator / switch.denominator
                    if math.isfinite(at) and at > 0:
                        for label, h in (
                            ("early", at / 2),
                            ("before-switch", below(at)),
                            ("at-switch", at),
                            ("after-switch", above(at)),
                        ):
                            rows.append((f"{name}-{side}-{label}", y, v, finite_step(h)))
                        for k in AFTER_SWITCH:
                            rows.append((f"{name}-{side}-decay", y, v, finite_step(at + td * k)))
                    else:
                        rows.append((f"{name}-{side}-never-switches", y, v, finite_step(td)))
    out = []
    for name, rising, falling, td in SLEW_PARAMETERS:
        out += [(case, y, v, td, h, falling, rising) for case, y, v, h in rows if case.startswith(name + "-")]
    return out


def random_decay(count):
    g = Generator(0x1211_DECA)
    rows = []
    while len(rows) < count:
        kind = g.below(5)
        if kind == 0:
            x, target = g.signed(-10, 10), g.signed(-10, 10)
        elif kind == 1:
            x, target = g.signed(-300, 300), g.signed(-300, 300)
        elif kind == 2:
            x = g.signed(-10, 10)
            target = x * (1.0 + g.magnitude(-52, -1))
        elif kind == 3:
            x = g.magnitude(1000, 1024)
            target = -g.magnitude(1000, 1024)
            if g.below(2):
                x, target = target, x
        else:
            # a subnormal state, from its bits
            x, target = double(g.next() >> 12), g.signed(-10, 10)
        a = g.magnitude(-60, 60) if g.below(2) else g.magnitude(-10, 6)
        rows.append(("random", x, target, a))
    return rows


def random_slew(count):
    g = Generator(0x1211_51E0)
    rows = []
    while len(rows) < count:
        wide = g.below(4) == 0
        rising = g.magnitude(-120, 120) if wide else g.magnitude(-20, 20)
        falling = -(g.magnitude(-120, 120) if wide else g.magnitude(-20, 20))
        td = g.magnitude(-900, 900) if g.below(8) == 0 else g.magnitude(-40, 40)
        v = g.signed(-200, 200) if wide else g.signed(-10, 10)
        kind = g.below(4)
        if kind == 0:
            y = g.signed(-200, 200) if wide else g.signed(-10, 10)
        elif kind == 1:
            # inside or near the linear region
            band = (rising if g.below(2) else falling) * td
            y = v - band * g.magnitude(-6, 3)
        else:
            # outside it, by up to a million bands
            band = (rising if g.below(2) else falling) * td
            y = v - band * g.magnitude(0, 20)
        if not (math.isfinite(y) and math.isfinite(v - y)):
            continue
        h = td * g.magnitude(-60, 60) if g.below(2) else td * g.magnitude(-10, 6)
        if kind >= 2:
            d = Fraction(v) - Fraction(y)
            rate = Fraction(rising) if d > 0 else Fraction(falling)
            switch = (d - rate * Fraction(td)) / rate
            if switch > 0:
                at = switch.numerator / switch.denominator if switch < TWO_1024 else math.inf
                if math.isfinite(at):
                    h = at * g.magnitude(-3, 1) + (h if g.below(2) else 0.0)
        if not math.isfinite(h) or h <= 0:
            continue
        rows.append(("random", y, v, td, finite_step(h), falling, rising))
    return rows


# ---- rows added after the first review (issue #1211): appended, so the earlier rows keep their
# ---- bytes and their order.

REVIEW_CASES = [
    # (case, y, v, td, h, falling, rising); the first eight have a `v - y` that overflows.
    ("overflow-before-switch", -1e308, 1e308, 10.0, 1e7, -1e300, 1e300),
    ("overflow-past-switch", -1e308, 1e308, 10.0, 15.0, -1e307, 1e307),
    ("overflow-past-switch", -1e308, 1e308, 10.0, 100.0, -1e307, 1e307),
    ("overflow-past-switch", -1e308, 1e308, 10.0, 1e3, -1e307, 1e307),
    ("overflow-past-switch-falling", 1e308, -1e308, 10.0, 1e3, -1e307, 1e307),
    ("overflow-band-overflows-at-rate", -MAX, MAX, 2e8, 1e8, -1e300, 1e300),
    ("overflow-band-overflows-at-rate", MAX, -MAX, 2e8, 1e8, -1e300, 1e300),
    ("overflow-both-half-bands-infinite", -1e308, 1e308, 1e200, 5e199, -1e200, 1e200),
    # A finite distance whose travel `rate * h` rounds past the largest double before the switch.
    ("travel-overflows", 0.0, MAX, 1e-13, 22737002.234991834, -7.906465048834357e300, 7.906465048834357e300),
    ("travel-overflows", 0.0, -MAX, 1e-13, 22737002.234991834, -7.906465048834357e300, 7.906465048834357e300),
]


def edge_rows():
    """One double outside and one inside each region edge, as the kernel's own rounded
    comparison `v - y` against `rate * td` places them, and steps on both sides of saturation
    after the switch."""
    rows = []
    for name, rising, falling, td in SLEW_PARAMETERS[:4]:
        for v in (0.1, -72.0):
            for side, rate in (("rising", rising), ("falling", falling)):
                band = rate * td
                outside = (lambda y: v - y > band) if rate > 0 else (lambda y: v - y < band)
                step = below if rate > 0 else above
                y = v - band
                while outside(y):
                    y = above(y) if rate > 0 else below(y)
                while not outside(y):
                    inside, y = y, step(y)
                for h in (td / 4, td, 40 * td):
                    rows.append((f"{name}-{side}-one-inside-edge", inside, v, td, h, falling, rising))
                    rows.append((f"{name}-{side}-one-outside-edge", y, v, td, h, falling, rising))
                far = v - 5 * band
                switch = (Fraction(v) - Fraction(far) - Fraction(rate) * Fraction(td)) / Fraction(rate)
                at = switch.numerator / switch.denominator
                for number in (below(SATURATION), SATURATION, above(SATURATION)):
                    h = at + td * number
                    for near in (below(h), h, above(h)):
                        rows.append((f"{name}-{side}-decay-near-saturation", far, v, td, near, falling, rising))
    return rows


def floor_rows(count):
    """Random steps at the time-constant and rate floors of the two classes, and at the lowest
    time constant the accuracy bound is stated for."""
    g = Generator(0x1211_F100)
    floors = [
        ("limit-slew-rate-floors", 1e-13, -1e-13, 1e-13),
        ("ramp-floors", 1e-37, -1e-37, 1e-15),
        ("limit-slew-rate-floor-time-constant", None, None, 1e-13),
        ("ramp-floor-time-constant", None, None, 1e-15),
        ("lowest-time-constant", None, None, 1e-290),
    ]
    rows = []
    for name, rising, falling, td in floors:
        made = 0
        while made < count:
            r = rising if rising else g.magnitude(-20, 20)
            f = falling if falling else -g.magnitude(-20, 20)
            v = g.signed(-10, 10)
            band = (r if g.below(2) else f) * td
            kind = g.below(3)
            if kind == 0:
                y = v - band * g.magnitude(-6, 3)
            elif kind == 1:
                y = v - band * g.magnitude(0, 60)
            else:
                y = g.signed(-10, 10)
            d = Fraction(v) - Fraction(y)
            rate = Fraction(r) if d > 0 else Fraction(f)
            switch = (d - rate * Fraction(td)) / rate
            if switch > 0 and switch < TWO_1024:
                at = switch.numerator / switch.denominator
                h = at * g.magnitude(-3, 1) + (td * g.magnitude(-10, 6) if g.below(2) else 0.0)
            else:
                h = td * g.magnitude(-10, 6)
            if not (math.isfinite(h) and h > 0 and math.isfinite(v - y)):
                continue
            rows.append((f"{name}-random", y, v, td, finite_step(h), f, r))
            made += 1
    return rows


def overflow_rows(count):
    """Random finite states and inputs whose difference overflows: at the rate, past the
    switch, with a band that overflows and one that does not."""
    g = Generator(0x1211_0F10)
    rows = []
    while len(rows) < count:
        y = MAX if g.below(4) == 0 else g.magnitude(1023, 1024)
        v = -(MAX if g.below(4) == 0 else g.magnitude(1023, 1024))
        if g.below(2):
            y, v = v, y
        if math.isfinite(v - y):
            continue
        if g.below(2):
            rising, falling = g.magnitude(940, 1023), -g.magnitude(940, 1023)
            td = g.magnitude(-20, 90)
        else:
            rising, falling = g.magnitude(-20, 20), -g.magnitude(-20, 20)
            td = g.magnitude(-20, 20) if g.below(2) else g.magnitude(990, 1023)
        d = Fraction(v) - Fraction(y)
        rate = Fraction(rising) if d > 0 else Fraction(falling)
        switch = (d - rate * Fraction(td)) / rate
        if switch > 0:
            if switch >= TWO_1024:
                h = g.magnitude(900, 1022)
            else:
                at = switch.numerator / switch.denominator
                h = at * g.magnitude(-3, 1) + (td * g.magnitude(-10, 6) if g.below(2) else 0.0)
            case = "overflow-random-limited"
        else:
            h = td * g.magnitude(-10, 6)
            case = "overflow-random-linear"
        if not (math.isfinite(h) and h > 0):
            continue
        rows.append((case, y, v, td, finite_step(h), falling, rising))
    return rows


# ---- rows added after the second review (issue #1211): the edges of the path the kernel takes
# ---- when `v - y` overflows. Appended again, so every earlier row keeps its bytes and its order.


def kernel_half_band(rate, td):
    """Half of `rate * td` as the kernel forms it in doubles (not the oracle's value: it only
    places the inputs beside the kernel's own comparison)."""
    band = rate * td
    return band * 0.5 if math.isfinite(band) else (rate * 0.5) * td


def moved(y, ulps):
    for _ in range(abs(ulps)):
        y = above(y) if ulps > 0 else below(y)
    return y


def halves_band_edge_rows(count):
    """States whose half distance `v/2 - y/2` is within a few units in the last place of the
    half band, on both sides of it, with a `v - y` that overflows; rising and falling."""
    g = Generator(0x1211_4A1F)
    # (v, rate, td): the first puts the state on a power of two; the rest are drawn.
    sets = [(double(0x7FE8000000000000), double(0x7FD4000000000000), 4.0)]
    while len(sets) < count:
        td = g.magnitude(2, 90)
        rate = g.magnitude(1023, 1024) / td * 2.0
        half = kernel_half_band(rate, td)
        v = g.magnitude(1022, 1024)
        if not math.isfinite(half) or not 0 < 2 * Fraction(half) - Fraction(v) <= Fraction(MAX):
            continue
        sets.append((v, rate, td))
    rows = []
    for index, (v, rate, td) in enumerate(sets):
        half = kernel_half_band(rate, td)
        target = Fraction(v) - 2 * Fraction(half)
        centre = target.numerator / target.denominator
        for ulps in (-3, -2, -1, 0, 1, 2, 3):
            y = moved(centre, ulps)
            if not (math.isfinite(y) and math.isinf(v - y)):
                continue
            side = "outside" if Fraction(v) - Fraction(y) > Fraction(rate) * Fraction(td) else "inside"
            for h in (td / 4, 40 * td):
                if index % 2 == 0:
                    rows.append((f"halves-band-edge-{side}-rising", y, v, td, h, -rate / 3, rate))
                else:
                    rows.append((f"halves-band-edge-{side}-falling", -y, -v, td, h, -rate, rate / 3))
    # A band that is the largest double, so that its product is finite and its half is one unit
    # below the smallest half distance an overflowing `v - y` can have: outside only.
    top = double(0x7FE0000000000000)  # 2^1023
    for y in (-below(top), -top, -above(top), -moved(top, 2), -moved(top, 3)):
        assert math.isinf(top - y)
        for h in (double(1), 2.0, 320.0):
            rows.append(("halves-band-edge-finite-product-rising", y, top, 8.0, h, -MAX / 8, MAX / 8))
            rows.append(("halves-band-edge-finite-product-falling", -y, -top, 8.0, h, -MAX / 8, MAX / 8))
    return rows


def halves_switch_rows(count):
    """Steps one unit either side of the switch time on the same path: of the exact switch
    time's nearest double, and of the switch time the kernel computes in halves."""
    g = Generator(0x1211_5417)
    sets = [
        (-1e308, 1e308, 10.0, -1e307, 1e307),
        (1e308, -1e308, 10.0, -1e307, 1e307),
        (-MAX, MAX, 2e8, -1e300, 1e300),
    ]
    while len(sets) < count:
        y, v = g.magnitude(1023, 1024), -g.magnitude(1023, 1024)
        if g.below(2):
            y, v = v, y
        if g.below(2):
            rising, falling, td = g.magnitude(940, 1020), -g.magnitude(940, 1020), g.magnitude(-20, 90)
        else:
            rising, falling, td = g.magnitude(-20, 20), -g.magnitude(-20, 20), g.magnitude(-20, 20)
        d = Fraction(v) - Fraction(y)
        rate = Fraction(rising) if d > 0 else Fraction(falling)
        switch = (d - rate * Fraction(td)) / rate
        if math.isfinite(v - y) or not 0 < switch < Fraction(MAX) / 4:
            continue
        sets.append((y, v, td, falling, rising))
    rows = []
    for y, v, td, falling, rising in sets:
        rate = rising if v > y else falling
        exact = (Fraction(v) - Fraction(y) - Fraction(rate) * Fraction(td)) / Fraction(rate)
        at = exact.numerator / exact.denominator
        computed = ((v * 0.5 - y * 0.5 - kernel_half_band(rate, td)) / rate) * 2.0
        steps = [("before-switch", below(at)), ("at-switch", at), ("after-switch", above(at))]
        if computed != at and math.isfinite(computed) and computed > 0:
            steps += [
                ("before-computed-switch", below(computed)),
                ("at-computed-switch", computed),
                ("after-computed-switch", above(computed)),
            ]
        seen = set()
        for label, h in steps:
            if h not in seen:
                seen.add(h)
                rows.append((f"halves-{label}", y, v, td, h, falling, rising))
    return rows


HEADER = """\
# The held-input kernels (issue #1211) against the exact responses of the vendored equations.
# Inputs and `reference` (the correctly rounded exact response) come from derive_kernels.py
# beside this file: exact rational arithmetic around one exponential from Python's decimal
# module, sharing no code or form with the engine or libm. Regenerate byte for byte with
#   python3 -I derive_kernels.py > kernels.tsv
# Rows: fraction <case> <a> <reference>
#       decay    <case> <x> <target> <a> <reference>
#       slew     <case> <y> <v> <td> <h> <falling> <rising> <reference>
# src/held_input_oracle_tests.rs reads every row and states the tolerance. A zero reference
# carries no sign.
"""


def main():
    out = [HEADER]
    for case, a in STEP_NUMBERS:
        out.append(f"fraction\t{case}\t{word(a)}\t{word(checked(fraction_reference, a))}\n")
    decay = [
        (f"{pair}-{step}", x, target, a)
        for pair, x, target in DECAY_PAIRS
        for step, a in STEP_NUMBERS
    ]
    for case, x, target, a in decay + random_decay(300):
        r = checked(decay_reference, x, target, a)
        out.append(f"decay\t{case}\t{word(x)}\t{word(target)}\t{word(a)}\t{word(r)}\n")
    slew = slew_cases() + random_slew(500)
    assert all(math.isfinite(v - y) for _, y, v, *_ in slew)
    slew += REVIEW_CASES + edge_rows() + floor_rows(60) + overflow_rows(300)
    halves = halves_band_edge_rows(10) + halves_switch_rows(16)
    assert all(math.isinf(v - y) and math.isfinite(h) and h > 0 for _, y, v, _, h, *_ in halves)
    slew += halves
    for case, y, v, td, h, falling, rising in slew:
        r = checked(slew_reference, y, v, td, h, falling, rising)
        operands = "\t".join(word(o) for o in (y, v, td, h, falling, rising))
        out.append(f"slew\t{case}\t{operands}\t{word(r)}\n")
    print("".join(out), end="")


if __name__ == "__main__":
    main()
