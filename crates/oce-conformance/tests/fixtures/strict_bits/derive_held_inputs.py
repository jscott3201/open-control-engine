#!/usr/bin/env python3
"""Writes held_inputs.tsv: frames of the classes that hold an exponential decay in their state
(issues #1213 and #1214, decision D4 of docs/design/block-wise-hold.md), with the exact answer to
each.

    python3 -I crates/oce-conformance/tests/fixtures/strict_bits/derive_held_inputs.py

The answers come from the equations of the pinned sources, solved in continuous time with each
input held between frames: exact rational arithmetic, the exponential from Python's decimal module
at 90 digits. The state is carried from frame to frame unrounded, and only the output is rounded,
once. No code or formula is shared with the engine or with libm. The case of a row is what the exact
solution did over the interval that ends at the frame, so a label cannot claim what the row does
not do. `observed` is written equal to `reference`; README.md here says how a capture replaces it.

The two PID classes take their intervals from tools/pid-held-input-step/oracle.py, the reference of
docs/design/pid-held-input-step.md: exact rationals and decimal exponentials too, one regime of the
limiter after another. It locates an instant to 45 digits.
"""

import math
import struct
import sys
from decimal import Decimal, localcontext
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[5]
sys.path.insert(0, str(ROOT / "tools" / "pid-held-input-step"))

from oracle import Piecewise  # noqa: E402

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


def rounded(value, slack=None):
    """The double nearest `value`, which is exact or within `slack` of the exact answer, by default
    10^-DIGITS of itself. Stops where a rounding boundary lies that close, so both round alike."""
    if not finite(value):
        return value
    if abs(value) >= OVERFLOW:
        return math.inf if value > 0 else -math.inf
    d = value.numerator / value.denominator
    slack = abs(value) / 10 ** (DIGITS - 10) if slack is None else slack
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


def carried(state):
    """A state of the oracle as a fraction. What is below 10^-400, far under the smallest double, is
    dropped: a complete decay leaves a number whose denominator has millions of digits."""
    with localcontext() as ctx:
        ctx.prec = 1000
        return Fraction(state.quantize(Decimal(1).scaleb(-400)))


SWITCHES = ["", "one-switch", "two-switches", "three-switches", "four-switches"]


def controller(mode, frames, k=1.0, ti=0.5, td=0.1, ni=0.9, nd=10.0, y_min=0.0, y_max=1.0,
               xi_start=0.0, yd_start=0.0, r=1.0, direct=False, y_reset=None):
    """Rows of `PID`, and with a `y_reset` of `PIDWithReset`, whose frames carry a trigger too.

    The parameters default to the class's. `P = k*e`, `D = k*Nd*(e - x_D)` and
    `y = min(max(P + D + x_I, yMin), yMax)`, with `e = (u_s - u_m)/r`, negated if direct acting.
    """
    with_d = mode == "PID"
    k, nd, y_min, y_max = Fraction(k), Fraction(nd), Fraction(y_min), Fraction(y_max)
    x_i, x_d, held_e, before, held_trigger = Fraction(xi_start), Fraction(0), None, None, False
    for time, u_s, u_m, *trigger in frames:
        rising = bool(trigger) and trigger[0] and not held_trigger and before is not None
        numbers = math.isfinite(u_s) and math.isfinite(u_m)
        e = (Fraction(u_s) - Fraction(u_m)) / Fraction(r) if numbers else math.nan
        e = -e if direct else e
        if before is None:
            case = "start"
            x_d = e - Fraction(yd_start) / (k * nd) if with_d else x_d
        elif not finite(held_e, x_i):
            # The integral is a NaN at once, and the filter state too: it starts from the error.
            case, x_i, x_d = "nan", math.nan, math.nan if with_d else x_d
        else:
            solution = Piecewise(
                True, with_d, k, ti, td, ni, nd, y_min, y_max, held_e, x_i, x_d,
                Fraction(time - before),
            )
            x_i, state_d, events, regime, _ = solution.run()
            case = SWITCHES[events] or {1: "upper", 0: "between", -1: "lower"}[regime]
            x_i, x_d = carried(x_i), carried(state_d) if with_d else x_d
        y = math.nan
        if finite(e, x_d):
            terms = [k * e, k * nd * (e - x_d) if with_d else Fraction(0)]
            if rising:
                case, x_i = "reset", Fraction(y_reset) - sum(terms)
            if finite(x_i):
                terms.append(x_i)
                w = sum(terms)
                limited = min(max(w, y_min), y_max)
                # A limit is exact. Between them the error is that of the largest term.
                y = rounded(limited, max(map(abs, terms)) / 10**40 if limited == w else 0)
        yield case, time, (u_s, u_m, *map(float, trigger)), y
        held_e, before, held_trigger = e, time, bool(trigger) and trigger[0]


# ---- the scenarios -------------------------------------------------------------------------------
#
# strict_bits/held_inputs/scenarios.rs holds the parameters of each scenario too, as the model it
# drives. A difference between the two shows as an observation far from its reference.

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
    # The PID classes from here on (issue #1214). A named case is one of
    # tools/pid-held-input-step/fuzz.py, which docs/design/pid-held-input-step.md §11 item 8 asks
    # for. `xi_start` and `yd_start` give the first frame the two states of the case, whose interval
    # ends at the second. The error of that frame is chosen so that the output, `P + D + x_I`, lies
    # between the limits and shows both states.
    #
    # "PI, leave and cross" is the first interval and "PI, held at a limit" the fourth.
    (
        "pid-pi-limits",
        controller(
            "PI",
            [
                (0.0, -2.0, 0.0),
                (3.0, 0.1, 0.0),
                (3.7, 0.4, 0.3),
                (4.0, 2.0, 0.0),
                (64.0, 0.05, 0.0),
                (64.6, 0.3, 0.0),
                (66.0, 0.02, 0.0),
                (70.1, -1.3, 0.0),
                (70.3, -0.1, 0.0),
                (71.0, 0.6, 0.0),
                (1000.0, 0.02, 0.0),
            ],
            xi_start=5.0,
        ),
    ),
    # "zero error leave, h = 4.5e5": the steady excess is zero, and only the decay of the
    # derivative term takes the output off its limit.
    (
        "pid-zero-error-leave",
        controller(
            "PID",
            [(0.0, 0.0, 0.0), (4.5e5, 0.01, 0.0), (4.5e5 + 1.0, 0.0, 0.0)],
            xi_start=0.5, yd_start=1.0,
        ),
    ),
    # "ρ rounds to 1 with e = -1e-17, h = 60": the two time constants differ by a rounding.
    (
        "pid-ratio-rounds-to-one",
        controller(
            "PID",
            [(0.0, -1e-17, 0.0), (60.0, 0.01, 0.0), (61.0, 0.02, 0.0)],
            ti=1.7029928831400891, ni=0.5, td=17.02992883140089, nd=20.0, xi_start=0.5,
            yd_start=2.0,
        ),
    ),
    # "M2 ρ rounds to 1, h = 1e16", with the same time constants.
    (
        "pid-ratio-rounds-to-one-long-step",
        controller(
            "PID",
            [(0.0, -0.5, 0.0), (1e16, -0.48, 0.0), (1e16 + 4.0, -0.46, 0.0), (1e16 + 8.0, -0.44, 0.0)],
            ti=1.7029928831400891, ni=0.5, td=17.02992883140089, nd=20.0, xi_start=2.0,
        ),
    ),
    # "T/τ = 1 - 1e-9 with e = -1e-17, h = 60".
    (
        "pid-ratio-near-one",
        controller(
            "PID",
            [(0.0, -1e-17, 0.0), (60.0, 0.01, 0.0), (61.0, 0.0, 0.0)],
            td=0.45 * (1 + 1e-9) * 10, xi_start=0.5, yd_start=1.0,
        ),
    ),
    # "M2 exact resonance, h = 5e307, D0 < 0": the time constants are equal. No model time is that
    # large, so the interval starts at a negative one.
    (
        "pid-equal-time-constants",
        controller(
            "PID",
            [(-2.5e307, -0.5, 0.0), (2.5e307, 0.1, 0.0)],
            ti=0.1, ni=1.0, td=0.1, nd=1.0, xi_start=2.0, yd_start=-0.1,
        ),
    ),
    # "M1 quasi-steady leave, h = 2500": Ti*Ni is 1e-12 s beside a filter of 1000 s.
    (
        "pid-quasi-steady",
        controller(
            "PID",
            [(0.0, 0.001, 0.0), (2500.0, 0.05, 0.0), (6000.0, 0.03, 0.0)],
            ti=1.0, ni=1e-12, td=1e4, nd=10.0, yd_start=10.01,
        ),
    ),
    # "M4 w - L overflows": the distance from the limit is above the largest double.
    (
        "pid-scaled-amplitudes",
        controller(
            "PID",
            [(0.0, 0.5, 0.0), (0.3, -1.5e307, 0.0), (0.6, -2.2e307, 0.0), (100.0, -1.97e307, 0.0)],
            y_min=-1.7e308, y_max=-1.6e308, xi_start=1.5e308,
        ),
    ),
    # One interval from the lower limit through it, across the upper one and back between them.
    (
        "pid-four-switches",
        controller(
            "PID",
            [(0.0, 1.0, 0.0), (64.0, 0.88, 0.0), (65.0, 0.83, 0.0), (90.0, 0.75, 0.0)],
            ti=20.0, ni=1.0, td=10.0, nd=10.0, xi_start=-2.8, yd_start=3.0,
        ),
    ),
    # Every parameter away from its default, resets between the limits and at one, and a NaN, which
    # no reset takes out of the filter state.
    (
        "pid-with-reset",
        controller(
            "PID",
            [
                (0.0, 1.0, 4.0, False),
                (1.0, 1.5, 4.5, False),
                (3.0, 2.0, 3.0, True),
                (4.5, 2.0, 2.4, True),
                (6.0, 9.0, 2.0, False),
                (20.0, 2.5, 3.5, True),
                (21.0, 2.5, 8.5, True),
                (22.0, NAN, 0.0, False),
                (23.0, 1.0, 2.0, False),
                (24.0, 1.0, 2.0, True),
            ],
            k=0.37, ti=3.0, td=1.3, ni=0.8, nd=4.0, y_min=-2.0, y_max=5.0, xi_start=0.4,
            yd_start=0.3, r=2.0, direct=True, y_reset=1.1,
        ),
    ),
    # Without a derivative term a reset does clear it.
    (
        "pid-with-reset-pi",
        controller(
            "PI",
            [
                (0.0, 0.3, 0.0, True),
                (1.0, 0.2, 0.0, True),
                (2.0, NAN, 0.0, False),
                (3.0, 0.1, 0.0, False),
                (4.0, 0.1, 0.0, True),
                (5.0, -0.3, 0.0, True),
                (5.5, 0.1, 0.0, True),
            ],
            y_reset=0.6,
        ),
    ),
]

HEADER = """\
# Frames of the classes that hold an exponential decay in their state (issues #1213 and #1214), driven
# through the engine and observed in every strict-bit cell. Times, inputs, cases and `reference` (the
# exact continuous-time answer, rounded once) come from derive_held_inputs.py beside this file, which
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
