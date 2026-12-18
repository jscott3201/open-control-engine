"""Stratified comparison of ``listing.py`` with ``oracle.py``, with fixed seeds.

    python3 tools/pid-held-input-step/fuzz.py [--cases N] [--seed S] [--jobs J] [--fixtures FILE]

For every case it compares the integrator and filter states with the oracle, runs the
listing a second time with every maths-library result moved by one unit in the last
place, and checks the two identities: a zero step returns the states it was given, and
one step agrees with the same step taken in two parts. The named regression cases run
first. The exit status is 0 only when nothing failed.

The error of an integrator state is measured against the size of the block's own terms
for the step: the largest of the start and end states, the proportional and derivative
terms, the two limits, and the smaller of the excess the integrator settles to and the
ramp over the step. No constant is added to that scale.

A switch count that differs from the oracle's is reported, and reported again as "at a
tie" when the exact output starts or ends within 1e-12 of that scale of a limit, or the
two limits are that close to each other: there the count is a convention, not a decision.

Standard library only.
"""

import argparse
import json
import math
import random
import sys
import time
from decimal import Context, Decimal, localcontext
from multiprocessing import Pool

import listing
from oracle import Piecewise

FMAX = sys.float_info.max
MINP = 1e-13
TOL = 1e-11
TOL_FILTER = 1e-13
TIE = Decimal("1e-12")
SUBNORMAL_STEP = Decimal(2) ** -1074
GATE = Decimal(2) ** 1024 - Decimal(2) ** 970  # where a product rounds to an infinity
WIDE = Context(prec=60, Emax=999999999999999999, Emin=-999999999999999999, traps=[])
DEFAULTS = [1.0, 0.5, 0.9, 0.1, 10.0]  # k, Ti, Ni, Td, Nd of the class


def lu(rng, lo, hi):
    """Log-uniform draw."""
    return 10.0 ** rng.uniform(math.log10(lo), math.log10(hi))


def ordinary(rng):
    k = lu(rng, 0.01, 100)
    ti = lu(rng, 0.01, 1000)
    ni = lu(rng, 0.1, 10)
    tau = ti * ni * lu(rng, 1e-6, 1e6)
    nd = lu(rng, 1, 100)
    return [k, ti, ni, tau * nd, nd]


def err_draw(rng):
    u = rng.random()
    if u < 0.3:
        return 0.0
    if u < 0.4:
        return rng.choice([-1, 1]) * rng.uniform(5e-324, 2.2e-308)
    if u < 0.55:
        return rng.choice([-1, 1]) * lu(rng, 2.3e-308, 1e-10)
    return rng.uniform(-3, 3)


def states(rng, prm, e, lims, pid):
    """An integrator and a filter state that put the unlimited output above, below, on or between the limits."""
    k, _, _, _, nd = prm
    y_min, y_max = lims
    width = max(1.0, y_max - y_min)
    x_d = e + rng.uniform(-3, 3) * (width / max(1e-300, k * nd)) * rng.choice([0, 0.1, 1, 1]) if pid else 0.0
    p = k * e
    d0 = k * nd * (e - x_d) if pid else 0.0
    mode = rng.random()
    if mode < 0.35:
        target = y_max + rng.uniform(0, 2) * width
    elif mode < 0.7:
        target = y_min - rng.uniform(0, 2) * width
    elif mode < 0.8:
        target = rng.choice([y_min, y_max])
    else:
        target = rng.uniform(y_min, y_max)
    x_i = target - p - d0
    if not math.isfinite(x_i):
        x_i = rng.uniform(-1, 1)
    if not math.isfinite(x_d):
        x_d = e
    return x_i, x_d


def case(prm, lims, e, x_i, x_d, h, pid=True):
    return dict(prm=list(prm), lims=tuple(lims), e=e, x_i=x_i, x_d=x_d, h=h, pid=pid)


def generic(rng, prm, h=None, e=None, lims=None, pid=True):
    if e is None:
        e = err_draw(rng)
    if lims is None:
        lims = (0.0, 1.0)
    x_i, x_d = states(rng, prm, e, lims, pid)
    if h is None:
        h = lu(rng, 1e-3, 1e4)
    return case(prm, lims, e, x_i, x_d, h, pid)


def s_round1(rng):
    pid = rng.random() < 0.75
    prm = ordinary(rng)
    e = err_draw(rng)
    lims = (0.0, 1.0) if rng.random() < 0.9 else ((0.5, 0.5) if rng.random() < 0.5 else (-1.0, 2.0))
    x_i, x_d = states(rng, prm, e, lims, pid)
    return case(prm, lims, e, x_i, x_d, prm[1] * prm[2] * lu(rng, 1e-2, 1e6), pid)


def s_logu(rng):
    prm = [lu(rng, MINP, 1e307) if rng.random() < 0.7 else lu(rng, 0.01, 100) for _ in range(5)]
    lims = rng.choice([(0.0, 1.0), (-lu(rng, 1e-3, 1e200), lu(rng, 1e-3, 1e200))])
    return generic(rng, prm, h=lu(rng, 5e-324, FMAX / 2), lims=lims)


def s_ti_ni_over(rng):
    ti = lu(rng, 1e160, FMAX)
    ni = max(lu(rng, FMAX / ti * 1.01, max(FMAX / ti * 1e3, 1e-12)), MINP)
    return generic(rng, [lu(rng, 1e-3, 1e3), ti, ni, lu(rng, 1e-3, 1e3), lu(rng, 1, 100)], h=lu(rng, 1e-3, 1e300))


def s_tau_sub(rng):
    td = lu(rng, MINP, 1e-5)
    nd = min(td / lu(rng, 4.95e-322, 2.2e-308), FMAX)
    return generic(rng, [lu(rng, 1e-3, 1e3), lu(rng, 1e-3, 1e3), lu(rng, 0.1, 10), td, nd], h=lu(rng, 1e-323, 1e3))


def s_tau_over(rng):
    nd = lu(rng, MINP, 1e-3)
    td = lu(rng, FMAX * nd * 1.01, FMAX) if FMAX * nd * 1.01 < FMAX else FMAX
    return generic(rng, [lu(rng, 1e-3, 1e3), lu(rng, 1e-3, 1e3), lu(rng, 0.1, 10), td, nd], h=lu(rng, 1e-3, 1e300))


def s_rho_over(rng):
    prm = [lu(rng, 1e-3, 1e3), lu(rng, 1e100, 1e250), lu(rng, 1, 1e10), lu(rng, MINP, 1), lu(rng, 1e100, 1e250)]
    return generic(rng, prm, h=lu(rng, 1e-3, 1e307))


def s_rho_under(rng):
    prm = [lu(rng, 1e-3, 1e3), lu(rng, MINP, 1e-5), lu(rng, MINP, 1e-5), lu(rng, 1e250, FMAX), lu(rng, MINP, 1e-5)]
    return generic(rng, prm, h=lu(rng, 1e-30, 1e307))


def s_rho_one(rng):
    ti = lu(rng, 0.01, 100)
    ni = rng.choice([0.5, 1.0, 2.0, 0.25])
    nd = rng.choice([1.0, 2.0, 4.0, 20.0, 10.0])
    td = ti * ni * nd
    if rng.random() < 0.6:
        td = math.nextafter(td, rng.choice([0.0, math.inf]))
    t_i = ti * ni
    h = rng.choice([t_i * lu(rng, 1e-2, 1e3), t_i * lu(rng, 1e14, 1e18), lu(rng, 1e290, FMAX / 2), FMAX / 2])
    return generic(rng, [lu(rng, 0.1, 10), ti, ni, td, nd], h=h)


def s_ab_extreme(rng):
    k, ti, ni, td, nd = ordinary(rng)
    which = rng.choice(["a0", "asub", "ahuge", "ainf", "b0", "bsub", "bhuge", "binf", "abinf"])
    if which in ("a0", "asub"):
        ti = lu(rng, 1e200, FMAX)
        ni = lu(rng, 1e100, 1e150)
        h = lu(rng, 5e-324, 1e-300)
    elif which == "ahuge":
        ti = lu(rng, MINP, 1e-6)
        ni = lu(rng, MINP, 1e-6)
        h = lu(rng, 1e250, FMAX / 2)
    elif which == "ainf":
        ti = lu(rng, MINP, 1e-8)
        ni = lu(rng, MINP, 1e-8)
        h = lu(rng, 1e295, FMAX / 2)
    elif which in ("b0", "bsub"):
        td = lu(rng, 1e200, FMAX)
        nd = lu(rng, MINP, 1e-100)
        h = lu(rng, 5e-324, 1e-280)
    elif which == "bhuge":
        td = lu(rng, MINP, 1e-6)
        nd = lu(rng, 1e3, 1e10)
        h = lu(rng, 1e250, FMAX / 2)
    elif which == "binf":
        td = lu(rng, MINP, 1e-8)
        nd = lu(rng, 1e8, 1e20)
        h = lu(rng, 1e295, FMAX / 2)
    else:
        ti = lu(rng, MINP, 1e-8)
        ni = lu(rng, MINP, 1e-8)
        td = lu(rng, MINP, 1e-8)
        nd = lu(rng, 1e8, 1e20)
        h = lu(rng, 1e295, FMAX / 2)
    return generic(rng, [k, max(ti, MINP), max(ni, MINP), max(td, MINP), max(nd, MINP)], h=h)


def s_near_res(rng):
    k = lu(rng, 0.01, 100)
    ti = lu(rng, 0.01, 100)
    ni = lu(rng, 0.1, 10)
    nd = lu(rng, 1, 100)
    if rng.random() < 0.25:
        ni = 1.0
        nd = 1.0
        td = ti
    else:
        td = ti * ni * (1 + lu(rng, 1e-16, 1e-1) * rng.choice([-1, 1])) * nd
    t_i = ti * ni
    h = t_i * lu(rng, 1e-2, 1e6) if rng.random() < 0.8 else lu(rng, 1e290, FMAX / 2)
    return generic(rng, [k, ti, ni, td, nd], h=h)


def s_res_hmax(rng):
    ti = rng.choice([0.1, 0.5, 1.0, 2.0 ** -20, 1e-6])
    nd = rng.choice([1.0, 2.0, 4.0])
    h = rng.choice([FMAX / 2, lu(rng, 1e300, FMAX / 2), lu(rng, 1e20, 1e300)])
    return generic(rng, [lu(rng, 0.1, 10), ti, 1.0, ti * nd, nd], h=h)


def s_e_extreme(rng):
    big = lu(rng, 1e100, 1e290) * rng.choice([-1, 1])
    e = rng.choice([0.0, -0.0, 5e-324, -5e-324, rng.uniform(-1, 1) * 1e-310, big])
    return generic(rng, ordinary(rng), e=e)


def s_on_limit(rng):
    prm = ordinary(rng)
    e = err_draw(rng)
    k, ti, ni, _, nd = prm
    pid = rng.random() < 0.8
    x_d = e + rng.uniform(-3, 3) / (k * nd) if pid else 0.0
    p = listing.q([1.0, k, e])
    d0 = listing.q([1.0, k, nd, e - x_d]) if pid else 0.0
    lim = rng.choice([0.0, 1.0])
    x_i = lim - p - d0
    for _ in range(4):
        w = (p + d0) + x_i
        if w == lim:
            break
        x_i = x_i + (lim - w)
    return case(prm, (0.0, 1.0), e, x_i, x_d, ti * ni * lu(rng, 1e-3, 1e4), pid)


def s_equal_lims(rng):
    c = s_round1(rng)
    lim = rng.uniform(-1, 1)
    c["lims"] = (lim, lim)
    return c


def s_sub_instant(rng):
    if rng.random() < 0.5:
        prm = [lu(rng, 1e-3, 1e3), lu(rng, 1e-3, 1e3), lu(rng, 0.1, 10), MINP, lu(rng, 1e290, FMAX)]
        return generic(rng, prm, h=lu(rng, 1e-323, 1e-300))
    prm = ordinary(rng)
    k, ti, _, _, _ = prm
    e = rng.choice([-1, 1]) * rng.uniform(0.1, 2)
    lim = 1.0 if e > 0 else 0.0
    t = 10 ** rng.uniform(-323, -308)
    x_i = (lim - (k * e / ti) * t) - k * e
    return case(prm, (0.0, 1.0), e, x_i, 0.0, lu(rng, 1e-320, 1e-300), pid=False)


def s_edge_instant(rng):
    prm = ordinary(rng)
    k, ti, ni, _, nd = prm
    pid = rng.random() < 0.5
    e = rng.choice([-1, 1]) * rng.uniform(0.1, 2)
    r = k * e / ti
    h = ti * ni * lu(rng, 1e-2, 1e3)
    x_d = e if not pid else e + rng.uniform(-1, 1) * 0.01 / (k * nd)
    d0 = k * nd * (e - x_d) if pid else 0.0
    lim = 1.0 if e > 0 else 0.0
    if rng.random() < 0.5:
        t = h * 10 ** rng.uniform(-17, -12)
    else:
        t = h * (1 - 10 ** rng.uniform(-16, -12))
    x_i = (lim - r * t) - k * e - d0
    return case(prm, (0.0, 1.0), e, x_i, x_d, h, pid)


def s_h_bound(rng):
    prm = ordinary(rng) if rng.random() < 0.5 else [lu(rng, MINP, 1e10) for _ in range(5)]
    h = FMAX / 2 if rng.random() < 0.3 else lu(rng, FMAX / 200, FMAX / 2)
    return generic(rng, prm, h=h)


def s_quasi(rng):
    k = lu(rng, 0.1, 10)
    ti = lu(rng, 0.1, 10)
    nd = lu(rng, 1, 100)
    tau = lu(rng, 1e1, 1e5)
    ni = max(MINP, tau * 10 ** rng.uniform(-17, -13) / ti)
    e = rng.choice([-1, 1]) * lu(rng, 1e-4, 1e-1)
    x_d = e - math.copysign(lu(rng, 1, 10), e)
    d0 = k * nd * (e - x_d)
    lim = 1.0 if e > 0 else 0.0
    x_i = (lim - k * e - d0) + math.copysign(rng.uniform(0, 2), e)
    return case([k, ti, ni, tau * nd, nd], (0.0, 1.0), e, x_i, x_d, tau * lu(rng, 0.5, 20))


def s_quasi_wide(rng):
    c = s_quasi(rng)
    k, ti, ni, td, nd = c["prm"]
    tau = td / nd
    if rng.random() < 0.5:
        ni = max(MINP, tau * 10 ** rng.uniform(-13, -2) / ti)
    else:
        ti = lu(rng, MINP, 1e-6)
        ni = lu(rng, MINP, 1e-6)
        td = lu(rng, 1e100, 1e300)
        nd = lu(rng, 1e-10, 1.0)
        tau = td / nd
        c["h"] = tau * lu(rng, 0.5, 20) if tau * 20 < FMAX / 2 else FMAX / 2
    c["prm"] = [k, ti, ni, td, nd]
    return c


def s_overflow_diff(rng):
    k, ti, ni, td, nd = ordinary(rng)
    u = rng.random()
    if u < 0.35:
        upper = -lu(rng, 1e307, 1.7e308)
        lower = upper - lu(rng, 1e300, 1e307)
        e = rng.uniform(-1, 1)
        h = ti * ni * lu(rng, 0.01, 10)
        return case([k, ti, ni, td, nd], (lower, upper), e, lu(rng, 1e307, 1.7e308), e, h, rng.random() < 0.5)
    if u < 0.7:
        k = lu(rng, MINP, 1e-10)
        nd = lu(rng, MINP, 1e-2)
        e = lu(rng, 1e307, 1.7e308)
        x_d = -lu(rng, 1e307, 1.7e308)
        x_i = -(k * e + k * nd * (e / 2 - x_d / 2) * 2) + rng.uniform(-2, 2) * 1e290
        return case([k, ti, ni, td, nd], (0.0, 1.0), e, x_i, x_d, ti * ni * lu(rng, 0.01, 10))
    big = lu(rng, 1e280, 1.7e308)
    e = rng.choice([big / k if big / k < FMAX else 1.0, rng.uniform(-3, 3)])
    c = generic(rng, [k, ti, ni, td, nd], e=e)
    if rng.random() < 0.5:
        c["x_i"] = rng.choice([-1, 1]) * lu(rng, 1e280, 1.7e308)
    c["lims"] = rng.choice([(0.0, 1.0), (-lu(rng, 1e280, 1.7e308), lu(rng, 1e280, 1.7e308))])
    return c


def s_huge_with_gains(rng):
    """Limits or a state beyond 2^900 beside tiny errors and extreme gains: the prescale with small factors."""
    prm = [lu(rng, MINP, 1e307) if rng.random() < 0.6 else lu(rng, 0.01, 100) for _ in range(5)]
    k, ti, ni, _, nd = prm
    top = lu(rng, 1e272, 1.7e308)
    lims = rng.choice([(0.0, top), (-top, top), (-top, 0.0), (0.0, 1.0)])
    target = lu(rng, 1e250, 1e306)
    e = rng.choice([-1, 1]) * rng.choice([target / k / ni, target / k, 5e-324, lu(rng, 1e-320, 1e-300)])
    if not math.isfinite(e):
        e = 1.0
    pid = rng.random() < 0.6
    x_d = e * rng.choice([1.0, 0.5, 2.0, -1.0]) if pid else 0.0
    x_i = rng.choice([-1, 1]) * rng.choice([top, lu(rng, 1e272, 1.7e308), rng.uniform(0, 1)])
    h = rng.choice([ti * ni * lu(rng, 1e-3, 1e3) if ti * ni < 1e300 else 1.0, lu(rng, 1e-3, 1e300)])
    return case(prm, lims, e, x_i, x_d, h, pid)


def s_term_range(rng):
    """The block's own proportional or derivative term near and beyond the largest double."""
    k, ti, ni, td, nd = ordinary(rng)
    k = lu(rng, 1e30, 1e300)
    e = rng.choice([-1, 1]) * 10.0 ** min(rng.uniform(280, 320) - math.log10(k), 308.0)
    pid = rng.random() < 0.6
    if pid and rng.random() < 0.5:
        nd = lu(rng, 1, 1e30)
    x_d = e * rng.choice([1.0, 1.0, 0.5, -1.0]) if pid else 0.0
    x_i = rng.choice([-1, 1]) * rng.choice([lu(rng, 1e290, 1.7e308), rng.uniform(0, 1)])
    return case([k, ti, ni, td, nd], (0.0, 1.0), e, x_i, x_d, ti * ni * lu(rng, 1e-2, 1e2), pid)


STRATA = [
    ("round-1 distribution", s_round1),
    ("log-uniform parameters", s_logu),
    ("Ti·Ni overflows", s_ti_ni_over),
    ("Td/Nd subnormal", s_tau_sub),
    ("Td/Nd overflows", s_tau_over),
    ("ρ overflows", s_rho_over),
    ("ρ underflows", s_rho_under),
    ("ρ rounds to exactly 1", s_rho_one),
    ("a, b at 0, subnormal, huge, infinite", s_ab_extreme),
    ("near resonance down to 1e-16, and exact", s_near_res),
    ("exact resonance with huge h", s_res_hmax),
    ("e zero, subnormal, huge", s_e_extreme),
    ("start on a limit", s_on_limit),
    ("equal limits", s_equal_lims),
    ("subnormal switch instants", s_sub_instant),
    ("instants within a few ulp of 0 and h", s_edge_instant),
    ("h at the driver's bound", s_h_bound),
    ("quasi-steady, T/τ 1e-17 to 1e-13", s_quasi),
    ("quasi-steady, T/τ wider", s_quasi_wide),
    ("overflowing differences", s_overflow_diff),
    ("amplitudes beyond 2^900 with extreme gains", s_huge_with_gains),
    ("own terms near and beyond the double range", s_term_range),
]

NAMED = [
    ("M1 quasi-steady leave, h = 2500", case([1.0, 1.0, 1e-12, 1e4, 10.0], (0.0, 1.0), 0.001, 0.0, -1.0, 2500.0)),
    ("M1 quasi-steady leave, h = 3000", case([1.0, 1.0, 1e-12, 1e4, 10.0], (0.0, 1.0), 0.001, 0.0, -1.0, 3000.0)),
    ("M2 ρ rounds to 1, h = 1e16",
     case([1.0, 1.7029928831400891, 0.5, 17.02992883140089, 20.0], (0.0, 1.0), -0.5, 2.0, -0.5, 1e16)),
    ("M2 exact resonance, h = 5e307, D0 < 0", case([1.0, 0.1, 1.0, 0.1, 1.0], (0.0, 1.0), -0.5, 2.0, -0.4, 5e307)),
    ("M2 exact resonance, h = 5e307, D0 = 0", case([1.0, 0.1, 1.0, 0.1, 1.0], (0.0, 1.0), -0.5, 2.0, -0.5, 5e307)),
    ("M2 exact resonance, h = 5e307, D0 > 0", case([1.0, 0.1, 1.0, 0.1, 1.0], (0.0, 1.0), -0.5, 2.0, -0.6, 5e307)),
    ("round-4 fuzz, a and b extreme",
     case([55.185503560584785, 2.2015996283799314e-10, 1.595084712614877e-12, 490603.00249176926,
           29.216699996522603], (0.0, 1.0), -4.519887554926859e-306, -0.15150964113466175,
          0.0002610371090084453, 1.6102317089596023e287)),
    ("zero error leave, h = 0.25", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 0.25)),
    ("zero error leave, h = 5", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 5.0)),
    ("zero error leave, h = 20", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 20.0)),
    ("zero error leave, h = 60", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 60.0)),
    ("zero error leave, h = 900", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 900.0)),
    ("zero error leave, h = 1e5", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 1e5)),
    ("zero error leave, h = 4.5e5", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, -0.1, 4.5e5)),
    ("zero error leave, mirrored, h = 900", case(DEFAULTS, (0.0, 1.0), 0.0, 0.5, 0.1, 900.0)),
    ("e = 5e-324, h = 900", case(DEFAULTS, (0.0, 1.0), 5e-324, 0.5, -0.1, 900.0)),
    ("e = -5e-324, h = 900", case(DEFAULTS, (0.0, 1.0), -5e-324, 0.5, -0.1, 900.0)),
    ("e = 1e-17, h = 60", case(DEFAULTS, (0.0, 1.0), 1e-17, 0.5, -0.1, 60.0)),
    ("e = -1e-17, h = 60", case(DEFAULTS, (0.0, 1.0), -1e-17, 0.5, -0.1, 60.0)),
    ("Ti = 1e308, Ni = 10", case([1.0, 1e308, 10.0, 0.1, 10.0], (0.0, 1.0), 1.0, 2.0, 0.9, 1.0)),
    ("Ti = Ni = 1e-13, Td = 1e300", case([1.0, 1e-13, 1e-13, 1e300, 10.0], (0.0, 1.0), 1.0, 2.0, 0.9, 1.0)),
    ("defaults, h = 1e307", case(DEFAULTS, (0.0, 1.0), 1.0, 2.0, 0.9, 1e307)),
    ("defaults, h at the driver's bound", case(DEFAULTS, (0.0, 1.0), -0.03, 2.0, 0.0, FMAX / 2)),
    ("Td = 1e-13, Nd = MAX, subnormal instant",
     case([1.0, 0.5, 0.9, 1e-13, FMAX], (0.0, 1.0), 0.5, 0.2, 0.5 - 1e-300, 1e-300)),
    ("M4 e − x_D overflows", case([1e-13, 0.5, 0.9, 0.1, 1e-13], (0.0, 1.0), 1.5e308, 0.3, -1.5e308, 1.0)),
    ("M4 w − L overflows", case(DEFAULTS, (-1.7e308, -1.6e308), 0.5, 1.5e308, 0.5, 0.3)),
    ("proportional term beyond the double range",
     case([1e300, 1.0, 1.0, 0.1, 10.0], (0.0, 1.0), 1e10, -1e308, 0.0, 0.5, pid=False)),
    ("derivative term beyond the double range",
     case([1e200, 1.0, 1.0, 0.1, 1e100], (0.0, 1.0), 1e10, 0.0, 0.0, 0.5)),
    ("proportional term just inside the double range",
     case([1e300, 1.0, 1.0, 0.1, 10.0], (0.0, 1.0), 1e8, -1e308, 0.0, 0.5, pid=False)),
    ("tiny error beside a huge limit and huge gains",
     case([1e300, 1.0, 1e300, 0.1, 10.0], (0.0, 1e300), 1e-300, 2e300, 0.0, 1e305, pid=False)),
    ("PI, leave and cross", case(DEFAULTS, (0.0, 1.0), -2.0, 5.0, 0.0, 3.0, pid=False)),
    ("PI, held at a limit", case(DEFAULTS, (0.0, 1.0), 2.0, 0.0, 0.0, 60.0, pid=False)),
    # near T = τ and a tiny error at once
    ("ρ rounds to 1 with e = -1e-17, h = 60",
     case([1.0, 1.7029928831400891, 0.5, 17.02992883140089, 20.0], (0.0, 1.0), -1e-17, 0.5, -0.1, 60.0)),
    ("T/τ = 1 − 1e-9 with e = -1e-17, h = 60",
     case([1.0, 0.5, 0.9, 0.45 * (1 + 1e-9) * 10, 10.0], (0.0, 1.0), -1e-17, 0.5, -0.1, 60.0)),
    # the exact equalities of the listing's thresholds; the last two depend on the maths library
    ("equality: a = 1 in G2", case([1.0, 0.5, 2.0, 0.1, 10.0], (0.0, 1.0), 0.5, 2.0, 0.0, 1.0, pid=False)),
    ("equality: a = 1 in L2", case([1.0, 0.5, 2.0, 0.1, 10.0], (0.0, 1.0), -0.5, 3.0, 0.0, 1.0, pid=False)),
    ("equality: z = 1 in H5", case([1.0, 0.5, 2.0, 2.0, 1.0], (0.0, 1.0), 0.5, 2.0, 0.25, 2.0)),
    ("equality: t_σ = h in I11", case(DEFAULTS, (0.0, 1.0), 0.1, 0.2, -0.4, 0.07824046010856292)),
    ("equality: u₀ = 0 in V2",
     case([0.47675293384462003, 4.659538340155825, 2.738401853239488e-10, 2269996.3422430907,
           60.70759787691989], (0.0, 1.0), -0.006516946711706278, 95.44384099144418, 3.3593131127514706,
          68766.10804517295)),
]


def run_listing(c, h=None, x_i=None, x_d=None):
    k, ti, ni, td, nd = c["prm"]
    return listing.pid_step(
        True, c["pid"], k, ti, td, ni, nd, c["lims"][0], c["lims"][1], c["e"],
        c["x_i"] if x_i is None else x_i, c["x_d"] if x_d is None else x_d, c["h"] if h is None else h)


def same_bits(a, b):
    return listing.to_bits(a) == listing.to_bits(b)


def judge(x, exact, scale):
    """Classify one integrator state against the exact one."""
    top = Decimal(FMAX)
    if abs(exact) > top:
        ok = abs(x) == math.inf and (x > 0) == (exact > 0)
        if not ok and abs(exact) < top * Decimal("1.0000000001") and math.isfinite(x):
            ok = True
        return ("unrepresentable" if ok else "FAIL unrepresentable"), None
    if x != x:
        return "FAIL NaN", None
    if abs(x) == math.inf:
        if abs(exact) > top * Decimal("0.9999999999"):
            return "unrepresentable", None
        return "FAIL non-finite", None
    diff = abs(Decimal(x) - exact)
    err = float(diff / scale) if scale != 0 else float(diff)
    return ("ok" if err <= TOL else "FAIL error"), err


def evaluate(c, seed):
    """One case: the comparison, the perturbed run and the two identities."""
    k, ti, ni, td, nd = c["prm"]
    y_min, y_max = c["lims"]
    rec = dict(case=c, fails=[])
    listing.PERTURB = None
    for key in listing.CALLS:
        listing.CALLS[key] = 0
    x_i, x_d = run_listing(c)
    rec["calls"] = listing.CALLS["exp"] + listing.CALLS["expm1"] + listing.CALLS["log"]
    rec["xprods"] = listing.CALLS["xprod"]
    switches = listing.TRACE["switches"]
    regime = listing.TRACE["regime"]
    rec.update(x_i=x_i, switches=switches, scaled=listing.TRACE["rule"] == "scaled")
    # the zero step
    z_i, z_d = run_listing(c, h=0.0)
    if not (same_bits(z_i, c["x_i"]) and same_bits(z_d, c["x_d"])):
        rec["fails"].append("zero step")
    orc = Piecewise(True, c["pid"], k, ti, td, ni, nd, y_min, y_max, c["e"], c["x_i"], c["x_d"], c["h"])
    with localcontext(WIDE) as ctx:
        def dec(fr):
            return ctx.divide(Decimal(fr.numerator), Decimal(fr.denominator))

        p_exact = dec(orc.p)
        d_exact = dec(orc.d0)
        term = max(abs(p_exact), abs(d_exact))
        if term > GATE * Decimal("0.999999999999"):
            rec["status"] = "term beyond range"
            if x_i == x_i and term > GATE * Decimal("1.000000000001"):
                rec["fails"].append("term beyond range, but a number came back")
            return rec
        ox, od, o_events, o_regime, margin = orc.run()
        rec["exact"] = float(ox) if abs(ox) <= Decimal(FMAX) else math.copysign(math.inf, ox)
        rec["exact_i"] = "%.40e" % ctx.plus(ox)
        rec["exact_d"] = "%.40e" % ctx.plus(od) if c["pid"] else None
        if c["pid"]:
            dscale = max(abs(dec(orc.x_d0)), abs(dec(orc.e)), abs(od))
            if x_d != x_d or abs(x_d) == math.inf:
                rec["err_d"] = math.inf
            else:
                dd = abs(Decimal(x_d) - od)
                rec["err_d"] = float(dd / dscale) if dscale != 0 else float(dd)
                # a subnormal state cannot be closer to the exact one than its own spacing
                if dd <= SUBNORMAL_STEP:
                    rec["err_d"] = 0.0
            if rec["err_d"] > TOL_FILTER:
                rec["fails"].append("filter state")
        scale = max(abs(dec(orc.x_i0)), abs(ox), abs(p_exact), abs(d_exact), abs(dec(orc.y_min)),
                    abs(dec(orc.y_max)), min(abs(dec(orc.c)), abs(dec(orc.r * orc.h))))
        status, err = judge(x_i, ox, scale)
        rec["status"] = status
        if status.startswith("FAIL"):
            rec["fails"].append(status)
        if err is not None:
            rec["err"] = err
            tie = scale != 0 and margin is not None and margin <= scale * TIE
            w_start = p_exact + d_exact + dec(orc.x_i0)
            start = min(abs(w_start - dec(orc.y_min)), abs(w_start - dec(orc.y_max)))
            start_tie = scale != 0 and start <= scale * TIE
            gap_tie = dec(orc.y_max) - dec(orc.y_min) <= scale * TIE
            rec["d_switch"] = switches != o_events
            rec["d_switch_fewer"] = switches < o_events
            rec["d_switch_tie"] = switches != o_events and (tie or start_tie or gap_tie)
            rec["d_regime"] = (o_regime is not None and regime is not None and int(regime) != o_regime and not tie)
        # every maths result moved by one unit in the last place, at random
        prng = random.Random(seed)

        def nudge(v):
            u = prng.random()
            if u < 1 / 3:
                return math.nextafter(v, math.inf)
            if u < 2 / 3:
                return math.nextafter(v, -math.inf)
            return v

        listing.PERTURB = nudge
        p_i, _ = run_listing(c)
        listing.PERTURB = None
        p_status, p_err = judge(p_i, ox, scale)
        if p_status.startswith("FAIL"):
            rec["fails"].append("perturbed: " + p_status)
        if p_err is not None:
            rec["p_err"] = p_err
        rec["p_switch"] = listing.TRACE["switches"] != switches
        # one step against the same step in two parts
        if status == "ok":
            u = prng.random()
            if u < 0.2:
                frac = 10 ** prng.uniform(-16, -1)
            elif u < 0.4:
                frac = 1 - 10 ** prng.uniform(-16, -1)
            else:
                frac = prng.random()
            h1 = c["h"] * frac
            h2 = c["h"] - h1
            if h1 > 0.0 and h2 > 0.0:
                m_i, m_d = run_listing(c, h=h1)
                if math.isfinite(m_i):
                    s_i, s_d = run_listing(c, h=h2, x_i=m_i, x_d=m_d)
                    # the derivative term is k·Nd·(e − x_D): a stored x_D rounded in its last place moves it by this
                    cond = Decimal(k) * Decimal(nd) * max(abs(Decimal(c["e"])), abs(Decimal(c["x_d"])),
                                                         abs(Decimal(m_d))) * Decimal(2) ** -52
                    cond = cond if c["pid"] else Decimal(0)
                    if not math.isfinite(s_i):
                        rec["fails"].append("split: non-finite")
                    else:
                        diff = abs(Decimal(s_i) - Decimal(x_i))
                        rec["split"] = float(diff / scale) if scale != 0 else float(diff)
                        bound = scale * Decimal(TOL) + cond * 8
                        if diff > bound:
                            rec["fails"].append("split")
                        rec["split_cond"] = diff > scale * Decimal(TOL)
                else:
                    rec["split_skipped"] = True
    return rec


def _job(args):
    name, seed, n = args
    rng = random.Random(seed)
    gen = dict(STRATA)[name]
    out = []
    for i in range(n):
        c = gen(rng)
        try:
            out.append(evaluate(c, seed * 7919 + i))
        except Exception as ex:  # an oracle failure is a result to report, not a crash
            out.append(dict(case=c, status="FAIL oracle", fails=["oracle: %r" % (ex,)]))
    return name, out


def summarise(rows):
    compared = [r for r in rows if "err" in r]
    s = dict(n=len(rows), compared=len(compared))
    s["unrep"] = sum(1 for r in rows if r["status"] == "unrepresentable")
    s["gated"] = sum(1 for r in rows if r["status"] == "term beyond range")
    s["worst"] = max([r["err"] for r in compared] or [0.0])
    s["worst_d"] = max([r.get("err_d", 0.0) for r in rows] or [0.0])
    s["nan"] = sum(1 for r in rows if r["status"] in ("FAIL NaN", "FAIL non-finite"))
    s["d_regime"] = sum(1 for r in compared if r.get("d_regime"))
    s["d_switch"] = sum(1 for r in compared if r.get("d_switch"))
    s["d_switch_tie"] = sum(1 for r in compared if r.get("d_switch_tie"))
    s["d_switch_fewer"] = sum(1 for r in compared if r.get("d_switch_fewer"))
    s["p_worst"] = max([r.get("p_err", 0.0) for r in rows] or [0.0])
    s["p_switch"] = sum(1 for r in rows if r.get("p_switch"))
    s["split"] = max([r["split"] for r in rows if "split" in r and not r.get("split_cond")] or [0.0])
    s["split_n"] = sum(1 for r in rows if "split" in r)
    s["split_cond"] = sum(1 for r in rows if r.get("split_cond"))
    s["calls"] = max([r.get("calls", 0) for r in rows] or [0])
    s["xprods"] = max([r.get("xprods", 0) for r in rows] or [0])
    s["over4"] = sum(1 for r in rows if r.get("switches", 0) > 4)
    s["scaled"] = sum(1 for r in rows if r.get("scaled"))
    s["fails"] = sum(1 for r in rows if r["fails"])
    return s


def fixture(label, r):
    """One line of the fixture file: the inputs as bit patterns, the oracle's states as decimal strings."""
    c = r["case"]
    names = ("k", "ti", "ni", "td", "nd")
    row = {"case": label, "with_d": c["pid"], "status": r["status"]}

    def pattern(v):
        return "%016x" % listing.to_bits(float(v))

    row.update({n: pattern(v) for n, v in zip(names, c["prm"])})
    row.update(y_min=pattern(c["lims"][0]), y_max=pattern(c["lims"][1]), e=pattern(c["e"]), x_i=pattern(c["x_i"]),
               x_d=pattern(c["x_d"]), h=pattern(c["h"]))
    row.update(x_i_exact=r.get("exact_i"), x_d_exact=r.get("exact_d"))
    return json.dumps(row, sort_keys=True)


def show_case(c):
    return "case(%r, %r, %r, %r, %r, %r, pid=%r)" % (c["prm"], c["lims"], c["e"], c["x_i"], c["x_d"], c["h"], c["pid"])


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cases", type=int, default=500, help="cases per stratum (default 500)")
    ap.add_argument("--seed", type=int, default=1207, help="base seed (default 1207)")
    ap.add_argument("--jobs", type=int, default=4, help="worker processes (default 4)")
    ap.add_argument("--only", default="", help="comma-separated stratum numbers, for a partial run")
    ap.add_argument("--fixtures", default="", help="write every case and the oracle's states to this file")
    args = ap.parse_args()
    t0 = time.time()
    failed = []
    lines = []
    print("named regression cases")
    worst_named = 0.0
    for i, (name, c) in enumerate(NAMED):
        r = evaluate(c, args.seed + i)
        worst_named = max(worst_named, r.get("err", 0.0))
        print("  %-58s %-18s err %-9.2e x_i %r" % (name, r["status"], r.get("err", 0.0), r.get("x_i")))
        lines.append(fixture(name, r))
        if r["fails"]:
            failed.append((name, r))
    print("  %d named cases, worst error %.2e, failed %d" % (len(NAMED), worst_named, len(failed)))
    only = [int(x) for x in args.only.split(",") if x]
    jobs = []
    for i, (name, _) in enumerate(STRATA):
        if only and i not in only:
            continue
        chunk = max(1, args.cases // 8)
        done = 0
        j = 0
        while done < args.cases:
            m = min(chunk, args.cases - done)
            jobs.append((name, args.seed * 1000003 + i * 1009 + j, m))
            done += m
            j += 1
    acc = {}
    with Pool(args.jobs) as pool:
        for name, out in pool.imap_unordered(_job, jobs):
            acc.setdefault(name, []).extend(out)
    print()
    print("| Stratum | Cases | Compared | Result beyond the double range | Own term beyond the double range "
          "| Worst error | Worst filter error | NaN or non-finite | Final regime differs | Switch count differs "
          "| Of those, at a tie | Worst error, perturbed | Worst split difference | Failed |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    total = dict(n=0, compared=0, unrep=0, gated=0, nan=0, d_regime=0, d_switch=0, d_switch_tie=0, d_switch_fewer=0,
                 fails=0,
                 p_switch=0, over4=0, scaled=0, split_n=0, split_cond=0)
    peak = dict(worst=0.0, worst_d=0.0, p_worst=0.0, split=0.0, calls=0, xprods=0)
    row = "| %s | %d | %d | %d | %d | %.1e | %.1e | %d | %d | %d | %d | %.1e | %.1e | %d |"
    for name, _ in STRATA:
        if name not in acc:
            continue
        s = summarise(acc[name])
        print(row % (name, s["n"], s["compared"], s["unrep"], s["gated"], s["worst"], s["worst_d"], s["nan"],
                     s["d_regime"], s["d_switch"], s["d_switch_tie"], s["p_worst"], s["split"], s["fails"]))
        for key in total:
            total[key] += s[key]
        for key in peak:
            peak[key] = max(peak[key], s[key])
        failed += [(name, r) for r in acc[name] if r["fails"]]
        lines += [fixture(name, r) for r in acc[name] if "status" in r]
    print(row % ("**All**", total["n"], total["compared"], total["unrep"], total["gated"], peak["worst"],
                 peak["worst_d"], total["nan"], total["d_regime"], total["d_switch"], total["d_switch_tie"],
                 peak["p_worst"], peak["split"], total["fails"]))
    print()
    print("most maths-library calls in one step: %d; most exponent-separated products: %d" % (
        peak["calls"], peak["xprods"]))
    print("steps with more than four switches: %d; steps that took the prescale: %d" % (
        total["over4"], total["scaled"]))
    print("switch counts that differ from the oracle's: %d; the listing counts fewer in %d and more in %d" % (
        total["d_switch"], total["d_switch_fewer"], total["d_switch"] - total["d_switch_fewer"]))
    print("perturbed runs whose switch count differs from the unperturbed run: %d" % total["p_switch"])
    print("split comparisons: %d; of those, beyond the plain tolerance but within the conditioning of the stored "
          "filter state: %d" % (total["split_n"], total["split_cond"]))
    print("seed %d, %d cases per stratum, %.0f s" % (args.seed, args.cases, time.time() - t0))
    for name, r in failed[:20]:
        print("FAILED %s: %s" % (name, "; ".join(r["fails"])))
        print("   ", show_case(r["case"]))
        print("    listing %r, exact %r" % (r.get("x_i"), r.get("exact")))
    if args.fixtures:
        with open(args.fixtures, "w", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")
        print("wrote %d fixture lines" % len(lines))
    print("failed: %d" % len(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
