"""The listing of docs/design/pid-held-input-step.md, transcribed line for line.

Every comment of the form ``# X3`` names the step of the listing the line below it
transcribes. The listing governs: where this file and the note disagree, the note is
right and this file has a defect.

Standard library only. ``math.exp``, ``math.expm1`` and ``math.log`` are the platform's
functions, not the engine's pinned maths module, so the bits this file produces are the
platform's. ``math.frexp`` and ``math.ldexp`` are exact operations and do not differ.

``CALLS`` counts the maths-library calls and ``PERTURB`` lets a test move each result by
a unit in the last place; ``TRACE`` records what the last step decided. None of the
three is part of the listing.
"""

import math
import struct

INF = math.inf
NAN = math.nan

# C5: the named constants.
LN2 = 0.6931471805599453
BIG = 2.0 ** 900
DOWN = 2.0 ** -250
UP = 2.0 ** 250
CUT = 746.0

CALLS = {"exp": 0, "expm1": 0, "log": 0, "xprod": 0, "predicate": 0}
PERTURB = None
TRACE = {"switches": 0, "regime": None, "rule": None}


def _observe(value):
    if PERTURB is not None and value == value and abs(value) != INF and value != 0.0:
        return PERTURB(value)
    return value


def exp(x):
    """C4: exp, with the IEEE results at the ends of the range."""
    CALLS["exp"] += 1
    try:
        return _observe(math.exp(x))
    except OverflowError:
        return INF


def expm1(x):
    """C4: expm1, with the IEEE results at the ends of the range."""
    CALLS["expm1"] += 1
    try:
        return _observe(math.expm1(x))
    except OverflowError:
        return INF


def log(x):
    """C4: log, with the IEEE results for zero, negative, infinite and NaN arguments."""
    CALLS["log"] += 1
    if x != x or x < 0.0:
        return NAN
    if x == 0.0:
        return -INF
    if x == INF:
        return INF
    return _observe(math.log(x))


def sign3(x):
    """C3: +1 for a positive value, -1 for a negative one, 0 for either zero."""
    if x > 0.0:
        return 1.0
    if x < 0.0:
        return -1.0
    return 0.0


def finite(x):
    """C3: neither NaN nor an infinity."""
    return x == x and abs(x) != INF


def to_bits(x):
    """C6: the 64-bit pattern of a double as an unsigned integer."""
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def from_bits(b):
    """C6: the double with the given 64-bit pattern."""
    return struct.unpack("<d", struct.pack("<Q", b))[0]


def xprod(nums, dens):
    """H1: the product of nums over the product of dens as (negative, mantissa, exponent)."""
    CALLS["xprod"] += 1
    # H1.1
    negative = False
    zero = False
    for x in nums:
        if math.copysign(1.0, x) < 0.0:
            negative = not negative
        if x == 0.0:
            zero = True
    # H1.2
    if zero:
        return negative, 0.0, 0
    # H1.3
    m = 0.5
    ex = 1
    # H1.4
    for x in nums:
        f, p = math.frexp(abs(x))
        m, q = math.frexp(m * f)
        ex = ex + p + q
    # H1.5
    for y in dens:
        f, p = math.frexp(y)
        m, q = math.frexp(m / f)
        ex = ex + q - p
    # H1.6
    return negative, m, ex


def q(nums, dens=()):
    """H2: the value of a product, rounded once more only where it is subnormal."""
    # H2.1
    negative, m, ex = xprod(nums, dens)
    # H2.2
    if m == 0.0:
        v = 0.0
    elif ex > 1024:
        v = INF
    elif ex < -1074:
        v = 0.0
    else:
        v = math.ldexp(m, ex)
    # H2.3
    return -v if negative else v


def lnq(nums, dens=()):
    """H3: the natural logarithm of the magnitude of a non-zero product."""
    # H3.1
    _, m, ex = xprod(nums, dens)
    # H3.2
    return float(ex) * LN2 + log(m)


def locate(pred, s_end):
    """H4: bisection on bit patterns for the instant a predicate turns true."""
    # H4.1
    lo = 0
    hi = to_bits(s_end)
    # H4.2
    while hi - lo > 1:
        mid = (lo + hi) // 2
        if pred(from_bits(mid)):
            hi = mid
        else:
            lo = mid
    # H4.3
    return from_bits(hi)


def shape(v, z, dq):
    """H5: v * (1 - exp(-z)) / z, in the form that does not need v or z to be small."""
    # H5.1
    if z == 0.0:
        return v
    # H5.2
    if z <= 1.0:
        return v * (-expm1(-z) / z)
    # H5.3
    return -expm1(-z) / dq


def pid_step(with_i, with_d, k, ti, td, ni, nd, y_min, y_max, e, x_i, x_d, h):
    """S: the step. Returns (x_i, x_d) at the end of a step of length h under held e."""
    TRACE.update(switches=0, regime=None, rule=None)
    # S1
    if not (h >= 0.0 and h < INF):
        TRACE["rule"] = "step"
        return (NAN if with_i else x_i), (NAN if with_d else x_d)
    # S2
    if h == 0.0:
        TRACE["rule"] = "zero"
        return x_i, x_d
    # S3
    x_d_new = filter_state(td, nd, e, x_d, h) if with_d else x_d
    # S4
    x_i_new = integrator_state(with_d, k, ti, td, ni, nd, y_min, y_max, e, x_i, x_d, h) if with_i else x_i
    # S5
    return x_i_new, x_d_new


def filter_state(td, nd, e, x_d, h):
    """F: the derivative filter state after the step."""
    # F1
    if not (finite(e) and finite(x_d)):
        return e + x_d
    # F2
    b_h = q([h, nd], [td])
    g = -expm1(-b_h)
    # F3
    if g == 1.0:
        return e
    # F4
    d = e - x_d
    if not finite(d):
        return x_d * exp(-b_h) + e * g
    # F5
    return x_d + d * g


def integrator_state(with_d, k, ti, td, ni, nd, y_min, y_max, e, x_i, x_d, h):
    """I: the integrator state after the step."""
    # I1
    if not (finite(e) and finite(x_i) and (finite(x_d) or not with_d)):
        TRACE["rule"] = "non-finite input"
        return NAN
    # I2
    kappa = 1.0
    x = x_i
    lo = y_min
    hi = y_max
    dx = 0.0
    twice = 1.0
    if with_d:
        dx = e - x_d
        if not finite(dx):
            dx = 0.5 * e - 0.5 * x_d
            twice = 2.0
    p = q([kappa, k, e])
    d0 = q([kappa, twice, k, nd, dx])
    # I3
    if not (finite(p) and finite(d0)):
        TRACE["rule"] = "term beyond range"
        return NAN
    # I4
    amax = max(abs(x_i), abs(y_min), abs(y_max), abs(p), abs(d0))
    scaled = amax > BIG
    if scaled:
        kappa = DOWN
        x = x_i * DOWN
        lo = y_min * DOWN
        hi = y_max * DOWN
        p = q([kappa, k, e])
        d0 = q([kappa, twice, k, nd, dx])
    # I5
    se = sign3(e)
    ae = abs(e)
    dterm = with_d and d0 != 0.0
    c = q([kappa, k, ni, e])
    lnc = lnq([kappa, k, ni, ae]) if se != 0.0 else 0.0
    # I6
    rho = 0.0
    dq = 1.0
    if dterm:
        rho = q([ti, ni, nd], [td])
        dq = 1.0 - rho if rho <= 1.0 else 1.0 - 1.0 / rho
    # I7
    lim = {1.0: hi, -1.0: lo}
    lim_p = {1.0: hi - p, -1.0: lo - p}
    st = {"x": x, "d": d0 if dterm else 0.0, "poison": False}

    def a_of(s):
        # A1
        return q([s], [ti, ni])

    def b_of(s):
        # A2
        return q([s, nd], [td])

    def ramp(s):
        # A3
        if se == 0.0:
            return 0.0
        return q([kappa, k, e, s], [ti])

    def excess(m):
        # A4
        return ((p + st["d"]) + st["x"]) - lim[m]

    def decay(s):
        # A5
        if st["d"] != 0.0:
            st["d"] = st["d"] * exp(-b_of(s))

    def gain(s, eps0):
        """G: the change of the integrator state over s seconds at a limit."""
        d = st["d"]
        # G1
        a = a_of(s)
        ga = -expm1(-a)
        # G2
        if se == 0.0:
            cg = 0.0
        elif a >= 1.0:
            cg = c * ga
        elif a == 0.0:
            cg = ramp(s)
        else:
            cg = ramp(s) * (ga / a)
        # G3
        base = cg - (eps0 - d) * ga
        # G4
        if d == 0.0:
            return base
        # G5
        b = b_of(s)
        if rho <= 1.0:
            if b > CUT:
                dk = 0.0
            else:
                z = 0.0 if dq == 0.0 else a * dq
                dk = d * (exp(-b) * shape(a, z, dq))
        # G6
        else:
            if a > CUT:
                dk = 0.0
            else:
                dk = q([d, td], [ti, ni, nd]) * (exp(-a) * shape(b, b * dq, dq))
        # G7
        return base - dk

    def leave(m, rem):
        """V: a piece that starts at limit m with the output heading inward."""
        d = st["d"]
        # V1
        eps0 = excess(m)
        u0 = m * eps0
        # V2
        if u0 <= 0.0:
            return 0.0, True, eps0
        # V3
        dd = d != 0.0
        ext = dd and se == m and m * d > 0.0
        ad = abs(d)
        # V4
        rho_d = q([d, ti, ni, nd], [td]) if (dd and rho <= 1.0) else 0.0
        # V5
        theta = 0.0
        if ext and rho > 1.0:
            theta = (1.0 - q([kappa, k, ae, td], [ad, ti, nd])) + q([u0, td], [ad, ti, ni, nd])
        # V6
        w_ext = 0.0
        ln_w = 0.0
        lam = 0.0
        if ext and rho <= 1.0:
            w_ext = u0 + (abs(rho_d) - abs(c))
            if w_ext > 0.0:
                ln_w = log(w_ext)
                lam = lnq([ad, ti, ni, nd, ti, ni, nd], [td, td])

        def left(s):
            """L: true when the output has left the limit by s."""
            CALLS["predicate"] += 1
            # L1
            a = a_of(s)
            b = b_of(s) if dd else 0.0
            slow = b if (dd and rho <= 1.0) else a
            # L2
            if se == 0.0:
                cm = 0.0
            else:
                ga = -expm1(-a)
                if a >= 1.0:
                    ln_cg = lnc + log(ga)
                elif a == 0.0:
                    ln_cg = lnq([kappa, k, ae, s], [ti])
                else:
                    ln_cg = lnq([kappa, k, ae, s], [ti]) + log(ga / a)
                cm = (m * se) * exp(slow + ln_cg)
            # L3
            if not dd:
                u = u0 + cm
            # L4
            elif rho > 1.0:
                y = shape(b, b * dq, dq)
                if ext and y > theta:
                    return True
                if abs(cm) == INF:
                    u = cm
                else:
                    u = (u0 + cm) - (m * d) * y
            # L5
            else:
                z = 0.0 if dq == 0.0 else a * dq
                xs = shape(a, z, dq)
                if ext:
                    if w_ext <= 0.0:
                        return True
                    if (lam + log(xs)) + z > ln_w:
                        return True
                if abs(cm) == INF:
                    u = cm
                else:
                    u = (u0 * exp(-z) + cm) - (m * rho_d) * xs
            # L6
            if u != u:
                st["poison"] = True
                return False
            # L7
            return u <= 0.0

        # V7
        if left(rem):
            return locate(left, rem), True, eps0
        # V8
        return rem, False, eps0

    def cross(direction, rem, w0):
        """X: a piece between the limits with the output heading towards one of them."""
        d = st["d"]

        def crossed(s):
            """K: true when the output is beyond the limit by s."""
            CALLS["predicate"] += 1
            # K1
            delta = ramp(s)
            # K2
            if d != 0.0:
                delta = delta - d * (-expm1(-b_of(s)))
            # K3
            w = w0 + delta
            # K4
            if w != w:
                st["poison"] = True
                return False
            # K5
            if direction > 0.0:
                return w > hi
            return w < lo

        # X1
        if crossed(rem):
            return locate(crossed, rem), True
        # X2
        return rem, False

    def phase(direction, length, reg):
        """P: one phase, in which the output moves one way only between the limits."""
        rem = length
        w0 = 0.0
        w0_set = False
        entered = False
        # P1
        if reg != 0.0 and direction == -reg:
            m = reg
            t, gone, eps0 = leave(m, rem)
            # P2
            if gone:
                if t > 0.0:
                    st["x"] = st["x"] + gain(t, eps0)
                if dterm:
                    st["d"] = lim_p[m] - st["x"]
                TRACE["switches"] += 1
                reg = 0.0
                w0 = lim[m]
                w0_set = True
                rem = rem - t
            # P3
            else:
                st["x"] = st["x"] + gain(rem, eps0)
                decay(rem)
                return reg
        # P4
        if reg == 0.0 and rem > 0.0 and direction != 0.0:
            if not w0_set:
                w0 = (p + st["d"]) + st["x"]
            t, over = cross(direction, rem, w0)
            # P5
            if over:
                st["x"] = st["x"] + ramp(t)
                if dterm:
                    st["d"] = lim_p[direction] - st["x"]
                TRACE["switches"] += 1
                reg = direction
                entered = True
                rem = rem - t
            # P6
            else:
                st["x"] = st["x"] + ramp(rem)
                decay(rem)
                return reg
        # P7
        if reg != 0.0 and rem > 0.0:
            eps0 = 0.0 if entered else excess(reg)
            st["x"] = st["x"] + gain(rem, eps0)
            decay(rem)
        # P8
        return reg

    # I8
    if lo == hi:
        st["x"] = st["x"] + gain(h, excess(1.0))
        reg = None
    else:
        # I9
        w_start = (p + st["d"]) + st["x"]
        if w_start > hi:
            reg = 1.0
        elif w_start < lo:
            reg = -1.0
        else:
            reg = 0.0
        # I10
        sd = sign3(d0)
        first = se
        t_sigma = 0.0
        two = False
        if dterm and se == 0.0:
            first = -sd
        # I11
        elif dterm and se == sd:
            _, m_l, e_l = xprod([abs(d0), ti, nd], [kappa, k, ae, td])
            if e_l > 1 or (e_l == 1 and m_l > 0.5):
                b_sigma = float(e_l) * LN2 + log(m_l)
                if b_sigma > 0.0:
                    t_sigma = q([b_sigma, td], [nd])
                    if t_sigma > 0.0:
                        first = -se
                        two = t_sigma < h
        # I12
        if two:
            reg = phase(first, t_sigma, reg)
            reg = phase(se, h - t_sigma, reg)
        else:
            reg = phase(first, h, reg)
    TRACE["regime"] = reg
    # I13
    if st["poison"]:
        TRACE["rule"] = "poison"
        return NAN
    # I14
    if scaled:
        TRACE["rule"] = "scaled"
        return st["x"] * UP
    return st["x"]
