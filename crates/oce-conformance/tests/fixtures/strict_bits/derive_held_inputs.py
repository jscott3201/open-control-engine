#!/usr/bin/env python3
"""Writes held_inputs.tsv: frames of the classes that hold an exponential decay in their state
(issue #1213, decision D4 of docs/design/block-wise-hold.md), with the exact answer to each.

    python3 -I crates/oce-conformance/tests/fixtures/strict_bits/derive_held_inputs.py

The answers come from the equations of the pinned sources, solved in continuous time with each
input held between frames: exact rational arithmetic, the exponential from Python's decimal module
at 90 digits. The state is carried from frame to frame unrounded, and only the output is rounded,
once. No code or formula is shared with the engine or with libm. The case of a row is what the exact
solution did over the interval that ends at the frame, so a label cannot claim what the row does
not do. `observed` is written equal to `reference`; README.md here says how a capture replaces it.
"""

import math
import struct
import sys
from decimal import Decimal, localcontext
from fractions import Fraction

DIGITS = 90
TWO_1024 = Fraction(2) ** 1024
OVERFLOW = TWO_1024 - Fraction(2) ** 970  # DBL_MAX plus half its unit: rounds to infinity
# 1 - e^-a rounds to 1 from a = 54 ln 2 on, where a double cannot tell the state from its target.
COMPLETE = 54 * math.log(2)


def bits(x):
    return struct.unpack(">Q", struct.pack(">d", x))[0]


def word(x):
    b = bits(x)
    if math.isnan(x):
        label = "nan"
    elif math.isinf(x):
        label = "+inf" if x > 0 else "-inf"
    elif x == 0:
        label = "-zero" if b >> 63 else "+zero"
    else:
        label = "finite"
    return f"{label}:{b:016x}"


def finite(*values):
    return all(isinstance(v, Fraction) or math.isfinite(v) for v in values)


def exp_neg(a):
    """e^-a for a rational a >= 0."""
    with localcontext() as ctx:
        ctx.prec = DIGITS + 40
        ctx.Emin = -(10**9)
        return Fraction((-(Decimal(a.numerator) / Decimal(a.denominator))).exp())


def rounded(value):
    """The double nearest `value`, which is exact or within 10^-DIGITS of itself of the exact
    answer. Stops where a rounding boundary lies that close, so both round alike."""
    if not finite(value):
        return value
    if abs(value) >= OVERFLOW:
        return math.inf if value > 0 else -math.inf
    d = value.numerator / value.denominator
    slack = abs(value) / 10 ** (DIGITS - 10)
    for n in (math.nextafter(d, math.inf), math.nextafter(d, -math.inf)):
        far = (TWO_1024 if n > 0 else -TWO_1024) if math.isinf(n) else Fraction(n)
        mid = (Fraction(d) + far) / 2
        assert value == mid or abs(value - mid) > slack, f"midpoint too close to {float(value)!r}"
    return d


# ---- one interval of each equation ---------------------------------------------------------------


def decay(x, target, a):
    """der(x) = (target - x) / T over a = h / T: the state and what it did."""
    if not finite(x, target):
        return decay_of_nonfinite(x, target, a)
    if x == target:
        return x, "steady"
    if a > 200:
        # e^-200 is below 10^-86: the state is the target for every double the output can show.
        return target, "complete"
    left = exp_neg(a)
    return target - (target - x) * left, "complete" if a > COMPLETE else "decay"


def decay_of_nonfinite(x, target, a):
    if isinstance(x, float) and math.isnan(x):
        return math.nan, "nan"
    if not finite(target):
        return (math.nan, "nan") if math.isnan(target) or not finite(x) else (target, "infinite")
    # An infinite state has no response of its own. It is defined as the target once the decay is
    # complete to rounding, and as NaN before that (the class's documentation).
    return (target, "complete") if a > COMPLETE else (math.nan, "nan")


def slew(y, v, td, h, falling, rising):
    """der(y) = min(max((v - y) / td, falling), rising) over h."""
    if not finite(y) or (not finite(v) and math.isnan(v)):
        return math.nan, "nan"
    if not finite(v):
        # The distance stays infinite, so the rate stays at its limit.
        return y + (rising if v > 0 else falling) * h, "limited"
    distance = v - y
    if falling * td <= distance <= rising * td:
        return decay(y, v, h / td)
    rate = rising if distance > 0 else falling
    edge = rate * td
    switch = (distance - edge) / rate
    if h <= switch:
        return y + rate * h, "limited"
    after = (h - switch) / td
    if after > COMPLETE:
        return v if after > 200 else v - edge * exp_neg(after), "switch-complete"
    return v - edge * exp_neg(after), "switch"


# ---- the classes ---------------------------------------------------------------------------------


def exact(x):
    return Fraction(x) if math.isfinite(x) else x


def derivative(y_start, frames):
    """Rows of `y = (k / T_nonZero) * (u - x)` with `T_nonZero = max(T, 100 * eps)`."""
    x = held_u = held_t = before = None
    for time, k, t, u in frames:
        t_floored = Fraction(max(t, 100.0 * 1e-15))
        if before is None:
            case = "start"
            x = Fraction(u) - Fraction(t) * Fraction(y_start) / Fraction(k)
        else:
            x, case = decay(x, held_u, Fraction(time - before) / held_t)
        if not finite(x):
            y = math.nan if math.isnan(x) or not finite(u) else math.copysign(math.inf, -x)
        elif not finite(u):
            y = u
        else:
            y = rounded(Fraction(k) / t_floored * (Fraction(u) - x))
        yield case, time, (k, t, u), y
        held_u, held_t, before = exact(u), t_floored, time


def limit_slew_rate(rising, falling, td, frames):
    rising, falling, td = Fraction(rising), Fraction(falling), Fraction(td)
    y = held_u = before = None
    for time, u in frames:
        if before is None:
            y, case = exact(u), "start"
        else:
            y, case = slew(y, held_u, td, Fraction(time - before), falling, rising)
        yield case, time, (u,), rounded(y)
        held_u, before = exact(u), time


def ramp(rising, falling, td, frames):
    rising, falling, td = Fraction(rising), Fraction(falling), Fraction(td)
    y = held_u = before = None
    held_active = False
    for time, u, active in frames:
        if before is not None and held_active:
            y, case = slew(y, held_u, td, Fraction(time - before), falling, rising)
        if not active:
            case = "inactive"
        elif not held_active:
            y, case = exact(u), "reinitialised"
        yield case, time, (u, float(active)), rounded(y) if active else u
        held_u, held_active, before = exact(u), active, time


# ---- the scenarios -------------------------------------------------------------------------------
#
# strict_bits/held_inputs.rs holds the parameters of each scenario too, as the model it drives. A
# difference between the two shows as an observation far from its reference.

NAN = math.nan
INF = math.inf
MAX = sys.float_info.max

SCENARIOS = [
    # The gain k / T is 1, so a frame whose u is zero emits the state itself, negated. The steps
    # are 2^-30 (twice), 0.05, 0.5, 1, 5, 30, 37, 38 and 0.01 time constants of the frame before.
    (
        "derivative-decay",
        derivative(
            0.25,
            [
                (0.0, 1048576.0, 1048576.0, 72.5),
                (0.0009765625, 1048576.0, 1048576.0, 0.0),
                (0.001953125, 10.0, 10.0, 21.3),
                (0.501953125, 10.0, 10.0, 0.0),
                (5.501953125, 10.0, 10.0, -40.7),
                (15.501953125, 10.0, 10.0, 0.0),
                (65.501953125, 10.0, 10.0, 1e-3),
                (365.501953125, 10.0, 10.0, 0.0),
                (735.501953125, 10.0, 10.0, 55.9),
                (1115.501953125, 10.0, 10.0, 0.0),
                (1115.601953125, 10.0, 10.0, 0.0),
            ],
        ),
    ),
    # k and T move from frame to frame. T = 0 and T < 0 are floored to 1e-13 s: a step of a second
    # is then complete, and steps near the floor itself resolve the decay.
    (
        "derivative-floored-time-constant",
        derivative(
            0.0,
            [
                (0.0, 2.0, 0.0, 3.7),
                (1e-13, 2.0, 0.0, 9.1),
                (1.5e-13, 0.5, -4.0, -2.3),
                (4.5e-13, 0.5, 0.0, 6.6),
                (1.0, 3.0, 2.0, 12.9),
                (2.5, -1.7, 7.0, 0.3),
                (4.0, 1.3, 0.25, -8.8),
            ],
        ),
    ),
    # u - x overflows, in the output and in the step, while the state stays finite. Then an infinite
    # u: the state takes it, and is finite again only after a complete decay toward a finite one.
    (
        "derivative-overflow",
        derivative(
            0.0,
            [
                (0.0, 1.0, 1.0, 1.7e308),
                (0.5, 1.0, 1.0, -1.7e308),
                (1.0, 1.0, 1.0, 0.0),
                (1.25, 1.0, 1.0, MAX),
                (2.25, 1.0, 1.0, 0.0),
                (3.25, 1.0, 1.0, INF),
                (4.25, 1.0, 1.0, 5.5),
                (54.25, 1.0, 1.0, 0.25),
                (55.25, 1.0, 1.0, -INF),
                (56.25, 1.0, 1.0, 2.0),
                (57.25, 1.0, 1.0, 3.0),
            ],
        ),
    ),
    # The bands are 7 and 3 wide. Limited, then across the switch in one step, in both directions.
    (
        "limit-slew-rate-switch",
        limit_slew_rate(
            0.7,
            -0.3,
            10.0,
            [
                (0.0, 20.0),
                (1.0, 50.0),
                (3.0, 50.0),
                (40.5, 50.0),
                (47.25, 11.1),
                (60.0, 11.1),
                (190.0, 14.0),
                (195.0, 14.0),
                (195.0625, 90.0),
                (900.0, 90.0),
                (901.0, -90.0),
                (2000.0, -90.0),
            ],
        ),
    ),
    # Rates the state never reaches: the plain lag, from a step of 2^-24 s to one of 500 s.
    (
        "limit-slew-rate-lag",
        limit_slew_rate(
            1.0,
            -1.0,
            10.0,
            [
                (0.0, 0.0),
                (0.5, 6.4),
                (0.50000005960464477539, 6.4),
                (0.75, -3.3),
                (1.75, 5.7),
                (8.75, 1.9),
                (48.75, 1.9),
                (548.75, 1.9),
            ],
        ),
    ),
    # A distance that overflows, an infinite u, which moves the output at the finite rate, and a
    # NaN, which stays to the end.
    (
        "limit-slew-rate-extremes",
        limit_slew_rate(
            1e307,
            -2e307,
            1.0,
            [
                (0.0, 1.7e308),
                (1.0, -1.7e308),
                (3.0, -1.7e308),
                (17.0, INF),
                (19.0, -INF),
                (19.5, 0.0),
                (20.5, 0.0),
                (21.5, NAN),
                (22.5, 0.0),
                (23.5, 4.0),
                (500.0, 4.0),
            ],
        ),
    ),
    # Passed through, reinitialised at both rising `active`s, limited, across the switch, and
    # released at once.
    (
        "ramp-active",
        ramp(
            0.5,
            -0.25,
            2.0,
            [
                (0.0, 3.3, False),
                (1.0, 8.8, True),
                (2.0, 12.1, True),
                (4.0, 12.1, True),
                (10.0, -5.9, True),
                (30.0, -5.9, True),
                (81.0, -5.9, True),
                (82.0, 40.4, False),
                (83.0, 6.7, True),
                (84.0, 7.2, True),
                (85.5, 7.2, True),
            ],
        ),
    ),
    # The class's own time constant of a millisecond: every step past the switch is complete.
    (
        "ramp-default-time-constant",
        ramp(
            1.0,
            -1.0,
            0.001,
            [
                (0.0, 1.1, True),
                (1.0, 4.7, True),
                (3.0, 4.7, True),
                (4.6025, 4.7, True),
                (5.0, 4.7003, True),
                (5.0005, 4.7003, True),
                (6.0, 4.7, True),
                (7.0, NAN, True),
                (8.0, 2.0, True),
                (9.0, 2.0, False),
                (10.0, 2.5, True),
                (11.0, 2.5, True),
            ],
        ),
    ),
]

HEADER = """\
# Frames of the classes that hold an exponential decay in their state (issue #1213), driven through
# the engine and observed in every strict-bit cell. Times, inputs, cases and `reference` (the exact
# continuous-time answer, rounded once) come from derive_held_inputs.py beside this file, which
# shares no code with the engine or libm. `observed` is what the engine returned when the table was
# captured (README.md here says how and where); every strict-bit cell must return it bit for bit, a
# NaN as any NaN. The inputs of a row are separated by commas, in the class's connector order.
scenario\tcase\ttime\tinputs\treference\tobserved
"""


def main():
    out = [HEADER]
    for name, rows in SCENARIOS:
        for case, time, inputs, y in rows:
            answer = word(y)
            cells = [name, case, word(time), ",".join(map(word, inputs)), answer, answer]
            out.append("\t".join(cells) + "\n")
    print("".join(out), end="")


if __name__ == "__main__":
    main()
